//! Crime: thieves in the village, the prison that holds them, and the guild of thieves in its den at the edge of the old land (docs/THIEVES.md) as a fourth power beside the Crown, the Church and the
//! Great Harbour.
//!
//! It begins when a village is worth stealing from (`FROM_PEOPLE`, `FROM_DAY`). From then on:
//! * **Crime** is one number from 0 to 100 (`level`). It creeps a few points a day towards what the village makes of itself (`crime_causes`): many people, unrest, hunger, idle hands and a full chest
//!   raise it, and a court, soldiers at home, watchtowers and above all a staffed prison lower it. It costs happiness.
//! * **Thefts** come more often the more crime there is. A thief takes a share of one good. He may be caught (`catch_chance`): then the goods come back, and he goes to **prison** when there is room.
//! * **Prisoners** eat, and wait for the lord's verdict (`V_*`): let go, fined, in the pillory, put to work, or hanged. A prison without guards leaks.
//! * **The guild** can be paid to leave the village alone, can be hired against another village (`JOBS`), sells what fell off a cart, and its den can be raided with soldiers.
//!
//! Whoever is robbed works out himself what is taken and whether the thief is caught (`crime_act` 7), as with wrath from heaven (faith.rs). The rolls are hashes of the seed, the village's place and the
//! tick, never the village's own luck.
use super::*;

/// The tag of the guild, beside those of the Crown, the Church and the Great Harbour.
pub const GUILD: i32 = -5;

/// A village is worth a thief's while from so many people and from this day on.
pub const FROM_PEOPLE: u32 = 25;
pub const FROM_DAY: u64 = 7;
/// Crime moves by at most so much a day.
const CREEP: i32 = 4;
/// Below this nobody steals.
pub const QUIET: i32 = 8;
/// Happiness lost: one for so many points of crime.
const GLOOM: i32 = 8;
/// So many days at least between two thefts by thieves of the village itself.
const BREATH: u64 = 2;

/// How many prisoners a prison holds for each tier.
pub const CELLS: usize = 3;
/// How long a prisoner is held who gets no verdict, and one who was put to work.
pub const HELD: u64 = 8 * DAY;
pub const WORKED: u64 = 6 * DAY;
/// What a prisoner at work brings a day.
const LABOUR: i32 = 5;
pub const FINE: i32 = 30;

/// What he did.
pub const D_THEFT: u8 = 0;
pub const D_ARSON: u8 = 1;
pub const D_POISON: u8 = 2;
/// The guild's messenger, taken when he came for the money.
pub const D_ENVOY: u8 = 3;
/// He took part in nothing: somebody pointed at him.
pub const D_ACCUSED: u8 = 4;

pub const V_FREE: u8 = 0;
pub const V_FINE: u8 = 1;
pub const V_PILLORY: u8 = 2;
pub const V_WORK: u8 = 3;
pub const V_HANG: u8 = 4;
pub const N_VERDICTS: usize = 5;

/// What the guild can be hired for against another village: the price and after how many days it can be asked again.
#[derive(Clone, Copy, Debug)]
pub struct Job { pub price: i32, pub again: u64 }
pub const J_STEAL: u8 = 0;
pub const J_FIRE: u8 = 1;
pub const J_POISON: u8 = 2;
pub const N_JOBS: usize = 3;
pub const JOBS: [Job; N_JOBS] = [Job { price: 60, again: 3 }, Job { price: 140, again: 6 }, Job { price: 110, again: 6 }];
/// What the hirer gets of what was stolen (in percent): the guild keeps the rest.
pub const SHARE: i32 = 65;
/// No hired thief comes to a village before this day, nor within so many days of the last one.
pub const YOUNG: u64 = 10;
pub const LEFT_ALONE: u64 = 3;

/// What the guild asks to leave the village alone, and for how many days.
pub const SHIELD_DAYS: u64 = 6;
/// Soldiers it takes to raid the den, how long the guild lies low after it and how long it does no business with the village.
pub const RAIDERS: u32 = 15;
pub const RAID_EVERY: u64 = 10;
const LOW: u64 = 8;

/// What an event of the guild says (EV_CRIME's `a`; `b` is a number).
pub const CR_BEGUN: i32 = 1;      // the first thieves are about
pub const CR_STOLEN: i32 = 2;     // b = amount * 32 + resource
pub const CR_CAUGHT: i32 = 3;     // a thief was caught and is in prison: b = his number
pub const CR_FLOGGED: i32 = 4;    // ... but there is no room: he was flogged and let go
pub const CR_VERDICT: i32 = 5;    // b = prisoner's number * 8 + verdict
pub const CR_ESCAPED: i32 = 6;    // b = his number
pub const CR_SERVED: i32 = 7;     // his time is over: b = his number
pub const CR_PAID: i32 = 8;       // the guild leaves the village alone: b = days
pub const CR_FIRE: i32 = 9;       // hired men set fire to a building: b = which
pub const CR_POISON: i32 = 10;    // the well was poisoned: b = how many fell ill
pub const CR_FOILED: i32 = 11;    // a hired man was caught: b = the job (who sent him: `sent_by`)
pub const CR_RAIDED: i32 = 12;    // the den was raided: b = the gold found there
pub const CR_BEATEN: i32 = 13;    // the raid failed: b = the soldiers lost
pub const CR_BOUGHT: i32 = 14;    // bought from under a cloak: b = amount * 32 + resource
pub const CR_INNOCENT: i32 = 15;  // the hanged man had done nothing
pub const CR_HIRED: i32 = 16;     // this village hired the guild: b = the job

