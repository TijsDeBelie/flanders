//! The Crown: phase 2a of the feudal realm (docs/FEUDAL-PLAN.md 3.3, 3.4.2-3.4.4, "Phase 2a as built"); since phase 2b its royal city stands in the Royal March
//! (royal.rs, royal_march.rs) and its carts travel the real way there (`crown_distance`).
//!
//! The Crown is the power of the royal city (tag `CROWN` = -1) far to the east, in the Royal March. Every village is its tenant-in-chief. Everything it does to a village lives in that village's own
//! `World` and changes only through that village's own commands and the clock, so every peer works it out the same (no draws from the village's random stream: its
//! rolls are hashes of the seed, the village's site and the day).
//!
//! The rules, in one place:
//! * **Opinion.** The Crown's opinion of the village is the phase-1 opinion with tag -1 (`relation(CROWN)`): fealty +15 (worked out), the village's own honour
//!   ((honour - 50) / 5, worked out), tribute paid on time / late, summons answered / refused, aids paid / refused, feasts, turning the king away, a licence bought,
//!   building without one ("Crown suspicion"), gifts and envoys like any village.
//! * **Titles** are granted by the Crown: renown only makes a village eligible (realm.rs `TITLES`); the next title is granted on a day the Crown's opinion is at least
//!   `GRANT_OPINION`, one step a day. A title grant brings a licence to crenellate with it.
//! * **Tribute** every season (on days 10, 20, ...): goods by title (`TRIBUTE`; a quarter more while the Crown's opinion is below 0), due `TRIBUTE_DAYS` later, paid
//!   when carts carrying the goods reach the Crown (`CH_TRIBUTE` sends them). Every day it is overdue the loss grows (1, 2 ... 5 a day, down to -60).
//! * **Summons** about once a season from Baron up (`CH_SUMMONS`): send `SUMMONS` soldiers away for `SERVICE_DAYS` days (they come back with a little experience
//!   and plunder, and are paid field wages while away), pay scutage (`SCUTAGE` coins a soldier-day, at once), or refuse (-30, honour -15).
//! * **Aids** now and then (`CH_AID`): a fixed sum by title, or refuse (-20, honour -5).
//! * **The royal progress** (`CH_PROGRESS`): lodge the court (grain, meat, coin by title; a good feast when it is paid in full and the village has a plaza or a keep:
//!   +20 and renown, else a poor one: -10), or turn the king away (-40, honour -10).
//! * **Trade by cart** (`crown_trade`): the Crown keeps target stocks of a few goods; its stock of each today is a hash of the day plus what this village sold it
//!   (less what it bought) today. It buys below the target and sells above, with a daily quota. A cart is decided when it arrives: tribute first, then the trade by
//!   the plan's rules (opinion above -50, not at war, no tribute more than 10 days overdue, a good it deals in today within the quota, the price asked no more than
//!   its price x (1 + opinion / 200)). Refused goods and the payment come back on a return cart.
//! * **Licence to crenellate**: stone walls above tier 1, stone towers and the keep want one. Bought for coin (cheaper with opinion), traded for with a cart of
//!   goods the Crown buys today, or granted with a title. Building without one is allowed; while such works stand unlicensed the Crown's opinion falls 2 a day.
//! * **Punishment**: refusing a demand while the Crown's opinion is below -50 records a warning; the next refusal sends the royal punitive army (siege_crown.rs).
use super::*;

/// The Crown's tag in opinions, caravans and contingents away.
pub const CROWN: i32 = -1;
/// The fealty every tenant-in-chief owes and the Crown counts in its opinion.
pub const FEALTY_BONUS: i32 = 15;
/// The benevolence of the Crown (`crown_help`): the good, below how much of it a new village is in need, below how much some of it comes along on the cart, and how much that is.
/// For the food the first two are days of meals, and the cart brings as much as a village starts with: a little more than its first ten people eat in a day.
const HELP: [(u8, i32, i32, i32); 6] = [(GR, 1, 2, START_GRAIN), (W, 20, 60, 80), (PL, 6, 15, 20), (ST, 10, 25, 40), (TL, 2, 3, 4), (GD, 5, 10, 20)];
/// The Crown's opinion needed for a title to be granted.
pub const GRANT_OPINION: i32 = 20;
/// At or below this the Crown takes nothing but tribute (and records a warning for every demand refused).
pub const EMBARGO: i32 = -50;
/// Tribute per season by title (Lord, Baron, Count, Duke): grain, iron, coin.
pub const TRIBUTE_GOODS: [u8; 3] = [GR, IR, GD];
pub const TRIBUTE: [[i32; 3]; 4] = [[40, 0, 0], [100, 15, 25], [200, 35, 60], [300, 60, 100]];
/// Days from a tribute's demand to when it is due.
pub const TRIBUTE_DAYS: u64 = 6;
/// Tribute overdue longer than this: the Crown takes the tribute part of a cart only.
pub const OVERDUE_DAYS: u64 = 10;
/// Soldiers a summons asks for, by title (none from a Lord).
pub const SUMMONS: [u32; 4] = [0, 10, 20, 40];
pub const SERVICE_DAYS: u64 = 40;
/// Coins a soldier-day for scutage.
pub const SCUTAGE: i32 = 2;
/// Coins of plunder each soldier brings home from the Crown's campaign.
pub const PLUNDER: i32 = 4;
/// An aid by title.
pub const AID: [i32; 4] = [30, 80, 150, 250];
/// What lodging the royal progress costs a Lord (grain, meat, coin); each title adds half again.
pub const PROGRESS: [(u8, i32); 3] = [(GR, 120), (ME, 20), (GD, 40)];
/// Renown a good feast for the king is remembered by.
pub const FEAST_RENOWN: u32 = 15;
/// What a licence to crenellate costs at opinion 0 (x (200 - opinion) / 200).
pub const LICENCE_PRICE: i32 = 300;
/// `want` of a cart sent to trade for the licence.
pub const WANT_LICENCE: u8 = 200;
/// The goods the Crown trades in, and its target stock of each. Its daily quota of each is a quarter of the target (half again with a market charter).
pub const GOODS: [u8; 9] = [W, PL, ST, IR, GR, TL, ME, BD, CH];
pub const TARGET: [i32; 9] = [400, 200, 400, 120, 600, 60, 100, 150, 100];
/// How much the king's roads shorten the way to the royal city (see `crown_distance`).
pub const KINGS_ROADS: f32 = 0.33;
/// Most orders and return carts on the road at once.
pub const MAX_CARTS: usize = 64;
const MAX_SERVICE: usize = 8;

