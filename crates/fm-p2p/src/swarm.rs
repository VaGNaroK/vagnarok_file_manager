use std::collections::HashMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Local;
use compact_str::CompactString;
use futures_util::StreamExt;
use futures_util::io::AsyncWriteExt as _;
use libp2p::{
    Multiaddr, PeerId, Stream, autonat, dcutr, identify, kad, mdns,
    multiaddr::Protocol,
    noise, ping, rendezvous,
    swarm::{SwarmEvent, behaviour::toggle::Toggle},
    yamux,
};
use thiserror::Error;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::code::{
    ParsedPairingCode, generate_pairing_code, parse_pairing_code, qr_matrix_for_code,
};
use crate::protocol::{
    CHUNK_SIZE_BYTES, ControlMessage, DataFrameKind, FileEndMeta, FileStartMeta,
    P2P_STREAM_PROTOCOL, StreamOpening, WireManifestItem, compute_confirm_mac,
    decode_agent_version, derive_session_token, encode_agent_version, hex_decode, hex_encode,
    read_json_frame, read_raw_frame, start_spake2, write_batch_done, write_chunk_frame,
    write_json_frame,
};
use crate::transfer::{
    PreparedSendFile, TempPartGuard, collect_send_items, open_shared_read, partial_receive_path,
    sanitize_p2p_rel_path, unique_destination_path,
};
use crate::types::{
    ActiveP2pSession, IncomingTransferRequest, LanPeerInfo, NatStatusKind, P2pCommand, P2pConfig,
    P2pConnectionRoute, P2pDirection, P2pEvent, P2pHistoryStatus, P2pManifestSummary,
    P2pNetworkStatus, P2pTransferRecord, P2pTransferSnapshot, current_os_label,
};

/// Erros de inicialização do motor P2P QUIC.
#[derive(Debug, Error)]
pub enum P2pError {
    #[error("falha ao inicializar transporte QUIC/libp2p: {0}")]
    SwarmInit(String),
}

/// Handle leve mantido pela camada de UI para enviar comandos e receber eventos do motor P2P.
pub struct P2pEngineHandle {
    pub cmd_tx: mpsc::UnboundedSender<P2pCommand>,
    pub event_rx: mpsc::UnboundedReceiver<P2pEvent>,
}

impl P2pEngineHandle {
    pub fn send(&self, cmd: P2pCommand) {
        let _ = self.cmd_tx.send(cmd);
    }
}

#[allow(unreachable_code)]
mod behaviour {
    use libp2p::{
        autonat, dcutr, identify, kad, mdns, ping, relay, rendezvous,
        swarm::{NetworkBehaviour, behaviour::toggle::Toggle},
    };

    #[derive(NetworkBehaviour)]
    pub(super) struct VagnarokP2pBehaviour {
        pub(super) mdns: Toggle<mdns::tokio::Behaviour>,
        pub(super) identify: identify::Behaviour,
        pub(super) ping: ping::Behaviour,
        pub(super) autonat: autonat::Behaviour,
        pub(super) relay: relay::client::Behaviour,
        pub(super) dcutr: dcutr::Behaviour,
        pub(super) kad: kad::Behaviour<kad::store::MemoryStore>,
        pub(super) rendezvous: rendezvous::client::Behaviour,
        pub(super) stream: libp2p_stream::Behaviour,
    }
}

use behaviour::{VagnarokP2pBehaviour, VagnarokP2pBehaviourEvent};

#[derive(Debug, Clone)]
struct PendingCodeOffer {
    parsed: ParsedPairingCode,
    files: Vec<PreparedSendFile>,
    summary: P2pManifestSummary,
}

#[derive(Debug, Clone)]
struct PendingCodeLookup {
    parsed: ParsedPairingCode,
    save_dir: PathBuf,
    in_flight: bool,
}

#[derive(Debug, Clone)]
struct ActiveSessionInternal {
    peer_id: PeerId,
    device_name: String,
    os_label: String,
    route: P2pConnectionRoute,
    session_token: String,
    paired_via_code: bool,
}

impl ActiveSessionInternal {
    fn to_public(&self) -> ActiveP2pSession {
        ActiveP2pSession {
            peer_id: self.peer_id.to_string(),
            device_name: CompactString::from(self.device_name.as_str()),
            os_label: CompactString::from(self.os_label.as_str()),
            route: self.route,
            paired_via_code: self.paired_via_code,
        }
    }
}

#[derive(Debug, Clone)]
struct LanPeerRecord {
    peer_id: PeerId,
    addrs: Vec<Multiaddr>,
    device_name: Option<String>,
    os_label: Option<String>,
    is_vagnarok: bool,
}

struct SharedEngineState {
    device_name: String,
    os_label: String,
    default_save_dir: PathBuf,
    pending_code: Option<PendingCodeOffer>,
    pending_lookup: Option<PendingCodeLookup>,
    active_session: Option<ActiveSessionInternal>,
    pending_incoming: HashMap<u64, oneshot::Sender<(bool, PathBuf)>>,
    active_cancels: HashMap<u64, CancellationToken>,
    peer_routes: HashMap<PeerId, P2pConnectionRoute>,
    next_request_id: u64,
    next_transfer_id: u64,
}

impl SharedEngineState {
    fn new(config: &P2pConfig) -> Self {
        Self {
            device_name: config.device_name.clone(),
            os_label: current_os_label().to_owned(),
            default_save_dir: config.default_save_dir.clone(),
            pending_code: None,
            pending_lookup: None,
            active_session: None,
            pending_incoming: HashMap::new(),
            active_cancels: HashMap::new(),
            peer_routes: HashMap::new(),
            next_request_id: 1,
            next_transfer_id: 1,
        }
    }

    fn alloc_request_id(&mut self) -> u64 {
        let id = self.next_request_id;
        self.next_request_id = self.next_request_id.wrapping_add(1).max(1);
        id
    }

    fn alloc_transfer_id(&mut self) -> u64 {
        let id = self.next_transfer_id;
        self.next_transfer_id = self.next_transfer_id.wrapping_add(1).max(1);
        id
    }
}

/// Inicia o motor `libp2p + QUIC` em uma task `tokio` dedicada sob demanda.
pub fn spawn_p2p_engine(config: P2pConfig) -> Result<P2pEngineHandle, P2pError> {
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (event_tx, event_rx) = mpsc::unbounded_channel();

    let agent_version = encode_agent_version(&config.device_name, current_os_label());
    let lan_discoverable = config.lan_discoverable;

    let swarm = libp2p::SwarmBuilder::with_new_identity()
        .with_tokio()
        .with_quic()
        .with_dns()
        .map_err(|e| P2pError::SwarmInit(e.to_string()))?
        .with_relay_client(noise::Config::new, yamux::Config::default)
        .map_err(|e| P2pError::SwarmInit(e.to_string()))?
        .with_behaviour(|key, relay_client| {
            let local_peer_id = key.public().to_peer_id();
            let mdns_behaviour = if lan_discoverable {
                mdns::tokio::Behaviour::new(mdns::Config::default(), local_peer_id).ok()
            } else {
                None
            };
            let identify = identify::Behaviour::new(
                identify::Config::new("/vagnarok/id/1.0.0".to_owned(), key.public())
                    .with_agent_version(agent_version),
            );
            let ping = ping::Behaviour::new(ping::Config::new());
            let autonat = autonat::Behaviour::new(local_peer_id, autonat::Config::default());
            let dcutr = dcutr::Behaviour::new(local_peer_id);
            let store = kad::store::MemoryStore::new(local_peer_id);
            let mut kad_cfg = kad::Config::new(libp2p::StreamProtocol::new("/vagnarok/kad/1.0.0"));
            kad_cfg.set_query_timeout(Duration::from_secs(20));
            let kad = kad::Behaviour::with_config(local_peer_id, store, kad_cfg);
            let rendezvous = rendezvous::client::Behaviour::new(key.clone());
            let stream = libp2p_stream::Behaviour::new();

            VagnarokP2pBehaviour {
                mdns: Toggle::from(mdns_behaviour),
                identify,
                ping,
                autonat,
                relay: relay_client,
                dcutr,
                kad,
                rendezvous,
                stream,
            }
        })
        .unwrap_or_else(|e| match e {})
        .with_swarm_config(|cfg| cfg.with_idle_connection_timeout(Duration::from_secs(120)))
        .build();

    tokio::spawn(run_swarm_loop(swarm, config, cmd_rx, event_tx));

    Ok(P2pEngineHandle { cmd_tx, event_rx })
}

