//! Thieves on their page of the Realm: how much crime there is and where it comes from, who sits in the prison and what
//! becomes of them, and the guild, which can be paid, hired against a neighbour, or raided in its den. What things mean
//! is in the notes beside the pointer.

use game_core::crime::{self, J_FIRE, J_STEAL, JOBS, N_JOBS, N_VERDICTS, V_HANG};

use super::{
    Action,
    page::{Block, Look},
};
use crate::session::{
    Session,
    crime::{ThiefOrder, deed_words, guild_words, raid_words},
};

/// What each part of `World::crime_causes` is called.
const CAUSES: [&str; 9] = ["Many people", "Unhappy people", "Hunger and hard rule", "People without work", "Gold in the chest", "Courthouse", "Soldiers and watchtowers", "Prison with guards", "The guild keeps its word"];

const VERDICTS: [&str; N_VERDICTS] = ["Let go", "Fine", "Pillory", "Put to work", "Hang"];

fn days(n: u64) -> String {
    format!("{n} day{}", if n == 1 { "" } else { "s" })
}

fn order(order: ThiefOrder) -> Option<Action> {
    Some(Action::Thieves(order))
}

fn crime_of(world: &game_core::World) -> Vec<Block> {
    let crime = world.crime();
    let heading = world.crime_heading();
    let way = match heading - crime.level {
        0 => "It stays as it is.".into(),
        1.. => format!("It is rising to {heading}."),
        _ => format!("It is falling to {heading}."),
    };
    let gloom = -world.crime_gloom();
    let mut out = vec![
        Block::Stats(vec![
            (crime.level.to_string(), "Crime (of 100)"),
            (format!("{}%", world.theft_chance()), "Theft, each day"),
            (format!("{}%", world.catch_chance()), "Thief is caught"),
            (format!("−{gloom}"), "Happiness"),
        ]),
        Block::Progress { part: crime.level as f32 / 100.0, left: "Crime".into(), right: way },
    ];
    let causes = world.crime_causes();
    let points = CAUSES.iter().zip(causes).filter(|(_, by)| *by != 0).map(|(name, by)| Block::Point((*name).into(), if by > 0 { format!("+{by}") } else { format!("−{}", -by) }));
    out.push(Block::Card("Where it comes from", points.collect()));
    out
}

fn prison(session: &Session) -> Block {
    let world = session.world();
    let cells = world.cells();
    let mut out = Vec::new();
    if cells == 0 {
        out.push(Block::Text("You have no prison. With guards in it more thieves are caught, and crime falls.".into()));
    } else {
        let all = session.prisoners();
        if !world.prison_staffed() {
            out.push(Block::Warning("Nobody guards your prison: it needs workers.".into()));
        }
        out.push(Block::Muted(format!("{} of {cells} places are taken.", all.len())));
        for (prisoner, name, left) in all {
            let what = if prisoner.works { format!("at work, {} left", days(left)) } else { format!("{}, {} left", deed_words(prisoner.deed), days(left)) };
            out.push(Block::Point(name.into(), what));
            if !prisoner.works {
                let verdicts = VERDICTS.iter().enumerate().map(|(verdict, label)| {
                    let look = if verdict == usize::from(V_HANG) { Look::Stern } else { Look::Plain };
                    ((*label).to_string(), order(ThiefOrder::Judge(prisoner.no, verdict as u8)), look)
                });
                out.push(Block::Buttons(verdicts.collect()));
            }
        }
    }
    Block::Card("Your prison", out)
}

/// What a hired thief does, and what it costs or why he cannot be had.
fn job(world: &game_core::World, job: u8) -> (&'static str, String, bool) {
    let (name, what) = match job {
        J_STEAL => ("Rob them", format!("You get {}% of what is stolen", crime::SHARE)),
        J_FIRE => ("Set a fire", "One of their buildings burns".into()),
        _ => ("Poison the well", "People fall ill".into()),
    };
    let price = JOBS[usize::from(job)].price;
    match world.hire_refusal(job) {
        0 => (name, format!("{what}. {price} gold"), true),
        -4 => (name, format!("{what}. Again in {}", days(world.hire_wait(job))), false),
        -6 => (name, format!("{what}. {price} gold"), false),
        no => (name, guild_words(no).into(), false),
    }
}

