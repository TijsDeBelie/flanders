//! What the player does at the Great Harbour (game-core's voyages.rs): buys ships at the yard, sends them over sea,
//! has them repaired, and trades with the foreign ship at the quay. What becomes of them is told here too.

use game_core::{
    DAY, EV_SEA,
    voyages::{self, FISHING, HUNT, Landed, Plan, Visitor},
};
use serde_json::json;

use super::Session;
use crate::{campaign::RESOURCE_NAMES, news::Tone};

/// An order to do with the harbour. Ships go by their place in the list.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum HarbourOrder {
    Buy(u8),
    Sail(usize, Plan),
    Repair(usize),
    Sell(usize),
    /// So much from the foreign ship at the quay (her number), or to her.
    Take(u64, i32),
    Give(u64, i32),
}

pub(crate) const HULL_NAMES: [&str; voyages::N_HULLS] = ["herring buss", "cog", "caravel", "galley", "carrack"];
pub(crate) const PORT_NAMES: [&str; voyages::N_PORTS] = ["Caen", "London", "Bergen", "Lübeck", "Lisbon", "Venice"];
pub(crate) const RANK_NAMES: [&str; voyages::RANKS.len()] = ["Guest", "Merchant", "Shipowner", "Alderman"];

/// What ships were called.
const SHIP_NAMES: [&str; 20] = [
    "Maria", "Sint Joris", "Grâce Dieu", "Christoffel", "Katharina", "Holigost", "Sint Niklaas", "Zwaan", "Margriet", "Godsgenade", "Valk", "Barbara", "Sint Andries", "Trinity", "Bonte Koe",
    "Jacoba", "Pelikaan", "Sint Michiel", "Adelaar", "Goede Hoop",
];

pub(crate) fn good(res: u8) -> &'static str {
    RESOURCE_NAMES.get(usize::from(res)).copied().unwrap_or("goods")
}

pub(crate) fn port_name(port: u8) -> &'static str {
    match port {
        FISHING => "the herring grounds",
        HUNT => "the pirates' coast",
        _ => PORT_NAMES.get(usize::from(port)).copied().unwrap_or("overseas"),
    }
}

fn goods(cost: &[(u8, i32)]) -> String {
    let each = cost.iter().filter(|c| c.1 > 0).map(|&(res, n)| format!("{n} {}", good(res)));
    each.collect::<Vec<_>>().join(", ")
}

/// What a ship of this kind costs, or why the yard does not build one now.
pub(crate) fn yard_words(world: &game_core::World, kind: u8) -> (String, bool) {
    let hull = voyages::HULLS[usize::from(kind).min(voyages::N_HULLS - 1)];
    match world.ship_refusal(kind) {
        -2 => ("Build a market first.".into(), false),
        // (that there are ships enough is said once, above the list)
        -5 => (format!("The guild builds them from the rank of {} on.", RANK_NAMES[hull.rank].to_lowercase()), false),
        no => (goods(hull.cost), no == 0),
    }
}

/// Why a ship cannot make this voyage.
pub(crate) fn quote_words(no: i32) -> &'static str {
    match no {
        -4 => "She is at sea.",
        -5 => "Your rank in the guild is too low for this port.",
        -6 => "You have not enough gold for this.",
        -7 => "You have none of these goods in store.",
        -8 => "She is not the ship for that.",
        -9 => "Take something along, or bring something back.",
        _ => "She cannot sail there.",
    }
}

