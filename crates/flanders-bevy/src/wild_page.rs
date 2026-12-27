//! The Selected page of a wild place (main.ts `placePane`): what it is, what it holds, what the
//! monks or the miners do for you, and the armies that could go in.

use bevy::prelude::*;

use super::{
    Action, BAD_INK, RESOURCES,
    selected::{act, button_row, cost_row, eyebrow_line, heading, muted, paragraph, stat_row},
};
use game_core::shires::{GOLD as PAY, REVOLT_GOLD, REVOLT_MEALS, REVOLT_MOST, Revolt, SETTLED, WATCHMEN};

use crate::{
    session::Session,
    territories::{self, Facts as Territory},
    ui_fonts::UiFonts,
    wild::Place,
};

const GOOD_INK: Color = Color::srgb(0.2, 0.37, 0.14);
const WOOD: usize = 0;
const GOLD: usize = 8;
const IRON: usize = 6;
/// An army this near a place stands beside it.
const BESIDE: f32 = 14.0;
/// Goodwill at which the monks send herbs.
const HERBS: i32 = 40;

const ABOUT: [&str; 8] = [
    "Monks who tend the sick. An army that enters ends any plague in your village and lifts spirits for fifteen days.",
    "An abandoned castle with a hoard of stone, iron, gold and planks in its cellars. An army that enters carries it home.",
    "Outlaws behind a stockade. A strong enough army clears it and takes its coin and iron; a weak one loses half its men.",
    "A warlord holds out among the boulders. Entering starts a real battle against the boss and his band.",
    "The Plague Doctor spreads sickness from here. Entering starts a battle: kill the doctor to end it.",
    "An old mine in the hills. An army that enters claims it and leaves up to eight foot soldiers as a garrison; while they hold it, ore comes home every day. Outlaws from camps nearby attack it now and then: a bigger garrison is attacked less often.",
    "A manor held from a lord. A Manor House provides grain. A Tower House watches the surrounding camps.",
    "The whole country is divided into territories, each with a boundary stone in the middle. Whoever holds one is paid from it every day, and nobody else may build there.",
];

/// An order given from the page.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum PlaceOrder {
    Enter(u32),
    Send(u32),
    Tithe,
    Abandon,
    Road,
    /// The garrison of a territory comes home.
    Leave,
    /// Food and gold for the people in revolt there, or no longer.
    Supply,
}

#[derive(Clone, PartialEq, Debug)]
struct ArmyNear {
    id: u32,
    away: i32,
    /// In the hundreds the page counts strength in.
    power: i32,
    strong: bool,
    coming: bool,
}

/// Everything the page shows; it is laid out again when this changes.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct PlaceFacts {
    place: Place,
    territory: Option<Territory>,
    armies: Vec<ArmyNear>,
    tithe: i32,
    gold: i32,
    wood: i32,
    /// Wood for a road to the shaft; none when there is no dry way.
    road: Option<i32>,
    holding: Option<[u32; 2]>,
    fiefs_open: bool,
    battle: bool,
    /// Of a camp or lair that troubles the village: how many there are, and how many are cleared.
    near: Option<[u32; 2]>,
}

pub(super) fn gather(session: &Session, fiefs_open: bool) -> Option<PlaceFacts> {
    let place = session.selected_place()?;
    let world = session.world();
    let stocks = world.stocks();
    let mut armies: Vec<_> = world
        .det_flat()
        .chunks_exact(17)
        .map(|army| {
            let id = army[0] as u32;
            let power = world.det_power(id);
            ArmyNear {
                id,
                away: Vec2::new(army[1], army[2]).distance(place.at).round() as i32,
                power: (power / 100.0).round() as i32,
                strong: power >= place.need,
                coming: session.is_visiting(id),
            }
        })
        .collect();
    armies.sort_by_key(|army| army.away);
    armies.truncate(5);
    let wants_road = place.kind == 5 && place.done && !place.road;
    Some(PlaceFacts {
        territory: territories::facts(session, &place),
        armies,
        tithe: world.tithe_cost(),
        gold: stocks.get(GOLD).copied().unwrap_or(0),
        wood: stocks.get(WOOD).copied().unwrap_or(0),
        road: wants_road
            .then(|| world.shaft_road_plan(place.index).len() as i32 / 2)
            .filter(|wood| *wood > 0),
        holding: world
            .fiefs_flat()
            .chunks_exact(3)
            .find(|record| record[0] as u32 == place.index)
            .map(|record| [record[1] as u32, record[2] as u32]),
        fiefs_open,
        battle: world.battle_active(),
        near: world
            .troubles_village(place.index)
            .then(|| world.raider_camps_cleared())
            .and_then(|counts| counts.try_into().ok()),
        place,
    })
}

