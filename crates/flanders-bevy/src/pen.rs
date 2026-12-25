#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! The building pen, as in the browser (penshapes.ts): walls, fences, moats, rivers, earthworks
//! and rows of houses, farms and gardens are laid along a straight line, a path of clicked corners
//! or a ready-made figure dragged out on the ground. The geometry is the browser's, so a stroke lays
//! the same pieces in both games; the toolbar of shapes stands at the bottom of the screen while such
//! a kind is chosen.

use std::f32::consts::{FRAC_PI_4, PI, TAU};

use bevy::{prelude::*, ui::FocusPolicy};

use crate::{session::Session, ui_fonts::UiFonts};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Component)]
pub(crate) enum Shape {
    #[default]
    Line,
    Path,
    Rect,
    Square,
    Circle,
    Ellipse,
    Triangle,
    Hexagon,
    Octagon,
}

const SHAPES: [(Shape, &str, &str); 9] = [
    (
        Shape::Line,
        "Line",
        "click for one piece, or press and drag for a straight run",
    ),
    (
        Shape::Path,
        "Path",
        "click to add corners · double-click or Enter to build · click the first point to close · Backspace removes the last corner",
    ),
    (
        Shape::Rect,
        "Rectangle",
        "press at one corner and drag to the opposite corner",
    ),
    (
        Shape::Square,
        "Square",
        "press at the centre and drag out: the corner follows the pointer, so you can turn it",
    ),
    (
        Shape::Circle,
        "Circle",
        "press at the centre and drag out to the radius",
    ),
    (
        Shape::Ellipse,
        "Ellipse",
        "press at one corner and drag to the opposite corner of its box",
    ),
    (
        Shape::Triangle,
        "Triangle",
        "press at the centre and drag out: a corner follows the pointer",
    ),
    (
        Shape::Hexagon,
        "Hexagon",
        "press at the centre and drag out: a corner follows the pointer",
    ),
    (
        Shape::Octagon,
        "Octagon",
        "press at the centre and drag out: a corner follows the pointer",
    ),
];

/// A circle or ellipse is a 48-sided figure, so its pieces follow the curve closely.
const ROUND: usize = 48;
/// How near the first corner a click closes a path.
pub(crate) const CLOSE_WITHIN: f32 = 3.5;

impl Shape {
    pub(crate) fn label(self) -> &'static str {
        SHAPES
            .iter()
            .find(|(shape, ..)| *shape == self)
            .map_or("", |(_, label, _)| label)
    }

    pub(crate) fn hint(self) -> &'static str {
        SHAPES
            .iter()
            .find(|(shape, ..)| *shape == self)
            .map_or("", |(_, _, hint)| hint)
    }

    /// The shape of this name, in any case.
    pub(crate) fn named(name: &str) -> Option<Self> {
        let shape = SHAPES
            .iter()
            .find(|(_, label, _)| label.eq_ignore_ascii_case(name))?;
        Some(shape.0)
    }

    /// Figures are dragged out; a line is dragged or clicked, a path is clicked corner by corner.
    pub(crate) fn is_figure(self) -> bool {
        !matches!(self, Shape::Line | Shape::Path)
    }
}

/// How far apart a stroke lays pieces of a kind (`PEN_SPACING` in data.ts); None for kinds that
/// are placed one at a time.
pub(crate) fn spacing(kind: u8) -> Option<f32> {
    match kind {
        0 => Some(7.0),
        1 => Some(14.0),
        30 => Some(7.2),
        2 => Some(6.0),
        21 | 24 | 32 | 33 | 34 => Some(4.0),
        _ => None,
    }
}

/// The pen's state: the chosen shape, the corners of a path being drawn and where a drag began.
#[derive(Resource, Default)]
pub(crate) struct Pen {
    pub(crate) shape: Shape,
    /// Corners clicked so far (village coordinates).
    pub(crate) path: Vec<Vec2>,
    /// Where the left button went down on the ground, and on the screen.
    pub(crate) start: Option<(Vec2, Vec2)>,
    /// When and where the last corner was clicked (a quick second click builds the path).
    pub(crate) last_click: Option<(f64, Vec2)>,
    /// Whether a road being drawn began on a node or another road.
    pub(crate) joined: bool,
}

