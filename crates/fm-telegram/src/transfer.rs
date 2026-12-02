use std::io;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Instant;

use grammers_client::Client;
use grammers_client::message::InputMessage;
use tokio::io::{AsyncRead, AsyncWriteExt, ReadBuf};
use tokio_util::sync::CancellationToken;

use crate::channel::DriveChannelRef;
use crate::error::TelegramError;
use crate::thumbnails::generate_upload_thumbnail_blocking;
use crate::types::{
    CloudEntry, CloudEntryKind, TelegramTransferProgress, generate_entry_id, infer_mime_from_name,
    normalize_cloud_folder_path,
};

/// Limite seguro para upload de arquivo único na Fase 1 (2 GiB - margem).
pub const MAX_SINGLE_UPLOAD_BYTES: u64 = 1_950 * 1024 * 1024;
const DOWNLOAD_CHUNK_SIZE: i32 = 512 * 1024;

pub type ProgressCallback = Arc<dyn Fn(TelegramTransferProgress) + Send + Sync>;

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

/// Wrapper `AsyncRead` que reporta progresso de leitura e respeita `CancellationToken`.
struct ProgressReader<R> {
    inner: R,
    transfer_id: u64,
    name: String,
    total_bytes: u64,
    transferred: u64,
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
                self.transferred = self.transferred.saturating_add(delta);
                let elapsed_ms = self.last_emit.elapsed().as_millis();
                if elapsed_ms >= 80 || self.transferred >= self.total_bytes {
                    self.last_emit = Instant::now();
                    if let Some(cb) = &self.on_progress {
                        let secs = self.started_at.elapsed().as_secs_f64().max(0.001);
                        cb(TelegramTransferProgress {
                            id: self.transfer_id,
                            name: self.name.clone(),
                            is_upload: true,
                            transferred_bytes: self.transferred,
                            total_bytes: self.total_bytes,
                            speed_bps: self.transferred as f64 / secs,
                        });
                    }
                }
            }
        }
        res
    }
}

/// Envia um arquivo local para o canal privado `Vagnarok Drive` como documento (preservando bytes originais),
/// gerando miniatura JPEG `<= 320px` quando for imagem, e retorna `(CloudEntry, Option<Vec<u8>>)`.
#[allow(clippy::too_many_arguments)]
pub async fn upload_local_file(
    client: &Client,
    channel: DriveChannelRef,
    local_path: &Path,
    dest_folder: &str,
    transfer_id: u64,
    cancel: CancellationToken,
    on_progress: Option<ProgressCallback>,
) -> Result<(CloudEntry, Option<Vec<u8>>), TelegramError> {
    let meta = tokio::fs::metadata(local_path)
        .await
        .map_err(|e| TelegramError::Io {
            path: local_path.to_path_buf(),
            message: e.to_string(),
        })?;
    if !meta.is_file() {
        return Err(TelegramError::Io {
            path: local_path.to_path_buf(),
            message: "o caminho selecionado não é um arquivo regular".to_owned(),
        });
    }
    let size_bytes = meta.len();
    if size_bytes > MAX_SINGLE_UPLOAD_BYTES {
        return Err(TelegramError::FileTooLarge {
            limit_mb: MAX_SINGLE_UPLOAD_BYTES / (1024 * 1024),
        });
    }

    let file_name = local_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "arquivo".to_owned());
    let mime = infer_mime_from_name(&file_name);

    // Gera miniatura JPEG em background para imagens antes de enviar.
    let thumb_path = local_path.to_path_buf();
    let thumb_bytes =
        tokio::task::spawn_blocking(move || generate_upload_thumbnail_blocking(&thumb_path))
            .await
            .ok()
            .flatten();

    if cancel.is_cancelled() {
        return Err(TelegramError::Cancelled);
    }

    let file = open_local_file_shared(local_path).await?;
    let mut reader = ProgressReader {
        inner: file,
        transfer_id,
        name: file_name.clone(),
        total_bytes: size_bytes,
        transferred: 0,
        started_at: Instant::now(),
        last_emit: Instant::now(),
        cancel: cancel.clone(),
        on_progress: on_progress.clone(),
    };

    let uploaded = client
        .upload_stream(&mut reader, size_bytes as usize, file_name.clone())
        .await
        .map_err(|e| {
            if cancel.is_cancelled() {
                TelegramError::Cancelled
            } else {
                TelegramError::Rpc(format!("falha no upload para o Telegram: {e}"))
            }
        })?;

    let mut msg = InputMessage::new().document(uploaded).mime_type(&mime);

    if let Some(ref thumb) = thumb_bytes {
        let mut cursor = io::Cursor::new(thumb.clone());
        if let Ok(uploaded_thumb) = client
            .upload_stream(&mut cursor, thumb.len(), "thumb.jpg".to_owned())
            .await
        {
            msg = msg.thumbnail(uploaded_thumb);
        }
    }

    let sent = client
        .send_message(channel.peer_ref(), msg)
        .await
        .map_err(TelegramError::from_invocation)?;

    if let Some(cb) = &on_progress {
        cb(TelegramTransferProgress {
            id: transfer_id,
            name: file_name.clone(),
            is_upload: true,
            transferred_bytes: size_bytes,
            total_bytes: size_bytes,
            speed_bps: 0.0,
        });
    }

    let entry = CloudEntry {
        id: generate_entry_id(),
        name: file_name,
        folder_path: normalize_cloud_folder_path(dest_folder),
        kind: CloudEntryKind::File,
        size_bytes,
        mime,
        message_id: sent.id(),
        segments: Vec::new(),
        sha256: None,
        enc: None,
        uploaded_at: chrono::Utc::now().timestamp(),
        last_opened_at: None,
        starred: false,
        archived: false,
        trashed: false,
        trashed_at: None,
    };

    Ok((entry, thumb_bytes))
}

