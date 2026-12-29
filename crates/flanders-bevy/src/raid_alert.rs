#![allow(deprecated)] // Interaction gives the banner and its buttons their hit areas.
//! The banner of a raid (web/src/main.ts `battleBanner`): who comes and from where while there is
//! still time, then the tally, the clock, the boss and the objective, with what you can do about
//! it on buttons.

use bevy::{prelude::*, ui::FocusPolicy};
use game_core::{
    World,
    works::{AT_DIG, SALLY_FOOT, SALLY_RIDERS},
};

use crate::{
    audio::{Sfx, Sound},
    battle_controls::BattleControls,
    battle_view::{boss_title, objective_name},
    camera::Orbit,
    construction::ConstructionMenu,
    news::Tone,
    scene::WorldScene,
    session::{Session, TICKS_PER_SECOND, works},
    settings::Prefs,
};

pub(crate) struct RaidAlertPlugin;

impl Plugin for RaidAlertPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Folded(true)).insert_resource(Choice { open: false, who: BOTH }).add_systems(Startup, layout).add_systems(
            Update,
            (announce, lent_bridges, refresh, make_room, press)
                .chain()
                .run_if(crate::close_camera::strategy_controls),
        );
    }
}

/// The banner and each of its buttons: what the pointer must not reach through.
#[derive(Component)]
pub(crate) struct RaidAlert;

#[derive(Component)]
struct Banner;

#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Act {
    Look,
    BattleView,
    Objective,
    SendArmies,
    /// Whom to send out of the gate, and at what: opens and closes the choice.
    Sally,
    /// On foot, riders, or both.
    Who,
    /// Out they go, at one of `AT_*`.
    Out(u8),
    /// Back to their posts.
    Back,
    /// Everybody at a post becomes an army of the field.
    AsArmy,
    Military,
    ManTowers,
    Resume,
    Retreat,
    /// Unfold the strip to everything there is to say, or fold it again (the browser's bell).
    Fold,
}

/// Is the banner folded to a strip? It is, until the player wants to know more.
#[derive(Resource)]
struct Folded(bool);

/// Shows all of the notice, with the choice of a sally (`--panel sally`).
pub(crate) fn unfold(world: &mut bevy::prelude::World) {
    world.insert_resource(Folded(false));
    world.insert_resource(Choice { open: true, who: BOTH });
}

/// The choice of a sally: whether it is open, and who goes (`SALLY_*`).
#[derive(Resource, Clone, Copy)]
struct Choice {
    open: bool,
    who: u8,
}

const BOTH: u8 = SALLY_FOOT | SALLY_RIDERS;

const WIDTH: f32 = 390.0;
/// Where the strip begins: beside the goals and the guide.
const LEFT: f32 = 336.0;
const RED: Color = Color::srgb_u8(115, 49, 35);
const CREAM: Color = Color::srgb_u8(253, 231, 183);
const SOFT: Color = Color::srgb_u8(236, 200, 160);
const FRIEND: Color = Color::srgb_u8(170, 222, 150);
const BUTTON: Color = Color::srgb_u8(84, 34, 24);
const HOVER: Color = Color::srgb_u8(146, 68, 48);
const GOLD: Color = Color::srgb_u8(224, 177, 58);
const RAGE: Color = Color::srgb_u8(232, 84, 46);

fn layout(mut commands: Commands) {
    commands.spawn((
        RaidAlert,
        Banner,
        Act::Look,
        Interaction::None,
        FocusPolicy::Block,
        GlobalZIndex(9),
        BackgroundColor(RED),
        BorderColor::all(Color::srgb_u8(64, 24, 16)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(108.0),
            left: Val::Px(LEFT),
            width: Val::Px(WIDTH),
            max_width: Val::Percent(44.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(4.0)),
            display: Display::None,
            ..default()
        },
    ));
}

/// The compass word for a direction on the map: +x is east, +z is south (ui/compass.ts).
pub(crate) fn compass_word(angle: f32) -> &'static str {
    const WORDS: [&str; 8] = [
        "east",
        "south-east",
        "south",
        "south-west",
        "west",
        "north-west",
        "north",
        "north-east",
    ];
    WORDS[((angle / std::f32::consts::FRAC_PI_4).round() as i32).rem_euclid(8) as usize]
}

