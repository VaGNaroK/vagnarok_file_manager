use std::io;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll};
use std::time::{Duration, Instant, UNIX_EPOCH};

use futures_util::StreamExt;
use futures_util::stream::FuturesOrdered;
use grammers_client::Client;
use grammers_client::media::{Downloadable, Media};
use grammers_client::message::InputMessage;
use grammers_mtsender::InvocationError;
use grammers_tl_types as tl;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncSeekExt, AsyncWriteExt, ReadBuf, SeekFrom};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

use crate::channel::DriveChannelRef;
use crate::error::TelegramError;
use crate::thumbnails::generate_upload_thumbnail_blocking;
use crate::types::{
    CloudEntry, CloudEntryKind, CloudSegment, SAFE_FREE_SEGMENT_BYTES, SAFE_PREMIUM_SEGMENT_BYTES,
    TelegramTransferProgress, UploadCheckpoint, generate_entry_id, infer_mime_from_name,
    normalize_cloud_folder_path, plan_upload_segments,
};

/// Tamanho de bloco alinhado do Telegram para `upload.getFile` (512 KiB).
pub const DOWNLOAD_CHUNK_SIZE: i32 = 512 * 1024;
/// Concorrência máxima inicial do downloader em pipeline (step-down automático 3 -> 1 em FLOOD_WAIT).
pub const DEFAULT_DOWNLOAD_CONCURRENCY: usize = 3;
/// Limite de tamanho para calcular `SHA-256` automático em uploads (2 GiB).
pub const AUTO_HASH_MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const FILE_MIGRATE_ERROR: i32 = 303;

pub type ProgressCallback = Arc<dyn Fn(TelegramTransferProgress) + Send + Sync>;
pub type CheckpointSaveFn = Arc<dyn Fn(&UploadCheckpoint) + Send + Sync>;

/// Abre um arquivo local para leitura em background respeitando o Windows File Locking (`AGENTS.md` #5):
/// usa `FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE` no Windows para nunca travar outros apps.
pub async fn open_local_file_shared(path: &Path) -> Result<tokio::fs::File, TelegramError> {
    let mut opts = tokio::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        // FILE_SHARE_READ (1) | FILE_SHARE_WRITE (2) | FILE_SHARE_DELETE (4) = 0x7
        opts.share_mode(0x7);
    }
    opts.open(path).await.map_err(|e| TelegramError::Io {
        path: path.to_path_buf(),
        message: e.to_string(),
    })
}

/// Gera fingerprint estável de um arquivo local (`path|size|mtime_nanos`) para checkpoints resumíveis.
pub fn compute_local_file_fingerprint(path: &Path, size_bytes: u64, mtime_nanos: u128) -> String {
    let mut hasher = Sha256::new();
    hasher.update(path.to_string_lossy().as_bytes());
    hasher.update(b"|");
    hasher.update(size_bytes.to_le_bytes());
    hasher.update(b"|");
    hasher.update(mtime_nanos.to_le_bytes());
    hex_lower(&hasher.finalize())
}

