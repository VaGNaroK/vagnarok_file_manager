use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::error::TelegramError;
use crate::types::{CloudSegment, normalize_cloud_folder_path};

pub const DEFAULT_MAX_BACKUP_VERSIONS: usize = 5;

/// Configuração de uma pasta local incluída nos Backups Automáticos do Vagnarok Drive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupFolderConfig {
    pub id: String,
    pub local_path: PathBuf,
    pub cloud_root: String,
    pub enabled: bool,
    pub watch_changes: bool,
    #[serde(default = "default_max_versions")]
    pub max_versions: usize,
    #[serde(default)]
    pub last_run_at: Option<i64>,
    #[serde(default)]
    pub last_status: Option<String>,
    #[serde(default)]
    pub last_file_count: usize,
}

fn default_max_versions() -> usize {
    DEFAULT_MAX_BACKUP_VERSIONS
}

/// Uma versão histórica retida de um arquivo salvo via Backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupVersion {
    pub message_id: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub segments: Vec<CloudSegment>,
    pub size_bytes: u64,
    pub sha256: String,
    pub uploaded_at: i64,
    #[serde(default)]
    pub encrypted: bool,
}

/// Entrada journaled no manifesto local de backup de uma pasta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupManifestEntry {
    pub rel_path: String,
    pub size_bytes: u64,
    pub mtime_nanos: u128,
    pub sha256: String,
    pub current_entry_id: String,
    #[serde(default)]
    pub versions: Vec<BackupVersion>,
}

/// Manifesto persistido em `redb` por pasta de backup (retomada segura após interrupções).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupManifest {
    pub folder_id: String,
    pub entries: BTreeMap<String, BackupManifestEntry>,
    pub updated_at: i64,
}

impl BackupManifest {
    pub fn new(folder_id: String) -> Self {
        Self {
            folder_id,
            entries: BTreeMap::new(),
            updated_at: chrono::Utc::now().timestamp(),
        }
    }

    /// Registra uma nova versão no histórico de `rel_path`, mantendo no máximo `max_versions`
    /// e retornando os `message_id`s das versões antigas descartadas para limpeza no canal.
    #[allow(clippy::too_many_arguments)]
    pub fn record_version(
        &mut self,
        rel_path: String,
        size_bytes: u64,
        mtime_nanos: u128,
        sha256: String,
        current_entry_id: String,
        version: BackupVersion,
        max_versions: usize,
    ) -> Vec<i32> {
        let cap = max_versions.max(1);
        let entry = self
            .entries
            .entry(rel_path.clone())
            .or_insert_with(|| BackupManifestEntry {
                rel_path,
                size_bytes,
                mtime_nanos,
                sha256: sha256.clone(),
                current_entry_id: current_entry_id.clone(),
                versions: Vec::new(),
            });
        entry.size_bytes = size_bytes;
        entry.mtime_nanos = mtime_nanos;
        entry.sha256 = sha256;
        entry.current_entry_id = current_entry_id;
        entry.versions.insert(0, version);

        let mut pruned_msg_ids = Vec::new();
        while entry.versions.len() > cap {
            if let Some(old) = entry.versions.pop() {
                if old.message_id > 0 {
                    pruned_msg_ids.push(old.message_id);
                }
                for seg in old.segments {
                    if seg.message_id > 0 && !pruned_msg_ids.contains(&seg.message_id) {
                        pruned_msg_ids.push(seg.message_id);
                    }
                }
            }
        }
        self.updated_at = chrono::Utc::now().timestamp();
        pruned_msg_ids
    }
}

/// Progresso ao vivo de uma execução de backup de pasta local.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupRunProgress {
    pub folder_id: String,
    pub folder_name: String,
    pub scanned_files: usize,
    pub uploaded_files: usize,
    pub skipped_files: usize,
    pub current_file: String,
}

/// Resultado consolidado de uma execução de backup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupRunSummary {
    pub folder_id: String,
    pub scanned_files: usize,
    pub uploaded_files: usize,
    pub skipped_files: usize,
    pub pruned_versions: usize,
}

/// Arquivo descoberto durante a varredura local de backup.
#[derive(Debug, Clone)]
pub struct LocalBackupFile {
    pub abs_path: PathBuf,
    pub rel_path: String,
    pub size_bytes: u64,
    pub mtime_nanos: u128,
}

