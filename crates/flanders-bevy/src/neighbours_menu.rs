use bevy::{prelude::*, ui::FocusPolicy};

use super::{Action, INK, PANEL, RESOURCES, button};
use crate::{
    campaign::{Errand, FeudalAction},
    session::Session,
};

/// The goods a caravan can carry from the Neighbours panel, and how much of each.
const CARAVAN_GOODS: [(u8, i32); 6] = [(1, 20), (2, 20), (6, 10), (10, 30), (11, 10), (14, 30)];
const GOLD: u8 = 8;

pub(super) struct NeighboursMenu {
    pub(super) open: bool,
    selected: usize,
    gift: bool,
    notice: String,
}

impl NeighboursMenu {
    pub(super) fn new() -> Self {
        Self {
            open: false,
            selected: 0,
            gift: false,
            notice: String::new(),
        }
    }

    pub(super) fn apply(
        &mut self,
        session: &mut Session,
        order: NeighbourAction,
        army: Option<u32>,
    ) {
        let count = session.neighbours().len();
        let result = match order {
            NeighbourAction::Next => {
                self.selected = if count == 0 {
                    0
                } else {
                    (self.selected + 1) % count
                };
                self.notice.clear();
                return;
            }
            NeighbourAction::ToggleGift => {
                self.gift = !self.gift;
                self.notice.clear();
                return;
            }
            NeighbourAction::Send(errand) => session.send_errand(self.selected, errand),
            NeighbourAction::Goods(res, amount) => session.send_errand(
                self.selected,
                Errand::Caravan {
                    res,
                    amount,
                    gift: self.gift,
                },
            ),
            NeighbourAction::Letter(kind, arg) => session.send_letter(self.selected, kind, arg),
            NeighbourAction::Attack => session.attack_neighbour(army, self.selected),
        };
        self.notice = result.unwrap_or_else(|refusal| refusal);
    }
}

#[derive(Clone, Copy)]
pub(crate) enum NeighbourAction {
    Next,
    ToggleGift,
    Send(Errand),
    Goods(u8, i32),
    Letter(u8, i32),
    Attack,
}

#[derive(Component)]
pub(super) struct NeighboursPanel;
#[derive(Component)]
pub(super) struct NeighboursStatus;
#[derive(Component)]
pub(super) struct GiftLabel;
#[derive(Component)]
pub(super) struct FeudalText;
#[derive(Component)]
pub(super) struct FeudalButtons;

fn row(panel: &mut ChildSpawnerCommands, buttons: &[(String, NeighbourAction)]) {
    panel
        .spawn(Node {
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(5.0),
            row_gap: Val::Px(4.0),
            ..default()
        })
        .with_children(|row| {
            for (title, order) in buttons {
                button(row, title.clone(), Action::Neighbour(*order));
            }
        });
}

pub(super) fn layout(commands: &mut Commands) {
    commands
        .spawn((
            NeighboursPanel,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(PANEL),
            ZIndex(2),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(18.0),
                bottom: Val::Px(56.0),
                width: Val::Px(620.0),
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
                NeighboursStatus,
                Text::new(""),
                TextFont::from_font_size(15.0),
                TextColor(INK),
            ));
            row(
                panel,
                &[
                    ("Next neighbour".into(), NeighbourAction::Next),
                    (
                        "Envoy (20 gold)".into(),
                        NeighbourAction::Send(Errand::Envoy),
                    ),
                    (
                        "Trade pact".into(),
                        NeighbourAction::Send(Errand::TradePact),
                    ),
                    ("Peace".into(), NeighbourAction::Send(Errand::Peace)),
                    ("Alliance".into(), NeighbourAction::Send(Errand::Alliance)),
                    (
                        "Marriage (150 gold)".into(),
                        NeighbourAction::Send(Errand::Marriage),
                    ),
                ],
            );
            row(
                panel,
                &[
                    ("Defy".into(), NeighbourAction::Send(Errand::Defy)),
                    ("Declare war".into(), NeighbourAction::Send(Errand::War)),
                    ("Attack with selected army".into(), NeighbourAction::Attack),
                    (
                        "Send bailiff for runaways".into(),
                        NeighbourAction::Send(Errand::Reclaim),
                    ),
                ],
            );
            panel.spawn((
                GiftLabel,
                Text::new(""),
                TextFont::from_font_size(13.0),
                TextColor(INK),
            ));
            let mut goods: Vec<(String, NeighbourAction)> =
                vec![("Sell / gift".into(), NeighbourAction::ToggleGift)];
            goods.extend(CARAVAN_GOODS.iter().map(|&(res, amount)| {
                (
                    format!("{amount} {}", RESOURCES[usize::from(res)]),
                    NeighbourAction::Goods(res, amount),
                )
            }));
            goods.push(("50 Gold".into(), NeighbourAction::Goods(GOLD, 50)));
            row(panel, &goods);
            panel.spawn((
                FeudalText,
                Text::new(""),
                TextFont::from_font_size(14.0),
                TextColor(INK),
            ));
            panel.spawn((
                FeudalButtons,
                Node {
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(5.0),
                    row_gap: Val::Px(4.0),
                    ..default()
                },
            ));
        });
}

