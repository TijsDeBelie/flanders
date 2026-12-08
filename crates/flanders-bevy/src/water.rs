use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    mesh::Indices,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, PrimitiveTopology},
    shader::ShaderRef,
};

const SEA_LEVEL: f32 = 0.14;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct Water {
    #[uniform(100)]
    origin: Vec4,
}

impl MaterialExtension for Water {
    fn fragment_shader() -> ShaderRef {
        "embedded://flanders_bevy/water.wesl".into()
    }
}

pub type WaterMaterial = ExtendedMaterial<StandardMaterial, Water>;

pub struct WaterPlugin;

impl Plugin for WaterPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "water.wesl");
        app.add_plugins(MaterialPlugin::<WaterMaterial>::default());
    }
}

pub fn material(origin: Vec2) -> WaterMaterial {
    WaterMaterial {
        base: StandardMaterial {
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.28,
            reflectance: 0.42,
            ..default()
        },
        extension: Water {
            origin: Vec4::new(origin.x, origin.y, SEA_LEVEL, 0.0),
        },
    }
}

/// Shares the ground's cell boundaries. Each cell belongs to the sea or the river.
pub struct Surface {
    size: usize,
    river_cells: Vec<bool>,
    levels: Vec<f32>,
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
        let mut levels = vec![SEA_LEVEL; size * size];
        for z in 1..size - 1 {
            for x in 1..size - 1 {
                let cell = z * cells + x;
                if [cell, cell - 1, cell - cells, cell - cells - 1]
                    .into_iter()
                    .any(|i| !river_cells[i])
                {
                    continue;
                }
                let i = z * size + x;
                let stage = river_vertex(stages, size, x, z);
                let fraction = (stage / 1.2).clamp(0.0, 1.0);
                let falloff = fraction * fraction * (3.0 - 2.0 * fraction);
                levels[i] = (stage + SEA_LEVEL * (1.0 - falloff)).max(SEA_LEVEL);
            }
        }
        Self {
            size,
            river_cells,
            levels,
        }
    }

    pub fn tile(
        &self,
        offset: Vec2,
        step: f32,
        ground: &[f32],
        columns: Range<usize>,
        rows: Range<usize>,
    ) -> Option<Mesh> {
        let mut vertices = Vec::new();
        let mut attributes = Vec::new();
        let mut indices = Vec::new();
        for z in rows {
            for x in columns.clone() {
                let river = self.river_cells[z * (self.size - 1) + x];
                let corners = [(x, z), (x, z + 1), (x + 1, z), (x + 1, z + 1)];
                let samples = corners.map(|(x, z)| {
                    let i = z * self.size + x;
                    let level = if river { self.levels[i] } else { SEA_LEVEL };
                    (level, level - ground[i])
                });
                if samples.iter().all(|&(_, depth)| depth <= 0.01) {
                    continue;
                }
                let i = vertices.len() as u32;
                for ((x, z), (level, depth)) in corners.into_iter().zip(samples) {
                    let at = offset + step * Vec2::new(x as f32, z as f32);
                    vertices.push([at.x, level, at.y]);
                    attributes.push([depth, river as u8 as f32, 0.0, 1.0]);
                }
                indices.extend([i, i + 1, i + 2, i + 2, i + 1, i + 3]);
            }
        }
        water_mesh(vertices, attributes, indices)
    }
}

pub type Channel = ([f32; 4], bool);

/// One group of adjoining cuts, sampled on the same triangles as the ground.
#[derive(Default)]
struct Basin {
    cells: BTreeSet<[usize; 2]>,
    vertices: BTreeMap<[usize; 2], BasinVertex>,
}

#[derive(Default)]
struct BasinVertex {
    standing_level: Option<f32>,
    river_height: f32,
    river_weight: f32,
}

impl Basin {
    fn add(
        &mut self,
        ([x, z, reach, level], river): Channel,
        corner: Vec2,
        step: f32,
        size: usize,
    ) {
        let centre = (Vec2::new(x, z) - corner) / step;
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
                vertex.standing_level = Some(
                    vertex
                        .standing_level
                        .map_or(level, |previous| previous.min(level)),
                );
            }
        }
    }
}

pub struct ChannelSurface {
    basins: Vec<Basin>,
}

impl ChannelSurface {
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

    pub fn mesh(&self, offset: Vec2, step: f32, size: usize, ground: &[f32]) -> Option<Mesh> {
        let mut positions = Vec::new();
        let mut attributes = Vec::new();
        let mut indices = Vec::new();
        for basin in &self.basins {
            let mut ids = BTreeMap::new();
            for (&[x, z], sample) in &basin.vertices {
                let level = sample
                    .standing_level
                    .unwrap_or_else(|| sample.river_height / sample.river_weight);
                let at = offset + step * Vec2::new(x as f32, z as f32);
                ids.insert([x, z], positions.len() as u32);
                positions.push([at.x, level, at.y]);
                attributes.push([level - ground[z * size + x], 1.0, 1.0, 1.0]);
            }
            for &[x, z] in &basin.cells {
                let [nw, sw, ne, se] = cell_corners(x, z).map(|key| ids[&key]);
                indices.extend([nw, sw, ne, ne, sw, se]);
            }
        }
        water_mesh(positions, attributes, indices)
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

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn standing_water_uses_one_height_and_shared_triangles_across_the_basin() {
        let channels = [
            ([106.0, -94.0, 4.0, 3.0], false),
            ([112.0, -94.0, 4.0, 3.0], false),
        ];
        let water = ChannelSurface::new(&channels, Vec2::new(100.0, -100.0), 2.0, 10);
        assert_eq!(water.basins.len(), 1);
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
        assert!(colors.iter().all(|color| color[0] == -1.0));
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
        assert!(
            water.basins[1]
                .vertices
                .values()
                .all(|sample| sample.standing_level == Some(4.0))
        );
    }
}

fn water_mesh(
    vertices: Vec<[f32; 3]>,
    attributes: Vec<[f32; 4]>,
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
        .with_inserted_indices(Indices::U32(indices)),
    )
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
