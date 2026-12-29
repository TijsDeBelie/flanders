//! The memory of the graphics card: how much there is, and what the game uses it for.
//!
//! A card with a gigabyte or two of its own cannot hold what High needs. Until somebody chooses, the game takes the
//! preset that suits the card. It also leaves some for Windows and for the driver: what does not fit goes in the
//! computer's memory, which is slower (see `allocate` in vendor/wgpu-hal/src/vulkan/device.rs).

use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex, atomic::Ordering},
};

use bevy::{
    prelude::*,
    render::{
        Render, RenderApp,
        mesh::allocator::{ElementClass, MeshAllocator},
        renderer::{RenderAdapter, RenderAdapterInfo, RenderDevice},
        slab_allocator::SlabItemLayout,
    },
};
use wgpu_types::DeviceType;

use crate::graphics::Quality;

const GIB: u64 = 1024 * 1024 * 1024;

/// A card with less of its own than this gets Low, and one with less than the other Medium.
const LITTLE: u64 = 3 * GIB;
const PLENTY: u64 = 6 * GIB;

/// Nobody has chosen a preset yet: `suit_the_card` does, before anything is made.
#[derive(Resource)]
pub(crate) struct NotChosen;

/// What suits the card in this computer.
#[derive(Resource, Clone, Copy)]
pub(crate) struct Suited(pub Quality);

pub(crate) struct CardMemoryPlugin {
    /// Tell now and then what the memory is used for (`--memory`).
    pub report: bool,
}

impl Plugin for CardMemoryPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreStartup, suit_the_card);
        if self.report {
            let shapes = Shapes::default();
            app.insert_resource(shapes.clone()).add_systems(Update, report).add_systems(Last, weigh);
            if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
                render_app.insert_resource(shapes).add_systems(Render, report_shapes);
            }
        }
    }
}

/// For the report: how large every shape is, of its corners and of its faces, and what it is.
#[derive(Resource, Clone, Default)]
struct Shapes(Arc<Mutex<HashMap<AssetId<Mesh>, (usize, usize, String)>>>);

fn weigh(mut changes: MessageReader<AssetEvent<Mesh>>, shapes: Res<Shapes>, meshes: Res<Assets<Mesh>>, server: Res<AssetServer>) {
    let Ok(mut shapes) = shapes.0.lock() else { return };
    for change in changes.read() {
        let (AssetEvent::Added { id } | AssetEvent::Modified { id }) = change else { continue };
        let Some(mesh) = meshes.get(*id) else { continue };
        let Ok(attributes) = mesh.try_attributes() else { continue };
        let kinds: Vec<_> = attributes.map(|(attribute, _)| attribute.name.trim_start_matches("Vertex_")).collect();
        let from = server.get_path(*id).map_or("made".into(), |path| path.path().display().to_string());
        let faces = mesh.get_index_buffer_bytes().map_or(0, <[u8]>::len);
        shapes.insert(*id, (mesh.get_vertex_buffer_size(), faces, format!("{from}: {}", kinds.join(" "))));
    }
}

/// Every ten seconds: how full the blocks with shapes are, and what is in them.
fn report_shapes(blocks: Res<MeshAllocator>, shapes: Res<Shapes>, mut frames: Local<Option<std::time::Instant>>) {
    if frames.is_some_and(|last| last.elapsed().as_secs() < 10) {
        return;
    }
    *frames = Some(std::time::Instant::now());
    let Ok(shapes) = shapes.0.lock() else { return };
    let mut full: HashMap<_, (usize, usize)> = HashMap::new();
    let mut kinds: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (key, block) in &blocks.key_to_slab {
        let Some((corners, faces, what)) = shapes.get(&key.mesh_id) else { continue };
        let size = match key.class {
            ElementClass::Vertex => *corners,
            ElementClass::Index => *faces,
            _ => 0,
        };
        let of = full.entry(*block).or_default();
        *of = (of.0 + 1, of.1 + size);
        let kind = kinds.entry(what.as_str()).or_default();
        *kind = (kind.0 + usize::from(key.class == ElementClass::Vertex), kind.1 + size);
    }
    let mut all: Vec<_> = blocks
        .slabs
        .iter()
        .map(|(id, block)| (block.element_layout().size(), block.buffer_size(), full.get(id).copied().unwrap_or_default()))
        .collect();
    all.sort_unstable();
    for (corner, size, (count, used)) in all {
        println!("shapes  {:5} KB of {:5} KB used by {count:5} with {corner:3} bytes each", used >> 10, size >> 10);
    }
    let mut kinds: Vec<_> = kinds.into_iter().collect();
    kinds.sort_by_key(|(_, (_, size))| std::cmp::Reverse(*size));
    for (what, (count, size)) in kinds.iter().take(16) {
        println!("shapes  {:5} KB in {count:5} {what}", size >> 10);
    }
}

