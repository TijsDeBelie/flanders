//! What a new village knows how to build. It begins with a house, a farm and a woodcutter; what it
//! builds then shows it the next buildings, with the goods and the pages of the ledger that go with
//! them, a few at a time.
//!
//! Nobody can get stuck. A building opens when the village has what `STEPS` asks for, or at once when
//! a trouble calls for it (a raid opens the watchtower), or at the latest on its day. This is only
//! what the player is shown: the rules of the game (`game_core`) know nothing of it. A village saved
//! before this existed knows everything, and the player can open everything (`Prefs::everything`).

use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
};

use bevy::log::warn;
use game_core::{DAY, World};
use serde::{Deserialize, Serialize};

use crate::construction::Pane;

/// What the village must have.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Ask {
    /// So many finished buildings of a kind.
    Built(u8, u32),
    People(u32),
    /// The town hall at this tier: 1 a manor, 2 a keep, 3 a castle.
    Hall(u32),
}

/// A trouble that opens its remedies at once.
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(u8)]
pub(crate) enum Need {
    Raid,
    Fire,
    Sickness,
    Death,
    Sorrow,
    FullStores,
    Ruin,
}

/// The rows of the tree.
pub(crate) const BRANCHES: [&str; 6] =
    ["Homes and people", "Food", "Wood and stone", "Metal and tools", "Defence", "Trade and learning"];
/// The columns of the tree.
pub(crate) const AGES: [&str; 5] =
    ["The first huts", "Timber and stone", "A village", "A walled town", "A town of the realm"];

/// How one kind of building opens.
pub(crate) struct Step {
    pub(crate) kind: u8,
    pub(crate) branch: u8,
    pub(crate) age: u8,
    pub(crate) after: &'static [Ask],
    pub(crate) needs: &'static [Need],
    /// The day on which it opens whatever happened.
    pub(crate) day: u64,
}

const HOUSE: u8 = 0;
const FARM: u8 = 1;
const WALL: u8 = 2;
const TOWER: u8 = 3;
const WOODCUTTER: u8 = 4;
const SAWMILL: u8 = 5;
const QUARRY: u8 = 6;
const CLAY_PIT: u8 = 7;
const IRON_MINE: u8 = 9;
const CHARCOAL: u8 = 11;
const SMELTER: u8 = 12;
const SMITH: u8 = 13;
const HALL: u8 = 15;
const WELL: u8 = 16;
const CHAPEL: u8 = 17;
const LODGE: u8 = 18;
const BARRACKS: u8 = 19;
const GATE: u8 = 22;
const MOAT: u8 = 24;
const MARKET: u8 = 28;
/// Raising the ground; the tools that paint, plant and flatten open with it.
pub(crate) const EARTHWORK: u8 = 33;
const ROAD: u8 = 37;
const BAKERY: u8 = 43;
const PASTURE: u8 = 45;

use Ask::{Built, Hall, People};

const fn step(
    kind: u8,
    branch: u8,
    age: u8,
    after: &'static [Ask],
    needs: &'static [Need],
    day: u64,
) -> Step {
    Step { kind, branch, age, after, needs, day }
}

