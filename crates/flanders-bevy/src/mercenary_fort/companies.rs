//! Who lives in the fortress of the free companies: a guard on the walls and at the gate, and in each yard the captain with some of his men, as long as he serves nobody. When he does, his yard
//! is empty and his banner is not on his tower: he took it along.

use std::f32::consts::{PI, TAU};

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use game_core::mercenaries::{BOAR, CAPTAINS, FERRAN, GENOA, GRIET, NOBODY, WHITE};

use super::{Ground, PATH, WALK, arms, mast, yards};
use crate::{
    atmosphere::SceneMotion,
    figure::{Crowd, Draw, FillCrowd, Look, Pose, hat, steps, tool},
    scene::WorldScene,
    session::Session,
    simclock::SimClock,
    tourney::{DARK, dice},
    wardrobe::Wear,
};

const PEOPLE: f32 = 300.0;
const FLAGS: f32 = 1300.0;
/// How large a banner is, and in how many strips it waves.
const CLOTH: Vec2 = Vec2::new(4.6, 3.3);
const STRIPS: usize = 9;

pub(super) struct CompaniesPlugin;

impl Plugin for CompaniesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (live.in_set(FillCrowd), fly));
    }
}

/// The banner of a captain; these take turns so that it waves.
#[derive(Component)]
struct Banner {
    captain: usize,
}

/// A cloth that hangs from its pole at x = 0 and waves away from it.
fn cloth(at: f32) -> Mesh {
    let (mut positions, mut normals, mut uvs, mut indices) = (vec![], vec![], vec![], vec![]);
    for k in 0..=STRIPS {
        let u = k as f32 / STRIPS as f32;
        let wave = |u: f32| (at + u * 5.2).sin() * 0.34 * u;
        let slope = (wave(u + 0.01) - wave(u - 0.01)) / 0.02 / CLOTH.x;
        let normal = Vec3::new(-slope, 0.0, 1.0).normalize();
        for v in [0.0f32, 1.0] {
            // (its end hangs a little lower)
            positions.push([u * CLOTH.x, -v * CLOTH.y - 0.3 * u * u, wave(u)]);
            normals.push(normal.to_array());
            uvs.push([u, v]);
        }
        if k < STRIPS {
            let i = 2 * k as u32;
            indices.extend([i, i + 1, i + 2, i + 1, i + 3, i + 2]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices))
}

const WAVES: usize = 12;

/// The cloth in all its waves.
pub(super) fn waves(meshes: &mut Assets<Mesh>) -> Vec<Handle<Mesh>> {
    (0..WAVES).map(|k| meshes.add(cloth(-(k as f32) * TAU / WAVES as f32))).collect()
}

pub(super) fn banner_material(captain: usize, images: &mut Assets<Image>) -> StandardMaterial {
    StandardMaterial { base_color_texture: Some(images.add(arms::image(captain, 224, 160))), perceptual_roughness: 0.9, double_sided: true, cull_mode: None, ..default() }
}

/// Hoists the banners once the land is there, takes down those of captains who have gone, and lets the others wave.
#[allow(clippy::too_many_arguments)]
fn fly(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    scene: Option<Res<WorldScene>>,
    motion: Res<SceneMotion>,
    camera: Single<&Transform, (With<Camera3d>, Without<Banner>)>,
    (mut meshes, mut materials, mut images): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>, ResMut<Assets<Image>>),
    mut waves: Local<Vec<Handle<Mesh>>>,
    mut banners: Query<(&Banner, &mut Mesh3d, &mut Transform, &mut Visibility)>,
) {
    let (Some(session), Some(scene)) = (session, scene) else { return };
    if session.fortress().is_none() {
        return;
    }
    if waves.is_empty() {
        *waves = self::waves(&mut meshes);
    }
    if banners.is_empty() {
        let fort = game_core::mercenary_fort(session.world().map_seed());
        let origin = scene.ground().origin();
        let ground = Ground { gate: fort.gate };
        for captain in 0..CAPTAINS {
            let foot = ground.tower(captain).translation + Vec3::new(fort.at.0 - origin.x, fort.floor + mast(captain) + 6.7, fort.at.1 - origin.y);
            let material = banner_material(captain, &mut images);
            commands.spawn((Name::new("A captain's banner"), Banner { captain }, Mesh3d(waves[captain].clone()), MeshMaterial3d(materials.add(material)), Transform::from_translation(foot), Visibility::Hidden));
        }
        return;
    }
    let t = motion.elapsed_seconds();
    for (banner, mut mesh, mut place, mut visibility) in &mut banners {
        let home = session.world().mercs().posts[banner.captain].lord == NOBODY;
        let shown = home && camera.translation.distance(place.translation) < FLAGS;
        visibility.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
        if !shown {
            continue;
        }
        let own = banner.captain as f32;
        let wave = &waves[(t * 7.0 + own * 3.0) as usize % WAVES];
        if mesh.0 != *wave {
            mesh.0 = wave.clone();
        }
        place.rotation = Quat::from_rotation_y(-0.6 + 0.12 * (t * 0.7 + own).sin());
    }
}

