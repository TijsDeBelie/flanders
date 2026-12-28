//! The Great Fair on its page of the Realm: where it is and until when, what is under the hammer, the stalls, and the
//! contests. Between two fairs it tells where the next one is, and what is wanted there.

use game_core::{
    DAY, World,
    fair::{self, BOUTS, C_JOUST, C_SHOOT, C_WRESTLE, FEES, LOTS, LOT_TIME, ME, PRIZES, TRADE, WARES},
};

use super::{
    Action,
    page::{Block, Look},
};
use crate::session::{
    Session,
    fair::{FairOrder, MOVES, lot_words, town_name},
    voyages::good,
};

/// Ticks in an hour of the village.
const HOUR: u64 = DAY / 24;

fn order(order: FairOrder) -> Option<Action> {
    Some(Action::Fair(order))
}

fn hours(ticks: u64) -> String {
    let n = ticks.div_ceil(HOUR);
    match n {
        1 => "1 hour".into(),
        2..48 => format!("{n} hours"),
        _ => format!("{} days", n / 24),
    }
}

/// Coins x 100 as people say it.
fn coins(x100: i32) -> String {
    let tenths = (x100 + 5) / 10;
    if tenths % 10 == 0 { format!("{}", tenths / 10) } else { format!("{}.{}", tenths / 10, tenths % 10) }
}

fn list(goods: &[(u8, i32)]) -> String {
    goods.iter().map(|&(res, _)| good(res)).collect::<Vec<_>>().join(", ")
}

/// What stays in the hall from earlier fairs.
fn treasures(world: &World) -> Option<Block> {
    let kept = [(fair::T_RELIC, fair::L_RELIC), (fair::T_TAPESTRY, fair::L_TAPESTRY), (fair::T_LION, fair::L_LION)];
    let own: Vec<_> = kept.iter().filter(|(bit, _)| world.fair().has(*bit)).map(|&(_, kind)| lot_words(kind)).collect();
    (!own.is_empty()).then(|| Block::Card("Your treasures", own.into_iter().map(|(name, _, what)| Block::Point(name.into(), what.into())).collect()))
}

fn auction(session: &Session) -> Block {
    let world = session.world();
    let fair = world.fair();
    let lots = fair::fair_lots(world.map_seed(), fair.no);
    let mut out = Vec::new();
    if let Some(lot) = world.lot_now() {
        let (name, _, what) = lot_words(lot.kind);
        let (bid, least) = (fair.bids[lot.i], world.bid_least());
        out.push(Block::Point(name.into(), what.into()));
        out.push(Block::Text(match bid.who {
            0 => "Nobody has bid yet.".into(),
            who => format!("Highest bid: {} gold, by {}.", bid.price, session.bidder(who)),
        }));
        let left = world.hammer_falls().unwrap_or(lot.until).saturating_sub(world.tick());
        let whole = if bid.who == ME { fair::HAMMER } else { LOT_TIME };
        out.push(Block::Progress { part: 1.0 - left as f32 / whole as f32, left: "The hammer falls".into(), right: format!("in {}", hours(left)) });
        let step = ((least / 12).max(5) + 4) / 5 * 5;
        match world.bid_refusal(least) {
            -4 => out.push(Block::Muted("Yours, if nobody goes higher.".into())),
            -7 => out.push(Block::Muted("You have one already.".into())),
            -6 => out.push(Block::Warning(format!("You need {least} gold to bid."))),
            no => out.push(Block::Buttons(
                [least, least + 2 * step, least + 5 * step]
                    .iter()
                    .enumerate()
                    .map(|(k, &price)| (format!("Bid {price}"), order(FairOrder::Bid(lot.i, price)).filter(|_| no == 0 && world.bid_refusal(price) == 0), if k == 0 { Look::Chosen } else { Look::Plain }))
                    .collect(),
            )),
        }
    } else {
        out.push(Block::Text("The next lot comes soon.".into()));
    }
    let now = world.lot_now().map(|lot| lot.i);
    for i in (0..LOTS).filter(|&i| Some(i) != now) {
        let name = lot_words(lots[i]).0;
        let bid = fair.bids[i];
        let what = match (fair.sold[i], bid.who) {
            (true, 0) => "nobody wanted it".into(),
            (true, who) => format!("sold to {} for {} gold", session.bidder(who), bid.price),
            _ => "comes later".into(),
        };
        out.push(Block::Point(name.into(), what));
    }
    Block::Card("The auction", out)
}

