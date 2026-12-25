//! A building coming down on its plot: a little dust around it and a short shake of the view,
//! stronger the heavier it is; more for one that is pulled down (the browser's `placedFx`). One that has
//! gone up a tier shows it with gold sparks all round its foot.

use std::collections::HashMap;

use bevy::prelude::*;

use crate::{camera::Orbit, effects::Effects, placement, scene::WorldScene, session::Session};

/// More changes than this in one go are another world, not somebody building.
const MOST: usize = 12;
/// Kinds that stand in or over the water, and bridges: no thump on the ground.
const OVER_WATER: [u8; 4] = [23, 29, 38, 41];
const REBUILT: f32 = 0.1;
const PULLED_DOWN: f32 = 0.25;

pub(crate) struct LandingPlugin;

impl Plugin for LandingPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, land);
    }
}

/// The buildings by their place (kind and tier), and how many ruins there are.
#[derive(Default, Debug)]
struct Seen {
    standing: HashMap<(u32, u32), (u8, u8)>,
    ruins: usize,
}

#[derive(Default, PartialEq, Debug)]
struct Change {
    /// Kind and place of what was built or upgraded.
    built: Vec<(u8, Vec2)>,
    /// Kind, new tier and place of those that stood there already.
    raised: Vec<(u8, u8, Vec2)>,
    shake: f32,
}

impl Seen {
    fn of(world: &game_core::World) -> Self {
        let standing = world
            .buildings_flat()
            .chunks_exact(10)
            .map(|b| ((b[2].to_bits(), b[3].to_bits()), (b[0] as u8, b[1] as u8)))
            .collect();
        Self { standing, ruins: world.ruins_flat().len() }
    }

    fn change(&self, next: &Self, weight: impl Fn(u8) -> f32) -> Change {
        let mut change = Change::default();
        for (&(x, z), &(kind, tier)) in &next.standing {
            let was = self.standing.get(&(x, z));
            if was.is_none_or(|&(old, low)| old != kind || low < tier) {
                let at = Vec2::new(f32::from_bits(x), f32::from_bits(z));
                change.built.push((kind, at));
                if was.is_some_and(|&(old, _)| old == kind) {
                    change.raised.push((kind, tier, at));
                }
                if next.ruins < self.ruins {
                    change.shake += REBUILT;
                } else if !OVER_WATER.contains(&kind) {
                    change.shake += 0.05 + weight(kind) * 0.04;
                }
            }
        }
        let gone = self.standing.keys().filter(|at| !next.standing.contains_key(*at)).count();
        if change.built.len() + gone > MOST {
            return Change::default();
        }
        // (one that burnt down leaves a ruin, and falls without us)
        if gone > 0 && next.ruins <= self.ruins {
            change.shake += PULLED_DOWN;
        }
        change.shake = change.shake.min(0.45);
        change
    }
}

fn land(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    mut effects: ResMut<Effects>,
    orbit: Option<Single<&mut Orbit>>,
    mut last: Local<Option<(u64, Seen)>>,
) {
    let Some(session) = session.filter(|session| session.is_village()) else {
        *last = None;
        return;
    };
    let revision = session.revision();
    if last.as_ref().is_some_and(|(seen, _)| *seen == revision) {
        return;
    }
    let next = Seen::of(session.world());
    let change = last
        .take()
        .map(|(_, seen)| seen.change(&next, placement::weight))
        .unwrap_or_default();
    *last = Some((revision, next));
    let ground = scene.ground();
    for (kind, tier, at) in change.raised {
        let at = at - ground.origin();
        if let Some(height) = ground.height_afar(at) {
            effects.raised(Vec3::new(at.x, height, at.y), game_core::footprint_of(kind, tier));
        }
    }
    for (kind, at) in change.built {
        if OVER_WATER.contains(&kind) {
            continue;
        }
        let at = at - ground.origin();
        let reach = game_core::footprint_of(kind, 0) * 0.6;
        for corner in 0..1 + (placement::weight(kind) * 0.5) as usize {
            let spot = at + Vec2::from_angle(corner as f32 * 2.4 + at.x) * reach;
            if let Some(height) = ground.height_afar(spot) {
                effects.burst(Vec3::new(spot.x, height, spot.y), false);
            }
        }
    }
    if change.shake > 0.0 && let Some(mut orbit) = orbit {
        orbit.shake(change.shake);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(buildings: &[(f32, u8, u8)], ruins: usize) -> Seen {
        let standing = buildings
            .iter()
            .map(|&(x, kind, tier)| ((x.to_bits(), 0f32.to_bits()), (kind, tier)))
            .collect();
        Seen { standing, ruins }
    }

    #[test]
    fn what_is_built_upgraded_or_pulled_down_is_felt_and_a_new_world_is_not() {
        let weight = |_: u8| 2.0;
        let old = seen(&[(0.0, 15, 0), (9.0, 0, 0)], 0);
        let shake = |next: &Seen| old.change(next, weight).shake;
        assert_eq!(old.change(&seen(&[(0.0, 15, 0), (9.0, 0, 0)], 0), weight), Change::default());
        assert!((shake(&seen(&[(0.0, 15, 0), (9.0, 0, 1)], 0)) - 0.13).abs() < 1e-5);
        let raised = |next: &Seen| old.change(next, weight).raised;
        assert_eq!(raised(&seen(&[(0.0, 15, 0), (9.0, 0, 1)], 0)), vec![(0, 1, Vec2::new(9.0, 0.0))]);
        assert!(raised(&seen(&[(0.0, 15, 0), (9.0, 0, 0), (20.0, 0, 2)], 0)).is_empty(), "a new one");
        assert_eq!(shake(&seen(&[(0.0, 15, 0)], 0)), PULLED_DOWN);
        // burnt down: a ruin is left
        assert_eq!(shake(&seen(&[(0.0, 15, 0)], 6)), 0.0);
        // a mill at the water is set down without a thump
        let mill = old.change(&seen(&[(0.0, 15, 0), (9.0, 0, 0), (20.0, 29, 0)], 0), weight);
        assert_eq!((mill.built.len(), mill.shake), (1, 0.0));
        let other: Vec<_> = (0..40).map(|i| (100.0 + i as f32, 0, 0)).collect();
        assert_eq!(old.change(&seen(&other, 0), weight), Change::default());
    }
}
