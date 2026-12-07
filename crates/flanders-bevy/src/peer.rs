use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::Path,
    thread,
    time::{Duration, Instant},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use game_core::World;
use ring::{
    rand::{SecureRandom, SystemRandom},
    signature::{ED25519, Ed25519KeyPair, KeyPair, UnparsedPublicKey},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{orders, session::WorldKind, storage};

const VERSION: u32 = 1;
const MAX_PACKET: usize = 4 * 1024 * 1024;
const MAX_ORDERS: usize = 1024;
const MAX_TICKS: u64 = 2400;
const SOCKET_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Serialize, Deserialize, PartialEq, Eq)]
struct Context {
    version: u32,
    rules: String,
    tick: u64,
    hash: u64,
}

impl Context {
    fn new(world: &World) -> Result<Self, String> {
        if !world.royal_status().is_empty() {
            return Err("The native peer replay requires a village checkpoint".into());
        }
        Ok(Self {
            version: VERSION,
            rules: game_core::rules_fingerprint(world.map_seed()),
            tick: world.tick(),
            hash: world.state_hash(),
        })
    }
}

#[derive(Serialize, Deserialize)]
struct Hello {
    context: Context,
    key: String,
    nonce: String,
}

#[derive(Serialize, Deserialize)]
struct Signed {
    payload: String,
    signature: String,
}

#[derive(Serialize, Deserialize)]
struct History {
    end: u64,
    hash: u64,
    orders: Vec<String>,
}

struct Connection {
    socket: TcpStream,
    identity: Ed25519KeyPair,
    peer_key: Vec<u8>,
    outgoing: Vec<u8>,
    incoming: Vec<u8>,
}

impl Connection {
    fn open(
        socket: TcpStream,
        identity: Ed25519KeyPair,
        peer_key: Vec<u8>,
        context: Context,
    ) -> Result<Self, String> {
        socket
            .set_read_timeout(Some(SOCKET_TIMEOUT))
            .map_err(io_message)?;
        socket
            .set_write_timeout(Some(SOCKET_TIMEOUT))
            .map_err(io_message)?;
        let mut nonce = [0; 32];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| "Could not generate peer challenge")?;
        let hello = Hello {
            context,
            key: STANDARD.encode(identity.public_key().as_ref()),
            nonce: STANDARD.encode(nonce),
        };
        let mut connection = Self {
            socket,
            identity,
            peer_key,
            outgoing: Vec::new(),
            incoming: Vec::new(),
        };
        connection.write(&hello)?;
        let remote: Hello = connection.read(4096)?;
        if remote.context != hello.context
            || decode_key(&remote.key)? != connection.peer_key
            || decode_key(&remote.nonce)? == nonce
        {
            return Err("Peer key, protocol version, rules or starting checkpoint differ".into());
        }
        connection.outgoing = transcript(&hello, &remote)?;
        connection.incoming = transcript(&remote, &hello)?;
        connection.send_signed("proof", &true)?;
        if !connection.receive_signed::<bool>("proof")? {
            return Err("The peer declined authentication".into());
        }
        Ok(connection)
    }

    fn write<T: Serialize>(&mut self, value: &T) -> Result<(), String> {
        let bytes = serde_json::to_vec(value).map_err(io_message)?;
        if bytes.len() > MAX_PACKET {
            return Err("Peer packet exceeds the size limit".into());
        }
        self.socket
            .write_all(&(bytes.len() as u32).to_be_bytes())
            .and_then(|()| self.socket.write_all(&bytes))
            .map_err(io_message)
    }

    fn read<T: DeserializeOwned>(&mut self, maximum: usize) -> Result<T, String> {
        let mut header = [0; 4];
        self.socket.read_exact(&mut header).map_err(io_message)?;
        let size = u32::from_be_bytes(header) as usize;
        if size == 0 || size > maximum {
            return Err("Invalid peer packet length".into());
        }
        let mut bytes = vec![0; size];
        self.socket.read_exact(&mut bytes).map_err(io_message)?;
        serde_json::from_slice(&bytes).map_err(io_message)
    }

    fn send_signed<T: Serialize>(&mut self, purpose: &str, value: &T) -> Result<(), String> {
        let payload = serde_json::to_string(value).map_err(io_message)?;
        let proof = signed_data(&self.outgoing, purpose, &payload);
        let signature = STANDARD.encode(self.identity.sign(&proof).as_ref());
        self.write(&Signed { payload, signature })
    }

    fn receive_signed<T: DeserializeOwned>(&mut self, purpose: &str) -> Result<T, String> {
        let packet: Signed = self.read(if purpose == "history" {
            MAX_PACKET
        } else {
            4096
        })?;
        if packet.signature.len() != 88 {
            return Err("Invalid peer signature size".into());
        }
        let signature = STANDARD.decode(packet.signature).map_err(io_message)?;
        let proof = signed_data(&self.incoming, purpose, &packet.payload);
        UnparsedPublicKey::new(&ED25519, &self.peer_key)
            .verify(&proof, &signature)
            .map_err(|_| "Peer signature verification failed")?;
        serde_json::from_str(&packet.payload).map_err(io_message)
    }
}

