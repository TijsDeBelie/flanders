//! What the pages of the ledger are built of: cards with a heading, a choice out of a few, a row
//! with a switch, and small buttons. One look for every page.
//!
//! A page is a list of blocks: `refresh` lays it out again only when it says something else.

use bevy::{prelude::*, ui::FocusPolicy};

use super::{
    Action, BAD_INK, PAPER_EDGE, PAPER_INK,
    ledger::{INK_SOFT, PaperStyle},
};
use crate::{terms::said, ui_fonts::UiFonts};

/// The edge of every button on paper.
pub(super) const EDGE: Color = Color::srgb_u8(163, 136, 92);
/// The ground of what is chosen.
pub(super) const CHOSEN: Color = Color::srgb_u8(236, 208, 142);
const FADED: Color = Color::srgba_u8(56, 40, 26, 110);
const GOLD: Color = Color::srgb_u8(201, 158, 74);

/// The one of a few that is chosen now: it stays gold.
#[derive(Component)]
pub(super) struct Chosen;
/// A whole row that is a button: no ground of its own, only a little under the pointer.
#[derive(Component)]
pub(super) struct Quiet;

/// The arms of this captain are painted here.
#[derive(Component)]
pub(super) struct Arms(usize);

/// Paints the arms on a page that has just been laid out.
pub(super) fn paint_arms(mut shown: Query<(&Arms, &mut ImageNode), Added<Arms>>, mut images: ResMut<Assets<Image>>, mut painted: Local<Vec<Handle<Image>>>) {
    for (arms, mut node) in &mut shown {
        if painted.is_empty() {
            painted.extend((0..game_core::mercenaries::CAPTAINS).map(|captain| images.add(crate::mercenary_fort::arms::image(captain, 280, 200))));
        }
        node.image = painted[arms.0.min(painted.len() - 1)].clone();
    }
}

