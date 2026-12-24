#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! Photo mode (the browser's `photo.ts`, F9): the interface goes away so the camera can be flown
//! and a picture of the village saved. A small bar holds the light of any hour (the game's clock
//! takes it back when photo mode ends), the miniature blur, Save picture and the way back.
//!
//! The camera mode hides the strategy panels. The photo controls also hide
//! while the high-resolution render target is being captured.

use std::path::PathBuf;

use bevy::{
    camera::{Camera3d, ClearColorConfig, RenderTarget},
    post_process::dof::{DepthOfField, DepthOfFieldMode},
    post_process::effect_stack::{ChromaticAberration, Vignette},
    prelude::*,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

use bevy_camera_controller::free_camera::{FreeCamera, FreeCameraPlugin, FreeCameraState};

use crate::{camera::Orbit, graphics::Quality, session::Session, ui_fonts::UiFonts};

const BAR: Color = Color::srgba_u8(29, 21, 13, 217);
const EDGE: Color = Color::srgb_u8(201, 162, 74);
const INK: Color = Color::srgb_u8(241, 228, 195);
const BUTTON: Color = Color::srgb_u8(58, 44, 24);
/// The range of the light slider (a day phase: 0.5 is noon), as in the browser.
const EARLIEST: f32 = 0.18;
const LATEST: f32 = 0.84;

pub(crate) struct PhotoPlugin;

impl Plugin for PhotoPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FreeCameraPlugin)
            .init_resource::<Photo>()
            .add_systems(
                Update,
                (keys, toggle, buttons, motion, focus, labels, shoot).chain(),
            );
    }
}

#[derive(Resource, Default)]
pub(crate) struct Photo {
    /// Asked for: photo mode on or off.
    pub on: bool,
    shown: bool,
    blur: bool,
    pub(crate) cinema: bool,
    fov: f32,
    old_fov: Option<f32>,
    weather: u8,
    path: Vec<Transform>,
    playing: Option<f32>,
    saved_target: Option<RenderTarget>,
    capture_ui_camera: Option<Entity>,
    output: Option<Handle<Image>>,
    capture_start: Option<f32>,
    /// Frames until the picture is taken (the bar hidden meanwhile), and after it until the
    /// bar comes back.
    shot: Option<u8>,
    notice: String,
}

/// The name of a time of day, for the light control (photo.ts `phaseName`).
fn phase_name(p: f32) -> &'static str {
    let q = p.rem_euclid(1.0);
    if !(0.2..0.82).contains(&q) {
        "Night"
    } else if q < 0.3 {
        "Dawn"
    } else if q < 0.44 {
        "Morning"
    } else if q < 0.56 {
        "Noon"
    } else if q < 0.7 {
        "Afternoon"
    } else {
        "Dusk"
    }
}

#[derive(Component)]
struct PhotoBar;
#[derive(Component)]
struct LightName;
#[derive(Component)]
struct Notice;
#[derive(Component, Clone, Copy)]
enum Act {
    Earlier,
    Later,
    Blur,
    Style,
    Weather,
    Wider,
    Tighter,
    Keyframe,
    Play,
    Clear,
    Save,
    Back,
}

fn keys(
    keys: Res<crate::key_bindings::StrategyKeys>,
    session: Option<NonSend<Session>>,
    gallery: Option<Res<crate::landmarks::LandmarkShot>>,
    mut photo: ResMut<Photo>,
) {
    if gallery.is_some() {
        return;
    }
    // (in a battle F9 clears the companies' orders: battle_controls.rs)
    let fighting = session.is_some_and(|s| s.world().battle_active());
    if keys.just_pressed(KeyCode::F9) && (!fighting || photo.on) {
        photo.on = !photo.on;
    } else if keys.just_pressed(KeyCode::Escape) && photo.on {
        photo.on = false;
    }
}

