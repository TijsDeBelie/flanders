//! The other players of a room as neighbours: visiting them, trade, treaties, help and war.
//!
//! Each of them is a neighbour whose village is a copy of the real one (see peers.rs for how it gets here and
//! how deeds travel). What the player sends them goes through the same embassy, caravans and marches as to a
//! computer lord; only the answer comes from a person.

use std::{collections::BTreeSet, sync::Mutex};

use serde::{Deserialize, Serialize};

use super::{land::forget_old_claims, *};
use crate::peers::{Ask, Deed, Hello, LEAD, Letter, Matter, PATIENCE, Peer, Units, sum};

const ROOM_MAGIC: &[u8; 8] = b"FLROOM01";
/// More players than this have no place on the map.
const MOST: usize = 9;
/// Villages closer than this stand on the same ground.
const SAME_GROUND: f32 = 150.0;
/// How long soldiers wait for a player who left.
const WAIT: u64 = game_core::DAY;

/// Who gives the orders in a neighbour's village.
pub(crate) enum Lord {
    Computer(Ai),
    Player(Box<Them>),
}

/// Another player.
#[derive(Default)]
pub(crate) struct Them {
    pub peer: Peer,
}

/// What the player's own village needs in a room.
#[derive(Serialize, Deserialize, Clone, Default)]
pub(crate) struct Room {
    /// Which village of ours this is: one that starts again is another one, and the others are told so.
    pub life: u64,
    pub asks: Vec<Ask>,
    asked: u32,
    /// Since when our own village has looked lost, and whether its land went to whoever brought it down.
    #[serde(default)]
    pub(super) failing: Option<u64>,
    #[serde(default)]
    pub(super) beaten: bool,
}

/// What is saved of a room, before the villages themselves.
#[derive(Serialize, Deserialize)]
struct Saved {
    tick: u64,
    room: Room,
    players: Vec<SavedPlayer>,
    /// Army, neighbour, and what it goes there for.
    marches: Vec<(u32, usize, i32)>,
    marching: Vec<u32>,
}

#[derive(Serialize, Deserialize)]
struct SavedPlayer {
    name: String,
    peer: Peer,
}

fn random() -> u64 {
    use ring::rand::SecureRandom;
    let mut bytes = [0; 8];
    if ring::rand::SystemRandom::new().fill(&mut bytes).is_err() {
        bevy::log::warn!("No random numbers for the village's name");
    }
    u64::from_le_bytes(bytes).max(1)
}

/// The names of players live as long as the game: there are few of them.
fn keep(name: &str) -> &'static str {
    static NAMES: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let Ok(mut names) = NAMES.lock() else { return "A lord" };
    if let Some(kept) = names.get(name) {
        return kept;
    }
    if names.len() > 500 {
        return "A lord";
    }
    let kept: &'static str = Box::leak(name.to_owned().into_boxed_str());
    names.insert(kept);
    kept
}

fn units(sent: &[u32]) -> Units {
    std::array::from_fn(|kind| sent.get(kind).copied().unwrap_or(0))
}

fn any(units: &Units) -> bool {
    units.iter().any(|&n| n > 0)
}

fn treaty_name(kind: u8) -> &'static str {
    match i32::from(kind) {
        JK_ALLIANCE => "an alliance",
        JK_PEACE => "peace",
        _ => "a trade pact",
    }
}

/// Whether this village has more than any real one: drawing it would choke our game.
fn out_of_proportion(world: &World) -> bool {
    let field = world.det_flat();
    let soldiers: f32 = field.chunks_exact(17).map(|army| army[3..8].iter().sum::<f32>() + army[16]).sum();
    let fighters = world.battle_units_flat().len() / 14;
    let paths: usize = field.chunks_exact(17).take(200).map(|army| world.det_path(army[0] as u32).len() / 3).sum();
    field.len() / 17 > 200
        || soldiers > 5000.0
        || fighters > 10_000
        || paths > 100_000
        // (the lines they march in, and each soldier's way to his place in them)
        || world.det_groups_flat().len() / 8 > 2000
        || world.det_files_flat().len() > 200_000
        || world.det_approaches_flat().len() > 400_000
        || world.building_count() > 5000
        || world.journeys_flat().len() / 7 > 500
        || world.ruins_flat().len() / 6 > 5000
        || world.bridges_flat().len() > 10_000
}

fn villeins(n: u32) -> String {
    format!("{n} runaway villein{}", if n == 1 { "" } else { "s" })
}

impl Rival {
    pub(crate) fn is_player(&self) -> bool {
        matches!(self.lord, Lord::Player(_))
    }

    /// Whether this is another player who is not in the room now.
    pub(crate) fn is_away(&self) -> bool {
        matches!(&self.lord, Lord::Player(them) if !them.peer.here)
    }

    /// Who this player is on the network.
    pub(crate) fn peer(&self) -> Option<&Peer> {
        match &self.lord {
            Lord::Player(them) => Some(&them.peer),
            Lord::Computer(_) => None,
        }
    }

    pub(super) fn peer_mut(&mut self) -> Option<&mut Peer> {
        match &mut self.lord {
            Lord::Player(them) => Some(&mut them.peer),
            Lord::Computer(_) => None,
        }
    }

    /// Lets time pass in the copy of a player's village, until it is about where they said they are.
    pub(super) fn follow(&mut self) {
        let Lord::Player(them) = &self.lord else { return };
        if them.peer.here && them.peer.running && self.world.tick() < them.peer.tick.saturating_add(LEAD) {
            self.world.step();
            self.world.take_events();
        }
    }
}

impl Them {
    /// Our army stands before their walls.
    pub(super) fn attack(&mut self, sent: &[u32], tech: u16, now: u64) {
        let units = units(sent);
        self.peer.struck = Some(now);
        self.peer.dispatch(units, Deed::Attack { units, tech, after: self.peer.mail.taken() });
    }

    /// Our soldiers come to help.
    pub(super) fn help(&mut self, sent: &[u32], summons: i32) {
        let units = units(sent);
        self.peer.dispatch(units, Deed::Aid { units, summons, after: self.peer.mail.taken() });
    }

    /// Their attack on us is over.
    pub(super) fn report(&mut self, lost: bool, survivors: &[u32], loot: &[i32]) {
        if self.peer.stray {
            return;
        }
        let upto = self.peer.mail.taken();
        self.peer.account(Deed::Report { lost, survivors: units(survivors), loot: loot.to_vec(), upto });
    }

    /// Lets their soldiers who stand here to help go home, but not in the middle of a fight. Whether any did.
    fn part(&mut self, player: &mut World, tag: i32) -> bool {
        if !self.peer.hosting || player.battle_active() {
            return false;
        }
        let back = units(&player.release_guests(tag));
        (self.peer.hosting, self.peer.recall) = (false, false);
        if !self.peer.stray {
            let upto = self.peer.mail.taken();
            self.peer.account(Deed::Home { units: back, upto });
        }
        any(&back)
    }

    /// Nobody waits any more for what is here of theirs.
    fn disown(&mut self, player: &mut World, tag: i32) {
        self.peer.stray = true;
        self.part(player, tag);
        self.peer.recall = self.peer.hosting;
        self.peer.stray = self.peer.hosting || player.battle_active() && player.battle_tag() == tag;
    }
}

