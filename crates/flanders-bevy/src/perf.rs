#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! The performance monitor (the browser's `perf.ts`, F3): a panel with the frame-time graph of
//! the last four seconds, the frame rate and its slow frames, what the scene holds (entities,
//! meshes, figures, particles, processions) and a report that can be saved to share. The small
//! counter in the corner (settings.rs) is coloured as in the browser.

use std::collections::VecDeque;

use bevy::prelude::*;

use crate::{figure::Crowd, session::Session, ui_fonts::UiFonts};

const FRAMES: usize = 240;
const BARS: usize = 120;
/// The graph's top: 50 ms.
const GRAPH_MS: f32 = 50.0;
const PANEL: Color = Color::srgba_u8(23, 17, 12, 242);
const EDGE: Color = Color::srgb_u8(107, 85, 54);
const INK: Color = Color::srgb_u8(230, 220, 192);
const DIM: Color = Color::srgb_u8(185, 169, 130);
const GOLD_SOFT: Color = Color::srgb_u8(232, 205, 140);

pub(crate) struct PerfPlugin;

impl Plugin for PerfPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Perf>()
            .add_systems(Startup, spawn)
            .add_systems(Update, (keys, measure, show, buttons).chain());
    }
}

#[derive(Resource, Default)]
pub(crate) struct Perf {
    pub open: bool,
    /// Frame times in ms, the newest last.
    frames: VecDeque<f32>,
    /// Shown when a report was saved (and for how long more).
    saved: Option<(String, f32)>,
}

impl Perf {
    /// The average frame time over the last second, the frame rate and the 1% low.
    fn summary(&self) -> (f32, f32, f32) {
        let recent: Vec<f32> = self.frames.iter().rev().take(60).copied().collect();
        if recent.is_empty() {
            return (0.0, 0.0, 0.0);
        }
        let avg = recent.iter().sum::<f32>() / recent.len() as f32;
        let mut sorted: Vec<f32> = self.frames.iter().copied().collect();
        sorted.sort_by(|a, b| b.total_cmp(a));
        let worst = sorted[(sorted.len() / 100).min(sorted.len() - 1)];
        (avg, 1000.0 / avg.max(1e-3), 1000.0 / worst.max(1e-3))
    }

    fn quantile(&self, q: f32) -> f32 {
        let mut s: Vec<f32> = self.frames.iter().copied().collect();
        if s.is_empty() {
            return 0.0;
        }
        s.sort_by(f32::total_cmp);
        s[((s.len() as f32 * q) as usize).min(s.len() - 1)]
    }
}

/// The colour of the frame-rate counter: green from 55 fps, yellow from 30, else red.
pub(crate) fn fps_colour(fps: f32) -> Color {
    if fps >= 55.0 {
        Color::srgb_u8(159, 217, 138)
    } else if fps >= 30.0 {
        Color::srgb_u8(255, 226, 138)
    } else {
        Color::srgb_u8(255, 154, 138)
    }
}

#[derive(Component)]
struct Panel;
#[derive(Component)]
struct Sub;
#[derive(Component)]
struct Body;
#[derive(Component)]
struct Bar(usize);
#[derive(Component, Clone, Copy)]
enum Button {
    Close,
    Save,
}