type ViewState = (u64, bool, usize, bool, String);

#[allow(clippy::too_many_arguments)]
pub(super) fn update(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    menu: Res<super::ConstructionMenu>,
    panel: Option<Single<&mut Node, With<NeighboursPanel>>>,
    mut texts: ParamSet<(
        Query<&mut Text, With<NeighboursStatus>>,
        Query<&mut Text, With<GiftLabel>>,
        Query<&mut Text, With<FeudalText>>,
    )>,
    feudal_buttons: Option<Single<Entity, With<FeudalButtons>>>,
    mut previous: Local<Option<ViewState>>,
    mut shown_letters: Local<Vec<FeudalAction>>,
) {
    let (Some(session), Some(mut panel)) = (session, panel) else {
        return;
    };
    let guide = &menu.guide;
    let menu = &menu.neighbours;
    let state = (
        session.revision(),
        menu.open,
        menu.selected,
        menu.gift,
        menu.notice.clone(),
    );
    if previous.as_ref() == Some(&state) {
        return;
    }
    *previous = Some(state);
    panel.display = if menu.open {
        Display::Flex
    } else {
        Display::None
    };
    if !menu.open {
        return;
    }
    let neighbours = session.neighbours();
    let selected = if neighbours.is_empty() {
        0
    } else {
        menu.selected % neighbours.len()
    };
    let (feudal_text, letters) = session.feudal(selected).unwrap_or_default();
    let (homage_open, homage_day) = guide.homage_open(session.world().tick());
    let letters = if homage_open || feudal_text.contains('\n') {
        letters
    } else {
        Vec::new()
    };
    if let Ok(mut text) = texts.p2().single_mut() {
        text.0 = if neighbours.is_empty() {
            String::new()
        } else if homage_open || feudal_text.contains('\n') {
            format!("Feudal: {feudal_text}")
        } else {
            format!("Feudal letters open on Day {homage_day} (Realm panel, Homage chapter).")
        };
    }
    if let Some(container) = feudal_buttons
        && *shown_letters != letters
    {
        let container = *container;
        commands.entity(container).despawn_related::<Children>();
        commands.entity(container).with_children(|row| {
            for letter in &letters {
                button(
                    row,
                    letter.label.clone(),
                    Action::Neighbour(NeighbourAction::Letter(letter.kind, letter.arg)),
                );
            }
        });
        *shown_letters = letters;
    }
    if let Ok(mut gift) = texts.p1().single_mut() {
        gift.0 = if menu.gift {
            "Caravans go as gifts: they ask nothing and warm relations.".into()
        } else {
            "Caravans sell their goods: the neighbour pays in gold if it has any.".into()
        };
    }
    let mut status = texts.p0();
    let Ok(mut status) = status.single_mut() else {
        return;
    };
    if neighbours.is_empty() {
        status.0 =
            "No computer neighbours in this game (started with --no-rivals or replaying orders)."
                .into();
        return;
    }
    let lines = neighbours
        .iter()
        .enumerate()
        .map(|(index, n)| {
            let s = &n.standing;
            let mut ties = Vec::new();
            if s.at_war {
                ties.push("AT WAR");
            }
            if s.married {
                ties.push("married");
            }
            if s.alliance {
                ties.push("alliance");
            }
            if s.peace {
                ties.push("peace");
            }
            if s.trade {
                ties.push("trade pact");
            }
            format!(
                "{} {}  {:.0} m road | {} buildings, {} people, {} soldiers | relations {}{}",
                if index == selected { "›" } else { "  " },
                n.name,
                n.road,
                n.buildings,
                n.people,
                n.soldiers,
                s.relation,
                if ties.is_empty() {
                    String::new()
                } else {
                    format!(" | {}", ties.join(", "))
                }
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    status.0 = [lines, menu.notice.clone()]
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
}
