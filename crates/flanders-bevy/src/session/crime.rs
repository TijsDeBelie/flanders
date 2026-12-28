//! What the player does about thieves (game-core's crime.rs): judges who sits in the prison, pays the guild or hires it
//! against a neighbour, and raids its den. What thieves do in the village is told here too.

use game_core::{
    DAY, EV_CRIME,
    crime::{self, D_ACCUSED, D_ARSON, D_ENVOY, D_POISON, J_FIRE, J_STEAL, Prisoner, V_FINE, V_FREE, V_HANG, V_PILLORY, V_WORK},
};
use serde_json::json;

use super::Session;
use crate::{campaign::RESOURCE_NAMES, news::Tone};

/// An order to do with thieves.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum ThiefOrder {
    /// A verdict (`crime::V_*`) on the prisoner with this number.
    Judge(u32, u8),
    /// Pay the guild to leave the village alone.
    Pay,
    /// A job (`crime::J_*`) against the neighbour with this tag.
    Hire(u8, i32),
    /// Soldiers go to the den.
    Raid,
}

/// What people call those who end in a prison.
const ROGUES: [&str; 24] = [
    "Kromme Hein", "Zwarte Griet", "Dove Jan", "Magere Lijs", "Rosse Pier", "Lange Wouter", "Manke Toon", "Schele Roel", "Stille Trui", "Vlugge Mark", "Dikke Baaf", "Kale Joost", "Snelle Neel",
    "Grijze Lammert", "Losse Geert", "Koude Klaas", "Zoete Jacomijn", "Blinde Wannes", "Natte Gillis", "Kwade Mie", "Halve Simon", "Bonte Hanne", "Schorre Adriaan", "Vossen Tiel",
];

/// What somebody is in prison for.
pub(crate) fn deed_words(deed: u8) -> &'static str {
    match deed {
        D_ARSON => "set fire to a house",
        D_POISON => "poisoned the well",
        D_ENVOY => "messenger of the guild",
        D_ACCUSED => "pointed out by the crowd",
        _ => "theft",
    }
}

fn good(res: i32) -> &'static str {
    usize::try_from(res).ok().and_then(|res| RESOURCE_NAMES.get(res)).copied().unwrap_or("goods")
}

/// Why the guild does not take the village's gold.
pub(crate) fn guild_words(no: i32) -> &'static str {
    match no {
        -2 => "The guild does not know your village yet.",
        -4 => "The guild wants to lie low first.",
        -5 => "The guild does no business with you for now.",
        -6 => "You have not enough gold.",
        -7 => "You have paid the guild already.",
        _ => "That cannot be done now.",
    }
}

/// Why no soldiers can go to the den.
pub(crate) fn raid_words(no: i32) -> &'static str {
    match no {
        -2 => "The guild does not know your village yet.",
        -3 => "Your soldiers are needed at home.",
        -4 => "The den is empty: the thieves are in hiding.",
        _ => "It takes 15 soldiers at home.",
    }
}