/// In the order in which they are shown.
pub(crate) const STEPS: [Step; 54] = [
    // homes and people
    step(HOUSE, 0, 0, &[], &[], 1),
    step(30, 0, 1, &[Built(HOUSE, 1), Built(WOODCUTTER, 1)], &[Need::Sorrow], 2), // garden
    step(WELL, 0, 1, &[Built(QUARRY, 1)], &[Need::Fire, Need::Sickness], 3),
    step(31, 0, 2, &[Built(WELL, 1)], &[Need::Sorrow], 5), // park
    step(CHAPEL, 0, 2, &[Built(WELL, 1), People(15)], &[Need::Sorrow, Need::Sickness], 5),
    step(40, 0, 2, &[Built(CHAPEL, 1)], &[Need::Death], 6), // graveyard
    step(39, 0, 3, &[Built(CHAPEL, 1), People(22)], &[Need::Sickness], 8), // infirmary
    step(44, 0, 4, &[Built(MARKET, 1), Built(CHAPEL, 1)], &[], 9), // plaza
    // food
    step(FARM, 1, 0, &[], &[], 1),
    step(LODGE, 1, 1, &[Built(SAWMILL, 1)], &[], 2),
    step(41, 1, 1, &[Built(LODGE, 1)], &[], 3), // fishing hut
    step(BAKERY, 1, 2, &[Built(FARM, 2), Built(QUARRY, 1)], &[], 4),
    step(42, 1, 2, &[Built(LODGE, 1), Built(QUARRY, 1)], &[], 5), // smokehouse
    step(PASTURE, 1, 3, &[Built(BAKERY, 1), People(20)], &[], 7),
    step(46, 1, 3, &[Built(PASTURE, 1)], &[], 8), // pigsty
    // wood and stone
    step(WOODCUTTER, 2, 0, &[], &[], 1),
    step(ROAD, 2, 0, &[Built(FARM, 1)], &[], 2),
    step(SAWMILL, 2, 1, &[Built(WOODCUTTER, 1)], &[], 2),
    step(QUARRY, 2, 1, &[Built(SAWMILL, 1)], &[], 2),
    step(25, 2, 2, &[Built(QUARRY, 1), People(12)], &[Need::FullStores], 4), // storehouse
    step(38, 2, 2, &[Built(ROAD, 1), Built(QUARRY, 1)], &[], 4), // bridge
    step(48, 2, 2, &[Built(WOODCUTTER, 2)], &[], 5), // forester
    step(CLAY_PIT, 2, 2, &[Built(QUARRY, 1), People(14)], &[], 4),
    step(CHARCOAL, 2, 2, &[Built(CLAY_PIT, 1)], &[], 5),
    step(8, 2, 3, &[Built(CHARCOAL, 1)], &[], 6), // brickworks
    step(EARTHWORK, 2, 2, &[Built(QUARRY, 1), Built(HOUSE, 2)], &[], 3),
    step(34, 2, 2, &[Built(QUARRY, 1), Built(HOUSE, 2)], &[], 3), // lower ground
    step(32, 2, 3, &[Built(MOAT, 1)], &[], 7), // river
    // metal and tools
    step(IRON_MINE, 3, 2, &[Built(CHARCOAL, 1)], &[], 6),
    step(SMELTER, 3, 3, &[Built(IRON_MINE, 1)], &[], 7),
    step(SMITH, 3, 3, &[Built(SMELTER, 1)], &[], 7),
    step(29, 3, 4, &[Built(SMITH, 1)], &[], 8), // waterwheel
    step(10, 3, 4, &[Built(SMITH, 1)], &[], 9), // gold mine
    step(14, 3, 4, &[Built(10, 1)], &[], 10), // mint
    // defence
    step(TOWER, 4, 1, &[Built(QUARRY, 1)], &[Need::Raid], 3),
    step(21, 4, 1, &[Built(TOWER, 1)], &[Need::Raid], 3), // spiked logs
    step(BARRACKS, 4, 2, &[Built(TOWER, 1)], &[Need::Raid], 3),
    step(WALL, 4, 2, &[Built(BARRACKS, 1)], &[Need::Raid], 4),
    step(GATE, 4, 2, &[Built(WALL, 1)], &[], 4),
    step(20, 4, 3, &[Built(BARRACKS, 1), People(18)], &[Need::Ruin], 6), // builders' yard
    step(50, 4, 3, &[Built(WELL, 1), People(24)], &[Need::Fire], 7), // fire station
    step(MOAT, 4, 3, &[Built(GATE, 1)], &[], 7),
    step(23, 4, 3, &[Built(MOAT, 1)], &[], 7), // drawbridge
    step(53, 4, 3, &[Built(BARRACKS, 1), People(20)], &[], 7), // prison
    step(26, 4, 4, &[Built(GATE, 1), Hall(1)], &[], 9), // keep
    // trade and learning
    step(MARKET, 5, 2, &[Built(FARM, 2), People(16)], &[], 4),
    step(36, 5, 3, &[Built(ROAD, 1), Built(MARKET, 1)], &[], 6), // toll post
    step(27, 5, 3, &[Hall(1)], &[], 7), // courthouse
    step(51, 5, 3, &[Hall(1), Built(MARKET, 1)], &[], 8), // library
    step(47, 5, 4, &[Built(MARKET, 1), Built(BARRACKS, 1), People(24)], &[], 9), // stable
    step(35, 5, 4, &[Built(MARKET, 1), Hall(1)], &[], 9), // port
    step(49, 5, 4, &[Built(MARKET, 1), Hall(1)], &[], 10), // embassy
    step(game_core::WEAVER, 5, 3, &[Built(MARKET, 1), Built(PASTURE, 1)], &[], 8),
    step(game_core::CLOTH_HALL, 5, 4, &[Built(game_core::WEAVER, 1)], &[], 9),
];

