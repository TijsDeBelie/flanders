use bevy::prelude::*;
use serde::Deserialize;

use super::{
    Action, PAPER_EDGE, PAPER_INK, RESOURCES, button, button_marked, icon_node,
    ledger::{INK_SOFT, heading, subheading},
};
use crate::session::Session;

/// A study made at the Library (tactics.rs `military_upgrades`).
#[derive(Deserialize)]
struct Study {
    id: u8,
    name: String,
    desc: String,
    tier: u8,
    prereq: u16,
    cost: Vec<(usize, i32)>,
}

/// The army's studies among the Library's (research.ts: the armoury's eight and these).
const ARMY_STUDIES: [&str; 3] = ["Drill manuals", "Yew longbows", "Ballistics"];
const LIBRARY: u8 = 51;
const LIBRARY_TIERS: [&str; 4] = ["Scriptorium", "Library", "Great Library", "University"];

/// What a study's line says: "Studied", what it still needs, or "Ready to study at the Library"
/// (research.ts `studyLock`). The bool says whether it can be made now.
fn study_state(
    s: &Study,
    all: &[Study],
    tech: u16,
    library: i32,
    stocks: &[i32],
) -> (String, bool) {
    if tech & (1 << s.id) != 0 {
        return ("Studied".into(), false);
    }
    if library < 0 {
        return ("Needs a Library".into(), false);
    }
    if library < i32::from(s.tier) {
        return (
            format!("Needs a {}", LIBRARY_TIERS[usize::from(s.tier).min(3)]),
            false,
        );
    }
    if tech & s.prereq != s.prereq {
        let missing = all
            .iter()
            .filter(|o| s.prereq & (1 << o.id) != 0 && tech & (1 << o.id) == 0)
            .map(|o| o.name.as_str())
            .collect::<Vec<_>>()
            .join(" and ");
        return (format!("Study {missing} first"), false);
    }
    if s.cost
        .iter()
        .any(|&(r, n)| stocks.get(r).copied().unwrap_or(0) < n)
    {
        return ("Not enough supplies".into(), false);
    }
    ("Ready to study at the Library".into(), true)
}

/// A line of the Library's page: a study, what it costs, and what it still needs.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct LibraryRow {
    pub(super) id: u8,
    pub(super) name: String,
    pub(super) desc: String,
    pub(super) cost: Vec<(usize, i32)>,
    pub(super) done: bool,
    /// '' when it can be made now, else what it needs (research.ts `studyLock`).
    pub(super) lock: String,
    pub(super) army: bool,
}

#[derive(Deserialize)]
struct Unit {
    id: u8,
    name: String,
    cost: Vec<(usize, i32)>,
    time: u32,
}

pub(super) struct ArmyMenu {
    units: Vec<Unit>,
    studies: Vec<Study>,
    pub(super) open: bool,
    pub(super) selected: Option<u32>,
    additional: Vec<u32>,
    pub(super) notice: &'static str,
    /// The muster box's counts per kind.
    pub(super) muster: [u32; 8],
    /// The split box's counts per kind (spearmen, archers, swordsmen, knights, catapults, rams).
    pub(super) split: [u32; 6],
}

impl ArmyMenu {
    pub(super) fn load() -> Self {
        let mut units: Vec<Unit> =
            serde_json::from_str(&game_core::units()).expect("valid unit catalog");
        units.retain(|unit| unit.time > 0);
        let studies: Vec<Study> =
            serde_json::from_str(&game_core::military_upgrades()).expect("valid study catalog");
        Self {
            units,
            studies,
            open: false,
            selected: None,
            additional: Vec::new(),
            notice: "",
            muster: [0; 8],
            split: [0; 6],
        }
    }

    pub(super) fn choose_next(&mut self, world: &game_core::World) {
        let armies = home_armies(world);
        self.selected = armies
            .iter()
            .copied()
            .find(|id| self.selected.is_none_or(|old| *id > old))
            .or_else(|| armies.first().copied());
        self.notice = "";
        self.additional.clear();
        self.split = [0; 6];
    }

