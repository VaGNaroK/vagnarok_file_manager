//! Drivers nativos de sistema de arquivos (Linux/Windows), descoberta de volumes e engine de cópia.
//!
//! Implementações específicas de SO ficam confinadas em submódulos `#[cfg(target_os = ...)]`.

pub mod archive;
pub mod archive_ops;
pub mod bulk_rename;
pub mod config;
pub mod copy_engine;
pub mod delete_engine;
pub mod file_locks;
pub mod icons;
pub mod open_with;
pub mod recent;
mod trash_bin;
pub mod vault;
pub mod wallpaper;

pub use archive::is_archive_file;
pub use archive_ops::{run_compress_job, run_extract_entries_job, run_extract_job};
pub use bulk_rename::{BulkRenameBatchOutcome, execute_bulk_rename_plan, undo_bulk_rename_pairs};
pub use config::{config_file_path, load_config, save_config, save_config_blocking};
pub use copy_engine::{run_transfer_job, run_transfer_job_with_vaults};
pub use delete_engine::{
    format_delete_target_label, run_empty_trash_job, run_permanent_delete_job, run_trash_delete_job,
};
pub use file_locks::inspect_file_locks;
pub use icons::{resolve_app_icon, resolve_system_icon};
pub use open_with::{
    discover_open_with_catalog, open_with_type_key_for_path, reset_open_with_system_default,
    save_open_with_system_default,
};
pub use vault::{
    UnlockedVaultSummary, VaultSessionManager, read_key_backup_file, write_key_backup_file,
};
pub use wallpaper::{is_supported_wallpaper_image, set_desktop_wallpaper};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
mod windows_acl;
#[cfg(target_os = "windows")]
use windows as platform;

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod fallback;
#[cfg(not(any(target_os = "linux", target_os = "windows")))]
use fallback as platform;

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use compact_str::CompactString;
use directories::{BaseDirs, UserDirs};
use fm_core::{
    DirectorySnapshot, DriveInfo, EntryExtraInfo, EntryKind, FileEntry, FsError,
    OpenWithAssociation, PermissionsMeta, UserPlaces, VfsProvider, VolumeSpace, compute_entry_id,
    is_vault_root_dir, is_virtual_readonly_dir, is_virtual_recent_path, is_virtual_trash_path,
    resolve_vault_subpath,
};
use tokio_util::sync::CancellationToken;

/// Servidor gráfico detectado em runtime para adaptação segura entre Wayland, Xorg e Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayServerKind {
    Wayland,
    X11,
    Windows,
    Unknown,
}

impl DisplayServerKind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Wayland => "Wayland",
            Self::X11 => "X11 (Xorg)",
            Self::Windows => "Windows",
            Self::Unknown => "Desconhecido",
        }
    }

    #[must_use]
    pub const fn is_wayland(self) -> bool {
        matches!(self, Self::Wayland)
    }
}

/// Detecta o servidor gráfico ativo em runtime sem I/O de disco (apenas variáveis de ambiente no Linux).
#[must_use]
pub fn detect_display_server() -> DisplayServerKind {
    #[cfg(target_os = "linux")]
    {
        linux::detect_display_server()
    }
    #[cfg(target_os = "windows")]
    {
        DisplayServerKind::Windows
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        DisplayServerKind::Unknown
    }
}

/// Resolve diretórios padrão do usuário de forma multiplataforma (XDG no Linux / Known Folders no Windows).
pub fn user_places() -> UserPlaces {
    let base = BaseDirs::new();
    let user = UserDirs::new();

    let home = user
        .as_ref()
        .map(|u| u.home_dir().to_path_buf())
        .or_else(|| base.as_ref().map(|b| b.home_dir().to_path_buf()))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")));

    let trash = trash_bin::resolve_trash_dir();
    let desktop = user
        .as_ref()
        .and_then(|u| u.desktop_dir().map(Path::to_path_buf))
        .filter(|p| p.is_dir())
        .or_else(|| resolve_desktop_fallback(&home));

    UserPlaces {
        home,
        desktop,
        documents: user
            .as_ref()
            .and_then(|u| u.document_dir().map(Path::to_path_buf))
            .filter(|p| p.exists()),
        downloads: user
            .as_ref()
            .and_then(|u| u.download_dir().map(Path::to_path_buf))
            .filter(|p| p.exists()),
        music: user
            .as_ref()
            .and_then(|u| u.audio_dir().map(Path::to_path_buf))
            .filter(|p| p.exists()),
        pictures: user
            .as_ref()
            .and_then(|u| u.picture_dir().map(Path::to_path_buf))
            .filter(|p| p.exists()),
        videos: user
            .as_ref()
            .and_then(|u| u.video_dir().map(Path::to_path_buf))
            .filter(|p| p.exists()),
        public_dir: user
            .as_ref()
            .and_then(|u| u.public_dir().map(Path::to_path_buf))
            .filter(|p| p.exists()),
        templates: user
            .as_ref()
            .and_then(|u| u.template_dir().map(Path::to_path_buf))
            .filter(|p| p.exists()),
        trash,
    }
}

/// Fallback resiliente para localizar a pasta da Área de Trabalho (especialmente em sandbox Flatpak).
fn resolve_desktop_fallback(home: &Path) -> Option<PathBuf> {
    if let Ok(raw) = std::fs::read_to_string(home.join(".config/user-dirs.dirs"))
        && let Some(parsed) = parse_xdg_desktop_dir(&raw, home)
        && parsed.is_dir()
    {
        return Some(parsed);
    }
    for name in ["Desktop", "Área de Trabalho"] {
        let candidate = home.join(name);
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    None
}

fn parse_xdg_desktop_dir(content: &str, home: &Path) -> Option<PathBuf> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some(rest) = trimmed.strip_prefix("XDG_DESKTOP_DIR=") else {
            continue;
        };
        let value = rest.trim().trim_matches('"');
        if value.is_empty() {
            continue;
        }
        if let Some(rel) = value.strip_prefix("$HOME/") {
            return Some(home.join(rel));
        }
        if value == "$HOME" {
            return Some(home.to_path_buf());
        }
        return Some(PathBuf::from(value));
    }
    None
}

/// Lista subpastas não ocultas diretamente dentro do diretório pessoal (`home`) para a barra lateral.
pub async fn list_home_subdirs(home: PathBuf) -> Vec<PathBuf> {
    tokio::task::spawn_blocking(move || {
        let Ok(iter) = std::fs::read_dir(&home) else {
            return Vec::new();
        };
        let mut dirs: Vec<PathBuf> = iter
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name();
                let name_lossy = name.to_string_lossy();
                if name_lossy.starts_with('.') {
                    return None;
                }
                let is_dir = entry
                    .file_type()
                    .map(|ft| ft.is_dir() || (ft.is_symlink() && entry.path().is_dir()))
                    .unwrap_or(false);
                is_dir.then(|| entry.path())
            })
            .collect();
        dirs.sort_by(|a, b| {
            let na = a
                .file_name()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let nb = b
                .file_name()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            na.cmp(&nb)
        });
        dirs
    })
    .await
    .unwrap_or_default()
}