fn stalls(world: &World) -> Block {
    let mut out = Vec::new();
    let stock = |res: u8| world.stocks().get(usize::from(res)).copied().unwrap_or(0);
    for (k, stall) in world.stalls().into_iter().enumerate() {
        let (verb, most) = if stall.wants {
            ("Sell", stock(stall.res).min(stall.left))
        } else {
            ("Buy", stall.left.min(world.storage() - stock(stall.res)).min(stock(game_core::voyages::GD) * 100 / stall.x100.max(1)))
        };
        let most = most.max(0);
        let some = (most / 4).clamp(1, 25);
        let left = if stall.wants { format!("{} gold each, {} more", coins(stall.x100), stall.left) } else { format!("{} gold each, {} left", coins(stall.x100), stall.left) };
        out.push(Block::Point(format!("{} {}", if stall.wants { "Buys" } else { "Sells" }, good(stall.res)), left));
        out.push(Block::Buttons(vec![
            (format!("{verb} {some}"), order(FairOrder::Trade(k, some)).filter(|_| most > 0), Look::Plain),
            (format!("{verb} {most}"), order(FairOrder::Trade(k, most)).filter(|_| most > some), Look::Plain),
        ]));
    }
    Block::Card("The stalls", out)
}

fn popinjay(session: &Session) -> Block {
    let world = session.world();
    let best = world.best_shot();
    let mut out = vec![Block::Muted(format!("Shoot the wooden birds off a high mast. The best of the others has {best} of {}. Prize: {} gold.", fair::ARROWS, PRIZES[C_SHOOT]))];
    if world.fair().shot.is_some() {
        out.push(Block::Text(session.shot_words()));
    } else {
        out.push(Block::Buttons(vec![
            ("Shoot yourself".into(), Some(Action::Popinjay), Look::Chosen),
            ("Send an archer".into(), order(FairOrder::Archer), Look::Plain),
        ]));
    }
    Block::Card("The popinjay", out)
}

fn contest(session: &Session, contest: usize) -> Block {
    let world = session.world();
    let k = contest - 1;
    let bouts = world.fair().bouts[k];
    let names = MOVES[k];
    let title = if contest == C_WRESTLE { "Wrestling" } else { "The joust" };
    let mut out = vec![Block::Muted(match contest {
        C_WRESTLE => format!("Grip beats trip, trip beats lift, lift beats grip. Two wins take the prize: {} gold.", PRIZES[contest]),
        _ => format!("Aim at the helm beats the shield, the shield beats leaning aside, and that beats the helm. Two wins take the prize: {} gold.", PRIZES[contest]),
    })];
    if bouts.fought > 0 {
        out.push(Block::Stats(vec![(bouts.ours.to_string(), "Yours"), (bouts.theirs.to_string(), "His"), (BOUTS.to_string(), "To win")]));
        out.push(Block::Text(session.bout_words(contest)));
    }
    match world.bout_refusal(contest) {
        -3 => {}
        -5 => out.push(Block::Warning("You need a knight at home for this.".into())),
        -6 => out.push(Block::Warning(format!("You need {} gold to enter.", FEES[contest]))),
        _ => {
            out.push(Block::Text(format!("They say he likes this best: {}.", names[usize::from(world.favourite(contest))].to_lowercase())));
            if bouts.fought == 0 {
                out.push(Block::Muted(format!("It costs {} gold to enter.", FEES[contest])));
            }
            out.push(Block::Buttons((0..3u8).map(|which| (names[usize::from(which)].into(), order(FairOrder::Bout(contest, which)), Look::Plain)).collect()));
        }
    }
    Block::Card(title, out)
}

