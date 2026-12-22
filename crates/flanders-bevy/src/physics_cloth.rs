use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use crate::{atmosphere::SceneMotion, graphics::Quality, scene::Graphics};

const WIDTH: usize = 8;
const HEIGHT: usize = 5;

#[derive(Clone, Copy, Component)]
pub(crate) enum ClothPin {
    Pole,
    Line,
    Canopy,
}

#[derive(Component)]
struct Cloth {
    original: Handle<Mesh>,
    mesh: Handle<Mesh>,
    nodes: Vec<Vec3>,
    previous: Vec<Vec3>,
    links: Vec<(usize, usize, f32)>,
    fixed: Vec<bool>,
    normal: Vec3,
}

pub(crate) fn register(app: &mut App) {
    app.add_systems(Update, (name_cloth, dress, flutter).chain());
}

fn name_cloth(mut commands: Commands, names: Query<(Entity, &Name), Added<Name>>) {
    for (entity, name) in &names {
        let pin = match name.as_str() {
            "village-flag" => ClothPin::Pole,
            "village-banner" | "wash-line" => ClothPin::Line,
            "market-awning" => ClothPin::Canopy,
            _ => continue,
        };
        commands.entity(entity).insert(pin);
    }
}

fn dress(
    mut commands: Commands,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    mut meshes: ResMut<Assets<Mesh>>,
    camera: Option<Single<&GlobalTransform, With<Camera3d>>>,
    names: Query<(
        Entity,
        &ClothPin,
        Has<Mesh3d>,
        Option<&Children>,
        &GlobalTransform,
    )>,
    mut cloths: Query<(&mut Mesh3d, Option<&Cloth>)>,
) {
    let enabled = options.resolve(*quality, &graphics, crate::renderer_options::Group::Physics)
        != Quality::Low;
    for (node, pin, has_mesh, children, at) in &names {
        let parts = children.into_iter().flat_map(|children| children.iter());
        let parts = std::iter::once(node).filter(|_| has_mesh).chain(parts);
        for entity in parts {
            let Ok((mut mesh, old)) = cloths.get_mut(entity) else {
                continue;
            };
            if let Some(cloth) = old {
                if !enabled {
                    mesh.0 = cloth.original.clone();
                    commands
                        .entity(entity)
                        .remove::<(Cloth, bevy::camera::visibility::NoFrustumCulling)>();
                }
                continue;
            }
            if !enabled
                || camera.as_ref().is_none_or(|eye| {
                    eye.translation().distance_squared(at.translation()) > 85.0_f32.powi(2)
                })
            {
                continue;
            }
            let Some(source) = meshes.get(&mesh.0) else {
                continue;
            };
            let Some(vertices) = source
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .and_then(|v| v.as_float3())
            else {
                continue;
            };
            let (mut low, mut high) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
            for &vertex in vertices {
                low = low.min(Vec3::from_array(vertex));
                high = high.max(Vec3::from_array(vertex));
            }
            let canopy = matches!(pin, ClothPin::Canopy);
            let across = Vec3::X * (high.x - low.x);
            let down = if canopy {
                Vec3::Z * (high.z - low.z)
            } else {
                Vec3::NEG_Y * (high.y - low.y)
            };
            if across.length_squared() < 0.0001 || down.length_squared() < 0.0001 {
                continue;
            }
            let upper_left = if canopy {
                Vec3::new(low.x, high.y, low.z)
            } else {
                Vec3::new(low.x, high.y, (low.z + high.z) * 0.5)
            };
            let mut cloth = Cloth {
                original: mesh.0.clone(),
                mesh: Handle::default(),
                nodes: Vec::with_capacity(WIDTH * HEIGHT),
                previous: Vec::new(),
                links: Vec::new(),
                fixed: Vec::with_capacity(WIDTH * HEIGHT),
                normal: down.cross(across).normalize(),
            };
            let mut uv = Vec::new();
            for y in 0..HEIGHT {
                for x in 0..WIDTH {
                    let u = x as f32 / (WIDTH - 1) as f32;
                    let v = y as f32 / (HEIGHT - 1) as f32;
                    cloth.nodes.push(upper_left + across * u + down * v);
                    cloth.fixed.push(match pin {
                        ClothPin::Pole => x == 0,
                        ClothPin::Line => y == 0,
                        ClothPin::Canopy => y == 0 || y == HEIGHT - 1,
                    });
                    uv.push([u, v]);
                }
            }
            cloth.previous = cloth.nodes.clone();
            let mut triangles = Vec::new();
            for y in 0..HEIGHT {
                for x in 0..WIDTH {
                    let a = y * WIDTH + x;
                    for (dx, dy) in [(1, 0), (0, 1), (1, 1), (2, 0), (0, 2)] {
                        if x + dx < WIDTH && y + dy < HEIGHT {
                            let b = a + dy * WIDTH + dx;
                            cloth
                                .links
                                .push((a, b, cloth.nodes[a].distance(cloth.nodes[b])));
                        }
                    }
                    if x + 1 < WIDTH && y + 1 < HEIGHT {
                        let a = a as u32;
                        let b = a + WIDTH as u32;
                        triangles.extend([a, b, a + 1, b, b + 1, a + 1]);
                    }
                }
            }
            let replacement = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, coordinates(&cloth.nodes))
            .with_inserted_attribute(
                Mesh::ATTRIBUTE_NORMAL,
                vec![cloth.normal.to_array(); WIDTH * HEIGHT],
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
            .with_inserted_indices(Indices::U32(triangles));
            cloth.mesh = meshes.add(replacement);
            mesh.0 = cloth.mesh.clone();
            commands
                .entity(entity)
                .insert((cloth, bevy::camera::visibility::NoFrustumCulling));
        }
    }
}

