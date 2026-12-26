#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! The guide for new players: a card that says what to do next and why, with the control to use
//! outlined in gold. It asks for a handful of things, one at a time, and goes on by itself when the
//! village has them. What only needs explaining comes as a hint, once, at the moment it matters.
//! While there is something to read the time stands still, unless other players share it. The guide
//! begins by itself in a new village, can be skipped, and starts again from the settings. It stands
//! where the goals are, which come back when it ends. The day a feudal chapter opens, a notice says so.

use bevy::{prelude::*, ui::FocusPolicy};
use serde::{Deserialize, Serialize};

use super::{Action, ConstructionMenu, Pane, PaletteEntries, ledger};
use crate::{
    goals::Counts,
    news::{News, Tone},
    session::Session,
    settings::Prefs,
    ui_fonts::UiFonts,
};

/// How far the player is with the guide; kept with the settings.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Progress {
    #[default]
    New,
    Step(usize),
    Done,
    Skipped,
}

/// What a step points at.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Point {
    /// The card of a building kind on the Build page.
    Card(u8),
    Tab(Pane),
    /// The buttons for the time.
    Speed,
    /// The goods in the top bar.
    Stores,
    /// How many people there are.
    People,
    Bell,
    Map,
    Help,
}

/// Something the guide asks for, or explains when `done` is empty.
struct Lesson {
    title: &'static str,
    /// `{W}` stands for the key that does what W does before the player changes it.
    text: &'static str,
    done: Option<fn(&Counts) -> bool>,
    point: Option<Point>,
}

const STEPS: [Lesson; 9] = [
    Lesson {
        title: "Welcome to Flanders",
        text: "You rule a small village, and it can grow into a town with a castle. First look around: move with {W} {A} {S} {D}, turn with {Q} and {E}, and zoom with the wheel.",
        done: None,
        point: None,
    },
    Lesson {
        title: "Grain for the table",
        text: "Food comes first. Pick Farm in the list on the right and click open, flat ground. {R} turns it before you put it down.",
        done: Some(|c| c.n(1) >= 1),
        point: Some(Point::Card(1)),
    },
    Lesson {
        title: "A home for new villagers",
        text: "Every bed in your village is taken. Pick House and give it a place: new villagers move in while there is room for them.",
        done: Some(|c| c.n(0) >= 1),
        point: Some(Point::Card(0)),
    },
    Lesson {
        title: "Wood",
        text: "Almost everything starts as wood. Build a Woodcutter next to a forest; the button below shows you a good place.",
        done: Some(|c| c.n(4) >= 1),
        point: Some(Point::Card(4)),
    },
    Lesson {
        title: "Planks",
        text: "Better buildings need planks. Build a Sawmill: it saws wood into planks.",
        done: Some(|c| c.n(5) >= 1),
        point: Some(Point::Card(5)),
    },
    Lesson {
        title: "Stone",
        text: "Build a Quarry right beside a stone deposit. {V} shows all the deposits on the map.",
        done: Some(|c| c.n(6) >= 1),
        point: Some(Point::Card(6)),
    },
    Lesson {
        title: "Water against fire",
        text: "Fires will come. Build a Well: the villagers use it to put them out, and it keeps them healthy.",
        done: Some(|c| c.n(16) >= 1),
        point: Some(Point::Card(16)),
    },
    Lesson {
        title: "A watchtower",
        text: "Raiders can come from the fourth day on. Build a Watchtower: its archers shoot at them, once you give it a garrison.",
        done: Some(|c| c.n(3) >= 1),
        point: Some(Point::Card(3)),
    },
    Lesson {
        title: "The rest is yours",
        text: "You know how to build a village. The goals show what you can reach for next, and a hint comes by when something new matters. Under the question mark you find every medieval word. Your village is saved by itself. Have a good reign!",
        done: None,
        point: Some(Point::Help),
    },
];

/// The village as the hints look at it.
struct Moment<'a> {
    counts: &'a Counts,
    world: &'a game_core::World,
    /// Tidings behind the bell, and how many of them are bad.
    told: u64,
    grave: u64,
    /// How far the camera has gone from the town hall.
    away: f32,
}

