//! The siege of the royal city from the player's village (main.ts `stepRoyal`, `marchOnCrown`, `checkCrownArrivals`, `crownGoIn`, `onRoyalReport`, `endSiege`).
//! The royal city is a world of its own that steps with the village: an army that goes against it fights there, one ring at a time.

use game_core::World;

use crate::{campaign::Say, news::Tone};

/// The contingent tag of soldiers fighting at the royal city.
const SIEGE_TAG: i32 = -2;
pub const STAGE_NAMES: [&str; 7] = [
    "the outer bridge wall",
    "the inner bridge wall",
    "the bridge-head fort",
    "the outer wall",
    "the inner wall",
    "the castle",
    "the keep",
];
const RANSOM_TEXT: &str = "3000 coin, 2000 grain, 600 iron, 800 stone and 200 tools, by cart";

pub struct RoyalSiege {
    pub world: World,
    /// Field armies marching on the city: they go in when they stop before the ring in front.
    marching: Vec<u32>,
    grace: u32,
    report_seq: i32,
    road: Vec<f32>,
    /// The besieging player's tag.
    mine: i32,
}

/// What the player chose when the keep fell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Ransom,
    Crown,
}

impl RoyalSiege {
    pub fn new(seed: u64, player: &World, mine: i32) -> Self {
        let mut world = World::new_royal_city(seed);
        if player.crown_is_king() {
            world.royal_set_king(mine);
        }
        Self::with_world(seed, world, mine)
    }

    pub fn with_world(seed: u64, world: World, mine: i32) -> Self {
        let report_seq = world.last_report().first().copied().unwrap_or(-1);
        Self {
            world,
            marching: Vec::new(),
            grace: 0,
            report_seq,
            road: World::royal_road_flat(seed),
            mine,
        }
    }

    /// Whether the city is untouched, so it need not be saved (main.ts `saveRoyal`).
    pub fn pristine(&self) -> bool {
        let st = self.world.royal_status();
        !self.world.battle_active()
            && st.len() >= 30
            && st[0] == 0
            && st[3] == st[4]
            && (0..7).all(|i| st[16 + i] == st[23 + i])
            && st[11] == 0
            && st[12] == 0
    }

    pub fn marching(&self) -> &[u32] {
        &self.marching
    }

    pub fn set_marching(&mut self, armies: Vec<u32>) {
        self.marching = armies;
    }

    /// [camp, road]: an army of the player's camps before the ring in front, or stands on the king's road.
    fn camp_road(&self, player: &World) -> (bool, bool) {
        let limits = World::royal_limits();
        let front = self.world.royal_front(-1);
        let (mut camp, mut on_road) = (false, false);
        for army in player.det_flat().chunks_exact(17) {
            let (x, z) = (army[1], army[2]);
            if (x - front[0]).hypot(z - front[1]) < limits[0] {
                camp = true;
            }
            if !on_road && x > 1000.0 {
                on_road = self.road.windows(4).step_by(2).any(|w| {
                    let (ax, az, dx, dz) = (w[0], w[1], w[2] - w[0], w[3] - w[1]);
                    let l2 = (dx * dx + dz * dz).max(f32::EPSILON);
                    let t = (((x - ax) * dx + (z - az) * dz) / l2).clamp(0.0, 1.0);
                    (ax + dx * t - x).hypot(az + dz * t - z) < limits[1]
                });
            }
        }
        (camp, on_road)
    }

    /// One tick of the royal city with the village's.
    pub fn step(&mut self, player: &mut World, say: Say) {
        let mine = self.mine;
        let (camp, road) = self.camp_road(player);
        self.world.royal_watch(camp, road);
        self.world.royal_step();
        self.world.take_events();
        self.arrivals(player, say);
        self.report(player, camp, say);
        let fighting = self.world.battle_active();
        if player.loyalist_round() != 0 {
            return;
        }
        if self.world.royal_holder() == -1 {
            self.grace = 0;
            if !player.crown_siege_open() {
                self.world
                    .royal_resolve(if player.crown_is_king() { 2 } else { 1 }, mine);
            }
        } else if player.crown_siege_open() && !fighting && !camp && self.marching.is_empty() {
            self.grace += 1;
            if self.grace > 30 {
                self.end(player, 0, say);
            }
        } else {
            self.grace = 0;
        }
    }

