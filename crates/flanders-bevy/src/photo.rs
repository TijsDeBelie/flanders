#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! Photo mode (the browser's `photo.ts`, F9): the interface goes away so the camera can be flown
//! and a picture of the village saved. A small bar holds the light of any hour (the game's clock
//! takes it back when photo mode ends), the miniature blur, Save picture and the way back.
//!
//! The interface is hidden by making an inactive camera the default UI camera; only the bar
//! targets the game camera, and it hides itself for the frame the picture is taken.

use std::path::PathBuf;

use bevy::{
    camera::Camera3d,
    post_process::dof::{DepthOfField, DepthOfFieldMode},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    ui::IsDefaultUiCamera,
};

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
        app.init_resource::<Photo>().add_systems(
            Update,
            (keys, toggle, buttons, focus, labels, shoot).chain(),
        );
    }
}

#[derive(Resource, Default)]
pub(crate) struct Photo {
    /// Asked for: photo mode on or off.
    pub on: bool,
    shown: bool,
    blur: bool,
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
struct NoUiCamera;
#[derive(Component)]
struct LightName;
#[derive(Component)]
struct Notice;
#[derive(Component, Clone, Copy)]
enum Act {
    Earlier,
    Later,
    Blur,
    Save,
    Back,
}

fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    session: Option<NonSend<Session>>,
    mut photo: ResMut<Photo>,
) {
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
    game_camera: Option<Single<Entity, With<Camera3d>>>,
    bars: Query<Entity, With<PhotoBar>>,
    stand_ins: Query<Entity, With<NoUiCamera>>,
) {
    if photo.on == photo.shown {
        return;
    }
    let Some(game_camera) = game_camera else {
        return;
    };
    let game_camera = *game_camera;
    photo.shown = photo.on;
    if !photo.on {
        for e in bars.iter().chain(stand_ins.iter()) {
            commands.entity(e).despawn();
        }
        crate::atmosphere::set_photo_phase(None);
        photo.blur = false;
        photo.notice.clear();
        return;
    }
    photo.blur = *quality == Quality::Ultra;
    commands.spawn((
        NoUiCamera,
        Camera2d,
        Camera {
            is_active: false,
            order: -10,
            ..default()
        },
        IsDefaultUiCamera,
    ));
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
                TextFont::from_font_size(14.0),
                TextColor(INK),
            )],
        )
    };
    let text = |words: &str| {
        (
            Text::new(words),
            TextFont::from_font_size(14.0),
            TextColor(INK),
        )
    };
    commands
        .spawn((
            PhotoBar,
            UiTargetCamera(game_camera),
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
                    Text::new("Photo mode · move the camera as usual"),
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
                bar.spawn(button(Act::Save, "Save picture"));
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
            Act::Save => photo.shot = Some(3),
            Act::Back => photo.on = false,
        }
    }
}

fn focus(
    mut commands: Commands,
    photo: Res<Photo>,
    camera: Option<Single<(Entity, Ref<Orbit>, Option<&mut DepthOfField>), With<Camera3d>>>,
) {
    let Some(camera) = camera else { return };
    let (entity, orbit, existing) = camera.into_inner();
    if !photo.on || !photo.blur {
        if existing.is_some() {
            commands.entity(entity).remove::<DepthOfField>();
        }
        return;
    }
    if !orbit.is_changed() && existing.is_some() {
        return;
    }
    let distance = orbit.distance();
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
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    Some(folder.join(format!("flanders-{stamp}.png")))
}

fn shoot(
    mut commands: Commands,
    mut photo: ResMut<Photo>,
    mut bars: Query<&mut Visibility, With<PhotoBar>>,
) {
    let Some(left) = photo.shot else { return };
    let hidden = left > 0;
    for mut v in &mut bars {
        v.set_if_neq(if hidden {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
    if left == 2 {
        match picture_path() {
            Some(path) => {
                photo.notice = "Saving…".into();
                commands.spawn(Screenshot::primary_window()).observe(
                    move |capture: On<ScreenshotCaptured>, mut photo: ResMut<Photo>| {
                        let saved = capture
                            .image
                            .clone()
                            .try_into_dynamic()
                            .map_err(|e| e.to_string())
                            .and_then(|image| image.save(&path).map_err(|e| e.to_string()));
                        photo.notice = match saved {
                            Ok(()) => format!("Saved {}", path.display()),
                            Err(error) => format!("Could not take the picture: {error}"),
                        };
                    },
                );
            }
            None => photo.notice = "No folder to save the picture in.".into(),
        }
    }
    photo.shot = left.checked_sub(1);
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
