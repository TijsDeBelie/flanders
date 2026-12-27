#![allow(deprecated)] // Interaction gives the HUD a pointer hit area without a picking backend.

use bevy::{prelude::*, ui::FocusPolicy};

use crate::{
    construction::{ConstructionInput, ConstructionMenu},
    help::HelpState,
    scene::WorldScene,
    session::Session,
};

/// The troop groups as the core numbers them (battlefield.ts `TROOP_GROUPS`), and all of them.
const GROUPS: [&str; 5] = ["Infantry", "Archers", "Knights", "Siege", "All troops"];
/// battlefield.ts `ORDER_NAMES`.
const ORDER_NAMES: [&str; 7] = [
    "Automatic",
    "Hold line",
    "Attack here",
    "Fall back",
    "Flank",
    "Aggressive",
    "Defensive",
];
/// Stances, from this order on, need no point on the field.
const FIRST_STANCE: u8 = 5;

/// An order's button: the core's number, its words with the key, and its note.
const ORDERS: [(u8, &str, &str); 7] = [
    (
        1,
        "Hold (H)",
        "Hold this point. Spearmen brace against enemies in front of them.",
    ),
    (
        2,
        "Attack (J)",
        "Advance and focus on enemies near the point.",
    ),
    (
        3,
        "Fall back (V)",
        "Break contact and regroup at a point.",
    ),
    (
        4,
        "Flank (L)",
        "Move around the enemy to the selected flank before engaging.",
    ),
    (
        5,
        "Aggressive (F7)",
        "Stance: fight harder (+15% damage) but take 10% more, and look further for a fight.",
    ),
    (
        6,
        "Defensive (F8)",
        "Stance: fight tighter (−10% damage) and take 15% less; steadier nerve, less eager to chase.",
    ),
    (
        0,
        "Clear order (F9)",
        "Clear the selected troop group's order.",
    ),
];

/// What to click for an order that needs a point (ui.ts `BATTLE_TARGET_HINTS`).
fn target_hint(mode: u8) -> &'static str {
    match mode {
        1 => "Click the position to hold · Esc cancels",
        2 => "Click the enemy or position to attack · Esc cancels",
        3 => "Click a safe position to regroup · Esc cancels",
        _ => "Click a point around the enemy to flank · Esc cancels",
    }
}

/// The orders in force, one word for all when they agree (ui.ts `battleControls`).
fn orders_in_force(modes: &[u8]) -> String {
    let name = |mode: u8| {
        ORDER_NAMES
            .get(usize::from(mode))
            .copied()
            .unwrap_or("Automatic")
    };
    if let [first, rest @ ..] = modes
        && *first != 0
        && rest.iter().all(|mode| mode == first)
    {
        return format!("All troops · {}", name(*first));
    }
    modes
        .iter()
        .zip(GROUPS)
        .filter(|(mode, _)| **mode != 0)
        .map(|(mode, group)| format!("{group} · {}", name(*mode)))
        .collect::<Vec<_>>()
        .join(" / ")
}

#[derive(Resource)]
pub(crate) struct BattleControls {
    group: u8,
    /// The order that waits for a click on the field.
    point: Option<u8>,
    notice: &'static str,
    pub(crate) consumed_click: bool,
    /// Are the orders for whole troop groups laid out over the company bar?
    orders: bool,
    /// The command screen (K): both sides' strength and every troop type's health and morale.
    screen: bool,
}

impl BattleControls {
    pub(crate) fn waiting_for_point(&self) -> bool {
        self.point.is_some()
    }

    pub(crate) fn screen_open(&self) -> bool {
        self.screen
    }

    /// Gives the chosen group an order: a stance at once, any other after a click on the field.
    fn give(&mut self, session: &mut Session, mode: u8) {
        if (1..FIRST_STANCE).contains(&mode) {
            self.point = Some(mode);
            self.notice = "";
            return;
        }
        self.point = None;
        self.notice = if !session.command_battle(self.group, mode, Vec2::ZERO) {
            "Order unavailable"
        } else if mode == 0 {
            "Orders cleared"
        } else {
            ""
        };
    }

