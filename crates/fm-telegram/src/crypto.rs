use std::path::Path;

use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine as _;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::error::TelegramError;
use crate::transfer::open_local_file_shared;

/// Magic header do formato de criptografia cliente do Vagnarok Telegram Drive (`VGE1`).
pub const E2EE_MAGIC: &[u8; 4] = b"VGE1";
pub const E2EE_VERSION: u8 = 1;
/// Tamanho do cabeçalho fixo (`4` magic + `1` version + `1` flags + `2` reserved + `24` base_nonce).
pub const E2EE_HEADER_BYTES: usize = 32;
/// Bloco de texto plano por frame AEAD (`512 KiB`).
pub const E2EE_BLOCK_SIZE: usize = 512 * 1024;
/// Overhead por frame AEAD (`4` bytes `plain_len` LE + `16` bytes tag Poly1305).
pub const E2EE_FRAME_OVERHEAD: usize = 20;
pub const E2EE_MAX_FRAME_BYTES: usize = E2EE_BLOCK_SIZE + E2EE_FRAME_OVERHEAD;
const CANARY_PLAINTEXT: &[u8] = b"VAGNAROK_DRIVE_E2EE_V1_OK";

/// Metadados públicos de E2EE salvos no manifesto do catálogo remoto (`chunk 0`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudE2eeConfig {
    pub version: u8,
    pub salt_b64: String,
    pub canary_nonce_b64: String,
    pub canary_ct_b64: String,
    #[serde(default = "default_true")]
    pub encrypt_new_uploads: bool,
    pub updated_at: i64,
}

fn default_true() -> bool {
    true
}

/// Chave mestra derivada via Argon2id, mantida exclusivamente em RAM e zerada no `Drop`.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct E2eeMasterKey {
    key: [u8; 32],
    salt_b64: String,
}

impl E2eeMasterKey {
    pub fn salt_b64(&self) -> &str {
        &self.salt_b64
    }

    pub fn raw(&self) -> &[u8; 32] {
        &self.key
    }
}

/// Plano de busca aleatória (random-access range seeking) em um stream `VGE1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct E2eeSeekPlan {
    pub first_block_index: u64,
    pub last_block_index: u64,
    pub wire_start_offset: u64,
    pub wire_end_offset_exclusive: u64,
    pub trim_leading_bytes: usize,
}

/// Calcula exatamente o intervalo de bytes cifrados necessários para ler `[plain_offset .. plain_offset + plain_len]`
/// sem decifrar blocos anteriores.
pub fn compute_e2ee_seek_plan(
    plain_offset: u64,
    plain_len: u64,
    total_plain_size: u64,
) -> Option<E2eeSeekPlan> {
    if total_plain_size == 0 || plain_offset >= total_plain_size || plain_len == 0 {
        return None;
    }
    let clamped_end = plain_offset.saturating_add(plain_len).min(total_plain_size);
    let block_sz = E2EE_BLOCK_SIZE as u64;
    let frame_sz = E2EE_MAX_FRAME_BYTES as u64;

    let first_block = plain_offset / block_sz;
    let last_block = (clamped_end - 1) / block_sz;
    let wire_start = E2EE_HEADER_BYTES as u64 + first_block * frame_sz;

    let total_blocks = total_plain_size.div_ceil(block_sz);
    let last_block_plain_len = if last_block + 1 == total_blocks {
        let rem = total_plain_size % block_sz;
        if rem == 0 { block_sz } else { rem }
    } else {
        block_sz
    };
    let wire_end = E2EE_HEADER_BYTES as u64
        + last_block * frame_sz
        + E2EE_FRAME_OVERHEAD as u64
        + last_block_plain_len;

    Some(E2eeSeekPlan {
        first_block_index: first_block,
        last_block_index: last_block,
        wire_start_offset: wire_start,
        wire_end_offset_exclusive: wire_end,
        trim_leading_bytes: (plain_offset % block_sz) as usize,
    })
}

/// Calcula o tamanho final em bytes do arquivo cifrado `VGE1` a partir do tamanho em texto plano.
pub fn encrypted_wire_size(plain_size: u64) -> u64 {
    if plain_size == 0 {
        return E2EE_HEADER_BYTES as u64;
    }
    let full_blocks = plain_size / (E2EE_BLOCK_SIZE as u64);
    let rem = plain_size % (E2EE_BLOCK_SIZE as u64);
    let total_frames = full_blocks + u64::from(rem > 0);
    E2EE_HEADER_BYTES as u64 + plain_size + total_frames * (E2EE_FRAME_OVERHEAD as u64)
}