/// Why the Crown sent a cart back (`CrownCart::reason`; 0 is a payment).
pub const RF_EMBARGO: u8 = 1;
pub const RF_WAR: u8 = 2;
pub const RF_OVERDUE: u8 = 3;
pub const RF_NOT_WANTED: u8 = 4;
pub const RF_QUOTA: u8 = 5;
pub const RF_PRICE: u8 = 6;
pub const RF_NOT_OWED: u8 = 7;
pub const RF_TOO_LITTLE: u8 = 8;
pub const RF_HELD: u8 = 9;

/// What a Crown event says (EV_CROWN's `a`).
pub const CR_TRIBUTE: i32 = 1;      // tribute demanded: b = the title
pub const CR_TRIBUTE_PART: i32 = 2; // tribute received: b = amount * 32 + resource
pub const CR_TRIBUTE_PAID: i32 = 3; // all paid: b = 1 on time, 0 late
pub const CR_OVERDUE: i32 = 4;      // b = days overdue
pub const CR_REFUSED: i32 = 5;      // a cart turned back: b = reason * 32 + resource
pub const CR_SOLD: i32 = 6;         // the Crown took the goods: b = what comes back (amount * 32 + resource)
pub const CR_HOME: i32 = 7;         // a cart back from the Crown: b = amount * 32 + resource
pub const CR_SERVICE_HOME: i32 = 8; // soldiers back from the Crown's campaign: b = soldiers
pub const CR_LICENCE: i32 = 9;      // a licence to crenellate: b = 0 bought, 1 granted with a title, 2 traded for
pub const CR_WARNING: i32 = 10;     // the Crown warns a village that defies it below -50 (the next refusal sends the punitive army: siege_crown.rs)
pub const CR_GIFT: i32 = 11;        // a gift reached the Crown
pub const CR_SUSPICION: i32 = 12;   // unlicensed works first noticed
pub const CR_TITLE: i32 = 13;       // a title is due but the Crown's opinion is too low: b = the title waiting

/// A cart of ours on its way to the Crown, with what we asked for: `want` GD (sell the goods for coin), a good (buy it with the coin carried), `WANT_LICENCE`;
/// `ask` the price per unit in hundredths of a coin (0: the Crown's price).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct CrownOrder { pub start: u64, pub res: u8, pub amount: i32, pub want: u8, pub ask: i32 }
/// A cart coming back from the Crown: a payment (reason 0) or goods it refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct CrownCart { pub res: u8, pub amount: i32, pub eta: u64, pub reason: u8 }

/// The Crown's dealings with this village (hashed, snapshot layout K).
#[derive(Clone, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Crown {
    pub owed: [i32; 3],          // tribute still owed: grain, iron, coin
    pub due: u64,                // the tick the oldest tribute owed fell (or falls) due; 0 none owed
    pub demand: u8,              // a demand waiting to be put to the player (CH_TRIBUTE.., 0 none)
    pub demand_arg: i32,         // the soldiers a summons asks for, the coins of an aid
    pub last: [u64; 3],          // the day of the last summons, aid and progress
    pub service: Vec<(u64, [u32; NK])>,   // soldiers away on the Crown's campaign: the tick they come back, and who
    pub trade_day: u64,          // the day `used` and `net` are for
    pub used: [i32; 9],          // the quota of each good used today
    pub net: [i32; 9],           // what this village sold the Crown of each good today, less what it bought
    pub orders: Vec<CrownOrder>,
    pub returns: Vec<CrownCart>,
    pub licence: bool,
    pub feasts: u32,             // good feasts for the king (renown)
    pub warnings: u32,
}