impl Pen {
    pub(crate) fn reset(&mut self) {
        self.path.clear();
        self.start = None;
        self.last_click = None;
        self.joined = false;
    }

    /// Whether the stroke would close with the pointer at `to`.
    pub(crate) fn closes(&self, to: Vec2) -> bool {
        self.outline(to, true).is_some_and(|(_, closed)| closed)
    }

    /// The outline the pen would draw with the pointer at `to`: corners in order and whether it
    /// closes. None while there is nothing to draw yet.
    pub(crate) fn outline(&self, to: Vec2, free: bool) -> Option<(Vec<Vec2>, bool)> {
        if self.shape == Shape::Path {
            let last = *self.path.last()?;
            if closes_path(&self.path, to, CLOSE_WITHIN) {
                return Some((self.path.clone(), true));
            }
            let next = if free { to } else { snap45(last, to) };
            let mut corners = self.path.clone();
            corners.push(next);
            return Some((corners, false));
        }
        let (start, _) = self.start?;
        if self.shape.is_figure() {
            return Some((figure_outline(self.shape, start, to), true));
        }
        Some((
            vec![start, if free { to } else { snap45(start, to) }],
            false,
        ))
    }
}

/// Turns a segment from `a` towards `b` to the nearest multiple of 45 degrees.
pub(crate) fn snap45(a: Vec2, b: Vec2) -> Vec2 {
    let delta = b - a;
    let length = delta.length();
    if length < 1e-6 {
        return b;
    }
    let angle = (delta.y.atan2(delta.x) / FRAC_PI_4).round() * FRAC_PI_4;
    a + Vec2::from_angle(angle) * length
}

/// The corners of a figure dragged from `a` to `b`. Rectangles and ellipses take a and b as
/// opposite corners of their box; the rest are regular figures centred on a with a corner at b.
pub(crate) fn figure_outline(shape: Shape, a: Vec2, b: Vec2) -> Vec<Vec2> {
    match shape {
        Shape::Rect => vec![a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)],
        Shape::Ellipse => {
            let centre = (a + b) / 2.0;
            let radii = (b - a).abs() / 2.0;
            (0..ROUND)
                .map(|i| {
                    let t = i as f32 / ROUND as f32 * TAU;
                    centre + Vec2::new(t.cos() * radii.x, t.sin() * radii.y)
                })
                .collect()
        }
        _ => {
            let radius = a.distance(b);
            let first = (b.y - a.y).atan2(b.x - a.x);
            let sides = match shape {
                Shape::Circle => ROUND,
                Shape::Triangle => 3,
                Shape::Hexagon => 6,
                Shape::Octagon => 8,
                _ => 4,
            };
            (0..sides)
                .map(|i| a + Vec2::from_angle(first + i as f32 / sides as f32 * TAU) * radius)
                .collect()
        }
    }
}

/// A piece along a path and the way the path runs there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Piece {
    pub(crate) at: Vec2,
    pub(crate) heading: f32,
}

/// Pieces `spacing` apart along a path, with a piece on every sharp corner so walls close at the
/// bends (`samplePath` in penshapes.ts).
pub(crate) fn sample_path(points: &[Vec2], closed: bool, spacing: f32) -> Vec<Piece> {
    let mut v = points.to_vec();
    if closed && points.len() > 2 {
        v.push(points[0]);
    }
    let Some(&first) = v.first() else {
        return Vec::new();
    };
    let direction = |i: usize| (v[i + 1].y - v[i].y).atan2(v[i + 1].x - v[i].x);
    let mut out = vec![Piece {
        at: first,
        heading: if v.len() > 1 { direction(0) } else { 0.0 },
    }];
    let mut carry = 0.0;
    for i in 0..v.len().saturating_sub(1) {
        let (a, b) = (v[i], v[i + 1]);
        let length = a.distance(b);
        if length < 1e-6 {
            continue;
        }
        let unit = (b - a) / length;
        let heading = unit.y.atan2(unit.x);
        let mut position = 0.0;
        let mut on_corner = false;
        while carry + (length - position) >= spacing - 1e-6 {
            position += spacing - carry;
            carry = 0.0;
            out.push(Piece {
                at: a + unit * position.min(length),
                heading,
            });
            if position >= length - 1e-6 {
                on_corner = true;
                break;
            }
        }
        if on_corner {
            continue;
        }
        carry += length - position;
        // A bend sharper than 25 degrees (or the end) needs a piece right on it.
        let turn = if i + 2 < v.len() {
            let next = direction(i + 1) - heading;
            next.sin().atan2(next.cos()).abs()
        } else {
            PI
        };
        if turn < 0.44 {
            continue;
        }
        let piece = Piece { at: b, heading };
        if carry > spacing * 0.25 {
            out.push(piece);
        } else if let Some(last) = out.last_mut() {
            *last = piece;
        }
        carry = 0.0;
    }
    if closed && out.len() > 2 && out[out.len() - 1].at.distance(out[0].at) < spacing * 0.5 {
        out.pop();
    }
    out
}

