//! Hired thieves between villages (game-core's crime.rs): whom the player sends the guild's men to, and whom the computer
//! lords send them to. Another player's own game decides what becomes of theirs (see peers.rs).

use game_core::{
    DAY, World,
    crime::{self, J_FIRE, J_STEAL, Loot, N_JOBS},
};

use super::*;
use crate::peers::Deed;

const SPARED: i32 = -2;

/// How it went, for whoever paid for it: 0 done, 1 the thief was caught, below 0 he never got in.
fn outcome(name: &str, job: u8, how: i32, res: u8, brought: i32) -> (String, Tone) {
    match (how, job) {
        (0, J_STEAL) if brought > 0 => {
            let good = RESOURCE_NAMES.get(usize::from(res)).copied().unwrap_or("goods");
            (format!("The guild brings you {brought} {good} from {name}."), Tone::Good)
        }
        (0, J_STEAL) => (format!("There was nothing worth stealing in {name}."), Tone::Info),
        (0, J_FIRE) => (format!("At night a fire breaks out in {name}."), Tone::Good),
        (0, _) => (format!("The well of {name} is poisoned: people fall ill there."), Tone::Good),
        (1, _) => (format!("Your thief was caught in {name}. They know who paid for it."), Tone::Bad),
        _ => (format!("The guild found no way into {name}."), Tone::Info),
    }
}

impl Campaign {
    /// Whether a hired thief can go to this neighbour, or what stands in the way.
    pub(crate) fn may_rob(&self, player: &World, index: usize) -> Result<(), String> {
        self.stands(index)?;
        let (rival, standing) = (&self.rivals[index], self.standing(player, index));
        let name = rival.name;
        if standing.peace || standing.alliance {
            return Err(format!("You have a treaty with {name}."));
        }
        match rival.world.visit_refusal() {
            0 => Ok(()),
            -1 => Err(format!("{name} is still a young village. The guild leaves it alone until day {}.", crime::YOUNG + 1)),
            _ => Err(format!("{name} is on its guard: thieves were there a few days ago.")),
        }
    }

    /// A thief whom the player has paid for does his job at this neighbour.
    pub(crate) fn rob(&mut self, player: &mut World, index: usize, job: u8, say: Say) {
        let my_tag = self.my_tag;
        let rival = &mut self.rivals[index];
        if let Some(peer) = rival.peer_mut() {
            return peer.mail.send(Deed::Thief { job });
        }
        let Loot { how, res, amount } = rival.world.visited(job, my_tag);
        let brought = player.crime_loot(res, amount);
        let (text, tone) = outcome(rival.name, job, how, res, brought);
        say(text, tone);
    }

    /// A thief whom another player has paid for comes to us; they are told how it went.
    pub(super) fn thief_came(&mut self, player: &mut World, index: usize, job: u8) {
        let standing = self.standing(player, index);
        let rival = &mut self.rivals[index];
        let tag = rival.tag;
        if let Some(peer) = rival.peer_mut().filter(|_| usize::from(job) < N_JOBS) {
            // (a treaty made while he was on his way holds)
            let loot = if standing.peace || standing.alliance { Loot { how: SPARED, res: 0, amount: 0 } } else { player.visited(job, tag) };
            peer.mail.send(Deed::Robbed { job, how: loot.how, res: loot.res, amount: loot.amount });
        }
    }

    pub(super) fn thief_went(&self, player: &mut World, index: usize, job: u8, loot: Loot, say: Say) {
        if usize::from(job) >= N_JOBS {
            return;
        }
        // (no village has more to steal than this: another game is not taken at its word)
        let brought = if loot.how == 0 && job == J_STEAL { player.crime_loot(loot.res, loot.amount.min(600)) } else { 0 };
        let (text, tone) = outcome(self.rivals[index].name, job, loot.how, loot.res, brought);
        say(text, tone);
    }