pub(super) fn eyebrow(facts: &PlaceFacts) -> String {
    if let Some(territory) = &facts.territory {
        return format!("TERRITORY · {}", territories::NATURES[territory.nature].to_uppercase());
    }
    if facts.place.done {
        format!("WILD PLACE · {}", facts.place.status().to_uppercase())
    } else {
        "WILD PLACE".into()
    }
}

fn days(count: i32) -> String {
    format!("{count} day{}", if count == 1 { "" } else { "s" })
}

pub(super) fn page(
    body: &mut ChildSpawnerCommands,
    fonts: &UiFonts,
    icons: &Handle<Image>,
    facts: &PlaceFacts,
) {
    let place = &facts.place;
    if let Some(of) = &facts.territory {
        return territory(body, fonts, icons, facts, of);
    }
    if place.kind == 2 && !place.done {
        muted(body, &format!("A {} band", place.strength_word()));
    } else {
        muted(body, &place.status());
    }
    paragraph(body, ABOUT[usize::from(place.kind.min(7))]);
    if let Some([all, cleared]) = facts.near {
        paragraph(
            body,
            &format!("One of the {all} camps and lairs that trouble your village; {cleared} of them cleared now. Clear them all at one time and the raiders are broken."),
        );
    }
    if place.kind == 6 || (place.kind == 2 && place.done) {
        holding(body, facts);
    }
    match place.kind {
        0 if place.done => monks(body, fonts, icons, facts),
        1 if !place.done => {
            heading(body, fonts, "Hoard");
            paragraph(body, "Stone, iron, planks and gold:");
            cost_row(body, icons, &[(GOLD, place.gold, true)]);
        }
        2 => camp(body, fonts, icons, place),
        5 => shaft(body, fonts, icons, facts),
        _ => {}
    }
    if !place.done {
        armies(body, fonts, facts);
    }
}

