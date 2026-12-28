//! The fortress of the free companies (docs/MERCENARIES.md): a `World` of its own, like the other great places, laid out here from the seed alone and never building after that.
//!
//! It stands on a hill of the old land, in none of the villages' way: a castle with five sides and five great towers, one for each captain, and in front of each tower the yard of his company.
//! In the middle rises the keep, and from the gate a road goes down the hill, past the houses of those who live off soldiers. Towers, walls, gatehouse, keep and yards are drawn by the game
//! itself (native `mercenary_fort.rs`).
//!
//! The ground stays as the old land has it, but for the hilltop, which is cut level, and the way up to it.
use super::*;
use crate::royal::facing;
use crate::world_math::{cos, hypot, sin};
use std::f32::consts::{FRAC_PI_4, PI, TAU};
use std::rc::Rc;

/// How far the level hilltop reaches, how far from the middle the five towers stand and their size, and how far out the walls between them run.
pub const FORT_FLOOR: f32 = 54.0;
pub const FORT_TOWERS: f32 = 42.0;
pub const FORT_TOWER: f32 = 6.6;
pub const FORT_WALLS: f32 = 33.98;   // (42 cos 36°)
/// How far out the way up begins, and there the ground on which the houses stand: how far out its middle lies, and how far it reaches.
pub const FORT_ROAD: f32 = 106.0;
pub const FORT_FOOT: f32 = 122.0;
pub const FORT_HOUSES: f32 = 20.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Fort {
    pub at: (f32, f32),
    /// How high the hilltop lies.
    pub floor: f32,
    /// Which way one goes out of the gate (an angle from the middle). The gate is in the middle of one wall.
    pub gate: f32,
    /// The road from the gate down the hill: x, y and height.
    pub road: Vec<(f32, f32, f32)>,
    /// Where it ends, among the houses.
    pub foot: (f32, f32),
}
impl Fort {
    /// The angle at which the tower of captain `k` stands.
    pub fn tower(&self, k: usize) -> f32 { self.gate + (k as f32 + 0.5) * TAU / 5.0 }
    /// The angle of the middle of wall `k` (0: the one with the gate).
    pub fn wall(&self, k: usize) -> f32 { self.gate + k as f32 * TAU / 5.0 }
}

/// The fortress of `seed`, worked out once.
pub fn mercenary_fort(seed: u64) -> Rc<Fort> {
    thread_local! { static FORTS: std::cell::RefCell<Vec<(u64, Rc<Fort>)>> = const { std::cell::RefCell::new(Vec::new()) }; }
    FORTS.with(|c| {
        if let Some((_, f)) = c.borrow().iter().find(|(s, _)| *s == seed) { return f.clone(); }
        let f = Rc::new(survey(seed));
        let mut b = c.borrow_mut(); if b.len() > 8 { b.remove(0); } b.push((seed, f.clone()));
        f
    })
}

/// The rocks with ore that stood on its hilltop, on its road and where its houses stand are gone, in the world of everybody on this map.
/// (Ore lies so thickly that hardly a hill is free of it.) `used`: somebody works there, in a village older than the fortress.
pub(crate) fn clear_rocks(seed: u64, deposits: &mut [terrain::Deposit], used: impl Fn(usize) -> bool) {
    let f = mercenary_fort(seed);
    let on = |x: f32, y: f32| hypot(x - f.at.0, y - f.at.1) < FORT_FLOOR + 4.0 || hypot(x - f.foot.0, y - f.foot.1) < FORT_HOUSES + 4.0 || f.road.iter().any(|p| hypot(x - p.0, y - p.1) < 9.0);
    for (i, d) in deposits.iter_mut().enumerate() {
        if d.max > 0 && on(d.x, d.y) && !used(i) { d.rem = 0; d.max = 0; d.asleep = false; }
    }
}

/// A hill to build on: how good it is (less is better), and how high its top will be cut.
struct Hill { cost: f32, floor: f32, x: f32, y: f32 }