/// "1m 20s" at normal speed.
fn arrival_time(ticks: f32) -> String {
    let seconds = (f64::from(ticks) / TICKS_PER_SECOND).ceil().max(1.0) as u32;
    if seconds >= 60 {
        format!("{}m {}s", seconds / 60, seconds % 60)
    } else {
        format!("{seconds}s")
    }
}

/// Everything the banner says; it is laid out again when this changes.
#[derive(Clone, PartialEq, Debug, Default)]
struct Facts {
    title: String,
    /// The title on the folded strip.
    brief: String,
    /// Is this the strip?
    slim: bool,
    /// Men on both sides, the clock and whose side of the fight comes first.
    tally: Option<(u32, u32, String)>,
    lines: Vec<String>,
    /// The boss: his line, his share of health in percent, and whether he is enraged.
    boss: Option<(String, i32, bool)>,
    /// The objective, and whether it is in danger.
    goal: Option<(String, bool)>,
    buttons: Vec<(Act, String)>,
}

impl Facts {
    /// With the button that folds the banner. Folded, a strip is left: who fights, how it stands,
    /// what is about to be lost, and what cannot wait.
    fn folded(mut self, folded: bool) -> Self {
        if folded {
            let urgent = |act: Act| matches!(act, Act::Look | Act::Resume | Act::Retreat | Act::Back);
            self.title = std::mem::take(&mut self.brief);
            self.lines.clear();
            self.goal = self.goal.filter(|(_, danger)| *danger);
            self.buttons.retain(|(act, _)| urgent(*act));
            self.slim = true;
        }
        self.buttons.push((Act::Fold, if folded { "More" } else { "Less" }.into()));
        self
    }
}

fn objective_line(objective: [f32; 6], deploying: bool) -> (String, bool) {
    let [kind, _, _, left, capture, lost] = objective;
    let caravan = kind != 1.0;
    let time = format!(
        "{} {}",
        arrival_time(left),
        if deploying { "after deployment" } else { "left" }
    );
    match (caravan, lost > 0.0) {
        (true, true) => (
            "Caravan lost: the raiders took the wagon. Drive them off to save the village.".into(),
            true,
        ),
        (false, true) => ("Gate lost. Drive off the raiders.".into(), true),
        (false, false) => (format!("{} · {time}", objective_name(kind)), false),
        _ if capture > 0.0 => (
            format!(
                "Raiders are taking the wagon ({}%): get soldiers next to it! · {time}",
                (capture * 100.0).round()
            ),
            true,
        ),
        _ if left > 0.0 => (
            format!("Protect the caravan · {time} · keep soldiers by the wagon"),
            false,
        ),
        _ => (
            "The wagon leaves as soon as no raider is at it".into(),
            false,
        ),
    }
}

fn objective(world: &World) -> Option<[f32; 6]> {
    let row: [f32; 6] = world.raid_objective().get(..6)?.try_into().ok()?;
    matches!(row[0], 1.0 | 2.0).then_some(row)
}

fn before_the_raid(session: &Session) -> Facts {
    let world = session.world();
    let from = compass_word(world.raid_warning_angle());
    let time = arrival_time(world.raid_warning_ticks() as f32);
    let boss = if world.raid_warning_boss() {
        " A warlord leads them."
    } else {
        ""
    };
    let paused = !session.is_running();
    let halted = if paused { " Countdown paused." } else { "" };
    let goal = objective(world);
    let briefing = match goal {
        Some([1.0, ..]) => "Hold the gate · Keep it standing until the raiders break.",
        Some(_) => {
            "Protect the caravan · Keep soldiers by the wagon until it can leave: an army camped by it guards it."
        }
        None => "Muster troops and man your towers.",
    };
    let mut buttons = vec![(Act::Look, "Look".to_string()), (Act::Military, "Military".into())];
    let ready = session.archers_for_towers();
    if ready > 0 {
        buttons.push((Act::ManTowers, format!("Man towers ({ready})")));
    }
    if paused {
        buttons.push((Act::Resume, "Resume".into()));
    }
    Facts {
        title: "Raiders approaching".into(),
        brief: format!("Raiders from the {from} in {time}"),
        lines: vec![
            format!("Raid approaching from the {from} in about {time} at 1×.{boss}{halted}"),
            briefing.into(),
        ],
        buttons,
        ..default()
    }
}

