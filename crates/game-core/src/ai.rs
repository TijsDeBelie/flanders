//! The computer's villages for PVE games (see docs/PVE.md).
//!
//! An `Ai` is a controller that lives *outside* the `World` it plays (so snapshots, the state hash and the rules fingerprint do not change). It has no economy of its own:
//! every action is a call of the same public `World` method a signed player command would make (`place`, `upgrade`, `train`, `garrison_set`, `journey_start`,
//! `caravan_send`, `det_form`, `det_march`, ...), and when the world refuses (cannot afford, no room, no barracks, too soon) the AI waits. Its choices are a pure function of
//! its own seeded stream, the village's real numbers and the few numbers the page tells it about its target.
use crate::catalog::*;
use crate::march::{S_ARRIVED, S_BLOCKED, S_IDLE};
use crate::cities::{city, plots, polar, walls, City, Gift, Grade, Plot};
pub use crate::cities::LAYOUTS;
use crate::{battle, tactics, terrain, wilds, realm};
use crate::military::*;
use crate::{Rng, World, DAY, GIFT_FLAG, JK_ENVOY, TREATY_TRADE, TREATY_PEACE, TREATY_ALLIANCE, CH_TRIBUTE, CH_SUMMONS, CH_AID, CH_PROGRESS, CH_COMMUTATION, CH_REVOLT};
use wasm_bindgen::prelude::*;

pub(crate) mod focus;
pub use focus::{Focus, FOCUSES};

/// How often (ticks) the AI looks at its village.
const PLAN_EVERY: u64 = 10;
/// Request kinds handed back to the page by `Ai::step`: [REQ_RAID, spearmen, archers, swordsmen, knights, catapults, rams].
pub const REQ_RAID: i32 = 1;
/// [REQ_LAND, army, territory, 0, 0, 0, 0]: this army stands beside the stone of a territory that an enemy holds with soldiers, and attacks them.
pub const REQ_LAND: i32 = 2;

const WOODCUTTER_K: u8 = 4;
const SAWMILL_KIND: u8 = 5;
const QUARRY: u8 = 6;
const IRON_MINE_K: u8 = 9;
const CHARCOAL_KIND: u8 = 11;
const SMELTER_KIND: u8 = 12;
const BLACKSMITH_KIND: u8 = 13;

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Army { Idle, Marching(u32), Waiting(u64, [u32; NK]) }

#[wasm_bindgen]
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Ai {
    rng: Rng,
    layout: u32,
    tag: i32,
    /// 0 a peaceful trader, 1 balanced, 2 warlike.
    aggr: u32,
    /// Per layout plot: 0 free, 1 placed, 2 given up.
    used: Vec<u8>,
    next_build: u64,
    next_train: u64,
    next_up: u64,
    next_research: u64,
    next_envoy: u64,
    next_offer: u64,
    next_caravan: u64,
    next_raid: u64,
    scan_cool: Vec<(u8, u64)>,
    no_up: Vec<(u32, u64)>,
    army: Army,
    /// The target village: position, how far its land reaches, its tag and the length of the way there; and what we know of its strength.
    target: Option<(f32, f32, f32, i32, f32)>,
    their_force: u32,
    raids: u32,
    /// The wild places (see wilds.rs): the expedition out now (army id, the place's centre, when it set out), when to look for the next, when to look at the roads, and the shafts a road was tried to.
    wild: Option<(u32, f32, f32, u64)>,
    next_wild: u64,
    next_road: u64,
    roads_tried: Vec<u32>,
    /// What it chose to do with its turns (written after the rest: games saved before this had none).
    #[serde(skip)] mind: focus::Mind,
    /// The villages whose land it may attack, as it was told a moment ago, and the army that has asked to.
    #[serde(skip)] enemies: Vec<i32>,
    #[serde(skip)] asked: u32,
}

/// Whether a building of this kind would stand where the wall is to come.
pub(crate) fn in_the_line(line: &[Plot], kind: u8, dx: i32, dy: i32) -> bool {
    let room = crate::footprint(kind, 0) + if kind == FARM { 1.6 } else { 3.0 };
    line.iter().any(|p| ((p.dx - dx) as f32).hypot((p.dy - dy) as f32) < room)
}

impl Army { fn idle(&self) -> bool { matches!(self, Army::Idle) } }

fn count(w: &World, kind: u8) -> u32 { w.buildings.iter().filter(|b| b.size_kind() == kind && b.hp > 0.0).count() as u32 }
/// Food in the stores (everything the villagers eat, counted in grain-equivalents of the cheapest: one meal each) against the heads to feed.
fn food_stock(w: &World) -> i64 { FOODS_LIST.iter().map(|&r| w.stock[r as usize].max(0) as i64).sum() }
const FOODS_LIST: [u8; 4] = [GR, FI, BD, SF];
fn affordable(w: &World, kind: u8) -> bool { DEFS[kind as usize].cost.iter().all(|&(r, n)| w.stock[r as usize] >= n) }

#[wasm_bindgen]
impl Ai {
    /// A controller for the village with this tag: `layout` is one of the `LAYOUTS` demo layouts.
    #[wasm_bindgen(constructor)]
    pub fn new(seed: u64, index: u32, layout: u32, tag: i32) -> Ai {
        let mut rng = Rng(seed ^ 0xA1_5EED_0F_C0DE ^ ((index as u64 + 1) << 40) ^ ((layout as u64) << 20));
        for _ in 0..4 { rng.next(); }
        let aggr = rng.range(3);
        let aggr = match city(layout).grade { Grade::Open => aggr.min(1), Grade::Watched => aggr, _ => aggr.max(1) };   // (who cannot defend himself does not pick fights)
        let used = vec![0; plots(layout).len()];
        Ai { rng, layout: layout % LAYOUTS, tag, aggr, used, next_build: 40, next_train: 0, next_up: 0, next_research: 0, next_envoy: 2 * DAY, next_offer: 6 * DAY, next_caravan: 6 * DAY, next_raid: 0, scan_cool: vec![], no_up: vec![], army: Army::Idle, target: None, their_force: 0, raids: 0, wild: None, next_wild: 4 * DAY, next_road: 0, roads_tried: vec![], enemies: vec![], asked: 0, mind: focus::Mind::default() }
    }

    pub fn layout_count() -> u32 { LAYOUTS }
    pub fn layout_name(i: u32) -> String { city(i).name.to_string() }
    pub fn layout(&self) -> u32 { self.layout }
    pub fn personality(&self) -> u32 { self.aggr }
    pub fn raids(&self) -> u32 { self.raids }

    /// The page tells the AI where its enemy lives: position, how far its land reaches, its tag and the length of the road there.
    pub fn set_target(&mut self, x: f32, y: f32, radius: f32, tag: i32, distance: f32) { self.target = Some((x, y, radius, tag, distance)); }
    /// What the AI can see of the enemy's strength (soldiers at home and in towers).
    pub fn observe(&mut self, force: u32) { self.their_force = force; }

    pub fn snapshot(&self) -> Vec<u8> { let mut out = bincode::serialize(self).unwrap_or_default(); out.extend(bincode::serialize(&self.mind).unwrap_or_default()); out }
    pub fn restore(bytes: &[u8]) -> Option<Ai> {
        let mut ai: Ai = bincode::deserialize(bytes).ok()?;
        let own = bincode::serialized_size(&ai).ok()? as usize;
        ai.mind = bytes.get(own..).filter(|rest| !rest.is_empty()).and_then(|rest| bincode::deserialize(rest).ok()).unwrap_or_default();
        if ai.used.len() != plots(ai.layout).len() { return None; }
        Some(ai)
    }

    #[cfg(any(test, feature = "tuning"))]
    pub(crate) fn target_tag(&self) -> i32 { self.target.map_or(0, |t| t.3) }
    /// How many soldiers the village has in all: home, in the queue, in towers and out marching.
    pub fn soldiers(&self, w: &World) -> u32 { Self::force(w) }

    /// The army's raiders came back (survivors and loot, as the battle's report gave them): they rejoin the village.
    pub fn returned(&mut self, w: &mut World, survivors: &[u32], loot: &[i32]) { w.return_army(survivors, loot); self.army = Army::Idle; self.next_raid = w.tick + self.cool(w.tick); }
    /// The attack was refused (the enemy could not be attacked now): the soldiers go home.
    pub fn refused(&mut self, w: &mut World, units: &[u32]) { w.return_refused_army(units); self.army = Army::Idle; self.next_raid = w.tick + DAY; }

    /// One tick of thought. Call after `World::step`. Returns requests for the page: [REQ_RAID, six soldier counts] when an army stands at the enemy's border and wants to attack.
    pub fn step(&mut self, w: &mut World) -> Vec<i32> {
        let mut out = vec![];
        self.army_step(w, &mut out);
        if w.tick % PLAN_EVERY != self.tag as u64 % PLAN_EVERY { return out; }
        if w.battle.is_some() {
            Self::buy_off(w);
            // (the timid stay behind their walls)
            if let Some((who, at)) = w.sally_wise().filter(|_| self.aggr > 0) { w.sally(who, at); }
            return out;
        }
        // what goes on by itself: supplies, hands, posts, letters and the king's demands
        self.provide(w);
        self.hurry(w);
        Self::resettle(w);
        Self::before_winter(w);
        Self::hands(w);
        self.free_plots(w);
        self.man_posts(w);
        self.diplomacy(w);
        self.expedition(w, &mut out);
        self.rule(w);
        // and the lord's own turn
        self.turn(w);
        out
    }
}

impl Ai {
    /// Tells it with whom it is at war now, so that it may take their land.
    pub fn hear_of_war(&mut self, enemies: Vec<i32>) { self.enemies = enemies; }

    /// Whether it can go out now to take land from an enemy.
    fn wants_land(&self, w: &World) -> bool { !self.enemies.is_empty() && self.wild.is_none() && w.tick >= self.next_wild }

