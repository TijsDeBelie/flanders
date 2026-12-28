//! The captains of the free companies on their page of the Realm: whom each of them serves and for how much, what they are
//! good for, and what it takes to hire them or to keep them.

use game_core::{
    DAY, World,
    mercenaries::{ANSWER, CAPTAINS, ME, MOST, NOBODY, OPEN_DAY, Post},
};

use super::{
    Action,
    page::{Block, Look},
};
use crate::session::{
    Session,
    mercenaries::{CaptainOrder, captain_name, captain_words, no_captain_words},
};

/// One soldier of a kind, and more of them.
const SOLDIERS: [[&str; 2]; 6] = [["spearman", "spearmen"], ["archer", "archers"], ["swordsman", "swordsmen"], ["knight", "knights"], ["catapult", "catapults"], ["ram", "rams"]];

fn order(order: CaptainOrder) -> Option<Action> {
    Some(Action::Captain(order))
}

fn company(men: [u32; 6]) -> String {
    men.iter().zip(SOLDIERS).filter(|(n, _)| **n > 0).map(|(n, name)| format!("{n} {}", name[usize::from(*n != 1)])).collect::<Vec<_>>().join(", ")
}

/// How long an offer still waits for an answer.
fn hours(world: &World, post: Post) -> String {
    match (post.at + ANSWER).saturating_sub(world.tick()).div_ceil(DAY / 24) {
        0 | 1 => "1 hour".into(),
        n => format!("{n} hours"),
    }
}

/// The least that is enough, and two offers that are harder to beat.
fn offers(world: &World, k: usize) -> Vec<(String, Option<Action>, Look)> {
    let least = world.captain_least(k);
    [least, least + (least / 5).max(3), least + (least / 2).max(6)]
        .iter()
        .enumerate()
        .map(|(n, &wage)| {
            let may = world.captain_refusal(k, wage) == 0;
            (format!("{wage} a day"), order(CaptainOrder::Offer(k, wage)).filter(|_| may), if n == 0 { Look::Chosen } else { Look::Plain })
        })
        .collect()
}

fn captain(session: &Session, k: usize) -> Block {
    let world = session.world();
    let post = world.mercs().posts[k];
    let (who, what) = captain_words(k);
    let ours = post.lord == ME;
    let men = if ours { world.mercs().deals[k].men } else { world.company_of(k).map(|n| if n == 0 { 0 } else { (n * u32::from(post.strong) / 100).max(1) }) };
    let mut out = vec![Block::Arms(k, who.into(), company(men)), Block::Muted(what.into())];
    match post.lord {
        ME => out.push(Block::Text(format!("In your service, for {} gold a day.", post.wage))),
        NOBODY => out.push(Block::Text(format!("In the fortress. Asks {} gold a day.", world.captain_least(k)))),
        lord => out.push(Block::Text(format!("Serves {}, for {} gold a day.", session.name_of_tag(lord), post.wage))),
    }
    let wanted = post.bidder != NOBODY && post.bidder != ME;
    if post.bidder == ME {
        out.push(Block::Text(format!("You offer {} gold a day. The answer comes in {}.", post.bid, hours(world, post))));
    } else if wanted && ours {
        out.push(Block::Warning(format!("{} offers {} gold a day. Go higher within {}, or lose the company.", session.name_of_tag(post.bidder), post.bid, hours(world, post))));
    } else if wanted {
        out.push(Block::Text(format!("{} offers {} gold a day.", session.name_of_tag(post.bidder), post.bid)));
    }
    if world.mercs().deals[k].owed > 0 {
        out.push(Block::Warning("Not paid this morning. Without gold tomorrow the soldiers plunder your village.".into()));
    }
    let least = world.captain_least(k);
    match world.captain_refusal(k, least) {
        // (nothing to answer; or it is said already)
        -3 | -4 | -5 => {}
        -6 => out.push(Block::Muted(format!("You need {} gold: enough for three days.", least * 3))),
        0 => out.push(Block::Buttons(offers(world, k))),
        no => out.push(Block::Muted(no_captain_words(no))),
    }
    if ours || post.bidder == ME {
        let label = if ours { "Send away" } else { "Take back the offer" };
        out.push(Block::Buttons(vec![(label.into(), order(CaptainOrder::LetGo(k)).filter(|_| !(ours && world.battle_active())), Look::Stern)]));
    }
    Block::Card(captain_name(k), out)
}