pub(crate) fn step_of(kind: u8) -> Option<&'static Step> {
    STEPS.iter().find(|step| step.kind == kind)
}

#[derive(Deserialize)]
struct Building {
    name: String,
    cost: Vec<(usize, i32)>,
    inputs: Vec<(usize, i32)>,
    outputs: Vec<(usize, i32)>,
}

static BUILDINGS: LazyLock<Vec<Building>> =
    LazyLock::new(|| serde_json::from_str(&game_core::catalog()).expect("valid building catalog"));

pub(crate) fn name_of(kind: u8) -> &'static str {
    BUILDINGS.get(usize::from(kind)).map_or("", |building| &building.name)
}

/// The goods that a building costs, uses and makes, a bit each.
fn goods_of(kind: u8) -> u32 {
    BUILDINGS.get(usize::from(kind)).map_or(0, |building| {
        [&building.cost, &building.inputs, &building.outputs]
            .into_iter()
            .flatten()
            .fold(0, |goods, (good, _)| goods | 1 << good)
    })
}

/// The village as the steps look at it.
pub(crate) struct Facts {
    built: [u32; 64],
    people: u32,
    hall: u32,
    day: u64,
}

impl Facts {
    pub(crate) fn of(world: &World) -> Self {
        let mut facts = Self { built: [0; 64], people: world.population(), hall: 0, day: world.tick() / DAY + 1 };
        for building in world.buildings_flat().chunks_exact(10) {
            if let Some(count) = facts.built.get_mut(building[0] as usize) {
                *count += 1;
            }
            if building[0] as u8 == HALL {
                facts.hall = building[1] as u32;
            }
        }
        facts
    }

    fn have(&self, ask: Ask) -> u32 {
        match ask {
            Built(kind, _) => self.built[usize::from(kind)],
            People(_) => self.people,
            Hall(_) => self.hall,
        }
    }

    fn meets(&self, ask: Ask) -> bool {
        let (Built(_, wanted) | People(wanted) | Hall(wanted)) = ask;
        self.have(ask) >= wanted
    }

    /// Does the village have what the step asks for, by itself or because it is time?
    fn opens(&self, step: &Step) -> bool {
        self.day >= step.day || step.after.iter().all(|&ask| self.meets(ask))
    }
}

/// "a quarry", "2 farms".
fn some(count: u32, kind: u8) -> String {
    let name = name_of(kind).to_lowercase();
    match count {
        1 if name.starts_with(['a', 'e', 'i', 'o', 'u']) => format!("an {name}"),
        1 => format!("a {name}"),
        _ => format!("{count} {name}s"),
    }
}

