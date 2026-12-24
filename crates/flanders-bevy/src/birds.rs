//! Birds (the browser's `birds.ts`): a few small flocks crossing the sky round the camera by
//! day, dark birds over the land and gulls over the water, beating their wings and now and
//! then gliding. Each flock flies straight across at its own height and pace and, once far
//! behind the view, comes in again from another side. Only a look: nothing here is game
//! state.

use bevy::{
    asset::RenderAssetUsages, light::NotShadowCaster, prelude::*,
    render::render_resource::PrimitiveTopology,
};

use crate::{atmosphere, camera::Orbit, scene::WorldScene, session::Session};

const FLOCKS: usize = 4;
const MAX_PER: usize = 10;
const RANGE: f32 = 260.0;
/// A flock never flies closer than this above the ground beneath it (only matters over mountains).
const CLEARANCE: f32 = 20.0;
/// How slowly a flock climbs over high ground, in seconds: it never follows every dip and bump.
const CLIMB_SECONDS: f32 = 5.0;

/// The altitude a flock flies at: its own height above the village ground (`datum`), lifted
/// only when the ground ahead gets within `CLEARANCE` of it, and eased so that it does not
/// follow the terrain. Valleys never pull it down.
fn cruise_altitude(datum: f32, height: f32, ground: Option<f32>, current: f32, dt: f32) -> f32 {
    let wanted = (datum + height).max(ground.map_or(f32::MIN, |g| g + CLEARANCE));
    if wanted >= current {
        current + (wanted - current) * (1.0 - (-dt / CLIMB_SECONDS).exp())
    } else {
        // coming down again after a ridge: just as gently, but never below the cruise height
        (current + (wanted - current) * (1.0 - (-dt / (CLIMB_SECONDS * 2.0)).exp()))
            .max(datum + height)
    }
}

pub(crate) struct BirdsPlugin;

impl Plugin for BirdsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn).add_systems(Update, fly);
    }
}

struct Flock {
    at: Vec2,
    height: f32,
    heading: Vec2,
    speed: f32,
    count: usize,
    gull: bool,
    seed: f32,
    /// Current flying altitude (world y of the flock), see `cruise_altitude`.
    altitude: f32,
}

#[derive(Resource)]
struct Sky {
    flocks: Vec<Flock>,
    seed: u32,
    dark: Handle<StandardMaterial>,
    white: Handle<StandardMaterial>,
}

impl Sky {
    fn random(&mut self) -> f32 {
        self.seed = self
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        self.seed as f32 / 4_294_967_296.0
    }

    /// A flock coming in from the edge of the range, heading across it (a little to one side
    /// of the centre); gulls where it comes in over water.
    fn spawn(&mut self, centre: Vec2, datum: f32, wet: &dyn Fn(Vec2) -> bool) -> Flock {
        let a = self.random() * std::f32::consts::TAU;
        let at = centre + Vec2::from_angle(a) * RANGE;
        let h = a + std::f32::consts::PI + (self.random() - 0.5);
        let gull = wet(at) && self.random() < 0.8;
        let height = 30.0 + self.random() * 30.0;
        let speed = if gull {
            5.0 + self.random() * 2.0
        } else {
            7.0 + self.random() * 4.0
        };
        let count = if gull {
            3 + (self.random() * 4.0) as usize
        } else {
            5 + (self.random() * (MAX_PER - 4) as f32) as usize
        };
        Flock {
            at,
            height,
            heading: Vec2::from_angle(h),
            speed,
            count: count.min(MAX_PER),
            gull,
            seed: self.random() * 100.0,
            altitude: datum + height,
        }
    }
}

/// One bird; its wings are children that beat about the body's long axis.
#[derive(Component)]
struct Bird(usize);

#[derive(Component)]
struct Wing(f32);

fn triangles(points: &[[f32; 3]]) -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points.to_vec());
    mesh.duplicate_vertices();
    mesh.compute_flat_normals();
    mesh
}

