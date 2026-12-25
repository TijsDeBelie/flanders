//! The note that says what a button or a figure is, shown when the pointer rests on it (the
//! browser's `title`s and its `#tooltip`).

#![allow(deprecated)]

use bevy::{
    prelude::*,
    ui::{FocusPolicy, UiGlobalTransform, UiSystems},
};

use crate::ui_fonts::UiFonts;

/// What the pointer's note says over this node (which needs an `Interaction`). Of several lines
/// the first is the title; a line that starts with `!` is a warning, one with `-` a detail.
#[derive(Component, Clone, PartialEq, Eq, Default, Debug)]
pub(crate) struct Tip(pub String);

impl Tip {
    pub(crate) fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}

/// The part of the node that the note is about (physical pixels from its corner); else all of it.
#[derive(Component, Clone, Copy, PartialEq, Default, Debug)]
pub(crate) struct TipSpot(pub Option<Rect>);

/// How long the pointer rests before the note comes up.
const REST: f32 = 0.35;
/// The longest line, in letters, that surely fits on one row.
const ONE_ROW: usize = 44;
const WIDTH: f32 = 290.0;
const GAP: f32 = 6.0;

#[derive(Component)]
struct Note;

pub(crate) struct TooltipPlugin;

impl Plugin for TooltipPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, layout)
            .add_systems(PostUpdate, (write, place).chain().before(UiSystems::Prepare));
    }
}

fn layout(mut commands: Commands) {
    commands.spawn((
        Note,
        FocusPolicy::Pass,
        GlobalZIndex(110),
        BackgroundColor(Color::srgb_u8(29, 22, 15)),
        BorderColor::all(Color::srgb_u8(217, 181, 106)),
        Node {
            position_type: PositionType::Absolute,
            max_width: Val::Px(WIDTH),
            padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(1.0),
            display: Display::None,
            ..default()
        },
    ));
}

/// The kinds of line in a note, with the text to show.
fn line_of(line: &str) -> (Color, f32, &str) {
    if let Some(warning) = line.strip_prefix('!') {
        (Color::srgb_u8(255, 154, 138), 13.0, warning)
    } else if let Some(detail) = line.strip_prefix('-') {
        (Color::srgb_u8(233, 220, 184), 13.0, detail)
    } else {
        (Color::srgb_u8(205, 187, 149), 13.0, line)
    }
}

fn write(
    mut commands: Commands,
    time: Res<Time<Real>>,
    fonts: Res<UiFonts>,
    tips: Query<(Entity, &Interaction, &Tip, &InheritedVisibility)>,
    note: Single<(Entity, &mut Node), With<Note>>,
    mut over: Local<Option<(Entity, f32)>>,
    mut written: Local<Option<(Entity, Tip)>>,
) {
    let (note, mut node) = note.into_inner();
    let pointed = tips.iter().find(|(_, interaction, tip, seen)| {
        **interaction == Interaction::Hovered && !tip.0.is_empty() && seen.get()
    });
    let rested = pointed.and_then(|(entity, _, tip, _)| {
        let since = match *over {
            Some((before, since)) if before == entity => since + time.delta_secs(),
            _ => 0.0,
        };
        *over = Some((entity, since));
        (since >= REST).then_some((entity, tip))
    });
    let Some((entity, tip)) = rested else {
        if pointed.is_none() {
            *over = None;
        }
        if written.take().is_some() {
            node.display = Display::None;
        }
        return;
    };
    if written
        .as_ref()
        .is_some_and(|(before, text)| *before == entity && text == tip)
    {
        return;
    }
    node.display = Display::Flex;
    // A line that wraps needs a fixed width, or its second row is left out of the height.
    let longest = tip.0.lines().map(|line| line.chars().count()).max();
    node.width = if longest > Some(ONE_ROW) {
        Val::Px(WIDTH)
    } else {
        Val::Auto
    };
    commands
        .entity(note)
        .despawn_children()
        .with_children(|note| {
            let mut lines = tip.0.lines();
            let first = lines.next().unwrap_or_default();
            if tip.0.contains('\n') {
                note.spawn((
                    Text::new(first),
                    TextFont::from_font_size(16.0).with_font(fonts.display.clone()),
                    TextColor(Color::srgb_u8(232, 205, 145)),
                ));
            } else {
                lines = tip.0.lines();
            }
            for line in lines {
                let (colour, size, text) = line_of(line);
                note.spawn((
                    Text::new(text),
                    TextFont::from_font_size(size),
                    TextColor(colour),
                ));
            }
        });
    *written = Some((entity, tip.clone()));
}

/// Where a note of `size` goes for the node at `anchor`: under it, or over it where there is no
/// room below, and always inside the window.
fn beside(anchor: Rect, size: Vec2, window: Vec2) -> Vec2 {
    let below = anchor.max.y + GAP;
    let y = if below + size.y <= window.y {
        below
    } else {
        (anchor.min.y - GAP - size.y).max(0.0)
    };
    let x = anchor.min.x.min(window.x - size.x - GAP).max(GAP);
    Vec2::new(x, y)
}

fn place(
    note: Single<(&mut Node, &ComputedNode), With<Note>>,
    tips: Query<(&Interaction, &Tip, &ComputedNode, &UiGlobalTransform, Option<&TipSpot>), Without<Note>>,
    window: Option<Single<&Window, With<bevy::window::PrimaryWindow>>>,
) {
    let (mut node, computed) = note.into_inner();
    let Some(window) = window.filter(|_| node.display != Display::None) else {
        return;
    };
    let Some((_, _, anchor, at, spot)) = tips
        .iter()
        .find(|(interaction, tip, ..)| **interaction == Interaction::Hovered && !tip.0.is_empty())
    else {
        return;
    };
    let scale = anchor.inverse_scale_factor;
    let window = window.physical_size().as_vec2() * scale;
    let whole = Rect::from_center_size(at.translation, anchor.size());
    let part = spot.and_then(|spot| spot.0).map(|part| Rect { min: whole.min + part.min, max: whole.min + part.max });
    let anchor = part.unwrap_or(whole);
    let anchor = Rect { min: anchor.min * scale, max: anchor.max * scale };
    let at = beside(anchor, computed.size() * scale, window);
    let (left, top) = (Val::Px(at.x.round()), Val::Px(at.y.round()));
    if (node.left, node.top) != (left, top) {
        (node.left, node.top) = (left, top);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_note_stays_in_the_window() {
        let window = Vec2::new(1000.0, 600.0);
        let size = Vec2::new(200.0, 80.0);
        let under = beside(Rect::new(100.0, 10.0, 150.0, 40.0), size, window);
        assert_eq!(under, Vec2::new(100.0, 46.0));
        let corner = beside(Rect::new(950.0, 560.0, 990.0, 590.0), size, window);
        assert_eq!(corner, Vec2::new(794.0, 474.0));
    }
}
