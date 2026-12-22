//! Contact shadows under buildings: a soft dark skirt on the ground round each footprint, so every tier (not only the one
//! with screen-space ambient occlusion) gets the "grounded" look. One shared quad texture, one draw per building.

use bevy::{
    asset::RenderAssetUsages,
    light::{NotShadowCaster, NotShadowReceiver},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::{scene::WorldScene, session::Session};

/// How far the skirt reaches past the footprint, in metres.
const REACH: f32 = 1.8;
/// How dark it is right at the wall.
const DARKNESS: f32 = 0.42;

pub(crate) struct ContactPlugin;

impl Plugin for ContactPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, skirt);
    }
}

#[derive(Default)]
struct Skirts {
    entities: Vec<Entity>,
    revision: Option<(u32, u32)>,
    material: Option<Handle<StandardMaterial>>,
    mesh: Option<Handle<Mesh>>,
}

/// Alpha of the skirt at `(u, v)` in 0..1 across a quad of half-size `half` metres whose footprint has half-size `inner`.
fn alpha(u: f32, v: f32, half: f32, inner: f32) -> f32 {
    let (x, y) = ((u - 0.5).abs() * 2.0 * half, (v - 0.5).abs() * 2.0 * half);
    // distance outside a rounded square
    let (dx, dy) = ((x - inner).max(0.0), (y - inner).max(0.0));
    let outside = (dx * dx + dy * dy).sqrt();
    let t = (outside / REACH).clamp(0.0, 1.0);
    DARKNESS * (1.0 - t) * (1.0 - t)
}

fn texture() -> Image {
    const SIZE: u32 = 64;
    // quad half-size is footprint 4 + REACH: the texture is drawn for a unit footprint ratio and scaled per building,
    // so bake with the footprint taking 1/(1+REACH/r) of the quad; use r = 4 as the typical case
    let (inner, half) = (4.0, 4.0 + REACH);
    let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let a = alpha(
                (x as f32 + 0.5) / SIZE as f32,
                (y as f32 + 0.5) / SIZE as f32,
                half,
                inner,
            );
            data.extend_from_slice(&[0, 0, 0, (a * 255.0) as u8]);
        }
    }
    Image::new(
        Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

fn skirt(
    mut commands: Commands,
    scene: Res<WorldScene>,
    session: Option<NonSend<Session>>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut skirts: Local<Skirts>,
) {
    let Some(session) = session else { return };
    let world = session.world();
    let revision = Some((world.terrain_version(), world.building_count()));
    if skirts.revision == revision {
        return;
    }
    skirts.revision = revision;
    for entity in skirts.entities.drain(..) {
        commands.entity(entity).despawn();
    }
    let material = skirts
        .material
        .get_or_insert_with(|| {
            materials.add(StandardMaterial {
                base_color_texture: Some(images.add(texture())),
                base_color: Color::WHITE,
                unlit: true,
                alpha_mode: AlphaMode::Blend,
                depth_bias: 4.0,
                cull_mode: None,
                ..default()
            })
        })
        .clone();
    let mesh = skirts
        .mesh
        .get_or_insert_with(|| meshes.add(Plane3d::default().mesh().size(1.0, 1.0)))
        .clone();
    let origin = scene.ground().origin();
    for b in world.buildings_flat().chunks_exact(10) {
        let kind = b[0] as u8;
        // solid buildings only: not walls, fences, fields, gardens, roads, bridges, plazas, pastures, ground edits or sites
        if matches!(kind, 1 | 2 | 21 | 23 | 24 | 28 | 30..=34 | 37 | 38 | 40 | 44 | 45 | 52) {
            continue;
        }
        let radius = game_core::solid_radius_of(kind, b[1] as u8).max(1.5);
        let local = Vec2::new(b[2], b[3]) - origin;
        let Some(height) = scene.ground().height(local) else { continue };
        skirts.entities.push(
            commands
                .spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_xyz(local.x, height.max(b[5]) + 0.04, local.y)
                        .with_scale(Vec3::new((radius + REACH) * 2.0, 1.0, (radius + REACH) * 2.0)),
                    NotShadowCaster,
                    NotShadowReceiver,
                ))
                .id(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skirt_is_darkest_at_the_wall_and_gone_past_its_reach() {
        let half = 6.0;
        let at_wall = alpha(0.5 + 4.0 / (2.0 * half), 0.5, half, 4.0);
        let far = alpha(0.999, 0.5, half, 4.0);
        assert!((at_wall - DARKNESS).abs() < 0.02);
        assert!(far < 0.01);
    }
}