/// Calcula o hash `SHA-256` de um arquivo local em streaming (buffers de 512 KiB, cancelável e Windows-safe).
pub async fn compute_file_sha256_streaming(
    path: &Path,
    cancel: &CancellationToken,
) -> Result<String, TelegramError> {
    let mut file = open_local_file_shared(path).await?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 512 * 1024];
    loop {
        if cancel.is_cancelled() {
            return Err(TelegramError::Cancelled);
        }
        let n = file.read(&mut buf).await.map_err(|e| TelegramError::Io {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_lower(&hasher.finalize()))
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Clona uma ou mais mensagens existentes dentro do próprio canal `Vagnarok Drive`
/// (deduplicação com 0 bytes reenviados). Retorna os novos `message_id`s clonados.
pub async fn clone_channel_messages(
    client: &Client,
    channel: DriveChannelRef,
    source_msg_ids: &[i32],
) -> Result<Vec<i32>, TelegramError> {
    if source_msg_ids.is_empty() {
        return Ok(Vec::new());
    }
    let peer = channel.peer_ref();
    let forwarded = client
        .forward_messages(peer, source_msg_ids, peer)
        .await
        .map_err(TelegramError::from_invocation)?;
    let mut ids = Vec::with_capacity(source_msg_ids.len());
    for (idx, opt_msg) in forwarded.into_iter().enumerate() {
        if let Some(msg) = opt_msg {
            ids.push(msg.id());
        } else if let Some(&fallback) = source_msg_ids.get(idx) {
            ids.push(fallback);
        }
    }
    Ok(ids)
}

/// Wrapper `AsyncRead` que reporta progresso global de leitura (incluindo offset de segmentos anteriores)
/// e respeita `CancellationToken`.
struct ProgressReader<R> {
    inner: R,
    transfer_id: u64,
    name: String,
    base_offset: u64,
    total_bytes: u64,
    transferred_in_seg: u64,
    segment_index: usize,
    segment_total: usize,
    started_at: Instant,
    last_emit: Instant,
    cancel: CancellationToken,
    on_progress: Option<ProgressCallback>,
}

impl<R: AsyncRead + Unpin> AsyncRead for ProgressReader<R> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.cancel.is_cancelled() {
            return Poll::Ready(Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "transferência cancelada",
            )));
        }
        let before = buf.filled().len();
        let res = Pin::new(&mut self.inner).poll_read(cx, buf);
        if let Poll::Ready(Ok(())) = &res {
            let delta = buf.filled().len().saturating_sub(before) as u64;
            if delta > 0 {
                self.transferred_in_seg = self.transferred_in_seg.saturating_add(delta);
                let global_done = self.base_offset.saturating_add(self.transferred_in_seg);
                let elapsed_ms = self.last_emit.elapsed().as_millis();
                if elapsed_ms >= 80 || global_done >= self.total_bytes {
                    self.last_emit = Instant::now();
                    if let Some(cb) = &self.on_progress {
                        let secs = self.started_at.elapsed().as_secs_f64().max(0.001);
                        cb(TelegramTransferProgress {
                            id: self.transfer_id,
                            name: self.name.clone(),
                            is_upload: true,
                            transferred_bytes: global_done,
                            total_bytes: self.total_bytes,
                            speed_bps: self.transferred_in_seg as f64 / secs,
                            segment_index: self.segment_index,
                            segment_total: self.segment_total,
                            flood_wait_secs: None,
                        });
                    }
                }
            }
        }
        res
    }
}

/// Parâmetros de contexto para upload v2 (multi-segmento + checkpoints + dedupe + progresso ao vivo).
pub struct UploadRequest<'a> {
    pub local_path: &'a Path,
    pub display_name: Option<String>,
    pub dest_folder: &'a str,
    pub is_premium: bool,
    pub transfer_id: u64,
    pub skip_thumbnail: bool,
    pub precomputed_sha256: Option<String>,
    pub existing_checkpoint: Option<UploadCheckpoint>,
    pub on_checkpoint: Option<CheckpointSaveFn>,
    pub cancel: CancellationToken,
    pub on_progress: Option<ProgressCallback>,
}

