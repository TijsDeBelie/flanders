//! Faith: the Church of the Holy Isle (holy_isle.rs, holy_city.rs) as a second power beside the Crown (docs/RELIGION.md).
//!
//! It begins with the first chapel. From then on:
//! * **Faith** comes in every day from chapels, priests, territories brought to the faith and the village's devotion (`faith_income`). It pays for powers.
//! * **Priests** are ordained at the chapels, as many as these have room for. A priest who stays brings faith; one who is sent out as a missionary (`send_missionary`) brings a territory
//!   a step further: first he preaches there, then he builds a shrine, then a church. Each priest looks after `PARISHES` territories.
//! * **The Church asks** for goods every few days (`Ask`). What is asked can be brought in parts. Whoever does not bring it loses faith and standing. The rolls are hashes of the seed, the
//!   village's place and the day, never the village's own luck.
//! * **Heaven and hell** is one scale from -100 to 100 (`scale`): good deeds and bad ones move it, and it drifts back to the middle. At both ends the village feels it.
//! * **Standing** with the Church is the bishop's opinion (homage.rs), so a village out of his favour can lose everything at once: who is excommunicated has no faith coming in.
//! * **Powers** (`POWERS`): blessings for the village itself, and wrath against another one. Wrath is paid here (`call_wrath`) and carried out in the world of the village that is struck
//!   (`suffer`), which works out the rest itself. A young village and one that was struck lately are left alone, and holy protection turns one wrath away.
use super::*;

/// The tag of the Church, beside that of the Crown.
pub const CHURCH: i32 = -3;
/// No village can keep more faith than this.
pub const FAITH_MOST: i32 = 500;
pub const PRIEST_COST: [(u8, i32); 2] = [(GD, 40), (GR, 30)];
pub const PRIESTS_MOST: u32 = 8;
/// So many territories are looked after by one priest.
pub const PARISHES: usize = 3;
/// What a priest and a chapel (for each tier) bring a day.
const PRIEST_FAITH: i32 = 2;
const CHAPEL_FAITH: i32 = 2;
/// How far a territory can be brought to the faith: 1 somebody preached there, 2 a shrine stands there, 3 a church. What each brings a day, and what the missionary takes along for it.
pub const PARISH_TOP: u8 = 3;
const PARISH_FAITH: [i32; 4] = [0, 1, 2, 4];
const PARISH_COST: [&[(u8, i32)]; 3] = [&[(GR, 20)], &[(ST, 30), (W, 30)], &[(ST, 90), (PL, 60), (GD, 60)]];

/// How many days pass between two demands of the Church, up to how many more, and how long the village has for one.
const ASK_EVERY: u64 = 5;
const ASK_SPREAD: u64 = 5;
pub const ASK_DAYS: u64 = 4;
/// What it asks for, and how much of it from a village of ten.
const ASKS: [(u8, i32); 8] = [(GR, 40), (BD, 20), (W, 40), (ST, 25), (PL, 20), (GD, 20), (SF, 20), (CH, 15)];
/// What the village gets for bringing it all, and loses for bringing nothing: standing and a move on the scale (faith goes by the size of the village: `ask_faith`).
const KEPT: (i32, i32) = (10, 6);
const MISSED: (i32, i32) = (-12, -8);
const REFUSED: (i32, i32) = (-8, -5);

pub const P_HARVEST: u8 = 0;
pub const P_HEALING: u8 = 1;
pub const P_ZEAL: u8 = 2;
pub const P_WARD: u8 = 3;
pub const P_LIGHTNING: u8 = 4;
pub const P_FIRE: u8 = 5;
pub const P_PLAGUE: u8 = 6;
pub const N_POWERS: usize = 7;
/// What can be asked for: the faith it costs, the standing it takes, how many days it lasts (0: it happens at once) and after how many days it can be asked for again.
#[derive(Clone, Copy, Debug)]
pub struct Power { pub faith: i32, pub standing: i32, pub days: u64, pub again: u64 }
const fn power(faith: i32, standing: i32, days: u64, again: u64) -> Power { Power { faith, standing, days, again } }
pub const POWERS: [Power; N_POWERS] = [power(40, 0, 5, 7), power(60, 0, 0, 8), power(50, 10, 3, 6), power(60, 10, 8, 10), power(80, 10, 0, 4), power(160, 25, 0, 8), power(220, 40, 0, 12)];
/// What wrath costs besides: standing with the Church, and a move towards hell.
pub const WRATH_COST: [(i32, i32); 3] = [(6, 8), (12, 15), (20, 25)];
pub fn is_wrath(power: u8) -> bool { (P_LIGHTNING..=P_PLAGUE).contains(&power) }
/// A better harvest and the fervour of the soldiers, in percent.
const HARVEST_PACE: u32 = 130;
pub(crate) const ZEAL: i32 = 15;
/// No wrath strikes a village before this day, nor within so many days of the last one.
pub const YOUNG: u64 = 10;
pub const LEFT_ALONE: u64 = 6;
/// How many buildings lightning strikes, and fire from heaven.
const BOLTS: usize = 3;
const FLAMES: usize = 8;

/// The five parts of the scale, from hell to heaven, and where each but the first begins.
pub const STAGES: [i32; 4] = [-59, -24, 25, 60];
const STAGE_HAPPY: [i32; 5] = [-8, -3, 0, 3, 6];

