//! What the player does with the cloth town (game-core's cloth.rs): grants freedoms, answers the guilds, ends a strike,
//! and makes the village a free city. What happens in the town is told here too.

use game_core::{
    EV_TOWN,
    cloth::{self, A_FREEDOM, A_GOODS, Ask, N_FREEDOMS, N_GUILDS},
};
use serde_json::json;

use super::Session;
use crate::{campaign::RESOURCE_NAMES, news::Tone};

/// An order to do with the town.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum TownOrder {
    /// Grant a freedom (`cloth::F_*`), or take it back.
    Grant(u8),
    Revoke(u8),
    /// What a guild asks: give it, or say no.
    Give,
    Refuse,
    /// Strikers of a guild (`cloth::G_*`): pay them, or send soldiers.
    Pay(u8),
    Break(u8),
    /// Keep the cloth for the ships, or let the hall sell it.
    Keep(bool),
    /// A free city, by the king's letter or without asking.
    Letter,
    Declare,
}

pub(crate) const GUILDS: [&str; N_GUILDS] = ["Weavers", "Butchers", "Smiths", "Masons"];
pub(crate) const FREEDOMS: [&str; N_FREEDOMS] = ["Judges of their own", "No tolls", "The wool staple", "The right to bear arms", "Town air makes free"];

pub(crate) fn guild_name(guild: i32) -> &'static str {
    usize::try_from(guild).ok().and_then(|guild| GUILDS.get(guild)).copied().unwrap_or("guilds")
}

/// What a guild wants, in a few words.
pub(crate) fn ask_words(ask: Ask) -> String {
    match ask.kind {
        A_GOODS => format!("{} {}", ask.amount, RESOURCE_NAMES.get(usize::from(ask.res)).copied().unwrap_or("goods")),
        A_FREEDOM => format!("a freedom: {}", FREEDOMS.get(usize::from(ask.res)).copied().unwrap_or("").to_lowercase()),
        _ => "a day of rest".into(),
    }
}

/// Why an order was not carried out.
pub(crate) fn town_words(order: TownOrder, no: i32) -> &'static str {
    match (order, no) {
        (TownOrder::Revoke(_), -7) => "A free city keeps its freedoms.",
        (TownOrder::Letter | TownOrder::Declare, -2) => "Your town is not ready for it yet.",
        (TownOrder::Letter | TownOrder::Declare, -7) => "Your town is free already, or on its way to it.",
        (TownOrder::Letter, -8) => "The Crown does not like you enough.",
        (TownOrder::Letter, -6) => "You have not enough gold or cloth.",
        (_, -2) => "You need a cloth hall first.",
        (_, -3) => "The chest is full. A higher belfry holds more freedoms.",
        (_, -5) => "The guilds bear arms: soldiers cannot force them.",
        (_, -6) => "You have not enough of it.",
        (_, -8) => "It takes 10 soldiers at home.",
        (_, -9) => "You do not hold your land from the Crown.",
        (_, -10) => "Not while there is fighting.",
        _ => "That cannot be done now.",
    }
}

