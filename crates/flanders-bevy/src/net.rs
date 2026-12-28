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
//! messages on through other members. It has a number of its own as well: gossip
//! drops what it has seen before, and a paused game says the same thing again. The numbers
//! also show when a member repeats what somebody else said earlier: see `Watch`.
//!
//! Members who are known but not connected are called again now and then, so a
//! room heals after a router restarts, and whoever comes back another day finds
//! the others without a new invite.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::PathBuf,
    sync::{Mutex, mpsc},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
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

use crate::peers::{self, Parcel};

/// Changes whenever the room's messages change shape.
pub(crate) const PROTOCOL: u32 = 3;
pub(crate) const INVITE_PREFIX: &str = "flanders1:";
/// The largest room message; bigger things are sent in pieces.
pub(crate) const MAX_MESSAGE: usize = 60 * 1024;
/// How often members who are not connected are called again, while there are fewer than `ENOUGH` who are.
const REDIAL: Duration = Duration::from_secs(12);
const ENOUGH: usize = 3;
/// More members than this are not remembered.
const MEMBERS: usize = 24;

/// What the game asks of the network.
pub(crate) enum Request {
    /// Join the room of `world`, through the members named in `invites`.
    Join {
        world: String,
        invites: Vec<Invite>,
    },
    /// Members to call when they are not connected.
    Know(Vec<Invite>),
    /// Send a message to everybody in the room.
    Broadcast(Vec<u8>),
    /// Send our village to everybody in the room: which life of it, and its snapshot.
    Village(u64, Vec<u8>),
    Leave,
    /// Stop, and say so once what was sent before is on its way.
    Quit(mpsc::Sender<()>),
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
    /// The village of a member, whole again.
    Village {
        from: String,
        life: u64,
        snapshot: Vec<u8>,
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

    /// What the member `from` of the room `world` says about how to reach them. Nobody can speak for another
    /// player, or send us to another room.
    pub(crate) fn from_member(code: &str, from: &str, world: &str) -> Option<Self> {
        let invite = (code.len() <= 4096).then(|| Self::decode(code).ok())??;
        (invite.world == world && invite.addr.id.to_string() == from).then_some(invite)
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

/// An envelope is the sender's key, the signature, and what is signed: the message's number and its body.
const KEY: usize = 32;
const SIGNATURE: usize = 64;
const NUMBER: usize = 8;

fn seal(key: &SecretKey, topic: TopicId, number: u64, body: &[u8]) -> Vec<u8> {
    let mut content = number.to_le_bytes().to_vec();
    content.extend_from_slice(body);
    let signature = key.sign(&signed_bytes(topic, &content));
    let mut sealed = key.public().as_bytes().to_vec();
    sealed.extend_from_slice(&signature.to_bytes());
    sealed.extend(content);
    sealed
}

/// Opens an envelope, checking that its sender signed it for this room: who that is, the message's number and its body.
fn open(topic: TopicId, bytes: &[u8]) -> Option<(PublicKey, u64, &[u8])> {
    if bytes.len() > MAX_MESSAGE {
        return None;
    }
    let (key, rest) = bytes.split_at_checked(KEY)?;
    let (signature, content) = rest.split_at_checked(SIGNATURE)?;
    let from = PublicKey::from_bytes(key.try_into().ok()?).ok()?;
    let signature = Signature::from_bytes(signature.try_into().ok()?);
    from.verify(&signed_bytes(topic, content), &signature).ok()?;
    let (number, body) = content.split_at_checked(NUMBER)?;
    Some((from, u64::from_le_bytes(number.try_into().ok()?), body))
}

/// What one member may send, and what they sent lately. A game sends a greeting, letters and its village: some ten
/// messages a second at most, and a village in up to 24 pieces at once.
struct Watch {
    /// The highest number so far, and the numbers a short while before it.
    last: u64,
    seen: BTreeSet<u64>,
    /// Everything up to here was heard before they gave up their place in the list.
    heard: u64,
    /// How many more messages are taken now, and since when that is counted.
    left: f32,
    at: Instant,
}

impl Watch {
    const PER_SECOND: f32 = 40.0;
    const AT_ONCE: f32 = 160.0;
    /// How much later than others a message may arrive, in the microseconds that numbers count.
    const LATE: u64 = 20_000_000;

    fn new(now: Instant, heard: u64) -> Self {
        Self { last: heard, seen: BTreeSet::new(), heard, left: Self::AT_ONCE, at: now }
    }

    /// Whether a message is new, and not one too many.
    fn takes(&mut self, number: u64, now: Instant) -> bool {
        self.left = (self.left + now.duration_since(self.at).as_secs_f32() * Self::PER_SECOND).min(Self::AT_ONCE);
        self.at = now;
        let oldest = self.last.saturating_sub(Self::LATE);
        if self.left < 1.0 || number <= self.heard || number < oldest || self.seen.contains(&number) {
            return false;
        }
        self.left -= 1.0;
        self.seen.insert(number);
        self.last = self.last.max(number);
        self.seen = self.seen.split_off(&self.last.saturating_sub(Self::LATE));
        true
    }
}

/// Shown once when somebody's messages are refused because of their time.
pub(crate) const CLOCKS: &str = "The clock of another player differs hours from yours, so their messages are not read. Set the clock on both computers right.";

/// Everybody who spoke lately, and what each of them sent.
#[derive(Default)]
struct Guard {
    watched: HashMap<EndpointId, Watch>,
    /// The highest number of those who gave up their place in that list, so that what they said is not heard again.
    gone: HashMap<EndpointId, u64>,
    /// Whether somebody's clock was already told to be wrong.
    told: bool,
}

/// What becomes of a message.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Verdict {
    Taken,
    Dropped,
    /// It is from hours ago or ahead, and this is the first one.
    WrongClock,
}

impl Guard {
    /// How far somebody's clock may be off, in microseconds. A computer that also runs another system is
    /// often a time zone off for a while. Older messages are repeats, which a `Watch` that has just begun cannot tell.
    const ASTRAY: u64 = 3 * 3600 * 1_000_000;
    /// How long somebody has been silent when a newcomer may take their place in a full list.
    const SILENT: Duration = Duration::from_secs(60);
    /// Of how many who are gone the last number is kept.
    const GONE: usize = 4096;

    /// Takes somebody off the list, but remembers what was heard from them.
    fn dismiss(&mut self, who: EndpointId, known: impl Fn(&EndpointId) -> bool, clock: u64) {
        let Some(watch) = self.watched.remove(&who) else { return };
        if self.gone.len() >= Self::GONE {
            // (messages that old are refused by their time)
            self.gone.retain(|_, last| *last + Self::ASTRAY >= clock);
        }
        if self.gone.len() >= Self::GONE {
            // whoever makes up thousands of players only pushes out others like them
            let first = self.gone.iter().min_by_key(|(id, last)| (known(id), **last)).map(|(id, _)| *id);
            if let Some(id) = first {
                self.gone.remove(&id);
            }
        }
        self.gone.insert(who, watch.last);
    }

    /// Judges a message with its `number`, at `clock` in the same count. `known` tells who is a member we can
    /// call or are connected with: strangers never keep them out.
    fn judge(&mut self, from: EndpointId, known: impl Fn(&EndpointId) -> bool, number: u64, clock: u64, now: Instant) -> Verdict {
        if number.abs_diff(clock) > Self::ASTRAY {
            return if std::mem::replace(&mut self.told, true) { Verdict::Dropped } else { Verdict::WrongClock };
        }
        if self.watched.len() >= crate::together::CROWD && !self.watched.contains_key(&from) {
            let member = known(&from);
            let silent = self
                .watched
                .iter()
                .filter(|(id, watch)| now.duration_since(watch.at) >= Self::SILENT || (member && !known(id)))
                .min_by_key(|(id, watch)| (known(id), watch.at))
                .map(|(id, _)| *id);
            let Some(silent) = silent else { return Verdict::Dropped };
            self.dismiss(silent, &known, clock);
        }
        let gone = &mut self.gone;
        let watch = self.watched.entry(from).or_insert_with(|| Watch::new(now, gone.remove(&from).unwrap_or(0)));
        if watch.takes(number, now) { Verdict::Taken } else { Verdict::Dropped }
    }
}

/// The time in the count of the messages' numbers.
fn clock() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_micros() as u64)
}

