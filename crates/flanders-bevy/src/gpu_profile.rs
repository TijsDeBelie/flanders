//! `--profile-gpu`: once a benchmark run has its samples, print how long each render pass took on the GPU and on the CPU,
//! slowest first. It shows where a slow frame goes (shadows, the opaque pass, post effects) instead of only that it is slow.
//! Timestamp queries need Vulkan or DX12; elsewhere only the CPU times are filled in.

use bevy::{
    diagnostic::DiagnosticsStore, prelude::*, render::diagnostic::RenderDiagnosticsPlugin,
};

pub(crate) struct GpuProfilePlugin;

impl Plugin for GpuProfilePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(RenderDiagnosticsPlugin)
            .add_systems(Last, report);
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
    if rows.is_empty() {
        println!("profile: no render diagnostics were recorded");
    }
}