/// One part of a page.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Block {
    /// The small word above, and the title of the page.
    Heading(&'static str, String),
    Text(String),
    Muted(String),
    Warning(String),
    /// What the last order brought about.
    Slip(String),
    Stats(Vec<(String, &'static str)>),
    /// One out of a few; the last word says which holds now.
    Choice(Vec<(String, Action, bool)>),
    Switch { name: String, what: String, on: bool, action: Action },
    /// Something that can be done: its name, what it does, and its button at the end of the line.
    Offer { name: String, what: String, label: String, action: Option<Action>, look: Look },
    /// A name and what there is to say about it.
    Point(String, String),
    Buttons(Vec<(String, Option<Action>, Look)>),
    /// How far something is, with a word at either end of the line above.
    Progress { part: f32, left: String, right: String },
    /// The scale from hell (-100) to heaven (100), and what its place on it is called.
    Scale(i32, &'static str),
    /// The arms of a captain, whom they lead, and what is written under that.
    Arms(usize, String, String),
    Card(&'static str, Vec<Block>),
}

impl Block {
    pub(super) fn offer(
        name: impl Into<String>,
        what: impl Into<String>,
        label: impl Into<String>,
        action: Option<Action>,
        look: Look,
    ) -> Self {
        Self::Offer { name: name.into(), what: what.into(), label: label.into(), action, look }
    }
}

/// Everything a page says, line by line.
#[cfg(test)]
pub(super) fn words(blocks: &[Block]) -> String {
    let mut lines = Vec::new();
    for block in blocks {
        match block {
            Block::Heading(_, text)
            | Block::Text(text)
            | Block::Muted(text)
            | Block::Warning(text)
            | Block::Slip(text) => lines.push(text.clone()),
            Block::Stats(cells) => lines.extend(cells.iter().map(|(figure, what)| format!("{figure} {what}"))),
            Block::Choice(options) => {
                lines.extend(options.iter().map(|(label, _, on)| format!("{}{label}", if *on { "> " } else { "" })))
            }
            Block::Switch { name, what, on, .. } => {
                lines.push(format!("{name}: {} ({what})", if *on { "on" } else { "off" }))
            }
            Block::Offer { name, what, label, action, .. } => {
                lines.push(format!("{name} ({what}) [{label}{}]", if action.is_some() { "" } else { ", not now" }))
            }
            Block::Point(name, what) | Block::Arms(_, name, what) => lines.push(format!("{name}: {what}")),
            Block::Buttons(buttons) => lines.extend(buttons.iter().map(|(label, ..)| format!("[{label}]"))),
            Block::Progress { left, right, .. } => lines.push(format!("{left} / {right}")),
            Block::Scale(at, name) => lines.push(format!("{name} {at}")),
            Block::Card(title, inside) => {
                lines.push(format!("# {title}"));
                lines.push(words(inside));
            }
        }
    }
    lines.join("\n")
}

/// Every text of a page by itself.
#[cfg(test)]
pub(super) fn texts(blocks: &[Block]) -> Vec<String> {
    let each = |block: &Block| match block {
        Block::Heading(over, text) => vec![(*over).into(), text.clone()],
        Block::Text(text) | Block::Muted(text) | Block::Warning(text) | Block::Slip(text) => vec![text.clone()],
        Block::Stats(cells) => cells.iter().flat_map(|(figure, what)| [figure.clone(), (*what).into()]).collect(),
        Block::Choice(options) => options.iter().map(|(label, ..)| label.clone()).collect(),
        Block::Switch { name, what, .. } => vec![name.clone(), what.clone()],
        Block::Offer { name, what, label, .. } => vec![name.clone(), what.clone(), label.clone()],
        Block::Point(name, what) | Block::Arms(_, name, what) => vec![name.clone(), what.clone()],
        Block::Buttons(buttons) => buttons.iter().map(|(label, ..)| label.clone()).collect(),
        Block::Progress { left, right, .. } => vec![left.clone(), right.clone()],
        Block::Scale(_, name) => vec![(*name).into()],
        Block::Card(title, inside) => std::iter::once((*title).to_string()).chain(texts(inside)).collect(),
    };
    blocks.iter().flat_map(each).collect()
}

/// Puts `page` in its container when it says something else than before.
pub(super) fn refresh(
    commands: &mut Commands,
    (container, node): (Entity, &mut Node),
    fonts: &UiFonts,
    seen: &mut Option<Vec<Block>>,
    page: Option<Vec<Block>>,
) {
    if *seen == page {
        return;
    }
    node.display = if page.is_some() { Display::Flex } else { Display::None };
    commands.entity(container).despawn_children();
    if let Some(page) = &page {
        commands.entity(container).with_children(|parent| draw(parent, fonts, page));
    }
    *seen = page;
}

/// The container of a page's blocks.
pub(super) fn body() -> Node {
    Node {
        display: Display::None,
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(10.0),
        flex_shrink: 0.0,
        ..default()
    }
}

pub(super) fn draw(parent: &mut ChildSpawnerCommands, fonts: &UiFonts, blocks: &[Block]) {
    for (index, block) in blocks.iter().enumerate() {
        match block {
            Block::Heading(eyebrow, title) => super::ledger::heading(parent, fonts, eyebrow, title),
            Block::Text(text) => super::selected::paragraph(parent, text),
            Block::Muted(text) => super::selected::muted(parent, text),
            Block::Warning(text) => warning(parent, text),
            Block::Slip(text) => slip(parent, text),
            Block::Stats(cells) => super::selected::stat_row(parent, cells),
            Block::Choice(options) => choice(parent, options),
            Block::Switch { name, what, on, action } => switch_row(parent, name, what, *on, *action, ()),
            Block::Offer { name, what, label, action, look } => {
                if index > 0 && matches!(blocks[index - 1], Block::Offer { .. }) {
                    rule(parent);
                }
                offer(parent, name, what, |row| small(row, label.clone(), *action, *look, ()));
            }
            Block::Point(name, what) => {
                if index > 0 && matches!(blocks[index - 1], Block::Point(..)) {
                    rule(parent);
                }
                parent.spawn(Node { flex_shrink: 0.0, ..default() }).with_children(|row| words_of(row, name, what));
            }
            Block::Arms(captain, name, what) => {
                parent.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(10.0), flex_shrink: 0.0, ..default() }).with_children(|row| {
                    row.spawn((
                        Arms(*captain),
                        ImageNode::default(),
                        Node { width: Val::Px(70.0), height: Val::Px(50.0), border: UiRect::all(Val::Px(1.0)), flex_shrink: 0.0, ..default() },
                        BorderColor::all(PAPER_INK),
                    ));
                    words_of(row, name, what);
                });
            }
            Block::Buttons(buttons) => {
                parent.spawn(chips()).with_children(|row| {
                    for (label, action, look) in buttons {
                        small(row, label.clone(), *action, *look, ());
                    }
                });
            }
            Block::Progress { part, left, right } => progress(parent, *part, left, right),
            Block::Scale(at, name) => scale(parent, fonts, *at, name),
            Block::Card(title, inside) => card(parent, fonts, title, |card| draw(card, fonts, inside)),
        }
    }
}

/// A line that says what can be done, with room for its button at the end.
fn offer(
    parent: &mut ChildSpawnerCommands,
    name: &str,
    what: &str,
    button: impl FnOnce(&mut ChildSpawnerCommands),
) {
    parent
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: Val::Px(10.0),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|row| {
            words_of(row, name, what);
            button(row);
        });
}

/// A name with what it means under it, over the width that is left.
fn words_of(row: &mut ChildSpawnerCommands, name: &str, what: &str) {
    row.spawn(Node {
        flex_direction: FlexDirection::Column,
        flex_grow: 1.0,
        flex_basis: Val::ZERO,
        min_width: Val::ZERO,
        ..default()
    })
    .with_children(|words| {
        words.spawn(said(name, TextFont::from_font_size(15.0), PAPER_INK));
        if !what.is_empty() {
            words.spawn(said(what, TextFont::from_font_size(13.0), INK_SOFT));
        }
    });
}

/// How a button looks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Look {
    Plain,
    Chosen,
    /// What makes enemies or cannot be taken back.
    Stern,
}

