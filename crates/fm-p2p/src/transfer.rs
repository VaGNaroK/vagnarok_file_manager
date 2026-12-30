use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use fm_core::{is_inside_vault_path, is_vault_root_dir};

use crate::types::P2pManifestSummary;

/// Item de arquivo/pasta preparado localmente para envio via streaming QUIC.
#[derive(Debug, Clone)]
pub struct PreparedSendFile {
    pub disk_path: PathBuf,
    /// Caminho relativo POSIX sanitizado transmitido no manifesto (ex.: `Pasta/foto.png`).
    pub rel_path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
}

/// Abre arquivo local somente leitura respeitando `FILE_SHARE_*` permissivo no Windows (`AGENTS.md`).
pub fn open_shared_read(path: &Path) -> io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE
        opts.share_mode(0x7);
    }
    opts.open(path)
}

/// Coleta recursivamente arquivos e pastas selecionados para envio, rejeitando cofres `.vault`
/// e ignorando symlinks para impedir vazamento fora da árvore escolhida pelo usuário.
pub fn collect_send_items(
    sources: &[PathBuf],
) -> Result<(Vec<PreparedSendFile>, P2pManifestSummary), String> {
    if sources.is_empty() {
        return Ok((
            Vec::new(),
            P2pManifestSummary {
                file_count: 0,
                folder_count: 0,
                total_bytes: 0,
                preview_names: Vec::new(),
            },
        ));
    }

    let mut items = Vec::new();
    let mut visited_dirs = HashSet::new();
    let mut top_preview = Vec::new();

    for src in sources {
        if is_inside_vault_path(src) || is_vault_root_dir(src) {
            return Err(format!(
                "por segurança, arquivos dentro de cofres .vault não podem ser enviados diretamente via P2P ({})",
                src.to_string_lossy()
            ));
        }
        let meta = fs::symlink_metadata(src)
            .map_err(|e| format!("não foi possível acessar {}: {e}", src.to_string_lossy()))?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if let Some(name) = src.file_name().map(|n| n.to_string_lossy().into_owned())
            && top_preview.len() < 8
        {
            top_preview.push(name);
        }
        collect_recursive(src, None, &mut visited_dirs, &mut items)?;
    }

    let mut file_count = 0usize;
    let mut folder_count = 0usize;
    let mut total_bytes = 0u64;
    for item in &items {
        if item.is_dir {
            folder_count += 1;
        } else {
            file_count += 1;
            total_bytes = total_bytes.saturating_add(item.size_bytes);
        }
    }

    Ok((
        items,
        P2pManifestSummary {
            file_count,
            folder_count,
            total_bytes,
            preview_names: top_preview,
        },
    ))
}

fn collect_recursive(
    disk_path: &Path,
    rel_parent: Option<&str>,
    visited_dirs: &mut HashSet<PathBuf>,
    out: &mut Vec<PreparedSendFile>,
) -> Result<(), String> {
    if is_inside_vault_path(disk_path) || is_vault_root_dir(disk_path) {
        return Ok(());
    }
    let meta = fs::symlink_metadata(disk_path).map_err(|e| {
        format!(
            "falha ao ler metadados de {}: {e}",
            disk_path.to_string_lossy()
        )
    })?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    let Some(name) = disk_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
    else {
        return Ok(());
    };
    let rel_path = match rel_parent {
        Some(p) if !p.is_empty() => format!("{p}/{name}"),
        _ => name,
    };

    if meta.is_dir() {
        if let Ok(canon) = fs::canonicalize(disk_path)
            && !visited_dirs.insert(canon)
        {
            return Ok(());
        }
        out.push(PreparedSendFile {
            disk_path: disk_path.to_path_buf(),
            rel_path: rel_path.clone(),
            is_dir: true,
            size_bytes: 0,
        });
        let rd = fs::read_dir(disk_path)
            .map_err(|e| format!("falha ao listar pasta {}: {e}", disk_path.to_string_lossy()))?;
        let mut children: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|x| x.path())).collect();
        children.sort();
        for child in children {
            collect_recursive(&child, Some(&rel_path), visited_dirs, out)?;
        }
    } else if meta.is_file() {
        out.push(PreparedSendFile {
            disk_path: disk_path.to_path_buf(),
            rel_path,
            is_dir: false,
            size_bytes: meta.len(),
        });
    }
    Ok(())
}