    /// Opens the command screen (the start panel `battle`, for captures).
    pub(crate) fn open_screen(&mut self) {
        self.screen = true;
    }
}

impl Default for BattleControls {
    fn default() -> Self {
        Self {
            group: 4,
            point: None,
            notice: "",
            consumed_click: false,
            orders: false,
            screen: false,
        }
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct BattleInput;

pub struct BattleControlsPlugin;

impl Plugin for BattleControlsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BattleControls>()
            .add_systems(Startup, layout)
            .add_systems(
                PreUpdate,
                input
                    .in_set(BattleInput)
                    .run_if(crate::close_camera::strategy_controls)
                    .after(ConstructionInput)
                    .after(crate::key_bindings::BindingsInput),
            )
            .add_systems(Update, (draw, mark_orders, draw_bribe, command_screen));
    }
}

#[derive(Component)]
pub(crate) struct OrdersHud;

#[derive(Component)]
struct OrdersText;

/// What the orders' panel shows only when it is laid out.
#[derive(Component)]
struct OrdersRow;

/// A button of the battle orders.
#[derive(Component, Clone, Copy, PartialEq)]
pub(crate) enum OrderButton {
    Group(u8),
    Order(u8),
    /// Lays the orders out over the company bar, or puts them away.
    Lay,
}

#[derive(Component)]
pub(crate) struct BribeButton;

/// The command screen's panel (commandscreen.ts `CommandScreen`).
#[derive(Component)]
struct CommandScreen;

/// commandscreen.ts `ROSTER_STRIDE`, `ROSTER_KINDS`, `KIND_NAMES`.
const ROSTER_STRIDE: usize = 7;
const ROSTER_KINDS: usize = 8;
const KIND_NAMES: [&str; 8] = [
    "Spearmen",
    "Archers",
    "Swordsmen",
    "Knights",
    "Catapults",
    "Rams",
    "Militia",
    "Crossbowmen",
];

/// One troop type of one side in the field (commandscreen.ts `RosterRow`).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct RosterRow {
    kind: usize,
    alive: u32,
    hp: f32,
    max_hp: f32,
    running: u32,
    steady: u32,
    veterans: u32,
    morale: f32,
}

/// One side's troop types with men in the field, and the side's totals (morale averaged over its men).
fn side_summary(flat: &[f32], side: usize) -> (Vec<RosterRow>, RosterRow) {
    let mut rows = Vec::new();
    let mut total = RosterRow::default();
    let mut morale = 0.0;
    for kind in 0..ROSTER_KINDS {
        let o = (side * ROSTER_KINDS + kind) * ROSTER_STRIDE;
        let Some(r) = flat.get(o..o + ROSTER_STRIDE) else {
            continue;
        };
        if r[0] <= 0.0 {
            continue;
        }
        let row = RosterRow {
            kind,
            alive: r[0] as u32,
            hp: r[1],
            max_hp: r[2],
            running: r[3] as u32,
            steady: r[4] as u32,
            veterans: r[5] as u32,
            morale: r[6],
        };
        total.alive += row.alive;
        total.hp += row.hp;
        total.max_hp += row.max_hp;
        total.running += row.running;
        morale += row.morale * row.alive as f32;
        rows.push(row);
    }
    total.morale = if total.alive > 0 {
        morale / total.alive as f32
    } else {
        0.0
    };
    (rows, total)
}