/// Monta uma unidade/partição em background e retorna o caminho de montagem resultante.
pub async fn mount_drive(device_path: PathBuf) -> Result<PathBuf, FsError> {
    let err_path = device_path.clone();
    tokio::task::spawn_blocking(move || platform::mount_drive(&device_path))
        .await
        .map_err(|err| FsError::Io {
            path: err_path,
            message: err.to_string(),
        })?
}

/// Desmonta ou ejeta uma unidade/ponto de montagem em background.
pub async fn unmount_drive(
    device_path: Option<PathBuf>,
    mount_path: Option<PathBuf>,
) -> Result<(), FsError> {
    let err_path = mount_path
        .clone()
        .or_else(|| device_path.clone())
        .unwrap_or_default();
    tokio::task::spawn_blocking(move || {
        platform::unmount_drive(device_path.as_deref(), mount_path.as_deref())
    })
    .await
    .map_err(|err| FsError::Io {
        path: err_path,
        message: err.to_string(),
    })?
}

/// Monta uma imagem de disco (`.iso` ou `.img`) em background e retorna o ponto de montagem.
pub async fn mount_disk_image(image_path: PathBuf) -> Result<PathBuf, FsError> {
    let err_path = image_path.clone();
    tokio::task::spawn_blocking(move || platform::mount_disk_image(&image_path))
        .await
        .map_err(|err| FsError::Io {
            path: err_path,
            message: err.to_string(),
        })?
}

/// Remove com segurança / desliga a energia de uma mídia removível ou ejeta uma imagem/CD em background.
pub async fn eject_drive(
    device_path: Option<PathBuf>,
    mount_path: Option<PathBuf>,
) -> Result<(), FsError> {
    let err_path = mount_path
        .clone()
        .or_else(|| device_path.clone())
        .unwrap_or_default();
    tokio::task::spawn_blocking(move || {
        platform::eject_drive(device_path.as_deref(), mount_path.as_deref())
    })
    .await
    .map_err(|err| FsError::Io {
        path: err_path,
        message: err.to_string(),
    })?
}

/// Retorna uma assinatura leve do estado atual de unidades montadas/conectadas para detecção de hotplug em background.
pub fn drives_fingerprint() -> u64 {
    platform::drives_fingerprint()
}

/// Indica se a plataforma atual suporta a ação "Abrir como root" no menu de contexto.
pub fn supports_open_as_root() -> bool {
    platform::supports_open_as_root()
}

/// Indica se o processo atual está executando com privilégios elevados (UID 0 / root no Linux).
pub fn is_elevated_session() -> bool {
    platform::is_elevated_session()
}

/// Abre uma nova instância elevada do gerenciador de arquivos apontando para `path` (`pkexec` no Linux / `runas` no Windows).
pub async fn open_as_root(path: PathBuf) -> Result<(), FsError> {
    let err_path = path.clone();
    tokio::task::spawn_blocking(move || platform::open_as_root(&path))
        .await
        .map_err(|err| FsError::Io {
            path: err_path,
            message: err.to_string(),
        })?
}

/// Implementação local de `VfsProvider` sobre o sistema de arquivos real do SO.
#[derive(Debug, Default)]
pub struct LocalFs {
    recent_state: std::sync::RwLock<Option<(bool, Vec<PathBuf>)>>,
    vaults: Arc<VaultSessionManager>,
}

impl LocalFs {
    pub fn new() -> Self {
        Self {
            recent_state: std::sync::RwLock::new(None),
            vaults: Arc::new(VaultSessionManager::new()),
        }
    }

    /// Retorna o gerenciador de sessões de cofres criptografados em RAM.
    #[must_use]
    pub fn vaults(&self) -> Arc<VaultSessionManager> {
        Arc::clone(&self.vaults)
    }

    /// Atualiza o snapshot em memória de arquivos recentes para leitura imediata sem corrida de I/O.
    pub fn sync_recent_files(&self, show_recent: bool, recent_files: Vec<PathBuf>) {
        if let Ok(mut guard) = self.recent_state.write() {
            *guard = Some((show_recent, recent_files));
        }
    }
}

#[async_trait::async_trait]
impl VfsProvider for LocalFs {
    async fn list_dir(
        &self,
        path: &Path,
        request_id: u64,
        cancel: CancellationToken,
    ) -> Result<DirectorySnapshot, FsError> {
        let target = path.to_path_buf();
        let vaults = Arc::clone(&self.vaults);
        let recent_snapshot = if is_virtual_recent_path(&target) {
            self.recent_state.read().ok().and_then(|g| g.clone())
        } else {
            None
        };
        tokio::task::spawn_blocking(move || {
            let started = std::time::Instant::now();
            let result = if is_virtual_trash_path(&target) {
                trash_bin::list_virtual_trash(request_id, &cancel)
            } else if is_virtual_recent_path(&target) {
                let (show, list) = match recent_snapshot {
                    Some(pair) => pair,
                    None => {
                        let cfg = load_config();
                        (cfg.show_recent_files, cfg.recent_files)
                    }
                };
                let active_list = if show { list } else { Vec::new() };
                recent::list_virtual_recent(&active_list, false, request_id, &cancel)
            } else if let Some((vault_root, rel)) = resolve_vault_subpath(&target) {
                vaults.list_rel_dir(&vault_root, &rel, request_id)
            } else if let Some((archive_path, inner_prefix, kind)) =
                archive::split_archive_path(&target)
            {
                archive::list_archive_dir(&archive_path, &inner_prefix, kind, request_id, &cancel)
            } else {
                let mut snap_res = platform::scan_directory_native(&target, request_id, &cancel);
                if let Ok(ref mut snap) = snap_res {
                    for entry in &mut snap.entries {
                        if entry.kind.is_dir_like() && is_vault_root_dir(&entry.path) {
                            entry.is_vault = true;
                        }
                    }
                }
                snap_res
            };
            if let Ok(snap) = &result {
                tracing::debug!(
                    path = %target.display(),
                    entries = snap.entries.len(),
                    elapsed_ms = started.elapsed().as_secs_f64() * 1000.0,
                    "list_dir_completed"
                );
            }
            result
        })
        .await
        .map_err(|err| FsError::Io {
            path: path.to_path_buf(),
            message: format!("falha na tarefa de listagem: {err}"),
        })?
    }

    async fn list_drives(&self) -> Result<Vec<DriveInfo>, FsError> {
        tokio::task::spawn_blocking(|| {
            let mut drives = platform::list_drives();
            fm_core::sort_drives_for_display(&mut drives);
            drives
        })
        .await
        .map_err(|err| FsError::Io {
            path: PathBuf::new(),
            message: format!("falha ao listar unidades: {err}"),
        })
    }

    async fn volume_space(&self, path: &Path) -> Result<Option<VolumeSpace>, FsError> {
        if is_virtual_readonly_dir(path) {
            return Ok(None);
        }
        let target = path.to_path_buf();
        tokio::task::spawn_blocking(move || {
            if let Some((vault_root, _)) = resolve_vault_subpath(&target) {
                let parent = vault_root.parent().unwrap_or(&vault_root);
                return platform::volume_space(parent);
            }
            platform::volume_space(&target)
        })
        .await
        .map_err(|err| FsError::Io {
            path: path.to_path_buf(),
            message: format!("falha ao consultar espaço em disco: {err}"),
        })
    }

