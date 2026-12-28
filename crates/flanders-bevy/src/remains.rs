//! What the dead leave behind (tools/assets/src/render/remains.ts and `decay` in fight.ts), soldiers and
//! animals alike: blood that spreads and dries, then bones, until after a minute or so the ground
//! has taken it all. Only a look. In the blood and gore mode (gore.rs) everything lies there much longer, and every
//! wound leaves its own marks.

use std::f32::consts::{PI, TAU};

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{figure::Geo, scene::WorldScene, simclock::SimClock, wildlife::Wildlife};

/// Seconds after death when each stage ends: fresh, rotting (the ribs show), a skeleton, gone.
pub(crate) struct Pace {
    fresh: f32,
    pub rotten: f32,
    skeleton: f32,
    end: f32,
}

const BRIEF: Pace = Pace { fresh: 12.0, rotten: 35.0, skeleton: 60.0, end: 75.0 };
/// (a day of the village lasts eight minutes)
const GORY: Pace = Pace { fresh: 286.0, rotten: 300.0, skeleton: 540.0, end: 600.0 };

pub(crate) fn pace(gore: bool) -> &'static Pace {
    if gore { &GORY } else { &BRIEF }
}

const MOST: usize = 160;
/// The most splashes of blood on the ground, and how long one stays.
const SPLASHES: usize = 260;
const DRY: f32 = 420.0;
/// Seconds after which blood on the ground has the next of its colours.
const SHADES: [f32; 3] = [30.0, 100.0, 240.0];

pub(crate) struct RemainsPlugin;

impl Plugin for RemainsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Fallen>()
            .add_systems(Startup, prepare)
            .add_systems(Update, lay);
    }
}

/// The soldiers who fell, in scene coordinates.
#[derive(Resource, Default)]
pub(crate) struct Fallen {
    dead: Vec<Dead>,
    splashes: Vec<Splash>,
}

/// Blood on the ground (the blood and gore mode).
struct Splash {
    at: Vec3,
    size: f32,
    yaw: f32,
    since: f32,
    /// Where it is drawn, once that has been worked out; none on a wall.
    place: Option<Option<Transform>>,
}

struct Dead {
    at: Vec3,
    yaw: f32,
    size: f32,
    since: f32,
    /// How the parts of the pool lie, once that has been worked out.
    pools: [Option<Option<(Vec3, Quat)>>; POOLS.len()],
}

/// In the blood and gore mode a pool runs out to more sides: how far each part is from the middle of the body, seen from
/// the feet, how large it is, and from which to which second it spreads. A part that is small lies better on
/// uneven ground.
const POOLS: [(Vec2, f32, f32, f32); 4] = [
    (Vec2::ZERO, 1.25, 0.0, 9.0),
    (Vec2::new(0.52, 0.18), 0.92, 3.0, 26.0),
    (Vec2::new(-0.44, 0.36), 0.78, 8.0, 38.0),
    (Vec2::new(-0.20, -0.62), 0.84, 5.0, 45.0),
];

impl Fallen {
    /// A soldier of this size fell here at `now`, facing `yaw`.
    /// Returns the middle of the body.
    pub(crate) fn add(&mut self, at: Vec3, yaw: f32, size: f32, now: f32) -> Vec3 {
        // the body lies back from where it stood
        let at = at - Vec3::new(yaw.sin(), 0.0, yaw.cos()) * 0.8 * size;
        if self.dead.len() >= MOST {
            self.dead.remove(0);
        }
        self.dead.push(Dead { at, yaw, size, since: now, pools: [None; POOLS.len()] });
        at
    }

    /// Blood falls on the ground here.
    pub(crate) fn splash(&mut self, at: Vec3, size: f32, yaw: f32, now: f32) {
        if self.splashes.len() >= SPLASHES {
            self.splashes.remove(0);
        }
        self.splashes.push(Splash { at, size, yaw, since: now, place: None });
    }

    /// Takes away the body whose middle is here, for a grave.
    pub(crate) fn bury(&mut self, middle: Vec3) {
        self.dead.retain(|dead| dead.at.distance_squared(middle) > 0.01);
    }

    pub(crate) fn clear(&mut self) {
        self.dead.clear();
        self.splashes.clear();
    }
}

