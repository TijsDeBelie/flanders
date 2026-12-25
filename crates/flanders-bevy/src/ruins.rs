//! Falling masonry, timber and roofs. Settled pieces share one static mesh per material.
//! The simulation supplies the ruin outline for rebuilding and selection.

use std::collections::{BTreeMap, BTreeSet};

use avian3d::prelude::{Collider, RigidBody};
use bevy::{
    asset::RenderAssetUsages,
    gltf::Gltf,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use crate::{
    graphics::Quality,
    physics_motion::{Debris, dynamic},
    renderer_options::{Group, RendererOptions},
    scene::{Graphics, NativeBuildingLibrary, WorldScene},
    session::Session,
};

pub(crate) struct RuinsPlugin;

impl Plugin for RuinsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, materials).add_systems(
            Update,
            (collapse, sync_ruins, standing_masonry)
                .chain()
                .after(crate::terrain::refresh_foundations),
        );
    }
}

#[derive(Resource)]
struct RuinMaterials([Handle<StandardMaterial>; 5], Handle<Mesh>);

type Marker = (u32, u32);

#[derive(Resource, Default)]
struct Collapses {
    world: Option<(u64, Vec2)>,
    tick: u64,
    seen: BTreeSet<Marker>,
    active: BTreeMap<Marker, Vec<Entity>>,
    settled: BTreeMap<Marker, Vec<(usize, Transform)>>,
    revision: u32,
}

#[derive(Component)]
struct FallingPart {
    material: usize,
    start: Transform,
    rest: Transform,
    end: f32,
    canned: bool,
}

#[derive(Component)]
struct RuinPile;

#[derive(Component)]
struct StandingMasonry(Marker);

fn standing_masonry(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    camera: Option<Single<&GlobalTransform, With<Camera3d>>>,
    scene: Res<WorldScene>,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<RendererOptions>,
    collapses: Res<Collapses>,
    library: Option<Res<NativeBuildingLibrary>>,
    gltfs: Res<Assets<Gltf>>,
    mut pieces: Query<(
        Entity,
        &StandingMasonry,
        &mut WorldAssetRoot,
        &mut Transform,
    )>,
) {
    let quality = options.resolve(*quality, &graphics, Group::Textures);
    let library = library.as_ref().and_then(|library| gltfs.get(&library.0));
    let mut wanted = BTreeMap::new();
    if quality != Quality::Low
        && let (Some(session), Some(camera), Some(library)) = (session, camera, library)
    {
        let world = session.world();
        let origin = scene.ground().origin();
        let eye = camera.translation();
        let ruins = world.ruins_flat();
        let mut nearest = ruins
            .chunks_exact(6)
            .filter_map(|ruin| {
                let key = marker(ruin);
                let kind = ruin[3] as u8;
                if !matches!(kind, 3 | 17 | 26)
                    || ruin[4] < 1.0
                    || collapses.active.contains_key(&key)
                {
                    return None;
                }
                let point = Vec2::new(ruin[0], ruin[1]);
                let p = point - origin;
                let distance = p.distance_squared(eye.xz());
                (distance < 135.0_f32.powi(2)).then_some((
                    distance,
                    key,
                    p,
                    ruin[2],
                    world.height_at(point.x, point.y),
                ))
            })
            .collect::<Vec<_>>();
        nearest.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (distance, key, at, radius, height) in nearest.into_iter().take(12) {
            let far = quality == Quality::Medium || distance > 57.0_f32.powi(2);
            let name = if far {
                "landmark-stone-ruin-1"
            } else {
                "landmark-stone-ruin-0"
            };
            if let Some(model) = library.named_scenes.get(name) {
                let yaw = (key.0 ^ key.1).wrapping_mul(65537) % 4;
                let transform = Transform::from_xyz(at.x, height, at.y)
                    .with_rotation(Quat::from_rotation_y(
                        yaw as f32 * std::f32::consts::FRAC_PI_2,
                    ))
                    .with_scale(Vec3::splat((radius / 3.9).clamp(0.40, 1.65)));
                wanted.insert(key, (model.clone(), transform));
            }
        }
    }
    for (entity, piece, mut root, mut transform) in &mut pieces {
        if let Some((model, pose)) = wanted.remove(&piece.0) {
            if root.0 != model {
                root.0 = model;
            }
            transform.set_if_neq(pose);
        } else {
            commands.entity(entity).despawn();
        }
    }
    for (key, (model, pose)) in wanted {
        commands.spawn((
            StandingMasonry(key),
            WorldAssetRoot(model),
            crate::building_surfaces::BuildingShell::at(pose.translation.xz())
                .condition(0, false, false, 4),
            pose,
        ));
    }
}