impl Crown {
    pub fn valid(&self) -> bool {
        let units_ok = |u: &[u32; NK]| u.iter().all(|&n| n <= 100_000);
        self.owed.iter().all(|&n| (0..=100_000).contains(&n)) && matches!(self.demand, 0 | CH_TRIBUTE | CH_SUMMONS | CH_AID | CH_PROGRESS) && (0..=1_000_000).contains(&self.demand_arg)
            && self.service.len() <= MAX_SERVICE && self.service.iter().all(|s| units_ok(&s.1))
            && self.used.iter().all(|&n| (0..=100_000).contains(&n)) && self.net.iter().all(|&n| (-100_000..=100_000).contains(&n))
            && self.orders.len() <= MAX_CARTS && self.returns.len() <= MAX_CARTS
            && self.orders.iter().all(|o| o.res < 2 * GIFT_FLAG && ((o.res & !GIFT_FLAG) as usize) < N_RES && (1..=500).contains(&o.amount) && ((o.want as usize) < N_RES || o.want == WANT_LICENCE) && (0..=100_000).contains(&o.ask))
            && self.returns.iter().all(|c| (c.res as usize) < N_RES && (1..=100_000).contains(&c.amount) && c.reason <= RF_HELD)
    }
    pub fn mix(&self, mix: &mut dyn FnMut(u64)) {
        for &n in &self.owed { mix(n as u64); } mix(self.due); mix(self.demand as u64); mix(self.demand_arg as u64); for &d in &self.last { mix(d); }
        mix(self.service.len() as u64); for (t, u) in &self.service { mix(*t); for &n in u { mix(n as u64); } }
        mix(self.trade_day); for &n in &self.used { mix(n as u64); } for &n in &self.net { mix(n as i64 as u64); }
        mix(self.orders.len() as u64); for o in &self.orders { mix(o.start); mix(o.res as u64); mix(o.amount as u64); mix(o.want as u64); mix(o.ask as u64); }
        mix(self.returns.len() as u64); for c in &self.returns { mix(c.res as u64); mix(c.amount as u64); mix(c.eta); mix(c.reason as u64); }
        mix(self.licence as u64); mix(self.feasts as u64); mix(self.warnings as u64);
    }
    /// What the village has away on service, by kind.
    pub fn serving(&self) -> [u32; NK] { let mut u = [0u32; NK]; for s in &self.service { for k in 0..NK { u[k] = u[k].saturating_add(s.1[k]); } } u }
}

pub(crate) fn is_crown_choice(kind: u8) -> bool { matches!(kind, CH_TRIBUTE | CH_SUMMONS | CH_AID | CH_PROGRESS) }

/// A well-mixed 64-bit hash (splitmix64): the Crown's rolls, never the village's random stream.
fn mix64(mut z: u64) -> u64 { z = z.wrapping_add(0x9E3779B97F4A7C15); z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9); z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB); z ^ (z >> 31) }

impl World {
    /// The Crown's roll `k` for this village on day `day`: a hash of the seed, the village's site and the day.
    fn crown_roll(&self, day: u64, k: u64) -> u64 { mix64(self.seed ^ mix64(((self.ox as i64 as u64) << 32) ^ (self.oy as i64 as u64 & 0xFFFF_FFFF)) ^ mix64(day.wrapping_mul(0x51_7CC1_B727_220A) ^ k)) }
    /// The Crown's opinion of this village.
    pub(crate) fn crown_opinion(&self) -> i32 { self.relation(CROWN) }
    /// The way from the village to the royal city, in caravan units: overland to where the king's road leaves the old land (a straight line, a sixth longer for the
    /// lie of the land), then the king's road itself over the land bridge and the royal bridge to the city's west gate and on to the keep (royal_march::March, a pure function
    /// of the seed), the whole of it shortened by `KINGS_ROADS` (paved royal roads and post-horses: about 1.5 to 4 days, as when the Crown was off the map).
    pub(crate) fn crown_distance(&self) -> f32 {
        let m = terrain::march(self.seed);
        let overland = (self.ox as f32 - m.head.0).hypot(self.oy as f32 - m.head.1) * 1.15;
        (overland + m.road_length() + royal::R_OUTER) * KINGS_ROADS
    }
    /// Ticks a cart takes to reach the Crown (or come back) if it set out now: as any caravan over `crown_distance`.
    pub(crate) fn crown_ticks(&self) -> u64 { let pct = self.caravan_speed_percent().max(1); 60 * 100 / pct as u64 + (self.crown_distance() / (CARAVAN_SPEED * pct as f32 / 100.0)) as u64 }
    /// Are we at war with the Crown (a declaration on tag -1 in force)?
    fn crown_war(&self) -> bool { self.wars.iter().any(|w| w.0 == CROWN) || self.opinions.iter().any(|o| o.tag == CROWN && o.reason == OP_WAR && o.value < 0) }
    /// Days the oldest tribute is overdue (0 when none is).
    pub(crate) fn tribute_overdue_days(&self) -> u64 { if self.crown.due > 0 && self.tick > self.crown.due { (self.tick - self.crown.due) / DAY } else { 0 } }
    /// Stone walls above tier 1, stone towers or a keep stand.
    pub(crate) fn crenellated(&self) -> bool { self.buildings.iter().any(|b| (b.kind == WALL && b.tier >= 2) || (b.kind == TOWER && b.tier >= 1) || b.kind == KEEP) }
    /// The licence's price now.
    pub(crate) fn licence_price(&self) -> i32 { LICENCE_PRICE * (200 - self.crown_opinion().clamp(-100, 100)) / 200 }
    /// The tribute one season asks of this village now.
    pub(crate) fn tribute_due_now(&self) -> [i32; 3] {
        let t = TRIBUTE[(self.realm.title as usize).min(3)];
        let t = if self.freedom(crate::cloth::F_TOLL) { t.map(|n| n * 5 / 4) } else { t };   // (a town without toll costs the Crown money)
        if self.crown_opinion() < 0 { t.map(|n| n * 5 / 4) } else { t }
    }
    /// Tribute goods already on the road to the Crown.
    fn tribute_en_route(&self, res: u8) -> i32 { self.caravans.iter().filter(|c| c.to == CROWN && c.res == res).map(|c| c.amount).sum() }
    /// What `CH_TRIBUTE`'s "send the carts" takes from the stores: what is owed less what is already on the road.
    pub fn tribute_cost(&self) -> Vec<i32> {
        let mut v = vec![];
        for (i, &r) in TRIBUTE_GOODS.iter().enumerate() { let n = (self.crown.owed[i] - self.tribute_en_route(r)).max(0); if n > 0 { v.extend([r as i32, n]); } }
        v
    }
    /// What lodging the royal progress costs now.
    pub(crate) fn progress_cost(&self) -> Vec<i32> { let m = 2 + self.realm.title.min(3) as i32; PROGRESS.iter().flat_map(|&(r, n)| [r as i32, n * m / 2]).collect() }
    /// A refusal while the Crown's opinion is below `EMBARGO`: a warning (the punitive army of phase 2c starts from here).
    /// Since phase 2c the first refusal is a warning and the next sends the royal punitive army (siege_crown.rs `crown_punish_refusal`).
    fn crown_warn_if_hostile(&mut self) { self.crown_punish_refusal(); }
    fn honour_up(&mut self, n: i32) { self.honour = (self.honour + n).min(100); }
    fn honour_down(&mut self, n: i32) { self.honour = (self.honour - n).max(0); }

