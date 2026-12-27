//! The ground of the Great Harbour (docs/HARBOUR.md): a town on made land in front of the west coast, with two moles round a basin that holds the largest ships.
//!
//! Where it lies is worked out per seed from the old land alone: a stretch of the coast, north or south of the causeway to the Holy Isle, with firm land behind it, open water before it and no river
//! running out just there. As with the isle, only ground that the old land left under the sea is ever raised: every height of 1 or more is unchanged, bit for bit, and a harbour in an old
//! save stands where nobody could build. Everything here is a pure function of the seed, so every peer has the same harbour.
//!
//! Its own axes: `e` from the quay inland (east), `n` along the quay (to the south).
use super::holy_isle::{self, JOIN};
use super::{fbm, land_sample, lerp, neutrals, sites, smoothstep, HALF};
use crate::world_math::hypot;
use std::rc::Rc;

/// How deep the town is, from the quay to its wall on the land side, and half its length along the quay.
pub const DEEP: f32 = 136.0;
pub const WIDE: f32 = 190.0;
/// How high the town and its quays lie above the sea, and the moles.
pub const TOP: f32 = 3.0;
pub const MOLE_TOP: f32 = 3.8;
/// Half the width of a mole's top.
pub const MOLE: f32 = 4.6;
/// The dock that runs from the basin into the town, under the Water Hall: half its width and how far it goes.
pub const DOCK: (f32, f32) = (9.5, 80.0);
/// The slip of the shipyard: where along the quay, half its width, and how far up it goes.
pub const SLIP: (f32, f32, f32) = (146.0, 9.0, 58.0);
/// The moles, from the quay to their heads. The south one ends in the bastion of the lighthouse.
pub const NORTH_MOLE: [(f32, f32); 6] = [(6.0, -184.0), (-66.0, -188.0), (-118.0, -172.0), (-150.0, -140.0), (-166.0, -98.0), (-172.0, -56.0)];
pub const SOUTH_MOLE: [(f32, f32); 7] = [(6.0, 184.0), (-76.0, 190.0), (-138.0, 176.0), (-180.0, 142.0), (-202.0, 98.0), (-212.0, 62.0), (-216.0, 30.0)];
/// How far the bastion of the lighthouse reaches round the head of the south mole, and the round head of the north mole.
pub const BASTION: f32 = 17.0;
pub const HEAD: f32 = 8.0;
/// The bottom of the sea.
const DEPTH: f32 = -9.0;
/// Nothing of the harbour lies further than this from the middle of its quay.
const FAR: f32 = 470.0;

/// The harbour of one seed.
#[derive(Clone, Debug)]
pub struct Harbour {
    /// The middle of the quay.
    pub quay: (f32, f32),
    /// Where the road from its gate comes to the old land.
    pub road: Vec<(f32, f32)>,
}

impl Harbour {
    /// From the harbour's own axes to the map.
    pub fn at(&self, e: f32, n: f32) -> (f32, f32) { (self.quay.0 + e, self.quay.1 + n) }
}

thread_local! { static HARBOURS: std::cell::RefCell<Vec<(u64, Rc<Harbour>)>> = const { std::cell::RefCell::new(Vec::new()) }; }

/// The harbour of `seed`, worked out once.
pub fn harbour(seed: u64) -> Rc<Harbour> {
    HARBOURS.with(|c| {
        if let Some((_, m)) = c.borrow().iter().find(|(s, _)| *s == seed) { return m.clone(); }
        let m = Rc::new(harbour_uncached(seed));
        let mut b = c.borrow_mut(); if b.len() > 8 { b.remove(0); } b.push((seed, m.clone()));
        m
    })
}

const ROW: f32 = 20.0;
const ROWS: i32 = 50;

