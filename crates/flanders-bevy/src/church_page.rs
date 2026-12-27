//! The Church on its page of the Realm: faith and the scale between heaven and hell, what the Church asks for, priests
//! and where they go, the blessings and the wrath that faith pays for, and the bishop. What things mean is in the notes
//! beside the pointer; the page itself says as little as possible.

use game_core::faith::{self, P_HARVEST, P_LIGHTNING, P_PLAGUE, P_WARD};

use super::{
    Action,
    page::{Block, Look},
};
use crate::session::{
    Session,
    faith::{ChurchOrder, POWER_NAMES, STAGE_NAMES, mission_words, next_step, power_words, priest_words},
};

fn days(n: u64) -> String {
    format!("{n} day{}", if n == 1 { "" } else { "s" })
}

/// What a part of the scale does to the village.
pub(super) fn stage_words(scale: i32) -> &'static str {
    match faith::stage(scale) {
        0 => "Happiness −8, half the faith, poor harvests and a curse now and then.",
        1 => "Happiness −3 and less faith.",
        2 => "Good and bad deeds move it: alms, low taxes and kept promises, or wrath and hard rule.",
        3 => "Happiness +3 and more faith.",
        _ => "Happiness +6, a quarter more faith, better harvests and a miracle now and then.",
    }
}

/// What a power does, in a few words.
fn effect(power: u8) -> &'static str {
    match power {
        P_HARVEST => "Farms yield 30% more for 5 days",
        faith::P_HEALING => "Heals all the sick and ends a plague",
        faith::P_ZEAL => "Soldiers fight 15% harder for 3 days",
        P_WARD => "Turns away the next wrath, for 8 days",
        P_LIGHTNING => "Three buildings are struck and burn",
        faith::P_FIRE => "Eight buildings beside each other burn",
        _ => "People fall ill",
    }
}

fn offer_of_power(world: &game_core::World, power: u8, label: &str, action: Option<Action>, look: Look) -> Block {
    let (cost, may) = power_words(world, power);
    Block::offer(POWER_NAMES[usize::from(power)], format!("{}. {cost}", effect(power)), label, action.filter(|_| may), look)
}

/// Whom the village can call down wrath on: the tag, the name, and what stands in the way.
fn targets(session: &Session) -> Vec<(i32, String, Option<String>)> {
    let rivals = session.rivals().iter().enumerate().filter(|(_, rival)| !rival.is_ruin());
    rivals.map(|(index, rival)| (rival.tag, rival.name.to_string(), session.strike_refusal(index))).collect()
}

/// The neighbour whom wrath is aimed at: the chosen one, or else the first.
fn aim(all: &[(i32, String, Option<String>)], chosen: i32) -> usize {
    all.iter().position(|(tag, ..)| *tag == chosen).unwrap_or(0)
}

/// Everything about the faith; without a chapel only how to begin.
pub(super) fn page(session: &Session, chosen: i32) -> Vec<Block> {
    let world = session.world();
    let faith = world.faith();
    let isle = session.holy_city().map(|_| {
        Block::Card("The Holy City", vec![
            Block::Text("The Church has its cathedral on a rock in the western sea.".into()),
            Block::Buttons(vec![("Go to the Holy City".into(), Some(Action::VisitHolyCity), Look::Plain)]),
        ])
    });
    if !faith.begun {
        let begin = Block::Card("Faith", vec![Block::Text("Build a chapel, and the Church sends your first priest. Faith then pays for blessings, or for wrath on others.".into())]);
        return std::iter::once(begin).chain(isle).collect();
    }
    let income = world.faith_income()[5];
    let home = faith.priests as usize - faith.missions.len().min(faith.priests as usize);
    let mut out = vec![
        Block::Stats(vec![
            (faith.faith.to_string(), "Faith"),
            (format!("+{income}"), "Every day"),
            (world.church_standing().to_string(), "Standing with the Church"),
            (format!("{home} / {}", faith.priests), "Priests at home"),
        ]),
        Block::Scale(faith.scale, STAGE_NAMES[faith::stage(faith.scale)]),
        Block::Muted(stage_words(faith.scale).into()),
    ];
    let order = |order| Some(Action::Church(order));
    if let Some(ask) = faith.ask {
        let name = super::RESOURCES.get(usize::from(ask.res)).copied().unwrap_or("Goods").to_lowercase();
        let left = ask.until.saturating_sub(world.tick()).div_ceil(game_core::DAY);
        let stock = world.stocks().get(usize::from(ask.res)).copied().unwrap_or(0);
        let bring = stock.min(ask.left());
        out.push(Block::Card(
            "The Church asks",
            vec![
                Block::Progress { part: ask.given as f32 / ask.amount.max(1) as f32, left: format!("{} / {} {name}", ask.given, ask.amount), right: format!("{} left", days(left)) },
                Block::Buttons(vec![
                    (if bring > 0 { format!("Bring {bring} {name}") } else { format!("No {name} in store") }, order(ChurchOrder::Bring).filter(|_| bring > 0), Look::Plain),
                    ("Refuse".into(), order(ChurchOrder::Refuse), Look::Stern),
                ]),
            ],
        ));
    }
    let (cost, may) = priest_words(world);
    let mut priests = vec![Block::offer("Another priest", cost, "Ordain", order(ChurchOrder::Ordain).filter(|_| may), Look::Plain)];
    for (name, step, part, left) in session.missions() {
        priests.push(Block::Progress { part, left: format!("{name}: {step}"), right: days(left) });
    }
    let lands = session.lands_to_convert();
    if lands.is_empty() {
        priests.push(Block::Muted("Explore the land: priests go to territories you have seen.".into()));
    }
    for (j, name, level) in lands {
        let (cost, may) = mission_words(world, j);
        priests.push(Block::offer(name, format!("{}: {cost}", capital(next_step(level))), "Send a priest", order(ChurchOrder::Preach(j)).filter(|_| may), Look::Plain));
    }
    out.push(Block::Card("Priests", priests));
    out.push(Block::Card(
        "Blessings",
        (P_HARVEST..=P_WARD).map(|power| offer_of_power(world, power, "Ask for it", order(ChurchOrder::Bless(power)), Look::Plain)).collect(),
    ));
    let all = targets(session);
    let mut wrath = Vec::new();
    if let Some((tag, _, refusal)) = all.get(aim(&all, chosen)) {
        wrath.push(Block::Buttons(
            all.iter().map(|(of, name, _)| (name.clone(), Some(Action::AimWrath(*of)), if of == tag { Look::Chosen } else { Look::Plain })).collect(),
        ));
        match refusal {
            Some(why) => wrath.push(Block::Muted(why.clone())),
            None => wrath.extend((P_LIGHTNING..=P_PLAGUE).map(|power| offer_of_power(world, power, "Call it down", order(ChurchOrder::Strike(power, *tag)), Look::Stern))),
        }
    } else {
        wrath.push(Block::Muted("There is nobody to call it down on.".into()));
    }
    out.push(Block::Card("Wrath", wrath));
    out.extend(isle);
    out
}

fn capital(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::construction::page::words;

    #[test]
    fn the_page_tells_how_to_begin_and_then_what_faith_is_for() {
        let mut session = Session::new(game_core::World::new(1337, 0, 0), None);
        assert!(words(&page(&session, 0)).contains("Build a chapel"));
        session.show_faith();
        let text = words(&page(&session, 0));
        for part in ["# The Church asks", "# Priests", "# Blessings", "# Wrath", "In grace", "Rich harvest (Farms yield 30% more for 5 days. 40 faith) [Ask for it]"] {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert!(text.contains("nobody to call it down on"));
    }
}