fn transcript(sender: &Hello, receiver: &Hello) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&("flanders-native-replay", sender, receiver)).map_err(io_message)
}

fn signed_data(context: &[u8], purpose: &str, payload: &str) -> Vec<u8> {
    [context, &[0], purpose.as_bytes(), &[0], payload.as_bytes()].concat()
}

fn decode_key(encoded: &str) -> Result<Vec<u8>, String> {
    if encoded.len() != 44 {
        return Err("Expected a base64 Ed25519 public key".into());
    }
    let key = STANDARD.decode(encoded).map_err(io_message)?;
    if key.len() != 32 {
        return Err("Expected a 32-byte Ed25519 public key".into());
    }
    Ok(key)
}

fn identity(path: &Path) -> Result<Ed25519KeyPair, String> {
    let bytes = read_bounded(path, 512)?;
    Ed25519KeyPair::from_pkcs8(&bytes).map_err(|_| "Invalid native peer identity".into())
}

fn create_identity(path: &Path) -> Result<(), String> {
    let bytes = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
        .map_err(|_| "Could not generate a native peer identity")?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(io_message)?;
    if let Err(error) = file
        .write_all(bytes.as_ref())
        .and_then(|()| file.sync_all())
    {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(io_message(error));
    }
    println!("{}", STANDARD.encode(identity(path)?.public_key().as_ref()));
    Ok(())
}

fn read_bounded(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(limit as u64 + 1).read_to_end(&mut bytes))
        .map_err(io_message)?;
    if bytes.len() > limit {
        return Err(format!("{} exceeds the size limit", path.display()));
    }
    Ok(bytes)
}

fn apply_history(world: &mut World, end: u64, history: &[String]) -> Result<(), String> {
    if history.len() > MAX_ORDERS || end < world.tick() || end - world.tick() > MAX_TICKS {
        return Err("Peer history exceeds the replay limits".into());
    }
    let entries = history
        .iter()
        .enumerate()
        .map(|(index, source)| {
            if source.len() > 65_536 {
                return Err("Native peer order exceeds the size limit".into());
            }
            orders::parse_peer(source, index)
        })
        .collect::<Result<Vec<_>, _>>()?;
    orders::replay(world, WorldKind::Village, end, entries, false)
}

fn listen(address: SocketAddr) -> Result<TcpStream, String> {
    let listener = TcpListener::bind(address).map_err(io_message)?;
    listener.set_nonblocking(true).map_err(io_message)?;
    let deadline = Instant::now() + SOCKET_TIMEOUT;
    loop {
        match listener.accept() {
            Ok((socket, _)) => {
                socket.set_nonblocking(false).map_err(io_message)?;
                return Ok(socket);
            }
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline =>
            {
                thread::sleep(Duration::from_millis(25));
            }
            Err(error) => return Err(io_message(error)),
        }
    }
}

