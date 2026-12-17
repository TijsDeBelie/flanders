#![allow(deprecated)] // Interaction gives the HUD a pointer hit area without a picking backend.

use bevy::{prelude::*, ui::FocusPolicy};

use crate::{
    construction::{ConstructionInput, ConstructionMenu},
    help::HelpState,
    scene::WorldScene,
    session::Session,
};

const GROUPS: [&str; 5] = ["Infantry", "Archers", "Cavalry", "Engines", "All troops"];

#[derive(Resource)]
pub(crate) struct BattleControls {
    group: u8,
    point: Option<(u8, &'static str)>,
    notice: &'static str,
    pub(crate) consumed_click: bool,
    /// The command screen (K): both sides' strength and every troop type's health and morale.
    screen: bool,
}

impl BattleControls {
    pub(crate) fn waiting_for_point(&self) -> bool {
        self.point.is_some()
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
            .add_systems(Update, (draw, draw_bribe, command_screen));
    }
}

#[derive(Component)]
pub(crate) struct OrdersHud;

#[derive(Component)]
struct OrdersText;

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

fn layout(mut commands: Commands, session: Option<NonSend<Session>>) {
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
            top: Val::Px(108.0),
            // Beside the ledger on the right, not under it.
            right: Val::Px(400.0),
            padding: UiRect::all(Val::Px(10.0)),
            max_width: Val::Percent(40.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(6.0),
            display: Display::None,
            ..default()
        },
    )).with_children(|panel| {
        panel.spawn((
            OrdersText,
            Text::new(""),
            TextFont::from_font_size(15.0),
            TextColor(CREAM),
        ));
        panel.spawn((
            Interaction::None,
            FocusPolicy::Block,
            BribeButton,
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
    for (key, mode, label) in [
        (KeyCode::KeyH, 1, "Hold position"),
        (KeyCode::KeyJ, 2, "Focus attack"),
        (KeyCode::KeyV, 3, "Fall back"),
        (KeyCode::KeyL, 4, "Flank"),
    ] {
        // with companies selected, L holds their line (companies.rs)
        if keys.just_pressed(key) && !(key == KeyCode::KeyL && companies.wants_right()) {
            battle.point = Some((mode, label));
            battle.notice = "";
        }
    }
    for (key, mode, label) in [
        (KeyCode::F7, 5, "Aggressive stance"),
        (KeyCode::F8, 6, "Defensive stance"),
        (KeyCode::F9, 0, "Orders cleared"),
    ] {
        if keys.just_pressed(key) {
            battle.notice = if session.command_battle(battle.group, mode, Vec2::ZERO) {
                label
            } else {
                "Order unavailable"
            };
            battle.point = None;
        }
    }
    if let Some((mode, label)) = battle.point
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
                    label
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
    hud: Option<Single<&mut Node, With<OrdersHud>>>,
    text: Option<Single<&mut Text, With<OrdersText>>>,
    mut visible: Local<bool>,
) {
    let (Some(session), Some(mut hud), Some(mut text)) = (session, hud, text) else {
        return;
    };
    let show = !session.is_replay() && session.world().battle_active() && !help.is_open() && !menu.is_open();
    if *visible != show {
        *visible = show;
        hud.display = if show { Display::Flex } else { Display::None };
    } else if !battle.is_changed() {
        return;
    }
    if !show {
        return;
    }
    let status = battle.point.map_or_else(
        || battle.notice.to_owned(),
        |(_, label)| format!("{label} | Click the battlefield"),
    );
    text.0 = format!(
        "Battle orders | {}\nF2 all | F3 infantry | F4 archers\nF5 cavalry | F6 engines\nH hold | J focus | V fall back | L flank\nF7 aggressive | F8 defensive | F9 clear\n{status}",
        GROUPS[usize::from(battle.group)],
    );
}

fn draw_bribe(
    session: Option<NonSend<Session>>,
    button: Option<Single<(&mut Node, &Children), With<BribeButton>>>,
    mut labels: Query<&mut Text>,
) {
    let (Some(session), Some(mut button)) = (session, button) else {
        return;
    };
    let world = session.world();
    let price = world.bribe_price();
    button.0.display = if price >= 0 { Display::Flex } else { Display::None };
    if price >= 0
        && let Some(&child) = button.1.first()
        && let Ok(mut text) = labels.get_mut(child)
    {
        let label = format!("Pay the raiders {price} gold  ·  Greed {}", world.bribe_greed());
        if text.0 != label {
            text.0 = label;
        }
    }
}

const CREAM: Color = Color::srgb_u8(238, 224, 193);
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
                            format!(" ★{}", row.veterans)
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
