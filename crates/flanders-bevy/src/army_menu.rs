use bevy::{prelude::*, ui::FocusPolicy};
use serde::Deserialize;

use super::{Action, INK, PANEL, RESOURCES, button};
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

pub(super) fn layout(commands: &mut Commands, army: &ArmyMenu) {
    commands
        .spawn((
            ArmyPanel,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(PANEL),
            ZIndex(2),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(18.0),
                bottom: Val::Px(56.0),
                width: Val::Px(510.0),
                max_width: Val::Percent(90.0),
                padding: UiRect::all(Val::Px(12.0)),
                row_gap: Val::Px(7.0),
                flex_direction: FlexDirection::Column,
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|panel| {
            panel.spawn((
                ArmyStatus,
                Text::new(""),
                TextFont::from_font_size(15.0),
                TextColor(INK),
            ));
            for unit in &army.units {
                panel
                    .spawn(Node {
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(5.0),
                        ..default()
                    })
                    .with_children(|row| {
                        let cost = unit
                            .cost
                            .iter()
                            .map(|(r, n)| format!("{n} {}", RESOURCES[*r]))
                            .collect::<Vec<_>>()
                            .join(", ");
                        button(
                            row,
                            format!("Train {}", unit.name),
                            Action::Army(ArmyAction::Train(unit.id)),
                        );
                        button(
                            row,
                            "Cancel one".into(),
                            Action::Army(ArmyAction::Cancel(unit.id)),
                        );
                        row.spawn((
                            Text::new(cost),
                            TextColor(INK),
                            TextFont::from_font_size(13.0),
                        ));
                    });
            }
            panel
                .spawn(Node {
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(5.0),
                    row_gap: Val::Px(4.0),
                    ..default()
                })
                .with_children(|row| {
                    for (title, order) in [
                        ("Form army", ArmyAction::Form),
                        ("Next army", ArmyAction::Select),
                        ("Recall", ArmyAction::Recall),
                        ("Halt", ArmyAction::Halt),
                    ] {
                        button(row, title.into(), Action::Army(order));
                    }
                });
        });
}

type ViewState = (u64, bool, Option<u32>, &'static str);

pub(super) fn update(
    session: Option<NonSend<Session>>,
    menu: Res<super::ConstructionMenu>,
    panel: Option<Single<&mut Node, With<ArmyPanel>>>,
    mut status: Query<&mut Text, With<ArmyStatus>>,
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
    let Ok(mut status) = status.single_mut() else {
        return;
    };
    let world = session.world();
    let trained = world.army();
    let queued = world.queued();
    let active = home_armies(world);
    let selected = army.selected.filter(|id| active.contains(id));
    let units = army
        .units
        .iter()
        .zip(trained.into_iter().zip(queued))
        .filter(|(_, (trained, queued))| *trained > 0 || *queued > 0)
        .map(|(unit, (trained, queued))| format!("{}  {trained} ready, {queued} queued", unit.name))
        .collect::<Vec<_>>()
        .join("\n");
    let field = selected.map_or_else(
        || format!("{} armies in the field", active.len()),
        |id| format!("Army {id} selected | Close panel and Shift-click to march"),
    );
    status.0 = [field, units, army.notice.into()]
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
}
