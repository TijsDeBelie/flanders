//! The den of the thieves' guild (docs/THIEVES.md): a `World` of its own, like the other great places, laid out here from the seed alone and never building after that.
//!
//! It hides at the north or the south edge of the old land, far from every village, from the harbour in the west and from the royal city in the east: the stump of a great round tower that nobody
//! remembers the lord of, with galleries, ladders and huts hung all round it, inside what is left of its ring wall. Round it lie crooked huts, a market that sells what fell off a cart, two
//! lookouts and a fence of spiked logs. The tower, the ring wall and the bridges between them are drawn by the game itself (native `thieves_den.rs`).
//!
//! The ground stays as the old land has it, but for the level floor that this world lays under the den itself.
use super::*;
use crate::royal::facing;
use crate::world_math::{cos, hypot, sin};
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

/// How far the level floor of the den reaches, and the ring wall and the fence round it.
pub const DEN_FLOOR: f32 = 62.0;
pub const DEN_RING: f32 = 29.0;
pub const DEN_FENCE: f32 = 54.0;
/// Where the way in goes through the ring wall and the fence: on the side of the old land's middle. (An angle from the den.)
#[derive(Clone, Debug, PartialEq)]
pub struct Den {
    pub at: (f32, f32),
    pub gate: f32,
    /// How high its floor lies.
    pub floor: f32,
    /// The path that leads away from it and gets lost.
    pub path: Vec<(f32, f32)>,
}

thread_local! { static DENS: std::cell::RefCell<Vec<(u64, Rc<Den>)>> = const { std::cell::RefCell::new(Vec::new()) }; }

/// The den of `seed`, worked out once.
pub fn thieves_den(seed: u64) -> Rc<Den> {
    DENS.with(|c| {
        if let Some((_, d)) = c.borrow().iter().find(|(s, _)| *s == seed) { return d.clone(); }
        let d = Rc::new(den_uncached(seed));
        let mut b = c.borrow_mut(); if b.len() > 8 { b.remove(0); } b.push((seed, d.clone()));
        d
    })
}

fn den_uncached(seed: u64) -> Den {
    let s = terrain::sites(seed);
    let (wild, shafts, ores) = (terrain::neutrals(seed), terrain::mineshafts(seed), terrain::deposits(seed));
    let height = |x: f32, y: f32| terrain::base_height_s(seed, &s, x, y);
    // dry and even ground near the edge, as far from everybody as there is; when there is none, less even ground will do
    let mut found: Vec<(f32, f32, f32, f32)> = vec![];
    for (steep, wet) in [(9.0f32, 2.0f32), (16.0, 1.4), (40.0, 0.4)] {
        for side in [-1.0f32, 1.0] { for j in 0..9 { for i in 0..34 {
            let (x, y) = (-560.0 + i as f32 * 44.0, side * (740.0 + j as f32 * 40.0));
            if s.iter().any(|v| hypot(v.0 - x, v.1 - y) < 230.0) || wild.iter().chain(&shafts).any(|p| hypot(p.1 - x, p.2 - y) < DEN_FLOOR + 36.0) { continue; }
            let (mut low, mut high, mut sum) = (f32::INFINITY, f32::NEG_INFINITY, 0.0);
            for k in 0..49 {
                let (a, r) = ((k % 16) as f32 * TAU / 16.0, if k == 48 { 0.0 } else { (k / 16 + 1) as f32 * 22.0 });
                let h = height(x + cos(a) * r, y + sin(a) * r);
                low = low.min(h); high = high.max(h); sum += h;
                if low < wet { break; }
            }
            if low < wet || high - low > steep || (0..8).any(|k| { let a = k as f32 * TAU / 8.0; terrain::river_surface_at(seed, &s, x + cos(a) * 40.0, y + sin(a) * 40.0) > 0.0 }) { continue; }
            let ore = ores.iter().filter(|d| hypot(d.x - x, d.y - y) < DEN_FLOOR + 6.0).count() as f32;
            let cost = (high - low) * 1.4 + ore * 3.0 + (sum / 49.0 - 14.0).max(0.0) * 0.7 - (y.abs() - 740.0) * 0.012 + (x - 150.0).abs() * 0.006;
            found.push((cost, x, y, sum / 49.0));
        } } }
        // (a brook is narrow: the good ones are looked at once more, closely)
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut kept = 0;
        found.retain(|f| {
            let dry = kept < 10 && (0..12 * 36).all(|k| { let (a, r) = ((k % 36) as f32 * TAU / 36.0, (k / 36 + 1) as f32 * 6.0); height(f.1 + cos(a) * r, f.2 + sin(a) * r) > wet * 0.7 });
            kept += dry as i32; dry
        });
        if !found.is_empty() { break; }
    }
    // the deeper in the woods the better
    let best = found.iter().min_by(|a, b| { let c = |f: &(f32, f32, f32, f32)| f.0 - 7.0 * terrain::forest_near(seed, f.1, f.2, 80.0); c(a).total_cmp(&c(b)) }).copied();
    let (_, x, y, mean) = best.unwrap_or((0.0, 150.0, 760.0, 4.0));
    let (x, y) = (x.round(), y.round());
    let floor = mean.max(2.4);
    // the way in, on the side where the land is
    let gate = crate::world_math::atan2(-y, 100.0 - x);
    let path = (0..=7).map(|k| {
        let r = DEN_RING - 6.0 + k as f32 * 13.0; let a = gate + 0.16 * sin(k as f32 * 0.9);
        (x + cos(a) * r, y + sin(a) * r)
    }).collect();
    Den { at: (x, y), gate, floor, path }
}

