//! The Holy Isle (docs/RELIGION.md): a rock in the sea west of the old map, where the Church has its city (holy_city.rs).
//!
//! The old map ends in the sea at x = -HALF. Beyond it the rock rises from wide sand flats in terraces: the harbour town, the streets above it, and the platform that carries the cathedral. A long,
//! low **causeway** joins it to the old land, from where that reaches furthest west (worked out per seed from the old land alone). As with the Royal March in the east, only ground that the old land
//! left under the sea is ever raised: every height of 1 or more is unchanged, bit for bit. Everything here is a pure function of the seed, so every peer has the same isle.
use super::{fbm, land_sample, lerp, sites, smoothstep, HALF};
use crate::world_math::hypot;
use std::rc::Rc;

/// The west edge of the map: nothing but sea floor beyond it.
pub const X_MIN: f32 = -2160.0;
/// East of this nothing of the isle is ever looked at: the land there is the old land, exactly.
pub const JOIN: f32 = -700.0;
/// The middle of the rock (the cathedral stands here).
pub const HOLY_ISLE: (f32, f32) = (-1760.0, 0.0);
/// How far the platform of the cathedral, the upper street, the middle street and the harbour town reach from the middle, and how high each lies.
pub const TERRACES: [(f32, f32); 4] = [(52.0, 34.0), (85.0, 20.0), (114.0, 12.5), (152.0, 6.0)];
/// The great stair, straight up from the upper street to the doors of the cathedral: where it begins and ends (as distances east of the middle), and half its width.
pub const STAIR: (f32, f32, f32) = (50.5, 69.0, 7.0);
/// How far down the slope from each terrace to the next begins and ends (as distances from the middle).
const SLOPES: [(f32, f32); 3] = [(52.0, 58.0), (85.0, 90.0), (114.0, 119.0)];
/// Where the rock ends in the sand, and where the sand flats end in the sea.
const SHORE: (f32, f32) = (153.0, 180.0);
const FLATS: (f32, f32) = (215.0, 300.0);
/// Half the width of the causeway's top.
pub const CAUSEWAY: f32 = 5.0;

/// The causeway of one seed: from the old land to the gate of the harbour town.
#[derive(Clone, Debug)]
pub struct Isle {
    /// Where the causeway leaves the old land (a little inland of the old coast).
    pub head: (f32, f32),
    pub road: Vec<(f32, f32)>,
}

impl Isle {
    #[cfg(test)]
    fn road_length(&self) -> f32 { self.road.windows(2).map(|p| hypot(p[1].0 - p[0].0, p[1].1 - p[0].1)).sum() }
}

thread_local! { static ISLES: std::cell::RefCell<Vec<(u64, Rc<Isle>)>> = const { std::cell::RefCell::new(Vec::new()) }; }

/// The causeway of `seed`, worked out once.
pub fn isle(seed: u64) -> Rc<Isle> {
    ISLES.with(|c| {
        if let Some((_, m)) = c.borrow().iter().find(|(s, _)| *s == seed) { return m.clone(); }
        let m = Rc::new(isle_uncached(seed));
        let mut b = c.borrow_mut(); if b.len() > 8 { b.remove(0); } b.push((seed, m.clone()));
        m
    })
}

