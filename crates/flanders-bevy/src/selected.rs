//! The Selected page of a standing building, as the browser's `updateSelection`: what it is,
//! its condition, what it does (production, workers, garrison, field, gate), then Repair,
//! Upgrade and Demolish with their costs. The page is rebuilt only when something it says
//! changes; the condition and production bars move every frame without a rebuild.
#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.

use std::collections::BTreeMap;

use bevy::{prelude::*, ui::FocusPolicy};

use super::{
    Action, CATEGORIES, ConstructionMenu, PAPER_EDGE, PAPER_INK, WorkerOrder,
    icon_node, ledger, wild_page,
};
use crate::{session::Session, terms::said, ui_fonts::UiFonts, village_report};

const PAPER_2: Color = Color::srgb_u8(228, 213, 176);
const GOLD: Color = Color::srgb_u8(217, 181, 106);
const GOLD_SOFT: Color = Color::srgb_u8(234, 205, 140);
const BAD: Color = super::BAD_INK;
pub(super) const GOLD_EDGE: Color = Color::srgb_u8(150, 112, 44);
const GOOD: Color = Color::srgb_u8(63, 122, 46);
const FADED: Color = Color::srgba_u8(56, 40, 26, 110);

/// The browser's `STATUS` (data.ts): what a workplace is doing.
const STATUS: [&str; 10] = [
    "Working",
    "Waiting for materials",
    "Resource exhausted",
    "Storage full",
    "Idle",
    "Drawn up",
    "Lowered for an army",
    "Deposit dormant",
    "Waiting for stock above reserve",
    "Its guild is not at work",
];

impl ConstructionMenu {
    /// What the note beside the pointer says of a building of ours: its name, what it is doing
    /// and how far it helps.
    pub(crate) fn pointed_words(
        &self,
        session: &Session,
        key: crate::session::BuildingKey,
    ) -> Option<String> {
        let world = session.world();
        let (index, tier) = session.find_building(key)?;
        let flat = world.buildings_flat();
        let row = &flat[index as usize * 10..];
        let definition = self.definitions.get(usize::from(key.kind))?;
        let mut facts = vec![definition.name.clone()];
        let status = row[6] as u8;
        let work = world.construction_status(index);
        if let [_, to, done, total, ..] = work[..] {
            let share = done * 100 / total.max(1);
            facts.push(if row[0] as u8 == game_core::SITE {
                format!("being built, {share}%")
            } else {
                format!("becoming a {}, {share}%", village_report::tier_name(key.kind, to as u8))
            });
        } else if let Some(raised) = world.drawbridge_raised(index) {
            facts.push(drawbridge_state(raised, status).to_lowercase());
        } else {
            if definition.cycle > 0 {
                facts.push(STATUS.get(usize::from(status))?.to_lowercase());
            }
            if definition.jobs > 0 {
                let hands = definition.jobs * (u32::from(tier) + 1);
                facts.push(format!("{} of {hands} workers", row[8]));
            }
            if definition.housing > 0 {
                facts.push(format!("{} of {} villagers", row[9], game_core::beds_of(key.kind, tier)));
            }
            facts.extend(crate::reach::words(world, index, key.kind, tier));
            facts.extend(soil_words(&world.field_info(index), world.season() == 3));
        }
        Some(format!("{}\n{}", village_report::tier_name(key.kind, tier), facts.join(" · ")))
    }
}

/// How rich a farm's soil is, and what it does now; winter gives it more rest.
fn soil_words(field: &[i32], winter: bool) -> Option<String> {
    let &[soil, _, resting] = field else { return None };
    Some(match (resting != 0, winter) {
        (false, _) => format!("soil {soil}% rich"),
        (true, false) => format!("soil {soil}% rich, at rest"),
        (true, true) => format!("soil {soil}% rich, at rest (twice as good in winter)"),
    })
}

/// Why a drawbridge stands as it does, from its `status` (main.ts, defence.ts `DB_*`).
fn drawbridge_state(raised: bool, status: u8) -> &'static str {
    match (raised, status) {
        (true, 5) => "Raised",
        (true, _) => "Raised for the raid",
        (false, 8) => "Lowered by your order",
        (false, 6 | 7) => "Lowered for the army",
        (false, _) => "Lowered",
    }
}

const TOWER: u8 = 3;
const KEEP: u8 = 26;
const FIELD: u8 = 1;
const GATE: u8 = 22;
const HOUSE: u8 = 0;
const WALL: u8 = 2;
const TOWN_HALL: u8 = 15;
const ROAD: u8 = 37;
const LIBRARY: u8 = 51;
const BARRACKS: u8 = 19;
const BUILDERS_YARD: u8 = 20;
const MANOR: u8 = 27;
const PIGSTY: u8 = 39;
const PASTURE: u8 = 40;
const BRIDGE: u8 = 38;
const MARKET: u8 = 28;
const STABLE: u8 = 47;
const FORESTER: u8 = 48;
const EMBASSY: u8 = 49;
const STOREHOUSE: u8 = 25;

/// Tower and keep garrison orders, as the browser's `gar+`, `gar-`, `garfill`, `garempty`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum GarrisonOrder {
    More,
    Fewer,
    Fill,
    Empty,
}

/// The page under a building's title.
#[derive(Component)]
pub(super) struct Details;

/// The eyebrow over the title: "Category · Tier 1 of 4", or "Ruins".
#[derive(Component)]
pub(super) struct Eyebrow;

#[derive(Component)]
pub(super) struct HealthFill;

#[derive(Component)]
pub(super) struct CycleFill;

/// A gold button: the one main action of its section, as the browser's `.primary`.
#[derive(Component)]
pub(super) struct GoldStyle;

pub(super) fn eyebrow(panel: &mut ChildSpawnerCommands) {
    panel.spawn((
        Eyebrow,
        Text::new(""),
        TextFont::from_font_size(12.0),
        TextColor(ledger::INK_SOFT),
        Node {
            margin: UiRect::bottom(Val::Px(-4.0)),
            ..default()
        },
    ));
}

pub(super) fn layout(panel: &mut ChildSpawnerCommands) {
    panel.spawn((
        Details,
        Node {
            display: Display::None,
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(10.0),
            ..default()
        },
    ));
}