pub const CH_CLOAK: u8 = 27;      // a messenger of the guild wants money
pub const CH_FENCE: u8 = 28;      // goods that fell off a cart
pub const CH_MOB: u8 = 29;        // the crowd points at somebody
const EVENTS: usize = 3;
pub fn is_crime_choice(kind: u8) -> bool { (CH_CLOAK..=CH_MOB).contains(&kind) }

/// Somebody in the prison.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Prisoner {
    /// His number, which his name goes by.
    pub no: u32,
    pub deed: u8,
    /// The village that sent him (0: nobody).
    pub from: i32,
    pub since: u64,
    pub until: u64,
    /// He was put to work.
    pub works: bool,
}

/// A village's dealings with thieves (hashed, snapshot layout T).
#[derive(Clone, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Crime {
    pub begun: bool,
    /// From 0 (nobody locks the door) to 100.
    pub level: i32,
    pub prisoners: Vec<Prisoner>,
    /// How many were ever taken: the next prisoner's number.
    taken: u32,
    /// The day after the last theft.
    last: u64,
    /// Until when the guild leaves the village alone, and until when it does no business with it.
    pub paid_until: u64,
    pub sour_until: u64,
    /// From when each job can be asked for again, and the den raided.
    again: [u64; N_JOBS],
    raid_again: u64,
    /// Until when no hired thief comes here, and who sent the last one that was caught.
    safe: u64,
    sent_by: i32,
    /// The day after each event last came.
    pub(crate) seen: [u64; EVENTS],
    /// What lies under the cloak: a good and how much.
    offer: (u8, i32),
    pub thefts: u32,
    pub caught: u32,
    pub hanged: u32,
    pub hired: u32,
    pub raids: u32,
}

impl Crime {
    pub(crate) fn valid(&self, tick: u64) -> bool {
        let (day, far) = (tick / DAY + 1, tick + 60 * DAY);
        (0..=100).contains(&self.level) && self.prisoners.len() <= CELLS * 4 && self.prisoners.iter().all(|p| p.no < self.taken && p.deed <= D_ACCUSED && p.since <= tick && p.until > p.since && p.until <= far)
            && self.last <= day && self.paid_until <= far && self.sour_until <= far && self.again.iter().all(|&t| t <= far) && self.raid_again <= far && self.safe <= far
            && self.seen.iter().all(|&d| d <= day) && (self.offer.0 as usize) < N_RES && (0..=10_000).contains(&self.offer.1)
    }
    pub(crate) fn mix(&self, mix: &mut dyn FnMut(u64)) {
        if *self == Self::default() { return; }
        mix(self.begun as u64 | (self.level as u64) << 8 | (self.taken as u64) << 32);
        for p in &self.prisoners { mix(p.no as u64 | (p.deed as u64) << 32 | (p.works as u64) << 40); mix(p.from as i64 as u64); mix(p.since); mix(p.until); }
        for &t in self.again.iter().chain(&self.seen) { mix(t); }
        mix(self.last); mix(self.paid_until); mix(self.sour_until); mix(self.raid_again); mix(self.safe); mix(self.sent_by as i64 as u64);
        mix(self.offer.0 as u64 | (self.offer.1 as u64) << 8);
        mix(self.thefts as u64 | (self.caught as u64) << 32); mix(self.hanged as u64 | (self.hired as u64) << 32); mix(self.raids as u64);
    }
}

/// What a hired man did in the village he was sent to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Loot { pub how: i32, pub res: u8, pub amount: i32 }

impl World {
    pub fn crime(&self) -> &Crime { &self.crime }
    /// Who sent the last hired man that was caught here (0: nobody).
    pub fn sent_by(&self) -> i32 { self.crime.sent_by }
    fn thief_roll(&self, k: u64) -> u64 { (terrain::h01(self.seed ^ 0x7117 ^ self.tick.wrapping_mul(0x9E37_79B9), self.ox.wrapping_add(k as i32 * 7919), self.oy) * 1_000_000.0) as u64 }

    /// The prison that counts: the best one that stands, as its tier and how many of its places are filled (in percent).
    fn best_prison(&self) -> Option<(i32, i32)> {
        self.buildings.iter().filter(|b| b.kind == PRISON && b.hp > 0.0).map(|b| (b.tier as i32, b.beff.min(100) as i32)).max_by_key(|&(tier, staffed)| (staffed.min(1), tier, staffed))
    }
    /// A prison with guards in it.
    pub fn prison_staffed(&self) -> bool { self.best_prison().is_some_and(|(_, staffed)| staffed > 0) }
    /// How many prisoners there is room for.
    pub fn cells(&self) -> usize { self.buildings.iter().filter(|b| b.kind == PRISON && b.hp > 0.0).map(|b| (b.tier as usize + 1) * CELLS).sum::<usize>().min(CELLS * 4) }
    fn has_courthouse(&self) -> bool { self.buildings.iter().any(|b| b.kind == COURTHOUSE && b.hp > 0.0) }

