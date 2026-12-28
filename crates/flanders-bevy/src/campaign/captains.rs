//! The captains of the free companies between villages (game-core's mercenaries.rs): each village tells the others which
//! captains it has and what it offers, and whoever pays most has them.

use game_core::{
    World,
    mercenaries::{CAPTAINS, ME},
};

use super::{Campaign, Rival};

/// How often the villages hear of each other's captains.
const LOOK: u64 = 5;

/// Whoever is not there any more has no captains, and wants none.
fn forget_the_gone(world: &mut World, there: impl Fn(i32) -> bool) {
    for k in 0..CAPTAINS {
        let post = world.mercs().posts[k];
        for tag in [post.lord, post.bidder] {
            if tag > 0 && tag != ME && !there(tag) {
                world.captain_let_go(k, tag);
            }
        }
    }
}

impl Campaign {
    /// Every village on this computer hears of the captains of all others. (What other players offer comes with their
    /// village.)
    pub(super) fn captains(&mut self, player: &mut World) {
        if !player.tick().is_multiple_of(LOOK) || !player.captains_open() {
            return;
        }
        let mine = self.my_tag;
        let there = |rival: &Rival| !rival.is_ruin() && !rival.is_away();
        let tags: Vec<i32> = self.rivals.iter().filter(|rival| there(rival)).map(|rival| rival.tag).collect();
        forget_the_gone(player, |tag| tags.contains(&tag));
        for index in 0..self.rivals.len() {
            let (before, rest) = self.rivals.split_at_mut(index);
            let Some((rival, after)) = rest.split_first_mut().filter(|(rival, _)| there(rival) && !rival.is_player()) else { continue };
            player.captains_from(&rival.world, rival.tag, mine);
            let own = rival.tag;
            forget_the_gone(&mut rival.world, |tag| tag == mine || tags.contains(&tag));
            rival.world.captains_from(player, mine, own);
            for other in before.iter().chain(&*after).filter(|other| there(other)) {
                rival.world.captains_from(&other.world, other.tag, own);
            }
        }
    }

    /// What another player has to do with the captains, from their own village as it has just come.
    pub(super) fn hear_of_captains(player: &mut World, theirs: &World, tag: i32, mine: i32) {
        player.captains_from(theirs, tag, mine);
    }

    /// Neighbours who have a captain too, and want one of the player's (for pictures).
    pub(crate) fn show_captains(&mut self, player: &mut World, tags: &[i32]) {
        // (some have one of their own by now)
        for k in [game_core::mercenaries::WHITE, game_core::mercenaries::GENOA, game_core::mercenaries::FERRAN] {
            for rival in self.rivals.iter_mut().filter(|rival| tags.contains(&rival.tag) && !rival.is_player()) {
                rival.world.cheat(3, 0, 0);
                rival.world.cheat(0, 8, 2000);
                while !rival.world.captains_open() {
                    rival.world.step();
                }
                let wage = rival.world.captain_least(k);
                if rival.world.captain_act(1, k as i32, wage) == 0 {
                    break;
                }
            }
            self.captains_now(player);
        }
    }