fn ramp(a: f32, b: f32, x: f32) -> f32 {
    ((x - a) / (b - a)).clamp(0.0, 1.0)
}

/// How large the stain is, how far the bones show and how far it has all sunk away, this long
/// after death.
fn decay(age: f32, pace: &Pace) -> (f32, f32, f32) {
    let fade = ramp(pace.skeleton, pace.end, age);
    let stain = (0.45 + ramp(0.0, 8.0, age) * 0.55) * (1.0 - fade);
    (stain, ramp(pace.fresh, pace.fresh + 12.0, age) * (1.0 - fade), fade)
}

/// Which colour of dried blood this is.
fn shade(age: f32) -> usize {
    SHADES.iter().filter(|&&after| age > after).count()
}

#[derive(Resource)]
struct Art {
    stain: (Mesh3d, MeshMaterial3d<StandardMaterial>),
    splash: Mesh3d,
    /// Blood that is fresh, and drier and drier.
    shades: [Handle<StandardMaterial>; SHADES.len() + 1],
    bones: (Mesh3d, MeshMaterial3d<StandardMaterial>),
    /// Those of a person.
    human: Mesh3d,
}

/// The marks on the ground, reused from one death to the next.
#[derive(Component)]
struct Mark {
    kind: usize,
    index: usize,
}

/// A ragged blot about half a metre in radius, thin at its edge.
fn blot() -> Mesh {
    const ROUND: usize = 22;
    let mut positions = vec![[0.0; 3]];
    let mut colours = vec![[1.0, 1.0, 1.0, 0.95]];
    let mut indices = Vec::new();
    for (ring, (reach, alpha)) in [(0.34, 0.9), (0.5, 0.0)].into_iter().enumerate() {
        for i in 0..ROUND {
            let a = i as f32 / ROUND as f32 * TAU;
            let ragged = 1.0 + 0.16 * (a * 3.0 + 1.0).sin() + 0.1 * (a * 7.0).sin();
            let r = reach * ragged;
            positions.push([a.cos() * r, 0.0, a.sin() * r]);
            colours.push([1.0, 1.0, 1.0, alpha]);
            let (here, next) = ((1 + i) as u32, (1 + (i + 1) % ROUND) as u32);
            if ring == 0 {
                indices.extend([0, next, here]);
            } else {
                let round = ROUND as u32;
                indices.extend([here, next, here + round, next, next + round, here + round]);
            }
        }
    }
    Mesh::new(
        bevy::mesh::PrimitiveTopology::TriangleList,
        bevy::asset::RenderAssetUsages::RENDER_WORLD | bevy::asset::RenderAssetUsages::MAIN_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; positions.len()])
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
    .with_inserted_indices(bevy::mesh::Indices::U32(indices))
}

/// A small pool with drops flung out of it one way.
fn splash() -> Geo {
    let mut out = Geo::default();
    let mut drop = |middle: Vec2, reach: Vec2, turn: f32| {
        const ROUND: u32 = 12;
        let mut positions = vec![[middle.x, 0.0, middle.y]];
        let mut colours = vec![[1.0, 1.0, 1.0, 0.95]];
        let mut indices = Vec::new();
        for i in 0..ROUND {
            let a = i as f32 / ROUND as f32 * TAU;
            let ragged = 1.0 + 0.2 * (a * 3.0 + turn * 5.0).sin() + 0.12 * (a * 5.0 - turn).sin();
            let off = Vec2::from_angle(turn).rotate(Vec2::from_angle(a) * reach * ragged);
            positions.push([middle.x + off.x, 0.0, middle.y + off.y]);
            colours.push([1.0, 1.0, 1.0, 0.55]);
            indices.extend([0, 1 + (i + 1) % ROUND, 1 + i]);
        }
        let count = positions.len();
        out = std::mem::take(&mut out).with(Geo::from_parts(
            positions,
            vec![[0.0, 1.0, 0.0]; count],
            vec![[0.0; 2]; count],
            colours,
            indices,
        ));
    };
    drop(Vec2::ZERO, Vec2::new(0.34, 0.24), 0.0);
    for i in 0..13 {
        let part = |k: f32| ((i as f32 * 12.99 + k * 78.23).sin() * 43_758.55).rem_euclid(1.0);
        let way = (part(1.0) - 0.5) * 2.1;
        let far = 0.34 + 0.75 * part(2.0);
        let size = 0.075 * (1.15 - 0.7 * part(3.0)) * (1.3 - far * 0.6);
        drop(Vec2::from_angle(way) * far, Vec2::new(size * 1.7, size * 0.8), way);
    }
    out
}