/// Envia um arquivo local para o canal `Vagnarok Drive` com:
/// - divisão automática em múltiplos segmentos acima de 1,9 GiB (free) / 3,8 GiB (Premium);
/// - checkpoints persistíveis a cada segmento concluído para retomada limpa;
/// - geração automática de thumbnail JPEG `<= 320px` para imagens;
/// - backoff automático em `FLOOD_WAIT` respeitando `CancellationToken`.
pub async fn upload_local_file_v2(
    client: &Client,
    channel: DriveChannelRef,
    req: UploadRequest<'_>,
) -> Result<(CloudEntry, Option<Vec<u8>>, String), TelegramError> {
    let meta = tokio::fs::metadata(req.local_path)
        .await
        .map_err(|e| TelegramError::Io {
            path: req.local_path.to_path_buf(),
            message: e.to_string(),
        })?;
    if !meta.is_file() {
        return Err(TelegramError::Io {
            path: req.local_path.to_path_buf(),
            message: "o caminho selecionado não é um arquivo regular".to_owned(),
        });
    }
    let size_bytes = meta.len();
    let mtime_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let fingerprint = compute_local_file_fingerprint(req.local_path, size_bytes, mtime_nanos);

    let file_name = req.display_name.unwrap_or_else(|| {
        req.local_path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "arquivo".to_owned())
    });
    let mime = infer_mime_from_name(&file_name);

    let segment_cap = if req.is_premium {
        SAFE_PREMIUM_SEGMENT_BYTES
    } else {
        SAFE_FREE_SEGMENT_BYTES
    };
    let slices = plan_upload_segments(size_bytes, segment_cap);
    let total_segments = slices.len();

    // Gera miniatura JPEG em background para imagens antes de enviar (omitida em modo E2EE).
    let thumb_bytes = if req.skip_thumbnail {
        None
    } else {
        let thumb_path = req.local_path.to_path_buf();
        tokio::task::spawn_blocking(move || generate_upload_thumbnail_blocking(&thumb_path))
            .await
            .ok()
            .flatten()
    };

    if req.cancel.is_cancelled() {
        return Err(TelegramError::Cancelled);
    }

    // Retoma segmentos já concluídos se houver checkpoint compatível em `redb`.
    let mut completed_segments: Vec<CloudSegment> = match req.existing_checkpoint {
        Some(cp)
            if cp.fingerprint == fingerprint
                && cp.total_bytes == size_bytes
                && cp.segment_size == segment_cap
                && cp.completed_segments.len() < total_segments =>
        {
            tracing::info!(
                "retomando upload '{}' a partir do segmento {}/{}",
                file_name,
                cp.completed_segments.len() + 1,
                total_segments
            );
            cp.completed_segments
        }
        _ => Vec::new(),
    };

    let start_idx = completed_segments.len();
    for slice in slices.iter().skip(start_idx) {
        if req.cancel.is_cancelled() {
            return Err(TelegramError::Cancelled);
        }

        let seg_name = if total_segments == 1 {
            file_name.clone()
        } else {
            format!("{file_name}.part{:03}", slice.index + 1)
        };

        let sent_msg_id = upload_single_segment_with_retry(
            client,
            channel,
            req.local_path,
            slice.offset,
            slice.len,
            size_bytes,
            &file_name,
            &seg_name,
            &mime,
            if slice.index == 0 {
                thumb_bytes.as_deref()
            } else {
                None
            },
            req.transfer_id,
            slice.index,
            total_segments,
            &req.cancel,
            req.on_progress.clone(),
        )
        .await?;

        completed_segments.push(CloudSegment {
            message_id: sent_msg_id,
            size_bytes: slice.len,
        });

        // Salva checkpoint após cada segmento quando for arquivo multi-segmento.
        if total_segments > 1
            && let Some(save_cp) = &req.on_checkpoint
        {
            save_cp(&UploadCheckpoint {
                fingerprint: fingerprint.clone(),
                dest_folder: normalize_cloud_folder_path(req.dest_folder),
                file_name: file_name.clone(),
                total_bytes: size_bytes,
                segment_size: segment_cap,
                sha256: req.precomputed_sha256.clone(),
                completed_segments: completed_segments.clone(),
                updated_at: chrono::Utc::now().timestamp(),
            });
        }
    }

    if let Some(cb) = &req.on_progress {
        cb(TelegramTransferProgress {
            id: req.transfer_id,
            name: file_name.clone(),
            is_upload: true,
            transferred_bytes: size_bytes,
            total_bytes: size_bytes,
            speed_bps: 0.0,
            segment_index: total_segments.saturating_sub(1),
            segment_total: total_segments,
            flood_wait_secs: None,
        });
    }

    let primary_msg_id = completed_segments
        .first()
        .map(|s| s.message_id)
        .unwrap_or(0);
    let segments_field = if completed_segments.len() > 1 {
        completed_segments
    } else {
        Vec::new()
    };

    let entry = CloudEntry {
        id: generate_entry_id(),
        name: file_name,
        folder_path: normalize_cloud_folder_path(req.dest_folder),
        kind: CloudEntryKind::File,
        size_bytes,
        mime,
        message_id: primary_msg_id,
        segments: segments_field,
        sha256: req.precomputed_sha256,
        enc: None,
        uploaded_at: chrono::Utc::now().timestamp(),
        last_opened_at: None,
        starred: false,
        archived: false,
        trashed: false,
        trashed_at: None,
    };

    Ok((entry, thumb_bytes, fingerprint))
}