impl World {
    /// The den of the thieves' guild for this seed.
    pub fn thieves_den(seed: u64) -> World {
        let den = thieves_den(seed);
        let (cx, cy) = den.at;
        let at = |a: f32, r: f32| (cx + cos(a) * r, cy + sin(a) * r);
        let mut w = World::new(seed, cx as i32, cy as i32);
        w.stock = [100_000_000; N_RES];
        w.defer_roads = true;
        w.levels.push([cx, cy, DEN_FLOOR, den.floor]);
        { let hall = &mut w.buildings[0]; hall.tier = 0; hall.opts = 0; hall.pad_h = den.floor; }
        w.terrain_ver += 1;
        // what stands where: how far round from the gate, how far out, and which way it looks (1: to the tower)
        let mut taken: Vec<(f32, f32, f32)> = vec![(cx, cy, 13.5)];
        let trail = |x: f32, y: f32| terrain::royal_march::poly_dist(&den.path, x, y);
        let mut put = |w: &mut World, kind: u8, a: f32, r: f32, inward: bool, tier: u8, opts: u16| -> bool {
            let (x, y) = at(den.gate + a, r); let half = footprint(kind, tier.min(max_tier(kind)));
            // (nothing in the ring wall, nor on the way in)
            if (r - DEN_RING).abs() < half + 1.8 || trail(x, y) < half + 2.4 || taken.iter().any(|&(tx, ty, tr)| hypot(tx - x, ty - y) < tr + half + 0.5) { return false; }
            let (dx, dy) = if inward { (cx - x, cy - y) } else { (x - cx, y - cy) };
            w.royal_put(kind, x, y, facing(dx, dy), tier, opts);
            taken.push((x, y, half)); true
        };
        for (kind, a, r, inward, tier, opts) in [
            (MARKET, 0.42, 40.5, true, 0, 0b10u16), (MARKET, -0.44, 40.5, true, 0, 0b10), (WELL, 0.9, 20.0, true, 0, 0), (STABLE, 1.15, 41.0, true, 0, 0), (SMOKEHOUSE, -1.1, 40.0, true, 0, 0),
            (STOREHOUSE, 2.0, 41.0, true, 0, 0), (GRAVEYARD, PI, 43.0, true, 0, 0), (TOWER, 0.34, DEN_FENCE - 4.2, false, 0, 0), (TOWER, -0.34, DEN_FENCE - 4.2, false, 0, 0),
        ] { put(&mut w, kind, a, r, inward, tier, opts); }
        let roll = |k: usize, what: u32| { let mut h = (k as u32 * 104_729).wrapping_add(what.wrapping_mul(1_299_709)) ^ seed as u32; h ^= h >> 13; h = h.wrapping_mul(0x5bd1_e995); (h ^ (h >> 15)) % 100 };
        // huts wherever there is room, no two in line
        for k in 0..90 {
            let a = k as f32 * 2.399_963; let r = if k % 3 == 0 { 19.5 + roll(k, 1) as f32 * 0.035 } else { 36.0 + roll(k, 2) as f32 * 0.13 };
            put(&mut w, HOUSE, a, r, roll(k, 3) < 70, if roll(k, 4) < 22 { 1 } else { 0 }, [0, 0b100, 0b1, 0b100][roll(k, 5) as usize % 4]);
        }
        // the fence of spiked logs, with gaps where it fell over
        let n = (TAU * DEN_FENCE / 3.4) as usize;
        for k in 0..n {
            let a = k as f32 * TAU / n as f32; let (x, y) = at(den.gate + a, DEN_FENCE);
            if trail(x, y) < 5.0 || roll(k / 3, 6) < 16 { continue; }
            w.royal_put(FENCE, x, y, facing(-sin(den.gate + a), cos(den.gate + a)), 0, 0);
        }
        w.royal_road(&den.path, 0);
        // trodden mud
        w.paints = vec![[cx, cy, 24.0, 0.0, 0.0, 3.0], { let (x, y) = at(den.gate, 38.0); [x, y, 13.0, 0.0, 0.0, 3.0] }];
        w.paint_ver += 1;
        w.defer_roads = false;
        w.after_change();
        w.stock = [500; N_RES];
        w.population = 80;
        w
    }