pub(super) fn page(session: &Session) -> Vec<Block> {
    let world = session.world();
    let next = world.fair_next();
    let town = usize::from(next.town);
    let visit = Block::Buttons(vec![("Go to the fairground".into(), Some(Action::VisitFair), Look::Plain)]);
    let mut out = Vec::new();
    if world.fair_now().is_some() {
        out.push(Block::Card("The Great Fair", vec![
            Block::Text(format!("The fair is in {} and closes in {}.", town_name(next.town), hours(next.until - world.tick()))),
            Block::Muted("No army sets out while it lasts: not yours, not theirs.".into()),
            visit,
        ]));
        out.push(auction(session));
        out.push(stalls(world));
        out.extend([popinjay(session), contest(session, C_WRESTLE), contest(session, C_JOUST)]);
    } else {
        let wait = next.from - world.tick();
        let mut about = vec![
            Block::Progress { part: 1.0 - (wait as f32 / (game_core::SEASON_DAYS * DAY) as f32).min(1.0), left: format!("The next fair: {}", town_name(next.town)), right: format!("day {}", next.from / DAY + 1) },
            Block::Point("Pays well for".into(), list(&TRADE[town])),
            Block::Point("Sells cheaply".into(), list(&WARES[town])),
        ];
        if world.fair_shire(next.town).is_some_and(|j| world.holds_shire(j)) {
            about.push(Block::Text(format!("It stands on your land: the toll brings you {} gold a day.", fair::FAIR_TOLL)));
        }
        about.push(visit);
        out.push(Block::Card("The Great Fair", about));
        let lots = fair::fair_lots(world.map_seed(), next.no);
        out.push(Block::Card("Under the hammer there", lots.iter().map(|&kind| lot_words(kind)).map(|(name, _, what)| Block::Point(name.into(), what.into())).collect()));
    }
    out.extend(treasures(world));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::construction::page::{texts, words};

    #[test]
    fn the_page_tells_of_the_next_fair_and_then_offers_all_of_it() {
        let mut session = Session::new(World::new(1337, 0, 0), None);
        let text = words(&page(&session));
        for part in ["The next fair: ", "day 16", "Pays well for: ", "# Under the hammer there", "[Go to the fairground]"] {
            assert!(text.contains(part), "{part}: {text}");
        }
        session.show_fair(12);
        let text = words(&page(&session));
        for part in ["closes in", "# The auction", "by you.", "comes later", "# The stalls", "Buys ", "[Shoot yourself]", "[Send an archer]", "Your ", "[Lean aside]", "They say he likes this best"] {
            assert!(text.contains(part), "{part}: {text}");
        }
    }

    #[test]
    fn all_of_it_can_be_read_in_dutch() {
        let mut session = Session::new(World::new(1337, 0, 0), None);
        let mut said = texts(&page(&session));
        for turn in 0..6u8 {
            session.show_fair(12);
            for step in 0..24u8 {
                said.extend(texts(&page(&session)));
                let world = session.world();
                if let Some(lot) = world.lot_now() {
                    let price = world.bid_least();
                    session.fair_order(FairOrder::Bid(lot.i, price));
                }
                match step {
                    2 => drop(session.fair_order(FairOrder::Archer)),
                    3..8 => drop(session.fair_order(FairOrder::Bout(C_WRESTLE, (turn + step) % 3))),
                    8..14 => drop(session.fair_order(FairOrder::Bout(C_JOUST, (turn + step) % 3))),
                    14 if turn == 2 => drop(session.test_cheat(0, 8, -1_000_000)),
                    _ => {}
                }
                session.let_pass(21);
            }
            session.let_pass(3 * DAY as u32);
        }
        said.sort();
        said.dedup();
        let unknown: Vec<_> = said.iter().filter(|text| !crate::dutch::understands(text)).collect();
        assert!(unknown.is_empty(), "{unknown:#?}");
        for part in ["sold to", "You need", "Your treasures"] {
            assert!(said.iter().any(|text| text.contains(part)), "{part}: {said:#?}");
        }
    }
}
