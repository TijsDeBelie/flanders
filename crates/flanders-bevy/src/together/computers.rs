//! Computer lords in a room, for two friends who find the land empty.
//!
//! A computer lord is a player like the others: it has a key and a connection of its own, founds its village when
//! it comes, and sends what everybody sends. The other games need not know that nobody sits there; they are told
//! only so that they can show it. It lives in the game of the player who invited it, on a thread of its own, and
//! leaves and comes back with that player. Nobody else could run it: two games would soon disagree about it.
//!
//! What it builds and trades is decided by game-core's `Ai`, as for the neighbours of somebody who plays alone. It
//! makes war the way a player has to: it defies, declares war a day later, and marches.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use game_core::{DAY, World, ai::Ai};
use iroh::SecretKey;
use serde::{Deserialize, Serialize};

use super::{HELLO_EVERY, HELLO_GAP, LETTERS_GAP, VILLAGE_EVERY, VILLAGE_IN_BATTLE, VILLAGE_WANTED};
use crate::{
    campaign::{AI_COUNT, Campaign, Errand, ai_name, hopeless, tag_of},
    lobby::{self, Patience},
    net::{self, Invite, Link, Notice, Request},
    peers::{Hello, Message, SILENCE},
};

/// As many as somebody who plays alone has, and one more.
pub(super) const MOST: usize = AI_COUNT + 1;
/// The start of the file beside the save that keeps a lord.
const MAGIC: &[u8; 8] = b"FLLORD01";
const SAVE_EVERY: Duration = Duration::from_secs(60);
/// The lord thinks about war and peace this often.
const COUNSEL: u64 = 40;
/// How long a village without hope lies there before the lord starts again.
const MOURNING: u64 = 4 * DAY;

/// What the game tells its lords.
#[derive(Default)]
struct Orders {
    /// How many ticks the player's own village has lived since they came.
    ticks: AtomicU64,
    running: AtomicBool,
    stop: AtomicBool,
}

/// The computer lords this game runs.
#[derive(Default)]
pub(super) struct Court {
    orders: Arc<Orders>,
    lords: Vec<(usize, JoinHandle<()>)>,
    /// Those who were sent away and still pack their things.
    leaving: Vec<JoinHandle<()>>,
    news: Arc<Mutex<Vec<String>>>,
    /// The tick of the player's village when it was last looked at.
    seen: Option<u64>,
}

impl Court {
    pub(super) fn len(&self) -> usize {
        self.lords.len()
    }

    /// What there is to say about them.
    pub(super) fn news(&mut self) -> Option<String> {
        self.lords.retain(|(_, lord)| !lord.is_finished());
        self.news.lock().ok()?.pop()
    }

    /// Lets their time go as fast as the player's.
    pub(super) fn follow(&mut self, tick: u64, running: bool) {
        // (another village was opened when it jumps)
        let passed = self.seen.replace(tick).map_or(0, |seen| tick.saturating_sub(seen)).min(64);
        self.orders.ticks.fetch_add(passed, Ordering::Relaxed);
        self.orders.running.store(running, Ordering::Relaxed);
    }

    /// Those who lived in this room before come back.
    pub(super) fn recall(&mut self, room: &str, save: Option<&Path>, host: &Invite) {
        for number in 0..MOST {
            if let Some(kept) = Self::kept(number, room, save) {
                self.start(number, Some(kept), room, save, host);
            }
        }
    }

    fn kept(number: usize, room: &str, save: Option<&Path>) -> Option<Kept> {
        Kept::read(&file(save?, number)).filter(|kept| kept.head.room == room)
    }

    /// One more lord comes to live here.
    pub(super) fn invite(&mut self, room: &str, save: Option<&Path>, host: &Invite) {
        let free = (0..MOST).find(|number| self.lords.iter().all(|(taken, _)| taken != number));
        if let Some(number) = free {
            // (one that lost its way before still has its village)
            self.start(number, Self::kept(number, room, save), room, save, host);
        }
    }

    fn start(&mut self, number: usize, kept: Option<Kept>, room: &str, save: Option<&Path>, host: &Invite) {
        let seat = Seat {
            number,
            room: room.into(),
            file: save.map(|save| file(save, number)),
            host: host.clone(),
            orders: self.orders.clone(),
            news: self.news.clone(),
        };
        let relays = if std::env::var_os("FLANDERS_LAN").is_some() { net::Relays::None } else { net::Relays::Public };
        let lord = thread::Builder::new()
            .name(format!("flanders-lord-{number}"))
            .spawn(move || seat.live(kept, relays, lobby::PATIENCE));
        match lord {
            Ok(lord) => self.lords.push((number, lord)),
            Err(error) => bevy::log::warn!("No thread for a computer lord: {error}"),
        }
    }

