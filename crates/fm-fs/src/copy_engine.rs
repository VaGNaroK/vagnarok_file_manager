//! Engine assíncrono e cancelável para cópia, movimentação, conflitos e progresso em streaming.

use std::ffi::{OsStr, OsString};
use std::fs::OpenOptions;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use std::sync::Arc;

use compact_str::CompactString;
use fm_core::{ConflictPolicy, CopyMode, FsError, JobProgress, JobState, resolve_vault_subpath};
use tokio::sync::mpsc::UnboundedSender;
use tokio_util::sync::CancellationToken;

use crate::map_io_err;
#[cfg(any(target_os = "linux", target_os = "windows"))]
use crate::platform;
use crate::vault::VaultSessionManager;

const COPY_CHUNK_BYTES: usize = 16 * 1024 * 1024;
const STREAM_BUF_BYTES: usize = 2 * 1024 * 1024;
const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(60);

/// Executa transferência (cópia ou movimentação) de `sources` para `dest_dir` emitindo progresso.
pub async fn run_transfer_job(
    job_id: u64,
    mode: CopyMode,
    sources: Vec<PathBuf>,
    dest_dir: PathBuf,
    policy: ConflictPolicy,
    cancel: CancellationToken,
    progress_tx: UnboundedSender<JobProgress>,
) -> Result<(), FsError> {
    run_transfer_job_with_vaults(
        job_id,
        mode,
        sources,
        dest_dir,
        policy,
        cancel,
        progress_tx,
        None,
    )
    .await
}

/// Variante de [`run_transfer_job`] com suporte transparente a entrada/saída de cofres criptografados.
#[allow(clippy::too_many_arguments)]
pub async fn run_transfer_job_with_vaults(
    job_id: u64,
    mode: CopyMode,
    sources: Vec<PathBuf>,
    dest_dir: PathBuf,
    policy: ConflictPolicy,
    cancel: CancellationToken,
    progress_tx: UnboundedSender<JobProgress>,
    vaults: Option<Arc<VaultSessionManager>>,
) -> Result<(), FsError> {
    tokio::task::spawn_blocking(move || {
        let dest_in_vault = resolve_vault_subpath(&dest_dir).is_some();
        let src_in_vault = sources
            .iter()
            .any(|s| resolve_vault_subpath(s).is_some_and(|(_, rel)| !rel.as_os_str().is_empty()));
        if dest_in_vault || src_in_vault {
            let Some(vaults) = vaults else {
                return Err(FsError::VaultLocked(dest_dir));
            };
            return transfer_with_vaults_blocking(
                job_id,
                mode,
                &sources,
                &dest_dir,
                policy,
                &cancel,
                &progress_tx,
                &vaults,
            );
        }
        if mode == CopyMode::Move
            && let Some(vaults) = vaults.as_ref()
        {
            for s in &sources {
                if fm_core::is_vault_root_dir(s) && vaults.is_unlocked(s) {
                    vaults.lock_vault(s);
                }
            }
        }
        transfer_blocking(
            job_id,
            mode,
            &sources,
            &dest_dir,
            policy,
            &cancel,
            &progress_tx,
        )
    })
    .await
    .map_err(|err| FsError::Io {
        path: PathBuf::new(),
        message: format!("falha na tarefa de transferência: {err}"),
    })?
}

