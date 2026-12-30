use std::path::{Path, PathBuf};

use fm_core::{
    AppConfig, VIRTUAL_P2P_CODE_PATH, VIRTUAL_P2P_HISTORY_PATH, VIRTUAL_P2P_LAN_PATH,
    VIRTUAL_P2P_SESSION_PATH,
};
use fm_p2p::{
    ActiveP2pSession, IncomingTransferRequest, LanPeerInfo, P2pCommand, P2pConfig, P2pEngineHandle,
    P2pEvent, P2pHistoryStatus, P2pManifestSummary, P2pNetworkStatus, P2pQrMatrix,
    P2pTransferRecord, P2pTransferSnapshot, spawn_p2p_engine,
};

/// Subseções da aba virtual `Rede & P2P` (`p2p://...`), no mesmo modelo do Telegram Drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum P2pSection {
    #[default]
    Lan,
    Code,
    Session,
    History,
}

impl P2pSection {
    pub fn virtual_path(self) -> PathBuf {
        match self {
            Self::Lan => PathBuf::from(VIRTUAL_P2P_LAN_PATH),
            Self::Code => PathBuf::from(VIRTUAL_P2P_CODE_PATH),
            Self::Session => PathBuf::from(VIRTUAL_P2P_SESSION_PATH),
            Self::History => PathBuf::from(VIRTUAL_P2P_HISTORY_PATH),
        }
    }

    pub fn from_virtual_path(path: &Path) -> Self {
        let s = path.to_string_lossy();
        if s.starts_with(VIRTUAL_P2P_CODE_PATH) {
            Self::Code
        } else if s.starts_with(VIRTUAL_P2P_SESSION_PATH) {
            Self::Session
        } else if s.starts_with(VIRTUAL_P2P_HISTORY_PATH) {
            Self::History
        } else {
            Self::Lan
        }
    }
}

/// Mensagens encapsuladas da aba virtual `Rede & P2P` (`Message::P2p`).
#[derive(Debug, Clone)]
pub enum P2pShareMsg {
    PollEvents,
    SelectSection(P2pSection),
    ToggleLanDiscoverable,
    ToggleInternetEnabled,
    ToggleSettingsPanel,
    DeviceNameChanged(String),
    RelayAddrChanged(String),
    SaveNetworkSettings,
    RemoveQueuedPath(usize),
    ClearQueue,
    StartCodeShare,
    CancelCodeShare,
    CopyShareCode,
    ReceiveCodeChanged(String),
    SaveDirInputChanged(String),
    ConnectWithCode,
    SendToLanPeer(String),
    OpenLanSession(String),
    RespondIncoming {
        request_id: u64,
        accept: bool,
    },
    SendQueuedInSession,
    CancelTransfer(u64),
    DisconnectSession,
    OpenSavedFolder {
        dir: PathBuf,
        highlight: Vec<PathBuf>,
    },
    OpenMountedShare(PathBuf),
    DismissBanner,
}

/// Estado completo da aba virtual `Rede & P2P` (`p2p://`).
pub struct P2pShareState {
    pub engine: Option<P2pEngineHandle>,
    pub local_peer_id: Option<String>,
    pub section: P2pSection,
    pub device_name: String,
    pub lan_discoverable: bool,
    pub internet_enabled: bool,
    pub relay_addr_input: String,
    pub settings_expanded: bool,
    pub network_status: P2pNetworkStatus,
    pub lan_peers: Vec<LanPeerInfo>,
    pub send_queue: Vec<PathBuf>,
    pub active_code: Option<(String, P2pQrMatrix, P2pManifestSummary)>,
    pub receive_code_input: String,
    pub save_dir: PathBuf,
    pub save_dir_input: String,
    pub connecting_status: Option<String>,
    pub incoming_request: Option<IncomingTransferRequest>,
    pub active_session: Option<ActiveP2pSession>,
    pub active_transfers: Vec<P2pTransferSnapshot>,
    pub history: Vec<P2pTransferRecord>,
    pub last_error: Option<String>,
    pub last_info: Option<String>,
}