pub(crate) fn order_button(row: &mut ChildSpawnerCommands, order: OrderButton, name: &str, tip: &str) {
    row.spawn((
        order,
        Interaction::None,
        FocusPolicy::Block,
        crate::audio::ClickSound,
        crate::tooltip::Tip(tip.into()),
        BackgroundColor(ORDER),
        BorderColor::all(ORDER_EDGE),
        Node {
            padding: UiRect::axes(Val::Px(7.0), Val::Px(4.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        },
    ))
    .with_child((
        Text::new(name),
        TextFont::from_font_size(13.0),
        TextColor(CREAM),
    ));
}

fn layout(
    mut commands: Commands,
    fonts: Res<crate::ui_fonts::UiFonts>,
    session: Option<NonSend<Session>>,
) {
    if session.is_none() {
        return;
    }
    commands.spawn((
        CommandScreen,
        Interaction::None,
        FocusPolicy::Block,
        // over the goals card and the minimap: this view stands in for the village interface
        GlobalZIndex(5),
        BackgroundColor(Color::srgba_u8(32, 25, 18, 250)),
        BorderColor::all(Color::srgb_u8(110, 85, 50)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(108.0),
            left: Val::Px(14.0),
            width: Val::Px(560.0),
            padding: UiRect::all(Val::Px(14.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(4.0)),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(8.0),
            display: Display::None,
            ..default()
        },
    ));
    commands.spawn((
        OrdersHud,
        Interaction::None,
        FocusPolicy::Block,
        BackgroundColor(Color::srgb_u8(46, 37, 26)),
        Node {
            position_type: PositionType::Absolute,
            // `raid_alert::make_room` stands it on the company bar and sets its width.
            bottom: Val::Px(14.0),
            left: Val::Px(216.0),
            padding: UiRect::all(Val::Px(8.0)),
            max_width: Val::Px(660.0),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(4.0)),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(5.0),
            display: Display::None,
            ..default()
        },
        BorderColor::all(ORDER_EDGE),
    )).with_children(|panel| {
        panel.spawn((
            OrdersRow,
            Text::new("Orders by troop group"),
            TextFont::from_font_size(15.0).with_font(fonts.display.clone()),
            TextColor(Color::srgb_u8(217, 181, 106)),
        ));
        let row = Node {
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(4.0),
            row_gap: Val::Px(4.0),
            ..default()
        };
        panel.spawn((OrdersRow, row.clone())).with_children(|row| {
            for (group, name) in [(4, "All (F2)"), (0, "Infantry (F3)"), (1, "Archers (F4)"), (2, "Knights (F5)"), (3, "Siege (F6)")] {
                order_button(row, OrderButton::Group(group), name, "");
            }
        });
        panel.spawn((OrdersRow, row)).with_children(|row| {
            for (mode, name, tip) in ORDERS {
                order_button(row, OrderButton::Order(mode), name, tip);
            }
        });
        panel.spawn((
            OrdersText,
            Text::new(""),
            TextFont::from_font_size(13.5),
            TextColor(CREAM),
        ));
        panel.spawn((
            Interaction::None,
            FocusPolicy::Block,
            BribeButton,
            crate::audio::ClickSound,
            crate::tooltip::Tip::default(),
            BackgroundColor(Color::srgb_u8(104, 77, 41)),
            Node {
                padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                display: Display::None,
                ..default()
            },
        )).with_child((Text::new(""), TextFont::from_font_size(15.0), TextColor(CREAM)));
    });
}

pub(crate) fn input(
    keys: Res<crate::key_bindings::StrategyKeys>,
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    scene: Res<WorldScene>,
    help: Res<HelpState>,
    menu: Res<ConstructionMenu>,
    hud: Option<Single<&Interaction, With<OrdersHud>>>,
    bribe: Option<Single<&Interaction, With<BribeButton>>>,
    buttons: Query<(&Interaction, &OrderButton)>,
    session: Option<NonSendMut<Session>>,
    mut battle: ResMut<BattleControls>,
    companies: Res<crate::companies::CompanyControl>,
) {
    if battle.consumed_click {
        battle.consumed_click = false;
    }
    let Some(mut session) = session else { return };
    if session.is_replay() {
        return;
    }
    if !session.world().battle_active() {
        if battle.point.is_some() || !battle.notice.is_empty() || battle.group != 4 {
            *battle = BattleControls::default();
        }
        return;
    }
    if help.captures_input() || menu.captures_input() {
        return;
    }
    if mouse.just_pressed(MouseButton::Left)
        && bribe.is_some_and(|interaction| **interaction == Interaction::Pressed)
    {
        battle.notice = session.bribe_raiders();
        battle.point = None;
        battle.consumed_click = true;
        return;
    }
    if mouse.just_pressed(MouseButton::Left)
        && let Some((_, button)) = buttons
            .iter()
            .find(|(interaction, _)| **interaction != Interaction::None)
    {
        match *button {
            OrderButton::Group(group) => {
                battle.group = group;
                battle.notice = "";
            }
            OrderButton::Order(mode) => battle.give(&mut session, mode),
            OrderButton::Lay => battle.orders = !battle.orders,
        }
        battle.consumed_click = true;
        return;
    }
    if mouse.just_pressed(MouseButton::Left)
        && hud.is_some_and(|interaction| **interaction != Interaction::None)
    {
        battle.consumed_click = true;
        return;
    }
    if keys.just_pressed(KeyCode::KeyK) {
        battle.screen = !battle.screen;
    }
    for (group, key) in [
        KeyCode::F3,
        KeyCode::F4,
        KeyCode::F5,
        KeyCode::F6,
        KeyCode::F2,
    ]
    .into_iter()
    .enumerate()
    {
        if keys.just_pressed(key) {
            battle.group = group as u8;
            battle.notice = "";
        }
    }
    if keys.just_pressed(KeyCode::Escape) && battle.point.is_some() {
        battle.point = None;
    }
    for (key, mode) in [
        (KeyCode::KeyH, 1),
        (KeyCode::KeyJ, 2),
        (KeyCode::KeyV, 3),
        (KeyCode::KeyL, 4),
        (KeyCode::F7, 5),
        (KeyCode::F8, 6),
        (KeyCode::F9, 0),
    ] {
        // with companies selected, L holds their line (companies.rs)
        if keys.just_pressed(key) && !(key == KeyCode::KeyL && companies.wants_right()) {
            battle.give(&mut session, mode);
        }
    }
    if let Some(mode) = battle.point
        && mouse.just_pressed(MouseButton::Left)
    {
        battle.consumed_click = true;
        let at = window
            .cursor_position()
            .and_then(|cursor| camera.0.viewport_to_world(camera.1, cursor).ok())
            .and_then(|ray| scene.ground().pick(ray));
        if let Some(at) = at {
            battle.notice =
                if session.command_battle(battle.group, mode, at + scene.ground().origin()) {
                    battle.point = None;
                    ""
                } else {
                    "Order unavailable at this position"
                };
        }
    }
}

fn draw(
    session: Option<NonSend<Session>>,
    battle: Res<BattleControls>,
    help: Res<HelpState>,
    menu: Res<ConstructionMenu>,
    companies: Res<crate::companies::CompanyControl>,
    hud: Option<Single<&mut Node, With<OrdersHud>>>,
    text: Option<Single<(&mut Text, &mut Node), (With<OrdersText>, Without<OrdersHud>, Without<OrdersRow>)>>,
    mut rows: Query<&mut Node, (With<OrdersRow>, Without<OrdersHud>)>,
) {
    let (Some(session), Some(mut hud), Some(text)) = (session, hud, text) else {
        return;
    };
    let (mut text, mut line) = text.into_inner();
    let set = |node: &mut Mut<Node>, shown: bool| {
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    };
    let fighting = !session.is_replay()
        && session.world().battle_active()
        && !help.is_open()
        && !menu.is_open();
    if !fighting {
        set(&mut hud, false);
        return;
    }
    // The orders for everyone make way for those of the selected companies, as in the browser.
    let free = companies.selected.is_empty();
    let laid = battle.orders && free;
    for mut row in &mut rows {
        set(&mut row, laid);
    }
    let status = battle
        .point
        .map_or(battle.notice, target_hint);
    let force = if laid { orders_in_force(&session.world().battle_orders(0)) } else { String::new() };
    let words = [force.as_str(), status]
        .into_iter()
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    // An order that waits for a click says so also when the panel is put away: the keys work too.
    let told = free && !words.is_empty();
    set(&mut line, told);
    if text.0 != words {
        text.0 = words;
    }
    // (the button to pay the raiders off is here)
    set(&mut hud, laid || told || session.world().bribe_price() >= 0);
}

/// Marks the chosen group and the order that waits for a point, and lights the button under the
/// pointer. The clear button is there only while there is something to clear.
fn mark_orders(
    session: Option<NonSend<Session>>,
    battle: Res<BattleControls>,
    mut buttons: Query<(
        &OrderButton,
        &Interaction,
        &mut BackgroundColor,
        &mut BorderColor,
        &mut Node,
    )>,
) {
    let Some(session) = session.filter(|session| session.world().battle_active()) else {
        return;
    };
    let given = session
        .world()
        .battle_orders(0)
        .iter()
        .any(|&mode| mode != 0);
    for (button, interaction, mut colour, mut edge, mut node) in &mut buttons {
        let on = match *button {
            OrderButton::Group(group) => group == battle.group,
            OrderButton::Order(mode) => battle.point == Some(mode),
            OrderButton::Lay => battle.orders,
        };
        let lit = *interaction != Interaction::None;
        colour.set_if_neq(BackgroundColor(if on {
            ORDER_ON
        } else if lit {
            ORDER_LIT
        } else {
            ORDER
        }));
        edge.set_if_neq(BorderColor::all(if on { CREAM } else { ORDER_EDGE }));
        let display = if *button == OrderButton::Order(0) && !given {
            Display::None
        } else {
            Display::Flex
        };
        if node.display != display {
            node.display = display;
        }
    }
}

fn draw_bribe(
    session: Option<NonSend<Session>>,
    button: Option<Single<(&mut Node, &Children, &mut crate::tooltip::Tip), With<BribeButton>>>,
    mut labels: Query<(&mut Text, &mut TextColor)>,
) {
    let (Some(session), Some(mut button)) = (session, button) else {
        return;
    };
    let world = session.world();
    let price = world.bribe_price();
    let display = if price >= 0 { Display::Flex } else { Display::None };
    if button.0.display != display {
        button.0.display = display;
    }
    if price >= 0
        && let Some(&child) = button.1.first()
        && let Ok((mut text, mut color)) = labels.get_mut(child)
    {
        let greed = world.bribe_greed();
        let label = format!("Pay the raiders {price} gold  ·  Greed {greed}");
        let short = price - world.stocks()[GOLD];
        color.set_if_neq(TextColor(if short > 0 { SOFT } else { CREAM }));
        if text.0 != label {
            text.0 = label;
        }
        button.2.set_if_neq(crate::tooltip::Tip(bribe_note(price, short, greed)));
    }
}

/// The store the raiders are paid from.
const GOLD: usize = 8;

/// What paying the raiders off costs besides the coins (bribe.ts `bribeOffer`); `short` is how
/// much gold is missing.
fn bribe_note(price: i32, short: i32, greed: u32) -> String {
    let mut note = format!(
        "Pay them off\nFor {price} gold the raiders turn back. They will return sooner and stronger, and a victory's glory and loot are forgone."
    );
    if greed > 0 {
        note += "\n-You paid them not long ago: they ask more, and will be back even sooner. Their greed fades each day.";
    }
    if short > 0 {
        note += &format!("\n!You need {short} more gold in the stores.");
    }
    note
}

#[cfg(test)]
#[test]
fn the_ransom_says_what_it_costs() {
    assert!(!bribe_note(40, -10, 0).contains('!'));
    assert!(bribe_note(40, 12, 2).ends_with("!You need 12 more gold in the stores."));
}

const CREAM: Color = Color::srgb_u8(238, 224, 193);
const ORDER: Color = Color::srgb_u8(58, 45, 31);
const ORDER_LIT: Color = Color::srgb_u8(84, 66, 44);
const ORDER_ON: Color = Color::srgb_u8(122, 90, 44);
const ORDER_EDGE: Color = Color::srgb_u8(107, 85, 54);
const SOFT: Color = Color::srgb_u8(186, 168, 136);

/// The browser's `.cs-bar`: green above 60%, amber above 30%, red below.
fn meter(parent: &mut ChildSpawnerCommands, share: f32) {
    let share = share.clamp(0.0, 1.0);
    let colour = if share > 0.6 {
        Color::srgb_u8(110, 160, 80)
    } else if share > 0.3 {
        Color::srgb_u8(214, 160, 60)
    } else {
        Color::srgb_u8(186, 64, 48)
    };
    parent
        .spawn((
            Node {
                width: Val::Px(70.0),
                height: Val::Px(7.0),
                border_radius: BorderRadius::all(Val::Px(2.0)),
                overflow: Overflow::clip(),
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(Color::srgba_u8(0, 0, 0, 120)),
        ))
        .with_child((
            Node {
                width: Val::Percent(share * 100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(colour),
        ));
}

fn label(parent: &mut ChildSpawnerCommands, text: String, size: f32, colour: Color) {
    parent.spawn((
        Text::new(text),
        TextFont::from_font_size(size),
        TextColor(colour),
    ));
}

fn share(row: &RosterRow) -> f32 {
    if row.max_hp > 0.0 {
        row.hp / row.max_hp
    } else {
        0.0
    }
}

/// One side's troops (commandscreen.ts `rosterHtml`).
fn roster(parent: &mut ChildSpawnerCommands, title: &str, rows: &[RosterRow]) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_basis: Val::ZERO,
            row_gap: Val::Px(5.0),
            ..default()
        })
        .with_children(|column| {
            label(column, title.into(), 16.0, CREAM);
            if rows.is_empty() {
                label(column, "No soldiers in the field.".into(), 13.0, SOFT);
            }
            for row in rows {
                column
                    .spawn(Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(2.0),
                        ..default()
                    })
                    .with_children(|line| {
                        let stars = if row.veterans > 0 {
                            format!(" · {} veteran{}", row.veterans, if row.veterans == 1 { "" } else { "s" })
                        } else {
                            String::new()
                        };
                        label(
                            line,
                            format!("{} {}{stars}", row.alive, KIND_NAMES[row.kind]),
                            14.0,
                            CREAM,
                        );
                        line.spawn(Node {
                            column_gap: Val::Px(6.0),
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|meters| {
                            meter(meters, share(row));
                            meter(meters, row.morale);
                            let flags = if row.running > 0 {
                                format!("{} fleeing", row.running)
                            } else if row.steady > 0 {
                                format!("{} rallied", row.steady)
                            } else {
                                String::new()
                            };
                            label(meters, flags, 12.0, SOFT);
                        });
                    });
            }
        });
}

/// The command screen during a battle (K): the strength of both sides, then each troop type
/// with its health and morale. It refreshes a few times a second.
fn command_screen(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    mut battle: ResMut<BattleControls>,
    screen: Option<Single<(Entity, &mut Node), With<CommandScreen>>>,
    time: Res<Time>,
    mut seen: Local<(f32, Vec<i32>, bool)>,
    companies: Res<crate::companies::CompanyControl>,
) {
    let (Some(session), Some(screen)) = (session, screen) else {
        return;
    };
    let (entity, mut node) = screen.into_inner();
    // The view closes when the battle ends.
    let active = session.world().battle_active();
    if seen.2 && !active && battle.screen {
        battle.screen = false;
    }
    seen.2 = active;
    let display = if battle.screen {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != display {
        node.display = display;
        seen.1.clear();
    }
    if !battle.screen {
        return;
    }
    seen.0 -= time.delta_secs();
    if seen.0 > 0.0 {
        return;
    }
    seen.0 = 0.25;
    let flat = session.world().battle_roster();
    let cos = companies.rows();
    let mut key: Vec<i32> = flat.iter().map(|v| (v * 100.0) as i32).collect();
    for (id, _, alive, hp, morale, order) in &cos {
        key.extend([
            i32::from(*id),
            *alive as i32,
            (hp * 20.0) as i32,
            (morale * 20.0) as i32,
            order.len() as i32,
            i32::from(companies.selected.contains(id)),
        ]);
    }
    if key == seen.1 {
        return;
    }
    seen.1 = key;
    let (mine, my_total) = side_summary(&flat, 0);
    let (theirs, their_total) = side_summary(&flat, 1);
    commands
        .entity(entity)
        .despawn_children()
        .with_children(|panel| {
            panel
                .spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(12.0),
                    ..default()
                })
                .with_children(|top| {
                    for (name, total) in [("Defenders", &my_total), ("Attackers", &their_total)] {
                        top.spawn(Node {
                            flex_direction: FlexDirection::Column,
                            flex_grow: 1.0,
                            row_gap: Val::Px(3.0),
                            ..default()
                        })
                        .with_children(|side| {
                            let fleeing = if total.running > 0 {
                                format!(" · {} fleeing", total.running)
                            } else {
                                String::new()
                            };
                            label(side, format!("{name} · {} men{fleeing}", total.alive), 15.0, CREAM);
                            side.spawn(Node {
                                column_gap: Val::Px(6.0),
                                ..default()
                            })
                            .with_children(|meters| {
                                meter(meters, share(total));
                                meter(meters, total.morale);
                            });
                        });
                        if name == "Defenders" {
                            label(top, "vs".into(), 14.0, SOFT);
                        }
                    }
                });
            panel
                .spawn(Node {
                    column_gap: Val::Px(16.0),
                    ..default()
                })
                .with_children(|columns| {
                    roster(columns, "Your troops", &mine);
                    roster(columns, "The enemy", &theirs);
                });
            if !cos.is_empty() {
                label(panel, "Companies".into(), 15.0, CREAM);
                for (id, kind, alive, hp, morale, order) in &cos {
                    let selected = companies.selected.contains(id);
                    panel
                        .spawn((
                            crate::companies::CoButton::Company(*id),
                            Interaction::None,
                            FocusPolicy::Block,
                            crate::audio::ClickSound,
                            BackgroundColor(if selected {
                                Color::srgba_u8(217, 181, 106, 60)
                            } else {
                                Color::NONE
                            }),
                            Node {
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(8.0),
                                padding: UiRect::axes(Val::Px(4.0), Val::Px(2.0)),
                                ..default()
                            },
                        ))
                        .with_children(|row| {
                            label(
                                row,
                                format!("{alive} {}", KIND_NAMES[usize::from(*kind).min(7)]),
                                13.5,
                                CREAM,
                            );
                            meter(row, *hp);
                            meter(row, *morale);
                            label(row, order.clone(), 12.0, SOFT);
                        });
                }
            }
            label(
                panel,
                "Health and morale bars: green is good, red is breaking. Click a company to select it (Shift adds). K closes this view; orders are still given on the field.".into(),
                12.0,
                SOFT,
            );
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_in_force_read_as_in_the_browser() {
        assert_eq!(orders_in_force(&[0, 0, 0, 0]), "");
        assert_eq!(orders_in_force(&[]), "");
        assert_eq!(orders_in_force(&[1, 1, 1, 1]), "All troops · Hold line");
        assert_eq!(
            orders_in_force(&[2, 0, 4, 0]),
            "Infantry · Attack here / Knights · Flank"
        );
    }

    #[test]
    fn a_side_sums_its_troops() {
        let mut flat = vec![0.0f32; 2 * ROSTER_KINDS * ROSTER_STRIDE];
        // side 0: 10 spearmen at half health, morale 0.8; 5 archers, morale 0.2, 2 fleeing
        flat[..7].copy_from_slice(&[10.0, 50.0, 100.0, 0.0, 0.0, 3.0, 0.8]);
        flat[7..14].copy_from_slice(&[5.0, 40.0, 40.0, 2.0, 0.0, 0.0, 0.2]);
        let (rows, total) = side_summary(&flat, 0);
        assert_eq!(rows.len(), 2);
        assert_eq!(total.alive, 15);
        assert_eq!(total.running, 2);
        assert!((total.morale - 0.6).abs() < 1e-5);
        assert!((share(&total) - 90.0 / 140.0).abs() < 1e-5);
        assert!(side_summary(&flat, 1).0.is_empty());
        assert!(side_summary(&[], 0).0.is_empty());
    }
}
