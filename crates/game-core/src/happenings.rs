//! What comes along. Every few days something happens in the village that asks for a decision: strangers at the gate, a thief, minstrels, rats in the granary, somebody with a relic to sell, a
//! merchant who looks for partners, a master mason, foul water, the harvest home. Each comes only when it makes sense (rats want grain, a feast wants an autumn), and not again for `AGAIN` days.
//! Most cost little and give little; two are a gamble. The last answer is always the careful one: it is taken when the lord says nothing.
//!
//! And a **tournament**, which the lord can hold himself (`realm_act` 10) or is asked for: a day of jousting for a village with a stable and knights. It costs coins and grain, cheers the people,
//! is remembered by every village that knows this one, and adds to its renown.
use super::*;

pub const CH_STRANGERS: u8 = 11;
pub const CH_THIEF: u8 = 12;
pub const CH_MINSTRELS: u8 = 13;
pub const CH_RATS: u8 = 14;
pub const CH_RELIC: u8 = 15;
pub const CH_SHIP: u8 = 16;
pub const CH_MASON: u8 = 17;
pub const CH_WATER: u8 = 18;
pub const CH_FEAST: u8 = 19;
pub const CH_TOURNEY: u8 = 20;
const KINDS: usize = 10;

/// Nothing comes along before this day.
pub const FROM_DAY: u64 = 4;
/// So many days pass between two of them, and up to `SPREAD` more.
pub const EVERY: u64 = 4;
const SPREAD: u32 = 4;
/// The same does not come again for so many days.
pub const AGAIN: u64 = 26;

/// What a tournament takes: knights at home, coins and grain, and so many days since the last.
pub const TOURNEY_KNIGHTS: u32 = 2;
pub const TOURNEY_COST: [(u8, i32); 2] = [(GD, 100), (GR, 80)];
pub const TOURNEY_EVERY: u64 = 12;
/// How long it lasts.
pub const TOURNEY_TIME: u64 = DAY;
/// Renown for each, for the first few.
const TOURNEY_RENOWN: u32 = 12;
const TOURNEYS_COUNT: u32 = 5;

/// What became of it (EV_HAPPENED's `a`; `b` is a number).
pub const HAP_RELIC_TRUE: i32 = 1;
pub const HAP_RELIC_FALSE: i32 = 2;
pub const HAP_SHIP_BACK: i32 = 3;
pub const HAP_SHIP_LOST: i32 = 4;
pub const HAP_THIEF_AGAIN: i32 = 5;
pub const HAP_TOURNEY: i32 = 6;
/// A knight of the village won it, or a guest (`b`: which one).
pub const HAP_TOURNEY_OURS: i32 = 7;
pub const HAP_TOURNEY_GUEST: i32 = 8;
pub const HAP_TOURNEY_BROKEN: i32 = 9;
/// How many knights ride as guests (their names are the game's).
pub const GUESTS: u32 = 8;

/// A tournament that is being held.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Tourney { pub from: u64, pub until: u64, pub knights: u32, pub luck: u32 }

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Happenings {
    /// The first day on which something may come along again (0: not worked out yet).
    next: u64,
    /// The day after each last came.
    seen: [u64; KINDS],
    /// What the one that waits is about: how many strangers, how much grain, how many fall ill.
    about: i32,
    /// When the ship is due, and the coins put into it.
    ship: Option<(u64, i32)>,
    mason_until: u64,
    pub tourney: Option<Tourney>,
    /// How many were held, and the day after the last.
    pub held: u32,
    last: u64,
}

/// (Those of the Church come after these, and then those of the thieves: faith.rs, crime.rs.)
pub fn is_happening(kind: u8) -> bool { (CH_STRANGERS..=crime::CH_MOB).contains(&kind) }

