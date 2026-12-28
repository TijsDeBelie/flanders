//! How much of the graphics card's memory is set aside for meshes at a time.
//!
//! Bevy keeps meshes together in blocks. A block that is full makes way for a larger one, and all of it is copied: the
//! game then stands still for a moment, up to a fifth of a second with Bevy's own sizes. These start larger, double, and
//! stop sooner, so it happens less often and with less to copy. Blocks much smaller than this cost time in every frame,
//! as the picture is then drawn in more pieces.
//!
//! The file with the detailed buildings has thousands of parts, of every building in every shape. Its meshes stay in
//! ordinary memory until something shows them.

use bevy::{
    asset::RenderAssetUsages,
    gltf::{Gltf, GltfLoaderSettings},
    mesh::{AttributeQuantization, MeshAttributeCompressionFlags, MeshCompressionArgs, VertexAttributeValues},
    prelude::*,
    render::{
        RenderApp, mesh::allocator::MeshAllocatorSettings, slab_allocator::SlabAllocatorSettings,
    },
};

use crate::{building_lod::Unseen, opening::Opening};

const MIB: u64 = 1024 * 1024;

/// How much goes to the graphics card in a frame, in bytes, while somebody plays and under the loading screen. More made
/// the game stutter, and all the buildings of a village at once is a picture that stands still for a second. (Bevy's own
/// limit on uploads loses a texture that is touched again while it waits, and then there is no ground.)
const A_FRAME: usize = 2 << 20;
const A_FRAME_COVERED: usize = 24 << 20;

/// What may still go to the graphics card in this frame.
#[derive(Resource, Default)]
pub(crate) struct MeshRoom {
    left: usize,
    /// Something had to wait for the next frame.
    pub behind: bool,
}

impl MeshRoom {
    #[cfg(test)]
    pub(crate) fn plenty() -> Self {
        Self { left: usize::MAX, behind: false }
    }

    /// Sends a mesh that was kept ready to the graphics card, unless enough goes there this frame.
    pub(crate) fn bring(&mut self, meshes: &mut Assets<Mesh>, mesh: &Handle<Mesh>, usage: RenderAssetUsages) -> bool {
        match meshes.get(mesh) {
            Some(waiting) if !on_card(waiting) => {
                if self.left == 0 {
                    self.behind = true;
                    return false;
                }
                self.left = self.left.saturating_sub(weight(waiting));
            }
            _ => return true,
        }
        if let Some(mut mesh) = meshes.get_mut(mesh) {
            mesh.asset_usage = usage;
        }
        true
    }
}

pub(crate) fn on_card(mesh: &Mesh) -> bool {
    mesh.asset_usage.contains(RenderAssetUsages::RENDER_WORLD)
}

/// Adds the directions that a normal map needs. For meshes of flat faces with corners of their own: that is a sum for each
/// triangle, where the engine's general way (which also joins corners again) takes a hundred times as long. The walls of
/// the royal city took it so long that whoever flew there found no city.
pub(crate) fn add_tangents(mesh: &mut Mesh) {
    let (Some(VertexAttributeValues::Float32x3(at)), Some(VertexAttributeValues::Float32x3(normals)), Some(VertexAttributeValues::Float32x2(uv)), Some(indices)) = (
        mesh.attribute(Mesh::ATTRIBUTE_POSITION),
        mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
        mesh.attribute(Mesh::ATTRIBUTE_UV_0),
        mesh.indices(),
    ) else {
        return;
    };
    // (along the picture's width, and which way its height goes: up, while the rows of a picture count down)
    let mut sums = vec![Vec4::ZERO; at.len()];
    let corners: Vec<usize> = indices.iter().collect();
    for face in corners.chunks_exact(3) {
        let [a, b, c] = [face[0], face[1], face[2]];
        let (first, second) = (Vec3::from(at[b]) - Vec3::from(at[a]), Vec3::from(at[c]) - Vec3::from(at[a]));
        let (du, dv) = (Vec2::from(uv[b]) - Vec2::from(uv[a]), Vec2::from(uv[c]) - Vec2::from(uv[a]));
        let turn = du.perp_dot(dv);
        let along = (first * dv.y - second * du.y) * turn.signum();
        if turn != 0.0 && along != Vec3::ZERO {
            let part = along.normalize().extend(-turn.signum());
            face.iter().for_each(|&corner| sums[corner] += part);
        }
    }
    let tangents: Vec<[f32; 4]> = sums
        .iter()
        .zip(normals)
        .map(|(sum, normal)| {
            let normal = Vec3::from(*normal);
            let along = (sum.truncate() - normal * normal.dot(sum.truncate())).try_normalize();
            let along = along.unwrap_or_else(|| normal.try_normalize().map_or(Vec3::X, |normal| normal.any_orthonormal_vector()));
            along.extend(if sum.w < 0.0 { -1.0 } else { 1.0 }).to_array()
        })
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tangents);
}

