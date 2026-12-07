#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.

use bevy::{
    input::{
        InputSystems,
        mouse::{AccumulatedMouseScroll, MouseScrollUnit},
    },
    prelude::*,
    ui::{FocusPolicy, UiSystems},
};
use serde::Deserialize;

use crate::{
    help::{HelpInput, HelpState},
    session::Session,
};

const INK: Color = Color::srgb_u8(238, 224, 193);
const PANEL: Color = Color::srgb_u8(46, 37, 26);
const BUTTON: Color = Color::srgb_u8(67, 55, 39);
const ACTIVE: Color = Color::srgb_u8(100, 79, 45);
const RESOURCES: [&str; 17] = [
    "Wood",
    "Planks",
    "Stone",
    "Clay",
    "Bricks",
    "Iron ore",
    "Iron",
    "Gold ore",
    "Gold",
    "Charcoal",
    "Grain",
    "Tools",
    "Fish",
    "Smoked fish",
    "Bread",
    "Meat",
    "Smoked meat",
];
const CATEGORIES: [&str; 8] = [
    "Housing",
    "Food",
    "Gathering",
    "Industry",
    "Defence",
    "Civic",
    "Land",
    "Roads",
];

#[derive(Deserialize)]
struct Definition {
    id: u8,
    cat: u8,
    name: String,
    cost: Vec<(usize, i32)>,
}

#[derive(Resource)]
pub(crate) struct ConstructionMenu {
    definitions: Vec<Definition>,
    open: bool,
    pointer_over: bool,
    category: u8,
}

impl ConstructionMenu {
    pub(crate) fn captures_input(&self) -> bool {
        self.open || self.pointer_over
    }

    pub(crate) fn name(&self, kind: u8) -> &str {
        &self.definitions[usize::from(kind)].name
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ConstructionInput;

pub struct ConstructionPlugin;
impl Plugin for ConstructionPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ConstructionMenu {
            definitions: serde_json::from_str(&game_core::catalog())
                .expect("valid building catalog"),
            open: false,
            pointer_over: false,
            category: 0,
        })
        .add_systems(Startup, layout)
        .add_systems(
            PreUpdate,
            input
                .in_set(ConstructionInput)
                .after(HelpInput)
                .after(InputSystems)
                .after(UiSystems::Focus),
        )
        .add_systems(Update, (update_palette, update_stocks));
    }
}

#[derive(Component)]
struct PalettePanel;
#[derive(Component)]
struct PaletteEntries;
#[derive(Component)]
struct StockStrip;

#[derive(Clone, Copy, Component)]
enum Action {
    Toggle,
    Category(u8),
    Select(u8),
}

#[derive(Component)]
struct Entry(u8);

fn button(parent: &mut ChildSpawnerCommands, text: String, action: Action) {
    parent.spawn((
        Node {
            padding: UiRect::axes(Val::Px(9.0), Val::Px(6.0)),
            ..default()
        },
        Interaction::None,
        FocusPolicy::Block,
        BackgroundColor(BUTTON),
        action,
        children![(
            Text::new(text),
            TextFont::from_font_size(15.0),
            TextColor(INK)
        )],
    ));
}

fn layout(mut commands: Commands, menu: Res<ConstructionMenu>, session: Option<NonSend<Session>>) {
    if !session.is_some_and(|session| session.is_village()) {
        return;
    }
    commands.spawn((
        StockStrip,
        Text::new(""),
        TextFont::from_font_size(16.0),
        TextColor(INK),
        BackgroundColor(PANEL),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(18.0),
            top: Val::Px(16.0),
            padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
            ..default()
        },
    ));
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(18.0),
                bottom: Val::Px(16.0),
                ..default()
            },
            ZIndex(2),
        ))
        .with_children(|panel| button(panel, "Build (B)".into(), Action::Toggle));
    commands
        .spawn((
            PalettePanel,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(PANEL),
            ZIndex(1),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(18.0),
                bottom: Val::Px(56.0),
                width: Val::Px(370.0),
                max_width: Val::Percent(88.0),
                max_height: Val::Percent(76.0),
                padding: UiRect::all(Val::Px(10.0)),
                row_gap: Val::Px(10.0),
                flex_direction: FlexDirection::Column,
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(5.0),
                    row_gap: Val::Px(5.0),
                    ..default()
                })
                .with_children(|buttons| {
                    for (category, label) in CATEGORIES.iter().enumerate() {
                        if menu
                            .definitions
                            .iter()
                            .any(|entry| entry.cat as usize == category && available(entry.id))
                        {
                            button(buttons, (*label).into(), Action::Category(category as u8));
                        }
                    }
                });
            panel
                .spawn((
                    PaletteEntries,
                    Node {
                        flex_grow: 1.0,
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(4.0),
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                ))
                .with_children(|entries| {
                    for definition in menu
                        .definitions
                        .iter()
                        .filter(|definition| available(definition.id))
                    {
                        let cost = definition
                            .cost
                            .iter()
                            .map(|(resource, count)| format!("{count} {}", RESOURCES[*resource]))
                            .collect::<Vec<_>>()
                            .join(", ");
                        let name = &definition.name;
                        let label = if cost.is_empty() {
                            name.clone()
                        } else {
                            format!("{name}\n{cost}")
                        };
                        entries
                            .spawn((
                                Entry(definition.cat),
                                Node {
                                    display: Display::None,
                                    flex_shrink: 0.0,
                                    ..default()
                                },
                            ))
                            .with_children(|row| button(row, label, Action::Select(definition.id)));
                    }
                });
        });
}