    async fn create_dir(&self, path: &Path) -> Result<(), FsError> {
        if archive::is_inside_archive_path(path) {
            return Err(FsError::Io {
                path: path.to_path_buf(),
                message: "arquivos compactados são somente leitura".to_owned(),
            });
        }
        let target = path.to_path_buf();
        let vaults = Arc::clone(&self.vaults);
        tokio::task::spawn_blocking(move || {
            if let Some((vault_root, rel)) = resolve_vault_subpath(&target) {
                return vaults.create_rel_dir(&vault_root, &rel.to_string_lossy());
            }
            std::fs::create_dir(&target).map_err(|e| map_io_err(&target, e))
        })
        .await
        .map_err(|err| FsError::Io {
            path: path.to_path_buf(),
            message: err.to_string(),
        })?
    }

    async fn create_file(&self, path: &Path) -> Result<(), FsError> {
        if archive::is_inside_archive_path(path) {
            return Err(FsError::Io {
                path: path.to_path_buf(),
                message: "arquivos compactados são somente leitura".to_owned(),
            });
        }
        let target = path.to_path_buf();
        let vaults = Arc::clone(&self.vaults);
        tokio::task::spawn_blocking(move || {
            if let Some((vault_root, rel)) = resolve_vault_subpath(&target) {
                return vaults.create_rel_file(&vault_root, &rel.to_string_lossy());
            }
            std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&target)
                .map(|_| ())
                .map_err(|e| map_io_err(&target, e))
        })
        .await
        .map_err(|err| FsError::Io {
            path: path.to_path_buf(),
            message: err.to_string(),
        })?
    }

    async fn create_shortcuts(
        &self,
        targets: &[PathBuf],
        dest_dir: &Path,
    ) -> Result<Vec<PathBuf>, FsError> {
        if targets.is_empty() {
            return Ok(Vec::new());
        }
        if is_virtual_trash_path(dest_dir) || archive::is_inside_archive_path(dest_dir) {
            return Err(FsError::Io {
                path: dest_dir.to_path_buf(),
                message: "destino somente leitura ou virtual não suporta atalhos".to_owned(),
            });
        }
        if let Some(invalid) = targets
            .iter()
            .find(|p| is_virtual_trash_path(p) || archive::is_inside_archive_path(p))
        {
            return Err(FsError::Io {
                path: invalid.clone(),
                message:
                    "não é possível criar atalho para item virtual ou dentro de arquivo compactado"
                        .to_owned(),
            });
        }
        let targets_owned = targets.to_vec();
        let dest_owned = dest_dir.to_path_buf();
        let err_dest = dest_dir.to_path_buf();
        tokio::task::spawn_blocking(move || {
            if !dest_owned.is_dir() {
                return Err(FsError::NotFound(dest_owned));
            }
            let mut created = Vec::with_capacity(targets_owned.len());
            for target in &targets_owned {
                created.push(platform::create_shortcut(target, &dest_owned)?);
            }
            Ok(created)
        })
        .await
        .map_err(|err| FsError::Io {
            path: err_dest,
            message: err.to_string(),
        })?
    }

    async fn rename(&self, from: &Path, to: &Path) -> Result<(), FsError> {
        if archive::is_inside_archive_path(from) || archive::is_inside_archive_path(to) {
            return Err(FsError::Io {
                path: from.to_path_buf(),
                message: "arquivos compactados são somente leitura".to_owned(),
            });
        }
        let src = from.to_path_buf();
        let dst = to.to_path_buf();
        let vaults = Arc::clone(&self.vaults);
        tokio::task::spawn_blocking(move || {
            if let Some((src_root, src_rel)) = resolve_vault_subpath(&src)
                && !src_rel.as_os_str().is_empty()
            {
                let Some((dst_root, dst_rel)) = resolve_vault_subpath(&dst) else {
                    return Err(FsError::Io {
                        path: src,
                        message: "movimentação entre cofre e sistema comum deve usar cópia/mover"
                            .to_owned(),
                    });
                };
                if src_root != dst_root {
                    return Err(FsError::Io {
                        path: src,
                        message: "não é possível renomear diretamente entre cofres distintos"
                            .to_owned(),
                    });
                }
                return vaults.rename_rel(&src_root, &src_rel, &dst_rel);
            }
            if is_vault_root_dir(&src) && vaults.is_unlocked(&src) {
                vaults.lock_vault(&src);
            }
            if let Ok(meta) = std::fs::symlink_metadata(&dst)
                && (cfg!(not(windows))
                    || !src
                        .to_string_lossy()
                        .eq_ignore_ascii_case(&dst.to_string_lossy()))
            {
                return Err(FsError::AlreadyExists {
                    path: dst,
                    existing_is_dir: Some(meta.is_dir()),
                });
            }
            std::fs::rename(&src, &dst).map_err(|e| map_io_err(&src, e))
        })
        .await
        .map_err(|err| FsError::Io {
            path: from.to_path_buf(),
            message: err.to_string(),
        })?
    }

    async fn move_to_trash(&self, paths: &[PathBuf]) -> Result<(), FsError> {
        if let Some(arch) = paths.iter().find(|p| archive::is_inside_archive_path(p)) {
            return Err(FsError::Io {
                path: arch.clone(),
                message: "arquivos compactados são somente leitura".to_owned(),
            });
        }
        let targets = paths.to_vec();
        if targets.is_empty() {
            return Ok(());
        }
        let vaults = Arc::clone(&self.vaults);
        tokio::task::spawn_blocking(move || {
            let host_targets = partition_vault_deletions(targets, &vaults)?;
            if host_targets.is_empty() {
                Ok(())
            } else {
                trash_bin::move_to_trash(&host_targets)
            }
        })
        .await
        .map_err(|err| FsError::Io {
            path: PathBuf::new(),
            message: err.to_string(),
        })?
    }

    async fn restore_from_trash(&self, paths: &[PathBuf]) -> Result<usize, FsError> {
        let targets = paths.to_vec();
        if targets.is_empty() {
            return Ok(0);
        }
        tokio::task::spawn_blocking(move || trash_bin::restore_trash_items(&targets))
            .await
            .map_err(|err| FsError::Io {
                path: PathBuf::new(),
                message: err.to_string(),
            })?
    }

    async fn empty_trash(&self) -> Result<(), FsError> {
        tokio::task::spawn_blocking(trash_bin::purge_all_trash_items)
            .await
            .map_err(|err| FsError::Io {
                path: PathBuf::new(),
                message: err.to_string(),
            })?
    }

    async fn delete_permanent(&self, paths: &[PathBuf]) -> Result<(), FsError> {
        if let Some(arch) = paths.iter().find(|p| archive::is_inside_archive_path(p)) {
            return Err(FsError::Io {
                path: arch.clone(),
                message: "arquivos compactados são somente leitura".to_owned(),
            });
        }
        let targets = paths.to_vec();
        let vaults = Arc::clone(&self.vaults);
        tokio::task::spawn_blocking(move || {
            let host_targets = partition_vault_deletions(targets, &vaults)?;
            if host_targets.is_empty() {
                return Ok(());
            }
            let remaining = trash_bin::purge_matching_trash_items(&host_targets)?;
            for target in &remaining {
                let meta = std::fs::symlink_metadata(target).map_err(|e| map_io_err(target, e))?;
                if meta.is_dir() {
                    std::fs::remove_dir_all(target).map_err(|e| map_io_err(target, e))?;
                } else {
                    std::fs::remove_file(target).map_err(|e| map_io_err(target, e))?;
                }
            }
            Ok(())
        })
        .await
        .map_err(|err| FsError::Io {
            path: PathBuf::new(),
            message: err.to_string(),
        })?
    }

    async fn open_default(&self, path: &Path) -> Result<(), FsError> {
        let target = path.to_path_buf();
        let vaults = Arc::clone(&self.vaults);
        tokio::task::spawn_blocking(move || {
            if let Some((vault_root, rel)) = resolve_vault_subpath(&target)
                && !rel.as_os_str().is_empty()
            {
                let staged = vaults.stage_temp_file_for_external_open(&vault_root, &rel)?;
                return platform::open_default(&staged);
            }
            platform::open_default(&target)
        })
        .await
        .map_err(|err| FsError::Io {
            path: path.to_path_buf(),
            message: err.to_string(),
        })?
    }

    async fn open_with(&self, path: &Path, assoc: &OpenWithAssociation) -> Result<(), FsError> {
        let target = path.to_path_buf();
        let assoc_owned = assoc.clone();
        let vaults = Arc::clone(&self.vaults);
        tokio::task::spawn_blocking(move || {
            if let Some((vault_root, rel)) = resolve_vault_subpath(&target)
                && !rel.as_os_str().is_empty()
            {
                let staged = vaults.stage_temp_file_for_external_open(&vault_root, &rel)?;
                return open_with::launch_open_with_sync(&staged, &assoc_owned);
            }
            open_with::launch_open_with_sync(&target, &assoc_owned)
        })
        .await
        .map_err(|err| FsError::Io {
            path: path.to_path_buf(),
            message: err.to_string(),
        })?
    }

    async fn open_terminal(&self, path: &Path) -> Result<(), FsError> {
        let target = if let Some((vault_root, _)) = resolve_vault_subpath(path) {
            vault_root
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or(vault_root)
        } else if let Some((archive_path, _, _)) = archive::split_archive_path(path) {
            archive_path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or(archive_path)
        } else {
            path.to_path_buf()
        };
        let fallback = path.to_path_buf();
        tokio::task::spawn_blocking(move || platform::open_terminal_at(&target))
            .await
            .map_err(|err| FsError::Io {
                path: fallback,
                message: err.to_string(),
            })?
    }

    async fn open_properties(&self, path: &Path) -> Result<(), FsError> {
        let target = path.to_path_buf();
        tokio::task::spawn_blocking(move || platform::open_properties(&target))
            .await
            .map_err(|err| FsError::Io {
                path: path.to_path_buf(),
                message: err.to_string(),
            })?
    }

    async fn read_bytes(
        &self,
        path: &Path,
        max_bytes: usize,
        cancel: CancellationToken,
    ) -> Result<Vec<u8>, FsError> {
        let target = path.to_path_buf();
        let vaults = Arc::clone(&self.vaults);
        tokio::task::spawn_blocking(move || {
            if cancel.is_cancelled() {
                return Err(FsError::Cancelled);
            }
            if let Some((vault_root, rel)) = resolve_vault_subpath(&target) {
                if rel.as_os_str().is_empty() {
                    return Err(FsError::VaultLocked(vault_root));
                }
                return vaults.read_rel_bytes(&vault_root, &rel, max_bytes, &cancel);
            }
            if let Some((archive_path, inner_path, kind)) = archive::split_archive_path(&target)
                && !inner_path.is_empty()
            {
                return archive::read_archive_bytes(
                    &archive_path,
                    &inner_path,
                    kind,
                    max_bytes,
                    &cancel,
                );
            }
            use std::io::Read;
            let mut opts = std::fs::OpenOptions::new();
            opts.read(true);
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::fs::OpenOptionsExt;
                opts.share_mode(0x7);
            }
            let file = opts.open(&target).map_err(|e| map_io_err(&target, e))?;
            let mut out = Vec::with_capacity(max_bytes.min(64 * 1024));
            file.take(max_bytes as u64)
                .read_to_end(&mut out)
                .map_err(|e| map_io_err(&target, e))?;
            Ok(out)
        })
        .await
        .map_err(|err| FsError::Io {
            path: path.to_path_buf(),
            message: err.to_string(),
        })?
    }

    async fn write_bytes(&self, path: &Path, bytes: Vec<u8>) -> Result<(), FsError> {
        if is_virtual_readonly_dir(path)
            || archive::is_inside_archive_path(path)
            || resolve_vault_subpath(path).is_some()
            || fm_core::is_inside_vault_path(path)
        {
            return Err(FsError::PermissionDenied(path.to_path_buf()));
        }
        let target = path.to_path_buf();
        tokio::task::spawn_blocking(move || write_local_file_atomic(&target, &bytes))
            .await
            .map_err(|err| FsError::Io {
                path: path.to_path_buf(),
                message: err.to_string(),
            })?
    }
}

