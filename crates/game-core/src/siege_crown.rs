//! Phase 2c of the feudal realm: the siege of the Crown (docs/FEUDAL-PLAN.md 3.4.5, 3.4.7, "Phase 2c as built"), and the royal punitive army (3.4.2).
//!
//! Two halves, each living in one world only:
//!
//! * **The royal city's world** (`World::royal`, a `RoyalSiege`; only the world made by `World::royal_city` has one). An assault on the Crown is fought
//!   **ring by ring**: each stage (`ST_BRIDGE1` the outer wall across the land bridge, `ST_BRIDGE2` the inner one, `ST_FORT` the bridge-head fort at the royal
//!   bridge, `ST_OUTER` the outer town wall, `ST_INNER` the inner town wall, `ST_CASTLE` the castle's curtains, `ST_KEEP` the keep) is a battle of its own in
//!   front of that stage's gate; the stages behind wait as numbers (`garrison`). Each stage's garrison comes out in **waves** of weighted royal soldiers
//!   (`ROYAL_WEIGHT` men a body: weight x hit points and damage, counted as that many men in losses and reports) through the stage's gate, never more than
//!   `FIELD_BODIES` royal bodies on the field at once; a few more stand posted on the stage's towers and walls. A stage falls when its last man is down; the
//!   attackers who are left go straight on to the next stage. Taking the keep captures the king (`captive`) and ends the assault: the victor chooses ransom or
//!   the crown (`royal_resolve`). An assault ends too when every attacker is down or gone, or after `ROYAL_BATTLE_SECS` of fighting at one stage.
//!   When nothing has touched the city for `CROWN_QUIET` ticks (no battle, no siege camp: an army of the attacker standing within reach of the stage in front,
//!   which the page reports with `royal_watch`) the Crown **repairs**: every damaged piece regains `CROWN_MEND`% of its hit points every `MEND_EVERY` ticks,
//!   a ruin is raised again every `REBUILD_EVERY` ticks, the garrisons refill from the **royal reserve** (`GARRISON_REFILL` men every `MEND_EVERY` ticks) and
//!   every `RETAKE_EVERY` quiet ticks the Crown marches back out to a ring it lost. The reserve refills by itself (`RESERVE_REFILL` men a day, half as fast while
//!   an army stands on the king's road), up to `RESERVE_CAP`. All of it is a pure function of the royal world, the attacks started in it and the page's
//!   `royal_watch` calls: no random draws but the battle's own.
//! * **The attacker's world** (`World::crown_siege`, a `CrownWar`): the army that goes against the city is counted as the contingent `SIEGE_TAG` (`crown_assault`,
//!   the `crown` op kind 3; marching on one's liege is war on it, without defiance a felony: phase 1's honour rules), and comes home with the existing `return`
//!   op. The outcome is the `crown` op kind 4 (`crown_siege_end`): lost (Crown opinion -60 and the punitive army is certain), ransom (`RANSOM` by cart, demands
//!   paused a year, the Crown's opinion back to 0) or the crown (the village is King: the Crown demands nothing and pays the royal city's income every day).
//!   **The punitive army** (`Punitive`): sent when a demand is refused below `EMBARGO` after a warning, or when a siege fails. It marches the king's road
//!   (`crown_ticks`), raids like any attacker (a battle with tag `CROWN`, its soldiers weighted), takes at most a tribute's worth and goes home. Paying the price
//!   while it is on the road (`crown_turn_back`, the `crown` op kind 5) turns it back.
use super::*;
use crate::crown::{CROWN, TRIBUTE, TRIBUTE_GOODS, CR_WARNING};
use crate::tactics::{self, Tactics};
use crate::battle::{self, WALL_POST_GAP};

pub const N_STAGES: usize = 7;
pub const ST_BRIDGE1: u8 = 0;
pub const ST_BRIDGE2: u8 = 1;
pub const ST_FORT: u8 = 2;
pub const ST_OUTER: u8 = 3;
pub const ST_INNER: u8 = 4;
pub const ST_CASTLE: u8 = 5;
pub const ST_KEEP: u8 = 6;
/// Men a royal soldier stands for.
pub const ROYAL_WEIGHT: u8 = 4;
/// The royal soldiers' studies: padded armour and spear drill, masonry and drill manuals (well armed, not the best of the realm: a village with every study fights them at an edge).
pub const ROYAL_TECH: u16 = tactics::PADDED_ARMOR | tactics::SPEAR_DRILL | tactics::MASONRY | tactics::DRILL_MANUALS;
/// The garrison of each stage, in men (2280 in all).
pub const STAGE_GARRISON: [u32; N_STAGES] = [160, 200, 200, 520, 440, 360, 280];
/// How far in front of a stage's gate the attackers form up.
const FRONT: [f32; N_STAGES] = [60.0, 60.0, 26.0, 62.0, 20.0, 34.0, 36.0];
/// Most royal bodies on the field at once (posts included); a wave comes out when fewer than `WAVE_AT` stand, as many as there is room for (at most `WAVE_BODIES`).
pub const FIELD_BODIES: u32 = 250;
pub const WAVE_AT: u32 = 90;
pub const WAVE_BODIES: u32 = FIELD_BODIES;
/// Bodies posted on the stage's towers (`TOWER_POST` archers each) and walls (one crossbowman a piece), nearest the front first, at most this many.
pub const POSTS_MAX: u32 = 36;
/// Batteries (crossbows and guns on the walls and towers) the stage being fought mans, nearest the attackers first.
pub const ROYAL_BATTERIES: usize = 6;
const TOWER_POST: u32 = 3;
const POST_REACH: f32 = 80.0;
/// The royal reserve: its cap (and what it starts with), and men a day it gains (halved while an army stands on the king's road).
pub const RESERVE_CAP: u32 = 2000;
pub const RESERVE_REFILL: u32 = 40;
/// Ticks with no battle and no siege camp before the Crown repairs (about three minutes at 1x; a tick is two seconds).
pub const CROWN_QUIET: u64 = 90;
/// Hit points a damaged piece regains, in percent, every `MEND_EVERY` ticks of quiet (a minute).
pub const CROWN_MEND: u32 = 10;
pub const MEND_EVERY: u64 = 30;
/// A ruin is raised again every this many ticks of quiet (a breach of ten pieces closes in about ten minutes).
pub const REBUILD_EVERY: u64 = 30;
/// Men from the reserve into the garrisons every `MEND_EVERY` ticks of quiet.
pub const GARRISON_REFILL: u32 = 20;
/// Quiet ticks for the Crown to march back out to a ring it lost.
pub const RETAKE_EVERY: u64 = 120;
/// Most seconds of fighting at one stage before the attackers give up the assault.
pub const ROYAL_BATTLE_SECS: f32 = 600.0;
/// An assault in which no one falls or runs for this long is over (the attackers left cannot reach the posts, or only their engines are left).
pub const STALL_SECS: f32 = 60.0;
/// An army within this of the stage in front (standing, not marching) is a siege camp; one within `ROAD_REACH` of the king's road holds the road.
pub const CAMP_REACH: f32 = 160.0;
pub const ROAD_REACH: f32 = 40.0;
/// The contingent of an army sent against the royal city (in the attacker's world: `away_to`).
pub const SIEGE_TAG: i32 = -2;
/// What a ransom brings: coin, grain, iron, stone, tools.
pub const RANSOM: [(u8, i32); 5] = [(GD, 3000), (GR, 2000), (IR, 600), (ST, 800), (TL, 200)];
/// What the royal city pays its king every day.
pub const ROYAL_INCOME: [(u8, i32); 4] = [(GD, 120), (GR, 150), (IR, 20), (ST, 40)];
/// Days a ransomed Crown makes no demands.
pub const RANSOM_PAUSE_DAYS: u64 = 4 * SEASON_DAYS;
/// The Crown's opinion after a failed siege (a timed modifier, `OP_REBELLION`).
pub const SIEGE_LOST_OPINION: i32 = -60;
pub const SIEGE_LOST_DAYS: u64 = 120;
/// The fine on top of the overdue tribute that turns the punitive army back, by title.
pub const PUNITIVE_FINE: [i32; 4] = [60, 120, 200, 300];
/// The punitive army is half again a raid on a village of this size.
pub const PUNITIVE_X100: u32 = 150;

