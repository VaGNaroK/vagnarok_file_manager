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

/// Identificador de formato do arquivo de backup da chave de recuperação (`.vgnkey`).
pub const VAULT_KEY_BACKUP_FORMAT: &str = "vagnarok-vault-key-v1";

/// Extensão padrão do arquivo de backup da chave de recuperação de um cofre.
pub const VAULT_KEY_BACKUP_EXT: &str = "vgnkey";

/// Arquivo portátil `.vgnkey` contendo a chave de recuperação de um cofre `.vault`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultKeyBackup {
    pub format: String,
    pub version: u32,
    pub vault_name_hint: String,
    pub key_fingerprint: String,
    pub created_unix: u64,
    pub recovery_code: String,
}

/// Verifica se `dir` contém a estrutura mínima recuperável de um cofre (`vault.vgnmeta`
/// ou `index.vgn` + `blobs/` caso o cabeçalho `vault.vgnmeta` tenha sido perdido).
#[must_use]
pub fn is_recoverable_vault_dir(dir: &Path) -> bool {
    !dir.as_os_str().is_empty()
        && (dir.join(VAULT_META_FILENAME).is_file()
            || (dir.join(VAULT_INDEX_FILENAME).is_file() && dir.join(VAULT_BLOBS_DIRNAME).is_dir()))
}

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

/// Alfabeto Base32 de 32 símbolos únicos sem caracteres ambíguos (`0/O`, `1/I`).
const RECOVERY_ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

fn crc16_ccitt(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// Codifica uma chave mestra de 32 bytes em código de recuperação legível com checksum CRC-16:
/// `VGNK-XXXXX-XXXXX-...` (11 blocos de 5 caracteres Base32 sem ambiguidade).
#[must_use]
pub fn encode_recovery_code(master_key: &[u8; 32]) -> String {
    let checksum = crc16_ccitt(master_key).to_be_bytes();
    let mut payload = [0u8; 34];
    payload[..32].copy_from_slice(master_key);
    payload[32..34].copy_from_slice(&checksum);

    let mut chars = Vec::with_capacity(55);
    let mut bit_buf: u32 = 0;
    let mut bits_in_buf: u8 = 0;
    for &b in &payload {
        bit_buf = (bit_buf << 8) | u32::from(b);
        bits_in_buf += 8;
        while bits_in_buf >= 5 {
            bits_in_buf -= 5;
            let idx = ((bit_buf >> bits_in_buf) & 0x1F) as usize;
            chars.push(RECOVERY_ALPHABET[idx] as char);
        }
    }
    if bits_in_buf > 0 {
        let idx = ((bit_buf << (5 - bits_in_buf)) & 0x1F) as usize;
        chars.push(RECOVERY_ALPHABET[idx] as char);
    }

    let mut out = String::from("VGNK");
    for chunk in chars.chunks(5) {
        out.push('-');
        for &c in chunk {
            out.push(c);
        }
    }
    out
}

/// Decodifica e valida o checksum de um código de recuperação `VGNK-...` (tolerando espaços,
/// hífens e minúsculas).
pub fn decode_recovery_code(raw: &str) -> Result<[u8; 32], String> {
    let trimmed = raw.trim();
    let body = trimmed
        .strip_prefix("VGNK")
        .or_else(|| trimmed.strip_prefix("vgnk"))
        .unwrap_or(trimmed);

    let mut values: Vec<u8> = Vec::with_capacity(55);
    for ch in body.chars() {
        if ch == '-' || ch.is_whitespace() {
            continue;
        }
        let upper = ch.to_ascii_uppercase() as u8;
        let Some(pos) = RECOVERY_ALPHABET.iter().position(|&c| c == upper) else {
            return Err("Código de recuperação contém caracteres inválidos.".to_owned());
        };
        values.push(pos as u8);
    }

    if values.len() != 55 {
        return Err("Comprimento do código de recuperação inválido.".to_owned());
    }

    let mut payload = Vec::with_capacity(34);
    let mut bit_buf: u32 = 0;
    let mut bits_in_buf: u8 = 0;
    for val in values {
        bit_buf = (bit_buf << 5) | u32::from(val);
        bits_in_buf += 5;
        if bits_in_buf >= 8 {
            bits_in_buf -= 8;
            payload.push(((bit_buf >> bits_in_buf) & 0xFF) as u8);
        }
    }

    if payload.len() != 34 || (bits_in_buf > 0 && (bit_buf & ((1u32 << bits_in_buf) - 1)) != 0) {
        return Err("Payload decodificado inválido.".to_owned());
    }

    let mut key = [0u8; 32];
    key.copy_from_slice(&payload[..32]);
    let expected = crc16_ccitt(&key).to_be_bytes();
    if payload[32..34] != expected {
        return Err(
            "Checksum do código de recuperação inválido — verifique se há erro de digitação."
                .to_owned(),
        );
    }
    Ok(key)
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

    #[test]
    fn recovery_code_roundtrip_and_checksum_detects_typos() {
        let mut key = [0u8; 32];
        for (i, b) in key.iter_mut().enumerate() {
            *b = (i as u8).wrapping_mul(17).wrapping_add(5);
        }
        let code = encode_recovery_code(&key);
        assert!(code.starts_with("VGNK-"));
        assert_eq!(decode_recovery_code(&code).expect("decode valid"), key);
        assert_eq!(
            decode_recovery_code(&code.to_lowercase().replace('-', " ")).expect("decode relaxed"),
            key
        );

        let mut corrupted = code.into_bytes();
        let last = corrupted.len() - 1;
        corrupted[last] = if corrupted[last] == b'A' { b'B' } else { b'A' };
        let bad = String::from_utf8(corrupted).expect("utf8");
        assert!(decode_recovery_code(&bad).is_err());
    }
}
