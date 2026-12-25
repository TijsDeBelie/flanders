#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! The ground tools (web/src/painttool.ts and leveltool.ts): painting the ground with a brush or
//! by the area, planting trees and levelling, with the bar at the bottom of the screen where the
//! ground, the size and the height are chosen. The height also serves raised and lowered ground.

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    ui::{FocusPolicy, RelativeCursorPosition},
};
use game_core::{FLAT_MAX_H, FLAT_MIN_H};

use crate::{
    construction::{ConstructionMenu, CoversWorld},
    paint_map, session::Session, ui_fonts::UiFonts};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BrushKind {
    /// A ground kind (paint_map.rs), 0 to wipe the paint away.
    Paint(u8),
    Plant,
    /// The height in half units (None: that of the land round the patch).
    Level { height: Option<i32> },
}

/// A ground tool with its settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Brush {
    pub(crate) kind: BrushKind,
    pub(crate) radius: i32,
    /// Paints the rectangle that is dragged out, in place of discs along the drag.
    pub(crate) area: bool,
}

pub(crate) const PAINT: usize = 0;
pub(crate) const PLANT: usize = 1;
pub(crate) const LEVEL: usize = 2;
const SIZES: [&[i32]; 3] = [
    &[1, 2, 3, 5, 8, 12, 16],
    &[2, 4, 6, 8],
    &[4, 6, 8, 10, 12, 14],
];

impl Brush {
    /// The tools as they are first taken in hand.
    pub(crate) const TOOLS: [Self; 3] = [
        Self { kind: BrushKind::Paint(3), radius: 3, area: false },
        Self { kind: BrushKind::Plant, radius: 4, area: false },
        Self { kind: BrushKind::Level { height: None }, radius: 8, area: false },
    ];

    pub(crate) fn tool(self) -> usize {
        match self.kind {
            BrushKind::Paint(_) => PAINT,
            BrushKind::Plant => PLANT,
            BrushKind::Level { .. } => LEVEL,
        }
    }

    pub(crate) fn sizes(self) -> &'static [i32] {
        SIZES[self.tool()]
    }

    /// The next size, after the largest the smallest (R).
    pub(crate) fn next_size(&mut self) {
        let sizes = self.sizes();
        self.radius = sizes.iter().copied().find(|&size| size > self.radius).unwrap_or(sizes[0]);
    }

    /// One size smaller or larger, as far as they go.
    pub(crate) fn resize(&mut self, larger: bool) {
        let mut sizes = self.sizes().iter().copied();
        let next = if larger {
            sizes.find(|&size| size > self.radius)
        } else {
            sizes.rev().find(|&size| size < self.radius)
        };
        self.radius = next.unwrap_or(self.radius);
    }

    /// How far apart a drag lays its discs: near enough for paint without gaps, further for trees.
    pub(crate) fn spacing(self) -> f32 {
        let share = if self.kind == BrushKind::Plant { 1.6 } else { 0.75 };
        (self.radius as f32 * share).max(0.8)
    }

    pub(crate) fn name(self) -> &'static str {
        match self.kind {
            BrushKind::Paint(0) => "Wipe paint",
            BrushKind::Paint(kind) => paint_map::GROUNDS[usize::from(kind) - 1].0,
            BrushKind::Plant => "Plant trees",
            BrushKind::Level { .. } => "Level ground",
        }
    }
}

/// The lowest and the highest height that can be chosen, in half units.
const HEIGHTS: (i32, i32) = (FLAT_MIN_H as i32 * 2, FLAT_MAX_H as i32 * 2);

/// A chosen height as the core takes it (-1: Auto).
pub(crate) fn in_units(height: Option<i32>) -> f32 {
    height.map_or(-1.0, |height| height as f32 * 0.5)
}

/// The nearest height that can be chosen.
pub(crate) fn in_halves(units: f32) -> i32 {
    ((units * 2.0).round() as i32).clamp(HEIGHTS.0, HEIGHTS.1)
}

/// `height` a half unit up or down; from Auto it starts at the ground's own height.
pub(crate) fn stepped(height: Option<i32>, by: i32, ground: f32) -> i32 {
    height.map_or_else(|| in_halves(ground), |height| (height + by).clamp(HEIGHTS.0, HEIGHTS.1))
}