fn spawn(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if session.is_none() {
        return;
    }
    // a slim body along +z (the way it flies) and a small tail fan; span about 1.8 units
    let body = meshes.add(triangles(&[
        [0.0, 0.0, 0.55],
        [0.12, 0.0, 0.0],
        [0.0, 0.0, -0.5],
        [0.0, 0.0, 0.55],
        [0.0, 0.0, -0.5],
        [-0.12, 0.0, 0.0],
        [0.0, 0.0, -0.4],
        [0.16, 0.0, -0.68],
        [-0.16, 0.0, -0.68],
    ]));
    // a wing from its root (at the origin) out to +x, a little swept back
    let wing = meshes.add(triangles(&[
        [0.0, 0.0, 0.18],
        [0.8, 0.0, -0.12],
        [0.0, 0.0, -0.18],
    ]));
    let feathers = |colour: Color| StandardMaterial {
        base_color: colour,
        perceptual_roughness: 0.9,
        double_sided: true,
        cull_mode: None,
        ..default()
    };
    let dark = materials.add(feathers(Color::srgb_u8(0x2b, 0x2a, 0x2e)));
    let white = materials.add(feathers(Color::srgb_u8(0xe9, 0xec, 0xe8)));
    for i in 0..FLOCKS * MAX_PER {
        commands
            .spawn((
                Bird(i),
                Mesh3d(body.clone()),
                MeshMaterial3d(dark.clone()),
                Transform::IDENTITY,
                Visibility::Hidden,
                NotShadowCaster,
            ))
            .with_children(|bird| {
                for side in [1.0f32, -1.0] {
                    bird.spawn((
                        Wing(side),
                        Mesh3d(wing.clone()),
                        MeshMaterial3d(dark.clone()),
                        Transform::from_xyz(side * 0.1, 0.0, 0.0)
                            .with_scale(Vec3::new(side, 1.0, 1.0)),
                        NotShadowCaster,
                    ));
                }
            });
    }
    commands.insert_resource(Sky {
        flocks: Vec::new(),
        seed: 1234,
        dark,
        white,
    });
}

