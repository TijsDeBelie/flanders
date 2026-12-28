//! The figures along the top of the screen (ui.ts `buildPills`): the stores with what they gain
//! or lose a day, all food in one, and the village's vitals. Resting on one says what is behind
//! it and rings those buildings on the map; a click opens the breakdown, and a click on the
//! number looks at the buildings one by one.

use bevy::{light::NotShadowCaster, prelude::*, ui::FocusPolicy};

use super::{
    AccessibleLabel, Action, BUILDING_ICONS, Definition, HUD_ICONS, INK, RESOURCES, Recipe,
    ConstructionMenu, icon_node, ledger::steady_rates,
};
use crate::{
    ghost::{Ring, ring_mesh},
    scene::WorldScene,
    session::Session,
    tooltip::Tip,
    ui_fonts::UiFonts,
    village_report::Flow,
};

/// The place after the resources stands for all the foods together.
pub(super) const FOOD: usize = RESOURCES.len();
/// The stores along the bar, the foods in one: what keeps people alive, what buildings are made
/// of, metal and tools, wool and cloth, and gold.
pub(super) const STORES: [&[usize]; 5] = [&[FOOD, 0, 9], &[1, 2, 3, 4], &[5, 6, 11], &[17, 18], &[7, 8]];
const BREAD: usize = 14;
const MAX_RINGS: usize = 96;
/// The people who are ill are counted from this building on, or when somebody is.
const INFIRMARY: u8 = 39;
/// The chapel among the pictures of the buildings.
const CHAPEL: usize = 17;
/// Rings stay this long after a click on a number.
const RINGS_LAST: f32 = 6.0;

/// What each resource is for (data.ts `RES`).
const HINTS: [&str; RESOURCES.len()] = [
    "Felled by woodcutters. Burned for charcoal, sawn into planks.",
    "Sawn timber for better buildings.",
    "Quarried from stone outcrops.",
    "Dirt dug from clay banks. Fired into bricks.",
    "Fired clay. Needed for grand upgrades.",
    "Mined from iron veins. Smelt it with charcoal.",
    "Smelted ingots, forged into tools.",
    "Mined from rare gold veins.",
    "Coin. Taxes, caravans and the mint bring it in.",
    "Fuel for every furnace and kiln.",
    "Feeds your villagers.",
    "Forged by the blacksmith. Needed for mines.",
    "Landed by fishing huts. Raw fish provides a meal per fish. Smoking makes it more filling.",
    "Smoked in a smokehouse. Cooked food fills half as much again as raw.",
    "Baked from grain in a bakery. Fills twice as much as raw grain.",
    "Raised in pastures or brought in by hunters. Feeds the village, or smoke it for more.",
    "Meat smoked in a smokehouse set to meat. Cooked food fills half as much again as raw.",
    "Shorn from the sheep in your pastures. Weavers make cloth of it.",
    "Woven from wool. A cloth hall sells it, and ships get more for it.",
];

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum StockStrip {
    Date,
    /// Feudal duties that wait for an answer; empty when there are none.
    Obligations,
    Resource(usize),
    /// What a store gains or loses in a day.
    Rate(usize),
    Population,
    Army,
    Happiness,
    /// Faith, over a small bar from hell to heaven.
    Faith,
    Sick,
    Workforce,
}

/// The figure whose note this node shows: the pill, and the number in it.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) struct Explains(pub(super) StockStrip);

/// A group of goods, hidden while none of them is known.
#[derive(Component)]
pub(super) struct Group(usize);

/// A dark panel at the top of the screen.
pub(super) fn panel(node: Node) -> impl Bundle {
    (
        super::CoversWorld,
        Interaction::None,
        FocusPolicy::Block,
        BackgroundColor(Color::srgba_u8(29, 22, 15, 232)),
        BorderColor::all(Color::srgb_u8(92, 73, 47)),
        Node {
            padding: UiRect::axes(Val::Px(5.0), Val::Px(4.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(4.0)),
            ..node
        },
    )
}

/// A group of goods, with a line between it and the one before.
pub(super) fn group(index: usize) -> impl Bundle {
    let first = index == 0;
    (
        Group(index),
        BorderColor::all(Color::srgb_u8(77, 61, 41)),
        Node {
            border: UiRect::left(Val::Px(if first { 0.0 } else { 1.0 })),
            margin: UiRect::left(Val::Px(if first { 0.0 } else { 3.0 })),
            padding: UiRect::left(Val::Px(if first { 0.0 } else { 3.0 })),
            ..default()
        },
    )
}

/// The box with all the goods.
#[derive(Component)]
pub(super) struct Treasury;

/// The buildings behind a store, ringed on the map.
#[derive(Component)]
pub(super) struct BehindRings;

/// The store whose buildings are looked at one by one, and which comes next.
#[derive(Default, Debug, PartialEq)]
pub(super) struct Rounds {
    store: usize,
    next: usize,
    /// Rings stay up until then, in seconds of play.
    pub(super) until: f32,
}

pub(super) fn name_of(store: usize) -> &'static str {
    RESOURCES.get(store).copied().unwrap_or("Food")
}

