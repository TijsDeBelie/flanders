//! What a village does itself in a siege (docs/SIEGE.md), on both sides of the wall.
//!
//! * **Siege gear** is built at home, at the barracks: a **siege tower**, or a **miner's set** (props, picks and a hide roof). An army that marches on a village with stone walls takes along what its
//!   soldiers on foot can move (`GEAR_CREW` for each piece), and leaves it there. It comes on top of what a big army knocks together in the field by itself (siege.rs `siege_train`), so a small
//!   army can take a stone wall too: a tower built at home is stronger, and with a miner's set soldiers dig at once and faster instead of looking for a ladder first.
//! * **A sally** sends the soldiers of the garrison out of the gate, on foot or on horseback, at one thing: a dig under the wall, a siege tower, an engine, or whoever is nearest. They come
//!   down from the walls, go for it, and walk back to their posts by themselves when it is done.
//!
//! No random draws; all of it is part of the state (hashed, snapshot layout X).
use super::*;
use crate::military::{Battle, Unit};
use crate::siege::{Tower, S_DIG, TOWER_HP, T_ROLL, T_WRECK};

pub const GEAR_TOWER: u8 = 0;
pub const GEAR_MINER: u8 = 1;
pub const GEAR_KINDS: usize = 2;
/// The most of each that a village keeps, and that an army takes along.
pub const GEAR_MOST: u8 = 3;
pub const GEAR_COST: [&[Amount]; GEAR_KINDS] = [&[(PL, 40), (IR, 6), (TL, 5)], &[(W, 25), (TL, 8)]];
/// Ticks of work, and the barracks it takes (as for a ram).
pub const GEAR_TIME: [u32; GEAR_KINDS] = [DAY as u32, DAY as u32 / 2];
pub const GEAR_BARRACKS: u8 = 2;
/// Soldiers on foot it takes to bring one piece along.
pub const GEAR_CREW: u32 = 6;
/// A tower built at home has this many times the hit points of one knocked together in the field.
pub const TOWER_STRONG: f32 = 1.5;
/// With a miner's set a dig goes this much faster.
pub const MINER_SPEED: f32 = 1.5;

/// Who goes out in a sally (bits), and at what.
pub const SALLY_FOOT: u8 = 1;
pub const SALLY_RIDERS: u8 = 2;
pub const SALLY_ARCHERS: u8 = 4;
pub const AT_FOES: u8 = 0;
pub const AT_DIG: u8 = 1;
pub const AT_TOWER: u8 = 2;
pub const AT_ENGINE: u8 = 3;

/// What an event of the works says (EV_WORKS' `a`; `b` as told).
pub const WK_BUILT: i32 = 1;     // a piece of siege gear is ready (b: which)
pub const WK_DIG: i32 = 2;       // the enemy has begun to dig under a wall (b: how many digs there are now)
pub const WK_BACK: i32 = 3;      // the sally has done what it went out for and goes back to its posts (b: what that was)

/// Soldiers who are out, and where they go.
#[derive(Clone, Copy, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Sally { pub who: u8, pub at: u8, pub x: f32, pub y: f32 }

#[derive(Clone, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Works {
    /// Siege gear in store, what is being made (its number + 1, or 0) and the ticks still to go.
    pub gear: [u8; GEAR_KINDS],
    pub making: u8,
    pub left: u32,
    /// Armies leave the gear at home.
    pub stays: bool,
    /// The miner's sets of whoever attacks this village now.
    pub miners: u8,
    /// How many digs the village has been told of.
    pub told: u8,
    pub sally: Sally,
}

impl Works {
    pub(crate) fn valid(&self) -> bool {
        self.gear.iter().all(|&n| n <= GEAR_MOST) && self.making as usize <= GEAR_KINDS && self.left <= GEAR_TIME[0] && self.miners <= 2 * GEAR_MOST
            && self.sally.who < 8 && self.sally.at <= AT_ENGINE && self.sally.x.is_finite() && self.sally.y.is_finite()
    }
    pub(crate) fn mix(&self, mix: &mut dyn FnMut(u64)) {
        if *self == Self::default() { return; }
        mix(0x776f_726b ^ (self.gear[0] as u64) << 32 ^ (self.gear[1] as u64) << 40 ^ (self.making as u64) << 48 ^ (self.stays as u64) << 56);
        mix(self.left as u64 | (self.miners as u64) << 32 | (self.told as u64) << 40);
        mix(self.sally.who as u64 | (self.sally.at as u64) << 8); mix(self.sally.x.to_bits() as u64); mix(self.sally.y.to_bits() as u64);
    }
}