#[allow(clippy::type_complexity)]
fn fly(
    prefs: Res<crate::settings::Prefs>,
    time: Res<crate::simclock::SimClock>,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    orbit: Option<Single<&Orbit>>,
    sky: Option<ResMut<Sky>>,
    mut birds: Query<
        (
            &Bird,
            &mut Transform,
            &mut Visibility,
            &mut MeshMaterial3d<StandardMaterial>,
            &Children,
        ),
        Without<Wing>,
    >,
    mut wings: Query<(&Wing, &mut Transform, &mut MeshMaterial3d<StandardMaterial>), Without<Bird>>,
) {
    let (Some(session), Some(orbit), Some(mut sky)) = (session, orbit, sky) else {
        return;
    };
    let ground = scene.ground();
    // one constant altitude reference per village: birds fly at the same height whatever the
    // land below them does
    let datum = scene.centre_height();
    let centre = orbit.centre().xz();
    let night = atmosphere::sun_at(atmosphere::day_phase(session.world().tick(), 0.0)).night;
    // the birds roost after dusk
    if night >= 0.5 || !prefs.figures {
        for (_, _, mut visibility, ..) in &mut birds {
            *visibility = Visibility::Hidden;
        }
        return;
    }
    let wet = |at: Vec2| ground.height(at).is_some_and(|h| h < 0.0);
    if sky.flocks.is_empty() {
        for _ in 0..FLOCKS {
            let mut flock = sky.spawn(centre, datum, &wet);
            let back = sky.random() * RANGE * 1.6;
            flock.at += flock.heading * back;
            sky.flocks.push(flock);
        }
    }
    let dt = time.delta_secs().min(0.1);
    let seconds = time.elapsed_secs();
    for k in 0..FLOCKS {
        let flock = &mut sky.flocks[k];
        flock.at += flock.heading * flock.speed * dt;
        flock.altitude = cruise_altitude(
            datum,
            flock.height,
            ground.height(flock.at),
            flock.altitude,
            dt,
        );
        let away = flock.at - centre;
        // gone far past the view: start again from another side
        if away.length() > RANGE * 1.15 && away.dot(flock.heading) > 0.0 {
            let next = sky.spawn(centre, datum, &wet);
            sky.flocks[k] = next;
        }
    }
    let (dark, white) = (sky.dark.clone(), sky.white.clone());
    for (bird, mut transform, mut visibility, mut material, children) in &mut birds {
        let (k, i) = (bird.0 / MAX_PER, bird.0 % MAX_PER);
        let flock = &sky.flocks[k];
        if i >= flock.count {
            *visibility = Visibility::Hidden;
            continue;
        }
        *visibility = Visibility::Inherited;
        // a loose V: each bird a row back and to one side, drifting a little in and out of place
        let row = i.div_ceil(2) as f32;
        let side = if i == 0 {
            0.0
        } else if i % 2 == 1 {
            1.0
        } else {
            -1.0
        };
        let w = seconds * 0.6 + flock.seed + i as f32 * 1.7;
        let back = row * 2.2 + w.sin() * 0.5;
        let out = side * row * 1.9 + (w * 0.8).cos() * 0.4;
        let sideways = Vec2::new(flock.heading.y, -flock.heading.x);
        let at = flock.at - flock.heading * back + sideways * out;
        let y = flock.altitude
            + (w * 1.3).sin() * 0.6
            + if flock.gull { 0.0 } else { row * 0.3 };
        let yaw = flock.heading.x.atan2(flock.heading.y);
        *transform = Transform::from_xyz(at.x, y, at.y)
            .with_rotation(Quat::from_euler(
                EulerRot::YXZ,
                yaw,
                0.0,
                (w * 0.9).sin() * 0.15,
            ))
            .with_scale(Vec3::splat(if flock.gull { 1.25 } else { 1.0 }));
        let colour = if flock.gull { &white } else { &dark };
        if material.0 != *colour {
            material.0 = colour.clone();
        }
        // each bird beats its wings at its own phase, now and then holding them out to glide
        let phase = at.dot(Vec2::new(0.37, 0.61));
        let beat = (seconds * 9.0 + phase * 6.0).sin();
        let glide = atmosphere::smooth(0.3, 0.8, (seconds * 0.7 + phase).sin());
        let lift = beat * 0.55 * (1.0 - glide) + 0.08 * glide;
        for child in children {
            if let Ok((wing, mut wing_transform, mut wing_material)) = wings.get_mut(*child) {
                wing_transform.rotation = Quat::from_rotation_z(wing.0 * lift.atan2(0.8));
                if wing_material.0 != *colour {
                    wing_material.0 = colour.clone();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fly a flock across terrain of the given heights, one sample per second.
    fn fly_over(heights: &[f32]) -> Vec<f32> {
        let (datum, height) = (6.0, 40.0);
        let mut altitude = datum + height;
        heights
            .iter()
            .map(|&ground| {
                altitude = cruise_altitude(datum, height, Some(ground), altitude, 1.0);
                altitude
            })
            .collect()
    }

    #[test]
    fn valleys_and_low_land_do_not_lower_the_flock() {
        // sea level, a valley, then flat land: still the village datum + height
        for altitude in fly_over(&[0.0, -5.0, -5.0, 2.0, 6.0, 0.0]) {
            assert!((altitude - 46.0).abs() < 1e-4, "{altitude}");
        }
    }

    #[test]
    fn unknown_ground_keeps_the_altitude() {
        let altitude = cruise_altitude(6.0, 40.0, None, 46.0, 0.016);
        assert!((altitude - 46.0).abs() < 1e-4);
    }

    #[test]
    fn a_ridge_lifts_the_flock_smoothly_and_it_settles_back() {
        let mut ground = vec![5.0; 5];
        ground.extend([70.0; 25]);
        ground.extend([5.0; 60]);
        let path = fly_over(&ground);
        let top = path.iter().copied().fold(f32::MIN, f32::max);
        assert!(top > 80.0, "cleared the ridge: {top}");
        assert!(top <= 90.5, "never overshoots the clearance: {top}");
        assert!(path.windows(2).all(|w| (w[1] - w[0]).abs() < 8.0), "no jumps");
        assert!((path[path.len() - 1] - 46.0).abs() < 1.0, "back at cruise height");
        assert!(path.iter().all(|a| *a >= 46.0 - 1e-4));
    }
}