impl Session {
    pub(crate) fn rogue(&self, no: u32) -> &'static str {
        // (each village begins somewhere else in the list)
        let first = (self.world.map_seed() ^ u64::from(self.world.origin_x().unsigned_abs()) ^ u64::from(self.world.origin_y().unsigned_abs()) << 2) % ROGUES.len() as u64;
        ROGUES[(first as usize + no as usize * 7) % ROGUES.len()]
    }

    /// Carries out an order to do with thieves, and says what came of it.
    pub(crate) fn thief_order(&mut self, order: ThiefOrder) -> String {
        if self.is_replay() || !self.is_village() {
            return String::new();
        }
        let (kind, a, b) = match order {
            ThiefOrder::Judge(no, verdict) => (1, no as i32, verdict.into()),
            ThiefOrder::Pay => (2, 0, 0),
            ThiefOrder::Hire(job, tag) => (3, job.into(), tag),
            ThiefOrder::Raid => (4, 0, 0),
        };
        let price = self.world.guild_price();
        let target = match order {
            ThiefOrder::Hire(job, tag) => {
                let index = self.rivals().iter().position(|rival| rival.tag == tag);
                let Some((campaign, index)) = self.campaign.as_ref().zip(index) else {
                    return "Choose a neighbour first.".into();
                };
                if let Err(why) = campaign.may_rob(&self.world, index) {
                    return why;
                }
                match self.world.hire_refusal(job) {
                    0 => Some(index),
                    no => return guild_words(no).into(),
                }
            }
            _ => None,
        };
        let done = self.world.crime_act(kind, a, b);
        if done < 0 {
            return match order {
                ThiefOrder::Judge(..) if done == -7 => "This prisoner is at work already.",
                ThiefOrder::Judge(..) => "This prisoner is gone.",
                ThiefOrder::Pay | ThiefOrder::Hire(..) => guild_words(done),
                ThiefOrder::Raid => raid_words(done),
            }
            .into();
        }
        self.record(json!({"op":"crime","kind":kind,"idx":a,"x":b}));
        self.revision += 1;
        match order {
            ThiefOrder::Judge(no, verdict) => self.verdict_words(no, verdict),
            ThiefOrder::Pay => format!("You paid {price} gold. The guild leaves you alone for {} days.", crime::SHIELD_DAYS),
            ThiefOrder::Hire(job, _) => {
                let tick = self.world.tick();
                let notes = &mut self.notes;
                if let Some((campaign, index)) = self.campaign.as_mut().zip(target) {
                    campaign.rob(&mut self.world, index, job, &mut |text, tone| notes.push((text, tone, tick, false)));
                }
                "The guild has taken your gold and sends somebody out.".into()
            }
            // (how it went is told with the other news)
            ThiefOrder::Raid => "Your soldiers went to the den.".into(),
        }
    }

    fn verdict_words(&self, no: u32, verdict: u8) -> String {
        let name = self.rogue(no);
        match verdict {
            V_FREE => format!("{name} walks free."),
            V_FINE => format!("{name} pays {} gold and walks free.", crime::FINE),
            V_PILLORY => format!("{name} stands in the pillory for a day. The children throw cabbages."),
            V_WORK => format!("{name} works for the village for {} days.", crime::WORKED / DAY),
            V_HANG => format!("{name} is hanged on the square."),
            _ => String::new(),
        }
    }

    /// Takes what thieves did out of the village's events, and tells it.
    pub(super) fn hear_of_crime(&mut self, events: &mut Vec<i32>) {
        if !events.chunks_exact(4).any(|event| event[0] == EV_CRIME) {
            return;
        }
        let mut others = Vec::with_capacity(events.len());
        for event in events.chunks_exact(4) {
            if event[0] != EV_CRIME {
                others.extend_from_slice(event);
            } else if let Some((text, tone)) = self.tidings_of_crime(event[1], event[2]) {
                self.report(text, tone);
            }
        }
        *events = others;
    }

    /// What a player reads about thieves. (What they ordered themselves was said already.)
    fn tidings_of_crime(&self, what: i32, b: i32) -> Option<(String, Tone)> {
        use Tone::{Bad, Good, Info};
        let name = self.rogue(u32::try_from(b).unwrap_or(0));
        let who = match self.world.sent_by() {
            0 => "Somebody".to_string(),
            tag => self.name_of_tag(tag),
        };
        Some(match what {
            crime::CR_BEGUN => ("The first thieves are about. A prison with guards keeps them in check: see the page of the thieves (Realm tab).".into(), Bad),
            crime::CR_STOLEN => (format!("Thieves stole {} {} in the night.", b >> 5, good(b & 31)), Bad),
            crime::CR_CAUGHT => {
                let deed = self.world.crime().prisoners.iter().find(|prisoner| prisoner.no as i32 == b).map_or(0, |prisoner| prisoner.deed);
                match deed {
                    D_ENVOY => (format!("{name}, messenger of the guild, is in your prison. The guild will not forget it."), Info),
                    D_ACCUSED => (format!("{name} is in your prison until you have found out more."), Info),
                    _ => (format!("{name} was caught and waits in your prison for your verdict."), Good),
                }
            }
            crime::CR_FLOGGED => ("A thief was caught, but there is no prison with room. He got a beating and was sent away.".into(), Info),
            crime::CR_ESCAPED => (format!("{name} has escaped from your prison."), Bad),
            crime::CR_SERVED => (format!("{name} has done the time and walks free."), Info),
            crime::CR_FIRE => {
                let flat = self.world.buildings_flat();
                let row = usize::try_from(b).ok().and_then(|i| flat.chunks_exact(10).nth(i));
                let burnt = row.map_or("building", |row| crate::village_report::tier_name(row[0] as u8, row[1] as u8));
                (format!("Somebody set fire to your {}!", burnt.to_lowercase()), Bad)
            }
            crime::CR_POISON => (format!("Somebody poisoned the well: {b} people are ill."), Bad),
            crime::CR_FOILED => (match b as u8 {
                J_STEAL => format!("{who} had paid a thief to rob you. The thief was caught."),
                J_FIRE => format!("{who} had paid somebody to burn your village. The man was caught with the torch in his hand."),
                _ => format!("{who} had paid somebody to poison your well. The man was caught in time."),
            }, Good),
            crime::CR_RAIDED => (format!("Your soldiers raided the den of the thieves and found {b} gold. The guild is in hiding for now."), Good),
            crime::CR_BEATEN if b == 1 => ("The thieves were waiting for your soldiers. One did not come back.".into(), Bad),
            crime::CR_BEATEN => (format!("The thieves were waiting for your soldiers. {b} did not come back."), Bad),
            crime::CR_INNOCENT => ("The real thief was seen the next day. Whoever was hanged had done nothing.".into(), Bad),
            _ => return None,
        })
    }

    /// Who sits in the prison: number, name, what for, and the days left.
    pub(crate) fn prisoners(&self) -> Vec<(Prisoner, &'static str, u64)> {
        let now = self.world.tick();
        self.world.crime().prisoners.iter().map(|&prisoner| (prisoner, self.rogue(prisoner.no), prisoner.until.saturating_sub(now).div_ceil(DAY))).collect()
    }

    /// Why no thief can go to this neighbour, if so.
    pub(crate) fn rob_refusal(&self, index: usize) -> Option<String> {
        self.campaign.as_ref().and_then(|campaign| campaign.may_rob(&self.world, index).err())
    }

    /// A village with thieves, a prison and somebody in it (for pictures).
    pub(crate) fn show_crime(&mut self) {
        self.world.cheat(3, 0, 0);
        self.world.cheat(16, 1, 0);
        // (wherever there is room)
        let world = &mut self.world;
        let _ = (0..600).any(|k| {
            let (way, far) = (k as f32 * 2.399_963, 12.0 + k as f32 * 0.12);
            world.place(game_core::PRISON, (way.cos() * far) as i32, (way.sin() * far) as i32, 0) >= 0
        });
        self.world.crime_set(34, 3);
        self.revision += 1;
    }
}