/// The places where a drag from `last` to `to` lays its next discs, `spacing` apart.
pub(crate) fn dabs(last: Vec2, to: Vec2, spacing: f32) -> impl Iterator<Item = Vec2> {
    let count = (last.distance(to) / spacing).floor() as usize;
    let step = (to - last).normalize_or_zero() * spacing;
    // (a drag across the whole window from very high up is still a stroke of paint, not a hang)
    (1..=count.min(400)).map(move |n| last + step * n as f32)
}

/// A stroke of a ground tool while the button is held.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stroke {
    pub(crate) brush: Brush,
    pub(crate) start: Vec2,
    /// Where the last disc went (or the pointer is, for an area).
    pub(crate) last: Vec2,
    /// Across the screen, on the ground.
    pub(crate) across: Vec2,
    pub(crate) cell: Option<IVec2>,
    pub(crate) changed: bool,
    pub(crate) planted: i32,
    /// Why some of it could not be done.
    pub(crate) refused: Option<i32>,
}

impl Stroke {
    pub(crate) fn new(brush: Brush, at: Vec2, across: Vec2) -> Self {
        Self {
            brush,
            start: at,
            last: at,
            across,
            cell: None,
            changed: false,
            planted: 0,
            refused: None,
        }
    }
}

/// A rectangle of ground as the core takes it: its middle, its half sides and its turn in degrees.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Area {
    pub(crate) middle: IVec2,
    pub(crate) half: IVec2,
    pub(crate) turn: i32,
}

/// The longest half side that the core paints in one go (paint.rs `PAINT_MAX_HALF`).
pub(crate) const LONGEST: i32 = 60;

impl Area {
    /// The rectangle with corners `a` and `b`, square to a view that looks across `across`.
    pub(crate) fn between(a: Vec2, b: Vec2, across: Vec2) -> Self {
        let turn = (across.y.atan2(across.x).to_degrees() / 5.0).round() as i32 * 5;
        let turn = turn.rem_euclid(360);
        let side = Vec2::from_angle((turn as f32).to_radians());
        let away = b - a;
        let half = Vec2::new(away.dot(side), away.dot(side.perp())).abs() * 0.5;
        Self {
            middle: ((a + b) * 0.5 + 0.5).floor().as_ivec2(),
            half: half.round().as_ivec2().min(IVec2::splat(LONGEST)),
            turn,
        }
    }

    pub(crate) fn is_wide_enough(self) -> bool {
        self.half.min_element() >= 1
    }

    /// Its edge in short pieces, so a line along it can follow the ground.
    pub(crate) fn outline(self) -> Vec<Vec2> {
        let side = Vec2::from_angle((self.turn as f32).to_radians());
        let half = self.half.as_vec2();
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(x, y)| self.middle.as_vec2() + side * half.x * x + side.perp() * half.y * y);
        let mut edge = Vec::new();
        for (n, &from) in corners.iter().enumerate() {
            let to = corners[(n + 1) % 4];
            let pieces = (from.distance(to) / 2.0).ceil().max(1.0) as usize;
            edge.extend((0..pieces).map(|k| from.lerp(to, k as f32 / pieces as f32)));
        }
        edge.push(corners[0]);
        edge
    }
}

/// What the tool in hand shows on the ground under the pointer.
#[derive(Clone, PartialEq, Debug, Default)]
pub(crate) struct BrushView {
    /// A ring this wide in this colour.
    pub(crate) ring: Option<(f32, [f32; 4])>,
    /// An area being dragged out, and whether it can be painted.
    pub(crate) area: Option<(Area, bool)>,
    /// The height that the patch would get, and the colour of what has to be done for it.
    pub(crate) level: Option<(f32, [f32; 4])>,
    pub(crate) words: String,
}

/// Earth is added (blue), cut away (orange), or the ground has about that height already.
pub(crate) const ADDED: [f32; 4] = [0.114, 0.451, 1.0, 0.34];
pub(crate) const CUT: [f32; 4] = [1.0, 0.397, 0.051, 0.34];
pub(crate) const EVEN: [f32; 4] = [0.686, 0.686, 0.686, 0.34];

/// The height of the ground under the pointer, and the one a patch there would get.
#[derive(Resource, Default, PartialEq, Clone, Copy)]
pub(crate) struct GroundUnder {
    pub(crate) here: Option<f32>,
    pub(crate) patch: Option<f32>,
}

pub struct GroundToolsPlugin;

impl Plugin for GroundToolsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GroundUnder>()
            .add_systems(Startup, layout)
            .add_systems(Update, (press, slide, show).chain());
    }
}

