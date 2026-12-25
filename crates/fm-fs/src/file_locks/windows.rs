//! Detecção nativa de arquivos/pastas em uso no Windows via Microsoft Restart Manager (`rstrtmgr.dll`).

use std::collections::{HashSet, VecDeque};
use std::ffi::OsStr;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use compact_str::CompactString;
use fm_core::{FileLockHolder, FileLockReport, LockHolderKind};
use tokio_util::sync::CancellationToken;
use windows::Win32::Foundation::{CloseHandle, ERROR_MORE_DATA, ERROR_SUCCESS, GENERIC_READ};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_MODE, OPEN_EXISTING,
};
use windows::Win32::System::RestartManager::{
    CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources, RmService,
    RmStartSession, RmUnknownApp,
};
use windows::core::{PCWSTR, PWSTR};

use super::MAX_REPORTED_LOCK_HOLDERS;

const MAX_DIR_PROBE_FILES: usize = 256;

struct RmSessionGuard(u32);

impl RmSessionGuard {
    fn start() -> Option<Self> {
        let mut handle: u32 = 0;
        let mut key_buf = [0u16; (CCH_RM_SESSION_KEY as usize) + 1];
        let err = unsafe { RmStartSession(&mut handle, Some(0), PWSTR(key_buf.as_mut_ptr())) };
        if err == ERROR_SUCCESS {
            Some(Self(handle))
        } else {
            None
        }
    }
}

impl Drop for RmSessionGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = RmEndSession(self.0);
        }
    }
}

pub(super) fn inspect_locks_blocking(
    paths: &[PathBuf],
    budget: Duration,
    cancel: &CancellationToken,
) -> FileLockReport {
    let start = Instant::now();
    let self_pid = std::process::id();
    let mut report = FileLockReport::default();
    let mut seen_holders: HashSet<(u32, PathBuf)> = HashSet::new();
    let mut locked_root_set: HashSet<PathBuf> = HashSet::new();

    for root in paths {
        if cancel.is_cancelled() {
            return FileLockReport::default();
        }
        if start.elapsed() >= budget {
            report.truncated = true;
            break;
        }
        let Ok(meta) = fs::symlink_metadata(root) else {
            continue;
        };

        if meta.is_dir() {
            let mut probe_files: Vec<PathBuf> = Vec::new();
            let dir_busy = probe_exclusively_locked(root, true);
            if dir_busy {
                locked_root_set.insert(root.clone());
            }

            // Coleta arquivos internos potencialmente bloqueados dentro do orçamento de tempo.
            let mut queue: VecDeque<PathBuf> = VecDeque::new();
            queue.push_back(root.clone());
            let mut visited = 0usize;
            while let Some(dir) = queue.pop_front() {
                if cancel.is_cancelled() {
                    return FileLockReport::default();
                }
                if start.elapsed() >= budget || visited >= MAX_DIR_PROBE_FILES {
                    report.truncated = true;
                    break;
                }
                let Ok(rd) = fs::read_dir(&dir) else {
                    continue;
                };
                for entry in rd.flatten() {
                    if start.elapsed() >= budget || visited >= MAX_DIR_PROBE_FILES {
                        report.truncated = true;
                        break;
                    }
                    let path = entry.path();
                    let Ok(ft) = entry.file_type() else {
                        continue;
                    };
                    if ft.is_symlink() {
                        continue;
                    }
                    if ft.is_dir() {
                        queue.push_back(path);
                    } else if ft.is_file() {
                        visited += 1;
                        if probe_exclusively_locked(&path, false) {
                            probe_files.push(path);
                        }
                    }
                }
            }

            if !probe_files.is_empty() {
                locked_root_set.insert(root.clone());
                query_restart_manager(&probe_files, self_pid, &mut seen_holders, &mut report);
            }
        } else if meta.is_file() {
            let locked = probe_exclusively_locked(root, false);
            if locked {
                locked_root_set.insert(root.clone());
                query_restart_manager(
                    std::slice::from_ref(root),
                    self_pid,
                    &mut seen_holders,
                    &mut report,
                );
            }
        }
    }

    report.locked_roots = paths
        .iter()
        .filter(|p| locked_root_set.contains(*p))
        .cloned()
        .collect();
    report
}

