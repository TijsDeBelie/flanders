//! How a game ends. The rules know two victories (the camps and lairs near the village cleared, and the crown of
//! the realm) and never end a village, whatever becomes of it. The browser says the first in one line
//! of news. Here each ending has a page: what happened, the village in numbers, and what to do next.
//! The page also says it when a village has fallen: its hall burnt out and only a handful of people left,
//! or hardly anybody and nothing to eat, for two days. (Settlers keep coming to an empty bed, so a village
//! that nobody rules never dies out: of fifteen left alone, each lost its hall between day 6 and day 42 and
//! went on with five to nine people.) Nothing is taken from the player: the game goes on behind the page
//! for whoever wants to.
#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.

use bevy::{
    prelude::*,
    ui::{FocusPolicy, UiTransform, Val2, VisualBox},
};
use game_core::{DAY, World};

use crate::{
    audio::{Sfx, Sound},
    confirm::{Confirm, ModalInput, Question},
    news::Tone,
    session::Session,
    ui_fonts::UiFonts,
};

const CREAM: Color = Color::srgb_u8(248, 236, 208);
const INK: Color = Color::srgb_u8(52, 36, 22);
const INK_SOFT: Color = Color::srgb_u8(104, 82, 57);
const WINE: Color = Color::srgb_u8(138, 32, 26);
const WINE_LIT: Color = Color::srgb_u8(170, 47, 34);
const RULE: Color = Color::srgb_u8(172, 140, 91);

/// Fewer people than this cannot keep a village.
pub(crate) const TOO_FEW: u32 = 5;
/// Fewer than this do not get over the loss of their hall by themselves.
pub(crate) const HANDFUL: u32 = 10;
/// How long it must look hopeless: time to repair the hall or to find food.
pub(crate) const GRACE: u64 = 2 * DAY;
/// Seconds the world takes to darken, and the page to come up over it.
const DARKEN: f32 = 0.9;
const RISE: f32 = 0.7;

/// What took the most people from a fallen village.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Cause {
    Hunger,
    Sickness,
    Cold,
    War,
    /// They went elsewhere: there were no beds for them.
    Departure,
    /// The hall burnt out and stayed so.
    Ashes,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum End {
    /// The player rules the realm.
    Crown,
    /// Every bandit camp and lair near the village is cleared.
    Peace,
    /// The village belongs to no lord any more: a free city.
    Free,
    Fallen(Cause),
}

/// What a village looks like to the watch, now and then.
#[derive(Clone, Copy)]
struct Look {
    tick: u64,
    king: bool,
    peace: bool,
    free: bool,
    fallen: bool,
}

impl Look {
    fn at(world: &World) -> Self {
        Self {
            tick: world.tick(),
            king: world.crown_is_king(),
            peace: world.raiders_broken(),
            free: world.town().free,
            fallen: has_fallen(world),
        }
    }
}

pub(crate) fn has_fallen(world: &World) -> bool {
    let soldiers: u32 = [world.army(), world.away(), world.queued()].iter().flatten().sum();
    if soldiers >= TOO_FEW || !world.det_flat().is_empty() {
        return false;
    }
    let starving = world.steward_status().get(1).is_some_and(|meals| *meals <= 0);
    world.population() < HANDFUL && in_ashes(world) || world.population() < TOO_FEW && soldiers == 0 && starving
}

/// A hall can burn out but never disappears, so a shell counts as lost.
fn in_ashes(world: &World) -> bool {
    matches!(world.building_health()[..], [hp, whole, ..] if hp <= whole * 0.05)
}

fn cause(world: &World) -> Cause {
    if in_ashes(world) {
        return Cause::Ashes;
    }
    let lost = world.vitals();
    let at = |index: usize| lost.get(index).copied().unwrap_or(0);
    [(at(6), Cause::Hunger), (at(5), Cause::Sickness), (at(7), Cause::Cold), (at(8), Cause::War)]
        .into_iter()
        .rev()
        .filter(|(people, _)| *people > 0)
        .max_by_key(|(people, _)| *people)
        .map_or(Cause::Departure, |(_, cause)| cause)
}

