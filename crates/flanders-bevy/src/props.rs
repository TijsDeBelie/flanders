//! Dressing props round working buildings: crates and barrels at the storehouse, baskets at the market and the bakery, a bucket at the well.
//! Deterministic from each building's position, so a village always looks the same; only those near the camera are spawned.

use bevy::{asset::LoadState, gltf::GltfAssetLabel, prelude::*};

use crate::{
    graphics::Quality,
    pbr_textures::AssetDirectory,
    scene::{Graphics, WorldScene},
    session::Session,
    terrain::WaterTiles,
};

/// Poly Haven (CC0) models, fetched by web/tools/bevy-scatter.mjs into scenery/.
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
            .add_systems(Update, dress.after(crate::terrain::refresh_foundations));
    }
}

#[derive(Resource)]
struct Kit([Option<Handle<WorldAsset>>; 8]);

#[derive(Default)]
struct Dressed {
    entities: Vec<Entity>,
    anchor: Option<Vec3>,
    quality: Option<Quality>,
    revision: Option<(u32, u32)>,
    loaded: bool,
}

fn prepare(mut commands: Commands, directory: Res<AssetDirectory>, server: Res<AssetServer>) {
    commands.insert_resource(Kit(MODELS.map(|name| {
        let path = format!("scenery/{name}/model.gltf");
        directory
            .0
            .join(&path)
            .is_file()
            .then(|| server.load(GltfAssetLabel::Scene(0).from_asset(path)))
    })));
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
    camera: Single<&Transform, With<Camera3d>>,
    kit: Res<Kit>,
    server: Res<AssetServer>,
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
    let eye = camera.translation;
    let revision = Some((world.terrain_version(), world.building_count()));
    let origin = scene.ground().origin();
    let loaded = kit.0.iter().flatten().all(|asset| {
        server.is_loaded_with_dependencies(asset)
            || matches!(server.load_state(asset), LoadState::Failed(_))
    });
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
    if quality == Quality::Low || !loaded {
        return;
    }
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
            let Some(handle) = &kit.0[model] else { continue };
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
                dressed.entities.push(
                    commands
                        .spawn((
                            WorldAssetRoot(handle.clone()),
                            Transform::from_xyz(local.x, height - 0.02, local.y)
                                .with_rotation(turn)
                                .with_scale(Vec3::splat(size)),
                        ))
                        .id(),
                );
            }
        }
        // Clipped hedges: a short row of shrubs squashed low and long, along one side of a home or a garden.
        let rows = hedge_rows(kind);
        let Some(handle) = &kit.0[SHRUB] else { continue };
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
                dressed.entities.push(
                    commands
                        .spawn((
                            WorldAssetRoot(handle.clone()),
                            Transform::from_xyz(local.x, height - 0.03, local.y)
                                .with_rotation(Quat::from_rotation_y(-along.y.atan2(along.x)))
                                .with_scale(Vec3::new(1.35, 0.8, 0.9) * jitter),
                        ))
                        .id(),
                );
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
