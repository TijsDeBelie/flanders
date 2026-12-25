//! Dressing props round working buildings: crates and barrels at the storehouse, baskets at the market and the bakery, a bucket at the well.
//! Deterministic from each building's position, so a village always looks the same; only those near the camera are spawned.
//!
//! The models are made to be looked at up close: a basket has 22,000 triangles, and a file with shrubs holds four of
//! them side by side, 27,000 together. A hedge is made of single shrubs, and what stands further off gets a lighter
//! shape, made once when the models are there.

use bevy::{
    gltf::{Gltf, GltfMesh, GltfNode},
    platform::collections::HashMap,
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
};

use crate::{
    building_lod::{coarser, flat_leaves},
    graphics::Quality,
    pbr_textures::AssetDirectory,
    scene::{Graphics, WorldScene},
    scenery::Scenery,
    session::Session,
    terrain::WaterTiles,
};

/// Poly Haven (CC0) models, fetched by tools/assets/bevy-scatter.mjs into scenery/.
const MODELS: [&str; 8] = [
    "wooden_crate_01",
    "wooden_crate_02",
    "wooden_barrels_01",
    "wine_barrel_01",
    "wooden_bucket_01",
    "wicker_basket_01",
    "shrub_02",
    "shrub_03",
];
const CRATE: usize = 0;
const CRATE_B: usize = 1;
const BARRELS: usize = 2;
const BARREL: usize = 3;
const BUCKET: usize = 4;
const BASKET: usize = 5;
const SHRUB: usize = 6;
const SHRUB_B: usize = 7;

/// How far from the camera props are placed.
const RADIUS: f32 = 70.0;

pub(crate) struct PropsPlugin;

impl Plugin for PropsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, prepare)
            .add_systems(Update, (make, dress.after(crate::terrain::refresh_foundations)).chain());
    }
}

/// How far from the camera the full models are used.
fn near(quality: Quality) -> f32 {
    match quality {
        Quality::Low | Quality::Medium => 22.0,
        Quality::High => 40.0,
        Quality::Ultra => RADIUS + 12.0,
    }
}
/// How close two corners of a solid thing must be to become one in its lighter shape.
const COARSE: f32 = 0.05;

/// One thing to set down: its meshes with their materials, up close and further off.
#[derive(Default)]
struct Thing {
    parts: Vec<(Handle<Mesh>, Handle<Mesh>, Handle<StandardMaterial>)>,
}

/// The same before it is a mesh of the game: up close, further off, and which material of the file.
type Made = Vec<Vec<(Mesh, Option<Mesh>, usize)>>;

#[derive(Resource)]
struct Kit {
    files: [Option<Handle<Gltf>>; 8],
    making: Option<Task<Vec<Made>>>,
    /// For each file the things in it to choose from.
    things: Option<Vec<Vec<Thing>>>,
}

fn path(name: &str) -> String {
    format!("scenery/{name}/model.gltf")
}

/// Reads the models once they are loaded, and makes their lighter shapes in the background.
fn make(
    mut kit: ResMut<Kit>,
    server: Res<AssetServer>,
    scenery: Res<Scenery>,
    files: Res<Assets<Gltf>>,
    (nodes, shapes): (Res<Assets<GltfNode>>, Res<Assets<GltfMesh>>),
    mut meshes: ResMut<Assets<Mesh>>,
) {
    if kit.things.is_some() {
        return;
    }
    if let Some(task) = &mut kit.making {
        let Some(made) = block_on(poll_once(task)) else { return };
        kit.making = None;
        kit.things = Some(
            made.into_iter()
                .zip(MODELS)
                .map(|(things, name)| {
                    let mut thing = |parts: Vec<(Mesh, Option<Mesh>, usize)>| Thing {
                        parts: parts
                            .into_iter()
                            .map(|(near, far, material)| {
                                let near = meshes.add(near);
                                let far = far.map_or_else(|| near.clone(), |far| meshes.add(far));
                                (near, far, server.load(format!("{}#Material{material}/std", path(name))))
                            })
                            .collect(),
                    };
                    things.into_iter().map(&mut thing).collect()
                })
                .collect(),
        );
        return;
    }
    let settled = kit.files.iter().flatten().all(|file| {
        !scenery.reads(file)
    });
    if !settled {
        return;
    }
    let read = |file: &Option<Handle<Gltf>>| -> Vec<(Transform, Vec<(Mesh, usize)>)> {
        let Some(file) = file.as_ref().and_then(|file| files.get(file)) else { return Vec::new() };
        file.nodes
            .iter()
            .filter_map(|node| {
                let node = nodes.get(node)?;
                let parts = shapes.get(node.mesh.as_ref()?)?.primitives.iter().filter_map(|part| {
                    let material = file.materials.iter().position(|one| Some(one) == part.material.as_ref())?;
                    Some((meshes.get(&part.mesh)?.clone(), material))
                });
                Some((node.transform, parts.collect()))
            })
            .collect()
    };
    let raw: Vec<_> = kit.files.iter().map(read).collect();
    kit.making = Some(AsyncComputeTaskPool::get().spawn(async move {
        raw.into_iter().enumerate().map(|(model, nodes)| shaped(nodes, model)).collect()
    }));
}

