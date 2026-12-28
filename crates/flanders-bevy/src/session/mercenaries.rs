//! What the player does with the captains of the free companies (game-core's mercenaries.rs): hires them, goes higher than
//! somebody else, and lets them go. What happens to them is told here too.

use game_core::{
    EV_CAPTAIN,
    mercenaries::{self, BOAR, CAPTAINS, ME, NOBODY, OPEN_DAY},
};
use serde_json::json;

use super::{Session, voyages::good};
use crate::news::Tone;

/// An order to do with a captain.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum CaptainOrder {
    /// So much gold a day: to hire this captain, or to keep them.
    Offer(usize, i32),
    /// Back to the fortress, or the offer is off.
    LetGo(usize),
}

/// What each captain is called, whom they lead, and what they are good for.
const NAMES: [(&str, &str, &str); CAPTAINS] = [
    ("Jan the Boar", "Brabanters, feared from here to the Rhine", "Your raids bring home half as much loot again."),
    ("Lanfranco of Genoa", "Crossbowmen from over the Alps", "Your soldiers are trained half as fast again."),
    ("Sir Hugh", "The White Company, in bright armour", "25 more renown. His men behave: nobody is less happy."),
    ("Griet of Ghent", "Gunners with their engines", "Your catapults and rams are built twice as fast."),
    ("Ferran of Aragon", "Almogavars, men of the mountains", "Your armies march a fifth faster."),
];

pub(crate) fn captain_name(k: usize) -> &'static str {
    NAMES[k.min(CAPTAINS - 1)].0
}

/// Whom a captain leads, and what the village has from it.
pub(crate) fn captain_words(k: usize) -> (&'static str, &'static str) {
    let (_, men, what) = NAMES[k.min(CAPTAINS - 1)];
    (men, what)
}

/// Why an order was not carried out.
pub(crate) fn no_captain_words(no: i32) -> String {
    match no {
        -2 => format!("The captains look for work from day {} on.", OPEN_DAY + 1),
        -3 => "You have this captain already.".into(),
        -4 => "Your offer is the highest already.".into(),
        -5 => "Two captains are enough for one village.".into(),
        -6 => "You need gold for three days.".into(),
        -7 => "You did not pay this captain once. That is not forgotten yet.".into(),
        -8 => "That is too little.".into(),
        -9 => "Not while there is a fight.".into(),
        _ => "That cannot be done now.".into(),
    }
}

impl Session {
    /// Carries out an order to do with a captain, and says what came of it.
    pub(crate) fn captain_order(&mut self, order: CaptainOrder) -> String {
        if self.is_replay() || !self.is_village() {
            return String::new();
        }
        let (kind, k, wage) = match order {
            CaptainOrder::Offer(k, wage) => (1, k, wage),
            CaptainOrder::LetGo(k) => (2, k, 0),
        };
        let k = k.min(CAPTAINS - 1);
        let before = self.world.mercs().posts[k];
        let done = self.world.captain_act(kind, k as i32, wage);
        if done < 0 {
            return no_captain_words(done);
        }
        self.record(json!({"op":"captain","kind":kind,"idx":k as i32,"x":wage}));
        self.revision += 1;
        let name = captain_name(k);
        match (order, before.lord) {
            (CaptainOrder::Offer(..), ME) => format!("{name} stays, for {wage} gold a day."),
            (CaptainOrder::Offer(..), NOBODY) => format!("{name} joins you, for {wage} gold a day."),
            (CaptainOrder::Offer(..), lord) => format!("You offer {wage} gold a day to {name}. {} has half a day to go higher.", self.name_of_tag(lord)),
            (CaptainOrder::LetGo(_), ME) => format!("{name} goes back to the fortress, with all soldiers of the company."),
            (CaptainOrder::LetGo(_), _) => format!("You offer {name} nothing any more."),
        }
    }

    /// Takes what happened with the captains out of the village's events, and tells it.
    pub(super) fn hear_of_the_captains(&mut self, events: &mut Vec<i32>) {
        if !events.chunks_exact(4).any(|event| event[0] == EV_CAPTAIN) {
            return;
        }
        let mut others = Vec::with_capacity(events.len());
        for event in events.chunks_exact(4) {
            if event[0] != EV_CAPTAIN {
                others.extend_from_slice(event);
            } else if let Some((text, tone)) = self.tidings_of_a_captain(event[1], event[2]) {
                self.report(text, tone);
            }
        }
        *events = others;
    }