/// Baixa um arquivo do canal `Vagnarok Drive` para `dest_path` usando escrita `.part` atômica,
/// respeitando `CancellationToken` e emitindo progresso em tempo real.
#[allow(clippy::too_many_arguments)]
pub async fn download_cloud_file(
    client: &Client,
    channel: DriveChannelRef,
    entry: &CloudEntry,
    dest_path: &Path,
    transfer_id: u64,
    cancel: CancellationToken,
    on_progress: Option<ProgressCallback>,
) -> Result<PathBuf, TelegramError> {
    if entry.is_folder() || entry.message_id <= 0 {
        return Err(TelegramError::EntryNotFound(entry.name.clone()));
    }

    let msgs = client
        .get_messages_by_id(channel.peer_ref(), &[entry.message_id])
        .await
        .map_err(TelegramError::from_invocation)?;
    let Some(Some(msg)) = msgs.into_iter().next() else {
        return Err(TelegramError::EntryNotFound(entry.name.clone()));
    };
    let Some(media) = msg.media() else {
        return Err(TelegramError::EntryNotFound(entry.name.clone()));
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

    let mut iter = client.iter_download(&media).chunk_size(DOWNLOAD_CHUNK_SIZE);
    let mut transferred: u64 = 0;
    let started_at = Instant::now();
    let mut last_emit = Instant::now();

    loop {
        if cancel.is_cancelled() {
            drop(out_file);
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err(TelegramError::Cancelled);
        }

        let next = iter.next().await.map_err(|e| {
            let _ = std::fs::remove_file(&part_path);
            TelegramError::from_invocation(e)
        })?;

        let Some(chunk) = next else {
            break;
        };

        out_file
            .write_all(&chunk)
            .await
            .map_err(|e| TelegramError::Io {
                path: part_path.clone(),
                message: e.to_string(),
            })?;

        transferred = transferred.saturating_add(chunk.len() as u64);
        if last_emit.elapsed().as_millis() >= 80 {
            last_emit = Instant::now();
            if let Some(cb) = &on_progress {
                let secs = started_at.elapsed().as_secs_f64().max(0.001);
                cb(TelegramTransferProgress {
                    id: transfer_id,
                    name: entry.name.clone(),
                    is_upload: false,
                    transferred_bytes: transferred,
                    total_bytes: entry.size_bytes.max(transferred),
                    speed_bps: transferred as f64 / secs,
                });
            }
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
            transferred_bytes: transferred,
            total_bytes: entry.size_bytes.max(transferred),
            speed_bps: 0.0,
        });
    }

    Ok(dest_path.to_path_buf())
}

fn temp_part_path(dest: &Path) -> PathBuf {
    let mut os = dest.as_os_str().to_os_string();
    os.push(".vagnarok.part");
    PathBuf::from(os)
}
