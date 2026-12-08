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

#[path = "realm_guide.rs"]
pub(crate) mod realm_guide;
use realm_guide::{Decree, Guide, RealmPanel};
#[path = "army_menu.rs"]
pub(crate) mod army_menu;
use army_menu::{ArmyAction, ArmyMenu, ArmyPanel};
#[path = "village_choices.rs"]
mod village_choices;
use village_choices::DecisionPanel;

use crate::{
    help::{HelpInput, HelpState},
    session::Session,
    ui_fonts::UiFonts,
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
const LAND_CATEGORY: u8 = 6;
pub(crate) const PAINT_NAMES: [&str; 9] = [
    "Erase paint",
    "Lush grass",
    "Dry meadow",
    "Packed earth",
    "Gravel",
    "Sand",
    "Flower meadow",
    "Forest floor",
    "Mud",
];

#[derive(Deserialize)]
struct Definition {
    id: u8,
    cat: u8,
    name: String,
    cost: Vec<(usize, i32)>,
    #[serde(rename = "maxTier")]
    max_tier: u8,
}

#[derive(Resource)]
pub(crate) struct ConstructionMenu {
    definitions: Vec<Definition>,
    open: bool,
    pointer_over: bool,
    category: u8,
    guide: Guide,
    army: ArmyMenu,
}

impl ConstructionMenu {
    pub(crate) fn is_open(&self) -> bool {
        self.open || self.guide.open || self.army.open
    }

    pub(crate) fn captures_input(&self) -> bool {
        self.is_open() || self.pointer_over
    }

    pub(crate) fn order_march(&mut self, session: &mut Session, at: Vec2) {
        self.army.apply(session, ArmyAction::March(at));
    }

    fn close_panels(&mut self) {
        self.open = false;
        self.guide.open = false;
        self.army.open = false;
    }

    fn toggle(&mut self, action: Action, session: &mut Session) {
        let open = match action {
            Action::Toggle => !self.open,
            Action::RealmToggle => !self.guide.open,
            Action::ArmyToggle => !self.army.open,
            _ => return,
        };
        self.close_panels();
        match action {
            Action::Toggle => self.open = open,
            Action::RealmToggle => self.guide.open = open,
            Action::ArmyToggle => {
                self.army.open = open;
                if open {
                    session.prepare_navigation();
                }
            }
            _ => (),
        }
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
            guide: Guide::load(),
            army: ArmyMenu::load(),
        })
        .insert_resource(village_choices::Definitions::load())
        .add_systems(Startup, layout)
        .add_systems(
            PreUpdate,
            input
                .in_set(ConstructionInput)
                .after(HelpInput)
                .after(InputSystems)
                .after(UiSystems::Focus),
        )
        .add_systems(
            Update,
            (
                update_palette,
                update_stocks,
                update_inspector,
                realm_guide::update,
                army_menu::update,
                village_choices::update,
            ),
        );
    }
}

#[derive(Component)]
struct PalettePanel;
#[derive(Component)]
struct PaletteEntries;
#[derive(Component)]
struct StockStrip;
#[derive(Component)]
struct Inspector;
#[derive(Component)]
struct InspectionText;
#[derive(Component)]
enum InspectorTools {
    Gate,
    Workers,
    Field,
    Smokehouse,
}

#[derive(Clone, Copy)]
pub(crate) enum WorkerOrder {
    Automatic,
    Pause,
    Change(i32),
}

