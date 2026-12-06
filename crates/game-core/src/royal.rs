//! The royal city (docs/FEUDAL-PLAN.md 3.4.7, "Phase 2b as built"): the Crown's seat on its plateau in the Royal March, laid out ring by ring from pieces the game already has.
//!
//! It is a `World` of its own (like a computer village of PVE mode), made by `World::royal_city` from the seed alone, so every page has the same city. It is laid out
//! here by hand-written code, not by any planner, and never builds after that (phase 2b: it stands; its siege, repairs and garrison are phase 2c). From the outside in:
//!
//! * **The approach**: the king's road over the land bridge and the royal bridge (a fortified bridge site: a gate and towers at the bridge head), up the glacis.
//! * **Ring 1**: a wide wet moat (`R_MOAT`), fed by a canal from the river's bend, and the outer wall (`R_OUTER`, stone of the top tier with rampart, crossbows,
//!   guns, hoarding and banners) with a tower every five pieces (about 38 units) and three gatehouses, each a gate between two towers behind a drawbridge (west,
//!   on the king's road; north-east; south-east: on the diagonals, so the drawbridges line up).
//! * **The lists** between the walls: open ground.
//! * **Ring 2**: the inner town wall (`R_INNER`), as strong and standing higher (the town's terrace is 3.5 above the lists: see royal_march.rs), with a tower every
//!   four pieces; its gates are turned off the outer ones (a bent way in). Inside it the royal town: rings of houses, markets at the gates, a cathedral on a square,
//!   barracks, storehouses, wells, a courthouse and a hospital, along streets from the gates to the castle.
//! * **Ring 3**: the castle on its hill (the ground levelled up to `MOUND_H`, about 10 above the town), a dry neck ditch (Lower Ground pieces) where the hill faces
//!   the town's main gate, a lower outer curtain (tier 2, but the top tier as a shield wall on the side facing that gate) and a higher inner curtain (the top tier,
//!   crossbows and guns), each gate between twin towers.
//! * **Ring 4**: the citadel: the palace castle (the town hall at the top tier) and the keep (a Bergfried at the top tier).
use super::*;
use std::f32::consts::{FRAC_PI_4, PI, TAU};

pub const R_MOAT: f32 = 268.0;
pub const R_OUTER: f32 = 250.0;
pub const R_INNER: f32 = 212.0;
pub const R_CASTLE_OUT: f32 = 84.0;
pub const R_CASTLE_IN: f32 = 62.0;
pub const R_MOUND: f32 = 94.0;
pub const MOUND_H: f32 = 27.0;
/// Pieces round each ring (multiples of 8, so the gates on the diagonals fall on a piece).
const N_OUTER: usize = 208;
const N_INNER: usize = 176;
const N_CASTLE_OUT: usize = 72;
const N_CASTLE_IN: usize = 52;
const N_MOAT: usize = 304;
/// The angles of the outer gates (x east, y south: west on the king's road, north-east, south-east).
pub const OUTER_GATES: [f32; 3] = [PI, -FRAC_PI_4, FRAC_PI_4];
/// The inner gates, turned off the outer ones: who comes over the outer wall has to cross the lists under fire to reach them.
const INNER_GATES: [f32; 3] = [PI - 0.3, -FRAC_PI_4 + 0.3, FRAC_PI_4 - 0.3];
const CASTLE_GATE: f32 = PI / 2.0;

const WALL_OPTS: u16 = (1 << 1) | (1 << 2) | (1 << RAMPART_BIT) | (1 << WALL_CROSSBOW_BIT) | (1 << WALL_GUN_BIT);   // banners, hoarding, rampart, crossbows, guns
const CURTAIN_OPTS: u16 = (1 << 1) | (1 << 2) | (1 << RAMPART_BIT);   // the lower outer curtain: banners, hoarding, rampart
const TOWER_OPTS: u16 = 1 | (1 << 1) | (1 << TOWER_CROSSBOW_BIT) | (1 << TOWER_GUN_BIT);   // banner, hoarding, crossbows, guns
const GATE_OPTS: u16 = 1 | (1 << 2) | (1 << 3);   // banners, spikes, guard hut
const KEEP_OPTS: u16 = 1 | (1 << 1) | (1 << 2) | (1 << 3);   // banner, hoarding, turrets, beacon

