//! The mouths of the tunnels through the mountains (web/src/render/tunnels.ts): a stone portal at
//! each end, a dark opening and a short paved way up to it. The way between them is always open to
//! armies and caravans, whatever the mountain does above it.

use std::f32::consts::PI;

use bevy::{camera::visibility::VisibilityRange, prelude::*};

use crate::{figure::Geo, scene::WorldScene, session::Session, walls::WallViews};

/// How far off a portal is still drawn.
const SEEN: f32 = 900.0;
const STONE: u32 = 0xe2ddd2;
const OPENING: f32 = 2.1;
const SPRING: f32 = 2.1;

pub(crate) struct TunnelsPlugin;

impl Plugin for TunnelsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, open);
    }
}

/// The parts of a portal looking out along +z: masonry, timber, the dark within.
fn portal() -> [Geo; 3] {
    let block = |size: [f32; 3], at: [f32; 3], hex| Geo::boxed(size.into(), hex, at.into());
    let mut stone = block([9.0, 6.2, 2.2], [0.0, 2.6, 0.2], STONE)
        .with(block([5.2, 0.5, 2.5], [0.0, 5.05, 1.4], STONE))
        .with(block([5.4, 0.12, 5.0], [0.0, 0.18, 4.2], 0xb5a894));
    let mut timber = Geo::default();
    for side in [-1.0, 1.0] {
        stone = stone
            .with(block([1.0, 4.8, 2.6], [side * 3.1, 2.4, 1.4], STONE))
            .with(block([1.4, 0.4, 3.0], [side * 3.1, 0.2, 1.5], STONE));
        timber = timber.with(block([0.3, 2.9, 0.3], [side * 1.9, 1.5, 2.45], 0xffffff));
    }
    timber = timber.with(block([4.2, 0.3, 0.3], [0.0, 3.0, 2.45], 0xffffff));
    // the arch, stone by stone
    let count = 11;
    for i in 0..count {
        let turn = (i as f32 + 0.5) / count as f32 * PI;
        let out = Vec3::new(turn.cos(), turn.sin(), 0.0);
        let shade = if i % 2 == 0 { 0xf4efe4 } else { 0xcfc9bc };
        let wide = PI * (OPENING + 0.5) / count as f32 - 0.03;
        stone = stone.with(
            Geo::boxed(Vec3::new(0.62, wide, 0.5), shade, Vec3::ZERO)
                .turned(Quat::from_rotation_z(turn))
                .moved(Vec3::new(0.0, SPRING, 2.5) + out * (OPENING + 0.28)),
        );
    }
    let dark = Geo::cylinder(OPENING, OPENING, 1.3, 32, 0xffffff)
        .turned(Quat::from_rotation_x(PI * 0.5))
        .moved(Vec3::new(0.0, SPRING, 1.7))
        .with(block([OPENING * 2.0, SPRING, 1.3], [0.0, SPRING * 0.5, 1.7], 0xffffff));
    [stone, timber, dark]
}

fn open(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    walls: Option<Res<WallViews>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut opened: Local<Option<(u64, Vec2)>>,
    mut entities: Local<Vec<Entity>>,
) {
    let (Some(session), Some(walls)) = (session, walls) else {
        return;
    };
    let world = session.world();
    let ground = scene.ground();
    let here = (world.map_seed(), ground.origin());
    if *opened == Some(here) {
        return;
    }
    *opened = Some(here);
    for entity in entities.drain(..) {
        commands.entity(entity).despawn();
    }
    let tunnels = game_core::tunnels_flat(here.0);
    if tunnels.is_empty() {
        return;
    }
    let [stone, timber, dark] =
        portal().map(|geo| Mesh3d(meshes.add(geo.textured(0.5).mesh())));
    let night = materials.add(StandardMaterial {
        base_color: Color::srgb_u8(5, 4, 3),
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        ..default()
    });
    for tunnel in tunnels.chunks_exact(4) {
        let (a, b) = (Vec2::new(tunnel[0], tunnel[1]), Vec2::new(tunnel[2], tunnel[3]));
        let way = (b - a).normalize_or(Vec2::X);
        for (at, out) in [(a, -way), (b, way)] {
            let foot = at - out * 1.2;
            let local = foot - here.1;
            let y = ground
                .height_afar(at - here.1)
                .unwrap_or_else(|| world.height_at(at.x, at.y));
            let place = Transform::from_xyz(local.x, y - 0.2, local.y)
                .with_rotation(Quat::from_rotation_y(out.x.atan2(out.y)));
            let range = || VisibilityRange {
                start_margin: 0.0..0.0,
                end_margin: SEEN..SEEN,
                use_aabb: false,
            };
            entities.push(
                commands
                    .spawn((stone.clone(), MeshMaterial3d(walls.masonry(2)), place, range()))
                    .id(),
            );
            entities.push(
                commands
                    .spawn((timber.clone(), MeshMaterial3d(walls.masonry(0)), place, range()))
                    .id(),
            );
            entities.push(
                commands
                    .spawn((dark.clone(), MeshMaterial3d(night.clone()), place, range()))
                    .id(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_in_is_dark_and_clear_of_stone() {
        let [stone, timber, dark] = portal();
        let (low, high) = dark.bounds();
        assert!(low.y.abs() < 0.01 && (high.y - SPRING - OPENING).abs() < 0.05);
        // the dark stands out of the wall's face, so that it is seen, and under the arch
        assert!(high.z > 1.3 && high.z < 2.75);
        assert!(stone.bounds().1.y > high.y && timber.bounds().1.y < high.y);
    }
}
