//! The game in Dutch.
//!
//! The game speaks English inside: every text is written, compared and kept in English. Only while the texts are
//! measured does each change places with its Dutch one, and right after that it changes back. So no page has to know in
//! what language it is read, and a text that nobody translated yet simply stays English.
//!
//! The words are in `texts/dutch.txt`. A text the game fills in ("Day 2 · Spring") is found by its shape
//! ("Day {} · {}"), and what was filled in is translated by itself.

use std::{
    borrow::Cow,
    cell::RefCell,
    collections::HashMap,
    sync::{
        LazyLock,
        atomic::{AtomicBool, Ordering},
    },
};

use bevy::{prelude::*, ui::UiSystems};
use serde::{Deserialize, Serialize};

use crate::settings::Prefs;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Language {
    #[default]
    English,
    Dutch,
}

impl Language {
    pub(crate) const ALL: [Self; 2] = [Self::English, Self::Dutch];

    /// In the language itself, so everybody finds their own.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Dutch => "Nederlands",
        }
    }
}

/// For what somebody typed, and for names: stays as it is.
#[derive(Component)]
pub(crate) struct Verbatim;

/// The other language of a text: the Dutch while the text is in English, and the English for the moment that they have
/// changed places.
#[derive(Component, Default, Clone)]
struct Other(Option<String>);

/// The same as `Reading`, for where no resource is at hand.
static SPOKEN: AtomicBool = AtomicBool::new(false);

/// Whether the game is read in Dutch now.
#[derive(Resource, Default)]
struct Reading(bool);

pub(crate) fn on() -> bool {
    SPOKEN.load(Ordering::Relaxed)
}

/// A text in the language that the game is read in.
pub(crate) fn say(text: &str) -> Cow<'_, str> {
    if on() { of(text).map_or(Cow::Borrowed(text), Cow::Owned) } else { Cow::Borrowed(text) }
}

pub(crate) struct DutchPlugin;

impl Plugin for DutchPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<Text, Other>();
        app.register_required_components::<TextSpan, Other>();
        let dutch = |reading: Res<Reading>| reading.0;
        app.init_resource::<Reading>()
            .add_systems(PreUpdate, choose)
            .add_systems(
                PostUpdate,
                (
                    (look_up::<Text>, look_up::<TextSpan>, change_places)
                        .chain()
                        .after(UiSystems::Prepare)
                        .before(UiSystems::Content)
                        .run_if(dutch),
                    change_places.after(UiSystems::PostLayout).run_if(dutch),
                ),
            );
    }
}

/// `--dutch`: in Dutch for this run, whatever the settings say.
pub(crate) static THIS_RUN: AtomicBool = AtomicBool::new(false);

fn choose(
    prefs: Option<Res<Prefs>>,
    mut reading: ResMut<Reading>,
    mut texts: Query<&mut Text>,
    mut spans: Query<&mut TextSpan>,
    mut said: Query<&mut crate::terms::Said>,
) {
    let dutch = THIS_RUN.load(Ordering::Relaxed) || prefs.is_some_and(|prefs| prefs.language == Language::Dutch);
    if reading.0 == dutch {
        return;
    }
    reading.0 = dutch;
    if !cfg!(test) {
        SPOKEN.store(dutch, Ordering::Relaxed);
    }
    texts.iter_mut().for_each(|mut text| text.set_changed());
    spans.iter_mut().for_each(|mut text| text.set_changed());
    said.iter_mut().for_each(|mut text| text.set_changed());
}

trait Words: Component {
    fn words(&self) -> &str;
}

impl Words for Text {
    fn words(&self) -> &str {
        &self.0
    }
}

impl Words for TextSpan {
    fn words(&self) -> &str {
        &self.0
    }
}

fn look_up<T: Words>(mut texts: Query<(&T, &mut Other, Has<Verbatim>), Changed<T>>) {
    for (text, mut other, verbatim) in &mut texts {
        other.0 = if verbatim { None } else { of(text.words()) };
    }
}

