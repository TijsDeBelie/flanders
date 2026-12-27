use bevy::{gltf::Gltf, light::NotShadowCaster, prelude::*};

use crate::{
    forest::Forest,
    graphics::Quality,
    grass::Clearance,
    pbr_textures::AssetDirectory,
    scene::{Graphics, WorldScene},
    scenery::Scenery,
    session::Session,
    terrain::WaterTiles,
};

/// The first four also have a cheap stand-in; the rest (litter and meadow plants) only appear as the real model.
const MODELS: [&str; 8] = [
    "boulder_01",
    "rock_moss_set_01",
    "fern_02",
    "tree_stump_01",
    "dry_branches_medium_01",
    "dandelion_01",
    "shrub_01",
    "stone_01",
];
const CHEAP: usize = 4;

pub(crate) struct ScatterPlugin;

impl Plugin for ScatterPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, prepare)
            .add_systems(Update, scatter.after(crate::terrain::refresh_foundations));
    }
}

#[derive(Resource)]
struct Artwork {
    /// Read once a preset shows them: High and Ultra.
    near: Option<[Option<Handle<Gltf>>; 8]>,
    rock: Handle<Mesh>,
    pebble: Handle<StandardMaterial>,
    plant: Handle<StandardMaterial>,
}

fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(Artwork {
        near: None,
        rock: meshes.add(Sphere::new(0.5).mesh().ico(0).expect("icosahedron")),
        pebble: materials.add(StandardMaterial {
            base_color: Color::srgb(0.45, 0.41, 0.34),
            perceptual_roughness: 0.97,
            ..default()
        }),
        plant: materials.add(StandardMaterial {
            base_color: Color::srgb(0.30, 0.42, 0.12),
            perceptual_roughness: 0.98,
            ..default()
        }),
    });
}

#[derive(Default)]
struct Patch {
    entities: Vec<Entity>,
    anchor: Option<Vec3>,
    quality: Option<Quality>,
    revision: Option<(u32, u32, u32)>,
    loaded: bool,
    /// The houses and roads as they were at `revision`.
    clearance: Option<Clearance>,
}