fn harbour_uncached(seed: u64) -> Harbour {
    let s = sites(seed);
    let old = |x: f32, y: f32| land_sample::<true>(seed, &s, x, y, true);
    // the coast, row by row: the first ground that is dry, and the first with firm land behind it
    let coast: Vec<(f32, f32)> = (-ROWS..=ROWS).map(|j| {
        let y = j as f32 * ROW;
        let (mut dry, mut firm) = (-760.0f32, -760.0f32);
        let mut x = -1196.0;
        while x < -760.0 {
            let h = old(x, y).0;
            if dry == -760.0 && h > 0.2 { dry = x; }
            if h >= 1.9 && (1..=6).all(|t| old(x + t as f32 * 15.0, y).0 >= 1.2) { firm = x; break; }
            x += 6.0;
        }
        (dry, firm)
    }).collect();
    let (isle, wild) = (holy_isle::isle(seed), neutrals(seed));
    let mut best: Option<(f32, (f32, f32), (f32, f32))> = None;
    for j in -ROWS + 11..=ROWS - 11 {
        let y = j as f32 * ROW;
        let row = |k: i32| coast[(j + k + ROWS) as usize];
        let shore = (-10..=10).map(|k| row(k).0).fold(f32::INFINITY, f32::min);
        let quay = (shore - DEEP - 8.0, y);
        // clear of the causeway and of the sands of the isle
        let corners = [(DEEP, -WIDE), (DEEP, WIDE), (0.0, -WIDE), (0.0, WIDE), (-216.0, 30.0), (-150.0, -140.0), (-180.0, 142.0), (DEEP, 0.0)];
        let clear = corners.iter().map(|&(e, n)| {
            let (x, y) = (quay.0 + e, quay.1 + n);
            super::royal_march::poly_dist(&isle.road, x, y).min(hypot(x - holy_isle::HOLY_ISLE.0, y - holy_isle::HOLY_ISLE.1) - 300.0)
        }).fold(f32::INFINITY, f32::min);
        if clear < 55.0 { continue; }
        // where the road comes ashore: the nearest firm ground to the gate
        let head = (-4..=4).map(|k| (row(k).1 + 24.0, y + k as f32 * ROW)).min_by(|a, b| { let far = |p: &(f32, f32)| p.0 + (p.1 - y).abs() * 0.4; far(a).total_cmp(&far(b)) }).unwrap();
        if head.0 > -760.0 { continue; }
        let (mut wet, mut river, mut shallow, mut high) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for a in -6..=6 { for b in 0..8 {
            let (h, stage) = old(shore + 10.0 + b as f32 * 24.0, y + a as f32 * 28.0);
            if h < 1.0 { wet += 1.0; }
            if stage > 0.0 && b < 5 { river += 1.0; }
            high = high.max(h);
            if b < 6 && old(quay.0 - 205.0 + b as f32 * 40.0, y + a as f32 * 28.0).0 > -6.0 { shallow += 1.0; }
        } }
        let guests = wild.iter().filter(|w| hypot(w.1 - head.0, w.2 - head.1) < 90.0).count() as f32;
        let cost = wet * 1.2 + river * 9.0 + shallow * 6.0 + guests * 20.0 + (head.0 - shore) * 0.35 + (high - 16.0).max(0.0) * 0.6 + y.abs() * 0.05;
        if best.is_none_or(|b| cost < b.0) { best = Some((cost, quay, head)); }
    }
    let (_, quay, head) = best.unwrap_or((0.0, (-1330.0, 560.0), (-1000.0, 560.0)));
    // from the gate straight on, then in a bend to the land
    let gate = (quay.0 + DEEP, quay.1);
    let (a, b) = ((gate.0 + (head.0 - gate.0) * 0.45, gate.1), (head.0 - (head.0 - gate.0) * 0.4, head.1));
    let road = (0..=10).map(|k| {
        let t = k as f32 / 10.0; let u = 1.0 - t;
        let mix = |p: f32, q: f32, r: f32, s: f32| u * u * u * p + 3.0 * u * u * t * q + 3.0 * u * t * t * r + t * t * t * s;
        (mix(gate.0, a.0, b.0, head.0), mix(gate.1, a.1, b.1, head.1))
    }).collect();
    Harbour { quay, road }
}

/// How far outside the town this is (below 0: inside). Its corners on the land side are round.
fn outside(e: f32, n: f32) -> f32 {
    let r = if e > DEEP * 0.5 { 34.0 } else { 0.0 };
    let (dx, dy) = ((e - DEEP * 0.5).abs() - DEEP * 0.5 + r, n.abs() - WIDE + r);
    hypot(dx.max(0.0), dy.max(0.0)) + dx.max(dy).min(0.0) - r
}

/// A dam of stones: an even top and steep sides under water.
fn dam(top: f32, half: f32, d: f32) -> f32 {
    let bank = lerp(top, 0.2, smoothstep(half, half + 4.5, d));
    lerp(bank, DEPTH, smoothstep(half + 4.0, half + 17.0, d))
}

/// The harbour's ground at (x, y), or None where it is nowhere near.
pub(super) fn sample(seed: u64, x: f32, y: f32) -> Option<f32> {
    if x >= JOIN || y.abs() > HALF { return None; }
    let m = harbour(seed);
    let (e, n) = (x - m.quay.0, y - m.quay.1);
    if e.abs() > FAR || n.abs() > FAR { return None; }
    let d = outside(e, n);
    let mut h = DEPTH;
    if d <= 0.0 {
        h = lerp(DEPTH, TOP, smoothstep(-0.6, 1.6, e));
        // the dock under the Water Hall, and the slip of the shipyard
        let dock = (DOCK.0 - n.abs()).min(DOCK.1 - e);
        h = lerp(h, DEPTH, smoothstep(-1.2, 1.0, dock));
        let slip = SLIP.1 - (n - SLIP.0).abs();
        h = lerp(h, h.min(lerp(-3.4, TOP, (e / SLIP.2).clamp(0.0, 1.0))), smoothstep(-1.2, 1.0, slip));
    } else if e >= 0.0 || n.abs() > WIDE {
        // salt meadows and sand between the town and the old coast
        let rough = fbm(seed + 321, x * 0.06, y * 0.06, 3) - 0.5;
        let wide = fbm(seed + 322, x * 0.014, y * 0.014, 3) - 0.5;
        h = lerp(TOP, 1.15 + rough * 0.7, smoothstep(0.0, 13.0, d));
        h = lerp(h, DEPTH, smoothstep(34.0, 104.0, d + wide * 70.0));
    }
    let moles = super::royal_march::poly_dist(&NORTH_MOLE, e, n).min(super::royal_march::poly_dist(&SOUTH_MOLE, e, n));
    if moles < MOLE + 18.0 { h = h.max(dam(MOLE_TOP, MOLE, moles)); }
    for (at, radius) in [(NORTH_MOLE[5], HEAD), (SOUTH_MOLE[6], BASTION)] {
        let away = hypot(e - at.0, n - at.1);
        if away < radius + 18.0 { h = h.max(dam(MOLE_TOP, radius, away)); }
    }
    // the road to the land lies on a low dam (the old land keeps every height of 1 and more)
    if e > DEEP - 10.0 {
        let away = super::royal_march::poly_dist(&m.road, x, y);
        if away < 40.0 {
            let top = lerp(TOP, 2.2, smoothstep(0.0, 60.0, e - DEEP));
            h = h.max(lerp(top, DEPTH, smoothstep(5.0, 26.0, away)));
        }
    }
    Some(h)
}