/// Deriva uma chave mestra 256-bit com Argon2id (parâmetros seguros consistentes com os Cofres Vagnarok).
fn derive_key_argon2id(passphrase: &str, salt: &[u8]) -> Result<[u8; 32], TelegramError> {
    let params = Params::new(32 * 1024, 3, 1, Some(32))
        .map_err(|e| TelegramError::Crypto(format!("parâmetros Argon2id inválidos: {e}")))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = [0u8; 32];
    argon2
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(|e| TelegramError::Crypto(format!("falha ao derivar chave Argon2id: {e}")))?;
    Ok(key)
}

/// Cria uma nova configuração E2EE (salt aleatório + canary autenticado) e retorna `(CloudE2eeConfig, E2eeMasterKey)`.
pub fn create_e2ee_config(
    passphrase: &str,
    encrypt_new_uploads: bool,
) -> Result<(CloudE2eeConfig, E2eeMasterKey), TelegramError> {
    if passphrase.len() < 6 {
        return Err(TelegramError::Crypto(
            "a frase-secreta E2EE deve ter pelo menos 6 caracteres".to_owned(),
        ));
    }
    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 24];
    rand::rng().fill_bytes(&mut salt);
    rand::rng().fill_bytes(&mut nonce_bytes);

    let key = derive_key_argon2id(passphrase, &salt)?;
    let cipher = XChaCha20Poly1305::new((&key).into());
    let ct = cipher
        .encrypt(XNonce::from_slice(&nonce_bytes), CANARY_PLAINTEXT)
        .map_err(|e| TelegramError::Crypto(format!("falha ao gerar canary E2EE: {e}")))?;

    let salt_b64 = base64::engine::general_purpose::STANDARD.encode(salt);
    let config = CloudE2eeConfig {
        version: E2EE_VERSION,
        salt_b64: salt_b64.clone(),
        canary_nonce_b64: base64::engine::general_purpose::STANDARD.encode(nonce_bytes),
        canary_ct_b64: base64::engine::general_purpose::STANDARD.encode(ct),
        encrypt_new_uploads,
        updated_at: chrono::Utc::now().timestamp(),
    };
    let master = E2eeMasterKey { key, salt_b64 };
    Ok((config, master))
}

/// Valida a frase-secreta contra o canary salvo no catálogo remoto e retorna a chave mestra em RAM.
pub fn unlock_e2ee_key(
    config: &CloudE2eeConfig,
    passphrase: &str,
) -> Result<E2eeMasterKey, TelegramError> {
    let salt = base64::engine::general_purpose::STANDARD
        .decode(&config.salt_b64)
        .map_err(|_| TelegramError::Crypto("salt E2EE inválido".to_owned()))?;
    let nonce_bytes = base64::engine::general_purpose::STANDARD
        .decode(&config.canary_nonce_b64)
        .map_err(|_| TelegramError::Crypto("nonce canary E2EE inválido".to_owned()))?;
    let ct = base64::engine::general_purpose::STANDARD
        .decode(&config.canary_ct_b64)
        .map_err(|_| TelegramError::Crypto("canary E2EE inválido".to_owned()))?;
    if nonce_bytes.len() != 24 {
        return Err(TelegramError::Crypto(
            "tamanho de nonce inválido".to_owned(),
        ));
    }

    let key = derive_key_argon2id(passphrase, &salt)?;
    let cipher = XChaCha20Poly1305::new((&key).into());
    let plain = cipher
        .decrypt(XNonce::from_slice(&nonce_bytes), ct.as_slice())
        .map_err(|_| TelegramError::InvalidPassword)?;
    if plain.as_slice() != CANARY_PLAINTEXT {
        return Err(TelegramError::InvalidPassword);
    }

    Ok(E2eeMasterKey {
        key,
        salt_b64: config.salt_b64.clone(),
    })
}

fn derive_block_nonce(base_nonce: &[u8; 24], block_index: u64) -> [u8; 24] {
    let mut nonce = *base_nonce;
    let idx_bytes = block_index.to_le_bytes();
    for i in 0..8 {
        nonce[16 + i] ^= idx_bytes[i];
    }
    nonce
}

fn build_block_aad(block_index: u64, plain_len: u32) -> [u8; 16] {
    let mut aad = [0u8; 16];
    aad[0..4].copy_from_slice(E2EE_MAGIC);
    aad[4..12].copy_from_slice(&block_index.to_le_bytes());
    aad[12..16].copy_from_slice(&plain_len.to_le_bytes());
    aad
}