#[allow(clippy::too_many_arguments)]
async fn upload_single_segment_with_retry(
    client: &Client,
    channel: DriveChannelRef,
    local_path: &Path,
    offset: u64,
    seg_len: u64,
    total_bytes: u64,
    display_name: &str,
    seg_name: &str,
    mime: &str,
    thumb_bytes: Option<&[u8]>,
    transfer_id: u64,
    segment_index: usize,
    segment_total: usize,
    cancel: &CancellationToken,
    on_progress: Option<ProgressCallback>,
) -> Result<i32, TelegramError> {
    let mut attempts = 0u32;
    loop {
        attempts += 1;
        let mut file = open_local_file_shared(local_path).await?;
        if offset > 0 {
            file.seek(SeekFrom::Start(offset))
                .await
                .map_err(|e| TelegramError::Io {
                    path: local_path.to_path_buf(),
                    message: e.to_string(),
                })?;
        }
        let limited = file.take(seg_len);
        let mut reader = ProgressReader {
            inner: limited,
            transfer_id,
            name: display_name.to_owned(),
            base_offset: offset,
            total_bytes,
            transferred_in_seg: 0,
            segment_index,
            segment_total,
            started_at: Instant::now(),
            last_emit: Instant::now(),
            cancel: cancel.clone(),
            on_progress: on_progress.clone(),
        };

        let uploaded = match client
            .upload_stream(&mut reader, seg_len as usize, seg_name.to_owned())
            .await
        {
            Ok(u) => u,
            Err(err) => {
                if cancel.is_cancelled() {
                    return Err(TelegramError::Cancelled);
                }
                if attempts < 3 {
                    sleep_cancellable(Duration::from_secs(2 * u64::from(attempts)), cancel).await?;
                    continue;
                }
                return Err(TelegramError::Rpc(format!(
                    "falha no upload para o Telegram: {err}"
                )));
            }
        };

        let mut msg = InputMessage::new().document(uploaded).mime_type(mime);
        if let Some(thumb) = thumb_bytes {
            let mut cursor = io::Cursor::new(thumb.to_vec());
            if let Ok(uploaded_thumb) = client
                .upload_stream(&mut cursor, thumb.len(), "thumb.jpg".to_owned())
                .await
            {
                msg = msg.thumbnail(uploaded_thumb);
            }
        }

        match client.send_message(channel.peer_ref(), msg).await {
            Ok(sent) => return Ok(sent.id()),
            Err(err) => {
                let mapped = TelegramError::from_invocation(err);
                if let TelegramError::FloodWait { seconds } = mapped
                    && attempts <= 5
                {
                    let total_wait = seconds.saturating_add(1);
                    for rem in (1..=total_wait).rev() {
                        if let Some(cb) = &on_progress {
                            cb(TelegramTransferProgress {
                                id: transfer_id,
                                name: display_name.to_owned(),
                                is_upload: true,
                                transferred_bytes: offset.saturating_add(seg_len),
                                total_bytes,
                                speed_bps: 0.0,
                                segment_index,
                                segment_total,
                                flood_wait_secs: Some(rem),
                            });
                        }
                        sleep_cancellable(Duration::from_secs(1), cancel).await?;
                    }
                    continue;
                }
                return Err(mapped);
            }
        }
    }
}

