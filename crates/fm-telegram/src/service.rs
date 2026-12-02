use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use crate::auth::{AuthOutcome, TelegramConnection};
use crate::cache::{CachedDriveSnapshot, TelegramLocalCache};
use crate::channel::{
    DriveChannelRef, RemoteCatalogState, discover_or_create_drive_channel,
    load_or_init_remote_catalog, save_remote_catalog,
};
use crate::error::TelegramError;
use crate::session_store::TelegramStoragePaths;
use crate::thumbnails::fetch_remote_thumbnail;
use crate::transfer::{ProgressCallback, download_cloud_file, upload_local_file};
use crate::types::{
    CloudCatalog, CloudEntry, CloudEntryKind, QrLoginPayload, TelegramAccountInfo,
    TelegramCredentials, generate_entry_id, join_cloud_path, normalize_cloud_folder_path,
    sanitize_download_filename,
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

struct ServiceInner {
    paths: TelegramStoragePaths,
    cache: Option<TelegramLocalCache>,
    conn: Option<TelegramConnection>,
    account: Option<TelegramAccountInfo>,
    remote: Option<RemoteCatalogState>,
}

/// Fachada assíncrona thread-safe consumida por `fm-app` (zero exposição de tipos internos TL/MTProto).
#[derive(Clone)]
pub struct TelegramDriveService {
    inner: Arc<Mutex<ServiceInner>>,
    next_transfer_id: Arc<AtomicU64>,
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
        let cache = TelegramLocalCache::open(paths.cache_db_file.clone()).ok();
        Ok(Self {
            inner: Arc::new(Mutex::new(ServiceInner {
                paths,
                cache,
                conn: None,
                account: None,
                remote: None,
            })),
            next_transfer_id: Arc::new(AtomicU64::new(1)),
        })
    }

    pub fn next_transfer_id(&self) -> u64 {
        self.next_transfer_id.fetch_add(1, Ordering::Relaxed)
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
        guard.conn = Some(TelegramConnection::connect(creds, paths)?);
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
            guard.conn = Some(TelegramConnection::connect(creds, paths)?);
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

        // Se já existe snapshot local em `redb`, hidrata imediatamente antes do sync remoto.
        let cached = guard
            .cache
            .as_ref()
            .and_then(|c| c.load_snapshot(account.user_id).ok().flatten());

        drop(guard);

        // Descobre/cria canal exclusivo `Vagnarok Drive` e carrega catálogo remoto.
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

    /// Lê apenas o snapshot local em `redb` (se existir) para cold boot instantâneo sem rede.
    pub async fn load_cached_snapshot(
        &self,
        user_id: i64,
    ) -> Result<Option<CloudCatalog>, TelegramError> {
        let guard = self.inner.lock().await;
        let Some(cache) = &guard.cache else {
            return Ok(None);
        };
        Ok(cache.load_snapshot(user_id)?.map(|s| s.catalog))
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

    /// Encerra a sessão no Telegram (mantendo `api_id`/`api_hash` salvos).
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
        let (client, channel, user_id) = self.require_ready_handles().await?;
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

    /// Faz upload de um arquivo local para `dest_folder`, grava a miniatura no cache e salva no catálogo.
    pub async fn upload_file(
        &self,
        local_path: &Path,
        dest_folder: &str,
        cancel: CancellationToken,
        on_progress: Option<ProgressCallback>,
    ) -> Result<(CloudEntry, CloudCatalog), TelegramError> {
        let (client, channel, user_id) = self.require_ready_handles().await?;
        let transfer_id = self.next_transfer_id();
        let (entry, thumb_bytes) = upload_local_file(
            &client,
            channel,
            local_path,
            dest_folder,
            transfer_id,
            cancel,
            on_progress,
        )
        .await?;

        if let Some(thumb) = thumb_bytes {
            let guard = self.inner.lock().await;
            if let Some(cache) = &guard.cache {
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

        Ok((entry, catalog))
    }

    /// Baixa uma entrada do catálogo para o diretório local de destino (evitando path traversal).
    pub async fn download_entry_to_dir(
        &self,
        entry_id: &str,
        dest_dir: &Path,
        cancel: CancellationToken,
        on_progress: Option<ProgressCallback>,
    ) -> Result<PathBuf, TelegramError> {
        let (client, channel, _) = self.require_ready_handles().await?;
        let entry = self.find_entry(entry_id).await?;
        let safe_name = sanitize_download_filename(&entry.name);
        let dest_path = dest_dir.join(safe_name);
        let transfer_id = self.next_transfer_id();
        let saved = download_cloud_file(
            &client,
            channel,
            &entry,
            &dest_path,
            transfer_id,
            cancel,
            on_progress,
        )
        .await?;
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
        let (client, channel, user_id) = self.require_ready_handles().await?;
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
        let saved = download_cloud_file(
            &client,
            channel,
            &entry,
            &cached_path,
            transfer_id,
            cancel,
            on_progress,
        )
        .await?;
        let _ = self.mark_opened(entry_id).await;
        Ok(saved)
    }

    /// Busca miniatura em `redb` ou baixa do Telegram e persiste no cache.
    pub async fn get_or_fetch_thumbnail(
        &self,
        message_id: i32,
    ) -> Result<Option<Vec<u8>>, TelegramError> {
        let (client, channel, user_id) = self.require_ready_handles().await?;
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

    /// Exclui permanentemente um item (apaga mensagem no canal + remove do catálogo).
    pub async fn delete_permanently(&self, entry_id: &str) -> Result<CloudCatalog, TelegramError> {
        let (client, channel, _) = self.require_ready_handles().await?;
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
                if removed.message_id > 0 {
                    msg_ids_to_delete.push(removed.message_id);
                }
                for seg in &removed.segments {
                    if seg.message_id > 0 {
                        msg_ids_to_delete.push(seg.message_id);
                    }
                }
                if removed.is_folder() {
                    let folder_full = removed.full_cloud_path();
                    let prefix = format!("{folder_full}/");
                    cat.entries.retain(|child| {
                        let inside = child.folder_path == folder_full
                            || child.folder_path.starts_with(&prefix);
                        if inside && child.message_id > 0 {
                            msg_ids_to_delete.push(child.message_id);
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

    /// Esvazia toda a Lixeira virtual do Drive apagando as mensagens correspondentes no canal.
    pub async fn empty_trash(&self) -> Result<CloudCatalog, TelegramError> {
        let (client, channel, _) = self.require_ready_handles().await?;
        let mut msg_ids: Vec<i32> = Vec::new();
        let catalog = self
            .mutate_and_save_catalog(|cat| {
                cat.entries.retain(|e| {
                    if e.trashed {
                        if e.message_id > 0 {
                            msg_ids.push(e.message_id);
                        }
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

    /// Aplica uma mutação atômica no catálogo em memória, persiste no canal (single-writer lock)
    /// e atualiza o snapshot local em `redb`.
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
    ) -> Result<(grammers_client::Client, DriveChannelRef, i64), TelegramError> {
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
        let user_id = guard
            .account
            .as_ref()
            .ok_or(TelegramError::NotAuthorized)?
            .user_id;
        Ok((client, channel, user_id))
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
        guard.conn = Some(TelegramConnection::connect(creds, paths)?);
        Ok(())
    }
}
