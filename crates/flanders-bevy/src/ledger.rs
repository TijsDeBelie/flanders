//! The ledger on the right of the screen, as in the browser game: a row of tabs (Build, Military,
//! Village, Stock, Realm, Neighbours) over one pane at a time. It stays open while you play, like the
//! browser's, and folds away to the edge with its › button. The Build, Military, Realm and
//! Embassy panes are laid out by their own modules in the slot under the tabs; the Village and
//! Stock panes are laid out here.

use bevy::{prelude::*, ui::FocusPolicy};

use super::{
    Action, BUILDING_ICONS, ConstructionMenu, GOLD, PAPER, PAPER_EDGE, PAPER_INK, RESOURCES,
    PAPER_2, button, icon_node,
    page::{card, choice},
};
use crate::{
    news::News,
    session::Session,
    ui_fonts::UiFonts,
};

pub(super) const RIGHT: f32 = 14.0;
pub(super) const TOP: f32 = 62.0;
pub(super) const TABS: f32 = 40.0;
pub(super) const WIDTH: f32 = 372.0;

const WOOD_2: Color = Color::srgb_u8(47, 37, 27);
pub(super) const WOOD_3: Color = Color::srgb_u8(61, 48, 34);
const TAB_INK: Color = Color::srgb_u8(205, 187, 149);
const DEEP_GOLD: Color = Color::srgb_u8(162, 116, 42);
pub(super) const INK_SOFT: Color = Color::srgb_u8(110, 90, 67);
const GOOD: Color = Color::srgb_u8(63, 122, 46);
const BAD: Color = Color::srgb_u8(155, 44, 34);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Pane {
    Build,
    Military,
    Village,
    Stock,
    Realm,
    Embassy,
    /// The building clicked in the world (laid out by construction.rs's inspector).
    Selected,
}

const TAB_LIST: [(Pane, &str); 6] = [
    (Pane::Build, "Build"),
    (Pane::Military, "Military"),
    (Pane::Village, "Village"),
    (Pane::Stock, "Stock"),
    (Pane::Realm, "Realm"),
    (Pane::Embassy, "Neighbours"),
];

/// Ledger parts that take the pointer (the world under them does not react).
#[derive(Component)]
pub(super) struct LedgerArea;
/// Ledger panes that scroll with the wheel.
#[derive(Component)]
pub(super) struct LedgerScroll;
#[derive(Component)]
pub(super) struct TabBar;
#[derive(Component)]
pub(super) struct Reopen;
#[derive(Component)]
pub(super) struct TabLabel(Pane);

/// A tab in the ledger's tab bar (in-pane buttons that switch panes keep the
/// normal button look).
#[derive(Component)]
pub(super) struct Tab;
#[derive(Component)]
pub(super) struct PaneRoot(Pane);
#[derive(Component, Clone, Copy)]
pub(super) enum Figure {
    Villagers,
    Housing,
    Sick,
    Workforce,
    Buildings,
    Radius,
    Food,
    Born,
    Arrived,
    Died,
    Unburied,
    Graves,
    Beds,
    Devotion,
    Care,
    Storage,
    Stores,
}
#[derive(Component)]
pub(super) enum Fill {
    Housing,
    Storage,
}
#[derive(Component)]
pub(super) struct StockCell(usize);
#[derive(Component)]
pub(super) struct RateCell(usize);
/// A group of goods on the Stock page.
#[derive(Component)]
pub(super) struct StockGroup(&'static [usize]);
/// The row of one good, there once the village knows it.
#[derive(Component)]
pub(super) struct StockRow(usize);
/// What one kind of workshop takes and makes.
#[derive(Component)]
pub(super) struct ChainRow(u8);
#[derive(Component)]
pub(super) struct ChronicleList;

/// The goods as they belong together.
const GOODS: [(&str, &[usize]); 3] = [
    ("Food", &[10, 14, 12, 13, 15, 16]),
    ("To build with", &[0, 1, 2, 3, 4]),
    ("Ore, metal and fuel", &[9, 5, 6, 11, 7, 8]),
];

/// A button on paper (light, darker when pointed at) rather than the dark wooden kind.
#[derive(Component)]
pub(super) struct PaperStyle;

/// The folding sheets of the Village pane (closed until asked for, as in the browser).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Section {
    Winter = 0,
    Work = 1,
    /// Where the chosen resource comes from and where it goes (Stock pane).
    Flow = 2,
    /// The grain and firewood kept back from automatic spending (Stock pane).
    Reserves = 3,
    /// The villagers by name, to follow one (Village pane).
    Villagers = 4,
    /// The village's flag and its designer (Village pane).
    Flag = 5,
    /// Everything that can go up a tier, and what the stores can pay for now (Village pane).
    Upgrades = 6,
    /// How the village grew, day by day (Village pane).
    Growth = 7,
}
/// How many sheets there are.
pub(super) const SECTIONS: usize = 8;
#[derive(Component)]
pub(super) struct SectionBody(Section);
#[derive(Component)]
pub(super) struct SectionChevron(Section);
/// The steward's warnings (red), one a line.
#[derive(Component)]
pub(super) struct Risks;
/// The steward's report after an absence, and what happens while you are away.
#[derive(Component, Clone, Copy, PartialEq)]
pub(super) enum WatchLine {
    Report,
    Policy,
}
/// The steward's "Resume village", shown while the village is paused.
#[derive(Component)]
pub(super) struct ResumeRow;

/// The pane slot under the tabs, on paper like the browser's ledger.
pub(super) fn slot() -> Node {
    Node {
        position_type: PositionType::Absolute,
        right: Val::Px(RIGHT),
        top: Val::Px(TOP + TABS),
        bottom: Val::Px(14.0),
        width: Val::Px(WIDTH),
        max_width: Val::Percent(88.0),
        padding: UiRect::new(Val::Px(16.0), Val::Px(16.0), Val::Px(12.0), Val::Px(18.0)),
        row_gap: Val::Px(12.0),
        flex_direction: FlexDirection::Column,
        overflow: Overflow::scroll_y(),
        border: UiRect {
            left: Val::Px(1.0),
            right: Val::Px(1.0),
            bottom: Val::Px(1.0),
            top: Val::ZERO,
        },
        border_radius: BorderRadius::bottom(Val::Px(3.0)),
        display: Display::None,
        ..default()
    }
}

/// The bundle every pane in the slot starts from.
pub(super) fn pane_bundle() -> impl Bundle {
    (
        slot(),
        LedgerArea,
        LedgerScroll,
        Interaction::None,
        FocusPolicy::Block,
        BackgroundColor(PAPER),
        BorderColor::all(Color::srgba_u8(0, 0, 0, 64)),
        ZIndex(2),
    )
}

pub(super) fn heading(
    parent: &mut ChildSpawnerCommands,
    fonts: &UiFonts,
    eyebrow: &str,
    title: &str,
) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|block| {
            block.spawn((
                Text::new(eyebrow.to_uppercase()),
                TextFont::from_font_size(12.0),
                TextColor(INK_SOFT),
            ));
            block.spawn((
                Text::new(title),
                TextFont::from_font_size(26.0).with_font(fonts.display.clone()),
                TextColor(PAPER_INK),
            ));
        });
}

fn muted(parent: &mut ChildSpawnerCommands, marker: impl Bundle, text: &str) {
    parent.spawn((
        marker,
        Text::new(text),
        TextFont::from_font_size(14.0),
        TextColor(INK_SOFT),
        Node {
            flex_shrink: 0.0,
            ..default()
        },
    ));
}

fn stats(parent: &mut ChildSpawnerCommands, fonts: &UiFonts, cells: &[(Figure, &str)], size: f32) {
    parent
        .spawn((
            Node {
                flex_shrink: 0.0,
                border: UiRect::vertical(Val::Px(1.0)),
                ..default()
            },
            BorderColor::all(PAPER_EDGE),
        ))
        .with_children(|row| {
            let last = cells.len() - 1;
            for (index, (figure, label)) in cells.iter().enumerate() {
                row.spawn((
                    Node {
                        flex_grow: 1.0,
                        flex_basis: Val::ZERO,
                        min_width: Val::ZERO,
                        padding: UiRect::axes(Val::Px(4.0), Val::Px(8.0)),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        border: UiRect::right(Val::Px(if index == last { 0.0 } else { 1.0 })),
                        ..default()
                    },
                    BorderColor::all(PAPER_EDGE),
                ))
                .with_children(|cell| {
                    cell.spawn((
                        *figure,
                        Text::new("0"),
                        TextFont::from_font_size(size).with_font(fonts.roman.clone()),
                        TextColor(PAPER_INK),
                    ));
                    cell.spawn((
                        Text::new(*label),
                        TextFont::from_font_size(if size < 20.0 { 10.5 } else { 12.0 }),
                        TextColor(INK_SOFT),
                        TextLayout::justify(Justify::Center),
                    ));
                });
            }
        });
}

fn bar(parent: &mut ChildSpawnerCommands, eyebrow: &str, fill: Fill) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(3.0),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|block| {
            block.spawn((
                Text::new(eyebrow.to_uppercase()),
                TextFont::from_font_size(12.0),
                TextColor(INK_SOFT),
            ));
            block
                .spawn((
                    Node {
                        height: Val::Px(8.0),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(2.0)),
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    BorderColor::all(PAPER_EDGE),
                    BackgroundColor(PAPER_2),
                ))
                .with_child((
                    fill,
                    Node {
                        width: Val::Percent(0.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(GOLD),
                ));
        });
}