    /// The king is captive and waits for the player's choice.
    pub fn awaiting_choice(&self, player: &World) -> bool {
        self.world.royal_holder() == -1 && player.crown_siege_open()
    }

    pub fn choose(
        &mut self,
        player: &mut World,
        outcome: Outcome,
        say: Say,
    ) -> Result<String, String> {
        if !self.awaiting_choice(player) {
            return Err("The king is not your prisoner.".into());
        }
        let kind = match outcome {
            Outcome::Ransom => 1,
            Outcome::Crown => 2,
        };
        if self.end(player, kind, say) {
            Ok(match outcome {
                Outcome::Ransom => format!(
                    "The king pays his ransom: {RANSOM_TEXT}. The Crown is restored: it asks nothing of you for a year."
                ),
                Outcome::Crown => "You take the crown: your village rules the realm, and the royal city pays you its income every day.".into(),
            })
        } else {
            Err("The siege cannot end that way now.".into())
        }
    }

    /// Armies that reached the ring in front go in; one that stopped elsewhere forgets the errand (main.ts `checkCrownArrivals`).
    fn arrivals(&mut self, player: &mut World, say: Say) {
        if self.marching.is_empty() {
            return;
        }
        let front = self.world.royal_front(-1);
        let armies = player.det_flat();
        for id in self.marching.clone() {
            let Some(army) = armies.chunks_exact(17).find(|a| a[0] as u32 == id) else {
                self.marching.retain(|&m| m != id);
                continue;
            };
            let state = army[8] as i32;
            if state != 0 && state != 5 {
                continue;
            }
            if (army[1] - front[0]).hypot(army[2] - front[1]) > 40.0 {
                self.marching.retain(|&m| m != id);
                say(
                    format!("Army {id} stopped short of the royal city."),
                    Tone::Info,
                );
                continue;
            }
            if player.battle_active() {
                continue;
            }
            self.marching.retain(|&m| m != id);
            self.go_in(player, id, say);
        }
    }

    /// Field army `id` goes in against the ring in front (main.ts `crownGoIn`).
    fn go_in(&mut self, player: &mut World, id: u32, say: Say) {
        if self.world.royal_holder() != 0 {
            return;
        }
        let units = player.crown_assault(id);
        if !units.iter().any(|&n| n > 0) {
            return;
        }
        let kit = player.army_kit(&units, self.world.stone_walls());
        let code = self.world.royal_assault_with(&units, self.mine, kit);
        if code < 0 {
            player.kit_back(kit);
            player.return_refused_army_from(SIEGE_TAG, &units);
            say(
                if code == -2 {
                    "The royal city has no king to fight for now.".into()
                } else {
                    "The royal city cannot be attacked just now. Your army comes home.".into()
                },
                Tone::Info,
            );
        } else if code == 1 {
            say(
                "More of your soldiers join the assault on the royal city.".into(),
                Tone::Good,
            );
        } else {
            let stage = self.world.royal_status()[0] as usize;
            say(
                format!(
                    "Your army storms {}!",
                    STAGE_NAMES.get(stage).copied().unwrap_or("the royal city")
                ),
                Tone::Good,
            );
        }
    }

    /// The assault is over: the survivors come home, and the siege goes on, is lost, or the king is taken (main.ts `onRoyalReport`).
    fn report(&mut self, player: &mut World, camp: bool, say: Say) {
        let report = self.world.last_report();
        let Some(&seq) = report.first() else { return };
        if seq == self.report_seq {
            return;
        }
        self.report_seq = seq;
        if report.len() < 12 || report[2] != self.mine {
            return;
        }
        let survivors: Vec<u32> = report[6..12].iter().map(|&n| n.max(0) as u32).collect();
        player.return_army_from(SIEGE_TAG, &survivors, &[]);
        let back: u32 = survivors.iter().sum();
        say(
            format!(
                "The assault on the royal city is over: {back} of your soldiers come home; the Crown lost {} men.",
                report[4]
            ),
            Tone::Info,
        );
        let status = self.world.royal_status();
        if status[1] != 0 {
            say(
                "The keep has fallen: the king is your prisoner. Choose a ransom or the crown in the Realm panel (G), Siege chapter.".into(),
                Tone::Good,
            );
            return;
        }
        if camp || !self.marching.is_empty() {
            say(
                format!(
                    "The assault failed at {}, but your siege camp holds: no repairs while it stands. Send more soldiers.",
                    STAGE_NAMES
                        .get(status[0] as usize)
                        .copied()
                        .unwrap_or("the walls")
                ),
                Tone::Info,
            );
        } else {
            self.end(player, 0, say);
        }
    }

