//! What comes from heaven, to be seen (session/faith.rs tells where): lightning out of a clear sky, burning stones that
//! fall on the roofs, and a shaft of light over a village that was blessed.

use bevy::{asset::RenderAssetUsages, light::NotShadowCaster, mesh::PrimitiveTopology, prelude::*};

use crate::{
    audio::{Sfx, Sound},
    effects::Effects,
    scene::WorldScene,
    session::{Session, faith::Sign},
};

pub(crate) struct FaithSignsPlugin;

impl Plugin for FaithSignsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, prepare).add_systems(Update, (send, fall, fade).chain());
    }
}

/// Seconds between one bolt or stone and the next, how long a stone falls, and from how high.
const APART: f32 = 0.42;
/// Pieces of a bolt.
const STEPS: usize = 24;
const FALLS: f32 = 1.5;
const HIGH: f32 = 110.0;
/// How long a bolt is seen, and the light of a blessing.
const BOLT: f32 = 0.55;
const LIGHT: f32 = 7.0;
/// Heard no farther than this.
const HEARD: f32 = 700.0;

#[derive(Resource)]
struct SignArt {
    bolt: Handle<StandardMaterial>,
    stone: Handle<StandardMaterial>,
    light: Handle<StandardMaterial>,
    ball: Handle<Mesh>,
    shaft: Handle<Mesh>,
}

/// A sign that waits for its moment.
#[derive(Component)]
struct Due {
    sign: Sign,
    at: f32,
}

/// A burning stone on its way down.
#[derive(Component)]
struct Falling {
    from: Vec3,
    to: Vec3,
    born: f32,
}

/// Something that is seen for a moment.
#[derive(Component)]
struct Passing {
    born: f32,
    lasts: f32,
    glow: f32,
}

/// A shaft that is bright in the middle and gone at the edge and at both ends: two sheets across each other.
fn shaft() -> Mesh {
    let (mut positions, mut colours, mut indices) = (Vec::new(), Vec::new(), Vec::<u32>::new());
    let rows = [(0.0, 0.9, 0.0), (0.05, 0.92, 0.25), (0.25, 0.95, 0.19), (0.7, 1.1, 0.09), (1.0, 1.25, 0.0)];
    for sheet in 0..4 {
        let across = Vec2::from_angle(sheet as f32 * std::f32::consts::FRAC_PI_4);
        let first = positions.len() as u32;
        for (up, wide, strength) in rows {
            for side in [-1.0, -0.45, 0.0, 0.45, 1.0_f32] {
                let at = across * side * wide;
                positions.push([at.x, up, at.y]);
                let edge = 1.0 - side.abs();
                colours.push([1.0, 1.0, 1.0, strength * edge]);
            }
        }
        for row in 0..rows.len() as u32 - 1 {
            for column in 0..4 {
                let a = first + row * 5 + column;
                indices.extend([a, a + 1, a + 6, a, a + 6, a + 5]);
            }
        }
    }
    let count = positions.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; count])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
        .with_inserted_indices(bevy::mesh::Indices::U32(indices))
}