impl Default for P2pShareState {
    fn default() -> Self {
        let default_dir = std::env::temp_dir();
        Self {
            engine: None,
            local_peer_id: None,
            section: P2pSection::Lan,
            device_name: fm_p2p::types::default_device_name(),
            lan_discoverable: true,
            internet_enabled: true,
            relay_addr_input: String::new(),
            settings_expanded: false,
            network_status: P2pNetworkStatus::default(),
            lan_peers: Vec::new(),
            send_queue: Vec::new(),
            active_code: None,
            receive_code_input: String::new(),
            save_dir_input: default_dir.to_string_lossy().into_owned(),
            save_dir: default_dir,
            connecting_status: None,
            incoming_request: None,
            active_session: None,
            active_transfers: Vec::new(),
            history: Vec::new(),
            last_error: None,
            last_info: None,
        }
    }
}

impl P2pShareState {
    /// Inicializa campos padrão a partir do `AppConfig` e da pasta de Downloads do usuário.
    pub fn init_from_config(&mut self, config: &AppConfig, default_save_dir: PathBuf) {
        self.device_name = config
            .p2p_device_name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(fm_p2p::types::default_device_name);
        self.lan_discoverable = config.p2p_lan_discoverable;
        self.internet_enabled = config.p2p_internet_enabled;
        self.relay_addr_input = config.p2p_relay_addr.clone().unwrap_or_default();
        self.save_dir_input = default_save_dir.to_string_lossy().into_owned();
        self.save_dir = default_save_dir;
    }

    /// Retorna `true` se o motor `libp2p + QUIC` estiver rodando em segundo plano.
    pub fn is_engine_running(&self) -> bool {
        self.engine.is_some()
    }

    /// Retorna `true` quando há atividade P2P relevante para mostrar a pill no rodapé ao trocar de aba.
    pub fn has_background_activity(&self) -> bool {
        !self.active_transfers.is_empty()
            || self.incoming_request.is_some()
            || self.active_session.is_some()
            || self.active_code.is_some()
    }

    /// Garante que o motor QUIC/libp2p foi iniciado sob demanda.
    pub fn ensure_started(&mut self) {
        if self.engine.is_some() {
            return;
        }
        let cfg = self.current_engine_config();
        match spawn_p2p_engine(cfg) {
            Ok(handle) => {
                self.engine = Some(handle);
                self.last_error = None;
            }
            Err(err) => {
                self.last_error = Some(err.to_string());
            }
        }
    }

    /// Encerra o motor QUIC quando nenhuma aba `p2p://` está aberta e não há atividade pendente.
    pub fn shutdown_if_idle(&mut self) {
        if !self.has_background_activity()
            && let Some(engine) = self.engine.take()
        {
            engine.send(P2pCommand::Shutdown);
            self.lan_peers.clear();
            self.connecting_status = None;
            self.network_status = P2pNetworkStatus::default();
        }
    }

    pub fn current_engine_config(&self) -> P2pConfig {
        P2pConfig {
            device_name: self.device_name.trim().to_owned(),
            lan_discoverable: self.lan_discoverable,
            internet_enabled: self.internet_enabled,
            relay_addr: {
                let r = self.relay_addr_input.trim();
                if r.is_empty() {
                    None
                } else {
                    Some(r.to_owned())
                }
            },
            default_save_dir: self.save_dir.clone(),
        }
    }

    pub fn send_cmd(&self, cmd: P2pCommand) {
        if let Some(engine) = &self.engine {
            engine.send(cmd);
        }
    }

    pub fn sync_from_virtual_path(&mut self, path: &Path) {
        self.section = P2pSection::from_virtual_path(path);
    }

    pub fn current_virtual_path(&self) -> PathBuf {
        self.section.virtual_path()
    }

