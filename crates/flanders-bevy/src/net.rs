//! Native multiplayer transport.
//!
//! The browser finds other players through public Nostr relays and then needs a
//! direct WebRTC path, which strict home routers, phone networks and office
//! firewalls often block. The native game uses iroh instead: QUIC connections
//! dialled by public key, which
//!
//! - punch through NAT on their own, and ask the home router to open a port
//!   (UPnP, NAT-PMP, PCP) when it allows that;
//! - fall back to relay servers reached over HTTPS on port 443, which nearly
//!   every network lets through, so two players can always reach each other;
//! - move from the relay to a direct path as soon as one is found.
//!
//! Players meet in a room named after their world. A room is an iroh-gossip
//! topic: every message reaches every member over a mesh, without a server.
//! Someone hosts and copies an invite (their address and the world's name);
//! the others join with it, and anyone in the room can invite more.
//!
//! Every message is signed with the player's key, because gossip passes
//! messages on through other members.

use std::{
    path::PathBuf,
    sync::{Mutex, mpsc},
    thread,
    time::Duration,
};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use futures_lite::StreamExt;
use iroh::{
    Endpoint, EndpointAddr, EndpointId, PublicKey, RelayMode, SecretKey, Signature,
    address_lookup::memory::MemoryLookup, endpoint::presets, protocol::Router,
};
use iroh_gossip::{Event, Gossip, GossipReceiver, GossipSender, TopicId};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc as async_mpsc;

/// Changes whenever the room's messages change shape.
pub(crate) const PROTOCOL: u32 = 1;
const INVITE_PREFIX: &str = "flanders1:";
/// The largest room message; bigger things are sent in pieces.
pub(crate) const MAX_MESSAGE: usize = 60 * 1024;

/// What the game asks of the network.
pub(crate) enum Request {
    /// Join the room of `world`, through the members named in `invites`.
    Join {
        world: String,
        invites: Vec<Invite>,
    },
    /// Send a message to everybody in the room.
    Broadcast(Vec<u8>),
    Leave,
}

/// What the network tells the game.
#[derive(Debug)]
pub(crate) enum Notice {
    /// The endpoint is up: our id, and whether a relay is reachable.
    Online {
        id: String,
        relayed: bool,
    },
    /// An invite others can use to join the room we are in. It changes as our addresses do.
    Invite(String),
    /// A member's connection came up or went down.
    Neighbour {
        id: String,
        up: bool,
    },
    /// How a member's connection goes: straight between the two machines, or through a relay.
    Route {
        id: String,
        direct: bool,
    },
    /// A signed message from a member.
    Message {
        from: String,
        body: Vec<u8>,
    },
    Error(String),
}

/// How to reach a room: one member's address and the world's name.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Invite {
    pub world: String,
    pub addr: EndpointAddr,
}

impl Invite {
    pub(crate) fn encode(&self) -> String {
        let json = serde_json::to_vec(self).expect("an invite serializes");
        format!("{INVITE_PREFIX}{}", URL_SAFE_NO_PAD.encode(json))
    }

    pub(crate) fn decode(text: &str) -> Result<Self, String> {
        let body = text
            .trim()
            .strip_prefix(INVITE_PREFIX)
            .ok_or("That is not a Flanders invite.")?;
        let json = URL_SAFE_NO_PAD
            .decode(body.trim())
            .map_err(|_| "The invite is damaged: copy all of it.")?;
        let invite: Self =
            serde_json::from_slice(&json).map_err(|_| "The invite is damaged: copy all of it.")?;
        if invite.world.trim().is_empty() || invite.world.len() > 64 {
            return Err("The invite names no world.".into());
        }
        Ok(invite)
    }
}

/// The room of a world: everyone who plays it with the same rules meets here.
pub(crate) fn topic(world: &str) -> TopicId {
    let digest = ring::digest::digest(
        &ring::digest::SHA256,
        format!("flanders/room/{PROTOCOL}/{}", world.trim().to_lowercase()).as_bytes(),
    );
    TopicId::from_bytes(digest.as_ref().try_into().expect("SHA-256 is 32 bytes"))
}

#[derive(Serialize, Deserialize)]
struct Envelope {
    from: PublicKey,
    body: Vec<u8>,
    signature: Signature,
}

fn seal(key: &SecretKey, topic: TopicId, body: Vec<u8>) -> Vec<u8> {
    let signature = key.sign(&signed_bytes(topic, &body));
    serde_json::to_vec(&Envelope {
        from: key.public(),
        body,
        signature,
    })
    .expect("an envelope serializes")
}

/// Opens an envelope, checking that its sender signed it for this room.
fn open(topic: TopicId, bytes: &[u8]) -> Option<(PublicKey, Vec<u8>)> {
    if bytes.len() > MAX_MESSAGE {
        return None;
    }
    let envelope: Envelope = serde_json::from_slice(bytes).ok()?;
    envelope
        .from
        .verify(&signed_bytes(topic, &envelope.body), &envelope.signature)
        .ok()?;
    Some((envelope.from, envelope.body))
}

