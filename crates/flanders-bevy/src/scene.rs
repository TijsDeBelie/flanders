use bevy::{
    asset::RenderAssetUsages, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology,
};
use game_core::{GATE_HALF, World, footprint_of};

const GRID: usize = 241;
const STEP: f32 = 4.0;
const RADIUS: f32 = (GRID - 1) as f32 * STEP * 0.5;
const TILE: usize = 32;

pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, render_world);
    }
}

#[derive(Resource)]
pub struct WorldScene {
    heights: Vec<f32>,
    centre_height: f32,
    royal: bool,
    structures: Vec<Structure>,
    reference: Option<String>,
}

struct Structure {
    position: Vec3,
    size: Vec3,
    yaw: f32,
    material: Surface,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Surface {
    Stone,
    Timber,
    Tile,
    Road,
    Defenders,
    Attackers,
}

impl WorldScene {
    pub fn from_world(world: &World, reference: Option<String>) -> Self {
        let origin = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
        let heights = world.terrain_region(
            origin.x - RADIUS,
            origin.y - RADIUS,
            GRID as u32,
            GRID as u32,
            STEP,
        );
        let mut structures = Vec::new();
        let mut add_box = |at: Vec2, ground: f32, size: Vec3, yaw: f32, material| {
            let at = at - origin;
            structures.push(Structure {
                position: Vec3::new(at.x, ground + size.y * 0.5, at.y),
                size,
                yaw,
                material,
            });
        };
        let flat = world.buildings_flat();
        let walls = world.wall_geometry();
        let shut = world.gates_shut_flat();
        if reference.is_none() {
            for b in flat.chunks_exact(10) {
                let (kind, tier) = (b[0] as u8, b[1] as u8);
                if matches!(kind, 2 | 21 | 22 | 24 | 32 | 33 | 34 | 37) {
                    continue;
                }
                let radius = footprint_of(kind, tier);
                let at = Vec2::new(b[2], b[3]);
                let yaw = b[4] * std::f32::consts::FRAC_PI_4;
                let height = match kind {
                    3 => 5.0 + tier as f32 * 2.0,
                    15 | 17 | 26 => 5.0 + tier as f32 * 3.0,
                    1 | 23 | 30 | 31 | 38 | 44 => 0.45,
                    _ => 2.4 + tier as f32 * 0.9,
                };
                let width = radius * 1.45;
                let surface = if tier >= 2 {
                    Surface::Stone
                } else {
                    Surface::Timber
                };
                add_box(
                    at,
                    b[5] - 0.22,
                    Vec3::new(width, height + 0.22, width),
                    yaw,
                    surface,
                );
                if kind == 0 || kind == 3 {
                    add_box(
                        at,
                        b[5] + height,
                        Vec3::new(width * 1.13, 0.65, width * 1.13),
                        yaw,
                        Surface::Tile,
                    );
                }
            }
            for run in walls.0 {
                let (a, b) = (Vec2::new(run.ax, run.ay), Vec2::new(run.bx, run.by));
                let direction = b - a;
                if direction.length_squared() < 0.02 {
                    continue;
                }
                let centre = (a + b) * 0.5;
                let top = world.height_at(centre.x, centre.y) + 5.5;
                let base = world.height_at(a.x, a.y).min(world.height_at(b.x, b.y)) - 0.5;
                let kind = if run.r < 1.0 {
                    Surface::Timber
                } else {
                    Surface::Stone
                };
                add_box(
                    centre,
                    base,
                    Vec3::new(direction.length(), top - base, 2.0 * run.r),
                    -direction.y.atan2(direction.x),
                    kind,
                );
            }
            for gate in walls.1 {
                let at = Vec2::new(gate.x, gate.y);
                let axis = Vec2::new(gate.ux, gate.uy);
                let yaw = -axis.y.atan2(axis.x);
                let pad = world.height_at(at.x, at.y);
                for side in [-1.0, 1.0] {
                    let pillar = at + axis * (side * GATE_HALF);
                    add_box(
                        pillar,
                        pad - 0.3,
                        Vec3::new(2.4, 8.3, 2.8),
                        yaw,
                        Surface::Stone,
                    );
                }
                add_box(
                    at,
                    pad + 5.0,
                    Vec3::new(2.0 * GATE_HALF, 2.4, 2.75),
                    yaw,
                    Surface::Stone,
                );
                if shut.contains(&(gate.b as u32)) {
                    add_box(
                        at,
                        pad,
                        Vec3::new(2.0 * GATE_HALF - 2.2, 5.0, 0.35),
                        yaw,
                        Surface::Timber,
                    );
                }
            }
            for r in world.roads_flat().chunks_exact(6) {
                let a = Vec2::new(r[0], r[1]);
                let b = Vec2::new(r[2], r[3]);
                let direction = b - a;
                let centre = (a + b) * 0.5;
                if direction.length_squared() < 0.01
                    || (centre - origin).abs().max_element() > RADIUS
                {
                    continue;
                }
                let height = world.height_at(centre.x, centre.y);
                add_box(
                    centre,
                    height - 0.16,
                    Vec3::new(direction.length() + 0.2, 0.3, 2.4),
                    -direction.y.atan2(direction.x),
                    Surface::Road,
                );
            }
        }
        for u in world.battle_units_flat().chunks_exact(14) {
            if u[6] == 0.0 {
                continue;
            }
            let at = Vec2::new(u[2], u[3]);
            let surface = if u[0] == 0.0 {
                Surface::Defenders
            } else {
                Surface::Attackers
            };
            add_box(
                at,
                world.height_at(at.x, at.y) + u[9],
                Vec3::new(0.65, 1.75, 0.5),
                0.0,
                surface,
            );
        }
        Self {
            heights,
            centre_height: world.height_at(origin.x, origin.y),
            royal: !world.royal_status().is_empty(),
            structures,
            reference,
        }
    }

