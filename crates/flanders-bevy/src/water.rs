use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    material::OpaqueRendererMethod,
    mesh::Indices,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, Extent3d, PrimitiveTopology, TextureDimension, TextureFormat,
        },
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};

use crate::{
    building_textures::prepare_normal_map, graphics::Quality, ground_material::noise_layers,
    scene::Graphics, terrain::follows_falling_diagonal,
};

const MEAN_TIDE: f32 = -0.25;
pub(crate) const LOW_TIDE: f32 = -0.51;
const HIGH_TIDE: f32 = MEAN_TIDE + 0.19 + 0.07;

/// Marks moving vessels in the presentation scene as sources of wake foam.
#[derive(Component)]
pub(crate) struct Wake;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct Water {
    #[uniform(100)]
    origin: Vec4,
    #[texture(101)]
    #[sampler(102)]
    normal: Handle<Image>,
    #[storage(103, read_only)]
    clock: Handle<ShaderBuffer>,
    #[texture(104)]
    #[sampler(105)]
    shore: Handle<Image>,
    #[uniform(106)]
    shore_grid: Vec4,
}

impl Water {
    pub(crate) fn set_shore(&mut self, field: Handle<Image>, grid: Vec4) {
        self.shore = field;
        self.shore_grid = grid;
    }
}
impl MaterialExtension for Water {
    fn vertex_shader() -> ShaderRef {
        "embedded://flanders_bevy/water.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "embedded://flanders_bevy/water.wesl".into()
    }

    fn enable_prepass() -> bool {
        false
    }
}

pub type WaterMaterial = ExtendedMaterial<StandardMaterial, Water>;

pub struct WaterPlugin;

impl Plugin for WaterPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "water.wesl");
        app.add_plugins(MaterialPlugin::<WaterMaterial>::default())
            .add_systems(Update, reflections);
    }
}

/// Under the physical sky (High and Ultra) the water reflects the scene: it reads the opaque
/// scene that `mirror.rs` copies, and traces its reflections through the
/// depth prepass. Low and Medium keep the browser's painted reflection.
fn reflections(
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    mut materials: ResMut<Assets<WaterMaterial>>,
    mut added: MessageReader<AssetEvent<WaterMaterial>>,
) {
    let new = added
        .read()
        .any(|event| matches!(event, AssetEvent::Added { .. }));
    if !quality.is_changed() && !options.is_changed() && !new {
        return;
    }
    let quality = options.resolve(*quality, &graphics, crate::renderer_options::Group::Water);
    let steps = quality.reflection_steps() as f32;
    let detail = match quality {
        Quality::Low => 0.0,
        Quality::Medium => 1.0,
        Quality::High => 2.0,
        Quality::Ultra => 3.0,
    };
    for (_, material) in materials.iter_mut() {
        if material.extension.origin.z != steps || material.extension.origin.w != detail {
            material.extension.origin.z = steps;
            material.extension.origin.w = detail;
            // (Not `specular_transmission`, which moves the water to Bevy's pass for glass: see `mirror.rs`.)
        }
    }
}

pub(crate) fn tide(seconds: f32) -> f32 {
    MEAN_TIDE + (seconds * 0.09).sin() * 0.19 + (seconds * 0.031).sin() * 0.07
}

pub fn material(origin: Vec2, normal: Handle<Image>, clock: Handle<ShaderBuffer>) -> WaterMaterial {
    WaterMaterial {
        base: StandardMaterial {
            alpha_mode: AlphaMode::Blend,
            opaque_render_method: OpaqueRendererMethod::Forward,
            perceptual_roughness: 0.12,
            reflectance: 0.42,
            ..default()
        },
        extension: Water {
            origin: origin.extend(0.0).extend(0.0),
            shore: normal.clone(),
            normal,
            clock,
            shore_grid: Vec4::ZERO,
        },
    }
}