    /// An enemy's territory within `reach` that `spare` soldiers can take, the nearest first, and how many to send. The bold go with just enough: whoever then sends help holds them off.
    fn land_of_enemies(&self, w: &World, reach: f32, spare: u32) -> Option<(f32, f32, u32)> {
        if self.enemies.is_empty() { return None; }
        let (hx, hy) = (w.buildings[0].x, w.buildings[0].y);
        let map = crate::shires::shires(w.seed); let more = [3, 1, 0][self.aggr as usize];
        let theirs = w.shires_taken().iter().filter(|t| !t.lived && self.enemies.contains(&t.tag) && w.shire_refusal(t.shire as usize) == -8).filter_map(|t| {
            let (s, need) = (map.list.get(t.shire as usize)?, t.storming().0);
            let far = (s.x - hx).hypot(s.y - hy);
            (far < reach && need + more <= spare).then_some((far, s.x, s.y, (need + more).max(crate::shires::GARRISON + 2)))
        });
        theirs.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, x, y, men)| (x, y, men))
    }

    fn city(&self) -> &'static City { city(self.layout) }
    fn has(&self, gift: Gift) -> bool { self.city().gifts.contains(&gift) }

    /// Once a day: what comes in from the lord's other lands, and what his drill-masters and masons have taught. Supplies fill the stores up to a level and no further, so nobody gets rich by
    /// robbing the same village every week.
    fn provide(&self, w: &mut World) {
        if w.tick % DAY >= PLAN_EVERY || w.tick < DAY { return; }
        let day = w.tick / DAY; let rank = self.city().grade as i32; let cap = w.storage_cap();
        let people = (w.population + Self::force(w)) as i32;
        let mut send = |good: u8, a_day: i32, level: i32| { let have = &mut w.stock[good as usize]; let level = level.min(cap); if *have < level { *have = (*have + a_day).min(level); } };
        if rank >= 2 {
            let k = rank - 1;
            send(GR, people * 2, people * 7); send(ST, 60 * k, 240); send(PL, 60 * k, 180); send(W, 40 * k, 200); send(TL, 3 * k, 12); send(BR, 15 * k, 60);
        }
        if self.has(Gift::Masons) { send(ST, 80, 320); send(BR, 45, 160); send(PL, 20, 140); }
        if self.has(Gift::Drill) { send(IR, 10, 60); send(TL, 6, 24); send(CH, 6, 40); send(PL, 20, 120); }
        if self.has(Gift::Builders) { send(PL, 25, 120); send(W, 40, 180); }
        if self.has(Gift::Granaries) { send(GR, people * 2, people * 9); }
        if self.has(Gift::Merchants) { send(GD, 45, 900); }
        if self.has(Gift::Drill) {
            for (from, studies) in [(6, tactics::PADDED_ARMOR), (12, tactics::SPEAR_DRILL | tactics::FIRE_ARROWS), (18, tactics::MAIL_ARMOR | tactics::TEMPERED_BLADES), (26, tactics::YEW_LONGBOWS | tactics::CAVALRY_TACK)] { if day >= from { w.military_tech |= studies; } }
            for k in 0..NK { w.vets[k] = w.vets[k].max(w.army[k] * (day as u32).min(20) / 25); }
        }
        if self.has(Gift::Masons) { if day >= 6 { w.military_tech |= tactics::MASONRY; } if day >= 20 { w.military_tech |= tactics::BALLISTICS; } }
    }

    /// Good builders: the sites and the bigger versions in the making go on twice as fast.
    fn hurry(&self, w: &mut World) {
        if !self.has(Gift::Builders) { return; }
        for b in w.buildings.iter_mut().filter(|b| b.kind == SITE && b.staff > 0) { b.progress = b.progress.saturating_add(4 * PLAN_EVERY as u32); }
        for work in w.build_time.upgrades.iter_mut().filter(|work| work.workers > 0) { work.done = work.done.saturating_add(4 * PLAN_EVERY as u32); }
    }

    /// The walls go up a few pieces at a time along their line, the towers first; where a road to another village comes through there is a gate. A piece that was broken down is laid again.
    /// The walls it can think of now: none before there are fields to live on, and a second ring only once there is a town for it.
    pub(crate) fn wall_plan(&self, w: &World) -> Vec<Plot> {
        let day = w.tick / DAY;
        if count(w, FARM) < 2 && day < 9 { return vec![]; }
        let mut line = walls(self.layout);
        if self.layout % LAYOUTS == 19 && w.population < 60 && day < 18 { line.retain(|p| p.dx * p.dx + p.dy * p.dy < 40 * 40); }
        line
    }

    /// How many pieces of its walls are still to be laid (none when it has no plan for walls).
    fn gaps(&self, w: &World) -> usize {
        self.wall_plan(w).iter().filter(|p| { let (x, y) = ((w.ox + p.dx) as f32, (w.oy + p.dy) as f32); !w.buildings.iter().any(|b| b.hp > 0.0 && matches!(b.size_kind(), WALL | GATE | FENCE | TOWER | KEEP) && (b.x - x).hypot(b.y - y) < 3.3) }).count()
    }

    fn wall_in(&self, w: &mut World) -> bool {
        let day = w.tick / DAY;
        if day < 4 || count(w, BARRACKS) == 0 { return false; }
        let line = self.wall_plan(w); if line.is_empty() { return false; }
        let at = |w: &World, p: &Plot| ((w.ox + p.dx) as f32, (w.oy + p.dy) as f32);
        let crossed = |w: &World, x: f32, y: f32| w.links.iter().any(|link| link.windows(2).any(|s| {
            let (ax, ay, dx, dy) = (s[0].0, s[0].1, s[1].0 - s[0].0, s[1].1 - s[0].1);
            let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy).max(1e-3)).clamp(0.0, 1.0);
            (ax + dx * t - x).hypot(ay + dy * t - y) < 3.1
        }));
        let mut open: Vec<Plot> = line.into_iter().filter(|p| { let (x, y) = at(w, p); !w.buildings.iter().any(|b| b.hp > 0.0 && matches!(b.size_kind(), WALL | GATE | FENCE | TOWER | KEEP) && (b.x - x).hypot(b.y - y) < 3.3) }).collect();
        if open.is_empty() { return false; }
        for p in open.iter_mut().filter(|p| p.kind == WALL) { let (x, y) = at(w, p); if crossed(w, x, y) { p.kind = GATE; } }
        open.retain(|p| p.kind != FENCE || { let (x, y) = at(w, p); !crossed(w, x, y) });
        open.sort_by_key(|p| match p.kind { TOWER => 0, GATE => 2, _ => 1 });
        let from = (w.tick / PLAN_EVERY) as usize * 5 % open.len().max(1);
        let (mut laid, mut looked) = (0, 0);
        for k in 0..open.len() {
            // the towers in their order, then the line from a place that moves on, so that a spot where nothing can stand does not hold up the rest
            let p = if k == 0 { open[0] } else { open[(from + k) % open.len()] };
            looked += 1; if looked > 6 || laid >= 4 { break; }
            let keep = |r: u8| match r { ST => 35, PL => 30, _ => 30 };
            if DEFS[p.kind as usize].cost.iter().any(|&(r, n)| w.stock[r as usize] < n + keep(r)) { continue; }
            for (ox, oy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1), (2, 0), (-2, 0), (0, 2), (0, -2)] {
                let code = w.can_place(p.kind, p.dx + ox, p.dy + oy);
                if code == 0 && w.place(p.kind, p.dx + ox, p.dy + oy, 0) >= 0 { laid += 1; if p.kind == TOWER { return true; } break; }
                if matches!(code, -2 | -6 | -20 | -27) { break; }
                // (a corner with no room for a tower gets a piece of wall, so that the ring still closes)
                if p.kind == TOWER && (ox, oy) == (0, -2) {
                    let free = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)].into_iter().find(|(ox, oy)| w.can_place(WALL, p.dx + ox, p.dy + oy) == 0);
                    if free.is_some_and(|(ox, oy)| w.place(WALL, p.dx + ox, p.dy + oy, 0) >= 0) { laid += 1; }
                }
            }
        }
        laid > 0
    }

    /// Walls grow thicker several pieces at a time (one by one a ring would take a year).
    fn raise_walls(&self, w: &mut World) -> bool {
        let day = w.tick / DAY; let masons = self.has(Gift::Masons) as u64;
        let grade = self.city().grade; if grade < Grade::Strong { return false; }
        let goal = (day >= 12 - 2 * masons) as u8 + (day >= 24 - 3 * masons) as u8 + (grade == Grade::Stronghold && day >= 48) as u8;
        let mut done = 0;
        for i in 0..w.buildings.len() {
            let b = &w.buildings[i];
            if !matches!(b.kind, WALL | GATE) || b.tier >= goal || b.hp <= 0.0 { continue; }
            if crate::catalog::upgrade_cost_for(b.kind, b.tier + 1).iter().any(|&(r, n)| w.stock[r as usize] < n + 30) { break; }
            if w.upgrade(i as u32) == 0 { done += 1; if done >= 4 { break; } }
        }
        done > 0
    }

    /// What is added to the buildings: galleries, spikes and engines on the defences of a strong city, and now and then something pretty on a house.
    fn fit_out(&mut self, w: &mut World) -> bool {
        let day = w.tick / DAY;
        if day < 7 || count(w, BARRACKS) == 0 { return false; }
        let grade = self.city().grade;
        let best = w.buildings.iter().filter(|b| b.kind == BARRACKS).map(|b| b.tier).max().unwrap_or(0);
        let mut wish: Vec<(u8, u8)> = vec![];
        if grade >= Grade::Strong {
            wish.extend([(BARRACKS, 2), (BARRACKS, 1), (TOWER, 1), (KEEP, 1), (GATE, 2), (KEEP, 0), (GATE, 0), (TOWER, 0), (BARRACKS, 5), (KEEP, 2)]);
            if best >= CROSSBOW_BARRACKS { wish.insert(2, (TOWER, TOWER_CROSSBOW_BIT)); }
            if grade == Grade::Stronghold && best >= GUN_BARRACKS { wish.insert(2, (TOWER, TOWER_GUN_BIT)); }
        }
        let dear = |w: &World, kind: u8, bit: u8| option_cost(kind, bit, DEFS[kind as usize].weight).iter().any(|&(r, n)| w.stock[r as usize] < n + if matches!(r, PL | ST) { 30 } else { 0 });
        for (kind, bit) in wish {
            if dear(w, kind, bit) { continue; }
            for i in 0..w.buildings.len() {
                let b = &w.buildings[i];
                if b.kind != kind || b.hp <= 0.0 || b.opts & (1 << bit) != 0 || kind == TOWER && battery_of(kind, bit) == 1 && grade == Grade::Stronghold && i % 2 == 0 { continue; }   // (every other tower of a stronghold waits for its gun)
                if w.set_option(i as u32, bit, true) == 0 { return true; }
            }
        }
        if w.stock[PL as usize] < 60 { return false; }
        let homes: Vec<usize> = w.buildings.iter().enumerate().filter(|(_, b)| b.kind == HOUSE && b.hp > 0.0).map(|(i, _)| i).collect();
        if homes.is_empty() { return false; }
        let i = homes[self.rng.range(homes.len() as u32) as usize];
        for bit in [self.rng.range(8) as u8, 3, 2] { if !dear(w, HOUSE, bit) && w.buildings[i].opts & (1 << bit) == 0 && w.set_option(i as u32, bit, true) == 0 { return true; } }
        false
    }

    pub(crate) fn force(w: &World) -> u32 {
        let home: u32 = w.army.iter().sum::<u32>() + w.queue.iter().sum::<u32>();
        let away: u32 = w.away.iter().sum::<u32>();
        let field: u32 = w.dets.iter().map(|d| d.units.iter().sum::<u32>()).sum();
        let towers: u32 = w.buildings.iter().map(|b| b.garrison as u32).sum();
        home + away + field + towers
    }
    fn cool(&self, _tick: u64) -> u64 { match self.aggr { 2 => 4 * DAY, 1 => 7 * DAY, _ => 11 * DAY } }

    // ------------------------------------------------------------------------------------------------ building
    /// The kinds the village needs, most needed first (the layout then says where).
    pub(crate) fn wants(&self, w: &World) -> Vec<u8> {
        let day = w.tick / DAY; let pop = w.population; let cap = w.capacity();
        let (houses, farms) = (count(w, HOUSE), count(w, FARM));
        let heads = (pop + Self::force(w)) as i64; let stock = food_stock(w);
        let (hungry, fed) = (stock < heads * 2, stock >= heads * if w.season() >= 2 { 5 } else { 4 });   // (no more mouths before a winter than the stores can feed)
        let n = |k: u8| count(w, k);
        let barracks_ok = n(BARRACKS) > 0;
        let mut v: Vec<u8> = vec![];
        let mut want = |c: bool, k: u8| { if c && !v.contains(&k) { v.push(k); } };
        // growth is paced by the calendar: the village does not out-build its food or its age (a player could do the same; the computer is simply not in a hurry)
        let max_pop = 20 + day as u32 * 5 + (day as u32) * (day as u32) / 10;
        want(houses < 2, HOUSE);
        want(farms < 1, FARM);
        want(n(WOODCUTTER_K) < 1, WOODCUTTER_K);
        want(pop >= 12 && n(SAWMILL_KIND) < 1, SAWMILL_KIND);
        want(pop >= 14 && day >= if self.city().grade == Grade::Open { 6 } else { 2 } && !barracks_ok, BARRACKS);
        want(hungry && farms < pop / 6 + 2, FARM);
        want(cap < pop + 6 + pop / 5 && cap < max_pop + 10 && fed, HOUSE);
        let grade = self.city().grade; let walled = !walls(self.layout).is_empty();
        let towers = match grade { Grade::Open => (day >= 9) as u32, _ if walled => 0, _ => (2 + day as u32 / 3).min(12) };   // (the towers of a walled city stand on its walls: see `wall_in`)
        want(barracks_ok && day >= 3 && n(TOWER) < towers, TOWER);   // bandits come about once a week: the walls and towers matter more than comfort
        want(barracks_ok && grade >= Grade::Strong && day >= 12 && n(KEEP) < 1, KEEP);
        want(barracks_ok && grade == Grade::Stronghold && day >= 9 && pop >= 40 && n(BARRACKS) < 2, BARRACKS);
        want(w.unburied > 0 && w.grave_plots() < w.graves_used + w.unburied, GRAVEYARD);   // (the dead lie in the open once the graves are full: sickness and gloom)
        want(farms < pop / if w.season() == 0 { 9 } else { 7 } + 2, FARM);
        want(pop >= 14 && n(SAWMILL_KIND) < 1 + pop / 40 + (w.stock[PL as usize] < 30) as u32 + (w.stock[PL as usize] < 30 && w.stock[W as usize] > 250) as u32, SAWMILL_KIND);
        want((n(WOODCUTTER_K) < 1 + pop / 50 || w.stock[W as usize] < 80) && n(WOODCUTTER_K) < 4, WOODCUTTER_K);
        want(pop >= 12 && n(QUARRY) < 1, QUARRY);
        want(pop >= 15 && n(WELL) < 1, WELL);
        want(pop >= 20 && n(STOREHOUSE) < 1 + pop / 30, STOREHOUSE);
        want(pop >= 16 && n(MARKET) < 1 && w.stock[PL as usize] >= 20, MARKET);
        want(pop >= 28 && n(CHAPEL) < 1, CHAPEL);
        // the cloth town (cloth.rs): sheep, a weaver and the hall, once there is bread to spare for them; merchants begin sooner
        let cloth = barracks_ok && fed && if self.has(Gift::Merchants) { day >= 14 && pop >= 40 } else { day >= 21 && pop >= 50 };
        want(barracks_ok && pop >= 30 && day >= 8 && n(LIBRARY) < 1, LIBRARY);   // the armoury's studies are made there
        want(barracks_ok && pop >= 35 && w.crime().level >= 12 && n(PRISON) < 1, PRISON);   // (crime.rs)
        want(pop >= 40 && day >= 12 && n(BLACKSMITH_KIND) < 1, BLACKSMITH_KIND);
        want(pop >= 45 && day >= 15 && n(IRON_MINE_K) < 1, IRON_MINE_K);
        want(pop >= 45 && day >= 15 && n(CHARCOAL_KIND) < 1, CHARCOAL_KIND);
        want(pop >= 45 && day >= 15 && n(IRON_MINE_K) > 0 && n(SMELTER_KIND) < 1, SMELTER_KIND);
        want(!walled && grade == Grade::Watched && day >= 18 && n(TOWER) >= 3 && w.stock[ST as usize] > 90 && n(WALL) < 12, WALL);
        want(self.has(Gift::Merchants) && pop >= 30 && n(MARKET) < 2 + (pop >= 60) as u32, MARKET);
        want(self.has(Gift::Merchants) && pop >= 35 && n(PLAZA) < 1 && w.stock[ST as usize] > 80, PLAZA);
        want(self.has(Gift::Drill) && pop >= 60 && n(BLACKSMITH_KIND) < 2, BLACKSMITH_KIND);
        let garden = plots(self.layout).iter().filter(|p| matches!(p.kind, PARK | GARDEN)).count() as u32;
        want(pop >= 30 && n(PARK) + n(GARDEN) < garden && w.stock[W as usize] > 120, if n(PARK) < garden / 2 { PARK } else { GARDEN });
        want(garden >= 6 && pop >= 40 && n(HOSPITAL) < 1, HOSPITAL);
        // (the hall is the largest building there is: it comes first, while there is still room for it)
        want(cloth && n(CLOTH_HALL) < 1 && affordable(w, CLOTH_HALL), CLOTH_HALL);
        want(pop + 12 > cap && cap < max_pop + 10 && fed && w.stock[W as usize] > 100, HOUSE);
        want(cloth && n(CLOTH_HALL) > 0 && n(PASTURE) < 1 + pop / 90, PASTURE);
        want(cloth && n(CLOTH_HALL) > 0 && n(PASTURE) > 0 && n(WEAVER) < 1 + pop / 120, WEAVER);
        v
    }

    fn cooling(&self, kind: u8, tick: u64) -> bool { self.scan_cool.iter().any(|&(k, t)| k == kind && t > tick) }

    /// A plot whose building was lost (burnt, razed) is free again.
    fn free_plots(&mut self, w: &World) {
        if w.tick % (DAY / 4) >= PLAN_EVERY { return; }
        for (i, p) in plots(self.layout).iter().enumerate() {
            if self.used[i] == 1 && !w.buildings.iter().any(|b| b.size_kind() == p.kind && b.hp > 0.0 && (b.x - (w.ox + p.dx) as f32).abs() < 10.0 && (b.y - (w.oy + p.dy) as f32).abs() < 10.0) { self.used[i] = 0; }
        }
    }

    /// Raise a building of this kind: on a plot of the plan first (the nearest free one), then wherever it can stand.
    fn raise(&mut self, w: &mut World, kind: u8) -> bool {
        if !affordable(w, kind) { return false; }
        // the barracks come first: until they stand, the stone and planks they need are not spent on anything else
        if count(w, BARRACKS) == 0 && kind != BARRACKS && self.wants(w).contains(&BARRACKS) && DEFS[kind as usize].cost.iter().any(|&(r, n)| (r == ST && w.stock[ST as usize] - n < 30) || (r == PL && w.stock[PL as usize] - n < 25)) { return false; }
        let mut tried = 0;
        for (i, p) in plots(self.layout).iter().enumerate() {
            if p.kind != kind || self.used[i] != 0 { continue; }
            tried += 1; if tried > 3 { break; }   // a few plots per look: the rest wait for the land to grow
            match self.try_plot(w, kind, p.dx, p.dy) {
                Some(true) => { self.used[i] = 1; self.after_build(w); return true; }
                Some(false) => { self.used[i] = 2; }
                None => {}
            }
        }
        if self.cooling(kind, w.tick) { return false; }
        if self.scan(w, kind) { self.after_build(w); return true; }
        self.scan_cool.retain(|&(_, t)| t > w.tick); self.scan_cool.push((kind, w.tick + DAY / 4));
        false
    }

    /// A village with hardly anyone left gets another start: landless families come to live in it, bring what they own and lay the dead to rest. Once in eight days at most, and never
    /// while it is fought over.
    fn resettle(w: &mut World) {
        if w.tick < 10 * DAY || w.tick % (8 * DAY) >= PLAN_EVERY || w.population >= 14 { return; }
        let heads = w.capacity().saturating_sub(w.population).min(8); w.arrive(heads);
        let laid = w.unburied.div_ceil(2); w.unburied -= laid; w.buried += laid;
        let people = (w.population + Self::force(w)) as i32;
        for (good, least) in [(GR, people * 12), (W, 90), (PL, 20)] { let have = &mut w.stock[good as usize]; *have = (*have).max(least); }
        w.staffing();
    }

    fn after_build(&mut self, w: &World) { let pause = 20 + self.rng.range(30) as u64; self.next_build = w.tick + if self.has(Gift::Builders) { pause / 2 } else { pause }; }

    /// Try a plot and a few spots round it. Some(true) built, Some(false) given up (nothing works here), None wait (too poor, or outside the land for now).
    fn try_plot(&self, w: &mut World, kind: u8, dx: i32, dy: i32) -> Option<bool> {
        let mut outside = false; let line = self.wall_line(kind);
        for (ox, oy) in [(0, 0), (3, 0), (-3, 0), (0, 3), (0, -3), (4, 4), (-4, -4), (4, -4), (-4, 4), (6, 0), (-6, 0), (0, 6), (0, -6)] {
            if in_the_line(&line, kind, dx + ox, dy + oy) { continue; }
            match w.can_place(kind, dx + ox, dy + oy) {
                0 => { let rot = if kind == WALL || kind == TOWER { 0 } else { 0 }; if w.place(kind, dx + ox, dy + oy, rot) >= 0 { return Some(true); } }
                -6 => return None,
                -2 => outside = true,
                _ => {}
            }
        }
        if outside { None } else { Some(false) }
    }

    /// Where its walls will stand, for a building that is not part of them: a farm on that line would leave a hole in the ring for good.
    fn wall_line(&self, kind: u8) -> Vec<Plot> { if matches!(kind, WALL | GATE | FENCE | TOWER | KEEP) { vec![] } else { walls(self.layout) } }

    /// Look for a spot that works round the hall, in widening rings (for buildings that need a deposit or a forest, and when the layout is used up).
    fn scan(&mut self, w: &mut World, kind: u8) -> bool {
        let start = self.rng.range(16) as f32 * 22.5; let line = self.wall_line(kind);
        let mut r = 12.0f32;
        while r <= 100.0 {
            let n = ((r * 0.6).max(8.0)) as u32;
            for k in 0..n {
                let (dx, dy) = polar(r, start + 360.0 * k as f32 / n as f32);
                if in_the_line(&line, kind, dx, dy) { continue; }
                match w.can_place(kind, dx, dy) { 0 => { if w.place(kind, dx, dy, 0) >= 0 { return true; } } -6 => return false, _ => {} }
            }
            r += 6.0;
        }
        false
    }

    /// When the bread runs out every hand goes to the fields (and to the woods while there is little wood): the workshops, the quarries and the drill-masters wait until there is food for
    /// some days again. Hands shared out over every workshop is how a hungry village starves.
    fn hands(w: &mut World) {
        let heads = (w.population + Self::force(w)) as i64; let food = food_stock(w);
        let (lean, fed) = (food < heads * 2, food >= heads * 3);
        let wood = w.stock[W as usize] < 60 + 2 * w.winter_need().max(0);
        // without planks and stone nothing that burnt is raised again: one saw and one quarry go on unless there is no bread at all
        let (planks, stone) = (w.stock[PL as usize] < 60 && w.stock[W as usize] > 60, w.stock[ST as usize] < 40);
        let first = |w: &World, kind: u8| w.buildings.iter().position(|b| b.kind == kind);
        let kept = if food < heads / 2 { [None; 2] } else { [first(w, SAWMILL_KIND).filter(|_| planks), first(w, QUARRY).filter(|_| stone)] };
        for i in 0..w.buildings.len() {
            let b = &w.buildings[i];
            if DEFS[b.kind as usize].jobs == 0 || matches!(b.kind, FARM | GRAVEYARD | HOSPITAL) { continue; }
            let needed = crate::staffed_first(b.kind) && (b.kind != WOODCUTTER_K || wood) || kept.contains(&Some(i));
            if lean && !needed && b.target != 0 { w.set_workers(i as u32, 0); }
            else if (fed || needed) && b.target == 0 { w.set_workers(i as u32, -1); }
        }
    }

    /// Winter fields give a third of what autumn's do and the stores hold a few days: haystacks beside every field from the summer on, and smaller helpings while the bread runs low.
    fn before_winter(w: &mut World) {
        let heads = (w.population + Self::force(w)) as i64; let food = food_stock(w); let season = w.season();
        let rations = if food < heads * 2 || season == 3 && food < heads * 4 { 1 } else if food >= heads * 5 || season != 3 && food >= heads * 3 { 0 } else { w.realm.rations as i32 };
        if w.realm.rations as i32 != rations { w.realm_act(2, rations); }
    }

    /// Haystacks beside a field, for the winter.
    fn haystack(w: &mut World) -> bool {
        if w.season() == 0 { return false; }
        const HAYSTACKS: u8 = 1;
        let firewood = 2 * w.winter_need().max(0) + 40;
        let cost = crate::option_cost(FARM, HAYSTACKS, DEFS[FARM as usize].weight);
        if cost.iter().any(|&(r, n)| w.stock[r as usize] < n + if r == W { firewood } else { 0 }) { return false; }
        w.buildings.iter().position(|b| b.kind == FARM && b.hp > 0.0 && b.opts & (1 << HAYSTACKS) == 0).is_some_and(|i| w.set_option(i as u32, HAYSTACKS, true) == 0)
    }

    /// Pay raiders to turn back when they are far too many for the soldiers at home and there is gold enough left for bread. The price rises each time (see bribe.rs), so it is no way of life.
    fn buy_off(w: &mut World) {
        let price = w.bribe_price();
        if price < 0 || w.stock[GD as usize] < price + 150 { return; }
        let Some(b) = &w.battle else { return };
        let count = |side: u8| b.units.iter().filter(|u| u.side == side && u.alive && u.kind != MILITIA).map(|u| u.men()).sum::<u32>();
        if count(1) > count(0) + count(0) / 2 + 4 { w.bribe(); }
    }

    /// Mend what a raid or a fire left, as a player would by hand: the hall before anything, then what feeds, houses and warms people, then the rest, the worst first. Ruins are
    /// raised again only with the homes and farms standing whole. One thing a look, and never the last of the firewood.
    pub(crate) fn mend(&mut self, w: &mut World) -> bool {
        let firewood = if w.season() >= 2 { 2 * w.winter_need().max(0) } else { 0 };
        let spare = |w: &World, cost: &[Amount]| w.can_afford(cost) && cost.iter().all(|&(r, n)| r != W || w.stock[W as usize] - n >= firewood);
        let mut hurt: Vec<((bool, u8, u32), usize)> = w.buildings.iter().enumerate()
            .filter(|(_, b)| b.burning <= 0.0 && b.hp < 0.8 * battle::max_hp(b.kind, b.tier))
            .map(|(i, b)| ((b.kind != TOWN_HALL, World::recovery_priority(b.kind), (b.hp / battle::max_hp(b.kind, b.tier) * 100.0) as u32), i)).collect();
        hurt.sort();
        for &(_, i) in hurt.iter().take(8) {
            let b = &w.buildings[i];
            let cost = World::repair_cost_frac(b.kind, b.tier, 1.0 - b.hp / battle::max_hp(b.kind, b.tier));
            if spare(w, &cost) && w.repair(i as u32) == 0 { return true; }
        }
        if hurt.first().is_some_and(|((_, supplies, _), _)| *supplies == 0) { return false; }
        let mut ruins: Vec<(u8, usize)> = w.ruins.iter().enumerate().map(|(i, r)| (World::recovery_priority(r[3] as u8), i)).collect();
        ruins.sort();
        for &(_, i) in &ruins {   // (many cannot be raised again, something else stands there now: `rebuild` refuses those)
            let r = w.ruins[i];
            if spare(w, &World::rebuild_cost(r[3] as u8, r[4] as u8)) && w.rebuild(i as u32) == 0 { return true; }
        }
        false
    }

    /// Upgrade something when there is plenty to spare. Returns whether one was done.
    fn upgrades(&mut self, w: &mut World, part: focus::Kinds) -> bool {
        let day = w.tick / DAY; let pop = w.population;
        if count(w, BARRACKS) == 0 && day < 12 { return false; }   // the barracks' stone and planks come first
        let (rich_w, rich_pl, rich_st) = (w.stock[W as usize] > 140, w.stock[PL as usize] > 50, w.stock[ST as usize] > 60);
        if !(rich_w && rich_pl || rich_st) { return false; }
        // what is worth a bigger version, and how far (a village first grows outwards, then up)
        let step = |c: bool| -> u8 { c as u8 };
        let (grade, sooner) = (self.city().grade, if self.has(Gift::Masons) { 3 } else { 0 });
        let target = |b: &crate::Building| -> u8 {
            match b.kind {
                TOWER if grade == Grade::Open => step(day >= 24),
                TOWER | KEEP if grade >= Grade::Strong => step(day >= 9 - sooner) + step(day >= 17 - sooner) + step(grade == Grade::Stronghold && day >= 32 - sooner),
                BARRACKS if grade == Grade::Open => step(day >= 20),
                BARRACKS if grade >= Grade::Strong => step(day >= 6) + step(day >= 13) + step(day >= 24),
                WALL if grade >= Grade::Strong => 0,
                TOWN_HALL => step(pop >= 22) + step(pop >= 45 && day >= 10) + step(pop >= 80 && day >= 25),
                HOUSE => step(day >= 6 && pop >= 20) + step(day >= 18 && pop >= 50),
                FARM => step(day >= 8) + step(day >= 24),
                BARRACKS => step(day >= 7) + step(day >= 16) + step(day >= 30),
                PRISON => step(day >= 22 && w.crime().level >= 25),
                CLOTH_HALL => step(day >= 26) + step(day >= 34) + step(day >= 44),
                LIBRARY => step(day >= 14) + step(day >= 24) + step(day >= 36),
                TOWER => step(day >= 12) + step(day >= 26),
                WALL => step(day >= 30),
                KEEP | CHAPEL | MARKET | STOREHOUSE | SAWMILL_KIND | QUARRY => step(day >= 14),
                _ => 0,
            }
        };
        let order = |k: u8| match k { TOWN_HALL => 0, FARM => 1, HOUSE => 2, BARRACKS => 3, TOWER => 4, _ => 5 };
        let mut best: Option<(u32, usize)> = None;
        for (i, b) in w.buildings.iter().enumerate() {
            if !part.has(b.kind) || b.tier >= target(b).min(max_tier(b.kind)) || b.hp <= 0.0 || self.no_up.iter().any(|&(j, t)| j == i as u32 && t > w.tick) { continue; }
            let key = order(b.kind) * 1000 + b.tier as u32 * 100 + (i as u32).min(99);
            if best.map_or(true, |(k, _)| key < k) { best = Some((key, i)); }
        }
        let Some((_, i)) = best else { return false };
        match w.upgrade(i as u32) {
            0 => { self.next_up = w.tick + if self.has(Gift::Builders) { 10 } else { 25 }; true }
            -6 => false,
            _ => { self.no_up.retain(|&(_, t)| t > w.tick); self.no_up.push((i as u32, w.tick + 3 * DAY)); false }
        }
    }

    /// Buy what the land does not give (stone where there is no quarry, tools, planks) at the market with the coin it earns, as a player may.
    fn shop(&mut self, w: &mut World) -> bool {
        if count(w, MARKET) == 0 { return false; }
        let gold = w.stock[GD as usize];
        if food_stock(w) < 5 * (w.population + Self::force(w)) as i64 && gold >= 60 {   // (bread before anything: a hungry village cannot work its fields either)
            let left = World::market_slot(GR).map_or(0, |slot| w.market_left(slot));   // (what the merchants still have: asking for more buys nothing)
            for part in [4, 2, 1] { if left >= part * 20 && w.buy(GR, part * 20) == 0 { return true; } }
        }
        if count(w, BARRACKS) == 0 {   // (no village makes tools before it has a smithy, and new barracks after a fire need some)
            if gold >= 40 && DEFS[BARRACKS as usize].cost.iter().any(|&(r, n)| r == TL && w.stock[TL as usize] < n) { return w.buy(TL, 1) == 0; }
        }
        // what is short, the rarest first; when the merchants are out of one thing the next is asked for (a chest full of gold and no planks is no way to run a village)
        for (good, least, coins) in [(TL, 4, 90), (PL, 50, 120), (ST, 70, 120)] {
            if good == TL && count(w, BARRACKS) == 0 { continue; }
            if w.stock[good as usize] < least && gold >= coins && w.buy(good, if good == TL { 2 } else { 20 }) == 0 { return true; }
        }
        false
    }

    // ------------------------------------------------------------------------------------------------ soldiers
    /// How many soldiers the village should have by now, of all kinds and wherever they are.
    /// (One for three at work: more leaves the fields and the woods without hands; a strong city has bread from elsewhere and can spare more.)
    pub(crate) fn muster(&self, w: &World) -> u32 {
        let d = (w.tick / DAY) as u32; let pop = w.population; let drill = self.has(Gift::Drill) as u32;
        let men = match self.city().grade {
            Grade::Open => (3 + d / 3 + pop / 20).min(pop / 8),
            Grade::Watched => (6 + 2 * d + pop / 6 + self.aggr * 2 + drill * 8).min(pop / 3),
            Grade::Strong => (12 + 5 * d / 2 + pop / 5 + drill * 10).min(pop / 2),
            Grade::Stronghold => (14 + 3 * d + pop / 4 + drill * 12).min(pop * 3 / 5),
        };
        (men * crate::cities::men_pct(self.layout) / 100).min(200)
    }

    /// The drill-masters are always found their hands first (an unstaffed barracks never finishes a recruit), and the towers are manned with archers, one a look; once they are full,
    /// crossbowmen are posted on the stone walls while the stores can spare the crossbows (two of the iron and tools are kept back for the smithy and the builders).
    pub(crate) fn man_posts(&mut self, w: &mut World) {
        for i in 0..w.buildings.len() { let b = &w.buildings[i]; if b.kind == BARRACKS && b.target < 0 { let n = (DEFS[BARRACKS as usize].jobs * (b.tier as u32 + 1)) as i32; w.set_workers(i as u32, n); } }
        let room = |b: &crate::Building| b.hp > 0.0 && (b.garrison as u32) < World::garrison_cap_of(b);
        let arms = CROSSBOW_ARMS.iter().all(|&(r, k)| w.stock[r as usize] >= k + 2);
        let Some(i) = w.buildings.iter().position(|b| matches!(b.kind, TOWER | KEEP) && room(b))
            .or_else(|| if arms { w.buildings.iter().position(|b| b.kind == WALL && room(b)) } else { None }) else { return };
        let cap = World::garrison_cap_of(&w.buildings[i]);
        let garrisoned: u32 = w.buildings.iter().map(|b| b.garrison as u32).sum();
        if w.army[1] >= 1 && garrisoned * 5 < Self::force(w) * 2 { let n = (w.buildings[i].garrison as u32 + 1).min(cap); w.garrison_set(i as u32, n); }
    }

    /// A study at the library that serves this part of the village.
    fn study(&mut self, w: &mut World, part: focus::Kinds) -> bool {
        if w.tick < self.next_research { return false; }
        let ids: &[u8] = match part { focus::Kinds::Army => &[0, 2, 3, 1, 4, 5, 13, 14, 7, 6], focus::Kinds::Defence => &[10, 15], focus::Kinds::Economy => &[8, 9, 12, 11] };
        let done = ids.iter().any(|&id| w.military_research(id) == 0);
        if done { self.next_research = w.tick + DAY; }
        done
    }

    /// Call up to three men to arms, as the army needs them.
    fn recruit(&mut self, w: &mut World) -> bool {
        if w.tick < self.next_train || count(w, BARRACKS) == 0 || w.queue.iter().sum::<u32>() >= 5 { return false; }
        if food_stock(w) < (w.population + Self::force(w)) as i64 * 2 { return false; }
        // a mix of what the barracks can make, tilted against what the last raiders brought (arrows glance off plate; spears answer riders): only what the world itself remembers is used, so a
        // restored game plays on the same
        let best = w.buildings.iter().filter(|b| b.kind == BARRACKS).map(|b| b.tier).max().unwrap_or(0);
        let short = self.muster(w).saturating_sub(Self::force(w)).min(if self.has(Gift::Drill) { 4 } else { 3 });
        let mut called = 0;
        for _ in 0..short { match Self::wanted_kind(w, best) { Some(k) if w.try_train(k, 1) == 0 => called += 1, _ => break } }
        if called > 0 { self.next_train = w.tick + 12; }
        called > 0
    }

    /// Siege engines, once the barracks can build them: one for every eight soldiers (rams first for gates, then catapults for stone), so raids can break more than timber.
    fn engine(&mut self, w: &mut World) -> bool {
        // (a tower, then a miner's set, for whoever is rich enough: they come along when the enemy has stone walls)
        if w.tick >= 14 * DAY && w.stock[PL as usize] >= 130 && w.stock[W as usize] >= 100 {
            for kind in [crate::works::GEAR_TOWER, crate::works::GEAR_MINER] { if w.works().gear[kind as usize] == 0 && w.gear_build(kind) == 0 { return true; } }
        }
        let best = w.buildings.iter().filter(|b| b.kind == BARRACKS).map(|b| b.tier).max().unwrap_or(0);
        let engines = w.army[4] + w.army[5] + w.queue[4] + w.queue[5];
        if w.tick < 12 * DAY || engines >= Self::force(w) / 8 || w.queue.iter().sum::<u32>() >= 5 { return false; }
        let k = if best >= UNITS[4].tier && w.army[5] + w.queue[5] > w.army[4] + w.queue[4] { 4 } else if best >= UNITS[5].tier { 5 } else { return false };
        w.stock[PL as usize] >= 60 && w.stock[W as usize] >= 60 && w.try_train(k, 1) == 0
    }

    /// The soldier kind this army is furthest short of, given the barracks tier and the survivors of the last raid on this village (the report keeps their kinds).
    #[cfg(test)] pub(crate) fn wanted_kind_for_tests(w: &World, best: u8) -> Option<u8> { Self::wanted_kind(w, best) }
    fn wanted_kind(w: &World, best: u8) -> Option<u8> {
        let raiders: [u32; NK] = if w.report.len() >= 6 + NK { std::array::from_fn(|k| w.report[6 + k].max(0) as u32) } else { [0; NK] };
        let (light, heavy) = (raiders[0] + raiders[1], raiders[2] + raiders[3]);
        let mut weight: [u32; 4] = match best { 0 => [5, 4, 0, 0], 1 => [4, 3, 3, 0], _ => [3, 3, 3, 2] };
        if heavy > light { weight[1] /= 2; weight[2] += 2; }
        if light > heavy { weight[1] += 2; }
        if raiders[3] >= 2 { weight[0] += 2; }
        let towers: u32 = w.buildings.iter().map(|b| b.garrison as u32).sum();
        let have: [u32; 4] = std::array::from_fn(|k| w.army[k] + w.queue[k] + if k == 1 { towers } else { 0 });
        let (total, wsum): (u32, u32) = (have.iter().sum(), weight.iter().sum());
        (0..4u8).filter(|&k| weight[k as usize] > 0 && UNITS[k as usize].tier <= best && UNITS[k as usize].cost.iter().all(|&(r, n)| w.stock[r as usize] >= n)
                && !(w.stock[W as usize] < 40 && k != 2 && k != 3) && !(k == 1 && w.stock[PL as usize] < 40))
            .max_by_key(|&k| (weight[k as usize] as i64 * (total as i64 + 1) - have[k as usize] as i64 * wsum as i64, std::cmp::Reverse(k)))
    }

    // ------------------------------------------------------------------------------------------------ diplomacy and trade
    fn diplomacy(&mut self, w: &mut World) {
        let Some((_, _, _, tag, dist)) = self.target else { return };
        let day = w.tick / DAY;
        let rel = w.relation(tag);
        if w.tick >= self.next_envoy && day >= 3 {
            self.next_envoy = w.tick + (3 + self.rng.range(4) as u64) * DAY;
            let hostile = rel < -20 || (self.aggr == 2 && rel < 10);
            if !hostile && w.stock[GD as usize] >= 40 { w.journey_start(JK_ENVOY, tag, 0, dist); }
        }
        // an offer of a trade pact once its friendship allows it, and not again for ten days whatever the answer
        if rel >= 20 && !w.has_treaty(tag, TREATY_TRADE) && w.tick >= self.next_offer { self.next_offer = w.tick + 10 * DAY; w.journey_start(TREATY_TRADE, tag, 30, dist); }
        // surplus goods to a trading partner
        if w.tick >= self.next_caravan && w.has_treaty(tag, TREATY_TRADE) && rel >= 10 {
            self.next_caravan = w.tick + (5 + self.rng.range(5) as u64) * DAY;
            let reserve = w.estate.grain.max(120) + 100;
            if w.stock[GR as usize] > reserve + 120 { let amount = ((w.stock[GR as usize] - reserve) / 3).clamp(20, 200); w.caravan_send(GR, amount, tag, dist, 0); }
            else if w.stock[ST as usize] > 220 { w.caravan_send(ST, 60, tag, dist, 0); }
        }
    }

    /// A gift to the village with this tag, at this distance, with these goods in store and so many people: help in need from whoever does not dislike it, and now and then a present from a
    /// friend. Asked once a day; no more than one gift at a time is on the road. Whether something set out.
    pub fn give(&mut self, w: &mut World, tag: i32, distance: f32, theirs: &[i32], people: u32) -> bool {
        if tag == 0 || tag == self.tag || theirs.len() < N_RES || w.battle.is_some() || w.raid_warning_ticks > 0 { return false; }
        if w.caravans.iter().any(|c| c.to == tag && c.res & GIFT_FLAG != 0) { return false; }
        let (day, rel, temper) = (w.tick / DAY + self.tag.unsigned_abs() as u64, w.relation(tag), self.aggr.min(2) as usize);
        let at_home = (w.population + Self::force(w)) as i32;
        // what it can miss of a good: a third of all above what its own people need
        let spare = |good: u8| {
            let keep = match good { GR => at_home * 6 + 80, W => 150, ST => 120, PL => 90, _ => 60 };
            ((w.stock[good as usize] - keep) / 3).min(40)
        };
        let food: i64 = FOODS_LIST.iter().map(|&r| theirs[r as usize].max(0) as i64).sum();
        let need = if food < people as i64 * 2 { Some(GR) } else if theirs[W as usize] < people as i32 / 2 { Some(W) } else { None };
        let good = match need {
            Some(good) if day % 3 == 0 && rel >= [0, 10, 30][temper] => good,
            _ if day % 8 == 0 && rel >= [30, 40, 60][temper] => *[GR, W, ST, PL, BR, WL, LK].iter().max_by_key(|&&g| (spare(g), std::cmp::Reverse(g))).unwrap_or(&GR),
            _ => return false,
        };
        let amount = spare(good);
        amount >= 10 && w.caravan_send(good | GIFT_FLAG, amount, tag, distance, 0) == 0
    }

    // ------------------------------------------------------------------------------------------------ raids
    /// The army it could send against its target now, when it is ready to and has reason to.
    fn may_raid(&self, w: &World) -> Option<[u32; NK]> {
        let (_, _, _, tag, _) = self.target?;
        if !self.army.idle() || w.battle.is_some() || w.tick < self.next_raid { return None; }
        let first = [26u64, 16, 10][self.aggr as usize];
        let first = if self.city().grade >= Grade::Strong { first.max(18) } else { first };
        if w.tick / DAY < first || w.has_treaty(tag, TREATY_PEACE) || w.has_treaty(tag, TREATY_ALLIANCE) { return None; }
        let revenge = w.relation(tag) < -30;
        let stay = (Self::force(w) / 4).max(3);                     // a quarter stays home
        let ready: u32 = w.army[..4].iter().sum();   // the engines do not count as men: they go along with whatever marches
        if ready <= stay { return None; }
        // (an army is meant to be a fight, not an execution: a mighty lord sends no more than it takes)
        let send = (ready - stay).min(8 + self.their_force.saturating_mul([12, 14, 17][self.aggr as usize]) / 10);
        let need = (self.their_force.saturating_mul([14, 10, 7][self.aggr as usize]) / 10).max(6 + self.aggr * 2) / if revenge { 2 } else { 1 };
        if send < need { return None; }
        let units: [u32; NK] = std::array::from_fn(|k| if k >= 4 { w.army[k].min(1 + send / 8) } else { w.army[k] * send / ready.max(1) });
        (units[..4].iter().sum::<u32>() > 0).then_some(units)
    }

    fn consider_raid(&mut self, w: &mut World) -> bool {
        let Some((tx, ty, tr, _, _)) = self.target else { return false };
        let Some(units) = self.may_raid(w) else { return false };
        let (hx, hy) = (w.buildings[0].x, w.buildings[0].y);
        let (dx, dy) = (hx - tx, hy - ty); let dl = (dx * dx + dy * dy).sqrt().max(1.0);
        let stand = tr + 12.0;
        let (px, py) = (tx + dx / dl * stand, ty + dy / dl * stand);
        let id = w.det_form_inner(units);
        if id == 0 { self.next_raid = w.tick + DAY / 2; return false; }
        if w.det_march_inner(id, px, py, Some((tx, ty)), false) != 0 {
            self.disband(w, id);
            self.next_raid = w.tick + DAY; return false;   // no way through: the men go back to the barracks and it tries again another day
        }
        self.army = Army::Marching(id); self.raids += 1;
        true
    }

    // ------------------------------------------------------------------------------------------------ wild places
    /// The computer uses the wild places as a player would (only through the same `World` calls): tithes to the abbeys it has met, small parties to meet the monks
    /// and loot the ruins, a garrison for a mineshaft, a band to clear a camp it is clearly strong enough for, and a road out to every shaft it holds.
    fn expedition(&mut self, w: &mut World, out: &mut Vec<i32>) {
        w.wilds.fit(w.seed);
        // the monks: a tithe when their healing is due and someone is sick, or to keep their herbs coming
        let places = terrain::neutrals(w.seed);
        for (i, n) in places.iter().enumerate() {
            if n.0 != 0 || !w.neutral_done.get(i).copied().unwrap_or(false) { continue; }
            let p = w.wilds.places[i];
            if w.tick < p.sacked_until { continue; }
            let want = (w.sick > 0 && w.tick >= p.next_heal) || p.goodwill < wilds::HERBAL_GOODWILL + 5;
            if want && w.stock[GD as usize] >= w.tithe_cost() + 80 { w.wild_act(1, i as u32); break; }
        }
        if w.tick >= self.next_road { self.next_road = w.tick + 2 * DAY; self.roads_to_shafts(w); }
        for j in w.shires_to_yield(self.tag) { w.leave_shire(j, false); }
        for j in w.shires_to_settle() { w.settle_shire(j); }   // (what the village has grown over: see shires.rs)
        // an expedition out: it goes in when it stands at the place, and then marches home
        if let Some((id, tx, ty, since)) = self.wild {
            let Some(d) = w.dets.iter().find(|d| d.id == id) else { self.wild = None; return };
            let (st, near) = (d.state, (d.x - tx).hypot(d.y - ty) < 14.0);
            if (st == S_IDLE || st == S_ARRIVED) && near {
                match crate::shires::shires(w.seed).beside(tx, ty) {
                    // (whoever holds it is asked once; the answer has come when it looks again)
                    Some(j) if w.shire_refusal(j) == -8 && self.asked != id => { self.asked = id; out.extend([REQ_LAND, id as i32, j as i32, 0, 0, 0, 0]); return; }
                    Some(j) => { if w.shire_refusal(j) == 0 { w.claim_shire(id, 0); } }
                    None => { let _ = w.visit_neutral(id); }
                }
                if w.dets.iter().any(|d| d.id == id) { let _ = w.det_recall(id); }
                self.wild = None; self.next_wild = w.tick + 2 * DAY;
            } else if st == S_BLOCKED || st == S_IDLE || w.tick > since + 12 * DAY {
                if w.det_recall(id) != 0 { self.disband(w, id); }
                self.wild = None; self.next_wild = w.tick + DAY;
            }
        }
    }

    /// Send a party out to the wild places: what for, see `expedition`.
    fn explore(&mut self, w: &mut World) -> bool {
        let day = w.tick / DAY;
        if day < 4 || self.wild.is_some() || w.tick < self.next_wild || w.battle.is_some() || !self.army.idle() { return false; }
        w.wilds.fit(w.seed); let places = terrain::neutrals(w.seed);
        self.next_wild = w.tick + DAY;
        let (hx, hy) = (w.buildings[0].x, w.buildings[0].y);
        let stay = (Self::force(w) / 4).max(3);
        let foot: u32 = w.army[..4].iter().sum();
        if foot <= stay { return false; }
        let spare = foot - stay;
        const REACH_AI: f32 = 420.0;
        const REACH_WAR: f32 = 620.0;
        let near = |x: f32, y: f32| (x - hx).hypot(y - hy);
        // what to go for, cheapest first: monks to meet and ruins to loot (three spearmen), a shaft to hold (a garrison and two to walk home), a camp to clear (a strong band)
        let mut goal: Option<(f32, f32, [u32; NK])> = None;
        let small = |w: &World| -> Option<[u32; NK]> { let mut u = [0u32; NK]; let mut left = 3u32; for k in 0..4 { let n = w.army[k].min(left); u[k] = n; left -= n; } (left == 0).then_some(u) };
        let mut first: Vec<(f32, usize)> = places.iter().enumerate().filter(|(i, n)| (n.0 == 0 || n.0 == 1) && !w.neutral_done[*i] && near(n.1, n.2) < REACH_AI && !(n.0 == 0 && w.tick < w.wilds.places[*i].sacked_until)).map(|(i, n)| (near(n.1, n.2), i)).collect();
        first.sort_by(|a, b| a.0.total_cmp(&b.0));
        if let Some(&(_, i)) = first.first() { if let Some(u) = small(w) { goal = Some((places[i].1, places[i].2, u)); } }
        if goal.is_none() && day >= 8 && spare >= wilds::GARRISON_MAX + 2 && (w.wilds.shafts.iter().filter(|s| s.garrison.iter().sum::<u32>() > 0).count() as u32) < 1 + day as u32 / 20 {
            let shafts = terrain::mineshafts(w.seed);
            let mut free: Vec<(f32, usize)> = shafts.iter().enumerate().filter(|(j, m)| w.wilds.shafts[*j].garrison.iter().sum::<u32>() == 0 && near(m.1, m.2) < REACH_AI && w.nearest_outlaws(m.1, m.2) > wilds::OUTLAW_REACH * 0.5).map(|(j, m)| (near(m.1, m.2), j)).collect();
            free.sort_by(|a, b| a.0.total_cmp(&b.0));
            if let Some(&(_, j)) = free.first() {
                let mut u = [0u32; NK]; let mut left = wilds::GARRISON_MAX + 2;
                for k in 0..4 { let n = w.army[k].min(left); u[k] = n; left -= n; }
                if left == 0 { goal = Some((shafts[j].1, shafts[j].2, u)); }
            }
        }
        // an enemy's land, when enough men can be spared to drive off whoever is seen there
        if goal.is_none() && day >= 6 {
            if let Some((x, y, men)) = self.land_of_enemies(w, REACH_WAR, spare) {
                let mut u = [0u32; NK]; let mut left = men;
                for k in [2, 0, 3, 1] { let n = w.army[k].min(left); u[k] = n; left -= n; }
                if left == 0 && u[0] + u[1] + u[2] + u[3] > 0 { goal = Some((x, y, u)); self.next_wild = w.tick + [6, 4, 3][self.aggr as usize] * DAY; }
            }
        }
        // land: the nearest territory that nobody holds, while three times as many foot soldiers stay at home as keep watch out there
        if goal.is_none() && day >= 6 && foot >= crate::shires::GARRISON * 4 + w.shire_guards() * 3 {
            let map = crate::shires::shires(w.seed);
            let free = map.list.iter().enumerate().filter(|(j, s)| near(s.x, s.y) < REACH_AI && w.shire_refusal(*j) == 0 && w.nearest_outlaws(s.x, s.y) > wilds::OUTLAW_REACH * 0.4);
            if let Some((_, s)) = free.min_by(|a, b| near(a.1.x, a.1.y).total_cmp(&near(b.1.x, b.1.y))) {
                let mut u = [0u32; NK]; let mut left = crate::shires::GARRISON + 2;
                for k in 0..4 { let n = w.army[k].min(left); u[k] = n; left -= n; }
                if left == 0 { goal = Some((s.x, s.y, u)); }
            }
        }
        if goal.is_none() && day >= [16u64, 13, 10][self.aggr as usize] {
            // the strongest band it can spare, against the weakest camp in reach that it beats by a margin
            let mut u = [0u32; NK]; for k in 0..4 { u[k] = w.army[k] * spare / foot.max(1); }
            let power: f32 = (0..NK).map(|k| u[k] as f32 * UNITS[k].hp * UNITS[k].dmg / UNITS[k].cd.max(0.5)).sum();
            let mut camps: Vec<(f32, usize)> = places.iter().enumerate().filter(|(i, n)| n.0 == 2 && !w.neutral_done[*i] && near(n.1, n.2) < REACH_AI && w.camp_terms(*i).0 * 1.25 <= power).map(|(i, n)| (near(n.1, n.2), i)).collect();
            camps.sort_by(|a, b| a.0.total_cmp(&b.0));
            if let Some(&(_, i)) = camps.first() { goal = Some((places[i].1, places[i].2, u)); }
        }
        let Some((tx, ty, units)) = goal else { return false };
        let (dx, dy) = (hx - tx, hy - ty); let dl = dx.hypot(dy).max(1.0);
        let (px, py) = (tx + dx / dl * 11.0, ty + dy / dl * 11.0);
        let id = w.det_form_inner(units); if id == 0 { return false; }
        if w.det_march_inner(id, px, py, None, false) != 0 { self.disband(w, id); self.next_wild = w.tick + 2 * DAY; return false; }
        self.wild = Some((id, tx, ty, w.tick));
        true
    }

    /// A road from the castle's gate out to every shaft it holds that has none yet (once per shaft: a road that cannot be laid all the way is not tried again).
    fn roads_to_shafts(&mut self, w: &mut World) {
        let shafts = terrain::mineshafts(w.seed);
        for (j, m) in shafts.iter().enumerate() {
            if w.wilds.shafts[j].garrison.iter().sum::<u32>() == 0 || self.roads_tried.contains(&(j as u32)) || w.shaft_road(m.1, m.2) { continue; }
            let plan = w.shaft_road_plan(j as u32);
            if plan.is_empty() { self.roads_tried.push(j as u32); continue; }
            if w.stock[W as usize] < World::road_plan_cost(&plan) + 40 { continue; }   // (not yet: it waits for the wood)
            self.roads_tried.push(j as u32);
            let _ = w.lay_road_plan(&plan);
            break;   // one road at a time
        }
    }

    // ------------------------------------------------------------------------------------------------ ruling (see realm.rs)
    /// The computer rules as a player would: taxes by the mood of its people, a muster while raiders gather, a focus that suits its temperament
    /// (farming first when food is short) when one is offered and it can spare the price, and charters as its titles allow.
    fn rule(&mut self, w: &mut World) {
        let hap = w.happiness();
        let tax = if hap < 35 { realm::TAX_LOW } else if hap > 65 && w.stock[GD as usize] < 400 { realm::TAX_HIGH } else { 0 };
        if w.realm.tax != tax { w.realm_act(1, tax as i32); }
        let warned = w.raid_warning_ticks > 0 || w.battle.is_some();
        if w.realm.muster != warned { w.realm_act(4, warned as i32); }
        let offer = w.focus_offer();
        if !offer.is_empty() {
            let mut pref: Vec<u8> = match self.aggr { 2 => vec![realm::F_WAR, realm::F_MINING, realm::F_INDUSTRY, realm::F_FARMING], 1 => vec![realm::F_FARMING, realm::F_INDUSTRY, realm::F_MINING, realm::F_TRADE], _ => vec![realm::F_TRADE, realm::F_DIPLOMACY, realm::F_FAITH, realm::F_FARMING] };
            if food_stock(w) < (w.population as i64) * 3 { pref.insert(0, realm::F_FARMING); }
            let affordable = |f: u8| realm::focus_cost(f).iter().all(|&(r, n)| w.stock[r as usize] >= n + if r == GD { 60 } else { 0 });
            let pick = pref.iter().find_map(|f| offer.iter().position(|o| o == f).filter(|_| affordable(*f)));
            w.choose(pick.unwrap_or(offer.len()) as u8);
        }
        self.answer_crown(w);
        answer_happening(w);
        self.serve_church(w);
        self.keep_the_peace(w);
        self.trade_at_sea(w);
        self.run_town(w); self.visit_fair(w); self.keep_captains(w);
        // the manor (manor.rs): a computer lord grants commutation after a plague and meets a revolt's demands (it never raises dues above custom)
        match w.choice_flat().first().map(|&k| k as u8) { Some(CH_COMMUTATION) | Some(CH_REVOLT) => { w.choose(0); } _ => {} }
        let left = w.realm.title as usize - w.realm.charters.len();
        if left > 0 {
            let order: [u8; 5] = match self.aggr { 2 => [realm::CH_MILITARY, realm::CH_MINING, realm::CH_FARMING, realm::CH_MARKET, realm::CH_PIETY], 1 => [realm::CH_MINING, realm::CH_FARMING, realm::CH_MARKET, realm::CH_MILITARY, realm::CH_PIETY], _ => [realm::CH_MARKET, realm::CH_PIETY, realm::CH_FARMING, realm::CH_MINING, realm::CH_MILITARY] };
            if let Some(&c) = order.iter().find(|&&c| !w.realm.has(c)) { w.realm_act(5, c as i32); }
        }
    }

    /// The Crown's demands (crown.rs), by simple rules so the village neither starves nor angers its king: tribute is sent when the stores hold it, a summons is
    /// served while enough soldiers stay at home, paid off in scutage when the chest is full, refused only when neither can be done; an aid is paid when there is coin
    /// to spare; the royal progress is always lodged (a poor feast costs less than a snub).
    pub(crate) fn answer_crown(&mut self, w: &mut World) {
        let Some(kind) = w.choice_flat().first().map(|&k| k as u8) else { return };
        let gold = w.stock[GD as usize];
        let pick = match kind {
            CH_TRIBUTE => if w.choose(0) == 0 { return } else { 1 },
            CH_SUMMONS => {
                let want: i32 = w.choice_cost(1).get(1).copied().unwrap_or(0) / (crate::crown::SCUTAGE * crate::crown::SERVICE_DAYS as i32);
                if w.army.iter().sum::<u32>() as i32 >= want * 2 && w.choose(0) == 0 { return; }
                if gold >= w.choice_cost(1).get(1).copied().unwrap_or(0) + 80 { 1 } else { 2 }
            }
            CH_AID => if gold >= w.choice_cost(0).get(1).copied().unwrap_or(0) + 50 { 0 } else { 1 },
            CH_PROGRESS => 0,
            _ => return,
        };
        w.choose(pick);
    }

    /// A field army that cannot get anywhere is dissolved: its men go back to the barracks.
    fn disband(&mut self, w: &mut World, id: u32) { if let Some(u) = w.det_send_inner(id) { w.return_refused_army(&u); } }

    fn army_step(&mut self, w: &mut World, out: &mut Vec<i32>) {
        match self.army {
            Army::Marching(id) => {
                let Some(d) = w.dets.iter().find(|d| d.id == id) else { self.army = Army::Idle; return };
                if d.state == S_ARRIVED {
                    if let Some(u) = w.det_send_inner(id) {
                        out.push(REQ_RAID); out.extend(u.iter().map(|&n| n as i32));
                        self.army = Army::Waiting(w.tick, u);
                    }
                } else if d.state == S_BLOCKED && w.tick % (DAY / 2) == 0 {
                    self.disband(w, id); self.army = Army::Idle; self.next_raid = w.tick + DAY;
                }
            }
            Army::Waiting(since, units) => {
                // the page answers within a tick or two; if it never does, the soldiers go home
                if w.tick > since + DAY { w.return_refused_army(&units); self.army = Army::Idle; self.next_raid = w.tick + DAY; }
            }
            Army::Idle => {}
        }
    }
}