    /// The siege ends: 0 lost, 1 a ransom, 2 the crown (main.ts `endSiege`, single player).
    fn end(&mut self, player: &mut World, outcome: u8, say: Say) -> bool {
        if player.crown_siege_end(outcome) != 0 {
            return false;
        }
        if outcome > 0 {
            self.world
                .royal_resolve(outcome, self.mine);
        } else {
            say(
                "The siege of the royal city is lost. The Crown's punitive army marches on your village.".into(),
                Tone::Bad,
            );
        }
        self.grace = 0;
        true
    }

    /// The selected army marches on the royal city (main.ts `marchOnCrown`). The first call warns; `confirmed` marches.
    pub fn march(
        &mut self,
        player: &mut World,
        army: u32,
        confirmed: bool,
    ) -> Result<String, String> {
        let war = player.crown_war_flat();
        let status = self.world.royal_status();
        if war[8] != 0 {
            return Err("You are the king: the royal city is yours.".into());
        }
        if status[1] != 0 || status[2] != 0 {
            return Err("The royal city has no king to fight for now.".into());
        }
        if player.battle_active() {
            return Err("You cannot march while your own village is under attack.".into());
        }
        if !confirmed && war[0] == 0 {
            return Err(format!(
                "Marching on the royal city is rebellion against your liege. {} The city is fought ring by ring; if the siege fails the Crown's punitive army marches on your village. Press again to march.",
                if war[11] == 1 {
                    "You defied the king first: it is war, not felony."
                } else {
                    "Without a defiance in force it is felony: your honour falls by 25."
                }
            ));
        }
        let front = self.world.royal_front(-1);
        match player.det_march(army, front[0], front[1], false, 0.0, 0.0) {
            0 => {
                if !self.marching.contains(&army) {
                    self.marching.push(army);
                }
                Ok(format!(
                    "Your army marches on the royal city. It storms {} when it arrives.",
                    STAGE_NAMES
                        .get(status[0] as usize)
                        .copied()
                        .unwrap_or("the walls")
                ))
            }
            -3 => Err("Siege engines need infantry to clear a way.".into()),
            -5 => Err("The water is too wide to cross.".into()),
            _ => Err("No route to the royal city.".into()),
        }
    }