/// What a Crown event of phase 2c says (EV_CROWN's `a`, after crown.rs's).
pub const CR_PUNITIVE: i32 = 14;        // the punitive army sets out: b = men
pub const CR_PUNITIVE_HERE: i32 = 15;   // it arrives and attacks
pub const CR_TURNED_BACK: i32 = 16;     // it was turned back by paying
pub const CR_SIEGE: i32 = 17;           // our army goes against the royal city: b = 1 lawful, 0 a felony
pub const CR_SIEGE_LOST: i32 = 18;
pub const CR_RANSOM: i32 = 19;
pub const CR_KING: i32 = 20;
pub const CR_INCOME: i32 = 21;          // the royal city's income: b = coins
pub const CR_PUNISHED: i32 = 22;        // the punitive army took its due: b = coins

/// The siege of the royal city, in the royal city's own world (hashed, snapshot layout L).
#[derive(Clone, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct RoyalSiege {
    pub stage: u8,                       // the first stage still held (N_STAGES: the keep has fallen)
    pub garrison: [u32; N_STAGES],       // men of each stage not on the field
    pub reserve: u32,
    pub touched: u64,                    // the last tick a battle or a siege camp touched the city
    pub camp_until: u64,                 // a siege camp stands until this tick (royal_watch)
    pub road_until: u64,                 // an army holds the king's road until this tick
    pub refill: u32,                     // the reserve's refill, in quarter men... (see `royal_step`)
    pub waves: u32,                      // waves sent out in this assault
    pub captive: bool,                   // the keep has fallen: the king is taken, the victor has to choose
    pub held_by: i32,                    // 0 the Crown; else the tag of the village that took the crown
    pub tag: i32, pub tech: u16,         // the assault going on: who, with what equipment
    pub fled: [u32; NK],                 // attackers of this assault who ran off at a stage already fought
    pub lost: u32,                       // men the Crown lost in this assault
    pub bld_lost: u32,
    pub stall: (u32, f32),               // the fight's casualties so far and the battle second they last changed (no one falls for `STALL_SECS`: the assault ends)
    pub anchors: [[f32; 4]; N_STAGES],   // each stage's gate (x, y) and the way out of it towards the attackers (a unit vector)
}

impl RoyalSiege {
    pub fn new(anchors: [[f32; 4]; N_STAGES]) -> RoyalSiege { RoyalSiege { garrison: STAGE_GARRISON, reserve: RESERVE_CAP, anchors, ..Default::default() } }
    pub fn valid(&self) -> bool {
        self.stage as usize <= N_STAGES && self.garrison.iter().zip(STAGE_GARRISON).all(|(&g, c)| g <= c) && self.reserve <= RESERVE_CAP && self.fled.iter().all(|&n| n <= 100_000)
            && self.anchors.iter().flatten().all(|v| v.is_finite() && v.abs() < 10_000.0) && self.lost <= 10_000_000 && self.stall.1.is_finite()
    }
    pub fn mix(&self, mix: &mut dyn FnMut(u64)) {
        mix(0x5247 ^ self.stage as u64); for &g in &self.garrison { mix(g as u64); } mix(self.reserve as u64); mix(self.touched); mix(self.camp_until); mix(self.road_until);
        mix(self.refill as u64); mix(self.waves as u64); mix(self.captive as u64); mix(self.held_by as i64 as u64); mix(self.tag as i64 as u64); mix(self.tech as u64);
        for &n in &self.fled { mix(n as u64); } mix(self.lost as u64); mix(self.bld_lost as u64); mix(self.stall.0 as u64); mix(self.stall.1.to_bits() as u64);
        for a in &self.anchors { for v in a { mix(v.to_bits() as u64); } }
    }
    /// Where the attackers form up before stage `s`.
    pub fn front(&self, s: usize) -> (f32, f32) { let a = self.anchors[s.min(N_STAGES - 1)]; let d = FRONT[s.min(N_STAGES - 1)]; (a[0] + a[2] * d, a[1] + a[3] * d) }
    pub fn men(&self) -> u32 { self.garrison.iter().sum() }
}