impl Ai {
    /// The Church (faith.rs): the lord brings what it asks when he can spare it, ordains priests and sends them to his own land first, and asks for blessings when he needs them.
    fn serve_church(&mut self, w: &mut World) {
        if !w.faith().begun { return; }
        if let Some(a) = w.faith().ask {
            let (has, late) = (w.stock[a.res as usize], a.until.saturating_sub(w.tick) <= DAY);
            if has >= a.left() * 2 || late && has >= a.left() + a.left() / 4 { w.faith_act(3, 0, 0); }
        }
        let spare = |w: &World, cost: &[(u8, i32)]| cost.iter().all(|&(r, n)| w.stock[r as usize] >= n * 2 + if r == GD { 60 } else { 60 + w.population as i32 });
        if w.priest_refusal() == 0 && spare(w, &crate::faith::PRIEST_COST) { w.faith_act(1, 0, 0); }
        if w.faith().missions.len() < w.faith().priests as usize {
            let map = crate::shires::shires(w.seed); let (ox, oy) = (w.ox as f32, w.oy as f32);
            let far = |j: usize| ((map.list[j].x - ox).hypot(map.list[j].y - oy) + if w.holds_shire(j) { 0.0 } else { 700.0 } + 500.0 * w.parish(j) as f32) as i32;
            let next = (0..map.list.len()).filter(|&j| far(j) < 1900 && w.mission_refusal(j) == 0 && spare(w, w.mission_cost(j))).min_by_key(|&j| (far(j), j));
            if let Some(j) = next { w.faith_act(2, j as i32, 0); }
        }
        use crate::faith::{P_HARVEST, P_HEALING, P_WARD, P_ZEAL};
        let threatened = w.raid_warning_ticks > 0 || w.battle_active();
        for (power, wanted) in [(P_HEALING, w.sick * 8 > w.population), (P_ZEAL, threatened), (P_WARD, w.struck_by() != 0 && w.faith().faith > 160), (P_HARVEST, food_stock(w) < w.population as i64 * 3 || w.faith().faith > 300)] {
            if wanted && w.power_refusal(power) == 0 { w.faith_act(5, power as i32, 0); }
        }
    }

