use std::{collections::HashMap, sync::Arc};

use bevy::{
    asset::RenderAssetUsages, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology,
};
use game_core::World;

use crate::{
    ground_material::GroundMaterial,
    scene::{Graphics, WorldScene},
    session::Session,
    water::{Channel, ChannelSurface},
};

#[path = "land.rs"]
pub(crate) mod land;

const STEP: f32 = 2.5;
const GRID: usize = 385;
const TILE: usize = 32;
/// How wide the slope is round the level ground under a building.
const PAD_SLOPE: f32 = 3.5;
const DISTANT_STEP: f32 = 4.0 * STEP;
const DISTANT_INNER: usize = 4 * TILE;
/// How far from the village the view may go: within the far ground on every side.
pub(crate) const REACH: f32 = 1700.0;
/// As far as anything on the map stands from the player's hall, the royal city's last wall included.
pub(crate) const FARTHEST: f32 = 3200.0;
const DISTANT_END: usize = DISTANT_INNER + (GRID - 1) / 4;
pub const RADIUS: f32 = (GRID - 1) as f32 * STEP * 0.5;

#[derive(Resource)]
pub(crate) struct WaterTiles {
    surface: crate::water::Surface,
    material: Handle<crate::water::WaterMaterial>,
    entities: HashMap<(usize, usize), Entity>,
    channels: Vec<Channel>,
    /// The water dug by neighbours that reaches into the player's fine ground.
    beside: Vec<Channel>,
    basins: ChannelSurface,
    channel_entity: Option<Entity>,
}

#[derive(Clone)]
pub struct Ground {
    origin: Vec2,
    corner: Vec2,
    step: f32,
    heights: Vec<f32>,
    base_heights: Vec<f32>,
    colors: Vec<[f32; 4]>,
    rivers: Vec<f32>,
    channels: Vec<Channel>,
    /// Where buildings stand: `[x, z, radius]` in world coordinates. The near-camera relief
    /// is faded out under and around them, so a wall never stands over a dip in its pad.
    pads: Vec<[f32; 3]>,
    far: Vec<Arc<FarGround>>,
    /// The fine ground of the villages beyond this one, by its cell (see land.rs).
    fine: HashMap<IVec2, Arc<land::Fine>>,
    /// Where those villages stand on the map: a point nearer to one of them is not the player's.
    others: Vec<Vec2>,
    other_pads: Vec<[f32; 3]>,
    /// How far east of the player's hall there is ground, once the royal city stands there.
    east: Option<f32>,
    west: Option<f32>,
}

/// The heights of the coarse ground around the detailed part.
struct FarGround {
    corner: Vec2,
    heights: Vec<f32>,
}

/// How far past a building's footprint the ground relief stays flat, and the fade beyond it.
const PAD_CLEAR: f32 = 1.0;
const PAD_FADE: f32 = 2.0;

fn building_pads(world: &World) -> Vec<[f32; 3]> {
    world
        .buildings_flat()
        .chunks_exact(10)
        .enumerate()
        .map(|(index, b)| {
            let kind = world.planned_kind(index as u32).unwrap_or(b[0] as u8);
            [
                b[2],
                b[3],
                game_core::footprint_of(kind, b[1] as u8) + PAD_CLEAR,
            ]
        })
        .collect()
}

/// 0 on a building's footprint, 1 beyond `PAD_FADE` past it: the share of the ground relief
/// that is allowed to show at `point`.
fn relief_weight(pads: &[[f32; 3]], point: Vec2) -> f32 {
    pads.iter().fold(1.0, |weight, &[x, z, radius]| {
        let distance = point.distance(Vec2::new(x, z));
        weight.min(crate::atmosphere::smooth(radius, radius + PAD_FADE, distance))
    })
}

/// How wide a strip of unchanged ground between changed ground is still filled up, to both sides.
const FILLED: f32 = 7.5;

/// How much the ground was dug off or raised at each point of a grid `width` wide. A hill made flat has spots where the
/// new height happens to be the old one. No grass is left there either, so small gaps get what is around them: the
/// highest of the neighbours, and of that the lowest.
fn turned(mut changed: Vec<f32>, width: usize, reach: usize) -> Vec<f32> {
    if reach == 0 || changed.is_empty() {
        return changed;
    }
    let height = changed.len() / width;
    let mut line = Vec::new();
    for most in [true, false] {
        for (lines, length, next, step) in [(height, width, width, 1), (width, height, 1, width)] {
            for start in (0..lines).map(|line| line * next) {
                line.clear();
                line.extend((0..length).map(|i| changed[start + i * step]));
                for i in 0..length {
                    let near = line[i.saturating_sub(reach)..(i + reach + 1).min(length)].iter().copied();
                    changed[start + i * step] = if most { near.fold(0.0, f32::max) } else { near.fold(f32::MAX, f32::min) };
                }
            }
        }
    }
    changed
}

/// The deepest spot of a river among these samples of the land.
fn riverbed(samples: &[[f32; 2]]) -> Option<[f32; 2]> {
    let depth = |land: &[f32; 2]| if land[1] > 0.0 { land[1] - land[0] } else { f32::MIN };
    samples.iter().copied().max_by(|a, b| depth(a).total_cmp(&depth(b))).filter(|land| depth(land) > 0.0)
}

impl Ground {
    pub(crate) fn level_test_hall(&mut self, height: f32) {
        self.heights.fill(height);
        self.base_heights.fill(height);
        self.colors.fill([0.49, 0.59, 0.32, 1.0]);
        self.rivers.fill(0.0);
        self.channels.clear();
    }

    pub fn new(world: &World, origin: Vec2) -> Self {
        // Align the samples with the browser world's 2.5-unit grid.
        let corner = ((origin - Vec2::splat(RADIUS)) / STEP).floor() * STEP;
        Self::sample(world, origin, corner, STEP)
    }

    fn sample(world: &World, origin: Vec2, corner: Vec2, step: f32) -> Self {
        let mut heights = world.terrain_region(corner.x, corner.y, GRID as u32, GRID as u32, step);
        let mut natural = world.natural_land_region(corner.x, corner.y, GRID as u32, GRID as u32, step);
        if step > STEP {
            // (a river is narrower than two of these steps: where it passes between the points, it goes through the nearest)
            for (i, (height, land)) in heights.iter_mut().zip(&mut natural).enumerate() {
                if land[1] == 0.0 || land[1] - land[0] > 1.0 || (*height - land[0]).abs() > 0.01 {
                    continue;
                }
                let at = corner + Vec2::new((i % GRID) as f32, (i / GRID) as f32) * step;
                let from = at - Vec2::splat(2.0 * STEP);
                if let Some(wet) = riverbed(&world.natural_land_region(from.x, from.y, 3, 3, 2.0 * STEP)) {
                    *land = wet;
                    *height = wet[0];
                }
            }
        }
        let paint = PaintIndex::beyond_map(&world.paints_flat(), origin);
        let scorch = world.scorch_flat();
        let palette = Palette::new();
        let changed = heights.iter().zip(&natural).map(|(height, land)| (height - land[0]).abs()).collect();
        let changed = turned(changed, GRID, (FILLED / step).round() as usize);
        let colors = heights
            .iter()
            .enumerate()
            .map(|(i, h)| {
                let (x, z) = (i % GRID, i / GRID);
                let normal = ground_normal(&heights, step, x, z);
                let at = corner + Vec2::new(x as f32, z as f32) * step;
                palette.color(
                    at,
                    *h,
                    1.0 - normal.y,
                    changed[i],
                    &paint,
                    &scorch,
                )
            })
            .collect();
        Self {
            origin,
            corner,
            step,
            heights,
            base_heights: natural.iter().map(|sample| sample[0]).collect(),
            colors,
            rivers: natural.iter().map(|sample| sample[1]).collect(),
            channels: world.channel_surfaces().collect(),
            pads: building_pads(world),
            far: Vec::new(),
            fine: HashMap::new(),
            others: Vec::new(),
            other_pads: Vec::new(),
            east: None,
            west: None,
        }
    }