    // ---------------------------------------------------------------- the Crown's stores and prices
    fn crown_trade_day(&mut self) { let day = self.tick / DAY; if self.crown.trade_day != day { self.crown.trade_day = day; self.crown.used = [0; 9]; self.crown.net = [0; 9]; } }
    /// The Crown's stock of good `i` today: its target x 50..150% (a hash of the day), plus what this village sold it today.
    fn crown_stock(&self, i: usize) -> i32 {
        let day = self.tick / DAY; let net = if self.crown.trade_day == day { self.crown.net[i] } else { 0 };
        TARGET[i] * (50 + (self.crown_roll(day, 100 + i as u64) % 101) as i32) / 100 + net
    }
    fn crown_quota_left(&self, i: usize) -> i32 {
        let quota = TARGET[i] / 4 * if self.realm.has(realm::CH_MARKET) { 3 } else { 2 } / 2;
        let used = if self.crown.trade_day == self.tick / DAY { self.crown.used[i] } else { 0 };
        (quota - used).max(0)
    }
    /// What the Crown pays for a unit of good `i` (hundredths of a coin): 80% of the base price at its target, up to 130% the further below it is.
    fn crown_buy_x100(&self, i: usize) -> i32 { let (t, s) = (TARGET[i], self.crown_stock(i)); let d = ((t - s).max(0) * 100 / t).min(50); PRICE[GOODS[i] as usize] * (80 + d) }
    /// What the Crown asks for a unit of good `i`: 130% of the base price at its target, down to 80% the further above it is; worse with low opinion, better with high.
    fn crown_sell_x100(&self, i: usize) -> i32 {
        let (t, s) = (TARGET[i], self.crown_stock(i)); let d = ((s - t).max(0) * 100 / t).min(50);
        let op = self.crown_opinion().clamp(-100, 100);
        let p = PRICE[GOODS[i] as usize] * (130 - d) * (100 - op / 4) / 100;
        if op >= 60 { p * 9 / 10 } else { p }
    }