/// The punitive army on the road to the village.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Punitive { pub start: u64, pub arrive: u64, pub units: [u32; NK], pub price: [i32; 3] }

/// The village's war with its liege (in the village's own world; hashed, snapshot layout L).
#[derive(Clone, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct CrownWar {
    pub siege_since: u64,           // the tick our army last went against the royal city (0: no siege open)
    pub punitive: Option<Punitive>,
    pub paused_until: u64,          // a ransomed Crown makes no demands until then
    pub king: bool,                 // we took the crown
    pub outcome: u8,                // the last siege: 0 none, 1 lost, 2 ransomed, 3 the crown taken
    pub sieges: u32,
}

impl CrownWar {
    pub fn valid(&self) -> bool { self.outcome <= 3 && self.punitive.is_none_or(|p| p.units.iter().all(|&n| n <= 10_000) && p.price.iter().all(|&n| (0..=1_000_000).contains(&n)) && p.arrive >= p.start) }
    pub fn mix(&self, mix: &mut dyn FnMut(u64)) {
        if *self == CrownWar::default() { return; }   // (a village that never fought its liege hashes as before)
        mix(0x4357); mix(self.siege_since); mix(self.paused_until); mix(self.king as u64); mix(self.outcome as u64); mix(self.sieges as u64);
        if let Some(p) = &self.punitive { mix(p.start); mix(p.arrive); for &n in &p.units { mix(n as u64); } for &n in &p.price { mix(n as i64 as u64); } }
    }
}

/// The share of a wave of each kind, by the body's place in it: men-at-arms, spearmen, archers and knights.
const WAVE_KINDS: [u8; 10] = [2, 0, 2, 1, 0, 2, 3, 0, 2, 1];

impl World {
    // ================================================================ the royal city's side
    /// Is building `b` one of stage `s`'s works?
    fn royal_in_stage(rs: &RoyalSiege, s: usize, b: &Building) -> bool {
        let (cx, cy) = terrain::ROYAL_CITY;
        let r = (b.x - cx).hypot(b.y - cy);
        let a = rs.anchors[s];
        let d = (b.x - a[0]).hypot(b.y - a[1]);
        match s as u8 {
            ST_BRIDGE1 | ST_BRIDGE2 => d < 240.0 && ((b.x - a[0]) * a[2] + (b.y - a[1]) * a[3]).abs() < 6.0,
            ST_FORT => d < 40.0,
            ST_OUTER => (r - royal::R_OUTER).abs() < 8.0,
            ST_INNER => (r - royal::R_INNER).abs() < 8.0,
            ST_CASTLE => r < royal::R_CASTLE_OUT + 8.0 && r > royal::R_CASTLE_IN - 8.0,
            ST_KEEP => b.kind == KEEP,
            _ => false,
        }
    }

    /// The batteries the royal city mans in a fight: those of the stage being fought, the `ROYAL_BATTERIES` nearest the attackers' front.
    pub(crate) fn royal_batteries(&self, guns: Vec<(f32, f32, u8)>) -> Vec<(f32, f32, u8)> {
        let Some(rs) = self.royal.as_ref() else { return guns };
        let s = (rs.stage as usize).min(N_STAGES - 1);
        let (fx, fy) = rs.front(s);
        let mut v: Vec<(f32, (f32, f32, u8))> = guns.into_iter().filter(|g| self.buildings.iter().any(|b| b.x == g.0 && b.y == g.1 && Self::royal_in_stage(rs, s, b))).map(|g| ((g.0 - fx).hypot(g.1 - fy), g)).collect();
        v.sort_by(|p, q| p.0.total_cmp(&q.0));
        v.truncate(ROYAL_BATTERIES);
        v.into_iter().map(|p| p.1).collect()
    }

    /// Start (or join) an assault at the stage in front: the attackers form up before its gate, its posts man the towers and walls, the first wave comes out.
    fn royal_begin(&mut self, atk: [u32; NK], tag: i32, tech: u16) -> bool {
        let Some(rs) = self.royal.as_ref() else { return false };
        if self.battle.is_some() || rs.stage as usize >= N_STAGES || rs.captive || rs.held_by != 0 || atk.iter().sum::<u32>() == 0 { return false; }
        let s = rs.stage as usize;
        let [gx, gy, ox, oy] = rs.anchors[s];
        let (fx, fy) = rs.front(s);
        let angle = oy.atan2(ox);
        let mut units: Vec<Unit> = vec![];
        let mut k = 0u32;
        for (kind, &n) in atk.iter().enumerate() {
            for _ in 0..n {
                let row = (k / 12) as f32; let col = (k % 12) as f32 - 5.5;
                units.push(Unit::new(1, kind as u8, fx + ox * row * 2.2 - oy * col * 2.0, fy + oy * row * 2.2 + ox * col * 2.0, angle + std::f32::consts::PI));
                k += 1;
            }
        }
        // the posts: archers on the stage's towers, crossbowmen on its stone walls, nearest the front first, out of the stage's garrison
        let mut posts: Vec<(f32, usize)> = self.buildings.iter().enumerate().filter(|(_, b)| b.hp > 0.0 && matches!(b.kind, TOWER | KEEP | WALL) && (b.kind != WALL || b.tier >= 2) && Self::royal_in_stage(rs, s, b))
            .map(|(i, b)| ((b.x - fx).hypot(b.y - fy), i)).filter(|p| p.0 < POST_REACH + FRONT[s]).collect();
        posts.sort_by(|p, q| p.0.total_cmp(&q.0).then(p.1.cmp(&q.1)));
        let mut garrison = rs.garrison[s];
        let mut bodies = 0u32;
        for (_, i) in posts {
            let b = &self.buildings[i];
            let n = if b.kind == WALL { 1 } else { TOWER_POST };
            for j in 0..n {
                if bodies >= POSTS_MAX || garrison == 0 { break; }
                let men = 1; garrison -= men; bodies += 1;   // (a post is one man, as on any village's walls)
                let mut u = if b.kind == WALL {
                    let (ux, uy) = self.wall_along(i); let off = (j as f32 - 0.0) * WALL_POST_GAP;
                    let mut u = Unit::new(0, CROSSBOW, b.x + ux * off, b.y + uy * off, 0.0); u.pelev = battle::wall_walk_height(b.tier); u.elev = u.pelev; u.held = true; u
                } else { let a = j as f32 * 2.1; Unit::new(0, ARCHER, b.x + a.cos(), b.y + a.sin(), 0.0) };
                u.hx = b.x; u.hy = b.y; u.charge = false; u.set_weight(men as u8);
                units.push(u);
            }
        }
        let ladders = if atk[0] + atk[2] > 0 { ((atk[0] + atk[2]) / 4).max(1) } else { 0 };
        let mut b = Battle { ladders, ladders_used: 0, spots: vec![], sites: vec![], bridges: vec![], units, t: 0.0, pillage: 0.0, tag, angle, spawn: [fx, fy], atk_start: atk, atk_dead: 0, def_dead: 0, militia_dead: 0, bld_lost: 0, rout: vec![], start_side: [0, 0], fled: [0, 0], fled_kinds: [0; NK], fixed: vec![], lair: -1, lair_at: [0.0, 0.0], boss: 0, bname: 0, bought: false, bought_t: 0.0, objective: None, siege: Default::default(), tactics: Tactics { tech: [self.military_tech, tech & tactics::EQUIP_MASK], ..Tactics::default() } };
        for u in &b.units { b.start_side[u.side as usize] += 1; }
        b.siege = self.siege_train(&atk, gx, gy, ox, oy, FRONT[s]);
        b.fixed = self.bridge_points();
        self.battle = Some(b);
        let rs = self.royal.as_mut().expect("the royal siege");
        rs.garrison[s] = garrison; rs.tag = tag; rs.tech = tech; rs.touched = self.tick; rs.stall = (0, 0.0);
        self.royal_wave();
        self.push_event(EV_BATTLE, atk.iter().sum::<u32>() as i32, tag);
        true
    }

