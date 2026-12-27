//! Who lives in the village. The rules only count heads: so many people, so many of them ill, so many recruits, so many
//! dead and of what. This keeps the names that go with those numbers (a villager is a number, of which
//! villager_names.rs makes a name), so the village can be told who died, who fell ill and who joined the army, and so
//! the same people walk about in villagers.rs until something happens to them. It is kept beside the save; without it
//! a village gets new names for its people. The rules know nothing of it.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use bevy::{log::warn, math::Vec2};
use game_core::{DAY, World};
use serde::{Deserialize, Serialize};

use crate::{
    news::Tone,
    villager_names::{NAMED, name, trade},
    villagers::{RosterRow, young},
};

/// The first numbers are those of the named specialists.
const SPECIALISTS: u32 = NAMED.len() as u32;

/// What can happen to somebody. The first five are the rules' causes of death, in their order (`World::vitals`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fate {
    OldAge,
    Plague,
    Hunger,
    Cold,
    War,
    Illness,
    Recruited,
}

use Fate::*;

const DEATHS: [Fate; 5] = [OldAge, Plague, Hunger, Cold, War];
const FATES: usize = 7;

/// The rules' events that say the same without a name: a plague that breaks out, a famine and the cold.
const NAMELESS: [(i32, Fate); 3] = [(1, Illness), (5, Hunger), (16, Cold)];

impl Fate {
    /// Ticks to wait for others whom the same happens to, after the first of them and after the last line about it.
    fn patience(self) -> (u64, u64) {
        match self {
            OldAge | War => (0, 0),
            Plague | Illness => (0, 120),
            Hunger | Cold => (0, 60),
            Recruited => (4, 4),
        }
    }

    fn line(self, who: &str, several: bool) -> String {
        let have = if several { "have" } else { "has" };
        match self {
            OldAge => format!("{who} {have} died of old age."),
            Plague => format!("{who} {have} died of the plague."),
            Hunger => format!("Famine! {who} {have} starved to death."),
            Cold => format!("No firewood! {who} {have} frozen to death."),
            War => format!("{who} {have} fallen in battle."),
            Illness => format!("{who} {have} fallen ill."),
            Recruited => format!("{who} {have} joined the army."),
        }
    }
}

/// What there is to tell.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Line {
    pub(crate) text: String,
    pub(crate) tone: Tone,
    /// Only written in the chronicle: the player did this.
    pub(crate) quiet: bool,
}

/// What is kept beside the save.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
struct Kept {
    /// The number of whoever comes next.
    next: u32,
    /// In the order in which they came.
    living: Vec<u32>,
    /// Those of them who are ill, the longest ill first.
    ill: Vec<u32>,
    /// Those who went to the army, the last one last.
    soldiers: Vec<u32>,
    /// How the village stood at the end of each day, the last one today.
    days: Vec<Day>,
}

/// How the village stood on a day (growth.rs draws them).
#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Eq, Debug)]
#[serde(default)]
pub(crate) struct Day {
    pub(crate) day: u32,
    pub(crate) people: u32,
    pub(crate) soldiers: u32,
    /// How many days the food in store lasts.
    pub(crate) food: u32,
    pub(crate) gold: u32,
    /// Everybody who has died so far.
    pub(crate) dead: u32,
}

impl Day {
    fn of(world: &World) -> Self {
        let now = Counts::of(world);
        let reserve = world.food_reserve_days();
        Self {
            day: (world.tick() / DAY) as u32 + 1,
            people: now.people as u32,
            soldiers: now.soldiers as u32,
            food: if reserve.is_finite() { reserve.clamp(0.0, 999.0) as u32 } else { 999 },
            gold: world.stocks().get(8).map_or(0, |gold| (*gold).max(0) as u32),
            dead: now.died.iter().sum(),
        }
    }
}

/// The most days that are kept: of the older half every other one goes when there are more.
const DAYS: usize = 480;

