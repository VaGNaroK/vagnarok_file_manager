use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::UNIX_EPOCH;

use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use crate::auth::{AuthOutcome, TelegramConnection};
use crate::cache::{CachedDriveSnapshot, TelegramLocalCache};
use crate::channel::{
    DriveChannelRef, RemoteCatalogState, discover_or_create_drive_channel,
    fetch_remote_manifest_revision, load_or_init_remote_catalog, save_remote_catalog,
};
use crate::error::TelegramError;
use crate::session_store::TelegramStoragePaths;
use crate::thumbnails::fetch_remote_thumbnail;
use crate::transfer::{
    AUTO_HASH_MAX_BYTES, CheckpointSaveFn, ProgressCallback, UploadRequest, clone_channel_messages,
    compute_file_sha256_streaming, compute_local_file_fingerprint, download_cloud_file_v2,
    upload_local_file_v2,
};
use crate::types::{
    CloudCatalog, CloudEntry, CloudEntryKind, CloudSegment, QrLoginPayload, TelegramAccountInfo,
    TelegramCredentials, TelegramProxyConfig, TelegramTransferProgress, find_dedupe_candidate,
    generate_entry_id, has_dedupe_size_candidate, infer_mime_from_name, join_cloud_path,
    normalize_cloud_folder_path, sanitize_download_filename,
};

/// Resultado do bootstrap inicial do Vagnarok Telegram Drive.
#[derive(Debug, Clone)]
pub enum BootstrapResult {
    NeedsCredentials,
    NeedsLogin {
        credentials_present: bool,
    },
    Ready {
        account: TelegramAccountInfo,
        catalog: CloudCatalog,
        from_cache: bool,
    },
}

/// Resultado de upload (informa se houve deduplicação instantânea sem reenviar bytes).
#[derive(Debug, Clone)]
pub struct UploadOutcome {
    pub entry: CloudEntry,
    pub catalog: CloudCatalog,
    pub deduplicated: bool,
}

struct ServiceInner {
    paths: TelegramStoragePaths,
    cache: Option<Arc<TelegramLocalCache>>,
    proxy: TelegramProxyConfig,
    conn: Option<TelegramConnection>,
    account: Option<TelegramAccountInfo>,
    remote: Option<RemoteCatalogState>,
}

/// Fachada assíncrona thread-safe consumida por `fm-app` (zero exposição de tipos internos TL/MTProto).
#[derive(Clone)]
pub struct TelegramDriveService {
    inner: Arc<Mutex<ServiceInner>>,
    next_transfer_id: Arc<AtomicU64>,
    live_progress: Arc<StdMutex<Option<TelegramTransferProgress>>>,
}

impl TelegramDriveService {
    /// Inicializa o serviço resolvendo caminhos padrão do SO (Linux/Windows).
    pub fn new() -> Result<Self, TelegramError> {
        let paths = TelegramStoragePaths::default_paths()?;
        Self::with_paths(paths)
    }

    /// Inicializa o serviço sob um diretório específico (ideal para testes).
    pub fn with_paths(paths: TelegramStoragePaths) -> Result<Self, TelegramError> {
        let _ = paths.ensure_dirs();
        let proxy = paths.load_proxy_config().unwrap_or_default();
        let cache = TelegramLocalCache::open(paths.cache_db_file.clone())
            .ok()
            .map(Arc::new);
        Ok(Self {
            inner: Arc::new(Mutex::new(ServiceInner {
                paths,
                cache,
                proxy,
                conn: None,
                account: None,
                remote: None,
            })),
            next_transfer_id: Arc::new(AtomicU64::new(1)),
            live_progress: Arc::new(StdMutex::new(None)),
        })
    }

    pub fn next_transfer_id(&self) -> u64 {
        self.next_transfer_id.fetch_add(1, Ordering::Relaxed)
    }

    /// Lê o último snapshot de progresso de transferência sem bloquear (usado pela UI a 10 Hz).
    pub fn latest_transfer_progress(&self) -> Option<TelegramTransferProgress> {
        self.live_progress.lock().ok().and_then(|g| g.clone())
    }

    fn set_live_progress(&self, progress: Option<TelegramTransferProgress>) {
        if let Ok(mut guard) = self.live_progress.lock() {
            *guard = progress;
        }
    }

