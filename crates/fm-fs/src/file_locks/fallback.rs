//! Implementação fallback para plataformas não-Linux/não-Windows.

use std::path::PathBuf;
use std::time::Duration;

use fm_core::FileLockReport;
use tokio_util::sync::CancellationToken;

pub(super) fn inspect_locks_blocking(
    _paths: &[PathBuf],
    _budget: Duration,
    _cancel: &CancellationToken,
) -> FileLockReport {
    FileLockReport::default()
}
