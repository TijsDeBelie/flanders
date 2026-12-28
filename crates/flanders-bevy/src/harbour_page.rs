//! The Great Harbour on its page of the Realm: the rank in its guild, the foreign ship at the quay, the village's own
//! ships, the voyage that one of them could make, and the yard. What things mean is in the notes beside the pointer.

use game_core::{
    World,
    voyages::{FISHING, GD, HULLS, HUNT, N_HULLS, PORTS, Plan, RANKS, S_BUSS, S_GALLEY},
};

use super::{
    Action,
    page::{Block, Look},
};
use crate::session::{
    Session,
    voyages::{HULL_NAMES, HarbourOrder, PORT_NAMES, RANK_NAMES, good, port_name, quote_words, yard_words},
};

/// What is chosen for the next voyage. What is not possible any more is put right by `Chart::settled`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Chart {
    pub ship: usize,
    pub plan: Plan,
}

impl Default for Chart {
    fn default() -> Self {
        Self { ship: 0, plan: Plan { port: 1, out: 255, back: GD, quarters: 4, insured: false } }
    }
}

/// One choice on the chart.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Pick {
    Ship(usize),
    Port(u8),
    Out(u8),
    Back(u8),
    Quarters(u8),
    Insure,
}

impl Chart {
    pub(super) fn pick(&mut self, world: &World, pick: Pick) {
        // (the page showed what was settled, so that is what changes)
        *self = self.settled(world);
        match pick {
            Pick::Ship(ship) => self.ship = ship,
            Pick::Port(port) => self.plan = Plan { port, out: 255, back: GD, ..self.plan },
            Pick::Out(res) => self.plan.out = res,
            Pick::Back(res) => self.plan.back = res,
            Pick::Quarters(n) => self.plan.quarters = n,
            Pick::Insure => self.plan.insured = !self.plan.insured,
        }
    }

    /// The chosen voyage, or the nearest to it that a ship at home could make.
    fn settled(mut self, world: &World) -> Self {
        let sea = world.sea();
        let at_home = |i: usize| sea.ships.get(i).is_some_and(|ship| ship.voyage.is_none());
        if !at_home(self.ship) {
            self.ship = (0..sea.ships.len()).find(|&i| at_home(i)).unwrap_or(0);
        }
        let Some(ship) = sea.ships.get(self.ship) else { return self };
        let plan = &mut self.plan;
        let may = match plan.port {
            FISHING => ship.kind == S_BUSS,
            HUNT => ship.kind == S_GALLEY,
            port => PORTS.get(usize::from(port)).is_some_and(|port| port.rank <= sea.rank()),
        };
        if !may {
            *plan = Plan { port: 1, out: 255, back: GD, ..*plan };
        }
        if let Some(port) = PORTS.get(usize::from(plan.port)) {
            if plan.out != GD && !port.wants.iter().any(|(res, _)| *res == plan.out) {
                // what there is most of
                let stock = world.stocks();
                plan.out = port.wants.iter().map(|(res, _)| *res).max_by_key(|&res| stock.get(usize::from(res)).copied().unwrap_or(0)).unwrap_or(GD);
            }
            if plan.back != GD && !port.sells.iter().any(|(res, _)| *res == plan.back) {
                plan.back = GD;
            }
        }
        self
    }
}

fn days(n: u64) -> String {
    format!("{n} day{}", if n == 1 { "" } else { "s" })
}

/// Coins x 100 as people say it.
fn coins(x100: i32) -> String {
    let tenths = (x100 + 5) / 10;
    if tenths % 10 == 0 { format!("{}", tenths / 10) } else { format!("{}.{}", tenths / 10, tenths % 10) }
}

fn capital(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

fn order(order: HarbourOrder) -> Option<Action> {
    Some(Action::Harbour(order))
}

/// What a kind of ship is good for.
fn use_of(kind: usize) -> &'static str {
    ["Fishes for herring", "Carries much for little", "Fast, and hard to catch", "Fears no pirates, and hunts them", "The largest there is"][kind.min(N_HULLS - 1)]
}

