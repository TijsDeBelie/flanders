#![allow(deprecated)] // Interaction gives the bell, the sheet and the notices their hit areas.
//! The bell in the top bar and the small sheet that it opens: what the village asks of you, and
//! the latest tidings. Nothing larger than a line stands over the village by itself.

use bevy::{
    prelude::*,
    text::{Underline, UnderlineColor},
    ui::{FocusPolicy, Val2},
};

use super::{Action, ConstructionMenu, CoversWorld, INK, PAPER, PAPER_EDGE, PAPER_INK, Pane, SOFT_INK};
use crate::{
    afloat::Turned,
    audio::{Sfx, Sound},
    dutch::Verbatim,
    news::{Entry, News, Tone},
    session::Session,
    terms::{Said, said},
    ui_fonts::UiFonts,
};

/// The key that opens and closes the sheet.
pub(crate) const KEY: KeyCode = KeyCode::KeyI;
/// The width of the sheet, and of the column of notices under the bell.
pub(crate) const WIDTH: f32 = 330.0;
/// How many tidings the sheet has room for; the Village pane keeps the whole chronicle.
const LINES: usize = 9;
/// The same under a letter that waits for an answer.
const LINES_UNDER_A_LETTER: usize = 4;
const WINE: Color = Color::srgb_u8(146, 44, 34);
const LIT: Color = Color::srgb_u8(255, 217, 138);

#[derive(Resource, Default)]
pub(crate) struct Bell {
    open: bool,
    /// How many of the tidings have been read, and how much of the bad news.
    read: u64,
    grave: u64,
    /// Does the village wait for an answer, or another player?
    asked: [bool; 2],
    /// Seconds that the bell still swings.
    swing: f32,
}

impl Bell {
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn open(&mut self) {
        self.open = true;
    }

    pub(crate) fn close(&mut self) {
        self.open = false;
    }

    /// The village has a question, or has had its answer.
    pub(super) fn asks(&mut self, asked: bool) {
        self.set(0, asked);
    }

    fn set(&mut self, who: usize, asked: bool) {
        if asked && !self.asked[who] {
            self.swing = SWING;
        }
        self.asked[who] = asked;
    }

    fn questions(&self) -> u64 {
        self.asked.iter().filter(|asked| **asked).count() as u64
    }
}

const SWING: f32 = 1.6;

#[derive(Component)]
pub(super) struct BellButton;
#[derive(Component)]
struct Drawing;
#[derive(Component)]
struct Part;
#[derive(Component)]
struct Badge;
#[derive(Component)]
struct Sheet;
#[derive(Component)]
struct Tidings;
/// Opens the sheet (a notice), or closes it (its cross).
#[derive(Component)]
pub(crate) struct Opens(pub(crate) bool);

pub(super) struct BellPlugin;

impl Plugin for BellPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Bell>().add_systems(Update, (press, offer, ring, sheet, lead).chain());
    }
}

/// The bell itself, drawn from a few rounded shapes so that it is sharp at any size.
pub(super) fn button(row: &mut ChildSpawnerCommands) {
    let part = |left: f32, top: f32, width: f32, height: f32, radius: BorderRadius| {
        (
            Part,
            BackgroundColor(INK),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(left),
                top: Val::Px(top),
                width: Val::Px(width),
                height: Val::Px(height),
                border_radius: radius,
                ..default()
            },
        )
    };
    row.spawn((
        BellButton,
        CoversWorld,
        Interaction::None,
        FocusPolicy::Block,
        crate::audio::ClickSound,
        super::AccessibleLabel("Tidings".into()),
        crate::tooltip::Tip::new("Tidings, and what the village asks of you (I)"),
        BackgroundColor(super::BUTTON),
        BorderColor::all(Color::srgb_u8(107, 85, 54)),
        Node {
            min_width: Val::Px(34.0),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        },
    ))
    .with_children(|bell| {
        bell.spawn((
            Drawing,
            Turned::default(),
            Node { width: Val::Px(18.0), height: Val::Px(18.0), ..default() },
        ))
        .with_children(|drawing| {
            let all = |radius: f32| BorderRadius::all(Val::Px(radius));
            drawing.spawn(part(7.75, 0.5, 2.5, 3.0, all(1.2)));
            drawing.spawn(part(4.0, 2.0, 10.0, 10.5, BorderRadius::top(Val::Px(5.0))));
            drawing.spawn(part(2.0, 11.5, 14.0, 2.5, all(1.2)));
            drawing.spawn(part(7.0, 14.5, 4.0, 3.0, BorderRadius::bottom(Val::Px(2.0))));
        });
        bell.spawn((
            Badge,
            BackgroundColor(WINE),
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(-5.0),
                top: Val::Px(-6.0),
                min_width: Val::Px(17.0),
                height: Val::Px(17.0),
                padding: UiRect::horizontal(Val::Px(4.0)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border_radius: BorderRadius::MAX,
                display: Display::None,
                ..default()
            },
            ZIndex(1),
        ))
        .with_child((Text::new(""), TextFont::from_font_size(11.0), TextColor(Color::srgb_u8(255, 240, 214))));
    });
}