/// What still has to happen before a step opens: "when you have a quarry and 14 people (11 now),
/// or on day 4".
pub(crate) fn missing(step: &Step, facts: &Facts) -> String {
    let asks: Vec<String> = step
        .after
        .iter()
        .filter(|&&ask| !facts.meets(ask))
        .map(|&ask| match ask {
            Built(kind, 1) => some(1, kind),
            Built(kind, count) => format!("{} ({} now)", some(count, kind), facts.have(ask)),
            People(count) => format!("{count} people ({} now)", facts.people),
            Hall(1) => "your town hall made a manor".into(),
            Hall(2) => "your town hall made a keep".into(),
            Hall(_) => "your town hall made a castle".into(),
        })
        .collect();
    if asks.is_empty() {
        return format!("On day {}", step.day);
    }
    format!("When you have {}, or on day {}", list(&asks), step.day)
}

/// "a, b and c".
pub(crate) fn list(words: &[impl AsRef<str>]) -> String {
    let mut out = String::new();
    for (index, word) in words.iter().enumerate() {
        out.push_str(match index {
            0 => "",
            _ if index + 1 == words.len() => " and ",
            _ => ", ",
        });
        out.push_str(word.as_ref());
    }
    out
}

/// What is kept beside the save.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
struct Kept {
    /// A village from before there was anything to discover.
    old: bool,
    kinds: u64,
    pages: u8,
    goods: u32,
    needs: u8,
    /// Opened, but not looked at in the build list yet.
    fresh: u64,
    /// How often the crown sent this village a cart for nothing.
    helps: u8,
}

/// How often the crown sends a cart on the first day.
const HELPS: u8 = 3;

pub(crate) struct Discovery {
    kept: Kept,
    /// The player wants to see everything (`Prefs::everything`).
    pub(crate) everything: bool,
    path: Option<PathBuf>,
    /// Grows when something opens, so that the pages know when to look again.
    revision: u64,
}

/// The pages that open one by one, in the order of the tabs.
const PAGES: [Pane; 5] = [Pane::Village, Pane::Stock, Pane::Military, Pane::Realm, Pane::Embassy];

/// How often the village is looked at, in ticks.
pub(crate) const EVERY: u64 = 4;

impl Discovery {
    pub(crate) fn new(world: &World, save: Option<&Path>) -> Self {
        let path = save.map(path_beside);
        let kept = if world.tick() == 0 {
            Kept::default()
        } else {
            let read = path.as_deref().and_then(|path| std::fs::read(path).ok());
            read.and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or(Kept { old: true, ..Kept::default() })
        };
        let mut discovery = Self { kept, everything: false, path, revision: 0 };
        let new = discovery.look(world, false);
        // (what it had at the start is no news)
        for kind in new {
            discovery.kept.fresh &= !(1 << kind);
        }
        discovery
    }

    pub(crate) fn all_open(&self) -> bool {
        self.everything || self.kept.old
    }

    /// Opens everything, or goes back to what the village found out by itself.
    pub(crate) fn set_everything(&mut self, on: bool) {
        if self.all_open() != on {
            self.kept.old = false;
            self.everything = on;
            self.changed();
        }
    }

    /// The village was pulled down and starts again from nothing, or the one from before came back with what
    /// it knew (`from`: where that is kept).
    pub(crate) fn begin_again(&mut self, world: &World, from: Option<&Path>) {
        self.kept = Self::new(world, from).kept;
        self.changed();
    }

    /// Also keeps what the village knows beside `save`, a copy of it.
    pub(crate) fn copy_beside(&self, save: &Path) {
        let bytes = serde_json::to_vec(&self.kept).unwrap_or_default();
        if let Err(error) = crate::storage::replace_snapshot(&path_beside(save), &bytes) {
            warn!("Could not keep what the old village had discovered: {error}");
        }
    }

