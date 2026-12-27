//! The lanes over the open sea: from one place of call to the next, close along the coasts, and back again. Ships keep to the
//! right, so that those that come do not meet those that go. Each of them puts in at the Great Harbour once a round (port.rs).

use bevy::prelude::*;

use super::{Call, Circuit, Voyage, hulls::Kind, coordinates, flood, port, shortest_path, straighten};

const CELL: f32 = 24.0;
const SIDE: usize = 230;
/// The corner of the cells: past the west and the east edge of the map, and far to the north and the south of it.
const LOW: Vec2 = Vec2::new(-2520.0, -2760.0);
/// How far to the north and the south of the middle ships go.
const REACH: f32 = 1500.0;
/// The water under a ship is at least this deep, and so it is this many cells around it.
const DRAUGHT: f32 = -3.0;
const CLEAR: i32 = 2;
/// How far to the right of the lane a ship keeps, and how wide it turns.
const BESIDE: f32 = 20.0;
const BEND: f32 = 90.0;
/// The room between two ships on a lane.
const APART: f32 = 1000.0;
/// (all equally fast: they sail behind each other)
const SPEED: f32 = 4.5;
/// How long a ship lies in the harbour, in seconds.
const IN_PORT: f32 = 85.0;
/// What sails there, in turn: most are cogs and fishermen, and a carrack is a sight.
const FLEET: [Kind; 8] = [Kind::Cog, Kind::Carrack, Kind::Buss, Kind::Caravel, Kind::Cog, Kind::Galley, Kind::Buss, Kind::Cog];

/// Where the ships call, in turn: the strait before the Crown's land, the north of the Holy Isle, its far side, its south, and
/// the strait again on the other side of the land bridge.
const CALLS: [Vec2; 5] = [
    Vec2::new(1450.0, -480.0),
    Vec2::new(game_core::HOLY_ISLE.0, game_core::HOLY_ISLE.1 - 380.0),
    Vec2::new(game_core::HOLY_ISLE.0 - 400.0, game_core::HOLY_ISLE.1),
    Vec2::new(game_core::HOLY_ISLE.0, game_core::HOLY_ISLE.1 + 380.0),
    Vec2::new(1450.0, 480.0),
];

/// Where the open sea is deep enough, and wide enough, for a ship.
struct Sea(Vec<bool>);

impl Sea {
    fn of(seed: u64) -> Self {
        let first = LOW + Vec2::splat(CELL * 0.5);
        let ground = game_core::terrain_land_rows(seed, first.x, first.y, SIDE as u32, CELL, 0, SIDE as u32);
        let deep: Vec<bool> = ground.chunks_exact(2).enumerate().map(|(cell, sample)| sample[0] < DRAUGHT && place(cell).y.abs() < REACH).collect();
        let clear = |cell: usize| {
            let at = coordinates(cell, SIDE);
            (-CLEAR..=CLEAR).all(|y| (-CLEAR..=CLEAR).all(|x| super::cell_at(at + IVec2::new(x, y), SIDE).is_none_or(|beside| deep[beside])))
        };
        // (the lakes have ships of their own: only what can be reached from the west edge is the sea)
        let mut sea = vec![false; deep.len()];
        flood(SIDE * (SIDE / 2), SIDE, |cell| !sea[cell] && clear(cell) && {
            sea[cell] = true;
            true
        });
        Self(sea)
    }

    /// The nearest place to `at` where a ship can lie.
    fn roads(&self, at: Vec2) -> Option<usize> {
        let away = |cell: &usize| place(*cell).distance_squared(at);
        (0..self.0.len()).filter(|&cell| self.0[cell]).min_by(|a, b| away(a).total_cmp(&away(b)))
    }

    /// The way from call to call and back, as one closed line.
    fn lane(&self, calls: &[Vec2]) -> Option<Vec<Vec2>> {
        let stops: Vec<usize> = calls.iter().map(|&at| self.roads(at)).collect::<Option<_>>()?;
        let mut way = vec![*stops.first()?];
        for leg in stops.windows(2) {
            straighten(&shortest_path(leg[0], leg[1], &self.0, SIDE)?, &self.0, SIDE, &mut way);
        }
        way.dedup();
        Some(there_and_back(&way.into_iter().map(place).collect::<Vec<_>>()))
    }
}

fn place(cell: usize) -> Vec2 {
    LOW + (coordinates(cell, SIDE).as_vec2() + 0.5) * CELL
}

