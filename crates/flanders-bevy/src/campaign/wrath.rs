//! Wrath from heaven between villages (game-core's faith.rs): what the player calls down on a neighbour, and what the
//! computer lords call down on the player and on each other. Another player's own game decides what becomes of theirs
//! (see peers.rs).

use game_core::{DAY, World, faith};

use super::*;
use crate::{peers::Deed, session::faith::Sign};

/// What falls from heaven, as it is told.
pub(crate) fn wrath_name(power: u8) -> &'static str {
    match power {
        faith::P_LIGHTNING => "lightning",
        faith::P_FIRE => "fire from heaven",
        _ => "a plague",
    }
}

const SPARED: i32 = -2;

/// How it went with whoever was struck: 0 struck, 1 turned away, below 0 left alone.
fn outcome(name: &str, power: u8, how: i32) -> (String, Tone) {
    match (how, power) {
        (0, faith::P_LIGHTNING) => (format!("Lightning strikes the village of {name}."), Tone::Good),
        (0, faith::P_FIRE) => (format!("Fire falls from heaven on the village of {name}."), Tone::Good),
        (0, _) => (format!("A plague breaks out in the village of {name}."), Tone::Good),
        (1, _) => (format!("{name} was under holy protection: your wrath was turned away."), Tone::Bad),
        _ => (format!("Heaven spared {name}."), Tone::Info),
    }
}

/// Where something came down in a village that was struck a moment ago.
fn signs_over(world: &mut World) -> Vec<Sign> {
    let events = world.take_events();
    let flat = world.buildings_flat();
    let at = |index: i32| flat.chunks_exact(10).nth(usize::try_from(index).ok()?).map(|row| bevy::math::Vec2::new(row[2], row[3]));
    let signs = events.chunks_exact(4).filter(|event| event[0] == game_core::EV_FAITH).filter_map(|event| match event[1] {
        faith::FA_BOLT => at(event[2]).map(Sign::Bolt),
        faith::FA_FLAMES => at(event[2]).map(Sign::Flames),
        _ => None,
    });
    signs.collect()
}

impl Campaign {
    /// Whether the player may call down wrath on this neighbour, or what stands in the way.
    pub(crate) fn may_strike(&self, player: &World, index: usize) -> Result<(), String> {
        self.stands(index)?;
        let (rival, standing) = (&self.rivals[index], self.standing(player, index));
        let name = rival.name;
        if standing.peace || standing.alliance {
            return Err(format!("You have a treaty with {name}."));
        }
        match rival.world.wrath_refusal() {
            0 => Ok(()),
            -1 => Err(format!("{name} is still a young village. Heaven leaves it alone until day {}.", faith::YOUNG + 1)),
            _ => Err(format!("{name} was struck a few days ago. Heaven leaves it alone for now.")),
        }
    }

    /// Wrath that the player has paid for strikes this neighbour.
    pub(crate) fn strike(&mut self, index: usize, power: u8, say: Say) {
        let my_tag = self.my_tag;
        let rival = &mut self.rivals[index];
        if let Some(peer) = rival.peer_mut() {
            return peer.mail.send(Deed::Wrath { power });
        }
        let how = rival.world.faith_act(7, power.into(), my_tag);
        self.signs.extend(signs_over(&mut rival.world));
        let (text, tone) = outcome(rival.name, power, how);
        say(text, tone);
    }

    /// Another player's wrath strikes us; they are told how it went.
    pub(super) fn wrath_came(&mut self, player: &mut World, index: usize, power: u8) {
        let standing = self.standing(player, index);
        let rival = &mut self.rivals[index];
        let tag = rival.tag;
        if let Some(peer) = rival.peer_mut().filter(|_| faith::is_wrath(power)) {
            // (a treaty made while it was on its way holds)
            let how = if standing.peace || standing.alliance { SPARED } else { player.faith_act(7, power.into(), tag) };
            peer.mail.send(Deed::Struck { power, how });
        }
    }

    pub(super) fn wrath_went(&self, index: usize, power: u8, how: i32, say: Say) {
        if faith::is_wrath(power) {
            let (text, tone) = outcome(self.rivals[index].name, power, how);
            say(text, tone);
        }
    }