/// The bones of a person on their back, the middle at the middle and the feet along z, as a soldier falls who looked
/// that way.
fn human() -> Geo {
    const BONE: u32 = 0xc9bb99;
    const DARK: u32 = 0x1e1812;
    let long = |a: Vec3, b: Vec3, thick: f32| {
        let knob = |at: Vec3| Geo::ellipsoid(Vec3::splat(thick * 1.55), BONE, at, 0.0, 0);
        Geo::taper(a, b, thick, thick, BONE).with(knob(a)).with(knob(b))
    };
    let at = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
    let mut out = long(at(0.0, 0.035, -0.70), at(0.0, 0.035, -0.10), 0.02)
        // the skull looks up, and a little aside
        .with(
            Geo::ellipsoid(at(0.074, 0.082, 0.094), BONE, at(0.0, 0.0, -0.02), 0.0, 1)
                .with(Geo::boxed(at(0.074, 0.075, 0.07), BONE, at(0.0, 0.028, 0.062)))
                .with(Geo::ellipsoid(at(0.021, 0.014, 0.021), DARK, at(-0.031, 0.068, 0.018), 0.0, 1))
                .with(Geo::ellipsoid(at(0.021, 0.014, 0.021), DARK, at(0.031, 0.068, 0.018), 0.0, 1))
                .with(Geo::ellipsoid(at(0.010, 0.010, 0.016), DARK, at(0.0, 0.066, 0.050), 0.0, 0))
                .with(Geo::boxed(at(0.052, 0.006, 0.008), DARK, at(0.0, 0.064, 0.082)))
                .turned(Quat::from_rotation_z(-0.45))
                .moved(at(0.015, 0.082, -0.83)),
        )
        // the shoulders and the hips
        .with(long(at(-0.17, 0.05, -0.62), at(0.17, 0.05, -0.62), 0.012))
        .with(Geo::ellipsoid(at(0.075, 0.045, 0.085), BONE, at(-0.066, 0.05, -0.10), 0.35, 1))
        .with(Geo::ellipsoid(at(0.075, 0.045, 0.085), BONE, at(0.066, 0.05, -0.10), 0.35, 1))
        .with(Geo::ellipsoid(at(0.030, 0.020, 0.038), DARK, at(-0.066, 0.083, -0.085), 0.35, 0))
        .with(Geo::ellipsoid(at(0.030, 0.020, 0.038), DARK, at(0.066, 0.083, -0.085), 0.35, 0));
    // the ribs, open along the breastbone
    for k in 0..7 {
        let z = -0.60 + k as f32 * 0.052;
        let wide = 0.125 + 0.028 * (k as f32 / 6.0 * PI).sin();
        let rib = |i: usize| {
            let a = i as f32 / 7.0 * PI;
            at(a.cos() * wide, 0.03 + a.sin() * wide * 0.86, z + a.sin() * 0.03)
        };
        for i in (0..7).filter(|&i| i != 3 || k < 4) {
            out = out.with(Geo::taper(rib(i), rib(i + 1), 0.009, 0.009, BONE));
        }
    }
    for (points, thick) in [
        // the arms as they fell, the one farther out than the other
        ([at(-0.18, 0.045, -0.61), at(-0.37, 0.03, -0.41), at(-0.59, 0.025, -0.29), at(-0.66, 0.02, -0.25)], 0.015),
        ([at(0.18, 0.045, -0.61), at(0.44, 0.03, -0.50), at(0.68, 0.025, -0.52), at(0.75, 0.02, -0.54)], 0.015),
        ([at(-0.10, 0.045, -0.08), at(-0.17, 0.045, 0.33), at(-0.20, 0.03, 0.72), at(-0.27, 0.03, 0.81)], 0.021),
        ([at(0.10, 0.045, -0.08), at(0.15, 0.035, 0.34), at(0.15, 0.03, 0.74), at(0.22, 0.03, 0.83)], 0.021),
    ] {
        for (i, pair) in points.windows(2).enumerate() {
            out = out.with(long(pair[0], pair[1], thick * [1.0, 0.8, 0.95][i]));
        }
    }
    out
}