    /// Thieves (crime.rs): the lord judges who is in his prison after his own temper, pays the guild when he is a peaceful one with a full chest, and raids its den when he is not.
    pub(crate) fn keep_the_peace(&mut self, w: &mut World) {
        use crate::crime::{D_ACCUSED, D_ARSON, D_POISON, V_FINE, V_FREE, V_HANG, V_PILLORY, V_WORK};
        if !w.crime().begun { return; }
        let court = count(w, COURTHOUSE) > 0;
        let waiting: Vec<(u32, u8)> = w.crime().prisoners.iter().filter(|p| !p.works).map(|p| (p.no, p.deed)).collect();
        for (no, deed) in waiting {
            let verdict = match (deed, self.aggr) { (D_ACCUSED, _) => V_FREE, (D_ARSON | D_POISON, 1..) if court => V_HANG, (D_ARSON | D_POISON, _) | (_, 1) => V_WORK, (_, 0) => V_FINE, _ => V_PILLORY };
            w.crime_act(1, no as i32, verdict as i32);
        }
        let (level, gold) = (w.crime().level, w.stock[GD as usize]);
        if self.aggr == 0 && level >= 25 && gold >= w.guild_price() * 3 + 60 && w.pay_refusal() == 0 { w.crime_act(2, 0, 0); }
        if self.aggr == 2 && level >= 30 && w.army.iter().sum::<u32>() >= 45 && w.raid_refusal() == 0 && w.tick % DAY < PLAN_EVERY && self.rng.range(6) == 0 { w.crime_act(4, 0, 0); }
    }

