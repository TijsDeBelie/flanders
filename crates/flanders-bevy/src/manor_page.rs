//! The manor chapter of the Realm page (manor.ts `manorHtml`): who is bound and who is free, what
//! the villeins owe against the custom of the manor, the court, and where the runaways went.
use super::{
    Action,
    page::{Block, Look},
    realm_guide::Decree,
};
use crate::session::Session;
use game_core::World;

/// The dues: their bit, their name and what they bring.
const DUES: [(u8, &str, &str); 4] = [
    (1, "Merchet", "A coin when a villein's child is born"),
    (2, "Heriot", "A coin when a villein dies"),
    (4, "Mill fee", "A daily toll at each staffed waterwheel"),
    (8, "Oven fee", "A daily toll at each staffed bakery"),
];
const DEMANDS: [(i32, &str); 4] = [
    (1, "the dues and the demesne back to the custom of the manor"),
    (2, "taxes back to normal"),
    (4, "week-work commuted to rent"),
    (8, "a tenth of the villeins freed"),
];
/// A bailiff on his way to another lord, in `journeys_flat`.
const BAILIFF: i32 = 10;

/// `World::manor_flat`, by name.
struct Manor {
    row: Vec<i32>,
    season: u8,
}

impl Manor {
    fn of(world: &World) -> Self {
        Self {
            row: world.manor_flat(),
            season: world.season(),
        }
    }

    fn at(&self, index: usize) -> i32 {
        self.row.get(index).copied().unwrap_or_default()
    }

    /// The custom of the manor, once it is fixed: the demesne step and the dues.
    fn custom(&self) -> Option<(i32, i32)> {
        (self.at(5) == 1).then(|| (self.at(6), self.at(7)))
    }

    fn harvest(&self) -> bool {
        matches!(self.season, 1 | 2)
    }

    /// What the villeins owe in work and dues, each with its state now.
    fn duties(&self) -> Vec<Block> {
        let custom = self.custom();
        let mark = |customary: bool| if customary { " (custom)" } else { "" };
        let mut work = vec![
            Block::Muted("The villeins' work on your land. More of it: faster farms and workshops, but less rent and less happy villeins.".into()),
            Block::Choice(
                (0..4u8)
                    .map(|step| {
                        let n = i32::from(step);
                        let label = format!("{}%{}", n * 25, mark(custom.is_some_and(|(demesne, _)| demesne == n)));
                        (label, Action::Decree(Decree::Demesne(step)), n == self.at(3))
                    })
                    .collect(),
            ),
        ];
        let commuted = self.at(26) == 1;
        if self.at(3) > 0 {
            work.push(Block::Text(format!(
                "Farms and workshops +{}%, rent {}% of the usual{}.",
                self.at(31),
                self.at(32),
                if commuted { " (commuted: half the service)" } else { "" }
            )));
        } else if commuted {
            work.push(Block::Text("Week-work is commuted to rent.".into()));
        }
        let mut dues: Vec<Block> = DUES
            .iter()
            .map(|&(bit, name, what)| {
                let mask = i32::from(bit);
                Block::Switch {
                    name: format!("{name}{}", mark(custom.is_some_and(|(_, dues)| dues & mask != 0))),
                    what: what.into(),
                    on: self.at(4) & mask != 0,
                    action: Action::Decree(Decree::Dues(bit)),
                }
            })
            .collect();
        dues.push(Block::Muted(if self.at(4) == 0 {
            "Each brings some gold and costs a little happiness.".into()
        } else {
            format!("Together about {} gold a day. Each costs a little happiness.", self.at(33))
        }));
        vec![Block::Card("Week-work", work), Block::Card("Dues", dues), self.custom_card()]
    }

    fn custom_card(&self) -> Block {
        let mut card = Vec::new();
        match self.custom() {
            Some((demesne, dues)) => {
                card.push(Block::Text(format!("Week-work {}%, dues: {}.", demesne * 25, dues_named(dues))));
                if self.at(9) > 0 {
                    card.push(Block::Warning(format!(
                        "You are {} above custom: each costs 3 more happiness and breeds a grievance every five days.",
                        count(self.at(9), "step")
                    )));
                }
            }
            None => card.push(Block::Text(format!(
                "What is in force on day 10 becomes the custom (in {}). Raising anything above it later costs extra happiness and breeds grievances; lowering it is remembered.",
                days(self.at(8))
            ))),
        }
        if self.at(10) > 0 {
            card.push(Block::Muted(format!(
                "A grievance fades in {}. A revolt may start at {} of them, with high taxes and a plague.",
                days(self.at(36)),
                self.at(35)
            )));
        }
        if self.at(11) > 0 {
            card.push(Block::Text(format!("A good lord: {} more.", days(self.at(11)))));
        }
        Block::Card("Custom of the manor", card)
    }