fn signed_bytes(topic: TopicId, body: &[u8]) -> Vec<u8> {
    let mut bytes = b"flanders-room-message\0".to_vec();
    bytes.extend_from_slice(topic.as_bytes());
    bytes.extend_from_slice(body);
    bytes
}

/// The game's side of the network thread.
pub(crate) struct Link {
    requests: async_mpsc::UnboundedSender<Request>,
    notices: Mutex<mpsc::Receiver<Notice>>,
}

impl Link {
    pub(crate) fn send(&self, request: Request) {
        let _ = self.requests.send(request);
    }

    pub(crate) fn drain(&self) -> Vec<Notice> {
        self.notices
            .lock()
            .map(|notices| notices.try_iter().collect())
            .unwrap_or_default()
    }
}

/// How the endpoint reaches the internet.
#[derive(Clone)]
pub(crate) enum Relays {
    /// number 0's public relays and address lookup (the default).
    Public,
    /// No relays: direct and local-network connections only (tests, LAN parties).
    None,
}

/// Starts the network thread with the player's key.
pub(crate) fn start(key: SecretKey, relays: Relays) -> Link {
    let (requests, mut incoming) = async_mpsc::unbounded_channel();
    let (notify, notices) = mpsc::channel();
    thread::Builder::new()
        .name("flanders-net".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ = notify.send(Notice::Error(format!("Network thread: {error}")));
                    return;
                }
            };
            runtime.block_on(async move {
                if let Err(error) = run(key, relays, &mut incoming, &notify).await {
                    let _ = notify.send(Notice::Error(error));
                }
            });
        })
        .expect("the network thread starts");
    Link {
        requests,
        notices: Mutex::new(notices),
    }
}

async fn run(
    key: SecretKey,
    relays: Relays,
    requests: &mut async_mpsc::UnboundedReceiver<Request>,
    notify: &mpsc::Sender<Notice>,
) -> Result<(), String> {
    let builder = match relays {
        Relays::Public => Endpoint::builder(presets::N0),
        Relays::None => Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled),
    };
    let endpoint = builder
        .secret_key(key.clone())
        .bind()
        .await
        .map_err(|error| format!("Could not open the network: {error}"))?;
    let lookup = MemoryLookup::new();
    if let Ok(services) = endpoint.address_lookup() {
        services.add(lookup.clone());
    }
    let gossip = Gossip::builder()
        .max_message_size(MAX_MESSAGE + 1024)
        .spawn(endpoint.clone());
    let router = Router::builder(endpoint.clone())
        .accept(iroh_gossip::ALPN, gossip.clone())
        .spawn();
    let relayed = matches!(relays, Relays::Public)
        && tokio::time::timeout(Duration::from_secs(8), endpoint.online())
            .await
            .is_ok();
    let _ = notify.send(Notice::Online {
        id: endpoint.id().to_string(),
        relayed,
    });

    let mut room: Option<(String, TopicId, GossipSender)> = None;
    let mut receiver: Option<GossipReceiver> = None;
    let mut announced: Option<String> = None;
    let mut neighbours: std::collections::HashMap<EndpointId, Option<bool>> = Default::default();
    let mut addresses = tokio::time::interval(Duration::from_secs(3));
    loop {
        tokio::select! {
            request = requests.recv() => {
                let Some(request) = request else { break };
                match request {
                    Request::Join { world, invites } => {
                        let bootstrap: Vec<EndpointId> = invites
                            .iter()
                            .filter(|invite| invite.addr.id != endpoint.id())
                            .map(|invite| {
                                lookup.add_endpoint_info(invite.addr.clone());
                                invite.addr.id
                            })
                            .collect();
                        let id = topic(&world);
                        match gossip.subscribe(id, bootstrap).await {
                            Ok(subscription) => {
                                let (sender, events) = subscription.split();
                                room = Some((world, id, sender));
                                receiver = Some(events);
                                announced = None;
                            }
                            Err(error) => {
                                let _ = notify.send(Notice::Error(format!("Could not join the room: {error}")));
                            }
                        }
                    }
                    Request::Broadcast(body) => {
                        if let Some((_, id, sender)) = &room {
                            let sealed = seal(&key, *id, body);
                            if let Err(error) = sender.broadcast(sealed.into()).await {
                                let _ = notify.send(Notice::Error(format!("Could not send: {error}")));
                            }
                        }
                    }
                    Request::Leave => {
                        room = None;
                        receiver = None;
                        neighbours.clear();
                    }
                }
            }
            event = async {
                match receiver.as_mut() {
                    Some(events) => events.next().await,
                    None => std::future::pending().await,
                }
            } => {
                match event {
                    Some(Ok(Event::Received(message))) => {
                        if let Some((_, id, _)) = &room
                            && let Some((from, body)) = open(*id, &message.content)
                            && from != endpoint.id()
                        {
                            let _ = notify.send(Notice::Message { from: from.to_string(), body });
                        }
                    }
                    Some(Ok(Event::NeighborUp(id))) => {
                        neighbours.insert(id, None);
                        let _ = notify.send(Notice::Neighbour { id: id.to_string(), up: true });
                    }
                    Some(Ok(Event::NeighborDown(id))) => {
                        neighbours.remove(&id);
                        let _ = notify.send(Notice::Neighbour { id: id.to_string(), up: false });
                    }
                    Some(Ok(_)) => {}
                    Some(Err(error)) => {
                        let _ = notify.send(Notice::Error(format!("Room: {error}")));
                    }
                    None => receiver = None,
                }
            }
            _ = addresses.tick() => {
                if let Some((world, _, _)) = &room {
                    let invite = Invite { world: world.clone(), addr: endpoint.addr() }.encode();
                    if announced.as_ref() != Some(&invite) {
                        let _ = notify.send(Notice::Invite(invite.clone()));
                        announced = Some(invite);
                    }
                }
                for (id, known) in neighbours.iter_mut() {
                    let Some(info) = endpoint.remote_info(*id).await else { continue };
                    let direct = info.addrs().any(|addr| {
                        matches!(addr.usage(), iroh::endpoint::TransportAddrUsage::Active)
                            && !addr.addr().is_relay()
                    });
                    if *known != Some(direct) {
                        *known = Some(direct);
                        let _ = notify.send(Notice::Route { id: id.to_string(), direct });
                    }
                }
            }
        }
    }
    let _ = router.shutdown().await;
    Ok(())
}