/// A territory: who holds it, what it brings in, and how it can be had or left.
fn territory(body: &mut ChildSpawnerCommands, fonts: &UiFonts, icons: &Handle<Image>, facts: &PlaceFacts, of: &Territory) {
    let place = &facts.place;
    let men = |n: i64| format!("{n} soldier{}", if n == 1 { "" } else { "s" });
    let lives_there = of.built >= SETTLED;
    let whose = match &of.holder {
        _ if place.done && place.a > 0 => format!("Yours: {} hold it", men(place.a.into())),
        _ if of.revolt.is_some() => "Yours, but its people are in revolt".into(),
        _ if of.won => "Yours: its people are loyal to you".into(),
        _ if place.done => "Yours: your people live there".into(),
        Some((who, how)) if how.lived => format!("Held by {who}, whose people live there"),
        Some((who, how)) if how.men == 0 => format!("Held by {who} without soldiers"),
        Some((who, how)) => format!("Held by {who} with {}", men(how.men.into())),
        None => "Nobody's".into(),
    };
    muted(body, &whose);
    paragraph(body, ABOUT[7]);
    heading(body, fonts, "Brings in every day");
    cost_row(body, icons, &[(GOLD, PAY, true), (of.good.0, of.good.1, true)]);
    if let Some(revolt) = &of.revolt {
        return in_revolt(body, fonts, facts, revolt);
    }
    if place.done {
        heading(body, fonts, "Keeping it");
        paragraph(
            body,
            match (lives_there, place.a) {
                _ if of.won => "It was a fallen lord's, and its people have sworn to you: it stays yours without soldiers.",
                (true, 0) => "It stays yours for as long as three of your buildings stand there.",
                (true, _) => "Your people live there: it stays yours without soldiers too.",
                _ => "It is yours for as long as your soldiers hold it, or once three of your buildings stand there. They eat from your stores, and outlaws nearby may attack them.",
            },
        );
        if place.a > 0 {
            button_row(body, |row| {
                let what = if lives_there { "Call the soldiers home" } else { "Give it up (the soldiers come home)" };
                act(row, what, Some(Action::Place(PlaceOrder::Leave)), false);
            });
        }
        return;
    }
    heading(body, fonts, "Claiming it");
    match &of.holder {
        Some((_, how)) if how.lived => return muted(body, "It cannot be claimed while somebody lives there."),
        Some((who, _)) if of.away => return muted(body, &format!("{who} is away: nobody can take it meanwhile.")),
        Some((_, how)) if of.at_war => {
            let (need, fallen) = how.storming();
            paragraph(body, &if how.men == 0 {
                format!("You are at war, and nobody holds it: an army of at least {need} men takes it.")
            } else {
                format!("You are at war: an army of at least {need} men drives the soldiers off, and {fallen} of yours fall.")
            });
        }
        Some(_) => return muted(body, "Only in a war can it be taken from them."),
        None => {
            paragraph(body, "Send an army: four foot soldiers stay to hold it. Or build there: with three buildings it is yours without soldiers.");
            match of.built {
                0 => {}
                1 | 2 => muted(body, &format!("{} of the three buildings stand there.", of.built)),
                _ => muted(body, "Your people live there already: it will be yours within the day."),
            }
        }
    }
    armies(body, fonts, facts);
}

/// The people of a fallen lord's land: how long their revolt lasts and what they want.
fn in_revolt(body: &mut ChildSpawnerCommands, fonts: &UiFonts, facts: &PlaceFacts, revolt: &Revolt) {
    let days = |n: u8| format!("{n} day{}", if n == 1 { "" } else { "s" });
    heading(body, fonts, &format!("In revolt: {}", days(revolt.days)));
    paragraph(body, &format!("They want their own lord back. Every day that they get what is below brings the end a day nearer, and each thing they lack puts it off by a day. At more than {REVOLT_MOST} days they drive you out. Until then it pays nothing."));
    let stores = |enough: bool| match (revolt.supplied, enough) {
        (false, _) => ("you send none", false),
        (true, true) => ("in your stores", true),
        (true, false) => ("not enough in your stores", false),
    };
    let soldiers = if revolt.soldiers { ("they have seen them", true) } else { ("none in the last two days", false) };
    for (what, (now, good)) in [
        (format!("{REVOLT_MEALS} meals a day"), stores(revolt.food)),
        (format!("{REVOLT_GOLD} gold a day"), stores(revolt.gold)),
        (format!("An army of {WATCHMEN} or more there, or passing on patrol"), soldiers),
    ] {
        body.spawn((Node { flex_direction: FlexDirection::Column, ..default() }, children![
            (Text::new(what), TextFont::from_font_size(15.0), TextColor(super::PAPER_INK)),
            (Text::new(now), TextFont::from_font_size(13.0), TextColor(if good { GOOD_INK } else { BAD_INK })),
        ]));
    }
    button_row(body, |row| {
        act(row, if revolt.supplied { "Stop sending food and gold" } else { "Send food and gold" }, Some(Action::Place(PlaceOrder::Supply)), !revolt.supplied);
        act(row, "Give it up", Some(Action::Place(PlaceOrder::Leave)), false);
    });
    armies(body, fonts, facts);
}

