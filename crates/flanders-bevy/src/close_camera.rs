use bevy::{
    input::mouse::AccumulatedMouseMotion,
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

use crate::{
    camera::Orbit, construction::ConstructionMenu, forest::Forest, help::HelpState, photo::Photo,
    scene::WorldScene, session::Session, settings::SettingsScreen, ui_fonts::UiFonts,
    villagers::Roster,
};

pub(crate) struct CloseCameraPlugin;

impl Plugin for CloseCameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CloseCamera>()
            .init_resource::<StartWalking>()
            .add_systems(
                PreUpdate,
                mode.after(crate::key_bindings::BindingsInput)
                    .after(crate::menu::escape)
                    .before(crate::construction::ConstructionInput),
            )
            .add_systems(Update, (travel, show_bar).chain());
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    #[default]
    Strategy,
    Walk,
    Ride,
    Eyes,
}

#[derive(Clone, Copy)]
enum Subject {
    Villager,
    Soldier(usize),
}

#[derive(Resource, Default)]
pub(crate) struct CloseCamera {
    view: View,
    shown: View,
    subject: Option<Subject>,
    yaw: f32,
    pitch: f32,
    floor: Vec3,
    gait: f32,
    old_lens: Option<(f32, f32)>,
    previous_cursor: Option<(CursorGrabMode, bool)>,
    /// Started with `--walk`: the view also updates in a window that has no focus (captures).
    unattended: bool,
}

/// `--walk`: start on foot at the middle of the village, or beside it by `offset` (`--focus-offset`), for captures and
/// checks of the first-person view.
#[derive(Resource, Default)]
pub(crate) struct StartWalking {
    pub on: bool,
    pub offset: Vec2,
}

pub(crate) fn strategy_controls(
    close: Res<CloseCamera>,
    photo: Res<Photo>,
    gallery: Option<Res<crate::landmarks::LandmarkShot>>,
) -> bool {
    !close.active() && !photo.on && gallery.is_none()
}

impl CloseCamera {
    pub(crate) fn active(&self) -> bool {
        self.view != View::Strategy
    }
}

#[derive(Component)]
struct WalkUi;

#[allow(clippy::too_many_arguments)]
fn mode(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    keys: Res<crate::key_bindings::StrategyKeys>,
    photo: Res<Photo>,
    gallery: Option<Res<crate::landmarks::LandmarkShot>>,
    help: Res<HelpState>,
    menu: Res<ConstructionMenu>,
    settings: Res<SettingsScreen>,
    game_menu: Res<crate::menu::GameMenu>,
    mut close: ResMut<CloseCamera>,
    mut roster: ResMut<Roster>,
    mut camera: Single<(&mut Orbit, &Transform, &mut Projection), With<Camera3d>>,
    mut cursor: Option<Single<(&Window, &mut CursorOptions), With<PrimaryWindow>>>,
    mut start_walking: ResMut<StartWalking>,
    mut edges: Query<&mut crate::colour_grade::Edges, With<Camera3d>>,
) {
    let Some(session) = session else {
        return;
    };
    let was_active = close.active();
    let mut offset = Vec2::ZERO;
    if std::mem::take(&mut start_walking.on) {
        offset = start_walking.offset;
        close.view = View::Walk;
        close.unattended = true;
    }
    if photo.on || gallery.is_some() || (was_active && keys.just_pressed(KeyCode::Escape)) {
        close.view = View::Strategy;
    } else if keys.just_pressed(KeyCode::KeyF)
        && !settings.is_open()
        && !game_menu.is_open()
        && !help.captures_input()
        && !menu.is_open()
    {
        let shifted = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        close.view = match (close.view, shifted) {
            (View::Strategy, false) => View::Walk,
            (View::Strategy | View::Walk, true) => View::Ride,
            (View::Ride, true) => View::Eyes,
            (View::Eyes, true) => View::Ride,
            _ => View::Strategy,
        };
        if close.view == View::Eyes {
            close.yaw = 0.0;
            close.pitch = 0.0;
        }
        if close.view == View::Ride && close.subject.is_none() {
            let origin = scene.ground().origin();
            let world = session.world();
            let near = camera.0.centre().xz();
            let troops = world.battle_units_flat();
            let matched = troops
                .chunks_exact(14)
                .enumerate()
                .filter(|(_, s)| s[6] != 0.0 && world.battle_active() && !matches!(s[1], 4.0 | 5.0))
                .min_by(|(_, a), (_, b)| {
                    let distance =
                        |s: &[f32]| (Vec2::new(s[2], s[3]) - origin).distance_squared(near);
                    distance(a).total_cmp(&distance(b))
                });
            close.subject = if let Some((index, _)) = matched {
                Some(Subject::Soldier(index))
            } else {
                if roster.follow.is_none() {
                    roster.follow = roster.rows.first().map(|row| row.id);
                }
                roster.follow.map(|_| Subject::Villager)
            };
            if close.subject.is_none() {
                close.view = View::Walk;
            }
        }
    }
    if close.active() == was_active {
        return;
    }
    // On foot the screen edges stay clear: the strategy view's warm vignette would read as a dark band over the ground.
    for mut edges in &mut edges {
        edges.intensity = if close.active() { 0.08 } else { 0.34 };
    }
    if close.active() {
        let start = camera.0.centre().xz() + offset;
        let bridges = crate::scene::spans(session.world());
        let safe = safe_start(session.world(), scene.ground().origin(), start, &bridges);
        close.floor = safe;
        close.yaw = camera.1.rotation.to_euler(EulerRot::YXZ).0;
        close.pitch = 0.0;
        close.gait = 0.0;
        if let Projection::Perspective(lens) = &mut *camera.2 {
            close.old_lens = Some((lens.fov, lens.near));
            lens.fov = 69.0_f32.to_radians();
            lens.near = 0.065;
        }
    } else {
        close.subject = None;
        camera.0.recenter(close.floor);
        camera.0.set_view_centre(close.floor);
        if let (Projection::Perspective(lens), Some((fov, near))) =
            (&mut *camera.2, close.old_lens.take())
        {
            lens.fov = fov;
            lens.near = near;
        }
    }
    if let Some(cursor) = &mut cursor {
        let (_, options) = &mut **cursor;
        if close.active() {
            close.previous_cursor = Some((options.grab_mode, options.visible));
            options.grab_mode = if cfg!(target_os = "linux") {
                CursorGrabMode::Confined
            } else {
                CursorGrabMode::Locked
            };
            options.visible = false;
        } else if let Some((mode, visible)) = close.previous_cursor.take() {
            options.grab_mode = mode;
            options.visible = visible;
        }
    }
}

