//! `--costs`, with `--benchmark`: what each kind of thing in the picture costs, and what there is most of.
//!
//! While the frames are timed the kinds are left out one after the other, each between two stretches with everything
//! there. Two runs of the game differ by more than what most kinds cost, and the computer slows down as it gets warmer;
//! neither matters here. With `--profile-gpu` it also tells how many points and corners the graphics card worked out for
//! each kind in the main pass. Without the option none of this is in the game.

use std::collections::HashMap;

use bevy::{camera::visibility::RenderLayers, diagnostic::DiagnosticsStore, light::NotShadowCaster, prelude::*};

use crate::camera::Benchmark;

/// How many frames a kind is left out for at a time, and how many of those are not counted: the change itself takes a few.
const STRETCH: usize = 40;
const SETTLE: usize = 14;
const ROUNDS: usize = 3;
/// A layer that no camera and no light sees.
const NOWHERE: usize = 30;

/// How many frames the benchmark needs for every kind to have its turns.
pub(crate) const FRAMES: usize = ROUNDS * KINDS.len() * 2 * STRETCH;

const KINDS: [&str; 12] = [
    "buildings", "people far off", "other models", "trees", "grass", "ground", "roads", "water", "overlays", "mist", "sky",
    "shadows",
];
const SHADOWS: usize = KINDS.len() - 1;

pub(crate) struct CostsPlugin;

impl Plugin for CostsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Costs>().add_systems(Update, (time, count, interface).after(crate::camera::sample_benchmark));
        kind::<crate::building_surfaces::BuildingMaterial>(app, 0);
        kind::<crate::character_art::MotionMaterial>(app, 1);
        kind::<StandardMaterial>(app, 2);
        kind::<crate::forest::TreeMaterial>(app, 3);
        kind::<crate::grass::GrassMaterial>(app, 4);
        kind::<crate::ground_material::GroundMaterial>(app, 5);
        kind::<crate::roads::RoadMaterial>(app, 6);
        kind::<crate::water::WaterMaterial>(app, 7);
        kind::<crate::field_art::OverlayMaterial>(app, 8);
        kind::<crate::mist::MistMaterial>(app, 9);
        kind::<crate::sky::SkyMaterial>(app, 10);
        app.add_systems(PostUpdate, |costs: Res<Costs>, mut lights: Query<&mut DirectionalLight>, mut off: Local<bool>| {
            let out = costs.left_out == Some(SHADOWS);
            if out || *off {
                lights.iter_mut().for_each(|mut light| light.shadow_maps_enabled = !out);
            }
            *off = out;
        });
    }
}

#[derive(Resource, Default)]
struct Costs {
    /// The kind that is not drawn now.
    left_out: Option<usize>,
    /// The time of the frames in every stretch, in milliseconds: with everything, without the first kind, with
    /// everything again, and so on.
    stretches: Vec<Vec<f64>>,
    /// What the graphics card worked out in those frames, in millions: points and corners.
    counted: [Vec<Vec<f64>>; 2],
}

/// What is out of the picture for its turn.
#[derive(Component)]
struct Away;

fn kind<M: Material>(app: &mut App, this: usize) {
    app.add_systems(
        PostUpdate,
        move |mut commands: Commands,
              costs: Res<Costs>,
              here: Query<Entity, (With<MeshMaterial3d<M>>, Without<RenderLayers>)>,
              away: Query<Entity, (With<MeshMaterial3d<M>>, With<Away>)>| {
            if costs.left_out == Some(this) {
                here.iter().for_each(|it| {
                    commands.entity(it).insert((Away, RenderLayers::layer(NOWHERE)));
                });
            } else {
                away.iter().for_each(|it| {
                    commands.entity(it).remove::<(Away, RenderLayers)>();
                });
            }
        },
    );
}

/// What the graphics card counts in the main pass.
const COUNTERS: [&str; 2] = ["fragment_shader_invocations", "vertex_shader_invocations"];

