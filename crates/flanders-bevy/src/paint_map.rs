//! Painted ground (tools/assets/src/render/groundpaint.ts): every stroke the player laid, drawn into a map
//! of ground kinds round the hall that the ground shader reads, so a patch of packed earth or
//! gravel has a clear, ragged edge, much finer than the ground's own 2.5-unit grid. Strokes outside
//! the map (far out along a road, or another village's) tint the ground's vertices instead.

use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::{ground_material::GroundMaterial, scene::WorldScene, session::Session};

/// The ground kinds, in the order of their numbers in a stroke (1..8; 0 is the natural ground).
pub(crate) const GROUNDS: [(&str, u32); 8] = [
    ("Lush grass", 0x5b7d35),
    ("Dry meadow", 0x95904f),
    ("Packed earth", 0xa98a64),
    ("Gravel", 0x959087),
    ("Sand", 0xcdb88c),
    ("Flower meadow", 0x6b8440),
    ("Forest floor", 0x545034),
    ("Mud", 0x5f4b37),
];

/// The colour of a ground kind; None for the natural ground.
pub(crate) fn colour(kind: u8) -> Option<Color> {
    let (_, hex) = GROUNDS.get(usize::from(kind.checked_sub(1)?))?;
    Some(Color::srgb_u8((hex >> 16) as u8, (hex >> 8) as u8, *hex as u8))
}

/// Whether nothing grows on this kind.
pub(crate) fn is_bare(kind: u8) -> bool {
    matches!(kind, 3..=5 | 8)
}

/// Cells per side and the size of one: 640 units, and a village's land reaches about 150.
const SIDE: usize = 1024;
const CELL: f32 = 0.625;
/// The shader reads a cell or two round a point, and a ragged edge a little further.
const MARGIN: f32 = 4.0;

pub(crate) struct PaintMapPlugin;

impl Plugin for PaintMapPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PaintMap>().add_systems(
            Update,
            (
                draw.after(crate::terrain::refresh_foundations)
                    .before(crate::grass::draw_grass),
                rehearse,
            ),
        );
    }
}

#[derive(Resource, Default)]
pub(crate) struct PaintMap {
    corner: Vec2,
    /// The kind of every cell; empty while nothing is painted.
    kinds: Vec<u8>,
    /// The strokes in the map now.
    drawn: Vec<f32>,
    image: Option<Handle<Image>>,
    /// Counts the finished changes, for what grows on the ground.
    pub(crate) grown: u32,
}

/// The lowest corner of the map of a village with its hall at `centre`.
fn corner(centre: Vec2) -> Vec2 {
    (centre - CELL * SIDE as f32 * 0.5).round()
}

/// The square that the map covers, for the ground outside it: its middle and half its side.
pub(crate) fn covered(centre: Vec2) -> (Vec2, f32) {
    let half = CELL * SIDE as f32 * 0.5;
    (corner(centre) + half, half - MARGIN * CELL)
}

/// Whether the map shows the whole of a stroke at `at` (from the hall), `reach` wide.
pub(crate) fn shows(at: Vec2, reach: f32) -> bool {
    at.abs().max_element() + reach < CELL * SIDE as f32 * 0.5 - (MARGIN + 1.0) * CELL
}

/// Whether the stroke `[x, z, half_w, half_h, turn, kind]` holds the point.
fn holds(stroke: &[f32], point: Vec2) -> bool {
    let away = point - Vec2::new(stroke[0], stroke[1]);
    if stroke[3] <= 0.0 {
        return away.length_squared() <= stroke[2] * stroke[2];
    }
    let along = Vec2::from_angle(-stroke[4].to_radians()).rotate(away).abs();
    along.x <= stroke[2] && along.y <= stroke[3]
}

impl PaintMap {
    /// What is painted at this place on the map (0: the natural ground).
    pub(crate) fn kind_at(&self, point: Vec2) -> u8 {
        if self.kinds.is_empty() {
            return 0;
        }
        let cell = ((point - self.corner) / CELL).floor();
        if cell.min_element() < 0.0 || cell.max_element() >= SIDE as f32 {
            return 0;
        }
        self.kinds[cell.y as usize * SIDE + cell.x as usize]
    }

