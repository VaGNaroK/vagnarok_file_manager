use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use fm_telegram::{
    AuthOutcome, BackupFolderConfig, BackupRunProgress, BackupRunSummary, BackupVersion,
    BootstrapResult, CloudCatalog, CloudEntry, QrLoginPayload, TelegramAccountInfo,
    TelegramCredentials, TelegramDriveService, TelegramError, TelegramProxyConfig, TelegramSection,
    TelegramSizeFilter, TelegramSortField, TelegramSyncStatus, TelegramTimeFilter,
    TelegramTransferProgress, TelegramTypeFilter, UploadOutcome, filter_and_sort_entries,
    normalize_cloud_folder_path,
};
use iced::Task;
use iced::widget::image;
use tokio_util::sync::CancellationToken;

/// Estágio atual de conexão do Vagnarok Telegram Drive.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum TelegramPhase {
    #[default]
    Uninitialized,
    Bootstrapping,
    NeedsCredentials,
    NeedsLogin,
    Ready,
}

/// Aba ativa na tela de login do Telegram.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TelegramLoginMethod {
    #[default]
    QrCode,
    Phone,
}

/// Etapa do login por telefone / 2FA.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PhoneLoginStep {
    #[default]
    Phone,
    Code,
    Password {
        hint: Option<String>,
    },
}

/// Sub-diálogo inline dentro da aba do Telegram Drive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TelegramInlineDialog {
    NewFolder { name: String },
    Rename { entry_id: String, name: String },
    ManualUpload { path: String },
    ConfirmDelete { entry_id: String, name: String },
}

/// Mensagens encapsuladas do subsistema Telegram Drive (roteadas por `Message::Telegram`).
#[derive(Debug, Clone)]
pub enum TelegramDriveMsg {
    EnsureBootstrapped,
    BootstrapFinished(Result<BootstrapResult, String>),

    // Credenciais do usuário (`my.telegram.org`)
    ApiIdChanged(String),
    ApiHashChanged(String),
    OpenMyTelegramPortal,
    SaveCredentials,
    CredentialsSaved(Result<(), String>),
    EditCredentials,
    ClearCredentials,
    CredentialsCleared(Result<(), String>),

    // Login (QR Code e Telefone/2FA)
    SelectLoginMethod(TelegramLoginMethod),
    OpenTelegramDeepLink,
    CopyQrLoginLink,
    ToggleAdvancedApiPanel,
    QrPollTick(u64),
    QrPollFinished {
        generation: u64,
        result: Result<Result<AuthOutcome, QrLoginPayload>, String>,
    },
    PhoneChanged(String),
    SendPhoneCode,
    PhoneCodeSent(Result<(), String>),
    CodeChanged(String),
    SubmitPhoneCode,
    PhoneCodeSubmitted(Result<AuthOutcome, String>),
    PasswordChanged(String),
    SubmitPassword,
    PasswordSubmitted(Result<TelegramAccountInfo, String>),
    SignOut,
    SignedOut(Result<(), String>),

    // Navegação, busca, filtros e visualização
    SelectSection(TelegramSection),
    OpenFolder(String),
    NavigateParentFolder,
    SearchChanged(String),
    SelectTypeFilter(TelegramTypeFilter),
    CycleTimeFilter,
    CycleSizeFilter,
    CycleSort,
    ToggleViewMode,
    ToggleNewMenu,
    ToggleAccountMenu,
    RefreshCatalog,
    CatalogRefreshed(Result<(CloudCatalog, usize), String>),
    CatalogUpdated(Result<CloudCatalog, String>),

    // Proxy SOCKS5 opcional (100% Rust puro)
    ToggleProxyPanel,
    ToggleProxyEnabled,
    ProxyUrlChanged(String),
    SaveProxyConfig,
    ProxyConfigLoaded(TelegramProxyConfig),
    ProxyConfigSaved(Result<(), String>),

    // Polling de progresso ao vivo (10 Hz) e sync remoto read-only (30s)
    ProgressPollTick(u64),
    RemoteSyncTick(u64),
    RemoteSyncFinished {
        generation: u64,
        result: Result<Option<CloudCatalog>, String>,
    },

    // Operações de arquivos e pastas
    OpenNewFolderDialog,
    OpenManualUploadDialog,
    PickLocalFileForUpload,
    LocalFilesPicked(Vec<PathBuf>),
    UploadLocalPaths(Vec<PathBuf>),
    UploadFinished {
        flushed_remote: bool,
        result: Result<UploadOutcome, String>,
    },
    DownloadEntry(String),
    OpenEntry(String),
    EntryDownloaded {
        entry_name: String,
        open_after: bool,
        result: Result<PathBuf, String>,
    },
    ToggleStar(String),
    ToggleArchive(String),
    MoveToTrash(String),
    RestoreFromTrash(String),
    RequestDeletePermanent(String, String),
    ConfirmDeletePermanent,
    EmptyTrash,
    OpenRenameDialog(String, String),
    DialogInputChanged(String),
    ConfirmInlineDialog,
    DismissInlineDialog,
    CancelActiveTransfer,
    DismissNotice,

    // Fase 3: Criptografia Zero-Knowledge (E2EE VGE1)
    ToggleE2eePanel,
    E2eePassphraseChanged(String),
    E2eeConfirmChanged(String),
    SetupE2ee,
    UnlockE2ee,
    E2eeUnlocked(Result<(), String>),
    LockE2ee,
    E2eeLocked,
    ToggleEncryptNewUploads,

    // Fase 3: Backups automáticos e histórico de versões
    BackupFoldersLoaded(Result<Vec<BackupFolderConfig>, String>),
    PickBackupFolder,
    BackupFolderPicked(Option<PathBuf>),
    BackupManualPathChanged(String),
    AddBackupFolderManual,
    RemoveBackupFolder(String),
    ToggleBackupWatch(String),
    RunBackupFolder(String),
    RunAllBackups,
    BackupPollTick(u64),
    BackupFinished(Result<(BackupRunSummary, Vec<BackupFolderConfig>, CloudCatalog), String>),
    CancelActiveBackup,
    BackupWatchTick(u64),
    BackupWatchChecked {
        generation: u64,
        dirty: bool,
    },
    InspectEntryVersions {
        entry_id: String,
        entry_name: String,
    },
    EntryVersionsLoaded {
        entry_name: String,
        versions: Vec<BackupVersion>,
    },
    DownloadBackupVersion {
        entry_name: String,
        version: BackupVersion,
    },
    DismissVersionHistory,

    // Miniaturas assíncronas
    ThumbnailLoaded {
        message_id: i32,
        bytes: Option<Vec<u8>>,
    },
}

/// Estado completo da aba Vagnarok Telegram Drive em memória (UI thread).
pub struct TelegramDriveState {
    pub service: Option<Arc<TelegramDriveService>>,
    pub phase: TelegramPhase,
    pub account: Option<TelegramAccountInfo>,
    pub catalog: CloudCatalog,
    pub sync_status: TelegramSyncStatus,

    // Campos de credenciais e login
    pub api_id_input: String,
    pub api_hash_input: String,
    pub login_method: TelegramLoginMethod,
    pub phone_input: String,
    pub code_input: String,
    pub password_input: String,
    pub phone_step: PhoneLoginStep,
    pub qr_payload: Option<QrLoginPayload>,
    pub qr_generation: u64,
    pub qr_link_copied: bool,
    pub advanced_api_open: bool,
    pub proxy_panel_open: bool,
    pub proxy_enabled: bool,
    pub proxy_url_input: String,
    pub sync_generation: u64,
    pub progress_poll_gen: u64,
    pub auth_busy: bool,

    // Fase 3: E2EE e Backups automáticos
    pub e2ee_unlocked: bool,
    pub e2ee_panel_open: bool,
    pub e2ee_passphrase: String,
    pub e2ee_confirm: String,
    pub e2ee_busy: bool,
    pub backup_folders: Vec<BackupFolderConfig>,
    pub backup_manual_path: String,
    pub active_backup: Option<BackupRunProgress>,
    pub backup_cancel: Option<CancellationToken>,
    pub backup_poll_gen: u64,
    pub backup_watch_gen: u64,
    pub backup_queue: Vec<String>,
    pub version_history: Option<(String, Vec<BackupVersion>)>,
    pub auth_error: Option<String>,

