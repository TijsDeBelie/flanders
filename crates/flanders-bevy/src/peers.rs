//! What players in a room send each other (together.rs carries it, campaign.rs carries it out).
//!
//! Everybody's own computer decides about their own village, and nobody else's does. The others get the
//! village as it is, every few seconds, and let time pass in their copy until the next one comes: that is
//! what a visitor sees. Whatever goes from one village to the other (goods, soldiers, offers) goes as a
//! numbered deed, which is sent again until the other side has it in a save. So a lost connection, or a
//! game that is closed in the middle, costs nobody an army.
//!
//! A room is for friends who were invited. What a village says about itself is believed (within what the
//! rules allow), because only its own player can know; a changed game could lie about it.

use std::{collections::VecDeque, io::Read};

use serde::{Deserialize, Serialize};

/// Seconds of silence after which somebody is taken to be away.
pub(crate) const SILENCE: f64 = 20.0;
/// How many ticks a copy may run ahead of what its owner last said.
pub(crate) const LEAD: u64 = 4;
/// Ticks an offer waits for an answer: half a day (four minutes at the normal speed).
pub(crate) const PATIENCE: u64 = 120;
/// Ticks after which a yes to our offer comes too late: the time to answer, and as much again for the way.
const OFFER_LASTS: u64 = 2 * PATIENCE;
/// The largest village anybody has to read, unpacked.
pub(crate) const LARGEST: u64 = 8 << 20;
const PIECE: usize = 40 * 1024;
const PIECES: usize = 24;
/// Pieces are no smaller than this. Letters go between them, so they are no larger than they have to be either.
const SMALL: usize = 10 * 1024;
/// The first byte of a piece of a village, and of what changed in one (net/villages.rs); the messages of the game are
/// JSON and start with a brace.
pub(crate) const VILLAGE: u8 = 1;
pub(crate) const CHANGES: u8 = 2;
const HEAD: usize = 1 + 8 + 1 + 1 + 8;
/// More deeds than this wait for nobody.
const WAITING: usize = 400;

pub(crate) type Units = [u32; 6];

/// Something that happens to the other village because of ours.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(tag = "d", rename_all = "lowercase")]
pub(crate) enum Deed {
    /// Taken back before it arrived.
    Nothing,
    /// Our caravan stands at your gate.
    Goods { res: u8, amount: i32 },
    /// We took your goods and paid this much.
    Paid { res: u8, amount: i32, gold: i32 },
    /// We want nothing from you: your caravan comes home.
    TurnedBack { res: u8, amount: i32 },
    /// A trade pact, peace or an alliance.
    Offer { kind: u8, days: i32 },
    Answer { kind: u8, days: i32, yes: bool },
    /// We cannot keep to what you agreed to.
    Broken { kind: u8 },
    /// An envoy with gifts.
    Envoy,
    /// We made war on somebody else without defying them first.
    Treachery,
    /// Our army is before your walls. (`after`: your last deed that we knew of; see `Peer::settle`.)
    Attack { units: Units, tech: u16, after: u32 },
    /// We call off our attack.
    Retreat,
    /// The fight in our village is over, and this is what is left of all you sent up to your deed `upto`.
    Report { lost: bool, survivors: Units, loot: Vec<i32>, upto: u32 },
    /// Our soldiers come to stand with yours (`summons`: the service you called for, or 0).
    Aid { units: Units, summons: i32, after: u32 },
    Hosted,
    /// The soldiers of your deed `of` were not let in: they come home as they went.
    Refused { of: u32 },
    /// Send our soldiers home.
    Recall,
    /// Your soldiers have left us: what lives of all you sent up to your deed `upto`.
    Home { units: Units, upto: u32 },
    /// You were away for too long: our soldiers went home by themselves.
    Gone,
    /// Villeins of ours ran away to you.
    Runaways { n: u32 },
    /// Our bailiff wants them back.
    Demand { n: u32 },
    GaveBack { n: u32 },
    Kept { n: u32 },
    /// So many soldiers of ours attack yours in a territory that you hold.
    Storm { shire: u16, men: u32 },
    /// Yours drove ours out of it, and so many of them fell. (`at`: when that was here.)
    Driven { shire: u16, fallen: u32, at: u64 },
    /// Ours still hold it: it takes `need` soldiers (0: it cannot be taken from us now).
    Withstood { shire: u16, need: u32 },
    /// You have brought our village down: these territories are yours.
    Beaten { shires: Vec<u16>, at: u64 },
    /// We call down wrath from heaven on your village (a power of game-core's faith.rs).
    Wrath { power: u8 },
    /// How yours went here: 0 it struck, 1 holy protection turned it away, below 0 heaven spared us.
    Struck { power: u8, how: i32 },
    /// A man of the thieves' guild whom we paid comes to your village (a job of game-core's crime.rs).
    Thief { job: u8 },
    /// How yours did here: 0 his job is done (with what he took), 1 he was caught, below 0 he never got in.
    Robbed { job: u8, how: i32, res: u8, amount: i32 },
}