    #[cfg(test)]
    pub fn tile_count(&self) -> usize {
        Self::positions().count()
    }

    fn positions() -> impl Iterator<Item = (usize, usize)> {
        (0..GRID - 1)
            .step_by(TILE)
            .flat_map(|z| (0..GRID - 1).step_by(TILE).map(move |x| (x, z)))
    }

    pub fn origin(&self) -> Vec2 {
        self.origin
    }

    pub fn distant(&self, world: &World) -> Self {
        let corner = self.corner - Vec2::splat(DISTANT_INNER as f32 * DISTANT_STEP);
        Self::sample(world, self.origin, corner, DISTANT_STEP)
    }

    pub fn spawn_distant(
        &self,
        inner: &Ground,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        ground: Handle<GroundMaterial>,
        water: Handle<crate::water::WaterMaterial>,
    ) {
        let surface = crate::water::Surface::new(GRID, &self.rivers);
        let hole = DISTANT_INNER..DISTANT_END;
        let (first, _) = land::coarse_cells();
        for (x, z) in Self::positions().filter(|(x, z)| !hole.contains(x) || !hole.contains(z)) {
            let key = first + IVec2::new((x / TILE) as i32, (z / TILE) as i32);
            self.spawn_coarse((x, z), key, Some(inner), &surface, commands, meshes, &ground, &water);
        }
    }

    /// The height and the colour of the ground where grass can grow; `painted` ground is green
    /// enough whatever lies under it.
    pub(crate) fn grass_sample(&self, point: Vec2, painted: bool) -> Option<(f32, Vec3)> {
        let Some(height) = self.height(point) else {
            return self.grass_beside(point);
        };
        let cell = ((point + self.origin - self.corner) / STEP)
            .round()
            .as_uvec2();
        let (x, z) = (cell.x as usize, cell.y as usize);
        let color = Vec4::from_array(self.colors[z * GRID + x]).truncate();
        if height >= 0.9
            && ground_normal(&self.heights, STEP, x, z).y > 0.55
            && (painted || color.y - color.x.max(color.z) >= 0.015)
        {
            Some((height, color))
        } else {
            None
        }
    }

    /// The ground's height at `point`, on this grid alone.
    pub(crate) fn height(&self, point: Vec2) -> Option<f32> {
        Self::height_on(&self.heights, (point + self.origin - self.corner) / self.step)
    }

    /// Where the first corner of its triangles is, and how far apart they are.
    pub(crate) fn squares(&self) -> (Vec2, f32) {
        (self.corner - self.origin, self.step)
    }

    /// The ground's height at `point`, also on the far ground around the detailed part.
    pub(crate) fn height_afar(&self, point: Vec2) -> Option<f32> {
        self.height(point)
            .or_else(|| self.height_beside(point))
            .or_else(|| {
                self.far.iter().find_map(|far| {
                    Self::height_on(&far.heights, (point + self.origin - far.corner) / DISTANT_STEP)
                })
            })
    }

    /// Lets `height_afar` and `pick` go on over the ground drawn around this one.
    pub(crate) fn continue_on(&mut self, distant: &Self) {
        self.far.push(Arc::new(FarGround {
            corner: distant.corner,
            heights: distant.heights.clone(),
        }));
    }

    fn height_on(heights: &[f32], grid: Vec2) -> Option<f32> {
        Self::height_in(heights, GRID, grid)
    }

    fn height_in(heights: &[f32], side: usize, grid: Vec2) -> Option<f32> {
        if grid.min_element() < 0.0 || grid.max_element() >= (side - 1) as f32 {
            return None;
        }
        let cell = grid.floor();
        let delta = grid - cell;
        let i = cell.y as usize * side + cell.x as usize;
        let (a, b, c, d) = (
            heights[i],
            heights[i + 1],
            heights[i + side],
            heights[i + side + 1],
        );
        if follows_falling_diagonal(a, c, b, d) {
            return Some(if delta.x >= delta.y {
                a + (b - a) * delta.x + (d - b) * delta.y
            } else {
                a + (c - a) * delta.y + (d - c) * delta.x
            });
        }
        Some(if delta.x + delta.y <= 1.0 {
            a + (b - a) * delta.x + (c - a) * delta.y
        } else {
            d + (c - d) * (1.0 - delta.x) + (b - d) * (1.0 - delta.y)
        })
    }

    pub fn pick(&self, ray: Ray3d) -> Option<Vec2> {
        let on_ray = |distance: f32| ray.origin + *ray.direction * distance;
        let above_ground = |distance| {
            let point = on_ray(distance);
            self.height_afar(point.xz()).map(|ground| point.y > ground)
        };
        let mut previous = None;
        for i in 0..=1280 {
            let distance = i as f32 * (STEP * 0.5);
            let above = above_ground(distance);
            if let Some(mut near) = previous
                && above == Some(false)
            {
                let mut far = distance;
                for _ in 0..12 {
                    let middle = (near + far) * 0.5;
                    if above_ground(middle) == Some(true) {
                        near = middle;
                    } else {
                        far = middle;
                    }
                }
                return Some(on_ray(far).xz());
            }
            previous = (above == Some(true)).then_some(distance);
        }
        None
    }

    fn refresh_foundation(
        &mut self,
        world: &World,
        low: Vec2,
        high: Vec2,
    ) -> Option<(UVec2, UVec2, bool)> {
        let limit = Vec2::splat((GRID - 1) as f32);
        let lower = ((low + self.origin - self.corner) / STEP).floor();
        let upper = ((high + self.origin - self.corner) / STEP).ceil();
        if lower.max_element() > limit.x || upper.min_element() < 0.0 {
            return None;
        }
        let start = lower.clamp(Vec2::ZERO, limit).as_uvec2();
        let end = upper.clamp(Vec2::ZERO, limit).as_uvec2();
        let point = self.corner + start.as_vec2() * STEP;
        let size = end - start + UVec2::ONE;
        let patch = world.terrain_region(point.x, point.y, size.x, size.y, STEP);
        self.pads = building_pads(world);
        self.pads.extend(&self.other_pads);
        let mut height_changed = false;
        for (row, heights) in patch.chunks_exact(size.x as usize).enumerate() {
            let offset = (start.y as usize + row) * GRID + start.x as usize;
            for (i, &height) in (offset..).zip(heights) {
                if self.heights[i] != height && !self.belongs_to_other(i) {
                    self.heights[i] = height;
                    height_changed = true;
                }
            }
        }
        // Normals and slope colors also depend on adjacent height samples.
        // How far the ground was turned depends on what is twice `reach` away.
        let reach = (FILLED / STEP).round() as u32;
        let around = |start: UVec2, end: UVec2, by: u32| {
            (start.saturating_sub(UVec2::splat(by)), (end + by).min(UVec2::splat((GRID - 1) as u32)))
        };
        let (first, last) = around(start, end, 2 * reach);
        let (low, high) = around(first, last, 2 * reach);
        let width = (high.x - low.x + 1) as usize;
        let changed = (low.y..=high.y)
            .flat_map(|z| (low.x..=high.x).map(move |x| z as usize * GRID + x as usize))
            .map(|i| (self.heights[i] - self.base_heights[i]).abs())
            .collect();
        let changed = turned(changed, width, reach as usize);
        let paint = PaintIndex::beyond_map(&world.paints_flat(), self.origin);
        let scorch = world.scorch_flat();
        let palette = Palette::new();
        for z in first.y as usize..=last.y as usize {
            for x in first.x as usize..=last.x as usize {
                let i = z * GRID + x;
                if self.belongs_to_other(i) {
                    continue;
                }
                let point = self.corner + Vec2::new(x as f32, z as f32) * STEP;
                self.colors[i] = palette.color(
                    point,
                    self.heights[i],
                    1.0 - ground_normal(&self.heights, STEP, x, z).y,
                    changed[(z - low.y as usize) * width + x - low.x as usize],
                    &paint,
                    &scorch,
                );
            }
        }
        Some((first, last, height_changed))
    }