fn under_threat(world: &World) -> bool {
    world.battle_active() || world.raid_warning_ticks() > 0
}

fn boss_of(world: &World) -> Option<(u8, i32, f32, bool, bool)> {
    let row = world.battle_boss();
    let [kind, name, hp, max, phase, alive, ..] = row[..] else {
        return None;
    };
    let share = (hp.max(0.0) / max.max(1.0)).min(1.0);
    (kind >= 1.0).then_some((kind as u8, name as i32, share, phase > 0.0, alive > 0.0))
}

/// The buttons for a sally: one to open the choice, or the choice itself, or the way back.
fn sally_buttons(world: &World, choice: Choice) -> Vec<(Act, String)> {
    let [foot, riders, _, things] = world.sally_choice();
    if world.works().sally.who != 0 {
        return vec![(Act::Back, "Back to the walls".into())];
    }
    let standing: u32 = world.battle_standing().iter().sum();
    if standing == 0 {
        return Vec::new();
    }
    if !choice.open {
        return vec![(Act::Sally, format!("Sally out ({standing})"))];
    }
    let mut buttons = Vec::new();
    if foot > 0 && riders > 0 {
        buttons.push((Act::Who, works::who_goes(choice.who).into()));
    }
    if foot + riders > 0 {
        buttons.extend(works::targets(things).map(|(at, words)| (Act::Out(at), words.to_string())));
    }
    buttons.push((Act::AsArmy, "As an army".into()));
    buttons.push((Act::Sally, "Not now".into()));
    buttons
}

fn in_the_fight(session: &Session, screen_open: bool, choice: Choice) -> Facts {
    let world = session.world();
    let men = world.battle_men();
    let lair = !world.battle_lair().is_empty();
    let who = match world.battle_tag() {
        0 => "Bandits attack".to_string(),
        tag => format!("{} attacks", session.name_of_tag(tag)),
    };
    let text = if lair {
        "Your army fights in the lair. March it away to break off.".into()
    } else {
        format!("{who} from the {}.", compass_word(world.battle_angle()))
    };
    let deploying = world.battle_deploy_remaining();
    let clock = if deploying > 0.0 {
        format!("Forming up · {}s", deploying.ceil())
    } else {
        format!("{}s", world.battle_time().round())
    };
    let boss = boss_of(world).map(|(kind, name, share, enraged, alive)| {
        let percent = (share * 100.0).round() as i32;
        let state = match (alive, enraged) {
            (false, _) => "fallen".into(),
            (true, true) => format!("{percent}% · enraged"),
            (true, false) => format!("{percent}%"),
        };
        (format!("{} · {state}", boss_title(kind, name)), percent, enraged)
    });
    let goal = objective(world);
    let mut buttons = Vec::new();
    if !screen_open {
        buttons.push((Act::BattleView, "Battle view (K)".to_string()));
    }
    buttons.push((Act::Look, "Look".into()));
    if goal.is_some_and(|goal| goal[5] <= 0.0) {
        buttons.push((Act::Objective, "Find objective".into()));
    }
    if !lair {
        let armies = session.free_armies().len();
        if armies > 0 {
            buttons.push((Act::SendArmies, format!("Send armies out ({armies})")));
        }
        let sally = sally_buttons(world, choice);
        if choice.open && sally.len() > 1 {
            buttons = sally;
        } else {
            buttons.extend(sally);
        }
    }
    // (a wall that is dug under falls within a minute or two: this cannot wait)
    let dug = !lair && world.sally_choice()[3] & 1 << AT_DIG != 0;
    Facts {
        title: if lair { "Battle at the lair" } else { "Battle at your village" }.into(),
        brief: "Battle".into(),
        tally: Some((
            men.first().copied().unwrap_or(0),
            men.get(1).copied().unwrap_or(0),
            clock,
        )),
        lines: vec![text],
        boss,
        goal: goal
            .map(|goal| objective_line(goal, deploying > 0.0))
            .filter(|(_, danger)| *danger || !dug)
            .or_else(|| dug.then(|| ("They are digging under your wall!".into(), true))),
        buttons,
        ..default()
    }
}

