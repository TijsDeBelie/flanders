//! Where computer lords settle. The village sites of `terrain::sites` lie on a grid of 300 metres: players start on them, saves count them and the land was made round them. Lords who
//! may only choose from that grid stand in straight lines, close enough for two grown villages to touch, and in some lands there are seven places for nine villages. The land between
//! the sites is as good, so a lord looks there as well: at good ground, well away from everybody. Nothing about the land itself depends on what is chosen here.
use crate::terrain::{self, h01};

/// How far apart villages stand where there is room for it: a village's land reaches 150 metres from its hall, and some way beyond what stands on its edge.
pub const APART: f32 = 420.0;
/// Closer than this no two villages ever stand.
pub const CLOSEST: f32 = 300.0;
/// One place is looked at in every square of this many metres.
const SQUARE: f32 = 60.0;
/// The coast and the sea begin about this far from the middle of the land.
const INLAND: f32 = 880.0;
/// How much of the ground within a village's reach can be built on: in a good place and in one that will do.
const GOOD: f32 = 0.74;
const FAIR: f32 = 0.6;

/// The places in a land, before anybody has looked at their ground.
fn places(seed: u64) -> impl Iterator<Item = (f32, f32)> {
    let n = (INLAND / SQUARE).ceil() as i32;
    (-n..n).flat_map(move |j| (-n..n).map(move |i| {
        let at = |k: i32, salt: u64| (k as f32 + 0.1 + 0.8 * h01(seed ^ salt, i, j)) * SQUARE;
        (at(i, 0x5E77).round(), at(j, 0x5E78).round())
    })).filter(|(x, y)| ((x / INLAND).powi(4) + (y / INLAND).powi(4)) < 1.0)
}

/// What a village would find here: 0 a good place, with iron near and nearly all ground fit to build on; 1 one that will do; none where the middle is not dry and level, there is no stone or clay
/// within reach, or somebody else's walls are in the way. (Gold is found on the old sites only, and no lord digs for it.)
fn quality(seed: u64, sites: &[(f32, f32)], deposits: &[terrain::Deposit], x: f32, y: f32) -> Option<u8> {
    let near = |px: f32, py: f32, r: f32| (px - x).hypot(py - y) < r;
    if terrain::neutrals(seed).iter().any(|n| near(n.1, n.2, 100.0)) || terrain::mineshafts(seed).iter().any(|n| near(n.1, n.2, 90.0)) { return None; }
    if terrain::tunnels(seed).iter().any(|t| near(t[0], t[1], 60.0) || near(t[2], t[3], 60.0)) { return None; }
    if crate::fair::fairgrounds(seed).iter().any(|f| near(f.0, f.1, 130.0)) { return None; }   // (a fair needs its field)
    { let fort = crate::mercenary_fort(seed); if near(fort.at.0, fort.at.1, 190.0) || near(fort.foot.0, fort.foot.1, 150.0) { return None; } }
    let has = |kind: u8| deposits.iter().any(|d| d.kind == kind && near(d.x, d.y, 95.0));
    if !has(0) || !has(1) || deposits.iter().any(|d| near(d.x, d.y, 12.0)) { return None; }
    let height = |px: f32, py: f32| terrain::base_height_s(seed, sites, px, py);
    let builds = |px: f32, py: f32| {
        let h = height(px, py);
        h > 1.8 && h > terrain::river_surface_at(seed, sites, px, py) + 0.4 && (height(px + 4.0, py) - h).hypot(height(px, py + 4.0) - h) < 1.3
    };
    let ring = |r: f32, n: i32| (0..n).filter(|&k| { let a = (k as f32 + r * 0.1) / n as f32 * std::f32::consts::TAU; builds(x + a.cos() * r, y + a.sin() * r) }).count() as f32;
    // (the hall and the first houses round it: nothing may be wrong there, and little a bit further on)
    if !builds(x, y) || ring(14.0, 8) < 8.0 || ring(30.0, 10) < 8.0 { return None; }
    let share = (ring(52.0, 12) + ring(78.0, 16) + ring(105.0, 20)) / 48.0;
    if share >= GOOD && has(2) { Some(0) } else if share >= FAIR { Some(1) } else { None }
}

