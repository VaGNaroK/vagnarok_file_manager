//! Motor P2P 100% Rust via QUIC (`rust-libp2p` + `libp2p-quic`) do Vagnarok File Manager.
//!
//! Suporta descoberta automática em rede local (`mDNS`), transferência criptografada
//! ponta-a-ponta com autenticação PAKE (`spake2`) por código curto, traversal de NAT
//! na Internet (`AutoNAT`, `DCUtR` Hole Punching, `Circuit Relay v2`, `Kademlia DHT`
//! e `Rendezvous`) e sessões bidirecionais de envio/recebimento de arquivos e pastas.

pub mod code;
pub mod protocol;
pub mod swarm;
pub mod transfer;
pub mod types;

pub use code::{
    PairingCodeError, ParsedPairingCode, derive_pake_password, derive_slot_hash,
    generate_pairing_code, normalize_pairing_code, parse_pairing_code, qr_matrix_for_code,
    rendezvous_namespace_for_slot,
};
pub use swarm::{P2pEngineHandle, P2pError, spawn_p2p_engine};
pub use transfer::{
    PreparedSendFile, collect_send_items, open_shared_read, sanitize_p2p_rel_path,
    unique_destination_path,
};
pub use types::{
    ActiveP2pSession, IncomingTransferRequest, LanPeerInfo, NatStatusKind, P2pCommand, P2pConfig,
    P2pConnectionRoute, P2pDirection, P2pEvent, P2pHistoryStatus, P2pManifestSummary,
    P2pNetworkStatus, P2pQrMatrix, P2pTransferRecord, P2pTransferSnapshot,
};