fn foreign_ship(session: &Session) -> Option<Block> {
    let (ship, [buy, sell]) = session.foreign_ship()?;
    let world = session.world();
    let left = ship.until.saturating_sub(world.tick()).div_ceil(game_core::DAY);
    let stock = world.stocks();
    let gold = stock.get(usize::from(GD)).copied().unwrap_or(0);
    let has = stock.get(usize::from(ship.buys)).copied().unwrap_or(0).min(sell);
    let can = buy.min(gold * 100 / ship.sell_x100.max(1)).min(world.storage() - stock.get(usize::from(ship.sells)).copied().unwrap_or(0)).max(0);
    let buttons = |word: &str, most: i32, make: fn(u64, i32) -> HarbourOrder| {
        let some = (most / 4).clamp(1, 25);
        Block::Buttons(vec![
            (format!("{word} {some}"), order(make(ship.no, some)).filter(|_| most > 0), Look::Plain),
            (format!("{word} {most}"), order(make(ship.no, most)).filter(|_| most > some), Look::Plain),
        ])
    };
    Some(Block::Card("A foreign ship", vec![
        Block::Text(format!("A {} from {} lies at the quay for {} more.", HULL_NAMES[usize::from(ship.kind)], port_name(ship.port), days(left))),
        Block::Point(format!("Sells {}", good(ship.sells)), format!("{} gold each, {buy} left", coins(ship.sell_x100))),
        buttons("Buy", can, HarbourOrder::Take),
        Block::Point(format!("Buys {}", good(ship.buys)), format!("{} gold each, {sell} more", coins(ship.buy_x100))),
        buttons("Sell", has, HarbourOrder::Give),
    ]))
}

fn fleet(session: &Session, chart: Chart) -> Block {
    let world = session.world();
    let sea = world.sea();
    let mut out = Vec::new();
    let mut away = session.ships_at_sea().into_iter();
    for (i, ship) in sea.ships.iter().enumerate() {
        let name = format!("{} ({})", session.ship_name(ship.name), HULL_NAMES[usize::from(ship.kind)]);
        if ship.voyage.is_some() {
            let Some((_, port, part, left)) = away.next() else { continue };
            out.push(Block::Progress { part, left: format!("{name}: {}", port_name(port)), right: days(left) });
            continue;
        }
        let chosen = i == chart.ship;
        let (cost, may) = session.refit_words(i);
        let mut buttons = vec![(if chosen { "Chosen".into() } else { "Choose".to_string() }, Some(Action::Chart(Pick::Ship(i))), if chosen { Look::Chosen } else { Look::Plain })];
        if ship.hull < 100 {
            buttons.push((format!("Repair: {cost}"), order(HarbourOrder::Repair(i)).filter(|_| may), Look::Plain));
        }
        buttons.push(("Go aboard".into(), Some(Action::Board(ship.name)), Look::Plain));
        buttons.push((format!("Sell for {} gold", world.ship_worth(i)), order(HarbourOrder::Sell(i)), Look::Stern));
        out.push(Block::Point(name, format!("in the harbour, hull {}%", ship.hull)));
        out.push(Block::Buttons(buttons));
    }
    if sea.ships.is_empty() {
        out.push(Block::Muted("You have no ship yet. The yard below builds them.".into()));
    }
    Block::Card("Your ships", out)
}

