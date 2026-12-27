//! The town of the Great Harbour (docs/HARBOUR.md): a `World` of its own, like the royal city and that of the Church, laid out here from the seed alone and never building after that.
//!
//! From the sea inland: the quay with its row of **warehouses**, the Water Hall over the dock in the middle, the **shipyard** at the south end and the fish quarter at the north one; behind them three
//! streets of merchants and seamen, the market square with the gate, and the town wall. A road leads to the old land. The warehouses, the hall, the moles with their lighthouse and the shipyard are drawn
//! by the game itself (native `harbour.rs`).
use super::*;
use crate::royal::{facing, GATE_OPTS, HOUSE_LOOKS, TOWER_OPTS};
use crate::world_math::{cos, hypot, sin};
use std::f32::consts::FRAC_PI_2;
use terrain::harbour_land::{DEEP, DOCK, NORTH_MOLE, SLIP, SOUTH_MOLE, TOP, WIDE};

const SAWMILL: u8 = 5;
const SMITHY: u8 = 13;
/// Where the hall of this world stands (the toll house at the end of the dock), inland of the quay.
pub const HALL: f32 = 93.0;
/// The streets along the quay, and those across them.
const ALONG: [f32; 4] = [8.0, 40.0, 75.5, 111.0];
const ACROSS: [f32; 6] = [-168.0, -100.0, -23.0, 23.0, 100.0, 168.0];
/// The rows of houses: how far inland, and whether they look to the sea.
const ROWS: [(f32, bool); 5] = [(48.4, true), (67.1, false), (83.9, true), (102.6, false), (119.4, true)];
/// The warehouses on the quay: from where to where along it on both sides of the dock, and how deep they stand. (The game draws them.)
pub const STORES: (f32, f32, f32, f32) = (28.0, 95.0, 16.5, 31.5);
/// The yard of the shipwrights: how far inland, and from where along the quay.
const YARD: (f32, f32) = (64.0, 108.0);
const WALL_AT: f32 = DEEP - 4.0;
const WALL_SIDE: f32 = WIDE - 6.0;
const WALL_BEND: f32 = 30.0;

/// The town wall as a line, from the north end of the quay round to the south end.
fn wall_line() -> Vec<(f32, f32)> {
    let mut line = vec![(20.0, -WALL_SIDE)];
    let bend = |cx: f32, cy: f32, from: f32| (0..=6).map(move |k| { let a = from + k as f32 / 6.0 * FRAC_PI_2; (cx + cos(a) * WALL_BEND, cy + sin(a) * WALL_BEND) });
    line.extend(bend(WALL_AT - WALL_BEND, -WALL_SIDE + WALL_BEND, -FRAC_PI_2));
    line.push((WALL_AT, 0.0));
    line.extend(bend(WALL_AT - WALL_BEND, WALL_SIDE - WALL_BEND, 0.0));
    line.push((20.0, WALL_SIDE));
    line
}

/// Points at even steps along a line, one of them in its middle, with the way it runs there.
fn stepped(line: &[(f32, f32)], step: f32) -> Vec<((f32, f32), (f32, f32))> {
    let length: f32 = line.windows(2).map(|p| hypot(p[1].0 - p[0].0, p[1].1 - p[0].1)).sum();
    let n = (length / step / 2.0).round().max(1.0) as usize * 2; let step = length / n as f32;
    let (mut out, mut leg, mut before) = (vec![], 0usize, 0.0f32);
    for k in 0..=n {
        let at = k as f32 * step;
        loop {
            let (a, b) = (line[leg], line[leg + 1]); let l = hypot(b.0 - a.0, b.1 - a.1);
            if at <= before + l || leg + 2 == line.len() { let t = ((at - before) / l).clamp(0.0, 1.0); out.push(((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t), ((b.0 - a.0) / l, (b.1 - a.1) / l))); break; }
            before += l; leg += 1;
        }
    }
    out
}

