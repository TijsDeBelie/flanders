use bevy::prelude::*;

use super::{Action, PAPER_INK, RESOURCES, button};
use crate::{
    campaign::{Errand, FeudalAction, FeudalOrder},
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
    pub(super) fn selected(&self) -> usize {
        self.selected
    }

    pub(super) fn select(&mut self, index: usize) {
        self.selected = index;
        self.notice.clear();
    }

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
        armies: &[u32],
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
            NeighbourAction::Pick(index) => {
                self.select(index);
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
            NeighbourAction::Feudal(order) => session.feudal_order(self.selected, order),
            // construction.rs flies there
            NeighbourAction::Visit => return,
            NeighbourAction::Attack => session.march_on_neighbour(armies, self.selected, false),
            NeighbourAction::Help => session.march_on_neighbour(armies, self.selected, true),
            NeighbourAction::CallHome => session.part_with_guests(self.selected, true),
            NeighbourAction::SendHome => session.part_with_guests(self.selected, false),
        };
        self.notice = result.unwrap_or_else(|refusal| refusal);
    }
}

#[derive(Clone, Copy)]
pub(crate) enum NeighbourAction {
    Next,
    /// The neighbour at this place in the list.
    Pick(usize),
    ToggleGift,
    Send(Errand),
    Goods(u8, i32),
    Feudal(FeudalOrder),
    Visit,
    Attack,
    /// The selected armies go and stand with an ally.
    Help,
    /// Our soldiers come home from an ally.
    CallHome,
    /// An ally's soldiers go home from us.
    SendHome,
}

