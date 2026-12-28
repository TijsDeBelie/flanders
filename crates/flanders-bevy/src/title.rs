//! The title screen and the loading screen: a painting of a village at sunset that moves (title/painting.wesl), the
//! game's name in gold leaf, the ways into a game as a short list, and parchment sheets for the choices that need more
//! than one press. No village stands behind it; opening.rs makes one ready meanwhile.
//!
//! While a village loads night falls over the painting, its windows light up one by one with the progress, and the view
//! moves in. Then the picture fades and the village itself is there.
//!
//! Sizes are shares of the smaller side of the window (`Val::VMin`), so the page keeps its shape in every window.
#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.

use std::path::PathBuf;

use bevy::{
    app::AppExit,
    asset::embedded_asset,
    camera::CameraOutputMode,
    clipboard::{Clipboard, ClipboardRead},
    image::ImageLoaderSettings,
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
        mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    },
    prelude::*,
    reflect::TypePath,
    render::render_resource::{AsBindGroup, BlendState, ShaderType},
    shader::ShaderRef,
    text::FontSize,
    ui::{FocusPolicy, IsDefaultUiCamera, UiSystems, UiTargetCamera, UiTransform, Val2, VisualBox},
    window::PrimaryWindow,
};

use crate::{
    confirm::{Confirm, ModalInput},
    graphics::{Quality, QualityTransition},
    opening::{self, Opening, Pack, Stage, Village},
    renderer_options::{self, RendererOptions},
    save_library::{self, SavedVillage},
    scene::Graphics,
    settings::{Prefs, SettingsScreen},
    together::StartRoom,
    ui_fonts::UiFonts,
    update::{Status, Updates},
};

const CREAM: Color = Color::srgb_u8(248, 236, 208);
const CREAM_SOFT: Color = Color::srgb_u8(219, 204, 174);
const GOLD: Color = Color::srgb_u8(246, 205, 116);
const AMBER: Color = Color::srgb_u8(255, 176, 120);
const INK: Color = Color::srgb_u8(52, 36, 22);
const INK_SOFT: Color = Color::srgb_u8(104, 82, 57);
const WINE: Color = Color::srgb_u8(138, 32, 26);
const WINE_LIT: Color = Color::srgb_u8(170, 47, 34);
const RULE: Color = Color::srgb_u8(172, 140, 91);
const NAME_LIMIT: usize = 20;

/// Saved villages on one page of the list.
const ROWS: usize = 5;

/// How long the entries of the menu take to come in, one after the other. They work from the first moment.
const ENTRY_SECONDS: f32 = 0.35;
const ENTRY_STEP: f32 = 0.055;

const SHADER: &str = "embedded://flanders_bevy/title/painting.wesl";
const MASKS: &str = "embedded://flanders_bevy/title/masks.png";
const LETTERING: &str = "embedded://flanders_bevy/title/title.png";
pub(crate) const PARCHMENT: &str = "embedded://flanders_bevy/title/parchment.png";
const COVER: &str = "embedded://flanders_bevy/graphics/loading-cover.jpg";

/// The painting's state, as painting.wesl reads it.
#[derive(ShaderType, Clone, Copy, Default, Debug)]
struct Scenery {
    pointer: Vec2,
    time: f32,
    evening: f32,
    lights: f32,
    closer: f32,
    shown: f32,
    alpha: f32,
}

#[derive(Asset, AsBindGroup, TypePath, Clone)]
struct Painting {
    #[uniform(0)]
    scenery: Scenery,
    #[texture(1)]
    #[sampler(2)]
    cover: Handle<Image>,
    #[texture(3)]
    #[sampler(4)]
    masks: Handle<Image>,
}

impl UiMaterial for Painting {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum Page {
    #[default]
    Menu,
    New,
    Load,
    Together,
}

/// Everything on the page that can be pressed.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum Choice {
    /// Go on with the last village.
    Continue,
    New,
    Load,
    Together,
    Achievements,
    Settings,
    Quit,
    /// Fetch the game's art again after that failed.
    Retry,
    /// Start again, as the version that was downloaded.
    Update,
    Quality(Quality),
    /// The field with the player's name.
    Name,
    /// Everything open from the start, or step by step (discovery.rs).
    Steps,
    Found,
    /// A row of the list of saved villages.
    Saved(usize),
    Newer,
    Older,
    /// Back into the last room, with the village founded for it.
    Again,
    Host,
    Join,
    Back,
}

impl Choice {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "continue" => Self::Continue,
            "new" => Self::New,
            "load" => Self::Load,
            "together" => Self::Together,
            "achievements" => Self::Achievements,
            "settings" => Self::Settings,
            "quit" => Self::Quit,
            "retry" => Self::Retry,
            "update" => Self::Update,
            "name" => Self::Name,
            "steps" => Self::Steps,
            "found" => Self::Found,
            "newer" => Self::Newer,
            "older" => Self::Older,
            "again" => Self::Again,
            "host" => Self::Host,
            "join" => Self::Join,
            "back" => Self::Back,
            _ => match name.strip_prefix("saved") {
                Some(row) => Self::Saved(row.parse().ok()?),
                None => Self::Quality(Quality::parse(name)?),
            },
        })
    }
}

#[derive(Resource, Default)]
struct Title {
    page: Page,
    /// The sheet that is out, or sliding back.
    sheet_page: Page,
    typing: bool,
    /// What the keys or the pointer are on.
    focus: Option<Choice>,
    pressed: Option<Choice>,
    /// How far each choice is lit, for those that are.
    lit: Vec<(Choice, f32)>,
    saves: Vec<(SavedVillage, Option<String>)>,
    /// The first saved village on the page of the list.
    first: usize,
    /// The village to go on with, in words.
    current: String,
    current_detail: String,
    notice: String,
    /// A newer version is downloaded.
    updated: bool,
    /// The village last played in a room, and how it stands.
    room: Option<(std::path::PathBuf, String)>,
    invite: Option<ClipboardRead<String>>,
    /// Seconds since the painting came into view.
    age: f32,
    waited: f32,
    scenery: Scenery,
    menu: f32,
    loading: f32,
    sheet: f32,
    progress: f32,
    tip_age: f32,
    tips: Vec<(String, String)>,
    tip: usize,
}

impl Title {
    fn has(&self, choice: Choice, opening: &Opening) -> bool {
        let Some(launch) = opening.launch() else { return false };
        match choice {
            Choice::Continue => launch.saved,
            Choice::Load => self.saves.len() > usize::from(launch.saved),
            Choice::Retry => matches!(opening.pack(), Some(Pack::Failed(_))),
            Choice::Update => self.updated,
            Choice::Saved(row) => self.saves.get(self.first + row).is_some(),
            Choice::Newer => self.first > 0,
            Choice::Again => self.room.is_some(),
            Choice::Older => self.first + ROWS < self.saves.len(),
            _ => true,
        }
    }

    /// What the arrow keys go through on this page, from top to bottom.
    fn list(&self, opening: &Opening) -> Vec<Choice> {
        let all: Vec<Choice> = match self.page {
            Page::Menu => [
                Choice::Continue,
                Choice::New,
                Choice::Load,
                Choice::Together,
                Choice::Achievements,
                Choice::Settings,
                Choice::Quit,
                Choice::Retry,
                Choice::Update,
            ]
            .to_vec(),
            Page::New => [Choice::Name, Choice::Steps, Choice::Found, Choice::Back].to_vec(),
            Page::Load => (0..ROWS)
                .map(Choice::Saved)
                .chain([Choice::Newer, Choice::Older, Choice::Back])
                .collect(),
            Page::Together => [Choice::Name, Choice::Again, Choice::Host, Choice::Join, Choice::Back].to_vec(),
        };
        all.into_iter().filter(|choice| self.has(*choice, opening)).collect()
    }

