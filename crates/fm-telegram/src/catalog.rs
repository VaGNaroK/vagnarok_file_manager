use std::collections::HashSet;
use std::io::{Read, Write};

use base64::Engine as _;
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde::{Deserialize, Serialize};

use crate::crypto::CloudE2eeConfig;
use crate::error::TelegramError;
use crate::types::{CloudCatalog, CloudEntry};

pub const VAGNAROK_DRIVE_CHANNEL_TITLE: &str = "Vagnarok Drive";
pub const VAGNAROK_DRIVE_CHANNEL_ABOUT: &str =
    "Vagnarok File Manager — armazenamento pessoal exclusivo na nuvem do Telegram.";
pub const CATALOG_VERSION: u32 = 1;
pub const CATALOG_PREFIX: &str = "vagnarok_drive_v1 gz:";
pub const TELEGRAM_TEXT_LIMIT: usize = 4096;
pub const CHUNK_TEXT_TARGET: usize = 3800;
pub const CHUNK_ENTRY_CAP: usize = 50;

/// Payload JSON de um único chunk fixado no canal `Vagnarok Drive`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogChunkPayload {
    pub vagnarok_drive: bool,
    pub version: u32,
    pub revision: u64,
    pub updated_at: i64,
    pub chunk_index: usize,
    pub total_chunks: usize,
    /// IDs das mensagens dos chunks `1..total_chunks` codificados em delta base36 (presente no chunk 0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chunk_ids_b36: Option<String>,
    /// Metadados públicos de criptografia cliente E2EE (`VGE1`, presente no chunk 0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub e2ee: Option<CloudE2eeConfig>,
    pub entries: Vec<CloudEntry>,
}

/// Chunk decodificado junto ao `message_id` real no canal.
#[derive(Debug, Clone)]
pub struct ParsedCatalogChunk {
    pub msg_id: i32,
    pub payload: CatalogChunkPayload,
    pub continuation_msg_ids: Vec<i32>,
}

/// Codifica IDs de mensagens positivos em delta base36 compactos (ex.: `"2s,1,3,-2"`).
pub fn encode_chunk_ids(ids: &[i32]) -> Result<String, TelegramError> {
    if ids.is_empty() {
        return Ok(String::new());
    }
    if ids.iter().any(|&id| id <= 0) {
        return Err(TelegramError::Catalog(
            "IDs de chunk do catálogo devem ser positivos".to_owned(),
        ));
    }
    let mut parts = Vec::with_capacity(ids.len());
    parts.push(to_base36(ids[0] as u64));
    for window in ids.windows(2) {
        let delta = i64::from(window[1]) - i64::from(window[0]);
        let mag = to_base36(delta.unsigned_abs());
        if delta < 0 {
            parts.push(format!("-{mag}"));
        } else {
            parts.push(mag);
        }
    }
    Ok(parts.join(","))
}

/// Decodifica IDs de mensagens codificados por [`encode_chunk_ids`].
pub fn decode_chunk_ids(encoded: &str) -> Result<Vec<i32>, TelegramError> {
    if encoded.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut parts = encoded.split(',');
    let first_str = parts
        .next()
        .ok_or_else(|| TelegramError::Catalog("lista de chunks vazia".to_owned()))?;
    let first = i64::from_str_radix(first_str, 36)
        .map_err(|_| TelegramError::Catalog(format!("primeiro ID inválido: {first_str}")))?;
    if first <= 0 || first > i64::from(i32::MAX) {
        return Err(TelegramError::Catalog(
            "primeiro ID de chunk fora do intervalo".to_owned(),
        ));
    }
    let mut current = first;
    let mut ids = vec![current as i32];

    for part in parts {
        if part.is_empty() {
            return Err(TelegramError::Catalog(
                "segmento vazio em chunk_ids_b36".to_owned(),
            ));
        }
        let (negative, digits) = match part.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, part),
        };
        let mag = i64::from_str_radix(digits, 36)
            .map_err(|_| TelegramError::Catalog(format!("delta de chunk inválido: {part}")))?;
        current += if negative { -mag } else { mag };
        if current <= 0 || current > i64::from(i32::MAX) {
            return Err(TelegramError::Catalog(
                "ID de chunk reconstruído fora do intervalo".to_owned(),
            ));
        }
        ids.push(current as i32);
    }
    Ok(ids)
}