/// Gear on the march in one number: the towers in the low two bits, the miner's sets in the next two.
pub fn gear_of(pack: u8) -> [u8; GEAR_KINDS] { [pack & 3, pack >> 2 & 3] }
pub fn gear_pack(gear: [u8; GEAR_KINDS]) -> u8 { gear[0].min(3) | gear[1].min(3) << 2 }
/// An army's studies with its gear, as one village tells it to another: the gear takes the place of studies that only matter at home.
fn tech_and_gear(tech: u16, pack: u8) -> u16 { tech & tactics::EQUIP_MASK | (pack as u16 & 15) << 8 }
fn gear_in(tech: u16) -> u8 { (tech >> 8 & 15) as u8 }

impl Sally {
    /// Is this one of the soldiers who are out? Only the village's own army goes: no guards of towers, villagers or guests.
    pub(crate) fn takes(&self, u: &Unit) -> bool {
        if self.who == 0 || u.side != 0 || !u.from_army || u.det != 0 || u.boss != 0 { return false; }
        let bit = match u.kind { 0 | 2 => SALLY_FOOT, 3 => SALLY_RIDERS, 1 => SALLY_ARCHERS, _ => 0 };
        self.who & bit != 0
    }
}

impl World {
    pub fn works(&self) -> &Works { &self.works }
    /// Does a stone wall stand here that ladders alone would have to beat?
    pub fn stone_walls(&self) -> bool { self.buildings.iter().any(|b| b.kind == WALL && b.tier >= 2 && b.hp > 0.0) }

    /// Have a piece of siege gear built. 0 ok, -1 nonsense, -2 the barracks is not good enough, -6 too dear, -7 the store is full, -9 another piece is being made.
    pub fn gear_build(&mut self, kind: u8) -> i32 {
        let Some(cost) = GEAR_COST.get(kind as usize) else { return -1 };
        if !self.buildings.iter().any(|b| b.kind == BARRACKS && b.tier >= GEAR_BARRACKS && b.hp > 0.0) { return -2; }
        if self.works.making != 0 { return -9; }
        if self.works.gear[kind as usize] >= GEAR_MOST { return -7; }
        if !self.can_afford(cost) { return -6; }
        self.pay(cost);
        self.works.making = kind + 1; self.works.left = GEAR_TIME[kind as usize];
        0
    }
    /// Should armies take the gear along?
    pub fn gear_goes(&mut self, along: bool) { self.works.stays = !along; }

    /// What an army of these soldiers takes along against a stone wall: towers first, as long as there are hands to move them. It leaves the store.
    pub fn gear_load(&mut self, units: &[u32]) -> u8 {
        if self.works.stays { return 0; }
        let foot = units.first().copied().unwrap_or(0).saturating_add(units.get(2).copied().unwrap_or(0));
        let mut hands = foot / GEAR_CREW;
        let mut takes = [0u8; GEAR_KINDS];
        // (one of each before a second of either)
        for _ in 0..GEAR_MOST { for k in 0..GEAR_KINDS { if hands > 0 && self.works.gear[k] > 0 { self.works.gear[k] -= 1; takes[k] += 1; hands -= 1; } } }
        gear_pack(takes)
    }
    /// The army was not let in to fight: its gear comes back.
    pub fn gear_unload(&mut self, pack: u8) { for (n, back) in self.works.gear.iter_mut().zip(gear_of(pack)) { *n = (*n + back).min(GEAR_MOST); } }

