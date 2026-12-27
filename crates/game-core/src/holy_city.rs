//! The city of the Church on the Holy Isle (docs/RELIGION.md): a `World` of its own, like the royal city (royal.rs), laid out here from the seed alone and never building after that.
//!
//! From the sea upwards: the **town wall** with the gate at the end of the causeway; the **harbour town** along its ring street; a ramp to the **middle street** with its workshops and inns; a ramp
//! to the **upper street** where the canons live, with the library, the hospital and two parish chapels; and from there the great stair to the platform with the **cathedral**. The cathedral, its
//! stair and the bastion that carries them are one building, drawn by the game itself (native `cathedral.rs`) in place of the town hall of this world.
use super::*;
use crate::royal::{facing, GATE_OPTS, HOUSE_LOOKS, TOWER_OPTS};
use crate::world_math::{atan2, cos, hypot, sin};
use std::f32::consts::{PI, TAU};
use terrain::holy_isle::{HOLY_ISLE, STAIR, TERRACES};

/// The town wall: its distance from the middle and its pieces.
pub const R_WALL: f32 = 147.0;
const N_WALL: usize = 132;
/// The ring streets of the harbour town, the middle and the upper terrace.
const STREETS: [f32; 3] = [131.5, 102.0, 71.6];
/// The ramps: from which street, and from which angle to which (the pilgrims walk once round the rock on their way up).
pub const RAMPS: [(usize, f32, f32); 2] = [(0, 0.55, 1.15), (1, 3.0, 3.75)];
/// The rows of houses: how far from the middle, which terrace they stand on, and whether they look away from the middle.
const ROWS: [(f32, usize, bool); 6] = [(139.3, 3, false), (123.8, 3, true), (109.7, 2, false), (94.4, 2, true), (79.4, 1, false), (63.9, 1, true)];

