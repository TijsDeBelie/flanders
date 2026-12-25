//! What the dead leave behind (tools/assets/src/render/remains.ts and `decay` in fight.ts), soldiers and
//! animals alike: blood that spreads and dries, then bones, until after a minute or so the ground
//! has taken it all. Only a look.

use std::f32::consts::{PI, TAU};

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{figure::Geo, scene::WorldScene, simclock::SimClock, wildlife::Wildlife};

/// Seconds after death when each stage ends: fresh, rotting (the ribs show), a skeleton, gone.
const FRESH: f32 = 12.0;
pub(crate) const ROTTEN: f32 = 35.0;
const SKELETON: f32 = 60.0;
const END: f32 = 75.0;
const MOST: usize = 160;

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
pub(crate) struct Fallen(Vec<Dead>);

#[derive(Clone, Copy)]
struct Dead {
    at: Vec3,
    yaw: f32,
    size: f32,
    since: f32,
}

impl Fallen {
    /// A soldier of this size fell here at `now`, facing `yaw`.
    pub(crate) fn add(&mut self, at: Vec3, yaw: f32, size: f32, now: f32) {
        // the body lies back from where it stood
        let at = at - Vec3::new(yaw.sin(), 0.0, yaw.cos()) * 0.8 * size;
        if self.0.len() >= MOST {
            self.0.remove(0);
        }
        self.0.push(Dead { at, yaw, size, since: now });
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
}

fn ramp(a: f32, b: f32, x: f32) -> f32 {
    ((x - a) / (b - a)).clamp(0.0, 1.0)
}

/// How large the stain is, how far the bones show and how far it has all sunk away, this long
/// after death.
fn decay(age: f32) -> (f32, f32, f32) {
    let fade = ramp(SKELETON, END, age);
    let stain = (0.45 + ramp(0.0, 8.0, age) * 0.55) * (1.0 - fade);
    (stain, ramp(FRESH, FRESH + 12.0, age) * (1.0 - fade), fade)
}

#[derive(Resource)]
struct Art {
    stain: (Mesh3d, MeshMaterial3d<StandardMaterial>),
    bones: (Mesh3d, MeshMaterial3d<StandardMaterial>),
}

/// The marks on the ground, reused from one death to the next.
#[derive(Component)]
struct Mark {
    bones: bool,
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

/// A spine with ribs arching over it and a skull, lying along z.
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
    commands.insert_resource(Art {
        stain: (
            Mesh3d(meshes.add(blot())),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::srgba_u8(0x4a, 0x12, 0x10, 0xcc),
                perceptual_roughness: 0.55,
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
    mut marks: Query<(&Mark, &mut Transform, &mut Visibility)>,
    mut made: Local<[usize; 2]>,
) {
    let Some(art) = art else { return };
    let now = clock.elapsed_secs();
    if fallen.0.iter().any(|dead| now - dead.since >= END) {
        fallen.0.retain(|dead| now - dead.since < END);
    }
    let ground = scene.ground();
    let mut places: [Vec<Transform>; 2] = default();
    let dead = fallen.0.iter().map(|dead| (dead.at, dead.yaw, dead.size, now - dead.since));
    for (at, yaw, size, age) in dead.chain(wildlife.dead()).take(MOST) {
        let (stain, bones, fade) = decay(age);
        let flat = at.xz();
        let Some(y) = ground.height(flat) else {
            continue;
        };
        // laid along the slope, so that it does not cut into it
        let rise = |way: Vec2| {
            let (a, b) = (ground.height(flat + way * 0.6), ground.height(flat - way * 0.6));
            (a.unwrap_or(y) - b.unwrap_or(y)) / 1.2
        };
        let up = Vec3::new(-rise(Vec2::X), 1.0, -rise(Vec2::Y)).normalize();
        let turn = Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(yaw);
        // somebody who fell on a wall or a tower leaves no mark on the ground below
        let aloft = at.y > y + 1.0;
        if stain > 0.01 && !aloft {
            let reach = (1.1 + size * 0.5) * stain * 1.15;
            places[0].push(
                Transform::from_translation(Vec3::new(at.x, y, at.z) + up * 0.035)
                    .with_rotation(turn)
                    .with_scale(Vec3::new(reach, 1.0, reach * 0.8)),
            );
        }
        if bones > 0.01 && !aloft {
            let scale = size * (0.4 + 0.6 * bones);
            places[1].push(
                Transform::from_xyz(at.x, y + 0.02 - fade * 0.15, at.z)
                    .with_rotation(turn)
                    .with_scale(Vec3::new(scale, scale * bones, scale)),
            );
        }
    }
    for (kind, places) in places.iter().enumerate() {
        for index in made[kind]..places.len() {
            let mut entity = commands.spawn((
                Mark { bones: kind == 1, index },
                places[index],
                Visibility::Inherited,
            ));
            if kind == 0 {
                entity.insert((art.stain.clone(), NotShadowCaster));
            } else {
                entity.insert(art.bones.clone());
            }
        }
        made[kind] = made[kind].max(places.len());
    }
    for (mark, mut transform, mut visibility) in &mut marks {
        let place = places[usize::from(mark.bones)].get(mark.index);
        visibility.set_if_neq(if place.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if let Some(place) = place {
            transform.set_if_neq(*place);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blood_comes_first_then_bones_then_nothing() {
        let (stain, bones, fade) = decay(0.0);
        assert!(stain > 0.4 && bones == 0.0 && fade == 0.0);
        let (stain, bones, _) = decay(30.0);
        assert!(stain == 1.0 && bones == 1.0);
        assert_eq!(decay(END), (0.0, 0.0, 1.0));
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
        let (low, high) = skeleton().bounds();
        assert!(low.y > -0.02 && high.y < 0.3);
    }

    #[test]
    fn only_so_many_dead_are_remembered() {
        let mut fallen = Fallen::default();
        for i in 0..MOST + 5 {
            fallen.add(Vec3::ZERO, 0.0, 1.0, i as f32);
        }
        assert_eq!(fallen.0.len(), MOST);
        assert_eq!(fallen.0[0].since, 5.0);
    }
}