/// The player's network key, kept beside the other settings so friends' invites keep working.
pub(crate) fn load_key() -> SecretKey {
    let path: Option<PathBuf> = crate::construction::realm_guide::settings_directory()
        .map(|dir| dir.join("native-network.key"));
    if let Some(path) = &path
        && let Ok(text) = std::fs::read_to_string(path)
        && let Ok(key) = text.trim().parse::<SecretKey>()
    {
        return key;
    }
    let key = SecretKey::generate();
    if let Some(path) = path {
        let hex: String = key.to_bytes().iter().map(|b| format!("{b:02x}")).collect();
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| crate::storage::replace_snapshot(&path, hex.as_bytes()));
        if let Err(error) = written {
            bevy::log::warn!("Could not save the network key: {error}");
        }
    }
    key
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn wait_for(link: &Link, mut wanted: impl FnMut(&Notice) -> bool) -> Option<Notice> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(20) {
            for notice in link.drain() {
                if wanted(&notice) {
                    return Some(notice);
                }
            }
            thread::sleep(Duration::from_millis(50));
        }
        None
    }

    #[test]
    fn invites_round_trip_and_refuse_junk() {
        let key = SecretKey::generate();
        let invite = Invite {
            world: "Gent".into(),
            addr: EndpointAddr::new(key.public()),
        };
        assert_eq!(Invite::decode(&invite.encode()), Ok(invite));
        assert!(Invite::decode("hello").is_err());
        assert!(Invite::decode("flanders1:%%%").is_err());
        assert_ne!(topic("Gent"), topic("Brugge"));
        assert_eq!(topic("Gent"), topic(" gent "));
    }

    #[test]
    fn messages_are_signed_for_their_room() {
        let key = SecretKey::generate();
        let sealed = seal(&key, topic("Gent"), b"hello".to_vec());
        assert_eq!(
            open(topic("Gent"), &sealed),
            Some((key.public(), b"hello".to_vec()))
        );
        assert_eq!(open(topic("Brugge"), &sealed), None);
        let mut forged: Envelope = serde_json::from_slice(&sealed).unwrap();
        forged.body = b"give me your gold".to_vec();
        assert_eq!(
            open(topic("Gent"), &serde_json::to_vec(&forged).unwrap()),
            None
        );
    }

    /// Two players on one machine, without relays: the host's invite brings the
    /// guest into the room and their messages reach each other.
    #[test]
    fn two_players_meet_through_an_invite() {
        let host = start(SecretKey::generate(), Relays::None);
        let guest = start(SecretKey::generate(), Relays::None);
        host.send(Request::Join {
            world: "Gent".into(),
            invites: Vec::new(),
        });
        let Some(Notice::Invite(code)) = wait_for(&host, |n| matches!(n, Notice::Invite(_))) else {
            panic!("the host never made an invite");
        };
        let invite = Invite::decode(&code).unwrap();
        assert_eq!(invite.world, "Gent");
        guest.send(Request::Join {
            world: invite.world.clone(),
            invites: vec![invite],
        });
        assert!(
            wait_for(&guest, |n| matches!(n, Notice::Neighbour { up: true, .. })).is_some(),
            "the guest never reached the host"
        );
        guest.send(Request::Broadcast(b"hail".to_vec()));
        let Some(Notice::Message { body, .. }) =
            wait_for(&host, |n| matches!(n, Notice::Message { .. }))
        else {
            panic!("the host never heard the guest");
        };
        assert_eq!(body, b"hail");
    }
}
