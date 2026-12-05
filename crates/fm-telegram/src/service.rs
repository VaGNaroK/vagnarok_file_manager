use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use crate::auth::{AuthOutcome, TelegramConnection};
use crate::backup::{
    BackupFolderConfig, BackupRunProgress, BackupRunSummary, BackupVersion, BackupWatcher,
    DEFAULT_MAX_BACKUP_VERSIONS, cloud_folder_for_backup_rel_path, walk_local_backup_dir,
};
use crate::cache::{CachedDriveSnapshot, TelegramLocalCache};
use crate::channel::{
    CHUNK_SEND_DELAY_MS, DriveChannelRef, RemoteCatalogState, discover_or_create_drive_channel,
    fetch_remote_manifest_revision, load_or_init_remote_catalog, reconcile_deleted_channel_entries,
    save_remote_catalog,
};
use crate::crypto::{
    CloudE2eeConfig, E2EE_VERSION, E2eeMasterKey, create_e2ee_config, decrypt_file_streaming,
    encrypt_file_streaming, unlock_e2ee_key,
};
use crate::error::TelegramError;
use crate::session_store::TelegramStoragePaths;
use crate::thumbnails::fetch_remote_thumbnail;
use crate::transfer::{
    AUTO_HASH_MAX_BYTES, CheckpointSaveFn, FLOOD_WAIT_CAP_SECONDS, FloodWaitReporter,
    ProgressCallback, UploadRequest, clone_channel_messages, compute_file_sha256_streaming,
    compute_local_file_fingerprint, download_cloud_file_v2, flood_jitter_ms, upload_local_file_v2,
};

/// A cada 3 arquivos enviados em lote/backup aplica um respiro de 2s (ou 4,5s sob rate limit recente),
/// evitando o limite de rajada (~17–20 mensagens seguidas) em canais do Telegram (padrão TeleDrive).
pub const BATCH_BREATHER_EVERY: usize = 3;
pub const BATCH_BREATHER_NORMAL_MS: u64 = 2_000;
pub const BATCH_BREATHER_ELEVATED_MS: u64 = 4_500;
/// Espaçamento suave entre arquivos dentro de um mini-lote de 3 arquivos.
pub const INTRA_BATCH_PACING_NORMAL_MS: u64 = 350;
pub const INTRA_BATCH_PACING_ELEVATED_MS: u64 = 750;
/// Janela (2 min) após um `FLOOD_WAIT` durante a qual o pacing permanece elevado.
pub const RECENT_FLOOD_WINDOW_MS: i64 = 120_000;
/// Portão duplo de checkpoint intermediário do manifesto (quantidade E tempo mínimo).
pub const CHECKPOINT_MIN_FILES: usize = 20;
pub const CHECKPOINT_MIN_INTERVAL_SECS: u64 = 30;
/// Limite de pausas consecutivas por `FLOOD_WAIT` sem progresso antes de abortar o backup.
pub const BACKUP_MAX_CONSECUTIVE_FLOOD_PAUSES: u8 = 3;

/// Calcula a pausa recomendada antes do próximo arquivo em uma sequência de uploads.
pub fn compute_batch_pacing_ms(sent_in_run: usize, elevated: bool) -> u64 {
    if sent_in_run == 0 {
        return 0;
    }
    if sent_in_run.is_multiple_of(BATCH_BREATHER_EVERY) {
        if elevated {
            BATCH_BREATHER_ELEVATED_MS
        } else {
            BATCH_BREATHER_NORMAL_MS
        }
    } else if elevated {
        INTRA_BATCH_PACING_ELEVATED_MS
    } else {
        INTRA_BATCH_PACING_NORMAL_MS
    }
}

/// Portão duplo (padrão TeleDrive `indexSave.ts`): só dispara checkpoint intermediário quando
/// há `>= 20` arquivos pendentes **E** já se passaram `>= 30s` desde o último flush **E** o canal
/// não está em cooldown de rate limit.
pub fn should_flush_intermediate_checkpoint(
    unsaved_uploads: usize,
    elapsed_since_flush: Duration,
    rate_limited: bool,
) -> bool {
    !rate_limited
        && unsaved_uploads >= CHECKPOINT_MIN_FILES
        && elapsed_since_flush >= Duration::from_secs(CHECKPOINT_MIN_INTERVAL_SECS)
}

fn now_unix_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
use crate::types::{
    CloudCatalog, CloudEncryptionMeta, CloudEntry, CloudEntryKind, CloudSegment, QrLoginPayload,
    TelegramAccountInfo, TelegramCredentials, TelegramProxyConfig, TelegramTransferProgress,
    find_dedupe_candidate, generate_entry_id, has_dedupe_size_candidate, infer_mime_from_name,
    join_cloud_path, normalize_cloud_folder_path, sanitize_download_filename,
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
        catalog: Box<CloudCatalog>,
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
    e2ee_key: Option<E2eeMasterKey>,
    backup_watcher: Option<BackupWatcher>,
}