    /// What crime in this village comes from, and what holds it down: people, unrest, hunger and hard rule, idle hands, riches; then court, soldiers and towers, prison, the guild's word. Their sum is
    /// where crime is heading.
    pub fn crime_causes(&self) -> [i32; 9] {
        let pop = self.population as i32;
        if self.population < FROM_PEOPLE { return [0; 9]; }
        let people = ((pop - 15) / 10).clamp(0, 24);
        let unrest = ((55 - self.happiness() as i32) / 2).clamp(0, 25);
        let r = &self.realm;
        let hunger = if self.food() < 10 { 12 } else { 0 } + if r.rations == realm::RATIONS_LEAN { 5 } else { 0 } + if r.tax == realm::TAX_HIGH { 6 } else { 0 };
        let idle = { let s = self.staffing_totals(); (s[7] as i32 * 20 / s[1].max(1) as i32).min(10) };
        let riches = (self.stock[GD as usize] / 150).clamp(0, 10);
        let court = self.buildings.iter().filter(|b| b.kind == COURTHOUSE && b.hp > 0.0 && b.staff > 0).map(|b| 6 + 2 * b.tier as i32).max().unwrap_or(0) + if self.freedom(cloth::F_ALDERMEN) { cloth::ALDERMEN_LAW } else { 0 };
        let towers = self.buildings.iter().filter(|b| b.kind == TOWER && b.hp > 0.0).count() as i32;
        let watch = (self.army.iter().sum::<u32>() as i32 / 6).min(8) + towers.min(6);
        let prison = self.best_prison().map_or(0, |(tier, staffed)| (14 + 6 * tier) * staffed / 100);
        let word = if self.tick < self.crime.paid_until { 10 } else { 0 };
        [people, unrest, hunger, idle, riches, -court, -watch, -prison, -word]
    }
    /// Where crime is heading.
    pub fn crime_heading(&self) -> i32 { self.crime_causes().iter().sum::<i32>().clamp(0, 100) }
    pub(crate) fn crime_happy(&self) -> i32 { -(self.crime.level / GLOOM) }
    /// The happiness that crime costs (0 or below).
    pub fn crime_gloom(&self) -> i32 { self.crime_happy() }
    /// The chance in percent that a day brings a theft.
    pub fn theft_chance(&self) -> i32 {
        let c = &self.crime;
        if !c.begun || c.level < QUIET { return 0; }
        // (whoever pays the guild still has his own thieves)
        (c.level * 3 / 5).min(45) / if self.tick < c.paid_until { 3 } else { 1 }
    }
    /// The chance in percent that a thief is caught.
    pub fn catch_chance(&self) -> i32 {
        let causes = self.crime_causes();
        let prison = self.best_prison().map_or(0, |(tier, staffed)| (22 + 9 * tier) * staffed / 100);
        (10 - causes[5] - causes[6] + prison).clamp(5, 85)
    }

    fn crime_add(&mut self, by: i32) { self.crime.level = (self.crime.level + by).clamp(0, 100); }

    /// A good that is worth stealing, and how much of it goes.
    fn haul(&self, salt: u64) -> Option<(u8, i32)> {
        const WORTH: [(u8, i32); 9] = [(GD, 6), (GR, 4), (TL, 3), (IR, 3), (BD, 2), (SF, 2), (SM, 2), (PL, 2), (BR, 1)];
        let there: Vec<(u8, i32)> = WORTH.into_iter().filter(|&(r, _)| self.stock[r as usize] >= 25).collect();
        let sum: i32 = there.iter().map(|t| t.1).sum(); if sum == 0 { return None; }
        let mut at = (self.thief_roll(salt) % sum as u64) as i32;
        let (res, _) = there.into_iter().find(|&(_, w)| { at -= w; at < 0 })?;
        let share = 5 + (self.thief_roll(salt + 1) % 6) as i32;
        Some((res, (self.stock[res as usize] / 100 * share + 4).clamp(4, 40 + self.population as i32 / 2).min(self.stock[res as usize])))
    }
    /// Somebody was caught: he goes to prison, or is flogged when there is no room.
    fn lock_up(&mut self, deed: u8, from: i32) -> bool {
        self.crime.caught = self.crime.caught.saturating_add(1);
        if self.crime.prisoners.len() >= self.cells() { self.push_event(EV_CRIME, CR_FLOGGED, 0); return false; }
        let no = self.crime.taken; self.crime.taken = no.saturating_add(1);
        self.crime.prisoners.push(Prisoner { no, deed, from, since: self.tick, until: self.tick + HELD, works: false });
        self.push_event(EV_CRIME, CR_CAUGHT, no as i32); true
    }

    /// Once a day.
    pub(crate) fn crime_day(&mut self) {
        let day = self.tick / DAY;
        if !self.crime.begun {
            if day < FROM_DAY || self.population < FROM_PEOPLE { return; }
            self.crime.begun = true;
            self.push_event(EV_CRIME, CR_BEGUN, 0);
        }
        let by = (self.crime_heading() - self.crime.level).clamp(-CREEP, CREEP); self.crime_add(by);
        self.prison_day();
        // (in a siege thieves stay at home like everybody else)
        if self.battle.is_some() || day + 1 < self.crime.last + BREATH || self.thief_roll(1) % 100 >= self.theft_chance() as u64 { return; }
        let Some((res, n)) = self.haul(2) else { return };
        self.crime.last = day + 1;
        if self.thief_roll(4) % 100 < self.catch_chance() as u64 { self.lock_up(D_THEFT, 0); return; }
        self.crime.thefts = self.crime.thefts.saturating_add(1);
        self.stock[res as usize] -= n;
        self.push_event(EV_CRIME, CR_STOLEN, n * 32 + res as i32);
    }