#[allow(clippy::too_many_arguments)]
fn transfer_with_vaults_blocking(
    job_id: u64,
    mode: CopyMode,
    sources: &[PathBuf],
    dest_dir: &Path,
    policy: ConflictPolicy,
    cancel: &CancellationToken,
    progress_tx: &UnboundedSender<JobProgress>,
    vaults: &VaultSessionManager,
) -> Result<(), FsError> {
    let (bytes_total, items_total) = measure_mixed_sources(sources, vaults, cancel)?;
    let mut ctx = TransferContext {
        job_id,
        mode,
        bytes_done: 0,
        bytes_total,
        items_done: 0,
        items_total,
        last_emit: None,
        cancel,
        progress_tx,
        written_files: Vec::new(),
    };
    ctx.emit(dest_dir, JobState::Running);

    for src in sources {
        if cancel.is_cancelled() {
            ctx.emit(src, JobState::Cancelled);
            return Err(FsError::Cancelled);
        }
        let Some(file_name) = src.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            continue;
        };
        let src_vault = resolve_vault_subpath(src).filter(|(_, rel)| !rel.as_os_str().is_empty());
        let dst_vault = resolve_vault_subpath(dest_dir);

        match (src_vault, dst_vault) {
            (None, Some((dst_root, dst_rel))) => {
                // Host -> Cofre
                let target_rel = if policy == ConflictPolicy::RenameAuto {
                    vaults.next_available_rel_path(&dst_root, &dst_rel, &file_name)?
                } else if dst_rel.as_os_str().is_empty() {
                    file_name
                } else {
                    format!("{}/{file_name}", dst_rel.to_string_lossy())
                };
                import_host_tree_into_vault(src, &dst_root, &target_rel, vaults, cancel, &mut ctx)?;
                if mode == CopyMode::Move {
                    if src.is_dir() {
                        std::fs::remove_dir_all(src).map_err(|e| map_io_err(src, e))?;
                    } else {
                        std::fs::remove_file(src).map_err(|e| map_io_err(src, e))?;
                    }
                }
            }
            (Some((src_root, src_rel)), None) => {
                // Cofre -> Host
                let effective_policy = if policy == ConflictPolicy::RenameAuto {
                    ConflictPolicy::RenameAuto
                } else {
                    policy
                };
                let Some(host_target) =
                    resolve_target_path(dest_dir, OsStr::new(&file_name), effective_policy)?
                else {
                    continue;
                };
                export_vault_tree_to_host(
                    &src_root,
                    &src_rel,
                    &host_target,
                    vaults,
                    cancel,
                    true,
                    &mut ctx,
                )?;
                if mode == CopyMode::Move {
                    vaults.delete_rel(&src_root, &[src_rel])?;
                }
            }
            (Some((src_root, src_rel)), Some((dst_root, dst_rel))) => {
                if src_root == dst_root && mode == CopyMode::Move && src.parent() == Some(dest_dir)
                {
                    ctx.items_done += 1;
                    ctx.emit(src, JobState::Running);
                    continue;
                }
                let use_rename_auto =
                    policy == ConflictPolicy::RenameAuto || src.parent() == Some(dest_dir);
                let target_rel = if use_rename_auto {
                    vaults.next_available_rel_path(&dst_root, &dst_rel, &file_name)?
                } else if dst_rel.as_os_str().is_empty() {
                    file_name
                } else {
                    format!("{}/{file_name}", dst_rel.to_string_lossy())
                };
                if src_root == dst_root && mode == CopyMode::Move {
                    vaults.rename_rel(&src_root, &src_rel, Path::new(&target_rel))?;
                    ctx.items_done += 1;
                    ctx.emit(src, JobState::Running);
                } else {
                    let stage_dir = std::env::temp_dir().join(format!(
                        "vagnarok_vault_xfer_{}_{}",
                        std::process::id(),
                        job_id
                    ));
                    let _ = std::fs::create_dir_all(&stage_dir);
                    let stage_item =
                        stage_dir.join(src.file_name().unwrap_or_else(|| OsStr::new("item")));
                    let res = (|| -> Result<(), FsError> {
                        export_vault_tree_to_host(
                            &src_root,
                            &src_rel,
                            &stage_item,
                            vaults,
                            cancel,
                            false,
                            &mut ctx,
                        )?;
                        import_host_tree_into_vault(
                            &stage_item,
                            &dst_root,
                            &target_rel,
                            vaults,
                            cancel,
                            &mut ctx,
                        )?;
                        if mode == CopyMode::Move {
                            vaults.delete_rel(&src_root, &[src_rel])?;
                        }
                        Ok(())
                    })();
                    let _ = std::fs::remove_dir_all(&stage_dir);
                    res?;
                }
            }
            (None, None) => {}
        }
    }

    ctx.emit(dest_dir, JobState::Syncing);
    let sync_root = resolve_vault_subpath(dest_dir)
        .map(|(root, _)| root)
        .unwrap_or_else(|| dest_dir.to_path_buf());
    sync_destination_storage(&sync_root, &ctx.written_files);
    ctx.emit(dest_dir, JobState::Completed);
    Ok(())
}

fn import_host_tree_into_vault(
    host_path: &Path,
    vault_root: &Path,
    rel_target: &str,
    vaults: &VaultSessionManager,
    cancel: &CancellationToken,
    ctx: &mut TransferContext<'_>,
) -> Result<(), FsError> {
    if cancel.is_cancelled() {
        return Err(FsError::Cancelled);
    }
    let meta = std::fs::symlink_metadata(host_path).map_err(|e| map_io_err(host_path, e))?;
    if meta.file_type().is_symlink() {
        // Dentro de cofres `.vault`, importa o arquivo alvo se for regular e ignora links quebrados/de pasta.
        if let Ok(target_meta) = std::fs::metadata(host_path)
            && target_meta.is_file()
        {
            vaults.import_host_file_with_progress(
                vault_root,
                rel_target,
                host_path,
                cancel,
                &mut |chunk| {
                    ctx.bytes_done = ctx.bytes_done.saturating_add(chunk);
                    ctx.emit(host_path, JobState::Running);
                },
            )?;
        }
        ctx.items_done += 1;
        ctx.emit(host_path, JobState::Running);
        return Ok(());
    }
    if meta.is_dir() {
        vaults.create_rel_dir(vault_root, rel_target)?;
        ctx.items_done += 1;
        ctx.emit(host_path, JobState::Running);
        let rd = std::fs::read_dir(host_path).map_err(|e| map_io_err(host_path, e))?;
        for entry_res in rd {
            let entry = entry_res.map_err(|e| map_io_err(host_path, e))?;
            let child_name = entry.file_name().to_string_lossy().into_owned();
            let child_rel = format!("{rel_target}/{child_name}");
            import_host_tree_into_vault(
                &entry.path(),
                vault_root,
                &child_rel,
                vaults,
                cancel,
                ctx,
            )?;
        }
        Ok(())
    } else {
        vaults.import_host_file_with_progress(
            vault_root,
            rel_target,
            host_path,
            cancel,
            &mut |chunk| {
                ctx.bytes_done = ctx.bytes_done.saturating_add(chunk);
                ctx.emit(host_path, JobState::Running);
            },
        )?;
        ctx.items_done += 1;
        ctx.emit(host_path, JobState::Running);
        Ok(())
    }
}