    /// They save their villages and say goodbye. `wait`: until they have, for a game that closes.
    pub(super) fn dismiss(&mut self, wait: bool) {
        self.orders.stop.store(true, Ordering::Relaxed);
        let leaving = std::mem::take(&mut self.lords).into_iter().map(|(_, lord)| lord);
        let leaving = std::mem::take(&mut self.leaving).into_iter().chain(leaving).collect();
        *self = Self { leaving, ..Self::default() };
        let deadline = Instant::now() + Duration::from_secs(3);
        while wait && Instant::now() < deadline && !self.is_ready() {
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// Whether nobody who was sent away is still busy with the files of whoever comes now.
    pub(super) fn is_ready(&mut self) -> bool {
        self.leaving.retain(|lord| !lord.is_finished());
        self.leaving.is_empty()
    }
}

fn file(save: &Path, number: usize) -> PathBuf {
    save.with_extension(format!("lord{number}"))
}

/// A village that no longer belongs to a room takes its computer lords out of it.
pub(crate) fn forget(save: &Path) {
    for number in 0..MOST {
        let _ = std::fs::remove_file(file(save, number));
    }
}

#[derive(Serialize, Deserialize)]
struct Head {
    room: String,
    key: String,
    tick: u64,
    /// How often this lord began again.
    lives: u32,
    next_war: u64,
    failing: Option<u64>,
    invites: Vec<String>,
}

/// A lord as it lies on the disk.
struct Kept {
    head: Head,
    village: Vec<u8>,
    mind: Vec<u8>,
    room: Vec<u8>,
}

impl Kept {
    fn bytes(&self) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        let head = serde_json::to_vec(&self.head).unwrap_or_default();
        for part in [&head, &self.village, &self.mind, &self.room] {
            bytes.extend((part.len() as u32).to_le_bytes());
            bytes.extend(part);
        }
        bytes
    }

    fn of(bytes: &[u8]) -> Option<Self> {
        let mut rest = bytes.strip_prefix(MAGIC)?;
        let mut part = || {
            let (len, after) = rest.split_at_checked(4)?;
            let (part, after) = after.split_at_checked(u32::from_le_bytes(len.try_into().ok()?) as usize)?;
            rest = after;
            Some(part.to_vec())
        };
        Some(Self { head: serde_json::from_slice(&part()?).ok()?, village: part()?, mind: part()?, room: part()? })
    }

    fn read(path: &Path) -> Option<Self> {
        Self::of(&std::fs::read(path).ok()?)
    }
}

/// The lord itself: a village, who runs it, and its dealings with the others.
struct Lord {
    world: World,
    ai: Ai,
    campaign: Campaign,
    number: usize,
    lives: u32,
    /// Not before this tick does it look for a fight again.
    next_war: u64,
    failing: Option<u64>,
}

impl Lord {
    fn found(seed: u64, site: (i32, i32), room: &str, number: usize, me: &str) -> Self {
        let world = Self::village(seed, site);
        let campaign = Campaign::of_room(seed, &world, room, me);
        Self { ai: Self::mind(seed, number, 0, tag_of(me)), world, campaign, number, lives: 0, next_war: 0, failing: None }
    }

    /// (a player's new village is founded in the same way, see main.rs)
    fn village(seed: u64, site: (i32, i32)) -> World {
        let mut world = World::new(seed, site.0, site.1);
        world.enable_build_time();
        world
    }

    fn mind(seed: u64, number: usize, lives: u32, tag: i32) -> Ai {
        Ai::new(seed, number as u32 + lives * MOST as u32, tag.unsigned_abs().wrapping_add(lives), tag)
    }

    fn wake(kept: &Kept, number: usize, me: &str) -> Option<Self> {
        let world = game_core::world_restore(&kept.village)?;
        let mut campaign = Campaign::of_room(world.map_seed(), &world, &kept.head.room, me);
        campaign.restore(&kept.room, kept.head.tick)?;
        let (lives, next_war, failing) = (kept.head.lives, kept.head.next_war, kept.head.failing);
        Some(Self { ai: Ai::restore(&kept.mind)?, world, campaign, number, lives, next_war, failing })
    }