/// The deeds between us and one other player, in order and each of them once.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
pub(crate) struct Mail {
    /// The number of our last deed.
    last: u32,
    /// Ours that they do not have in a save yet.
    waiting: VecDeque<(u32, Deed)>,
    /// The last one of theirs that was carried out here.
    taken: u32,
    /// ... as it stood in our last save that is on the disk, and in the one being written.
    #[serde(skip)]
    kept: u32,
    /// The saves being written: their tick, and what had been carried out by then.
    #[serde(skip)]
    writing: Vec<(u64, u32)>,
    /// What they said they have carried out: only later ones are sent again.
    #[serde(skip)]
    theirs: u32,
    /// The number of our last deed in the save this game started from, and whether they told since then how
    /// far they are. Before that no deed goes out: its number may have been used after that save was made.
    #[serde(skip)]
    old: u32,
    #[serde(skip)]
    met: bool,
    /// Something new to say.
    #[serde(skip)]
    news: bool,
}

/// What goes over the line: which deeds we have of theirs, and ours that they lack.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(crate) struct Letter {
    /// The village this is about, and the one it comes from: a village that started again is another one.
    pub yours: u64,
    pub mine: u64,
    pub taken: u32,
    pub kept: u32,
    /// How far the sender thinks the reader is, and the number of the first deed in it.
    pub base: u32,
    pub first: u32,
    pub deeds: Vec<Deed>,
}

impl Mail {
    /// A save was read: what it says has been carried out is on the disk.
    pub(crate) fn restored(&mut self) {
        self.kept = self.taken;
        self.old = self.last;
    }

    /// The number of their last deed that was carried out here.
    pub(crate) fn taken(&self) -> u32 {
        self.taken
    }

    /// The number the next deed will have.
    fn next(&self) -> u32 {
        self.last + 1
    }

    pub(crate) fn send(&mut self, deed: Deed) {
        self.last += 1;
        self.waiting.push_back((self.last, deed));
        if self.waiting.len() > WAITING {
            self.waiting.pop_front();
        }
        self.news = true;
    }

    /// Takes a deed back if the other side does not have it yet.
    fn withdraw(&mut self, number: u32) -> bool {
        let waits = number > self.theirs;
        match self.waiting.iter_mut().find(|(n, _)| *n == number) {
            Some((_, deed)) if waits => {
                *deed = Deed::Nothing;
                true
            }
            _ => false,
        }
    }

    pub(crate) fn saving(&mut self, tick: u64) {
        self.writing.push((tick, self.taken));
    }

    /// The save of `tick` is on the disk.
    pub(crate) fn saved(&mut self, tick: u64) {
        let Some(at) = self.writing.iter().rposition(|(of, _)| *of <= tick) else { return };
        let kept = self.writing.drain(..=at).next_back().map_or(self.kept, |(_, taken)| taken);
        if self.kept != kept {
            self.kept = kept;
            self.news = true;
        }
    }

    /// Whether there is a reason to write now rather than at the next greeting.
    pub(crate) fn has_news(&self) -> bool {
        self.news
    }