/// A framed group with its heading.
pub(super) fn card(
    parent: &mut ChildSpawnerCommands,
    fonts: &UiFonts,
    title: &str,
    build: impl FnOnce(&mut ChildSpawnerCommands),
) {
    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(7.0),
                padding: UiRect::axes(Val::Px(12.0), Val::Px(10.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                flex_shrink: 0.0,
                ..default()
            },
            BorderColor::all(PAPER_EDGE),
            BackgroundColor(Color::srgba_u8(255, 250, 235, 90)),
        ))
        .with_children(|card| {
            card.spawn(said(title, TextFont::from_font_size(17.0).with_font(fonts.display.clone()), PAPER_INK));
            build(card);
        });
}

/// Buttons side by side, on as many lines as they need.
pub(super) fn chips() -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(5.0),
        row_gap: Val::Px(5.0),
        flex_shrink: 0.0,
        ..default()
    }
}

/// A small button; without an action it is faded and does nothing.
pub(super) fn small(
    parent: &mut ChildSpawnerCommands,
    label: impl Into<String>,
    action: Option<Action>,
    look: Look,
    marker: impl Bundle,
) {
    let ink = match (&action, look) {
        (None, _) => FADED,
        (_, Look::Stern) => BAD_INK,
        _ => PAPER_INK,
    };
    let mut button = parent.spawn((
        marker,
        Node {
            padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            flex_shrink: 0.0,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(super::PAPER_2),
        BorderColor::all(match look {
            Look::Stern if action.is_some() => BAD_INK,
            Look::Chosen => PAPER_INK,
            _ => EDGE,
        }),
        children![(Text::new(label), TextFont::from_font_size(14.0), TextColor(ink))],
    ));
    if look == Look::Chosen {
        button.insert(Chosen);
    }
    if let Some(action) = action {
        if let Some(tip) = super::tip_of(&action) {
            button.insert(crate::tooltip::Tip::new(tip));
        }
        button.insert((Interaction::None, FocusPolicy::Block, action, PaperStyle, crate::audio::ClickSound));
    }
}

/// One out of a few, side by side in a frame of their own; the chosen one is gold.
pub(super) fn choice(parent: &mut ChildSpawnerCommands, options: &[(String, Action, bool)]) {
    // (more than fit beside each other stand in rows of four)
    let rows = options.len() > 6;
    let flex_wrap = if rows { FlexWrap::Wrap } else { FlexWrap::NoWrap };
    parent
        .spawn(Node { flex_wrap, column_gap: Val::Px(3.0), row_gap: Val::Px(3.0), flex_shrink: 0.0, ..default() })
        .with_children(|row| {
            for &(ref label, action, chosen) in options {
                let mut option = row.spawn((
                    Node {
                        flex_grow: 1.0,
                        flex_basis: if rows { Val::Percent(23.0) } else { Val::ZERO },
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        padding: UiRect::axes(Val::Px(4.0), Val::Px(4.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        ..default()
                    },
                    Interaction::None,
                    FocusPolicy::Block,
                    BackgroundColor(super::PAPER_2),
                    BorderColor::all(if chosen { PAPER_INK } else { EDGE }),
                    action,
                    PaperStyle,
                    crate::audio::ClickSound,
                    children![(
                        Text::new(label.clone()),
                        TextFont::from_font_size(14.0),
                        TextColor(PAPER_INK),
                        TextLayout::justify(Justify::Center),
                    )],
                ));
                if chosen {
                    option.insert(Chosen);
                }
                if let Some(tip) = super::tip_of(&action) {
                    option.insert(crate::tooltip::Tip::new(tip));
                }
            }
        });
}

/// Whether a switch is on; `draw_switches` paints it.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) struct Switch(pub(super) bool);

/// A line with its name, what it does and a switch at the end; the whole line can be pressed.
pub(super) fn switch_row(
    parent: &mut ChildSpawnerCommands,
    name: &str,
    what: &str,
    on: bool,
    action: Action,
    marker: impl Bundle,
) {
    let mut row = parent.spawn((
        Node {
            align_items: AlignItems::Center,
            column_gap: Val::Px(10.0),
            padding: UiRect::vertical(Val::Px(4.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            flex_shrink: 0.0,
            ..default()
        },
        Interaction::None,
        FocusPolicy::Block,
        BackgroundColor(Color::NONE),
        action,
        Quiet,
        crate::audio::ClickSound,
    ));
    if let Some(tip) = super::tip_of(&action) {
        row.insert(crate::tooltip::Tip::new(tip));
    }
    row.with_children(|row| {
        words_of(row, name, what);
        row.spawn((
            marker,
            Switch(on),
            Node {
                width: Val::Px(34.0),
                height: Val::Px(18.0),
                padding: UiRect::all(Val::Px(2.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::MAX,
                flex_shrink: 0.0,
                ..default()
            },
            BorderColor::all(EDGE),
            BackgroundColor(Color::NONE),
            children![(
                Node {
                    width: Val::Px(12.0),
                    height: Val::Px(12.0),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(PAPER_INK),
            )],
        ));
    });
}

pub(super) fn draw_switches(mut switches: Query<(&Switch, &mut Node, &mut BackgroundColor), Changed<Switch>>) {
    for (switch, mut node, mut ground) in &mut switches {
        node.justify_content = if switch.0 { JustifyContent::End } else { JustifyContent::Start };
        ground.0 = if switch.0 { GOLD } else { super::PAPER_2 };
    }
}

/// A bar that fills from the left, under what it is about and how long it still takes.
fn progress(parent: &mut ChildSpawnerCommands, part: f32, left: &str, right: &str) {
    parent.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(3.0), flex_shrink: 0.0, ..default() }).with_children(|column| {
        column.spawn(Node { justify_content: JustifyContent::SpaceBetween, column_gap: Val::Px(8.0), ..default() }).with_children(|line| {
            line.spawn(said(left, TextFont::from_font_size(15.0), PAPER_INK));
            line.spawn(said(right, TextFont::from_font_size(13.5), INK_SOFT));
        });
        column.spawn((
            Node { height: Val::Px(9.0), border: UiRect::all(Val::Px(1.0)), border_radius: BorderRadius::all(Val::Px(3.0)), overflow: Overflow::clip(), ..default() },
            BackgroundColor(super::PAPER_2),
            BorderColor::all(EDGE),
            children![(Node { width: Val::Percent(part.clamp(0.0, 1.0) * 100.0), ..default() }, BackgroundColor(GOLD))],
        ));
    });
}

/// From the fires of hell over plain parchment to the light of heaven.
pub(super) fn heaven_and_hell() -> bevy::ui::BackgroundGradient {
    let stops = [(0.0, [104, 20, 18]), (22.0, [178, 72, 44]), (40.0, [226, 208, 166]), (60.0, [226, 214, 176]), (80.0, [158, 192, 214]), (100.0, [246, 226, 150])];
    let stops = stops.map(|(at, [r, g, b])| bevy::ui::ColorStop::percent(Color::srgb_u8(r, g, b), at));
    bevy::ui::BackgroundGradient(vec![bevy::ui::LinearGradient::to_right(stops.to_vec()).into()])
}

/// How far along the bar a place on the scale is, in percent.
pub(super) fn along(scale: i32) -> f32 {
    (scale.clamp(-100, 100) + 100) as f32 / 2.0
}

fn scale(parent: &mut ChildSpawnerCommands, fonts: &UiFonts, at: i32, name: &str) {
    parent
        .spawn((
            Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), flex_shrink: 0.0, ..default() },
            Interaction::None,
            crate::tooltip::Tip::new("Heaven and hell\nGood deeds bring you nearer to heaven: alms, low taxes, large rations, what the Church asks for. Wrath, high taxes, long hours and broken promises bring you nearer to hell."),
        ))
        .with_children(|column| {
            column.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::End, ..default() }).with_children(|line| {
                line.spawn((Text::new("Hell"), TextFont::from_font_size(13.5), TextColor(BAD_INK)));
                line.spawn((Text::new(name), TextFont::from_font_size(17.0).with_font(fonts.display.clone()), TextColor(PAPER_INK)));
                line.spawn((Text::new("Heaven"), TextFont::from_font_size(13.5), TextColor(Color::srgb_u8(58, 96, 128))));
            });
            column
                .spawn((
                    Node { height: Val::Px(16.0), border: UiRect::all(Val::Px(1.0)), border_radius: BorderRadius::all(Val::Px(4.0)), ..default() },
                    heaven_and_hell(),
                    BorderColor::all(PAPER_INK),
                ))
                .with_children(|bar| {
                    bar.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Percent(along(at)),
                            top: Val::Px(-4.0),
                            width: Val::Px(8.0),
                            height: Val::Px(22.0),
                            margin: UiRect::left(Val::Px(-4.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            border_radius: BorderRadius::all(Val::Px(3.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgb_u8(249, 241, 219)),
                        BorderColor::all(PAPER_INK),
                    ));
                });
        });
}

/// A thin line between the rows of a card.
pub(super) fn rule(parent: &mut ChildSpawnerCommands) {
    parent.spawn((
        Node { height: Val::Px(1.0), flex_shrink: 0.0, ..default() },
        BackgroundColor(PAPER_EDGE),
    ));
}

/// What went wrong, or what has to be known now.
pub(super) fn warning(parent: &mut ChildSpawnerCommands, text: &str) {
    parent.spawn((
        said(text, TextFont::from_font_size(14.5), BAD_INK),
        Node { flex_shrink: 0.0, ..default() },
    ));
}

/// What an order brought about: a small slip of its own, so that it is seen.
pub(super) fn slip(parent: &mut ChildSpawnerCommands, text: &str) {
    parent.spawn((
        Node {
            padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(Color::srgb_u8(249, 241, 219)),
        BorderColor::all(GOLD),
        children![(Text::new(text), TextFont::from_font_size(14.5), TextColor(PAPER_INK))],
    ));
}
