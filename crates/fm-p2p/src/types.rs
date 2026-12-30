use std::path::PathBuf;

use compact_str::CompactString;
use serde::{Deserialize, Serialize};

/// Configuração em tempo de execução do motor P2P QUIC.
#[derive(Debug, Clone)]
pub struct P2pConfig {
    pub device_name: String,
    pub lan_discoverable: bool,
    pub internet_enabled: bool,
    pub relay_addr: Option<String>,
    pub default_save_dir: PathBuf,
}

impl Default for P2pConfig {
    fn default() -> Self {
        Self {
            device_name: default_device_name(),
            lan_discoverable: true,
            internet_enabled: true,
            relay_addr: None,
            default_save_dir: std::env::temp_dir(),
        }
    }
}

/// Nome amigável padrão da máquina local para identificação na LAN e sessões P2P.
pub fn default_device_name() -> String {
    let host = std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            #[cfg(target_os = "linux")]
            {
                std::fs::read_to_string("/etc/hostname")
                    .ok()
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
            }
            #[cfg(not(target_os = "linux"))]
            {
                None
            }
        })
        .unwrap_or_else(|| "Vagnarok-PC".to_owned());
    let clean: String = host
        .chars()
        .filter(|c| !c.is_control() && *c != '|')
        .take(40)
        .collect();
    if clean.is_empty() {
        "Vagnarok-PC".to_owned()
    } else {
        clean
    }
}

/// Rótulo curto do sistema operacional atual anunciado via `identify`.
pub fn current_os_label() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "Windows"
    }
    #[cfg(target_os = "linux")]
    {
        "Linux"
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        std::env::consts::OS
    }
}

/// Rota ativa da conexão QUIC com o peer remoto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum P2pConnectionRoute {
    DirectLan,
    DirectInternet,
    RelayedE2ee,
}

/// Classificação simplificada de NAT detectada pelo `AutoNAT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NatStatusKind {
    #[default]
    Unknown,
    Public,
    Private,
}

/// Status geral da camada de rede do motor P2P.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct P2pNetworkStatus {
    pub lan_ready: bool,
    pub internet_ready: bool,
    pub nat_status: NatStatusKind,
    pub relay_connected: bool,
    pub listen_addrs: Vec<String>,
}

/// Dispositivo descoberto na rede local via `libp2p-mdns`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanPeerInfo {
    pub peer_id: String,
    pub device_name: CompactString,
    pub os_label: CompactString,
    pub address_hint: CompactString,
    pub is_vagnarok: bool,
}

/// Resumo de um manifesto de arquivos/pastas ofertado para transferência.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct P2pManifestSummary {
    pub file_count: usize,
    pub folder_count: usize,
    pub total_bytes: u64,
    pub preview_names: Vec<String>,
}

/// Solicitação recebida aguardando confirmação explícita do usuário antes de gravar bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingTransferRequest {
    pub request_id: u64,
    pub peer_id: String,
    pub sender_device: CompactString,
    pub sender_os: CompactString,
    pub route: P2pConnectionRoute,
    pub summary: P2pManifestSummary,
    pub suggested_save_dir: PathBuf,
    pub is_session_only: bool,
}

/// Sessão P2P ativa (bidirecional) pareada com outro dispositivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveP2pSession {
    pub peer_id: String,
    pub device_name: CompactString,
    pub os_label: CompactString,
    pub route: P2pConnectionRoute,
    pub paired_via_code: bool,
}

/// Direção de uma transferência P2P.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum P2pDirection {
    Send,
    Receive,
}

/// Snapshot ao vivo de progresso de uma transferência em andamento.
#[derive(Debug, Clone, PartialEq)]
pub struct P2pTransferSnapshot {
    pub transfer_id: u64,
    pub direction: P2pDirection,
    pub peer_name: CompactString,
    pub route: P2pConnectionRoute,
    pub current_file: String,
    pub files_done: usize,
    pub files_total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub speed_bytes_per_sec: f64,
    pub eta_secs: Option<u64>,
}

