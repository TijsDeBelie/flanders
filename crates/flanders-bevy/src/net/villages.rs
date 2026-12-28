//! How a village goes over the line: whole now and then, and in between only what changed since then.
//!
//! A village is some 30 to 50 KB when it is packed, and of that less than 1 KB changes in ten seconds. A relay lets
//! about 48 KB a second through for each player, so whole villages in a battle kept every letter waiting, and with
//! three friends behind strict firewalls half of everything was lost.
//!
//! What changed is told against the last whole village. Whoever does not have that one says so (`AGAIN`), and gets a
//! whole one. Games before 0.2.1-rc.22 know only whole villages: for them the game asks for those (`whole`).

use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};

use iroh::EndpointId;

use crate::peers::{CHANGES, LARGEST, Parcel, VILLAGE, pack};

/// The first byte of the message that asks somebody, named after it, for a whole village.
const AGAIN: u8 = 3;
/// Bytes a second for each connection through a relay: three quarters of what gets through, so that letters pass.
const RELAY: f32 = 36.0 * 1024.0;
/// What changed is told against a whole village that is no older than this.
const LASTS: Duration = Duration::from_secs(120);
/// Nobody gets another whole village sooner than this by asking for it.
const PATIENCE: Duration = Duration::from_secs(3);
/// A larger village than this is not kept to compare with, so that nobody can fill the memory.
const KEPT: usize = 2 << 20;

/// The size of the pieces in which two villages are compared.
const BLOCK: usize = 32;
/// A part that is in no older village.
const START: usize = 8;

fn digest(village: &[u8]) -> [u8; 8] {
    let digest = ring::digest::digest(&ring::digest::SHA256, village);
    digest.as_ref()[..8].try_into().expect("SHA-256 is longer")
}

/// What to do to `old` to get `new`: which part of the old one lies under each part of the new one, and where they
/// differ. Nearly everything of it is zero, so it packs well.
pub(super) fn compare(old: &[u8], new: &[u8]) -> Vec<u8> {
    let agree = |at: usize, shift: i64, length: usize| {
        let Ok(from) = usize::try_from(at as i64 + shift) else { return 0 };
        let (Some(old), new) = (old.get(from..from + length), &new[at..at + length]) else { return 0 };
        old.iter().zip(new).filter(|(a, b)| a == b).count()
    };
    let dull = |block: &[u8]| block.iter().all(|byte| *byte == block[0]);
    let mut places: HashMap<&[u8], usize> = HashMap::with_capacity(old.len() / BLOCK);
    for (at, block) in old.chunks_exact(BLOCK).enumerate().filter(|(_, block)| !dull(block)) {
        places.entry(block).or_insert(at * BLOCK);
    }
    let mut parts: Vec<(usize, i64)> = Vec::new();
    let (mut begin, mut shift, mut at, mut searched) = (0, 0i64, 0, 0);
    while at + BLOCK <= new.len() {
        if agree(at, shift, BLOCK) * 2 >= BLOCK {
            at += BLOCK;
            continue;
        }
        // Something was put in or taken out here: look where the old village goes on. (No place is looked at twice.)
        let end = (at + 4096).min(new.len() - BLOCK);
        let found = (at.max(searched)..=end).find_map(|here| {
            searched = here + 1;
            let there = *places.get(&new[here..here + BLOCK])? as i64 - here as i64;
            let more = (3 * BLOCK).min(new.len() - here);
            (there == shift || agree(here, there, more) * 5 >= more * 4).then_some((here, there))
        });
        match found {
            Some((here, there)) if there != shift => {
                parts.push((here - begin, shift));
                (begin, shift, at) = (here, there, here);
            }
            Some((here, _)) => at = here.max(at + 1),
            None => at += BLOCK,
        }
    }
    parts.push((new.len() - begin, shift));
    let mut bytes = Vec::with_capacity(START + parts.len() * START + new.len());
    bytes.extend((new.len() as u32).to_le_bytes());
    bytes.extend((parts.len() as u32).to_le_bytes());
    for (length, shift) in &parts {
        bytes.extend((*length as u32).to_le_bytes());
        bytes.extend((*shift as i32).to_le_bytes());
    }
    let mut at = 0;
    for (length, shift) in parts {
        bytes.extend((at..at + length).map(|here| new[here] ^ under(old, here, shift)));
        at += length;
    }
    bytes
}

/// The byte of the old village that lies under this one of the new.
fn under(old: &[u8], at: usize, shift: i64) -> u8 {
    usize::try_from(at as i64 + shift).ok().and_then(|from| old.get(from)).copied().unwrap_or(0)
}