pub(super) fn icon_of(store: usize) -> usize {
    super::good_icon(if store == FOOD { BREAD } else { store })
}

/// The resources a store stands for, each with how filling it is: quarter meals, or one of itself.
fn parts(store: usize) -> Vec<(usize, f64)> {
    if store == FOOD {
        game_core::World::food_table()
            .chunks_exact(2)
            .map(|food| (food[0] as usize, f64::from(food[1]) / 4.0))
            .collect()
    } else {
        vec![(store, 1.0)]
    }
}

/// How much of a store there is, in meals for the food.
pub(super) fn amount(store: usize, stocks: &[i32]) -> i32 {
    parts(store)
        .iter()
        .map(|&(resource, worth)| {
            f64::from(stocks.get(resource).copied().unwrap_or(0)) * worth
        })
        .sum::<f64>()
        .floor() as i32
}

/// The steady change of each store in a day, the food last.
pub(super) fn rates(world: &game_core::World) -> Vec<i32> {
    let names = game_core::ledger_extra_names();
    let extras: Vec<&str> = names.split(',').collect();
    let mut rates = steady_rates(&world.ledger_flat(), &extras, RESOURCES.len());
    let food: f64 = parts(FOOD)
        .iter()
        .map(|&(resource, worth)| f64::from(rates[resource]) * worth)
        .sum();
    rates.push(food.round() as i32);
    rates
}

/// What brings a store in and what takes from it; meals for the food.
pub(super) fn flow_of(ledger: &[i32], store: usize) -> Flow {
    if store != FOOD {
        return crate::village_report::flow(ledger, store);
    }
    let mut all = Flow::default();
    let mut net = 0.0;
    let mut sides: [std::collections::BTreeMap<i32, f64>; 2] = Default::default();
    for (resource, worth) in parts(FOOD) {
        let flow = crate::village_report::flow(ledger, resource);
        (all.covered, all.kinds) = (flow.covered, flow.kinds);
        net += f64::from(flow.net) * worth;
        for (side, lines) in sides.iter_mut().zip([&flow.sources, &flow.sinks]) {
            for &(category, per_day) in lines {
                *side.entry(category).or_default() += f64::from(per_day) * worth;
            }
        }
    }
    let [sources, sinks] = sides.map(|side| {
        let mut lines: Vec<(i32, i32)> = side
            .into_iter()
            .map(|(category, meals)| (category, meals.round() as i32))
            .collect();
        lines.sort_by_key(|line| std::cmp::Reverse(line.1));
        lines
    });
    Flow {
        sources,
        sinks,
        net: net.round() as i32,
        ..all
    }
}

fn a_day(rate: i32) -> String {
    match rate {
        0 => "±0/day".into(),
        1.. => format!("+{rate}/day"),
        _ => format!("−{}/day", -rate),
    }
}

/// How long a store lasts while it shrinks.
fn lasts(stored: i32, rate: i32) -> Option<String> {
    (rate < 0 && stored > 0).then(|| {
        let days = f64::from(stored) / f64::from(-rate);
        if days < 0.1 {
            "less than a tenth of a day".into()
        } else if days == 1.0 {
            "about one day".into()
        } else if days < 10.0 {
            format!("about {days:.1} days")
        } else {
            format!("about {} days", days.round())
        }
    })
}

/// The buildings of one kind that make or use a store (stockhighlight.ts `KindSummary`).
#[derive(Default, Debug, PartialEq)]
struct Behind {
    kind: usize,
    per_day: i32,
    tiers: [u32; 4],
    upgradable: u32,
    idle: [u32; 5],
    /// Each building with the colour of its ring: held up, ready to be upgraded, or at work.
    buildings: Vec<(u32, [f32; 4])>,
}

const IDLE: [&str; 5] = [
    "no workers",
    "short of materials",
    "resource exhausted",
    "store full",
    "stock reserved",
];
const HELD: [f32; 4] = [1.0, 0.42, 0.23, 0.9];
const READY: [f32; 4] = [1.0, 1.0, 1.0, 0.9];
const AT_WORK: [f32; 4] = [0.62, 1.0, 0.69, 0.9];