    /// Once a day a computer lord thinks about whom he would like to see struck: the one he likes least.
    pub(super) fn wrath_of_lords(&mut self, index: usize, player: &mut World, say: Say) {
        let now = player.tick();
        let rival = &self.rivals[index];
        if !rival.world.tick().is_multiple_of(DAY) || rival.is_ruin() || !rival.world.faith().begun {
            return;
        }
        let mut hated: Option<(i32, bool, Option<usize>)> = None;
        let mut think = |feels: i32, at_war: bool, whom: Option<usize>| {
            if hated.is_none_or(|(least, ..)| feels < least) {
                hated = Some((feels, at_war, whom));
            }
        };
        let with_us = self.standing(player, index);
        // (nothing falls on a player who was attacked a moment ago: one trouble at a time)
        if now >= self.pace.quiet && !(with_us.peace || with_us.alliance) && player.wrath_refusal() == 0 {
            think(with_us.relation, with_us.may_fight(), None);
        }
        for (at, other) in self.rivals.iter().enumerate() {
            let treaty = [game_core::TREATY_PEACE, game_core::TREATY_ALLIANCE].iter().any(|&kind| rival.world.has_treaty(other.tag, kind));
            if at != index && !other.is_player() && !other.is_ruin() && !treaty && other.world.wrath_refusal() == 0 {
                think(rival.world.relation(other.tag), false, Some(at));
            }
        }
        let Some((feels, at_war, whom)) = hated else { return };
        let (my_tag, other_tag) = (self.my_tag, whom.map(|at| self.rivals[at].tag));
        let rival = &mut self.rivals[index];
        let (tag, name) = (rival.tag, rival.name);
        let Lord::Computer(ai) = &mut rival.lord else { return };
        let Some(power) = ai.wants_wrath(&rival.world, feels, at_war) else { return };
        if rival.world.faith_act(6, power.into(), other_tag.unwrap_or(my_tag)) != 0 {
            return;
        }
        match whom {
            // (the village tells itself what happened: `Session::hear_of_faith`)
            None => {
                player.faith_act(7, power.into(), tag);
                self.hold_back(now);
            }
            Some(at) => {
                let other = &mut self.rivals[at];
                let how = other.world.faith_act(7, power.into(), tag);
                let (what, victim) = (wrath_name(power), other.name);
                self.signs.extend(signs_over(&mut other.world));
                if how >= 0 {
                    let turned = if how == 1 { " Holy protection turned it away." } else { "" };
                    say(format!("{name} has called down {what} on {victim}.{turned}"), Tone::Info);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(act: impl FnOnce(Say)) -> Vec<String> {
        let mut all = Vec::new();
        act(&mut |text, _| all.push(text));
        all
    }

    fn with_a_chapel(world: &mut World) {
        world.cheat(3, 0, 0);
        world.faith_set(game_core::faith::FAITH_MOST, 80, 0, 1);
    }

    #[test]
    fn the_player_can_strike_a_neighbour_but_not_a_friend() {
        let mut player = World::new(1337, 0, 0);
        let mut campaign = Campaign::new(1337, &mut player, "flanders", "player");
        assert!(campaign.may_strike(&player, 0).is_err(), "a young village is left alone");
        while campaign.rivals[0].world.tick() < game_core::faith::YOUNG * DAY {
            campaign.rivals[0].world.step();
        }
        assert_eq!(campaign.may_strike(&player, 0), Ok(()));
        let tag = campaign.rivals[0].tag;
        with_a_chapel(&mut player);
        let before = campaign.standing(&player, 0).relation;
        assert_eq!(player.faith_act(6, faith::P_LIGHTNING.into(), tag), 0);
        let said = told(|say| campaign.strike(0, faith::P_LIGHTNING, say));
        assert_eq!(said, [format!("Lightning strikes the village of {}.", campaign.rivals[0].name)]);
        assert!(campaign.standing(&player, 0).relation < before, "they know who did it");
        assert!(campaign.may_strike(&player, 0).is_err(), "not twice in a row");
        assert!(player.treaty_set(tag, game_core::TREATY_PEACE, 20) && campaign.may_strike(&player, 0).unwrap_err().contains("treaty"));
    }

    #[test]
    fn a_lord_who_hates_the_player_calls_down_wrath() {
        let mut player = World::new(1337, 0, 0);
        let mut campaign = Campaign::new(1337, &mut player, "flanders", "player");
        let tag = campaign.rivals[0].tag;
        while player.tick() < 20 * DAY {
            player.cheat(3, 0, 0);
            player.step();
        }
        player.take_events();
        while campaign.rivals[0].world.tick() < 20 * DAY {
            campaign.rivals[0].world.step();
        }
        player.declare_war(tag);
        campaign.pace.quiet = 0;
        let struck = (0..60).any(|_| {
            with_a_chapel(&mut campaign.rivals[0].world);
            campaign.wrath_of_lords(0, &mut player, &mut |_, _| {});
            player.struck_by() == tag
        });
        assert!(struck);
        let events = player.take_events();
        assert!(events.chunks(4).any(|event| event[0] == game_core::EV_FAITH && event[1] == faith::FA_STRUCK));
        assert!(campaign.pace.quiet > player.tick(), "the others leave the player alone for a while");
    }
}