    pub(super) fn selection(&self) -> impl Iterator<Item = u32> + '_ {
        self.selected.into_iter().chain(self.additional.iter().copied())
    }

    pub(super) fn select(&mut self, ids: &[u32], add: bool, toggle: bool) {
        let mut group: Vec<_> = if add { self.selection().collect() } else { Vec::new() };
        for &id in ids {
            if let Some(position) = group.iter().position(|&selected| selected == id) {
                if toggle {
                    group.remove(position);
                }
            } else {
                group.push(id);
            }
        }
        self.selected = group.first().copied();
        self.additional = group.into_iter().skip(1).collect();
        self.notice = "";
        self.split = [0; 6];
    }

    pub(super) fn march_group(&mut self, session: &mut Session, at: Vec2, keep_spacing: bool) {
        if session.foe_near(at) {
            let armies: Vec<u32> = self.selection().collect();
            session.defend_with(&armies);
            return;
        }
        let positions = session.world().det_flat();
        let armies: Vec<_> = self.selection().filter_map(|id| {
            let row = positions.chunks_exact(17).find(|row| row[0] as u32 == id)?;
            Some((id, Vec2::new(row[1], row[2])))
        }).collect();
        if armies.len() <= 1 {
            self.apply(session, ArmyAction::March(at));
            return;
        }
        // The first army takes the click itself (battlefield.ts `marchDestination`): the others
        // keep their places beside it, or gather round it.
        let leader = armies[0].1;
        for (index, (id, position)) in armies.iter().copied().enumerate() {
            let offset = if keep_spacing {
                position - leader
            } else if index > 0 {
                let step = index as f32;
                Vec2::from_angle(step * 2.4) * (3.0 + 2.0 * step.sqrt())
            } else {
                Vec2::ZERO
            };
            self.notice = session.apply_army_order(ArmyAction::March(at + offset), Some(id)).0;
        }
    }

    /// Every study of the village for the Library's page (main.ts `libraryHtml`).
    pub(super) fn library_rows(&self, world: &game_core::World) -> Vec<LibraryRow> {
        let library = world
            .buildings_flat()
            .chunks_exact(10)
            .filter(|b| b[0] as u8 == LIBRARY)
            .map(|b| b[1] as i32)
            .max()
            .unwrap_or(-1);
        let (tech, stocks) = (world.military_tech(), world.stocks());
        self.studies
            .iter()
            .map(|s| {
                let done = tech & (1 << s.id) != 0;
                let (line, ready) = study_state(s, &self.studies, tech, library, &stocks);
                LibraryRow {
                    id: s.id,
                    name: s.name.clone(),
                    desc: s.desc.clone(),
                    cost: s.cost.clone(),
                    done,
                    lock: if ready || done { String::new() } else { line },
                    army: s.id < 8 || ARMY_STUDIES.contains(&s.name.as_str()),
                }
            })
            .collect()
    }

    pub(super) fn apply(&mut self, session: &mut Session, order: ArmyAction) {
        match order {
            ArmyAction::Select => {
                self.choose_next(session.world());
                return;
            }
            ArmyAction::Pick(row) => {
                let selected = home_armies(session.world()).get(usize::from(row)).copied();
                self.select(selected.as_slice(), false, false);
                return;
            }
            ArmyAction::SplitStep(kind, delta) => {
                let k = usize::from(kind).min(5);
                let most = self
                    .selected
                    .and_then(|id| session.army_units(id))
                    .map_or(0, |units| units[k]);
                self.split[k] =
                    (i64::from(self.split[k]) + i64::from(delta)).clamp(0, i64::from(most)) as u32;
                self.notice = "";
                return;
            }
            ArmyAction::MusterStep(kind, delta) => {
                let home = session.world().army();
                let k = usize::from(kind).min(7);
                let most = home.get(k).copied().unwrap_or(0);
                self.muster[k] =
                    (i64::from(self.muster[k]) + i64::from(delta)).clamp(0, i64::from(most)) as u32;
                self.notice = "";
                return;
            }
            _ => {}
        }
        let order = match order {
            ArmyAction::Muster(_) => ArmyAction::Muster(self.muster),
            ArmyAction::SplitOff(_) => ArmyAction::SplitOff(self.split),
            order => order,
        };
        if matches!(order, ArmyAction::SplitOff(_)) {
            self.split = [0; 6];
        }
        if matches!(order, ArmyAction::Recall | ArmyAction::Halt) && !self.additional.is_empty() {
            let ids: Vec<_> = self.selection().collect();
            for id in ids {
                self.notice = session.apply_army_order(order, Some(id)).0;
            }
            return;
        }
        let (notice, formed) = session.apply_army_order(order, self.selected);
        self.notice = notice;
        if formed.is_some() {
            self.selected = formed;
            self.additional.clear();
            self.muster = [0; 8];
        }
    }
}

