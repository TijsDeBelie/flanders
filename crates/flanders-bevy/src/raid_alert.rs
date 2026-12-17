#![allow(deprecated)] // Interaction gives the warning button its hit area.

use bevy::{prelude::*, ui::FocusPolicy};

use crate::{camera::Orbit, scene::WorldScene, session::Session, settings::Prefs};

pub(crate) struct RaidAlertPlugin;

impl Plugin for RaidAlertPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, layout).add_systems(
            Update,
            refresh.run_if(crate::close_camera::strategy_controls),
        );
    }
}

#[derive(Component)]
pub(crate) struct RaidAlert;

#[derive(Component)]
struct AlertText;

#[derive(Default)]
struct Previous {
    warning: bool,
    raid: bool,
}

fn layout(mut commands: Commands) {
    commands.spawn((
        RaidAlert,
        Interaction::None,
        FocusPolicy::Block,
        GlobalZIndex(9),
        BackgroundColor(Color::srgb_u8(115, 49, 35)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(68.0),
            left: Val::Percent(32.0),
            max_width: Val::Percent(44.0),
            padding: UiRect::axes(Val::Px(14.0), Val::Px(7.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            display: Display::None,
            ..default()
        },
        children![(
            AlertText,
            Text::new(""),
            TextFont::from_font_size(15.0),
            TextColor(Color::srgb_u8(253, 231, 183)),
        )],
    ));
}

fn refresh(
    session: Option<NonSendMut<Session>>,
    window: Single<&Window>,
    prefs: Res<Prefs>,
    scene: Res<WorldScene>,
    mut camera: Single<&mut Orbit, With<Camera3d>>,
    alert: Single<(&mut Node, Ref<Interaction>), With<RaidAlert>>,
    mut text: Single<&mut Text, With<AlertText>>,
    mut previous: Local<Previous>,
) {
    let (mut node, interaction) = alert.into_inner();
    let Some(mut session) = session.filter(|session| session.is_village() && !session.is_replay()) else {
        node.display = Display::None;
        return;
    };
    let world = session.world();
    let ticks = world.raid_warning_ticks();
    let warned = ticks > 0;
    let spawn = world.battle_spawn();
    let raid = spawn.len() >= 2;
    let started = raid && !previous.raid;
    let pause = warned && !previous.warning && prefs.pause_for_raids && window.focused;
    previous.warning = warned;
    previous.raid = raid;
    let display = if warned || raid {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != display {
        node.display = display;
    }
    if warned || raid {
        let label = if warned {
            let warning = if world.raid_warning_boss() {
                "A warlord approaches"
            } else {
                "Bandits approach"
            };
            format!("{warning} · {ticks} ticks · Look")
        } else {
            "Raid on the village · Look".into()
        };
        if text.0 != label {
            text.0 = label;
        }
    }
    if (started && prefs.jump_to_raiders && window.focused)
        || (interaction.is_changed() && *interaction == Interaction::Pressed)
    {
        let objective = world.raid_objective();
        let target = match (spawn.as_slice(), objective.as_slice()) {
            ([x, z, ..], _) => Some(Vec2::new(*x, *z)),
            (_, [_, x, z, ..]) => Some(Vec2::new(*x, *z)),
            _ => None,
        };
        if let Some(target) = target {
            let ground = scene.ground();
            let at = target - ground.origin();
            camera.recenter(Vec3::new(
                at.x,
                ground.height(at).unwrap_or(0.0).max(0.0),
                at.y,
            ));
        }
    }
    if pause {
        session.set_running(false);
    }
}