    pub(crate) fn write(&mut self, yours: u64, mine: u64) -> Letter {
        self.news = false;
        let most = if self.met { 60 } else { 0 };
        let lacking = self.waiting.iter().filter(|(n, _)| *n > self.theirs).take(most);
        let first = lacking.clone().next().map_or(self.last + 1, |(n, _)| *n);
        let deeds = lacking.map(|(_, deed)| deed.clone()).collect();
        Letter { yours, mine, taken: self.taken, kept: self.kept, base: self.theirs, first, deeds }
    }

    /// The first letter since this game started: if they have deeds of ours that we do not know of, our game went
    /// back to an older save, and what we did since gets numbers after those. Returns how many numbers later.
    fn meet(&mut self, taken: u32) -> u32 {
        // (more deeds than anybody ever does: they made that number up)
        let shift = Some(taken.saturating_sub(self.old)).filter(|shift| !self.met && *shift < 1 << 24).unwrap_or(0);
        self.news |= !self.met;
        self.met = true;
        for (n, _) in self.waiting.iter_mut().filter(|(n, _)| *n > self.old) {
            *n += shift;
        }
        self.last += shift;
        shift
    }

    /// Reads a letter: the deeds in it that are new, in order, with their numbers.
    fn read(&mut self, letter: Letter) -> Vec<(u32, Deed)> {
        let (taken, kept) = (letter.taken.min(self.last), letter.kept.min(letter.taken));
        while self.waiting.front().is_some_and(|(n, _)| *n <= kept) {
            self.waiting.pop_front();
        }
        // (lower than before when it was their game that went back)
        self.theirs = taken;
        if letter.base <= self.taken && letter.first > self.taken + 1 {
            // They no longer have the ones in between: our own save must have been older than what we told them.
            self.taken = letter.first - 1;
        }
        let mut new = Vec::new();
        for (at, deed) in letter.deeds.into_iter().enumerate() {
            if Some(self.taken) == letter.first.saturating_add(at as u32).checked_sub(1) {
                self.taken += 1;
                self.news = true;
                new.push((self.taken, deed));
            }
        }
        new
    }
}

/// Another player, for as long as our village knows them.
#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub(crate) struct Peer {
    /// Who they are on the network.
    pub id: String,
    /// Which village of theirs this is, and how many there have been.
    pub life: u64,
    pub epoch: i32,
    pub mail: Mail,
    /// Our soldiers that are with them.
    pub out: Vec<Sent>,
    /// What our attacks took along, by the number of the deed: it comes back with whoever is turned away.
    #[serde(skip)]
    pub kits: Vec<(u32, u16)>,
    /// Our goods that they did not answer for yet.
    pub owed: Vec<(u8, i32)>,
    /// The treaties we offered them that they did not answer yet: the kind, for how many days, and when.
    #[serde(default)]
    pub offered: Vec<(u8, i32, u64)>,
    /// The treaties between us at the last tick, as `relations_flat` has them.
    pub treaties: i32,
    /// Our last deed that told them what became of theirs.
    pub settled: u32,
    /// Soldiers of theirs stand here to help.
    pub hosting: bool,
    /// They want them back as soon as the fight here is over.
    pub recall: bool,
    /// What is here of theirs belongs to nobody any more: their village is no more, or it gave them up.
    pub stray: bool,
    /// Our armies that attack a territory of theirs, until they tell how that went.
    #[serde(default)]
    pub storms: Vec<Storm>,
    /// Attacks of theirs on a territory of ours whose soldiers we cannot all see yet: until when we look out for them.
    #[serde(default)]
    pub sightings: Vec<Sighting>,
    /// The territories that they lost to us, and when on their calendar: a claim of theirs from before that is old news.
    #[serde(default)]
    pub lost: Vec<(u16, u64)>,
    /// The territories that we lost to them, and when: they are taken for theirs until we can see it.
    #[serde(default)]
    pub ceded: Vec<(u16, u64)>,
    /// When we last marched on their village. Only then can they say that we brought it down, and once for every time:
    /// nobody is given land with a revolt in it that they did not fight for.
    #[serde(default)]
    pub struck: Option<u64>,
    /// The territories that they held on the copy before this one: what they lost may be gone from the newest.
    #[serde(skip)]
    pub had: Vec<u16>,
    /// Since when they have been away, on our calendar.
    pub gone: Option<u64>,
    #[serde(skip)]
    pub here: bool,
    /// Their clock, as they last told.
    #[serde(skip)]
    pub tick: u64,
    #[serde(skip)]
    pub running: bool,
}

