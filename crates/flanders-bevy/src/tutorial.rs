#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! The guide for new players (web/src/tutorial.ts): a card that says what to do next and why, with
//! the control to use outlined in gold. A step with a condition completes by itself when the
//! village has what it asks for; one without waits for Next. The guide begins by itself in a new
//! village, can be skipped, and starts again from the settings. It stands where the goals are, which
//! come back when it ends. The day a feudal chapter opens, a notice says so.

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

struct Step {
    title: String,
    /// `{W}` stands for the key that does what W does before the player changes it.
    text: String,
    done: Option<fn(&Counts) -> bool>,
}

type Lesson = (&'static str, &'static str, Option<fn(&Counts) -> bool>, Option<Point>);

const FIRST: [Lesson; 21] = [
    (
        "Welcome to Flanders",
        "You rule a small village, and this guide takes you from a few huts to a castle. First look around: move with {W} {A} {S} {D}, turn with {Q} and {E}, and zoom with the wheel.",
        None,
        None,
    ),
    (
        "The time",
        "These buttons stop the time or let it go faster; {Space} stops it too. Left of them, under the name of the game, you read the day, the season and the hour. You can build while the time stands still.",
        None,
        Some(Point::Speed),
    ),
    (
        "Your stores",
        "Up here you see your goods. There are only a few now: more appear when you can make them. Point at one to read what it is for.",
        None,
        Some(Point::Stores),
    ),
    (
        "Grain for the table",
        "Food comes first. Pick Farm in the list on the right and click open, flat ground. {R} turns it before you put it down. Farms give less in winter.",
        Some(|c| c.n(1) >= 1),
        Some(Point::Card(1)),
    ),
    (
        "A home for new villagers",
        "Pick House and give it a place. New villagers move in while there is room for them.",
        Some(|c| c.n(0) >= 1),
        Some(Point::Card(0)),
    ),
    (
        "Your people",
        "How many people you have, and how many can sleep here. Beside it: how happy they are and how many of the jobs are filled. Click a figure to read more.",
        None,
        Some(Point::People),
    ),
    (
        "Wood",
        "Almost everything starts as wood. Build a Woodcutter next to a forest; the button below shows you a good place.",
        Some(|c| c.n(4) >= 1),
        Some(Point::Card(4)),
    ),
    (
        "Something new",
        "What you build opens new buildings, with the goods they need. They are marked \"new\" on the Build page. At its foot you read what comes next, and there you can see all buildings, from hut to castle.",
        None,
        Some(Point::Tab(Pane::Build)),
    ),
    (
        "Planks",
        "Better buildings need planks. Build a Sawmill: it saws wood into planks.",
        Some(|c| c.n(5) >= 1),
        Some(Point::Card(5)),
    ),
    (
        "The bell",
        "What happens in your village is written down behind the bell. A dot says that there is something new to read; a number, that something went wrong or that a letter waits for your answer.",
        None,
        Some(Point::Bell),
    ),
    (
        "The stock page",
        "Open the Stock page. It shows how long your meals will last, and what every good is made of. Look at food and firewood before each winter.",
        None,
        Some(Point::Tab(Pane::Stock)),
    ),
    (
        "Stone",
        "Build a Quarry right beside a stone deposit. {V} shows all the deposits on the map.",
        Some(|c| c.n(6) >= 1),
        Some(Point::Card(6)),
    ),
    (
        "The map",
        "The small map shows the land round your village; click it to look there. Its buttons show the border, the deposits and the whole country.",
        None,
        Some(Point::Map),
    ),
    (
        "Water against fire",
        "Fires will come. Build a Well: the villagers use it to put them out, and it keeps them healthy.",
        Some(|c| c.n(16) >= 1),
        Some(Point::Card(16)),
    ),
    (
        "A watchtower",
        "Raiders can come from the fourth day on. Build a Watchtower: its archers shoot at them, once you give it a garrison.",
        Some(|c| c.n(3) >= 1),
        Some(Point::Card(3)),
    ),
    (
        "A barracks",
        "Build a Barracks. This is where you train soldiers.",
        Some(|c| c.n(19) >= 1),
        Some(Point::Card(19)),
    ),
    (
        "Train archers",
        "Open the Military page and train at least 5 archers. They man the watchtower and defend the village.",
        Some(|c| c.army >= 5),
        Some(Point::Tab(Pane::Military)),
    ),
    (
        "A growing village",
        "Keep building houses and farms until you have 20 villagers. Gardens, parks and chapels keep them happy.",
        Some(|c| c.pop >= 20),
        None,
    ),
    (
        "Look after the soil",
        "Click a farm to see its soil. A field sown every season wears out: set it to Rotate to let it rest.",
        None,
        None,
    ),
    (
        "A grander hall",
        "Click your town hall and upgrade it. A better hall widens your border and opens new buildings. Keep the ground around it clear.",
        Some(|c| c.hall >= 1),
        None,
    ),
    (
        "Your village is kept",
        "Your village is saved on this computer, and the settings can keep a copy of it. Press {F9} for photo mode. To play with friends, go to the start screen and choose Play together: everybody begins there with a new village. Have a good reign!",
        None,
        None,
    ),
];