/// Probe rápido (`share_mode = 0`): se outro processo mantém o arquivo/pasta aberto,
/// `CreateFileW` falha com `ERROR_SHARING_VIOLATION` (32) ou `ERROR_LOCK_VIOLATION` (33).
fn probe_exclusively_locked(path: &Path, is_dir: bool) -> bool {
    let wide = to_wide_null(path.as_os_str());
    let flags = if is_dir {
        FILE_FLAG_BACKUP_SEMANTICS
    } else {
        Default::default()
    };
    let handle = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            GENERIC_READ.0,
            FILE_SHARE_MODE(0),
            None,
            OPEN_EXISTING,
            flags,
            None,
        )
    };
    match handle {
        Ok(h) => {
            unsafe {
                let _ = CloseHandle(h);
            }
            false
        }
        Err(err) => {
            let code = err.code().0 as u32 & 0xFFFF;
            code == 32 || code == 33
        }
    }
}

fn query_restart_manager(
    files: &[PathBuf],
    self_pid: u32,
    seen_holders: &mut HashSet<(u32, PathBuf)>,
    report: &mut FileLockReport,
) {
    let Some(session) = RmSessionGuard::start() else {
        return;
    };

    let wide_storage: Vec<Vec<u16>> = files.iter().map(|p| to_wide_null(p.as_os_str())).collect();
    let ptrs: Vec<PCWSTR> = wide_storage.iter().map(|w| PCWSTR(w.as_ptr())).collect();
    let reg = unsafe { RmRegisterResources(session.0, Some(&ptrs), None, None) };
    if reg != ERROR_SUCCESS {
        return;
    }

    let mut needed: u32 = 0;
    let mut count: u32 = 0;
    let mut reboot_reasons: u32 = 0;
    let first = unsafe {
        RmGetList(
            session.0,
            &mut needed,
            &mut count,
            None,
            &mut reboot_reasons,
        )
    };
    if first != ERROR_MORE_DATA || needed == 0 {
        return;
    }

    let mut infos = vec![RM_PROCESS_INFO::default(); needed as usize];
    count = needed;
    let second = unsafe {
        RmGetList(
            session.0,
            &mut needed,
            &mut count,
            Some(infos.as_mut_ptr()),
            &mut reboot_reasons,
        )
    };
    if second != ERROR_SUCCESS {
        return;
    }

    let representative_path = files.first().cloned().unwrap_or_default();
    for info in infos.into_iter().take(count as usize) {
        let pid = info.Process.dwProcessId;
        if pid == 0 || pid == self_pid {
            continue;
        }
        let app_name = utf16_z_to_string(&info.strAppName);
        let svc_name = utf16_z_to_string(&info.strServiceShortName);
        let kind = if info.ApplicationType == RmService || !svc_name.is_empty() {
            LockHolderKind::Service
        } else if info.ApplicationType == RmUnknownApp {
            LockHolderKind::SystemOrUnknown
        } else {
            LockHolderKind::Application
        };
        let display_name = if !app_name.is_empty() {
            CompactString::from(app_name)
        } else if !svc_name.is_empty() {
            CompactString::from(svc_name.clone())
        } else {
            CompactString::from(format!("PID {pid}"))
        };
        let process_name = if !svc_name.is_empty() {
            CompactString::from(svc_name)
        } else {
            display_name.clone()
        };

        if seen_holders.insert((pid, representative_path.clone())) {
            if report.holders.len() >= MAX_REPORTED_LOCK_HOLDERS {
                report.truncated = true;
                break;
            }
            report.holders.push(FileLockHolder {
                pid,
                display_name,
                process_name,
                kind,
                locked_path: representative_path.clone(),
            });
        }
    }
}

fn to_wide_null(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

fn utf16_z_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end]).trim().to_owned()
}