impl Kept {
    /// No number may be in it twice, or be one that is still to be given.
    fn is_sound(&self) -> bool {
        let mut seen = HashSet::new();
        self.living.iter().chain(&self.soldiers).all(|&id| id < self.next && seen.insert(id))
    }

    fn comes(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }
}

/// The numbers of the rules.
#[derive(Clone, PartialEq, Debug)]
struct Counts {
    tick: u64,
    people: usize,
    sick: usize,
    soldiers: usize,
    /// Born or arrived, enlisted, left, and dead of each cause, since the village began.
    came: u32,
    enlisted: u32,
    left: u32,
    died: [u32; 5],
    /// Soldiers who are away, and the number of the last battle: whether soldiers who are gone fell.
    away: u32,
    battle: i32,
}

impl Counts {
    fn of(world: &World) -> Self {
        let vitals = world.vitals();
        Self {
            tick: world.tick(),
            people: world.population() as usize,
            sick: world.sick().min(world.population()) as usize,
            soldiers: world.under_arms() as usize,
            came: vitals[0] + vitals[1],
            enlisted: vitals[2],
            left: vitals[3],
            died: std::array::from_fn(|cause| vitals[4 + cause]),
            away: world.away().iter().sum(),
            battle: world.last_report().first().copied().unwrap_or(-1),
        }
    }

    /// Whether these can be the numbers of the same village, later on.
    fn follows(&self, before: &Self) -> bool {
        self.tick >= before.tick
            && self.came >= before.came
            && self.left >= before.left
            && self.died.iter().zip(&before.died).all(|(now, before)| now >= before)
    }
}

/// People to whom the same happened, who have not been told of yet.
#[derive(Default)]
struct Waiting {
    /// Those with a name.
    who: Vec<(u32, String)>,
    count: usize,
    since: u64,
    /// When the last line about it was told.
    told: Option<u64>,
}

pub(crate) struct Register {
    kept: Kept,
    path: Option<PathBuf>,
    /// The numbers when it last looked; none before the first time.
    seen: Option<Counts>,
    waiting: [Waiting; FATES],
}

/// The register is kept beside the save, with this suffix.
pub(crate) fn path_beside(save: &Path) -> PathBuf {
    let mut name = save.as_os_str().to_owned();
    name.push(".people");
    PathBuf::from(name)
}

/// A number that goes with this person at this moment.
fn lot(id: u32, tick: u64, k: u32) -> u32 {
    let mut x = id.wrapping_mul(0x9e37_79b9) ^ (tick as u32).wrapping_mul(0x85eb_ca6b) ^ k.wrapping_mul(0xc2b2_ae35);
    x = (x ^ (x >> 15)).wrapping_mul(0x2c1b_3c6d);
    x = (x ^ (x >> 12)).wrapping_mul(0x297a_2d39);
    x ^ (x >> 15)
}

impl Register {
    pub(crate) fn new(world: &World, save: Option<&Path>) -> Self {
        let path = save.map(path_beside);
        let read = path.as_deref().filter(|_| world.tick() > 0).and_then(|path| std::fs::read(path).ok());
        let kept: Kept = read
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .filter(Kept::is_sound)
            .unwrap_or_default();
        let mut register = Self { kept, path, seen: None, waiting: default() };
        register.agree(&Counts::of(world));
        register
    }

    /// Another village stands here now (`from`: the save that its register is beside, if there is one).
    pub(crate) fn begin_again(&mut self, world: &World, from: Option<&Path>) {
        let path = self.path.take();
        *self = Self { path, ..Self::new(world, from) };
    }

    pub(crate) fn keep_at(&mut self, save: &Path) {
        self.path = Some(path_beside(save));
    }

    pub(crate) fn save(&self) {
        if let Some(path) = &self.path {
            self.write(path);
        }
    }

    /// Also keeps it beside `save`, a copy of the village.
    pub(crate) fn copy_beside(&self, save: &Path) {
        self.write(&path_beside(save));
    }

