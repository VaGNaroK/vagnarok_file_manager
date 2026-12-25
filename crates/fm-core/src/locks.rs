//! Contratos puros de domínio para detecção de arquivos/pastas em uso por outros processos ou serviços.
//!
//! Sem dependências de sistema operacional ou `iced`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use compact_str::CompactString;

/// Tipo de processo responsável pelo bloqueio de um arquivo ou pasta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LockHolderKind {
    /// Aplicativo interativo ou de linha de comando do usuário.
    Application,
    /// Serviço do sistema (systemd service no Linux / Windows Service no Windows).
    Service,
    /// Processo de sistema ou origem não identificável (ex.: restrição de permissão ou sandbox).
    SystemOrUnknown,
}

/// Operação impedida por arquivo/pasta em uso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockBlockedOperation {
    Delete { permanent: bool },
    Rename,
    Move,
}

/// Processo ou serviço que mantém um arquivo ou pasta em uso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileLockHolder {
    pub pid: u32,
    pub display_name: CompactString,
    pub process_name: CompactString,
    pub kind: LockHolderKind,
    pub locked_path: PathBuf,
}

/// Resultado consolidado de uma verificação de bloqueios em um conjunto de alvos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileLockReport {
    /// Processos/serviços encontrados segurando pelo menos um dos caminhos consultados.
    pub holders: Vec<FileLockHolder>,
    /// Caminhos raiz (dentre os alvos solicitados) que estão efetivamente bloqueados.
    pub locked_roots: Vec<PathBuf>,
    /// `true` quando a varredura atingiu limite de arquivos/tempo em uma pasta muito grande.
    pub truncated: bool,
    /// `true` quando permissões ou sandbox (ex.: Flatpak) impediram inspecionar todos os PIDs.
    pub sandbox_limited: bool,
}

impl FileLockReport {
    #[must_use]
    pub fn is_blocked(&self) -> bool {
        !self.holders.is_empty() || !self.locked_roots.is_empty()
    }

    /// Retorna os caminhos de `all_paths` que NÃO estão em `locked_roots`.
    #[must_use]
    pub fn unlocked_paths(&self, all_paths: &[PathBuf]) -> Vec<PathBuf> {
        let locked: HashSet<&Path> = self.locked_roots.iter().map(PathBuf::as_path).collect();
        all_paths
            .iter()
            .filter(|p| !locked.contains(p.as_path()))
            .cloned()
            .collect()
    }
}

/// Heurística pura para identificar mensagens de erro de SO causadas por arquivo/pasta em uso
/// (`ERROR_SHARING_VIOLATION`, `ERROR_LOCK_VIOLATION`, `EBUSY`, `ETXTBSY`).
#[must_use]
pub fn is_in_use_error_message(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("os error 32")
        || lower.contains("os error 33")
        || lower.contains("os error 16")
        || lower.contains("os error 26")
        || lower.contains("sharing violation")
        || lower.contains("used by another process")
        || lower.contains("sendo usado por outro processo")
        || lower.contains("em uso por outro processo")
        || lower.contains("resource busy")
        || lower.contains("device or resource busy")
        || lower.contains("text file busy")
        || lower.contains("ebusy")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unlocked_paths_filters_out_only_locked_roots() {
        let report = FileLockReport {
            holders: vec![FileLockHolder {
                pid: 1234,
                display_name: CompactString::new("VLC"),
                process_name: CompactString::new("vlc"),
                kind: LockHolderKind::Application,
                locked_path: PathBuf::from("/tmp/video.mp4"),
            }],
            locked_roots: vec![PathBuf::from("/tmp/video.mp4")],
            truncated: false,
            sandbox_limited: false,
        };
        let all = vec![
            PathBuf::from("/tmp/video.mp4"),
            PathBuf::from("/tmp/notas.txt"),
        ];
        assert!(report.is_blocked());
        assert_eq!(
            report.unlocked_paths(&all),
            vec![PathBuf::from("/tmp/notas.txt")]
        );
    }

    #[test]
    fn detects_windows_and_linux_in_use_error_messages() {
        assert!(is_in_use_error_message(
            "The process cannot access the file because it is being used by another process. (os error 32)"
        ));
        assert!(is_in_use_error_message(
            "Device or resource busy (os error 16)"
        ));
        assert!(is_in_use_error_message("Text file busy (os error 26)"));
        assert!(!is_in_use_error_message("Permission denied (os error 13)"));
    }
}