pub fn normal_texture() -> Image {
    const SIZE: usize = 512;
    let heights = noise_layers(
        SIZE,
        &[
            (4, 1.0, false),
            (8, 0.55, false),
            (16, 0.3, true),
            (32, 0.16, true),
        ],
        1_234_567,
    );
    let heights_at = |x: usize, z: usize| heights[(z % SIZE) * SIZE + x % SIZE];
    let mut pixels = Vec::with_capacity(SIZE * SIZE * 4);
    for z in 0..SIZE {
        for x in 0..SIZE {
            let dx = heights_at(x + 1, z) - heights_at(x + SIZE - 1, z);
            let dz = heights_at(x, z + 1) - heights_at(x, z + SIZE - 1);
            let normal = Vec3::new(-dx * 5.5, -dz * 5.5, 1.0).normalize();
            pixels.extend(
                (normal * 127.5 + Vec3::splat(127.5))
                    .to_array()
                    .map(|value| value as u8),
            );
            pixels.push(255);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    prepare_normal_map(&mut image);
    image
}

/// Shares the ground's cell boundaries. Each cell belongs to the sea or the river.
pub struct Surface {
    size: usize,
    river_cells: Vec<bool>,
    stages: Vec<f32>,
}

impl Surface {
    pub fn new(size: usize, stages: &[f32]) -> Self {
        let cells = size - 1;
        let mut river_cells = vec![false; cells * cells];
        for (i, _) in stages.iter().enumerate().filter(|&(_, stage)| *stage > 0.0) {
            let (x, z) = (i % size, i / size);
            for cz in z.saturating_sub(2)..(z + 2).min(cells) {
                for cx in x.saturating_sub(2)..(x + 2).min(cells) {
                    river_cells[cz * cells + cx] = true;
                }
            }
        }
        let mut river_stages = vec![0.0; size * size];
        for z in 0..size {
            for x in 0..size {
                // (at the rim the cells there are decide: the river runs on beyond it)
                let around = |at: usize| at.saturating_sub(1)..(at + 1).min(cells);
                if around(z).any(|cz| around(x).any(|cx| !river_cells[cz * cells + cx])) {
                    continue;
                }
                let i = z * size + x;
                river_stages[i] = river_vertex(stages, size, x, z);
            }
        }
        Self {
            size,
            river_cells,
            stages: river_stages,
        }
    }

    pub(crate) fn level(&self, grid: Vec2, tide: f32, ground: &[f32]) -> f32 {
        let Some(([x, z], fraction)) = at_cell(grid, self.size) else {
            return tide;
        };
        if !self.river_cells[z * (self.size - 1) + x] {
            return tide;
        }
        let levels =
            cell_corners(x, z).map(|[x, z]| river_level(self.stages[z * self.size + x], tide));
        triangle_level(levels, fraction, water_diagonal(x, z, self.size, ground))
    }

    pub(crate) fn shore_distances(
        &self,
        basins: &ChannelSurface,
        ground: &[f32],
        step: f32,
    ) -> Vec<u8> {
        let size = self.size;
        let mut depth: Vec<_> = self
            .stages
            .iter()
            .zip(ground)
            .map(|(&stage, &land)| river_level(stage, MEAN_TIDE) - land)
            .collect();
        let mut channel_depth = vec![f32::NEG_INFINITY; depth.len()];
        for basin in &basins.basins {
            for &[x, z] in basin.vertices.keys() {
                let i = z * size + x;
                channel_depth[i] = channel_depth[i].max(basin.level([x, z]) - ground[i]);
            }
        }
        for (depth, channel) in depth.iter_mut().zip(channel_depth) {
            if channel.is_finite() {
                *depth = channel;
            }
        }
        let mut distances = vec![6.0_f32; depth.len()];
        for z in 0..size {
            for x in 0..size {
                let i = z * size + x;
                let height = depth[i];
                for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    if let Some(other) = grid_index(size, x as i32 + dx, z as i32 + dz) {
                        let other_height = depth[other];
                        if height.is_sign_negative() != other_height.is_sign_negative() {
                            let distance =
                                step * height.abs() / (height.abs() + other_height.abs());
                            distances[i] = distances[i].min(distance);
                        }
                    }
                }
            }
        }
        for reverse in [false, true] {
            let sign = if reverse { 1 } else { -1 };
            for position in 0..depth.len() {
                let i = if reverse {
                    depth.len() - 1 - position
                } else {
                    position
                };
                let (x, z) = ((i % size) as i32, (i / size) as i32);
                for (dx, dz, cost) in [
                    (sign, 0, step),
                    (0, sign, step),
                    (-1, sign, step * std::f32::consts::SQRT_2),
                    (1, sign, step * std::f32::consts::SQRT_2),
                ] {
                    if let Some(other) = grid_index(size, x + dx, z + dz)
                        && depth[i].is_sign_negative() == depth[other].is_sign_negative()
                    {
                        distances[i] = distances[i].min(distances[other] + cost);
                    }
                }
            }
        }
        depth
            .into_iter()
            .zip(distances)
            .map(|(depth, distance)| {
                let signed = distance.copysign(-depth);
                ((signed / 12.0 + 0.5) * 255.0).round() as u8
            })
            .collect()
    }

    pub fn tile(
        &self,
        offset: Vec2,
        step: f32,
        ground: &[f32],
        columns: Range<usize>,
        rows: Range<usize>,
        channels: Option<&ChannelSurface>,
    ) -> Option<Mesh> {
        let mut vertices = Vec::new();
        let mut attributes = Vec::new();
        let mut flow = Vec::new();
        let mut indices = Vec::new();
        for z in rows {
            for x in columns.clone() {
                // Excavated water owns these triangles, even over a natural river.
                // Rendering both sheets exposes the edge of one through the other.
                if channels.is_some_and(|channels| channels.covers(x, z)) {
                    continue;
                }
                let river = self.river_cells[z * (self.size - 1) + x];
                let corners = [(x, z), (x, z + 1), (x + 1, z), (x + 1, z + 1)];
                let samples = corners.map(|(x, z)| {
                    let i = z * self.size + x;
                    let stage = if river { self.stages[i] } else { 0.0 };
                    (stage, ground[i])
                });
                if samples
                    .iter()
                    .all(|&(stage, land)| river_level(stage, HIGH_TIDE) - land <= 0.01)
                {
                    continue;
                }
                let i = vertices.len() as u32;
                for ((x, z), (stage, land)) in corners.into_iter().zip(samples) {
                    let at = offset + step * Vec2::new(x as f32, z as f32);
                    vertices.push([at.x, river_level(stage, MEAN_TIDE), at.y]);
                    attributes.push([land, river as u8 as f32, 0.0, stage]);
                    let direction = if river {
                        downhill(x, z, self.size, step, |x, z| self.stages[z * self.size + x])
                    } else {
                        Vec2::ZERO
                    };
                    flow.push(direction.to_array());
                }
                indices.extend(cell_triangles(
                    [i, i + 1, i + 2, i + 3],
                    water_diagonal(x, z, self.size, ground),
                ));
            }
        }
        water_mesh(vertices, attributes, flow, indices)
    }
}

fn grid_index(size: usize, x: i32, z: i32) -> Option<usize> {
    (x >= 0 && z >= 0 && x < size as i32 && z < size as i32).then(|| z as usize * size + x as usize)
}

fn river_level(stage: f32, tide: f32) -> f32 {
    tide.max(stage + tide * (1.0 - crate::atmosphere::smooth(0.0, 1.2, stage)))
}

pub type Channel = ([f32; 4], bool);

/// One group of adjoining cuts, sampled on the same triangles as the ground.
#[derive(Default)]
struct Basin {
    cells: BTreeSet<[usize; 2]>,
    vertices: BTreeMap<[usize; 2], BasinVertex>,
    standing_level: Option<f32>,
}

#[derive(Default)]
struct BasinVertex {
    standing: bool,
    river_height: f32,
    river_weight: f32,
}

impl Basin {
    fn level(&self, key: [usize; 2]) -> f32 {
        let sample = &self.vertices[&key];
        if sample.standing {
            self.standing_level
                .expect("standing vertices have a basin level")
        } else {
            sample.river_height / sample.river_weight
        }
    }

    fn add(
        &mut self,
        ([x, z, reach, level], river): Channel,
        corner: Vec2,
        step: f32,
        size: usize,
    ) {
        let centre = (Vec2::new(x, z) - corner) / step;
        if !river {
            self.standing_level = Some(
                self.standing_level
                    .map_or(level, |previous| previous.min(level)),
            );
        }
        let radius = reach / step;
        let first = (centre - radius).ceil().max(Vec2::ZERO).as_ivec2();
        let last = (centre + radius)
            .floor()
            .min(Vec2::splat((size - 1) as f32))
            .as_ivec2();
        let mut touched = BTreeSet::new();
        for z in first.y..=last.y {
            for x in first.x..=last.x {
                if centre.distance_squared(Vec2::new(x as f32, z as f32)) >= radius * radius {
                    continue;
                }
                for cz in (z - 1).max(0)..=z.min(size as i32 - 2) {
                    for cx in (x - 1).max(0)..=x.min(size as i32 - 2) {
                        let (cx, cz) = (cx as usize, cz as usize);
                        self.cells.insert([cx, cz]);
                        touched.extend(cell_corners(cx, cz));
                    }
                }
            }
        }
        for at @ [x, z] in touched {
            let vertex = self.vertices.entry(at).or_default();
            if river {
                let distance = centre.distance(Vec2::new(x as f32, z as f32));
                let weight = 1.0 / (1.0 + (distance / (radius * 0.42)).powi(4));
                vertex.river_height += level * weight;
                vertex.river_weight += weight;
            } else {
                vertex.standing = true;
            }
        }
    }
}

pub struct ChannelSurface {
    basins: Vec<Basin>,
}

impl ChannelSurface {
    fn covers(&self, x: usize, z: usize) -> bool {
        self.basins
            .iter()
            .any(|basin| basin.cells.contains(&[x, z]))
    }

    pub fn new(channels: &[Channel], corner: Vec2, step: f32, size: usize) -> Self {
        let mut roots: Vec<_> = (0..channels.len()).collect();
        for (i, &([x, z, radius, _], _)) in channels.iter().enumerate() {
            for (j, &([qx, qz, reach, _], _)) in channels[..i].iter().enumerate() {
                if Vec2::new(x, z).distance_squared(Vec2::new(qx, qz)) <= (radius + reach).powi(2) {
                    let a = basin_root(&mut roots, i);
                    let b = basin_root(&mut roots, j);
                    roots[a] = b;
                }
            }
        }
        let mut basins = BTreeMap::<_, Basin>::new();
        for (i, &channel) in channels.iter().enumerate() {
            basins
                .entry(basin_root(&mut roots, i))
                .or_default()
                .add(channel, corner, step, size);
        }
        Self {
            basins: basins.into_values().collect(),
        }
    }

    pub fn touches(&self, first: UVec2, last: UVec2) -> bool {
        let start = [first.x as usize, 0];
        let end = [last.x as usize, usize::MAX];
        self.basins.iter().any(|basin| {
            basin
                .vertices
                .range(start..=end)
                .any(|(&[_, z], _)| (first.y as usize..=last.y as usize).contains(&z))
        })
    }

    pub(crate) fn level(&self, grid: Vec2, size: usize, ground: &[f32]) -> f32 {
        let Some(([x, z], fraction)) = at_cell(grid, size) else {
            return f32::NEG_INFINITY;
        };
        self.basins
            .iter()
            .filter(|basin| basin.cells.contains(&[x, z]))
            .map(|basin| {
                triangle_level(
                    cell_corners(x, z).map(|key| basin.level(key)),
                    fraction,
                    water_diagonal(x, z, size, ground),
                )
            })
            .fold(f32::NEG_INFINITY, f32::max)
    }

    pub fn mesh(&self, offset: Vec2, step: f32, size: usize, ground: &[f32]) -> Option<Mesh> {
        self.mesh_within(offset, step, size, ground, 0..size, 0..size)
    }

    /// The water of these columns and rows of cells only.
    pub(crate) fn mesh_within(
        &self,
        offset: Vec2,
        step: f32,
        size: usize,
        ground: &[f32],
        columns: Range<usize>,
        rows: Range<usize>,
    ) -> Option<Mesh> {
        let mut positions = Vec::new();
        let mut attributes = Vec::new();
        let mut flow = Vec::new();
        let mut indices = Vec::new();
        for basin in &self.basins {
            let mut ids = BTreeMap::new();
            for &[x, z] in basin.vertices.keys() {
                let level = basin.level([x, z]);
                let at = offset + step * Vec2::new(x as f32, z as f32);
                ids.insert([x, z], positions.len() as u32);
                positions.push([at.x, level, at.y]);
                attributes.push([ground[z * size + x], 0.0, 1.0, 0.0]);
                let direction = downhill(x, z, size, step, |x, z| {
                    if basin.vertices.contains_key(&[x, z]) {
                        basin.level([x, z])
                    } else {
                        level
                    }
                });
                flow.push(direction.to_array());
            }
            for &[x, z] in &basin.cells {
                if !columns.contains(&x) || !rows.contains(&z) {
                    continue;
                }
                indices.extend(cell_triangles(
                    cell_corners(x, z).map(|key| ids[&key]),
                    water_diagonal(x, z, size, ground),
                ));
            }
        }
        water_mesh(positions, attributes, flow, indices)
    }
}

fn basin_root(roots: &mut [usize], mut index: usize) -> usize {
    while roots[index] != index {
        roots[index] = roots[roots[index]];
        index = roots[index];
    }
    index
}

fn cell_corners(x: usize, z: usize) -> [[usize; 2]; 4] {
    [[x, z], [x, z + 1], [x + 1, z], [x + 1, z + 1]]
}

fn at_cell(grid: Vec2, size: usize) -> Option<([usize; 2], Vec2)> {
    if grid.min_element() < 0.0 || grid.max_element() >= (size - 1) as f32 {
        return None;
    }
    let corner = grid.floor();
    Some(([corner.x as usize, corner.y as usize], grid - corner))
}

fn water_diagonal(x: usize, z: usize, size: usize, ground: &[f32]) -> bool {
    let [nw, sw, ne, se] = cell_corners(x, z).map(|[x, z]| ground[z * size + x]);
    follows_falling_diagonal(nw, sw, ne, se)
}

fn cell_triangles([nw, sw, ne, se]: [u32; 4], falling: bool) -> [u32; 6] {
    if falling {
        [nw, sw, se, nw, se, ne]
    } else {
        [nw, sw, ne, ne, sw, se]
    }
}

fn triangle_level([nw, sw, ne, se]: [f32; 4], at: Vec2, falling: bool) -> f32 {
    if falling {
        if at.x >= at.y {
            nw + (ne - nw) * at.x + (se - ne) * at.y
        } else {
            nw + (sw - nw) * at.y + (se - sw) * at.x
        }
    } else if at.x + at.y <= 1.0 {
        nw + (ne - nw) * at.x + (sw - nw) * at.y
    } else {
        se + (sw - se) * (1.0 - at.x) + (ne - se) * (1.0 - at.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn coastline_keeps_cells_that_only_flood_at_high_tide() {
        let surface = Surface::new(4, &[0.0; 16]);
        let tile = |height| surface.tile(Vec2::ZERO, 2.5, &[height; 16], 0..3, 0..3, None);
        assert!(tile(-0.15).is_some());
        assert!(tile(0.1).is_none());
        assert_eq!(tide(0.0), MEAN_TIDE);
        assert!(tide(20.0) > MEAN_TIDE + 0.2);
        assert_eq!(river_level(0.0, MEAN_TIDE), MEAN_TIDE);
        assert_eq!(river_level(1.2, MEAN_TIDE), 1.2);
    }

    #[test]
    fn water_and_bed_share_the_diagonal_at_a_saddle() {
        let surface = Surface::new(2, &[0.0; 4]);
        let ground = [-1.0, 2.0, 1.0, -0.75];
        let mesh = surface
            .tile(Vec2::ZERO, 2.5, &ground, 0..1, 0..1, None)
            .unwrap();
        assert_eq!(
            mesh.indices().unwrap().iter().collect::<Vec<_>>(),
            [0, 1, 3, 0, 3, 2],
        );
        assert_eq!(
            triangle_level([-1.0, 1.0, 2.0, -0.75], Vec2::splat(0.5), true),
            -0.875,
        );
    }

    #[test]
    fn shoreline_field_changes_sign_at_the_bank() {
        let surface = Surface::new(4, &[0.0; 16]);
        let ground = [-2.0, -0.5, 0.5, 2.0].repeat(4);
        let channels = ChannelSurface::new(&[], Vec2::ZERO, 2.5, 4);
        let shore = surface.shore_distances(&channels, &ground, 2.5);
        for row in shore.chunks_exact(4) {
            assert!(row[0] < row[1] && row[1] < 128);
            assert!(row[3] > row[2] && row[2] > 128);
        }
    }

    #[test]
    fn excavated_water_replaces_the_natural_sheet_in_its_cells() {
        let surface = Surface::new(4, &[0.0; 16]);
        let bed = [-1.0; 16];
        let channels = ChannelSurface::new(&[([2.5, 2.5, 1.0, -0.5], false)], Vec2::ZERO, 2.5, 4);
        assert!(
            surface
                .tile(Vec2::ZERO, 2.5, &bed, 0..1, 0..1, Some(&channels))
                .is_none()
        );
        assert!(
            surface
                .tile(Vec2::ZERO, 2.5, &bed, 2..3, 2..3, Some(&channels))
                .is_some()
        );
    }

    #[test]
    fn standing_water_uses_one_height_and_shared_triangles_across_the_basin() {
        let channels = [
            ([106.0, -94.0, 4.0, 3.0], false),
            ([112.0, -94.0, 4.0, 3.5], false),
        ];
        let water = ChannelSurface::new(&channels, Vec2::new(100.0, -100.0), 2.0, 10);
        assert_eq!(water.basins.len(), 1);
        assert_eq!(water.level(Vec2::new(4.4, 3.2), 10, &[4.0; 100]), 3.0);
        assert_eq!(
            water.level(Vec2::new(-1.0, 4.0), 10, &[4.0; 100]),
            f32::NEG_INFINITY
        );
        let mesh = water.mesh(Vec2::ZERO, 2.0, 10, &[4.0; 100]).unwrap();
        let Some(VertexAttributeValues::Float32x3(vertices)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("channel positions missing");
        };
        assert!(vertices.iter().all(|position| position[1] == 3.0));
        assert_eq!(vertices.len(), water.basins[0].vertices.len());
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("channel depths missing");
        };
        assert!(
            colors
                .iter()
                .all(|color| color[0] == 4.0 && color[2] == 1.0)
        );
    }

    #[test]
    fn a_river_keeps_its_level_where_the_grid_ends() {
        let size = 9;
        let mut stages = vec![0.0; size * size];
        for x in 0..size {
            stages[4 * size + x] = 3.0;
        }
        let ground = vec![1.0; size * size];
        let river = Surface::new(size, &stages);
        for x in [0.0, 0.5, 4.0, 7.5, 7.99] {
            assert_eq!(river.level(Vec2::new(x, 4.0), MEAN_TIDE, &ground), 3.0, "{x}");
        }
        assert!(river.level(Vec2::new(7.99, 0.5), MEAN_TIDE, &ground) < 0.0, "the bank is no river");
    }

    #[test]
    fn carved_rivers_flow_downhill_and_keep_disconnected_basins_apart() {
        let channels = [
            ([4.0, 8.0, 4.0, 2.0], true),
            ([10.0, 8.0, 4.0, 2.3], true),
            ([22.0, 8.0, 4.0, 4.0], false),
        ];
        let water = ChannelSurface::new(&channels, Vec2::ZERO, 2.0, 16);
        assert_eq!(water.basins.len(), 2);
        let river = &water.basins[0].vertices;
        let level = |key| river[&key].river_height / river[&key].river_weight;
        // The same samples and mesh counts from the browser's moatSurface fixture.
        assert!((level([2, 4]) - 2.0).abs() < 0.00001);
        assert!((level([4, 4]) - 2.27503).abs() < 0.00001);
        assert!((level([5, 4]) - 2.3).abs() < 0.00001);
        assert_eq!(
            water
                .basins
                .iter()
                .map(|basin| basin.vertices.len())
                .sum::<usize>(),
            65
        );
        assert_eq!(
            water
                .basins
                .iter()
                .map(|basin| basin.cells.len() * 2)
                .sum::<usize>(),
            88
        );
        assert_eq!(water.basins[1].standing_level, Some(4.0));
        assert!(
            water.basins[1]
                .vertices
                .values()
                .all(|sample| sample.standing)
        );
    }
}

fn water_mesh(
    vertices: Vec<[f32; 3]>,
    attributes: Vec<[f32; 4]>,
    flow: Vec<[f32; 2]>,
    indices: Vec<u32>,
) -> Option<Mesh> {
    if indices.is_empty() {
        return None;
    }
    let normals = vec![[0.0, 1.0, 0.0]; vertices.len()];
    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, attributes)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, flow)
        .with_inserted_indices(Indices::U32(indices)),
    )
}