fn change_places(
    mut texts: Query<(&mut Text, &mut Other), Without<TextSpan>>,
    mut spans: Query<(&mut TextSpan, &mut Other), Without<Text>>,
) {
    for (mut text, mut other) in &mut texts {
        if let Some(other) = &mut other.bypass_change_detection().0 {
            std::mem::swap(&mut text.bypass_change_detection().0, other);
        }
    }
    for (mut text, mut other) in &mut spans {
        if let Some(other) = &mut other.bypass_change_detection().0 {
            std::mem::swap(&mut text.bypass_change_detection().0, other);
        }
    }
}

/// The most texts remembered; numbers that change all the time make new ones.
const REMEMBERED: usize = 8192;

/// The Dutch for a text, if there is any.
pub(crate) fn of(text: &str) -> Option<String> {
    thread_local! {
        static KNOWN: RefCell<HashMap<String, Option<String>>> = RefCell::default();
    }
    if !text.chars().any(char::is_alphabetic) {
        return None;
    }
    KNOWN.with_borrow_mut(|known| {
        if let Some(found) = known.get(text) {
            return found.clone();
        }
        let (dutch, whole) = BOOK.phrase(text);
        if !whole && *LISTING {
            info!("UNTRANSLATED {text:?} -> {dutch:?}");
        }
        let found = (dutch != text).then_some(dutch);
        if known.len() >= REMEMBERED {
            known.clear();
        }
        known.insert(text.into(), found.clone());
        found
    })
}

/// Whether all of a text can be read in Dutch.
#[cfg(test)]
pub(crate) fn understands(text: &str) -> bool {
    BOOK.phrase(text).1
}

/// Names every text that is not wholly in Dutch, for whoever adds the missing ones.
static LISTING: LazyLock<bool> = LazyLock::new(|| std::env::var_os("FLANDERS_UNTRANSLATED").is_some());

static BOOK: LazyLock<Book> = LazyLock::new(|| Book::read(include_str!("../texts/dutch.txt")));

struct Book {
    exact: HashMap<String, String>,
    /// The ones with the most words of their own first.
    shapes: Vec<Shape>,
}

/// A text with something to fill in.
struct Shape {
    between: Vec<String>,
    dutch: Vec<Part>,
    letters: usize,
    /// Somebody's trade ("{} the baker"): it belongs to one name, not to a row of them.
    of_one: bool,
}

enum Part {
    Words(String),
    Filled(usize),
    /// What it is when that one is empty, as in "day{}", and otherwise.
    Ending(usize, String, String),
}

/// A shape with fewer letters of its own than this says so little that all it was filled with must be known too.
const TELLING: usize = 6;
const DEEPEST: usize = 5;
/// English words that a sentence may begin with, so a capital does not make a name of them.
const NO_NAMES: [&str; 24] = [
    "The", "An", "And", "Your", "You", "First", "Second", "Of", "With", "No", "All", "This", "That", "In", "On", "For", "From",
    "To", "Is", "Are", "Every", "Each", "Not", "New",
];

/// Parts of one text, how deep in it they were looked up, and what was found.
type Known<'t> = HashMap<(&'t str, usize), (String, bool)>;

impl Book {
    fn read(lines: &str) -> Self {
        let mut book = Self { exact: HashMap::new(), shapes: Vec::new() };
        for line in lines.lines().filter(|line| !line.starts_with('#')) {
            let Some((english, dutch)) = line.split_once('\t') else { continue };
            let (between, _) = holes(&straight(&unescape(english)));
            let (words, inside) = holes(&unescape(dutch));
            if between.len() == 1 {
                book.exact.insert(between.into_iter().next().unwrap(), words.concat());
                continue;
            }
            let mut parts = Vec::new();
            for (at, words) in words.into_iter().enumerate() {
                if at > 0 && let Some(part) = filled(&inside[at - 1]) {
                    parts.push(part);
                }
                parts.push(Part::Words(words));
            }
            let letters = between.iter().flat_map(|text| text.chars()).filter(|c| c.is_alphabetic()).count();
            let of_one = between.len() == 2 && between[0].is_empty() && between[1].starts_with(" the ");
            book.shapes.push(Shape { between, dutch: parts, letters, of_one });
        }
        book.shapes.sort_by_key(|shape| std::cmp::Reverse(shape.letters));
        book
    }