/// Your own soldiers before a neighbour's village.
fn the_attack(session: &Session) -> Option<Facts> {
    let rival = session.attack_abroad()?;
    let world = &rival.world;
    let men = world.battle_men();
    let count = |side: usize| men.get(side).copied().unwrap_or(0);
    Some(Facts {
        title: format!("Battle at {}'s village", rival.name),
        brief: format!("Attack on {}", rival.name),
        tally: Some((
            count(1),
            count(0),
            format!("{}s", world.battle_time().round()),
        )),
        lines: vec![format!(
            "Your army attacks from the {}. You are the attacker.",
            compass_word(world.battle_angle())
        )],
        buttons: vec![(Act::Retreat, "Retreat".into())],
        ..default()
    })
}

#[derive(Default)]
struct Seen {
    warned: bool,
    fighting: bool,
    /// The quarter of a day that was looked at last.
    day: Option<u64>,
    /// The day whose word on the coming winter has been given.
    warned_day: Option<u64>,
}

/// Says so when a drawbridge goes down for an army (main.ts `stepLocal`).
fn lent_bridges(
    session: Option<NonSendMut<Session>>,
    mut seen: Local<Option<(u64, u64, Vec<usize>)>>,
) {
    const DRAWBRIDGE: f32 = 23.0;
    let Some(mut session) = session.filter(|session| session.is_village()) else {
        return;
    };
    let (seed, tick) = (session.world().map_seed(), session.world().tick());
    if seen
        .as_ref()
        .is_some_and(|(world, at, _)| (*world, *at) == (seed, tick))
    {
        return;
    }
    let lent: Vec<usize> = session
        .world()
        .buildings_flat()
        .chunks_exact(10)
        .enumerate()
        .filter(|(_, row)| row[0] == DRAWBRIDGE && matches!(row[6], 6.0 | 7.0))
        .map(|(index, _)| index)
        .collect();
    let fresh = seen.as_ref().is_some_and(|(world, _, before)| {
        *world == seed && lent.iter().any(|index| !before.contains(index))
    });
    *seen = Some((seed, tick, lent));
    if fresh {
        session.report("Lowering the drawbridge for the army".into(), Tone::Info);
    }
}

/// The news of a raid as it comes: the watch's warning, and who leads the attack.
fn announce(
    session: Option<NonSendMut<Session>>,
    window: Single<&Window>,
    prefs: Res<Prefs>,
    scene: Res<WorldScene>,
    mut sound: Option<ResMut<Sound>>,
    camera: Option<Single<&mut Orbit, With<Camera3d>>>,
    mut seen: Local<Seen>,
) {
    let Some(mut session) =
        session.filter(|session| session.is_village() && !session.is_replay())
    else {
        return;
    };
    let world = session.world();
    let fighting = world.battle_active();
    let warned = !fighting && world.raid_warning_ticks() > 0;
    let (was_warned, was_fighting) = (seen.warned, seen.fighting);
    (seen.warned, seen.fighting) = (warned, fighting);
    // The coming winter moves slowly: a look every quarter of a day will do.
    if seen.day != Some(world.tick() / 60) {
        seen.day = Some(world.tick() / 60);
        let season_day = world.tick() / game_core::DAY % 10 + 1;
        let today = world.tick() / game_core::DAY;
        let winter = (seen.warned_day.replace(today) != Some(today))
            .then(|| {
                crate::village_report::winter_warning(
                    &world.winter_numbers(),
                    world.season(),
                    season_day,
                )
            })
            .flatten();
        if let Some((words, short)) = winter {
            session.report(words, if short { Tone::Bad } else { Tone::Info });
        }
    }
    let world = session.world();
    if warned && !was_warned && world.raid_spotted() {
        let from = compass_word(world.raid_warning_angle());
        let centre = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
        let source = match world.raid_source()[..] {
            [x, z] => format!(
                " They set out from the bandit camp {} paces away: clear it and the raids come less often.",
                Vec2::new(x, z).distance(centre).round()
            ),
            _ => String::new(),
        };
        session.report(
            format!(
                "Your watchtower sights bandits gathering to attack your village from the {from}.{source}"
            ),
            Tone::Bad,
        );
        if let Some(sound) = &mut sound {
            sound.play(Sfx::Warhorn);
        }
        // (in a room the clock is everybody's: the villages would drift apart in time)
        if prefs.pause_for_raids && window.focused && session.room().is_none() {
            session.set_running(false);
        }
    }
    if fighting && !was_fighting {
        let world = session.world();
        let lair = !world.battle_lair().is_empty();
        let told = boss_of(world).map(|(kind, name, ..)| {
            let title = boss_title(kind, name);
            if lair {
                (format!("Your army enters the lair of {title}."), Tone::Info)
            } else {
                let from = compass_word(world.battle_angle());
                let text = format!("{title}, rides on your village from the {from}!");
                (text, Tone::Bad)
            }
        });
        let boss_lair = lair && told.is_some();
        if (boss_lair || (prefs.jump_to_raiders && window.focused))
            && let Some(camera) = camera
        {
            look(&mut camera.into_inner(), &scene, attackers(world));
        }
        if let Some((text, tone)) = told {
            session.report(text, tone);
        }
    }
}