/// Soldiers of ours with another player.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(crate) struct Sent {
    /// The deed that sent them.
    deed: u32,
    pub units: Units,
    /// To help, and not to attack.
    pub aid: bool,
}

/// An army of ours that attacks a territory of another player.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(crate) struct Storm {
    deed: u32,
    pub shire: u16,
    pub army: u32,
}

/// An attack of theirs that waits until we see the soldiers.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(crate) struct Sighting {
    pub shire: u16,
    /// How many there are, they say.
    pub men: u32,
    pub until: u64,
}

pub(crate) fn sum<'a>(units: impl Iterator<Item = &'a Units>) -> Units {
    units.fold(Units::default(), |mut sum, units| {
        for (sum, n) in sum.iter_mut().zip(units) {
            *sum = sum.saturating_add(*n);
        }
        sum
    })
}

impl Peer {
    /// Reads their letter: the deeds in it that are new, with their numbers.
    pub(crate) fn read(&mut self, letter: Letter) -> Vec<(u32, Deed)> {
        let old = self.mail.old;
        let shift = self.mail.meet(letter.taken);
        let storms = self.storms.iter_mut().map(|storm| &mut storm.deed);
        for number in self.out.iter_mut().map(|sent| &mut sent.deed).chain(storms).chain([&mut self.settled]) {
            if *number > old {
                *number += shift;
            }
        }
        self.mail.read(letter)
    }

    /// Sends soldiers with a deed.
    pub(crate) fn dispatch(&mut self, units: Units, deed: Deed) {
        let aid = matches!(deed, Deed::Aid { .. });
        if let Deed::Attack { tech, .. } = deed {
            self.kits.push((self.mail.next(), tech));
        }
        self.out.push(Sent { deed: self.mail.next(), units, aid });
        self.mail.send(deed);
    }

    /// Tells them what became of all the soldiers they sent so far.
    pub(crate) fn account(&mut self, deed: Deed) {
        self.settled = self.mail.next();
        self.mail.send(deed);
    }

    /// An army of ours attacks a territory of theirs.
    pub(crate) fn storm(&mut self, shire: u16, army: u32, men: u32) {
        self.storms.push(Storm { deed: self.mail.next(), shire, army });
        self.mail.send(Deed::Storm { shire, men });
    }

    /// They told how our attack on that territory went. Returns the army, if we still wait for it.
    pub(crate) fn storm_over(&mut self, shire: u16) -> Option<u32> {
        let at = self.storms.iter().position(|storm| storm.shire == shire)?;
        Some(self.storms.remove(at).army)
    }

    /// They left: an attack that they have not heard of yet does not wait for them.
    pub(crate) fn hold_back(&mut self) {
        let mail = &mut self.mail;
        self.storms.retain(|storm| !mail.withdraw(storm.deed));
    }

    /// We offer them a treaty.
    pub(crate) fn offer(&mut self, kind: u8, days: i32, now: u64) {
        if self.offered.len() >= 16 {
            self.offered.remove(0);
        }
        self.offered.push((kind, days, now));
        self.mail.send(Deed::Offer { kind, days });
    }

    /// They answered an offer. False if we never made it, or too long ago. (Of two offers of the same thing they
    /// only see the last one, so the ones before it are done with too.)
    pub(crate) fn answered(&mut self, kind: u8, days: i32, now: u64) -> bool {
        self.offered.retain(|offer| now.saturating_sub(offer.2) <= OFFER_LASTS);
        let Some(at) = self.offered.iter().position(|offer| (offer.0, offer.1) == (kind, days)) else { return false };
        let mut i = 0;
        self.offered.retain(|offer| {
            i += 1;
            i > at + 1 || offer.0 != kind
        });
        true
    }

    /// They told what became of the soldiers we sent up to our deed `upto`. Returns those, if any were still out,
    /// and the ones who are on their way: they were sent before we knew, so they find a closed door (`welcome`)
    /// and turn round now.
    pub(crate) fn settle(&mut self, upto: u32) -> (Option<Units>, Units) {
        let (there, coming): (Vec<_>, Vec<_>) = self.out.drain(..).partition(|sent| sent.deed <= upto);
        let units = |sent: &[Sent]| sum(sent.iter().map(|sent| &sent.units));
        ((!there.is_empty()).then(|| units(&there)), units(&coming))
    }