impl Campaign {
    /// The neighbours of a village in a room: nobody until the others come. `me` is the player's id on the network.
    pub(crate) fn of_room(seed: u64, player: &World, world_name: &str, me: &str) -> Self {
        let my_tag = tag_of(me);
        Self {
            rivals: Vec::new(),
            my_tag,
            frame: 0,
            report_seq: Some(player.last_report().first().copied().unwrap_or(-1)),
            marches: Vec::new(),
            royal: crate::royal_siege::RoyalSiege::new(seed, player, my_tag),
            holy: World::holy_city(seed),
            harbour: World::harbour_city(seed),
            den: World::thieves_den(seed),
            fort: World::mercenary_fort(seed),
            seed,
            world_name: world_name.into(),
            room: Some(Room { life: random(), ..Default::default() }),
            layouts: Vec::new(),
            founded: 0,
            graves: Vec::new(),
            pace: Default::default(),
            won: Vec::new(),
            seen_coming: Vec::new(),
            signs: Vec::new(),
        }
    }

    pub(crate) fn room(&self) -> Option<&Room> {
        self.room.as_ref()
    }

    pub(crate) fn my_tag(&self) -> i32 {
        self.my_tag
    }

    fn index_of(&self, from: &str) -> Option<usize> {
        self.rivals.iter().position(|rival| rival.peer().is_some_and(|peer| peer.id == from))
    }