/// Criptografa um arquivo local em streaming (`512 KiB` por bloco) para `dest_enc_path` no formato `VGE1`.
pub async fn encrypt_file_streaming(
    src_path: &Path,
    dest_enc_path: &Path,
    master_key: &E2eeMasterKey,
    cancel: &CancellationToken,
) -> Result<u64, TelegramError> {
    let mut input = open_local_file_shared(src_path).await?;
    let mut output =
        tokio::fs::File::create(dest_enc_path)
            .await
            .map_err(|e| TelegramError::Io {
                path: dest_enc_path.to_path_buf(),
                message: e.to_string(),
            })?;

    let mut base_nonce = [0u8; 24];
    rand::rng().fill_bytes(&mut base_nonce);

    let mut header = [0u8; E2EE_HEADER_BYTES];
    header[0..4].copy_from_slice(E2EE_MAGIC);
    header[4] = E2EE_VERSION;
    header[8..32].copy_from_slice(&base_nonce);
    output
        .write_all(&header)
        .await
        .map_err(|e| TelegramError::Io {
            path: dest_enc_path.to_path_buf(),
            message: e.to_string(),
        })?;

    let cipher = XChaCha20Poly1305::new(master_key.raw().into());
    let mut buf = vec![0u8; E2EE_BLOCK_SIZE];
    let mut block_index = 0u64;
    let mut total_plain = 0u64;

    loop {
        if cancel.is_cancelled() {
            drop(output);
            let _ = tokio::fs::remove_file(dest_enc_path).await;
            return Err(TelegramError::Cancelled);
        }

        let n = read_full_chunk(&mut input, &mut buf, src_path).await?;
        if n == 0 {
            break;
        }
        total_plain = total_plain.saturating_add(n as u64);

        let plain_len = n as u32;
        let nonce = derive_block_nonce(&base_nonce, block_index);
        let aad = build_block_aad(block_index, plain_len);
        let ct = cipher
            .encrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: &buf[..n],
                    aad: &aad,
                },
            )
            .map_err(|e| {
                TelegramError::Crypto(format!("falha ao cifrar bloco {block_index}: {e}"))
            })?;

        output
            .write_all(&plain_len.to_le_bytes())
            .await
            .map_err(|e| TelegramError::Io {
                path: dest_enc_path.to_path_buf(),
                message: e.to_string(),
            })?;
        output.write_all(&ct).await.map_err(|e| TelegramError::Io {
            path: dest_enc_path.to_path_buf(),
            message: e.to_string(),
        })?;
        block_index += 1;
    }

    output.flush().await.map_err(|e| TelegramError::Io {
        path: dest_enc_path.to_path_buf(),
        message: e.to_string(),
    })?;
    buf.zeroize();
    Ok(total_plain)
}

/// Descriptografa um arquivo `VGE1` em streaming verificando a tag Poly1305 de cada bloco de 512 KiB.
pub async fn decrypt_file_streaming(
    src_enc_path: &Path,
    dest_plain_path: &Path,
    master_key: &E2eeMasterKey,
    cancel: &CancellationToken,
) -> Result<u64, TelegramError> {
    let mut input = open_local_file_shared(src_enc_path).await?;
    let mut header = [0u8; E2EE_HEADER_BYTES];
    input
        .read_exact(&mut header)
        .await
        .map_err(|_| TelegramError::Crypto("cabeçalho VGE1 incompleto ou inválido".to_owned()))?;

    if &header[0..4] != E2EE_MAGIC || header[4] != E2EE_VERSION {
        return Err(TelegramError::Crypto(
            "arquivo não possui cabeçalho E2EE VGE1 válido".to_owned(),
        ));
    }
    let mut base_nonce = [0u8; 24];
    base_nonce.copy_from_slice(&header[8..32]);

    let mut output = tokio::fs::File::create(dest_plain_path)
        .await
        .map_err(|e| TelegramError::Io {
            path: dest_plain_path.to_path_buf(),
            message: e.to_string(),
        })?;

    let cipher = XChaCha20Poly1305::new(master_key.raw().into());
    let mut block_index = 0u64;
    let mut total_plain = 0u64;
    let mut len_buf = [0u8; 4];

    loop {
        if cancel.is_cancelled() {
            drop(output);
            let _ = tokio::fs::remove_file(dest_plain_path).await;
            return Err(TelegramError::Cancelled);
        }

        let read_len = read_exact_or_eof(&mut input, &mut len_buf, src_enc_path).await?;
        if !read_len {
            break;
        }
        let plain_len = u32::from_le_bytes(len_buf);
        if plain_len == 0 || plain_len as usize > E2EE_BLOCK_SIZE {
            return Err(TelegramError::Crypto(format!(
                "bloco E2EE #{block_index} com tamanho inválido ({plain_len})"
            )));
        }

        let ct_len = plain_len as usize + 16;
        let mut ct_buf = vec![0u8; ct_len];
        input
            .read_exact(&mut ct_buf)
            .await
            .map_err(|_| TelegramError::Crypto(format!("bloco E2EE #{block_index} truncado")))?;

        let nonce = derive_block_nonce(&base_nonce, block_index);
        let aad = build_block_aad(block_index, plain_len);
        let mut plain = cipher
            .decrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: &ct_buf,
                    aad: &aad,
                },
            )
            .map_err(|_| {
                TelegramError::Crypto(format!(
                    "falha de autenticação AEAD no bloco #{block_index} (chave incorreta ou arquivo adulterado)"
                ))
            })?;

        output
            .write_all(&plain)
            .await
            .map_err(|e| TelegramError::Io {
                path: dest_plain_path.to_path_buf(),
                message: e.to_string(),
            })?;
        total_plain = total_plain.saturating_add(plain.len() as u64);
        plain.zeroize();
        block_index += 1;
    }

    output.flush().await.map_err(|e| TelegramError::Io {
        path: dest_plain_path.to_path_buf(),
        message: e.to_string(),
    })?;
    Ok(total_plain)
}