    /// Whether soldiers sent after they knew our deed `after` can come in: see `settle`.
    pub(crate) fn welcome(&self, after: u32) -> bool {
        after >= self.settled
    }

    /// The soldiers of our deed `of` were not let in.
    pub(crate) fn turned_away(&mut self, of: u32) -> Option<Units> {
        let at = self.out.iter().position(|sent| sent.deed == of)?;
        Some(self.out.remove(at).units)
    }

    /// What the army of our deed `of` took along.
    pub(crate) fn kit(&mut self, of: u32) -> Option<u16> {
        let kit = self.kits.iter().find(|(deed, _)| *deed == of).map(|(_, kit)| *kit);
        self.kits.retain(|(deed, _)| *deed > of);
        kit
    }

    /// Our soldiers do not wait for them any longer. Returns those who come home.
    pub(crate) fn give_up(&mut self) -> Units {
        let out = std::mem::take(&mut self.out);
        let mut arrived = false;
        for sent in &out {
            arrived |= !self.mail.withdraw(sent.deed);
        }
        if arrived {
            self.mail.send(Deed::Gone);
        }
        sum(out.iter().map(|sent| &sent.units))
    }
}

/// Something only the player can answer.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(crate) struct Ask {
    pub number: u32,
    pub from: String,
    pub matter: Matter,
    /// Without an answer by this tick it is a no.
    pub until: u64,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Matter {
    Offer { kind: u8, days: i32 },
    Reclaim { n: u32 },
}

/// What a player says about themselves to the room.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Hello {
    pub v: u32,
    pub name: String,
    /// Nobody sits there: a computer lord of another player's game.
    pub computer: bool,
    pub seed: u64,
    pub rules: String,
    pub life: u64,
    pub tick: u64,
    pub running: bool,
    /// How fast they would like time to go, times the normal speed.
    pub pace: f32,
    pub buildings: u32,
    pub people: u32,
    pub soldiers: u32,
    /// Where their village stands, or where they would like to found it (`arriving`).
    pub site: Option<(i32, i32)>,
    pub arriving: bool,
    /// How to reach them, for whoever comes back another day.
    pub invite: String,
    /// The sites they know to be taken, also by players who are away.
    pub taken: Vec<(i32, i32)>,
    /// Whose villages they have.
    pub have: Vec<String>,
    /// Who is on the way in and which site they chose. They are silent while their village is founded, and somebody
    /// who arrives just then would take the same one.
    pub claimed: Vec<(String, (i32, i32))>,
    /// Their game can read what changed in a village (net/villages.rs). Those before 0.2.1-rc.22 need whole ones.
    pub changes: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "t", rename_all = "lowercase")]
pub(crate) enum Message {
    Hello(Box<Hello>),
    Mail { to: String, letter: Letter },
    Chat { text: String },
    /// Leaves the room.
    Bye,
}

/// Bytes that do not pack.
#[cfg(test)]
pub(crate) fn noise(count: usize) -> Vec<u8> {
    let mut state = 0x9e37_79b9_u32;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state >> 11) as u8
    };
    (0..count).map(|_| next()).collect()
}

/// Packs a village, or what changed in it (`kind`), into pieces small enough to send.
pub(crate) fn pack(kind: u8, serial: u64, life: u64, village: &[u8]) -> Vec<Vec<u8>> {
    use std::io::Write;
    let mut packer = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    let Ok(packed) = packer.write_all(village).and_then(|()| packer.finish()) else { return Vec::new() };
    let size = packed.len().div_ceil(PIECES).clamp(SMALL, PIECE);
    let count = packed.len().div_ceil(size);
    if count == 0 || count > PIECES {
        return Vec::new();
    }
    packed
        .chunks(size)
        .enumerate()
        .map(|(at, piece)| {
            let mut bytes = Vec::with_capacity(HEAD + piece.len());
            bytes.push(kind);
            bytes.extend(serial.to_le_bytes());
            bytes.extend([at as u8, count as u8]);
            bytes.extend(life.to_le_bytes());
            bytes.extend(piece);
            bytes
        })
        .collect()
}