/// What an army is doing (field.ts `STATE_TEXT`, main.ts `updateDets`), from its row in
/// `det_flat`; `slowed` while its foot soldiers wait for riders or engines.
fn army_state(army: &[f32], slowed: bool) -> String {
    const STATES: [&str; 11] = [
        "Waiting for orders",
        "Marching",
        "Felling trees",
        "Building a bridge",
        "Crossing by boat",
        "Arrived, ready to attack",
        "Waiting for materials",
        "Returning home",
        "Fighting in the battle",
        "Route blocked: it will try again, or give it another order",
        "Taking position",
    ];
    let state = army[8] as usize;
    let text = STATES.get(state).copied().unwrap_or("On its way");
    if state == 1 && army[10] == 0.0 {
        return "Waiting for its riders and engines".into();
    }
    if slowed && matches!(state, 1 | 7) {
        let engines = army[7] + army[16] > 0.0;
        let who = if engines { "siege engines" } else { "riders" };
        return format!("{text} at the pace of its {who}");
    }
    if matches!(state, 2 | 3) {
        return format!("{text} ({:.0}%)", army[11] * 100.0);
    }
    text.into()
}

pub(super) fn home_armies(world: &game_core::World) -> Vec<u32> {
    world
        .det_flat()
        .chunks_exact(17)
        .zip(world.det_ally_flat())
        .filter_map(|(army, ally)| (ally == 0).then_some(army[0] as u32))
        .collect()
}

#[derive(Clone, Copy)]
pub(crate) enum ArmyAction {
    Train(u8),
    Cancel(u8),
    Form,
    /// Form an army of these many of each kind (the muster box).
    Muster([u32; 8]),
    /// Change the muster box's count of a kind.
    MusterStep(u8, i8),
    /// Select the field army in this row of the list.
    Pick(u8),
    /// Allow or forbid automatic bridge shortcuts.
    Bridges,
    /// Make a study at the Library.
    Study(u8),
    Select,
    Recall,
    Halt,
    /// Split the selected army in two halves.
    Split,
    /// Split the selected army by pace (T).
    SplitPace,
    /// Join the nearest other army (J).
    Merge,
    /// Change the split box's count of a kind.
    SplitStep(u8, i8),
    /// Split these many of each kind off the selected army (the split box).
    SplitOff([u32; 6]),
    March(Vec2),
}

#[derive(Component)]
pub(super) struct ArmyPanel;
#[derive(Component)]
pub(super) struct ArmyStatus;
#[derive(Component)]
pub(super) struct ArmyField;
#[derive(Component)]
pub(super) struct UnitCount(u8);
#[derive(Component)]
pub(super) struct UnitQueue(u8);
/// Under a troop count: veterans, in training, away.
#[derive(Component)]
pub(super) struct UnitExtra(u8);
/// A row of the field-army list.
#[derive(Component)]
pub(super) struct ArmyRow(u8);
/// The split box's count of a kind.
#[derive(Component)]
pub(super) struct SplitCount(u8);

/// The split box: shown only while an army is selected.
#[derive(Component)]
pub(super) struct SplitBox;

/// The muster box's count of a kind.
#[derive(Component)]
pub(super) struct MusterCount(u8);
/// The bridge-shortcut toggle's words.
#[derive(Component)]
pub(super) struct BridgeToggle;
/// A study's state line.
#[derive(Component)]
pub(super) struct StudyState(u8);

/// Rows in the field-army list.
const ARMY_ROWS: u8 = 8;

/// Unit icons sit after the playback glyphs in the atlas (web/tools/bevy-icons.mjs).
const UNIT_ICONS: usize = super::HUD_ICONS + 8;