/// The new village, from the old one and what `compare` said. `None` for anything that is not right.
fn apply(old: &[u8], changes: &[u8]) -> Option<Vec<u8>> {
    let number = |bytes: &[u8]| Some(u32::from_le_bytes(bytes.try_into().ok()?));
    let (head, rest) = changes.split_at_checked(START)?;
    let (length, parts) = (number(&head[..4])? as usize, number(&head[4..])? as usize);
    let (parts, body) = rest.split_at_checked(parts.checked_mul(START)?)?;
    if body.len() != length || length as u64 > LARGEST {
        return None;
    }
    let mut new = Vec::with_capacity(length);
    for part in parts.chunks_exact(START) {
        let (length, shift) = (number(&part[..4])? as usize, number(&part[4..])? as i32);
        let at = new.len();
        let body = body.get(at..at.checked_add(length)?)?;
        new.extend(body.iter().enumerate().map(|(i, byte)| byte ^ under(old, at + i, i64::from(shift))));
    }
    (new.len() == length).then_some(new)
}

/// A whole village that was sent or came, for the ones after it to be compared with.
struct Whole {
    serial: u64,
    life: u64,
    village: Vec<u8>,
    /// How much of it went over the line, and when.
    size: usize,
    at: Instant,
}

/// Our own village on its way out.
pub(super) struct Outgoing {
    base: Option<Whole>,
    latest: Option<(u64, Vec<u8>)>,
    /// Whether the latest one still has to go, and as a whole.
    waiting: Option<bool>,
    /// The pieces of the one that is on its way.
    pieces: VecDeque<Vec<u8>>,
    /// When the line is free for a piece again.
    free: Instant,
}

impl Outgoing {
    pub(super) fn new(now: Instant) -> Self {
        Self { base: None, latest: None, waiting: None, pieces: VecDeque::new(), free: now }
    }

    /// The village as it is now. It takes the place of an older one that still waits.
    pub(super) fn put(&mut self, life: u64, village: Vec<u8>, whole: bool) {
        self.latest = Some((life, village));
        self.waiting = Some(whole || self.waiting == Some(true));
    }

    /// Somebody does not have the whole village that the last changes were about.
    pub(super) fn again(&mut self, now: Instant) {
        let lately = self.base.as_ref().is_some_and(|base| now.duration_since(base.at) < PATIENCE);
        if self.latest.is_some() && self.pieces.is_empty() && !lately {
            self.waiting = Some(true);
        }
    }

    /// When the next piece may go, if there is one.
    pub(super) fn due(&self) -> Option<Instant> {
        (self.waiting.is_some() || !self.pieces.is_empty()).then_some(self.free)
    }

    /// The next piece to send. `relayed` is how many of our connections go through a relay: letters pass between
    /// the pieces there. A newer village waits until the one before it is on its way, or none would ever arrive.
    pub(super) fn next(&mut self, serial: u64, relayed: usize, now: Instant) -> Option<Vec<u8>> {
        if self.pieces.is_empty() {
            self.pieces = self.open(serial, now).into();
        }
        let piece = self.pieces.pop_front()?;
        self.free = now + Duration::from_secs_f32((piece.len() * relayed) as f32 / RELAY);
        Some(piece)
    }

    /// The pieces of the village that waits.
    fn open(&mut self, serial: u64, now: Instant) -> Vec<Vec<u8>> {
        let Some(whole) = self.waiting.take() else { return Vec::new() };
        let Some((life, village)) = &self.latest else { return Vec::new() };
        let size = |pieces: &[Vec<u8>]| pieces.iter().map(Vec::len).sum::<usize>();
        let base = self.base.as_ref().filter(|base| !whole && base.life == *life && now.duration_since(base.at) < LASTS);
        let changes = base.map(|base| {
            let mut bytes = base.serial.to_le_bytes().to_vec();
            bytes.extend(digest(village));
            bytes.extend(compare(&base.village, village));
            pack(CHANGES, serial, *life, &bytes)
        });
        // (as soon as much has changed, a whole one serves better)
        let most = base.map_or(0, |base| base.size / 3);
        if let Some(pieces) = changes.filter(|pieces| !pieces.is_empty() && size(pieces) <= most) {
            return pieces;
        }
        let pieces = pack(VILLAGE, serial, *life, village);
        let whole = Whole { serial, life: *life, village: village.clone(), size: size(&pieces), at: now };
        self.base = Some(whole).filter(|whole| whole.village.len() <= KEPT);
        pieces
    }
}

