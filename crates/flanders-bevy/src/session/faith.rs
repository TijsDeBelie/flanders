//! What the player does with the Church (game-core's faith.rs): ordains priests and sends them out, brings what it asks
//! for, and asks for blessings or for wrath against a neighbour. What happens with the faith is told here too, with the
//! names of territories and lords, and with where lightning and fire come down (faith_signs.rs draws them).

use bevy::math::Vec2;
use game_core::{DAY, EV_FAITH, faith, shires};
use serde_json::json;

use super::Session;
use crate::{campaign::wrath::wrath_name, news::Tone};

/// An order to do with the Church.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum ChurchOrder {
    Ordain,
    /// A priest goes to this territory.
    Preach(usize),
    /// Bring what the Church asks for, as much as there is.
    Bring,
    Refuse,
    Bless(u8),
    /// Wrath against the neighbour with this tag.
    Strike(u8, i32),
}

/// Something from heaven that can be seen, and where on the map.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Sign {
    Bolt(Vec2),
    Flames(Vec2),
    Light(Vec2),
}

/// What each power is called.
pub(crate) const POWER_NAMES: [&str; faith::N_POWERS] =
    ["Rich harvest", "Healing", "Holy zeal", "Holy protection", "Lightning", "Fire from heaven", "Plague"];

/// The parts of the scale between hell and heaven.
pub(crate) const STAGE_NAMES: [&str; 5] = ["Damned", "Sinful", "Between heaven and hell", "In grace", "Blessed"];

fn goods(cost: &[(u8, i32)]) -> String {
    let each = cost.iter().map(|&(res, n)| format!("{n} {}", good(res)));
    each.collect::<Vec<_>>().join(", ")
}

fn good(res: u8) -> &'static str {
    crate::campaign::RESOURCE_NAMES.get(usize::from(res)).copied().unwrap_or("goods")
}

/// What a priest does in a territory next, by how far it is.
pub(crate) fn next_step(level: u8) -> &'static str {
    ["preach", "build a shrine", "build a church"][usize::from(level.min(2))]
}

/// What it costs to ordain a priest, or why it cannot be done.
pub(crate) fn priest_words(world: &game_core::World) -> (String, bool) {
    match world.priest_refusal() {
        -2 => ("Build a chapel first.".into(), false),
        -3 => ("Your chapels are full: build or upgrade one.".into(), false),
        -9 => ("You are excommunicated.".into(), false),
        no => (goods(&faith::PRIEST_COST), no == 0),
    }
}

/// What the next step in a territory costs, or why no priest can go there.
pub(crate) fn mission_words(world: &game_core::World, j: usize) -> (String, bool) {
    match world.mission_refusal(j) {
        no @ (0 | -6) => (goods(world.mission_cost(j)), no == 0),
        -4 => ("All your priests are on their way.".into(), false),
        -5 => ("A priest is on his way there.".into(), false),
        -7 => ("There is a church already.".into(), false),
        -8 => ("Only on land that is yours or nobody's.".into(), false),
        -9 => ("You are excommunicated.".into(), false),
        _ => ("Build a chapel first.".into(), false),
    }
}

/// What a power costs, or why it cannot be asked for.
pub(crate) fn power_words(world: &game_core::World, power: u8) -> (String, bool) {
    let of = faith::POWERS[usize::from(power).min(faith::N_POWERS - 1)];
    let [lasts, again] = world.power_days(power);
    let days = |n: u64| format!("{n} day{}", if n == 1 { "" } else { "s" });
    let mut cost = format!("{} faith", of.faith);
    if faith::is_wrath(power) {
        cost += &format!(", {} standing", faith::WRATH_COST[usize::from(power - faith::P_LIGHTNING)].0);
    }
    match world.power_refusal(power) {
        no @ (0 | -6) => (cost, no == 0),
        -4 if lasts > 0 => (format!("Lasts {} more", days(lasts)), false),
        -4 => (format!("Again in {}", days(again)), false),
        -5 => (format!("{cost}. Needs a standing of {}.", of.standing), false),
        -7 => ("Nobody is ill.".into(), false),
        -9 => ("You are excommunicated.".into(), false),
        _ => ("Build a chapel first.".into(), false),
    }
}

