#![allow(deprecated)] // Interaction gives the HUD a pointer hit area without a picking backend.

use bevy::{input::InputSystems, prelude::*, ui::FocusPolicy};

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
}

impl Default for BattleControls {
    fn default() -> Self {
        Self {
            group: 4,
            point: None,
            notice: "",
            consumed_click: false,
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
                    .after(ConstructionInput)
                    .after(InputSystems),
            )
            .add_systems(Update, draw);
    }
}

#[derive(Component)]
struct OrdersHud;

fn layout(mut commands: Commands, session: Option<NonSend<Session>>) {
    if session.is_none() {
        return;
    }
    commands.spawn((
        OrdersHud,
        Interaction::None,
        FocusPolicy::Block,
        Text::new(""),
        TextFont::from_font_size(15.0),
        TextColor(Color::srgb_u8(238, 224, 193)),
        BackgroundColor(Color::srgb_u8(46, 37, 26)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(108.0),
            // Beside the ledger on the right, not under it.
            right: Val::Px(400.0),
            padding: UiRect::all(Val::Px(10.0)),
            max_width: Val::Percent(40.0),
            display: Display::None,
            ..default()
        },
    ));
}

fn input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    scene: Res<WorldScene>,
    help: Res<HelpState>,
    menu: Res<ConstructionMenu>,
    hud: Option<Single<&Interaction, With<OrdersHud>>>,
    session: Option<NonSendMut<Session>>,
    mut battle: ResMut<BattleControls>,
) {
    if battle.consumed_click {
        battle.consumed_click = false;
    }
    let Some(mut session) = session else { return };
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
        && hud.is_some_and(|interaction| **interaction != Interaction::None)
    {
        battle.consumed_click = true;
        return;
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
        if keys.just_pressed(key) {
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
    hud: Option<Single<(&mut Node, &mut Text), With<OrdersHud>>>,
    mut visible: Local<bool>,
) {
    let (Some(session), Some(mut hud)) = (session, hud) else {
        return;
    };
    let show = session.world().battle_active() && !help.is_open() && !menu.is_open();
    if *visible != show {
        *visible = show;
        hud.0.display = if show { Display::Flex } else { Display::None };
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
    hud.1.0 = format!(
        "Battle orders | {}\nF2 all | F3 infantry | F4 archers\nF5 cavalry | F6 engines\nH hold | J focus | V fall back | L flank\nF7 aggressive | F8 defensive | F9 clear\n{status}",
        GROUPS[usize::from(battle.group)],
    );
}