/// The pieces of the village that one player is sending. A later village has a higher number.
pub(crate) struct Parcel {
    kind: u8,
    serial: u64,
    pieces: Vec<Option<Vec<u8>>>,
}

impl Parcel {
    pub(crate) fn new(kind: u8) -> Self {
        Self { kind, serial: 0, pieces: Vec::new() }
    }

    pub(crate) fn is_piece(body: &[u8], kind: u8) -> bool {
        body.first() == Some(&kind)
    }

    /// The number of the last one that began to come in.
    pub(crate) fn serial(&self) -> u64 {
        self.serial
    }

    /// Adds a piece. With the last one it is whole: which life of theirs it is, and the village.
    pub(crate) fn add(&mut self, body: &[u8]) -> Option<(u64, Vec<u8>)> {
        let (head, piece) = body.split_at_checked(HEAD)?;
        let serial = u64::from_le_bytes(head[1..9].try_into().ok()?);
        let (at, count) = (usize::from(head[9]), usize::from(head[10]));
        let life = u64::from_le_bytes(head[11..19].try_into().ok()?);
        if head[0] != self.kind || at >= count || count > PIECES || piece.len() > PIECE || serial < self.serial {
            return None;
        }
        if self.serial != serial {
            (self.serial, self.pieces) = (serial, vec![None; count]);
        }
        // (nothing is left to wait for once it is whole)
        if self.pieces.len() != count {
            return None;
        }
        self.pieces[at] = Some(piece.to_vec());
        if self.pieces.iter().any(Option::is_none) {
            return None;
        }
        let packed: Vec<u8> = std::mem::take(&mut self.pieces).into_iter().flatten().flatten().collect();
        let mut village = Vec::new();
        let mut unpacker = flate2::read::ZlibDecoder::new(&packed[..]).take(LARGEST + 1);
        unpacker.read_to_end(&mut village).ok()?;
        (village.len() as u64 <= LARGEST).then_some((life, village))
    }
}