/// The first people of a village get a hand: the crown's cart, on the card while it is on offer.
const HELP: usize = usize::MAX - 1;

/// All the steps: the first half hour, the five lessons of the realm and where to look things up.
fn steps(menu: &ConstructionMenu) -> Vec<Step> {
    let first = FIRST.iter().map(|&(title, text, done, _)| Step {
        title: title.into(),
        text: text.into(),
        done,
    });
    let lessons = menu.guide.lessons().map(|(day, title, text)| Step {
        title: title.into(),
        text: format!("Day {day}. {}", text.replace('’', "'")),
        done: None,
    });
    let last = Step {
        title: "A guide you can search".into(),
        text: "Use the question mark to look up medieval terms or to read about the five days again. If you know the rules already, the Realm page can open every feudal chapter at once.".into(),
        done: None,
    };
    first.chain(lessons).chain([last]).collect()
}

/// The first step from `step` on that still asks for something.
fn next_open(steps: &[Step], step: usize, counts: &Counts) -> usize {
    (step..steps.len())
        .find(|&n| !steps[n].done.is_some_and(|done| done(counts)))
        .unwrap_or(steps.len())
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
    menu: Res<ConstructionMenu>,
    battle: Res<crate::battle_controls::BattleControls>,
    opening: Res<crate::opening::Opening>,
    mut prefs: ResMut<Prefs>,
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
    (mut fresh, mut all, mut drawn, mut counted, mut stood): (
        Local<bool>,
        Local<Vec<Step>>,
        Local<Option<(usize, Option<u32>, std::collections::BTreeMap<String, String>)>>,
        Local<Option<(u64, usize)>>,
        Local<Option<(Vec3, f32)>>,
    ),
) {
    let mut hide = || {
        if card.display != Display::None {
            card.display = Display::None;
        }
    };
    let Some(mut session) = session
        .filter(|session| session.is_village() && !session.is_replay() && !opening.covers())
    else {
        *fresh = false;
        return hide();
    };
    let world = session.world();
    // A village that has just been founded.
    let founded = world.tick() < 5 && world.building_count() <= 1;
    let begins = founded && !std::mem::replace(&mut *fresh, founded);
    if begins && matches!(prefs.guide, Progress::New | Progress::Step(1..)) {
        prefs.guide = Progress::Step(0);
        prefs.save();
    }
    let Progress::Step(saved) = prefs.guide else {
        return hide();
    };
    if all.is_empty() {
        *all = steps(&menu);
    }
    let mut step = saved;
    let mut skipped = false;
    let mut place = false;
    let mut help = session.crown_help();
    for (press, interaction) in &presses {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match press {
            Press::Where => place = true,
            press if help.take().is_some() => session.answer_crown(*press == Press::Next),
            Press::Next => step += 1,
            Press::Skip => skipped = true,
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
    if place && let Some(Some(Point::Card(kind))) = FIRST.get(step).map(|lesson| lesson.3) {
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
    if *counted != Some((session.revision(), step)) {
        step = next_open(&all, step, &Counts::of(world));
        *counted = Some((session.revision(), step));
    }
    let now = match step {
        _ if skipped => Progress::Skipped,
        step if step >= all.len() => Progress::Done,
        step => Progress::Step(step),
    };
    if prefs.guide != now {
        prefs.guide = now;
        prefs.save();
    }
    let Progress::Step(step) = now else {
        return hide();
    };
    // The battle view takes this corner of the screen.
    if battle.screen_open() && world.battle_active() {
        return hide();
    }
    if card.display != Display::Flex {
        card.display = Display::Flex;
    }
    if spot.0.is_some() && !session.is_placing() {
        spot.0 = None;
    }
    let page = if help.is_some() { HELP } else { step };
    let wanted = match FIRST.get(page) {
        Some((.., Some(Point::Card(kind)))) => Some(*kind),
        _ => None,
    };
    let work = wanted.and_then(|kind| at_work(world, kind));
    if drawn.as_ref().is_some_and(|(at, done, keys)| (*at, *done) == (page, work) && *keys == prefs.key_bindings) {
        return;
    }
    if drawn.replace((page, work, prefs.key_bindings.clone())).is_none_or(|(at, ..)| at != page) {
        spot.0 = None;
    }
    let letter = help.map(|goods| Step {
        title: "The benevolence of the crown".into(),
        text: format!(
            "Your stores are running low. On your first day the crown helps you for nothing: it offers {goods}."
        ),
        done: None,
    });
    let shown = letter.as_ref().unwrap_or(&all[step]);
    let place = wanted.is_some() && work.is_none();
    lines.text = match work {
        Some(share) => format!(
            "Your builders are at work: {share}%. You go on when it stands; the buttons at the top let the time go faster."
        ),
        None => with_keys(&shown.text, &prefs.key_bindings),
    };
    for (word, mut text) in &mut words {
        text.0 = match word {
            Words::Title => shown.title.clone(),
            Words::Where => continue,
            Words::Skip => if letter.is_some() { "Not now" } else { "Skip guide" }.into(),
            Words::Count if letter.is_some() => String::new(),
            Words::Count => format!("{} / {}", step + 1, all.len()),
            Words::Next if letter.is_some() => "Take the gift".into(),
            Words::Next => if step + 1 == all.len() { "Finish" } else { "Next" }.into(),
        };
    }
    line.width = Val::Percent((step + 1) as f32 / all.len() as f32 * 100.0);
    for (press, mut node) in &mut buttons {
        node.display = match press {
            Press::Next if shown.done.is_some() => Display::None,
            Press::Where if !place => Display::None,
            _ => Display::Flex,
        };
    }
}

/// Outlines the control that the step is about; where that is not in sight, the one that leads to it.
#[allow(clippy::type_complexity)]
fn point(
    mut commands: Commands,
    menu: Res<ConstructionMenu>,
    prefs: Res<Prefs>,
    time: Res<Time<Real>>,
    card: Single<&Node, With<Card>>,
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
    let step = match prefs.guide {
        Progress::Step(step) if card.display == Display::Flex => step,
        _ => usize::MAX,
    };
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
    // (the steps after the first ones are all looked up under the question mark)
    let target = match FIRST.get(step).map(|step| step.3) {
        _ if step == usize::MAX => None,
        None => Some(Point::Help),
        Some(point) => point,
    };
    let target = target.and_then(|point| match point {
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
        let menu = ConstructionMenu::for_tests();
        let steps = steps(&menu);
        assert_eq!(steps.len(), FIRST.len() + 6);
        let mut world = game_core::World::new(24_718_116_680_949, 0, -300);
        let counts = Counts::of(&world);
        // The welcome waits for Next, the farm for a farm.
        let farm = FIRST.iter().position(|lesson| lesson.3 == Some(Point::Card(1))).unwrap();
        assert_eq!(next_open(&steps, 0, &counts), 0);
        assert_eq!(next_open(&steps, farm, &counts), farm);
        world.cheat(3, 0, 0);
        let spot = good_spot(&world, 1).unwrap();
        assert!(world.place(1, spot.x as i32, spot.y as i32, 0) >= 0);
        for _ in 0..200 {
            world.step();
        }
        assert_eq!(next_open(&steps, farm, &Counts::of(&world)), farm + 1);
        assert_eq!(next_open(&steps, steps.len(), &counts), steps.len());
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
        for step in steps(&menu) {
            let text = with_keys(&step.text, &keys);
            assert!(!text.contains('{') && !text.is_empty(), "{text}");
        }
        for (_, text, _, point) in FIRST {
            if let Some(Point::Card(kind)) = point {
                assert!(super::super::available(kind));
                assert!(text.contains(menu.name(kind)), "{text}");
            }
        }
        // What the guide asks for is open by then: it follows the order of the tree.
        let mut built = Vec::new();
        for (.., point) in FIRST {
            if let Some(Point::Card(kind)) = point {
                let step = crate::discovery::step_of(kind).unwrap();
                for ask in step.after {
                    if let crate::discovery::Ask::Built(needed, _) = ask {
                        assert!(built.contains(needed), "{} before {}", menu.name(kind), menu.name(*needed));
                    }
                }
                built.push(kind);
            }
        }
        let stone = FIRST.iter().find(|lesson| lesson.3 == Some(Point::Card(6))).unwrap();
        let stone = with_keys(stone.1, &keys);
        assert!(stone.contains(&crate::key_bindings::label(KeyCode::KeyX)));
    }
}
