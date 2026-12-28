#![allow(deprecated)] // Bevy 0.20 still provides Interaction for pointer input without a picking backend.

use std::sync::LazyLock;

use bevy::{
    input::{ButtonState, keyboard::KeyboardInput},
    prelude::*,
    ui::{FocusPolicy, UiSystems},
};
use serde::Deserialize;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::{
    camera::Benchmark,
    terms::{said, said_of},
    ui_fonts::UiFonts,
};

const PAGE_SIZE: usize = 5;

const PAPER: Color = Color::srgb_u8(239, 228, 200);
const PAPER_2: Color = Color::srgb_u8(228, 213, 176);
const EDGE: Color = Color::srgb_u8(163, 136, 92);
const INK: Color = Color::srgb_u8(56, 40, 26);
const SOFT_INK: Color = Color::srgb_u8(104, 82, 57);
const WINE: Color = Color::srgb_u8(138, 32, 26);

#[derive(Deserialize)]
pub(crate) struct Entry {
    pub(crate) term: String,
    pub(crate) meaning: String,
    #[serde(default)]
    aliases: String,
}

/// The dictionary, shared with the browser.
pub(crate) static ENTRIES: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    let mut entries: Vec<Entry> = serde_json::from_str(include_str!("../texts/realm-glossary.json"))
        .expect("the shared glossary is valid");
    for entry in &mut entries {
        entry.meaning = entry.meaning.replace('’', "'");
    }
    entries
});

/// A lesson of "Your first five days" (realm-lessons.json).
#[derive(Deserialize)]
struct Lesson {
    day: u32,
    title: String,
    #[serde(rename = "where")]
    place: String,
    text: String,
}

/// The lessons in the order of their days.
fn lessons_text() -> Vec<String> {
    let lessons: std::collections::BTreeMap<String, Lesson> =
        serde_json::from_str(include_str!("../texts/realm-lessons.json"))
            .expect("the shared lessons are valid");
    let mut lessons: Vec<Lesson> = lessons.into_values().collect();
    lessons.sort_by_key(|lesson| lesson.day);
    let text = |lesson: &Lesson| {
        format!("Day {} · {} · {}\n{}", lesson.day, lesson.title, lesson.place, lesson.text.replace('’', "'"))
    };
    lessons.iter().map(text).collect()
}

struct IndexedEntry {
    /// Its number in the dictionary.
    entry: usize,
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
    /// Opens the dictionary at one of its words.
    pub(crate) fn look_up(&mut self, entry: usize) {
        self.open = true;
        self.query = ENTRIES[entry].term.clone();
        self.page = 0;
    }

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
        app.insert_resource(HelpState { entries: indexed(), ..default() })
        .add_systems(Startup, spawn_help)
        .add_systems(
            PreUpdate,
            input
                .in_set(HelpInput)
                .after(crate::key_bindings::BindingsInput)
                .after(UiSystems::Focus),
        )
        .add_systems(Update, (turn, refresh).chain());
    }
}

#[derive(Component)]
pub(crate) struct HelpButton;
#[derive(Component)]
struct HelpPanel;
#[derive(Component)]
struct QueryLabel;
#[derive(Component)]
struct ResultsLabel;
#[derive(Component)]
struct PageLabel;
#[derive(Component)]
enum HelpPress {
    Close,
    /// All the words again, with the lessons.
    All,
    Before,
    After,
}
/// "Your first five days", shown while nothing is searched.
#[derive(Component)]
struct LessonsLabel;

/// The question mark that opens the help, in the place that `node` gives it.
pub(crate) fn button(node: Node) -> impl Bundle {
    (
        Interaction::None,
        FocusPolicy::Block,
        HelpButton,
        Node {
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..node
        },
        BackgroundColor(Color::srgb_u8(67, 55, 39)),
        BorderColor::all(Color::srgb_u8(107, 85, 54)),
        AccessibleLabel("Open help".into()),
        crate::tooltip::Tip::new("Help and the glossary (F1)"),
        children![(
            Text::new("?"),
            TextFont::from_font_size(17.0),
            TextColor(Color::srgb_u8(238, 224, 193))
        )],
    )
}

