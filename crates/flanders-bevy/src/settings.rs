#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! The Settings screen, laid out as the browser's: Display, Sound, Gameplay, Controls, Data and
//! About tabs on a paper sheet. Each option is a row with its name, a line about it, and a button
//! that steps through its values. The choices are kept in `native-settings.json` beside the other
//! native settings and are applied at once.

use bevy::{
    prelude::*,
    ui::FocusPolicy,
    window::{MonitorSelection, PresentMode, WindowFocused, WindowMode},
};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

use crate::{
    dutch::Language,
    graphics::Quality,
    renderer_options::{self, Group, RendererOptions},
    scene::Graphics,
    session::Session,
    ui_fonts::UiFonts,
};

const PAPER: Color = Color::srgb_u8(239, 228, 200);
const PAPER_EDGE: Color = Color::srgb_u8(205, 185, 141);
const PAPER_INK: Color = Color::srgb_u8(56, 40, 26);
const INK_SOFT: Color = Color::srgb_u8(110, 90, 67);
const BUTTON: Color = Color::srgb_u8(228, 213, 176);
const BUTTON_HOVER: Color = Color::srgb_u8(248, 240, 216);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FrameLimit {
    Screen,
    Sixty,
    Thirty,
    Unlimited,
}

impl FrameLimit {
    const ALL: [Self; 4] = [Self::Screen, Self::Sixty, Self::Thirty, Self::Unlimited];

    fn label(self) -> &'static str {
        match self {
            Self::Screen => "Screen rate",
            Self::Sixty => "60 fps",
            Self::Thirty => "30 fps",
            Self::Unlimited => "Unlimited",
        }
    }

    pub(crate) fn interval(self) -> Option<Duration> {
        match self {
            Self::Sixty => Some(Duration::from_secs_f64(1.0 / 60.0)),
            Self::Thirty => Some(Duration::from_secs_f64(1.0 / 30.0)),
            Self::Screen | Self::Unlimited => None,
        }
    }

    fn present_mode(self) -> PresentMode {
        match self {
            Self::Screen => PresentMode::AutoVsync,
            Self::Sixty | Self::Thirty | Self::Unlimited => PresentMode::AutoNoVsync,
        }
    }
}

/// What the player chose; kept between runs.
#[derive(Resource, Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub(crate) struct Prefs {
    pub(crate) key_bindings: std::collections::BTreeMap<String, String>,
    pub fullscreen: bool,
    /// The older display preference, kept readable in existing settings files.
    unlimited_frames: bool,
    frame_limit: Option<FrameLimit>,
    pub ui_scale: f32,
    pub show_fps: bool,
    pub(crate) show_paths: bool,
    pub(crate) adaptive_resolution: bool,
    /// What of the world is drawn (the browser's World settings); nothing of the game changes.
    pub(crate) trees: bool,
    pub(crate) smoke: bool,
    pub(crate) figures: bool,
    pub(crate) googly_eyes: bool,
    /// Catapults throw dead animals in place of stones (projectiles.rs).
    pub(crate) carcasses: bool,
    /// Blood, torn limbs, rotting bodies and people who look ill (gore.rs).
    pub(crate) gore: bool,
    /// Blurs the near and the far, as in a photo of a model village.
    pub(crate) miniature: bool,
    pub camera_speed: f32,
    pub mute_in_background: bool,
    pub pause_in_background: bool,
    pub(crate) pause_for_raids: bool,
    pub(crate) jump_to_raiders: bool,
    pub(crate) classic_campaign: bool,
    /// The guide for new players.
    pub(crate) guide: crate::construction::tutorial::Progress,
    /// The hints of the guide that have been read.
    pub(crate) hints: Vec<String>,
    /// Every building, good and page open from the start, in every village (discovery.rs).
    pub(crate) everything: bool,
    /// Your name, over your town hall and to other players (the browser's "Your name").
    pub name: String,
    pub(crate) language: Language,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            key_bindings: Default::default(),
            fullscreen: false,
            unlimited_frames: false,
            frame_limit: None,
            ui_scale: 1.0,
            show_fps: false,
            show_paths: false,
            // (as in the browser: the picture gives way before the speed does)
            adaptive_resolution: true,
            trees: true,
            smoke: true,
            figures: true,
            googly_eyes: false,
            carcasses: false,
            gore: false,
            miniature: false,
            camera_speed: 1.0,
            mute_in_background: true,
            pause_in_background: false,
            pause_for_raids: true,
            jump_to_raiders: false,
            classic_campaign: false,
            guide: default(),
            hints: default(),
            everything: false,
            name: "Traveller".into(),
            language: default(),
        }
    }
}

fn prefs_path() -> Option<std::path::PathBuf> {
    crate::construction::realm_guide::settings_directory()
        .map(|dir| dir.join("native-settings.json"))
}

/// The switches for what is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sight {
    Trees,
    Smoke,
    Figures,
    GooglyEyes,
    Carcasses,
    Miniature,
    Gore,
}

impl Prefs {
    fn sight(&mut self, sight: Sight) -> &mut bool {
        match sight {
            Sight::Trees => &mut self.trees,
            Sight::Smoke => &mut self.smoke,
            Sight::Figures => &mut self.figures,
            Sight::GooglyEyes => &mut self.googly_eyes,
            Sight::Carcasses => &mut self.carcasses,
            Sight::Gore => &mut self.gore,
            Sight::Miniature => &mut self.miniature,
        }
    }

    fn shows(&self, sight: Sight) -> bool {
        match sight {
            Sight::Trees => self.trees,
            Sight::Smoke => self.smoke,
            Sight::Figures => self.figures,
            Sight::GooglyEyes => self.googly_eyes,
            Sight::Carcasses => self.carcasses,
            Sight::Gore => self.gore,
            Sight::Miniature => self.miniature,
        }
    }

    pub(crate) fn frame_limit(&self) -> FrameLimit {
        self.frame_limit.unwrap_or(if self.unlimited_frames {
            FrameLimit::Unlimited
        } else {
            FrameLimit::Screen
        })
    }