fn look(camera: &mut Orbit, scene: &WorldScene, target: Vec2) {
    let ground = scene.ground();
    let at = target - ground.origin();
    let y = ground.height_afar(at).unwrap_or(0.0).max(0.0);
    camera.recenter(Vec3::new(at.x, y, at.y));
}

/// Where to look for the attackers (defence.ts `foeTarget`): the middle of the living ones, or
/// where they form up, or the way they come from.
fn attackers(world: &World) -> Vec2 {
    if let [x, z, ..] = world.battle_lair()[..] {
        return Vec2::new(x, z);
    }
    let foes: Vec<Vec2> = world
        .battle_units_flat()
        .chunks_exact(14)
        .filter(|unit| unit[0] == 1.0 && unit[6] > 0.0)
        .map(|unit| Vec2::new(unit[2], unit[3]))
        .collect();
    if !foes.is_empty() {
        return foes.iter().sum::<Vec2>() / foes.len() as f32;
    }
    if let [x, z, ..] = world.battle_spawn()[..] {
        return Vec2::new(x, z);
    }
    let angle = if world.battle_active() {
        world.battle_angle()
    } else {
        world.raid_warning_angle()
    };
    let centre = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
    centre + Vec2::from_angle(angle) * world.raid_distance(angle)
}

fn refresh(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    battle: Res<BattleControls>,
    (folded, choice): (Res<Folded>, Res<Choice>),
    photo: Res<crate::photo::Photo>,
    banner: Single<(Entity, &mut Node), With<Banner>>,
    mut shown: Local<Option<Facts>>,
) {
    let (entity, mut node) = banner.into_inner();
    let facts = session
        .filter(|session| session.is_village() && !session.is_replay() && !photo.on)
        .and_then(|session| {
            let world = session.world();
            if world.battle_active() {
                Some(in_the_fight(&session, battle.screen_open(), *choice))
            } else {
                (world.raid_warning_ticks() > 0 && world.raid_spotted())
                    .then(|| before_the_raid(&session))
                    .or_else(|| the_attack(&session))
            }
        })
        .map(|facts| facts.folded(folded.0));
    if *shown == facts {
        return;
    }
    node.display = if facts.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    node.width = if folded.0 {
        Val::Auto
    } else {
        Val::Px(WIDTH)
    };
    commands.entity(entity).despawn_children();
    if let Some(facts) = &facts {
        commands
            .entity(entity)
            .with_children(|banner| lay_out(banner, facts));
    }
    *shown = facts;
}

/// Where the battle's panels stand at the foot of the window, `window` interface pixels wide:
/// their left edge and width, between the minimap and the ledger.
fn dock(window: f32) -> (f32, f32) {
    const MINIMAP: f32 = 216.0;
    const LEDGER: f32 = 393.0;
    const WIDEST: f32 = 660.0;
    let room = (window - MINIMAP - LEDGER).max(300.0);
    let width = room.min(WIDEST);
    ((MINIMAP + (room - width) / 2.0).round(), width.round())
}