/// What a faith event says (EV_FAITH's `a`; `b` is a number).
pub const FA_BEGUN: i32 = 1;      // the first chapel: the Church sends a priest
pub const FA_ASK: i32 = 2;        // it asks for goods: b = amount * 32 + resource
pub const FA_KEPT: i32 = 3;       // all of it was brought: b = the faith won
pub const FA_MISSED: i32 = 4;     // the day passed: b = the faith lost
pub const FA_REFUSED: i32 = 5;
pub const FA_PRIEST: i32 = 6;     // a priest was ordained: b = how many there are
pub const FA_MISSION: i32 = 7;    // a missionary did his work: b = territory * 4 + how far it is
pub const FA_BLESSED: i32 = 8;    // a blessing was given: b = the power
pub const FA_STRUCK: i32 = 9;     // wrath struck this village: b = the power (who called it: `struck_by`)
pub const FA_BOLT: i32 = 10;      // lightning struck a building: b = which
pub const FA_FLAMES: i32 = 11;    // fire fell on one: b = which
pub const FA_TURNED: i32 = 12;    // holy protection turned wrath away: b = the power
pub const FA_CURSE: i32 = 13;     // the village is damned: b = 0 lightning, else the grain that was spoilt
pub const FA_MIRACLE: i32 = 14;   // the village is blessed: b = how many were healed, or minus the grain that was found
pub const FA_STAGE: i32 = 15;     // another part of the scale: b = which
pub const FA_STATUE: i32 = 16;    // the weeping statue: b = 1 true, 0 not
pub const FA_CALLED: i32 = 17;    // this village called down wrath: b = the power

/// What the Church is waiting for.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Ask { pub res: u8, pub amount: i32, pub given: i32, pub until: u64 }
impl Ask { pub fn left(&self) -> i32 { (self.amount - self.given).max(0) } }

/// A priest on his way to a territory.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Mission { pub shire: u16, pub from: u64, pub until: u64 }

pub const CH_PILGRIMS: u8 = 21;
pub const CH_HERETIC: u8 = 22;
pub const CH_STATUE: u8 = 23;
pub const CH_PROCESSION: u8 = 24;
pub const CH_ALMS: u8 = 25;
pub const CH_PARDONER: u8 = 26;
const EVENTS: usize = 6;
pub fn is_faith_choice(kind: u8) -> bool { (CH_PILGRIMS..=CH_PARDONER).contains(&kind) }

/// A village's dealings with the Church (hashed, snapshot layout R).
#[derive(Clone, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Faith {
    /// The first chapel has been built.
    pub begun: bool,
    pub faith: i32,
    /// From hell (-100) to heaven (100).
    pub scale: i32,
    /// All priests, also those who are out.
    pub priests: u32,
    pub missions: Vec<Mission>,
    /// The territories brought to the faith, and how far.
    pub parishes: Vec<(u16, u8)>,
    pub ask: Option<Ask>,
    /// The day of the next demand.
    next_ask: u64,
    /// Until when each power lasts, and from when it can be asked for again.
    lasts: [u64; N_POWERS],
    again: [u64; N_POWERS],
    /// Until when no wrath strikes here, and who called down the last.
    safe: u64,
    struck_by: i32,
    /// The day after each event of the Church last came.
    pub(crate) seen: [u64; EVENTS],
    /// How many demands were met and missed, and how often it called down wrath.
    pub kept: u32,
    pub missed: u32,
    pub called: u32,
}

impl Faith {
    pub(crate) fn valid(&self, tick: u64, seed: u64) -> bool {
        let (day, far) = (tick / DAY + 1, tick + 60 * DAY);
        let n = if self.parishes.is_empty() && self.missions.is_empty() { 0 } else { shires::shires(seed).list.len() };
        (0..=FAITH_MOST).contains(&self.faith) && (-100..=100).contains(&self.scale) && self.priests <= PRIESTS_MOST && self.missions.len() <= self.priests as usize
            && self.missions.iter().enumerate().all(|(k, m)| (m.shire as usize) < n && m.from <= tick && m.until > m.from && m.until <= far && !self.missions[..k].iter().any(|o| o.shire == m.shire))
            && self.parishes.iter().enumerate().all(|(k, p)| (p.0 as usize) < n && (1..=PARISH_TOP).contains(&p.1) && !self.parishes[..k].iter().any(|o| o.0 == p.0))
            && self.ask.is_none_or(|a| (a.res as usize) < N_RES && (1..=100_000).contains(&a.amount) && (0..=a.amount).contains(&a.given) && a.until <= far)
            && self.next_ask <= day + 60 && self.lasts.iter().chain(&self.again).all(|&t| t <= far) && self.safe <= far && self.seen.iter().all(|&d| d <= day)
    }
    pub(crate) fn mix(&self, mix: &mut dyn FnMut(u64)) {
        if *self == Self::default() { return; }
        mix(self.begun as u64 | (self.priests as u64) << 8); mix(self.faith as u64); mix(self.scale as i64 as u64);
        for m in &self.missions { mix(m.shire as u64); mix(m.from); mix(m.until); }
        for p in &self.parishes { mix(p.0 as u64 | (p.1 as u64) << 16); }
        if let Some(a) = self.ask { mix(a.res as u64); mix(a.amount as u64); mix(a.given as u64); mix(a.until); }
        mix(self.next_ask); for &t in self.lasts.iter().chain(&self.again).chain(&self.seen) { mix(t); }
        mix(self.safe); mix(self.struck_by as i64 as u64); mix(self.kept as u64 | (self.missed as u64) << 32); mix(self.called as u64);
    }
}

/// Which part of the scale this is: 0 damned, 1 sinful, 2 between, 3 in grace, 4 blessed.
pub fn stage(scale: i32) -> usize { STAGES.iter().filter(|&&from| scale >= from).count() }