fn isle_uncached(seed: u64) -> Isle {
    // of the rows within 240 of the middle, the one where the old land reaches furthest west, on solid land (dry for 200 units inland of the coast)
    let s = sites(seed);
    let old = |x: f32, y: f32| land_sample::<false>(seed, &s, x, y, true).0;
    let mut best: Option<(f32, f32)> = None;
    for k in 0..31 {
        let y = ((k as i32 + 1) / 2 * if k % 2 == 1 { 1 } else { -1 }) as f32 * 16.0;   // 0, 16, -16, 32, -32, ...: the nearer the middle the better, on a tie
        let mut x = -1180.0;
        while x < -760.0 { if old(x, y) >= 2.0 { break; } x += 4.0; }
        if x >= -760.0 { continue; }
        if !(1..=20).all(|t| old(x + t as f32 * 10.0, y) >= 1.2) { continue; }
        if best.is_none_or(|b| x < b.0 - 0.5) { best = Some((x, y)); }
    }
    let (cx, cy) = best.unwrap_or((-900.0, 0.0));
    let head = (cx + 30.0, cy);
    let gate = (HOLY_ISLE.0 + TERRACES[3].0, HOLY_ISLE.1);
    // a long, gentle bend that ends straight before the gate
    let (a, b) = ((lerp(head.0, gate.0, 0.4), head.1 * 1.15 + if head.1 < 0.0 { -34.0 } else { 34.0 }), (gate.0 + 190.0, gate.1));
    let road = (0..=16).map(|k| {
        let t = k as f32 / 16.0; let u = 1.0 - t;
        let mix = |p: f32, q: f32, r: f32, s: f32| u * u * u * p + 3.0 * u * u * t * q + 3.0 * u * t * t * r + t * t * t * s;
        (mix(head.0, a.0, b.0, gate.0), mix(head.1, a.1, b.1, gate.1))
    }).collect();
    Isle { head, road }
}

fn from_middle(x: f32, y: f32) -> f32 { hypot(x - HOLY_ISLE.0, y - HOLY_ISLE.1) }

/// The height of the terraces and the stair, this far east and south of the middle of the rock.
pub fn terraced(east: f32, south: f32) -> f32 {
    let d = hypot(east, south);
    let mut h = TERRACES[0].1;
    for (k, &(from, to)) in SLOPES.iter().enumerate() {
        // (a wall holds up each terrace: native cathedral.rs)
        h = lerp(h, TERRACES[k + 1].1, smoothstep(from, to, d));
    }
    if east > 0.0 && d < STAIR.1 + 4.0 {
        let even = lerp(TERRACES[0].1, TERRACES[1].1, ((east - STAIR.0) / (STAIR.1 - STAIR.0)).clamp(0.0, 1.0));
        h = lerp(even, h, smoothstep(STAIR.2, STAIR.2 + 2.5, south.abs()));
    }
    h
}

/// The height of the rock and its sand at (x, y), as if there were no causeway.
fn rock(seed: u64, x: f32, y: f32) -> f32 {
    let d = from_middle(x, y);
    let rough = fbm(seed + 311, x * 0.05, y * 0.05, 3) - 0.5;
    let h = terraced(x - HOLY_ISLE.0, y - HOLY_ISLE.1);
    let wide = fbm(seed + 312, x * 0.011, y * 0.011, 3) - 0.5;
    let h = lerp(h, 0.75 + rough * 0.5, smoothstep(SHORE.0, SHORE.1, d + wide * 10.0));
    lerp(h, -9.0, smoothstep(FLATS.0, FLATS.1, d + wide * 90.0))
}

/// The isle's ground at (x, y), or None where the isle and its causeway are nowhere near.
pub(super) fn sample(seed: u64, x: f32, y: f32) -> Option<f32> {
    if x >= JOIN { return None; }
    if x < X_MIN || y.abs() > HALF { return Some(-9.0); }
    let near = from_middle(x, y) < FLATS.1 + 50.0;
    let m = isle(seed);
    let dc = if x < HOLY_ISLE.0 { f32::MAX } else { super::royal_march::poly_dist(&m.road, x, y) };
    if !near && dc > 40.0 { return None; }
    let ground = if near { rock(seed, x, y) } else { -9.0 };
    if dc > 40.0 { return Some(ground); }
    // the causeway: an even top, a sloping foot of stones, and a little sand along it. It leaves the old shore gently, where the old land keeps every height of 1 and more
    let from_head = hypot(x - m.head.0, y - m.head.1);
    let top = lerp(1.6, 4.2, smoothstep(30.0, 130.0, from_head));
    let top = lerp(TERRACES[3].1, top, smoothstep(162.0, 202.0, from_middle(x, y)));
    let bank = lerp(top, 0.4, smoothstep(CAUSEWAY, CAUSEWAY + 6.5, dc));
    let bank = lerp(bank, -9.0, smoothstep(CAUSEWAY + 9.0, 40.0, dc));
    Some(ground.max(bank))
}