    /// Draws the strokes round `centre`; whether that changed the map.
    fn set(&mut self, strokes: &[f32], centre: Vec2) -> bool {
        let corner = corner(centre);
        let moved = corner != self.corner;
        if !moved && self.drawn == strokes || strokes.is_empty() && self.kinds.is_empty() {
            self.corner = corner;
            return false;
        }
        self.corner = corner;
        // Strokes added at the end are drawn over the rest; anything else starts afresh.
        let added = !moved && !self.kinds.is_empty() && strokes.starts_with(&self.drawn);
        let from = if added { self.drawn.len() } else { 0 };
        if !added {
            self.kinds.clear();
            self.kinds.resize(SIDE * SIDE, 0);
        }
        for stroke in strokes[from..].chunks_exact(6) {
            self.lay(stroke);
        }
        self.drawn = strokes.to_vec();
        true
    }

    fn lay(&mut self, stroke: &[f32]) {
        let reach = if stroke[3] <= 0.0 { stroke[2] } else { stroke[2].hypot(stroke[3]) };
        let middle = (Vec2::new(stroke[0], stroke[1]) - self.corner) / CELL;
        let limit = Vec2::splat((SIDE - 1) as f32);
        let low = (middle - reach / CELL).floor();
        let high = (middle + reach / CELL).ceil();
        if low.cmpgt(limit).any() || high.cmplt(Vec2::ZERO).any() {
            return;
        }
        let (low, high) = (low.max(Vec2::ZERO).as_uvec2(), high.min(limit).as_uvec2());
        for z in low.y..=high.y {
            for x in low.x..=high.x {
                let at = self.corner + (UVec2::new(x, z).as_vec2() + 0.5) * CELL;
                if holds(stroke, at) {
                    self.kinds[z as usize * SIDE + x as usize] = stroke[5] as u8;
                }
            }
        }
    }
}

/// Keeps the map with the strokes of the village and gives it to the ground.
fn draw(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    mut map: ResMut<PaintMap>,
    mut images: ResMut<Assets<Image>>,
    mut grounds: ResMut<Assets<GroundMaterial>>,
    mut seen: Local<Option<(u64, u32, Vec2)>>,
    mut unfinished: Local<bool>,
) {
    let Some(session) = session else { return };
    let centre = scene.ground().origin();
    let now = (session.revision(), session.strokes_laid(), centre);
    if *seen != Some(now) {
        *seen = Some(now);
        let map = map.bypass_change_detection();
        if map.set(&session.world().paints_flat(), centre) {
            *unfinished = true;
            let mut known = map.image.as_ref().and_then(|image| images.get_mut(image));
            if let Some(image) = known.as_mut() {
                image.data = Some(map.kinds.clone());
            }
            if known.is_none() {
                let mut image = Image::new(
                    Extent3d {
                        width: SIDE as u32,
                        height: SIDE as u32,
                        depth_or_array_layers: 1,
                    },
                    TextureDimension::D2,
                    map.kinds.clone(),
                    TextureFormat::R8Unorm,
                    RenderAssetUsages::default(),
                );
                image.sampler = ImageSampler::nearest();
                drop(known);
                map.image = Some(images.add(image));
            }
            let grid = Vec4::new(map.corner.x, map.corner.y, 1.0 / CELL, SIDE as f32);
            if let Some(image) = &map.image {
                let stale: Vec<_> = grounds
                    .iter()
                    .filter(|(_, ground)| !ground.extension.has_paint(image, grid))
                    .map(|(id, _)| id)
                    .collect();
                for id in stale {
                    if let Some(mut ground) = grounds.get_mut(id) {
                        ground.extension.set_paint(image.clone(), grid);
                    }
                }
            }
        }
    }
    if *unfinished && !session.is_painting() {
        *unfinished = false;
        map.grown += 1;
    }
}