fn spawn_help(
    mut commands: Commands,
    benchmark: Option<Res<Benchmark>>,
    session: Option<NonSend<crate::session::Session>>,
    fonts: Res<UiFonts>,
) {
    if benchmark.is_some() {
        return;
    }
    // (a village has it in the bar at the top)
    if !session.is_some_and(|session| session.is_village()) {
        commands.spawn((
            button(Node {
                position_type: PositionType::Absolute,
                right: Val::Px(14.0),
                top: Val::Px(10.0),
                width: Val::Px(34.0),
                height: Val::Px(34.0),
                ..default()
            }),
            ZIndex(3),
        ));
    }
    let display = |size: f32| TextFont::from_font_size(size).with_font(fonts.display.clone());
    let press = |press: HelpPress, words: &str| {
        (
            press,
            Interaction::None,
            FocusPolicy::Block,
            crate::audio::ClickSound,
            BackgroundColor(PAPER_2),
            BorderColor::all(EDGE),
            Node {
                padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..default()
            },
            children![(Text::new(words), TextFont::from_font_size(14.0), TextColor(INK))],
        )
    };
    let line = |gap: f32| Node { column_gap: Val::Px(gap), align_items: AlignItems::Center, ..default() };
    commands
        .spawn((
            HelpPanel,
            Interaction::None,
            FocusPolicy::Block,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(14.0),
                top: Val::Px(14.0),
                width: Val::Px(560.0),
                max_width: Val::Percent(94.0),
                padding: UiRect::axes(Val::Px(20.0), Val::Px(16.0)),
                row_gap: Val::Px(11.0),
                flex_direction: FlexDirection::Column,
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(4.0)),
                display: Display::None,
                ..default()
            },
            BorderColor::all(EDGE),
            BackgroundColor(PAPER),
            ZIndex(4),
        ))
        .with_children(|panel| {
            panel.spawn(line(8.0)).with_children(|row| {
                row.spawn((
                    Text::new("Dictionary"),
                    display(26.0),
                    TextColor(WINE),
                    Node { flex_grow: 1.0, ..default() },
                ));
                row.spawn(press(HelpPress::All, "All words"));
                row.spawn(press(HelpPress::Close, "Close"));
            });
            panel.spawn((
                QueryLabel,
                Text::new(""),
                TextFont::from_font_size(16.0),
                TextColor(INK),
                BackgroundColor(Color::srgb_u8(248, 240, 219)),
                BorderColor::all(EDGE),
                Node {
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(7.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    ..default()
                },
            ));
            panel.spawn((
                ResultsLabel,
                Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(10.0), ..default() },
            ));
            panel.spawn(line(8.0)).with_children(|row| {
                row.spawn(press(HelpPress::Before, "Previous"));
                row.spawn(press(HelpPress::After, "Next"));
                row.spawn((PageLabel, Text::new(""), TextFont::from_font_size(13.0), TextColor(SOFT_INK)));
            });
            panel
                .spawn((
                    LessonsLabel,
                    Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(7.0), ..default() },
                ))
                .with_children(|lessons| {
                    lessons.spawn((Text::new("Your first five days"), display(18.0), TextColor(INK)));
                    for lesson in lessons_text() {
                        lessons.spawn(said(lesson, TextFont::from_font_size(13.5), INK));
                    }
                });
        });
}