impl Happenings {
    pub(crate) fn valid(&self, tick: u64) -> bool {
        let day = tick / DAY + 1;
        self.next <= day + 60 && self.seen.iter().all(|&d| d <= day) && (0..=1000).contains(&self.about) && self.last <= day && self.mason_until <= tick + 60 * DAY
            && self.ship.is_none_or(|(due, coins)| due <= tick + 60 * DAY && (0..=1000).contains(&coins))
            && self.tourney.is_none_or(|t| t.from <= tick && t.until > t.from && t.until - t.from <= TOURNEY_TIME && t.knights <= 100_000)
    }
    pub(crate) fn mix(&self, mix: &mut dyn FnMut(u64)) {
        if *self == Self::default() { return; }
        mix(self.next); for &d in &self.seen { mix(d); }
        mix(self.about as u64); mix(self.mason_until); mix(self.held as u64); mix(self.last);
        if let Some((due, coins)) = self.ship { mix(due); mix(coins as u64); }
        if let Some(t) = self.tourney { mix(t.from); mix(t.until); mix(t.knights as u64 | (t.luck as u64) << 32); }
    }
}

impl World {
    /// What the decision that waits is about, for its text (0: nothing to count).
    pub fn choice_about(&self) -> i32 { if self.choice.is_some_and(|(k, _)| is_happening(k)) { self.happenings.about } else { 0 } }
    pub fn tourney(&self) -> Option<Tourney> { self.happenings.tourney }
    /// How many tournaments this village has held.
    pub fn tourneys_held(&self) -> u32 { self.happenings.held }
    /// How many days until the ship is due that the village has a share in, and the coins put into it.
    pub fn ship_out(&self) -> Option<(u64, i32)> { self.happenings.ship.map(|(due, coins)| (due.saturating_sub(self.tick).div_ceil(DAY), coins)) }
    /// A master mason stays for so many days.
    pub(crate) fn mason_stays(&mut self, days: u64) { self.happenings.mason_until = self.happenings.mason_until.max(self.tick + days * DAY); }
    /// How long the master mason still stays, in ticks.
    pub fn mason_stays_for(&self) -> u64 { self.happenings.mason_until.saturating_sub(self.tick) }
    pub(crate) fn mason_here(&self) -> bool { self.tick < self.happenings.mason_until }
    pub(crate) fn tourney_renown(&self) -> u32 { TOURNEY_RENOWN * self.happenings.held.min(TOURNEYS_COUNT) }

    /// Lifts the spirits (or lowers them) on top of what still lasts, within bounds.
    pub(crate) fn cheer(&mut self, by: i32, days: u64) {
        let now = if self.tick < self.mood_until { self.mood } else { 0 };
        self.mood = (now + by).clamp(-8, 12);
        self.mood_until = if now == 0 { 0 } else { self.mood_until }.max(self.tick + days * DAY);
    }

    /// Whether this can come along now.
    fn could_happen(&self, kind: u8) -> bool {
        let (pop, stock) = (self.population, |r: u8| self.stock[r as usize]);
        match kind {
            CH_STRANGERS => pop > 15 && self.capacity() >= pop + 5 && self.food() > pop as i32,
            CH_THIEF => pop > 18 && stock(GR) > 80,
            CH_MINSTRELS => pop > 12,
            CH_RATS => stock(GR) > 200,
            CH_RELIC => pop > 20 && self.buildings.iter().any(|b| b.kind == CHAPEL && b.hp > 0.0),
            CH_SHIP => pop > 25 && self.happenings.ship.is_none() && stock(GD) >= 60,
            CH_MASON => pop > 20 && !self.pending_work().is_empty(),
            CH_WATER => pop > 25,
            CH_FEAST => pop > 12 && self.season() == 2 && self.food() > 5 * pop as i32,
            CH_TOURNEY => self.tourney_refusal() == 0,
            k if faith::is_faith_choice(k) => self.faith_event_could(k),
            k if crime::is_crime_choice(k) => self.crime_event_could(k),
            _ => false,
        }
    }

