use bevy::prelude::*;
use game_core::World;

use super::{
    Action, RESOURCES,
    page::{self, Block, Look},
};
use crate::{
    campaign::{Errand, FeudalOrder, NeighbourView, focus_words, gift_words, grade_words},
    session::Session,
    ui_fonts::UiFonts,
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
        let result = match order {
            NeighbourAction::Pick(index) => {
                self.select(index);
                return;
            }
            NeighbourAction::Gift(gift) => {
                self.gift = gift;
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

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum NeighbourAction {
    /// The neighbour at this place in the list.
    Pick(usize),
    /// Caravans go as gifts (true) or to be sold.
    Gift(bool),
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
/// The flags of the other cities, each a button that chooses it.
#[derive(Component)]
pub(super) struct Halls;
/// Everything about the chosen neighbour.
#[derive(Component)]
pub(super) struct Chosen;

pub(super) fn layout(commands: &mut Commands, fonts: &UiFonts) {
    commands
        .spawn((NeighboursPanel, super::ledger::pane_bundle()))
        .with_children(|panel| {
            super::ledger::heading(panel, fonts, "Beyond your borders", "Neighbours");
            panel.spawn((Halls, Node { column_gap: Val::Px(8.0), row_gap: Val::Px(6.0), ..page::chips() }));
            panel.spawn((Chosen, page::body()));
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
        80.. => "Devoted",
        50.. => "Friendly",
        20.. => "Warm",
        -19.. => "Neutral",
        -49.. => "Cool",
        -79.. => "Hostile",
        _ => "Sworn enemies",
    }
}

fn honour_word(honour: i32) -> &'static str {
    match honour {
        75.. => "Renowned",
        55.. => "Honourable",
        45.. => "Of fair name",
        25.. => "Doubted",
        _ => "Faithless",
    }
}

/// How the chosen neighbour and we think of each other (ui.ts `setPeers`).
fn feelings(n: &NeighbourView) -> Vec<Block> {
    let f = &n.feelings;
    let why = f
        .why
        .iter()
        .map(|&[kind, value, days]| {
            let left = if days > 0 { format!(" ({days} d)") } else { String::new() };
            format!("{} {value:+}{left}", reason(kind))
        })
        .collect::<Vec<_>>()
        .join(" · ");
    vec![
        Block::Stats(vec![
            (format!("{:+}", f.relation), relation_word(f.relation)),
            (f.honour.to_string(), honour_word(f.honour)),
            (f.my_honour.to_string(), "Your honour"),
        ]),
        Block::Muted(if why.is_empty() { "They have no opinion of you yet.".into() } else { why }),
    ]
}

/// Treaties: each with what it does, or that it holds already.
fn friendship(n: &NeighbourView) -> Block {
    let s = &n.standing;
    let treaty = |name: &str, what: &str, holds: bool, label: &str, errand: Errand| {
        let send = Action::Neighbour(NeighbourAction::Send(errand));
        let label = if holds { "In force" } else { label };
        Block::offer(name, what, label, (!holds).then_some(send), Look::Plain)
    };
    let mut card = vec![treaty("Envoy", "Gifts and kind words, once every three days", false, "Send (20 gold)", Errand::Envoy)];
    if s.at_war || s.peace {
        card.push(treaty("Peace", "Ends the war between you", s.peace, "Offer", Errand::Peace));
    }
    card.extend([
        treaty("Trade pact", "Both villages trade more", s.trade, "Offer", Errand::TradePact),
        treaty("Alliance", "Needs a trade pact and warm relations", s.alliance, "Offer", Errand::Alliance),
        treaty("Marriage", "Joins your two houses", s.married, "Propose (150 gold)", Errand::Marriage),
    ]);
    Block::Card("Friendship", card)
}

fn war(n: &NeighbourView) -> Block {
    let send = |errand| Action::Neighbour(NeighbourAction::Send(errand));
    let (at_war, lawful) = (n.standing.at_war, n.feelings.lawful);
    let mut card = Vec::new();
    if at_war {
        card.push(Block::Warning(format!("You are at war with {}.", n.name)));
    } else {
        card.push(Block::offer(
            "Defiance",
            "A herald warns them, as honour asks. Wait a day before the war.",
            if lawful { "In force" } else { "Defy them" },
            (!lawful).then_some(send(Errand::Defy)),
            Look::Stern,
        ));
        card.push(Block::offer(
            "War",
            if lawful {
                "You defied them: it costs no honour"
            } else {
                "Without defiance: 25 honour lost, and others think less of you"
            },
            "Declare war",
            Some(send(Errand::War)),
            Look::Stern,
        ));
    }
    card.push(Block::offer(
        "Attack",
        "The armies you selected march on the village",
        "March",
        Some(Action::Neighbour(NeighbourAction::Attack)),
        Look::Stern,
    ));
    Block::Card("War", card)
}

/// What their feelings mean for our caravans.
fn trade_words(name: &str, relation: i32) -> Block {
    let words = format!("What {name} thinks of you: {relation:+}, {}.", relation_word(relation).to_lowercase());
    if relation <= game_core::HOSTILE_REL {
        Block::Warning(format!("{words} They turn your caravans away."))
    } else {
        Block::Text(words)
    }
}

fn caravan(name: &str, relation: i32, gift: bool) -> Block {
    let mut goods: Vec<_> = CARAVAN_GOODS.to_vec();
    goods.push((GOLD, 50));
    Block::Card(
        "Send a caravan",
        vec![
            trade_words(name, relation),
            Block::Choice(vec![
                ("To sell".into(), Action::Neighbour(NeighbourAction::Gift(false)), !gift),
                ("As a gift".into(), Action::Neighbour(NeighbourAction::Gift(true)), gift),
            ]),
            Block::Buttons(
                goods
                    .into_iter()
                    .filter(|&(res, _)| gift || res != GOLD)
                    .map(|(res, amount)| {
                        let name = RESOURCES[usize::from(res)].to_lowercase();
                        let action = Action::Neighbour(NeighbourAction::Goods(res, amount));
                        let warmth = if gift { World::gift_warmth(res, amount) } else { 0 };
                        let label = if warmth > 0 { format!("{amount} {name} (+{warmth})") } else { format!("{amount} {name}") };
                        (label, Some(action), Look::Plain)
                    })
                    .collect(),
            ),
            Block::Muted(if gift {
                "A gift asks nothing and warms relations, by the number behind it.".into()
            } else {
                "They pay in gold, if they have any.".into()
            }),
        ],
    )
}

fn alliance() -> Block {
    let order = |name: &str, what: &str, label: &str, order| {
        Block::offer(name, what, label, Some(Action::Neighbour(order)), Look::Plain)
    };
    Block::Card(
        "Your ally",
        vec![
            order("Help them", "The armies you selected stand guard there", "Send", NeighbourAction::Help),
            order("Your soldiers there", "They march back to you", "Call home", NeighbourAction::CallHome),
            order("Their soldiers here", "They march back to their lord", "Send home", NeighbourAction::SendHome),
        ],
    )
}

/// What is asked under feudal law: the bond there is, and the letters that can go now.
fn fealty(session: &Session, guide: &super::realm_guide::Guide, index: usize) -> Block {
    let (text, letters) = session.feudal(index).unwrap_or_default();
    let (open, day) = guide.homage_open(session.world().tick());
    if !open && !text.contains('\n') {
        return Block::Card(
            "Homage and fealty",
            vec![Block::Muted(format!("Feudal letters open on day {day}."))],
        );
    }
    let mut card = vec![Block::Text(text.replace(" | ", " · "))];
    if !letters.is_empty() {
        card.push(Block::Buttons(
            letters
                .into_iter()
                .map(|letter| {
                    let action = Action::Neighbour(NeighbourAction::Feudal(letter.order));
                    (letter.label, Some(action), Look::Plain)
                })
                .collect(),
        ));
    }
    Block::Card("Homage and fealty", card)
}

/// The village itself: how big it is and how far, and what binds it to us.
fn village(n: &NeighbourView) -> Vec<Block> {
    let s = &n.standing;
    let ties: Vec<&str> = [
        (s.at_war, "at war with you"),
        (s.married, "married into your house"),
        (s.alliance, "your ally"),
        (s.peace, "at peace with you"),
        (s.trade, "trades with you"),
    ]
    .into_iter()
    .filter_map(|(holds, word)| holds.then_some(word))
    .collect();
    let mut card = Vec::new();
    if n.player == Some(false) {
        card.push(Block::Warning("Away: no trade or war until they are back.".into()));
    }
    if !ties.is_empty() {
        let line = ties.join(", ");
        let line = format!("{}{}.", line[..1].to_uppercase(), &line[1..]);
        card.push(if s.at_war { Block::Warning(line) } else { Block::Text(line) });
    }
    card.push(Block::Stats(vec![
        (n.people.to_string(), "People"),
        (n.soldiers.to_string(), "Soldiers"),
        (n.buildings.to_string(), "Buildings"),
        (format!("{:.0} m", n.road), "By road"),
    ]));
    if let Some(city) = n.city {
        let mut about = vec![(city.name.to_string(), "City"), (grade_words(city.grade).to_string(), "Defence")];
        about.extend(n.focus.map(|focus| (focus_words(focus).to_string(), "Busy with")));
        card.push(Block::Stats(about));
        card.extend(city.gifts.iter().map(|&gift| Block::Text(gift_words(gift).into())));
    }
    card.extend(feelings(n));
    card.push(Block::Buttons(vec![(
        "Look at the village".into(),
        Some(Action::Neighbour(NeighbourAction::Visit)),
        Look::Plain,
    )]));
    card
}

fn page(session: &Session, guide: &super::realm_guide::Guide, menu: &NeighboursMenu, neighbours: &[NeighbourView]) -> Vec<Block> {
    let Some(index) = menu.selected.checked_rem(neighbours.len()) else {
        return vec![Block::Text(
            if session.room().is_some() {
                "Nobody else lives here yet. The villages of the other players in your room come here: invite them under Play together."
            } else {
                "No computer neighbours in this game (started with --no-rivals or replaying orders)."
            }
            .into(),
        )];
    };
    let n = &neighbours[index];
    let mut out = Vec::new();
    if !menu.notice.is_empty() {
        out.push(Block::Slip(menu.notice.clone()));
    }
    if n.ruin {
        out.push(Block::Text(format!(
            "{} lies in ruins. Another lord will settle elsewhere in a few days.",
            n.name
        )));
        return out;
    }
    // (the card's title cannot be a name that is not known beforehand)
    out.push(Block::Heading("Village of", n.name.to_string()));
    out.extend(village(n));
    if session.is_ally(index) {
        out.push(alliance());
    }
    out.extend([friendship(n), caravan(n.name, n.feelings.relation, menu.gift), fealty(session, guide, index)]);
    let here = session.rivals().get(index).map(|rival| rival.tag);
    let runaways: i32 = session
        .world()
        .manor_towns_flat()
        .chunks_exact(3)
        .filter(|town| Some(town[0]) == here)
        .map(|town| (town[1] - town[2]).max(0))
        .sum();
    if runaways > 0 {
        out.push(Block::Card(
            "Runaways",
            vec![Block::offer(
                format!("{runaways} of your villeins"),
                "They live there, free",
                "Send a bailiff",
                Some(Action::Neighbour(NeighbourAction::Send(Errand::Reclaim))),
                Look::Plain,
            )],
        ));
    }
    out.push(war(n));
    out
}

type ViewState = (u64, bool, usize, bool, String);

pub(super) fn update(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    menu: Res<super::ConstructionMenu>,
    fonts: Res<UiFonts>,
    panel: Option<Single<&mut Node, (With<NeighboursPanel>, Without<Chosen>)>>,
    halls: Option<Single<Entity, With<Halls>>>,
    body: Option<Single<(Entity, &mut Node), With<Chosen>>>,
    mut images: ResMut<Assets<Image>>,
    mut shown_halls: Local<Vec<(String, crate::flag::Flag, bool)>>,
    mut previous: Local<Option<ViewState>>,
    mut seen: Local<Option<Vec<Block>>>,
) {
    let (Some(session), Some(mut panel), Some(halls), Some(body)) = (session, panel, halls, body) else {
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
    let selected = menu.selected.checked_rem(neighbours.len());
    let flown: Vec<_> = neighbours
        .iter()
        .enumerate()
        .map(|(index, n)| (n.name.to_string(), n.flag, Some(index) == selected))
        .collect();
    if *shown_halls != flown {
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
    let (entity, mut node) = body.into_inner();
    let blocks = page(&session, guide, menu, &neighbours);
    page::refresh(&mut commands, (entity, &mut node), &fonts, &mut seen, Some(blocks));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        campaign::{Feelings, Standing},
        construction::page::words,
    };

    #[test]
    fn a_neighbour_says_what_it_thinks_and_why() {
        let mut view = NeighbourView {
            player: None,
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
            ruin: false,
            city: None,
            focus: None,
        };
        let text = words(&village(&view));
        assert!(text.starts_with("Trades with you.\n40 People\n5 Soldiers"), "{text}");
        assert!(text.contains("+22 Warm\n60 Honourable\n50 Your honour\nGifts and envoys +16 (12 d) · Honest trade +4 · Their honour +2"), "{text}");
        assert!(words(&[war(&view)]).contains("Without defiance: 25 honour lost"));
        assert!(words(&[friendship(&view)]).contains("Trade pact (Both villages trade more) [In force, not now]"));
        view.feelings.lawful = true;
        view.feelings.why.clear();
        assert!(words(&[war(&view)]).contains("[In force, not now]\nWar (You defied them"));
        assert!(words(&village(&view)).contains("They have no opinion of you yet."));
        assert!(!text.contains("City"), "a player builds what they like");
        view.city = Some(game_core::cities::city(19));
        view.focus = Some(game_core::ai::Focus::Defence);
        let text = words(&village(&view));
        assert!(text.contains("Castle town City\nStronghold Defence\nDefence Busy with\nGood masons"), "{text}");
        assert_eq!([80, 50, 20, 0, -20, -50, -80].map(relation_word), ["Devoted", "Friendly", "Warm", "Neutral", "Cool", "Hostile", "Sworn enemies"]);
    }
}