fn available(id: u8) -> bool {
    // The remaining earthworks and connected structures need their live geometry and tools.
    !matches!(id, 2 | 15 | 21 | 22 | 23 | 24 | 32 | 33 | 34 | 37 | 38)
}

fn input(
    keys: Res<ButtonInput<KeyCode>>,
    help: Res<HelpState>,
    mut menu: ResMut<ConstructionMenu>,
    areas: Query<(Ref<Interaction>, Option<&Action>), Or<(With<Action>, With<PalettePanel>)>>,
    mut session: Option<NonSendMut<Session>>,
    wheel: Res<AccumulatedMouseScroll>,
    mut scroll: Option<Single<(&mut ScrollPosition, &ComputedNode), With<PaletteEntries>>>,
) {
    let Some(session) = session.as_mut().filter(|session| session.is_village()) else {
        return;
    };
    let pointer_over = areas.iter().any(|(interaction, action)| {
        (action.is_some() || menu.open) && *interaction != Interaction::None
    });
    if menu.pointer_over != pointer_over {
        menu.pointer_over = pointer_over;
    }
    if help.captures_input() {
        if help.is_open() && menu.open {
            menu.open = false;
        }
        return;
    }
    if keys.just_pressed(KeyCode::KeyB) {
        menu.open = !menu.open;
        return;
    }
    if menu.open && keys.just_pressed(KeyCode::Escape) {
        menu.open = false;
        menu.pointer_over = true;
        return;
    }
    if menu.open
        && menu.pointer_over
        && wheel.delta.y != 0.0
        && let Some(scroll) = scroll.as_mut()
    {
        let (position, node) = &mut **scroll;
        let scale = if wheel.unit == MouseScrollUnit::Line {
            34.0
        } else {
            1.0
        };
        let maximum =
            ((node.content_size().y - node.size().y) * node.inverse_scale_factor()).max(0.0);
        position.0.y = (position.0.y - wheel.delta.y * scale).clamp(0.0, maximum);
    }
    for (interaction, action) in &areas {
        if !interaction.is_changed() || *interaction != Interaction::Pressed {
            continue;
        }
        match action {
            Some(Action::Toggle) => menu.open = !menu.open,
            Some(Action::Category(category)) => {
                menu.category = *category;
                if let Some(scroll) = scroll.as_mut() {
                    scroll.0.0.y = 0.0;
                }
            }
            Some(Action::Select(kind)) => {
                session.choose_building(*kind);
                menu.open = false;
            }
            None => (),
        }
    }
}

fn update_palette(
    menu: Res<ConstructionMenu>,
    panel: Option<Single<&mut Node, With<PalettePanel>>>,
    mut entries: Query<(&Entry, &mut Node), Without<PalettePanel>>,
    mut buttons: Query<(&Action, &Interaction, &mut BackgroundColor)>,
) {
    if let Some(mut panel) = panel.filter(|_| menu.is_changed()) {
        panel.display = if menu.open {
            Display::Flex
        } else {
            Display::None
        };
        for (entry, mut node) in &mut entries {
            node.display = if menu.category == entry.0 {
                Display::Flex
            } else {
                Display::None
            };
        }
    }
    for (action, interaction, mut color) in &mut buttons {
        let selected = match action {
            Action::Toggle => menu.open,
            Action::Category(category) => menu.category == *category,
            Action::Select(_) => false,
        };
        let next = if selected || *interaction != Interaction::None {
            ACTIVE
        } else {
            BUTTON
        };
        if color.0 != next {
            color.0 = next;
        }
    }
}

fn update_stocks(
    session: Option<NonSend<Session>>,
    label: Option<Single<&mut Text, With<StockStrip>>>,
    mut revision: Local<Option<u64>>,
) {
    let (Some(session), Some(mut label)) = (session, label) else {
        return;
    };
    if *revision == Some(session.revision()) {
        return;
    }
    *revision = Some(session.revision());
    let world = session.world();
    let stocks = world.stocks();
    label.0 = format!(
        "Day {} | Pop {}/{} | Wood {} | Planks {} | Stone {} | Grain {} | Gold {}",
        world.tick() / game_core::DAY + 1,
        world.population(),
        world.capacity(),
        stocks[0],
        stocks[1],
        stocks[2],
        stocks[10],
        stocks[8],
    );
}
