//! Territories that change hands in a war: between the player and the computer lords, and between the players of a room,
//! computer lords included. Whoever is attacked hears of it when the army sets out (`watch_the_borders`).
//!
//! In a room everybody's own game decides about their own land (see peers.rs). An army that attacks a garrison is a deed; the
//! game of whoever holds the territory compares the two, gives the land up or not, and tells. Only then does the army
//! claim it. Until the others see on their copies who holds what, both sides remember what was lost to whom: word of a
//! village as it was before is still on its way.

use game_core::{DAY, World, shires};

use super::*;
use crate::peers::{Deed, Sighting};

/// How long a territory that we lost counts as the victor's before we have seen that they hold it.
const CEDED: u64 = DAY / 4;
/// For how long after our attack a village can fall because of it: as long as it bears the grudge, and a little for
/// the way of the letter.
const REMEMBERED: u64 = 62 * DAY;
/// How near to the marker we must see the soldiers who attack a garrison of ours: our copy is some seconds old.
const NEAR: f32 = 60.0;
/// For how long we look out for soldiers who are there, they say, and whom we do not see yet: word of their march comes
/// late over a slow line, or when time goes fast.
const LOOK_OUT: u64 = 100;

/// The soldiers of a village who are in the field near a place.
fn seen_near(world: &World, at: [f32; 2]) -> u32 {
    let field = world.det_flat();
    let armies = field.chunks_exact(17).zip(world.det_ally_flat());
    let near = armies.filter(|(army, ally)| *ally == 0 && (army[1] - at[0]).hypot(army[2] - at[1]) < NEAR);
    near.map(|(army, _)| army[3..8].iter().sum::<f32>() + army[16]).sum::<f32>() as u32
}

/// How many soldiers at a stone are enough against so many men (`shires::storming`).
fn holding(men: u32) -> u32 {
    (0..=men).find(|&there| shires::storming(there).0 > men).unwrap_or(men)
}

/// What the player is told about the land of whoever they brought down.
pub(crate) fn conquered(who: &str, names: &str) -> String {
    format!("You have brought {who} down, and the land is yours: {names}. Its people are in revolt: they want food, gold and soldiers every day until they are calm.")
}

/// Takes from a copy of a village what it lost to us since that copy was made.
pub(super) fn forget_old_claims(world: &mut World, lost: &[(u16, u64)]) {
    for (shire, at) in lost {
        if world.shires_held().iter().any(|held| held.shire == *shire && held.since <= *at) {
            world.lose_shire(usize::from(*shire));
        }
    }
}

/// One entry for each territory, the newest.
fn note(list: &mut Vec<(u16, u64)>, shire: u16, at: u64) {
    list.retain(|(of, _)| *of != shire);
    list.push((shire, at));
}

/// How many soldiers an army of this village has.
fn men_in(world: &World, army: u32) -> u32 {
    let field = world.det_flat();
    field.chunks_exact(17).find(|row| row[0] as u32 == army).map_or(0, |row| (row[3..8].iter().sum::<f32>() + row[16]) as u32)
}

impl Campaign {
    /// Tells the player once of every army that sets out for land of theirs, and with how many soldiers it can be held.
    pub(super) fn watch_the_borders(&mut self, player: &World, say: Say) {
        let ours: Vec<shires::Taken> = player.shires_for_others(self.my_tag).into_iter().filter(|held| !held.lived).collect();
        let map = shires::shires(self.seed);
        let mut coming = Vec::new();
        for index in (0..self.rivals.len()).filter(|_| !ours.is_empty()) {
            if self.rivals[index].is_away() || !self.standing(player, index).may_fight() {
                continue;
            }
            let rival = &self.rivals[index];
            let armies = rival.world.det_flat();
            for (row, ally) in armies.chunks_exact(17).zip(rival.world.det_ally_flat()) {
                let army = row[0] as u32;
                let way = rival.world.det_path(army);
                let Some([x, y, _]) = way.last_chunk().filter(|_| ally == 0 && way.len() > 3) else { continue };
                let Some(held) = map.beside(*x, *y).and_then(|j| ours.iter().find(|held| usize::from(held.shire) == j)) else { continue };
                let march = (rival.tag, army, held.shire);
                if !self.seen_coming.contains(&march) {
                    let (men, there) = (men_in(&rival.world, army), held.men + held.armies);
                    let land = &map.list[usize::from(held.shire)].name;
                    let need = holding(men);
                    if there < need {
                        say(format!("{} sends {men} men to take {land}. You have {there} soldiers there; it takes {need}.", rival.name), Tone::Bad);
                    } else {
                        say(format!("{} sends {men} men to take {land}. Your {there} soldiers there can hold it.", rival.name), Tone::Info);
                    }
                }
                coming.push(march);
            }
        }
        self.seen_coming = coming;
    }