/// What the bar lies in: the bottom of the window between the map and the ledger.
#[derive(Component)]
struct Dock;

#[derive(Component)]
struct Bar;

/// The parts of the bar; each tool shows its own.
#[derive(Component, Clone, Copy, PartialEq)]
enum Part {
    Grounds,
    Sizes(usize),
    Height,
}

#[derive(Component, Clone, Copy, PartialEq)]
enum Knob {
    Ground(u8),
    Area(bool),
    Size(i32),
    Step(i32),
    Auto,
}

#[derive(Component)]
struct Slider;

#[derive(Component)]
struct SliderFill;

#[derive(Component)]
struct SliderGrip;

#[derive(Component, Clone, Copy, PartialEq)]
enum Words {
    Height,
    Auto,
    Under,
}

const WOOD: Color = Color::srgba_u8(30, 23, 16, 235);
const EDGE: Color = Color::srgb_u8(109, 90, 56);
const KNOB: Color = Color::srgb_u8(42, 32, 20);
const KNOB_POINTED: Color = Color::srgb_u8(60, 46, 28);
const CHOSEN: Color = Color::srgb_u8(122, 90, 34);
const CHOSEN_EDGE: Color = Color::srgb_u8(255, 224, 138);
const LETTERS: Color = Color::srgb_u8(241, 228, 195);
const FAINT: Color = Color::srgb_u8(190, 174, 140);