/// The buttons of the panel.
fn turn(presses: Query<(&HelpPress, &Interaction), Changed<Interaction>>, mut help: ResMut<HelpState>) {
    for (press, _) in presses.iter().filter(|(_, interaction)| **interaction == Interaction::Pressed) {
        match press {
            HelpPress::Close => help.open = false,
            HelpPress::All => {
                help.query.clear();
                help.page = 0;
            }
            HelpPress::Before => help.page = help.page.saturating_sub(1),
            HelpPress::After => help.page += 1,
        }
    }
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

#[allow(clippy::type_complexity)]
fn refresh(
    mut commands: Commands,
    mut help: ResMut<HelpState>,
    fonts: Res<UiFonts>,
    panel: Option<Single<&mut Node, With<HelpPanel>>>,
    query: Option<Single<(&mut Text, &mut TextColor), (With<QueryLabel>, Without<PageLabel>)>>,
    results: Option<Single<Entity, With<ResultsLabel>>>,
    page: Option<Single<&mut Text, (With<PageLabel>, Without<QueryLabel>)>>,
    lessons: Option<Single<&mut Node, (With<LessonsLabel>, Without<HelpPanel>)>>,
) {
    let (Some(mut panel), Some(query), Some(results), Some(mut page), Some(mut lessons)) =
        (panel, query, results, page, lessons)
    else {
        return;
    };
    if !help.is_changed() {
        return;
    }
    panel.display = if help.open { Display::Flex } else { Display::None };
    if !help.open {
        return;
    }
    let searching = !help.query.is_empty();
    lessons.display = if searching { Display::None } else { Display::Flex };
    let (mut words, mut ink) = query.into_inner();
    (words.0, ink.0) = if searching {
        (help.query.clone(), INK)
    } else {
        ("Type to search: homage, scutage, crenellate…".into(), SOFT_INK)
    };
    // with the lessons on show, fewer words fit
    let size = if searching { PAGE_SIZE } else { 2 };
    let matches = search(&help.entries, &help.query);
    let pages = matches.len().div_ceil(size).max(1);
    let current = help.page.min(pages - 1);
    commands.entity(*results).despawn_children().with_children(|list| {
        if matches.is_empty() {
            list.spawn((Text::new("No such word."), TextFont::from_font_size(15.0), TextColor(SOFT_INK)));
        }
        for &number in matches.iter().skip(current * size).take(size) {
            let entry = &ENTRIES[number];
            list.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|item| {
                item.spawn((
                    Text::new(&entry.term),
                    TextFont::from_font_size(18.0).with_font(fonts.roman.clone()),
                    TextColor(WINE),
                ));
                item.spawn(said_of(&entry.meaning, Some(number), TextFont::from_font_size(15.0), INK));
            });
        }
    });
    page.0 = format!("Page {} of {pages}", current + 1);
    if current != help.page {
        help.bypass_change_detection().page = current;
    }
}

fn indexed() -> Vec<IndexedEntry> {
    let index = |(number, entry): (usize, &Entry)| IndexedEntry {
        entry: number,
        term: fold(&entry.term),
        content: fold(&format!("{} {} {}", entry.term, entry.aliases, entry.meaning)),
    };
    ENTRIES.iter().enumerate().map(index).collect()
}

fn fold(text: &str) -> String {
    text.nfd()
        .filter(|ch| !is_combining_mark(*ch))
        .flat_map(char::to_lowercase)
        .collect()
}

/// The numbers of the words that fit: the word itself first, and then those with it in their name.
fn search(entries: &[IndexedEntry], query: &str) -> Vec<usize> {
    let query = fold(query);
    let words: Vec<_> = query
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let mut matched: Vec<_> = entries
        .iter()
        .filter(|entry| words.iter().all(|word| entry.content.contains(word)))
        .collect();
    matched.sort_by_key(|entry| (entry.term != query, !words.iter().all(|word| entry.term.contains(word))));
    matched.into_iter().map(|indexed| indexed.entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_that_is_looked_up_comes_first() {
        let entries = indexed();
        for (number, entry) in ENTRIES.iter().enumerate() {
            assert_eq!(search(&entries, &entry.term).first(), Some(&number), "{}", entry.term);
        }
        assert_eq!(search(&entries, "").len(), ENTRIES.len());
    }
}