    /// Levels a place as the core will for a building there; gives back the heights that were
    /// there before.
    fn level(&mut self, centre: Vec2, inner: f32, level: f32) -> Vec<(usize, f32)> {
        let at = (centre + self.origin - self.corner) / STEP;
        let reach = (inner + PAD_SLOPE) / STEP;
        let limit = Vec2::splat((GRID - 1) as f32);
        let first = (at - reach).floor().clamp(Vec2::ZERO, limit).as_uvec2();
        let last = (at + reach).ceil().clamp(Vec2::ZERO, limit).as_uvec2();
        let mut saved = Vec::new();
        for z in first.y..=last.y {
            for x in first.x..=last.x {
                let away = at.distance(Vec2::new(x as f32, z as f32)) * STEP;
                let share = 1.0 - crate::atmosphere::smooth(inner, inner + PAD_SLOPE, away);
                let index = z as usize * GRID + x as usize;
                if share > 0.0 {
                    let height = self.heights[index];
                    saved.push((index, height));
                    self.heights[index] = height + (level - height) * share;
                }
            }
        }
        saved
    }

    /// Whether this sample of the fine ground lies nearer to another village.
    fn belongs_to_other(&self, index: usize) -> bool {
        if self.others.is_empty() {
            return false;
        }
        let at = self.corner + Vec2::new((index % GRID) as f32, (index / GRID) as f32) * STEP;
        let own = at.distance_squared(self.origin);
        self.others.iter().any(|other| at.distance_squared(*other) < own)
    }

    /// Takes over what the villages round this one have made of their land; the samples of the
    /// fine ground that changed, and those that are higher or lower than they were.
    fn take_land(&mut self, land: &mut land::LandChanges) -> [Option<(UVec2, UVec2)>; 2] {
        for horizon in &land.horizons {
            self.continue_on(horizon);
        }
        self.fine.extend(land.take_cells());
        if !land.centres.is_empty() {
            self.others = std::mem::take(&mut land.centres);
            let own = self.pads.len() - self.other_pads.len();
            self.pads.truncate(own);
            self.other_pads = std::mem::take(&mut land.pads);
            self.pads.extend(&self.other_pads);
        }
        let mut changed: [Option<(UVec2, UVec2)>; 2] = [None; 2];
        for part in land.adopted.drain(..) {
            for (index, height, color) in part.points {
                if self.heights[index] == height && self.colors[index] == color {
                    continue;
                }
                let moved = self.heights[index] != height;
                self.heights[index] = height;
                self.colors[index] = color;
                let at = UVec2::new((index % GRID) as u32, (index / GRID) as u32);
                for range in &mut changed[..1 + usize::from(moved)] {
                    *range = Some(range.map_or((at, at), |(low, high)| (low.min(at), high.max(at))));
                }
            }
            debug_assert!(part.first.cmple(part.last).all());
        }
        changed
    }

    pub fn spawn_water(
        &mut self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        material: Handle<crate::water::WaterMaterial>,
        channels_in_reference: bool,
    ) {
        let channels = std::mem::take(&mut self.channels);
        let channels = if channels_in_reference {
            Vec::new()
        } else {
            channels
        };
        let basins = ChannelSurface::new(&channels, self.corner, STEP, GRID);
        let mut tiles = WaterTiles {
            surface: crate::water::Surface::new(GRID, &self.rivers),
            material,
            entities: HashMap::new(),
            channels,
            beside: Vec::new(),
            basins,
            channel_entity: None,
        };
        for tile in Self::positions() {
            tiles.refresh(tile, self, commands, meshes);
        }
        tiles.refresh_channels(self, commands, meshes);
        commands.insert_resource(tiles);
    }