fn write_local_file_atomic(target: &Path, bytes: &[u8]) -> Result<(), FsError> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TMP_COUNTER: AtomicU64 = AtomicU64::new(1);

    let existing_meta = std::fs::metadata(target).ok();
    if let Some(meta) = &existing_meta {
        if meta.is_dir() {
            return Err(FsError::Io {
                path: target.to_path_buf(),
                message: "o destino é uma pasta".to_owned(),
            });
        }
        if meta.permissions().readonly() {
            return Err(FsError::PermissionDenied(target.to_path_buf()));
        }
    }

    let Some(parent) = target.parent() else {
        return Err(FsError::Io {
            path: target.to_path_buf(),
            message: "caminho sem diretório pai".to_owned(),
        });
    };

    let nonce = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(".vagnarok_ql_tmp_{}_{}", std::process::id(), nonce);
    let tmp_path = parent.join(tmp_name);

    let write_tmp_res = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_tmp_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(map_io_err(target, err));
    }

    #[cfg(unix)]
    if let Some(meta) = &existing_meta {
        let _ = std::fs::set_permissions(&tmp_path, meta.permissions());
    }

    if let Err(_rename_err) = std::fs::rename(&tmp_path, target) {
        let _ = std::fs::remove_file(&tmp_path);
        // Fallback seguro para sistemas de arquivos (ex.: FUSE/NTFS/FAT32) onde rename sobre destino existente falha.
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .create(true)
            .open(target)
            .map_err(|e| map_io_err(target, e))?;
        file.write_all(bytes).map_err(|e| map_io_err(target, e))?;
        file.sync_all().map_err(|e| map_io_err(target, e))?;
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn make_file_entry(
    name: CompactString,
    entry_path: PathBuf,
    kind: EntryKind,
    size_bytes: u64,
    modified_at: Option<std::time::SystemTime>,
    created_at: Option<std::time::SystemTime>,
    permissions: PermissionsMeta,
    is_hidden: bool,
) -> FileEntry {
    let extension = if kind.is_dir_like() {
        None
    } else {
        entry_path
            .extension()
            .map(|ext| CompactString::from(ext.to_string_lossy().as_ref()))
            .filter(|s| !s.is_empty())
    };

    let mime_badge = extension.as_ref().map(|ext| ext.to_ascii_uppercase());

    FileEntry {
        id: compute_entry_id(&entry_path),
        name,
        path: entry_path,
        extension,
        kind,
        size_bytes: if kind.is_dir_like() { 0 } else { size_bytes },
        modified_at,
        created_at,
        is_hidden,
        is_vault: false,
        permissions,
        child_count: None,
        mime_badge,
    }
}

#[allow(dead_code)]
pub(crate) fn scan_directory_blocking(
    path: &Path,
    request_id: u64,
    cancel: &CancellationToken,
) -> Result<DirectorySnapshot, FsError> {
    if cancel.is_cancelled() {
        return Err(FsError::Cancelled);
    }

    let read_dir = std::fs::read_dir(path).map_err(|e| map_io_err(path, e))?;
    let mut entries = Vec::new();

    for (idx, item) in read_dir.enumerate() {
        if idx.is_multiple_of(256) && cancel.is_cancelled() {
            return Err(FsError::Cancelled);
        }

        let Ok(dir_entry) = item else {
            continue;
        };

        let entry_path = dir_entry.path();
        let name_os = dir_entry.file_name();
        let name = CompactString::from(name_os.to_string_lossy().as_ref());

        // `symlink_metadata` não segue links; apenas se for symlink consultamos o alvo.
        let Ok(link_meta) = std::fs::symlink_metadata(&entry_path) else {
            continue;
        };

        let file_type = link_meta.file_type();
        let (kind, effective_meta) = if file_type.is_symlink() {
            match std::fs::metadata(&entry_path) {
                Ok(target_meta) => (
                    EntryKind::Symlink {
                        target_is_dir: target_meta.is_dir(),
                    },
                    target_meta,
                ),
                Err(_) => (
                    EntryKind::Symlink {
                        target_is_dir: false,
                    },
                    link_meta,
                ),
            }
        } else if file_type.is_dir() {
            (EntryKind::Directory, link_meta)
        } else if file_type.is_file() {
            (EntryKind::File, link_meta)
        } else {
            (EntryKind::Special, link_meta)
        };

        let size_bytes = effective_meta.len();
        let modified_at = effective_meta.modified().ok();
        let created_at = effective_meta.created().ok();
        let (permissions, is_hidden): (PermissionsMeta, bool) =
            platform::extract_permissions_and_hidden(&name, &effective_meta);

        entries.push(make_file_entry(
            name,
            entry_path,
            kind,
            size_bytes,
            modified_at,
            created_at,
            permissions,
            is_hidden,
        ));
    }

    let fs_type = platform::fs_type_for_path(path);

    Ok(DirectorySnapshot {
        request_id,
        path: path.to_path_buf(),
        entries,
        fs_type,
    })
}

pub(crate) fn default_permissions_meta() -> PermissionsMeta {
    #[cfg(target_os = "windows")]
    {
        PermissionsMeta::WinAttributes(0)
    }
    #[cfg(not(target_os = "windows"))]
    {
        PermissionsMeta::PosixMode(0)
    }
}

pub(crate) fn partition_vault_deletions(
    targets: Vec<PathBuf>,
    vaults: &VaultSessionManager,
) -> Result<Vec<PathBuf>, FsError> {
    let mut empty_unlocked_vaults = Vec::new();
    let mut inner_vault_items = Vec::new();
    let mut host_targets = Vec::new();
    for p in targets {
        if let Some((vault_root, rel)) = resolve_vault_subpath(&p)
            && !rel.as_os_str().is_empty()
        {
            inner_vault_items.push((vault_root, rel));
        } else {
            ensure_no_protected_vaults(&p, vaults, &mut empty_unlocked_vaults)?;
            host_targets.push(p);
        }
    }
    for (vault_root, rel) in inner_vault_items {
        // Itens dentro de cofres desbloqueados são removidos diretamente sem ir à Lixeira em claro.
        vaults.delete_rel(&vault_root, &[rel])?;
    }
    for empty_vault in empty_unlocked_vaults {
        vaults.lock_vault(&empty_vault);
    }
    Ok(host_targets)
}

fn ensure_no_protected_vaults(
    root: &Path,
    vaults: &VaultSessionManager,
    empty_unlocked_vaults: &mut Vec<PathBuf>,
) -> Result<(), FsError> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(meta) = std::fs::symlink_metadata(&cur) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_dir() {
            continue;
        }
        if is_vault_root_dir(&cur) {
            vaults.check_vault_deletable(&cur)?;
            empty_unlocked_vaults.push(cur);
            continue;
        }
        if let Ok(rd) = std::fs::read_dir(&cur) {
            for entry in rd.flatten() {
                stack.push(entry.path());
            }
        }
    }
    Ok(())
}

