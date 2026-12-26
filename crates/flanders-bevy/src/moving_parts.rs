//! The parts of a building that move or are fitted to where it stands: the sails and wheels of
//! the mills turn while there is work, the doors of a castle shut while there is fighting, the
//! race, boat and posts of a house at the water sit at the water, and the piles of a pier reach
//! the ground (`Effects.update`, `fitShore` and `fitPortPier` of tools/assets/src/render/buildings.ts).
//! The model export names these parts; an older asset pack leaves them where they are.

use std::{collections::HashMap, f32::consts::TAU};

use bevy::prelude::*;

use crate::{scene::WorldScene, session::Session, simclock::SimClock};

/// How far from the eye these parts still move.
const REACH: f32 = 260.0;
/// Radians a second of a mill at work, and the share of it that an idle one drifts on.
const TURN: f32 = 0.5;
const DRIFT: f32 = 0.15;
const FARM: u8 = 1;

pub(crate) struct MovingPartsPlugin;

impl Plugin for MovingPartsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (find, fit_shore, fit_piles, turn, shut_gates, rock).chain());
    }
}

/// Where a building stands, on the root of its model.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub(crate) struct Site {
    pub kind: u8,
    /// In scene coordinates.
    pub at: Vec2,
    pub yaw: f32,
    /// The height of its floor, and how far that is above the water beside it.
    pub floor: f32,
    pub clearance: f32,
}

/// How far the floor of a mill or a fishing hut at `[x, z, floor]` is above the water its wheel or
/// jetty is in; nothing for other kinds.
pub(crate) fn clearance(world: &game_core::World, kind: u8, [x, z, floor]: [f32; 3], turn: u8) -> f32 {
    if matches!(kind, 29 | 41) {
        floor - world.shore_water_height(x, z, turn)
    } else {
        0.0
    }
}

/// Whether this part of a model turns.
pub(crate) fn is_rotor(name: &str) -> bool {
    name.starts_with("native-rotor")
}

/// Whether this part is fitted to where the building stands, or opens and shuts with what happens there.
pub(crate) fn is_fitted(name: &str) -> bool {
    name.strip_prefix("native-").is_some_and(|part| FITTED.iter().any(|known| part.starts_with(known)))
}

const FITTED: [&str; 5] = ["gate-leaf", "millrace", "rowboat", "jettyPosts", "pile:"];

fn phase(at: Vec2) -> f32 {
    (at.x * 0.37 + at.y * 0.61).rem_euclid(TAU)
}

#[derive(Component)]
pub(crate) struct Rotor {
    at: Vec2,
    farm: bool,
    rest: Quat,
    angle: f32,
    speed: f32,
}

impl Rotor {
    /// The sails of a building of this `kind` that stands `at` this place.
    pub(crate) fn new(at: Vec2, kind: u8, rest: Quat) -> Self {
        Self { at, farm: kind == FARM, rest, angle: phase(at), speed: TURN * DRIFT }
    }
}

