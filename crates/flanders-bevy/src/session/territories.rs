//! What the player does with territories (game-core's shires.rs): claims them with an army, settles those the village
//! has grown into, and gives them up. What others hold is known here and not to the rules, so every claim is checked
//! here first, and what is ordered is then the same on every computer.

use bevy::math::Vec2;
use game_core::shires::{self, GOLD, Shire, SETTLED, storming};
use serde_json::json;

use super::Session;
use crate::news::Tone;

/// What a territory brings in a day, in words.
pub(crate) fn pays(shire: &Shire) -> String {
    let (good, amount) = shire.good();
    let name = crate::campaign::RESOURCE_NAMES.get(usize::from(good)).copied().unwrap_or("goods");
    format!("{GOLD} gold and {amount} {name} a day")
}

/// Whether an army can take a territory: how many of its soldiers would fall, or what stands in the way.
type Claim = Result<u32, String>;

impl Session {
    fn shire(&self, j: usize) -> Option<Shire> {
        shires::shires(self.world.map_seed()).list.get(j).cloned()
    }

    fn men_of(&self, army: u32) -> u32 {
        self.army_units(army).map_or(0, |units| units.iter().sum())
    }

    /// Whether the soldiers who hold a territory for this village may be driven off: in a war, and not in a room.
    pub(crate) fn may_take_land_of(&self, tag: i32) -> bool {
        let rival = self.rivals().iter().position(|rival| rival.tag == tag);
        let campaign = self.campaign.as_ref().filter(|_| self.room().is_none());
        campaign.zip(rival).is_some_and(|(campaign, index)| campaign.standing(&self.world, index).at_war)
    }

    /// Whether this army may claim a territory now.
    pub(crate) fn may_claim(&self, j: usize, army: u32) -> Claim {
        let name = self.shire(j).map(|shire| shire.name).unwrap_or_default();
        let Some(taken) = self.world.shire_taken(j).filter(|_| self.world.shire_refusal(j) == -8) else {
            return match self.world.shire_refusal(j) {
                0 => Ok(0),
                -3 => Err(format!("{name} is yours already.")),
                _ => Err(format!("{name} is somebody's home: it cannot be claimed.")),
            };
        };
        let who = self.name_of_tag(taken.tag);
        if self.room().is_some() {
            return Err(format!("{who} holds {name}, and players do not take land from each other."));
        }
        if !self.may_take_land_of(taken.tag) {
            return Err(format!("{who} holds {name}. Only in a war can it be taken."));
        }
        let (need, fallen) = storming(taken.men);
        if self.men_of(army) < need {
            return Err(format!("The soldiers of {who} hold {name}: it takes at least {need} men to drive them off."));
        }
        Ok(fallen)
    }

    /// The army beside a territory's marker claims it.
    pub(super) fn claim_territory(&mut self, army: u32, j: usize) {
        let fallen = match self.may_claim(j, army) {
            Ok(fallen) => fallen,
            Err(text) => return self.tell(text, Tone::Bad),
        };
        let Some(shire) = self.shire(j) else { return };
        let before = self.world.shire_taken(j);
        match self.world.claim_shire(army, fallen) {
            0 => {
                self.record(json!({"op":"shire","kind":1,"idx":army,"x":fallen}));
                let men = self.world.shires_held().last().map_or(0, shires::Held::men);
                let mut text = format!("{} is yours: {men} soldiers stay to hold it. It brings {}.", shire.name, pays(&shire));
                if let Some(before) = before {
                    text = format!("The soldiers of {} are driven off. {text}", self.name_of_tag(before.tag));
                    if let Some(rival) = self.campaign.as_mut().and_then(|c| c.rivals.iter_mut().find(|rival| rival.tag == before.tag)) {
                        rival.world.lose_shire(j);
                    }
                }
                self.hear_of_land();
                self.report(text, Tone::Good);
                self.revision += 1;
            }
            -4 => self.tell("A fight is already on: finish it first.".into(), Tone::Info),
            -5 => self.tell("An army needs at least 2 foot soldiers to hold a territory.".into(), Tone::Bad),
            _ => {}
        }
    }

    /// Tells the village anew what the others hold.
    fn hear_of_land(&mut self) {
        if let Some(campaign) = &self.campaign {
            campaign.borders(&mut self.world);
        }
    }

    /// The village settles the territories it has grown into, and leaves those that somebody else took first.
    pub(crate) fn tend_territories(&mut self) {
        if !self.is_village() || self.is_replay() {
            return;
        }
        for j in self.world.shires_to_yield(self.my_tag()) {
            let holder = self.world.shire_taken(j).map(|taken| self.name_of_tag(taken.tag)).unwrap_or_default();
            if self.world.leave_shire(j, false) >= 0 {
                self.record(json!({"op":"shire","kind":3,"idx":j}));
                let name = self.shire(j).map(|shire| shire.name).unwrap_or_default();
                self.report(format!("{holder} was in {name} before us. The territory is theirs."), Tone::Info);
            }
        }
        for j in self.world.shires_to_settle() {
            if self.world.settle_shire(j) == 0 {
                self.record(json!({"op":"shire","kind":2,"idx":j}));
                if let Some(shire) = self.shire(j) {
                    let text = format!("Your village has grown into {}: the territory is yours. It brings {}.", shire.name, pays(&shire));
                    self.report(text, Tone::Good);
                }
            }
        }
    }

    /// Chooses a territory for its page; false where somebody lives.
    pub(crate) fn choose_territory(&mut self, j: usize) -> bool {
        let Some(at) = self.shire(j).map(|shire| Vec2::new(shire.x, shire.y)) else { return false };
        let known = crate::territories::place(&self.world, at, 1.0).is_some();
        if known {
            self.select_place(at);
        }
        known
    }