fn time(
    benchmark: Option<Res<Benchmark>>,
    time: Res<Time<Real>>,
    store: Option<Res<DiagnosticsStore>>,
    mut costs: ResMut<Costs>,
    mut told: Local<bool>,
) {
    let Some(frame) = benchmark.and_then(|benchmark| benchmark.taken().checked_sub(1)) else { return };
    if frame < FRAMES {
        let stretch = frame / STRETCH;
        costs.left_out = (stretch % 2 == 1).then_some(stretch / 2 % KINDS.len());
        if frame % STRETCH == 0 {
            costs.stretches.push(Vec::new());
            costs.counted.iter_mut().for_each(|counted| counted.push(Vec::new()));
        }
        if frame % STRETCH >= SETTLE
            && let Some(times) = costs.stretches.last_mut()
        {
            times.push(time.delta_secs_f64() * 1000.0);
            for (counted, counter) in costs.counted.iter_mut().zip(COUNTERS) {
                let sum = store.iter().flat_map(|store| store.iter()).filter(|one| {
                    let path = one.path().as_str();
                    path.contains("main_opaque_pass_3d") && path.ends_with(counter)
                });
                let sum: f64 = sum.filter_map(|one| Some(one.measurement()?.value)).sum();
                if let Some(counts) = counted.last_mut() {
                    counts.push(sum / 1e6);
                }
            }
        }
    }
    if frame + 1 >= FRAMES && !*told {
        *told = true;
        costs.left_out = None;
        let counted = costs.counted.each_ref().map(|counted| table(counted));
        for (kind, cost, whole) in table(&costs.stretches) {
            let [points, corners] = counted.each_ref().map(|rows| {
                rows.iter().find(|row| row.0 == kind).map_or((0.0, 0.0), |(_, cost, whole)| (*cost, *whole))
            });
            println!(
                "costs {:<14} {cost:6.2} ms of {whole:.2}, {:6.2} of {:.2} million points, {:5.2} of {:.2} million corners",
                KINDS[kind], points.0, points.1, corners.0, corners.1,
            );
        }
    }
}

/// What each kind costs and how long a whole frame takes beside it, the dearest first.
fn table(stretches: &[Vec<f64>]) -> Vec<(usize, f64, f64)> {
    let middle = |mut times: Vec<f64>| {
        times.sort_by(f64::total_cmp);
        times.get(times.len() / 2).copied().unwrap_or_default()
    };
    let times: Vec<f64> = stretches.iter().map(|times| middle(times.clone())).collect();
    let mut rows: Vec<(usize, f64, f64)> = (0..KINDS.len())
        .map(|kind| {
            // (what comes before and after a stretch without it)
            let turns = (0..ROUNDS).map(|round| (round * KINDS.len() + kind) * 2 + 1).filter(|&turn| turn < times.len());
            let pairs: Vec<(f64, f64)> = turns
                .map(|turn| ((times[turn - 1] + times.get(turn + 1).unwrap_or(&times[turn - 1])) * 0.5, times[turn]))
                .collect();
            let cost = middle(pairs.iter().map(|(whole, without)| whole - without).collect());
            (kind, cost, middle(pairs.iter().map(|(whole, _)| *whole).collect()))
        })
        .collect();
    rows.sort_by(|a, b| b.1.total_cmp(&a.1));
    rows
}

/// Tells once, when the timing begins, which models have the most triangles in the picture.
fn count(
    benchmark: Option<Res<Benchmark>>,
    seen: Query<(Entity, &Mesh3d, &ViewVisibility, Has<NotShadowCaster>)>,
    (parents, names): (Query<&ChildOf>, Query<&Name>),
    meshes: Res<Assets<Mesh>>,
    mut told: Local<bool>,
) {
    if *told || benchmark.is_none_or(|benchmark| benchmark.taken() == 0) {
        return;
    }
    *told = true;
    let mut sums: HashMap<String, (usize, usize)> = HashMap::new();
    for (it, mesh, _, dark) in seen.iter().filter(|(_, _, seen, _)| seen.get()) {
        // (the names of what it is part of, without the numbers that tell one house from the next)
        let line = std::iter::successors(Some(it), |at| parents.get(*at).ok().map(ChildOf::parent));
        let names = line.filter_map(|at| names.get(at).ok()).filter(|name| !name.starts_with("GltfNode"));
        let name: Vec<String> =
            names.take(3).map(|name| name.chars().filter(|sign| !sign.is_ascii_digit()).take(24).collect()).collect();
        let triangles = meshes.get(&mesh.0).and_then(|mesh| mesh.try_indices_option().ok().flatten()).map_or(0, |all| all.len() / 3);
        let shadow = if dark { "" } else { " (with a shadow)" };
        let sum = sums.entry(format!("{}{shadow}", name.join(" of "))).or_default();
        *sum = (sum.0 + 1, sum.1 + triangles);
    }
    let mut sums: Vec<_> = sums.into_iter().collect();
    sums.sort_by_key(|(_, (_, triangles))| std::cmp::Reverse(*triangles));
    for (name, (many, triangles)) in sums.iter().take(20) {
        println!("drawn {triangles:>8} triangles in {many:>5} x {name}");
    }
}