/// A piece's turn in 45-degree steps (0..7) for a heading; the world counts the other way round.
pub(crate) fn rot_of(heading: f32) -> u8 {
    let steps = ((-heading.sin()).atan2(heading.cos()) / FRAC_PI_4).round() as i32;
    steps.rem_euclid(8) as u8
}

/// Whether a corner click at `p` closes the path on its first corner.
pub(crate) fn closes_path(points: &[Vec2], p: Vec2, within: f32) -> bool {
    points.len() >= 3 && p.distance(points[0]) <= within
}

/// The pieces a stroke lays, as the core's batch wants them: [kind, x, z, rotation] each, one per
/// cell, at most 400. A moat keeps the width chosen with R in place of a turn.
pub(crate) fn pieces(kind: u8, rotation: u8, points: &[Vec2], closed: bool) -> Vec<i32> {
    let Some(spacing) = spacing(kind) else {
        return Vec::new();
    };
    let mut seen = std::collections::HashSet::new();
    let mut flat = Vec::new();
    for piece in sample_path(points, closed, spacing) {
        let x = (piece.at.x + 0.5).floor() as i32;
        let z = (piece.at.y + 0.5).floor() as i32;
        if !seen.insert((x, z)) {
            continue;
        }
        let turn = if kind == 24 {
            rotation
        } else {
            rot_of(piece.heading)
        };
        flat.extend([i32::from(kind), x, z, i32::from(turn)]);
        if flat.len() >= 400 * 4 {
            break;
        }
    }
    flat
}

pub struct PenPlugin;

impl Plugin for PenPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Pen>()
            .add_systems(Startup, layout)
            .add_systems(Update, (press, show));
    }
}

/// The bar of shapes at the bottom of the screen.
#[derive(Component)]
pub(crate) struct PenBar;