    /// The Dutch, and whether all of it is (names and numbers count as Dutch).
    fn phrase(&self, text: &str) -> (String, bool) {
        self.part(&straight(text), 0, &mut HashMap::new())
    }

    /// `known` has the parts of this text that were looked up before: the same few words come back in many shapes, and
    /// without it one long text that nobody translated took two seconds.
    fn part<'t>(&self, text: &'t str, depth: usize, known: &mut Known<'t>) -> (String, bool) {
        if let Some(found) = known.get(&(text, depth)) {
            return found.clone();
        }
        let found = self.look(text, depth, known);
        known.insert((text, depth), found.clone());
        found
    }

    fn look<'t>(&self, text: &'t str, depth: usize, looked_up: &mut Known<'t>) -> (String, bool) {
        let core = text.trim_matches(|c: char| c.is_whitespace() || "•·×✓▸▾▼▲◂→←\"“”()[]|".contains(c));
        if !core.chars().any(char::is_alphabetic) {
            return (text.into(), true);
        }
        // (also when it is in capitals, and ends in a bracket)
        if let Some(found) = self.word(text) {
            return (found, true);
        }
        let start = core.as_ptr() as usize - text.as_ptr() as usize;
        let around = |found: String| format!("{}{found}{}", &text[..start], &text[start + core.len()..]);
        if let Some(found) = self.word(core) {
            return (around(found), true);
        }
        if depth < DEEPEST {
            let mut half = None;
            for shape in &self.shapes {
                let Some(filled) = shape.fits(text).or_else(|| shape.fits(core)) else { continue };
                // (a row of names is taken apart first: the trade behind it belongs to the last of them)
                if shape.of_one && let Some((mark, dutch)) = [(", ", ", "), (" and ", " en ")].into_iter().find(|(mark, _)| filled[0].contains(mark)) {
                    let (one, others) = core.split_once(mark).unwrap_or((core, ""));
                    let ((one, known), (others, all)) = (self.part(one, depth + 1, looked_up), self.part(others, depth + 1, looked_up));
                    if known && all {
                        return (around(format!("{one}{dutch}{others}")), true);
                    }
                    continue;
                }
                if shape.letters == 0 && core.contains(", ") && !shape.between.iter().any(|text| text.contains(',')) {
                    continue;
                }
                let whole = shape.between.iter().map(String::len).sum::<usize>() + filled.iter().map(|f| f.len()).sum::<usize>() == text.len();
                let mut all = true;
                let filled: Vec<(String, bool)> = filled
                    .into_iter()
                    .map(|part| {
                        let (dutch, known) = self.part(part, depth + 1, looked_up);
                        all &= known;
                        (dutch, part.is_empty())
                    })
                    .collect();
                let mut made = shape.fill(&filled);
                // (the farmer's trade stands before the name in Dutch, and then begins the sentence)
                if core.ends_with('.') && core.starts_with(char::is_uppercase) && made.starts_with(char::is_lowercase) {
                    let first = made.remove(0);
                    made.insert_str(0, &first.to_uppercase().collect::<String>());
                }
                let made = if whole { made } else { around(made) };
                if all {
                    return (made, true);
                }
                if shape.letters >= TELLING && half.is_none() {
                    half = Some(made);
                }
                if half.is_some() && shape.letters < TELLING {
                    break;
                }
            }
            let mark = ["\n", " · ", ". ", "! ", "? ", "; ", ": ", " (", ", ", " – "].into_iter().find(|mark| text.contains(mark));
            if let Some(mark) = mark {
                // A sentence keeps its stop, as it has one in the book.
                let sentences = matches!(mark, ". " | "! " | "? ");
                let mut all = true;
                let mut translate = |part| {
                    let (dutch, known) = self.part(part, depth + 1, looked_up);
                    all &= known;
                    dutch
                };
                let made = if sentences {
                    text.split_inclusive(mark).map(&mut translate).collect::<String>()
                } else {
                    text.split(mark).map(&mut translate).collect::<Vec<_>>().join(mark)
                };
                if all || half.is_none() {
                    return (made, all);
                }
            }
            if let Some(half) = half {
                return (half, false);
            }
            if let Some((number, rest)) = core.split_once(' ') {
                if !number.chars().any(char::is_alphabetic) {
                    let (dutch, known) = self.part(rest, depth + 1, looked_up);
                    return (around(format!("{number} {dutch}")), known);
                }
                let (rest, number) = core.rsplit_once(' ').unwrap_or((number, rest));
                if !number.chars().any(char::is_alphabetic) {
                    let (dutch, known) = self.part(rest, depth + 1, looked_up);
                    return (around(format!("{dutch} {number}")), known);
                }
            }
        }
        // What is left are names, unless it has words that no name is made of.
        let shouted = !core.chars().any(char::is_lowercase);
        let english = |word: &str| {
            word.len() > 1 && word.starts_with(char::is_lowercase)
                || shouted && word.len() > 3 && word.chars().all(char::is_alphabetic)
                || NO_NAMES.contains(&word)
        };
        (text.into(), !core.split(|c: char| !c.is_alphanumeric()).any(english))
    }

    /// One word or text of the book, also written with another first letter, in capitals, or with a stop behind it.
    fn word(&self, text: &str) -> Option<String> {
        if let Some(found) = self.exact.get(text) {
            return Some(found.clone());
        }
        let bare = text.trim_end_matches(['.', ':', '…', '!', '?', ',']);
        if bare.len() < text.len() && !bare.is_empty() {
            return self.word(bare).map(|found| found + &text[bare.len()..]);
        }
        // A sentence of the book that lost its stop where a longer text was cut up.
        if text.contains(' ')
            && let Some(found) = self.exact.get(&format!("{text}."))
        {
            return Some(found.trim_end_matches('.').into());
        }
        let mut letters = text.chars();
        let first = letters.next()?;
        // (most scripts have no small letters at all: there the lower case is the text itself, and nothing is gained by it)
        let low = text.to_lowercase();
        if text.len() > 2 && low != text && !text.chars().any(char::is_lowercase) {
            return self.word(&low).map(|found| found.to_uppercase());
        }
        let turned: String = if first.is_lowercase() { first.to_uppercase().collect() } else { first.to_lowercase().collect() };
        let found = self.exact.get(&(turned + letters.as_str()))?;
        let mut letters = found.chars();
        let start = letters.next()?;
        let start: String = if first.is_lowercase() { start.to_lowercase().collect() } else { start.to_uppercase().collect() };
        Some(start + letters.as_str())
    }
}