fn survey(seed: u64) -> Fort {
    let s = terrain::sites(seed);
    let (wild, shafts, ores, tunnels) = (terrain::neutrals(seed), terrain::mineshafts(seed), terrain::deposits(seed), terrain::tunnels(seed));
    let (den, fields, quay) = (crate::thieves_den(seed).at, crate::fair::fairgrounds(seed), terrain::harbour(seed).quay);
    let height = |x: f32, y: f32| terrain::base_height_s(seed, &s, x, y);
    let free = |x: f32, y: f32, room: f32| {
        let near = |px: f32, py: f32, r: f32| hypot(px - x, py - y) < r * room;
        !(s.iter().any(|v| near(v.0, v.1, 215.0)) || near(den.0, den.1, 220.0) || near(quay.0, quay.1, 280.0) || fields.iter().any(|f| near(f.0, f.1, 150.0))
            || wild.iter().chain(&shafts).any(|p| near(p.1, p.2, 92.0)) || tunnels.iter().any(|t| near(t[0], t[1], 76.0) || near(t[2], t[3], 76.0)))
    };
    // lowest, highest and mean height round a place
    let ring = |x: f32, y: f32, r: f32, n: usize| {
        let (mut low, mut high, mut sum) = (f32::INFINITY, f32::NEG_INFINITY, 0.0);
        for k in 0..n { let a = k as f32 * TAU / n as f32; let h = height(x + cos(a) * r, y + sin(a) * r); low = low.min(h); high = high.max(h); sum += h; }
        (low, high, sum / n as f32)
    };
    let look = |x: f32, y: f32, dry: f32| -> Option<Hill> {
        let mid = height(x, y); if mid < 6.0 { return None; }
        let outer = ring(x, y, 50.0, 18); if outer.0 < dry { return None; }
        let (inner, wide) = (ring(x, y, 26.0, 12), ring(x, y, 80.0, 24)); if wide.0 < dry * 0.4 { return None; }
        let floor = (mid + 2.0 * inner.2 + 3.0 * outer.2) / 6.0;
        let ore = ores.iter().filter(|d| hypot(d.x - x, d.y - y) < FORT_FLOOR).count() as f32;   // (they are cleared away, but ore is worth something)
        // high, above what lies round it, and not too uneven to be cut level
        let cost = 0.6 * (outer.1 - outer.0).max(inner.1 - inner.0) + 0.5 * (wide.1 - floor).max(0.0) + 0.3 * (floor - outer.0) - 0.9 * floor.min(36.0) + 1.3 * (24.0 - floor).max(0.0)
            - (0.8 * (floor - wide.2)).min(10.0) + 0.8 * ore + 0.004 * hypot(x, y);
        Some(Hill { cost, floor, x, y })
    };
    let mut hills: Vec<Hill> = vec![];
    for (room, dry) in [(1.0f32, 5.0f32), (0.85, 2.0), (0.6, 0.6)] {
        for j in -42..=42 { for i in -42..=42 {
            let (x, y) = (i as f32 * 24.0, j as f32 * 24.0);
            if free(x, y, room) { hills.extend(look(x, y, dry)); }
        } }
        if hills.is_empty() { continue; }
        // the best of them are looked at closely
        hills.sort_by(|a, b| a.cost.total_cmp(&b.cost)); hills.truncate(12);
        let close: Vec<(f32, f32)> = hills.iter().flat_map(|h| (0..8).map(move |k| { let a = k as f32 * FRAC_PI_4; ((h.x + cos(a) * 11.0).round(), (h.y + sin(a) * 11.0).round()) })).collect();
        hills.extend(close.into_iter().filter(|&(x, y)| free(x, y, room)).filter_map(|(x, y)| look(x, y, dry)));
        break;
    }
    // the way up goes where the ground falls most evenly, and not too steeply
    let way = |h: &Hill| (0..40).filter_map(|k| {
        let a = k as f32 * TAU / 40.0; let at = |r: f32| height(h.x + cos(a) * r, h.y + sin(a) * r);
        let foot = ring(h.x + cos(a) * FORT_FOOT, h.y + sin(a) * FORT_FOOT, 17.0, 12); if foot.0 < 1.6 { return None; }
        let end = foot.2;
        let line = |r: f32| h.floor + (end - h.floor) * (r - FORT_FLOOR) / (FORT_ROAD - FORT_FLOOR);
        let off = (1..9).map(|n| { let r = FORT_FLOOR + n as f32 * (FORT_ROAD - FORT_FLOOR) / 9.0; (at(r) - line(r)).abs() }).fold(0.0f32, f32::max);
        let steep = (h.floor - end).abs() / (FORT_ROAD - FORT_FLOOR);
        Some((off + 100.0 * (steep - 0.26).max(0.0) + 0.6 * (foot.1 - foot.0), a, end))
    }).min_by(|a, b| a.0.total_cmp(&b.0));
    let best = hills.iter().filter_map(|h| way(h).map(|w| (h.cost + 0.8 * w.0, h, w))).min_by(|a, b| a.0.total_cmp(&b.0));
    let (x, y, floor, gate, end) = best.map_or((0.0, -640.0, 20.0, 0.0, 12.0), |(_, h, w)| (h.x, h.y, h.floor, w.1, w.2));
    let floor = (floor * 4.0).round() / 4.0;
    let mut road: Vec<(f32, f32, f32)> = (0..=30).map(|k| {
        let r = FORT_WALLS + k as f32 * (FORT_ROAD - FORT_WALLS) / 30.0;
        // level on the hilltop, then evenly down, and bending a little
        let t = ((r - FORT_FLOOR + 4.0) / (FORT_ROAD - FORT_FLOOR + 4.0)).max(0.0); let a = gate + 0.05 * sin(t * PI * 2.0);
        (x + cos(a) * r, y + sin(a) * r, floor + (end - floor) * t)
    }).collect();
    let foot = (x + cos(gate) * FORT_FOOT, y + sin(gate) * FORT_FOOT);
    road.push((foot.0, foot.1, end));
    Fort { at: (x, y), floor, gate, road, foot }
}