fn suit_the_card(
    mut commands: Commands,
    adapter: Option<Res<RenderAdapter>>,
    info: Option<Res<RenderAdapterInfo>>,
    waiting: Option<Res<NotChosen>>,
    mut quality: ResMut<Quality>,
) {
    let kind = info.map_or(DeviceType::Other, |info| info.device_type);
    let memory = adapter.and_then(|adapter| own_memory(&adapter));
    if let Some(ours) = ours(kind, memory) {
        // (`--card-memory` has set it already)
        let _ = wgpu::hal::vulkan::OWN_MEMORY.compare_exchange(u64::MAX, ours, Ordering::Relaxed, Ordering::Relaxed);
    }
    let suited = suited(kind, memory);
    commands.insert_resource(Suited(suited));
    if waiting.is_some() {
        commands.remove_resource::<NotChosen>();
        *quality = suited;
        let memory = memory.map_or("an unknown amount".into(), |bytes| format!("{} MB", bytes >> 20));
        info!("The graphics are set to {}: the card has {memory} of its own", suited.name());
    }
}

/// The preset for a card of this kind with so much memory of its own, if that is known. What has none of its own uses
/// the computer's, which is enough but slow.
fn suited(kind: DeviceType, memory: Option<u64>) -> Quality {
    match (kind, memory) {
        (DeviceType::Cpu, _) => Quality::Low,
        (DeviceType::DiscreteGpu, Some(memory)) if memory < LITTLE => Quality::Low,
        (DeviceType::DiscreteGpu, Some(memory)) if memory >= PLENTY => Quality::High,
        _ => Quality::Medium,
    }
}

/// How much of a card's own memory the game may take. What has none of its own shares everything as it is.
fn ours(kind: DeviceType, memory: Option<u64>) -> Option<u64> {
    memory.filter(|_| kind == DeviceType::DiscreteGpu).map(|memory| memory / 4 * 3)
}

/// How much memory the card has of its own, in bytes. None where it does not say.
fn own_memory(adapter: &RenderAdapter) -> Option<u64> {
    // SAFETY: only read from, and only while the adapter is there.
    let card = unsafe { adapter.as_hal::<wgpu::hal::api::Vulkan>() }?;
    // SAFETY: the instance made this handle, and both live as long as the adapter.
    let memory = unsafe {
        card.shared_instance()
            .raw_instance()
            .get_physical_device_memory_properties(card.raw_physical_device())
    };
    memory
        .memory_heaps
        .iter()
        .take(memory.memory_heap_count as usize)
        .filter(|heap| heap.flags.contains(ash::vk::MemoryHeapFlags::DEVICE_LOCAL))
        .map(|heap| heap.size)
        .max()
}