impl Moment<'_> {
    fn building(&self) -> bool {
        self.world.buildings_flat().chunks_exact(10).any(|row| row[0] as u8 == game_core::SITE)
    }

    /// The most worn-out field, in hundredths of a percent.
    fn soil(&self) -> Option<i32> {
        (0..self.world.building_count() as u32)
            .filter_map(|index| self.world.field_info(index).first().copied())
            .min()
    }

    fn food_runs_low(&self) -> bool {
        self.world.steward_status().first().is_some_and(|risks| risks & (1 << 4) != 0)
    }

    /// Whether the stores hold what a manor costs.
    fn manor_paid(&self) -> bool {
        let stock = self.world.stocks();
        game_core::upgrade_cost_flat(HALL, 1)
            .chunks_exact(2)
            .all(|cost| stock.get(cost[0] as usize).is_some_and(|have| *have >= cost[1]))
    }
}

const HALL: u8 = 15;

/// Something that is explained once, when it comes up.
struct Hint {
    /// How it is kept in the settings once it has been read.
    name: &'static str,
    title: &'static str,
    text: &'static str,
    point: Option<Point>,
    when: fn(&Moment) -> bool,
}

const HINTS: [Hint; 11] = [
    Hint {
        name: "time",
        title: "Building takes time",
        text: "Your builders have begun. These buttons stop the time or let it go faster; {Space} stops it too. You can choose and place buildings while the time stands still.",
        point: Some(Point::Speed),
        when: |now| now.building(),
    },
    Hint {
        name: "danger",
        title: "Bad news",
        text: "What happens in your village is written down behind the bell. A number on it says that something went wrong, or that a letter waits for your answer.",
        point: Some(Point::Bell),
        when: |now| now.grave > 0 || now.told >= 5,
    },
    Hint {
        name: "food",
        title: "Think of the winter",
        text: "The Stock page shows how long your meals will last, and what every good is made of. Farms give little in winter: look at food and firewood before it begins.",
        point: Some(Point::Tab(Pane::Stock)),
        when: |now| now.counts.n(1) >= 1 && (now.food_runs_low() || now.world.season() == 2),
    },
    Hint {
        name: "stores",
        title: "Your stores",
        text: "Up here you see your goods. There are only a few now: more appear when you can make them. Point at one to read what it is for.",
        point: Some(Point::Stores),
        when: |now| now.counts.n(1) >= 1,
    },
    Hint {
        name: "people",
        title: "Your people",
        text: "How many people you have, and how many can sleep here. Beside it: how happy they are and how many of the jobs are filled. Click a figure to read more.",
        point: Some(Point::People),
        when: |now| now.counts.n(0) >= 1,
    },
    Hint {
        name: "new",
        title: "Something new",
        text: "What you build opens new buildings, with the goods they need. They are marked \"new\" on the Build page. At its foot you can see all buildings, from hut to castle.",
        point: Some(Point::Tab(Pane::Build)),
        when: |now| now.counts.n(4) >= 1,
    },
    Hint {
        name: "map",
        title: "The way home",
        text: "You are a long way from your town hall. The small map shows the land round your village: click it to look there. Its buttons show the border, the deposits and the whole country.",
        point: Some(Point::Map),
        when: |now| now.away > 190.0,
    },
    Hint {
        name: "soldiers",
        title: "Men for the tower",
        text: "A watchtower needs archers. Build a Barracks, then train at least 5 of them on the Military page: they man the tower and defend the village.",
        point: Some(Point::Tab(Pane::Military)),
        when: |now| now.counts.n(3) >= 1 && now.counts.army == 0,
    },
    Hint {
        name: "happy",
        title: "Unhappy villagers",
        text: "Unhappy people work less and may leave. Gardens, parks and chapels cheer them up, and so do lower taxes. Click the happiness at the top to read what they think.",
        point: Some(Point::People),
        when: |now| now.counts.pop >= 14 && now.world.happiness() < 40,
    },
    Hint {
        name: "soil",
        title: "Look after the soil",
        text: "One of your fields is wearing out, and its harvest shrinks. Click the farm and set it to Rotate, so that it rests in time.",
        point: None,
        when: |now| now.soil().is_some_and(|soil| soil < 6_500),
    },
    Hint {
        name: "hall",
        title: "A grander hall",
        text: "You have what a manor costs. Click your town hall and upgrade it: that widens your border and opens new buildings. Keep the ground around it clear.",
        point: None,
        when: |now| now.counts.hall == 0 && now.counts.pop >= 18 && now.manor_paid(),
    },
];