impl Session {
    /// Carries out an order to do with the town, and says what came of it.
    pub(crate) fn town_order(&mut self, order: TownOrder) -> String {
        if self.is_replay() || !self.is_village() {
            return String::new();
        }
        let (kind, a) = match order {
            TownOrder::Grant(freedom) => (1, freedom.into()),
            TownOrder::Revoke(freedom) => (2, freedom.into()),
            TownOrder::Give => (3, 0),
            TownOrder::Refuse => (4, 0),
            TownOrder::Pay(guild) => (5, guild.into()),
            TownOrder::Break(guild) => (6, guild.into()),
            TownOrder::Keep(keep) => (7, keep.into()),
            TownOrder::Letter => (8, 0),
            TownOrder::Declare => (9, 0),
        };
        let asked = self.world.town().ask;
        let price = self.world.strike_price();
        let done = self.world.town_act(kind, a);
        if done < 0 {
            return town_words(order, done).into();
        }
        self.record(json!({"op":"town","kind":kind,"idx":a}));
        self.revision += 1;
        let freedom = |which: u8| FREEDOMS.get(usize::from(which)).copied().unwrap_or("");
        let asker = guild_name(asked.map_or(-1, |ask| ask.guild.into())).to_lowercase();
        match order {
            TownOrder::Grant(which) => format!("The letter lies in the chest of the belfry: {}.", freedom(which).to_lowercase()),
            TownOrder::Revoke(which) => format!("You tore up a freedom: {}. The guilds will not forget it.", freedom(which).to_lowercase()),
            TownOrder::Give => format!("The {asker} thank you."),
            TownOrder::Refuse => format!("You sent the {asker} away."),
            TownOrder::Pay(guild) => format!("You paid {price} gold. The {} work again.", guild_name(guild.into()).to_lowercase()),
            TownOrder::Break(guild) => format!("Your soldiers drove the {} back to work.", guild_name(guild.into()).to_lowercase()),
            TownOrder::Keep(true) => "The cloth stays in your stores, for the ships.".into(),
            TownOrder::Keep(false) => "The hall sells your cloth again.".into(),
            // (the news tells these)
            TownOrder::Letter | TownOrder::Declare => String::new(),
        }
    }

    /// Takes what happened in the town out of the village's events, and tells it.
    pub(super) fn hear_of_town(&mut self, events: &mut Vec<i32>) {
        if !events.chunks_exact(4).any(|event| event[0] == EV_TOWN) {
            return;
        }
        let mut others = Vec::with_capacity(events.len());
        for event in events.chunks_exact(4) {
            if event[0] != EV_TOWN {
                others.extend_from_slice(event);
            } else if let Some((text, tone)) = self.tidings_of_town(event[1], event[2]) {
                self.report(text, tone);
            }
        }
        *events = others;
    }

    fn tidings_of_town(&self, what: i32, b: i32) -> Option<(String, Tone)> {
        use Tone::{Bad, Good, Info};
        let guild = guild_name(b);
        Some(match what {
            cloth::TO_BEGUN => ("Your cloth hall is open. The weavers, butchers, smiths and masons have founded their guilds (Realm, Town).".into(), Good),
            cloth::TO_ASK => {
                let ask = self.world.town().ask?;
                (format!("The {} ask for {}.", guild.to_lowercase(), ask_words(ask)), Info)
            }
            cloth::TO_ANGRY => (format!("The {} waited in vain for your answer. They are angry.", guild.to_lowercase()), Bad),
            cloth::TO_STRIKE => (format!("The {} are on strike.", guild.to_lowercase()), Bad),
            cloth::TO_STRIKE_OVER => (format!("The {} work again.", guild.to_lowercase()), Good),
            cloth::TO_DRAGON_LOST => (format!("{} took the golden dragon off your belfry! Win a battle there and you bring it home.", self.name_of_tag(b)), Bad),
            cloth::TO_DRAGON_WON if b == 1 => ("Your soldiers brought a golden dragon home. It stands on your belfry now.".into(), Good),
            cloth::TO_DRAGON_WON => ("Your soldiers brought a golden dragon home. You have no tower for it, so its copper was sold for 150 gold.".into(), Good),
            cloth::TO_FREE if b == 0 => ("The king has set his seal to it: your village is a free city.".into(), Good),
            cloth::TO_FREE => ("The Crown's army is beaten: your village is a free city.".into(), Good),
            cloth::TO_CRUSHED if b < 0 => ("The Crown's army has won. Your town is not free.".into(), Bad),
            cloth::TO_CRUSHED => (
                format!("The Crown's army has won. Your town is not free, and one freedom was torn up: {}.", FREEDOMS.get(b as usize).copied().unwrap_or("").to_lowercase()),
                Bad,
            ),
            cloth::TO_RISEN => ("The bell rings: your town calls itself free. The Crown sends an army.".into(), Bad),
            _ => return None,
        })
    }