/// Baixa um arquivo (simples ou multi-segmento) do canal `Vagnarok Drive` usando:
/// - **pipeline concorrente de até 3 RPCs `upload.GetFile`** em ordem estrita de offset;
/// - **step-down adaptativo `3 -> 1`** em `FLOOD_WAIT`;
/// - roteamento automático de DC (`FILE_MIGRATE_X`) e refresh automático de `FILE_REFERENCE_EXPIRED`;
/// - escrita em arquivo `.vagnarok.part` + rename atômico (Windows-safe).
#[allow(clippy::too_many_arguments)]
pub async fn download_cloud_file_v2(
    client: &Client,
    channel: DriveChannelRef,
    entry: &CloudEntry,
    dest_path: &Path,
    transfer_id: u64,
    cancel: CancellationToken,
    on_progress: Option<ProgressCallback>,
) -> Result<PathBuf, TelegramError> {
    if entry.is_folder() || (entry.message_id <= 0 && entry.segments.is_empty()) {
        return Err(TelegramError::EntryNotFound(entry.name.clone()));
    }

    let segment_plan: Vec<(i32, u64)> = if !entry.segments.is_empty() {
        entry
            .segments
            .iter()
            .map(|s| (s.message_id, s.size_bytes))
            .collect()
    } else {
        vec![(entry.message_id, entry.size_bytes)]
    };

    if let Some(parent) = dest_path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| TelegramError::Io {
                path: parent.to_path_buf(),
                message: e.to_string(),
            })?;
    }

    let part_path = temp_part_path(dest_path);
    let mut out_file =
        tokio::fs::File::create(&part_path)
            .await
            .map_err(|e| TelegramError::Io {
                path: part_path.clone(),
                message: e.to_string(),
            })?;

    let total_segments = segment_plan.len();
    let total_bytes = entry.size_bytes;
    let mut global_transferred = 0u64;
    let started_at = Instant::now();
    let concurrency_cap = Arc::new(AtomicUsize::new(DEFAULT_DOWNLOAD_CONCURRENCY));

    for (seg_idx, (msg_id, expected_seg_size)) in segment_plan.into_iter().enumerate() {
        let res = download_segment_pipelined(
            client,
            channel,
            msg_id,
            expected_seg_size,
            &mut out_file,
            &part_path,
            &entry.name,
            transfer_id,
            seg_idx,
            total_segments,
            total_bytes,
            &mut global_transferred,
            started_at,
            Arc::clone(&concurrency_cap),
            &cancel,
            on_progress.clone(),
        )
        .await;
        if let Err(err) = res {
            drop(out_file);
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err(err);
        }
    }

    out_file.flush().await.map_err(|e| TelegramError::Io {
        path: part_path.clone(),
        message: e.to_string(),
    })?;
    drop(out_file);

    #[cfg(windows)]
    if dest_path.exists() {
        let _ = tokio::fs::remove_file(dest_path).await;
    }

    tokio::fs::rename(&part_path, dest_path)
        .await
        .map_err(|e| TelegramError::Io {
            path: dest_path.to_path_buf(),
            message: e.to_string(),
        })?;

    if let Some(cb) = &on_progress {
        cb(TelegramTransferProgress {
            id: transfer_id,
            name: entry.name.clone(),
            is_upload: false,
            transferred_bytes: global_transferred,
            total_bytes: total_bytes.max(global_transferred),
            speed_bps: 0.0,
            segment_index: total_segments.saturating_sub(1),
            segment_total: total_segments,
            flood_wait_secs: None,
        });
    }

    Ok(dest_path.to_path_buf())
}