#[allow(clippy::too_many_arguments)]
fn toggle(
    mut commands: Commands,
    mut photo: ResMut<Photo>,
    fonts: Res<UiFonts>,
    quality: Res<Quality>,
    game_camera: Option<
        Single<
            (
                Entity,
                &Camera,
                &mut Projection,
                Option<&mut crate::colour_grade::SceneExposure>,
            ),
            With<Camera3d>,
        >,
    >,
    cursor: Option<Single<&mut CursorOptions, With<PrimaryWindow>>>,
    bars: Query<Entity, With<PhotoBar>>,
) {
    if photo.on == photo.shown {
        return;
    }
    let Some(game_camera) = game_camera else {
        return;
    };
    let (game_camera, viewport, mut projection, grade) = game_camera.into_inner();
    if photo.on
        && !viewport
            .logical_viewport_size()
            .is_some_and(|size| size.min_element() > 0.0)
    {
        return;
    }
    photo.shown = photo.on;
    if !photo.on {
        for e in &bars {
            commands.entity(e).despawn();
        }
        commands
            .entity(game_camera)
            .remove::<(FreeCamera, FreeCameraState, ChromaticAberration)>()
            .insert(Vignette {
                intensity: 0.34,
                radius: 0.85,
                smoothness: 1.5,
                color: Color::srgb_u8(38, 27, 12),
                ..default()
            });
        if let Some(mut cursor) = cursor {
            cursor.grab_mode = CursorGrabMode::None;
            cursor.visible = true;
        }
        if let Some(mut grade) = grade {
            grade.grain = 0.0;
        }
        if let Projection::Perspective(lens) = &mut *projection
            && let Some(old) = photo.old_fov.take()
        {
            lens.fov = old;
        }
        crate::atmosphere::set_photo_weather(None);
        crate::atmosphere::set_photo_phase(None);
        photo.blur = false;
        photo.playing = None;
        photo.notice.clear();
        return;
    }
    photo.blur = *quality == Quality::Ultra;
    photo.weather = 0;
    photo.cinema = false;
    if let Projection::Perspective(lens) = &mut *projection {
        photo.old_fov = Some(lens.fov);
        photo.fov = lens.fov.to_degrees();
    }
    commands.entity(game_camera).insert(free_camera());
    let button = |act: Act, words: &str| {
        (
            act,
            Interaction::None,
            Node {
                padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(BUTTON),
            BorderColor::all(EDGE),
            children![(
                Text::new(words),
                TextLayout::no_wrap(),
                TextFont::from_font_size(14.0),
                TextColor(INK),
            )],
        )
    };
    let text = |words: &str| {
        (
            Text::new(words),
            TextLayout::no_wrap(),
            TextFont::from_font_size(14.0),
            TextColor(INK),
        )
    };
    commands
        .spawn((
            PhotoBar,
            crate::camera::CameraModeUi,
            GlobalZIndex(100),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                bottom: Val::Px(18.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(8.0),
                    row_gap: Val::Px(6.0),
                    flex_wrap: FlexWrap::Wrap,
                    max_width: Val::Percent(96.0),
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(8.0)),
                    ..default()
                },
                BackgroundColor(BAR),
                BorderColor::all(EDGE),
            ))
            .with_children(|bar| {
                bar.spawn((
                    Text::new(format!(
                        "Photo · {} fly · Right drag look",
                        // The free camera keeps these places whatever the bindings say.
                        crate::key_bindings::movement_label(&Default::default(), "")
                    )),
                    TextLayout::no_wrap(),
                    TextFont::from_font_size(14.0).with_font(fonts.display.clone()),
                    TextColor(INK),
                ));
                bar.spawn(text("Light"));
                bar.spawn(button(Act::Earlier, "‹"));
                bar.spawn((
                    LightName,
                    text(""),
                    Node {
                        min_width: Val::Px(80.0),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                ));
                bar.spawn(button(Act::Later, "›"));
                bar.spawn(button(Act::Blur, ""));
                bar.spawn(button(Act::Weather, "Weather"));
                bar.spawn(button(Act::Tighter, "Lens −"));
                bar.spawn(button(Act::Wider, "Lens +"));
                bar.spawn(button(Act::Style, "Film"));
                bar.spawn(button(Act::Keyframe, "Set point"));
                bar.spawn(button(Act::Play, "Play path"));
                bar.spawn(button(Act::Clear, "Clear path"));
                bar.spawn(button(Act::Save, "Save 4K"));
                bar.spawn(button(Act::Back, "Back to the game (F9)"));
                bar.spawn((Notice, text("")));
            });
        });
}