    fn write(&self, path: &Path) {
        let bytes = serde_json::to_vec(&self.kept).unwrap_or_default();
        if let Err(error) = crate::storage::replace_snapshot(path, &bytes) {
            warn!("Could not keep the names of the villagers: {error}");
        }
    }

    /// Everybody in the village, in the order in which they came.
    pub(crate) fn living(&self) -> &[u32] {
        &self.kept.living
    }

    pub(crate) fn is_ill(&self, id: u32) -> bool {
        self.kept.ill.contains(&id)
    }

    /// Makes the names as many as the numbers, without a word.
    fn agree(&mut self, now: &Counts) {
        let kept = &mut self.kept;
        kept.living.truncate(now.people);
        while kept.living.len() < now.people {
            let id = kept.comes();
            kept.living.push(id);
        }
        kept.next = kept.next.max(SPECIALISTS);
        kept.soldiers.truncate(now.soldiers);
        while kept.soldiers.len() < now.soldiers {
            let id = kept.comes();
            kept.soldiers.push(id);
        }
        let living: HashSet<u32> = kept.living.iter().copied().collect();
        kept.ill.retain(|id| living.contains(id));
        let well = kept.ill.len().saturating_sub(now.sick);
        kept.ill.drain(..well);
        if kept.ill.len() < now.sick {
            let ill: HashSet<u32> = kept.ill.iter().copied().collect();
            let mut healthy: Vec<u32> = kept.living.iter().copied().filter(|id| !ill.contains(id)).collect();
            healthy.sort_by_key(|&id| (young(id), id < SPECIALISTS, lot(id, 0, 7)));
            healthy.truncate(now.sick - kept.ill.len());
            kept.ill.extend(healthy);
        }
    }

    /// The days so far, the first one first.
    pub(crate) fn days(&self) -> &[Day] {
        &self.kept.days
    }

    fn write_down(&mut self, today: Day) {
        let days = &mut self.kept.days;
        // (today again, or an older save of this village)
        while days.last().is_some_and(|last| last.day >= today.day) {
            days.pop();
        }
        days.push(today);
        if days.len() > DAYS {
            let mut at = 0;
            days.retain(|_| {
                at += 1;
                at > DAYS / 2 || at % 2 == 1
            });
        }
    }

    /// Only has as many people as there are, without a word about who came or went.
    pub(crate) fn count(&mut self, world: &World) {
        let now = Counts::of(world);
        self.agree(&now);
        self.waiting = default();
        self.seen = Some(now);
    }

    /// Takes the numbers as they are now, and says what there is to tell of whoever they changed for. `roster` knows the
    /// trades. `events` are what the rules told since the last time; those that a line with a name says better go out.
    pub(crate) fn follow(&mut self, world: &World, roster: &[RosterRow], events: &mut Vec<i32>) -> Vec<Line> {
        let hall = world.buildings_flat().get(2..4).map_or(Vec2::ZERO, |at| Vec2::new(at[0], at[1]));
        let lines = self.take(&Counts::of(world), &Known { rows: roster.iter().map(|row| (row.id, row)).collect(), hall }, events);
        self.write_down(Day::of(world));
        lines
    }

