#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! The game menu (Escape): resume, save, start a new village, graphics and sound, and quit. Escape first cancels a building tool or closes
//! an open panel; with nothing else to close it opens this menu.

use bevy::{app::AppExit, prelude::*, ui::FocusPolicy};

use crate::{
    construction::{ConstructionInput, ConstructionMenu},
    graphics::Quality,
    help::{HelpInput, HelpState},
    session::Session,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MenuAction {
    Resume,
    Save,
    NewVillage,
    Together,
    Achievements,
    Update,
    AutoUpdate,
    Settings,
    Graphics,
    Sound,
    Report,
    Title,
    Quit,
}

#[derive(Resource, Default)]
pub(crate) struct GameMenu {
    open: bool,
    confirm_new: bool,
    notice: String,
}

impl GameMenu {
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn show(&mut self) {
        self.open = true;
    }
}

#[derive(Component)]
struct MenuPanel;
#[derive(Component)]
struct MenuStatus;
#[derive(Component)]
struct MenuButton(MenuAction);
#[derive(Component)]
struct MenuLabel(MenuAction);

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameMenu>()
            .add_systems(Startup, layout)
            .add_systems(
                PreUpdate,
                escape
                    .after(crate::confirm::ModalInput)
                    .before(ConstructionInput)
                    .before(HelpInput)
                    .after(bevy::input::InputSystems),
            )
            .add_systems(Update, (press, update).chain());
    }
}

// The browser's paper sheet: paper, its edge and ink, buttons a shade darker than the paper.
const PANEL: Color = Color::srgb_u8(239, 228, 200);
const BUTTON: Color = Color::srgb_u8(228, 213, 176);
const HOVER: Color = Color::srgb_u8(248, 240, 216);
const INK: Color = Color::srgb_u8(56, 40, 26);
const EDGE: Color = Color::srgb_u8(205, 185, 141);