/// The things a file holds: every shrub by itself, and of the rest all of it together.
fn shaped(nodes: Vec<(Transform, Vec<(Mesh, usize)>)>, model: usize) -> Made {
    let plant = matches!(model, SHRUB | SHRUB_B);
    let lighter = |(near, material): (Mesh, usize)| {
        let far = if plant { flat_leaves(&near) } else { coarser(&near, COARSE) };
        (near, far, material)
    };
    if model == SHRUB {
        return nodes.into_iter().map(|(_, parts)| parts.into_iter().map(lighter).collect()).collect();
    }
    let mut whole: HashMap<usize, Mesh> = HashMap::new();
    for (place, parts) in nodes {
        for (mesh, material) in parts {
            let mesh = mesh.transformed_by(place);
            match whole.get_mut(&material) {
                Some(all) => _ = all.merge(&mesh),
                None => _ = whole.insert(material, mesh),
            }
        }
    }
    let mut parts: Vec<_> = whole.into_iter().map(|(material, mesh)| (mesh, material)).collect();
    parts.sort_by_key(|part| part.1);
    if parts.is_empty() { Vec::new() } else { vec![parts.into_iter().map(lighter).collect()] }
}

#[derive(Default)]
struct Dressed {
    entities: Vec<Entity>,
    anchor: Option<Vec3>,
    quality: Option<Quality>,
    revision: Option<(u32, u32)>,
    loaded: bool,
}

fn prepare(mut commands: Commands, directory: Res<AssetDirectory>, server: Res<AssetServer>, mut scenery: ResMut<Scenery>) {
    commands.insert_resource(Kit {
        files: MODELS.map(|name| directory.0.join(path(name)).is_file().then(|| scenery.read(&server, path(name)))),
        making: None,
        things: None,
    });
}

/// What stands round a building of this kind: (model, how many).
fn kit_for(kind: u8) -> &'static [(usize, u32)] {
    match kind {
        25 => &[(CRATE, 2), (CRATE_B, 1), (BARRELS, 1), (BARREL, 1)],
        28 => &[(BASKET, 3), (CRATE_B, 2), (BARREL, 1)],
        13 => &[(BARREL, 1), (BUCKET, 2)],
        43 => &[(BASKET, 2), (BUCKET, 1)],
        41 => &[(BASKET, 2), (BARREL, 1)],
        16 => &[(BUCKET, 1)],
        // homes get a shrub or two against the wall: the understory the references show round every house
        0 => &[(SHRUB, 1), (SHRUB_B, 1)],
        20 => &[(CRATE, 2), (CRATE_B, 2), (BARRELS, 1)],
        _ => &[],
    }
}