impl World {
    /// The fortress of the free companies for this seed.
    pub fn mercenary_fort(seed: u64) -> World {
        let fort = mercenary_fort(seed);
        let (cx, cy) = fort.at;
        let at = |a: f32, r: f32| (cx + cos(a) * r, cy + sin(a) * r);
        let mut w = World::new(seed, cx as i32, cy as i32);
        w.stock = [100_000_000; N_RES];
        w.defer_roads = true;
        // the way up, from the bottom, and the hilltop over the end of it
        w.levels.push([fort.foot.0, fort.foot.1, FORT_HOUSES, fort.road.last().unwrap().2]);
        for &(x, y, h) in fort.road.iter().rev().skip(2) { w.levels.push([x, y, 2.6, h]); }
        w.levels.push([cx, cy, FORT_FLOOR, fort.floor]);
        { let hall = &mut w.buildings[0]; hall.tier = 0; hall.opts = 0; hall.pad_h = fort.floor; }
        w.terrain_ver += 1;
        // against the four walls without a gate
        for (k, kind, tier, opts) in [(1, BARRACKS, 2u8, 0b11u16), (2, STABLE, 0, 0), (3, STOREHOUSE, 1, 0), (4, BARRACKS, 2, 0b11)] {
            let a = fort.wall(k); let half = footprint(kind, tier.min(max_tier(kind)));
            let (x, y) = at(a, FORT_WALLS - 3.2 - half);
            w.royal_put(kind, x, y, facing(-cos(a), -sin(a)), tier, opts);
        }
        { let (x, y) = at(fort.gate + 0.5, 15.5); w.royal_put(WELL, x, y, 0, 1, 0); }
        // and the houses at the foot of the hill, round their well, with their doors to it
        let line: Vec<(f32, f32)> = fort.road.iter().map(|p| (p.0, p.1)).collect();
        let (fx, fy) = fort.foot; let mut taken: Vec<(f32, f32, f32)> = vec![];
        for (n, (kind, tier)) in [(HOUSE, 1u8), (HOUSE, 2), (MARKET, 1), (HOUSE, 1), (SMOKEHOUSE, 0), (HOUSE, 2), (HOUSE, 1), (HOUSE, 1)].into_iter().enumerate() {
            let half = footprint(kind, tier.min(max_tier(kind)));
            let spot = (0..12).map(|k| { let (a, r) = (fort.gate + PI + (n as f32 + 1.0) * TAU / 9.0, 10.0 + half * 0.6 + k as f32); (fx + cos(a) * r, fy + sin(a) * r, a) })
                .find(|&(x, y, _)| taken.iter().all(|t| hypot(t.0 - x, t.1 - y) > t.2 + half + 0.8) && terrain::royal_march::poly_dist(&line, x, y) > half + 2.8);
            let Some((x, y, a)) = spot else { continue };
            w.royal_put(kind, x, y, facing(-cos(a), -sin(a)), tier, [0, 0b100, 0b1][n % 3]);
            taken.push((x, y, half));
        }
        { let a = fort.gate + 1.9; w.royal_put(WELL, fx + cos(a) * 5.0, fy + sin(a) * 5.0, 0, 1, 0); }
        w.royal_road(&line, 1);
        // no tree grows where somebody could creep up to the walls, nor on the road
        w.felled.push([cx, cy, FORT_FLOOR + 14.0]);
        w.felled.extend(fort.road.iter().map(|p| [p.0, p.1, 6.0]));
        w.map_ver += 1;
        // trodden ground within the walls
        w.paints = vec![[cx, cy, 30.0, 0.0, 0.0, 3.0], [fx, fy, 9.0, 0.0, 0.0, 3.0]];
        w.paint_ver += 1;
        w.defer_roads = false;
        w.after_change();
        w.stock = [500; N_RES];
        w.population = 120;
        w
    }

