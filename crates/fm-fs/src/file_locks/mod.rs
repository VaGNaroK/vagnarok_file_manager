//! Detecção nativa 100% Rust de arquivos e pastas em uso por outros programas ou serviços.
//!
//! - **Linux**: inspeção direta de `/proc/<pid>/fd` e `/proc/<pid>/cwd` (zero binários externos).
//! - **Windows**: Microsoft Restart Manager (`rstrtmgr.dll`) + probe rápido de compartilhamento.

use std::path::PathBuf;
use std::time::Duration;

use fm_core::FileLockReport;
use tokio_util::sync::CancellationToken;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as platform;

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod fallback;
#[cfg(not(any(target_os = "linux", target_os = "windows")))]
use fallback as platform;

/// Limite máximo de tempo gasto em uma inspeção preventiva de bloqueios para manter a UX ágil.
pub const DEFAULT_LOCK_INSPECT_BUDGET: Duration = Duration::from_millis(450);

/// Limite máximo de processos/entradas reportados em um único modal.
pub const MAX_REPORTED_LOCK_HOLDERS: usize = 16;

/// Inspeciona de forma assíncrona (fora da thread de UI) se algum dos caminhos locais
/// está aberto/em uso por outro programa ou serviço do sistema.
pub async fn inspect_file_locks(paths: Vec<PathBuf>, cancel: CancellationToken) -> FileLockReport {
    let local_paths: Vec<PathBuf> = paths
        .into_iter()
        .filter(|p| {
            !fm_core::is_virtual_readonly_dir(p)
                && !fm_core::is_virtual_telegram_path(p)
                && crate::archive::split_archive_path(p).is_none()
        })
        .collect();
    if local_paths.is_empty() || cancel.is_cancelled() {
        return FileLockReport::default();
    }

    tokio::task::spawn_blocking(move || {
        platform::inspect_locks_blocking(&local_paths, DEFAULT_LOCK_INSPECT_BUDGET, &cancel)
    })
    .await
    .unwrap_or_default()
}
