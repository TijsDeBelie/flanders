//! What the player does with territories (game-core's shires.rs): claims them with an army, settles those the village
//! has grown into, and gives them up. What others hold is known here and not to the rules, so every claim is checked
//! here first, and what is ordered is then the same on every computer. The land of a lord who was brought down comes
//! to the player here too, with its people in revolt.

use bevy::math::Vec2;
use game_core::shires::{self, GOLD, REVOLT_MOST, Shire, SETTLED};
use serde_json::json;

use super::Session;
use crate::{news::Tone, territories};

/// What a territory brings in a day, in words.
pub(crate) fn pays(shire: &Shire) -> String {
    let (good, amount) = shire.good();
    let name = crate::campaign::RESOURCE_NAMES.get(usize::from(good)).copied().unwrap_or("goods");
    format!("{GOLD} gold and {amount} {name} a day")
}

/// What the people in a revolt go without, from its bits (`Revolt::missing`).
pub(crate) fn lacking(missing: u8) -> &'static str {
    ["nothing", "food", "gold", "food and gold", "soldiers", "food and soldiers", "gold and soldiers", "food, gold and soldiers"][usize::from(missing & 7)]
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

    /// Whether the soldiers who hold a territory for this village may be driven off: in a war.
    pub(crate) fn may_take_land_of(&self, tag: i32) -> bool {
        let rival = self.rivals().iter().position(|rival| rival.tag == tag);
        self.campaign.as_ref().zip(rival).is_some_and(|(campaign, index)| campaign.standing(&self.world, index).may_fight())
    }

    /// Whether this is a player who is not in the room now: nobody touches their land meanwhile.
    pub(crate) fn is_away(&self, tag: i32) -> bool {
        self.rivals().iter().any(|rival| rival.tag == tag && rival.is_away())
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
        if self.is_away(taken.tag) {
            return Err(format!("{who} holds {name} and is away: nobody can take it meanwhile."));
        }
        if !self.may_take_land_of(taken.tag) {
            return Err(format!("{who} holds {name}. Only in a war can it be taken."));
        }
        if self.world.fair_peace() {
            return Err(crate::campaign::fair::peace_words(&self.world));
        }
        if self.campaign.as_ref().is_some_and(|campaign| campaign.is_storming(j)) {
            return Err(format!("Your soldiers are fighting for {name} already."));
        }
        let (need, fallen) = taken.storming();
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
        // (another player's game says how it ends: see campaign/land.rs)
        if let Some(theirs) = before.filter(|_| self.room().is_some()) {
            if self.in_room(|room, village, _| room.storm(village, army, j, theirs.tag)) == Some(true) {
                self.report(format!("Your soldiers attack those of {} in {}.", self.name_of_tag(theirs.tag), shire.name), Tone::Info);
            }
            return;
        }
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

    /// The land of lords whom the player has brought down comes to the player, and its people rise.
    pub(super) fn take_conquests(&mut self) {
        let won = self.campaign.as_mut().map(crate::campaign::Campaign::conquests).unwrap_or_default();
        if won.is_empty() || self.is_replay() {
            return;
        }
        self.hear_of_land();
        for (lord, land) in won {
            let mut names = Vec::new();
            for j in land {
                if self.world.shire_taken(j).is_none() && self.world.conquer_shire(j) == 0 {
                    self.record(json!({"op":"shire","kind":5,"idx":j}));
                    names.extend(self.shire(j).map(|shire| shire.name));
                }
            }
            if !names.is_empty() {
                let names = names.join(", ");
                self.report(crate::campaign::land::conquered(lord, &names), Tone::Good);
                self.revision += 1;
            }
        }
    }

    /// Sends food and gold to the people in revolt in the chosen territory, or stops that.
    pub(crate) fn supply_territory(&mut self) {
        let chosen = self.selected_place().filter(|place| place.kind == territories::KIND).map(|place| place.index as usize);
        let Some((j, revolt)) = chosen.and_then(|j| Some((j, self.world.revolt(j)?))) else { return };
        if self.world.supply_shire(j, !revolt.supplied) == 0 {
            self.record(json!({"op":"shire","kind":if revolt.supplied { 7 } else { 6 },"idx":j}));
            self.revision += 1;
        }
    }

    /// Raises a revolt in the nearest territory that has been seen (for pictures).
    pub(crate) fn show_a_revolt(&mut self) {
        let near = territories::nearest(&self.world).and_then(|at| territories::place(&self.world, at, 1.0));
        if let Some(place) = near {
            self.world.conquer_shire(place.index as usize);
        }
    }

    /// Sends so many new soldiers to the nearest territory that is free, or that somebody else holds (for rehearsals).
    pub(crate) fn rehearse_land(&mut self, men: u32, theirs: bool) -> Result<String, String> {
        let map = shires::shires(self.world.map_seed());
        let hall = Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32);
        let wanted = if theirs { -8 } else { 0 };
        let at = |shire: &Shire| Vec2::new(shire.x, shire.y);
        let found = map.list.iter().enumerate().filter(|(j, _)| self.world.shire_refusal(*j) == wanted);
        let Some((j, shire)) = found.min_by(|a, b| at(a.1).distance(hall).total_cmp(&at(b.1).distance(hall))) else {
            return Err("no such land".into());
        };
        self.world.reveal(shire.x, shire.y, 60.0);
        let army = self.conjure_army(men.div_ceil(2));
        self.may_claim(j, army)?;
        self.select_place(at(shire));
        self.send_to_selected_place(army);
        Ok(format!("{} at {} {}", shire.name, shire.x, shire.y))
    }

    /// The six nearest territories are the village's own, each in another state (for pictures).
    pub(crate) fn show_land(&mut self) {
        let map = shires::shires(self.world.map_seed());
        let hall = Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32);
        let mut near: Vec<usize> = (0..map.list.len()).collect();
        near.sort_by(|a, b| {
            let far = |j: usize| Vec2::new(map.list[j].x, map.list[j].y).distance(hall);
            far(*a).total_cmp(&far(*b))
        });
        let near: Vec<usize> = near.into_iter().filter(|&j| self.world.conquer_shire(j) == 0).take(6).collect();
        for &j in near.iter().skip(1) {
            self.world.calm_shire(j, j % 3 * 4);
        }
        for &j in &near {
            self.tell_of_find(j, &map.list[j].name);
        }
        if let [first, second, ..] = near[..] {
            let text = |j: usize, men: u32, there: u32| format!("Count Diederik sends {men} men to take {}. You have {there} soldiers there; it takes 9.", map.list[j].name);
            self.report(text(first, 20, 4), Tone::Bad);
            self.report(format!("Count Diederik attacked {}, but your soldiers stand firm.", map.list[second].name), Tone::Good);
        }
        self.hear_of_land();
    }

    /// The nearest territory that has been seen is the first neighbour's, who is at war with us (for pictures).
    pub(crate) fn show_a_war(&mut self) {
        let near = territories::nearest(&self.world).and_then(|at| territories::place(&self.world, at, 1.0));
        let rival = self.campaign.as_mut().and_then(|campaign| campaign.rivals.first_mut());
        if let Some((place, rival)) = near.zip(rival) {
            rival.world.conquer_shire(place.index as usize);
            self.world.declare_war(rival.tag);
            self.world.lose_shire(place.index as usize);
            self.hear_of_land();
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
        let known = territories::place(&self.world, at, 1.0).is_some();
        if known {
            self.select_place(at);
        }
        known
    }

    /// Calls the soldiers in the chosen territory home; it stays the village's own where enough of it is built there.
    pub(crate) fn leave_territory(&mut self) {
        let Some(j) = self.selected_place().filter(|place| place.kind == territories::KIND).map(|place| place.index as usize) else {
            return;
        };
        let name = self.shire(j).map(|shire| shire.name).unwrap_or_default();
        let revolt = self.world.revolt(j).is_some();
        let keep = self.world.built_in_shire(j) >= SETTLED && !revolt;
        let text = match self.world.leave_shire(j, keep) {
            1 => format!("The soldiers come home from {name}. It stays yours: your people live there."),
            0 if revolt => format!("{name} is given up: its people are free again."),
            0 => format!("{name} is given up, and its soldiers come home."),
            _ => return,
        };
        self.record(json!({"op":"shire","kind":if keep { 4 } else { 3 },"idx":j}));
        self.tell(text, Tone::Good);
        self.revision += 1;
    }

    /// What the first to claim this land found there.
    fn tell_of_find(&mut self, j: usize, name: &str) {
        let text = match shires::find(self.world.map_seed(), j) {
            shires::Find::Coins(n) => format!("Your men dug up a chest beside the stone of {name}: {n} gold."),
            shires::Find::Goods(good, n) => {
                let good = crate::campaign::RESOURCE_NAMES.get(usize::from(good)).copied().unwrap_or("goods");
                format!("Your men found a forgotten store in {name}: {n} {good}.")
            }
            shires::Find::Soldiers(n) => format!("{n} old soldiers in {name} take up their spears again, for you."),
            shires::Find::Map => format!("An old map was hidden in {name}. You know the land around it now."),
            shires::Find::Nothing => return,
        };
        self.report(text, Tone::Good);
    }

    /// Takes what happened to territories out of the village's events, and tells it with their names.
    pub(super) fn hear_of_territories(&mut self, events: &mut Vec<i32>) {
        let mut others = Vec::with_capacity(events.len());
        let mut restless: [Vec<String>; 8] = Default::default();
        for event in events.chunks_exact(4) {
            if event[0] != game_core::EV_SHIRE {
                others.extend_from_slice(event);
                continue;
            }
            let name = self.shire(event[2] as usize).map(|shire| shire.name).unwrap_or_default();
            if event[1] == shires::SHIRE_FOUND {
                self.tell_of_find(event[2] as usize, &name);
                continue;
            }
            if event[1] > shires::SHIRE_RESTLESS {
                restless[(event[1] - shires::SHIRE_RESTLESS) as usize & 7].push(name);
                continue;
            }
            if event[1] == shires::SHIRE_CALM {
                let pays = self.shire(event[2] as usize).map(|shire| pays(&shire)).unwrap_or_default();
                self.report(format!("The people of {name} are calm and loyal to you now. It brings {pays}."), Tone::Good);
                continue;
            }
            let text = match event[1] {
                shires::SHIRE_ROSE => format!("The people of {name} have driven your men out: the territory is lost."),
                shires::SHIRE_LAPSED => format!("Too little of your village is left in {name}: the territory is nobody's again."),
                shires::SHIRE_ATTACKED => format!("Outlaws attacked your soldiers in {name}: half of them fell."),
                shires::SHIRE_DESERTED => format!("There is nothing to eat: a soldier in {name} has walked off."),
                _ => format!("You have lost {name}: none of its soldiers are left."),
            };
            self.report(text, Tone::Bad);
        }
        // (all who lack the same in one message)
        for (missing, names) in restless.iter().enumerate().filter(|(_, names)| !names.is_empty()) {
            let days = self.world.shires_held().iter().map(|held| held.unrest).max().unwrap_or(0);
            let left = u32::from(REVOLT_MOST + 1 - days.min(REVOLT_MOST)).div_ceil(missing.count_ones());
            let lack = lacking(missing as u8);
            self.report(format!("The revolt grows in {}: the people lack {lack}. Days left before they drive you out: {left}.", names.join(", ")), Tone::Bad);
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
    fn a_lord_at_war_comes_for_land_that_too_few_soldiers_hold() {
        let mut world = World::new(1337, 0, 0);
        assert!(world.cheat(3, 0, 0) && world.cheat(2, 0, 30));
        let mut campaign = Campaign::new(1337, &mut world, "seed-1337", "player");
        campaign.rivals.truncate(1);
        let rival = &mut campaign.rivals[0];
        assert!(rival.world.cheat(3, 0, 0) && rival.world.cheat(2, 0, 40));
        let (tag, (j, stone)) = (rival.tag, nearest_free(&mut rival.world));
        world.declare_war(tag);
        world.conquer_shire(j);
        let mut session = Session::new(world, None);
        session.campaign = Some(campaign);
        // An army of ours waits a little way off.
        let army = session.world.det_form(&[30, 0, 0, 0, 0, 0]);
        let aside = [(45.0, 0.0), (-45.0, 0.0), (0.0, 45.0), (0.0, -45.0)].map(|(x, y)| stone + Vec2::new(x, y));
        let to = aside.into_iter().find(|at| session.world.det_march(army, at.x, at.y, false, 0.0, 0.0) == 0).expect("a way there");
        let from = |session: &Session, at: Vec2| {
            let field = session.world.det_flat();
            field.chunks_exact(17).find(|row| row[0] as u32 == army).map_or(f32::MAX, |row| Vec2::new(row[1], row[2]).distance(at))
        };
        for _ in 0..4000 {
            if from(&session, to) < 6.0 {
                break;
            }
            session.world.step();
        }
        assert!(from(&session, to) < 6.0, "{}", from(&session, to));
        let heard = |session: &Session, what: &str| session.notes.iter().any(|note| note.0.contains(what));
        let until = |session: &mut Session, what: &str| {
            for tick in 0..16 * game_core::DAY {
                if heard(session, what) {
                    println!("{what}: after {tick} ticks: {}", session.notes.iter().find(|note| note.0.contains(what)).unwrap().0);
                    return;
                }
                // (only the war is of interest: nobody goes hungry, and the people there stay as they are)
                session.world.cheat(3, 0, 0);
                session.step();
                // (nor do others come to live here: they would take turns with this lord)
                session.campaign.as_mut().unwrap().rivals.truncate(1);
            }
            panic!("never: {what}\n{:?}", session.notes);
        };
        // They set out, we are told, and our army steps in.
        until(&mut session, "men to take");
        assert!(session.world.holds_shire(j));
        assert_eq!(session.world.det_march(army, stone.x + 5.0, stone.y, false, 0.0, 0.0), 0);
        until(&mut session, "your soldiers stand firm");
        assert!(session.world.holds_shire(j));
        // Another time nobody is there.
        assert_eq!(session.world.det_march(army, to.x, to.y, false, 0.0, 0.0), 0);
        session.notes.clear();
        until(&mut session, "has driven your soldiers out of");
        assert!(!session.world.holds_shire(j) && session.campaign.as_ref().unwrap().rivals[0].world.holds_shire(j));
        assert_eq!(session.world.shire_taken(j).map(|taken| taken.tag), Some(tag));
    }

    /// How often lords come for the player's land in a long war (a measurement: `cargo test long_war -- --ignored --nocapture`).
    #[test]
    #[ignore = "a measurement"]
    fn a_long_war_over_land() {
        let game = |seed: u64, guards: usize| {
            let mut world = World::new(seed, 0, 0);
            assert!(world.cheat(3, 0, 0) && world.cheat(2, 0, 40));
            let campaign = Campaign::new(seed, &mut world, &format!("seed-{seed}"), "player");
            let mut session = Session::new(world, None);
            session.campaign = Some(campaign);
            session.show_land();
            for held in session.world.shires_held().to_vec() {
                session.world.calm_shire(held.shire.into(), guards);
            }
            session.notes.clear();
            let mut told: Vec<(u64, String)> = Vec::new();
            for day in 0..32 {
                if day == 8 {
                    let tags: Vec<i32> = session.rivals().iter().map(|rival| rival.tag).collect();
                    tags.into_iter().for_each(|tag| session.world.declare_war(tag));
                }
                for _ in 0..game_core::DAY {
                    session.world.cheat(3, 0, 0);
                    session.step();
                }
                told.extend(session.notes.drain(..).map(|note| (note.2 / game_core::DAY + 1, note.0)));
            }
            let count = |what: &str| told.iter().filter(|(_, text)| text.contains(what)).count();
            let held = |world: &World| world.shires_held().len();
            let theirs: Vec<_> = session.rivals().iter().map(|rival| (rival.name, held(&rival.world), rival.world.army().iter().sum::<u32>())).collect();
            let days: Vec<u64> = told.iter().filter(|(_, text)| text.contains("men to take")).map(|(day, _)| *day).collect();
            format!(
                "seed {seed}, {guards} guards: {} on the way (days {days:?}), {} held off, {} lost; {} of 6 left; lords {theirs:?}\n{}",
                count("men to take"), count("stand firm"), count("driven your soldiers"), held(&session.world),
                told.iter().filter(|(_, text)| text.contains("men to take")).take(4).map(|(day, text)| format!("   {day}: {text}\n")).collect::<String>()
            )
        };
        let games = [(1337, 4), (7, 0), (99, 2)].map(|(seed, guards)| std::thread::spawn(move || game(seed, guards)));
        for game in games {
            println!("{}", game.join().unwrap());
        }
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
        assert!(territories::place(&session.world, at, 1.0).is_some_and(|place| place.done && place.a == 4));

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

        // In a war enough soldiers drive them off, but not while there is a treaty.
        session.world.declare_war(tag);
        assert!(session.world.treaty_set(tag, 1, 30));
        assert!(session.may_claim(k, army).unwrap_err().contains("Only in a war"));
        session.world.treaty_end(tag, 1);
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

    /// A game with computer lords and an army of so many spearmen in the field.
    fn game(men: i32) -> (Session, u32) {
        let mut world = World::new(1337, 0, 0);
        assert!(world.cheat(2, 0, men));
        let campaign = Campaign::new(1337, &mut world, "seed-1337", "player");
        let mut session = Session::new(world, None);
        session.campaign = Some(campaign);
        let army = session.world.det_form(&session.world.army());
        (session, army)
    }

    #[test]
    fn whoever_brings_a_lord_down_gets_the_land_and_a_revolt() {
        let (mut session, _) = game(20);
        let mine = session.my_tag();
        let home = |session: &Session, k: usize| session.rivals()[k].world.home_shire().expect("a village stands in a territory");
        let (beaten, starved) = (home(&session, 0), home(&session, 1));
        for k in 0..2 {
            let world = &mut session.campaign.as_mut().unwrap().rivals[k].world;
            assert!(world.cheat(1, -1000, 0));
            for good in 0..12 {
                world.cheat(0, good, -1_000_000);
            }
            if k == 0 {
                world.start_raid(0.0, &[20, 0, 0, 0, 0], mine);
            } else {
                world.set_fire(0);
            }
        }
        for _ in 0..8 * game_core::DAY {
            session.step();
            if (0..2).all(|k| session.rivals()[k].is_ruin()) {
                break;
            }
        }
        assert!((0..2).all(|k| session.rivals()[k].is_ruin()));
        assert!(session.world.revolt(beaten).is_some_and(|revolt| revolt.supplied), "{:?}", session.notes);
        assert!(!session.world.holds_shire(starved), "nobody attacked that one");
        assert!(session.notes.iter().any(|note| note.0.contains("the land is yours")), "{:?}", session.notes);
        // no lord settles on land that is the player's
        let at = shires::shires(1337).list[beaten].clone();
        session.world.reveal(at.x, at.y, 60.0);
        session.select_place(Vec2::new(at.x, at.y));
        session.supply_territory();
        assert_eq!(session.world.revolt(beaten).map(|revolt| revolt.supplied), Some(false));
        for _ in 0..4 * game_core::DAY {
            session.step();
        }
        assert!(!session.world.holds_shire(beaten), "without food, gold and soldiers it is lost");
        assert!(session.notes.iter().any(|note| note.0.contains("have driven your men out")), "{:?}", session.notes);
    }

    /// What the game of one player tells the other's: that it is there, its village and its letters.
    fn tell(from: &mut Session, to: &mut Session, names: [&'static str; 2]) {
        let hello = crate::peers::Hello {
            name: names[0].into(),
            life: from.room().unwrap().room().unwrap().life,
            tick: from.world.tick(),
            running: true,
            ..Default::default()
        };
        let village = game_core::world_restore(&from.world.snapshot()).unwrap();
        let letters = from.in_room(|room, _, _| room.letters(true)).unwrap();
        to.in_room(|room, world, say| {
            room.greeted(world, names[0], &hello, say);
            room.village_came(world, names[0], &hello, village, say).unwrap();
            for (whom, letter) in letters {
                assert_eq!(whom, names[1]);
                room.letter_came(world, names[0], letter, say);
            }
        });
    }

    #[test]
    fn an_army_that_is_sent_to_the_land_of_another_player_takes_it() {
        const NAMES: [&str; 2] = ["ada", "bob"];
        let home = (0, 0);
        let other = crate::peers::seat(&crate::lobby::sites(1337), &[home]).unwrap();
        let mut both = [home, other].map(|site| {
            let mut session = Session::new(World::new(1337, site.0, site.1), None);
            assert!(session.world.cheat(3, 0, 0) && session.world.cheat(2, 0, 40));
            session
        });
        for (session, me) in both.iter_mut().zip(NAMES) {
            session.enter_room("1337-aa", me);
        }
        let [a, b] = &mut both;
        let play = |a: &mut Session, b: &mut Session, most: u32, done: &dyn Fn(&Session, &Session) -> bool| {
            (0..most).any(|tick| {
                a.step();
                b.step();
                if tick % 10 == 0 {
                    tell(a, b, NAMES);
                    tell(b, a, [NAMES[1], NAMES[0]]);
                }
                done(a, b)
            })
        };
        assert!(play(a, b, 40, &|a, b| a.rivals().len() == 1 && b.rivals().len() == 1));

        // Bob claims a territory near Ada's.
        let (j, at) = nearest_free(&mut a.world);
        b.world.reveal(at.x, at.y, 60.0);
        let theirs = b.world.det_form(&[4, 0, 0, 0, 0, 0]);
        b.select_place(at);
        b.send_to_selected_place(theirs);
        assert!(play(a, b, 3000, &|a, b| b.world.holds_shire(j) && a.world.shire_taken(j).is_some()), "{:?}", b.notes);
        let army = a.world.det_form(&[20, 0, 0, 0, 0, 0]);
        assert!(a.may_claim(j, army).unwrap_err().contains("Only in a war"));

        // In a war Ada's army takes it from him.
        let (ada, bob) = (a.my_tag(), b.my_tag());
        a.world.declare_war(bob);
        b.world.declare_war(ada);
        a.select_place(at);
        a.send_to_selected_place(army);
        assert!(play(a, b, 2000, &|a, _| a.world.holds_shire(j)), "{:?}", a.notes);
        assert!(!b.world.holds_shire(j));
        assert_eq!(a.men_of(army), 20 - 2 - 4);
        let told = |session: &Session, what: &str| session.notes.iter().any(|note| note.0.contains(what));
        assert!(told(a, "Your soldiers attack those of bob") && told(a, "The soldiers of bob are driven off"), "{:?}", a.notes);
        assert!(told(b, "ada has driven your soldiers out of"), "{:?}", b.notes);
        assert!(!play(a, b, 300, &|a, b| !a.world.holds_shire(j) || b.world.holds_shire(j)), "it stays hers");
        assert!(territories::place(&a.world, at, 1.0).is_some_and(|place| place.done && place.a == 4));

        // Whoever is away is left alone.
        a.in_room(|room, world, say| room.left(world, NAMES[1], say));
        assert!(a.is_away(bob) && !a.is_away(ada));
    }

    #[test]
    fn an_army_patrols_the_border_until_it_gets_another_order() {
        use crate::construction::army_menu::ArmyAction;
        let (mut session, army) = game(20);
        let (said, _) = session.apply_army_order(ArmyAction::Patrol, Some(army));
        assert!(said.starts_with("The army patrols the border until"), "{said}");
        let border = territories::patrol_lines(&session, &session.border_cells);
        let round = border.iter().max_by_key(|line| line.len()).expect("the village has land").clone();
        let mut passed = vec![false; round.len()];
        let mut waits = Vec::new();
        for _ in 0..3 * game_core::DAY {
            let was = session.patrols.clone();
            let began = std::time::Instant::now();
            session.step();
            if was != session.patrols {
                waits.push((began.elapsed().as_micros(), session.patrols[0].missed));
            }
            let at = crate::session::army_position(&session.world, army).expect("still in the field");
            for (passed, point) in passed.iter_mut().zip(&round) {
                *passed |= point.distance(at) < 30.0;
            }
        }
        waits.sort_unstable();
        let share = passed.iter().filter(|passed| **passed).count() as f32 / passed.len() as f32;
        println!("patrol: {share} of {} points, longest steps with a new leg {:?} us", round.len(), &waits[waits.len().saturating_sub(8)..]);
        assert!(session.is_on_patrol(army), "{:?}", session.notes);
        assert!(share > 0.7, "it has seen most of the border: {share}");

        // It goes on after a save, and stops when it is told to.
        let to = session.patrols[0].to;
        let mut saved = [0u32, 0, 1, army].map(u32::to_le_bytes).concat();
        saved.extend([to.x, to.y].map(f32::to_le_bytes).concat());
        assert_eq!(crate::session::read_patrols(&saved, &session.world), [(army, to)]);
        assert_eq!(crate::session::read_patrols(&saved[..8], &session.world), [], "saved before there were patrols");
        session.apply_army_order(ArmyAction::Halt, Some(army));
        assert!(!session.is_on_patrol(army));
    }
}
