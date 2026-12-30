use std::io;

use futures_util::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use libp2p::StreamProtocol;
use serde::{Deserialize, Serialize};
use spake2::{Ed25519Group, Identity, Password, Spake2};

use crate::types::P2pManifestSummary;

/// Protocolo de stream QUIC dedicado ao Vagnarok File Manager P2P.
pub const P2P_STREAM_PROTOCOL: StreamProtocol = StreamProtocol::new("/vagnarok/p2p/1.0.0");

/// Tamanho de cada chunk de arquivo no streaming QUIC (256 KiB).
pub const CHUNK_SIZE_BYTES: usize = 256 * 1024;

/// Limite máximo para um frame JSON de controle (2 MiB).
const MAX_CONTROL_FRAME_BYTES: usize = 2 * 1024 * 1024;

/// Limite máximo para um chunk de arquivo (1 MiB).
const MAX_CHUNK_FRAME_BYTES: usize = 1024 * 1024;

/// Identidade fixa do protocolo SPAKE2 simétrico.
const SPAKE2_IDENTITY: &[u8] = b"vagnarok-file-manager-p2p-v1";

/// Tag compacta anunciada em `identify::Config::with_agent_version` para exibir nome/SO na LAN.
pub fn encode_agent_version(device_name: &str, os_label: &str) -> String {
    let clean_name: String = device_name
        .chars()
        .filter(|c| !c.is_control() && *c != '|')
        .take(40)
        .collect();
    let clean_os: String = os_label
        .chars()
        .filter(|c| !c.is_control() && *c != '|')
        .take(20)
        .collect();
    format!("vagnarok-p2p/1|{clean_os}|{clean_name}")
}

/// Decodifica `agent_version` recebido do `identify` remoto.
pub fn decode_agent_version(agent: &str) -> Option<(String, String)> {
    let rest = agent.strip_prefix("vagnarok-p2p/1|")?;
    let mut parts = rest.splitn(2, '|');
    let os = parts.next()?.trim();
    let name = parts.next()?.trim();
    if os.is_empty() || name.is_empty() {
        return None;
    }
    Some((os.to_owned(), name.to_owned()))
}

/// Entrada individual de arquivo ou pasta no manifesto enviado sobre o stream QUIC.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WireManifestItem {
    pub rel_path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
}

/// Primeiro frame enviado em qualquer stream `/vagnarok/p2p/1.0.0`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum StreamOpening {
    /// Consulta rápida na LAN para saber se o peer possui uma oferta com este `slot_hash`.
    ProbeSlot { slot_hash_hex: String },
    /// Conexão via código curto (LAN ou Internet) usando SPAKE2 sobre QUIC TLS 1.3.
    PairWithCode {
        slot_hash_hex: String,
        device_name: String,
        os_label: String,
        spake_msg_hex: String,
    },
    /// Conexão direta em 1 clique na LAN (peer descoberto via mDNS).
    DirectLanOffer {
        device_name: String,
        os_label: String,
        summary: P2pManifestSummary,
        items: Vec<WireManifestItem>,
        is_session_only: bool,
    },
    /// Envio adicional dentro de uma sessão bidirecional já pareada (autenticada por `session_token`).
    SessionTransfer {
        session_token_hex: String,
        device_name: String,
        summary: P2pManifestSummary,
        items: Vec<WireManifestItem>,
    },
    /// Encerra explicitamente a sessão pareada.
    Disconnect {
        session_token_hex: String,
        reason: String,
    },
}

/// Resposta de controle enviada no stream.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ControlMessage {
    ProbeResult {
        matched: bool,
        device_name: String,
        os_label: String,
    },
    CodeChallenge {
        device_name: String,
        os_label: String,
        spake_msg_hex: String,
        confirm_mac_hex: String,
    },
    CodeConfirm {
        confirm_mac_hex: String,
    },
    CodeOffer {
        session_token_hex: String,
        summary: P2pManifestSummary,
        items: Vec<WireManifestItem>,
        is_session_only: bool,
    },
    Accept {
        session_token_hex: String,
    },
    Reject {
        reason: String,
    },
    TransferAck {
        ok: bool,
        error: Option<String>,
    },
}