#[allow(clippy::too_many_arguments)]
fn dress(
    mut commands: Commands,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    camera: Single<(&Transform, &Projection), With<Camera3d>>,
    kit: Res<Kit>,
    scene: Res<WorldScene>,
    session: Option<NonSend<Session>>,
    water: Option<Res<WaterTiles>>,
    mut dressed: Local<Dressed>,
) {
    let quality = options.resolve(
        *quality,
        &graphics,
        crate::renderer_options::Group::Vegetation,
    );
    let Some(session) = session else { return };
    let world = session.world();
    let eye = camera.0.translation;
    let near = near(quality) / crate::camera::shrinking(camera.1);
    let revision = Some((world.terrain_version(), world.building_count()));
    let origin = scene.ground().origin();
    let loaded = kit.things.is_some();
    if dressed.quality == Some(quality)
        && dressed.revision == revision
        && dressed.loaded == loaded
        && dressed
            .anchor
            .is_some_and(|last| last.distance_squared(eye) < 12.0 * 12.0)
    {
        return;
    }
    for entity in dressed.entities.drain(..) {
        commands.entity(entity).try_despawn();
    }
    dressed.quality = Some(quality);
    dressed.revision = revision;
    dressed.anchor = Some(eye);
    dressed.loaded = loaded;
    if quality == Quality::Low {
        return;
    }
    let Some(kit) = &kit.things else { return };
    let mut put = |model: usize, pick: f32, place: Transform| {
        let Some(thing) = kit[model].get((pick * kit[model].len() as f32) as usize) else { return };
        let up_close = place.translation.distance_squared(eye) < near.powi(2);
        for (full, lighter, material) in &thing.parts {
            let mesh = if up_close { full } else { lighter };
            dressed.entities.push(commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), place)).id());
        }
    };
    let ground = scene.ground();
    // (those of the player's own village first, so that these keep the things they have)
    let buildings = session.rows_near(eye.xz() + origin, RADIUS, game_core::World::buildings_flat);
    let footprints: Vec<(Vec2, f32)> = buildings
        .chunks_exact(10)
        .map(|b| (Vec2::new(b[2], b[3]), game_core::footprint_of(b[0] as u8, b[1] as u8)))
        .collect();
    for (index, b) in buildings.chunks_exact(10).enumerate() {
        let (kind, centre) = (b[0] as u8, Vec2::new(b[2], b[3]));
        let things = kit_for(kind);
        // Only those near the camera. (A building under construction is a site of its own kind, with no kit; its status
        // says nothing about whether it is built: a house is passive, a store idle.)
        if (things.is_empty() && hedge_rows(kind) == 0) || (centre - origin).distance_squared(eye.xz()) > RADIUS * RADIUS {
            continue;
        }
        let radius = footprints[index].1;
        let mut slot = 0u32;
        for &(model, count) in things {
            for n in 0..count {
                slot += 1;
                let seed = (index as u32).wrapping_mul(7919).wrapping_add(slot * 104_729);
                let angle = hash(seed, 1) * std::f32::consts::TAU;
                let reach = radius + 0.9 + hash(seed, 2) * 1.6;
                let point = centre + Vec2::from_angle(angle) * reach;
                // not inside a neighbour, not in water, not on a cliff
                if footprints
                    .iter()
                    .enumerate()
                    .any(|(other, (at, r))| other != index && at.distance(point) < r + 0.7)
                {
                    continue;
                }
                let local = point - origin;
                let Some(height) = ground.height_afar(local).filter(|h| *h > 0.8) else { continue };
                let step = ground.height_afar(local + Vec2::splat(0.6)).map_or(0.0, |h| (h - height).abs());
                if step > 0.35
                    || water
                        .as_ref()
                        .is_some_and(|water| water.level_at(ground, local, 0.01) >= height)
                {
                    continue;
                }
                let size = 0.9 + hash(seed, 3) * 0.25;
                let turn = Quat::from_rotation_y(hash(seed, 4) * std::f32::consts::TAU);
                let _ = n;
                let place = Transform::from_xyz(local.x, height - 0.02, local.y)
                    .with_rotation(turn)
                    .with_scale(Vec3::splat(size));
                put(model, hash(seed, 5), place);
            }
        }
        // Clipped hedges: a short row of shrubs squashed low and long, along one side of a home or a garden.
        let rows = hedge_rows(kind);
        for row in 0..rows {
            let seed = (index as u32).wrapping_mul(6361).wrapping_add(row * 15_485_863);
            let angle = hash(seed, 11) * std::f32::consts::TAU;
            let outward = Vec2::from_angle(angle);
            let along = outward.perp();
            let reach = radius + 1.2;
            for k in -2i32..=2 {
                let point = centre + outward * reach + along * (k as f32 * 1.15);
                if footprints
                    .iter()
                    .enumerate()
                    .any(|(other, (at, r))| other != index && at.distance(point) < r + 0.7)
                {
                    continue;
                }
                let local = point - origin;
                let Some(height) = ground.height_afar(local).filter(|h| *h > 0.8) else { continue };
                let step = ground.height_afar(local + Vec2::splat(0.6)).map_or(0.0, |h| (h - height).abs());
                if step > 0.35
                    || water
                        .as_ref()
                        .is_some_and(|water| water.level_at(ground, local, 0.01) >= height)
                {
                    continue;
                }
                let jitter = 0.9 + hash(seed, 20 + k as u32) * 0.2;
                let place = Transform::from_xyz(local.x, height - 0.03, local.y)
                    .with_rotation(Quat::from_rotation_y(-along.y.atan2(along.x)))
                    .with_scale(Vec3::new(1.35, 0.8, 0.9) * jitter);
                put(SHRUB, hash(seed, (40 + k) as u32), place);
            }
        }
    }
}