fn to_base36(mut value: u64) -> String {
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if value == 0 {
        return "0".to_owned();
    }
    let mut buf = Vec::new();
    while value > 0 {
        buf.push(DIGITS[(value % 36) as usize]);
        value /= 36;
    }
    buf.reverse();
    String::from_utf8(buf).unwrap_or_else(|_| "0".to_owned())
}

/// Comprime e codifica um `CatalogChunkPayload` no formato de texto aceito pelo Telegram (`<= 4096` chars).
pub fn encode_chunk_message(payload: &CatalogChunkPayload) -> Result<String, TelegramError> {
    let json = serde_json::to_vec(payload)
        .map_err(|e| TelegramError::Catalog(format!("falha ao serializar catálogo: {e}")))?;
    let mut encoder = GzEncoder::new(Vec::new(), Compression::new(6));
    encoder
        .write_all(&json)
        .map_err(|e| TelegramError::Catalog(format!("falha ao comprimir catálogo: {e}")))?;
    let gz = encoder
        .finish()
        .map_err(|e| TelegramError::Catalog(format!("falha ao finalizar gzip: {e}")))?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(gz);
    let message = format!("{CATALOG_PREFIX}{b64}");
    if message.len() > TELEGRAM_TEXT_LIMIT {
        return Err(TelegramError::Catalog(format!(
            "chunk excedeu o limite do Telegram ({} > {TELEGRAM_TEXT_LIMIT})",
            message.len()
        )));
    }
    Ok(message)
}

/// Faz o parse de uma mensagem de texto do canal no formato `vagnarok_drive_v1 gz:<base64>`.
pub fn parse_chunk_message(msg_id: i32, text: &str) -> Result<ParsedCatalogChunk, TelegramError> {
    let trimmed = text.trim();
    let b64 = trimmed.strip_prefix(CATALOG_PREFIX).ok_or_else(|| {
        TelegramError::Catalog("mensagem não é um chunk Vagnarok Drive".to_owned())
    })?;
    let gz = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| TelegramError::Catalog(format!("base64 inválido no catálogo: {e}")))?;
    let mut decoder = GzDecoder::new(&gz[..]);
    let mut json = Vec::new();
    decoder
        .read_to_end(&mut json)
        .map_err(|e| TelegramError::Catalog(format!("gzip inválido no catálogo: {e}")))?;
    let payload: CatalogChunkPayload = serde_json::from_slice(&json)
        .map_err(|e| TelegramError::Catalog(format!("JSON inválido no catálogo: {e}")))?;
    if !payload.vagnarok_drive || payload.version != CATALOG_VERSION {
        return Err(TelegramError::Catalog(format!(
            "versão de catálogo incompatível: {}",
            payload.version
        )));
    }
    let continuation_msg_ids = match payload.chunk_ids_b36.as_deref() {
        Some(encoded) if !encoded.is_empty() => decode_chunk_ids(encoded)?,
        _ => Vec::new(),
    };
    Ok(ParsedCatalogChunk {
        msg_id,
        payload,
        continuation_msg_ids,
    })
}

/// Indica rapidamente se um texto pertence ao cabeçalho do catálogo do Vagnarok Drive.
pub fn is_vagnarok_catalog_message(text: &str) -> bool {
    text.trim_start().starts_with(CATALOG_PREFIX)
}

/// Divide as entradas do catálogo em lotes que cabem com folga no limite de 4096 caracteres do Telegram.
///
/// Preserva ao máximo as fronteiras anteriores (`previous_layout`) para que adicionar novos arquivos
/// altere apenas o chunk final + manifesto (reduzindo edições e risco de `FLOOD_WAIT`).
pub fn partition_entries_append_stable(
    catalog: &CloudCatalog,
    previous_layout: &[Vec<String>],
) -> Result<Vec<Vec<CloudEntry>>, TelegramError> {
    if catalog.entries.is_empty() {
        return Ok(vec![Vec::new()]);
    }

    let mut by_id: std::collections::HashMap<&str, &CloudEntry> =
        catalog.entries.iter().map(|e| (e.id.as_str(), e)).collect();
    let mut buckets: Vec<Vec<CloudEntry>> = Vec::new();

    // 1. Reconstrói lotes anteriores preservando IDs que ainda existem no catálogo.
    for prev_ids in previous_layout {
        let mut bucket = Vec::new();
        for id in prev_ids {
            if let Some(entry) = by_id.remove(id.as_str()) {
                bucket.push(entry.clone());
            }
        }
        if !bucket.is_empty() {
            let mut split = fit_entries_within_limit(catalog, bucket, buckets.is_empty())?;
            buckets.append(&mut split);
        }
    }

    // 2. Anexa entradas novas (na ordem original do catálogo) no último lote ou em novos lotes.
    let remaining: Vec<CloudEntry> = catalog
        .entries
        .iter()
        .filter(|e| by_id.contains_key(e.id.as_str()))
        .cloned()
        .collect();

    for entry in remaining {
        let is_manifest = buckets.len() == 1;
        if let Some(last) = buckets.last_mut()
            && last.len() < CHUNK_ENTRY_CAP
        {
            last.push(entry.clone());
            if estimate_chunk_encoded_len(catalog, last, is_manifest)? <= CHUNK_TEXT_TARGET {
                continue;
            }
            last.pop();
        }
        buckets.push(vec![entry]);
    }

    if buckets.is_empty() {
        buckets.push(Vec::new());
    }
    Ok(buckets)
}

