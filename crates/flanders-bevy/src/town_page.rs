//! The town on its page of the Realm: the belfry and what it gives, what a guild asks, how the guilds feel, the freedoms
//! in the chest, and the way to a free city. What a freedom does is in the notes beside the pointer.

use game_core::cloth::{self, A_FREEDOM, F_AIR, F_ALDERMEN, F_ARMS, F_STAPLE, F_TOLL, FREE_FREEDOMS, FREE_GOODWILL, FREE_PEOPLE, LETTER, LETTER_OPINION, N_FREEDOMS, N_GUILDS, SLOTS};

use super::{
    Action,
    page::{Block, Look},
};
use crate::session::{
    Session,
    town::{FREEDOMS, GUILDS, TownOrder, ask_words, town_words},
};

const GOLD: usize = 8;

/// What the next stage of the belfry brings.
const NEXT: [&str; 3] = [
    "Next: the tower. Its watchman sees raiders sooner, and the chest holds 2 freedoms.",
    "Next: the bell. It calls the guilds to arms and people to a fire, and all work goes 5% faster.",
    "Next: the golden dragon. Everybody is prouder, and the chest holds all 5 freedoms.",
];

/// What a freedom gives and what it costs.
fn terms(freedom: u8) -> (&'static str, &'static str) {
    match freedom {
        F_ALDERMEN => ("Less crime", "10% less tax: the judges keep the fines"),
        F_TOLL => ("Cloth sells for a third more", "the Crown asks a quarter more tribute"),
        F_STAPLE => ("Wool from abroad every day", "foreign ports pay you 10% less"),
        F_ARMS => ("Half as many guildsmen again", "a strike costs twice as much, and soldiers cannot end it"),
        F_AIR => ("Happier people, and more of them come", "farms make 10% less"),
        _ => ("", ""),
    }
}

fn order(order: TownOrder) -> Option<Action> {
    Some(Action::Town(order))
}

fn days(n: u64) -> String {
    format!("{n} day{}", if n == 1 { "" } else { "s" })
}

fn belfry(session: &Session, stage: u8) -> Vec<Block> {
    let world = session.world();
    let held = world.town().freedoms.count_ones();
    let mood = world.town_mood();
    let mut out = vec![Block::Stats(vec![
        (format!("{held} / {}", SLOTS[usize::from(stage.min(3))]), "Freedoms in the chest"),
        (world.guildsmen().to_string(), "Guildsmen when the bell calls"),
        (if mood < 0 { format!("−{}", -mood) } else { format!("+{mood}") }, "Happiness"),
    ])];
    if world.town().free {
        out.push(Block::Text("Your village is a free city. The Crown asks nothing of you.".into()));
    }
    match NEXT.get(usize::from(stage)) {
        Some(next) => out.push(Block::Muted((*next).into())),
        None if world.town().stolen => out.push(Block::Muted("The dragon on your belfry comes from another town. They want it back.".into())),
        None => {}
    }
    out
}

fn asked(session: &Session) -> Option<Block> {
    let world = session.world();
    let ask = world.town().ask?;
    let no = world.give_refusal();
    let guild = GUILDS[usize::from(ask.guild)];
    let left = ask.until.saturating_sub(world.tick()).div_ceil(game_core::DAY);
    let mut out = vec![Block::Point(guild.into(), format!("{}, within {}", ask_words(ask), days(left)))];
    if no != 0 {
        out.push(Block::Muted(town_words(TownOrder::Give, no).into()));
    }
    let give = if ask.kind == A_FREEDOM { "Grant it" } else { "Give it" };
    out.push(Block::Buttons(vec![(give.into(), order(TownOrder::Give).filter(|_| no == 0), Look::Plain), ("Say no".into(), order(TownOrder::Refuse), Look::Stern)]));
    Some(Block::Card("What a guild asks", out))
}

fn feeling(will: i32) -> &'static str {
    match will {
        ..cloth::STRIKE_AT => "Furious",
        cloth::STRIKE_AT..cloth::LOYAL => "Grumbling",
        cloth::LOYAL..cloth::WILLING => "Content",
        _ => "Eager",
    }
}

fn guilds(session: &Session) -> Block {
    let world = session.world();
    let heading = world.goodwill_heading();
    let mut out = Vec::new();
    for guild in 0..N_GUILDS as u8 {
        let will = world.town().goodwill[usize::from(guild)];
        let strike = world.on_strike(guild);
        let right = if strike { "On strike".to_string() } else { format!("{}, {will}", feeling(will)) };
        out.push(Block::Progress { part: will as f32 / 100.0, left: GUILDS[usize::from(guild)].into(), right });
        if strike {
            let price = world.strike_price();
            let may = world.stocks()[GOLD] >= price;
            let no = world.break_refusal(guild);
            out.push(Block::Buttons(vec![
                (format!("Pay {price} gold"), order(TownOrder::Pay(guild)).filter(|_| may), Look::Plain),
                ("Send soldiers".into(), order(TownOrder::Break(guild)).filter(|_| no == 0), Look::Stern),
            ]));
            if no != 0 {
                out.push(Block::Muted(town_words(TownOrder::Break(guild), no).into()));
            }
        }
    }
    out.push(Block::Muted(format!("Their goodwill moves to {heading}. Freedoms and low taxes please them; long hours and lean rations do not.")));
    Block::Card("The guilds", out)
}