fn voyage(session: &Session, chart: Chart) -> Option<Block> {
    let world = session.world();
    let sea = world.sea();
    let ship = sea.ships.get(chart.ship).filter(|ship| ship.voyage.is_none())?;
    let plan = chart.plan;
    let choice = |label: String, pick: Pick, on: bool| (label, Action::Chart(pick), on);
    let mut ports: Vec<_> = PORTS
        .iter()
        .enumerate()
        .filter(|(_, port)| port.rank <= sea.rank())
        .map(|(k, _)| choice(PORT_NAMES[k].into(), Pick::Port(k as u8), usize::from(plan.port) == k))
        .collect();
    match ship.kind {
        S_BUSS => ports.push(choice("Fish for herring".into(), Pick::Port(FISHING), plan.port == FISHING)),
        S_GALLEY => ports.push(choice("Hunt pirates".into(), Pick::Port(HUNT), plan.port == HUNT)),
        _ => {}
    }
    let mut out = vec![Block::Text(format!("Where does the {} go?", session.ship_name(ship.name))), Block::Choice(ports)];
    if let Some(port) = PORTS.get(usize::from(plan.port)) {
        let priced = |res: u8, wants: bool| format!("{} {}", crate::dutch::say(&capital(good(res))), coins(world.port_price(plan.port, res, wants).unwrap_or(0)));
        let mut takes: Vec<_> = port.wants.iter().map(|&(res, _)| choice(priced(res, true), Pick::Out(res), plan.out == res)).collect();
        takes.push(choice("Nothing".into(), Pick::Out(GD), plan.out == GD));
        out.push(Block::Muted("Takes along, for so much gold each:".into()));
        out.push(Block::Choice(takes));
        if plan.out != GD {
            let hold = HULLS[usize::from(ship.kind)].hold;
            out.push(Block::Choice((1..=4).map(|n| choice(format!("{}", hold * i32::from(n) / 4), Pick::Quarters(n), plan.quarters == n)).collect()));
        }
        let mut brings = vec![choice("Gold".into(), Pick::Back(GD), plan.back == GD)];
        brings.extend(port.sells.iter().map(|&(res, _)| choice(priced(res, false), Pick::Back(res), plan.back == res)));
        out.push(Block::Muted("Brings back, for so much gold each:".into()));
        out.push(Block::Choice(brings));
        out.push(Block::Switch {
            name: "Insured".into(),
            what: format!("The guild pays what is lost, for {}% of the cargo", RANKS[sea.rank()].premium),
            on: plan.insured,
            action: Action::Chart(Pick::Insure),
        });
    }
    let quote = world.quote(chart.ship, plan);
    match quote {
        Ok(quote) => {
            let time = days(quote.ticks.div_ceil(game_core::DAY));
            let gives = match (plan.port, quote.back, quote.coins) {
                (HUNT, ..) => format!("Three in four times she wins: gold, standing, and half as many pirates for six days. {time}."),
                (FISHING, n, _) => format!("She brings {n} smoked fish in {time}."),
                (_, 0, gold) => format!("She brings {gold} gold in {time}."),
                (_, n, 0) => format!("She brings {n} {} in {time}.", good(plan.back)),
                (_, n, gold) => format!("She brings {n} {} and {gold} gold in {time}.", good(plan.back)),
            };
            out.push(Block::Text(gives));
            if quote.pay > 0 {
                out.push(Block::Muted(format!("You pay {} gold before she sails.", quote.pay)));
            }
            if plan.port != HUNT {
                let danger = format!("Danger: storm {}%, pirates {}%.", quote.storm, quote.pirates);
                out.push(if ship.hull < 45 { Block::Warning(format!("{danger} Her hull is weak: a storm may sink her.")) } else { Block::Muted(danger) });
            }
        }
        Err(no) => out.push(Block::Warning(quote_words(no).into())),
    }
    out.push(Block::Buttons(vec![("Set sail".into(), order(HarbourOrder::Sail(chart.ship, plan)).filter(|_| quote.is_ok()), Look::Plain)]));
    Some(Block::Card("A voyage", out))
}

fn guild(world: &World) -> Vec<Block> {
    let sea = world.sea();
    let rank = sea.rank();
    let mut out = vec![Block::Stats(vec![
        (RANK_NAMES[rank].into(), "Rank in the guild"),
        (format!("{} / {}", sea.ships.len(), RANKS[rank].ships), "Ships"),
        (sea.sailed.to_string(), "Voyages"),
    ])];
    if let Some(next) = RANKS.get(rank + 1) {
        let from = RANKS[rank].from;
        out.push(Block::Progress {
            part: (sea.standing - from) as f32 / (next.from - from) as f32,
            left: format!("Standing {}", sea.standing),
            right: format!("{} at {}", RANK_NAMES[rank + 1], next.from),
        });
        let ports = PORTS.iter().enumerate().filter(|(_, port)| port.rank == rank + 1).map(|(k, _)| PORT_NAMES[k]).collect::<Vec<_>>().join(", ");
        out.push(Block::Muted(format!("Every voyage raises it. Next: {} ships, better prices, and {ports}.", next.ships)));
    }
    if sea.purse > 0 {
        out.push(Block::Muted(format!("The guild keeps {} gold for you until your stores have room.", sea.purse)));
    }
    out
}

/// Everything about the harbour; without a market only how to begin.
pub(super) fn page(session: &Session, chart: Chart) -> Vec<Block> {
    let world = session.world();
    let visit = session.harbour_city().map(|_| Block::Buttons(vec![("Go to the Great Harbour".into(), Some(Action::VisitHarbour), Look::Plain)]));
    if !world.sea().begun {
        let begin = Block::Text("Build a market, and the guild of the Great Harbour trades with you. You can then buy ships and send them over sea.".into());
        return vec![Block::Card("The guild", std::iter::once(begin).chain(visit).collect())];
    }
    let chart = chart.settled(world);
    let mut out = guild(world);
    out.extend(visit);
    out.extend(foreign_ship(session));
    out.push(fleet(session, chart));
    out.extend(voyage(session, chart));
    let yard = (0..N_HULLS).map(|kind| {
        let (cost, may) = yard_words(world, kind as u8);
        Block::offer(capital(HULL_NAMES[kind]), format!("{}, holds {}. {cost}", use_of(kind), HULLS[kind].hold), "Buy", order(HarbourOrder::Buy(kind as u8)).filter(|_| may), Look::Plain)
    });
    let full = world.sea().ships.len() >= RANKS[world.sea().rank()].ships;
    let full = full.then(|| Block::Muted("Your rank allows no more ships.".into()));
    out.push(Block::Card("The yard", full.into_iter().chain(yard).collect()));
    if !world.sea().log.is_empty() {
        out.push(Block::Card("The last voyages", world.sea().log.iter().rev().take(4).map(|landed| Block::Muted(session.landed_words(landed))).collect()));
    }
    out
}