    /// The cloth town (cloth.rs): the lord grants the freedoms that suit him, gives the guilds what he can spare and pays strikers (a harsh one sends soldiers). A peaceful one buys the letter of a free city.
    pub(crate) fn run_town(&mut self, w: &mut World) {
        use crate::cloth::{A_GOODS, F_AIR, F_ALDERMEN, F_ARMS, F_STAPLE, F_TOLL, N_GUILDS};
        let Some(stage) = w.belfry() else { return };
        // bricks for the tower come by the cartload from a town that bakes them, at twice their price (his own land seldom has the clay)
        if stage == 0 && w.stock[BR as usize] < 160 && w.stock[GD as usize] >= 400 && w.tick % (DAY / 2) < PLAN_EVERY { let n = 40; w.stock[GD as usize] -= n * crate::PRICE[BR as usize] * 2; w.stock[BR as usize] += n; }
        if !w.town().begun { return; }
        let order: [u8; 5] = match self.aggr { 2 => [F_ARMS, F_ALDERMEN, F_STAPLE, F_TOLL, F_AIR], 1 => [F_STAPLE, F_TOLL, F_ARMS, F_ALDERMEN, F_AIR], _ => [F_TOLL, F_AIR, F_STAPLE, F_ALDERMEN, F_ARMS] };
        if w.free_slots() > 0 { if let Some(&f) = order.iter().find(|&&f| !w.town().has(f)) { w.town_act(1, f as i32); } }
        if let Some(a) = w.town().ask {
            let late = a.until.saturating_sub(w.tick) <= DAY;
            let spare = a.kind != A_GOODS || w.stock[a.res as usize] >= a.amount * if late { 1 } else { 3 } + if a.res == GD { 40 } else { 0 };
            if spare && w.give_refusal() == 0 { w.town_act(3, 0); }
        }
        for g in 0..N_GUILDS as u8 {
            if !w.on_strike(g) { continue; }
            if w.stock[GD as usize] >= w.strike_price() * 2 { w.town_act(5, g as i32); }
            else if self.aggr == 2 && w.break_refusal(g) == 0 { w.town_act(6, g as i32); }
        }
        if self.aggr == 0 && w.letter_refusal() == 0 { w.town_act(8, 0); }
    }