/// How a captain looks, and how tall he is.
pub(crate) fn captain(k: usize) -> (Look, f32) {
    match k {
        BOAR => (Look { body: 0x6e1f18, legs: 0x2e2622, skin: 0xd99a78, hat: Some(hat::KETTLE), tool: tool::GOEDENDAG, wear: Wear::Jack, armor: true, who: 11, ..default() }, 1.13),
        GENOA => (Look { body: 0xb02a22, legs: 0x2f2c36, skin: 0xc99668, hat: Some(hat::FELT), cap: 0x2a2a30, tool: tool::CROSSBOW, wear: Wear::Jerkin, over: 0x3a2c22, who: 38, ..default() }, 1.02),
        WHITE => (Look { body: 0xf0ece2, legs: 0x8a8d92, skin: 0xe8bd9a, hat: Some(hat::COIF), tool: tool::SWORD, wear: Wear::Knight, armor: true, shield: Some((1, 0xf0ece2)), arms: 0, who: 5, ..default() }, 1.05),
        GRIET => (Look { body: 0x9a3a24, legs: 0x5a4632, skin: 0xe0b08c, hat: Some(hat::HOOD), cap: 0x3a4a5a, tool: tool::HAMMER, dress: true, wear: Wear::Apron, over: 0x4a3626, who: 24, ..default() }, 1.0),
        _ => (Look { body: 0x8a6a44, legs: 0xb98a62, skin: 0xb98a62, tool: tool::SPEAR, wear: Wear::Jerkin, over: 0x5a4028, who: 47, ..default() }, 0.99),
    }
}

/// One of his men.
pub(crate) fn man(k: usize, i: u32) -> (Look, f32) {
    let skin = [0xe0b48c, 0xd09a70, 0xecc8a4][i as usize % 3];
    let who = 60 + (dice(i, 7, k as u32) % 180) as u8;
    let look = match k {
        BOAR => Look { body: [0x7a4a30, 0x5a4a3a, 0x6e2a20][i as usize % 3], legs: 0x3a3028, hat: Some([hat::KETTLE, hat::COIF][i as usize % 2]), tool: tool::SPEAR, wear: Wear::Gambeson, ..default() },
        GENOA => Look { body: [0xd8d0be, 0xb02a22][i as usize % 2], legs: 0x3a3440, hat: Some([hat::KETTLE, hat::CAP][i as usize % 2]), tool: tool::CROSSBOW, wear: Wear::Jack, ..default() },
        WHITE => Look { body: 0xeae6da, legs: 0x7a7d84, hat: Some(hat::HELM), tool: tool::SWORD, wear: Wear::Knight, armor: true, shield: Some((1, 0xeae6da)), arms: 0, ..default() },
        GRIET => Look { body: [0x5a6a7a, 0x8a6a3a, 0x7a3a2a][i as usize % 3], legs: 0x4a3a2a, hat: Some([hat::COIF, hat::HOOD][i as usize % 2]), tool: tool::HAMMER, wear: Wear::Apron, ..default() },
        _ => Look { body: [0x8a6a44, 0x74583a, 0x9a7a50][i as usize % 3], legs: skin, tool: tool::SPEAR, wear: Wear::Jerkin, over: 0x5a4028, ..default() },
    };
    (Look { skin, who, ..look }, 0.97 + 0.07 * (dice(i, 8, k as u32) & 255) as f32 / 255.0)
}

