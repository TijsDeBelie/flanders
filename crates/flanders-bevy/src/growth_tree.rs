#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! What there is to build and what comes next (discovery.rs): the foot of the Build page, the marks
//! on what has just opened, and a page of its own with every building as a tree: a row for each side
//! of the village, a column for each age. Point at a building, and what it needs stands in a gold
//! frame, what it leads to in a red one.

use bevy::{
    prelude::*,
    ui::{FocusPolicy, VisualBox},
};

use super::{
    Action, CATEGORIES, ConstructionMenu, CoversWorld, LAND_CATEGORY, catalog_matches,
    icon_node, ledger,
    page::{self, Block, Look},
};
use crate::{
    achievements::{font, v},
    confirm::{Confirm, ModalInput},
    discovery::{AGES, Ask, BRANCHES, EARTHWORK, Facts, STEPS, Step, missing, name_of, step_of},
    session::Session,
    settings::Prefs,
    ui_fonts::UiFonts,
};

const INK: Color = Color::srgb_u8(52, 36, 22);
const INK_SOFT: Color = Color::srgb_u8(104, 82, 57);
const WINE: Color = Color::srgb_u8(138, 32, 26);
const RULE: Color = Color::srgb_u8(172, 140, 91);
const GOLD: Color = Color::srgb_u8(214, 158, 40);
const CREAM: Color = Color::srgb_u8(248, 236, 208);
/// The picture of what cannot be built yet lies faded on the paper.
const DIM: Color = Color::srgba(0.86, 0.80, 0.70, 0.42);
/// Lowering the ground opens together with raising it, and shares its place.
const LOWER: u8 = 34;

#[derive(Resource, Default)]
pub(crate) struct GrowthTree {
    open: bool,
    drawn: Option<u64>,
}

impl GrowthTree {
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn show(&mut self) {
        self.open = true;
    }
}

#[derive(Component)]
struct Screen;
#[derive(Component)]
struct CloseButton;
/// The place of a building in the tree.
#[derive(Component)]
struct Tile(u8);
#[derive(Component, Clone, Copy)]
enum Detail {
    Name,
    What,
    When,
}
/// The foot of the Build page.
#[derive(Component)]
pub(super) struct Foot;
/// "new" on the card of a building that has just opened.
#[derive(Component)]
pub(super) struct NewMark(pub(super) u8);
/// The dot on the Build tab while there is something new.
#[derive(Component)]
pub(super) struct NewDot;

pub(super) struct GrowthTreePlugin;

impl Plugin for GrowthTreePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GrowthTree>()
            .add_systems(PreUpdate, keys.in_set(ModalInput))
            .add_systems(Update, ((press, draw, point_at).chain(), foot, marks, categories));
    }
}

fn keys(mut keys: ResMut<ButtonInput<KeyCode>>, mut tree: ResMut<GrowthTree>, confirm: Res<Confirm>) {
    if !tree.open || confirm.asks() {
        return;
    }
    if keys.any_just_pressed([KeyCode::Escape, KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space]) {
        tree.open = false;
    }
    keys.reset_all();
}

fn press(
    mut tree: ResMut<GrowthTree>,
    mut prefs: ResMut<Prefs>,
    session: Option<NonSendMut<Session>>,
    actions: Query<(&Action, &Interaction), Changed<Interaction>>,
    tiles: Query<(&Tile, &Interaction), Changed<Interaction>>,
    mut close: Query<(&Interaction, &mut BackgroundColor), (With<CloseButton>, Changed<Interaction>)>,
) {
    let Some(mut session) = session else {
        tree.open = false;
        return;
    };
    for (action, interaction) in &actions {
        match action {
            _ if *interaction != Interaction::Pressed => {}
            Action::Tree => tree.show(),
            Action::Everything => {
                let on = !session.discovery().all_open();
                prefs.everything = on;
                prefs.save();
                session.discovery_mut().set_everything(on);
            }
            _ => {}
        }
    }
    for (tile, interaction) in &tiles {
        if *interaction == Interaction::Pressed && session.discovery().knows(tile.0) {
            session.choose_building(tile.0);
            tree.open = false;
        }
    }
    for (interaction, mut ground) in &mut close {
        if *interaction == Interaction::Pressed {
            tree.open = false;
        }
        let lit = *interaction != Interaction::None;
        ground.set_if_neq(BackgroundColor(if lit { Color::srgb_u8(170, 47, 34) } else { WINE }));
    }
    // The choice is kept with the settings, and holds in every village.
    if prefs.everything && !session.discovery().everything {
        session.discovery_mut().set_everything(true);
    }
}