impl Shape {
    /// What fills this shape to make the text.
    fn fits<'t>(&self, text: &'t str) -> Option<Vec<&'t str>> {
        let mut rest = text.strip_prefix(self.between[0].as_str())?;
        let last = self.between.len() - 1;
        let mut found = Vec::with_capacity(last);
        for (at, words) in self.between.iter().enumerate().skip(1) {
            let before = self.between[at - 1].chars().next_back();
            let ending = before.is_some_and(char::is_alphabetic);
            let good = |part: &str| {
                let start = part.chars().next();
                let end = part.chars().next_back();
                (!ending || !start.is_some_and(char::is_alphanumeric) || matches!(part, "s" | "es"))
                    // (a number may have its unit against it: 10s)
                    && !(end.is_some_and(char::is_alphabetic) && words.starts_with(char::is_alphanumeric))
                    && !(end.is_some_and(char::is_numeric) && words.starts_with(char::is_numeric))
            };
            let part = if at == last {
                rest.strip_suffix(words.as_str()).filter(|part| good(part))?
            } else if words.is_empty() {
                ""
            } else {
                rest.match_indices(words.as_str()).map(|(cut, _)| &rest[..cut]).find(|part| good(part))?
            };
            rest = &rest[part.len() + if at == last { 0 } else { words.len() }..];
            found.push(part);
        }
        Some(found)
    }

    /// With what fills it in Dutch, and whether that was empty in English.
    fn fill(&self, filled: &[(String, bool)]) -> String {
        let mut made = String::new();
        for part in &self.dutch {
            match part {
                Part::Words(words) => made += words,
                Part::Filled(at) => {
                    let text = filled.get(*at).map_or("", |(text, _)| text);
                    let mut letters = text.chars();
                    // (what stands behind a stop begins a sentence)
                    match letters.next() {
                        Some(first) if [". ", "! ", "? "].iter().any(|stop| made.ends_with(stop)) => made.extend(first.to_uppercase().chain(letters)),
                        _ => made += text,
                    }
                }
                Part::Ending(at, one, more) => made += if filled.get(*at).is_none_or(|(_, empty)| *empty) { one } else { more },
            }
        }
        made
    }
}