/// The sheet under the bell. `question` lays out what the village asks, above the tidings.
pub(super) fn layout(
    commands: &mut Commands,
    fonts: &UiFonts,
    question: impl FnOnce(&mut ChildSpawnerCommands),
) {
    commands
        .spawn((
            Sheet,
            CoversWorld,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(PAPER),
            BorderColor::all(PAPER_EDGE),
            GlobalZIndex(12),
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(108.0),
                right: Val::Px(super::LEDGER_EDGE + 10.0),
                width: Val::Px(WIDTH),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                padding: UiRect::axes(Val::Px(15.0), Val::Px(11.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(4.0)),
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|sheet| {
            sheet
                .spawn(Node {
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceBetween,
                    ..default()
                })
                .with_children(|head| {
                    head.spawn((
                        Text::new("Tidings"),
                        TextFont::from_font_size(20.0).with_font(fonts.display.clone()),
                        TextColor(PAPER_INK),
                    ));
                    head.spawn((
                        Opens(false),
                        CoversWorld,
                        Interaction::None,
                        FocusPolicy::Block,
                        crate::audio::ClickSound,
                        super::AccessibleLabel("Close the tidings".into()),
                        Node { padding: UiRect::axes(Val::Px(7.0), Val::Px(1.0)), ..default() },
                        children![(
                            Text::new("×"),
                            TextFont::from_font_size(20.0),
                            TextColor(SOFT_INK),
                        )],
                    ));
                });
            offer_letter(sheet, fonts);
            question(sheet);
            sheet.spawn((
                Tidings,
                Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(3.0), ..default() },
            ));
            sheet.spawn(Node { margin: UiRect::top(Val::Px(3.0)), ..default() }).with_children(|foot| {
                super::ledger::list_button(foot, "The whole chronicle", Some(Action::Pane(Pane::Village)));
            });
        });
}

/// What another player asks: a treaty, or villeins who ran away. It lies on top of the sheet.
#[derive(Component)]
struct OfferLetter;
#[derive(Component)]
enum OfferText {
    Title,
    Body,
}
#[derive(Component)]
struct Reply(bool);

const LETTER: Color = Color::srgb_u8(249, 241, 219);

fn offer_letter(sheet: &mut ChildSpawnerCommands, fonts: &UiFonts) {
    sheet
        .spawn((
            OfferLetter,
            BackgroundColor(LETTER),
            BorderColor::all(Color::srgb_u8(162, 116, 42)),
            Node {
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(Val::Px(11.0), Val::Px(9.0)),
                row_gap: Val::Px(6.0),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|letter| {
            letter.spawn((
                OfferText::Title,
                said("", TextFont::from_font_size(17.0).with_font(fonts.display.clone()), PAPER_INK),
            ));
            letter.spawn((
                OfferText::Body,
                said("", TextFont::from_font_size(14.5).with_font(fonts.roman.clone()), PAPER_INK),
            ));
            letter.spawn(Node { column_gap: Val::Px(6.0), ..default() }).with_children(|row| {
                for (yes, label) in [(true, "Agree"), (false, "Refuse")] {
                    row.spawn((
                        Reply(yes),
                        CoversWorld,
                        Interaction::None,
                        FocusPolicy::Block,
                        crate::audio::ClickSound,
                        BackgroundColor(reply_color(yes, Interaction::None)),
                        BorderColor::all(if yes { Color::srgb_u8(109, 77, 24) } else { PAPER_EDGE }),
                        Node {
                            flex_grow: 1.0,
                            justify_content: JustifyContent::Center,
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            border_radius: BorderRadius::all(Val::Px(3.0)),
                            ..default()
                        },
                        children![(
                            Text::new(label),
                            TextFont::from_font_size(14.5),
                            TextColor(PAPER_INK),
                        )],
                    ));
                }
            });
        });
}

fn reply_color(yes: bool, interaction: Interaction) -> Color {
    match (yes, interaction == Interaction::None) {
        (true, true) => Color::srgb_u8(217, 181, 106),
        (true, false) => Color::srgb_u8(236, 200, 122),
        (false, true) => Color::srgb_u8(228, 213, 176),
        (false, false) => Color::srgb_u8(246, 237, 214),
    }
}

/// Keeps the letter of another player, tells once that there is one, and takes the answer.
fn offer(
    session: Option<NonSendMut<Session>>,
    mut bell: ResMut<Bell>,
    mut letter: Query<&mut Node, With<OfferLetter>>,
    mut texts: Query<(&OfferText, &mut Said)>,
    mut replies: Query<(&Reply, &Interaction, &mut BackgroundColor), Changed<Interaction>>,
    mut told: Local<Option<u32>>,
) {
    let Some(mut session) = session else { return };
    let mut question = session.question();
    for (reply, interaction, mut colour) in &mut replies {
        colour.set_if_neq(BackgroundColor(reply_color(reply.0, *interaction)));
        if *interaction == Interaction::Pressed
            && let Some((number, ..)) = question.take()
        {
            session.answer(number, reply.0);
            question = session.question();
        }
    }
    let number = question.as_ref().map(|(number, ..)| *number);
    if number != *told {
        *told = number;
        bell.bypass_change_detection().set(1, number.is_some());
    }
    let display = if question.is_some() { Display::Flex } else { Display::None };
    for mut node in &mut letter {
        if node.display != display {
            node.display = display;
        }
    }
    let Some((_, title, body)) = question else { return };
    let hours = session.question_waits();
    let wait = if hours == 1 { "one more hour".into() } else { format!("{hours} more hours") };
    for (part, mut text) in &mut texts {
        let words = match part {
            OfferText::Title => title.clone(),
            OfferText::Body => format!("{body}\nThey wait {wait} for your answer."),
        };
        if text.text != words {
            text.text = words;
        }
    }
}

/// A line that is about a territory: a click on it shows that land.
#[derive(Component)]
pub(crate) struct Leads(pub(crate) usize);

impl Leads {
    /// What a line needs beside its text to lead somewhere.
    pub(crate) fn to(land: usize) -> impl Bundle {
        (Leads(land), Interaction::None, FocusPolicy::Pass, CoversWorld, crate::audio::ClickSound, BackgroundColor(Color::NONE))
    }
}

/// Flies to the land that a line is about.
fn lead(
    mut lines: Query<(&Leads, &Interaction, &mut BackgroundColor), Changed<Interaction>>,
    session: Option<NonSendMut<Session>>,
    scene: Res<crate::scene::WorldScene>,
    camera: Option<Single<&mut crate::camera::Orbit>>,
) {
    let (Some(mut session), Some(mut camera)) = (session, camera) else { return };
    for (leads, interaction, mut ground) in &mut lines {
        let lit = *interaction != Interaction::None;
        ground.set_if_neq(BackgroundColor(if lit { Color::srgba_u8(160, 120, 60, 40) } else { Color::NONE }));
        if *interaction == Interaction::Pressed
            && session.choose_territory(leads.0)
            && let Some(at) = session.selected_place().map(|place| place.at)
        {
            camera.visit(at - scene.ground().origin(), crate::map_layers::NEIGHBOUR_VIEW, scene.ground());
        }
    }
}

/// Writes tidings down, newest first, under the day they happened on: bad news in red ink, as a
/// scribe would, and what happened several times in a row only once.
pub(super) fn write<'a>(
    list: &mut ChildSpawnerCommands,
    fonts: &UiFonts,
    entries: impl Iterator<Item = &'a Entry>,
    lines: usize,
    seed: Option<u64>,
) {
    for (day, entry, times) in gathered(entries, lines) {
        if let Some(day) = day {
            list.spawn((
                Text::new(format!("Day {day}")),
                TextFont::from_font_size(14.0).with_font(fonts.display.clone()),
                TextColor(SOFT_INK),
                Node { margin: UiRect::top(Val::Px(4.0)), flex_shrink: 0.0, ..default() },
            ));
        }
        let ink = if entry.tone == Tone::Bad { WINE } else { PAPER_INK };
        let (told, look) = (crate::news::counted(&entry.text, times), (TextFont::from_font_size(14.0), TextColor(ink)));
        let place = Node { flex_shrink: 0.0, ..default() };
        let Some((land, name)) = seed.and_then(|seed| crate::territories::named_in(seed, &entry.text)) else {
            list.spawn((Text::new(told), look, place));
            continue;
        };
        // (a sentence can only be translated whole, so that is done before the name is taken out of it)
        let told = crate::dutch::say(&told);
        let (before, after) = told.split_once(&name).unwrap_or((&told, ""));
        list.spawn((Text::new(before), Verbatim, look.clone(), place, Leads::to(land))).with_children(|line| {
            line.spawn((TextSpan::new(name), Verbatim, look.clone(), Underline, UnderlineColor(ink.with_alpha(0.5))));
            line.spawn((TextSpan::new(after), Verbatim, look));
        });
    }
}

/// The first `lines` tidings with how often each was told in a row, and the day where it changes.
fn gathered<'a>(
    entries: impl Iterator<Item = &'a Entry>,
    lines: usize,
) -> Vec<(Option<u64>, &'a Entry, u32)> {
    let mut told: Vec<(Option<u64>, &Entry, u32)> = Vec::new();
    for entry in entries {
        if let Some((_, last, times)) = told.last_mut()
            && (last.day, &last.text) == (entry.day, &entry.text)
        {
            *times += 1;
            continue;
        }
        if told.len() == lines {
            break;
        }
        let new_day = told.last().is_none_or(|(_, last, _)| last.day != entry.day);
        told.push((new_day.then_some(entry.day), entry, 1));
    }
    told
}

/// The bell, the cross, a notice and the key (Escape closes it too: `menu::escape`).
fn press(
    mut bell: ResMut<Bell>,
    strategy: Res<crate::key_bindings::StrategyKeys>,
    menu: Res<ConstructionMenu>,
    help: Res<crate::help::HelpState>,
    pressed: Query<(&Interaction, Option<&Opens>), (Changed<Interaction>, Or<(With<BellButton>, With<Opens>)>)>,
) {
    for (interaction, opens) in &pressed {
        if *interaction == Interaction::Pressed {
            bell.open = opens.map_or(!bell.open, |opens| opens.0);
        }
    }
    let typing = menu.is_open() || help.captures_input();
    if !typing && strategy.just_pressed(KEY) {
        bell.open = !bell.open;
    }
}

/// What stands on the bell: the number of questions and of bad news (the rest is no reason to look
/// up), or a small dot when only other tidings are unread.
fn badge_of(pressing: u64, unread: u64) -> Option<String> {
    match pressing {
        0 => (unread > 0).then(String::new),
        1..=9 => Some(pressing.to_string()),
        _ => Some("9+".into()),
    }
}

/// The count on the bell, its colour, and its swing when something new is told.
fn ring(
    mut bell: ResMut<Bell>,
    news: Res<News>,
    time: Res<Time<Real>>,
    mut sound: Option<ResMut<Sound>>,
    mut badge: Query<(&mut Node, &mut BackgroundColor, &Children), (With<Badge>, Without<Part>, Without<BellButton>)>,
    mut words: Query<&mut Text>,
    mut drawing: Query<&mut Turned, With<Drawing>>,
    mut parts: Query<&mut BackgroundColor, (With<Part>, Without<BellButton>)>,
    mut button: Query<(&Interaction, &mut BackgroundColor), With<BellButton>>,
    mut before: Local<(u64, u64)>,
) {
    let bell = bell.bypass_change_detection();
    let told = news.told();
    // (another village has another chronicle)
    if bell.open || bell.read > told || bell.grave > news.grave() {
        (bell.read, bell.grave) = (told, news.grave());
    }
    let questions = bell.questions();
    let (heard, asked) = std::mem::replace(&mut *before, (told, questions));
    if told > heard && !bell.open {
        bell.swing = SWING;
    }
    if questions > asked
        && let Some(sound) = &mut sound
    {
        sound.play(Sfx::Bell);
    }
    let label = badge_of(news.grave().saturating_sub(bell.grave) + questions, told - bell.read);
    for (mut node, mut colour, children) in &mut badge {
        let display = if label.is_some() { Display::Flex } else { Display::None };
        let Some(label) = &label else {
            if node.display != display {
                node.display = display;
            }
            continue;
        };
        let size = Val::Px(if label.is_empty() { 9.0 } else { 17.0 });
        if node.display != display || node.height != size {
            (node.display, node.height, node.min_width) = (display, size, size);
            node.padding = UiRect::horizontal(Val::Px(if label.is_empty() { 0.0 } else { 4.0 }));
            (node.right, node.top) = if label.is_empty() { (Val::Px(1.0), Val::Px(0.0)) } else { (Val::Px(-5.0), Val::Px(-6.0)) };
        }
        colour.set_if_neq(BackgroundColor(if label.is_empty() { LIT } else { WINE }));
        if let Some(mut text) = children.first().and_then(|child| words.get_mut(*child).ok())
            && text.0 != *label
        {
            text.0.clone_from(label);
        }
    }
    bell.swing = (bell.swing - time.delta_secs().min(0.1)).max(0.0);
    let turn = 0.42 * (bell.swing / SWING).powi(2) * ((SWING - bell.swing) * 17.0).sin();
    for mut turned in &mut drawing {
        turned.set_if_neq(Turned(Rot2::radians(turn)));
    }
    let ink = if questions > 0 { LIT } else { INK };
    for mut part in &mut parts {
        part.set_if_neq(BackgroundColor(ink));
    }
    for (interaction, mut colour) in &mut button {
        colour.set_if_neq(BackgroundColor(if bell.open || *interaction != Interaction::None {
            super::ACTIVE
        } else {
            super::BUTTON
        }));
    }
}

/// Shows the sheet beside the ledger, and writes it again when there is news.
fn sheet(
    mut commands: Commands,
    bell: Res<Bell>,
    news: Res<News>,
    menu: Res<ConstructionMenu>,
    fonts: Res<UiFonts>,
    session: Option<NonSend<Session>>,
    mut sheet: Query<&mut Node, With<Sheet>>,
    list: Query<Entity, With<Tidings>>,
    mut written: Local<Option<(u64, usize, usize, bool)>>,
) {
    let village = session.as_ref().is_some_and(|session| session.is_village() && !session.is_replay());
    let seed = session.map(|session| session.world().map_seed());
    let open = bell.open && village;
    for mut node in &mut sheet {
        let display = if open { Display::Flex } else { Display::None };
        let right = Val::Px(beside_the_ledger(&menu));
        if (node.display, node.right) != (display, right) {
            (node.display, node.right) = (display, right);
        }
    }
    let lines = if bell.questions() > 0 { LINES_UNDER_A_LETTER } else { LINES };
    let state = (news.revision(), news.chronicle.len(), lines, crate::dutch::on());
    if !open || *written == Some(state) {
        return;
    }
    *written = Some(state);
    for list in &list {
        commands.entity(list).despawn_children().with_children(|list| {
            if news.chronicle.is_empty() {
                list.spawn((
                    Text::new("Nothing to tell yet."),
                    TextFont::from_font_size(14.0),
                    TextColor(SOFT_INK),
                ));
            }
            write(list, &fonts, news.chronicle.iter(), lines, seed);
        });
    }
}

/// Where the sheet and the notices begin, from the right edge of the window.
pub(crate) fn beside_the_ledger(menu: &ConstructionMenu) -> f32 {
    if menu.shows_ledger() { super::LEDGER_EDGE + 10.0 } else { 14.0 }
}

/// The place of what is told under the bell: beside the sheet while that is open.
pub(crate) fn notices_right(menu: &ConstructionMenu, bell: &Bell) -> f32 {
    beside_the_ledger(menu) + if bell.open { WIDTH + 10.0 } else { 0.0 }
}

/// A slide from above, for a notice that just came: 1 at rest.
pub(crate) fn slide(shown: f32) -> UiTransform {
    UiTransform::from_translation(Val2::px(0.0, (shown.clamp(0.0, 1.0) - 1.0) * 14.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tidings_are_told_once_under_their_day() {
        let entry = |text: &str, day| Entry { text: text.into(), tone: Tone::Info, day };
        let told = [entry("Fire", 3), entry("Fire", 3), entry("Rain", 3), entry("Rain", 2), entry("Sun", 1)];
        let lines: Vec<_> = gathered(told.iter(), 3)
            .into_iter()
            .map(|(day, entry, times)| (day, entry.text.as_str(), times))
            .collect();
        assert_eq!(lines, [(Some(3), "Fire", 2), (None, "Rain", 1), (Some(2), "Rain", 1)]);
    }

    #[test]
    fn the_bell_counts_what_presses_and_only_marks_the_rest() {
        assert_eq!(badge_of(0, 0), None);
        assert_eq!(badge_of(0, 28).as_deref(), Some(""));
        assert_eq!(badge_of(2, 28).as_deref(), Some("2"));
        assert_eq!(badge_of(40, 99).as_deref(), Some("9+"));
    }

    #[test]
    fn a_question_rings_the_bell_once() {
        let mut bell = Bell::default();
        bell.asks(true);
        assert_eq!(bell.swing, SWING);
        bell.swing = 0.0;
        bell.asks(true);
        assert_eq!(bell.swing, 0.0);
        bell.asks(false);
        assert_eq!(bell.questions(), 0);
    }
}