fn freedoms(session: &Session) -> Block {
    let world = session.world();
    let town = world.town();
    let room = world.free_slots() > 0;
    let mut out = Vec::new();
    if !room && town.freedoms.count_ones() < N_FREEDOMS as u32 {
        out.push(Block::Muted(town_words(TownOrder::Grant(0), -3).into()));
    }
    for freedom in 0..N_FREEDOMS as u8 {
        let (gives, costs) = terms(freedom);
        let what = format!("{gives}, but {costs}");
        let name = FREEDOMS[usize::from(freedom)];
        out.push(if town.has(freedom) {
            Block::offer(name, what, "Tear up", order(TownOrder::Revoke(freedom)).filter(|_| !town.free), Look::Stern)
        } else {
            Block::offer(name, what, "Grant", order(TownOrder::Grant(freedom)).filter(|_| room), Look::Plain)
        });
    }
    Block::Card("Freedoms", out)
}

/// The belfries of the land, the highest first.
fn race(session: &Session) -> Option<Block> {
    let world = session.world();
    let mut all: Vec<_> = session.rivals().iter().filter(|rival| !rival.is_ruin()).map(|rival| (rival.name, rival.world.belfry(), rival.world.town().free)).collect();
    if all.is_empty() {
        return None;
    }
    all.push(("You", world.belfry(), world.town().free));
    all.sort_by_key(|(_, stage, free)| std::cmp::Reverse((*free, *stage)));
    let points = all.into_iter().filter_map(|(name, stage, free)| {
        let what = if free { "Free city" } else { crate::village_report::tier_name(game_core::CLOTH_HALL, stage?) };
        Some(Block::Point(name.into(), what.into()))
    });
    Some(Block::Card("Belfries of the land", points.collect()))
}

fn trade(session: &Session) -> Block {
    let keeps = session.world().town().keeps;
    Block::Card("Your cloth", vec![
        Block::Choice(vec![("The hall sells it".into(), Action::Town(TownOrder::Keep(false)), !keeps), ("Keep it for the ships".into(), Action::Town(TownOrder::Keep(true)), keeps)]),
    ])
}

fn free_city(session: &Session) -> Option<Block> {
    let world = session.world();
    if world.town().free {
        return None;
    }
    if world.town().rising {
        return Some(Block::Card("A free city", vec![Block::Warning("The Crown's army is on its way. Beat it, and your town is free.".into())]));
    }
    let names = ["The golden dragon on the belfry".to_string(), format!("{FREE_FREEDOMS} freedoms"), format!("Every guild at {FREE_GOODWILL} or more"), format!("{FREE_PEOPLE} people")];
    let wants = world.free_wants();
    let mut out: Vec<_> = names.into_iter().zip(wants).map(|(name, wanted)| Block::Point(name, if wanted { "not yet" } else { "done" }.into())).collect();
    if !wants.contains(&true) {
        let (letter, declare) = (world.letter_refusal(), world.free_refusal());
        let why = |by: TownOrder, no: i32, good: String| if no == 0 { good } else { town_words(by, no).into() };
        let [(_, gold), (_, cloth)] = LETTER;
        let price = format!("{gold} gold and {cloth} cloth. The Crown must like you ({LETTER_OPINION} or more)");
        out.push(Block::offer("Buy the king's letter", if letter == -6 || letter == -8 { price } else { why(TownOrder::Letter, letter, price.clone()) }, "Buy", order(TownOrder::Letter).filter(|_| letter == 0), Look::Plain));
        out.push(Block::offer("Ring the bell and call yourself free", why(TownOrder::Declare, declare, "The Crown sends a large army".into()), "Ring", order(TownOrder::Declare).filter(|_| declare == 0), Look::Stern));
    }
    Some(Block::Card("A free city", out))
}

/// Everything about the town; before there is a cloth hall only how it begins.
pub(super) fn page(session: &Session) -> Vec<Block> {
    let world = session.world();
    let Some(stage) = world.belfry().filter(|_| world.town().begun) else {
        let begin = match world.belfry() {
            Some(_) => "Your cloth hall opens tomorrow. Then the guilds are founded.",
            None => "It begins with wool. Pastures give it, weavers make cloth of it, and a cloth hall sells the cloth.",
        };
        return vec![Block::Card("A cloth town", vec![Block::Text(begin.into())])];
    };
    let mut out = belfry(session, stage);
    out.extend(asked(session));
    out.push(guilds(session));
    out.push(freedoms(session));
    out.push(trade(session));
    out.extend(free_city(session));
    out.extend(race(session));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::construction::page::{texts, words};

    #[test]
    fn the_page_tells_how_it_begins_and_then_what_the_town_wants() {
        let mut session = Session::new(game_core::World::new(1337, 0, 0), None);
        assert!(words(&page(&session)).contains("It begins with wool"));
        session.show_town();
        let text = words(&page(&session));
        for part in ["1 / 1 Freedoms in the chest", "Weavers: 30 wool, within 4 days", "[Give it]", "Smiths / Content, 58", "No tolls (Cloth sells for a third more, but the Crown asks a quarter more tribute) [Tear up]", "[Grant, not now]", "> The hall sells it", "80 people: not yet"] {
            assert!(text.contains(part), "{part}: {text}");
        }
    }

    #[test]
    fn all_of_it_can_be_read_in_dutch() {
        let mut session = Session::new(game_core::World::new(1337, 0, 0), None);
        let mut said = texts(&page(&session));
        session.show_town();
        for kind in 0..3 {
            for will in [5, 30, 58, 90] {
                session.set_town(will, 0b10, Some(kind));
                said.extend(texts(&page(&session)));
            }
        }
        session.set_town(5, 0, None);
        session.let_pass(game_core::DAY as u32 + 1);
        said.extend(texts(&page(&session)));
        said.extend(NEXT.map(String::from));
        said.sort();
        said.dedup();
        let unknown: Vec<_> = said.iter().filter(|text| !crate::dutch::understands(text)).collect();
        assert!(unknown.is_empty(), "{unknown:#?}");
    }
}