/// The best free site for a new village: a good way off from everybody (as for the computer lords), and
/// then as near to the others as there is.
pub(crate) fn seat(sites: &[(i32, i32)], taken: &[(i32, i32)]) -> Option<(i32, i32)> {
    const GAP: f32 = 150.0;
    const FAR: f32 = 500.0;
    let nearest = |site: (i32, i32)| {
        taken
            .iter()
            .map(|other| ((site.0 - other.0) as f32).hypot((site.1 - other.1) as f32))
            .fold(f32::INFINITY, f32::min)
    };
    let free = sites.iter().copied().map(|site| (nearest(site), site)).filter(|(gap, _)| *gap >= GAP);
    // The far ones come first, the nearest of them before the others; of the near ones the furthest.
    free.min_by(|(a, _), (b, _)| {
        let rank = |gap: f32| if gap >= FAR { (0, gap) } else { (1, -gap) };
        let (a, b) = (rank(*a), rank(*b));
        a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
    })
    .map(|(_, site)| site)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn envoy(n: i32) -> Deed {
        Deed::Offer { kind: 0, days: n }
    }

    impl Mail {
        fn deeds(&mut self, letter: Letter) -> Vec<Deed> {
            self.meet(letter.taken);
            self.read(letter).into_iter().map(|(_, deed)| deed).collect()
        }
    }

    /// Two who have heard from each other.
    fn acquainted() -> (Mail, Mail) {
        let (mut a, mut b) = (Mail::default(), Mail::default());
        a.deeds(b.write(1, 2));
        b.deeds(a.write(2, 1));
        (a, b)
    }

    #[test]
    fn deeds_come_once_and_in_order_whatever_the_line_does() {
        let (mut a, mut b) = acquainted();
        a.send(envoy(1));
        a.send(envoy(2));
        let lost = a.write(2, 1);
        assert_eq!(lost.deeds.len(), 2);
        a.send(envoy(3));
        let letter = a.write(2, 1);
        assert_eq!(b.deeds(letter.clone()), [envoy(1), envoy(2), envoy(3)]);
        assert!(b.read(letter).is_empty(), "the same letter again");
        assert!(b.read(lost).is_empty(), "a late one");
        // what has been carried out is not sent again, but it is not forgotten either
        a.read(b.write(1, 2));
        assert!(a.write(2, 1).deeds.is_empty());
        assert_eq!(a.waiting.len(), 3);
        // until it is in a save
        b.saving(30);
        b.saved(29);
        a.read(b.write(1, 2));
        assert_eq!(a.waiting.len(), 3, "that was an earlier save");
        b.saved(30);
        a.read(b.write(1, 2));
        assert!(a.waiting.is_empty());
        a.send(envoy(4));
        assert_eq!(b.deeds(a.write(2, 1)), [envoy(4)]);
        // a letter that takes for granted what is not here says nothing
        a.send(envoy(5));
        a.send(envoy(6));
        let mut later = a.write(2, 1);
        (later.base, later.first) = (5, 6);
        later.deeds.drain(..2);
        assert!(b.read(later).is_empty());
        assert_eq!(b.deeds(a.write(2, 1)), [envoy(5), envoy(6)]);
    }

    #[test]
    fn a_game_that_goes_back_to_an_older_save_catches_up() {
        let (mut a, mut b) = acquainted();
        a.send(envoy(1));
        b.read(a.write(2, 1));
        b.saving(30);
        b.saved(30);
        let saved = serde_json::to_vec(&b).unwrap();
        a.read(b.write(1, 2));
        a.send(envoy(2));
        b.read(a.write(2, 1));
        a.read(b.write(1, 2));
        // the receiver crashes before the next save: it gets the second deed again
        let mut b: Mail = serde_json::from_slice(&saved).unwrap();
        b.restored();
        a.read(b.write(1, 2));
        assert_eq!(b.deeds(a.write(2, 1)), [envoy(2)]);
        // the sender crashes and knows of no deed at all: its next ones are not taken for the old ones
        let mut a = Mail::default();
        a.send(envoy(3));
        a.send(envoy(4));
        assert!(a.write(2, 1).deeds.is_empty(), "it waits until it knows how far the other is");
        a.deeds(b.write(1, 2));
        assert_eq!(b.deeds(a.write(2, 1)), [envoy(3), envoy(4)]);
        // the receiver starts from a save that is older than what it told: what is gone is gone
        b.saving(60);
        b.saved(60);
        a.read(b.write(1, 2));
        assert!(a.waiting.is_empty());
        let mut b: Mail = serde_json::from_slice(&saved).unwrap();
        b.restored();
        a.send(envoy(5));
        assert!(b.deeds(a.write(2, 1)).is_empty(), "a letter written before the sender knew");
        a.read(b.write(1, 2));
        assert_eq!(b.deeds(a.write(2, 1)), [envoy(5)]);
    }

    #[test]
    fn soldiers_are_not_mixed_up_after_an_older_save() {
        let men = |n| [n, 0, 0, 0, 0, 0];
        let attack = |n| Deed::Attack { units: men(n), tech: 0, after: 0 };
        let mut us = Peer::default();
        us.dispatch(men(1), attack(1));
        us.mail.restored();
        // Two armies set out after that save; it is lost, and then a third one goes.
        us.dispatch(men(4), attack(4));
        let letter = |taken| Letter { yours: 1, mine: 2, taken, kept: 0, base: 0, first: 1, deeds: Vec::new() };
        us.read(letter(3));
        assert_eq!(us.turned_away(1), Some(men(1)));
        assert_eq!(us.turned_away(2), None);
        assert_eq!(us.turned_away(4), Some(men(4)));
        assert_eq!(us.mail.write(1, 2).deeds, [attack(4)]);
        us.read(letter(4));
        assert_eq!(us.mail.last, 4, "only the first letter can tell of an older save");
    }

    #[test]
    fn soldiers_who_cross_the_news_of_a_battle_come_home_once() {
        let men = |n| [n, 0, 0, 0, 0, 0];
        let mut us = Peer::default();
        us.dispatch(men(10), Deed::Attack { units: men(10), tech: 0, after: 0 });
        us.dispatch(men(5), Deed::Attack { units: men(5), tech: 0, after: 0 });
        // Their side: the first army fought and the report is written before the second one comes.
        let mut them = Peer::default();
        assert!(them.welcome(0));
        them.account(Deed::Report { lost: true, survivors: men(0), loot: Vec::new(), upto: 1 });
        assert!(!them.welcome(0), "the second army set out before it could know");
        assert_eq!(us.settle(1), (Some(men(10)), men(5)), "so it turns round here");
        assert_eq!(us.turned_away(2), None, "and not a second time when their answer comes");
        assert!(them.welcome(1), "the next one knows");
        assert_eq!(us.settle(9), (None, men(0)));
    }

    #[test]
    fn an_offer_does_not_stand_for_ever() {
        let mut us = Peer::default();
        us.offer(1, 30, 100);
        us.offer(1, 60, 110);
        us.offer(0, 30, 110);
        assert!(!us.answered(1, 90, 120), "never offered");
        assert!(us.answered(1, 60, 120));
        assert!(!us.answered(1, 30, 120), "the newer offer took its place");
        assert!(!us.answered(0, 30, 111 + OFFER_LASTS), "too late");
        assert!(us.offered.is_empty());
    }

    #[test]
    fn an_army_that_nobody_waits_for_is_taken_back() {
        let men = |n| [n, 0, 0, 0, 0, 0];
        let mut us = Peer::default();
        us.dispatch(men(3), Deed::Attack { units: men(3), tech: 0, after: 0 });
        assert_eq!(us.give_up(), men(3));
        us.mail.met = true;
        assert_eq!(us.mail.write(2, 1).deeds, [Deed::Nothing], "they never heard of it");
        us.dispatch(men(3), Deed::Attack { units: men(3), tech: 0, after: 0 });
        us.mail.theirs = 2;
        us.give_up();
        assert_eq!(us.mail.write(2, 1).deeds, [Deed::Gone]);
        assert!(us.out.is_empty());
    }

    #[test]
    fn a_village_survives_the_post_and_junk_does_not() {
        let village = noise(300_000);
        let pieces = pack(VILLAGE, 7, 42, &village);
        assert!(pieces.len() > 1 && pieces.iter().all(|piece| Parcel::is_piece(piece, VILLAGE)));
        let mut parcel = Parcel::new(VILLAGE);
        let mut whole = None;
        for piece in pieces.iter().rev() {
            assert!(whole.is_none());
            whole = parcel.add(piece);
        }
        assert_eq!(whole, Some((42, village)));
        assert!(pieces.iter().all(|piece| parcel.add(piece).is_none()), "not twice");
        assert!(parcel.add(&pack(VILLAGE, 6, 42, b"an older one")[0]).is_none());
        assert!(parcel.add(&pieces[0][..9]).is_none());
        assert!(parcel.add(&pack(CHANGES, 8, 42, b"another kind")[0]).is_none());
        let mut torn = pack(VILLAGE, 8, 42, b"small").remove(0);
        torn.truncate(HEAD + 3);
        assert!(parcel.add(&torn).is_none());
        // a tiny message must not unpack into something that fills the memory
        let bomb = pack(VILLAGE, 9, 42, &vec![0; LARGEST as usize + 1]);
        assert_eq!(bomb.len(), 1);
        assert!(parcel.add(&bomb[0]).is_none());
    }

    #[test]
    fn everybody_in_a_room_gets_a_site_of_their_own() {
        let sites: Vec<(i32, i32)> = crate::campaign::sorted_sites(crate::DEFAULT_SEED)
            .into_iter()
            .map(|(x, z)| (x.round() as i32, z.round() as i32))
            .collect();
        let mut taken = vec![(0, 0)];
        while let Some(site) = seat(&sites, &taken) {
            let gap = taken.iter().map(|t| ((t.0 - site.0) as f32).hypot((t.1 - site.1) as f32)).fold(f32::MAX, f32::min);
            assert!(gap >= if taken.len() < 5 { 500.0 } else { 150.0 }, "{site:?} after {taken:?}");
            taken.push(site);
        }
        assert_eq!(taken.len(), sites.len());
    }
}