/// Tipo de frame binário no transporte de arquivos em streaming.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum DataFrameKind {
    ControlJson = 0x01,
    FileStart = 0x02,
    FileChunk = 0x03,
    FileEnd = 0x04,
    BatchDone = 0x05,
}

impl DataFrameKind {
    fn from_u8(v: u8) -> io::Result<Self> {
        match v {
            0x01 => Ok(Self::ControlJson),
            0x02 => Ok(Self::FileStart),
            0x03 => Ok(Self::FileChunk),
            0x04 => Ok(Self::FileEnd),
            0x05 => Ok(Self::BatchDone),
            other => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("tipo de frame P2P desconhecido: {other:#x}"),
            )),
        }
    }
}

/// Metadados de início de arquivo no streaming.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileStartMeta {
    pub index: usize,
    pub rel_path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
}

/// Metadados de finalização de arquivo com hash BLAKE3 para validação estrita.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileEndMeta {
    pub index: usize,
    pub blake3_hex: String,
}

/// Escreve um frame JSON tipado com prefixo `[kind: 1B][len: u32 BE][json]`.
pub async fn write_json_frame<W, T>(
    writer: &mut W,
    kind: DataFrameKind,
    value: &T,
) -> io::Result<()>
where
    W: AsyncWrite + Unpin,
    T: Serialize,
{
    let payload = serde_json::to_vec(value)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    if payload.len() > MAX_CONTROL_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "frame de controle P2P excede limite de tamanho",
        ));
    }
    let mut header = [0u8; 5];
    header[0] = kind as u8;
    header[1..5].copy_from_slice(&(payload.len() as u32).to_be_bytes());
    writer.write_all(&header).await?;
    writer.write_all(&payload).await?;
    writer.flush().await
}

/// Lê o próximo frame binário bruto `(kind, payload)`.
pub async fn read_raw_frame<R>(reader: &mut R) -> io::Result<(DataFrameKind, Vec<u8>)>
where
    R: AsyncRead + Unpin,
{
    let mut header = [0u8; 5];
    reader.read_exact(&mut header).await?;
    let kind = DataFrameKind::from_u8(header[0])?;
    let len = u32::from_be_bytes([header[1], header[2], header[3], header[4]]) as usize;
    let max = match kind {
        DataFrameKind::FileChunk => MAX_CHUNK_FRAME_BYTES,
        _ => MAX_CONTROL_FRAME_BYTES,
    };
    if len > max {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("frame P2P excede limite permitido ({len} > {max})"),
        ));
    }
    let mut buf = vec![0u8; len];
    if len > 0 {
        reader.read_exact(&mut buf).await?;
    }
    Ok((kind, buf))
}

/// Lê um frame JSON verificando o tipo esperado.
pub async fn read_json_frame<R, T>(reader: &mut R, expected_kind: DataFrameKind) -> io::Result<T>
where
    R: AsyncRead + Unpin,
    T: for<'de> Deserialize<'de>,
{
    let (kind, buf) = read_raw_frame(reader).await?;
    if kind != expected_kind {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("esperado frame {expected_kind:?}, recebido {kind:?}"),
        ));
    }
    serde_json::from_slice(&buf)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))
}

/// Escreve um frame de dados binários (`FileChunk`).
pub async fn write_chunk_frame<W>(writer: &mut W, chunk: &[u8]) -> io::Result<()>
where
    W: AsyncWrite + Unpin,
{
    if chunk.len() > MAX_CHUNK_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "chunk excede limite máximo",
        ));
    }
    let mut header = [0u8; 5];
    header[0] = DataFrameKind::FileChunk as u8;
    header[1..5].copy_from_slice(&(chunk.len() as u32).to_be_bytes());
    writer.write_all(&header).await?;
    writer.write_all(chunk).await
}