    /// A player's name as it is shown: with where they live when somebody else here has the same one.
    fn call(&self, name: &str, origin: (f32, f32), player: &World, index: Option<usize>) -> &'static str {
        let home = (player.origin_x() as f32, player.origin_y() as f32);
        let twin = self.rivals.iter().enumerate().any(|(i, rival)| Some(i) != index && rival.name == name);
        if twin { keep(&format!("{name} ({})", direction(home, origin))) } else { keep(name) }
    }

    /// Another player says who they are and how they fare (`hello` was found to be of this game and land).
    pub(crate) fn greeted(&mut self, player: &mut World, from: &str, hello: &Hello, say: Say) {
        let Some(index) = self.index_of(from) else { return };
        let origin = self.rivals[index].origin();
        // (a name that only got a place added to it is still the same)
        let known = self.rivals[index].name;
        if known != hello.name && !known.starts_with(&format!("{} (", hello.name)) {
            self.rivals[index].name = self.call(&hello.name, origin, player, Some(index));
        }
        let rival = &mut self.rivals[index];
        let (name, tag) = (rival.name, rival.tag);
        let Lord::Player(them) = &mut rival.lord else { return };
        if !them.peer.here {
            say(format!("{name} is here."), Tone::Info);
        }
        (them.peer.here, them.peer.gone) = (true, None);
        (them.peer.tick, them.peer.running) = (hello.tick, hello.running);
        if them.peer.life == hello.life {
            return;
        }
        // Another village than the one we knew: what was between us and that one is over.
        for kind in 0..3 {
            player.treaty_end(tag, kind);
        }
        let ours = sum(them.peer.out.drain(..).map(|sent| sent.units).collect::<Vec<_>>().iter());
        player.return_refused_army_from(tag, &ours);
        for (res, amount) in std::mem::take(&mut them.peer.owed) {
            player.caravan_returned(res, amount, tag);
        }
        them.disown(player, tag);
        them.peer = Peer {
            id: std::mem::take(&mut them.peer.id),
            life: hello.life,
            epoch: them.peer.epoch + 1,
            hosting: them.peer.hosting,
            recall: them.peer.recall,
            stray: them.peer.stray,
            here: true,
            tick: hello.tick,
            running: hello.running,
            ..Default::default()
        };
        player.homage_epoch(tag, them.peer.epoch);
        if let Some(room) = &mut self.room {
            room.asks.retain(|ask| ask.from != from);
        }
        say(format!("{name} started again with a new village. What you had agreed is over."), Tone::Info);
    }

    /// This player has not been heard for a while, or left.
    pub(crate) fn left(&mut self, player: &World, from: &str, say: Say) {
        let Some(index) = self.index_of(from) else { return };
        let name = self.rivals[index].name;
        let Some(peer) = self.rivals[index].peer_mut().filter(|peer| peer.here) else { return };
        (peer.here, peer.running) = (false, false);
        peer.gone = Some(player.tick());
        peer.hold_back();
        say(
            format!("{name} has left. Their village waits for them: nobody can trade with it or attack it meanwhile."),
            Tone::Info,
        );
    }

    /// A player's village as it is now. Says why it cannot stand on this land, if so.
    pub(crate) fn village_came(
        &mut self,
        player: &mut World,
        from: &str,
        hello: &Hello,
        mut world: World,
        say: Say,
    ) -> Result<(), &'static str> {
        let origin = (world.origin_x() as f32, world.origin_y() as f32);
        if world.map_seed() != self.seed || !world.royal_status().is_empty() {
            return Err("another world");
        }
        if out_of_proportion(&world) {
            return Err("their village is too large to be real");
        }
        world.take_events();
        let mine = self.my_tag;
        let index = match self.index_of(from) {
            Some(index) => {
                let rival = &mut self.rivals[index];
                let Some(peer) = rival.peer().filter(|peer| peer.life == hello.life) else { return Ok(()) };
                if rival.origin() != origin {
                    return Err("not where their village was");
                }
                Self::hear_bids(player, &world, rival.tag, mine);
                Self::hear_of_captains(player, &world, rival.tag, mine);
                // The clock in our copy may be a little ahead: it does not go back for the eye.
                let goal = rival.world.tick().min(peer.tick.saturating_add(LEAD));
                for _ in 0..goal.saturating_sub(world.tick()).min(2 * LEAD) {
                    world.step();
                    world.take_events();
                }
                let had = rival.world.shires_held().iter().map(|held| held.shire).collect();
                if let Some(peer) = rival.peer_mut() {
                    peer.had = had;
                    forget_old_claims(&mut world, &peer.lost);
                }
                rival.world = world.into();
                index
            }
            None => {
                let home = (player.origin_x() as f32, player.origin_y() as f32);
                let gap = |other: (f32, f32)| (other.0 - origin.0).hypot(other.1 - origin.1);
                let tag = tag_of(from);
                if self.rivals.iter().map(Rival::origin).chain([home]).any(|other| gap(other) < SAME_GROUND) {
                    return Err("their village stands on the same ground as another one");
                }
                if self.rivals.len() >= MOST || tag == mine || self.rivals.iter().any(|rival| rival.tag == tag) {
                    return Err("there is no place left on this land");
                }
                let name = self.call(&hello.name, origin, player, None);
                let peer = Peer {
                    id: from.into(),
                    life: hello.life,
                    epoch: 1,
                    here: true,
                    tick: hello.tick,
                    running: hello.running,
                    ..Default::default()
                };
                self.rivals.push(Rival {
                    name,
                    key: from.into(),
                    tag,
                    world: world.into(),
                    lord: Lord::Player(Box::new(Them { peer })),
                    report_seq: -1,
                    number: self.rivals.len(),
                    born: 0,
                    failing: None,
                    fallen: None,
                    tower: None,
                });
                self.founded = self.rivals.len();
                // (what an older save of ours still has with them is not theirs any more)
                for kind in 0..3 {
                    player.treaty_end(tag, kind);
                }
                player.release_guests(tag);
                player.return_refused_army_from(tag, &[u32::MAX; 6]);
                self.link(player);
                player.homage_epoch(tag, 1);
                say(
                    format!("{name}'s village lies to the {}. You can visit, trade, make treaties and go to war.", direction(home, origin)),
                    Tone::Good,
                );
                self.rivals.len() - 1
            }
        };
        let rival = &mut self.rivals[index];
        if read_letters(player, &rival.world, rival.tag, mine, rival.name, say)
            && let Some(peer) = rival.peer_mut()
        {
            // (nobody can say yes any more to what we offered before)
            peer.offered.clear();
        }
        Ok(())
    }

    /// What we have to tell the others, each in a letter; `all`: also those for whom there is nothing new.
    pub(crate) fn letters(&mut self, all: bool) -> Vec<(String, Letter)> {
        let Some(life) = self.room.as_ref().map(|room| room.life) else { return Vec::new() };
        let peers = self.rivals.iter_mut().filter_map(Rival::peer_mut);
        peers
            .filter(|peer| peer.here && (all || peer.mail.has_news()))
            .map(|peer| (peer.id.clone(), peer.mail.write(peer.life, life)))
            .collect()
    }

    /// A letter from another player: whatever is new in it happens here.
    pub(crate) fn letter_came(&mut self, player: &mut World, from: &str, letter: Letter, say: Say) {
        let Some(life) = self.room.as_ref().map(|room| room.life) else { return };
        let Some(index) = self.index_of(from) else { return };
        let Some(peer) = self.rivals[index].peer_mut() else { return };
        // (a letter to or from a village that is no more)
        if letter.yours != life || letter.mine != peer.life {
            return;
        }
        for (number, deed) in peer.read(letter) {
            self.happen(player, index, number, deed, say);
        }
    }

    fn happen(&mut self, player: &mut World, index: usize, number: u32, deed: Deed, say: Say) {
        let distance = self.road_to(player, index);
        let rival = &mut self.rivals[index];
        let (name, tag) = (rival.name, rival.tag);
        let Lord::Player(them) = &mut rival.lord else { return };
        let peer = &mut them.peer;
        let now = player.tick();
        match deed {
            Deed::Nothing => {}
            Deed::Goods { res, amount } => {
                let paid = if usize::from(res & 63) < RESOURCES { player.receive_goods_from(res, amount, tag) } else { -1 };
                peer.mail.send(if paid < 0 {
                    Deed::TurnedBack { res, amount }
                } else {
                    Deed::Paid { res, amount, gold: paid }
                });
                goods_came(name, res, amount, paid, say);
            }
            Deed::Paid { res, amount, gold } => {
                peer.owed.retain(once((res, amount)));
                goods_paid(player, name, tag, res, amount, gold, say);
            }
            Deed::TurnedBack { res, amount } => {
                peer.owed.retain(once((res, amount)));
                goods_refused(player, name, tag, res, amount, say);
            }
            Deed::Offer { kind, days } => {
                let known = kind <= 2 && (1..=120).contains(&days);
                if !known || i32::from(kind) == JK_ALLIANCE && !player.treaty_acceptable(tag, kind) {
                    peer.mail.send(Deed::Answer { kind, days, yes: false });
                    if known {
                        say(
                            format!("{name} offers {}, but your people do not trust them enough yet: it takes a trade pact and warm relations. Refused.", treaty_name(kind)),
                            Tone::Info,
                        );
                    }
                    return;
                }
                let from = peer.id.clone();
                self.ask(from, Matter::Offer { kind, days }, now);
            }
            Deed::Answer { kind, days, yes } => {
                if !peer.answered(kind, days, now) {
                    // We did not offer this, or too long ago (or our game went back to a save from before we did).
                    if yes && !player.has_treaty(tag, kind) {
                        peer.mail.send(Deed::Broken { kind });
                    }
                    return;
                }
                let what = treaty_name(kind);
                if !yes {
                    say(format!("{name} turned down your offer of {what}."), Tone::Info);
                } else if player.treaty_set(tag, kind, days.max(0) as u32) {
                    say(format!("{name} accepts: you have {what} for {days} days."), Tone::Good);
                } else {
                    peer.mail.send(Deed::Broken { kind });
                    say(format!("{name} accepts, but your people no longer want {what} with them."), Tone::Bad);
                }
            }
            Deed::Broken { kind } => {
                player.treaty_end(tag, kind);
                say(format!("{name} could not keep to {} with you after all.", treaty_name(kind)), Tone::Bad);
            }
            Deed::Envoy => {
                player.hear(JK_ENVOY as u8, tag, false);
                say(arrived_text(JK_ENVOY, name), Tone::Good);
            }
            Deed::Treachery => {
                player.hear(HEAR_TREACHERY, tag, false);
                say(format!("{name} made war on another village without defying it first. Nobody will forget it."), Tone::Bad);
            }
            Deed::Attack { units, tech, after } => {
                if !peer.welcome(after) {
                    return;
                }
                if peer.hosting || peer.stray || !any(&units) || !self.raid(index, player, units, tech, say) {
                    self.refuse(index, number);
                }
            }
            Deed::Retreat => {
                if !peer.stray && player.battle_active() && player.battle_tag() == tag && player.battle_retreat(tag) {
                    say(format!("{name} sounds the retreat!"), Tone::Good);
                }
            }
            Deed::Report { lost, survivors, loot, upto } => {
                let (there, coming) = peer.settle(upto);
                if there.is_some() && loot.len() == RESOURCES + 1 {
                    player.return_army_from(tag, &sum([survivors, coming].iter()), &loot);
                    attack_over(name, lost, loot[8], say);
                } else {
                    player.return_refused_army_from(tag, &coming);
                }
            }
            Deed::Aid { units, summons, after } => {
                if !peer.welcome(after) {
                    return;
                }
                let fighting_us = player.battle_active() && player.battle_tag() == tag;
                let hosted = !peer.stray
                    && !fighting_us
                    && if summons == 0 {
                        player.host_guests(tag, &units)
                    } else {
                        player.host_service_guests(tag, summons, &units)
                    };
                if !hosted {
                    return self.refuse(index, number);
                }
                peer.hosting = true;
                peer.mail.send(Deed::Hosted);
                say(format!("{name} sends {} soldiers to stand with you.", units.iter().sum::<u32>()), Tone::Good);
            }
            Deed::Hosted => {
                player.homage_send(tag, 20, 0, distance);
                say(format!("Your soldiers stand with the defenders of {name}."), Tone::Good);
            }
            Deed::Refused { of } => {
                if let Some(units) = peer.turned_away(of) {
                    player.return_refused_army_from(tag, &units);
                    if let Some(kit) = peer.kit(of) {
                        player.kit_back(kit);
                    }
                    say(format!("{name}'s village cannot be entered just now. Your soldiers come home."), Tone::Info);
                }
            }
            Deed::Recall => peer.recall = peer.hosting,
            Deed::Home { units, upto } => {
                let (there, coming) = peer.settle(upto);
                if there.is_some() {
                    // (whoever does not come back has fallen there)
                    player.return_army_from(tag, &sum([units, coming].iter()), &[]);
                    let left = units.iter().fold(0u32, |sum, n| sum.saturating_add(*n));
                    say(
                        match left {
                            0 => format!("None of the soldiers you sent to {name} is left."),
                            1 => format!("1 soldier comes home from {name}."),
                            _ => format!("{left} soldiers come home from {name}."),
                        },
                        if left == 0 { Tone::Bad } else { Tone::Info },
                    );
                } else {
                    player.return_refused_army_from(tag, &coming);
                }
            }
            Deed::Gone => them.disown(player, tag),
            Deed::Runaways { n } => {
                if player.manor_harbour(tag, n) == 0 {
                    say(format!("{} of {name} found freedom in your town.", villeins(n)), Tone::Info);
                }
            }
            Deed::Demand { n } => {
                let held = player.manor_harboured(tag).saturating_sub(player.manor_gave_back(tag)).min(n);
                if held == 0 {
                    peer.mail.send(Deed::Kept { n: 0 });
                } else {
                    let from = peer.id.clone();
                    self.ask(from, Matter::Reclaim { n: held }, now);
                }
            }
            Deed::GaveBack { n } => {
                if player.manor_got_back(tag, n) == 0 {
                    say(format!("{name} sends {} home.", villeins(n)), Tone::Good);
                }
            }
            Deed::Storm { shire, men } => self.stormed(player, index, shire, men, say),
            Deed::Driven { shire, fallen, at } => self.took(player, index, shire, fallen, at, say),
            Deed::Withstood { shire, need } => self.withstood(player, index, shire, need, say),
            Deed::Beaten { shires, at } => self.inherits(player, index, &shires, at, say),
            Deed::Wrath { power } => self.wrath_came(player, index, power),
            Deed::Struck { power, how } => self.wrath_went(index, power, how, say),
            Deed::Thief { job } => self.thief_came(player, index, job),
            Deed::Robbed { job, how, res, amount } => self.thief_went(player, index, job, game_core::crime::Loot { how, res, amount }, say),
            Deed::Kept { n: 0 } => say(format!("Your runaway villeins are no longer in {name}."), Tone::Info),
            Deed::Kept { .. } => say(
                format!("{name} keeps your runaway villeins and sends your bailiff home empty-handed."),
                Tone::Bad,
            ),
        }
    }

    fn refuse(&mut self, index: usize, of: u32) {
        if let Some(peer) = self.rivals[index].peer_mut() {
            peer.mail.send(Deed::Refused { of });
        }
    }

    fn ask(&mut self, from: String, matter: Matter, now: u64) {
        let Some(room) = &mut self.room else { return };
        // (a newer offer of the same thing takes the place of the old one)
        let same = |a: &Matter| match (a, &matter) {
            (Matter::Offer { kind: a, .. }, Matter::Offer { kind: b, .. }) => a == b,
            (Matter::Reclaim { .. }, Matter::Reclaim { .. }) => true,
            _ => false,
        };
        room.asks.retain(|ask| ask.from != from || !same(&ask.matter));
        room.asked += 1;
        room.asks.push(Ask { number: room.asked, from, matter, until: now + PATIENCE });
    }

    /// The oldest question that waits for the player: its number, the title and the text.
    pub(crate) fn question(&self) -> Option<(u32, String, String)> {
        let ask = self.room.as_ref()?.asks.first()?;
        let name = self.rivals[self.index_of(&ask.from)?].name;
        let (title, text) = match ask.matter {
            Matter::Offer { kind, days } => (
                format!("{name} offers {}", treaty_name(kind)),
                match i32::from(kind) {
                    JK_ALLIANCE => format!("For {days} days your soldiers may stand in each other's villages, and neither of you can attack the other."),
                    JK_PEACE => format!("For {days} days neither of you can attack the other."),
                    _ => format!("For {days} days you get better prices from each other."),
                },
            ),
            Matter::Reclaim { n } => (
                format!("The bailiff of {name} is here"),
                format!("He demands {} back who found freedom in your town. If you keep them, {name} will hold it against you.", villeins(n)),
            ),
        };
        Some((ask.number, title, text))
    }

    /// The tick at which that question is a no.
    pub(crate) fn question_until(&self) -> Option<u64> {
        Some(self.room.as_ref()?.asks.first()?.until)
    }

    /// The player's answer to question `number`.
    pub(crate) fn answer(&mut self, player: &mut World, number: u32, yes: bool, say: Say) {
        let Some(room) = &mut self.room else { return };
        let Some(at) = room.asks.iter().position(|ask| ask.number == number) else { return };
        let ask = room.asks.remove(at);
        let Some(index) = self.index_of(&ask.from) else { return };
        let (name, tag) = (self.rivals[index].name, self.rivals[index].tag);
        let Some(peer) = self.rivals[index].peer_mut() else { return };
        match ask.matter {
            Matter::Offer { kind, days } => {
                let yes = yes && player.treaty_set(tag, kind, days as u32);
                peer.mail.send(Deed::Answer { kind, days, yes });
                let what = treaty_name(kind);
                say(
                    if yes {
                        format!("You have {what} with {name} for {days} days.")
                    } else {
                        format!("You turned down {name}'s offer of {what}.")
                    },
                    if yes { Tone::Good } else { Tone::Info },
                );
            }
            Matter::Reclaim { n } => {
                if yes && player.manor_give_back(tag, n) == 0 {
                    peer.mail.send(Deed::GaveBack { n });
                    say(format!("You send {} back to {name}.", villeins(n)), Tone::Info);
                } else {
                    player.manor_keep(tag, n);
                    peer.mail.send(Deed::Kept { n });
                    say(format!("You keep the runaway villeins of {name}."), Tone::Info);
                }
            }
        }
    }

    /// What a computer lord in a room says to whoever asks it something (see together/computers.rs).
    pub(crate) fn decide(&mut self, village: &mut World, say: Say) {
        let asks = self.room.as_ref().map(|room| room.asks.clone()).unwrap_or_default();
        for ask in asks {
            let Some(index) = self.index_of(&ask.from) else { continue };
            let rival = &self.rivals[index];
            let yes = match ask.matter {
                Matter::Offer { kind, .. } => village.treaty_acceptable_with(rival.tag, kind, rival.world.honour()),
                Matter::Reclaim { .. } => village.manor_would_return(rival.tag),
            };
            self.answer(village, ask.number, yes, say);
        }
        for index in 0..self.rivals.len() {
            let rival = &self.rivals[index];
            let (tag, distance) = (rival.tag, self.road_to(village, index));
            let liked = village.relation_with_honour(tag, rival.world.honour()) >= 0;
            let sworn_to_us = rival.world.liege_tag() == self.my_tag;
            for row in village.homage_inbox().chunks_exact(4).filter(|row| row[0] == tag) {
                match row[1] {
                    // Somebody swears to it, or asks it to swear.
                    kind @ (1 | 2) if liked && (kind == 1 || !sworn_to_us) => {
                        village.homage_send(tag, kind as u8 + 2, row[2], distance);
                    }
                    // A summons to serve: it pays instead when it can.
                    5 => {
                        if !village.homage_send(tag, 6, 0, distance) {
                            village.homage_send(tag, 7, 0, distance);
                        }
                    }
                    9 => _ = village.homage_send(tag, 13, row[2], distance),
                    18 => _ = village.homage_send(tag, 19, 0, distance),
                    _ => {}
                }
            }
        }
    }

    /// Once a tick: soldiers who go home, and questions nobody answered.
    pub(super) fn attend(&mut self, player: &mut World, now: u64, say: Say) {
        if self.room.is_none() {
            return;
        }
        let armies = player.det_ally_flat();
        for rival in &mut self.rivals {
            let (name, tag) = (rival.name, rival.tag);
            let Lord::Player(them) = &mut rival.lord else { continue };
            them.peer.treaties =
                player.relations_flat().chunks_exact(4).find(|row| row[0] == tag).map_or(0, |row| row[3]);
            if (them.peer.recall || them.peer.hosting && !armies.contains(&tag)) && them.part(player, tag) {
                say(format!("{name}'s soldiers are on their way home."), Tone::Info);
            }
            if them.peer.stray && !them.peer.hosting && !(player.battle_active() && player.battle_tag() == tag) {
                them.peer.stray = false;
            }
            if !them.peer.here {
                let gone = *them.peer.gone.get_or_insert(now);
                if now.saturating_sub(gone) >= WAIT && !them.peer.out.is_empty() {
                    let back = them.peer.give_up();
                    player.return_refused_army_from(tag, &back);
                    say(format!("{name} has been away for a day. Your soldiers there come home."), Tone::Info);
                }
            }
        }
        let late: Vec<u32> = self
            .room
            .iter()
            .flat_map(|room| room.asks.iter().filter(|ask| ask.until <= now).map(|ask| ask.number))
            .collect();
        for number in late {
            self.answer(player, number, false, say);
        }
        self.look_out(player, say);
    }

    /// An envoy, offer or bailiff of ours reached another player.
    pub(super) fn errand_to_player(&mut self, index: usize, kind: i32, days: i32, player: &mut World, say: Say) {
        let rival = &mut self.rivals[index];
        let (name, tag) = (rival.name, rival.tag);
        let Some(peer) = rival.peer_mut() else { return };
        match kind {
            JK_TRADE | JK_PEACE | JK_ALLIANCE => {
                // Our own side took it for agreed when the envoys arrived.
                if peer.treaties & (1 << kind) == 0 {
                    player.treaty_end(tag, kind as u8);
                }
                peer.offer(kind as u8, days, player.tick());
                say(format!("{name} is thinking about it."), Tone::Info);
            }
            JK_ENVOY => peer.mail.send(Deed::Envoy),
            JK_RECLAIM => peer.mail.send(Deed::Demand { n: days.max(0) as u32 }),
            // (war, defiance and marriage go as letters in the village itself: `read_letters`)
            JK_WAR | JK_DEFY => peer.offered.clear(),
            _ => {}
        }
    }

    /// Goods of ours at another player's gate. False if `to` is no player, or one who is away.
    pub(super) fn goods_to_player(&mut self, to: i32, res: u8, amount: i32) -> bool {
        let rival = self.rivals.iter_mut().find(|rival| rival.tag == to);
        let Some(peer) = rival.and_then(Rival::peer_mut).filter(|peer| peer.here) else { return false };
        peer.owed.push((res, amount));
        peer.mail.send(Deed::Goods { res, amount });
        true
    }

    pub(super) fn part_with_players(&mut self, player: &mut World, index: usize) -> Result<String, String> {
        let rival = &mut self.rivals[index];
        let (name, tag) = (rival.name, rival.tag);
        let Lord::Player(them) = &mut rival.lord else { return Err(String::new()) };
        if them.peer.hosting && player.battle_active() {
            Err(format!("{name}'s soldiers are fighting: they can leave when it is over."))
        } else if them.part(player, tag) {
            Ok(format!("{name}'s soldiers are on their way home."))
        } else {
            Err(format!("{name} has no soldiers in your village."))
        }
    }

    pub(super) fn recall_from_player(&mut self, index: usize) -> Result<String, String> {
        let name = self.rivals[index].name;
        let Some(peer) = self.rivals[index].peer_mut() else { return Err(String::new()) };
        if !peer.out.iter().any(|sent| sent.aid) {
            return Err(format!("You have no soldiers at {name}."));
        }
        peer.mail.send(Deed::Recall);
        Ok(format!("A rider goes to {name} to call your soldiers home."))
    }

    /// Calls off the attack on this player.
    pub(crate) fn call_off(&mut self, index: usize) {
        if let Some(peer) = self.rivals[index].peer_mut() {
            peer.mail.send(Deed::Retreat);
        }
    }

    /// Whether another player's soldiers are fighting here: then time cannot stop.
    pub(crate) fn clash(&self, player: &World) -> bool {
        let tag = player.battle_tag();
        tag != 0
            && player.battle_active()
            && self.rivals.iter().any(|rival| rival.tag == tag && rival.is_player() && !rival.is_away())
    }

    /// The village began again, or an older one was brought back: nobody owes it anything, nor it them.
    pub(crate) fn new_life(&mut self, player: &mut World) {
        let mine = self.my_tag;
        let Some(room) = &mut self.room else { return };
        *room = Room { life: random(), ..Default::default() };
        self.marches.clear();
        for rival in &mut self.rivals {
            let tag = rival.tag;
            let Lord::Player(them) = &mut rival.lord else { continue };
            for kind in 0..3 {
                player.treaty_end(tag, kind);
            }
            player.release_guests(tag);
            player.return_refused_army_from(tag, &[u32::MAX; 6]);
            let old = std::mem::take(&mut them.peer);
            them.peer = Peer {
                id: old.id,
                life: old.life,
                epoch: old.epoch,
                gone: old.gone,
                here: old.here,
                tick: old.tick,
                running: old.running,
                ..Default::default()
            };
            player.homage_epoch(tag, old.epoch);
            // What they wrote to the village before is not for this one. (A letter of this kind says nothing
            // to somebody who has no bond with them; it only counts as the last one read.)
            if let Some(last) = rival.world.homage_letters(mine, 0).chunks_exact(3).map(|letter| letter[0]).max() {
                player.homage_receive(tag, last, 15, 0);
            }
        }
        self.link(player);
        self.report_seq = Some(player.last_report().first().copied().unwrap_or(-1));
    }

    /// A save of `tick` is being written ...
    pub(crate) fn saving(&mut self, tick: u64) {
        for peer in self.rivals.iter_mut().filter_map(Rival::peer_mut) {
            peer.mail.saving(tick);
        }
    }

    /// ... and is on the disk.
    pub(crate) fn saved(&mut self, tick: u64) {
        for peer in self.rivals.iter_mut().filter_map(Rival::peer_mut) {
            peer.mail.saved(tick);
        }
    }

    pub(super) fn room_snapshot(&self, room: &Room, tick: u64) -> Vec<u8> {
        let saved = Saved {
            tick,
            room: room.clone(),
            players: self
                .rivals
                .iter()
                .filter_map(|rival| Some(SavedPlayer { name: rival.name.into(), peer: rival.peer()?.clone() }))
                .collect(),
            marches: self.marches.iter().map(|m| (m.army, m.neighbour, m.purpose.record())).collect(),
            marching: self.royal.marching().to_vec(),
        };
        let mut bytes = ROOM_MAGIC.to_vec();
        let royal = if self.royal.pristine() { Vec::new() } else { self.royal.world.snapshot() };
        let villages = self.rivals.iter().map(|rival| rival.world.snapshot());
        let parts = [serde_json::to_vec(&saved).unwrap_or_default(), royal].into_iter().chain(villages);
        for part in parts {
            bytes.extend((part.len() as u32).to_le_bytes());
            bytes.extend(part);
        }
        bytes
    }

    /// Restores a room saved at `tick`. `None` for anything else.
    pub(super) fn restore_room(&mut self, bytes: &[u8], tick: u64) -> Option<()> {
        let mut rest = bytes.strip_prefix(ROOM_MAGIC)?;
        let mut part = || {
            let (len, after) = rest.split_at_checked(4)?;
            let (part, after) = after.split_at_checked(u32::from_le_bytes(len.try_into().ok()?) as usize)?;
            rest = after;
            Some(part)
        };
        let saved: Saved = serde_json::from_slice(part()?).ok()?;
        if saved.tick != tick {
            return None;
        }
        let royal = match part()? {
            [] => None,
            bytes => Some(game_core::world_restore(bytes).filter(|world| !world.royal_status().is_empty())?),
        };
        let mut rivals = Vec::new();
        for (number, SavedPlayer { name, mut peer }) in saved.players.into_iter().enumerate() {
            let world = game_core::world_restore(part()?).filter(|world| world.map_seed() == self.seed)?;
            peer.mail.restored();
            rivals.push(Rival {
                name: keep(&name),
                key: peer.id.clone(),
                tag: tag_of(&peer.id),
                world: world.into(),
                lord: Lord::Player(Box::new(Them { peer })),
                report_seq: -1,
                number,
                born: 0,
                failing: None,
                fallen: None,
                tower: None,
            });
        }
        if let Some(world) = royal {
            self.royal = crate::royal_siege::RoyalSiege::with_world(self.seed, world, self.my_tag);
        }
        self.royal.set_marching(saved.marching);
        self.marches = saved
            .marches
            .into_iter()
            .filter(|(_, neighbour, _)| *neighbour < rivals.len())
            .filter_map(|(army, neighbour, record)| {
                Some(NeighbourMarch { army, neighbour, purpose: MarchPurpose::of_record(record)? })
            })
            .collect();
        self.founded = rivals.len();
        (self.rivals, self.room) = (rivals, Some(saved.room));
        Some(())
    }
}