#[allow(clippy::too_many_arguments)]
async fn download_segment_pipelined(
    client: &Client,
    channel: DriveChannelRef,
    message_id: i32,
    expected_seg_size: u64,
    out_file: &mut tokio::fs::File,
    part_path: &Path,
    entry_name: &str,
    transfer_id: u64,
    segment_index: usize,
    segment_total: usize,
    total_bytes: u64,
    global_transferred: &mut u64,
    started_at: Instant,
    concurrency_cap: Arc<AtomicUsize>,
    cancel: &CancellationToken,
    on_progress: Option<ProgressCallback>,
) -> Result<(), TelegramError> {
    let mut media = fetch_message_media(client, channel, message_id, entry_name).await?;
    let seg_size = media.size().map(|s| s as u64).unwrap_or(expected_seg_size);

    // Fallback instantâneo para mídia inline pré-carregada
    if let Some(inline_bytes) = media.to_data() {
        out_file
            .write_all(&inline_bytes)
            .await
            .map_err(|e| TelegramError::Io {
                path: part_path.to_path_buf(),
                message: e.to_string(),
            })?;
        *global_transferred = global_transferred.saturating_add(inline_bytes.len() as u64);
        return Ok(());
    }

    let mut location = media
        .to_raw_input_location()
        .ok_or_else(|| TelegramError::EntryNotFound(entry_name.to_owned()))?;
    let mut active_dc = media.dc_id();

    let chunk_size = DOWNLOAD_CHUNK_SIZE as u64;
    let total_chunks = if seg_size == 0 {
        1
    } else {
        seg_size.div_ceil(chunk_size)
    };

    let mut next_chunk_to_write: u64 = 0;
    let mut last_emit = Instant::now();
    let mut write_buf: Vec<u8> = Vec::with_capacity(2 * 1024 * 1024);

    while next_chunk_to_write < total_chunks {
        if cancel.is_cancelled() {
            return Err(TelegramError::Cancelled);
        }

        let workers = concurrency_cap
            .load(Ordering::Relaxed)
            .clamp(1, DEFAULT_DOWNLOAD_CONCURRENCY);
        let batch_end = (next_chunk_to_write + workers as u64).min(total_chunks);
        let sem = Arc::new(Semaphore::new(workers));
        let mut inflight = FuturesOrdered::new();

        for chunk_idx in next_chunk_to_write..batch_end {
            let offset = (chunk_idx * chunk_size) as i64;
            let client_cl = client.clone();
            let loc_cl = location.clone();
            let dc_opt = active_dc;
            let sem_cl = Arc::clone(&sem);
            inflight.push_back(async move {
                let _permit = sem_cl.acquire().await;
                let req = tl::functions::upload::GetFile {
                    precise: false,
                    cdn_supported: false,
                    location: loc_cl,
                    offset,
                    limit: DOWNLOAD_CHUNK_SIZE,
                };
                let res = match dc_opt {
                    Some(dc) => client_cl.invoke_in_dc(dc, &req).await,
                    None => client_cl.invoke(&req).await,
                };
                (chunk_idx, res)
            });
        }

        let mut need_refresh_fileref = false;
        let mut need_retry_from_current = false;

        while let Some((chunk_idx, res)) = inflight.next().await {
            if cancel.is_cancelled() {
                return Err(TelegramError::Cancelled);
            }
            match res {
                Ok(tl::enums::upload::File::File(f)) => {
                    let is_short = f.bytes.len() < DOWNLOAD_CHUNK_SIZE as usize;
                    write_buf.extend_from_slice(&f.bytes);
                    *global_transferred = global_transferred.saturating_add(f.bytes.len() as u64);
                    next_chunk_to_write = chunk_idx + 1;

                    // Flush em lote de 2 MiB para reduzir syscalls no Linux e Windows.
                    if write_buf.len() >= 2 * 1024 * 1024 {
                        out_file
                            .write_all(&write_buf)
                            .await
                            .map_err(|e| TelegramError::Io {
                                path: part_path.to_path_buf(),
                                message: e.to_string(),
                            })?;
                        write_buf.clear();
                    }

                    if last_emit.elapsed().as_millis() >= 80 {
                        last_emit = Instant::now();
                        if let Some(cb) = &on_progress {
                            let secs = started_at.elapsed().as_secs_f64().max(0.001);
                            cb(TelegramTransferProgress {
                                id: transfer_id,
                                name: entry_name.to_owned(),
                                is_upload: false,
                                transferred_bytes: *global_transferred,
                                total_bytes: total_bytes.max(*global_transferred),
                                speed_bps: *global_transferred as f64 / secs,
                                segment_index,
                                segment_total,
                                flood_wait_secs: None,
                            });
                        }
                    }

                    if is_short {
                        // Atingiu o fim real do arquivo no Telegram.
                        next_chunk_to_write = total_chunks;
                        break;
                    }
                }
                Ok(tl::enums::upload::File::CdnRedirect(_)) => {
                    return Err(TelegramError::Rpc(
                        "CDN redirect não suportado neste modo".to_owned(),
                    ));
                }
                Err(InvocationError::Rpc(rpc)) if rpc.code == FILE_MIGRATE_ERROR => {
                    if let Some(new_dc) = rpc.value {
                        active_dc = Some(new_dc as i32);
                        need_retry_from_current = true;
                        break;
                    }
                    return Err(TelegramError::Rpc(rpc.to_string()));
                }
                Err(InvocationError::Rpc(rpc))
                    if rpc.name == "FLOOD_WAIT" || rpc.name == "SLOWMODE_WAIT" =>
                {
                    // Step-down adaptativo de concorrência: 3 -> 1 em FLOOD_WAIT!
                    concurrency_cap.store(1, Ordering::Relaxed);
                    let wait_secs = rpc.value.unwrap_or(5);
                    if let Some(cb) = &on_progress {
                        cb(TelegramTransferProgress {
                            id: transfer_id,
                            name: entry_name.to_owned(),
                            is_upload: false,
                            transferred_bytes: *global_transferred,
                            total_bytes: total_bytes.max(*global_transferred),
                            speed_bps: 0.0,
                            segment_index,
                            segment_total,
                            flood_wait_secs: Some(wait_secs),
                        });
                    }
                    sleep_cancellable(Duration::from_secs(u64::from(wait_secs) + 1), cancel)
                        .await?;
                    need_retry_from_current = true;
                    break;
                }
                Err(InvocationError::Rpc(rpc))
                    if rpc.name.starts_with("FILE_REFERENCE_")
                        || rpc.name == "FILEREF_UPGRADE_NEEDED" =>
                {
                    need_refresh_fileref = true;
                    break;
                }
                Err(err) => {
                    return Err(TelegramError::from_invocation(err));
                }
            }
        }

        if need_refresh_fileref {
            media = fetch_message_media(client, channel, message_id, entry_name).await?;
            location = media
                .to_raw_input_location()
                .ok_or_else(|| TelegramError::EntryNotFound(entry_name.to_owned()))?;
            active_dc = media.dc_id();
            continue;
        }
        if need_retry_from_current {
            continue;
        }
    }

    if !write_buf.is_empty() {
        out_file
            .write_all(&write_buf)
            .await
            .map_err(|e| TelegramError::Io {
                path: part_path.to_path_buf(),
                message: e.to_string(),
            })?;
    }

    Ok(())
}