    #[cfg(test)]
    pub(crate) fn set_town(&mut self, goodwill: i32, freedoms: u8, ask: Option<u8>) {
        self.world.town_set(goodwill, freedoms, ask);
    }

    /// A town with a cloth hall, one freedom and a guild that wants something (for pictures).
    pub(crate) fn show_town(&mut self) {
        self.world.cheat(3, 0, 0);
        self.world.cheat(16, 1, 0);
        for kind in [game_core::WEAVER, game_core::CLOTH_HALL] {
            let world = &mut self.world;
            let _ = (0..900).any(|k| {
                let (way, far) = (k as f32 * 2.399_963, 14.0 + k as f32 * 0.1);
                world.place(kind, (way.cos() * far) as i32, (way.sin() * far) as i32, 0) >= 0
            });
        }
        self.world.town_set(58, 0b10, Some(A_GOODS));
        self.revision += 1;
    }
}

#[cfg(test)]
mod tests {
    use game_core::cloth::{A_REST, F_AIR, F_TOLL};

    use super::*;

    #[test]
    fn everything_about_the_town_is_told_in_dutch_too() {
        let mut session = Session::new(game_core::World::new(1337, 0, 0), None);
        session.show_town();
        let mut said: Vec<String> = Vec::new();
        for kind in [A_GOODS, A_FREEDOM, A_REST] {
            session.world.town_set(58, 0b10, Some(kind));
            for what in 1..=10 {
                for b in -1..5 {
                    said.extend(session.tidings_of_town(what, b).map(|(text, _)| text));
                }
            }
            said.push(session.town_order(TownOrder::Give));
            session.world.town_set(58, 0b10, Some(kind));
            said.push(session.town_order(TownOrder::Refuse));
        }
        let orders = [
            TownOrder::Grant(F_AIR), TownOrder::Revoke(F_TOLL), TownOrder::Revoke(F_AIR), TownOrder::Give, TownOrder::Refuse, TownOrder::Pay(0), TownOrder::Break(1), TownOrder::Keep(true),
            TownOrder::Keep(false), TownOrder::Letter, TownOrder::Declare,
        ];
        for order in orders {
            said.extend((-10..0).map(|no| town_words(order, no).to_string()));
            said.push(session.town_order(order));
        }
        said.extend((0..N_FREEDOMS as u8).map(|which| {
            session.world.town_set(58, 0, None);
            session.town_order(TownOrder::Grant(which))
        }));
        said.retain(|text| !text.is_empty());
        said.sort();
        said.dedup();
        let unknown: Vec<_> = said.iter().filter(|text| !crate::dutch::understands(text)).collect();
        assert!(unknown.is_empty(), "{unknown:#?}");
    }

    #[test]
    fn a_guild_gets_what_it_asked_and_a_full_chest_takes_no_more() {
        let mut session = Session::new(game_core::World::new(1337, 0, 0), None);
        assert_eq!(session.town_order(TownOrder::Grant(F_TOLL)), "You need a cloth hall first.");
        session.show_town();
        let wool = |session: &Session| session.world().stocks()[17];
        let before = wool(&session);
        assert_eq!(session.town_order(TownOrder::Give), "The weavers thank you.");
        assert_eq!(wool(&session), before - 30);
        assert_eq!(session.town_order(TownOrder::Give), "That cannot be done now.");
        assert!(session.town_order(TownOrder::Grant(F_AIR)).starts_with("The chest is full"));
        assert!(session.town_order(TownOrder::Revoke(F_TOLL)).starts_with("You tore up a freedom: no tolls."));
        assert!(session.town_order(TownOrder::Grant(F_AIR)).ends_with("town air makes free."));
    }
}