impl World {
    /// The city of the Church for this seed.
    pub fn holy_city(seed: u64) -> World {
        let (cx, cy) = HOLY_ISLE;
        let at = |a: f32, r: f32| (cx + cos(a) * r, cy + sin(a) * r);
        let mut w = World::new(seed, cx as i32, cy as i32);
        w.stock = [100_000_000; N_RES];
        w.defer_roads = true;
        { let hall = &mut w.buildings[0]; hall.tier = 3; hall.opts = 0; hall.hp = battle::max_hp(TOWN_HALL, 3); hall.pad_h = TERRACES[0].1; }
        w.terrain_ver += 1;
        // the town wall, a tower every six pieces and two beside the gate
        for k in 0..N_WALL {
            let a = k as f32 * TAU / N_WALL as f32; let (x, y) = at(a, R_WALL);
            if k == 0 { w.royal_put(GATE, x, y, facing(-1.0, 0.0), 3, GATE_OPTS); } else { w.royal_put(WALL, x, y, 0, 2, (1 << 1) | (1 << RAMPART_BIT)); }
        }
        let mut towers = vec![1.5, N_WALL as f32 - 1.5];
        towers.extend((1..N_WALL / 6).map(|k| k as f32 * 6.0 + 0.5));
        for k in towers { let a = k * TAU / N_WALL as f32; let (x, y) = at(a, R_WALL + 3.0); w.royal_put(TOWER, x, y, facing(cos(a), sin(a)), 2, TOWER_OPTS & 0b11); }
        // the streets and the ramps between them
        let arc = |from: f32, to: f32, r0: f32, r1: f32| -> Vec<(f32, f32)> {
            let n = ((to - from).abs() * r0 / 7.0).ceil() as usize;
            (0..=n).map(|k| { let t = k as f32 / n as f32; at(from + (to - from) * t, r0 + (r1 - r0) * t) }).collect()
        };
        let mut lines: Vec<Vec<(f32, f32)>> = STREETS.iter().map(|&r| arc(0.0, TAU, r, r)).collect();
        lines.push(vec![at(0.0, R_WALL - 5.0), at(0.0, STREETS[0])]);
        let ramps: Vec<Vec<(f32, f32)>> = RAMPS.iter().map(|&(s, a, b)| arc(a, b, STREETS[s], STREETS[s + 1])).collect();
        lines.extend(ramps.iter().cloned());
        let street_d = |x: f32, y: f32| lines.iter().map(|l| terrain::royal_march::poly_dist(l, x, y)).fold(f32::MAX, f32::min);
        // what stands where: first what the town cannot do without, then houses in every gap
        let mut taken: Vec<(f32, f32, f32)> = vec![];
        let stair = |x: f32, y: f32, r: f32| x > cx && (y - cy).abs() < STAIR.2 + 2.0 + r && x - cx < STAIR.1 + r;
        let mut put = |w: &mut World, kind: u8, a: f32, row: usize, tier: u8, opts: u16| -> bool {
            let (r, _, outward) = ROWS[row];
            let half = footprint(kind, tier.min(max_tier(kind)));
            let (x, y) = at(a, r);
            if street_d(x, y) < half + if matches!(kind, MARKET | HOSPITAL | GRAVEYARD | COURTHOUSE) { 1.4 } else { 2.6 } || stair(x, y, half) || taken.iter().any(|&(tx, ty, tr)| hypot(tx - x, ty - y) < tr + half + 0.9) { return false; }
            let rot = if outward { facing(x - cx, y - cy) } else { facing(cx - x, cy - y) };
            w.royal_put(kind, x, y, rot, tier, opts);
            taken.push((x, y, half)); true
        };
        for (kind, a, row, tier, opts) in [
            (MARKET, 0.13, 0, 1, 3), (STOREHOUSE, -0.13, 0, 2, 3), (WELL, 0.27, 1, 1, 3), (SMOKEHOUSE, 2.2, 0, 1, 1), (STOREHOUSE, 2.9, 0, 2, 1), (WELL, PI, 1, 1, 1), (STABLE, 5.4, 0, 0, 1), (BAKERY, 4.4, 1, 2, 1), (PARK, 1.7, 0, 1, 1), (PARK, 5.0, 1, 1, 1),
            (WELL, 0.3, 3, 1, 3), (BAKERY, 1.6, 2, 2, 1), (COURTHOUSE, 2.5, 3, 1, 1), (GARDEN, 4.6, 2, 1, 1), (SMOKEHOUSE, 5.5, 2, 1, 1), (PARK, 0.0, 3, 1, 1), (GARDEN, 2.0, 3, 1, 1),
            (CHAPEL, 1.1, 4, 2, 7), (HOSPITAL, 2.1, 4, 1, 1), (GARDEN, 2.7, 5, 1, 1), (LIBRARY, 3.3, 5, 2, 1), (CHAPEL, 4.4, 4, 2, 7), (GRAVEYARD, 5.0, 4, 1, 1), (WELL, 0.45, 5, 1, 3), (PARK, 1.6, 5, 1, 1),
        ] { put(&mut w, kind, a, row, tier, opts); }
        let roll = |row: usize, k: usize, what: u32| { let mut h = (row as u32 * 7919).wrapping_add(k as u32 * 104_729).wrapping_add(what.wrapping_mul(1_299_709)); h ^= h >> 13; h = h.wrapping_mul(0x5bd1_e995); (h ^ (h >> 15)) % 100 };
        for (row, &(r, ..)) in ROWS.iter().enumerate() {
            let (mut along, mut k) = (0.0f32, 0usize);
            while along < TAU * r {
                k += 1;
                let tier = match roll(row, k, 1) { n if n < [12, 15, 35, 40, 65, 75][row] => 3, n if n < [60, 65, 85, 90, 100, 100][row] => 2, _ => 1 };
                let looks = HOUSE_LOOKS[roll(row, k, 2) as usize % HOUSE_LOOKS.len()];
                // (a gap now and then, for a garden or a view of the sea)
                let stands = roll(row, k, 3) >= 8 && put(&mut w, HOUSE, along / r, row, tier, looks);
                along += if stands { footprint(HOUSE, tier) * 2.0 + 1.0 } else { 2.0 };
            }
        }
        for line in &lines { w.royal_road(line, 3); }
        // the ramps climb evenly (their pieces would otherwise lie on the steep side of the rock)
        for (&(s, from, to), line) in RAMPS.iter().zip(&ramps) {
            let (low, high) = (TERRACES[3 - s].1, TERRACES[2 - s].1);
            for b in w.buildings.iter_mut().filter(|b| b.kind == ROAD && terrain::royal_march::poly_dist(line, b.x, b.y) < 0.6) {
                let t = ((atan2(b.y - cy, b.x - cx).rem_euclid(TAU) - from) / (to - from)).clamp(0.0, 1.0);
                b.pad_h = low + (high - low) * t;
            }
        }
        for (k, b) in w.buildings.iter_mut().filter(|b| b.kind == ROAD).enumerate() { b.opts = if k % 4 == 1 { 0b1000 } else { 0 }; }
        // the pilgrims' way over the causeway
        let mut way = terrain::isle(seed).road.clone();
        way.pop(); way.push((cx + R_WALL + 6.0, cy));
        w.royal_road(&way, 2);
        // the ground: paved round the cathedral, grass on the slopes
        let mut paints: Vec<[f32; 6]> = vec![];
        // (lawn behind the houses, trodden gravel before them)
        for (r, half, ground) in [(139.0, 8.0, 1.0), (122.0, 4.0, 1.0), (109.0, 6.0, 1.0), (93.0, 4.0, 1.0), (79.0, 6.0, 1.0), (62.0, 4.0, 1.0), (131.5, 4.4, 4.0), (102.0, 4.4, 4.0), (71.6, 4.4, 4.0)] {
            let n = (TAU * r / 9.0).ceil() as usize;
            for k in 0..n { let a = k as f32 * TAU / n as f32; let (x, y) = at(a, r); paints.push([x, y, half, 5.2, a.to_degrees().round().rem_euclid(360.0), ground]); }
        }
        paints.push([cx, cy, 52.0, 0.0, 0.0, 4.0]);
        // (the garth of the cloister)
        paints.push([cx + 12.0, cy + 27.0, 6.0, 6.0, 0.0, 1.0]);
        w.paints = paints; w.paint_ver += 1;
        w.defer_roads = false;
        w.after_change();
        w.stock = [5000; N_RES];
        w.population = 900;
        w
    }