/// All places of a land where a village can stand, with their quality: worked out once.
fn fit_places(seed: u64) -> Vec<(u8, (f32, f32))> {
    thread_local! { static FIT: std::cell::RefCell<Vec<(u64, Vec<(u8, (f32, f32))>)>> = const { std::cell::RefCell::new(Vec::new()) }; }
    FIT.with(|c| {
        if let Some((_, v)) = c.borrow().iter().find(|(s, _)| *s == seed) { return v.clone(); }
        let (sites, deposits) = (terrain::sites(seed), terrain::deposits(seed));
        let v: Vec<_> = places(seed).filter_map(|at| Some((quality(seed, &sites, &deposits, at.0, at.1)?, at))).collect();
        let mut b = c.borrow_mut(); if b.len() > 3 { b.remove(0); } b.push((seed, v.clone()));
        v
    })
}

/// The best places for the next village, best first and at most `most` of them. `turn` stirs the order, so that lords come from all sides; `held` are the halls that stand (beside the
/// player's `home`) and `graves` those that fell, the oldest first: ground that nobody has held before is better, and so is a place at `APART` from everybody.
pub fn village_spots(seed: u64, turn: u64, home: (f32, f32), held: &[(f32, f32)], graves: &[(f32, f32)], most: usize) -> Vec<(f32, f32)> {
    let away = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
    let mut list: Vec<((usize, u32, f32), (f32, f32))> = fit_places(seed).into_iter().filter_map(|(quality, at)| {
        let room = held.iter().chain([&home]).map(|&other| away(at, other)).fold(f32::INFINITY, f32::min);
        if room < CLOSEST { return None; }
        let crowded = if room >= APART { 0 } else { ((APART - room) / 30.0) as u32 + 1 };
        let grave = graves.iter().rposition(|&grave| away(at, grave) < 150.0).map_or(0, |k| k + 1);
        let whim = h01(seed ^ 0x5E79 ^ turn.wrapping_mul(0x9E37_79B9_7F4A_7C15), at.0 as i32, at.1 as i32);
        Some(((grave, crowded, away(at, home) + 260.0 * whim + 200.0 * quality as f32), at))
    }).collect();
    list.sort_by(|(a, _), (b, _)| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.total_cmp(&b.2)));
    list.into_iter().map(|(_, at)| at).take(most).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn away(a: (f32, f32), b: (f32, f32)) -> f32 { (a.0 - b.0).hypot(a.1 - b.1) }

    /// A player and eight lords, as they come in a long game.
    fn settled(seed: u64) -> Vec<(f32, f32)> {
        let mut all = vec![(0.0, 0.0)];
        for turn in 0..8 { let next = village_spots(seed, turn, all[0], &all, &[], 1); let Some(&at) = next.first() else { break }; all.push(at); }
        all
    }

    #[test]
    fn eight_lords_find_room_in_every_land_and_do_not_stand_in_rows() {
        for seed in [1337u64, 11, 42, 7, 99, 2024] {
            let all = settled(seed); assert_eq!(all.len(), 9, "seed {seed}: {all:?}");
            for (i, &a) in all.iter().enumerate() { for &b in &all[..i] { assert!(away(a, b) >= CLOSEST, "seed {seed}: {a:?} and {b:?}"); } }
            let near = all[1..].iter().map(|&at| away(at, all[0])).fold(f32::INFINITY, f32::min);
            assert!(near >= APART, "seed {seed}: a lord at {near} from the player");
            let rows = all[1..].iter().filter(|at| at.0.abs() < 10.0 || at.1.abs() < 10.0).count(); assert!(rows <= 1, "seed {seed}: {all:?}");
        }
    }

    #[test]
    fn the_ground_of_the_fallen_is_settled_last() {
        let first = village_spots(1337, 0, (0.0, 0.0), &[], &[], 1)[0];
        for at in village_spots(1337, 0, (0.0, 0.0), &[], &[first], 6) { assert!(away(at, first) >= 150.0, "{at:?}"); }
        assert_eq!(village_spots(1337, 0, (0.0, 0.0), &[], &[], 1)[0], first, "the same game, the same place");
    }
}