    /// What cannot wait: a revolt, and the labourers' demands.
    fn troubles(&self) -> Vec<Block> {
        let mut troubles = Vec::new();
        if self.at(27) == 1 {
            let demands: Vec<&str> = DEMANDS
                .iter()
                .filter(|(bit, _)| self.at(29) & bit != 0)
                .map(|(_, text)| *text)
                .collect();
            troubles.push(Block::Warning(format!(
                "Peasants' revolt: {} demand {}. Meet their demands (see the bell) and they go home without blood.",
                count(self.at(28), "rebel"),
                if demands.is_empty() { "nothing".into() } else { demands.join("; ") }
            )));
        }
        if self.at(24) != 0 && self.at(25) > 0 {
            let answer = match self.at(24) {
                1 => "The labourers ask for commutation and higher wages (see the bell)",
                2 => "Commutation granted: the free tenants are paid higher wages",
                3 => "The Statute of Labourers is in force",
                _ => "You ignored the labourers",
            };
            troubles.push(Block::Text(format!("{answer}. Labour is scarce for {} more.", days(self.at(25)))));
        }
        troubles
    }

    fn figures(&self) -> Block {
        Block::Stats(vec![
            (self.at(1).to_string(), "Villeins"),
            (self.at(2).to_string(), "Free tenants"),
            (self.at(10).to_string(), "Grievances"),
            (signed(self.at(30)), "Effect on happiness"),
        ])
    }

    /// The court and the harvest: what can be called or granted, and when.
    fn orders(&self) -> Block {
        let (label, open) = self.boon();
        let mut card = vec![Block::offer(
            "Boon-work",
            "Farms work twice as fast for three days. The villeins hate it; one a year is custom.",
            label,
            open.then_some(Action::Decree(Decree::Harvest)),
            Look::Plain,
        )];
        match self.manumission() {
            Some((label, open)) => {
                let sits = match self.at(15) {
                    0 => "today".into(),
                    wait => format!("in {}", days(wait)),
                };
                let last = match self.at(16) {
                    0 => String::new(),
                    fines => format!(" The last brought {fines} gold."),
                };
                card.push(Block::offer(
                    "Freedom",
                    "Free tenants work better and pay rent instead of service.",
                    label,
                    open.then_some(Action::Decree(Decree::Manumission)),
                    Look::Plain,
                ));
                card.push(Block::Muted(format!(
                    "The manor court sits {sits}: it fines a coin for every four people and settles a grievance.{last}"
                )));
            }
            None => card.push(Block::Muted(
                "Build a Courthouse for a manor court: every week it fines, settles a grievance, and frees villeins for coin.".into(),
            )),
        }
        Block::Card("Court and harvest", card)
    }

    fn page(&self) -> Vec<Block> {
        let mut page = self.troubles();
        page.push(self.figures());
        page.extend(self.duties());
        page.push(self.orders());
        page
    }

    /// The boon-work button: its words, and whether it can be called now.
    fn boon(&self) -> (String, bool) {
        match self.at(12) {
            0 if !self.harvest() => ("From summer".into(), false),
            0 if self.at(13) > 0 => ("Call (above custom)".into(), true),
            0 => ("Call it".into(), true),
            left => (format!("{} left", days(left)), false),
        }
    }

    /// The court's button to free villeins, where there is a court.
    fn manumission(&self) -> Option<(String, bool)> {
        (self.at(14) == 1).then(|| match self.at(17) {
            0 => (
                format!("Free {} for {} gold", self.at(18), self.at(18) * self.at(19)),
                self.at(1) > 0,
            ),
            wait => (format!("In {}", days(wait)), false),
        })
    }
}