fn export_vault_tree_to_host(
    vault_root: &Path,
    rel_src: &Path,
    host_target: &Path,
    vaults: &VaultSessionManager,
    cancel: &CancellationToken,
    track_progress: bool,
    ctx: &mut TransferContext<'_>,
) -> Result<(), FsError> {
    if cancel.is_cancelled() {
        return Err(FsError::Cancelled);
    }
    let (is_dir, _) = vaults.inspect_rel_entry(vault_root, rel_src)?;
    if is_dir {
        std::fs::create_dir_all(host_target).map_err(|e| map_io_err(host_target, e))?;
        if track_progress {
            ctx.items_done += 1;
            ctx.emit(host_target, JobState::Running);
        }
        let items = vaults.list_rel_subtree(vault_root, rel_src)?;
        for (sub_rel, sub_is_dir, _) in items {
            if cancel.is_cancelled() {
                return Err(FsError::Cancelled);
            }
            let sub_host = host_target.join(&sub_rel);
            let full_rel = rel_src.join(&sub_rel);
            if sub_is_dir {
                std::fs::create_dir_all(&sub_host).map_err(|e| map_io_err(&sub_host, e))?;
            } else {
                if track_progress {
                    vaults.export_file_to_host_with_progress(
                        vault_root,
                        &full_rel,
                        &sub_host,
                        cancel,
                        &mut |chunk| {
                            ctx.bytes_done = ctx.bytes_done.saturating_add(chunk);
                            ctx.emit(&sub_host, JobState::Running);
                        },
                    )?;
                } else {
                    vaults.export_file_to_host(vault_root, &full_rel, &sub_host, cancel)?;
                }
                ctx.record_written_file(&sub_host);
            }
            if track_progress {
                ctx.items_done += 1;
                ctx.emit(&sub_host, JobState::Running);
            }
        }
        Ok(())
    } else {
        if track_progress {
            vaults.export_file_to_host_with_progress(
                vault_root,
                rel_src,
                host_target,
                cancel,
                &mut |chunk| {
                    ctx.bytes_done = ctx.bytes_done.saturating_add(chunk);
                    ctx.emit(host_target, JobState::Running);
                },
            )?;
            ctx.items_done += 1;
            ctx.emit(host_target, JobState::Running);
        } else {
            vaults.export_file_to_host(vault_root, rel_src, host_target, cancel)?;
        }
        ctx.record_written_file(host_target);
        Ok(())
    }
}

fn measure_mixed_sources(
    sources: &[PathBuf],
    vaults: &VaultSessionManager,
    cancel: &CancellationToken,
) -> Result<(u64, usize), FsError> {
    let mut total_bytes = 0u64;
    let mut total_items = 0usize;
    for src in sources {
        if cancel.is_cancelled() {
            return Err(FsError::Cancelled);
        }
        if let Some((vault_root, rel)) =
            resolve_vault_subpath(src).filter(|(_, rel)| !rel.as_os_str().is_empty())
        {
            let (is_dir, size_bytes) = vaults.inspect_rel_entry(&vault_root, &rel)?;
            if is_dir {
                total_items += 1;
                for (_, sub_is_dir, sub_size) in vaults.list_rel_subtree(&vault_root, &rel)? {
                    total_items += 1;
                    if !sub_is_dir {
                        total_bytes = total_bytes.saturating_add(sub_size);
                    }
                }
            } else {
                total_items += 1;
                total_bytes = total_bytes.saturating_add(size_bytes);
            }
        } else {
            let (b, i) = measure_single_tree(src, cancel)?;
            total_bytes = total_bytes.saturating_add(b);
            total_items += i;
        }
    }
    Ok((total_bytes, total_items))
}

struct TransferContext<'a> {
    job_id: u64,
    mode: CopyMode,
    bytes_done: u64,
    bytes_total: u64,
    items_done: usize,
    items_total: usize,
    last_emit: Option<Instant>,
    cancel: &'a CancellationToken,
    progress_tx: &'a UnboundedSender<JobProgress>,
    written_files: Vec<PathBuf>,
}

impl TransferContext<'_> {
    fn record_written_file(&mut self, path: &Path) {
        if self.written_files.len() < 512 {
            self.written_files.push(path.to_path_buf());
        }
    }

    fn emit(&mut self, current_item: &Path, state: JobState) {
        let is_terminal = !matches!(state, JobState::Running);
        let now = Instant::now();
        if !is_terminal
            && let Some(prev) = self.last_emit
            && now.duration_since(prev) < PROGRESS_EMIT_INTERVAL
        {
            return;
        }
        self.last_emit = Some(now);
        let name = current_item
            .file_name()
            .map(|n| CompactString::from(n.to_string_lossy().as_ref()))
            .unwrap_or_default();
        let _ = self.progress_tx.send(JobProgress {
            job_id: self.job_id,
            mode: self.mode,
            bytes_done: self.bytes_done,
            bytes_total: self.bytes_total,
            items_done: self.items_done,
            items_total: self.items_total,
            current_item: name,
            state,
        });
    }
}

fn transfer_blocking(
    job_id: u64,
    mode: CopyMode,
    sources: &[PathBuf],
    dest_dir: &Path,
    policy: ConflictPolicy,
    cancel: &CancellationToken,
    progress_tx: &UnboundedSender<JobProgress>,
) -> Result<(), FsError> {
    if cancel.is_cancelled() {
        return Err(FsError::Cancelled);
    }

    let (bytes_total, items_total) = measure_sources(sources, cancel)?;
    let mut ctx = TransferContext {
        job_id,
        mode,
        bytes_done: 0,
        bytes_total,
        items_done: 0,
        items_total,
        last_emit: None,
        cancel,
        progress_tx,
        written_files: Vec::new(),
    };

    ctx.emit(dest_dir, JobState::Running);

    for src in sources {
        if ctx.cancel.is_cancelled() {
            ctx.emit(src, JobState::Cancelled);
            return Err(FsError::Cancelled);
        }

        if let Err(err) = transfer_top_level_item(src, dest_dir, policy, &mut ctx) {
            let state = if matches!(err, FsError::Cancelled) {
                JobState::Cancelled
            } else {
                JobState::Failed(err.to_string())
            };
            ctx.emit(src, state);
            return Err(err);
        }
    }

    ctx.emit(dest_dir, JobState::Syncing);
    sync_destination_storage(dest_dir, &ctx.written_files);
    ctx.emit(dest_dir, JobState::Completed);
    Ok(())
}