/// With straight apostrophes: some texts have curled ones.
fn straight(text: &str) -> String {
    text.replace('’', "'")
}

fn unescape(line: &str) -> String {
    line.replace("\\n", "\n")
}

/// The words of a text between its holes, and what is written inside those. `{{` is a brace, not a hole.
fn holes(text: &str) -> (Vec<String>, Vec<String>) {
    let (mut words, mut inside) = (vec![String::new()], Vec::new());
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '{' | '}' if letters.peek() == Some(&letter) => {
                letters.next();
                words.last_mut().unwrap().push(letter);
            }
            '{' => {
                inside.push(letters.by_ref().take_while(|&letter| letter != '}').collect());
                words.push(String::new());
            }
            letter => words.last_mut().unwrap().push(letter),
        }
    }
    (words, inside)
}

fn filled(inside: &str) -> Option<Part> {
    match inside.split_once('?') {
        Some((at, forms)) => {
            let (one, more) = forms.split_once('|')?;
            Some(Part::Ending(at.parse().ok()?, one.into(), more.into()))
        }
        None => Some(Part::Filled(inside.parse().ok()?)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_dutch_text_uses_what_the_english_fills_in() {
        for line in include_str!("../texts/dutch.txt").lines().filter(|line| !line.starts_with('#')) {
            let (english, dutch) = line.split_once('\t').unwrap_or_else(|| panic!("no tab in {line:?}"));
            assert!(!english.is_empty() && !dutch.is_empty(), "{line:?}");
            let (_, asked) = holes(&unescape(english));
            let (_, used) = holes(&unescape(dutch));
            for inside in &used {
                let (Some(Part::Filled(at)) | Some(Part::Ending(at, ..))) = filled(inside) else {
                    panic!("{{{inside}}} in {dutch:?}");
                };
                assert!(at < asked.len(), "{dutch:?} asks for more than {english:?} has");
            }
            assert!(used.len() + 2 >= asked.len(), "{dutch:?} leaves out what {english:?} fills in");
        }
    }

    /// The game was called Flanders once. What is left of that name is the land, and that is Vlaanderen.
    #[test]
    fn flanders_is_only_the_land() {
        for line in include_str!("../texts/dutch.txt").lines() {
            let (_, dutch) = line.split_once('\t').unwrap_or_default();
            assert!(!dutch.contains("Flanders"), "{line}");
        }
        assert_eq!(BOOK.phrase("Belfry 0.3.0 is here. It is installed when the game starts again."), ("Belfry 0.3.0 is er. Het wordt geïnstalleerd als het spel opnieuw start.".into(), true));
    }

    #[test]
    fn a_text_is_found_by_its_shape_and_what_fills_it_is_translated_too() {
        let dutch = |text: &str| of(text).unwrap_or_else(|| text.into());
        for (english, expected) in [
            ("House", "Huis"),
            ("HOUSE", "HUIS"),
            ("Day 2 · Spring · 12:42", "Dag 2 · Lente · 12:42"),
            ("3 days", "3 dagen"),
            ("1 day", "1 dag"),
            ("12 wood", "12 hout"),
            ("1450", "1450"),
            ("Jan van Brugge", "Jan van Brugge"),
            ("1 runaway villein", "1 weggelopen horige"),
            ("2 runaway villeins", "2 weggelopen horigen"),
            ("Archers shoot 15% farther. 60 wood, 40 planks", "Boogschutters schieten 15% verder. 60 hout, 40 planken"),
            ("every 9s · 1 worker", "om de 9 s · 1 arbeider"),
            ("every 8s · 3 workers", "om de 8 s · 3 arbeiders"),
            ("30 working · 9 store full", "30 aan het werk · 9 met volle voorraad"),
            ("STORAGE (PER RESOURCE)", "OPSLAG (PER GOED)"),
            ("43 · 44s", "43 · 44s"),
            ("The bishop’s opinion", "Wat de bisschop van je vindt"),
            // (scripts without capitals)
            ("中文字", "中文字"),
            ("مرحبا!", "مرحبا!"),
            ("中文 is here.", "中文 is er."),
            (
                "Jan Peeters the miller, Griet Maes the baker and 3 others have fallen ill.",
                "Molenaar Jan Peeters, bakker Griet Maes en 3 anderen zijn ziek geworden.",
            ),
            (
                "Plague breaks out! Jan Peeters and Griet Maes the stable hand have fallen ill.",
                "De pest breekt uit! Jan Peeters en stalknecht Griet Maes zijn ziek geworden.",
            ),
            ("Famine! Jan Peeters the miller has starved to death.", "Hongersnood! Molenaar Jan Peeters is van de honger gestorven."),
            ("Jan Peeters the miller, Griet Maes and 2 others have fallen ill.", "Molenaar Jan Peeters, Griet Maes en 2 anderen zijn ziek geworden."),
            ("RealCBro the builder and 1 other have joined the army.", "Bouwer RealCBro en 1 ander zijn bij het leger gegaan."),
            ("No firewood! A villager has frozen to death.", "Geen brandhout! Een dorpeling is doodgevroren."),
            ("Bakery · ill", "Bakkerij · ziek"),
            ("28 guards defend your towers and hall for free. Soldiers eat grain.", "28 wachters verdedigen je torens en je hal voor niets. Soldaten eten graan."),
        ] {
            assert_eq!(dutch(english), expected, "{english:?}");
        }
    }

    #[test]
    fn a_hole_does_not_cut_a_word() {
        let book = Book::read("full in {} day{}\tvol over {0} {1?dag|dagen}\n{} of {}\t{0} van {1}\n");
        assert_eq!(book.phrase("full in 3 days"), ("vol over 3 dagen".into(), true));
        assert_eq!(book.phrase("full in 1 day"), ("vol over 1 dag".into(), true));
        assert_eq!(book.phrase("full in 3 daylights").0, "full in 3 daylights");
        assert_eq!(book.phrase("the roof beam").0, "the roof beam", "no \"of\" in a roof");
        assert_eq!(book.phrase("half of nothing known").0, "half of nothing known", "not half in Dutch");
    }

    #[test]
    fn the_texts_change_places_only_while_they_are_measured() {
        let mut app = App::new();
        let mut prefs = Prefs::default();
        prefs.language = Language::Dutch;
        app.insert_resource(prefs).add_plugins(DutchPlugin);
        #[derive(Resource, Default)]
        struct Measured(Vec<String>);
        app.init_resource::<Measured>().add_systems(
            PostUpdate,
            (|texts: Query<&Text>, mut measured: ResMut<Measured>| measured.0 = texts.iter().map(|text| text.0.clone()).collect())
                .in_set(UiSystems::Content),
        );
        app.configure_sets(PostUpdate, (UiSystems::Prepare, UiSystems::Content, UiSystems::PostLayout).chain());
        let text = app.world_mut().spawn(Text::new("House")).id();
        let name = app.world_mut().spawn((Text::new("House"), Verbatim)).id();
        for _ in 0..2 {
            app.update();
            let mut measured = app.world().resource::<Measured>().0.clone();
            measured.sort();
            assert_eq!(measured, ["House", "Huis"]);
            assert_eq!(app.world().get::<Text>(text).unwrap().0, "House");
            assert_eq!(app.world().get::<Text>(name).unwrap().0, "House");
        }
        app.world_mut().resource_mut::<Prefs>().language = Language::English;
        app.update();
        assert_eq!(app.world().resource::<Measured>().0, ["House", "House"]);
    }
}
