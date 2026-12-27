//! Morning mist (web/src/render/mist.ts): sheets of haze lie over the rivers, the lakes and the low
//! meadows beside them at dawn, and burn off as the sun climbs. The sheets follow the camera and
//! drift with the wind. Unlike the browser's they know how high the ground is under them, so they
//! thin out up the banks in place of ending in a line. Ultra has lit banks of fog too (storm.rs).

use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::Indices,
    pbr::DistanceFog,
    prelude::*,
    render::render_resource::{AsBindGroup, PrimitiveTopology},
    shader::ShaderRef,
};

use crate::{
    atmosphere::{self, smooth},
    camera::Orbit,
    scene::WorldScene,
    session::Session,
};

/// Half the side of the sheets, their cells to a side and how high they lie above the rivers.
const HALF: f32 = 336.0;
const CELLS: usize = 96;
const CELL: f32 = HALF * 2.0 / CELLS as f32;
const LAYERS: [f32; 2] = [0.4, 1.5];
/// The sheets are laid again when the camera has moved this many cells.
const STEP: f32 = CELL * 6.0;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(crate) struct MistMaterial {
    /// The colour, and how thick the mist is.
    #[uniform(0)]
    colour: Vec4,
    /// What the camera looks at, half the side of the sheets, and the scene clock in seconds.
    #[uniform(1)]
    place: Vec4,
}

impl Material for MistMaterial {
    fn vertex_shader() -> ShaderRef {
        "embedded://flanders_bevy/mist.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "embedded://flanders_bevy/mist.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
}

pub(crate) struct MistPlugin;

impl Plugin for MistPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "mist.wesl");
        app.add_plugins(MaterialPlugin::<MistMaterial>::default())
            .add_systems(Startup, spawn)
            .add_systems(Update, lie);
    }
}

/// How misty the morning is at a time of day (0 midnight, 0.25 sunrise, 0.5 noon).
fn mist_at(phase: f32) -> f32 {
    smooth(0.17, 0.24, phase) * (1.0 - smooth(0.30, 0.40, phase))
}

fn spawn(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<MistMaterial>>,
) {
    if session.is_none() {
        return;
    }
    commands.spawn((
        Mesh3d(meshes.add(sheets(Vec2::ZERO, &|_| None))),
        MeshMaterial3d(materials.add(MistMaterial { colour: Vec4::ZERO, place: Vec4::ZERO })),
        Transform::IDENTITY,
        Visibility::Hidden,
        NoFrustumCulling,
        NotShadowCaster,
    ));
}

/// The sheets round `middle`: each corner knows how deep the mist is there (nothing where the
/// ground stands above it) and which sheet it belongs to.
fn sheets(middle: Vec2, ground: &dyn Fn(Vec2) -> Option<f32>) -> Mesh {
    let side = CELLS + 1;
    let base = game_core::natural_river_level();
    let grid: Vec<(Vec2, f32)> = (0..side * side)
        .map(|n| {
            let at = middle + Vec2::new((n % side) as f32, (n / side) as f32) * CELL - HALF;
            (at, ground(at).unwrap_or(f32::MAX))
        })
        .collect();
    let mut positions = Vec::with_capacity(grid.len() * LAYERS.len());
    let mut depths = Vec::with_capacity(grid.len() * LAYERS.len());
    let mut indices = Vec::with_capacity(CELLS * CELLS * 6 * LAYERS.len());
    for (layer, up) in LAYERS.into_iter().enumerate() {
        let first = positions.len() as u32;
        let y = base + up;
        for &(at, ground) in &grid {
            positions.push([at.x, y, at.y]);
            depths.push([smooth(-0.6, 2.2, y - ground), layer as f32]);
        }
        for row in 0..CELLS {
            for column in 0..CELLS {
                let corner = row * side + column;
                // (cells with no mist over them are left out)
                let corners = [corner, corner + 1, corner + side, corner + side + 1];
                if corners.iter().all(|&n| depths[first as usize + n][0] <= 0.0) {
                    continue;
                }
                let [a, b, c, d] = corners.map(|n| first + n as u32);
                indices.extend([a, c, b, b, c, d]);
            }
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, depths)
        .with_inserted_indices(Indices::U32(indices))
}

fn lie(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    camera: Option<Single<(&Orbit, &DistanceFog)>>,
    motion: Res<atmosphere::SceneMotion>,
    mist: Option<Single<(&Mesh3d, &MeshMaterial3d<MistMaterial>, &mut Visibility)>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<MistMaterial>>,
    mut laid: Local<Option<(Vec2, u64)>>,
) {
    let (Some(session), Some(camera), Some(mist)) = (session, camera, mist) else {
        return;
    };
    let (mesh, material, mut visible) = mist.into_inner();
    let (orbit, fog) = *camera;
    let amount = mist_at(atmosphere::day_phase(session.world().tick(), 0.0));
    if amount < 0.01 {
        visible.set_if_neq(Visibility::Hidden);
        return;
    }
    let centre = orbit.centre().xz();
    let revision = session.revision();
    if laid.is_none_or(|(at, land)| land != revision || at.distance(centre) > STEP) {
        let middle = (centre / CELL).round() * CELL;
        let ground = scene.ground();
        if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
            *mesh = sheets(middle, &|at| ground.height_afar(at));
        }
        *laid = Some((middle, revision));
    }
    let haze = fog.color.to_linear().to_vec3().lerp(Vec3::splat(0.8), 0.3);
    if let Some(mut material) = materials.get_mut(&material.0) {
        material.colour = haze.extend(amount);
        material.place = Vec4::new(centre.x, centre.y, HALF, motion.elapsed_seconds());
    }
    visible.set_if_neq(Visibility::Visible);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mist_lies_on_low_ground_at_dawn_only() {
        assert!(mist_at(0.27) > 0.95);
        for phase in [0.0, 0.1, 0.45, 0.8] {
            assert_eq!(mist_at(phase), 0.0);
        }
        let base = game_core::natural_river_level();
        let count = |height: f32| {
            sheets(Vec2::ZERO, &|_| Some(height)).indices().map_or(0, Indices::len)
        };
        assert_eq!(count(base + 9.0), 0);
        assert_eq!(count(base - 3.0), CELLS * CELLS * 6 * LAYERS.len());
    }
}