/// What came of a piece.
#[derive(Debug, PartialEq)]
pub(super) enum Arrival {
    Nothing,
    /// The village is complete: which life of theirs it is, and the village.
    Village(u64, Vec<u8>),
    /// We lack what the changes are about: they have to send a whole one.
    Lacking,
}

/// The villages of one other player on their way in.
pub(super) struct Incoming {
    whole: Parcel,
    changes: Parcel,
    base: Option<Whole>,
    /// The number of the last one that was handed on.
    last: u64,
    asked: Option<Instant>,
}

impl Default for Incoming {
    fn default() -> Self {
        Self { whole: Parcel::new(VILLAGE), changes: Parcel::new(CHANGES), base: None, last: 0, asked: None }
    }
}

impl Incoming {
    pub(super) fn is_piece(body: &[u8]) -> bool {
        Parcel::is_piece(body, VILLAGE) || Parcel::is_piece(body, CHANGES)
    }

    pub(super) fn add(&mut self, body: &[u8], now: Instant) -> Arrival {
        if Parcel::is_piece(body, VILLAGE) {
            let Some((life, village)) = self.whole.add(body) else { return Arrival::Nothing };
            let serial = self.whole.serial();
            self.base = (village.len() <= KEPT).then(|| Whole { serial, life, village: village.clone(), size: 0, at: now });
            self.asked = None;
            return self.hand_on(serial, life, village);
        }
        let Some((life, bytes)) = self.changes.add(body) else { return Arrival::Nothing };
        let Some((head, changes)) = bytes.split_at_checked(16) else { return Arrival::Nothing };
        let about = u64::from_le_bytes(head[..8].try_into().expect("eight bytes"));
        let known = self.base.as_ref().map_or(0, |base| base.serial);
        if known > about {
            return Arrival::Nothing;
        }
        let base = self.base.as_ref().filter(|base| base.serial == about && base.life == life);
        let village = base.and_then(|base| apply(&base.village, changes)).filter(|village| digest(village) == head[8..]);
        if let Some(village) = village {
            self.asked = None;
            return self.hand_on(self.changes.serial(), life, village);
        }
        // (its pieces may still be coming in, or we asked a moment ago)
        let coming = known < about && self.whole.serial() >= about;
        match self.asked {
            Some(asked) if now.duration_since(asked) < 2 * PATIENCE => Arrival::Nothing,
            before => {
                self.asked = Some(now);
                if before.is_none() && coming { Arrival::Nothing } else { Arrival::Lacking }
            }
        }
    }

    /// (one that was overtaken by a later one is of no use any more)
    fn hand_on(&mut self, serial: u64, life: u64, village: Vec<u8>) -> Arrival {
        if serial < self.last {
            return Arrival::Nothing;
        }
        self.last = serial;
        Arrival::Village(life, village)
    }
}

/// The words to `whom` that we need a whole village of theirs.
pub(super) fn ask_again(whom: EndpointId) -> Vec<u8> {
    [&[AGAIN][..], whom.as_bytes()].concat()
}