    fn take(&mut self, now: &Counts, known: &Known, events: &mut Vec<i32>) -> Vec<Line> {
        let Some(before) = self.seen.replace(now.clone()) else {
            self.agree(now);
            return Vec::new();
        };
        if !now.follows(&before) {
            self.kept = Kept::default();
            self.waiting = default();
            self.agree(now);
            return Vec::new();
        }
        if *now != (Counts { tick: now.tick, ..before.clone() }) {
            self.change(&before, now, known);
            self.agree(now);
        }
        let mut lines = Vec::new();
        let mut said = Vec::new();
        for event in events.chunks_exact(4) {
            // (a doctor's camp begins a plague with nobody ill yet)
            let told = NAMELESS.iter().find(|&&(kind, fate)| {
                kind == event[0] && (kind != 1 || event[1] > 0) && self.waiting[fate as usize].count > 0
            });
            match told {
                Some(&(1, _)) => lines.extend(self.tell(Illness, now.tick, "Plague breaks out! ")),
                Some(_) => {}
                None => said.extend_from_slice(event),
            }
        }
        *events = said;
        for fate in DEATHS.into_iter().chain([Illness, Recruited]) {
            let waiting = &self.waiting[fate as usize];
            let (first, last) = fate.patience();
            if waiting.count > 0 && now.tick >= waiting.since + first && waiting.told.is_none_or(|told| now.tick >= told + last) {
                lines.extend(self.tell(fate, now.tick, ""));
            }
        }
        lines
    }

    fn change(&mut self, before: &Counts, now: &Counts, known: &Known) {
        let tick = now.tick;
        for _ in before.came..now.came {
            let id = self.kept.comes();
            self.kept.living.push(id);
        }
        for (cause, fate) in DEATHS.into_iter().enumerate() {
            let count = (now.died[cause] - before.died[cause]) as usize;
            let elders = self.kept.living.get(self.kept.living.len() / 3).copied().unwrap_or(0);
            let ill: HashSet<u32> = self.kept.ill.iter().copied().collect();
            let gone = self.choose(count, tick, known, |id| match fate {
                // (who came first is the oldest)
                OldAge => u8::from(id >= elders),
                War => u8::from(ill.contains(&id)),
                _ => u8::from(!ill.contains(&id)),
            });
            self.leave(&gone);
            self.note(fate, &gone, tick, known, true);
        }
        let gone = self.choose((now.left - before.left) as usize, tick, known, |_| 0);
        self.leave(&gone);

        // to the army, or back when their training is called off
        let recruits = now.enlisted.saturating_sub(before.enlisted) as usize;
        let ill: HashSet<u32> = self.kept.ill.iter().copied().collect();
        let gone = self.choose(recruits, tick, known, |id| {
            if ill.contains(&id) { 2 } else { u8::from(known.trade(id).is_some()) }
        });
        self.leave(&gone);
        self.note(Recruited, &gone, tick, known, true);
        self.kept.soldiers.extend(&gone);
        for _ in now.enlisted..before.enlisted {
            let Some(id) = self.kept.soldiers.pop() else { break };
            self.kept.living.push(id);
            let waiting = &mut self.waiting[Recruited as usize];
            waiting.who.retain(|(other, _)| *other != id);
            waiting.count = waiting.count.saturating_sub(1);
        }

        // soldiers who are gone: fallen, when there was a battle or an army came home without them
        let lost = self.kept.soldiers.len().saturating_sub(now.soldiers);
        if lost > 0 {
            let mut order = self.kept.soldiers.clone();
            order.sort_by_key(|&id| lot(id, tick, 3));
            order.truncate(lost);
            self.kept.soldiers.retain(|id| !order.contains(id));
            if now.battle != before.battle || now.away < before.away {
                self.note(War, &order, tick, known, false);
            }
        }

        let sick = now.sick.min(self.kept.living.len());
        if sick > self.kept.ill.len() && now.sick > before.sick {
            let ill: HashSet<u32> = self.kept.ill.iter().copied().collect();
            let new = self.choose(sick - ill.len(), tick, known, |id| if ill.contains(&id) { u8::MAX } else { 0 });
            self.note(Illness, &new, tick, known, true);
            self.kept.ill.extend(&new);
        }
    }

    /// So many of the living: those with the lowest rank first, and by lot among equals. The children and the
    /// specialists come last. Nobody of rank 255.
    fn choose(&self, count: usize, tick: u64, known: &Known, rank: impl Fn(u32) -> u8) -> Vec<u32> {
        if count == 0 {
            return Vec::new();
        }
        let mut order: Vec<_> = self
            .kept
            .living
            .iter()
            .filter(|&&id| rank(id) < u8::MAX)
            .map(|&id| (id < SPECIALISTS, known.is_child(id), rank(id), lot(id, tick, 1), id))
            .collect();
        order.sort_unstable();
        order.into_iter().take(count).map(|(.., id)| id).collect()
    }