    fn step(&mut self, by: isize, opening: &Opening) {
        let list = self.list(opening);
        if list.is_empty() {
            return;
        }
        let at = self.focus.and_then(|focus| list.iter().position(|choice| *choice == focus));
        let next = match at {
            Some(at) => (at as isize + by).rem_euclid(list.len() as isize) as usize,
            None if by < 0 => list.len() - 1,
            None => 0,
        };
        self.focus = Some(list[next]);
    }

    fn open(&mut self, page: Page, focus: Option<Choice>) {
        self.page = page;
        if page != Page::Menu {
            self.sheet_page = page;
        }
        self.typing = false;
        self.focus = focus;
        self.notice.clear();
    }

    /// Reads the day and size of the villages on this page of the list.
    fn read_page(&mut self) {
        for (save, detail) in self.saves.iter_mut().skip(self.first).take(ROWS) {
            if detail.is_none() {
                *detail = Some(save.detail());
            }
        }
    }

    /// Turns the list by whole pages, staying on it.
    fn turn(&mut self, pages: isize) {
        let last = self.saves.len().saturating_sub(1) / ROWS;
        let page = (self.first / ROWS).saturating_add_signed(pages).min(last);
        self.first = page * ROWS;
        self.read_page();
    }

    fn lit(&self, choice: Choice) -> f32 {
        self.lit.iter().find(|(lit, _)| *lit == choice).map_or(0.0, |(_, amount)| *amount)
    }

    /// How far something of a group has come in, from 0 to 1; `order` lets one thing follow another.
    fn shown(&self, group: Group, order: f32) -> f32 {
        let entered = smooth((self.age - 0.25 - order * ENTRY_STEP) / ENTRY_SECONDS);
        match group {
            Group::Always => entered * self.menu.max(self.loading),
            Group::Menu => entered * self.menu,
            Group::Loading => self.loading,
            Group::Tip => self.loading * smooth(self.tip_age / 0.5) * smooth((TIP_SECONDS - self.tip_age) / 0.5),
            Group::Sheet => 1.0,
        }
    }
}

const TIP_SECONDS: f32 = 8.0;

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn approach(value: &mut f32, goal: f32, step: f32) {
    *value += (goal - *value).clamp(-step, step);
}

/// Things that come and go together.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Group {
    /// The game's name stays from the title to the loading screen.
    Always,
    Menu,
    Loading,
    Tip,
    Sheet,
}

#[derive(Component)]
struct Root;
#[derive(Component)]
struct TitleCamera;
#[derive(Component)]
struct Canvas;
#[derive(Component)]
struct Lettering;
#[derive(Component)]
struct Sheet;
#[derive(Component)]
struct Fill;
#[derive(Component)]
struct Spark;
/// The small lozenge before an entry of the menu.
#[derive(Component)]
struct Mark(Choice);
/// An entry of the menu that moves in, and aside while it is lit.
#[derive(Component)]
struct Entry(f32);
/// A button on parchment; the first one of a sheet is in sealing-wax red.
#[derive(Component)]
struct Plate {
    main: bool,
}
#[derive(Component)]
struct Track;

/// Text colour, and the colour it takes while its choice is lit.
#[derive(Component)]
struct Tint {
    plain: Color,
    lit: Color,
    choice: Option<Choice>,
    group: Group,
    order: f32,
}

/// Parts that are there on one page only.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Part {
    Menu,
    Loading,
    Sheet(Page),
    Turn,
}

/// Texts that change.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Words {
    Current,
    Name,
    Steps,
    StepsDetail,
    SavedName(usize),
    SavedDetail(usize),
    PageNumber,
    Room,
    Notice,
    Pack,
    Update,
    Village,
    Message,
    Percent,
    TipTitle,
    Tip,
}

pub(crate) struct TitlePlugin;

impl Plugin for TitlePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "title/painting.wesl");
        embedded_asset!(app, "title/masks.png");
        embedded_asset!(app, "title/title.png");
        embedded_asset!(app, "title/parchment.png");
        app.add_plugins(UiMaterialPlugin::<Painting>::default())
            .init_resource::<Title>()
            .add_systems(Startup, (read_saves, layout).chain())
            .add_systems(
                PreUpdate,
                keys.in_set(ModalInput)
                    .after(InputSystems)
                    .before(UiSystems::Focus)
                    .run_if(opening::covered),
            )
            .add_systems(
                Update,
                (follow_script.run_if(resource_exists::<Script>), press, act, advance, write, arrange, paint)
                    .chain()
                    .run_if(opening::covered),
            )
            .add_systems(Update, lift.after(paint))
            .add_systems(Update, follow_script.run_if(resource_exists::<Script>.and_then(not(opening::covered))));
    }
}

fn read_saves(opening: Res<Opening>, mut title: ResMut<Title>) {
    let Some(launch) = opening.launch() else { return };
    title.saves = save_library::saved_villages().into_iter().map(|save| (save, None)).collect();
    if launch.saved {
        title.current = save_library::village_name(&launch.save);
        title.current_detail = save_library::saved_village(&launch.save).map_or_else(String::new, |save| save.detail());
    }
    title.tips = serde_json::from_str::<std::collections::BTreeMap<String, Lesson>>(include_str!(
        "../texts/realm-lessons.json"
    ))
    .map(|lessons| {
        let mut lessons: Vec<_> = lessons.into_values().collect();
        lessons.sort_by_key(|lesson| lesson.day);
        lessons.into_iter().map(|lesson| (lesson.title, lesson.text)).collect()
    })
    .unwrap_or_default();
    // Another one each time the game starts.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    title.tip = now.as_secs() as usize;
    title.focus = title.list(&opening).first().copied();
}

#[derive(serde::Deserialize)]
struct Lesson {
    day: u32,
    title: String,
    text: String,
}

fn v(share: f32) -> Val {
    Val::VMin(share)
}

fn font(size: f32, face: &Handle<Font>) -> TextFont {
    TextFont::from_font_size(FontSize::VMin(size)).with_font(face.clone())
}

fn plain_font(size: f32) -> TextFont {
    TextFont::from_font_size(FontSize::VMin(size))
}

impl Tint {
    fn new(colour: Color, group: Group, order: f32) -> Self {
        Self { plain: colour, lit: colour, choice: None, group, order }
    }

    fn of(choice: Choice, plain: Color, lit: Color, group: Group, order: f32) -> Self {
        Self { plain, lit, choice: Some(choice), group, order }
    }
}

fn shade() -> TextShadow {
    TextShadow { offset: Vec2::new(0.0, 1.5), color: Color::srgba(0.02, 0.01, 0.0, 0.85) }
}

fn cover_all() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::ZERO,
        right: Val::ZERO,
        top: Val::ZERO,
        bottom: Val::ZERO,
        ..default()
    }
}