impl World {
    pub fn faith(&self) -> &Faith { &self.faith }
    /// What comes in a day: from the chapels, the priests at home, the territories and the village's devotion; then the percentage of that which counts, and what it makes.
    pub fn faith_income(&self) -> [i32; 6] {
        let f = &self.faith;
        let mut chapels: Vec<i32> = self.standing_chapels().map(|b| (b.tier as i32 + 1) * CHAPEL_FAITH).collect(); chapels.sort_unstable_by(|a, b| b.cmp(a));
        let home = (f.priests as i32 - f.missions.len() as i32).max(0) * PRIEST_FAITH;
        let mut lands: Vec<i32> = f.parishes.iter().map(|p| PARISH_FAITH[p.1.min(PARISH_TOP) as usize]).collect(); lands.sort_unstable_by(|a, b| b.cmp(a));
        let (chapels, lands): (i32, i32) = (chapels.iter().take(4).sum(), lands.iter().take(f.priests as usize * PARISHES).sum());
        let devotion = self.devotion / 25;
        let percent = if !f.begun || self.feudal_excommunicated() { 0 } else { [50, 80, 100, 110, 125][stage(f.scale)] };
        [chapels, home, lands, devotion, percent, (chapels + home + lands + devotion) * percent / 100]
    }
    fn standing_chapels(&self) -> impl Iterator<Item = &Building> { self.buildings.iter().filter(|b| b.kind == CHAPEL && b.hp > 0.0) }
    /// For how many priests the chapels have room.
    pub fn priests_room(&self) -> u32 { self.standing_chapels().map(|b| b.tier as u32 + 1).sum::<u32>().min(PRIESTS_MOST) }
    /// What the Church thinks of the village: the bishop's opinion, -100..100.
    pub fn church_standing(&self) -> i32 { self.bishop_flat()[0] }
    pub fn parish(&self, j: usize) -> u8 { self.faith.parishes.iter().find(|p| p.0 as usize == j).map_or(0, |p| p.1) }
    /// How many days a power still lasts, and how many until it can be asked for again.
    pub fn power_days(&self, power: u8) -> [u64; 2] {
        let k = (power as usize).min(N_POWERS - 1); let days = |t: u64| t.saturating_sub(self.tick).div_ceil(DAY);
        [days(self.faith.lasts[k]), days(self.faith.again[k])]
    }
    fn power_on(&self, power: u8) -> bool { self.tick < self.faith.lasts[power as usize] }
    /// Who called down the last wrath on this village (0: nobody).
    pub fn struck_by(&self) -> i32 { self.faith.struck_by }

    /// The Church's roll `k` for this village on day `day`: a hash, like the Crown's.
    fn church_roll(&self, day: u64, k: u64) -> u64 { (terrain::h01(self.seed ^ 0xFA17 ^ day.wrapping_mul(0x9E37_79B9), self.ox.wrapping_add(k as i32 * 7919), self.oy) * 1_000_000.0) as u64 }
    fn faith_add(&mut self, n: i32) { self.faith.faith = (self.faith.faith + n).clamp(0, FAITH_MOST); }
    /// A good deed or a bad one (only where there is a chapel to judge it).
    pub(crate) fn judge(&mut self, by: i32) {
        if !self.faith.begun || by == 0 { return; }
        let was = stage(self.faith.scale);
        self.faith.scale = (self.faith.scale + by).clamp(-100, 100);
        let now = stage(self.faith.scale);
        if now != was { self.push_event(EV_FAITH, FA_STAGE, now as i32); }
    }
    /// What the answer to a decision of the village weighs (the Church's own events weigh for themselves).
    pub(crate) fn judge_choice(&mut self, kind: u8, opt: u8) {
        self.judge(match (kind, opt) { (CH_STRANGERS, 0) => 4, (CH_STRANGERS, 1) => 2, (CH_STRANGERS, _) => -3, (CH_THIEF, 0) => 3, (CH_THIEF, 1) => -3, (CH_WINTER, 1) => 4, (CH_PLAGUE, 0) => 2, (CH_PREACHER, 0) => 3, (CH_WATER, 0) => 2, _ => 0 });
    }

    /// What the scale and the powers do to daily life.
    pub(crate) fn faith_happy(&self) -> i32 { if self.faith.begun { STAGE_HAPPY[stage(self.faith.scale)] } else { 0 } }
    pub(crate) fn faith_pace(&self, kind: u8) -> u32 {
        if kind != FARM || !self.faith.begun { return 100; }
        [90, 100, 100, 100, 110][stage(self.faith.scale)] * if self.power_on(P_HARVEST) { HARVEST_PACE } else { 100 } / 100
    }
    pub(crate) fn faith_zeal(&self) -> i32 { if self.power_on(P_ZEAL) { ZEAL } else { 0 } }

    /// How much faith a demand is worth to a village of this size.
    fn ask_faith(&self) -> i32 { 25 + (self.population as i32 / 10).min(35) }

    /// Every tick: a missionary does his work and comes home.
    pub(crate) fn faith_step(&mut self) {
        if self.faith.missions.is_empty() { return; }
        let now = self.tick;
        for m in std::mem::take(&mut self.faith.missions) {
            if now < m.until { self.faith.missions.push(m); continue; }
            let level = (self.parish(m.shire as usize) + 1).min(PARISH_TOP);
            self.faith.parishes.retain(|p| p.0 != m.shire); self.faith.parishes.push((m.shire, level));
            self.judge(2);
            self.push_event(EV_FAITH, FA_MISSION, m.shire as i32 * 4 + level as i32);
        }
    }

