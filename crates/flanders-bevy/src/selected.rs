//! The Selected page of a standing building, as the browser's `updateSelection`: what it is,
//! its condition, what it does (production, workers, garrison, field, gate), then Repair,
//! Upgrade and Demolish with their costs. The page is rebuilt only when something it says
//! changes; the condition and production bars move every frame without a rebuild.
#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.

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
    gate: Option<bool>,
    road: bool,
    repair: Option<Vec<(usize, i32, bool)>>,
    upgrade: Option<Vec<(usize, i32, bool)>>,
    battle: bool,
    refund: String,
    notice: &'static str,
}

fn costs(flat: &[i32], stocks: &[i32]) -> Vec<(usize, i32, bool)> {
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

fn gather(session: &Session, index: u32, tier: u8, max_tier: u8) -> Option<Facts> {
    let world = session.world();
    let buildings = world.buildings_flat();
    let row = buildings.get(index as usize * 10..index as usize * 10 + 10)?;
    let kind = row[0] as u8;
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
        garrison: matches!(kind, TOWER | KEEP).then(|| {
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
        gate: (kind == GATE).then(|| tier >= 2 && world.gates_shut_flat().contains(&index)),
        road: world
            .road_access_flat()
            .get(index as usize)
            .is_none_or(|&access| access != 0),
        repair: (hp[0] < hp[1] * 0.995 && !burning)
            .then(|| costs(&world.repair_cost(index), &stocks)),
        upgrade: (tier < max_tier)
            .then(|| costs(&game_core::upgrade_cost_flat(kind, tier + 1), &stocks)),
        battle,
        refund: session.demolition_tip().unwrap_or_default(),
        notice: session.building_notice(),
    })
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update_details(
    mut commands: Commands,
    menu: Res<ConstructionMenu>,
    session: Option<NonSend<Session>>,
    fonts: Res<UiFonts>,
    atlas: Option<Res<ledger::IconAtlas>>,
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
    let kind = session.world().buildings_flat()[index as usize * 10] as u8;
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
    let Some(facts) = gather(&session, index, tier, definition.max_tier) else {
        return;
    };
    if seen.as_ref() == Some(&facts) && node.display == Display::Flex {
        return;
    }
    node.display = Display::Flex;
    commands.entity(entity).despawn_children();
    let name = definition.name.clone();
    let description = definition.desc.clone();
    let (cycle, jobs, housing) = (definition.cycle, definition.jobs, definition.housing);
    let icons = atlas.0.clone();
    let page = facts.clone();
    *seen = Some(facts);
    commands.entity(entity).with_children(|body| {
        let facts = &page;
        muted(body, &name);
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
            stat_row(body, &[(format!("{inside} / {cap}"), "archers inside"), (free.to_string(), "archers free in the barracks")]);
            button_row(body, |row| {
                act(row, "+ Archer", (inside < cap && free > 0).then_some(Action::Garrison(GarrisonOrder::More)), false);
                act(row, "− Archer", (inside > 0).then_some(Action::Garrison(GarrisonOrder::Fewer)), false);
                act(row, "Fill", (inside < cap && free > 0).then_some(Action::Garrison(GarrisonOrder::Fill)), false);
                act(row, "Empty", (inside > 0).then_some(Action::Garrison(GarrisonOrder::Empty)), false);
            });
            muted(
                body,
                if inside == 0 {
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
            let ok = upgrade.iter().all(|(_, _, have)| *have);
            button_row(body, |row| {
                act(row, if ok { "Upgrade" } else { "Not enough resources" }, ok.then_some(Action::Upgrade), true);
            });
        } else {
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