/// Varre recursivamente uma pasta local ignorando diretórios de build/VCS pesados e arquivos `.part`.
pub fn walk_local_backup_dir(
    root: &Path,
    cancel: &CancellationToken,
) -> Result<Vec<LocalBackupFile>, TelegramError> {
    if !root.is_dir() {
        return Err(TelegramError::Io {
            path: root.to_path_buf(),
            message: "pasta de backup local não encontrada".to_owned(),
        });
    }
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        if cancel.is_cancelled() {
            return Err(TelegramError::Cancelled);
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if should_skip_backup_name(&name_str, meta.is_dir()) {
                continue;
            }
            if meta.is_dir() {
                stack.push(path);
            } else if meta.is_file() {
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                let mtime_nanos = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                files.push(LocalBackupFile {
                    abs_path: path,
                    rel_path: rel,
                    size_bytes: meta.len(),
                    mtime_nanos,
                });
            }
        }
    }

    files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    Ok(files)
}

fn should_skip_backup_name(name: &str, is_dir: bool) -> bool {
    if is_dir {
        matches!(
            name,
            ".git" | "node_modules" | "target" | ".cache" | "__pycache__" | ".ts"
        )
    } else {
        name.ends_with(".vagnarok.part")
            || name.ends_with(".vge1.tmp")
            || name == ".DS_Store"
            || name == "Thumbs.db"
    }
}

/// Calcula a pasta remota destino para um arquivo relativo dentro de `cloud_root`.
pub fn cloud_folder_for_backup_rel_path(cloud_root: &str, rel_path: &str) -> String {
    let base = normalize_cloud_folder_path(cloud_root);
    let rel_parent = Path::new(rel_path)
        .parent()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    if rel_parent.is_empty() || rel_parent == "." {
        base
    } else {
        normalize_cloud_folder_path(&format!("{base}/{rel_parent}"))
    }
}

/// Watcher nativo multiplataforma (`inotify` no Linux / `ReadDirectoryChangesW` no Windows)
/// que sinaliza via flag atômica quando qualquer pasta monitorada sofreu alteração.
pub struct BackupWatcher {
    _watcher: RecommendedWatcher,
    dirty: Arc<AtomicBool>,
}

impl BackupWatcher {
    pub fn start(folders: &[BackupFolderConfig]) -> Result<Self, TelegramError> {
        let dirty = Arc::new(AtomicBool::new(false));
        let dirty_cb = Arc::clone(&dirty);
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(ev) = res
                && !matches!(ev.kind, notify::EventKind::Access(_))
            {
                dirty_cb.store(true, Ordering::Relaxed);
            }
        })
        .map_err(|e| TelegramError::Io {
            path: PathBuf::from("."),
            message: format!("falha ao iniciar watcher de backup: {e}"),
        })?;

        for folder in folders {
            if folder.enabled
                && folder.watch_changes
                && folder.local_path.is_dir()
                && let Err(err) = watcher.watch(&folder.local_path, RecursiveMode::Recursive)
            {
                tracing::warn!(
                    "não foi possível monitorar pasta de backup {}: {err}",
                    folder.local_path.display()
                );
            }
        }

        Ok(Self {
            _watcher: watcher,
            dirty,
        })
    }

    /// Consome e retorna `true` se houve eventos de alteração desde a última verificação.
    pub fn take_dirty(&self) -> bool {
        self.dirty.swap(false, Ordering::AcqRel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_manifest_retains_last_n_versions_and_prunes_older() {
        let mut manifest = BackupManifest::new("folder-1".to_owned());
        let mut all_pruned = Vec::new();

        for i in 1..=7 {
            let pruned = manifest.record_version(
                "docs/relatorio.pdf".to_owned(),
                1000 + i as u64,
                i as u128,
                format!("hash-{i}"),
                format!("entry-{i}"),
                BackupVersion {
                    message_id: 100 + i,
                    segments: vec![],
                    size_bytes: 1000 + i as u64,
                    sha256: format!("hash-{i}"),
                    uploaded_at: 1_750_000_000 + i64::from(i),
                    encrypted: false,
                },
                5,
            );
            all_pruned.extend(pruned);
        }

        let entry = manifest
            .entries
            .get("docs/relatorio.pdf")
            .expect("entry present");
        assert_eq!(entry.versions.len(), 5);
        assert_eq!(entry.versions[0].message_id, 107);
        assert_eq!(entry.versions[4].message_id, 103);
        assert_eq!(all_pruned, vec![101, 102]);
    }

    #[test]
    fn walks_backup_dir_skipping_vcs_and_build_dirs() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join(".git")).expect("git");
        std::fs::create_dir_all(dir.path().join("src")).expect("src");
        std::fs::write(dir.path().join(".git/config"), b"ignore").expect("w1");
        std::fs::write(dir.path().join("src/main.rs"), b"fn main() {}").expect("w2");
        std::fs::write(dir.path().join("temp.vagnarok.part"), b"part").expect("w3");

        let files = walk_local_backup_dir(dir.path(), &CancellationToken::new()).expect("walk");
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].rel_path, "src/main.rs");
        assert_eq!(
            cloud_folder_for_backup_rel_path("/Backups/Projeto", "src/main.rs"),
            "/Backups/Projeto/src"
        );
    }
}