async fn fetch_message_media(
    client: &Client,
    channel: DriveChannelRef,
    message_id: i32,
    entry_name: &str,
) -> Result<Media, TelegramError> {
    let msgs = client
        .get_messages_by_id(channel.peer_ref(), &[message_id])
        .await
        .map_err(TelegramError::from_invocation)?;
    let Some(Some(msg)) = msgs.into_iter().next() else {
        return Err(TelegramError::EntryNotFound(entry_name.to_owned()));
    };
    msg.media()
        .ok_or_else(|| TelegramError::EntryNotFound(entry_name.to_owned()))
}

async fn sleep_cancellable(
    duration: Duration,
    cancel: &CancellationToken,
) -> Result<(), TelegramError> {
    tokio::select! {
        _ = tokio::time::sleep(duration) => Ok(()),
        _ = cancel.cancelled() => Err(TelegramError::Cancelled),
    }
}

fn temp_part_path(dest: &Path) -> PathBuf {
    let mut os = dest.as_os_str().to_os_string();
    os.push(".vagnarok.part");
    PathBuf::from(os)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_multi_segment_uploads_deterministically() {
        let single = plan_upload_segments(500 * 1024 * 1024, SAFE_FREE_SEGMENT_BYTES);
        assert_eq!(single.len(), 1);
        assert_eq!(single[0].offset, 0);
        assert_eq!(single[0].len, 500 * 1024 * 1024);

        let total = 4_500 * 1024 * 1024u64;
        let multi = plan_upload_segments(total, SAFE_FREE_SEGMENT_BYTES);
        assert_eq!(multi.len(), 3);
        assert_eq!(multi[0].offset, 0);
        assert_eq!(multi[0].len, SAFE_FREE_SEGMENT_BYTES);
        assert_eq!(multi[1].offset, SAFE_FREE_SEGMENT_BYTES);
        assert_eq!(multi[1].len, SAFE_FREE_SEGMENT_BYTES);
        assert_eq!(multi[2].offset, 2 * SAFE_FREE_SEGMENT_BYTES);
        assert_eq!(multi.iter().map(|s| s.len).sum::<u64>(), total);
    }

    #[test]
    fn computes_streaming_sha256_and_fingerprint() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("sample.bin");
        std::fs::write(&path, b"vagnarok-telegram-drive").expect("write");

        let rt = tokio::runtime::Runtime::new().expect("rt");
        let hash = rt
            .block_on(compute_file_sha256_streaming(
                &path,
                &CancellationToken::new(),
            ))
            .expect("sha256");
        assert_eq!(hash.len(), 64);

        let fp1 = compute_local_file_fingerprint(&path, 23, 100);
        let fp2 = compute_local_file_fingerprint(&path, 23, 101);
        assert_ne!(fp1, fp2);
    }
}