/// Notices the moment a game ends. A village that is opened with a victory behind it does not hear of
/// it again.
#[derive(Default)]
struct Watch {
    last: Option<Look>,
    /// Since when the village has been too small to live.
    failing: Option<u64>,
    /// The player has seen that page and stays.
    told: bool,
}

enum Turn {
    Crown,
    Peace,
    Free,
    Fallen,
}

impl Watch {
    fn see(&mut self, now: Look) -> Option<Turn> {
        // Started again on the same ground, or an older save.
        if self.last.is_some_and(|last| now.tick < last.tick) {
            *self = Self::default();
        }
        let last = self.last.replace(now);
        if !now.fallen {
            (self.failing, self.told) = (None, false);
        }
        if let Some(last) = last {
            if now.king && !last.king {
                return Some(Turn::Crown);
            }
            if now.peace && !last.peace {
                return Some(Turn::Peace);
            }
            if now.free && !last.free {
                return Some(Turn::Free);
            }
        }
        if now.fallen && !self.told {
            let since = *self.failing.get_or_insert(now.tick);
            if now.tick >= since + GRACE {
                self.told = true;
                return Some(Turn::Fallen);
            }
        }
        None
    }
}

#[derive(Resource, Default)]
pub(crate) struct Ending {
    /// An ending that waits for a battle to finish.
    due: Option<End>,
    open: Option<End>,
    drawn: bool,
    age: f32,
    focus: usize,
    /// The clock ran before the page stopped it.
    ran: bool,
}

impl Ending {
    pub(crate) fn announce(&mut self, end: End) {
        self.due = Some(end);
    }
}

#[derive(Component)]
struct Screen;
#[derive(Component)]
struct Page;

/// What a button of the page does.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum Deed {
    Stay,
    Again,
    Leave,
}

impl End {
    /// The buttons from left to right, the main one first.
    fn deeds(self) -> &'static [(Deed, &'static str)] {
        match self {
            Self::Crown | Self::Peace | Self::Free => &[(Deed::Stay, "Rule on"), (Deed::Leave, "To the start screen")],
            Self::Fallen(_) => &[
                (Deed::Again, "Begin again on this land"),
                (Deed::Stay, "Stay and rebuild"),
                (Deed::Leave, "To the start screen"),
            ],
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Crown => "The crown is yours",
            Self::Peace => "The land is at peace",
            Self::Free => "Your village is a free city",
            Self::Fallen(_) => "Your village has fallen",
        }
    }

    fn story(self, world: &World) -> String {
        match self {
            Self::Crown => "The king has knelt in his own hall, and the realm looks to your village now. The Crown asks \
                nothing more of you, and the royal city pays you its income every day."
                .into(),
            Self::Peace => "Every bandit camp and lair near your village is cleared, and the raiders are broken. Some may \
                still come from far away, and outlaws move back into a camp that nobody watches."
                .into(),
            Self::Free => "The bell rings over the roofs, and the golden dragon looks down on a town that no lord owns. Your judges sit \
                in your own hall, your guilds guard the walls, and the Crown asks nothing of you any more."
                .into(),
            Self::Fallen(cause) => {
                let people = match world.population() {
                    0 => "Nobody is left".into(),
                    1 => "One person is left".into(),
                    n => format!("Only {n} people are left"),
                };
                let state = if cause == Cause::Ashes { "the hall is a burnt shell" } else { "the stores are empty" };
                let why = match cause {
                    Cause::Hunger => "Hunger took the most. A farm feeds about one house: build farms before houses, and fill the stores before winter.",
                    Cause::Sickness => "Sickness took the most. A hospital with workers cures the sick before it spreads.",
                    Cause::Cold => "The cold took the most. A woodcutter and a good store of firewood carry a village through winter.",
                    Cause::War => "War took the most. A watchtower sees raiders coming, and archers in towers keep them off.",
                    Cause::Departure => "The others left. People go when there are more of them than beds.",
                    Cause::Ashes => "Nobody rebuilt it after the fire. A watchtower sees raiders coming, archers in towers keep them off, and a well helps against fire. If you stay, repair the hall first.",
                };
                format!("{people}, and {state}. {why}")
            }
        }
    }

    /// The village in six numbers.
    fn figures(self, world: &World) -> [(String, &'static str); 6] {
        let lost = world.vitals();
        let at = |index: usize| lost.get(index).copied().unwrap_or(0).to_string();
        let day = (format!("Day {}", world.tick() / DAY + 1), "of your chronicle");
        let people = world.population().to_string();
        if let Self::Fallen(_) = self {
            return [
                day,
                (people, "people left"),
                (at(6), "died of hunger"),
                (at(5), "died of sickness"),
                (at(7), "died of cold"),
                (at(8), "died in war"),
            ];
        }
        let cleared = world
            .neutrals_flat()
            .chunks_exact(4)
            .filter(|place| matches!(place[0] as u8, 2 | 3) && place[3] != 0.0)
            .count();
        [
            day,
            (people, "villagers"),
            (world.building_count().to_string(), "buildings"),
            (world.renown().to_string(), "renown"),
            (cleared.to_string(), "camps and lairs cleared"),
            (at(0), "children born here"),
        ]
    }
}