/// The way as one round: out on its right side, and home on the other.
fn there_and_back(way: &[Vec2]) -> Vec<Vec2> {
    if way.len() < 2 {
        return Vec::new();
    }
    let right_of = |way: &[Vec2]| -> Vec<Vec2> {
        let right = |leg: usize| (way[leg + 1] - way[leg]).normalize_or_zero().perp();
        (0..way.len()).map(|i| {
            let (before, after) = (right(i.saturating_sub(1)), right(i.min(way.len() - 2)));
            let middle = (before + after).normalize_or(after);
            way[i] + middle * BESIDE / middle.dot(after).max(0.5)
        }).collect()
    };
    let home: Vec<Vec2> = way.iter().rev().copied().collect();
    let round = [right_of(way), right_of(&home)].concat();
    // (a ship does not turn on the spot)
    let corners = round.len();
    let mut line: Vec<Vec2> = (0..corners).flat_map(|i| {
        let (from, at, to) = (round[(i + corners - 1) % corners], round[i], round[(i + 1) % corners]);
        let cut = |other: Vec2| at + (other - at).normalize_or_zero() * BEND.min(other.distance(at) * 0.5);
        let (first, last) = (cut(from), cut(to));
        (0..=6).map(move |k| {
            let t = k as f32 / 6.0;
            first.lerp(at, t).lerp(at.lerp(last, t), t)
        })
    }).collect();
    line.extend(line.first().copied());
    line
}

/// The ships of the open sea.
pub(super) fn fleet(seed: u64) -> Vec<Voyage> {
    let harbour = game_core::harbour(seed);
    let roads = Vec2::from(harbour.at(port::ROADS.x, port::ROADS.y));
    let mut calls = CALLS.to_vec();
    calls.insert(if harbour.quay.1 < 0.0 { 1 } else { 4 }, roads);
    let route = Sea::of(seed).lane(&calls).and_then(|line| {
        let (line, quay) = port::put_in(seed, &line)?;
        let berth = line[quay];
        let mut route = Circuit::new(line)?;
        let at = route.points.iter().position(|&p| p == berth)?;
        route.call = Some(Call { at: route.legs[at], wait: IN_PORT * SPEED });
        Some(route)
    });
    let Some(route) = route else { return Vec::new() };
    let route = std::sync::Arc::new(route);
    let count = (route.round() / APART) as usize;
    (0..count).map(|i| Voyage { route: route.clone(), offset: route.round() * i as f32 / count as f32, speed: SPEED, phase: i as f32 * 2.3, kind: Some(FLEET[i % FLEET.len()]) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ships_of_the_sea_stay_in_deep_water_and_pass_both_cities() {
        for seed in [24_718_116_680_949, 1337, 7, 42] {
            let fleet = fleet(seed);
            assert!((8..=30).contains(&fleet.len()), "{} ships in world {seed}", fleet.len());
            for kind in super::super::hulls::KINDS {
                assert!(fleet.iter().any(|ship| ship.kind == Some(kind)), "no {kind:?} in world {seed}");
            }
            let route = &fleet[0].route;
            let steps = (route.round() / 12.0) as usize;
            let mut before: Option<Vec2> = None;
            for i in 0..steps {
                let (at, heading) = route.pose(route.round() * i as f32 / steps as f32);
                assert!(heading.is_normalized());
                for side in [Vec2::ZERO, heading.perp() * 8.0, heading.perp() * -8.0] {
                    let on = at + side;
                    let ground = game_core::terrain_land_rows(seed, on.x, on.y, 1, 1.0, 0, 1)[0];
                    assert!(ground < -1.5, "world {seed}: ground at {ground} under a ship at {on}");
                }
                assert!(before.is_none_or(|before| before.distance(at) < 13.0));
                before = Some(at);
            }
            for city in [Vec2::from(game_core::HOLY_ISLE), Vec2::new(1450.0, 0.0)] {
                let near = (0..steps).map(|i| route.pose(route.round() * i as f32 / steps as f32).0.distance(city)).fold(f32::MAX, f32::min);
                assert!(near < 750.0, "world {seed}: no nearer than {near} to {city}");
            }
        }
    }

    #[test]
    fn those_that_go_pass_those_that_come_on_the_left() {
        let round = there_and_back(&[Vec2::ZERO, Vec2::X * 400.0]);
        let route = Circuit::new(round).unwrap();
        for i in 0..200 {
            let (at, heading) = route.pose(route.length() * i as f32 / 200.0);
            if (100.0..300.0).contains(&at.x) {
                // (to the east on the south side, for there the right hand is)
                assert_eq!(at.y > 0.0, heading.x > 0.0, "at {at}");
                assert!((at.y.abs() - BESIDE).abs() < 0.5);
            }
        }
    }
}