/// A small paper button with an icon, as the browser's steward buttons.
fn steward_button(
    parent: &mut ChildSpawnerCommands,
    icons: &Handle<Image>,
    icon: usize,
    label: &str,
    action: Action,
) {
    let (mut picture, size) = icon_node(icons, icon, 16.0);
    if icon >= super::HUD_ICONS {
        // (those are drawn in cream, for the dark bar)
        picture.color = PAPER_INK;
    }
    parent.spawn((
        Node {
            align_items: AlignItems::Center,
            column_gap: Val::Px(6.0),
            padding: UiRect::axes(Val::Px(9.0), Val::Px(5.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        },
        Interaction::None,
        FocusPolicy::Block,
        action,
        PaperStyle,
        crate::audio::ClickSound,
        BackgroundColor(PAPER_2),
        BorderColor::all(Color::srgb_u8(110, 85, 50)),
        children![
            (picture, size),
            (
                Text::new(label),
                TextFont::from_font_size(14.5),
                TextColor(PAPER_INK),
            )
        ],
    ));
}

/// A folding sheet: a framed header that opens and closes it, and a body filled by
/// `update_sheets`.
fn sheet(parent: &mut ChildSpawnerCommands, fonts: &UiFonts, section: Section, title: &str) {
    parent
        .spawn((
            SectionFrame(section),
            Node {
                flex_direction: FlexDirection::Column,
                flex_shrink: 0.0,
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..default()
            },
            BorderColor::all(PAPER_EDGE),
            BackgroundColor(Color::srgba_u8(255, 250, 235, 70)),
        ))
        .with_children(|frame| {
            frame.spawn((
                Node {
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(12.0)),
                    ..default()
                },
                Interaction::None,
                FocusPolicy::Block,
                Action::Section(section, false),
                crate::audio::ClickSound,
                children![
                    (
                        Text::new(title),
                        TextFont::from_font_size(17.0).with_font(fonts.display.clone()),
                        TextColor(PAPER_INK),
                        Node {
                            flex_grow: 1.0,
                            ..default()
                        },
                    ),
                    (
                        SectionChevron(section),
                        Text::new("▸"),
                        TextFont::from_font_size(13.0).with_font(fonts.symbols.clone()),
                        TextColor(INK_SOFT),
                    )
                ],
            ));
            frame.spawn((
                SectionBody(section),
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(7.0),
                    padding: UiRect::new(Val::Px(12.0), Val::Px(12.0), Val::ZERO, Val::Px(12.0)),
                    display: Display::None,
                    ..default()
                },
            ));
        });
}