async fn run_swarm_loop(
    mut swarm: libp2p::Swarm<VagnarokP2pBehaviour>,
    mut config: P2pConfig,
    mut cmd_rx: mpsc::UnboundedReceiver<P2pCommand>,
    event_tx: mpsc::UnboundedSender<P2pEvent>,
) {
    let local_peer_id = *swarm.local_peer_id();
    let shared = Arc::new(Mutex::new(SharedEngineState::new(&config)));

    let mut control = swarm.behaviour().stream.new_control();
    let incoming_streams = match control.accept(P2P_STREAM_PROTOCOL) {
        Ok(s) => s,
        Err(e) => {
            let _ = event_tx.send(P2pEvent::Error(format!(
                "falha ao registrar protocolo P2P QUIC: {e}"
            )));
            return;
        }
    };

    // Task dedicada para aceitar streams recebidos sem bloquear o event loop do Swarm.
    {
        let shared_in = Arc::clone(&shared);
        let tx_in = event_tx.clone();
        let mut incoming = incoming_streams;
        tokio::spawn(async move {
            while let Some((peer_id, stream)) = incoming.next().await {
                let shared_task = Arc::clone(&shared_in);
                let tx_task = tx_in.clone();
                tokio::spawn(async move {
                    handle_inbound_stream(peer_id, stream, shared_task, tx_task).await;
                });
            }
        });
    }

    // Escuta em porta UDP efêmera QUIC IPv4 (e IPv6 best-effort).
    if let Err(e) = swarm.listen_on("/ip4/0.0.0.0/udp/0/quic-v1".parse().expect("valid v4")) {
        let _ = event_tx.send(P2pEvent::Error(format!(
            "não foi possível abrir socket QUIC UDP: {e}"
        )));
    }
    let _ = swarm.listen_on("/ip6/::/udp/0/quic-v1".parse().expect("valid v6"));

    let mut lan_peers: HashMap<PeerId, LanPeerRecord> = HashMap::new();
    let mut net_status = P2pNetworkStatus {
        lan_ready: config.lan_discoverable,
        internet_ready: config.internet_enabled,
        nat_status: NatStatusKind::Unknown,
        relay_connected: false,
        listen_addrs: Vec::new(),
    };
    let mut configured_relay_peer: Option<PeerId> = None;

    // Conecta ao Relay/Rendezvous configurável se informado.
    if config.internet_enabled
        && let Some(ref relay_str) = config.relay_addr
    {
        configured_relay_peer = dial_relay_addr(&mut swarm, relay_str, &event_tx);
    }

    let _ = event_tx.send(P2pEvent::Started {
        peer_id: local_peer_id.to_string(),
        device_name: config.device_name.clone(),
        listen_addrs: Vec::new(),
    });
    let _ = event_tx.send(P2pEvent::NetworkStatus(net_status.clone()));

    loop {
        tokio::select! {
            cmd_opt = cmd_rx.recv() => {
                let Some(cmd) = cmd_opt else {
                    break;
                };
                match cmd {
                    P2pCommand::Shutdown => break,
                    P2pCommand::UpdateConfig(new_cfg) => {
                        let relay_changed = new_cfg.relay_addr != config.relay_addr
                            || new_cfg.internet_enabled != config.internet_enabled;
                        config = new_cfg;
                        if let Ok(mut st) = shared.lock() {
                            st.device_name = config.device_name.clone();
                            st.default_save_dir = config.default_save_dir.clone();
                        }
                        net_status.lan_ready = config.lan_discoverable;
                        net_status.internet_ready = config.internet_enabled;
                        if relay_changed {
                            configured_relay_peer = None;
                            net_status.relay_connected = false;
                            if config.internet_enabled
                                && let Some(ref relay_str) = config.relay_addr
                            {
                                configured_relay_peer = dial_relay_addr(&mut swarm, relay_str, &event_tx);
                            }
                        }
                        let _ = event_tx.send(P2pEvent::NetworkStatus(net_status.clone()));
                    }
                    P2pCommand::SetLanDiscoverable(enabled) => {
                        config.lan_discoverable = enabled;
                        if enabled {
                            if !swarm.behaviour().mdns.is_enabled() {
                                let new_mdns = mdns::tokio::Behaviour::new(mdns::Config::default(), local_peer_id).ok();
                                swarm.behaviour_mut().mdns = Toggle::from(new_mdns);
                            }
                        } else {
                            swarm.behaviour_mut().mdns = Toggle::from(None);
                            lan_peers.clear();
                            let _ = event_tx.send(P2pEvent::LanPeersUpdated(Vec::new()));
                        }
                        net_status.lan_ready = enabled;
                        let _ = event_tx.send(P2pEvent::NetworkStatus(net_status.clone()));
                    }
                    P2pCommand::StartCodeShare { files, forced_code } => {
                        match collect_send_items(&files) {
                            Ok((prepared, summary)) => {
                                let raw_code = forced_code.unwrap_or_else(generate_pairing_code);
                                match parse_pairing_code(&raw_code) {
                                    Ok(parsed) => {
                                        let qr = qr_matrix_for_code(&parsed.normalized);
                                        let ns = parsed.rendezvous_namespace.clone();
                                        let slot_key = kad::RecordKey::new(&parsed.slot_hash);
                                        if let Ok(mut st) = shared.lock() {
                                            st.pending_code = Some(PendingCodeOffer {
                                                parsed: parsed.clone(),
                                                files: prepared,
                                                summary: summary.clone(),
                                            });
                                        }
                                        // Anuncia no Rendezvous (se relay conectado) e Kademlia DHT.
                                        if config.internet_enabled {
                                            let _ = swarm.behaviour_mut().kad.start_providing(slot_key);
                                            if let Some(relay_peer) = configured_relay_peer
                                                && let Ok(namespace) = rendezvous::Namespace::new(ns)
                                            {
                                                let _ = swarm.behaviour_mut().rendezvous.register(
                                                    namespace,
                                                    relay_peer,
                                                    Some(3600),
                                                );
                                            }
                                        }
                                        let _ = event_tx.send(P2pEvent::CodeReady {
                                            code: parsed.normalized,
                                            qr,
                                            summary,
                                        });
                                    }
                                    Err(err) => {
                                        let _ = event_tx.send(P2pEvent::Error(err.to_string()));
                                    }
                                }
                            }
                            Err(err) => {
                                let _ = event_tx.send(P2pEvent::Error(err));
                            }
                        }
                    }
                    P2pCommand::CancelCodeShare => {
                        if let Ok(mut st) = shared.lock() {
                            st.pending_code = None;
                        }
                        let _ = event_tx.send(P2pEvent::CodeCleared);
                    }
                    P2pCommand::ConnectWithCode { code, save_dir } => {
                        match parse_pairing_code(&code) {
                            Ok(parsed) => {
                                let _ = event_tx.send(P2pEvent::Connecting {
                                    message: format!("Procurando código {} na rede local e Internet…", parsed.normalized),
                                });
                                if let Ok(mut st) = shared.lock() {
                                    st.pending_lookup = Some(PendingCodeLookup {
                                        parsed: parsed.clone(),
                                        save_dir: save_dir.clone(),
                                        in_flight: false,
                                    });
                                }

                                // 1) Busca rápida na LAN: sonda todos os peers mDNS descobertos em paralelo.
                                let lan_candidates: Vec<PeerId> = lan_peers.keys().copied().collect();
                                if !lan_candidates.is_empty() {
                                    for peer_id in lan_candidates {
                                        if let Some(rec) = lan_peers.get(&peer_id) {
                                            for addr in &rec.addrs {
                                                let _ = swarm.dial(addr.clone());
                                            }
                                        }
                                        let ctl = control.clone();
                                        let shared_c = Arc::clone(&shared);
                                        let tx_c = event_tx.clone();
                                        let parsed_c = parsed.clone();
                                        let save_c = save_dir.clone();
                                        tokio::spawn(async move {
                                            probe_and_pair_with_code(
                                                peer_id,
                                                ctl,
                                                shared_c,
                                                tx_c,
                                                parsed_c,
                                                save_c,
                                            )
                                            .await;
                                        });
                                    }
                                }

                                // 2) Busca pela Internet: Rendezvous (instantâneo) + Kademlia DHT.
                                if config.internet_enabled {
                                    let slot_key = kad::RecordKey::new(&parsed.slot_hash);
                                    swarm.behaviour_mut().kad.get_providers(slot_key);
                                    if let Some(relay_peer) = configured_relay_peer
                                        && let Ok(ns) = rendezvous::Namespace::new(parsed.rendezvous_namespace.clone())
                                    {
                                        swarm.behaviour_mut().rendezvous.discover(
                                            Some(ns),
                                            None,
                                            Some(16),
                                            relay_peer,
                                        );
                                    }
                                }
                            }
                            Err(err) => {
                                let _ = event_tx.send(P2pEvent::Error(err.to_string()));
                            }
                        }
                    }
                    P2pCommand::DialDirectAddr { addr, code, save_dir } => {
                        match addr.parse::<Multiaddr>() {
                            Ok(ma) => {
                                let target_peer = extract_peer_id(&ma);
                                if let Some(ref raw_code) = code {
                                    match parse_pairing_code(raw_code) {
                                        Ok(parsed) => {
                                            if let Ok(mut st) = shared.lock() {
                                                st.pending_lookup = Some(PendingCodeLookup {
                                                    parsed: parsed.clone(),
                                                    save_dir: save_dir.clone(),
                                                    in_flight: false,
                                                });
                                            }
                                            if let Err(e) = swarm.dial(ma.clone()) {
                                                let _ = event_tx.send(P2pEvent::Error(format!("falha ao conectar: {e}")));
                                            } else if let Some(peer_id) = target_peer {
                                                let ctl = control.clone();
                                                let shared_c = Arc::clone(&shared);
                                                let tx_c = event_tx.clone();
                                                tokio::spawn(async move {
                                                    tokio::time::sleep(Duration::from_millis(80)).await;
                                                    probe_and_pair_with_code(
                                                        peer_id,
                                                        ctl,
                                                        shared_c,
                                                        tx_c,
                                                        parsed,
                                                        save_dir,
                                                    )
                                                    .await;
                                                });
                                            }
                                        }
                                        Err(err) => {
                                            let _ = event_tx.send(P2pEvent::Error(err.to_string()));
                                        }
                                    }
                                } else if let Err(e) = swarm.dial(ma) {
                                    let _ = event_tx.send(P2pEvent::Error(format!("falha ao conectar: {e}")));
                                }
                            }
                            Err(e) => {
                                let _ = event_tx.send(P2pEvent::Error(format!("endereço Multiaddr inválido: {e}")));
                            }
                        }
                    }
                    P2pCommand::ConnectLanPeer { peer_id, files } => {
                        match peer_id.parse::<PeerId>() {
                            Ok(target_peer) => {
                                match collect_send_items(&files) {
                                    Ok((prepared, summary)) => {
                                        if let Some(rec) = lan_peers.get(&target_peer) {
                                            for addr in &rec.addrs {
                                                let _ = swarm.dial(addr.clone());
                                            }
                                        }
                                        let ctl = control.clone();
                                        let shared_c = Arc::clone(&shared);
                                        let tx_c = event_tx.clone();
                                        tokio::spawn(async move {
                                            initiate_direct_lan_offer(
                                                target_peer,
                                                prepared,
                                                summary,
                                                ctl,
                                                shared_c,
                                                tx_c,
                                            )
                                            .await;
                                        });
                                    }
                                    Err(err) => {
                                        let _ = event_tx.send(P2pEvent::Error(err));
                                    }
                                }
                            }
                            Err(_) => {
                                let _ = event_tx.send(P2pEvent::Error("PeerId inválido".to_owned()));
                            }
                        }
                    }
                    P2pCommand::SendFilesInSession { files } => {
                        let session_opt = shared.lock().ok().and_then(|st| st.active_session.clone());
                        let Some(session) = session_opt else {
                            let _ = event_tx.send(P2pEvent::Error(
                                "nenhuma sessão P2P ativa para envio".to_owned(),
                            ));
                            continue;
                        };
                        match collect_send_items(&files) {
                            Ok((prepared, summary)) => {
                                if prepared.is_empty() {
                                    let _ = event_tx.send(P2pEvent::Error(
                                        "nenhum arquivo válido encontrado para envio".to_owned(),
                                    ));
                                    continue;
                                }
                                let ctl = control.clone();
                                let shared_c = Arc::clone(&shared);
                                let tx_c = event_tx.clone();
                                tokio::spawn(async move {
                                    send_files_over_active_session(
                                        session,
                                        prepared,
                                        summary,
                                        ctl,
                                        shared_c,
                                        tx_c,
                                    )
                                    .await;
                                });
                            }
                            Err(err) => {
                                let _ = event_tx.send(P2pEvent::Error(err));
                            }
                        }
                    }
                    P2pCommand::RespondIncoming { request_id, accept, save_dir } => {
                        let tx_opt = shared
                            .lock()
                            .ok()
                            .and_then(|mut st| st.pending_incoming.remove(&request_id));
                        if let Some(reply_tx) = tx_opt {
                            let _ = reply_tx.send((accept, save_dir));
                        }
                    }
                    P2pCommand::CancelTransfer { transfer_id } => {
                        let token_opt = shared
                            .lock()
                            .ok()
                            .and_then(|st| st.active_cancels.get(&transfer_id).cloned());
                        if let Some(token) = token_opt {
                            token.cancel();
                        }
                    }
                    P2pCommand::DisconnectSession => {
                        let session_opt = shared.lock().ok().and_then(|mut st| {
                            for token in st.active_cancels.values() {
                                token.cancel();
                            }
                            st.active_session.take()
                        });
                        if let Some(session) = session_opt {
                            let mut ctl = control.clone();
                            tokio::spawn(async move {
                                if let Ok(mut stream) = ctl.open_stream(session.peer_id, P2P_STREAM_PROTOCOL).await {
                                    let _ = write_json_frame(
                                        &mut stream,
                                        DataFrameKind::ControlJson,
                                        &StreamOpening::Disconnect {
                                            session_token_hex: session.session_token,
                                            reason: "Encerrada pelo usuário".to_owned(),
                                        },
                                    )
                                    .await;
                                    let _ = stream.close().await;
                                }
                            });
                            let _ = event_tx.send(P2pEvent::SessionClosed {
                                reason: "Sessão encerrada pelo usuário".to_owned(),
                            });
                        }
                    }
                }
            }
            ev_opt = swarm.next() => {
                let Some(ev) = ev_opt else {
                    break;
                };
                match ev {
                    SwarmEvent::NewListenAddr { address, .. } => {
                        let full = format!("{address}/p2p/{local_peer_id}");
                        if !net_status.listen_addrs.contains(&full) {
                            net_status.listen_addrs.push(full);
                        }
                        let _ = event_tx.send(P2pEvent::NetworkStatus(net_status.clone()));
                    }
                    SwarmEvent::ConnectionEstablished { peer_id, endpoint, .. } => {
                        let remote_addr = endpoint.get_remote_address().clone();
                        let route = classify_multiaddr_route(&remote_addr);
                        if let Ok(mut st) = shared.lock() {
                            st.peer_routes.insert(peer_id, route);
                            if let Some(ref mut sess) = st.active_session
                                && sess.peer_id == peer_id
                                && sess.route != route
                            {
                                sess.route = route;
                                let _ = event_tx.send(P2pEvent::SessionEstablished(sess.to_public()));
                            }
                        }
                        if configured_relay_peer == Some(peer_id) {
                            net_status.relay_connected = true;
                            // Reserva circuito no Relay v2 para aceitar conexões pela Internet.
                            if let Ok(circuit_listen) = remote_addr
                                .clone()
                                .with_p2p(peer_id)
                                .unwrap_or(remote_addr)
                                .with(Protocol::P2pCircuit)
                                .to_string()
                                .parse::<Multiaddr>()
                            {
                                let _ = swarm.listen_on(circuit_listen);
                            }
                            let _ = event_tx.send(P2pEvent::NetworkStatus(net_status.clone()));
                        }
                    }
                    SwarmEvent::ConnectionClosed { peer_id, num_established, .. } => {
                        if num_established == 0 {
                            if configured_relay_peer == Some(peer_id) {
                                net_status.relay_connected = false;
                                let _ = event_tx.send(P2pEvent::NetworkStatus(net_status.clone()));
                            }
                            if let Ok(mut st) = shared.lock() {
                                st.peer_routes.remove(&peer_id);
                            }
                        }
                    }
                    SwarmEvent::Behaviour(VagnarokP2pBehaviourEvent::Mdns(mdns::Event::Discovered(list))) => {
                        let mut changed = false;
                        for (peer_id, addr) in list {
                            if peer_id == local_peer_id {
                                continue;
                            }
                            swarm.behaviour_mut().kad.add_address(&peer_id, addr.clone());
                            let rec = lan_peers.entry(peer_id).or_insert_with(|| LanPeerRecord {
                                peer_id,
                                addrs: Vec::new(),
                                device_name: None,
                                os_label: None,
                                is_vagnarok: false,
                            });
                            if !rec.addrs.contains(&addr) {
                                rec.addrs.push(addr.clone());
                                changed = true;
                            }
                            // Faz handshake `identify` rápido para obter nome do PC e SO na LAN.
                            if rec.device_name.is_none() && !swarm.is_connected(&peer_id) {
                                let _ = swarm.dial(addr);
                            }
                        }
                        if changed {
                            emit_lan_peers(&lan_peers, &event_tx);
                        }
                    }
                    SwarmEvent::Behaviour(VagnarokP2pBehaviourEvent::Mdns(mdns::Event::Expired(list))) => {
                        let mut changed = false;
                        for (peer_id, addr) in list {
                            if let Some(rec) = lan_peers.get_mut(&peer_id) {
                                rec.addrs.retain(|a| a != &addr);
                                if rec.addrs.is_empty() {
                                    lan_peers.remove(&peer_id);
                                }
                                changed = true;
                            }
                        }
                        if changed {
                            emit_lan_peers(&lan_peers, &event_tx);
                        }
                    }
                    SwarmEvent::Behaviour(VagnarokP2pBehaviourEvent::Identify(identify::Event::Received { peer_id, info, .. })) => {
                        if let Some((os, name)) = decode_agent_version(&info.agent_version) {
                            let rec = lan_peers.entry(peer_id).or_insert_with(|| LanPeerRecord {
                                peer_id,
                                addrs: info.listen_addrs.clone(),
                                device_name: None,
                                os_label: None,
                                is_vagnarok: true,
                            });
                            rec.device_name = Some(name);
                            rec.os_label = Some(os);
                            rec.is_vagnarok = true;
                            emit_lan_peers(&lan_peers, &event_tx);
                        }
                        for addr in info.listen_addrs {
                            swarm.behaviour_mut().kad.add_address(&peer_id, addr);
                        }
                    }
                    SwarmEvent::Behaviour(VagnarokP2pBehaviourEvent::Autonat(autonat::Event::StatusChanged { new, .. })) => {
                        net_status.nat_status = match new {
                            autonat::NatStatus::Public(_) => NatStatusKind::Public,
                            autonat::NatStatus::Private => NatStatusKind::Private,
                            autonat::NatStatus::Unknown => NatStatusKind::Unknown,
                        };
                        let _ = event_tx.send(P2pEvent::NetworkStatus(net_status.clone()));
                    }
                    SwarmEvent::Behaviour(VagnarokP2pBehaviourEvent::Dcutr(dcutr::Event { remote_peer_id, result: Ok(_) })) => {
                        // Hole punching QUIC direto promovido com sucesso!
                        if let Ok(mut st) = shared.lock() {
                            st.peer_routes.insert(remote_peer_id, P2pConnectionRoute::DirectInternet);
                            if let Some(ref mut sess) = st.active_session
                                && sess.peer_id == remote_peer_id
                            {
                                sess.route = P2pConnectionRoute::DirectInternet;
                                let _ = event_tx.send(P2pEvent::SessionEstablished(sess.to_public()));
                            }
                        }
                    }
                    SwarmEvent::Behaviour(VagnarokP2pBehaviourEvent::Rendezvous(rendezvous::client::Event::Discovered { registrations, .. })) => {
                        let lookup_opt = shared.lock().ok().and_then(|st| st.pending_lookup.clone());
                        if let Some(lookup) = lookup_opt {
                            for reg in registrations {
                                let peer_id = reg.record.peer_id();
                                if peer_id == local_peer_id {
                                    continue;
                                }
                                for addr in reg.record.addresses() {
                                    let _ = swarm.dial(addr.clone());
                                }
                                let ctl = control.clone();
                                let shared_c = Arc::clone(&shared);
                                let tx_c = event_tx.clone();
                                let parsed_c = lookup.parsed.clone();
                                let save_c = lookup.save_dir.clone();
                                tokio::spawn(async move {
                                    tokio::time::sleep(Duration::from_millis(120)).await;
                                    probe_and_pair_with_code(peer_id, ctl, shared_c, tx_c, parsed_c, save_c).await;
                                });
                            }
                        }
                    }
                    SwarmEvent::Behaviour(VagnarokP2pBehaviourEvent::Kad(kad::Event::OutboundQueryProgressed {
                        result: kad::QueryResult::GetProviders(Ok(kad::GetProvidersOk::FoundProviders { providers, .. })),
                        ..
                    })) => {
                        let lookup_opt = shared.lock().ok().and_then(|st| st.pending_lookup.clone());
                        if let Some(lookup) = lookup_opt {
                            for peer_id in providers {
                                if peer_id == local_peer_id {
                                    continue;
                                }
                                let ctl = control.clone();
                                let shared_c = Arc::clone(&shared);
                                let tx_c = event_tx.clone();
                                let parsed_c = lookup.parsed.clone();
                                let save_c = lookup.save_dir.clone();
                                tokio::spawn(async move {
                                    probe_and_pair_with_code(peer_id, ctl, shared_c, tx_c, parsed_c, save_c).await;
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

fn dial_relay_addr(
    swarm: &mut libp2p::Swarm<VagnarokP2pBehaviour>,
    raw: &str,
    event_tx: &mpsc::UnboundedSender<P2pEvent>,
) -> Option<PeerId> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    match trimmed.parse::<Multiaddr>() {
        Ok(ma) => {
            let peer_id = extract_peer_id(&ma);
            if let Err(e) = swarm.dial(ma) {
                let _ = event_tx.send(P2pEvent::Error(format!(
                    "não foi possível conectar ao relay configurado: {e}"
                )));
                None
            } else {
                peer_id
            }
        }
        Err(e) => {
            let _ = event_tx.send(P2pEvent::Error(format!(
                "endereço de relay inválido ({trimmed}): {e}"
            )));
            None
        }
    }
}

fn extract_peer_id(addr: &Multiaddr) -> Option<PeerId> {
    addr.iter().find_map(|p| match p {
        Protocol::P2p(peer) => Some(peer),
        _ => None,
    })
}

fn classify_multiaddr_route(addr: &Multiaddr) -> P2pConnectionRoute {
    let mut is_circuit = false;
    let mut is_local_ip = false;
    for proto in addr.iter() {
        match proto {
            Protocol::P2pCircuit => is_circuit = true,
            Protocol::Ip4(ip) if ip.is_private() || ip.is_loopback() || ip.is_link_local() => {
                is_local_ip = true;
            }
            Protocol::Ip6(ip) if ip.is_loopback() || is_local_ipv6(ip) => {
                is_local_ip = true;
            }
            _ => {}
        }
    }
    if is_circuit {
        P2pConnectionRoute::RelayedE2ee
    } else if is_local_ip {
        P2pConnectionRoute::DirectLan
    } else {
        P2pConnectionRoute::DirectInternet
    }
}

fn is_local_ipv6(ip: std::net::Ipv6Addr) -> bool {
    let seg0 = ip.segments()[0];
    // Unique Local (fc00::/7) ou Link-Local (fe80::/10)
    (seg0 & 0xfe00) == 0xfc00 || (seg0 & 0xffc0) == 0xfe80
}

fn format_ip_hint(addrs: &[Multiaddr]) -> String {
    for addr in addrs {
        for proto in addr.iter() {
            match proto {
                Protocol::Ip4(ip) if !ip.is_loopback() => return IpAddr::V4(ip).to_string(),
                Protocol::Ip6(ip) if !ip.is_loopback() => return IpAddr::V6(ip).to_string(),
                _ => {}
            }
        }
    }
    addrs
        .first()
        .map(ToString::to_string)
        .unwrap_or_else(|| "LAN".to_owned())
}

fn emit_lan_peers(
    lan_peers: &HashMap<PeerId, LanPeerRecord>,
    event_tx: &mpsc::UnboundedSender<P2pEvent>,
) {
    let mut list: Vec<LanPeerInfo> = lan_peers
        .values()
        .map(|rec| {
            let fallback_name = {
                let s = rec.peer_id.to_string();
                let tail = &s[s.len().saturating_sub(6)..];
                format!("Dispositivo-{tail}")
            };
            LanPeerInfo {
                peer_id: rec.peer_id.to_string(),
                device_name: CompactString::from(
                    rec.device_name.as_deref().unwrap_or(&fallback_name),
                ),
                os_label: CompactString::from(rec.os_label.as_deref().unwrap_or("LAN")),
                address_hint: CompactString::from(format_ip_hint(&rec.addrs)),
                is_vagnarok: rec.is_vagnarok,
            }
        })
        .collect();
    list.sort_by(|a, b| {
        b.is_vagnarok
            .cmp(&a.is_vagnarok)
            .then_with(|| a.device_name.cmp(&b.device_name))
    });
    let _ = event_tx.send(P2pEvent::LanPeersUpdated(list));
}

/// Lida com qualquer stream recebido em `/vagnarok/p2p/1.0.0`.
async fn handle_inbound_stream(
    peer_id: PeerId,
    mut stream: Stream,
    shared: Arc<Mutex<SharedEngineState>>,
    event_tx: mpsc::UnboundedSender<P2pEvent>,
) {
    let opening: StreamOpening =
        match read_json_frame(&mut stream, DataFrameKind::ControlJson).await {
            Ok(msg) => msg,
            Err(_) => return,
        };

    match opening {
        StreamOpening::ProbeSlot { slot_hash_hex } => {
            let (matched, device_name, os_label) = shared
                .lock()
                .map(|st| {
                    let matched = st
                        .pending_code
                        .as_ref()
                        .is_some_and(|offer| hex_encode(&offer.parsed.slot_hash) == slot_hash_hex);
                    (matched, st.device_name.clone(), st.os_label.clone())
                })
                .unwrap_or_else(|_| (false, "Vagnarok-PC".to_owned(), "Linux".to_owned()));
            let _ = write_json_frame(
                &mut stream,
                DataFrameKind::ControlJson,
                &ControlMessage::ProbeResult {
                    matched,
                    device_name,
                    os_label,
                },
            )
            .await;
            let _ = stream.close().await;
        }
        StreamOpening::PairWithCode {
            slot_hash_hex,
            device_name: remote_device,
            os_label: remote_os,
            spake_msg_hex,
        } => {
            handle_inbound_code_pair(
                peer_id,
                stream,
                slot_hash_hex,
                remote_device,
                remote_os,
                spake_msg_hex,
                shared,
                event_tx,
            )
            .await;
        }
        StreamOpening::DirectLanOffer {
            device_name,
            os_label,
            summary,
            items,
            is_session_only,
        } => {
            handle_inbound_direct_lan_offer(
                peer_id,
                stream,
                device_name,
                os_label,
                summary,
                items,
                is_session_only,
                shared,
                event_tx,
            )
            .await;
        }
        StreamOpening::SessionTransfer {
            session_token_hex,
            device_name,
            summary,
            items,
        } => {
            handle_inbound_session_transfer(
                peer_id,
                stream,
                session_token_hex,
                device_name,
                summary,
                items,
                shared,
                event_tx,
            )
            .await;
        }
        StreamOpening::Disconnect {
            session_token_hex,
            reason,
        } => {
            let closed = shared
                .lock()
                .map(|mut st| {
                    if st.active_session.as_ref().is_some_and(|s| {
                        s.peer_id == peer_id && s.session_token == session_token_hex
                    }) {
                        for token in st.active_cancels.values() {
                            token.cancel();
                        }
                        st.active_session = None;
                        true
                    } else {
                        false
                    }
                })
                .unwrap_or(false);
            if closed {
                let _ = event_tx.send(P2pEvent::SessionClosed { reason });
            }
            let _ = stream.close().await;
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_inbound_code_pair(
    peer_id: PeerId,
    mut stream: Stream,
    slot_hash_hex: String,
    remote_device: String,
    remote_os: String,
    spake_msg_hex: String,
    shared: Arc<Mutex<SharedEngineState>>,
    event_tx: mpsc::UnboundedSender<P2pEvent>,
) {
    // Retira o código pendente atomicamente (proteção 1-tentativa contra força bruta!).
    let (offer_opt, local_device, local_os, route) = match shared.lock() {
        Ok(mut st) => {
            let matches = st
                .pending_code
                .as_ref()
                .is_some_and(|o| hex_encode(&o.parsed.slot_hash) == slot_hash_hex);
            let offer = if matches {
                st.pending_code.take()
            } else {
                None
            };
            let route = st
                .peer_routes
                .get(&peer_id)
                .copied()
                .unwrap_or(P2pConnectionRoute::DirectLan);
            (offer, st.device_name.clone(), st.os_label.clone(), route)
        }
        Err(_) => return,
    };

    let Some(offer) = offer_opt else {
        let _ = write_json_frame(
            &mut stream,
            DataFrameKind::ControlJson,
            &ControlMessage::Reject {
                reason: "Código inválido ou já expirado".to_owned(),
            },
        )
        .await;
        let _ = stream.close().await;
        return;
    };

    let remote_spake_bytes = match hex_decode(&spake_msg_hex) {
        Ok(b) => b,
        Err(_) => {
            let _ = event_tx.send(P2pEvent::CodeCleared);
            let _ = event_tx.send(P2pEvent::Error(
                "Tentativa inválida de pareamento PAKE — código invalidado por segurança."
                    .to_owned(),
            ));
            let _ = write_json_frame(
                &mut stream,
                DataFrameKind::ControlJson,
                &ControlMessage::Reject {
                    reason: "Falha na autenticação PAKE".to_owned(),
                },
            )
            .await;
            let _ = stream.close().await;
            return;
        }
    };

    let (spake_state, local_spake_msg) = start_spake2(&offer.parsed.pake_password);
    let shared_key = match spake_state.finish(&remote_spake_bytes) {
        Ok(k) => k,
        Err(_) => {
            let _ = event_tx.send(P2pEvent::CodeCleared);
            let _ = event_tx.send(P2pEvent::Error(
                "Falha na verificação SPAKE2 — código invalidado por segurança.".to_owned(),
            ));
            let _ = write_json_frame(
                &mut stream,
                DataFrameKind::ControlJson,
                &ControlMessage::Reject {
                    reason: "Falha na autenticação PAKE".to_owned(),
                },
            )
            .await;
            let _ = stream.close().await;
            return;
        }
    };

    let sender_mac = compute_confirm_mac(&shared_key, &offer.parsed.slot_hash, "sender");
    if write_json_frame(
        &mut stream,
        DataFrameKind::ControlJson,
        &ControlMessage::CodeChallenge {
            device_name: local_device,
            os_label: local_os,
            spake_msg_hex: hex_encode(&local_spake_msg),
            confirm_mac_hex: sender_mac,
        },
    )
    .await
    .is_err()
    {
        let _ = event_tx.send(P2pEvent::CodeCleared);
        return;
    }

    let confirm_msg: ControlMessage =
        match read_json_frame(&mut stream, DataFrameKind::ControlJson).await {
            Ok(m) => m,
            Err(_) => {
                let _ = event_tx.send(P2pEvent::CodeCleared);
                return;
            }
        };

    let expected_rx_mac = compute_confirm_mac(&shared_key, &offer.parsed.slot_hash, "receiver");
    match confirm_msg {
        ControlMessage::CodeConfirm { confirm_mac_hex }
            if constant_time_eq_str(&confirm_mac_hex, &expected_rx_mac) => {}
        _ => {
            let _ = event_tx.send(P2pEvent::CodeCleared);
            let _ = event_tx.send(P2pEvent::Error(
                "Código incorreto na tentativa de conexão — código invalidado por segurança."
                    .to_owned(),
            ));
            let _ = write_json_frame(
                &mut stream,
                DataFrameKind::ControlJson,
                &ControlMessage::Reject {
                    reason: "Autenticação PAKE recusada".to_owned(),
                },
            )
            .await;
            let _ = stream.close().await;
            return;
        }
    }

    let session_token = derive_session_token(&shared_key, &offer.parsed.slot_hash);
    let wire_items: Vec<WireManifestItem> = offer
        .files
        .iter()
        .map(|f| WireManifestItem {
            rel_path: f.rel_path.clone(),
            is_dir: f.is_dir,
            size_bytes: f.size_bytes,
        })
        .collect();
    let is_session_only = offer.files.is_empty();

    if write_json_frame(
        &mut stream,
        DataFrameKind::ControlJson,
        &ControlMessage::CodeOffer {
            session_token_hex: session_token.clone(),
            summary: offer.summary.clone(),
            items: wire_items,
            is_session_only,
        },
    )
    .await
    .is_err()
    {
        let _ = event_tx.send(P2pEvent::CodeCleared);
        return;
    }

    let decision: ControlMessage =
        match read_json_frame(&mut stream, DataFrameKind::ControlJson).await {
            Ok(m) => m,
            Err(_) => {
                let _ = event_tx.send(P2pEvent::CodeCleared);
                return;
            }
        };

    match decision {
        ControlMessage::Accept { .. } => {
            let _ = event_tx.send(P2pEvent::CodeCleared);
            let session = ActiveSessionInternal {
                peer_id,
                device_name: remote_device.clone(),
                os_label: remote_os,
                route,
                session_token,
                paired_via_code: true,
            };
            if let Ok(mut st) = shared.lock() {
                st.active_session = Some(session.clone());
            }
            let _ = event_tx.send(P2pEvent::SessionEstablished(session.to_public()));

            if !is_session_only {
                stream_send_batch(
                    &mut stream,
                    &offer.files,
                    &offer.summary,
                    &remote_device,
                    route,
                    Arc::clone(&shared),
                    event_tx,
                )
                .await;
            }
            let _ = stream.close().await;
        }
        ControlMessage::Reject { reason } => {
            let _ = event_tx.send(P2pEvent::CodeCleared);
            let _ = event_tx.send(P2pEvent::Error(format!(
                "{remote_device} recusou a transferência: {reason}"
            )));
            let _ = stream.close().await;
        }
        _ => {
            let _ = event_tx.send(P2pEvent::CodeCleared);
            let _ = stream.close().await;
        }
    }
}

async fn probe_and_pair_with_code(
    peer_id: PeerId,
    mut control: libp2p_stream::Control,
    shared: Arc<Mutex<SharedEngineState>>,
    event_tx: mpsc::UnboundedSender<P2pEvent>,
    parsed: ParsedPairingCode,
    save_dir: PathBuf,
) {
    let slot_hex = hex_encode(&parsed.slot_hash);
    let Ok(mut probe_stream) = control.open_stream(peer_id, P2P_STREAM_PROTOCOL).await else {
        return;
    };
    if write_json_frame(
        &mut probe_stream,
        DataFrameKind::ControlJson,
        &StreamOpening::ProbeSlot {
            slot_hash_hex: slot_hex.clone(),
        },
    )
    .await
    .is_err()
    {
        return;
    }
    let matched = matches!(
        read_json_frame::<_, ControlMessage>(&mut probe_stream, DataFrameKind::ControlJson).await,
        Ok(ControlMessage::ProbeResult { matched: true, .. })
    );
    let _ = probe_stream.close().await;
    if !matched {
        return;
    }

    // Garante que apenas uma conexão PAKE progride para este lookup.
    let (proceed, local_device, local_os, route) = match shared.lock() {
        Ok(mut st) => {
            let Some(ref mut lookup) = st.pending_lookup else {
                return;
            };
            if lookup.parsed.slot_hash != parsed.slot_hash || lookup.in_flight {
                return;
            }
            lookup.in_flight = true;
            let route = st
                .peer_routes
                .get(&peer_id)
                .copied()
                .unwrap_or(P2pConnectionRoute::DirectLan);
            (true, st.device_name.clone(), st.os_label.clone(), route)
        }
        Err(_) => return,
    };
    if !proceed {
        return;
    }

    let mut stream = match control.open_stream(peer_id, P2P_STREAM_PROTOCOL).await {
        Ok(s) => s,
        Err(e) => {
            clear_lookup(&shared);
            let _ = event_tx.send(P2pEvent::Error(format!(
                "falha ao abrir stream QUIC com remetente: {e}"
            )));
            return;
        }
    };

    let (spake_state, local_spake_msg) = start_spake2(&parsed.pake_password);
    if write_json_frame(
        &mut stream,
        DataFrameKind::ControlJson,
        &StreamOpening::PairWithCode {
            slot_hash_hex: slot_hex,
            device_name: local_device,
            os_label: local_os,
            spake_msg_hex: hex_encode(&local_spake_msg),
        },
    )
    .await
    .is_err()
    {
        clear_lookup(&shared);
        let _ = event_tx.send(P2pEvent::Error(
            "conexão interrompida durante o handshake SPAKE2".to_owned(),
        ));
        return;
    }

    let challenge: ControlMessage =
        match read_json_frame(&mut stream, DataFrameKind::ControlJson).await {
            Ok(m) => m,
            Err(e) => {
                clear_lookup(&shared);
                let _ = event_tx.send(P2pEvent::Error(format!("falha no handshake: {e}")));
                return;
            }
        };

    let (sender_device, sender_os, remote_spake_hex, remote_mac) = match challenge {
        ControlMessage::CodeChallenge {
            device_name,
            os_label,
            spake_msg_hex,
            confirm_mac_hex,
        } => (device_name, os_label, spake_msg_hex, confirm_mac_hex),
        ControlMessage::Reject { reason } => {
            clear_lookup(&shared);
            let _ = event_tx.send(P2pEvent::Error(reason));
            return;
        }
        _ => {
            clear_lookup(&shared);
            return;
        }
    };

    let Ok(remote_spake_bytes) = hex_decode(&remote_spake_hex) else {
        clear_lookup(&shared);
        let _ = event_tx.send(P2pEvent::Error("mensagem PAKE malformada".to_owned()));
        return;
    };

    let Ok(shared_key) = spake_state.finish(&remote_spake_bytes) else {
        clear_lookup(&shared);
        let _ = event_tx.send(P2pEvent::Error("falha na derivação SPAKE2".to_owned()));
        return;
    };

    let expected_sender_mac = compute_confirm_mac(&shared_key, &parsed.slot_hash, "sender");
    if !constant_time_eq_str(&remote_mac, &expected_sender_mac) {
        clear_lookup(&shared);
        let _ = write_json_frame(
            &mut stream,
            DataFrameKind::ControlJson,
            &ControlMessage::Reject {
                reason: "Chave PAKE divergente".to_owned(),
            },
        )
        .await;
        let _ = event_tx.send(P2pEvent::Error(
            "Código incorreto ou rejeitado na autenticação PAKE".to_owned(),
        ));
        return;
    }

    let receiver_mac = compute_confirm_mac(&shared_key, &parsed.slot_hash, "receiver");
    if write_json_frame(
        &mut stream,
        DataFrameKind::ControlJson,
        &ControlMessage::CodeConfirm {
            confirm_mac_hex: receiver_mac,
        },
    )
    .await
    .is_err()
    {
        clear_lookup(&shared);
        return;
    }

    let offer_msg: ControlMessage =
        match read_json_frame(&mut stream, DataFrameKind::ControlJson).await {
            Ok(m) => m,
            Err(e) => {
                clear_lookup(&shared);
                let _ = event_tx.send(P2pEvent::Error(format!(
                    "falha ao receber manifesto de arquivos: {e}"
                )));
                return;
            }
        };

    clear_lookup(&shared);
    let (session_token, summary, items, is_session_only) = match offer_msg {
        ControlMessage::CodeOffer {
            session_token_hex,
            summary,
            items,
            is_session_only,
        } => (session_token_hex, summary, items, is_session_only),
        ControlMessage::Reject { reason } => {
            let _ = event_tx.send(P2pEvent::Error(reason));
            return;
        }
        _ => return,
    };

    // Pede confirmação explícita do usuário antes de gravar qualquer byte no disco!
    let (req_id, rx_decision) = {
        let Ok(mut st) = shared.lock() else { return };
        let id = st.alloc_request_id();
        let (tx, rx) = oneshot::channel();
        st.pending_incoming.insert(id, tx);
        (id, rx)
    };

    let _ = event_tx.send(P2pEvent::IncomingRequest(IncomingTransferRequest {
        request_id: req_id,
        peer_id: peer_id.to_string(),
        sender_device: CompactString::from(sender_device.as_str()),
        sender_os: CompactString::from(sender_os.as_str()),
        route,
        summary: summary.clone(),
        suggested_save_dir: save_dir,
        is_session_only,
    }));

    match rx_decision.await {
        Ok((true, chosen_dir)) => {
            if write_json_frame(
                &mut stream,
                DataFrameKind::ControlJson,
                &ControlMessage::Accept {
                    session_token_hex: session_token.clone(),
                },
            )
            .await
            .is_err()
            {
                return;
            }
            let session = ActiveSessionInternal {
                peer_id,
                device_name: sender_device.clone(),
                os_label: sender_os,
                route,
                session_token,
                paired_via_code: true,
            };
            if let Ok(mut st) = shared.lock() {
                st.active_session = Some(session.clone());
            }
            let _ = event_tx.send(P2pEvent::SessionEstablished(session.to_public()));

            if !is_session_only {
                stream_receive_batch(
                    &mut stream,
                    &items,
                    &summary,
                    &sender_device,
                    route,
                    &chosen_dir,
                    Arc::clone(&shared),
                    event_tx,
                )
                .await;
            }
            let _ = stream.close().await;
        }
        _ => {
            let _ = write_json_frame(
                &mut stream,
                DataFrameKind::ControlJson,
                &ControlMessage::Reject {
                    reason: "Recusado pelo receptor".to_owned(),
                },
            )
            .await;
            let _ = stream.close().await;
        }
    }
}

fn clear_lookup(shared: &Arc<Mutex<SharedEngineState>>) {
    if let Ok(mut st) = shared.lock() {
        st.pending_lookup = None;
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_inbound_direct_lan_offer(
    peer_id: PeerId,
    mut stream: Stream,
    sender_device: String,
    sender_os: String,
    summary: P2pManifestSummary,
    items: Vec<WireManifestItem>,
    is_session_only: bool,
    shared: Arc<Mutex<SharedEngineState>>,
    event_tx: mpsc::UnboundedSender<P2pEvent>,
) {
    let (req_id, rx_decision, suggested_dir, route) = {
        let Ok(mut st) = shared.lock() else { return };
        let id = st.alloc_request_id();
        let (tx, rx) = oneshot::channel();
        st.pending_incoming.insert(id, tx);
        let route = st
            .peer_routes
            .get(&peer_id)
            .copied()
            .unwrap_or(P2pConnectionRoute::DirectLan);
        (id, rx, st.default_save_dir.clone(), route)
    };

    let _ = event_tx.send(P2pEvent::IncomingRequest(IncomingTransferRequest {
        request_id: req_id,
        peer_id: peer_id.to_string(),
        sender_device: CompactString::from(sender_device.as_str()),
        sender_os: CompactString::from(sender_os.as_str()),
        route,
        summary: summary.clone(),
        suggested_save_dir: suggested_dir,
        is_session_only,
    }));

    match rx_decision.await {
        Ok((true, chosen_dir)) => {
            let token_bytes: [u8; 32] = rand::random();
            let session_token = hex_encode(&token_bytes);
            if write_json_frame(
                &mut stream,
                DataFrameKind::ControlJson,
                &ControlMessage::Accept {
                    session_token_hex: session_token.clone(),
                },
            )
            .await
            .is_err()
            {
                return;
            }
            let session = ActiveSessionInternal {
                peer_id,
                device_name: sender_device.clone(),
                os_label: sender_os,
                route,
                session_token,
                paired_via_code: false,
            };
            if let Ok(mut st) = shared.lock() {
                st.active_session = Some(session.clone());
            }
            let _ = event_tx.send(P2pEvent::SessionEstablished(session.to_public()));

            if !is_session_only {
                stream_receive_batch(
                    &mut stream,
                    &items,
                    &summary,
                    &sender_device,
                    route,
                    &chosen_dir,
                    Arc::clone(&shared),
                    event_tx,
                )
                .await;
            }
            let _ = stream.close().await;
        }
        _ => {
            let _ = write_json_frame(
                &mut stream,
                DataFrameKind::ControlJson,
                &ControlMessage::Reject {
                    reason: "Recusado pelo receptor".to_owned(),
                },
            )
            .await;
            let _ = stream.close().await;
        }
    }
}

async fn initiate_direct_lan_offer(
    target_peer: PeerId,
    prepared: Vec<PreparedSendFile>,
    summary: P2pManifestSummary,
    mut control: libp2p_stream::Control,
    shared: Arc<Mutex<SharedEngineState>>,
    event_tx: mpsc::UnboundedSender<P2pEvent>,
) {
    let (local_device, local_os, route) = match shared.lock() {
        Ok(st) => (
            st.device_name.clone(),
            st.os_label.clone(),
            st.peer_routes
                .get(&target_peer)
                .copied()
                .unwrap_or(P2pConnectionRoute::DirectLan),
        ),
        Err(_) => return,
    };

    let _ = event_tx.send(P2pEvent::Connecting {
        message: "Aguardando aceitação do dispositivo na rede local…".to_owned(),
    });

    let mut stream = match control.open_stream(target_peer, P2P_STREAM_PROTOCOL).await {
        Ok(s) => s,
        Err(e) => {
            let _ = event_tx.send(P2pEvent::Error(format!(
                "não foi possível conectar ao dispositivo LAN: {e}"
            )));
            return;
        }
    };

    let wire_items: Vec<WireManifestItem> = prepared
        .iter()
        .map(|f| WireManifestItem {
            rel_path: f.rel_path.clone(),
            is_dir: f.is_dir,
            size_bytes: f.size_bytes,
        })
        .collect();
    let is_session_only = prepared.is_empty();

    if write_json_frame(
        &mut stream,
        DataFrameKind::ControlJson,
        &StreamOpening::DirectLanOffer {
            device_name: local_device,
            os_label: local_os,
            summary: summary.clone(),
            items: wire_items,
            is_session_only,
        },
    )
    .await
    .is_err()
    {
        let _ = event_tx.send(P2pEvent::Error(
            "falha ao enviar oferta para o dispositivo LAN".to_owned(),
        ));
        return;
    }

    let reply: ControlMessage = match read_json_frame(&mut stream, DataFrameKind::ControlJson).await
    {
        Ok(m) => m,
        Err(e) => {
            let _ = event_tx.send(P2pEvent::Error(format!(
                "sem resposta do dispositivo LAN: {e}"
            )));
            return;
        }
    };

    match reply {
        ControlMessage::Accept { session_token_hex } => {
            let peer_label = {
                let s = target_peer.to_string();
                format!("LAN-{}", &s[s.len().saturating_sub(6)..])
            };
            let session = ActiveSessionInternal {
                peer_id: target_peer,
                device_name: peer_label.clone(),
                os_label: "LAN".to_owned(),
                route,
                session_token: session_token_hex,
                paired_via_code: false,
            };
            if let Ok(mut st) = shared.lock() {
                st.active_session = Some(session.clone());
            }
            let _ = event_tx.send(P2pEvent::SessionEstablished(session.to_public()));

            if !is_session_only {
                stream_send_batch(
                    &mut stream,
                    &prepared,
                    &summary,
                    &peer_label,
                    route,
                    Arc::clone(&shared),
                    event_tx,
                )
                .await;
            }
            let _ = stream.close().await;
        }
        ControlMessage::Reject { reason } => {
            let _ = event_tx.send(P2pEvent::Error(format!(
                "Oferta recusada pelo dispositivo LAN: {reason}"
            )));
            let _ = stream.close().await;
        }
        _ => {
            let _ = stream.close().await;
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_inbound_session_transfer(
    peer_id: PeerId,
    mut stream: Stream,
    session_token_hex: String,
    sender_device: String,
    summary: P2pManifestSummary,
    items: Vec<WireManifestItem>,
    shared: Arc<Mutex<SharedEngineState>>,
    event_tx: mpsc::UnboundedSender<P2pEvent>,
) {
    let (authorized, save_dir, route) = match shared.lock() {
        Ok(st) => {
            let ok = st.active_session.as_ref().is_some_and(|s| {
                s.peer_id == peer_id && constant_time_eq_str(&s.session_token, &session_token_hex)
            });
            let route = st
                .active_session
                .as_ref()
                .map(|s| s.route)
                .unwrap_or(P2pConnectionRoute::DirectLan);
            (ok, st.default_save_dir.clone(), route)
        }
        Err(_) => return,
    };

    if !authorized {
        let _ = write_json_frame(
            &mut stream,
            DataFrameKind::ControlJson,
            &ControlMessage::Reject {
                reason: "Sessão P2P não autorizada".to_owned(),
            },
        )
        .await;
        let _ = stream.close().await;
        return;
    }

    if write_json_frame(
        &mut stream,
        DataFrameKind::ControlJson,
        &ControlMessage::Accept { session_token_hex },
    )
    .await
    .is_err()
    {
        return;
    }

    stream_receive_batch(
        &mut stream,
        &items,
        &summary,
        &sender_device,
        route,
        &save_dir,
        shared,
        event_tx,
    )
    .await;
    let _ = stream.close().await;
}

async fn send_files_over_active_session(
    session: ActiveSessionInternal,
    prepared: Vec<PreparedSendFile>,
    summary: P2pManifestSummary,
    mut control: libp2p_stream::Control,
    shared: Arc<Mutex<SharedEngineState>>,
    event_tx: mpsc::UnboundedSender<P2pEvent>,
) {
    let local_device = shared
        .lock()
        .map(|st| st.device_name.clone())
        .unwrap_or_else(|_| "Vagnarok-PC".to_owned());

    let mut stream = match control
        .open_stream(session.peer_id, P2P_STREAM_PROTOCOL)
        .await
    {
        Ok(s) => s,
        Err(e) => {
            let _ = event_tx.send(P2pEvent::Error(format!(
                "falha ao abrir stream de envio na sessão ativa: {e}"
            )));
            return;
        }
    };

    let wire_items: Vec<WireManifestItem> = prepared
        .iter()
        .map(|f| WireManifestItem {
            rel_path: f.rel_path.clone(),
            is_dir: f.is_dir,
            size_bytes: f.size_bytes,
        })
        .collect();

    if write_json_frame(
        &mut stream,
        DataFrameKind::ControlJson,
        &StreamOpening::SessionTransfer {
            session_token_hex: session.session_token,
            device_name: local_device,
            summary: summary.clone(),
            items: wire_items,
        },
    )
    .await
    .is_err()
    {
        let _ = event_tx.send(P2pEvent::Error(
            "falha ao iniciar envio na sessão ativa".to_owned(),
        ));
        return;
    }

    match read_json_frame::<_, ControlMessage>(&mut stream, DataFrameKind::ControlJson).await {
        Ok(ControlMessage::Accept { .. }) => {
            stream_send_batch(
                &mut stream,
                &prepared,
                &summary,
                &session.device_name,
                session.route,
                shared,
                event_tx,
            )
            .await;
        }
        Ok(ControlMessage::Reject { reason }) => {
            let _ = event_tx.send(P2pEvent::Error(format!("Envio recusado: {reason}")));
        }
        _ => {
            let _ = event_tx.send(P2pEvent::Error(
                "sessão remota fechada inesperadamente".to_owned(),
            ));
        }
    }
    let _ = stream.close().await;
}

/// Executa o streaming de envio de arquivos/pastas em chunks de 256 KiB com hash BLAKE3.
async fn stream_send_batch(
    stream: &mut Stream,
    files: &[PreparedSendFile],
    summary: &P2pManifestSummary,
    peer_name: &str,
    route: P2pConnectionRoute,
    shared: Arc<Mutex<SharedEngineState>>,
    event_tx: mpsc::UnboundedSender<P2pEvent>,
) {
    let cancel = CancellationToken::new();
    let transfer_id = match shared.lock() {
        Ok(mut st) => {
            let id = st.alloc_transfer_id();
            st.active_cancels.insert(id, cancel.clone());
            id
        }
        Err(_) => return,
    };

    let files_total = files.iter().filter(|f| !f.is_dir).count().max(1);
    let bytes_total = summary.total_bytes;
    let started = Instant::now();
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut bytes_done = 0u64;
    let mut files_done = 0usize;
    let mut buf = vec![0u8; CHUNK_SIZE_BYTES];

    let title = format_batch_title(summary);

    let result: Result<(), (P2pHistoryStatus, String)> = async {
        for (idx, item) in files.iter().enumerate() {
            if cancel.is_cancelled() {
                return Err((
                    P2pHistoryStatus::Cancelled,
                    "Cancelado pelo usuário".to_owned(),
                ));
            }
            write_json_frame(
                stream,
                DataFrameKind::FileStart,
                &FileStartMeta {
                    index: idx,
                    rel_path: item.rel_path.clone(),
                    is_dir: item.is_dir,
                    size_bytes: item.size_bytes,
                },
            )
            .await
            .map_err(|e| (P2pHistoryStatus::Failed, e.to_string()))?;

            if item.is_dir {
                continue;
            }

            let std_file = open_shared_read(&item.disk_path).map_err(|e| {
                (
                    P2pHistoryStatus::Failed,
                    format!("erro ao abrir {}: {e}", item.rel_path),
                )
            })?;
            let mut file = tokio::fs::File::from_std(std_file);
            let mut hasher = blake3::Hasher::new();

            loop {
                if cancel.is_cancelled() {
                    return Err((
                        P2pHistoryStatus::Cancelled,
                        "Cancelado pelo usuário".to_owned(),
                    ));
                }
                let n = file
                    .read(&mut buf)
                    .await
                    .map_err(|e| (P2pHistoryStatus::Failed, e.to_string()))?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
                write_chunk_frame(stream, &buf[..n])
                    .await
                    .map_err(|e| (P2pHistoryStatus::Failed, e.to_string()))?;
                bytes_done = bytes_done.saturating_add(n as u64);

                if last_emit.elapsed() >= Duration::from_millis(40) {
                    emit_progress(
                        &event_tx,
                        transfer_id,
                        P2pDirection::Send,
                        peer_name,
                        route,
                        &item.rel_path,
                        files_done,
                        files_total,
                        bytes_done,
                        bytes_total,
                        started,
                    );
                    last_emit = Instant::now();
                }
            }

            let blake3_hex = hasher.finalize().to_hex().to_string();
            write_json_frame(
                stream,
                DataFrameKind::FileEnd,
                &FileEndMeta {
                    index: idx,
                    blake3_hex,
                },
            )
            .await
            .map_err(|e| (P2pHistoryStatus::Failed, e.to_string()))?;

            files_done += 1;
            emit_progress(
                &event_tx,
                transfer_id,
                P2pDirection::Send,
                peer_name,
                route,
                &item.rel_path,
                files_done,
                files_total,
                bytes_done,
                bytes_total,
                started,
            );
            last_emit = Instant::now();
        }

        write_batch_done(stream)
            .await
            .map_err(|e| (P2pHistoryStatus::Failed, e.to_string()))?;

        match read_json_frame::<_, ControlMessage>(stream, DataFrameKind::ControlJson).await {
            Ok(ControlMessage::TransferAck { ok: true, .. }) => Ok(()),
            Ok(ControlMessage::TransferAck { ok: false, error }) => Err((
                P2pHistoryStatus::Failed,
                error.unwrap_or_else(|| "falha de integridade no receptor".to_owned()),
            )),
            Err(e) => Err((
                P2pHistoryStatus::Failed,
                format!("sem confirmação final: {e}"),
            )),
            _ => Ok(()),
        }
    }
    .await;

    if let Ok(mut st) = shared.lock() {
        st.active_cancels.remove(&transfer_id);
    }

    let (status, error_message) = match result {
        Ok(()) => (P2pHistoryStatus::Completed, None),
        Err((st, msg)) => (st, Some(msg)),
    };

    let _ = event_tx.send(P2pEvent::TransferCompleted(P2pTransferRecord {
        transfer_id,
        direction: P2pDirection::Send,
        peer_name: CompactString::from(peer_name),
        route,
        title,
        file_count: summary.file_count,
        total_bytes: summary.total_bytes,
        status,
        error_message,
        save_dir: None,
        saved_paths: Vec::new(),
        timestamp_label: CompactString::from(Local::now().format("%H:%M").to_string()),
    }));
}

/// Recebe streaming de arquivos/pastas com sanitização de caminho, gravação atômica `.part` e verificação BLAKE3.
#[allow(clippy::too_many_arguments)]
async fn stream_receive_batch(
    stream: &mut Stream,
    _manifest: &[WireManifestItem],
    summary: &P2pManifestSummary,
    peer_name: &str,
    route: P2pConnectionRoute,
    save_dir: &Path,
    shared: Arc<Mutex<SharedEngineState>>,
    event_tx: mpsc::UnboundedSender<P2pEvent>,
) {
    let cancel = CancellationToken::new();
    let transfer_id = match shared.lock() {
        Ok(mut st) => {
            let id = st.alloc_transfer_id();
            st.active_cancels.insert(id, cancel.clone());
            id
        }
        Err(_) => return,
    };

    let files_total = summary.file_count.max(1);
    let bytes_total = summary.total_bytes;
    let started = Instant::now();
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut bytes_done = 0u64;
    let mut files_done = 0usize;
    let mut saved_paths: Vec<PathBuf> = Vec::new();
    let mut top_level_map: HashMap<String, PathBuf> = HashMap::new();
    let title = format_batch_title(summary);

    let result: Result<(), (P2pHistoryStatus, String)> = async {
        tokio::fs::create_dir_all(save_dir)
            .await
            .map_err(|e| (P2pHistoryStatus::Failed, format!("falha ao preparar pasta destino: {e}")))?;

        loop {
            if cancel.is_cancelled() {
                return Err((P2pHistoryStatus::Cancelled, "Cancelado pelo usuário".to_owned()));
            }
            let (kind, payload) = read_raw_frame(stream)
                .await
                .map_err(|e| (P2pHistoryStatus::Failed, e.to_string()))?;

            match kind {
                DataFrameKind::BatchDone => break,
                DataFrameKind::FileStart => {
                    let meta: FileStartMeta = serde_json::from_slice(&payload)
                        .map_err(|e| (P2pHistoryStatus::Failed, e.to_string()))?;
                    let clean_rel = sanitize_p2p_rel_path(&meta.rel_path)
                        .map_err(|e| (P2pHistoryStatus::Failed, e))?;

                    // Resolve colisão no componente raiz para preservar estrutura de pastas sem sobrescrever!
                    let dest_path = resolve_safe_dest(save_dir, &clean_rel, meta.is_dir, &mut top_level_map);

                    if meta.is_dir {
                        tokio::fs::create_dir_all(&dest_path)
                            .await
                            .map_err(|e| (P2pHistoryStatus::Failed, e.to_string()))?;
                        if clean_rel.components().count() == 1 {
                            saved_paths.push(dest_path);
                        }
                        continue;
                    }

                    if let Some(parent) = dest_path.parent() {
                        tokio::fs::create_dir_all(parent)
                            .await
                            .map_err(|e| (P2pHistoryStatus::Failed, e.to_string()))?;
                    }

                    let part_path = partial_receive_path(&dest_path, transfer_id, meta.index);
                    let mut guard = TempPartGuard::new(part_path.clone());
                    let mut out_file = tokio::fs::File::create(&part_path)
                        .await
                        .map_err(|e| (P2pHistoryStatus::Failed, e.to_string()))?;
                    let mut hasher = blake3::Hasher::new();

                    loop {
                        if cancel.is_cancelled() {
                            return Err((P2pHistoryStatus::Cancelled, "Cancelado pelo usuário".to_owned()));
                        }
                        let (inner_kind, inner_payload) = read_raw_frame(stream)
                            .await
                            .map_err(|e| (P2pHistoryStatus::Failed, e.to_string()))?;
                        match inner_kind {
                            DataFrameKind::FileChunk => {
                                hasher.update(&inner_payload);
                                out_file
                                    .write_all(&inner_payload)
                                    .await
                                    .map_err(|e| (P2pHistoryStatus::Failed, e.to_string()))?;
                                bytes_done = bytes_done.saturating_add(inner_payload.len() as u64);

                                if last_emit.elapsed() >= Duration::from_millis(40) {
                                    emit_progress(
                                        &event_tx,
                                        transfer_id,
                                        P2pDirection::Receive,
                                        peer_name,
                                        route,
                                        &meta.rel_path,
                                        files_done,
                                        files_total,
                                        bytes_done,
                                        bytes_total,
                                        started,
                                    );
                                    last_emit = Instant::now();
                                }
                            }
                            DataFrameKind::FileEnd => {
                                let end_meta: FileEndMeta = serde_json::from_slice(&inner_payload)
                                    .map_err(|e| (P2pHistoryStatus::Failed, e.to_string()))?;
                                out_file
                                    .flush()
                                    .await
                                    .map_err(|e| (P2pHistoryStatus::Failed, e.to_string()))?;
                                drop(out_file);

                                let computed = hasher.finalize().to_hex().to_string();
                                if !constant_time_eq_str(&computed, &end_meta.blake3_hex) {
                                    return Err((
                                        P2pHistoryStatus::Failed,
                                        format!(
                                            "falha de integridade BLAKE3 em {} (arquivo descartado)",
                                            meta.rel_path
                                        ),
                                    ));
                                }

                                // Nunca aplica +x automaticamente no Linux.
                                #[cfg(unix)]
                                {
                                    use std::os::unix::fs::PermissionsExt;
                                    let _ = tokio::fs::set_permissions(
                                        &part_path,
                                        std::fs::Permissions::from_mode(0o644),
                                    )
                                    .await;
                                }

                                tokio::fs::rename(&part_path, &dest_path)
                                    .await
                                    .map_err(|e| (P2pHistoryStatus::Failed, e.to_string()))?;
                                guard.disarm();

                                if clean_rel.components().count() == 1 {
                                    saved_paths.push(dest_path.clone());
                                }
                                files_done += 1;
                                emit_progress(
                                    &event_tx,
                                    transfer_id,
                                    P2pDirection::Receive,
                                    peer_name,
                                    route,
                                    &meta.rel_path,
                                    files_done,
                                    files_total,
                                    bytes_done,
                                    bytes_total,
                                    started,
                                );
                                last_emit = Instant::now();
                                break;
                            }
                            other => {
                                return Err((
                                    P2pHistoryStatus::Failed,
                                    format!("frame inesperado durante recebimento: {other:?}"),
                                ));
                            }
                        }
                    }
                }
                other => {
                    return Err((
                        P2pHistoryStatus::Failed,
                        format!("frame de protocolo inesperado: {other:?}"),
                    ));
                }
            }
        }
        Ok(())
    }
    .await;

    if let Ok(mut st) = shared.lock() {
        st.active_cancels.remove(&transfer_id);
    }

    let (status, error_message) = match result {
        Ok(()) => {
            let _ = write_json_frame(
                stream,
                DataFrameKind::ControlJson,
                &ControlMessage::TransferAck {
                    ok: true,
                    error: None,
                },
            )
            .await;
            (P2pHistoryStatus::Completed, None)
        }
        Err((st, msg)) => {
            let _ = write_json_frame(
                stream,
                DataFrameKind::ControlJson,
                &ControlMessage::TransferAck {
                    ok: false,
                    error: Some(msg.clone()),
                },
            )
            .await;
            (st, Some(msg))
        }
    };

    let _ = event_tx.send(P2pEvent::TransferCompleted(P2pTransferRecord {
        transfer_id,
        direction: P2pDirection::Receive,
        peer_name: CompactString::from(peer_name),
        route,
        title,
        file_count: summary.file_count,
        total_bytes: summary.total_bytes,
        status,
        error_message,
        save_dir: Some(save_dir.to_path_buf()),
        saved_paths,
        timestamp_label: CompactString::from(Local::now().format("%H:%M").to_string()),
    }));
}

fn resolve_safe_dest(
    save_dir: &Path,
    clean_rel: &Path,
    is_dir: bool,
    top_level_map: &mut HashMap<String, PathBuf>,
) -> PathBuf {
    let mut comps = clean_rel.components();
    let Some(first) = comps.next() else {
        return save_dir.to_path_buf();
    };
    let first_str = first.as_os_str().to_string_lossy().into_owned();
    let rest: PathBuf = comps.collect();

    if rest.as_os_str().is_empty() {
        if is_dir {
            let chosen = top_level_map
                .entry(first_str)
                .or_insert_with(|| unique_destination_path(&save_dir.join(first.as_os_str())))
                .clone();
            return chosen;
        }
        return unique_destination_path(&save_dir.join(first.as_os_str()));
    }

    let mapped_root = top_level_map
        .entry(first_str)
        .or_insert_with(|| unique_destination_path(&save_dir.join(first.as_os_str())))
        .clone();
    mapped_root.join(rest)
}

#[allow(clippy::too_many_arguments)]
fn emit_progress(
    event_tx: &mpsc::UnboundedSender<P2pEvent>,
    transfer_id: u64,
    direction: P2pDirection,
    peer_name: &str,
    route: P2pConnectionRoute,
    current_file: &str,
    files_done: usize,
    files_total: usize,
    bytes_done: u64,
    bytes_total: u64,
    started: Instant,
) {
    let elapsed = started.elapsed().as_secs_f64().max(0.001);
    let speed = bytes_done as f64 / elapsed;
    let remaining = bytes_total.saturating_sub(bytes_done);
    let eta_secs = if speed > 1.0 && remaining > 0 {
        Some((remaining as f64 / speed).ceil() as u64)
    } else {
        Some(0)
    };

    let _ = event_tx.send(P2pEvent::TransferProgress(P2pTransferSnapshot {
        transfer_id,
        direction,
        peer_name: CompactString::from(peer_name),
        route,
        current_file: current_file.to_owned(),
        files_done,
        files_total,
        bytes_done,
        bytes_total,
        speed_bytes_per_sec: speed,
        eta_secs,
    }));
}

fn format_batch_title(summary: &P2pManifestSummary) -> String {
    if summary.preview_names.is_empty() {
        return format!("{} arquivo(s)", summary.file_count);
    }
    if summary.preview_names.len() == 1 {
        return summary.preview_names[0].clone();
    }
    format!(
        "{} + {} item(ns)",
        summary.preview_names[0],
        summary.preview_names.len().saturating_sub(1)
    )
}

fn constant_time_eq_str(a: &str, b: &str) -> bool {
    let ba = a.as_bytes();
    let bb = b.as_bytes();
    if ba.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ba.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vagnarok_p2p_{tag}_{}_{}",
            std::process::id(),
            rand::random::<u32>()
        ));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    async fn wait_for_listen_addr(rx: &mut mpsc::UnboundedReceiver<P2pEvent>) -> String {
        tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(ev) = rx.recv().await {
                if let P2pEvent::NetworkStatus(st) = ev
                    && let Some(addr) = st.listen_addrs.iter().find(|a| a.starts_with("/ip4/"))
                {
                    return addr.replace("/ip4/0.0.0.0/", "/ip4/127.0.0.1/");
                }
            }
            panic!("engine encerrado antes de abrir porta QUIC");
        })
        .await
        .expect("timeout aguardando listen addr QUIC")
    }

    #[tokio::test]
    async fn quic_loopback_code_pairing_and_bidirectional_transfer_roundtrip() {
        let root = temp_dir("quic_bidir");
        let src_a = root.join("src_a");
        let src_b = root.join("src_b");
        let dst_a = root.join("dst_a");
        let dst_b = root.join("dst_b");
        fs::create_dir_all(src_a.join("pasta_jogo")).expect("mkdir src_a");
        fs::create_dir_all(&src_b).expect("mkdir src_b");
        fs::create_dir_all(&dst_a).expect("mkdir dst_a");
        fs::create_dir_all(&dst_b).expect("mkdir dst_b");

        let payload_a = vec![0x5Au8; 320 * 1024]; // > 256 KiB chunk
        let payload_b = b"resposta bidirecional do peer B via QUIC!".to_vec();
        fs::write(src_a.join("pasta_jogo/save.bin"), &payload_a).expect("write save");
        fs::write(src_a.join("pasta_jogo/vazio.txt"), b"").expect("write empty");
        fs::write(src_b.join("retorno.txt"), &payload_b).expect("write retorno");

        let mut peer_a = spawn_p2p_engine(P2pConfig {
            device_name: "Peer-A-Linux".to_owned(),
            lan_discoverable: false,
            internet_enabled: false,
            relay_addr: None,
            default_save_dir: dst_a.clone(),
        })
        .expect("spawn peer A");

        let mut peer_b = spawn_p2p_engine(P2pConfig {
            device_name: "Peer-B-Windows".to_owned(),
            lan_discoverable: false,
            internet_enabled: false,
            relay_addr: None,
            default_save_dir: dst_b.clone(),
        })
        .expect("spawn peer B");

        let addr_a = wait_for_listen_addr(&mut peer_a.event_rx).await;
        let _addr_b = wait_for_listen_addr(&mut peer_b.event_rx).await;

        // 1) Peer A gera código e anuncia a pasta.
        let code = "7-tigre-azul-49".to_owned();
        peer_a.send(P2pCommand::StartCodeShare {
            files: vec![src_a.join("pasta_jogo")],
            forced_code: Some(code.clone()),
        });

        tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(ev) = peer_a.event_rx.recv().await {
                if let P2pEvent::CodeReady { code: got, .. } = ev {
                    assert_eq!(got, code);
                    break;
                }
            }
        })
        .await
        .expect("timeout CodeReady");

        // 2) Peer B conecta ao Multiaddr QUIC de A usando o código SPAKE2.
        peer_b.send(P2pCommand::DialDirectAddr {
            addr: addr_a,
            code: Some(code),
            save_dir: dst_b.clone(),
        });

        // Peer B recebe IncomingRequest e aceita explicitamente.
        let req_id = tokio::time::timeout(Duration::from_secs(8), async {
            while let Some(ev) = peer_b.event_rx.recv().await {
                if let P2pEvent::IncomingRequest(req) = ev {
                    assert_eq!(req.sender_device.as_str(), "Peer-A-Linux");
                    assert_eq!(req.summary.file_count, 2);
                    return req.request_id;
                }
            }
            panic!("não recebeu IncomingRequest");
        })
        .await
        .expect("timeout IncomingRequest");

        peer_b.send(P2pCommand::RespondIncoming {
            request_id: req_id,
            accept: true,
            save_dir: dst_b.clone(),
        });

        // Aguarda conclusão da transferência A -> B em ambos os lados.
        let rx_done_b = tokio::time::timeout(Duration::from_secs(10), async {
            while let Some(ev) = peer_b.event_rx.recv().await {
                if let P2pEvent::TransferCompleted(rec) = ev {
                    return rec;
                }
            }
            panic!("peer B não recebeu TransferCompleted");
        })
        .await
        .expect("timeout rx B");
        assert_eq!(rx_done_b.status, P2pHistoryStatus::Completed);
        assert_eq!(
            fs::read(dst_b.join("pasta_jogo/save.bin")).expect("read save"),
            payload_a
        );
        assert_eq!(
            fs::read(dst_b.join("pasta_jogo/vazio.txt")).expect("read empty"),
            b""
        );

        let tx_done_a = tokio::time::timeout(Duration::from_secs(10), async {
            while let Some(ev) = peer_a.event_rx.recv().await {
                if let P2pEvent::TransferCompleted(rec) = ev {
                    return rec;
                }
            }
            panic!("peer A não recebeu TransferCompleted");
        })
        .await
        .expect("timeout tx A");
        assert_eq!(tx_done_a.status, P2pHistoryStatus::Completed);

        // 3) Modo bidirecional: agora Peer B envia arquivo de volta para Peer A na MESMA sessão!
        peer_b.send(P2pCommand::SendFilesInSession {
            files: vec![src_b.join("retorno.txt")],
        });

        let rx_done_a = tokio::time::timeout(Duration::from_secs(10), async {
            while let Some(ev) = peer_a.event_rx.recv().await {
                if let P2pEvent::TransferCompleted(rec) = ev {
                    return rec;
                }
            }
            panic!("peer A não recebeu retorno bidirecional");
        })
        .await
        .expect("timeout retorno bidirecional A");
        assert_eq!(rx_done_a.status, P2pHistoryStatus::Completed);
        assert_eq!(
            fs::read(dst_a.join("retorno.txt")).expect("read retorno"),
            payload_b
        );

        peer_a.send(P2pCommand::Shutdown);
        peer_b.send(P2pCommand::Shutdown);
        let _ = fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn quic_spake2_rejects_wrong_code_and_invalidates_offer() {
        let root = temp_dir("quic_wrong_code");
        let f = root.join("segredo.txt");
        fs::write(&f, b"top-secret").expect("write");

        let mut peer_a = spawn_p2p_engine(P2pConfig {
            device_name: "Sender".to_owned(),
            lan_discoverable: false,
            internet_enabled: false,
            relay_addr: None,
            default_save_dir: root.clone(),
        })
        .expect("spawn A");
        let mut peer_b = spawn_p2p_engine(P2pConfig {
            device_name: "Attacker".to_owned(),
            lan_discoverable: false,
            internet_enabled: false,
            relay_addr: None,
            default_save_dir: root.clone(),
        })
        .expect("spawn B");

        let addr_a = wait_for_listen_addr(&mut peer_a.event_rx).await;
        let _ = wait_for_listen_addr(&mut peer_b.event_rx).await;

        peer_a.send(P2pCommand::StartCodeShare {
            files: vec![f],
            forced_code: Some("5-lobo-prata-33".to_owned()),
        });
        tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(ev) = peer_a.event_rx.recv().await {
                if matches!(ev, P2pEvent::CodeReady { .. }) {
                    break;
                }
            }
        })
        .await
        .expect("code ready");

        // Código errado (slot diferente → ProbeSlot retorna false; nenhum arquivo vaza).
        peer_b.send(P2pCommand::DialDirectAddr {
            addr: addr_a,
            code: Some("5-lobo-prata-99".to_owned()),
            save_dir: root.join("rx"),
        });

        let leaked = tokio::time::timeout(Duration::from_millis(600), async {
            while let Some(ev) = peer_b.event_rx.recv().await {
                if matches!(ev, P2pEvent::IncomingRequest(_)) {
                    return true;
                }
            }
            false
        })
        .await
        .unwrap_or(false);
        assert!(!leaked, "código incorreto nunca pode receber oferta");

        peer_a.send(P2pCommand::Shutdown);
        peer_b.send(P2pCommand::Shutdown);
        let _ = fs::remove_dir_all(&root);
    }
}