pub(crate) fn map_io_err(path: &Path, err: std::io::Error) -> FsError {
    match err.kind() {
        ErrorKind::NotFound => FsError::NotFound(path.to_path_buf()),
        ErrorKind::PermissionDenied => FsError::PermissionDenied(path.to_path_buf()),
        ErrorKind::AlreadyExists => FsError::AlreadyExists {
            path: path.to_path_buf(),
            existing_is_dir: std::fs::symlink_metadata(path).ok().map(|m| m.is_dir()),
        },
        _ => FsError::Io {
            path: path.to_path_buf(),
            message: err.to_string(),
        },
    }
}

/// Alterações aplicáveis em metadados/permissões pela janela de propriedades.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PropertyPatch {
    pub readonly: Option<bool>,
    pub hidden: Option<bool>,
    pub posix_mode: Option<u32>,
    pub recursive: bool,
}

/// Lê metadados adicionais sob demanda (último acesso, alvo de symlink, estado somente leitura, dono/grupo POSIX).
pub async fn read_entry_extra_info(path: PathBuf) -> EntryExtraInfo {
    tokio::task::spawn_blocking(move || {
        let Ok(link_meta) = std::fs::symlink_metadata(&path) else {
            return EntryExtraInfo::default();
        };
        let symlink_target = if link_meta.file_type().is_symlink() {
            std::fs::read_link(&path).ok()
        } else {
            None
        };
        let effective = std::fs::metadata(&path).unwrap_or(link_meta);
        let (owner_name, owner_uid, group_name, group_gid) = resolve_posix_owner_group(&effective);
        EntryExtraInfo {
            accessed_at: effective.accessed().ok(),
            symlink_target,
            is_readonly: effective.permissions().readonly(),
            owner_name,
            owner_uid,
            group_name,
            group_gid,
        }
    })
    .await
    .unwrap_or_default()
}