#[derive(Component)]
pub(super) struct NeighboursPanel;
#[derive(Component)]
pub(super) struct NeighboursStatus;
/// The flags of the other cities, each a button that chooses it.
#[derive(Component)]
pub(super) struct Halls;
/// How the chosen neighbour thinks of us, and why.
#[derive(Component)]
pub(super) struct FeelingsText;
/// The orders for an ally's soldiers and ours; shown for an ally.
#[derive(Component)]
pub(super) struct AllyButtons;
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
        .spawn((NeighboursPanel, super::ledger::pane_bundle()))
        .with_children(|panel| {
            panel.spawn((
                Halls,
                Node {
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(8.0),
                    row_gap: Val::Px(6.0),
                    ..default()
                },
            ));
            panel.spawn((
                NeighboursStatus,
                Text::new(""),
                TextFont::from_font_size(15.0),
                TextColor(PAPER_INK),
            ));
            panel.spawn((
                FeelingsText,
                Text::new(""),
                TextFont::from_font_size(14.0),
                TextColor(PAPER_INK),
            ));
            panel
                .spawn((
                    AllyButtons,
                    Node {
                        display: Display::None,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(5.0),
                        row_gap: Val::Px(4.0),
                        ..default()
                    },
                ))
                .with_children(|row| {
                    for (title, order) in [
                        ("Send selected armies to help", NeighbourAction::Help),
                        ("Call my soldiers home", NeighbourAction::CallHome),
                        ("Send their soldiers home", NeighbourAction::SendHome),
                    ] {
                        button(row, title.into(), Action::Neighbour(order));
                    }
                });
            row(
                panel,
                &[
                    ("Next neighbour".into(), NeighbourAction::Next),
                    ("Go to village".into(), NeighbourAction::Visit),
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
                TextColor(PAPER_INK),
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
                TextColor(PAPER_INK),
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

/// Why a village feels the way it does, in the core's order (main.ts `OPINION_NAMES`).
fn reason(kind: i32) -> &'static str {
    match kind {
        0 => "Old feelings and other dealings",
        1 => "Gifts and envoys",
        2 => "Honest trade",
        3 => "Married into your house",
        4 => "Attacked you",
        5 => "Defied you",
        6 => "You defied them",
        7 => "Made war on you without defiance",
        8 => "Made war on others without defiance",
        9 => "At war",
        10 => "Their honour",
        11 => "Fealty",
        23 => "You kept their runaway villeins",
        24 => "Kin",
        25 => "Failed to protect you",
        26 => "Seized your fief",
        27 => "Excommunicated",
        28 => "Attacked your house",
        _ => "Other dealings",
    }
}

fn relation_word(relation: i32) -> &'static str {
    match relation {
        80.. => "devoted",
        50.. => "friendly",
        20.. => "warm",
        -19.. => "neutral",
        -49.. => "cool",
        -79.. => "hostile",
        _ => "sworn enemies",
    }
}

fn honour_word(honour: i32) -> &'static str {
    match honour {
        75.. => "renowned",
        55.. => "honourable",
        45.. => "of fair name",
        25.. => "doubted",
        _ => "faithless",
    }
}

/// How the chosen neighbour and we think of each other (ui.ts `setPeers`).
fn feelings_text(n: &crate::campaign::NeighbourView) -> String {
    let f = &n.feelings;
    let why = if f.why.is_empty() {
        "No dealings yet.".to_string()
    } else {
        f.why
            .iter()
            .map(|&[kind, value, days]| {
                let left = if days > 0 { format!(" ({days} d)") } else { String::new() };
                format!("{} {value:+}{left}", reason(kind))
            })
            .collect::<Vec<_>>()
            .join(" · ")
    };
    let mut text = format!(
        "{}: {} ({}) · honour {} ({}) · your honour {}\nWhy: {why}",
        n.name,
        relation_word(f.relation),
        f.relation,
        f.honour,
        honour_word(f.honour),
        f.my_honour,
    );
    if !f.lawful && !n.standing.at_war {
        text.push_str(&format!(
            "\nNo defiance in force: declaring war on {} now is war without defiance (honour -25, \
             and others think less of you). Defy them first and wait a day.",
            n.name
        ));
    }
    text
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
        Query<&mut Text, With<FeelingsText>>,
    )>,
    ally_row: Option<Single<&mut Node, (With<AllyButtons>, Without<NeighboursPanel>)>>,
    halls: Option<Single<Entity, With<Halls>>>,
    mut images: ResMut<Assets<Image>>,
    mut shown_halls: Local<Vec<(String, crate::flag::Flag, bool)>>,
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
                    Action::Neighbour(NeighbourAction::Feudal(letter.order)),
                );
            }
        });
        *shown_letters = letters;
    }
    let chosen = neighbours.get(selected);
    if let Ok(mut text) = texts.p3().single_mut() {
        text.0 = chosen.map(feelings_text).unwrap_or_default();
    }
    if let Some(mut row) = ally_row {
        row.display = if session.is_ally(selected) { Display::Flex } else { Display::None };
    }
    let flown: Vec<_> = neighbours
        .iter()
        .enumerate()
        .map(|(index, n)| (n.name.to_string(), n.flag, index == selected))
        .collect();
    if let Some(halls) = halls
        && *shown_halls != flown
    {
        commands.entity(*halls).despawn_related::<Children>();
        commands.entity(*halls).with_children(|row| {
            for (index, (name, flag, chosen)) in flown.iter().enumerate() {
                let picture = images.add(crate::flag::image(*flag, 132, 84));
                super::flag_button(
                    row,
                    picture,
                    name.clone(),
                    *chosen,
                    Action::Neighbour(NeighbourAction::Pick(index)),
                );
            }
        });
        *shown_halls = flown;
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
                "{} {}  {:.0} m road | {} building{}, {} people, {} soldiers | relations {}{}",
                if index == selected { "›" } else { "  " },
                n.name,
                n.road,
                n.buildings,
                if n.buildings == 1 { "" } else { "s" },
                n.people,
                n.soldiers,
                n.feelings.relation,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::campaign::{Feelings, NeighbourView, Standing};

    #[test]
    fn a_neighbour_says_what_it_thinks_and_why() {
        let mut view = NeighbourView {
            name: "Damme",
            road: 600.0,
            buildings: 12,
            people: 40,
            soldiers: 5,
            standing: Standing {
                relation: 20,
                married: false,
                trade: true,
                peace: false,
                alliance: false,
                at_war: false,
            },
            feelings: Feelings {
                relation: 22,
                honour: 60,
                my_honour: 50,
                why: vec![[1, 16, 12], [2, 4, 0], [10, 2, 0]],
                lawful: false,
            },
            flag: crate::flag::DEFAULT,
        };
        let text = feelings_text(&view);
        assert!(text.starts_with("Damme: warm (22) · honour 60 (honourable) · your honour 50\nWhy: Gifts and envoys +16 (12 d) · Honest trade +4 · Their honour +2\n"), "{text}");
        assert!(text.contains("war without defiance"));
        view.feelings.lawful = true;
        view.feelings.why.clear();
        assert!(feelings_text(&view).ends_with("Why: No dealings yet."));
        assert_eq!([80, 50, 20, 0, -20, -50, -80].map(relation_word), ["devoted", "friendly", "warm", "neutral", "cool", "hostile", "sworn enemies"]);
    }
}