async fn read_full_chunk(
    file: &mut tokio::fs::File,
    buf: &mut [u8],
    path: &Path,
) -> Result<usize, TelegramError> {
    let mut filled = 0;
    while filled < buf.len() {
        let n = file
            .read(&mut buf[filled..])
            .await
            .map_err(|e| TelegramError::Io {
                path: path.to_path_buf(),
                message: e.to_string(),
            })?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    Ok(filled)
}

async fn read_exact_or_eof(
    file: &mut tokio::fs::File,
    buf: &mut [u8],
    path: &Path,
) -> Result<bool, TelegramError> {
    let mut filled = 0;
    while filled < buf.len() {
        let n = file
            .read(&mut buf[filled..])
            .await
            .map_err(|e| TelegramError::Io {
                path: path.to_path_buf(),
                message: e.to_string(),
            })?;
        if n == 0 {
            if filled == 0 {
                return Ok(false);
            }
            return Err(TelegramError::Crypto(
                "fim inesperado do stream E2EE".to_owned(),
            ));
        }
        filled += n;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn e2ee_argon2_canary_and_multi_block_roundtrip() {
        let (cfg, key) = create_e2ee_config("minha-frase-secreta-2026", true).expect("create");
        assert!(unlock_e2ee_key(&cfg, "senha-errada").is_err());
        let unlocked = unlock_e2ee_key(&cfg, "minha-frase-secreta-2026").expect("unlock");
        assert_eq!(unlocked.raw(), key.raw());

        // Testa arquivo maior que 1 bloco de 512 KiB (~1.1 MiB -> 3 blocos)
        let dir = tempfile::tempdir().expect("tempdir");
        let src = dir.path().join("plain.bin");
        let enc = dir.path().join("enc.vge1");
        let dec = dir.path().join("dec.bin");
        let payload: Vec<u8> = (0..(E2EE_BLOCK_SIZE * 2 + 12345))
            .map(|i| (i % 251) as u8)
            .collect();
        std::fs::write(&src, &payload).expect("write");

        let rt = tokio::runtime::Runtime::new().expect("rt");
        rt.block_on(async {
            let cancel = CancellationToken::new();
            let plain_written = encrypt_file_streaming(&src, &enc, &unlocked, &cancel)
                .await
                .expect("encrypt");
            assert_eq!(plain_written as usize, payload.len());
            let enc_len = std::fs::metadata(&enc).expect("meta").len();
            assert_eq!(enc_len, encrypted_wire_size(payload.len() as u64));

            let dec_written = decrypt_file_streaming(&enc, &dec, &unlocked, &cancel)
                .await
                .expect("decrypt");
            assert_eq!(dec_written as usize, payload.len());
        });

        assert_eq!(std::fs::read(&dec).expect("read dec"), payload);
    }

    #[test]
    fn e2ee_seek_plan_maps_plain_offsets_to_wire_frames() {
        let total = (E2EE_BLOCK_SIZE as u64) * 3 + 1000;
        let plan = compute_e2ee_seek_plan(E2EE_BLOCK_SIZE as u64 + 50, 200, total).expect("plan");
        assert_eq!(plan.first_block_index, 1);
        assert_eq!(plan.last_block_index, 1);
        assert_eq!(plan.trim_leading_bytes, 50);
        assert_eq!(
            plan.wire_start_offset,
            E2EE_HEADER_BYTES as u64 + E2EE_MAX_FRAME_BYTES as u64
        );
    }
}