    fn kept(&self, room: &str, key: &SecretKey, invites: Vec<String>) -> Kept {
        let tick = self.world.tick();
        let key = key.to_bytes().iter().map(|byte| format!("{byte:02x}")).collect();
        let (lives, next_war, failing) = (self.lives, self.next_war, self.failing);
        Kept {
            head: Head { room: room.into(), key, tick, lives, next_war, failing, invites },
            village: self.world.snapshot(),
            mind: self.ai.snapshot(),
            room: self.campaign.snapshot(tick),
        }
    }

    fn step(&mut self) {
        let say = &mut |text: String, _| bevy::log::debug!("A computer lord hears: {text}");
        self.world.step();
        self.world.take_events();
        self.campaign.step(&mut self.world, say);
        // (it never asks for a raid: its armies march like those of a player, see `counsel`)
        self.ai.observe(1_000_000);
        let asked = self.ai.step(&mut self.world);
        for (army, land) in crate::campaign::land_requests(&asked) {
            if let Some(held) = self.world.shire_taken(land).filter(|held| self.may_fight(held.tag)) {
                self.campaign.storm(&self.world, army, land, held.tag);
            }
        }
        for units in crate::campaign::raid_requests(&asked) {
            self.ai.refused(&mut self.world, &units);
        }
        let now = self.world.tick();
        if now.is_multiple_of(5) {
            self.ai.bid_at_fair(&mut self.world);
        }
        if now.is_multiple_of(10) {
            self.campaign.decide(&mut self.world, say);
        }
        if now.is_multiple_of(COUNSEL) {
            self.counsel();
        }
        if now.is_multiple_of(DAY) {
            self.present();
        }
        if now.is_multiple_of(60) {
            self.mourn();
            self.let_go();
        }
    }

    /// A gift for the neighbour it deals with now, if they are friends.
    fn present(&mut self) {
        let Some(index) = self.focus() else { return };
        let road = self.campaign.road_to(&self.world, index).min(2900.0);
        let rival = &self.campaign.rivals[index];
        self.ai.give(&mut self.world, rival.tag, road, &rival.world.stocks(), rival.world.population());
    }

    /// The neighbour it deals with now: whoever it is at war with, or else each of them for some days.
    fn focus(&self) -> Option<usize> {
        let rivals = &self.campaign.rivals;
        let near = |i: &usize| !rivals[*i].is_away() && !hopeless(&rivals[*i].world);
        let there: Vec<usize> = (0..rivals.len()).filter(near).collect();
        let enemy = there.iter().copied().find(|&i| self.campaign.standing(&self.world, i).at_war);
        let turn = (self.world.tick() / (5 * DAY)) as usize + self.number;
        enemy.or_else(|| there.get(turn % there.len().max(1)).copied())
    }

    /// Whether its soldiers may take land from this village now.
    fn may_fight(&self, tag: i32) -> bool {
        let rivals = &self.campaign.rivals;
        !self.world.fair_peace() && rivals.iter().position(|rival| rival.tag == tag && !rival.is_away()).is_some_and(|i| self.campaign.standing(&self.world, i).may_fight())
    }

    /// War and peace.
    fn counsel(&mut self) {
        self.call_home();
        let enemies = self.campaign.rivals.iter().map(|rival| rival.tag).filter(|&tag| self.may_fight(tag)).collect();
        self.ai.hear_of_war(enemies);
        let Some(index) = self.focus() else { return };
        let rival = &self.campaign.rivals[index];
        let (tag, (x, z)) = (rival.tag, rival.origin());
        let theirs = rival.world.army().iter().sum::<u32>() + rival.world.guards();
        let reach = rival.world.build_radius() as f32;
        let road = self.campaign.road_to(&self.world, index).min(2900.0);
        self.ai.set_target(x, z, reach, tag, road);
        let now = self.world.tick();
        let temper = self.ai.personality().min(2) as usize;
        let standing = self.campaign.standing(&self.world, index);
        let friends = standing.peace || standing.alliance || standing.married || self.campaign.is_ally(&self.world, index);
        if friends || self.world.battle_active() || self.world.fair_peace() || now < self.next_war || now / DAY < [26, 16, 10][temper] {
            return;
        }
        // (a gift now and then keeps even the fiercest of them away)
        if !standing.at_war && standing.relation >= [-15, 0, 10][temper] {
            return;
        }
        // Three quarters of those who are home, if they are enough for what is seen over there.
        let home = self.world.army();
        let ready: u32 = home[..4].iter().sum();
        let stay = (self.ai.soldiers(&self.world) / 4).max(3);
        let send = ready.saturating_sub(stay);
        if send < (theirs * [14, 10, 7][temper] / 10).max(6 + 2 * temper as u32) {
            return;
        }
        if !standing.at_war {
            let errand = if self.world.war_lawful_now(tag) { Errand::War } else { Errand::Defy };
            // (nothing happens while its herald is on his way)
            let _ = self.campaign.send(&mut self.world, index, errand);
            return;
        }
        let units: Vec<u32> =
            home.iter().enumerate().map(|(kind, n)| if kind < 4 { n * send / ready } else { *n }).collect();
        let army = self.world.det_form(&units);
        self.next_war = now + DAY / 2;
        if army == 0 {
            return;
        }
        if self.campaign.attack(&mut self.world, army, index).is_ok() {
            self.next_war = now + [11, 7, 5][temper] * DAY;
        } else {
            self.world.det_recall(army);
        }
    }

