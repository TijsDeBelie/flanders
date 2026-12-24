use bevy::{input::InputSystems, prelude::*, ui::FocusPolicy};

use crate::camera::OnScreen as _;
use crate::{
    battle_controls::{BattleControls, BattleInput},
    companies::CompanyControl,
    confirm::Confirm,
    construction::{ConstructionInput, ConstructionMenu},
    field::{FieldView, Part},
    field_pointer::{PointAtArmies, Pointed, on_screen},
    help::HelpState,
    opening::Opening,
    menu::GameMenu,
    news::{News, Tone},
    scene::WorldScene,
    session::Session,
    settings::SettingsScreen,
};

const DRAG_DISTANCE: f32 = 8.0;
/// Two clicks on an army within this many seconds choose every army in view.
const DOUBLE_CLICK: f32 = 0.35;

pub(crate) struct SelectionBoxPlugin;

impl Plugin for SelectionBoxPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, layout).add_systems(
            PreUpdate,
            input
                .after(InputSystems)
                .after(ConstructionInput)
                .after(BattleInput)
                .after(PointAtArmies)
                .run_if(crate::close_camera::strategy_controls),
        );
    }
}

#[derive(Component)]
struct SelectionBox;

#[derive(Default)]
struct PointerGesture {
    left: Option<Vec2>,
    right: Option<Vec2>,
    right_dragged: bool,
    /// The army last clicked, and when.
    clicked: Option<(u32, f32)>,
}

fn layout(mut commands: Commands) {
    commands.spawn((
        SelectionBox,
        FocusPolicy::Pass,
        GlobalZIndex(12),
        BackgroundColor(Color::srgba_u8(232, 199, 110, 30)),
        BorderColor::all(Color::srgba_u8(232, 199, 110, 225)),
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
    ));
}

#[allow(clippy::too_many_arguments)]
fn input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    scene: Res<WorldScene>,
    (help, opening, settings, game_menu, confirm): (
        Res<HelpState>,
        Res<Opening>,
        Res<SettingsScreen>,
        Res<GameMenu>,
        Res<Confirm>,
    ),
    mut menu: ResMut<ConstructionMenu>,
    session: Option<NonSendMut<Session>>,
    battle: Res<BattleControls>,
    mut companies: ResMut<CompanyControl>,
    mut selection: Single<&mut Node, With<SelectionBox>>,
    (ui_scale, field, pointed, time, mut news): (
        Res<UiScale>,
        Res<FieldView>,
        Res<Pointed>,
        Res<Time<Real>>,
        ResMut<News>,
    ),
    mut gesture: Local<PointerGesture>,
) {
    let (Some(mut session), Some(cursor)) = (session, window.cursor_position()) else {
        *gesture = PointerGesture::default();
        crate::battle_view::hide(&mut selection);
        return;
    };
    if mouse.just_pressed(MouseButton::Left) || keys.just_pressed(KeyCode::Escape) {
        menu.close_map_context();
    }
    if !window.focused
        || session.is_replay()
        || opening.covers()
        || settings.is_open()
        || game_menu.is_open()
        || confirm.is_open()
        || help.captures_input()
        || menu.captures_input()
        || session.is_placing()
        || keys.just_pressed(KeyCode::Escape)
    {
        *gesture = PointerGesture::default();
        crate::battle_view::hide(&mut selection);
        if !window.focused || settings.is_open() || game_menu.is_open() || confirm.is_open() {
            menu.close_map_context();
        }
        return;
    }
    let in_battle = session.world().battle_active();
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let control = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let origin = scene.ground().origin();
    let project = |position: Vec2, lift: f32| {
        let local = position - origin;
        let y = scene.ground().height_afar(local).unwrap_or_default().max(0.0) + lift;
        camera
            .0
            .on_screen(camera.1, Vec3::new(local.x, y, local.y))
    };

    if mouse.just_pressed(MouseButton::Left)
        && !battle.consumed_click
        && !battle.waiting_for_point()
        && !companies.waiting_for_point()
        && (!shift || in_battle || pointed.0.is_some())
    {
        gesture.left = Some(cursor);
    }
    if let Some(start) = gesture.left {
        let bounds = Rect::from_corners(start, cursor);
        let moved = start.distance(cursor) >= DRAG_DISTANCE;
        if mouse.pressed(MouseButton::Left) && moved {
            selection.display = Display::Flex;
            selection.left = Val::Px(bounds.min.x / ui_scale.0);
            selection.top = Val::Px(bounds.min.y / ui_scale.0);
            selection.width = Val::Px(bounds.width() / ui_scale.0);
            selection.height = Val::Px(bounds.height() / ui_scale.0);
        } else if !mouse.pressed(MouseButton::Left) {
            gesture.left = None;
            selection.display = Display::None;
            if in_battle {
                if moved {
                    companies.select_in_rectangle(bounds, |at| project(at, 1.5), control || shift);
                }
            } else {
                let add = control || shift;
                let screen_armies: Vec<_> =
                    on_screen(&field, &scene, camera.0, camera.1).collect();
                let now = time.elapsed_secs();
                if moved {
                    let ids: Vec<_> = screen_armies
                        .iter()
                        .filter(|(_, at)| bounds.contains(*at))
                        .map(|(id, _)| *id)
                        .collect();
                    menu.select_armies(&mut session, &ids, add, false);
                } else if let Some((id, part)) = pointed.0 {
                    if gesture
                        .clicked
                        .take()
                        .is_some_and(|(last, when)| last == id && now - when < DOUBLE_CLICK)
                    {
                        let ids: Vec<_> = screen_armies.iter().map(|(id, _)| *id).collect();
                        menu.select_armies(&mut session, &ids, false, false);
                        news.notice(format!("{} armies selected.", ids.len()), Tone::Info);
                        return;
                    }
                    gesture.clicked = Some((id, now));
                    menu.select_armies(&mut session, &[id], add, true);
                    if part == Some(Part::Camp)
                        && let Some(camp) = field.camp_text(id)
                    {
                        news.notice(format!("Camp of Army {id}: {camp}."), Tone::Info);
                    }
                } else if !add {
                    menu.select_armies(&mut session, &[], false, false);
                }
            }
        }
    }

    if in_battle {
        gesture.right = None;
        return;
    }
    if mouse.just_pressed(MouseButton::Right) {
        gesture.right = Some(cursor);
        gesture.right_dragged = false;
    }
    if let Some(start) = gesture.right {
        gesture.right_dragged |= cursor.distance(start) >= DRAG_DISTANCE;
    }
    if mouse.just_released(MouseButton::Right)
        && gesture.right.take().is_some()
        && !gesture.right_dragged
        && let Ok(ray) = camera.0.viewport_to_world(camera.1, cursor)
        && let Some(at) = scene.ground().pick(ray)
    {
        if menu.army_selection().next().is_none() {
            let army = pointed.0.map(|(army, _)| army);
            menu.open_map_context(&mut session, cursor, at, ray, origin, army);
        } else if control {
            menu.march_preserving_spacing(&mut session, at + origin);
        } else {
            menu.order_march(&mut session, at + origin);
        }
    }
}