    /// The next wave marches out of the stage's gate when too few of its men are left on the field.
    pub(crate) fn royal_wave(&mut self) {
        let Some(rs) = self.royal.as_mut() else { return };
        let s = rs.stage as usize;
        let Some(b) = self.battle.as_mut() else { return };
        if s >= N_STAGES || rs.garrison[s] == 0 { return; }
        let alive = b.units.iter().filter(|u| u.side == 0 && u.alive).count() as u32;
        if alive >= WAVE_AT { return; }
        let w = ROYAL_WEIGHT as u32;
        let n = (FIELD_BODIES - alive.min(FIELD_BODIES)).min(WAVE_BODIES).min(rs.garrison[s].div_ceil(w));
        let [gx, gy, ox, oy] = rs.anchors[s];
        for i in 0..n {
            let men = rs.garrison[s].min(w); rs.garrison[s] -= men;
            let (row, col) = ((i / 6) as f32, (i % 6) as f32 - 2.5);
            // they come out of the gate in a column of six and form up in front of it
            let (x, y) = (gx - ox * (6.0 + row * 1.4) - oy * col * 1.2, gy - oy * (6.0 + row * 1.4) + ox * col * 1.2);
            let (rank, file) = ((i / 16) as f32, (i % 16) as f32 - 7.5);
            let mut u = Unit::new(0, WAVE_KINDS[(i as usize + rs.waves as usize * 3) % WAVE_KINDS.len()], x, y, oy.atan2(ox));
            u.hx = gx + ox * (9.0 + rank * 1.8) - oy * file * 1.6; u.hy = gy + oy * (9.0 + rank * 1.8) + ox * file * 1.6;
            u.set_weight(men as u8);
            b.units.push(u); b.start_side[0] += 1;
        }
        if n > 0 { rs.waves += 1; }
    }

    /// The royal battle's end, in place of `check_battle_end`: a stage falls when its last man is down (the attackers go on to the next), the assault ends
    /// when the attackers are all gone, when the keep falls, or after `ROYAL_BATTLE_SECS` at one stage.
    pub(crate) fn royal_check_end(&mut self) {
        let Some(b) = self.battle.as_ref() else { return };
        let Some(rs) = self.royal.as_ref() else { return };
        let atk = b.units.iter().filter(|u| u.side == 1 && u.alive).count();
        let def = b.units.iter().filter(|u| u.side == 0 && u.alive).count();
        let s = rs.stage as usize;
        let n = b.atk_dead + b.def_dead + b.fled[0] + b.fled[1] + b.bld_lost;
        let (t, stalled) = (b.t, n == rs.stall.0 && b.t - rs.stall.1 > STALL_SECS);
        if n != rs.stall.0 { self.royal.as_mut().expect("the royal siege").stall = (n, t); }
        if atk == 0 { self.royal_end_assault(true); }
        else if t > battle::DEPLOY_SECS && def == 0 && (s >= N_STAGES || self.royal.as_ref().is_some_and(|r| r.garrison[s] == 0)) { self.royal_stage_falls(); }
        else if t > ROYAL_BATTLE_SECS || stalled { self.royal_end_assault(true); }
    }

    /// What the fight at this stage cost: the royal men who fell, the attackers who ran off; the ones who fled of the Crown's go back to the reserve.
    fn royal_tally(&mut self, b: &Battle) {
        let Some(rs) = self.royal.as_mut() else { return };
        for u in b.units.iter().filter(|u| u.side == 0) {
            if u.escaped { rs.reserve = (rs.reserve + u.men()).min(RESERVE_CAP); } else if !u.alive { rs.lost = rs.lost.saturating_add(u.men()); }
        }
        for k in 0..NK { rs.fled[k] = rs.fled[k].saturating_add(b.fled_kinds[k]); }
        rs.bld_lost = rs.bld_lost.saturating_add(b.bld_lost);
    }

