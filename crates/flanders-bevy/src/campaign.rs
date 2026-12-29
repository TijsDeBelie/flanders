//! The computer-run villages of a solo game (the browser's PVE setup in main.ts and pve.ts):
//! two neighbours on village sites a good way off, each run by the core's `Ai` with one of
//! its cities. They grow, answer offers, sell goods and raid the player by the rules of the player.
//! More of them come as the days go by: see `arrivals`.
//!
//! A computer lord does not rebuild a hall that burnt down, so its village can fall (ending.rs has the
//! rule). In the browser the ruin stays for the rest of the game. Here it is empty for a few days, and
//! then another lord settles on another site, on a calendar of its own.
//!
//! In a room (together.rs) the neighbours are the other players instead: see `players`.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use game_core::{DAY, World, ai::Ai, borders::Neighbour, spots::village_spots};

use crate::news::Tone;

mod arrivals;
mod belfries;
pub(crate) mod fair;
mod captains;
pub(crate) mod land;
mod players;
mod turns;
pub(crate) mod thieves;
pub(crate) mod wrath;

pub use arrivals::{MOST_LORDS, focus_words, gift_words, grade_words};
pub(crate) use players::Lord;
use turns::Town;

/// The computer villages a game starts with; more come later (campaign/arrivals.rs).
pub const AI_COUNT: usize = 2;
const AI_NAMES: [&str; 10] = [
    "Lord Baldric",
    "Lady Ysolde",
    "Sir Hubert",
    "Dame Agnes",
    "Lord Wymund",
    "Lady Cecily",
    "Sir Osmund",
    "Dame Mabel",
    "Lord Reynald",
    "Lady Joan",
];
/// The lords after the first ten.
const MORE_NAMES: [&str; 20] = [
    "Lord Godric",
    "Lady Maud",
    "Sir Lambert",
    "Dame Beatrix",
    "Lord Arnulf",
    "Lady Heloise",
    "Sir Gervase",
    "Dame Sibyl",
    "Lord Thibault",
    "Lady Avice",
    "Sir Roland",
    "Dame Emma",
    "Lord Eustace",
    "Lady Isolde",
    "Sir Walter",
    "Dame Clemence",
    "Lord Boudewijn",
    "Lady Matilda",
    "Sir Tancred",
    "Dame Rosamund",
];
/// Journey kinds (render/journey.ts `JK`).
const JK_TRADE: i32 = 0;
const JK_PEACE: i32 = 1;
const JK_ALLIANCE: i32 = 2;
const JK_ENVOY: i32 = 3;
const JK_MARRIAGE: i32 = 4;
const JK_WAR: i32 = 5;
const JK_DEFY: i32 = 7;
const JK_RECLAIM: i32 = 10;
const RESOURCES: usize = game_core::GOODS;
const RIVALS_MAGIC: &[u8; 8] = b"FLRIVAL3";
/// The same with the villages that fell and came after.
const RIVALS_MAGIC_FATES: &[u8; 8] = b"FLRIVAL4";
/// The same with any number of villages, and when the next one comes. The two above are only read.
const RIVALS_MAGIC_ARRIVALS: &[u8; 8] = b"FLRIVAL5";
/// How long a fallen village is a ruin before a new one is founded elsewhere.
const EMPTY: u64 = 4 * game_core::DAY;
/// A computer village has had its chance by then: it must be more than a handful of people.
const SETTLED: u64 = 15 * game_core::DAY;
/// "No tick" in a save.
const NEVER: u64 = u64::MAX;

/// The browser's xorshift stream (pve.ts `stream`), for the same choices from the same names.
fn stream(seed: u32) -> impl FnMut() -> f64 {
    let mut s = if seed == 0 { 0x9e37_79b9 } else { seed };
    move || {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        f64::from(s) / 4_294_967_296.0
    }
}

/// FNV-1a over UTF-16 code units, as pve.ts `hashString`.
pub fn hash_string(text: &str) -> u32 {
    text.encode_utf16().fold(2_166_136_261_u32, |h, unit| {
        (h ^ u32::from(unit)).wrapping_mul(16_777_619)
    })
}

/// The short tag a key goes by in the core (net/wire.ts `tagOf`).
pub fn tag_of(key: &str) -> i32 {
    let h = key
        .encode_utf16()
        .fold(7_i64, |h, unit| (h * 31 + i64::from(unit)) % 2_147_483_000);
    (h + 1) as i32
}

pub fn ai_key(n: usize) -> String {
    format!("pve-computer-{}-village-key", n + 1)
}

pub fn ai_name(world: &str, n: usize) -> &'static str {
    let (names, n) = if n < AI_NAMES.len() { (&AI_NAMES[..], n) } else { (&MORE_NAMES[..], n - AI_NAMES.len()) };
    names[((u64::from(hash_string(world)) + n as u64 * 3) % names.len() as u64) as usize]
}

pub fn pick_layouts(world: &str, player: &str, layouts: u32, count: usize) -> Vec<u32> {
    let mut rnd = stream(hash_string(&format!("{world}|{player}|pve")));
    let mut pool: Vec<u32> = (0..layouts).collect();
    let mut out = Vec::new();
    while out.len() < count && !pool.is_empty() {
        let at = (rnd() * pool.len() as f64).floor() as usize;
        out.push(pool.remove(at.min(pool.len() - 1)));
    }
    out
}

/// The soldiers of each raid request `Ai::step` hands back: `[1, six counts]` per request.
pub fn raid_requests(request: &[i32]) -> Vec<[u32; 6]> {
    request
        .chunks_exact(7)
        .filter(|r| r[0] == 1)
        .map(|r| std::array::from_fn(|k| r[1 + k].max(0) as u32))
        .collect()
}

/// The attacks on somebody's land that `Ai::step` asks for: the army that stands beside the stone, and the territory.
pub(crate) fn land_requests(request: &[i32]) -> impl Iterator<Item = (u32, usize)> {
    request.chunks_exact(7).filter(|r| r[0] == game_core::ai::REQ_LAND).map(|r| (r[1] as u32, r[2] as usize))
}

/// The first of these places that a road leads to from the player's village; the first of all when there is none.
fn reached(player: &mut World, spots: &[(i32, i32)]) -> Option<(i32, i32)> {
    let way = |&&(x, z): &&(i32, i32)| player.link_exists(x as f32, z as f32) || player.link_village(x as f32, z as f32) == 0;
    spots.iter().find(way).or(spots.first()).copied()
}

/// The village sites of a world, nearest the centre first (as main.ts sorts them).
#[cfg(test)]
pub fn sorted_sites(seed: u64) -> Vec<(f32, f32)> {
    let mut sites: Vec<(f32, f32)> = game_core::village_sites(seed)
        .chunks_exact(2)
        .map(|s| (s[0], s[1]))
        .collect();
    sites.sort_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1)));
    sites
}

fn site_origin(site: (f32, f32)) -> (i32, i32) {
    let round = |v: f32| (f64::from(v) + 0.5).floor() as i32;
    (round(site.0), round(site.1))
}

pub struct Rival {
    pub name: &'static str,
    key: String,
    pub tag: i32,
    pub world: Town,
    lord: Lord,
    /// The last battle report seen in this village (the player's armies fight here).
    report_seq: i32,
    /// Which computer village of this game it is, counting all there have been.
    number: usize,
    /// The player's tick when it was founded: its own calendar starts there.
    born: u64,
    /// Since when it has looked hopeless, and when it fell, on the player's calendar.
    failing: Option<u64>,
    fallen: Option<u64>,
    /// What was last seen of its town (campaign/belfries.rs); none until the first look.
    tower: Option<belfries::Seen>,
}

impl Rival {
    pub fn origin(&self) -> (f32, f32) {
        (self.world.origin_x() as f32, self.world.origin_y() as f32)
    }

    /// Its own flag, or one made from its name that is always the same (main.ts `computerFlag`).
    pub fn flag(&self) -> crate::flag::Flag {
        crate::flag::Flag::unpack(self.world.style())
            .unwrap_or_else(|| crate::flag::Flag::of_key(&self.key))
    }

    /// Whether only its ruins are left.
    pub fn is_ruin(&self) -> bool {
        self.fallen.is_some()
    }
}

/// Whether this one has marched on a village of late (it remembers that for sixty days).
fn attacked_by(world: &World, tag: i32) -> bool {
    grudge(world, tag).is_some()
}

/// For how many days a village still remembers that this one marched on it.
fn grudge(world: &World, tag: i32) -> Option<i32> {
    let feelings = world.opinion_flat(tag);
    let mut attacks = feelings.chunks_exact(3).filter(|feeling| feeling[0] == i32::from(game_core::OP_ATTACKED));
    attacks.next().map(|feeling| feeling[2])
}

/// Whether nothing will come of a computer village any more.
pub(crate) fn hopeless(world: &World) -> bool {
    use crate::ending::{HANDFUL, TOO_FEW, has_fallen};
    let soldiers: u32 = [world.army(), world.away(), world.queued()].iter().flatten().sum();
    has_fallen(world) || world.tick() > SETTLED && world.population() < HANDFUL && soldiers < TOO_FEW
}

/// Where a place lies, seen from the player's village (north is towards smaller y).
fn direction(from: (f32, f32), to: (f32, f32)) -> &'static str {
    let turn = (to.0 - from.0).atan2(from.1 - to.1).to_degrees().rem_euclid(360.0);
    ["north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west"]
        [(turn / 45.0).round() as usize % 8]
}

