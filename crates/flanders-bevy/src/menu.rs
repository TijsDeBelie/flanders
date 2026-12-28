#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! The game menu (Escape): go on, the settings, the achievements, and leave. Escape first cancels a building tool or closes an open panel;
//! with nothing else to close it opens this menu. Graphics, sound, updates and saves are in the settings, a new village on the start screen.

use bevy::{app::AppExit, prelude::*, text::Underline, ui::FocusPolicy};

use crate::{
    construction::{ConstructionInput, ConstructionMenu},
    help::{HelpInput, HelpState},
    session::Session,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MenuAction {
    Resume,
    Together,
    Settings,
    Achievements,
    Title,
    Quit,
    /// Only once a new version has been fetched.
    Update,
    Report,
}

impl MenuAction {
    fn label(self) -> &'static str {
        match self {
            Self::Resume => "Resume",
            Self::Together => "Your room",
            Self::Settings => "Settings",
            Self::Achievements => "Achievements",
            Self::Title => "Main menu",
            Self::Quit => "Quit",
            // (it names the version: see `update`)
            Self::Update => "",
            Self::Report => "Report a problem",
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct GameMenu {
    open: bool,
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
/// The label of the button that names a new version.
#[derive(Component)]
struct UpdateLabel;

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
const GOLD: Color = Color::srgb_u8(217, 181, 106);
const GOLD_HOVER: Color = Color::srgb_u8(236, 200, 122);
const GOLD_EDGE: Color = Color::srgb_u8(109, 77, 24);
const SOFT: Color = Color::srgb_u8(112, 90, 64);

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
                        width: Val::Px(300.0),
                        padding: UiRect::axes(Val::Px(24.0), Val::Px(20.0)),
                        row_gap: Val::Px(8.0),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Stretch,
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        ..default()
                    },
                ))
                .with_children(|panel| {
                    panel.spawn((
                        crate::dutch::Verbatim,
                        Text::new(crate::window_brand::TITLE),
                        TextFont::from_font_size(32.0).with_font(fonts.display.clone()),
                        TextLayout::justify(Justify::Center),
                        TextColor(INK),
                        Node { align_self: AlignSelf::Center, margin: UiRect::bottom(Val::Px(6.0)), ..default() },
                    ));
                    for action in [MenuAction::Resume, MenuAction::Update, MenuAction::Together, MenuAction::Settings, MenuAction::Achievements] {
                        button(panel, &fonts, action);
                    }
                    // what leaves the village stands apart
                    panel.spawn((BackgroundColor(EDGE), Node { height: Val::Px(1.0), margin: UiRect::vertical(Val::Px(6.0)), ..default() }));
                    for action in [MenuAction::Title, MenuAction::Quit] {
                        button(panel, &fonts, action);
                    }
                    panel.spawn((
                        MenuStatus,
                        Text::new(""),
                        TextFont::from_font_size(13.0),
                        TextLayout::justify(Justify::Center),
                        TextColor(SOFT),
                        Node { align_self: AlignSelf::Center, ..default() },
                    ));
                    panel
                        .spawn((
                            MenuButton(MenuAction::Report),
                            crate::audio::ClickSound,
                            Interaction::None,
                            FocusPolicy::Block,
                            BackgroundColor(Color::NONE),
                            Node {
                                align_self: AlignSelf::Center,
                                padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                                border_radius: BorderRadius::all(Val::Px(3.0)),
                                ..default()
                            },
                        ))
                        .with_child((Text::new(MenuAction::Report.label()), TextFont::from_font_size(13.0), TextColor(SOFT), Underline));
                });
        });
}