pub(crate) struct EndingPlugin;

impl Plugin for EndingPlugin {
    fn build(&self, app: &mut App) {
        // (the title screen brings it too, but not every game starts there)
        bevy::asset::embedded_asset!(app, "title/parchment.png");
        app.init_resource::<Ending>()
            .add_systems(PreUpdate, keys.in_set(ModalInput))
            .add_systems(Update, (watch, open, buttons, draw, rise).chain());
    }
}

fn watch(session: Option<NonSendMut<Session>>, mut ending: ResMut<Ending>, mut seen: Local<Watch>) {
    let Some(mut session) = session.filter(|session| session.is_village() && !session.is_replay()) else {
        return;
    };
    let world = session.world();
    // A look every quarter of a day will do; a new village on the old ground shows at once.
    let tick = world.tick();
    if seen.last.is_some_and(|last| tick >= last.tick && tick / 60 == last.tick / 60 && last.king == world.crown_is_king()) {
        return;
    }
    if seen.last.is_some_and(|last| tick < last.tick) {
        (ending.due, ending.open, ending.drawn) = (None, None, false);
    }
    match seen.see(Look::at(world)) {
        Some(Turn::Crown) => ending.announce(End::Crown),
        Some(Turn::Peace) => {
            session.report("Every bandit camp and lair near your village is cleared: the raiders are broken. You have won — but raiders still come, and the village carries on.".into(), Tone::Good);
            ending.announce(End::Peace);
        }
        // (the news of the town has told it: `Session::hear_of_town`)
        Some(Turn::Free) => ending.announce(End::Free),
        Some(Turn::Fallen) => {
            let cause = cause(world);
            session.report("Your village has fallen: too few people are left to keep it.".into(), Tone::Bad);
            ending.announce(End::Fallen(cause));
        }
        None => {}
    }
}

/// Brings the page out once nothing else needs the player.
fn open(
    session: Option<NonSendMut<Session>>,
    mut ending: ResMut<Ending>,
    mut confirm: ResMut<Confirm>,
    opening: Res<crate::opening::Opening>,
    mut sound: Option<ResMut<Sound>>,
) {
    let covers = ending.open.is_some();
    confirm.cover(covers);
    let (Some(end), Some(mut session)) = (ending.due, session) else { return };
    if covers || confirm.is_open() || opening.covers() || session.world().battle_active() {
        return;
    }
    let ran = session.is_running();
    session.set_running(false);
    *ending = Ending { open: Some(end), ran, ..default() };
    confirm.cover(true);
    if let Some(sound) = &mut sound {
        sound.play(Sfx::Bell);
        if !matches!(end, End::Fallen(_)) {
            sound.play(Sfx::Horn);
        }
    }
}

fn perform(
    deed: Deed,
    ending: &mut Ending,
    session: &mut Session,
    confirm: &mut Confirm,
    exit: &mut MessageWriter<AppExit>,
) {
    match deed {
        Deed::Stay => {
            session.set_running(ending.ran);
            *ending = Ending::default();
            confirm.cover(false);
        }
        // The page goes away by itself once the new village stands there.
        Deed::Again => match session.restart_blocker() {
            Some(why) => session.tell(why.into(), Tone::Bad),
            None => confirm.ask(Question::restart(session)),
        },
        Deed::Leave => crate::opening::leave_for_title(session, exit),
    }
}