/// Tells once how many parts the interface has, and which of them change so often that all of it is laid out again in
/// every frame (see idle.rs): then every part costs time, hidden or not.
fn interface(
    world: &World,
    roots: Query<Entity, (With<Node>, Without<ChildOf>)>,
    changed: Query<Entity, (With<Node>, crate::idle::LayoutInput)>,
    mut told: Local<bool>,
    mut changes: Local<HashMap<Entity, usize>>,
) {
    let taken = world.get_resource::<Benchmark>().map_or(0, Benchmark::taken);
    if *told || taken == 0 {
        return;
    }
    for part in &changed {
        *changes.entry(part).or_default() += 1;
    }
    if taken < 30 {
        return;
    }
    *told = true;
    let mut lines = Vec::new();
    let (all, shown) = roots.iter().fold((0, 0), |sum, root| {
        let (all, shown) = parts(world, root, true, 0, &mut lines);
        (sum.0 + all, sum.1 + shown)
    });
    println!("interface {all} parts, {shown} not hidden");
    for line in lines {
        println!("interface {line}");
    }
    let mut changes: Vec<_> = changes.iter().collect();
    changes.sort_by_key(|(_, times)| std::cmp::Reverse(**times));
    for (part, times) in changes.into_iter().take(12) {
        // (the first group round it with words in it)
        let line = std::iter::successors(Some(*part), |at| world.get::<ChildOf>(*at).map(ChildOf::parent));
        let words = line.map(|at| words(world, at)).find(|words| !words.is_empty()).unwrap_or_default();
        println!("interface changed {times} times in {taken} frames: {part} by {}", words.join(" | "));
    }
}

/// How many parts there are from here on, and how many of those are not hidden. Big groups get a line of their own, with
/// the first words in them.
fn parts(world: &World, at: Entity, seen: bool, depth: usize, lines: &mut Vec<String>) -> (usize, usize) {
    const BIG: usize = 80;
    let Some(node) = world.get::<Node>(at) else { return (0, 0) };
    let seen = seen && node.display != Display::None;
    let place = lines.len();
    let (mut all, mut shown) = (1, usize::from(seen));
    for &child in world.get::<Children>(at).into_iter().flatten() {
        let below = parts(world, child, seen, depth + 1, lines);
        (all, shown) = (all + below.0, shown + below.1);
    }
    if all >= BIG {
        lines.insert(place, format!("{}{all} parts, {shown} not hidden: {}", "  ".repeat(depth), words(world, at).join(" | ")));
    }
    (all, shown)
}

/// The first words in this part of the interface.
fn words(world: &World, at: Entity) -> Vec<String> {
    let (mut words, mut left) = (Vec::new(), vec![at]);
    while let Some(at) = left.pop().filter(|_| words.len() < 6) {
        words.extend(world.get::<Text>(at).filter(|text| text.len() > 2).map(|text| text.chars().take(24).collect::<String>()));
        left.extend(world.get::<Children>(at).into_iter().flatten().rev());
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_costs_what_the_frames_beside_it_take_longer() {
        // (the computer gets slower all the time, and the third kind costs two milliseconds)
        let stretches: Vec<Vec<f64>> = (0..FRAMES / STRETCH)
            .map(|turn| {
                let without = turn % 2 == 1 && turn / 2 % KINDS.len() == 3;
                vec![10.0 + turn as f64 * 0.01 - if without { 2.0 } else { 0.0 }; STRETCH - SETTLE]
            })
            .collect();
        let rows = table(&stretches);
        assert_eq!(rows.len(), KINDS.len());
        assert!(rows[0].0 == 3 && (rows[0].1 - 2.0).abs() < 0.02, "{rows:?}");
        assert!(rows[1..].iter().all(|row| row.1.abs() < 0.02), "{rows:?}");
    }
}