impl Session {
    /// Carries out an order to do with the Church, and says what came of it.
    pub(crate) fn church_order(&mut self, order: ChurchOrder) -> String {
        if self.is_replay() || !self.is_village() {
            return String::new();
        }
        let (kind, a, b) = match order {
            ChurchOrder::Ordain => (1, 0, 0),
            ChurchOrder::Preach(j) => (2, j as i32, 0),
            ChurchOrder::Bring => (3, 0, 0),
            ChurchOrder::Refuse => (4, 0, 0),
            ChurchOrder::Bless(power) => (5, power.into(), 0),
            ChurchOrder::Strike(power, tag) => (6, power.into(), tag),
        };
        let refusal = match order {
            ChurchOrder::Ordain => Some(priest_words(&self.world)),
            ChurchOrder::Preach(j) => Some(mission_words(&self.world, j)),
            ChurchOrder::Bless(power) | ChurchOrder::Strike(power, _) => Some(power_words(&self.world, power)),
            ChurchOrder::Bring | ChurchOrder::Refuse => None,
        };
        if let Some((why, false)) = refusal {
            return why;
        }
        let target = match order {
            ChurchOrder::Strike(_, tag) => {
                let index = self.rivals().iter().position(|rival| rival.tag == tag);
                let Some((campaign, index)) = self.campaign.as_ref().zip(index) else {
                    return "Choose a neighbour first.".into();
                };
                if let Err(why) = campaign.may_strike(&self.world, index) {
                    return why;
                }
                Some(index)
            }
            _ => None,
        };
        let ask = self.world.faith().ask;
        let done = self.world.faith_act(kind, a, b);
        if done < 0 {
            return if done == -6 { "You have none of it in store.".into() } else { "That cannot be done now.".into() };
        }
        self.record(json!({"op":"church","kind":kind,"idx":a,"x":b}));
        self.revision += 1;
        match order {
            ChurchOrder::Ordain => "A new priest is ordained.".into(),
            ChurchOrder::Preach(j) => format!("A priest sets out for {}.", self.land_name(j)),
            ChurchOrder::Bring => match (done, ask, self.world.faith().ask) {
                (1, Some(before), Some(now)) => format!("You brought {} {}. The Church still asks for {}.", now.given - before.given, good(now.res), now.left()),
                _ => "The Church has all it asked for.".into(),
            },
            ChurchOrder::Refuse => "You turned the Church away.".into(),
            ChurchOrder::Bless(power) => format!("The Church grants you: {}.", POWER_NAMES[usize::from(power)]),
            ChurchOrder::Strike(power, _) => {
                let tick = self.world.tick();
                let notes = &mut self.notes;
                if let Some((campaign, index)) = self.campaign.as_mut().zip(target) {
                    campaign.strike(index, power, &mut |text, tone| notes.push((text, tone, tick, false)));
                }
                format!("You call down {}.", wrath_name(power))
            }
        }
    }

    fn land_name(&self, j: usize) -> String {
        shires::shires(self.world.map_seed()).list.get(j).map(|shire| shire.name.clone()).unwrap_or_default()
    }

    /// Where a building of this village stands.
    fn place_of(&self, index: i32) -> Option<Vec2> {
        let row = self.world.buildings_flat().chunks_exact(10).nth(usize::try_from(index).ok()?).map(|row| [row[2], row[3]]);
        row.map(Vec2::from)
    }

