//! Measurements of how quickly players find each other. They use the real relays, so they only run when asked for:
//! `cargo test -p flanders-bevy net::trials -- --ignored --nocapture`

use super::*;
use crate::peers;
use std::{
    io::{Read, Write},
    net::{Shutdown, TcpListener, TcpStream},
    process::{Child, Command},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

const WORLD: &str = "1337-00112233";

fn relays(name: &str) -> Relays {
    match name {
        "lan" => Relays::None,
        "far" => Relays::Only,
        _ => Relays::Public,
    }
}

/// How long until a notice like that comes, in seconds. `every` runs meanwhile, ten times a second.
fn until(link: &Link, limit: f32, mut wanted: impl FnMut(&Notice) -> bool, mut every: impl FnMut()) -> Option<(f32, Notice)> {
    let (start, mut beat) = (Instant::now(), Instant::now());
    while start.elapsed().as_secs_f32() < limit {
        if let Some(notice) = link.drain().into_iter().find(|notice| wanted(notice)) {
            return Some((start.elapsed().as_secs_f32(), notice));
        }
        if beat.elapsed().as_millis() >= 100 {
            beat = Instant::now();
            every();
        }
        thread::sleep(Duration::from_millis(5));
    }
    None
}

fn join(link: &Link, invites: Vec<Invite>) {
    link.send(Request::Join { world: WORLD.into(), invites });
}

fn heard(notice: &Notice) -> bool {
    matches!(notice, Notice::Message { .. })
}

fn show(times: &[Option<f32>]) -> String {
    times.iter().map(|time| time.map_or("  never".into(), |time| format!("{time:7.2}"))).collect::<Vec<_>>().join(" ")
}

fn meeting(way: &str) -> String {
    let mut columns: [Vec<Option<f32>>; 4] = Default::default();
    for _ in 0..4 {
        let host = start(SecretKey::generate(), relays(way));
        join(&host, Vec::new());
        let invite = until(&host, 20.0, |n| matches!(n, Notice::Invite(_)), || {});
        columns[0].push(invite.as_ref().map(|(time, _)| *time));
        let Some((_, Notice::Invite(code))) = invite else { continue };
        let guest = start(SecretKey::generate(), relays(way));
        join(&guest, vec![Invite::decode(&code).unwrap()]);
        let (begin, mut straight) = (Instant::now(), None);
        let mut look = |notice: &Notice| {
            if matches!(notice, Notice::Route { direct: true, .. }) {
                straight.get_or_insert(begin.elapsed().as_secs_f32());
            }
        };
        let met = until(&guest, 40.0, |n| { look(n); heard(n) }, || host.send(Request::Broadcast(b"hail".to_vec())));
        columns[1].push(met.map(|(time, _)| time));
        host.send(Request::Village { life: 1, village: peers::noise(120_000), whole: true });
        let came = until(&guest, 20.0, |n| { look(n); matches!(n, Notice::Village { .. }) }, || {});
        columns[2].push(came.map(|(time, _)| time));
        until(&guest, if way == "far" { 0.0 } else { 3.0 }, |n| { look(n); false }, || {});
        columns[3].push(straight);
    }
    let names = ["invite ready", "guest hears host", "a village of 120 KB", "straight after"];
    names.iter().zip(&columns).map(|(name, times)| format!("{way:7} {name:22} {}\n", show(times))).collect()
}

#[test]
#[ignore = "a measurement over the internet"]
fn how_long_until_they_meet() {
    let ways = ["lan", "public", "far"].map(|way| thread::spawn(move || meeting(way)));
    for way in ways {
        print!("{}", way.join().unwrap());
    }
}

/// The other computer, which can be switched off at any moment: see `after_a_crash`.
#[test]
#[ignore = "a part of after_a_crash"]
fn the_other_computer() {
    let Ok(plan) = std::env::var("FLANDERS_TRIAL") else { return };
    let (way, invite) = plan.split_once(' ').unwrap();
    let link = start(SecretKey::from_bytes(&[way.len() as u8 + 40; 32]), relays(way));
    join(&link, vec![Invite::decode(invite).unwrap()]);
    loop {
        link.send(Request::Broadcast(b"hail".to_vec()));
        link.drain();
        thread::sleep(Duration::from_millis(100));
    }
}

struct Computer(Child);

impl Drop for Computer {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn computer(way: &str, invite: &str) -> Computer {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args(["--ignored", "--exact", "net::trials::the_other_computer", "--nocapture"]);
    Computer(command.env("FLANDERS_TRIAL", format!("{way} {invite}")).stdout(std::process::Stdio::null()).spawn().unwrap())
}

fn crash(way: &str) -> String {
    let (mut again, mut missed) = (Vec::new(), Vec::new());
    for pause in [1, 6] {
        let link = start(SecretKey::generate(), relays(way));
        join(&link, Vec::new());
        let Some((_, Notice::Invite(own))) = until(&link, 20.0, |n| matches!(n, Notice::Invite(_)), || {}) else { continue };
        let other = computer(way, &own);
        if until(&link, 40.0, heard, || {}).is_none() {
            missed.push(None);
            continue;
        }
        drop(other);
        thread::sleep(Duration::from_secs(pause));
        link.drain();
        let _other = computer(way, &own);
        again.push(until(&link, 50.0, heard, || {}).map(|(time, _)| time));
        missed.push(until(&link, 20.0, |n| matches!(n, Notice::Neighbour { up: false, .. }), || {}).map(|(time, _)| time));
    }
    format!("{way:7} back after 1 s, 6 s     {}\n{way:7} line called down after  {}\n", show(&again), show(&missed))
}

#[test]
#[ignore = "a measurement over the internet"]
fn after_a_crash() {
    let ways = ["lan", "public", "far"].map(|way| thread::spawn(move || crash(way)));
    for way in ways {
        print!("{}", way.join().unwrap());
    }
}

/// How large a village is on the line: `FLANDERS_TRIAL` names the folder with snapshots.
#[test]
#[ignore = "needs saved villages"]
fn how_large_a_village_is() {
    let Ok(folder) = std::env::var("FLANDERS_TRIAL") else { return };
    for name in ["calm", "land3", "raid60", "jail", "leaving"] {
        let Ok(bytes) = std::fs::read(format!("{folder}/{name}.snap")) else { continue };
        let Some(mut world) = game_core::world_restore(&bytes) else { continue };
        let size = |bytes: &[u8]| peers::pack(1, 1, 1, bytes).iter().map(Vec::len).sum::<usize>() / 1024;
        let before = world.snapshot();
        for ticks in [1, 5, 30] {
            for _ in 0..ticks {
                world.step();
            }
            let started = Instant::now();
            let after = world.snapshot();
            let packed = size(&after);
            let took = started.elapsed().as_secs_f32() * 1000.0;
            let started = Instant::now();
            let changes = villages::compare(&before, &after);
            let changed = peers::pack(1, 1, 1, &changes).iter().map(Vec::len).sum::<usize>() as f32 / 1024.0;
            let compared = started.elapsed().as_secs_f32() * 1000.0;
            let same = before.chunks(64).zip(after.chunks(64)).filter(|(a, b)| a == b).count() * 64 * 100 / after.len();
            println!("{name:8} {} KB, packed {packed} KB in {took:.1} ms; {same}% in the same place after {ticks} ticks, the changes {changed:.1} KB in {compared:.1} ms", after.len() / 1024);
        }
    }
}

/// A way to the relays that can be cut: an HTTP proxy on this computer, which stops passing anything on.
struct Cable {
    port: u16,
    cut: Arc<AtomicBool>,
}

impl Cable {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let (port, cut) = (listener.local_addr().unwrap().port(), Arc::new(AtomicBool::new(false)));
        let state = cut.clone();
        thread::spawn(move || {
            for socket in listener.incoming().flatten() {
                let state = state.clone();
                thread::spawn(move || Self::carry(socket, &state));
            }
        });
        Self { port, cut }
    }

    fn carry(mut near: TcpStream, cut: &Arc<AtomicBool>) -> Option<()> {
        let mut request = Vec::new();
        let mut byte = [0];
        while !request.ends_with(b"\r\n\r\n") {
            near.read_exact(&mut byte).ok()?;
            request.push(byte[0]);
        }
        let to = String::from_utf8(request).ok()?.strip_prefix("CONNECT ")?.split(' ').next()?.to_string();
        Self::wait(cut);
        let mut far = TcpStream::connect(to).ok()?;
        near.write_all(b"HTTP/1.1 200 OK\r\n\r\n").ok()?;
        let (mut from, mut into, there) = (near.try_clone().ok()?, far.try_clone().ok()?, cut.clone());
        thread::spawn(move || Self::pass(&mut from, &mut into, &there));
        Self::pass(&mut far, &mut near, cut);
        Some(())
    }

    fn wait(cut: &AtomicBool) {
        while cut.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn pass(from: &mut TcpStream, into: &mut TcpStream, cut: &AtomicBool) {
        let mut buffer = [0; 16384];
        while let Ok(count @ 1..) = from.read(&mut buffer) {
            Self::wait(cut);
            if into.write_all(&buffer[..count]).is_err() {
                break;
            }
        }
        let _ = (from.shutdown(Shutdown::Both), into.shutdown(Shutdown::Both));
    }
}

/// The internet of one of them stops for a while.
fn blackout(seconds: u64) -> String {
    let cable = Cable::new();
    let (host, guest) = (start(SecretKey::generate(), Relays::Only), start(SecretKey::generate(), Relays::Through(cable.port)));
    join(&host, Vec::new());
    let Some((_, Notice::Invite(own))) = until(&host, 20.0, |n| matches!(n, Notice::Invite(_)), || {}) else { return "no invite\n".into() };
    join(&guest, vec![Invite::decode(&own).unwrap()]);
    let hail = |link: &Link| link.send(Request::Broadcast(b"hail".to_vec()));
    if until(&guest, 40.0, heard, || hail(&host)).is_none() || until(&host, 20.0, heard, || hail(&guest)).is_none() {
        return "they never met\n".into();
    }
    thread::sleep(Duration::from_secs(3));
    cable.cut.store(true, Ordering::Relaxed);
    let (begin, mut calls, mut times) = (Instant::now(), 0, [None, None]);
    let (mut beat, mut restored) = (Instant::now(), None::<Instant>);
    host.drain();
    guest.drain();
    while restored.is_none_or(|at| at.elapsed().as_secs() < 45) && times.contains(&None) {
        if restored.is_none() && begin.elapsed().as_secs() >= seconds {
            cable.cut.store(false, Ordering::Relaxed);
            restored = Some(Instant::now());
        }
        if beat.elapsed().as_millis() >= 200 {
            beat = Instant::now();
            hail(&host);
            hail(&guest);
        }
        for (link, time) in [&guest, &host].into_iter().zip(&mut times) {
            for notice in link.drain() {
                calls += u32::from(matches!(notice, Notice::Neighbour { up: false, .. }));
                if let Some(at) = restored.filter(|_| heard(&notice) && time.is_none()) {
                    *time = Some(at.elapsed().as_secs_f32());
                }
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    format!("line cut for {seconds:2} s       guest and host hear again after {}, called down {calls} times\n", show(&times))
}

/// The guest is there first, and the host comes `later`.
fn host_comes_later(way: &str, later: u64) -> String {
    let key = SecretKey::generate();
    let host = start(key.clone(), relays(way));
    join(&host, Vec::new());
    let Some((_, Notice::Invite(own))) = until(&host, 20.0, |n| matches!(n, Notice::Invite(_)), || {}) else { return "no invite\n".into() };
    drop(host);
    thread::sleep(Duration::from_secs(2));
    let guest = start(SecretKey::generate(), relays(way));
    join(&guest, vec![Invite::decode(&own).unwrap()]);
    thread::sleep(Duration::from_secs(later));
    let host = start(key, relays(way));
    join(&host, Vec::new());
    let met = until(&guest, 60.0, heard, || host.send(Request::Broadcast(b"hail".to_vec())));
    format!("{way:7} host {later:2} s later     {}\n", show(&[met.map(|(time, _)| time)]))
}

/// The village of a saved battle as it is each of the next ticks: `FLANDERS_TRIAL` names the folder.
fn battle() -> Vec<Vec<u8>> {
    let bytes = std::env::var("FLANDERS_TRIAL").ok().and_then(|folder| std::fs::read(format!("{folder}/raid60.snap")).ok());
    let mut world = bytes.and_then(|bytes| game_core::world_restore(&bytes)).expect("a saved battle");
    (0..10).map(|_| {
        world.step();
        world.snapshot()
    }).collect()
}

/// How long letters are on their way to so many guests while a village at war goes the same way every two seconds,
/// each time whole or only what changed.
fn letters_beside(way: &str, guests: usize, whole: bool, villages_sent: &[Vec<u8>]) -> String {
    let host = start(SecretKey::generate(), relays(way));
    join(&host, Vec::new());
    let Some((_, Notice::Invite(own))) = until(&host, 20.0, |n| matches!(n, Notice::Invite(_)), || {}) else { return "no invite\n".into() };
    let guests: Vec<Link> = (0..guests).map(|_| start(SecretKey::generate(), relays(way))).collect();
    for guest in &guests {
        join(guest, vec![Invite::decode(&own).unwrap()]);
    }
    for guest in &guests {
        until(guest, 40.0, heard, || host.send(Request::Broadcast(b"hail".to_vec())));
    }
    thread::sleep(Duration::from_secs(3));
    guests.iter().for_each(|guest| drop(guest.drain()));
    let (begin, mut sent, mut times, mut villages) = (Instant::now(), 0, Vec::new(), 0);
    while begin.elapsed().as_secs() < 25 {
        let now = begin.elapsed().as_millis() as u64;
        if sent * 250 <= now && now < 20_000 {
            if sent.is_multiple_of(8) {
                let village = villages_sent[sent as usize / 8].clone();
                host.send(Request::Village { life: 1, village, whole });
            }
            host.send(Request::Broadcast(now.to_string().into_bytes()));
            sent += 1;
        }
        for notice in guests.iter().flat_map(Link::drain) {
            match notice {
                Notice::Message { body, .. } => {
                    if let Some(at) = std::str::from_utf8(&body).ok().and_then(|text| text.parse::<u64>().ok()) {
                        times.push(now.saturating_sub(at));
                    }
                }
                Notice::Village { .. } => villages += 1,
                _ => {}
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    times.sort_unstable();
    let at = |part: usize| times.get(times.len().saturating_sub(1) * part / 100).copied().unwrap_or_default();
    let many = guests.len();
    format!(
        "{way:7} {many} guests, {}: {} of {} letters, {villages} of {} villages; half within {} ms, 95% within {} ms, all within {} ms\n",
        if whole { "whole  " } else { "changes" }, times.len(), sent * many as u64, 10 * many, at(50), at(95), at(100)
    )
}

#[test]
#[ignore = "a measurement over the internet"]
fn letters_beside_villages() {
    let villages = Arc::new(battle());
    let trials = [("public", 1, false), ("far", 1, true), ("far", 1, false), ("far", 3, true), ("far", 3, false), ("far", 5, true), ("far", 5, false)]
        .map(|(way, guests, whole)| {
            let villages = villages.clone();
            thread::spawn(move || letters_beside(way, guests, whole, &villages))
        });
    for trial in trials {
        print!("{}", trial.join().unwrap());
    }
}

/// Everybody closes the game, and comes back another day with what was kept: the second one `later`.
fn the_next_day(way: &str, later: u64) -> String {
    let keys = [SecretKey::generate(), SecretKey::generate()];
    let both = keys.clone().map(|key| start(key, relays(way)));
    join(&both[0], Vec::new());
    let invite = |link: &Link| match until(link, 20.0, |n| matches!(n, Notice::Invite(_)), || {}) {
        Some((_, Notice::Invite(code))) => Invite::decode(&code).ok(),
        _ => None,
    };
    let Some(first) = invite(&both[0]) else { return "no invite\n".into() };
    join(&both[1], vec![first.clone()]);
    let Some(second) = invite(&both[1]) else { return "no invite\n".into() };
    drop(both);
    thread::sleep(Duration::from_secs(5));
    let one = start(keys[0].clone(), relays(way));
    join(&one, vec![second]);
    thread::sleep(Duration::from_secs(later));
    let other = start(keys[1].clone(), relays(way));
    join(&other, vec![first]);
    let met = until(&one, 60.0, heard, || other.send(Request::Broadcast(b"hail".to_vec())));
    format!("{way:7} next day, {later:2} s apart  {}\n", show(&[met.map(|(time, _)| time)]))
}

#[test]
#[ignore = "a measurement over the internet"]
fn when_the_line_fails() {
    let mut trials: Vec<thread::JoinHandle<String>> = Vec::new();
    trials.extend([4, 10, 18, 35].map(|seconds| thread::spawn(move || blackout(seconds))));
    trials.extend([("public", 3), ("public", 9), ("public", 14), ("public", 19), ("far", 3), ("far", 9), ("far", 14), ("far", 19)].map(|(way, later)| thread::spawn(move || host_comes_later(way, later))));
    trials.extend([("lan", 6), ("public", 0), ("public", 6), ("far", 0), ("far", 6)].map(|(way, later)| thread::spawn(move || the_next_day(way, later))));
    for trial in trials {
        print!("{}", trial.join().unwrap());
    }
}