impl World {
    /// The town of the Great Harbour for this seed.
    pub fn harbour_city(seed: u64) -> World {
        let m = terrain::harbour(seed);
        let (qx, qy) = m.quay;
        let mut w = World::new(seed, (qx + HALL).round() as i32, qy.round() as i32);
        w.stock = [100_000_000; N_RES];
        w.defer_roads = true;
        { let hall = &mut w.buildings[0]; hall.tier = 0; hall.opts = 0; hall.pad_h = TOP; }
        w.terrain_ver += 1;
        // the town wall: a tower every six pieces, two beside the gate and one at each end
        let wall = stepped(&wall_line(), 7.0);
        let gate = wall.len() / 2;
        for (k, &((e, n), along)) in wall.iter().enumerate() {
            let (x, y) = (qx + e, qy + n);
            if k == gate { w.royal_put(GATE, x, y, facing(-1.0, 0.0), 3, GATE_OPTS); } else { w.royal_put(WALL, x, y, 0, 2, (1 << 1) | (1 << RAMPART_BIT)); }
            let far = k.abs_diff(gate);
            if far == 2 || far == gate || (far % 7 == 1 && far > 7 && far + 4 < gate) {
                let out = (-along.1, along.0); let out = if out.0 * (e - 60.0) + out.1 * n < 0.0 { (-out.0, -out.1) } else { out };
                w.royal_put(TOWER, x + out.0 * 3.0, y + out.1 * 3.0, facing(out.0, out.1), 2, TOWER_OPTS & 0b11);
            }
        }
        // the streets: three along the quay, six across, the square, and the way out of the gate
        let mut lines: Vec<Vec<(f32, f32)>> = vec![];
        let quay = |from: f32, to: f32| vec![(ALONG[0], from), (ALONG[0], to)];
        lines.extend([quay(ACROSS[0], -DOCK.0 - 5.0), quay(DOCK.0 + 5.0, SLIP.0 - SLIP.1 - 5.0)]);
        lines.push(vec![(ALONG[1], ACROSS[0]), (ALONG[1], ACROSS[2])]);
        lines.push(vec![(ALONG[1], ACROSS[3]), (ALONG[1], ACROSS[4])]);
        lines.push(vec![(ALONG[2], ACROSS[0]), (ALONG[2], ACROSS[2])]);
        lines.push(vec![(ALONG[2], ACROSS[3]), (ALONG[2], ACROSS[5])]);
        lines.push(vec![(ALONG[3], ACROSS[0]), (ALONG[3], ACROSS[5])]);
        for (k, &n) in ACROSS.iter().enumerate() { lines.push(vec![(if k == 5 { ALONG[2] } else { ALONG[0] }, n), (ALONG[3], n)]); }
        lines.push(vec![(ALONG[3], 0.0), (WALL_AT - 5.0, 0.0)]);
        let street_d = |e: f32, n: f32| lines.iter().map(|l| terrain::royal_march::poly_dist(l, e, n)).fold(f32::MAX, f32::min);
        // what stands where: first what the town cannot do without, then houses in every gap
        let mut taken: Vec<(f32, f32, f32)> = vec![(HALL, 0.0, 13.0)];
        let mut put = |w: &mut World, kind: u8, e: f32, n: f32, to_sea: bool, tier: u8, opts: u16| -> bool {
            let half = footprint(kind, tier.min(max_tier(kind)));
            if street_d(e, n) < half + if matches!(kind, MARKET | HOSPITAL | STABLE | COURTHOUSE | STOREHOUSE) { 1.4 } else { 2.6 } || taken.iter().any(|&(te, tn, tr)| hypot(te - e, tn - n) < tr + half + 0.9) { return false; }
            w.royal_put(kind, qx + e, qy + n, facing(if to_sea { -1.0 } else { 1.0 }, 0.0), tier, opts);
            taken.push((e, n, half)); true
        };
        for (kind, e, n, to_sea, tier, opts) in [
            // the square
            (MARKET, 120.0, 13.0, false, 2, 3u16), (MARKET, 120.0, -13.0, false, 1, 3), (WELL, 101.0, 15.5, true, 1, 3), (WELL, 101.0, -15.5, true, 1, 3),
            // the court, the watch and the stable by the gate, and the church of the seamen
            (COURTHOUSE, 84.6, 33.0, true, 2, 3), (BARRACKS, 120.6, -34.0, true, 1, 1), (STABLE, 120.4, 36.0, true, 0, 1),
            (CHAPEL, 84.4, -62.0, true, 3, 7), (HOSPITAL, 84.4, 74.0, true, 1, 1), (BAKERY, 48.4, 62.0, true, 2, 1), (BAKERY, 84.0, -130.0, true, 1, 1), (GRAVEYARD, 119.6, -70.0, true, 1, 1),
            (PARK, 119.6, 72.0, true, 1, 1), (GARDEN, 119.6, -120.0, true, 1, 1), (GARDEN, 119.6, 122.0, true, 1, 1), (WELL, 48.4, -75.0, true, 1, 1), (WELL, 84.0, 122.0, true, 1, 1), (STOREHOUSE, 48.4, -54.0, true, 2, 1), (STOREHOUSE, 48.4, 80.0, true, 2, 1),
            // the fishermen
            (SMOKEHOUSE, 22.0, -115.0, true, 1, 1), (SMOKEHOUSE, 22.0, -128.0, true, 2, 1), (MARKET, 23.0, -146.0, true, 1, 3), (SMOKEHOUSE, 49.0, -112.0, true, 1, 1),
            // the shipwrights
            (SAWMILL, 26.0, 118.0, true, 2, 1), (SMITHY, 45.0, 116.0, true, 2, 1), (STOREHOUSE, 48.0, 166.0, true, 1, 1), (SAWMILL, 26.0, 171.0, true, 1, 1),
        ] { put(&mut w, kind, e, n, to_sea, tier, opts); }
        let roll = |row: usize, k: usize, what: u32| { let mut h = (row as u32 * 7919).wrapping_add(k as u32 * 104_729).wrapping_add(what.wrapping_mul(1_299_709)); h ^= h >> 13; h = h.wrapping_mul(0x5bd1_e995); (h ^ (h >> 15)) % 100 };
        for (row, &(e, to_sea)) in ROWS.iter().enumerate() {
            let (mut n, mut k) = (-160.0f32, 0usize);
            while n < 160.0 {
                k += 1;
                let tier = match roll(row, k, 4) { t if t < [75, 55, 45, 30, 15][row] => 3, t if t < [100, 95, 90, 80, 65][row] => 2, _ => 1 };
                let looks = HOUSE_LOOKS[roll(row, k, 5) as usize % HOUSE_LOOKS.len()];
                let yard = (e < YARD.0 && n > YARD.1) || (e < HALL && n.abs() < -ACROSS[2]);   // (nor beside the Water Hall)
                // (a gap now and then, for a garden or a cart)
                let stands = !yard && roll(row, k, 6) >= 9 && put(&mut w, HOUSE, e, n, to_sea, tier, looks);
                n += if stands { footprint(HOUSE, tier) * 2.0 + 1.0 } else { 2.0 };
            }
        }
        let on_map = |line: &[(f32, f32)]| -> Vec<(f32, f32)> { line.iter().map(|&(e, n)| (qx + e, qy + n)).collect() };
        for line in &lines { w.royal_road(&on_map(line), 3); }
        // one can walk out over the moles
        for mole in [&NORTH_MOLE[..], &SOUTH_MOLE[..]] { w.royal_road(&on_map(mole), 3); }
        for (k, b) in w.buildings.iter_mut().filter(|b| b.kind == ROAD).enumerate() { b.opts = if k % 4 == 1 { 0b1000 } else { 0 }; }
        let mut way = m.road.clone(); way[0].0 += 2.0;
        w.royal_road(&way, 2);
        // the ground: paved along the quay and on the square, trodden round the yard, green behind the houses
        let mut paints: Vec<[f32; 6]> = vec![];
        for (e, half, ground) in [(57.8, 7.0, 1.0), (93.3, 6.5, 1.0), (124.0, 5.0, 1.0), (40.0, 4.4, 4.0), (75.5, 4.4, 4.0), (111.0, 4.4, 4.0)] {
            paints.push([qx + e, qy - 97.0, half, 74.0, 0.0, ground]);
            paints.push([qx + e, qy + 97.0, half, 74.0, 0.0, ground]);
        }
        for (e, n, wide, long) in [(16.0, 0.0, 17.0, 176.0), (100.0, 0.0, 27.0, 24.0), (34.0, 142.0, 32.0, 34.0), (26.0, -142.0, 24.0, 34.0)] { paints.push([qx + e, qy + n, wide, long, 0.0, 4.0]); }
        w.paints = paints; w.paint_ver += 1;
        w.defer_roads = false;
        w.after_change();
        w.stock = [5000; N_RES];
        w.population = 700;
        w
    }