    // ---------------------------------------------------------------- the day
    /// The Crown's day: tribute demanded and counted overdue, suspicion, soldiers home from service, demands rolled and put to the player.
    pub(crate) fn crown_day(&mut self) {
        let now = self.tick; let day = now / DAY; if day == 0 { return; }
        // a king pays himself the royal city's income; a ransomed Crown keeps quiet for a year (siege_crown.rs)
        if self.crown_war_day() { self.crown_service_home(); return; }
        if self.liege_tag() != CROWN || self.town().free { self.crown_service_home(); return; }   // (a free city owes nobody anything: cloth.rs)
        // tribute: every season
        if day % SEASON_DAYS == 0 {
            let t = self.tribute_due_now();
            for i in 0..3 { self.crown.owed[i] = (self.crown.owed[i] + t[i]).min(4 * TRIBUTE[3][i].max(TRIBUTE[0][i])); }
            if self.crown.due == 0 && self.crown.owed.iter().any(|&n| n > 0) { self.crown.due = now + TRIBUTE_DAYS * DAY; }
            self.push_event(EV_CROWN, CR_TRIBUTE, self.realm.title as i32);
            if self.crown.demand == 0 { self.crown.demand = CH_TRIBUTE; }
        }
        // overdue: the loss grows each day
        let over = self.tribute_overdue_days();
        if over > 0 { self.opinion_add(CROWN, OP_TRIBUTE_LATE, -(over.min(5) as i32)); if over == 1 || over % 5 == 0 { self.push_event(EV_CROWN, CR_OVERDUE, over as i32); } }
        // building without a licence
        let suspicious = self.opinions.iter().any(|o| o.tag == CROWN && o.reason == OP_SUSPICION);
        if !self.crown.licence && self.crenellated() { if !suspicious { self.push_event(EV_CROWN, CR_SUSPICION, 0); } self.opinion_add(CROWN, OP_SUSPICION, -2); }
        else if suspicious { self.opinion_add(CROWN, OP_SUSPICION, 1); }
        // soldiers home from the Crown's campaign
        self.crown_service_home();
        // demands (never on a tribute day, one at a time)
        if self.crown.demand == 0 && day % SEASON_DAYS != 0 && !matches!(self.choice, Some((k, _)) if is_crown_choice(k)) {
            let title = self.realm.title.min(3) as usize;
            let since = |d: u64| day.saturating_sub(d);
            if title >= 1 && self.crown.service.is_empty() && since(self.crown.last[0]) >= 2 * SEASON_DAYS && self.crown_roll(day, 1) % SEASON_DAYS == 0 {
                self.crown.demand = CH_SUMMONS; self.crown.demand_arg = SUMMONS[title] as i32; self.crown.last[0] = day;
            } else if since(self.crown.last[1]) >= 25 && self.crown_roll(day, 2) % 20 == 0 {
                self.crown.demand = CH_AID; self.crown.demand_arg = AID[title]; self.crown.last[1] = day;
            } else if self.population >= 25 && since(self.crown.last[2]) >= 40 && self.crown_roll(day, 3) % 30 == 0 {
                self.crown.demand = CH_PROGRESS; self.crown.demand_arg = 0; self.crown.last[2] = day;
            }
        }
        self.crown_put_demand();
    }
    /// Put the waiting demand to the player when no other decision is waiting.
    pub(crate) fn crown_put_demand(&mut self) {
        if self.crown.demand == 0 || self.choice.is_some() { return; }
        let k = self.crown.demand; self.crown.demand = 0;
        if k == CH_TRIBUTE && self.tribute_cost().is_empty() { return; }   // (all paid, or on the road)
        self.offer(k);
    }
    /// Titles: granted by the Crown when renown makes the village eligible and its opinion is high enough (one step a day). Called from the realm's day.
    pub(crate) fn crown_titles(&mut self) {
        if self.liege_tag() != CROWN { return; }
        let eligible = Self::title_of(self.renown());
        if eligible <= self.realm.title { return; }
        if self.crown_opinion() < GRANT_OPINION { if (self.tick / DAY) % 5 == 0 { self.push_event(EV_CROWN, CR_TITLE, self.realm.title as i32 + 1); } return; }
        self.realm.title += 1; self.feudal_aid_occasion(); self.push_event(EV_REALM, realm::R_TITLE, self.realm.title as i32);
        if !self.crown.licence { self.crown.licence = true; self.push_event(EV_CROWN, CR_LICENCE, 1); }
    }
    fn crown_service_home(&mut self) {
        let now = self.tick;
        let (home, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.crown.service).into_iter().partition(|s| s.0 <= now);
        self.crown.service = rest;
        for (_, u) in home {
            let got = self.take_contingent(CROWN, &u);
            let mut n = 0u32;
            for k in 0..NK { self.away[k] -= got[k]; self.army[k] = self.army[k].saturating_add(got[k]).min(ARMY_MAX); self.vets[k] = (self.vets[k] + got[k] / 2).min(self.army[k]); n += got[k]; }
            let cap = self.storage_cap(); self.stock[GD as usize] = Self::add_capped(self.stock[GD as usize], n as i32 * PLUNDER, cap);
            self.push_event(EV_CROWN, CR_SERVICE_HOME, n as i32);
        }
    }

    // ---------------------------------------------------------------- the demands as decisions
    pub(crate) fn crown_choice_options(kind: u8) -> u32 { match kind { CH_TRIBUTE => 2, CH_SUMMONS => 3, CH_AID => 2, CH_PROGRESS => 2, _ => 0 } }
    pub(crate) fn crown_choice_cost(&self, kind: u8, opt: u8) -> Vec<i32> {
        match (kind, opt) {
            (CH_TRIBUTE, 0) => self.tribute_cost(),
            (CH_SUMMONS, 1) => vec![GD as i32, SCUTAGE * self.crown.demand_arg * SERVICE_DAYS as i32],
            (CH_AID, 0) => vec![GD as i32, self.crown.demand_arg],
            (CH_PROGRESS, 0) => self.progress_cost(),
            _ => vec![],
        }
    }
    /// Answer the Crown's demand. 0 done, -6 cannot afford it (or too few soldiers at home to serve).
    pub(crate) fn crown_choose(&mut self, kind: u8, opt: u8) -> i32 {
        let cost = self.crown_choice_cost(kind, opt);
        let afford = cost.chunks(2).all(|c| self.stock[c[0] as usize] >= c[1]);
        let now = self.tick;
        match (kind, opt) {
            (CH_TRIBUTE, 0) => {
                if !afford { return -6; }
                let eta = now + self.crown_ticks();
                for c in cost.chunks(2) {
                    self.stock[c[0] as usize] -= c[1];
                    let mut left = c[1];
                    while left > 0 { let n = left.min(500); left -= n; self.caravans.push(Caravan { res: c[0] as u8, amount: n, to: CROWN, start: now, eta, escort: 0 }); }
                }
            }
            (CH_SUMMONS, 0) => {
                let want = self.crown.demand_arg.max(0) as u32;
                if self.army.iter().sum::<u32>() < want || self.crown.service.len() >= MAX_SERVICE { return -6; }
                let mut u = [0u32; NK]; let mut left = want;
                for k in [0usize, 1, 2, 3, 4, 5].into_iter().filter(|&k| k < NK) { let t = left.min(self.army[k]); u[k] = t; left -= t; }
                for k in 0..NK { self.army[k] -= u[k]; self.vets[k] = self.vets[k].min(self.army[k]); self.away[k] += u[k]; }
                match self.away_to.iter_mut().find(|c| c.0 == CROWN) { Some(c) => for k in 0..NK { c.1[k] += u[k]; }, None => self.away_to.push((CROWN, u)) }
                self.crown.service.push((now + SERVICE_DAYS * DAY, u));
                self.opinion_set(CROWN, OP_SUMMONS_ANSWERED, 10, 30); self.honour_up(3);
            }
            (CH_SUMMONS, 1) => { if !afford { return -6; } self.stock[GD as usize] -= cost[1]; self.opinion_set(CROWN, OP_SUMMONS_ANSWERED, 5, 30); self.honour_up(1); }
            (CH_SUMMONS, 2) => { self.opinion_add(CROWN, OP_SUMMONS_REFUSED, 0); self.honour_down(15); self.crown_warn_if_hostile(); }
            (CH_AID, 0) => { if !afford { return -6; } self.stock[GD as usize] -= cost[1]; self.opinion_add(CROWN, OP_AID_PAID, 0); self.honour_up(3); }
            (CH_AID, 1) => { self.opinion_add(CROWN, OP_AID_REFUSED, 0); self.honour_down(5); self.crown_warn_if_hostile(); }
            (CH_PROGRESS, 0) => {   // the court is lodged with whatever there is: a good feast only when it is all paid and the village has a plaza or a keep
                for c in cost.chunks(2) { let t = c[1].min(self.stock[c[0] as usize].max(0)); self.stock[c[0] as usize] -= t; }
                let hall = self.buildings.iter().any(|b| b.kind == PLAZA || b.kind == KEEP);
                if afford && hall { self.opinion_set(CROWN, OP_FEAST, 20, 30); self.crown.feasts = self.crown.feasts.saturating_add(1); self.mood = 8; self.mood_until = now + 6 * DAY; }
                else { self.opinion_set(CROWN, OP_FEAST, -10, 30); }
            }
            (CH_PROGRESS, 1) => { self.opinion_add(CROWN, OP_TURNED_AWAY, 0); self.honour_down(10); self.crown_warn_if_hostile(); }
            _ => {}
        }
        if kind != CH_TRIBUTE { self.crown.demand_arg = 0; }
        self.choice = None; self.push_event(EV_CHOSE, kind as i32, opt as i32);
        0
    }