    pub(crate) fn load() -> Self {
        prefs_path()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub(crate) fn save(&self) {
        let Some(path) = prefs_path() else { return };
        let Ok(bytes) = serde_json::to_vec_pretty(self) else {
            return;
        };
        if let Err(error) = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| crate::storage::replace_snapshot(&path, &bytes))
        {
            warn!("Could not save the settings: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paused_game_that_nobody_touches_rests_until_it_is_touched() {
        let mut resting = Resting::default();
        for _ in 0..100 {
            resting.update(false, false, 0.1); // running
        }
        assert!(!resting.on);
        for _ in 0..16 {
            resting.update(false, true, 0.1);
        }
        assert!(resting.on);
        resting.update(true, true, 0.1);
        assert!(!resting.on && resting.spaced, "the long frame just before is not counted");
        resting.update(false, true, 0.016);
        assert!(!resting.on && !resting.spaced);
    }

    #[test]
    fn older_frame_preferences_and_explicit_limits_are_preserved() {
        let legacy: Prefs = serde_json::from_str(r#"{"unlimited_frames":true}"#).unwrap();
        assert_eq!(legacy.frame_limit(), FrameLimit::Unlimited);
        assert_eq!(Prefs::default().frame_limit(), FrameLimit::Screen);
        let fixed: Prefs = serde_json::from_str(r#"{"frame_limit":"thirty"}"#).unwrap();
        let restored: Prefs = serde_json::from_str(&serde_json::to_string(&fixed).unwrap()).unwrap();
        assert_eq!(restored.frame_limit(), FrameLimit::Thirty);
        assert_eq!(
            restored.frame_limit().interval(),
            Some(Duration::from_secs_f64(1.0 / 30.0))
        );
    }

    #[test]
    fn fixed_limits_pace_the_native_update_loop() {
        for limit in [FrameLimit::Thirty, FrameLimit::Sixty] {
            let mut app = App::new();
            app.insert_resource(Prefs {
                frame_limit: Some(limit),
                ..default()
            })
            .add_systems(First, pace_frames);
            let start = Instant::now();
            app.update();
            app.update();
            assert!(start.elapsed() >= limit.interval().unwrap());
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Display,
    Sound,
    Gameplay,
    Controls,
    Data,
    Tests,
    About,
}

const TABS: [(Tab, &str); 7] = [
    (Tab::Display, "Display"),
    (Tab::Sound, "Sound"),
    (Tab::Gameplay, "Gameplay"),
    (Tab::Controls, "Controls"),
    (Tab::Data, "Data & updates"),
    (Tab::Tests, "Testing tools"),
    (Tab::About, "About"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Choice {
    Preset(Quality),
    Detail(Group),
    Scale(i8),
    AdaptiveResolution,
    Meshlets,
    Dlss,
    RayLighting,
    Fullscreen,
    Frames(FrameLimit),
    UiScale(i8),
    Language(Language),
    ShowFps,
    ShowPaths,
    Sight(Sight),
    Volume(i8),
    MusicVolume(i8),
    Sound,
    MuteBackground,
    PauseBackground,
    PauseForRaids,
    JumpToRaiders,
    RestartGuide,
    Everything,
    CampaignRules(bool),
    CameraSpeed(i8),
    BindKey(KeyCode),
    ResetKeys,
    SaveNow,
    ExportBackup,
    ImportBackup,
    ImportBrowserReplay,
    BrowseSaves(i32),
    OpenSavedVillage,
    NewSaveSlot,
    ToggleReplayRecording,
    WatchLatestReplay,
    CheckUpdates,
    AutoUpdate,
    /// An older (1) or a newer (-1) release on the About page.
    Notes(i8),
    Reset,
    /// A core testing tool: `World::cheat(action, a, b)`.
    Cheat(u8, i32, i32),
    /// Level the ground round the hall to this radius.
    Level(u32),
    Showcase,
    ModelVillage,
    BuildingLineup,
    TestHall,
    Lineup,
    BurnSelected,
    Restart,
    RestoreArchive,
}

/// The soldiers the testing tools add, ten at a time (the browser's first six kinds).
const TEST_SOLDIERS: [(i32, &str); 6] = [
    (0, "+10 Spearmen"),
    (1, "+10 Archers"),
    (2, "+10 Swordsmen"),
    (3, "+10 Knights"),
    (4, "+10 Catapults"),
    (5, "+10 Rams"),
];
/// The height the testing tools level the ground to (the browser's default).
const TEST_LEVEL_HEIGHT: f32 = 5.0;

/// The screen's state: shown or not, and on which tab.
#[derive(Resource)]
pub(crate) struct SettingsScreen {
    open: bool,
    tab: Tab,
    notice: String,
    binding: Option<KeyCode>,
}

impl SettingsScreen {
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn show(&mut self) {
        self.open = true;
        self.notice.clear();
    }

    pub(crate) fn show_notes(&mut self) {
        self.tab = Tab::About;
        self.show();
    }

    pub(crate) fn show_gameplay(&mut self) {
        self.tab = Tab::Gameplay;
        self.show();
    }

    pub(crate) fn show_display(&mut self) {
        self.tab = Tab::Display;
        self.show();
    }

    pub(crate) fn close(&mut self) {
        self.open = false;
        self.binding = None;
    }
}

#[derive(Component)]
struct Screen;
#[derive(Component)]
struct TabButton(Tab);
#[derive(Component)]
struct Section(Tab);
#[derive(Component)]
struct ChoiceButton(Choice);
#[derive(Component)]
struct ChoiceValue(Choice);
#[derive(Component)]
struct Done;
#[derive(Component)]
struct Notice;
#[derive(Component)]
struct FrameRate;

pub struct SettingsPlugin;

impl Plugin for SettingsPlugin {
    fn build(&self, app: &mut App) {
        let prefs = Prefs::load();
        app.insert_resource(UiScale(prefs.ui_scale))
            .insert_resource(prefs)
            .init_resource::<crate::save_library::SaveLibrary>()
            .insert_resource(SettingsScreen {
                open: false,
                tab: Tab::Display,
                notice: String::new(),
                binding: None,
            })
            .add_systems(Startup, (layout, apply_window_at_start))
            .init_resource::<Resting>()
            .add_systems(First, pace_frames.before(bevy::time::TimeSystems))
            .add_systems(PreUpdate, rest)
            .add_systems(
                Update,
                (press, backup_files, refresh, scroll, apply, background, frame_rate).chain(),
            )
            .init_resource::<crate::release_notes::Shown>()
            .add_systems(Update, (name_movement_keys, full_screen_key, crate::release_notes::write));
    }
}

fn row(
    parent: &mut ChildSpawnerCommands,
    fonts: &UiFonts,
    title: &str,
    hint: &str,
    controls: &[(Choice, &str)],
) {
    parent
        .spawn((
            Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(12.0),
                padding: UiRect::vertical(Val::Px(7.0)),
                border: UiRect::bottom(Val::Px(1.0)),
                flex_shrink: 0.0,
                ..default()
            },
            BorderColor::all(PAPER_EDGE),
        ))
        .with_children(|line| {
            line.spawn(Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                flex_basis: Val::ZERO,
                min_width: Val::ZERO,
                ..default()
            })
            .with_children(|words| {
                words.spawn((
                    Text::new(title.to_uppercase()),
                    TextFont::from_font_size(13.0).with_font(fonts.display.clone()),
                    TextColor(PAPER_INK),
                ));
                words.spawn((
                    Text::new(hint),
                    TextFont::from_font_size(13.0),
                    TextColor(INK_SOFT),
                ));
            });
            for (choice, label) in controls {
                control(line, *choice, label);
            }
        });
}

fn control(parent: &mut ChildSpawnerCommands, choice: Choice, label: &str) {
    parent.spawn((
        ChoiceButton(choice),
        crate::audio::ClickSound,
        Interaction::None,
        FocusPolicy::Block,
        BackgroundColor(BUTTON),
        BorderColor::all(PAPER_EDGE),
        Node {
            min_width: Val::Px(if label.is_empty() { 132.0 } else { 34.0 }),
            padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            justify_content: JustifyContent::Center,
            flex_shrink: 0.0,
            ..default()
        },
        children![(
            ChoiceValue(choice),
            Text::new(label),
            TextFont::from_font_size(15.0),
            TextColor(PAPER_INK),
        )],
    ));
}

fn heading<'a>(parent: &'a mut ChildSpawnerCommands, fonts: &UiFonts, title: &str) -> EntityCommands<'a> {
    parent.spawn((
        Text::new(title),
        TextFont::from_font_size(17.0).with_font(fonts.display.clone()),
        TextColor(PAPER_INK),
        Node {
            margin: UiRect::top(Val::Px(10.0)),
            flex_shrink: 0.0,
            ..default()
        },
    ))
}

fn muted(parent: &mut ChildSpawnerCommands, text: &str) {
    parent.spawn((
        Text::new(text),
        TextFont::from_font_size(14.0),
        TextColor(INK_SOFT),
        Node {
            flex_shrink: 0.0,
            ..default()
        },
    ));
}

/// The shortcut row that follows the movement bindings.
#[derive(Component)]
struct MovementKeys;

/// F11 fills the screen with the game, or puts it back in its window.
fn full_screen_key(keys: Res<ButtonInput<KeyCode>>, mut prefs: ResMut<Prefs>) {
    if keys.just_pressed(KeyCode::F11)
        && !keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight])
    {
        prefs.fullscreen = !prefs.fullscreen;
        prefs.save();
    }
}

fn name_movement_keys(prefs: Res<Prefs>, mut cells: Query<&mut Text, With<MovementKeys>>) {
    if !prefs.is_changed() {
        return;
    }
    let names = crate::key_bindings::movement_label(&prefs.key_bindings, " ");
    for mut text in &mut cells {
        text.0.clone_from(&names);
    }
}

const KEYS: &[(&str, &str)] = &[
    ("W A S D", "Move the camera"),
    ("Right drag", "Turn and tilt the camera"),
    ("Middle drag", "Slide the camera"),
    ("Wheel", "Zoom"),
    ("Space", "Pause or resume"),
    ("Full stop (.)", "Step one tick while paused"),
    ("B", "Build pane (again to fold the ledger)"),
    ("G", "Realm pane"),
    ("P", "Neighbours: trade, treaties and war"),
    ("1 … 9", "The buildings in the order of the Build pane"),
    ("R", "Rotate the building (widen a road)"),
    ("[  ]", "Brush size"),
    ("PgUp / PgDn, Home", "Levelling height, automatic height"),
    ("Alt + drag", "Lay walls and roads at any angle"),
    ("Shift + click", "March the army there"),
    ("H J V L", "Battle orders: hold, focus, fall back, flank"),
    ("M", "Full-screen map"),
    ("N", "Hide or show the minimap"),
    ("H", "Hide or show the side panel"),
    ("C", "Show how far wells and towers reach"),
    ("V", "Show ore and stone deposits"),
    ("O", "Goals"),
    ("F1", "Help"),
    ("F", "Walk at street level"),
    (
        "Shift + F",
        "Follow the nearest villager or soldier, then look through their eyes",
    ),
    ("R", "On foot: whistle for your horse, get on or off"),
    ("F9", "Photo and flyover tools"),
    ("F10", "Graphics quality"),
    ("Q E, X, Home End", "Turn the camera"),
    ("Shift", "Move the camera faster (hold)"),
    ("F11", "Full screen"),
    ("F12", "Report a problem"),
    ("Shift + F11", "Sound off or on"),
    ("Alt + [  ]", "Volume"),
    ("Ctrl + S", "Save now"),
    ("Esc", "Cancel, close, or open the game menu"),
];

fn layout(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    caps: Res<crate::ultra_render::Capabilities>,
) {
    commands
        .spawn((
            Screen,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
            GlobalZIndex(45),
            Node {
                position_type: PositionType::Absolute,
                left: Val::ZERO,
                right: Val::ZERO,
                top: Val::ZERO,
                bottom: Val::ZERO,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|screen| {
            screen
                .spawn((
                    BackgroundColor(PAPER),
                    BorderColor::all(Color::srgba_u8(0, 0, 0, 64)),
                    Node {
                        width: Val::Px(660.0),
                        max_width: Val::Percent(94.0),
                        max_height: Val::Percent(90.0),
                        padding: UiRect::all(Val::Px(20.0)),
                        row_gap: Val::Px(10.0),
                        flex_direction: FlexDirection::Column,
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        ..default()
                    },
                ))
                .with_children(|sheet| {
                    sheet.spawn((
                        Text::new("Settings"),
                        TextFont::from_font_size(26.0).with_font(fonts.display.clone()),
                        TextColor(PAPER_INK),
                    ));
                    sheet
                        .spawn((
                            // Paper tabs over a rule, as the browser's settings sheet.
                            Node {
                                border: UiRect::bottom(Val::Px(1.0)),
                                padding: UiRect::bottom(Val::Px(6.0)),
                                flex_wrap: FlexWrap::Wrap,
                                column_gap: Val::Px(4.0),
                                row_gap: Val::Px(4.0),
                                flex_shrink: 0.0,
                                ..default()
                            },
                            BorderColor::all(PAPER_EDGE),
                        ))
                        .with_children(|tabs| {
                            for (tab, label) in TABS {
                                tabs.spawn((
                                    TabButton(tab),
                                    crate::audio::ClickSound,
                                    Interaction::None,
                                    FocusPolicy::Block,
                                    BackgroundColor(Color::NONE),
                                    BorderColor::all(Color::NONE),
                                    Node {
                                        padding: UiRect::axes(Val::Px(12.0), Val::Px(5.0)),
                                        border: UiRect::all(Val::Px(1.0)),
                                        border_radius: BorderRadius::all(Val::Px(3.0)),
                                        justify_content: JustifyContent::Center,
                                        ..default()
                                    },
                                    children![(
                                        Text::new(label),
                                        TextFont::from_font_size(15.0)
                                            .with_font(fonts.display.clone()),
                                        TextColor(PAPER_INK),
                                    )],
                                ));
                            }
                        });
                    let section = |tab| {
                        (
                            Section(tab),
                            Node {
                                flex_direction: FlexDirection::Column,
                                overflow: Overflow::scroll_y(),
                                min_height: Val::Px(0.0),
                                max_height: Val::Px(470.0),
                                display: Display::None,
                                ..default()
                            },
                        )
                    };
                    sheet.spawn(section(Tab::Display)).with_children(|body| {
                        heading(body, &fonts, "Performance");
                        row(body, &fonts, "Quality preset", "Choose a preset. F10 opens Display settings.", &Quality::ALL.map(|preset| (Choice::Preset(preset), preset.name())));
                        row(body, &fonts, "Frame rate limit", "Lower limits can save battery and keep a laptop cool.", &FrameLimit::ALL.map(|limit| (Choice::Frames(limit), limit.label())));
                        row(body, &fonts, "Render scale", "Changes the 3D resolution. Interface and text stay at the window resolution.", &[(Choice::Scale(-1), "−"), (Choice::Scale(0), ""), (Choice::Scale(1), "+")]);
                        row(body, &fonts, "Adjust resolution automatically", "Lowers the 3D resolution during slower frames and restores it when performance recovers.", &[(Choice::AdaptiveResolution, "")]);
                        for group in Group::ALL {
                            row(body, &fonts, group.label(), "", &[(Choice::Detail(group), "")]);
                        }
                        if caps.meshlets {
                            row(body, &fonts, "Meshlets", "GPU-driven geometry for detailed buildings on Ultra.", &[(Choice::Meshlets, "")]);
                        }
                        if caps.dlss {
                            row(body, &fonts, "NVIDIA DLSS", "Super Resolution on High and Ultra.", &[(Choice::Dlss, "")]);
                        }
                        if caps.ray_lighting {
                            row(body, &fonts, "Ultra RT", "Ray-traced lighting with NVIDIA Ray Reconstruction.", &[(Choice::RayLighting, "")]);
                        }
                        heading(body, &fonts, "World");
                        for (sight, title, hint) in [
                            (Sight::Trees, "Trees", "Forests. Without them the land is bare but much faster."),
                            (Sight::Smoke, "Fire, smoke and dust", "Particle effects."),
                            (Sight::Figures, "People, soldiers and animals", "The moving figures. Turning them off does not change the game, only what you see."),
                            (Sight::Gore, "Blood and gore", "Blood, torn limbs, rotting bodies and villagers who look ill. Only what you see changes."),
                            (Sight::Miniature, "Miniature blur", "Blurs the near and the far, as in a photo of a model village."),
                            (Sight::GooglyEyes, "Googly Eyes", "Give animals oversized eyes that seem to look in two directions at once."),
                            (Sight::Carcasses, "Dead animals for catapults", "Catapults throw dead sheep, pigs, calves and hens instead of stones. Only what you see changes."),
                        ] {
                            row(body, &fonts, title, hint, &[(Choice::Sight(sight), "")]);
                        }
                        heading(body, &fonts, "Window");
                        row(body, &fonts, "Full screen", "Fills the whole screen.", &[(Choice::Fullscreen, "")]);
                        heading(body, &fonts, "Interface");
                        row(body, &fonts, "Language", "What the game is read in. It changes at once.", &Language::ALL.map(|language| (Choice::Language(language), language.name())));
                        row(body, &fonts, "Interface size", "Makes the panels, buttons and text bigger or smaller. The map is not affected.", &[(Choice::UiScale(-1), "−"), (Choice::UiScale(0), ""), (Choice::UiScale(1), "+")]);
                        heading(body, &fonts, "Overlays");
                        row(body, &fonts, "Show frame rate", "A small counter in the corner.", &[(Choice::ShowFps, "")]);
                        row(body, &fonts, "Show walking paths", "Draws the route network in red. Roads are brighter.", &[(Choice::ShowPaths, "")]);
                        row(body, &fonts, "Back to defaults", "Display, sound and camera choices on this screen.", &[(Choice::Reset, "Reset")]);
                    });
                    sheet.spawn(section(Tab::Sound)).with_children(|body| {
                        heading(body, &fonts, "Volume");
                        row(body, &fonts, "Master volume", "Building, wind, fire and battle sounds (Alt+[ and Alt+]).", &[(Choice::Volume(-1), "−"), (Choice::Volume(0), ""), (Choice::Volume(1), "+")]);
                        row(body, &fonts, "Music", "A lute, flute and drum score that plays now and then, softer at night and with drums in a battle. 0% turns it off.", &[(Choice::MusicVolume(-1), "−"), (Choice::MusicVolume(0), ""), (Choice::MusicVolume(1), "+")]);
                        row(body, &fonts, "Sound", "Switch all sound off or on (Shift+F11).", &[(Choice::Sound, "")]);
                        row(body, &fonts, "Mute in the background", "Silence the game while its window is not in front.", &[(Choice::MuteBackground, "")]);
                    });
                    sheet.spawn(section(Tab::Gameplay)).with_children(|body| {
                        heading(body, &fonts, "When you step away");
                        row(body, &fonts, "Pause village", "Pause while the game's window is not in front, and carry on when you come back.", &[(Choice::PauseBackground, "")]);
                        heading(body, &fonts, "Tutorial");
                        row(body, &fonts, "Guide for new players", "A card that shows what to build first, and hints when something new matters. Steps your village has already met are passed over.", &[(Choice::RestartGuide, "Restart the guide")]);
                        row(body, &fonts, "Everything open from the start", "Off: buildings, goods and pages open step by step as your village grows.", &[(Choice::Everything, "")]);
                        muted(body, "The feudal chapters (all five at once or one by one as the days pass) are set in the Realm pane of the ledger.");
                        row(body, &fonts, "Rules for new villages", "Classic follows the instant construction and starting ration rules. This choice applies when you found a village.", &[(Choice::CampaignRules(false), "Native"), (Choice::CampaignRules(true), "Classic")]);
                        heading(body, &fonts, "Raids");
                        row(body, &fonts, "Pause at bandit warnings", "Gives you time to check defences before the raid arrives.", &[(Choice::PauseForRaids, "")]);
                        row(body, &fonts, "Jump to raiders", "Moves the camera to the attackers when a raid starts.", &[(Choice::JumpToRaiders, "")]);
                    });
                    sheet.spawn(section(Tab::Controls)).with_children(|body| {
                        heading(body, &fonts, "Camera");
                        row(body, &fonts, "Camera speed", "How fast the keys move the camera.", &[(Choice::CameraSpeed(-1), "−"), (Choice::CameraSpeed(0), ""), (Choice::CameraSpeed(1), "+")]);
                        heading(body, &fonts, "Controls and keys");
                        muted(body, "Select a key to change it. Choosing a key in use swaps the two bindings.");
                        for &(key, action) in crate::key_bindings::BINDINGS {
                            row(body, &fonts, action, "", &[(Choice::BindKey(key), "")]);
                        }
                        row(body, &fonts, "Default keys", "", &[(Choice::ResetKeys, "Reset keys")]);
                        heading(body, &fonts, "Default shortcuts");
                        for (keys, what) in KEYS {
                            body.spawn((
                                Node {
                                    padding: UiRect::vertical(Val::Px(3.0)),
                                    border: UiRect::bottom(Val::Px(1.0)),
                                    flex_shrink: 0.0,
                                    ..default()
                                },
                                BorderColor::all(PAPER_EDGE),
                            ))
                            .with_children(|line| {
                                // The movement and map rows name the keys as this keyboard prints them.
                                let mut cell = line.spawn((
                                    Text::new(match *keys {
                                        "M" => crate::key_bindings::label(KeyCode::KeyM),
                                        keys => keys.to_string(),
                                    }),
                                    TextFont::from_font_size(14.0),
                                    TextColor(PAPER_INK),
                                    Node { width: Val::Px(170.0), flex_shrink: 0.0, ..default() },
                                ));
                                if *keys == "W A S D" {
                                    cell.insert(MovementKeys);
                                }
                                line.spawn((
                                    Text::new(*what),
                                    TextFont::from_font_size(14.0),
                                    TextColor(INK_SOFT),
                                ));
                            });
                        }
                    });
                    sheet.spawn(section(Tab::Data)).with_children(|body| {
                        heading(body, &fonts, "Your village");
                        row(body, &fonts, "Save now", "The village is also saved as you play and when you quit (Ctrl+S).", &[(Choice::SaveNow, "Save")]);
                        row(body, &fonts, "Saved villages", "Browse local saves or found a separate village.", &[(Choice::BrowseSaves(-1), "‹"), (Choice::BrowseSaves(0), ""), (Choice::BrowseSaves(1), "›")]);
                        row(body, &fonts, "Open a village", "The current village is saved when you switch.", &[(Choice::OpenSavedVillage, "Open selected village"), (Choice::NewSaveSlot, "Found another village")]);
                        heading(body, &fonts, "Backups");
                        row(body, &fonts, "Export a backup", "Save a file with your village and its computer neighbours.", &[(Choice::ExportBackup, "Export")]);
                        row(body, &fonts, "Import a backup", "Choose Import, then drop a Belfry backup file or snapshot into this window.", &[(Choice::ImportBackup, "Import")]);
                        heading(body, &fonts, "Replays");
                        row(body, &fonts, "Record this village", "Records the village from this point as you play. Stop recording to save it.", &[(Choice::ToggleReplayRecording, "")]);
                        row(body, &fonts, "Watch the latest replay", "Opens a separate viewer with a timeline and playback controls.", &[(Choice::WatchLatestReplay, "Watch replay")]);
                        row(body, &fonts, "Watch browser history", "Drop a browser backup to turn its signed history into a replay.", &[(Choice::ImportBrowserReplay, "Import history")]);
                        heading(body, &fonts, "Updates");
                        row(body, &fonts, "Check for updates", "Looks for a newer signed release of the native game.", &[(Choice::CheckUpdates, "")]);
                        row(body, &fonts, "Update automatically", "Downloads and verifies new releases by itself; they apply at the next start.", &[(Choice::AutoUpdate, "")]);
                        heading(body, &fonts, "Start again");
                        row(body, &fonts, "Restart village", "Pulls down your whole village (buildings, ground, stock, people, army, treaties and the day count) and begins a new one on the same spot. You are asked to confirm, and the old village is kept once so you can bring it back.", &[(Choice::Restart, "Restart village…"), (Choice::RestoreArchive, "Bring back the old village…")]);
                    });
                    sheet.spawn(section(Tab::Tests)).with_children(|body| {
                        heading(body, &fonts, "Testing tools");
                        muted(body, "For testing only. They change your own village and are kept in your saved history, but other players never accept them: their copy of your village stops matching yours and shows that you used testing tools.");
                        row(body, &fonts, "Stores and people", "Fill every store, add villagers, or start and cure a plague.", &[(Choice::Cheat(3, 0, 0), "Fill every store"), (Choice::Cheat(1, 10, 0), "+10 villagers"), (Choice::Cheat(6, 0, 0), "Cure plague"), (Choice::Cheat(9, 0, 0), "Start plague")]);
                        row(body, &fonts, "Soldiers", "Ten of a kind join the army at the barracks.", &TEST_SOLDIERS[..3].iter().map(|&(kind, label)| (Choice::Cheat(2, kind, 10), label)).collect::<Vec<_>>());
                        row(body, &fonts, "", "", &TEST_SOLDIERS[3..].iter().map(|&(kind, label)| (Choice::Cheat(2, kind, 10), label)).collect::<Vec<_>>());
                        heading(body, &fonts, "Village");
                        row(body, &fonts, "Model village", "A concentric castle with two wards, a moat, a drawbridge, and outlying farms and workshops.", &[(Choice::ModelVillage, "Build it")]);
                        row(body, &fonts, "Showcase village", "A square wall with round bastions, ramparts with crossbows and guns, gun towers, and one of every building; every villager and soldier lined up before the gate.", &[(Choice::Showcase, "Build it")]);
                        row(body, &fonts, "Building lineup", "No enemies and no castle: every kind of building in a row of its own, one per tier, to compare side by side.", &[(Choice::BuildingLineup, "Build it")]);
                        row(body, &fonts, "Building test hall", "Inspect building tiers in a separate window without editing this village.", &[(Choice::TestHall, "Open hall")]);
                        row(body, &fonts, "Figures lineup", "Every kind of villager and soldier in rows where you look, and everything they do, to compare them.", &[(Choice::Lineup, "")]);
                        heading(body, &fonts, "Ground");
                        row(body, &fonts, "Level ground", "Levels the ground round your town hall to height 5. No materials required.", &[(Choice::Level(30), "Level 30"), (Choice::Level(50), "Level 50"), (Choice::Level(72), "Level 72")]);
                        heading(body, &fonts, "Repair");
                        row(body, &fonts, "Fires and terrain", "Put out every fire, or undo earthworks, craters, scorch and ruins.", &[(Choice::Cheat(7, 0, 0), "Extinguish all fires"), (Choice::Cheat(8, 0, 0), "Reset terrain")]);
                        heading(body, &fonts, "Trouble");
                        row(body, &fonts, "Raids", "Bandits come for the village.", &[(Choice::Cheat(4, 90, 200), "Small raid"), (Choice::Cheat(4, 200, 700), "Big raid")]);
                        row(body, &fonts, "Fire", "Sets the building selected on the map alight.", &[(Choice::BurnSelected, "Burn selected building")]);
                    });
                    sheet.spawn(section(Tab::About)).with_children(|body| {
                        heading(body, &fonts, crate::window_brand::TITLE).insert(crate::dutch::Verbatim);
                        muted(body, &format!("Version {}. Built with Bevy, with game rules in Rust.", crate::update::version()));
                        muted(body, "Settings are kept on this computer beside the save.");
                        row(body, &fonts, "Release notes", "What is new, changed and fixed in each version of the game.", &[(Choice::Notes(-1), "Newer"), (Choice::Notes(1), "Older")]);
                        body.spawn((
                            crate::release_notes::Notes,
                            Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(5.0),
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ));
                    });
                    sheet.spawn((
                        Notice,
                        Text::new(""),
                        TextFont::from_font_size(14.0),
                        TextColor(INK_SOFT),
                    ));
                    sheet
                        .spawn(Node {
                            flex_shrink: 0.0,
                            ..default()
                        })
                        .with_children(|bottom| {
                            bottom.spawn((
                                Done,
                                crate::audio::ClickSound,
                                Interaction::None,
                                FocusPolicy::Block,
                                BackgroundColor(Color::srgb_u8(162, 116, 42)),
                                Node {
                                    flex_grow: 1.0,
                                    justify_content: JustifyContent::Center,
                                    padding: UiRect::axes(Val::Px(18.0), Val::Px(8.0)),
                                    border_radius: BorderRadius::all(Val::Px(3.0)),
                                    ..default()
                                },
                                children![(
                                    Text::new("Done"),
                                    TextFont::from_font_size(18.0).with_font(fonts.display.clone()),
                                    TextColor(PAPER),
                                )],
                            ));
                        });
                });
        });
    commands.spawn((
        FrameRate,
        Text::new(""),
        TextFont::from_font_size(13.0),
        TextColor(Color::srgb_u8(238, 224, 193)),
        BackgroundColor(Color::srgba_u8(29, 22, 15, 200)),
        GlobalZIndex(3),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(50.0),
            bottom: Val::Px(4.0),
            padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
            display: Display::None,
            ..default()
        },
    ));
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn press(
    keys: Res<ButtonInput<KeyCode>>,
    mut commands: Commands,
    mut screen: ResMut<SettingsScreen>,
    mut prefs: ResMut<Prefs>,
    quality: Res<Quality>,
    mut transition: ResMut<crate::graphics::QualityTransition>,
    mut render: ResMut<RendererOptions>,
    graphics: Res<Graphics>,
    sound: Option<ResMut<crate::audio::Sound>>,
    updates: Option<ResMut<crate::update::Updates>>,
    session: Option<NonSendMut<Session>>,
    (mut notes, mut confirm, mut lineup, mut saves, mut exit): (
        ResMut<crate::release_notes::Shown>,
        ResMut<crate::confirm::Confirm>,
        ResMut<crate::session::Lineup>,
        ResMut<crate::save_library::SaveLibrary>,
        MessageWriter<AppExit>,
    ),
    done: Query<&Interaction, (Changed<Interaction>, With<Done>)>,
    tabs: Query<(&TabButton, &Interaction), Changed<Interaction>>,
    choices: Query<(&ChoiceButton, &Interaction), Changed<Interaction>>,
) {
    if !screen.open || transition.active() {
        return;
    }
    if let Some(action) = screen.binding
        && let Some(&key) = keys.get_just_pressed().next()
    {
        if key == KeyCode::Escape {
            screen.binding = None;
            screen.notice.clear();
        } else if crate::key_bindings::assign(&mut prefs.key_bindings, action, key) {
            screen.binding = None;
            prefs.save();
            screen.notice = format!("Key set to {}.", crate::key_bindings::label(key));
        } else {
            screen.notice = "Choose a letter, a supported function key, or Esc to cancel.".into();
        }
        return;
    }
    if keys.just_pressed(KeyCode::Escape) || done.iter().any(|i| *i == Interaction::Pressed) {
        screen.close();
        return;
    }
    for (tab, interaction) in &tabs {
        if *interaction == Interaction::Pressed {
            screen.tab = tab.0;
            screen.binding = None;
        }
    }
    let mut sound = sound;
    let mut updates = updates;
    let mut session = session;
    for (choice, interaction) in &choices {
        if *interaction != Interaction::Pressed {
            continue;
        }
        let step = |value: f32, delta: i8, low: f32, high: f32, by: f32| {
            { ((value + f32::from(delta) * by) / by).round() * by }.clamp(low, high)
        };
        match choice.0 {
            Choice::ToggleReplayRecording => {
                screen.notice = match session.as_mut() {
                    Some(session) => session.toggle_replay_recording().unwrap_or_else(|error| error),
                    None => "Open a playable village first.".into(),
                };
            }
            Choice::WatchLatestReplay => {
                screen.notice = match crate::replay_viewer::open_latest() {
                    Ok(()) => {
                        if let Some(session) = session.as_mut() {
                            session.set_running(false);
                        }
                        "Replay viewer opened.".into()
                    }
                    Err(error) => error,
                };
            }
            Choice::ExportBackup => {
                if let Some(session) = session.as_deref() && !saves.busy() {
                    saves.export(session);
                    screen.notice = "Saving your backup…".into();
                }
            }
            Choice::ImportBackup | Choice::ImportBrowserReplay => {
                if !saves.busy() {
                    let (kind, label) = if matches!(choice.0, Choice::ImportBrowserReplay) {
                        (crate::save_library::ImportKind::BrowserReplay, "Drop a browser backup into this window to convert its history.")
                    } else {
                        (crate::save_library::ImportKind::Village, "Drop your Belfry backup file into this window.")
                    };
                    saves.waiting_for_file = Some(kind);
                    screen.notice = label.into();
                }
            }
            Choice::BrowseSaves(delta) => {
                screen.notice = saves.step(delta).err().unwrap_or_default();
            }
            Choice::OpenSavedVillage | Choice::NewSaveSlot => {
                if saves.busy() {
                    screen.notice = "Wait for the backup operation to finish.".into();
                    return;
                }
                let result = if matches!(choice.0, Choice::NewSaveSlot) {
                    saves.new_village()
                } else if let Some(session) = session.as_deref() {
                    saves.open_selected(session)
                } else {
                    Err("Open a village from the game first.".into())
                };
                match result {
                    Ok(()) => { exit.write(AppExit::Success); }
                    Err(error) => screen.notice = error,
                }
                return;
            }
            Choice::BindKey(key) => {
                screen.binding = Some(key);
                screen.notice = "Press a key, or Esc to cancel.".into();
            }
            Choice::Notes(by) => notes.step(by),
            Choice::ResetKeys => {
                prefs.key_bindings.clear();
                prefs.save();
                screen.binding = None;
                screen.notice = "Default keys restored.".into();
            }
            Choice::Preset(preset) => {
                if graphics.software {
                    screen.notice = "Software rendering stays on Low.".into();
                } else {
                    if preset != *quality || render.custom() {
                        transition.request(preset, true);
                    }
                }
            }
            Choice::Detail(group) if !graphics.software => {
                render.cycle(*quality, group);
                renderer_options::persist(&mut commands);
            }
            Choice::Scale(delta) if !graphics.software && delta != 0 => {
                render.step_scale(*quality, delta);
                renderer_options::persist(&mut commands);
            }
            Choice::AdaptiveResolution => prefs.adaptive_resolution = !prefs.adaptive_resolution,
            Choice::Detail(_) | Choice::Scale(_) => {}
            Choice::Meshlets => {
                render.meshlets = !render.meshlets;
                renderer_options::persist(&mut commands);
            }
            Choice::Dlss => {
                render.dlss = !render.dlss;
                renderer_options::persist(&mut commands);
            }
            Choice::RayLighting => {
                render.ray_lighting = !render.ray_lighting;
                if render.ray_lighting {
                    transition.request(Quality::Ultra, false);
                }
                renderer_options::persist(&mut commands);
            }
            Choice::Fullscreen => prefs.fullscreen = !prefs.fullscreen,
            Choice::Frames(limit) => {
                prefs.frame_limit = Some(limit);
                prefs.unlimited_frames = limit == FrameLimit::Unlimited;
            }
            Choice::UiScale(delta) => {
                prefs.ui_scale = step(
                    prefs.ui_scale,
                    if delta == 0 { 1 } else { delta },
                    0.8,
                    1.3,
                    0.05,
                );
                if delta == 0 && prefs.ui_scale >= 1.3 - 1e-3 {
                    prefs.ui_scale = 0.8;
                }
            }
            Choice::Language(language) => prefs.language = language,
            Choice::ShowFps => prefs.show_fps = !prefs.show_fps,
            Choice::ShowPaths => prefs.show_paths = !prefs.show_paths,
            Choice::Sight(sight) => {
                let shown = prefs.sight(sight);
                *shown = !*shown;
            }
            Choice::Volume(delta) => {
                if let Some(sound) = sound.as_mut() {
                    let volume = sound.volume();
                    sound.set_volume(step(volume, delta, 0.0, 1.0, 0.05));
                    if delta > 0 && sound.muted() {
                        sound.set_muted(false);
                    }
                }
            }
            Choice::MusicVolume(delta) => {
                if let Some(sound) = sound.as_mut() {
                    let volume = sound.music_volume();
                    sound.set_music_volume(step(volume, delta, 0.0, 1.0, 0.05));
                }
            }
            Choice::Sound => {
                if let Some(sound) = sound.as_mut() {
                    let muted = !sound.muted();
                    sound.set_muted(muted);
                }
            }
            Choice::MuteBackground => prefs.mute_in_background = !prefs.mute_in_background,
            Choice::PauseBackground => prefs.pause_in_background = !prefs.pause_in_background,
            Choice::PauseForRaids => prefs.pause_for_raids = !prefs.pause_for_raids,
            Choice::JumpToRaiders => prefs.jump_to_raiders = !prefs.jump_to_raiders,
            Choice::RestartGuide => {
                prefs.guide = crate::construction::tutorial::Progress::Step(0);
                prefs.hints.clear();
                screen.close();
            }
            Choice::Everything => prefs.everything = !prefs.everything,
            Choice::CampaignRules(classic) => prefs.classic_campaign = classic,
            Choice::CameraSpeed(delta) => {
                prefs.camera_speed = step(
                    prefs.camera_speed,
                    if delta == 0 { 1 } else { delta },
                    0.5,
                    2.0,
                    0.1,
                );
            }
            Choice::SaveNow => {
                screen.notice = match session.as_mut().map(|session| session.save_now()) {
                    Some(true) => "Saved.".into(),
                    Some(false) => {
                        "This village is not saved (it was started without a save file).".into()
                    }
                    None => String::new(),
                };
            }
            Choice::CheckUpdates => {
                if let Some(updates) = updates.as_mut() {
                    if matches!(updates.status, crate::update::Status::Ready(_)) {
                        match crate::menu::restart_to_update(session.as_deref_mut()) {
                            Ok(()) => {
                                exit.write(AppExit::Success);
                            }
                            Err(why) => screen.notice = why,
                        }
                        return;
                    }
                    // Say why the last check failed, or why this copy cannot update.
                    screen.notice = updates.status.detail().unwrap_or_default().into();
                    updates.check();
                }
            }
            Choice::AutoUpdate => {
                if let Some(updates) = updates.as_mut() {
                    let automatic = !updates.automatic;
                    updates.set_automatic(automatic);
                }
            }
            Choice::Cheat(action, a, b) => {
                let done = session
                    .as_mut()
                    .is_some_and(|session| session.test_cheat(action, a, b));
                screen.notice = if done { "Done." } else { "Nothing to do now." }.into();
            }
            Choice::Level(radius) => {
                let done = session
                    .as_mut()
                    .is_some_and(|session| session.level_ground(radius, TEST_LEVEL_HEIGHT));
                screen.notice = if done {
                    "The ground is levelled."
                } else {
                    "The ground cannot be levelled now."
                }
                .into();
            }
            Choice::Showcase => {
                screen.close();
                confirm.ask(crate::confirm::Question {
                    title: "Build the showcase village?".into(),
                    text: "This clears every building except the town hall and builds a showcase village: a square wall with round bastions, ramparts with crossbows and guns, and one of every building.".into(),
                    yes: "Build it",
                    no: "Cancel",
                    then: crate::confirm::Then::Showcase,
                });
                return;
            }
            Choice::ModelVillage => {
                screen.close();
                confirm.ask(crate::confirm::Question {
                    title: "Build the model village?".into(),
                    text: "This clears every building except the town hall and replaces the village with a concentric castle and its surrounding settlement.".into(),
                    yes: "Build it",
                    no: "Cancel",
                    then: crate::confirm::Then::ModelVillage,
                });
                return;
            }
            Choice::BuildingLineup => {
                screen.close();
                confirm.ask(crate::confirm::Question {
                    title: "Build the building lineup?".into(),
                    text: "This clears every building except the town hall and lines up every kind of building at every tier.".into(),
                    yes: "Build it",
                    no: "Cancel",
                    then: crate::confirm::Then::BuildingLineup,
                });
                return;
            }
            Choice::TestHall => {
                screen.notice = match crate::test_hall::launch() {
                    Ok(()) => {
                        if let Some(session) = session.as_mut() {
                            session.set_running(false);
                        }
                        "Building test hall opened.".into()
                    }
                    Err(error) => error,
                };
            }
            Choice::Restart => {
                let Some(session) = session.as_mut() else {
                    return;
                };
                if let Some(why) = session.restart_blocker() {
                    screen.notice = why.into();
                    return;
                }
                screen.close();
                confirm.ask(crate::confirm::Question::restart(session));
                return;
            }
            Choice::RestoreArchive => {
                let Some(session) = session.as_mut() else {
                    return;
                };
                let Some((days, buildings)) = session.restart_archive_facts() else {
                    screen.notice = "There is no archived village to bring back.".into();
                    return;
                };
                screen.close();
                confirm.ask(crate::confirm::Question {
                    title: "Bring back the old village?".into(),
                    text: format!("This brings back the village you pulled down (day {days}, {buildings} buildings). The village you have now is lost, and cannot be brought back."),
                    yes: "Bring it back",
                    no: "Cancel",
                    then: crate::confirm::Then::RestoreArchive,
                });
                return;
            }
            Choice::Lineup => lineup.0 = !lineup.0,
            Choice::BurnSelected => {
                let done = session
                    .as_mut()
                    .is_some_and(|session| session.burn_selected());
                screen.notice = if done {
                    "It is burning."
                } else {
                    "Select a building on the map first."
                }
                .into();
            }
            Choice::Reset => {
                *render = RendererOptions::default();
                renderer_options::persist(&mut commands);
                let keep = (prefs.pause_in_background, prefs.mute_in_background);
                let campaign = (prefs.pause_for_raids, prefs.jump_to_raiders, prefs.classic_campaign);
                let name = std::mem::take(&mut prefs.name);
                let keys = std::mem::take(&mut prefs.key_bindings);
                *prefs = Prefs::default();
                (prefs.pause_in_background, prefs.mute_in_background) = keep;
                (prefs.pause_for_raids, prefs.jump_to_raiders, prefs.classic_campaign) = campaign;
                prefs.name = name;
                prefs.key_bindings = keys;
            }
        }
    }
    if prefs.is_changed() {
        prefs.save();
    }
}

fn backup_files(
    mut screen: ResMut<SettingsScreen>,
    mut saves: ResMut<crate::save_library::SaveLibrary>,
    mut drops: MessageReader<bevy::window::FileDragAndDrop>,
) {
    if !screen.open || screen.tab != Tab::Data {
        saves.waiting_for_file = None;
        drops.clear();
        return;
    }
    for event in drops.read() {
        if let bevy::window::FileDragAndDrop::DroppedFile { path_buf, .. } = event
            && let Some(kind) = saves.waiting_for_file
            && !saves.busy()
        {
            saves.import(path_buf.clone());
            screen.notice = match kind {
                crate::save_library::ImportKind::Village => "Importing and checking the backup…",
                crate::save_library::ImportKind::BrowserReplay => "Checking the backup and converting the browser history…",
            }.into();
        }
    }
    if let Some(notice) = saves.poll() {
        screen.notice = notice;
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn refresh(
    screen: Res<SettingsScreen>,
    prefs: Res<Prefs>,
    quality: Res<Quality>,
    render: Res<RendererOptions>,
    sound: Option<Res<crate::audio::Sound>>,
    updates: Option<Res<crate::update::Updates>>,
    lineup: Res<crate::session::Lineup>,
    saves: Res<crate::save_library::SaveLibrary>,
    session: Option<NonSend<Session>>,
    mut root: Query<&mut Node, (With<Screen>, Without<Section>)>,
    mut sections: Query<(&Section, &mut Node), Without<Screen>>,
    mut tabs: Query<
        (
            &TabButton,
            &Interaction,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        Without<ChoiceButton>,
    >,
    mut values: Query<(&ChoiceValue, &mut Text), Without<Notice>>,
    mut buttons: Query<
        (
            &ChoiceButton,
            &Interaction,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        Without<TabButton>,
    >,
    mut notice: Query<&mut Text, (With<Notice>, Without<ChoiceValue>)>,
) {
    for mut node in &mut root {
        let display = if screen.open {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    if !screen.open {
        return;
    }
    for (section, mut node) in &mut sections {
        let display = if section.0 == screen.tab {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (tab, interaction, mut background, mut border) in &mut tabs {
        let on = tab.0 == screen.tab;
        background.0 = if on {
            BUTTON
        } else if *interaction != Interaction::None {
            BUTTON_HOVER
        } else {
            Color::NONE
        };
        let edge = if on {
            Color::srgb_u8(110, 85, 50)
        } else {
            Color::NONE
        };
        if border.top != edge {
            *border = BorderColor::all(edge);
        }
    }
    for (button, interaction, mut background, mut border) in &mut buttons {
        let selected =
            matches!(button.0, Choice::Preset(preset) if preset == *quality && !render.custom())
                || matches!(button.0, Choice::CampaignRules(classic) if classic == prefs.classic_campaign)
                || matches!(button.0, Choice::Language(language) if language == prefs.language)
                || matches!(button.0, Choice::Frames(limit) if limit == prefs.frame_limit());
        background.0 = if selected || *interaction != Interaction::None {
            BUTTON_HOVER
        } else {
            BUTTON
        };
        *border = BorderColor::all(if selected { PAPER_INK } else { PAPER_EDGE });
    }
    let on_off = |on: bool| if on { "On" } else { "Off" }.to_string();
    for (value, mut text) in &mut values {
        let next = match value.0 {
            Choice::ToggleReplayRecording => {
                if session.as_ref().is_some_and(|session| session.is_recording_replay()) {
                    "Stop recording"
                } else {
                    "Start recording"
                }.into()
            }
            Choice::BrowseSaves(0) => saves.label(),
            Choice::ImportBackup if saves.waiting_for_file == Some(crate::save_library::ImportKind::Village) => "Drop file here".into(),
            Choice::ImportBackup if saves.busy() => "Working…".into(),
            Choice::ImportBackup => "Import".into(),
            Choice::ImportBrowserReplay if saves.waiting_for_file == Some(crate::save_library::ImportKind::BrowserReplay) => "Drop file here".into(),
            Choice::ImportBrowserReplay if saves.busy() => "Working…".into(),
            Choice::ImportBrowserReplay => "Import history".into(),
            Choice::BindKey(key) if screen.binding == Some(key) => "Press a key…".into(),
            Choice::BindKey(key) => crate::key_bindings::label(crate::key_bindings::assigned(&prefs.key_bindings, key)),
            Choice::Preset(preset) => format!(
                "{}{}",
                if preset == *quality && !render.custom() {
                    "✓ "
                } else {
                    ""
                },
                preset.name()
            ),
            Choice::Detail(group) => render.level(*quality, group).name().to_string(),
            Choice::Scale(0) if prefs.adaptive_resolution => format!("{}% limit", render.scale()),
            Choice::Scale(0) => format!("{}%", render.scale()),
            Choice::AdaptiveResolution => on_off(prefs.adaptive_resolution),
            Choice::Scale(_) => continue,
            Choice::Meshlets => on_off(render.meshlets),
            Choice::Dlss => on_off(render.dlss),
            Choice::RayLighting => on_off(render.ray_lighting && *quality == Quality::Ultra),
            Choice::Fullscreen => on_off(prefs.fullscreen),
            Choice::UiScale(0) => format!("{:.0}%", prefs.ui_scale * 100.0),
            Choice::ShowFps => on_off(prefs.show_fps),
            Choice::ShowPaths => on_off(prefs.show_paths),
            Choice::Sight(sight) => on_off(prefs.shows(sight)),
            Choice::Volume(0) => sound.as_ref().map_or("–".into(), |sound| {
                format!("{:.0}%", sound.volume() * 100.0)
            }),
            Choice::MusicVolume(0) => sound.as_ref().map_or("–".into(), |sound| {
                format!("{:.0}%", sound.music_volume() * 100.0)
            }),
            Choice::Sound => sound
                .as_ref()
                .map_or("–".into(), |sound| on_off(!sound.muted())),
            Choice::MuteBackground => on_off(prefs.mute_in_background),
            Choice::PauseBackground => on_off(prefs.pause_in_background),
            Choice::PauseForRaids => on_off(prefs.pause_for_raids),
            Choice::JumpToRaiders => on_off(prefs.jump_to_raiders),
            Choice::Everything => on_off(prefs.everything),
            Choice::CameraSpeed(0) => format!("{:.1}×", prefs.camera_speed),
            Choice::CheckUpdates => updates
                .as_ref()
                .map_or("Unavailable".into(), |updates| updates.status.label()),
            Choice::AutoUpdate => updates
                .as_ref()
                .map_or("–".into(), |updates| on_off(updates.automatic)),
            Choice::Lineup => on_off(lineup.0),
            _ => continue,
        };
        if text.0 != next {
            text.0 = next;
        }
    }
    for mut text in &mut notice {
        if text.0 != screen.notice {
            text.0.clone_from(&screen.notice);
        }
    }
}

fn scroll(
    screen: Res<SettingsScreen>,
    wheel: Res<bevy::input::mouse::AccumulatedMouseScroll>,
    mut sheets: Query<(&Section, &ComputedNode, &mut ScrollPosition)>,
) {
    if !screen.is_open() || wheel.delta.y == 0.0 {
        return;
    }
    let units = match wheel.unit {
        bevy::input::mouse::MouseScrollUnit::Line => 37.0,
        bevy::input::mouse::MouseScrollUnit::Pixel => 1.0,
    };
    for (sheet, node, mut scroll) in &mut sheets {
        if sheet.0 != screen.tab {
            continue;
        }
        let last = ((node.content_size().y - node.size().y) * node.inverse_scale_factor()).max(0.0);
        scroll.y = (scroll.y - wheel.delta.y * units).clamp(0.0, last);
    }
}

fn apply_window_at_start(
    prefs: Res<Prefs>,
    mut window: Single<&mut Window>,
    benchmark: Option<Res<crate::camera::Benchmark>>,
) {
    if prefs.fullscreen {
        window.mode = WindowMode::BorderlessFullscreen(MonitorSelection::Current);
    }
    if benchmark.is_none() {
        window.present_mode = prefs.frame_limit().present_mode();
    }
}

fn apply(
    prefs: Res<Prefs>,
    mut window: Single<&mut Window>,
    mut scale: ResMut<UiScale>,
    benchmark: Option<Res<crate::camera::Benchmark>>,
) {
    if !prefs.is_changed() || prefs.is_added() {
        return;
    }
    window.mode = if prefs.fullscreen {
        WindowMode::BorderlessFullscreen(MonitorSelection::Current)
    } else {
        WindowMode::Windowed
    };
    if benchmark.is_none() {
        window.present_mode = prefs.frame_limit().present_mode();
    }
    if (scale.0 - prefs.ui_scale).abs() > 1e-4 {
        scale.0 = prefs.ui_scale;
    }
}

/// Whether the game draws only now and then: it is paused, and nobody touches it. The people, the
/// water and the fires stand still then, so a full rate would only heat the computer. Any key or
/// movement of the mouse wakes it at once (web/src/idle.ts).
#[derive(Resource, Default)]
pub(crate) struct Resting {
    on: bool,
    /// The time since the last frame says nothing about how fast this computer is.
    pub(crate) spaced: bool,
    quiet: f32,
}

const REST_AFTER: f32 = 1.5;
const REST_FRAME: Duration = Duration::from_millis(100);

impl Resting {
    fn update(&mut self, touched: bool, may_rest: bool, seconds: f32) {
        self.quiet = if touched || !may_rest { 0.0 } else { self.quiet + seconds };
        self.spaced = self.on;
        self.on = self.quiet > REST_AFTER;
    }
}

#[allow(clippy::too_many_arguments)]
fn rest(
    mut input: MessageReader<bevy::window::WindowEvent>,
    time: Res<Time<Real>>,
    session: Option<NonSend<Session>>,
    benchmark: Option<Res<crate::camera::Benchmark>>,
    roster: Option<Res<crate::villagers::Roster>>,
    winit: Option<ResMut<bevy::winit::WinitSettings>>,
    portraits: Option<Res<crate::portraits::Portraits>>,
    opening: Option<Res<crate::opening::Opening>>,
    mut resting: ResMut<Resting>,
) {
    use bevy::window::WindowEvent;
    let touched = input
        .read()
        .filter(|event| !matches!(event, WindowEvent::RequestRedraw(_) | WindowEvent::WindowOccluded(_)))
        .count()
        > 0;
    // (while a village opens, the village stands still too, but there is plenty to do)
    let still = !opening.is_some_and(|opening| opening.covers())
        && session.is_some_and(|session| !session.is_running() && !session.is_replay())
        && benchmark.is_none()
        && portraits.is_none()
        && roster.is_none_or(|roster| roster.following().is_none());
    let before = resting.on;
    resting.update(touched, still, time.delta_secs());
    if resting.on != before
        && let Some(mut winit) = winit
    {
        winit.focused_mode = if resting.on {
            bevy::winit::UpdateMode::reactive(REST_FRAME)
        } else {
            bevy::winit::UpdateMode::Continuous
        };
    }
}

fn pace_frames(
    prefs: Res<Prefs>,
    benchmark: Option<Res<crate::camera::Benchmark>>,
    mut previous: Local<Option<Instant>>,
) {
    let Some(interval) = prefs.frame_limit().interval().filter(|_| benchmark.is_none()) else {
        *previous = None;
        return;
    };
    if let Some(started) = *previous {
        let remaining = interval.saturating_sub(started.elapsed());
        if !remaining.is_zero() {
            std::thread::sleep(remaining);
        }
    }
    *previous = Some(Instant::now());
}

/// Pauses and silences the game while its window is behind others, when the settings ask.
fn background(
    prefs: Res<Prefs>,
    mut focus: MessageReader<WindowFocused>,
    sound: Option<ResMut<crate::audio::Sound>>,
    session: Option<NonSendMut<Session>>,
    mut paused_by_us: Local<bool>,
) {
    let Some(focused) = focus.read().last().map(|event| event.focused) else {
        return;
    };
    if let Some(mut sound) = sound {
        sound.set_backgrounded(!focused && prefs.mute_in_background);
    }
    let Some(mut session) = session else { return };
    if !focused && prefs.pause_in_background && session.is_running() {
        session.set_running(false);
        *paused_by_us = true;
    } else if focused && *paused_by_us {
        session.set_running(true);
        *paused_by_us = false;
    }
}

fn frame_rate(
    prefs: Res<Prefs>,
    time: Res<Time>,
    mut counter: Single<(&mut Text, &mut Node, &mut TextColor), With<FrameRate>>,
    mut smooth: Local<f32>,
) {
    let (text, node, colour) = &mut *counter;
    let display = if prefs.show_fps {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != display {
        node.display = display;
    }
    if !prefs.show_fps {
        return;
    }
    let dt = time.delta_secs().max(1e-4);
    *smooth = if *smooth == 0.0 {
        dt
    } else {
        *smooth * 0.92 + dt * 0.08
    };
    let label = format!("{:.0} fps · {:.1} ms", 1.0 / *smooth, *smooth * 1000.0);
    colour.set_if_neq(TextColor(crate::perf::fps_colour(1.0 / *smooth)));
    if text.0 != label {
        text.0 = label;
    }
}