    /// The soldiers of this village attack those who hold a territory of the player's: how many of these fall when they
    /// are driven off, or how many men it would take (0: it cannot be attacked now).
    fn attacked(&self, player: &World, index: usize, shire: u16, men: u32) -> Result<u32, u32> {
        let may_fight = self.standing(player, index).may_fight() && men > 0 && !player.fair_peace();
        let held = player.shires_for_others(self.my_tag).into_iter().find(|held| held.shire == shire && !held.lived);
        let (need, fallen) = held.filter(|_| may_fight).map(|held| held.storming()).ok_or(0u32)?;
        if men < need { Err(need) } else { Ok(fallen) }
    }

    /// The army of a computer lord stands beside the stone of a territory of the player's and attacks. (In a room that
    /// is a deed: see `storm`.)
    pub(super) fn contest(&mut self, index: usize, player: &mut World, army: u32, j: usize, say: Say) {
        let Some(land) = self.name_of(j as u16) else { return };
        let rival = &self.rivals[index];
        if rival.world.stands_at(army) != Some(j) {
            return;
        }
        let (name, men) = (rival.name, men_in(&rival.world, army));
        match self.attacked(player, index, j as u16, men) {
            // (their lord calls the army home himself)
            Err(0) => {}
            Err(_) => say(format!("{name} attacked {land}, but your soldiers stand firm."), Tone::Good),
            Ok(fallen) => {
                player.lose_shire(j);
                self.rivals[index].world.claim_shire(army, fallen);
                self.borders(player);
                say(format!("{name} has driven your soldiers out of {land}: the territory is lost."), Tone::Bad);
            }
        }
    }

    fn name_of(&self, shire: u16) -> Option<String> {
        shires::shires(self.seed).list.get(usize::from(shire)).map(|shire| shire.name.clone())
    }

    /// The land that others won from the player a moment ago, as if they were seen to hold it.
    pub(super) fn ceded(&self, now: u64) -> impl Iterator<Item = shires::Taken> {
        let lords = self.rivals.iter().filter_map(|rival| Some((rival.tag, rival.peer()?)));
        lords.flat_map(move |(tag, peer)| {
            let lately = peer.ceded.iter().filter(move |(_, at)| now < at.saturating_add(CEDED));
            lately.map(move |(shire, _)| shires::Taken {
                shire: *shire,
                tag,
                men: shires::GARRISON,
                armies: 0,
                since: u64::MAX,
                lived: false,
            })
        })
    }

    /// Whether an army of ours is attacking that territory of another player now.
    pub(crate) fn is_storming(&self, j: usize) -> bool {
        self.rivals.iter().filter_map(Rival::peer).any(|peer| peer.storms.iter().any(|storm| usize::from(storm.shire) == j))
    }

    /// Whether this army of ours waits for how its attack on another player's land ends.
    pub(crate) fn attacks_land(&self, army: u32) -> bool {
        self.rivals.iter().filter_map(Rival::peer).any(|peer| peer.storms.iter().any(|storm| storm.army == army))
    }

    /// The army beside the marker of a territory attacks the soldiers of another player there. False if it is not
    /// there, if somebody fights there already, or if `tag` is no player who is here.
    pub(crate) fn storm(&mut self, player: &World, army: u32, j: usize, tag: i32) -> bool {
        if player.stands_at(army) != Some(j) || self.is_storming(j) {
            return false;
        }
        let men = men_in(player, army);
        let rival = self.rivals.iter_mut().find(|rival| rival.tag == tag);
        let Some(peer) = rival.and_then(Rival::peer_mut).filter(|peer| peer.here) else { return false };
        peer.storm(j as u16, army, men);
        true
    }