    /// Once a day.
    pub(crate) fn faith_day(&mut self) {
        let day = self.tick / DAY;
        let room = self.priests_room();
        if !self.faith.begun {
            if room == 0 { return; }
            self.faith.begun = true; self.faith.priests = 1; self.faith_add(10);
            self.faith.next_ask = day + 3 + self.church_roll(day, 0) % 3;
            self.push_event(EV_FAITH, FA_BEGUN, 0);
        }
        // (a priest without a chapel leaves, but whoever is on a mission does his work first)
        self.faith.priests = self.faith.priests.min(room.max(self.faith.missions.len() as u32));
        self.faith_add(self.faith_income()[5]);
        self.church_asks(day);
        // how the village is ruled, and what it leaves undone
        let r = &self.realm;
        let deeds = match r.rations { realm::RATIONS_GENEROUS => 1, realm::RATIONS_LEAN => -1, _ => 0 } - i32::from(r.tax == realm::TAX_HIGH) + i32::from(r.tax == realm::TAX_LOW) - i32::from(r.long_hours)
            - i32::from(self.unburied > 0) + i32::from(self.honour >= 75) - i32::from(self.honour <= 25) - 2 * i32::from(self.feudal_excommunicated());
        self.judge(deeds);
        if day % 2 == 0 { self.judge(-self.faith.scale.signum()); }
        match stage(self.faith.scale) {
            0 if self.church_roll(day, 1) % 5 == 0 => {
                let spoilt = self.stock[GR as usize] / 8;
                if spoilt < 10 || self.church_roll(day, 2) % 2 == 0 { self.push_event(EV_FAITH, FA_CURSE, 0); self.bolts(1); }
                else { self.stock[GR as usize] -= spoilt; self.push_event(EV_FAITH, FA_CURSE, spoilt); }
            }
            4 if self.church_roll(day, 1) % 5 == 0 => {
                let healed = self.sick.min(5);
                if healed > 0 { self.sick -= healed; self.push_event(EV_FAITH, FA_MIRACLE, healed as i32); }
                else { let n = 30 + self.population as i32 / 4; let cap = self.storage_cap(); self.gain(ledger::EX_HARVEST, GR, n, cap); self.push_event(EV_FAITH, FA_MIRACLE, -n); }
            }
            _ => {}
        }
    }

    fn church_asks(&mut self, day: u64) {
        if let Some(a) = self.faith.ask {
            if self.tick < a.until { return; }
            // what was brought counts for something
            let part = |n: i32| n * a.left() / a.amount.max(1);
            let lost = part(self.ask_faith()).min(self.faith.faith);
            self.faith.ask = None; self.faith.missed = self.faith.missed.saturating_add(1);
            self.faith_add(-lost); self.bishop_add(part(MISSED.0)); self.judge(part(MISSED.1));
            self.push_event(EV_FAITH, FA_MISSED, lost);
        }
        if day < self.faith.next_ask { return; }
        self.faith.next_ask = day + ASK_DAYS + ASK_EVERY + self.church_roll(day, 3) % ASK_SPREAD;
        // it asks for what the village has or makes
        let could: Vec<(u8, i32)> = ASKS.into_iter().filter(|&(r, n)| r == GR || self.stock[r as usize] >= n / 2).collect();
        let (res, base) = could[self.church_roll(day, 4) as usize % could.len()];
        let much = base * (self.population as i32 + 10).min(260) / 20 * (80 + self.church_roll(day, 5) as i32 % 41) / 100;
        let amount = (much / 5 * 5).clamp(10, (self.storage_cap() * 3 / 5).max(10));
        self.faith.ask = Some(Ask { res, amount, given: 0, until: self.tick + ASK_DAYS * DAY });
        self.push_event(EV_FAITH, FA_ASK, amount * 32 + res as i32);
    }

    /// An order of the lord to do with the Church: 1 ordain a priest, 2 send a missionary to territory `a`, 3 bring what the Church asks (as much as there is), 4 refuse it, 5 ask for blessing `a`,
    /// 6 call down wrath `a` on the village `b`, 7 wrath `a` that village `b` called down on this one. 0 done; what is below 0 says why not.
    pub fn faith_act(&mut self, action: u8, a: i32, b: i32) -> i32 {
        match action {
            1 => self.ordain(),
            2 => usize::try_from(a).map_or(-1, |j| self.send_missionary(j)),
            3 => self.bring_ask(),
            4 => self.refuse_ask(),
            5 | 6 => {
                let Ok(p) = u8::try_from(a) else { return -1 };
                if (p as usize) >= N_POWERS || is_wrath(p) != (action == 6) { return -1; }
                let no = self.power_refusal(p); if no != 0 { return no; }
                self.use_power(p);
                // (whoever is struck knows who called it down: `b`)
                if action == 6 && b != 0 { self.opinion_add(b, OP_ATTACKED, 0); }
                0
            }
            7 => match u8::try_from(a) { Ok(p) if is_wrath(p) => self.suffer(p, b), _ => -1 },
            _ => -1,
        }
    }

    /// Whether a priest can be ordained: 0 yes, -2 no chapel yet, -3 no room for more, -6 too poor, -9 excommunicated.
    pub fn priest_refusal(&self) -> i32 {
        if !self.faith.begun { return -2; }
        if self.feudal_excommunicated() { return -9; }
        if self.faith.priests >= self.priests_room() { return -3; }
        if !self.can_pay(&PRIEST_COST) { return -6; }
        0
    }
    fn can_pay(&self, cost: &[(u8, i32)]) -> bool { cost.iter().all(|&(r, n)| self.stock[r as usize] >= n) }
    fn ordain(&mut self) -> i32 {
        let no = self.priest_refusal(); if no != 0 { return no; }
        for (r, n) in PRIEST_COST { self.stock[r as usize] -= n; }
        self.faith.priests += 1; self.push_event(EV_FAITH, FA_PRIEST, self.faith.priests as i32); 0
    }