/// The day phase shown now: the held one, or the game's own.
fn current_phase(session: Option<&Session>) -> f32 {
    crate::atmosphere::photo_phase().unwrap_or_else(|| {
        session.map_or(0.5, |s| crate::atmosphere::day_phase(s.world().tick(), 0.0))
    })
}

#[allow(clippy::too_many_arguments)]
fn buttons(
    mut photo: ResMut<Photo>,
    session: Option<NonSend<Session>>,
    pressed: Query<(&Interaction, &Act), Changed<Interaction>>,
    camera: Option<Single<&Transform, With<Camera3d>>>,
) {
    for (interaction, act) in &pressed {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match act {
            Act::Earlier | Act::Later => {
                let step = if matches!(act, Act::Earlier) {
                    -0.02
                } else {
                    0.02
                };
                let mut p = current_phase(session.as_deref());
                if !(EARLIEST..=LATEST).contains(&p) {
                    p = 0.5;
                }
                crate::atmosphere::set_photo_phase(Some((p + step).clamp(EARLIEST, LATEST)));
            }
            Act::Blur => photo.blur = !photo.blur,
            Act::Style => photo.cinema = !photo.cinema,
            Act::Weather => {
                photo.weather = (photo.weather + 1) % 4;
                crate::atmosphere::set_photo_weather(match photo.weather {
                    1 => Some(0),
                    2 => Some(1),
                    3 => Some(2),
                    _ => None,
                });
                photo.notice =
                    ["Live weather", "Clear", "Storm", "Snow"][photo.weather as usize].into();
            }
            Act::Tighter => photo.fov = (photo.fov - 5.0).max(22.0),
            Act::Wider => photo.fov = (photo.fov + 5.0).min(105.0),
            Act::Keyframe => {
                if let Some(camera) = &camera
                    && photo.path.len() < 24
                {
                    photo.path.push(***camera);
                    photo.notice = format!("{} path points", photo.path.len());
                }
            }
            Act::Play => photo.playing = (photo.path.len() >= 2).then_some(0.0),
            Act::Clear => {
                photo.path.clear();
                photo.playing = None;
                photo.notice = "Path cleared".into();
            }
            Act::Save if photo.shot.is_none() && photo.saved_target.is_none() => {
                photo.shot = Some(6)
            }
            Act::Save => {}
            Act::Back => photo.on = false,
        }
    }
}

fn free_camera() -> FreeCamera {
    FreeCamera {
        walk_speed: 9.0,
        run_speed: 30.0,
        ..default()
    }
}