    /// Whether this is the town of the Great Harbour (its hall is the toll house at the end of the dock).
    pub fn is_harbour_city(&self) -> bool {
        let m = terrain::harbour(self.seed);
        (self.ox, self.oy) == ((m.quay.0 + HALL).round() as i32, m.quay.1.round() as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_harbour_town_is_whole_and_the_same_for_everybody() {
        for seed in [1337u64, 24_718_116_680_949, 7] {
            let w = World::harbour_city(seed);
            let (qx, qy) = terrain::harbour(seed).quay;
            assert!(w.is_harbour_city() && !World::new(seed, 0, 0).is_harbour_city() && !World::holy_city(seed).is_harbour_city());
            let count = |kind: u8| w.buildings.iter().filter(|b| b.kind == kind).count();
            eprintln!("{} buildings, {} houses, {} walls, {} towers, {} roads", w.buildings.len(), count(HOUSE), count(WALL), count(TOWER), count(ROAD));
            let missing: Vec<_> = [(MARKET, 3), (COURTHOUSE, 1), (BARRACKS, 1), (STABLE, 1), (CHAPEL, 1), (HOSPITAL, 1), (BAKERY, 2), (SMOKEHOUSE, 3), (SAWMILL, 2), (SMITHY, 1), (STOREHOUSE, 3), (WELL, 4), (GATE, 1)].into_iter().filter(|&(kind, n)| count(kind) != n).map(|(kind, n)| (DEFS[kind as usize].name, count(kind), n)).collect();
            assert!(missing.is_empty(), "{missing:?}");
            assert!((90..170).contains(&count(HOUSE)), "{} houses", count(HOUSE));
            let houses: Vec<&Building> = w.buildings.iter().filter(|b| b.kind == HOUSE).collect();
            for (i, a) in houses.iter().enumerate() { for b in &houses[i + 1..] { assert!(hypot(a.x - b.x, a.y - b.y) > a.foot() + b.foot()); } }
            // nothing in the dock, on the slip or where the warehouses stand, and all on even ground
            for b in w.buildings.iter().filter(|b| b.kind != ROAD) {
                let (e, n, r) = (b.x - qx, b.y - qy, b.foot());
                assert!(!(n.abs() < DOCK.0 + r && e < DOCK.1 + r), "{} in the dock at {e}, {n}", DEFS[b.kind as usize].name);
                assert!(!((n - SLIP.0).abs() < SLIP.1 + r && e < SLIP.2 + r), "{} on the slip at {e}, {n}", DEFS[b.kind as usize].name);
                assert!(!((STORES.0 - r..STORES.1 + r).contains(&n.abs()) && (STORES.2 - r..STORES.3 + r).contains(&e)), "{} among the warehouses at {e}, {n}", DEFS[b.kind as usize].name);
                assert!((w.height_at(b.x, b.y) - TOP).abs() < 0.9, "{} at height {}", DEFS[b.kind as usize].name, w.height_at(b.x, b.y));
            }
            // the ground was not raised in the dock
            assert!(w.height_at(qx + 40.0, qy) < -6.0 && w.height_at(qx + 74.0, qy) < -4.0);
            assert_eq!(w.buildings_flat(), World::harbour_city(seed).buildings_flat());
        }
    }
}
