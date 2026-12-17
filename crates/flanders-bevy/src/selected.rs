//! The Selected page of a standing building, as the browser's `updateSelection`: what it is,
//! its condition, what it does (production, workers, garrison, field, gate), then Repair,
//! Upgrade and Demolish with their costs. The page is rebuilt only when something it says
//! changes; the condition and production bars move every frame without a rebuild.
#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.

use std::collections::BTreeMap;

use bevy::{prelude::*, ui::FocusPolicy};

use super::{
    Action, BUILDING_ICONS, CATEGORIES, ConstructionMenu, PAPER_EDGE, PAPER_INK, WorkerOrder,
    icon_node, ledger,
};
use crate::{session::Session, ui_fonts::UiFonts, village_report};

const PAPER_2: Color = Color::srgb_u8(228, 213, 176);
const GOLD: Color = Color::srgb_u8(217, 181, 106);
const GOLD_SOFT: Color = Color::srgb_u8(234, 205, 140);
const BAD: Color = Color::srgb_u8(176, 62, 46);
const FADED: Color = Color::srgba_u8(56, 40, 26, 110);

/// The browser's `STATUS` (data.ts): what a workplace is doing.
const STATUS: [&str; 9] = [
    "Working",
    "Waiting for materials",
    "Resource exhausted",
    "Storage full",
    "Idle",
    "Drawn up",
    "Lowered for an army",
    "Deposit dormant",
    "Waiting for stock above reserve",
];

const TOWER: u8 = 3;
const KEEP: u8 = 26;
const FIELD: u8 = 1;
const GATE: u8 = 22;
const TOWN_HALL: u8 = 15;
const ROAD: u8 = 37;
const LIBRARY: u8 = 51;
const BARRACKS: u8 = 19;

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
    drawbridge: Option<bool>,
    wall_run: Option<(usize, bool)>,
    wall_brush: Option<crate::walls::WallBrush>,
    wall_group_selected: bool,
    wall_undo: bool,
    road: bool,
    road_stretch: Option<(usize, bool)>,
    kingdom_roads: Option<KingdomRoads>,
    repair: Option<Vec<(usize, i32, bool)>>,
    upgrade: Option<Vec<(usize, i32, bool)>>,
    construction: Option<[u32; 5]>,
    battle: bool,
    refund: String,
    notice: &'static str,
    /// The town hall's realm: `realm_flat`, and the focus in force (name, effect).
    realm: Option<(Vec<i32>, Option<(String, String)>)>,
    /// The rally point: which (0 barracks, 1 castle), where, and whether the player chose it.
    rally: Option<(u8, i32, i32, bool)>,
    /// The Library's studies.
    library: Option<Vec<super::army_menu::LibraryRow>>,
    /// Design options: built, the tier it needs reached, what blocks it (`option_blocker`), price.
    options: Vec<(bool, bool, i32, Vec<(usize, i32, bool)>)>,
    /// The barracks' lord: none yet, or (name, `hero_flat`).
    hero: Option<Option<(String, Vec<u32>)>>,
}

type MaterialCost = Vec<(usize, i32, bool)>;

