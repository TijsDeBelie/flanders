use bevy::{
    asset::RenderAssetUsages, gltf::Gltf, light::NotShadowCaster, prelude::*,
    render::render_resource::PrimitiveTopology,
};
use game_core::World;

use crate::{
    atmosphere::SceneMotion,
    camera::Orbit,
    graphics::Quality,
    grass::{GrassMaterial, GrassTrails},
    scene::{Graphics, ModelLibrary, WorldScene},
    session::Session,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Growth {
    Tilled,
    Sprouts,
    Green,
    Ripe,
    Cut,
    Stubble,
}

impl Growth {
    fn at(tick: u64) -> Self {
        match (tick / 240) % 40 {
            0..=2 => Self::Tilled,
            3..=8 => Self::Sprouts,
            9..=17 => Self::Green,
            18..=23 => Self::Ripe,
            24..=26 => Self::Cut,
            _ => Self::Stubble,
        }
    }

    fn plant(self, garden: bool, row: usize) -> (f32, Vec3) {
        let (height, rgb) = match self {
            Self::Tilled => (0.0, [89, 60, 38]),
            Self::Sprouts => (0.13, [110, 150, 43]),
            Self::Green if garden => (
                0.46,
                [[85, 145, 53], [115, 59, 45], [156, 129, 59]][row % 3],
            ),
            Self::Ripe if garden => (
                0.48,
                [[65, 110, 45], [156, 80, 52], [176, 138, 64]][row % 3],
            ),
            Self::Green => (0.62, [126, 151, 59]),
            Self::Ripe => (0.92, [196, 146, 62]),
            Self::Cut => (0.16, [155, 115, 49]),
            Self::Stubble => (0.07, [130, 102, 61]),
        };
        (
            height,
            Color::srgb_u8(rgb[0], rgb[1], rgb[2]).to_linear().to_vec3(),
        )
    }
}

#[derive(Default)]
pub(crate) struct CropView {
    entity: Option<Entity>,
    cached: Option<(Growth, Quality, u64, Vec2)>,
}

/// How far off crops are drawn.
const SEEN: f32 = 225.0;

type Plot = (f32, f32, f32, f32);
const FARM_PLOTS: [Plot; 4] = [
    (0.0, 1.4, 10.4, 8.4),
    (7.9, 1.4, 5.0, 8.4),
    (0.0, 8.0, 10.4, 4.6),
    (7.9, 8.0, 5.0, 4.6),
];

pub(crate) fn draw_crops(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    library: Option<Res<ModelLibrary>>,
    gltf: Res<Assets<Gltf>>,
    scene: Res<WorldScene>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    quality: Res<Quality>,
    camera: Single<&Orbit>,
    motion: Res<SceneMotion>,
    trails: Res<GrassTrails>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<GrassMaterial>>,
    mut view: Local<CropView>,
) {
    let Some(session) = session else { return };
    if !library
        .as_ref()
        .and_then(|library| gltf.get(&library.0))
        .is_some_and(|model| model.named_nodes.contains_key("native-crop-beds"))
    {
        return;
    }
    let origin = scene.ground().origin();
    let stage = Growth::at(session.world().tick());
    let quality = options.resolve(
        *quality,
        &graphics,
        crate::renderer_options::Group::Vegetation,
    );
    let focus = (camera.centre().xz() / 24.0).floor() * 24.0;
    let places = session.places_near(focus + origin, SEEN);
    let versions = places.iter().fold(0_u64, |all, &(tag, world)| {
        let own = u64::from(world.map_version()) << 32 | u64::from(tag.cast_unsigned());
        all.wrapping_mul(1_000_003) ^ own
    });
    let signature = (stage, quality, versions, focus);
    if view.cached == Some(signature) {
        return;
    }
    view.cached = Some(signature);
    let mut batch = CropBatch::default();
    let buildings = session.rows_near(focus + origin, SEEN, World::buildings_flat);
    for building in buildings.chunks_exact(10) {
        let kind = building[0] as u8;
        if !matches!(kind, 1 | 30) {
            continue;
        }
        let position = Vec2::new(building[2], building[3]) - origin;
        if position.distance_squared(focus) > SEEN * SEEN {
            continue;
        }
        let transform = Transform::from_xyz(position.x, building[5], position.y).with_rotation(
            Quat::from_rotation_y(building[4] * std::f32::consts::FRAC_PI_4),
        );
        if kind == 1 {
            for &(x, z, width, depth) in &FARM_PLOTS[..=building[1].clamp(0.0, 3.0) as usize] {
                let columns = (width / 0.62) as usize;
                let rows = (depth / 1.05) as usize;
                for row in 0..rows {
                    let row_z = z - depth * 0.5 + (row as f32 + 0.5) * 1.05;
                    batch.row(transform, Vec2::new(x, row_z), width - 0.5, origin);
                    for column in 0..columns {
                        if quality == Quality::Low && column % 2 == 1 {
                            continue;
                        }
                        let at =
                            Vec3::new(x - width * 0.5 + (column as f32 + 0.5) * 0.62, 0.16, row_z);
                        batch.plant(transform, at, origin, stage, false, row + column);
                    }
                }
            }
        } else {
            for row in 0..4 {
                for bed in 0..2 {
                    for plant in 0..5 {
                        let at = Vec3::new(
                            -2.6 + row as f32 * 1.75,
                            0.26,
                            -3.3 + bed as f32 * 3.4 + plant as f32 * 0.5,
                        );
                        batch.plant(transform, at, origin, stage, true, row + bed + plant);
                    }
                }
            }
        }
    }
    if batch.vertices.is_empty() {
        if let Some(entity) = view.entity.take() {
            commands.entity(entity).despawn();
        }
    } else {
        let mesh = Mesh3d(meshes.add(batch.mesh()));
        if let Some(entity) = view.entity {
            commands.entity(entity).insert(mesh);
        } else {
            view.entity = Some(
                commands
                    .spawn((
                        mesh,
                        MeshMaterial3d(materials.add(trails.material(&motion))),
                        Transform::IDENTITY,
                        NotShadowCaster,
                    ))
                    .id(),
            );
        }
    }
}

#[derive(Default)]
struct CropBatch {
    vertices: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    anchors: Vec<[f32; 2]>,
    wind: Vec<[f32; 2]>,
}

impl CropBatch {
    fn triangle(
        &mut self,
        transform: Transform,
        at: Vec3,
        origin: Vec2,
        points: [Vec3; 3],
        tint: Vec3,
        tips: [f32; 3],
    ) {
        let anchor = (transform.transform_point(at).xz() + origin).to_array();
        for (point, tip) in points.into_iter().zip(tips) {
            self.vertices
                .push(transform.transform_point(at + point).to_array());
            self.colors
                .push((tint * (0.56 + 0.44 * tip)).extend(1.0).to_array());
            self.anchors.push(anchor);
            self.wind.push([tip, 0.0]);
        }
    }

    fn row(&mut self, transform: Transform, centre: Vec2, width: f32, origin: Vec2) {
        let left = Vec3::new(-width * 0.5, 0.0, 0.0);
        let right = Vec3::new(width * 0.5, 0.0, 0.0);
        let at = Vec3::new(centre.x, 0.085, centre.y);
        let a = Vec3::new(0.0, 0.0, -0.16);
        let b = Vec3::new(0.0, 0.055, 0.02);
        let c = Vec3::new(0.0, 0.0, 0.16);
        for (near, far, tint) in [
            (a, b, Vec3::new(0.22, 0.12, 0.068)),
            (b, c, Vec3::new(0.30, 0.18, 0.10)),
        ] {
            self.triangle(
                transform,
                at,
                origin,
                [left + near, left + far, right + near],
                tint,
                [0.0; 3],
            );
            self.triangle(
                transform,
                at,
                origin,
                [right + near, left + far, right + far],
                tint,
                [0.0; 3],
            );
        }
    }

    fn plant(
        &mut self,
        transform: Transform,
        at: Vec3,
        origin: Vec2,
        stage: Growth,
        garden: bool,
        row: usize,
    ) {
        let (height, tint) = stage.plant(garden, row);
        if height == 0.0 {
            return;
        }
        let variation = 0.85 + (row % 5) as f32 * 0.06;
        let width = if garden { 0.16 } else { 0.055 };
        for axis in [Vec3::X, Vec3::Z] {
            let tip = Vec3::Y * height * variation + axis * height * 0.09;
            self.triangle(
                transform,
                at,
                origin,
                [-axis * width, axis * width, tip],
                tint,
                [0.0, 0.0, 0.85],
            );
            self.triangle(
                transform,
                at,
                origin,
                [Vec3::Y * height * 0.48, tip - axis * width, tip],
                tint * 0.9,
                [0.4, 0.8, 0.85],
            );
        }
    }

    fn mesh(self) -> Mesh {
        let normals = vec![[0.0, 1.0, 0.0]; self.vertices.len()];
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.vertices)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.anchors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, self.wind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crops_cycle_from_tilling_to_sprouts_to_harvest_and_back() {
        let growth_on_day = |day: u64| Growth::at(day * 240);
        assert_eq!(growth_on_day(0), Growth::Tilled);
        assert_eq!(growth_on_day(3), Growth::Sprouts);
        assert_eq!(growth_on_day(9), Growth::Green);
        assert_eq!(growth_on_day(18), Growth::Ripe);
        assert_eq!(growth_on_day(24), Growth::Cut);
        assert_eq!(growth_on_day(27), Growth::Stubble);
        assert_eq!(growth_on_day(40), Growth::Tilled);
    }
}