#[derive(Clone, Copy, Component)]
enum Action {
    Toggle,
    Category(u8),
    Select(u8),
    Paint(u8),
    PlantTrees,
    LevelGround,
    Upgrade,
    Repair,
    ToggleGate,
    Workers(WorkerOrder),
    Field(u8),
    Choose(u8),
    RealmToggle,
    Lesson(usize),
    Decree(Decree),
    SendTribute,
    CrownResponse { demand: u8, option: u8 },
    RealmSetting,
    ArmyToggle,
    Army(ArmyAction),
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

fn layout(
    mut commands: Commands,
    menu: Res<ConstructionMenu>,
    session: Option<NonSend<Session>>,
    fonts: Res<UiFonts>,
) {
    if !session.is_some_and(|session| session.is_village()) {
        return;
    }
    commands.spawn((
        StockStrip,
        Text::new(""),
        TextFont::from_font_size(16.0).with_font(fonts.roman.clone()),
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
                column_gap: Val::Px(5.0),
                ..default()
            },
            ZIndex(2),
        ))
        .with_children(|panel| {
            button(panel, "Build (B)".into(), Action::Toggle);
            button(panel, "Realm (G)".into(), Action::RealmToggle);
            button(panel, "Army (M)".into(), Action::ArmyToggle);
        });
    realm_guide::layout(&mut commands, &menu.guide);
    army_menu::layout(&mut commands, &menu.army);
    village_choices::layout(&mut commands, &fonts);
    commands
        .spawn((
            Inspector,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(PANEL),
            ZIndex(1),
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(18.0),
                bottom: Val::Px(16.0),
                padding: UiRect::all(Val::Px(12.0)),
                row_gap: Val::Px(8.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                max_width: Val::Percent(75.0),
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|panel| {
            panel.spawn((
                InspectionText,
                Text::new(""),
                TextFont::from_font_size(16.0),
                TextColor(INK),
            ));
            panel
                .spawn(Node {
                    column_gap: Val::Px(5.0),
                    ..default()
                })
                .with_children(|actions| {
                    button(actions, "Upgrade".into(), Action::Upgrade);
                    button(actions, "Repair".into(), Action::Repair);
                });
            for (tools, actions) in [
                (
                    InspectorTools::Gate,
                    &[("Open or close gate", Action::ToggleGate)][..],
                ),
                (
                    InspectorTools::Workers,
                    &[
                        ("Fewer workers", Action::Workers(WorkerOrder::Change(-1))),
                        ("More workers", Action::Workers(WorkerOrder::Change(1))),
                        ("Auto", Action::Workers(WorkerOrder::Automatic)),
                        ("Pause work", Action::Workers(WorkerOrder::Pause)),
                    ],
                ),
                (
                    InspectorTools::Field,
                    &[
                        ("Sow", Action::Field(0)),
                        ("Fallow", Action::Field(1)),
                        ("Rotate crops", Action::Field(2)),
                    ],
                ),
                (
                    InspectorTools::Smokehouse,
                    &[
                        ("Smoke fish", Action::Field(0)),
                        ("Smoke meat", Action::Field(1)),
                    ],
                ),
            ] {
                panel
                    .spawn((
                        tools,
                        Node {
                            display: Display::None,
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(5.0),
                            row_gap: Val::Px(5.0),
                            ..default()
                        },
                    ))
                    .with_children(|row| {
                        for (label, action) in actions {
                            button(row, (*label).into(), *action);
                        }
                    });
            }
        });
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
                        if category as u8 == LAND_CATEGORY
                            || menu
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
                        let label = if definition.id == 38 {
                            format!("{name}\nCost depends on span")
                        } else if cost.is_empty() {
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
                    for (kind, name) in PAINT_NAMES.iter().enumerate() {
                        entries
                            .spawn((
                                Entry(LAND_CATEGORY),
                                Node {
                                    display: Display::None,
                                    flex_shrink: 0.0,
                                    ..default()
                                },
                            ))
                            .with_children(|row| {
                                button(row, (*name).into(), Action::Paint(kind as u8))
                            });
                    }
                    entries
                        .spawn((
                            Entry(LAND_CATEGORY),
                            Node {
                                display: Display::None,
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ))
                        .with_children(|row| {
                            button(
                                row,
                                "Plant trees\n1 Wood per tree".into(),
                                Action::PlantTrees,
                            )
                        });
                    entries
                        .spawn((
                            Entry(LAND_CATEGORY),
                            Node {
                                display: Display::None,
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ))
                        .with_children(|row| {
                            button(row, "Level ground".into(), Action::LevelGround)
                        });
                });
        });
}

fn available(id: u8) -> bool {
    // The remaining earthworks and connected structures need their live geometry and tools.
    !matches!(id, 15 | 23 | 33 | 34)
}

fn input(
    keys: Res<ButtonInput<KeyCode>>,
    help: Res<HelpState>,
    mut menu: ResMut<ConstructionMenu>,
    areas: Query<
        (Ref<Interaction>, Option<&Action>),
        Or<(
            With<Action>,
            With<PalettePanel>,
            With<Inspector>,
            With<RealmPanel>,
            With<ArmyPanel>,
            With<DecisionPanel>,
            With<crate::minimap::MapArea>,
        )>,
    >,
    mut session: Option<NonSendMut<Session>>,
    wheel: Res<AccumulatedMouseScroll>,
    mut scroll: Option<Single<(&mut ScrollPosition, &ComputedNode), With<PaletteEntries>>>,
    mut decision: Option<Single<&mut DecisionPanel>>,
) {
    let Some(session) = session.as_mut().filter(|session| session.is_village()) else {
        return;
    };
    let pointer_over = areas
        .iter()
        .any(|(interaction, _)| *interaction != Interaction::None);
    if menu.pointer_over != pointer_over {
        menu.pointer_over = pointer_over;
    }
    if help.captures_input() {
        if help.is_open() && menu.is_open() {
            menu.close_panels();
        }
        return;
    }
    for (key, action) in [
        (KeyCode::KeyB, Action::Toggle),
        (KeyCode::KeyG, Action::RealmToggle),
        (KeyCode::KeyM, Action::ArmyToggle),
    ] {
        if keys.just_pressed(key) {
            menu.toggle(action, session);
            return;
        }
    }
    if menu.is_open() && keys.just_pressed(KeyCode::Escape) {
        menu.close_panels();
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
            Some(action @ (Action::Toggle | Action::RealmToggle | Action::ArmyToggle)) => {
                menu.toggle(*action, session)
            }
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
            Some(Action::Paint(kind)) => {
                session.choose_paint(*kind);
                menu.open = false;
            }
            Some(Action::PlantTrees) => {
                session.choose_planting();
                menu.open = false;
            }
            Some(Action::LevelGround) => {
                session.choose_levelling();
                menu.open = false;
            }
            Some(Action::Upgrade) => session.upgrade_building(),
            Some(Action::Repair) => session.repair_building(),
            Some(Action::ToggleGate) => session.toggle_gate(),
            Some(Action::Workers(order)) => session.adjust_workers(*order),
            Some(Action::Field(mode)) => session.change_field_mode(*mode),
            Some(Action::Choose(option)) => {
                if let Some(panel) = decision.as_mut()
                    && let Some(kind) = panel.kind
                {
                    panel.notice = session.answer_choice(kind, *option);
                }
            }
            Some(Action::Lesson(chapter)) => menu.guide.choose(*chapter),
            Some(Action::Decree(decree)) => menu.guide.decree(session, *decree),
            Some(Action::SendTribute) => menu.guide.send_tribute(session),
            Some(Action::CrownResponse { demand, option }) => {
                menu.guide.answer_crown(session, *demand, *option)
            }
            Some(Action::RealmSetting) => menu.guide.toggle_setting(),
            Some(Action::Army(order)) => menu.army.apply(session, *order),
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
            Action::ArmyToggle => menu.army.open,
            _ => realm_guide::selected(&menu.guide, *action).is_some(),
        };
        let next = if matches!(action, Action::Choose(_)) {
            village_choices::button_color(*interaction)
        } else if selected || *interaction != Interaction::None {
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

type InspectionState = (u64, Option<crate::session::BuildingKey>, &'static str, bool);

fn update_inspector(
    session: Option<NonSend<Session>>,
    menu: Res<ConstructionMenu>,
    help: Res<HelpState>,
    panel: Option<Single<&mut Node, With<Inspector>>>,
    mut tools: Query<(&InspectorTools, &mut Node), Without<Inspector>>,
    text: Option<Single<&mut Text, With<InspectionText>>>,
    mut previous: Local<Option<InspectionState>>,
) {
    let (Some(session), Some(mut panel), Some(mut text)) = (session, panel, text) else {
        return;
    };
    let state = (
        session.revision(),
        session.selected(),
        session.building_notice(),
        menu.is_open() || help.is_open(),
    );
    if *previous == Some(state) {
        return;
    }
    *previous = Some(state);
    panel.display = Display::None;
    if state.3 {
        return;
    }
    let (Some(key), Some((index, tier))) = (state.1, session.inspect_building()) else {
        return;
    };
    panel.display = Display::Flex;
    let definition = &menu.definitions[usize::from(key.kind)];
    let health = session.world().building_health();
    let at = index as usize * 3;
    let mut label = format!(
        "{} | Tier {}\nCondition {:.0}/{:.0}",
        definition.name,
        tier + 1,
        health[at],
        health[at + 1],
    );
    if tier < definition.max_tier {
        let cost = game_core::upgrade_cost_flat(key.kind, tier + 1);
        add_cost(&mut label, "Upgrade", &cost);
    }
    if health[at] < health[at + 1] - 0.5 {
        let repair = session.world().repair_cost(index);
        add_cost(&mut label, "Repair", &repair);
    }
    let workforce = session.workforce(index);
    if let Some([_, max, want, staff, scaled]) = workforce {
        let target = match want {
            -1 => "automatic".into(),
            0 => "paused".into(),
            value => format!("{value} requested"),
        };
        label.push_str(&format!("\nWorkers {staff}/{max} ({target})"));
        if scaled != 0 {
            label.push_str("\nToo few workers in the village");
        }
    }
    let world = session.world();
    let field = world.field_info(index);
    if let [fertility, mode, resting] = field.as_slice() {
        let rotation = match (*mode, *resting) {
            (0, _) => "Sowing",
            (1, _) => "Fallow",
            (_, 0) => "Rotating (sowing)",
            _ => "Rotating (resting)",
        };
        label.push_str(&format!(
            "\nSoil {:.0}% | {rotation}",
            *fertility as f32 * 0.01
        ));
    }
    let smoke = world.smoke_mode(index);
    if smoke >= 0 {
        label.push_str(if smoke == 0 {
            "\nSmoking fish"
        } else {
            "\nSmoking meat"
        });
    }
    let stone_gate = key.kind == 22 && tier >= 2;
    if stone_gate {
        label.push_str(if world.gates_shut_flat().contains(&index) {
            "\nGate closed"
        } else {
            "\nGate open"
        });
    }
    if !state.2.is_empty() {
        label.push('\n');
        label.push_str(state.2);
    }
    text.0 = label;
    for (tools, mut row) in &mut tools {
        let show = match tools {
            InspectorTools::Gate => stone_gate,
            InspectorTools::Workers => workforce.is_some(),
            InspectorTools::Field => !field.is_empty(),
            InspectorTools::Smokehouse => smoke >= 0,
        };
        row.display = if show { Display::Flex } else { Display::None };
    }
}

fn add_cost(label: &mut String, operation: &str, cost: &[i32]) {
    if cost.is_empty() {
        return;
    }
    label.push_str(&format!(
        "\n{operation} {}",
        cost.chunks_exact(2)
            .map(|pair| format!("{} {}", pair[1], RESOURCES[pair[0] as usize]))
            .collect::<Vec<_>>()
            .join(", ")
    ));
}