fn downhill(
    x: usize,
    z: usize,
    size: usize,
    step: f32,
    stage: impl Fn(usize, usize) -> f32,
) -> Vec2 {
    let west = x.saturating_sub(1);
    let east = (x + 1).min(size - 1);
    let north = z.saturating_sub(1);
    let south = (z + 1).min(size - 1);
    let slope = Vec2::new(
        (stage(west, z) - stage(east, z)) / (step * (east - west) as f32),
        (stage(x, north) - stage(x, south)) / (step * (south - north) as f32),
    );
    slope.normalize_or_zero() * (slope.length() * 6.0).min(1.2)
}

// Extend the level over the banks so the receiver's triangles determine the water line.
fn river_vertex(stages: &[f32], size: usize, x: usize, z: usize) -> f32 {
    let stage = stages[z * size + x];
    if stage > 0.0 {
        return stage;
    }
    let mut total = 0.0;
    let mut weights = 0.0;
    for nz in z.saturating_sub(2)..=(z + 2).min(size - 1) {
        for nx in x.saturating_sub(2)..=(x + 2).min(size - 1) {
            let distance = nx.abs_diff(x).pow(2) + nz.abs_diff(z).pow(2);
            let level = stages[nz * size + nx];
            if level > 0.0 && (1..=5).contains(&distance) {
                let weight = 1.0 / distance.pow(2) as f32;
                weights += weight;
                total += level * weight;
            }
        }
    }
    if weights > 0.0 { total / weights } else { 0.0 }
}
