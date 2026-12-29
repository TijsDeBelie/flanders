//! What the player does with siege gear and in a sally (game-core's works.rs), and what is told of them.

use game_core::{
    EV_WORKS,
    works::{self, AT_DIG, AT_ENGINE, AT_FOES, AT_TOWER, GEAR_MINER, SALLY_FOOT, SALLY_RIDERS},
};
use serde_json::json;

use super::Session;
use crate::news::Tone;

pub(crate) const GEAR_NAMES: [&str; works::GEAR_KINDS] = ["Siege tower", "Miner's set"];

impl Session {
    /// Has a piece of siege gear built, and says what came of it.
    pub(crate) fn build_gear(&mut self, kind: u8) -> &'static str {
        if self.is_replay() || !self.is_village() {
            return "";
        }
        match self.world.gear_build(kind) {
            0 => {
                self.record(json!({"op":"gear","kind":kind}));
                self.revision += 1;
                if kind == GEAR_MINER { "Your carpenters begin a miner's set" } else { "Your carpenters begin a siege tower" }
            }
            -2 => "Upgrade your barracks first",
            -6 => "Insufficient resources",
            -7 => "There is no room for more of these",
            -9 => "One piece at a time",
            _ => "This cannot be built now",
        }
    }

    /// Whether armies take the siege gear along: the other way round from now on.
    pub(crate) fn turn_gear(&mut self) -> &'static str {
        if self.is_replay() || !self.is_village() {
            return "";
        }
        let along = self.world.works().stays;
        self.world.gear_goes(along);
        self.record(json!({"op":"gear","kind":if along { 2 } else { 3 }}));
        self.revision += 1;
        if along { "Armies take the siege gear along" } else { "The siege gear stays at home" }
    }

    /// Sends soldiers of the garrison out at something, or calls them back with nobody chosen.
    pub(crate) fn sally_at(&mut self, who: u8, at: u8) {
        if self.is_replay() || !self.is_village() {
            return;
        }
        let done = self.world.sally(who, at);
        if done == 0 {
            self.record(json!({"op":"sally","kind":who,"idx":at}));
            self.revision += 1;
        }
        let (text, tone) = match done {
            0 if who == 0 => ("Your soldiers go back to their posts.", Tone::Info),
            0 => ("The gate opens and your soldiers ride out!", Tone::Good),
            -3 => ("Nobody like that is standing at their post.", Tone::Info),
            -4 => ("That is no longer there.", Tone::Info),
            _ => ("The soldiers cannot leave their posts just now.", Tone::Bad),
        };
        let text = if done == 0 && who == SALLY_FOOT { "The gate opens and your soldiers march out!" } else { text };
        self.tell(text.into(), tone);
    }

    /// Takes the word of siege gear, digs and sallies out of the village's events, and tells it.
    pub(super) fn hear_of_the_works(&mut self, events: &mut Vec<i32>) {
        if !events.chunks_exact(4).any(|event| event[0] == EV_WORKS) {
            return;
        }
        let mut others = Vec::with_capacity(events.len());
        for event in events.chunks_exact(4) {
            if event[0] != EV_WORKS {
                others.extend_from_slice(event);
            } else if let Some((text, tone)) = tidings(event[1], event[2]) {
                self.report(text.into(), tone);
            }
        }
        *events = others;
    }
}

/// What a sally can go for that is on the field now, and what the button says.
pub(crate) fn targets(things: u32) -> impl Iterator<Item = (u8, &'static str)> {
    [(AT_DIG, "At the diggers"), (AT_TOWER, "At the siege tower"), (AT_ENGINE, "At the engines"), (AT_FOES, "At the nearest")]
        .into_iter()
        .filter(move |(at, _)| things & 1 << at != 0)
}

/// Who can go, and what the button says: no choice where there is only one kind.
pub(crate) fn who_goes(who: u8) -> &'static str {
    match who {
        SALLY_FOOT => "On foot",
        SALLY_RIDERS => "Riders",
        _ => "On foot and riders",
    }
}

fn tidings(what: i32, number: i32) -> Option<(&'static str, Tone)> {
    Some(match (what, number) {
        (works::WK_BUILT, 0) => ("The siege tower is ready. Your next army takes it along to a village with stone walls.", Tone::Good),
        (works::WK_BUILT, _) => ("The miner's set is ready. Your next army digs under stone walls with it.", Tone::Good),
        (works::WK_DIG, _) => ("They are digging under your wall! Drive them off with a sally, or the wall comes down.", Tone::Bad),
        (works::WK_BACK, at) if at == i32::from(AT_DIG) => ("The diggers are gone. Your soldiers walk back to their posts.", Tone::Good),
        (works::WK_BACK, at) if at == i32::from(AT_TOWER) => ("The siege tower is down. Your soldiers walk back to their posts.", Tone::Good),
        (works::WK_BACK, at) if at == i32::from(AT_ENGINE) => ("The engines are silent. Your soldiers walk back to their posts.", Tone::Good),
        (works::WK_BACK, _) => ("The field is empty. Your soldiers walk back to their posts.", Tone::Good),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_on_the_field_can_be_chosen() {
        let words = |things| targets(things).map(|(_, words)| words).collect::<Vec<_>>();
        assert_eq!(words(1 << AT_FOES), ["At the nearest"]);
        assert_eq!(words(1 << AT_FOES | 1 << AT_DIG), ["At the diggers", "At the nearest"]);
        assert!(tidings(works::WK_DIG, 2).is_some() && tidings(99, 0).is_none());
    }
}