fn layout(mut commands: Commands, fonts: Res<UiFonts>, mut images: ResMut<Assets<Image>>) {
    let words = |text: &str, size: f32, colour: Color| {
        (
            Text::new(text),
            TextFont::from_font_size(size).with_font(fonts.roman.clone()),
            TextColor(colour),
        )
    };
    let knob = |knob: Knob, wide: f32| {
        (
            knob,
            CoversWorld,
            Interaction::None,
            FocusPolicy::Block,
            crate::audio::ClickSound,
            BackgroundColor(KNOB),
            BorderColor::all(EDGE),
            Node {
                min_width: Val::Px(wide),
                padding: UiRect::axes(Val::Px(6.0), Val::Px(4.0)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(3.0),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(5.0)),
                ..default()
            },
        )
    };
    let row = |gap: f32| Node {
        column_gap: Val::Px(gap),
        align_items: AlignItems::Center,
        ..default()
    };
    let column = || Node {
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::Center,
        row_gap: Val::Px(6.0),
        ..default()
    };
    let swatches: Vec<_> = (0..=8).map(|kind| images.add(swatch(kind))).collect();
    commands
        .spawn((
            Dock,
            GlobalZIndex(6),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(230.0),
                right: Val::Px(14.0),
                bottom: Val::Px(14.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::End,
                ..default()
            },
        ))
        .with_children(|dock| {
            dock.spawn((
                Bar,
                CoversWorld,
                Interaction::None,
                FocusPolicy::Block,
                BackgroundColor(WOOD),
                BorderColor::all(EDGE),
                Node {
                    display: Display::None,
                    column_gap: Val::Px(14.0),
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    ..default()
                },
            ))
            .with_children(|bar| {
                // The grounds, in two rows with the way back to the natural ground last.
                bar.spawn((
                    Part::Grounds,
                    Node {
                        width: Val::Px(400.0),
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(4.0),
                        row_gap: Val::Px(4.0),
                        ..default()
                    },
                ))
                .with_children(|grounds| {
                    for kind in [1, 2, 3, 4, 5, 6, 7, 8, 0] {
                        let name = match kind {
                            0 => "Wipe",
                            kind => paint_map::GROUNDS[usize::from(kind) - 1].0,
                        };
                        grounds.spawn(knob(Knob::Ground(kind), 76.0)).with_children(|knob| {
                            knob.spawn((
                                ImageNode::new(swatches[usize::from(kind)].clone()),
                                Node {
                                    width: Val::Px(48.0),
                                    height: Val::Px(20.0),
                                    ..default()
                                },
                            ));
                            knob.spawn(words(name, 11.0, LETTERS));
                        });
                    }
                });
                bar.spawn(column()).with_children(|side| {
                    side.spawn((Part::Grounds, row(4.0))).with_children(|modes| {
                        for (area, name) in [(false, "Brush"), (true, "Area")] {
                            modes
                                .spawn(knob(Knob::Area(area), 64.0))
                                .with_child(words(name, 13.0, LETTERS));
                        }
                    });
                    for (tool, sizes) in SIZES.iter().enumerate() {
                        side.spawn((Part::Sizes(tool), column())).with_children(|part| {
                            part.spawn(words("Size", 12.0, FAINT));
                            part.spawn(row(3.0)).with_children(|row| {
                                for &size in *sizes {
                                    row.spawn(knob(Knob::Size(size), 28.0))
                                        .with_child(words(&size.to_string(), 13.0, LETTERS));
                                }
                            });
                        });
                    }
                });
                bar.spawn((Part::Height, column())).with_children(|part| {
                    part.spawn(row(8.0)).with_children(|row| {
                        row.spawn(words("Target height", 12.0, FAINT));
                        row.spawn((Words::Height, words("", 14.0, CHOSEN_EDGE)));
                    });
                    part.spawn(row(6.0)).with_children(|row| {
                        row.spawn(knob(Knob::Step(-1), 26.0)).with_child(words("-", 14.0, LETTERS));
                        row.spawn((
                            Slider,
                            CoversWorld,
                            Interaction::None,
                            FocusPolicy::Block,
                            RelativeCursorPosition::default(),
                            Node {
                                width: Val::Px(170.0),
                                height: Val::Px(24.0),
                                align_items: AlignItems::Center,
                                ..default()
                            },
                        ))
                        .with_children(|slider| {
                            slider
                                .spawn((
                                    BackgroundColor(Color::srgb_u8(16, 12, 8)),
                                    BorderColor::all(EDGE),
                                    Node {
                                        width: Val::Percent(100.0),
                                        height: Val::Px(8.0),
                                        border: UiRect::all(Val::Px(1.0)),
                                        border_radius: BorderRadius::all(Val::Px(4.0)),
                                        ..default()
                                    },
                                ))
                                .with_child((
                                    SliderFill,
                                    BackgroundColor(CHOSEN),
                                    Node {
                                        height: Val::Percent(100.0),
                                        border_radius: BorderRadius::all(Val::Px(4.0)),
                                        ..default()
                                    },
                                ));
                            slider.spawn((
                                SliderGrip,
                                BackgroundColor(CHOSEN_EDGE),
                                BorderColor::all(KNOB),
                                Node {
                                    position_type: PositionType::Absolute,
                                    top: Val::Px(3.0),
                                    width: Val::Px(10.0),
                                    height: Val::Px(18.0),
                                    margin: UiRect::left(Val::Px(-5.0)),
                                    border: UiRect::all(Val::Px(1.0)),
                                    border_radius: BorderRadius::all(Val::Px(3.0)),
                                    ..default()
                                },
                            ));
                        });
                        row.spawn(knob(Knob::Step(1), 26.0)).with_child(words("+", 14.0, LETTERS));
                        row.spawn(knob(Knob::Auto, 48.0))
                            .with_child((Words::Auto, words("Auto", 13.0, LETTERS)));
                    });
                    part.spawn((Words::Under, words("", 12.0, FAINT)));
                });
            });
        });
}