    /// Once a day: has something come along?
    pub(crate) fn happenings_day(&mut self, day: u64) {
        if self.choice.is_some() || day < FROM_DAY || self.battle.is_some() || self.raid_warning_ticks > 0 { return; }
        if self.happenings.next == 0 { self.happenings.next = day + self.rng.range(3) as u64; }
        if day < self.happenings.next { return; }
        let kinds: Vec<u8> = (CH_STRANGERS..=crime::CH_MOB).filter(|&k| {
            let seen = *self.seen_last(k);
            (seen == 0 || day + 1 >= seen + AGAIN) && self.could_happen(k)
        }).collect();
        if kinds.is_empty() { return; }
        let kind = kinds[self.rng.range(kinds.len() as u32) as usize];
        let luck = self.rng.range(1000) as i32;
        self.happenings.about = match kind {
            CH_STRANGERS => (5 + luck % 5).min(self.capacity().saturating_sub(self.population) as i32),
            CH_RATS => (self.stock[GR as usize] / 4).min(300),
            CH_WATER => (3 + luck % 5).min(self.population as i32 / 4),
            CH_FEAST => (self.population as i32 * 2).clamp(40, 300),
            k if crime::is_crime_choice(k) => self.crime_event_about(k),
            _ => 0,
        };
        *self.seen_last(kind) = day + 1;
        self.happenings.next = day + EVERY + self.rng.range(SPREAD) as u64;
        self.offer(kind);
    }

    /// The day after this one last came.
    fn seen_last(&mut self, kind: u8) -> &mut u64 { if crime::is_crime_choice(kind) { &mut self.crime.seen[(kind - crime::CH_CLOAK) as usize] } else if faith::is_faith_choice(kind) { &mut self.faith.seen[(kind - faith::CH_PILGRIMS) as usize] } else { &mut self.happenings.seen[(kind - CH_STRANGERS) as usize] } }

    pub(crate) fn happening_options(kind: u8) -> u32 { match kind { k if faith::is_faith_choice(k) => Self::faith_event_options(k), k if crime::is_crime_choice(k) => Self::crime_event_options(k), CH_RELIC | CH_MASON | CH_FEAST | CH_TOURNEY => 2, _ => 3 } }
    pub(crate) fn happening_cost(&self, kind: u8, opt: u8) -> Vec<i32> {
        let cost: &[(u8, i32)] = match (kind, opt) {
            (CH_STRANGERS, 0) => &[(GR, 45)],
            (CH_STRANGERS, 1) => &[(GR, 20)],
            (CH_MINSTRELS, 0) => &[(GD, 25)],
            (CH_MINSTRELS, 1) => &[(GR, 30)],
            (CH_RATS, 0) => &[(GD, 15)],
            (CH_RELIC, 0) => &[(GD, 40)],
            (CH_SHIP, 0) => &[(GD, 60)],
            (CH_SHIP, 1) => &[(GD, 150)],
            (CH_MASON, 0) => &[(GD, 50), (GR, 30)],
            (CH_WATER, 0) => &[(ST, 20), (W, 10)],
            (CH_WATER, 1) => &[(W, 40)],
            (CH_FEAST, 0) => return vec![GR as i32, self.happenings.about],
            (CH_TOURNEY, 0) => &TOURNEY_COST,
            _ if crime::is_crime_choice(kind) => return self.crime_event_cost(kind, opt, self.happenings.about),
            _ => Self::faith_event_cost(kind, opt),
        };
        cost.iter().flat_map(|&(r, n)| [r as i32, n]).collect()
    }
    /// The answer to one of them; what it costs has been paid.
    pub(crate) fn happening_answer(&mut self, kind: u8, opt: u8) {
        let about = self.happenings.about.max(0);
        match (kind, opt) {
            (CH_STRANGERS, 0) => { self.arrive(about as u32); self.honour = (self.honour + 1).min(100); self.cheer(2, 8); }
            (CH_STRANGERS, 1) => self.cheer(2, 4),
            (CH_STRANGERS, _) => self.cheer(-3, 4),
            (CH_THIEF, 0) => {
                self.cheer(4, 6);
                if self.rng.range(3) == 0 { let n = self.stock[GR as usize].min(40); self.stock[GR as usize] -= n; self.push_event(EV_HAPPENED, HAP_THIEF_AGAIN, n); }
            }
            (CH_THIEF, 1) => { self.earn(GD, 15); self.cheer(-3, 5); }
            (CH_THIEF, _) => self.earn(GR, 20),
            (CH_MINSTRELS, 0) => self.cheer(7, 7),
            (CH_MINSTRELS, 1) => self.cheer(4, 5),
            (CH_RATS, 1 | 2) => { let n = if opt == 1 { about * 2 / 5 } else { about }.min(self.stock[GR as usize]).max(0); self.stock[GR as usize] -= n; }
            (CH_RELIC, 0) => {
                if self.rng.range(100) < 60 { self.devotion = (self.devotion + 30).min(100); self.cheer(6, 10); self.push_event(EV_HAPPENED, HAP_RELIC_TRUE, 0); }
                else { self.cheer(-2, 4); self.push_event(EV_HAPPENED, HAP_RELIC_FALSE, 0); }
            }
            (CH_SHIP, 0 | 1) => { let days = 5 + self.rng.range(4) as u64; self.happenings.ship = Some((self.tick + days * DAY, if opt == 0 { 60 } else { 150 })); }
            (CH_MASON, 0) => self.happenings.mason_until = self.tick + 5 * DAY,
            (CH_WATER, 2) => self.sick = (self.sick + about as u32).min(self.population),
            (CH_FEAST, 0) => self.cheer(9, 8),
            (CH_TOURNEY, 0) => self.open_lists(),
            _ if faith::is_faith_choice(kind) => self.faith_event_answer(kind, opt),
            _ if crime::is_crime_choice(kind) => self.crime_event_answer(kind, opt),
            _ => {}
        }
        self.happenings.about = 0;
    }
    #[cfg(test)]
    pub(crate) fn happenings_about(&mut self, about: i32) { self.happenings.about = about; }
    /// Something is given to the village outside its daily work.
    pub(crate) fn earn(&mut self, r: u8, n: i32) { let cap = self.storage_cap(); self.stock[r as usize] = Self::add_capped(self.stock[r as usize], n, cap); }