/// Seconds without a card before a hint may come.
const PEACE: f32 = 12.0;

/// The hint whose moment it is.
fn due(read: &[String], now: &Moment) -> Option<usize> {
    HINTS.iter().position(|hint| !read.iter().any(|name| name == hint.name) && (hint.when)(now))
}

/// The first step from `step` on that still asks for something.
fn next_open(step: usize, counts: &Counts) -> usize {
    (step..STEPS.len())
        .find(|&n| !STEPS[n].done.is_some_and(|done| done(counts)))
        .unwrap_or(STEPS.len())
}

/// What the card shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Step(usize),
    Hint(usize),
    /// The first people of a village get a hand: the crown's cart, while it is on offer.
    Help,
}

impl Page {
    fn point(self) -> Option<Point> {
        match self {
            Page::Step(step) => STEPS[step].point,
            Page::Hint(hint) => HINTS[hint].point,
            Page::Help => None,
        }
    }

    /// Whether it only wants to be read.
    fn explains(self) -> bool {
        !matches!(self, Page::Step(step) if STEPS[step].done.is_some())
    }
}

/// What the card shows now, if anything.
#[derive(Resource, Default)]
pub(crate) struct Guide(Option<Page>);

impl Guide {
    pub(crate) fn is_open(&self) -> bool {
        self.0.is_some()
    }
}

/// Stops the time for a new page that wants to be read, and sets it going again after the last one.
/// The player may let it run meanwhile; a clock that stood still before stays so.
fn hold(held: &mut Option<(Page, bool)>, reading: Option<Page>, running: &mut bool) {
    if held.map(|(page, _)| page) == reading {
        return;
    }
    let ours = held.is_some_and(|(_, ours)| ours);
    *held = reading.map(|page| (page, std::mem::replace(running, false) || ours));
    if held.is_none() && ours {
        *running = true;
    }
}

/// The text with the keys as they are set and printed on this keyboard.
fn with_keys(text: &str, bindings: &std::collections::BTreeMap<String, String>) -> String {
    use KeyCode::*;
    let mut out = text.to_string();
    for (mark, key) in [
        ("{W}", KeyW),
        ("{A}", KeyA),
        ("{S}", KeyS),
        ("{D}", KeyD),
        ("{Q}", KeyQ),
        ("{E}", KeyE),
        ("{V}", KeyV),
        ("{R}", KeyR),
        ("{Space}", Space),
        ("{F9}", F9),
    ] {
        if out.contains(mark) {
            let key = crate::key_bindings::label(crate::key_bindings::assigned(bindings, key));
            out = out.replace(mark, &key);
        }
    }
    out
}

#[derive(Component)]
struct Card;

#[derive(Component, Clone, Copy, PartialEq)]
enum Words {
    Title,
    Count,
    Next,
    Skip,
    Where,
}

/// What the step says.
#[derive(Component)]
struct Lines;

#[derive(Component, Clone, Copy, PartialEq)]
enum Press {
    Next,
    Skip,
    /// Looks at a good place for the building, and takes it in hand.
    Where,
}

/// The good place that the guide has pointed out, ringed on the ground: where, and how wide.
#[derive(Resource, Default)]
pub(super) struct Spot(pub(super) Option<(Vec2, f32)>);

/// How far the first building site of a kind is, in hundredths.
fn at_work(world: &game_core::World, kind: u8) -> Option<u32> {
    let rows = world.buildings_flat();
    let sites = rows.chunks_exact(10).enumerate().filter(|(_, row)| row[0] as u8 == game_core::SITE);
    sites.map(|(index, _)| world.construction_status(index as u32)).find_map(|work| match work[..] {
        [target, _, done, total, ..] if target == u32::from(kind) => Some(done * 100 / total.max(1)),
        _ => None,
    })
}

/// A good place for a building: the nearest to the town hall where it may stand, with some room
/// left for the hall to grow.
pub(crate) fn good_spot(world: &game_core::World, kind: u8) -> Option<Vec2> {
    let reach = world.build_radius() as i32;
    let far = |&(x, z): &(i32, i32)| x * x + z * z;
    let mut places: Vec<(i32, i32)> = (-reach..=reach)
        .step_by(3)
        .flat_map(|x| (-reach..=reach).step_by(3).map(move |z| (x, z)))
        .filter(|place| far(place) >= 24 * 24)
        .collect();
    places.sort_by_key(far);
    // (-6: there, but not paid for yet)
    let (x, z) = places.into_iter().find(|&(x, z)| matches!(world.can_place(kind, x, z), 0 | -6))?;
    Some(Vec2::new(x as f32, z as f32))
}