/// How much of the usual forest grows at (x, y): none on the causeway and the flats, a few trees between the houses.
pub(super) fn trees(seed: u64, x: f32, y: f32) -> f32 {
    if x >= JOIN { return 1.0; }
    let m = isle(seed);
    if x < m.head.0 - 30.0 && super::royal_march::poly_dist(&m.road, x, y) < 16.0 { return 0.0; }
    if x >= -HALF { return 1.0; }
    let d = from_middle(x, y);
    if (SLOPES[0].1..SHORE.0 - 6.0).contains(&d) { 0.08 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::super::{base_height_s, land_ext, trees as trees_in};
    use super::*;

    const SEEDS: [u64; 6] = [1337, 1084, 1, 7, 42, 24_718_116_680_949];

    #[test]
    fn the_old_land_is_as_it_was() {
        for seed in SEEDS {
            let s = sites(seed);
            for j in -60..=60 { for i in 0..=60 {
                let (x, y) = (-1200.0 + i as f32 * 10.0, j as f32 * 19.0);
                let old = land_sample::<true>(seed, &s, x, y, true);
                let new = land_ext::<true>(seed, &s, x, y);
                if old.0 >= 1.0 || x >= JOIN { assert_eq!(old, new, "seed {seed} at {x}, {y}"); } else { assert!(new.0 >= old.0); }
            } }
        }
    }

    #[test]
    fn one_can_walk_dry_from_the_old_land_to_the_gate() {
        for seed in SEEDS {
            let (s, m) = (sites(seed), isle(seed));
            assert!((-1190.0..-700.0).contains(&m.head.0) && m.head.1.abs() < 300.0, "seed {seed}: {:?}", m.head);
            assert!((400.0..1100.0).contains(&m.road_length()), "seed {seed}: {}", m.road_length());
            let mut last = base_height_s(seed, &s, m.head.0, m.head.1);
            for leg in m.road.windows(2) { for t in 0..20 {
                let t = t as f32 / 20.0;
                let h = base_height_s(seed, &s, lerp(leg[0].0, leg[1].0, t), lerp(leg[0].1, leg[1].1, t));
                assert!(h > 0.6 && (h - last).abs() < 2.4, "seed {seed}: {last} then {h} at {:?} {t}", leg[0]);
                last = h;
            } }
        }
    }

    #[test]
    fn the_rock_rises_in_terraces_from_the_sea() {
        for seed in SEEDS {
            let s = sites(seed);
            let at = |r: f32, a: f32| base_height_s(seed, &s, HOLY_ISLE.0 + a.cos() * r, HOLY_ISLE.1 + a.sin() * r);
            for k in 0..24 {
                let a = 1.0 + k as f32 * 4.3 / 23.0;   // (not where the causeway comes in)
                assert_eq!(at(20.0, a), TERRACES[0].1);
                for (r, h) in [(70.0, 20.0), (100.0, 12.5), (136.0, 6.0)] { assert!((at(r, a) - h).abs() < 1.0, "{r} at {a}: {}", at(r, a)); }
                assert!((-0.5..1.8).contains(&at(196.0, a)), "sand: {}", at(196.0, a));
                assert!(at(355.0, a) < -5.0, "sea: {}", at(355.0, a));
            }
            assert_eq!(base_height_s(seed, &s, X_MIN - 1.0, 0.0), -9.0);
            let trees = trees_in(seed, X_MIN, -300.0, -1300.0, 300.0).len() / 5;
            assert!(trees < 400, "{trees} trees");
        }
    }
}