    fn royal_stage_falls(&mut self) {
        self.last_battle_frame = self.battle_units_flat();
        let Some(b) = self.battle.take() else { return };
        self.royal_tally(&b);
        let mut surv = [0u32; NK];
        for u in b.units.iter().filter(|u| u.side == 1 && u.alive && (u.kind as usize) < NK) { surv[u.kind as usize] += 1; }
        let rs = self.royal.as_mut().expect("the royal siege");
        rs.stage += 1; rs.waves = 0;
        let (stage, tag, tech) = (rs.stage, rs.tag, rs.tech);
        self.push_event(EV_CROWN, CR_STAGE, stage as i32);
        if stage as usize >= N_STAGES {
            self.royal.as_mut().expect("the royal siege").captive = true;
            self.royal_report(b.tag, false, surv);
            return;
        }
        if !self.royal_begin(surv, tag, tech) { self.royal_report(tag, true, surv); }   // (they go straight on to the next stage)
    }

    /// The assault is over (`held`: the Crown held; else the keep has fallen): the report the attacker's page reads, as any battle's.
    fn royal_end_assault(&mut self, held: bool) {
        self.last_battle_frame = self.battle_units_flat();
        let Some(b) = self.battle.take() else { return };
        self.royal_tally(&b);
        let mut surv = [0u32; NK];
        for u in b.units.iter().filter(|u| u.side == 1 && u.alive && (u.kind as usize) < NK) { surv[u.kind as usize] += 1; }
        self.royal_report(b.tag, held, surv);
    }

    fn royal_report(&mut self, tag: i32, held: bool, alive: [u32; NK]) {
        let Some(rs) = self.royal.as_mut() else { return };
        let mut surv = alive; for k in 0..NK { surv[k] = surv[k].saturating_add(rs.fled[k]); }
        let fled: u32 = rs.fled.iter().sum();
        self.report_seq += 1;
        self.report = vec![self.report_seq as i32, held as i32, tag, alive.iter().sum::<u32>() as i32, rs.lost.min(i32::MAX as u32) as i32, rs.bld_lost as i32];
        self.report.extend(surv.iter().map(|&x| x as i32));
        self.report.extend([0i32; N_RES + 1]);   // (no plunder: what the Crown pays is the ransom, chosen afterwards)
        self.report.extend([0, 0, 0, 0, fled as i32, 0]);
        self.report_bought = false;
        rs.fled = [0; NK]; rs.lost = 0; rs.bld_lost = 0; rs.waves = 0; rs.tag = 0; rs.tech = 0; rs.touched = self.tick;
        self.army = [0; NK]; self.vets = [0; NK];
        self.after_change();   // (the roads, which wait while the fight is on)
        self.push_event(if held { EV_REPELLED } else { EV_RAID }, 0, 0);
    }

    /// The royal world's tick: the battle (four sub-steps), the next wave, and in quiet times the repairs, the garrisons refilled and the reserve.
    fn royal_tick(&mut self) {
        self.tick += 1;
        self.drawbridge_step();
        for _ in 0..4 { self.fire_substep(); self.battle_substep(); }
        if self.battle.is_some() { self.royal_wave(); }
        let now = self.tick;
        let fighting = self.battle.is_some();
        let Some(rs) = self.royal.as_mut() else { return };
        if fighting || now < rs.camp_until { rs.touched = now; }
        // the reserve: RESERVE_REFILL men a day, half as many while an army holds the king's road (counted in steps of 2 a tick, 1 when the road is held)
        rs.refill += if now < rs.road_until { 1 } else { 2 };
        let per = 2 * DAY as u32 / RESERVE_REFILL;
        while rs.refill >= per { rs.refill -= per; rs.reserve = (rs.reserve + 1).min(RESERVE_CAP); }
        let quiet = now.saturating_sub(rs.touched);
        if fighting || quiet < CROWN_QUIET { return; }
        let since = quiet - CROWN_QUIET;
        if since % MEND_EVERY == 0 {
            // the garrisons refill from the reserve, the stage in front first
            let mut left = GARRISON_REFILL.min(rs.reserve);
            rs.reserve -= left;
            let first = (rs.stage as usize).min(N_STAGES);
            for k in (first..N_STAGES).chain(0..first) { let room = STAGE_GARRISON[k] - rs.garrison[k]; let t = room.min(left); rs.garrison[k] += t; left -= t; }
            rs.reserve += left;
            for b in self.buildings.iter_mut() {
                let max = battle::max_hp(b.kind, b.tier);
                if b.kind != ROAD && b.hp < max && b.burning <= 0.0 && b.hp > 0.0 {   // (roads are not walls: they keep the hit points they were laid with)
                    b.hp = (b.hp + max * CROWN_MEND as f32 / 100.0).min(max); }
            }
        }
        let rs = self.royal.as_mut().expect("the royal siege");
        if since % RETAKE_EVERY == RETAKE_EVERY - 1 && rs.stage > 0 && rs.held_by == 0 && !rs.captive { rs.stage -= 1; }
        if since % REBUILD_EVERY == REBUILD_EVERY / 2 && !self.ruins.is_empty() {
            // the Crown's stores pay for it (they refill every day: the royal lands)
            for s in self.stock.iter_mut() { *s = (*s).max(50_000); }
            let mut i = 0;
            while i < self.ruins.len() { if self.do_rebuild(i) == 0 { break; } i += 1; }
        }
    }
}