    fn leave(&mut self, gone: &[u32]) {
        if !gone.is_empty() {
            self.kept.living.retain(|id| !gone.contains(id));
            self.kept.ill.retain(|id| !gone.contains(id));
        }
    }

    /// Remembers to tell of them. No child is named: they are only counted.
    fn note(&mut self, fate: Fate, who: &[u32], tick: u64, known: &Known, villagers: bool) {
        let waiting = &mut self.waiting[fate as usize];
        if waiting.count == 0 {
            waiting.since = tick;
        }
        waiting.count += who.len();
        for &id in who.iter().filter(|&&id| !(villagers && known.is_child(id))) {
            let called = name(id, known.hall.x, known.hall.y);
            // ("the 2nd" is title enough)
            let called = match known.trade(id).filter(|_| villagers && !called.contains(" the ")) {
                Some(trade) => format!("{called} the {trade}"),
                None => called,
            };
            waiting.who.push((id, called));
        }
    }

    fn tell(&mut self, fate: Fate, tick: u64, before: &str) -> Option<Line> {
        let waiting = &mut self.waiting[fate as usize];
        let (who, count) = (std::mem::take(&mut waiting.who), std::mem::take(&mut waiting.count));
        waiting.told = Some(tick);
        if count == 0 {
            return None;
        }
        let names: Vec<String> = who.into_iter().map(|(_, name)| name).collect();
        let text = format!("{before}{}", fate.line(&listed(names, count), count > 1));
        let tone = if matches!(fate, OldAge | Recruited) { Tone::Info } else { Tone::Bad };
        Some(Line { text, tone, quiet: fate == Recruited })
    }
}

/// "a, b and c", or "a, b and 7 others".
fn listed(mut names: Vec<String>, count: usize) -> String {
    if names.is_empty() {
        return if count == 1 { "A villager".into() } else { format!("{count} villagers") };
    }
    if count > 3 || names.len() < count {
        names.truncate(2);
        let others = count - names.len();
        names.push(if others == 1 { "1 other".into() } else { format!("{others} others") });
    }
    crate::discovery::list(&names)
}

/// What is known of the villagers: what they do, and where their village is, which their names go by.
struct Known<'a> {
    rows: HashMap<u32, &'a RosterRow>,
    hall: Vec2,
}

impl Known<'_> {
    fn is_child(&self, id: u32) -> bool {
        self.rows.get(&id).map_or_else(|| young(id), |row| row.child)
    }

    fn trade(&self, id: u32) -> Option<&'static str> {
        trade(self.rows.get(&id)?.kind)
    }
}