    // ---------------------------------------------------------------- carts
    /// A cart reached the Crown: a gift is remembered; tribute goods pay what is owed first; the rest is a trade, decided by the Crown's rules.
    pub(crate) fn crown_cart_arrived(&mut self, res: u8, amount: i32, start: u64) {
        let order = self.crown.orders.iter().position(|o| o.start == start && o.res == res && o.amount == amount).map(|i| self.crown.orders.remove(i));
        let (want, ask) = order.map_or((GD, 0), |o| (o.want, o.ask));
        if res & GIFT_FLAG != 0 { let w = Self::gift_warmth(res & !GIFT_FLAG, amount); self.opinion_add(CROWN, OP_GIFT, w); self.push_event(EV_CROWN, CR_GIFT, w); return; }
        if res as usize >= N_RES { return; }
        let mut left = amount;
        let overdue = self.tribute_overdue_days() > OVERDUE_DAYS;   // (judged as the cart arrives, before its tribute part is counted)
        if let Some(i) = TRIBUTE_GOODS.iter().position(|&r| r == res) {
            let take = left.min(self.crown.owed[i]);
            if take > 0 {
                self.crown.owed[i] -= take; left -= take; self.push_event(EV_CROWN, CR_TRIBUTE_PART, take * 32 + res as i32);
                if self.crown.owed.iter().all(|&n| n == 0) {
                    let on_time = self.tick <= self.crown.due;
                    if on_time { self.opinion_add(CROWN, OP_TRIBUTE_PAID, 0); self.honour_up(1); }
                    self.crown.due = 0; self.push_event(EV_CROWN, CR_TRIBUTE_PAID, on_time as i32);
                }
            }
        }
        if left <= 0 { return; }
        let back = self.tick.saturating_sub(start).max(1);
        match self.crown_answer(res, left, want, ask, overdue) {
            Ok(pay) => { for (r, n) in pay { if n > 0 { self.crown_cart_home(r, n, back, 0); self.push_event(EV_CROWN, CR_SOLD, n * 32 + r as i32); } } }
            Err(reason) => { self.crown_cart_home(res, left, back, reason); self.push_event(EV_CROWN, CR_REFUSED, reason as i32 * 32 + res as i32); }
        }
    }
    fn crown_cart_home(&mut self, res: u8, amount: i32, ticks: u64, reason: u8) {
        if self.crown.returns.len() >= MAX_CARTS { let cap = self.storage_cap(); self.stock[res as usize] = Self::add_capped(self.stock[res as usize], amount, cap); return; }   // (the road is full: it is settled at once)
        self.crown.returns.push(CrownCart { res, amount: amount.min(100_000), eta: self.tick + ticks, reason });
    }
    /// Carts back from the Crown unload.
    pub(crate) fn crown_carts_step(&mut self) {
        if self.crown.returns.is_empty() { return; }
        let now = self.tick; let cap = self.storage_cap();
        let (home, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.crown.returns).into_iter().partition(|c| c.eta <= now);
        self.crown.returns = rest;
        for c in home { self.stock[c.res as usize] = Self::add_capped(self.stock[c.res as usize], c.amount, cap); self.push_event(EV_CROWN, CR_HOME, c.amount.min(1 << 20) * 32 + c.res as i32); }
    }
    /// The Crown's answer to the trade part of a cart: what comes back as payment, or why it refuses.
    fn crown_answer(&mut self, res: u8, amount: i32, want: u8, ask: i32, overdue: bool) -> Result<Vec<(u8, i32)>, u8> {
        self.crown_trade_day();
        if res == GD && want == GD { return Err(RF_NOT_OWED); }
        let op = self.crown_opinion().clamp(-100, 100);
        if op <= EMBARGO { return Err(RF_EMBARGO); }
        if self.crown_war() { return Err(RF_WAR); }
        if overdue { return Err(RF_OVERDUE); }
        if want == WANT_LICENCE {
            if self.crown.licence { return Err(RF_HELD); }
            let Some(i) = GOODS.iter().position(|&g| g == res) else { return Err(RF_NOT_WANTED) };
            if self.crown_stock(i) >= TARGET[i] { return Err(RF_NOT_WANTED); }
            if amount * self.crown_buy_x100(i) / 100 < self.licence_price() { return Err(RF_TOO_LITTLE); }
            self.crown.net[i] = (self.crown.net[i] + amount).min(100_000);
            self.crown.licence = true; self.opinion_add(CROWN, OP_LICENCE, 0); self.push_event(EV_CROWN, CR_LICENCE, 2);
            return Ok(vec![]);
        }
        if res != GD {   // selling goods for coin
            let Some(i) = GOODS.iter().position(|&g| g == res) else { return Err(RF_NOT_WANTED) };
            if self.crown_stock(i) >= TARGET[i] { return Err(RF_NOT_WANTED); }
            if amount > self.crown_quota_left(i) { return Err(RF_QUOTA); }
            let price = self.crown_buy_x100(i);
            if ask > 0 && ask as i64 > price as i64 * (200 + op) as i64 / 200 { return Err(RF_PRICE); }
            let per = if ask > 0 { ask } else if op >= 60 { price * 11 / 10 } else { price };
            self.crown.used[i] += amount; self.crown.net[i] = (self.crown.net[i] + amount).min(100_000);
            return Ok(vec![(GD, (amount as i64 * per as i64 / 100).min(100_000) as i32)]);
        }
        // buying a good with the coin carried
        let Some(i) = GOODS.iter().position(|&g| g == want) else { return Err(RF_NOT_WANTED) };
        let spare = self.crown_stock(i) - TARGET[i];
        if spare <= 0 { return Err(RF_NOT_WANTED); }
        let price = self.crown_sell_x100(i).max(1);
        if ask > 0 && price > ask { return Err(RF_PRICE); }
        let units = (amount * 100 / price).min(self.crown_quota_left(i)).min(spare).min(500);
        if units <= 0 { return Err(RF_QUOTA); }
        let cost = ((units * price + 99) / 100).min(amount);
        self.crown.used[i] += units; self.crown.net[i] = (self.crown.net[i] - units).max(-100_000);
        Ok(vec![(want, units), (GD, amount - cost)])
    }
}