pub struct Campaign {
    pub rivals: Vec<Rival>,
    my_tag: i32,
    frame: u32,
    report_seq: Option<i32>,
    marches: Vec<NeighbourMarch>,
    /// The royal city, besieged from the player's village.
    pub royal: crate::royal_siege::RoyalSiege,
    /// The city of the Church on its isle: nothing ever changes there.
    pub holy: World,
    /// The Great Harbour on the west coast: nor there.
    pub harbour: World,
    /// The den of the thieves' guild, at the edge of the old land: nor there.
    pub den: World,
    /// The fortress of the free companies.
    pub fort: World,
    seed: u64,
    world_name: String,
    /// What a room with other players needs; a game alone has none.
    room: Option<players::Room>,
    /// All the layouts a computer village can follow, in the order this game takes them.
    layouts: Vec<u32>,
    /// How many computer villages there have been.
    founded: usize,
    /// Where the fallen ones stood, the last one last.
    graves: Vec<(i32, i32)>,
    pace: arrivals::Pace,
    /// The land of lords whom the player brought down, until the player's game takes it over (`conquests`).
    won: Vec<(&'static str, Vec<usize>)>,
    /// The armies on their way to land of the player's, whom the player has heard of: village, army and territory.
    seen_coming: Vec<(i32, u32, u16)>,
    /// What came down from heaven on the neighbours, until the session has seen it.
    pub(crate) signs: Vec<crate::session::faith::Sign>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MarchPurpose {
    Attack,
    /// To stand with an ally's defenders.
    Aid,
    Service { summons: i32 },
}

/// What stands in the place of the summons in the save of an army that goes to help.
const AID_RECORD: i32 = -1;

impl MarchPurpose {
    fn record(self) -> i32 {
        match self {
            Self::Attack => 0,
            Self::Aid => AID_RECORD,
            Self::Service { summons } => summons,
        }
    }

    fn of_record(record: i32) -> Option<Self> {
        match record {
            0 => Some(Self::Attack),
            AID_RECORD => Some(Self::Aid),
            1.. => Some(Self::Service { summons: record }),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct NeighbourMarch {
    army: u32,
    neighbour: usize,
    purpose: MarchPurpose,
}

/// What the player can send a neighbour from the Neighbours panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Errand {
    Envoy,
    TradePact,
    Peace,
    Alliance,
    Marriage,
    Defy,
    War,
    /// A bailiff demands the player's runaway villeins back.
    Reclaim,
    /// Goods: a resource and an amount; a gift asks nothing in return.
    Caravan {
        res: u8,
        amount: i32,
        gift: bool,
    },
}

/// How the player stands with a neighbour.
#[derive(Debug)]
pub struct Standing {
    #[allow(dead_code)] // the panel shows it with what their honour adds
    pub relation: i32,
    pub married: bool,
    pub trade: bool,
    pub peace: bool,
    pub alliance: bool,
    pub at_war: bool,
}

impl Standing {
    /// At war without a treaty that keeps the soldiers at home: they may take land from each other.
    pub fn may_fight(&self) -> bool {
        self.at_war && !self.peace && !self.alliance
    }
}

/// One line of the Neighbours panel.
pub struct NeighbourView {
    pub name: &'static str,
    pub road: f32,
    pub buildings: u32,
    pub people: u32,
    pub soldiers: u32,
    pub standing: Standing,
    pub feelings: Feelings,
    /// The flag it flies.
    pub flag: crate::flag::Flag,
    /// Only its ruins are left.
    pub ruin: bool,
    /// The city a computer lord builds, and what they are busy with.
    pub city: Option<&'static game_core::cities::City>,
    pub focus: Option<game_core::ai::Focus>,
    /// Another player, and whether they are here now.
    pub player: Option<bool>,
}

/// How a neighbour and the player think of each other, and why (main.ts `standing`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Feelings {
    /// The relation with what their honour adds.
    pub relation: i32,
    pub honour: i32,
    pub my_honour: i32,
    /// [reason, value, days left (0: no end)], strongest first.
    pub why: Vec<[i32; 3]>,
    /// Would a war on them now be lawful?
    pub lawful: bool,
}

/// A feudal letter the player can send from the Neighbours panel.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FeudalAction {
    pub label: String,
    pub order: FeudalOrder,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FeudalOrder {
    Letter(u8, i32),
    MusterService,
    OrderPeace(usize),
}

pub(crate) const TITLES: [&str; 4] = ["Lord", "Baron", "Count", "Duke"];

/// Relations at or below this are war (main.ts `WAR_BELOW`).
const WAR_BELOW: i32 = -60;
const HEAR_TREACHERY: u8 = 8;
/// Forty days of service and ten of castle guard (main.ts `standardHomage`).
const STANDARD_HOMAGE: i32 = 40 + 10 * 64;

/// The feudal bond with `tag`, if any: [tag, lord?, terms, ...] (main.ts `feudalBond`).
fn bond(world: &World, tag: i32) -> Option<Vec<i32>> {
    world
        .bonds_flat()
        .chunks_exact(7)
        .find(|row| row[0] == tag)
        .map(<[i32]>::to_vec)
}

fn service_summons(inbox: &[i32], lord: i32) -> Option<(i32, i32)> {
    inbox.chunks_exact(4).find(|row| row[0] == lord && row[1] == 5)
        .map(|row| (row[2], row[3]))
}

/// A computer lord sends soldiers to stand in the player's village (main.ts `computerFeudalAid`).
fn feudal_aid(other: &mut World, player: &mut World, idx: i32, mine: i32, soldiers: u32) -> bool {
    if player.det_ally_flat().contains(&idx) {
        return false;
    }
    let available = other.army();
    let mut units = vec![0; available.len()];
    let mut remaining = soldiers;
    for kind in 0..4.min(available.len()) {
        let n = remaining.min(available[kind] / 2);
        units[kind] = n;
        remaining -= n;
    }
    if remaining > 0 {
        return false;
    }
    let id = other.det_form(&units);
    if id == 0 {
        return false;
    }
    let sent = other.det_send_to(id, mine);
    if sent.is_empty() {
        return false;
    }
    if !player.host_guests(idx, &sent) {
        other.return_refused_army_from(mine, &sent);
        return false;
    }
    true
}

/// What the campaign tells the player.
pub type Say<'a> = &'a mut dyn FnMut(String, Tone);

impl Campaign {
    /// The local player's tag: stable across sessions so treaties and raids stay attributed.
    pub fn local_tag() -> i32 {
        tag_of("native-local-player")
    }

    /// Two computer neighbours for the player's village, at the very beginning.
    #[cfg(test)]
    pub fn new(seed: u64, player: &mut World, world_name: &str, player_name: &str) -> Self {
        let mut campaign = Self::empty(seed, player, world_name, player_name);
        campaign.first_lords(player);
        campaign
    }

    /// The land round the player's village before anybody else lives there.
    pub fn empty(seed: u64, player: &World, world_name: &str, player_name: &str) -> Self {
        let layouts = arrivals::city_order(world_name, player_name);
        Self {
            rivals: Vec::new(),
            my_tag: Self::local_tag(),
            frame: 0,
            report_seq: Some(player.last_report().first().copied().unwrap_or(-1)),
            marches: Vec::new(),
            royal: crate::royal_siege::RoyalSiege::new(seed, player, Self::local_tag()),
            holy: World::holy_city(seed),
            harbour: World::harbour_city(seed),
            den: World::thieves_den(seed),
            fort: World::mercenary_fort(seed),
            seed,
            world_name: world_name.into(),
            room: None,
            layouts,
            founded: 0,
            graves: Vec::new(),
            pace: Default::default(),
            won: Vec::new(),
            seen_coming: Vec::new(),
            signs: Vec::new(),
        }
    }

    /// The two lords who are there from the start.
    pub fn first_lords(&mut self, player: &mut World) {
        while self.rivals.len() < AI_COUNT {
            let spots = self.spots(player, None);
            let Some((x, z)) = reached(player, &spots) else { break };
            let mut world = World::new(self.seed, x, z);
            if player.build_time() {
                world.enable_build_time();
            }
            let rival = self.found(world, 0);
            self.rivals.push(rival);
        }
        self.meet(player);
    }

    /// Roads and borders between the player and those who live round them.
    pub fn meet(&mut self, player: &mut World) {
        self.link(player);
        self.borders(player);
    }

    /// Whoever has land near `hall`, apart from the village `but`: the player's too, unless it is asked for them.
    fn neighbours_of(&self, hall: (f32, f32), but: Option<usize>, player: Option<&World>) -> Vec<Neighbour> {
        let near = |world: &World| world.borders_on(hall);
        let lords = self.rivals.iter().enumerate();
        let lords = lords.filter(|&(at, rival)| Some(at) != but && !rival.is_ruin() && near(&rival.world));
        let lords = lords.map(|(_, rival)| rival.world.as_neighbour(rival.tag));
        lords.chain(player.filter(|&world| near(world)).map(|world| world.as_neighbour(self.my_tag))).collect()
    }

    /// The territories that everybody but the village `but` holds: the player too, unless it is asked for them.
    fn shires_of_others(&self, but: Option<usize>, player: Option<&World>) -> Vec<game_core::shires::Taken> {
        let lords = self.rivals.iter().enumerate().filter(|&(at, rival)| Some(at) != but && !rival.is_ruin());
        let lords = lords.flat_map(|(_, rival)| rival.world.shires_for_others(rival.tag));
        lords.chain(player.into_iter().flat_map(|world| world.shires_for_others(self.my_tag))).collect()
    }

    /// Tells the player's village which land belongs to others.
    pub(crate) fn borders(&self, player: &mut World) {
        let near = self.neighbours_of((player.origin_x() as f32, player.origin_y() as f32), None, None);
        if player.neighbours() != near {
            player.set_neighbours(near);
        }
        let mut taken = self.shires_of_others(None, None);
        taken.extend(self.ceded(player.tick()));
        player.set_shires_taken(taken);
    }

    /// The next computer village, which stands in `world`.
    fn found(&mut self, world: World, born: u64) -> Rival {
        let number = self.founded;
        self.founded += 1;
        let key = ai_key(number);
        let (tag, layout) = (tag_of(&key), self.layout_of(number));
        Rival {
            name: ai_name(&self.world_name, number),
            key,
            tag,
            world: world.into(),
            lord: Lord::Computer(Ai::new(self.seed, number as u32, layout, tag)),
            report_seq: -1,
            number,
            born,
            failing: None,
            fallen: None,
            tower: None,
        }
    }

    /// How many computer villages have fallen in this game.
    pub(crate) fn fallen(&self) -> u32 {
        (self.graves.len() + self.rivals.iter().filter(|rival| rival.is_ruin()).count()) as u32
    }

    pub(crate) fn give_up(&mut self, index: usize, now: u64) -> Option<(i32, i32)> {
        let rival = self.rivals.get_mut(index).filter(|rival| !rival.is_player())?;
        rival.fallen = Some(now);
        Some((rival.world.origin_x(), rival.world.origin_y()))
    }

    /// Watches over the computer villages: one that is lost becomes a ruin, and a few days later another
    /// lord begins somewhere else.
    fn fates(&mut self, player: &mut World, now: u64, say: Say) {
        for index in 0..self.rivals.len() {
            let mine = self.my_tag;
            let rival = &mut self.rivals[index];
            if rival.is_player() {
                continue;
            }
            if rival.world.battle_active() || player.battle_active() && player.battle_tag() == rival.tag {
                continue;
            }
            if let Some(fell) = rival.fallen {
                if now >= fell + EMPTY {
                    self.begin(Some(index), player, now, say);
                }
                continue;
            }
            if !hopeless(&rival.world) {
                rival.failing = None;
                continue;
            }
            if now < *rival.failing.get_or_insert(now) + crate::ending::GRACE {
                continue;
            }
            rival.fallen = Some(now);
            let (tag, name) = (rival.tag, rival.name);
            // Whoever attacked them of late has brought them down.
            if attacked_by(&rival.world, mine) {
                let land = rival.world.shires_for_others(tag).iter().map(|taken| usize::from(taken.shire)).collect();
                self.won.push((name, land));
            }
            // Nobody is left to keep a promise: soldiers go home, treaties and bonds end.
            let ours = rival.world.release_guests(mine);
            if ours.iter().any(|&n| n > 0) {
                player.return_refused_army_from(tag, &ours);
            }
            player.release_guests(tag);
            for kind in 0..3 {
                player.treaty_end(tag, kind);
            }
            player.homage_epoch(tag, 1);
            say(
                format!("{name}'s village has fallen: its hall is lost and its people are leaving. Every treaty and bond with {name} is ended."),
                Tone::Info,
            );
        }
    }

    /// The land of the lords whom the player has brought down since this was last asked, with their names.
    pub(crate) fn conquests(&mut self) -> Vec<(&'static str, Vec<usize>)> {
        std::mem::take(&mut self.won)
    }

    /// Where the next lord could settle, the best places first (`game_core::spots`): well away from everybody, not
    /// where the one of the ruin `leaving` lived, and not in a territory of the player's.
    fn spots(&self, player: &World, leaving: Option<usize>) -> Vec<(i32, i32)> {
        const LOOK_AT: usize = 4;
        let home = (player.origin_x(), player.origin_y());
        let land = game_core::shires::shires(self.seed);
        let free = |at: &(f32, f32)| land.at(at.0, at.1).is_none_or(|j| !player.holds_shire(j));
        let place = |(x, z): (i32, i32)| (x as f32, z as f32);
        let held: Vec<_> = self.rivals.iter().map(Rival::origin).collect();
        let mut graves: Vec<_> = self.graves.iter().copied().map(place).collect();
        graves.extend(leaving.and_then(|index| held.get(index)));
        village_spots(self.seed, self.founded as u64, place(home), &held, &graves, usize::MAX)
            .into_iter()
            .filter(free)
            .take(LOOK_AT)
            .map(site_origin)
            .collect()
    }

    /// Why nothing can be sent to a village that is no more.
    fn stands(&self, index: usize) -> Result<(), String> {
        match self.rivals.get(index) {
            Some(rival) if rival.is_ruin() => {
                Err(format!("{}'s village has fallen: only its ruins are left.", rival.name))
            }
            Some(rival) if rival.is_away() => Err(format!("{} is away.", rival.name)),
            Some(_) => Ok(()),
            None => Err("Choose a neighbour first.".into()),
        }
    }

    /// The roads between the player's village and each neighbour, for the armies of both.
    fn link(&mut self, player: &mut World) {
        let home = (player.origin_x() as f32, player.origin_y() as f32);
        for rival in &mut self.rivals {
            let (x, z) = rival.origin();
            if !player.link_exists(x, z) {
                player.link_village(x, z);
            }
            if !rival.world.link_exists(home.0, home.1) {
                rival.world.link_village(home.0, home.1);
            }
        }
    }

    /// The neighbours catch up with a saved village: they are not part of its history.
    pub fn grow_to(&mut self, player: &World, tick: u64) {
        for index in 0..self.rivals.len() {
            while self.rivals[index].world.tick() + self.rivals[index].born < tick {
                self.tick_ai(index, player);
            }
        }
    }

    /// Lets a computer lord look round before its turn; false for a village without one.
    fn look_round(&mut self, index: usize, player: &World) -> bool {
        let my_tag = self.my_tag;
        // (in the days of the fair he keeps still too)
        let may_march = self.may_march(index, player.tick()) && !player.fair_peace();
        let (tick, hall) = (self.rivals[index].world.tick(), self.rivals[index].origin());
        // (now and then he hears how far the others have come)
        let near = tick.is_multiple_of(20).then(|| self.neighbours_of(hall, Some(index), Some(player)));
        let taken = tick.is_multiple_of(20).then(|| self.shires_of_others(Some(index), Some(player)));
        let enemies = tick.is_multiple_of(20).then(|| Vec::from_iter((may_march && self.standing(player, index).may_fight()).then_some(my_tag)));
        let rival = &mut self.rivals[index];
        let (x, z) = hall;
        let Lord::Computer(ai) = &mut rival.lord else {
            return false;
        };
        if let Some(near) = near.filter(|near| rival.world.neighbours() != near) {
            rival.world.set_neighbours(near);
        }
        if let Some(taken) = taken.filter(|taken| rival.world.shires_taken() != taken) {
            rival.world.set_shires_taken(taken);
        }
        if let Some(enemies) = enemies {
            ai.hear_of_war(enemies);
        }
        if tick.is_multiple_of(60) {
            let home = (player.origin_x() as f32, player.origin_y() as f32);
            let road = ((home.0 - x).hypot(home.1 - z) * 1.15).min(2900.0);
            ai.set_target(home.0, home.1, player.build_radius() as f32, my_tag, road);
            // (whoever must keep still today sees a village that nobody could take)
            let force = player.army().iter().sum::<u32>() + player.guards();
            ai.observe(if may_march { force } else { u32::MAX });
        }
        true
    }

    /// Starts the turn of a computer village on another thread (campaign/turns.rs).
    fn start_turn(&mut self, index: usize, player: &World) {
        if self.look_round(index, player) {
            let rival = &mut self.rivals[index];
            if let Lord::Computer(ai) = &rival.lord {
                rival.world.begin(ai, rival.fallen.is_some());
            }
        }
    }

    /// One turn of a computer village, and what its lord asks for.
    fn tick_ai(&mut self, index: usize, player: &World) -> Vec<i32> {
        if let Some(played) = self.rivals[index].world.played() {
            let rival = &mut self.rivals[index];
            (rival.world, rival.lord) = (played.world.into(), Lord::Computer(played.ai));
            played.request
        } else {
            if !self.look_round(index, player) {
                return Vec::new();
            }
            let rival = &mut self.rivals[index];
            let Lord::Computer(ai) = &mut rival.lord else {
                return Vec::new();
            };
            rival.world.step();
            rival.world.take_events();
            // (nobody gives orders in a ruin)
            if rival.fallen.is_some() {
                return Vec::new();
            }
            ai.step(&mut rival.world)
        }
    }

    /// One tick of every neighbour, after the player's village has stepped.
    pub fn step(&mut self, player: &mut World, say: Say) {
        self.frame = self.frame.wrapping_add(1);
        let now = player.tick();
        self.catch_up(player, say);
        for index in 0..self.rivals.len() {
            if self.rivals[index].is_player() {
                self.rivals[index].follow();
            } else if !self.put_off(index) {
                self.play(index, player, say);
            }
        }
        self.battle_report(player);
        self.bidders(player);
        self.captains(player);
        self.errands_arrived(player, now, say);
        self.armies_arrived(player, say);
        self.attend(player, now, say);
        if now.is_multiple_of(10) {
            self.homage(player, say);
            self.borders(player);
            self.watch_the_borders(player, say);
        }
        if now.is_multiple_of(60) {
            self.place_runaways(player, say);
            self.fates(player, now, say);
            self.arrivals(player, now, say);
            self.belfries(say);
        }
        self.royal.step(player, say);
    }

    /// The tick of one computer village, and what comes of it for the player.
    fn play(&mut self, index: usize, player: &mut World, say: Say) {
        let now = player.tick();
        let asked = self.tick_ai(index, player);
        self.deliveries(index, player, now, say);
        for (army, land) in land_requests(&asked) {
            self.contest(index, player, army, land, say);
        }
        for units in raid_requests(&asked) {
            let kit = self.rivals[index].world.army_kit(&units, player.stone_walls());
            let sent = now >= self.pace.quiet && !player.fair_peace() && self.raid(index, player, units, kit, say);
            if sent {
                self.hold_back(now);
            }
            let rival = &mut self.rivals[index];
            if !sent && let Lord::Computer(ai) = &mut rival.lord {
                rival.world.kit_back(kit);
                ai.refused(&mut rival.world, &units);
            }
        }
        if now.is_multiple_of(DAY) {
            self.present(index, player);
        }
        self.wrath_of_lords(index, player, say);
        self.thieves_of_lords(index, player, say);
        self.away_report(index, player, say);
    }

    /// A neighbour that thinks well of the player may send a gift (`Ai::give`).
    fn present(&mut self, index: usize, player: &World) {
        let road = self.road_to(player, index).min(2900.0);
        let tag = self.my_tag;
        let rival = &mut self.rivals[index];
        if rival.fallen.is_none()
            && let Lord::Computer(ai) = &mut rival.lord
        {
            ai.give(&mut rival.world, tag, road, &player.stocks(), player.population());
        }
    }

    /// Runaway villeins find freedom in the nearest chartered town among the neighbours (main.ts `placeRunaways`).
    fn place_runaways(&mut self, player: &mut World, say: Say) {
        let n = player.manor_runaways();
        if n == 0 || player.battle_active() {
            return;
        }
        let home = (player.origin_x() as f32, player.origin_y() as f32);
        let town = self
            .rivals
            .iter_mut()
            .filter(|r| {
                !r.is_ruin() && !r.is_away() && r.world
                    .realm_flat()
                    .get(13..)
                    .is_some_and(|c| c.contains(&0))
            })
            .map(|r| {
                let (x, z) = r.origin();
                ((x - home.0).hypot(z - home.1), r)
            })
            .filter(|(d, _)| *d < 1500.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, r)| r);
        let Some(town) = town else { return };
        if player.manor_flee(town.tag, n) != 0 {
            return;
        }
        match &mut town.lord {
            Lord::Computer(_) => {
                town.world.manor_harbour(self.my_tag, n);
            }
            Lord::Player(them) => them.peer.mail.send(crate::peers::Deed::Runaways { n }),
        }
        say(
            format!(
                "{n} runaway villein{} found freedom in {}, a chartered town. You may send a bailiff to demand them back.",
                if n == 1 { "" } else { "s" },
                town.name
            ),
            Tone::Bad,
        );
    }

    /// Letters between the player's house and the computer lords: homage, aid, relief and summons (main.ts `pollHomage`).
    fn homage(&mut self, player: &mut World, say: Say) {
        let mine = self.my_tag;
        let guests_due = player.guests_due_flat();
        let liege = player.liege_tag();
        let (mut kin, mut peace, mut excommunicated, mut bishop, mut rebels) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let spouses: Vec<usize> = (0..self.rivals.len())
            .filter(|&i| player.married_to(self.rivals[i].tag))
            .collect();
        for rival in &self.rivals {
            let (tag, other) = (rival.tag, &rival.world);
            if other.feudal_excommunicated() {
                excommunicated.push(tag);
            }
            if other.bishop_vassal() {
                bishop.push(tag);
            }
            if other.war_lawful(-1) >= 0 {
                rebels.push(tag);
            }
            if player.feudal_peace_broken(tag) {
                continue;
            }
            if spouses
                .iter()
                .any(|&s| self.rivals[s].world.married_to(tag))
            {
                kin.push(tag);
            }
            if liege != -1 && liege == other.liege_tag() {
                peace.push(tag);
            }
        }
        for (kind, mut tags) in [
            (1, kin),
            (2, peace),
            (3, excommunicated),
            (4, bishop),
            (5, rebels),
        ] {
            tags.sort_unstable();
            tags.dedup();
            tags.truncate(64);
            player.feudal_relatives(kind, &tags);
        }
        for index in 0..self.rivals.len() {
            let distance = self.road_to(player, index);
            let rival = &mut self.rivals[index];
            let (idx, name) = (rival.tag, rival.name);
            player.homage_epoch(idx, rival.peer().map_or(0, |peer| peer.epoch));
            // (a player's letters are read when their village comes)
            if !rival.is_player() {
                read_letters(player, &rival.world, idx, mine, name, say);
            }
            let hostages = player.hostage_flat();
            for h in hostages.chunks_exact(3) {
                if h[0] == idx && h[2] != 0 && !player.has_treaty(idx, 1) {
                    player.homage_send(idx, 23, h[1], distance);
                }
            }
            let inbox = player.homage_inbox();
            for row in inbox.chunks_exact(4) {
                if row[0] == idx && row[1] == 25 && rival.world.fief_raider(mine, row[2] as u32) {
                    player.homage_send(idx, 26, row[2], distance);
                }
            }
            if bond(player, idx).is_some_and(|b| b[1] != 0) {
                player.homage_send(idx, 28, player.realm_flat()[4], distance);
            }
            for row in inbox.chunks_exact(4) {
                if row[0] == idx && row[1] == 11 {
                    player.homage_send(idx, 27, row[2], distance);
                }
            }
            if let Lord::Player(them) = &mut rival.lord {
                them.peer.recall |= guests_due.contains(&idx) && them.peer.hosting;
                continue;
            }
            if guests_due.contains(&idx) && !player.battle_active() {
                let back = player.release_guests(idx);
                if back.iter().any(|&n| n > 0) {
                    rival.world.return_refused_army_from(mine, &back);
                    say(
                        format!("{name}'s soldiers are on their way home."),
                        Tone::Info,
                    );
                }
            }
            let other: &mut World = &mut rival.world;
            if other.guests_due_flat().contains(&mine) && !other.battle_active() {
                let back = other.release_guests(mine);
                if back.len() <= 6 && back.iter().any(|&n| n > 0) {
                    player.return_refused_army_from(idx, &back);
                }
            }
            let ours = player.homage_letters(idx, other.homage_seen(mine));
            for letter in ours.chunks_exact(3) {
                if !other.homage_receive(mine, letter[0], letter[1] as u8, letter[2]) {
                    break;
                }
            }
            let theirs = other.homage_inbox();
            for row in theirs.chunks_exact(4) {
                let (from, kind, terms) = (row[0], row[1], row[2]);
                if from != mine {
                    continue;
                }
                if (kind == 1 || kind == 2)
                    && other.relation_with_honour(mine, player.honour()) >= 0
                    && (kind == 1 || player.liege_tag() != idx)
                {
                    other.homage_send(mine, kind as u8 + 2, terms, distance);
                }
                if kind == 5 {
                    let willing = other.honour() >= 40 && other.relation(mine) >= 20;
                    if willing && feudal_aid(other, player, idx, mine, (terms >> 6) as u32) {
                        say(
                            format!("{name} sends soldiers to stand with you."),
                            Tone::Good,
                        );
                        other.homage_send(mine, 20, 0, distance);
                    } else if !other.homage_send(mine, 6, 0, distance) && !willing {
                        other.homage_send(mine, 7, 0, distance);
                    }
                }
                if kind == 8 && player.battle_active() && feudal_aid(other, player, idx, mine, 5) {
                    say(
                        format!("{name} sends 5 soldiers to stand with you."),
                        Tone::Good,
                    );
                    other.homage_send(mine, 15, 0, distance);
                }
                if kind == 9 {
                    other.homage_send(mine, 13, terms, distance);
                }
                if kind == 11 {
                    other.homage_send(mine, 27, terms, distance);
                }
                if kind == 18 {
                    other.homage_send(mine, 19, 0, distance);
                }
                if kind == 25 && player.fief_raider(idx, terms as u32) {
                    other.homage_send(mine, 26, terms, distance);
                }
            }
            let day = other.tick() / game_core::DAY;
            match bond(other, mine) {
                Some(b) if b[1] != 0 => {
                    if other.battle_active() {
                        other.homage_send(mine, 8, 0, distance);
                    }
                    other.homage_send(mine, 28, other.realm_flat()[4], distance);
                    let relief = other.feudal_relief(mine);
                    if relief != 0 {
                        other.homage_send(mine, 29, i32::from(relief), distance);
                    }
                    if other.opinion_flat(mine).chunks_exact(3).any(|o| o[0] == 25)
                        && other.war_lawful_now(mine)
                    {
                        other.journey_start(JK_DEFY as u8, mine, 0, distance);
                    }
                }
                Some(b) => {
                    if day > 0 && day.is_multiple_of(10) {
                        other.homage_send(
                            mine,
                            5,
                            (b[2] & 63).min(5) + 64 * ((b[2] >> 6) & 127).min(5),
                            distance,
                        );
                    }
                    let next = player.realm_flat()[4] + 1;
                    let needed = [0, 150, 350, 700].get(next as usize).copied();
                    if other.relation(mine) >= 20
                        && needed.is_some_and(|needed| player.realm_flat()[5] >= needed)
                    {
                        other.homage_send(mine, 10, next, distance);
                    }
                }
                None => {
                    if day >= 5
                        && player.realm_flat()[5] > other.realm_flat()[5] + 40
                        && player.liege_tag() != idx
                    {
                        other.homage_send(mine, 1, STANDARD_HOMAGE, distance);
                    }
                }
            }
        }
    }

    /// How the player stands with neighbour `index`.
    pub fn standing(&self, player: &World, index: usize) -> Standing {
        let tag = self.rivals[index].tag;
        let row = player
            .relations_flat()
            .chunks_exact(4)
            .find(|row| row[0] == tag)
            .map_or([tag, 0, 0, 0], |row| [row[0], row[1], row[2], row[3]]);
        Standing {
            relation: row[1],
            married: row[2] == 1,
            trade: row[3] & 1 != 0,
            peace: row[3] & 2 != 0,
            alliance: row[3] & 4 != 0,
            at_war: !player.feudal_peace(tag) && row[1] <= WAR_BELOW,
        }
    }

    fn feelings(&self, player: &World, index: usize) -> Feelings {
        let rival = &self.rivals[index];
        let honour = rival.world.honour();
        let mut why: Vec<[i32; 3]> = player
            .opinion_flat(rival.tag)
            .chunks_exact(3)
            .map(|row| [row[0], row[1], row[2]])
            .collect();
        let relation = player.relation_with_honour(rival.tag, honour);
        let from_honour = (honour.clamp(0, 100) - 50) / 5;
        if from_honour != 0 {
            why.push([10, from_honour, 0]);
        }
        why.sort_by_key(|[_, value, _]| -value.abs());
        Feelings {
            relation,
            honour,
            my_honour: player.honour(),
            why,
            lawful: player.war_lawful_now(rival.tag),
        }
    }

    /// An ally, or a lord or vassal: its soldiers and ours may stand with each other (main.ts `isAlly`).
    pub fn is_ally(&self, player: &World, index: usize) -> bool {
        self.standing(player, index).alliance || bond(player, self.rivals[index].tag).is_some()
    }

    /// The neighbour's side of a trade pact and an alliance, for a picture. Returns its tag.
    pub(crate) fn endear(&mut self, index: usize, player: &mut World, by: i32) {
        if let Some(rival) = self.rivals.get(index) {
            player.rel_add(rival.tag, by);
        }
    }

    pub(crate) fn befriend(&mut self, index: usize) -> i32 {
        let mine = self.my_tag;
        let rival = &mut self.rivals[index];
        rival.world.rel_add(mine, 70);
        rival.world.treaty_set(mine, 0, 30);
        rival.world.treaty_set(mine, 2, 30);
        rival.tag
    }

    /// Sends the soldiers an ally has here home (main.ts `sendGuestsHome`).
    pub fn send_guests_home(&mut self, player: &mut World, index: usize) -> Result<String, String> {
        if self.rivals[index].is_player() {
            return self.part_with_players(player, index);
        }
        let my_tag = self.my_tag;
        let rival = &mut self.rivals[index];
        let back = player.release_guests(rival.tag);
        if back.iter().any(|&n| n > 0) {
            rival.world.return_refused_army_from(my_tag, &back);
            Ok(format!("{}'s soldiers are on their way home.", rival.name))
        } else if player.battle_active() {
            Err(format!("{}'s soldiers are fighting: they can leave when it is over.", rival.name))
        } else {
            Err(format!("{} has no soldiers in your village.", rival.name))
        }
    }

    /// Calls the player's soldiers home from an ally's village (main.ts `recallAid`; a computer lord
    /// lets them go at once).
    pub fn recall_aid(&mut self, player: &mut World, index: usize) -> Result<String, String> {
        if self.rivals[index].is_player() {
            return self.recall_from_player(index);
        }
        let my_tag = self.my_tag;
        let rival = &mut self.rivals[index];
        let back = rival.world.release_guests(my_tag);
        if back.iter().any(|&n| n > 0) {
            player.return_refused_army_from(rival.tag, &back);
            Ok(format!("Your soldiers leave {} and come home.", rival.name))
        } else if rival.world.battle_active() {
            Err(format!("Your soldiers at {} are fighting: they can leave when it is over.", rival.name))
        } else {
            Err(format!("You have no soldiers at {}.", rival.name))
        }
    }

    /// Marches an army to an ally's village, to stand with its defenders (main.ts `doAssistSelected`).
    pub fn assist(
        &mut self,
        player: &mut World,
        army: u32,
        index: usize,
    ) -> Result<String, String> {
        let name = self.rivals[index].name;
        if !self.is_ally(player, index) {
            return Err(format!("You are not allied with {name}."));
        }
        self.march_to_neighbour(player, army, index, MarchPurpose::Aid)
            .map(|_| format!("Your army sets out to help {name}."))
    }

    /// What the player can see of every neighbour.
    pub fn views(&self, player: &World) -> Vec<NeighbourView> {
        (0..self.rivals.len())
            .map(|index| {
                let rival = &self.rivals[index];
                NeighbourView {
                    name: rival.name,
                    road: self.road_to(player, index),
                    buildings: rival.world.building_count(),
                    people: rival.world.population(),
                    soldiers: rival.world.army().iter().sum::<u32>() + rival.world.guards(),
                    standing: self.standing(player, index),
                    feelings: self.feelings(player, index),
                    flag: rival.flag(),
                    ruin: rival.is_ruin(),
                    city: rival.city(),
                    focus: rival.focus(),
                    player: rival.is_player().then_some(!rival.is_away()),
                }
            })
            .collect()
    }

    /// The feudal standing with a neighbour and the letters the player can send them (main.ts `feudalRealmHtml`).
    pub fn feudal(&self, player: &World, index: usize) -> (String, Vec<FeudalAction>) {
        let rival = &self.rivals[index];
        let (tag, their) = (rival.tag, &rival.world);
        let mine = self.my_tag;
        let bonds: Vec<Vec<i32>> = player
            .bonds_flat()
            .chunks_exact(7)
            .map(<[i32]>::to_vec)
            .collect();
        let inbox = player.homage_inbox();
        let fiefs: Vec<Vec<i32>> = player
            .fiefs_flat()
            .chunks_exact(3)
            .map(<[i32]>::to_vec)
            .collect();
        let mut actions = Vec::new();
        let mut add = |label: String, kind: u8, arg: i32| {
            actions.push(FeudalAction { label, order: FeudalOrder::Letter(kind, arg) });
        };
        let title = |rank: i32| TITLES.get(rank.max(0) as usize).copied().unwrap_or("Lord");
        let mut description = format!(
            "{} {} | honour {}",
            title(their.realm_flat()[4]),
            rival.name,
            their.honour()
        );
        match bonds.iter().find(|b| b[0] == tag) {
            None => {
                if player.liege_tag() == -1 && their.liege_tag() != mine {
                    add("Offer homage".into(), 1, STANDARD_HOMAGE);
                }
                if their.liege_tag() == -1 && player.liege_tag() != tag {
                    add("Invite to do homage".into(), 2, STANDARD_HOMAGE);
                }
                add("Offer simple homage".into(), 1, STANDARD_HOMAGE + 16384);
                for kind in player.homage_offers(tag) {
                    add(
                        if kind == 1 {
                            "Withdraw offer"
                        } else {
                            "Withdraw invitation"
                        }
                        .into(),
                        31,
                        i32::from(kind),
                    );
                }
            }
            Some(b) => {
                let lord = b[1] != 0;
                description.push_str(&format!(
                    " | {} | {} service days, {} soldiers | {} days served",
                    if lord { "your lord" } else { "your vassal" },
                    b[2] & 63,
                    (b[2] >> 6) & 127,
                    b[4]
                ));
                if lord {
                    if player.battle_active() {
                        add("Ask for protection".into(), 8, 0);
                    }
                    add("Ask consent to marry".into(), 18, 0);
                    let relief = i32::from(player.feudal_relief(tag));
                    if relief != 0 {
                        add(format!("Pay relief ({} gold)", relief * 15), 29, relief);
                    }
                } else {
                    if player.aid_available() {
                        add("Ask for aid (50 gold)".into(), 9, 50);
                    }
                    add(
                        "Summon for five days".into(),
                        5,
                        (b[2] & 63).min(5) + 64 * ((b[2] >> 6) & 127).min(5),
                    );
                    if b[6] != 0 {
                        add("Forfeit title (costs vassal 30 honour)".into(), 12, 0);
                    }
                    let next = their.realm_flat()[4] + 1;
                    if next < player.realm_flat()[4] {
                        add(format!("Grant {}", title(next)), 10, next);
                    }
                    for f in &fiefs {
                        if f[1] != 0 && f[2] == 0 && f[1] != 3 {
                            add(format!("Grant fief {}", f[0] + 1), 16, f[0]);
                        }
                    }
                }
            }
        }
        for f in &fiefs {
            if f[1] != 0 && f[2] == tag {
                add(
                    format!("Reclaim fief {} (-15 honour without felony)", f[0] + 1),
                    17,
                    f[0],
                );
            }
        }
        for f in their.fiefs_flat().chunks_exact(3) {
            if f[2] == 0 && player.fief_raider(tag, f[0] as u32) {
                add(format!("Raid fief {}", f[0] + 1), 25, f[0]);
            }
        }
        if player.married_to(tag) {
            add("Send dowry (50 gold)".into(), 24, 50);
        }
        let hostages = player.hostage_flat();
        if let Some(h) = hostages.chunks_exact(3).find(|h| h[0] == tag && h[2] == 0) {
            description.push_str(&format!(" | {} hostage(s) pledged", h[1]));
        } else if player.has_treaty(tag, 1) {
            add("Pledge one soldier as a hostage".into(), 22, 1);
        }
        for row in inbox.chunks_exact(4).filter(|row| row[0] == tag) {
            let (kind, arg) = (row[1], row[2]);
            match kind {
                1 | 2 => {
                    description.push_str(&format!(
                        "\n{} {} for {} days' service and {} soldiers.",
                        rival.name,
                        if kind == 1 {
                            "offers you homage"
                        } else {
                            "invites you to do homage"
                        },
                        arg & 63,
                        (arg >> 6) & 127
                    ));
                    add("Accept homage terms".into(), kind as u8 + 2, arg);
                    add("Decline homage".into(), 30, kind);
                }
                5 => {
                    description.push_str(&format!(
                        "\nYour lord summons {} soldiers for {} days.",
                        arg >> 6,
                        arg & 63
                    ));
                    add(
                        format!(
                            "Pay {} gold scutage (+1 honour)",
                            2 * (arg & 63) * (arg >> 6)
                        ),
                        6,
                        0,
                    );
                    add("Refuse summons (-15 honour)".into(), 7, 0);
                }
                8 => description.push_str("\nProtection requested."),
                9 => add(format!("Pay aid of {arg} gold (+1 honour)"), 13, arg),
                11 => description.push_str("\nYour lord calls for peace with a fellow vassal."),
                18 => add("Consent to marriage".into(), 19, 0),
                _ => {}
            }
        }
        if let Some((terms, summons)) = service_summons(&inbox, tag)
            && !self.service_marching(player, index, summons)
        {
            actions.push(FeudalAction {
                label: format!("Muster service ({} soldiers)", terms >> 6),
                order: FeudalOrder::MusterService,
            });
        }
        for (other, neighbour) in self.rivals.iter().enumerate() {
            if self.vassal_dispute(player, index, other) {
                actions.push(FeudalAction {
                    label: format!("Order peace with {}", neighbour.name),
                    order: FeudalOrder::OrderPeace(other),
                });
            }
        }
        (description, actions)
    }

    fn vassal_dispute(&self, player: &World, first: usize, second: usize) -> bool {
        let (Some(a), Some(b)) = (self.rivals.get(first), self.rivals.get(second)) else {
            return false;
        };
        first != second
            && bond(player, a.tag).is_some_and(|terms| terms[1] == 0)
            && bond(player, b.tag).is_some_and(|terms| terms[1] == 0)
            && ((a.world.war_lawful(b.tag) >= 0 && !a.world.has_treaty(b.tag, game_core::TREATY_PEACE))
                || (b.world.war_lawful(a.tag) >= 0 && !b.world.has_treaty(a.tag, game_core::TREATY_PEACE)))
    }

    pub fn arbitrate(&self, player: &mut World, first: usize, second: usize) -> Result<String, String> {
        if !self.vassal_dispute(player, first, second) {
            return Err("Both villages must be your vassals and have an open dispute.".into());
        }
        let (a, b) = (&self.rivals[first], &self.rivals[second]);
        let first_distance = self.road_to(player, first);
        let second_distance = self.road_to(player, second);
        if !player.homage_order_peace(a.tag, b.tag, first_distance, second_distance) {
            return Err("The peace orders could not be sent. Check for an order already on its way.".into());
        }
        Ok(format!("Heralds set out to order peace between {} and {}.", a.name, b.name))
    }

    /// Sends a feudal letter to a neighbour (main.ts `sendFeudal`).
    pub fn send_letter(
        &mut self,
        player: &mut World,
        index: usize,
        kind: u8,
        arg: i32,
    ) -> Result<String, String> {
        self.stands(index)?;
        let distance = self.road_to(player, index);
        let rival = &self.rivals[index];
        if player.homage_send(rival.tag, kind, arg, distance) {
            Ok(format!("Your herald sets out for {}.", rival.name))
        } else {
            Err("The herald cannot be sent with those terms now.".into())
        }
    }

    /// The length of the road to a neighbour (main.ts `roadTo`).
    pub(crate) fn road_to(&self, player: &World, index: usize) -> f32 {
        let (x, z) = self.rivals[index].origin();
        let points = player.link_points(x, z);
        let length: f32 = points
            .chunks_exact(2)
            .collect::<Vec<_>>()
            .windows(2)
            .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
            .sum();
        let straight = (x - player.origin_x() as f32).hypot(z - player.origin_y() as f32);
        (if length > 1.0 { length } else { straight }).min(2900.0)
    }

    /// Sends an envoy, an offer, a herald or a caravan along the road (main.ts `doTrade`).
    pub fn send(
        &mut self,
        player: &mut World,
        index: usize,
        errand: Errand,
    ) -> Result<String, String> {
        self.stands(index)?;
        let distance = self.road_to(player, index);
        let rival = &self.rivals[index];
        let (tag, name) = (rival.tag, rival.name);
        if let Errand::Caravan { res, amount, gift } = errand {
            let kind = if gift { res | 64 } else { res };
            return match player.caravan_send(kind, amount, tag, distance, 0) {
                0 => Ok(format!(
                    "A {} of {amount} {} sets out for {name}.",
                    if gift { "gift caravan" } else { "caravan" },
                    RESOURCE_NAMES.get(res as usize).copied().unwrap_or("goods")
                )),
                -2 => Err("You do not have that much to send.".into()),
                -4 => Err(
                    "The embassy has all its caravans out: upgrade it to send more at once.".into(),
                ),
                -5 => Err("They loathe you too much to take a gift.".into()),
                _ => Err("Cannot send that. Caravans need an embassy.".into()),
            };
        }
        let kind = match errand {
            Errand::TradePact => JK_TRADE,
            Errand::Peace => JK_PEACE,
            Errand::Alliance => JK_ALLIANCE,
            Errand::Envoy => JK_ENVOY,
            Errand::Marriage => JK_MARRIAGE,
            Errand::War => JK_WAR,
            Errand::Defy => JK_DEFY,
            Errand::Reclaim => JK_RECLAIM,
            Errand::Caravan { .. } => unreachable!(),
        };
        let days = match kind {
            JK_TRADE | JK_PEACE | JK_ALLIANCE => 30,
            JK_RECLAIM => player.manor_fled_to(tag) as i32,
            _ => 0,
        };
        if kind == JK_RECLAIM && days == 0 {
            return Err(format!("None of your runaway villeins are in {name}."));
        }
        let unlawful = kind == JK_WAR && !player.war_lawful_now(tag);
        // (a friend waits at the screen for this letter: it goes with fresh horses at every inn, and
        // is there in minutes instead of a quarter of an hour)
        let distance = if self.room.is_some() { distance / 8.0 } else { distance };
        match player.journey_start(kind as u8, tag, days, distance) {
            0 => Ok(on_the_road(player, kind, tag, match kind {
                JK_ENVOY => format!("An envoy with gifts sets out for {name}."),
                JK_MARRIAGE => format!("A wedding party sets out for {name}."),
                JK_RECLAIM => format!(
                    "Your bailiff rides to {name} to demand {days} runaway villein{} back.",
                    if days == 1 { "" } else { "s" }
                ),
                JK_WAR => format!(
                    "A herald with your declaration of war rides for {name}.{}",
                    if unlawful {
                        " You have not defied them: unless a defiance is in force when he arrives, this is war without defiance (honour -25)."
                    } else {
                        ""
                    }
                ),
                JK_DEFY => format!(
                    "A herald rides to {name} with your defiance. When he arrives your treaties and marriage with them end, and a war a day later is lawful."
                ),
                _ => format!(
                    "Envoys set out for {name} to offer {} for {days} days.",
                    match kind {
                        JK_ALLIANCE => "an alliance",
                        JK_PEACE => "peace",
                        _ => "a trade pact",
                    }
                ),
            })),
            code => Err(match code {
                -7 if kind == JK_DEFY => "A herald with your defiance is already on his way.",
                -7 if kind == JK_RECLAIM => "A bailiff is already on his way there.",
                -8 => "The embassy has all its parties out: wait for one to arrive, or upgrade the embassy.",
                -7 => "One of those is already on its way.",
                -20 => "An envoy went recently: wait a few days.",
                -21 => "They do not like you enough yet. Send envoys first.",
                -6 if kind == JK_ENVOY => "An envoy costs 20 gold.",
                -6 => "A wedding costs 150 gold.",
                -1 if kind == JK_MARRIAGE => "You are already married into that house.",
                -22 if kind == JK_ALLIANCE => "They will not ally with you yet: you need a trade pact and warm relations.",
                -22 if kind == JK_TRADE => "They do not like you enough for a trade pact yet. Send an envoy.",
                -22 => "They will not make peace with you.",
                _ => "Cannot send that now. Diplomacy needs an embassy.",
            }
            .into()),
        }
    }

    /// Our errands and caravans that reached a neighbour: it answers (main.ts `pollTrade`, `aiAnswers`, `aiTakesGoods`).
    fn errands_arrived(&mut self, player: &mut World, now: u64, say: Say) {
        let my_tag = self.my_tag;
        let delivered = player.take_delivered();
        for d in delivered.chunks_exact(3) {
            let (res, amount, to) = (d[0], d[1], d[2]);
            if self.goods_to_player(to, res as u8, amount) {
                continue;
            }
            let Some(rival) = self.rivals.iter_mut().find(|r| r.tag == to && !r.is_ruin() && !r.is_away()) else {
                if player.caravan_returned(res as u8, amount, to) {
                    say("Your caravan found nobody there and came home with its goods.".into(), Tone::Info);
                }
                continue;
            };
            let paid = rival.world.receive_goods_from(res as u8, amount, my_tag);
            if paid < 0 {
                goods_refused(player, rival.name, rival.tag, res as u8, amount, say);
            } else {
                goods_paid(player, rival.name, rival.tag, res as u8, amount, paid, say);
            }
        }
        let arrived = player.take_arrivals();
        for a in arrived.chunks_exact(4) {
            let (kind, tag, days, at) = (a[0], a[1], a[2], a[3]);
            if now.saturating_sub(at.max(0) as u64) > 40 {
                continue;
            }
            let Some(index) = self.rivals.iter().position(|r| r.tag == tag && !r.is_ruin()) else {
                continue;
            };
            let name = self.rivals[index].name;
            let treachery = kind == JK_WAR && player.war_lawful(tag) == 0;
            let text = match kind {
                JK_DEFY => format!(
                    "Your herald reached {name} with your defiance: your treaties and marriage with them are ended."
                ),
                JK_TRADE => format!("Your trade pact reached {name}."),
                JK_PEACE => format!("Your offer of peace reached {name}."),
                JK_ALLIANCE => format!("Your offer of an alliance reached {name}."),
                JK_ENVOY => format!("Your envoy and his gifts reached {name}."),
                JK_MARRIAGE => format!("The wedding party reached {name}: your houses are joined."),
                JK_RECLAIM => {
                    format!("Your bailiff reached {name} and demands your runaway villeins back.")
                }
                _ => format!("Your herald reached {name}: war is declared."),
            };
            say(
                if treachery {
                    format!(
                        "{text} It was war without defiance: your honour falls to {}.",
                        player.honour()
                    )
                } else {
                    text
                },
                if matches!(kind, JK_WAR | JK_DEFY) {
                    Tone::Bad
                } else {
                    Tone::Good
                },
            );
            if treachery {
                for (other, rival) in self.rivals.iter_mut().enumerate() {
                    if other == index {
                        continue;
                    }
                    match &mut rival.lord {
                        Lord::Computer(_) => {
                            rival.world.hear(HEAR_TREACHERY, my_tag, false);
                        }
                        Lord::Player(them) => them.peer.mail.send(crate::peers::Deed::Treachery),
                    }
                }
            }
            if self.rivals[index].is_player() {
                self.errand_to_player(index, kind, days, player, say);
                continue;
            }
            if matches!(kind, JK_WAR | JK_DEFY | JK_MARRIAGE) {
                continue;
            }
            let rival = &mut self.rivals[index];
            if kind <= JK_ALLIANCE {
                if rival
                    .world
                    .treaty_acceptable_with(my_tag, kind as u8, player.honour())
                    && rival
                        .world
                        .treaty_set(my_tag, kind as u8, days.max(0) as u32)
                {
                    say(format!("{name} accepts."), Tone::Good);
                } else {
                    player.treaty_end(tag, kind as u8);
                    say(format!("{name} turned the offer down."), Tone::Info);
                }
            } else if kind == JK_ENVOY {
                rival.world.hear(kind as u8, my_tag, false);
            } else if kind == JK_RECLAIM {
                let w = &mut rival.world;
                let held = w
                    .manor_harboured(my_tag)
                    .saturating_sub(w.manor_gave_back(my_tag));
                let n = (days.max(0) as u32)
                    .min(held)
                    .min(player.manor_fled_to(tag));
                if n > 0 && w.manor_would_return(my_tag) && w.manor_give_back(my_tag, n) == 0 {
                    if player.manor_got_back(tag, n) == 0 {
                        say(
                            format!(
                                "{name} sends {n} runaway villein{} home.",
                                if n == 1 { "" } else { "s" }
                            ),
                            Tone::Good,
                        );
                    }
                } else {
                    w.manor_keep(my_tag, days.max(0) as u32);
                    say(
                        if n > 0 {
                            format!(
                                "{name} keeps your runaway villeins and sends your bailiff home empty-handed."
                            )
                        } else {
                            format!("Your runaway villeins are no longer in {name}.")
                        },
                        if n > 0 { Tone::Bad } else { Tone::Info },
                    );
                }
            }
        }
    }

    /// Sends a field army against a neighbour: it halts outside their border and attacks on arrival (main.ts `marchOn`).
    pub fn attack(
        &mut self,
        player: &mut World,
        army: u32,
        index: usize,
    ) -> Result<String, String> {
        let standing = self.standing(player, index);
        let rival = &self.rivals[index];
        if !standing.at_war {
            return Err(format!(
                "You are not at war with {}. Declare war on them first.",
                rival.name
            ));
        }
        self.keeps_the_peace(player, index)?;
        self.march_to_neighbour(player, army, index, MarchPurpose::Attack)
    }

    fn service_marching(&self, player: &World, index: usize, summons: i32) -> bool {
        let destination = self.rivals[index].origin();
        let armies = player.det_flat();
        self.marches.iter().any(|march| {
            march.neighbour == index
                && march.purpose == (MarchPurpose::Service { summons })
                && armies.chunks_exact(17).any(|army| {
                    army[0] as u32 == march.army && (army[12], army[13]) == destination
                })
        })
    }

    pub fn muster_service(&mut self, player: &mut World, index: usize) -> Result<String, String> {
        let rival = self.rivals.get(index).ok_or("Choose a neighbour first.")?;
        if player.battle_active() {
            return Err("You cannot muster a service army during a battle.".into());
        }
        let (terms, summons) = service_summons(&player.homage_inbox(), rival.tag)
            .ok_or("There is no service summons from this lord.")?;
        if self.service_marching(player, index, summons) {
            return Err("An army is already marching to answer this summons.".into());
        }
        let available = player.army();
        let fees = player.fiefs_flat().chunks_exact(3)
            .filter(|fief| fief[1] == 3 && fief[2] == 0).count().min(20) as u32;
        let mut units = vec![0; available.len()];
        units[0] = (fees * 4).min(available[0]);
        units[3] = fees.min(available[3]);
        let required = (terms >> 6) as u32;
        let mut remaining = required.saturating_sub(units[0] + units[3]);
        for kind in 0..4 {
            let extra = remaining.min(available[kind] - units[kind]);
            units[kind] += extra;
            remaining -= extra;
        }
        if remaining > 0 {
            return Err(format!("The summons calls for {required} soldiers. Your barracks are short."));
        }
        let army = player.det_form(&units);
        if army == 0 {
            return Err("There is no room to form the service army.".into());
        }
        self.march_to_neighbour(player, army, index, MarchPurpose::Service { summons })
            .map_err(|why| format!("The service army remains at the muster point. {why}"))
    }

    fn march_to_neighbour(
        &mut self,
        player: &mut World,
        army: u32,
        index: usize,
        purpose: MarchPurpose,
    ) -> Result<String, String> {
        self.stands(index)?;
        if player.battle_active() {
            return Err("You cannot march while your own village is under attack.".into());
        }
        let rival = &self.rivals[index];
        let (x, z) = rival.origin();
        let home = (player.origin_x() as f32, player.origin_y() as f32);
        let (dx, dz) = (home.0 - x, home.1 - z);
        let length = dx.hypot(dz).max(1.0);
        let stand = rival.world.build_radius() as f32 + 12.0;
        let (tx, tz) = (x + dx / length * stand, z + dz / length * stand);
        match player.det_march(army, tx, tz, true, x, z) {
            0 => {
                self.marches.retain(|march| march.army != army);
                self.marches.push(NeighbourMarch { army, neighbour: index, purpose });
                Ok(match purpose {
                    MarchPurpose::Attack => format!("Your army marches on {}.", rival.name),
                    MarchPurpose::Aid => format!("Your army sets out to help {}.", rival.name),
                    MarchPurpose::Service { .. } => format!("Your service army marches to {}.", rival.name),
                })
            }
            -3 => Err("Siege engines need infantry to clear a way.".into()),
            -5 => Err("The water is too wide to cross.".into()),
            _ => Err("No route there.".into()),
        }
    }

    /// Armies that reached a neighbour's border go in (main.ts `checkArrivals`, `attackAway`).
    fn armies_arrived(&mut self, player: &mut World, say: Say) {
        let my_tag = self.my_tag;
        if self.marches.is_empty() {
            return;
        }
        let armies = player.det_flat();
        let mut arrived = Vec::new();
        self.marches.retain(|march| {
            let (x, z) = self.rivals[march.neighbour].origin();
            let Some(army) = armies.chunks_exact(17).find(|army| {
                army[0] as u32 == march.army && (army[12], army[13]) == (x, z)
            }) else {
                return false;
            };
            if army[8] == 5.0 {
                arrived.push(*march);
                false
            } else {
                true
            }
        });
        for NeighbourMarch { army: id, neighbour: index, purpose } in arrived {
            if self.rivals[index].is_away() {
                player.det_halt(id);
                say(
                    format!("{} is away. Your army halts outside the village.", self.rivals[index].name),
                    Tone::Info,
                );
                continue;
            }
            if let MarchPurpose::Service { summons } = purpose {
                self.service_arrived(player, id, index, summons, say);
                continue;
            }
            if self.is_ally(player, index) {
                self.help_arrived(player, id, index, say);
                continue;
            }
            if let Err(why) = self.stands(index) {
                player.det_halt(id);
                say(format!("{why} Your army halts outside."), Tone::Info);
                continue;
            }
            let rival = &mut self.rivals[index];
            if purpose == MarchPurpose::Aid {
                // the alliance ended on the way: that is no reason to attack them
                player.det_halt(id);
                say(
                    format!(
                        "You are no longer allied with {}. Your army halts outside the village.",
                        rival.name
                    ),
                    Tone::Info,
                );
                continue;
            }
            if player.feudal_peace(rival.tag) {
                player.det_halt(id);
                say(
                    format!("Your army halts under the peace with {}.", rival.name),
                    Tone::Info,
                );
                continue;
            }
            let sent = player.det_attack_to(id, rival.tag);
            if sent.is_empty() {
                continue;
            }
            let home = (player.origin_x() as f32, player.origin_y() as f32);
            let (x, z) = rival.origin();
            let angle = (home.1 - z).atan2(home.0 - x);
            let kit = player.army_kit(&sent, rival.world.stone_walls());
            if let Lord::Player(them) = &mut rival.lord {
                them.attack(&sent, kit, player.tick());
                say(format!("Your army stands before {}'s village and attacks!", rival.name), Tone::Good);
                continue;
            }
            if rival.world.start_raid_with(angle, &sent, my_tag, kit) {
                say(
                    format!(
                        "Your army attacks {}'s village and its defences!",
                        rival.name
                    ),
                    Tone::Good,
                );
            } else if rival.world.battle_active()
                && rival.world.battle_tag() == my_tag
                && rival.world.battle_reinforce_with(my_tag, &sent, kit)
            {
                say(
                    format!(
                        "More of your soldiers join the fight at {}'s village.",
                        rival.name
                    ),
                    Tone::Good,
                );
            } else {
                player.return_refused_army_from(rival.tag, &sent);
                player.kit_back(kit);
                say(
                    format!(
                        "{}'s village cannot be attacked just now. Your army comes home.",
                        rival.name
                    ),
                    Tone::Info,
                );
            }
        }
    }

    /// An army that marched to an ally comes to help, not to attack.
    fn help_arrived(&mut self, player: &mut World, id: u32, index: usize, say: Say) {
        let distance = self.road_to(player, index);
        let rival = &mut self.rivals[index];
        let sent = player.det_send_to(id, rival.tag);
        if sent.is_empty() {
            return;
        }
        if let Lord::Player(them) = &mut rival.lord {
            them.help(&sent, 0);
            return;
        }
        if rival.world.host_guests(self.my_tag, &sent) {
            player.homage_send(rival.tag, 20, 0, distance);
            say(
                format!("Your soldiers stand with the defenders of {}.", rival.name),
                Tone::Good,
            );
        } else {
            player.return_refused_army_from(rival.tag, &sent);
            say(
                format!("{} cannot take your soldiers in. They come home.", rival.name),
                Tone::Info,
            );
        }
    }

    fn service_arrived(&mut self, player: &mut World, id: u32, index: usize, summons: i32, say: Say) {
        let distance = self.road_to(player, index);
        let rival = &mut self.rivals[index];
        let active = service_summons(&player.homage_inbox(), rival.tag)
            .is_some_and(|(_, current)| current == summons);
        if !active {
            player.det_halt(id);
            say(
                format!("The summons from {} is closed. Your army halts.", rival.name),
                Tone::Info,
            );
            return;
        }
        let sent = player.det_send_to(id, rival.tag);
        if sent.is_empty() {
            return;
        }
        if let Lord::Player(them) = &mut rival.lord {
            them.help(&sent, summons);
            return;
        }
        if rival.world.host_service_guests(self.my_tag, summons, &sent) {
            player.homage_send(rival.tag, 20, 0, distance);
            say(
                format!("Your soldiers begin their service with {}.", rival.name),
                Tone::Good,
            );
        } else {
            player.return_refused_army_from(rival.tag, &sent);
            say(
                format!("{} cannot take your soldiers in. They come home.", rival.name),
                Tone::Info,
            );
        }
    }

    /// A battle ended in a neighbour's village: if we attacked, our survivors come home with the loot (main.ts `onRivalReport`).
    fn away_report(&mut self, index: usize, player: &mut World, say: Say) {
        let my_tag = self.my_tag;
        let rival = &mut self.rivals[index];
        let report = rival.world.last_report();
        let Some(&seq) = report.first() else { return };
        if seq == rival.report_seq {
            return;
        }
        rival.report_seq = seq;
        if report.len() < 13 + RESOURCES || report[2] != my_tag {
            return;
        }
        let survivors: Vec<u32> = report[6..12].iter().map(|&n| n.max(0) as u32).collect();
        let loot = &report[12..13 + RESOURCES];   // (the last: the dragon of their belfry)
        player.return_army_from(rival.tag, &survivors, loot);
        attack_over(rival.name, report[1] != 0, loot[8], say);
    }

    /// What a neighbour sent the player arrived: offers, envoys and caravans of goods.
    fn deliveries(&mut self, index: usize, player: &mut World, now: u64, say: Say) {
        let my_tag = self.my_tag;
        let rival = &mut self.rivals[index];
        let arrived = rival.world.take_arrivals();
        for a in arrived.chunks_exact(4) {
            // (sent and dated on their own calendar)
            let (kind, to, days, at) = (a[0], a[1], a[2], a[3].max(0) as u64 + rival.born);
            if to != my_tag || now.saturating_sub(at) > 40 {
                continue;
            }
            if kind <= JK_ALLIANCE {
                answer_offer(rival, player, kind, days, say);
                if !player.has_treaty(rival.tag, kind as u8) {
                    rival.world.treaty_end(my_tag, kind as u8);
                }
            } else if !matches!(kind, JK_WAR | JK_DEFY | JK_MARRIAGE) {
                say(arrived_text(kind, rival.name), Tone::Good);
            }
        }
        let delivered = rival.world.take_delivered();
        for d in delivered.chunks_exact(3) {
            let (res, amount, to) = (d[0], d[1], d[2]);
            if to != my_tag {
                continue;
            }
            let paid = player.receive_goods_from(res as u8, amount, rival.tag);
            goods_came(rival.name, res as u8, amount, paid, say);
            if paid < 0 {
                rival.world.caravan_returned(res as u8, amount, my_tag);
            } else {
                rival.world.settle(res as u8, amount, my_tag, paid);
            }
        }
    }

    /// A neighbour's army stands at the border and attacks (main.ts `defendAgainst`). Whether it could.
    fn raid(&mut self, index: usize, player: &mut World, units: [u32; 6], kit: u16, say: Say) -> bool {
        let rival = &self.rivals[index];
        let (x, z) = rival.origin();
        let angle = (z - player.origin_y() as f32).atan2(x - player.origin_x() as f32);
        if player.start_raid_with(angle, &units, rival.tag, kit) {
            say(format!("{} attacks your village!", rival.name), Tone::Bad);
        } else if player.battle_active()
            && player.battle_tag() == rival.tag
            && player.battle_reinforce_with(rival.tag, &units, kit)
        {
            say(
                format!("{} sends more soldiers into the fight!", rival.name),
                Tone::Bad,
            );
        } else {
            return false;
        }
        true
    }

    /// A battle at the player's village ended: a neighbour's survivors go home with the loot.
    fn battle_report(&mut self, player: &World) {
        let report = player.last_report();
        let Some(&seq) = report.first() else { return };
        if self.report_seq == Some(seq) {
            return;
        }
        self.report_seq = Some(seq);
        if report.len() < 13 + RESOURCES || report[2] == 0 {
            return;
        }
        if let Some(rival) = self.rivals.iter_mut().find(|r| r.tag == report[2]) {
            let survivors: Vec<u32> = report[6..12].iter().map(|&n| n.max(0) as u32).collect();
            let loot = &report[12..13 + RESOURCES];
            match &mut rival.lord {
                Lord::Computer(ai) => ai.returned(&mut rival.world, &survivors, loot),
                Lord::Player(them) => them.report(report[1] != 0, &survivors, loot),
            }
        }
    }

    /// The neighbours' worlds and controllers, for the save beside the player's checkpoint.
    pub fn snapshot(&self, tick: u64) -> Vec<u8> {
        if let Some(room) = &self.room {
            return self.room_snapshot(room, tick);
        }
        let mut bytes = Vec::from(&RIVALS_MAGIC_ARRIVALS[..]);
        bytes.extend(tick.to_le_bytes());
        bytes.extend((self.rivals.len() as u32).to_le_bytes());
        bytes.extend(self.pace.next.to_le_bytes());
        bytes.extend(self.pace.quiet.to_le_bytes());
        bytes.extend((self.founded as u32).to_le_bytes());
        bytes.extend((self.graves.len() as u32).to_le_bytes());
        for (x, z) in &self.graves {
            bytes.extend(x.to_le_bytes());
            bytes.extend(z.to_le_bytes());
        }
        for rival in &self.rivals {
            bytes.extend((rival.number as u32).to_le_bytes());
            for tick in [Some(rival.born), rival.failing, rival.fallen] {
                bytes.extend(tick.unwrap_or(NEVER).to_le_bytes());
            }
        }
        for rival in &self.rivals {
            let ai = match &rival.lord {
                Lord::Computer(ai) => ai.snapshot(),
                Lord::Player(_) => Vec::new(),
            };
            for part in [rival.world.snapshot(), ai] {
                bytes.extend((part.len() as u32).to_le_bytes());
                bytes.extend(part);
            }
            bytes.extend(rival.report_seq.to_le_bytes());
        }
        let attacks = self.marches.iter().filter(|march| march.purpose == MarchPurpose::Attack);
        bytes.extend((attacks.clone().count() as u32).to_le_bytes());
        for march in attacks {
            bytes.extend(march.army.to_le_bytes());
            bytes.extend((march.neighbour as u32).to_le_bytes());
        }
        let royal = if self.royal.pristine() {
            Vec::new()
        } else {
            self.royal.world.snapshot()
        };
        bytes.extend((royal.len() as u32).to_le_bytes());
        bytes.extend(royal);
        let marching = self.royal.marching();
        bytes.extend((marching.len() as u32).to_le_bytes());
        for army in marching {
            bytes.extend(army.to_le_bytes());
        }
        // The older sidecar ends here. Service dispatches add fixed-width records.
        for march in &self.marches {
            let summons = match march.purpose {
                MarchPurpose::Attack => continue,
                MarchPurpose::Aid => AID_RECORD,
                MarchPurpose::Service { summons } => summons,
            };
            bytes.extend(march.army.to_le_bytes());
            bytes.extend((march.neighbour as u32).to_le_bytes());
            bytes.extend(summons.to_le_bytes());
        }
        bytes
    }

    /// Restores the neighbours saved at `tick`; None when the file is missing, damaged or of another tick.
    pub fn restore(&mut self, bytes: &[u8], tick: u64) -> Option<()> {
        if self.room.is_some() {
            return self.restore_room(bytes, tick);
        }
        let (magic, mut at) = bytes.split_at_checked(RIVALS_MAGIC.len())?;
        let arrivals = magic == RIVALS_MAGIC_ARRIVALS;
        let fates = arrivals || magic == RIVALS_MAGIC_FATES;
        if !fates && magic != RIVALS_MAGIC {
            return None;
        }
        let mut take = |n: usize| -> Option<&[u8]> {
            let (head, rest) = at.split_at_checked(n)?;
            at = rest;
            Some(head)
        };
        let saved_tick = u64::from_le_bytes(take(8)?.try_into().ok()?);
        let count = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
        if saved_tick != tick || count == 0 || count > MOST_LORDS {
            return None;
        }
        let (mut next, mut quiet) = (0, 0);
        if arrivals {
            next = u64::from_le_bytes(take(8)?.try_into().ok()?);
            quiet = u64::from_le_bytes(take(8)?.try_into().ok()?);
        }
        let (mut founded, mut graves) = (count, Vec::new());
        // (which village each one is, when it was founded, and how it fares)
        let mut lives: Vec<(usize, u64, Option<u64>, Option<u64>)> = (0..count).map(|n| (n, 0, None, None)).collect();
        if fates {
            founded = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
            let many = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
            // each that fell made way for another one
            if founded > 1_000_000 || many + count != founded {
                return None;
            }
            for _ in 0..many {
                let x = i32::from_le_bytes(take(4)?.try_into().ok()?);
                graves.push((x, i32::from_le_bytes(take(4)?.try_into().ok()?)));
            }
            for life in &mut lives {
                let number = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
                let mut when = || Some(u64::from_le_bytes(take(8)?.try_into().ok()?));
                let (born, failing, fallen) = (when()?, when()?, when()?);
                let past = |at: u64| at == NEVER || at <= tick;
                if number >= founded || born > tick || !past(failing) || !past(fallen) {
                    return None;
                }
                *life = (number, born, Some(failing).filter(|at| *at != NEVER), Some(fallen).filter(|at| *at != NEVER));
            }
        }
        let mut restored = Vec::new();
        for life in &lives {
            let len = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
            let world = game_core::world_restore(take(len)?)?;
            let len = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
            let ai = Ai::restore(take(len)?)?;
            let seq = i32::from_le_bytes(take(4)?.try_into().ok()?);
            // (one tick behind is one that still waits for its turn)
            if !(tick.saturating_sub(1)..=tick).contains(&(world.tick() + life.1)) {
                return None;
            }
            restored.push((world, ai, seq));
        }
        let count = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
        let mut marches = Vec::new();
        for _ in 0..count {
            let army = u32::from_le_bytes(take(4)?.try_into().ok()?);
            let index = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
            if index < restored.len() {
                marches.push(NeighbourMarch { army, neighbour: index, purpose: MarchPurpose::Attack });
            }
        }
        let len = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
        let royal = match len {
            0 => None,
            _ => Some(
                game_core::world_restore(take(len)?)
                    .filter(|world| !world.royal_status().is_empty())?,
            ),
        };
        let count = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
        let mut marching = Vec::new();
        for _ in 0..count {
            marching.push(u32::from_le_bytes(take(4)?.try_into().ok()?));
        }
        let services = at.chunks_exact(12);
        if !services.remainder().is_empty() {
            return None;
        }
        for service in services {
            let army = u32::from_le_bytes(service[..4].try_into().ok()?);
            let neighbour = u32::from_le_bytes(service[4..8].try_into().ok()?) as usize;
            let summons = i32::from_le_bytes(service[8..].try_into().ok()?);
            let purpose = match summons {
                AID_RECORD => MarchPurpose::Aid,
                1.. => MarchPurpose::Service { summons },
                _ => continue,
            };
            if neighbour < restored.len() {
                marches.push(NeighbourMarch { army, neighbour, purpose });
            }
        }
        if let Some(world) = royal {
            self.royal = crate::royal_siege::RoyalSiege::with_world(self.seed, world, self.my_tag);
        }
        self.royal.set_marching(marching);
        self.rivals = restored
            .into_iter()
            .zip(lives)
            .map(|((world, ai, seq), life)| {
                let key = ai_key(life.0);
                Rival {
                    name: ai_name(&self.world_name, life.0),
                    tag: tag_of(&key),
                    key,
                    world: world.into(),
                    lord: Lord::Computer(ai),
                    report_seq: seq,
                    number: life.0,
                    born: life.1,
                    failing: life.2,
                    fallen: life.3,
                    tower: None,
                }
            })
            .collect();
        (self.founded, self.graves) = (founded, graves);
        let behind = self.rivals.iter().enumerate().filter(|(_, rival)| rival.world.tick() + rival.born < tick);
        self.pace = arrivals::Pace::resumed(next, quiet, behind.map(|(index, _)| index).collect());
        self.marches = marches;
        Some(())
    }
}

pub(crate) const RESOURCE_NAMES: [&str; RESOURCES] = [
    "wood",
    "planks",
    "stone",
    "clay",
    "bricks",
    "iron ore",
    "iron",
    "gold ore",
    "gold",
    "charcoal",
    "grain",
    "tools",
    "fish",
    "smoked fish",
    "bread",
    "meat",
    "smoked meat",
    "wool",
    "cloth",
];

/// Tells that goods from `name` stand at our gate; `paid` below 0: we sent them back.
fn goods_came(name: &str, res: u8, amount: i32, paid: i32, say: Say) {
    let goods = RESOURCE_NAMES.get(usize::from(res & !64)).copied().unwrap_or("goods");
    if paid < 0 {
        say(
            format!("{name}'s caravan was turned back: we want nothing from a hostile village."),
            Tone::Info,
        );
        return;
    }
    say(
        if res & 64 != 0 {
            format!("{name} sends us a gift: {amount} {goods}.")
        } else if paid > 0 {
            format!("{name}'s caravan arrived: {amount} {goods}, we paid {paid} gold.")
        } else {
            format!("{name}'s caravan arrived: {amount} {goods}.")
        },
        Tone::Good,
    );
}

/// A neighbour took our goods and paid for them.
fn goods_paid(player: &mut World, name: &str, tag: i32, res: u8, amount: i32, paid: i32, say: Say) {
    let gift = res & 64 != 0;
    let awaiting = player.is_awaiting(res, amount, tag);
    let got = player.settle(res, amount, tag, if gift { 0 } else { paid });
    if !awaiting {
        return;
    }
    if gift {
        say(format!("{name} accepted your gift."), Tone::Good);
    } else if got > 0 {
        say(format!("{name} paid {got} gold for the goods."), Tone::Good);
    } else {
        say(format!("{name} took the goods but had no gold to pay for them."), Tone::Bad);
    }
}

/// A neighbour did not want our goods.
fn goods_refused(player: &mut World, name: &str, tag: i32, res: u8, amount: i32, say: Say) {
    if player.caravan_returned(res, amount, tag) {
        say(format!("{name} turned your caravan back. The goods are home again."), Tone::Bad);
    }
}

/// Our attack on `name` is over.
fn attack_over(name: &str, lost: bool, gold: i32, say: Say) {
    if lost {
        say(format!("Your army was destroyed at {name}."), Tone::Bad);
    } else {
        say(format!("Victory! Your army returns from {name} with {gold} gold and other spoils."), Tone::Good);
    }
}

/// Takes in the letters that `other` sent us: homage, news of war and marriage (main.ts `pollHomage`).
/// Returns whether one of them ends what was between us.
fn read_letters(player: &mut World, other: &World, idx: i32, mine: i32, name: &str, say: Say) -> bool {
    let mut hostile = false;
    let letters = other.homage_letters(mine, player.homage_seen(idx));
    for letter in letters.chunks_exact(3) {
        let (id, kind, x) = (letter[0], letter[1], letter[2]);
        if !player.homage_receive(idx, id, kind as u8, x) {
            break;
        }
        hostile |= matches!(kind, 32 | 33);
        match kind {
            32 => say(
                format!(
                    "{name} has defied you: your treaties and marriage with them are ended. War may follow."
                ),
                Tone::Bad,
            ),
            33 => say(
                if x == 1 {
                    format!("{name} has declared war on you, after defying you.")
                } else {
                    format!(
                        "{name} has declared war on you without defiance! Everyone will hear of their treachery."
                    )
                },
                Tone::Bad,
            ),
            34 => {
                if player.married_to(idx) {
                    say(
                        format!("A royal marriage joins your house to {name}'s."),
                        Tone::Good,
                    );
                }
            }
            _ => say(
                format!(
                    "A herald from {name} has arrived. See the Neighbours page (P)."
                ),
                Tone::Info,
            ),
        }
    }
    hostile
}

fn answer_offer(rival: &Rival, player: &mut World, kind: i32, days: i32, say: Say) {
    let what = match kind {
        JK_ALLIANCE => "an alliance",
        JK_PEACE => "peace",
        _ => "a trade pact",
    };
    if player.treaty_acceptable_with(rival.tag, kind as u8, rival.world.honour())
        && player.treaty_set(rival.tag, kind as u8, days.max(0) as u32)
    {
        say(
            format!("{} offers {what} for {days} days. Agreed.", rival.name),
            Tone::Good,
        );
    } else {
        say(
            format!(
                "{} offers {what}, but we do not trust them enough. Refused.",
                rival.name
            ),
            Tone::Info,
        );
    }
}

/// Says after `text` how long the errand that just left is on the road.
fn on_the_road(player: &World, kind: i32, tag: i32, text: String) -> String {
    let arrives = player
        .journeys_flat()
        .chunks_exact(7)
        .find(|journey| journey[..2] == [kind, tag])
        .map_or(0, |journey| journey[6] as u64);
    let hours = (arrives.saturating_sub(player.tick()) * 24).div_ceil(game_core::DAY);
    let long = match hours {
        0 => return text,
        1 => "an hour".to_owned(),
        2..=36 => format!("{hours} hours"),
        _ => format!("{} days", (hours + 12) / 24),
    };
    format!("{text} It is about {long} on the road.")
}

fn arrived_text(kind: i32, from: &str) -> String {
    match kind {
        JK_TRADE => format!("{from} offers a trade pact."),
        JK_PEACE => format!("{from} offers peace."),
        JK_ALLIANCE => format!("{from} offers an alliance."),
        JK_ENVOY => format!("An envoy from {from} brings gifts."),
        JK_MARRIAGE => format!("A royal marriage joins your house to {from}'s."),
        JK_DEFY => format!("{from} has formally defied you: your bonds are ended."),
        JK_RECLAIM => format!("The bailiff of {from} demands runaway villeins back."),
        _ => format!("{from} has declared war on you!"),
    }
}

/// The neighbours are saved beside the checkpoint, with this suffix.
pub fn rivals_path(checkpoint: &Path) -> PathBuf {
    let mut name = checkpoint.as_os_str().to_owned();
    name.push(".rivals");
    PathBuf::from(name)
}

/// The neighbours of the save before the last one: when the game stops between writing the two files of a save,
/// these are the ones that go with the village.
fn previous_rivals_path(checkpoint: &Path) -> PathBuf {
    let mut name = rivals_path(checkpoint).into_os_string();
    name.push(".previous");
    PathBuf::from(name)
}

pub fn write_rivals(checkpoint: &Path, bytes: &[u8]) -> io::Result<()> {
    let path = rivals_path(checkpoint);
    if let Err(error) = fs::rename(&path, previous_rivals_path(checkpoint))
        && error.kind() != io::ErrorKind::NotFound
    {
        bevy::log::warn!("Could not keep the neighbours of the last save: {error}");
    }
    crate::storage::replace_snapshot(&path, bytes)
}

/// The neighbours beside a save, the newest first.
pub fn read_rivals(checkpoint: &Path) -> impl Iterator<Item = Vec<u8>> {
    [rivals_path(checkpoint), previous_rivals_path(checkpoint)].into_iter().filter_map(|path| fs::read(path).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exchange_letter(
        from: &mut World,
        to: &mut World,
        from_tag: i32,
        to_tag: i32,
        kind: u8,
        arg: i32,
    ) {
        assert!(from.homage_send(to_tag, kind, arg, 0.0));
        for _ in 0..30 {
            from.step();
            to.step();
        }
        for letter in from.homage_letters(to_tag, to.homage_seen(from_tag)).chunks_exact(3) {
            assert!(to.homage_receive(from_tag, letter[0], letter[1] as u8, letter[2]));
        }
    }

    #[test]
    fn choices_match_the_browser_helpers() {
        // The same hashes as pve.ts and net/wire.ts.
        assert_eq!(hash_string(""), 2_166_136_261);
        assert_eq!(hash_string("a"), 0xe40c_292c);
        assert_eq!(tag_of(""), 8);
        assert_eq!(tag_of("a"), 7 * 31 + 97 + 1);
        let layouts = pick_layouts("flanders", "player", 10, 2);
        assert_eq!(layouts.len(), 2);
        assert_ne!(layouts[0], layouts[1]);
        assert_eq!(
            raid_requests(&[1, 4, 0, 2, 0, 0, 0, 0, 9, 9, 9, 9, 9, 9]),
            vec![[4, 0, 2, 0, 0, 0]]
        );
    }

    #[test]
    fn neighbours_grow_and_survive_a_save() {
        let seed = 1337;
        let sites = sorted_sites(seed);
        let (x, z) = site_origin(sites[0]);
        let mut player = World::new(seed, x, z);
        let mut campaign = Campaign::new(seed, &mut player, "seed-1337", "player");
        assert_eq!(campaign.rivals.len(), AI_COUNT);
        let mut said = Vec::new();
        for _ in 0..400 {
            player.step();
            campaign.step(&mut player, &mut |text, _| said.push(text));
        }
        let built: u32 = campaign
            .rivals
            .iter()
            .map(|r| r.world.building_count())
            .sum();
        assert!(built > 2, "the computer villages should build ({built})");
        let tick = player.tick();
        let saved = campaign.snapshot(tick);
        let hashes: Vec<u64> = campaign
            .rivals
            .iter()
            .map(|r| r.world.state_hash())
            .collect();
        let mut fresh = Campaign::new(seed, &mut player, "seed-1337", "player");
        assert!(fresh.restore(&saved, tick).is_some());
        assert!(fresh.restore(&saved, tick + 1).is_none());
        let restored: Vec<u64> = fresh.rivals.iter().map(|r| r.world.state_hash()).collect();
        assert_eq!(hashes, restored);
    }
    #[test]
    fn a_fallen_village_makes_way_for_another_one_elsewhere() {
        let seed = 1337;
        let sites = sorted_sites(seed);
        let (x, z) = site_origin(sites[0]);
        let mut player = World::new(seed, x, z);
        let mut campaign = Campaign::new(seed, &mut player, "seed-1337", "player");
        let first = (campaign.rivals[0].name, campaign.rivals[0].tag, campaign.rivals[0].origin());
        let other = campaign.rivals[1].origin();
        let mut said = Vec::new();
        for _ in 0..60 {
            player.step();
            campaign.step(&mut player, &mut |text, _| said.push(text));
        }
        // as after a lost war: nobody has done anything about it for two days
        let now = player.tick();
        campaign.rivals[0].fallen = Some(now);
        assert_eq!(campaign.fallen(), 1);
        assert!(campaign.send(&mut player, 0, Errand::Envoy).unwrap_err().contains("has fallen"));
        assert!(campaign.views(&player)[0].ruin);
        let ruin = campaign.snapshot(now);
        assert!(ruin.starts_with(RIVALS_MAGIC_ARRIVALS));
        let days = |player: &mut World, campaign: &mut Campaign, said: &mut Vec<String>, ticks: u64| {
            for _ in 0..ticks {
                player.step();
                campaign.step(player, &mut |text, _| said.push(text));
            }
        };
        days(&mut player, &mut campaign, &mut said, EMPTY - 60);
        assert_eq!(campaign.rivals[0].name, first.0, "the ruin stands for {EMPTY} ticks");
        days(&mut player, &mut campaign, &mut said, 60);
        let new = &campaign.rivals[0];
        assert!(new.name != first.0 && new.name != campaign.rivals[1].name && new.tag != first.1);
        assert!(said.iter().any(|text| text.starts_with(new.name) && text.contains("founds a new village")), "{said:?}");
        assert_eq!((new.world.tick(), new.is_ruin(), campaign.fallen()), (0, false, 1));
        let apart = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
        for place in [first.2, other, (x as f32, z as f32)] {
            assert!(apart(new.origin(), place) >= 150.0, "{place:?}");
        }
        // it grows, and comes back from a save on its own calendar
        days(&mut player, &mut campaign, &mut said, 400);
        assert_eq!(campaign.rivals[0].world.tick(), 400);
        assert!(campaign.rivals[0].world.building_count() > 1, "it builds");
        let (tick, saved) = (player.tick(), campaign.snapshot(player.tick()));
        let mut fresh = Campaign::new(seed, &mut player, "seed-1337", "player");
        fresh.restore(&saved, tick).expect("the save is whole");
        for (a, b) in fresh.rivals.iter().zip(&campaign.rivals) {
            assert_eq!((a.name, a.tag, a.origin(), a.world.state_hash()), (b.name, b.tag, b.origin(), b.world.state_hash()));
        }
        assert_eq!((fresh.founded, &fresh.graves), (campaign.founded, &campaign.graves));
        assert_eq!(saved, fresh.snapshot(tick));
        for cut in [9, 24, 40, saved.len() / 2] {
            assert!(fresh.restore(&saved[..cut], tick).is_none(), "cut at {cut}");
        }
        // the sites do not run out: the oldest ruins are settled again
        for _ in 0..30 {
            campaign.rivals[1].fallen = Some(player.tick());
            campaign.begin(Some(1), &mut player, 0, &mut |_, _| {});
            assert!(apart(campaign.rivals[0].origin(), campaign.rivals[1].origin()) >= 150.0);
        }
    }

    #[test]
    fn saves_of_before_the_arrivals_are_still_read() {
        let (x, z) = site_origin(sorted_sites(1337)[0]);
        let mut player = World::new(1337, x, z);
        let mut campaign = Campaign::new(1337, &mut player, "seed-1337", "player");
        for _ in 0..90 {
            player.step();
            campaign.step(&mut player, &mut |_, _| {});
        }
        let (tick, new) = (player.tick(), campaign.snapshot(player.tick()));
        // tick and count; then when the next one comes and until when it is quiet; then what became of each
        let (head, worlds) = (&new[8..20], 20 + 16 + 8 + AI_COUNT * 28);
        let plain = [&RIVALS_MAGIC[..], head, &new[worlds..]].concat();
        let fates = [&RIVALS_MAGIC_FATES[..], head, &new[36..]].concat();
        for old in [plain, fates] {
            let mut fresh = Campaign::new(1337, &mut player, "seed-1337", "player");
            fresh.restore(&old, tick).expect("an older save");
            for (a, b) in fresh.rivals.iter().zip(&campaign.rivals) {
                assert_eq!((a.name, a.world.state_hash()), (b.name, b.world.state_hash()));
            }
            assert_eq!(fresh.pace.next, 0, "the next lord is thought of again");
        }
    }

    #[test]
    fn directions_are_seen_from_the_village() {
        for (to, name) in [((0.0, -9.0), "north"), ((9.0, 0.0), "east"), ((-9.0, 9.0), "south-west"), ((-1.0, -9.0), "north")] {
            assert_eq!(direction((0.0, 0.0), to), name);
        }
    }

    #[test]
    fn errands_are_refused_until_earned_and_war_comes_first() {
        let seed = 1337;
        let sites = sorted_sites(seed);
        let (x, z) = site_origin(sites[0]);
        let mut player = World::new(seed, x, z);
        let mut campaign = Campaign::new(seed, &mut player, "seed-1337", "player");
        let standing = campaign.standing(&player, 0);
        assert!(!standing.at_war && !standing.trade && !standing.married);
        let sent = campaign.send(&mut player, 0, Errand::Envoy).unwrap();
        assert!(sent.contains(campaign.rivals[0].name), "{sent}");
        let again = campaign.send(&mut player, 0, Errand::Envoy).unwrap_err();
        assert_eq!(again, "One of those is already on its way.");
        let bailiff = campaign.send(&mut player, 1, Errand::Reclaim).unwrap_err();
        assert!(bailiff.starts_with("None of your runaway"), "{bailiff}");
        let wedding = campaign.send(&mut player, 1, Errand::Marriage).unwrap_err();
        assert!(wedding.contains("do not like you"), "{wedding}");
        let caravan = Errand::Caravan {
            res: 0,
            amount: 400,
            gift: true,
        };
        let short = campaign.send(&mut player, 0, caravan).unwrap_err();
        assert_eq!(short, "You do not have that much to send.");
        let refused = campaign.attack(&mut player, 1, 0).unwrap_err();
        assert!(refused.contains("not at war"), "{refused}");
        assert!(campaign.road_to(&player, 0) > 100.0);
    }
    #[test]
    fn a_computer_lord_answers_homage() {
        let seed = 1337;
        let sites = sorted_sites(seed);
        let (x, z) = site_origin(sites[0]);
        let mut player = World::new(seed, x, z);
        let mut campaign = Campaign::new(seed, &mut player, "seed-1337", "player");
        let (_, letters) = campaign.feudal(&player, 0);
        let offer = letters
            .iter()
            .find(|l| l.label == "Offer homage")
            .expect("a tenant of the Crown can offer homage")
            .clone();
        let FeudalOrder::Letter(kind, arg) = offer.order else { panic!("expected an offer") };
        campaign.send_letter(&mut player, 0, kind, arg).unwrap();
        let mut said = Vec::new();
        for _ in 0..(3 * game_core::DAY) {
            player.step();
            campaign.step(&mut player, &mut |text, _| said.push(text));
        }
        let tag = campaign.rivals[0].tag;
        assert_eq!(player.liege_tag(), tag, "{said:#?}");
        let (description, _) = campaign.feudal(&player, 0);
        assert!(description.contains("your lord"), "{description}");
    }

    #[test]
    fn a_service_army_survives_reload_and_answers_the_original_summons() {
        let seed = 1337;
        let (x, z) = site_origin(sorted_sites(seed)[0]);
        let mut player = World::new(seed, x, z);
        let mut campaign = Campaign::new(seed, &mut player, "seed-1337", "player");
        let lord = campaign.rivals[0].tag;
        let mine = campaign.my_tag;
        let rival = &mut campaign.rivals[0].world;
        exchange_letter(&mut player, rival, mine, lord, 1, STANDARD_HOMAGE);
        exchange_letter(rival, &mut player, lord, mine, 3, STANDARD_HOMAGE);
        assert_eq!(player.liege_tag(), lord);
        exchange_letter(rival, &mut player, lord, mine, 5, 1 + 4 * 64);
        assert!(campaign.feudal(&player, 0).1.iter().any(|action| action.order == FeudalOrder::MusterService));
        assert!(campaign.muster_service(&mut player, 0).is_err());
        assert!(player.cheat(2, 0, 4));
        campaign.muster_service(&mut player, 0).unwrap();
        assert!(!campaign.feudal(&player, 0).1.iter().any(|action| action.order == FeudalOrder::MusterService));
        assert!(campaign.muster_service(&mut player, 0).is_err());
        let march = campaign.marches[0];
        while campaign.rivals[1].world.tick() < player.tick() {
            campaign.rivals[1].world.step();
        }
        let saved = campaign.snapshot(player.tick());
        player = game_core::world_restore(&player.snapshot()).unwrap();
        campaign.restore(&saved[..saved.len() - 12], player.tick()).unwrap();
        assert!(campaign.marches.is_empty());
        campaign.restore(&saved, player.tick()).unwrap();
        assert_eq!(campaign.marches, vec![march]);
        let mut messages = Vec::new();
        for _ in 0..1800 {
            player.step();
            campaign.rivals[0].world.step();
            campaign.armies_arrived(&mut player, &mut |text, _| messages.push(text));
            if campaign.marches.is_empty() {
                break;
            }
        }
        assert!(messages.iter().any(|text| text.contains("begin their service")), "{messages:?}");
        assert!(campaign.rivals[0].world.det_ally_flat().contains(&mine));
        assert!(service_summons(&player.homage_inbox(), lord).is_none());
        assert_eq!(player.army()[0], 0);
        for _ in 0..=game_core::DAY {
            player.step();
            campaign.rivals[0].world.step();
        }
        campaign.homage(&mut player, &mut |_, _| {});
        assert_eq!(player.army()[0], 4);
        assert!(!campaign.rivals[0].world.det_ally_flat().contains(&mine));
    }

    #[test]
    fn an_army_goes_to_help_an_ally_and_comes_home_when_called() {
        let seed = 1337;
        let (x, z) = site_origin(sorted_sites(seed)[0]);
        let mut player = World::new(seed, x, z);
        let mut campaign = Campaign::new(seed, &mut player, "seed-1337", "player");
        let (mine, tag) = (campaign.my_tag, campaign.rivals[0].tag);
        assert!(player.cheat(2, 0, 6));
        let army = player.det_form(&[6, 0, 0, 0, 0, 0]);
        assert!(army > 0);
        assert!(campaign.assist(&mut player, army, 0).is_err(), "not an ally yet");
        for (world, other) in [(&mut player, tag), (&mut campaign.rivals[0].world, mine)] {
            world.rel_add(other, 70);
            assert!(world.treaty_set(other, 0, 30));
            assert!(world.treaty_set(other, 2, 30));
        }
        assert!(campaign.recall_aid(&mut player, 0).is_err(), "nobody there yet");
        campaign.assist(&mut player, army, 0).unwrap();
        let saved = campaign.snapshot(player.tick());
        campaign.marches.clear();
        campaign.restore(&saved, player.tick()).unwrap();
        assert_eq!(campaign.marches[0].purpose, MarchPurpose::Aid, "kept through a save");
        let mut said = Vec::new();
        for _ in 0..1800 {
            player.step();
            campaign.rivals[0].world.step();
            campaign.armies_arrived(&mut player, &mut |text, _| said.push(text));
            if campaign.marches.is_empty() {
                break;
            }
        }
        assert!(said.iter().any(|text| text.contains("stand with the defenders")), "{said:?}");
        assert!(!campaign.rivals[0].world.battle_active(), "they came to help");
        assert!(campaign.rivals[0].world.det_ally_flat().contains(&mine));
        campaign.recall_aid(&mut player, 0).unwrap();
        assert!(!campaign.rivals[0].world.det_ally_flat().contains(&mine));
        assert!(campaign.send_guests_home(&mut player, 0).is_err(), "no guests of theirs here");
        let view = &campaign.views(&player)[0];
        assert!(view.feelings.relation >= 50 && !view.feelings.why.is_empty());
        assert_eq!(view.flag, crate::flag::Flag::of_key(&ai_key(0)));
    }

    #[test]
    fn arbitration_sends_two_orders_and_both_vassals_observe_peace() {
        let seed = 1337;
        let (x, z) = site_origin(sorted_sites(seed)[0]);
        let mut player = World::new(seed, x, z);
        let mut campaign = Campaign::new(seed, &mut player, "seed-1337", "player");
        let mine = campaign.my_tag;
        assert!(campaign.arbitrate(&mut player, 0, 1).is_err());
        for rival in &mut campaign.rivals {
            exchange_letter(&mut player, &mut rival.world, mine, rival.tag, 2, STANDARD_HOMAGE);
            exchange_letter(&mut rival.world, &mut player, rival.tag, mine, 4, STANDARD_HOMAGE);
        }
        let first = campaign.rivals[0].tag;
        let second = campaign.rivals[1].tag;
        campaign.rivals[0].world.declare_war(second);
        campaign.rivals[1].world.declare_war(first);
        assert!(campaign.feudal(&player, 0).1.iter().any(|action| action.order == FeudalOrder::OrderPeace(1)));
        let clean = player.snapshot();
        assert!(player.homage_send(second, 11, first, 0.0));
        let pending = player.snapshot();
        assert!(campaign.arbitrate(&mut player, 0, 1).is_err());
        assert_eq!(player.snapshot(), pending);
        player = game_core::world_restore(&clean).unwrap();
        campaign.arbitrate(&mut player, 0, 1).unwrap();
        assert!(!campaign.rivals[0].world.has_treaty(second, game_core::TREATY_PEACE));
        for _ in 0..800 {
            player.step();
            campaign.step(&mut player, &mut |_, _| {});
            if !campaign.vassal_dispute(&player, 0, 1) {
                break;
            }
        }
        assert!(campaign.rivals[0].world.has_treaty(second, game_core::TREATY_PEACE));
        assert!(campaign.rivals[1].world.has_treaty(first, game_core::TREATY_PEACE));
        assert!(!campaign.feudal(&player, 0).1.iter().any(|action| action.order == FeudalOrder::OrderPeace(1)));
    }
}

#[cfg(test)]
mod long_tests {
    use super::*;

    #[test]
    #[ignore = "slow: plays twenty game days"]
    fn neighbours_raid_the_player() {
        let seed = 1337;
        let sites = sorted_sites(seed);
        let (x, z) = site_origin(sites[0]);
        let mut player = World::new(seed, x, z);
        let mut campaign = Campaign::new(seed, &mut player, "seed-1337", "player");
        let mut said = Vec::new();
        for _ in 0..(20 * game_core::DAY) {
            player.step();
            campaign.step(&mut player, &mut |text, _| said.push(text));
        }
        for r in &campaign.rivals {
            eprintln!(
                "{} buildings={} pop={}",
                r.name,
                r.world.building_count(),
                r.world.population()
            );
        }
        eprintln!("{said:#?}");
    }
}