fn transfer_top_level_item(
    src: &Path,
    dest_dir: &Path,
    policy: ConflictPolicy,
    ctx: &mut TransferContext<'_>,
) -> Result<(), FsError> {
    let Some(file_name) = src.file_name() else {
        return Err(FsError::Io {
            path: src.to_path_buf(),
            message: "caminho de origem sem nome de arquivo".to_owned(),
        });
    };

    if src.is_dir() && dest_dir.starts_with(src) {
        return Err(FsError::Io {
            path: dest_dir.to_path_buf(),
            message: "não é possível copiar ou mover uma pasta para dentro dela mesma".to_owned(),
        });
    }

    // Caso o usuário cole no mesmo diretório no modo Recortar, evita apagar a própria origem.
    if ctx.mode == CopyMode::Move && src.parent() == Some(dest_dir) {
        let count = measure_single_tree(src, ctx.cancel)?;
        ctx.bytes_done = ctx.bytes_done.saturating_add(count.0);
        ctx.items_done += count.1;
        ctx.emit(src, JobState::Running);
        return Ok(());
    }

    let effective_policy = if ctx.mode == CopyMode::Copy && src.parent() == Some(dest_dir) {
        ConflictPolicy::RenameAuto
    } else {
        policy
    };

    let Some(target) = resolve_target_path(dest_dir, file_name, effective_policy)? else {
        return Ok(());
    };

    if ctx.mode == CopyMode::Move {
        match std::fs::rename(src, &target) {
            Ok(()) => {
                let (bytes, items) = measure_single_tree(&target, ctx.cancel)?;
                ctx.bytes_done = ctx.bytes_done.saturating_add(bytes);
                ctx.items_done += items;
                ctx.emit(&target, JobState::Running);
                return Ok(());
            }
            Err(err) if is_cross_device(&err) => {
                // Fallback para cópia entre volumes + remoção da origem.
                copy_tree(src, &target, effective_policy, ctx)?;
                remove_source_tree(src)?;
                return Ok(());
            }
            Err(err) => return Err(map_io_err(src, err)),
        }
    }

    copy_tree(src, &target, effective_policy, ctx)
}

fn copy_tree(
    src: &Path,
    dst: &Path,
    policy: ConflictPolicy,
    ctx: &mut TransferContext<'_>,
) -> Result<(), FsError> {
    if ctx.cancel.is_cancelled() {
        return Err(FsError::Cancelled);
    }

    let meta = std::fs::symlink_metadata(src).map_err(|e| map_io_err(src, e))?;
    if meta.file_type().is_symlink() {
        return copy_symlink(src, dst, policy, ctx);
    }
    if meta.is_dir() {
        std::fs::create_dir_all(dst).map_err(|e| map_io_err(dst, e))?;
        ctx.items_done += 1;
        ctx.emit(dst, JobState::Running);

        let entries = std::fs::read_dir(src).map_err(|e| map_io_err(src, e))?;
        for entry_res in entries {
            if ctx.cancel.is_cancelled() {
                return Err(FsError::Cancelled);
            }
            let entry = entry_res.map_err(|e| map_io_err(src, e))?;
            let child_src = entry.path();
            let child_name = entry.file_name();
            if let Some(child_dst) = resolve_target_path(dst, &child_name, policy)? {
                copy_tree(&child_src, &child_dst, policy, ctx)?;
            }
        }
        return Ok(());
    }

    if !meta.is_file() {
        // Ignora arquivos especiais (FIFOs/sockets/dispositivos) para não travar nem abortar a cópia.
        ctx.items_done += 1;
        ctx.emit(dst, JobState::Running);
        return Ok(());
    }

    copy_single_file(src, dst, policy, ctx)?;
    ctx.record_written_file(dst);
    ctx.items_done += 1;
    ctx.emit(dst, JobState::Running);
    Ok(())
}

fn copy_symlink(
    src: &Path,
    dst: &Path,
    policy: ConflictPolicy,
    ctx: &mut TransferContext<'_>,
) -> Result<(), FsError> {
    let link_target = std::fs::read_link(src).map_err(|e| map_io_err(src, e))?;

    if path_exists_no_follow(dst) {
        match policy {
            ConflictPolicy::Skip => {
                ctx.items_done += 1;
                ctx.emit(dst, JobState::Running);
                return Ok(());
            }
            ConflictPolicy::Overwrite => {
                remove_existing_target(dst)?;
            }
            ConflictPolicy::RenameAuto => {}
        }
    }

    match create_symlink_native(&link_target, src, dst) {
        Ok(()) => {
            ctx.items_done += 1;
            ctx.emit(dst, JobState::Running);
            Ok(())
        }
        Err(err) if is_symlink_unsupported_err(&err) => {
            // Destino sem suporte a symlinks (ex.: FAT32/exFAT/NTFS restrito ou Windows sem privilégio):
            // se o alvo existir e for arquivo regular, copia o arquivo; links quebrados/de pasta não abortam a cópia.
            if let Ok(target_meta) = std::fs::metadata(src)
                && target_meta.is_file()
            {
                copy_single_file(src, dst, policy, ctx)?;
                ctx.record_written_file(dst);
            }
            ctx.items_done += 1;
            ctx.emit(dst, JobState::Running);
            Ok(())
        }
        Err(err) => Err(map_io_err(dst, err)),
    }
}

