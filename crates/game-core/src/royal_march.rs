//! The Royal March (docs/FEUDAL-PLAN.md 3.4.6, "Phase 2b as built"): the land east of the old map, where the Crown's royal city stands.
//!
//! The old map ends in the sea at x = HALF. Beyond it a new landmass rises out of the sea (an oval from about x = 1720 to the east edge at `X_MAX`), joined to the old
//! land by a long, narrow **land bridge** that carries the only dry road. A **river** rises in the hills to the north-east, sweeps round the north of the city's hill (the
//! bend that feeds its moat) and crosses the neck where the bridge meets the March on its way to the southern sea: the road crosses it on the **royal bridge**, a
//! fortified bridge site. The **royal city** stands on a broad plateau round `ROYAL_CITY`.
//!
//! The bridge starts from the old land where it reaches furthest east (worked out per seed from the old land alone), so the March only ever raises ground the old land
//! left under the sea: every height that was land is unchanged, bit for bit (see `land_ext` and the tests in royal_tests.rs). Everything here is a pure function of the
//! seed, so every peer has the same March.
use super::{fbm, lerp, smoothstep, land_sample, sites, HALF, X_MAX, RIVER_LEVEL};
use crate::world_math::hypot;
use std::rc::Rc;

/// West of this nothing of the March is ever looked at: the land there is the old land, exactly.
pub const JOIN: f32 = 1000.0;
/// The middle of the royal city (the keep stands here).
pub const ROYAL_CITY: (f32, f32) = (2300.0, 0.0);
/// The March's oval: centre x and the two half-axes.
const OVAL: (f32, f32, f32) = (2360.0, 640.0, 1080.0);
/// The river, from its spring in the north-east hills round the north of the city to its mouth in the southern sea.
const RIVER: [(f32, f32); 12] = [(2600.0, -860.0), (2520.0, -640.0), (2440.0, -470.0), (2320.0, -405.0), (2160.0, -390.0), (1990.0, -310.0), (1880.0, -170.0),
    (1838.0, 0.0), (1850.0, 170.0), (1885.0, 400.0), (1860.0, 640.0), (1800.0, 800.0)];
/// Where the road meets the March and where it crosses the river (the royal bridge), and the city's west gate it leads to.
const NECK: (f32, f32) = (1760.0, 0.0);
const WEST_GATE: (f32, f32) = (2034.0, 0.0);

/// The March of one seed: where the land bridge leaves the old land, the bridge's spine, the road and the royal bridge's deck.
#[derive(Clone, Debug)]
pub struct March {
    /// Where the bridge leaves the old land (a little inland of the old coast).
    pub head: (f32, f32),
    /// The land bridge's spine, from `head` to the neck.
    pub spine: Vec<(f32, f32)>,
    /// The king's road: from `head` over the bridge and the royal bridge to the city's west gate.
    pub road: Vec<(f32, f32)>,
    /// The royal bridge's deck over the river: [x0, y0, x1, y1].
    pub deck: [f32; 4],
}

impl March {
    /// The length of the king's road from `head` to the west gate.
    pub fn road_length(&self) -> f32 { self.road.windows(2).map(|p| hypot(p[1].0 - p[0].0, p[1].1 - p[0].1)).sum() }
}

thread_local! { static MARCHES: std::cell::RefCell<Vec<(u64, Rc<March>)>> = const { std::cell::RefCell::new(Vec::new()) }; }

/// The March of `seed`, worked out once.
pub fn march(seed: u64) -> Rc<March> {
    MARCHES.with(|c| {
        if let Some((_, m)) = c.borrow().iter().find(|(s, _)| *s == seed) { return m.clone(); }
        let m = Rc::new(march_uncached(seed));
        let mut b = c.borrow_mut(); if b.len() > 8 { b.remove(0); } b.push((seed, m.clone()));
        m
    })
}