pub(super) fn layout(
    commands: &mut Commands,
    fonts: &UiFonts,
    icons: &Handle<Image>,
    definitions: &[super::Definition],
) {
    commands
        .spawn((
            TabBar,
            LedgerArea,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(WOOD_2),
            BorderColor::all(DEEP_GOLD),
            ZIndex(2),
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(RIGHT),
                top: Val::Px(TOP),
                width: Val::Px(WIDTH),
                max_width: Val::Percent(88.0),
                height: Val::Px(TABS),
                border: UiRect::bottom(Val::Px(2.0)),
                border_radius: BorderRadius::top(Val::Px(3.0)),
                overflow: Overflow::clip(),
                ..default()
            },
        ))
        .with_children(|tabs| {
            for (pane, label) in TAB_LIST {
                tabs.spawn((
                    Node {
                        flex_grow: 1.0,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        border: UiRect::bottom(Val::Px(3.0)),
                        ..default()
                    },
                    Interaction::None,
                    FocusPolicy::Block,
                    Action::Pane(pane),
                    Tab,
                    crate::audio::ClickSound,
                    BackgroundColor(Color::NONE),
                    BorderColor::all(Color::NONE),
                    children![(
                        TabLabel(pane),
                        Text::new(label),
                        TextFont::from_font_size(12.5).with_font(fonts.display.clone()),
                        TextColor(TAB_INK),
                    )],
                ))
                .with_children(|tab| {
                    if pane == Pane::Build {
                        tab.spawn((
                            super::growth_tree::NewDot,
                            BackgroundColor(GOLD),
                            Node {
                                position_type: PositionType::Absolute,
                                right: Val::Px(5.0),
                                top: Val::Px(7.0),
                                width: Val::Px(7.0),
                                height: Val::Px(7.0),
                                border_radius: BorderRadius::MAX,
                                display: Display::None,
                                ..default()
                            },
                        ));
                    }
                });
            }
            tabs.spawn((
                Node {
                    width: Val::Px(26.0),
                    flex_shrink: 0.0,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                Interaction::None,
                FocusPolicy::Block,
                Action::HideLedger,
                crate::audio::ClickSound,
                BackgroundColor(Color::NONE),
                children![(
                    Text::new("›"),
                    TextFont::from_font_size(20.0),
                    TextColor(TAB_INK),
                )],
            ));
        });
    commands.spawn((
        Reopen,
        LedgerArea,
        Interaction::None,
        FocusPolicy::Block,
        Action::ShowLedger,
        crate::audio::ClickSound,
        BackgroundColor(WOOD_2),
        BorderColor::all(Color::srgb_u8(107, 85, 54)),
        ZIndex(2),
        Node {
            position_type: PositionType::Absolute,
            right: Val::ZERO,
            top: Val::Px(TOP + TABS),
            width: Val::Px(30.0),
            height: Val::Px(64.0),
            border: UiRect::new(Val::Px(1.0), Val::ZERO, Val::Px(1.0), Val::Px(1.0)),
            border_radius: BorderRadius::left(Val::Px(4.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            display: Display::None,
            ..default()
        },
        children![(
            Text::new("‹"),
            TextFont::from_font_size(20.0),
            TextColor(GOLD)
        )],
    ));

    commands
        .spawn((PaneRoot(Pane::Village), pane_bundle()))
        .with_children(|pane| {
            heading(pane, fonts, "Your settlement", "The Village");
            card(pane, fonts, "Stores and warnings", |body| supplies(body, icons));
            card(pane, fonts, "People", |body| {
                stats(
                    body,
                    fonts,
                    &[
                        (Figure::Villagers, "Villagers"),
                        (Figure::Housing, "Room for"),
                        (Figure::Workforce, "Workforce"),
                        (Figure::Sick, "Sick"),
                    ],
                    19.0,
                );
                stats(
                    body,
                    fonts,
                    &[
                        (Figure::Born, "Born"),
                        (Figure::Arrived, "Arrived"),
                        (Figure::Died, "Died"),
                        (Figure::Unburied, "Unburied"),
                    ],
                    19.0,
                );
                stats(
                    body,
                    fonts,
                    &[
                        (Figure::Graves, "Grave plots"),
                        (Figure::Beds, "Hospital beds"),
                        (Figure::Devotion, "Devotion"),
                    ],
                    19.0,
                );
                muted(body, Figure::Care, "");
            });
            card(pane, fonts, "Room", |body| {
                bar(body, "Housing used", Fill::Housing);
                bar(body, "Storage (per resource)", Fill::Storage);
                muted(body, Figure::Storage, "");
                stats(
                    body,
                    fonts,
                    &[(Figure::Buildings, "Buildings"), (Figure::Radius, "Border radius")],
                    19.0,
                );
            });
            sheet(pane, fonts, Section::Upgrades, "Upgrades");
            sheet(pane, fonts, Section::Work, "Workers");
            sheet(pane, fonts, Section::Winter, "Winter");
            sheet(pane, fonts, Section::Villagers, "Villagers");
            sheet(pane, fonts, Section::Growth, "How the village grew");
            sheet(pane, fonts, Section::Flag, "Your flag");
            card(pane, fonts, "While you are away", |body| {
                choice(
                    body,
                    &[
                        ("The village waits".into(), Action::StewardMode(false), false),
                        ("The steward minds it".into(), Action::StewardMode(true), false),
                    ],
                );
                muted(body, WatchLine::Policy, "");
            });
            card(pane, fonts, "Chronicle", |body| {
                body.spawn((
                    ChronicleList,
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(4.0),
                        flex_shrink: 0.0,
                        ..default()
                    },
                ));
            });
        });

    commands
        .spawn((PaneRoot(Pane::Stock), pane_bundle()))
        .with_children(|pane| {
            heading(pane, fonts, "Warehouse", "Stock & Industry");
            sheet(pane, fonts, Section::Flow, "Where it comes from, where it goes");
            sheet(pane, fonts, Section::Reserves, "Stock reserves");
            muted(pane, (), "Click a resource to see what makes and uses it.");
            for (group, goods) in GOODS {
                pane.spawn((
                    StockGroup(goods),
                    Node { flex_direction: FlexDirection::Column, flex_shrink: 0.0, ..default() },
                ))
                .with_children(|parent| {
                    card(parent, fonts, group, |table| {
                        for &index in goods {
                            stock_row(table, fonts, icons, index);
                        }
                    });
                });
            }
            card(pane, fonts, "What is made of what", |body| {
                for definition in definitions.iter().filter(|definition| definition.cycle > 0) {
                    chain_row(body, icons, definition);
                }
            });
            muted(
                pane,
                (),
                "Mines and quarries must stand beside a deposit: press V to reveal them. Rates are per day, without one-off gains and spending.",
            );
        });
}

fn stock_row(table: &mut ChildSpawnerCommands, fonts: &UiFonts, icons: &Handle<Image>, index: usize) {
    table
        .spawn((
            StockRow(index),
            Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                padding: UiRect::axes(Val::Px(3.0), Val::Px(2.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..default()
            },
            Interaction::None,
            FocusPolicy::Block,
            Action::Flow(index),
            crate::audio::ClickSound,
            BackgroundColor(Color::NONE),
        ))
        .with_children(|row| {
            row.spawn(icon_node(icons, super::good_icon(index), 18.0));
            row.spawn((
                Text::new(RESOURCES[index]),
                TextFont::from_font_size(16.0).with_font(fonts.roman.clone()),
                TextColor(PAPER_INK),
                Node { flex_grow: 1.0, ..default() },
            ));
            row.spawn((
                StockCell(index),
                Text::new("0"),
                TextFont::from_font_size(14.5),
                TextColor(PAPER_INK),
                TextLayout::justify(Justify::Right),
                Node { width: Val::Px(56.0), ..default() },
            ));
            row.spawn((
                RateCell(index),
                Text::new("–"),
                TextFont::from_font_size(14.5),
                TextColor(PAPER_INK),
                TextLayout::justify(Justify::Right),
                Node { width: Val::Px(84.0), ..default() },
            ));
        });
}

/// "wood › Sawmill › planks", in pictures: the name says who does the work.
fn chain_row(body: &mut ChildSpawnerCommands, icons: &Handle<Image>, definition: &super::Definition) {
    let recipes = [
        Some((&definition.inputs, &definition.outputs)),
        definition.alternate_recipe.as_ref().map(|recipe| (&recipe.inputs, &recipe.outputs)),
    ];
    for (inputs, outputs) in recipes.into_iter().flatten() {
        body.spawn((
            ChainRow(definition.id),
            Node { align_items: AlignItems::Center, column_gap: Val::Px(6.0), flex_shrink: 0.0, ..default() },
        ))
        .with_children(|row| {
            let goods = |row: &mut ChildSpawnerCommands, goods: &[(usize, i32)], side: JustifyContent| {
                row.spawn(Node {
                    width: Val::Px(74.0),
                    justify_content: side,
                    column_gap: Val::Px(6.0),
                    ..default()
                })
                .with_children(|side| {
                    for &(good, count) in goods {
                        super::amount(side, icons, good, count);
                    }
                });
            };
            let arrow = |row: &mut ChildSpawnerCommands| {
                row.spawn((Text::new("›"), TextFont::from_font_size(15.0), TextColor(INK_SOFT)));
            };
            goods(row, inputs, JustifyContent::End);
            arrow(row);
            row.spawn(icon_node(icons, super::building_icon(definition.id), 18.0));
            row.spawn((
                Text::new(definition.name.clone()),
                TextFont::from_font_size(14.5),
                TextColor(PAPER_INK),
                Node { width: Val::Px(118.0), ..default() },
            ));
            arrow(row);
            goods(row, outputs, JustifyContent::Start);
        });
    }
}

/// How far outside its list an entry is hidden, in logical pixels: a list that scrolls has its entries ready.
const BESIDE: f32 = 260.0;

/// Hidden by `rest_out_of_view`, which also shows it again.
#[derive(Component)]
pub(super) struct OutOfView;

/// Bevy prepares every letter of an open list for drawing in every frame, also of what is scrolled out of it. In the list
/// of buildings that is nearly all, so what is out of view is hidden. It keeps its place.
pub(super) fn rest_out_of_view(
    mut commands: Commands,
    lists: Query<(&ComputedNode, &UiGlobalTransform, &Children, &InheritedVisibility), With<LedgerScroll>>,
    mut entries: Query<(&ComputedNode, &UiGlobalTransform, &mut Visibility, Has<OutOfView>), With<Node>>,
) {
    for (list, place, children, shown) in &lists {
        if !shown.get() || list.is_empty() {
            continue;
        }
        let reach = list.size().y * 0.5 + BESIDE / list.inverse_scale_factor();
        for child in children {
            let Ok((entry, at, mut visibility, resting)) = entries.get_mut(*child) else { continue };
            let away = (at.translation.y - place.translation.y).abs() - entry.size().y * 0.5;
            let out = !entry.is_empty() && away > reach;
            if out && !resting && *visibility == Visibility::Inherited {
                *visibility = Visibility::Hidden;
                commands.entity(*child).insert(OutOfView);
            } else if !out && resting {
                *visibility = Visibility::Inherited;
                commands.entity(*child).remove::<OutOfView>();
            }
        }
    }
}

/// A folding sheet as a whole.
#[derive(Component)]
pub(super) struct SectionFrame(Section);

/// Brings a sheet that was just opened to the top of its page.
pub(super) fn scroll_to_section(
    mut menu: ResMut<ConstructionMenu>,
    frames: Query<(&SectionFrame, &ComputedNode, &UiGlobalTransform, &ChildOf)>,
    mut pages: Query<(&mut ScrollPosition, &ComputedNode, &UiGlobalTransform), With<LedgerScroll>>,
) {
    let Some((section, frames_left)) = menu.scroll_to else { return };
    menu.bypass_change_detection().scroll_to = (frames_left > 0).then(|| (section, frames_left - 1));
    if frames_left > 0 {
        return;
    }
    let Some((_, node, place, parent)) = frames.iter().find(|(frame, ..)| frame.0 == section) else { return };
    let Ok((mut position, page, middle)) = pages.get_mut(parent.parent()) else { return };
    let top = |node: &ComputedNode, place: &UiGlobalTransform| place.translation.y - node.size().y * 0.5;
    let down = (top(node, place) - top(page, middle)) * page.inverse_scale_factor() - 12.0;
    let most = ((page.content_size().y - page.size().y) * page.inverse_scale_factor()).max(0.0);
    position.0.y = (position.0.y + down).clamp(0.0, most);
}

/// Shows the goods and the workshops that the village knows.
#[allow(clippy::type_complexity)]
pub(super) fn known_goods(
    session: Option<NonSend<crate::session::Session>>,
    mut parts: Query<
        (Option<&StockGroup>, Option<&StockRow>, Option<&ChainRow>, &mut Node),
        Or<(With<StockGroup>, With<StockRow>, With<ChainRow>)>,
    >,
    mut seen: Local<Option<u64>>,
) {
    let Some(session) = session else { return };
    let discovery = session.discovery();
    if seen.replace(discovery.revision()) == Some(discovery.revision()) {
        return;
    }
    for (group, row, chain, mut node) in &mut parts {
        let known = group.is_none_or(|group| group.0.iter().any(|&good| discovery.knows_good(good)))
            && row.is_none_or(|row| discovery.knows_good(row.0))
            && chain.is_none_or(|chain| discovery.knows(chain.0));
        node.display = if known { Display::Flex } else { Display::None };
    }
}

/// What the stores hold out for, what is wrong, and where to see more of it.
fn supplies(body: &mut ChildSpawnerCommands, icons: &Handle<Image>) {
    let line = |marker: Figure| {
        (
            marker,
            Text::new(""),
            TextFont::from_font_size(15.0),
            TextColor(PAPER_INK),
            Node { flex_shrink: 0.0, ..default() },
        )
    };
    body.spawn(line(Figure::Stores));
    body.spawn((
        Risks,
        Text::new(""),
        TextFont::from_font_size(14.5),
        TextColor(BAD),
        Node { flex_shrink: 0.0, display: Display::None, ..default() },
    ));
    body.spawn((
        WatchLine::Report,
        Text::new(""),
        TextFont::from_font_size(14.5),
        TextColor(PAPER_INK),
        Node { flex_shrink: 0.0, display: Display::None, ..default() },
    ));
    body.spawn((ResumeRow, Node { flex_shrink: 0.0, display: Display::None, ..default() }))
        .with_children(|row| {
            let play = super::HUD_ICONS + 5;
            steward_button(row, icons, play, "Resume village", Action::Playback(1));
        });
    muted(body, Figure::Food, "");
    body.spawn(super::page::chips()).with_children(|row| {
        for (icon, label, action) in [
            (10, "Food supply", Action::Pane(Pane::Stock)),
            (0, "Winter supplies", Action::Section(Section::Winter, true)),
            (11, "Workers", Action::Section(Section::Work, true)),
        ] {
            steward_button(row, icons, BUILDING_ICONS + icon, label, action);
        }
        let hidden = || Node { display: Display::None, ..default() };
        row.spawn((super::market::VisitButton, hidden())).with_children(|visit| {
            steward_button(visit, icons, BUILDING_ICONS + 8, "Visit market", Action::VisitMarket);
        });
        row.spawn((super::market::RuinButton, hidden())).with_children(|find| {
            steward_button(find, icons, BUILDING_ICONS + 11, "Find a ruin", Action::FindRuin);
        });
    });
}

/// The steady net change per day of each resource over the last day, without one-off gains and
/// spending (the browser's `steadyRate`, flowrate.ts). `flat` is `World::ledger_flat`:
/// `[ticks covered, building kinds, extra categories]`, then `[category, resource, gained, lost]`.
pub(crate) fn steady_rates(flat: &[i32], extras: &[&str], resources: usize) -> Vec<i32> {
    const MIN_TICKS: i32 = 30;
    let mut net = vec![0i64; resources];
    let (Some(&covered), Some(&kinds)) = (flat.first(), flat.get(1)) else {
        return vec![0; resources];
    };
    for line in flat.get(3..).unwrap_or_default().chunks_exact(4) {
        let (category, resource) = (line[0], line[1] as usize);
        let one_off = category >= kinds
            && matches!(
                extras.get((category - kinds) as usize).copied(),
                Some("orders" | "other")
            );
        if !one_off && let Some(total) = net.get_mut(resource) {
            *total += i64::from(line[2]) - i64::from(line[3]);
        }
    }
    net.into_iter()
        .map(|total| {
            if covered < MIN_TICKS {
                0
            } else {
                (total as f64 * game_core::DAY as f64 / f64::from(covered)).round() as i32
            }
        })
        .collect()
}

pub(super) fn food_reserve_text(days: f64) -> String {
    if days < 0.0 {
        return "There is no food demand at the current headcount.".into();
    }
    if days == 0.0 {
        return "The food reserve is empty.".into();
    }
    let span = if days < 0.1 {
        "less than a tenth of a day".into()
    } else if days == 1.0 {
        "about one day".into()
    } else if days < 10.0 {
        format!("about {days:.1} days")
    } else {
        format!("about {} days", days.round())
    };
    format!("Food in store covers {span} at the current appetite without new supplies.")
}

/// Shows the tabs and the chosen pane, and the reopen handle while the ledger is folded away.
#[allow(clippy::type_complexity)]
pub(super) fn update_tabs(
    menu: Res<ConstructionMenu>,
    mut bar: Query<&mut Node, (With<TabBar>, Without<Reopen>, Without<PaneRoot>)>,
    mut reopen: Query<&mut Node, (With<Reopen>, Without<TabBar>, Without<PaneRoot>)>,
    mut panes: Query<(&PaneRoot, &mut Node), (Without<TabBar>, Without<Reopen>)>,
    mut labels: Query<(&TabLabel, &mut TextColor)>,
    mut tabs: Query<
        (
            &Action,
            &Interaction,
            &mut BackgroundColor,
            &mut BorderColor,
            &mut Node,
        ),
        (With<Tab>, Without<TabBar>, Without<Reopen>, Without<PaneRoot>),
    >,
    session: Option<NonSend<crate::session::Session>>,
) {
    if menu.is_changed() {
        let show = |visible: bool| {
            if visible {
                Display::Flex
            } else {
                Display::None
            }
        };
        for mut node in &mut bar {
            node.display = show(menu.shown);
        }
        for mut node in &mut reopen {
            node.display = show(!menu.shown);
        }
        for (pane, mut node) in &mut panes {
            node.display = show(menu.shown && menu.pane == pane.0);
        }
        for (label, mut colour) in &mut labels {
            colour.0 = if menu.pane == label.0 { GOLD } else { TAB_INK };
        }
    }
    for (action, interaction, mut background, mut border, mut node) in &mut tabs {
        let Action::Pane(pane) = action else { continue };
        // (a page comes with what it is about)
        let known = session.as_ref().is_none_or(|session| session.discovery().knows_page(*pane));
        let display = if known { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
        let on = *pane == menu.pane;
        let next = if on || *interaction != Interaction::None {
            WOOD_3
        } else {
            Color::NONE
        };
        if background.0 != next {
            background.0 = next;
        }
        let edge = if on { GOLD } else { Color::NONE };
        if border.top != edge {
            *border = BorderColor::all(edge);
        }
    }
}

/// Keeps the figures, bars, stock table and chronicle of the Village and Stock panes current.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update_panes(
    mut commands: Commands,
    menu: Res<ConstructionMenu>,
    session: Option<NonSend<Session>>,
    news: Option<Res<News>>,
    mut figures: Query<(&Figure, &mut Text)>,
    mut fills: Query<(&Fill, &mut Node, &mut BackgroundColor)>,
    mut stock: Query<(&StockCell, &mut Text), Without<Figure>>,
    mut rates: Query<(&RateCell, &mut Text, &mut TextColor), (Without<Figure>, Without<StockCell>)>,
    chronicle: Query<Entity, With<ChronicleList>>,
    fonts: Res<UiFonts>,
    mut seen: Local<(Option<(u64, Pane)>, Option<u64>)>,
) {
    let Some(session) = session.filter(|_| menu.shown) else {
        return;
    };
    if !matches!(menu.pane, Pane::Village | Pane::Stock) {
        seen.0 = None;
        return;
    }
    let world = session.world();
    let key = (session.revision(), menu.pane);
    if seen.0 != Some(key) {
        seen.0 = Some(key);
        let stocks = world.stocks();
        let storage = world.storage().max(1);
        let vitals = world.vitals();
        let vital = |index: usize| vitals.get(index).copied().unwrap_or(0);
        let died: u32 = (4..=8).map(vital).sum();
        for (figure, mut text) in &mut figures {
            let value = match figure {
                Figure::Villagers => world.population().to_string(),
                Figure::Housing => world.capacity().to_string(),
                Figure::Sick => world.sick().to_string(),
                Figure::Workforce => {
                    if world.jobs() > 0 {
                        format!("{}%", world.efficiency())
                    } else {
                        "–".into()
                    }
                }
                Figure::Buildings => world.building_count().to_string(),
                Figure::Radius => world.build_radius().to_string(),
                Figure::Food => food_reserve_text(world.food_reserve_days()),
                Figure::Born => vital(0).to_string(),
                Figure::Arrived => vital(1).to_string(),
                Figure::Died => died.to_string(),
                Figure::Unburied => vital(9).to_string(),
                Figure::Graves => format!("{}/{}", vital(12), vital(11)),
                Figure::Beds => world.hospital_beds().to_string(),
                Figure::Devotion => world.devotion().to_string(),
                Figure::Care => {
                    let advice = if vital(9) >= 3 {
                        "Unburied dead spread sickness: build a Graveyard or a Chapel."
                    } else if vital(11) == 0 {
                        "No graveyard yet: only a few can be buried in the fields each day."
                    } else {
                        "A Hospital cures the sick; a Chapel holds a service every seventh day."
                    };
                    format!(
                        "Deaths: {} of old age, {} plague, {} hunger, {} cold, {} in battle. {} have been laid to rest. {advice}",
                        vital(4),
                        vital(5),
                        vital(6),
                        vital(7),
                        vital(8),
                        vital(10)
                    )
                }
                Figure::Stores => crate::village_report::stores_line(&world.steward_status()),
                Figure::Storage => format!(
                    "Each resource holds up to {storage}. Upgrade the Town Hall to store more."
                ),
            };
            if text.0 != value {
                text.0 = value;
            }
        }
        let fullest = stocks.iter().copied().max().unwrap_or(0);
        for (fill, mut node, mut colour) in &mut fills {
            let (share, red) = match fill {
                Fill::Housing => (
                    world.population() as f32 / world.capacity().max(1) as f32,
                    false,
                ),
                Fill::Storage => (
                    fullest as f32 / storage as f32,
                    fullest as f32 >= storage as f32 * 0.95,
                ),
            };
            node.width = Val::Percent((share * 100.0).clamp(0.0, 100.0));
            colour.0 = if red { BAD } else { GOLD };
        }
        if menu.pane == Pane::Stock {
            for (cell, mut text) in &mut stock {
                let value = stocks.get(cell.0).copied().unwrap_or(0).to_string();
                if text.0 != value {
                    text.0 = value;
                }
            }
            let names = game_core::ledger_extra_names();
            let extras: Vec<&str> = names.split(',').collect();
            let steady = steady_rates(&world.ledger_flat(), &extras, RESOURCES.len());
            for (cell, mut text, mut colour) in &mut rates {
                let rate = steady.get(cell.0).copied().unwrap_or(0);
                let value = match rate {
                    0 => "–".to_string(),
                    rate if rate > 0 => format!("+{rate}/day"),
                    rate => format!("−{}/day", -rate),
                };
                if text.0 != value {
                    text.0 = value;
                }
                colour.0 = match rate.signum() {
                    1 => GOOD,
                    -1 => BAD,
                    _ => PAPER_INK,
                };
            }
        }
    }
    let Some(news) = news else { return };
    let state = news.revision() * 2 + u64::from(crate::dutch::on());
    if menu.pane != Pane::Village || seen.1 == Some(state) {
        return;
    }
    seen.1 = Some(state);
    let Ok(list) = chronicle.single() else { return };
    commands.entity(list).despawn_children().with_children(|list| {
        if news.chronicle.is_empty() {
            list.spawn((
                Text::new("Day 1 · Your people have arrived. Build houses and farms, and find stone, clay, iron and gold nearby."),
                TextFont::from_font_size(14.0),
                TextColor(PAPER_INK),
            ));
        }
        super::bell::write(list, &fonts, news.chronicle.iter(), 40, Some(world.map_seed()));
    });
}

/// The icon atlas, for the parts of the ledger that are rebuilt as the village changes.
#[derive(Resource)]
pub(crate) struct IconAtlas(pub(crate) Handle<Image>);

/// Opens and closes the Village pane's sheets and fills the open ones, the steward's warnings
/// too. A sheet is rebuilt only when what it says changed, so its buttons keep their hover.
#[allow(clippy::type_complexity)]
pub(super) fn update_sheets(
    mut commands: Commands,
    menu: Res<ConstructionMenu>,
    session: Option<NonSend<Session>>,
    fonts: Res<UiFonts>,
    atlas: Option<Res<IconAtlas>>,
    mut bodies: Query<(Entity, &SectionBody, &mut Node), Without<Risks>>,
    mut chevrons: Query<(&SectionChevron, &mut Text), Without<Risks>>,
    mut risks: Query<(&mut Text, &mut Node), With<Risks>>,
    mut seen: Local<[String; SECTIONS + 1]>,
    roster: Res<crate::villagers::Roster>,
    mut pictures: crate::building_pictures::Pictures,
    mut resume: Query<&mut Node, (With<ResumeRow>, Without<SectionBody>, Without<Risks>)>,
    (watch, mut watch_lines): (
        Res<crate::steward::Watch>,
        Query<
            (&mut Text, &mut Node, &WatchLine),
            (
                Without<Risks>,
                Without<SectionBody>,
                Without<ResumeRow>,
                Without<SectionChevron>,
            ),
        >,
    ),
) {
    let (Some(session), Some(atlas)) = (session, atlas) else {
        return;
    };
    if !menu.shown || !matches!(menu.pane, Pane::Village | Pane::Stock) {
        *seen = Default::default();
        return;
    }
    let paused = !session.is_running() && !session.world().battle_active();
    for mut node in &mut resume {
        let display = if paused { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
    for (mut text, mut node, line) in &mut watch_lines {
        let value = match line {
            WatchLine::Report => watch.report_line().unwrap_or_default(),
            WatchLine::Policy => watch.policy().to_string(),
        };
        let display = if value.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
        if node.display != display {
            node.display = display;
        }
        if text.0 != value {
            text.0 = value;
        }
    }
    let world = session.world();
    let status = world.steward_status();
    let warnings = crate::village_report::risks(status.first().copied().unwrap_or(0)).join("\n");
    if seen[SECTIONS] != warnings {
        for (mut text, mut node) in &mut risks {
            node.display = if warnings.is_empty() {
                Display::None
            } else {
                Display::Flex
            };
            text.0 = warnings.clone();
        }
        seen[SECTIONS] = warnings;
    }
    for (chevron, mut text) in &mut chevrons {
        let mark = if menu.sections[chevron.0 as usize] {
            "▾"
        } else {
            "▸"
        };
        if text.0 != mark {
            text.0 = mark.into();
        }
    }
    for (entity, body, mut node) in &mut bodies {
        let open = menu.sections[body.0 as usize];
        let display = if open { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
        let slot = &mut seen[body.0 as usize];
        if !open {
            slot.clear();
            continue;
        }
        match body.0 {
            Section::Winter => {
                let days = world.food_reserve_days();
                let reserves = world.reserves();
                let lines = crate::village_report::winter_lines(
                    &world.winter_numbers(),
                    world.population(),
                    world.season(),
                    (food_reserve_text(days), days == 0.0),
                    (
                        reserves.first().copied().unwrap_or(0),
                        reserves.get(1).copied().unwrap_or(0),
                    ),
                );
                let signature = format!("{lines:?}");
                if *slot == signature {
                    continue;
                }
                *slot = signature;
                commands
                    .entity(entity)
                    .despawn_children()
                    .with_children(|sheet| {
                        for line in lines {
                            sheet
                                .spawn(Node {
                                    flex_direction: FlexDirection::Column,
                                    row_gap: Val::Px(2.0),
                                    ..default()
                                })
                                .with_children(|row| {
                                    row.spawn((
                                        Text::new(line.title),
                                        TextFont::from_font_size(15.0)
                                            .with_font(fonts.roman.clone()),
                                        TextColor(match line.tone {
                                            crate::village_report::Tone::Good => GOOD,
                                            crate::village_report::Tone::Bad => BAD,
                                            crate::village_report::Tone::Plain => PAPER_INK,
                                        }),
                                    ));
                                    row.spawn((
                                        Text::new(line.text),
                                        TextFont::from_font_size(13.0),
                                        TextColor(INK_SOFT),
                                    ));
                                });
                        }
                    });
            }
            Section::Upgrades => {
                let stocks = world.stocks();
                let rows = crate::upgrades::overview(
                    &world.buildings_flat(),
                    &stocks,
                    &world.house_needs(),
                    |index| !world.construction_status(index).is_empty(),
                    game_core::max_tier,
                    crate::upgrades::cost,
                );
                let short: Vec<_> = rows
                    .iter()
                    .map(|row| crate::upgrades::short(&row.cost, &stocks))
                    .collect();
                let signature = format!("{rows:?}{short:?}{}", world.battle_active());
                if *slot == signature {
                    continue;
                }
                *slot = signature;
                commands
                    .entity(entity)
                    .despawn_children()
                    .with_children(|sheet| {
                        upgrade_sheet(sheet, &fonts, &atlas.0, &mut pictures, &rows, &short, world.battle_active());
                    });
            }
            Section::Flow => {
                let resource = menu.flow_resource;
                let flow = super::topbar::flow_of(&world.ledger_flat(), resource);
                let stored = super::topbar::amount(resource, &world.stocks());
                let storage = world.storage();
                let names = game_core::ledger_extra_names();
                let extras: Vec<&str> = names.split(',').collect();
                let steady = super::topbar::rates(world)[resource];
                let flat = world.buildings_flat();
                let label = |category: i32| -> String {
                    if category < flow.kinds {
                        let count = flat
                            .chunks_exact(10)
                            .filter(|building| building[0] as i32 == category)
                            .count();
                        let name = menu
                            .definitions
                            .get(category as usize)
                            .map_or("?", |definition| definition.name.as_str());
                        if count > 1 {
                            format!("{name} × {count}")
                        } else {
                            name.to_string()
                        }
                    } else {
                        let key = extras
                            .get((category - flow.kinds) as usize)
                            .copied()
                            .unwrap_or("other");
                        crate::village_report::extra_label(key).to_string()
                    }
                };
                let sources: Vec<(String, i32)> =
                    flow.sources.iter().map(|&(c, n)| (label(c), n)).collect();
                let sinks: Vec<(String, i32)> =
                    flow.sinks.iter().map(|&(c, n)| (label(c), n)).collect();
                let reserve = (
                    (world.food_reserve_days() * 10.0).round() / 10.0,
                    world.reserves().first().copied().unwrap_or(0),
                );
                let signature =
                    format!("{resource}{stored}{storage}{steady}{flow:?}{sources:?}{reserve:?}");
                if *slot == signature {
                    continue;
                }
                *slot = signature;
                let icons = atlas.0.clone();
                commands
                    .entity(entity)
                    .despawn_children()
                    .with_children(|sheet| {
                        flow_sheet(
                            sheet, &fonts, &icons, resource, stored, storage, steady, &flow,
                            &sources, &sinks, reserve,
                        );
                    });
            }
            Section::Reserves => {
                let reserves = world.reserves();
                let stocks = world.stocks();
                let (grain, wood) = (
                    reserves.first().copied().unwrap_or(0),
                    reserves.get(1).copied().unwrap_or(0),
                );
                let (grain_stock, wood_stock) = (
                    stocks.get(10).copied().unwrap_or(0),
                    stocks.first().copied().unwrap_or(0),
                );
                let signature = format!("{grain} {wood} {grain_stock} {wood_stock}");
                if *slot == signature {
                    continue;
                }
                *slot = signature;
                let icons = atlas.0.clone();
                commands.entity(entity).despawn_children().with_children(|sheet| {
                    sheet.spawn((
                        Text::new("Workplaces, ports and automatic repairs spend only the surplus. Villagers can still eat the grain and burn the wood for heat. You can spend either with a direct order."),
                        TextFont::from_font_size(13.0),
                        TextColor(INK_SOFT),
                    ));
                    for (resource, name, kept, wood_row) in
                        [(10, "Grain", grain, false), (0, "Firewood", wood, true)]
                    {
                        sheet
                            .spawn(Node {
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(5.0),
                                ..default()
                            })
                            .with_children(|row| {
                                row.spawn(icon_node(&icons, super::good_icon(resource), 18.0));
                                row.spawn((
                                    Text::new(format!("{name} kept: {kept}")),
                                    TextFont::from_font_size(15.0).with_font(fonts.roman.clone()),
                                    TextColor(PAPER_INK),
                                    Node {
                                        flex_grow: 1.0,
                                        ..default()
                                    },
                                ));
                                for (label, delta) in
                                    [("−50", -50), ("−10", -10), ("+10", 10), ("+50", 50)]
                                {
                                    button(
                                        row,
                                        label.into(),
                                        Action::Reserve {
                                            wood: wood_row,
                                            delta,
                                        },
                                    );
                                }
                            });
                    }
                    sheet.spawn((
                        Text::new(format!(
                            "In store now · {grain_stock} grain · {wood_stock} wood. Set a reserve to zero to turn off its limit."
                        )),
                        TextFont::from_font_size(13.0),
                        TextColor(INK_SOFT),
                    ));
                });
            }
            Section::Villagers => {
                let following = roster.following().map(str::to_string);
                let signature = format!(
                    "{:?}{}{following:?}{}{}",
                    roster.rows, roster.sheltering, menu.villager_query, menu.villager_typing
                );
                if *slot == signature {
                    continue;
                }
                *slot = signature;
                let rows: Vec<(u32, String, String)> = roster
                    .rows
                    .iter()
                    .map(|row| {
                        let work = row.job.map(str::to_string).unwrap_or_else(|| {
                            if row.kind == 15 {
                                "Village resident".into()
                            } else {
                                menu.definitions
                                    .iter()
                                    .find(|definition| definition.id == row.kind)
                                    .map_or_else(|| "Village resident".into(), |d| d.name.clone())
                            }
                        });
                        let work = if row.ill { format!("{work} · ill") } else { work };
                        (row.id, row.name.clone(), work)
                    })
                    .collect();
                let sheltering = roster.sheltering;
                let search = (menu.villager_query.clone(), menu.villager_typing);
                commands
                    .entity(entity)
                    .despawn_children()
                    .with_children(|sheet| {
                        villager_sheet(
                            sheet,
                            &fonts,
                            &rows,
                            sheltering,
                            following.as_deref(),
                            &search,
                        );
                    });
            }
            Section::Growth => {
                let days = session.register().days();
                let signature = format!("{}{:?}", days.len(), days.last());
                if *slot == signature {
                    continue;
                }
                *slot = signature;
                commands
                    .entity(entity)
                    .despawn_children()
                    .with_children(|sheet| crate::growth::sheet(sheet, &fonts, days));
            }
            Section::Flag => {
                let flag = session.flag();
                let signature = format!("{flag:?}");
                if *slot == signature {
                    continue;
                }
                *slot = signature;
                let picture = pictures.images.add(crate::flag::image(flag, 168, 108));
                commands
                    .entity(entity)
                    .despawn_children()
                    .with_children(|sheet| flag_sheet(sheet, flag, picture));
            }
            Section::Work => {
                let totals = crate::village_report::Totals::parse(&world.staffing_totals());
                let rows = crate::village_report::work_rows(
                    &world.staffing_flat(),
                    &world.buildings_flat(),
                );
                let produces = |kind: u8| {
                    menu.definitions
                        .iter()
                        .find(|definition| definition.id == kind)
                        .is_some_and(|definition| definition.cycle > 0)
                };
                let (filter, sort) = (menu.work_filter, menu.work_sort);
                let groups = crate::village_report::work_groups(&rows, filter, sort, produces);
                let ledger = world.ledger_flat();
                let outputs: Vec<_> = groups
                    .iter()
                    .map(|(group, _)| crate::village_report::kind_outputs(&ledger, group.kind))
                    .collect();
                // (with a filter somebody looks for certain ones: then they are all there)
                let folded: Vec<Option<bool>> = groups
                    .iter()
                    .map(|(group, rows)| (filter == 0 && rows.len() > MANY_WORKPLACES).then(|| !menu.work_open.contains(&group.kind)))
                    .collect();
                let signature = format!("{totals:?}{groups:?}{outputs:?}{filter}{sort}{folded:?}");
                if *slot == signature {
                    continue;
                }
                *slot = signature;
                let producing: Vec<bool> = groups
                    .iter()
                    .map(|(group, _)| produces(group.kind))
                    .collect();
                let any = !rows.is_empty();
                let names: Vec<String> = groups
                    .iter()
                    .map(|(group, _)| {
                        menu.definitions
                            .iter()
                            .find(|definition| definition.id == group.kind)
                            .map_or_else(|| "?".into(), |definition| definition.name.clone())
                    })
                    .collect();
                let icons = atlas.0.clone();
                commands
                    .entity(entity)
                    .despawn_children()
                    .with_children(|sheet| {
                        work_sheet(
                            sheet,
                            &fonts,
                            &icons,
                            totals,
                            &groups,
                            &names,
                            &outputs,
                            (any, &producing, &folded),
                        );
                    });
            }
        }
    }
}

/// The flag designer (flagdesigner.ts): the flag, its pattern and emblem, three colours, the
/// roof tiles, and a random flag.
fn flag_sheet(sheet: &mut ChildSpawnerCommands, flag: crate::flag::Flag, picture: Handle<Image>) {
    use crate::flag::{EMBLEMS, Edit, PALETTE, PATTERNS, ROOFS, rgb};
    sheet.spawn((
        Text::new("It flies over your town hall, your towers and your banners."),
        TextFont::from_font_size(13.0),
        TextColor(INK_SOFT),
    ));
    sheet.spawn((
        ImageNode::new(picture),
        Node {
            width: Val::Px(168.0),
            height: Val::Px(108.0),
            border: UiRect::all(Val::Px(1.0)),
            align_self: AlignSelf::Center,
            ..default()
        },
        BorderColor::all(PAPER_INK),
    ));
    let stepper =
        |sheet: &mut ChildSpawnerCommands, title: &str, name: &str, back: Edit, on: Edit| {
            sheet
                .spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(6.0),
                    ..default()
                })
                .with_children(|line| {
                    line.spawn((
                        Text::new(title),
                        TextFont::from_font_size(13.5),
                        TextColor(INK_SOFT),
                        Node {
                            width: Val::Px(96.0),
                            ..default()
                        },
                    ));
                    list_button(line, "‹", Some(Action::Flag(back)));
                    line.spawn((
                        Text::new(name),
                        TextFont::from_font_size(14.5),
                        TextColor(PAPER_INK),
                        Node {
                            flex_grow: 1.0,
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                    ));
                    list_button(line, "›", Some(Action::Flag(on)));
                });
        };
    stepper(
        sheet,
        "Pattern",
        PATTERNS[usize::from(flag.pattern) % PATTERNS.len()],
        Edit::Pattern(-1),
        Edit::Pattern(1),
    );
    stepper(
        sheet,
        "Emblem",
        EMBLEMS[usize::from(flag.emblem) % EMBLEMS.len()],
        Edit::Emblem(-1),
        Edit::Emblem(1),
    );
    let swatches = |sheet: &mut ChildSpawnerCommands,
                    title: &str,
                    colours: Vec<[u8; 3]>,
                    chosen: u8,
                    edit: &dyn Fn(u8) -> Edit| {
        sheet.spawn((
            Text::new(title),
            TextFont::from_font_size(13.5),
            TextColor(INK_SOFT),
        ));
        sheet
            .spawn(Node {
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(4.0),
                row_gap: Val::Px(4.0),
                ..default()
            })
            .with_children(|row| {
                for (i, c) in colours.iter().enumerate() {
                    let on = i as u8 == chosen;
                    row.spawn((
                        Node {
                            width: Val::Px(20.0),
                            height: Val::Px(20.0),
                            border: UiRect::all(Val::Px(if on { 3.0 } else { 1.0 })),
                            border_radius: BorderRadius::all(Val::Px(3.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgb_u8(c[0], c[1], c[2])),
                        BorderColor::all(if on {
                            PAPER_INK
                        } else {
                            Color::srgba_u8(56, 40, 26, 90)
                        }),
                        Interaction::None,
                        FocusPolicy::Block,
                        Action::Flag(edit(i as u8)),
                        crate::audio::ClickSound,
                    ));
                }
            });
    };
    let palette: Vec<[u8; 3]> = PALETTE.iter().map(|&c| rgb(c)).collect();
    swatches(sheet, "Main colour", palette.clone(), flag.c1, &|i| {
        Edit::Colour(0, i)
    });
    swatches(sheet, "Second colour", palette.clone(), flag.c2, &|i| {
        Edit::Colour(1, i)
    });
    swatches(sheet, "Emblem colour", palette, flag.c3, &|i| {
        Edit::Colour(2, i)
    });
    swatches(
        sheet,
        &format!("Roof tiles · {}", ROOFS[usize::from(flag.roof) % 8].0),
        ROOFS.iter().map(|r| r.1).collect(),
        flag.roof,
        &Edit::Roof,
    );
    sheet
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            ..default()
        })
        .with_children(|row| list_button(row, "Random flag", Some(Action::Flag(Edit::Random))));
}

/// The villagers by name and trade, each with Follow (ui.ts `renderVillagers`).
fn villager_sheet(
    sheet: &mut ChildSpawnerCommands,
    fonts: &UiFonts,
    rows: &[(u32, String, String)],
    sheltering: bool,
    following: Option<&str>,
    (query, typing): &(String, bool),
) {
    sheet.spawn((
        Text::new("Search by name or workplace"),
        TextFont::from_font_size(12.5),
        TextColor(INK_SOFT),
    ));
    sheet.spawn((
        Node {
            padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        },
        Interaction::None,
        Action::SearchVillagers,
        BorderColor::all(if *typing {
            Color::srgb_u8(168, 128, 60)
        } else {
            PAPER_EDGE
        }),
        BackgroundColor(Color::srgb_u8(248, 240, 216)),
        children![(
            crate::dutch::Verbatim,
            Text::new(if *typing {
                format!("{query}|")
            } else {
                query.clone()
            }),
            TextFont::from_font_size(14.0),
            TextColor(PAPER_INK),
            Node {
                min_height: Val::Px(17.0),
                ..default()
            },
        )],
    ));
    let needle = query.trim().to_lowercase();
    let all = rows.len();
    let rows: Vec<&(u32, String, String)> = rows
        .iter()
        .filter(|(_, name, work)| {
            needle.is_empty()
                || name.to_lowercase().contains(&needle)
                || work.to_lowercase().contains(&needle)
        })
        .collect();
    if !needle.is_empty() {
        sheet.spawn((
            Text::new(if rows.is_empty() {
                format!("Nobody by that name or workplace among {all} villagers.")
            } else {
                format!("{} of {all} villagers.", rows.len())
            }),
            TextFont::from_font_size(13.0),
            TextColor(INK_SOFT),
        ));
    }
    if let Some(name) = following {
        sheet
            .spawn(Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|line| {
                line.spawn((
                    Text::new(format!("Following {name}")),
                    TextFont::from_font_size(14.0),
                    TextColor(PAPER_INK),
                    Node {
                        flex_grow: 1.0,
                        ..default()
                    },
                ));
                list_button(line, "Stop", Some(Action::Follow(None)));
            });
    }
    let note = if sheltering {
        "Villagers are sheltering indoors."
    } else if all == 0 {
        "No villagers yet."
    } else {
        "Follow one with the camera; move the camera to stop."
    };
    sheet.spawn((
        Text::new(note),
        TextFont::from_font_size(13.0),
        TextColor(INK_SOFT),
    ));
    for (id, name, work) in rows {
        sheet
            .spawn((
                Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(8.0),
                    padding: UiRect::vertical(Val::Px(3.0)),
                    border: UiRect::bottom(Val::Px(1.0)),
                    ..default()
                },
                BorderColor::all(Color::srgba_u8(110, 85, 50, 60)),
            ))
            .with_children(|line| {
                line.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.0,
                    min_width: Val::ZERO,
                    ..default()
                })
                .with_children(|who| {
                    who.spawn((
                        Text::new(name.clone()),
                        TextFont::from_font_size(15.0).with_font(fonts.roman.clone()),
                        TextColor(PAPER_INK),
                    ));
                    who.spawn((
                        Text::new(work.clone()),
                        TextFont::from_font_size(12.5),
                        TextColor(INK_SOFT),
                    ));
                });
                list_button(
                    line,
                    "Follow",
                    (!sheltering).then_some(Action::Follow(Some(*id))),
                );
            });
    }
}

/// A small paper button in a list; without an action it is faded and does nothing.
pub(super) fn list_button(parent: &mut ChildSpawnerCommands, label: &str, action: Option<Action>) {
    let ink = if action.is_some() {
        PAPER_INK
    } else {
        Color::srgba_u8(56, 40, 26, 110)
    };
    let mut button = parent.spawn((
        Node {
            padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(PAPER_2),
        BorderColor::all(ink),
        children![(
            Text::new(label),
            TextFont::from_font_size(13.5),
            TextColor(ink)
        )],
    ));
    if let Some(action) = action {
        button.insert((
            Interaction::None,
            FocusPolicy::Block,
            action,
            PaperStyle,
            crate::audio::ClickSound,
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn flow_sheet(
    sheet: &mut ChildSpawnerCommands,
    fonts: &UiFonts,
    icons: &Handle<Image>,
    resource: usize,
    stored: i32,
    storage: i32,
    steady: i32,
    flow: &crate::village_report::Flow,
    sources: &[(String, i32)],
    sinks: &[(String, i32)],
    (reserve_days, grain_reserve): (f64, i32),
) {
    sheet
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(|title| {
            title.spawn(icon_node(icons, super::topbar::icon_of(resource), 22.0));
            title.spawn((
                Text::new(super::topbar::name_of(resource)),
                TextFont::from_font_size(19.0).with_font(fonts.roman.clone()),
                TextColor(PAPER_INK),
            ));
        });
    let measuring = flow.covered < 30;
    let rate = if measuring {
        "still measuring".to_string()
    } else if steady >= 0 {
        format!("+{steady}/day")
    } else {
        format!("−{}/day", -steady)
    };
    let runs_out = (steady < 0 && !measuring && stored > 0)
        .then(|| f64::from(stored) / f64::from(-steady))
        .map(|days| {
            if days < 1.0 {
                " · runs out within a day".to_string()
            } else if days < 1.5 {
                " · runs out in a day".to_string()
            } else {
                format!(" · runs out in {} days", days.round())
            }
        })
        .unwrap_or_default();
    sheet.spawn((
        Text::new(if resource == super::topbar::FOOD {
            format!("{stored} meals · steady rate {rate}{runs_out}")
        } else {
            format!("{stored} / {storage} stored · steady rate {rate}{runs_out}")
        }),
        TextFont::from_font_size(13.5),
        TextColor(if steady < 0 && !measuring {
            BAD
        } else {
            PAPER_INK
        }),
    ));
    if resource == super::topbar::FOOD {
        let kept = if grain_reserve > 0 {
            format!(" {grain_reserve} grain is kept back for meals.")
        } else {
            String::new()
        };
        sheet.spawn((
            Text::new(format!(
                "{} The village eats from whichever store holds the most meals. Bread and smoked food give half as many meals again as raw food.{kept}",
                food_reserve_text(reserve_days)
            )),
            TextFont::from_font_size(13.0),
            TextColor(INK_SOFT),
        ));
    }
    for (heading_text, rows, sign, colour) in [
        ("Comes in", sources, "+", GOOD),
        ("Goes out", sinks, "−", BAD),
    ] {
        sheet.spawn((
            Text::new(heading_text),
            TextFont::from_font_size(15.0).with_font(fonts.display.clone()),
            TextColor(PAPER_INK),
        ));
        if rows.is_empty() {
            sheet.spawn((
                Text::new("Nothing"),
                TextFont::from_font_size(13.0),
                TextColor(INK_SOFT),
            ));
        }
        for (label, per_day) in rows {
            sheet
                .spawn((
                    Node {
                        justify_content: JustifyContent::SpaceBetween,
                        padding: UiRect::axes(Val::Px(2.0), Val::Px(2.0)),
                        border: UiRect::bottom(Val::Px(1.0)),
                        ..default()
                    },
                    BorderColor::all(PAPER_EDGE),
                ))
                .with_children(|row| {
                    row.spawn((
                        Text::new(label.clone()),
                        TextFont::from_font_size(14.0),
                        TextColor(PAPER_INK),
                    ));
                    row.spawn((
                        Text::new(format!("{sign}{per_day}/day")),
                        TextFont::from_font_size(14.0),
                        TextColor(colour),
                    ));
                });
        }
    }
    sheet.spawn((
        Text::new(format!(
            "All figures are per day ({} ticks), taken over the last {:.1} days of play. The steady rate leaves out your own orders and one-off events, so a raid or a new building does not make it jump.{}",
            game_core::DAY,
            f64::from(flow.covered) / game_core::DAY as f64,
            if flow.net != steady && !measuring {
                format!(" Counting everything the stock changed by {:+}/day.", flow.net)
            } else {
                String::new()
            }
        )),
        TextFont::from_font_size(12.5),
        TextColor(INK_SOFT),
    ));
}

/// Of more buildings of one kind than this, the Workers sheet first shows only how they do together.
const MANY_WORKPLACES: usize = 4;

fn work_sheet(
    sheet: &mut ChildSpawnerCommands,
    fonts: &UiFonts,
    icons: &Handle<Image>,
    totals: crate::village_report::Totals,
    groups: &[(
        crate::village_report::Group,
        Vec<crate::village_report::WorkRow>,
    )],
    names: &[String],
    outputs: &[Vec<(usize, i32)>],
    (any, producing, folded): (bool, &[bool], &[Option<bool>]),
) {
    let efficiency = if totals.jobs > 0 {
        format!("{}%", totals.efficiency)
    } else {
        "–".into()
    };
    let cells = [
        (totals.adults.to_string(), "Adults"),
        (totals.workers.to_string(), "Workers"),
        (totals.jobs.to_string(), "Jobs"),
        (totals.placed.to_string(), "At work"),
        (totals.idle.to_string(), "Idle"),
        (efficiency, "Efficiency"),
    ];
    sheet
        .spawn((
            Node {
                flex_wrap: FlexWrap::Wrap,
                border: UiRect::vertical(Val::Px(1.0)),
                ..default()
            },
            BorderColor::all(PAPER_EDGE),
        ))
        .with_children(|row| {
            for (value, label) in cells {
                row.spawn(Node {
                    width: Val::Percent(33.3),
                    padding: UiRect::axes(Val::Px(2.0), Val::Px(5.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|cell| {
                    cell.spawn((
                        Text::new(value),
                        TextFont::from_font_size(18.0).with_font(fonts.roman.clone()),
                        TextColor(PAPER_INK),
                    ));
                    cell.spawn((
                        Text::new(label),
                        TextFont::from_font_size(10.5),
                        TextColor(INK_SOFT),
                    ));
                });
            }
        });
    sheet.spawn((
        Text::new(totals.note()),
        TextFont::from_font_size(13.0),
        TextColor(INK_SOFT),
    ));
    sheet
        .spawn(Node {
            column_gap: Val::Px(5.0),
            ..default()
        })
        .with_children(|row| {
            button(
                row,
                "Auto-assign all".into(),
                Action::WorkAll {
                    kind: None,
                    each: -1,
                },
            )
        });
    for (labels, filters) in [
        (&crate::village_report::WORK_FILTERS[..], true),
        (&crate::village_report::WORK_SORTS[..], false),
    ] {
        sheet
            .spawn(Node {
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(4.0),
                row_gap: Val::Px(4.0),
                ..default()
            })
            .with_children(|row| {
                for (i, label) in labels.iter().enumerate() {
                    let action = if filters {
                        Action::WorkFilter(i as u8)
                    } else {
                        Action::WorkSort(i as u8)
                    };
                    list_button(
                        row,
                        label,
                        Some(action),
                    );
                }
            });
    }
    if groups.is_empty() {
        sheet.spawn((
            Text::new(if any {
                "Nothing matches that filter."
            } else {
                "No workplaces yet."
            }),
            TextFont::from_font_size(13.0),
            TextColor(INK_SOFT),
        ));
    }
    for (((((group, rows), name), made), &produces), &folded) in
        groups.iter().zip(names).zip(outputs).zip(producing).zip(folded)
    {
        sheet
            .spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(4.0),
                    padding: UiRect::top(Val::Px(6.0)),
                    border: UiRect::top(Val::Px(1.0)),
                    ..default()
                },
                BorderColor::all(PAPER_EDGE),
            ))
            .with_children(|block| {
                block
                    .spawn(Node {
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(6.0),
                        flex_wrap: FlexWrap::Wrap,
                        ..default()
                    })
                    .with_children(|title| {
                        title.spawn(icon_node(icons, super::building_icon(group.kind as u8), 18.0));
                        title.spawn((
                            Text::new(name.clone()),
                            TextFont::from_font_size(15.5).with_font(fonts.roman.clone()),
                            TextColor(PAPER_INK),
                        ));
                        title.spawn((
                            Text::new(format!(
                                "× {} · {}/{} workers{}",
                                group.count,
                                group.staff,
                                group.max,
                                if group.paused > 0 {
                                    format!(" · {} paused", group.paused)
                                } else {
                                    String::new()
                                }
                            )),
                            TextFont::from_font_size(13.0),
                            TextColor(if group.staff < group.max && group.paused < group.count {
                                BAD
                            } else {
                                INK_SOFT
                            }),
                        ));
                        for &(resource, per_day) in made.iter().take(3) {
                            title.spawn(icon_node(icons, super::good_icon(resource), 14.0));
                            title.spawn((
                                Text::new(format!("+{per_day}/day")),
                                TextFont::from_font_size(13.0),
                                TextColor(GOOD),
                            ));
                        }
                    });
                block
                    .spawn(Node {
                        column_gap: Val::Px(5.0),
                        ..default()
                    })
                    .with_children(|row| {
                        button(
                            row,
                            "Auto".into(),
                            Action::WorkAll {
                                kind: Some(group.kind),
                                each: -1,
                            },
                        );
                        if group.paused < group.count {
                            button(
                                row,
                                "Pause all".into(),
                                Action::WorkAll {
                                    kind: Some(group.kind),
                                    each: 0,
                                },
                            );
                        }
                        if let Some(folded) = folded {
                            button(row, if folded { "Show each" } else { "Hide each" }.into(), Action::WorkOpen(group.kind));
                        }
                    });
                if folded == Some(true) {
                    block.spawn((
                        Text::new(crate::village_report::doing(rows, produces)),
                        TextFont::from_font_size(13.0),
                        TextColor(INK_SOFT),
                    ));
                    return;
                }
                for row in rows {
                    work_row(block, row, produces);
                }
            });
    }
    sheet.spawn((
        Text::new("Click a building's name to look at it on the map."),
        TextFont::from_font_size(12.5),
        TextColor(INK_SOFT),
    ));
}

/// One workplace of the work overview: its name (click to look at it), fewer / more / Auto,
/// who works there of how many, and what it is doing.
fn work_row(
    block: &mut ChildSpawnerCommands,
    row: &crate::village_report::WorkRow,
    produces: bool,
) {
    use crate::construction::WorkerOrder;
    let wanted = row.wanted();
    let verdict = row.verdict(produces);
    block
        .spawn((
            Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(5.0),
                flex_wrap: FlexWrap::Wrap,
                padding: UiRect::axes(Val::Px(4.0), Val::Px(2.0)),
                ..default()
            },
            BackgroundColor(if row.understaffed() {
                Color::srgba_u8(176, 50, 40, 22)
            } else {
                Color::NONE
            }),
        ))
        .with_children(|line| {
            list_button(
                line,
                crate::village_report::tier_name(row.kind, row.tier),
                Some(Action::WorkGo(row.idx)),
            );
            line.spawn(Node {
                flex_grow: 1.0,
                ..default()
            });
            list_button(
                line,
                "−",
                (wanted > 0).then_some(Action::WorkRow(row.idx, WorkerOrder::Change(-1))),
            );
            list_button(
                line,
                "+",
                (wanted < row.max).then_some(Action::WorkRow(row.idx, WorkerOrder::Change(1))),
            );
            list_button(
                line,
                if row.want < 0 { "● Auto" } else { "Auto" },
                (row.want >= 0).then_some(Action::WorkRow(row.idx, WorkerOrder::Automatic)),
            );
            line.spawn((
                Text::new(format!(
                    "{} / {wanted}{}{}",
                    row.staff,
                    if row.want < 0 {
                        String::new()
                    } else {
                        format!(" of {}", row.max)
                    },
                    if row.scaled { " ▾" } else { "" }
                )),
                TextFont::from_font_size(13.0),
                TextColor(PAPER_INK),
                Node {
                    min_width: Val::Px(54.0),
                    ..default()
                },
            ));
            line.spawn((
                Text::new(verdict),
                TextFont::from_font_size(12.5),
                TextColor(if verdict == "working" { GOOD } else { BAD }),
                Node {
                    min_width: Val::Px(70.0),
                    ..default()
                },
            ));
        });
}

/// Everything that can go up a tier: a card for every kind and tier with what the next tier is
/// called, what one costs, and buttons to upgrade one, all the stores can pay for, or choose them.
fn upgrade_sheet(
    sheet: &mut ChildSpawnerCommands,
    fonts: &UiFonts,
    icons: &Handle<Image>,
    pictures: &mut crate::building_pictures::Pictures,
    rows: &[crate::upgrades::Row],
    short: &[crate::upgrades::Cost],
    battle: bool,
) {
    let payable = rows.iter().filter(|row| row.payable > 0).count();
    let line = |sheet: &mut ChildSpawnerCommands, text: String, size: f32, colour: Color| {
        sheet.spawn((
            Text::new(text),
            TextFont::from_font_size(size),
            TextColor(colour),
        ));
    };
    if rows.is_empty() {
        line(sheet, "Every building is at its highest tier.".into(), 13.5, INK_SOFT);
        return;
    }
    if battle {
        line(sheet, "Nothing is upgraded while the fighting goes on.".into(), 13.5, BAD);
    } else if payable == 0 {
        line(sheet, "The stores cannot pay for an upgrade yet.".into(), 13.5, INK_SOFT);
    }
    for (row, short) in rows.iter().zip(short) {
        let ready = row.payable > 0 && !battle;
        sheet
            .spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(5.0),
                    padding: UiRect::all(Val::Px(8.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(4.0)),
                    ..default()
                },
                BorderColor::all(if ready { super::selected::GOLD_EDGE } else { PAPER_EDGE }),
                BackgroundColor(Color::srgba_u8(255, 250, 235, if ready { 130 } else { 50 })),
            ))
            .with_children(|card| {
                card.spawn(Node { column_gap: Val::Px(9.0), ..default() }).with_children(|top| {
                    if let Some(picture) = pictures.of(row.kind, row.tier + 1) {
                        super::selected::framed(top, picture, Val::Px(108.0), PAPER_EDGE);
                    }
                    top.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        flex_grow: 1.0,
                        flex_basis: Val::ZERO,
                        row_gap: Val::Px(4.0),
                        ..default()
                    })
                    .with_children(|words| {
                        words
                            .spawn(Node {
                                align_items: AlignItems::Center,
                                flex_wrap: FlexWrap::Wrap,
                                column_gap: Val::Px(6.0),
                                ..default()
                            })
                            .with_children(|title| {
                                let name = |tier, colour| {
                                    (
                                        Text::new(crate::village_report::tier_name(row.kind, tier)),
                                        TextFont::from_font_size(15.0),
                                        TextColor(colour),
                                    )
                                };
                                title.spawn(name(row.tier, INK_SOFT));
                                title.spawn(super::selected::arrow(fonts, 10.0));
                                title.spawn(name(row.tier + 1, PAPER_INK));
                            });
                        words.spawn((
                            Text::new(match (row.payable, row.all.len()) {
                                (0, count) => format!("{count} here"),
                                (now, count) if now as usize == count => format!("{count} here, and the stores can pay"),
                                (now, count) => format!("{count} here, the stores can pay for {now}"),
                            }),
                            TextFont::from_font_size(13.0),
                            TextColor(if ready { GOOD } else { INK_SOFT }),
                        ));
                    });
                });
                super::selected::price_row(card, icons, fonts, &row.cost, short);
                if !row.needs.is_empty() {
                    line(card, format!("The village still needs {}.", row.needs.join(", ")), 12.5, BAD);
                }
                card.spawn(Node {
                    column_gap: Val::Px(5.0),
                    row_gap: Val::Px(5.0),
                    flex_wrap: FlexWrap::Wrap,
                    ..default()
                })
                .with_children(|buttons| {
                    if ready {
                        let one = if row.all.len() == 1 { "Upgrade" } else { "Upgrade one" };
                        super::selected::act(buttons, one, Some(Action::UpgradeOne(row.kind, row.tier)), true);
                    }
                    if ready && row.payable > 1 {
                        super::selected::act(
                            buttons,
                            &format!("Upgrade {}", row.payable),
                            Some(Action::UpgradeAll(row.kind, row.tier)),
                            false,
                        );
                    }
                    if let [only] = row.all[..] {
                        super::selected::act(buttons, "Look", Some(Action::WorkGo(only)), false);
                    } else {
                        super::selected::act(
                            buttons,
                            &format!("Choose all {}", row.all.len()),
                            Some(Action::ChooseAll(row.kind, row.tier)),
                            false,
                        );
                    }
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_scrolled_out_of_the_list_rest_and_come_back() {
        let mut app = App::new();
        app.add_systems(Update, rest_out_of_view);
        let sized = |height: f32| ComputedNode { size: Vec2::new(300.0, height), inverse_scale_factor: 1.0, ..default() };
        let at = |y: f32| UiGlobalTransform::from(bevy::math::Affine2::from_translation(Vec2::new(0.0, y)));
        let list = app.world_mut().spawn((LedgerScroll, Node::default(), sized(400.0), at(300.0), InheritedVisibility::VISIBLE)).id();
        let entry = |app: &mut App, y: f32, seen: Visibility| app.world_mut().spawn((Node::default(), sized(60.0), at(y), seen, ChildOf(list))).id();
        let near = entry(&mut app, 400.0, Visibility::Inherited);
        let beside = entry(&mut app, 700.0, Visibility::Inherited);
        let far = entry(&mut app, 1600.0, Visibility::Inherited);
        // (something else hid this one: it is not ours to show)
        let hidden = entry(&mut app, 1700.0, Visibility::Hidden);
        app.update();
        let seen = |app: &App, entry: Entity| *app.world().get::<Visibility>(entry).unwrap();
        assert_eq!([near, beside, far, hidden].map(|entry| seen(&app, entry)), [Visibility::Inherited, Visibility::Inherited, Visibility::Hidden, Visibility::Hidden]);
        for entry in [far, hidden] {
            *app.world_mut().get_mut::<UiGlobalTransform>(entry).unwrap() = at(350.0);
        }
        app.update();
        assert_eq!([seen(&app, far), seen(&app, hidden)], [Visibility::Inherited, Visibility::Hidden], "it is there again when it scrolls into view");
    }

    #[test]
    fn steady_rates_leave_out_one_offs_and_scale_to_a_day() {
        let extras = ["villagers", "orders", "other"];
        // 120 ticks covered, 2 building kinds, 3 extras; then category, resource, gained, lost.
        let flat = [
            120, 2, 3, //
            0, 0, 30, 0, // a building made 30 wood
            2, 0, 0, 10, // villagers burnt 10
            3, 0, 0, 500, // an order spent 500: not steady
            1, 1, 4, 0, // another building made 4 planks
        ];
        assert_eq!(steady_rates(&flat, &extras, 3), vec![40, 8, 0]);
        assert_eq!(steady_rates(&[10, 2, 3, 0, 0, 30, 0], &extras, 1), vec![0]);
        assert_eq!(steady_rates(&[], &extras, 2), vec![0, 0]);
    }
}