/// Keeps the battle's panels clear of each other. The company bar and the battle orders stand on
/// each other at the foot, as in the browser's battle panel. The banner hangs under the top bar, or
/// tops that stack while the battle view fills the top. The notices come beside the ledger, under
/// the bell, and under the banner where the window is too narrow for both.
#[allow(clippy::type_complexity)]
fn make_room(
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
    ui_scale: Res<UiScale>,
    battle: Res<BattleControls>,
    mut bar: Query<(&mut Node, &ComputedNode), With<crate::companies::Bar>>,
    mut orders: Query<
        (&mut Node, &ComputedNode),
        (
            With<crate::battle_controls::OrdersHud>,
            Without<crate::companies::Bar>,
        ),
    >,
    mut banner: Single<
        (&mut Node, &ComputedNode),
        (
            With<Banner>,
            Without<crate::companies::Bar>,
            Without<crate::battle_controls::OrdersHud>,
        ),
    >,
    mut medal: Query<
        (&mut Node, &ComputedNode),
        (
            With<crate::achievements::BannerPlate>,
            Without<Banner>,
            Without<crate::companies::Bar>,
            Without<crate::battle_controls::OrdersHud>,
        ),
    >,
    (menu, bell): (Res<ConstructionMenu>, Res<crate::construction::bell::Bell>),
    mut notices: Single<
        &mut Node,
        (
            With<crate::news::NoticeStack>,
            Without<crate::achievements::BannerPlate>,
            Without<Banner>,
            Without<crate::companies::Bar>,
            Without<crate::battle_controls::OrdersHud>,
        ),
    >,
) {
    const UNDER_THE_BAR: f32 = 108.0;
    const FOOT: f32 = 14.0;
    const BETWEEN: f32 = 6.0;
    let size_of = |size: &ComputedNode| size.size() * size.inverse_scale_factor;
    let (left, width) = dock(window.width() / ui_scale.0);
    let mut foot = FOOT;
    for (mut node, size) in bar.iter_mut().chain(orders.iter_mut()) {
        if node.display == Display::None {
            continue;
        }
        let place = (Val::Px(left), Val::Px(width), Val::Px(foot.round()));
        if (node.left, node.max_width, node.bottom) != place {
            (node.left, node.max_width, node.bottom) = place;
        }
        foot += size_of(size).y + BETWEEN;
    }

    let (node, size) = &mut *banner;
    let size = size_of(size);
    let shown = node.display != Display::None;
    let place = if battle.screen_open() {
        let left = (left + (width - size.x) / 2.0).round();
        (Val::Px(left), Val::Auto, Val::Px(foot.round()))
    } else {
        (Val::Px(LEFT), Val::Px(UNDER_THE_BAR), Val::Auto)
    };
    if (node.left, node.top, node.bottom) != place {
        (node.left, node.top, node.bottom) = place;
    }
    let right = crate::construction::bell::notices_right(&menu, &bell);
    let column = window.width() / ui_scale.0 - right - crate::news::COLUMN;
    let beside = !shown || battle.screen_open() || LEFT + size.x + BETWEEN <= column;
    let mut below = UNDER_THE_BAR + if beside { 0.0 } else { size.y + BETWEEN };
    for (mut node, size) in &mut medal {
        let place = (Val::Px(right), Val::Px(below.round()));
        if (node.right, node.top) != place {
            (node.right, node.top) = place;
        }
        below += size_of(size).y + BETWEEN;
    }
    let place = (Val::Px(right), Val::Px(below.round()));
    if (notices.right, notices.top) != place {
        (notices.right, notices.top) = place;
    }
}

fn words(parent: &mut ChildSpawnerCommands, text: &str, size: f32, colour: Color) {
    parent.spawn((
        Text::new(text),
        TextFont::from_font_size(size),
        TextColor(colour),
    ));
}