/// A ground of no size, drawn for a moment with the painted version of the shader.
#[derive(Component)]
pub(crate) struct Rehearsal;

/// Has the painted version of the ground's shader made before the first stroke, while the game
/// loads and after another graphics quality is chosen: a mesh whose shader is not ready is not
/// drawn, and the land would vanish for a moment under the brush.
fn rehearse(
    mut commands: Commands,
    quality: Res<crate::graphics::Quality>,
    grounds: Query<(&Mesh3d, &MeshMaterial3d<GroundMaterial>), Without<Rehearsal>>,
    old: Query<Entity, With<Rehearsal>>,
    mut materials: ResMut<Assets<GroundMaterial>>,
    mut due: Local<bool>,
    mut left: Local<u32>,
) {
    *due |= quality.is_changed();
    if *left > 0 {
        *left -= 1;
        if *left == 0 {
            for entity in &old {
                commands.entity(entity).despawn();
            }
        }
    }
    if !*due {
        return;
    }
    let Some((mesh, mut ground)) = grounds
        .iter()
        .next()
        .and_then(|(mesh, material)| Some((mesh, materials.get(&material.0)?.clone())))
    else {
        return;
    };
    *due = false;
    *left = 600;
    ground.extension.rehearse_paint();
    commands.spawn((
        Rehearsal,
        mesh.clone(),
        MeshMaterial3d(materials.add(ground)),
        Transform::from_xyz(0.0, -80.0, 0.0).with_scale(Vec3::splat(1.0e-3)),
        bevy::camera::visibility::NoFrustumCulling,
        bevy::light::NotShadowCaster,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strokes_are_drawn_in_order_and_an_erasure_brings_the_natural_ground_back() {
        let mut map = PaintMap::default();
        let hall = Vec2::new(40.0, -300.0);
        assert!(!map.set(&[], hall));
        assert_eq!(map.kind_at(hall), 0);
        let disc = [40.0, -300.0, 12.0, 0.0, 0.0, 4.0];
        let slab = [40.0, -300.0, 8.0, 1.0, 45.0, 2.0];
        let mut strokes = [disc, slab].concat();
        assert!(map.set(&strokes, hall));
        assert_eq!(map.kind_at(hall + Vec2::new(4.0, 4.0)), 2);
        assert_eq!(map.kind_at(hall + Vec2::new(4.0, -4.0)), 4);
        assert_eq!(map.kind_at(hall + Vec2::new(13.0, 0.0)), 0);
        assert!(!map.set(&strokes, hall), "the same strokes change nothing");
        strokes.extend([40.0, -300.0, 2.0, 0.0, 0.0, 0.0]);
        assert!(map.set(&strokes, hall));
        assert_eq!(map.kind_at(hall), 0);
        assert_eq!(map.kind_at(hall + Vec2::new(4.0, 4.0)), 2);
        // A stroke that a later one covered is gone from the list: all is drawn again.
        assert!(map.set(&slab, hall));
        assert_eq!(map.kind_at(hall + Vec2::new(4.0, -4.0)), 0);
        assert!(map.set(&[], hall), "wiped");
        assert_eq!(map.kind_at(hall), 0);
        // far off the map
        assert_eq!(map.kind_at(Vec2::splat(1e6)), 0);
        assert!(map.set(&[9000.0, 0.0, 5.0, 0.0, 0.0, 3.0], hall));
    }

    #[test]
    fn the_map_takes_over_from_the_tinted_ground_inside_its_square() {
        let hall = Vec2::new(40.0, -300.0);
        let (middle, half) = covered(hall);
        assert!(middle.distance(hall) < 1.0 && half > 310.0 && half < 320.0);
        assert!(is_bare(3) && is_bare(8) && !is_bare(6) && !is_bare(7) && !is_bare(0));
        assert!(colour(0).is_none() && colour(8).is_some() && colour(9).is_none());
    }
}