    /// Armies that stand somewhere because whom they went to had left, or made peace.
    fn call_home(&mut self) {
        let (x, z) = (self.world.origin_x() as f32, self.world.origin_y() as f32);
        let far = self.world.build_radius() as f32 + 60.0;
        let halted: Vec<u32> = self
            .world
            .det_flat()
            .chunks_exact(17)
            .zip(self.world.det_ally_flat())
            .filter(|(army, ally)| *ally == 0 && army[8] == 0.0 && !self.campaign.attacks_land(army[0] as u32) && (army[1] - x).hypot(army[2] - z) > far)
            .map(|(army, _)| army[0] as u32)
            .collect();
        for army in halted {
            self.world.det_recall(army);
        }
    }

    /// It has no soldiers to spare for land that it won but that does not want it.
    fn let_go(&mut self) {
        let unruly: Vec<usize> =
            self.world.shires_held().iter().filter(|held| held.unrest > 0).map(|held| held.shire.into()).collect();
        for j in unruly {
            self.world.leave_shire(j, false);
        }
    }

    /// A village that is as good as gone is given up, and after some days the lord begins again.
    fn mourn(&mut self) {
        let lost = hopeless(&self.world);
        self.campaign.fall(&mut self.world, lost, &mut |_, _| {});
        if !lost {
            self.failing = None;
            return;
        }
        let now = self.world.tick();
        if now.saturating_sub(*self.failing.get_or_insert(now)) < MOURNING || self.world.battle_active() {
            return;
        }
        self.lives += 1;
        let (seed, me) = (self.world.map_seed(), self.campaign.my_tag());
        self.world = Self::village(seed, (self.world.origin_x(), self.world.origin_y()));
        self.ai = Self::mind(seed, self.number, self.lives, me);
        (self.next_war, self.failing) = (0, None);
        self.campaign.new_life(&mut self.world);
    }
}

/// Another player, as the lord knows them.
#[derive(Default)]
struct Guest {
    hello: Hello,
    heard: f64,
    here: bool,
}

/// Where a lord sits: its place in this game.
struct Seat {
    number: usize,
    room: String,
    file: Option<PathBuf>,
    host: Invite,
    orders: Arc<Orders>,
    news: Arc<Mutex<Vec<String>>>,
}

impl Seat {
    fn tell(&self, text: String) {
        bevy::log::info!("{text}");
        if let Ok(mut news) = self.news.lock() {
            news.insert(0, text);
        }
    }

    fn save(&self, lord: &mut Lord, key: &SecretKey, invites: &BTreeMap<String, String>) {
        let Some(file) = &self.file else { return };
        let tick = lord.world.tick();
        lord.campaign.saving(tick);
        let bytes = lord.kept(&self.room, key, invites.values().cloned().collect()).bytes();
        match crate::storage::replace_secret(file, &bytes) {
            Ok(()) => lord.campaign.saved(tick),
            Err(error) => bevy::log::warn!("Could not save a computer lord: {error}"),
        }
    }