    /// What an army of these soldiers fights with: the village's studies, and against stone walls the gear it takes from the store.
    pub fn army_kit(&mut self, units: &[u32], stone: bool) -> u16 {
        let pack = if stone { self.gear_load(units) } else { 0 };
        tech_and_gear(self.military_tech, pack)
    }
    /// The army with this kit was not let in to fight.
    pub fn kit_back(&mut self, kit: u16) { self.gear_unload(gear_in(kit)); }
    /// `start_raid_equipped` and `battle_reinforce_equipped` for an army with a kit (`army_kit`).
    pub fn start_raid_with(&mut self, angle: f32, atk: &[u32], tag: i32, kit: u16) -> bool {
        if !self.start_raid_equipped(angle, atk, tag, kit) { return false; }
        self.gear_arrives(gear_in(kit));
        true
    }
    pub fn battle_reinforce_with(&mut self, tag: i32, atk: &[u32], kit: u16) -> bool {
        if !self.battle_reinforce_equipped(tag, atk, kit) { return false; }
        self.gear_arrives(gear_in(kit));
        true
    }

    /// `royal_assault` for an army with a kit.
    pub fn royal_assault_with(&mut self, atk: &[u32], tag: i32, kit: u16) -> i32 {
        let code = self.royal_assault(atk, tag, kit & tactics::EQUIP_MASK);
        if code >= 0 { self.gear_arrives(gear_in(kit)); }
        code
    }

    /// The gear of whoever attacks this village stands with them on the field: beside the towers that are there already.
    pub fn gear_arrives(&mut self, pack: u8) {
        let [towers, miners] = gear_of(pack);
        if pack == 0 || !self.stone_walls() { return; }
        let Some(b) = self.battle.as_mut().filter(|b| b.lair < 0) else { return };
        let (dx, dy) = (b.angle.cos(), b.angle.sin());
        for _ in 0..towers {
            if b.siege.towers.len() >= siege::TOWERS_MOST { break; }   // (a save with more of them is not opened)
            let free = (0..12).map(|k| ((k + 1) / 2) as f32 * 6.0 * if k % 2 == 0 { 1.0 } else { -1.0 })
                .map(|col| (b.spawn[0] - dx * 5.0 - dy * col, b.spawn[1] - dy * 5.0 + dx * col))
                .find(|p| b.siege.towers.iter().all(|t| (t.x - p.0).hypot(t.y - p.1) > 11.0));
            let Some((x, y)) = free else { break };
            b.siege.towers.push(Tower { x, y, face: b.angle + std::f32::consts::PI, hp: TOWER_HP * TOWER_STRONG, state: T_ROLL, load: 0.0, carried: 0 });
        }
        b.siege.sap_allowed = b.siege.sap_allowed.saturating_add(miners as u32);
        self.works.miners = (self.works.miners + miners).min(2 * GEAR_MOST);
    }

    /// Once a tick: the piece that is being made.
    pub(crate) fn works_step(&mut self) {
        if self.works.making == 0 { return; }
        self.works.left = self.works.left.saturating_sub(if self.has_captain(mercenaries::GRIET) { 2 } else { 1 });
        if self.works.left > 0 { return; }
        let k = self.works.making as usize - 1;
        self.works.making = 0; self.works.gear[k] = (self.works.gear[k] + 1).min(GEAR_MOST);
        self.push_event(EV_WORKS, WK_BUILT, k as i32);
    }

    /// Send the soldiers of the garrison out (`who`: bits of SALLY_*) at something (AT_*). `who` 0 calls them back to their posts.
    /// 0 ok, -1 nonsense, -3 nobody like that stands at a post, -4 there is no such thing on the field, -10 no fight at the walls.
    pub fn sally(&mut self, who: u8, at: u8) -> i32 {
        if who > 7 || at > AT_ENGINE { return -1; }
        let Some(b) = self.battle.as_ref().filter(|b| b.lair < 0 && !b.bought) else { return -10 };
        if who == 0 { self.works.sally = Sally::default(); return 0; }
        let mut s = Sally { who, at, x: 0.0, y: 0.0 };
        if !b.units.iter().any(|u| u.alive && s.takes(u)) { return -3; }
        let Some((x, y)) = Self::sally_goal(b, &s, self.sally_from(b, &s)) else { return -4 };
        (s.x, s.y) = (x, y);
        self.works.sally = s;
        0
    }

