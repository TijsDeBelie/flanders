//! The captains who serve the village: each stands with two of his men beside the barracks (or the hall), under his banner
//! on a pole.

use std::f32::consts::TAU;

use bevy::prelude::*;
use game_core::{
    World,
    mercenaries::{CAPTAINS, ME},
};

use super::companies;
use crate::{
    atmosphere::SceneMotion,
    barriers::Standing,
    figure::{Crowd, Draw, FillCrowd, Pose},
    scene::WorldScene,
    session::Session,
    simclock::SimClock,
};

const BARRACKS: f32 = 19.0;
const HALL: f32 = 15.0;
/// How far one sees the men, and the banner.
const PEOPLE: f32 = 160.0;
const FLAGS: f32 = 500.0;
/// How much ground a captain takes, how steep it may be, and how far from a road he stands.
const ROOM: f32 = 1.5;
const STEEP: f32 = 0.5;
const ROAD: f32 = 2.6;
/// How far from the barracks he goes at most.
const FAR: f32 = 35.0;
/// How far from the edge of a building nothing of it lies about any more (see props.rs).
const GOODS: f32 = 3.9;
const POLE: f32 = 6.4;
/// How large his banner is beside the one on the tower.
const CLOTH: f32 = 0.42;

pub(super) struct HiredPlugin;

impl Plugin for HiredPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Posts>().add_systems(Update, (find, raise, stand.in_set(FillCrowd)).chain());
    }
}

/// Where each captain of the village stands, from the scene's middle, and which way he looks.
#[derive(Resource, Default)]
struct Posts {
    seen: Option<(u32, usize, u32, [bool; CAPTAINS])>,
    at: [Option<(Vec3, f32)>; CAPTAINS],
}

#[derive(Component)]
struct Pole(usize);

#[derive(Component)]
struct Cloth(usize);

/// The nearest open and level places round the barracks, a few steps from each other and beside the road. (`something`: whether
/// something that the rules do not know stands there, from the scene's middle.)
fn places(world: &World, origin: Vec2, hired: [bool; CAPTAINS], something: impl Fn(Vec2) -> bool) -> [Option<(Vec2, f32)>; CAPTAINS] {
    let buildings = world.buildings_flat();
    let of = |kind: f32| buildings.chunks_exact(10).find(|b| b[0] == kind).map(|b| Vec2::new(b[2], b[3]));
    let mut out = [None; CAPTAINS];
    let Some(home) = of(BARRACKS).or_else(|| of(HALL)).filter(|_| hired.contains(&true)) else { return out };
    // (only what is near, and what costs least to ask first: this happens while the game goes on)
    let houses: Vec<(Vec2, f32)> = buildings
        .chunks_exact(10)
        .map(|b| (Vec2::new(b[2], b[3]), game_core::footprint_of(b[0] as u8, b[1] as u8)))
        .filter(|(at, _)| at.distance(home) < FAR + 25.0)
        .collect();
    let mut lines: Vec<(Vec2, Vec2, f32)> = world.roads_flat().chunks_exact(6).map(|r| (Vec2::new(r[0], r[1]), Vec2::new(r[2], r[3]), ROAD)).collect();
    let (walls, doors) = world.wall_geometry();
    lines.extend(walls.iter().map(|wall| (Vec2::new(wall.ax, wall.ay), Vec2::new(wall.bx, wall.by), wall.r + ROOM)));
    lines.extend(doors.iter().map(|door| (Vec2::new(door.x, door.y), Vec2::new(door.x, door.y), 6.0)));
    lines.retain(|&(a, b, _)| distance(home, a, b) < FAR + 10.0);
    let height = |at: Vec2| world.height_at(at.x, at.y);
    let good = |at: Vec2, apart: f32| {
        houses.iter().all(|&(house, size)| at.distance(house) > size + apart)
            && lines.iter().all(|&(a, b, room)| distance(at, a, b) > room)
            && [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y].iter().all(|way| (height(at + way * ROOM) - height(at)).abs() < STEEP)
            && height(at) > world.walk_water_level(at.x, at.y) + 0.3
            && !something(at - origin)
    };
    let mut taken: Vec<Vec2> = vec![];
    for captain in (0..CAPTAINS).filter(|&captain| hired[captain]) {
        // (in a crowded village he stands closer to somebody's barrels)
        let place = [GOODS, 3.2, 2.5, 1.8, 1.2].into_iter().find_map(|apart| {
            (0..FAR as u32 - 5)
                .flat_map(|ring| (0..24).map(move |i| home + Vec2::from_angle(i as f32 * TAU / 24.0 + 1.2) * (5.0 + ring as f32)))
                .find(|&at| taken.iter().all(|other| other.distance(at) > 4.5) && good(at, apart))
        });
        if let Some(at) = place {
            taken.push(at);
            let away = at - home;
            out[captain] = Some((at, away.x.atan2(away.y)));
        }
    }
    out
}

fn distance(at: Vec2, a: Vec2, b: Vec2) -> f32 {
    let line = b - a;
    let along = ((at - a).dot(line) / line.length_squared().max(1e-4)).clamp(0.0, 1.0);
    at.distance(a + line * along)
}