fn layout(mut commands: Commands, fonts: Res<UiFonts>) {
    // Between the small map and the ledger, on two lines where the window is narrow.
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(14.0),
            left: Val::Px(228.0),
            right: Val::Px(crate::construction::LEDGER_EDGE + 8.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|place| {
            let mut bar = place.spawn((
                PenBar,
                Interaction::None,
                FocusPolicy::Block,
                BackgroundColor(Color::srgba_u8(30, 23, 16, 235)),
                BorderColor::all(Color::srgb_u8(109, 90, 56)),
                GlobalZIndex(6),
                Node {
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(5.0),
                    row_gap: Val::Px(5.0),
                    padding: UiRect::all(Val::Px(6.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    display: Display::None,
                    ..default()
                },
            ));
            bar.with_children(|bar| {
                for (shape, label, _) in SHAPES {
                    bar.spawn((
                        shape,
                        Interaction::None,
                        FocusPolicy::Block,
                        crate::audio::ClickSound,
                        BackgroundColor(Color::srgb_u8(42, 32, 20)),
                        BorderColor::all(Color::srgb_u8(109, 90, 56)),
                        Node {
                            min_width: Val::Px(52.0),
                            padding: UiRect::axes(Val::Px(6.0), Val::Px(6.0)),
                            justify_content: JustifyContent::Center,
                            border: UiRect::all(Val::Px(1.0)),
                            border_radius: BorderRadius::all(Val::Px(5.0)),
                            ..default()
                        },
                        children![(
                            Text::new(label),
                            TextFont::from_font_size(12.5).with_font(fonts.roman.clone()),
                            TextColor(Color::srgb_u8(241, 228, 195)),
                        )],
                    ));
                }
            });
        });
}

fn press(buttons: Query<(&Interaction, &Shape), Changed<Interaction>>, mut pen: ResMut<Pen>) {
    for (interaction, shape) in &buttons {
        if *interaction == Interaction::Pressed && pen.shape != *shape {
            pen.shape = *shape;
            pen.reset();
        }
    }
}

/// Shows the bar while a kind the pen lays is chosen, with the chosen shape marked.
fn show(
    session: Option<NonSend<Session>>,
    pen: Res<Pen>,
    mut bar: Single<&mut Node, With<PenBar>>,
    mut buttons: Query<(&Shape, &Interaction, &mut BackgroundColor, &mut BorderColor)>,
) {
    let drawing = session
        .as_ref()
        .and_then(|session| session.placing())
        .is_some_and(|(kind, _)| spacing(kind).is_some());
    // (the first houses and farms are put down one by one: a row of shapes would only be in the way)
    let settled = session.as_ref().is_some_and(|session| {
        session.discovery().all_open()
            || session.world().tick() >= game_core::DAY
            || session.world().building_count() > 6
    });
    let display = if drawing && settled {
        Display::Flex
    } else {
        Display::None
    };
    if bar.display != display {
        bar.display = display;
    }
    if !drawing {
        return;
    }
    for (shape, interaction, mut background, mut border) in &mut buttons {
        let on = *shape == pen.shape;
        let fill = if on {
            Color::srgb_u8(122, 90, 34)
        } else if *interaction != Interaction::None {
            Color::srgb_u8(60, 46, 28)
        } else {
            Color::srgb_u8(42, 32, 20)
        };
        if background.0 != fill {
            background.0 = fill;
        }
        *border = BorderColor::all(if on {
            Color::srgb_u8(255, 224, 138)
        } else {
            Color::srgb_u8(109, 90, 56)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_straight_run_lays_pieces_at_the_spacing_with_one_on_the_end() {
        let laid = sample_path(&[Vec2::ZERO, Vec2::new(14.0, 0.0)], false, 6.0);
        let at: Vec<f32> = laid.iter().map(|piece| piece.at.x).collect();
        assert_eq!(at, vec![0.0, 6.0, 12.0, 14.0]);
        assert_eq!(rot_of(0.0), 0);
        assert_eq!(rot_of(FRAC_PI_4), 7);
        assert_eq!(rot_of(-PI / 2.0), 2);
    }

    #[test]
    fn a_closed_square_puts_a_piece_on_every_corner_once() {
        let corners = figure_outline(Shape::Rect, Vec2::ZERO, Vec2::new(12.0, 12.0));
        let laid = sample_path(&corners, true, 6.0);
        assert_eq!(laid.len(), 8);
        for corner in &corners {
            assert!(laid.iter().any(|piece| piece.at.distance(*corner) < 1e-4));
        }
        assert_eq!(pieces(2, 0, &corners, true).len(), 8 * 4);
    }

    #[test]
    fn figures_and_paths_follow_the_browser() {
        assert_eq!(figure_outline(Shape::Hexagon, Vec2::ZERO, Vec2::X).len(), 6);
        assert_eq!(figure_outline(Shape::Circle, Vec2::ZERO, Vec2::X).len(), 48);
        let snapped = snap45(Vec2::ZERO, Vec2::new(10.0, 1.0));
        assert!((snapped.y).abs() < 1e-5);
        let path = [Vec2::ZERO, Vec2::new(10.0, 0.0), Vec2::new(10.0, 10.0)];
        assert!(closes_path(&path, Vec2::new(1.0, 1.0), CLOSE_WITHIN));
        assert!(!closes_path(&path[..2], Vec2::ZERO, CLOSE_WITHIN));
        assert_eq!(spacing(0), Some(7.0));
        assert_eq!(spacing(16), None);
    }
}