/// Escreve frame de término do lote (`BatchDone`).
pub async fn write_batch_done<W>(writer: &mut W) -> io::Result<()>
where
    W: AsyncWrite + Unpin,
{
    let header = [DataFrameKind::BatchDone as u8, 0, 0, 0, 0];
    writer.write_all(&header).await?;
    writer.flush().await
}

/// Inicia estado SPAKE2 simétrico para o segredo derivado do código curto.
pub fn start_spake2(pake_password: &[u8; 32]) -> (Spake2<Ed25519Group>, Vec<u8>) {
    Spake2::<Ed25519Group>::start_symmetric(
        &Password::new(pake_password),
        &Identity::new(SPAKE2_IDENTITY),
    )
}

/// Calcula MAC de confirmação de chave (com tag de papel `sender`/`receiver`) usando BLAKE3-keyed.
pub fn compute_confirm_mac(shared_key: &[u8], slot_hash: &[u8; 32], role: &str) -> String {
    let key = blake3::derive_key("vagnarok-p2p spake2 confirm v1", shared_key);
    let mut hasher = blake3::Hasher::new_keyed(&key);
    hasher.update(slot_hash);
    hasher.update(role.as_bytes());
    hasher.finalize().to_hex().to_string()
}

/// Deriva um token de sessão estável a partir da chave SPAKE2 compartilhada.
pub fn derive_session_token(shared_key: &[u8], slot_hash: &[u8; 32]) -> String {
    let key = blake3::derive_key("vagnarok-p2p session token v1", shared_key);
    let mut hasher = blake3::Hasher::new_keyed(&key);
    hasher.update(slot_hash);
    hasher.finalize().to_hex().to_string()
}

/// Codifica bytes em hexadecimal minúsculo.
pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Decodifica hexadecimal para `Vec<u8>`.
pub fn hex_decode(input: &str) -> Result<Vec<u8>, String> {
    if !input.len().is_multiple_of(2) {
        return Err("comprimento hex ímpar".to_owned());
    }
    let mut out = Vec::with_capacity(input.len() / 2);
    let bytes = input.as_bytes();
    let (chunks, _) = bytes.as_chunks::<2>();
    for pair in chunks {
        let s = std::str::from_utf8(pair).map_err(|_| "hex inválido".to_owned())?;
        let val = u8::from_str_radix(s, 16).map_err(|_| "dígito hex inválido".to_owned())?;
        out.push(val);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spake2_symmetric_key_and_mac_match_and_reject_wrong_password() {
        let slot = [0x42u8; 32];
        let pwd_ok = [0x11u8; 32];
        let pwd_bad = [0x22u8; 32];

        let (s_a, msg_a) = start_spake2(&pwd_ok);
        let (s_b, msg_b) = start_spake2(&pwd_ok);
        let key_a = s_a.finish(&msg_b).expect("spake2 a");
        let key_b = s_b.finish(&msg_a).expect("spake2 b");
        assert_eq!(key_a, key_b);
        assert_eq!(
            compute_confirm_mac(&key_a, &slot, "sender"),
            compute_confirm_mac(&key_b, &slot, "sender")
        );

        let (s_c, msg_c) = start_spake2(&pwd_ok);
        let (s_d, msg_d) = start_spake2(&pwd_bad);
        let key_c = s_c.finish(&msg_d).expect("spake2 c");
        let key_d = s_d.finish(&msg_c).expect("spake2 d");
        assert_ne!(
            compute_confirm_mac(&key_c, &slot, "sender"),
            compute_confirm_mac(&key_d, &slot, "sender")
        );
    }

    #[test]
    fn agent_version_roundtrips_cleanly() {
        let encoded = encode_agent_version("PC-Sala|Test", "Windows");
        let (os, name) = decode_agent_version(&encoded).expect("decode ok");
        assert_eq!(os, "Windows");
        assert_eq!(name, "PC-SalaTest");
    }
}