impl Behind {
    fn count(&self) -> u32 {
        self.tiers.iter().sum()
    }

    fn line(&self, name: &str, made: bool, top: u8) -> String {
        let count = self.count();
        let mut notes = vec![if self.upgradable > 0 {
            format!("{} can be upgraded", self.upgradable)
        } else if self.tiers[usize::from(top.min(3))] == count {
            "fully upgraded".into()
        } else {
            "none affordable to upgrade yet".into()
        }];
        let idle: Vec<String> = self
            .idle
            .iter()
            .zip(IDLE)
            .filter(|(count, _)| **count > 0)
            .map(|(count, why)| format!("{count} {why}"))
            .collect();
        if !idle.is_empty() {
            notes.push(format!("idle: {}", idle.join(", ")));
        }
        let times = if count > 1 {
            format!(" × {count}")
        } else {
            String::new()
        };
        let rate = match (self.per_day, made) {
            (0, _) => "nothing now".into(),
            (rate, true) => format!("+{rate}/day"),
            (rate, false) => format!("−{rate}/day"),
        };
        format!("{name}{times}: {rate}, {}", notes.join("; "))
    }
}

/// The buildings that make (`made`) or use a store, by kind, the busiest first.
fn behind(
    world: &game_core::World,
    definitions: &[Definition],
    flow: &Flow,
    store: usize,
    made: bool,
) -> Vec<Behind> {
    let stocks = world.stocks();
    let flat = world.buildings_flat();
    let winter = world.season() == 3;
    let resources: Vec<usize> = parts(store).into_iter().map(|part| part.0).collect();
    let deals = |lines: &[(usize, i32)]| lines.iter().any(|line| resources.contains(&line.0));
    let side = |recipe: &Recipe| deals(if made { &recipe.outputs } else { &recipe.inputs });
    let lines = if made { &flow.sources } else { &flow.sinks };
    let mut found: Vec<Behind> = Vec::new();
    for (index, building) in flat.chunks_exact(10).enumerate() {
        let (kind, tier) = (building[0] as usize, building[1] as u8);
        let Some(definition) = definitions.get(kind) else {
            continue;
        };
        let per_day = lines
            .iter()
            .find(|(category, _)| *category == kind as i32)
            .map(|line| line.1);
        let meat = definition
            .alternate_recipe
            .as_ref()
            .filter(|_| world.smoke_mode(index as u32) == 1);
        let recipe = meat.or(definition.winter_recipe.as_ref().filter(|_| winter));
        let concerned = match recipe {
            Some(recipe) => side(recipe),
            None if definition.alternate_recipe.is_some() || definition.winter_recipe.is_some() => {
                deals(if made { &definition.outputs } else { &definition.inputs })
            }
            None => {
                per_day.is_some()
                    || deals(if made { &definition.outputs } else { &definition.inputs })
            }
        };
        if !concerned {
            continue;
        }
        let entry = match found.iter_mut().position(|entry| entry.kind == kind) {
            Some(at) => &mut found[at],
            None => {
                found.push(Behind {
                    kind,
                    per_day: per_day.unwrap_or(0),
                    ..default()
                });
                found.last_mut().expect("it was just added")
            }
        };
        entry.tiers[usize::from(tier.min(3))] += 1;
        let ready = tier < definition.max_tier
            && crate::upgrades::short(&crate::upgrades::cost(kind as u8, tier + 1), &stocks)
                .is_empty();
        entry.upgradable += u32::from(ready);
        let idle = if definition.jobs > 0 && building[8] == 0.0 {
            Some(0)
        } else {
            match building[6] as u8 {
                1 => Some(1),
                2 => Some(2),
                3 => Some(3),
                8 => Some(4),
                _ => None,
            }
        };
        if let Some(why) = idle {
            entry.idle[why] += 1;
        }
        let colour = if idle.is_some() {
            HELD
        } else if ready {
            READY
        } else {
            AT_WORK
        };
        entry.buildings.push((index as u32, colour));
    }
    found.sort_by_key(|entry| std::cmp::Reverse(entry.per_day));
    found
}

