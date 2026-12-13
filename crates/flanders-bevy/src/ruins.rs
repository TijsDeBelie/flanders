//! Charred rubble where buildings stood, as the browser's `Ruins` (render/fx.ts): every ruin of
//! `World::ruins_flat` is a pile of fourteen blocks and beams, all of them merged into one mesh
//! per material, rebuilt only when the ruins or the ground change. A ruin is clicked by the
//! session's selection (it looks for a ruin where no building stands).

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use crate::{scene::WorldScene, session::Session};

pub(crate) struct RuinsPlugin;

impl Plugin for RuinsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, materials).add_systems(
            Update,
            sync_ruins.after(crate::terrain::refresh_foundations),
        );
    }
}

#[derive(Resource)]
struct RuinMaterials([Handle<StandardMaterial>; 3]);

#[derive(Component)]
struct RuinPile;

fn materials(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    // Soot, broken stone and burnt timber, rough as the browser's.
    let mut make = |rgb: u32, reflectance: f32| {
        materials.add(StandardMaterial {
            base_color: Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8),
            perceptual_roughness: 1.0,
            reflectance,
            ..default()
        })
    };
    commands.insert_resource(RuinMaterials([
        make(0x2b2622, 0.2),
        make(0x5a5650, 0.35),
        make(0x3a2a1e, 0.2),
    ]));
}

/// One block of rubble: its place on the ground (scene x and z, lifted by `lift`), size and turn.
#[derive(Debug, PartialEq)]
struct Block {
    material: usize,
    at: Vec2,
    lift: f32,
    size: Vec3,
    rotation: Vec3,
}

/// The fourteen blocks of ruin `index`, laid as the browser lays them (the same hash, so a
/// ruin's pile looks the same in both games).
fn pile(index: usize, at: Vec2, radius: f32) -> Vec<Block> {
    (0..14)
        .map(|k| {
            let a = ((index as f64 * 12.9 + k as f64 * 7.1).sin() * 43758.5453) as f32;
            let rnd = |m: f32| {
                let q = ((a as f64 * f64::from(m) + f64::from(k)).sin() * 43758.5453) as f32;
                q - q.floor()
            };
            let beam = k % 3 == 0;
            let size = if beam {
                Vec3::new(0.18, 0.15, 1.4 + rnd(3.0) * 1.4)
            } else {
                Vec3::new(
                    0.5 + rnd(1.0) * 0.7,
                    0.3 + rnd(2.0) * 0.5,
                    0.5 + rnd(4.0) * 0.7,
                )
            };
            let angle = rnd(5.0) * 6.28;
            let reach = rnd(6.0) * radius * 0.9;
            Block {
                material: if beam { 2 } else { (k % 2) as usize },
                at: at + Vec2::new(angle.cos(), angle.sin()) * reach,
                lift: size.y * 0.35,
                size,
                rotation: Vec3::new(
                    (rnd(7.0) - 0.5) * 0.6,
                    rnd(8.0) * 6.28,
                    (rnd(9.0) - 0.5) * 0.6,
                ),
            }
        })
        .collect()
}

#[derive(Default)]
struct Built {
    ruins: Vec<f32>,
    terrain: u32,
}

#[allow(clippy::too_many_arguments)]
fn sync_ruins(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    materials: Option<Res<RuinMaterials>>,
    mut meshes: ResMut<Assets<Mesh>>,
    piles: Query<Entity, With<RuinPile>>,
    mut built: Local<Built>,
) {
    let (Some(session), Some(materials)) = (session, materials) else {
        return;
    };
    let world = session.world();
    let ruins = world.ruins_flat();
    let terrain = world.terrain_version();
    if ruins == built.ruins && terrain == built.terrain {
        return;
    }
    built.ruins.clone_from(&ruins);
    built.terrain = terrain;
    for entity in &piles {
        commands.entity(entity).despawn();
    }
    let ground = scene.ground();
    let origin = ground.origin();
    let height = |point: Vec2| world.height_at(point.x, point.y);
    let mut parts: [(Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<u32>); 3] = Default::default();
    let cube = Cuboid::new(1.0, 1.0, 1.0).mesh().build();
    let (Some(positions), Some(normals), Some(indices)) = (
        cube.attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|values| values.as_float3()),
        cube.attribute(Mesh::ATTRIBUTE_NORMAL)
            .and_then(|values| values.as_float3()),
        cube.indices(),
    ) else {
        return;
    };
    let indices: Vec<u32> = indices.iter().map(|index| index as u32).collect();
    for (index, ruin) in ruins.chunks_exact(6).enumerate() {
        let centre = Vec2::new(ruin[0], ruin[1]);
        for block in pile(index, centre, ruin[2]) {
            let floor = height(block.at);
            let transform = Transform {
                translation: Vec3::new(
                    block.at.x - origin.x,
                    floor + block.lift,
                    block.at.y - origin.y,
                ),
                rotation: Quat::from_euler(
                    EulerRot::XYZ,
                    block.rotation.x,
                    block.rotation.y,
                    block.rotation.z,
                ),
                scale: block.size,
            };
            let (part_positions, part_normals, part_indices) = &mut parts[block.material];
            let base = part_positions.len() as u32;
            part_positions.extend(
                positions
                    .iter()
                    .map(|&point| transform.transform_point(Vec3::from(point)).to_array()),
            );
            part_normals.extend(normals.iter().map(|&normal| {
                (transform.rotation * (Vec3::from(normal) / block.size))
                    .normalize()
                    .to_array()
            }));
            part_indices.extend(indices.iter().map(|index| base + index));
        }
    }
    for (material, (positions, normals, indices)) in parts.into_iter().enumerate() {
        if positions.is_empty() {
            continue;
        }
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_indices(Indices::U32(indices));
        commands.spawn((
            RuinPile,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(materials.0[material].clone()),
            Transform::default(),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pile_lies_within_its_ruin_and_mixes_beams_and_stones() {
        let blocks = pile(3, Vec2::new(100.0, -40.0), 5.0);
        assert_eq!(blocks.len(), 14);
        assert!(
            blocks
                .iter()
                .all(|block| block.at.distance(Vec2::new(100.0, -40.0)) <= 4.5 + 1e-3)
        );
        assert_eq!(blocks.iter().filter(|block| block.material == 2).count(), 5);
        // The same ruin always makes the same pile.
        assert_eq!(blocks, pile(3, Vec2::new(100.0, -40.0), 5.0));
    }
}