    /// Another player's army attacks a territory of ours.
    pub(super) fn stormed(&mut self, player: &mut World, index: usize, shire: u16, men: u32, say: Say) {
        self.meet_attack(player, index, Sighting { shire, men, until: player.tick() + LOOK_OUT }, say);
    }

    /// Looks again for the soldiers who attack a territory of ours, and whom we did not see yet.
    pub(super) fn look_out(&mut self, player: &mut World, say: Say) {
        for index in 0..self.rivals.len() {
            let waiting = self.rivals[index].peer_mut().map(|peer| std::mem::take(&mut peer.sightings));
            for sighting in waiting.into_iter().flatten() {
                self.meet_attack(player, index, sighting, say);
            }
        }
    }

    fn meet_attack(&mut self, player: &mut World, index: usize, sighting: Sighting, say: Say) {
        let (name, now) = (self.rivals[index].name, player.tick());
        let Sighting { shire, men: said, until } = sighting;
        let Some(land) = shires::shires(self.seed).list.get(usize::from(shire)).cloned() else { return };
        // (they say how many there are, and we see for ourselves)
        let men = said.min(seen_near(&self.rivals[index].world, [land.x, land.y]));
        let (land, outcome) = (land.name, self.attacked(player, index, shire, men));
        let more = outcome.is_err() && men < said && now < until && self.attacked(player, index, shire, said).is_ok();
        let Some(peer) = self.rivals[index].peer_mut() else { return };
        if more && peer.here {
            peer.sightings.retain(|other| other.shire != shire);
            peer.sightings.push(sighting);
            return;
        }
        let fallen = match outcome {
            Ok(fallen) => fallen,
            Err(need) => {
                peer.mail.send(Deed::Withstood { shire, need });
                if need > 0 {
                    say(format!("{name} attacked {land}, but your soldiers stand firm."), Tone::Good);
                }
                return;
            }
        };
        player.lose_shire(usize::from(shire));
        note(&mut peer.ceded, shire, now);
        peer.mail.send(Deed::Driven { shire, fallen, at: now });
        say(format!("{name} has driven your soldiers out of {land}: the territory is lost."), Tone::Bad);
        self.borders(player);
    }

    /// They lost a territory to our army.
    pub(super) fn took(&mut self, player: &mut World, index: usize, shire: u16, fallen: u32, at: u64, say: Say) {
        let j = usize::from(shire);
        let Some(land) = shires::shires(self.seed).list.get(j).cloned() else { return };
        let rival = &mut self.rivals[index];
        let name = rival.name;
        rival.world.lose_shire(j);
        let Some(peer) = rival.peer_mut() else { return };
        note(&mut peer.lost, shire, at);
        let fallen = fallen.min(shires::storming(shires::GARRISON).1);
        // (nobody waits for it when our game went back to a save from before the attack: the army is whole then)
        let Some(army) = peer.storm_over(shire) else { return };
        self.borders(player);
        if player.stands_at(army) == Some(j) && player.claim_shire(army, fallen) == 0 {
            let men = player.shires_held().last().map_or(0, shires::Held::men);
            let pays = crate::session::pays(&land);
            say(format!("The soldiers of {name} are driven off. {} is yours: {men} soldiers stay to hold it. It brings {pays}.", land.name), Tone::Good);
        } else {
            say(format!("The soldiers of {name} are driven off, but none of yours stayed in {}: it is nobody's.", land.name), Tone::Info);
        }
    }

    /// They still hold the territory that our army attacked.
    pub(super) fn withstood(&mut self, player: &World, index: usize, shire: u16, need: u32, say: Say) {
        let Some(land) = self.name_of(shire) else { return };
        let rival = &mut self.rivals[index];
        let name = rival.name;
        if rival.peer_mut().and_then(|peer| peer.storm_over(shire)).is_none() || player.holds_shire(usize::from(shire)) {
            return;
        }
        say(
            match need {
                0 => format!("{land} cannot be taken from {name} now."),
                _ => format!("The soldiers of {name} hold {land}: it takes at least {need} men to drive them off."),
            },
            Tone::Bad,
        );
    }

