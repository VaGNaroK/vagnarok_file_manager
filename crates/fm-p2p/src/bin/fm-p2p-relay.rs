//! Servidor opcional minúsculo de Rendezvous + Circuit Relay v2 sobre QUIC (`fm-p2p-relay`).
//!
//! Permite hospedar seu próprio ponto de encontro para descoberta instantânea pela Internet
//! e fallback E2EE quando ambos os clientes estão atrás de CGNAT / NAT simétrico estrito.
//!
//! Uso: `fm-p2p-relay --port 4001`

use std::time::Duration;

use futures_util::StreamExt;
use libp2p::{Multiaddr, identify, ping, relay, rendezvous, swarm::SwarmEvent};

#[allow(unreachable_code)]
mod behaviour {
    use libp2p::{identify, ping, relay, rendezvous, swarm::NetworkBehaviour};

    #[derive(NetworkBehaviour)]
    pub(super) struct RelayServerBehaviour {
        pub(super) identify: identify::Behaviour,
        pub(super) ping: ping::Behaviour,
        pub(super) relay: relay::Behaviour,
        pub(super) rendezvous: rendezvous::server::Behaviour,
    }
}

use behaviour::{RelayServerBehaviour, RelayServerBehaviourEvent};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let mut port: u16 = 4001;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if (arg == "--port" || arg == "-p")
            && let Some(val) = args.next()
            && let Ok(parsed) = val.parse::<u16>()
        {
            port = parsed;
        }
    }

    let mut swarm = libp2p::SwarmBuilder::with_new_identity()
        .with_tokio()
        .with_quic()
        .with_behaviour(|key| {
            let local_peer_id = key.public().to_peer_id();
            let relay_cfg = relay::Config {
                max_reservations: 256,
                max_reservations_per_peer: 8,
                reservation_duration: Duration::from_secs(3600),
                max_circuits: 256,
                max_circuits_per_peer: 8,
                max_circuit_duration: Duration::from_secs(3600),
                max_circuit_bytes: 16 * 1024 * 1024 * 1024, // 16 GiB por circuito E2EE
                ..Default::default()
            };
            RelayServerBehaviour {
                identify: identify::Behaviour::new(
                    identify::Config::new("/vagnarok/relay/1.0.0".to_owned(), key.public())
                        .with_agent_version("vagnarok-p2p-relay/1".to_owned()),
                ),
                ping: ping::Behaviour::new(ping::Config::new()),
                relay: relay::Behaviour::new(local_peer_id, relay_cfg),
                rendezvous: rendezvous::server::Behaviour::new(
                    rendezvous::server::Config::default(),
                ),
            }
        })
        .unwrap_or_else(|e| match e {})
        .with_swarm_config(|cfg| cfg.with_idle_connection_timeout(Duration::from_secs(120)))
        .build();

    let listen_v4: Multiaddr = format!("/ip4/0.0.0.0/udp/{port}/quic-v1").parse()?;
    swarm.listen_on(listen_v4)?;

    let local_peer = *swarm.local_peer_id();
    tracing::info!("Vagnarok P2P Relay + Rendezvous iniciado (PeerId: {local_peer})");
    tracing::info!(
        "Configure nas Preferências do app: /ip4/<SEU_IP>/udp/{port}/quic-v1/p2p/{local_peer}"
    );

    while let Some(event) = swarm.next().await {
        match event {
            SwarmEvent::NewListenAddr { address, .. } => {
                tracing::info!("Escutando em {address}/p2p/{local_peer}");
            }
            SwarmEvent::Behaviour(RelayServerBehaviourEvent::Relay(ev)) => {
                tracing::debug!("relay: {ev:?}");
            }
            SwarmEvent::Behaviour(RelayServerBehaviourEvent::Rendezvous(ev)) => {
                tracing::debug!("rendezvous: {ev:?}");
            }
            _ => {}
        }
    }

    Ok(())
}