/// Looks for places again when somebody comes or goes, or when something is built.
fn find(session: Option<NonSend<Session>>, scene: Option<Res<WorldScene>>, (standing, forest): (Res<Standing>, Option<Res<crate::forest::Forest>>), mut posts: ResMut<Posts>) {
    let (Some(session), Some(scene)) = (session, scene) else { return };
    let world = session.world();
    let hired = world.mercs().posts.map(|post| post.lord == ME && session.is_village());
    let seen = (world.building_count(), world.roads_flat().len(), standing.changes, hired);
    if !hired.contains(&true) && posts.seen.is_none_or(|(.., before)| before == hired) || posts.seen == Some(seen) {
        return;
    }
    let origin = scene.ground().origin();
    let ground = |at: Vec2| scene.ground().height(at - origin).unwrap_or_else(|| world.height_at(at.x, at.y));
    let something = |at: Vec2| standing.block(at, ROOM) || forest.as_ref().is_some_and(|forest| !forest.trees_near(at, ROOM).is_empty());
    posts.at = places(world, origin, hired, something).map(|place| place.map(|(at, yaw)| ((at - origin).extend(ground(at)).xzy(), yaw)));
    posts.seen = Some(seen);
}

#[allow(clippy::too_many_arguments)]
fn raise(
    mut commands: Commands,
    posts: Res<Posts>,
    motion: Res<SceneMotion>,
    camera: Single<&GlobalTransform, With<Camera3d>>,
    (mut meshes, mut materials, mut images): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>, ResMut<Assets<Image>>),
    mut waves: Local<Vec<Handle<Mesh>>>,
    mut poles: Query<(Entity, &Pole, &mut Transform), Without<Cloth>>,
    mut cloths: Query<(&Cloth, &mut Mesh3d, &mut Transform, &GlobalTransform), Without<Pole>>,
) {
    if posts.is_changed() {
        for (entity, pole, mut place) in &mut poles {
            match posts.at[pole.0] {
                Some((at, _)) => place.translation = at,
                None => commands.entity(entity).despawn(),
            }
        }
        for captain in 0..CAPTAINS {
            let Some((at, _)) = posts.at[captain].filter(|_| !poles.iter().any(|(_, pole, _)| pole.0 == captain)) else { continue };
            if waves.is_empty() {
                *waves = companies::waves(&mut meshes);
            }
            let wood = materials.add(StandardMaterial { base_color: Color::srgb_u8(104, 78, 52), perceptual_roughness: 0.95, ..default() });
            let gold = materials.add(StandardMaterial { base_color: Color::srgb_u8(196, 150, 62), perceptual_roughness: 0.45, metallic: 0.6, ..default() });
            let cloth = materials.add(companies::banner_material(captain, &mut images));
            commands.spawn((Name::new("The banner of a hired captain"), Pole(captain), Transform::from_translation(at), Visibility::Inherited)).with_children(|pole| {
                pole.spawn((Mesh3d(meshes.add(Cylinder::new(0.055, POLE + 0.4))), MeshMaterial3d(wood), Transform::from_xyz(0.0, POLE * 0.5 - 0.2, 0.0)));
                pole.spawn((Mesh3d(meshes.add(Sphere::new(0.11))), MeshMaterial3d(gold), Transform::from_xyz(0.0, POLE + 0.06, 0.0)));
                pole.spawn((Cloth(captain), Mesh3d(waves[0].clone()), MeshMaterial3d(cloth), Transform::from_xyz(0.05, POLE - 0.1, 0.0).with_scale(Vec3::splat(CLOTH))));
            });
        }
    }
    let t = motion.elapsed_seconds();
    for (cloth, mut mesh, mut place, global) in &mut cloths {
        if global.translation().distance(camera.translation()) > FLAGS {
            continue;
        }
        let own = cloth.0 as f32;
        let wave = &waves[(t * 7.0 + own * 3.0) as usize % waves.len()];
        if mesh.0 != *wave {
            mesh.0 = wave.clone();
        }
        place.rotation = Quat::from_rotation_y(-0.6 + 0.12 * (t * 0.7 + own).sin());
    }
}

/// The captain in front of his banner, and a man on either side of it.
fn stand(session: Option<NonSend<Session>>, posts: Res<Posts>, clock: Res<SimClock>, camera: Single<&GlobalTransform, With<Camera3d>>, mut crowd: ResMut<Crowd>, mut time: Local<f32>) {
    // (in a fight they are with the others)
    if session.is_none_or(|session| session.world().battle_active()) {
        return;
    }
    *time = (*time + clock.delta_secs().clamp(0.0, 0.1)) % 40_000.0;
    for (captain, (at, yaw)) in posts.at.iter().enumerate().filter_map(|(captain, post)| Some((captain, (*post)?))) {
        if at.distance(camera.translation()) > PEOPLE {
            continue;
        }
        let turn = Quat::from_rotation_y(yaw);
        let own = |i: u32| *time + captain as f32 * 3.1 + i as f32 * 1.7;
        let (men, chief) = ([companies::man(captain, 1), companies::man(captain, 4)], companies::captain(captain));
        for (i, (place, (look, scale))) in [(Vec3::new(0.0, 0.0, 0.8), chief), (Vec3::new(-1.0, 0.0, 0.1), men[0]), (Vec3::new(1.0, 0.0, 0.1), men[1])].into_iter().enumerate() {
            crowd.people.push(Draw { at: at + turn * place, yaw, pose: Pose::Idle, phase: own(i as u32), look, scale, ..default() });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hired_captains_stand_apart_on_open_ground() {
        let mut world = World::new(1337, 0, 0);
        let none = places(&world, Vec2::ZERO, [false; CAPTAINS], |_| false);
        assert!(none.iter().all(Option::is_none));
        world.cheat(3, 0, 0);
        let hired = [true, false, false, true, false];
        let found = places(&world, Vec2::ZERO, hired, |_| false);
        assert_eq!(found.map(|place| place.is_some()), hired);
        let mut solid = crate::barriers::Barriers::default();
        solid.add_buildings(&world, Vec2::ZERO);
        let at: Vec<Vec2> = found.iter().flatten().map(|place| place.0).collect();
        assert!(at[0].distance(at[1]) > 4.0 && at.iter().all(|&at| !solid.block(at, 0.6)), "{at:?}");
    }
}