    /// Looks whether our own village is lost (`fallen`), now and then. After some days its land goes to whoever
    /// attacked it last, but for the territory of its hall: there it can begin again.
    pub(crate) fn fall(&mut self, player: &mut World, fallen: bool, say: Say) {
        let now = player.tick();
        let Some(room) = &mut self.room else { return };
        if !fallen {
            (room.failing, room.beaten) = (None, false);
            return;
        }
        let since = *room.failing.get_or_insert(now);
        if room.beaten || now < since + crate::ending::GRACE || player.battle_active() {
            return;
        }
        let victors = self.rivals.iter().enumerate().filter_map(|(at, rival)| Some((grudge(player, rival.tag)?, at)));
        let Some((_, victor)) = victors.max() else { return };
        let land: Vec<u16> = player.shires_held().iter().map(|held| held.shire).collect();
        if land.is_empty() {
            return;
        }
        let names: Vec<String> = land.iter().filter_map(|shire| self.name_of(*shire)).collect();
        let name = self.rivals[victor].name;
        let Some(peer) = self.rivals[victor].peer_mut() else { return };
        for shire in &land {
            player.lose_shire(usize::from(*shire));
            note(&mut peer.ceded, *shire, now);
        }
        peer.mail.send(Deed::Beaten { shires: land, at: now });
        if let Some(room) = &mut self.room {
            room.beaten = true;
        }
        say(format!("{name} has brought your village down and takes your land: {}. Only the land around your hall is still yours.", names.join(", ")), Tone::Bad);
        self.borders(player);
    }