/// A jagged line from the sky to the ground with two branches, as thick as asked: each piece is a thin pillar.
fn bolt(thick: f32, turn: f32) -> Mesh {
    let mut pieces: Vec<(Vec3, Vec3, f32)> = Vec::new();
    let mut prior = Vec3::Y * HIGH;
    // (a number between -1 and 1 that is as good as thrown)
    let thrown = |i: f32| ((i * 12.9898 + turn).sin() * 43758.547).rem_euclid(2.0) - 1.0;
    for step in 1..=STEPS {
        let i = step as f32;
        let left = 1.0 - i / STEPS as f32;
        let aside = Vec3::new(thrown(i), 0.0, thrown(i + 40.0)) * (6.5 * left.sqrt()).min(5.0);
        let next = Vec3::Y * HIGH * left + aside;
        pieces.push((prior, next, thick * (0.6 + 0.6 * left)));
        if [6, 11, 16].contains(&step) {
            let branch = next + Vec3::new(9.0 * (i * 2.9 + turn).sin(), -13.0, 9.0 * (turn + i).cos());
            pieces.push((next, branch, thick * 0.5));
            pieces.push((branch, branch + Vec3::new(3.0 * (i + turn).cos(), -8.0, 3.0), thick * 0.3));
        }
        prior = next;
    }
    let mut positions = Vec::new();
    for (a, b, thick) in pieces {
        let along = (b - a).normalize_or(Vec3::NEG_Y);
        let (u, v) = along.any_orthonormal_pair();
        let ring = |at: Vec3, k: usize| (at + (u * [1.0, -0.5, -0.5][k % 3] + v * [0.0, 0.87, -0.87][k % 3]) * thick).to_array();
        for k in 0..3 {
            positions.extend([ring(a, k), ring(b, k), ring(b, k + 1), ring(a, k), ring(b, k + 1), ring(a, k + 1)]);
        }
    }
    let count = positions.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; count])
}

fn prepare(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let glowing = |colour: Color| StandardMaterial { base_color: colour, unlit: true, cull_mode: None, fog_enabled: false, ..default() };
    commands.insert_resource(SignArt {
        bolt: materials.add(glowing(Color::linear_rgb(5.0, 6.5, 11.0))),
        stone: materials.add(glowing(Color::linear_rgb(2.6, 0.62, 0.06))),
        light: materials.add(StandardMaterial { alpha_mode: AlphaMode::Add, ..glowing(Color::linear_rgba(1.5, 1.18, 0.62, 1.0)) }),
        ball: meshes.add(Sphere::new(1.0).mesh().ico(2).expect("a small sphere")),
        shaft: meshes.add(shaft()),
    });
}

/// Where a sign comes down.
fn place(sign: Sign) -> Vec2 {
    match sign {
        Sign::Bolt(at) | Sign::Flames(at) | Sign::Light(at) => at,
    }
}

fn send(
    mut commands: Commands,
    session: Option<NonSendMut<Session>>,
    scene: Res<WorldScene>,
    art: Res<SignArt>,
    time: Res<crate::simclock::SimClock>,
    mut meshes: ResMut<Assets<Mesh>>,
    camera: Option<Single<&GlobalTransform, With<Camera3d>>>,
    mut audio: Option<ResMut<Sound>>,
    due: Query<(Entity, &Due)>,
) {
    let (Some(mut session), Some(camera)) = (session, camera) else { return };
    let now = time.elapsed_secs();
    // (looked at first: to take them is a change of the session)
    if session.has_signs() {
        for (k, sign) in session.take_signs().into_iter().enumerate() {
            commands.spawn(Due { sign, at: now + 0.25 + k as f32 * APART });
        }
    }
    let ground = scene.ground();
    let eye = camera.translation();
    for (entity, waiting) in &due {
        if now < waiting.at {
            continue;
        }
        commands.entity(entity).despawn();
        let at = place(waiting.sign) - ground.origin();
        let Some(height) = ground.height_afar(at) else { continue };
        let foot = Vec3::new(at.x, height + 1.5, at.y);
        let away = eye.distance(foot);
        match waiting.sign {
            Sign::Bolt(_) => {
                // (as thick on the screen from near by as from high up)
                let mesh = meshes.add(bolt((away * 0.0022).clamp(0.16, 2.2), at.x * 0.7 + at.y));
                let passing = |glow| Passing { born: now, lasts: BOLT, glow };
                commands.spawn((passing(0.0), Mesh3d(mesh), MeshMaterial3d(art.bolt.clone()), Transform::from_translation(foot), NotShadowCaster));
                let light = PointLight { intensity: 0.0, range: 130.0, color: Color::srgb(0.71, 0.84, 1.0), ..default() };
                commands.spawn((passing(6_000_000.0), light, Transform::from_translation(foot + Vec3::Y * 22.0)));
                if away < HEARD && let Some(audio) = &mut audio {
                    audio.play(Sfx::Thunder);
                }
            }
            Sign::Flames(_) => {
                let from = foot + Vec3::new(46.0, HIGH, -30.0);
                let size = (away * 0.004).clamp(0.55, 2.4);
                commands.spawn((
                    Falling { from, to: foot, born: now },
                    Mesh3d(art.ball.clone()),
                    MeshMaterial3d(art.stone.clone()),
                    Transform::from_translation(from).with_scale(Vec3::splat(size)),
                    NotShadowCaster,
                ));
            }
            Sign::Light(_) => {
                commands.spawn((
                    Passing { born: now, lasts: LIGHT, glow: 0.0 },
                    Mesh3d(art.shaft.clone()),
                    MeshMaterial3d(art.light.clone()),
                    Transform::from_translation(foot - Vec3::Y * 2.0).with_scale(Vec3::new(0.0, 150.0, 0.0)),
                    NotShadowCaster,
                ));
                if away < HEARD && let Some(audio) = &mut audio {
                    audio.play(Sfx::Bell);
                }
            }
        }
    }
}