fn safe_start(world: &game_core::World, origin: Vec2, start: Vec2, bridges: &[f32]) -> Vec3 {
    let solid = world.buildings_flat();
    let (walls, _) = world.wall_geometry();
    // Roomy first: 2.2 m of free ground all round, so the first view is not pressed against a hall or palisade; then any free spot.
    let roomy = |candidate: Vec2| {
        let clear = |p: Vec2| {
            !building_block(world, &solid, p)
                && !walls.iter().any(|wall| {
                    let a = Vec2::new(wall.ax, wall.ay);
                    let axis = Vec2::new(wall.bx, wall.by) - a;
                    let alpha = ((p - a).dot(axis) / axis.length_squared().max(0.00001)).clamp(0.0, 1.0);
                    p.distance_squared(a + axis * alpha) < (wall.r + 0.5).powi(2)
                })
        };
        clear(candidate)
            && (0..8).all(|i| {
                let angle = i as f32 * std::f32::consts::TAU / 8.0;
                clear(candidate + Vec2::from_angle(angle) * 2.2)
            })
    };
    let mut at = start;
    'search: for margin in [true, false] {
        for ring in [0.0, 1.6, 3.2, 5.9, 8.8, 13.0, 19.0, 27.0, 34.0] {
            for i in 0..12 {
                let angle = i as f32 * std::f32::consts::TAU / 12.0;
                let candidate = start + Vec2::new(angle.cos(), angle.sin()) * ring + origin;
                let height = crate::scene::walk_ground(world, bridges, candidate);
                let free = if margin {
                    roomy(candidate)
                } else {
                    !building_block(world, &solid, candidate)
                };
                if free && dry(world, candidate, height) {
                    at = candidate - origin;
                    break 'search;
                }
            }
        }
    }
    Vec3::new(
        at.x,
        crate::scene::walk_ground(world, bridges, at + origin),
        at.y,
    )
}

fn dry(world: &game_core::World, point: Vec2, walk: f32) -> bool {
    walk >= world.walk_water_level(point.x, point.y) + 0.20
}

/// Half the width and depth of a building's solid mass; `None` where one can walk (fields, yards).
pub(crate) fn solid_box(kind: u8, tier: u8) -> Option<Vec2> {
    let radius = game_core::footprint_of(kind, tier);
    let tier_steps = f32::from(tier);
    match kind {
        1 | 2 | 16 | 21..=24 | 30..=34 | 37 | 38 | 40 | 44 | 48 => None,
        0 => Some(Vec2::new(1.95 + tier_steps * 0.25, 1.60 + tier_steps * 0.13)),
        15 => Some(Vec2::new(radius * 0.72, radius * 0.57)),
        // the solid mass the core keeps soldiers out of, less their elbow room
        _ => Some(Vec2::splat(game_core::solid_radius_of(kind, tier) - 0.3)),
    }
}