fn card<'a>(parent: &'a mut ChildSpawnerCommands) -> EntityCommands<'a> {
    parent.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(7.0),
            padding: UiRect::all(Val::Px(12.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            flex_shrink: 0.0,
            ..default()
        },
        BorderColor::all(PAPER_EDGE),
        BackgroundColor(Color::srgba_u8(255, 250, 235, 90)),
    ))
}

fn muted(parent: &mut ChildSpawnerCommands, text: &str) {
    parent.spawn((
        Text::new(text),
        TextFont::from_font_size(13.0),
        TextColor(INK_SOFT),
    ));
}

/// The browser's Military pane (ui.ts `#pane-army`): troops at home, field armies, mustering,
/// the Embassy, and training.
pub(super) fn layout(
    commands: &mut Commands,
    army: &ArmyMenu,
    fonts: &crate::ui_fonts::UiFonts,
    icons: &Handle<Image>,
) {
    commands
        .spawn((ArmyPanel, super::ledger::pane_bundle()))
        .with_children(|panel| {
            heading(panel, fonts, "Military", "Military");
            panel
                .spawn((
                    Node {
                        flex_wrap: FlexWrap::Wrap,
                        border: UiRect::top(Val::Px(1.0)),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    BorderColor::all(PAPER_EDGE),
                ))
                .with_children(|grid| {
                    for unit in &army.units {
                        grid.spawn((
                            Node {
                                width: Val::Percent(33.33),
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Center,
                                padding: UiRect::axes(Val::Px(4.0), Val::Px(7.0)),
                                border: UiRect::new(Val::ZERO, Val::Px(1.0), Val::ZERO, Val::Px(1.0)),
                                ..default()
                            },
                            BorderColor::all(PAPER_EDGE),
                        ))
                        .with_children(|cell| {
                            cell.spawn((
                                UnitCount(unit.id),
                                Text::new("0"),
                                TextFont::from_font_size(18.0).with_font(fonts.roman.clone()),
                                TextColor(PAPER_INK),
                            ));
                            cell.spawn(icon_node(icons, UNIT_ICONS + usize::from(unit.id), 18.0));
                            cell.spawn((
                                Text::new(unit.name.clone()),
                                TextFont::from_font_size(11.0),
                                TextColor(INK_SOFT),
                            ));
                            cell.spawn((
                                UnitExtra(unit.id),
                                Text::new(""),
                                TextFont::from_font_size(10.5),
                                TextColor(INK_SOFT),
                            ));
                        });
                    }
                });
            panel.spawn((
                ArmyStatus,
                Text::new(""),
                TextFont::from_font_size(14.0),
                TextColor(PAPER_INK),
            ));
            card(panel).with_children(|field| {
                subheading(field, fonts, "Field armies");
                field.spawn((
                    ArmyField,
                    Text::new(""),
                    TextFont::from_font_size(14.0),
                    TextColor(PAPER_INK),
                ));
                field
                    .spawn(Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(4.0),
                        ..default()
                    })
                    .with_children(|list| {
                        for row in 0..ARMY_ROWS {
                            button_marked(list, String::new(), Action::Army(ArmyAction::Pick(row)), ArmyRow(row));
                        }
                    });
                field
                    .spawn(Node {
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(5.0),
                        row_gap: Val::Px(4.0),
                        ..default()
                    })
                    .with_children(|row| {
                        for (title, order) in [
                            ("Next army (Tab)", ArmyAction::Select),
                            ("Halt", ArmyAction::Halt),
                            ("Send home", ArmyAction::Recall),
                            ("Split in two", ArmyAction::Split),
                            ("Split by pace (T)", ArmyAction::SplitPace),
                            ("Merge with nearest (J)", ArmyAction::Merge),
                        ] {
                            button(row, title.into(), Action::Army(order));
                        }
                    });
                muted(
                    field,
                    "Click an army or press Tab to select it. Drag a box to select several. Right-click the ground to march, or Ctrl+right-click to keep their spacing. Shift-click also marches.",
                );
                field
                    .spawn(Node { flex_direction: FlexDirection::Column, ..default() })
                    .with_children(|row| {
                        button_marked(row, String::new(), Action::Army(ArmyAction::Bridges), BridgeToggle);
                    });
                field
                    .spawn((
                        SplitBox,
                        Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(6.0),
                            display: Display::None,
                            ..default()
                        },
                    ))
                    .with_children(|split| {
                    subheading(split, fonts, "Split the selected army");
                    muted(split, "Choose how many of each kind leave the selected army as an army of their own.");
                    for (kind, name) in ["Spearmen", "Archers", "Swordsmen", "Knights", "Catapults", "Rams"].iter().enumerate() {
                        split
                            .spawn(Node {
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(4.0),
                                ..default()
                            })
                            .with_children(|row| {
                                row.spawn(icon_node(icons, UNIT_ICONS + kind, 22.0));
                                row.spawn((
                                    Text::new(*name),
                                    TextFont::from_font_size(13.0),
                                    TextColor(PAPER_INK),
                                    Node { flex_grow: 1.0, ..default() },
                                ));
                                for (words, step) in [("−5", -5), ("−", -1)] {
                                    button(row, words.into(), Action::Army(ArmyAction::SplitStep(kind as u8, step)));
                                }
                                row.spawn((
                                    SplitCount(kind as u8),
                                    Text::new("0"),
                                    TextFont::from_font_size(14.0),
                                    TextColor(PAPER_INK),
                                    Node { min_width: Val::Px(34.0), justify_content: JustifyContent::Center, ..default() },
                                ));
                                for (words, step) in [("+", 1), ("+5", 5)] {
                                    button(row, words.into(), Action::Army(ArmyAction::SplitStep(kind as u8, step)));
                                }
                            });
                    }
                    split
                        .spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(5.0), ..default() })
                        .with_children(|row| {
                            button(row, "Split off".into(), Action::Army(ArmyAction::SplitOff([0; 6])));
                        });
                    });
                subheading(field, fonts, "Muster a new army");
                muted(field, "Take soldiers out of the barracks into a field army.");
                for unit in army.units.iter().take(6) {
                    field
                        .spawn(Node {
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(4.0),
                            ..default()
                        })
                        .with_children(|row| {
                            row.spawn(icon_node(icons, UNIT_ICONS + usize::from(unit.id), 22.0));
                            row.spawn((
                                Text::new(unit.name.clone()),
                                TextFont::from_font_size(13.0),
                                TextColor(PAPER_INK),
                                Node { flex_grow: 1.0, ..default() },
                            ));
                            for (words, step) in [("−5", -5), ("−", -1)] {
                                button(row, words.into(), Action::Army(ArmyAction::MusterStep(unit.id, step)));
                            }
                            row.spawn((
                                MusterCount(unit.id),
                                Text::new("0"),
                                TextFont::from_font_size(14.0),
                                TextColor(PAPER_INK),
                                Node { min_width: Val::Px(34.0), justify_content: JustifyContent::Center, ..default() },
                            ));
                            for (words, step) in [("+", 1), ("+5", 5)] {
                                button(row, words.into(), Action::Army(ArmyAction::MusterStep(unit.id, step)));
                            }
                        });
                }
                field
                    .spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(5.0), ..default() })
                    .with_children(|row| {
                        button(row, "Muster".into(), Action::Army(ArmyAction::Muster([0; 8])));
                        button(row, "Everyone (F)".into(), Action::Army(ArmyAction::Form));
                    });
                muted(field, "Trade, diplomacy and marching on other villages are handled by the Embassy.");
                field
                    .spawn(Node { flex_direction: FlexDirection::Column, ..default() })
                    .with_children(|row| {
                        button(row, "Open the Embassy".into(), Action::Pane(super::Pane::Embassy))
                    });
            });
            subheading(panel, fonts, "Army studies");
            muted(panel, "Armour, weapons and drill are studied at the Library.");
            panel
                .spawn(Node { flex_direction: FlexDirection::Column, ..default() })
                .with_children(|row| button(row, "Open the Library".into(), Action::OpenLibrary));
            for study in army
                .studies
                .iter()
                .filter(|s| s.id < 8 || ARMY_STUDIES.contains(&s.name.as_str()))
            {
                card(panel).with_children(|entry| {
                    entry.spawn((
                        Text::new(study.name.clone()),
                        TextFont::from_font_size(16.0).with_font(fonts.roman.clone()),
                        TextColor(PAPER_INK),
                    ));
                    muted(entry, &study.desc);
                    let cost = study
                        .cost
                        .iter()
                        .map(|(r, n)| format!("{n} {}", RESOURCES[*r]))
                        .collect::<Vec<_>>()
                        .join(" · ");
                    muted(entry, &cost);
                    entry
                        .spawn(Node {
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|row| {
                            button(row, "Study".into(), Action::Army(ArmyAction::Study(study.id)));
                            row.spawn((
                                StudyState(study.id),
                                Text::new(""),
                                TextFont::from_font_size(12.5),
                                TextColor(INK_SOFT),
                            ));
                        });
                });
            }
            subheading(panel, fonts, "Train soldiers");
            for unit in &army.units {
                card(panel).with_children(|entry| {
                    entry
                        .spawn(Node {
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|top| {
                            top.spawn(icon_node(icons, UNIT_ICONS + usize::from(unit.id), 26.0));
                            top.spawn(Node {
                                flex_direction: FlexDirection::Column,
                                flex_grow: 1.0,
                                ..default()
                            })
                            .with_children(|words| {
                                words.spawn((
                                    Text::new(unit.name.clone()),
                                    TextFont::from_font_size(17.0).with_font(fonts.roman.clone()),
                                    TextColor(PAPER_INK),
                                ));
                                let cost = unit
                                    .cost
                                    .iter()
                                    .map(|(r, n)| format!("{n} {}", RESOURCES[*r]))
                                    .collect::<Vec<_>>()
                                    .join(" · ");
                                words.spawn((
                                    Text::new(format!(
                                        "{cost} · {:.0}s",
                                        f64::from(unit.time) / crate::session::TICKS_PER_SECOND
                                    )),
                                    TextFont::from_font_size(12.5),
                                    TextColor(INK_SOFT),
                                ));
                            });
                        });
                    entry
                        .spawn(Node {
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(5.0),
                            ..default()
                        })
                        .with_children(|row| {
                            button(row, "Train".into(), Action::Army(ArmyAction::Train(unit.id)));
                            button(row, "Cancel one".into(), Action::Army(ArmyAction::Cancel(unit.id)));
                            row.spawn((
                                UnitQueue(unit.id),
                                Text::new(""),
                                TextFont::from_font_size(13.0),
                                TextColor(INK_SOFT),
                            ));
                        });
                });
            }
        });
}

