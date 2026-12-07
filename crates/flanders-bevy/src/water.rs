use std::ops::Range;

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