/// What a lord may build where a camp stood, and what stands there.
fn holding(body: &mut ChildSpawnerCommands, facts: &PlaceFacts) {
    let site = facts.place.index;
    let locked = "Fiefs open later in the realm's story (Realm tab), or at once with \"All realm features\" in the settings.";
    match facts.holding {
        None if !facts.fiefs_open => muted(body, locked),
        None => button_row(body, |row| {
            for (what, kind) in [
                ("Build Manor House (100 gold, 60 stone)", 1),
                ("Build Tower House (150 gold, 60 stone)", 2),
            ] {
                act(row, what, Some(Action::FiefOrder(kind, site)), false);
            }
        }),
        Some([1, 0]) => {
            paragraph(body, "Manor House · grain from tenant holdings.");
            if facts.fiefs_open {
                button_row(body, |row| {
                    act(row, "Enfeoff a knight", Some(Action::FiefOrder(3, site)), false);
                });
            } else {
                muted(body, locked);
            }
        }
        Some([kind, vassal]) => paragraph(
            body,
            match (kind, vassal) {
                (_, 1..) => "Granted to a vassal",
                (2, _) => "Tower House · watches the nearby camps",
                _ => "Knight's fee",
            },
        ),
    }
}

/// The monks as neighbours: tithes, healing once a season, herbs.
fn monks(
    body: &mut ChildSpawnerCommands,
    fonts: &UiFonts,
    icons: &Handle<Image>,
    facts: &PlaceFacts,
) {
    let place = &facts.place;
    heading(body, fonts, "The monks");
    stat_row(body, &[(format!("{} / 100", place.a), "Goodwill")]);
    muted(
        body,
        if place.a >= HERBS {
            "Their herbs heal one sick villager a day."
        } else {
            "At 40 they send herbs that heal one sick villager a day."
        },
    );
    paragraph(
        body,
        &if place.c > 0 {
            format!("Sacked: they can take no tithe for {}.", days(place.c))
        } else if place.b > 0 {
            format!(
                "A tithe now raises goodwill; it heals all your sick again in {}.",
                days(place.b)
            )
        } else {
            "A tithe now raises goodwill and heals all your sick at once.".into()
        },
    );
    let afford = facts.gold >= facts.tithe;
    cost_row(body, icons, &[(GOLD, facts.tithe, afford)]);
    button_row(body, |row| {
        let ready = place.c == 0 && afford;
        act(row, "Pay a tithe", ready.then_some(Action::Place(PlaceOrder::Tithe)), true);
    });
    muted(
        body,
        "Outlaws from a camp nearby may sack an abbey nobody watches. An army standing here, or clearing the camps around it, protects it.",
    );
}

fn camp(body: &mut ChildSpawnerCommands, fonts: &UiFonts, icons: &Handle<Image>, place: &Place) {
    if place.done {
        heading(body, fonts, "Will they come back?");
        paragraph(
            body,
            &if place.c != 0 {
                "No: it is watched (an army, a watchtower, a toll post or a garrisoned mineshaft is near).".into()
            } else if place.b > 0 {
                format!(
                    "It stands empty. In {} outlaws may move back in, unless an army, a watchtower or toll post within reach, or a mineshaft garrison nearby keeps watch.",
                    days(place.b)
                )
            } else {
                "Outlaws may move back in any day now, unless something keeps watch over it.".to_string()
            },
        );
        return;
    }
    heading(body, fonts, "Strength");
    paragraph(
        body,
        &format!("An army needs a strength of {} to clear it.", (place.need / 100.0).round()),
    );
    heading(body, fonts, "Reward");
    cost_row(body, icons, &[(GOLD, place.gold, true), (IRON, place.iron, true)]);
    if place.a > 0 {
        let times = if place.a == 1 { "once".into() } else { format!("{} times", place.a) };
        muted(
            body,
            &format!("Outlaws have come back here {times}: it is stronger and pays more each time."),
        );
    }
}