type ViewState = (u64, bool, Vec<u32>, &'static str);

#[allow(clippy::type_complexity)]
pub(super) fn update(
    session: Option<NonSend<Session>>,
    menu: Res<super::ConstructionMenu>,
    panel: Option<Single<&mut Node, With<ArmyPanel>>>,
    mut status: Query<&mut Text, (With<ArmyStatus>, Without<ArmyField>)>,
    mut field: Query<&mut Text, (With<ArmyField>, Without<ArmyStatus>)>,
    mut counts: Query<(&UnitCount, &mut Text), (Without<ArmyStatus>, Without<ArmyField>)>,
    mut queues: Query<
        (&UnitQueue, &mut Text),
        (Without<ArmyStatus>, Without<ArmyField>, Without<UnitCount>),
    >,
    mut previous: Local<Option<ViewState>>,
) {
    let (Some(session), Some(mut panel)) = (session, panel) else {
        return;
    };
    let army = &menu.army;
    let state = (session.revision(), army.open, army.selection().collect(), army.notice);
    if previous.as_ref() == Some(&state) {
        return;
    }
    *previous = Some(state);
    panel.display = if army.open {
        Display::Flex
    } else {
        Display::None
    };
    if !army.open {
        return;
    }
    let world = session.world();
    let trained = world.army();
    let queued = world.queued();
    for (count, mut text) in &mut counts {
        let value = trained
            .get(usize::from(count.0))
            .copied()
            .unwrap_or(0)
            .to_string();
        if text.0 != value {
            text.0 = value;
        }
    }
    for (queue, mut text) in &mut queues {
        let waiting = queued.get(usize::from(queue.0)).copied().unwrap_or(0);
        let value = if waiting > 0 {
            format!("{waiting} in training")
        } else {
            String::new()
        };
        if text.0 != value {
            text.0 = value;
        }
    }
    let barracks = world
        .buildings_flat()
        .chunks_exact(10)
        .any(|b| b[0] as u8 == 19);
    let guards = world.guards();
    let mut line = format!("{guards} guards defend your towers and hall for free.");
    if !barracks {
        line.push_str(" Build a Barracks to train soldiers.");
    }
    line.push_str(" Soldiers eat grain.");
    for mut text in &mut status {
        text.0.clone_from(&line);
    }
    let active = home_armies(world);
    let selected = army.selected.filter(|id| active.contains(id));
    let selected_count = army.selection().filter(|id| active.contains(id)).count();
    let summary = match (active.len(), selected) {
        (0, _) => "No field armies yet. Muster one below.".to_string(),
        (count, _) if selected_count > 1 => format!("{count} in the field · {selected_count} selected"),
        (count, Some(id)) => format!("{count} in the field · army {id} selected"),
        (count, None) => format!("{count} in the field · none selected (Next army)"),
    };
    let text = [summary, army.notice.into()]
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    for mut field in &mut field {
        field.0.clone_from(&text);
    }
}

/// The parts of the pane that follow every change: troop details, the field-army list, the
/// muster box and the bridge toggle.
#[allow(clippy::type_complexity)]
pub(super) fn update_details(
    session: Option<NonSend<Session>>,
    menu: Res<super::ConstructionMenu>,
    mut extras: Query<(&UnitExtra, &mut Text), Without<MusterCount>>,
    mut musters: Query<(&MusterCount, &mut Text), Without<UnitExtra>>,
    mut splits: Query<
        (&SplitCount, &mut Text),
        (
            Without<UnitExtra>,
            Without<MusterCount>,
            Without<StudyState>,
        ),
    >,
    mut rows: Query<(&ArmyRow, &Children, &mut Node)>,
    mut split_box: Query<&mut Node, (With<SplitBox>, Without<ArmyRow>)>,
    bridge: Query<&Children, With<BridgeToggle>>,
    mut studies: Query<(&StudyState, &mut Text), (Without<UnitExtra>, Without<MusterCount>)>,
    mut words: Query<
        &mut Text,
        (
            Without<UnitExtra>,
            Without<MusterCount>,
            Without<StudyState>,
            Without<SplitCount>,
        ),
    >,
    mut previous: Local<Option<(u64, Vec<u32>, [u32; 8], [u32; 6])>>,
) {
    let Some(session) = session else { return };
    let army = &menu.army;
    if !army.open {
        return;
    }
    let state = (session.revision(), army.selection().collect(), army.muster, army.split);
    if previous.as_ref() == Some(&state) {
        return;
    }
    *previous = Some(state);
    let world = session.world();
    let (home, vets, queued, away) = (
        world.army(),
        world.army_veterans(),
        world.queued(),
        world.away(),
    );
    let at = |v: &[u32], k: u8| v.get(usize::from(k)).copied().unwrap_or(0);
    let set = |text: &mut Text, value: String| {
        if text.0 != value {
            text.0 = value;
        }
    };
    for (extra, mut text) in &mut extras {
        let k = extra.0;
        let mut parts = Vec::new();
        if at(&vets, k) > 0 {
            parts.push(format!("★{}", at(&vets, k)));
        }
        if at(&queued, k) > 0 {
            parts.push(format!("+{}", at(&queued, k)));
        }
        if at(&away, k) > 0 {
            parts.push(format!("{} away", at(&away, k)));
        }
        set(&mut text, parts.join(" · "));
    }
    let in_army = army
        .selected
        .and_then(|id| session.army_units(id))
        .unwrap_or_default();
    for mut node in &mut split_box {
        let display = if army.selected.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (count, mut text) in &mut splits {
        let k = usize::from(count.0).min(5);
        set(&mut text, format!("{} / {}", army.split[k], in_army[k]));
    }
    for (count, mut text) in &mut musters {
        let k = usize::from(count.0).min(7);
        set(
            &mut text,
            format!("{} / {}", army.muster[k], at(&home, count.0)),
        );
    }
    let names = ["spear", "archer", "sword", "knight", "catapult", "ram"];
    let list: Vec<(u32, String)> = world
        .det_flat()
        .chunks_exact(17)
        .zip(world.det_ally_flat())
        .zip(world.det_pace_flat())
        .filter(|((_, ally), _)| *ally == 0)
        .map(|((d, _), slowed)| {
            let slowed = slowed != 0;
            let counts = [d[3], d[4], d[5], d[6], d[7], d[16]];
            let total: f32 = counts.iter().sum();
            let mix = counts
                .iter()
                .zip(names)
                .filter(|(c, _)| **c > 0.0)
                .map(|(c, n)| format!("{c:.0} {n}"))
                .collect::<Vec<_>>()
                .join(", ");
            let id = d[0] as u32;
            let mark = if army.selection().any(|selected| selected == id) {
                "▶ "
            } else {
                ""
            };
            (
                id,
                format!(
                    "{mark}Army {id} · {total:.0} soldier{} · {mix}\n{}",
                    if total == 1.0 { "" } else { "s" },
                    army_state(d, slowed)
                ),
            )
        })
        .collect();
    for (row, children, mut node) in &mut rows {
        let entry = list.get(usize::from(row.0));
        let display = if entry.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if let Some((_, label)) = entry {
            for child in children {
                if let Ok(mut text) = words.get_mut(*child) {
                    set(&mut text, label.clone());
                }
            }
        }
    }
    let library = world
        .buildings_flat()
        .chunks_exact(10)
        .filter(|b| b[0] as u8 == LIBRARY)
        .map(|b| b[1] as i32)
        .max()
        .unwrap_or(-1);
    let (tech, stocks) = (world.military_tech(), world.stocks());
    for (state, mut text) in &mut studies {
        if let Some(study) = army.studies.iter().find(|s| s.id == state.0) {
            let (line, _) = study_state(study, &army.studies, tech, library, &stocks);
            set(&mut text, line);
        }
    }
    let label = if world.army_bridge_shortcuts() {
        "☑ Allow automatic bridge shortcuts"
    } else {
        "☐ Allow automatic bridge shortcuts"
    };
    for children in &bridge {
        for child in children {
            if let Ok(mut text) = words.get_mut(*child) {
                set(&mut text, label.into());
            }
        }
    }
}

#[cfg(test)]
mod study_tests {
    use super::*;

    #[test]
    fn studies_say_what_they_need() {
        let all: Vec<Study> = serde_json::from_str(&game_core::military_upgrades()).unwrap();
        let mail = all.iter().find(|s| s.name.starts_with("Mail")).unwrap();
        let rich = [10_000; 20];
        assert_eq!(study_state(mail, &all, 0, -1, &rich).0, "Needs a Library");
        assert_eq!(
            study_state(mail, &all, 0, 0, &rich).0,
            "Needs a Great Library"
        );
        assert_eq!(
            study_state(mail, &all, 0, 2, &rich).0,
            "Study Padded armor first"
        );
        assert_eq!(
            study_state(mail, &all, 1, 2, &[0; 20]).0,
            "Not enough supplies"
        );
        assert!(study_state(mail, &all, 1, 2, &rich).1);
        assert_eq!(study_state(mail, &all, 1 | 2, 2, &rich).0, "Studied");
    }

    #[test]
    fn an_army_says_what_it_is_doing() {
        let army = |state: f32, legs: f32, engines: f32, work: f32| {
            let mut row = [0.0; 17];
            (row[7], row[8], row[10], row[11]) = (engines, state, legs, work);
            row
        };
        assert_eq!(army_state(&army(0.0, 0.0, 0.0, 0.0), false), "Waiting for orders");
        assert_eq!(army_state(&army(1.0, 3.0, 0.0, 0.0), false), "Marching");
        assert_eq!(
            army_state(&army(1.0, 0.0, 0.0, 0.0), false),
            "Waiting for its riders and engines"
        );
        assert_eq!(
            army_state(&army(7.0, 2.0, 1.0, 0.0), true),
            "Returning home at the pace of its siege engines"
        );
        assert_eq!(
            army_state(&army(1.0, 2.0, 0.0, 0.0), true),
            "Marching at the pace of its riders"
        );
        assert_eq!(army_state(&army(3.0, 1.0, 0.0, 0.4), false), "Building a bridge (40%)");
    }
}
