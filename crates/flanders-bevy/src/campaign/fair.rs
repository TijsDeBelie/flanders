//! The Great Fair between villages (game-core's fair.rs): the lords round the player bid at the player's fair, players
//! in a room hear each other's bids, and while the fair lasts nobody sets out for war.

use game_core::{
    World,
    fair::{LOTS, ME, NOBODY},
};

use super::Campaign;

/// How often the lords look at what is on the block, and how long one waits before he answers a bid.
const LOOK: u64 = 5;
const PAUSE: u64 = 7;

/// What a lord is told, and the player, who wants to send soldiers now.
pub(crate) fn peace_words(world: &World) -> String {
    format!("The peace of the fair holds: no army sets out before day {}.", world.fair_next().until / game_core::DAY + 1)
}

impl Campaign {
    /// Why no army can set out for this neighbour now.
    pub(super) fn keeps_the_peace(&self, player: &World, index: usize) -> Result<(), String> {
        if player.fair_peace() {
            return Err(peace_words(player));
        }
        // (the days of another player do not run with ours)
        match self.rivals.get(index).filter(|rival| rival.is_player() && rival.world.fair_peace()) {
            Some(rival) => Err(format!("{} keeps the peace of the fair now. Wait until it is over.", rival.name)),
            None => Ok(()),
        }
    }

    /// The computer lords bid at the player's fair, and pay for what they have bought there.
    pub(super) fn bidders(&mut self, player: &mut World) {
        let now = player.tick();
        if !now.is_multiple_of(LOOK) {
            return;
        }
        let fair = player.fair().clone();
        for i in (0..LOTS).filter(|&i| fair.sold[i]) {
            if let Some(rival) = self.rivals.iter_mut().find(|rival| rival.tag == fair.bids[i].who && !rival.is_player()) {
                rival.world.fair_guest_buys(fair.no, i, fair.bids[i].price);
            }
        }
        let Some(lot) = player.lot_now() else { return };
        let (bid, next) = (fair.bids[lot.i], player.bid_least());
        // (the merchants begin)
        if bid.who == NOBODY || now < bid.at + PAUSE + (bid.price as u64 / 5) % 7 {
            return;
        }
        let keen = |rival: &&super::Rival| !rival.is_player() && !rival.is_ruin() && rival.tag != bid.who && rival.world.fair_purse(fair.no, lot.i) >= next;
        let willing: Vec<i32> = self.rivals.iter().filter(keen).map(|rival| rival.tag).collect();
        if let Some(&tag) = willing.get(bid.price as usize / 5 % willing.len().max(1)) {
            player.fair_heard(fair.no, lot.i, tag, next, false, false);
        }
    }

    /// What another player bids at the fair, from their own village as it has just come.
    pub(super) fn hear_bids(player: &mut World, theirs: &World, tag: i32, mine: i32) {
        let fair = theirs.fair();
        for (i, bid) in fair.bids.iter().enumerate().filter(|(_, bid)| bid.who == ME) {
            player.fair_heard(fair.no, i, tag, bid.price, fair.sold[i], tag < mine);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::players::tests::{at_war, talk};
    use super::*;
    use game_core::fair::{LOT_TIME, lot_worth};

    #[test]
    fn lords_bid_against_the_player_and_pay_for_what_they_buy() {
        let mut player = World::new(1337, 0, 0);
        let mut campaign = Campaign::new(1337, &mut player, "", "");
        for rival in &mut campaign.rivals {
            rival.world.cheat(3, 0, 0);
        }
        let mut bought = 0;
        for fair in 0..6 {
            player.fair_set(0);
            assert!(fair == 0 || player.fair().no > 1);
            for _ in 0..game_core::fair::FAIR_DAYS * game_core::DAY {
                player.step();
                campaign.bidders(&mut player);
            }
            campaign.bidders(&mut player);
            for (i, bid) in player.fair().bids.iter().enumerate() {
                assert!(player.fair().sold[i] && bid.who != NOBODY, "lot {i} was left over");
                assert!(bid.price <= lot_worth(1337, player.fair().no, i) * 3 / 2 + 20, "{bid:?}");
                bought += u32::from(bid.who > 0);
            }
            for _ in 0..game_core::DAY {
                player.step();
            }
        }
        assert!((3..=20).contains(&bought), "{bought} of 24 lots went to lords");
        let paid = campaign.rivals.iter().any(|rival| rival.world.fair().treasures != 0 || rival.world.army()[3] + rival.world.army()[4] > 0 || rival.world.mason_stays_for() > 0);
        assert!(paid, "somebody has what was sold");
    }

    #[test]
    fn players_hear_each_others_bids_and_only_one_of_them_buys() {
        let (mut a, mut b, army) = at_war(5);
        assert!(a.campaign.keeps_the_peace(&a.world, 0).is_ok());
        for side in [&mut a, &mut b] {
            side.world.fair_set(1);
            side.world.cheat(3, 0, 0);
        }
        assert!(a.campaign.attack(&mut a.world, army, 0).unwrap_err().starts_with("The peace of the fair"));
        let price = a.world.bid_least();
        assert_eq!(a.world.fair_act(1, 0, price), 0);
        assert_eq!(b.world.fair_act(1, 0, price), 0, "both at once");
        talk(&mut a, &mut b, true);
        let leads = [a.world.fair().bids[0].who == ME, b.world.fair().bids[0].who == ME];
        assert_eq!(leads.iter().filter(|&&leads| leads).count(), 1, "{leads:?}");
        let (first, second) = if leads[0] { (&mut a, &mut b) } else { (&mut b, &mut a) };
        // whoever was beaten goes higher, and the other one hears of it
        let gold = second.world.stocks()[8];
        let next = second.world.bid_least();
        assert_eq!(second.world.fair_act(1, 0, next), 0);
        assert_eq!(second.world.stocks()[8], gold - next);
        talk(second, first, true);
        assert!(first.world.fair().bids[0].who > 0 && first.world.fair().bids[0].who != ME);
        for _ in 0..LOT_TIME {
            for side in [&mut *first, &mut *second] {
                side.world.step();
            }
        }
        talk(second, first, true);
        let owners = [&first, &second].map(|side| side.world.fair().sold[0].then(|| side.world.fair().bids[0].who == ME).expect("it is sold"));
        assert!(!(owners[0] && owners[1]), "both have it");
    }

    #[test]
    fn nobody_sets_out_while_the_fair_lasts() {
        let mut player = World::new(1337, 0, 0);
        let campaign = Campaign::new(1337, &mut player, "", "");
        assert!(campaign.keeps_the_peace(&player, 0).is_ok());
        player.fair_set(0);
        let text = campaign.keeps_the_peace(&player, 0).unwrap_err();
        assert!(crate::dutch::understands(&text), "{text}");
        assert!(crate::dutch::understands("Lord Baldric keeps the peace of the fair now. Wait until it is over."));
    }
}