    // Estado de navegação/filtros da view Drive
    pub section: TelegramSection,
    pub current_folder: String,
    pub search_query: String,
    pub type_filter: TelegramTypeFilter,
    pub time_filter: TelegramTimeFilter,
    pub size_filter: TelegramSizeFilter,
    pub sort_field: TelegramSortField,
    pub sort_ascending: bool,
    pub grid_mode: bool,
    pub new_menu_open: bool,
    pub account_menu_open: bool,
    pub inline_dialog: Option<TelegramInlineDialog>,

    // Feedback e transferências
    pub notice: Option<String>,
    pub error_banner: Option<String>,
    pub active_transfer: Option<TelegramTransferProgress>,
    pub transfer_cancel: Option<CancellationToken>,
    pub upload_queue: Vec<PathBuf>,
    pub upload_batch_unsaved: usize,
    pub upload_batch_sent_in_run: usize,
    pub upload_batch_last_flush: Option<std::time::Instant>,

    // Cache GPU de thumbnails (chaveado por `message_id`)
    pub thumbnails: HashMap<i32, image::Handle>,
    pub thumbnails_requested: HashSet<i32>,
}

impl Default for TelegramDriveState {
    fn default() -> Self {
        let service = TelegramDriveService::new().ok().map(Arc::new);
        Self {
            service,
            phase: TelegramPhase::Uninitialized,
            account: None,
            catalog: CloudCatalog::default(),
            sync_status: TelegramSyncStatus::Idle,
            api_id_input: String::new(),
            api_hash_input: String::new(),
            login_method: TelegramLoginMethod::QrCode,
            phone_input: String::new(),
            code_input: String::new(),
            password_input: String::new(),
            phone_step: PhoneLoginStep::Phone,
            qr_payload: None,
            qr_generation: 0,
            qr_link_copied: false,
            advanced_api_open: false,
            proxy_panel_open: false,
            proxy_enabled: false,
            proxy_url_input: String::new(),
            sync_generation: 0,
            progress_poll_gen: 0,
            auth_busy: false,
            e2ee_unlocked: false,
            e2ee_panel_open: false,
            e2ee_passphrase: String::new(),
            e2ee_confirm: String::new(),
            e2ee_busy: false,
            backup_folders: Vec::new(),
            backup_manual_path: String::new(),
            active_backup: None,
            backup_cancel: None,
            backup_poll_gen: 0,
            backup_watch_gen: 0,
            backup_queue: Vec::new(),
            version_history: None,
            auth_error: None,
            section: TelegramSection::MyDrive,
            current_folder: "/".to_owned(),
            search_query: String::new(),
            type_filter: TelegramTypeFilter::All,
            time_filter: TelegramTimeFilter::AnyTime,
            size_filter: TelegramSizeFilter::AnySize,
            sort_field: TelegramSortField::Name,
            sort_ascending: true,
            grid_mode: true,
            new_menu_open: false,
            account_menu_open: false,
            inline_dialog: None,
            notice: None,
            error_banner: None,
            active_transfer: None,
            transfer_cancel: None,
            upload_queue: Vec::new(),
            upload_batch_unsaved: 0,
            upload_batch_sent_in_run: 0,
            upload_batch_last_flush: None,
            thumbnails: HashMap::new(),
            thumbnails_requested: HashSet::new(),
        }
    }
}

impl TelegramDriveState {
    /// Sincroniza a seção/subpasta a partir do caminho virtual da aba (`telegram://...`).
    pub fn sync_from_virtual_path(&mut self, path: &std::path::Path) {
        if let Some((section, folder)) = TelegramSection::parse_virtual_path(path) {
            self.section = section;
            self.current_folder = folder;
        }
    }

    /// Retorna o caminho virtual atual (`telegram://drive/...`, `telegram://starred`, etc.).
    pub fn current_virtual_path(&self) -> PathBuf {
        PathBuf::from(self.section.to_virtual_path(&self.current_folder))
    }

    /// Retorna os itens visíveis após aplicar seção, subpasta, busca, chips e ordenação.
    pub fn visible_entries(&self) -> Vec<CloudEntry> {
        let now = chrono::Utc::now().timestamp();
        filter_and_sort_entries(
            &self.catalog.entries,
            self.section,
            &self.current_folder,
            &self.search_query,
            self.type_filter,
            self.time_filter,
            self.size_filter,
            self.sort_field,
            self.sort_ascending,
            now,
        )
    }