fn create_symlink_native(link_target: &Path, src: &Path, dst: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let _ = src;
        std::os::unix::fs::symlink(link_target, dst)
    }
    #[cfg(windows)]
    {
        let target_is_dir = std::fs::metadata(src).map(|m| m.is_dir()).unwrap_or(false);
        if target_is_dir {
            std::os::windows::fs::symlink_dir(link_target, dst)
        } else {
            std::os::windows::fs::symlink_file(link_target, dst)
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (link_target, src, dst);
        Err(std::io::Error::new(
            ErrorKind::Unsupported,
            "symlinks não suportados nesta plataforma",
        ))
    }
}

fn is_symlink_unsupported_err(err: &std::io::Error) -> bool {
    if matches!(
        err.kind(),
        ErrorKind::PermissionDenied | ErrorKind::Unsupported
    ) {
        return true;
    }
    #[cfg(unix)]
    {
        matches!(
            err.raw_os_error(),
            Some(1 | 22 | 38 | 95) // EPERM, EINVAL, ENOSYS, EOPNOTSUPP
        )
    }
    #[cfg(windows)]
    {
        matches!(
            err.raw_os_error(),
            Some(5 | 50 | 1314) // ACCESS_DENIED, NOT_SUPPORTED, PRIVILEGE_NOT_HELD
        )
    }
    #[cfg(not(any(unix, windows)))]
    {
        false
    }
}

fn remove_existing_target(path: &Path) -> Result<(), FsError> {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return Ok(());
    };
    if meta.is_dir() && !meta.file_type().is_symlink() {
        std::fs::remove_dir_all(path).map_err(|e| map_io_err(path, e))
    } else {
        if meta.permissions().readonly() {
            let mut perms = meta.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(false);
            let _ = std::fs::set_permissions(path, perms);
        }
        std::fs::remove_file(path).map_err(|e| map_io_err(path, e))
    }
}

fn path_exists_no_follow(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

fn copy_single_file(
    src: &Path,
    dst: &Path,
    policy: ConflictPolicy,
    ctx: &mut TransferContext<'_>,
) -> Result<(), FsError> {
    if policy == ConflictPolicy::Overwrite
        && let Ok(meta) = std::fs::symlink_metadata(dst)
        && (meta.file_type().is_symlink() || meta.permissions().readonly())
    {
        remove_existing_target(dst)?;
    }
    #[cfg(target_os = "windows")]
    {
        let base_done = ctx.bytes_done;
        let mut last_reported = 0u64;
        let job_id = ctx.job_id;
        let mode = ctx.mode;
        let bytes_total = ctx.bytes_total;
        let items_done = ctx.items_done;
        let items_total = ctx.items_total;
        let progress_tx = ctx.progress_tx;
        let cancel = ctx.cancel;
        let item_name = src
            .file_name()
            .map(|n| CompactString::from(n.to_string_lossy().as_ref()))
            .unwrap_or_default();

        let mut last_win_emit: Option<Instant> = None;
        let mut on_progress = |file_transferred: u64| {
            last_reported = file_transferred;
            let now = Instant::now();
            if let Some(prev) = last_win_emit
                && now.duration_since(prev) < PROGRESS_EMIT_INTERVAL
            {
                return;
            }
            last_win_emit = Some(now);
            let _ = progress_tx.send(JobProgress {
                job_id,
                mode,
                bytes_done: base_done.saturating_add(file_transferred),
                bytes_total,
                items_done,
                items_total,
                current_item: item_name.clone(),
                state: JobState::Running,
            });
        };

        if platform::copy_file_native(src, dst, cancel, &mut on_progress).is_ok() {
            let final_delta =
                last_reported.max(std::fs::metadata(dst).map(|m| m.len()).unwrap_or(0));
            ctx.bytes_done = base_done.saturating_add(final_delta);
            ctx.emit(src, JobState::Running);
            return Ok(());
        }
        if cancel.is_cancelled() {
            return Err(FsError::Cancelled);
        }
    }

    let mut in_opts = OpenOptions::new();
    in_opts.read(true);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::OpenOptionsExt;
        in_opts.share_mode(0x7);
    }
    let mut in_file = in_opts.open(src).map_err(|e| map_io_err(src, e))?;

    let mut out_file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(dst)
        .map_err(|e| map_io_err(dst, e))?;

    #[cfg(target_os = "linux")]
    if let Some(res) = platform::try_ficlone(&in_file, &out_file) {
        match res {
            Ok(()) => {
                let len = in_file.metadata().map(|m| m.len()).unwrap_or(0);
                ctx.bytes_done = ctx.bytes_done.saturating_add(len);
                ctx.emit(src, JobState::Running);
                return Ok(());
            }
            Err(err) => {
                drop(out_file);
                let _ = std::fs::remove_file(dst);
                return Err(map_io_err(dst, err));
            }
        }
    }

    #[cfg(target_os = "linux")]
    let mut use_zero_copy = true;

    let mut scratch = Vec::new();
    let mut total_written = 0u64;

    loop {
        if ctx.cancel.is_cancelled() {
            drop(out_file);
            let _ = std::fs::remove_file(dst);
            return Err(FsError::Cancelled);
        }

        #[cfg(target_os = "linux")]
        if use_zero_copy {
            match platform::try_copy_file_range_chunk(&in_file, &out_file, COPY_CHUNK_BYTES) {
                Some(Ok(0)) => break,
                Some(Ok(n)) => {
                    total_written += n as u64;
                    ctx.bytes_done = ctx.bytes_done.saturating_add(n as u64);
                    ctx.emit(src, JobState::Running);
                    continue;
                }
                Some(Err(err)) => {
                    let _ = std::fs::remove_file(dst);
                    return Err(map_io_err(dst, err));
                }
                None => {
                    // Kernel não suportou copy_file_range neste par de FDs; continua em streaming.
                    use_zero_copy = false;
                }
            }
        }

        let _ = COPY_CHUNK_BYTES;
        if scratch.is_empty() {
            scratch.resize(STREAM_BUF_BYTES, 0);
        }
        let read_n = in_file.read(&mut scratch).map_err(|e| map_io_err(src, e))?;
        if read_n == 0 {
            break;
        }
        out_file
            .write_all(&scratch[..read_n])
            .map_err(|e| map_io_err(dst, e))?;
        total_written += read_n as u64;
        ctx.bytes_done = ctx.bytes_done.saturating_add(read_n as u64);
        if total_written.is_multiple_of((COPY_CHUNK_BYTES as u64).max(1)) {
            ctx.emit(src, JobState::Running);
        }
    }

    let _ = total_written;
    out_file.flush().map_err(|e| map_io_err(dst, e))
}