    /// The prisoners eat, work, get out, or have served their time.
    fn prison_day(&mut self) {
        if self.crime.prisoners.is_empty() { return; }
        let (now, room, guarded) = (self.tick, self.cells(), self.prison_staffed());
        let eaten = (self.crime.prisoners.len() as i32 * 2).min(self.stock[GR as usize].max(0)); self.stock[GR as usize] -= eaten;
        let breaks = !guarded && self.thief_roll(6) % 100 < 35;
        let mut out: Vec<(u32, i32)> = vec![];
        let mut kept = vec![];
        for (k, p) in std::mem::take(&mut self.crime.prisoners).into_iter().enumerate() {
            if k >= room || (breaks && k == 0) { out.push((p.no, CR_ESCAPED)); }
            else if now >= p.until { out.push((p.no, CR_SERVED)); }
            else { if p.works && guarded { self.earn(if p.no % 2 == 0 { ST } else { W }, LABOUR); } kept.push(p); }
        }
        self.crime.prisoners = kept;
        for (no, what) in out { if what == CR_ESCAPED { self.crime_add(3); } self.push_event(EV_CRIME, what, no as i32); }
    }

    /// An order of the lord to do with thieves: 1 verdict `b` on prisoner number `a`, 2 pay the guild to leave the village alone, 3 hire it for job `a` against the village `b`, 4 raid the den,
    /// 7 job `a` that village `b` paid for in this one. 0 done; what is below 0 says why not. (What a hired man brings home: `crime_loot`.)
    pub fn crime_act(&mut self, action: u8, a: i32, b: i32) -> i32 {
        match action {
            1 => u32::try_from(a).ok().zip(u8::try_from(b).ok()).map_or(-1, |(no, v)| self.sentence(no, v)),
            2 => self.pay_guild(),
            3 => u8::try_from(a).map_or(-1, |j| self.hire(j, b)),
            4 => self.raid_den(),
            7 => u8::try_from(a).map_or(-1, |j| self.visited(j, b).how),
            _ => -1,
        }
    }

    /// The lord's verdict: 0 done, -1 there is no such prisoner or verdict, -7 he works already.
    fn sentence(&mut self, no: u32, verdict: u8) -> i32 {
        let Some(k) = self.crime.prisoners.iter().position(|p| p.no == no) else { return -1 };
        let p = self.crime.prisoners[k]; let court = self.has_courthouse();
        match verdict {
            V_FREE => { self.crime_add(if p.deed == D_ACCUSED { 0 } else { 3 }); self.judge(3); }
            V_FINE => { self.earn(GD, FINE); self.crime_add(1); }
            V_PILLORY => { self.crime_add(-3); self.cheer(2, 2); }
            V_WORK => {
                if p.works { return -7; }
                let q = &mut self.crime.prisoners[k]; q.works = true; q.until = self.tick + WORKED;
                self.push_event(EV_CRIME, CR_VERDICT, no as i32 * 8 + verdict as i32); return 0;
            }
            V_HANG => {
                self.crime_add(-9); self.judge(-5);
                self.crime.hanged = self.crime.hanged.saturating_add(1);
                // (without a court it is no law but the lord's temper)
                if court { self.cheer(-1, 3); } else { self.cheer(-4, 4); self.honour = (self.honour - 2).max(0); }
                if p.from != 0 { self.opinion_add(p.from, OP_ATTACKED, 0); }
            }
            _ => return -1,
        }
        self.crime.prisoners.remove(k);
        self.push_event(EV_CRIME, CR_VERDICT, no as i32 * 8 + verdict as i32);
        if verdict == V_HANG && p.deed == D_ACCUSED { self.cheer(-3, 5); self.push_event(EV_CRIME, CR_INNOCENT, 0); }
        0
    }

    /// What the guild asks to leave this village alone.
    pub fn guild_price(&self) -> i32 { (25 + self.population as i32 / 4 + self.stock[GD as usize].clamp(0, 2000) / 40).min(160) / 5 * 5 }
    /// Whether the guild can be paid: 0 yes, -2 no thieves yet, -5 it does no business with the village, -7 it was paid already, -6 too poor.
    pub fn pay_refusal(&self) -> i32 {
        if !self.crime.begun { return -2; }
        if self.tick < self.crime.sour_until { return -5; }
        if self.tick < self.crime.paid_until { return -7; }
        if self.stock[GD as usize] < self.guild_price() { return -6; }
        0
    }
    fn pay_guild(&mut self) -> i32 {
        let no = self.pay_refusal(); if no != 0 { return no; }
        self.stock[GD as usize] -= self.guild_price();
        self.shielded(); 0
    }
    fn shielded(&mut self) { self.crime.paid_until = self.tick + SHIELD_DAYS * DAY; self.judge(-2); self.push_event(EV_CRIME, CR_PAID, SHIELD_DAYS as i32); }