    /// What the next step in a territory takes; nothing when a church stands there.
    pub fn mission_cost(&self, j: usize) -> &'static [(u8, i32)] { PARISH_COST.get(self.parish(j) as usize).copied().unwrap_or(&[]) }
    /// How long a missionary is away, in ticks.
    pub fn mission_time(&self, j: usize) -> u64 {
        let map = shires::shires(self.seed); let Some(s) = map.list.get(j) else { return DAY };
        let far = (s.x - self.ox as f32).hypot(s.y - self.oy as f32);
        (DAY / 2 + (far / 900.0 * DAY as f32) as u64).min(2 * DAY)
    }
    /// Whether a missionary can go there: 0 yes, -1 no such territory, -2 no chapel yet, -4 every priest is out, -5 one is on his way there, -6 too poor, -7 it has all it can have,
    /// -8 another lord holds it and lets nobody build there, -9 excommunicated.
    pub fn mission_refusal(&self, j: usize) -> i32 {
        match self.mission_state(j) { 0 | -6 if self.parish(j) > 0 && self.shire_taken(j).is_some() => -8, no => no }
    }
    // (what others hold is no part of the state: it only decides whether the order is given)
    fn mission_state(&self, j: usize) -> i32 {
        if j >= shires::shires(self.seed).list.len() { return -1; }
        if !self.faith.begun { return -2; }
        if self.feudal_excommunicated() { return -9; }
        if self.parish(j) >= PARISH_TOP || self.home_shire() == Some(j) { return -7; }
        if self.faith.missions.iter().any(|m| m.shire as usize == j) { return -5; }
        if self.faith.missions.len() >= self.faith.priests as usize { return -4; }
        if !self.can_pay(self.mission_cost(j)) { return -6; }
        0
    }
    fn send_missionary(&mut self, j: usize) -> i32 {
        let no = self.mission_state(j); if no != 0 { return no; }
        for &(r, n) in self.mission_cost(j) { self.stock[r as usize] -= n; }
        let until = self.tick + self.mission_time(j);
        self.faith.missions.push(Mission { shire: j as u16, from: self.tick, until }); 0
    }

    /// Brings what the Church asks for, as much as there is: 0 all of it is there now, 1 a part, -1 nothing is asked, -6 there is nothing to bring.
    fn bring_ask(&mut self) -> i32 {
        let Some(a) = self.faith.ask.as_mut() else { return -1 };
        let n = self.stock[a.res as usize].min(a.left()); if n <= 0 { return -6; }
        self.stock[a.res as usize] -= n; a.given += n;
        if a.left() > 0 { return 1; }
        let won = self.ask_faith();
        self.faith.ask = None; self.faith.kept = self.faith.kept.saturating_add(1);
        self.faith_add(won); self.bishop_add(KEPT.0); self.judge(KEPT.1);
        self.push_event(EV_FAITH, FA_KEPT, won); 0
    }
    fn refuse_ask(&mut self) -> i32 {
        if self.faith.ask.take().is_none() { return -1; }
        self.faith.missed = self.faith.missed.saturating_add(1);
        self.faith_add(-self.ask_faith() / 2); self.bishop_add(REFUSED.0); self.judge(REFUSED.1);
        self.push_event(EV_FAITH, FA_REFUSED, 0); 0
    }

    /// Whether a power can be asked for: 0 yes, -2 no chapel yet, -4 too soon after the last time, -5 too little standing, -6 too little faith, -7 there is nobody to heal, -9 excommunicated.
    pub fn power_refusal(&self, power: u8) -> i32 {
        let Some(p) = POWERS.get(power as usize) else { return -1 };
        if !self.faith.begun { return -2; }
        if self.feudal_excommunicated() { return -9; }
        if self.tick < self.faith.again[power as usize] { return -4; }
        if self.church_standing() < p.standing { return -5; }
        if self.faith.faith < p.faith { return -6; }
        if power == P_HEALING && self.sick == 0 && !self.plague_active() { return -7; }
        0
    }
    fn use_power(&mut self, power: u8) {
        let k = power as usize; let p = POWERS[k];
        self.faith_add(-p.faith);
        self.faith.lasts[k] = self.tick + p.days * DAY; self.faith.again[k] = self.tick + p.again * DAY;
        if is_wrath(power) {
            let (standing, scale) = WRATH_COST[(power - P_LIGHTNING) as usize];
            self.faith.called = self.faith.called.saturating_add(1);
            self.bishop_add(-standing); self.judge(-scale);
            self.push_event(EV_FAITH, FA_CALLED, power as i32); return;
        }
        if power == P_HEALING { self.end_plague(); if self.choice.is_some_and(|c| c.0 == CH_PLAGUE) { self.choice = None; } }
        self.push_event(EV_FAITH, FA_BLESSED, power as i32);
    }

    /// Whether wrath can strike this village: 0 yes, -1 it is young, -2 it was struck lately. (That it is under holy protection is not told.)
    pub fn wrath_refusal(&self) -> i32 { if self.tick < YOUNG * DAY { -1 } else if self.tick < self.faith.safe { -2 } else { 0 } }
    /// Wrath that the village `from` called down: 0 it struck, 1 holy protection turned it away, or `wrath_refusal`.
    fn suffer(&mut self, power: u8, from: i32) -> i32 {
        let no = self.wrath_refusal(); if no != 0 { return no; }
        self.faith.safe = self.tick + LEFT_ALONE * DAY; self.faith.struck_by = from;
        if from != 0 { self.opinion_add(from, OP_ATTACKED, 0); }
        if self.power_on(P_WARD) { self.faith.lasts[P_WARD as usize] = self.tick; self.push_event(EV_FAITH, FA_TURNED, power as i32); return 1; }
        self.push_event(EV_FAITH, FA_STRUCK, power as i32);
        match power {
            P_LIGHTNING => self.bolts(BOLTS),
            P_FIRE => self.flames(),
            _ if self.plague_active() => self.sick = (self.sick + self.population / 10).min(self.population),
            _ => self.start_plague(),
        }
        0
    }
    /// What can be struck: buildings that stand and burn, the hall among them.
    fn targets(&self) -> Vec<usize> { (0..self.buildings.len()).filter(|&i| { let b = &self.buildings[i]; b.hp > 0.0 && b.burning <= 0.0 && b.kind != SITE && !is_edit(b.kind) && battle::flammability(b.kind, b.tier) > 0.0 }).collect() }
    fn strike(&mut self, i: usize, share: f32, what: i32) {
        let max = battle::max_hp(self.buildings[i].kind, self.buildings[i].tier);
        self.buildings[i].hp = (self.buildings[i].hp - max * share).max(max * 0.1);
        self.push_event(EV_FAITH, what, i as i32); self.ignite(i);
    }
    fn bolts(&mut self, n: usize) {
        for k in 0..n as u64 {
            let all = self.targets(); if all.is_empty() { return; }
            self.strike(all[self.church_roll(self.tick, 10 + k) as usize % all.len()], 0.35, FA_BOLT);
        }
    }
    fn flames(&mut self) {
        let mut all = self.targets(); if all.is_empty() { return; }
        let heart = all[self.church_roll(self.tick, 20) as usize % all.len()]; let (x, y) = (self.buildings[heart].x, self.buildings[heart].y);
        let far = |b: &Building| (b.x - x).powi(2) + (b.y - y).powi(2);
        all.sort_by(|&i, &j| far(&self.buildings[i]).total_cmp(&far(&self.buildings[j])).then(i.cmp(&j)));
        for i in all.into_iter().take(FLAMES) { self.strike(i, 0.25, FA_FLAMES); }
    }