    fn live(self, kept: Option<Kept>, relays: net::Relays, patience: Patience) {
        let name = ai_name(&self.room, self.number);
        let key = kept.as_ref().and_then(|kept| kept.head.key.parse::<SecretKey>().ok());
        let old = key.as_ref().zip(kept.as_ref()).and_then(|(key, kept)| {
            let lord = Lord::wake(kept, self.number, &key.public().to_string());
            if lord.is_none() {
                bevy::log::warn!("{name}'s village could not be read");
            }
            lord
        });
        // (a village that cannot be read is somebody new: the others would wait for the old one)
        let key = key.filter(|_| old.is_some()).unwrap_or_else(SecretKey::generate);
        let me = key.public().to_string();
        let link = net::start(key.clone(), relays);
        let known = kept.iter().flat_map(|kept| &kept.head.invites);
        let mut invites: BTreeMap<String, String> = known
            .cloned()
            .chain([self.host.encode()])
            .filter_map(|code| Some((Invite::decode(&code).ok()?.addr.id.to_string(), code)))
            .collect();
        let mut own = None;
        let settles = old.is_none();
        let (mut lord, link) = match old {
            Some(lord) => {
                let invites = invites.values().filter_map(|code| Invite::decode(code).ok()).collect();
                link.send(Request::Join { world: self.room.clone(), invites });
                (lord, link)
            }
            None => {
                let Some(seed) = super::seed_of(&self.room) else { return };
                match lobby::enter(link, &me, name, self.host.clone(), seed, patience, &lobby::Progress::default()) {
                    Ok(lobby) => {
                        own = lobby.own;
                        for invite in &lobby.invites {
                            invites.insert(invite.addr.id.to_string(), invite.encode());
                        }
                        (Lord::found(seed, lobby.site, &self.room, self.number, &me), lobby.link)
                    }
                    Err(error) => return self.tell(format!("{name} found no way here. {error}")),
                }
            }
        };
        if self.orders.stop.load(Ordering::Relaxed) {
            return;
        }
        self.save(&mut lord, &key, &invites);
        if settles {
            self.tell(format!("{name} has settled here."));
        }
        let mut voice = Voice { me, name, own, guests: BTreeMap::new(), invites, ..Voice::new(&lord.world) };
        let started = Instant::now();
        let mut done = self.orders.ticks.load(Ordering::Relaxed);
        let (mut saved, mut last, mut owed) = (started, started, 0.0);
        while !self.orders.stop.load(Ordering::Relaxed) {
            let now = started.elapsed().as_secs_f64();
            voice.listen(&link, &mut lord, now);
            let goal = self.orders.ticks.load(Ordering::Relaxed);
            let running = self.orders.running.load(Ordering::Relaxed);
            // Its village goes on while somebody's soldiers fight there, also when the game that runs it is paused.
            let clash = lord.campaign.clash(&lord.world);
            owed = if clash && !running { owed + last.elapsed().as_secs_f64() * crate::session::TICKS_PER_SECOND } else { 0.0 };
            last = Instant::now();
            let extra = owed as u64;
            owed -= extra as f64;
            for _ in 0..(goal - done).min(40) + extra {
                lord.step();
            }
            done = goal;
            voice.speak(&link, &mut lord, running || clash, now);
            if saved.elapsed() >= SAVE_EVERY {
                saved = Instant::now();
                self.save(&mut lord, &key, &voice.invites);
            }
            thread::sleep(Duration::from_millis(40));
        }
        self.save(&mut lord, &key, &voice.invites);
        if let Ok(body) = serde_json::to_vec(&Message::Bye) {
            link.part(body);
        }
    }
}

/// What a lord says and hears, as `speak` and `listen` do it for the player.
struct Voice {
    me: String,
    name: &'static str,
    seed: u64,
    rules: String,
    own: Option<String>,
    guests: BTreeMap<String, Guest>,
    invites: BTreeMap<String, String>,
    hello_at: f64,
    letters_at: f64,
    village_at: f64,
    sent: Option<(u64, u64)>,
}

impl Voice {
    fn new(world: &World) -> Self {
        let seed = world.map_seed();
        Self {
            me: String::new(),
            name: "",
            seed,
            rules: lobby::rules(seed),
            own: None,
            guests: BTreeMap::new(),
            invites: BTreeMap::new(),
            hello_at: f64::NEG_INFINITY,
            letters_at: f64::NEG_INFINITY,
            village_at: f64::NEG_INFINITY,
            sent: None,
        }
    }