#[wasm_bindgen]
impl World {
    /// Send a cart to the Crown (`crown` op, kind 1): `amount` of `res` (a gift with `GIFT_FLAG`), and what we want for it: GD to sell the goods for coin, a good to buy it
    /// with the coin carried (res GD), `WANT_LICENCE` (200) to trade the goods for a licence to crenellate. `ask`: the price per unit in hundredths of a coin (0: the Crown's).
    /// Tribute goods on any cart pay what is owed first. 0 sent; -1 nonsense, -2 not enough in store, -3 not enough spearmen for the escort, -4 no cart free, -7 such a cart
    /// already set out this tick.
    pub fn crown_trade(&mut self, res: u8, amount: i32, want: u8, ask: i32, escort: u32) -> i32 {
        let base = res & !GIFT_FLAG;
        if res >= 2 * GIFT_FLAG || base as usize >= N_RES || !(1..=500).contains(&amount) || !(0..=100_000).contains(&ask) { return -1; }
        if !((want as usize) < N_RES || want == WANT_LICENCE) { return -1; }
        if res & GIFT_FLAG == 0 && base != GD && want != GD && want != WANT_LICENCE { return -1; }   // (goods are sold for coin, or traded for the licence)
        if base == GD && want == WANT_LICENCE { return -1; }   // (the licence is bought for coin with `buy_licence`)
        if self.crown.orders.len() >= MAX_CARTS { return -4; }
        if self.crown.orders.iter().any(|o| o.start == self.tick && o.res == res && o.amount == amount) { return -7; }
        let code = self.caravan_send(res, amount, CROWN, self.crown_distance(), escort);
        if code != 0 { return code; }
        self.crown.orders.push(CrownOrder { start: self.tick, res, amount, want, ask });
        0
    }
    /// What the Crown would send this village for nothing: [good, amount] each. Only on a village's first day, and only when it has run low on something it needs to live or build.
    pub fn crown_help_due(&self) -> Vec<i32> {
        if self.tick >= DAY { return vec![]; }
        let days = self.food_reserve_days();
        let below = |good: u8, level: i32| if good == GR { days >= 0.0 && days < f64::from(level) } else { self.stock[good as usize] < level };
        if !HELP.iter().any(|&(good, need, ..)| below(good, need)) { return vec![]; }
        HELP.iter().filter(|&&(good, _, some, _)| below(good, some)).flat_map(|&(good, .., amount)| [good as i32, amount]).collect()
    }
    /// The Crown's cart comes in (`crown` op, kind 7): the goods of `crown_help_due`, as far as the stores take them. Nothing is asked for them, and nobody thinks the worse of anybody.
    pub fn crown_help(&mut self) -> Vec<i32> {
        let due = self.crown_help_due(); let cap = self.storage_cap();
        for gift in due.chunks_exact(2) { let good = gift[0] as usize; self.stock[good] = Self::add_capped(self.stock[good], gift[1], cap); }
        due
    }
    /// Buy the licence to crenellate from the Crown for coin (`crown` op, kind 2). 0 bought, -1 already held, -6 too poor, -22 the Crown will not deal with us (embargo).
    pub fn buy_licence(&mut self) -> i32 {
        if self.crown.licence { return -1; }
        if self.crown_opinion() <= EMBARGO { return -22; }
        let price = self.licence_price();
        if self.stock[GD as usize] < price { return -6; }
        self.stock[GD as usize] -= price; self.crown.licence = true; self.opinion_add(CROWN, OP_LICENCE, 0); self.push_event(EV_CROWN, CR_LICENCE, 0);
        0
    }
    /// The Crown for the interface: [opinion, owed grain, owed iron, owed coin, tribute state (0 none owed, 1 owed, 2 overdue), days left to pay (or days overdue),
    /// waiting demand (CH_* shown or waiting, -1 none), its argument (soldiers, coins), licence held, licence price, unlicensed works standing, eligible title, title,
    /// soldiers on service, days until they come back, warnings, days a cart takes to the Crown, days to the next tribute, next tribute's grain, iron, coin,
    /// carts on the road to the Crown, carts coming back, good feasts].
    pub fn crown_flat(&self) -> Vec<i32> {
        let c = &self.crown; let now = self.tick; let day = now / DAY;
        let state = if c.due == 0 { 0 } else if now > c.due { 2 } else { 1 };
        let days = if c.due == 0 { 0 } else if now > c.due { ((now - c.due) / DAY) as i32 } else { (c.due - now).div_ceil(DAY) as i32 };
        let demand = match self.choice { Some((k, _)) if is_crown_choice(k) => k as i32, _ => if c.demand != 0 { c.demand as i32 } else { -1 } };
        let serving: u32 = c.serving().iter().sum();
        let back = c.service.iter().map(|s| s.0).min().map_or(0, |t| t.saturating_sub(now).div_ceil(DAY) as i32);
        let next = (SEASON_DAYS - day % SEASON_DAYS) as i32;
        let t = self.tribute_due_now();
        vec![self.crown_opinion(), c.owed[0], c.owed[1], c.owed[2], state, days, demand, c.demand_arg, c.licence as i32, self.licence_price(), (!c.licence && self.crenellated()) as i32,
            Self::title_of(self.renown()) as i32, self.realm.title as i32, serving as i32, back, c.warnings as i32, self.crown_ticks().div_ceil(DAY) as i32, next, t[0], t[1], t[2],
            self.caravans.iter().filter(|v| v.to == CROWN).count() as i32, c.returns.len() as i32, c.feasts as i32]
    }
    /// The Crown's market today: [good, target, stock, deals (1 buys, 2 sells, 0 neither), what it pays a unit (hundredths of a coin), the most it accepts as an asked price,
    /// what it asks a unit, quota left] each.
    pub fn crown_market_flat(&self) -> Vec<i32> {
        let op = self.crown_opinion().clamp(-100, 100);
        (0..GOODS.len()).flat_map(|i| {
            let (t, s) = (TARGET[i], self.crown_stock(i)); let buy = self.crown_buy_x100(i);
            [GOODS[i] as i32, t, s, if s < t { 1 } else if s > t { 2 } else { 0 }, if op >= 60 { buy * 11 / 10 } else { buy }, buy * (200 + op) / 200, self.crown_sell_x100(i), self.crown_quota_left(i)]
        }).collect()
    }
    /// Carts coming back from the Crown: [resource, amount, ticks left, reason (0 a payment, else RF_*)] each.
    pub fn crown_returns_flat(&self) -> Vec<i32> { self.crown.returns.iter().flat_map(|c| [c.res as i32, c.amount, c.eta.saturating_sub(self.tick) as i32, c.reason as i32]).collect() }
    /// Carts of ours on the road to the Crown with what they ask: [resource, amount, want, ask, ticks left] each (tribute carts have want GD and ask 0).
    pub fn crown_orders_flat(&self) -> Vec<i32> {
        self.caravans.iter().filter(|c| c.to == CROWN).flat_map(|c| {
            let o = self.crown.orders.iter().find(|o| o.start == c.start && o.res == c.res && o.amount == c.amount);
            [c.res as i32, c.amount, o.map_or(GD as i32, |o| o.want as i32), o.map_or(0, |o| o.ask), c.eta.saturating_sub(self.tick) as i32]
        }).collect()
    }
    /// Does the village hold the licence to crenellate?
    pub fn crown_licence(&self) -> bool { self.crown.licence }
    /// Soldiers away on the Crown's campaign, for the page to draw on the king's road: [tick they set out, tick they come back, ticks the road takes, soldiers] each.
    pub fn crown_service_flat(&self) -> Vec<i32> {
        let road = self.crown_ticks() as i32;
        self.crown.service.iter().flat_map(|s| [s.0.saturating_sub(SERVICE_DAYS * DAY) as i32, s.0 as i32, road, s.1.iter().sum::<u32>() as i32]).collect()
    }
}