/// Everybody in the fortress, from its middle, at time `t`. `home`: which captains are there.
fn people(ground: Ground, t: f32, light: bool, home: [bool; CAPTAINS]) -> Vec<Draw> {
    let mut out: Vec<Draw> = Vec::with_capacity(60);
    let ground_at = |x: f32, z: f32| Vec3::new(x, 0.0, z);
    // the guard: two at the gate, and one who walks up and down each wall
    let gate = ground.wall(0);
    for side in [-1.0f32, 1.0] {
        let look = man(BOAR, if side > 0.0 { 1 } else { 2 });
        out.push(Draw { at: gate.transform_point(ground_at(side * 2.5, 7.0)), yaw: facing_of(&gate, Vec2::Y), phase: t + side, look: look.0, scale: look.1, ..default() });
    }
    for k in 1..CAPTAINS {
        let long = 15.5f32;
        let pace = 1.0 + 0.1 * k as f32;
        let gone = t * pace + 17.0 * k as f32;
        let lap = gone.rem_euclid(4.0 * long);
        let (x, way) = if lap < 2.0 * long { (lap - long, 1.0) } else { (3.0 * long - lap, -1.0) };
        let (look, scale) = man([GENOA, FERRAN][k % 2], 20 + k as u32);
        let to = facing_of(&ground.wall(k), Vec2::new(way, 0.0));
        let at = ground.wall(k).transform_point(Vec3::new(x, WALK, (PATH.0 + PATH.1) * 0.5));
        out.push(Draw { at, yaw: to, pose: Pose::Walk, phase: gone * steps(false, pace), speed: pace, look, scale, ..default() });
    }
    let mut put = |frame: &Transform, at: Vec3, way: Vec2, pose: Pose, (look, scale): (Look, f32), phase: f32| {
        out.push(Draw { at: frame.transform_point(at), yaw: facing_of(frame, way), pose, phase, look, scale, ..default() });
    };
    let mut rider = None;
    let seat = |(look, scale): (Look, f32)| (Look { tool: 0, shield: None, ..look }, scale);
    for k in (0..CAPTAINS).filter(|&k| home[k]) {
        let yard = ground.yard(k);
        let own = |i: u32| t + i as f32 * 1.7;
        match k {
            BOAR => {
                put(&yard, ground_at(-2.3, -2.4), Vec2::new(0.8, 0.6), if (t * 0.23).sin() > 0.93 { Pose::Cheer } else { Pose::Idle }, captain(k), own(0));
                for (n, x) in yards::TABLES.into_iter().enumerate() {
                    for (j, (side, z)) in [(-1.0f32, -0.9), (1.0, 0.1), (-1.0, 0.9), (1.0, -1.2)].into_iter().enumerate() {
                        let i = (n * 4 + j) as u32;
                        if light || i % 3 == 0 {
                            put(&yard, Vec3::new(x + side * 0.95, 0.03, yards::TABLE.0 + z), Vec2::new(-side, 0.0), Pose::Sit, seat(man(k, i)), own(i));
                        }
                    }
                }
                if light {
                    for (j, x) in [-1.1f32, 1.1].into_iter().enumerate() {
                        put(&yard, ground_at(x, 4.2), Vec2::new(0.0, -1.0), Pose::Fight, man(k, 12 + j as u32), own(j as u32 * 2));
                    }
                }
            }
            GENOA => {
                for (j, x) in yards::TARGETS.into_iter().enumerate() {
                    if light {
                        put(&yard, ground_at(x + 0.35, yards::PAVISES - 1.25), Vec2::new(0.0, 1.0), if j == 1 { Pose::Idle } else { Pose::Fight }, man(k, j as u32), own(j as u32));
                    }
                }
                put(&yard, ground_at(4.2, -4.4), Vec2::new(-1.0, 0.7), Pose::Idle, captain(k), own(4));
                put(&yard, ground_at(6.9, -2.4), Vec2::new(-1.0, 0.0), Pose::Idle, man(k, 5), own(5));
            }
            WHITE => {
                put(&yard, ground_at(1.4, 2.6), Vec2::new(-0.35, -1.0), Pose::Idle, captain(k), own(0));
                for (j, x) in [-6.6f32, 6.8].into_iter().enumerate() {
                    put(&yard, ground_at(x, 0.4), Vec2::new(-x.signum() * 0.4, -1.0), Pose::Idle, man(k, j as u32), own(j as u32 + 1));
                }
                if light {
                    // round the post at a canter, the lance down where the shield is
                    let (radius, pace) = (3.3, 4.2);
                    let a = t * pace / radius;
                    let at = yards::QUINTAIN + Vec3::new(a.cos(), 0.0, a.sin()) * radius;
                    let near = ((a - PI * 0.86).sin() * 0.5 + 0.5).powi(3);
                    let (look, scale) = man(k, 3);
                    let look = Look { mounted: true, tool: tool::LANCE, hat: Some(hat::GREAT), coat: 0xc9c2b4, ..look };
                    let way = facing_of(&yard, Vec2::new(-a.sin(), a.cos()));
                    rider = Some(Draw { at: yard.transform_point(at), yaw: way, pose: Pose::Joust, phase: a * radius * steps(true, pace), speed: pace, look, scale, swing: Some(near) });
                }
            }
            GRIET => {
                put(&yard, ground_at(2.7, 0.6), Vec2::new(1.0, 0.1), Pose::Idle, captain(k), own(0));
                for (j, (x, z, way)) in [(-0.6f32, 2.9, (-1.0f32, -0.2f32)), (-4.6, -0.6, (1.0, 0.1)), (4.5, 5.0, (-1.0, 0.4))].into_iter().enumerate() {
                    if light {
                        put(&yard, ground_at(x, z), Vec2::from(way), Pose::Work, man(k, j as u32), own(j as u32 + 1));
                    }
                }
                // and one with the great gun, who shows her to whoever comes by
                let (look, scale) = man(k, 7);
                put(&ground.gun(), Vec3::new(-1.55, 0.45, 0.2), Vec2::new(0.3, 1.0), Pose::Idle, (Look { tool: tool::TORCH, ..look }, scale), own(9));
            }
            _ => {
                for j in 0..5u32 {
                    let a = 0.5 + (j / 2) as f32 * TAU / 3.0 + [-0.22, 0.22][j as usize % 2];
                    let at = yards::FIRE + Vec3::new(a.sin(), 0.0, a.cos()) * 2.62;
                    put(&yard, at, Vec2::new(-a.sin(), -a.cos()), Pose::Sit, seat(man(k, j)), own(j));
                }
                put(&yard, ground_at(-2.2, 3.1), Vec2::new(0.4, -1.0), Pose::Idle, captain(k), own(6));
                put(&yard, ground_at(3.4, 0.4), Vec2::new(-1.0, -0.4), Pose::Idle, man(k, 7), own(7));
            }
        }
    }
    out.extend(rider);
    out
}

