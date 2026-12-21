//! The start screen, as the browser's `#intro` sheet: the title, your name (it stands over
//! your town hall), Single player or Play together, Settings and controls, and the version.
//! The browser's World list has no native counterpart: a native game is the village in its
//! save file, a new one is founded from the game menu and friends join by invitation.
//!
//! Also the title over the town hall, as the browser's `.lbl.hall`: your name and how grand
//! the hall has grown, shown once the camera has drawn back a little.
#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.

use bevy::{
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
    },
    prelude::*,
    ui::FocusPolicy,
};

use crate::{
    camera::Orbit, scene::WorldScene, session::Session, settings::Prefs, ui_fonts::UiFonts,
};

const PAPER: Color = Color::srgb_u8(239, 228, 200);
const PAPER_2: Color = Color::srgb_u8(228, 213, 176);
const PAPER_HOVER: Color = Color::srgb_u8(246, 237, 214);
const FIELD: Color = Color::srgb_u8(248, 240, 216);
const EDGE: Color = Color::srgb_u8(205, 185, 141);
const INK: Color = Color::srgb_u8(56, 40, 26);
const INK_SOFT: Color = Color::srgb_u8(110, 90, 67);
const GOLD: Color = Color::srgb_u8(217, 181, 106);
const GOLD_HOVER: Color = Color::srgb_u8(236, 200, 122);
const GOLD_EDGE: Color = Color::srgb_u8(109, 77, 24);
const NAME_LIMIT: usize = 20;

/// Whether the start screen opens with the game (a game started to play, not a capture).
#[derive(Resource, Default)]
pub(crate) struct ShowIntro(pub bool);

#[derive(Resource, Default)]
pub(crate) struct Intro {
    open: bool,
    typing: bool,
}

impl Intro {
    pub(crate) fn show(&mut self) {
        self.open = true;
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }
}

#[derive(Component)]
struct Screen;

#[derive(Component)]
struct NameField;

#[derive(Component)]
struct NameText;

#[derive(Component, Clone, Copy, PartialEq)]
enum Choice {
    Name,
    Single,
    Together,
    Settings,
}

#[derive(Component)]
struct HallLabel;

#[derive(Component)]
struct HallName;

#[derive(Component)]
struct HallTier;

pub(crate) struct IntroPlugin;

impl Plugin for IntroPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Intro>()
            .init_resource::<ShowIntro>()
            .add_systems(Startup, (layout, open_at_start))
            // Before the game's own keys, so typing a name does not steer the camera.
            .add_systems(PreUpdate, typing.in_set(crate::confirm::ModalInput))
            .add_systems(Update, (press, show, hall_label).chain());
    }
}

fn open_at_start(start: Res<ShowIntro>, mut intro: ResMut<Intro>) {
    intro.open = start.0;
}

