//! What the player does at the Great Fair (game-core's fair.rs): bids, trades at the stalls, and enters the contests.
//! What happens there is told here too.

use game_core::{
    DAY, EV_FAIR,
    fair::{self, C_JOUST, C_SHOOT, C_WRESTLE, LOTS, ME, MERCHANTS, N_LOTS, N_TOWNS, PRIZES, Stall},
};
use serde_json::json;

use super::{Session, voyages::good};
use crate::news::Tone;

/// An order to do with the fair.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum FairOrder {
    /// So much gold for a lot (0 to 3).
    Bid(usize, i32),
    /// So much at a stall (0 to 3).
    Trade(usize, i32),
    /// An archer shoots the popinjay for the lord; or he has shot himself, and brought down so many birds.
    Archer,
    Shot(u8),
    /// A bout of a contest (`fair::C_*`) with a move.
    Bout(usize, u8),
}

pub(crate) const TOWNS: [&str; N_TOWNS] = ["Torhout", "Bruges", "Ypres", "Lille", "Messines"];

/// What each lot is called, the same within a sentence, and what it is good for.
const LOT_NAMES: [(&str, &str, &str); N_LOTS] = [
    ("Two warhorses", "two warhorses", "Two knights ride home on them."),
    ("A siege engine", "a siege engine", "A catapult for your army."),
    ("A master mason", "a master mason", "For 8 days your builders work twice as fast."),
    ("Spices from the East", "spices from the East", "8 more happiness for 8 days."),
    ("A relic", "a relic", "40 more devotion at once. It stays: 1 more happiness."),
    ("A tapestry from Arras", "a tapestry from Arras", "It hangs in your hall for good: 2 more happiness."),
    ("A lion", "a lion", "The counts of Flanders kept lions. For good: 3 more happiness and 30 renown."),
    ("An old map", "an old map", "It shows the land for 500 m round the fair."),
    ("Tools and iron", "tools and iron", "A wagon with 25 tools and 25 iron."),
];

/// The merchants who bid (-1 to -5).
const MERCHANT_NAMES: [&str; MERCHANTS as usize] = ["Dino of Lucca", "Tideman of Lübeck", "Jakemes of Arras", "Marco of Genoa", "Guy of Troyes"];

/// The moves of the wrestlers and of the jousters. Each beats the one after it, the last beats the first.
pub(crate) const MOVES: [[&str; 3]; 2] = [["Grip", "Trip", "Lift"], ["Helm", "Shield", "Lean aside"]];

pub(crate) fn town_name(town: u8) -> &'static str {
    TOWNS[usize::from(town).min(N_TOWNS - 1)]
}

pub(crate) fn lot_words(kind: u8) -> (&'static str, &'static str, &'static str) {
    LOT_NAMES[usize::from(kind).min(N_LOTS - 1)]
}

/// Why an order was not carried out.
fn fair_words(order: FairOrder, no: i32) -> &'static str {
    match (order, no) {
        (_, -2) => "There is no fair now.",
        (FairOrder::Bid(..), -3) => "The hammer has fallen on that.",
        (FairOrder::Bid(..), -4) => "Your bid is the highest already.",
        (FairOrder::Bid(..), -7) => "You have one already.",
        (FairOrder::Bid(..), -8) => "Somebody was quicker. Bid more.",
        (FairOrder::Trade(..), -3) => "This stall is done for this fair.",
        (FairOrder::Trade(..), -7) => "Your stores are full, or you have none of it.",
        (FairOrder::Archer | FairOrder::Shot(_) | FairOrder::Bout(..), -3) => "You have had your turn at this fair.",
        (FairOrder::Bout(..), -5) => "You need a knight at home for this.",
        (_, -6) => "You have not enough gold for this.",
        _ => "That cannot be done now.",
    }
}

impl Session {
    /// Who made a bid.
    pub(crate) fn bidder(&self, who: i32) -> String {
        match who {
            ME => "you".into(),
            0 => "nobody".into(),
            1.. => self.name_of_tag(who),
            _ => MERCHANT_NAMES[((-1 - who).max(0) as usize).min(MERCHANT_NAMES.len() - 1)].into(),
        }
    }