    fn listen(&mut self, link: &Link, lord: &mut Lord, now: f64) {
        let say = &mut |text: String, _| bevy::log::debug!("{} hears: {text}", self.name);
        let mut met = Vec::new();
        for notice in link.drain() {
            match notice {
                Notice::Invite(code) => {
                    self.own = Some(code);
                    self.hello_at = f64::NEG_INFINITY;
                }
                Notice::Neighbour { up: true, .. } => self.hello_at = f64::NEG_INFINITY,
                Notice::Village { from, life, snapshot } => {
                    let Some(guest) = self.guests.get(&from).filter(|guest| guest.hello.life == life) else { continue };
                    let Some(world) = game_core::world_restore(&snapshot) else { continue };
                    if let Err(why) = lord.campaign.village_came(&mut lord.world, &from, &guest.hello, world, say) {
                        bevy::log::debug!("{} cannot see a village: {why}", self.name);
                    }
                }
                Notice::Message { from, body } => match serde_json::from_slice::<Message>(&body) {
                    Ok(Message::Hello(hello)) => {
                        if hello.arriving {
                            self.hello_at = self.hello_at.min(now - HELLO_EVERY);
                            continue;
                        }
                        let fits = hello.v == net::PROTOCOL && hello.seed == self.seed && hello.rules == self.rules;
                        let new = !self.guests.contains_key(&from);
                        if !fits || new && self.guests.len() >= super::CROWD {
                            continue;
                        }
                        if new {
                            self.hello_at = f64::NEG_INFINITY;
                        }
                        let room = &self.host_room();
                        if self.invites.get(&from) != Some(&hello.invite)
                            && (self.invites.len() < 24 || self.invites.contains_key(&from))
                            && let Some(invite) = Invite::from_member(&hello.invite, &from, room)
                        {
                            self.invites.insert(from.clone(), hello.invite.clone());
                            met.push(invite);
                        }
                        let hello = Hello { name: super::clean_name(&hello.name), ..*hello };
                        lord.campaign.greeted(&mut lord.world, &from, &hello, say);
                        self.guests.insert(from, Guest { hello, heard: now, here: true });
                    }
                    Ok(Message::Mail { to, letter }) if to == self.me => {
                        lord.campaign.letter_came(&mut lord.world, &from, letter, say);
                    }
                    Ok(Message::Bye) => {
                        if let Some(guest) = self.guests.get_mut(&from) {
                            guest.heard = f64::NEG_INFINITY;
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        if !met.is_empty() {
            link.send(Request::Know(met));
        }
        for (id, guest) in &mut self.guests {
            if guest.here && now - guest.heard > SILENCE {
                guest.here = false;
                lord.campaign.left(&lord.world, id, say);
            }
        }
    }

    /// The name of the room, as every invite to it has it.
    fn host_room(&self) -> String {
        self.invites.values().find_map(|code| Invite::decode(code).ok()).map(|invite| invite.world).unwrap_or_default()
    }

    fn speak(&mut self, link: &Link, lord: &mut Lord, running: bool, now: f64) {
        let send = |message: &Message| {
            if let Ok(body) = serde_json::to_vec(message) {
                link.send(Request::Broadcast(body));
            }
        };
        let greet = now - self.hello_at >= HELLO_EVERY && (self.hello_at.is_finite() || now - self.letters_at >= HELLO_GAP);
        let life = lord.campaign.room().map_or(0, |room| room.life);
        if greet {
            (self.hello_at, self.letters_at) = (now, now);
            let (world, rivals) = (&lord.world, &lord.campaign.rivals);
            send(&Message::Hello(Box::new(Hello {
                v: net::PROTOCOL,
                name: self.name.into(),
                computer: true,
                seed: self.seed,
                rules: self.rules.clone(),
                life,
                tick: world.tick(),
                running,
                // (never the one the others wait for)
                pace: f32::from(u8::MAX),
                buildings: world.building_count(),
                people: world.population(),
                soldiers: world.army().iter().sum::<u32>() + world.guards(),
                site: Some((world.origin_x(), world.origin_y())),
                arriving: false,
                invite: self.own.clone().unwrap_or_default(),
                taken: rivals.iter().map(|rival| (rival.world.origin_x(), rival.world.origin_y())).collect(),
                have: rivals.iter().filter_map(|rival| rival.peer()).map(|peer| peer.id.clone()).collect(),
                claimed: Vec::new(),
                changes: true,
            })));
        }
        if greet || now - self.letters_at >= LETTERS_GAP {
            for (to, letter) in lord.campaign.letters(greet) {
                self.letters_at = now;
                send(&Message::Mail { to, letter });
            }
        }
        let mut here = self.guests.values().filter(|guest| guest.here).peekable();
        // (whoever has not been greeted does not know whose village it is, and would throw it away)
        if here.peek().is_none() || !self.hello_at.is_finite() {
            return;
        }
        let whole = here.clone().any(|guest| !guest.hello.changes);
        let wanted = here.any(|guest| !guest.hello.have.contains(&self.me));
        let every = match (wanted || lord.world.leads_a_lot(), lord.world.battle_active()) {
            (_, true) => VILLAGE_IN_BATTLE,
            (true, _) => VILLAGE_WANTED,
            _ => VILLAGE_EVERY,
        };
        let state = (life, lord.world.tick());
        let renewed = self.sent.is_none_or(|(of, _)| of != life);
        if renewed || now - self.village_at >= every && (wanted || self.sent != Some(state)) {
            (self.village_at, self.sent) = (now, Some(state));
            link.send(Request::Village { life, village: lord.world.snapshot(), whole });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: &str = "1337-0011aabb";

    /// Two lords who know each other, without a network between them.
    fn two() -> [(Lord, &'static str); 2] {
        let sites = lobby::sites(1337);
        let home = crate::peers::seat(&sites, &[(0, 0)]).unwrap();
        let other = crate::peers::seat(&sites, &[home]).unwrap();
        let mut both = [(Lord::found(1337, home, ROOM, 0, "ada"), "ada"), (Lord::found(1337, other, ROOM, 1, "bob"), "bob")];
        talk(&mut both, true);
        talk(&mut both, true);
        assert!(both.iter().all(|(lord, _)| lord.campaign.rivals.len() == 1));
        both
    }

    fn talk(both: &mut [(Lord, &'static str); 2], village: bool) {
        let say = &mut |_, _| {};
        for turn in 0..2 {
            let [one, other] = both;
            let ((from, name), (to, at)) = if turn == 0 { (one, other) } else { (other, one) };
            let life = from.campaign.room().unwrap().life;
            let hello = Hello { name: (*name).into(), life, tick: from.world.tick(), running: true, ..Default::default() };
            to.campaign.greeted(&mut to.world, name, &hello, say);
            if village {
                let world = game_core::world_restore(&from.world.snapshot()).unwrap();
                to.campaign.village_came(&mut to.world, name, &hello, world, say).unwrap();
            }
            for (whom, letter) in from.campaign.letters(true) {
                assert_eq!(whom, *at);
                to.campaign.letter_came(&mut to.world, name, letter, say);
            }
        }
    }

    fn live(both: &mut [(Lord, &'static str); 2], ticks: u64, mut done: impl FnMut(&[(Lord, &'static str); 2]) -> bool) -> bool {
        (0..ticks).any(|tick| {
            both.iter_mut().for_each(|(lord, _)| lord.step());
            if tick % 5 == 0 {
                talk(both, tick % 40 == 0);
            }
            done(both)
        })
    }

    #[test]
    fn a_lord_builds_and_comes_back_as_it_was() {
        let mut both = two();
        live(&mut both, 6 * DAY, |_| false);
        let (lord, me) = &both[0];
        assert!(lord.world.building_count() > 8, "{} buildings", lord.world.building_count());
        let key = SecretKey::generate();
        let kept = Kept::of(&lord.kept(ROOM, &key, vec!["an invite".into()]).bytes()).unwrap();
        assert_eq!(kept.head.key.parse::<SecretKey>().unwrap().public(), key.public());
        assert_eq!((kept.head.room.as_str(), kept.head.invites.len()), (ROOM, 1));
        let again = Lord::wake(&kept, 0, me).unwrap();
        assert_eq!(again.world.snapshot(), lord.world.snapshot());
        assert_eq!(again.campaign.rivals.len(), 1);
        assert_eq!(again.campaign.room().unwrap().life, lord.campaign.room().unwrap().life);
        assert!(Kept::of(b"something else").is_none());
    }

    #[test]
    fn a_lord_takes_a_treaty_from_a_friend_only() {
        for (liking, taken) in [(-40, false), (40, true)] {
            let mut both = two();
            assert!(both[0].0.world.cheat(3, 0, 0));
            let (ada, bob) = (tag_of("ada"), tag_of("bob"));
            both[0].0.world.rel_add(bob, 40);
            both[1].0.world.rel_add(ada, liking);
            let lord = &mut both[0].0;
            lord.campaign.send(&mut lord.world, 0, Errand::TradePact).unwrap();
            let agreed = live(&mut both, DAY, |both| {
                both[0].0.world.has_treaty(bob, 0) && both[1].0.world.has_treaty(ada, 0)
            });
            assert_eq!(agreed, taken, "liking {liking}");
        }
    }

    #[test]
    fn a_lord_defies_before_it_attacks() {
        let mut both = two();
        let (ada, bob) = (tag_of("ada"), tag_of("bob"));
        // They hear nothing of each other while they grow, or they would be friends by then.
        for (lord, _) in &mut both {
            (0..27 * DAY).for_each(|_| lord.step());
        }
        for (at, other) in [(0, bob), (1, ada)] {
            let world = &mut both[at].0.world;
            assert!(!world.battle_active() && world.population() > 10);
            assert!((0..3).all(|kind| !world.has_treaty(other, kind)));
            world.rel_add(other, -45 - world.relation(other));
        }
        let mut defied = false;
        let fought = (0..12).any(|_| {
            // (it may lose its army elsewhere before the war can begin: then it gets another)
            let world = &mut both[0].0.world;
            if !world.battle_active() && world.army().iter().sum::<u32>() < 100 {
                assert!(world.cheat(2, 2, 60) && world.cheat(2, 0, 60));
            }
            live(&mut both, DAY, |both| {
                defied |= both[0].0.world.war_lawful_now(bob);
                both[1].0.world.battle_active() && both[1].0.world.battle_tag() == ada
            })
        });
        let (lord, _) = &both[0];
        let how = || {
            format!(
                "{:?}, soldiers {:?} against {:?}, focus {:?}, battle {}, next war {} of {}",
                lord.campaign.standing(&lord.world, 0),
                lord.world.army(),
                lord.campaign.rivals[0].world.army(),
                lord.focus(),
                lord.world.battle_active(),
                lord.next_war,
                lord.world.tick(),
            )
        };
        assert!(defied, "a defiance first: {}", how());
        assert!(fought, "then an attack: {}", how());
        assert_ne!(both[0].0.world.war_lawful(bob), 0, "not a war without defiance");
    }

    #[test]
    fn a_lord_enters_a_room_leaves_and_comes_back() {
        let folder = std::env::temp_dir().join(format!("flanders-lord-{:x}", rand_name()));
        std::fs::create_dir_all(&folder).unwrap();
        let save = folder.join("village.bin");
        let host = net::start(SecretKey::generate(), net::Relays::None);
        host.send(Request::Join { world: ROOM.into(), invites: Vec::new() });
        let rules = lobby::rules(1337);
        let home = lobby::sites(1337)[0];
        let hello = Hello {
            v: net::PROTOCOL,
            seed: 1337,
            rules,
            life: 7,
            site: Some(home),
            ..Default::default()
        };
        // What the host hears until `done`; it says who it is all the while.
        let hear = |mut done: Box<dyn FnMut(&Notice) -> bool>| {
            let started = Instant::now();
            while started.elapsed() < Duration::from_secs(40) {
                host.send(Request::Broadcast(serde_json::to_vec(&Message::Hello(Box::new(hello.clone()))).unwrap()));
                if host.drain().iter().any(&mut done) {
                    return;
                }
                thread::sleep(Duration::from_millis(100));
            }
            panic!("not heard");
        };
        let invite = Arc::new(Mutex::new(None));
        let own = invite.clone();
        hear(Box::new(move |notice| {
            if let Notice::Invite(code) = notice {
                *own.lock().unwrap() = Invite::decode(code).ok();
            }
            matches!(notice, Notice::Invite(_))
        }));
        let invite = invite.lock().unwrap().clone().unwrap();
        let quick = Patience {
            meet: Duration::from_secs(20),
            hear: Duration::from_millis(300),
            claim: Duration::from_millis(600),
        };
        let mut ids = Vec::new();
        for _ in 0..2 {
            let orders = Arc::new(Orders::default());
            let seat = Seat {
                number: 0,
                room: ROOM.into(),
                file: Some(file(&save, 0)),
                host: invite.clone(),
                orders: orders.clone(),
                news: Default::default(),
            };
            let kept = Kept::read(&file(&save, 0));
            assert_eq!(kept.is_some(), !ids.is_empty());
            let lord = thread::spawn(move || seat.live(kept, net::Relays::None, quick));
            let id = Arc::new(Mutex::new(String::new()));
            let who = id.clone();
            hear(Box::new(move |notice| {
                if let Notice::Message { from, body } = notice
                    && let Ok(Message::Hello(hello)) = serde_json::from_slice(body)
                    && hello.computer
                    && hello.life != 0
                {
                    *who.lock().unwrap() = from.clone();
                }
                matches!(notice, Notice::Village { .. })
            }));
            orders.stop.store(true, Ordering::Relaxed);
            lord.join().unwrap();
            ids.push(id.lock().unwrap().clone());
        }
        assert!(!ids[0].is_empty());
        assert_eq!(ids[0], ids[1], "the same lord comes back");
        forget(&save);
        assert!(!file(&save, 0).exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    fn rand_name() -> u128 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    }
}