/// Which way somebody looks who looks this way in a frame.
fn facing_of(frame: &Transform, way: Vec2) -> f32 {
    let way = frame.rotation * Vec3::new(way.x, 0.0, way.y);
    way.x.atan2(way.z)
}

fn live(
    session: Option<NonSend<Session>>,
    scene: Option<Res<WorldScene>>,
    (clock, climate): (Res<SimClock>, Res<SceneMotion>),
    camera: Single<&GlobalTransform, With<Camera3d>>,
    mut crowd: ResMut<Crowd>,
    mut time: Local<f32>,
) {
    let (Some(session), Some(scene)) = (session, scene) else { return };
    if session.fortress().is_none() {
        return;
    }
    let fort = game_core::mercenary_fort(session.world().map_seed());
    let origin = scene.ground().origin();
    let middle = Vec3::new(fort.at.0 - origin.x, fort.floor, fort.at.1 - origin.y);
    if camera.translation().distance(middle) > PEOPLE {
        return;
    }
    *time = (*time + clock.delta_secs().clamp(0.0, 0.1)) % 40_000.0;
    let home = session.world().mercs().posts.map(|post| post.lord == NOBODY);
    let all = people(Ground { gate: fort.gate }, *time, climate.night() < DARK, home);
    crowd.people.extend(all.into_iter().map(|draw| Draw { at: draw.at + middle, ..draw }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_stands_in_a_wall_a_table_or_the_fire() {
        let gate = 0.7;
        let fort = super::super::FortWalk::whole(Vec2::ZERO, 0.0, gate);
        for step in 0..160 {
            for light in [true, false] {
                let all = people(Ground { gate }, step as f32 * 0.9, light, [true; CAPTAINS]);
                assert!((20..60).contains(&all.len()), "{}", all.len());
                for draw in all.iter().filter(|draw| draw.pose != Pose::Sit && (draw.at.y - 0.45).abs() > 0.01) {
                    let room = if draw.look.mounted { 0.55 } else { 0.22 };
                    assert!(!fort.walls.block(draw.at.xz(), room), "{:?} at {} ({step})", draw.look, draw.at);
                    assert!((draw.at.y - fort.floor(draw.at.xz()).unwrap_or(0.0)).abs() < 0.01, "{}", draw.at);
                }
            }
        }
        // the yard of a captain who serves somebody is empty
        let some = people(Ground { gate }, 3.0, true, [false; CAPTAINS]);
        assert_eq!(some.len(), 2 + CAPTAINS - 1);
    }
}