    fn captains_now(&mut self, player: &mut World) {
        let mine = self.my_tag;
        for rival in &mut self.rivals {
            let own = rival.tag;
            player.captains_from(&rival.world, own, mine);
            rival.world.captains_from(player, mine, own);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::players::tests::{at_war, talk};
    use super::*;
    use game_core::{
        DAY,
        mercenaries::{ANSWER, BOAR, FERRAN, GENOA, NOBODY},
    };

    /// The village on the eleventh day, with much gold, and two lords who do nothing by themselves.
    fn land() -> (World, Campaign) {
        let mut player = World::new(1337, 0, 0);
        let mut campaign = Campaign::new(1337, &mut player, "", "");
        for world in std::iter::once(&mut player).chain(campaign.rivals.iter_mut().map(|rival| &mut *rival.world)) {
            while world.tick() < 10 * DAY {
                world.step();
            }
            world.cheat(3, 0, 0);
            world.cheat(0, 8, 3000);
        }
        (player, campaign)
    }

    fn pass(player: &mut World, campaign: &mut Campaign, ticks: u64) {
        for _ in 0..ticks {
            player.step();
            for rival in &mut campaign.rivals {
                rival.world.step();
            }
            campaign.captains(player);
        }
    }

    #[test]
    fn villages_outbid_each_other_and_a_captain_serves_only_one() {
        let (mut player, mut campaign) = land();
        assert!(campaign.rivals.len() >= 2);
        let tag = campaign.rivals[0].tag;
        let wage = campaign.rivals[0].world.captain_least(BOAR);
        assert_eq!(campaign.rivals[0].world.captain_act(1, BOAR as i32, wage), 0);
        pass(&mut player, &mut campaign, 10);
        assert_eq!(player.mercs().posts[BOAR].lord, tag);
        assert_eq!(campaign.rivals[1].world.mercs().posts[BOAR].lord, tag);
        // the player offers more, and the lord does not answer
        let least = player.captain_least(BOAR);
        assert_eq!(player.captain_act(1, BOAR as i32, least), 0);
        pass(&mut player, &mut campaign, 10);
        assert!(campaign.rivals[0].world.mercs().posts[BOAR].bidder > 0);
        pass(&mut player, &mut campaign, ANSWER + 20);
        assert!(player.has_captain(BOAR));
        let mine = campaign.my_tag;
        assert!(campaign.rivals.iter().all(|rival| rival.world.mercs().posts[BOAR].lord == mine));
        // and now a lord wants the captain, and the player goes higher
        let least = campaign.rivals[1].world.captain_least(BOAR);
        assert_eq!(campaign.rivals[1].world.captain_act(1, BOAR as i32, least), 0);
        pass(&mut player, &mut campaign, 10);
        assert_eq!(player.mercs().posts[BOAR].bidder, campaign.rivals[1].tag);
        assert_eq!(player.captain_act(1, BOAR as i32, player.captain_least(BOAR)), 0);
        pass(&mut player, &mut campaign, ANSWER + 20);
        assert!(player.has_captain(BOAR) && !campaign.rivals[1].world.has_captain(BOAR));
        assert_eq!(player.mercs().kept, 1);
    }

    #[test]
    fn the_picture_shows_a_captain_whom_two_villages_want() {
        let (mut player, mut campaign) = land();
        let tags: Vec<i32> = campaign.rivals.iter().map(|rival| rival.tag).collect();
        assert_eq!(player.captain_act(1, FERRAN as i32, 16), 0);
        campaign.show_captains(&mut player, &tags);
        let posts = player.mercs().posts;
        assert!(posts[1].lord > 0 && posts[2].lord > 0, "{posts:?}");
        assert_eq!((posts[FERRAN].lord, posts[FERRAN].bidder), (ME, tags[1]), "{posts:?}");
    }

    #[test]
    fn whoever_is_gone_has_no_captains() {
        let (mut player, mut campaign) = land();
        let wage = campaign.rivals[0].world.captain_least(GENOA);
        assert_eq!(campaign.rivals[0].world.captain_act(1, GENOA as i32, wage), 0);
        pass(&mut player, &mut campaign, 10);
        assert!(player.mercs().posts[GENOA].lord > 0);
        campaign.rivals.remove(0);
        pass(&mut player, &mut campaign, 10);
        assert_eq!(player.mercs().posts[GENOA].lord, NOBODY);
    }

    #[test]
    fn players_hear_who_has_a_captain_and_what_another_offers() {
        let (mut a, mut b, _) = at_war(5);
        for side in [&mut a, &mut b] {
            while side.world.tick() < 10 * DAY {
                side.world.step();
            }
            side.world.cheat(3, 0, 0);
            side.world.cheat(0, 8, 3000);
        }
        let wage = a.world.captain_least(BOAR);
        assert_eq!(a.world.captain_act(1, BOAR as i32, wage), 0);
        talk(&mut a, &mut b, true);
        let lord = b.world.mercs().posts[BOAR].lord;
        assert!(lord > 0 && lord != ME, "{lord}");
        let least = b.world.captain_least(BOAR);
        assert!(least > wage);
        assert_eq!(b.world.captain_act(1, BOAR as i32, least), 0);
        talk(&mut b, &mut a, true);
        assert_eq!(a.world.mercs().posts[BOAR].bid, least);
        for _ in 0..ANSWER + 2 {
            a.world.step();
            b.world.step();
        }
        talk(&mut b, &mut a, true);
        talk(&mut a, &mut b, true);
        assert!(b.world.has_captain(BOAR) && !a.world.has_captain(BOAR));
    }
}