    pub fn centre_height(&self) -> f32 {
        self.centre_height
    }
    pub fn is_royal(&self) -> bool {
        self.royal
    }
}

fn terrain_tile(heights: &[f32], x0: usize, z0: usize, x1: usize, z1: usize) -> Mesh {
    let width = (x1 - x0 + 1) as u32;
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    for z in z0..=z1 {
        for x in x0..=x1 {
            let h = heights[z * GRID + x];
            let dx =
                heights[z * GRID + (x + 1).min(GRID - 1)] - heights[z * GRID + x.saturating_sub(1)];
            let dz =
                heights[(z + 1).min(GRID - 1) * GRID + x] - heights[z.saturating_sub(1) * GRID + x];
            normals.push(Vec3::new(-dx, STEP * 2.0, -dz).normalize().to_array());
            positions.push([x as f32 * STEP - RADIUS, h, z as f32 * STEP - RADIUS]);
            let steep = (dx.hypot(dz) / (STEP * 2.0)).clamp(0.0, 1.0);
            let grass = if h < 1.2 {
                LinearRgba::new(0.27, 0.20, 0.12, 1.0)
            } else {
                LinearRgba::new(0.139, 0.200, 0.078, 1.0)
            };
            colors.push(
                grass
                    .mix(&LinearRgba::new(0.29, 0.25, 0.19, 1.0), steep * 0.6)
                    .to_f32_array(),
            );
            if x < x1 && z < z1 {
                let i = (z - z0) as u32 * width + (x - x0) as u32;
                indices.extend([i, i + width, i + 1, i + 1, i + width, i + width + 1]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

fn render_world(
    mut commands: Commands,
    scene: Res<WorldScene>,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let terrain = materials.add(StandardMaterial {
        perceptual_roughness: 1.0,
        ..default()
    });
    for z in (0..GRID - 1).step_by(TILE) {
        for x in (0..GRID - 1).step_by(TILE) {
            commands.spawn((
                Mesh3d(meshes.add(terrain_tile(
                    &scene.heights,
                    x,
                    z,
                    (x + TILE).min(GRID - 1),
                    (z + TILE).min(GRID - 1),
                ))),
                MeshMaterial3d(terrain.clone()),
                Transform::IDENTITY,
            ));
        }
    }
    let palette = [
        Color::srgb(0.53, 0.50, 0.44),
        Color::srgb(0.36, 0.26, 0.18),
        Color::srgb(0.32, 0.19, 0.15),
        Color::srgb(0.39, 0.34, 0.26),
        Color::srgb(0.87, 0.64, 0.22),
        Color::srgb(0.55, 0.13, 0.12),
    ]
    .map(|base_color| {
        materials.add(StandardMaterial {
            base_color,
            perceptual_roughness: 0.92,
            ..default()
        })
    });
    let unit_box = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    commands.spawn((
        Mesh3d(unit_box.clone()),
        MeshMaterial3d(materials.add(Color::srgb(0.12, 0.31, 0.39))),
        Transform::from_xyz(0.0, -0.07, 0.0).with_scale(Vec3::new(RADIUS * 2.0, 0.1, RADIUS * 2.0)),
    ));
    for b in &scene.structures {
        commands.spawn((
            Mesh3d(unit_box.clone()),
            MeshMaterial3d(palette[b.material as usize].clone()),
            Transform::from_translation(b.position)
                .with_rotation(Quat::from_rotation_y(b.yaw))
                .with_scale(b.size),
        ));
    }
    if let Some(path) = &scene.reference {
        commands.spawn(WorldAssetRoot(server.load(format!("{path}#Scene0"))));
    }
    commands.spawn((
        DirectionalLight {
            illuminance: 14_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(-0.65, 0.7, 0.32).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_core::world_restore;

    #[test]
    fn royal_scene_reads_the_same_world_after_snapshot_restore() {
        let mut world = World::royal_city(1337);
        assert_eq!(world.royal_assault(&[24, 16, 20, 6, 2, 0], 1, 0), 0);
        for _ in 0..8 {
            world.royal_step();
        }
        let restored = world_restore(&world.snapshot()).unwrap();
        let scene = WorldScene::from_world(&restored, None);
        assert!(scene.is_royal());
        assert_eq!(scene.heights.len(), GRID * GRID);
        assert!(
            scene
                .structures
                .iter()
                .any(|b| matches!(b.material, Surface::Stone))
        );
        for army in [Surface::Attackers, Surface::Defenders] {
            assert!(scene.structures.iter().any(|b| b.material == army));
        }
        assert_eq!(world.state_hash(), restored.state_hash());
    }
}