fn layout(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    server: Res<AssetServer>,
    mut paintings: ResMut<Assets<Painting>>,
) {
    let camera = commands
        .spawn((
            TitleCamera,
            Camera2d,
            Camera {
                order: 10,
                clear_color: ClearColorConfig::Custom(Color::NONE),
                // The page is drawn into a picture of its own first, which lies over the village as the cover lifts.
                output_mode: CameraOutputMode::Write {
                    blend_state: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    clear_color: ClearColorConfig::None,
                },
                ..default()
            },
            Msaa::Off,
        ))
        .id();
    let painting = paintings.add(Painting {
        scenery: Scenery { alpha: 1.0, ..default() },
        cover: server.load(COVER),
        masks: server
            .load_builder()
            .with_settings(|settings: &mut ImageLoaderSettings| settings.is_srgb = false)
            .load(MASKS),
    });
    commands
        .spawn((
            Root,
            UiTargetCamera(camera),
            GlobalZIndex(1),
            Interaction::None,
            FocusPolicy::Block,
            Node { overflow: Overflow::clip(), ..cover_all() },
        ))
        .with_children(|root| {
            root.spawn((Canvas, MaterialNode(painting), cover_all()));
            root.spawn((
                Lettering,
                ImageNode { color: Color::NONE, ..ImageNode::new(server.load(LETTERING)) },
                Node {
                    position_type: PositionType::Absolute,
                    left: v(6.0),
                    bottom: v(42.5),
                    width: v(64.0),
                    max_width: Val::Percent(88.0),
                    aspect_ratio: Some(1380.0 / 330.0),
                    ..default()
                },
            ));
            root.spawn((
                Part::Menu,
                Node {
                    position_type: PositionType::Absolute,
                    left: v(5.4),
                    bottom: v(5.0),
                    height: v(36.0),
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
            ))
            .with_children(|menu| main_menu(menu, &fonts));
            root.spawn((
                Part::Loading,
                Node {
                    position_type: PositionType::Absolute,
                    left: v(8.0),
                    bottom: v(5.0),
                    width: v(68.0),
                    max_width: Val::Percent(84.0),
                    height: v(34.0),
                    flex_direction: FlexDirection::Column,
                    display: Display::None,
                    ..default()
                },
            ))
            .with_children(|panel| loading_panel(panel, &fonts));
            root.spawn((
                Part::Menu,
                Node {
                    position_type: PositionType::Absolute,
                    right: v(5.0),
                    bottom: v(5.0),
                    max_width: v(62.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexEnd,
                    row_gap: v(0.7),
                    ..default()
                },
            ))
            .with_children(|corner| graphics_corner(corner, &fonts));
            root.spawn((
                Sheet,
                Interaction::None,
                FocusPolicy::Block,
                ImageNode {
                    image_mode: NodeImageMode::Sliced(TextureSlicer {
                        border: BorderRect::from(72.0),
                        max_corner_scale: 1.0,
                        ..default()
                    }),
                    // The parchment runs on under the margins.
                    visual_box: VisualBox::BorderBox,
                    ..ImageNode::new(server.load(PARCHMENT))
                },
                UiTransform::default(),
                Node {
                    position_type: PositionType::Absolute,
                    right: v(4.0),
                    top: v(5.0),
                    width: v(66.0),
                    max_width: Val::Percent(94.0),
                    max_height: Val::Percent(92.0),
                    padding: UiRect::axes(v(7.0), v(6.0)),
                    flex_direction: FlexDirection::Column,
                    display: Display::None,
                    ..default()
                },
            ))
            .with_children(|sheet| {
                for (page, build) in [
                    (Page::New, new_sheet as fn(&mut ChildSpawnerCommands, &UiFonts)),
                    (Page::Load, load_sheet),
                    (Page::Together, together_sheet),
                ] {
                    sheet
                        .spawn((
                            Part::Sheet(page),
                            Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: v(1.7),
                                display: Display::None,
                                ..default()
                            },
                        ))
                        .with_children(|content| {
                            build(content, &fonts);
                            content.spawn((
                                Words::Notice,
                                Text::new(""),
                                plain_font(2.1),
                                TextColor(WINE),
                                Tint::new(WINE, Group::Sheet, 0.0),
                            ));
                        });
                }
            });
        });
}

fn main_menu(menu: &mut ChildSpawnerCommands, fonts: &UiFonts) {
    for (order, (choice, label)) in [
        (Choice::Continue, "Continue"),
        (Choice::New, "New game"),
        (Choice::Load, "Load a village"),
        (Choice::Together, "Play together"),
        (Choice::Achievements, "Achievements"),
        (Choice::Settings, "Settings"),
        (Choice::Quit, "Quit"),
    ]
    .into_iter()
    .enumerate()
    {
        let order = order as f32;
        menu.spawn((
            choice,
            Entry(order),
            Interaction::None,
            FocusPolicy::Block,
            crate::audio::ClickSound,
            UiTransform::default(),
            Node {
                align_items: AlignItems::FlexStart,
                padding: UiRect::axes(v(0.8), v(0.5)),
                min_width: v(44.0),
                ..default()
            },
        ))
        .with_children(|entry| {
            entry.spawn((
                Mark(choice),
                BackgroundColor(Color::NONE),
                UiTransform::from_rotation(Rot2::degrees(45.0)),
                Node {
                    width: v(1.15),
                    height: v(1.15),
                    margin: UiRect::new(v(0.3), v(1.3), v(1.75), Val::ZERO),
                    ..default()
                },
            ));
            entry
                .spawn(Node { flex_direction: FlexDirection::Column, ..default() })
                .with_children(|lines| {
                    lines.spawn((
                        Text::new(label),
                        font(3.5, &fonts.roman),
                        TextColor(Color::NONE),
                        shade(),
                        Tint::of(choice, CREAM, GOLD, Group::Menu, order),
                    ));
                    if choice == Choice::Continue {
                        lines.spawn((
                            Words::Current,
                            Text::new(""),
                            plain_font(1.95),
                            TextColor(Color::NONE),
                            shade(),
                            Tint::new(CREAM_SOFT, Group::Menu, order),
                        ));
                    }
                });
        });
    }
}

fn graphics_corner(corner: &mut ChildSpawnerCommands, fonts: &UiFonts) {
    let line = |corner: &mut ChildSpawnerCommands, words: Words, colour: Color, size: f32, order: f32| {
        corner.spawn((
            words,
            Text::new(""),
            TextLayout::justify(Justify::Right),
            plain_font(size),
            TextColor(Color::NONE),
            shade(),
            Tint::new(colour, Group::Menu, order),
        ));
    };
    line(corner, Words::Notice, AMBER, 2.1, 0.0);
    line(corner, Words::Pack, CREAM_SOFT, 1.9, 0.0);
    text_button(corner, Choice::Retry, "Try again", 2.6, 0.0, fonts);
    line(corner, Words::Update, CREAM_SOFT, 1.9, 0.0);
    text_button(corner, Choice::Update, "Restart now", 2.6, 0.0, fonts);
    corner
        .spawn(Node { align_items: AlignItems::Baseline, column_gap: v(0.6), ..default() })
        .with_children(|row| {
            row.spawn((
                Text::new("Graphics"),
                plain_font(1.9),
                TextColor(Color::NONE),
                shade(),
                Tint::new(CREAM_SOFT, Group::Menu, 4.0),
                Node { margin: UiRect::right(v(0.8)), ..default() },
            ));
            for (index, quality) in Quality::ALL.into_iter().enumerate() {
                text_button(row, Choice::Quality(quality), quality.name(), 2.5, 4.0 + index as f32, fonts);
            }
        });
    corner.spawn((
        Text::new(format!("Version {}", crate::update::version())),
        plain_font(1.6),
        TextColor(Color::NONE),
        shade(),
        Tint::new(CREAM_SOFT.with_alpha(0.7), Group::Menu, 7.0),
    ));
}

/// A word on the painting that can be pressed.
fn text_button(
    parent: &mut ChildSpawnerCommands,
    choice: Choice,
    label: &str,
    size: f32,
    order: f32,
    fonts: &UiFonts,
) {
    parent
        .spawn((
            choice,
            Interaction::None,
            FocusPolicy::Block,
            crate::audio::ClickSound,
            Node { padding: UiRect::axes(v(0.9), v(0.5)), ..default() },
        ))
        .with_child((
            Text::new(label),
            font(size, &fonts.roman),
            TextColor(Color::NONE),
            shade(),
            Tint::of(choice, CREAM, GOLD, Group::Menu, order),
        ));
}

fn loading_panel(panel: &mut ChildSpawnerCommands, fonts: &UiFonts) {
    panel.spawn((
        Words::Village,
        Text::new(""),
        font(4.4, &fonts.roman),
        TextColor(Color::NONE),
        shade(),
        Tint::new(CREAM, Group::Loading, 0.0),
    ));
    panel
        .spawn((
            Track,
            BackgroundColor(Color::NONE),
            BorderColor::all(Color::NONE),
            Node {
                width: Val::Percent(100.0),
                height: v(1.0),
                margin: UiRect::vertical(v(1.7)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(v(0.5)),
                ..default()
            },
        ))
        .with_children(|track| {
            track
                .spawn((
                    Fill,
                    BackgroundColor(Color::NONE),
                    Node {
                        width: Val::ZERO,
                        height: Val::Percent(100.0),
                        border_radius: BorderRadius::all(v(0.5)),
                        ..default()
                    },
                ))
                .with_child((
                    Spark,
                    BackgroundColor(Color::NONE),
                    UiTransform::from_rotation(Rot2::degrees(45.0)),
                    Node {
                        position_type: PositionType::Absolute,
                        right: v(-0.8),
                        top: v(-0.45),
                        width: v(1.6),
                        height: v(1.6),
                        ..default()
                    },
                ));
        });
    panel
        .spawn(Node { justify_content: JustifyContent::SpaceBetween, ..default() })
        .with_children(|row| {
            for words in [Words::Message, Words::Percent] {
                row.spawn((
                    words,
                    Text::new(""),
                    plain_font(2.2),
                    TextColor(Color::NONE),
                    shade(),
                    Tint::new(CREAM_SOFT, Group::Loading, 0.0),
                ));
            }
        });
    panel.spawn((
        Words::TipTitle,
        Text::new(""),
        font(2.7, &fonts.roman),
        TextColor(Color::NONE),
        shade(),
        Tint::new(GOLD, Group::Tip, 0.0),
        Node { margin: UiRect::new(Val::ZERO, Val::ZERO, v(3.2), v(0.4)), ..default() },
    ));
    panel.spawn((
        Words::Tip,
        Text::new(""),
        plain_font(2.1),
        TextColor(Color::NONE),
        shade(),
        Tint::new(CREAM, Group::Tip, 0.0),
    ));
}

fn heading(sheet: &mut ChildSpawnerCommands, title: &str, text: &str, fonts: &UiFonts) {
    sheet.spawn((
        Text::new(title),
        font(4.6, &fonts.display),
        TextColor(WINE),
        Tint::new(WINE, Group::Sheet, 0.0),
    ));
    sheet.spawn((
        Node { height: Val::Px(1.0), margin: UiRect::top(v(-1.0)), flex_shrink: 0.0, ..default() },
        BackgroundColor(RULE),
    ));
    if !text.is_empty() {
        paragraph(sheet, text, INK, 2.25);
    }
}

fn paragraph(sheet: &mut ChildSpawnerCommands, text: &str, colour: Color, size: f32) {
    sheet.spawn((
        Text::new(text),
        plain_font(size),
        TextColor(colour),
        Tint::new(colour, Group::Sheet, 0.0),
    ));
}

fn name_field(sheet: &mut ChildSpawnerCommands, fonts: &UiFonts) {
    sheet
        .spawn(Node { flex_direction: FlexDirection::Column, row_gap: v(0.6), ..default() })
        .with_children(|field| {
            paragraph(field, "Your name", INK_SOFT, 2.0);
            field
                .spawn((
                    Choice::Name,
                    Plate { main: false },
                    Interaction::None,
                    FocusPolicy::Block,
                    BackgroundColor(Color::NONE),
                    BorderColor::all(RULE),
                    Node {
                        padding: UiRect::axes(v(1.4), v(0.8)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(v(0.4)),
                        ..default()
                    },
                ))
                .with_child((
                    Words::Name,
                    crate::dutch::Verbatim,
                    Text::new(""),
                    font(2.8, &fonts.roman),
                    TextColor(INK),
                    Tint::new(INK, Group::Sheet, 0.0),
                ));
            paragraph(field, "It stands over your town hall, and other players see it.", INK_SOFT, 1.85);
        });
}

/// A button on parchment, with a second, smaller line if `detail` is given.
fn plate(
    parent: &mut ChildSpawnerCommands,
    choice: Choice,
    label: impl Bundle,
    detail: Option<Words>,
    main: bool,
    grow: f32,
    fonts: &UiFonts,
) {
    let (plain, soft) = if main { (CREAM, CREAM_SOFT) } else { (INK, INK_SOFT) };
    parent
        .spawn((
            choice,
            Plate { main },
            Interaction::None,
            FocusPolicy::Block,
            crate::audio::ClickSound,
            BackgroundColor(Color::NONE),
            BorderColor::all(RULE),
            Node {
                flex_direction: FlexDirection::Column,
                flex_grow: grow,
                padding: UiRect::axes(v(1.6), v(0.8)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(v(0.4)),
                ..default()
            },
        ))
        .with_children(|button| {
            button.spawn((label, font(2.8, &fonts.roman), TextColor(plain), Tint::new(plain, Group::Sheet, 0.0)));
            if let Some(words) = detail {
                button.spawn((
                    words,
                    Text::new(""),
                    plain_font(1.9),
                    TextColor(soft),
                    Tint::new(soft, Group::Sheet, 0.0),
                ));
            }
        });
}

fn row() -> Node {
    Node { column_gap: v(1.2), align_items: AlignItems::Center, ..default() }
}

fn new_sheet(sheet: &mut ChildSpawnerCommands, fonts: &UiFonts) {
    heading(
        sheet,
        "A new village",
        "Raise a village out of the fields, and a castle to keep it. Two villages near you are run by the computer: \
         they trade with you, and they raid you. Every five to ten days another lord joins them. The villages you already have are kept.",
        fonts,
    );
    name_field(sheet, fonts);
    plate(sheet, Choice::Steps, (Words::Steps, Text::new("")), Some(Words::StepsDetail), false, 0.0, fonts);
    sheet.spawn(row()).with_children(|row| {
        plate(row, Choice::Found, Text::new("Found the village"), None, true, 1.0, fonts);
        plate(row, Choice::Back, Text::new("Back"), None, false, 0.0, fonts);
    });
}

fn load_sheet(sheet: &mut ChildSpawnerCommands, fonts: &UiFonts) {
    heading(sheet, "Your villages", "", fonts);
    sheet
        .spawn(Node { flex_direction: FlexDirection::Column, row_gap: v(0.9), ..default() })
        .with_children(|list| {
            for index in 0..ROWS {
                plate(
                    list,
                    Choice::Saved(index),
                    (Words::SavedName(index), Text::new("")),
                    Some(Words::SavedDetail(index)),
                    false,
                    0.0,
                    fonts,
                );
            }
        });
    sheet.spawn(row()).with_children(|row| {
        plate(row, Choice::Newer, Text::new("Newer"), None, false, 0.0, fonts);
        row.spawn((
            Part::Turn,
            Words::PageNumber,
            Text::new(""),
            plain_font(2.0),
            TextColor(INK_SOFT),
            Tint::new(INK_SOFT, Group::Sheet, 0.0),
        ));
        plate(row, Choice::Older, Text::new("Older"), None, false, 0.0, fonts);
        row.spawn(Node { flex_grow: 1.0, ..default() });
        plate(row, Choice::Back, Text::new("Back"), None, false, 0.0, fonts);
    });
}

fn together_sheet(sheet: &mut ChildSpawnerCommands, fonts: &UiFonts) {
    heading(
        sheet,
        "Play together",
        "Everybody in a room starts with a new village, so nobody has a head start. The villages you have are kept. \
         You live on the same land: visit each other, trade, make treaties or war, and talk in the chat.",
        fonts,
    );
    name_field(sheet, fonts);
    plate(sheet, Choice::Again, Text::new("Go back to your last room"), Some(Words::Room), true, 0.0, fonts);
    plate(sheet, Choice::Host, Text::new("Open a new room"), None, true, 0.0, fonts);
    plate(sheet, Choice::Join, Text::new("Join with the copied invite"), None, false, 0.0, fonts);
    sheet
        .spawn(row())
        .with_children(|row| plate(row, Choice::Back, Text::new("Back"), None, false, 0.0, fonts));
}

/// The browser trims the name, drops angle brackets and keeps twenty letters.
pub(crate) fn clean_name(name: &str) -> String {
    let cleaned: String =
        name.chars().filter(|character| !matches!(character, '<' | '>') && !character.is_control()).collect();
    let trimmed: String = cleaned.trim().chars().take(NAME_LIMIT).collect();
    if trimmed.is_empty() { "Traveller".into() } else { trimmed }
}

/// The page has the keyboard, and while a village loads also the pointer: the game behind it sees none of it.
#[allow(clippy::too_many_arguments)]
fn keys(
    opening: Res<Opening>,
    mut title: ResMut<Title>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut motion: ResMut<AccumulatedMouseMotion>,
    mut wheel: ResMut<AccumulatedMouseScroll>,
    mut events: MessageReader<KeyboardInput>,
    mut prefs: ResMut<Prefs>,
    settings: Res<SettingsScreen>,
    achievements: Res<crate::achievements::Achievements>,
    confirm: Res<Confirm>,
) {
    if opening.stage() != Stage::Title {
        events.clear();
        keys.reset_all();
        mouse.reset_all();
        *motion = default();
        *wheel = default();
        return;
    }
    // Settings needs the keyboard, to set keys and to close.
    if settings.is_open() || achievements.is_open() || confirm.is_open() {
        events.clear();
        return;
    }
    if title.typing {
        let mut name = prefs.name.clone();
        let mut done = None;
        for event in events.read().filter(|event| event.state == ButtonState::Pressed) {
            match &event.logical_key {
                Key::Enter | Key::Tab | Key::ArrowDown | Key::ArrowUp | Key::Escape => {
                    done = Some(event.logical_key.clone());
                }
                Key::Backspace => {
                    name.pop();
                }
                _ => {
                    let letters = event.text.as_ref().map(|text| text.chars()).into_iter().flatten();
                    for character in letters {
                        if name.chars().count() < NAME_LIMIT
                            && !character.is_control()
                            && !matches!(character, '<' | '>')
                        {
                            name.push(character);
                        }
                    }
                }
            }
        }
        if name != prefs.name {
            prefs.name = name;
        }
        if let Some(key) = done {
            title.typing = false;
            match key {
                Key::Enter if title.page == Page::New => title.pressed = Some(Choice::Found),
                Key::Enter | Key::Tab | Key::ArrowDown => title.step(1, &opening),
                Key::ArrowUp => title.step(-1, &opening),
                _ => {}
            }
        }
    } else {
        events.clear();
        if keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::Tab) {
            title.step(1, &opening);
        } else if keys.just_pressed(KeyCode::ArrowUp) {
            title.step(-1, &opening);
        } else if keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space]) {
            title.pressed = title.focus.or_else(|| title.list(&opening).first().copied());
        } else if keys.just_pressed(KeyCode::Escape) && title.page != Page::Menu {
            title.pressed = Some(Choice::Back);
        }
    }
    keys.reset_all();
}

fn press(
    opening: Res<Opening>,
    mut title: ResMut<Title>,
    settings: Res<SettingsScreen>,
    achievements: Res<crate::achievements::Achievements>,
    confirm: Res<Confirm>,
    buttons: Query<(&Choice, &Interaction), Changed<Interaction>>,
) {
    if opening.stage() != Stage::Title || settings.is_open() || achievements.is_open() || confirm.is_open() {
        return;
    }
    for (choice, interaction) in &buttons {
        match interaction {
            Interaction::Pressed => title.pressed = Some(*choice),
            Interaction::Hovered if !title.typing => title.focus = Some(*choice),
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn act(
    mut commands: Commands,
    mut opening: ResMut<Opening>,
    mut title: ResMut<Title>,
    mut prefs: ResMut<Prefs>,
    (mut settings, mut achievements): (ResMut<SettingsScreen>, ResMut<crate::achievements::Achievements>),
    clipboard: Option<ResMut<Clipboard>>,
    (mut quality, mut options, graphics, mut transition): (
        ResMut<Quality>,
        ResMut<RendererOptions>,
        Res<Graphics>,
        ResMut<QualityTransition>,
    ),
    mut exit: MessageWriter<AppExit>,
    updates: Option<Res<Updates>>,
) {
    title.updated = updates.is_some_and(|updates| matches!(updates.status, Status::Ready(_)));
    if let Some(notice) = opening.take_notice() {
        title.open(Page::Menu, None);
        title.notice = notice;
        // A save that could not be read may be gone; the others are still there.
        title.focus = title.list(&opening).first().copied();
    }
    if opening.stage() != Stage::Title {
        title.pressed = None;
        return;
    }
    // There is no village to redraw, so a preset chosen here or in Settings counts at once.
    let mut wanted = transition.take_request();
    let pressed = title.pressed.take();
    if let Some(choice) = pressed {
        title.typing = false;
        title.focus = Some(choice);
        title.notice.clear();
    }
    let last = |opening: &Opening| match opening.launch() {
        Some(launch) if launch.saved => Village::Saved(launch.save.clone()),
        _ => Village::New,
    };
    let mut enter = None;
    match pressed {
        None => {}
        Some(Choice::Continue) => enter = Some((last(&opening), StartRoom::None)),
        Some(Choice::New) => title.open(Page::New, Some(Choice::Found)),
        Some(Choice::Load) => {
            title.open(Page::Load, Some(Choice::Saved(0)));
            title.first = 0;
            title.read_page();
        }
        Some(Choice::Together) => {
            title.room = save_library::last_room().map(|save| (save.path.clone(), save.detail()));
            let first = if title.room.is_some() { Choice::Again } else { Choice::Host };
            title.open(Page::Together, Some(first));
            crate::lobby::warm_up();
        }
        Some(Choice::Achievements) => achievements.show(),
        Some(Choice::Settings) => settings.show(),
        Some(Choice::Quit) => {
            exit.write(AppExit::Success);
        }
        Some(Choice::Retry) => opening.retry_pack(),
        Some(Choice::Update) => match crate::menu::restart() {
            Ok(()) => {
                exit.write(AppExit::Success);
            }
            Err(error) => title.notice = format!("Start the game again to update ({error})."),
        },
        Some(Choice::Quality(_)) if graphics.software => {
            title.notice = "Software rendering stays on Low.".into();
        }
        Some(Choice::Quality(preset)) => wanted = Some((preset, true)),
        Some(Choice::Name) => title.typing = true,
        Some(Choice::Steps) => {
            prefs.everything = !prefs.everything;
            prefs.save();
        }
        Some(Choice::Found) => enter = Some((Village::New, StartRoom::None)),
        Some(Choice::Saved(row)) => {
            if let Some((save, _)) = title.saves.get(title.first + row) {
                enter = Some((Village::Saved(save.path.clone()), StartRoom::None));
            }
        }
        Some(Choice::Newer) => {
            title.turn(-1);
            title.focus = Some(if title.first > 0 { Choice::Newer } else { Choice::Older });
        }
        Some(Choice::Older) => {
            title.turn(1);
            title.focus = Some(if title.has(Choice::Older, &opening) { Choice::Older } else { Choice::Newer });
        }
        Some(Choice::Again) => {
            enter = title.room.as_ref().map(|(path, _)| (Village::Saved(path.clone()), StartRoom::None));
        }
        Some(Choice::Host) => enter = Some((Village::New, StartRoom::new_room())),
        Some(Choice::Join) => title.invite = clipboard.map(|mut clipboard| clipboard.fetch_text()),
        Some(Choice::Back) => {
            let from = match title.page {
                Page::New => Choice::New,
                Page::Load => Choice::Load,
                _ => Choice::Together,
            };
            title.open(Page::Menu, Some(from));
        }
    }
    if pressed == Some(Choice::Join) && title.invite.is_none() {
        title.notice = "The clipboard is not available on this computer.".into();
    }
    if let Some(read) = title.invite.as_mut().and_then(ClipboardRead::poll_result) {
        title.invite = None;
        let text = read.unwrap_or_default();
        match crate::together::check_invite(&text, crate::DEFAULT_SEED) {
            Ok(_) => {
                let room = StartRoom::Join(text);
                enter = opening::village_for(&room).map(|village| (village, room));
            }
            // An invite that leads nowhere says why; anything else on the clipboard was not one.
            Err(error) if crate::net::Invite::decode(&text).is_ok() => title.notice = error,
            Err(_) => title.notice = "Copy the invite your friend sent you, then press this again.".into(),
        }
    }
    if let Some((preset, reset)) = wanted {
        if reset {
            options.use_preset();
        }
        *quality = preset;
        crate::graphics::save(preset);
        renderer_options::persist(&mut commands);
    }
    if let Some((village, room)) = enter {
        let name = clean_name(&prefs.name);
        if name != prefs.name {
            prefs.name = name;
        }
        if prefs.is_changed() {
            prefs.save();
        }
        title.tip_age = 0.0;
        title.tip += 1;
        title.progress = 0.0;
        if let Err(error) = opening.enter(village, room) {
            title.notice = error;
        }
    }
}

/// Moves the clocks of the page.
fn advance(
    time: Res<Time<Real>>,
    mut opening: ResMut<Opening>,
    mut title: ResMut<Title>,
    server: Res<AssetServer>,
    paintings: Res<Assets<Painting>>,
    canvas: Single<&MaterialNode<Painting>, With<Canvas>>,
    pictures: Query<&ImageNode, Or<(With<Lettering>, With<Sheet>)>>,
    window: Single<&Window, With<PrimaryWindow>>,
    settings: Res<SettingsScreen>,
) {
    // A long frame (a village being set up) must not skip an animation.
    let dt = time.delta_secs().min(1.0 / 20.0);
    let title = &mut *title;
    if !opening.picture() {
        title.waited += time.delta_secs();
        let ready = paintings.get(canvas.id()).is_some_and(|painting| {
            let pictures = pictures.iter().map(|picture| &picture.image);
            [&painting.cover, &painting.masks].into_iter().chain(pictures).all(|image| server.is_loaded(image))
        });
        // The painting's shader is ready as soon as nothing is being compiled any more.
        if (ready && opening.shaders() == 0 && title.waited > 0.0) || title.waited > 2.5 {
            opening.show_picture();
        }
        return;
    }
    title.age += dt;
    let stage = opening.stage();
    let lifted = opening::lifted(&opening);
    let on_title = stage == Stage::Title;
    approach(&mut title.menu, f32::from(on_title), dt / 0.16);
    let texts = match stage {
        Stage::Loading | Stage::Raising if title.menu <= 0.0 => 1.0,
        // First the words go, then the painting.
        Stage::Revealing => {
            title.loading = title.loading.min(1.0 - smooth(lifted / 0.4));
            title.loading
        }
        _ => 0.0,
    };
    approach(&mut title.loading, texts, dt / 0.25);
    approach(&mut title.sheet, f32::from(on_title && title.page != Page::Menu), dt / 0.24);
    if title.sheet <= 0.0 {
        title.sheet_page = title.page;
    }

    let (progress, _) = opening.progress();
    if on_title {
        title.progress = 0.0;
    } else {
        let ease = 1.0 - (-dt * if stage == Stage::Revealing { 14.0 } else { 5.0 }).exp();
        title.progress += (progress - title.progress).max(0.0) * ease;
        title.tip_age += dt;
        if title.tip_age > TIP_SECONDS {
            title.tip_age = 0.0;
            title.tip += 1;
        }
    }

    let scenery = &mut title.scenery;
    scenery.time += dt;
    scenery.shown = smooth(title.age / 0.7);
    scenery.alpha = 1.0 - smooth((lifted - 0.25) / 0.75);
    let pointer = window
        .cursor_position()
        .filter(|_| !settings.is_open())
        .map_or(Vec2::ZERO, |at| (at / window.size().max(Vec2::ONE) * 2.0 - 1.0).clamp(Vec2::NEG_ONE, Vec2::ONE));
    scenery.pointer += (pointer - scenery.pointer) * (1.0 - (-dt * 3.0).exp());
    let (evening, lights, closer) = if on_title {
        (0.0, 0.3, 0.0)
    } else {
        let done = title.progress;
        (0.15 + 0.85 * done, 0.3 + 0.7 * done, 0.12 + 0.5 * done + 0.5 * lifted)
    };
    let ease = 1.0 - (-dt * 1.8).exp();
    scenery.evening += (evening - scenery.evening) * ease;
    scenery.lights += (lights - scenery.lights) * ease * 1.4;
    scenery.closer += (closer - scenery.closer) * ease;

    let focus = title.focus.filter(|_| on_title && !settings.is_open());
    if let Some(focus) = focus
        && !title.lit.iter().any(|(choice, _)| *choice == focus)
    {
        title.lit.push((focus, 0.0));
    }
    for (choice, amount) in &mut title.lit {
        approach(amount, f32::from(Some(*choice) == focus), dt / 0.13);
    }
    title.lit.retain(|(choice, amount)| *amount > 0.0 || Some(*choice) == focus);
}

fn pack_words(pack: Option<&Pack>) -> String {
    const MEGABYTE: f64 = 1_000_000.0;
    match pack {
        Some(Pack::Downloading { received, total: Some(total) }) => format!(
            "Fetching the game's art: {:.0} of {:.0} MB",
            *received as f64 / MEGABYTE,
            *total as f64 / MEGABYTE
        ),
        Some(Pack::Downloading { received, total: None }) => {
            format!("Fetching the game's art: {:.0} MB", *received as f64 / MEGABYTE)
        }
        Some(Pack::Failed(error)) => format!("The game's art could not be fetched. {error}"),
        _ => String::new(),
    }
}

fn update_words(status: Option<&Status>) -> String {
    match status {
        Some(Status::Downloading { version, percent }) => format!("Fetching Flanders {version}: {percent}%"),
        Some(Status::Ready(version)) => {
            format!("Flanders {version} is here. It is installed when the game starts again.")
        }
        _ => String::new(),
    }
}

fn write(
    opening: Res<Opening>,
    updates: Option<Res<Updates>>,
    title: Res<Title>,
    prefs: Res<Prefs>,
    time: Res<Time<Real>>,
    mut words: Query<(&Words, &mut Text)>,
) {
    let row = |index: usize| title.saves.get(title.first + index);
    let village = match opening.chosen() {
        Some(Village::Saved(path)) => save_library::village_name(path),
        Some(Village::New) => "A new village".into(),
        None => String::new(),
    };
    let tip = title.tips.get(title.tip.checked_rem(title.tips.len()).unwrap_or(0));
    for (slot, mut text) in &mut words {
        let value = match *slot {
            Words::Current => format!("{} · {}", title.current, title.current_detail),
            Words::Name => {
                let caret = title.typing && time.elapsed_secs().fract() < 0.55;
                format!("{}{}", prefs.name, if caret { "|" } else { "" })
            }
            Words::Steps if prefs.everything => "Everything open from the start".into(),
            Words::Steps => "Step by step".into(),
            Words::StepsDetail if prefs.everything => "All buildings, goods and pages, for who knows the game.".into(),
            Words::StepsDetail => "Buildings and goods open as you grow, and a guide shows the way.".into(),
            Words::SavedName(index) => {
                row(index).map_or_else(String::new, |(save, _)| save_library::village_name(&save.path))
            }
            Words::SavedDetail(index) => row(index).and_then(|(_, detail)| detail.clone()).unwrap_or_default(),
            Words::PageNumber => {
                format!("{} of {}", title.first / ROWS + 1, title.saves.len().div_ceil(ROWS).max(1))
            }
            Words::Room => title.room.as_ref().map_or_else(String::new, |(path, detail)| {
                format!("{} · {detail}", save_library::village_name(path))
            }),
            Words::Notice => title.notice.clone(),
            Words::Pack => pack_words(opening.pack()),
            Words::Update => update_words(updates.as_ref().map(|updates| &updates.status)),
            Words::Village => village.clone(),
            Words::Message => match opening.pack() {
                Some(pack @ Pack::Downloading { .. }) => pack_words(Some(pack)),
                _ => opening.progress().1.to_owned(),
            },
            Words::Percent => format!("{:.0}%", title.progress * 100.0),
            Words::TipTitle => tip.map_or_else(String::new, |(title, _)| title.clone()),
            Words::Tip => tip.map_or_else(String::new, |(_, text)| text.clone()),
        };
        if text.0 != value {
            text.0 = value;
        }
    }
}

/// Shows and moves the parts of the page.
#[allow(clippy::type_complexity)]
fn arrange(
    opening: Res<Opening>,
    title: Res<Title>,
    mut root: Single<&mut GlobalZIndex, With<Root>>,
    mut parts: Query<(&Part, &mut Node), (Without<Choice>, Without<Sheet>, Without<Fill>)>,
    mut choices: Query<(&Choice, &mut Node), (Without<Part>, Without<Sheet>, Without<Fill>)>,
    mut entries: Query<(&Choice, &Entry, &mut UiTransform), Without<Sheet>>,
    sheet: Single<(&mut Node, &mut UiTransform), With<Sheet>>,
    mut fill: Single<&mut Node, (With<Fill>, Without<Sheet>)>,
) {
    // Over the whole game while a village loads; under Settings and questions on the title.
    let z = if opening.stage() == Stage::Title { 1 } else { 120 };
    if root.0 != z {
        root.0 = z;
    }
    let display = |on: bool| if on { Display::Flex } else { Display::None };
    for (part, mut node) in &mut parts {
        let wanted = display(match *part {
            Part::Menu => title.menu > 0.0,
            Part::Loading => title.loading > 0.0,
            Part::Sheet(page) => title.sheet_page == page,
            Part::Turn => title.saves.len() > ROWS,
        });
        if node.display != wanted {
            node.display = wanted;
        }
    }
    for (choice, mut node) in &mut choices {
        let wanted = display(title.has(*choice, &opening));
        if node.display != wanted {
            node.display = wanted;
        }
    }
    for (choice, entry, mut transform) in &mut entries {
        let left = (1.0 - title.shown(Group::Menu, entry.0)) * -2.6 + smooth(title.lit(*choice)) * 1.0;
        let wanted = Val2::new(v(left), Val::ZERO);
        if transform.translation != wanted {
            transform.translation = wanted;
        }
    }
    let (mut node, mut transform) = sheet.into_inner();
    let wanted = display(title.sheet > 0.0);
    if node.display != wanted {
        node.display = wanted;
    }
    // Quick at first, then gently to its place.
    let out = (1.0 - title.sheet).powi(3);
    let wanted = Val2::new(Val::Percent(out * 125.0), Val::ZERO);
    if transform.translation != wanted {
        transform.translation = wanted;
        transform.rotation = Rot2::degrees(out * 3.0);
    }
    let wanted = Val::Percent(title.progress * 100.0);
    if fill.width != wanted {
        fill.width = wanted;
    }
}

/// Colours the page; everything on it can fade.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn paint(
    title: Res<Title>,
    quality: Res<Quality>,
    options: Res<RendererOptions>,
    canvas: Single<&MaterialNode<Painting>, With<Canvas>>,
    mut paintings: ResMut<Assets<Painting>>,
    mut lettering: Single<&mut ImageNode, With<Lettering>>,
    mut texts: Query<(&Tint, &mut TextColor, Option<&mut TextShadow>)>,
    mut marks: Query<(&Mark, &mut BackgroundColor), (Without<Plate>, Without<Track>, Without<Fill>, Without<Spark>)>,
    mut plates: Query<(&Plate, &Choice, &mut BackgroundColor, &mut BorderColor), Without<Track>>,
    track: Single<(&mut BackgroundColor, &mut BorderColor), With<Track>>,
    mut fill: Single<&mut BackgroundColor, (With<Fill>, Without<Track>, Without<Plate>)>,
    mut spark: Single<&mut BackgroundColor, (With<Spark>, Without<Track>, Without<Plate>, Without<Fill>)>,
) {
    if let Some(mut painting) = paintings.get_mut(canvas.id()) {
        painting.scenery = title.scenery;
    }
    lettering.color = Color::WHITE.with_alpha(title.shown(Group::Always, 0.0));
    let current = |choice: Choice| match choice {
        Choice::Quality(preset) => preset == *quality && !options.custom(),
        _ => false,
    };
    for (tint, mut colour, shadow) in &mut texts {
        let lit = tint.choice.map_or(0.0, |choice| {
            if current(choice) { 1.0 } else { smooth(title.lit(choice)) * if matches!(choice, Choice::Quality(_)) { 0.5 } else { 1.0 } }
        });
        let shown = title.shown(tint.group, tint.order);
        let mixed = tint.plain.mix(&tint.lit, lit);
        let wanted = mixed.with_alpha(mixed.alpha() * shown);
        if colour.0 != wanted {
            colour.0 = wanted;
        }
        if let Some(mut shadow) = shadow {
            let wanted = shadow.color.with_alpha(0.85 * shown);
            if shadow.color != wanted {
                shadow.color = wanted;
            }
        }
    }
    for (mark, mut colour) in &mut marks {
        let wanted = GOLD.with_alpha(smooth(title.lit(mark.0)) * title.menu);
        if colour.0 != wanted {
            colour.0 = wanted;
        }
    }
    for (plate, choice, mut colour, mut border) in &mut plates {
        let lit = smooth(title.lit(*choice)).max(f32::from(*choice == Choice::Name && title.typing));
        let wanted = if plate.main {
            WINE.mix(&WINE_LIT, lit)
        } else {
            Color::srgba(1.0, 0.96, 0.84, 0.28 + 0.5 * lit)
        };
        if colour.0 != wanted {
            colour.0 = wanted;
        }
        let wanted = BorderColor::all(RULE.mix(&WINE, lit));
        if *border != wanted {
            *border = wanted;
        }
    }
    let shown = title.loading;
    let (mut colour, mut border) = track.into_inner();
    colour.0 = Color::srgba(0.05, 0.03, 0.02, 0.55 * shown);
    *border = BorderColor::all(Color::srgba(0.90, 0.78, 0.52, 0.55 * shown));
    fill.0 = GOLD.mix(&AMBER, 0.35).with_alpha(shown);
    let pulse = 0.85 + 0.15 * (title.scenery.time * 5.0).sin();
    spark.0 = Color::srgb(1.0, 0.93, 0.70).with_alpha(shown * pulse);
}

/// Behind the loading screen the game's own interface belongs to the game's camera; the page goes once the cover is off.
fn lift(
    mut commands: Commands,
    opening: Res<Opening>,
    game: Query<(Entity, Has<IsDefaultUiCamera>), (With<Camera3d>, With<crate::camera::Orbit>)>,
    page: Query<Entity, Or<(With<Root>, With<TitleCamera>)>>,
) {
    if page.is_empty() {
        return;
    }
    let covered = opening.covers();
    for (camera, default) in &game {
        if covered && !default {
            commands.entity(camera).insert(IsDefaultUiCamera);
        } else if !covered && default {
            commands.entity(camera).remove::<IsDefaultUiCamera>();
        }
    }
    if !covered {
        for entity in &page {
            commands.entity(entity).despawn();
        }
    }
}

/// Goes through the title by itself and photographs it: `--title-script "1 shot a.png; 2 press load; ready shot b.png"`.
/// Each step waits for its moment, in seconds since the painting came into view or `ready` (the village is there) with
/// `ready+2` for later.
#[derive(Resource, Debug, PartialEq)]
pub(crate) struct Script {
    steps: Vec<(When, Deed)>,
    clock: f32,
    ready: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum When {
    After(f32),
    Ready(f32),
}

#[derive(Clone, Debug, PartialEq)]
enum Deed {
    Shot(PathBuf),
    Press(Choice),
    /// Something in the village (`together::Rehearsal`), so that two copies of the game can play with each other.
    Do(String),
    /// Back to the title, as the game's menu does it.
    Leave,
    Quit,
}

impl Script {
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let steps = text
            .split(';')
            .map(str::trim)
            .filter(|step| !step.is_empty())
            .map(|step| {
                let mut words = step.splitn(3, ' ');
                let (when, deed, what) = (words.next()?, words.next()?, words.next());
                let when = match when.strip_prefix("ready") {
                    Some("") => When::Ready(0.0),
                    Some(later) => When::Ready(later.strip_prefix('+')?.parse().ok()?),
                    None => When::After(when.parse().ok()?),
                };
                let deed = match (deed, what) {
                    ("shot", Some(path)) => Deed::Shot(path.into()),
                    ("press", Some(name)) => Deed::Press(Choice::parse(name)?),
                    ("do", Some(what)) => Deed::Do(what.into()),
                    ("leave", None) => Deed::Leave,
                    ("quit", None) => Deed::Quit,
                    _ => return None,
                };
                Some((when, deed))
            })
            .collect::<Option<Vec<_>>>()
            .ok_or("--title-script takes steps such as \"1 shot a.png; 2 press load; ready+1 quit\"")?;
        Ok(Self { steps, clock: 0.0, ready: 0.0 })
    }
}

fn follow_script(
    mut commands: Commands,
    mut script: ResMut<Script>,
    opening: Res<Opening>,
    mut title: ResMut<Title>,
    time: Res<Time<Real>>,
    session: Option<NonSend<crate::session::Session>>,
    mut exit: MessageWriter<AppExit>,
) {
    if opening.picture() {
        script.clock += time.delta_secs();
        if time.delta_secs() > 0.034 {
            info!("A frame of {:.0} ms at {:.2} s", time.delta_secs() * 1000.0, script.clock);
        }
    }
    if !opening.covers() {
        script.ready += time.delta_secs();
    }
    let Some((when, _)) = script.steps.first() else { return };
    let due = match *when {
        When::After(seconds) => script.clock >= seconds,
        When::Ready(later) => !opening.covers() && script.ready >= later,
    };
    if !due {
        return;
    }
    match script.steps.remove(0).1 {
        Deed::Press(choice) => title.pressed = Some(choice),
        Deed::Shot(path) => {
            commands
                .spawn(bevy::render::view::screenshot::Screenshot::primary_window())
                .observe(bevy::render::view::screenshot::save_to_disk(path));
        }
        Deed::Do(what) => commands.insert_resource(crate::together::Rehearsal(what)),
        Deed::Leave => {
            let village = session.and_then(|session| session.checkpoint_path().map(std::path::Path::to_path_buf));
            crate::opening::return_to_title(village);
            exit.write(AppExit::Success);
        }
        Deed::Quit => {
            exit.write(AppExit::Success);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_saves(count: u64) -> Title {
        let save = |index: u64| {
            let path = format!("villages/Village {index}/village.snapshot").into();
            let played = std::time::SystemTime::UNIX_EPOCH;
            (SavedVillage { path, played }, Some(String::new()))
        };
        Title { saves: (0..count).map(save).collect(), ..default() }
    }

    fn opened(saved: bool) -> Opening {
        Opening::for_tests(saved)
    }

    #[test]
    fn the_list_of_villages_turns_by_whole_pages() {
        let mut title = with_saves(12);
        title.turn(-1);
        assert_eq!(title.first, 0);
        title.turn(2);
        assert_eq!(title.first, 10);
        title.turn(1);
        assert_eq!(title.first, 10);
        title.saves.clear();
        title.turn(1);
        assert_eq!(title.first, 0);
    }

    #[test]
    fn the_menu_offers_only_what_there_is() {
        let first_time = with_saves(0).list(&opened(false));
        assert_eq!(first_time[0], Choice::New);
        assert!(!first_time.contains(&Choice::Load) && !first_time.contains(&Choice::Continue));
        let one = with_saves(1).list(&opened(true));
        assert_eq!(one[0], Choice::Continue);
        assert!(!one.contains(&Choice::Load));
        assert!(with_saves(2).list(&opened(true)).contains(&Choice::Load));
    }

    #[test]
    fn the_arrow_keys_go_round_the_list() {
        let (mut title, opening) = (with_saves(3), opened(true));
        title.step(1, &opening);
        assert_eq!(title.focus, Some(Choice::Continue));
        title.step(-1, &opening);
        assert_eq!(title.focus, Some(Choice::Quit));
        title.step(1, &opening);
        assert_eq!(title.focus, Some(Choice::Continue));
        title.open(Page::Load, None);
        title.step(-1, &opening);
        assert_eq!(title.focus, Some(Choice::Back));
        title.step(-1, &opening);
        assert_eq!(title.focus, Some(Choice::Saved(2)));
    }

    #[test]
    fn names_are_cleaned_as_in_the_browser() {
        assert_eq!(clean_name("  Ada  "), "Ada");
        assert_eq!(clean_name("<b>Bold</b>"), "bBold/b");
        assert_eq!(clean_name("   "), "Traveller");
        assert_eq!(clean_name("abcdefghijklmnopqrstuvwxyz"), "abcdefghijklmnopqrst");
    }

    /// Bevy checks only when a system first runs that its queries do not overlap.
    #[test]
    fn no_system_asks_for_the_same_thing_twice() {
        fn check<M>(system: impl IntoSystem<(), (), M>) {
            IntoSystem::into_system(system).initialize(&mut World::new());
        }
        check(read_saves);
        check(layout);
        check(keys);
        check(press);
        check(act);
        check(advance);
        check(write);
        check(arrange);
        check(paint);
        check(lift);
        check(follow_script);
    }

    #[test]
    fn a_script_is_read_step_by_step() {
        let script = Script::parse("1.5 shot C:/a b.png; 2 press saved1; ready+2 quit").unwrap();
        assert_eq!(
            script.steps,
            [
                (When::After(1.5), Deed::Shot("C:/a b.png".into())),
                (When::After(2.0), Deed::Press(Choice::Saved(1))),
                (When::Ready(2.0), Deed::Quit),
            ]
        );
        assert!(Script::parse("soon quit").is_err());
        assert!(Script::parse("1 press nothing").is_err());
    }
}