/// Everything a store's note says (ui.ts `tipFor`).
fn store_note(world: &game_core::World, definitions: &[Definition], store: usize) -> String {
    let stocks = world.stocks();
    let rate = rates(world)[store];
    let ledger = world.ledger_flat();
    let flow = flow_of(&ledger, store);
    let stored = amount(store, &stocks);
    let trend = if flow.covered < 30 {
        "Measuring the trend…".to_string()
    } else {
        format!("{} (steady, over the last day)", a_day(rate))
    };
    let mut lines = vec![name_of(store).to_string()];
    if store == FOOD {
        lines.push(format!("{stored} meals across all foods"));
        lines.push(super::ledger::food_reserve_text(world.food_reserve_days()));
        let kinds: Vec<String> = parts(FOOD)
            .iter()
            .map(|&(food, _)| format!("{} {}", stocks[food], RESOURCES[food].to_lowercase()))
            .collect();
        lines.push(format!("{}.", kinds.join(", ")));
    } else {
        lines.push(format!("{stored} / {} stored", world.storage()));
    }
    lines.push(trend);
    if let Some(days) = lasts(stored, rate) {
        lines.push(format!("!Runs out in {days} at this rate"));
    }
    if let Some(hint) = HINTS.get(store) {
        lines.push((*hint).into());
    }
    for (made, heading) in [
        (true, "Made by (ringed on the map)"),
        (false, "Used by"),
    ] {
        let mut rows: Vec<String> = behind(world, definitions, &flow, store, made)
            .iter()
            .map(|entry| {
                let definition = &definitions[entry.kind];
                format!("-{}", entry.line(&definition.name, made, definition.max_tier))
            })
            .collect();
        let extras = game_core::ledger_extra_names();
        let sides = if made { &flow.sources } else { &flow.sinks };
        rows.extend(sides.iter().filter(|line| line.0 >= flow.kinds).map(|line| {
            let key = extras
                .split(',')
                .nth((line.0 - flow.kinds) as usize)
                .unwrap_or("other");
            let sign = if made { line.1 } else { -line.1 };
            format!("-{}: {}", crate::village_report::extra_label(key), a_day(sign))
        }));
        if !rows.is_empty() {
            lines.push(format!("{heading}:"));
            lines.append(&mut rows);
        }
    }
    lines.push("Click for the full breakdown, or click the number to look at each building.".into());
    lines.join("\n")
}

fn note(world: &game_core::World, definitions: &[Definition], strip: StockStrip) -> String {
    match strip {
        StockStrip::Resource(store) | StockStrip::Rate(store) => {
            store_note(world, definitions, store)
        }
        // Its note never changes: see `obligations_line`.
        StockStrip::Obligations => String::new(),
        StockStrip::Date => format!(
            "The season\n{}",
            crate::village_report::winter_tip(&world.winter_numbers(), world.season())
        ),
        StockStrip::Population => {
            let ages = world.demographics();
            format!(
                "Villagers and housing\n{} children, {} adults (they do the work), {} elders, about {} couples.\nYear {}. The grain harvest is now {}% of usual.{}\nClick to find and follow villagers.",
                ages[0],
                ages[1],
                ages[2],
                ages[3],
                world.year(),
                world.grain_percent(),
                if world.warmth() {
                    ""
                } else {
                    "\n!It is freezing: no firewood!"
                }
            )
        }
        StockStrip::Army => format!(
            "Army\n{} soldiers, and {} guards who defend your towers and hall for free.",
            world.army().into_iter().sum::<u32>(),
            world.guards()
        ),
        StockStrip::Sick => "Sick villagers\nVillagers sick with plague. A hospital cures them.".into(),
        StockStrip::Happiness => "Happiness\nGardens, parks, chapels, markets and courts lift it; hunger, plague and overcrowding lower it. Happy villages grow faster and pay more tax.".into(),
        StockStrip::Faith => faith_note(world),
        StockStrip::Workforce => "Workforce\nHow many of the jobs have a worker. Click for the work overview, where you can assign villagers.".into(),
    }
}

/// Writes the note of the figure under the pointer, and again when the village changes.
pub(super) fn explain(
    session: Option<NonSend<Session>>,
    menu: Res<ConstructionMenu>,
    mut figures: Query<(&Interaction, &Explains, &mut Tip)>,
    mut seen: Local<Option<(u64, StockStrip)>>,
) {
    let Some(session) = session else { return };
    let mut over = None;
    for (interaction, explains, mut tip) in &mut figures {
        if *interaction != Interaction::Hovered {
            continue;
        }
        let now = (session.revision(), explains.0);
        over = Some(now);
        if tip.0.is_empty() || *seen != over {
            let text = note(session.world(), &menu.definitions, explains.0);
            if tip.0 != text {
                tip.0 = text;
            }
        }
    }
    *seen = over;
}

pub(super) fn spawn_rings(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        BehindRings,
        Mesh3d(meshes.add(ring_mesh(&[(Vec2::ZERO, 1.0, [0.0; 4])], &|_| None))),
        MeshMaterial3d(materials.add(StandardMaterial {
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            depth_bias: crate::ghost::NEARER,
            double_sided: true,
            cull_mode: None,
            ..default()
        })),
        NotShadowCaster,
        Transform::default(),
        Visibility::Hidden,
    ));
}