#[derive(PartialEq, Clone, Debug)]
struct KingdomRoads {
    counts: Vec<u32>,
    surfaces: Vec<(u8, MaterialCost)>,
    designs: Vec<(String, bool, bool)>,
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

fn gather(
    session: &Session,
    choices: &super::village_choices::Definitions,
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
        drawbridge: world.drawbridge_raised(index),
        wall_run: None,
        wall_brush: session.wall_brush(),
        wall_group_selected: session.wall_group_selected(),
        wall_undo: session.can_undo_wall_stroke(),
        road: world
            .road_access_flat()
            .get(index as usize)
            .is_none_or(|&access| access != 0),
        road_stretch: None,
        kingdom_roads: None,
        repair: (hp[0] < hp[1] * 0.995 && !burning)
            .then(|| costs(&world.repair_cost(index), &stocks)),
        upgrade: (tier < max_tier && construction.is_none())
            .then(|| costs(&game_core::upgrade_cost_flat(kind, tier + 1), &stocks)),
        construction,
        battle,
        refund: session.demolition_tip().unwrap_or_default(),
        notice: session.building_notice(),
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
) {
    let (Some(session), Some(atlas), Some(details)) = (session, atlas, details) else {
        return;
    };
    let (entity, mut node) = details.into_inner();
    let shown = menu.shown && menu.pane == ledger::Pane::Selected;
    if session.selected_ruin().is_some() && shown {
        set_text(&mut eyebrow, "RUINS".into());
    }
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
                && facts.wall_brush == session.wall_brush() && facts.wall_group_selected == session.wall_group_selected()
                && facts.wall_undo == session.can_undo_wall_stroke())
        {
            return;
        }
        *roads_read = Some(road_key);
    } else {
        *roads_read = None;
    }
    let Some(mut facts) = gather(&session, &choices, index, tier, definition.max_tier) else {
        return;
    };
    if matches!(kind, 2 | 21 | 22) {
        let run = crate::walls::connected_run(world, index);
        facts.wall_run = Some((
            run.len(),
            run.iter().any(|piece| piece.kind != 21 && piece.tier < 2),
        ));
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
        facts.road_stretch = Some((pieces.len(), joined));
        if tier < definition.max_tier {
            facts.upgrade = Some(resurfacing_cost(&tiers, tier + 1, &stocks));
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
                let on = counts[4 + bit] == counts[9];
                (option.n.clone(), on, on || tiers.iter().any(|&tier| tier >= option.t))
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
            muted(body, &eta);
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
                    "Each crossbowman takes one archer, one iron and one tool. Standing them down returns the equipment."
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
        if let Some(raised) = facts.drawbridge {
            heading(body, &fonts, "Drawbridge");
            button_row(body, |row| {
                act(
                    row,
                    if raised { "Lower the drawbridge" } else { "Raise the drawbridge" },
                    Some(Action::ToggleDrawbridge),
                    true,
                );
            });
        }
        if let Some((count, timber)) = facts.wall_run {
            heading(body, &fonts, "Connected fortifications");
            muted(body, &format!("{count} connected pieces."));
            if count > 1 {
                button_row(body, |row| {
                    let label = if facts.wall_group_selected { "Clear run selection" } else { "Select connected walls" };
                    act(row, label, Some(Action::SelectWallRun), facts.wall_group_selected);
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
            eyebrow_line(body, &format!("SOIL {soil}% RICH · {}", if resting { "RESTING" } else { "SOWN" }));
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
            if want <= 0 {
                button_row(body, |row| {
                    act(
                        row,
                        &format!("Same for all {name}"),
                        Some(Action::WorkAll { kind: Some(facts.kind), pause: want == 0 }),
                        false,
                    );
                });
            }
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
        }
        if let Some((realm, focus)) = &facts.realm {
            realm_page(body, &fonts, realm, focus.as_ref());
        }
        if let Some(roads) = &facts.kingdom_roads {
            heading(body, &fonts, "Kingdom roads");
            let counts = &roads.counts;
            muted(body, &format!("{} of {} road pieces reach the castle.", counts[8], counts[9]));
            for (tier, cost) in &roads.surfaces {
                let name = village_report::tier_name(ROAD, *tier);
                cost_row(body, &icons, cost);
                let affordable = cost.iter().all(|(_, _, have)| *have);
                button_row(body, |row| {
                    act(row, &format!("Resurface all roads as {name}"), affordable.then_some(Action::ResurfaceRoads(*tier)), false);
                });
            }
            for (bit, (name, on, ready)) in roads.designs.iter().enumerate() {
                let verb = if *on { "Remove" } else { "Add" };
                button_row(body, |row| {
                    act(row, &format!("{verb} {name} on kingdom roads"), ready.then_some(Action::AllRoadOptions(bit as u8, !on)), false);
                });
            }
        }
        if let Some((pieces, joined)) = facts.road_stretch {
            heading(body, &fonts, "Road stretch");
            let access = if joined { "reaches the castle" } else { "needs a connection to the castle" };
            muted(body, &format!("{pieces} road pieces · {access}. Changes apply up to the next junction."));
        }
        if !facts.options.is_empty() {
            heading(body, &fonts, if matches!(facts.kind, 47 | 49) { "Upgrades" } else { "Design options" });
            for ((on, reached, blocker, cost), option) in facts.options.iter().zip(&options) {
                let afford = cost.iter().all(|(_, _, have)| *have);
                let ok = *on || (*reached && *blocker == 0 && afford);
                button_row(body, |row| {
                    act(
                        row,
                        &format!("{} {}", if *on { "✓" } else { "✗" }, option.n),
                        ok.then_some(Action::DesignOption(option.bit, !*on)),
                        false,
                    );
                });
                if !*reached {
                    muted(body, &format!("needs {}", village_report::tier_name(facts.kind, option.t)));
                } else if *blocker != 0 {
                    muted(body, option_block(*blocker, &option.n));
                } else if *on {
                    muted(body, "built — click to remove");
                } else {
                    cost_row(body, &icons, cost);
                }
                if matches!(facts.kind, 47 | 49) {
                    muted(body, &option.d);
                }
            }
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
            heading(
                body,
                &fonts,
                &format!("Upgrade to {}", village_report::tier_name(facts.kind, facts.tier + 1)),
            );
            cost_row(body, &icons, upgrade);
            let label = if facts.kind == ROAD {
                "Resurface the stretch"
            } else {
                gains_table(body, facts, &name, cycle, jobs, housing, &recipe);
                "Upgrade"
            };
            let ok = upgrade.iter().all(|(_, _, have)| *have);
            button_row(body, |row| {
                act(row, if ok { label } else { "Not enough resources" }, ok.then_some(Action::Upgrade), true);
            });
        } else if facts.construction.is_none() {
            paragraph(body, "Fully upgraded.");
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
        if !facts.notice.is_empty() {
            muted(body, facts.notice);
        }
    });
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
            "Renown {renown}{rise}. Renown comes from your people, your hall, camps and lairs cleared, mineshafts held and years survived. Bandits raid a titled village harder."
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

fn muted(parent: &mut ChildSpawnerCommands, text: &str) {
    parent.spawn((
        Text::new(text),
        TextFont::from_font_size(13.5),
        TextColor(ledger::INK_SOFT),
    ));
}

fn paragraph(parent: &mut ChildSpawnerCommands, text: &str) {
    parent.spawn((
        Text::new(text),
        TextFont::from_font_size(15.0),
        TextColor(PAPER_INK),
    ));
}

fn eyebrow_line(parent: &mut ChildSpawnerCommands, text: &str) {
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

fn heading(parent: &mut ChildSpawnerCommands, fonts: &UiFonts, text: &str) {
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
fn stat_row(parent: &mut ChildSpawnerCommands, cells: &[(String, &str)]) {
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
                    cell.spawn((
                        Text::new(*label),
                        TextFont::from_font_size(12.0),
                        TextColor(ledger::INK_SOFT),
                    ));
                });
            }
        });
}

/// A cost: each resource's icon and count, the count red when the stores are short of it.
fn cost_row(parent: &mut ChildSpawnerCommands, icons: &Handle<Image>, cost: &[(usize, i32, bool)]) {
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
                    item.spawn(icon_node(icons, BUILDING_ICONS + resource, 16.0));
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
    eyebrow_line(parent, "AFTER THE UPGRADE");
    parent
        .spawn(Node {
            display: Display::Grid,
            grid_template_columns: vec![
                GridTrack::auto(),
                GridTrack::flex(1.0),
                GridTrack::auto(),
                GridTrack::flex(1.0),
            ],
            column_gap: Val::Px(6.0),
            row_gap: Val::Px(2.0),
            ..default()
        })
        .with_children(|grid| {
            for (label, now, after) in rows {
                for (text, colour, size) in [
                    (label.to_string(), ledger::INK_SOFT, 12.5),
                    (now, PAPER_INK, 13.0),
                    ("→".to_string(), ledger::INK_SOFT, 13.0),
                    (after, PAPER_INK, 13.5),
                ] {
                    grid.spawn((
                        Text::new(text),
                        TextFont::from_font_size(size),
                        TextColor(colour),
                    ));
                }
            }
        });
}

fn button_row(parent: &mut ChildSpawnerCommands, build: impl FnOnce(&mut ChildSpawnerCommands)) {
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
fn act(parent: &mut ChildSpawnerCommands, label: &str, action: Option<Action>, primary: bool) {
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