    /// Once a day a computer lord thinks about whom he would like to have robbed: the one he likes least.
    pub(super) fn thieves_of_lords(&mut self, index: usize, player: &mut World, say: Say) {
        let now = player.tick();
        let rival = &self.rivals[index];
        if rival.world.tick() % DAY != DAY / 2 || rival.is_ruin() || !rival.world.crime().begun {
            return;
        }
        let mut hated: Option<(i32, bool, Option<usize>)> = None;
        let mut think = |feels: i32, at_war: bool, whom: Option<usize>| {
            if hated.is_none_or(|(least, ..)| feels < least) {
                hated = Some((feels, at_war, whom));
            }
        };
        let with_us = self.standing(player, index);
        // (nor is a player robbed who was attacked a moment ago: one trouble at a time)
        if now >= self.pace.quiet && !(with_us.peace || with_us.alliance) && player.visit_refusal() == 0 {
            think(with_us.relation, with_us.may_fight(), None);
        }
        for (at, other) in self.rivals.iter().enumerate() {
            let treaty = [game_core::TREATY_PEACE, game_core::TREATY_ALLIANCE].iter().any(|&kind| rival.world.has_treaty(other.tag, kind));
            if at != index && !other.is_player() && !other.is_ruin() && !treaty && other.world.visit_refusal() == 0 {
                think(rival.world.relation(other.tag), false, Some(at));
            }
        }
        let Some((feels, at_war, whom)) = hated else { return };
        let (my_tag, other_tag) = (self.my_tag, whom.map(|at| self.rivals[at].tag));
        let rival = &mut self.rivals[index];
        let (tag, name) = (rival.tag, rival.name);
        let Lord::Computer(ai) = &mut rival.lord else { return };
        let Some(job) = ai.wants_thieves(&rival.world, feels, at_war) else { return };
        if rival.world.crime_act(3, job.into(), other_tag.unwrap_or(my_tag)) != 0 {
            return;
        }
        match whom {
            // (the village tells itself what happened: `Session::hear_of_crime`)
            None => {
                let loot = player.visited(job, tag);
                self.rivals[index].world.crime_loot(loot.res, loot.amount);
                // (a thief is a small matter: nobody puts off a war for him)
            }
            Some(at) => {
                let other = &mut self.rivals[at];
                let (loot, victim) = (other.world.visited(job, tag), other.name);
                self.rivals[index].world.crime_loot(loot.res, loot.amount);
                // (only a thief who is caught tells who paid for it)
                if loot.how == 1 {
                    say(format!("{victim} has caught a thief who was paid by {name}."), Tone::Info);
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

    fn grown(world: &mut World, days: u64) {
        while world.tick() < days * DAY {
            world.cheat(3, 0, 0);
            world.step();
        }
        world.crime_set(30, 0);
        world.cheat(3, 0, 0);
        world.take_events();
    }

    #[test]
    fn the_player_can_have_a_neighbour_robbed_but_not_a_friend() {
        let mut player = World::new(1337, 0, 0);
        let mut campaign = Campaign::new(1337, &mut player, "flanders", "player");
        assert!(campaign.may_rob(&player, 0).unwrap_err().contains("young"), "a young village is left alone");
        grown(&mut campaign.rivals[0].world, crime::YOUNG);
        assert_eq!(campaign.may_rob(&player, 0), Ok(()));
        let (tag, name) = (campaign.rivals[0].tag, campaign.rivals[0].name);
        grown(&mut player, 8);
        let before = campaign.standing(&player, 0).relation;
        assert_eq!(player.crime_act(3, J_STEAL.into(), tag), 0);
        let said = told(|say| campaign.rob(&mut player, 0, J_STEAL, say));
        assert_eq!(said.len(), 1);
        assert!(said[0].contains(name) && crate::dutch::understands(&said[0]), "{said:?}");
        let caught = said[0].contains("caught");
        assert_eq!(campaign.standing(&player, 0).relation < before, caught, "only a thief who is caught tells who sent him");
        assert!(campaign.may_rob(&player, 0).is_err(), "not twice in a row");
        assert!(player.treaty_set(tag, game_core::TREATY_PEACE, 20) && campaign.may_rob(&player, 0).unwrap_err().contains("treaty"));
    }

    #[test]
    fn a_lord_who_hates_the_player_pays_the_guild() {
        let mut player = World::new(1337, 0, 0);
        let mut campaign = Campaign::new(1337, &mut player, "flanders", "player");
        let tag = campaign.rivals[0].tag;
        grown(&mut player, 20);
        // (there must be something that can burn)
        assert!(player.place(0, 14, 6, 0) >= 0);
        grown(&mut campaign.rivals[0].world, 20);
        for _ in 0..DAY / 2 {
            campaign.rivals[0].world.step();
        }
        player.take_events();
        player.declare_war(tag);
        campaign.pace.quiet = 0;
        let robbed = (0..80).any(|_| {
            campaign.rivals[0].world.cheat(3, 0, 0);
            campaign.rivals[0].world.crime_set(30, 0);
            campaign.thieves_of_lords(0, &mut player, &mut |_, _| {});
            player.visit_refusal() != 0
        });
        assert!(robbed);
        let heard = player.take_events();
        assert!(heard.chunks(4).any(|event| event[0] == game_core::EV_CRIME), "{heard:?}");
        assert_eq!(campaign.pace.quiet, 0, "the wars go on");
    }

    #[test]
    fn every_outcome_is_told_in_dutch_too() {
        for job in 0..N_JOBS as u8 {
            for (how, brought) in [(0, 12), (0, 0), (1, 0), (SPARED, 0)] {
                let (text, _) = outcome("Lord Baldric", job, how, 8, brought);
                assert!(crate::dutch::understands(&text), "{text}");
            }
        }
    }
}