fn motion(
    mut commands: Commands,
    time: Res<Time>,
    mut photo: ResMut<Photo>,
    camera: Option<
        Single<
            (
                Entity,
                &mut Transform,
                &mut Projection,
                Has<ChromaticAberration>,
                Option<&mut crate::colour_grade::SceneExposure>,
                Has<FreeCamera>,
            ),
            With<Camera3d>,
        >,
    >,
) {
    // (`shown`: the lens is only known once photo mode has begun)
    let Some(camera) = camera.filter(|_| photo.on && photo.shown) else {
        return;
    };
    let (entity, mut camera, mut projection, aberration, grade, controls) = camera.into_inner();
    if let Projection::Perspective(lens) = &mut *projection {
        lens.fov = photo.fov.to_radians();
    }
    if let Some(mut grade) = grade {
        grade.grain = if photo.cinema { 0.045 } else { 0.0 };
    }
    if photo.cinema != aberration {
        if photo.cinema {
            commands.entity(entity).insert((
                ChromaticAberration {
                    intensity: 0.0028,
                    max_samples: 5,
                    ..default()
                },
                Vignette {
                    intensity: 0.52,
                    radius: 0.75,
                    smoothness: 1.65,
                    ..default()
                },
            ));
        } else {
            commands
                .entity(entity)
                .remove::<ChromaticAberration>()
                .insert(Vignette {
                    intensity: 0.34,
                    radius: 0.85,
                    smoothness: 1.5,
                    color: Color::srgb_u8(38, 27, 12),
                    ..default()
                });
        }
    }
    if controls && photo.playing.is_some() {
        commands
            .entity(entity)
            .remove::<(FreeCamera, FreeCameraState)>();
    } else if !controls && photo.playing.is_none() {
        commands.entity(entity).insert(free_camera());
    }
    if let Some(seconds) = photo.playing {
        let t = (seconds + time.delta_secs().min(0.2)) * 0.3;
        let index = t.floor() as usize;
        if let Some((a, b)) = photo.path.get(index).zip(photo.path.get(index + 1)) {
            let frac = t.fract();
            let eased = frac * frac * (3.0 - 2.0 * frac);
            camera.translation = a.translation.lerp(b.translation, eased);
            camera.rotation = a.rotation.slerp(b.rotation, eased);
            photo.playing = Some(t / 0.3);
        } else {
            if let Some(last) = photo.path.last() {
                *camera = *last;
            }
            photo.playing = None;
        }
    }
}

fn focus(
    mut commands: Commands,
    prefs: Res<crate::settings::Prefs>,
    walking: Res<crate::close_camera::CloseCamera>,
    photo: Res<Photo>,
    camera: Option<
        Single<(Entity, Ref<Orbit>, &Transform, Option<&mut DepthOfField>), With<Camera3d>>,
    >,
) {
    let Some(camera) = camera else { return };
    let (entity, orbit, camera, existing) = camera.into_inner();
    let wanted = if photo.on {
        photo.blur
    } else {
        prefs.miniature && !walking.active()
    };
    if !wanted {
        if existing.is_some() {
            commands.entity(entity).remove::<DepthOfField>();
        }
        return;
    }
    let distance = orbit
        .centre()
        .distance(camera.translation)
        .clamp(2.0, 360.0);
    let tilt = crate::atmosphere::smooth(0.18, 0.48, orbit.pitch());
    let blur = DepthOfField {
        mode: DepthOfFieldMode::Gaussian,
        max_circle_of_confusion_diameter: 14.0,
        focal_distance: distance,
        sensor_height: distance * 0.0055 * tilt + 1e-4,
        aperture_f_stops: 1.0,
        max_depth: distance * 6.0,
    };
    if let Some(mut existing) = existing {
        *existing = blur;
    } else {
        commands.entity(entity).insert(blur);
    }
}

fn labels(
    photo: Res<Photo>,
    session: Option<NonSend<Session>>,
    mut light: Query<&mut Text, (With<LightName>, Without<Notice>)>,
    mut notice: Query<&mut Text, (With<Notice>, Without<LightName>)>,
    blur: Query<(&Act, &Children)>,
    mut words: Query<&mut Text, (Without<LightName>, Without<Notice>)>,
) {
    if !photo.shown {
        return;
    }
    let name = phase_name(current_phase(session.as_deref()));
    for mut text in &mut light {
        if text.0 != name {
            text.0 = name.into();
        }
    }
    for mut text in &mut notice {
        if text.0 != photo.notice {
            text.0.clone_from(&photo.notice);
        }
    }
    for (act, children) in &blur {
        if !matches!(act, Act::Blur) {
            continue;
        }
        let label = if photo.blur {
            "Miniature blur: on"
        } else {
            "Miniature blur: off"
        };
        for child in children {
            if let Ok(mut text) = words.get_mut(*child)
                && text.0 != label
            {
                text.0 = label.into();
            }
        }
    }
}

/// Where pictures go: the Pictures folder, else beside the save.
fn picture_path() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    let folder = home
        .map(|h| h.join("Pictures"))
        .filter(|p| p.is_dir())
        .or_else(|| {
            crate::storage::default_campaign_path()?
                .parent()
                .map(PathBuf::from)
        })?;
    std::fs::create_dir_all(&folder).ok()?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    Some(folder.join(format!("flanders-{stamp}.png")))
}