fn spawn(mut commands: Commands, fonts: Res<UiFonts>) {
    let line = |ms: f32, colour: Color| {
        (
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                bottom: Val::Percent(ms / GRAPH_MS * 100.0),
                height: Val::Px(1.0),
                ..default()
            },
            BackgroundColor(colour),
        )
    };
    commands
        .spawn((
            Panel,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(14.0),
                top: Val::Px(86.0),
                width: Val::Px(292.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::new(Val::Px(10.0), Val::Px(10.0), Val::Px(8.0), Val::Px(10.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                row_gap: Val::Px(6.0),
                display: Display::None,
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor::all(EDGE),
            GlobalZIndex(9),
            Interaction::None,
        ))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    align_items: AlignItems::Baseline,
                    column_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|head| {
                    head.spawn((
                        Text::new("Performance"),
                        TextFont::from_font_size(15.0).with_font(fonts.display.clone()),
                        TextColor(GOLD_SOFT),
                    ));
                    head.spawn((
                        Sub,
                        Text::new(""),
                        TextFont::from_font_size(12.5),
                        TextColor(DIM),
                        Node {
                            flex_grow: 1.0,
                            ..default()
                        },
                    ));
                    head.spawn((
                        Button::Close,
                        Interaction::None,
                        Node {
                            padding: UiRect::axes(Val::Px(4.0), Val::Px(0.0)),
                            ..default()
                        },
                        children![(
                            Text::new("×"),
                            TextFont::from_font_size(15.0),
                            TextColor(Color::srgb_u8(205, 187, 149)),
                        )],
                    ));
                });
            panel
                .spawn((
                    Node {
                        height: Val::Px(56.0),
                        align_items: AlignItems::FlexEnd,
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.33)),
                    BorderColor::all(Color::srgb_u8(58, 47, 32)),
                ))
                .with_children(|graph| {
                    graph.spawn(line(16.7, Color::srgba_u8(127, 192, 98, 136)));
                    graph.spawn(line(33.3, Color::srgba_u8(217, 181, 106, 136)));
                    for k in 0..BARS {
                        graph.spawn((
                            Bar(k),
                            Node {
                                flex_grow: 1.0,
                                height: Val::Percent(0.0),
                                ..default()
                            },
                            BackgroundColor(Color::srgb_u8(255, 233, 168)),
                        ));
                    }
                });
            panel.spawn((
                Body,
                Text::new(""),
                TextFont::from_font_size(12.5),
                TextColor(INK),
            ));
            panel
                .spawn(Node {
                    column_gap: Val::Px(6.0),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        Button::Save,
                        Interaction::None,
                        Node {
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            border_radius: BorderRadius::all(Val::Px(3.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgb_u8(58, 45, 30)),
                        BorderColor::all(EDGE),
                        children![(
                            Text::new("Save report"),
                            TextFont::from_font_size(12.5),
                            TextColor(INK),
                        )],
                    ));
                });
        });
}

fn keys(
    keys: Res<crate::key_bindings::StrategyKeys>,
    session: Option<NonSend<Session>>,
    mut perf: ResMut<Perf>,
) {
    // (in a battle F3 picks a company: battle_controls.rs)
    let fighting = session.is_some_and(|s| s.world().battle_active());
    if keys.just_pressed(KeyCode::F3) && !fighting {
        perf.open = !perf.open;
    }
}

fn measure(time: Res<Time<Real>>, mut perf: ResMut<Perf>) {
    let ms = time.delta_secs() * 1000.0;
    if ms <= 0.0 {
        return;
    }
    perf.frames.push_back(ms);
    while perf.frames.len() > FRAMES {
        perf.frames.pop_front();
    }
    if let Some((_, left)) = &mut perf.saved {
        *left -= time.delta_secs();
        if *left <= 0.0 {
            perf.saved = None;
        }
    }
}