/// Força a descarga dos buffers do sistema operacional para o hardware de destino (pendrive/HD/SSD).
pub fn sync_destination_storage(dest_dir: &Path, written_files: &[PathBuf]) {
    let _ = dest_dir;
    #[cfg(target_os = "linux")]
    {
        if let Ok(dir_file) = std::fs::File::open(dest_dir)
            && rustix::fs::syncfs(&dir_file).is_ok()
        {
            return;
        }
    }
    for file_path in written_files {
        let mut opts = OpenOptions::new();
        opts.write(true);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::fs::OpenOptionsExt;
            opts.share_mode(0x7);
        }
        if let Ok(file) = opts.open(file_path) {
            let _ = file.sync_all();
        }
    }
    #[cfg(not(target_os = "windows"))]
    if let Ok(dir_file) = std::fs::File::open(dest_dir) {
        let _ = dir_file.sync_all();
    }
}

fn remove_source_tree(path: &Path) -> Result<(), FsError> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| map_io_err(path, e))?;
    if meta.is_dir() {
        std::fs::remove_dir_all(path).map_err(|e| map_io_err(path, e))
    } else {
        std::fs::remove_file(path).map_err(|e| map_io_err(path, e))
    }
}

fn resolve_target_path(
    dest_dir: &Path,
    file_name: &OsStr,
    policy: ConflictPolicy,
) -> Result<Option<PathBuf>, FsError> {
    let candidate = dest_dir.join(file_name);
    if !path_exists_no_follow(&candidate) {
        return Ok(Some(candidate));
    }

    match policy {
        ConflictPolicy::Overwrite => Ok(Some(candidate)),
        ConflictPolicy::Skip => Ok(None),
        ConflictPolicy::RenameAuto => {
            let path_name = Path::new(file_name);
            let stem = path_name
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| file_name.to_string_lossy().into_owned());
            let ext = path_name
                .extension()
                .map(|e| format!(".{}", e.to_string_lossy()))
                .unwrap_or_default();

            for idx in 1..=999 {
                let mut os = OsString::new();
                os.push(format!("{stem} ({idx}){ext}"));
                let alt = dest_dir.join(os);
                if !path_exists_no_follow(&alt) {
                    return Ok(Some(alt));
                }
            }
            Err(FsError::Io {
                path: candidate,
                message: "muitos conflitos de nome no destino".to_owned(),
            })
        }
    }
}

fn measure_sources(
    sources: &[PathBuf],
    cancel: &CancellationToken,
) -> Result<(u64, usize), FsError> {
    let mut total_bytes = 0u64;
    let mut total_items = 0usize;
    for src in sources {
        let (b, i) = measure_single_tree(src, cancel)?;
        total_bytes = total_bytes.saturating_add(b);
        total_items += i;
    }
    Ok((total_bytes, total_items))
}

fn measure_single_tree(path: &Path, cancel: &CancellationToken) -> Result<(u64, usize), FsError> {
    if cancel.is_cancelled() {
        return Err(FsError::Cancelled);
    }
    let meta = std::fs::symlink_metadata(path).map_err(|e| map_io_err(path, e))?;
    if !meta.is_dir() {
        return Ok((meta.len(), 1));
    }

    let mut total_bytes = 0u64;
    let mut total_items = 1usize;
    let read_dir = std::fs::read_dir(path).map_err(|e| map_io_err(path, e))?;
    for entry in read_dir.flatten() {
        if cancel.is_cancelled() {
            return Err(FsError::Cancelled);
        }
        if let Ok(ft) = entry.file_type()
            && !ft.is_dir()
        {
            let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
            total_bytes = total_bytes.saturating_add(len);
            total_items += 1;
            continue;
        }
        let (b, i) = measure_single_tree(&entry.path(), cancel)?;
        total_bytes = total_bytes.saturating_add(b);
        total_items += i;
    }
    Ok((total_bytes, total_items))
}