    /// The Great Fair (fair.rs): the lord sells what fills his stores, buys what he is short of, and sends his men to the contests.
    pub(crate) fn visit_fair(&mut self, w: &mut World) {
        if w.fair_now().is_none() { return; }
        let cap = w.storage_cap();
        for (k, s) in w.stalls().into_iter().enumerate() {
            let has = w.stock[s.res as usize];
            if s.wants && has > cap / 2 { w.fair_act(2, k as i32, has - cap / 2); }
            else if !s.wants && has < cap / 8 && w.stock[GD as usize] > 150 { w.fair_act(2, k as i32, (cap / 8 - has).min((w.stock[GD as usize] - 100) * 100 / s.x100)); }
        }
        if w.fair().shot.is_none() { w.fair_act(3, -1, 0); }
        for contest in [crate::fair::C_WRESTLE, crate::fair::C_JOUST] { if w.stock[GD as usize] > 120 && w.bout_refusal(contest) == 0 { let own = self.rng.range(3) as i32; w.fair_act(4, contest as i32, own); } }
    }
    /// The captains of the free companies (mercenaries.rs): a lord keeps the one he has as long as he can pay him, sends him away before he cannot, and now and then hires one, also from under
    /// another lord.
    pub(crate) fn keep_captains(&mut self, w: &mut World) {
        use crate::mercenaries::{BOAR, CAPTAINS, FERRAN, GENOA, GRIET, ME, NOBODY, WHITE};
        if !w.captains_open() { return; }
        let gold = w.stock[GD as usize];
        let mut serves = false;
        for k in 0..CAPTAINS {
            let post = w.mercs().posts[k];
            if post.lord != ME { serves |= post.bidder == ME; continue; }
            if gold < post.wage * 5 / 2 { w.captain_act(2, k as i32, 0); continue; }
            serves = true;
            if post.bidder != NOBODY { let least = w.captain_least(k); if w.captain_purse(k) >= least { w.captain_act(1, k as i32, least); } }
        }
        // (one is enough for him, and he does not look for one every day)
        if serves || w.tick % DAY >= PLAN_EVERY || w.tick < [22, 16, 12][self.aggr.min(2) as usize] * DAY || w.battle.is_some() || self.rng.range(3) != 0 { return; }
        let likes: [usize; CAPTAINS] = match self.aggr { 2 => [BOAR, GRIET, FERRAN, WHITE, GENOA], 1 => [GENOA, FERRAN, WHITE, BOAR, GRIET], _ => [WHITE, GENOA, FERRAN, BOAR, GRIET] };
        let from = self.rng.range(2) as usize; let bold = self.rng.range(3) == 0;
        for k in likes.into_iter().skip(from) {
            let least = w.captain_least(k);
            if (w.mercs().posts[k].lord == NOBODY || bold) && w.captain_purse(k) >= least && w.captain_act(1, k as i32, least) == 0 { return; }
        }
    }
    /// He bids on what is on the block, as far as his purse goes. (Only a lord whose game shares its fair with others does so: see the native game's together/computers.rs. The lords round a player
    /// bid at the player's fair instead.)
    pub fn bid_at_fair(&mut self, w: &mut World) {
        let Some(lot) = w.lot_now() else { return };
        let price = w.bid_least();
        if w.fair_purse(w.fair().no, lot.i) >= price && w.bid_refusal(price) == 0 { w.fair_act(1, lot.i as i32, price); }
    }