/// The name under a small picture, short enough for its width.
fn short(kind: u8) -> &'static str {
    match kind {
        11 => "Charcoal",
        18 => "Lodge",
        20 => "Builders",
        EARTHWORK => "Earthworks",
        _ => name_of(kind),
    }
}

#[allow(clippy::too_many_arguments)]
fn draw(
    mut commands: Commands,
    mut tree: ResMut<GrowthTree>,
    session: Option<NonSend<Session>>,
    fonts: Res<UiFonts>,
    server: Res<AssetServer>,
    atlas: Option<Res<ledger::IconAtlas>>,
    mut images: ResMut<Assets<Image>>,
    mut photos: Local<Option<Option<Handle<Image>>>>,
    screens: Query<Entity, With<Screen>>,
) {
    let wanted = session
        .as_ref()
        .filter(|_| tree.open)
        .map(|session| session.discovery().revision());
    if tree.drawn == wanted {
        return;
    }
    tree.drawn = wanted;
    for screen in &screens {
        commands.entity(screen).despawn();
    }
    let (Some(session), Some(atlas)) = (session.filter(|_| wanted.is_some()), atlas) else { return };
    let discovery = session.discovery();
    let photos = photos.get_or_insert_with(|| crate::building_pictures::small_sheet(&mut images)).clone();
    let picture = |kind: u8| {
        photos
            .as_ref()
            .and_then(|sheet| crate::building_pictures::small(sheet, kind))
            .map(|picture| (picture, true))
            .unwrap_or_else(|| (icon_node(&atlas.0, crate::construction::building_icon(kind), 1.0).0, false))
    };
    commands
        .spawn((
            Screen,
            CoversWorld,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(Color::srgba(0.03, 0.02, 0.01, 0.6)),
            GlobalZIndex(56),
            Node {
                position_type: PositionType::Absolute,
                left: Val::ZERO,
                right: Val::ZERO,
                top: Val::ZERO,
                bottom: Val::ZERO,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|screen| {
            screen
                .spawn((
                    ImageNode {
                        image_mode: NodeImageMode::Sliced(TextureSlicer {
                            border: BorderRect::from(72.0),
                            max_corner_scale: 1.0,
                            ..default()
                        }),
                        visual_box: VisualBox::BorderBox,
                        ..ImageNode::new(server.load(crate::title::PARCHMENT))
                    },
                    Node {
                        width: v(158.0),
                        max_width: Val::Percent(98.0),
                        max_height: Val::Percent(97.0),
                        padding: UiRect::axes(v(5.0), v(3.4)),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: v(0.7),
                        ..default()
                    },
                ))
                .with_children(|sheet| {
                    sheet.spawn((
                        Text::new("From Hut to Castle"),
                        font(3.4).with_font(fonts.display.clone()),
                        TextColor(WINE),
                    ));
                    sheet
                        .spawn(Node {
                            display: Display::Grid,
                            width: Val::Percent(100.0),
                            grid_template_columns: vec![
                                RepeatedGridTrack::auto(1),
                                RepeatedGridTrack::flex(AGES.len() as u16, 1.0),
                            ],
                            column_gap: v(0.8),
                            row_gap: v(0.5),
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|grid| {
                            grid.spawn(Node::default());
                            for age in AGES {
                                grid.spawn((
                                    Text::new(age),
                                    font(1.9).with_font(fonts.roman.clone()),
                                    TextColor(INK_SOFT),
                                ));
                            }
                            for (branch, name) in BRANCHES.iter().enumerate() {
                                grid.spawn((
                                    Text::new(*name),
                                    font(1.9).with_font(fonts.roman.clone()),
                                    TextColor(INK),
                                    Node { width: v(12.0), ..default() },
                                ));
                                for age in 0..AGES.len() {
                                    grid.spawn((
                                        BackgroundColor(Color::srgba_u8(255, 246, 216, 70)),
                                        Node {
                                            flex_wrap: FlexWrap::Wrap,
                                            align_self: AlignSelf::Stretch,
                                            min_height: v(7.2),
                                            padding: UiRect::all(v(0.3)),
                                            column_gap: v(0.4),
                                            row_gap: v(0.3),
                                            border_radius: BorderRadius::all(v(0.4)),
                                            ..default()
                                        },
                                    ))
                                    .with_children(|cell| {
                                        let here = |step: &&Step| {
                                            usize::from(step.branch) == branch
                                                && usize::from(step.age) == age
                                                && step.kind != LOWER
                                        };
                                        for step in STEPS.iter().filter(here) {
                                            let known = discovery.knows(step.kind);
                                            tile(cell, step.kind, known, picture(step.kind));
                                        }
                                    });
                                }
                            }
                        });
                    sheet
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            column_gap: v(3.0),
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|row| {
                            row.spawn(Node {
                                flex_direction: FlexDirection::Column,
                                flex_grow: 1.0,
                                flex_basis: Val::ZERO,
                                min_height: v(9.6),
                                row_gap: v(0.2),
                                ..default()
                            })
                            .with_children(|words| {
                                words.spawn((
                                    Detail::Name,
                                    Text::new(""),
                                    font(2.5).with_font(fonts.roman.clone()),
                                    TextColor(WINE),
                                ));
                                words.spawn((Detail::What, Text::new(""), font(1.85), TextColor(INK)));
                                words.spawn((Detail::When, Text::new(""), font(1.85), TextColor(INK_SOFT)));
                            });
                            row.spawn((
                                CloseButton,
                                Interaction::None,
                                FocusPolicy::Block,
                                crate::audio::ClickSound,
                                BackgroundColor(WINE),
                                Node {
                                    padding: UiRect::axes(v(3.0), v(0.8)),
                                    border_radius: BorderRadius::all(v(0.4)),
                                    ..default()
                                },
                            ))
                            .with_child((
                                Text::new("Close"),
                                font(2.3).with_font(fonts.roman.clone()),
                                TextColor(CREAM),
                            ));
                        });
                });
        });
}

fn tile(cell: &mut ChildSpawnerCommands, kind: u8, known: bool, (mut picture, photo): (ImageNode, bool)) {
    if !known {
        picture.color = DIM;
    }
    cell.spawn((
        Tile(kind),
        Interaction::None,
        FocusPolicy::Block,
        Node { width: v(8.0), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, ..default() },
        BorderColor::all(RULE),
    ))
    .with_children(|tile| {
        tile.spawn((
            Node {
                width: v(7.4),
                height: v(4.9),
                border: UiRect::all(v(0.22)),
                border_radius: BorderRadius::all(v(0.3)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            Frame(kind),
            BorderColor::all(RULE),
            BackgroundColor(Color::srgb_u8(228, 213, 176)),
        ))
        .with_child((
            picture,
            if photo {
                Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() }
            } else {
                Node { width: v(3.6), height: v(3.6), ..default() }
            },
        ));
        tile.spawn((
            Text::new(short(kind)),
            font(1.4),
            TextColor(if known { INK } else { INK_SOFT }),
            TextLayout::new(Justify::Center, LineBreak::NoWrap),
        ));
    });
}

/// The frame round a small picture; its colour says what it is to the building pointed at.
#[derive(Component)]
struct Frame(u8);

fn needs(step: &Step, kind: u8) -> bool {
    step.after.iter().any(|ask| matches!(ask, Ask::Built(other, _) if *other == kind))
}

fn point_at(
    tree: Res<GrowthTree>,
    session: Option<NonSend<Session>>,
    menu: Res<ConstructionMenu>,
    tiles: Query<(&Tile, &Interaction)>,
    mut frames: Query<(&Frame, &mut BorderColor)>,
    mut details: Query<(&Detail, &mut Text)>,
) {
    let Some(session) = session.filter(|_| tree.open) else { return };
    let discovery = session.discovery();
    let kind = tiles
        .iter()
        .find(|(_, interaction)| **interaction != Interaction::None)
        .map(|(tile, _)| tile.0);
    let step = kind.and_then(step_of);
    for (frame, mut border) in &mut frames {
        let colour = match step {
            Some(step) if step.kind == frame.0 => INK,
            Some(step) if needs(step, frame.0) => GOLD,
            Some(step) if step_of(frame.0).is_some_and(|other| needs(other, step.kind)) => WINE,
            _ if discovery.is_new(frame.0) => GOLD,
            _ => RULE.with_alpha(if discovery.knows(frame.0) { 1.0 } else { 0.45 }),
        };
        border.set_if_neq(BorderColor::all(colour));
    }
    let open = STEPS.iter().filter(|step| discovery.knows(step.kind)).count();
    for (detail, mut text) in &mut details {
        let words = match (detail, step) {
            (Detail::Name, None) => format!("{open} of {} are open", STEPS.len()),
            (Detail::What, None) => {
                "Point at a building: what it needs stands in a gold frame, what it leads to in a red one.".into()
            }
            (Detail::When, None) => {
                "Nothing here can be missed: whatever you do, each building opens on its day at the latest.".into()
            }
            (Detail::Name, Some(step)) => name_of(step.kind).into(),
            (Detail::What, Some(step)) => {
                let definition = &menu.definitions[usize::from(step.kind)];
                let cost: Vec<String> = definition
                    .cost
                    .iter()
                    .map(|(good, count)| format!("{count} {}", super::RESOURCES[*good].to_lowercase()))
                    .collect();
                format!("{} Costs {}.", definition.desc, cost.join(", "))
            }
            (Detail::When, Some(step)) if discovery.knows(step.kind) => "Open. Click to build one.".into(),
            (Detail::When, Some(step)) => format!("{}.", missing(step, &Facts::of(session.world()))),
        };
        if text.0 != words {
            text.0 = words;
        }
    }
}

/// What the foot of the Build page says.
fn coming_page(menu: &ConstructionMenu, session: &Session) -> Vec<Block> {
    let discovery = session.discovery();
    let query = menu.query.trim().to_lowercase();
    let everything = Block::Switch {
        name: "Everything open".into(),
        what: "For who knows the game: all buildings, goods and pages from the start.".into(),
        on: discovery.all_open(),
        action: Action::Everything,
    };
    let tree = Block::Buttons(vec![("See all buildings, from hut to castle".into(), Some(Action::Tree), Look::Plain)]);
    if discovery.all_open() {
        return if query.is_empty() && menu.category == super::ALL_CATEGORIES {
            vec![Block::Card("Step by step", vec![tree, everything])]
        } else {
            Vec::new()
        };
    }
    let facts = Facts::of(session.world());
    let here = |step: &&Step| {
        let definition = &menu.definitions[usize::from(step.kind)];
        (menu.category == super::ALL_CATEGORIES || menu.category == definition.cat)
            && (query.is_empty()
                || catalog_matches(&format!("{} {}", definition.name, definition.desc).to_lowercase(), &query))
    };
    let mut next: Vec<Block> = discovery
        .coming(&facts)
        .into_iter()
        .filter(here)
        .take(3)
        .map(|step| Block::Point(name_of(step.kind).into(), format!("{}.", missing(step, &facts))))
        .collect();
    if next.is_empty() && !query.is_empty() {
        return Vec::new();
    }
    next.push(tree);
    next.push(everything);
    vec![Block::Card(if query.is_empty() { "Coming next" } else { "Not open yet" }, next)]
}

fn foot(
    mut commands: Commands,
    menu: Res<ConstructionMenu>,
    session: Option<NonSend<Session>>,
    fonts: Res<UiFonts>,
    mut container: Query<(Entity, &mut Node), With<Foot>>,
    mut looked: Local<Option<(u64, u64)>>,
    mut seen: Local<Option<Vec<Block>>>,
) {
    let (Some(session), Ok((entity, mut node))) = (session, container.single_mut()) else { return };
    let now = Some((session.revision(), session.discovery().revision()));
    if !menu.open || (*looked == now && !menu.is_changed()) {
        return;
    }
    *looked = now;
    let page = Some(coming_page(&menu, &session)).filter(|page| !page.is_empty());
    page::refresh(&mut commands, (entity, node.bypass_change_detection()), &fonts, &mut seen, page);
    node.set_changed();
}

fn show(node: &mut Mut<Node>, visible: bool) {
    let display = if visible { Display::Flex } else { Display::None };
    if node.display != display {
        node.display = display;
    }
}

/// "new" on the cards, and the dot on the tab while the page is not the one on show.
fn marks(
    menu: Res<ConstructionMenu>,
    session: Option<NonSend<Session>>,
    mut marks: Query<(&NewMark, &mut Node), Without<NewDot>>,
    mut dots: Query<&mut Node, With<NewDot>>,
    mut seen: Local<Option<u64>>,
) {
    let Some(session) = session else { return };
    let discovery = session.discovery();
    for mut dot in &mut dots {
        show(&mut dot, discovery.any_new() && !menu.open);
    }
    if seen.replace(discovery.revision()) == Some(discovery.revision()) {
        return;
    }
    for (mark, mut node) in &mut marks {
        show(&mut node, discovery.is_new(mark.0));
    }
}

/// A category has its button once there is something in it.
fn categories(
    menu: Res<ConstructionMenu>,
    session: Option<NonSend<Session>>,
    mut buttons: Query<(&Action, &mut Node)>,
    mut seen: Local<Option<u64>>,
) {
    let Some(session) = session else { return };
    let discovery = session.discovery();
    if seen.replace(discovery.revision()) == Some(discovery.revision()) {
        return;
    }
    for (action, mut node) in &mut buttons {
        if let Action::Category(category) = action
            && usize::from(*category) < CATEGORIES.len()
        {
            let any = (*category == LAND_CATEGORY && discovery.knows(EARTHWORK))
                || menu.definitions.iter().any(|entry| entry.cat == *category && entry.id != 15 && discovery.knows(entry.id));
            show(&mut node, any);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_core::World;

    #[test]
    fn the_build_page_says_what_comes_next() {
        let mut menu = ConstructionMenu::for_tests();
        let mut session = Session::new(World::new(1337, 0, 0), None);
        let words = page::words(&coming_page(&menu, &session));
        assert!(words.contains("Coming next") && words.contains("When you have"), "{words}");
        menu.query = "brick".into();
        let words = page::words(&coming_page(&menu, &session));
        assert!(words.contains("Not open yet") && words.contains("Brickworks"), "{words}");
        menu.query = "zzz".into();
        assert!(coming_page(&menu, &session).is_empty());
        menu.query.clear();
        session.discovery_mut().set_everything(true);
        let words = page::words(&coming_page(&menu, &session));
        assert!(words.contains("Everything open: on"), "{words}");
    }

    #[test]
    fn every_row_of_the_tree_has_a_building_and_no_place_is_too_full() {
        for branch in 0..BRANCHES.len() {
            let places: Vec<usize> = (0..AGES.len())
                .map(|age| {
                    STEPS
                        .iter()
                        .filter(|step| {
                            (usize::from(step.branch), usize::from(step.age)) == (branch, age) && step.kind != LOWER
                        })
                        .count()
                })
                .collect();
            assert!(places.iter().sum::<usize>() > 0);
            assert!(places.iter().all(|&count| count <= 6), "{}: {places:?}", BRANCHES[branch]);
        }
    }
}