#[wasm_bindgen]
impl World {
    /// The royal city's world goes on a tick (only that world: elsewhere nothing happens). See `royal_tick`.
    pub fn royal_step(&mut self) { if self.royal.is_some() { self.royal_tick(); } }
    /// What the attacker's page sees round the city this tick: `camp`, one of its armies stands within `CAMP_REACH` of the stage in front (a siege camp:
    /// no repairs while it stays); `road`, one stands on the king's road (the reserve refills half as fast). Call before `royal_step`.
    pub fn royal_watch(&mut self, camp: bool, road: bool) {
        let now = self.tick;
        if let Some(rs) = self.royal.as_mut() { if camp { rs.camp_until = now + 2; } if road { rs.road_until = now + 2; } }
    }
    /// An army of village `tag` (its equipment `tech`) goes against the royal city: an assault starts at the stage in front, or the army joins the one going on.
    /// 0 started, 1 joined, -1 not the royal city or nonsense, -2 the city is not to be attacked now (the king is captive, or it has a king of the attacker's own), -3 another fight.
    pub fn royal_assault(&mut self, atk: &[u32], tag: i32, tech: u16) -> i32 {
        let Some(rs) = self.royal.as_ref() else { return -1 };
        let Some(atk) = kinds(atk) else { return -1 };
        let atk = atk.map(|n| n.min(300));
        if tag == 0 || atk.iter().sum::<u32>() == 0 { return -1; }
        if rs.captive || rs.held_by != 0 || rs.stage as usize >= N_STAGES { return -2; }
        if let Some(b) = self.battle.as_mut() {
            if b.tag != tag { return -3; }
            let (fx, fy) = rs.front(rs.stage as usize); let (ox, oy) = (rs.anchors[rs.stage as usize][2], rs.anchors[rs.stage as usize][3]);
            let mut k = 0u32;
            for (kind, &n) in atk.iter().enumerate() { for _ in 0..n {
                let row = 4.0 + (k / 12) as f32; let col = (k % 12) as f32 - 5.5;
                b.units.push(Unit::new(1, kind as u8, fx + ox * row * 2.2 - oy * col * 2.0, fy + oy * row * 2.2 + ox * col * 2.0, b.angle + std::f32::consts::PI));
                b.start_side[1] += 1; k += 1;
            } }
            for q in 0..NK { b.atk_start[q] += atk[q]; }
            b.ladders += (atk[0] + atk[2]) / 4;
            return 1;
        }
        if self.royal_begin(atk, tag, tech) { 0 } else { -3 }
    }
    /// The victor of a captive king chooses (`kind` 1 ransom: the Crown is restored and repairs; 2 the crown: the city is `tag`'s). 0 done, -1 nothing to choose.
    pub fn royal_resolve(&mut self, kind: u8, tag: i32) -> i32 {
        let Some(rs) = self.royal.as_mut() else { return -1 };
        if !rs.captive || !matches!(kind, 1 | 2) || tag == 0 { return -1; }
        rs.captive = false; rs.stage = (N_STAGES - 1) as u8; rs.touched = self.tick;
        if kind == 2 { rs.held_by = tag; rs.stage = 0; }
        0
    }
    /// The royal city has a king already (a village that took the crown, after a reload): the city is its, and no target.
    pub fn royal_set_king(&mut self, tag: i32) { if let Some(rs) = self.royal.as_mut() { rs.held_by = tag; rs.captive = false; rs.stage = 0; } }
    /// The royal city's ruler, zero while the Crown holds it, or -1 while the king is captive.
    pub fn royal_holder(&self) -> i32 {
        self.royal.as_ref().map_or(0, |siege| if siege.captive { -1 } else { siege.held_by })
    }

    /// The siege for the page: [stage (0 the outer bridge wall .. 6 the keep, 7 fallen), captive, held by (tag, 0 the Crown), reserve, reserve cap,
    /// state (0 quiet and whole, 1 repairing, 2 a siege camp stands, 3 fighting, 4 something to repair, waiting for quiet), ticks until the repairs start, road held,
    /// royal bodies on the field, men on the field, waves this assault, ruins, damaged pieces, the attackers' front (x, y), men the Crown lost this assault,
    /// then the garrison of each stage and its full strength (7 + 7)].
    pub fn royal_status(&self) -> Vec<i32> {
        let Some(rs) = self.royal.as_ref() else { return vec![] };
        let now = self.tick;
        let (bodies, men) = self.battle.as_ref().map_or((0, 0), |b| b.units.iter().filter(|u| u.side == 0 && u.alive).fold((0, 0), |(n, m), u| (n + 1, m + u.men() as i32)));
        let damaged = self.buildings.iter().filter(|b| b.kind != ROAD && b.hp < battle::max_hp(b.kind, b.tier) - 0.5).count() as i32;
        let quiet = now.saturating_sub(rs.touched);
        let needs = damaged > 0 || !self.ruins.is_empty() || rs.men() < STAGE_GARRISON.iter().sum::<u32>() || rs.stage > 0;
        let state = if self.battle.is_some() { 3 } else if now < rs.camp_until { 2 } else if !needs { 0 } else if quiet < CROWN_QUIET { 4 } else { 1 };
        let (fx, fy) = rs.front(rs.stage as usize);
        let mut v = vec![rs.stage as i32, rs.captive as i32, rs.held_by, rs.reserve as i32, RESERVE_CAP as i32, state, CROWN_QUIET.saturating_sub(quiet) as i32, (now < rs.road_until) as i32,
            bodies, men, rs.waves as i32, self.ruins.len() as i32, damaged, fx.round() as i32, fy.round() as i32, rs.lost as i32];
        v.extend(rs.garrison.iter().map(|&g| g as i32)); v.extend(STAGE_GARRISON.iter().map(|&g| g as i32));
        v
    }
    /// Where an army forms up before stage `stage` (-1: the stage in front): [x, y, gate x, gate y].
    pub fn royal_front(&self, stage: i32) -> Vec<f32> {
        let Some(rs) = self.royal.as_ref() else { return vec![] };
        let s = if stage < 0 { rs.stage as usize } else { stage as usize }.min(N_STAGES - 1);
        let (x, y) = rs.front(s); vec![x, y, rs.anchors[s][0], rs.anchors[s][1]]
    }
    /// The numbers the page needs to tell a siege camp and the king's road: [CAMP_REACH, ROAD_REACH, stages, men a royal soldier stands for].
    pub fn royal_limits() -> Vec<f32> { vec![CAMP_REACH, ROAD_REACH, N_STAGES as f32, ROYAL_WEIGHT as f32] }
    /// The men each battle unit stands for, in the order of `battle_units_flat` (1 for everyone but the Crown's soldiers).
    pub fn battle_weights(&self) -> Vec<u8> { self.battle.as_ref().map_or(vec![], |b| b.units.iter().map(|u| u.men() as u8).collect()) }
    /// Men on each side of the battle, alive: [defenders, attackers] (a weighted soldier counts as the men he stands for).
    pub fn battle_men(&self) -> Vec<u32> {
        let mut m = [0u32; 2];
        if let Some(b) = &self.battle { for u in b.units.iter().filter(|u| u.alive) { m[u.side as usize & 1] += u.men(); } }
        m.to_vec()
    }
}