/// What the scene holds, for the panel and the report.
struct Counts {
    entities: usize,
    meshes: usize,
    materials: usize,
    images: usize,
    figures: usize,
    buildings: usize,
    tick: u64,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn show(
    perf: Res<Perf>,
    entities: Query<Entity>,
    meshes: Res<Assets<Mesh>>,
    materials: Res<Assets<StandardMaterial>>,
    images: Res<Assets<Image>>,
    crowd: Res<Crowd>,
    session: Option<NonSend<Session>>,
    mut panel: Single<&mut Node, (With<Panel>, Without<Bar>)>,
    mut texts: Query<(&mut Text, Has<Sub>), Or<(With<Sub>, With<Body>)>>,
    mut bars: Query<(&Bar, &mut Node, &mut BackgroundColor), Without<Panel>>,
) {
    let display = if perf.open {
        Display::Flex
    } else {
        Display::None
    };
    if panel.display != display {
        panel.display = display;
    }
    if !perf.open {
        return;
    }
    let (avg, fps, low) = perf.summary();
    let counts = Counts {
        entities: entities.iter().count(),
        meshes: meshes.len(),
        materials: materials.len(),
        images: images.len(),
        figures: crowd.people.len(),
        buildings: session
            .as_ref()
            .map_or(0, |s| s.world().building_count() as usize),
        tick: session.as_ref().map_or(0, |s| s.world().tick()),
    };
    for (mut text, sub) in &mut texts {
        let words = if sub {
            format!("{fps:.0} fps · {avg:.1} ms · 1% low {low:.0}")
        } else {
            let mut s = format!(
                "Frame time  median {:.1} ms · 95% {:.1} ms · 99% {:.1} ms\nSlow frames  {:.0}% over 16.7 ms · {:.0}% over 33.3 ms\nEntities  {}\nMeshes / materials / images  {} / {} / {}\nFigures drawn  {}\nBuildings  {}   ·   tick {}",
                perf.quantile(0.5),
                perf.quantile(0.95),
                perf.quantile(0.99),
                share(&perf.frames, 16.7) * 100.0,
                share(&perf.frames, 33.3) * 100.0,
                counts.entities,
                counts.meshes,
                counts.materials,
                counts.images,
                counts.figures,
                counts.buildings,
                counts.tick,
            );
            if let Some((note, _)) = &perf.saved {
                s.push('\n');
                s.push_str(note);
            }
            s
        };
        if text.0 != words {
            text.0 = words;
        }
    }
    let start = perf.frames.len().saturating_sub(BARS);
    for (bar, mut node, mut colour) in &mut bars {
        let ms = perf.frames.get(start + bar.0).copied().unwrap_or(0.0);
        let height = Val::Percent((ms / GRAPH_MS).min(1.0) * 100.0);
        if node.height != height {
            node.height = height;
        }
        let c = if ms > 33.3 {
            Color::srgb_u8(255, 154, 138)
        } else if ms > 16.7 {
            Color::srgb_u8(255, 226, 138)
        } else {
            Color::srgb_u8(255, 233, 168)
        };
        colour.set_if_neq(BackgroundColor(c));
    }
}

fn share(frames: &VecDeque<f32>, over: f32) -> f32 {
    if frames.is_empty() {
        0.0
    } else {
        frames.iter().filter(|&&f| f > over).count() as f32 / frames.len() as f32
    }
}

/// A small, anonymous summary of how the game runs here, to paste into a bug report: no player
/// or village names.
pub(crate) fn report(perf: &Perf, graphics: &str) -> String {
    let (avg, fps, low) = perf.summary();
    let n = perf.frames.len();
    serde_json::json!({
        "format": "flanders-perf-1",
        "native": true,
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "cores": std::thread::available_parallelism().map_or(0, |n| n.get()),
        "graphics": graphics,
        "frames": {
            "count": n,
            "avgMs": (avg * 10.0).round() / 10.0,
            "fps": (fps * 10.0).round() / 10.0,
            "low1": low.round(),
            "p50": perf.quantile(0.5),
            "p95": perf.quantile(0.95),
            "p99": perf.quantile(0.99),
            "over16": share(&perf.frames, 16.7),
            "over33": share(&perf.frames, 33.3),
        },
    })
    .to_string()
}

fn buttons(
    mut perf: ResMut<Perf>,
    quality: Option<Res<crate::graphics::Quality>>,
    pressed: Query<(&Interaction, &Button), Changed<Interaction>>,
) {
    for (interaction, button) in &pressed {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match button {
            Button::Close => perf.open = false,
            Button::Save => {
                let quality = quality.as_ref().map_or("unknown", |q| q.name());
                let text = report(&perf, quality);
                let path = crate::storage::default_campaign_path()
                    .and_then(|p| p.parent().map(|d| d.join("flanders-performance.json")));
                let note = match path {
                    Some(path) => match std::fs::create_dir_all(path.parent().unwrap_or(&path))
                        .and_then(|()| std::fs::write(&path, text))
                    {
                        Ok(()) => format!("Saved to {}", path.display()),
                        Err(error) => format!("Could not save the report: {error}"),
                    },
                    None => "No folder to save the report in.".into(),
                };
                perf.saved = Some((note, 8.0));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_and_report() {
        let mut perf = Perf::default();
        for k in 0..200 {
            perf.frames.push_back(if k % 50 == 0 { 40.0 } else { 16.0 });
        }
        let (avg, fps, low) = perf.summary();
        assert!(avg > 16.0 && avg < 17.0 && fps > 58.0);
        assert!(
            (low - 25.0).abs() < 0.1,
            "1% low from the slowest frames: {low}"
        );
        assert_eq!(perf.quantile(0.5), 16.0);
        let r = report(&perf, "High");
        assert!(r.contains("flanders-perf-1") && r.contains("\"graphics\":\"High\""));
        assert_eq!(fps_colour(60.0), Color::srgb_u8(159, 217, 138));
    }
}