    /// Whether the guild can be hired for a job: 0 yes, -1 no such job, -2 no thieves yet, -4 too soon after the last time, -5 it does no business with the village, -6 too poor.
    pub fn hire_refusal(&self, job: u8) -> i32 {
        let Some(j) = JOBS.get(job as usize) else { return -1 };
        if !self.crime.begun { return -2; }
        if self.tick < self.crime.sour_until { return -5; }
        if self.tick < self.crime.again[job as usize] { return -4; }
        if self.stock[GD as usize] < j.price { return -6; }
        0
    }
    /// How many days until the guild can be asked for this again.
    pub fn hire_wait(&self, job: u8) -> u64 { self.crime.again.get(job as usize).map_or(0, |t| t.saturating_sub(self.tick).div_ceil(DAY)) }
    fn hire(&mut self, job: u8, against: i32) -> i32 {
        let no = self.hire_refusal(job); if no != 0 { return no; }
        let j = JOBS[job as usize];
        self.stock[GD as usize] -= j.price;
        self.crime.again[job as usize] = self.tick + j.again * DAY;
        self.crime.hired = self.crime.hired.saturating_add(1);
        self.judge([-4, -10, -12][job as usize]);
        self.push_event(EV_CRIME, CR_HIRED, job as i32);
        let _ = against; 0
    }
    /// What a hired thief brings home: the hirer's share of what was taken.
    pub fn crime_loot(&mut self, res: u8, amount: i32) -> i32 {
        if (res as usize) >= N_RES || amount <= 0 { return 0; }
        let n = (amount.min(10_000) * SHARE / 100).max(1); self.earn(res, n); n
    }

    /// Whether a hired man would come here: 0 yes, -1 the village is young, -2 one was here lately.
    pub fn visit_refusal(&self) -> i32 { if self.tick < YOUNG * DAY { -1 } else if self.tick < self.crime.safe { -2 } else { 0 } }
    /// A man of the guild, paid by the village `from`, does his job here: 0 it is done, 1 he was caught, or `visit_refusal`.
    pub fn visited(&mut self, job: u8, from: i32) -> Loot {
        let nothing = |how: i32| Loot { how, res: 0, amount: 0 };
        if (job as usize) >= N_JOBS { return nothing(-1); }
        let no = self.visit_refusal(); if no != 0 { return nothing(no); }
        self.crime.safe = self.tick + LEFT_ALONE * DAY;
        // (hired men are better than the village's own)
        if self.thief_roll(20) % 100 < (self.catch_chance() * 4 / 5) as u64 {
            self.crime.sent_by = from; if from != 0 { self.opinion_add(from, OP_ATTACKED, 0); }
            self.push_event(EV_CRIME, CR_FOILED, job as i32);
            self.lock_up([D_THEFT, D_ARSON, D_POISON][job as usize], from);
            return nothing(1);
        }
        match job {
            J_STEAL => {
                let Some((res, n)) = self.haul(22) else { return nothing(0) };
                let n = (n * 3 / 2).min(self.stock[res as usize]);
                self.crime.thefts = self.crime.thefts.saturating_add(1); self.stock[res as usize] -= n;
                self.push_event(EV_CRIME, CR_STOLEN, n * 32 + res as i32);
                Loot { how: 0, res, amount: n }
            }
            J_FIRE => {
                let all: Vec<usize> = (0..self.buildings.len()).filter(|&i| { let b = &self.buildings[i]; b.hp > 0.0 && b.burning <= 0.0 && !matches!(b.kind, SITE | TOWN_HALL) && !is_edit(b.kind) && battle::flammability(b.kind, b.tier) > 0.0 }).collect();
                if let Some(&i) = all.get(self.thief_roll(24) as usize % all.len().max(1)) { self.ignite(i); self.push_event(EV_CRIME, CR_FIRE, i as i32); }
                nothing(0)
            }
            _ => {
                let n = (3 + self.population / 14).min(self.population / 3); self.sick = (self.sick + n).min(self.population);
                self.push_event(EV_CRIME, CR_POISON, n as i32);
                nothing(0)
            }
        }
    }

    /// Whether the den can be raided: 0 yes, -2 no thieves yet, -3 a fight is on or coming, -4 too soon after the last time, -5 too few soldiers at home.
    pub fn raid_refusal(&self) -> i32 {
        if !self.crime.begun { return -2; }
        if self.battle.is_some() || self.raid_warning_ticks > 0 { return -3; }
        if self.tick < self.crime.raid_again { return -4; }
        if self.army.iter().sum::<u32>() < RAIDERS { return -5; }
        0
    }
    pub fn raid_wait(&self) -> u64 { self.crime.raid_again.saturating_sub(self.tick).div_ceil(DAY) }
    /// The chance in percent that a raid on the den succeeds with the soldiers at home.
    pub fn raid_chance(&self) -> i32 { (30 + self.army.iter().sum::<u32>() as i32).clamp(40, 90) }
    fn raid_den(&mut self) -> i32 {
        let no = self.raid_refusal(); if no != 0 { return no; }
        self.crime.raid_again = self.tick + RAID_EVERY * DAY; self.crime.raids = self.crime.raids.saturating_add(1);
        self.crime.sour_until = self.tick + RAID_EVERY * DAY;
        if self.thief_roll(30) % 100 < self.raid_chance() as u64 {
            let found = 40 + (self.thief_roll(31) % 60) as i32 + self.crime.thefts.min(20) as i32 * 4;
            self.earn(GD, found); self.crime_add(-25); self.cheer(4, 5); self.judge(4);
            self.crime.paid_until = self.crime.paid_until.max(self.tick + LOW * DAY);   // (it lies low)
            self.push_event(EV_CRIME, CR_RAIDED, found);
        } else {
            // the den is a warren: a few do not come back
            let mut lost = 1 + (self.thief_roll(32) % 3) as u32; let had = lost;
            for k in 0..NK { let n = lost.min(self.army[k]); self.army[k] -= n; lost -= n; }
            self.crime_add(5); self.cheer(-3, 4);
            self.push_event(EV_CRIME, CR_BEATEN, had as i32);
        }
        0
    }