    /// We brought them down: their land is ours, and its people rise.
    pub(super) fn inherits(&mut self, player: &mut World, index: usize, land: &[u16], at: u64, say: Say) {
        let rival = &mut self.rivals[index];
        let name = rival.name;
        let mut theirs: Vec<u16> = rival.world.shires_held().iter().map(|held| held.shire).collect();
        let Some(peer) = rival.peer_mut() else { return };
        if peer.struck.take().is_none_or(|then| player.tick().saturating_sub(then) > REMEMBERED) {
            return;
        }
        // (only what we have seen them hold)
        theirs.extend(&peer.had);
        let land: Vec<u16> = land.iter().copied().filter(|shire| theirs.contains(shire)).collect();
        for shire in &land {
            rival.world.lose_shire(usize::from(*shire));
        }
        let Some(peer) = rival.peer_mut() else { return };
        for shire in &land {
            note(&mut peer.lost, *shire, at);
        }
        self.borders(player);
        let won: Vec<String> = land
            .into_iter()
            .filter(|shire| player.shire_taken(usize::from(*shire)).is_none() && player.conquer_shire(usize::from(*shire)) == 0)
            .filter_map(|shire| self.name_of(shire))
            .collect();
        if !won.is_empty() {
            say(conquered(name, &won.join(", ")), Tone::Good);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::players::tests::{Side, at_war, play, talk};
    use super::*;

    /// The free territory that is the shortest way for both of them.
    fn between(a: &mut Side, b: &mut Side) -> (usize, [f32; 2]) {
        let (a, b) = (&mut a.world, &mut b.world);
        let homes = [(a.origin_x() as f32, a.origin_y() as f32), (b.origin_x() as f32, b.origin_y() as f32)];
        let map = shires::shires(a.map_seed());
        let way = |j: usize| homes.iter().map(|home| (map.list[j].x - home.0).hypot(map.list[j].y - home.1)).fold(0.0, f32::max);
        let free = (0..map.list.len()).filter(|&j| a.shire_refusal(j) == 0 && b.shire_refusal(j) == 0);
        let j = free.min_by(|&one, &other| way(one).total_cmp(&way(other))).expect("a free territory");
        let at = [map.list[j].x, map.list[j].y];
        a.reveal(at[0], at[1], 60.0);
        b.reveal(at[0], at[1], 60.0);
        (j, at)
    }

    /// The second one holds a territory with four soldiers, with `stay` more beside them, and the army of the first
    /// stands there too.
    fn before_the_garrison(stay: u32) -> (Side, Side, u32, usize) {
        let (mut a, mut b, army) = at_war(30);
        let (j, at) = between(&mut a, &mut b);
        assert!(b.world.cheat(2, 0, 4 + stay as i32));
        let theirs = b.world.det_form(&[4 + stay, 0, 0, 0, 0, 0]);
        assert_eq!(b.world.det_march(theirs, at[0], at[1], false, 0.0, 0.0), 0);
        play(&mut a, &mut b, 2400, "a claim", |_, b| b.world.claim_shire(theirs, 0) == 0);
        assert_eq!(a.world.det_march(army, at[0], at[1], false, 0.0, 0.0), 0);
        play(&mut a, &mut b, 2400, "the march", |a, _| a.world.stands_at(army) == Some(j));
        play(&mut a, &mut b, 20, "word of it", |a, _| a.world.shire_taken(j).is_some_and(|taken| taken.men == 4));
        (a, b, army, j)
    }

    fn men(world: &World, army: u32) -> f32 {
        let field = world.det_flat();
        field.chunks_exact(17).find(|row| row[0] as u32 == army).map_or(0.0, |row| row[3..8].iter().sum())
    }

    #[test]
    fn land_taken_from_another_player_changes_hands_in_both_games() {
        let (mut a, mut b, army, j) = before_the_garrison(0);
        let (ada, bob, before) = (a.tag(), b.tag(), men(&a.world, army));
        // (what Bob's village looked like before; it is still on its way when the fight is over)
        let old = b.world.snapshot();
        assert!(a.campaign.storm(&a.world, army, j, bob));
        assert!(!a.campaign.storm(&a.world, army, j, bob), "once is enough");
        // It goes on after Ada's game was closed and opened again.
        a.restart();
        play(&mut a, &mut b, 40, "the fight", |a, _| a.world.holds_shire(j));
        assert!(!b.world.holds_shire(j) && !a.campaign.is_storming(j));
        assert_eq!(men(&a.world, army), before - 2.0 - 4.0);
        assert!(a.heard("The soldiers of Bob are driven off") && b.heard("Ada has driven your soldiers out of"));
        let hello = b.hello();
        a.campaign.village_came(&mut a.world, b.id, &hello, game_core::world_restore(&old).unwrap(), &mut |_, _| {}).unwrap();
        a.campaign.borders(&mut a.world);
        assert!(a.world.shires_to_yield(ada).is_empty(), "old news takes nothing back");
        // Bob knows whose it is, also before he sees Ada's village as it is now.
        assert_eq!(b.world.shire_taken(j).map(|taken| taken.tag), Some(ada));
        play(&mut a, &mut b, 200, "a while", |a, _| a.world.shires_held()[0].since + 100 < a.world.tick());
        assert_eq!(b.world.shire_taken(j).map(|taken| (taken.tag, taken.men)), Some((ada, 4)));
        assert!(a.world.shires_to_yield(ada).is_empty() && b.world.shires_to_yield(bob).is_empty());
        assert!(a.world.shire_taken(j).is_none());
    }

    #[test]
    fn land_is_kept_by_enough_soldiers_in_peace_and_while_its_player_is_away() {
        let (mut a, mut b, army, j) = before_the_garrison(40);
        let (ada, bob, before) = (a.tag(), b.tag(), men(&a.world, army));
        // Bob's army stands beside the stone with the garrison.
        assert_eq!(a.world.shire_taken(j).map(|taken| taken.storming()), Some((90, 2)));
        assert!(a.campaign.storm(&a.world, army, j, bob));
        play(&mut a, &mut b, 40, "the answer", |a, _| !a.campaign.is_storming(j));
        assert!(a.heard("it takes at least 90 men") && b.heard("your soldiers stand firm"), "{:?} {:?}", a.said, b.said);
        assert!(b.world.holds_shire(j) && men(&a.world, army) == before);
        // Nor does it help to say that there are more than Bob can see.
        a.campaign.rivals[0].peer_mut().unwrap().storm(j as u16, army, 5000);
        play(&mut a, &mut b, 40 + LOOK_OUT as u32, "the answer", |a, _| !a.campaign.is_storming(j));
        assert!(b.world.holds_shire(j));
        // Peace was made while the order was on its way.
        assert!(b.world.treaty_set(ada, JK_PEACE as u8, 30));
        assert!(a.campaign.storm(&a.world, army, j, bob));
        play(&mut a, &mut b, 40, "the answer", |a, _| !a.campaign.is_storming(j));
        assert!(b.world.holds_shire(j) && a.heard("cannot be taken from Bob now"));
        // Whoever left is left alone, and an attack they never heard of does not wait for them.
        b.world.treaty_end(ada, JK_PEACE as u8);
        assert!(a.campaign.storm(&a.world, army, j, bob));
        a.campaign.left(&a.world, "bob", &mut |_, _| {});
        assert!(!a.campaign.is_storming(j) && !a.campaign.storm(&a.world, army, j, bob));
        talk(&mut a, &mut b, true);
        assert!(b.world.holds_shire(j) && !b.heard("driven your soldiers out"));
    }

    #[test]
    fn an_attack_waits_until_the_other_game_sees_the_soldiers() {
        let (mut a, mut b, army, j) = before_the_garrison(0);
        let (bob, a_home) = (b.tag(), (a.world.origin_x(), a.world.origin_y()));
        // Bob's view of Ada's village is an old one, without her army.
        let blind = |b: &mut Side| b.campaign.rivals[0].world = World::new(b.world.map_seed(), a_home.0, a_home.1).into();
        blind(&mut b);
        assert!(a.campaign.storm(&a.world, army, j, bob));
        talk(&mut a, &mut b, false);
        // (it outlives his closing and opening the game)
        b.restart();
        blind(&mut b);
        talk(&mut a, &mut b, false);
        assert!(b.world.holds_shire(j) && a.campaign.is_storming(j) && !a.heard("cannot be taken"), "{:?}", a.said);
        play(&mut a, &mut b, 40, "the fight", |a, _| a.world.holds_shire(j));
        assert!(!b.world.holds_shire(j) && !a.campaign.is_storming(j));
    }

    #[test]
    fn whoever_brings_a_player_down_gets_the_land_but_not_the_hall() {
        let (mut a, mut b, army) = at_war(20);
        let (j, at) = between(&mut a, &mut b);
        assert!(b.world.cheat(2, 0, 4));
        let theirs = b.world.det_form(&[4, 0, 0, 0, 0, 0]);
        assert_eq!(b.world.det_march(theirs, at[0], at[1], false, 0.0, 0.0), 0);
        play(&mut a, &mut b, 2400, "a claim", |_, b| b.world.claim_shire(theirs, 0) == 0);
        let home = b.world.home_shire().unwrap();
        let days = |a: &mut Side, b: &mut Side| {
            play(a, b, 3 * DAY as u32, "some days", |_, b| {
                b.campaign.fall(&mut b.world, true, &mut |text, _| b.said.push(text));
                b.world.tick().is_multiple_of(3 * DAY) || !b.world.holds_shire(j)
            });
        };
        // Nobody attacked him: he keeps what he has, and cannot give it away with a revolt in it.
        days(&mut a, &mut b);
        assert!(b.world.holds_shire(j));
        let free = (0..80).find(|&k| a.world.shire_refusal(k) == 0).unwrap();
        b.campaign.rivals[0].peer_mut().unwrap().mail.send(Deed::Beaten { shires: vec![free as u16], at: 1 });
        play(&mut a, &mut b, 20, "a lie", |a, b| a.world.tick() > 0 && b.world.tick().is_multiple_of(10));
        talk(&mut a, &mut b, false);
        assert!(!a.world.holds_shire(free) && !a.heard("You have brought"));
        a.campaign.attack(&mut a.world, army, 0).unwrap();
        play(&mut a, &mut b, 2400, "a battle", |_, b| b.world.battle_active());
        play(&mut a, &mut b, 4000, "the end of it", |_, b| !b.world.battle_active());
        days(&mut a, &mut b);
        assert!(!b.world.holds_shire(j) && b.world.holds_shire(home));
        play(&mut a, &mut b, 40, "word of it", |a, _| a.world.holds_shire(j));
        assert!(a.world.revolt(j).is_some() && !a.world.holds_shire(home));
        assert!(a.heard("You have brought Bob down") && b.heard("Ada has brought your village down"));
        play(&mut a, &mut b, 100, "a while", |_, b| b.world.shire_taken(j).is_some_and(|taken| taken.since < u64::MAX));
        assert!(a.world.shires_to_yield(a.tag()).is_empty());
    }
}