#[cfg(test)]
mod tests {
    use game_core::crime::{D_THEFT, N_VERDICTS};

    use super::*;

    #[test]
    fn everything_about_thieves_is_told_in_dutch_too() {
        let mut session = Session::new(game_core::World::new(1337, 0, 0), None);
        session.show_crime();
        let mut said: Vec<String> = Vec::new();
        for what in 1..=16 {
            for b in [0, 1, 2, 5, 12 * 32 + 8] {
                said.extend(session.tidings_of_crime(what, b).map(|(text, _)| text));
            }
        }
        said.extend((0..N_VERDICTS as u8).map(|verdict| session.verdict_words(1, verdict)));
        said.extend((D_THEFT..=D_ACCUSED).map(|deed| deed_words(deed).to_string()));
        said.extend((-9..0).flat_map(|no| [guild_words(no).to_string(), raid_words(no).to_string()]));
        said.push(session.thief_order(ThiefOrder::Raid));
        said.push(session.thief_order(ThiefOrder::Pay));
        said.push(session.thief_order(ThiefOrder::Pay));
        said.push(session.thief_order(ThiefOrder::Hire(0, 12345)));
        said.sort();
        said.dedup();
        let unknown: Vec<_> = said.iter().filter(|text| !crate::dutch::understands(text)).collect();
        assert!(unknown.is_empty(), "{unknown:#?}");
    }

    #[test]
    fn a_prisoner_is_judged_once() {
        let mut session = Session::new(game_core::World::new(1337, 0, 0), None);
        session.show_crime();
        let all = session.prisoners();
        assert_eq!(all.len(), 3);
        assert!(all[0].1 != all[1].1, "they have names of their own");
        let no = all[0].0.no;
        assert!(session.thief_order(ThiefOrder::Judge(no, V_WORK)).contains("works for the village"));
        assert_eq!(session.thief_order(ThiefOrder::Judge(no, V_WORK)), "This prisoner is at work already.");
        assert!(session.thief_order(ThiefOrder::Judge(no, V_HANG)).ends_with("is hanged on the square."));
        assert_eq!(session.thief_order(ThiefOrder::Judge(no, V_FREE)), "This prisoner is gone.");
        assert_eq!(session.prisoners().len(), 2);
    }
}