/// One of the two leaves of a castle's gate.
#[derive(Component)]
struct Leaf {
    at: Vec2,
    open: f32,
    angle: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Shore {
    Race,
    Boat,
    Posts,
}

#[derive(Component)]
struct Fitted {
    root: Entity,
    part: Shore,
}

/// A boat that rocks on the water at its mooring.
#[derive(Component)]
struct Moored {
    level: f32,
    phase: f32,
}

#[derive(Component)]
struct Pile {
    root: Entity,
    offset: Vec2,
}

/// `native-pile:-3:4.5` as the place of the pile under the pier.
fn pile(name: &str) -> Option<Vec2> {
    let (x, z) = name.strip_prefix("native-pile:")?.split_once(':')?;
    Some(Vec2::new(x.parse().ok()?, z.parse().ok()?))
}

fn find(
    mut commands: Commands,
    named: Query<(Entity, &Name, &Transform), Added<Name>>,
    sites: Query<&Site>,
    parents: Query<&ChildOf>,
) {
    for (entity, name, pose) in &named {
        let Some(part) = name.as_str().strip_prefix("native-") else {
            continue;
        };
        if !is_rotor(name) && !is_fitted(name) {
            continue;
        }
        let Some((root, site)) = parents
            .iter_ancestors(entity)
            .find_map(|root| Some((root, sites.get(root).ok()?)))
        else {
            continue;
        };
        let phase = phase(site.at);
        let mut entity = commands.entity(entity);
        let fitted = |part| Fitted { root, part };
        match part {
            "gate-leaf" => {
                let open = pose.rotation.to_euler(EulerRot::YXZ).0;
                entity.insert(Leaf { at: site.at, open, angle: open });
            }
            "millrace" => {
                entity.insert(fitted(Shore::Race));
            }
            "rowboat" => {
                entity.insert((fitted(Shore::Boat), Moored { level: 0.0, phase }));
            }
            "jettyPosts" => {
                entity.insert(fitted(Shore::Posts));
            }
            _ if part.starts_with("rotor") => {
                entity.insert(Rotor::new(site.at, site.kind, pose.rotation));
            }
            _ => {
                if let Some(offset) = pile(name.as_str()) {
                    entity.insert(Pile { root, offset });
                }
            }
        }
    }
}

/// Fits the parts at the water to its level, while the house stays at the height of the bank.
fn fit_shore(
    sites: Query<Ref<Site>>,
    mut parts: Query<(Ref<Fitted>, &mut Transform, Option<&mut Moored>)>,
) {
    for (fitted, mut pose, moored) in &mut parts {
        let Ok(site) = sites.get(fitted.root) else {
            continue;
        };
        if !site.is_changed() && !fitted.is_added() {
            continue;
        }
        match fitted.part {
            Shore::Race => pose.translation.y = 0.7 - site.clearance,
            Shore::Posts => pose.scale.y = ((site.clearance + 1.5) / 2.0).max(1.0),
            Shore::Boat => {
                pose.translation.y = 0.55 - site.clearance;
                if let Some(mut moored) = moored {
                    moored.level = pose.translation.y;
                }
            }
        }
    }
}

/// Where on the scene's floor the pile at `offset` under a pier at `site` stands.
fn under(site: &Site, offset: Vec2) -> Vec2 {
    let (s, c) = site.yaw.sin_cos();
    site.at + Vec2::new(offset.x * c + offset.y * s, offset.y * c - offset.x * s)
}

/// Every pile from the deck down to the ground beneath it.
fn fit_piles(
    scene: Res<WorldScene>,
    session: Option<NonSend<Session>>,
    sites: Query<Ref<Site>>,
    mut piles: Query<(Ref<Pile>, &mut Transform)>,
    mut terrain: Local<Option<u32>>,
) {
    if piles.is_empty() {
        return;
    }
    let version = session.map(|session| session.world().terrain_version());
    let reshaped = std::mem::replace(&mut *terrain, version) != version;
    for (pile, mut pose) in &mut piles {
        let Ok(site) = sites.get(pile.root) else {
            continue;
        };
        if !reshaped && !site.is_changed() && !pile.is_added() {
            continue;
        }
        let Some(ground) = scene.ground().height_afar(under(&site, pile.offset)) else {
            continue;
        };
        let length = (site.floor + 0.68 - ground).max(0.15) / 2.6;
        if (pose.scale.y - length).abs() > 0.001 {
            pose.scale.y = length;
            pose.translation.y = 0.5 * (1.0 - length);
        }
    }
}

fn key(at: Vec2) -> (u32, u32) {
    (at.x.to_bits(), at.y.to_bits())
}

fn turn(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    time: Res<SimClock>,
    camera: Option<Single<&GlobalTransform, With<Camera3d>>>,
    mut rotors: Query<(&mut Rotor, &mut Transform, &InheritedVisibility)>,
    mut working: Local<HashMap<(u32, u32), bool>>,
    mut revision: Local<Option<u64>>,
) {
    let (Some(session), Some(camera)) = (session, camera) else {
        return;
    };
    let dt = time.delta_secs();
    if rotors.is_empty() || dt <= 0.0 {
        return;
    }
    if *revision != Some(session.revision()) {
        *revision = Some(session.revision());
        let origin = scene.ground().origin();
        working.clear();
        let places = session.other_places().into_iter().map(|(_, world)| world);
        for world in places.chain([session.world()]) {
            working.extend(
                world
                    .buildings_flat()
                    .chunks_exact(10)
                    .map(|b| (key(Vec2::new(b[2], b[3]) - origin), b[6] == 0.0)),
            );
        }
    }
    let eye = camera.translation().xz();
    for (mut rotor, mut pose, shown) in &mut rotors {
        if !shown.get() || rotor.at.distance_squared(eye) > REACH * REACH {
            continue;
        }
        // (the farm's little mill only follows the wind)
        let at_work = rotor.farm || working.get(&key(rotor.at)).copied().unwrap_or(false);
        let wanted = if at_work { TURN } else { TURN * DRIFT };
        rotor.speed += (wanted - rotor.speed) * dt.min(1.0);
        rotor.angle = (rotor.angle + rotor.speed * dt).rem_euclid(TAU);
        pose.rotation = rotor.rest * Quat::from_rotation_z(rotor.angle);
    }
}

fn shut_gates(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    time: Res<SimClock>,
    mut leaves: Query<(&mut Leaf, &mut Transform)>,
) {
    let Some(session) = session else { return };
    let dt = time.delta_secs();
    if leaves.is_empty() || dt <= 0.0 {
        return;
    }
    let origin = scene.ground().origin();
    let mut places = session.other_places();
    places.push((session.my_tag(), session.world()));
    for (mut leaf, mut pose) in &mut leaves {
        let home = places.iter().min_by(|a, b| {
            let away = |world: &game_core::World| {
                let hall = Vec2::new(world.origin_x() as f32, world.origin_y() as f32) - origin;
                hall.distance_squared(leaf.at)
            };
            away(a.1).total_cmp(&away(b.1))
        });
        let shut = home.is_some_and(|(_, world)| world.battle_active());
        let wanted = if shut { 0.0 } else { leaf.open };
        let left = wanted - leaf.angle;
        if left.abs() > 0.0005 {
            leaf.angle += left * (1.0 - (-2.0 * dt).exp());
            pose.rotation = Quat::from_rotation_y(leaf.angle);
        }
    }
}

fn rock(
    time: Res<SimClock>,
    camera: Option<Single<&GlobalTransform, With<Camera3d>>>,
    mut boats: Query<(&Moored, &GlobalTransform, &mut Transform), Without<Camera3d>>,
) {
    let Some(camera) = camera else { return };
    if time.delta_secs() <= 0.0 {
        return;
    }
    let (eye, t) = (camera.translation(), time.elapsed_secs());
    for (boat, place, mut pose) in &mut boats {
        if place.translation().distance_squared(eye) < 120.0 * 120.0 {
            pose.translation.y = boat.level + (t * 1.1 + boat.phase).sin() * 0.035;
            pose.rotation = Quat::from_rotation_z((t * 0.8 + boat.phase * 2.0).sin() * 0.025);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pile_is_read_from_its_name_and_turned_with_the_pier() {
        assert_eq!(pile("native-pile:-3:4.5"), Some(Vec2::new(-3.0, 4.5)));
        assert_eq!(pile("native-pile:4"), None);
        let site = |yaw| Site { kind: 35, at: Vec2::new(10.0, 20.0), yaw, floor: 1.0, clearance: 0.0 };
        assert!(under(&site(0.0), Vec2::new(2.0, 1.0)).distance(Vec2::new(12.0, 21.0)) < 1e-4);
        // a quarter turn takes what sticks out along x to -z, as the model turns
        let turned = under(&site(std::f32::consts::FRAC_PI_2), Vec2::X * 2.0);
        let model = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) * Vec3::X * 2.0;
        assert!(turned.distance(Vec2::new(10.0 + model.x, 20.0 + model.z)) < 1e-4, "{turned}");
    }
}