fn fit_entries_within_limit(
    catalog: &CloudCatalog,
    entries: Vec<CloudEntry>,
    first_is_manifest: bool,
) -> Result<Vec<Vec<CloudEntry>>, TelegramError> {
    let mut out: Vec<Vec<CloudEntry>> = Vec::new();
    let mut current: Vec<CloudEntry> = Vec::new();
    for entry in entries {
        let is_manifest = first_is_manifest && out.is_empty();
        current.push(entry);
        let too_many = current.len() > CHUNK_ENTRY_CAP;
        let too_large =
            estimate_chunk_encoded_len(catalog, &current, is_manifest)? > CHUNK_TEXT_TARGET;
        if (too_many || too_large) && current.len() > 1 {
            let popped = current.pop().expect("len > 1");
            out.push(current);
            current = vec![popped];
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    Ok(out)
}

fn estimate_chunk_encoded_len(
    catalog: &CloudCatalog,
    entries: &[CloudEntry],
    is_manifest: bool,
) -> Result<usize, TelegramError> {
    // Reserva espaço folgado para `chunk_ids_b36` no manifesto (chunk 0).
    let placeholder_ids = is_manifest.then(|| "zzzz,".repeat(24));
    let payload = CatalogChunkPayload {
        vagnarok_drive: true,
        version: CATALOG_VERSION,
        revision: catalog.revision,
        updated_at: catalog.updated_at,
        chunk_index: if is_manifest { 0 } else { 1 },
        total_chunks: 100,
        chunk_ids_b36: placeholder_ids,
        e2ee: if is_manifest {
            catalog.e2ee.clone()
        } else {
            None
        },
        entries: entries.to_vec(),
    };
    let json = serde_json::to_vec(&payload)
        .map_err(|e| TelegramError::Catalog(format!("falha ao estimar chunk: {e}")))?;
    let mut encoder = GzEncoder::new(Vec::new(), Compression::new(6));
    encoder
        .write_all(&json)
        .map_err(|e| TelegramError::Catalog(format!("falha ao comprimir estimativa: {e}")))?;
    let gz = encoder
        .finish()
        .map_err(|e| TelegramError::Catalog(format!("falha ao finalizar estimativa: {e}")))?;
    let b64_len = gz.len().div_ceil(3) * 4;
    Ok(CATALOG_PREFIX.len() + b64_len)
}

/// Monta os textos finais prontos para envio/edição a partir dos lotes e IDs de continuação.
pub fn encode_all_chunks(
    catalog: &CloudCatalog,
    buckets: &[Vec<CloudEntry>],
    continuation_msg_ids: &[i32],
) -> Result<Vec<String>, TelegramError> {
    let total_chunks = buckets.len().max(1);
    if continuation_msg_ids.len() + 1 != total_chunks {
        return Err(TelegramError::Catalog(format!(
            "quantidade de IDs de continuação ({}) incompatível com total de chunks ({total_chunks})",
            continuation_msg_ids.len()
        )));
    }
    let encoded_ids = if continuation_msg_ids.is_empty() {
        None
    } else {
        Some(encode_chunk_ids(continuation_msg_ids)?)
    };

    let mut messages = Vec::with_capacity(total_chunks);
    for (idx, entries) in buckets.iter().enumerate() {
        let payload = CatalogChunkPayload {
            vagnarok_drive: true,
            version: CATALOG_VERSION,
            revision: catalog.revision,
            updated_at: catalog.updated_at,
            chunk_index: idx,
            total_chunks,
            chunk_ids_b36: if idx == 0 { encoded_ids.clone() } else { None },
            e2ee: if idx == 0 { catalog.e2ee.clone() } else { None },
            entries: entries.clone(),
        };
        messages.push(encode_chunk_message(&payload)?);
    }
    Ok(messages)
}

/// Reconstrói o [`CloudCatalog`] completo a partir de todos os chunks decodificados.
pub fn reassemble_catalog(
    mut chunks: Vec<ParsedCatalogChunk>,
) -> Result<CloudCatalog, TelegramError> {
    chunks.sort_by_key(|c| c.payload.chunk_index);
    let manifest = chunks
        .first()
        .ok_or_else(|| TelegramError::Catalog("nenhum chunk de catálogo encontrado".to_owned()))?;
    if manifest.payload.chunk_index != 0 {
        return Err(TelegramError::Catalog(
            "manifesto (chunk 0) ausente no catálogo remoto".to_owned(),
        ));
    }

    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut entries = Vec::new();
    for chunk in &chunks {
        for entry in &chunk.payload.entries {
            if seen_ids.insert(entry.id.clone()) {
                entries.push(entry.clone());
            }
        }
    }

    Ok(CloudCatalog {
        version: manifest.payload.version,
        revision: manifest.payload.revision,
        updated_at: manifest.payload.updated_at,
        e2ee: manifest.payload.e2ee.clone(),
        entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::CloudEntryKind;

    fn sample_entry(idx: usize) -> CloudEntry {
        CloudEntry {
            id: format!("entry-{idx:04}"),
            name: format!("documento_projeto_{idx:04}.pdf"),
            folder_path: if idx.is_multiple_of(3) {
                "/Projetos/2026".to_owned()
            } else {
                "/".to_owned()
            },
            kind: CloudEntryKind::File,
            size_bytes: 1024 * (idx as u64 + 1),
            mime: "application/pdf".to_owned(),
            message_id: 100 + idx as i32,
            segments: vec![],
            sha256: None,
            enc: None,
            uploaded_at: 1_750_000_000 + idx as i64,
            last_opened_at: None,
            starred: idx.is_multiple_of(5),
            archived: false,
            trashed: false,
            trashed_at: None,
        }
    }

    #[test]
    fn delta_chunk_ids_roundtrip() {
        let ids = vec![42, 43, 45, 120, 118, 99999];
        let encoded = encode_chunk_ids(&ids).expect("encode");
        let decoded = decode_chunk_ids(&encoded).expect("decode");
        assert_eq!(decoded, ids);
    }

    #[test]
    fn catalog_multi_chunk_roundtrip_and_append_stability() {
        let mut catalog = CloudCatalog {
            version: CATALOG_VERSION,
            revision: 7,
            updated_at: 1_750_001_000,
            e2ee: None,
            entries: (0..130).map(sample_entry).collect(),
        };

        let buckets = partition_entries_append_stable(&catalog, &[]).expect("partition");
        assert!(
            buckets.len() >= 3,
            "expected multiple chunks for 130 entries"
        );

        let cont_ids: Vec<i32> = (0..buckets.len() - 1).map(|i| 500 + i as i32).collect();
        let encoded = encode_all_chunks(&catalog, &buckets, &cont_ids).expect("encode all");
        assert!(encoded.iter().all(|m| m.len() <= TELEGRAM_TEXT_LIMIT));

        let parsed: Vec<ParsedCatalogChunk> = encoded
            .iter()
            .enumerate()
            .map(|(i, text)| {
                let msg_id = if i == 0 { 10 } else { cont_ids[i - 1] };
                parse_chunk_message(msg_id, text).expect("parse")
            })
            .collect();
        assert_eq!(parsed[0].continuation_msg_ids, cont_ids);

        let restored = reassemble_catalog(parsed).expect("reassemble");
        assert_eq!(restored.entries.len(), 130);
        assert_eq!(restored.revision, 7);

        // Adiciona mais 1 entrada preservando o layout anterior: chunk 0 não muda!
        let prev_layout: Vec<Vec<String>> = buckets
            .iter()
            .map(|b| b.iter().map(|e| e.id.clone()).collect())
            .collect();
        catalog.entries.push(sample_entry(999));
        let next_buckets =
            partition_entries_append_stable(&catalog, &prev_layout).expect("repartition");
        assert_eq!(
            next_buckets[0].iter().map(|e| &e.id).collect::<Vec<_>>(),
            buckets[0].iter().map(|e| &e.id).collect::<Vec<_>>()
        );
    }
}