    /// Where the village is kept from now on.
    pub(crate) fn keep_at(&mut self, save: &Path) {
        self.path = Some(path_beside(save));
        self.changed();
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn knows(&self, kind: u8) -> bool {
        self.all_open() || kind == HALL || self.kept.kinds & (1 << kind) != 0
    }

    pub(crate) fn knows_good(&self, good: usize) -> bool {
        self.all_open()
            || self.kept.goods & (1 << good) != 0
            || STEPS.iter().any(|step| self.knows(step.kind) && goods_of(step.kind) & (1 << good) != 0)
    }

    pub(crate) fn knows_page(&self, page: Pane) -> bool {
        self.all_open()
            || PAGES.iter().position(|&other| other == page).is_none_or(|bit| self.kept.pages & (1 << bit) != 0)
    }

    /// Opened, and not looked at yet.
    pub(crate) fn is_new(&self, kind: u8) -> bool {
        !self.all_open() && self.kept.fresh & (1 << kind) != 0
    }

    pub(crate) fn any_new(&self) -> bool {
        !self.all_open() && self.kept.fresh != 0
    }

    /// The player has a building in hand: it is no longer new.
    pub(crate) fn seen(&mut self, kind: u8) {
        if self.kept.fresh & (1 << kind) != 0 {
            self.kept.fresh &= !(1 << kind);
            self.changed();
        }
    }

    /// Opens a building that the game itself advises.
    pub(crate) fn learn(&mut self, kind: u8) {
        if self.kept.kinds & (1 << kind) == 0 {
            self.kept.kinds |= 1 << kind;
            self.changed();
        }
    }

    /// Will the crown send another cart? (`World::crown_help`)
    pub(crate) fn may_be_helped(&self) -> bool {
        self.kept.helps < HELPS
    }

    pub(crate) fn helped(&mut self) {
        self.kept.helps += 1;
        self.changed();
    }

    /// Opens a page that the player found by its key, or by a button.
    pub(crate) fn turn_to(&mut self, page: Pane) {
        if let Some(bit) = PAGES.iter().position(|&other| other == page)
            && self.kept.pages & (1 << bit) == 0
        {
            self.kept.pages |= 1 << bit;
            self.changed();
        }
    }

    /// What happened in the village (`World::take_events`: kind, a, b, tick): some of it is a trouble.
    pub(crate) fn hear(&mut self, events: &[i32]) {
        for event in events.chunks_exact(4) {
            let need = match event[0] {
                1 => Need::Sickness,
                2 | 7 => Need::Raid,
                5 | 16 => Need::Death,
                8 => Need::Fire,
                9 => Need::Ruin,
                _ => continue,
            };
            self.kept.needs |= 1 << need as u8;
        }
    }

    /// Looks at the village and opens what is due. Gives what was not known before, in order.
    pub(crate) fn look(&mut self, world: &World, in_room: bool) -> Vec<u8> {
        let before = self.kept.clone();
        if world.tick().is_multiple_of(DAY) {
            self.kept.fresh = 0;
        }
        let facts = Facts::of(world);
        let mut trouble = |need: Need, now: bool| self.kept.needs |= u8::from(now) << need as u8;
        trouble(Need::Raid, world.battle_active() || world.raid_warning_ticks() > 0);
        trouble(Need::Sickness, world.sick() > 0);
        trouble(Need::Sorrow, world.tick() > DAY / 2 && world.happiness() < 40);
        trouble(Need::Death, world.vitals().get(9).is_some_and(|&unburied| unburied > 0));
        let (stocks, storage) = (world.stocks(), world.storage());
        trouble(Need::FullStores, stocks.iter().any(|&stock| stock >= storage));

        let mut new = Vec::new();
        for step in &STEPS {
            let called = step.needs.iter().any(|&need| self.kept.needs & (1 << need as u8) != 0);
            let bit = 1 << step.kind;
            let stands = facts.built[usize::from(step.kind)] > 0;
            if self.kept.kinds & bit == 0 && (called || stands || facts.opens(step)) {
                self.kept.kinds |= bit;
                self.kept.fresh |= bit;
                new.push(step.kind);
            }
        }
        // Coin comes with the first caravan, and other goods as loot.
        for (good, &stock) in stocks.iter().enumerate() {
            if stock > FOUNDING.get(good).copied().unwrap_or(0) {
                self.kept.goods |= 1 << good;
            }
        }
        let known = |kind: u8| self.kept.kinds & (1 << kind) != 0;
        let buildings: u32 = facts.built.iter().sum();
        let later = facts.day >= 2;
        for (bit, open) in [
            later || buildings >= 3,
            later || known(SAWMILL),
            facts.day >= 3 || known(TOWER),
            later || facts.people >= 15,
            later || known(MARKET) || in_room,
        ]
        .into_iter()
        .enumerate()
        {
            self.kept.pages |= u8::from(open) << bit;
        }
        if self.kept != before {
            self.changed();
        }
        if self.all_open() { Vec::new() } else { new }
    }

    /// What opens next: what lacks least first.
    pub(crate) fn coming(&self, facts: &Facts) -> Vec<&'static Step> {
        let mut coming: Vec<&Step> = STEPS.iter().filter(|step| !self.knows(step.kind)).collect();
        coming.sort_by_key(|step| {
            // (a building that itself still has to open is a long way off)
            let far = step
                .after
                .iter()
                .filter(|ask| matches!(ask, Built(kind, _) if !self.knows(*kind)))
                .count();
            let lacks = step.after.iter().filter(|&&ask| !facts.meets(ask)).count();
            (far, step.day, lacks)
        });
        coming
    }