    /// Whether this is the fortress of the free companies (its hall is the keep).
    pub fn is_mercenary_fort(&self) -> bool { let f = mercenary_fort(self.seed); (self.ox, self.oy) == (f.at.0 as i32, f.at.1 as i32) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEEDS: [u64; 12] = [1337, 1084, 1, 7, 42, 24_718_116_680_949, 99, 2024, 11, 123_456_789, 5, 77_777];

    #[test]
    fn it_stands_on_a_hill_out_of_everybodys_way() {
        for seed in SEEDS {
            let began = std::time::Instant::now();
            let f = survey(seed); let (x, y) = f.at; let s = terrain::sites(seed);
            let took = began.elapsed().as_millis();
            let far = |p: (f32, f32)| hypot(p.0 - x, p.1 - y);
            let round: f32 = (0..32).map(|k| { let a = k as f32 * TAU / 32.0; terrain::base_height_s(seed, &s, x + cos(a) * 90.0, y + sin(a) * 90.0) }).sum::<f32>() / 32.0;
            let steep = (f.floor - f.road.last().unwrap().2) / (FORT_ROAD - FORT_FLOOR);
            eprintln!("seed {seed}: fortress at {x}, {y}, floor {} over {round:.1} round it, gate {:.2}, road falls {steep:.2}, {:.0} from the nearest village, {took} ms", f.floor, f.gate, s.iter().map(|&v| far(v)).fold(f32::INFINITY, f32::min));
            assert!(f.floor > 14.0 && f.floor > round, "seed {seed}: no hill");
            assert!(steep.abs() < 0.5, "seed {seed}: the road is too steep");
            assert!(s.iter().all(|&v| far(v) >= 215.0 * 0.85) && far(terrain::ROYAL_CITY) > 500.0 && far(terrain::harbour(seed).quay) > 200.0 && far(crate::thieves_den(seed).at) > 180.0, "seed {seed}");
            assert!(terrain::sites(seed).iter().all(|v| hypot(v.0 - f.foot.0, v.1 - f.foot.1) > 160.0), "seed {seed}: its houses stand by a village");
            assert!(crate::fair::fairgrounds(seed).iter().all(|&g| far(g) > 125.0), "seed {seed}: on a fairground");
        }
    }

    #[test]
    fn the_fortress_is_whole_and_the_same_for_everybody() {
        for seed in SEEDS {
            let w = World::mercenary_fort(seed); let f = mercenary_fort(seed); let (cx, cy) = f.at;
            assert!(w.is_mercenary_fort() && !World::new(seed, 0, 0).is_mercenary_fort());
            for w in [&w, &World::new(seed, 0, 0)] { assert!(w.deposits.iter().all(|d| d.max == 0 || hypot(d.x - cx, d.y - cy) > FORT_FLOOR), "seed {seed}: ore in its walls"); }
            let count = |kind: u8| w.buildings.iter().filter(|b| b.kind == kind).count();
            eprintln!("seed {seed}: {} houses, {} markets, {} roads", count(HOUSE), count(MARKET), count(ROAD));
            assert!(count(HOUSE) >= 5 && count(ROAD) >= 8, "seed {seed}");
            for (kind, n) in [(MARKET, 1), (WELL, 2), (BARRACKS, 2), (STABLE, 1), (STOREHOUSE, 1)] { assert_eq!(count(kind), n, "seed {seed}: {}", DEFS[kind as usize].name); }
            // the hilltop is level, also where the towers stand
            for k in 0..60 { let a = k as f32 * TAU / 60.0; for r in [12.0, 30.0, 48.0, 53.0] {
                let h = w.height_at(cx + cos(a) * r, cy + sin(a) * r); assert!((h - f.floor).abs() < 0.7, "seed {seed}: {h} and not {} at {r}", f.floor);
            } }
            // and one can walk up to it
            for p in f.road.windows(2) {
                let (a, b) = (w.height_at(p[0].0, p[0].1), w.height_at(p[1].0, p[1].1));
                assert!((a - b).abs() < 0.8 * hypot(p[1].0 - p[0].0, p[1].1 - p[0].1) && b > 0.6, "seed {seed}: from {a} to {b}");
            }
            // nothing stands in the walls, the towers or the gate
            for b in w.buildings.iter().filter(|b| b.kind != ROAD && b.kind != TOWN_HALL) {
                let r = hypot(b.x - cx, b.y - cy);
                assert!(r > FORT_FLOOR || (0..5).all(|k| { let a = f.wall(k); cos(a) * (b.x - cx) + sin(a) * (b.y - cy) + b.foot() < FORT_WALLS - 1.6 }), "seed {seed}: {}", DEFS[b.kind as usize].name);
                assert!((0..5).all(|k| hypot(cx + cos(f.tower(k)) * FORT_TOWERS - b.x, cy + sin(f.tower(k)) * FORT_TOWERS - b.y) > FORT_TOWER + b.foot()));
            }
            assert_eq!(w.buildings_flat(), World::mercenary_fort(seed).buildings_flat());
        }
    }
}