fn keys(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut ending: ResMut<Ending>,
    session: Option<NonSendMut<Session>>,
    mut confirm: ResMut<Confirm>,
    mut exit: MessageWriter<AppExit>,
) {
    let (Some(end), Some(mut session)) = (ending.open, session) else { return };
    // A question over the page has the keys first.
    if confirm.asks() {
        return;
    }
    let deeds = end.deeds();
    let step = isize::from(keys.any_just_pressed([KeyCode::ArrowRight, KeyCode::Tab, KeyCode::ArrowDown]))
        - isize::from(keys.any_just_pressed([KeyCode::ArrowLeft, KeyCode::ArrowUp]));
    let deed = if keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) {
        Some(deeds[ending.focus.min(deeds.len() - 1)].0)
    } else {
        keys.just_pressed(KeyCode::Escape).then_some(Deed::Stay)
    };
    keys.reset_all();
    if step != 0 {
        ending.focus = (ending.focus as isize + step).rem_euclid(deeds.len() as isize) as usize;
    }
    if let Some(deed) = deed.filter(|_| ending.age > DARKEN) {
        perform(deed, &mut ending, &mut session, &mut confirm, &mut exit);
    }
}

fn buttons(
    mut ending: ResMut<Ending>,
    session: Option<NonSendMut<Session>>,
    mut confirm: ResMut<Confirm>,
    mut exit: MessageWriter<AppExit>,
    mut plates: Query<(&Deed, &Interaction, &mut BackgroundColor, &mut BorderColor, &Children)>,
    mut words: Query<&mut TextColor>,
) {
    let (Some(end), Some(mut session)) = (ending.open, session) else { return };
    let deeds = end.deeds();
    let mut chosen = None;
    for (deed, interaction, mut ground, mut edge, children) in &mut plates {
        let Some(index) = deeds.iter().position(|(other, _)| other == deed) else { continue };
        if *interaction != Interaction::None && ending.focus != index {
            ending.focus = index;
        }
        if *interaction == Interaction::Pressed && !confirm.asks() {
            chosen = Some(*deed);
        }
        let (main, lit) = (index == 0, ending.focus == index);
        let colour = match (main, lit) {
            (true, true) => WINE_LIT,
            (true, false) => WINE,
            (false, true) => RULE.with_alpha(0.35),
            (false, false) => Color::NONE,
        };
        ground.set_if_neq(BackgroundColor(colour));
        edge.set_if_neq(BorderColor::all(if lit { INK } else { RULE }));
        for child in children {
            if let Ok(mut word) = words.get_mut(*child) {
                word.set_if_neq(TextColor(if main { CREAM } else { INK }));
            }
        }
    }
    if let Some(deed) = chosen {
        perform(deed, &mut ending, &mut session, &mut confirm, &mut exit);
    }
}

fn v(share: f32) -> Val {
    Val::VMin(share)
}

fn font(size: f32) -> TextFont {
    TextFont::from_font_size(FontSize::VMin(size))
}