fn hire(session: &Session, chosen: i32) -> Block {
    let world = session.world();
    let rivals: Vec<_> = session.rivals().iter().enumerate().filter(|(_, rival)| !rival.is_ruin()).collect();
    let mut out = Vec::new();
    if let Some((index, rival)) = rivals.iter().find(|(_, rival)| rival.tag == chosen).or(rivals.first()) {
        out.push(Block::Buttons(rivals.iter().map(|(_, of)| (of.name.to_string(), Some(Action::AimWrath(of.tag)), if of.tag == rival.tag { Look::Chosen } else { Look::Plain })).collect()));
        match session.rob_refusal(*index) {
            Some(why) => out.push(Block::Muted(why)),
            None => out.extend((0..N_JOBS as u8).map(|kind| {
                let (name, what, may) = job(world, kind);
                Block::offer(name, what, "Hire", order(ThiefOrder::Hire(kind, rival.tag)).filter(|_| may), Look::Stern)
            })),
        }
    } else {
        out.push(Block::Muted("There is nobody to send a thief to.".into()));
    }
    Block::Card("Hire a thief", out)
}

fn guild(session: &Session) -> Block {
    let world = session.world();
    let (pay, raid) = (world.pay_refusal(), world.raid_refusal());
    let shield = match pay {
        0 | -6 => format!("They leave you alone for {}. {} gold", days(crime::SHIELD_DAYS), world.guild_price()),
        -7 => format!("They leave you alone for {} more", days(world.crime().paid_until.saturating_sub(world.tick()).div_ceil(game_core::DAY))),
        no => guild_words(no).into(),
    };
    let soldiers = match raid {
        0 => format!("{}% chance with your soldiers at home", world.raid_chance()),
        -4 => format!("Again in {}", days(world.raid_wait())),
        no => raid_words(no).into(),
    };
    Block::Card("The guild of thieves", vec![
        Block::offer("Pay them", shield, "Pay", order(ThiefOrder::Pay).filter(|_| pay == 0), Look::Plain),
        Block::offer("Raid their den", soldiers, "Raid", order(ThiefOrder::Raid).filter(|_| raid == 0), Look::Stern),
    ])
}

/// Everything about thieves; before the first come only when that will be.
pub(super) fn page(session: &Session, chosen: i32) -> Vec<Block> {
    let world = session.world();
    let visit = session.thieves_den().map(|_| Block::Buttons(vec![("Go to the den".into(), Some(Action::VisitDen), Look::Plain)]));
    if !world.crime().begun {
        let begin = Block::Text(format!("Nobody steals from you yet. That changes from day {} on, once you have {} people.", crime::FROM_DAY + 1, crime::FROM_PEOPLE));
        return vec![Block::Card("Thieves", std::iter::once(begin).chain(visit).collect())];
    }
    let mut out = crime_of(world);
    out.push(prison(session));
    out.push(guild(session));
    out.push(hire(session, chosen));
    out.extend(visit);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::construction::page::{texts, words};

    #[test]
    fn the_page_tells_when_it_begins_and_then_who_sits_in_prison() {
        let mut session = Session::new(game_core::World::new(1337, 0, 0), None);
        assert!(words(&page(&session, 0)).contains("Nobody steals from you yet"));
        session.show_crime();
        let text = words(&page(&session, 0));
        for part in ["34 Crime (of 100)", "# Your prison", "3 of 3 places are taken.", "[Hang]", "Pay them", "Raid their den", "It takes 15 soldiers at home.", "nobody to send a thief to"] {
            assert!(text.contains(part), "{part}: {text}");
        }
    }

    #[test]
    fn all_of_it_can_be_read_in_dutch() {
        let mut session = Session::new(game_core::World::new(1337, 0, 0), None);
        let mut said = texts(&page(&session, 0));
        session.show_crime();
        for day in 0..12 {
            said.extend(texts(&page(&session, 0)));
            let first = session.prisoners().first().map(|(prisoner, ..)| prisoner.no);
            if let Some(no) = first.filter(|_| day % 3 == 1) {
                session.thief_order(ThiefOrder::Judge(no, crime::V_WORK));
            }
            if day == 2 {
                session.thief_order(ThiefOrder::Pay);
            }
            session.let_pass(game_core::DAY as u32);
        }
        said.extend(CAUSES.iter().chain(&VERDICTS).map(|text| text.to_string()));
        said.extend((0..N_JOBS as u8).flat_map(|kind| {
            let (name, what, _) = job(session.world(), kind);
            [name.to_string(), what]
        }));
        said.sort();
        said.dedup();
        let unknown: Vec<_> = said.iter().filter(|text| !crate::dutch::understands(text)).collect();
        assert!(unknown.is_empty(), "{unknown:#?}");
    }
}