fn signed_bytes(topic: TopicId, content: &[u8]) -> Vec<u8> {
    let mut bytes = b"flanders-room-message\0".to_vec();
    bytes.extend_from_slice(topic.as_bytes());
    bytes.extend_from_slice(content);
    bytes
}

/// Numbers that rise from one message to the next, also after the game was closed and started again.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> u64 {
        self.0 = clock().max(self.0 + 1);
        self.0
    }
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

    /// Says a last thing to the room before the game closes. It holds the game up for a moment at most.
    pub(crate) fn part(&self, body: Vec<u8>) {
        let (done, wait) = mpsc::channel();
        self.send(Request::Broadcast(body));
        self.send(Request::Quit(done));
        let _ = wait.recv_timeout(Duration::from_millis(500));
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
    let mut neighbours: HashMap<EndpointId, Option<bool>> = Default::default();
    let mut members: BTreeMap<EndpointId, EndpointAddr> = Default::default();
    let mut parcels: HashMap<EndpointId, Parcel> = Default::default();
    let mut guard = Guard::default();
    let mut numbers = Numbers(0);
    let mut called = Instant::now();
    let mut addresses = tokio::time::interval(Duration::from_secs(3));
    let me = endpoint.id();
    // Whoever is here in the room `world` and was not met before can be called from now on.
    let know = |members: &mut BTreeMap<EndpointId, EndpointAddr>, world: &str, invites: Vec<Invite>| {
        for invite in invites.into_iter().filter(|invite| invite.world == world && invite.addr.id != me) {
            if members.len() < MEMBERS || members.contains_key(&invite.addr.id) {
                lookup.add_endpoint_info(invite.addr.clone());
                members.insert(invite.addr.id, invite.addr);
            }
        }
    };
    loop {
        tokio::select! {
            request = requests.recv() => {
                let Some(request) = request else { break };
                match request {
                    Request::Join { world, invites } => {
                        members.clear();
                        neighbours.clear();
                        parcels.clear();
                        guard.told = false;
                        know(&mut members, &world, invites);
                        let bootstrap: Vec<EndpointId> = members.keys().copied().collect();
                        called = Instant::now();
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
                    Request::Know(invites) => {
                        if let Some((world, ..)) = &room {
                            know(&mut members, world, invites);
                        }
                    }
                    Request::Broadcast(_) | Request::Village(..) => {
                        let Some((_, id, sender)) = &room else { continue };
                        let bodies = match request {
                            Request::Broadcast(body) => vec![body],
                            Request::Village(life, village) => peers::pack(numbers.next(), life, &village),
                            _ => Vec::new(),
                        };
                        for body in bodies {
                            let sealed = seal(&key, *id, numbers.next(), &body);
                            if let Err(error) = sender.broadcast(sealed.into()).await {
                                let _ = notify.send(Notice::Error(format!("Could not send: {error}")));
                                break;
                            }
                        }
                    }
                    Request::Leave => {
                        room = None;
                        receiver = None;
                        neighbours.clear();
                        members.clear();
                    }
                    Request::Quit(done) => {
                        tokio::time::sleep(Duration::from_millis(150)).await;
                        let _ = done.send(());
                        break;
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
                            && let Some((from, number, body)) = open(*id, &message.content)
                            && from != me
                        {
                            let known = |id: &EndpointId| members.contains_key(id) || neighbours.contains_key(id);
                            let verdict = guard.judge(from, known, number, clock(), Instant::now());
                            if verdict != Verdict::Taken {
                                if verdict == Verdict::WrongClock {
                                    let _ = notify.send(Notice::Error(CLOCKS.into()));
                                }
                            } else if !Parcel::is_piece(body) {
                                let _ = notify.send(Notice::Message { from: from.to_string(), body: body.to_vec() });
                            } else if (parcels.len() < MEMBERS || parcels.contains_key(&from))
                                && let Some((life, snapshot)) = parcels.entry(from).or_default().add(body)
                            {
                                let _ = notify.send(Notice::Village { from: from.to_string(), life, snapshot });
                            }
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
                if let Some((world, _, sender)) = &room {
                    if called.elapsed() >= REDIAL && neighbours.len() < ENOUGH {
                        called = Instant::now();
                        let missing: Vec<EndpointId> =
                            members.keys().filter(|id| !neighbours.contains_key(*id)).copied().collect();
                        if !missing.is_empty() && let Err(error) = sender.join_peers(missing).await {
                            let _ = notify.send(Notice::Error(format!("Could not call the others: {error}")));
                        }
                    }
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

/// Who the player is on the network: the public half of their key.
pub(crate) fn own_id() -> String {
    load_key().public().to_string()
}

/// The player's network key, kept beside the other settings so friends' invites keep working.
pub(crate) fn load_key() -> SecretKey {
    let path: Option<PathBuf> = crate::construction::realm_guide::settings_directory()
        .map(|dir| dir.join("native-network.key"));
    if let Some(path) = &path
        && let Ok(text) = std::fs::read_to_string(path)
        && let Ok(key) = text.trim().parse::<SecretKey>()
    {
        // (earlier versions left the file open to everybody on the computer)
        #[cfg(unix)]
        if std::fs::metadata(path).is_ok_and(|file| std::os::unix::fs::PermissionsExt::mode(&file.permissions()) & 0o077 != 0)
            && let Err(error) = crate::storage::replace_secret(path, text.as_bytes())
        {
            bevy::log::warn!("Could not close the network key to others: {error}");
        }
        return key;
    }
    let key = SecretKey::generate();
    if let Some(path) = path {
        let hex: String = key.to_bytes().iter().map(|b| format!("{b:02x}")).collect();
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| crate::storage::replace_secret(&path, hex.as_bytes()));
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
    fn nobody_repeats_what_was_said_or_talks_without_end() {
        let begin = Instant::now();
        let mut watch = Watch::new(begin, 0);
        assert!(watch.takes(50_000_000, begin));
        assert!(!watch.takes(50_000_000, begin), "the same message again");
        assert!(watch.takes(49_000_000, begin), "one that was on the way a little longer");
        assert!(watch.takes(90_000_000, begin));
        assert!(!watch.takes(49_500_000, begin), "one from long ago");
        let taken = (0..1000).filter(|n| watch.takes(91_000_000 + n, begin)).count();
        assert!(taken < Watch::AT_ONCE as usize, "{taken} at once");
        let later = begin + Duration::from_secs(2);
        let taken = (0..1000).filter(|n| watch.takes(92_000_000 + n, later)).count();
        assert_eq!(taken, 2 * Watch::PER_SECOND as usize);
        assert!(watch.seen.len() < 400);
    }

    #[test]
    fn a_crowd_of_strangers_keeps_no_friend_out() {
        let begin = Instant::now();
        let today = clock();
        let mut guard = Guard::default();
        let anybody: Vec<EndpointId> = (0..=crate::together::CROWD).map(|_| SecretKey::generate().public()).collect();
        let nobody = |_: &EndpointId| false;
        for id in &anybody[1..] {
            assert_eq!(guard.judge(*id, nobody, today, today, begin), Verdict::Taken);
        }
        let friend = anybody[0];
        assert_eq!(guard.judge(friend, nobody, today, today, begin), Verdict::Dropped, "the list is full of people who talk");
        assert_eq!(guard.judge(friend, |id| *id == friend, today, today, begin), Verdict::Taken, "a member takes the place of a stranger");
        assert_eq!(guard.watched.len(), crate::together::CROWD);
        let newcomer = SecretKey::generate().public();
        assert_eq!(guard.judge(newcomer, nobody, today, today, begin + Guard::SILENT), Verdict::Taken, "the others are gone");
        assert_eq!(guard.watched.len(), crate::together::CROWD);
    }

    #[test]
    fn what_was_said_hours_ago_is_not_heard_again() {
        let (now, today) = (Instant::now(), clock());
        let mut guard = Guard::default();
        let somebody = SecretKey::generate().public();
        let hour = 3_600_000_000;
        assert_eq!(guard.judge(somebody, |_| true, today - 5 * hour, today, now), Verdict::WrongClock, "said once");
        assert_eq!(guard.judge(somebody, |_| true, today + 5 * hour, today, now), Verdict::Dropped);
        assert_eq!(guard.judge(somebody, |_| true, today - 2 * hour, today, now), Verdict::Taken, "a clock that is a time zone off");
    }

    #[test]
    fn whoever_lost_their_place_is_not_heard_twice() {
        let (begin, today) = (Instant::now(), clock());
        let mut guard = Guard::default();
        let friend = SecretKey::generate().public();
        let known = |id: &EndpointId| *id == friend;
        assert_eq!(guard.judge(friend, known, today, today, begin), Verdict::Taken);
        // the friend is silent while strangers fill the list, and one more: a stranger goes first
        let later = begin + Guard::SILENT;
        let strangers: Vec<EndpointId> = (0..crate::together::CROWD).map(|_| SecretKey::generate().public()).collect();
        for id in &strangers[1..] {
            assert_eq!(guard.judge(*id, known, today, today, begin), Verdict::Taken);
        }
        assert_eq!(guard.judge(strangers[0], known, today, today, later), Verdict::Taken);
        assert!(guard.watched.contains_key(&friend), "a member stays while there are strangers");
        // even without their place, what they said stays said, also what may still have been on its way
        guard.dismiss(friend, known, today);
        for number in [today, today - 1, today - 3_600_000_000] {
            assert_eq!(guard.judge(friend, known, number, today, later), Verdict::Dropped);
        }
        assert_eq!(guard.judge(friend, known, today + 1, today, later), Verdict::Taken);
    }

    #[test]
    fn thousands_of_strangers_do_not_make_the_game_forget_a_member() {
        let (now, today) = (Instant::now(), clock());
        let mut guard = Guard::default();
        let friend = SecretKey::generate().public();
        let known = |id: &EndpointId| *id == friend;
        let dismiss = |guard: &mut Guard, id: EndpointId, last: u64| {
            guard.watched.insert(id, Watch::new(now, last));
            guard.dismiss(id, known, today);
        };
        dismiss(&mut guard, friend, today - 60_000_000);
        for i in 0..Guard::GONE as u64 + 10 {
            dismiss(&mut guard, SecretKey::generate().public(), today + i);
        }
        assert_eq!(guard.gone.len(), Guard::GONE);
        assert_eq!(guard.gone.get(&friend), Some(&(today - 60_000_000)));
    }

    #[test]
    fn messages_are_signed_for_their_room() {
        let key = SecretKey::generate();
        let mut numbers = Numbers(0);
        let (first, second) = (numbers.next(), numbers.next());
        assert!(second > first);
        let sealed = seal(&key, topic("Gent"), first, b"hello");
        assert_eq!(open(topic("Gent"), &sealed), Some((key.public(), first, &b"hello"[..])));
        assert_eq!(open(topic("Brugge"), &sealed), None);
        assert_ne!(sealed, seal(&key, topic("Gent"), second, b"hello"), "gossip drops what it has seen before");
        let mut forged = sealed.clone();
        *forged.last_mut().unwrap() ^= 1;
        assert_eq!(open(topic("Gent"), &forged), None);
        let mut other = sealed;
        other[..KEY].copy_from_slice(SecretKey::generate().public().as_bytes());
        assert_eq!(open(topic("Gent"), &other), None, "nobody can speak for somebody else");
        assert_eq!(open(topic("Gent"), &[0; 40]), None);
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
        for _ in 0..2 {
            // (the same words twice arrive twice)
            guest.send(Request::Broadcast(b"hail".to_vec()));
            let Some(Notice::Message { body, .. }) =
                wait_for(&host, |n| matches!(n, Notice::Message { .. }))
            else {
                panic!("the host never heard the guest");
            };
            assert_eq!(body, b"hail");
        }
        let village = peers::noise(200_000);
        host.send(Request::Village(7, village.clone()));
        let Some(Notice::Village { life: 7, snapshot, .. }) = wait_for(&guest, |n| matches!(n, Notice::Village { .. }))
        else {
            panic!("the village never came");
        };
        assert_eq!(snapshot, village);
    }

    /// Whoever comes back finds the others with what they knew before, whichever of the two left.
    #[test]
    fn a_member_who_comes_back_needs_no_new_invite() {
        let (key, other) = (SecretKey::generate(), SecretKey::generate());
        let host = start(key.clone(), Relays::None);
        let join = |invites| Request::Join { world: "Gent".into(), invites };
        host.send(join(Vec::new()));
        let Some(Notice::Invite(hosts)) = wait_for(&host, |n| matches!(n, Notice::Invite(_))) else { panic!() };
        let guest = start(other.clone(), Relays::None);
        guest.send(join(vec![Invite::decode(&hosts).unwrap()]));
        let Some(Notice::Invite(guests)) = wait_for(&guest, |n| matches!(n, Notice::Invite(_))) else { panic!() };
        assert!(wait_for(&host, |n| matches!(n, Notice::Neighbour { up: true, .. })).is_some());
        host.send(Request::Know(vec![Invite::decode(&guests).unwrap()]));
        // The host closes the game, and comes back while the guest is still there.
        drop(host);
        let host = start(key, Relays::None);
        host.send(join(vec![Invite::decode(&guests).unwrap()]));
        assert!(wait_for(&host, |n| matches!(n, Notice::Neighbour { up: true, .. })).is_some());
        host.send(Request::Broadcast(b"back".to_vec()));
        assert!(wait_for(&guest, |n| matches!(n, Notice::Message { body, .. } if body == b"back")).is_some());
    }
}