    /// Whether the lord may hold a tournament: 0 he may, -1 one is being held, -3 no stable, -4 a fight is on or coming, -5 too few knights at home, -20 too soon after the last.
    pub fn tourney_refusal(&self) -> i32 {
        if self.happenings.tourney.is_some() { return -1; }
        if !self.buildings.iter().any(|b| b.kind == STABLE && b.hp > 0.0 && b.burning <= 0.0) { return -3; }
        if self.battle.is_some() || self.raid_warning_ticks > 0 { return -4; }
        if self.army[3] < TOURNEY_KNIGHTS { return -5; }
        if self.tourney_wait() > 0 { return -20; }
        0
    }
    /// How many days until the next can be held.
    pub fn tourney_wait(&self) -> u64 { if self.happenings.last == 0 { 0 } else { (self.happenings.last - 1 + TOURNEY_EVERY).saturating_sub(self.tick / DAY) } }
    /// The lord calls a tournament: 0 done, -6 too poor, or `tourney_refusal`.
    pub(crate) fn hold_tourney(&mut self) -> i32 {
        let no = self.tourney_refusal(); if no != 0 { return no; }
        if TOURNEY_COST.iter().any(|&(r, n)| self.stock[r as usize] < n) { return -6; }
        for (r, n) in TOURNEY_COST { self.stock[r as usize] -= n; }
        if matches!(self.choice, Some((CH_TOURNEY, _))) { self.choice = None; }   // (it was being asked for)
        self.open_lists(); 0
    }
    fn open_lists(&mut self) {
        if self.tourney_refusal() != 0 { return; }
        let luck = self.rng.range(1 << 20);
        self.happenings.tourney = Some(Tourney { from: self.tick, until: self.tick + TOURNEY_TIME, knights: self.army[3], luck });
        self.happenings.last = self.tick / DAY + 1;
        self.cheer(8, 8);
        self.push_event(EV_HAPPENED, HAP_TOURNEY, self.army[3] as i32);
    }
    /// Who wins the tournament that is being held: a knight of the village or the guest with this number. The more knights ride for the village, the better its chance.
    pub fn tourney_champion(&self) -> Option<Option<u32>> {
        let t = self.happenings.tourney?;
        let ours = 20 + 5 * t.knights.min(8);
        Some(if t.luck % 100 < ours { None } else { Some(t.luck / 100 % GUESTS) })
    }