/// A small picture of a ground kind for its button; 0 is the wipe.
fn swatch(kind: u8) -> Image {
    const WIDE: u32 = 96;
    const HIGH: u32 = 40;
    let hash = |x: u32, y: u32, salt: u32| {
        let n = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263) ^ salt.wrapping_mul(69_069);
        let n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
        ((n ^ (n >> 16)) & 0xffff) as f32 / 65_535.0
    };
    let base = paint_map::colour(kind).map_or(Vec3::ZERO, |colour| {
        let colour = colour.to_srgba();
        Vec3::new(colour.red, colour.green, colour.blue)
    });
    let mut data = Vec::with_capacity((WIDE * HIGH * 4) as usize);
    for y in 0..HIGH {
        for x in 0..WIDE {
            let coarse = hash(x / 5, y / 5, 1);
            let fine = hash(x, y, 2);
            let blades = hash(x / 2, (y + x * 3) / 9, 3);
            let grass = base * (0.72 + 0.42 * blades + 0.12 * (coarse - 0.5));
            let mut colour = match kind {
                // the natural ground shows through the stripes of the wipe
                0 => {
                    let stripe = (x + y) / 8 % 2 == 0;
                    let green = Vec3::new(0.40, 0.47, 0.27) * (0.8 + 0.35 * blades);
                    if stripe { Vec3::splat(0.86) } else { green }
                }
                1 | 2 | 6 => grass,
                // pebbles: the nearest of the points scattered one to a cell
                4 => {
                    let (cx, cy) = (x / 6, y / 6);
                    let mut nearest = (f32::MAX, 0.0);
                    for (i, j) in (0..3).flat_map(|i| (0..3).map(move |j| (i, j))) {
                        let (px, py) = (cx + i, cy + j);
                        let point = Vec2::new(
                            (px as f32 - 1.0 + hash(px, py, 4)) * 6.0,
                            (py as f32 - 1.0 + hash(px, py, 5)) * 6.0,
                        );
                        let away = point.distance(Vec2::new(x as f32, y as f32));
                        if away < nearest.0 {
                            nearest = (away, hash(px, py, 6));
                        }
                    }
                    let round = 1.0 - (nearest.0 / 4.6).min(1.0).powi(2);
                    base * (0.45 + 0.5 * round + 0.28 * (nearest.1 - 0.3))
                }
                5 => {
                    let ripple = ((y as f32 + (x as f32 * 0.09).sin() * 3.0) * 0.75).sin();
                    base * (0.95 + 0.05 * ripple + 0.08 * (fine - 0.5))
                }
                7 => {
                    let leaf = hash(x / 3, y / 2, 7);
                    let fallen = Vec3::new(0.52, 0.33, 0.15) * (0.7 + 0.5 * coarse);
                    if leaf > 0.7 { fallen } else { base * (0.65 + 0.6 * leaf) }
                }
                8 => {
                    let wet = ((x as f32 * 0.11).sin() + (y as f32 * 0.21 + coarse).cos()) * 0.5;
                    base * (0.85 + 0.2 * fine) + Vec3::splat(0.14) * wet.max(0.0).powi(2)
                }
                _ => base * (0.86 + 0.16 * coarse + 0.12 * (fine - 0.5)),
            };
            // flowers
            if matches!(kind, 2 | 6) {
                let (cx, cy) = (x / 8, y / 8);
                let middle = Vec2::new(
                    cx as f32 * 8.0 + 2.0 + hash(cx, cy, 8) * 4.0,
                    cy as f32 * 8.0 + 2.0 + hash(cx, cy, 9) * 4.0,
                );
                let share = if kind == 6 { 0.7 } else { 0.12 };
                let blooms = hash(cx, cy, 10) < share;
                if blooms && middle.distance(Vec2::new(x as f32, y as f32)) < 1.9 {
                    colour = match (hash(cx, cy, 11) * 3.0) as u8 {
                        0 => Vec3::new(0.97, 0.95, 0.88),
                        1 => Vec3::new(0.98, 0.82, 0.25),
                        _ => Vec3::new(0.92, 0.50, 0.64),
                    };
                }
            }
            let rounded = {
                let x = (x.min(WIDE - 1 - x)) as f32;
                let y = (y.min(HIGH - 1 - y)) as f32;
                let corner = Vec2::new((6.0 - x).max(0.0), (6.0 - y).max(0.0)).length();
                (6.5 - corner).clamp(0.0, 1.0)
            };
            data.extend(colour.to_array().map(|part| (part.clamp(0.0, 1.0) * 255.0) as u8));
            data.push((rounded * 255.0) as u8);
        }
    }
    Image::new(
        Extent3d { width: WIDE, height: HIGH, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

fn press(
    knobs: Query<(&Interaction, &Knob), Changed<Interaction>>,
    session: Option<NonSendMut<Session>>,
) {
    let Some(mut session) = session else { return };
    for (_, knob) in knobs.iter().filter(|(interaction, _)| **interaction == Interaction::Pressed) {
        match (*knob, session.brush()) {
            (Knob::Ground(kind), Some(brush)) => {
                session.set_brush(Brush { kind: BrushKind::Paint(kind), ..brush });
            }
            (Knob::Area(area), Some(brush)) => session.set_brush(Brush { area, ..brush }),
            (Knob::Size(radius), Some(brush)) => session.set_brush(Brush { radius, ..brush }),
            (Knob::Step(by), _) => session.step_height(by),
            (Knob::Auto, _) => session.set_height(None),
            _ => {}
        }
    }
}

/// The slider follows the pointer while it is held.
fn slide(
    slider: Single<(&Interaction, &RelativeCursorPosition), With<Slider>>,
    session: Option<NonSendMut<Session>>,
) {
    let (Interaction::Pressed, pointer) = *slider else { return };
    if let Some(mut session) = session
        && let Some(at) = pointer.normalized
    {
        let share = (at.x + 0.5).clamp(0.0, 1.0);
        let (low, high) = HEIGHTS;
        session.set_height(Some(low + (share * (high - low) as f32).round() as i32));
    }
}

/// Shows the parts that the tool in hand uses, with what is chosen marked.
#[allow(clippy::type_complexity)]
fn show(
    session: Option<NonSend<Session>>,
    menu: Res<ConstructionMenu>,
    under: Res<GroundUnder>,
    mut dock: Single<&mut Node, (With<Dock>, Without<Bar>, Without<Part>)>,
    mut bar: Single<&mut Node, (With<Bar>, Without<Part>)>,
    mut parts: Query<(&Part, &mut Node), Without<Bar>>,
    mut knobs: Query<(&Knob, &Interaction, &mut BackgroundColor, &mut BorderColor)>,
    mut words: Query<(&Words, &mut Text)>,
    mut fill: Single<&mut Node, (With<SliderFill>, Without<Part>, Without<Bar>, Without<Dock>)>,
    mut grip: Single<
        &mut Node,
        (With<SliderGrip>, Without<SliderFill>, Without<Part>, Without<Bar>, Without<Dock>),
    >,
) {
    let brush = session.as_ref().and_then(|session| session.brush());
    let height = session.as_ref().and_then(|session| session.height_in_hand());
    let shown = brush.is_some() || height.is_some();
    set_display(&mut bar, shown);
    let Some(session) = session.filter(|_| shown) else { return };
    let right = Val::Px(if menu.shows_ledger() {
        crate::construction::LEDGER_EDGE + 14.0
    } else {
        14.0
    });
    // Above the shapes of the pen while an earthwork is in hand.
    let bottom = Val::Px(if brush.is_some() { 14.0 } else { 66.0 });
    if dock.right != right || dock.bottom != bottom {
        (dock.right, dock.bottom) = (right, bottom);
    }
    for (part, mut node) in &mut parts {
        let on = match *part {
            Part::Grounds => brush.is_some_and(|brush| brush.tool() == PAINT),
            Part::Sizes(tool) => brush.is_some_and(|brush| brush.tool() == tool),
            Part::Height => height.is_some(),
        };
        set_display(&mut node, on);
    }
    for (knob, interaction, mut background, mut border) in &mut knobs {
        let on = match (*knob, brush) {
            (Knob::Ground(kind), Some(brush)) => brush.kind == BrushKind::Paint(kind),
            (Knob::Area(area), Some(brush)) => brush.area == area,
            (Knob::Size(size), Some(brush)) => brush.radius == size && !brush.area,
            (Knob::Auto, _) => height == Some(None),
            _ => false,
        };
        let colour = match interaction {
            _ if on => CHOSEN,
            Interaction::None => KNOB,
            _ => KNOB_POINTED,
        };
        background.set_if_neq(BackgroundColor(colour));
        border.set_if_neq(BorderColor::all(if on { CHOSEN_EDGE } else { EDGE }));
    }
    let Some(height) = height else { return };
    let raised = session.placing().map(|(kind, _)| kind == crate::placement::RAISE);
    for (word, mut text) in &mut words {
        let now = match word {
            Words::Height => match (height, raised) {
                (Some(height), _) => format!("{:.1}", in_units(Some(height))),
                (None, Some(true)) => "2.2 above the ground".into(),
                (None, Some(false)) => "2.2 below the ground".into(),
                (None, None) => "as the land round it".into(),
            },
            Words::Auto => continue,
            Words::Under => match (under.here, under.patch) {
                (Some(here), Some(patch)) => format!("Ground here {here:.1}, patch to {patch:.1}"),
                (Some(here), None) => format!("Ground here {here:.1}"),
                _ => "Page Up and Page Down change it, Home is Auto".into(),
            },
        };
        if text.0 != now {
            text.0 = now;
        }
    }
    let (low, high) = HEIGHTS;
    let at = height.or(under.here.map(in_halves)).unwrap_or(low);
    let share = Val::Percent((at - low) as f32 / (high - low) as f32 * 100.0);
    if fill.width != share {
        fill.width = share;
        grip.left = share;
    }
}

fn set_display(node: &mut Mut<Node>, on: bool) {
    let display = if on { Display::Flex } else { Display::None };
    if node.display != display {
        node.display = display;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_step_through_the_list_of_each_tool() {
        let [mut paint, mut plant, mut level] = Brush::TOOLS;
        paint.next_size();
        assert_eq!(paint.radius, 5);
        paint.resize(false);
        paint.resize(false);
        assert_eq!(paint.radius, 2);
        for _ in 0..9 {
            plant.resize(true);
        }
        assert_eq!(plant.radius, game_core::PLANT_BRUSH_MAX);
        plant.next_size();
        assert_eq!(plant.radius, 2);
        for _ in 0..9 {
            level.resize(false);
        }
        assert!(level.radius >= game_core::FLAT_MIN_R);
        assert_eq!(SIZES[LEVEL].last(), Some(&game_core::FLAT_MAX_R));
        for (tool, brush) in Brush::TOOLS.iter().enumerate() {
            assert_eq!(brush.tool(), tool);
            assert!(brush.sizes().contains(&brush.radius));
        }
    }

    #[test]
    fn heights_go_by_half_units_and_start_at_the_ground() {
        assert_eq!(in_units(None), -1.0);
        assert_eq!(in_units(Some(7)), 3.5);
        assert_eq!(stepped(None, 1, 6.3), 13);
        assert_eq!(stepped(Some(13), -1, 0.0), 12);
        assert_eq!(in_units(Some(stepped(Some(48), 1, 0.0))), FLAT_MAX_H);
        assert_eq!(in_units(Some(in_halves(-9.0))), FLAT_MIN_H);
    }

    #[test]
    fn a_drag_lays_discs_without_gaps() {
        let laid: Vec<_> = dabs(Vec2::ZERO, Vec2::new(10.0, 0.0), 3.0).collect();
        assert_eq!(laid.len(), 3);
        assert!(laid[2].distance(Vec2::new(9.0, 0.0)) < 1e-5);
        assert_eq!(dabs(Vec2::ZERO, Vec2::new(2.0, 0.0), 3.0).count(), 0);
        assert_eq!(dabs(Vec2::ONE, Vec2::ONE, 3.0).count(), 0);
        assert!(dabs(Vec2::ZERO, Vec2::splat(9e9), 1.0).count() <= 400);
        for brush in Brush::TOOLS {
            assert!(brush.spacing() < brush.radius as f32 * 2.0);
        }
    }

    #[test]
    fn an_area_is_fitted_square_to_the_view() {
        let area = Area::between(Vec2::new(-10.0, -4.0), Vec2::new(10.0, 4.0), Vec2::X);
        assert_eq!(area, Area { middle: IVec2::ZERO, half: IVec2::new(10, 4), turn: 0 });
        assert!(area.is_wide_enough());
        // Seen from the east the same drag is as wide as it was deep.
        let turned = Area::between(Vec2::new(-10.0, -4.0), Vec2::new(10.0, 4.0), Vec2::NEG_Y);
        assert_eq!((turned.half, turned.turn), (IVec2::new(4, 10), 270));
        let outline = area.outline();
        assert_eq!(outline.first(), outline.last());
        assert!(outline.iter().all(|at| at.x.abs() < 10.01 && at.y.abs() < 4.01));
        assert!(!Area::between(Vec2::ZERO, Vec2::new(9.0, 0.3), Vec2::X).is_wide_enough());
        assert_eq!(Area::between(Vec2::ZERO, Vec2::splat(500.0), Vec2::X).half.x, LONGEST);
        // The core agrees with the turn: a corner of the rectangle is painted, a point past it not.
        let mut world = game_core::World::new(24_718_116_680_949, 0, -300);
        let area = Area::between(Vec2::new(10.0, 10.0), Vec2::new(24.0, 18.0), Vec2::new(1.0, 1.0));
        assert_eq!(
            world.paint_ground(4, area.middle.x, area.middle.y, area.half.x, area.half.y, area.turn),
            0
        );
        let stroke = world.paints_flat();
        assert_eq!(stroke[4], area.turn as f32);
    }

    #[test]
    fn every_ground_has_a_picture_of_its_own() {
        let pictures: Vec<_> = (0..=8).map(|kind| swatch(kind).data.unwrap()).collect();
        for (n, one) in pictures.iter().enumerate() {
            assert!(pictures[n + 1..].iter().all(|other| other != one));
        }
    }
}