/// How many hedge rows stand round a building of this kind.
fn hedge_rows(kind: u8) -> u32 {
    match kind {
        0 => 1,
        30 | 31 => 2,
        _ => 0,
    }
}

fn hash(seed: u32, salt: u32) -> f32 {
    let h = seed.wrapping_mul(0x9e37_79b9) ^ salt.wrapping_mul(0x85eb_ca6b);
    let m = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    ((m ^ (m >> 15)) >> 8) as f32 / 16_777_216.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn working_buildings_and_homes_have_props_and_walls_do_not() {
        assert!(!kit_for(25).is_empty() && !kit_for(28).is_empty() && !kit_for(0).is_empty());
        assert!(kit_for(2).is_empty() && kit_for(17).is_empty());
    }

    /// A leaf card of 5 by 5 squares, bent, `at` metres along.
    fn leaf(at: f32) -> Mesh {
        let mut mesh = Plane3d::default().mesh().size(0.4, 0.4).subdivisions(4).build();
        if let Some(bevy::mesh::VertexAttributeValues::Float32x3(places)) = mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION) {
            for place in places {
                place[1] += place[0] * place[0];
            }
        }
        mesh.translated_by(Vec3::X * at)
    }

    #[test]
    fn far_off_a_leaf_is_one_flat_card() {
        let mut plant = leaf(0.0);
        plant.merge(&leaf(1.0)).unwrap();
        assert_eq!(plant.indices().unwrap().len() / 3, 100);
        let far = flat_leaves(&plant).unwrap();
        assert_eq!(far.indices().unwrap().len() / 3, 4);
        assert_eq!(far.count_vertices(), 8);
    }

    #[test]
    fn every_shrub_of_a_file_is_a_thing_of_its_own() {
        let nodes = || (0..4).map(|i| (Transform::from_xyz(i as f32, 0.0, 0.0), vec![(leaf(0.0), 0)])).collect::<Vec<_>>();
        assert_eq!(shaped(nodes(), SHRUB).len(), 4);
        let bed = shaped(nodes(), SHRUB_B);
        assert_eq!((bed.len(), bed[0].len()), (1, 1));
        assert_eq!(bed[0][0].0.indices().unwrap().len() / 3, 200, "all four plants of the bed");
        assert!(shaped(Vec::new(), CRATE).is_empty());
    }

    #[test]
    fn homes_and_gardens_get_hedges() {
        assert!(hedge_rows(0) > 0 && hedge_rows(30) > 0 && hedge_rows(2) == 0);
    }

    #[test]
    fn placement_hash_is_stable_and_spread() {
        assert_eq!(hash(5, 1), hash(5, 1));
        let values: Vec<f32> = (0..50).map(|i| hash(i, 1)).collect();
        assert!(values.iter().all(|v| (0.0..1.0).contains(v)));
        assert!(values.iter().cloned().fold(0.0, f32::max) > 0.8);
    }
}