    /// Processa uma mensagem do Telegram Drive e retorna `Task<TelegramDriveMsg>`.
    pub fn update(
        &mut self,
        msg: TelegramDriveMsg,
        default_download_dir: PathBuf,
    ) -> Task<TelegramDriveMsg> {
        match msg {
            TelegramDriveMsg::EnsureBootstrapped => {
                if self.phase != TelegramPhase::Uninitialized {
                    return self.queue_missing_thumbnails();
                }
                let Some(service) = self.service.clone() else {
                    self.phase = TelegramPhase::NeedsCredentials;
                    self.error_banner = Some(
                        "Não foi possível inicializar o diretório local do Telegram Drive."
                            .to_owned(),
                    );
                    return Task::none();
                };
                self.phase = TelegramPhase::Bootstrapping;
                self.sync_status = TelegramSyncStatus::Connecting;
                self.error_banner = None;
                let svc_proxy = Arc::clone(&service);
                Task::batch([
                    Task::perform(
                        async move { svc_proxy.load_proxy_config().await },
                        TelegramDriveMsg::ProxyConfigLoaded,
                    ),
                    Task::perform(
                        async move { service.bootstrap().await.map_err(|e| e.to_string()) },
                        TelegramDriveMsg::BootstrapFinished,
                    ),
                ])
            }

            TelegramDriveMsg::BootstrapFinished(result) => {
                self.auth_busy = false;
                match result {
                    Ok(BootstrapResult::NeedsCredentials) => {
                        self.phase = TelegramPhase::NeedsCredentials;
                        self.sync_status = TelegramSyncStatus::Idle;
                        Task::none()
                    }
                    Ok(BootstrapResult::NeedsLogin { .. }) => {
                        self.phase = TelegramPhase::NeedsLogin;
                        self.sync_status = TelegramSyncStatus::Idle;
                        if self.login_method == TelegramLoginMethod::QrCode {
                            return self.start_qr_polling();
                        }
                        Task::none()
                    }
                    Ok(BootstrapResult::Ready {
                        account, catalog, ..
                    }) => {
                        self.account = Some(account);
                        self.catalog = *catalog;
                        self.phase = TelegramPhase::Ready;
                        self.sync_status = TelegramSyncStatus::Idle;
                        self.qr_payload = None;
                        self.auth_error = None;
                        let sync_task = self.start_remote_sync_polling();
                        let watch_task = self.start_backup_watch_polling();
                        let load_backups = self
                            .service
                            .clone()
                            .map(|svc| {
                                Task::perform(
                                    async move {
                                        svc.list_backup_folders().await.map_err(|e| e.to_string())
                                    },
                                    TelegramDriveMsg::BackupFoldersLoaded,
                                )
                            })
                            .unwrap_or_else(Task::none);
                        Task::batch([
                            sync_task,
                            watch_task,
                            load_backups,
                            self.queue_missing_thumbnails(),
                        ])
                    }
                    Err(err) => {
                        self.sync_status = TelegramSyncStatus::Error(err.clone());
                        if self.phase == TelegramPhase::Bootstrapping {
                            self.phase = TelegramPhase::NeedsLogin;
                        }
                        self.auth_error = Some(err);
                        Task::none()
                    }
                }
            }

            TelegramDriveMsg::ApiIdChanged(v) => {
                self.api_id_input = v.chars().filter(|c| c.is_ascii_digit()).collect();
                self.auth_error = None;
                Task::none()
            }
            TelegramDriveMsg::ApiHashChanged(v) => {
                self.api_hash_input = v.trim().to_owned();
                self.auth_error = None;
                Task::none()
            }
            TelegramDriveMsg::OpenMyTelegramPortal => {
                let _ = open::that_detached("https://my.telegram.org/apps");
                Task::none()
            }
            TelegramDriveMsg::SaveCredentials => {
                let Ok(api_id) = self.api_id_input.trim().parse::<i32>() else {
                    self.auth_error = Some("API ID deve ser um número inteiro válido.".to_owned());
                    return Task::none();
                };
                let creds = TelegramCredentials {
                    api_id,
                    api_hash: self.api_hash_input.trim().to_owned(),
                };
                if let Err(err) = creds.validate() {
                    self.auth_error = Some(err);
                    return Task::none();
                }
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                self.auth_busy = true;
                self.auth_error = None;
                Task::perform(
                    async move {
                        service
                            .save_credentials(creds)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    TelegramDriveMsg::CredentialsSaved,
                )
            }
            TelegramDriveMsg::CredentialsSaved(res) => {
                self.auth_busy = false;
                match res {
                    Ok(()) => {
                        self.phase = TelegramPhase::NeedsLogin;
                        self.advanced_api_open = false;
                        self.phone_step = PhoneLoginStep::Phone;
                        self.auth_error = None;
                        if self.login_method == TelegramLoginMethod::QrCode {
                            self.start_qr_polling()
                        } else {
                            Task::none()
                        }
                    }
                    Err(err) => {
                        self.auth_error = Some(err);
                        Task::none()
                    }
                }
            }
            TelegramDriveMsg::EditCredentials => {
                self.account_menu_open = false;
                self.qr_generation = self.qr_generation.wrapping_add(1);
                self.qr_payload = None;
                self.advanced_api_open = true;
                self.phase = TelegramPhase::NeedsCredentials;
                self.auth_error = None;
                Task::none()
            }
            TelegramDriveMsg::ClearCredentials => {
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                self.account_menu_open = false;
                self.qr_generation = self.qr_generation.wrapping_add(1);
                self.auth_busy = true;
                Task::perform(
                    async move { service.clear_credentials().await.map_err(|e| e.to_string()) },
                    TelegramDriveMsg::CredentialsCleared,
                )
            }
            TelegramDriveMsg::CredentialsCleared(res) => {
                self.auth_busy = false;
                self.account = None;
                self.catalog = CloudCatalog::default();
                self.thumbnails.clear();
                self.thumbnails_requested.clear();
                self.api_id_input.clear();
                self.api_hash_input.clear();
                self.qr_payload = None;
                self.phase = TelegramPhase::NeedsCredentials;
                if let Err(err) = res {
                    self.auth_error = Some(err);
                }
                Task::none()
            }

            TelegramDriveMsg::SelectLoginMethod(method) => {
                self.login_method = method;
                self.auth_error = None;
                self.qr_link_copied = false;
                if method == TelegramLoginMethod::QrCode {
                    self.phone_step = PhoneLoginStep::Phone;
                    if self.phase == TelegramPhase::NeedsLogin {
                        return self.start_qr_polling();
                    }
                    Task::none()
                } else {
                    self.qr_generation = self.qr_generation.wrapping_add(1);
                    self.qr_payload = None;
                    Task::none()
                }
            }
            TelegramDriveMsg::OpenTelegramDeepLink => {
                if let Some(payload) = &self.qr_payload {
                    let _ = open::that_detached(&payload.url);
                }
                Task::none()
            }
            TelegramDriveMsg::CopyQrLoginLink => {
                if let Some(payload) = &self.qr_payload {
                    self.qr_link_copied = true;
                    return iced::clipboard::write(payload.url.clone());
                }
                Task::none()
            }
            TelegramDriveMsg::ToggleAdvancedApiPanel => {
                self.advanced_api_open = !self.advanced_api_open;
                Task::none()
            }
            TelegramDriveMsg::QrPollTick(generation) => {
                if generation != self.qr_generation
                    || self.phase != TelegramPhase::NeedsLogin
                    || self.login_method != TelegramLoginMethod::QrCode
                    || matches!(self.phone_step, PhoneLoginStep::Password { .. })
                {
                    return Task::none();
                }
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                let need_payload = self.qr_payload.is_none();
                Task::perform(
                    async move {
                        let result = service
                            .poll_or_export_qr(need_payload)
                            .await
                            .map_err(|e| e.to_string());
                        (generation, result)
                    },
                    |(generation, result)| TelegramDriveMsg::QrPollFinished { generation, result },
                )
            }
            TelegramDriveMsg::QrPollFinished { generation, result } => {
                if generation != self.qr_generation || self.phase != TelegramPhase::NeedsLogin {
                    return Task::none();
                }
                match result {
                    Ok(Ok(AuthOutcome::Authorized(_))) => {
                        self.qr_payload = None;
                        self.phase = TelegramPhase::Uninitialized;
                        self.update(TelegramDriveMsg::EnsureBootstrapped, default_download_dir)
                    }
                    Ok(Ok(AuthOutcome::PasswordRequired { hint })) => {
                        self.qr_payload = None;
                        self.password_input.clear();
                        self.phone_step = PhoneLoginStep::Password { hint };
                        self.auth_error = None;
                        Task::none()
                    }
                    Ok(Ok(AuthOutcome::Pending)) => self.schedule_next_qr_tick(generation, 1),
                    Ok(Err(payload)) => {
                        self.qr_payload = Some(payload);
                        self.auth_error = None;
                        self.schedule_next_qr_tick(generation, 1)
                    }
                    Err(err) => {
                        self.auth_error = Some(err);
                        self.schedule_next_qr_tick(generation, 3)
                    }
                }
            }

            TelegramDriveMsg::PhoneChanged(v) => {
                self.phone_input = v;
                self.auth_error = None;
                Task::none()
            }
            TelegramDriveMsg::SendPhoneCode => {
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                let phone = self.phone_input.trim().to_owned();
                self.auth_busy = true;
                self.auth_error = None;
                Task::perform(
                    async move {
                        service
                            .request_phone_code(&phone)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    TelegramDriveMsg::PhoneCodeSent,
                )
            }
            TelegramDriveMsg::PhoneCodeSent(res) => {
                self.auth_busy = false;
                match res {
                    Ok(()) => {
                        self.phone_step = PhoneLoginStep::Code;
                        self.code_input.clear();
                        self.auth_error = None;
                    }
                    Err(err) => self.auth_error = Some(err),
                }
                Task::none()
            }
            TelegramDriveMsg::CodeChanged(v) => {
                self.code_input = v.chars().filter(|c| c.is_ascii_digit()).collect();
                self.auth_error = None;
                Task::none()
            }
            TelegramDriveMsg::SubmitPhoneCode => {
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                let code = self.code_input.trim().to_owned();
                if code.is_empty() {
                    self.auth_error = Some("Digite o código recebido no Telegram.".to_owned());
                    return Task::none();
                }
                self.auth_busy = true;
                self.auth_error = None;
                Task::perform(
                    async move {
                        service
                            .submit_phone_code(&code)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    TelegramDriveMsg::PhoneCodeSubmitted,
                )
            }
            TelegramDriveMsg::PhoneCodeSubmitted(res) => {
                self.auth_busy = false;
                match res {
                    Ok(AuthOutcome::Authorized(_)) => {
                        self.phase = TelegramPhase::Uninitialized;
                        self.update(TelegramDriveMsg::EnsureBootstrapped, default_download_dir)
                    }
                    Ok(AuthOutcome::PasswordRequired { hint }) => {
                        self.phone_step = PhoneLoginStep::Password { hint };
                        self.password_input.clear();
                        self.auth_error = None;
                        Task::none()
                    }
                    Ok(AuthOutcome::Pending) => Task::none(),
                    Err(err) => {
                        self.auth_error = Some(err);
                        Task::none()
                    }
                }
            }
            TelegramDriveMsg::PasswordChanged(v) => {
                self.password_input = v;
                self.auth_error = None;
                Task::none()
            }
            TelegramDriveMsg::SubmitPassword => {
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                let pw = self.password_input.clone();
                if pw.is_empty() {
                    return Task::none();
                }
                self.auth_busy = true;
                self.auth_error = None;
                Task::perform(
                    async move {
                        service
                            .submit_2fa_password(&pw)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    TelegramDriveMsg::PasswordSubmitted,
                )
            }
            TelegramDriveMsg::PasswordSubmitted(res) => {
                self.auth_busy = false;
                self.password_input.clear();
                match res {
                    Ok(_) => {
                        self.phone_step = PhoneLoginStep::Phone;
                        self.phase = TelegramPhase::Uninitialized;
                        self.update(TelegramDriveMsg::EnsureBootstrapped, default_download_dir)
                    }
                    Err(err) => {
                        self.auth_error = Some(err);
                        Task::none()
                    }
                }
            }
            TelegramDriveMsg::SignOut => {
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                self.account_menu_open = false;
                self.qr_generation = self.qr_generation.wrapping_add(1);
                self.auth_busy = true;
                Task::perform(
                    async move { service.sign_out().await.map_err(|e| e.to_string()) },
                    TelegramDriveMsg::SignedOut,
                )
            }
            TelegramDriveMsg::SignedOut(res) => {
                self.auth_busy = false;
                self.account = None;
                self.catalog = CloudCatalog::default();
                self.thumbnails.clear();
                self.thumbnails_requested.clear();
                self.qr_payload = None;
                self.phone_step = PhoneLoginStep::Phone;
                self.phase = TelegramPhase::NeedsLogin;
                if let Err(err) = res {
                    self.auth_error = Some(err);
                }
                if self.login_method == TelegramLoginMethod::QrCode {
                    self.start_qr_polling()
                } else {
                    Task::none()
                }
            }

            // Navegação & Filtros
            TelegramDriveMsg::SelectSection(sec) => {
                self.section = sec;
                if sec != TelegramSection::MyDrive {
                    self.current_folder = "/".to_owned();
                }
                self.new_menu_open = false;
                self.account_menu_open = false;
                self.queue_missing_thumbnails()
            }
            TelegramDriveMsg::OpenFolder(folder) => {
                self.section = TelegramSection::MyDrive;
                self.current_folder = normalize_cloud_folder_path(&folder);
                self.new_menu_open = false;
                self.queue_missing_thumbnails()
            }
            TelegramDriveMsg::NavigateParentFolder => {
                if let Some(parent) = fm_telegram::parent_cloud_path(&self.current_folder) {
                    self.current_folder = parent;
                }
                self.queue_missing_thumbnails()
            }
            TelegramDriveMsg::SearchChanged(q) => {
                self.search_query = q;
                self.queue_missing_thumbnails()
            }
            TelegramDriveMsg::SelectTypeFilter(f) => {
                self.type_filter = f;
                self.queue_missing_thumbnails()
            }
            TelegramDriveMsg::CycleTimeFilter => {
                self.time_filter = match self.time_filter {
                    TelegramTimeFilter::AnyTime => TelegramTimeFilter::Today,
                    TelegramTimeFilter::Today => TelegramTimeFilter::Last7Days,
                    TelegramTimeFilter::Last7Days => TelegramTimeFilter::Last30Days,
                    TelegramTimeFilter::Last30Days => TelegramTimeFilter::LastYear,
                    TelegramTimeFilter::LastYear => TelegramTimeFilter::AnyTime,
                };
                Task::none()
            }
            TelegramDriveMsg::CycleSizeFilter => {
                self.size_filter = match self.size_filter {
                    TelegramSizeFilter::AnySize => TelegramSizeFilter::Under10Mb,
                    TelegramSizeFilter::Under10Mb => TelegramSizeFilter::Between10And100Mb,
                    TelegramSizeFilter::Between10And100Mb => TelegramSizeFilter::Over100Mb,
                    TelegramSizeFilter::Over100Mb => TelegramSizeFilter::AnySize,
                };
                Task::none()
            }
            TelegramDriveMsg::CycleSort => {
                let (next_field, next_asc) = match (self.sort_field, self.sort_ascending) {
                    (TelegramSortField::Name, true) => (TelegramSortField::Name, false),
                    (TelegramSortField::Name, false) => (TelegramSortField::UploadedAt, false),
                    (TelegramSortField::UploadedAt, false) => (TelegramSortField::Size, false),
                    (TelegramSortField::Size, false) => (TelegramSortField::Type, true),
                    _ => (TelegramSortField::Name, true),
                };
                self.sort_field = next_field;
                self.sort_ascending = next_asc;
                Task::none()
            }
            TelegramDriveMsg::ToggleViewMode => {
                self.grid_mode = !self.grid_mode;
                Task::none()
            }
            TelegramDriveMsg::ToggleNewMenu => {
                self.new_menu_open = !self.new_menu_open;
                self.account_menu_open = false;
                Task::none()
            }
            TelegramDriveMsg::ToggleAccountMenu => {
                self.account_menu_open = !self.account_menu_open;
                self.new_menu_open = false;
                Task::none()
            }
            TelegramDriveMsg::RefreshCatalog => {
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                self.sync_status = TelegramSyncStatus::Syncing;
                self.error_banner = None;
                Task::perform(
                    async move {
                        service
                            .refresh_and_reconcile_catalog()
                            .await
                            .map_err(|e| e.to_string())
                    },
                    TelegramDriveMsg::CatalogRefreshed,
                )
            }
            TelegramDriveMsg::CatalogRefreshed(res) => match res {
                Ok((catalog, pruned)) => {
                    self.catalog = catalog;
                    self.sync_status = TelegramSyncStatus::Idle;
                    self.error_banner = None;
                    if pruned > 0 {
                        self.notice = Some(if pruned == 1 {
                            "Sincronizado: 1 arquivo apagado no Telegram foi removido do catálogo."
                                .to_owned()
                        } else {
                            format!(
                                "Sincronizado: {pruned} arquivos apagados no Telegram foram removidos do catálogo."
                            )
                        });
                    }
                    self.queue_missing_thumbnails()
                }
                Err(err) => {
                    self.sync_status = TelegramSyncStatus::Error(err.clone());
                    self.error_banner = Some(err);
                    Task::none()
                }
            },
            TelegramDriveMsg::CatalogUpdated(res) => match res {
                Ok(catalog) => {
                    if self.e2ee_busy && catalog.e2ee.is_some() {
                        self.e2ee_busy = false;
                        self.e2ee_unlocked = true;
                        self.e2ee_panel_open = false;
                        self.e2ee_passphrase.clear();
                        self.e2ee_confirm.clear();
                        self.notice = Some(
                            "Criptografia Zero-Knowledge E2EE (VGE1) ativada e desbloqueada!"
                                .to_owned(),
                        );
                    }
                    self.catalog = catalog;
                    self.sync_status = TelegramSyncStatus::Idle;
                    self.error_banner = None;
                    self.queue_missing_thumbnails()
                }
                Err(err) => {
                    self.e2ee_busy = false;
                    self.sync_status = TelegramSyncStatus::Error(err.clone());
                    self.error_banner = Some(err);
                    Task::none()
                }
            },

            TelegramDriveMsg::ToggleProxyPanel => {
                self.proxy_panel_open = !self.proxy_panel_open;
                Task::none()
            }
            TelegramDriveMsg::ToggleProxyEnabled => {
                self.proxy_enabled = !self.proxy_enabled;
                Task::none()
            }
            TelegramDriveMsg::ProxyUrlChanged(url) => {
                self.proxy_url_input = url;
                Task::none()
            }
            TelegramDriveMsg::ProxyConfigLoaded(cfg) => {
                self.proxy_enabled = cfg.enabled;
                self.proxy_url_input = cfg.socks5_url;
                Task::none()
            }
            TelegramDriveMsg::SaveProxyConfig => {
                let cfg = TelegramProxyConfig {
                    enabled: self.proxy_enabled,
                    socks5_url: self.proxy_url_input.trim().to_owned(),
                };
                if let Err(err) = cfg.validate() {
                    self.error_banner = Some(err);
                    return Task::none();
                }
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                self.proxy_panel_open = false;
                self.account_menu_open = false;
                Task::perform(
                    async move {
                        service
                            .save_proxy_config(cfg)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    TelegramDriveMsg::ProxyConfigSaved,
                )
            }
            TelegramDriveMsg::ProxyConfigSaved(res) => match res {
                Ok(()) => {
                    self.notice =
                        Some("Configuração de proxy SOCKS5 salva. Reconectando...".to_owned());
                    self.phase = TelegramPhase::Uninitialized;
                    self.update(TelegramDriveMsg::EnsureBootstrapped, default_download_dir)
                }
                Err(err) => {
                    self.error_banner = Some(err);
                    Task::none()
                }
            },
            TelegramDriveMsg::ProgressPollTick(generation) => {
                if generation != self.progress_poll_gen || self.active_transfer.is_none() {
                    return Task::none();
                }
                if let Some(svc) = &self.service
                    && let Some(live) = svc.latest_transfer_progress()
                {
                    if let Some(wait) = live.flood_wait_secs {
                        self.sync_status = TelegramSyncStatus::FloodWait { seconds: wait };
                    }
                    self.active_transfer = Some(live);
                }
                self.schedule_progress_poll(generation)
            }
            TelegramDriveMsg::RemoteSyncTick(generation) => {
                if generation != self.sync_generation || self.phase != TelegramPhase::Ready {
                    return Task::none();
                }
                // Evita competir com transferências, backups ativos, salvamentos ou cooldown FLOOD_WAIT
                if self.active_transfer.is_some()
                    || self.active_backup.is_some()
                    || matches!(self.sync_status, TelegramSyncStatus::Saving)
                    || self
                        .service
                        .as_ref()
                        .is_some_and(|s| s.is_channel_rate_limited())
                {
                    return self.schedule_remote_sync(generation);
                }
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        let result = service
                            .poll_remote_changes()
                            .await
                            .map_err(|e| e.to_string());
                        (generation, result)
                    },
                    |(generation, result)| TelegramDriveMsg::RemoteSyncFinished {
                        generation,
                        result,
                    },
                )
            }
            TelegramDriveMsg::RemoteSyncFinished { generation, result } => {
                if generation != self.sync_generation || self.phase != TelegramPhase::Ready {
                    return Task::none();
                }
                let next_tick = self.schedule_remote_sync(generation);
                if let Ok(Some(updated)) = result {
                    self.catalog = updated;
                    return Task::batch([next_tick, self.queue_missing_thumbnails()]);
                }
                next_tick
            }

            // Operações de arquivos/pastas
            TelegramDriveMsg::OpenNewFolderDialog => {
                self.new_menu_open = false;
                self.inline_dialog = Some(TelegramInlineDialog::NewFolder {
                    name: String::new(),
                });
                Task::none()
            }
            TelegramDriveMsg::OpenManualUploadDialog => {
                self.new_menu_open = false;
                self.inline_dialog = Some(TelegramInlineDialog::ManualUpload {
                    path: String::new(),
                });
                Task::none()
            }
            TelegramDriveMsg::PickLocalFileForUpload => {
                self.new_menu_open = false;
                Task::perform(tokio::task::spawn_blocking(pick_files_native_os), |res| {
                    TelegramDriveMsg::LocalFilesPicked(res.unwrap_or_default())
                })
            }
            TelegramDriveMsg::LocalFilesPicked(paths) => {
                if paths.is_empty() {
                    return Task::none();
                }
                self.enqueue_uploads(paths)
            }
            TelegramDriveMsg::UploadLocalPaths(paths) => {
                if self.phase != TelegramPhase::Ready {
                    self.error_banner =
                        Some("Conecte-se ao Telegram Drive antes de enviar arquivos.".to_owned());
                    return Task::none();
                }
                let had_inputs = !paths.is_empty();
                let only_files: Vec<PathBuf> = paths.into_iter().filter(|p| p.is_file()).collect();
                if only_files.is_empty() {
                    if had_inputs {
                        self.notice = Some(
                            "Para sincronizar pastas inteiras, adicione a pasta na aba Backups."
                                .to_owned(),
                        );
                    }
                    return Task::none();
                }
                self.enqueue_uploads(only_files)
            }
            TelegramDriveMsg::UploadFinished {
                flushed_remote,
                result,
            } => {
                self.active_transfer = None;
                self.transfer_cancel = None;
                self.progress_poll_gen = self.progress_poll_gen.wrapping_add(1);
                match result {
                    Ok(outcome) => {
                        self.catalog = outcome.catalog;
                        self.sync_status = TelegramSyncStatus::Idle;
                        self.upload_batch_sent_in_run =
                            self.upload_batch_sent_in_run.saturating_add(1);
                        if flushed_remote {
                            self.upload_batch_unsaved = 0;
                            self.upload_batch_last_flush = Some(std::time::Instant::now());
                        } else {
                            self.upload_batch_unsaved = self.upload_batch_unsaved.saturating_add(1);
                        }
                        let remaining = self.upload_queue.len();
                        self.notice = Some(if outcome.deduplicated {
                            format!(
                                "Deduplicado instantaneamente (0 bytes reenviados): {}",
                                outcome.entry.name
                            )
                        } else if remaining > 0 {
                            format!(
                                "Enviado ({remaining} restantes na fila): {}",
                                outcome.entry.name
                            )
                        } else {
                            format!("Enviado para Vagnarok Drive: {}", outcome.entry.name)
                        });
                        self.error_banner = None;
                        if remaining == 0 {
                            self.upload_batch_sent_in_run = 0;
                            self.upload_batch_last_flush = None;
                        }
                        let next_upload = self.start_next_queued_upload();
                        Task::batch([next_upload, self.queue_missing_thumbnails()])
                    }
                    Err(err) => {
                        self.sync_status = TelegramSyncStatus::Idle;
                        self.error_banner = Some(err);
                        self.upload_queue.clear();
                        self.upload_batch_sent_in_run = 0;
                        self.upload_batch_last_flush = None;
                        self.flush_unsaved_upload_batch_if_needed()
                    }
                }
            }
            TelegramDriveMsg::DownloadEntry(entry_id) => {
                self.start_download(entry_id, default_download_dir, false)
            }
            TelegramDriveMsg::OpenEntry(entry_id) => {
                self.start_download(entry_id, default_download_dir, true)
            }
            TelegramDriveMsg::EntryDownloaded {
                entry_name,
                open_after,
                result,
            } => {
                self.active_transfer = None;
                self.transfer_cancel = None;
                self.progress_poll_gen = self.progress_poll_gen.wrapping_add(1);
                self.sync_status = TelegramSyncStatus::Idle;
                match result {
                    Ok(path) => {
                        if open_after {
                            let _ = open::that_detached(&path);
                            self.notice = Some(format!("Aberto: {entry_name}"));
                        } else {
                            self.notice = Some(format!("Baixado em: {}", path.to_string_lossy()));
                        }
                        self.error_banner = None;
                    }
                    Err(err) => self.error_banner = Some(err),
                }
                Task::none()
            }
            TelegramDriveMsg::ToggleStar(entry_id) => {
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                self.sync_status = TelegramSyncStatus::Saving;
                Task::perform(
                    async move {
                        service
                            .toggle_starred(&entry_id)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    TelegramDriveMsg::CatalogUpdated,
                )
            }
            TelegramDriveMsg::ToggleArchive(entry_id) => {
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                self.sync_status = TelegramSyncStatus::Saving;
                Task::perform(
                    async move {
                        service
                            .toggle_archived(&entry_id)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    TelegramDriveMsg::CatalogUpdated,
                )
            }
            TelegramDriveMsg::MoveToTrash(entry_id) => {
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                self.sync_status = TelegramSyncStatus::Saving;
                Task::perform(
                    async move {
                        service
                            .move_to_trash(&entry_id)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    TelegramDriveMsg::CatalogUpdated,
                )
            }
            TelegramDriveMsg::RestoreFromTrash(entry_id) => {
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                self.sync_status = TelegramSyncStatus::Saving;
                Task::perform(
                    async move {
                        service
                            .restore_from_trash(&entry_id)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    TelegramDriveMsg::CatalogUpdated,
                )
            }
            TelegramDriveMsg::RequestDeletePermanent(entry_id, name) => {
                self.inline_dialog = Some(TelegramInlineDialog::ConfirmDelete { entry_id, name });
                Task::none()
            }
            TelegramDriveMsg::ConfirmDeletePermanent => {
                let Some(TelegramInlineDialog::ConfirmDelete { entry_id, .. }) =
                    self.inline_dialog.take()
                else {
                    return Task::none();
                };
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                self.sync_status = TelegramSyncStatus::Saving;
                Task::perform(
                    async move {
                        service
                            .delete_permanently(&entry_id)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    TelegramDriveMsg::CatalogUpdated,
                )
            }
            TelegramDriveMsg::EmptyTrash => {
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                self.sync_status = TelegramSyncStatus::Saving;
                Task::perform(
                    async move { service.empty_trash().await.map_err(|e| e.to_string()) },
                    TelegramDriveMsg::CatalogUpdated,
                )
            }
            TelegramDriveMsg::OpenRenameDialog(entry_id, name) => {
                self.inline_dialog = Some(TelegramInlineDialog::Rename { entry_id, name });
                Task::none()
            }
            TelegramDriveMsg::DialogInputChanged(val) => {
                match &mut self.inline_dialog {
                    Some(TelegramInlineDialog::NewFolder { name })
                    | Some(TelegramInlineDialog::Rename { name, .. }) => *name = val,
                    Some(TelegramInlineDialog::ManualUpload { path }) => *path = val,
                    _ => {}
                }
                Task::none()
            }
            TelegramDriveMsg::ConfirmInlineDialog => {
                let Some(dialog) = self.inline_dialog.take() else {
                    return Task::none();
                };
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                match dialog {
                    TelegramInlineDialog::NewFolder { name } => {
                        let parent = self.current_folder.clone();
                        self.sync_status = TelegramSyncStatus::Saving;
                        Task::perform(
                            async move {
                                service
                                    .create_folder(&parent, &name)
                                    .await
                                    .map_err(|e| e.to_string())
                            },
                            TelegramDriveMsg::CatalogUpdated,
                        )
                    }
                    TelegramInlineDialog::Rename { entry_id, name } => {
                        self.sync_status = TelegramSyncStatus::Saving;
                        Task::perform(
                            async move {
                                service
                                    .rename_entry(&entry_id, &name)
                                    .await
                                    .map_err(|e| e.to_string())
                            },
                            TelegramDriveMsg::CatalogUpdated,
                        )
                    }
                    TelegramInlineDialog::ManualUpload { path } => {
                        let p = PathBuf::from(path.trim());
                        if !p.is_file() {
                            self.error_banner =
                                Some(format!("Arquivo local não encontrado: {}", p.display()));
                            return Task::none();
                        }
                        self.enqueue_uploads(vec![p])
                    }
                    TelegramInlineDialog::ConfirmDelete { entry_id, .. } => {
                        self.sync_status = TelegramSyncStatus::Saving;
                        Task::perform(
                            async move {
                                service
                                    .delete_permanently(&entry_id)
                                    .await
                                    .map_err(|e| e.to_string())
                            },
                            TelegramDriveMsg::CatalogUpdated,
                        )
                    }
                }
            }
            TelegramDriveMsg::DismissInlineDialog => {
                self.inline_dialog = None;
                Task::none()
            }
            TelegramDriveMsg::CancelActiveTransfer => {
                if let Some(cancel) = self.transfer_cancel.take() {
                    cancel.cancel();
                }
                self.upload_queue.clear();
                self.upload_batch_sent_in_run = 0;
                self.flush_unsaved_upload_batch_if_needed()
            }
            TelegramDriveMsg::DismissNotice => {
                self.notice = None;
                self.error_banner = None;
                Task::none()
            }
            TelegramDriveMsg::ToggleE2eePanel => {
                self.e2ee_panel_open = !self.e2ee_panel_open;
                self.account_menu_open = false;
                self.proxy_panel_open = false;
                Task::none()
            }
            TelegramDriveMsg::E2eePassphraseChanged(v) => {
                self.e2ee_passphrase = v;
                Task::none()
            }
            TelegramDriveMsg::E2eeConfirmChanged(v) => {
                self.e2ee_confirm = v;
                Task::none()
            }
            TelegramDriveMsg::SetupE2ee => {
                if self.e2ee_passphrase.len() < 6 {
                    self.error_banner =
                        Some("A frase-secreta E2EE deve ter pelo menos 6 caracteres.".to_owned());
                    return Task::none();
                }
                if self.e2ee_passphrase != self.e2ee_confirm {
                    self.error_banner = Some("As frases-secretas E2EE não conferem.".to_owned());
                    return Task::none();
                }
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                let pw = self.e2ee_passphrase.clone();
                self.e2ee_busy = true;
                self.error_banner = None;
                Task::perform(
                    async move {
                        service
                            .setup_e2ee(pw, true)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    |res| match res {
                        Ok(cat) => TelegramDriveMsg::CatalogUpdated(Ok(cat)),
                        Err(err) => TelegramDriveMsg::E2eeUnlocked(Err(err)),
                    },
                )
            }
            TelegramDriveMsg::UnlockE2ee => {
                if self.e2ee_passphrase.is_empty() {
                    return Task::none();
                }
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                let pw = self.e2ee_passphrase.clone();
                self.e2ee_busy = true;
                self.error_banner = None;
                Task::perform(
                    async move { service.unlock_e2ee(pw).await.map_err(|e| e.to_string()) },
                    TelegramDriveMsg::E2eeUnlocked,
                )
            }
            TelegramDriveMsg::E2eeUnlocked(res) => {
                self.e2ee_busy = false;
                self.e2ee_passphrase.clear();
                self.e2ee_confirm.clear();
                match res {
                    Ok(()) => {
                        self.e2ee_unlocked = true;
                        self.e2ee_panel_open = false;
                        self.notice = Some(
                            "Criptografia E2EE desbloqueada em RAM (Argon2id + XChaCha20-Poly1305)."
                                .to_owned(),
                        );
                        self.error_banner = None;
                    }
                    Err(err) => {
                        self.error_banner = Some(err);
                    }
                }
                Task::none()
            }
            TelegramDriveMsg::LockE2ee => {
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                self.e2ee_unlocked = false;
                self.e2ee_panel_open = false;
                self.e2ee_passphrase.clear();
                self.e2ee_confirm.clear();
                Task::perform(
                    async move {
                        service.lock_e2ee().await;
                    },
                    |()| TelegramDriveMsg::E2eeLocked,
                )
            }
            TelegramDriveMsg::E2eeLocked => {
                self.notice = Some("Chave E2EE removida e zerada da memória RAM.".to_owned());
                Task::none()
            }
            TelegramDriveMsg::ToggleEncryptNewUploads => {
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                let next_val = !self
                    .catalog
                    .e2ee
                    .as_ref()
                    .is_some_and(|c| c.encrypt_new_uploads);
                self.sync_status = TelegramSyncStatus::Saving;
                Task::perform(
                    async move {
                        service
                            .set_encrypt_new_uploads(next_val)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    TelegramDriveMsg::CatalogUpdated,
                )
            }

            // Backups automáticos & versões
            TelegramDriveMsg::BackupFoldersLoaded(res) => {
                match res {
                    Ok(folders) => self.backup_folders = folders,
                    Err(err) => self.error_banner = Some(err),
                }
                Task::none()
            }
            TelegramDriveMsg::PickBackupFolder => {
                Task::perform(tokio::task::spawn_blocking(pick_folder_native_os), |res| {
                    TelegramDriveMsg::BackupFolderPicked(res.ok().flatten())
                })
            }
            TelegramDriveMsg::BackupFolderPicked(opt_path) => {
                let Some(path) = opt_path else {
                    return Task::none();
                };
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        service
                            .add_backup_folder(path)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    TelegramDriveMsg::BackupFoldersLoaded,
                )
            }
            TelegramDriveMsg::BackupManualPathChanged(v) => {
                self.backup_manual_path = v;
                Task::none()
            }
            TelegramDriveMsg::AddBackupFolderManual => {
                let raw = self.backup_manual_path.trim();
                if raw.is_empty() {
                    return Task::none();
                }
                let path = PathBuf::from(raw);
                self.backup_manual_path.clear();
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        service
                            .add_backup_folder(path)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    TelegramDriveMsg::BackupFoldersLoaded,
                )
            }
            TelegramDriveMsg::RemoveBackupFolder(folder_id) => {
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        service
                            .remove_backup_folder(&folder_id)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    TelegramDriveMsg::BackupFoldersLoaded,
                )
            }
            TelegramDriveMsg::ToggleBackupWatch(folder_id) => {
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        service
                            .toggle_backup_watch(&folder_id)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    TelegramDriveMsg::BackupFoldersLoaded,
                )
            }
            TelegramDriveMsg::RunBackupFolder(folder_id) => {
                if !self.backup_queue.contains(&folder_id) {
                    self.backup_queue.push(folder_id);
                }
                if self.active_backup.is_some() {
                    return Task::none();
                }
                self.start_next_queued_backup()
            }
            TelegramDriveMsg::RunAllBackups => {
                for f in &self.backup_folders {
                    if f.enabled && !self.backup_queue.contains(&f.id) {
                        self.backup_queue.push(f.id.clone());
                    }
                }
                if self.active_backup.is_some() {
                    return Task::none();
                }
                self.start_next_queued_backup()
            }
            TelegramDriveMsg::BackupPollTick(generation) => {
                if generation != self.backup_poll_gen || self.active_backup.is_none() {
                    return Task::none();
                }
                if let Some(svc) = &self.service
                    && let Some(prog) = svc.latest_backup_progress()
                {
                    self.active_backup = Some(prog);
                }
                self.schedule_backup_poll(generation)
            }
            TelegramDriveMsg::BackupFinished(res) => {
                self.active_backup = None;
                self.backup_cancel = None;
                self.backup_poll_gen = self.backup_poll_gen.wrapping_add(1);
                match res {
                    Ok((summary, folders, catalog)) => {
                        self.backup_folders = folders;
                        self.catalog = catalog;
                        self.notice = Some(format!(
                            "Backup concluído: {} enviados, {} sem alteração ({} versões antigas limpas).",
                            summary.uploaded_files, summary.skipped_files, summary.pruned_versions
                        ));
                        self.error_banner = None;
                    }
                    Err(err) => {
                        self.error_banner = Some(err);
                    }
                }
                let next = self.start_next_queued_backup();
                Task::batch([next, self.queue_missing_thumbnails()])
            }
            TelegramDriveMsg::CancelActiveBackup => {
                if let Some(cancel) = self.backup_cancel.take() {
                    cancel.cancel();
                }
                self.backup_queue.clear();
                Task::none()
            }
            TelegramDriveMsg::BackupWatchTick(generation) => {
                if generation != self.backup_watch_gen || self.phase != TelegramPhase::Ready {
                    return Task::none();
                }
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        let dirty = service.take_backup_watcher_dirty().await;
                        (generation, dirty)
                    },
                    |(generation, dirty)| TelegramDriveMsg::BackupWatchChecked {
                        generation,
                        dirty,
                    },
                )
            }
            TelegramDriveMsg::BackupWatchChecked { generation, dirty } => {
                if generation != self.backup_watch_gen || self.phase != TelegramPhase::Ready {
                    return Task::none();
                }
                let next_tick = self.schedule_backup_watch(generation);
                if dirty && self.active_backup.is_none() && self.active_transfer.is_none() {
                    let run = self.update(TelegramDriveMsg::RunAllBackups, default_download_dir);
                    return Task::batch([next_tick, run]);
                }
                next_tick
            }
            TelegramDriveMsg::InspectEntryVersions {
                entry_id,
                entry_name,
            } => {
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        let versions = service
                            .list_versions_for_entry(&entry_id)
                            .await
                            .unwrap_or_default();
                        (entry_name, versions)
                    },
                    |(entry_name, versions)| TelegramDriveMsg::EntryVersionsLoaded {
                        entry_name,
                        versions,
                    },
                )
            }
            TelegramDriveMsg::EntryVersionsLoaded {
                entry_name,
                versions,
            } => {
                if versions.is_empty() {
                    self.notice = Some(format!(
                        "Sem versões anteriores salvas para \"{entry_name}\"."
                    ));
                } else {
                    self.version_history = Some((entry_name, versions));
                }
                Task::none()
            }
            TelegramDriveMsg::DownloadBackupVersion {
                entry_name,
                version,
            } => {
                let Some(service) = self.service.clone() else {
                    return Task::none();
                };
                let cancel = CancellationToken::new();
                self.transfer_cancel = Some(cancel.clone());
                self.active_transfer = Some(TelegramTransferProgress {
                    id: service.next_transfer_id(),
                    name: entry_name.clone(),
                    is_upload: false,
                    transferred_bytes: 0,
                    total_bytes: version.size_bytes,
                    speed_bps: 0.0,
                    segment_index: 0,
                    segment_total: version.segments.len().max(1),
                    flood_wait_secs: None,
                });
                let poll = self.start_progress_polling();
                let dest = default_download_dir;
                let name_cl = entry_name.clone();
                Task::batch([
                    poll,
                    Task::perform(
                        async move {
                            let res = service
                                .download_backup_version(&name_cl, &version, &dest, cancel)
                                .await
                                .map_err(format_tg_error);
                            (name_cl, false, res)
                        },
                        |(entry_name, open_after, result)| TelegramDriveMsg::EntryDownloaded {
                            entry_name,
                            open_after,
                            result,
                        },
                    ),
                ])
            }
            TelegramDriveMsg::DismissVersionHistory => {
                self.version_history = None;
                Task::none()
            }

            TelegramDriveMsg::ThumbnailLoaded { message_id, bytes } => {
                if let Some(data) = bytes {
                    self.thumbnails
                        .insert(message_id, image::Handle::from_bytes(data));
                }
                Task::none()
            }
        }
    }

    fn start_qr_polling(&mut self) -> Task<TelegramDriveMsg> {
        self.qr_generation = self.qr_generation.wrapping_add(1);
        let generation = self.qr_generation;
        self.update(TelegramDriveMsg::QrPollTick(generation), PathBuf::new())
    }

    fn schedule_next_qr_tick(&self, generation: u64, delay_secs: u64) -> Task<TelegramDriveMsg> {
        Task::perform(
            async move {
                tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                generation
            },
            TelegramDriveMsg::QrPollTick,
        )
    }

    fn enqueue_uploads(&mut self, paths: Vec<PathBuf>) -> Task<TelegramDriveMsg> {
        self.upload_queue.extend(paths);
        if self.active_transfer.is_some() {
            return Task::none();
        }
        self.start_next_queued_upload()
    }

    fn start_next_queued_upload(&mut self) -> Task<TelegramDriveMsg> {
        if self.upload_queue.is_empty() {
            return Task::none();
        }
        let next_path = self.upload_queue.remove(0);
        let Some(service) = self.service.clone() else {
            return Task::none();
        };
        let dest_folder = self.current_folder.clone();
        let file_name = next_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "arquivo".to_owned());
        let total_bytes = std::fs::metadata(&next_path).map(|m| m.len()).unwrap_or(0);
        let cancel = CancellationToken::new();
        self.transfer_cancel = Some(cancel.clone());
        self.active_transfer = Some(TelegramTransferProgress {
            id: service.next_transfer_id(),
            name: file_name,
            is_upload: true,
            transferred_bytes: 0,
            total_bytes,
            speed_bps: 0.0,
            segment_index: 0,
            segment_total: 1,
            flood_wait_secs: None,
        });
        self.sync_status = TelegramSyncStatus::Saving;
        let last_flush = *self
            .upload_batch_last_flush
            .get_or_insert_with(std::time::Instant::now);
        let is_last_in_queue = self.upload_queue.is_empty();
        // Portão duplo (padrão TeleDrive): salva o manifesto ao esvaziar a fila OU somente quando
        // acumular >= 20 arquivos E >= 30s desde o último salvamento sem cooldown ativo.
        let flushed_remote = is_last_in_queue
            || service.should_flush_batch_checkpoint(
                self.upload_batch_unsaved.saturating_add(1),
                last_flush.elapsed(),
            );
        // Respiro em lotes (padrão TeleDrive): 2s a cada 3 arquivos (ou 4,5s sob rate limit recente).
        let pace_before_ms = service.recommended_batch_pacing_ms(self.upload_batch_sent_in_run);
        let poll_task = self.start_progress_polling();

        Task::batch([
            poll_task,
            Task::perform(
                async move {
                    service
                        .upload_file_batched(
                            &next_path,
                            &dest_folder,
                            cancel,
                            None,
                            flushed_remote,
                            pace_before_ms,
                        )
                        .await
                        .map_err(format_tg_error)
                },
                move |result| TelegramDriveMsg::UploadFinished {
                    flushed_remote,
                    result,
                },
            ),
        ])
    }

    fn flush_unsaved_upload_batch_if_needed(&mut self) -> Task<TelegramDriveMsg> {
        if self.upload_batch_unsaved == 0 {
            return Task::none();
        }
        let Some(service) = self.service.clone() else {
            return Task::none();
        };
        // Se o canal está em cooldown longo de FLOOD_WAIT, não martela o Telegram imediatamente
        // (o snapshot já está persistido localmente em redb e será sincronizado após o cooldown).
        if service.is_channel_rate_limited() {
            return Task::none();
        }
        self.upload_batch_unsaved = 0;
        Task::perform(
            async move {
                service
                    .flush_pending_catalog(CancellationToken::new())
                    .await
                    .map_err(format_tg_error)
            },
            TelegramDriveMsg::CatalogUpdated,
        )
    }

    fn start_download(
        &mut self,
        entry_id: String,
        dest_dir: PathBuf,
        open_after: bool,
    ) -> Task<TelegramDriveMsg> {
        let Some(service) = self.service.clone() else {
            return Task::none();
        };
        let Some(entry) = self
            .catalog
            .entries
            .iter()
            .find(|e| e.id == entry_id)
            .cloned()
        else {
            return Task::none();
        };
        let cancel = CancellationToken::new();
        self.transfer_cancel = Some(cancel.clone());
        let seg_total = entry.segments.len().max(1);
        self.active_transfer = Some(TelegramTransferProgress {
            id: service.next_transfer_id(),
            name: entry.name.clone(),
            is_upload: false,
            transferred_bytes: 0,
            total_bytes: entry.size_bytes,
            speed_bps: 0.0,
            segment_index: 0,
            segment_total: seg_total,
            flood_wait_secs: None,
        });
        let poll_task = self.start_progress_polling();

        let entry_name = entry.name.clone();
        Task::batch([
            poll_task,
            Task::perform(
                async move {
                    let res = if open_after {
                        service
                            .download_entry_to_preview_cache(&entry_id, cancel, None)
                            .await
                    } else {
                        service
                            .download_entry_to_dir(&entry_id, &dest_dir, cancel, None)
                            .await
                    };
                    (entry_name, open_after, res.map_err(format_tg_error))
                },
                |(entry_name, open_after, result)| TelegramDriveMsg::EntryDownloaded {
                    entry_name,
                    open_after,
                    result,
                },
            ),
        ])
    }

    fn start_progress_polling(&mut self) -> Task<TelegramDriveMsg> {
        self.progress_poll_gen = self.progress_poll_gen.wrapping_add(1);
        self.schedule_progress_poll(self.progress_poll_gen)
    }

    fn schedule_progress_poll(&self, generation: u64) -> Task<TelegramDriveMsg> {
        Task::perform(
            async move {
                tokio::time::sleep(std::time::Duration::from_millis(120)).await;
                generation
            },
            TelegramDriveMsg::ProgressPollTick,
        )
    }

    fn start_remote_sync_polling(&mut self) -> Task<TelegramDriveMsg> {
        self.sync_generation = self.sync_generation.wrapping_add(1);
        self.schedule_remote_sync(self.sync_generation)
    }

    fn schedule_remote_sync(&self, generation: u64) -> Task<TelegramDriveMsg> {
        Task::perform(
            async move {
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                generation
            },
            TelegramDriveMsg::RemoteSyncTick,
        )
    }

    fn start_backup_watch_polling(&mut self) -> Task<TelegramDriveMsg> {
        self.backup_watch_gen = self.backup_watch_gen.wrapping_add(1);
        self.schedule_backup_watch(self.backup_watch_gen)
    }

    fn schedule_backup_watch(&self, generation: u64) -> Task<TelegramDriveMsg> {
        Task::perform(
            async move {
                tokio::time::sleep(std::time::Duration::from_secs(15)).await;
                generation
            },
            TelegramDriveMsg::BackupWatchTick,
        )
    }

    fn start_next_queued_backup(&mut self) -> Task<TelegramDriveMsg> {
        if self.backup_queue.is_empty() {
            return Task::none();
        }
        let folder_id = self.backup_queue.remove(0);
        let Some(service) = self.service.clone() else {
            return Task::none();
        };
        let folder_name = self
            .backup_folders
            .iter()
            .find(|f| f.id == folder_id)
            .map(|f| f.local_path.to_string_lossy().into_owned())
            .unwrap_or_else(|| folder_id.clone());
        let cancel = CancellationToken::new();
        self.backup_cancel = Some(cancel.clone());
        self.active_backup = Some(BackupRunProgress {
            folder_id: folder_id.clone(),
            folder_name,
            scanned_files: 0,
            uploaded_files: 0,
            skipped_files: 0,
            current_file: "Iniciando backup...".to_owned(),
        });
        self.backup_poll_gen = self.backup_poll_gen.wrapping_add(1);
        let poll = self.schedule_backup_poll(self.backup_poll_gen);
        Task::batch([
            poll,
            Task::perform(
                async move {
                    service
                        .run_backup_folder(&folder_id, cancel)
                        .await
                        .map_err(format_tg_error)
                },
                TelegramDriveMsg::BackupFinished,
            ),
        ])
    }

    fn schedule_backup_poll(&self, generation: u64) -> Task<TelegramDriveMsg> {
        Task::perform(
            async move {
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                generation
            },
            TelegramDriveMsg::BackupPollTick,
        )
    }

    fn queue_missing_thumbnails(&mut self) -> Task<TelegramDriveMsg> {
        if self.phase != TelegramPhase::Ready {
            return Task::none();
        }
        let Some(service) = self.service.clone() else {
            return Task::none();
        };
        let visible = self.visible_entries();
        let mut tasks = Vec::new();
        for entry in visible.into_iter().take(24) {
            if entry.is_folder() || entry.message_id <= 0 {
                continue;
            }
            if self.thumbnails.contains_key(&entry.message_id)
                || self.thumbnails_requested.contains(&entry.message_id)
            {
                continue;
            }
            self.thumbnails_requested.insert(entry.message_id);
            let svc = Arc::clone(&service);
            let msg_id = entry.message_id;
            tasks.push(Task::perform(
                async move {
                    let bytes = svc.get_or_fetch_thumbnail(msg_id).await.ok().flatten();
                    (msg_id, bytes)
                },
                |(message_id, bytes)| TelegramDriveMsg::ThumbnailLoaded { message_id, bytes },
            ));
        }
        Task::batch(tasks)
    }
}

fn format_tg_error(err: TelegramError) -> String {
    err.to_string()
}

/// Abre o seletor nativo de arquivos do SO sem adicionar bindings C/GTK extras.
fn pick_files_native_os() -> Vec<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = std::process::Command::new("zenity")
            .args(["--file-selection", "--multiple", "--separator=\n"])
            .output()
            && out.status.success()
        {
            return parse_lines_to_paths(&out.stdout);
        }
        if let Ok(out) = std::process::Command::new("kdialog")
            .args(["--getopenfilename", "--multiple", "--separate-output"])
            .output()
            && out.status.success()
        {
            return parse_lines_to_paths(&out.stdout);
        }
        Vec::new()
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let script = "Add-Type -AssemblyName System.Windows.Forms; \
            $d = New-Object System.Windows.Forms.OpenFileDialog; \
            $d.Multiselect = $true; \
            if ($d.ShowDialog() -eq 'OK') { $d.FileNames -join \"`n\" }";
        if let Ok(out) = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            && out.status.success()
        {
            return parse_lines_to_paths(&out.stdout);
        }
        Vec::new()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Vec::new()
    }
}

fn parse_lines_to_paths(stdout: &[u8]) -> Vec<PathBuf> {
    String::from_utf8_lossy(stdout)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .collect()
}

/// Abre o seletor nativo de pastas do SO (Linux/Windows) para adicionar pastas de backup automático.
fn pick_folder_native_os() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = std::process::Command::new("zenity")
            .args(["--file-selection", "--directory"])
            .output()
            && out.status.success()
        {
            let p = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
            if p.is_dir() {
                return Some(p);
            }
        }
        if let Ok(out) = std::process::Command::new("kdialog")
            .args(["--getexistingdirectory"])
            .output()
            && out.status.success()
        {
            let p = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
            if p.is_dir() {
                return Some(p);
            }
        }
        None
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let script = "Add-Type -AssemblyName System.Windows.Forms; \
            $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
            if ($d.ShowDialog() -eq 'OK') { $d.SelectedPath }";
        if let Ok(out) = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            && out.status.success()
        {
            let p = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
            if p.is_dir() {
                return Some(p);
            }
        }
        None
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        None
    }
}