    /// The job that this lord hires the guild for against a village he is at war with or cannot stand (`feels`: what he thinks of it).
    pub fn wants_thieves(&mut self, w: &World, feels: i32, at_war: bool) -> Option<u8> {
        if w.tick < 14 * DAY || w.tick % DAY != DAY / 2 || !(at_war || feels <= [-60, -40, -25][self.aggr.min(2) as usize]) { return None; }
        let jobs: &[u8] = if at_war && self.aggr > 0 { &[crate::crime::J_FIRE, crate::crime::J_POISON, crate::crime::J_STEAL] } else { &[crate::crime::J_STEAL] };
        let job = jobs.iter().copied().find(|&j| w.hire_refusal(j) == 0 && w.stock[GD as usize] >= crate::crime::JOBS[j as usize].price * 2)?;
        (self.rng.range([12, 7, 4][self.aggr.min(2) as usize]) == 0).then_some(job)
    }

    /// Trade over sea (voyages.rs): with a full store the lord has a cog built or two, sends out what he has too much of, brings home what he is short of, and keeps his ships sound.
    pub(crate) fn trade_at_sea(&mut self, w: &mut World) {
        use crate::voyages::{HULLS, N_PORTS, PORTS, Plan, RANKS, S_COG};
        if !w.sea().begun { return; }
        let cap = w.storage_cap();
        let spare = |w: &World, cost: &[(u8, i32)]| cost.iter().all(|&(r, n)| w.stock[r as usize] >= n * 3 / 2 + 60 + w.population as i32);
        if w.sea().ships.len() < RANKS[w.sea().rank()].ships.min(2) && w.ship_refusal(S_COG) == 0 && spare(w, HULLS[S_COG as usize].cost) { w.sea_act(1, S_COG as i32, 0); }
        for i in 0..w.sea().ships.len() {
            let ship = w.sea().ships[i]; if ship.voyage.is_some() { continue; }
            if ship.hull < 60 && spare(w, &w.refit_cost(i)) { w.sea_act(3, i as i32, 0); }
            if w.sea().ships[i].hull < 40 { continue; }
            // (only what fills more than half of the stores)
            let mut best: Option<(i32, Plan)> = None;
            for port in 0..N_PORTS as u8 { for &(out, _) in PORTS[port as usize].wants {
                let quarters = ((w.stock[out as usize] - cap / 2) * 4 / HULLS[ship.kind as usize].hold).min(4); if quarters < 2 { continue; }
                let back = PORTS[port as usize].sells.iter().map(|s| s.0).find(|&r| w.stock[r as usize] < cap / 8).unwrap_or(GD);
                let plan = Plan { port, out, back, quarters: quarters as u8, insured: true };
                let Ok(q) = w.quote(i, plan) else { continue };
                let gain = (q.coins + q.back * w.port_price(port, back, false).unwrap_or(0) / 100 - q.pay) * DAY as i32 / q.ticks as i32;
                if best.is_none_or(|b| gain > b.0) { best = Some((gain, plan)); }
            } }
            if let Some((_, plan)) = best { w.sea_act(2, i as i32, plan.pack()); }
        }
    }