    pub fn spawn(
        &self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        material: Handle<GroundMaterial>,
    ) {
        for at in Self::positions() {
            let mesh = meshes.add(self.tile(at, 1));
            let centre = self.corner - self.origin
                + Vec2::new((at.0 + TILE / 2) as f32, (at.1 + TILE / 2) as f32) * STEP;
            commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),
                Transform::IDENTITY,
                TileLod {
                    at,
                    centre,
                    current: 0,
                    levels: [Some(mesh), None, None],
                    detail: None,
                    showing_detail: false,
                    held: false,
                },
            ));
        }
    }

    fn tile(&self, (x0, z0): (usize, usize), stride: usize) -> Mesh {
        self.tile_mesh((x0, z0), stride, None)
    }

    fn near_tile(
        &self,
        (x0, z0): (usize, usize),
        subdivisions: usize,
        height_maps: Option<[&Image; 3]>,
    ) -> (Mesh, Vec<[f32; 2]>) {
        let edge = TILE * subdivisions;
        let side = edge + 1;
        let mut positions = Vec::with_capacity(side * side);
        let mut normals = Vec::with_capacity(side * side);
        let mut colors = Vec::with_capacity(side * side);
        let mut relief = Vec::with_capacity(side * side);
        let mut indices = Vec::with_capacity(edge * edge * 6);
        // only the buildings that can reach this tile matter for its relief
        let tile_low = self.corner + Vec2::new(x0 as f32, z0 as f32) * STEP;
        let tile_high = tile_low + Vec2::splat(TILE as f32 * STEP);
        let pads = self
            .pads
            .iter()
            .filter(|&&[x, z, radius]| {
                let reach = radius + PAD_FADE;
                x + reach >= tile_low.x
                    && x - reach <= tile_high.x
                    && z + reach >= tile_low.y
                    && z - reach <= tile_high.y
            })
            .copied()
            .collect::<Vec<_>>();
        for z in 0..side {
            for x in 0..side {
                let cx = (x / subdivisions).min(TILE - 1);
                let cz = (z / subdivisions).min(TILE - 1);
                let (gx, gz) = (x0 + cx, z0 + cz);
                let delta = Vec2::new(
                    (x - cx * subdivisions) as f32,
                    (z - cz * subdivisions) as f32,
                ) / subdivisions as f32;
                let northwest = gz * GRID + gx;
                let corners = [
                    northwest,
                    northwest + GRID,
                    northwest + 1,
                    northwest + GRID + 1,
                ];
                let heights = corners.map(|index| self.heights[index]);
                let weights = triangle_weights(heights, delta);
                let height = Vec4::from_array(heights).dot(weights);
                let color = corners
                    .into_iter()
                    .zip(weights.to_array())
                    .map(|(index, weight)| Vec4::from_array(self.colors[index]) * weight)
                    .sum::<Vec4>();
                let normal = Vec3::new(
                    heights[0].lerp(heights[1], delta.y) - heights[2].lerp(heights[3], delta.y),
                    STEP,
                    heights[0].lerp(heights[2], delta.x) - heights[1].lerp(heights[3], delta.x),
                )
                .normalize();
                let local = self.corner - self.origin
                    + Vec2::new(gx as f32 + delta.x, gz as f32 + delta.y) * STEP;
                let world = local + self.origin;
                let seam = x.min(edge - x).min(z.min(edge - z)) as f32 / subdivisions as f32;
                let grain =
                    (world.x * 17.1 + world.y * 6.7).sin() * (world.x * 8.3 - world.y * 19.9).sin();
                let grass = color.y > color.x.max(color.z) + 0.015;
                let layer = if normal.y < 0.78 {
                    2
                } else if grass {
                    0
                } else {
                    1
                };
                let amplitude = if grass { 0.055 } else { 0.16 };
                let displacement = height_maps
                    .and_then(|maps| sample_relief(maps[layer], world))
                    .unwrap_or(grain * 0.35)
                    * amplitude
                    * crate::atmosphere::smooth(0.0, 1.0, seam)
                    * relief_weight(&pads, world);
                positions.push([local.x, height, local.y]);
                normals.push(normal.to_array());
                colors.push(color.to_array());
                relief.push([height, displacement]);
            }
        }
        for z in 0..edge {
            for x in 0..edge {
                let i = (z * side + x) as u32;
                let down = i + side as u32;
                let grid_x = x0 + x / subdivisions;
                let grid_z = z0 + z / subdivisions;
                let nw = grid_z * GRID + grid_x;
                let falling = follows_falling_diagonal(
                    self.heights[nw],
                    self.heights[nw + GRID],
                    self.heights[nw + 1],
                    self.heights[nw + GRID + 1],
                );
                if falling {
                    indices.extend([i, down, down + 1, i, down + 1, i + 1]);
                } else {
                    indices.extend([i, down, i + 1, i + 1, down, down + 1]);
                }
            }
        }
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_indices(Indices::U32(indices));
        (mesh, relief)
    }

    fn tile_mesh(&self, (x0, z0): (usize, usize), stride: usize, inner: Option<&Ground>) -> Mesh {
        let x1 = (x0 + TILE).min(GRID - 1);
        let z1 = (z0 + TILE).min(GRID - 1);
        let mut positions = Vec::new();
        let mut colors = Vec::new();
        let mut normals = Vec::new();
        let mut indices = Vec::new();
        let mut vertices = [u16::MAX; (TILE + 1) * (TILE + 1)];
        let mut sample_vertex = |x4: usize, z4: usize| {
            let (x, z) = (x4 / 4, z4 / 4);
            let on_grid = x4 % 4 == 0 && z4 % 4 == 0;
            let slot = (z - z0) * (TILE + 1) + x - x0;
            if on_grid && vertices[slot] != u16::MAX {
                return vertices[slot];
            }
            let at = self.corner + Vec2::new(x4 as f32, z4 as f32) * (self.step / 4.0);
            let inside = (DISTANT_INNER * 4)..=(DISTANT_END * 4);
            let on_seam = (inside.contains(&x4) && (z4 == *inside.start() || z4 == *inside.end()))
                || (inside.contains(&z4) && (x4 == *inside.start() || x4 == *inside.end()));
            let (height, color, normal) = if let Some(inner) = inner.filter(|_| on_seam) {
                let fx = x4 - *inside.start();
                let fz = z4 - *inside.start();
                let i = fz * GRID + fx;
                (
                    inner.heights[i],
                    inner.colors[i],
                    ground_normal(&inner.heights, STEP, fx, fz),
                )
            } else {
                let i = z * GRID + x;
                (
                    self.heights[i],
                    self.colors[i],
                    ground_normal(&self.heights, self.step, x, z),
                )
            };
            let index = positions.len() as u16;
            let local = at - self.origin;
            positions.push([local.x, height, local.y]);
            colors.push(color);
            normals.push(normal.to_array());
            if on_grid {
                vertices[slot] = index;
            }
            index
        };
        for z in (z0..z1).step_by(stride) {
            for x in (x0..x1).step_by(stride) {
                let east = x + stride;
                let south = z + stride;
                if inner.is_some() {
                    // Fan the coarse triangle against the inner patch's four short edges.
                    let (nw, sw, ne, se) = ((x, z), (x, south), (east, z), (east, south));
                    let seam = if (DISTANT_INNER..DISTANT_END).contains(&x) {
                        match z {
                            z if z + 1 == DISTANT_INNER => Some(([ne, sw, se], [nw, sw, ne])),
                            DISTANT_END => Some(([sw, ne, nw], [sw, se, ne])),
                            _ => None,
                        }
                    } else if (DISTANT_INNER..DISTANT_END).contains(&z) {
                        match x {
                            x if x + 1 == DISTANT_INNER => Some(([sw, se, ne], [nw, sw, ne])),
                            DISTANT_END => Some(([ne, nw, sw], [sw, se, ne])),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    if let Some(([apex, a, b], regular)) = seam {
                        let mut edge = |i: usize| {
                            sample_vertex(a.0 * (4 - i) + b.0 * i, a.1 * (4 - i) + b.1 * i)
                        };
                        let vertices = [edge(0), edge(1), edge(2), edge(3), edge(4)];
                        let apex = sample_vertex(apex.0 * 4, apex.1 * 4);
                        for pair in vertices.windows(2) {
                            indices.extend([apex, pair[0], pair[1]]);
                        }
                        indices.extend(regular.map(|(x, z)| sample_vertex(x * 4, z * 4)));
                        continue;
                    }
                }
                let height = |x: usize, z: usize| self.heights[z * GRID + x];
                let mut vertex = |x, z| sample_vertex(x * 4, z * 4);
                if stride == 1 || (x != x0 && z != z0 && east != x1 && south != z1) {
                    let (nw, sw, ne, se) = (
                        vertex(x, z),
                        vertex(x, south),
                        vertex(east, z),
                        vertex(east, south),
                    );
                    // Fold each cell along the diagonal whose corners are closest in height, so
                    // banks and cuttings follow their contour instead of a sawtooth.
                    if follows_falling_diagonal(
                        height(x, z),
                        height(x, south),
                        height(east, z),
                        height(east, south),
                    ) {
                        indices.extend([nw, sw, se, nw, se, ne]);
                    } else {
                        indices.extend([nw, sw, ne, sw, se, ne]);
                    }
                    continue;
                }
                // Every tile meets its neighbours at full grid resolution even when its
                // interior draws coarse triangles. A small fan fills each perimeter cell.
                let mut perimeter = Vec::with_capacity(2 * stride + 2);
                perimeter.push(vertex(x, z));
                if x == x0 {
                    perimeter.extend((z + 1..south).map(|row| vertex(x, row)));
                }
                perimeter.push(vertex(x, south));
                if south == z1 {
                    perimeter.extend((x + 1..east).map(|col| vertex(col, south)));
                }
                perimeter.push(vertex(east, south));
                if east == x1 {
                    perimeter.extend((z + 1..south).rev().map(|row| vertex(east, row)));
                }
                perimeter.push(vertex(east, z));
                if z == z0 {
                    perimeter.extend((x + 1..east).rev().map(|col| vertex(col, z)));
                }
                let centre = vertex(x + stride / 2, z + stride / 2);
                for i in 0..perimeter.len() {
                    indices.extend([centre, perimeter[i], perimeter[(i + 1) % perimeter.len()]]);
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
        .with_inserted_indices(Indices::U16(indices))
    }
}

/// Whether a grid cell should be split along its north-west to south-east diagonal.
/// Ties keep the original south-west to north-east split.
pub(crate) fn follows_falling_diagonal(nw: f32, sw: f32, ne: f32, se: f32) -> bool {
    (nw - se).abs() + 1e-4 < (sw - ne).abs()
}

fn triangle_weights([nw, sw, ne, se]: [f32; 4], at: Vec2) -> Vec4 {
    if follows_falling_diagonal(nw, sw, ne, se) {
        if at.x >= at.y {
            Vec4::new(1.0 - at.x, 0.0, at.x - at.y, at.y)
        } else {
            Vec4::new(1.0 - at.y, at.y - at.x, 0.0, at.x)
        }
    } else if at.x + at.y <= 1.0 {
        Vec4::new(1.0 - at.x - at.y, at.y, at.x, 0.0)
    } else {
        Vec4::new(0.0, 1.0 - at.x, 1.0 - at.y, at.x + at.y - 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn cells_fold_along_the_bank_contour() {
        // A bank running north-west to south-east: those two corners are on the same level.
        assert!(follows_falling_diagonal(0.0, -3.0, 0.0, 0.0));
        // The other way round, or flat ground, keeps the original fold.
        assert!(!follows_falling_diagonal(0.0, 0.0, 0.0, -3.0));
        assert!(!follows_falling_diagonal(1.0, 1.0, 1.0, 1.0));
    }

    #[test]
    fn no_grass_stays_where_a_hill_made_flat_keeps_its_old_height() {
        // A slope levelled at the height of its middle, with untouched ground round it.
        let width = 24;
        let changed = |i: usize| {
            let (x, z) = (i % width, i / width);
            let level = (6..18).contains(&x) && (6..18).contains(&z);
            if level { (x as f32 - 12.0).abs() * 0.5 } else { 0.0 }
        };
        let before: Vec<f32> = (0..width * width).map(changed).collect();
        let after = turned(before.clone(), width, 3);
        assert_eq!(before[12 * width + 12], 0.0);
        assert!(after[12 * width + 12] >= 1.0, "{}", after[12 * width + 12]);
        // Round it nothing changes, and it stays as it was where nothing was levelled.
        assert!((0..width).all(|x| after[3 * width + x] == 0.0 && after[21 * width + x] == 0.0));
        assert!((0..width).all(|z| after[z * width + 3] == 0.0 && after[z * width + 20] == 0.0));
        assert_eq!(turned(before.clone(), width, 0), before);
    }

    #[test]
    fn painting_ground_does_not_invalidate_water_but_levelling_does() {
        let origin = Vec2::new(0.0, -300.0);
        let mut world = World::new(24_718_116_680_949, 0, -300);
        world.cheat(3, 0, 0);
        let mut ground = Ground::new(&world, origin);
        let bounds = (Vec2::new(8.0, 8.0), Vec2::new(24.0, 24.0));
        assert_eq!(world.paint_ground(3, 16, 16, 4, 0, 0), 0);
        let (_, _, height_changed) = ground
            .refresh_foundation(&world, bounds.0, bounds.1)
            .unwrap();
        assert!(!height_changed);
        assert_eq!(world.level_ground(16, 16, 5, 15.0), 0);
        let (_, _, height_changed) = ground
            .refresh_foundation(&world, bounds.0, bounds.1)
            .unwrap();
        assert!(height_changed);
    }

    #[test]
    fn movement_across_paint_cells_preserves_layer_order_and_erasures() {
        let paint = PaintIndex::new(&[
            -32.0, 0.0, 12.0, 0.0, 0.0, 4.0, -32.0, 0.0, 8.0, 1.0, 45.0, 2.0, -30.0, 2.0, 1.0, 0.0,
            0.0, 0.0,
        ]);
        assert_eq!(paint.kind_at(Vec2::new(-35.0, -3.0)), Some(2));
        assert_eq!(paint.kind_at(Vec2::new(-28.0, 4.0)), Some(2));
        assert_eq!(paint.kind_at(Vec2::new(-30.0, 2.0)), Some(0));
        assert_eq!(paint.kind_at(Vec2::new(-22.0, 0.0)), Some(4));
        assert_eq!(paint.kind_at(Vec2::new(-19.0, 0.0)), None);
    }

    /// Coarse ground has a point every ten metres, and a river may be narrower than that.
    #[test]
    fn a_river_far_away_is_not_a_row_of_puddles() {
        for seed in [1337, 7, 90210] {
            let world = World::new(seed, 0, 0);
            let origin = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
            let began = std::time::Instant::now();
            let far = Ground::new(&world, origin).distant(&world);
            let took = began.elapsed();
            let (mut river, mut wet) = (0, 0);
            let side = (GRID - 1) * 2;
            let land = world.natural_land_region(far.corner.x, far.corner.y, side as u32, side as u32, DISTANT_STEP / 2.0);
            for (i, [height, stage]) in land.into_iter().enumerate().filter(|(_, land)| land[1] - land[0] > 0.6 && land[1] > 0.0) {
                let grid = Vec2::new((i % side) as f32, (i / side) as f32) / 2.0;
                river += 1;
                wet += usize::from(Ground::height_on(&far.heights, grid).is_some_and(|ground| ground < stage));
                assert!(height.is_finite());
            }
            eprintln!("{seed}: {wet} of {river} wet, {took:?}");
            assert!(river > 1000 && wet * 100 >= river * 98, "{wet} of {river}");
        }
    }

    #[test]
    fn the_far_ground_carries_on_from_the_detailed_ground() {
        let world = World::new(1337, 0, 0);
        let origin = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
        let mut ground = Ground::new(&world, origin);
        let outside = Vec2::new(900.0, -300.0);
        assert_eq!(ground.height_afar(outside), None);
        ground.continue_on(&ground.distant(&world));
        // The detailed part still answers for itself, and only for itself.
        assert_eq!(ground.height(outside), None);
        let inside = Vec2::new(40.0, 25.0);
        assert_eq!(ground.height_afar(inside), ground.height(inside));
        // Everywhere the view can go there is ground.
        for at in [
            outside,
            Vec2::splat(REACH),
            Vec2::splat(-REACH),
            Vec2::new(REACH, -REACH),
        ] {
            assert!(ground.height_afar(at).is_some(), "{at}");
        }
        assert_eq!(ground.height_afar(Vec2::splat(-REACH - 500.0)), None);
        // The pointer finds it from above.
        let above = Vec3::new(outside.x, 400.0, outside.y);
        let hit = ground.pick(Ray3d::new(above, Dir3::NEG_Y)).unwrap();
        assert!(hit.distance(outside) < 0.01);
    }

    #[test]
    fn a_place_shown_level_goes_back_to_what_it_was() {
        let world = game_core::World::new(24_718_116_680_949, 0, -300);
        let origin = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
        let mut ground = Ground::new(&world, origin);
        let before = ground.heights.clone();
        let at = Vec2::new(31.0, -22.0);
        let level = ground.height(at).unwrap() + 2.0;
        let saved = ground.level(at, 6.0, level);
        assert!((ground.height(at).unwrap() - level).abs() < 1e-3);
        assert_eq!(ground.height(at + 20.0), Ground::new(&world, origin).height(at + 20.0));
        for (index, height) in saved {
            ground.heights[index] = height;
        }
        assert_eq!(ground.heights, before);
    }

    #[test]
    fn relief_fades_out_under_and_around_buildings() {
        let pads = [[10.0, 10.0, 5.0]];
        assert_eq!(relief_weight(&pads, Vec2::new(10.0, 10.0)), 0.0);
        assert_eq!(relief_weight(&pads, Vec2::new(14.9, 10.0)), 0.0);
        assert_eq!(relief_weight(&pads, Vec2::new(10.0 + 5.0 + PAD_FADE, 10.0)), 1.0);
        let edge = relief_weight(&pads, Vec2::new(10.0 + 5.0 + PAD_FADE * 0.5, 10.0));
        assert!(edge > 0.0 && edge < 1.0);
        assert_eq!(relief_weight(&[], Vec2::ZERO), 1.0);
    }

    #[test]
    fn adjacent_levels_keep_identical_edge_samples() {
        let ground = Ground {
            origin: Vec2::ZERO,
            corner: Vec2::ZERO,
            step: STEP,
            heights: (0..GRID * GRID).map(|i| (i % 7) as f32).collect(),
            base_heights: Vec::new(),
            colors: vec![[1.0; 4]; GRID * GRID],
            rivers: Vec::new(),
            channels: Vec::new(),
            pads: Vec::new(),
            far: Vec::new(),
            fine: HashMap::new(),
            others: Vec::new(),
            other_pads: Vec::new(),
            east: None,
            west: None,
        };
        let samples = |mesh: Mesh| {
            let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("ground mesh has no positions");
            };
            let mut seam: Vec<_> = positions
                .iter()
                .copied()
                .filter(|position| position[0] == TILE as f32 * STEP)
                .collect();
            seam.sort_by(|a, b| a[2].total_cmp(&b[2]));
            seam
        };
        let detailed = samples(ground.tile((0, 0), 1));
        let coarse = samples(ground.tile((TILE, 0), 4));
        assert_eq!(detailed.len(), TILE + 1);
        assert_eq!(detailed, coarse);
    }

    #[test]
    fn distant_tiles_match_every_inner_edge_without_backfacing_triangles() {
        let patch = |step, corner, height| Ground {
            origin: Vec2::ZERO,
            corner,
            step,
            heights: vec![height; GRID * GRID],
            base_heights: Vec::new(),
            colors: vec![[1.0; 4]; GRID * GRID],
            rivers: Vec::new(),
            channels: Vec::new(),
            pads: Vec::new(),
            far: Vec::new(),
            fine: HashMap::new(),
            others: Vec::new(),
            other_pads: Vec::new(),
            east: None,
            west: None,
        };
        let inner = patch(STEP, Vec2::ZERO, 4.0);
        let outer = patch(
            DISTANT_STEP,
            -Vec2::splat(DISTANT_INNER as f32 * DISTANT_STEP),
            7.0,
        );
        let extent = 2.0 * RADIUS;
        let inner_tiles = DISTANT_INNER;
        for (tile, axis, coordinate) in [
            ((inner_tiles - TILE, inner_tiles), 0, 0.0),
            ((DISTANT_END, inner_tiles), 0, extent),
            ((inner_tiles, inner_tiles - TILE), 2, 0.0),
            ((inner_tiles, DISTANT_END), 2, extent),
        ] {
            let mesh = outer.tile_mesh(tile, 1, Some(&inner));
            let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("distant mesh has no positions");
            };
            let mut seam: Vec<_> = positions
                .iter()
                .filter(|position| position[axis] == coordinate)
                .map(|position| {
                    assert_eq!(position[1], 4.0);
                    position[2 - axis]
                })
                .collect();
            seam.sort_by(f32::total_cmp);
            assert_eq!(
                seam,
                (0..=4 * TILE).map(|i| i as f32 * STEP).collect::<Vec<_>>(),
            );
            let Some(Indices::U16(indices)) = mesh.indices() else {
                panic!("distant mesh has no indices");
            };
            for triangle in indices.chunks_exact(3) {
                let at = |i: usize| Vec3::from_array(positions[triangle[i] as usize]);
                assert!((at(1) - at(0)).cross(at(2) - at(0)).y > 0.0);
            }
        }
    }
}

impl WaterTiles {
    pub(crate) fn material_ref(&self) -> &Handle<crate::water::WaterMaterial> {
        &self.material
    }

    pub(crate) fn shore_field(&self, ground: &Ground) -> (Vec<u8>, Vec4) {
        let data = self
            .surface
            .shore_distances(&self.basins, &ground.heights, STEP);
        let first = ground.corner - ground.origin - Vec2::splat(STEP * 0.5);
        (
            data,
            Vec4::new(first.x, first.y, GRID as f32 * STEP, GRID as f32),
        )
    }

    pub(crate) fn level_at(&self, ground: &Ground, local: Vec2, tide: f32) -> f32 {
        let grid = (local + ground.origin - ground.corner) / ground.step;
        let channel = self.basins.level(grid, GRID, &ground.heights);
        if channel.is_finite() {
            channel
        } else {
            self.surface.level(grid, tide, &ground.heights)
        }
    }

    fn refresh_channels(
        &mut self,
        ground: &Ground,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
    ) {
        let next = self
            .basins
            .mesh(ground.corner - ground.origin, STEP, GRID, &ground.heights);
        self.channel_entity =
            Self::replace(self.channel_entity, next, &self.material, commands, meshes);
    }

    fn refresh(
        &mut self,
        at: (usize, usize),
        ground: &Ground,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
    ) {
        let (x, z) = at;
        let next = self.surface.tile(
            ground.corner - ground.origin,
            STEP,
            &ground.heights,
            x..x + TILE,
            z..z + TILE,
            Some(&self.basins),
        );
        if let Some(entity) = Self::replace(
            self.entities.get(&at).copied(),
            next,
            &self.material,
            commands,
            meshes,
        ) {
            self.entities.insert(at, entity);
        } else {
            self.entities.remove(&at);
        }
    }

    fn replace(
        existing: Option<Entity>,
        next: Option<Mesh>,
        material: &Handle<crate::water::WaterMaterial>,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
    ) -> Option<Entity> {
        match (existing, next) {
            (Some(entity), Some(mesh)) => {
                commands.entity(entity).insert(Mesh3d(meshes.add(mesh)));
                Some(entity)
            }
            (None, Some(mesh)) => Some(
                commands
                    .spawn((
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(material.clone()),
                        bevy::light::NotShadowCaster,
                        Transform::IDENTITY,
                    ))
                    .id(),
            ),
            (Some(entity), None) => {
                commands.entity(entity).despawn();
                None
            }
            (None, None) => None,
        }
    }
}

#[derive(Message)]
pub(crate) struct GroundHeightChange {
    pub lower: Vec2,
    pub upper: Vec2,
}

pub(crate) fn refresh_foundations(
    mut commands: Commands,
    session: Option<NonSendMut<Session>>,
    mut scene: ResMut<WorldScene>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut tiles: Query<(&mut Mesh3d, &mut TileLod)>,
    mut water: ResMut<WaterTiles>,
    mut height_changes: MessageWriter<GroundHeightChange>,
    mut land: ResMut<land::LandChanges>,
    grounds: Query<&MeshMaterial3d<GroundMaterial>, Without<crate::paint_map::Rehearsal>>,
) {
    let Some(mut session) = session else { return };
    let foundation = session.take_foundation();
    if foundation.is_none() && !land.is_changed() {
        return;
    }
    let ground = scene.ground_mut();
    let mut updated = None;
    if let Some((lower, upper)) = foundation {
        updated = ground.refresh_foundation(session.world(), lower, upper);
        if updated.is_none_or(|(_, _, changed)| changed) {
            height_changes.write(GroundHeightChange {
                lower: lower + ground.origin(),
                upper: upper + ground.origin(),
            });
        }
    }
    if land.is_changed() {
        let land = land.bypass_change_detection();
        let [changed, moved] = ground.take_land(land);
        if let Some((low, high)) = moved {
            height_changes.write(GroundHeightChange {
                lower: ground.corner + low.as_vec2() * STEP,
                upper: ground.corner + high.as_vec2() * STEP,
            });
        }
        if let Some((low, high)) = changed {
            // the slopes beside a changed sample change with it
            let low = low.saturating_sub(UVec2::ONE);
            let high = (high + UVec2::ONE).min(UVec2::splat((GRID - 1) as u32));
            updated = Some(updated.map_or((low, high, true), |(first, last, _)| {
                (first.min(low), last.max(high), true)
            }));
        }
        for horizon in std::mem::take(&mut land.horizons) {
            let Some(material) = grounds.iter().next() else { break };
            let city = horizon.corner.x + (GRID - 1) as f32 * DISTANT_STEP * 0.5;
            if city > 0.0 {
                ground.east = Some(city - ground.origin.x + land::PAST_CITY);
            } else {
                ground.west = Some(city - ground.origin.x - land::PAST_CITY);
            }
            horizon.spawn_beyond(&mut commands, &mut meshes, &material.0, &water.material, ground.corner);
        }
        if let Some(beside) = land.channels.take() {
            water.beside = beside;
        }
    }
    let height_changed = updated.is_some_and(|(_, _, changed)| changed);
    let mut channels: Vec<_> = session.world().channel_surfaces().collect();
    channels.extend(&water.beside);
    let channels_changed = water.channels != channels;
    if channels_changed {
        water.basins = ChannelSurface::new(&channels, ground.corner, STEP, GRID);
        water.channels = channels;
        // The channel may claim or release cells on either side of the edit box.
        for tile in Ground::positions() {
            water.refresh(tile, ground, &mut commands, &mut meshes);
        }
    }
    if channels_changed
        || updated
            .is_some_and(|(first, last, changed)| changed && water.basins.touches(first, last))
    {
        water.refresh_channels(ground, &mut commands, &mut meshes);
    }
    let Some((first, last, _)) = updated else {
        return;
    };
    for (mut mesh, mut tile) in &mut tiles {
        let (x, z) = (tile.at.0 as u32, tile.at.1 as u32);
        let edge = TILE as u32;
        if x > last.x || z > last.y || x + edge < first.x || z + edge < first.y {
            continue;
        }
        let current = tile.current;
        let updated = meshes.add(ground.tile(tile.at, 1 << current));
        tile.levels = [None, None, None];
        tile.levels[current] = Some(updated.clone());
        tile.detail = None;
        tile.showing_detail = false;
        tile.held = false;
        mesh.0 = updated;
        if height_changed && !channels_changed {
            water.refresh(tile.at, ground, &mut commands, &mut meshes);
        }
    }
}

#[derive(Component)]
pub(crate) struct TileLod {
    at: (usize, usize),
    centre: Vec2,
    current: usize,
    levels: [Option<Handle<Mesh>>; 3],
    detail: Option<NearTile>,
    showing_detail: bool,
    /// It shows the ground as a building that is being placed will level it.
    held: bool,
}

/// A building that is still being placed: how far round its middle the ground will be level, if
/// it can stand there.
#[derive(Component, Clone, Copy, PartialEq)]
pub(crate) struct LevelsGround(pub(crate) Option<f32>);

/// Shows the ground level under a building that is being placed, just as it will be (terrain.ts
/// `setPreview`). Only the few tiles it touches are drawn anew, and only when it moves.
pub(crate) fn preview_pad(
    ghosts: Query<(&LevelsGround, &Transform)>,
    mut scene: ResMut<WorldScene>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut tiles: Query<(&mut Mesh3d, &mut TileLod)>,
    mut shown: Local<Option<(Vec3, f32)>>,
) {
    let wanted = ghosts
        .iter()
        .find_map(|(levels, place)| Some((place.translation, levels.0?)));
    if wanted.is_none() && shown.is_none() {
        return;
    }
    let same = *shown == wanted;
    *shown = wanted;
    let ground = scene.bypass_change_detection().ground_mut();
    let saved = wanted.map(|(at, inner)| ground.level(at.xz(), inner, at.y));
    for (mut mesh, mut tile) in &mut tiles {
        let touched = wanted.is_some_and(|(at, inner)| {
            let beyond = (at.xz() - tile.centre).abs() - TILE as f32 * STEP * 0.5;
            beyond.max_element() < inner + PAD_SLOPE + STEP
        });
        if touched && !(same && tile.held) {
            let stride = if tile.showing_detail { 1 } else { 1 << tile.current };
            mesh.0 = meshes.add(ground.tile(tile.at, stride));
            tile.held = true;
        } else if !touched && tile.held {
            tile.held = false;
            let own = match &tile.detail {
                Some(near) if tile.showing_detail => Some(near.handle.clone()),
                _ => tile.levels[tile.current].clone(),
            };
            if let Some(own) = own {
                mesh.0 = own;
            }
        }
    }
    for (index, height) in saved.into_iter().flatten() {
        ground.heights[index] = height;
    }
}

struct NearTile {
    subdivisions: usize,
    handle: Handle<Mesh>,
    relief: Vec<[f32; 2]>,
    strength: f32,
    scanned: bool,
}

fn sample_relief(image: &Image, position: Vec2) -> Option<f32> {
    let size = image.texture_descriptor.size;
    let uv =
        (position * 0.32).rem_euclid(Vec2::ONE) * Vec2::new(size.width as f32, size.height as f32);
    let data = image.data.as_ref()?;
    let x = uv.x as usize % size.width as usize;
    let z = uv.y as usize % size.height as usize;
    // (one number for a point, or four of which the first counts)
    let each = data.len() / (size.width * size.height).max(1) as usize;
    data.get((z * size.width as usize + x) * each)
        .map(|height| f32::from(*height) / 255.0 - 0.5)
}

/// The ground throws no shadow of its own on Low and Medium, as in the browser: every tile would be drawn once more
/// into each shadow map, for the odd hill at sunset.
pub(crate) fn cast_shadows(
    mut commands: Commands,
    quality: Res<crate::graphics::Quality>,
    tiles: Query<(Entity, Has<bevy::light::NotShadowCaster>), With<TileLod>>,
    added: Query<(), Added<TileLod>>,
) {
    if !quality.is_changed() && added.is_empty() {
        return;
    }
    let cast = quality.enhanced();
    for (tile, none) in &tiles {
        if cast && none {
            commands.entity(tile).remove::<bevy::light::NotShadowCaster>();
        } else if !cast && !none {
            commands.entity(tile).insert(bevy::light::NotShadowCaster);
        }
    }
}

pub(crate) fn update_lod(
    scene: Res<WorldScene>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    quality: Res<crate::graphics::Quality>,
    water: Option<Res<WaterTiles>>,
    photos: Res<crate::pbr_textures::PhotoSets>,
    images: Res<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    cameras: Query<&Transform, With<Camera3d>>,
    mut tiles: Query<(&mut Mesh3d, &mut TileLod)>,
) {
    let Ok(camera) = cameras.single() else { return };
    let at = camera.translation.xz();
    let quality = options.resolve(
        *quality,
        &graphics,
        crate::renderer_options::Group::Textures,
    );
    let detail = if graphics.software {
        1.0 / 3.0
    } else {
        quality.terrain_detail()
    };
    let (subdivisions, reach) = match quality {
        crate::graphics::Quality::Low => (1, 0.0),
        crate::graphics::Quality::Medium => (2, 22.0),
        crate::graphics::Quality::High => (4, 32.0),
        crate::graphics::Quality::Ultra => (8, 40.0),
    };
    let ground = scene.ground();
    let height_maps = if subdivisions >= 4 {
        photos.relief_images(&images)
    } else {
        None
    };
    let altitude = camera.translation.y - ground.height(at).unwrap_or(0.0);
    for (mut mesh, mut tile) in &mut tiles {
        if tile.held {
            continue;
        }
        let tile_edge = ((at - tile.centre).abs() - TILE as f32 * STEP * 0.5).max(Vec2::ZERO);
        let local_distance = Vec2::new(tile_edge.length(), altitude.max(0.0)).length();
        if subdivisions > 1 && local_distance < reach {
            let key = tile.at;
            if tile.detail.as_ref().is_none_or(|near| {
                near.subdivisions != subdivisions || near.scanned != height_maps.is_some()
            }) {
                let (dense, relief) = ground.near_tile(key, subdivisions, height_maps);
                tile.detail = Some(NearTile {
                    subdivisions,
                    handle: meshes.add(dense),
                    relief,
                    strength: 0.0,
                    scanned: height_maps.is_some(),
                });
            }
            let near = tile.detail.as_mut().expect("near mesh created");
            let strength = 1.0 - crate::atmosphere::smooth(reach * 0.52, reach, local_distance);
            if (strength - near.strength).abs() >= 0.04
                && let Some(mut target) = meshes.get_mut(&near.handle)
                && let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
                    target.attribute_mut(Mesh::ATTRIBUTE_POSITION)
            {
                for (vertex, &[base, offset]) in positions.iter_mut().zip(&near.relief) {
                    vertex[1] = base + offset * strength;
                }
                near.strength = strength;
            }
            if mesh.0 != near.handle {
                mesh.0 = near.handle.clone();
            }
            tile.showing_detail = true;
            continue;
        }
        let replacing_detail = std::mem::take(&mut tile.showing_detail);
        if replacing_detail {
            // Only near tiles retain their dense mesh data.
            tile.detail = None;
        }
        let distance = at.distance(tile.centre);
        let scaled = distance / detail;
        // Keep near shores on the same triangles as the water's interpolated bed.
        let near_water = !graphics.software
            && distance < 380.0
            && scaled >= 350.0
            && water.as_ref().is_some_and(|water| {
                let (x, z) = tile.at;
                let first = UVec2::new(x as u32, z as u32);
                water.entities.contains_key(&tile.at)
                    || water
                        .basins
                        .touches(first, first + UVec2::splat(TILE as u32))
            });
        let level = if scaled < 380.0 || near_water {
            0
        } else if scaled < 800.0 {
            1
        } else {
            2
        };
        if !replacing_detail
            && (level == tile.current
                || (level < tile.current
                    && !near_water
                    && scaled > [0.0, 350.0, 760.0][tile.current]))
        {
            continue;
        }
        let key = tile.at;
        let lod_mesh = tile.levels[level]
            .get_or_insert_with(|| meshes.add(scene.ground().tile(key, 1 << level)));
        mesh.0 = lod_mesh.clone();
        tile.current = level;
    }
}

fn ground_normal(heights: &[f32], step: f32, x: usize, z: usize) -> Vec3 {
    normal_on(heights, GRID, step, x, z)
}

fn normal_on(heights: &[f32], side: usize, step: f32, x: usize, z: usize) -> Vec3 {
    let dx = heights[z * side + x.saturating_sub(1)] - heights[z * side + (x + 1).min(side - 1)];
    let dz = heights[z.saturating_sub(1) * side + x] - heights[(z + 1).min(side - 1) * side + x];
    Vec3::new(dx, step * 2.0, dz).normalize()
}

struct Palette {
    grass: [LinearRgba; 4],
    forest: LinearRgba,
    sand: LinearRgba,
    wet: LinearRgba,
    rock: [LinearRgba; 2],
    snow: LinearRgba,
    dirt: LinearRgba,
    scorch: [LinearRgba; 2],
    painted: [LinearRgba; crate::paint_map::GROUNDS.len()],
}

impl Palette {
    fn new() -> Self {
        let rgb =
            |hex: u32| Color::srgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8).to_linear();
        Self {
            grass: [0x5e733f, 0x75844d, 0x90905e, 0x6e7954].map(rgb),
            forest: rgb(0x475637),
            sand: rgb(0xb09a75),
            wet: rgb(0x81735d),
            rock: [0x666059, 0x8b8175].map(rgb),
            snow: rgb(0xf2f5f8),
            dirt: rgb(0x8a765b),
            scorch: [0x15110e, 0x3a3430].map(rgb),
            painted: crate::paint_map::GROUNDS.map(|(_, hex)| rgb(hex)),
        }
    }

    // Broad terrain colours, evaluated on the same world grid as the browser.
    fn color(
        &self,
        at: Vec2,
        h: f32,
        slope: f32,
        edit: f32,
        paint: &PaintIndex,
        scorch: &[f32],
    ) -> [f32; 4] {
        let smooth = |v: f32, lo: f32, hi: f32| {
            let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let (x, z) = (at.x, at.y);
        let noise = (x * 0.11).sin() * (z * 0.13).cos() * 0.5
            + (x * 0.31 + z * 0.23).sin() * 0.25
            + (x * 0.047 - z * 0.061).sin() * 0.5;
        let mut color = self.grass[0].mix(&self.grass[1], (0.5 + noise * 0.5).clamp(0.0, 1.0));
        color = color.mix(&self.grass[2], smooth(noise, 0.2, 1.0) * 0.45);
        color = color.mix(&self.grass[3], smooth(h, 10.0, 30.0) * 0.7);
        if h > 1.5 {
            let canopy = (x * 0.018 + 1.0).sin() * (z * 0.021).cos() + noise * 0.15;
            color = color.mix(&self.forest, smooth(canopy, 0.25, 0.7) * 0.35);
        }
        color = color.mix(&self.sand, 1.0 - smooth(h, 0.5, 1.7));
        color = color.mix(&self.wet, (1.0 - smooth(h, -0.4, 0.5)) * 0.9);
        let steep = smooth(slope, 0.1, 0.24);
        let rock = (steep + smooth(h, 40.0, 62.0) * 0.5).clamp(0.0, 1.0);
        color = color.mix(&self.rock[(noise > 0.2) as usize], rock * 0.92);
        color = color.mix(
            &self.snow,
            smooth(h + noise * 6.0 - slope * 30.0, 66.0, 82.0),
        );
        for (i, mark) in scorch.chunks_exact(3).enumerate() {
            let d = at - Vec2::new(mark[0], mark[1]);
            if d.abs().max_element() > mark[2] {
                continue;
            }
            let edge = mark[2] * (0.8 + 0.2 * (d.y.atan2(d.x) * 5.0 + (i * 3) as f32).sin());
            let distance = d.length();
            if distance < edge {
                color = color.mix(
                    &self.scorch[(distance >= edge * 0.5) as usize],
                    ((1.0 - smooth(distance, edge * 0.45, edge)) * 1.3).min(1.0) * 0.92,
                );
            }
        }
        if edit > 0.04 {
            color = color.mix(&self.dirt, smooth(edit + noise * 0.25, 0.3, 1.4) * 0.8);
        }
        if let Some(kind) = paint.kind_at(at)
            && let Some(painted) = kind.checked_sub(1).and_then(|i| self.painted.get(i))
        {
            // Grass is thin on a steep bank. A lawn that is as green there as on the flat glares in a low sun.
            let thin = if crate::paint_map::is_bare(kind as u8) { 0.0 } else { steep * 0.55 };
            return painted.mix(&color, thin).to_f32_array();
        }
        color.to_f32_array()
    }
}

const PAINT_CELL: f32 = 32.0;

struct PaintStroke {
    centre: Vec2,
    half_size: Vec2,
    rotation: Vec2,
    kind: usize,
}

struct PaintIndex {
    /// The square (its middle and half its side) where a finer map shows the paint.
    shown: Option<(Vec2, f32)>,
    strokes: Vec<PaintStroke>,
    cells: HashMap<IVec2, Vec<usize>>,
}

impl PaintIndex {
    /// The strokes on the player's ground that the paint map round `hall` does not show.
    fn beyond_map(raw: &[f32], hall: Vec2) -> Self {
        Self {
            shown: Some(crate::paint_map::covered(hall)),
            ..Self::new(raw)
        }
    }

    fn new(raw: &[f32]) -> Self {
        let mut index = Self {
            shown: None,
            strokes: Vec::with_capacity(raw.len() / 6),
            cells: HashMap::new(),
        };
        for stroke in raw.chunks_exact(6) {
            let centre = Vec2::new(stroke[0], stroke[1]);
            let half_size = Vec2::new(stroke[2], stroke[3]);
            let (sin, cos) = stroke[4].to_radians().sin_cos();
            let rotation = Vec2::new(cos, sin);
            let size = if half_size.y <= 0.0 {
                Vec2::splat(half_size.x)
            } else {
                let absolute = rotation.abs();
                Vec2::new(half_size.dot(absolute), half_size.dot(absolute.yx()))
            };
            let min = ((centre - size - Vec2::splat(0.001)) / PAINT_CELL)
                .floor()
                .as_ivec2();
            let max = ((centre + size + Vec2::splat(0.001)) / PAINT_CELL)
                .floor()
                .as_ivec2();
            for z in min.y..=max.y {
                for x in min.x..=max.x {
                    index
                        .cells
                        .entry(IVec2::new(x, z))
                        .or_default()
                        .push(index.strokes.len());
                }
            }
            index.strokes.push(PaintStroke {
                centre,
                half_size,
                rotation,
                kind: stroke[5] as usize,
            });
        }
        index
    }

    fn kind_at(&self, point: Vec2) -> Option<usize> {
        if self.strokes.is_empty()
            || self.shown.is_some_and(|(middle, half)| {
                (point - middle).abs().max_element() < half
            })
        {
            return None;
        }
        let cell = (point / PAINT_CELL).floor().as_ivec2();
        self.cells.get(&cell)?.iter().rev().find_map(|&id| {
            let stroke = &self.strokes[id];
            let delta = point - stroke.centre;
            let contains = if stroke.half_size.y <= 0.0 {
                delta.length_squared() <= stroke.half_size.x * stroke.half_size.x
            } else {
                let Vec2 { x: cos, y: sin } = stroke.rotation;
                let u = delta.x * cos + delta.y * sin;
                let v = -delta.x * sin + delta.y * cos;
                u.abs() <= stroke.half_size.x && v.abs() <= stroke.half_size.y
            };
            contains.then_some(stroke.kind)
        })
    }
}