/// Every ten seconds, the largest first.
fn report(
    device: Option<Res<RenderDevice>>,
    time: Res<Time<Real>>,
    images: Res<Assets<Image>>,
    server: Res<AssetServer>,
    mut next: Local<f32>,
) {
    if time.elapsed_secs() < *next {
        return;
    }
    *next = time.elapsed_secs() + 10.0;
    let Some(all) = device.and_then(|device| device.wgpu_device().generate_allocator_report()) else {
        println!("memory: this card does not say");
        return;
    };
    let own = wgpu::hal::vulkan::OWN_MEMORY_CLAIMED.load(Ordering::Relaxed) >> 20;
    println!("memory {:4} MB used of {:4} MB claimed after {:.0} s, {own} MB of it on the card", all.total_allocated_bytes >> 20, all.total_reserved_bytes >> 20, time.elapsed_secs());
    let mut names: BTreeMap<&str, (u32, u64)> = BTreeMap::new();
    for one in &all.allocations {
        // (blocks of the same kind are numbered)
        let name = one.name.split(|c: char| c.is_ascii_digit()).next().unwrap_or_default();
        let (count, size) = names.entry(name).or_default();
        (*count, *size) = (*count + 1, *size + one.size);
    }
    let mut names: Vec<_> = names.into_iter().collect();
    names.sort_by_key(|(_, (_, size))| std::cmp::Reverse(*size));
    for (name, (count, size)) in names.iter().take(24).filter(|(_, (_, size))| size >> 20 > 0) {
        println!("memory   {:4} MB in {count:4} of {name:?}", size >> 20);
    }
    // (from which file, how large, and how it is kept)
    let mut pictures: BTreeMap<String, (u32, u64)> = BTreeMap::new();
    for (id, image) in images.iter() {
        let size = image.texture_descriptor.size;
        let format = image.texture_descriptor.format;
        let Some(block) = format.block_copy_size(None) else { continue };
        let (width, height) = format.block_dimensions();
        let texels = u64::from(size.width.div_ceil(width)) * u64::from(size.height.div_ceil(height)) * u64::from(size.depth_or_array_layers);
        let levels = if image.texture_descriptor.mip_level_count > 1 { 4 } else { 3 };
        let from = server.get_path(id).map_or("made".into(), |path| path.path().display().to_string());
        let what = format!("{}x{}x{} {format:?} {from}", size.width, size.height, size.depth_or_array_layers);
        let (count, all) = pictures.entry(what).or_default();
        (*count, *all) = (*count + 1, *all + texels * u64::from(block) * levels / 3);
    }
    let mut pictures: Vec<_> = pictures.into_iter().collect();
    pictures.sort_by_key(|(_, (_, size))| std::cmp::Reverse(*size));
    println!("memory   {} MB in pictures known to the game", pictures.iter().map(|(_, (_, size))| size).sum::<u64>() >> 20);
    for (what, (count, size)) in pictures.iter().take(24) {
        println!("memory   {:6} KB in {count:4} {what}", size >> 10);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_card_gets_plain_settings_until_somebody_chooses() {
        use DeviceType::{Cpu, DiscreteGpu, IntegratedGpu, Other};
        let gib = |size: u64| Some(size * GIB);
        assert_eq!(suited(DiscreteGpu, gib(1)), Quality::Low);
        assert_eq!(suited(DiscreteGpu, gib(2)), Quality::Low);
        assert_eq!(suited(DiscreteGpu, gib(4)), Quality::Medium);
        assert_eq!(suited(DiscreteGpu, gib(8)), Quality::High);
        assert_eq!(suited(DiscreteGpu, None), Quality::Medium);
        // (it says how much of the computer's memory it may use)
        assert_eq!(suited(IntegratedGpu, gib(16)), Quality::Medium);
        assert_eq!(suited(Other, None), Quality::Medium);
        assert_eq!(suited(Cpu, None), Quality::Low);
    }

    #[test]
    fn windows_and_the_driver_keep_some_of_the_card() {
        use DeviceType::{DiscreteGpu, IntegratedGpu};
        assert_eq!(ours(DiscreteGpu, Some(GIB)), Some(768 << 20));
        assert_eq!(ours(DiscreteGpu, None), None);
        assert_eq!(ours(IntegratedGpu, Some(16 * GIB)), None);
    }
}