/// How far along the guide is, as a thin line under the title.
#[derive(Component)]
struct Line;

/// The golden outline round the control that the step is about.
#[derive(Component)]
struct Pointed;

pub(super) struct TutorialPlugin;

impl Plugin for TutorialPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Spot>()
            .init_resource::<Guide>()
            .add_systems(Startup, layout)
            .add_systems(Update, ((follow, point).chain(), announce_lesson));
    }
}

fn layout(mut commands: Commands, fonts: Res<UiFonts>) {
    let gold = Color::srgb_u8(217, 181, 106);
    let button = |press: Press, text: &str, primary: bool| {
        (
            press,
            super::CoversWorld,
            Interaction::None,
            FocusPolicy::Block,
            crate::audio::ClickSound,
            BackgroundColor(if primary { super::GOLD } else { Color::srgb_u8(58, 44, 24) }),
            BorderColor::all(Color::srgb_u8(201, 162, 74)),
            Node {
                padding: UiRect::axes(Val::Px(12.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(4.0)),
                ..default()
            },
            children![(
                match press {
                    Press::Next => Words::Next,
                    Press::Skip => Words::Skip,
                    Press::Where => Words::Where,
                },
                Text::new(text),
                TextFont::from_font_size(14.0),
                TextColor(if primary { super::PAPER_INK } else { super::INK }),
            )],
        )
    };
    commands
        .spawn((
            Card,
            super::CoversWorld,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(Color::srgba_u8(29, 21, 13, 242)),
            BorderColor::all(Color::srgb_u8(201, 162, 74)),
            ZIndex(1),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(14.0),
                top: Val::Px(108.0),
                width: Val::Px(308.0),
                padding: UiRect::axes(Val::Px(14.0), Val::Px(11.0)),
                row_gap: Val::Px(8.0),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(5.0)),
                flex_direction: FlexDirection::Column,
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|card| {
            card.spawn((
                Words::Title,
                Text::new(""),
                TextFont::from_font_size(17.0).with_font(fonts.display.clone()),
                TextColor(Color::srgb_u8(255, 217, 138)),
            ));
            card.spawn((
                BackgroundColor(Color::srgb_u8(66, 52, 32)),
                Node { height: Val::Px(2.0), ..default() },
            ))
            .with_child((Line, BackgroundColor(gold), Node { height: Val::Px(2.0), ..default() }));
            card.spawn((Lines, crate::terms::said("", TextFont::from_font_size(14.5), super::PAPER)));
            card.spawn(Node {
                column_gap: Val::Px(8.0),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|row| {
                row.spawn(button(Press::Next, "Next", true));
                row.spawn(button(Press::Where, "Show me where", true));
                row.spawn(button(Press::Skip, "Skip guide", false));
                row.spawn((
                    Words::Count,
                    Text::new(""),
                    TextFont::from_font_size(12.0),
                    TextColor(Color::srgb_u8(185, 169, 130)),
                    Node { margin: UiRect::left(Val::Auto), ..default() },
                ));
            });
        });
}

/// Moves the guide on as the village grows and shows the step it is at.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn follow(
    session: Option<NonSendMut<Session>>,
    (battle, opening, close, news, time): (
        Res<crate::battle_controls::BattleControls>,
        Res<crate::opening::Opening>,
        Res<crate::close_camera::CloseCamera>,
        Option<Res<News>>,
        Res<Time<Real>>,
    ),
    mut prefs: ResMut<Prefs>,
    mut guide: ResMut<Guide>,
    (camera, scene, mut spot): (
        Option<Single<&mut crate::camera::Orbit, With<Camera3d>>>,
        Res<crate::scene::WorldScene>,
        ResMut<Spot>,
    ),
    presses: Query<(&Press, &Interaction), Changed<Interaction>>,
    mut card: Single<&mut Node, (With<Card>, Without<Press>, Without<Line>)>,
    mut buttons: Query<(&Press, &mut Node), (Without<Card>, Without<Line>)>,
    mut line: Single<&mut Node, (With<Line>, Without<Card>, Without<Press>)>,
    mut words: Query<(&Words, &mut Text)>,
    mut lines: Single<&mut crate::terms::Said, With<Lines>>,
    (mut fresh, mut drawn, mut counted, mut stood, mut held, mut quiet): (
        Local<bool>,
        Local<Option<(Page, Option<u32>, std::collections::BTreeMap<String, String>)>>,
        Local<Option<(u64, usize)>>,
        Local<Option<(Vec3, f32)>>,
        Local<Option<(Page, bool)>>,
        Local<f32>,
    ),
) {
    let mut show = |page: Option<Page>| {
        let display = if page.is_some() { Display::Flex } else { Display::None };
        if card.display != display {
            card.display = display;
        }
        if guide.0 != page {
            guide.0 = page;
        }
    };
    let Some(mut session) = session
        .filter(|session| session.is_village() && !session.is_replay() && !opening.covers())
    else {
        (*fresh, *held) = (false, None);
        return show(None);
    };
    if close.active() {
        // On foot the card is not in sight: it waits, and does not stop the time either.
        stop_or_go(&mut held, None, &mut session);
        return show(None);
    }
    let world = session.world();
    // A village that has just been founded.
    let founded = world.tick() < 5 && world.building_count() <= 1;
    let begins = founded && !std::mem::replace(&mut *fresh, founded);
    if begins && matches!(prefs.guide, Progress::New | Progress::Step(_)) {
        prefs.guide = Progress::Step(0);
        prefs.hints.clear();
        prefs.save();
    }
    let mut step = match prefs.guide {
        Progress::Step(step) => step,
        // (who finished the guide before there were hints has had them all)
        Progress::Done if !prefs.hints.is_empty() => STEPS.len(),
        _ => {
            stop_or_go(&mut held, None, &mut session);
            return show(None);
        }
    };
    let mut skipped = false;
    let mut place = false;
    let mut help = session.crown_help();
    let mut hint = drawn.as_ref().and_then(|(page, ..)| match page {
        Page::Hint(hint) => Some(*hint),
        _ => None,
    });
    for (press, interaction) in &presses {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match press {
            Press::Where => place = true,
            press if help.take().is_some() => session.answer_crown(*press == Press::Next),
            Press::Skip => skipped = true,
            Press::Next => match hint.take() {
                Some(read) => {
                    prefs.hints.push(HINTS[read].name.into());
                    prefs.save();
                    *quiet = 0.0;
                }
                None => step += 1,
            },
        }
    }
    let mut camera = camera.map(|camera| camera.into_inner());
    // The first lesson is learnt by looking around.
    if let Some(camera) = camera.as_deref().filter(|_| step == 0) {
        let (from, far) = *stood.get_or_insert((camera.goal_centre(), camera.distance()));
        if camera.goal_centre().distance(from) > 14.0 || (camera.distance() / far - 1.0).abs() > 0.25 {
            step = 1;
        }
    }
    if step != 0 {
        *stood = None;
    }
    if place && let Some(Some(Point::Card(kind))) = STEPS.get(step).map(|lesson| lesson.point) {
        match good_spot(session.world(), kind) {
            // (says what it waits for)
            _ if !session.discovery().knows(kind) => session.choose_known(kind),
            Some(at) => {
                session.choose_building(kind);
                spot.0 = Some((at, game_core::footprint(kind, 0) + 1.5));
                if let Some(camera) = camera.as_mut() {
                    camera.visit(at, 70.0, scene.ground());
                    camera.from_above();
                }
            }
            None => session.tell(
                "There is no good place for it inside your border now.".into(),
                Tone::Info,
            ),
        }
    }
    let world = session.world();
    let looks = *counted != Some((session.revision(), step));
    if looks {
        let counts = Counts::of(world);
        step = next_open(step, &counts);
        *counted = Some((session.revision(), step));
    }
    // A hint waits until the player has done what the card asked, and for a quiet moment.
    *quiet += time.delta_secs();
    if hint.is_none() && step > 0 && *quiet > PEACE && !session.is_placing() && !world.battle_active() && world.raid_warning_ticks() == 0 {
        // (it looks again only now and then)
        *quiet = PEACE - 1.0;
        let news = news.as_deref();
        hint = due(&prefs.hints, &Moment {
            counts: &Counts::of(world),
            world,
            told: news.map_or(0, News::told),
            grave: news.map_or(0, News::grave),
            // (the town hall stands in the middle)
            away: camera.as_deref().map_or(0.0, |camera| camera.goal_centre().xz().length()),
        });
    }
    let now = match step {
        _ if skipped => Progress::Skipped,
        step if step >= STEPS.len() => Progress::Done,
        step => Progress::Step(step),
    };
    if prefs.guide != now {
        prefs.guide = now;
        prefs.save();
    }
    let page = match (help.is_some(), hint, now) {
        // The battle view takes this corner of the screen.
        _ if skipped || battle.screen_open() && world.battle_active() => None,
        (true, ..) => Some(Page::Help),
        (_, Some(hint), _) => Some(Page::Hint(hint)),
        (.., Progress::Step(step)) => Some(Page::Step(step)),
        _ => None,
    };
    let alone = session.room().is_none();
    stop_or_go(&mut held, page.filter(|page| alone && page.explains()), &mut session);
    show(page);
    if spot.0.is_some() && !session.is_placing() {
        spot.0 = None;
    }
    let Some(page) = page else {
        *drawn = None;
        return;
    };
    let wanted = match page {
        Page::Step(_) => page.point().and_then(|point| match point {
            Point::Card(kind) => Some(kind),
            _ => None,
        }),
        _ => None,
    };
    let work = wanted.and_then(|kind| at_work(session.world(), kind));
    if drawn.as_ref().is_some_and(|(at, done, keys)| (*at, *done) == (page, work) && *keys == prefs.key_bindings) {
        return;
    }
    if drawn.replace((page, work, prefs.key_bindings.clone())).is_none_or(|(at, ..)| at != page) {
        spot.0 = None;
    }
    let (title, text) = match page {
        Page::Step(step) => (STEPS[step].title, STEPS[step].text.to_string()),
        Page::Hint(hint) => (HINTS[hint].title, HINTS[hint].text.to_string()),
        Page::Help => (
            "The benevolence of the crown",
            format!(
                "Your stores are running low. On your first day the crown helps you for nothing: it offers {}.",
                help.unwrap_or_default()
            ),
        ),
    };
    lines.text = match work {
        Some(share) => format!(
            "Your builders are at work: {share}%. You go on when it stands; the buttons at the top let the time go faster."
        ),
        None => with_keys(&text, &prefs.key_bindings),
    };
    let last = matches!(page, Page::Step(step) if step + 1 == STEPS.len());
    for (word, mut text) in &mut words {
        text.0 = match word {
            Words::Title => title,
            Words::Where => continue,
            Words::Skip => match page {
                Page::Help => "Not now",
                Page::Hint(_) if now == Progress::Done => "No more hints",
                _ => "Skip guide",
            },
            Words::Count => match page {
                Page::Step(step) => {
                    text.0 = format!("{} / {}", step + 1, STEPS.len());
                    continue;
                }
                _ => "",
            },
            Words::Next => match page {
                Page::Help => "Take the gift",
                Page::Hint(_) => "Got it",
                Page::Step(_) if last => "Finish",
                Page::Step(_) => "Next",
            },
        }
        .into();
    }
    line.width = Val::Percent(match page {
        Page::Step(step) => (step + 1) as f32 / STEPS.len() as f32 * 100.0,
        _ => 100.0,
    });
    let place = wanted.is_some() && work.is_none();
    for (press, mut node) in &mut buttons {
        node.display = match press {
            Press::Next if !page.explains() => Display::None,
            Press::Skip if last => Display::None,
            Press::Where if !place => Display::None,
            _ => Display::Flex,
        };
    }
}

fn stop_or_go(held: &mut Option<(Page, bool)>, reading: Option<Page>, session: &mut Session) {
    let mut running = session.is_running();
    hold(held, reading, &mut running);
    if running != session.is_running() {
        session.set_running(running);
    }
}

/// Outlines the control that the step is about; where that is not in sight, the one that leads to it.
#[allow(clippy::type_complexity)]
fn point(
    mut commands: Commands,
    menu: Res<ConstructionMenu>,
    guide: Res<Guide>,
    time: Res<Time<Real>>,
    buttons: Query<(Entity, &Action, &ComputedNode, &UiGlobalTransform, Has<ledger::Tab>)>,
    list: Query<(&ComputedNode, &UiGlobalTransform), With<PaletteEntries>>,
    help: Query<Entity, With<crate::help::HelpButton>>,
    (stores, people, bell, map): (
        Query<Entity, With<super::topbar::Treasury>>,
        Query<(Entity, &super::topbar::Explains)>,
        Query<Entity, With<super::bell::BellButton>>,
        Query<Entity, With<crate::minimap::MapArea>>,
    ),
    mut lit: Query<(Entity, &mut Outline), With<Pointed>>,
) {
    let find = |wanted: &dyn Fn(&Action, bool) -> bool| {
        buttons
            .iter()
            .find(|(_, action, node, _, tab)| wanted(action, *tab) && node.size().y > 0.0)
            .map(|(entity, ..)| entity)
    };
    let ledger_button = || find(&|action, _| matches!(action, Action::ShowLedger));
    let tab = |pane: Pane| {
        if menu.shown {
            find(&|action, tab| tab && matches!(action, Action::Pane(other) if *other == pane))
        } else {
            ledger_button()
        }
    };
    let target = guide.0.and_then(Page::point).and_then(|point| match point {
        Point::Help => help.iter().next(),
        Point::Speed => find(&|action, _| matches!(action, Action::Playback(0))),
        Point::Stores => stores.iter().next(),
        Point::People => people
            .iter()
            .find(|(_, explains)| explains.0 == super::StockStrip::Population)
            .map(|(entity, _)| entity),
        Point::Bell => bell.iter().next(),
        Point::Map => map.iter().next(),
        Point::Tab(pane) if menu.shown && menu.pane == pane => None,
        Point::Tab(pane) => tab(pane),
        Point::Card(_) if !menu.shown || menu.pane != Pane::Build => tab(Pane::Build),
        Point::Card(kind) => {
            let in_sight = |at: f32| {
                list.iter().next().is_none_or(|(node, place)| {
                    (at - place.translation.y).abs() < node.size().y * 0.5
                })
            };
            let card = buttons.iter().find(|(_, action, node, place, _)| {
                matches!(action, Action::Select(other) if *other == kind)
                    && node.size().y > 0.0
                    && in_sight(place.translation.y)
            });
            card.map(|(entity, ..)| entity).or_else(|| {
                let group = menu.definitions.get(usize::from(kind))?.cat;
                find(&|action, _| matches!(action, Action::Category(other) if *other == group))
            })
        }
    });
    let pulse = 0.68 + 0.32 * (time.elapsed_secs() * std::f32::consts::TAU / 1.4).cos();
    let colour = Color::srgba(1.0, 0.827, 0.302, pulse);
    let mut found = false;
    for (entity, mut outline) in &mut lit {
        if Some(entity) == target {
            // (only its colour: the panels need no new layout for that)
            outline.bypass_change_detection().color = colour;
            found = true;
        } else {
            commands.entity(entity).remove::<(Pointed, Outline)>();
        }
    }
    if let Some(entity) = target.filter(|_| !found) {
        commands
            .entity(entity)
            .insert((Pointed, Outline::new(Val::Px(3.0), Val::Px(1.0), colour)));
    }
}

/// Says that a chapter of the feudal rules has opened, on the day it does (main.ts `lastRealmGuideDay`).
fn announce_lesson(
    session: Option<NonSend<Session>>,
    menu: Res<ConstructionMenu>,
    prefs: Res<Prefs>,
    news: Option<ResMut<News>>,
    mut last: Local<Option<u64>>,
) {
    let (Some(session), Some(mut news)) = (session.filter(|s| s.is_village() && !s.is_replay()), news)
    else {
        *last = None;
        return;
    };
    let tick = session.world().tick();
    let day = tick / game_core::DAY + 1;
    let before = last.replace(day);
    if before != Some(day - 1) || prefs.guide == Progress::Skipped {
        return;
    }
    if let Some((title, place)) = menu.guide.opens_on(day) {
        news.say(
            format!("Day {day} · {title} is now open. See {place}, or use the question mark for help."),
            Tone::Info,
            tick,
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_moves_past_what_the_village_already_has() {
        let mut world = game_core::World::new(24_718_116_680_949, 0, -300);
        let counts = Counts::of(&world);
        // The welcome waits for Next, the farm for a farm.
        let farm = STEPS.iter().position(|lesson| lesson.point == Some(Point::Card(1))).unwrap();
        assert_eq!(next_open(0, &counts), 0);
        assert_eq!(next_open(farm, &counts), farm);
        world.cheat(3, 0, 0);
        let spot = good_spot(&world, 1).unwrap();
        assert!(world.place(1, spot.x as i32, spot.y as i32, 0) >= 0);
        for _ in 0..200 {
            world.step();
        }
        assert_eq!(next_open(farm, &Counts::of(&world)), farm + 1);
        assert_eq!(next_open(STEPS.len(), &counts), STEPS.len());
    }

    #[test]
    fn the_time_stands_still_only_while_there_is_something_to_read() {
        let (mut held, mut running) = (None, true);
        hold(&mut held, Some(Page::Step(0)), &mut running);
        assert!(!running);
        // The player sets it going again: it is not stopped twice for one page.
        running = true;
        hold(&mut held, Some(Page::Step(0)), &mut running);
        assert!(running);
        hold(&mut held, Some(Page::Hint(3)), &mut running);
        assert!(!running, "but it is for the next");
        hold(&mut held, None, &mut running);
        assert!(running);
        // A clock that the player stopped stays so.
        running = false;
        hold(&mut held, Some(Page::Hint(4)), &mut running);
        hold(&mut held, None, &mut running);
        assert!(!running);
    }

    #[test]
    fn hints_come_when_they_matter_and_only_once() {
        let mut world = game_core::World::new(24_718_116_680_949, 0, -300);
        world.set_build_time(true);
        let at = |world: &game_core::World, read: &[String], away: f32| {
            let counts = Counts::of(world);
            due(read, &Moment { counts: &counts, world, told: 0, grave: 0, away }).map(|hint| HINTS[hint].name)
        };
        assert_eq!(at(&world, &[], 0.0), None, "a new village needs no hint yet");
        assert_eq!(at(&world, &[], 400.0), Some("map"));
        world.cheat(3, 0, 0);
        let spot = good_spot(&world, 1).unwrap();
        world.place(1, spot.x as i32, spot.y as i32, 0);
        world.step();
        assert_eq!(at(&world, &[], 0.0), Some("time"));
        assert_eq!(at(&world, &["time".into()], 0.0), None);
        let mut waited = 0;
        while at(&world, &[], 0.0) == Some("time") {
            world.step();
            waited += 1;
            assert!(waited < 10_000, "the farm never gets finished");
        }
        assert_eq!(at(&world, &["time".into()], 0.0), Some("stores"));
        let mut names: Vec<_> = HINTS.iter().map(|hint| hint.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), HINTS.len());
    }

    #[test]
    fn there_is_a_place_for_the_first_buildings_on_many_maps() {
        for seed in [1337, 7, 24_718_116_680_949, 99, 2026] {
            let world = game_core::World::new(seed, 0, 0);
            for kind in [0, 1, 4, 5, 16] {
                let spot = good_spot(&world, kind);
                assert!(spot.is_some_and(|at| at.length() >= 24.0), "kind {kind} on map {seed}: {spot:?}");
            }
        }
    }

    #[test]
    fn every_step_names_a_control_that_exists_and_keys_that_are_set() {
        let menu = ConstructionMenu::for_tests();
        let mut keys = std::collections::BTreeMap::new();
        crate::key_bindings::assign(&mut keys, KeyCode::KeyV, KeyCode::KeyX);
        for text in STEPS.iter().map(|step| step.text).chain(HINTS.iter().map(|hint| hint.text)) {
            let text = with_keys(text, &keys);
            assert!(!text.contains('{') && !text.is_empty(), "{text}");
        }
        // What the guide asks for is open by then: it follows the order of the tree.
        let mut built = Vec::new();
        for step in &STEPS {
            let Some(Point::Card(kind)) = step.point else { continue };
            assert!(super::super::available(kind));
            assert!(step.text.contains(menu.name(kind)), "{}", step.text);
            for ask in crate::discovery::step_of(kind).unwrap().after {
                if let crate::discovery::Ask::Built(needed, _) = ask {
                    assert!(built.contains(needed), "{} before {}", menu.name(kind), menu.name(*needed));
                }
            }
            built.push(kind);
        }
        let stone = STEPS.iter().find(|step| step.point == Some(Point::Card(6))).unwrap();
        let stone = with_keys(stone.text, &keys);
        assert!(stone.contains(&crate::key_bindings::label(KeyCode::KeyX)));
    }
}