    /// The siege for the Realm panel (main.ts `crownWarHtml`).
    pub fn summary(&self, player: &World) -> String {
        let war = player.crown_war_flat();
        let mut lines = Vec::new();
        let round = player.loyalist_round();
        if round != 0 {
            lines.push(format!(
                "Royalist resistance, wave {round} of 2: defend your village to secure the crown."
            ));
        }
        if war[1] != 0 && round != 0 {
            lines.push(format!(
                "{} loyalists arrive in {} day(s).",
                war[3],
                (war[2] as u64).div_ceil(game_core::DAY).max(1)
            ));
        }
        if war[1] != 0 && round == 0 {
            lines.push(format!(
                "The Crown's punitive army ({} men) reaches you in {} day(s). Pay {} grain, {} iron and {} gold to turn it back.",
                war[3],
                (war[2] as u64).div_ceil(game_core::DAY).max(1),
                war[4],
                war[5],
                war[6]
            ));
        }
        if war[8] != 0 {
            lines.push(
                "You are the king. The Crown asks nothing of you; the royal city pays you its income every day.".into(),
            );
            return lines.join("\n");
        }
        if war[7] != 0 {
            lines.push(format!(
                "The ransomed Crown asks nothing of you for {} more day(s).",
                war[7]
            ));
        }
        let st = self.world.royal_status();
        if st.len() >= 30 {
            let stage = st[0] as usize;
            let where_ = if st[1] != 0 {
                "the keep has fallen: the king is taken".to_string()
            } else {
                format!(
                    "in front: {} ({} of 7), {} of {} men behind its gate",
                    STAGE_NAMES.get(stage).copied().unwrap_or("the keep"),
                    stage + 1,
                    st[16 + stage.min(6)],
                    st[23 + stage.min(6)]
                )
            };
            let mood = match st[5] {
                3 => format!("under assault: {} men on the field, wave {}", st[9], st[10]),
                2 => "under siege: your camp stands before the ring".into(),
                4 => format!(
                    "quiet: repairs begin in {} min unless a camp stands",
                    (st[6] + 29) / 30
                ),
                1 => {
                    let mut works = Vec::new();
                    if st[12] != 0 {
                        works.push(format!("{} damaged works", st[12]));
                    }
                    if st[11] != 0 {
                        works.push(format!("{} in ruins", st[11]));
                    }
                    let works = if works.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", works.join(", "))
                    };
                    format!("repairing{works}, the garrisons refilled from the reserve")
                }
                _ => "whole and fully manned".into(),
            };
            lines.push(format!(
                "The royal city: {where_}. {mood}. Reserve {} of {}{}.",
                st[3],
                st[4],
                if st[7] != 0 { " (your army on the king's road halves its refill)" } else { "" }
            ));
            let behind: Vec<String> = (stage + 1..7)
                .map(|ring| format!("{} {}", STAGE_NAMES[ring], st[16 + ring]))
                .collect();
            if !behind.is_empty() {
                lines.push(format!("Men in the rings behind: {}.", behind.join(", ")));
            }
        }
        if war[0] != 0 {
            lines.push("A siege is open: keep an army camped before the ring in front, or the siege is lost.".into());
        } else if war[9] != 0 {
            lines.push(format!(
                "Your last siege: {} ({} assault(s) in all).",
                ["", "lost", "the king paid a ransom", "you took the crown"]
                    [war[9].clamp(0, 3) as usize],
                war[10]
            ));
        }
        lines.join("\n")
    }
}

/// Pays off the punitive army on the road (the `crown` op, kind 5).
pub fn turn_back(player: &mut World) -> Result<String, String> {
    match player.crown_turn_back() {
        0 => Ok("You pay what is owed and a fine: the punitive army turns back.".into()),
        -6 => Err("Your stores cannot pay the price.".into()),
        _ => Err("No punitive army is on the road.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_royal_city_waits_and_warns_of_rebellion() {
        let seed = 1337;
        let mut player = World::new(seed, 0, 0);
        let mut siege = RoyalSiege::new(seed, &player, crate::campaign::Campaign::local_tag());
        assert!(siege.pristine());
        assert!(!siege.awaiting_choice(&player));
        let warning = siege.march(&mut player, 1, false).unwrap_err();
        assert!(warning.contains("rebellion"), "{warning}");
        let mut said = Vec::new();
        for _ in 0..50 {
            player.step();
            siege.step(&mut player, &mut |text, _| said.push(text));
        }
        assert!(siege.pristine());
        assert!(said.is_empty(), "{said:?}");
        assert!(siege.summary(&player).contains("whole and fully manned"));
        assert!(turn_back(&mut player).is_err());
    }

    #[test]
    #[ignore = "slow: builds the navigation grid and marches to the royal city"]
    fn an_army_storms_the_first_ring() {
        let seed = 1337;
        let sites = crate::campaign::sorted_sites(seed);
        let (x, z) = (sites[0].0.round() as i32, sites[0].1.round() as i32);
        let mut player = World::new(seed, x, z);
        game_core::PreparedNavigation::build(seed).install();
        let mut siege = RoyalSiege::new(seed, &player, crate::campaign::Campaign::local_tag());
        assert!(player.cheat(2, 0, 200));
        assert!(player.cheat(3, 0, 0));
        let army = player.det_form(&[200, 0, 0, 0, 0, 0]);
        assert_ne!(army, 0);
        siege.march(&mut player, army, true).unwrap();
        let mut said = Vec::new();
        for tick in 0..(12 * game_core::DAY) {
            player.step();
            siege.step(&mut player, &mut |text, _| said.push(text));
            if said
                .iter()
                .any(|t| t.starts_with("The assault on the royal city is over"))
            {
                eprintln!("over at tick {tick}");
                break;
            }
        }
        eprintln!("{said:#?}\n{}", siege.summary(&player));
        assert!(
            said.iter().any(|t| t.starts_with("Your army storms")),
            "{said:#?}"
        );
    }
}