    fn changed(&mut self) {
        self.revision += 1;
        let Some(path) = &self.path else { return };
        let written = serde_json::to_vec(&self.kept)
            .map_err(std::io::Error::other)
            .and_then(|bytes| crate::storage::replace_snapshot(path, &bytes));
        if let Err(error) = written {
            warn!("Could not keep what the village has discovered: {error}");
        }
    }
}

/// What a village is founded with (`World::new`): more of a good than this was found or made.
const FOUNDING: [i32; game_core::GOODS] = [160, 20, 70, 0, 0, 0, 0, 0, 30, 0, 360, 6, 0, 0, 0, 0, 0, 0, 0];

/// What was discovered is kept beside the save, with this suffix.
pub(crate) fn path_beside(save: &Path) -> PathBuf {
    let mut name = save.as_os_str().to_owned();
    name.push(".known");
    PathBuf::from(name)
}

/// The line in the tidings about what opened.
pub(crate) fn told(new: &[u8]) -> Option<String> {
    let names: Vec<&str> = new.iter().map(|&kind| name_of(kind)).collect();
    (!names.is_empty()).then(|| format!("You can build something new: {}.", list(&names)))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    const WOOD: usize = 0;

    /// Every kind that opens and can be paid for from nothing but what the open buildings make,
    /// however long it takes. `there` says whether the land has what a building must stand beside.
    /// With `days`, the day on which a step opens by itself has come for all of them.
    fn reachable(there: impl Fn(u8) -> bool, days: bool) -> BTreeSet<u8> {
        let mut kinds = BTreeSet::new();
        // The people always go and cut some wood: it is the one thing that needs nothing.
        let mut goods = BTreeSet::from([WOOD]);
        loop {
            let before = (kinds.len(), goods.len());
            for step in &STEPS {
                let opens = days
                    || step.after.iter().all(|ask| match ask {
                        Built(kind, _) => kinds.contains(kind),
                        People(_) => kinds.contains(&HOUSE) && kinds.contains(&FARM),
                        // the first upgrade of the hall is planks and stone, the next also brick, iron and gold
                        Hall(tier) => [&[1, 2][..], &[1, 2, 4], &[1, 2, 4, 6, 8]][*tier as usize - 1]
                            .iter()
                            .all(|good| goods.contains(good)),
                    });
                let building = &BUILDINGS[usize::from(step.kind)];
                let has = |list: &[(usize, i32)]| list.iter().all(|(good, _)| goods.contains(good));
                if opens && there(step.kind) && has(&building.cost) {
                    kinds.insert(step.kind);
                }
                if kinds.contains(&step.kind) && has(&building.inputs) {
                    goods.extend(building.outputs.iter().map(|(good, _)| *good));
                }
            }
            if (kinds.len(), goods.len()) == before {
                return kinds;
            }
        }
    }

    #[test]
    fn every_building_has_one_step() {
        let kinds: BTreeSet<u8> = STEPS.iter().map(|step| step.kind).collect();
        let all: BTreeSet<u8> = (0..BUILDINGS.len() as u8).filter(|&kind| kind != HALL && kind != game_core::SITE).collect();
        assert_eq!(kinds, all);
        assert_eq!(STEPS.len(), all.len());
    }

    #[test]
    fn nobody_gets_stuck_without_waiting() {
        let all: BTreeSet<u8> = STEPS.iter().map(|step| step.kind).collect();
        assert_eq!(reachable(|_| true, false), all, "each step can be reached by building alone");
    }

    #[test]
    fn poor_land_only_takes_away_what_stands_on_it() {
        // mines and pits beside a deposit, and what must stand on a shore
        let ground: [(&str, &[u8]); 4] = [
            ("no clay", &[CLAY_PIT]),
            ("no iron", &[IRON_MINE]),
            ("no gold", &[10]),
            ("no water", &[29, 35, 41]),
        ];
        for (land, gone) in ground {
            let left = reachable(|kind| !gone.contains(&kind), true);
            // what defends, feeds, heals and joins the village
            for kind in [
                HOUSE, FARM, ROAD, WOODCUTTER, SAWMILL, QUARRY, WELL, CHAPEL, 40, 39, 21, TOWER, WALL, GATE, MOAT, 25,
                BAKERY, LODGE, MARKET, 27, 51, 50, 30, 31,
            ] {
                let mended = left.contains(&kind);
                // (gold for a library comes from the market and the courthouse)
                assert!(mended, "{land}: {} cannot be built", name_of(kind));
            }
        }
    }

    #[test]
    fn a_step_never_asks_for_a_later_age() {
        for step in &STEPS {
            assert!(usize::from(step.age) < AGES.len() && usize::from(step.branch) < BRANCHES.len());
            for ask in step.after {
                if let Built(kind, _) = ask {
                    let asked = step_of(*kind).unwrap();
                    assert!(asked.age <= step.age, "{} before {}", name_of(step.kind), name_of(*kind));
                    assert!(asked.day <= step.day, "{} before {}", name_of(step.kind), name_of(*kind));
                }
            }
        }
    }

    #[test]
    fn defences_are_open_before_the_first_raid_can_come() {
        // raids are warned of from day 4 on (`RAID_FROM_TICK`)
        for kind in [TOWER, BARRACKS, 21] {
            assert!(step_of(kind).unwrap().day <= 3, "{}", name_of(kind));
            assert!(step_of(kind).unwrap().needs.contains(&Need::Raid));
        }
    }

    #[test]
    fn a_new_village_starts_small_and_a_waiting_one_learns_it_all() {
        let mut world = World::new(1337, 0, 0);
        let mut discovery = Discovery::new(&world, None);
        let known = |discovery: &Discovery| STEPS.iter().filter(|step| discovery.knows(step.kind)).count();
        assert_eq!(known(&discovery), 3);
        assert!(discovery.knows_good(WOOD) && !discovery.knows_good(1) && !discovery.knows_good(4));
        assert!(!discovery.knows_page(Pane::Stock) && discovery.knows_page(Pane::Build));
        assert!(!discovery.any_new(), "what it starts with is no news");
        let mut most = 0;
        while world.tick() < 11 * DAY {
            world.step();
            if world.tick().is_multiple_of(EVERY) {
                most = most.max(discovery.look(&world, false).len());
            }
        }
        assert_eq!(known(&discovery), STEPS.len());
        assert!(PAGES.iter().all(|&page| discovery.knows_page(page)));
        assert!(most <= 9, "{most} at once is too much to take in");
    }

    #[test]
    fn trouble_opens_its_remedy_at_once() {
        let world = World::new(1337, 0, 0);
        let mut discovery = Discovery::new(&world, None);
        discovery.hear(&[8, 0, 0, 5]);
        let new = discovery.look(&world, false);
        assert!(new.contains(&WELL) && new.contains(&50), "{new:?}");
        assert!(discovery.is_new(WELL));
        discovery.seen(WELL);
        assert!(!discovery.is_new(WELL) && discovery.knows(WELL));
    }

    #[test]
    fn a_saved_village_keeps_what_it_knows_and_an_old_one_knows_everything() {
        let dir = std::env::temp_dir().join(format!("flanders-known-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let save = dir.join("village.snapshot");
        let mut world = World::new(1337, 0, 0);
        let mut discovery = Discovery::new(&world, Some(&save));
        discovery.learn(SAWMILL);
        while world.tick() < 8 {
            world.step();
        }
        let again = Discovery::new(&world, Some(&save));
        assert!(again.knows(SAWMILL) && !again.knows(BARRACKS) && !again.all_open());
        std::fs::remove_dir_all(&dir).unwrap();
        let mut old = Discovery::new(&world, Some(&save));
        assert!(old.all_open() && old.knows(BARRACKS) && old.knows_page(Pane::Embassy));
        old.set_everything(false);
        assert!(!old.knows(BARRACKS) && old.knows(FARM));
    }

    #[test]
    fn a_village_that_begins_again_discovers_again() {
        let dir = std::env::temp_dir().join(format!("flanders-again-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (save, archive) = (dir.join("village.snapshot"), dir.join("village.snapshot.restart-archive"));
        let mut world = World::new(1337, 0, 0);
        let mut discovery = Discovery::new(&world, Some(&save));
        discovery.learn(BARRACKS);
        (0..3).for_each(|_| discovery.helped());
        while world.tick() < 8 {
            world.step();
        }
        let before = (game_core::world_restore(&world.snapshot()).unwrap(), discovery.revision());
        discovery.copy_beside(&archive);
        world.restart();
        discovery.begin_again(&world, None);
        assert!(!discovery.knows(BARRACKS) && discovery.knows(FARM) && discovery.may_be_helped());
        assert!(discovery.revision() > before.1);
        discovery.begin_again(&before.0, Some(&archive));
        assert!(discovery.knows(BARRACKS) && !discovery.may_be_helped() && !discovery.all_open());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_next_steps_say_what_they_wait_for() {
        let world = World::new(1337, 0, 0);
        let discovery = Discovery::new(&world, None);
        let facts = Facts::of(&world);
        let coming = discovery.coming(&facts);
        assert_eq!(coming.len(), STEPS.len() - 3);
        assert!(coming[..4].iter().any(|step| step.kind == SAWMILL));
        assert_eq!(missing(step_of(SAWMILL).unwrap(), &facts), "When you have a woodcutter, or on day 2");
        let market = missing(step_of(MARKET).unwrap(), &facts);
        assert_eq!(market, "When you have 2 farms (0 now) and 16 people (10 now), or on day 4");
        assert_eq!(told(&[SAWMILL, ROAD, WELL]).unwrap(), "You can build something new: Sawmill, Road and Well.");
        assert!(told(&[]).is_none());
    }

    #[test]
    fn the_founding_goods_are_those_of_the_rules() {
        assert_eq!(World::new(1337, 0, 0).stocks(), FOUNDING);
    }
}
