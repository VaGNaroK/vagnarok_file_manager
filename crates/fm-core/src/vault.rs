use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::domain::compute_entry_id;

/// Nome do arquivo de metadados públicos (salt + chave mestra embrulhada) na raiz de um cofre.
pub const VAULT_META_FILENAME: &str = "vault.vgnmeta";

/// Nome do arquivo de índice hierárquico criptografado na raiz de um cofre.
pub const VAULT_INDEX_FILENAME: &str = "index.vgn";

/// Subpasta que armazena os blobs criptografados por UUID ofuscado dentro do cofre.
pub const VAULT_BLOBS_DIRNAME: &str = "blobs";

/// Sufixo recomendado ao criar novos cofres criptografados.
pub const VAULT_DEFAULT_SUFFIX: &str = ".vault";

/// Tamanho de cada chunk de arquivo criptografado (64 KiB).
pub const VAULT_CHUNK_SIZE: usize = 64 * 1024;

/// Identificador estável de um cofre baseado no caminho de sua pasta raiz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct VaultId(pub u64);

impl VaultId {
    #[must_use]
    pub fn from_root(root: &Path) -> Self {
        Self(compute_entry_id(root).0)
    }
}

/// Política de auto-bloqueio por inatividade de um cofre desbloqueado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum VaultAutoLock {
    #[default]
    Minutes5,
    Minutes15,
    OnClose,
}

impl VaultAutoLock {
    #[must_use]
    pub const fn duration_secs(self) -> Option<u64> {
        match self {
            Self::Minutes5 => Some(300),
            Self::Minutes15 => Some(900),
            Self::OnClose => None,
        }
    }

    #[must_use]
    pub const fn cycled(self) -> Self {
        match self {
            Self::Minutes5 => Self::Minutes15,
            Self::Minutes15 => Self::OnClose,
            Self::OnClose => Self::Minutes5,
        }
    }
}

/// Cabeçalho público `vault.vgnmeta` armazenado na raiz da pasta-cofre.
/// Não contém nenhum nome de arquivo, contagem de itens, timestamp ou miniatura do conteúdo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultPublicHeader {
    pub version: u32,
    pub cipher: String,
    pub kdf: String,
    pub kdf_mem_kib: u32,
    pub kdf_iters: u32,
    pub kdf_parallelism: u32,
    pub salt_hex: String,
    pub wrapped_key_nonce_hex: String,
    pub wrapped_key_ct_hex: String,
    #[serde(default)]
    pub auto_lock: VaultAutoLock,
}

/// Verifica se `dir` é a pasta raiz de um cofre (contém `vault.vgnmeta`).
#[must_use]
pub fn is_vault_root_dir(dir: &Path) -> bool {
    !dir.as_os_str().is_empty() && dir.join(VAULT_META_FILENAME).is_file()
}

/// Resolve se `path` é um cofre ou aponta para dentro de um cofre.
/// Retorna `Some((vault_root, relative_subpath))`.
#[must_use]
pub fn resolve_vault_subpath(path: &Path) -> Option<(PathBuf, PathBuf)> {
    if path.as_os_str().is_empty() {
        return None;
    }
    for ancestor in path.ancestors() {
        if ancestor.as_os_str().is_empty() {
            continue;
        }
        if is_vault_root_dir(ancestor) {
            let rel = path
                .strip_prefix(ancestor)
                .map(Path::to_path_buf)
                .unwrap_or_default();
            return Some((ancestor.to_path_buf(), rel));
        }
    }
    None
}

/// Indica se `path` é um cofre ou qualquer caminho interno dele (para bloquear vazamento em caches/histórico).
#[must_use]
pub fn is_inside_vault_path(path: &Path) -> bool {
    resolve_vault_subpath(path).is_some()
}

/// Nomes reservados da estrutura interna do cofre que jamais devem ser expostos diretamente.
#[must_use]
pub fn is_vault_internal_storage_name(name: &str) -> bool {
    matches!(
        name,
        VAULT_META_FILENAME | VAULT_INDEX_FILENAME | VAULT_BLOBS_DIRNAME
    )
}

/// Avalia força de senha de 0 (vazia/fraca) a 4 (muito forte) para feedback visual.
#[must_use]
pub fn evaluate_password_strength(pw: &str) -> u8 {
    if pw.is_empty() {
        return 0;
    }
    let len = pw.chars().count();
    let has_lower = pw.chars().any(|c| c.is_lowercase());
    let has_upper = pw.chars().any(|c| c.is_uppercase());
    let has_digit = pw.chars().any(|c| c.is_ascii_digit());
    let has_sym = pw.chars().any(|c| !c.is_alphanumeric());
    let classes =
        u8::from(has_lower) + u8::from(has_upper) + u8::from(has_digit) + u8::from(has_sym);
    let mut score = 1u8;
    if len >= 8 && classes >= 2 {
        score = 2;
    }
    if len >= 12 && classes >= 3 {
        score = 3;
    }
    if len >= 16 && classes >= 3 || (len >= 12 && classes == 4) {
        score = 4;
    }
    score
}

/// Codifica bytes em hexadecimal minúsculo.
#[must_use]
pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Decodifica string hexadecimal em bytes.
pub fn hex_decode(input: &str) -> Result<Vec<u8>, String> {
    let raw = input.as_bytes();
    if !raw.len().is_multiple_of(2) {
        return Err("hexadecimal com comprimento ímpar".to_owned());
    }
    let mut out = Vec::with_capacity(raw.len() / 2);
    for pair in raw.as_chunks::<2>().0 {
        let hi = hex_nibble(pair[0])?;
        let lo = hex_nibble(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

fn hex_nibble(b: u8) -> Result<u8, String> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err("caractere hexadecimal inválido".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip_and_vault_detection() {
        let data = [0u8, 15, 16, 255, 42, 128];
        let encoded = hex_encode(&data);
        assert_eq!(encoded, "000f10ff2a80");
        assert_eq!(hex_decode(&encoded).expect("decode"), data);
        assert!(hex_decode("abc").is_err());

        let base = std::env::temp_dir().join(format!("fm_vault_core_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let vault_root = base.join("Segredos.vault");
        let nested = vault_root.join("Pasta/arquivo.txt");
        std::fs::create_dir_all(&vault_root).expect("create vault dir");
        std::fs::write(vault_root.join(VAULT_META_FILENAME), b"{}").expect("write meta");

        assert!(is_vault_root_dir(&vault_root));
        assert_eq!(
            resolve_vault_subpath(&nested),
            Some((vault_root.clone(), PathBuf::from("Pasta/arquivo.txt")))
        );
        assert!(is_inside_vault_path(&nested));
        assert!(!is_inside_vault_path(&base));

        let _ = std::fs::remove_dir_all(&base);
    }
}