pub(super) fn page(session: &Session) -> Vec<Block> {
    let world = session.world();
    let visit = session.fortress().map(|_| Block::Buttons(vec![("Go to the fortress".into(), Some(Action::VisitFort), Look::Plain)]));
    if !world.captains_open() {
        let begin = Block::Text(format!("The captains look for work from day {} on.", OPEN_DAY + 1));
        return vec![Block::Card("The free companies", std::iter::once(begin).chain(visit).collect())];
    }
    let posts = world.mercs().posts;
    let ours = posts.iter().filter(|post| post.lord == ME).count();
    let soldiers: u32 = world.hired_men().iter().sum();
    let wanted = posts.iter().filter(|post| post.lord != ME && post.bidder == ME).count();
    let mut out = vec![Block::Stats(vec![
        (format!("{ours} / {MOST}"), "Captains"),
        (soldiers.to_string(), "Their soldiers"),
        (world.captains_pay().to_string(), "Gold a day"),
        (world.captains_mood().to_string(), "Happiness"),
    ])];
    if ours + wanted >= MOST {
        out.push(Block::Muted(no_captain_words(-5)));
    }
    // first those who serve here, and whom somebody wants
    let mut order: Vec<usize> = (0..CAPTAINS).collect();
    order.sort_by_key(|&k| (posts[k].lord != ME, posts[k].bidder != ME));
    out.extend(order.into_iter().map(|k| captain(session, k)));
    out.extend(visit);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::construction::page::{texts, words};

    #[test]
    fn the_page_shows_who_can_be_hired_and_for_how_much() {
        let mut session = Session::new(World::new(1337, 0, 0), None);
        assert!(words(&page(&session)).contains("The captains look for work from day 9 on."));
        session.show_captains();
        let text = words(&page(&session));
        for part in ["2 / 2 Captains", "# Jan the Boar", "In your service, for 15 gold a day.", "[Send away]", "In the fortress. Asks 18 gold a day.", "Two captains are enough for one village."] {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert_eq!(company([0, 1, 2, 0, 0, 1]), "1 archer, 2 swordsmen, 1 ram");
    }

    #[test]
    fn all_of_it_can_be_read_in_dutch() {
        let mut session = Session::new(World::new(1337, 0, 0), None);
        let mut said = texts(&page(&session));
        session.show_captains();
        said.extend(texts(&page(&session)));
        for k in 0..CAPTAINS {
            session.captain_order(CaptainOrder::LetGo(k));
            said.extend(texts(&page(&session)));
        }
        let gold = session.world().stocks()[8];
        session.test_cheat(0, 8, -gold);
        said.extend(texts(&page(&session)));
        said.extend((0..64).map(|which| company(std::array::from_fn(|kind| 1 + (which >> kind & 1)))));
        said.extend([
            "Serves Lord Baldric, for 14 gold a day.",
            "You offer 16 gold a day. The answer comes in 12 hours.",
            "You offer 16 gold a day. The answer comes in 1 hour.",
            "Lord Baldric offers 16 gold a day. Go higher within 12 hours, or lose the company.",
            "Lord Baldric offers 16 gold a day.",
            "Not paid this morning. Without gold tomorrow the soldiers plunder your village.",
            "Take back the offer",
        ].map(str::to_string));
        said.sort();
        said.dedup();
        let unknown: Vec<_> = said.iter().filter(|text| !crate::dutch::understands(text)).collect();
        assert!(unknown.is_empty(), "{unknown:#?}");
    }
}