    fn tidings_of_a_captain(&self, what: i32, k: i32) -> Option<(String, Tone)> {
        use Tone::{Bad, Good, Info};
        let k = usize::try_from(k).unwrap_or(0).min(CAPTAINS - 1);
        let name = captain_name(k);
        let mercs = self.world.mercs();
        let post = mercs.posts[k];
        // (whoever offered more has the captain by now, or not yet)
        let rival = if post.bidder > 0 && post.bidder != ME { post.bidder } else { post.lord };
        Some(match what {
            mercenaries::CA_OPEN => ("In a fortress in the hills five captains look for work. Whoever pays them has their soldiers (Realm, Captains).".into(), Info),
            mercenaries::CA_JOINED => (format!("{name} joins your army with {} soldiers, for {} gold a day.", mercs.deals[k].men.iter().sum::<u32>(), post.wage), Good),
            mercenaries::CA_OFFER => (format!("{} offers {} gold a day to {name}. Go higher within half a day, or lose the company (Realm, Captains).", self.name_of_tag(rival), post.bid), Bad),
            mercenaries::CA_KEPT => (format!("{name} stays with you, for {} gold a day.", post.wage), Good),
            mercenaries::CA_LOST => (format!("{name} has gone over to {} with the whole company.", self.name_of_tag(rival)), Bad),
            mercenaries::CA_BEATEN => (format!("{} pays {name} more than you offered.", self.name_of_tag(rival)), Info),
            mercenaries::CA_UNPAID => (format!("There was no gold for {name} this morning. Tomorrow the soldiers take what they can carry."), Bad),
            mercenaries::CA_PLUNDER => {
                let taken: Vec<_> = mercs.taken.iter().filter(|(_, n)| *n > 0).map(|&(res, n)| format!("{n} {}", good(res))).collect();
                if taken.is_empty() {
                    (format!("{name} was not paid. The soldiers set a house on fire and left."), Bad)
                } else {
                    (format!("{name} was not paid. The soldiers took {}, set a house on fire and left.", taken.join(", ")), Bad)
                }
            }
            mercenaries::CA_DRIVEN => (format!("{name} was not paid, and the soldiers wanted to plunder. Your own drove them out in time."), Info),
            mercenaries::CA_FALLEN => (format!("All soldiers of {name} have fallen. The captain goes back to the fortress."), Bad),
            _ => return None,
        })
    }

    /// Captains with a neighbour, with the player, and one whom both want (for pictures).
    pub(crate) fn show_captains(&mut self) {
        self.world.cheat(3, 0, 0);
        self.world.cheat(0, 8, 600);
        while !self.world.captains_open() {
            self.world.step();
        }
        self.world.take_events();
        let tags: Vec<i32> = self.rivals().iter().map(|rival| rival.tag).collect();
        self.world.captain_act(1, BOAR as i32, 15);
        self.world.captain_act(1, mercenaries::FERRAN as i32, 16);
        if let Some(campaign) = &mut self.campaign {
            campaign.show_captains(&mut self.world, &tags);
        }
        self.revision += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_core::DAY;

    #[test]
    fn everything_about_the_captains_is_told_in_dutch_too() {
        let mut session = Session::new(game_core::World::new(1337, 0, 0), None);
        let mut said = vec![session.captain_order(CaptainOrder::Offer(0, 12))];
        session.show_captains();
        for k in 0..CAPTAINS {
            for wage in [2, 40] {
                said.push(session.captain_order(CaptainOrder::Offer(k, wage)));
            }
            said.extend((1..=10).filter_map(|what| session.tidings_of_a_captain(what, k as i32)).map(|(text, _)| text));
            said.push(session.captain_order(CaptainOrder::LetGo(k)));
            said.extend([NAMES[k].0, NAMES[k].1, NAMES[k].2].map(str::to_string));
        }
        said.extend((-9..0).map(no_captain_words));
        for lord in [ME, NOBODY, 7] {
            said.push(match lord {
                ME => "Jan the Boar stays, for 12 gold a day.".into(),
                NOBODY => "Jan the Boar joins you, for 12 gold a day.".into(),
                _ => "You offer 12 gold a day to Jan the Boar. A rival has half a day to go higher.".into(),
            });
        }
        said.push("You offer Jan the Boar nothing any more.".into());
        said.sort();
        said.dedup();
        let unknown: Vec<_> = said.iter().filter(|text| !text.is_empty() && !crate::dutch::understands(text)).collect();
        assert!(unknown.is_empty(), "{unknown:#?}");
    }

    #[test]
    fn a_captain_who_is_not_paid_twice_plunders_and_that_is_told() {
        let mut session = Session::new(game_core::World::new(1337, 0, 0), None);
        session.show_captains();
        assert!(session.world.has_captain(BOAR));
        session.notes.clear();
        for _ in 0..3 * DAY {
            let gold = session.world.stocks()[8];
            session.world.cheat(0, 8, -gold);
            session.let_pass(1);
        }
        let told: Vec<_> = session.notes.iter().map(|note| note.0.clone()).collect();
        assert!(told.iter().any(|text| text.starts_with("There was no gold for Jan the Boar")), "{told:?}");
        assert!(told.iter().any(|text| text.contains("was not paid")) && !session.world.has_captain(BOAR), "{told:?}");
        assert!(session.captain_order(CaptainOrder::Offer(BOAR, 100)).starts_with("You did not pay this captain"));
    }
}
