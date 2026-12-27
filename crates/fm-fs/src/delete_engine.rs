//! Motor assíncrono de exclusão em streaming (exclusão permanente iterativa, Lixeira e Esvaziar Lixeira)
//! com relatório de progresso em tempo real, cancelamento seguro e proteção de symlinks/cofres.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use compact_str::CompactString;
use fm_core::{DeletePhase, DeleteProgress, FsError, JobState};
use tokio::sync::mpsc::UnboundedSender;
use tokio_util::sync::CancellationToken;

use crate::vault::VaultSessionManager;
use crate::{archive, map_io_err, partition_vault_deletions, trash_bin};

const PROGRESS_THROTTLE: Duration = Duration::from_millis(33);

/// Constrói rótulo curto amigável para a lista de alvos de exclusão.
#[must_use]
pub fn format_delete_target_label(paths: &[PathBuf]) -> CompactString {
    match paths {
        [] => CompactString::default(),
        [single] => single
            .file_name()
            .map(|n| CompactString::from(n.to_string_lossy().as_ref()))
            .unwrap_or_else(|| CompactString::from(single.to_string_lossy().as_ref())),
        [first, ..] => {
            let name = first
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| first.to_string_lossy().into_owned());
            CompactString::from(format!("{name} (+{})", paths.len() - 1))
        }
    }
}

/// Executa exclusão permanente em background com caminhada pós-ordem iterativa,
/// progresso em streaming (throttled ~30 Hz), cancelamento seguro e proteção de symlinks/cofres.
pub async fn run_permanent_delete_job(
    job_id: u64,
    paths: Vec<PathBuf>,
    vaults: Arc<VaultSessionManager>,
    cancel: CancellationToken,
    progress_tx: UnboundedSender<DeleteProgress>,
) -> Result<u64, FsError> {
    let target_label = format_delete_target_label(&paths);
    let target_count = paths.len();
    let emit = |items_done: u64, current_item: &str, state: JobState| {
        let _ = progress_tx.send(DeleteProgress {
            job_id,
            phase: DeletePhase::DeletingPermanent,
            target_label: target_label.clone(),
            target_count,
            items_done,
            items_total: None,
            current_item: CompactString::from(current_item),
            cancellable: matches!(state, JobState::Running),
            state,
        });
    };

    if let Some(arch) = paths.iter().find(|p| archive::is_inside_archive_path(p)) {
        let err = FsError::Io {
            path: arch.clone(),
            message: "arquivos compactados são somente leitura".to_owned(),
        };
        emit(0, "", JobState::Failed(err.to_string()));
        return Err(err);
    }

    emit(0, target_label.as_str(), JobState::Running);

    let tx_worker = progress_tx.clone();
    let label_worker = target_label.clone();
    let res = tokio::task::spawn_blocking(move || {
        let host_targets = partition_vault_deletions(paths, &vaults)?;
        if host_targets.is_empty() {
            return Ok(target_count as u64);
        }

        let remaining = trash_bin::purge_matching_trash_items(&host_targets)?;
        let purged_trash_count = host_targets.len().saturating_sub(remaining.len()) as u64;
        let mut items_done: u64 = purged_trash_count;
        let mut last_emit = Instant::now();

        for root in &remaining {
            if cancel.is_cancelled() {
                return Err(FsError::Cancelled);
            }
            remove_path_iterative(
                root,
                &cancel,
                &mut items_done,
                &mut last_emit,
                &tx_worker,
                job_id,
                &label_worker,
                target_count,
            )?;
        }
        Ok(items_done)
    })
    .await
    .map_err(|err| FsError::Io {
        path: PathBuf::new(),
        message: err.to_string(),
    })?;

    match &res {
        Ok(done) => emit(*done, "", JobState::Completed),
        Err(FsError::Cancelled) => emit(0, "", JobState::Cancelled),
        Err(err) => emit(0, "", JobState::Failed(err.to_string())),
    }

    res
}

