use bevy::prelude::*;
use serde::Deserialize;

use super::{
    Action, PAPER_EDGE, PAPER_INK, RESOURCES, button, icon_node,
    ledger::{INK_SOFT, heading, subheading},
};
use crate::session::Session;

#[derive(Deserialize)]
struct Unit {
    id: u8,
    name: String,
    cost: Vec<(usize, i32)>,
    time: u32,
}

pub(super) struct ArmyMenu {
    units: Vec<Unit>,
    pub(super) open: bool,
    pub(super) selected: Option<u32>,
    pub(super) notice: &'static str,
}

impl ArmyMenu {
    pub(super) fn load() -> Self {
        let mut units: Vec<Unit> =
            serde_json::from_str(&game_core::units()).expect("valid unit catalog");
        units.retain(|unit| unit.time > 0);
        Self {
            units,
            open: false,
            selected: None,
            notice: "",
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
    }

    pub(super) fn apply(&mut self, session: &mut Session, order: ArmyAction) {
        if matches!(order, ArmyAction::Select) {
            self.choose_next(session.world());
            return;
        }
        let (notice, formed) = session.apply_army_order(order, self.selected);
        self.notice = notice;
        if formed.is_some() {
            self.selected = formed;
        }
    }
}

fn home_armies(world: &game_core::World) -> Vec<u32> {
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
    Select,
    Recall,
    Halt,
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
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(5.0),
                        row_gap: Val::Px(4.0),
                        ..default()
                    })
                    .with_children(|row| {
                        for (title, order) in [
                            ("Next army", ArmyAction::Select),
                            ("Halt", ArmyAction::Halt),
                            ("Send home", ArmyAction::Recall),
                        ] {
                            button(row, title.into(), Action::Army(order));
                        }
                    });
                muted(
                    field,
                    "Select an army, then Shift-click the ground to march it there. Armies walk round buildings, fell trees in their way and bridge or ferry over water.",
                );
                subheading(field, fonts, "Muster a new army");
                field
                    .spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(5.0), ..default() })
                    .with_children(|row| {
                        button(row, "Muster everyone at home".into(), Action::Army(ArmyAction::Form))
                    });
                muted(field, "Trade, diplomacy and marching on other villages are handled by the Embassy.");
                field
                    .spawn(Node { flex_direction: FlexDirection::Column, ..default() })
                    .with_children(|row| {
                        button(row, "Open the Embassy".into(), Action::Pane(super::Pane::Embassy))
                    });
            });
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

type ViewState = (u64, bool, Option<u32>, &'static str);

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
    let state = (session.revision(), army.open, army.selected, army.notice);
    if *previous == Some(state) {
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
    let summary = match (active.len(), selected) {
        (0, _) => "No field armies yet. Muster one below.".to_string(),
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