    fn make_progress_callback(&self, extra: Option<ProgressCallback>) -> ProgressCallback {
        let slot = Arc::clone(&self.live_progress);
        Arc::new(move |prog: TelegramTransferProgress| {
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(prog.clone());
            }
            if let Some(cb) = &extra {
                cb(prog);
            }
        })
    }

    /// Carrega configuração atual de proxy SOCKS5.
    pub async fn load_proxy_config(&self) -> TelegramProxyConfig {
        let guard = self.inner.lock().await;
        guard.proxy.clone()
    }

    /// Salva configuração opcional de proxy SOCKS5 e reconecta o pool MTProto.
    pub async fn save_proxy_config(&self, proxy: TelegramProxyConfig) -> Result<(), TelegramError> {
        proxy
            .validate()
            .map_err(TelegramError::InvalidCredentials)?;
        let mut guard = self.inner.lock().await;
        guard.paths.save_proxy_config(&proxy)?;
        guard.proxy = proxy;
        if let Some(old) = guard.conn.take() {
            old.shutdown();
        }
        guard.remote = None;
        Ok(())
    }

    /// Verifica se já existem credenciais (`api_id`/`api_hash`) salvas localmente.
    pub async fn load_saved_credentials(
        &self,
    ) -> Result<Option<TelegramCredentials>, TelegramError> {
        let guard = self.inner.lock().await;
        guard.paths.load_credentials()
    }

    /// Salva credenciais fornecidas pelo usuário e prepara a conexão MTProto.
    pub async fn save_credentials(&self, creds: TelegramCredentials) -> Result<(), TelegramError> {
        creds
            .validate()
            .map_err(TelegramError::InvalidCredentials)?;
        let mut guard = self.inner.lock().await;
        guard.paths.save_credentials(&creds)?;
        guard.conn = None;
        guard.account = None;
        guard.remote = None;
        let paths = guard.paths.clone();
        let proxy = guard.proxy.clone();
        guard.conn = Some(TelegramConnection::connect(creds, &proxy, paths)?);
        Ok(())
    }

    /// Remove credenciais e sessão locais.
    pub async fn clear_credentials(&self) -> Result<(), TelegramError> {
        let mut guard = self.inner.lock().await;
        if let Some(mut conn) = guard.conn.take() {
            let _ = conn.sign_out().await;
            conn.shutdown();
        }
        if let Some(acc) = guard.account.take()
            && let Some(cache) = &guard.cache
        {
            let _ = cache.clear_user(acc.user_id);
        }
        guard.remote = None;
        guard.paths.clear_credentials()
    }

    /// Conecta com credenciais resolvidas (salvas, env ou build-time), verifica autorização
    /// e hidrata o catálogo do canal `Vagnarok Drive`.
    pub async fn bootstrap(&self) -> Result<BootstrapResult, TelegramError> {
        let mut guard = self.inner.lock().await;
        let Some(creds) = guard.paths.resolve_credentials()? else {
            return Ok(BootstrapResult::NeedsCredentials);
        };

        if guard.conn.is_none() {
            let paths = guard.paths.clone();
            let proxy = guard.proxy.clone();
            guard.conn = Some(TelegramConnection::connect(creds, &proxy, paths)?);
        }

        let Some(conn) = guard.conn.as_ref() else {
            return Ok(BootstrapResult::NeedsLogin {
                credentials_present: true,
            });
        };

        let Some(account) = conn.check_authorized().await? else {
            return Ok(BootstrapResult::NeedsLogin {
                credentials_present: true,
            });
        };

        let client = conn.client.clone();
        guard.account = Some(account.clone());

        let cached = guard
            .cache
            .as_ref()
            .and_then(|c| c.load_snapshot(account.user_id).ok().flatten());

        drop(guard);

        let channel = discover_or_create_drive_channel(&client).await?;
        let remote = load_or_init_remote_catalog(&client, channel).await?;
        let catalog = remote.catalog.clone();

        let mut guard = self.inner.lock().await;
        if let Some(cache) = &guard.cache {
            let _ = cache.save_snapshot(
                account.user_id,
                &CachedDriveSnapshot {
                    channel_id: channel.channel_id,
                    channel_access_hash: channel.access_hash,
                    manifest_msg_id: remote.manifest_msg_id,
                    catalog: catalog.clone(),
                },
            );
        }
        guard.remote = Some(remote);

        let from_cache = cached.is_some() && catalog.entries.is_empty();
        Ok(BootstrapResult::Ready {
            account,
            catalog,
            from_cache,
        })
    }

    /// Solicita código de login por telefone.
    pub async fn request_phone_code(&self, phone: &str) -> Result<(), TelegramError> {
        let mut guard = self.inner.lock().await;
        Self::ensure_connected_locked(&mut guard)?;
        let conn = guard
            .conn
            .as_mut()
            .ok_or(TelegramError::MissingCredentials)?;
        conn.request_phone_code(phone).await
    }

    /// Submete o código recebido no Telegram/SMS.
    pub async fn submit_phone_code(&self, code: &str) -> Result<AuthOutcome, TelegramError> {
        let mut guard = self.inner.lock().await;
        let conn = guard
            .conn
            .as_mut()
            .ok_or(TelegramError::MissingCredentials)?;
        let outcome = conn.submit_phone_code(code).await?;
        if let AuthOutcome::Authorized(ref acc) = outcome {
            guard.account = Some(acc.clone());
        }
        Ok(outcome)
    }

    /// Submete a senha 2FA da conta Telegram.
    pub async fn submit_2fa_password(
        &self,
        password: &str,
    ) -> Result<TelegramAccountInfo, TelegramError> {
        let mut guard = self.inner.lock().await;
        let conn = guard
            .conn
            .as_mut()
            .ok_or(TelegramError::MissingCredentials)?;
        let acc = conn.submit_2fa_password(password).await?;
        guard.account = Some(acc.clone());
        Ok(acc)
    }

    /// Exporta ou faz polling do token de login por QR Code.
    pub async fn poll_or_export_qr(
        &self,
    ) -> Result<Result<AuthOutcome, QrLoginPayload>, TelegramError> {
        let mut guard = self.inner.lock().await;
        Self::ensure_connected_locked(&mut guard)?;
        let conn = guard
            .conn
            .as_mut()
            .ok_or(TelegramError::MissingCredentials)?;
        let res = conn.poll_or_export_qr().await?;
        if let Ok(AuthOutcome::Authorized(ref acc)) = res {
            guard.account = Some(acc.clone());
        }
        Ok(res)
    }

    /// Encerra a sessão no Telegram (mantendo `api_id`/`api_hash` e proxy salvos).
    pub async fn sign_out(&self) -> Result<(), TelegramError> {
        let mut guard = self.inner.lock().await;
        if let Some(mut conn) = guard.conn.take() {
            let _ = conn.sign_out().await;
            conn.shutdown();
        }
        if let Some(acc) = guard.account.take()
            && let Some(cache) = &guard.cache
        {
            let _ = cache.clear_user(acc.user_id);
        }
        guard.remote = None;
        Ok(())
    }

    /// Recarrega o catálogo remoto direto do canal `Vagnarok Drive`.
    pub async fn refresh_catalog(&self) -> Result<CloudCatalog, TelegramError> {
        let (client, channel, user_id, _) = self.require_ready_handles().await?;
        let remote = load_or_init_remote_catalog(&client, channel).await?;
        let catalog = remote.catalog.clone();

        let mut guard = self.inner.lock().await;
        if let Some(cache) = &guard.cache {
            let _ = cache.save_snapshot(
                user_id,
                &CachedDriveSnapshot {
                    channel_id: channel.channel_id,
                    channel_access_hash: channel.access_hash,
                    manifest_msg_id: remote.manifest_msg_id,
                    catalog: catalog.clone(),
                },
            );
        }
        guard.remote = Some(remote);
        Ok(catalog)
    }

    /// Polling leve read-only (30s): consulta apenas a revisão do manifesto fixado e só recarrega
    /// o catálogo completo se outro dispositivo tiver gravado uma revisão mais nova.
    pub async fn poll_remote_changes(&self) -> Result<Option<CloudCatalog>, TelegramError> {
        let (client, channel, local_rev) = {
            let guard = self.inner.lock().await;
            let client = guard
                .conn
                .as_ref()
                .ok_or(TelegramError::NotAuthorized)?
                .client
                .clone();
            let remote = guard.remote.as_ref().ok_or(TelegramError::NotAuthorized)?;
            (client, remote.channel, remote.catalog.revision)
        };

        let Some(remote_rev) = fetch_remote_manifest_revision(&client, channel).await? else {
            return Ok(None);
        };
        if remote_rev <= local_rev {
            return Ok(None);
        }
        let updated = self.refresh_catalog().await?;
        Ok(Some(updated))
    }

    /// Cria uma nova pasta virtual dentro de `parent_folder` e persiste o catálogo.
    pub async fn create_folder(
        &self,
        parent_folder: &str,
        name: &str,
    ) -> Result<CloudCatalog, TelegramError> {
        let clean_name = name.trim().replace(['/', '\\'], "_");
        if clean_name.is_empty() || clean_name == "." || clean_name == ".." {
            return Err(TelegramError::Catalog("nome de pasta inválido".to_owned()));
        }
        let norm_parent = normalize_cloud_folder_path(parent_folder);

        self.mutate_and_save_catalog(|catalog| {
            let duplicate = catalog.entries.iter().any(|e| {
                !e.trashed
                    && e.folder_path == norm_parent
                    && e.name.eq_ignore_ascii_case(&clean_name)
            });
            if duplicate {
                return Err(TelegramError::Catalog(format!(
                    "já existe um item chamado '{clean_name}' nesta pasta"
                )));
            }
            catalog.entries.push(CloudEntry {
                id: generate_entry_id(),
                name: clean_name,
                folder_path: norm_parent,
                kind: CloudEntryKind::Folder,
                size_bytes: 0,
                mime: "inode/directory".to_owned(),
                message_id: 0,
                segments: Vec::new(),
                sha256: None,
                enc: None,
                uploaded_at: chrono::Utc::now().timestamp(),
                last_opened_at: None,
                starred: false,
                archived: false,
                trashed: false,
                trashed_at: None,
            });
            Ok(())
        })
        .await
    }

    /// Upload Fase 2:
    /// 1) Pré-filtro de tamanho + `SHA-256` em streaming -> deduplicação por clonagem (0 bytes reenviados);
    /// 2) Divisão multi-segmento (>1,9 GiB free / >3,8 GiB Premium) com checkpoints resumíveis em `redb`;
    /// 3) Progresso ao vivo + miniatura automática + gravação atômica no catálogo.
    pub async fn upload_file(
        &self,
        local_path: &Path,
        dest_folder: &str,
        cancel: CancellationToken,
        on_progress: Option<ProgressCallback>,
    ) -> Result<UploadOutcome, TelegramError> {
        let (client, channel, user_id, is_premium) = self.require_ready_handles().await?;
        let meta = tokio::fs::metadata(local_path)
            .await
            .map_err(|e| TelegramError::Io {
                path: local_path.to_path_buf(),
                message: e.to_string(),
            })?;
        let size_bytes = meta.len();
        let mtime_nanos = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let fingerprint = compute_local_file_fingerprint(local_path, size_bytes, mtime_nanos);

        let (entries_snapshot, cache_arc) = {
            let guard = self.inner.lock().await;
            let entries = guard
                .remote
                .as_ref()
                .map(|r| r.catalog.entries.clone())
                .unwrap_or_default();
            (entries, guard.cache.clone())
        };

        // Calcula SHA-256 em streaming para arquivos <= 2 GiB ou se houver candidato de mesmo tamanho.
        let sha256 = if size_bytes > 0
            && (size_bytes <= AUTO_HASH_MAX_BYTES
                || has_dedupe_size_candidate(&entries_snapshot, size_bytes))
        {
            Some(compute_file_sha256_streaming(local_path, &cancel).await?)
        } else {
            None
        };

        // 1. Deduplicação: se já existir arquivo idêntico no canal, clona as mensagens sem reenviar bytes!
        if let Some(ref hash) = sha256
            && let Some(existing) = find_dedupe_candidate(&entries_snapshot, size_bytes, hash)
        {
            let src_ids: Vec<i32> = if !existing.segments.is_empty() {
                existing.segments.iter().map(|s| s.message_id).collect()
            } else {
                vec![existing.message_id]
            };
            let cloned_ids = match clone_channel_messages(&client, channel, &src_ids).await {
                Ok(ids) if ids.len() == src_ids.len() => ids,
                _ => src_ids.clone(),
            };

            let file_name = local_path
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| existing.name.clone());
            let new_segments: Vec<CloudSegment> = if !existing.segments.is_empty() {
                existing
                    .segments
                    .iter()
                    .zip(cloned_ids.iter())
                    .map(|(seg, &new_id)| CloudSegment {
                        message_id: new_id,
                        size_bytes: seg.size_bytes,
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let entry = CloudEntry {
                id: generate_entry_id(),
                name: file_name.clone(),
                folder_path: normalize_cloud_folder_path(dest_folder),
                kind: CloudEntryKind::File,
                size_bytes,
                mime: infer_mime_from_name(&file_name),
                message_id: cloned_ids.first().copied().unwrap_or(existing.message_id),
                segments: new_segments,
                sha256: Some(hash.clone()),
                enc: None,
                uploaded_at: chrono::Utc::now().timestamp(),
                last_opened_at: None,
                starred: false,
                archived: false,
                trashed: false,
                trashed_at: None,
            };

            let entry_clone = entry.clone();
            let catalog = self
                .mutate_and_save_catalog(move |cat| {
                    cat.entries.push(entry_clone);
                    Ok(())
                })
                .await?;
            self.set_live_progress(None);
            return Ok(UploadOutcome {
                entry,
                catalog,
                deduplicated: true,
            });
        }

        // 2. Upload multi-segmento com checkpoints resumíveis em `redb`
        let existing_checkpoint = cache_arc
            .as_ref()
            .and_then(|c| c.load_checkpoint(user_id, &fingerprint).ok().flatten());
        let on_checkpoint: Option<CheckpointSaveFn> = cache_arc.as_ref().map(|c| {
            let c_cl = Arc::clone(c);
            Arc::new(move |cp: &crate::types::UploadCheckpoint| {
                let _ = c_cl.save_checkpoint(user_id, cp);
            }) as CheckpointSaveFn
        });

        let transfer_id = self.next_transfer_id();
        let progress_cb = self.make_progress_callback(on_progress);

        let res = upload_local_file_v2(
            &client,
            channel,
            UploadRequest {
                local_path,
                dest_folder,
                is_premium,
                transfer_id,
                precomputed_sha256: sha256,
                existing_checkpoint,
                on_checkpoint,
                cancel,
                on_progress: Some(progress_cb),
            },
        )
        .await;
        self.set_live_progress(None);

        let (entry, thumb_bytes, finished_fp) = res?;

        if let Some(cache) = &cache_arc {
            let _ = cache.delete_checkpoint(user_id, &finished_fp);
            if let Some(thumb) = thumb_bytes {
                let _ = cache.save_thumbnail(user_id, entry.message_id, &thumb);
            }
        }

        let entry_clone = entry.clone();
        let catalog = self
            .mutate_and_save_catalog(move |cat| {
                cat.entries.push(entry_clone);
                Ok(())
            })
            .await?;

        Ok(UploadOutcome {
            entry,
            catalog,
            deduplicated: false,
        })
    }

    /// Baixa uma entrada (simples ou multi-segmento) usando o downloader concorrente em pipeline (3 workers).
    pub async fn download_entry_to_dir(
        &self,
        entry_id: &str,
        dest_dir: &Path,
        cancel: CancellationToken,
        on_progress: Option<ProgressCallback>,
    ) -> Result<PathBuf, TelegramError> {
        let (client, channel, _, _) = self.require_ready_handles().await?;
        let entry = self.find_entry(entry_id).await?;
        let safe_name = sanitize_download_filename(&entry.name);
        let dest_path = dest_dir.join(safe_name);
        let transfer_id = self.next_transfer_id();
        let progress_cb = self.make_progress_callback(on_progress);
        let res = download_cloud_file_v2(
            &client,
            channel,
            &entry,
            &dest_path,
            transfer_id,
            cancel,
            Some(progress_cb),
        )
        .await;
        self.set_live_progress(None);
        let saved = res?;
        let _ = self.mark_opened(entry_id).await;
        Ok(saved)
    }

    /// Baixa um arquivo para o cache local temporário (`preview_cache`) para abertura rápida ou QuickLook.
    pub async fn download_entry_to_preview_cache(
        &self,
        entry_id: &str,
        cancel: CancellationToken,
        on_progress: Option<ProgressCallback>,
    ) -> Result<PathBuf, TelegramError> {
        let (client, channel, user_id, _) = self.require_ready_handles().await?;
        let entry = self.find_entry(entry_id).await?;
        let preview_dir = {
            let guard = self.inner.lock().await;
            guard.paths.preview_cache_dir.clone()
        };
        let safe_name = sanitize_download_filename(&entry.name);
        let cached_path = preview_dir.join(format!("{user_id}_{}_{safe_name}", entry.message_id));
        if cached_path.exists()
            && tokio::fs::metadata(&cached_path)
                .await
                .is_ok_and(|m| m.len() == entry.size_bytes)
        {
            let _ = self.mark_opened(entry_id).await;
            return Ok(cached_path);
        }
        let transfer_id = self.next_transfer_id();
        let progress_cb = self.make_progress_callback(on_progress);
        let res = download_cloud_file_v2(
            &client,
            channel,
            &entry,
            &cached_path,
            transfer_id,
            cancel,
            Some(progress_cb),
        )
        .await;
        self.set_live_progress(None);
        let saved = res?;
        let _ = self.mark_opened(entry_id).await;
        Ok(saved)
    }

    /// Busca miniatura em `redb` ou baixa do Telegram e persiste no cache.
    pub async fn get_or_fetch_thumbnail(
        &self,
        message_id: i32,
    ) -> Result<Option<Vec<u8>>, TelegramError> {
        let (client, channel, user_id, _) = self.require_ready_handles().await?;
        {
            let guard = self.inner.lock().await;
            if let Some(cache) = &guard.cache
                && let Ok(Some(bytes)) = cache.load_thumbnail(user_id, message_id)
            {
                return Ok(Some(bytes));
            }
        }
        let fetched = fetch_remote_thumbnail(&client, channel, message_id).await?;
        if let Some(ref bytes) = fetched {
            let guard = self.inner.lock().await;
            if let Some(cache) = &guard.cache {
                let _ = cache.save_thumbnail(user_id, message_id, bytes);
            }
        }
        Ok(fetched)
    }

    /// Alterna o marcador de estrela (`starred`) de uma entrada.
    pub async fn toggle_starred(&self, entry_id: &str) -> Result<CloudCatalog, TelegramError> {
        let id = entry_id.to_owned();
        self.mutate_and_save_catalog(move |cat| {
            let entry = cat
                .entries
                .iter_mut()
                .find(|e| e.id == id)
                .ok_or(TelegramError::EntryNotFound(id))?;
            entry.starred = !entry.starred;
            Ok(())
        })
        .await
    }

    /// Alterna o estado arquivado (`archived`) de uma entrada.
    pub async fn toggle_archived(&self, entry_id: &str) -> Result<CloudCatalog, TelegramError> {
        let id = entry_id.to_owned();
        self.mutate_and_save_catalog(move |cat| {
            let entry = cat
                .entries
                .iter_mut()
                .find(|e| e.id == id)
                .ok_or(TelegramError::EntryNotFound(id))?;
            entry.archived = !entry.archived;
            Ok(())
        })
        .await
    }

    /// Renomeia um arquivo ou pasta virtual (atualizando caminhos filhos quando for pasta).
    pub async fn rename_entry(
        &self,
        entry_id: &str,
        new_name: &str,
    ) -> Result<CloudCatalog, TelegramError> {
        let clean = new_name.trim().replace(['/', '\\'], "_");
        if clean.is_empty() || clean == "." || clean == ".." {
            return Err(TelegramError::Catalog("nome inválido".to_owned()));
        }
        let id = entry_id.to_owned();
        self.mutate_and_save_catalog(move |cat| {
            let idx = cat
                .entries
                .iter()
                .position(|e| e.id == id)
                .ok_or_else(|| TelegramError::EntryNotFound(id.clone()))?;
            let is_folder = cat.entries[idx].is_folder();
            let old_full = cat.entries[idx].full_cloud_path();
            let parent = cat.entries[idx].folder_path.clone();
            let new_full = join_cloud_path(&parent, &clean);

            let conflict = cat.entries.iter().enumerate().any(|(i, e)| {
                i != idx
                    && !e.trashed
                    && e.folder_path == parent
                    && e.name.eq_ignore_ascii_case(&clean)
            });
            if conflict {
                return Err(TelegramError::Catalog(format!(
                    "já existe um item chamado '{clean}' nesta pasta"
                )));
            }

            cat.entries[idx].name = clean;
            if is_folder {
                let old_prefix = format!("{old_full}/");
                for child in &mut cat.entries {
                    if child.folder_path == old_full {
                        child.folder_path = new_full.clone();
                    } else if let Some(rest) = child.folder_path.strip_prefix(&old_prefix) {
                        child.folder_path = format!("{new_full}/{rest}");
                    }
                }
            }
            Ok(())
        })
        .await
    }

    /// Move um arquivo ou pasta para a Lixeira virtual do Drive.
    pub async fn move_to_trash(&self, entry_id: &str) -> Result<CloudCatalog, TelegramError> {
        let id = entry_id.to_owned();
        let now = chrono::Utc::now().timestamp();
        self.mutate_and_save_catalog(move |cat| {
            let idx = cat
                .entries
                .iter()
                .position(|e| e.id == id)
                .ok_or(TelegramError::EntryNotFound(id))?;
            let is_folder = cat.entries[idx].is_folder();
            let folder_full = cat.entries[idx].full_cloud_path();
            cat.entries[idx].trashed = true;
            cat.entries[idx].trashed_at = Some(now);
            if is_folder {
                let prefix = format!("{folder_full}/");
                for child in &mut cat.entries {
                    if child.folder_path == folder_full || child.folder_path.starts_with(&prefix) {
                        child.trashed = true;
                        child.trashed_at = Some(now);
                    }
                }
            }
            Ok(())
        })
        .await
    }

    /// Restaura um item (e seus filhos, se pasta) da Lixeira virtual.
    pub async fn restore_from_trash(&self, entry_id: &str) -> Result<CloudCatalog, TelegramError> {
        let id = entry_id.to_owned();
        self.mutate_and_save_catalog(move |cat| {
            let idx = cat
                .entries
                .iter()
                .position(|e| e.id == id)
                .ok_or(TelegramError::EntryNotFound(id))?;
            let is_folder = cat.entries[idx].is_folder();
            let folder_full = cat.entries[idx].full_cloud_path();
            cat.entries[idx].trashed = false;
            cat.entries[idx].trashed_at = None;
            if is_folder {
                let prefix = format!("{folder_full}/");
                for child in &mut cat.entries {
                    if child.folder_path == folder_full || child.folder_path.starts_with(&prefix) {
                        child.trashed = false;
                        child.trashed_at = None;
                    }
                }
            }
            Ok(())
        })
        .await
    }

    /// Exclui permanentemente um item (apaga mensagem e segmentos no canal + remove do catálogo).
    pub async fn delete_permanently(&self, entry_id: &str) -> Result<CloudCatalog, TelegramError> {
        let (client, channel, _, _) = self.require_ready_handles().await?;
        let id = entry_id.to_owned();
        let mut msg_ids_to_delete: Vec<i32> = Vec::new();

        let catalog = self
            .mutate_and_save_catalog(|cat| {
                let idx = cat
                    .entries
                    .iter()
                    .position(|e| e.id == id)
                    .ok_or_else(|| TelegramError::EntryNotFound(id.clone()))?;
                let removed = cat.entries.remove(idx);
                collect_entry_msg_ids(&removed, &mut msg_ids_to_delete);
                if removed.is_folder() {
                    let folder_full = removed.full_cloud_path();
                    let prefix = format!("{folder_full}/");
                    cat.entries.retain(|child| {
                        let inside = child.folder_path == folder_full
                            || child.folder_path.starts_with(&prefix);
                        if inside {
                            collect_entry_msg_ids(child, &mut msg_ids_to_delete);
                        }
                        !inside
                    });
                }
                Ok(())
            })
            .await?;

        if !msg_ids_to_delete.is_empty() {
            let _ = client
                .delete_messages(channel.peer_ref(), &msg_ids_to_delete)
                .await;
        }
        Ok(catalog)
    }

    /// Esvazia toda a Lixeira virtual do Drive apagando as mensagens e segmentos no canal.
    pub async fn empty_trash(&self) -> Result<CloudCatalog, TelegramError> {
        let (client, channel, _, _) = self.require_ready_handles().await?;
        let mut msg_ids: Vec<i32> = Vec::new();
        let catalog = self
            .mutate_and_save_catalog(|cat| {
                cat.entries.retain(|e| {
                    if e.trashed {
                        collect_entry_msg_ids(e, &mut msg_ids);
                        false
                    } else {
                        true
                    }
                });
                Ok(())
            })
            .await?;
        if !msg_ids.is_empty() {
            let _ = client.delete_messages(channel.peer_ref(), &msg_ids).await;
        }
        Ok(catalog)
    }

    async fn mark_opened(&self, entry_id: &str) -> Result<(), TelegramError> {
        let id = entry_id.to_owned();
        let now = chrono::Utc::now().timestamp();
        let _ = self
            .mutate_and_save_catalog(move |cat| {
                if let Some(entry) = cat.entries.iter_mut().find(|e| e.id == id) {
                    entry.last_opened_at = Some(now);
                }
                Ok(())
            })
            .await?;
        Ok(())
    }

    async fn find_entry(&self, entry_id: &str) -> Result<CloudEntry, TelegramError> {
        let guard = self.inner.lock().await;
        let remote = guard.remote.as_ref().ok_or(TelegramError::NotAuthorized)?;
        remote
            .catalog
            .entries
            .iter()
            .find(|e| e.id == entry_id)
            .cloned()
            .ok_or_else(|| TelegramError::EntryNotFound(entry_id.to_owned()))
    }

    async fn mutate_and_save_catalog<F>(&self, mutate: F) -> Result<CloudCatalog, TelegramError>
    where
        F: FnOnce(&mut CloudCatalog) -> Result<(), TelegramError>,
    {
        let mut guard = self.inner.lock().await;
        let client = guard
            .conn
            .as_ref()
            .ok_or(TelegramError::NotAuthorized)?
            .client
            .clone();
        let user_id = guard
            .account
            .as_ref()
            .ok_or(TelegramError::NotAuthorized)?
            .user_id;
        let remote = guard.remote.as_mut().ok_or(TelegramError::NotAuthorized)?;

        let backup = remote.catalog.clone();
        if let Err(err) = mutate(&mut remote.catalog) {
            remote.catalog = backup;
            return Err(err);
        }

        if let Err(err) = save_remote_catalog(&client, remote).await {
            remote.catalog = backup;
            return Err(err);
        }

        let catalog = remote.catalog.clone();
        let snap = CachedDriveSnapshot {
            channel_id: remote.channel.channel_id,
            channel_access_hash: remote.channel.access_hash,
            manifest_msg_id: remote.manifest_msg_id,
            catalog: catalog.clone(),
        };
        if let Some(cache) = &guard.cache {
            let _ = cache.save_snapshot(user_id, &snap);
        }
        Ok(catalog)
    }

    async fn require_ready_handles(
        &self,
    ) -> Result<(grammers_client::Client, DriveChannelRef, i64, bool), TelegramError> {
        let guard = self.inner.lock().await;
        let client = guard
            .conn
            .as_ref()
            .ok_or(TelegramError::NotAuthorized)?
            .client
            .clone();
        let channel = guard
            .remote
            .as_ref()
            .ok_or(TelegramError::NotAuthorized)?
            .channel;
        let acc = guard.account.as_ref().ok_or(TelegramError::NotAuthorized)?;
        Ok((client, channel, acc.user_id, acc.is_premium))
    }

    fn ensure_connected_locked(guard: &mut ServiceInner) -> Result<(), TelegramError> {
        if guard.conn.is_some() {
            return Ok(());
        }
        let creds = guard
            .paths
            .resolve_credentials()?
            .ok_or(TelegramError::MissingCredentials)?;
        let paths = guard.paths.clone();
        let proxy = guard.proxy.clone();
        guard.conn = Some(TelegramConnection::connect(creds, &proxy, paths)?);
        Ok(())
    }
}

fn collect_entry_msg_ids(entry: &CloudEntry, out: &mut Vec<i32>) {
    if entry.message_id > 0 && !out.contains(&entry.message_id) {
        out.push(entry.message_id);
    }
    for seg in &entry.segments {
        if seg.message_id > 0 && !out.contains(&seg.message_id) {
            out.push(seg.message_id);
        }
    }
}