/// A spine with ribs arching over it and a skull, lying along z: an animal's.
fn skeleton() -> Geo {
    const BONE: u32 = 0xe6dcc4;
    let mut out = Geo::boxed(Vec3::new(0.05, 0.045, 0.9), BONE, Vec3::new(0.0, 0.05, 0.0))
        .with(Geo::boxed(Vec3::new(0.24, 0.05, 0.09), BONE, Vec3::new(0.0, 0.07, -0.42)))
        .with(Geo::sphere(0.1, 9, 7, BONE).moved(Vec3::new(0.0, 0.09, 0.55)));
    let rib = |i: usize, z: f32, r: f32| {
        let a = i as f32 / 8.0 * PI;
        Vec3::new(a.cos() * r, 0.02 + a.sin() * r, z)
    };
    for k in -3..=3_i32 {
        let r = 0.2 - 0.012 * k.abs() as f32;
        for i in 0..8 {
            let z = k as f32 * 0.12 + 0.06;
            let (a, b) = (rib(i, z, r), rib(i + 1, z, r));
            out = out.with(
                Geo::boxed(Vec3::new(0.026, a.distance(b) + 0.01, 0.03), BONE, Vec3::ZERO)
                    .turned(Quat::from_rotation_arc(Vec3::Y, (b - a).normalize()))
                    .moved((a + b) * 0.5),
            );
        }
    }
    // the long bones of the legs
    for (x, z, turn) in [(-0.1, -0.68, 0.15), (0.12, -0.7, -0.25), (-0.16, -1.05, 0.4), (0.2, -1.1, -0.1)] {
        out = out.with(
            Geo::boxed(Vec3::new(0.045, 0.04, 0.4), BONE, Vec3::ZERO)
                .turned(Quat::from_rotation_y(turn))
                .moved(Vec3::new(x, 0.03, z)),
        );
    }
    out
}

fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let shades = [0x5a0607, 0x460a08, 0x331009, 0x28160e].map(|hex: u32| {
        materials.add(StandardMaterial {
            base_color: Color::srgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8),
            // (wet, but not so much that it takes the blue of the sky)
            perceptual_roughness: if hex > 0x500000 { 0.42 } else { 0.8 },
            reflectance: 0.22,
            alpha_mode: AlphaMode::Blend,
            depth_bias: 60.0,
            ..default()
        })
    });
    commands.insert_resource(Art {
        splash: Mesh3d(meshes.add(splash().mesh())),
        human: Mesh3d(meshes.add(human().mesh())),
        shades,
        stain: (
            Mesh3d(meshes.add(blot())),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::srgba_u8(0x4a, 0x12, 0x10, 0xcc),
                // (as above: it must not take the light of the sky)
                perceptual_roughness: 0.8,
                reflectance: 0.22,
                alpha_mode: AlphaMode::Blend,
                depth_bias: 60.0,
                ..default()
            })),
        ),
        bones: (
            Mesh3d(meshes.add(skeleton().mesh())),
            MeshMaterial3d(materials.add(StandardMaterial {
                perceptual_roughness: 0.9,
                ..default()
            })),
        ),
    });
}

