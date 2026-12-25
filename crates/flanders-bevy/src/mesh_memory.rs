//! How much of the graphics card's memory is set aside for meshes at a time.
//!
//! Bevy keeps meshes together in blocks. A block that is full makes way for a larger one, and all of it is copied: the
//! game then stands still for a moment, up to a fifth of a second with Bevy's own sizes. These start larger, double, and
//! stop sooner, so it happens less often and with less to copy. Blocks much smaller than this cost time in every frame,
//! as the picture is then drawn in more pieces.

use bevy::{
    prelude::*,
    render::{
        RenderApp, mesh::allocator::MeshAllocatorSettings, slab_allocator::SlabAllocatorSettings,
    },
};

const MIB: u64 = 1024 * 1024;

pub(crate) struct MeshMemoryPlugin;

impl Plugin for MeshMemoryPlugin {
    fn build(&self, app: &mut App) {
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

fn blocks() -> SlabAllocatorSettings {
    SlabAllocatorSettings {
        min_slab_size: 16 * MIB,
        max_slab_size: 256 * MIB,
        // A mesh this large gets a block of its own.
        large_threshold: 128 * MIB,
        growth_factor: 2.0,
    }
}