fn default<T: Default>() -> T {
    T::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(people: usize) -> Counts {
        Counts { tick: 100, people, sick: 0, soldiers: 0, came: people as u32, enlisted: 0, left: 0, died: [0; 5], away: 0, battle: -1 }
    }

    fn rows(register: &Register) -> Vec<RosterRow> {
        let row = |&id: &u32| RosterRow { id, name: String::new(), kind: if id == 12 { 43 } else { 15 }, job: None, child: young(id), ill: false };
        register.living().iter().map(row).collect()
    }

    fn village(people: usize) -> (Register, Counts) {
        let mut register = Register { kept: Kept::default(), path: None, seen: None, waiting: default() };
        let now = counts(people);
        assert!(told(&mut register, &now, &mut Vec::new()).is_empty(), "whoever was there is no news");
        assert_eq!(register.living().len(), people);
        (register, now)
    }

    fn told(register: &mut Register, now: &Counts, events: &mut Vec<i32>) -> Vec<Line> {
        let rows = rows(register);
        let known = Known { rows: rows.iter().map(|row| (row.id, row)).collect(), hall: Vec2::ZERO };
        register.take(now, &known, events)
    }

    #[test]
    fn the_sick_are_the_ones_who_die_of_the_plague() {
        let (mut register, mut now) = village(60);
        (now.tick, now.sick) = (120, 5);
        let mut events = vec![1, 5, 0, 120, 8, 0, 0, 120];
        let lines = told(&mut register, &now, &mut events);
        assert_eq!(events, [8, 0, 0, 120], "the fire is still told, the plague with a name");
        assert_eq!(lines.len(), 1);
        assert!(lines[0].text.starts_with("Plague breaks out! ") && lines[0].text.ends_with(" and 3 others have fallen ill."), "{}", lines[0].text);
        assert_eq!((lines[0].tone, lines[0].quiet), (Tone::Bad, false));
        let ill = register.kept.ill.clone();
        assert!(ill.len() == 5 && ill.iter().all(|&id| id >= SPECIALISTS && !young(id) && register.is_ill(id)));

        (now.tick, now.sick, now.people, now.died[1]) = (144, 4, 59, 1);
        let lines = told(&mut register, &now, &mut Vec::new());
        assert_eq!(lines.len(), 1);
        assert!(lines[0].text.ends_with(" has died of the plague."), "{}", lines[0].text);
        let dead: Vec<u32> = ill.iter().copied().filter(|id| !register.living().contains(id)).collect();
        assert_eq!(dead.len(), 1, "one of the sick");
        assert!(lines[0].text.starts_with(&name(dead[0], 0.0, 0.0)));
        assert_eq!(register.kept.ill.len(), 4);

        // more of the same waits, so that the bell does not ring all day
        (now.tick, now.sick, now.people, now.died[1]) = (168, 9, 57, 3);
        assert!(told(&mut register, &now, &mut Vec::new()).is_empty());
        now.tick = 264;
        let lines = told(&mut register, &now, &mut Vec::new());
        assert_eq!(lines.len(), 2);
        assert!(lines[0].text.ends_with(" have died of the plague.") && lines[1].text.ends_with(" have fallen ill."));
        // and they get well without a word
        (now.tick, now.sick) = (300, 0);
        assert!(told(&mut register, &now, &mut Vec::new()).is_empty() && register.kept.ill.is_empty());
    }

    #[test]
    fn recruits_are_named_together_and_fall_as_soldiers() {
        let (mut register, mut now) = village(40);
        (now.tick, now.enlisted, now.people, now.soldiers) = (101, 2, 38, 2);
        assert!(told(&mut register, &now, &mut Vec::new()).is_empty(), "more may follow");
        (now.tick, now.enlisted, now.people, now.soldiers) = (102, 3, 37, 3);
        assert!(told(&mut register, &now, &mut Vec::new()).is_empty());
        // one of them is called back before it was told
        (now.tick, now.enlisted, now.people, now.soldiers) = (103, 2, 38, 2);
        told(&mut register, &now, &mut Vec::new());
        now.tick = 105;
        let lines = told(&mut register, &now, &mut Vec::new());
        assert_eq!(lines.len(), 1);
        assert!(lines[0].quiet && lines[0].text.ends_with(" have joined the army.") && lines[0].text.matches(" and ").count() == 1);
        let soldiers = register.kept.soldiers.clone();
        assert!(soldiers.len() == 2 && register.living().len() == 38 && !soldiers.contains(&12), "the baker stays at the oven");

        (now.tick, now.soldiers, now.battle) = (200, 1, 4);
        let lines = told(&mut register, &now, &mut Vec::new());
        assert_eq!(lines.len(), 1);
        assert!(lines[0].text.ends_with(" has fallen in battle.") && !lines[0].quiet);
        let gone = soldiers.iter().find(|id| !register.kept.soldiers.contains(id)).unwrap();
        assert!(lines[0].text.starts_with(&name(*gone, 0.0, 0.0)), "somebody who was recruited: {}", lines[0].text);

        // who walks off without a battle did not fall
        (now.tick, now.soldiers) = (201, 0);
        assert!(told(&mut register, &now, &mut Vec::new()).is_empty());
    }

    #[test]
    fn a_line_for_every_way_to_go() {
        let (mut register, mut now) = village(50);
        (now.tick, now.people, now.died) = (130, 46, [1, 0, 1, 1, 1]);
        let mut events = vec![5, 1, 0, 130, 16, 1, 0, 130];
        let lines = told(&mut register, &now, &mut events);
        assert!(events.is_empty());
        let ends = [" has died of old age.", " has starved to death.", " has frozen to death.", " has fallen in battle."];
        assert_eq!(lines.len(), 4);
        assert!(lines.iter().zip(ends).all(|(line, end)| line.text.ends_with(end)), "{lines:?}");
        assert!(lines[1].text.starts_with("Famine! ") && lines[2].text.starts_with("No firewood! "));
        assert_eq!(register.living().len(), 46);
        assert!((0..SPECIALISTS).all(|id| register.living().contains(&id)), "the specialists stay to the last");

        // nobody is named twice, and who comes has a name of their own
        (now.tick, now.people, now.came) = (140, 48, 52);
        assert!(told(&mut register, &now, &mut Vec::new()).is_empty());
        assert_eq!(register.living()[46..], [50, 51]);
        assert!(register.kept.is_sound());

        // another village
        let other = Counts { tick: 3, ..counts(10) };
        assert!(told(&mut register, &other, &mut Vec::new()).is_empty());
        assert_eq!(register.living(), (0..10).collect::<Vec<u32>>());
    }

    #[test]
    fn names_are_listed_short() {
        let names = |n: usize| (0..n).map(|i| ["Jan the miller", "Griet", "Piet", "Lien"][i].to_string()).collect::<Vec<_>>();
        assert_eq!(listed(names(1), 1), "Jan the miller");
        assert_eq!(listed(names(3), 3), "Jan the miller, Griet and Piet");
        assert_eq!(listed(names(4), 4), "Jan the miller, Griet and 2 others");
        assert_eq!(listed(names(1), 2), "Jan the miller and 1 other");
        assert_eq!(listed(Vec::new(), 1), "A villager");
        assert_eq!(listed(Vec::new(), 3), "3 villagers");
    }

    #[test]
    fn every_day_is_written_down_once() {
        let (mut register, _) = village(5);
        for tick in 0..3 * DAYS as u32 {
            register.write_down(Day { day: tick / 2 + 1, people: tick, ..Day::default() });
        }
        let days = register.days();
        assert!(days.len() <= DAYS && days.is_sorted_by(|a, b| a.day < b.day));
        assert_eq!((days[0].day, days.last().unwrap().day), (1, 3 * DAYS as u32 / 2));
        assert_eq!(days.last().unwrap().people, 3 * DAYS as u32 - 1, "the end of the day counts");
        register.write_down(Day { day: 10, ..Day::default() });
        assert_eq!(register.days().last().unwrap().day, 10, "an older save");
    }

    #[test]
    fn the_register_is_kept_beside_the_save() {
        let save = std::env::temp_dir().join(format!("flanders-register-{}.save", std::process::id()));
        let mut world = World::new(1337, 0, 0);
        world.step();
        let mut register = Register::new(&world, Some(&save));
        register.kept.living.remove(8);
        let id = register.kept.comes();
        register.kept.living.push(id);
        register.save();
        assert_eq!(Register::new(&world, Some(&save)).kept, register.kept);
        std::fs::write(path_beside(&save), br#"{"next":3,"living":[1,1,9]}"#).unwrap();
        let again = Register::new(&world, Some(&save));
        assert!(again.kept.is_sound() && again.living().len() == world.population() as usize, "a damaged one gives new names");
        std::fs::remove_file(path_beside(&save)).unwrap();
    }
}