#[allow(clippy::too_many_arguments)]
fn lay(
    mut commands: Commands,
    art: Option<Res<Art>>,
    scene: Res<WorldScene>,
    clock: Res<SimClock>,
    wildlife: Res<Wildlife>,
    mut fallen: ResMut<Fallen>,
    mut marks: Query<(&Mark, &mut Transform, &mut Visibility, &mut MeshMaterial3d<StandardMaterial>)>,
    mut made: Local<[usize; 4]>,
    prefs: Res<crate::settings::Prefs>,
) {
    let Some(art) = art else { return };
    let now = clock.elapsed_secs();
    let gore = prefs.gore;
    let pace = pace(gore);
    if fallen.dead.iter().any(|dead| now - dead.since >= pace.end) {
        fallen.dead.retain(|dead| now - dead.since < pace.end);
    }
    fallen.splashes.retain(|splash| gore && now - splash.since < DRY);
    let ground = scene.ground();
    // how high the ground is here, and how what lies on it is turned, so that it does not cut into the slope
    let lie = |flat: Vec2, yaw: f32| {
        let y = ground.height(flat)?;
        let rise = |way: Vec2| {
            let (a, b) = (ground.height(flat + way * 0.6), ground.height(flat - way * 0.6));
            (a.unwrap_or(y) - b.unwrap_or(y)) / 1.2
        };
        let up = Vec3::new(-rise(Vec2::X), 1.0, -rise(Vec2::Y)).normalize();
        Some((y, up, Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(yaw)))
    };
    // the same for blood that reaches this far, high enough for every bump under it
    let flat = |at: Vec2, yaw: f32, reach: f32| {
        let (y, up, turn) = lie(at, yaw)?;
        let bump = (0..12)
            .filter_map(|i| {
                let off = Vec2::from_angle(i as f32 * TAU / 6.0) * reach * if i < 6 { 0.5 } else { 0.95 };
                Some(ground.height(at + off)? - y + off.dot(up.xz()) / up.y)
            })
            .fold(0.0, f32::max);
        Some((at.extend(y).xzy() + up * (0.045 + bump.min(0.14)), turn))
    };
    let mut places: [Vec<(Transform, Option<usize>)>; 4] = default();
    for splash in &mut fallen.splashes {
        let place = *splash.place.get_or_insert_with(|| {
            let (at, turn) = flat(splash.at.xz(), splash.yaw, 0.6 * splash.size)?;
            (splash.at.y < at.y + 1.0).then(|| Transform::from_translation(at).with_rotation(turn))
        });
        if let Some(place) = place {
            let age = now - splash.since;
            let size = splash.size * (0.6 + 0.4 * ramp(0.0, 0.5, age)) * (1.0 - ramp(DRY - 60.0, DRY, age));
            places[2].push((place.with_scale(Vec3::new(size, 1.0, size)), Some(shade(age))));
        }
    }
    if gore {
        for dead in &mut fallen.dead {
            let age = now - dead.since;
            let (stain, ..) = decay(age, pace);
            for (pool, (off, large, from, to)) in dead.pools.iter_mut().zip(POOLS) {
                let spread = ramp(from, to, age);
                if spread <= 0.0 || stain <= 0.01 {
                    continue;
                }
                let reach = large * dead.size;
                let (sin, cos) = dead.yaw.sin_cos();
                let middle = dead.at.xz() + Vec2::new(off.x * cos + off.y * sin, off.y * cos - off.x * sin) * dead.size;
                let place = *pool.get_or_insert_with(|| {
                    let (at, turn) = flat(middle, dead.yaw + off.x * 5.0, reach * 0.6)?;
                    (dead.at.y < at.y + 1.0).then_some((at, turn))
                });
                if let Some((at, turn)) = place {
                    let reach = reach * stain * (0.25 + 0.75 * spread.sqrt());
                    let place = Transform::from_translation(at).with_rotation(turn);
                    places[0].push((place.with_scale(Vec3::new(reach, 1.0, reach * 0.86)), Some(shade(age))));
                }
            }
        }
    }
    let dead = fallen.dead.iter().map(|dead| (dead.at, dead.yaw, dead.size, now - dead.since, pace, true));
    let animals = wildlife.dead().map(|(at, yaw, size, age)| (at, yaw, size, age, &BRIEF, false));
    for (at, yaw, size, age, pace, person) in dead.chain(animals).take(MOST) {
        let (stain, bones, fade) = decay(age, pace);
        let Some((y, up, turn)) = lie(at.xz(), yaw) else {
            continue;
        };
        // somebody who fell on a wall or a tower leaves no mark on the ground below
        let aloft = at.y > y + 1.0;
        if stain > 0.01 && !aloft && !(person && gore) {
            let reach = (1.1 + size * 0.5) * stain * 1.15;
            places[0].push((
                Transform::from_translation(Vec3::new(at.x, y, at.z) + up * 0.035)
                    .with_rotation(turn)
                    .with_scale(Vec3::new(reach, 1.0, reach * 0.8)),
                gore.then(|| shade(age)),
            ));
        }
        if bones > 0.01 && !aloft {
            let scale = size * (0.4 + 0.6 * bones);
            places[if person { 3 } else { 1 }].push((
                Transform::from_xyz(at.x, y + 0.02 - fade * 0.15, at.z)
                    .with_rotation(turn)
                    .with_scale(Vec3::new(scale, scale * bones, scale)),
                None,
            ));
        }
    }
    for (kind, places) in places.iter().enumerate() {
        for index in made[kind]..places.len() {
            let mut entity = commands.spawn((
                Mark { kind, index },
                places[index].0,
                Visibility::Inherited,
            ));
            match kind {
                0 => entity.insert((art.stain.clone(), NotShadowCaster)),
                1 => entity.insert(art.bones.clone()),
                3 => entity.insert((art.human.clone(), art.bones.1.clone())),
                _ => entity.insert((art.splash.clone(), art.stain.1.clone(), NotShadowCaster)),
            };
        }
        made[kind] = made[kind].max(places.len());
    }
    for (mark, mut transform, mut visibility, mut material) in &mut marks {
        let place = places[mark.kind].get(mark.index);
        visibility.set_if_neq(if place.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if let Some((place, shade)) = place {
            transform.set_if_neq(*place);
            if matches!(mark.kind, 0 | 2) {
                let wanted = shade.map_or(&art.stain.1.0, |shade| &art.shades[shade]);
                if material.0 != *wanted {
                    material.0 = wanted.clone();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blood_comes_first_then_bones_then_nothing() {
        for (pace, later) in [(&BRIEF, 30.0), (&GORY, 299.0)] {
            let (stain, bones, fade) = decay(0.0, pace);
            assert!(stain > 0.4 && bones == 0.0 && fade == 0.0);
            let (stain, bones, _) = decay(later, pace);
            assert!(stain == 1.0 && bones == 1.0 && later < pace.rotten, "the ribs show before the body is gone");
            assert_eq!(decay(pace.end, pace), (0.0, 0.0, 1.0));
        }
        assert_eq!([0.0, 60.0, 200.0, 400.0].map(shade), [0, 1, 2, 3], "blood dries");
    }

    #[test]
    fn a_splash_lies_flat_and_a_buried_body_leaves_no_mark() {
        let (low, high) = splash().bounds();
        assert!(low.y == 0.0 && high.y == 0.0 && high.x > 0.6 && high.x < 1.4);
        let mut fallen = Fallen::default();
        let first = fallen.add(Vec3::ZERO, 0.0, 1.0, 0.0);
        fallen.add(Vec3::X * 3.0, 0.0, 1.0, 0.0);
        fallen.bury(first);
        assert_eq!(fallen.dead.len(), 1);
        for i in 0..SPLASHES + 3 {
            fallen.splash(Vec3::ZERO, 1.0, 0.0, i as f32);
        }
        assert_eq!((fallen.splashes.len(), fallen.splashes[0].since), (SPLASHES, 3.0));
    }

    #[test]
    fn a_blot_faces_up_and_a_skeleton_lies_on_the_ground() {
        let blot = blot();
        let at: Vec<Vec3> = blot
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|a| a.as_float3())
            .unwrap()
            .iter()
            .map(|&p| p.into())
            .collect();
        let indices: Vec<usize> = blot.indices().unwrap().iter().collect();
        for t in indices.chunks_exact(3) {
            let up = (at[t[1]] - at[t[0]]).cross(at[t[2]] - at[t[0]]).y;
            assert!(up > 0.0, "a triangle of the blot faces down");
        }
        for bones in [skeleton(), human()] {
            let (low, high) = bones.bounds();
            assert!(low.y > -0.03 && high.y < 0.3);
        }
        let (low, high) = human().bounds();
        assert!(low.z < -0.88 && high.z > 0.78 && high.z - low.z < 1.85, "as long as a person: {low} {high}");
    }

    #[test]
    fn only_so_many_dead_are_remembered() {
        let mut fallen = Fallen::default();
        for i in 0..MOST + 5 {
            fallen.add(Vec3::ZERO, 0.0, 1.0, i as f32);
        }
        assert_eq!(fallen.dead.len(), MOST);
        assert_eq!(fallen.dead[0].since, 5.0);
    }
}