fn coordinates(points: &[Vec3]) -> Vec<[f32; 3]> {
    points.iter().map(|point| point.to_array()).collect()
}

fn flutter(
    time: Res<crate::simclock::SimClock>,
    weather: Res<SceneMotion>,
    camera: Option<Single<&GlobalTransform, With<Camera3d>>>,
    mut mesh_assets: ResMut<Assets<Mesh>>,
    mut cloths: Query<(&GlobalTransform, &mut Cloth)>,
    mut pending: Local<f32>,
) {
    let Some(camera) = camera else { return };
    *pending += time.delta_secs().min(0.10);
    const STEP: f32 = 1.0 / 30.0;
    let steps = (*pending / STEP) as usize;
    *pending -= steps as f32 * STEP;
    if steps == 0 {
        return;
    }
    let elapsed = time.elapsed_secs();
    for (transform, mut cloth) in &mut cloths {
        let centre = transform.translation();
        if centre.distance_squared(camera.translation()) > 82.0_f32.powi(2) {
            continue;
        }
        let velocity = 0.85 + weather.rain() * 2.2;
        let gust = (elapsed * 5.2 + centre.x * 0.24 + centre.z * 0.38).sin();
        let scale = transform.affine().matrix3.x_axis.length().max(0.01);
        let lift = cloth.normal * (velocity * (1.2 + gust)) / scale;
        let acceleration = lift + (Vec3::X * velocity * 2.3 - Vec3::Y * 1.25) / scale;
        let Cloth {
            nodes,
            previous,
            links,
            fixed,
            ..
        } = &mut *cloth;
        for _ in 0..steps {
            for i in 0..nodes.len() {
                if fixed[i] {
                    continue;
                }
                let at = nodes[i];
                nodes[i] += (at - previous[i]) * 0.88 + acceleration * (STEP * STEP);
                previous[i] = at;
            }
            for _ in 0..4 {
                for &(a, b, length) in links.iter() {
                    let delta = nodes[b] - nodes[a];
                    let distance = delta.length().max(0.00001);
                    let weight = u8::from(!fixed[a]) + u8::from(!fixed[b]);
                    let correction =
                        delta * ((distance - length) / (distance * f32::from(weight.max(1))));
                    if !fixed[a] {
                        nodes[a] += correction;
                    }
                    if !fixed[b] {
                        nodes[b] -= correction;
                    }
                }
            }
        }
        let mut normals = Vec::with_capacity(WIDTH * HEIGHT);
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let dx = nodes[y * WIDTH + (x + 1).min(WIDTH - 1)]
                    - nodes[y * WIDTH + x.saturating_sub(1)];
                let dy = nodes[(y + 1).min(HEIGHT - 1) * WIDTH + x]
                    - nodes[y.saturating_sub(1) * WIDTH + x];
                normals.push(dy.cross(dx).normalize_or_zero().to_array());
            }
        }
        let vertices = coordinates(&cloth.nodes);
        if let Some(mut mesh) = mesh_assets.get_mut(&cloth.mesh) {
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vertices);
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        }
    }
}