fn resolve_posix_owner_group(
    meta: &std::fs::Metadata,
) -> (
    Option<CompactString>,
    Option<u32>,
    Option<CompactString>,
    Option<u32>,
) {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let uid = meta.uid();
        let gid = meta.gid();
        let owner = lookup_etc_id_name("/etc/passwd", uid).map(CompactString::from);
        let group = lookup_etc_id_name("/etc/group", gid).map(CompactString::from);
        (owner, Some(uid), group, Some(gid))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = meta;
        (None, None, None, None)
    }
}

#[cfg(target_os = "linux")]
fn lookup_etc_id_name(etc_path: &str, target_id: u32) -> Option<String> {
    let raw = std::fs::read_to_string(etc_path).ok()?;
    for line in raw.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split(':');
        let name = parts.next()?;
        let _passwd = parts.next()?;
        let id_str = parts.next()?;
        if id_str.parse::<u32>().ok() == Some(target_id) {
            return Some(name.to_owned());
        }
    }
    None
}

/// Aplica alterações de permissões / atributos no item de forma assíncrona.
pub async fn apply_entry_properties(path: PathBuf, patch: PropertyPatch) -> Result<(), FsError> {
    tokio::task::spawn_blocking(move || platform::apply_entry_properties(&path, &patch))
        .await
        .map_err(|err| FsError::Io {
            path: PathBuf::new(),
            message: err.to_string(),
        })?
}

/// Lê a ACL NTFS (usuários/grupos, permissões Permitir/Negar, proprietário e herança) no Windows.
/// Em sistemas não-Windows retorna `Ok(None)`.
pub async fn read_ntfs_security(
    path: PathBuf,
) -> Result<Option<fm_core::NtfsSecurityInfo>, FsError> {
    #[cfg(target_os = "windows")]
    {
        let err_path = path.clone();
        tokio::task::spawn_blocking(move || {
            windows_acl::read_ntfs_security_blocking(&path).map(Some)
        })
        .await
        .map_err(|err| FsError::Io {
            path: err_path,
            message: err.to_string(),
        })?
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        Ok(None)
    }
}

/// Aplica a ACL NTFS e herança editadas no Windows. Em sistemas não-Windows é no-op.
pub async fn apply_ntfs_security(
    path: PathBuf,
    info: fm_core::NtfsSecurityInfo,
) -> Result<(), FsError> {
    #[cfg(target_os = "windows")]
    {
        let err_path = path.clone();
        tokio::task::spawn_blocking(move || windows_acl::apply_ntfs_security_blocking(&path, &info))
            .await
            .map_err(|err| FsError::Io {
                path: err_path,
                message: err.to_string(),
            })?
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (path, info);
        Ok(())
    }
}

/// Resolve um nome de conta/grupo do Windows (ex.: `Usuários`, `Everyone`) para adicionar à ACL NTFS.
pub async fn lookup_ntfs_account(
    account_name: String,
) -> Result<fm_core::NtfsPrincipalAcl, FsError> {
    #[cfg(target_os = "windows")]
    {
        tokio::task::spawn_blocking(move || {
            windows_acl::lookup_ntfs_account_blocking(&account_name)
        })
        .await
        .map_err(|err| FsError::Io {
            path: PathBuf::new(),
            message: err.to_string(),
        })?
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = account_name;
        Err(FsError::Io {
            path: PathBuf::new(),
            message: "NTFS ACL disponível apenas no Windows".to_owned(),
        })
    }
}

/// Consulta metadados atualizados de um único arquivo/diretório no sistema local.
pub async fn stat_entry(path: PathBuf) -> Result<FileEntry, FsError> {
    let err_path = path.clone();
    tokio::task::spawn_blocking(move || stat_entry_blocking(&path))
        .await
        .map_err(|err| FsError::Io {
            path: err_path,
            message: err.to_string(),
        })?
}

fn stat_entry_blocking(entry_path: &Path) -> Result<FileEntry, FsError> {
    if is_virtual_trash_path(entry_path) {
        return Ok(make_file_entry(
            CompactString::from("Trash"),
            entry_path.to_path_buf(),
            EntryKind::Directory,
            0,
            None,
            None,
            default_permissions_meta(),
            false,
        ));
    }
    if is_virtual_recent_path(entry_path) {
        return Ok(make_file_entry(
            CompactString::from("Recent"),
            entry_path.to_path_buf(),
            EntryKind::Directory,
            0,
            None,
            None,
            default_permissions_meta(),
            false,
        ));
    }
    let link_meta = std::fs::symlink_metadata(entry_path).map_err(|e| map_io_err(entry_path, e))?;
    let name = entry_path
        .file_name()
        .map(|n| CompactString::from(n.to_string_lossy().as_ref()))
        .unwrap_or_else(|| CompactString::from(entry_path.to_string_lossy().as_ref()));
    let file_type = link_meta.file_type();
    let (kind, effective_meta) = if file_type.is_symlink() {
        match std::fs::metadata(entry_path) {
            Ok(target_meta) => (
                EntryKind::Symlink {
                    target_is_dir: target_meta.is_dir(),
                },
                target_meta,
            ),
            Err(_) => (
                EntryKind::Symlink {
                    target_is_dir: false,
                },
                link_meta,
            ),
        }
    } else if file_type.is_dir() {
        (EntryKind::Directory, link_meta)
    } else if file_type.is_file() {
        (EntryKind::File, link_meta)
    } else {
        (EntryKind::Special, link_meta)
    };
    let size_bytes = effective_meta.len();
    let modified_at = effective_meta.modified().ok();
    let created_at = effective_meta.created().ok();
    let (permissions, is_hidden) = platform::extract_permissions_and_hidden(&name, &effective_meta);
    let mut entry = make_file_entry(
        name,
        entry_path.to_path_buf(),
        kind,
        size_bytes,
        modified_at,
        created_at,
        permissions,
        is_hidden,
    );
    entry.is_vault = kind.is_dir_like() && is_vault_root_dir(entry_path);
    Ok(entry)
}