/// Rings the buildings behind the store under the pointer, or the one being looked through.
pub(super) fn ring_the_makers(
    time: Res<Time<Real>>,
    session: Option<NonSend<Session>>,
    menu: Res<ConstructionMenu>,
    scene: Res<WorldScene>,
    photo: Res<crate::photo::Photo>,
    spot: Res<super::tutorial::Spot>,
    figures: Query<(&Interaction, &Explains)>,
    mut meshes: ResMut<Assets<Mesh>>,
    rings: Single<(&Mesh3d, &mut Visibility), With<BehindRings>>,
    mut drawn: Local<Option<(u64, usize)>>,
) {
    let (mesh, mut visibility) = rings.into_inner();
    let pointed = figures.iter().find_map(|(interaction, explains)| {
        match (interaction, explains.0) {
            (Interaction::Hovered, StockStrip::Resource(store)) => Some(store),
            _ => None,
        }
    });
    // (the guide's good place, while nothing else is asked for)
    if pointed.is_none() && menu.rounds.until <= time.elapsed_secs() && !photo.on
        && let Some((at, radius)) = spot.0
    {
        if (spot.is_changed() || *visibility == Visibility::Hidden)
            && let Some(mut mesh) = meshes.get_mut(&mesh.0)
        {
            let ground = scene.ground();
            *mesh = ring_mesh(&[(at, radius, [1.0, 0.78, 0.25, 1.0])], &|at| ground.height(at));
        }
        visibility.set_if_neq(Visibility::Inherited);
        *drawn = None;
        return;
    }
    let store = pointed.or((menu.rounds.until > time.elapsed_secs()).then_some(menu.rounds.store));
    let (Some(session), Some(store)) = (session.filter(|_| !photo.on), store) else {
        visibility.set_if_neq(Visibility::Hidden);
        *drawn = None;
        return;
    };
    let now = (session.revision(), store);
    if *drawn == Some(now) {
        return;
    }
    *drawn = Some(now);
    let world = session.world();
    let flat = world.buildings_flat();
    let ground = scene.ground();
    let mut outlines: Vec<Ring> = Vec::new();
    for (index, colour) in everyone_behind(world, &menu.definitions, store) {
        let row = &flat[index as usize * 10..];
        let at = Vec2::new(row[2], row[3]) - ground.origin();
        let radius = game_core::footprint(row[0] as u8, row[1] as u8) + 1.1;
        outlines.push((at, radius, colour));
    }
    outlines.truncate(MAX_RINGS);
    if outlines.is_empty() {
        visibility.set_if_neq(Visibility::Hidden);
    } else if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
        *mesh = ring_mesh(&outlines, &|at| ground.height(at));
        visibility.set_if_neq(Visibility::Inherited);
    }
}

/// Every building that makes or uses a store, each once.
fn everyone_behind(
    world: &game_core::World,
    definitions: &[Definition],
    store: usize,
) -> Vec<(u32, [f32; 4])> {
    let flow = flow_of(&world.ledger_flat(), store);
    let mut all: Vec<(u32, [f32; 4])> = [true, false]
        .into_iter()
        .flat_map(|made| behind(world, definitions, &flow, store, made))
        .flat_map(|entry| entry.buildings)
        .collect();
    all.sort_by_key(|building| building.0);
    all.dedup_by_key(|building| building.0);
    all
}

/// Selects the next building behind a store and gives where it stands (main.ts `stockGo`).
pub(super) fn next_behind(
    rounds: &mut Rounds,
    definitions: &[Definition],
    session: &mut Session,
    store: usize,
    now: f32,
) -> Option<Vec2> {
    let all = everyone_behind(session.world(), definitions, store);
    if rounds.store != store {
        *rounds = Rounds { store, ..default() };
    }
    let index = all.get(rounds.next % all.len().max(1))?.0;
    rounds.next = (rounds.next + 1) % all.len();
    rounds.until = now + RINGS_LAST;
    session.select_index(index)
}

/// How many letters ask something of the village: an aid, a summons or a demand for service
/// (main.ts `updateHud`), from the rows `[lord, kind, …]` of `homage_inbox`.
fn obligations(inbox: &[i32]) -> String {
    let due = inbox
        .chunks_exact(4)
        .filter(|letter| matches!(letter[1], 5 | 8 | 9))
        .count();
    match due {
        0 => String::new(),
        1 => "1 feudal obligation".into(),
        _ => format!("{due} feudal obligations"),
    }
}

