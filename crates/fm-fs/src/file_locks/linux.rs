//! Detecção nativa de arquivos/pastas em uso no Linux via leitura direta de `/proc`.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use compact_str::CompactString;
use fm_core::{FileLockHolder, FileLockReport, LockHolderKind};
use tokio_util::sync::CancellationToken;

use super::MAX_REPORTED_LOCK_HOLDERS;

struct TargetSpec {
    original: PathBuf,
    canonical: PathBuf,
    is_dir: bool,
}

pub(super) fn inspect_locks_blocking(
    paths: &[PathBuf],
    budget: Duration,
    cancel: &CancellationToken,
) -> FileLockReport {
    let start = Instant::now();
    let self_pid = std::process::id();
    let mut report = FileLockReport::default();

    let targets: Vec<TargetSpec> = paths
        .iter()
        .filter_map(|p| {
            let meta = fs::symlink_metadata(p).ok()?;
            let canonical = fs::canonicalize(p).unwrap_or_else(|_| p.clone());
            Some(TargetSpec {
                original: p.clone(),
                canonical,
                is_dir: meta.is_dir(),
            })
        })
        .collect();

    if targets.is_empty() {
        return report;
    }

    // Detecta execução sob Flatpak (PID namespace isolado limita visibilidade de processos do host).
    if Path::new("/.flatpak-info").exists() {
        report.sandbox_limited = true;
    }

    let Ok(proc_entries) = fs::read_dir("/proc") else {
        report.sandbox_limited = true;
        return report;
    };

    let mut seen_holder_keys: HashSet<(u32, PathBuf)> = HashSet::new();
    let mut locked_root_set: HashSet<PathBuf> = HashSet::new();

    for entry in proc_entries.flatten() {
        if cancel.is_cancelled() {
            return FileLockReport::default();
        }
        if start.elapsed() >= budget {
            report.truncated = true;
            break;
        }
        let file_name = entry.file_name();
        let Some(pid_str) = file_name.to_str() else {
            continue;
        };
        let Ok(pid) = pid_str.parse::<u32>() else {
            continue;
        };
        if pid == self_pid {
            continue;
        }

        let proc_dir = entry.path();
        let mut matched: Vec<(PathBuf, PathBuf)> = Vec::new();

        // 1. Verifica diretório de trabalho atual (`cwd`) para pastas.
        if targets.iter().any(|t| t.is_dir)
            && let Ok(cwd) = fs::read_link(proc_dir.join("cwd"))
        {
            for target in &targets {
                if target.is_dir && path_matches_target(&cwd, target) {
                    matched.push((target.original.clone(), cwd.clone()));
                }
            }
        }

        // 2. Verifica descritores de arquivo abertos (`/proc/<pid>/fd/*`).
        match fs::read_dir(proc_dir.join("fd")) {
            Ok(fd_entries) => {
                for fd_entry in fd_entries.flatten() {
                    if start.elapsed() >= budget {
                        report.truncated = true;
                        break;
                    }
                    let Ok(link_target) = fs::read_link(fd_entry.path()) else {
                        continue;
                    };
                    for target in &targets {
                        if path_matches_target(&link_target, target) {
                            matched.push((target.original.clone(), link_target.clone()));
                        }
                    }
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
                report.sandbox_limited = true;
            }
            Err(_) => {}
        }

        if matched.is_empty() {
            continue;
        }

        let (display_name, process_name, kind) = describe_linux_process(pid, &proc_dir);
        for (root_path, locked_path) in matched {
            locked_root_set.insert(root_path);
            if seen_holder_keys.insert((pid, locked_path.clone())) {
                if report.holders.len() >= MAX_REPORTED_LOCK_HOLDERS {
                    report.truncated = true;
                    break;
                }
                report.holders.push(FileLockHolder {
                    pid,
                    display_name: display_name.clone(),
                    process_name: process_name.clone(),
                    kind,
                    locked_path,
                });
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

fn path_matches_target(candidate: &Path, target: &TargetSpec) -> bool {
    if candidate == target.canonical || candidate == target.original {
        return true;
    }
    if target.is_dir
        && (candidate.starts_with(&target.canonical) || candidate.starts_with(&target.original))
    {
        return true;
    }
    false
}

fn describe_linux_process(
    pid: u32,
    proc_dir: &Path,
) -> (CompactString, CompactString, LockHolderKind) {
    let comm = fs::read_to_string(proc_dir.join("comm"))
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("pid-{pid}"));

    let exe_name = fs::read(proc_dir.join("cmdline"))
        .ok()
        .and_then(|bytes| {
            let first = bytes.split(|&b| b == 0).next()?;
            let raw = String::from_utf8_lossy(first).trim().to_owned();
            if raw.is_empty() {
                return None;
            }
            Path::new(&raw)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .or(Some(raw))
        })
        .unwrap_or_else(|| comm.clone());

    let cgroup = fs::read_to_string(proc_dir.join("cgroup")).unwrap_or_default();
    let kind = classify_linux_cgroup(&cgroup);
    let display = if let Some(svc) = extract_systemd_service_name(&cgroup) {
        CompactString::from(svc)
    } else {
        CompactString::from(comm)
    };

    (display, CompactString::from(exe_name), kind)
}

fn classify_linux_cgroup(cgroup: &str) -> LockHolderKind {
    if extract_systemd_service_name(cgroup).is_some() {
        LockHolderKind::Service
    } else {
        LockHolderKind::Application
    }
}

fn extract_systemd_service_name(cgroup: &str) -> Option<&str> {
    for line in cgroup.lines() {
        let path = line.rsplit(':').next().unwrap_or("");
        let Some(leaf) = path.rsplit('/').find(|seg| !seg.is_empty()) else {
            continue;
        };
        if leaf.ends_with(".service")
            && !leaf.starts_with("user@")
            && !leaf.starts_with("app-")
            && !leaf.starts_with("flatpak-")
            && !leaf.starts_with("snap.")
        {
            return Some(leaf);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn classifies_systemd_services_and_user_apps() {
        assert_eq!(
            extract_systemd_service_name("0::/system.slice/docker.service"),
            Some("docker.service")
        );
        assert_eq!(
            classify_linux_cgroup("0::/system.slice/docker.service"),
            LockHolderKind::Service
        );
        assert_eq!(
            classify_linux_cgroup(
                "0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-org.gnome.Terminal.scope"
            ),
            LockHolderKind::Application
        );
    }

    #[test]
    fn detects_open_file_held_by_child_process_and_clears_after_exit() {
        let unique = format!(
            "vagnarok_lock_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let dir = std::env::temp_dir().join(unique);
        fs::create_dir_all(&dir).expect("create temp test dir");
        let file_path = dir.join("em_uso.txt");
        fs::write(&file_path, b"conteudo bloqueado").expect("write test file");

        let file = fs::File::open(&file_path).expect("open test file");
        let mut child = Command::new("sleep")
            .arg("5")
            .stdin(Stdio::from(file))
            .spawn()
            .expect("spawn child holding open file");

        let cancel = CancellationToken::new();
        let report = inspect_locks_blocking(
            std::slice::from_ref(&file_path),
            Duration::from_secs(2),
            &cancel,
        );

        let _ = child.kill();
        let _ = child.wait();

        assert!(
            report.is_blocked(),
            "deve detectar o processo filho segurando o arquivo aberto"
        );
        assert!(
            report.holders.iter().any(|h| h.pid == child.id()),
            "deve reportar o PID do processo filho ({:?})",
            report.holders
        );
        assert_eq!(report.locked_roots, vec![file_path.clone()]);

        let after = inspect_locks_blocking(
            std::slice::from_ref(&file_path),
            Duration::from_secs(2),
            &cancel,
        );
        assert!(
            !after.is_blocked(),
            "após encerrar o processo filho, o arquivo deve constar como livre"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