fn fall(
    mut commands: Commands,
    time: Res<crate::simclock::SimClock>,
    mut effects: ResMut<Effects>,
    mut stones: Query<(Entity, &Falling, &mut Transform)>,
    camera: Option<Single<&GlobalTransform, With<Camera3d>>>,
    mut audio: Option<ResMut<Sound>>,
) {
    let now = time.elapsed_secs();
    for (entity, stone, mut transform) in &mut stones {
        let part = (now - stone.born) / FALLS;
        if part < 1.0 {
            transform.translation = stone.from.lerp(stone.to, part * part.sqrt());
            effects.trail(transform.translation, true);
            continue;
        }
        effects.burst(stone.to, true);
        effects.collapse(stone.to - Vec3::Y * 1.5, 3.0);
        if camera.as_ref().is_some_and(|camera| camera.translation().distance(stone.to) < HEARD)
            && let Some(audio) = &mut audio
        {
            audio.play(Sfx::Slam);
        }
        commands.entity(entity).despawn();
    }
}

fn fade(
    mut commands: Commands,
    time: Res<crate::simclock::SimClock>,
    mut passing: Query<(Entity, &Passing, &mut Visibility, &mut Transform, Option<&mut PointLight>)>,
) {
    let now = time.elapsed_secs();
    for (entity, sign, mut visibility, mut transform, light) in &mut passing {
        let age = now - sign.born;
        if age >= sign.lasts {
            commands.entity(entity).despawn();
            continue;
        }
        if sign.lasts == LIGHT {
            // (it opens slowly and closes again)
            let open = (age / 1.4).min(1.0) * ((sign.lasts - age) / 2.2).min(1.0);
            let wide = 13.0 * open * open * (3.0 - 2.0 * open);
            transform.scale = Vec3::new(wide, 150.0, wide);
            continue;
        }
        // (it flickers: lit, gone, and lit again)
        let lit = !(0.14..0.2).contains(&age) && !(0.31..0.36).contains(&age);
        visibility.set_if_neq(if lit { Visibility::Inherited } else { Visibility::Hidden });
        if let Some(mut light) = light {
            light.intensity = if lit { sign.glow * (1.0 - age / sign.lasts) } else { 0.0 };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bolt_reaches_the_ground_and_the_light_ends_in_the_sky() {
        let read = |mesh: &Mesh| match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
            Some(bevy::mesh::VertexAttributeValues::Float32x3(all)) => all.iter().map(|p| p[1]).fold((f32::MAX, f32::MIN), |(low, high), y| (low.min(y), high.max(y))),
            _ => panic!("no positions"),
        };
        let (low, high) = read(&bolt(0.5, 1.0));
        assert!(low.abs() < 1.0 && high > HIGH - 1.0, "{low} {high}");
        assert_eq!(read(&shaft()), (0.0, 1.0));
    }
}