/// Whether somebody asks `me` for a whole village; `None` if this is not such a message.
pub(super) fn asks_again(body: &[u8], me: EndpointId) -> Option<bool> {
    (body.first() == Some(&AGAIN)).then(|| body[1..] == me.as_bytes()[..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::peers::noise;

    fn whole(incoming: &mut Incoming, pieces: Vec<Vec<u8>>, now: Instant) -> Arrival {
        pieces.iter().map(|piece| incoming.add(piece, now)).last().unwrap_or(Arrival::Nothing)
    }

    /// All pieces of the village that waits.
    fn all(out: &mut Outgoing, serial: u64, now: Instant) -> Vec<Vec<u8>> {
        std::iter::from_fn(|| out.next(serial, 0, now)).collect()
    }

    fn size(pieces: &[Vec<u8>]) -> usize {
        pieces.iter().map(Vec::len).sum()
    }

    #[test]
    fn what_changed_gives_the_same_village() {
        let old = noise(60_000);
        let mut news = vec![old.clone(), Vec::new(), noise(500), [noise(40), old.clone()].concat(), old[..50_000].to_vec()];
        // a few bytes here and there, a part put in, one taken out, and one moved
        let mut touched = old.clone();
        (0..60_000).step_by(997).for_each(|at| touched[at] ^= 0x55);
        news.push(touched.clone());
        news.push([&touched[..20_001], &[1; 333], &touched[20_001..40_000], &touched[41_003..]].concat());
        news.push([&old[30_000..], &old[..30_000]].concat());
        for new in &news {
            let changes = compare(&old, new);
            assert_eq!(apply(&old, &changes).as_ref(), Some(new));
        }
        let packed = |new: &[u8]| size(&pack(CHANGES, 1, 1, &compare(&old, new)));
        assert!(packed(&news[6]) < 2500, "{} bytes", packed(&news[6]));
        assert!(packed(&news[7]) < 400, "{} bytes", packed(&news[7]));
        assert_eq!(apply(&[], &compare(&[], &old)), Some(old));
    }

    #[test]
    fn junk_changes_nothing() {
        let old = noise(5000);
        let good = compare(&old, &noise(6000));
        for cut in [0, 3, 8, 12, good.len() - 1] {
            assert_eq!(apply(&old, &good[..cut]), None);
        }
        let mut long = good.clone();
        long[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(apply(&old, &long), None);
        let mut far = good;
        far[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(apply(&old, &far), None);
    }

    #[test]
    fn a_real_village_costs_little_after_the_first_time() {
        let mut world = game_core::World::new(1337, 0, 0);
        assert!(world.cheat(3, 0, 0) && world.cheat(1, 30, 0));
        let now = Instant::now();
        let (mut out, mut incoming) = (Outgoing::new(now), Incoming::default());
        let mut sizes = Vec::new();
        for serial in 1..=20 {
            (0..5).for_each(|_| world.step());
            let village = world.snapshot();
            out.put(7, village.clone(), false);
            let pieces = all(&mut out, serial, now);
            sizes.push(size(&pieces));
            assert_eq!(whole(&mut incoming, pieces, now), Arrival::Village(7, village));
        }
        assert!(sizes[1..].iter().all(|size| *size * 3 <= sizes[0]), "{sizes:?}");
    }

    #[test]
    fn whoever_lacks_the_whole_village_asks_for_it() {
        let begin = Instant::now();
        let later = |seconds| begin + Duration::from_secs(seconds);
        let mut out = Outgoing::new(begin);
        let mut village = noise(100_000);
        out.put(1, village.clone(), false);
        let first = all(&mut out, 1, begin);
        village[70] ^= 1;
        out.put(1, village.clone(), false);
        let second = all(&mut out, 2, begin);
        assert!(size(&second) * 50 < size(&first));

        let mut newcomer = Incoming::default();
        assert_eq!(whole(&mut newcomer, second.clone(), begin), Arrival::Lacking);
        out.put(1, village.clone(), false);
        assert_eq!(whole(&mut newcomer, all(&mut out, 3, later(1)), later(1)), Arrival::Nothing, "asked just now");
        out.again(later(1));
        assert_eq!(out.due(), None, "nobody gets one all the time");
        out.again(later(4));
        assert!(out.due().is_some());
        assert_eq!(whole(&mut newcomer, all(&mut out, 4, later(4)), later(4)), Arrival::Village(1, village.clone()));

        // one whose whole village is still on its way waits for that
        let mut slow = Incoming::default();
        assert_eq!(slow.add(&first[0], begin), Arrival::Nothing);
        assert_eq!(whole(&mut slow, second, begin), Arrival::Nothing);
        // another life of the village begins with a whole one, and so does one that the game asks for
        for (life, whole) in [(2, false), (2, true)] {
            out.put(life, village.clone(), whole);
            assert!(size(&all(&mut out, 9, later(5))) > 90_000);
        }
        let me = iroh::SecretKey::generate().public();
        let other = iroh::SecretKey::generate().public();
        assert_eq!(asks_again(&ask_again(me), me), Some(true));
        assert_eq!(asks_again(&ask_again(other), me), Some(false));
        assert_eq!(asks_again(b"{}", me), None);
    }

    #[test]
    fn a_village_waits_until_the_line_is_free() {
        let begin = Instant::now();
        let mut out = Outgoing::new(begin);
        out.put(1, noise(48 * 1024), true);
        let (mut now, mut sent) = (begin, 0);
        while let Some(due) = out.due() {
            assert!((due - now).as_secs_f32() < 1.0, "a letter waits {:?}", due - now);
            now = due;
            sent += out.next(1, 3, now).unwrap().len();
            if sent < 12_000 {
                // (these come while the first is on its way, and only the newest of them goes after it)
                out.put(1, noise(2000), true);
                out.put(1, noise(1000), false);
            }
        }
        let took = (now - begin).as_secs_f32();
        assert!((3.4..5.0).contains(&took), "{took} s for three times 48 KB");
        assert!((49_152..51_000).contains(&sent), "{sent} bytes");
        let free = now + Duration::from_secs(1);
        out.put(1, noise(48 * 1024), true);
        assert!(all(&mut out, 2, free).len() > 1);
        out.put(1, noise(1000), false);
        assert_eq!(out.due(), Some(free), "straight connections wait for nothing");
    }
}
