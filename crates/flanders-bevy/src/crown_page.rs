//! How we stand with the Crown, on its page of the Realm (main.ts `crownHtml`): what the king
//! thinks of us and why, the tribute and when it is due, titles, service and the licence.

use super::{
    Action,
    page::{Block, Look},
    realm_guide::Decree,
};
use crate::campaign::TITLES;

/// Below this the king deals with us in nothing but tribute (crown.rs `EMBARGO`).
const EMBARGO: i32 = -50;

/// What the core says: `crown_flat`, and the king's opinion by its reasons.
struct Facts {
    crown: Vec<i32>,
    why: Vec<i32>,
}

/// Why the king thinks what he does, by the core's reasons (data.ts `CROWN_REASONS`).
fn reason(kind: i32) -> &'static str {
    match kind {
        0 => "Old feelings and other dealings",
        1 => "Gifts and envoys",
        2 => "Honest trade",
        9 => "At war",
        10 => "Your honour",
        11 => "Your fealty as a tenant-in-chief",
        12 => "Tribute paid on time",
        13 => "Tribute overdue",
        14 => "Summons answered",
        15 => "Summons refused",
        16 => "Aid paid",
        17 => "Aid refused",
        18 => "The royal feast",
        19 => "Turned the king away",
        20 => "Licence bought",
        21 => "Stone works without a licence",
        22 => "You besieged the royal city",
        23 => "You kept their runaway villeins",
        _ => "Other dealings",
    }
}

fn many(count: i32, what: &str) -> String {
    format!("{count} {what}{}", if count == 1 { "" } else { "s" })
}

/// A number with its sign, the minus as wide as the plus.
fn signed(number: i32) -> String {
    if number < 0 { format!("−{}", number.unsigned_abs()) } else { format!("+{number}") }
}

fn goods(amounts: &[i32]) -> String {
    let list: Vec<String> = amounts
        .iter()
        .zip(["grain", "iron", "gold"])
        .filter(|(amount, _)| **amount > 0)
        .map(|(amount, name)| format!("{amount} {name}"))
        .collect();
    if list.is_empty() { "nothing".into() } else { list.join(", ") }
}

impl Facts {
    fn at(&self, index: usize) -> i32 {
        self.crown.get(index).copied().unwrap_or(0)
    }

    fn overdue(&self) -> bool {
        self.at(4) == 2
    }

    fn reasons(&self) -> String {
        let rows: Vec<String> = self
            .why
            .chunks_exact(3)
            .map(|row| {
                let left = if row[2] > 0 { format!(" ({})", many(row[2], "day")) } else { String::new() };
                format!("{} {}{left}", reason(row[0]), signed(row[1]))
            })
            .collect();
        rows.join(" · ")
    }

    /// What there is to pay and when, and the carts on the way.
    fn tribute(&self) -> (String, String) {
        let (state, days) = (self.at(4), self.at(5));
        let owed = goods(self.crown.get(1..4).unwrap_or_default());
        let first = match state {
            0 => format!(
                "Nothing owed. Next season, in {}: {}.",
                many(self.at(17), "day"),
                goods(self.crown.get(18..21).unwrap_or_default())
            ),
            2 => format!("{owed} owed, {} overdue. The king's favour falls every day.", many(days, "day")),
            _ => format!("{owed} owed, due in {}.", many(days, "day")),
        };
        let mut carts = format!("Carts take about {} to the king.", many(self.at(16), "day"));
        if self.at(21) > 0 {
            carts += &format!(" {} on the road.", self.at(21));
        }
        if self.at(22) > 0 {
            carts += &format!(" {} coming back.", self.at(22));
        }
        (first, carts)
    }

    fn title(&self) -> String {
        let name = |rank: i32| TITLES.get(rank.max(0) as usize).copied().unwrap_or("Duke");
        let (eligible, held) = (self.at(11), self.at(12));
        if held >= 3 {
            "There is no title above Duke but the crown itself.".into()
        } else if eligible > held {
            format!(
                "Your renown is enough for {}: the Crown grants it when its opinion is 20 or more.",
                name(held + 1)
            )
        } else {
            "The Crown grants a higher title when your renown is enough and its opinion is 20 or more.".into()
        }
    }