/// What a Crown event says when a stage of the royal city falls: b = the stage now in front (7: the keep has fallen).
pub const CR_STAGE: i32 = 23;

impl World {
    // ================================================================ the attacker's side
    /// The punitive army for this village now: half again a raid on a village of its size, in weighted royal soldiers, with siege engines from Count up.
    pub(crate) fn punitive_force(&self) -> [u32; NK] {
        let men = self.bandit_force(0.5);
        let w = ROYAL_WEIGHT as u32;
        let mut u = [0u32; NK];
        for k in 0..4 { u[k] = (men[k] * PUNITIVE_X100 / 100).div_ceil(w); }
        u[0] = u[0].max(3); u[2] = u[2].max(2);
        let t = self.realm.title.min(3) as u32;
        if t >= 2 { u[4] = t - 1; u[5] = t - 1; }
        u
    }
    /// The punitive army sets out from the royal city (unless one is on the road already).
    pub(crate) fn crown_send_punitive(&mut self) {
        if self.crown_siege.punitive.is_some() || self.crown_siege.king { return; }
        let units = self.punitive_force();
        let owed = self.crown.owed;
        let base = if owed.iter().all(|&n| n == 0) { self.tribute_due_now() } else { owed };
        let fine = PUNITIVE_FINE[(self.realm.title as usize).min(3)];
        let price = [base[0], base[1], base[2] + fine];
        let now = self.tick;
        self.crown_siege.punitive = Some(Punitive { start: now, arrive: now + self.crown_ticks(), units, price });
        self.crown.warnings = 0;
        let men: u32 = units.iter().take(4).sum::<u32>() * ROYAL_WEIGHT as u32;
        self.push_event(EV_CROWN, CR_PUNITIVE, men as i32);
    }
    /// A refusal while the Crown's opinion is below `EMBARGO`: the first is a warning, the next sends the punitive army.
    pub(crate) fn crown_punish_refusal(&mut self) {
        if self.crown_opinion() >= crown::EMBARGO { return; }
        self.crown.warnings = self.crown.warnings.saturating_add(1);
        self.push_event(EV_CROWN, CR_WARNING, self.crown.warnings as i32);
        if self.crown.warnings >= 2 { self.crown_send_punitive(); }
    }
    /// Every tick: the punitive army arrives and attacks (as soon as no other fight is on).
    pub(crate) fn crown_punitive_step(&mut self) {
        let Some(p) = self.crown_siege.punitive else { return };
        if self.tick < p.arrive || self.battle.is_some() || self.fair_peace() { return; }   // (it waits until a fair is over: fair.rs)
        let m = terrain::march(self.seed);
        let angle = (m.head.1 - self.oy as f32).atan2(m.head.0 - self.ox as f32);
        if !self.begin_battle(p.units, angle, CROWN) { return; }
        self.crown_siege.punitive = None;
        if let Some(b) = self.battle.as_mut() { for u in b.units.iter_mut().filter(|u| u.side == 1 && u.kind < 4) { u.set_weight(ROYAL_WEIGHT); } b.tactics.tech[1] = tactics::EQUIP_MASK; }
        self.push_event(EV_CROWN, CR_PUNITIVE_HERE, 0);
    }
    pub(crate) fn loyalist_result(&mut self, won: bool) {
        let round = self.loyalist_round();
        if round == 0 { return; }
        self.homage.loyalist_round = 0;
        if !won {
            self.crown_siege_end(0);
        } else if round == 1 {
            self.homage.loyalist_round = 2;
            self.crown_send_punitive();
            if let Some(p) = self.crown_siege.punitive.as_mut() {
                p.arrive = p.arrive.saturating_add(5 * DAY);
                p.units = p.units.map(|n| (n * 3 / 2).min(300));
            }
        } else {
            self.crown_siege_end(2);
        }
    }

    /// The punitive army plundered: it takes a tribute's worth at most (what is owed, or a season's tribute), and what it takes pays what is owed.
    pub(crate) fn punitive_loot(&mut self) -> [i32; N_RES] {
        let mut loot = [0i32; N_RES];
        let t = TRIBUTE[(self.realm.title as usize).min(3)];
        for (i, &r) in TRIBUTE_GOODS.iter().enumerate() {
            let want = self.crown.owed[i].max(t[i]).max(if r == GD { 40 } else { 0 });
            let take = want.min(self.stock[r as usize].max(0));
            self.stock[r as usize] -= take; loot[r as usize] = take;
            self.crown.owed[i] = (self.crown.owed[i] - take).max(0);
        }
        if self.crown.owed.iter().all(|&n| n == 0) { self.crown.due = 0; }
        self.push_event(EV_CROWN, CR_PUNISHED, loot[GD as usize]);
        loot
    }
    /// The Crown's day for a king, or while a ransomed Crown keeps quiet. True: the rest of the Crown's day is skipped.
    pub(crate) fn crown_war_day(&mut self) -> bool {
        if self.crown_siege.king {
            let cap = self.storage_cap();
            for (r, n) in ROYAL_INCOME { self.stock[r as usize] = Self::add_capped(self.stock[r as usize], n, cap); }
            self.push_event(EV_CROWN, CR_INCOME, ROYAL_INCOME[0].1);
            return true;
        }
        self.loyalist_round() != 0 || self.tick < self.crown_siege.paused_until
    }
}