fn layout(mut commands: Commands, fonts: Res<crate::ui_fonts::UiFonts>) {
    commands
        .spawn((
            MenuPanel,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
            GlobalZIndex(40),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                top: Val::Px(0.0),
                bottom: Val::Px(0.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|screen| {
            screen
                .spawn((
                    BackgroundColor(PANEL),
                    BorderColor::all(Color::srgba_u8(0, 0, 0, 64)),
                    Node {
                        width: Val::Px(360.0),
                        padding: UiRect::all(Val::Px(20.0)),
                        row_gap: Val::Px(8.0),
                        flex_direction: FlexDirection::Column,
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        ..default()
                    },
                ))
                .with_children(|panel| {
                    panel.spawn((
                        crate::dutch::Verbatim,
                        Text::new(crate::window_brand::TITLE),
                        TextFont::from_font_size(28.0).with_font(fonts.display.clone()),
                        TextColor(INK),
                    ));
                    for action in [
                        MenuAction::Resume,
                        MenuAction::Save,
                        MenuAction::NewVillage,
                        MenuAction::Together,
                        MenuAction::Achievements,
                        MenuAction::Settings,
                        MenuAction::Graphics,
                        MenuAction::Sound,
                        MenuAction::Report,
                        MenuAction::Update,
                        MenuAction::AutoUpdate,
                        MenuAction::Title,
                        MenuAction::Quit,
                    ] {
                        panel
                            .spawn((
                                MenuButton(action),
                                crate::audio::ClickSound,
                                Interaction::None,
                                FocusPolicy::Block,
                                BackgroundColor(BUTTON),
                                BorderColor::all(EDGE),
                                Node {
                                    padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                                    border: UiRect::all(Val::Px(1.0)),
                                    border_radius: BorderRadius::all(Val::Px(3.0)),
                                    ..default()
                                },
                            ))
                            .with_children(|button| {
                                button.spawn((
                                    MenuLabel(action),
                                    Text::new(""),
                                    TextFont::from_font_size(17.0),
                                    TextColor(INK),
                                ));
                            });
                    }
                    panel.spawn((
                        MenuStatus,
                        Text::new(""),
                        TextFont::from_font_size(14.0),
                        TextColor(INK),
                    ));
                });
        });
}

/// Escape opens the menu only when nothing else would take it: a panel, the help, or a building tool.
pub(crate) fn escape(
    keys: Res<ButtonInput<KeyCode>>,
    mut menu: ResMut<GameMenu>,
    construction: Option<ResMut<ConstructionMenu>>,
    help: Option<Res<HelpState>>,
    session: Option<NonSend<Session>>,
    together: Option<ResMut<crate::together::Together>>,
    settings: Res<crate::settings::SettingsScreen>,
    close: Res<crate::close_camera::CloseCamera>,
    photo: Res<crate::photo::Photo>,
    gallery: Option<Res<crate::landmarks::LandmarkShot>>,
    bell: Option<ResMut<crate::construction::bell::Bell>>,
) {
    if !keys.just_pressed(KeyCode::Escape)
        || settings.is_open()
        || close.active()
        || photo.on
        || gallery.is_some()
    {
        return;
    }
    if let Some(mut together) = together
        && together.is_open()
    {
        together.close();
        return;
    }
    if let Some(mut bell) = bell.filter(|bell| bell.is_open()) {
        bell.close();
        return;
    }
    let mut construction = construction;
    if let Some(context) = construction.as_mut().filter(|menu| menu.has_map_context()) {
        context.close_map_context();
        return;
    }
    if menu.open {
        menu.open = false;
        return;
    }
    let busy = construction.is_some_and(|c| c.is_open())
        || help.is_some_and(|h| h.is_open())
        || session.as_ref().is_some_and(|s| s.has_tool());
    if !busy {
        menu.open = true;
        menu.confirm_new = false;
        menu.notice.clear();
    }
}

#[allow(clippy::too_many_arguments)]
fn press(
    mut menu: ResMut<GameMenu>,
    buttons: Query<(&MenuButton, &Interaction), Changed<Interaction>>,
    session: Option<NonSendMut<Session>>,
    sound: Option<ResMut<crate::audio::Sound>>,
    mut exit: MessageWriter<AppExit>,
    together: Option<ResMut<crate::together::Together>>,
    updates: Option<ResMut<crate::update::Updates>>,
    mut settings: ResMut<crate::settings::SettingsScreen>,
    mut achievements: ResMut<crate::achievements::Achievements>,
    mut report: ResMut<crate::report::Report>,
) {
    let Some(action) = buttons
        .iter()
        .find(|(_, i)| **i == Interaction::Pressed)
        .map(|(b, _)| b.0)
    else {
        return;
    };
    if action != MenuAction::NewVillage {
        menu.confirm_new = false;
    }
    let mut session = session;
    match action {
        MenuAction::Resume => menu.open = false,
        MenuAction::Save => {
            menu.notice = if session.as_mut().is_some_and(|s| s.save_now()) {
                "Saved.".into()
            } else {
                "This view has no save file.".into()
            };
        }
        MenuAction::NewVillage => {
            let Some(session) = session.as_mut() else {
                return;
            };
            if !session.is_campaign() {
                menu.notice = "A new village can be founded from your own saved game.".into();
            } else if !menu.confirm_new {
                menu.confirm_new = true;
                menu.notice = "Your village and its neighbours are kept as an archive beside the save. Press again to found a new village.".into();
            } else {
                let slot = session.checkpoint_path().map(std::path::Path::to_path_buf);
                match session.archive_for_new_village() {
                    Ok(archive) => {
                        info!("Archived the village at {}", archive.display());
                        // The same slot again, now empty: without it the game would open the last played village.
                        match slot.map_or_else(
                            || restart().map_err(|error| error.to_string()),
                            |slot| crate::save_library::spawn_campaign(&slot),
                        ) {
                            Ok(()) => {
                                exit.write(AppExit::Success);
                            }
                            Err(error) => {
                                menu.notice = format!(
                                    "The village is archived, but the game could not restart ({error}). Start it again to found a new village."
                                );
                            }
                        }
                    }
                    Err(error) => menu.notice = error,
                }
            }
        }
        MenuAction::Together => {
            if let Some(mut together) = together {
                together.show();
                menu.open = false;
            }
        }
        MenuAction::Update => {
            if let Some(mut updates) = updates {
                match updates.status.clone() {
                    crate::update::Status::Ready(_) => {
                        if let Some(session) = session.as_mut() {
                            session.save_now();
                        }
                        match restart() {
                            Ok(()) => {
                                exit.write(AppExit::Success);
                            }
                            Err(error) => {
                                menu.notice = format!("Start the game again to update ({error}).")
                            }
                        }
                    }
                    status => {
                        // Say why the last check failed, or why this copy cannot update.
                        menu.notice = status.detail().unwrap_or_default().to_string();
                        updates.check();
                    }
                }
            }
        }
        MenuAction::AutoUpdate => {
            if let Some(mut updates) = updates {
                let automatic = !updates.automatic;
                updates.set_automatic(automatic);
            }
        }
        MenuAction::Achievements => {
            menu.open = false;
            achievements.show();
        }
        MenuAction::Settings => {
            menu.open = false;
            settings.show();
        }
        MenuAction::Graphics => {
            menu.open = false;
            settings.show_display();
        }
        MenuAction::Sound => {
            if let Some(mut sound) = sound {
                let muted = !sound.muted();
                sound.set_muted(muted);
            }
        }
        MenuAction::Report => {
            menu.open = false;
            report.ask();
        }
        MenuAction::Title => {
            match session.as_deref() {
                Some(session) => crate::opening::leave_for_title(session, &mut exit),
                None => {
                    crate::opening::return_to_title(None);
                    exit.write(AppExit::Success);
                }
            }
        }
        MenuAction::Quit => {
            exit.write(AppExit::Success);
        }
    }
}

/// Starts the game again with the same arguments.
pub(crate) fn restart() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    std::process::Command::new(exe)
        .args(std::env::args_os().skip(1))
        .spawn()
        .map(|_| ())
}

#[allow(clippy::too_many_arguments)]
fn update(
    menu: Res<GameMenu>,
    updates: Option<Res<crate::update::Updates>>,
    quality: Res<Quality>,
    sound: Option<Res<crate::audio::Sound>>,
    session: Option<NonSend<Session>>,
    together: Option<Res<crate::together::Together>>,
    panel: Option<Single<&mut Node, With<MenuPanel>>>,
    mut labels: Query<(&MenuLabel, &mut Text), Without<MenuStatus>>,
    mut status: Query<&mut Text, With<MenuStatus>>,
    mut buttons: Query<(&MenuButton, &Interaction, &mut BackgroundColor, &mut Node), Without<MenuPanel>>,
) {
    let Some(mut panel) = panel else { return };
    let display = if menu.open {
        Display::Flex
    } else {
        Display::None
    };
    if panel.display != display {
        panel.display = display;
    }
    if !menu.open {
        return;
    }
    let campaign = session.as_ref().is_some_and(|s| s.is_campaign());
    for (label, mut text) in &mut labels {
        let value = match label.0 {
            MenuAction::Resume => "Resume (Esc)".to_string(),
            MenuAction::Save => "Save now".into(),
            MenuAction::NewVillage => {
                if menu.confirm_new {
                    "Found a new village: press again".into()
                } else if campaign {
                    "Found a new village".into()
                } else {
                    "Found a new village (saved games only)".into()
                }
            }
            MenuAction::Together => "Your room…".into(),
            MenuAction::Achievements => "Achievements…".into(),
            MenuAction::Settings => "Settings…".into(),
            MenuAction::Update => updates
                .as_ref()
                .map_or_else(String::new, |u| u.status.label()),
            MenuAction::AutoUpdate => format!(
                "Automatic updates: {}",
                if updates.as_ref().is_some_and(|u| u.automatic) {
                    "on"
                } else {
                    "off"
                }
            ),
            MenuAction::Graphics => format!("Graphics: {} (F10)", quality.name()),
            MenuAction::Sound => format!(
                "Sound: {} (Shift+F11)",
                if sound.as_ref().is_some_and(|s| s.muted()) {
                    "off"
                } else {
                    "on"
                }
            ),
            MenuAction::Report => "Report a problem… (F12)".into(),
            MenuAction::Title => "Save and go to the title".into(),
            MenuAction::Quit => "Save and quit".into(),
        };
        if text.0 != value {
            text.0 = value;
        }
    }
    if let Ok(mut status) = status.single_mut()
        && status.0 != menu.notice
    {
        status.0 = menu.notice.clone();
    }
    let shared = together.is_some_and(|together| together.shared());
    for (button, interaction, mut colour, mut node) in &mut buttons {
        // A player alone goes into a room from the start screen, with a new village.
        let display = if button.0 == MenuAction::Together && !shared { Display::None } else { Display::Flex };
        if node.display != display {
            node.display = display;
        }
        let next = if *interaction == Interaction::None {
            BUTTON
        } else {
            HOVER
        };
        if colour.0 != next {
            colour.0 = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::session::Session;

    #[test]
    fn a_new_village_archives_the_old_one() {
        let dir = std::env::temp_dir().join(format!("flanders-menu-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("village.snapshot");
        let world = game_core::World::new(1337, 0, 0);
        let mut session = Session::new(world, Some(path.clone()));
        assert!(!session.is_campaign());
        session.save_on_close();
        session.start_campaign();
        assert!(session.is_campaign());
        let archive = session.archive_for_new_village().unwrap();
        assert!(!path.exists());
        assert!(archive.exists());
        assert!(dir.join("village.snapshot.rivals.archive").exists());
        assert!(!session.is_campaign());
        drop(session);
        assert!(!path.exists(), "nothing is saved after archiving");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