fn march_uncached(seed: u64) -> March {
    // the head: of the rows within 240 of the middle, the one where the old land reaches furthest east, on solid land (dry for 200 units inland of the coast)
    let s = sites(seed);
    let old = |x: f32, y: f32| land_sample::<false>(seed, &s, x, y, true).0;
    let mut best: Option<(f32, f32)> = None;
    for k in 0..31 {
        let y = ((k as i32 + 1) / 2 * if k % 2 == 1 { 1 } else { -1 }) as f32 * 16.0;   // 0, 16, -16, 32, -32, ...: the nearer the middle the better, on a tie
        let mut x = 1180.0;
        while x > 760.0 { if old(x, y) >= 2.0 { break; } x -= 4.0; }
        if x <= 760.0 { continue; }
        if !(1..=20).all(|t| old(x - t as f32 * 10.0, y) >= 1.2) { continue; }
        if best.is_none_or(|b| x > b.0 + 0.5) { best = Some((x, y)); }
    }
    let (cx, cy) = best.unwrap_or((900.0, 0.0));
    let head = (cx - 30.0, cy);
    let p1 = ((cx + 170.0).max(1330.0), cy * 0.6);
    let p2 = (1560.0, cy * 0.22);
    let spine = vec![head, p1, p2, NECK];
    // the road: along the spine, a smooth bend at each corner, then straight east over the royal bridge to the west gate
    let mut road = vec![head];
    for w in spine.windows(3) {
        let (a, b, c) = (w[0], w[1], w[2]);
        for t in [0.0f32, 0.25, 0.5, 0.75, 1.0] {   // a quadratic curve from halfway along a-b to halfway along b-c (through the corner's shoulder)
            let (m0, m1) = (((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0), ((b.0 + c.0) / 2.0, (b.1 + c.1) / 2.0));
            let u = 1.0 - t;
            road.push((u * u * m0.0 + 2.0 * u * t * b.0 + t * t * m1.0, u * u * m0.1 + 2.0 * u * t * b.1 + t * t * m1.1));
        }
    }
    road.push(NECK);
    let cross = RIVER[7];
    road.push((cross.0 - 30.0, 0.0));
    road.push((cross.0 + 30.0, 0.0));
    road.push(WEST_GATE);
    road.dedup_by(|a, b| hypot(a.0 - b.0, a.1 - b.1) < 0.5);
    March { head, spine, road, deck: [cross.0 - 21.0, 0.0, cross.0 + 21.0, 0.0] }
}

fn seg_dist(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((px - a.0) * dx + (py - a.1) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    hypot(px - (a.0 + dx * t), py - (a.1 + dy * t))
}

pub(crate) fn poly_dist(p: &[(f32, f32)], x: f32, y: f32) -> f32 { p.windows(2).map(|w| seg_dist(x, y, w[0], w[1])).fold(f32::MAX, f32::min) }

/// The March's ground and river stage at (x, y) (as `land_sample` gives them: a positive stage is the river), or None where the March is nowhere near.
pub(super) fn sample(seed: u64, x: f32, y: f32) -> Option<(f32, f32)> {
    let m = march(seed);
    let db = poly_dist(&m.spine, x, y);
    if x < OVAL.0 - OVAL.1 - 90.0 && db > 150.0 { return None; }
    if x > X_MAX || y.abs() > HALF { return Some((-9.0, 0.0)); }
    let (ox, rx, ry) = OVAL;
    let (ex, ey) = ((x - ox) / rx, y / ry);
    let coast = (ex * ex + ey * ey).sqrt() + (fbm(seed + 202, x * 0.004, y * 0.004, 3) - 0.5) * 0.3;
    let neck = 1.0 - smoothstep(150.0, 230.0, hypot(x - 1870.0, y * 1.4));   // (solid land round the royal bridge, whatever the coast does)
    let main = (1.0 - smoothstep(0.86, 1.0, coast)).max(neck);
    let hw = 46.0 + 18.0 * (fbm(seed + 201, x * 0.01, y * 0.01, 2) - 0.5) * 2.0;
    let bridge = 1.0 - smoothstep(hw * 0.75, hw * 1.35, db);
    let land = main.max(bridge) * smoothstep(0.0, 85.0, X_MAX - x) * smoothstep(0.0, 85.0, HALF - y.abs());
    if land <= 0.0 { return Some((-9.0, 0.0)); }
    let hills = fbm(seed + 203, x * 0.012, y * 0.012, 4);
    let mut h = 7.5 + (hills - 0.5) * 8.0;
    // hills and mountains far from the city and the road
    let (cx, cy) = ROYAL_CITY;
    let dcity = hypot(x - cx, y - cy);
    let droad = poly_dist(&m.road, x, y);
    let ridge = { let n = fbm(seed + 204, x * 0.006, y * 0.006, 4); let r = 1.0 - (2.0 * n - 1.0).abs(); r * r };
    let mtn = smoothstep(0.42, 0.7, fbm(seed + 205, x * 0.003, y * 0.003, 3)) * smoothstep(520.0, 760.0, dcity) * smoothstep(70.0, 180.0, droad);
    h += mtn * ridge * 48.0;
    // the bridge is low and even; the city stands on a broad plateau that falls gently away all round (the glacis)
    let only_bridge = bridge * (1.0 - main);
    // (it rises gently from the old shore, so where it meets the old land, which keeps every height of 1 and more, there is no step)
    let from_head = hypot(x - m.head.0, y - m.head.1);
    h = lerp(h, lerp(1.4, 5.6 + (hills - 0.5) * 2.5, smoothstep(30.0, 190.0, from_head)), only_bridge);
    h = lerp(h, 13.0 + (hills - 0.5) * 1.2, 1.0 - smoothstep(300.0, 470.0, dcity));
    h = lerp(h, 16.5, 1.0 - smoothstep(222.0, 236.0, dcity));   // the town's terrace: its wall stands above the lists and the outer wall
    // the road is graded: an even causeway
    h = lerp(h, h.clamp(5.2, 15.0), 1.0 - smoothstep(5.0, 16.0, droad));
    // the river: banks kept above its level, the bed carved below the sea
    let dr = poly_dist(&RIVER, x, y);
    let uncut = h;
    if dr < 44.0 { h = h.max(lerp(h, 6.4, 1.0 - smoothstep(16.0, 44.0, dr))); }
    let incision = 1.0 - smoothstep(7.0, 14.0, dr);
    h = lerp(h, -0.9, incision * 0.97);
    // gentle beaches, as on the old land
    let shore = smoothstep(-2.0, 0.0, h) * (1.0 - smoothstep(1.5, 4.5, h));
    h = lerp(h, 0.9, shore * 0.3);
    let height = lerp(-9.0, h, land);
    let stage = RIVER_LEVEL * smoothstep(0.75, 0.97, land) * smoothstep(5.0, 6.2, lerp(-9.0, uncut.max(6.4), land));
    let surface = if incision > 0.3 || (incision > 0.08 && height < stage) { stage } else { -stage.min(height.max(0.0)) };
    Some((height, surface))
}