#[wasm_bindgen]
impl World {
    /// Our army `id` goes in against the royal city (the `crown` op, kind 3): its soldiers leave the field as the contingent `SIEGE_TAG`. Marching on one's liege is
    /// war on the Crown: without a defiance in force it is war without defiance (honour -25, phase 1), and the Crown's opinion collapses as on any declaration.
    /// Returns the soldiers that went (empty: none, or we are the king).
    pub fn crown_assault(&mut self, id: u32) -> Vec<u32> {
        if self.crown_siege.king || self.loyalist_round() != 0 { return vec![]; }
        let u = self.det_send_to(id, SIEGE_TAG);
        if u.iter().all(|&n| n == 0) { return u; }
        self.sunday_hostilities();
        let at_war = self.wars.iter().any(|w| w.0 == CROWN && self.tick < w.1 + 30 * DAY);
        if !at_war {
            let lawful = self.war_begins(CROWN);
            let r = self.relation(CROWN); self.opinion_add(CROWN, OP_WAR, -80 - r.max(0));
            self.push_event(EV_CROWN, CR_SIEGE, lawful as i32);
        }
        self.crown_siege.siege_since = self.tick.max(1); self.crown_siege.sieges = self.crown_siege.sieges.saturating_add(1);
        u
    }
    /// How the siege ended (the `crown` op, kind 4): 0 lost (Crown opinion -60 and the punitive army sets out), 1 the keep fell and we take a ransom, 2 the keep
    /// fell and we take the crown. 0 done, -1 no siege of ours is open, -2 nonsense.
    pub fn feudal_claim_crown(&mut self) -> i32 {
        if !self.feudal_crown_eligible() { return -3; }
        if self.crown_siege.siege_since == 0 || self.crown_siege.king || self.loyalist_round() != 0 { return -1; }
        self.homage.loyalist_round = 1;
        self.crown_siege.punitive = None;
        self.crown_send_punitive();
        0
    }

    pub fn crown_siege_end(&mut self, outcome: u8) -> i32 {
        if outcome > 2 { return -2; }
        if self.crown_siege.siege_since == 0 || self.crown_siege.king || self.loyalist_round() != 0 { return -1; }
        self.crown_siege.siege_since = 0;
        let now = self.tick;
        match outcome {
            0 => {
                self.opinion_set(CROWN, OP_REBELLION, SIEGE_LOST_OPINION, SIEGE_LOST_DAYS);
                self.crown_siege.outcome = 1; self.push_event(EV_CROWN, CR_SIEGE_LOST, 0);
                self.crown_send_punitive();
            }
            1 => {
                let back = self.crown_ticks();
                for (r, n) in RANSOM { let mut left = n; while left > 0 { let k = left.min(500); left -= k; if self.crown.returns.len() < crown::MAX_CARTS { self.crown.returns.push(crown::CrownCart { res: r, amount: k, eta: now + back, reason: 0 }); } else { let cap = self.storage_cap(); self.stock[r as usize] = Self::add_capped(self.stock[r as usize], k, cap); } } }
                self.crown_restored();
                self.crown_siege.paused_until = now + RANSOM_PAUSE_DAYS * DAY;
                self.crown_siege.outcome = 2; self.push_event(EV_CROWN, CR_RANSOM, RANSOM[0].1);
            }
            _ => {
                self.crown_restored();
                self.crown_siege.king = true; self.crown_siege.outcome = 3;
                if self.realm.title < 3 { self.realm.title = 3; self.push_event(EV_REALM, realm::R_TITLE, 3); }
                self.crown.licence = true;
                self.push_event(EV_CROWN, CR_KING, 0);
            }
        }
        0
    }
    /// Pay what the punitive army came for while it is on the road (the `crown` op, kind 5): the overdue tribute and a fine, at once; it turns back.
    /// 0 turned back, -1 none on the road, -6 the stores cannot pay it.
    pub fn crown_turn_back(&mut self) -> i32 {
        if self.loyalist_round() != 0 { return -1; }
        let Some(p) = self.crown_siege.punitive else { return -1 };
        if TRIBUTE_GOODS.iter().zip(p.price).any(|(&r, n)| self.stock[r as usize] < n) { return -6; }
        for (&r, n) in TRIBUTE_GOODS.iter().zip(p.price) { self.stock[r as usize] -= n; }
        self.crown_siege.punitive = None;
        self.crown.owed = [0; 3]; self.crown.due = 0;
        self.opinions.retain(|o| !(o.tag == CROWN && o.reason == OP_TRIBUTE_LATE));
        self.push_event(EV_CROWN, CR_TURNED_BACK, p.price[2]);
        self.town_fought_crown(false);   // (a town that had declared itself free has thought better of it)
        0
    }
    pub fn crown_is_king(&self) -> bool { self.crown_siege.king }
    pub fn crown_siege_open(&self) -> bool { self.crown_siege.siege_since != 0 }

    /// The village's war with its liege for the page: [siege open (0/1), punitive army on the road (0/1), ticks until it arrives, its men, the price to turn it
    /// back (grain, iron, coin), days the Crown keeps quiet after a ransom, king (0/1), the last siege's outcome (0 none, 1 lost, 2 ransomed, 3 the crown), sieges,
    /// war on the Crown would be lawful now (0/1), the tick it set out, the ticks its road takes].
    pub fn crown_war_flat(&self) -> Vec<i32> {
        let c = &self.crown_siege; let now = self.tick;
        let (on, left, men, price, start, road) = c.punitive.map_or((0, 0, 0, [0; 3], 0, 0), |p| (1, p.arrive.saturating_sub(now) as i32, (p.units.iter().take(4).sum::<u32>() * ROYAL_WEIGHT as u32) as i32, p.price, p.start as i32, (p.arrive - p.start) as i32));
        vec![(c.siege_since > 0) as i32, on, left, men, price[0], price[1], price[2], c.paused_until.saturating_sub(now).div_ceil(DAY) as i32, c.king as i32, c.outcome as i32, c.sieges as i32, self.war_lawful_now(CROWN) as i32, start, road]
    }
}

impl World {
    /// The Crown restored after the siege (ransom or crown): nothing owed, the punitive army called off, and the Crown's opinion back to 0.
    fn crown_restored(&mut self) {
        self.crown.owed = [0; 3]; self.crown.due = 0; self.crown.demand = 0; self.crown.warnings = 0;
        self.crown_siege.punitive = None;
        self.opinions.retain(|o| o.tag != CROWN);
        let r = self.relation(CROWN);
        if r != 0 { self.opinion_add(CROWN, OP_OLD, -r); }
    }
}