/// Nomes reservados do Windows que nunca devem ser criados a partir de manifestos remotos.
fn is_windows_reserved_name(segment: &str) -> bool {
    let stem = segment.split('.').next().unwrap_or(segment).trim_end();
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Sanitiza estritamente um caminho relativo recebido pela rede contra *Path Traversal*,
/// caminhos absolutos, prefixos de drive Windows, bytes nulos e nomes reservados do SO.
pub fn sanitize_p2p_rel_path(raw: &str) -> Result<PathBuf, String> {
    if raw.is_empty()
        || raw.contains('\0')
        || raw.starts_with('/')
        || raw.starts_with('\\')
        || raw.chars().any(|c| c.is_control())
    {
        return Err(format!("caminho remoto inseguro rejeitado: {raw:?}"));
    }

    let normalized = raw.replace('\\', "/");
    let mut clean = PathBuf::new();
    let mut depth = 0usize;

    for seg in normalized.split('/') {
        if seg.is_empty() || seg == "." {
            return Err(format!("segmento de caminho inválido: {raw:?}"));
        }
        if seg == ".." || seg.contains(':') || is_windows_reserved_name(seg) {
            return Err(format!(
                "tentativa de path traversal ou nome reservado: {raw:?}"
            ));
        }
        // Evita pontos ou espaços finais que quebram NTFS no Windows.
        if seg.ends_with('.') || seg.ends_with(' ') {
            return Err(format!(
                "segmento termina com caractere inválido no Windows: {raw:?}"
            ));
        }
        clean.push(seg);
        depth += 1;
        if depth > 64 {
            return Err("profundidade máxima de diretórios excedida".to_owned());
        }
    }

    if depth == 0 {
        return Err("caminho remoto vazio".to_owned());
    }
    Ok(clean)
}

/// Resolve colisão de destino com renomeação automática segura (`arquivo (1).ext`).
pub fn unique_destination_path(target: &Path) -> PathBuf {
    if !target.exists() {
        return target.to_path_buf();
    }
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let stem = target
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "arquivo".to_owned());
    let ext = target
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for idx in 1..10_000u32 {
        let candidate = parent.join(format!("{stem} ({idx}){ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    parent.join(format!("{stem}_{}{ext}", rand::random::<u32>()))
}

/// Cria caminho temporário `.vagnarok_p2p_<id>.part` no mesmo diretório para `rename` atômico.
pub fn partial_receive_path(final_path: &Path, transfer_id: u64, file_idx: usize) -> PathBuf {
    let parent = final_path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = final_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "item".to_owned());
    parent.join(format!(
        ".vagnarok_p2p_{transfer_id}_{file_idx}_{file_name}.part"
    ))
}

/// Guarda RAII que apaga o arquivo `.part` se a transferência for cancelada ou falhar no hash.
pub struct TempPartGuard {
    path: PathBuf,
    armed: bool,
}

impl TempPartGuard {
    pub fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    pub fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempPartGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_blocks_path_traversal_and_reserved_names() {
        assert_eq!(
            sanitize_p2p_rel_path("Fotos/2026/praia.jpg").expect("valid path"),
            PathBuf::from("Fotos").join("2026").join("praia.jpg")
        );
        assert!(sanitize_p2p_rel_path("../etc/passwd").is_err());
        assert!(sanitize_p2p_rel_path("a/../../b").is_err());
        assert!(sanitize_p2p_rel_path("/abs/path.txt").is_err());
        assert!(sanitize_p2p_rel_path("C:\\Windows\\win.ini").is_err());
        assert!(sanitize_p2p_rel_path("pasta/CON.txt").is_err());
        assert!(sanitize_p2p_rel_path("pasta/nul").is_err());
        assert!(sanitize_p2p_rel_path("foo\0bar").is_err());
        assert!(sanitize_p2p_rel_path("trailing.").is_err());
    }
}