    /// Takes what happened with the faith out of the village's events, and tells it.
    pub(super) fn hear_of_faith(&mut self, events: &mut Vec<i32>) {
        if !events.chunks_exact(4).any(|event| event[0] == EV_FAITH) {
            self.see_signs();
            return;
        }
        let mut others = Vec::with_capacity(events.len());
        for event in events.chunks_exact(4) {
            if event[0] != EV_FAITH {
                others.extend_from_slice(event);
                continue;
            }
            let (what, b) = (event[1], event[2]);
            match what {
                faith::FA_BOLT => self.signs.extend(self.place_of(b).map(Sign::Bolt)),
                faith::FA_FLAMES => self.signs.extend(self.place_of(b).map(Sign::Flames)),
                faith::FA_BLESSED | faith::FA_MIRACLE | faith::FA_TURNED if !self.signs.iter().any(|sign| matches!(sign, Sign::Light(_))) => {
                    self.signs.push(Sign::Light(Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32)));
                }
                _ => {}
            }
            if let Some((text, tone)) = self.tidings_of_faith(what, b) {
                self.report(text, tone);
            }
        }
        *events = others;
        self.see_signs();
    }

    /// What could be seen over the villages of others.
    fn see_signs(&mut self) {
        if let Some(campaign) = &mut self.campaign {
            self.signs.append(&mut campaign.signs);
        }
        // (nobody looks: a village that runs without a picture)
        let much = self.signs.len().saturating_sub(64);
        self.signs.drain(..much);
    }

    pub(crate) fn has_signs(&self) -> bool {
        !self.signs.is_empty()
    }

    pub(crate) fn take_signs(&mut self) -> Vec<Sign> {
        std::mem::take(&mut self.signs)
    }

    /// What a player reads about something that happened with the faith. (What they ordered themselves was said already.)
    fn tidings_of_faith(&self, what: i32, b: i32) -> Option<(String, Tone)> {
        use Tone::{Bad, Good, Info};
        let who = match self.world.struck_by() {
            0 => "Somebody".to_string(),
            tag => self.name_of_tag(tag),
        };
        let power = u8::try_from(b).unwrap_or(0);
        Some(match what {
            faith::FA_BEGUN => ("Your chapel has its first priest. Faith grows from now on: see the Church's page (Realm tab).".into(), Good),
            faith::FA_ASK => (format!("The Church asks for {} {} within {} days.", b >> 5, good((b & 31) as u8), faith::ASK_DAYS), Info),
            faith::FA_KEPT => (format!("The Church thanks you: +{b} faith."), Good),
            faith::FA_MISSED => (format!("You did not bring what the Church asked for: −{b} faith, and it thinks less of you."), Bad),
            faith::FA_REFUSED => ("The Church will remember that you turned it away.".into(), Bad),
            faith::FA_MISSION => {
                let name = self.land_name((b >> 2) as usize);
                (match b & 3 {
                    1 => format!("Your priest has preached in {name}: its people listen."),
                    2 => format!("A shrine stands in {name}."),
                    _ => format!("A church stands in {name}."),
                }, Good)
            }
            faith::FA_STRUCK if power == faith::P_PLAGUE => (format!("{who} has called down a plague on your village!"), Bad),
            faith::FA_STRUCK => (format!("{who} has called down {} on your village!", wrath_name(power)), Bad),
            faith::FA_TURNED => (format!("{who} called down {}, but holy protection turned it away.", wrath_name(power)), Good),
            faith::FA_CURSE if b == 0 => ("Your village is damned: lightning strikes it.".into(), Bad),
            faith::FA_CURSE => (format!("Your village is damned: {b} grain has rotted overnight."), Bad),
            faith::FA_MIRACLE if b > 0 => (format!("A miracle: {b} of the sick are healed."), Good),
            faith::FA_MIRACLE => (format!("A miracle: {} grain in an empty barn.", -b), Good),
            faith::FA_STAGE => match b {
                0 => ("Your village is damned. Expect curses until you do good.".into(), Bad),
                1 => ("Your village has become sinful.".into(), Bad),
                2 => return None,
                3 => ("Your village is in grace.".into(), Good),
                _ => ("Your village is blessed. Miracles happen here.".into(), Good),
            },
            faith::FA_STATUE if b != 0 => ("The statue really weeps. Pilgrims come from everywhere.".into(), Good),
            faith::FA_STATUE => ("The tears were a leaking gutter. The bishop is not amused.".into(), Bad),
            _ => return None,
        })
    }

    /// A village in the middle of its dealings with the Church (for pictures).
    pub(crate) fn show_faith(&mut self) {
        self.world.faith_set(260, 45, 38, 3);
        self.world.faith_act(1, 0, 0);
        let hall = Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32);
        let mut stones = crate::territories::stones(&self.world);
        stones.sort_by(|a, b| a.distance(hall).total_cmp(&b.distance(hall)));
        for stone in stones.iter().take(8) {
            self.world.reveal(stone.x, stone.y, 60.0);
        }
        let near = self.nearest_lands(4);
        for (k, &j) in near.iter().enumerate() {
            for _ in 0..3 - k.min(3) {
                self.world.cheat(3, 0, 0);
                if self.world.faith_act(2, j as i32, 0) == 0 && k < 3 {
                    self.world.faith_hurry();
                }
            }
        }
        for &j in near.iter().skip(3) {
            self.world.faith_act(2, j as i32, 0);
        }
        self.world.faith_ask_now();
        self.world.cheat(3, 0, 0);
        self.revision += 1;
    }

    /// The stone a priest goes to, and in how many ticks he preaches there (for pictures).
    pub(crate) fn priest_abroad(&self) -> Option<(Vec2, u32)> {
        let mission = self.world.faith().missions.first()?;
        let there = mission.from + (mission.until - mission.from) * 4 / 5;
        Some((*crate::territories::stones(&self.world).get(usize::from(mission.shire))?, there.saturating_sub(self.world.tick()) as u32))
    }

    /// Lightning, burning stones and a blessing over the village, one after the other for a while (for pictures).
    pub(crate) fn show_wrath(&mut self) {
        let flat = self.world.buildings_flat();
        let hall = Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32);
        let all: Vec<Vec2> = flat.chunks_exact(10).map(|row| Vec2::new(row[2], row[3])).filter(|at| at.distance(hall) < 60.0).collect();
        self.signs.extend((0..60).filter_map(|k| {
            if k % 10 == 4 {
                return Some(Sign::Light(hall)); // (now and then the light of a blessing)
            }
            let at = *all.get(k * 7 % all.len().max(1))?;
            Some(if k % 3 == 0 { Sign::Bolt(at) } else { Sign::Flames(at) })
        }));
    }

    /// The nearest territories where a priest can still do something, that have been seen.
    pub(crate) fn nearest_lands(&self, most: usize) -> Vec<usize> {
        let map = shires::shires(self.world.map_seed());
        let hall = Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32);
        let mut lands: Vec<(f32, usize)> = map
            .list
            .iter()
            .enumerate()
            .filter(|(j, _)| matches!(self.world.mission_refusal(*j), 0 | -4 | -6))
            .map(|(j, shire)| (Vec2::new(shire.x, shire.y), j))
            .filter(|(at, _)| crate::territories::place(&self.world, *at, 1.0).is_some())
            .map(|(at, j)| (at.distance(hall), j))
            .collect();
        lands.sort_by(|a, b| a.0.total_cmp(&b.0));
        lands.into_iter().take(most).map(|(_, j)| j).collect()
    }

    /// The nearest territories to send a priest to, with how far each is already.
    pub(crate) fn lands_to_convert(&self) -> Vec<(usize, String, u8)> {
        self.nearest_lands(3).into_iter().map(|j| (j, self.land_name(j), self.world.parish(j))).collect()
    }

    /// Why no wrath can be called down on this neighbour, if so.
    pub(crate) fn strike_refusal(&self, index: usize) -> Option<String> {
        self.campaign.as_ref().and_then(|campaign| campaign.may_strike(&self.world, index).err())
    }

    /// How far each priest on his way is: the territory, what he will do there, his part of the way and the days left.
    pub(crate) fn missions(&self) -> Vec<(String, &'static str, f32, u64)> {
        let now = self.world.tick();
        let faith = self.world.faith();
        let each = faith.missions.iter().map(|mission| {
            let j = usize::from(mission.shire);
            let part = now.saturating_sub(mission.from) as f32 / (mission.until - mission.from).max(1) as f32;
            (self.land_name(j), next_step(self.world.parish(j)), part.min(1.0), mission.until.saturating_sub(now).div_ceil(DAY))
        });
        each.collect()
    }
}