fn draw(
    mut commands: Commands,
    mut ending: ResMut<Ending>,
    session: Option<NonSend<Session>>,
    prefs: Res<crate::settings::Prefs>,
    fonts: Res<UiFonts>,
    server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    screens: Query<Entity, With<Screen>>,
) {
    if ending.open.is_some() == ending.drawn && ending.drawn != screens.is_empty() {
        return;
    }
    for screen in &screens {
        commands.entity(screen).despawn();
    }
    let (Some(end), Some(session)) = (ending.open, session) else {
        ending.drawn = false;
        return;
    };
    ending.drawn = true;
    let world = session.world();
    let fallen = matches!(end, End::Fallen(_));
    let flag = images.add(crate::flag::image(session.flag(), 192, 128));
    let name = crate::title::clean_name(&prefs.name);
    commands
        .spawn((
            Screen,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(Color::NONE),
            // Over everything but the yes/no question.
            GlobalZIndex(59),
            Node {
                position_type: PositionType::Absolute,
                left: Val::ZERO,
                right: Val::ZERO,
                top: Val::ZERO,
                bottom: Val::ZERO,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|screen| {
            screen
                .spawn((
                    Page,
                    ImageNode {
                        image_mode: NodeImageMode::Sliced(TextureSlicer {
                            border: BorderRect::from(72.0),
                            max_corner_scale: 1.0,
                            ..default()
                        }),
                        visual_box: VisualBox::BorderBox,
                        ..ImageNode::new(server.load(crate::title::PARCHMENT))
                    },
                    UiTransform::default(),
                    Visibility::Hidden,
                    Node {
                        width: v(98.0),
                        max_width: Val::Percent(94.0),
                        max_height: Val::Percent(94.0),
                        padding: UiRect::axes(v(8.0), v(6.0)),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: v(1.8),
                        ..default()
                    },
                ))
                .with_children(|page| {
                    page.spawn((
                        ImageNode {
                            // A fallen village's colours have faded.
                            color: if fallen { Color::srgb(0.62, 0.56, 0.5) } else { Color::WHITE },
                            ..ImageNode::new(flag)
                        },
                        BorderColor::all(if fallen { INK_SOFT } else { RULE }),
                        Node {
                            width: v(15.0),
                            height: v(10.0),
                            flex_shrink: 0.0,
                            border: UiRect::all(v(0.35)),
                            ..default()
                        },
                    ));
                    page.spawn((
                        Text::new(name),
                        font(2.6).with_font(fonts.roman.clone()),
                        TextColor(INK_SOFT),
                    ));
                    page.spawn((
                        Text::new(end.title()),
                        TextLayout::justify(Justify::Center),
                        font(6.4).with_font(fonts.display.clone()),
                        TextColor(if fallen { INK } else { WINE }),
                        Node { margin: UiRect::top(v(-1.2)), ..default() },
                    ));
                    page.spawn((
                        Text::new(end.story(world)),
                        TextLayout::justify(Justify::Center),
                        font(2.35),
                        TextColor(INK),
                        Node { max_width: v(76.0), ..default() },
                    ));
                    figures(page, end.figures(world), &fonts);
                    page.spawn(Node {
                        flex_wrap: FlexWrap::Wrap,
                        justify_content: JustifyContent::Center,
                        column_gap: v(1.4),
                        row_gap: v(1.0),
                        margin: UiRect::top(v(0.8)),
                        ..default()
                    })
                    .with_children(|row| {
                        for (deed, label) in end.deeds() {
                            row.spawn((
                                *deed,
                                Interaction::None,
                                FocusPolicy::Block,
                                crate::audio::ClickSound,
                                BackgroundColor(Color::NONE),
                                BorderColor::all(RULE),
                                Node {
                                    padding: UiRect::axes(v(2.0), v(0.9)),
                                    border: UiRect::all(Val::Px(1.0)),
                                    border_radius: BorderRadius::all(v(0.4)),
                                    ..default()
                                },
                            ))
                            .with_child((
                                Text::new(*label),
                                font(2.7).with_font(fonts.roman.clone()),
                                TextColor(INK),
                            ));
                        }
                    });
                });
        });
}

/// Two rows of three figures between thin rules.
fn figures(page: &mut ChildSpawnerCommands, figures: [(String, &'static str); 6], fonts: &UiFonts) {
    page.spawn((
        BorderColor::all(RULE),
        Node {
            width: Val::Percent(100.0),
            flex_wrap: FlexWrap::Wrap,
            row_gap: v(1.4),
            padding: UiRect::vertical(v(1.6)),
            border: UiRect::vertical(Val::Px(1.0)),
            ..default()
        },
    ))
    .with_children(|grid| {
        for (figure, label) in figures {
            grid.spawn(Node {
                width: Val::Percent(33.3),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|cell| {
                cell.spawn((
                    Text::new(figure),
                    font(3.5).with_font(fonts.roman.clone()),
                    TextColor(INK),
                ));
                cell.spawn((Text::new(label), font(1.9), TextColor(INK_SOFT)));
            });
        }
    });
}

/// The world darkens, then the page comes up.
fn rise(
    time: Res<Time<Real>>,
    mut ending: ResMut<Ending>,
    mut screen: Query<&mut BackgroundColor, With<Screen>>,
    mut page: Query<(&mut UiTransform, &mut Visibility), With<Page>>,
) {
    let whole = DARKEN + RISE;
    if ending.open.is_none() || ending.age > whole + 0.5 {
        return;
    }
    // (a slow frame, as when the page is laid out, does not skip the movement)
    ending.age += time.delta_secs().min(0.05);
    let ease = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3)
    };
    for mut ground in &mut screen {
        ground.0 = Color::srgba(0.03, 0.02, 0.01, 0.72 * ease(ending.age / DARKEN));
    }
    let up = ease((ending.age - DARKEN * 0.55) / RISE);
    for (mut transform, mut visibility) in &mut page {
        visibility.set_if_neq(if up > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
        transform.translation = Val2::new(Val::ZERO, v(110.0 * (1.0 - up)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(tick: u64) -> Look {
        Look { tick, king: false, peace: false, free: false, fallen: false }
    }

    #[test]
    fn a_victory_is_told_once_and_not_when_an_old_one_is_opened() {
        let mut watch = Watch::default();
        assert!(watch.see(look(0)).is_none());
        assert!(matches!(watch.see(Look { king: true, ..look(60) }), Some(Turn::Crown)));
        assert!(watch.see(Look { king: true, ..look(120) }).is_none());
        assert!(matches!(watch.see(Look { king: true, peace: true, ..look(180) }), Some(Turn::Peace)));
        assert!(watch.see(Look { king: true, peace: true, ..look(240) }).is_none());
        // a save of a king
        let mut watch = Watch::default();
        assert!(watch.see(Look { king: true, peace: true, ..look(900) }).is_none());
        // started again on the same ground: everything can be won again
        assert!(watch.see(look(0)).is_none());
        assert!(matches!(watch.see(Look { king: true, ..look(60) }), Some(Turn::Crown)));
        let mut watch = Watch::default();
        assert!(watch.see(Look { free: true, ..look(0) }).is_none(), "it was free when it was opened");
        let mut watch = Watch::default();
        watch.see(look(0));
        assert!(matches!(watch.see(Look { free: true, ..look(60) }), Some(Turn::Free)));
    }

    #[test]
    fn a_village_falls_after_two_days_and_can_recover() {
        let low = |tick| Look { fallen: true, ..look(tick) };
        let mut watch = Watch::default();
        assert!(watch.see(low(0)).is_none());
        assert!(watch.see(low(GRACE - 1)).is_none());
        assert!(watch.see(look(GRACE)).is_none(), "the hall was repaired in time");
        assert!(watch.see(low(GRACE + 60)).is_none());
        assert!(matches!(watch.see(low(2 * GRACE + 60)), Some(Turn::Fallen)));
        assert!(watch.see(low(9 * DAY)).is_none(), "the player stays and is left alone");
        assert!(watch.see(look(10 * DAY)).is_none());
        assert!(watch.see(low(11 * DAY)).is_none());
        assert!(matches!(watch.see(low(11 * DAY + GRACE)), Some(Turn::Fallen)), "a second time");
    }

    #[test]
    fn a_village_without_orders_loses_its_hall_and_is_told_so() {
        let mut world = World::new(1337, 0, 0);
        assert!(!has_fallen(&world), "a new village");
        let mut watch = Watch::default();
        let mut end = None;
        for _ in 0..60 * DAY / 60 {
            for _ in 0..60 {
                world.step();
            }
            if let Some(Turn::Fallen) = watch.see(Look::at(&world)) {
                end = Some(End::Fallen(cause(&world)));
                break;
            }
        }
        let end = end.expect("raiders burn a hall that nobody guards");
        assert!(world.tick() > 5 * DAY, "there is time to do something about it: day {}", world.tick() / DAY);
        let story = end.story(&world);
        assert!(story.contains("the hall is a burnt shell"), "{story}");
        assert_eq!(end.figures(&world)[1].0, world.population().to_string());
        assert_eq!(end.deeds()[0].0, Deed::Again);
    }

    #[test]
    fn every_ending_has_a_way_on() {
        let world = World::new(1337, 0, 0);
        for end in [End::Crown, End::Peace, End::Free, End::Fallen(Cause::War)] {
            assert!(end.deeds().iter().any(|(deed, _)| *deed == Deed::Stay));
            assert!(end.deeds().iter().any(|(deed, _)| *deed == Deed::Leave));
            assert!(end.story(&world).len() > 60 && !end.title().is_empty());
        }
    }
}