/// Move itens para a Lixeira em background, emitindo progresso item a item e suportando cancelamento.
pub async fn run_trash_delete_job(
    job_id: u64,
    paths: Vec<PathBuf>,
    vaults: Arc<VaultSessionManager>,
    cancel: CancellationToken,
    progress_tx: UnboundedSender<DeleteProgress>,
) -> Result<Vec<PathBuf>, FsError> {
    let target_label = format_delete_target_label(&paths);
    let target_count = paths.len();
    let emit = |items_done: u64, current_item: &str, state: JobState| {
        let _ = progress_tx.send(DeleteProgress {
            job_id,
            phase: DeletePhase::MovingToTrash,
            target_label: target_label.clone(),
            target_count,
            items_done,
            items_total: Some(target_count as u64),
            current_item: CompactString::from(current_item),
            cancellable: matches!(state, JobState::Running),
            state,
        });
    };

    if let Some(arch) = paths.iter().find(|p| archive::is_inside_archive_path(p)) {
        let err = FsError::Io {
            path: arch.clone(),
            message: "arquivos compactados são somente leitura".to_owned(),
        };
        emit(0, "", JobState::Failed(err.to_string()));
        return Err(err);
    }

    if paths.is_empty() {
        emit(0, "", JobState::Completed);
        return Ok(Vec::new());
    }

    emit(0, target_label.as_str(), JobState::Running);

    let tx_clone = progress_tx.clone();
    let label_clone = target_label.clone();
    let res = tokio::task::spawn_blocking(move || {
        let host_targets = partition_vault_deletions(paths, &vaults)?;
        if host_targets.is_empty() {
            return Ok(Vec::new());
        }
        let mut trashed = Vec::with_capacity(host_targets.len());
        let total = host_targets.len() as u64;
        for (idx, target) in host_targets.iter().enumerate() {
            if cancel.is_cancelled() {
                return Err(FsError::Cancelled);
            }
            let item_name = target
                .file_name()
                .map(|n| CompactString::from(n.to_string_lossy().as_ref()))
                .unwrap_or_else(|| CompactString::from(target.to_string_lossy().as_ref()));
            let _ = tx_clone.send(DeleteProgress {
                job_id,
                phase: DeletePhase::MovingToTrash,
                target_label: label_clone.clone(),
                target_count,
                items_done: idx as u64,
                items_total: Some(total),
                current_item: item_name,
                cancellable: true,
                state: JobState::Running,
            });
            trash_bin::move_to_trash(std::slice::from_ref(target))?;
            trashed.push(target.clone());
        }
        Ok(trashed)
    })
    .await
    .map_err(|err| FsError::Io {
        path: PathBuf::new(),
        message: err.to_string(),
    })?;

    match &res {
        Ok(trashed) => emit(trashed.len() as u64, "", JobState::Completed),
        Err(FsError::Cancelled) => emit(0, "", JobState::Cancelled),
        Err(err) => emit(0, "", JobState::Failed(err.to_string())),
    }

    res
}

/// Esvazia toda a Lixeira em background emitindo estado de andamento para a UI.
pub async fn run_empty_trash_job(
    job_id: u64,
    progress_tx: UnboundedSender<DeleteProgress>,
) -> Result<(), FsError> {
    let emit = |state: JobState| {
        let _ = progress_tx.send(DeleteProgress {
            job_id,
            phase: DeletePhase::EmptyingTrash,
            target_label: CompactString::default(),
            target_count: 0,
            items_done: 0,
            items_total: None,
            current_item: CompactString::default(),
            cancellable: false,
            state,
        });
    };

    emit(JobState::Running);
    let res = tokio::task::spawn_blocking(trash_bin::purge_all_trash_items)
        .await
        .map_err(|err| FsError::Io {
            path: PathBuf::new(),
            message: err.to_string(),
        })?;

    match &res {
        Ok(()) => emit(JobState::Completed),
        Err(err) => emit(JobState::Failed(err.to_string())),
    }

    res
}

#[allow(clippy::too_many_arguments)]
fn remove_path_iterative(
    root: &Path,
    cancel: &CancellationToken,
    items_done: &mut u64,
    last_emit: &mut Instant,
    progress_tx: &UnboundedSender<DeleteProgress>,
    job_id: u64,
    target_label: &CompactString,
    target_count: usize,
) -> Result<(), FsError> {
    let root_meta = std::fs::symlink_metadata(root).map_err(|e| map_io_err(root, e))?;
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        remove_leaf_or_symlink(root, root_meta.file_type().is_symlink())?;
        *items_done += 1;
        maybe_emit_progress(
            progress_tx,
            job_id,
            target_label,
            target_count,
            *items_done,
            root,
            last_emit,
            true,
        );
        return Ok(());
    }

    // Pilha pós-ordem: `(caminho, filhos_ja_empilhados)`. Nunca segue symlinks!
    let mut stack: Vec<(PathBuf, bool)> = vec![(root.to_path_buf(), false)];
    while let Some((dir_path, expanded)) = stack.pop() {
        if cancel.is_cancelled() {
            return Err(FsError::Cancelled);
        }
        if expanded {
            remove_empty_dir_safe(&dir_path)?;
            *items_done += 1;
            maybe_emit_progress(
                progress_tx,
                job_id,
                target_label,
                target_count,
                *items_done,
                &dir_path,
                last_emit,
                false,
            );
            continue;
        }

        stack.push((dir_path.clone(), true));
        let entries = match std::fs::read_dir(&dir_path) {
            Ok(rd) => rd,
            Err(err) => {
                // Tenta limpar flag readonly do diretório se necessário antes de falhar.
                clear_readonly_if_needed(&dir_path);
                std::fs::read_dir(&dir_path).map_err(|_| map_io_err(&dir_path, err))?
            }
        };

        for entry_res in entries {
            if cancel.is_cancelled() {
                return Err(FsError::Cancelled);
            }
            let entry = entry_res.map_err(|e| map_io_err(&dir_path, e))?;
            let child_path = entry.path();
            let ft = entry.file_type().map_err(|e| map_io_err(&child_path, e))?;

            if ft.is_symlink() {
                remove_leaf_or_symlink(&child_path, true)?;
                *items_done += 1;
                maybe_emit_progress(
                    progress_tx,
                    job_id,
                    target_label,
                    target_count,
                    *items_done,
                    &child_path,
                    last_emit,
                    false,
                );
            } else if ft.is_dir() {
                stack.push((child_path, false));
            } else {
                remove_leaf_or_symlink(&child_path, false)?;
                *items_done += 1;
                maybe_emit_progress(
                    progress_tx,
                    job_id,
                    target_label,
                    target_count,
                    *items_done,
                    &child_path,
                    last_emit,
                    false,
                );
            }
        }
    }

    Ok(())
}