    /// Adiciona arquivos/pastas locais à fila de envio sem duplicar caminhos.
    pub fn enqueue_paths(&mut self, paths: Vec<PathBuf>) -> usize {
        let mut added = 0usize;
        for p in paths {
            if fm_core::is_inside_vault_path(&p) || fm_core::is_vault_root_dir(&p) {
                self.last_error = Some(
                    "Por segurança, arquivos dentro de cofres .vault não podem ser enviados diretamente via P2P."
                        .to_owned(),
                );
                continue;
            }
            if !self.send_queue.contains(&p) {
                self.send_queue.push(p);
                added += 1;
            }
        }
        added
    }

    /// Drena todos os eventos pendentes do motor `fm-p2p` sem bloquear a thread da UI.
    /// Retorna eventuais lotes recebidos com sucesso `(save_dir, saved_paths)` para auto-scroll/reload.
    pub fn drain_events(&mut self) -> Vec<(PathBuf, Vec<PathBuf>)> {
        let mut completed_receives = Vec::new();
        let mut batch = Vec::new();
        if let Some(engine) = self.engine.as_mut() {
            while let Ok(ev) = engine.event_rx.try_recv() {
                batch.push(ev);
            }
        }

        for ev in batch {
            match ev {
                P2pEvent::Started {
                    peer_id,
                    device_name,
                    listen_addrs,
                } => {
                    self.local_peer_id = Some(peer_id);
                    self.device_name = device_name;
                    self.network_status.listen_addrs = listen_addrs;
                }
                P2pEvent::LanPeersUpdated(peers) => {
                    self.lan_peers = peers;
                }
                P2pEvent::NetworkStatus(status) => {
                    self.network_status = status;
                }
                P2pEvent::CodeReady { code, qr, summary } => {
                    self.active_code = Some((code, qr, summary));
                    self.connecting_status = None;
                    self.last_error = None;
                    self.section = P2pSection::Code;
                }
                P2pEvent::CodeCleared => {
                    self.active_code = None;
                }
                P2pEvent::Connecting { message } => {
                    self.connecting_status = Some(message);
                    self.last_error = None;
                }
                P2pEvent::IncomingRequest(req) => {
                    self.connecting_status = None;
                    self.incoming_request = Some(req);
                }
                P2pEvent::SessionEstablished(session) => {
                    self.connecting_status = None;
                    self.incoming_request = None;
                    self.active_session = Some(session);
                    self.section = P2pSection::Session;
                    self.last_error = None;
                }
                P2pEvent::SessionClosed { reason } => {
                    self.active_session = None;
                    self.active_transfers.clear();
                    self.last_info = Some(reason);
                }
                P2pEvent::TransferProgress(snap) => {
                    if let Some(existing) = self
                        .active_transfers
                        .iter_mut()
                        .find(|t| t.transfer_id == snap.transfer_id)
                    {
                        *existing = snap;
                    } else {
                        self.active_transfers.push(snap);
                    }
                }
                P2pEvent::TransferCompleted(rec) => {
                    self.active_transfers
                        .retain(|t| t.transfer_id != rec.transfer_id);
                    if rec.status == P2pHistoryStatus::Completed
                        && rec.direction == fm_p2p::P2pDirection::Receive
                        && let Some(dir) = &rec.save_dir
                    {
                        completed_receives.push((dir.clone(), rec.saved_paths.clone()));
                        self.last_info = Some(format!(
                            "Recebido de {}: {} ({})",
                            rec.peer_name,
                            rec.title,
                            fm_core::format_bytes(rec.total_bytes)
                        ));
                    } else if rec.status == P2pHistoryStatus::Completed {
                        self.send_queue.clear();
                        self.last_info = Some(format!(
                            "Enviado para {}: {} ({})",
                            rec.peer_name,
                            rec.title,
                            fm_core::format_bytes(rec.total_bytes)
                        ));
                    } else if let Some(err) = &rec.error_message {
                        self.last_error = Some(err.clone());
                    }
                    self.history.insert(0, rec);
                    if self.history.len() > 50 {
                        self.history.truncate(50);
                    }
                }
                P2pEvent::Error(err) => {
                    self.connecting_status = None;
                    self.last_error = Some(err);
                }
            }
        }

        completed_receives
    }
}