/// The same mesh in about half the memory: its directions in four bytes each, and its colours too. Only for what nobody
/// reads again, and for materials that leave the corners to Bevy's own shader.
pub(crate) fn compact(mut mesh: Mesh) -> Mesh {
    let plain = matches!(mesh.attribute(Mesh::ATTRIBUTE_COLOR), Some(VertexAttributeValues::Float32x4(colours))
        if colours.as_flattened().iter().all(|part| (0.0..=1.0).contains(part)));
    let args = MeshCompressionArgs {
        compress_indices: true,
        compress_attributes: MeshAttributeCompressionFlags::COMPRESS_NORMAL | MeshAttributeCompressionFlags::COMPRESS_TANGENT,
        quantize_attributes: plain.then_some((Mesh::ATTRIBUTE_COLOR.id, AttributeQuantization::Unorm8)).into_iter().collect(),
    };
    // (what cannot be made smaller stays as it is)
    let _ = mesh.compress_mesh(&args);
    mesh
}

/// Reads a file of models whose meshes wait until they are shown.
pub(crate) fn load_waiting(server: &AssetServer, path: &'static str) -> Handle<Gltf> {
    server
        .load_builder()
        .with_settings(|settings: &mut GltfLoaderSettings| settings.load_meshes = RenderAssetUsages::MAIN_WORLD)
        .load(path)
}

fn open_room(mut room: ResMut<MeshRoom>, opening: Option<Res<Opening>>) {
    let covered = opening.is_some_and(|opening| opening.covers());
    *room = MeshRoom { left: if covered { A_FRAME_COVERED } else { A_FRAME }, behind: false };
}

/// Brings what is shown but still waits. (The buildings choose for themselves, by how far off they are.)
fn bring_shown(
    changed: Query<&Mesh3d, (Changed<Mesh3d>, Without<Unseen>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut room: ResMut<MeshRoom>,
    mut waiting: Local<Vec<Handle<Mesh>>>,
) {
    for shown in &changed {
        if meshes.get(&shown.0).is_some_and(|mesh| !on_card(mesh)) {
            waiting.push(shown.0.clone());
        }
    }
    waiting.retain(|mesh| !room.bring(&mut meshes, mesh, RenderAssetUsages::default()));
}

/// When something that shows a mesh is made ready for the picture: after the buildings chose.
#[derive(SystemSet, Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Choosing;

pub(crate) struct MeshMemoryPlugin;

impl Plugin for MeshMemoryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MeshRoom>()
            .add_systems(PostUpdate, open_room.before(Choosing))
            .add_systems(PostUpdate, bring_shown.after(Choosing).before(bevy::asset::AssetEventSystems));
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.insert_resource(MeshAllocatorSettings {
                slab_allocator_settings: blocks(),
                ..default()
            });
        }
    }
}

/// How much a mesh brings to the graphics card, in bytes.
pub(crate) fn weight(mesh: &Mesh) -> usize {
    mesh.get_vertex_buffer_size() + mesh.get_index_buffer_bytes().map_or(0, <[u8]>::len)
}

/// How much of the graphics card's memory is claimed at a time. The usual 128 to 256 MB left half a gigabyte unused, and
/// was not faster.
pub(crate) fn graphics_memory() -> wgpu_types::MemoryHints {
    wgpu_types::MemoryHints::Manual { suballocated_device_memory_block_size: 8 * MIB..64 * MIB }
}

fn blocks() -> SlabAllocatorSettings {
    SlabAllocatorSettings {
        // (each of some twenty kinds of shape has a block of its own, and most have little to put in it)
        min_slab_size: 4 * MIB,
        max_slab_size: 64 * MIB,
        // A mesh this large gets a block of its own.
        large_threshold: 32 * MIB,
        growth_factor: 2.0,
    }
}