fn layout(mut commands: Commands, fonts: Res<UiFonts>) {
    commands
        .spawn((
            Screen,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
            // Over the game and its panels, under Settings (45) and the yes/no question.
            GlobalZIndex(44),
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
                    Interaction::None,
                    FocusPolicy::Block,
                    BackgroundColor(PAPER),
                    BorderColor::all(Color::srgba_u8(0, 0, 0, 64)),
                    Node {
                        width: Val::Px(520.0),
                        max_width: Val::Percent(94.0),
                        padding: UiRect::all(Val::Px(24.0)),
                        row_gap: Val::Px(12.0),
                        flex_direction: FlexDirection::Column,
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        ..default()
                    },
                ))
                .with_children(|sheet| {
                    sheet.spawn((
                        Text::new("Flanders"),
                        TextFont::from_font_size(44.0).with_font(fonts.display.clone()),
                        TextColor(INK),
                    ));
                    sheet.spawn((
                        Text::new(
                            "Found a village, raise a castle, defend it — or march on your \
                             neighbours.",
                        ),
                        TextFont::from_font_size(17.0).with_font(fonts.roman.clone()),
                        TextColor(INK_SOFT),
                    ));
                    sheet.spawn((
                        Node {
                            height: Val::Px(1.0),
                            ..default()
                        },
                        BackgroundColor(EDGE),
                    ));
                    sheet.spawn((
                        Text::new("Your name"),
                        TextFont::from_font_size(14.0),
                        TextColor(INK_SOFT),
                        Node {
                            margin: UiRect::bottom(Val::Px(-6.0)),
                            ..default()
                        },
                    ));
                    sheet
                        .spawn((
                            NameField,
                            Choice::Name,
                            Interaction::None,
                            FocusPolicy::Block,
                            BackgroundColor(FIELD),
                            BorderColor::all(EDGE),
                            Node {
                                padding: UiRect::axes(Val::Px(10.0), Val::Px(7.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                border_radius: BorderRadius::all(Val::Px(3.0)),
                                ..default()
                            },
                        ))
                        .with_child((
                            NameText,
                            Text::new(""),
                            TextFont::from_font_size(17.0),
                            TextColor(INK),
                        ));
                    muted(sheet, "Other players see your name over your town hall.");
                    sheet
                        .spawn(Node {
                            column_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|row| {
                            sheet_button(row, Choice::Single, "Single player", true, &fonts);
                            sheet_button(row, Choice::Together, "Play together", false, &fonts);
                        });
                    muted(
                        sheet,
                        "Single player: you and the two computer villages beside yours, which \
                         trade with you and raid you under the same rules as a player. Play \
                         together: invite friends into your world; there is no game server.",
                    );
                    muted(
                        sheet,
                        "Your village is saved on this computer. A new one is founded from \
                         the game menu (Esc).",
                    );
                    sheet
                        .spawn(Node {
                            column_gap: Val::Px(8.0),
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|row| {
                            sheet_button(
                                row,
                                Choice::Settings,
                                "Settings and controls",
                                false,
                                &fonts,
                            );
                        });
                    sheet.spawn((
                        Text::new(format!("Version {}", crate::update::version())),
                        TextFont::from_font_size(12.0),
                        TextColor(INK_SOFT),
                    ));
                });
        });
    // The title over the town hall: under every panel, as the browser's labels.
    commands
        .spawn((
            HallLabel,
            GlobalZIndex(-1),
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|label| {
            label.spawn((
                HallName,
                Text::new(""),
                TextFont::from_font_size(14.0).with_font(fonts.roman.clone()),
                TextColor(Color::WHITE),
                TextShadow {
                    offset: Vec2::new(0.0, 1.5),
                    color: Color::srgba(0.0, 0.0, 0.0, 0.85),
                },
            ));
            label.spawn((
                HallTier,
                Text::new(""),
                TextFont::from_font_size(11.0),
                TextColor(Color::WHITE),
                TextShadow {
                    offset: Vec2::new(0.0, 1.0),
                    color: Color::srgba(0.0, 0.0, 0.0, 0.85),
                },
            ));
        });
}

fn muted(parent: &mut ChildSpawnerCommands, text: &str) {
    parent.spawn((
        Text::new(text),
        TextFont::from_font_size(13.5),
        TextColor(INK_SOFT),
    ));
}

fn sheet_button(
    parent: &mut ChildSpawnerCommands,
    choice: Choice,
    label: &str,
    primary: bool,
    fonts: &UiFonts,
) {
    parent
        .spawn((
            choice,
            Interaction::None,
            FocusPolicy::Block,
            crate::audio::ClickSound,
            BackgroundColor(if primary { GOLD } else { PAPER_2 }),
            BorderColor::all(if primary { GOLD_EDGE } else { INK }),
            Node {
                flex_grow: 1.0,
                flex_basis: Val::ZERO,
                justify_content: JustifyContent::Center,
                padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..default()
            },
        ))
        .with_child((
            Text::new(label),
            TextFont::from_font_size(17.0).with_font(fonts.roman.clone()),
            TextColor(if primary {
                Color::srgb_u8(29, 21, 13)
            } else {
                INK
            }),
        ));
}

/// The browser trims the name, drops angle brackets and keeps twenty letters.
fn clean_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|character| !matches!(character, '<' | '>') && !character.is_control())
        .collect();
    let trimmed: String = cleaned.trim().chars().take(NAME_LIMIT).collect();
    if trimmed.is_empty() {
        "Traveller".into()
    } else {
        trimmed
    }
}

fn typing(
    mut intro: ResMut<Intro>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut events: MessageReader<KeyboardInput>,
    mut prefs: ResMut<Prefs>,
    settings: Res<crate::settings::SettingsScreen>,
) {
    // Settings opened from the start screen needs the keyboard, to set keys and to close.
    if !intro.open || settings.is_open() {
        events.clear();
        return;
    }
    let mut start = false;
    if intro.typing {
        let mut name = prefs.name.clone();
        for event in events
            .read()
            .filter(|event| event.state == ButtonState::Pressed)
        {
            match &event.logical_key {
                Key::Enter => start = true,
                Key::Escape => intro.typing = false,
                Key::Backspace => {
                    name.pop();
                }
                _ => {
                    if let Some(text) = &event.text {
                        for character in text.chars() {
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
        }
        if name != prefs.name {
            prefs.name = name;
        }
    } else {
        events.clear();
        start = keys.just_pressed(KeyCode::Enter);
    }
    if start {
        let name = clean_name(&prefs.name);
        if name != prefs.name {
            prefs.name = name;
        }
        intro.open = false;
        intro.typing = false;
    }
    // The start screen has the keyboard: the game behind it sees none of it.
    keys.reset_all();
}

#[allow(clippy::type_complexity)]
fn press(
    mut intro: ResMut<Intro>,
    mut prefs: ResMut<Prefs>,
    mut buttons: Query<(&Choice, &Interaction, &mut BackgroundColor), Changed<Interaction>>,
    mut settings: ResMut<crate::settings::SettingsScreen>,
    mut together: ResMut<crate::together::Together>,
) {
    for (choice, interaction, mut background) in &mut buttons {
        let hover = *interaction != Interaction::None;
        background.0 = match (choice, hover) {
            (Choice::Name, _) => FIELD,
            (Choice::Single, false) => GOLD,
            (Choice::Single, true) => GOLD_HOVER,
            (_, false) => PAPER_2,
            (_, true) => PAPER_HOVER,
        };
        if *interaction != Interaction::Pressed {
            continue;
        }
        if *choice == Choice::Name {
            intro.typing = true;
            continue;
        }
        intro.typing = false;
        let name = clean_name(&prefs.name);
        if name != prefs.name {
            prefs.name = name;
        }
        match choice {
            Choice::Single => intro.open = false,
            Choice::Together => {
                intro.open = false;
                together.show();
            }
            Choice::Settings => settings.show(),
            Choice::Name => {}
        }
    }
}

fn show(
    intro: Res<Intro>,
    prefs: Res<Prefs>,
    time: Res<Time<Real>>,
    mut screen: Single<&mut Node, (With<Screen>, Without<NameField>)>,
    mut field: Single<&mut BorderColor, With<NameField>>,
    mut name: Single<&mut Text, With<NameText>>,
) {
    let display = if intro.open {
        Display::Flex
    } else {
        Display::None
    };
    if screen.display != display {
        screen.display = display;
    }
    if !intro.open {
        return;
    }
    // A blinking bar while the name is being typed, a gold edge round the field.
    let caret = intro.typing && time.elapsed_secs().fract() < 0.55;
    let text = format!("{}{}", prefs.name, if caret { "|" } else { "" });
    if name.0 != text {
        name.0 = text;
    }
    let edge = BorderColor::all(if intro.typing { GOLD_EDGE } else { EDGE });
    if **field != edge {
        **field = edge;
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn hall_label(
    session: Option<NonSend<Session>>,
    prefs: Res<Prefs>,
    scene: Res<WorldScene>,
    ui_scale: Res<UiScale>,
    orbit: Single<&Orbit>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    label: Single<(Entity, &mut Node, &mut Visibility, &ComputedNode), With<HallLabel>>,
    mut name: Single<&mut Text, (With<HallName>, Without<HallTier>)>,
    mut tier: Single<&mut Text, (With<HallTier>, Without<HallName>)>,
    (mut commands, atlas, mut icon): (
        Commands,
        Option<Res<crate::construction::ledger::IconAtlas>>,
        Local<bool>,
    ),
) {
    let (entity, mut node, mut visibility, computed) = label.into_inner();
    // The town hall's own icon heads the label (the atlas is made with the ledger).
    if !*icon && let Some(atlas) = atlas {
        *icon = true;
        let badge = commands
            .spawn(crate::construction::icon_node(&atlas.0, 15, 22.0))
            .id();
        commands.entity(entity).insert_children(0, &[badge]);
    }
    let hall = session
        .as_ref()
        .filter(|session| session.is_village())
        .and_then(|session| {
            session
                .world()
                .buildings_flat()
                .chunks_exact(10)
                .find(|building| building[0] as u8 == 15)
                .map(|building| (Vec2::new(building[2], building[3]), building[1] as u8))
        });
    let (camera, transform) = camera.into_inner();
    let placed = hall
        .filter(|_| orbit.distance() > 28.0)
        .and_then(|(at, level)| {
            let ground = scene.ground();
            let local = at - ground.origin();
            let y = ground.height(local).unwrap_or(0.0) + 7.0 + f32::from(level) * 3.5;
            camera
                .world_to_viewport(transform, Vec3::new(local.x, y, local.y))
                .ok()
                .map(|screen| (screen / ui_scale.0, level))
        });
    let Some((screen, level)) = placed else {
        if *visibility != Visibility::Hidden {
            *visibility = Visibility::Hidden;
        }
        return;
    };
    if *visibility != Visibility::Inherited {
        *visibility = Visibility::Inherited;
    }
    let words = clean_name(&prefs.name);
    if name.0 != words {
        name.0 = words;
    }
    let grade = crate::village_report::tier_name(15, level).to_uppercase();
    if tier.0 != grade {
        tier.0 = grade;
    }
    // Centred over the hall, standing on the point (its size is known from the last frame).
    let size = computed.size() * computed.inverse_scale_factor();
    let left = Val::Px(screen.x - size.x * 0.5);
    let top = Val::Px(screen.y - size.y);
    if node.left != left {
        node.left = left;
    }
    if node.top != top {
        node.top = top;
    }
}

#[cfg(test)]
mod tests {
    use super::clean_name;

    #[test]
    fn names_are_cleaned_as_in_the_browser() {
        assert_eq!(clean_name("  Ada  "), "Ada");
        assert_eq!(clean_name("<b>Bold</b>"), "bBold/b");
        assert_eq!(clean_name("   "), "Traveller");
        assert_eq!(
            clean_name("abcdefghijklmnopqrstuvwxyz"),
            "abcdefghijklmnopqrst"
        );
    }
}