    fn lot_of(&self, i: usize) -> &'static str {
        let world = &self.world;
        lot_words(fair::fair_lots(world.map_seed(), world.fair().no)[i.min(LOTS - 1)]).1
    }

    /// Carries out an order to do with the fair, and says what came of it.
    pub(crate) fn fair_order(&mut self, order: FairOrder) -> String {
        if self.is_replay() || !self.is_village() {
            return String::new();
        }
        let (kind, a, b) = match order {
            FairOrder::Bid(lot, price) => (1, lot as i32, price),
            FairOrder::Trade(stall, n) => (2, stall as i32, n),
            FairOrder::Archer => (3, -1, 0),
            FairOrder::Shot(birds) => (3, birds.into(), 0),
            FairOrder::Bout(contest, with) => (4, contest as i32, with.into()),
        };
        let stall: Option<Stall> = match order {
            FairOrder::Trade(k, _) => self.world.stalls().get(k).copied(),
            _ => None,
        };
        let done = self.world.fair_act(kind, a, b);
        if done < 0 {
            return fair_words(order, done).into();
        }
        self.record(json!({"op":"fair","kind":kind,"idx":a,"x":b}));
        self.revision += 1;
        match (order, stall) {
            (FairOrder::Bid(lot, price), _) => format!("You bid {price} gold for {}.", self.lot_of(lot)),
            (FairOrder::Trade(..), Some(stall)) if stall.wants => format!("You sold {done} {}.", good(stall.res)),
            (FairOrder::Trade(..), Some(stall)) => format!("You bought {done} {}.", good(stall.res)),
            (FairOrder::Archer | FairOrder::Shot(_), _) => self.shot_words(),
            (FairOrder::Bout(contest, _), _) => self.bout_words(contest),
            _ => String::new(),
        }
    }

    /// How the village's shooter did.
    pub(crate) fn shot_words(&self) -> String {
        let (birds, best) = (self.world.fair().shot.unwrap_or(0), self.world.best_shot());
        match birds.cmp(&best) {
            std::cmp::Ordering::Greater => format!("{birds} birds against {best}: you are king of the popinjay, and win {} gold.", PRIZES[C_SHOOT]),
            std::cmp::Ordering::Equal => format!("{birds} birds each: you share the prize, {} gold.", PRIZES[C_SHOOT] / 2),
            std::cmp::Ordering::Less => format!("{birds} birds against {best}: the prize goes to somebody else."),
        }
    }

    /// How the last bout of a contest went, and the whole of it once it is over.
    pub(crate) fn bout_words(&self, contest: usize) -> String {
        let k = contest.clamp(C_WRESTLE, C_JOUST) - 1;
        let bouts = self.world.fair().bouts[k];
        let [own, theirs] = [bouts.last.0, bouts.last.1].map(|which| MOVES[k][usize::from(which.min(2))].to_lowercase());
        let went = match (bouts.last.0 + 3 - bouts.last.1) % 3 {
            0 => format!("Both chose {own}: nobody wins this one."),
            2 => format!("Your {own} beats his {theirs}."),
            _ => format!("His {theirs} beats your {own}."),
        };
        match (bouts.ours >= fair::BOUTS, bouts.theirs >= fair::BOUTS) {
            (true, _) => format!("{went} You win {} gold.", PRIZES[contest.min(C_JOUST)]),
            (_, true) => format!("{went} You have lost."),
            _ => went,
        }
    }

    /// Takes what happened at the fair out of the village's events, and tells it.
    pub(super) fn hear_of_the_fair(&mut self, events: &mut Vec<i32>) {
        if !events.chunks_exact(4).any(|event| event[0] == EV_FAIR) {
            return;
        }
        let mut others = Vec::with_capacity(events.len());
        for event in events.chunks_exact(4) {
            if event[0] != EV_FAIR {
                others.extend_from_slice(event);
            } else if let Some((text, tone)) = self.tidings_of_the_fair(event[1], event[2]) {
                self.report(text, tone);
            }
        }
        *events = others;
    }

    fn tidings_of_the_fair(&self, what: i32, b: i32) -> Option<(String, Tone)> {
        use Tone::{Bad, Good, Info};
        let town = town_name(b.clamp(0, 9) as u8);
        let lot = usize::try_from(b).unwrap_or(0).min(LOTS - 1);
        let bid = self.world.fair().bids[lot];
        Some(match what {
            fair::FA_SOON => (format!("Tomorrow the Great Fair opens in {town}: an auction, stalls and contests (Realm, Fair)."), Info),
            fair::FA_OPEN => (format!("The Great Fair in {town} is open for {} days. No army sets out while it lasts.", fair::FAIR_DAYS), Good),
            fair::FA_OVER => {
                let next = self.world.fair_next();
                (format!("The Great Fair in {town} is over. The next one is in {}, on day {}.", town_name(next.town), next.from / DAY + 1), Info)
            }
            fair::FA_OUTBID => (format!("{} bids {} gold for {}. You have your gold back.", self.bidder(bid.who), bid.price, self.lot_of(lot)), Info),
            fair::FA_WON => (format!("Sold: {} is yours for {} gold.", self.lot_of(lot), bid.price), Good),
            fair::FA_LOST => (format!("Sold: {} goes to {} for {} gold.", self.lot_of(lot), self.bidder(bid.who), bid.price), Bad),
            fair::FA_TOLL => (format!("The Great Fair stands on your land: its toll brings {b} gold."), Good),
            _ => return None,
        })
    }

    /// The next fair, so many ticks after it opened, with a bid and a bout (for pictures).
    pub(crate) fn show_fair(&mut self, ticks: u32) {
        self.world.cheat(3, 0, 0);
        self.world.cheat(2, 3, 2);
        self.world.fair_set(0);
        for _ in 0..ticks {
            self.world.step();
        }
        self.world.take_events();
        let price = self.world.bid_least();
        let lot = self.world.lot_now().map_or(0, |lot| lot.i as i32);
        self.world.fair_act(1, lot, price);
        self.world.fair_act(4, 1, i32::from((self.world.favourite(C_WRESTLE) + 2) % 3));
        self.revision += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_about_the_fair_is_told_in_dutch_too() {
        let mut session = Session::new(game_core::World::new(1337, 0, 0), None);
        let mut said: Vec<String> = vec![session.fair_order(FairOrder::Archer)];
        for turn in 0..6 {
            session.show_fair(12);
            for what in 1..=7 {
                for b in 0..5 {
                    said.extend(session.tidings_of_the_fair(what, b).map(|(text, _)| text));
                }
            }
            for lot in 0..LOTS {
                said.push(session.fair_order(FairOrder::Bid(lot, session.world.bid_least())));
                said.push(session.fair_order(FairOrder::Trade(lot, 5)));
            }
            said.push(session.fair_order(if turn % 2 == 0 { FairOrder::Archer } else { FairOrder::Shot(turn) }));
            said.push(session.fair_order(FairOrder::Shot(5)));
            for contest in [C_WRESTLE, C_JOUST] {
                for which in [turn % 3, 0, 1, 2, 1, 0, 2] {
                    said.push(session.fair_order(FairOrder::Bout(contest, which)));
                }
            }
            session.let_pass(4 * DAY as u32);
        }
        for order in [FairOrder::Bid(0, 5), FairOrder::Trade(0, 1), FairOrder::Archer, FairOrder::Bout(1, 0)] {
            said.extend((-9..0).map(|no| fair_words(order, no).to_string()));
        }
        said.extend((-5..=0).chain([ME]).map(|who| format!("Highest bid: {} gold, by {}.", 50, session.bidder(who))));
        said.sort();
        said.dedup();
        let unknown: Vec<_> = said.iter().filter(|text| !text.is_empty() && !crate::dutch::understands(text)).collect();
        assert!(unknown.is_empty(), "{unknown:#?}");
        assert!(said.iter().any(|text| text.contains("beats his")) && said.iter().any(|text| text.contains("You have lost")), "{said:#?}");
    }

    #[test]
    fn what_is_bought_comes_home_and_is_told() {
        let mut session = Session::new(game_core::World::new(1337, 0, 0), None);
        session.show_fair(12);
        session.notes.clear();
        let gold = session.world.stocks()[8];
        for _ in 0..fair::LOT_TIME {
            if session.world.bid_refusal(session.world.bid_least()) == 0 && session.world.lot_now().is_some_and(|lot| lot.i == 0) {
                session.fair_order(FairOrder::Bid(0, session.world.bid_least()));
            }
            session.let_pass(1);
        }
        let told: Vec<_> = session.notes.iter().map(|note| note.0.clone()).collect();
        assert!(told.iter().any(|text| text.starts_with("Sold: ") && text.contains("is yours")), "{told:?}");
        assert!(session.world.stocks()[8] < gold);
        assert_eq!(session.fair_order(FairOrder::Bout(C_SHOOT, 0)), "That cannot be done now.");
    }
}