fn shoot(
    mut commands: Commands,
    mut photo: ResMut<Photo>,
    camera: Option<Single<&mut RenderTarget, With<Camera3d>>>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    time: Res<Time>,
    mut images: ResMut<Assets<Image>>,
    mut bars: Query<&mut Visibility, With<PhotoBar>>,
) {
    let Some(camera) = camera else {
        return;
    };
    let mut camera = camera.into_inner();
    if (!photo.on
        || photo
            .capture_start
            .is_some_and(|start| time.elapsed_secs() - start > 20.0))
        && photo.saved_target.is_some()
    {
        restore_window_target(&mut commands, &mut camera, &mut photo);
        photo.shot = None;
        photo.output = None;
        photo.capture_start = None;
        photo.notice = "Capture ended".into();
    }
    if !photo.on {
        photo.shot = None;
    }
    let hidden = photo.shot.is_some() || photo.saved_target.is_some();
    for mut visible in &mut bars {
        visible.set_if_neq(if hidden {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
    let Some(left) = photo.shot else {
        return;
    };
    if left == 6 {
        let ratio = window.map_or(16.0 / 9.0, |w| {
            w.resolution.width() / w.resolution.height().max(1.0)
        });
        let height = (3840.0 / ratio).round().clamp(960.0, 2880.0) as u32;
        let mut target =
            Image::new_target_texture(3840, height, TextureFormat::Rgba8UnormSrgb, None);
        target.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let handle = images.add(target);
        photo.saved_target = Some(std::mem::replace(&mut *camera, handle.clone().into()));
        // The normal HUD is composed by the 3D camera. A separate window camera is
        // only needed while that camera renders to the photo image.
        photo.capture_ui_camera = Some(commands.spawn((
            Camera2d,
            Camera {
                order: 1,
                clear_color: ClearColorConfig::Custom(Color::srgb_u8(29, 21, 13)),
                ..default()
            },
            bevy::ui::IsDefaultUiCamera,
        )).id());
        photo.output = Some(handle);
        photo.capture_start = Some(time.elapsed_secs());
    }
    if left == 1 {
        if let Some((path, image)) = picture_path().zip(photo.output.clone()) {
            photo.notice = "Saving…".into();
            commands.spawn(Screenshot::image(image)).observe(
                move |capture: On<ScreenshotCaptured>,
                      mut commands: Commands,
                      mut photo: ResMut<Photo>,
                      mut camera: Single<&mut RenderTarget, With<Camera3d>>| {
                    let saved = capture
                        .image
                        .clone()
                        .try_into_dynamic()
                        .map_err(|error| error.to_string())
                        .and_then(|image| image.save(&path).map_err(|error| error.to_string()));
                    restore_window_target(&mut commands, &mut camera, &mut photo);
                    photo.output = None;
                    photo.capture_start = None;
                    photo.notice = match saved {
                        Ok(()) => format!("Saved {}", path.display()),
                        Err(error) => format!("Could not take the picture: {error}"),
                    };
                },
            );
        } else if photo.saved_target.is_some() {
            restore_window_target(&mut commands, &mut camera, &mut photo);
            photo.output = None;
            photo.capture_start = None;
            photo.notice = "No folder to save the picture in.".into();
        }
    }
    photo.shot = (left > 1).then_some(left - 1);
}

fn restore_window_target(commands: &mut Commands, target: &mut RenderTarget, photo: &mut Photo) {
    if let Some(old) = photo.saved_target.take() {
        *target = old;
    }
    if let Some(camera) = photo.capture_ui_camera.take() {
        commands.entity(camera).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_have_the_browsers_names() {
        assert_eq!(phase_name(0.5), "Noon");
        assert_eq!(phase_name(0.25), "Dawn");
        assert_eq!(phase_name(0.9), "Night");
        assert_eq!(phase_name(0.75), "Dusk");
    }
}