    // ------------------------------------------------------------------------------------------------ what comes along (happenings.rs)
    pub(crate) fn crime_event_could(&self, kind: u8) -> bool {
        self.crime.begun && match kind {
            CH_CLOAK => self.pay_refusal() == 0,
            CH_FENCE => self.tick >= self.crime.sour_until && self.stock[GD as usize] >= 60,
            _ => self.crime.level >= 15 && self.crime.prisoners.len() < self.cells(),
        }
    }
    pub(crate) fn crime_event_options(kind: u8) -> u32 { if kind == CH_FENCE { 2 } else { 3 } }
    /// The offer is made when the event comes: what lies under the cloak, or what the messenger asks.
    pub(crate) fn crime_event_about(&mut self, kind: u8) -> i32 {
        match kind {
            CH_CLOAK => self.guild_price(),
            CH_FENCE => {
                const GOODS: [(u8, i32); 5] = [(IR, 30), (TL, 25), (BR, 60), (PL, 80), (SM, 50)];
                let (res, n) = GOODS[self.thief_roll(40) as usize % GOODS.len()];
                self.crime.offer = (res, n); n
            }
            _ => 0,
        }
    }
    /// What the hooded man sells: a good and how much of it.
    pub fn fence_offer(&self) -> (u8, i32) { self.crime.offer }
    pub(crate) fn crime_event_cost(&self, kind: u8, opt: u8, about: i32) -> Vec<i32> {
        match (kind, opt) { (CH_CLOAK, 0) => vec![GD as i32, about], (CH_FENCE, 0) => vec![GD as i32, 45], _ => vec![] }
    }
    pub(crate) fn crime_event_answer(&mut self, kind: u8, opt: u8) {
        match (kind, opt) {
            (CH_CLOAK, 0) => self.shielded(),
            (CH_CLOAK, 1) => {
                // the messenger is taken: the guild remembers it
                if self.lock_up(D_ENVOY, 0) { self.crime.sour_until = self.tick + 5 * DAY; self.crime_add(4); }
            }
            (CH_CLOAK, _) => self.crime_add(4),
            (CH_FENCE, 0) => { let (res, n) = self.crime.offer; self.earn(res, n); self.crime_add(3); self.judge(-2); self.push_event(EV_CRIME, CR_BOUGHT, n * 32 + res as i32); }
            (CH_FENCE, _) => self.crime_add(-2),
            (CH_MOB, 0) => { self.lock_up(D_ACCUSED, 0); self.cheer(2, 3); }
            (CH_MOB, 1) => {
                // hanged from the nearest tree
                self.crime.hanged = self.crime.hanged.saturating_add(1); self.crime_add(-6); self.judge(-8); self.honour = (self.honour - 3).max(0);
                if self.thief_roll(41) % 100 < 50 { self.cheer(-4, 5); self.push_event(EV_CRIME, CR_INNOCENT, 0); } else { self.cheer(2, 3); }
            }
            (CH_MOB, _) => { self.cheer(-2, 3); self.judge(3); }
            _ => {}
        }
    }

