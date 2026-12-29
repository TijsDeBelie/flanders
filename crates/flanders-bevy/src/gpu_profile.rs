//! `--profile-gpu`: once a benchmark run has its samples, print how long each render pass took on the GPU and on the CPU,
//! slowest first. It shows where a slow frame goes (shadows, the opaque pass, post effects) instead of only that it is slow.
//! Timestamp queries need Vulkan or DX12; elsewhere only the CPU times are filled in.

use std::{
    any::TypeId,
    collections::{BTreeMap, HashSet},
    sync::Mutex,
};

use bevy::{
    core_pipeline::core_3d::{AlphaMask3d, Opaque3d},
    diagnostic::DiagnosticsStore,
    pbr::Shadow,
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        diagnostic::RenderDiagnosticsPlugin,
        material_bind_groups::RenderMaterialBindings,
        render_phase::{BinnedPhaseItem, ViewBinnedRenderPhases},
    },
};

pub(crate) struct GpuProfilePlugin;

impl Plugin for GpuProfilePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(RenderDiagnosticsPlugin)
            .add_systems(Last, report);
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.add_systems(Render, count_groups.in_set(RenderSystems::Render));
        }
    }
}

/// The groups in which things were drawn in the last frame. Each is a job of its own for the graphics card, and for the
/// processor that prepares it, however few things there are in it.
static GROUPS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn count_groups(
    solid: Res<ViewBinnedRenderPhases<Opaque3d>>,
    cut: Res<ViewBinnedRenderPhases<AlphaMask3d>>,
    shadows: Res<ViewBinnedRenderPhases<Shadow>>,
    materials: Res<RenderMaterialBindings>,
    mut frame: Local<u32>,
) {
    *frame = frame.wrapping_add(1);
    if !frame.is_multiple_of(30) {
        return;
    }
    fn phase<T: BinnedPhaseItem>(name: &str, views: &ViewBinnedRenderPhases<T>) -> Vec<String> {
        let line = |phase: &bevy::render::render_phase::BinnedRenderPhase<T>| {
            let (many, some, single) = (phase.multidrawable_meshes.len(), phase.batchable_meshes.len(), phase.unbatchable_meshes.len());
            format!("groups {name}: {many} of many meshes, {some} of one mesh, {single} single")
        };
        views.values().map(line).collect()
    }
    let mut lines = phase("solid", &solid);
    lines.extend(phase("cut out", &cut));
    lines.extend(phase("shadow", &shadows));
    let mut kinds: BTreeMap<TypeId, (usize, HashSet<u32>)> = BTreeMap::new();
    for (id, binding) in materials.iter() {
        let kind = kinds.entry(id.type_id()).or_default();
        kind.0 += 1;
        kind.1.insert(binding.group.0);
    }
    let names = [
        (TypeId::of::<StandardMaterial>(), "standard"),
        (TypeId::of::<crate::building_surfaces::BuildingMaterial>(), "building"),
        (TypeId::of::<crate::character_art::MotionMaterial>(), "people far away"),
        (TypeId::of::<crate::forest::TreeMaterial>(), "trees"),
        (TypeId::of::<crate::grass::GrassMaterial>(), "grass"),
        (TypeId::of::<crate::ground_material::GroundMaterial>(), "ground"),
        (TypeId::of::<crate::roads::RoadMaterial>(), "roads"),
        (TypeId::of::<crate::water::WaterMaterial>(), "water"),
        (TypeId::of::<crate::field_art::OverlayMaterial>(), "overlays"),
    ];
    for (kind, (all, groups)) in kinds {
        let name = names.iter().find(|(id, _)| *id == kind).map_or("other", |(_, name)| name);
        lines.push(format!("groups material {name}: {all} materials in {}", groups.len()));
    }
    if let Ok(mut kept) = GROUPS.lock() {
        *kept = lines;
    }
}

fn report(
    benchmark: Option<Res<crate::camera::Benchmark>>,
    store: Res<DiagnosticsStore>,
    mut done: Local<bool>,
) {
    let Some(benchmark) = benchmark else { return };
    if *done || !benchmark.finished() {
        return;
    }
    *done = true;
    let mut rows: Vec<(String, f64)> = store
        .iter()
        .filter_map(|diagnostic| {
            let path = diagnostic.path().to_string();
            (path.starts_with("render")
                && ["elapsed_gpu", "elapsed_cpu", "invocations", "primitives_in"].iter().any(|end| path.ends_with(end)))
            .then(|| diagnostic.average().map(|average| (path, average)))
                .flatten()
        })
        .collect();
    rows.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (path, value) in rows.iter().take(80) {
        println!("profile {path} {value:.3}");
    }
    for line in GROUPS.lock().iter().flat_map(|lines| lines.iter()) {
        println!("{line}");
    }
    if rows.is_empty() {
        println!("profile: no render diagnostics were recorded");
    }
}