/// The turn (0..7) whose door faces the direction (dx, dy).
/// Where the walls across the land bridge stand, as a share of the way from the old land to the neck: one well out on the bridge, one where it nears the neck (both where it is narrow, about 90 wide: past 0.9 it opens out into the March).
const BRIDGE_LINES: [f32; 2] = [0.40, 0.85];
/// The pieces of a wall across the land bridge stand this far apart (the gate's flanking towers two pieces out), and it runs at most this far each way.
const BARRIER_STEP: f32 = 7.0;
const BARRIER_MAX: f32 = 220.0;
const BARRIER_TOWER_EVERY: usize = 5;
fn facing(dx: f32, dy: f32) -> u8 { ((((dx.atan2(dy) / FRAC_PI_4).round() as i32) % 8 + 8) % 8) as u8 }

impl World {
    /// Put up a finished building of the royal city: no checks and no cost (the Crown laid it out); its tier, design options and hit points as given.
    /// A wall right across the land bridge at `at` (0 where it leaves the old land, 1 at the neck): a gatehouse where the king's road crosses the line, the wall
    /// running out on both sides to the water's edge, a tower at each shore and every `BARRIER_TOWER_EVERY` pieces (the first pair flanking the gate).
    fn royal_barrier(&mut self, m: &terrain::royal_march::March, at: f32) {
        let sp = &m.spine;
        let total: f32 = sp.windows(2).map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)).sum();
        let (mut left, mut p) = (total * at, sp[0]);
        for q in sp.windows(2) { let l = (q[1].0 - q[0].0).hypot(q[1].1 - q[0].1); if left <= l { let t = left / l.max(1e-3); p = (q[0].0 + (q[1].0 - q[0].0) * t, q[0].1 + (q[1].1 - q[0].1) * t); break; } left -= l; p = q[1]; }
        // the gate stands where the road comes nearest that point, the line square to the road there
        let k: usize = (0..m.road.len()).min_by(|&a, &b| { let d = |i: usize| (m.road[i].0 - p.0).hypot(m.road[i].1 - p.1); d(a).total_cmp(&d(b)) }).unwrap_or(0);
        let (a, b) = (m.road[k.saturating_sub(1)], m.road[(k + 1).min(m.road.len() - 1)]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1); let l = dx.hypot(dy).max(1e-3); let (ux, uy) = (dx / l, dy / l);
        let g = m.road[k];
        self.royal_put(GATE, g.0, g.1, facing(ux, uy), 3, GATE_OPTS);
        for side in [-1.0f32, 1.0] {
            let (nx, ny) = (-uy * side, ux * side);
            // how far the dry ground runs out that way (to the water's edge: the low beach too, or an army would walk round the end), at most `BARRIER_MAX`
            let mut reach = BARRIER_STEP;
            while reach < BARRIER_MAX { let (x, y) = (g.0 + nx * (reach + 4.0), g.1 + ny * (reach + 4.0)); let h = self.height_at(x, y); if h < 0.9 || self.ground_is_wet(x, y, h) { break; } reach += 1.0; }
            let n = (reach / BARRIER_STEP).floor() as usize;
            for i in 1..=n {
                let (x, y) = (g.0 + nx * BARRIER_STEP * i as f32, g.1 + ny * BARRIER_STEP * i as f32);
                if i == n || i % BARRIER_TOWER_EVERY == 2 { self.royal_put(TOWER, x, y, 0, 3, TOWER_OPTS); } else { self.royal_put(WALL, x, y, 0, 3, WALL_OPTS); }
            }
        }
    }

    fn royal_put(&mut self, kind: u8, x: f32, y: f32, rot: u8, tier: u8, opts: u16) -> usize {
        let i = self.place_checked(kind, x, y, rot, None, -1) as usize;
        let b = &mut self.buildings[i]; b.tier = tier.min(max_tier(kind)); b.opts = opts; b.hp = battle::max_hp(kind, b.tier);
        i
    }

    /// An earthwork piece with an explicit target height.
    fn royal_earthwork(&mut self, kind: u8, x: f32, y: f32, height: f32) {
        let aux = (height * 16.0).round() as i32;
        self.place_checked(kind, x, y, 0, None, aux);
    }

    /// A road through the points (resampled so no stretch is longer than a road may be), its pieces joined one to the next; pieces in the water are left out.
    fn royal_road(&mut self, pts: &[(f32, f32)], tier: u8) {
        let mut prev: Option<(f32, f32)> = None;
        for w in pts.windows(2) {
            let (a, b) = (w[0], w[1]); let l = (b.0 - a.0).hypot(b.1 - a.1); let n = (l / 7.5).ceil().max(1.0) as i32;
            for k in 0..=n {
                if k == 0 && prev.is_some() { continue; }
                let t = k as f32 / n as f32; let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                let h = self.height_ground(x, y);
                if h < 0.5 || self.ground_is_wet(x, y, h) || self.buildings.iter().any(|o| !matches!(o.kind, ROAD | RAISE | LOWER) && (o.x - x).hypot(o.y - y) < footprint(o.kind, o.tier) + 1.5) { prev = None; continue; }
                let to = [prev.map_or(roadline::Tgt::default(), |p| roadline::Tgt { x: p.0, y: p.1, k: 1 }), roadline::Tgt::default()];
                let i = self.place_checked(ROAD, x, y, 0, Some(to), -1) as usize;
                self.buildings[i].tier = tier;
                prev = Some((x, y));
            }
        }
    }

    /// A ring of wall round (cx, cy): `n` pieces, gates where `gates` say (angles), a tower every `every` pieces standing `out` proud of the wall, two towers flanking
    /// each gate. `tier_at` gives each piece's tier from its angle. Returns the gate positions.
    #[allow(clippy::too_many_arguments)]
    fn royal_ring(&mut self, r: f32, n: usize, gates: &[f32], every: usize, tower_tier: u8, opts: u16, tier_at: impl Fn(f32) -> u8) -> Vec<(f32, f32)> {
        let (cx, cy) = terrain::ROYAL_CITY;
        let slot = |k: f32| { let a = k * TAU / n as f32; (cx + a.cos() * r, cy + a.sin() * r, a) };
        let gate_slots: Vec<usize> = gates.iter().map(|&g| ((g.rem_euclid(TAU) / TAU * n as f32).round() as usize) % n).collect();
        let near_gate = |k: usize, d: usize| gate_slots.iter().any(|&g| { let dk = (k as i32 - g as i32).rem_euclid(n as i32) as usize; dk.min(n - dk) <= d });
        let mut out = vec![];
        for k in 0..n {
            let (x, y, a) = slot(k as f32);
            if gate_slots.contains(&k) { self.royal_put(GATE, x, y, facing(-a.cos(), -a.sin()), 3, GATE_OPTS); out.push((x, y)); continue; }
            self.royal_put(WALL, x, y, 0, tier_at(a), if tier_at(a) >= 3 { opts } else { CURTAIN_OPTS });
        }
        let tower = |w: &mut World, k: f32, push: f32| { let (x, y, a) = slot(k); let (ux, uy) = (a.cos(), a.sin()); w.royal_put(TOWER, x + ux * push, y + uy * push, facing(ux, uy), tower_tier, TOWER_OPTS); };
        for k in 0..n { if k % every == every / 2 && !near_gate(k, 2) { tower(self, k as f32 + 0.5, 3.0); } }
        for &g in &gate_slots { for s in [-1.5f32, 1.5] { tower(self, g as f32 + s, 3.4); } }
        out
    }

    /// The royal city of `seed`: a world of its own at `terrain::ROYAL_CITY`, owned by the Crown, laid out ring by ring. The same on every page.
    pub fn royal_city(seed: u64) -> World {
        let (cx, cy) = terrain::ROYAL_CITY;
        let mut w = World::new(seed, cx as i32, cy as i32);
        w.stock = [100_000_000; N_RES];
        w.defer_roads = true;
        // the castle's hill: the ground levelled up round the middle (the town's terrace is the land's own: royal_march.rs)
        w.levels.push([cx, cy, R_MOUND, MOUND_H]);
        w.terrain_ver += 1;
        // the citadel: the palace castle in the middle (the town hall at the top tier: a whole concentric fortress, its gate to the south) and the keep behind it
        { let p = MOUND_H; let hall = &mut w.buildings[0]; hall.tier = 3; hall.opts = 1 | (1 << 1) | (1 << 2); hall.hp = battle::max_hp(TOWN_HALL, 3); hall.pad_h = p; w.terrain_ver += 1; }   // (the hill's height, not `height_at`: that would read the hall's own old pad, at the town's height, and pin the courtyard down to it)
        w.royal_put(KEEP, cx, cy - 46.0, 0, 3, KEEP_OPTS);
        // the dry neck ditch where the hill faces the town's main (west) gate
        for k in 0..46 { let a = PI * 0.75 + k as f32 / 45.0 * PI * 0.5; w.royal_earthwork(LOWER, cx + a.cos() * 101.0, cy + a.sin() * 101.0, 9.0); }
        // the castle: outer curtain (lower, the top tier as a shield wall facing the west gate) and inner curtain, each gate between twin towers
        w.royal_ring(R_CASTLE_OUT, N_CASTLE_OUT, &[CASTLE_GATE], 4, 2, WALL_OPTS, |a| if a.cos() < -0.85 { 3 } else { 2 });
        w.royal_ring(R_CASTLE_IN, N_CASTLE_IN, &[CASTLE_GATE], 4, 3, WALL_OPTS, |_| 3);
        // ring 2: the inner town wall; ring 1: the outer wall and its moat, a drawbridge before each gate
        let inner_gates = w.royal_ring(R_INNER, N_INNER, &INNER_GATES, 4, 3, WALL_OPTS, |_| 3);
        w.royal_ring(R_OUTER, N_OUTER, &OUTER_GATES, 5, 3, WALL_OPTS, |_| 3);
        for k in 0..N_MOAT { let a = k as f32 * TAU / N_MOAT as f32; w.royal_put(MOAT, cx + a.cos() * R_MOAT, cy + a.sin() * R_MOAT, 7, 0, 0); }
        // the canal that feeds the moat from the river's bend to the north
        for k in 0..26 { let t = k as f32 / 25.0; w.royal_put(RIVER, cx + 10.0 - 10.0 * t, cy - 384.0 + (384.0 - R_MOAT - 4.0) * t, 0, 0, 0); }   // (stopping short of the river itself: the moat keeps its own level, brim-full)
        for &g in &OUTER_GATES { let (ux, uy) = (g.cos(), g.sin()); w.royal_put(DRAWBRIDGE, cx + ux * R_MOAT, cy + uy * R_MOAT, facing(ux, uy), 0, 3); }
        // the royal town
        w.royal_town(&inner_gates);
        // the royal bridge over the river on the king's road, and its bridge-head fort (a gate between two towers in a short wall across the road)
        let m = terrain::march(seed);
        let d = m.deck;
        let (bx, by, l) = ((d[0] + d[2]) / 2.0, (d[1] + d[3]) / 2.0, (d[2] - d[0]).hypot(d[3] - d[1]));
        let deg = (((d[3] - d[1]).atan2(d[2] - d[0]).to_degrees().round() as i32) % 360 + 360) % 360;
        let (ux, uy) = ((deg as f32).to_radians().cos(), (deg as f32).to_radians().sin());
        let (ha, hb) = (w.height_at(bx - ux * l / 2.0, by - uy * l / 2.0), w.height_at(bx + ux * l / 2.0, by + uy * l / 2.0));
        w.buildings.push(Building { kind: BRIDGE, tier: 3, x: bx, y: by, rot: facing(ux, uy), pad_h: (ha + hb) / 2.0, progress: 0, status: 4, aux: deg + 360 * ((l * 10.0).round() as i32), staff: 0, residents: 0, hp: battle::max_hp(BRIDGE, 3), burning: 0.0, garrison: 0, born: 0, opts: 3, fert: FERT_MAX, mode: 0, target: -1, beff: 100 });
        let (fx, fy) = (d[2] + 12.0, d[3]);
        w.royal_put(GATE, fx, fy, facing(ux, uy), 3, GATE_OPTS);
        for s in [-1.0f32, 1.0] {
            for k in 1..=3 { w.royal_put(WALL, fx - uy * s * 7.0 * k as f32, fy + ux * s * 7.0 * k as f32, 0, 3, WALL_OPTS); }
            w.royal_put(TOWER, fx - uy * s * 25.0, fy + ux * s * 25.0, 0, 3, TOWER_OPTS);
            w.royal_put(TOWER, d[0] - 6.0 - uy * s * 7.0, d[1] + ux * s * 7.0, 0, 2, TOWER_OPTS);
        }
        // the land bridge is held too: two walls across it from shore to shore, each with a gatehouse on the king's road and towers, so an army must pass a gate
        for at in BRIDGE_LINES { w.royal_barrier(&m, at); }
        // the king's road: from where it leaves the old land, over the bridge, to the drawbridge before the west gate; then on through the town to the castle
        let mut road = m.road.clone();
        road.pop();
        road.push((cx - R_MOAT - 12.0, cy));
        w.royal_road(&road, 3);
        w.royal_road(&[(cx - R_OUTER + 6.0, cy), (cx - R_INNER - 10.0, cy), (inner_gates[0].0 - 6.0, inner_gates[0].1)], 3);
        w.defer_roads = false;
        w.after_change();
        w.stock = [5000; N_RES];
        w.population = 4000;
        w
    }

    /// The town between the castle and the inner wall: streets from each inner gate to the ring street round the castle hill, and the ramp up to the castle gate; on the
    /// squares by the gates a market and a barracks; the cathedral on its square in the south; storehouses, wells, a courthouse and a hospital; houses in rings in between.
    fn royal_town(&mut self, gates: &[(f32, f32)]) {
        let (cx, cy) = terrain::ROYAL_CITY;
        let at = |a: f32, r: f32| (cx + a.cos() * r, cy + a.sin() * r);
        let mut taken: Vec<(f32, f32, f32)> = vec![];
        let mut special = |w: &mut World, kind: u8, a: f32, r: f32, tier: u8, opts: u16| {
            let (x, y) = at(a, r); let i = w.royal_put(kind, x, y, facing(cx - x, cy - y), tier, opts);
            taken.push((x, y, footprint(kind, w.buildings[i].tier)));
        };
        for (k, &(gx, gy)) in gates.iter().enumerate() {
            let a = (gy - cy).atan2(gx - cx);
            special(self, MARKET, a + 0.13, R_INNER - 28.0, 3, 7);
            special(self, BARRACKS, a - 0.14, R_INNER - 30.0, 3, 7);
            special(self, WELL, a + 0.05, R_INNER - 46.0, 1, 3);
            special(self, if k == 0 { COURTHOUSE } else { STOREHOUSE }, a - 0.11, 150.0, 3, 3);
        }
        // the cathedral and its square, south of the castle, where the castle's ramp comes down
        special(self, CHAPEL, PI / 2.0 + 0.32, 150.0, 3, 15);
        special(self, PLAZA, PI / 2.0, 132.0, 0, 15);
        special(self, CHAPEL, -PI / 2.0 + 0.4, 170.0, 2, 7);
        special(self, HOSPITAL, -PI / 2.0 - 0.3, 168.0, 3, 3);
        special(self, BARRACKS, -PI / 2.0, 135.0, 3, 7);
        special(self, MARKET, PI * 0.82, 142.0, 3, 7);
        // the streets: from each gate in to the ring street, the ring street, and the ramp up to the castle gate (the road grades the slope)
        let mut lines: Vec<((f32, f32), (f32, f32))> = vec![];
        for &(gx, gy) in gates { let a = (gy - cy).atan2(gx - cx); lines.push(((gx - a.cos() * 6.0, gy - a.sin() * 6.0), at(a, 114.0))); }
        let ring: Vec<(f32, f32)> = (0..=48).map(|k| at(k as f32 * TAU / 48.0, 114.0)).collect();
        for w in ring.windows(2) { lines.push((w[0], w[1])); }
        lines.push((at(CASTLE_GATE, 114.0), at(CASTLE_GATE, R_CASTLE_OUT + 6.0)));
        // houses on rings, clear of the streets and the larger buildings
        let street_d = |x: f32, y: f32| lines.iter().map(|&(a, b)| { let (dx, dy) = (b.0 - a.0, b.1 - a.1); let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0); (x - a.0 - dx * t).hypot(y - a.1 - dy * t) }).fold(f32::MAX, f32::min);
        for (ri, r) in [128.0f32, 141.0, 158.0, 171.0, 188.0].into_iter().enumerate() {
            let n = (TAU * r / 11.5) as usize;
            for k in 0..n {
                let a = (k as f32 + 0.5 * (ri % 2) as f32) * TAU / n as f32; let (x, y) = at(a, r);
                if street_d(x, y) < 8.0 || taken.iter().any(|&(tx, ty, tr)| (tx - x).hypot(ty - y) < tr + 6.5) { continue; }
                let i = self.royal_put(HOUSE, x, y, facing(cx - x, cy - y), 3, if (k + ri) % 3 == 0 { 0b0101_0011 } else { 0b0100_0001 });
                taken.push((x, y, footprint(HOUSE, self.buildings[i].tier)));
            }
        }
        for &(a, b) in &lines { self.royal_road(&[a, b], 3); }
    }
}

#[wasm_bindgen]
impl World {
    /// The Crown's royal city for this seed (docs/FEUDAL-PLAN.md 3.4.7): a world of its own, laid out by the rules alone, the same on every page.
    pub fn new_royal_city(seed: u64) -> World { World::royal_city(seed) }
    /// The king's road of this seed (from where it leaves the old land to the royal city's west gate), as [x, y, ...], and the royal bridge's deck as the last four numbers.
    pub fn royal_road_flat(seed: u64) -> Vec<f32> { let m = terrain::march(seed); m.road.iter().flat_map(|p| [p.0, p.1]).chain(m.deck).collect() }
}