fn io_message(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub(crate) fn dispatch(args: &[String]) -> Option<Result<(), String>> {
    let operation = args.first()?.as_str();
    Some(match (operation, &args[1..]) {
        ("--create-peer-key", [path]) => create_identity(Path::new(path)),
        ("--peer-key", [path]) => identity(Path::new(path)).map(|key| {
            println!("{}", STANDARD.encode(key.public_key().as_ref()));
        }),
        ("--peer-send", [addr, own, pinned, snapshot, source, ticks]) => {
            send(addr, own, pinned, snapshot, source, ticks)
        }
        ("--peer-receive", [addr, own, pinned, snapshot, output]) => {
            receive(addr, own, pinned, snapshot, output)
        }
        ("--create-peer-key" | "--peer-key" | "--peer-send" | "--peer-receive", _) => {
            Err("See the native peer replay commands in crates/flanders-bevy/README.md".into())
        }
        _ => return None,
    })
}

fn send(
    addr: &str,
    own: &str,
    pinned: &str,
    snapshot: &str,
    source: &str,
    ticks: &str,
) -> Result<(), String> {
    let address = addr.parse().map_err(io_message)?;
    let (mut world, _) = storage::load_checkpoint(Path::new(snapshot))?;
    let context = Context::new(&world)?;
    let end = world
        .tick()
        .checked_add(ticks.parse::<u64>().map_err(io_message)?)
        .ok_or("Tick overflow")?;
    let values: Vec<serde_json::Value> =
        serde_json::from_slice(&read_bounded(Path::new(source), MAX_PACKET)?)
            .map_err(io_message)?;
    let orders = values
        .iter()
        .map(serde_json::Value::to_string)
        .collect::<Vec<_>>();
    apply_history(&mut world, end, &orders)?;
    let hash = world.state_hash();
    let identity = identity(Path::new(own))?;
    let pinned = decode_key(pinned)?;
    let socket = TcpStream::connect_timeout(&address, SOCKET_TIMEOUT).map_err(io_message)?;
    let mut peer = Connection::open(socket, identity, pinned, context)?;
    peer.send_signed("history", &History { end, hash, orders })?;
    let receipt: u64 = peer.receive_signed("receipt")?;
    if receipt != hash {
        return Err("The peer replay hash differs".into());
    }
    println!("peer replay matched tick={end} state_hash={hash}");
    Ok(())
}

fn receive(
    addr: &str,
    own: &str,
    pinned: &str,
    snapshot: &str,
    output: &str,
) -> Result<(), String> {
    let address = addr.parse().map_err(io_message)?;
    let (mut world, _) = storage::load_checkpoint(Path::new(snapshot))?;
    let context = Context::new(&world)?;
    let identity = identity(Path::new(own))?;
    let pinned = decode_key(pinned)?;
    let mut peer = Connection::open(listen(address)?, identity, pinned, context)?;
    let history: History = peer.receive_signed("history")?;
    apply_history(&mut world, history.end, &history.orders)?;
    let hash = world.state_hash();
    if hash != history.hash {
        return Err("The received history has a different state hash".into());
    }
    storage::publish_checkpoint(Path::new(output), &world.snapshot()).map_err(io_message)?;
    peer.send_signed("receipt", &hash)?;
    println!("peer replay saved tick={} state_hash={hash}", history.end);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures_bind_the_challenge_role_and_history_bytes() {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[23; 32]).unwrap();
        let verify = UnparsedPublicKey::new(&ED25519, pair.public_key().as_ref());
        let challenge = b"example challenge transcript";
        let signed = pair.sign(&signed_data(challenge, "history", "payload"));
        assert!(
            verify
                .verify(
                    &signed_data(challenge, "history", "payload"),
                    signed.as_ref()
                )
                .is_ok()
        );
        assert!(
            verify
                .verify(
                    &signed_data(challenge, "receipt", "payload"),
                    signed.as_ref()
                )
                .is_err()
        );
        assert!(
            verify
                .verify(
                    &signed_data(b"new challenge", "history", "payload"),
                    signed.as_ref()
                )
                .is_err()
        );
        assert!(
            verify
                .verify(
                    &signed_data(challenge, "history", "different"),
                    signed.as_ref()
                )
                .is_err()
        );
    }

    #[test]
    fn peer_history_rejects_gaps_and_testing_orders() {
        assert!(orders::parse_peer(r#"{"op":"train","n":0,"tick":42,"kind":0,"x":1}"#, 0).is_ok());
        assert!(orders::parse_peer(r#"{"op":"train","n":2,"tick":42,"kind":0,"x":1}"#, 0).is_err());
        assert!(orders::parse_peer(r#"{"op":"cheat","n":0,"tick":42,"kind":0,"x":1}"#, 0).is_err());
    }
}