    /// The licence to crenellate, and whether something stands without it.
    fn licence(&self) -> (String, bool) {
        if self.at(8) != 0 {
            ("You hold the licence: build in stone as high as you like.".into(), false)
        } else if self.at(10) != 0 {
            (
                "Your stone works stand without a licence: the king's suspicion grows by 2 a day.".into(),
                true,
            )
        } else {
            (
                "Stone walls above tier 1, stone towers and a keep want a licence. The better the king thinks of you, the less it costs.".into(),
                false,
            )
        }
    }
}

pub(super) fn page(world: &game_core::World) -> Vec<Block> {
    Facts {
        crown: world.crown_flat(),
        why: world.opinion_flat(game_core::CROWN),
    }
    .page()
}

impl Facts {
    fn page(&self) -> Vec<Block> {
        let opinion = self.at(0);
        let title = TITLES.get(self.at(12).max(0) as usize).copied().unwrap_or("Duke");
        let held = self.at(8) != 0;
        let mut out = vec![Block::Stats(vec![
            (signed(opinion), "The king's opinion"),
            (title.into(), "Your title"),
            (if held { "Held" } else { "None" }.into(), "Licence"),
        ])];
        let mut favour = Vec::new();
        if opinion <= EMBARGO {
            favour.push(Block::Warning("The king deals with you in nothing but tribute.".into()));
        }
        if self.at(15) > 0 {
            favour.push(Block::Warning(format!("The king has warned you {}.", many(self.at(15), "time"))));
        }
        let reasons = self.reasons();
        if !reasons.is_empty() {
            favour.push(Block::Text(format!("{reasons}.")));
        }
        favour.push(Block::Muted(self.title()));
        out.push(Block::Card("His favour", favour));
        let (owed, carts) = self.tribute();
        let due = self.at(4) != 0;
        out.push(Block::Card(
            "Tribute",
            vec![
                if self.overdue() { Block::Warning(owed) } else { Block::Text(owed) },
                Block::offer("Tribute carts", carts, "Send", due.then_some(Action::SendTribute), Look::Plain),
            ],
        ));
        if self.at(13) > 0 {
            let soldiers = many(self.at(13), "soldier");
            out.push(Block::Card(
                "On the king's campaign",
                vec![Block::Text(format!("{soldiers} in his service, back in {}.", many(self.at(14), "day")))],
            ));
        }
        let (licence, wanting) = self.licence();
        let mut card = vec![if wanting { Block::Warning(licence) } else { Block::Text(licence) }];
        if !held {
            card.push(Block::Buttons(vec![(
                format!("Buy the licence ({} gold)", self.at(9)),
                Some(Action::Decree(Decree::Licence)),
                Look::Plain,
            )]));
        }
        out.push(Block::Card("Licence to crenellate", card));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_says_what_is_owed_and_when() {
        let world = game_core::World::new(7, 0, 0);
        let mut facts = Facts {
            crown: world.crown_flat(),
            why: vec![12, 10, 0, 10, -2, 1],
        };
        assert_eq!(facts.crown.len(), 24);
        assert_eq!(facts.reasons(), "Tribute paid on time +10 · Your honour −2 (1 day)");
        facts.crown[1..6].copy_from_slice(&[40, 0, 25, 1, 3]);
        assert_eq!(facts.tribute().0, "40 grain, 25 gold owed, due in 3 days.");
        facts.crown[4..6].copy_from_slice(&[2, 1]);
        assert!(facts.overdue());
        assert!(facts.tribute().0.starts_with("40 grain, 25 gold owed, 1 day overdue."));
        facts.crown[8..11].copy_from_slice(&[0, 280, 1]);
        assert!(facts.licence().1);
        let page = crate::construction::page::words(&facts.page());
        assert!(page.contains("[Buy the licence (280 gold)]"), "{page}");
        assert!(page.contains("[Send]"), "{page}");
        facts.crown[11..13].copy_from_slice(&[1, 0]);
        assert!(facts.title().contains("enough for Baron"));
    }
}