    /// The wrath that this lord calls down on a village he is at war with or cannot stand (`feels`: what he thinks of it): a peaceful one hardly ever does, and none of them before the third week.
    pub fn wants_wrath(&mut self, w: &World, feels: i32, at_war: bool) -> Option<u8> {
        if w.tick < 20 * DAY || w.tick % DAY != 0 || !(at_war || feels <= [-70, -50, -35][self.aggr.min(2) as usize]) { return None; }
        let power = [crate::faith::P_PLAGUE, crate::faith::P_FIRE, crate::faith::P_LIGHTNING].into_iter().find(|&p| w.power_refusal(p) == 0)?;
        // (not every day that he could, and he does not like to be damned for it)
        (w.faith().scale > -40 && self.rng.range([14, 8, 5][self.aggr.min(2) as usize]) == 0).then_some(power)
    }
}

/// What comes along (happenings.rs), as a careful lord answers it: the first answer when there is plenty of what it costs, else the first of the others that he can spare. He holds a tournament
/// when it is asked for and his chest is full.
fn answer_happening(w: &mut World) {
    let Some(kind) = w.choice_flat().first().map(|&k| k as u8).filter(|&k| crate::happenings::is_happening(k)) else { return };
    let spare = |cost: &[i32]| cost.chunks_exact(2).all(|c| w.stock[c[0] as usize] >= c[1] * 2 + if c[0] == GD as i32 { 60 } else { w.population as i32 * 2 });
    let careful = if kind == crate::CH_RATS { 1 } else { w.choice_flat()[1] as u8 - 1 };
    let pick = (0..careful).find(|&opt| { let cost = w.choice_cost(opt); !cost.is_empty() && spare(&cost) }).unwrap_or(careful);
    w.choose(pick);
}