    /// Whether this is the den (its hall is the tower).
    /// Its hall is no hall but something greater, which the game draws by itself: the cathedral, the harbour's toll house, the thieves' tower or the keep of the free companies.
    pub fn is_great_place(&self) -> bool { self.is_holy_city() || self.is_harbour_city() || self.is_thieves_den() || self.is_mercenary_fort() }
    pub fn is_thieves_den(&self) -> bool { let d = thieves_den(self.seed); (self.ox, self.oy) == (d.at.0 as i32, d.at.1 as i32) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEEDS: [u64; 10] = [1337, 1084, 1, 7, 42, 24_718_116_680_949, 99, 2024, 11, 123_456_789];

    #[test]
    fn it_hides_at_the_edge_far_from_everybody() {
        for seed in SEEDS {
            let d = thieves_den(seed); let (x, y) = d.at; let s = terrain::sites(seed);
            let far = |p: (f32, f32)| hypot(p.0 - x, p.1 - y);
            eprintln!("seed {seed}: den at {x}, {y}, floor {}, woods {:.2}, {:.0} from the nearest village", d.floor, terrain::forest_near(seed, x, y, 80.0), s.iter().map(|&v| far(v)).fold(f32::INFINITY, f32::min));
            assert!(y.abs() >= 740.0 && y.abs() < terrain::HALF - 60.0 && x.abs() < terrain::HALF - 60.0, "seed {seed}: {x}, {y}");
            assert!(s.iter().all(|&v| far(v) >= 230.0) && far(terrain::ROYAL_CITY) > 900.0 && far(terrain::holy_isle::HOLY_ISLE) > 900.0 && far(terrain::harbour(seed).quay) > 420.0, "seed {seed}");
            // dry ground, and not an island: one walks from the gate towards the middle of the land
            for k in 0..16 { let a = k as f32 * TAU / 16.0; assert!(terrain::base_height_s(seed, &s, x + cos(a) * 50.0, y + sin(a) * 50.0) > 0.4, "seed {seed}: wet at {k}"); }
        }
    }

    #[test]
    fn the_den_is_whole_and_the_same_for_everybody() {
        for seed in [1337u64, 24_718_116_680_949, 7, 42] {
            let w = World::thieves_den(seed); let d = thieves_den(seed);
            assert!(w.is_thieves_den() && !World::new(seed, 0, 0).is_thieves_den());
            let count = |kind: u8| w.buildings.iter().filter(|b| b.kind == kind).count();
            eprintln!("seed {seed}: {} huts, {} fences, {} roads, {} markets, {} lookouts", count(HOUSE), count(FENCE), count(ROAD), count(MARKET), count(TOWER));
            assert!((14..50).contains(&count(HOUSE)) && count(FENCE) > 50 && count(ROAD) >= 6, "seed {seed}");
            for (kind, n) in [(MARKET, 2), (WELL, 1), (STABLE, 1), (STOREHOUSE, 1), (GRAVEYARD, 1), (TOWER, 2)] { assert_eq!(count(kind), n, "seed {seed}: {}", DEFS[kind as usize].name); }
            // all of it on its level floor, and nothing in the way of the ring wall
            for b in w.buildings.iter().filter(|b| !matches!(b.kind, ROAD | FENCE)) {
                let r = hypot(b.x - d.at.0, b.y - d.at.1);
                assert!((w.height_at(b.x, b.y) - d.floor).abs() < 0.6, "seed {seed}: {} at {} and not {}", DEFS[b.kind as usize].name, w.height_at(b.x, b.y), d.floor);
                assert!(b.kind == TOWN_HALL || (r - DEN_RING).abs() > b.foot() + 1.0);
            }
            assert_eq!(w.buildings_flat(), World::thieves_den(seed).buildings_flat());
        }
    }
}