    /// Calls the soldiers in the chosen territory home; it stays the village's own where enough of it is built there.
    pub(crate) fn leave_territory(&mut self) {
        let Some(j) = self.selected_place().filter(|place| place.kind == crate::territories::KIND).map(|place| place.index as usize) else {
            return;
        };
        let name = self.shire(j).map(|shire| shire.name).unwrap_or_default();
        let keep = self.world.built_in_shire(j) >= SETTLED;
        let text = match self.world.leave_shire(j, keep) {
            1 => format!("The soldiers come home from {name}. It stays yours: your people live there."),
            0 => format!("{name} is given up, and its soldiers come home."),
            _ => return,
        };
        self.record(json!({"op":"shire","kind":if keep { 4 } else { 3 },"idx":j}));
        self.tell(text, Tone::Good);
        self.revision += 1;
    }

    /// Takes what happened to territories out of the village's events, and tells it with their names.
    pub(super) fn hear_of_territories(&mut self, events: &mut Vec<i32>) {
        let mut others = Vec::with_capacity(events.len());
        for event in events.chunks_exact(4) {
            if event[0] != game_core::EV_SHIRE {
                others.extend_from_slice(event);
                continue;
            }
            let name = self.shire(event[2] as usize).map(|shire| shire.name).unwrap_or_default();
            let text = match event[1] {
                shires::SHIRE_LAPSED => format!("Too little of your village is left in {name}: the territory is nobody's again."),
                shires::SHIRE_ATTACKED => format!("Outlaws attacked your soldiers in {name}: half of them fell."),
                shires::SHIRE_DESERTED => format!("There is nothing to eat: a soldier in {name} has walked off."),
                _ => format!("You have lost {name}: none of its soldiers are left."),
            };
            self.report(text, Tone::Bad);
        }
        *events = others;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::campaign::Campaign;
    use game_core::World;

    /// The marker nearest to the hall that this village may claim, now seen, and where it stands.
    fn nearest_free(world: &mut World) -> (usize, Vec2) {
        let hall = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
        let map = shires::shires(world.map_seed());
        let at = |j: usize| Vec2::new(map.list[j].x, map.list[j].y);
        let free = (0..map.list.len()).filter(|j| world.shire_refusal(*j) == 0);
        let j = free.min_by(|a, b| at(*a).distance(hall).total_cmp(&at(*b).distance(hall))).expect("a free territory");
        world.reveal(at(j).x, at(j).y, 60.0);
        (j, at(j))
    }

    #[test]
    fn soldiers_claim_land_and_win_it_in_a_war() {
        let mut world = World::new(1337, 0, 0);
        assert!(world.cheat(2, 0, 30));
        let campaign = Campaign::new(1337, &mut world, "seed-1337", "player");
        campaign.borders(&mut world);
        let (j, at) = nearest_free(&mut world);
        let mut session = Session::new(world, None);
        session.campaign = Some(campaign);
        let army = session.world.det_form(&session.world.army());
        let men = session.men_of(army);
        assert!(men >= 30, "{men}");

        // Sent from the page it marches there, and claims the land when it stands beside the stone.
        session.select_place(at);
        session.send_to_selected_place(army);
        assert!(session.is_visiting(army), "{:?}", session.notes);
        for _ in 0..900 {
            session.step();
            if session.world.holds_shire(j) {
                break;
            }
        }
        assert!(session.world.holds_shire(j), "{:?}", session.notes);
        assert_eq!(session.men_of(army), men - 4);
        assert!(session.notes.iter().any(|note| note.0.contains("is yours: 4 soldiers stay to hold it")), "{:?}", session.notes);
        assert!(crate::territories::place(&session.world, at, 1.0).is_some_and(|place| place.done && place.a == 4));

        // A neighbour holds another with soldiers. In peace it is theirs.
        let (tag, k, there) = {
            let rival = &mut session.campaign.as_mut().unwrap().rivals[0];
            assert!(rival.world.cheat(2, 0, 10));
            let (k, there) = nearest_free(&mut rival.world);
            let id = rival.world.det_form(&[10, 0, 0, 0, 0, 0]);
            assert_eq!(rival.world.det_march(id, there.x, there.y, false, 0.0, 0.0), 0);
            for _ in 0..900 {
                rival.world.step();
                if rival.world.claim_shire(id, 0) == 0 {
                    break;
                }
            }
            assert!(rival.world.holds_shire(k));
            (rival.tag, k, there)
        };
        session.world.reveal(there.x, there.y, 60.0);
        session.hear_of_land();
        assert!(session.may_claim(k, army).unwrap_err().contains("Only in a war"));

        // In a war enough soldiers drive them off.
        session.world.declare_war(tag);
        assert_eq!(session.may_claim(k, army), Ok(2));
        assert_eq!(session.world.det_march(army, there.x, there.y, false, 0.0, 0.0), 0);
        for _ in 0..1500 {
            session.world.step();
            let near = session.world.det_flat().chunks_exact(17).any(|a| Vec2::new(a[1], a[2]).distance(there) < 10.0);
            if near {
                break;
            }
        }
        session.claim_territory(army, k);
        assert!(session.world.holds_shire(k), "{:?}", session.notes.last());
        assert!(!session.campaign.as_ref().unwrap().rivals[0].world.holds_shire(k), "it is no longer theirs");
        assert_eq!(session.men_of(army), men - 4 - 2 - 4);

        // The soldiers come home when it is given up.
        let before = session.world.army().iter().sum::<u32>();
        session.select_place(there);
        session.leave_territory();
        assert!(!session.world.holds_shire(k));
        assert_eq!(session.world.army().iter().sum::<u32>(), before + 4);
    }
}