fn is_cross_device(err: &std::io::Error) -> bool {
    err.kind() == ErrorKind::CrossesDevices || err.raw_os_error() == Some(18)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let p = std::env::temp_dir().join(format!("vagnarok_copy_{tag}_{nanos}"));
        std::fs::create_dir_all(&p).expect("create temp root");
        p
    }

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(fut)
    }

    #[test]
    fn copies_directory_tree_with_auto_rename_and_progress() {
        block_on(async {
            let root = temp_root("tree");
            let src_dir = root.join("src_folder");
            let dst_dir = root.join("dst");
            std::fs::create_dir_all(src_dir.join("nested")).expect("mkdir");
            std::fs::write(src_dir.join("a.txt"), b"hello").expect("write a");
            std::fs::write(src_dir.join("nested/b.txt"), b"world!").expect("write b");
            std::fs::create_dir_all(&dst_dir).expect("mkdir dst");
            std::fs::create_dir_all(dst_dir.join("src_folder")).expect("existing conflict");

            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            run_transfer_job(
                1,
                CopyMode::Copy,
                vec![src_dir.clone()],
                dst_dir.clone(),
                ConflictPolicy::RenameAuto,
                CancellationToken::new(),
                tx,
            )
            .await
            .expect("copy succeeds");

            let copied = dst_dir.join("src_folder (1)");
            assert!(copied.join("a.txt").exists());
            assert_eq!(
                std::fs::read_to_string(copied.join("nested/b.txt")).expect("read b"),
                "world!"
            );

            let mut saw_syncing = false;
            let mut saw_completed = false;
            while let Ok(p) = rx.try_recv() {
                if p.state == JobState::Syncing {
                    saw_syncing = true;
                }
                if p.state == JobState::Completed {
                    saw_completed = true;
                }
            }
            let _ = std::fs::remove_dir_all(&root);
            assert!(saw_syncing);
            assert!(saw_completed);
        });
    }

    #[test]
    fn moves_file_cleanly_and_aborts_when_cancelled() {
        block_on(async {
            let root = temp_root("move_cancel");
            let src = root.join("report.txt");
            let dst_dir = root.join("target");
            std::fs::write(&src, b"data").expect("write");
            std::fs::create_dir_all(&dst_dir).expect("mkdir dst");

            let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
            run_transfer_job(
                2,
                CopyMode::Move,
                vec![src.clone()],
                dst_dir.clone(),
                ConflictPolicy::RenameAuto,
                CancellationToken::new(),
                tx,
            )
            .await
            .expect("move succeeds");

            assert!(!src.exists());
            assert!(dst_dir.join("report.txt").exists());

            let cancel = CancellationToken::new();
            cancel.cancel();
            let (tx2, _rx2) = tokio::sync::mpsc::unbounded_channel();
            let res = run_transfer_job(
                3,
                CopyMode::Copy,
                vec![dst_dir.join("report.txt")],
                root.clone(),
                ConflictPolicy::RenameAuto,
                cancel,
                tx2,
            )
            .await;

            let _ = std::fs::remove_dir_all(&root);
            assert!(matches!(res, Err(FsError::Cancelled)));
        });
    }

    #[test]
    fn vault_cross_transfer_same_dir_copy_and_move_roundtrip() {
        block_on(async {
            let root = temp_root("vault_xfer");
            let host_dir = root.join("host");
            let export_dir = root.join("export");
            std::fs::create_dir_all(&host_dir).expect("mkdir host");
            std::fs::create_dir_all(&export_dir).expect("mkdir export");
            std::fs::write(host_dir.join("contrato.txt"), b"sigilo").expect("write host file");

            let vault_root = root.join("Segredo.vault");
            let vaults = Arc::new(VaultSessionManager::new());
            vaults
                .create_vault(
                    &vault_root,
                    "Test@Vault#1",
                    fm_core::VaultAutoLock::Minutes5,
                )
                .expect("create vault");
            vaults
                .create_rel_dir(&vault_root, "Sub")
                .expect("create sub");

            // 1) Host -> Subpasta do cofre (verifica emissão de bytes_total > 0 e progresso real)
            let big_payload: Vec<u8> = (0..(150 * 1024)).map(|i| (i % 241) as u8).collect();
            std::fs::write(host_dir.join("grande.bin"), &big_payload).expect("write big file");
            let (tx1, mut rx1) = tokio::sync::mpsc::unbounded_channel();
            run_transfer_job_with_vaults(
                10,
                CopyMode::Copy,
                vec![host_dir.join("contrato.txt"), host_dir.join("grande.bin")],
                vault_root.join("Sub"),
                ConflictPolicy::RenameAuto,
                CancellationToken::new(),
                tx1,
                Some(Arc::clone(&vaults)),
            )
            .await
            .expect("host -> vault copy");
            let expected_total = 6 + big_payload.len() as u64;
            let mut max_seen_done = 0u64;
            let mut saw_total = 0u64;
            while let Ok(p) = rx1.try_recv() {
                saw_total = p.bytes_total;
                max_seen_done = max_seen_done.max(p.bytes_done);
            }
            assert_eq!(saw_total, expected_total);
            assert_eq!(max_seen_done, expected_total);

            // 2) Cópia na mesma subpasta dentro do cofre (Ctrl+C -> Ctrl+V) deve gerar `contrato (1).txt`.
            let (tx2, _rx2) = tokio::sync::mpsc::unbounded_channel();
            run_transfer_job_with_vaults(
                11,
                CopyMode::Copy,
                vec![vault_root.join("Sub/contrato.txt")],
                vault_root.join("Sub"),
                ConflictPolicy::RenameAuto,
                CancellationToken::new(),
                tx2,
                Some(Arc::clone(&vaults)),
            )
            .await
            .expect("vault same-dir copy");

            let snap = vaults
                .list_rel_dir(&vault_root, Path::new("Sub"), 1)
                .expect("list sub");
            let names: Vec<_> = snap.entries.iter().map(|e| e.name.as_str()).collect();
            assert!(names.contains(&"contrato.txt"));
            assert!(names.contains(&"contrato (1).txt"));

            // 3) Mover do cofre para host emite Syncing+Completed e remove do cofre.
            let (tx3, mut rx3) = tokio::sync::mpsc::unbounded_channel();
            run_transfer_job_with_vaults(
                12,
                CopyMode::Move,
                vec![vault_root.join("Sub/contrato (1).txt")],
                export_dir.clone(),
                ConflictPolicy::RenameAuto,
                CancellationToken::new(),
                tx3,
                Some(Arc::clone(&vaults)),
            )
            .await
            .expect("vault -> host move");

            assert_eq!(
                std::fs::read(export_dir.join("contrato (1).txt")).expect("read exported"),
                b"sigilo"
            );
            let mut saw_syncing = false;
            while let Ok(p) = rx3.try_recv() {
                if p.state == JobState::Syncing {
                    saw_syncing = true;
                }
            }
            assert!(saw_syncing);

            let snap_after = vaults
                .list_rel_dir(&vault_root, Path::new("Sub"), 2)
                .expect("list sub after move");
            let names_after: Vec<_> = snap_after.entries.iter().map(|e| e.name.as_str()).collect();
            assert_eq!(names_after.len(), 2);
            assert!(names_after.contains(&"contrato.txt"));
            assert!(names_after.contains(&"grande.bin"));

            let _ = std::fs::remove_dir_all(&root);
        });
    }

    #[cfg(unix)]
    #[test]
    fn copies_tree_with_dir_symlinks_broken_symlinks_and_readonly_files() {
        use std::os::unix::fs::symlink;

        block_on(async {
            let root = temp_root("symlinks");
            let src_dir = root.join("flutter_project");
            let dst_dir = root.join("backup_dst");
            std::fs::create_dir_all(src_dir.join("build/linux/ephemeral")).expect("mkdir src");
            std::fs::create_dir_all(src_dir.join("real_plugin")).expect("mkdir plugin");
            std::fs::write(src_dir.join("real_plugin/code.dart"), b"void main() {}")
                .expect("write dart");
            std::fs::write(src_dir.join("readonly.txt"), b"locked").expect("write ro");
            let mut perms = std::fs::metadata(src_dir.join("readonly.txt"))
                .expect("meta ro")
                .permissions();
            perms.set_readonly(true);
            std::fs::set_permissions(src_dir.join("readonly.txt"), perms).expect("set ro");

            // Symlink para pasta (caso clássico de build Flutter / CMake / thirdparty)
            symlink(
                "../../../real_plugin",
                src_dir.join("build/linux/ephemeral/plugin_link"),
            )
            .expect("dir symlink");
            // Symlink para arquivo
            symlink("real_plugin/code.dart", src_dir.join("entry_link.dart"))
                .expect("file symlink");
            // Symlink quebrado (dangling)
            symlink(
                "/nonexistent/target/rexglue",
                src_dir.join("build/linux/ephemeral/broken_link"),
            )
            .expect("broken symlink");

            std::fs::create_dir_all(&dst_dir).expect("mkdir dst");

            // 1) Primeira cópia deve preservar todos os symlinks sem erro de EISDIR/ENOENT.
            let (tx1, _rx1) = tokio::sync::mpsc::unbounded_channel();
            run_transfer_job(
                20,
                CopyMode::Copy,
                vec![src_dir.clone()],
                dst_dir.clone(),
                ConflictPolicy::Overwrite,
                CancellationToken::new(),
                tx1,
            )
            .await
            .expect("copy with symlinks succeeds");

            let copied = dst_dir.join("flutter_project");
            assert_eq!(
                std::fs::read_link(copied.join("build/linux/ephemeral/plugin_link"))
                    .expect("read dir link"),
                PathBuf::from("../../../real_plugin")
            );
            assert_eq!(
                std::fs::read_link(copied.join("entry_link.dart")).expect("read file link"),
                PathBuf::from("real_plugin/code.dart")
            );
            assert_eq!(
                std::fs::read_link(copied.join("build/linux/ephemeral/broken_link"))
                    .expect("read broken link"),
                PathBuf::from("/nonexistent/target/rexglue")
            );

            // 2) Sobrescrever novamente (incluindo symlink quebrado e arquivo somente leitura) também deve funcionar.
            let (tx2, _rx2) = tokio::sync::mpsc::unbounded_channel();
            run_transfer_job(
                21,
                CopyMode::Copy,
                vec![src_dir.clone()],
                dst_dir.clone(),
                ConflictPolicy::Overwrite,
                CancellationToken::new(),
                tx2,
            )
            .await
            .expect("overwrite with symlinks and readonly files succeeds");

            let _ = std::fs::remove_dir_all(&root);
        });
    }
}