fn remove_leaf_or_symlink(path: &Path, is_symlink: bool) -> Result<(), FsError> {
    if let Err(err) = std::fs::remove_file(path) {
        if is_symlink {
            // No Windows, symlinks de diretório exigem `remove_dir` em vez de `remove_file`.
            if std::fs::remove_dir(path).is_ok() {
                return Ok(());
            }
        }
        if err.kind() == std::io::ErrorKind::PermissionDenied {
            clear_readonly_if_needed(path);
            if std::fs::remove_file(path).is_ok() {
                return Ok(());
            }
        }
        return Err(map_io_err(path, err));
    }
    Ok(())
}

fn remove_empty_dir_safe(path: &Path) -> Result<(), FsError> {
    if let Err(err) = std::fs::remove_dir(path) {
        if err.kind() == std::io::ErrorKind::PermissionDenied {
            clear_readonly_if_needed(path);
            if std::fs::remove_dir(path).is_ok() {
                return Ok(());
            }
        }
        return Err(map_io_err(path, err));
    }
    Ok(())
}

fn clear_readonly_if_needed(path: &Path) {
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(false);
            let _ = std::fs::set_permissions(path, perms);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn maybe_emit_progress(
    progress_tx: &UnboundedSender<DeleteProgress>,
    job_id: u64,
    target_label: &CompactString,
    target_count: usize,
    items_done: u64,
    current_path: &Path,
    last_emit: &mut Instant,
    force: bool,
) {
    if !force && last_emit.elapsed() < PROGRESS_THROTTLE {
        return;
    }
    *last_emit = Instant::now();
    let current_item = current_path
        .file_name()
        .map(|n| CompactString::from(n.to_string_lossy().as_ref()))
        .unwrap_or_default();
    let _ = progress_tx.send(DeleteProgress {
        job_id,
        phase: DeletePhase::DeletingPermanent,
        target_label: target_label.clone(),
        target_count,
        items_done,
        items_total: None,
        current_item,
        cancellable: true,
        state: JobState::Running,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio test runtime")
            .block_on(fut)
    }

    #[test]
    fn permanent_delete_removes_nested_tree_without_following_dir_symlinks() {
        block_on(async {
            let root = std::env::temp_dir().join(format!(
                "vagnarok_del_engine_{}_{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            ));
            let victim = root.join("victim");
            let nested = victim.join("a/b/c");
            let external = root.join("external_safe");
            std::fs::create_dir_all(&nested).expect("mkdir nested");
            std::fs::create_dir_all(&external).expect("mkdir external");
            let safe_file = external.join("keep.txt");
            std::fs::write(&safe_file, b"nao apagar").expect("write safe");

            for i in 0..40 {
                std::fs::write(nested.join(format!("f_{i}.txt")), b"x").expect("write child");
            }

            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(&external, victim.join("link_to_external"))
                    .expect("create dir symlink");
            }

            let vaults = Arc::new(VaultSessionManager::new());
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let deleted = run_permanent_delete_job(
                1,
                vec![victim.clone()],
                vaults,
                CancellationToken::new(),
                tx,
            )
            .await
            .expect("permanent delete succeeds");

            assert!(!victim.exists());
            assert!(safe_file.exists(), "symlink target must remain intact");
            assert!(deleted >= 44);

            let mut saw_completed = false;
            while let Ok(ev) = rx.try_recv() {
                if ev.state == JobState::Completed {
                    saw_completed = true;
                }
            }
            assert!(saw_completed);

            let _ = std::fs::remove_dir_all(&root);
        });
    }

    #[test]
    fn permanent_delete_honors_cancellation_token() {
        block_on(async {
            let root = std::env::temp_dir().join(format!(
                "vagnarok_del_cancel_{}_{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            ));
            let victim = root.join("cancel_dir");
            std::fs::create_dir_all(&victim).expect("mkdir victim");
            std::fs::write(victim.join("stay.txt"), b"ok").expect("write stay");

            let vaults = Arc::new(VaultSessionManager::new());
            let cancel = CancellationToken::new();
            cancel.cancel();
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let res = run_permanent_delete_job(2, vec![victim.clone()], vaults, cancel, tx).await;

            assert!(matches!(res, Err(FsError::Cancelled)));
            assert!(victim.join("stay.txt").exists());
            let mut saw_cancelled = false;
            while let Ok(ev) = rx.try_recv() {
                if ev.state == JobState::Cancelled {
                    saw_cancelled = true;
                }
            }
            assert!(saw_cancelled);

            let _ = std::fs::remove_dir_all(&root);
        });
    }
}