    /// For pictures and tests: crime as it is, with so many in prison.
    #[doc(hidden)]
    pub fn crime_set(&mut self, level: i32, prisoners: u32) {
        self.crime.begun = true; self.crime.level = level.clamp(0, 100); self.crime.prisoners.clear();
        for k in 0..prisoners { self.lock_up([D_THEFT, D_ARSON, D_THEFT, D_ACCUSED, D_POISON, D_ENVOY][k as usize % 6], 0); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn town() -> World {
        let mut w = World::new(1337, 0, 0);
        w.cheat(3, 0, 0);
        for kind in [HOUSE, HOUSE, HOUSE, HOUSE, FARM, COURTHOUSE, PRISON] {
            let laid = (0..400).any(|k| { let (a, r) = (k as f32 * 2.399_963, 12.0 + k as f32 * 0.12); w.place(kind, (a.cos() * r) as i32, (a.sin() * r) as i32, 0) >= 0 });
            assert!(laid, "{}", DEFS[kind as usize].name);
        }
        w.cheat(1, 60, 0); w.tick = 9 * DAY; w.staffing(); w
    }
    fn next_day(w: &mut World) { w.tick += DAY; w.crime_day(); }
    fn told(w: &mut World) -> Vec<(i32, i32)> { w.take_events().chunks(4).filter(|e| e[0] == EV_CRIME).map(|e| (e[1], e[2])).collect() }

    #[test]
    fn a_small_or_young_village_knows_no_thieves() {
        let mut w = World::new(1337, 0, 0);
        for _ in 0..30 { next_day(&mut w); }
        assert_eq!(*w.crime(), Crime::default(), "a hamlet has nothing to steal"); assert_ne!(w.snapshot()[7], b'T', "and saved as before");
        let mut w = town(); w.tick = DAY; next_day(&mut w); assert!(!w.crime().begun);
        w.tick = FROM_DAY * DAY; next_day(&mut w); assert!(w.crime().begun); assert_eq!(told(&mut w)[0].0, CR_BEGUN);
    }

    #[test]
    fn a_staffed_prison_lowers_crime_and_catches_thieves() {
        let mut w = town(); w.stock[GD as usize] = 1200; next_day(&mut w);
        assert!(w.prison_staffed()); let (with, caught) = (w.crime_heading(), w.catch_chance());
        let k = w.buildings.iter().position(|b| b.kind == PRISON).unwrap();
        w.buildings[k].staff = 0; w.buildings[k].beff = 0;
        let (without, missed) = (w.crime_heading(), w.catch_chance());
        assert!(without >= with + 10 && missed <= caught - 15, "{with} {without}, {caught} {missed}");
        w.buildings[k].tier = 3; w.buildings[k].beff = 100; w.buildings[k].staff = 1; assert!(w.crime_heading() <= with && w.catch_chance() > caught + 20);
        // it creeps there day by day, and it is felt
        w.crime.level = 80; let gloomy = w.happiness(); w.crime.level = 0; assert_eq!(w.happiness() - gloomy, 10);
        w.crime.level = 80; next_day(&mut w); assert_eq!(w.crime().level, 80 - CREEP);
    }

    #[test]
    fn thieves_take_a_share_and_some_are_caught() {
        let mut w = town(); let (mut stolen, mut caught) = (0, 0);
        for _ in 0..200 {
            w.cheat(3, 0, 0); w.crime.level = 70; w.crime.prisoners.clear();
            let before = w.stock; next_day(&mut w);
            for (what, n) in told(&mut w) {
                if what == CR_STOLEN { let (res, n) = ((n % 32) as usize, n / 32); stolen += 1; assert!(n > 0 && n <= before[res] / 8 + 5 && w.stock[res] == before[res] - n, "{n} of {}", before[res]); }
                if what == CR_CAUGHT { caught += 1; }
            }
        }
        assert!(stolen > 15 && caught > 15, "{stolen} stolen, {caught} caught"); assert_eq!((w.crime().thefts, w.crime().caught), (stolen, caught));
        w.crime.level = QUIET - 1; assert_eq!(w.theft_chance(), 0);
    }

    #[test]
    fn prisoners_eat_work_get_out_and_are_judged() {
        let mut w = town(); w.crime_set(40, 3); assert_eq!((w.crime().prisoners.len(), w.cells()), (3, 3)); told(&mut w);
        assert!(!w.lock_up(D_THEFT, 0)); assert_eq!(told(&mut w), [(CR_FLOGGED, 0)], "no room");
        let ids: Vec<u32> = w.crime().prisoners.iter().map(|p| p.no).collect();
        let gold = w.stock[GD as usize]; w.stock[GD as usize] = 100; assert_eq!(w.crime_act(1, ids[0] as i32, V_FINE as i32), 0); assert_eq!(w.stock[GD as usize], 100 + FINE); w.stock[GD as usize] = gold;
        assert_eq!((w.crime_act(1, ids[1] as i32, V_WORK as i32), w.crime_act(1, ids[1] as i32, V_WORK as i32), w.crime_act(1, 99, 0), w.crime_act(1, ids[1] as i32, 9)), (0, -7, -1, -1));
        let level = w.crime().level; assert_eq!(w.crime_act(1, ids[2] as i32, V_HANG as i32), 0); assert_eq!((w.crime().level, w.crime().hanged, w.crime().prisoners.len()), (level - 9, 1, 1));
        // work brings something in, and ends
        let (good, was) = (if ids[1] % 2 == 0 { ST } else { W } as usize, 10); w.stock[good] = was; w.crime.level = 0; next_day(&mut w); assert_eq!(w.stock[good], was + LABOUR);
        told(&mut w); for _ in 0..6 { w.crime.level = 0; next_day(&mut w); } assert!(w.crime().prisoners.is_empty()); assert!(told(&mut w).contains(&(CR_SERVED, ids[1] as i32)));
        // without guards they walk out, and without a prison at once
        let k = w.buildings.iter().position(|b| b.kind == PRISON).unwrap(); w.buildings[k].beff = 0; w.buildings[k].staff = 0; w.crime_set(20, 3); told(&mut w);
        let days = (0..40).take_while(|_| { w.crime.prisoners.iter_mut().for_each(|p| p.until = w.tick + 9 * DAY); next_day(&mut w); w.crime().prisoners.len() == 3 }).count(); assert!(days < 30);
        w.crime_set(20, 2); w.buildings[k].hp = 0.0; next_day(&mut w); assert!(w.crime().prisoners.is_empty());
    }

    #[test]
    fn a_hanging_without_a_court_is_held_against_the_lord() {
        let mut w = town(); let mut v = world_restore(&w.snapshot()).unwrap(); v.buildings.retain(|b| b.kind != COURTHOUSE);
        for x in [&mut w, &mut v] { x.crime_set(40, 1); let no = x.crime().prisoners[0].no; assert_eq!(x.crime_act(1, no as i32, V_HANG as i32), 0); }
        assert!(v.honour < w.honour && v.mood < w.mood);
        // whoever had done nothing is mourned
        w.crime_set(40, 0); w.lock_up(D_ACCUSED, 0); told(&mut w); let no = w.crime().prisoners[0].no; w.crime_act(1, no as i32, V_HANG as i32); assert!(told(&mut w).contains(&(CR_INNOCENT, 0)));
    }

    #[test]
    fn the_guild_can_be_paid_hired_and_raided() {
        let mut w = town(); assert_eq!((w.pay_refusal(), w.hire_refusal(J_STEAL), w.raid_refusal()), (-2, -2, -2));
        w.crime_set(50, 0); let (chance, price, gold) = (w.theft_chance(), w.guild_price(), w.stock[GD as usize]);
        assert_eq!((w.crime_act(2, 0, 0), w.crime_act(2, 0, 0)), (0, -7)); assert_eq!(w.stock[GD as usize], gold - price); assert!(w.theft_chance() <= chance / 3 + 1);
        assert_eq!((w.crime_act(3, J_STEAL as i32, 5), w.crime_act(3, J_STEAL as i32, 5), w.crime_act(3, 9, 5)), (0, -4, -1)); assert_eq!(w.stock[GD as usize], gold - price - JOBS[0].price);
        assert_eq!(w.raid_refusal(), -5); w.army[0] = 60;
        let (mut won, mut lost) = (0, 0);
        for _ in 0..40 {
            w.crime.raid_again = 0; w.crime.level = 50; w.army = [0; NK]; w.army[0] = 20; w.tick += DAY; told(&mut w);
            assert_eq!(w.crime_act(4, 0, 0), 0);
            match told(&mut w)[..] { [(CR_RAIDED, n)] => { won += 1; assert!(n >= 40 && w.crime().level == 25 && w.army[0] == 20); } [(CR_BEATEN, n)] => { lost += 1; assert_eq!((w.army[0], w.crime().level), (20 - n as u32, 55)); } ref other => panic!("{other:?}") }
        }
        assert!(won > 8 && lost > 8, "{won} won, {lost} lost"); assert_eq!((w.pay_refusal(), w.hire_refusal(J_FIRE), w.raid_refusal()), (-5, -5, -4));
        w.stock[cloth::FIRST_GOODS..].fill(0); let again = world_restore(&w.snapshot()).expect("a snapshot"); assert_eq!((again.crime(), again.state_hash()), (w.crime(), w.state_hash())); assert_eq!(w.snapshot()[7], b'T');
    }

    #[test]
    fn hired_men_rob_burn_and_poison_another_village() {
        let mut young = town(); young.tick = 3 * DAY; assert_eq!(young.visited(J_STEAL, 5).how, -1);
        let mut seen = [[0; 2]; N_JOBS];
        for k in 0..90u8 {
            let job = k % 3; let mut w = town(); w.tick = (YOUNG + 1 + k as u64) * DAY + k as u64; told(&mut w);
            let (stock, sick) = (w.stock, w.sick); let loot = w.visited(job, 5); let ev = told(&mut w);
            assert!((0..=1).contains(&loot.how)); seen[job as usize][loot.how as usize] += 1;
            if loot.how == 1 { assert_eq!(ev[0], (CR_FOILED, job as i32)); assert!(w.relation(5) < 0 && w.sent_by() == 5 && w.crime().prisoners[0].from == 5 && w.stock == stock); }
            else { match job {
                J_STEAL => { assert_eq!(w.stock[loot.res as usize], stock[loot.res as usize] - loot.amount); assert!(loot.amount > 0); let had = { w.stock[loot.res as usize] = 0; 0 }; assert_eq!(w.crime_loot(loot.res, loot.amount) + had, w.stock[loot.res as usize]); }
                J_FIRE => assert!(matches!(ev[..], [(CR_FIRE, i)] if w.buildings[i as usize].burning > 0.0)),
                _ => assert!(w.sick > sick),
            } }
            assert_eq!(w.visited(job, 5).how, -2, "not twice in a row");
        }
        assert!(seen.iter().all(|s| s[0] > 3 && s[1] > 3), "{seen:?}");
    }

    #[test]
    fn the_events_of_the_guild_can_all_be_answered() {
        for kind in CH_CLOAK..=CH_MOB { for opt in 0..World::crime_event_options(kind) as u8 {
            let mut w = town(); w.crime_set(30, 0); for r in 0..N_RES { w.stock[r] = 300; }
            assert!(w.crime_event_could(kind)); let was = w.crime().clone(); let mood = w.mood;
            let about = w.crime_event_about(kind); w.happenings_about(about); w.offer(kind);
            assert_eq!(w.choose(opt), 0, "{kind} {opt}"); assert!(w.crime().valid(w.tick));
            assert!(*w.crime() != was || w.mood != mood, "{kind} {opt} changes something");
        } }
        let bare = World::new(1337, 0, 0); assert!((CH_CLOAK..=CH_MOB).all(|k| !bare.crime_event_could(k)));
    }

    #[test]
    fn a_damaged_prison_register_is_refused() {
        let w = { let mut w = town(); w.crime_set(30, 2); w };
        type Change = fn(&mut Crime);
        let bad: [Change; 6] = [|c| c.level = 101, |c| c.taken = 0, |c| c.prisoners[0].deed = 77, |c| c.prisoners[0].until = u64::MAX, |c| c.offer = (200, 1), |c| c.safe = u64::MAX];
        for (k, change) in bad.into_iter().enumerate() { let mut w = world_restore(&w.snapshot()).unwrap(); change(&mut w.crime); assert!(world_restore(&w.snapshot()).is_none(), "{k}"); }
    }
}