#[cfg(test)]
mod tests {
    use game_core::voyages::{GR, W};

    use super::*;
    use crate::construction::page::words;

    #[test]
    fn the_page_tells_how_to_begin_and_then_offers_a_voyage() {
        let mut session = Session::new(World::new(1337, 0, 0), None);
        assert!(words(&page(&session, Chart::default())).contains("Build a market"));
        session.show_sea_trade();
        let text = words(&page(&session, Chart::default()));
        for part in ["Shipowner Rank in the guild", "3 / 3 Ships", "# Your ships", "in the harbour, hull 100%", "# A voyage", "> London", "She brings", "[Set sail]", "# The yard", "Carrack (The largest there is, holds 300. The guild builds them from the rank of alderman on.) [Buy, not now]"] {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert!(!text.contains("Venice\n"), "too far for a shipowner: {text}");
        assert!(!text.contains("Fish for herring"), "a cog does not fish");
    }

    #[test]
    fn all_of_it_can_be_read_in_dutch() {
        let mut session = Session::new(World::new(1337, 0, 0), None);
        let mut said = crate::construction::page::texts(&page(&session, Chart::default()));
        session.show_sea_trade();
        let mut chart = Chart::default();
        let mut foreign = 0;
        for day in 0..14u8 {
            for pick in [Pick::Ship(usize::from(day % 3)), Pick::Port([0, 1, 2, 3, 4, FISHING][usize::from(day) % 6]), Pick::Quarters(day % 4 + 1)] {
                chart.pick(session.world(), pick);
            }
            if day % 3 == 0 {
                chart.pick(session.world(), Pick::Insure);
                if let Some(port) = PORTS.get(usize::from(chart.plan.port)) {
                    chart.pick(session.world(), Pick::Back(port.sells[0].0));
                }
            }
            foreign += usize::from(session.foreign_ship().is_some());
            said.extend(crate::construction::page::texts(&page(&session, chart)));
            let settled = chart.settled(session.world());
            said.push(session.harbour_order(HarbourOrder::Sail(settled.ship, settled.plan)));
            said.push(session.harbour_order(HarbourOrder::Repair(settled.ship)));
            if let Some((ship, _)) = session.foreign_ship() {
                said.push(session.harbour_order(HarbourOrder::Take(ship.no, 5)));
                said.push(session.harbour_order(HarbourOrder::Give(ship.no, 5)));
            }
            session.let_pass(game_core::DAY as u32);
        }
        assert!(foreign > 2, "{foreign}");
        said.extend((-9..0).map(|no| quote_words(no).to_string()));
        said.sort();
        said.dedup();
        let unknown: Vec<_> = said.iter().filter(|text| !crate::dutch::understands(text)).collect();
        assert!(unknown.is_empty(), "{unknown:#?}");
    }

    #[test]
    fn what_cannot_be_chosen_any_more_is_put_right() {
        let mut session = Session::new(World::new(1337, 0, 0), None);
        session.show_sea_trade();
        let mut chart = Chart::default();
        chart.pick(session.world(), Pick::Ship(2));
        chart.pick(session.world(), Pick::Port(FISHING));
        assert_eq!(chart.settled(session.world()), chart);
        // a cog cannot fish, and the caravel is at sea
        chart.pick(session.world(), Pick::Ship(0));
        let settled = chart.settled(session.world());
        assert_eq!((settled.ship, settled.plan.port), (0, 1));
        assert!(PORTS[1].wants.iter().any(|(res, _)| *res == settled.plan.out));
        chart.pick(session.world(), Pick::Ship(1));
        assert_eq!(chart.settled(session.world()).ship, 0);
        // another port wants other goods
        chart.pick(session.world(), Pick::Port(2));
        chart.pick(session.world(), Pick::Out(GR));
        chart.pick(session.world(), Pick::Back(W));
        assert_eq!((chart.settled(session.world()).plan.out, chart.settled(session.world()).plan.back), (GR, W));
        chart.pick(session.world(), Pick::Port(0));
        assert_eq!(chart.settled(session.world()).plan.back, GD);
    }
}