impl Session {
    pub(crate) fn ship_name(&self, name: u16) -> &'static str {
        // (each village begins somewhere else in the list)
        let first = (self.world.map_seed() ^ self.world.origin_x().unsigned_abs() as u64 ^ u64::from(self.world.origin_y().unsigned_abs()) << 3) % SHIP_NAMES.len() as u64;
        SHIP_NAMES[(first as usize + usize::from(name)) % SHIP_NAMES.len()]
    }

    /// What it costs to repair a ship, and whether there is enough of it.
    pub(crate) fn refit_words(&self, ship: usize) -> (String, bool) {
        let cost = self.world.refit_cost(ship);
        let stock = self.world.stocks();
        (goods(&cost), cost.iter().all(|&(res, n)| stock.get(usize::from(res)).is_some_and(|&has| has >= n)))
    }

    /// Carries out an order to do with the harbour, and says what came of it.
    pub(crate) fn harbour_order(&mut self, order: HarbourOrder) -> String {
        if self.is_replay() || !self.is_village() {
            return String::new();
        }
        let ship = |i: usize| self.world.sea().ships.get(i).map(|ship| self.ship_name(ship.name)).unwrap_or("ship");
        let (kind, a, b, said) = match order {
            HarbourOrder::Buy(hull) => {
                match (self.world.ship_refusal(hull), yard_words(&self.world, hull)) {
                    (0, _) => {}
                    (-3, _) => return "Your rank allows no more ships.".into(),
                    (-6, _) => return "You have not enough for this.".into(),
                    (_, (why, _)) => return why,
                }
                (1, hull.into(), 0, format!("The {} is yours: a {}.", self.ship_name(self.world.sea().built), HULL_NAMES[usize::from(hull)]))
            }
            HarbourOrder::Sail(i, plan) => {
                if let Err(no) = self.world.quote(i, plan) {
                    return quote_words(no).into();
                }
                (2, i as i32, plan.pack(), format!("The {} sets sail for {}.", ship(i), port_name(plan.port)))
            }
            HarbourOrder::Repair(i) => (3, i as i32, 0, format!("The {} is as good as new.", ship(i))),
            HarbourOrder::Sell(i) => (4, i as i32, 0, format!("You sold the {}.", ship(i))),
            HarbourOrder::Take(no, n) => (5, no as i32, n, String::new()),
            HarbourOrder::Give(no, n) => (6, no as i32, n, String::new()),
        };
        let visitor = self.world.visitor();
        let done = self.world.sea_act(kind, a, b);
        if done < 0 {
            return match (order, done) {
                (HarbourOrder::Take(..), -7) => "Your stores are full.",
                (HarbourOrder::Give(..), -7) => "You have none of it in store.",
                (HarbourOrder::Take(..) | HarbourOrder::Give(..), -2) => "She has sailed.",
                (_, -6) => "You have not enough for this.",
                _ => "That cannot be done now.",
            }
            .into();
        }
        self.record(json!({"op":"sea","kind":kind,"idx":a,"x":b}));
        self.revision += 1;
        match (order, visitor) {
            (HarbourOrder::Take(..), Some(from)) => format!("You bought {done} {}.", good(from.sells)),
            (HarbourOrder::Give(..), Some(to)) => format!("You sold {done} {}.", good(to.buys)),
            _ => said,
        }
    }

    /// Takes what happened at sea out of the village's events, and tells it.
    pub(super) fn hear_of_ships(&mut self, events: &mut Vec<i32>) {
        if !events.chunks_exact(4).any(|event| event[0] == EV_SEA) {
            return;
        }
        let mut others = Vec::with_capacity(events.len());
        for event in events.chunks_exact(4) {
            if event[0] != EV_SEA {
                others.extend_from_slice(event);
            } else if let Some((text, tone)) = self.tidings_of_the_sea(event[1], event[2]) {
                self.report(text, tone);
            }
        }
        *events = others;
    }

    fn tidings_of_the_sea(&self, what: i32, b: i32) -> Option<(String, Tone)> {
        Some(match what {
            voyages::SE_BEGUN => ("The guild of the Great Harbour will trade with you now: buy a ship on its page (Realm tab).".into(), Tone::Good),
            voyages::SE_HOME => {
                let landed = self.world.sea().log.iter().find(|landed| landed.no as i32 == b)?;
                (self.landed_words(landed), if landed.trouble == voyages::T_NONE { Tone::Good } else { Tone::Bad })
            }
            voyages::SE_RANK => {
                let rank = usize::try_from(b).ok()?.min(RANK_NAMES.len() - 1);
                (format!("The guild gives you the rank of {}: more ships, more ports and better prices.", RANK_NAMES[rank].to_lowercase()), Tone::Good)
            }
            voyages::SE_VISIT => (format!("A ship from {} lies at the Great Harbour for {} days.", port_name(b as u8), voyages::VISIT_DAYS), Tone::Info),
            _ => return None,
        })
    }

    /// How a voyage ended, in one line.
    pub(crate) fn landed_words(&self, landed: &Landed) -> String {
        let (name, port) = (self.ship_name(landed.name), port_name(landed.port));
        let brought = match (landed.coins, landed.goods) {
            (0, 0) => "nothing".into(),
            (coins, 0) => format!("{coins} gold"),
            (0, n) => format!("{n} {}", good(landed.res)),
            (coins, n) => format!("{n} {} and {coins} gold", good(landed.res)),
        };
        let paid = landed.paid;
        match (landed.trouble, landed.port) {
            (voyages::T_SUNK, _) if paid > 0 => format!("The {name} went down on her way from {port}. The guild pays you {paid} gold."),
            (voyages::T_SUNK, _) => format!("The {name} went down on her way from {port}."),
            (voyages::T_NONE, HUNT) => format!("The {name} beat the pirates and took {brought} from them."),
            (_, HUNT) => format!("The pirates beat off the {name}. She needs repairs."),
            (voyages::T_STORM, _) if paid > 0 => format!("The {name} came through a storm with {brought}. The guild pays you {paid} gold for the rest."),
            (voyages::T_STORM, _) => format!("The {name} came through a storm with {brought}. Worth {} gold went overboard.", landed.lost),
            (voyages::T_PIRATES, _) if paid > 0 => format!("Pirates robbed the {name}. She brings {brought}, and the guild pays you {paid} gold."),
            (voyages::T_PIRATES, _) => format!("Pirates robbed the {name}. She brings {brought}."),
            _ => format!("The {name} is home from {port} with {brought}."),
        }
    }

    /// Each ship at sea: which she is, where she goes, how far she is on her round, and the days left.
    pub(crate) fn ships_at_sea(&self) -> Vec<(usize, u8, f32, u64)> {
        let now = self.world.tick();
        let ships = self.world.sea().ships.iter().enumerate();
        let at_sea = ships.filter_map(|(i, ship)| {
            let voyage = ship.voyage?;
            let part = now.saturating_sub(voyage.from) as f32 / (voyage.until - voyage.from).max(1) as f32;
            Some((i, voyage.port, part.min(1.0), voyage.until.saturating_sub(now).div_ceil(DAY)))
        });
        at_sea.collect()
    }

    /// The foreign ship at the quay, with what is left to buy from her and to sell to her.
    pub(crate) fn foreign_ship(&self) -> Option<(Visitor, [i32; 2])> {
        self.world.visitor().map(|visitor| (visitor, self.world.visitor_left()))
    }

    /// A village that trades over sea (for pictures).
    pub(crate) fn show_sea_trade(&mut self) {
        self.world.sea_set(40);
        for hull in [voyages::S_COG, voyages::S_CARAVEL, voyages::S_BUSS] {
            self.world.cheat(3, 0, 0);
            self.world.sea_act(1, hull.into(), 0);
        }
        self.world.cheat(3, 0, 0);
        let plan = Plan { port: 3, out: voyages::BR, back: voyages::GD, quarters: 4, insured: true };
        self.world.sea_act(2, 1, plan.pack());
        self.revision += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_end_of_a_voyage_is_told_in_dutch_too() {
        let session = Session::new(game_core::World::new(1337, 0, 0), None);
        for trouble in [voyages::T_NONE, voyages::T_STORM, voyages::T_PIRATES, voyages::T_SUNK] {
            for port in [1, 5, FISHING, HUNT] {
                for (coins, goods, paid) in [(0, 0, 0), (300, 0, 0), (0, 40, 12), (120, 40, 60)] {
                    let landed = Landed { no: 1, kind: 1, name: 3, port, coins, res: voyages::IO, goods, trouble, lost: 80, paid, tick: 0 };
                    let text = session.landed_words(&landed);
                    assert!(crate::dutch::understands(&text), "{text}");
                }
            }
        }
        for (what, b) in [(voyages::SE_BEGUN, 0), (voyages::SE_RANK, 1), (voyages::SE_RANK, 3), (voyages::SE_VISIT, 3)] {
            let (text, _) = session.tidings_of_the_sea(what, b).unwrap();
            assert!(crate::dutch::understands(&text), "{text}");
        }
    }

    #[test]
    fn a_ship_is_bought_sent_out_and_tells_how_it_went() {
        let mut session = Session::new(game_core::World::new(1337, 0, 0), None);
        assert_eq!(session.harbour_order(HarbourOrder::Buy(1)), "Build a market first.");
        session.show_sea_trade();
        assert_eq!(session.world.sea().ships.len(), 3);
        assert_eq!(session.harbour_order(HarbourOrder::Buy(0)), "Your rank allows no more ships.");
        let plan = Plan { port: 1, out: voyages::BR, back: voyages::IO, quarters: 4, insured: false };
        let name = session.ship_name(0);
        assert_eq!(session.harbour_order(HarbourOrder::Sail(0, plan)), format!("The {name} sets sail for London."));
        assert_eq!(session.harbour_order(HarbourOrder::Sail(0, plan)), "She is at sea.");
        assert_eq!(session.ships_at_sea().len(), 2);
        session.notes.clear();
        session.let_pass(2 * DAY as u32 + 30);
        let told: Vec<_> = session.notes.iter().map(|note| note.0.clone()).collect();
        assert!(told.iter().any(|text| text.contains(name)), "{told:?}");
        assert!(session.ships_at_sea().is_empty());
        let fishing = Plan { port: FISHING, ..plan };
        assert_eq!(session.harbour_order(HarbourOrder::Sail(0, fishing)), "She is not the ship for that.");
        assert!(session.harbour_order(HarbourOrder::Sell(0)).starts_with("You sold the "));
    }
}