fn materials(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Soot, broken stone and burnt timber, rough as the browser's.
    let mut make = |rgb: u32, reflectance: f32| {
        materials.add(StandardMaterial {
            base_color: Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8),
            perceptual_roughness: 1.0,
            reflectance,
            ..default()
        })
    };
    commands.insert_resource(RuinMaterials(
        [
            make(0x2b2622, 0.2),
            make(0x5a5650, 0.35),
            make(0x3a2a1e, 0.2),
            make(0x493828, 0.23),
            make(0x683e2b, 0.26),
        ],
        meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
    ));
    commands.init_resource::<Collapses>();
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

/// Repeat the spread of the browser pile. Thin roof fragments and planks give the
/// native collapse silhouettes distinct from the larger structural blocks.
fn pile(index: usize, at: Vec2, radius: f32, kind: u8, tier: u8) -> Vec<Block> {
    (0..14)
        .map(|k| {
            let a = ((index as f64 * 12.9 + k as f64 * 7.1).sin() * 43758.5453) as f32;
            let rnd = |m: f32| {
                let q = ((a as f64 * f64::from(m) + f64::from(k)).sin() * 43758.5453) as f32;
                q - q.floor()
            };
            let masonry = matches!(kind, 2 | 3 | 22 | 26);
            let surface = match k % 7 {
                0 | 6 => 2,
                1 if !masonry => 3,
                5 if !masonry && tier > 0 => 4,
                4 if !masonry => 3,
                _ => k % 2,
            };
            let size = match surface {
                2 => Vec3::new(0.18, 0.15, 1.4 + rnd(3.0) * 1.4),
                3 => Vec3::new(0.28 + rnd(2.0) * 0.24, 0.08, 0.8 + rnd(4.0) * 0.65),
                4 => Vec3::new(0.37 + rnd(1.0) * 0.26, 0.07, 0.42 + rnd(3.0) * 0.30),
                _ => Vec3::new(
                    0.5 + rnd(1.0) * 0.7,
                    0.3 + rnd(2.0) * 0.5,
                    0.5 + rnd(4.0) * 0.7,
                ),
            };
            let angle = rnd(5.0) * 6.28;
            let reach = rnd(6.0) * radius * 0.9;
            Block {
                material: surface as usize,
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

fn marker(ruin: &[f32]) -> Marker {
    (ruin[0].to_bits(), ruin[1].to_bits())
}

fn resting_transform(block: &Block, origin: Vec2, floor: f32) -> Transform {
    Transform::from_xyz(
        block.at.x - origin.x,
        floor + block.lift,
        block.at.y - origin.y,
    )
    .with_rotation(Quat::from_euler(
        EulerRot::XYZ,
        block.rotation.x,
        block.rotation.y,
        block.rotation.z,
    ))
    .with_scale(block.size)
}

// New ruins alone animate. A save loaded with ruins already in it goes straight to the
// static piles. At the end, the very same debris transforms go into the merged meshes.
fn collapse(
    mut commands: Commands,
    time: Res<crate::simclock::SimClock>,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    scene: Res<WorldScene>,
    art: Res<RuinMaterials>,
    session: Option<NonSend<Session>>,
    mut state: ResMut<Collapses>,
    cameras: Query<&Transform, (With<Camera3d>, Without<FallingPart>)>,
    mut animated: Query<(&FallingPart, &mut Transform, Option<&RigidBody>)>,
) {
    let Some(session) = session else { return };
    let world = session.world();
    let now = time.elapsed_secs();
    let origin = scene.ground().origin();
    let key = (world.map_seed(), origin);
    let initial = state.world != Some(key) || world.tick() < state.tick;
    state.tick = world.tick();
    if initial {
        for entity in std::mem::take(&mut state.active).into_values().flatten() {
            commands.entity(entity).despawn();
        }
        state.settled.clear();
        state.world = Some(key);
        state.revision = state.revision.wrapping_add(1);
    }
    let ruins = world.ruins_flat();
    let seen: BTreeSet<_> = ruins.chunks_exact(6).map(marker).collect();
    state.settled.retain(|key, _| seen.contains(key));
    let mut finished = Vec::new();
    for (&key, entities) in &state.active {
        let alive = seen.contains(&key);
        let mut settled = Vec::new();
        for &entity in entities {
            let Ok((part, mut transform, body)) = animated.get_mut(entity) else {
                continue;
            };
            if part.canned {
                let t = (1.0 - (part.end - now) / 1.35).clamp(0.0, 1.0);
                transform.translation = part.start.translation.lerp(part.rest.translation, t * t);
                transform.rotation = part.start.rotation.slerp(part.rest.rotation, t);
            }
            if body.is_none() && (!part.canned || now >= part.end) {
                let at = transform.translation.xz() + origin;
                let ground = world.height_at(at.x, at.y);
                let rest = if transform.translation.is_finite()
                    && transform
                        .translation
                        .distance_squared(part.rest.translation)
                        < 225.0
                    && transform.translation.y - ground
                        < transform.scale.max_element() * 0.55 + 0.25
                {
                    *transform
                } else {
                    part.rest
                };
                settled.push((part.material, rest));
            }
        }
        if !alive || settled.len() == entities.len() {
            finished.push((key, alive, settled));
        }
    }
    for (key, alive, settled) in finished {
        if let Some(parts) = state.active.remove(&key) {
            for part in parts {
                commands.entity(part).despawn();
            }
        }
        if alive {
            state.settled.insert(key, settled);
        }
        state.revision = state.revision.wrapping_add(1);
    }
    let canned = options.resolve(*quality, &graphics, crate::renderer_options::Group::Physics)
        == Quality::Low;
    let eye = cameras.iter().next().map(|camera| camera.translation);
    if !initial {
        for (index, ruin) in ruins.chunks_exact(6).enumerate() {
            let key = marker(ruin);
            let centre = Vec2::new(ruin[0], ruin[1]);
            if state.seen.contains(&key)
                || eye.is_none_or(|eye| eye.xz().distance(centre - origin) > 160.0)
            {
                continue;
            }
            let mut active = Vec::with_capacity(14);
            for (i, block) in pile(index, centre, ruin[2], ruin[3] as u8, ruin[4] as u8)
                .into_iter()
                .enumerate()
            {
                let rest =
                    resting_transform(&block, origin, world.height_at(block.at.x, block.at.y));
                let lift = 1.0 + (i % 5) as f32 * ruin[2].min(4.0) * 0.45;
                let start = Transform {
                    translation: rest.translation + Vec3::Y * lift,
                    rotation: Quat::from_rotation_z(i as f32 * 0.72) * rest.rotation,
                    ..rest
                };
                let mut part = commands.spawn((
                    Mesh3d(art.1.clone()),
                    MeshMaterial3d(art.0[block.material].clone()),
                    start,
                    FallingPart {
                        material: block.material,
                        start,
                        rest,
                        end: now + 1.35,
                        canned,
                    },
                ));
                if !canned {
                    let radial = (block.at - centre).normalize_or_zero();
                    part.insert((
                        Debris::new(now, 4.5, f32::INFINITY),
                        dynamic(
                            Collider::cuboid(1.0, 1.0, 1.0),
                            Vec3::new(radial.x, 0.3, radial.y) * 1.25,
                            Vec3::new(1.0, 0.3, radial.x) * (1.0 + i as f32 * 0.13),
                            0.15,
                        ),
                    ));
                }
                active.push(part.id());
            }
            state.active.insert(key, active);
            state.revision = state.revision.wrapping_add(1);
        }
    }
    state.seen = seen;
}

#[derive(Default)]
struct Built {
    revision: Option<u64>,
    ruins: Vec<f32>,
    terrain: Vec<u32>,
    collapse: u32,
}

#[allow(clippy::too_many_arguments)]
fn sync_ruins(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    materials: Option<Res<RuinMaterials>>,
    mut meshes: ResMut<Assets<Mesh>>,
    piles: Query<Entity, With<RuinPile>>,
    collapses: Res<Collapses>,
    mut built: Local<Built>,
) {
    let (Some(session), Some(materials)) = (session, materials) else {
        return;
    };
    let revision = Some(session.revision());
    if revision == built.revision && collapses.revision == built.collapse {
        return;
    }
    built.revision = revision;
    // the player's own come first: they are the ones that fall before the player's eyes
    let mut places = vec![session.world()];
    places.extend(session.other_places().into_iter().map(|(_, world)| world));
    let (mut ruins, mut owners, mut terrain) = (Vec::new(), Vec::new(), Vec::new());
    for world in places {
        let own = world.ruins_flat();
        if !own.is_empty() {
            owners.extend(std::iter::repeat_n(world, own.len() / 6));
            terrain.push(world.terrain_version());
            ruins.extend(own);
        }
    }
    if ruins == built.ruins && terrain == built.terrain && collapses.revision == built.collapse {
        return;
    }
    built.ruins.clone_from(&ruins);
    built.terrain = terrain;
    built.collapse = collapses.revision;
    for entity in &piles {
        commands.entity(entity).despawn();
    }
    let ground = scene.ground();
    let origin = ground.origin();
    let mut parts: [(Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<u32>); 5] = Default::default();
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
        let marker = marker(ruin);
        if collapses.active.contains_key(&marker) {
            continue;
        }
        let fallback;
        let blocks = if let Some(settled) = collapses.settled.get(&marker) {
            settled
        } else {
            fallback = pile(index, centre, ruin[2], ruin[3] as u8, ruin[4] as u8)
                .into_iter()
                .map(|block| {
                    (
                        block.material,
                        resting_transform(
                            &block,
                            origin,
                            owners[index].height_at(block.at.x, block.at.y),
                        ),
                    )
                })
                .collect();
            &fallback
        };
        for &(material, transform) in blocks {
            let (part_positions, part_normals, part_indices) = &mut parts[material];
            let base = part_positions.len() as u32;
            part_positions.extend(
                positions
                    .iter()
                    .map(|&point| transform.transform_point(Vec3::from(point)).to_array()),
            );
            part_normals.extend(normals.iter().map(|&normal| {
                (transform.rotation * (Vec3::from(normal) / transform.scale))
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
        let blocks = pile(3, Vec2::new(100.0, -40.0), 5.0, 0, 2);
        assert_eq!(blocks.len(), 14);
        assert!(
            blocks
                .iter()
                .all(|block| block.at.distance(Vec2::new(100.0, -40.0)) <= 4.5 + 1e-3)
        );
        for material in [1, 2, 3, 4] {
            assert!(blocks.iter().any(|block| block.material == material));
        }
        // The same ruin always makes the same pile.
        assert_eq!(blocks, pile(3, Vec2::new(100.0, -40.0), 5.0, 0, 2));
    }
}