impl P2pTransferSnapshot {
    /// Fração concluída `[0.0, 1.0]`.
    pub fn progress_fraction(&self) -> f32 {
        if self.bytes_total == 0 {
            if self.files_total == 0 {
                0.0
            } else {
                (self.files_done as f32 / self.files_total as f32).clamp(0.0, 1.0)
            }
        } else {
            (self.bytes_done as f64 / self.bytes_total as f64).clamp(0.0, 1.0) as f32
        }
    }
}

/// Estado final de um registro no histórico da sessão P2P.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum P2pHistoryStatus {
    Completed,
    Cancelled,
    Rejected,
    Failed,
}

/// Registro concluído/finalizado de envio ou recebimento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P2pTransferRecord {
    pub transfer_id: u64,
    pub direction: P2pDirection,
    pub peer_name: CompactString,
    pub route: P2pConnectionRoute,
    pub title: String,
    pub file_count: usize,
    pub total_bytes: u64,
    pub status: P2pHistoryStatus,
    pub error_message: Option<String>,
    pub save_dir: Option<PathBuf>,
    pub saved_paths: Vec<PathBuf>,
    pub timestamp_label: CompactString,
}

/// Matriz booleana de QR Code para renderização vetorial nítida na UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P2pQrMatrix {
    pub side: usize,
    pub modules: Vec<bool>,
}

/// Comandos enviados pela UI (`fm-app`) ao motor assíncrono `fm-p2p`.
#[derive(Debug, Clone)]
pub enum P2pCommand {
    UpdateConfig(P2pConfig),
    SetLanDiscoverable(bool),
    /// Gera um novo código curto e anuncia a oferta (arquivos opcionais — se vazio, apenas abre sessão bidirecional).
    StartCodeShare {
        files: Vec<PathBuf>,
        /// Se informado, reutiliza um código específico (usado em testes determinísticos).
        forced_code: Option<String>,
    },
    /// Cancela o código pendente antes de alguém se conectar.
    CancelCodeShare,
    /// Conecta a um remetente (LAN ou Internet) usando o código curto.
    ConnectWithCode {
        code: String,
        save_dir: PathBuf,
    },
    /// Conecta diretamente a um peer descoberto via mDNS na LAN (envio 1-clique ou sessão bidirecional).
    ConnectLanPeer {
        peer_id: String,
        files: Vec<PathBuf>,
    },
    /// Conecta diretamente a um Multiaddr QUIC (útil para testes e conexões diretas por IP).
    DialDirectAddr {
        addr: String,
        code: Option<String>,
        save_dir: PathBuf,
    },
    /// Envia arquivos/pastas adicionais na sessão bidirecional já pareada.
    SendFilesInSession {
        files: Vec<PathBuf>,
    },
    /// Responde a uma solicitação de transferência/sessão recebida.
    RespondIncoming {
        request_id: u64,
        accept: bool,
        save_dir: PathBuf,
    },
    /// Cancela uma transferência ativa pelo `transfer_id`.
    CancelTransfer {
        transfer_id: u64,
    },
    /// Encerra a sessão bidirecional ativa.
    DisconnectSession,
    /// Encerra completamente o `Swarm` quando a aba `p2p://` é fechada e não há transferências.
    Shutdown,
}

/// Eventos assíncronos emitidos pelo motor `fm-p2p` para a UI (`fm-app`).
#[derive(Debug, Clone)]
pub enum P2pEvent {
    Started {
        peer_id: String,
        device_name: String,
        listen_addrs: Vec<String>,
    },
    LanPeersUpdated(Vec<LanPeerInfo>),
    NetworkStatus(P2pNetworkStatus),
    CodeReady {
        code: String,
        qr: P2pQrMatrix,
        summary: P2pManifestSummary,
    },
    CodeCleared,
    Connecting {
        message: String,
    },
    IncomingRequest(IncomingTransferRequest),
    SessionEstablished(ActiveP2pSession),
    SessionClosed {
        reason: String,
    },
    TransferProgress(P2pTransferSnapshot),
    TransferCompleted(P2pTransferRecord),
    Error(String),
}
