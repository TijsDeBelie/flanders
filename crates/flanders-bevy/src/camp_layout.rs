//! Where an army that has arrived pitches its camp (tools/assets/src/camplayout.ts). Pure geometry: the
//! same input always gives the same camp.
//!
//! The camp is a compact yard laid out in a frame that faces the way the army was marching (`u`
//! forward, `v` to the right): tents in small clusters round a fire, a fence of spiked logs with
//! a gate at the front, a trough with the horses beside it, guards who patrol inside the fence,
//! and the siege engines parked in rows outside the gate.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    pub at: Vec2,
    pub yaw: f32,
}

/// The stores round the camp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Store {
    Barrel,
    Crate,
    SpearRack,
    Hay,
    Wagon,
    Bench,
    Tower,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fire {
    pub at: Vec2,
    /// It is lit once this many tents are up.
    pub after: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Camp {
    pub centre: Vec2,
    pub yaw: f32,
    /// The middle of the fenced yard and how far it reaches from there (the engines outside the
    /// gate not counted): what another camp has to keep clear of.
    pub middle: Vec2,
    pub radius: f32,
    pub tents: Vec<Place>,
    pub fires: Vec<Fire>,
    /// The logs of the fence, ordered from the gate outward so that it is built from there; they
    /// lean away from the camp.
    pub stakes: Vec<Place>,
    /// The two tall posts either side of the gate.
    pub gate: Option<[Place; 2]>,
    pub trough: Option<Place>,
    /// The commander's big pavilion at the back.
    pub commander: Option<Place>,
    pub stores: Vec<(Place, Store)>,
    pub horses: Vec<Place>,
    pub engines: Vec<Place>,
    /// The path the guards walk, a closed loop just inside the fence, and its length.
    pub patrol: Vec<Vec2>,
    pub patrol_length: f32,
    pub guards: usize,
}

/// Tents round one fire.
const CLUSTER: usize = 3;
/// How far a tent stands from its fire.
const TENT_RING: f32 = 2.3;
/// The distance between the fires.
const FIRE_GAP: Vec2 = Vec2::new(8.2, 7.6);
/// A cluster reaches this far from its fire.
const BLOB: f32 = 4.0;
/// The fence stands this far outside the tents.
const MARGIN: f32 = 2.2;
/// The depth of the horse yard.
const YARD: f32 = 6.4;
const STAKE_GAP: f32 = 0.8;
/// The extra depth behind the tents: the commander's pavilion and the stores.
const BACK: f32 = 6.5;
/// Half the width of the gate.
const GATE: f32 = 2.4;

fn tents_for(troops: usize) -> usize {
    troops.div_ceil(5).min(12)
}

fn guards_for(troops: usize) -> usize {
    if troops < 3 {
        0
    } else {
        troops.div_ceil(8).clamp(2, 6)
    }
}

impl Camp {
    /// `troops` soldiers and riders, `horses` of them shown at the trough (at most 6) and
    /// `engines` siege engines; the camp stands at `centre` and faces `yaw` (towards
    /// (sin yaw, cos yaw)).
    pub(crate) fn lay(
        centre: Vec2,
        yaw: f32,
        troops: usize,
        horses: usize,
        engines: usize,
    ) -> Option<Self> {
        if troops < 1 && engines < 1 {
            return None;
        }
        let (sin, cos) = yaw.sin_cos();
        let at = |u: f32, v: f32| centre + Vec2::new(u * sin + v * cos, u * cos - v * sin);
        let face = |du: f32, dv: f32| yaw + dv.atan2(du);
        let place = |u: f32, v: f32, yaw: f32| Place { at: at(u, v), yaw };

        let want = tents_for(troops);
        let clusters = want.div_ceil(CLUSTER);
        let rows = if clusters > 2 { 2 } else { 1 };
        let cols = clusters.div_ceil(rows).max(1);
        let (mut tents, mut fires) = (Vec::new(), Vec::new());
        for k in 0..clusters {
            let fire = Vec2::new(
                ((k % cols) as f32 - (cols - 1) as f32 / 2.0) * FIRE_GAP.x,
                ((k / cols) as f32 - (rows - 1) as f32 / 2.0) * FIRE_GAP.y,
            );
            fires.push(Fire {
                at: at(fire.x, fire.y),
                after: k * CLUSTER + 1,
            });
            for j in 0..CLUSTER {
                if tents.len() >= want {
                    break;
                }
                let a = 0.4 + k as f32 * 0.9 + j as f32 * TAU / CLUSTER as f32;
                // the door faces the fire
                tents.push(place(
                    fire.x + a.cos() * TENT_RING,
                    fire.y + a.sin() * TENT_RING,
                    face(-a.cos(), -a.sin()),
                ));
            }
        }

        let some = want > 0;
        let hx = if some {
            (cols - 1) as f32 * FIRE_GAP.x / 2.0 + BLOB
        } else {
            3.0
        };
        let hz = if some {
            (rows - 1) as f32 * FIRE_GAP.y / 2.0 + BLOB
        } else {
            3.0
        };
        let yard = if horses > 0 { YARD } else { 0.0 };
        let front = (hx + MARGIN).max(if horses > 0 { 6.4 } else { 4.0 });
        let back = front + if some { BACK } else { 0.0 };
        let (left, right) = (-hz - MARGIN, hz + MARGIN + yard);
        let across = (left + right) / 2.0;

        // The fence: the four sides in turn, starting with the front (where the gate is).
        let corners = [
            Vec2::new(front, left),
            Vec2::new(front, right),
            Vec2::new(-back, right),
            Vec2::new(-back, left),
        ];
        let normals = [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y];
        let perimeter = 2.0 * (front + back) + 2.0 * (right - left);
        let mut logs = Vec::new();
        let mut walked = 0.0;
        for side in 0..4 {
            let (from, to) = (corners[side], corners[(side + 1) % 4]);
            let length = from.distance(to);
            let count = (length / STAKE_GAP).round().max(1.0) as usize;
            for j in 0..count {
                let k = j as f32 / count as f32;
                let log = from.lerp(to, k);
                if side == 0 && (log.y - across).abs() < GATE {
                    continue;
                }
                logs.push((
                    walked + k * length,
                    place(log.x, log.y, face(normals[side].x, normals[side].y)),
                ));
            }
            walked += length;
        }
        let gate_at = across - left;
        let from_gate = |s: f32| {
            let d = (s - gate_at).abs();
            d.min(perimeter - d)
        };
        logs.sort_by(|a, b| from_gate(a.0).total_cmp(&from_gate(b.0)));
        let stakes = if some {
            logs.into_iter().map(|(_, log)| log).collect()
        } else {
            Vec::new()
        };

        let mut trough = None;
        let mut horse_places = Vec::new();
        let trough_v = hz + MARGIN + yard / 2.0;
        if horses > 0 && some {
            trough = Some(place(0.0, trough_v, yaw));
            for j in 0..horses.min(6) {
                // standing along the trough, heads to the water
                let side = if j % 2 == 1 { 1.0 } else { -1.0 };
                horse_places.push(place(
                    ((j / 2) as f32 - 1.0) * 1.9,
                    trough_v + side * 1.5,
                    face(0.0, -side),
                ));
            }
        }

        // rows of engines outside the gate, all facing out
        let engine_places = (0..engines)
            .map(|i| {
                let (row, col) = (i / 4, i % 4);
                let in_row = (engines - row * 4).min(4);
                place(
                    front + 4.6 + row as f32 * 5.2,
                    across + (col as f32 - (in_row - 1) as f32 / 2.0) * 3.8,
                    yaw,
                )
            })
            .collect();

        const INSET: f32 = 1.2;
        let mut camp = Self {
            centre,
            yaw,
            middle: at((front - back) / 2.0, across),
            radius: 6.0,
            tents,
            fires,
            stakes,
            gate: None,
            trough,
            commander: None,
            stores: Vec::new(),
            horses: horse_places,
            engines: engine_places,
            patrol: Vec::new(),
            patrol_length: 0.0,
            guards: 0,
        };
        if !some {
            return Some(camp);
        }
        camp.radius = Vec2::new((front + back) / 2.0, (right - left) / 2.0).length() + 3.0;
        camp.guards = guards_for(troops);
        camp.patrol = vec![
            at(front - INSET, left + INSET),
            at(front - INSET, right - INSET),
            at(-back + INSET, right - INSET),
            at(-back + INSET, left + INSET),
        ];
        camp.patrol_length =
            2.0 * (front + back - 2.0 * INSET) + 2.0 * (right - left - 2.0 * INSET);
        camp.gate = Some([-1.0, 1.0].map(|side| place(front, across + side * (GATE + 0.3), yaw)));
        let behind = -(hx + 4.2);
        camp.commander = Some(place(behind, 0.0, face(1.0, 0.0)));
        for (du, v, store, turn) in [
            (0.3, -3.9, Store::Barrel, 0.0),
            (-0.7, -4.6, Store::Barrel, 1.0),
            (0.8, -4.7, Store::Barrel, 2.0),
            (0.2, 3.9, Store::Crate, 0.3),
            (-0.5, 4.7, Store::Crate, 0.9),
            (0.9, 4.5, Store::Crate, 0.1),
        ] {
            camp.stores.push((place(behind + du, v, yaw + turn), store));
        }
        camp.stores.push((
            place(front - 2.6, across + GATE + 1.6, face(1.0, 0.0)),
            Store::SpearRack,
        ));
        // logs to sit on round each fire
        for (k, fire) in camp.fires.iter().enumerate() {
            for turn in [PI / 3.0, PI * 4.0 / 3.0] {
                let a = 0.4 + k as f32 * 0.9 + turn;
                camp.stores.push((
                    Place {
                        at: fire.at + at(a.cos() * 1.2, a.sin() * 1.2) - centre,
                        yaw: face(a.cos(), a.sin()),
                    },
                    Store::Bench,
                ));
            }
        }
        if trough.is_some() {
            for side in [-1.0, 1.0] {
                camp.stores
                    .push((place(side * 4.5, trough_v, yaw + side), Store::Hay));
            }
        }
        // the supply wagon, parked behind the fence
        camp.stores.push((
            place(-back - 3.6, across - 2.5, face(1.0, 0.3)),
            Store::Wagon,
        ));
        // a watch tower at each front corner
        for v in [left, right] {
            camp.stores.push((place(front + 0.6, v, yaw), Store::Tower));
        }
        Some(camp)
    }

    /// Where a guard is `walked` metres along the patrol, and which way they are walking.
    pub(crate) fn patrol_at(&self, walked: f32) -> Place {
        let count = self.patrol.len();
        if count == 0 {
            return Place {
                at: self.centre,
                yaw: self.yaw,
            };
        }
        let mut left = walked.rem_euclid(self.patrol_length);
        for i in 0..count {
            let (from, to) = (self.patrol[i], self.patrol[(i + 1) % count]);
            let way = to - from;
            let length = way.length();
            if left <= length || i == count - 1 {
                let k = if length > 0.0 {
                    (left / length).min(1.0)
                } else {
                    0.0
                };
                return Place {
                    at: from + way * k,
                    yaw: way.x.atan2(way.y),
                };
            }
            left -= length;
        }
        unreachable!("the last side of the patrol always ends the walk")
    }

    /// How badly the ground is in the camp's way: each tent, the pavilion, the trough, the
    /// stores, the engines, the fence and the yard inside it that stands on something blocked
    /// counts; 0 is a clear site. Past `cap` the site has lost already and the rest is not
    /// looked at.
    pub(crate) fn cost(&self, cap: f32, blocked: impl Fn(Vec2, f32) -> bool) -> f32 {
        let mut cost = 0.0;
        let mut hit = |at: Vec2, radius: f32, weight: f32| {
            if cost < cap && blocked(at, radius) {
                cost += weight;
            }
        };
        for tent in &self.tents {
            hit(tent.at, 2.1, 3.0);
        }
        for fire in &self.fires {
            hit(fire.at, 1.2, 2.0);
        }
        if let Some(commander) = self.commander {
            hit(commander.at, 3.0, 3.0);
        }
        if let Some(trough) = self.trough {
            hit(trough.at, 2.4, 2.0);
        }
        for engine in &self.engines {
            hit(engine.at, 2.2, 1.0);
        }
        for (place, store) in &self.stores {
            let radius = match store {
                Store::Wagon => 2.0,
                Store::Tower => 1.4,
                _ => 0.8,
            };
            hit(place.at, radius, 1.0);
        }
        for stake in self.stakes.iter().step_by(2) {
            hit(stake.at, 0.35, 0.5);
        }
        if let [a, b, _, e] = self.patrol[..] {
            // the open ground inside the fence
            let steps = |to: Vec2| (to.distance(a) / 3.2).ceil().max(1.0) as usize;
            let (across, along) = (steps(b), steps(e));
            for i in 0..=across {
                for j in 0..=along {
                    let (u, v) = (i as f32 / across as f32, j as f32 / along as f32);
                    hit(a + (b - a) * u + (e - a) * v, 1.5, 1.0);
                }
            }
        }
        cost
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camp(troops: usize, horses: usize, engines: usize) -> Camp {
        Camp::lay(Vec2::new(10.0, -4.0), 0.7, troops, horses, engines).unwrap()
    }

    #[test]
    fn a_camp_grows_with_its_army() {
        assert!(Camp::lay(Vec2::ZERO, 0.0, 0, 0, 0).is_none());
        let small = camp(4, 0, 0);
        assert_eq!((small.tents.len(), small.fires.len(), small.guards), (1, 1, 2));
        let large = camp(80, 8, 5);
        assert_eq!((large.tents.len(), large.fires.len(), large.guards), (12, 4, 6));
        assert_eq!((large.horses.len(), large.engines.len()), (6, 5));
        assert!(large.radius > small.radius);
        // Engines on their own park without a yard.
        let engines = camp(0, 0, 2);
        assert!(engines.tents.is_empty() && engines.stakes.is_empty() && engines.gate.is_none());
    }

    #[test]
    fn everything_but_the_engines_stands_within_reach_of_the_middle() {
        let camp = camp(80, 8, 5);
        let inside = |at: Vec2| at.distance(camp.middle) <= camp.radius;
        assert!(camp.tents.iter().chain(&camp.stakes).all(|p| inside(p.at)));
        assert!(camp.patrol.iter().all(|&at| inside(at)));
        // The gate is open: no log stands between its posts.
        let [a, b] = camp.gate.unwrap();
        let gate = (a.at + b.at) / 2.0;
        assert!(camp.stakes.iter().all(|p| p.at.distance(gate) > 2.3));
        // The fence is built from the gate outward.
        let first = camp.stakes[0].at.distance(gate);
        assert!(first < camp.stakes.last().unwrap().at.distance(gate));
    }

    #[test]
    fn guards_walk_round_without_jumps() {
        let camp = camp(30, 0, 0);
        let steps = (camp.patrol_length * 2.0) as usize;
        for i in 0..steps {
            let (a, b) = (
                camp.patrol_at(i as f32 * 0.5),
                camp.patrol_at((i + 1) as f32 * 0.5),
            );
            assert!(a.at.distance(b.at) < 0.51);
        }
    }

    #[test]
    fn blocked_ground_costs() {
        let camp = camp(30, 2, 1);
        assert_eq!(camp.cost(f32::INFINITY, |_, _| false), 0.0);
        let all = camp.cost(f32::INFINITY, |_, _| true);
        assert!(all > 40.0);
        assert!(camp.cost(5.0, |_, _| true) < 10.0);
    }
}
