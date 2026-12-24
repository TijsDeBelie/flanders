//! The manor chapter of the Realm page (manor.ts `manorHtml`): who is bound and who is free, what
//! the villeins owe against the custom of the manor, the court, and where the runaways went.
use super::{
    Action, button,
    realm_guide::{Decree, domain_text},
};
use crate::session::Session;
use bevy::prelude::*;
use game_core::World;

/// The dues: their bit, their name and what they bring.
const DUES: [(u8, &str, &str); 4] = [
    (1, "Merchet", "a coin when a villein's child is born"),
    (2, "Heriot", "a coin when a villein dies"),
    (4, "Mill fee", "a toll a day from the villeins at each staffed waterwheel"),
    (8, "Oven fee", "a toll a day from the villeins at each staffed bakery"),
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

    fn text(&self) -> String {
        let mut lines = vec![format!(
            "{} ({}%) and {}. Villeins owe week-work and dues; free tenants pay rent and may leave.",
            count(self.at(1), "villein"),
            self.at(0),
            count(self.at(2), "free tenant"),
        )];
        lines.push(match self.custom() {
            Some((demesne, dues)) => {
                let above = match self.at(9) {
                    0 => String::new(),
                    steps => format!(
                        " You are {} above custom: each costs 3 more happiness and breeds a grievance every five days.",
                        count(steps, "step")
                    ),
                };
                format!(
                    "Custom of the manor: demesne {}%, dues: {}.{above}",
                    demesne * 25,
                    dues_named(dues)
                )
            }
            None => format!(
                "What is in force on day 10 becomes the custom of the manor (in {}): raising anything above it later costs extra happiness and breeds grievances; lowering it is remembered.",
                days(self.at(8))
            ),
        });
        if self.at(3) > 0 {
            lines.push(format!(
                "Week-work: farms and workshops +{}%, rent {}% of the usual{}.",
                self.at(31),
                self.at(32),
                if self.at(26) == 1 {
                    " (commuted: half the service)"
                } else {
                    ""
                }
            ));
        } else if self.at(26) == 1 {
            lines.push("Week-work is commuted to rent.".into());
        }
        if self.at(4) != 0 {
            lines.push(format!("Dues bring about {} gold a day.", self.at(33)));
        }
        let fading = if self.at(10) > 0 {
            format!(
                " (one fades in {}; a revolt may start at {} with high taxes and a plague)",
                days(self.at(36)),
                self.at(35)
            )
        } else {
            String::new()
        };
        let good_lord = if self.at(11) > 0 {
            format!(" A good lord: {} more.", days(self.at(11)))
        } else {
            String::new()
        };
        lines.push(format!(
            "Grievances: {}{fading}. The manor's burden on happiness: {}.{good_lord}",
            self.at(10),
            signed(self.at(30)),
        ));
        lines.push(if self.at(14) == 1 {
            let sits = match self.at(15) {
                0 => "today".into(),
                wait => format!("in {}", days(wait)),
            };
            let last = match self.at(16) {
                0 => String::new(),
                fines => format!("; the last brought {fines} gold"),
            };
            format!("Manor court: sits {sits} (fines a coin for every four people, and one grievance settled){last}.")
        } else {
            "Manor court: build a Courthouse. Every week it fines, settles a grievance, and frees villeins for coin.".into()
        });
        if self.at(24) != 0 && self.at(25) > 0 {
            let answer = match self.at(24) {
                1 => "The labourers ask for commutation and higher wages (answer in the decision box)",
                2 => "Commutation granted: the free tenants are paid higher wages",
                3 => "The Statute of Labourers is in force",
                _ => "You ignored the labourers",
            };
            lines.push(format!(
                "{answer}. Labour is scarce for {} more.",
                days(self.at(25))
            ));
        }
        if self.at(27) == 1 {
            let demands: Vec<&str> = DEMANDS
                .iter()
                .filter(|(bit, _)| self.at(29) & bit != 0)
                .map(|(_, text)| *text)
                .collect();
            lines.push(format!(
                "Peasants' revolt: {} demand {}. Meet them in the decision box and they go home without blood.",
                count(self.at(28), "rebel"),
                if demands.is_empty() {
                    "nothing".into()
                } else {
                    demands.join("; ")
                }
            ));
        }
        if self.at(20) > 0 {
            lines.push(format!(
                "{} not yet settled in a chartered town.",
                count(self.at(20), "runaway")
            ));
        }
        if self.at(23) > 0 {
            lines.push(format!(
                "{} from other manors found freedom here.",
                count(self.at(23), "runaway")
            ));
        }
        lines.join("\n")
    }

    /// The boon-work button: its words, and whether it can be called now.
    fn boon(&self) -> (String, bool) {
        match self.at(12) {
            0 if !self.harvest() => ("Boon-work: not before the summer".into(), false),
            0 if self.at(13) > 0 => ("Call the boon-work (above custom this year)".into(), true),
            0 => ("Call the boon-work".into(), true),
            left => (format!("Boon-work: {} left", days(left)), false),
        }
    }

    /// The court's button to free villeins, where there is a court.
    fn manumission(&self) -> Option<(String, bool)> {
        (self.at(14) == 1).then(|| match self.at(17) {
            0 => (
                format!(
                    "Free {} (they pay {} gold)",
                    count(self.at(18), "villein"),
                    self.at(18) * self.at(19)
                ),
                self.at(1) > 0,
            ),
            wait => (format!("Manumission again in {}", days(wait)), false),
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

pub(super) fn text(world: &World) -> String {
    Manor::of(world).text()
}

fn row() -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(4.0),
        row_gap: Val::Px(4.0),
        ..default()
    }
}

/// The manor's orders, each with its state now.
pub(super) fn orders(panel: &mut ChildSpawnerCommands, session: &Session) {
    let world = session.world();
    let manor = Manor::of(world);
    let custom = manor.custom();
    let mark = |customary: bool| if customary { " (custom)" } else { "" };
    domain_text(
        panel,
        "Demesne, the villeins' week-work on your land. Each step: farms and workshops faster, rent lower, villeins less happy.",
    );
    panel.spawn(row()).with_children(|row| {
        for step in 0..4u8 {
            let n = i32::from(step);
            let label = format!(
                "{}{}%{}",
                if n == manor.at(3) { "Now " } else { "" },
                n * 25,
                mark(custom.is_some_and(|(demesne, _)| demesne == n))
            );
            button(row, label, Action::Decree(Decree::Demesne(step)));
        }
    });
    domain_text(panel, "Dues. Each costs a little happiness among the villeins.");
    for (bit, name, what) in DUES {
        let mask = i32::from(bit);
        let state = if manor.at(4) & mask != 0 {
            "Levied"
        } else {
            "Waived"
        };
        panel.spawn(row()).with_children(|row| {
            button(
                row,
                format!(
                    "{state}: {name}{}",
                    mark(custom.is_some_and(|(_, dues)| dues & mask != 0))
                ),
                Action::Decree(Decree::Dues(bit)),
            );
        });
        domain_text(panel, what);
    }
    domain_text(
        panel,
        "Boon-work, in summer and autumn: the farms work twice as fast for three days. The villeins hate it; one a year is custom.",
    );
    let orders = [
        Some((manor.boon(), Decree::Harvest)),
        manor
            .manumission()
            .map(|freedom| (freedom, Decree::Manumission)),
    ];
    for ((label, open), decree) in orders.into_iter().flatten() {
        if open {
            panel
                .spawn(row())
                .with_children(|row| button(row, label, Action::Decree(decree)));
        } else {
            domain_text(panel, label);
        }
    }
    let journeys = world.journeys_flat();
    for town in world.manor_towns_flat().chunks_exact(3) {
        let (tag, there) = (town[0], town[1] - town[2]);
        if there <= 0 {
            continue;
        }
        let rival = session.rivals().iter().position(|rival| rival.tag == tag);
        let name = rival.map_or("a distant town", |index| session.rivals()[index].name);
        let riding = journeys
            .chunks_exact(7)
            .any(|journey| journey[0] == BAILIFF && journey[1] == tag);
        domain_text(
            panel,
            format!(
                "{there} of your villeins live{} free in {name}.{}",
                if there == 1 { "s" } else { "" },
                if riding {
                    " Your bailiff is on his way."
                } else {
                    ""
                }
            ),
        );
        if let Some(index) = rival.filter(|_| !riding) {
            panel.spawn(row()).with_children(|row| {
                button(row, "Demand them back".into(), Action::Bailiff(index));
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            &[(0, 60), (1, 1), (2, 4), (3, 2), (5, 1), (6, 1), (7, 5), (9, 1), (31, 20), (32, 50)],
            0,
        );
        let text = fixed.text();
        assert!(text.starts_with("1 villein (60%) and 4 free tenants."), "{text}");
        assert!(text.contains("demesne 25%, dues: merchet, mill fee."), "{text}");
        assert!(text.contains("You are 1 step above custom"), "{text}");
        assert!(text.contains("farms and workshops +20%, rent 50% of the usual."), "{text}");
        assert!(text.contains("build a Courthouse"), "{text}");
        let open = manor(&[(8, 1), (27, 1), (28, 9), (29, 10)], 0).text();
        assert!(open.contains("custom of the manor (in 1 day)"), "{open}");
        assert!(
            open.contains("9 rebels demand taxes back to normal; a tenth of the villeins freed."),
            "{open}"
        );
    }

    #[test]
    fn boon_work_and_freedom_say_when_they_can_be_had() {
        assert!(!manor(&[], 0).boon().1);
        assert!(manor(&[], 1).boon().1);
        assert_eq!(manor(&[(12, 2)], 1).boon(), ("Boon-work: 2 days left".into(), false));
        assert_eq!(manor(&[], 1).manumission(), None);
        let court = manor(&[(1, 12), (14, 1), (18, 2), (19, 15)], 1);
        assert_eq!(
            court.manumission(),
            Some(("Free 2 villeins (they pay 30 gold)".into(), true))
        );
    }
}