    /// Every tick: the ship comes in, and a tournament ends.
    pub(crate) fn happenings_step(&mut self) {
        if let Some((_, coins)) = self.happenings.ship.filter(|&(due, _)| self.tick >= due) {
            self.happenings.ship = None;
            if self.rng.range(100) < 72 { let n = coins * 11 / 5; let cap = self.storage_cap(); self.gain(ledger::EX_OTHER, GD, n, cap); self.push_event(EV_HAPPENED, HAP_SHIP_BACK, n); }
            else { self.push_event(EV_HAPPENED, HAP_SHIP_LOST, coins); }
        }
        let Some(t) = self.happenings.tourney else { return };
        if self.battle.is_some() { self.happenings.tourney = None; self.push_event(EV_HAPPENED, HAP_TOURNEY_BROKEN, 0); return; }
        if self.tick < t.until { return; }
        let champion = self.tourney_champion().flatten();
        self.happenings.tourney = None;
        self.happenings.held = self.happenings.held.saturating_add(1);
        let known = self.opinion_tags();
        for &tag in &known { self.opinion_add(tag, OP_GIFT, 4); }
        // (the guests eat, drink and buy)
        let coins = (self.population as i32 / 4 + 5 * known.len() as i32).min(70); let cap = self.storage_cap();
        self.gain(ledger::EX_OTHER, GD, coins, cap);
        match champion {
            None => { self.vets[3] = (self.vets[3] + 1).min(self.army[3]); self.cheer(2, 8); self.push_event(EV_HAPPENED, HAP_TOURNEY_OURS, coins); }
            Some(guest) => self.push_event(EV_HAPPENED, HAP_TOURNEY_GUEST, guest as i32 | coins << 8),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn village() -> World {
        let mut w = World::new(1337, 0, 0);
        w.cheat(3, 0, 0);
        for (k, x, y) in [(HOUSE, 12, 4), (HOUSE, 18, 8), (HOUSE, 24, 12), (HOUSE, 12, 14), (HOUSE, 30, 4), (HOUSE, 36, 10), (HOUSE, 6, 22), (HOUSE, 16, 24)] { w.place(k, x, y, 0); }
        w.population = 30; w.arrived = 20;
        w
    }
    fn asked(w: &mut World, kind: u8, about: i32) { w.choice = None; w.happenings.about = about; w.offer(kind); assert_eq!(w.choice_flat()[0], kind as i32); }

    #[test]
    fn something_comes_along_every_few_days_and_not_twice_the_same() {
        let mut w = village(); let mut came = vec![];
        for _ in 0..(40 * DAY) {
            w.step();
            w.battle = None; w.raid_warning_ticks = 0;
            if let Some(&k) = w.choice_flat().first() { if is_happening(k as u8) { came.push((k, w.tick / DAY)); } w.choice = None; }
            if w.tick % DAY == 0 { w.cheat(3, 0, 0); }
        }
        assert!((5..=10).contains(&came.len()), "{came:?}");
        assert!(came[0].1 >= FROM_DAY);
        assert!(came.windows(2).all(|two| two[1].1 >= two[0].1 + EVERY), "{came:?}");
        for (i, a) in came.iter().enumerate() { for b in &came[i + 1..] { assert!(a.0 != b.0 || b.1 >= a.1 + AGAIN - 1, "{came:?}"); } }
    }

    #[test]
    fn every_answer_can_be_given_and_the_last_is_free() {
        for kind in CH_STRANGERS..=crime::CH_MOB {
            for opt in 0..World::happening_options(kind) as u8 {
                let mut w = village(); asked(&mut w, kind, 5);
                assert_eq!(w.choose(opt), 0, "{kind} {opt}");
                assert!(w.choice_flat().is_empty());
                assert_eq!(w.ledger_population(), w.population as i64, "{kind} {opt}");
                assert!(w.stock.iter().all(|&n| n >= 0));
            }
            let w = village();
            assert!(w.happening_cost(kind, World::happening_options(kind) as u8 - 1).is_empty(), "{kind}");
        }
    }

    #[test]
    fn strangers_come_to_live_here_and_rats_eat_what_they_can() {
        let mut w = village(); asked(&mut w, CH_STRANGERS, 7);
        let (people, grain) = (w.population, w.stock[GR as usize]);
        w.choose(0); assert_eq!((w.population, w.stock[GR as usize]), (people + 7, grain - 45));
        let mut w = village(); w.stock[GR as usize] = 100; asked(&mut w, CH_RATS, 300);
        w.choose(2); assert_eq!(w.stock[GR as usize], 0);
        let mut w = village(); let grain = w.stock[GR as usize]; asked(&mut w, CH_RATS, 100);
        w.choose(0); assert_eq!(w.stock[GR as usize], grain);
    }

    #[test]
    fn a_ship_comes_back_with_more_or_not_at_all() {
        let (mut back, mut lost) = (0, 0);
        for luck in 0..40u64 {
            let mut w = village(); w.rng = Rng(luck * 7919 + 1); asked(&mut w, CH_SHIP, 0);
            w.choose(0);
            let due = w.happenings.ship.unwrap().0; assert!((5..=8).contains(&((due - w.tick) / DAY)));
            w.stock[GD as usize] = 0; w.tick = due; w.happenings_step();
            if w.stock[GD as usize] == 132 { back += 1; } else { assert_eq!(w.stock[GD as usize], 0); lost += 1; }
            assert!(w.ship_out().is_none());
        }
        assert!(back > 20 && lost > 4, "{back} back, {lost} lost");
    }

    #[test]
    fn a_tournament_wants_a_stable_knights_and_money() {
        let mut w = village(); w.army = [0; NK];
        assert_eq!(w.realm_act(10, 0), -3);
        w.population += 40; w.arrived += 40;
        assert!(w.place(STABLE, -16, 0, 0) >= 0);
        assert_eq!(w.realm_act(10, 0), -5);
        w.army[3] = 4; w.stock[GD as usize] = 20; assert_eq!(w.realm_act(10, 0), -6);
        w.stock[GD as usize] = 500; let calm = w.happiness();
        assert_eq!(w.realm_act(10, 0), 0);
        assert!(w.stock[GD as usize] == 400 && w.happiness() > calm && w.tourney().is_some());
        assert_eq!(w.realm_act(10, 0), -1);
        // it is saved and goes on as it was
        let mut other = world_restore(&w.snapshot()).unwrap();
        assert_eq!(other.state_hash(), w.state_hash());
        assert_eq!(w.tourney_renown(), 0);
        for _ in 0..=TOURNEY_TIME { w.step(); other.step(); w.raid_warning_ticks = 0; other.raid_warning_ticks = 0; }
        assert!(w.tourney().is_none() && w.happenings.held == 1 && other.state_hash() == w.state_hash());
        // (the people of the village count for renown too, and some may have left on the day itself)
        assert_eq!(w.tourney_renown(), TOURNEY_RENOWN);
        let renown = w.renown(); w.happenings.held = 0; assert_eq!(w.renown(), renown - TOURNEY_RENOWN); w.happenings.held = 1;
        assert_eq!(w.realm_act(10, 0), -20);
        w.tick += TOURNEY_EVERY * DAY; assert_eq!(w.tourney_refusal(), 0);
    }

    #[test]
    fn a_village_without_any_of_this_is_saved_as_before() {
        let mut w = village(); w.stock[cloth::FIRST_GOODS..].fill(0); assert!(w.snapshot()[7] < b'Q');
        w.happenings.mason_until = 40; let saved = w.snapshot();
        assert_eq!(saved[7], b'Q');
        assert_eq!(world_restore(&saved).unwrap().happenings, w.happenings);
        w.happenings.mason_until = u64::MAX; assert!(world_restore(&w.snapshot()).is_none());
    }
}