/// How much of the usual forest grows at (x, y): none in the town, on the moles and along the road.
pub(super) fn trees(seed: u64, x: f32, y: f32) -> f32 {
    if x >= JOIN { return 1.0; }
    let m = harbour(seed);
    let (e, n) = (x - m.quay.0, y - m.quay.1);
    if e.abs() > FAR || n.abs() > FAR { return 1.0; }
    if outside(e, n) < 30.0 || super::royal_march::poly_dist(&m.road, x, y) < 11.0 { 0.0 } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::super::{base_height_s, land_ext, river_surface_at};
    use super::*;

    const SEEDS: [u64; 10] = [1337, 1084, 1, 7, 42, 24_718_116_680_949, 99, 2024, 11, 123_456_789];

    #[test]
    fn the_old_land_is_as_it_was() {
        for seed in SEEDS {
            let (s, m) = (sites(seed), harbour(seed));
            for j in -45..=45 { for i in -25..=45 {
                let (x, y) = m.at(i as f32 * 10.0, j as f32 * 10.0);
                if x < -HALF || y.abs() > HALF { continue; }
                let old = land_sample::<true>(seed, &s, x, y, true);
                let new = land_ext::<true>(seed, &s, x, y);
                if old.0 >= 1.0 || x >= JOIN { assert_eq!(old, new, "seed {seed} at {x}, {y}"); } else { assert!(new.0 >= old.0); }
            } }
        }
    }

    #[test]
    fn it_lies_on_the_coast_with_deep_water_between_its_moles() {
        for seed in SEEDS {
            let (s, m) = (sites(seed), harbour(seed));
            let at = |e: f32, n: f32| { let p = m.at(e, n); base_height_s(seed, &s, p.0, p.1) };
            eprintln!("seed {seed}: quay at {:?}, road {:?} to {:?}", m.quay, m.road[0], m.road[10]);
            assert!((-1400.0..-900.0).contains(&m.quay.0) && m.quay.1.abs() < 800.0, "seed {seed}: {:?}", m.quay);
            // the town is level
            for (e, n) in [(20.0, -150.0), (20.0, 100.0), (100.0, 0.0), (120.0, -140.0), (120.0, 140.0), (70.0, 60.0)] { assert!((at(e, n) - TOP).abs() < 0.3, "seed {seed}: {} at {e}, {n}", at(e, n)); }
            // a ship finds its way in, along the quay and into the dock
            for (e, n) in [(-300.0, 0.0), (-240.0, -20.0), (-195.0, -14.0), (-150.0, 0.0), (-60.0, 0.0), (-16.0, -120.0), (-16.0, 100.0), (-60.0, 120.0), (40.0, 0.0)] { assert!(at(e, n) < -4.5, "seed {seed}: {} at {e}, {n}", at(e, n)); }
            // one walks dry out to both heads
            for mole in [&NORTH_MOLE[..], &SOUTH_MOLE[..]] { for leg in mole.windows(2) { for t in 0..10 { let t = t as f32 / 10.0; let h = at(lerp(leg[0].0, leg[1].0, t), lerp(leg[0].1, leg[1].1, t)); assert!(h > 2.8, "seed {seed}: {h} on the mole"); } } }
        }
    }

    #[test]
    fn one_can_walk_dry_from_its_gate_to_the_old_land() {
        for seed in SEEDS {
            let (s, m) = (sites(seed), harbour(seed));
            let mut last = TOP;
            for leg in m.road.windows(2) { for t in 0..10 {
                let t = t as f32 / 10.0; let (x, y) = (lerp(leg[0].0, leg[1].0, t), lerp(leg[0].1, leg[1].1, t));
                let h = base_height_s(seed, &s, x, y);
                assert!(h > 0.6 && (h - last).abs() < 1.6, "seed {seed}: {last} then {h} at {x}, {y}");
                assert!(river_surface_at(seed, &s, x, y) <= 0.0, "seed {seed}: the road runs through a river at {x}, {y}");
                last = h;
            } }
        }
    }
}