    // ------------------------------------------------------------------------------------------------ what comes along (happenings.rs)
    pub(crate) fn faith_event_could(&self, kind: u8) -> bool {
        self.faith.begun && self.population > 12 && match kind { CH_ALMS => self.food() > self.population as i32, CH_PROCESSION => self.season() != 3, CH_PARDONER => self.faith.scale < 40 && self.stock[GD as usize] >= 60, _ => true }
    }
    pub(crate) fn faith_event_options(kind: u8) -> u32 { match kind { CH_STATUE | CH_PROCESSION | CH_PARDONER => 2, _ => 3 } }
    pub(crate) fn faith_event_cost(kind: u8, opt: u8) -> &'static [(u8, i32)] {
        match (kind, opt) {
            (CH_PILGRIMS, 0) => &[(GR, 50)],
            (CH_HERETIC, 1) => &[(GD, 20)],
            (CH_PROCESSION, 0) => &[(GD, 30), (GR, 40)],
            (CH_ALMS, 0) => &[(GR, 60)],
            (CH_ALMS, 1) => &[(GR, 20)],
            (CH_PARDONER, 0) => &[(GD, 60)],
            _ => &[],
        }
    }
    pub(crate) fn faith_event_answer(&mut self, kind: u8, opt: u8) {
        let (faith, standing, scale) = match (kind, opt) {
            (CH_PILGRIMS, 0) => { self.cheer(2, 4); (15, 3, 5) }
            (CH_PILGRIMS, 1) => { self.earn(GD, 25); (0, -4, -6) }   // (they pay for the way through)
            (CH_PILGRIMS, _) => (0, -1, -2),                           // no room for them
            (CH_HERETIC, 0) => { self.cheer(-3, 4); (15, 6, -2) }     // handed over to the Church
            (CH_HERETIC, 1) => (10, 2, 3),                             // answered in a debate
            (CH_HERETIC, _) => { self.cheer(3, 4); (-10, -6, -2) }     // left to speak
            (CH_STATUE, 0) => {
                let real = self.rng.range(100) < 55; self.push_event(EV_FAITH, FA_STATUE, i32::from(real));
                if real { self.cheer(5, 8); (40, 5, 4) } else { self.cheer(-2, 4); (-20, -6, -4) }
            }
            (CH_STATUE, _) => (5, 2, 0),
            (CH_PROCESSION, 0) => { self.cheer(6, 7); self.devotion = (self.devotion + 10).min(100); (20, 4, 4) }
            (CH_ALMS, 0) => { self.cheer(2, 5); (5, 1, 8) }
            (CH_ALMS, 1) => (0, 0, 3),
            (CH_ALMS, _) => (0, 0, -5),
            (CH_PARDONER, 0) => (0, 0, 15),
            (CH_PARDONER, _) => (0, -4, 2),
            _ => (0, 0, 0),
        };
        self.faith_add(faith); self.bishop_add(standing); self.judge(scale);
    }
    /// For pictures: every missionary is there now, and the Church asks for something.
    #[doc(hidden)]
    pub fn faith_hurry(&mut self) { for m in &mut self.faith.missions { m.until = self.tick; } self.faith_step(); }
    #[doc(hidden)]
    pub fn faith_ask_now(&mut self) { self.faith.ask = None; self.faith.next_ask = 0; self.church_asks(self.tick / DAY); }
    /// For pictures and tests: so much faith and standing, and a place on the scale.
    #[doc(hidden)]
    pub fn faith_set(&mut self, faith: i32, standing: i32, scale: i32, priests: u32) {
        self.faith.begun = true; self.faith.faith = faith.clamp(0, FAITH_MOST); self.faith.scale = scale.clamp(-100, 100); self.faith.priests = priests.min(PRIESTS_MOST);
        let now = self.church_standing(); self.bishop_add(standing - now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chapel_town(tier: u8) -> World {
        let mut w = World::new(1337, 0, 0);
        w.cheat(3, 0, 0);
        for (k, x, y) in [(HOUSE, 12, 4), (HOUSE, 18, 8), (HOUSE, -12, 14), (FARM, -14, 6), (CHAPEL, 4, -22)] { w.place(k, x, y, 0); }
        w.buildings.iter_mut().filter(|b| b.kind == CHAPEL).for_each(|b| b.tier = tier);
        assert!(w.standing_chapels().count() == 1, "the chapel stands");
        w.cheat(1, 20, 0); w
    }
    fn next_day(w: &mut World) { w.tick += 1; while w.tick % DAY != 0 { w.tick += 1; } w.faith_step(); w.faith_day(); }
    fn told(w: &mut World) -> Vec<(i32, i32)> { w.take_events().chunks(4).filter(|e| e[0] == EV_FAITH).map(|e| (e[1], e[2])).collect() }

    #[test]
    fn faith_begins_with_the_first_chapel_and_grows_by_what_there_is() {
        let mut bare = World::new(1337, 0, 0); next_day(&mut bare);
        assert_eq!(*bare.faith(), Faith::default(), "nothing without a chapel");
        assert_ne!(bare.snapshot()[7], b'R', "and saved as before");
        let mut w = chapel_town(0); next_day(&mut w);
        assert!(w.faith().begun && w.faith().priests == 1);
        assert_eq!(told(&mut w)[0], (FA_BEGUN, 0));
        assert_eq!(w.faith_income()[..3], [2, 2, 0]);
        let had = w.faith().faith; next_day(&mut w); assert_eq!(w.faith().faith, had + 4);
        // a better chapel has room for more priests, a missionary brings nothing at home, and what he did there pays
        assert_eq!(w.priest_refusal(), -3);
        w.buildings.iter_mut().filter(|b| b.kind == CHAPEL).for_each(|b| b.tier = 2);
        assert_eq!((w.faith_act(1, 0, 0), w.faith().priests, w.faith_income()[1]), (0, 2, 4));
        let j = (0..).find(|&j| w.mission_refusal(j) == 0).unwrap();
        assert_eq!(w.faith_act(2, j as i32, 0), 0);
        assert_eq!((w.faith_income()[1], w.mission_refusal(j), w.parish(j)), (2, -5, 0));
        w.tick += w.mission_time(j); w.faith_step();
        assert_eq!((w.parish(j), w.faith_income()[1], w.faith_income()[2]), (1, 4, 1));
        for level in 2..=PARISH_TOP { w.cheat(3, 0, 0); assert_eq!(w.faith_act(2, j as i32, 0), 0); w.tick += w.mission_time(j); w.faith_step(); assert_eq!(w.parish(j), level); }
        assert_eq!((w.faith_income()[2], w.mission_refusal(j)), (4, -7));
        // the village's own land has the chapel itself
        assert_eq!(w.mission_refusal(w.home_shire().unwrap()), -7);
        // it all comes back from a save
        let again = world_restore(&w.snapshot()).expect("a snapshot"); assert_eq!((again.faith(), again.state_hash()), (w.faith(), w.state_hash()));
        let old = snapshot_at_layout(&w.snapshot(), b"FLWORLDN"); assert_eq!(*world_restore(&old).expect("an older one").faith(), Faith::default());
    }

    #[test]
    fn the_church_asks_every_few_days_and_remembers_the_answer() {
        let mut w = chapel_town(1);
        let mut asked = vec![];
        for _ in 0..60 {
            next_day(&mut w); w.cheat(3, 0, 0);
            for (what, n) in told(&mut w) { if what == FA_ASK { assert!(n / 32 >= 10); asked.push(w.tick / DAY); let (had, standing) = (w.faith().faith, w.church_standing()); assert_eq!(w.faith_act(3, 0, 0), 0); assert!(w.faith().faith > had && w.church_standing() >= standing + 9 || w.church_standing() == 100); } }
        }
        assert!((4..=8).contains(&asked.len()), "{asked:?}");
        let gaps: Vec<u64> = asked.windows(2).map(|d| d[1] - d[0]).collect(); assert!(gaps.iter().any(|g| g != &gaps[0]), "not on fixed days: {gaps:?}");
        // half of it, and then nothing: half the loss
        let missed = |w: &World, part: bool| {
            let mut w = world_restore(&w.snapshot()).unwrap(); w.faith_set(200, 30, 0, 1);
            while w.faith.ask.is_none() { next_day(&mut w); }
            w.faith_set(200, 30, 0, 1);
            let a = w.faith.ask.unwrap(); if part { w.stock[a.res as usize] = a.amount / 2; assert_eq!(w.faith_act(3, 0, 0), 1); }
            while w.faith.ask.is_some() { w.tick += DAY; w.church_asks(0); }
            (200 - w.faith().faith, 30 - w.church_standing(), -w.faith().scale)
        };
        let (all, half) = (missed(&w, false), missed(&w, true));
        assert_eq!((all.1, all.2), (12, 8)); assert!(half.0 < all.0 && half.1 <= 7 && half.2 <= 5, "{all:?} {half:?}");
        while w.faith.ask.is_none() { next_day(&mut w); }
        let had = w.church_standing(); assert_eq!(w.faith_act(4, 0, 0), 0); assert_eq!((w.church_standing(), w.faith_act(4, 0, 0), w.faith_act(3, 0, 0)), (had - 8, -1, -1));
    }

    #[test]
    fn heaven_and_hell_are_felt_and_drift_back() {
        assert_eq!([-100, -60, -59, -25, -24, 0, 24, 25, 59, 60, 100].map(stage), [0, 0, 1, 1, 2, 2, 2, 3, 3, 4, 4]);
        let mut w = chapel_town(0); w.faith_set(0, 0, 80, 1);
        let blessed = (w.happiness(), w.faith_income()[5], w.faith_pace(FARM)); w.faith_set(0, 0, 0, 1);
        let plain = (w.happiness(), w.faith_income()[5], w.faith_pace(FARM)); w.faith_set(0, 0, -80, 1);
        let damned = (w.happiness(), w.faith_income()[5], w.faith_pace(FARM));
        assert!(blessed.0 > plain.0 && plain.0 > damned.0 && blessed.1 > plain.1 && plain.1 > damned.1 && blessed.2 > plain.2 && plain.2 > damned.2, "{blessed:?} {plain:?} {damned:?}");
        w.faith_set(0, 0, 40, 1); for _ in 0..10 { next_day(&mut w); w.faith.ask = None; } assert!((30..40).contains(&w.faith().scale), "{}", w.faith().scale);
        w.realm_act(1, realm::TAX_HIGH as i32); for _ in 0..40 { next_day(&mut w); w.faith.ask = None; } assert!(w.faith().scale < -5, "a hard lord: {}", w.faith().scale);
        // the damned are cursed now and then, the blessed see a miracle
        for (scale, what) in [(-90, FA_CURSE), (90, FA_MIRACLE)] {
            let seen = (0..40).any(|_| { w.faith_set(0, 0, scale, 1); next_day(&mut w); told(&mut w).iter().any(|e| e.0 == what) }); assert!(seen, "{what}");
        }
        w.homage_excommunicate(); assert_eq!((w.faith_income()[5], w.power_refusal(P_HARVEST), w.priest_refusal()), (0, -9, -9));
    }

    #[test]
    fn powers_cost_faith_and_wrath_strikes_another_village() {
        let mut w = chapel_town(1); w.faith_set(500, 60, 0, 1);
        assert_eq!((w.faith_act(5, P_HARVEST as i32, 0), w.faith().faith, w.faith_pace(FARM), w.faith_act(5, P_HARVEST as i32, 0)), (0, 460, 130, -4));
        assert_eq!((w.faith_act(5, P_FIRE as i32, 0), w.faith_act(6, P_HARVEST as i32, 0), w.faith_act(5, 99, 0), w.faith_act(9, 0, 0)), (-1, -1, -1, -1));
        assert_eq!(w.faith_act(5, P_HEALING as i32, 0), -7); w.start_plague(); assert_eq!((w.faith_act(5, P_HEALING as i32, 0), w.sick, w.plague_active(), w.choice.is_none()), (0, 0, false, true));
        let banners = w.perks().banner_pct; assert_eq!((w.faith_act(5, P_ZEAL as i32, 0), w.perks().banner_pct), (0, banners + ZEAL));
        w.tick += 6 * DAY; assert_eq!((w.faith_pace(FARM), w.perks().banner_pct), (100, banners));
        // wrath costs more than faith
        w.faith_set(500, 60, 0, 1); assert_eq!(w.faith_act(6, P_LIGHTNING as i32, 0), 0); assert_eq!((w.faith().faith, w.church_standing(), w.faith().scale), (420, 54, -8));
        w.faith_set(500, 20, 0, 1); assert_eq!((w.power_refusal(P_FIRE), w.power_refusal(P_PLAGUE)), (-5, -5));
        w.faith_set(100, 100, 0, 1); assert_eq!(w.power_refusal(P_FIRE), -6);
        // a young village is left alone, so is one that was struck
        let mut v = chapel_town(0); assert_eq!(v.faith_act(7, P_LIGHTNING as i32, 5), -1); v.tick = 20 * DAY; v.take_events();
        assert_eq!(v.faith_act(7, P_LIGHTNING as i32, 5), 0); let ev = told(&mut v);
        assert_eq!(ev[0], (FA_STRUCK, P_LIGHTNING as i32)); let hit: Vec<_> = ev.iter().filter(|e| e.0 == FA_BOLT).collect(); assert!(!hit.is_empty());
        assert!(hit.iter().all(|e| { let b = &v.buildings[e.1 as usize]; b.burning > 0.0 && b.hp < battle::max_hp(b.kind, b.tier) }));
        assert_eq!((v.struck_by(), v.faith_act(7, P_FIRE as i32, 5)), (5, -2)); assert!(v.relation(5) < 0);
        v.tick += LEFT_ALONE * DAY; v.buildings.iter_mut().for_each(|b| b.burning = 0.0);
        assert_eq!(v.faith_act(7, P_FIRE as i32, 5), 0); assert!(v.buildings.iter().filter(|b| b.burning > 0.0).count() >= 3);
        v.tick += LEFT_ALONE * DAY; assert_eq!(v.faith_act(7, P_PLAGUE as i32, 5), 0); assert!(v.plague_active());
        // holy protection turns one away
        v.tick += LEFT_ALONE * DAY; v.end_plague(); v.buildings.iter_mut().for_each(|b| b.burning = 0.0); v.faith_set(100, 20, 0, 1); assert_eq!(v.faith_act(5, P_WARD as i32, 0), 0); v.take_events();
        assert_eq!((v.faith_act(7, P_FIRE as i32, 5), told(&mut v)), (1, vec![(FA_TURNED, P_FIRE as i32)])); assert!(v.buildings.iter().all(|b| b.burning <= 0.0)); assert!(!v.power_on(P_WARD));
        let again = world_restore(&v.snapshot()).unwrap(); assert_eq!(again.state_hash(), v.state_hash());
    }

    #[test]
    fn the_events_of_the_church_can_all_be_answered() {
        for kind in CH_PILGRIMS..=CH_PARDONER { for opt in 0..World::faith_event_options(kind) as u8 {
            let mut w = chapel_town(0); w.faith_set(100, 0, 0, 1); w.offer(kind);
            assert_eq!(w.choose(opt), 0, "{kind} {opt}"); assert!(w.faith().valid(w.tick, w.seed));
            assert!(opt > 0 || w.faith().faith != 100 || w.faith().scale != 0 || w.church_standing() != 0, "{kind} {opt} changes something");
        } }
        let mut w = chapel_town(0); w.tick = 30 * DAY; next_day(&mut w); for r in 0..N_RES { w.stock[r] = w.storage_cap(); }
        assert!(w.faith_event_could(CH_PILGRIMS)); let bare = World::new(1337, 0, 0); assert!((CH_PILGRIMS..=CH_PARDONER).all(|k| !bare.faith_event_could(k)));
    }

    #[test]
    fn a_damaged_faith_is_refused() {
        let w = { let mut w = chapel_town(0); next_day(&mut w); w };
        type Change = fn(&mut Faith);
        let bad: [Change; 7] = [|f| f.faith = -1, |f| f.scale = 101, |f| f.priests = 99, |f| f.parishes = vec![(9999, 1)], |f| f.parishes = vec![(1, 7)], |f| f.missions = vec![Mission { shire: 1, from: 0, until: 5 }; 2], |f| f.ask = Some(Ask { res: 200, amount: 5, given: 0, until: 5 })];
        for (k, change) in bad.into_iter().enumerate() { let mut w = world_restore(&w.snapshot()).unwrap(); change(&mut w.faith); assert!(world_restore(&w.snapshot()).is_none(), "{k}"); }
    }
}