/// For `retain`: drops the first one like this.
fn once<T: PartialEq>(what: T) -> impl FnMut(&T) -> bool {
    let mut found = false;
    move |one| found || *one != what || std::mem::replace(&mut found, true)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const SEED: u64 = 1337;

    /// One player's game.
    pub(in crate::campaign) struct Side {
        pub id: &'static str,
        name: &'static str,
        pub world: World,
        pub campaign: Campaign,
        pub said: Vec<String>,
    }

    impl Side {
        fn new(id: &'static str, name: &'static str, site: (i32, i32)) -> Self {
            const EMBASSY: u8 = 49;
            let mut world = World::new(SEED, site.0, site.1);
            assert!(world.cheat(3, 0, 0));
            let mut around = (0..400).map(|n| (n as f32 * 0.7, 26.0 + n as f32 * 0.1));
            let built = around.any(|(turn, far)| {
                let at = (turn.cos() * far, turn.sin() * far);
                world.place(EMBASSY, at.0 as i32, at.1 as i32, 0) >= 0
            });
            assert!(built, "there is room for an embassy");
            assert!(world.cheat(3, 0, 0));
            let campaign = Campaign::of_room(SEED, &world, "1337-aa", id);
            Self { id, name, world, campaign, said: Vec::new() }
        }

        pub fn hello(&self) -> Hello {
            Hello {
                name: self.name.into(),
                life: self.campaign.room().unwrap().life,
                tick: self.world.tick(),
                running: true,
                ..Default::default()
            }
        }

        pub fn step(&mut self) {
            self.world.step();
            self.world.take_events();
            self.campaign.step(&mut self.world, &mut |text, _| self.said.push(text));
        }

        /// Everything `self` says to `other`, once.
        fn tell(&mut self, other: &mut Side, village: bool) {
            let hello = self.hello();
            let say = &mut |text, _| other.said.push(text);
            other.campaign.greeted(&mut other.world, self.id, &hello, say);
            if village {
                let world = game_core::world_restore(&self.world.snapshot()).expect("a village can always be read");
                other.campaign.village_came(&mut other.world, self.id, &hello, world, say).unwrap();
            }
            for (to, letter) in self.campaign.letters(true) {
                if to == other.id {
                    // (as it goes over the line)
                    let letter = serde_json::from_slice(&serde_json::to_vec(&letter).unwrap()).unwrap();
                    other.campaign.letter_came(&mut other.world, self.id, letter, say);
                }
            }
        }

        pub fn heard(&self, what: &str) -> bool {
            self.said.iter().any(|text| text.contains(what))
        }

        pub fn tag(&self) -> i32 {
            self.campaign.my_tag()
        }

        /// Saves the game and starts it again from that save.
        pub fn restart(&mut self) {
            let tick = self.world.tick();
            self.campaign.saving(tick);
            let (world, rivals) = (self.world.snapshot(), self.campaign.snapshot(tick));
            self.campaign.saved(tick);
            self.world = game_core::world_restore(&world).unwrap();
            self.campaign = Campaign::of_room(SEED, &self.world, "1337-aa", self.id);
            self.campaign.restore(&rivals, tick).expect("the room is read again");
        }
    }

    pub(in crate::campaign) fn talk(a: &mut Side, b: &mut Side, village: bool) {
        a.tell(b, village);
        b.tell(a, village);
    }

    /// Lets both play until `done`, or fails after `most` ticks.
    pub(in crate::campaign) fn play(a: &mut Side, b: &mut Side, most: u32, what: &str, mut done: impl FnMut(&mut Side, &mut Side) -> bool) {
        for tick in 0..most {
            a.step();
            b.step();
            talk(a, b, tick % 10 == 0);
            if done(a, b) {
                return;
            }
        }
        panic!("never: {what}\n{}: {:#?}\n{}: {:#?}", a.name, a.said, b.name, b.said);
    }

    fn pair() -> (Side, Side) {
        let sites = crate::lobby::sites(SEED);
        let home = site_origin(sorted_sites(SEED)[0]);
        let other = crate::peers::seat(&sites, &[home]).unwrap();
        let (mut a, mut b) = (Side::new("ada", "Ada", home), Side::new("bob", "Bob", other));
        talk(&mut a, &mut b, true);
        talk(&mut a, &mut b, true);
        eprintln!("{:.0} m by road", a.campaign.road_to(&a.world, 0));
        assert!(a.heard("Bob's village lies to the") && b.heard("Ada's village lies to the"));
        (a, b)
    }

    const GOLD: usize = 8;

    /// Everybody under arms: in the barracks, in the field and abroad.
    fn soldiers(world: &World) -> u32 {
        let field: f32 = world.det_flat().chunks_exact(17).map(|army| army[3..8].iter().sum::<f32>()).sum();
        world.army().iter().chain(&world.away()).sum::<u32>() + field as u32
    }

    /// Two who are at war; the army of the first stands ready.
    pub(in crate::campaign) fn at_war(knights: i32) -> (Side, Side, u32) {
        let (mut a, mut b) = pair();
        for side in [&mut a, &mut b] {
            assert!(side.world.cheat(2, 2, knights) && side.world.cheat(2, 3, knights));
        }
        a.campaign.send(&mut a.world, 0, Errand::War).unwrap();
        play(&mut a, &mut b, 1600, "war", |a, b| {
            a.campaign.standing(&a.world, 0).at_war && b.campaign.standing(&b.world, 0).at_war
        });
        let army = a.world.det_form(&[0, 0, knights as u32, knights as u32, 0, 0]);
        assert!(army > 0);
        (a, b, army)
    }

    #[test]
    fn a_copy_of_a_village_looks_the_same_as_the_village() {
        let (mut a, mut b) = pair();
        play(&mut a, &mut b, 20, "a while", |a, _| a.world.tick() >= 11);
        let copy = &b.campaign.rivals[0].world;
        assert_eq!(copy.building_count(), a.world.building_count());
        assert_eq!(copy.map_version(), a.world.map_version());
        assert_eq!(copy.road_render_revision(), a.world.road_render_revision());
        assert!(copy.tick() >= a.world.tick() && copy.tick() <= a.world.tick() + LEAD);
    }

    #[test]
    fn a_caravan_is_paid_and_an_unknown_one_comes_home() {
        let (mut a, mut b) = pair();
        assert!(a.world.cheat(0, GOLD as i32, -1_000_000));
        let gold = b.world.stocks()[GOLD];
        a.campaign.send(&mut a.world, 0, Errand::Caravan { res: 0, amount: 50, gift: false }).unwrap();
        play(&mut a, &mut b, 1600, "a caravan that is paid", |a, _| a.world.stocks()[GOLD] > 0);
        assert!(b.world.stocks()[GOLD] < gold + 200, "Bob paid for it");
        assert!(a.campaign.rivals[0].peer().unwrap().owed.is_empty());
        assert!(a.said.iter().all(|text| !text.contains("came home")), "{:?}", a.said);
    }

    #[test]
    fn wrath_on_another_player_strikes_there_and_both_hear_of_it() {
        use game_core::{DAY, EV_FAITH, faith};
        let (mut a, mut b) = pair();
        let call = |a: &mut Side, b: &mut Side| {
            a.said.clear();
            a.campaign.strike(0, faith::P_LIGHTNING, &mut |_, _| panic!("nobody knows yet how it went"));
            talk(a, b, false);
            talk(a, b, false);
            a.said.concat()
        };
        assert_eq!(call(&mut a, &mut b), "Heaven spared Bob.", "a young village");
        while b.world.tick() < faith::YOUNG * DAY {
            b.world.step();
        }
        b.world.take_events();
        assert_eq!(call(&mut a, &mut b), "Lightning strikes the village of Bob.");
        assert_eq!(b.world.struck_by(), a.tag());
        let bolts = b.world.take_events().chunks(4).filter(|event| event[0] == EV_FAITH && event[1] == faith::FA_BOLT).count();
        assert!(bolts > 0, "it struck something");
        assert_eq!(call(&mut a, &mut b), "Heaven spared Bob.", "not twice in a row");
        assert!(b.world.struck_by() == a.tag() && a.world.struck_by() == 0);
    }

    #[test]
    fn a_treaty_is_asked_answered_and_kept_by_both() {
        let (mut a, mut b) = pair();
        let (ada, bob) = (a.tag(), b.tag());
        a.world.rel_add(bob, 60);
        b.world.rel_add(ada, 60);
        for yes in [false, true] {
            let sent = a.campaign.send(&mut a.world, 0, Errand::TradePact).unwrap();
            assert!(sent.contains("hours on the road"), "{sent}");
            play(&mut a, &mut b, 1600, "an offer", |_, b| b.campaign.question().is_some());
            let (number, title, _) = b.campaign.question().unwrap();
            assert_eq!(title, "Ada offers a trade pact");
            // (a question waits through a restart, and is asked once)
            b.restart();
            talk(&mut a, &mut b, false);
            assert_eq!(b.campaign.question().unwrap().0, number);
            b.campaign.answer(&mut b.world, number, yes, &mut |_, _| {});
            assert!(b.campaign.question().is_none());
            talk(&mut a, &mut b, false);
            talk(&mut a, &mut b, false);
            assert!(a.heard(if yes { "Bob accepts" } else { "Bob turned down" }), "{:?}", a.said);
            assert_eq!(a.campaign.standing(&a.world, 0).trade, yes);
            assert_eq!(b.campaign.standing(&b.world, 0).trade, yes);
        }
        assert!(a.world.relations_flat().contains(&bob) && b.world.relations_flat().contains(&ada));
        // Nobody answers: then it is a no.
        a.campaign.send(&mut a.world, 0, Errand::Peace).unwrap();
        play(&mut a, &mut b, 1600, "no answer", |a, _| a.heard("turned down your offer of peace"));
        assert!(b.campaign.question().is_none());
    }

    #[test]
    fn an_attack_is_fought_in_the_other_village_and_the_army_comes_home() {
        let (mut a, mut b, army) = at_war(30);
        let before = soldiers(&a.world);
        a.campaign.attack(&mut a.world, army, 0).unwrap();
        let ada = a.tag();
        play(&mut a, &mut b, 2400, "a battle", |_, b| b.world.battle_active() && b.world.battle_tag() == ada);
        assert!(b.campaign.clash(&b.world), "Bob cannot stop the clock now");
        assert!(!a.world.battle_active(), "Ada's own village is at peace");
        // (it goes on after Bob's game was closed and opened again)
        b.restart();
        talk(&mut a, &mut b, true);
        assert!(b.world.battle_active() && a.campaign.rivals[0].world.battle_active(), "Ada sees it too");
        play(&mut a, &mut b, 4000, "the end of it", |a, b| {
            !b.world.battle_active() && a.campaign.rivals[0].peer().unwrap().out.is_empty()
        });
        assert!(soldiers(&a.world) <= before);
        assert_eq!(a.world.away().iter().sum::<u32>(), 0, "nobody is left behind");
        assert!(!b.campaign.clash(&b.world));
        assert_eq!(b.campaign.rivals[0].peer().unwrap().out.len(), 0);
    }

    #[test]
    fn a_retreat_is_heard_and_brings_the_army_home() {
        let (mut a, mut b, army) = at_war(40);
        a.campaign.attack(&mut a.world, army, 0).unwrap();
        play(&mut a, &mut b, 2400, "a battle", |_, b| b.world.battle_active());
        a.campaign.call_off(0);
        play(&mut a, &mut b, 1500, "the way home", |a, _| a.campaign.rivals[0].peer().unwrap().out.is_empty());
        assert!(b.heard("sounds the retreat"));
        assert!(soldiers(&a.world) > 0, "some of them live");
    }

    #[test]
    fn friends_stand_with_each_other_until_they_are_called_home() {
        let (mut a, mut b) = pair();
        let (ada, bob) = (a.tag(), b.tag());
        assert!(a.world.cheat(2, 0, 12));
        for (world, other) in [(&mut a.world, bob), (&mut b.world, ada)] {
            world.rel_add(other, 70);
            assert!(world.treaty_set(other, 0, 60) && world.treaty_set(other, 2, 60));
        }
        let army = a.world.det_form(&[12, 0, 0, 0, 0, 0]);
        a.campaign.assist(&mut a.world, army, 0).unwrap();
        play(&mut a, &mut b, 2400, "help", |a, _| a.heard("stand with the defenders of Bob"));
        assert!(b.world.det_ally_flat().contains(&ada));
        a.restart();
        b.restart();
        talk(&mut a, &mut b, true);
        a.campaign.recall_aid(&mut a.world, 0).unwrap();
        play(&mut a, &mut b, 1600, "the way back", |a, _| a.heard("come home from Bob"));
        assert!(!b.world.det_ally_flat().contains(&ada));
        assert!(a.campaign.rivals[0].peer().unwrap().out.is_empty());
    }

    #[test]
    fn whoever_is_away_is_left_alone() {
        let (mut a, mut b, army) = at_war(20);
        let before = soldiers(&a.world);
        a.campaign.attack(&mut a.world, army, 0).unwrap();
        a.campaign.left(&a.world, "bob", &mut |_, _| {});
        assert!(a.campaign.send(&mut a.world, 0, Errand::Envoy).is_err());
        let there = a.campaign.rivals[0].world.tick();
        for _ in 0..1500 {
            a.step();
        }
        assert!(a.heard("is away. Your army halts"), "{:?}", a.said);
        assert_eq!(a.campaign.rivals[0].world.tick(), there, "time stands still there");
        assert_eq!(soldiers(&a.world), before);
        talk(&mut a, &mut b, true);
        assert!(!a.campaign.rivals[0].is_away() && a.heard("Bob is here"));
        // They fought when he left: after a day the soldiers come home by themselves.
        a.campaign.attack(&mut a.world, army, 0).unwrap();
        play(&mut a, &mut b, 2400, "a battle", |_, b| b.world.battle_active());
        a.campaign.left(&a.world, "bob", &mut |_, _| {});
        for _ in 0..game_core::DAY + 5 {
            a.step();
        }
        assert!(a.campaign.rivals[0].peer().unwrap().out.is_empty(), "{:?}", a.said);
        talk(&mut a, &mut b, true);
        talk(&mut a, &mut b, true);
        // What Bob has of them no longer counts for Ada.
        let home = soldiers(&a.world);
        b.world.battle_retreat(a.tag());
        play(&mut a, &mut b, 1500, "peace", |_, b| !b.world.battle_active());
        assert!(soldiers(&a.world) <= home + 1, "nobody comes home twice");
    }

    #[test]
    fn a_village_that_starts_again_owes_nobody() {
        let (mut a, mut b, army) = at_war(20);
        a.campaign.attack(&mut a.world, army, 0).unwrap();
        play(&mut a, &mut b, 2400, "a battle", |_, b| b.world.battle_active());
        let site = (b.world.origin_x(), b.world.origin_y());
        b.world = World::new(SEED, site.0, site.1);
        b.campaign.new_life(&mut b.world);
        talk(&mut a, &mut b, true);
        talk(&mut a, &mut b, true);
        assert!(a.heard("Bob started again with a new village"), "{:?}", a.said);
        assert!(a.campaign.rivals[0].peer().unwrap().out.is_empty());
        assert_eq!(a.campaign.rivals[0].world.building_count(), b.world.building_count());
        assert_eq!(a.campaign.rivals.len(), 1);
        // and the two get on as new neighbours
        a.campaign.send(&mut a.world, 0, Errand::Envoy).unwrap();
        play(&mut a, &mut b, 1600, "an envoy", |a, b| a.heard("gifts reached Bob") && b.heard("Ada"));
    }

    #[test]
    fn nobody_can_accept_what_was_not_offered() {
        let (mut a, mut b) = pair();
        let accept = |b: &mut Side, days| {
            b.campaign.rivals[0].peer_mut().unwrap().mail.send(Deed::Answer { kind: JK_TRADE as u8, days, yes: true });
        };
        let bob = a.campaign.rivals[0].tag;
        let pact = |a: &Side| a.world.has_treaty(bob, JK_TRADE as u8);
        accept(&mut b, 120);
        for _ in 0..3 {
            talk(&mut a, &mut b, false);
        }
        assert!(!pact(&a) && !a.heard("Bob accepts"), "{:?}", a.said);
        // And not for longer than it was offered.
        a.campaign.rivals[0].peer_mut().unwrap().offer(JK_TRADE as u8, 30, 0);
        accept(&mut b, 120);
        talk(&mut a, &mut b, false);
        assert!(!pact(&a) && !a.heard("Bob accepts"), "{:?}", a.said);
        accept(&mut b, 30);
        talk(&mut a, &mut b, false);
        assert!(pact(&a) && a.heard("for 30 days"), "{:?}", a.said);
        assert!(a.campaign.standing(&a.world, 0).trade, "the player can see it");
        a.world.treaty_end(bob, JK_TRADE as u8);
        accept(&mut b, 30);
        talk(&mut a, &mut b, false);
        assert!(!pact(&a), "one offer is good for one treaty");
    }

    #[test]
    fn a_yes_after_the_war_began_makes_no_peace() {
        for ours in [true, false] {
            let (mut a, mut b) = pair();
            a.campaign.send(&mut a.world, 0, Errand::Peace).unwrap();
            play(&mut a, &mut b, 1600, "an offer", |_, b| b.campaign.question().is_some());
            assert_eq!(a.campaign.rivals[0].peer().unwrap().offered.len(), 1);
            let (ada, bob) = (a.tag(), b.tag());
            // (whoever brings the news of the war is there soon)
            if ours {
                a.campaign.errand_to_player(0, JK_WAR, 0, &mut a.world, &mut |_, _| {});
            } else {
                b.world.journey_start(JK_WAR as u8, ada, 0, 1.0);
                for _ in 0..100 {
                    b.step();
                }
                b.tell(&mut a, true);
                assert!(a.heard("Bob has declared war on you"), "{:?}", a.said);
            }
            assert!(a.campaign.rivals[0].peer().unwrap().offered.is_empty(), "{ours}");
            b.campaign.rivals[0].peer_mut().unwrap().mail.send(Deed::Answer { kind: JK_PEACE as u8, days: 30, yes: true });
            talk(&mut a, &mut b, false);
            assert!(!a.world.has_treaty(bob, JK_PEACE as u8), "{ours}");
        }
    }

    #[test]
    fn a_village_without_measure_is_refused() {
        let (mut a, mut b) = pair();
        assert!(!out_of_proportion(&b.world));
        assert!(b.world.cheat(2, 0, 9000));
        assert!(b.world.det_form(&[6000, 0, 0, 0, 0, 0]) > 0);
        let hello = b.hello();
        let copy = game_core::world_restore(&b.world.snapshot()).unwrap();
        let result = a.campaign.village_came(&mut a.world, "bob", &hello, copy, &mut |_, _| {});
        assert_eq!(result, Err("their village is too large to be real"));
        assert!(a.campaign.rivals[0].world.det_flat().is_empty());
    }

    #[test]
    fn strangers_do_not_get_in() {
        let (mut a, b) = pair();
        let mut hello = b.hello();
        let copy = |side: &Side| game_core::world_restore(&side.world.snapshot()).unwrap();
        let world = copy(&b);
        assert!(a.campaign.village_came(&mut a.world, "eve", &hello, world, &mut |_, _| {}).is_err(), "Bob's place");
        let elsewhere = World::new(7, 5000, 5000);
        assert!(a.campaign.village_came(&mut a.world, "eve", &hello, elsewhere, &mut |_, _| {}).is_err());
        // An old letter, or one for another village of ours, does nothing.
        hello.life += 1;
        let letter = Letter { yours: 1, mine: 1, taken: 0, kept: 0, base: 0, first: 1, deeds: vec![Deed::Envoy] };
        let heard = a.said.len();
        a.campaign.letter_came(&mut a.world, "bob", letter, &mut |text, _| a.said.push(text));
        assert_eq!(a.said.len(), heard);
        assert_eq!(a.campaign.rivals.len(), 1);
    }
}
