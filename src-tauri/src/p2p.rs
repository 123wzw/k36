use anyhow::{anyhow, Result};
use libp2p::{
    core::{
        muxing::StreamMuxerBox,
        transport::{Boxed},
        upgrade,
    },
    gossipsub::{
        self, Event as GossipsubEvent, Gossipsub, IdentTopic as Topic, MessageAuthenticity,
        MessageId, ValidationMode,
    },
    identify::{self, Event as IdentifyEvent},
    identity::Keypair,
    kad::{self, store::MemoryStore, Kademlia, KademliaEvent},
    mdns::{self, Event as MdnsEvent},
    noise,
    ping::{self, Event as PingEvent},
    swarm::{SwarmBuilder},
    tcp, yamux, Multiaddr, NetworkBehaviour, PeerId, Swarm, Transport,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::sync::mpsc;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SyncMessage {
    NoteUpdate {
        note_id: String,
        title: String,
        content: Vec<u8>,
        version: i64,
        sender_id: String,
        checksum: Vec<u8>,
        timestamp: i64,
    },
    FullSyncRequest {
        sender_id: String,
        timestamp: i64,
    },
    FullSyncResponse {
        notes: Vec<SyncNote>,
        sender_id: String,
        timestamp: i64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncNote {
    pub id: String,
    pub title: String,
    pub content: Vec<u8>,
    pub version: i64,
    pub created_at: String,
    pub updated_at: String,
    pub checksum: Vec<u8>,
}

impl SyncMessage {
    pub fn compute_checksum(&self) -> Vec<u8> {
        let mut hasher = Sha256::new();
        match self {
            SyncMessage::NoteUpdate { note_id, title, content, version, sender_id, timestamp, .. } => {
                hasher.update(b"note_update");
                hasher.update(note_id.as_bytes());
                hasher.update(title.as_bytes());
                hasher.update(content);
                hasher.update(&version.to_le_bytes());
                hasher.update(sender_id.as_bytes());
                hasher.update(&timestamp.to_le_bytes());
            }
            SyncMessage::FullSyncRequest { sender_id, timestamp } => {
                hasher.update(b"full_sync_request");
                hasher.update(sender_id.as_bytes());
                hasher.update(&timestamp.to_le_bytes());
            }
            SyncMessage::FullSyncResponse { notes, sender_id, timestamp } => {
                hasher.update(b"full_sync_response");
                for note in notes {
                    hasher.update(note.id.as_bytes());
                    hasher.update(&note.content);
                    hasher.update(&note.version.to_le_bytes());
                }
                hasher.update(sender_id.as_bytes());
                hasher.update(&timestamp.to_le_bytes());
            }
        }
        hasher.finalize().to_vec()
    }

    pub fn verify_checksum(&self) -> bool {
        match self {
            SyncMessage::NoteUpdate { checksum, .. } => {
                let computed = self.compute_checksum();
                &computed == checksum
            }
            _ => true,
        }
    }
}

pub fn compute_content_checksum(content: &[u8]) -> Vec<u8> {
    let mut hasher = Sha256::new();
    hasher.update(content);
    hasher.finalize().to_vec()
}

#[derive(NetworkBehaviour)]
#[behaviour(to_swarm = "AppBehaviourEvent")]
pub struct AppBehaviour {
    pub gossipsub: Gossipsub,
    pub kademlia: Kademlia<MemoryStore>,
    pub mdns: mdns::tokio::Behaviour,
    pub identify: identify::Behaviour,
    pub ping: ping::Behaviour,
}

#[derive(Debug)]
pub enum AppBehaviourEvent {
    Gossipsub(GossipsubEvent),
    Kademlia(KademliaEvent),
    Mdns(MdnsEvent),
    Identify(IdentifyEvent),
    Ping(PingEvent),
}

impl From<GossipsubEvent> for AppBehaviourEvent {
    fn from(event: GossipsubEvent) -> Self {
        AppBehaviourEvent::Gossipsub(event)
    }
}

impl From<KademliaEvent> for AppBehaviourEvent {
    fn from(event: KademliaEvent) -> Self {
        AppBehaviourEvent::Kademlia(event)
    }
}

impl From<MdnsEvent> for AppBehaviourEvent {
    fn from(event: MdnsEvent) -> Self {
        AppBehaviourEvent::Mdns(event)
    }
}

impl From<IdentifyEvent> for AppBehaviourEvent {
    fn from(event: IdentifyEvent) -> Self {
        AppBehaviourEvent::Identify(event)
    }
}

impl From<PingEvent> for AppBehaviourEvent {
    fn from(event: PingEvent) -> Self {
        AppBehaviourEvent::Ping(event)
    }
}

pub enum NetworkCommand {
    Broadcast(SyncMessage),
}

pub struct P2PNetwork {
    pub local_peer_id: PeerId,
    pub swarm: Swarm<AppBehaviour>,
    pub topic: Topic,
    pub command_rx: mpsc::Receiver<NetworkCommand>,
}

impl P2PNetwork {
    pub async fn new() -> Result<(Self, mpsc::Sender<NetworkCommand>)> {
        let id_keys = Keypair::generate_ed25519();
        let local_peer_id = PeerId::from(id_keys.public());

        let noise_keys = noise::Config::new(&id_keys)
            .map_err(|e| anyhow!("Failed to create noise keys: {}", e))?;

        let tcp_transport = tcp::tokio::Transport::new(tcp::Config::new().nodelay(true));
        
        let yamux_config = yamux::Config::default();

        let transport = tcp_transport
            .upgrade(upgrade::Version::V1)
            .authenticate(noise_keys)
            .multiplex(yamux_config)
            .map(|(peer_id, muxer), _| (peer_id, StreamMuxerBox::new(muxer)))
            .map_err(|e| anyhow!("Transport error: {}", e))
            .boxed();

        let topic = Topic::new("p2p-notes-sync");

        let gossipsub_config = gossipsub::ConfigBuilder::default()
            .heartbeat_interval(Duration::from_secs(1))
            .validation_mode(ValidationMode::Permissive)
            .message_id_fn(|msg| {
                let mut hasher = Sha256::new();
                hasher.update(&msg.data);
                MessageId::from(hasher.finalize().to_vec())
            })
            .build()
            .map_err(|e| anyhow!("Gossipsub config error: {}", e))?;

        let mut gossipsub = Gossipsub::new(
            MessageAuthenticity::Signed(id_keys.clone()),
            gossipsub_config,
        )?;
        gossipsub.subscribe(&topic)?;

        let store = MemoryStore::new(local_peer_id);
        let kademlia = Kademlia::new(local_peer_id, store);

        let mdns = mdns::tokio::Behaviour::new(
            mdns::Config::default(),
            local_peer_id,
        )?;

        let identify_config = identify::Config::new(
            "/p2p-notes/1.0.0".to_string(),
            id_keys.public(),
        );
        let identify = identify::Behaviour::new(identify_config);

        let ping = ping::Behaviour::new(ping::Config::new());

        let behaviour = AppBehaviour {
            gossipsub,
            kademlia,
            mdns,
            identify,
            ping,
        };

        let swarm = SwarmBuilder::with_tokio_executor(
            transport,
            behaviour,
            local_peer_id,
        )
        .build();

        let (command_tx, command_rx) = mpsc::channel::<NetworkCommand>(100);

        Ok((Self {
            local_peer_id,
            swarm,
            topic,
            command_rx,
        }, command_tx))
    }

    pub fn start_listening(&mut self) -> Result<()> {
        let addr: Multiaddr = "/ip4/0.0.0.0/tcp/0".parse()?;
        self.swarm.listen_on(addr)?;
        Ok(())
    }

    pub fn broadcast_message(&mut self, message: &SyncMessage) -> Result<()> {
        let data = bincode::serialize(message)
            .map_err(|e| anyhow!("Bincode serialization error: {}", e))?;
        
        self.swarm
            .behaviour_mut()
            .gossipsub
            .publish(self.topic.clone(), data)
            .map_err(|e| anyhow!("Broadcast error: {}", e))?;
        Ok(())
    }

    pub fn dial_peer(&mut self, peer_id: PeerId, addr: Multiaddr) -> Result<()> {
        self.swarm
            .behaviour_mut()
            .kademlia
            .add_address(&peer_id, addr);
        Ok(())
    }
}

pub fn deserialize_message(data: &[u8]) -> Result<SyncMessage> {
    bincode::deserialize(data)
        .map_err(|e| anyhow!("Bincode deserialization error: {}", e))
}