fn lay_out(banner: &mut ChildSpawnerCommands, facts: &Facts) {
    let large = if facts.slim { 15.5 } else { 18.0 };
    banner
        .spawn(Node {
            column_gap: Val::Px(12.0),
            align_items: if facts.slim { AlignItems::Center } else { AlignItems::Baseline },
            flex_wrap: if facts.slim { FlexWrap::NoWrap } else { FlexWrap::Wrap },
            ..default()
        })
        .with_children(|head| {
            words(head, &facts.title, large, CREAM);
            if let Some((ours, theirs, clock)) = &facts.tally {
                head.spawn((
                    Text::new(ours.to_string()),
                    TextFont::from_font_size(large),
                    TextColor(FRIEND),
                ))
                .with_children(|tally| {
                    for (text, size, colour) in [
                        (" vs ".to_string(), 14.0, SOFT),
                        (theirs.to_string(), large, Color::srgb_u8(255, 160, 130)),
                        (format!("  ·  {clock}"), 14.0, SOFT),
                    ] {
                        tally.spawn((
                            TextSpan::new(text),
                            TextFont::from_font_size(size),
                            TextColor(colour),
                        ));
                    }
                });
            }
            if facts.slim {
                head.spawn(Node { column_gap: Val::Px(5.0), ..default() })
                    .with_children(|row| buttons(row, facts));
            }
        });
    for line in &facts.lines {
        words(banner, line, 14.0, SOFT);
    }
    if let Some((line, percent, enraged)) = &facts.boss {
        words(banner, line, if facts.slim { 13.0 } else { 14.0 }, CREAM);
        banner
            .spawn((
                Node {
                    height: Val::Px(if facts.slim { 5.0 } else { 7.0 }),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(Color::srgb_u8(42, 14, 10)),
                BorderColor::all(Color::srgba_u8(0, 0, 0, 170)),
            ))
            .with_child((
                Node {
                    width: Val::Percent(*percent as f32),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(if *enraged { RAGE } else { GOLD }),
            ));
    }
    if let Some((line, danger)) = &facts.goal {
        let colour = if *danger { Color::srgb_u8(255, 170, 130) } else { CREAM };
        words(banner, line, if facts.slim { 13.0 } else { 14.0 }, colour);
    }
    if !facts.slim {
        banner
            .spawn(Node {
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(6.0),
                row_gap: Val::Px(5.0),
                margin: UiRect::top(Val::Px(3.0)),
                ..default()
            })
            .with_children(|row| buttons(row, facts));
    }
}

fn buttons(row: &mut ChildSpawnerCommands, facts: &Facts) {
    let (size, high) = if facts.slim { (13.0, 2.0) } else { (14.0, 4.0) };
    for (act, label) in &facts.buttons {
        row.spawn((
            RaidAlert,
            *act,
            Interaction::None,
            FocusPolicy::Block,
            crate::audio::ClickSound,
            BackgroundColor(BUTTON),
            BorderColor::all(Color::srgb_u8(176, 104, 72)),
            Node {
                padding: UiRect::axes(Val::Px(8.0), Val::Px(high)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                flex_shrink: 0.0,
                ..default()
            },
        ))
        .with_child((
            Text::new(label),
            TextFont::from_font_size(size),
            TextColor(CREAM),
        ));
    }
}

#[allow(clippy::type_complexity)]
fn press(
    session: Option<NonSendMut<Session>>,
    (mut folded, mut choice): (ResMut<Folded>, ResMut<Choice>),
    mut menu: ResMut<ConstructionMenu>,
    mut battle: ResMut<BattleControls>,
    scene: Res<WorldScene>,
    camera: Option<Single<&mut Orbit, With<Camera3d>>>,
    mut tracking: ResMut<crate::foe_arrow::Tracking>,
    mut buttons: Query<
        (&Act, &Interaction, &mut BackgroundColor, Has<Banner>),
        Changed<Interaction>,
    >,
) {
    let Some(mut session) = session else { return };
    let mut camera = camera.map(Single::into_inner);
    for (act, interaction, mut colour, banner) in &mut buttons {
        if !banner {
            colour.0 = if *interaction == Interaction::None {
                BUTTON
            } else {
                HOVER
            };
        }
        if *interaction != Interaction::Pressed {
            continue;
        }
        match act {
            // An attack abroad is out of sight.
            Act::Look if session.attack_abroad().is_some() && !under_threat(session.world()) => {}
            // the camera goes to the attackers and stays with them for a while
            Act::Look if crate::foe_arrow::attacked(session.world()) => tracking.begin(),
            Act::Look | Act::Objective => {
                let goal = objective(session.world())
                    .filter(|_| *act == Act::Objective || !session.world().battle_active())
                    .map(|goal| Vec2::new(goal[1], goal[2]));
                let target = goal.unwrap_or_else(|| attackers(session.world()));
                if let Some(camera) = camera.as_deref_mut() {
                    look(camera, &scene, target);
                }
            }
            Act::BattleView => battle.open_screen(),
            Act::SendArmies => {
                let armies = session.free_armies();
                session.defend_with(&armies);
            }
            Act::Sally => choice.open = !choice.open,
            Act::Who => {
                choice.who = match choice.who {
                    BOTH => SALLY_FOOT,
                    SALLY_FOOT => SALLY_RIDERS,
                    _ => BOTH,
                }
            }
            Act::Out(at) => {
                choice.open = false;
                let [foot, riders, ..] = session.world().sally_choice();
                let who = if foot > 0 && riders > 0 { choice.who } else if riders > 0 { SALLY_RIDERS } else { SALLY_FOOT };
                session.sally_at(who, *at);
            }
            Act::Back => session.sally_at(0, 0),
            Act::AsArmy => {
                choice.open = false;
                if let Some(army) = session.sally() {
                    menu.select_armies(&mut session, &[army], false, false);
                }
            }
            Act::Military => menu.open_military(&mut session),
            Act::ManTowers => session.man_towers(),
            Act::Resume => session.set_running(true),
            Act::Retreat => session.retreat_abroad(),
            Act::Fold => folded.0 = !folded.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    #[test]
    fn the_battle_panels_stay_between_the_minimap_and_the_ledger() {
        for window in [1024.0, 1280.0, 1536.0, 1920.0, 2560.0] {
            let (left, width) = dock(window);
            assert!(left >= 216.0 && left + width <= window - 392.0, "{window}");
            assert!((300.0..=660.0).contains(&width));
        }
        // No room at all: still wide enough to use.
        assert_eq!(dock(500.0), (216.0, 300.0));
    }

    #[test]
    fn a_folded_banner_is_a_strip_with_what_cannot_wait() {
        let facts = Facts {
            title: "Battle at your village".into(),
            brief: "Battle".into(),
            tally: Some((34, 8, "6s".into())),
            lines: vec!["Bandits attack from the south.".into()],
            goal: Some(("The gate holds".into(), false)),
            buttons: vec![(Act::Look, "Look".into()), (Act::Military, "Military".into()), (Act::Resume, "Resume".into())],
            ..default()
        };
        let open = facts.clone().folded(false);
        assert_eq!(open.buttons.last(), Some(&(Act::Fold, "Less".to_string())));
        assert_eq!((&open.title, &open.lines), (&facts.title, &facts.lines));
        let strip = facts.clone().folded(true);
        assert_eq!((strip.title.as_str(), &strip.tally), ("Battle", &facts.tally));
        assert!(strip.lines.is_empty() && strip.goal.is_none());
        let acts: Vec<Act> = strip.buttons.iter().map(|(act, _)| *act).collect();
        assert_eq!(acts, [Act::Look, Act::Resume, Act::Fold]);
        let lost = Facts { goal: Some(("Gate lost".into(), true)), ..facts }.folded(true);
        assert!(lost.goal.is_some(), "what is being lost is said on the strip too");
    }

    #[test]
    fn directions_have_the_browsers_words() {
        assert_eq!(compass_word(0.0), "east");
        assert_eq!(compass_word(PI / 2.0), "south");
        assert_eq!(compass_word(-PI / 2.0), "north");
        assert_eq!(compass_word(-3.0 * PI / 4.0), "north-west");
        assert_eq!(compass_word(PI), "west");
    }

    #[test]
    fn times_are_told_at_normal_speed() {
        assert_eq!(arrival_time(0.0), "1s");
        assert_eq!(arrival_time(20.0), "40s");
        assert_eq!(arrival_time(45.0), "1m 30s");
    }

    #[test]
    fn an_objective_says_how_it_stands() {
        let gate = objective_line([1.0, 0.0, 0.0, 20.0, 0.0, 0.0], true);
        assert_eq!(gate, ("Hold the gate · 40s after deployment".into(), false));
        let wagon = objective_line([2.0, 0.0, 0.0, 20.0, 0.4, 0.0], false);
        assert!(wagon.0.starts_with("Raiders are taking the wagon (40%)") && wagon.1);
        assert!(objective_line([1.0, 0.0, 0.0, 0.0, 0.0, 1.0], false).1);
    }
}