fn shaft(
    body: &mut ChildSpawnerCommands,
    fonts: &UiFonts,
    icons: &Handle<Image>,
    facts: &PlaceFacts,
) {
    let place = &facts.place;
    let ore = usize::try_from(place.c).unwrap_or(0);
    let name = RESOURCES.get(ore).copied().unwrap_or("ore");
    heading(body, fonts, "Ore");
    cost_row(body, icons, &[(ore, place.b, true)]);
    muted(body, "Dug every day while it is held.");
    if place.road {
        paragraph(
            body,
            "A road joins it to your castle: everything dug comes home every day.",
        );
    } else {
        let train = if place.cart > 0 {
            format!(
                " (now {} on the way, home in {})",
                place.cart,
                days(place.cart_days)
            )
        } else {
            String::new()
        };
        let pile = if place.pile > 0 {
            format!(" ({} {name} now)", place.pile)
        } else {
            String::new()
        };
        paragraph(
            body,
            &format!(
                "No road: a slow mule train carries {} at a time{train}. Most of what is dug waits at the mouth{pile}.",
                place.b * 2
            ),
        );
        if place.done {
            match facts.road {
                Some(wood) => {
                    let afford = facts.wood >= wood;
                    cost_row(body, icons, &[(WOOD, wood, afford)]);
                    button_row(body, |row| {
                        let order = afford.then_some(Action::Place(PlaceOrder::Road));
                        act(row, "Lay a road to it", order, true);
                    });
                }
                None => muted(
                    body,
                    "There is no dry way to lay a road from your castle to it.",
                ),
            }
        }
    }
    if place.done {
        muted(
            body,
            "The garrison eats from your stores like every soldier; if the food runs out, one of them deserts each day.",
        );
    }
    muted(
        body,
        &if place.h > 0.0 {
            format!(
                "Outlaws camp within reach: about a {}% chance a day of an attack on a small garrison (less with more men). Each attack kills half the garrison. Clearing the camp nearby ends it.",
                place.h.round().max(1.0)
            )
        } else {
            "No outlaw camp is within reach: it is safe for now.".into()
        },
    );
    if place.done {
        button_row(body, |row| {
            act(
                row,
                "Abandon (the garrison comes home)",
                Some(Action::Place(PlaceOrder::Abandon)),
                false,
            );
        });
    }
}

fn armies(body: &mut ChildSpawnerCommands, fonts: &UiFonts, facts: &PlaceFacts) {
    if facts.armies.is_empty() {
        muted(
            body,
            "You have no army in the field. Form one at the barracks (Military tab), then send it here.",
        );
        return;
    }
    heading(body, fonts, "Your armies");
    for army in &facts.armies {
        let here = (army.away as f32) < BESIDE;
        body.spawn(Node {
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            column_gap: Val::Px(10.0),
            ..default()
        })
        .with_children(|line| {
            line.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                flex_grow: 1.0,
                flex_basis: Val::ZERO,
                ..default()
            })
            .with_children(|words| {
                eyebrow_line(
                    words,
                    &if here {
                        format!("ARMY {} · HERE", army.id)
                    } else {
                        format!("ARMY {} · {} AWAY", army.id, army.away)
                    },
                );
                let odds = match (facts.place.kind, army.strong) {
                    (2, true) => ": strong enough",
                    (2, false) => ": too weak",
                    _ => "",
                };
                words.spawn((
                    Text::new(format!("Strength {}{odds}", army.power)),
                    TextFont::from_font_size(15.0),
                    TextColor(if facts.place.kind == 2 && !army.strong {
                        BAD_INK
                    } else {
                        super::PAPER_INK
                    }),
                ));
            });
            line.spawn(Node::default()).with_children(|button| {
                let ready = !facts.battle;
                let claim = facts.territory.is_some();
                if here && facts.place.done && claim {
                    act(button, "Standing guard", None, false);
                } else if here {
                    let order = ready.then_some(Action::Place(PlaceOrder::Enter(army.id)));
                    act(button, if claim { "Claim it" } else { "Enter" }, order, true);
                } else if army.coming {
                    act(button, "On its way", None, false);
                } else {
                    let order = ready.then_some(Action::Place(PlaceOrder::Send(army.id)));
                    act(button, if claim { "Send" } else { "Send in" }, order, false);
                }
            });
        });
    }
}