/// Resolve em background o caminho real apontado por um link simbólico ou atalho (`.lnk`).
pub async fn resolve_shortcut_target(path: PathBuf) -> Result<PathBuf, FsError> {
    let err_path = path.clone();
    tokio::task::spawn_blocking(move || platform::resolve_shortcut_target(&path))
        .await
        .map_err(|err| FsError::Io {
            path: err_path,
            message: err.to_string(),
        })?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(1);

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("vagnarok_fm_test_{}_{}", std::process::id(), n));
            std::fs::create_dir_all(&path).expect("create temp test dir");
            Self(path)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test tokio runtime")
            .block_on(fut)
    }

    #[test]
    fn lists_real_directory_entries_and_respects_hidden_flag() {
        block_on(async {
            let tmp = TestDir::new();
            std::fs::create_dir(tmp.0.join("src")).expect("mkdir src");
            std::fs::write(tmp.0.join("main.rs"), b"fn main() {}").expect("write main.rs");
            let env_path = tmp.0.join(".env");
            std::fs::write(&env_path, b"SECRET=1").expect("write .env");
            #[cfg(target_os = "windows")]
            apply_entry_properties(
                env_path,
                PropertyPatch {
                    readonly: None,
                    hidden: Some(true),
                    posix_mode: None,
                    recursive: false,
                },
            )
            .await
            .expect("set FILE_ATTRIBUTE_HIDDEN on .env");

            let fs = LocalFs::new();
            let snap = fs
                .list_dir(&tmp.0, 42, CancellationToken::new())
                .await
                .expect("list_dir ok");

            assert_eq!(snap.request_id, 42);
            assert_eq!(snap.entries.len(), 3);

            let main_entry = snap
                .entries
                .iter()
                .find(|e| e.name == "main.rs")
                .expect("main.rs present");
            assert_eq!(main_entry.extension.as_deref(), Some("rs"));
            assert_eq!(main_entry.size_bytes, 12);
            assert!(!main_entry.is_hidden);
            assert!(main_entry.modified_at.is_some());
            let std_btime_supported = std::fs::metadata(tmp.0.join("main.rs"))
                .ok()
                .and_then(|m| m.created().ok())
                .is_some();
            if std_btime_supported {
                assert!(main_entry.created_at.is_some());
            }

            let hidden_entry = snap
                .entries
                .iter()
                .find(|e| e.name == ".env")
                .expect(".env present");
            assert!(hidden_entry.is_hidden);
        });
    }

    #[test]
    fn returns_cancelled_when_token_is_already_triggered() {
        block_on(async {
            let tmp = TestDir::new();
            let fs = LocalFs::new();
            let cancel = CancellationToken::new();
            cancel.cancel();

            let res = fs.list_dir(&tmp.0, 1, cancel).await;
            assert!(matches!(res, Err(FsError::Cancelled)));
        });
    }

    #[test]
    fn returns_not_found_for_missing_directory() {
        block_on(async {
            let fs = LocalFs::new();
            let missing = PathBuf::from("/path/that/definitely/does/not/exist_vagnarok_999");
            let res = fs.list_dir(&missing, 1, CancellationToken::new()).await;
            assert!(matches!(res, Err(FsError::NotFound(_))));
        });
    }

    #[test]
    fn discovers_user_places_and_volume_space() {
        block_on(async {
            let places = user_places();
            assert!(places.home.exists());

            let fs = LocalFs::new();
            let drives = fs.list_drives().await.expect("list_drives ok");
            #[cfg(target_os = "linux")]
            assert!(!drives.is_empty());
            #[cfg(not(target_os = "linux"))]
            let _ = drives;

            let space = fs
                .volume_space(&places.home)
                .await
                .expect("volume_space ok");
            #[cfg(target_os = "linux")]
            assert!(space.is_some());
            #[cfg(not(target_os = "linux"))]
            let _ = space;
        });
    }

    #[test]
    fn reads_extra_info_and_updates_readonly_property() {
        block_on(async {
            let tmp = TestDir::new();
            let file = tmp.0.join("sample.txt");
            std::fs::write(&file, b"hello").expect("write file");

            let extra = read_entry_extra_info(file.clone()).await;
            assert!(extra.symlink_target.is_none());

            apply_entry_properties(
                file.clone(),
                PropertyPatch {
                    readonly: Some(true),
                    hidden: None,
                    posix_mode: None,
                    recursive: false,
                },
            )
            .await
            .expect("set readonly");
            let updated_extra = read_entry_extra_info(file.clone()).await;
            assert!(updated_extra.is_readonly);

            apply_entry_properties(
                file.clone(),
                PropertyPatch {
                    readonly: Some(false),
                    hidden: None,
                    posix_mode: None,
                    recursive: false,
                },
            )
            .await
            .expect("clear readonly");
            let cleared_extra = read_entry_extra_info(file.clone()).await;
            assert!(!cleared_extra.is_readonly);

            let entry = stat_entry(file).await.expect("stat_entry");
            assert_eq!(entry.name, "sample.txt");
            assert_eq!(entry.size_bytes, 5);
        });
    }

    #[test]
    fn resolves_trash_place_and_virtual_trash_listing() {
        let places = user_places();
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        {
            assert_eq!(
                places.trash,
                Some(PathBuf::from(fm_core::VIRTUAL_TRASH_PATH))
            );
            assert!(is_virtual_trash_path(places.trash.as_deref().unwrap()));
        }
        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        let _ = places;
    }

    #[test]
    fn allows_renaming_and_deleting_archive_files_while_protecting_inner_entries() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!(
            "vagnarok_arch_ops_perm_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).expect("create temp dir");
        let zip_path = root.join("sample.7z");
        std::fs::write(&zip_path, b"not-empty").expect("write archive file");
        let inner_virtual = zip_path.join("folder/inside.txt");

        assert!(!archive::is_inside_archive_path(&zip_path));
        assert!(archive::is_inside_archive_path(&inner_virtual));

        let rt = tokio::runtime::Runtime::new().expect("rt");
        let fs = LocalFs::new();
        rt.block_on(async {
            // Entradas virtuais dentro do arquivo compactado continuam somente leitura.
            assert!(
                fs.move_to_trash(std::slice::from_ref(&inner_virtual))
                    .await
                    .is_err()
            );
            assert!(fs.delete_permanent(&[inner_virtual]).await.is_err());

            // O próprio arquivo compactado em disco pode ser renomeado e excluído normalmente.
            let renamed = root.join("renamed.7z");
            fs.rename(&zip_path, &renamed)
                .await
                .expect("rename archive file");
            assert!(renamed.exists());

            fs.delete_permanent(std::slice::from_ref(&renamed))
                .await
                .expect("delete archive file");
            assert!(!renamed.exists());
        });

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn parses_xdg_desktop_dir_entries() {
        let home = Path::new("/home/vagnarok");
        let sample = "# comment\nXDG_DOWNLOAD_DIR=\"$HOME/Downloads\"\nXDG_DESKTOP_DIR=\"$HOME/Área de Trabalho\"\n";
        assert_eq!(
            parse_xdg_desktop_dir(sample, home),
            Some(PathBuf::from("/home/vagnarok/Área de Trabalho"))
        );
        assert_eq!(
            parse_xdg_desktop_dir("XDG_DESKTOP_DIR=\"/custom/desktop\"\n", home),
            Some(PathBuf::from("/custom/desktop"))
        );
    }

    #[test]
    fn creates_shortcuts_for_files_folders_and_handles_collisions() {
        block_on(async {
            let src_dir = TestDir::new();
            let dst_dir = TestDir::new();

            let file_path = src_dir.0.join("report.pdf");
            let folder_path = src_dir.0.join("Project.v2");
            let archive_path = src_dir.0.join("backup.zip");
            std::fs::write(&file_path, b"pdf-bytes").expect("write file");
            std::fs::create_dir(&folder_path).expect("mkdir folder");
            std::fs::write(&archive_path, b"zip-bytes").expect("write archive");

            let fs = LocalFs::new();

            // Rejeita entradas virtuais e dentro de arquivos compactados.
            let inner = archive_path.join("nested.txt");
            assert!(fs.create_shortcuts(&[inner], &dst_dir.0).await.is_err());
            assert!(
                fs.create_shortcuts(&[PathBuf::from(fm_core::VIRTUAL_TRASH_PATH)], &dst_dir.0)
                    .await
                    .is_err()
            );

            // Cria atalhos para arquivo, pasta e arquivo compactado real em outro diretório.
            let created = fs
                .create_shortcuts(
                    &[file_path.clone(), folder_path.clone(), archive_path.clone()],
                    &dst_dir.0,
                )
                .await
                .expect("create shortcuts in dest_dir");
            assert_eq!(created.len(), 3);
            for link_path in &created {
                assert!(
                    std::fs::symlink_metadata(link_path).is_ok(),
                    "atalho deveria existir em {}",
                    link_path.display()
                );
            }

            // Colisão: criar novamente no mesmo destino gera nome único sem sobrescrever.
            let second = fs
                .create_shortcuts(std::slice::from_ref(&file_path), &dst_dir.0)
                .await
                .expect("create colliding shortcut");
            assert_eq!(second.len(), 1);
            assert_ne!(second[0], created[0]);
            assert!(std::fs::symlink_metadata(&second[0]).is_ok());

            // Criar atalho na mesma pasta do alvo gera nome único distinto.
            let here = fs
                .create_shortcuts(std::slice::from_ref(&file_path), &src_dir.0)
                .await
                .expect("create shortcut here");
            assert_eq!(here.len(), 1);
            assert_ne!(here[0], file_path);

            #[cfg(target_os = "linux")]
            {
                assert!(
                    std::fs::symlink_metadata(&created[0])
                        .expect("lstat file link")
                        .file_type()
                        .is_symlink()
                );
                assert!(
                    std::fs::symlink_metadata(&created[1])
                        .expect("lstat dir link")
                        .file_type()
                        .is_symlink()
                );
                // Também evita sobrescrever symlink quebrado existente no destino.
                let broken_target = src_dir.0.join("deleted_target.txt");
                let broken_slot = dst_dir.0.join("notes.txt");
                std::os::unix::fs::symlink(&broken_target, &broken_slot)
                    .expect("create broken symlink");
                let real_notes = src_dir.0.join("notes.txt");
                std::fs::write(&real_notes, b"real").expect("write real notes");
                let notes_link = fs
                    .create_shortcuts(&[real_notes], &dst_dir.0)
                    .await
                    .expect("avoid overwriting broken symlink");
                assert_ne!(notes_link[0], broken_slot);
                assert_eq!(
                    std::fs::read_link(&broken_slot).expect("broken link untouched"),
                    broken_target
                );
            }

            #[cfg(target_os = "windows")]
            {
                assert_eq!(created[0].extension().and_then(|e| e.to_str()), Some("lnk"));
                assert_eq!(created[1].extension().and_then(|e| e.to_str()), Some("lnk"));
            }
        });
    }

    #[test]
    fn blocks_deleting_or_trashing_locked_or_nonempty_vaults_and_parent_folders() {
        block_on(async {
            let root = TestDir::new();
            let fs = LocalFs::new();
            let parent_dir = root.0.join("PastaPai");
            std::fs::create_dir_all(&parent_dir).expect("mkdir parent");
            let vault_root = parent_dir.join("Sigiloso.vault");

            fs.vaults
                .create_vault(
                    &vault_root,
                    "Pass@Vault#99",
                    fm_core::VaultAutoLock::Minutes5,
                )
                .expect("create vault");
            let sample = root.0.join("segredo.txt");
            std::fs::write(&sample, b"conteudo confidencial").expect("write sample");
            fs.vaults
                .import_host_file(
                    &vault_root,
                    "segredo.txt",
                    &sample,
                    &CancellationToken::new(),
                )
                .expect("import sample");

            // 1) Cofre desbloqueado COM arquivo dentro não pode ser excluído nem enviado à Lixeira.
            assert!(matches!(
                fs.delete_permanent(std::slice::from_ref(&vault_root)).await,
                Err(FsError::VaultProtected { locked: false, .. })
            ));
            assert!(matches!(
                fs.move_to_trash(std::slice::from_ref(&vault_root)).await,
                Err(FsError::VaultProtected { locked: false, .. })
            ));
            // Pasta pai contendo um cofre protegido também é bloqueada.
            assert!(matches!(
                fs.delete_permanent(std::slice::from_ref(&parent_dir)).await,
                Err(FsError::VaultProtected { locked: false, .. })
            ));
            assert!(vault_root.exists());

            // 2) Cofre bloqueado não pode ser excluído mesmo sem saber o conteúdo.
            fs.vaults.lock_vault(&vault_root);
            assert!(matches!(
                fs.delete_permanent(std::slice::from_ref(&vault_root)).await,
                Err(FsError::VaultProtected { locked: true, .. })
            ));
            assert!(matches!(
                fs.move_to_trash(std::slice::from_ref(&parent_dir)).await,
                Err(FsError::VaultProtected { locked: true, .. })
            ));

            // 3) Após desbloquear, excluir o arquivo interno é permitido e, vazio, pode remover a casca do cofre.
            fs.vaults
                .unlock_vault(&vault_root, "Pass@Vault#99", None)
                .expect("unlock vault");
            fs.delete_permanent(&[vault_root.join("segredo.txt")])
                .await
                .expect("delete inner file while unlocked");
            fs.delete_permanent(std::slice::from_ref(&vault_root))
                .await
                .expect("delete empty unlocked vault");
            assert!(!vault_root.exists());
        });
    }

    #[test]
    fn write_bytes_updates_local_file_and_rejects_vault_or_archive() {
        block_on(async {
            let root = TestDir::new();
            let fs = LocalFs::new();

            let file_path = root.0.join("notas.txt");
            std::fs::write(&file_path, b"versao 1").expect("seed file");

            fs.write_bytes(&file_path, b"versao 2\neditada".to_vec())
                .await
                .expect("atomic local write succeeds");
            let content = std::fs::read_to_string(&file_path).expect("read back");
            assert_eq!(content, "versao 2\neditada");

            // Dentro de cofre .vault deve ser sempre recusado (somente leitura no QuickLook).
            let vault_root = root.0.join("MeuCofre.vault");
            fs.vaults
                .create_vault(
                    &vault_root,
                    "Vault#Key123",
                    fm_core::VaultAutoLock::Minutes5,
                )
                .expect("create vault");
            let vault_inner = vault_root.join("segredo.txt");
            assert!(matches!(
                fs.write_bytes(&vault_inner, b"nao pode".to_vec()).await,
                Err(FsError::PermissionDenied(_))
            ));

            // Dentro de compactado (.zip) deve ser recusado.
            let zip_file = root.0.join("pacote.zip");
            std::fs::write(&zip_file, b"PK\x05\x06").expect("seed zip file");
            let zip_inner = zip_file.join("readme.txt");
            assert!(matches!(
                fs.write_bytes(&zip_inner, b"nao pode".to_vec()).await,
                Err(FsError::PermissionDenied(_))
            ));
        });
    }
}