fn building_block(world: &game_core::World, buildings: &[f32], point: Vec2) -> bool {
    buildings.chunks_exact(10).enumerate().any(|(i, b)| {
        let kind = world.planned_kind(i as u32).unwrap_or(b[0] as u8);
        let Some(bounds) = solid_box(kind, b[1] as u8) else {
            return false;
        };
        let offset = point - Vec2::new(b[2], b[3]);
        let radius = game_core::footprint_of(kind, b[1] as u8);
        // (a square's corners reach past its footprint circle)
        if offset.length_squared() > (radius * 1.5).powi(2) {
            return false;
        }
        let angle = b[4] * std::f32::consts::FRAC_PI_4;
        let local = Vec2::from_angle(angle).rotate(offset).abs();
        (local - bounds).max_element() < 0.26
    })
}

#[allow(clippy::too_many_arguments)]
fn travel(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    forest: Option<Res<Forest>>,
    time: Res<Time>,
    keys: Res<crate::key_bindings::StrategyKeys>,
    motion: Res<AccumulatedMouseMotion>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    roster: Res<Roster>,
    mut close: ResMut<CloseCamera>,
    mut camera: Single<(&mut Orbit, &mut Transform), With<Camera3d>>,
) {
    let Some(session) = session else {
        return;
    };
    if !close.active() {
        return;
    }
    if !close.unattended && window.is_none_or(|window| !window.focused) {
        return;
    }
    let dt = time.delta_secs().min(0.06);
    let world = session.world();
    let origin = scene.ground().origin();
    let bridges = crate::scene::spans(world);
    let buildings = world.buildings_flat();
    close.pitch = (close.pitch - motion.delta.y * 0.0025).clamp(-1.43, 1.43);
    close.yaw -= motion.delta.x * 0.0025;
    let forward = -Vec2::new(close.yaw.sin(), close.yaw.cos());
    if let Some(subject) = close.subject {
        let target = match subject {
            Subject::Villager => roster.follow_view(),
            Subject::Soldier(index) => {
                let units = world.battle_units_flat();
                units
                    .get(index * 14..index * 14 + 14)
                    .filter(|s| s[6] != 0.0)
                    .map(|s| {
                        let p = Vec2::new(s[2], s[3]);
                        let y = crate::scene::walk_ground(world, &bridges, p) + s[9];
                        (
                            Vec3::new(p.x - origin.x, y, p.y - origin.y),
                            std::f32::consts::FRAC_PI_2 - s[8],
                        )
                    })
            }
        };
        if let Some((at, facing)) = target {
            let eyes = close.view == View::Eyes;
            let align = Quat::from_rotation_y(facing);
            let behind = align * Vec3::NEG_Z;
            let snapped = if eyes {
                at + Vec3::Y * 1.61 - behind * 0.28
            } else {
                at + Vec3::Y * 2.8 + behind * 4.2
            };
            let eye = if eyes {
                snapped
            } else {
                let target_y = crate::scene::drawn_walk_ground(scene.ground(), world, &bridges, snapped.xz() + origin);
                let raised = Vec3::new(snapped.x, snapped.y.max(target_y + 0.55), snapped.z);
                if building_block(world, &buildings, raised.xz() + origin) {
                    at + Vec3::Y * 2.9
                } else {
                    raised
                }
            };
            close.floor = at;
            camera.0.set_view_centre(at);
            let gaze = if eyes {
                Quat::from_euler(
                    EulerRot::YXZ,
                    facing + std::f32::consts::PI + close.yaw,
                    close.pitch,
                    0.0,
                )
            } else {
                Transform::from_translation(eye)
                    .looking_at(at + Vec3::Y * 1.2, Vec3::Y)
                    .rotation
            };
            camera.1.translation = camera.1.translation.lerp(eye, 1.0 - (-20.0 * dt).exp());
            camera.1.rotation = gaze;
            return;
        }
        close.subject = None;
        close.view = View::Walk;
    }
    let along =
        (i32::from(keys.pressed(KeyCode::KeyW)) - i32::from(keys.pressed(KeyCode::KeyS))) as f32;
    let across =
        (i32::from(keys.pressed(KeyCode::KeyD)) - i32::from(keys.pressed(KeyCode::KeyA))) as f32;
    let speed = if keys.pressed(KeyCode::ShiftLeft) {
        5.3
    } else {
        2.8
    };
    let step = (forward * along + forward.perp() * across).normalize_or_zero() * speed * dt;
    let mut location = close.floor;
    let (walls, doors) = world.wall_geometry();
    let pieces = world.wall_pieces();
    let shut = world.gates_shut_flat();
    let near_tree = if step != Vec2::ZERO {
        forest
            .as_ref()
            .map(|forest| forest.trees_near(close.floor.xz(), 6.0))
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    for delta in [Vec2::new(step.x, 0.0), Vec2::new(0.0, step.y)]
        .into_iter()
        .filter(|d| *d != Vec2::ZERO)
    {
        let n = location.xz() + delta;
        let point = n + origin;
        let ground = crate::scene::drawn_walk_ground(scene.ground(), world, &bridges, point);
        let walkway = crate::walls::walk_height(world, &walls, point, location.y);
        let y = walkway.unwrap_or(ground);
        // A bridge's deck stands higher above its banks than an ordinary step.
        let step_up = if crate::scene::on_bridge(&bridges, point)
            || crate::scene::on_bridge(&bridges, location.xz() + origin)
        {
            0.95
        } else {
            0.48
        };
        let blocked_wall = walls.iter().any(|wall| {
            let a = Vec2::new(wall.ax, wall.ay);
            let b = Vec2::new(wall.bx, wall.by);
            let axis = b - a;
            let alpha =
                ((point - a).dot(axis) / axis.length_squared().max(0.00001)).clamp(0.0, 1.0);
            let foot = a + axis * alpha;
            // Off the stairs and wall walk, keep clear of the stonework as drawn.
            let thick = if walkway.is_some() {
                wall.r
            } else {
                wall.r.max(crate::walls::half_width_at(&pieces, foot))
            };
            point.distance_squared(foot) < (thick + 0.3).powi(2) && y - ground < 1.60
        });
        let closed_gate = doors.iter().any(|door| {
            if !shut.contains(&(door.b as u32)) {
                return false;
            }
            let axis = Vec2::new(door.ux, door.uy);
            let p = point - Vec2::new(door.x, door.y);
            p.dot(axis).abs() < 2.8 && p.dot(axis.perp()).abs() < 0.44
        });
        if !blocked_wall
            && !closed_gate
            && !building_block(world, &buildings, point)
            && !near_tree
                .iter()
                .any(|tree| tree.distance_squared(n) < 0.60_f32.powi(2))
            && y < location.y + step_up
            && dry(world, point, y)
            && n.abs().max_element() < 490.0
        {
            location = Vec3::new(n.x, y, n.y);
        }
    }
    let moved = location.xz().distance(close.floor.xz());
    close.gait += moved * 10.0;
    let bob = close.gait.sin() * (moved / dt.max(0.0001) * 0.016).min(0.075);
    let eye_height = (location.y + 1.66 + bob).max(location.y + 1.25);
    let old_height = camera.1.translation.y;
    let height = old_height.lerp(eye_height, 1.0 - (-21.0 * dt).exp());
    close.floor = location;
    camera.0.set_view_centre(location);
    *camera.1 = Transform::from_xyz(location.x, height, location.z).with_rotation(
        Quat::from_euler(EulerRot::YXZ, close.yaw, close.pitch, bob * 0.08),
    );
}

fn show_bar(
    mut commands: Commands,
    mut close: ResMut<CloseCamera>,
    fonts: Res<UiFonts>,
    bar: Query<Entity, With<WalkUi>>,
    prefs: Res<crate::settings::Prefs>,
) {
    if close.view == close.shown {
        return;
    }
    for entity in &bar {
        commands.entity(entity).despawn();
    }
    if close.active() {
        let help = match close.view {
            View::Walk => &format!(
                "Walk   ·   {} move   ·   Mouse look   ·   Shift+F ride   ·   F exit",
                crate::key_bindings::movement_label(&prefs.key_bindings, "")
            ),
            View::Ride => "Ride along   ·   Shift+F first person   ·   F exit",
            View::Eyes => "First person   ·   Shift+F third person   ·   Mouse look   ·   F exit",
            View::Strategy => "",
        };
        commands.spawn((
            WalkUi,
            crate::camera::CameraModeUi,
            GlobalZIndex(100),
            Node {
                position_type: PositionType::Absolute,
                bottom: px(17),
                left: px(17),
                padding: UiRect::axes(px(13), px(8)),
                ..default()
            },
            BackgroundColor(Color::srgba_u8(33, 24, 16, 222)),
            Text::new(help),
            TextFont::from_font_size(15.0).with_font(fonts.display.clone()),
            TextColor(Color::srgb_u8(245, 229, 198)),
        ));
    }
    close.shown = close.view;
}
