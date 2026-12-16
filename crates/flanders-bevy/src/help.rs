#![allow(deprecated)] // Bevy 0.20 still provides Interaction for pointer input without a picking backend.

use bevy::{
    input::{ButtonState, keyboard::KeyboardInput},
    prelude::*,
    ui::{FocusPolicy, UiSystems},
};
use serde::Deserialize;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::camera::Benchmark;

const PAGE_SIZE: usize = 4;

#[derive(Deserialize)]
struct Entry {
    term: String,
    meaning: String,
    #[serde(default)]
    aliases: String,
}

/// A lesson of "Your first five days" (realm-lessons.json).
#[derive(Deserialize)]
struct Lesson {
    day: u32,
    title: String,
    #[serde(rename = "where")]
    place: String,
    text: String,
}

/// The lessons in the order of their days, as one text.
fn lessons_text() -> String {
    let lessons: std::collections::BTreeMap<String, Lesson> =
        serde_json::from_str(include_str!("../../../web/src/realm-lessons.json"))
            .expect("the shared lessons are valid");
    let mut lessons: Vec<Lesson> = lessons.into_values().collect();
    lessons.sort_by_key(|lesson| lesson.day);
    lessons
        .iter()
        .enumerate()
        .map(|(i, lesson)| {
            format!(
                "{}. {} · {}\n{}",
                i + 1,
                lesson.title,
                lesson.place,
                lesson.text.replace('’', "'")
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

struct IndexedEntry {
    entry: Entry,
    term: String,
    content: String,
}

#[derive(Resource, Default)]
pub(crate) struct HelpState {
    open: bool,
    over_button: bool,
    query: String,
    page: usize,
    entries: Vec<IndexedEntry>,
}

impl HelpState {
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn captures_input(&self) -> bool {
        self.open || self.over_button
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct HelpInput;

pub struct HelpPlugin;

impl Plugin for HelpPlugin {
    fn build(&self, app: &mut App) {
        let entries = serde_json::from_str::<Vec<Entry>>(include_str!(
            "../../../web/src/realm-glossary.json"
        ))
        .expect("the shared glossary is valid")
        .into_iter()
        .map(|entry| IndexedEntry {
            term: fold(&entry.term),
            content: fold(&format!(
                "{} {} {}",
                entry.term, entry.aliases, entry.meaning
            )),
            entry,
        })
        .collect();
        app.insert_resource(HelpState {
            entries,
            ..default()
        })
        .add_systems(Startup, spawn_help)
        .add_systems(
            PreUpdate,
            input
                .in_set(HelpInput)
                .after(crate::key_bindings::BindingsInput)
                .after(UiSystems::Focus),
        )
        .add_systems(Update, refresh);
    }
}

#[derive(Component)]
struct HelpButton;
#[derive(Component)]
struct HelpPanel;
#[derive(Component)]
struct QueryLabel;
#[derive(Component)]
struct ResultsLabel;
#[derive(Component)]
struct PageLabel;
/// "Your first five days", shown while nothing is searched.
#[derive(Component)]
struct LessonsLabel;

fn spawn_help(
    mut commands: Commands,
    benchmark: Option<Res<Benchmark>>,
    session: Option<NonSend<crate::session::Session>>,
) {
    if benchmark.is_some() {
        return;
    }
    let ink = Color::srgb_u8(238, 224, 193);
    let panel_color = Color::srgb_u8(46, 37, 26);
    commands.spawn((
        Interaction::None,
        FocusPolicy::Block,
        HelpButton,
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(14.0),
            top: Val::Px(if session.is_some_and(|session| session.is_village()) {
                52.0
            } else {
                10.0
            }),
            width: Val::Px(34.0),
            height: Val::Px(34.0),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(panel_color),
        BorderColor::all(Color::srgb_u8(107, 85, 54)),
        ZIndex(3),
        AccessibleLabel("Open help".into()),
        children![(
            Text::new("?"),
            TextFont::from_font_size(20.0),
            TextColor(ink)
        )],
    ));
    commands.spawn((
        HelpPanel,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(18.0),
            right: Val::Px(72.0),
            top: Val::Px(16.0),
            max_width: Val::Px(680.0),
            padding: UiRect::all(Val::Px(22.0)),
            row_gap: Val::Px(14.0),
            flex_direction: FlexDirection::Column,
            display: Display::None,
            ..default()
        },
        BackgroundColor(panel_color),
        ZIndex(4),
        children![
            (
                Text::new("Help"),
                TextFont::from_font_size(27.0),
                TextColor(ink)
            ),
            (
                LessonsLabel,
                Text::new(format!("Your first five days\n\n{}", lessons_text())),
                TextFont::from_font_size(15.0),
                TextColor(ink),
            ),
            (
                Text::new("Medieval glossary"),
                TextFont::from_font_size(20.0),
                TextColor(ink)
            ),
            (
                QueryLabel,
                Text::new(""),
                TextFont::from_font_size(20.0),
                TextColor(ink),
                BackgroundColor(Color::srgb_u8(66, 53, 38)),
                Node {
                    padding: UiRect::all(Val::Px(9.0)),
                    ..default()
                }
            ),
            (
                ResultsLabel,
                Text::new(""),
                TextFont::from_font_size(18.0),
                TextColor(ink)
            ),
            (
                PageLabel,
                Text::new(""),
                TextFont::from_font_size(15.0),
                TextColor(ink)
            ),
        ],
    ));
}

fn input(
    keys: Res<crate::key_bindings::StrategyKeys>,
    mut messages: MessageReader<KeyboardInput>,
    button: Option<Single<Ref<Interaction>, With<HelpButton>>>,
    mut help: ResMut<HelpState>,
) {
    let Some(button) = button else { return };
    let pointer_over = **button != Interaction::None;
    if help.over_button != pointer_over {
        help.over_button = pointer_over;
    }
    if keys.just_pressed(KeyCode::F1)
        || (button.is_changed() && **button == Interaction::Pressed)
        || (help.open && keys.just_pressed(KeyCode::Escape))
    {
        help.open = !help.open;
        messages.clear();
        return;
    }
    if !help.open {
        messages.clear();
        return;
    }
    for event in messages
        .read()
        .filter(|event| event.state == ButtonState::Pressed)
    {
        match event.key_code {
            KeyCode::Backspace => {
                help.query.pop();
                help.page = 0;
            }
            KeyCode::ArrowUp | KeyCode::PageUp => help.page = help.page.saturating_sub(1),
            KeyCode::ArrowDown | KeyCode::PageDown => help.page += 1,
            _ => {
                if let Some(text) = &event.text {
                    let left = 100usize.saturating_sub(help.query.chars().count());
                    help.query
                        .extend(text.chars().filter(|ch| !ch.is_control()).take(left));
                    help.page = 0;
                }
            }
        }
    }
}

fn refresh(
    mut help: ResMut<HelpState>,
    panel: Option<Single<&mut Node, With<HelpPanel>>>,
    query: Option<Single<&mut Text, (With<QueryLabel>, Without<ResultsLabel>, Without<PageLabel>)>>,
    results: Option<
        Single<&mut Text, (With<ResultsLabel>, Without<QueryLabel>, Without<PageLabel>)>,
    >,
    page: Option<Single<&mut Text, (With<PageLabel>, Without<QueryLabel>, Without<ResultsLabel>)>>,
    lessons: Option<Single<&mut Node, (With<LessonsLabel>, Without<HelpPanel>)>>,
) {
    let (Some(mut panel), Some(mut query), Some(mut results), Some(mut page)) =
        (panel, query, results, page)
    else {
        return;
    };
    if !help.is_changed() {
        return;
    }
    panel.display = if help.open {
        Display::Flex
    } else {
        Display::None
    };
    if !help.open {
        return;
    }
    if let Some(mut lessons) = lessons {
        lessons.display = if help.query.is_empty() {
            Display::Flex
        } else {
            Display::None
        };
    }
    query.0 = if help.query.is_empty() {
        "Type to search medieval terms: homage, scutage, crenellate…".into()
    } else {
        help.query.clone()
    };
    // with the lessons on show, fewer terms fit
    let size = if help.query.is_empty() { 2 } else { PAGE_SIZE };
    let matches = search(&help.entries, &help.query);
    let pages = matches.len().div_ceil(size).max(1);
    let current = help.page.min(pages - 1);
    results.0 = if matches.is_empty() {
        "No matching terms".into()
    } else {
        matches
            .iter()
            .skip(current * size)
            .take(size)
            .map(|entry| format!("{}\n{}", entry.term, entry.meaning.replace('’', "'")))
            .collect::<Vec<_>>()
            .join("\n\n")
    };
    page.0 = format!(
        "Page {} of {pages} | Up/Down to browse | Esc to close",
        current + 1
    );
    if current != help.page {
        help.bypass_change_detection().page = current;
    }
}

fn fold(text: &str) -> String {
    text.nfd()
        .filter(|ch| !is_combining_mark(*ch))
        .flat_map(char::to_lowercase)
        .collect()
}

fn search<'a>(entries: &'a [IndexedEntry], query: &str) -> Vec<&'a Entry> {
    let query = fold(query);
    let words: Vec<_> = query
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let mut matched: Vec<_> = entries
        .iter()
        .filter(|entry| words.iter().all(|word| entry.content.contains(word)))
        .collect();
    matched.sort_by_key(|entry| !words.iter().all(|word| entry.term.contains(word)));
    matched.into_iter().map(|indexed| &indexed.entry).collect()
}