fn button(panel: &mut ChildSpawnerCommands, fonts: &crate::ui_fonts::UiFonts, action: MenuAction) {
    let main = action == MenuAction::Resume;
    panel
        .spawn((
            MenuButton(action),
            crate::audio::ClickSound,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(if main { GOLD } else { BUTTON }),
            BorderColor::all(if main { GOLD_EDGE } else { EDGE }),
            Node {
                justify_content: JustifyContent::Center,
                padding: UiRect::axes(Val::Px(12.0), Val::Px(9.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..default()
            },
        ))
        .with_children(|button| {
            let mut label = button.spawn((Text::new(action.label()), TextFont::from_font_size(17.0).with_font(fonts.roman.clone()), TextColor(INK)));
            if action == MenuAction::Update {
                label.insert(UpdateLabel);
            }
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
        menu.notice.clear();
    }
}

#[allow(clippy::too_many_arguments)]
fn press(
    mut menu: ResMut<GameMenu>,
    buttons: Query<(&MenuButton, &Interaction), Changed<Interaction>>,
    session: Option<NonSendMut<Session>>,
    mut exit: MessageWriter<AppExit>,
    together: Option<ResMut<crate::together::Together>>,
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
    let mut session = session;
    match action {
        MenuAction::Resume => menu.open = false,
        MenuAction::Together => {
            if let Some(mut together) = together {
                together.show();
                menu.open = false;
            }
        }
        MenuAction::Update => {
            match restart_to_update(session.as_deref_mut()) {
                Ok(()) => {
                    exit.write(AppExit::Success);
                }
                Err(why) => menu.notice = why,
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

/// Saves the village and starts the version that was fetched; the game is to close then.
pub(crate) fn restart_to_update(session: Option<&mut Session>) -> Result<(), String> {
    if let Some(session) = session {
        session.save_now();
    }
    restart().map_err(|error| format!("Start the game again to update ({error})."))
}

/// Starts the game again with the same arguments.
pub(crate) fn restart() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    std::process::Command::new(exe)
        .args(std::env::args_os().skip(1))
        .spawn()
        .map(|_| ())
}

fn update(
    menu: Res<GameMenu>,
    updates: Option<Res<crate::update::Updates>>,
    session: Option<NonSend<Session>>,
    together: Option<Res<crate::together::Together>>,
    panel: Option<Single<&mut Node, With<MenuPanel>>>,
    mut label: Query<&mut Text, (With<UpdateLabel>, Without<MenuStatus>)>,
    mut status: Query<&mut Text, With<MenuStatus>>,
    mut buttons: Query<(&MenuButton, &Interaction, &mut BackgroundColor, &mut Node), Without<MenuPanel>>,
) {
    let Some(mut panel) = panel else { return };
    let shown = |on: bool| if on { Display::Flex } else { Display::None };
    if panel.display != shown(menu.open) {
        panel.display = shown(menu.open);
    }
    if !menu.open {
        return;
    }
    let ready = updates.map(|updates| updates.status.clone()).filter(|status| matches!(status, crate::update::Status::Ready(_)));
    if let (Some(ready), Ok(mut label)) = (&ready, label.single_mut()) {
        label.set_if_neq(Text(ready.label()));
    }
    if let Ok(mut status) = status.single_mut() {
        let kept = session.is_some_and(|session| session.checkpoint_path().is_some());
        let text = match (menu.notice.as_str(), kept) {
            ("", true) => "Your village is saved when you leave.",
            ("", false) => "This view has no save file.",
            (notice, _) => notice,
        };
        status.set_if_neq(Text(text.into()));
    }
    let shared = together.is_some_and(|together| together.shared());
    for (button, interaction, mut colour, mut node) in &mut buttons {
        let display = shown(match button.0 {
            // A player alone goes into a room from the start screen, with a new village.
            MenuAction::Together => shared,
            MenuAction::Update => ready.is_some(),
            _ => true,
        });
        if node.display != display {
            node.display = display;
        }
        colour.set_if_neq(BackgroundColor(match (button.0, *interaction != Interaction::None) {
            (MenuAction::Resume, false) => GOLD,
            (MenuAction::Resume, true) => GOLD_HOVER,
            (MenuAction::Report, false) => Color::NONE,
            (_, false) => BUTTON,
            (_, true) => HOVER,
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_is_short_and_reads_in_dutch() {
        let actions = [MenuAction::Resume, MenuAction::Together, MenuAction::Settings, MenuAction::Achievements, MenuAction::Title, MenuAction::Quit, MenuAction::Report];
        let texts = actions.map(MenuAction::label).into_iter().chain(["Your village is saved when you leave.", "This view has no save file."]);
        for text in texts {
            assert!(crate::dutch::understands(text), "{text}");
        }
    }

    #[test]
    fn only_what_fits_the_moment_is_shown() {
        let mut app = App::new();
        let font = Handle::default;
        app.add_plugins(MinimalPlugins).insert_resource(crate::ui_fonts::UiFonts { roman: font(), display: font(), symbols: font() }).init_resource::<GameMenu>().add_systems(Startup, layout).add_systems(Update, update);
        app.world_mut().resource_mut::<GameMenu>().show();
        app.update();
        let mut buttons = app.world_mut().query::<(&MenuButton, &Node)>();
        let shown: Vec<_> = buttons.iter(app.world()).filter(|(_, node)| node.display != Display::None).map(|(button, _)| button.0).collect();
        assert_eq!(shown.len(), 6, "{shown:?}");
        assert!(!shown.contains(&MenuAction::Update) && !shown.contains(&MenuAction::Together), "{shown:?}");
    }
}