    /// Whether this is the city of the Church (its hall is the cathedral).
    pub fn is_holy_city(&self) -> bool { (self.ox as f32, self.oy as f32) == HOLY_ISLE }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_holy_city_climbs_the_rock_and_is_the_same_for_everybody() {
        for seed in [1337u64, 24_718_116_680_949] {
            let w = World::holy_city(seed);
            assert!(w.is_holy_city() && !World::new(seed, 0, 0).is_holy_city());
            let count = |kind: u8| w.buildings.iter().filter(|b| b.kind == kind).count();
            eprintln!("{} buildings, {} houses, {} chapels, {} walls, {} towers, {} roads", w.buildings.len(), count(HOUSE), count(CHAPEL), count(WALL), count(TOWER), count(ROAD));
            for kind in [MARKET, HOSPITAL, LIBRARY, GRAVEYARD, COURTHOUSE, BAKERY] { assert!(count(kind) >= 1, "no {}", DEFS[kind as usize].name); }
            assert!(count(HOUSE) >= 250 && count(CHAPEL) == 2 && count(WALL) == N_WALL - 1 && count(GATE) == 1);
            // two rows of houses on each terrace
            for (row, &(r, terrace, _)) in ROWS.iter().enumerate() {
                let heights: Vec<f32> = w.buildings.iter().filter(|b| b.kind == HOUSE && (hypot(b.x - HOLY_ISLE.0, b.y - HOLY_ISLE.1) - r).abs() < 1.0).map(|b| w.height_at(b.x, b.y)).collect();
                assert!(heights.len() >= 20, "row {row}: {}", heights.len());
                assert!(heights.iter().all(|h| (h - TERRACES[terrace].1).abs() < 1.2), "row {row}: {heights:?}");
            }
            // no house stands on another, on a street or on the stair
            let houses: Vec<&Building> = w.buildings.iter().filter(|b| b.kind == HOUSE).collect();
            for (i, a) in houses.iter().enumerate() { for b in &houses[i + 1..] { assert!(hypot(a.x - b.x, a.y - b.y) > a.foot() + b.foot()); } }
            let again = World::holy_city(seed);
            assert_eq!(w.buildings_flat(), again.buildings_flat());
        }
    }

    #[test]
    fn the_pilgrims_way_climbs_gently() {
        let w = World::holy_city(1337);
        for &(s, from, to) in &RAMPS {
            let mut last: Option<f32> = None;
            for k in 0..=60 {
                let t = k as f32 / 60.0; let (a, r) = (from + (to - from) * t, STREETS[s] + (STREETS[s + 1] - STREETS[s]) * t);
                let h = w.height_at(HOLY_ISLE.0 + cos(a) * r, HOLY_ISLE.1 + sin(a) * r);
                if let Some(l) = last { assert!((h - l).abs() < 1.2, "ramp {s} at {t}: {l} then {h}"); }
                last = Some(h);
            }
        }
    }
}