/// Fachada assíncrona thread-safe consumida por `fm-app` (zero exposição de tipos internos TL/MTProto).
#[derive(Clone)]
pub struct TelegramDriveService {
    inner: Arc<Mutex<ServiceInner>>,
    next_transfer_id: Arc<AtomicU64>,
    live_progress: Arc<StdMutex<Option<TelegramTransferProgress>>>,
    live_backup_progress: Arc<StdMutex<Option<BackupRunProgress>>>,
    /// Deadline global (`unix_ms`) de cooldown `FLOOD_WAIT` ativo do canal (persistido em `redb`).
    channel_flood_until_ms: Arc<AtomicI64>,
    /// Último instante (`unix_ms`) em que ocorreu um `FLOOD_WAIT` (mantém pacing elevado por 2 min).
    last_flood_at_ms: Arc<AtomicI64>,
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
                e2ee_key: None,
                backup_watcher: None,
            })),
            next_transfer_id: Arc::new(AtomicU64::new(1)),
            live_progress: Arc::new(StdMutex::new(None)),
            live_backup_progress: Arc::new(StdMutex::new(None)),
            channel_flood_until_ms: Arc::new(AtomicI64::new(0)),
            last_flood_at_ms: Arc::new(AtomicI64::new(0)),
        })
    }

    /// Retorna `true` se o canal ainda está dentro da janela de cooldown solicitada pelo Telegram.
    pub fn is_channel_rate_limited(&self) -> bool {
        self.remaining_channel_cooldown_ms() > 0
    }

    /// Retorna `true` se o canal está em cooldown ou sofreu `FLOOD_WAIT` nos últimos 2 minutos.
    pub fn is_recently_rate_limited(&self) -> bool {
        if self.is_channel_rate_limited() {
            return true;
        }
        let last = self.last_flood_at_ms.load(Ordering::Relaxed);
        last > 0 && now_unix_ms().saturating_sub(last) <= RECENT_FLOOD_WINDOW_MS
    }

    /// Retorna quantos milissegundos faltam para encerrar o cooldown persistido do canal.
    pub fn remaining_channel_cooldown_ms(&self) -> u64 {
        let until = self.channel_flood_until_ms.load(Ordering::Relaxed);
        let now = now_unix_ms();
        if until > now { (until - now) as u64 } else { 0 }
    }

    /// Pausa recomendada antes do próximo arquivo em lote (3 arquivos -> 2s, ou 4,5s sob rate limit).
    pub fn recommended_batch_pacing_ms(&self, sent_in_run: usize) -> u64 {
        compute_batch_pacing_ms(sent_in_run, self.is_recently_rate_limited())
    }

    /// Avalia o portão duplo de checkpoint intermediário do manifesto (`>= 20` arquivos E `>= 30s`).
    pub fn should_flush_batch_checkpoint(
        &self,
        unsaved_uploads: usize,
        elapsed_since_flush: Duration,
    ) -> bool {
        should_flush_intermediate_checkpoint(
            unsaved_uploads,
            elapsed_since_flush,
            self.is_channel_rate_limited(),
        )
    }

    fn record_channel_flood_wait_sync(
        flood_until: &AtomicI64,
        last_flood: &AtomicI64,
        cache: Option<&TelegramLocalCache>,
        channel_id: i64,
        seconds: u32,
    ) {
        let now = now_unix_ms();
        let clamped_secs = i64::from(seconds.min(FLOOD_WAIT_CAP_SECONDS)).saturating_add(2);
        let target = now.saturating_add(clamped_secs.saturating_mul(1_000));
        flood_until.fetch_max(target, Ordering::Relaxed);
        last_flood.store(now, Ordering::Relaxed);
        if let Some(c) = cache {
            let _ = c.save_channel_flood_until_ms(channel_id, target);
        }
    }

    async fn record_channel_flood_wait(&self, channel_id: i64, seconds: u32) {
        let cache = {
            let guard = self.inner.lock().await;
            guard.cache.clone()
        };
        Self::record_channel_flood_wait_sync(
            &self.channel_flood_until_ms,
            &self.last_flood_at_ms,
            cache.as_deref(),
            channel_id,
            seconds,
        );
    }

    fn make_flood_reporter(
        &self,
        cache: Option<Arc<TelegramLocalCache>>,
        channel_id: i64,
    ) -> FloodWaitReporter {
        let flood_until = Arc::clone(&self.channel_flood_until_ms);
        let last_flood = Arc::clone(&self.last_flood_at_ms);
        Arc::new(move |seconds: u32| {
            Self::record_channel_flood_wait_sync(
                &flood_until,
                &last_flood,
                cache.as_deref(),
                channel_id,
                seconds,
            );
        })
    }

    pub fn next_transfer_id(&self) -> u64 {
        self.next_transfer_id.fetch_add(1, Ordering::Relaxed)
    }

    /// Lê o último snapshot de progresso de transferência sem bloquear (usado pela UI a 10 Hz).
    pub fn latest_transfer_progress(&self) -> Option<TelegramTransferProgress> {
        self.live_progress.lock().ok().and_then(|g| g.clone())
    }

    /// Lê o último snapshot de progresso de backup sem bloquear.
    pub fn latest_backup_progress(&self) -> Option<BackupRunProgress> {
        self.live_backup_progress
            .lock()
            .ok()
            .and_then(|g| g.clone())
    }

    fn set_live_progress(&self, progress: Option<TelegramTransferProgress>) {
        if let Ok(mut guard) = self.live_progress.lock() {
            *guard = progress;
        }
    }

    fn set_live_backup_progress(&self, progress: Option<BackupRunProgress>) {
        if let Ok(mut guard) = self.live_backup_progress.lock() {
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
        guard.e2ee_key = None;
        guard.backup_watcher = None;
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
        guard.e2ee_key = None;
        guard.backup_watcher = None;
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

        let cached_channel = cached.as_ref().and_then(|snap| {
            (snap.channel_id != 0 && snap.channel_access_hash != 0).then_some(DriveChannelRef {
                channel_id: snap.channel_id,
                access_hash: snap.channel_access_hash,
            })
        });

        drop(guard);

        let channel = discover_or_create_drive_channel(&client, cached_channel).await?;
        let remote = load_or_init_remote_catalog(&client, channel).await?;
        let catalog = remote.catalog.clone();

        let mut guard = self.inner.lock().await;
        if let Some(cache) = guard.cache.clone() {
            let _ = cache.save_snapshot(
                account.user_id,
                &CachedDriveSnapshot {
                    channel_id: channel.channel_id,
                    channel_access_hash: channel.access_hash,
                    manifest_msg_id: remote.manifest_msg_id,
                    catalog: catalog.clone(),
                },
            );
            if let Ok(configs) = cache.load_backup_configs(account.user_id) {
                guard.backup_watcher = BackupWatcher::start(&configs).ok();
            }
            if let Ok(Some(until_ms)) = cache.load_channel_flood_until_ms(channel.channel_id) {
                if until_ms > now_unix_ms() {
                    self.channel_flood_until_ms
                        .fetch_max(until_ms, Ordering::Relaxed);
                    self.last_flood_at_ms
                        .store(now_unix_ms(), Ordering::Relaxed);
                } else {
                    let _ = cache.clear_channel_flood_until(channel.channel_id);
                }
            }
        }
        guard.remote = Some(remote);

        let from_cache = cached.is_some() && catalog.entries.is_empty();
        Ok(BootstrapResult::Ready {
            account,
            catalog: Box::new(catalog),
            from_cache,
        })
    }

    // ==================== FASE 3: CRIPTOGRAFIA E2EE (`VGE1`) ====================

    /// Retorna `(configuração E2EE remota, se chave está desbloqueada em RAM)`.
    pub async fn e2ee_status(&self) -> (Option<CloudE2eeConfig>, bool) {
        let guard = self.inner.lock().await;
        let cfg = guard.remote.as_ref().and_then(|r| r.catalog.e2ee.clone());
        (cfg, guard.e2ee_key.is_some())
    }

    /// Ativa criptografia cliente Zero-Knowledge (`Argon2id` + `XChaCha20-Poly1305`) no canal.
    pub async fn setup_e2ee(
        &self,
        passphrase: String,
        encrypt_new_uploads: bool,
    ) -> Result<CloudCatalog, TelegramError> {
        let (cfg, master_key) = tokio::task::spawn_blocking(move || {
            create_e2ee_config(&passphrase, encrypt_new_uploads)
        })
        .await
        .map_err(|e| TelegramError::Crypto(e.to_string()))??;

        let cfg_clone = cfg.clone();
        let catalog = self
            .mutate_and_save_catalog(move |cat| {
                cat.e2ee = Some(cfg_clone);
                Ok(())
            })
            .await?;

        let mut guard = self.inner.lock().await;
        guard.e2ee_key = Some(master_key);
        Ok(catalog)
    }

    /// Desbloqueia a chave E2EE em RAM validando o canary salvo no manifesto remoto.
    pub async fn unlock_e2ee(&self, passphrase: String) -> Result<(), TelegramError> {
        let cfg = {
            let guard = self.inner.lock().await;
            guard
                .remote
                .as_ref()
                .and_then(|r| r.catalog.e2ee.clone())
                .ok_or_else(|| {
                    TelegramError::Crypto("E2EE não está ativada neste canal".to_owned())
                })?
        };
        let key = tokio::task::spawn_blocking(move || unlock_e2ee_key(&cfg, &passphrase))
            .await
            .map_err(|e| TelegramError::Crypto(e.to_string()))??;
        let mut guard = self.inner.lock().await;
        guard.e2ee_key = Some(key);
        Ok(())
    }

    /// Bloqueia E2EE removendo e zerando a chave mestra da RAM imediatamente.
    pub async fn lock_e2ee(&self) {
        let mut guard = self.inner.lock().await;
        guard.e2ee_key = None;
    }

    /// Alterna se novos uploads devem ser criptografados automaticamente quando E2EE estiver ativa.
    pub async fn set_encrypt_new_uploads(
        &self,
        enabled: bool,
    ) -> Result<CloudCatalog, TelegramError> {
        self.mutate_and_save_catalog(move |cat| {
            let Some(ref mut cfg) = cat.e2ee else {
                return Err(TelegramError::Crypto(
                    "ative a criptografia E2EE primeiro".to_owned(),
                ));
            };
            cfg.encrypt_new_uploads = enabled;
            cfg.updated_at = chrono::Utc::now().timestamp();
            Ok(())
        })
        .await
    }

    // ==================== FASE 3: BACKUPS AUTOMÁTICOS & VERSÕES ====================

    /// Lista todas as pastas locais configuradas para backup automático.
    pub async fn list_backup_folders(&self) -> Result<Vec<BackupFolderConfig>, TelegramError> {
        let guard = self.inner.lock().await;
        let user_id = guard
            .account
            .as_ref()
            .ok_or(TelegramError::NotAuthorized)?
            .user_id;
        let Some(cache) = &guard.cache else {
            return Ok(Vec::new());
        };
        cache.load_backup_configs(user_id)
    }

    /// Adiciona uma pasta local para backup automático (com watcher `notify` ativo por padrão).
    pub async fn add_backup_folder(
        &self,
        local_path: PathBuf,
    ) -> Result<Vec<BackupFolderConfig>, TelegramError> {
        if !local_path.is_dir() {
            return Err(TelegramError::Io {
                path: local_path,
                message: "selecione um diretório local válido".to_owned(),
            });
        }
        let mut guard = self.inner.lock().await;
        let user_id = guard
            .account
            .as_ref()
            .ok_or(TelegramError::NotAuthorized)?
            .user_id;
        let Some(cache) = guard.cache.clone() else {
            return Err(TelegramError::Cache("cache redb indisponível".to_owned()));
        };
        let mut configs = cache.load_backup_configs(user_id)?;
        if configs.iter().any(|c| c.local_path == local_path) {
            return Ok(configs);
        }
        let folder_name = local_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Pasta".to_owned());
        configs.push(BackupFolderConfig {
            id: generate_entry_id(),
            local_path,
            cloud_root: normalize_cloud_folder_path(&format!("/Backups/{folder_name}")),
            enabled: true,
            watch_changes: true,
            max_versions: DEFAULT_MAX_BACKUP_VERSIONS,
            last_run_at: None,
            last_status: None,
            last_file_count: 0,
        });
        cache.save_backup_configs(user_id, &configs)?;
        guard.backup_watcher = BackupWatcher::start(&configs).ok();
        Ok(configs)
    }

    /// Remove uma pasta da lista de backups automáticos e apaga seu manifesto local.
    pub async fn remove_backup_folder(
        &self,
        folder_id: &str,
    ) -> Result<Vec<BackupFolderConfig>, TelegramError> {
        let mut guard = self.inner.lock().await;
        let user_id = guard
            .account
            .as_ref()
            .ok_or(TelegramError::NotAuthorized)?
            .user_id;
        let Some(cache) = guard.cache.clone() else {
            return Ok(Vec::new());
        };
        let mut configs = cache.load_backup_configs(user_id)?;
        configs.retain(|c| c.id != folder_id);
        cache.save_backup_configs(user_id, &configs)?;
        let _ = cache.delete_backup_manifest(user_id, folder_id);
        guard.backup_watcher = BackupWatcher::start(&configs).ok();
        Ok(configs)
    }

    /// Alterna o monitoramento em tempo real (`notify`) de uma pasta de backup.
    pub async fn toggle_backup_watch(
        &self,
        folder_id: &str,
    ) -> Result<Vec<BackupFolderConfig>, TelegramError> {
        let mut guard = self.inner.lock().await;
        let user_id = guard
            .account
            .as_ref()
            .ok_or(TelegramError::NotAuthorized)?
            .user_id;
        let Some(cache) = guard.cache.clone() else {
            return Ok(Vec::new());
        };
        let mut configs = cache.load_backup_configs(user_id)?;
        if let Some(cfg) = configs.iter_mut().find(|c| c.id == folder_id) {
            cfg.watch_changes = !cfg.watch_changes;
        }
        cache.save_backup_configs(user_id, &configs)?;
        guard.backup_watcher = BackupWatcher::start(&configs).ok();
        Ok(configs)
    }

    /// Verifica sem bloquear se o watcher `notify` detectou mudanças em alguma pasta monitorada.
    pub async fn take_backup_watcher_dirty(&self) -> bool {
        let guard = self.inner.lock().await;
        guard
            .backup_watcher
            .as_ref()
            .is_some_and(BackupWatcher::take_dirty)
    }

    /// Executa backup incremental journaled de uma pasta configurada, retendo as últimas `N` versões.
    pub async fn run_backup_folder(
        &self,
        folder_id: &str,
        cancel: CancellationToken,
    ) -> Result<(BackupRunSummary, Vec<BackupFolderConfig>, CloudCatalog), TelegramError> {
        let (client, channel, user_id, _) = self.require_ready_handles().await?;
        let cache = {
            let guard = self.inner.lock().await;
            guard
                .cache
                .clone()
                .ok_or_else(|| TelegramError::Cache("cache redb indisponível".to_owned()))?
        };
        let mut configs = cache.load_backup_configs(user_id)?;
        let cfg = configs
            .iter()
            .find(|c| c.id == folder_id)
            .cloned()
            .ok_or_else(|| TelegramError::EntryNotFound(folder_id.to_owned()))?;

        let folder_name = cfg
            .local_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| cfg.cloud_root.clone());

        self.set_live_backup_progress(Some(BackupRunProgress {
            folder_id: cfg.id.clone(),
            folder_name: folder_name.clone(),
            scanned_files: 0,
            uploaded_files: 0,
            skipped_files: 0,
            current_file: "Varrendo arquivos...".to_owned(),
        }));

        let walk_root = cfg.local_path.clone();
        let walk_cancel = cancel.clone();
        let files =
            tokio::task::spawn_blocking(move || walk_local_backup_dir(&walk_root, &walk_cancel))
                .await
                .map_err(|e| TelegramError::Io {
                    path: cfg.local_path.clone(),
                    message: e.to_string(),
                })??;

        let mut manifest = cache.load_backup_manifest(user_id, &cfg.id)?;
        let scanned_files = files.len();
        let mut uploaded_files = 0usize;
        let mut skipped_files = 0usize;
        let mut pruned_versions = 0usize;
        let mut unsaved_uploads = 0usize;
        let mut last_remote_flush = Instant::now();
        let mut pending_pruned_ids: Vec<i32> = Vec::new();
        let mut consecutive_flood_pauses = 0u8;

        for local_file in files {
            if cancel.is_cancelled() {
                if unsaved_uploads > 0 {
                    let _ = self.flush_remote_catalog().await;
                }
                self.set_live_backup_progress(None);
                return Err(TelegramError::Cancelled);
            }
            self.set_live_backup_progress(Some(BackupRunProgress {
                folder_id: cfg.id.clone(),
                folder_name: folder_name.clone(),
                scanned_files,
                uploaded_files,
                skipped_files,
                current_file: local_file.rel_path.clone(),
            }));

            // 1. Atalho instantâneo: se tamanho e mtime não mudaram, pula sem ler o arquivo.
            if let Some(prev) = manifest.entries.get(&local_file.rel_path)
                && prev.size_bytes == local_file.size_bytes
                && prev.mtime_nanos == local_file.mtime_nanos
            {
                skipped_files += 1;
                continue;
            }

            // 2. Verifica conteúdo por SHA-256 em streaming; se hash for igual, apenas atualiza mtime.
            let sha256 = compute_file_sha256_streaming(&local_file.abs_path, &cancel).await?;
            if let Some(prev) = manifest.entries.get_mut(&local_file.rel_path)
                && prev.sha256 == sha256
            {
                prev.mtime_nanos = local_file.mtime_nanos;
                let _ = cache.save_backup_manifest(user_id, &manifest);
                skipped_files += 1;
                continue;
            }

            // Respeita qualquer cooldown ativo do canal antes de disparar o próximo upload.
            let cooldown_ms = self.remaining_channel_cooldown_ms();
            if cooldown_ms > 0 {
                let wait_secs = cooldown_ms.div_ceil(1_000) as u32;
                if let Err(err) = self
                    .wait_backup_flood_limit(
                        &cfg.id,
                        &folder_name,
                        scanned_files,
                        uploaded_files,
                        skipped_files,
                        wait_secs,
                        &cancel,
                    )
                    .await
                {
                    if unsaved_uploads > 0 && !self.is_channel_rate_limited() {
                        let _ = self.flush_remote_catalog().await;
                    }
                    self.set_live_backup_progress(None);
                    return Err(err);
                }
            }

            // Respiro em lotes (padrão TeleDrive): 2s a cada 3 arquivos (ou 4,5s sob rate limit recente) + jitter.
            let breather_ms = self.recommended_batch_pacing_ms(uploaded_files);
            if breather_ms > 0 {
                if breather_ms >= BATCH_BREATHER_NORMAL_MS {
                    self.set_live_backup_progress(Some(BackupRunProgress {
                        folder_id: cfg.id.clone(),
                        folder_name: folder_name.clone(),
                        scanned_files,
                        uploaded_files,
                        skipped_files,
                        current_file: "Pausa anti-flood entre lotes...".to_owned(),
                    }));
                }
                let total_ms = breather_ms.saturating_add(flood_jitter_ms());
                if !sleep_backup_cancellable(Duration::from_millis(total_ms), &cancel).await {
                    if unsaved_uploads > 0 && !self.is_channel_rate_limited() {
                        let _ = self.flush_remote_catalog().await;
                    }
                    self.set_live_backup_progress(None);
                    return Err(TelegramError::Cancelled);
                }
            }

            // 3. Arquivo novo ou modificado: envia sem editar o manifesto a cada arquivo (batching),
            // com pausa global + retomada no mesmo arquivo em caso de FLOOD_WAIT.
            let dest_cloud_folder =
                cloud_folder_for_backup_rel_path(&cfg.cloud_root, &local_file.rel_path);
            let outcome = loop {
                self.set_live_backup_progress(Some(BackupRunProgress {
                    folder_id: cfg.id.clone(),
                    folder_name: folder_name.clone(),
                    scanned_files,
                    uploaded_files,
                    skipped_files,
                    current_file: local_file.rel_path.clone(),
                }));
                match self
                    .upload_file_inner(
                        &local_file.abs_path,
                        &dest_cloud_folder,
                        cancel.clone(),
                        None,
                        false,
                    )
                    .await
                {
                    Ok(out) => {
                        consecutive_flood_pauses = 0;
                        break out;
                    }
                    Err(TelegramError::FloodWait { seconds }) => {
                        self.record_channel_flood_wait(channel.channel_id, seconds)
                            .await;
                        consecutive_flood_pauses = consecutive_flood_pauses.saturating_add(1);
                        if consecutive_flood_pauses > BACKUP_MAX_CONSECUTIVE_FLOOD_PAUSES
                            || seconds > FLOOD_WAIT_CAP_SECONDS
                        {
                            self.set_live_backup_progress(None);
                            return Err(TelegramError::FloodWait { seconds });
                        }
                        let wait_res = self
                            .wait_backup_flood_limit(
                                &cfg.id,
                                &folder_name,
                                scanned_files,
                                uploaded_files,
                                skipped_files,
                                seconds.saturating_add(1),
                                &cancel,
                            )
                            .await;
                        if let Err(err) = wait_res {
                            self.set_live_backup_progress(None);
                            return Err(err);
                        }
                    }
                    Err(err) => {
                        if unsaved_uploads > 0 && !self.is_channel_rate_limited() {
                            let _ = self.flush_remote_catalog().await;
                        }
                        self.set_live_backup_progress(None);
                        return Err(err);
                    }
                }
            };
            uploaded_files += 1;
            unsaved_uploads += 1;

            let version = BackupVersion {
                message_id: outcome.entry.message_id,
                segments: outcome.entry.segments.clone(),
                size_bytes: outcome.entry.size_bytes,
                sha256: sha256.clone(),
                uploaded_at: outcome.entry.uploaded_at,
                encrypted: outcome.entry.enc.is_some(),
            };
            let pruned_ids = manifest.record_version(
                local_file.rel_path,
                local_file.size_bytes,
                local_file.mtime_nanos,
                sha256,
                outcome.entry.id,
                version,
                cfg.max_versions,
            );
            // Persiste manifesto local imediatamente (journaled) para retomada segura!
            let _ = cache.save_backup_manifest(user_id, &manifest);

            // Acumula versões antigas podadas para apagar em lote único ao final (não no meio da rajada!).
            if !pruned_ids.is_empty() {
                pruned_versions += pruned_ids.len();
                pending_pruned_ids.extend(pruned_ids);
            }

            // Portão duplo (padrão TeleDrive): >= 20 arquivos E >= 30s desde o último flush E sem cooldown!
            if self.should_flush_batch_checkpoint(unsaved_uploads, last_remote_flush.elapsed()) {
                if let Err(err) = self
                    .flush_backup_catalog_with_retry(
                        &cfg.id,
                        &folder_name,
                        scanned_files,
                        uploaded_files,
                        skipped_files,
                        &cancel,
                    )
                    .await
                {
                    self.set_live_backup_progress(None);
                    return Err(err);
                }
                unsaved_uploads = 0;
                last_remote_flush = Instant::now();
            }
        }

        if unsaved_uploads > 0
            && let Err(err) = self
                .flush_backup_catalog_with_retry(
                    &cfg.id,
                    &folder_name,
                    scanned_files,
                    uploaded_files,
                    skipped_files,
                    &cancel,
                )
                .await
        {
            self.set_live_backup_progress(None);
            return Err(err);
        }

        // Remove versões antigas acumuladas somente após finalizar os envios e gravar o manifesto.
        if !pending_pruned_ids.is_empty() && !cancel.is_cancelled() {
            for batch in pending_pruned_ids.chunks(100) {
                let _ = sleep_backup_cancellable(
                    Duration::from_millis(CHUNK_SEND_DELAY_MS + flood_jitter_ms()),
                    &cancel,
                )
                .await;
                let _ = client.delete_messages(channel.peer_ref(), batch).await;
            }
        }

        self.set_live_backup_progress(None);

        let now = chrono::Utc::now().timestamp();
        if let Some(item) = configs.iter_mut().find(|c| c.id == cfg.id) {
            item.last_run_at = Some(now);
            item.last_file_count = scanned_files;
            item.last_status = Some(format!(
                "{uploaded_files} enviados, {skipped_files} sem alteração"
            ));
        }
        cache.save_backup_configs(user_id, &configs)?;

        let catalog = {
            let guard = self.inner.lock().await;
            guard
                .remote
                .as_ref()
                .map(|r| r.catalog.clone())
                .unwrap_or_default()
        };

        Ok((
            BackupRunSummary {
                folder_id: cfg.id,
                scanned_files,
                uploaded_files,
                skipped_files,
                pruned_versions,
            },
            configs,
            catalog,
        ))
    }

    /// Lista as versões históricas retidas para uma entrada do catálogo (se vier de um Backup).
    pub async fn list_versions_for_entry(
        &self,
        entry_id: &str,
    ) -> Result<Vec<BackupVersion>, TelegramError> {
        let guard = self.inner.lock().await;
        let user_id = guard
            .account
            .as_ref()
            .ok_or(TelegramError::NotAuthorized)?
            .user_id;
        let Some(cache) = &guard.cache else {
            return Ok(Vec::new());
        };
        let configs = cache.load_backup_configs(user_id)?;
        for cfg in configs {
            if let Ok(manifest) = cache.load_backup_manifest(user_id, &cfg.id)
                && let Some(item) = manifest
                    .entries
                    .values()
                    .find(|m| m.current_entry_id == entry_id)
            {
                return Ok(item.versions.clone());
            }
        }
        Ok(Vec::new())
    }

    /// Baixa uma versão histórica específica de backup (descriptografando se for E2EE).
    pub async fn download_backup_version(
        &self,
        entry_name: &str,
        version: &BackupVersion,
        dest_dir: &Path,
        cancel: CancellationToken,
    ) -> Result<PathBuf, TelegramError> {
        let synthetic = CloudEntry {
            id: generate_entry_id(),
            name: format!("v{}_{}", version.uploaded_at, entry_name),
            folder_path: "/Backups".to_owned(),
            kind: CloudEntryKind::File,
            size_bytes: version.size_bytes,
            mime: infer_mime_from_name(entry_name),
            message_id: version.message_id,
            segments: version.segments.clone(),
            sha256: Some(version.sha256.clone()),
            enc: version.encrypted.then(|| CloudEncryptionMeta {
                version: E2EE_VERSION,
                salt_b64: String::new(),
                plain_size: version.size_bytes,
            }),
            uploaded_at: version.uploaded_at,
            last_opened_at: None,
            starred: false,
            archived: false,
            trashed: false,
            trashed_at: None,
        };
        let safe_name = sanitize_download_filename(&synthetic.name);
        let dest_path = dest_dir.join(safe_name);
        self.download_entry_internal(&synthetic, &dest_path, cancel, None)
            .await
    }

    // ==================== AUTH, SYNC & OPERAÇÕES DE DRIVE ====================

    pub async fn request_phone_code(&self, phone: &str) -> Result<(), TelegramError> {
        let mut guard = self.inner.lock().await;
        Self::ensure_connected_locked(&mut guard)?;
        let conn = guard
            .conn
            .as_mut()
            .ok_or(TelegramError::MissingCredentials)?;
        conn.request_phone_code(phone).await
    }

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

    pub async fn poll_or_export_qr(
        &self,
        need_payload: bool,
    ) -> Result<Result<AuthOutcome, QrLoginPayload>, TelegramError> {
        let mut guard = self.inner.lock().await;
        Self::ensure_connected_locked(&mut guard)?;
        let conn = guard
            .conn
            .as_mut()
            .ok_or(TelegramError::MissingCredentials)?;
        let res = conn.poll_or_export_qr(need_payload).await?;
        if let Ok(AuthOutcome::Authorized(ref acc)) = res {
            guard.account = Some(acc.clone());
        }
        Ok(res)
    }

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
        guard.e2ee_key = None;
        guard.backup_watcher = None;
        Ok(())
    }

    /// Recarrega o catálogo remoto do canal `Vagnarok Drive` (usado no polling de revisão).
    pub async fn refresh_catalog(&self) -> Result<CloudCatalog, TelegramError> {
        self.refresh_catalog_inner(false).await.map(|(cat, _)| cat)
    }

    /// Recarrega o catálogo remoto e reconcilia em lotes de 100 IDs quaisquer mensagens que
    /// foram apagadas manualmente dentro do app oficial do Telegram, retornando `(catálogo, removidos)`.
    pub async fn refresh_and_reconcile_catalog(
        &self,
    ) -> Result<(CloudCatalog, usize), TelegramError> {
        self.refresh_catalog_inner(true).await
    }

    async fn refresh_catalog_inner(
        &self,
        reconcile_deleted: bool,
    ) -> Result<(CloudCatalog, usize), TelegramError> {
        let (client, channel, user_id, _) = self.require_ready_handles().await?;
        let mut remote = load_or_init_remote_catalog(&client, channel).await?;
        let pruned = if reconcile_deleted {
            reconcile_deleted_channel_entries(&client, &mut remote)
                .await
                .unwrap_or(0)
        } else {
            0
        };
        let catalog = remote.catalog.clone();

        let mut guard = self.inner.lock().await;
        if let Some(cache) = guard.cache.clone() {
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
        Ok((catalog, pruned))
    }

    pub async fn poll_remote_changes(&self) -> Result<Option<CloudCatalog>, TelegramError> {
        // Nunca toca no canal enquanto houver cooldown de FLOOD_WAIT ativo.
        if self.is_channel_rate_limited() {
            return Ok(None);
        }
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

        let remote_rev = match fetch_remote_manifest_revision(&client, channel).await {
            Ok(Some(rev)) => rev,
            Ok(None) => return Ok(None),
            Err(TelegramError::FloodWait { seconds }) => {
                self.record_channel_flood_wait(channel.channel_id, seconds)
                    .await;
                return Ok(None);
            }
            Err(err) => return Err(err),
        };
        if remote_rev <= local_rev {
            return Ok(None);
        }
        let updated = self.refresh_catalog().await?;
        Ok(Some(updated))
    }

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

    /// Upload completo (Fase 2 + Fase 3):
    /// - Deduplicação `SHA-256` em streaming (modo plaintext);
    /// - Criptografia Zero-Knowledge `VGE1` (`Argon2id` + `XChaCha20-Poly1305`) quando ativa e desbloqueada;
    /// - Multi-segmento (>1,9 GiB free / >3,8 GiB Premium) com checkpoints resumíveis em `redb`.
    pub async fn upload_file(
        &self,
        local_path: &Path,
        dest_folder: &str,
        cancel: CancellationToken,
        on_progress: Option<ProgressCallback>,
    ) -> Result<UploadOutcome, TelegramError> {
        self.upload_file_batched(local_path, dest_folder, cancel, on_progress, true, 0)
            .await
    }

    /// Variante em lote para filas multi-arquivo (Drag & Drop / `Ctrl+V` com dezenas de arquivos):
    /// atualiza catálogo em memória + cache local imediatamente, aplica pacing opcional antes do envio,
    /// aguarda `FLOOD_WAIT` com contagem regressiva cancelável e sincroniza o manifesto remoto apenas
    /// quando `flush_remote_now == true`.
    #[allow(clippy::too_many_arguments)]
    pub async fn upload_file_batched(
        &self,
        local_path: &Path,
        dest_folder: &str,
        cancel: CancellationToken,
        on_progress: Option<ProgressCallback>,
        flush_remote_now: bool,
        pace_before_ms: u64,
    ) -> Result<UploadOutcome, TelegramError> {
        let display_name = local_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "arquivo".to_owned());

        let cooldown_ms = self.remaining_channel_cooldown_ms();
        if cooldown_ms > 0 {
            let wait_secs = cooldown_ms.div_ceil(1_000) as u32;
            self.wait_transfer_flood_limit(&display_name, wait_secs, &cancel)
                .await?;
        }

        if pace_before_ms > 0 {
            let total_ms = pace_before_ms.saturating_add(flood_jitter_ms());
            if !sleep_backup_cancellable(Duration::from_millis(total_ms), &cancel).await {
                return Err(TelegramError::Cancelled);
            }
        }

        let channel_id = {
            let guard = self.inner.lock().await;
            guard.remote.as_ref().map(|r| r.channel.channel_id)
        };

        let mut outcome = {
            let mut attempt = 0u8;
            loop {
                attempt += 1;
                match self
                    .upload_file_inner(
                        local_path,
                        dest_folder,
                        cancel.clone(),
                        on_progress.clone(),
                        false,
                    )
                    .await
                {
                    Ok(out) => break out,
                    Err(TelegramError::FloodWait { seconds })
                        if attempt <= 4 && seconds <= FLOOD_WAIT_CAP_SECONDS =>
                    {
                        if let Some(cid) = channel_id {
                            self.record_channel_flood_wait(cid, seconds).await;
                        }
                        self.wait_transfer_flood_limit(
                            &display_name,
                            seconds.saturating_add(1),
                            &cancel,
                        )
                        .await?;
                    }
                    Err(err) => {
                        if let TelegramError::FloodWait { seconds } = err
                            && let Some(cid) = channel_id
                        {
                            self.record_channel_flood_wait(cid, seconds).await;
                        }
                        return Err(err);
                    }
                }
            }
        };

        if flush_remote_now {
            outcome.catalog = self.flush_pending_catalog(cancel).await?;
        }
        Ok(outcome)
    }

    /// Persiste no canal remoto o catálogo pendente acumulado por uma fila de uploads em lote,
    /// com espera cancelável e retentativa automática em caso de `FLOOD_WAIT`.
    pub async fn flush_pending_catalog(
        &self,
        cancel: CancellationToken,
    ) -> Result<CloudCatalog, TelegramError> {
        let mut attempt = 0u8;
        loop {
            attempt += 1;
            let cooldown_ms = self.remaining_channel_cooldown_ms();
            if cooldown_ms > 0 {
                let wait_secs = cooldown_ms.div_ceil(1_000) as u32;
                self.wait_transfer_flood_limit("Sincronizando manifesto...", wait_secs, &cancel)
                    .await?;
            }
            match self.flush_remote_catalog().await {
                Ok(catalog) => {
                    self.set_live_progress(None);
                    return Ok(catalog);
                }
                Err(TelegramError::FloodWait { seconds })
                    if attempt <= 4 && seconds <= FLOOD_WAIT_CAP_SECONDS =>
                {
                    self.wait_transfer_flood_limit(
                        "Sincronizando manifesto...",
                        seconds.saturating_add(1),
                        &cancel,
                    )
                    .await?;
                }
                Err(err) => {
                    self.set_live_progress(None);
                    return Err(err);
                }
            }
        }
    }

    async fn wait_transfer_flood_limit(
        &self,
        label: &str,
        seconds: u32,
        cancel: &CancellationToken,
    ) -> Result<(), TelegramError> {
        let total_wait = seconds.saturating_add(1);
        let id = self.next_transfer_id();
        for rem in (1..=total_wait).rev() {
            self.set_live_progress(Some(TelegramTransferProgress {
                id,
                name: label.to_owned(),
                is_upload: true,
                transferred_bytes: 0,
                total_bytes: 1,
                speed_bps: 0.0,
                segment_index: 0,
                segment_total: 1,
                flood_wait_secs: Some(rem),
            }));
            if !sleep_backup_cancellable(std::time::Duration::from_secs(1), cancel).await {
                self.set_live_progress(None);
                return Err(TelegramError::Cancelled);
            }
        }
        self.set_live_progress(None);
        Ok(())
    }

    async fn upload_file_inner(
        &self,
        local_path: &Path,
        dest_folder: &str,
        cancel: CancellationToken,
        on_progress: Option<ProgressCallback>,
        save_remote_immediately: bool,
    ) -> Result<UploadOutcome, TelegramError> {
        let (client, channel, user_id, is_premium) = self.require_ready_handles().await?;
        let meta = tokio::fs::metadata(local_path)
            .await
            .map_err(|e| TelegramError::Io {
                path: local_path.to_path_buf(),
                message: e.to_string(),
            })?;
        let plain_size_bytes = meta.len();
        let mtime_nanos = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let fingerprint = compute_local_file_fingerprint(local_path, plain_size_bytes, mtime_nanos);

        let (entries_snapshot, cache_arc, e2ee_cfg, e2ee_key, preview_dir) = {
            let guard = self.inner.lock().await;
            let entries = guard
                .remote
                .as_ref()
                .map(|r| r.catalog.entries.clone())
                .unwrap_or_default();
            let cfg = guard.remote.as_ref().and_then(|r| r.catalog.e2ee.clone());
            (
                entries,
                guard.cache.clone(),
                cfg,
                guard.e2ee_key.clone(),
                guard.paths.preview_cache_dir.clone(),
            )
        };

        let should_encrypt = e2ee_cfg.as_ref().is_some_and(|c| c.encrypt_new_uploads);
        if should_encrypt && e2ee_key.is_none() {
            return Err(TelegramError::Crypto(
                "E2EE está ativa e bloqueada — desbloqueie a frase-secreta para enviar arquivos criptografados"
                    .to_owned(),
            ));
        }

        let sha256 = if plain_size_bytes > 0
            && (plain_size_bytes <= AUTO_HASH_MAX_BYTES
                || has_dedupe_size_candidate(&entries_snapshot, plain_size_bytes))
        {
            Some(compute_file_sha256_streaming(local_path, &cancel).await?)
        } else {
            None
        };

        // 1. Deduplicação em modo não-E2EE (em modo E2EE cada upload usa base_nonce único).
        if !should_encrypt
            && let Some(ref hash) = sha256
            && let Some(existing) = find_dedupe_candidate(&entries_snapshot, plain_size_bytes, hash)
            && existing.enc.is_none()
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
                size_bytes: plain_size_bytes,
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
            let catalog = if save_remote_immediately {
                self.mutate_and_save_catalog(move |cat| {
                    cat.entries.push(entry_clone);
                    Ok(())
                })
                .await?
            } else {
                self.mutate_catalog_local_only(move |cat| {
                    cat.entries.push(entry_clone);
                    Ok(())
                })
                .await?
            };
            self.set_live_progress(None);
            return Ok(UploadOutcome {
                entry,
                catalog,
                deduplicated: true,
            });
        }

        // 2. Se E2EE estiver ativa, cifra o arquivo em streaming (`VGE1`, blocos de 512 KiB).
        let original_name = local_path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "arquivo".to_owned());
        let mut temp_enc_file: Option<PathBuf> = None;
        let (upload_source_path, enc_meta) =
            if should_encrypt && let Some(ref master_key) = e2ee_key {
                let tmp = preview_dir.join(format!("{}.vge1.tmp", generate_entry_id()));
                encrypt_file_streaming(local_path, &tmp, master_key, &cancel).await?;
                temp_enc_file = Some(tmp.clone());
                (
                    tmp,
                    Some(CloudEncryptionMeta {
                        version: E2EE_VERSION,
                        salt_b64: master_key.salt_b64().to_owned(),
                        plain_size: plain_size_bytes,
                    }),
                )
            } else {
                (local_path.to_path_buf(), None)
            };

        let existing_checkpoint = if enc_meta.is_none() {
            cache_arc
                .as_ref()
                .and_then(|c| c.load_checkpoint(user_id, &fingerprint).ok().flatten())
        } else {
            None
        };
        let on_checkpoint: Option<CheckpointSaveFn> = if enc_meta.is_none() {
            cache_arc.as_ref().map(|c| {
                let c_cl = Arc::clone(c);
                Arc::new(move |cp: &crate::types::UploadCheckpoint| {
                    let _ = c_cl.save_checkpoint(user_id, cp);
                }) as CheckpointSaveFn
            })
        } else {
            None
        };

        let transfer_id = self.next_transfer_id();
        let progress_cb = self.make_progress_callback(on_progress);
        let wire_display_name = if enc_meta.is_some() {
            Some(format!("{}.vge1", generate_entry_id()))
        } else {
            Some(original_name.clone())
        };

        let flood_reporter = self.make_flood_reporter(cache_arc.clone(), channel.channel_id);
        let res = upload_local_file_v2(
            &client,
            channel,
            UploadRequest {
                local_path: &upload_source_path,
                display_name: wire_display_name,
                dest_folder,
                is_premium,
                transfer_id,
                skip_thumbnail: enc_meta.is_some(),
                precomputed_sha256: sha256,
                existing_checkpoint,
                on_checkpoint,
                on_flood_wait: Some(flood_reporter),
                cancel,
                on_progress: Some(progress_cb),
            },
        )
        .await;
        self.set_live_progress(None);
        if let Some(tmp) = temp_enc_file {
            let _ = tokio::fs::remove_file(tmp).await;
        }

        let (mut entry, thumb_bytes, finished_fp) = res?;
        if let Some(meta_enc) = enc_meta {
            entry.name = original_name.clone();
            entry.mime = infer_mime_from_name(&original_name);
            entry.size_bytes = plain_size_bytes;
            entry.enc = Some(meta_enc);
        }

        if let Some(cache) = &cache_arc {
            let _ = cache.delete_checkpoint(user_id, &finished_fp);
            if let Some(thumb) = thumb_bytes {
                let _ = cache.save_thumbnail(user_id, entry.message_id, &thumb);
            }
        }

        let entry_clone = entry.clone();
        let catalog = if save_remote_immediately {
            self.mutate_and_save_catalog(move |cat| {
                cat.entries.push(entry_clone);
                Ok(())
            })
            .await?
        } else {
            self.mutate_catalog_local_only(move |cat| {
                cat.entries.push(entry_clone);
                Ok(())
            })
            .await?
        };

        Ok(UploadOutcome {
            entry,
            catalog,
            deduplicated: false,
        })
    }

    /// Baixa uma entrada (simples, multi-segmento ou cifrada E2EE `VGE1`).
    pub async fn download_entry_to_dir(
        &self,
        entry_id: &str,
        dest_dir: &Path,
        cancel: CancellationToken,
        on_progress: Option<ProgressCallback>,
    ) -> Result<PathBuf, TelegramError> {
        let entry = self.find_entry(entry_id).await?;
        let safe_name = sanitize_download_filename(&entry.name);
        let dest_path = dest_dir.join(safe_name);
        let saved = self
            .download_entry_internal(&entry, &dest_path, cancel, on_progress)
            .await?;
        let _ = self.mark_opened(entry_id).await;
        Ok(saved)
    }

    pub async fn download_entry_to_preview_cache(
        &self,
        entry_id: &str,
        cancel: CancellationToken,
        on_progress: Option<ProgressCallback>,
    ) -> Result<PathBuf, TelegramError> {
        let (_, _, user_id, _) = self.require_ready_handles().await?;
        let entry = self.find_entry(entry_id).await?;
        let preview_dir = {
            let guard = self.inner.lock().await;
            guard.paths.preview_cache_dir.clone()
        };
        let safe_name = sanitize_download_filename(&entry.name);
        let cached_path = preview_dir.join(format!("{user_id}_{}_{safe_name}", entry.message_id));
        if entry.enc.is_none()
            && cached_path.exists()
            && tokio::fs::metadata(&cached_path)
                .await
                .is_ok_and(|m| m.len() == entry.size_bytes)
        {
            let _ = self.mark_opened(entry_id).await;
            return Ok(cached_path);
        }
        let saved = self
            .download_entry_internal(&entry, &cached_path, cancel, on_progress)
            .await?;
        let _ = self.mark_opened(entry_id).await;
        Ok(saved)
    }

    async fn download_entry_internal(
        &self,
        entry: &CloudEntry,
        dest_path: &Path,
        cancel: CancellationToken,
        on_progress: Option<ProgressCallback>,
    ) -> Result<PathBuf, TelegramError> {
        let (client, channel, _, _) = self.require_ready_handles().await?;
        let e2ee_key = if entry.enc.is_some() {
            let guard = self.inner.lock().await;
            let key = guard.e2ee_key.clone().ok_or_else(|| {
                TelegramError::Crypto(
                    "Arquivo criptografado (E2EE) — desbloqueie sua frase-secreta para baixar ou abrir"
                        .to_owned(),
                )
            })?;
            Some(key)
        } else {
            None
        };

        let transfer_id = self.next_transfer_id();
        let progress_cb = self.make_progress_callback(on_progress);

        if let Some(master_key) = e2ee_key {
            let enc_tmp = dest_path.with_extension("vge1.download.tmp");
            let dec_tmp = dest_path.with_extension("vge1.plain.tmp");
            let res = download_cloud_file_v2(
                &client,
                channel,
                entry,
                &enc_tmp,
                transfer_id,
                cancel.clone(),
                Some(progress_cb),
            )
            .await;
            self.set_live_progress(None);
            let _ = res?;

            let dec_res = decrypt_file_streaming(&enc_tmp, &dec_tmp, &master_key, &cancel).await;
            let _ = tokio::fs::remove_file(&enc_tmp).await;
            dec_res?;

            #[cfg(windows)]
            if dest_path.exists() {
                let _ = tokio::fs::remove_file(dest_path).await;
            }
            tokio::fs::rename(&dec_tmp, dest_path)
                .await
                .map_err(|e| TelegramError::Io {
                    path: dest_path.to_path_buf(),
                    message: e.to_string(),
                })?;
            Ok(dest_path.to_path_buf())
        } else {
            let res = download_cloud_file_v2(
                &client,
                channel,
                entry,
                dest_path,
                transfer_id,
                cancel,
                Some(progress_cb),
            )
            .await;
            self.set_live_progress(None);
            res
        }
    }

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
            for (idx, chunk) in msg_ids.chunks(100).enumerate() {
                if idx > 0 {
                    tokio::time::sleep(Duration::from_millis(
                        CHUNK_SEND_DELAY_MS + flood_jitter_ms(),
                    ))
                    .await;
                }
                let _ = client.delete_messages(channel.peer_ref(), chunk).await;
            }
        }
        Ok(catalog)
    }

    /// Define estrela em lote para múltiplos itens em **1 única** gravação do manifesto remoto.
    pub async fn set_starred_many(
        &self,
        entry_ids: &[String],
        starred: bool,
    ) -> Result<CloudCatalog, TelegramError> {
        let id_set: std::collections::HashSet<String> = entry_ids.iter().cloned().collect();
        if id_set.is_empty() {
            return self.current_catalog_snapshot().await;
        }
        self.mutate_and_save_catalog(move |cat| {
            for entry in &mut cat.entries {
                if id_set.contains(&entry.id) {
                    entry.starred = starred;
                }
            }
            Ok(())
        })
        .await
    }

    /// Arquiva ou desarquiva múltiplos itens em **1 única** gravação do manifesto remoto.
    pub async fn set_archived_many(
        &self,
        entry_ids: &[String],
        archived: bool,
    ) -> Result<CloudCatalog, TelegramError> {
        let id_set: std::collections::HashSet<String> = entry_ids.iter().cloned().collect();
        if id_set.is_empty() {
            return self.current_catalog_snapshot().await;
        }
        self.mutate_and_save_catalog(move |cat| {
            for entry in &mut cat.entries {
                if id_set.contains(&entry.id) {
                    entry.archived = archived;
                }
            }
            Ok(())
        })
        .await
    }

    /// Move múltiplos itens (e descendentes de pastas selecionadas) para a Lixeira em **1 único** salvamento.
    pub async fn move_to_trash_many(
        &self,
        entry_ids: &[String],
    ) -> Result<CloudCatalog, TelegramError> {
        let id_set: std::collections::HashSet<String> = entry_ids.iter().cloned().collect();
        if id_set.is_empty() {
            return self.current_catalog_snapshot().await;
        }
        let now = chrono::Utc::now().timestamp();
        self.mutate_and_save_catalog(move |cat| {
            let folder_paths: Vec<String> = cat
                .entries
                .iter()
                .filter(|e| id_set.contains(&e.id) && e.is_folder())
                .map(CloudEntry::full_cloud_path)
                .collect();
            for entry in &mut cat.entries {
                let inside_folder = folder_paths.iter().any(|fp| {
                    entry.folder_path == *fp
                        || entry
                            .folder_path
                            .strip_prefix(fp.as_str())
                            .is_some_and(|rest| rest.starts_with('/'))
                });
                if id_set.contains(&entry.id) || inside_folder {
                    entry.trashed = true;
                    entry.trashed_at = Some(now);
                }
            }
            Ok(())
        })
        .await
    }

    /// Restaura múltiplos itens da Lixeira em **1 único** salvamento do manifesto.
    pub async fn restore_from_trash_many(
        &self,
        entry_ids: &[String],
    ) -> Result<CloudCatalog, TelegramError> {
        let id_set: std::collections::HashSet<String> = entry_ids.iter().cloned().collect();
        if id_set.is_empty() {
            return self.current_catalog_snapshot().await;
        }
        self.mutate_and_save_catalog(move |cat| {
            let folder_paths: Vec<String> = cat
                .entries
                .iter()
                .filter(|e| id_set.contains(&e.id) && e.is_folder())
                .map(CloudEntry::full_cloud_path)
                .collect();
            for entry in &mut cat.entries {
                let inside_folder = folder_paths.iter().any(|fp| {
                    entry.folder_path == *fp
                        || entry
                            .folder_path
                            .strip_prefix(fp.as_str())
                            .is_some_and(|rest| rest.starts_with('/'))
                });
                if id_set.contains(&entry.id) || inside_folder {
                    entry.trashed = false;
                    entry.trashed_at = None;
                }
            }
            Ok(())
        })
        .await
    }

    /// Remove permanentemente múltiplos itens (e descendentes de pastas selecionadas) em **1 único**
    /// salvamento do manifesto + remoção em lotes de 100 mensagens no canal.
    pub async fn delete_permanently_many(
        &self,
        entry_ids: &[String],
    ) -> Result<CloudCatalog, TelegramError> {
        let id_set: std::collections::HashSet<String> = entry_ids.iter().cloned().collect();
        if id_set.is_empty() {
            return self.current_catalog_snapshot().await;
        }
        let (client, channel, _, _) = self.require_ready_handles().await?;
        let mut msg_ids_to_delete: Vec<i32> = Vec::new();

        let catalog = self
            .mutate_and_save_catalog(|cat| {
                let folder_paths: Vec<String> = cat
                    .entries
                    .iter()
                    .filter(|e| id_set.contains(&e.id) && e.is_folder())
                    .map(CloudEntry::full_cloud_path)
                    .collect();
                cat.entries.retain(|entry| {
                    let inside_folder = folder_paths.iter().any(|fp| {
                        entry.folder_path == *fp
                            || entry
                                .folder_path
                                .strip_prefix(fp.as_str())
                                .is_some_and(|rest| rest.starts_with('/'))
                    });
                    if id_set.contains(&entry.id) || inside_folder {
                        collect_entry_msg_ids(entry, &mut msg_ids_to_delete);
                        false
                    } else {
                        true
                    }
                });
                Ok(())
            })
            .await?;

        if !msg_ids_to_delete.is_empty() {
            for (idx, chunk) in msg_ids_to_delete.chunks(100).enumerate() {
                if idx > 0 {
                    tokio::time::sleep(Duration::from_millis(
                        CHUNK_SEND_DELAY_MS + flood_jitter_ms(),
                    ))
                    .await;
                }
                let _ = client.delete_messages(channel.peer_ref(), chunk).await;
            }
        }
        Ok(catalog)
    }

    /// Move múltiplos arquivos/pastas para `dest_folder` (Recortar + Colar) em **1 único** salvamento,
    /// sem reenviar nenhum byte.
    pub async fn move_entries_to_folder(
        &self,
        entry_ids: &[String],
        dest_folder: &str,
    ) -> Result<CloudCatalog, TelegramError> {
        if entry_ids.is_empty() {
            return self.current_catalog_snapshot().await;
        }
        let norm_dest = normalize_cloud_folder_path(dest_folder);
        let ids_owned = entry_ids.to_vec();
        self.mutate_and_save_catalog(move |cat| {
            apply_move_entries_to_catalog(cat, &ids_owned, &norm_dest)
        })
        .await
    }

    /// Copia múltiplos arquivos/pastas para `dest_folder` (Copiar + Colar) clonando mensagens no
    /// próprio canal `Vagnarok Drive` (0 bytes reenviados) e gravando o manifesto **1 única** vez.
    pub async fn copy_entries_to_folder(
        &self,
        entry_ids: &[String],
        dest_folder: &str,
    ) -> Result<CloudCatalog, TelegramError> {
        if entry_ids.is_empty() {
            return self.current_catalog_snapshot().await;
        }
        let (client, channel, _, _) = self.require_ready_handles().await?;
        let norm_dest = normalize_cloud_folder_path(dest_folder);
        let id_set: std::collections::HashSet<String> = entry_ids.iter().cloned().collect();

        // Snapshot dos itens selecionados + descendentes (se houver pastas selecionadas).
        let (top_items, all_snapshot) = {
            let guard = self.inner.lock().await;
            let remote = guard.remote.as_ref().ok_or(TelegramError::NotAuthorized)?;
            let tops: Vec<CloudEntry> = remote
                .catalog
                .entries
                .iter()
                .filter(|e| !e.trashed && id_set.contains(&e.id))
                .cloned()
                .collect();
            (tops, remote.catalog.entries.clone())
        };
        if top_items.is_empty() {
            return self.current_catalog_snapshot().await;
        }

        // Planeja todas as entradas novas a criar (arquivos + subpastas) e coleta IDs de mensagens a clonar.
        let mut planned_new: Vec<CloudEntry> = Vec::new();
        let mut occupied_names_by_folder: std::collections::HashMap<String, Vec<String>> =
            std::collections::HashMap::new();
        for existing in &all_snapshot {
            if !existing.trashed {
                occupied_names_by_folder
                    .entry(existing.folder_path.clone())
                    .or_default()
                    .push(existing.name.clone());
            }
        }

        let now = chrono::Utc::now().timestamp();
        for item in &top_items {
            if item.is_folder() {
                let old_full = item.full_cloud_path();
                if norm_dest == old_full
                    || norm_dest
                        .strip_prefix(old_full.as_str())
                        .is_some_and(|rest| rest.starts_with('/'))
                {
                    return Err(TelegramError::Catalog(format!(
                        "não é possível copiar a pasta '{}' para dentro dela mesma",
                        item.name
                    )));
                }
                let dest_names = occupied_names_by_folder
                    .entry(norm_dest.clone())
                    .or_default();
                let new_folder_name = resolve_unique_cloud_name(&item.name, dest_names, true);
                dest_names.push(new_folder_name.clone());
                let new_full = join_cloud_path(&norm_dest, &new_folder_name);

                let mut folder_clone = item.clone();
                folder_clone.id = generate_entry_id();
                folder_clone.name = new_folder_name;
                folder_clone.folder_path = norm_dest.clone();
                folder_clone.uploaded_at = now;
                planned_new.push(folder_clone);

                let old_prefix = format!("{old_full}/");
                for child in &all_snapshot {
                    if child.trashed {
                        continue;
                    }
                    let new_child_folder = if child.folder_path == old_full {
                        Some(new_full.clone())
                    } else {
                        child
                            .folder_path
                            .strip_prefix(&old_prefix)
                            .map(|rest| format!("{new_full}/{rest}"))
                    };
                    if let Some(target_dir) = new_child_folder {
                        let mut c = child.clone();
                        c.id = generate_entry_id();
                        c.folder_path = target_dir;
                        c.uploaded_at = now;
                        planned_new.push(c);
                    }
                }
            } else {
                let dest_names = occupied_names_by_folder
                    .entry(norm_dest.clone())
                    .or_default();
                let new_name = resolve_unique_cloud_name(&item.name, dest_names, false);
                dest_names.push(new_name.clone());

                let mut file_clone = item.clone();
                file_clone.id = generate_entry_id();
                file_clone.name = new_name;
                file_clone.folder_path = norm_dest.clone();
                file_clone.uploaded_at = now;
                planned_new.push(file_clone);
            }
        }

        // Clona as mensagens reais no canal em lotes seguros (respeitando anti-flood).
        let mut cloned_entries = Vec::with_capacity(planned_new.len());
        let mut clone_rpc_count = 0usize;
        for mut entry in planned_new {
            if !entry.is_folder() {
                let src_ids: Vec<i32> = if !entry.segments.is_empty() {
                    entry.segments.iter().map(|s| s.message_id).collect()
                } else if entry.message_id > 0 {
                    vec![entry.message_id]
                } else {
                    Vec::new()
                };
                if !src_ids.is_empty() {
                    if clone_rpc_count > 0 {
                        let delay_ms = if clone_rpc_count.is_multiple_of(BATCH_BREATHER_EVERY) {
                            BATCH_BREATHER_NORMAL_MS
                        } else {
                            INTRA_BATCH_PACING_NORMAL_MS
                        };
                        tokio::time::sleep(Duration::from_millis(delay_ms + flood_jitter_ms()))
                            .await;
                    }
                    let cloned_ids = clone_channel_messages(&client, channel, &src_ids).await?;
                    clone_rpc_count += 1;
                    if let Some(&first_id) = cloned_ids.first() {
                        entry.message_id = first_id;
                    }
                    if !entry.segments.is_empty() && cloned_ids.len() == entry.segments.len() {
                        for (seg, &new_id) in entry.segments.iter_mut().zip(cloned_ids.iter()) {
                            seg.message_id = new_id;
                        }
                    }
                }
            }
            cloned_entries.push(entry);
        }

        self.mutate_and_save_catalog(move |cat| {
            cat.entries.extend(cloned_entries);
            Ok(())
        })
        .await
    }

    async fn current_catalog_snapshot(&self) -> Result<CloudCatalog, TelegramError> {
        let guard = self.inner.lock().await;
        Ok(guard
            .remote
            .as_ref()
            .map(|r| r.catalog.clone())
            .unwrap_or_default())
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

        let channel_id = remote.channel.channel_id;
        if let Err(err) = save_remote_catalog(&client, remote).await {
            remote.catalog = backup;
            if let TelegramError::FloodWait { seconds } = err {
                Self::record_channel_flood_wait_sync(
                    &self.channel_flood_until_ms,
                    &self.last_flood_at_ms,
                    guard.cache.as_deref(),
                    channel_id,
                    seconds,
                );
            }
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

    async fn mutate_catalog_local_only<F>(&self, mutate: F) -> Result<CloudCatalog, TelegramError>
    where
        F: FnOnce(&mut CloudCatalog) -> Result<(), TelegramError>,
    {
        let mut guard = self.inner.lock().await;
        let user_id = guard
            .account
            .as_ref()
            .ok_or(TelegramError::NotAuthorized)?
            .user_id;
        let remote = guard
            .remote
            .as_mut()
            .ok_or_else(|| TelegramError::Channel("catálogo não inicializado".to_owned()))?;
        mutate(&mut remote.catalog)?;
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

    async fn flush_remote_catalog(&self) -> Result<CloudCatalog, TelegramError> {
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
        let remote = guard
            .remote
            .as_mut()
            .ok_or_else(|| TelegramError::Channel("catálogo não inicializado".to_owned()))?;
        let channel_id = remote.channel.channel_id;
        if let Err(err) = save_remote_catalog(&client, remote).await {
            if let TelegramError::FloodWait { seconds } = err {
                Self::record_channel_flood_wait_sync(
                    &self.channel_flood_until_ms,
                    &self.last_flood_at_ms,
                    guard.cache.as_deref(),
                    channel_id,
                    seconds,
                );
            }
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

    #[allow(clippy::too_many_arguments)]
    async fn flush_backup_catalog_with_retry(
        &self,
        folder_id: &str,
        folder_name: &str,
        scanned_files: usize,
        uploaded_files: usize,
        skipped_files: usize,
        cancel: &CancellationToken,
    ) -> Result<(), TelegramError> {
        let mut attempt = 0u8;
        loop {
            attempt += 1;
            let cooldown_ms = self.remaining_channel_cooldown_ms();
            if cooldown_ms > 0 {
                let wait_secs = cooldown_ms.div_ceil(1_000) as u32;
                self.wait_backup_flood_limit(
                    folder_id,
                    folder_name,
                    scanned_files,
                    uploaded_files,
                    skipped_files,
                    wait_secs,
                    cancel,
                )
                .await?;
            }
            self.set_live_backup_progress(Some(BackupRunProgress {
                folder_id: folder_id.to_owned(),
                folder_name: folder_name.to_owned(),
                scanned_files,
                uploaded_files,
                skipped_files,
                current_file: "Sincronizando manifesto no Telegram...".to_owned(),
            }));
            match self.flush_remote_catalog().await {
                Ok(_) => return Ok(()),
                Err(TelegramError::FloodWait { seconds })
                    if attempt <= 4 && seconds <= FLOOD_WAIT_CAP_SECONDS =>
                {
                    self.wait_backup_flood_limit(
                        folder_id,
                        folder_name,
                        scanned_files,
                        uploaded_files,
                        skipped_files,
                        seconds.saturating_add(1),
                        cancel,
                    )
                    .await?;
                }
                Err(err) => return Err(err),
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn wait_backup_flood_limit(
        &self,
        folder_id: &str,
        folder_name: &str,
        scanned_files: usize,
        uploaded_files: usize,
        skipped_files: usize,
        seconds: u32,
        cancel: &CancellationToken,
    ) -> Result<(), TelegramError> {
        let total_wait = seconds.saturating_add(1);
        for rem in (1..=total_wait).rev() {
            self.set_live_backup_progress(Some(BackupRunProgress {
                folder_id: folder_id.to_owned(),
                folder_name: folder_name.to_owned(),
                scanned_files,
                uploaded_files,
                skipped_files,
                current_file: format!("Aguardando limite do Telegram ({rem}s)..."),
            }));
            if !sleep_backup_cancellable(std::time::Duration::from_secs(1), cancel).await {
                return Err(TelegramError::Cancelled);
            }
        }
        Ok(())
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

async fn sleep_backup_cancellable(dur: std::time::Duration, cancel: &CancellationToken) -> bool {
    tokio::select! {
        _ = cancel.cancelled() => false,
        _ = tokio::time::sleep(dur) => true,
    }
}

fn resolve_unique_cloud_name(desired: &str, existing_names: &[String], is_folder: bool) -> String {
    let exists = |cand: &str| existing_names.iter().any(|n| n.eq_ignore_ascii_case(cand));
    if !exists(desired) {
        return desired.to_owned();
    }
    let (stem, ext) = if is_folder {
        (desired, "")
    } else if let Some((s, e)) = desired.rsplit_once('.')
        && !s.is_empty()
    {
        (s, e)
    } else {
        (desired, "")
    };
    for idx in 1u32..=999 {
        let suffix = if idx == 1 {
            " (cópia)".to_owned()
        } else {
            format!(" (cópia {idx})")
        };
        let candidate = if ext.is_empty() {
            format!("{stem}{suffix}")
        } else {
            format!("{stem}{suffix}.{ext}")
        };
        if !exists(&candidate) {
            return candidate;
        }
    }
    format!("{desired}_{}", generate_entry_id())
}

fn apply_move_entries_to_catalog(
    cat: &mut CloudCatalog,
    entry_ids: &[String],
    norm_dest: &str,
) -> Result<(), TelegramError> {
    let id_set: std::collections::HashSet<&str> = entry_ids.iter().map(String::as_str).collect();
    let indices: Vec<usize> = cat
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.trashed && id_set.contains(e.id.as_str()))
        .map(|(i, _)| i)
        .collect();

    for idx in indices {
        let current_folder = cat.entries[idx].folder_path.clone();
        if current_folder == norm_dest {
            continue;
        }
        let is_folder = cat.entries[idx].is_folder();
        let old_full = cat.entries[idx].full_cloud_path();
        if is_folder
            && (norm_dest == old_full
                || norm_dest
                    .strip_prefix(old_full.as_str())
                    .is_some_and(|rest| rest.starts_with('/')))
        {
            return Err(TelegramError::Catalog(format!(
                "não é possível mover a pasta '{}' para dentro dela mesma",
                cat.entries[idx].name
            )));
        }
        let existing_in_dest: Vec<String> = cat
            .entries
            .iter()
            .enumerate()
            .filter(|(i, e)| *i != idx && !e.trashed && e.folder_path == norm_dest)
            .map(|(_, e)| e.name.clone())
            .collect();
        let new_name =
            resolve_unique_cloud_name(&cat.entries[idx].name, &existing_in_dest, is_folder);
        let new_full = join_cloud_path(norm_dest, &new_name);

        cat.entries[idx].name = new_name;
        cat.entries[idx].folder_path = norm_dest.to_owned();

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
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_pacing_follows_teledrive_3_file_breather_and_elevates_after_flood() {
        assert_eq!(compute_batch_pacing_ms(0, false), 0);
        assert_eq!(
            compute_batch_pacing_ms(1, false),
            INTRA_BATCH_PACING_NORMAL_MS
        );
        assert_eq!(
            compute_batch_pacing_ms(2, false),
            INTRA_BATCH_PACING_NORMAL_MS
        );
        assert_eq!(compute_batch_pacing_ms(3, false), BATCH_BREATHER_NORMAL_MS);
        assert_eq!(compute_batch_pacing_ms(6, false), BATCH_BREATHER_NORMAL_MS);

        assert_eq!(
            compute_batch_pacing_ms(1, true),
            INTRA_BATCH_PACING_ELEVATED_MS
        );
        assert_eq!(compute_batch_pacing_ms(3, true), BATCH_BREATHER_ELEVATED_MS);
    }

    #[test]
    fn checkpoint_dual_gate_requires_both_count_and_elapsed_time_and_no_rate_limit() {
        assert!(!should_flush_intermediate_checkpoint(
            19,
            Duration::from_secs(60),
            false
        ));
        assert!(!should_flush_intermediate_checkpoint(
            20,
            Duration::from_secs(10),
            false
        ));
        assert!(!should_flush_intermediate_checkpoint(
            25,
            Duration::from_secs(45),
            true
        ));
        assert!(should_flush_intermediate_checkpoint(
            20,
            Duration::from_secs(30),
            false
        ));
    }

    #[test]
    fn resolves_unique_cloud_names_and_moves_folders_with_descendants() {
        let names = vec!["foto.jpg".to_owned(), "foto (cópia).jpg".to_owned()];
        assert_eq!(
            resolve_unique_cloud_name("foto.jpg", &names, false),
            "foto (cópia 2).jpg"
        );
        assert_eq!(
            resolve_unique_cloud_name("nova.jpg", &names, false),
            "nova.jpg"
        );

        let mut cat = CloudCatalog::default();
        cat.entries.push(CloudEntry {
            id: "f1".to_owned(),
            name: "PastaA".to_owned(),
            folder_path: "/".to_owned(),
            kind: CloudEntryKind::Folder,
            size_bytes: 0,
            mime: "inode/directory".to_owned(),
            message_id: 0,
            segments: Vec::new(),
            sha256: None,
            enc: None,
            uploaded_at: 1,
            last_opened_at: None,
            starred: false,
            archived: false,
            trashed: false,
            trashed_at: None,
        });
        cat.entries.push(CloudEntry {
            id: "c1".to_owned(),
            name: "doc.txt".to_owned(),
            folder_path: "/PastaA".to_owned(),
            kind: CloudEntryKind::File,
            size_bytes: 10,
            mime: "text/plain".to_owned(),
            message_id: 10,
            segments: Vec::new(),
            sha256: None,
            enc: None,
            uploaded_at: 1,
            last_opened_at: None,
            starred: false,
            archived: false,
            trashed: false,
            trashed_at: None,
        });

        // Impede mover pasta para dentro dela mesma
        assert!(apply_move_entries_to_catalog(&mut cat, &["f1".to_owned()], "/PastaA").is_err());

        // Move pasta e atualiza caminho do filho
        apply_move_entries_to_catalog(&mut cat, &["f1".to_owned()], "/Destino").expect("move ok");
        assert_eq!(cat.entries[0].folder_path, "/Destino");
        assert_eq!(cat.entries[1].folder_path, "/Destino/PastaA");
    }
}