/// The line under the date for those letters; a click opens the neighbours' page.
pub(super) fn obligations_line() -> impl Bundle {
    (
        StockStrip::Obligations,
        Interaction::None,
        FocusPolicy::Block,
        Tip("Letters from your lord or your vassals wait for an answer. Click to read them.".into()),
        Action::NeighboursToggle,
        crate::audio::ClickSound,
    )
}

/// What makes the date explain the season, and open the Winter page.
pub(super) fn season_note() -> impl Bundle {
    (
        Interaction::None,
        FocusPolicy::Block,
        Explains(StockStrip::Date),
        Tip::default(),
        Action::Section(super::ledger::Section::Winter, true),
        crate::audio::ClickSound,
    )
}

pub(super) fn pill(
    row: &mut ChildSpawnerCommands,
    strip: StockStrip,
    fonts: &UiFonts,
    icons: &Handle<Image>,
) {
    let (icon, label, action) = match strip {
        StockStrip::Resource(store) => (icon_of(store), name_of(store), Some(Action::FlowOf(store))),
        StockStrip::Population => (HUD_ICONS, "Population and housing", Some(Action::Villagers)),
        StockStrip::Army => (HUD_ICONS + 1, "Army", None),
        StockStrip::Sick => (HUD_ICONS + 2, "Sick villagers", None),
        StockStrip::Happiness => (HUD_ICONS + 3, "Happiness", None),
        StockStrip::Faith => (CHAPEL, "Faith", Some(Action::ChurchPage)),
        StockStrip::Workforce => (
            BUILDING_ICONS + 11,
            "Workforce: share of the jobs filled",
            Some(Action::Section(super::ledger::Section::Work, true)),
        ),
        StockStrip::Date | StockStrip::Obligations | StockStrip::Rate(_) => return,
    };
    // (the goods say their names when somebody points at them: see `store_note`)
    let name = match strip {
        StockStrip::Resource(_) => None,
        StockStrip::Population => Some("People"),
        StockStrip::Workforce => Some("Jobs filled"),
        StockStrip::Sick => Some("Sick"),
        _ => Some(label),
    };
    // (the goods stand closer together: all of them fit in one row)
    let (least, side, gap, size) = if matches!(strip, StockStrip::Resource(_)) { (40.0, 1.0, 2.0, 16.5) } else { (48.0, 2.0, 3.0, 18.0) };
    let mut pill = row.spawn((
        Node {
            min_width: Val::Px(least),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            padding: UiRect::new(Val::Px(side), Val::Px(side), Val::Px(1.0), Val::Px(2.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        },
        BackgroundColor(Color::NONE),
        BorderColor::all(Color::NONE),
        AccessibleLabel(label.into()),
        Interaction::None,
        FocusPolicy::Block,
        Explains(strip),
        Tip::default(),
    ));
    if let Some(action) = action {
        pill.insert((action, crate::audio::ClickSound, super::page::Quiet));
    }
    pill.with_children(|pill| {
        pill.spawn(Node {
            column_gap: Val::Px(gap),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|pill| {
        pill.spawn(icon_node(icons, icon, size));
        let mut number = pill.spawn((
            strip,
            Text::new(""),
            TextFont::from_font_size(15.0).with_font(fonts.roman.clone()),
            TextColor(INK),
        ));
        if let StockStrip::Resource(store) = strip {
            number.insert((
                Interaction::None,
                FocusPolicy::Block,
                Explains(strip),
                Tip::default(),
                Action::NextBehind(store),
                crate::audio::ClickSound,
            ));
        }
        });
        // (under the number, where the others have their name: so all goods fit in one row)
        if let StockStrip::Resource(store) = strip {
            pill.spawn((
                StockStrip::Rate(store),
                Text::new(""),
                TextFont::from_font_size(11.0),
                TextColor(INK),
                TextLayout::no_wrap(),
                Node { min_height: Val::Px(14.0), ..default() },
            ));
        }
        // (the scale stands where the others have their name: the chapel says what it is)
        if strip == StockStrip::Faith {
            pill.spawn((
                Node { width: Val::Px(46.0), height: Val::Px(5.0), margin: UiRect::vertical(Val::Px(4.0)), border_radius: BorderRadius::all(Val::Px(2.0)), ..default() },
                super::page::heaven_and_hell(),
                children![(
                    ScaleMark,
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent(50.0),
                        top: Val::Px(-2.0),
                        width: Val::Px(3.0),
                        height: Val::Px(9.0),
                        margin: UiRect::left(Val::Px(-1.5)),
                        border_radius: BorderRadius::all(Val::Px(1.0)),
                        ..default()
                    },
                    BackgroundColor(INK),
                )],
            ));
        } else if let Some(name) = name {
            pill.spawn((
                Text::new(name),
                TextFont::from_font_size(11.0),
                TextColor(QUIET),
                TextLayout::no_wrap(),
            ));
        }
    });
}

/// Where the village is between hell and heaven, on the bar under its faith.
#[derive(Component)]
pub(super) struct ScaleMark;

pub(super) fn draw_faith(session: Option<NonSend<Session>>, mut marks: Query<&mut Node, With<ScaleMark>>) {
    let Some(session) = session else { return };
    let left = Val::Percent(super::page::along(session.world().faith().scale));
    for mut node in &mut marks {
        if node.left != left {
            node.left = left;
        }
    }
}

/// What the faith is made of, and where the village stands between heaven and hell.
fn faith_note(world: &game_core::World) -> String {
    let [chapels, priests, lands, devotion, percent, all] = world.faith_income();
    let scale = world.faith().scale;
    let stage = crate::session::faith::STAGE_NAMES[game_core::faith::stage(scale)];
    let mut lines = vec!["Faith".to_string(), format!("+{all}/day")];
    for (what, much) in [("Chapels", chapels), ("Priests at home", priests), ("Territories", lands), ("Devotion", devotion)] {
        if much > 0 {
            lines.push(format!("-{what} +{much}"));
        }
    }
    if percent != 100 {
        lines.push(format!("Of this, {percent}% counts."));
    }
    lines.push(format!("{stage} ({scale})"));
    lines.push(super::church_page::stage_words(scale).into());
    if let Some(ask) = world.faith().ask {
        let name = RESOURCES.get(usize::from(ask.res)).copied().unwrap_or("Goods").to_lowercase();
        lines.push(format!("!The Church still asks for {} {name}", ask.left()));
    }
    lines.join("\n")
}

/// How a store is doing, for its place in the bar.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Level {
    /// Gone within a day.
    Short,
    Fine,
    Full,
}

fn level(world: &game_core::World, store: usize, stored: i32, rate: i32) -> Level {
    let food = store == FOOD;
    let gone = rate < 0 && stored < -rate || food && (0.0..0.1).contains(&world.food_reserve_days());
    if gone {
        Level::Short
    } else if !food && stored >= world.storage() {
        Level::Full
    } else {
        Level::Fine
    }
}

const QUIET: Color = Color::srgb_u8(185, 169, 130);
/// Under and round a store that runs out.
const SHORT_FIELD: Color = Color::srgb_u8(86, 34, 26);
const SHORT_EDGE: Color = Color::srgb_u8(198, 92, 70);

const GAIN: Color = Color::srgb_u8(157, 201, 125);
const LOSS: Color = Color::srgb_u8(240, 138, 112);
const FULL: Color = Color::srgb_u8(232, 192, 96);

pub(super) fn update(
    session: Option<NonSend<Session>>,
    mut labels: Query<(&StockStrip, &mut Text, &mut TextColor)>,
    mut pills: Query<
        (&Explains, &mut Node, Option<&mut BackgroundColor>, Option<&mut BorderColor>),
        (Without<StockStrip>, Without<Group>),
    >,
    mut groups: Query<(&Group, &mut Node), Without<Explains>>,
    mut revision: Local<Option<u64>>,
    mut opened: Local<Option<(u64, bool)>>,
) {
    let Some(session) = session else { return };
    let discovery = session.discovery();
    // (faith is not discovered: it begins)
    let now = (discovery.revision(), session.world().faith().begun);
    if opened.replace(now) != Some(now) || session.world().sick() > 0 {
        let known_store = |store: usize| store == FOOD || discovery.knows_good(store);
        for (Group(index), mut node) in &mut groups {
            let known = STORES[*index].iter().any(|&store| known_store(store));
            // (written only when it is new: any change lays out the whole interface again, and this runs in every frame
            // while somebody is ill)
            let display = if known { Display::Flex } else { Display::None };
            if node.display != display {
                node.display = display;
            }
        }
        for (Explains(strip), mut node, ..) in &mut pills {
            let known = match strip {
                StockStrip::Resource(store) => known_store(*store),
                StockStrip::Army => discovery.knows_page(super::Pane::Military),
                StockStrip::Faith => session.world().faith().begun,
                StockStrip::Sick => discovery.knows(INFIRMARY) || session.world().sick() > 0,
                _ => true,
            };
            let display = if known { Display::Flex } else { Display::None };
            if node.display != display {
                node.display = display;
            }
        }
    }
    if *revision == Some(session.revision()) {
        return;
    }
    *revision = Some(session.revision());
    let world = session.world();
    let stocks = world.stocks();
    let rates = rates(world);
    let day = world.tick() / game_core::DAY;
    let level = |store: usize| level(world, store, amount(store, &stocks), rates[store]);
    for (Explains(strip), _, field, edge) in &mut pills {
        let (StockStrip::Resource(store), Some(mut field), Some(mut edge)) = (*strip, field, edge) else {
            continue;
        };
        let short = level(store) == Level::Short;
        field.set_if_neq(BackgroundColor(if short { SHORT_FIELD } else { Color::NONE }));
        edge.set_if_neq(BorderColor::all(if short { SHORT_EDGE } else { Color::NONE }));
    }
    for (strip, mut text, mut colour) in &mut labels {
        let (words, tint) = match *strip {
            StockStrip::Obligations => (obligations(&world.homage_inbox()), FULL),
            StockStrip::Date => {
                let minutes =
                    (crate::atmosphere::day_phase(world.tick(), 0.0) * 24.0 * 60.0) as u32;
                let date = format!(
                    "Day {} · {} · {:02}:{:02}",
                    day + 1,
                    ["Spring", "Summer", "Autumn", "Winter"][world.season() as usize],
                    minutes / 60 % 24,
                    minutes % 60
                );
                (date, INK)
            }
            StockStrip::Resource(store) => {
                let tint = if level(store) == Level::Full { FULL } else { INK };
                (amount(store, &stocks).to_string(), tint)
            }
            StockStrip::Rate(store) => match rates[store] {
                0 => (String::new(), INK),
                rate @ 1.. => (format!("+{rate}"), GAIN),
                rate => (format!("−{}", -rate), LOSS),
            },
            StockStrip::Population => {
                (format!("{}/{}", world.population(), world.capacity()), INK)
            }
            StockStrip::Army => (
                (world.army().into_iter().sum::<u32>() + world.guards()).to_string(),
                INK,
            ),
            StockStrip::Happiness => (world.happiness().to_string(), INK),
            StockStrip::Faith => (world.faith().faith.to_string(), INK),
            StockStrip::Sick => (world.sick().to_string(), INK),
            StockStrip::Workforce if world.jobs() > 0 => (format!("{}%", world.efficiency()), INK),
            StockStrip::Workforce => ("–".into(), INK),
        };
        if text.0 != words {
            text.0 = words;
        }
        colour.set_if_neq(TextColor(tint));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_letters_that_ask_for_something_are_obligations() {
        assert_eq!(obligations(&[7, 1, 0, 1]), "");
        assert_eq!(obligations(&[7, 5, 0, 1, 7, 2, 0, 2]), "1 feudal obligation");
        assert_eq!(obligations(&[7, 8, 0, 1, 9, 9, 0, 2]), "2 feudal obligations");
    }

    #[test]
    fn food_is_counted_in_meals() {
        let table = game_core::World::food_table();
        let mut stocks = vec![0; RESOURCES.len()];
        stocks[table[0] as usize] = 40;
        assert_eq!(amount(FOOD, &stocks), 40 * table[1] / 4);
        assert_eq!(amount(0, &stocks), 0);
        assert_eq!(amount(table[0] as usize, &stocks), 40);
    }

    #[test]
    fn the_flow_of_food_adds_up_its_kinds() {
        let table = game_core::World::food_table();
        let (one, other) = (table[0], table[2]);
        // A whole day of play and fifty kinds: kind 1 brings in both foods, category 50 eats one.
        let ledger = [240, 50, 0, 1, one, 8, 0, 1, other, 8, 0, 50, one, 0, 4];
        let flow = flow_of(&ledger, FOOD);
        assert_eq!(flow.sources, [(1, 2 * table[1] + 2 * table[3])]);
        assert_eq!(flow.sinks, [(50, table[1])]);
        assert_eq!(flow.net, table[1] + 2 * table[3]);
    }

    #[test]
    fn a_shrinking_store_says_how_long_it_lasts() {
        assert_eq!(lasts(100, 5), None);
        assert_eq!(lasts(100, -40).as_deref(), Some("about 2.5 days"));
        assert_eq!(lasts(100, -5).as_deref(), Some("about 20 days"));
        assert_eq!((a_day(0), a_day(-3)), ("±0/day".into(), "−3/day".into()));
    }

    #[test]
    fn a_kind_says_what_holds_it_up() {
        let farms = Behind {
            per_day: 30,
            tiers: [2, 1, 0, 0],
            idle: [1, 0, 0, 2, 0],
            ..default()
        };
        assert_eq!(
            farms.line("Farm", true, 3),
            "Farm × 3: +30/day, none affordable to upgrade yet; idle: 1 no workers, 2 store full"
        );
    }
}