    /// How many could go out now, by SALLY_FOOT, SALLY_RIDERS and SALLY_ARCHERS, and which things are on the field to go for (bit 1 << AT_*).
    pub fn sally_choice(&self) -> [u32; 4] {
        let Some(b) = self.battle.as_ref().filter(|b| b.lair < 0 && !b.bought) else { return [0; 4] };
        let count = |who| { let s = Sally { who, ..Sally::default() }; b.units.iter().filter(|u| u.alive && s.takes(u)).count() as u32 };
        let things = (AT_FOES..=AT_ENGINE).filter(|&at| Self::sally_goal(b, &Sally { who: 7, at, x: 0.0, y: 0.0 }, (b.spawn[0], b.spawn[1])).is_some()).fold(0, |all, at| all | 1 << at);
        [count(SALLY_FOOT), count(SALLY_RIDERS), count(SALLY_ARCHERS), things]
    }

    /// The sally a sensible captain would order now, if any: at a dig or a tower, when the garrison outnumbers whoever is beside it.
    pub fn sally_wise(&self) -> Option<(u8, u8)> {
        let [foot, riders, _, things] = self.sally_choice();
        let b = self.battle.as_ref()?;
        if self.works.sally.who != 0 || foot + riders < 4 { return None; }
        let at = if things & 1 << AT_DIG != 0 { AT_DIG } else if things & 1 << AT_TOWER != 0 { AT_TOWER } else { return None };
        let who = SALLY_FOOT | SALLY_RIDERS;
        let s = Sally { who, at, x: 0.0, y: 0.0 };
        let (x, y) = Self::sally_goal(b, &s, self.sally_from(b, &s))?;
        let there: u32 = b.units.iter().filter(|u| u.side == 1 && u.alive && (u.x - x).hypot(u.y - y) < 16.0).map(|u| u.men()).sum();
        (foot + riders > there).then_some((who, at))
    }

    /// The middle of the soldiers who go.
    fn sally_from(&self, b: &Battle, s: &Sally) -> (f32, f32) {
        let (mut x, mut y, mut n) = (0.0f32, 0.0f32, 0.0f32);
        for u in b.units.iter().filter(|u| u.alive && s.takes(u)) { x += u.x; y += u.y; n += 1.0; }
        if n > 0.0 { (x / n, y / n) } else { (b.spawn[0], b.spawn[1]) }
    }

    /// Where what they go for stands: the nearest one to them.
    fn sally_goal(b: &Battle, s: &Sally, from: (f32, f32)) -> Option<(f32, f32)> {
        let near = |all: &mut dyn Iterator<Item = (f32, f32)>| all.min_by(|p, q| (p.0 - from.0).hypot(p.1 - from.1).total_cmp(&(q.0 - from.0).hypot(q.1 - from.1)));
        match s.at {
            AT_DIG => near(&mut b.siege.saps.iter().filter(|p| p.state == S_DIG).map(|p| (p.x, p.y))),
            AT_TOWER => near(&mut b.siege.towers.iter().filter(|t| t.state != T_WRECK).map(|t| (t.x, t.y))),
            AT_ENGINE => near(&mut b.units.iter().filter(|u| u.side == 1 && u.alive && matches!(u.kind, 4 | 5)).map(|u| (u.x, u.y))),
            _ => near(&mut b.units.iter().filter(|u| u.side == 1 && u.alive).map(|u| (u.x, u.y))),
        }
    }

    /// Before each step of a battle: where the sally goes now, or that it is over; and word of a new dig under the walls.
    pub(crate) fn sally_step(&mut self, b: &Battle) {
        let digs = b.siege.saps.iter().filter(|s| s.state == S_DIG).count().min(9) as u8;
        if digs > self.works.told { self.push_event(EV_WORKS, WK_DIG, digs as i32); }
        self.works.told = digs;
        let s = self.works.sally;
        if s.who == 0 { return; }
        let from = self.sally_from(b, &s);
        if !b.units.iter().any(|u| u.alive && s.takes(u)) { self.works.sally = Sally::default(); return; }
        match Self::sally_goal(b, &s, from) {
            Some((x, y)) => (self.works.sally.x, self.works.sally.y) = (x, y),
            None => { self.works.sally = Sally::default(); self.push_event(EV_WORKS, WK_BACK, s.at as i32); }
        }
    }

    /// The battle is over: whatever was out or in the ground belongs to the past.
    pub(crate) fn works_battle_over(&mut self) { self.works.miners = 0; self.works.told = 0; self.works.sally = Sally::default(); }
}