/// Everything the page shows, gathered once: the page is redrawn when this changes.
#[derive(PartialEq, Default, Clone, Debug)]
pub(super) struct Facts {
    index: u32,
    kind: u8,
    tier: u8,
    max_tier: u8,
    health: (i32, i32),
    burning: bool,
    status: u8,
    staff: u32,
    residents: u32,
    workforce: Option<[i32; 5]>,
    totals: (u32, u32, u32),
    garrison: Option<(u32, u32, u32)>,
    field: Option<(i32, i32, bool)>,
    smoke: i32,
    /// `work_pace`: upgrades, road and crew in percent.
    pace: Vec<u32>,
    winter: bool,
    gate: Option<bool>,
    /// A drawbridge: is it drawn up, and why it stands as it does.
    drawbridge: Option<(bool, &'static str)>,
    wall_run: Option<(usize, bool)>,
    wall_brush: Option<crate::walls::WallBrush>,
    wall_undo: bool,
    road: bool,
    /// The stretch of road: its pieces, whether it reaches the castle, its poorest surface.
    road_stretch: Option<(usize, bool, u8)>,
    kingdom_roads: Option<KingdomRoads>,
    repair: Option<Vec<(usize, i32, bool)>>,
    upgrade: Option<Upgrade>,
    /// A house's needs of the village: (what, the village has it, only for the next tier).
    house_needs: Vec<(&'static str, bool, bool)>,
    construction: Option<[u32; 5]>,
    battle: bool,
    refund: String,
    notice: &'static str,
    /// The town hall's realm: `realm_flat`, and the focus in force (name, effect).
    realm: Option<(Vec<i32>, Option<(String, String)>)>,
    /// The territories that it holds, at the town hall.
    land: Option<Vec<super::territory_page::Holding>>,
    /// The rally point: which (0 barracks, 1 castle), where, and whether the player chose it.
    rally: Option<(u8, i32, i32, bool)>,
    /// The Library's studies.
    library: Option<Vec<super::army_menu::LibraryRow>>,
    /// Design options: built, the tier it needs reached, what blocks it (`option_blocker`), price.
    options: Vec<(bool, bool, i32, Vec<(usize, i32, bool)>)>,
    /// How far it reaches, in words.
    reach: Vec<String>,
    problems: Vec<Problem>,
    /// Short of nothing, but the batch has not begun.
    ready: bool,
    /// The deposit it works: (how full in percent, dormant, headline, detail).
    deposit: Option<(i32, bool, String, String)>,
    /// A bridge's length.
    span: Option<i32>,
    /// Horses, parties and how fast they travel: figures over their labels.
    travel: Vec<(String, &'static str)>,
    /// The embassy's parties and caravans: out now and at most.
    parties: Option<[u32; 4]>,
    /// The cities with a hall at the embassy.
    halls: Vec<String>,
    /// The tournament, at the stable.
    tourney: Option<Tournament>,
    /// The prison: who sit in it, how many can, and the chance that a thief is caught.
    prison: Option<(usize, usize, i32)>,
    /// The barracks' lord: none yet, or (name, `hero_flat`).
    hero: Option<Option<(String, Vec<u32>)>>,
}

type MaterialCost = Vec<(usize, i32, bool)>;

#[derive(PartialEq, Clone, Debug)]
enum Tournament {
    /// It is being held, there.
    Held(Option<Vec2>),
    Ready,
    /// So many days until the next.
    Rest(u64),
    Refused(&'static str),
}

fn tournament(session: &Session, lists: &crate::tourney::Lists, origin: Vec2) -> Tournament {
    let world = session.world();
    match session.tourney_blocked() {
        _ if world.tourney().is_some() => Tournament::Held(lists.middle().map(|at| at - origin)),
        None => Tournament::Ready,
        Some(_) if world.tourney_refusal() == -20 => Tournament::Rest(world.tourney_wait()),
        Some(why) => Tournament::Refused(why),
    }
}

/// Why a workplace stands still, and what can be done about it (main.ts
/// `productionProblemsHtml`).
#[derive(PartialEq, Clone, Debug)]
struct Problem {
    text: String,
    /// Buildings that make what is missing: the kind, its name, and one that stands already.
    suppliers: Vec<(u8, String, Option<u32>)>,
    remedy: Remedy,
}

#[derive(PartialEq, Clone, Copy, Debug)]
enum Remedy {
    None,
    Reserves,
    Storage(usize),
    Workers,
}

fn problems(world: &game_core::World, index: u32, definitions: &[super::Definition]) -> Vec<Problem> {
    let flat = world.buildings_flat();
    world
        .production_problems_flat(index)
        .chunks_exact(4)
        .map(|problem| {
            let (reason, needed) = (problem[0], problem[2]);
            let resource = problem[1].max(0) as usize;
            let has = problem[3].max(0);
            let what = super::RESOURCES.get(resource).copied().unwrap_or("").to_lowercase();
            let text = match reason {
                1 => format!("Needs {needed} {what} per batch. {has} stored, {} short.", needed - has),
                2 => format!("Needs {needed} {what} above the reserve. {has} available to spend."),
                3 => format!("Needs room for {needed} {what}. {has} storage space remains."),
                4 => "Production is paused. Assign workers or choose Auto to resume.".into(),
                5 => "No workers available for production. Check worker assignments in the work overview.".into(),
                6 => "This field is resting to restore its soil. Choose Always sow to resume immediately.".into(),
                7 => "No usable deposit nearby. Check the deposit or build beside another vein.".into(),
                8 => "The deposit is dormant. Production resumes when it has regrown.".into(),
                9 => "No road to the castle: it works at half pace. Lay a road from this building's node to the castle (or to a road that reaches it).".into(),
                10 => "Its guild does not work today: a strike, or a day of rest. See the page of the town (Realm tab).".into(),
                11 => "The cloth is kept for the ships. The page of the town (Realm tab) lets the hall sell it.".into(),
                _ => String::new(),
            };
            let makes = |definition: &&super::Definition| {
                let other = definition.alternate_recipe.iter().flat_map(|recipe| &recipe.outputs);
                definition.outputs.iter().chain(other).any(|(made, _)| *made == resource)
            };
            let suppliers = if matches!(reason, 1 | 2) {
                definitions
                    .iter()
                    .filter(makes)
                    .map(|definition| {
                        let stands = flat
                            .chunks_exact(10)
                            .position(|building| building[0] as u8 == definition.id);
                        (definition.id, definition.name.clone(), stands.map(|at| at as u32))
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let remedy = match reason {
                2 => Remedy::Reserves,
                3 => Remedy::Storage(resource),
                4 | 5 => Remedy::Workers,
                _ => Remedy::None,
            };
            Problem { text, suppliers, remedy }
        })
        .filter(|problem| !problem.text.is_empty())
        .collect()
}

/// What a mine's or quarry's deposit holds (web/src/depositinfo.ts `depositPanel`).
fn deposit(row: &[f32]) -> Option<(i32, bool, String, String)> {
    const WAKES_AT: i32 = 15;
    let &[_, left, most, asleep, per_day] = row else {
        return None;
    };
    let fill = if most > 0.0 {
        (left * 100.0 / most).round().clamp(0.0, 100.0) as i32
    } else {
        0
    };
    if asleep == 1.0 {
        return Some((
            fill,
            true,
            format!("Dormant, regrowing: {fill}%"),
            format!("The deposit is used up and rests. It wakes at {WAKES_AT}% and work starts again by itself; it recovers faster when nobody works it."),
        ));
    }
    let days = left / per_day;
    let lasts = match days {
        ..1.0 => "under a day".into(),
        ..10.0 => format!("{days:.1} days"),
        _ => format!("{} days", days.round()),
    };
    let detail = if per_day > 0.0 {
        format!("Empty in about {lasts} at the present rate ({} a day). It slowly regrows, and rests when used up.", per_day.round())
    } else {
        "It slowly regrows, and rests when used up.".into()
    };
    Some((fill, false, format!("{} / {most} left", left.round()), detail))
}

/// What stands between a building and its next tier.
#[derive(PartialEq, Default, Clone, Debug)]
struct Upgrade {
    cost: crate::upgrades::Cost,
    short: crate::upgrades::Cost,
    /// When the stores have what is missing, at today's rates.
    wait: Option<String>,
    /// What a house still needs of the village.
    needs: Vec<&'static str>,
    /// Buildings standing where the bigger one would go.
    in_the_way: usize,
    /// Buildings of the same kind and tier, this one too.
    alike: usize,
}

impl Upgrade {
    /// Why it cannot be done now, in a few words for the button.
    fn refusal(&self, battle: bool, burning: bool) -> Option<String> {
        if battle {
            Some("Available after the battle".into())
        } else if burning {
            Some("Put the fire out first".into())
        } else if !self.needs.is_empty() {
            Some("The village lacks what it needs".into())
        } else if self.in_the_way > 0 {
            Some("No room to grow".into())
        } else if !self.short.is_empty() {
            Some(format!("Short of {}", amounts_text(&self.short, "")))
        } else {
            None
        }
    }
}

/// Several buildings chosen together.
#[derive(PartialEq, Default, Clone, Debug)]
pub(super) struct GroupFacts {
    /// What goes up: how many, from which tier and to which.
    moves: Vec<(usize, String, String)>,
    names: String,
    count: usize,
    plan: crate::upgrades::Plan,
    raise: crate::upgrades::Raise,
    ramparts: usize,
    rampart_cost: crate::upgrades::Cost,
    rampart_short: crate::upgrades::Cost,
    battle: bool,
}

#[derive(PartialEq, Clone, Debug)]
struct KingdomRoads {
    counts: Vec<u32>,
    surfaces: Vec<(u8, MaterialCost)>,
    designs: Vec<RoadDesign>,
}

/// A design along every road of the kingdom: how many pieces have it, the surface it needs, and
/// what the pieces that may still get it cost.
#[derive(PartialEq, Clone, Debug)]
struct RoadDesign {
    name: String,
    have: u32,
    needs: Option<u8>,
    cost: MaterialCost,
}

fn resurfacing_cost(tiers: &[u8], target: u8, stocks: &[i32]) -> MaterialCost {
    let mut total = BTreeMap::new();
    for &tier in tiers.iter().filter(|&&tier| tier < target) {
        for pair in game_core::road_resurface_cost_flat(tier, target).chunks_exact(2) {
            *total.entry(pair[0] as usize).or_insert(0) += pair[1];
        }
    }
    total
        .into_iter()
        .map(|(resource, amount)| (resource, amount, stocks[resource] >= amount))
        .collect()
}

fn costs(flat: &[i32], stocks: &[i32]) -> MaterialCost {
    flat.chunks_exact(2)
        .map(|pair| {
            let resource = pair[0] as usize;
            (
                resource,
                pair[1],
                stocks.get(resource).copied().unwrap_or(0) >= pair[1],
            )
        })
        .collect()
}

/// An upgrade's price against the stores, and how long until they have what is missing.
fn priced(
    world: &game_core::World,
    cost: crate::upgrades::Cost,
    stocks: &[i32],
) -> Upgrade {
    let short = crate::upgrades::short(&cost, stocks);
    let wait = (!short.is_empty())
        .then(|| {
            let names = game_core::ledger_extra_names();
            let extras: Vec<&str> = names.split(',').collect();
            let rates = ledger::steady_rates(&world.ledger_flat(), &extras, stocks.len());
            crate::upgrades::days_until(&short, &rates).map(crate::upgrades::wait_text)
        })
        .flatten();
    Upgrade {
        cost,
        short,
        wait,
        ..default()
    }
}

fn gather(
    session: &Session,
    choices: &super::village_choices::Definitions,
    definitions: &[super::Definition],
    index: u32,
    tier: u8,
    max_tier: u8,
) -> Option<Facts> {
    let world = session.world();
    let buildings = world.buildings_flat();
    let row = buildings.get(index as usize * 10..index as usize * 10 + 10)?;
    let kind = world.planned_kind(index)?;
    let construction = world.construction_status(index).try_into().ok();
    let health = world.building_health();
    let hp = health.get(index as usize * 3..index as usize * 3 + 3)?;
    let burning = hp[2] > 0.0;
    let stocks = world.stocks();
    let battle = world.battle_active();
    let totals = village_report::Totals::parse(&world.staffing_totals());
    let field = world.field_info(index);
    Some(Facts {
        index,
        kind,
        tier,
        max_tier,
        health: (hp[0].ceil() as i32, hp[1].round() as i32),
        burning,
        status: row[6] as u8,
        staff: row[8] as u32,
        residents: row[9] as u32,
        workforce: session.workforce(index),
        totals: (totals.workers, totals.jobs, totals.promised),
        garrison: (matches!(kind, TOWER | KEEP) || (kind == 2 && tier >= 2)).then(|| {
            (
                world
                    .garrison_flat()
                    .get(index as usize)
                    .copied()
                    .unwrap_or(0),
                world.garrison_cap(index),
                world.army().get(1).copied().unwrap_or(0),
            )
        }),
        field: (kind == FIELD && field.len() == 3)
            .then(|| (field[0] / 100, field[1], field[2] == 1)),
        smoke: world.smoke_mode(index),
        pace: world.work_pace(index),
        winter: world.season() == 3,
        gate: (kind == GATE).then(|| tier >= 2 && world.gates_shut_flat().contains(&index)),
        drawbridge: world
            .drawbridge_raised(index)
            .map(|raised| (raised, drawbridge_state(raised, row[6] as u8))),
        wall_run: None,
        wall_brush: session.wall_brush(),
        wall_undo: session.can_undo_wall_stroke(),
        road: world
            .road_access_flat()
            .get(index as usize)
            .is_none_or(|&access| access != 0),
        road_stretch: None,
        kingdom_roads: None,
        repair: (hp[0] < hp[1] * 0.995 && !burning)
            .then(|| costs(&world.repair_cost(index), &stocks)),
        upgrade: (tier < max_tier && construction.is_none()).then(|| {
            let cost = crate::upgrades::cost(kind, tier + 1);
            Upgrade {
                needs: if kind == HOUSE {
                    crate::upgrades::missing_needs(&world.house_needs(), tier + 1)
                } else {
                    Vec::new()
                },
                in_the_way: world.upgrade_blockers(index).len(),
                alike: session.alike(index, tier).len(),
                ..priced(world, cost, &stocks)
            }
        }),
        house_needs: if kind == HOUSE {
            crate::upgrades::needs_so_far(&world.house_needs(), tier)
        } else {
            Vec::new()
        },
        construction,
        battle,
        refund: session.demolition_tip().unwrap_or_default(),
        notice: session.building_notice(),
        land: (kind == TOWN_HALL).then(|| super::territory_page::holdings(world)),
        realm: (kind == TOWN_HALL).then(|| {
            let realm = world.realm_flat();
            let focus = realm
                .get(8)
                .filter(|&&focus| focus > 0)
                .and_then(|&focus| choices.focus(focus as usize))
                .map(|(name, effect)| (name.to_string(), effect.to_string()));
            (realm, focus)
        }),
        library: None,
        options: Vec::new(),
        reach: crate::reach::words(world, index, kind, tier),
        problems: problems(world, index, definitions),
        ready: matches!(row[6] as u8, 1 | 8),
        deposit: deposit(&world.building_deposit(index)),
        span: (kind == BRIDGE)
            .then(|| {
                world
                    .bridge_spans_flat()
                    .chunks_exact(10)
                    .find(|span| span[0] as u32 == index)
                    .map(|span| span[4].round() as i32)
            })
            .flatten(),
        travel: match kind {
            STABLE => vec![
                (format!("{}%", world.caravan_speed_percent()), "Caravans"),
                (format!("{}%", world.journey_speed_percent(3)), "Riders"),
                (format!("{}%", world.cavalry_speed_percent()), "Knights"),
            ],
            EMBASSY => [
                (6, "Caravans"),
                (3, "Envoys"),
                (0, "Treaties"),
                (4, "Weddings"),
                (5, "Heralds"),
            ]
            .map(|(party, name)| (format!("{}%", world.journey_speed_percent(party)), name))
            .to_vec(),
            _ => Vec::new(),
        },
        parties: (kind == EMBASSY)
            .then(|| world.party_limits().try_into().ok())
            .flatten(),
        halls: if kind == EMBASSY { session.neighbour_names() } else { Vec::new() },
        tourney: None,
        prison: (kind == game_core::PRISON).then(|| (world.crime().prisoners.len(), world.cells() as usize, world.catch_chance() as i32)),
        hero: (kind == BARRACKS).then(|| {
            let hero = world.hero_flat();
            (hero.len() >= 4).then(|| (world.hero_name(), hero))
        }),
        rally: match (kind, tier) {
            (BARRACKS, _) => Some(0),
            (TOWN_HALL, 3..) => Some(1),
            _ => None,
        }
        .and_then(|which| {
            let (at, mine) = session.rally(which)?;
            Some((which, at.x.round() as i32, at.y.round() as i32, mine))
        }),
    })
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update_details(
    mut commands: Commands,
    menu: Res<ConstructionMenu>,
    session: Option<NonSend<Session>>,
    fonts: Res<UiFonts>,
    atlas: Option<Res<ledger::IconAtlas>>,
    choices: Res<super::village_choices::Definitions>,
    details: Option<
        Single<(Entity, &mut Node), (With<Details>, Without<HealthFill>, Without<CycleFill>)>,
    >,
    mut eyebrow: Query<&mut Text, With<Eyebrow>>,
    mut health_bars: Query<
        (&mut Node, &mut BackgroundColor),
        (With<HealthFill>, Without<CycleFill>),
    >,
    mut cycle_bars: Query<&mut Node, (With<CycleFill>, Without<HealthFill>)>,
    mut seen: Local<Option<Facts>>,
    mut roads_read: Local<Option<(u64, u32, &'static str)>>,
    mut group_seen: Local<Option<GroupFacts>>,
    mut place_seen: Local<Option<wild_page::PlaceFacts>>,
    mut pictures: crate::building_pictures::Pictures,
    (lists, scene): (Res<crate::tourney::Lists>, Res<crate::scene::WorldScene>),
) {
    let (Some(session), Some(atlas), Some(details)) = (session, atlas, details) else {
        return;
    };
    let (entity, mut node) = details.into_inner();
    let shown = menu.shown && menu.pane == ledger::Pane::Selected;
    if session.selected_ruin().is_some() && shown {
        set_text(&mut eyebrow, "RUINS".into());
    }
    let place = shown
        .then(|| wild_page::gather(&session, menu.guide.fiefs_open(&session)))
        .flatten();
    if let Some(facts) = place {
        set_text(&mut eyebrow, wild_page::eyebrow(&facts));
        *seen = None;
        *roads_read = None;
        *group_seen = None;
        if place_seen.as_ref() == Some(&facts) && node.display == Display::Flex {
            return;
        }
        node.display = Display::Flex;
        commands
            .entity(entity)
            .despawn_children()
            .with_children(|body| wild_page::page(body, &fonts, &atlas.0, &facts));
        *place_seen = Some(facts);
        return;
    }
    *place_seen = None;
    if shown && !session.group().is_empty() {
        set_text(&mut eyebrow, "SELECTION".into());
        *seen = None;
        *roads_read = None;
        let facts = gather_group(&session, &menu);
        if group_seen.as_ref() == Some(&facts) && node.display == Display::Flex {
            return;
        }
        node.display = Display::Flex;
        commands
            .entity(entity)
            .despawn_children()
            .with_children(|body| group_page(body, &fonts, &atlas.0, &facts));
        *group_seen = Some(facts);
        return;
    }
    *group_seen = None;
    let building = session
        .selected()
        .filter(|_| shown && session.selected_ruin().is_none())
        .and_then(|_| session.inspect_building());
    let Some((index, tier)) = building else {
        if node.display != Display::None {
            node.display = Display::None;
        }
        *seen = None;
        return;
    };
    let Some(kind) = session.world().planned_kind(index) else {
        return;
    };
    let Some(definition) = menu.definitions.get(usize::from(kind)) else {
        return;
    };
    let category = CATEGORIES
        .get(usize::from(definition.cat))
        .copied()
        .unwrap_or("");
    set_text(
        &mut eyebrow,
        format!(
            "{} · TIER {} OF {}",
            category.to_uppercase(),
            tier + 1,
            definition.max_tier + 1
        ),
    );
    // The bars, every frame.
    let world = session.world();
    let health = world.building_health();
    let hp = &health[index as usize * 3..index as usize * 3 + 3];
    let share = (hp[0] / hp[1].max(1.0)).clamp(0.0, 1.0);
    for (mut bar, mut colour) in &mut health_bars {
        bar.width = Val::Percent(share * 100.0);
        let next = if share < 0.4 || hp[2] > 0.0 {
            BAD
        } else {
            GOLD
        };
        if colour.0 != next {
            colour.0 = next;
        }
    }
    let progress = world.buildings_flat()[index as usize * 10 + 7].clamp(0.0, 100.0);
    for mut bar in &mut cycle_bars {
        bar.width = Val::Percent(progress);
    }
    let road_key = (session.revision(), index, session.building_notice());
    if matches!(kind, ROAD | TOWN_HALL | 2 | 21 | 22) {
        if *roads_read == Some(road_key) && node.display == Display::Flex
            && seen.as_ref().is_some_and(|facts| facts.index == index && facts.kind == kind
                && facts.wall_brush == session.wall_brush()
                && facts.wall_undo == session.can_undo_wall_stroke())
        {
            return;
        }
        *roads_read = Some(road_key);
    } else {
        *roads_read = None;
    }
    let Some(mut facts) = gather(&session, &choices, &menu.definitions, index, tier, definition.max_tier) else {
        return;
    };
    if matches!(kind, 2 | 21 | 22) {
        let run = crate::walls::connected_run(world, index);
        facts.wall_run = Some((
            run.len(),
            run.iter().any(|piece| piece.kind != 21 && piece.tier < 2),
        ));
    }
    if facts.kind == STABLE && !facts.burning && facts.construction.is_none() {
        facts.tourney = Some(tournament(&session, &lists, scene.ground().origin()));
    }
    if facts.kind == LIBRARY {
        facts.library = Some(menu.army.library_rows(session.world()));
    }
    if facts.kind == ROAD {
        let pieces = world.road_stretch(index);
        let buildings = world.buildings_flat();
        let tiers: Vec<_> = pieces.iter().map(|&piece| buildings[piece as usize * 10 + 1] as u8).collect();
        let low = tiers.iter().min().copied().unwrap_or(tier);
        let joined = world.road_joined_flat().get(index as usize) == Some(&1);
        let stocks = world.stocks();
        let designs = world.options_flat();
        facts.road_stretch = Some((pieces.len(), joined, low));
        if tier < definition.max_tier {
            let cost = resurfacing_cost(&tiers, tier + 1, &stocks)
                .into_iter()
                .map(|(resource, count, _)| (resource, count))
                .collect();
            facts.upgrade = Some(priced(world, cost, &stocks));
        }
        facts.options = definition.opts.iter().enumerate().map(|(bit, option)| {
            let mask = 1 << bit;
            let missing = pieces.iter().filter(|&&piece| designs[piece as usize] & mask == 0).count() as i32;
            let cost: Vec<_> = game_core::World::option_cost_for_flat(ROAD, bit as u8)
                .chunks_exact(2)
                .flat_map(|pair| [pair[0], pair[1] * missing])
                .collect();
            (missing == 0, low >= option.t, 0, costs(&cost, &stocks))
        }).collect();
    } else {
        let world = session.world();
        let have = world
            .options_flat()
            .get(index as usize)
            .copied()
            .unwrap_or(0);
        let stocks = world.stocks();
        facts.options = definition
            .opts
            .iter()
            .enumerate()
            .map(|(bit, option)| {
                let on = have & (1 << bit) != 0;
                let reached = facts.tier >= option.t;
                let blocker = if on || !reached {
                    0
                } else {
                    world.option_blocker(index, bit as u8)
                };
                let cost = game_core::World::option_cost_for_flat(facts.kind, bit as u8)
                    .chunks_exact(2)
                    .map(|c| {
                        (
                            c[0] as usize,
                            c[1],
                            stocks.get(c[0] as usize).copied().unwrap_or(0) >= c[1],
                        )
                    })
                    .collect();
                (on, reached, blocker, cost)
            })
            .collect();
    }
    if facts.kind == TOWN_HALL && let Some(roads) = menu.definitions.get(ROAD as usize) {
        let buildings = world.buildings_flat();
        let tiers: Vec<_> = buildings.chunks_exact(10)
            .filter(|building| building[0] as u8 == ROAD)
            .map(|building| building[1] as u8)
            .collect();
        if let Some(lowest) = tiers.iter().min().copied() {
            let counts = world.road_summary_flat();
            let stocks = world.stocks();
            let surfaces = (lowest + 1..=roads.max_tier)
                .map(|target| (target, resurfacing_cost(&tiers, target, &stocks)))
                .collect();
            let designs = roads.opts.iter().enumerate().map(|(bit, option)| {
                let have = counts[4 + bit];
                let eligible = tiers.iter().filter(|&&tier| tier >= option.t).count() as i32;
                let left = (eligible - have as i32).max(0);
                let cost = game_core::World::option_cost_for_flat(ROAD, bit as u8)
                    .chunks_exact(2)
                    .map(|pair| {
                        let (resource, amount) = (pair[0] as usize, pair[1] * left);
                        (resource, amount, stocks.get(resource).copied().unwrap_or(0) >= amount)
                    })
                    .collect();
                RoadDesign {
                    name: option.n.clone(),
                    have,
                    needs: (eligible == 0).then_some(option.t),
                    cost,
                }
            }).collect();
            facts.kingdom_roads = Some(KingdomRoads { counts, surfaces, designs });
        }
    }
    if seen.as_ref() == Some(&facts) && node.display == Display::Flex {
        return;
    }
    node.display = Display::Flex;
    commands.entity(entity).despawn_children();
    let name = definition.name.clone();
    let description = definition.desc.clone();
    let (cycle, jobs, housing) = (definition.cycle, definition.jobs, definition.housing);
    let recipe = match (&definition.alternate_recipe, &definition.winter_recipe) {
        (Some(alternate), _) if facts.smoke == 1 => alternate.clone(),
        (_, Some(winter)) if facts.winter => winter.clone(),
        _ => super::Recipe {
            inputs: definition.inputs.clone(),
            outputs: definition.outputs.clone(),
        },
    };
    let icons = atlas.0.clone();
    let options: Vec<OptionLine> = definition
        .opts
        .iter()
        .enumerate()
        .map(|(bit, o)| OptionLine {
            bit: bit as u8,
            n: o.n.clone(),
            d: o.d.clone(),
            t: o.t,
        })
        .collect();
    let session_stocks = session.world().stocks();
    let page = facts.clone();
    *seen = Some(facts);
    let looks = [page.tier, page.tier + 1].map(|tier| pictures.of(page.kind, tier.min(page.max_tier)));
    commands.entity(entity).with_children(|body| {
        let facts = &page;
        muted(body, &name);
        if let Some([_, target, done, needed, crew]) = facts.construction {
            heading(body, &fonts, if target == 0 { "Under construction" } else { "Upgrade underway" });
            let eta = if crew == 0 { "Waiting for builders".into() } else { format!("About {} s left", needed.saturating_sub(done).div_ceil(crew)) };
            stat_row(body, &[
                (format!("{}%", done * 100 / needed.max(1)), "Complete"),
                (crew.to_string(), "Builders"),
            ]);
            bar(body, (), done as f32 / needed.max(1) as f32, GOLD);
            muted(body, &eta);
            if let ([Some(_), Some(_)], true) = (&looks, target > 0) {
                before_and_after(body, &fonts, looks.clone());
            }
            if target == 0 {
                muted(body, &facts.refund);
                button_row(body, |row| act(row, "Cancel site", (!facts.battle).then_some(Action::Demolish), false));
                return;
            }
        }
        paragraph(body, &description);
        // Condition.
        let condition = if facts.burning {
            format!("ON FIRE! · {} / {} HP", facts.health.0, facts.health.1)
        } else {
            format!("CONDITION · {} / {} HP", facts.health.0, facts.health.1)
        };
        eyebrow_line(body, &condition);
        bar(body, HealthFill, share, if share < 0.4 || facts.burning { BAD } else { GOLD });
        if cycle > 0 {
            problem_rows(body, &fonts, facts);
        }
        if let Some(repair) = &facts.repair {
            heading(body, &fonts, "Repair");
            cost_row(body, &icons, repair);
            let ok = !facts.battle && repair.iter().all(|(_, _, have)| *have);
            let label = if ok {
                "Repair"
            } else if facts.battle {
                "Available after the battle"
            } else {
                "Not enough resources"
            };
            button_row(body, |row| act(row, label, ok.then_some(Action::Repair), true));
        }
        if let Some(upgrade) = &facts.upgrade {
            upgrade_card(body, &fonts, &icons, facts, upgrade, looks, |card| {
                gains_table(card, &fonts, facts, &name, cycle, jobs, housing, &recipe);
            });
        } else if facts.construction.is_none() {
            eyebrow_line(body, "FULLY UPGRADED");
            if let [Some(now), _] = looks {
                framed(body, now, Val::Percent(100.0), GOLD_EDGE);
            }
            tier_ladder(body, facts.kind, facts.tier, facts.max_tier);
        }
        if !facts.notice.is_empty() {
            muted(body, facts.notice);
        }
        if !facts.house_needs.is_empty() {
            heading(body, &fonts, "Needs");
            for (what, have, to_grow) in &facts.house_needs {
                body.spawn((
                    Text::new(format!(
                        "{} {what}{}",
                        if *have { "Met:" } else { "Missing:" },
                        if *to_grow { " (to grow)" } else { "" }
                    )),
                    TextFont::from_font_size(14.0),
                    TextColor(if *have { PAPER_INK } else { BAD }),
                ));
            }
            muted(body, "Unmet needs cost happiness; a house grows only when the needs of its next tier are met.");
        }
        if !facts.reach.is_empty() {
            heading(body, &fonts, "Reach");
            for line in &facts.reach {
                paragraph(body, line);
            }
            muted(body, "Drawn on the ground while it is chosen. The Reach button by the map shows every well and tower at once.");
        }
        if facts.kind == WALL && facts.tier < 2 {
            muted(body, "Upgrade this piece to a stone wall to post crossbowmen on its walk.");
        }
        if let Some((inside, cap, free)) = facts.garrison {
            heading(body, &fonts, "Garrison");
            let wall = facts.kind == 2;
            let posted = if wall { "crossbowmen on the wall" } else { "archers inside" };
            stat_row(body, &[(format!("{inside} / {cap}"), posted), (free.to_string(), "archers free in the barracks")]);
            button_row(body, |row| {
                act(row, if wall { "+ Crossbowman" } else { "+ Archer" }, (inside < cap && free > 0).then_some(Action::Garrison(GarrisonOrder::More)), false);
                act(row, if wall { "− Crossbowman" } else { "− Archer" }, (inside > 0).then_some(Action::Garrison(GarrisonOrder::Fewer)), false);
                act(row, "Fill", (inside < cap && free > 0).then_some(Action::Garrison(GarrisonOrder::Fill)), false);
                act(row, "Empty", (inside > 0).then_some(Action::Garrison(GarrisonOrder::Empty)), false);
            });
            muted(
                body,
                if wall {
                    "Each crossbowman takes one archer, one iron and one tool. Bolts are slow to load but go through mail and plate, so they are the answer to knights and armoured bosses. A rampart makes room for two more. Standing them down returns the equipment."
                } else if inside == 0 {
                    "The tower is empty — it only defends once you station archers in it. Train archers at a barracks."
                } else {
                    "Archers fire from the walkway at the top. They come from the barracks and go back when you empty the tower."
                },
            );
        }
        if let Some(shut) = facts.gate {
            if facts.tier >= 2 {
                heading(body, &fonts, "Gate doors");
                stat_row(body, &[((if shut || facts.battle { "Shut" } else { "Open" }).to_string(), "State")]);
                button_row(body, |row| {
                    act(row, if shut { "Open the gate" } else { "Close the gate" }, Some(Action::ToggleGate), true);
                });
                muted(
                    body,
                    &format!(
                        "{} The doors shut by themselves when raiders attack, and open again afterwards (unless you closed them).",
                        if shut {
                            "Barred: nobody marches through, your own armies included."
                        } else {
                            "People and armies pass freely."
                        }
                    ),
                );
            } else {
                muted(body, "A wooden gate has no doors. Upgrade it to a stone gatehouse to get doors that can be closed.");
            }
        }
        if let Some((raised, state)) = facts.drawbridge {
            heading(body, &fonts, "Drawbridge");
            muted(body, state);
            button_row(body, |row| {
                act(
                    row,
                    if raised { "Lower the drawbridge" } else { "Raise the drawbridge" },
                    Some(Action::ToggleDrawbridge),
                    true,
                );
            });
            muted(body, "A raid raises the drawbridge automatically. If you lower it yourself, it stays down until you raise it or another raid begins.");
        }
        if let Some((count, timber)) = facts.wall_run {
            heading(body, &fonts, "Connected fortifications");
            muted(body, &format!("{count} connected pieces."));
            if count > 1 {
                button_row(body, |row| {
                    act(row, "Select connected walls", Some(Action::SelectWallRun), false);
                    act(row, "Upgrade connected pieces", Some(Action::UpgradeWallRun(false)), false);
                });
            }
            if timber {
                button_row(body, |row| {
                    act(row, "Raise the run to stone", Some(Action::UpgradeWallRun(true)), false);
                });
            }
            if facts.kind != 21 {
                heading(body, &fonts, "Wall designer");
                if facts.wall_brush.is_some() {
                    muted(body, "Click or drag along the wall. Hold Shift to remove an option or crossbowman. Esc finishes.");
                }
                for tools in crate::walls::BRUSHES.chunks(3) {
                    button_row(body, |row| {
                        for &(brush, name) in tools {
                            let selected = facts.wall_brush == Some(brush);
                            act(row, name, Some(Action::WallBrush((!selected).then_some(brush))), selected);
                        }
                    });
                }
                if facts.wall_undo {
                    button_row(body, |row| {
                        act(row, "Undo the last stroke", Some(Action::UndoWallStroke), false);
                    });
                    muted(body, "Stone upgrades are permanent. Restoring a removed design option spends its materials again.");
                }
            }
        }
        if let Some((soil, mode, resting)) = facts.field {
            heading(body, &fonts, "The field");
            // (a field of worn-out soil still gives half: economy.rs)
            let harvest = 50 + soil / 2;
            let state = if resting { "RESTING".to_string() } else { format!("SOWN · HARVEST {harvest}%") };
            eyebrow_line(body, &format!("SOIL {soil}% RICH · {state}"));
            bar(body, (), soil as f32 / 100.0, if soil < 50 { BAD } else { GOLD });
            button_row(body, |row| {
                // The mode in force is gold, as the browser's `.on`.
                for (label, value) in [("Always sow", 0), ("Fallow", 1), ("Rotate", 2)] {
                    act(row, label, Some(Action::Field(value as u8)), mode == value);
                }
            });
            muted(
                body,
                &format!(
                    "Sowing every season wears the soil down and the harvest shrinks (to half at worst). A fallow field makes no grain but recovers, twice as fast in winter. Rotate rests the field by itself when the soil is worn and sows it again when it is restored.{}",
                    if soil < 60 && mode == 0 { " This soil is tired: try rotating." } else { "" }
                ),
            );
        }
        if facts.smoke >= 0 {
            let meat = facts.smoke == 1;
            heading(body, &fonts, if meat { "Smoking meat" } else { "Smoking fish" });
            button_row(body, |row| {
                for (label, value) in [("Fish", 0), ("Meat", 1)] {
                    act(row, label, Some(Action::Field(value as u8)), facts.smoke == value);
                }
            });
            muted(
                body,
                if meat {
                    "Uses wood to smoke meat from pigsties, pastures and hunting lodges."
                } else {
                    "Turns raw fish from the Fishing Hut into smoked fish using wood."
                },
            );
        }
        if matches!(facts.kind, PIGSTY | PASTURE) {
            button_row(body, |row| {
                let label = if facts.kind == PIGSTY { "Find pig keepers" } else { "Find herders" };
                act(row, label, Some(Action::FindWorkers(facts.kind)), false);
            });
        }
        if facts.kind == FORESTER {
            heading(body, &fonts, "Planting zone");
            button_row(body, |row| {
                act(row, "Plant zone…", Some(Action::PlantZone(true)), true);
                act(row, "Plant round the hut", Some(Action::PlantZone(false)), false);
            });
            muted(body, "Plants two young trees every cycle within 10 of the chosen spot (by default round the hut). Trees take a day and a half to grow, then count as forest for woodcutters and hunters. A woodcutter fells grown planted trees before wild ones.");
        }
        if facts.kind == BUILDERS_YARD {
            muted(body, "Sends builders to damaged buildings and ruins within 70 units, using your stores. Higher tiers work faster.");
        }
        if let Some(length) = facts.span {
            stat_row(body, &[(length.to_string(), "Units long")]);
            muted(body, "A footbridge spans up to 14 units of water, a timber bridge 22, a stone bridge 34 and a great bridge 50. Supports stand in the middle wherever the water is wide.");
        }
        if facts.kind == STABLE {
            let text = if facts.burning {
                "The stable is burning: its horses give no bonus until the fire is out."
            } else {
                "Its upgrades are the village's horses: each counts once, however many stables you build. Loading a caravan takes 60 seconds."
            };
            muted(body, text);
            if !facts.burning {
                muted(body, "You can ride a horse too: walk through the village and whistle for one.");
            }
            stat_row(body, &facts.travel);
            if let Some(tourney) = &facts.tourney {
                tournament_part(body, &fonts, tourney);
            }
        }
        if let Some((held, cells, caught)) = facts.prison {
            button_row(body, |row| act(row, "Prisoners and thieves", Some(Action::ThievesPage), true));
            stat_row(body, &[(format!("{held} / {cells}"), "Places taken"), (format!("{caught}%"), "Thief is caught")]);
            muted(body, "Guards catch more thieves, and crime falls. A larger prison holds more of them.");
        }
        if facts.kind == game_core::CLOTH_HALL {
            button_row(body, |row| act(row, "Guilds and freedoms", Some(Action::TownPage), true));
            muted(body, "Every stage of the belfry gives something: the tower warns of raiders, the bell calls the guilds to arms, and the golden dragon makes people proud.");
        }
        if facts.kind == BARRACKS {
            button_row(body, |row| act(row, "Captains for hire", Some(Action::CaptainsPage), true));
        }
        if facts.kind == MARKET {
            button_row(body, |row| act(row, "The Great Fair", Some(Action::FairPage), true));
        }
        if let Some([out, most, caravans, room]) = facts.parties {
            embassy(body, &fonts, facts, [out, most, caravans, room]);
        }
        if facts.kind == MANOR {
            button_row(body, |row| {
                act(row, "Open the manor's affairs", Some(Action::ManorAffairs), true);
            });
        }
        if let Some([_, max, want, staff, scaled]) = facts.workforce {
            let shown = if want < 0 { max } else { want.min(max) };
            heading(body, &fonts, "Workers");
            let figure = if want >= 0 {
                format!("{staff} / {shown} of {max}")
            } else {
                format!("{staff} / {shown}")
            };
            let mode = match want {
                -1 => "Auto",
                0 => "Paused",
                _ => "Set by hand",
            };
            stat_row(body, &[(figure, mode)]);
            button_row(body, |row| {
                act(row, "−", (shown > 0).then_some(Action::Workers(WorkerOrder::Change(-1))), false);
                act(row, "+", (shown < max).then_some(Action::Workers(WorkerOrder::Change(1))), false);
                act(row, "Auto", Some(Action::Workers(WorkerOrder::Automatic)), want < 0);
                act(row, "Pause", Some(Action::Workers(WorkerOrder::Pause)), want == 0);
            });
            button_row(body, |row| {
                act(
                    row,
                    &format!("Same for all {name}"),
                    Some(Action::WorkAll { kind: Some(facts.kind), each: want }),
                    false,
                );
            });
            let (workers, jobs_total, promised) = facts.totals;
            let note = if want == 0 {
                "Paused: nobody works here, so it makes nothing. Villagers go to other buildings.".to_string()
            } else if scaled != 0 {
                format!("The village has only {workers} workers for the {promised} you asked for by hand, so every building you set got fewer.")
            } else if want < 0 && staff < max {
                format!("Short of hands: the village has {workers} workers for {jobs_total} jobs.")
            } else if want < 0 {
                "Automatic: the village shares its workers out, food and wood first.".to_string()
            } else {
                "Set by you; the rest of the workers are shared out by the village.".to_string()
            };
            let warn = scaled != 0 || (want < 0 && staff < max);
            body.spawn((
                Text::new(note),
                TextFont::from_font_size(13.5),
                TextColor(if warn { BAD } else { ledger::INK_SOFT }),
            ));
            button_row(body, |row| {
                act(row, "Work overview", Some(Action::Section(ledger::Section::Work, true)), false);
            });
        }
        if cycle > 0 {
            let status = STATUS.get(usize::from(facts.status)).copied().unwrap_or("Working");
            stat_row(
                body,
                &[
                    (status.to_string(), "Status"),
                    (format!("{} / {}", facts.staff, jobs * (u32::from(facts.tier) + 1)), "Workers"),
                ],
            );
            eyebrow_line(body, "PRODUCTION CYCLE");
            bar(body, CycleFill, progress / 100.0, GOLD);
            if let Some((fill, asleep, headline, detail)) = &facts.deposit {
                eyebrow_line(body, &format!("DEPOSIT · {}", headline.to_uppercase()));
                bar(body, (), *fill as f32 / 100.0, if *asleep { BAD } else { GOLD });
                muted(body, detail);
            }
            per_day_block(body, &icons, cycle, facts, &recipe);
        } else if housing > 0 {
            stat_row(
                body,
                &[(format!("{} / {}", facts.residents, game_core::beds_of(facts.kind, facts.tier)), "Residents")],
            );
            muted(body, "Residents walk the village paths to their workplaces each day.");
        }
        if facts.kind == TOWN_HALL {
            muted(
                body,
                &format!(
                    "Raises storage to {} per resource and expands your border.",
                    600 + 200 * u32::from(facts.tier)
                ),
            );
            if let Some(land) = &facts.land {
                super::territory_page::list(body, &fonts, &icons, land);
            }
            heading(body, &fonts, "Diplomacy");
            muted(body, "Envoys, treaties, trade and war are handled from the town hall.");
            button_row(body, |row| {
                act(row, "Neighbours", Some(Action::Pane(super::Pane::Embassy)), true);
            });
        }
        if let Some((realm, focus)) = &facts.realm {
            realm_page(body, &fonts, realm, focus.as_ref());
        }
        if let Some(roads) = &facts.kingdom_roads {
            heading(body, &fonts, "Kingdom roads");
            let counts = &roads.counts;
            let total = counts[9];
            stat_row(
                body,
                &[
                    (total.to_string(), "road pieces"),
                    (
                        if counts[8] == total { "all".into() } else { format!("{} / {total}", counts[8]) },
                        "reach the castle",
                    ),
                ],
            );
            let surfaces: Vec<String> = counts[..4]
                .iter()
                .enumerate()
                .filter(|(_, count)| **count > 0)
                .map(|(tier, count)| format!("{count} {}", village_report::tier_name(ROAD, tier as u8).to_lowercase()))
                .collect();
            muted(body, &format!("{}. Each better surface is walked 8% faster, by villagers and armies alike.", surfaces.join(" · ")));
            for (tier, cost) in &roads.surfaces {
                let name = village_report::tier_name(ROAD, *tier);
                cost_row(body, &icons, cost);
                let affordable = cost.iter().all(|(_, _, have)| *have);
                button_row(body, |row| {
                    act(row, &format!("Resurface all roads as {name}"), affordable.then_some(Action::ResurfaceRoads(*tier)), false);
                });
            }
            heading(body, &fonts, "Design, along every road");
            for (bit, design) in roads.designs.iter().enumerate() {
                let name = &design.name;
                if let Some(tier) = design.needs {
                    let surface = village_report::tier_name(ROAD, tier).to_lowercase();
                    button_row(body, |row| act(row, &format!("{name} (needs {surface})"), None, false));
                    continue;
                }
                let on = design.have >= total;
                let priced = !on && design.cost.iter().any(|(_, amount, _)| *amount > 0);
                let ready = on || priced && design.cost.iter().all(|(_, _, have)| *have);
                if priced {
                    cost_row(body, &icons, &design.cost);
                }
                button_row(body, |row| {
                    let label = if on {
                        format!("Remove {name} from every road")
                    } else {
                        format!("Add {name} to every road ({} / {total})", design.have)
                    };
                    act(row, &label, ready.then_some(Action::AllRoadOptions(bit as u8, !on)), false);
                });
            }
        } else if facts.kind == TOWN_HALL {
            heading(body, &fonts, "Kingdom roads");
            muted(body, "No roads yet. Lay roads from the castle to your workplaces: a workplace with no road to the castle works at half pace. Once there are roads, all of them can be resurfaced here at once.");
        }
        if let Some((pieces, joined, low)) = facts.road_stretch {
            heading(body, &fonts, "Road stretch");
            stat_row(
                body,
                &[
                    (pieces.to_string(), "pieces in this stretch"),
                    (if joined { "Yes" } else { "No" }.into(), "reaches the castle"),
                ],
            );
            if !joined {
                paragraph(body, "This road is not joined to the castle. Workplaces on it work at half pace until a road runs on to the castle.");
            }
            if low != facts.tier {
                muted(body, &format!("Part of this stretch is still {}.", village_report::tier_name(ROAD, low).to_lowercase()));
            }
            if facts.tier >= facts.max_tier {
                muted(body, "Flagstones: the finest road there is.");
            }
            muted(body, "Upgrades and design cover the whole stretch, up to the next junction. The town hall changes every road of the kingdom at once.");
            button_row(body, |row| act(row, "Go to the town hall", Some(Action::OpenHall), false));
        }
        if !facts.options.is_empty() {
            heading(body, &fonts, if matches!(facts.kind, 47 | 49) { "Upgrades" } else { "Design options" });
            for ((on, reached, blocker, cost), option) in facts.options.iter().zip(&options) {
                let afford = cost.iter().all(|(_, _, have)| *have);
                let ok = *on || (*reached && *blocker == 0 && afford);
                let action = ok.then_some(Action::DesignOption(option.bit, !*on));
                option_row(body, &icons, &fonts, option, *on, action, |row, icons| {
                    if !option.d.is_empty() {
                        muted(row, &option.d);
                    }
                    if !*reached {
                        muted(row, &format!("From {} on.", village_report::tier_name(facts.kind, option.t)));
                    } else if *blocker != 0 {
                        let why = option_block(*blocker, &option.n);
                        let mut letters = why.chars();
                        let why: String = letters.next().map(|c| c.to_uppercase().chain(letters).collect()).unwrap_or_default();
                        muted(row, &format!("{why}."));
                    } else if *on {
                        muted(row, "Built. Click to remove it.");
                    } else {
                        cost_row(row, icons, cost);
                    }
                });
            }
        }
        if facts.kind == BARRACKS {
            const TRAINS: [&str; 4] = ["spearmen and archers", "+ swordsmen", "+ knights", "+ catapults"];
            heading(body, &fonts, "Recruits");
            muted(body, &format!("Tier {}: {}. Recruit them on the Military page.", facts.tier + 1, TRAINS[usize::from(facts.tier.min(3))]));
            button_row(body, |row| {
                act(row, "Open the Military page", Some(Action::Pane(super::Pane::Military)), true);
            });
        }
        if let Some(hero) = &facts.hero {
            match hero {
                Some((name, h)) => {
                    heading(body, &fonts, name);
                    let xp = if h[3] > 0 { format!("{} / {}", h[2], h[3]) } else { h[2].to_string() };
                    muted(body, &format!("Level {} lord · {xp} experience", h[1]));
                    muted(
                        body,
                        "Defenders hit harder and break less easily under a lord. He learns with every defence won, and may fall in a defeat.",
                    );
                }
                None => {
                    heading(body, &fonts, "A lord to lead you");
                    muted(
                        body,
                        "A lord or lady in command makes every defender hit harder and keeps them from breaking. 150 coins.",
                    );
                    let afford = session_stocks.get(8).copied().unwrap_or(0) >= 150;
                    button_row(body, |row| {
                        act(row, "Take a lord into service", afford.then_some(Action::HireLord), true);
                    });
                }
            }
        }
        if let Some((which, x, y, mine)) = facts.rally {
            heading(body, &fonts, "Rally point");
            muted(
                body,
                &format!(
                    "New armies from the {} gather {} ({x}, {y}).",
                    if which == 0 { "barracks" } else { "castle" },
                    if mine { "at the spot you chose" } else { "outside, at the road in front of it" }
                ),
            );
            button_row(body, |row| {
                act(row, "Set rally point…", Some(Action::Rally(which)), false);
                if mine {
                    act(row, "Back to the default", Some(Action::RallyReset(which)), false);
                }
            });
        }
        if let Some(rows) = &facts.library {
            library_page(body, &fonts, &icons, rows, &session_stocks);
        }
        if cycle > 0 && !facts.road {
            body.spawn((
                Text::new("No road to the castle: this workplace works at half pace. Lay a road from its ring to the castle."),
                TextFont::from_font_size(13.5),
                TextColor(BAD),
            ));
        }
        if facts.kind != TOWN_HALL {
            body.spawn((
                Node {
                    height: Val::Px(1.0),
                    margin: UiRect::vertical(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(PAPER_EDGE),
            ));
            muted(body, &facts.refund);
            button_row(body, |row| act(row, "Demolish", Some(Action::Demolish), false));
        }
    });
}

/// Why nothing is made, each reason with the buttons that help.
fn problem_rows(body: &mut ChildSpawnerCommands, fonts: &UiFonts, facts: &Facts) {
    if facts.problems.is_empty() {
        if facts.ready {
            muted(body, "Inputs ready. Production resumes on the next cycle.");
        }
        return;
    }
    let title = if facts.status == 0 { "Next production batch" } else { "Production held up" };
    heading(body, fonts, title);
    for problem in &facts.problems {
        paragraph(body, &problem.text);
        if problem.suppliers.is_empty() && problem.remedy == Remedy::None {
            continue;
        }
        button_row(body, |row| {
            for (kind, name, stands) in &problem.suppliers {
                match stands {
                    Some(index) => act(row, &format!("Show {name}"), Some(Action::WorkGo(*index)), false),
                    None => act(row, &format!("Build {name}"), Some(Action::Select(*kind)), false),
                }
            }
            match problem.remedy {
                Remedy::None => {}
                Remedy::Reserves => act(row, "Adjust reserves", Some(Action::AdjustReserves), false),
                Remedy::Storage(resource) => {
                    let what = super::RESOURCES.get(resource).copied().unwrap_or("").to_lowercase();
                    act(row, &format!("Show {what} use"), Some(Action::Flow(resource)), false);
                    act(row, "Build Storehouse", Some(Action::Select(STOREHOUSE)), false);
                }
                Remedy::Workers => {
                    act(row, "Work overview", Some(Action::Section(ledger::Section::Work, true)), false);
                }
            }
        });
    }
}

fn tournament_part(body: &mut ChildSpawnerCommands, fonts: &UiFonts, tourney: &Tournament) {
    heading(body, fonts, "Tournament");
    if let Tournament::Held(at) = tourney {
        button_row(body, |row| act(row, "Watch the tournament", at.map(Action::LookAt), true));
        muted(body, "Knights are riding against each other today.");
        return;
    }
    button_row(body, |row| {
        act(row, "Hold a tournament", (*tourney == Tournament::Ready).then_some(Action::Realm(10, 0)), true);
    });
    match tourney {
        Tournament::Rest(..=1) => muted(body, "The next one can be held tomorrow."),
        Tournament::Rest(days) => muted(body, &format!("The next one can be held in {days} days.")),
        Tournament::Refused(why) => muted(body, why),
        _ => muted(body, "A day of jousting for 100 gold and 80 grain. The village is happier, neighbours think better of you, and your name grows."),
    }
}

/// The embassy (main.ts `embassyHtml`): the halls in its courtyard, how many parties may be out
/// at once and how fast they travel.
fn embassy(body: &mut ChildSpawnerCommands, fonts: &UiFonts, facts: &Facts, limits: [u32; 4]) {
    let [out, most, caravans, room] = limits;
    button_row(body, |row| {
        act(row, "Neighbours", Some(Action::Pane(super::Pane::Embassy)), true);
    });
    heading(body, fonts, "Halls of the other cities");
    if facts.halls.is_empty() {
        muted(body, "No other city yet: a hall with its flag is raised here for every city that settles near you.");
    } else {
        paragraph(body, &facts.halls.join(" · "));
        muted(body, "Each city has its own little hall in the courtyard, with its flag on the roof.");
    }
    heading(body, fonts, "Parties at once");
    stat_row(
        body,
        &[
            (format!("{out} / {most}"), "Envoys, riders, heralds"),
            (format!("{caravans} / {room}"), "Caravans"),
        ],
    );
    let next = u32::from(facts.tier) + 2;
    if facts.tier < facts.max_tier {
        muted(body, &format!("The next tier sends {} parties and {} caravans out at once.", 4 * next, 2 * next));
    }
    heading(body, fonts, "Speed of your parties");
    stat_row(body, &facts.travel);
    muted(body, "The stables' horses and the embassy's upgrades both count. Parties already on the road keep their pace.");
}

/// The Library's page (main.ts `libraryHtml`): every study, the village's and the army's, with
/// what it costs and what it still needs.
fn library_page(
    body: &mut ChildSpawnerCommands,
    fonts: &UiFonts,
    icons: &Handle<Image>,
    rows: &[super::army_menu::LibraryRow],
    stocks: &[i32],
) {
    muted(
        body,
        "Every study of the village is made here, the armoury's too. A better library opens deeper ones.",
    );
    for (title, army) in [("For the village", false), ("For the army", true)] {
        let list: Vec<_> = rows.iter().filter(|row| row.army == army).collect();
        if list.is_empty() {
            continue;
        }
        heading(body, fonts, title);
        for row in list {
            body.spawn((
                Text::new(if row.done {
                    format!("{} · studied", row.name)
                } else {
                    row.name.clone()
                }),
                TextFont::from_font_size(15.5).with_font(fonts.roman.clone()),
                TextColor(if row.done {
                    ledger::INK_SOFT
                } else {
                    PAPER_INK
                }),
            ));
            muted(body, &row.desc);
            if row.done {
                continue;
            }
            let cost: Vec<_> = row
                .cost
                .iter()
                .map(|&(r, n)| (r, n, stocks.get(r).copied().unwrap_or(0) >= n))
                .collect();
            cost_row(body, icons, &cost);
            let ready = row.lock.is_empty();
            button_row(body, |line| {
                act(
                    line,
                    if ready { "Study" } else { &row.lock },
                    ready.then_some(Action::Army(super::army_menu::ArmyAction::Study(row.id))),
                    ready,
                );
            });
        }
    }
}

const TITLES: [&str; 4] = ["Lord", "Baron", "Count", "Duke"];

/// The town hall's realm (main.ts `realmHtml`): the decrees, the title and its charters, the
/// focus in force and the soldiers' pay.
fn realm_page(
    body: &mut ChildSpawnerCommands,
    fonts: &UiFonts,
    realm: &[i32],
    focus: Option<&(String, String)>,
) {
    let at = |i: usize| realm.get(i).copied().unwrap_or(0);
    let pick = |body: &mut ChildSpawnerCommands, order: u8, current: i32, names: &[&str]| {
        button_row(body, |row| {
            for (value, name) in names.iter().enumerate() {
                let on = value as i32 == current;
                act(row, name, Some(Action::Realm(order, value as i8)), on);
            }
        });
    };
    heading(body, fonts, "Decrees");
    let decrees: [(u8, &str, &str, &[&str]); 4] = [
        (
            1,
            "Taxes",
            "low: half the gold, +6 happiness · high: half again, −8",
            &["Normal", "Low", "High"],
        ),
        (
            2,
            "Rations",
            "lean: 80% food, −6, no births · generous: 120%, +4",
            &["Normal", "Lean", "Generous"],
        ),
        (
            3,
            "Long hours",
            "workplaces +15%, −6 happiness",
            &["Off", "On"],
        ),
        (
            4,
            "Muster",
            "twice the militia in a raid, workplaces −10%",
            &["Off", "On"],
        ),
    ];
    for (act, name, note, names) in decrees {
        paragraph(body, name);
        muted(body, note);
        pick(body, act, at(usize::from(act) - 1), names);
    }
    let title = at(4).clamp(0, 3) as usize;
    let (renown, next, left) = (at(5), at(6), at(7));
    heading(body, fonts, TITLES[title]);
    let rise = if next > 0 {
        format!(" · {} at {next}", TITLES[(title + 1).min(3)])
    } else {
        String::new()
    };
    paragraph(
        body,
        &format!(
            "Renown {renown}{rise}. Renown comes from your people, your hall, camps and lairs cleared, mineshafts and territories held, and years survived. Bandits raid a titled village harder."
        ),
    );
    let granted: Vec<usize> = realm.iter().skip(13).map(|&c| c.max(0) as usize).collect();
    if !granted.is_empty() {
        let list = granted
            .iter()
            .filter_map(|&c| crate::session::CHARTERS.get(c))
            .map(|(name, effect)| format!("{name} ({effect})"))
            .collect::<Vec<_>>()
            .join(" · ");
        paragraph(body, &list);
    }
    if left > 0 {
        paragraph(
            body,
            &format!(
                "You may grant {left} charter{}:",
                if left > 1 { "s" } else { "" }
            ),
        );
        button_row(body, |row| {
            for (index, (name, _)) in crate::session::CHARTERS.iter().enumerate() {
                if !granted.contains(&index) {
                    act(row, name, Some(Action::Realm(5, index as i8)), false);
                }
            }
        });
    }
    heading(body, fonts, "Focus");
    let days = at(9);
    paragraph(
        body,
        &match focus {
            Some((name, effect)) => format!(
                "{name} for {days} more day{}: {effect}.",
                if days == 1 { "" } else { "s" }
            ),
            None => "None now. Every twelve days your reeve proposes a few.".to_string(),
        },
    );
    heading(body, fonts, "Soldiers' pay");
    paragraph(
        body,
        &format!(
            "{} gold a day for {} at home and {} out (a coin a day for each soldier at home, two for each one out). When the chest cannot pay, a soldier deserts for every two coins owed (at most a tenth of the army a day).",
            at(12),
            at(10),
            at(11)
        ),
    );
}

fn set_text(texts: &mut Query<&mut Text, With<Eyebrow>>, value: String) {
    for mut text in texts.iter_mut() {
        if text.0 != value {
            text.0.clone_from(&value);
        }
    }
}

pub(super) fn muted(parent: &mut ChildSpawnerCommands, text: &str) {
    parent.spawn(said(text, TextFont::from_font_size(13.5), ledger::INK_SOFT));
}

pub(super) fn paragraph(parent: &mut ChildSpawnerCommands, text: &str) {
    parent.spawn(said(text, TextFont::from_font_size(15.0), PAPER_INK));
}

pub(super) fn eyebrow_line(parent: &mut ChildSpawnerCommands, text: &str) {
    parent.spawn((
        Text::new(text),
        TextFont::from_font_size(12.0),
        TextColor(ledger::INK_SOFT),
        Node {
            margin: UiRect::bottom(Val::Px(-6.0)),
            ..default()
        },
    ));
}

pub(super) fn heading(parent: &mut ChildSpawnerCommands, fonts: &UiFonts, text: &str) {
    parent.spawn((
        Text::new(text),
        TextFont::from_font_size(17.0).with_font(fonts.display.clone()),
        TextColor(PAPER_INK),
        Node {
            margin: UiRect::top(Val::Px(4.0)),
            ..default()
        },
    ));
}

/// The browser's `.bar`: paper with an edge, the filled part gold (red when it is bad).
fn bar(parent: &mut ChildSpawnerCommands, marker: impl Bundle, share: f32, colour: Color) {
    parent
        .spawn((
            Node {
                height: Val::Px(8.0),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(2.0)),
                overflow: Overflow::clip(),
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(PAPER_2),
            BorderColor::all(PAPER_EDGE),
        ))
        .with_child((
            marker,
            Node {
                width: Val::Percent(share.clamp(0.0, 1.0) * 100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(colour),
            BorderColor::all(GOLD_SOFT),
        ));
}

/// The browser's `.stats`: figures over their labels, in boxes side by side.
pub(super) fn stat_row(parent: &mut ChildSpawnerCommands, cells: &[(String, &str)]) {
    parent
        .spawn((
            Node {
                flex_shrink: 0.0,
                border: UiRect::vertical(Val::Px(1.0)),
                ..default()
            },
            BorderColor::all(PAPER_EDGE),
        ))
        .with_children(|row| {
            let last = cells.len().saturating_sub(1);
            for (index, (figure, label)) in cells.iter().enumerate() {
                row.spawn((
                    Node {
                        flex_grow: 1.0,
                        flex_basis: Val::ZERO,
                        min_width: Val::ZERO,
                        padding: UiRect::axes(Val::Px(4.0), Val::Px(7.0)),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        border: UiRect::right(Val::Px(if index == last { 0.0 } else { 1.0 })),
                        ..default()
                    },
                    BorderColor::all(PAPER_EDGE),
                ))
                .with_children(|cell| {
                    cell.spawn((
                        Text::new(figure.clone()),
                        TextFont::from_font_size(17.0),
                        TextColor(PAPER_INK),
                    ));
                    cell.spawn(said(*label, TextFont::from_font_size(12.0), ledger::INK_SOFT));
                });
            }
        });
}

/// "Becomes": the interface's own fonts have no arrow.
pub(super) fn arrow(fonts: &UiFonts, size: f32) -> impl Bundle {
    (
        Text::new("▸"),
        TextFont::from_font_size(size).with_font(fonts.symbols.clone()),
        TextColor(ledger::INK_SOFT),
    )
}

/// One design option as a row to tick: a box, its name, and under it the price, what it does,
/// or why it cannot be had.
fn option_row(
    parent: &mut ChildSpawnerCommands,
    icons: &Handle<Image>,
    fonts: &UiFonts,
    option: &OptionLine,
    on: bool,
    action: Option<Action>,
    under: impl FnOnce(&mut ChildSpawnerCommands, &Handle<Image>),
) {
    let ready = action.is_some();
    let mut row = parent.spawn((
        Node {
            column_gap: Val::Px(10.0),
            padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        },
        BackgroundColor(if ready { PAPER_2 } else { Color::NONE }),
        BorderColor::all(if on {
            GOOD
        } else if ready {
            GOLD_EDGE
        } else {
            PAPER_EDGE
        }),
    ));
    row.with_children(|row| {
        row.spawn((
            Node {
                width: Val::Px(18.0),
                height: Val::Px(18.0),
                margin: UiRect::top(Val::Px(1.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(if on { GOOD } else { Color::srgba_u8(255, 250, 235, 160) }),
            BorderColor::all(if ready { PAPER_INK } else { FADED }),
            children![(
                Text::new(if on { "✓" } else { "" }),
                TextFont::from_font_size(12.0).with_font(fonts.symbols.clone()),
                TextColor(Color::WHITE),
            )],
        ));
        row.spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(3.0),
            flex_grow: 1.0,
            flex_basis: Val::ZERO,
            ..default()
        })
        .with_children(|words| {
            words.spawn((
                Text::new(option.n.clone()),
                TextFont::from_font_size(15.0),
                TextColor(if ready || on { PAPER_INK } else { ledger::INK_SOFT }),
            ));
            under(words, icons);
        });
    });
    if let Some(action) = action {
        row.insert((
            Interaction::None,
            FocusPolicy::Block,
            crate::audio::ClickSound,
            action,
            ledger::PaperStyle,
        ));
    }
}

/// The tiers as the rungs of a ladder with their names: those reached in gold, the next one
/// ringed, the later ones faint.
fn tier_ladder(parent: &mut ChildSpawnerCommands, kind: u8, tier: u8, max_tier: u8) {
    parent
        .spawn(Node { align_items: AlignItems::FlexStart, flex_shrink: 0.0, ..default() })
        .with_children(|row| {
            for step in 0..=max_tier {
                let reached = step <= tier;
                let line = |on: bool, there: bool| {
                    let colour = if !there {
                        Color::NONE
                    } else if on {
                        GOLD_EDGE
                    } else {
                        PAPER_EDGE
                    };
                    (Node { flex_grow: 1.0, height: Val::Px(2.0), ..default() }, BackgroundColor(colour))
                };
                row.spawn(Node {
                    flex_grow: 1.0,
                    flex_basis: Val::ZERO,
                    min_width: Val::ZERO,
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(3.0),
                    ..default()
                })
                .with_children(|rung| {
                    rung.spawn(Node {
                        width: Val::Percent(100.0),
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|marks| {
                        marks.spawn(line(reached, step > 0));
                        // (a square on its point, as a scribe marks a list)
                        marks.spawn((
                            Node {
                                width: Val::Px(9.0),
                                height: Val::Px(9.0),
                                margin: UiRect::horizontal(Val::Px(3.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                border_radius: BorderRadius::all(Val::Px(1.0)),
                                flex_shrink: 0.0,
                                ..default()
                            },
                            UiTransform::from_rotation(Rot2::degrees(45.0)),
                            BackgroundColor(if reached { GOLD } else { Color::NONE }),
                            BorderColor::all(if step <= tier + 1 { GOLD_EDGE } else { FADED }),
                        ));
                        marks.spawn(line(step < tier, step < max_tier));
                    });
                    rung.spawn((
                        Text::new(village_report::tier_name(kind, step)),
                        TextFont::from_font_size(11.5),
                        TextLayout::justify(Justify::Center),
                        TextColor(if step == tier {
                            PAPER_INK
                        } else if step == tier + 1 {
                            GOOD
                        } else {
                            ledger::INK_SOFT
                        }),
                    ));
                });
            }
        });
}

/// A picture of a building in a thin frame.
pub(super) fn framed(parent: &mut ChildSpawnerCommands, picture: ImageNode, width: Val, edge: Color) {
    parent
        .spawn((
            Node {
                width,
                aspect_ratio: Some(1.5),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                overflow: Overflow::clip(),
                flex_shrink: 1.0,
                ..default()
            },
            BorderColor::all(edge),
        ))
        .with_child((picture, Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() }));
}

/// How it looks now beside how it will look.
fn before_and_after(parent: &mut ChildSpawnerCommands, fonts: &UiFonts, pictures: [Option<ImageNode>; 2]) {
    let [Some(now), Some(next)] = pictures else { return };
    parent
        .spawn(Node {
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            column_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(|row| {
            framed(row, now, Val::Percent(43.0), PAPER_EDGE);
            row.spawn((
                Text::new("▸"),
                TextFont::from_font_size(16.0).with_font(fonts.symbols.clone()),
                TextColor(GOLD_EDGE),
            ));
            framed(row, next, Val::Percent(51.0), GOLD_EDGE);
        });
}

/// The next tier in a frame of its own near the top of the page: how it looks, what it changes,
/// what it costs and what is still missing, and the button.
fn upgrade_card(
    parent: &mut ChildSpawnerCommands,
    fonts: &UiFonts,
    icons: &Handle<Image>,
    facts: &Facts,
    upgrade: &Upgrade,
    pictures: [Option<ImageNode>; 2],
    gains: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let refusal = upgrade.refusal(facts.battle, facts.burning);
    let road = facts.kind == ROAD;
    let next = village_report::tier_name(facts.kind, facts.tier + 1);
    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(9.0),
                padding: UiRect::all(Val::Px(11.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(Color::srgba_u8(255, 250, 235, 130)),
            BorderColor::all(if refusal.is_none() { GOLD_EDGE } else { PAPER_EDGE }),
        ))
        .with_children(|card| {
            before_and_after(card, fonts, pictures);
            tier_ladder(card, facts.kind, facts.tier, facts.max_tier);
            if !road {
                gains(card);
            }
            price_row(card, icons, fonts, &upgrade.cost, &upgrade.short);
            if let Some(wait) = &upgrade.wait {
                muted(card, &format!("At today's rates the stores have the rest {wait}."));
            } else if !upgrade.short.is_empty() {
                muted(card, "The stores are not gaining what is missing.");
            }
            if !upgrade.needs.is_empty() {
                card.spawn((
                    Text::new(format!("The village still needs {}.", upgrade.needs.join(", "))),
                    TextFont::from_font_size(13.5),
                    TextColor(BAD),
                ));
            }
            if upgrade.in_the_way > 0 {
                card.spawn((
                    Text::new(match upgrade.in_the_way {
                        1 => "A building stands where it would grow. Pull it down first.".into(),
                        count => format!("{count} buildings stand where it would grow. Pull them down first."),
                    }),
                    TextFont::from_font_size(13.5),
                    TextColor(BAD),
                ));
            }
            let label = match &refusal {
                Some(why) => why.clone(),
                None if road => "Resurface the stretch".into(),
                None => format!("Upgrade to {next} (U)"),
            };
            button_row(card, |row| {
                act(row, &label, refusal.is_none().then_some(Action::Upgrade), true);
            });
            if upgrade.alike > 1 && !road {
                button_row(card, |row| {
                    act(
                        row,
                        &format!("Choose all {} of this tier", upgrade.alike),
                        Some(Action::ChooseAlike),
                        false,
                    );
                });
            }
        });
}

/// A price: every resource with its icon and count, ticked when the stores have it, and in red
/// how much is still missing.
pub(super) fn price_row(
    parent: &mut ChildSpawnerCommands,
    icons: &Handle<Image>,
    fonts: &UiFonts,
    cost: &[(usize, i32)],
    short: &[(usize, i32)],
) {
    parent
        .spawn(Node {
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(5.0),
            row_gap: Val::Px(5.0),
            ..default()
        })
        .with_children(|row| {
            for &(resource, count) in cost {
                let missing = short.iter().find(|(r, _)| *r == resource).map(|(_, n)| *n);
                row.spawn((
                    Node {
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(5.0),
                        padding: UiRect::axes(Val::Px(7.0), Val::Px(3.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        ..default()
                    },
                    BackgroundColor(PAPER_2.with_alpha(0.55)),
                    BorderColor::all(if missing.is_some() { BAD } else { PAPER_EDGE }),
                ))
                .with_children(|item| {
                    item.spawn(icon_node(icons, super::good_icon(resource), 17.0));
                    item.spawn((
                        Text::new(format!(
                            "{count} {}",
                            super::RESOURCES.get(resource).copied().unwrap_or("")
                        )),
                        TextFont::from_font_size(14.0),
                        TextColor(PAPER_INK),
                    ));
                    match missing {
                        Some(missing) => item.spawn((
                            Text::new(format!("{missing} short")),
                            TextFont::from_font_size(12.5),
                            TextColor(BAD),
                        )),
                        None => item.spawn((
                            Text::new("✓"),
                            TextFont::from_font_size(11.0).with_font(fonts.symbols.clone()),
                            TextColor(GOOD),
                        )),
                    };
                });
            }
        });
}

/// What a page about several buildings says (main.ts `multiPane`).
/// Several of a building in words: "houses", "bakeries", "churches".
fn plural(name: &str) -> String {
    let vowel_before = |ending: &str| {
        name.strip_suffix(ending)
            .is_some_and(|stem| stem.ends_with(['a', 'e', 'i', 'o', 'u']))
    };
    if name.ends_with('y') && !vowel_before("y") {
        format!("{}ies", &name[..name.len() - 1])
    } else if name.ends_with(['s', 'x']) || name.ends_with("ch") || name.ends_with("sh") {
        format!("{name}es")
    } else {
        format!("{name}s")
    }
}

fn gather_group(session: &Session, menu: &ConstructionMenu) -> GroupFacts {
    let world = session.world();
    let flat = world.buildings_flat();
    let stocks = world.stocks();
    let ids = session.group_indices();
    let mut kinds = BTreeMap::<u8, usize>::new();
    for &index in &ids {
        let kind = world.planned_kind(index).unwrap_or(flat[index as usize * 10] as u8);
        *kinds.entry(kind).or_default() += 1;
    }
    let names: Vec<String> = kinds
        .iter()
        .filter_map(|(kind, count)| {
            let name = &menu.definitions.get(usize::from(*kind))?.name;
            let name = name.to_lowercase();
            Some(format!("{count} {}", if *count == 1 { name } else { plural(&name) }))
        })
        .collect();
    let plan = session.upgrade_plan(&ids);
    let mut steps = BTreeMap::<(u8, u8), usize>::new();
    for &index in &plan.go {
        let row = &flat[index as usize * 10..];
        *steps.entry((row[0] as u8, row[1] as u8)).or_default() += 1;
    }
    let moves = steps
        .into_iter()
        .map(|((kind, tier), count)| {
            let name = |tier| crate::village_report::tier_name(kind, tier);
            (count, name(tier).to_string(), name(tier + 1).to_string())
        })
        .collect();
    let ramparts = session.rampart_pieces().len();
    let rampart_cost: crate::upgrades::Cost = if ramparts > 0 {
        game_core::World::option_cost_for_flat(WALL, crate::session::RAMPART)
            .chunks_exact(2)
            .map(|pair| (pair[0] as usize, pair[1] * ramparts as i32))
            .collect()
    } else {
        Vec::new()
    };
    GroupFacts {
        names: names.join(", "),
        count: ids.len(),
        plan,
        moves,
        raise: session.raise_plan(&ids),
        ramparts,
        rampart_short: crate::upgrades::short(&rampart_cost, &stocks),
        rampart_cost,
        battle: world.battle_active(),
    }
}

/// "9 × Hut ▸ Cottage".
fn step_row(body: &mut ChildSpawnerCommands, fonts: &UiFonts, count: usize, from: &str, to: &str) {
    body.spawn((
        Text::new(format!("{count} × {from} ")),
        TextFont::from_font_size(15.0),
        TextColor(PAPER_INK),
    ))
    .with_children(|line| {
        line.spawn((
            TextSpan::new("▸"),
            TextFont {
                font: fonts.symbols.clone().into(),
                ..TextFont::from_font_size(14.0)
            },
            TextColor(ledger::INK_SOFT),
        ));
        line.spawn((
            TextSpan::new(format!(" {to}")),
            TextFont::from_font_size(15.0),
            TextColor(PAPER_INK),
        ));
    });
}

fn group_page(
    body: &mut ChildSpawnerCommands,
    fonts: &UiFonts,
    icons: &Handle<Image>,
    facts: &GroupFacts,
) {
    paragraph(body, &facts.names);
    let plan = &facts.plan;
    if plan.go.is_empty() {
        paragraph(body, "Nothing here can be upgraded right now.");
    } else {
        heading(body, fonts, &format!("Upgrade {} of {}", plan.go.len(), facts.count));
        for (count, from, to) in &facts.moves {
            step_row(body, fonts, *count, from, to);
        }
        price_row(body, icons, fonts, &plan.total, &[]);
        let label = if facts.battle {
            "Available after the battle".to_string()
        } else {
            format!("Upgrade {} (U)", plan.go.len())
        };
        button_row(body, |row| {
            act(row, &label, (!facts.battle).then_some(Action::UpgradeGroup), true);
        });
    }
    let notes: Vec<String> = [
        (plan.full, "fully upgraded already"),
        (plan.poor, "more than the stores can pay for"),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, why)| format!("{count} {why}."))
    .collect();
    if !notes.is_empty() {
        muted(body, &notes.join(" "));
    }
    let raise = &facts.raise;
    if raise.pieces + raise.short > 0 {
        heading(body, fonts, "Raise the wall to stone");
        if raise.steps.is_empty() {
            muted(body, &format!("{} pieces are still of wood, but the stores cannot pay for the next tier of even one.", raise.short));
        } else {
            muted(body, &format!(
                "{} timber pieces go up.{}",
                raise.pieces,
                if raise.short > 0 { format!(" {} stop short of stone: the stores run out.", raise.short) } else { String::new() }
            ));
            price_row(body, icons, fonts, &raise.total, &[]);
            button_row(body, |row| {
                act(row, &format!("Raise {} pieces", raise.pieces), (!facts.battle).then_some(Action::RaiseGroup), true);
            });
        }
    }
    if facts.ramparts > 0 {
        heading(body, fonts, &format!("Rampart for {} wall pieces", facts.ramparts));
        muted(body, "A broad wall that rams and engines do 40% less to, with room for a crossbow or a gun on each piece.");
        price_row(body, icons, fonts, &facts.rampart_cost, &facts.rampart_short);
        let ok = facts.rampart_short.is_empty();
        button_row(body, |row| {
            let label = if ok { format!("Make a rampart of {}", facts.ramparts) } else { "Not enough resources".into() };
            act(row, &label, ok.then_some(Action::RampartGroup), false);
        });
    }
    muted(body, "Shift+click adds or removes a building.");
    button_row(body, |row| act(row, "Clear selection", Some(Action::ClearSelection), false));
}

/// A cost: each resource's icon and count, the count red when the stores are short of it.
pub(super) fn cost_row(parent: &mut ChildSpawnerCommands, icons: &Handle<Image>, cost: &[(usize, i32, bool)]) {
    parent
        .spawn(Node {
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(12.0),
            row_gap: Val::Px(4.0),
            ..default()
        })
        .with_children(|row| {
            for &(resource, count, have) in cost {
                row.spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(4.0),
                    ..default()
                })
                .with_children(|item| {
                    item.spawn(icon_node(icons, super::good_icon(resource), 16.0));
                    item.spawn((
                        Text::new(format!(
                            "{count} {}",
                            super::RESOURCES.get(resource).copied().unwrap_or("")
                        )),
                        TextFont::from_font_size(14.0),
                        TextColor(if have { PAPER_INK } else { BAD }),
                    ));
                });
            }
        });
}

/// Amounts per day at full staffing (main.ts `perDay`): a cycle is `cycle` ticks, a day 240, and
/// a better building runs the same recipe faster (`tier_pace_of`); `speed` is the work pace in percent.
fn per_day(cycle: u32, amounts: &[(usize, i32)], tier: u8, speed: u32) -> Vec<(usize, i32)> {
    let pace = f64::from(game_core::tier_pace_of(tier));
    amounts
        .iter()
        .map(|&(r, n)| {
            let day = game_core::DAY as f64;
            (
                r,
                (f64::from(n) * day / f64::from(cycle.max(1)) * f64::from(speed) / 100.0 * pace
                    / 100.0)
                    .round() as i32,
            )
        })
        .collect()
}

fn amounts_text(list: &[(usize, i32)], sign: &str) -> String {
    list.iter()
        .map(|&(r, n)| {
            format!(
                "{sign}{n} {}",
                super::RESOURCES.get(r).copied().unwrap_or("")
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// What a producer makes and uses per day now and at the next tier (main.ts `perDayHtml`).
fn per_day_block(
    parent: &mut ChildSpawnerCommands,
    icons: &Handle<Image>,
    cycle: u32,
    facts: &Facts,
    recipe: &super::Recipe,
) {
    if recipe.outputs.is_empty() {
        return;
    }
    let pace = [0, 1, 2].map(|i| facts.pace.get(i).copied().unwrap_or(100));
    let speed = (u64::from(pace[0]) * u64::from(pace[1]) * u64::from(pace[2]) / 10_000) as u32;
    if speed != 100 {
        let why: Vec<String> = [
            (pace[0] > 100).then(|| format!("upgrades +{}%", pace[0] - 100)),
            (pace[1] < 100).then(|| "no road to the castle: half pace".to_string()),
            (pace[2] < 100).then(|| format!("crew {}% staffed", pace[2])),
        ]
        .into_iter()
        .flatten()
        .collect();
        muted(
            parent,
            &format!("Work pace {speed}% ({}). Included below.", why.join(", ")),
        );
    }
    let up = facts.tier < facts.max_tier;
    for (label, list, sign) in [
        ("MAKES PER DAY", &recipe.outputs, "+"),
        ("USES PER DAY", &recipe.inputs, "−"),
    ] {
        if list.is_empty() {
            continue;
        }
        eyebrow_line(parent, label);
        let now: Vec<(usize, i32, bool)> = per_day(cycle, list, facts.tier, speed)
            .into_iter()
            .map(|(r, n)| (r, n, true))
            .collect();
        cost_row(parent, icons, &now);
        if up {
            muted(
                parent,
                &format!(
                    "Next tier: {}",
                    amounts_text(&per_day(cycle, list, facts.tier + 1, speed), sign)
                ),
            );
        }
    }
}

/// What pressing Upgrade would change (main.ts `upgradeGainsHtml`): each row "what: now → after".
#[allow(clippy::too_many_arguments)]
fn gains_table(
    parent: &mut ChildSpawnerCommands,
    fonts: &UiFonts,
    facts: &Facts,
    name: &str,
    cycle: u32,
    jobs: u32,
    housing: u32,
    recipe: &super::Recipe,
) {
    let (kind, tier) = (facts.kind, facts.tier);
    let t1 = tier + 1;
    let (n0, n1) = (u32::from(tier), u32::from(t1));
    let speed = {
        let p = [0, 1, 2].map(|i| facts.pace.get(i).copied().unwrap_or(100));
        (u64::from(p[0]) * u64::from(p[1]) * u64::from(p[2]) / 10_000) as u32
    };
    let mut rows: Vec<(&str, String, String)> = Vec::new();
    let hp = facts.health.1 as f32;
    let hp1 = hp * (1.0 + 0.8 * f32::from(t1)) / (1.0 + 0.8 * f32::from(tier));
    rows.push((
        "Health",
        format!("{}", hp.round()),
        format!("{}", hp1.round()),
    ));
    if cycle > 0 && !recipe.outputs.is_empty() {
        rows.push((
            "Makes per day",
            amounts_text(&per_day(cycle, &recipe.outputs, tier, speed), ""),
            amounts_text(&per_day(cycle, &recipe.outputs, t1, speed), ""),
        ));
        if !recipe.inputs.is_empty() {
            rows.push((
                "Uses per day",
                amounts_text(&per_day(cycle, &recipe.inputs, tier, speed), ""),
                amounts_text(&per_day(cycle, &recipe.inputs, t1, speed), ""),
            ));
        }
    }
    if jobs > 0 {
        rows.push((
            "Workers",
            (jobs * (n0 + 1)).to_string(),
            (jobs * (n1 + 1)).to_string(),
        ));
    }
    if cycle > 0 && jobs > 0 {
        let each = |t: u8| {
            format!(
                "{}%",
                (game_core::tier_pace_of(t) as f32 / f32::from(t + 1)).round()
            )
        };
        rows.push(("Work done per worker", each(tier), each(t1)));
    }
    if housing > 0 {
        rows.push((
            "Housing",
            format!("{} people", game_core::beds_of(kind, tier)),
            format!("{} people", game_core::beds_of(kind, t1)),
        ));
    }
    let amenities = game_core::amenities_flat();
    if let Some(serves) = amenities
        .chunks(3)
        .find(|a| a[0] == i32::from(kind))
        .map(|a| a[1])
    {
        rows.push((
            "Serves",
            format!("{} villagers", serves * (i32::from(tier) + 1)),
            format!("{} villagers", serves * (i32::from(t1) + 1)),
        ));
    }
    match name {
        "Fire Station" => {
            let (a, b) = (game_core::station_of(tier), game_core::station_of(t1));
            rows.push(("Firefighters", format!("{}", a[0]), format!("{}", b[0])));
            rows.push(("Reach", format!("{}", a[1]), format!("{}", b[1])));
        }
        "Forester" => {
            rows.push((
                "Planting zone",
                format!("{} wide", game_core::forester_zone_of(tier)),
                format!("{} wide", game_core::forester_zone_of(t1)),
            ));
            let cycles = |t: u8| {
                format!(
                    "{}",
                    (240.0 / cycle.max(1) as f32 * game_core::tier_pace_of(t) as f32 / 100.0)
                        .round()
                )
            };
            rows.push(("Cycles per day", cycles(tier), cycles(t1)));
        }
        "Storehouse" => rows.push((
            "Storage per resource",
            format!("+{}", 250 * (n0 + 1)),
            format!("+{}", 250 * (n1 + 1)),
        )),
        "Chapel" => rows.push((
            "Burial plots",
            (6 * (n0 + 1)).to_string(),
            (6 * (n1 + 1)).to_string(),
        )),
        "Graveyard" => rows.push((
            "Burial plots",
            (20 * (n0 + 1)).to_string(),
            (20 * (n1 + 1)).to_string(),
        )),
        "Infirmary" => rows.push((
            "Beds",
            (4 * (n0 + 1)).to_string(),
            (4 * (n1 + 1)).to_string(),
        )),
        "Gate" if tier == 1 => {
            rows.push(("Gate", "open".into(), "can be shut against raiders".into()))
        }
        _ => {}
    }
    match kind {
        TOWN_HALL => {
            rows.push((
                "Storage per resource",
                (600 + 200 * n0).to_string(),
                (600 + 200 * n1).to_string(),
            ));
            rows.push((
                "Guards",
                (2 * (n0 + 1)).to_string(),
                (2 * (n1 + 1)).to_string(),
            ));
        }
        3 => rows.push((
            "Garrison",
            (2 * (n0 + 1) + 2).to_string(),
            (2 * (n1 + 1) + 2).to_string(),
        )),
        26 => rows.push((
            "Garrison",
            (4 * (n0 + 1) + 4).to_string(),
            (4 * (n1 + 1) + 4).to_string(),
        )),
        BARRACKS => {
            let now = [
                "spearmen, archers",
                "+ swordsmen",
                "+ knights",
                "+ catapults",
            ];
            let next = ["+ swordsmen", "+ knights", "+ catapults", ""];
            let t = usize::from(tier).min(3);
            rows.push(("Trains", now[t].into(), next[t].into()));
        }
        _ => {}
    }
    let (fp0, fp1) = (
        game_core::footprint(kind, tier),
        game_core::footprint(kind, t1),
    );
    if fp1 > fp0 + 0.05 {
        rows.push(("Room it takes", format!("{fp0:.1}"), format!("{fp1:.1}")));
    }
    let (fl0, fl1) = (
        game_core::flammability_of(kind, tier),
        game_core::flammability_of(kind, t1),
    );
    if fl1 < fl0 - 0.005 {
        rows.push((
            "Fire risk",
            format!("{}%", (fl0 * 100.0).round()),
            format!("{}%", (fl1 * 100.0).round()),
        ));
    }
    // What the building is for comes first and large, the rest in a table under it.
    let mut gains: Vec<Gain> = rows.into_iter().map(|(label, now, after)| Gain::new(label, now, after)).collect();
    let main = (0..gains.len()).min_by_key(|&index| {
        MAIN_GAINS.iter().position(|label| *label == gains[index].label).unwrap_or(MAIN_GAINS.len())
    });
    let words = |text: &str, colour: Color, size: f32| {
        (Text::new(text), TextFont::from_font_size(size), TextColor(colour))
    };
    if let Some(gain) = main.map(|index| gains.remove(index)) {
        parent
            .spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(1.0),
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                    border: UiRect::vertical(Val::Px(1.0)),
                    ..default()
                },
                BorderColor::all(PAPER_EDGE),
            ))
            .with_children(|tile| {
                tile.spawn(words(gain.label, ledger::INK_SOFT, 13.0));
                tile.spawn(Node {
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(9.0),
                    ..default()
                })
                .with_children(|row| {
                    let long = gain.now.chars().count() + gain.after.chars().count() > 26;
                    let size = if long { 15.0 } else { 20.0 };
                    row.spawn(words(&gain.now, ledger::INK_SOFT, size));
                    row.spawn(arrow(fonts, 13.0));
                    row.spawn(words(&gain.after, GOOD, size));
                });
            });
    }
    parent
        .spawn(Node {
            display: Display::Grid,
            grid_template_columns: vec![
                GridTrack::auto(),
                GridTrack::px(44.0),
                GridTrack::auto(),
                GridTrack::auto(),
                GridTrack::flex(1.0),
            ],
            column_gap: Val::Px(8.0),
            row_gap: Val::Px(3.0),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|grid| {
            for gain in &gains {
                grid.spawn(words(gain.label, ledger::INK_SOFT, 13.0));
                gain_bar(grid, gain.grown());
                grid.spawn((
                    words(&gain.now, PAPER_INK, 13.5),
                    Node { justify_self: JustifySelf::End, ..default() },
                ));
                grid.spawn(arrow(fonts, 11.0));
                grid.spawn(words(&gain.after, GOOD, 14.0));
            }
        });
}

/// What a building is there for, the most telling first: that gain is shown large.
const MAIN_GAINS: [&str; 13] = [
    "Trains",
    "Housing",
    "Storage per resource",
    "Garrison",
    "Makes per day",
    "Serves",
    "Beds",
    "Burial plots",
    "Firefighters",
    "Planting zone",
    "Gate",
    "Reach",
    "Health",
];

/// One thing that the next tier changes.
struct Gain {
    label: &'static str,
    now: String,
    after: String,
}

impl Gain {
    /// The unit is said once: "150 ▸ 375 grain".
    fn new(label: &'static str, now: String, after: String) -> Self {
        let unit = |text: &str| text.split_once(' ').map(|(_, unit)| unit.to_string());
        let single = !now.contains(',');
        let now = match unit(&now).filter(|own| single && Some(own) == unit(&after).as_ref()) {
            Some(own) => now[..now.len() - own.len() - 1].to_string(),
            None => now,
        };
        Self { label, now, after }
    }

    /// The two figures, for the bar; none when there is nothing to compare.
    fn grown(&self) -> Option<(f32, f32)> {
        let figure = |text: &str| {
            let text = text.trim_start_matches('+');
            let end = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
            text[..end].parse::<f32>().ok()
        };
        Some((figure(&self.now)?, figure(&self.after)?)).filter(|(now, after)| now.max(*after) > 0.0)
    }
}

/// How much there is now, and in green what the upgrade adds, or (a fire's risk) what is left of it.
fn gain_bar(parent: &mut ChildSpawnerCommands, figures: Option<(f32, f32)>) {
    parent
        .spawn((
            Node { height: Val::Px(6.0), border_radius: BorderRadius::all(Val::Px(1.0)), overflow: Overflow::clip(), ..default() },
            BackgroundColor(if figures.is_some() { PAPER_2 } else { Color::NONE }),
        ))
        .with_children(|bar| {
            let Some((now, after)) = figures else { return };
            let most = now.max(after);
            let part = |share: f32, colour: Color| {
                (Node { width: Val::Percent(share * 100.0), height: Val::Percent(100.0), ..default() }, BackgroundColor(colour))
            };
            bar.spawn(part(now.min(after) / most, if after < now { GOOD } else { GOLD_EDGE }));
            bar.spawn(part((after - now).max(0.0) / most, GOOD));
        });
}

pub(super) fn button_row(parent: &mut ChildSpawnerCommands, build: impl FnOnce(&mut ChildSpawnerCommands)) {
    parent
        .spawn(Node {
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(5.0),
            row_gap: Val::Px(5.0),
            ..default()
        })
        .with_children(build);
}

/// A sheet button; without an action it is the browser's `disabled` (faded, does nothing).
pub(super) fn act(parent: &mut ChildSpawnerCommands, label: &str, action: Option<Action>, primary: bool) {
    let on = action.is_some();
    let (background, edge, ink) = match (on, primary) {
        (true, true) => (
            GOLD,
            Color::srgb_u8(109, 77, 24),
            Color::srgb_u8(29, 21, 13),
        ),
        (true, false) => (PAPER_2, PAPER_INK, PAPER_INK),
        (false, _) => (PAPER_2, FADED, FADED),
    };
    let mut button = parent.spawn((
        Node {
            flex_grow: 1.0,
            justify_content: JustifyContent::Center,
            padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        },
        BackgroundColor(background),
        BorderColor::all(edge),
        children![(
            Text::new(label),
            TextFont::from_font_size(15.0),
            TextColor(ink),
        )],
    ));
    if let Some(action) = action {
        if let Some(tip) = super::tip_of(&action) {
            button.insert(crate::tooltip::Tip::new(tip));
        }
        button.insert((
            Interaction::None,
            FocusPolicy::Block,
            crate::audio::ClickSound,
            action,
        ));
        if primary {
            button.insert(GoldStyle);
        } else {
            button.insert(ledger::PaperStyle);
        }
    }
}

/// A design option's words, for the page.
struct OptionLine {
    bit: u8,
    n: String,
    d: String,
    t: u8,
}

/// Why an option cannot be added (main.ts `optionBlockText`).
pub(crate) fn option_block(code: i32, name: &str) -> &'static str {
    let gun = name.to_lowercase().contains("gun");
    match code {
        -11 => "needs a Barracks",
        -12 if gun => "needs a Barracks that builds catapults",
        -12 => "needs a Barracks that trains knights",
        -33 => "one weapon here: remove the other first",
        -34 => "needs the Rampart first",
        _ => "not now",
    }
}