fn count(n: i32, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn days(n: i32) -> String {
    count(n, "day")
}

fn signed(n: i32) -> String {
    match n {
        1.. => format!("+{n}"),
        0 => "0".into(),
        _ => format!("−{}", -n),
    }
}

fn dues_named(mask: i32) -> String {
    let names: Vec<String> = DUES
        .iter()
        .filter(|(bit, ..)| mask & i32::from(*bit) != 0)
        .map(|(_, name, _)| name.to_lowercase())
        .collect();
    if names.is_empty() {
        "none".into()
    } else {
        names.join(", ")
    }
}

/// The villeins who ran away: where they live now, and the bailiff who fetches them.
fn runaways(manor: &Manor, session: &Session) -> Option<Block> {
    let world = session.world();
    let journeys = world.journeys_flat();
    let mut card = Vec::new();
    for town in world.manor_towns_flat().chunks_exact(3) {
        let (tag, there) = (town[0], town[1] - town[2]);
        if there <= 0 {
            continue;
        }
        let rival = session.rivals().iter().position(|rival| rival.tag == tag);
        let riding = journeys
            .chunks_exact(7)
            .any(|journey| journey[0] == BAILIFF && journey[1] == tag);
        let (label, action) = match rival {
            Some(_) if riding => ("On his way", None),
            Some(index) => ("Send a bailiff", Some(Action::Bailiff(index))),
            None => ("Too far", None),
        };
        card.push(Block::offer(
            rival.map_or("A distant town", |index| session.rivals()[index].name),
            format!("{there} of your villeins live{} there, free", if there == 1 { "s" } else { "" }),
            label,
            action,
            Look::Plain,
        ));
    }
    if manor.at(20) > 0 {
        card.push(Block::Muted(format!("{} not yet settled in a chartered town.", count(manor.at(20), "runaway"))));
    }
    if manor.at(23) > 0 {
        card.push(Block::Muted(format!("{} from other manors found freedom here.", count(manor.at(23), "runaway"))));
    }
    (!card.is_empty()).then_some(Block::Card("Runaways", card))
}

pub(super) fn page(session: &Session) -> Vec<Block> {
    let manor = Manor::of(session.world());
    let mut page = manor.page();
    page.extend(runaways(&manor, session));
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::construction::page::words;

    fn manor(changes: &[(usize, i32)], season: u8) -> Manor {
        let mut row = vec![0; 37];
        for &(index, value) in changes {
            row[index] = value;
        }
        Manor { row, season }
    }

    #[test]
    fn the_manor_says_what_the_villeins_owe() {
        let fixed = manor(
            &[(0, 60), (1, 1), (2, 4), (3, 2), (4, 4), (5, 1), (6, 1), (7, 5), (9, 1), (31, 20), (32, 50)],
            0,
        );
        let text = words(&fixed.page());
        assert!(text.starts_with("1 Villeins\n4 Free tenants"), "{text}");
        assert!(text.contains("25% (custom)\n> 50%"), "{text}");
        assert!(text.contains("Merchet (custom): off"), "{text}");
        assert!(text.contains("Mill fee (custom): on"), "{text}");
        assert!(text.contains("Week-work 25%, dues: merchet, mill fee."), "{text}");
        assert!(text.contains("You are 1 step above custom"), "{text}");
        assert!(text.contains("Farms and workshops +20%, rent 50% of the usual."), "{text}");
        assert!(text.contains("Build a Courthouse"), "{text}");
        let open = words(&manor(&[(8, 1), (27, 1), (28, 9), (29, 10)], 0).page());
        assert!(open.contains("becomes the custom (in 1 day)"), "{open}");
        assert!(
            open.contains("9 rebels demand taxes back to normal; a tenth of the villeins freed."),
            "{open}"
        );
    }

    #[test]
    fn boon_work_and_freedom_say_when_they_can_be_had() {
        assert!(!manor(&[], 0).boon().1);
        assert!(manor(&[], 1).boon().1);
        assert_eq!(manor(&[(12, 2)], 1).boon(), ("2 days left".into(), false));
        assert_eq!(manor(&[], 1).manumission(), None);
        let court = manor(&[(1, 12), (14, 1), (18, 2), (19, 15)], 1);
        assert_eq!(court.manumission(), Some(("Free 2 for 30 gold".into(), true)));
    }
}