fn scatter(
    mut commands: Commands,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    camera: Single<&Transform, With<Camera3d>>,
    (mut artwork, files, mut scenery): (ResMut<Artwork>, Res<Assets<Gltf>>, ResMut<Scenery>),
    (server, directory): (Res<AssetServer>, Res<AssetDirectory>),
    forest: Option<Res<Forest>>,
    scene: Res<WorldScene>,
    (session, camps): (Option<NonSend<Session>>, Res<crate::field::Camps>),
    water: Option<Res<WaterTiles>>,
    mut patch: Local<Patch>,
) {
    let quality = options.resolve(
        *quality,
        &graphics,
        crate::renderer_options::Group::Vegetation,
    );
    let eye = camera.translation;
    let revision = session.as_ref().map(|session| {
        let world = session.world();
        (world.terrain_version(), world.building_count(), camps.version)
    });
    if quality.enhanced() && artwork.near.is_none() {
        artwork.near = Some(MODELS.map(|kind| {
            let path = format!("scenery/{kind}/model.gltf");
            directory.0.join(&path).is_file().then(|| scenery.read(&server, path))
        }));
    }
    let loaded = artwork.near.iter().flatten().flatten().all(|file| !scenery.reads(file));
    if patch.quality == Some(quality)
        && patch.revision == revision
        && !scene.is_changed()
        && !forest.as_ref().is_some_and(|forest| forest.is_added())
        && patch.loaded == loaded
        && patch
            .anchor
            .is_some_and(|last| last.distance_squared(eye) < 8.0 * 8.0)
    {
        return;
    }
    for entity in patch.entities.drain(..) {
        commands.entity(entity).despawn();
    }
    patch.quality = Some(quality);
    if patch.revision != revision || patch.clearance.is_none() {
        patch.clearance = session.as_ref().map(|session| Clearance::with_camps(session.world(), &camps));
    }
    patch.revision = revision;
    patch.anchor = Some(eye);
    patch.loaded = loaded;
    let (radius, spacing) = match quality {
        Quality::Low => return,
        Quality::Medium => (56.0, 7.0),
        Quality::High => (96.0, 5.0),
        Quality::Ultra => (120.0, 4.0),
    };
    let ground = scene.ground();
    let origin = ground.origin();
    let centre = eye.xz() + origin;
    let trees = forest
        .as_ref()
        .map_or_else(Vec::new, |forest| forest.trees_near(eye.xz(), radius + 8.0));
    let patch = &mut *patch;
    let clearance = patch.clearance.as_ref().unwrap_or_else(|| scene.clearance());
    let first = ((centre - radius) / spacing).floor().as_ivec2();
    let last = ((centre + radius) / spacing).ceil().as_ivec2();
    for z in first.y..=last.y {
        for x in first.x..=last.x {
            let point = (Vec2::new(x as f32, z as f32)
                + Vec2::new(random(x, z, 1), random(x, z, 2)))
                * spacing;
            let local = point - origin;
            if centre.distance_squared(point) > radius * radius || clearance.blocked(point) {
                continue;
            }
            let Some(height) = ground.height(local).filter(|height| *height > 0.8) else {
                continue;
            };
            if water
                .as_ref()
                .is_some_and(|water| water.level_at(ground, local, 0.01) >= height)
            {
                continue;
            }
            let shade = trees.iter().any(|tree| tree.distance_squared(local) < 36.0);
            let slope = ground
                .height(local + Vec2::splat(1.0))
                .map_or(0.0, |h| (h - height).abs());
            let chance = random(x, z, 3);
            let kind = if slope > 0.60 && chance < 0.32 {
                0
            } else if shade && chance < 0.22 {
                2
            } else if shade && chance < 0.26 {
                3
            } else if shade && chance < 0.40 {
                4
            } else if !shade && chance < 0.30 && slope < 0.3 {
                5
            } else if !shade && chance < 0.36 && slope < 0.3 {
                6
            } else if chance < 0.13 {
                1
            } else if chance < 0.45 && slope > 0.25 {
                7
            } else {
                continue;
            };
            // litter and meadow plants have no stand-in: only the real model, near the camera, never at Medium
            if kind >= CHEAP
                && (quality == Quality::Medium
                    || eye.distance_squared(Vec3::new(local.x, height, local.y)) > 40.0 * 40.0)
            {
                continue;
            }
            let position = Vec3::new(local.x, height - 0.06, local.y);
            let rotation = Quat::from_rotation_y(random(x, z, 4) * std::f32::consts::TAU);
            let size = 0.42 + random(x, z, 5) * 0.52;
            let transform = Transform::from_translation(position).with_rotation(rotation);
            let near = artwork
                .near
                .as_ref()
                .and_then(|near| near[kind].as_ref())
                .filter(|_| loaded && quality != Quality::Medium && eye.distance_squared(position) < 40.0 * 40.0)
                .and_then(|file| files.get(file)?.scenes.first());
            if kind >= CHEAP && near.is_none() {
                continue;
            }
            let entity = if let Some(model) = near {
                commands
                    .spawn((
                        WorldAssetRoot(model.clone()),
                        transform.with_scale(Vec3::splat(size)),
                    ))
                    .id()
            } else {
                let material = if kind == 2 {
                    &artwork.plant
                } else {
                    &artwork.pebble
                };
                let scale = if kind == 2 {
                    Vec3::new(0.8, 0.25, 0.75)
                } else {
                    Vec3::new(0.65, 0.42, 0.47)
                };
                commands
                    .spawn((
                        Mesh3d(artwork.rock.clone()),
                        MeshMaterial3d(material.clone()),
                        transform.with_scale(scale * size),
                        NotShadowCaster,
                    ))
                    .id()
            };
            patch.entities.push(entity);
        }
    }
}

fn random(x: i32, z: i32, salt: u32) -> f32 {
    let hash = (x as u32).wrapping_mul(0x9e37_79b9)
        ^ (z as u32).wrapping_mul(0x85eb_ca6b)
        ^ salt.wrapping_mul(0xc2b2_ae35);
    let mixed = (hash ^ (hash >> 16)).wrapping_mul(0x7feb_352d);
    ((mixed ^ (mixed >> 15)) >> 8) as f32 / 16_777_216.0
}
