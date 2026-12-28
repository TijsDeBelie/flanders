//! The Great Fair (docs/FAIR.md): once a season merchants from everywhere meet for two days on one of five fields in the old land, each time on another one, as they did in Torhout, Bruges, Ypres,
//! Lille and Messines. The calendar and the fields come from the seed alone, so nobody has to tell anybody where to go.
//!
//! * **The peace of the fair**: while it lasts no army sets out, not the lord's, not those of the raiders and not the Crown's.
//! * **The auction**: four lots, each for a quarter of the fair. Merchants bid against the village as far as their purse goes (`limit`), and so may the lords and players round it: the game that
//!   holds them all tells what they bid (`fair_heard`). Whoever bid last pays; what the village bids is put aside, and comes back when somebody goes higher.
//! * **The stalls**: each fair wants two goods and sells two, in the manner of its town, so much of it for every village.
//! * **The contests**: shooting the popinjay off its mast, wrestling and jousting, each once for every fair.
//! * **The toll** of the fair goes to whoever holds the territory (shires.rs) that it stands in.
//!
//! Every roll is a hash of the seed, the fair and the lot, never the village's own luck.
use super::*;
use crate::world_math::{cos, hypot, sin};
use std::f32::consts::TAU;
use std::rc::Rc;

/// Torhout, Bruges, Ypres, Lille, Messines.
pub const N_TOWNS: usize = 5;
/// How far the field of a fair reaches.
pub const FIELD: f32 = 34.0;
/// How long a fair lasts, and on which day of the season it opens (from 0). There is none in the first season.
pub const FAIR_DAYS: u64 = 2;
const OPENS: u64 = 5;
/// The lots of a fair, how long each is on the block, how long new bids are taken without haste, and how long the hammer waits after a bid.
pub const LOTS: usize = 4;
pub const LOT_TIME: u64 = FAIR_DAYS * DAY / LOTS as u64;
const UNHURRIED: u64 = LOT_TIME - 30;
pub const HAMMER: u64 = 24;

/// What comes under the hammer.
pub const L_HORSES: u8 = 0;
pub const L_ENGINE: u8 = 1;
pub const L_MASON: u8 = 2;
pub const L_SPICES: u8 = 3;
pub const L_RELIC: u8 = 4;
pub const L_TAPESTRY: u8 = 5;
pub const L_LION: u8 = 6;
pub const L_MAP: u8 = 7;
pub const L_TOOLS: u8 = 8;
pub const N_LOTS: usize = 9;
/// What each is worth to a merchant.
const WORTH: [i32; N_LOTS] = [150, 140, 90, 80, 160, 150, 220, 60, 110];
pub const HORSES: u32 = 2;
pub const MASON_DAYS: u64 = 8;
pub const SPICE_DAYS: u64 = 8;
pub const TOOLS: i32 = 25;
const MAPPED: f32 = 520.0;

/// Who made a bid: nobody yet, this village, a merchant (-1 to `-MERCHANTS`), and what is above 0 but `ME` is the tag of another village.
pub const NOBODY: i32 = 0;
pub const ME: i32 = i32::MAX;
pub const MERCHANTS: i32 = 5;

/// What the fair of each town wants and sells, in percent of what the goods are worth.
pub const TRADE: [[(u8, i32); 2]; N_TOWNS] = [[(CH, 180), (IR, 160)], [(LK, 185), (BR, 170)], [(LK, 190), (BD, 180)], [(GR, 230), (PL, 175)], [(SM, 190), (ST, 180)]];
pub const WARES: [[(u8, i32); 2]; N_TOWNS] = [[(GR, 65), (W, 60)], [(SF, 60), (IO, 70)], [(WL, 60), (TL, 72)], [(CL, 60), (BR, 72)], [(WL, 60), (GR, 60)]];

/// The contests: the popinjay on its mast, the wrestlers' ring and the lists.
pub const C_SHOOT: usize = 0;
pub const C_WRESTLE: usize = 1;
pub const C_JOUST: usize = 2;
/// The arrows each shooter has.
pub const ARROWS: u8 = 5;
/// What the winner of each contest gets, and what it costs to enter the two that are fought.
pub const PRIZES: [i32; 3] = [60, 40, 90];
pub const FEES: [i32; 3] = [0, 10, 20];
/// Whoever wins this many bouts has won.
pub const BOUTS: u8 = 2;

/// Treasures that stay with whoever bought them, a bit each.
pub const T_RELIC: u8 = 1;
pub const T_TAPESTRY: u8 = 2;
pub const T_LION: u8 = 4;

/// What the holder of the land gets for each day of a fair.
pub const FAIR_TOLL: i32 = 45;

/// What an event of the fair says (EV_FAIR's `a`; `b` is a number).
pub const FA_SOON: i32 = 1;    // it opens tomorrow: b = the town
pub const FA_OPEN: i32 = 2;    // it is open: b = the town
pub const FA_OVER: i32 = 3;    // it is over: b = the town
pub const FA_OUTBID: i32 = 4;  // somebody went higher than the village: b = the lot (0 to 3)
pub const FA_WON: i32 = 5;     // a lot is the village's: b = the lot
pub const FA_LOST: i32 = 6;    // one it bid on went to somebody else: b = the lot
pub const FA_TOLL: i32 = 7;    // the fair stands on the village's land: b = the gold

/// A fair on the calendar: its number, its town, and from when until when it lasts.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FairDays { pub no: u64, pub town: u8, pub from: u64, pub until: u64 }

/// A bid: by whom, how much, and when.
#[derive(Clone, Copy, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Bid { pub who: i32, pub price: i32, pub at: u64 }

/// A lot on the block: which it is (0 to 3), what it is, and until when it can stay there.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lot { pub i: usize, pub kind: u8, pub until: u64 }

/// A contest fought in bouts: how many each side has won, and the last two moves.
#[derive(Clone, Copy, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Bouts { pub fought: u8, pub ours: u8, pub theirs: u8, pub last: (u8, u8) }
impl Bouts { pub fn over(&self) -> bool { self.ours >= BOUTS || self.theirs >= BOUTS } }

/// What a stall wants or sells: how much of it is left for this village, and the price in coins x 100.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stall { pub res: u8, pub left: i32, pub x100: i32, pub wants: bool }

/// A village at the fair (hashed, snapshot layout V).
#[derive(Clone, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Fair {
    /// The fair that the bids, the stalls and the contests below are of.
    pub no: u64,
    pub bids: [Bid; LOTS],
    pub sold: [bool; LOTS],
    /// The lots this village has bid on, a bit each.
    pub tried: u8,
    traded: [i32; 4],
    /// How many birds the village's shooter brought down (none: nobody has shot yet).
    pub shot: Option<u8>,
    /// The wrestling and the joust.
    pub bouts: [Bouts; 2],
    pub treasures: u8,
    /// Over all fairs: lots bought, contests won, and how often the best shot of the fair was the village's.
    pub bought: u32,
    pub prizes: u32,
    pub kings: u32,
    /// What a lord bought at the fair of another village's calendar: that lot and those before it are settled.
    guest: u64,
}

impl Fair {
    pub(crate) fn valid(&self, tick: u64) -> bool {
        self.no <= tick / (SEASON_DAYS * DAY) + 1 && self.tried < 1 << LOTS && self.treasures < 8 && self.guest < u64::MAX / 2
            && self.bids.iter().all(|b| (0..=100_000).contains(&b.price) && b.at <= tick && (b.who == NOBODY || b.price > 0) && b.who >= -MERCHANTS)
            && (0..LOTS).all(|i| !self.sold[i] && self.bids[i].who == NOBODY || on_the_block_by(self.no, i, tick))
            && self.traded.iter().all(|n| (0..=1_000_000).contains(n)) && self.shot.is_none_or(|n| n <= ARROWS)
            && self.bouts.iter().all(|b| b.ours <= BOUTS && b.theirs <= BOUTS && b.last.0 < 3 && b.last.1 < 3)
    }
    pub(crate) fn mix(&self, mix: &mut dyn FnMut(u64)) {
        if *self == Self::default() { return; }
        mix(0x4661_6972 ^ self.no); mix(self.tried as u64 | (self.treasures as u64) << 8 | (self.shot.map_or(255, u64::from)) << 16 | (self.bought as u64) << 32); mix(self.prizes as u64 | (self.kings as u64) << 32); mix(self.guest);
        for (b, &sold) in self.bids.iter().zip(&self.sold) { mix(b.who as u32 as u64 | (b.price as u64) << 32); mix(b.at << 1 | sold as u64); }
        for n in self.traded { mix(n as u64); }
        for b in self.bouts { mix(b.fought as u64 | (b.ours as u64) << 8 | (b.theirs as u64) << 16 | (b.last.0 as u64) << 24 | (b.last.1 as u64) << 32); }
    }
    pub fn has(&self, treasure: u8) -> bool { self.treasures & treasure != 0 }
}

/// The treasure that a lot is, 0 for one that is not kept.
pub fn treasure_of(kind: u8) -> u8 { match kind { L_RELIC => T_RELIC, L_TAPESTRY => T_TAPESTRY, L_LION => T_LION, _ => 0 } }

fn roll(seed: u64, no: u64, k: i32) -> u64 { (terrain::h01(seed ^ 0xFA_1254 ^ no.wrapping_mul(0x9E37_79B9), k.wrapping_mul(7919), k) * 1_000_000.0) as u64 }

/// The fair of a season (its number is that of the season, from 0; the first has none).
pub fn fair_days(seed: u64, no: u64) -> FairDays {
    // (one after the other round all five, in an order of this land)
    let (first, step) = (roll(seed, 0, 1), 1 + roll(seed, 0, 2) % 4);
    let from = (no * SEASON_DAYS + OPENS) * DAY;
    FairDays { no, town: ((first + no % 5 * step) % N_TOWNS as u64) as u8, from, until: from + FAIR_DAYS * DAY }
}

/// What the four lots of a fair are, no two the same.
pub fn fair_lots(seed: u64, no: u64) -> [u8; LOTS] {
    let mut all: [u8; N_LOTS] = std::array::from_fn(|k| k as u8);
    for k in 0..LOTS { let j = k + roll(seed, no, 10 + k as i32) as usize % (N_LOTS - k); all.swap(k, j); }
    std::array::from_fn(|k| all[k])
}

/// What a lot is worth at this fair.
pub fn lot_worth(seed: u64, no: u64, i: usize) -> i32 { WORTH[fair_lots(seed, no)[i.min(LOTS - 1)] as usize] * (85 + roll(seed, no, 20 + i as i32) as i32 % 31) / 100 }

/// Whether a lot's turn has come at this moment, or nearly: the clocks of two games are never quite the same.
fn on_the_block_by(no: u64, i: usize, tick: u64) -> bool { tick + 2 * HAMMER >= (no * SEASON_DAYS + OPENS) * DAY + i as u64 * LOT_TIME }

fn fives(n: i32) -> i32 { (n + 4) / 5 * 5 }
/// The least that has to be bid after a bid of `price` (0: nobody has bid).
pub fn next_bid(worth: i32, price: i32) -> i32 { if price == 0 { fives(worth * 2 / 5) } else { price + fives(price / 12).max(5) } }

/// The fields where fairs are held, one for each town, in the order of the names.
pub fn fairgrounds(seed: u64) -> Rc<[(f32, f32); N_TOWNS]> {
    thread_local! { static KNOWN: std::cell::RefCell<Vec<(u64, Rc<[(f32, f32); N_TOWNS]>)>> = const { std::cell::RefCell::new(Vec::new()) }; }
    KNOWN.with(|c| {
        if let Some((_, v)) = c.borrow().iter().find(|(s, _)| *s == seed) { return v.clone(); }
        let v = Rc::new(survey(seed));
        let mut b = c.borrow_mut(); if b.len() > 3 { b.remove(0); } b.push((seed, v.clone()));
        v
    })
}

/// Level, dry and open ground that is out of everybody's way, and far from the other fields.
fn survey(seed: u64) -> [(f32, f32); N_TOWNS] {
    let s = terrain::sites(seed);
    let (wild, shafts, ores, tunnels) = (terrain::neutrals(seed), terrain::mineshafts(seed), terrain::deposits(seed), terrain::tunnels(seed));
    let den = crate::thieves_den(seed).at;
    let height = |x: f32, y: f32| terrain::base_height_s(seed, &s, x, y);
    let mut found: Vec<(f32, f32, f32)> = vec![];
    // (the last round takes what there is)
    for (steep, clear) in [(2.6f32, 190.0f32), (5.0, 180.0), (9.0, 165.0), (60.0, 90.0)] {
        for j in -20..=20 { for i in -20..=20 {
            let (x, y) = ((i as f32 * 40.0 + (roll(seed, 1, i * 64 + j) % 17) as f32 - 8.0).round(), (j as f32 * 40.0 + (roll(seed, 2, i * 64 + j) % 17) as f32 - 8.0).round());
            let near = |px: f32, py: f32, r: f32| hypot(px - x, py - y) < r;
            if s.iter().any(|v| near(v.0, v.1, clear)) || wild.iter().chain(&shafts).any(|p| near(p.1, p.2, FIELD + 34.0)) || near(den.0, den.1, 170.0) || found.iter().any(|f| near(f.1, f.2, 12.0)) { continue; }
            if tunnels.iter().any(|t| near(t[0], t[1], FIELD + 12.0) || near(t[2], t[3], FIELD + 12.0)) { continue; }
            let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
            let level = (0..33).all(|k| {
                let (a, r) = ((k % 16) as f32 * TAU / 16.0, if k == 32 { 0.0 } else if k < 16 { FIELD } else { FIELD * 0.55 });
                let h = height(x + cos(a) * r, y + sin(a) * r); low = low.min(h); high = high.max(h);
                low > 1.6 && high - low < steep
            });
            if !level || (0..12).any(|k| { let a = k as f32 * TAU / 12.0; terrain::river_surface_at(seed, &s, x + cos(a) * FIELD * 0.8, y + sin(a) * FIELD * 0.8) > 0.0 }) { continue; }
            let ore = ores.iter().filter(|d| near(d.x, d.y, FIELD)).count() as f32;
            found.push(((high - low) * 26.0 + ore * 30.0 + 260.0 * terrain::forest_near(seed, x, y, FIELD), x, y));
        } }
        if found.len() >= 40 { break; }
    }
    // the first one lies best, and each after it well and far from those before it
    let mut out: Vec<(f32, f32)> = vec![];
    while out.len() < N_TOWNS {
        let far = |f: &(f32, f32, f32)| out.iter().map(|o| hypot(o.0 - f.1, o.1 - f.2)).fold(520.0f32, f32::min);
        let next = found.iter().max_by(|a, b| (far(a) - a.0).total_cmp(&(far(b) - b.0))).map(|f| (f.1, f.2));
        out.push(next.unwrap_or((150.0 + 110.0 * out.len() as f32, 150.0)));
    }
    std::array::from_fn(|k| out[k])
}

impl World {
    pub fn fair(&self) -> &Fair { &self.fair }
    /// The fair that lasts, or the next one.
    pub fn fair_next(&self) -> FairDays {
        let no = (self.tick / (SEASON_DAYS * DAY)).max(1);
        let this = fair_days(self.seed, no);
        if self.tick < this.until { this } else { fair_days(self.seed, no + 1) }
    }
    /// The fair that is being held now.
    pub fn fair_now(&self) -> Option<FairDays> { Some(self.fair_next()).filter(|f| self.tick >= f.from) }
    /// Whether nobody sends an army now.
    pub fn fair_peace(&self) -> bool { self.tick >= SEASON_DAYS * DAY && self.fair_now().is_some() }
    /// Where a town holds its fair.
    pub fn fairground(&self, town: u8) -> (f32, f32) { fairgrounds(self.seed)[(town as usize).min(N_TOWNS - 1)] }
    /// The territory that a town's fair stands in.
    pub fn fair_shire(&self, town: u8) -> Option<usize> { let (x, y) = self.fairground(town); shires::shires(self.seed).at(x, y) }

    pub(crate) fn fair_happy(&self) -> i32 {
        let f = &self.fair;
        f.has(T_RELIC) as i32 + 2 * f.has(T_TAPESTRY) as i32 + 3 * f.has(T_LION) as i32 + 2 * self.fair_peace() as i32
    }
    /// What the treasures of the fairs, and a fair that lasts, do to happiness.
    pub fn fair_mood(&self) -> i32 { self.fair_happy() }
    pub(crate) fn fair_renown(&self) -> u32 {
        let f = &self.fair;
        10 * f.has(T_RELIC) as u32 + 15 * f.has(T_TAPESTRY) as u32 + 30 * f.has(T_LION) as u32 + 3 * f.prizes.min(10) + 5 * f.kings.min(4)
    }

    /// What is on the block now, unless the hammer has fallen.
    pub fn lot_now(&self) -> Option<Lot> {
        let f = self.fair_now().filter(|f| f.no == self.fair.no)?;
        let i = ((self.tick - f.from) / LOT_TIME) as usize;
        (i < LOTS && !self.fair.sold[i]).then(|| Lot { i, kind: fair_lots(self.seed, f.no)[i], until: f.from + (i as u64 + 1) * LOT_TIME })
    }
    /// When the hammer falls if nobody bids any more.
    pub fn hammer_falls(&self) -> Option<u64> {
        let lot = self.lot_now()?; let b = self.fair.bids[lot.i];
        if b.who == NOBODY { return Some(lot.until); }
        // (a village's bid is soon knocked down; merchants among themselves take their time)
        let calm = lot.until - LOT_TIME + UNHURRIED;
        Some(if b.who == ME { b.at + HAMMER } else { calm.max(b.at + HAMMER) }.min(lot.until - 1))
    }
    /// Whether the last bid on what is on the block is this village's.
    pub fn leads_a_lot(&self) -> bool { self.lot_now().is_some_and(|l| self.fair.bids[l.i].who == ME) }
    /// The least that this village has to bid now.
    pub fn bid_least(&self) -> i32 { self.lot_now().map_or(0, |l| next_bid(lot_worth(self.seed, self.fair.no, l.i), self.fair.bids[l.i].price)) }
    /// Whether the village can bid `price`: 0 yes, -2 there is no fair, -3 nothing is on the block, -4 its own bid is the highest, -6 not enough gold, -7 it has that treasure already, -8 too little.
    pub fn bid_refusal(&self, price: i32) -> i32 {
        if self.fair_now().is_none() { return -2; }
        let Some(lot) = self.lot_now() else { return -3 };
        if self.fair.bids[lot.i].who == ME { return -4; }
        if self.fair.has(treasure_of(lot.kind)) { return -7; }
        if price < self.bid_least() || price > 100_000 { return -8; }
        if self.stock[GD as usize] < price { return -6; }
        0
    }
    fn bid(&mut self, i: i32, price: i32) -> i32 {
        let no = self.bid_refusal(price); if no != 0 { return no; }
        let Some(lot) = self.lot_now().filter(|l| l.i as i32 == i) else { return -3 };
        self.fair_pay(price);
        self.fair.bids[lot.i] = Bid { who: ME, price, at: self.tick };
        self.fair.tried |= 1 << lot.i; 0
    }
    fn fair_pay(&mut self, gold: i32) { self.stock[GD as usize] -= gold; let c = self.ledger.extra(ledger::EX_MERCHANTS); self.ledger.note(c, GD as usize, -gold); }
    /// Somebody else goes higher: what the village had bid comes back.
    fn outbid(&mut self, i: usize, who: i32, price: i32) {
        let was = self.fair.bids[i];
        // (it was the village's own gold: a full store does not keep it out)
        if was.who == ME { self.stock[GD as usize] += was.price; let c = self.ledger.extra(ledger::EX_MERCHANTS); self.ledger.note(c, GD as usize, was.price); }
        self.fair.bids[i] = Bid { who, price, at: self.tick };
        if was.who == ME { self.push_event(EV_FAIR, FA_OUTBID, i as i32); }
    }
    /// What a merchant would pay at most for a lot, and which merchant it is: two come for each.
    fn limit(&self, i: usize, k: i32) -> (i32, i32) {
        let r = |n: i32| roll(self.seed, self.fair.no, 100 + i as i32 * 16 + n);
        let first = r(0) as i32 % MERCHANTS; let who = if k == 0 { first } else { (first + 1 + r(1) as i32 % (MERCHANTS - 1)) % MERCHANTS };
        (-1 - who, lot_worth(self.seed, self.fair.no, i) * (62 + r(2 + k) as i32 % 74) / 100)
    }
    fn knock_down(&mut self, i: usize) {
        self.fair.sold[i] = true;
        let b = self.fair.bids[i];
        if b.who == ME { self.fair.bought = self.fair.bought.saturating_add(1); self.take_lot(fair_lots(self.seed, self.fair.no)[i], self.fair.no); self.push_event(EV_FAIR, FA_WON, i as i32); }
        else if self.fair.tried & 1 << i != 0 { self.push_event(EV_FAIR, FA_LOST, i as i32); }
    }
    /// The village gets what it bought at fair `no`.
    fn take_lot(&mut self, kind: u8, no: u64) {
        self.fair.treasures |= treasure_of(kind);
        match kind {
            L_HORSES => self.army[3] = self.army[3].saturating_add(HORSES).min(ARMY_MAX),
            L_ENGINE => self.army[4] = self.army[4].saturating_add(1).min(ARMY_MAX),
            L_MASON => self.mason_stays(MASON_DAYS),
            L_SPICES => self.cheer(8, SPICE_DAYS),
            L_RELIC => self.devotion = (self.devotion + 40).min(100),
            L_MAP => { let (x, y) = self.fairground(fair_days(self.seed, no).town); self.reveal(x, y, MAPPED); }
            L_TOOLS => { let cap = self.storage_cap(); for r in [TL, IR] { self.gain(ledger::EX_MERCHANTS, r, TOOLS, cap); } }
            _ => {}
        }
    }

    /// Another village bids at this fair too, as its game says (`fair_no`: at which): `sold` when the hammer has fallen there; `first` if it goes before this one when both bid the same.
    /// Whether that changed anything here.
    pub fn fair_heard(&mut self, fair_no: u64, i: usize, tag: i32, price: i32, sold: bool, first: bool) -> bool {
        // (nobody gets a lot for less than what it opens at, whatever another game says)
        if fair_no != self.fair.no || i >= LOTS || self.fair.sold[i] || tag <= 0 || tag == ME || !(next_bid(lot_worth(self.seed, fair_no, i), 0)..=100_000).contains(&price) { return false; }
        let bid = self.fair.bids[i];
        // (nor before its turn, nor over a higher bid of this village)
        if !on_the_block_by(self.fair.no, i, self.tick) || price < bid.price || price == bid.price && !(sold || first && bid.who == ME) { return false; }
        if sold { self.outbid(i, tag, price); self.knock_down(i); return true; }
        if self.lot_now().is_none_or(|l| l.i != i) { return false; }
        self.outbid(i, tag, price); true
    }
    /// What this village (a computer lord's) would pay at most for lot `i` of another village's fair.
    pub fn fair_purse(&self, fair_no: u64, i: usize) -> i32 {
        let kind = fair_lots(self.seed, fair_no)[i.min(LOTS - 1)];
        if self.fair.has(treasure_of(kind)) || self.battle.is_some() { return 0; }
        let keen = 45 + (terrain::h01(self.seed ^ 0xB1D ^ fair_no.wrapping_mul(31) ^ (i as u64) << 40, self.ox, self.oy) * 95.0) as i32;
        (lot_worth(self.seed, fair_no, i) * keen / 100).min(self.stock[GD as usize] * 2 / 5)
    }
    /// It bought that lot: it pays and has it, unless its gold has gone elsewhere meanwhile. Nothing happens the second time it is told so.
    pub fn fair_guest_buys(&mut self, fair_no: u64, i: usize, price: i32) -> bool {
        if i >= LOTS { return false; }
        let lot = fair_no * LOTS as u64 + i as u64 + 1;
        if self.fair.guest >= lot { return false; }
        self.fair.guest = lot;
        let kind = fair_lots(self.seed, fair_no)[i];
        if price <= 0 || price > self.stock[GD as usize] || self.fair.has(treasure_of(kind)) { return false; }
        self.fair_pay(price); self.take_lot(kind, fair_no); true
    }

    /// The four stalls: two that want something and two that sell. Nothing outside the days of the fair.
    pub fn stalls(&self) -> Vec<Stall> {
        let Some(f) = self.fair_now() else { return vec![] };
        let town = f.town as usize;
        TRADE[town].iter().map(|g| (g, true)).chain(WARES[town].iter().map(|g| (g, false))).enumerate().map(|(k, (&(res, pct), wants))| {
            // (as much gold's worth of everything, a little up or down, and more for a bigger village)
            let x100 = PRICE[res as usize] * pct * (92 + roll(self.seed, f.no, 60 + k as i32) as i32 % 17) / 100;
            let all = (17_000 + roll(self.seed, f.no, 70 + k as i32) as i32 % 9000) / (PRICE[res as usize] * 100) * (self.population as i32 + 40).min(220) / 1000 * 10;
            let done = if self.fair.no == f.no { self.fair.traded[k] } else { 0 };
            Stall { res, left: (all.max(10) - done).max(0), x100, wants }
        }).collect()
    }
    /// Trades at most `n` at stall `k`: how much it was, or -2 there is no fair, -3 the stall is done, -6 no gold for one, -7 no room or none in store.
    fn trade_at(&mut self, k: i32, n: i32) -> i32 {
        let Some(s) = usize::try_from(k).ok().and_then(|k| self.stalls().get(k).copied()) else { return if self.fair_now().is_some() { -1 } else { -2 } };
        if n < 1 { return -1; }
        if s.left == 0 { return -3; }
        let (cap, gold, has) = (self.storage_cap(), self.stock[GD as usize], self.stock[s.res as usize]);
        let room = if s.wants { has } else { cap - has }; if room <= 0 { return -7; }
        let mut n = n.min(s.left).min(room);
        if s.wants {
            // (no more than the gold there is room for)
            n = n.min(((cap - gold).max(0) as i64 * 100 / s.x100 as i64) as i32); if n <= 0 { return -7; }
            self.stock[s.res as usize] -= n; let c = self.ledger.extra(ledger::EX_MERCHANTS); self.ledger.note(c, s.res as usize, -n);
            self.gain(ledger::EX_MERCHANTS, GD, (n * s.x100 / 100).max(1), cap);
        } else {
            n = n.min((gold as i64 * 100 / s.x100 as i64) as i32); if n <= 0 { return -6; }
            self.fair_pay(((n * s.x100 + 99) / 100).min(gold)); self.gain(ledger::EX_MERCHANTS, s.res, n, cap);
        }
        self.fair.traded[k as usize] += n; n
    }

    /// How many birds the best of the other shooters brings down at this fair.
    pub fn best_shot(&self) -> u8 { 2 + (roll(self.seed, self.fair_next().no, 80) % 3) as u8 }
    /// The village's shooter has brought down so many birds; below 0 an archer shoots for the lord, and how he does is his affair. How many birds it were, or -2 there is no fair, -3 the village has
    /// had its turn.
    fn shoot(&mut self, birds: i32) -> i32 {
        if self.fair_now().is_none() { return -2; }
        if self.fair.shot.is_some() { return -3; }
        let birds = if birds < 0 {
            let steady = if self.army[1] >= 10 { 58 } else if self.army[1] > 0 { 46 } else { 32 };
            (0..ARROWS as i32).filter(|k| roll(self.seed ^ (self.ox as u64) << 20 ^ self.oy as u64, self.fair.no, 85 + k) % 100 < steady).count() as u8
        } else { (birds as u8).min(ARROWS) };
        self.fair.shot = Some(birds);
        let best = self.best_shot();
        if birds > best { self.fair.kings = self.fair.kings.saturating_add(1); self.win_prize(C_SHOOT, PRIZES[C_SHOOT]); self.cheer(3, 4); }
        else if birds == best { self.win_prize(C_SHOOT, PRIZES[C_SHOOT] / 2); }
        birds as i32
    }
    fn win_prize(&mut self, _contest: usize, gold: i32) {
        self.fair.prizes = self.fair.prizes.saturating_add(1);
        let cap = self.storage_cap(); self.gain(ledger::EX_MERCHANTS, GD, gold, cap);
    }
    /// The move that the opponent of this contest (`C_WRESTLE` or `C_JOUST`) likes best. Each move beats the one after it, and the last beats the first.
    pub fn favourite(&self, contest: usize) -> u8 { (roll(self.seed, self.fair_next().no, 90 + contest as i32) % 3) as u8 }
    /// Whether the village can fight this contest on: 0 yes, -2 there is no fair, -3 it is over, -5 no knight is at home, -6 it cannot pay to enter.
    pub fn bout_refusal(&self, contest: usize) -> i32 {
        if self.fair_now().is_none() { return -2; }
        let Some(b) = contest.checked_sub(1).and_then(|k| self.fair.bouts.get(k)) else { return -1 };
        if b.over() { return -3; }
        if contest == C_JOUST && self.army[3] == 0 { return -5; }
        if b.fought == 0 && self.stock[GD as usize] < FEES[contest] { return -6; }
        0
    }
    /// One bout: 1 won, 0 drawn, 2 lost, or why not.
    fn fight(&mut self, contest: i32, own: i32) -> i32 {
        let Ok(contest) = usize::try_from(contest) else { return -1 };
        let no = self.bout_refusal(contest); if no != 0 { return no; }
        if !(0..3).contains(&own) { return -1; }
        let own = own as u8; let k = contest - 1; let mut b = self.fair.bouts[k];
        if b.fought == 0 { self.fair_pay(FEES[contest]); }
        let r = |n: i32| roll(self.seed ^ (self.ox as u64) << 20 ^ self.oy as u64, self.fair.no, 200 + contest as i32 * 64 + b.fought as i32 * 4 + n);
        let likes = self.favourite(contest);
        let theirs = if r(0) % 100 < 62 { likes } else { (likes + 1 + (r(1) % 2) as u8) % 3 };
        b.fought = b.fought.saturating_add(1); b.last = (own, theirs);
        let how = if own == theirs { 0 } else if (own + 1) % 3 == theirs { b.ours += 1; 1 } else { b.theirs += 1; 2 };
        self.fair.bouts[k] = b;
        if b.ours >= BOUTS { self.win_prize(contest, PRIZES[contest]); self.cheer(2, 3); }
        how
    }

    /// An order of the lord at the fair: 1 bid `b` on lot `a`, 2 trade `b` at stall `a`, 3 shoot the popinjay (`a` birds down; below 0 an archer shoots), 4 a bout of contest `a` with move `b`.
    /// 0 or more: done (how much was traded, how many birds, how the bout went); what is below 0 says why not.
    pub fn fair_act(&mut self, action: u8, a: i32, b: i32) -> i32 {
        if self.fair_now().is_some_and(|f| f.no != self.fair.no) { self.fair_begins(); }
        match action {
            1 => self.bid(a, b),
            2 => self.trade_at(a, b),
            3 => self.shoot(a),
            4 => self.fight(a, b),
            _ => -1,
        }
    }

    /// A new fair: nothing has been bid, traded or shot there yet.
    fn fair_begins(&mut self) {
        let no = self.fair_next().no; let f = &self.fair;
        self.fair = Fair { no, treasures: f.treasures, bought: f.bought, prizes: f.prizes, kings: f.kings, guest: f.guest, ..Fair::default() };
    }

    /// Every tick: the calendar, and the bidding.
    pub(crate) fn fair_step(&mut self) {
        if self.tick < SEASON_DAYS * DAY { return; }
        if self.tick % DAY == 0 {
            let (day, days) = (self.tick / DAY, fair_days(self.seed, self.tick / (SEASON_DAYS * DAY)));
            let (from, until) = (days.from / DAY, days.until / DAY);
            if day + 1 == from { self.push_event(EV_FAIR, FA_SOON, days.town as i32); }
            if day == from { self.fair_begins(); self.push_event(EV_FAIR, FA_OPEN, days.town as i32); }
            if day == until { self.push_event(EV_FAIR, FA_OVER, days.town as i32); }
            if day > from && day <= until && self.fair_shire(days.town).is_some_and(|j| self.holds_shire(j)) {
                let cap = self.storage_cap(); self.gain(ledger::EX_TOLL, GD, FAIR_TOLL, cap); self.push_event(EV_FAIR, FA_TOLL, FAIR_TOLL);
            }
        }
        let Some(lot) = self.lot_now() else { return };
        let (i, start) = (lot.i, lot.until - LOT_TIME);
        let b = self.fair.bids[i]; let worth = lot_worth(self.seed, self.fair.no, i);
        // a merchant answers the village, or another one like it, after a moment; and one of them opens
        if b.who >= NOBODY {
            let next = next_bid(worth, b.price); let r = roll(self.seed, self.fair.no, 300 + i as i32 * 1024 + b.price);
            let due = if b.who == NOBODY { start + 6 + r % 14 } else { b.at + 4 + r % 10 };
            if self.tick >= due.min(lot.until - 2) {
                let willing: Vec<i32> = (0..2).map(|k| self.limit(i, k)).filter(|l| l.1 >= next).map(|l| l.0).collect();
                if !willing.is_empty() { self.outbid(i, willing[(r / 16) as usize % willing.len()], next); }
            }
        }
        if self.hammer_falls().is_some_and(|t| self.tick >= t) { self.knock_down(i); }
    }

    /// For pictures and tests: lets time stand at an hour of the next fair, with nothing done there yet.
    #[doc(hidden)]
    pub fn fair_set(&mut self, into: u64) { let f = self.fair_next(); self.tick = f.from + into.min(FAIR_DAYS * DAY - 1); self.fair_begins(); }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn village() -> World { let mut w = World::new(1337, 0, 0); w.cheat(3, 0, 0); w.population = 60; w.stock = [400; N_RES]; w.stock[GD as usize] = 1000; w }
    /// A village at the opening of its next fair.
    fn at_fair() -> World { let mut w = village(); w.fair_set(0); w.take_events(); w }
    fn told(w: &mut World) -> Vec<(i32, i32)> { w.take_events().chunks(4).filter(|e| e[0] == EV_FAIR).map(|e| (e[1], e[2])).collect() }
    fn same(w: &World) { let again = world_restore(&w.snapshot()).expect("a snapshot"); assert_eq!((again.fair(), again.state_hash()), (w.fair(), w.state_hash())); }
    fn pass(w: &mut World, ticks: u64) { for _ in 0..ticks { w.tick += 1; w.fair_step(); } }

    #[test]
    fn a_fair_comes_every_season_but_the_first_and_goes_round_all_five_towns() {
        for seed in [1337u64, 7, 42, 99] {
            let towns: Vec<u8> = (1..6).map(|no| fair_days(seed, no).town).collect();
            let mut all = towns.clone(); all.sort(); assert_eq!(all, [0, 1, 2, 3, 4], "{seed}: {towns:?}");
            let mut lots = fair_lots(seed, 3).to_vec(); lots.sort(); lots.dedup(); assert_eq!(lots.len(), LOTS);
        }
        let mut w = village(); assert!(!w.fair_peace() && w.fair_now().is_none());
        let mut said = vec![]; let mut days = 0;
        for _ in 0..4 * SEASON_DAYS { pass(&mut w, DAY); days += w.fair_peace() as u64; said.extend(told(&mut w)); }
        assert_eq!(days, 3 * FAIR_DAYS);
        let count = |what: i32| said.iter().filter(|s| s.0 == what).count(); assert_eq!([count(FA_SOON), count(FA_OPEN), count(FA_OVER)], [3, 3, 3], "{said:?}");
        assert!(said.iter().find(|s| s.0 == FA_OPEN).unwrap().1 == fair_days(1337, 1).town as i32);
    }

    #[test]
    fn every_land_has_five_level_and_dry_fields_far_from_the_villages_and_from_each_other() {
        for seed in [1337u64, 11, 42, 7, 99, 2024, 5, 123456] {
            let (fields, s) = (fairgrounds(seed), terrain::sites(seed));
            for (k, f) in fields.iter().enumerate() {
                let heights: Vec<f32> = (0..24).map(|i| { let a = i as f32 * TAU / 24.0; terrain::base_height_s(seed, &s, f.0 + cos(a) * FIELD * 0.8, f.1 + sin(a) * FIELD * 0.8) }).collect();
                let (low, high) = heights.iter().fold((f32::MAX, f32::MIN), |(l, h), &v| (l.min(v), h.max(v)));
                assert!(low > 1.0 && high - low < 6.0, "{seed} field {k} at {f:?}: {low} to {high}");
                assert!(s.iter().all(|v| hypot(v.0 - f.0, v.1 - f.1) > 160.0), "{seed} {k}");
                assert!(fields[..k].iter().all(|o| hypot(o.0 - f.0, o.1 - f.1) > 200.0), "{seed} {k} {fields:?}");
            }
        }
    }

    #[test]
    fn merchants_bid_against_the_village_until_it_is_too_dear_for_them() {
        let mut w = at_fair(); let gold = w.stock[GD as usize];
        let mut spent = 0;
        for i in 0..LOTS {
            let mut turns = 0;
            while w.lot_now().is_some_and(|l| l.i == i) {
                pass(&mut w, 1);
                let price = w.bid_least();
                if w.lot_now().is_some() && w.fair.bids[i].who != ME { w.stock[GD as usize] = 1000; assert_eq!(w.fair_act(1, i as i32, price), 0); assert_eq!((w.stock[GD as usize], w.bid_refusal(price + 50)), (1000 - price, -4)); turns += 1; same(&w); }
            }
            let b = w.fair.bids[i]; assert_eq!((b.who, w.fair.sold[i]), (ME, true)); assert!(turns > 1, "lot {i} was too easy");
            let worth = lot_worth(1337, w.fair.no, i); assert!(b.price > worth / 2 && b.price < worth * 3 / 2, "{b:?} for what is worth {worth}"); spent += b.price;
            while w.lot_now().is_none() && w.fair_peace() { pass(&mut w, 1); }
        }
        assert_eq!(w.fair.bought, 4); assert!(spent > 200 && gold > 0); assert_eq!(told(&mut w).iter().filter(|e| e.0 == FA_WON).count(), 4);
    }

    #[test]
    fn whoever_is_outbid_gets_his_gold_back_and_a_lot_nobody_defends_goes_to_a_merchant() {
        let mut w = at_fair(); pass(&mut w, 1);
        let price = w.bid_least(); assert_eq!(w.bid_refusal(price - 1), -8); w.stock[GD as usize] = price - 1; assert_eq!(w.fair_act(1, 0, price), -6); w.stock[GD as usize] = 1000;
        assert_eq!((w.fair_act(1, 2, price), w.fair_act(1, 0, price)), (-3, 0)); told(&mut w);
        // another village goes higher, and then says it is sold
        let no = w.fair.no; assert!(!w.fair_heard(no + 1, 0, 77, 500, false, true) && !w.fair_heard(no, 0, 77, price, false, false) && !w.fair_heard(no, 1, 77, 500, false, true) && !w.fair_heard(no, 1, 77, 5, true, true));
        assert!(w.clone().fair_heard(no, 0, 77, price, false, true), "the same, but they go first"); assert!(w.fair_heard(no, 0, 77, price + 20, false, false)); assert_eq!((w.stock[GD as usize], w.fair.bids[0].who), (1000, 77)); assert_eq!(told(&mut w), [(FA_OUTBID, 0)]);
        assert!(w.fair_heard(no, 0, 77, price + 20, true, false)); assert_eq!((w.fair.sold[0], w.lot_now(), told(&mut w)), (true, None, vec![(FA_LOST, 0)])); assert!(!w.fair_heard(no, 0, 88, 900, false, true)); same(&w);
        // the village bids on the second and is beaten by somebody who was quicker: its gold comes back too
        while w.lot_now().is_none() { pass(&mut w, 1); }
        let price = w.bid_least(); w.stock[GD as usize] = 1000; assert_eq!(w.fair_act(1, 1, price), 0);
        // (nobody is sold it for less than the village bids, and nothing before its turn)
        assert!(!w.fair_heard(no, 1, 88, price - 5, true, true) && !w.fair_heard(no, 3, 88, 5000, true, true));
        assert!(w.fair_heard(no, 1, 88, price, true, false)); assert_eq!((w.stock[GD as usize], w.fair.bids[1].who), (1000, 88));
        // nobody bids on the third: a merchant has it when its time is up
        while !w.fair.sold[2] { pass(&mut w, 1); } assert!((-MERCHANTS..0).contains(&w.fair.bids[2].who)); assert_eq!(w.fair.bought, 0);
    }

    #[test]
    fn every_lot_gives_what_it_says() {
        for kind in 0..N_LOTS as u8 {
            let mut w = village(); w.fair_set(0); w.stock[TL as usize] = 0; w.stock[IR as usize] = 0; w.devotion = 0; let (army, mood, seen) = (w.army, w.happiness(), w.explored_flat().iter().filter(|&&v| v > 0).count());
            w.take_lot(kind, w.fair.no);
            match kind {
                L_HORSES => assert_eq!(w.army[3], army[3] + 2), L_ENGINE => assert_eq!(w.army[4], army[4] + 1), L_MASON => assert!(w.mason_here()), L_TOOLS => assert_eq!((w.stock[TL as usize], w.stock[IR as usize]), (25, 25)),
                L_MAP => assert!(w.explored_flat().iter().filter(|&&v| v > 0).count() > seen + 200),
                _ => assert!(w.happiness() > mood, "{kind}"),
            }
            assert_eq!(w.fair.treasures, treasure_of(kind)); same(&w);
        }
        let mut w = at_fair(); w.fair.treasures = 7; let mut kept = 0;
        for i in 0..LOTS { while w.lot_now().is_none_or(|l| l.i != i) && w.fair_peace() { pass(&mut w, 1); } if treasure_of(w.lot_now().unwrap().kind) != 0 { kept += 1; assert_eq!(w.fair_act(1, i as i32, 900), -7, "one of each is enough"); } }
        assert_eq!(kept, fair_lots(1337, w.fair.no).iter().filter(|&&k| treasure_of(k) != 0).count());
    }

    #[test]
    fn a_lord_pays_once_for_what_he_bought_at_the_fair_of_another() {
        let mut lord = village(); let no = 3; let kinds = fair_lots(1337, no);
        assert!((1..=400).contains(&lord.fair_purse(no, 0)));
        assert!(lord.fair_guest_buys(no, 0, 120)); let after = lord.clone().state_hash(); assert!(!lord.fair_guest_buys(no, 0, 120)); assert_eq!((lord.state_hash(), lord.stock[GD as usize]), (after, 880)); same(&lord);
        assert!(!lord.fair_guest_buys(no, 1, 5000), "more than he has"); assert_eq!(lord.stock[GD as usize], 880); assert!(lord.fair_guest_buys(no, 2, 880)); assert_eq!(lord.fair.treasures, treasure_of(kinds[0]) | treasure_of(kinds[2])); assert_eq!(lord.fair_purse(no, 3), 0, "his chest is empty");
    }

    #[test]
    fn the_stalls_pay_well_and_ask_little_but_not_without_end() {
        let mut w = village(); assert!(w.stalls().is_empty()); assert_eq!(w.fair_act(2, 0, 5), -2); w.fair_set(0); let stalls = w.stalls(); assert_eq!(stalls.len(), 4);
        for (k, s) in stalls.iter().enumerate() {
            let worth = PRICE[s.res as usize] * 100; assert!(if s.wants { s.x100 > worth * 14 / 10 } else { s.x100 < worth * 8 / 10 }, "{s:?}"); assert!(s.left >= 10);
            w.stock[GD as usize] = 200; w.stock[s.res as usize] = 100; assert_eq!(w.fair_act(2, k as i32, 10), 10);
            let gold = 10 * s.x100 / 100; assert!(if s.wants { w.stock[GD as usize] == 200 + gold } else { (200 - gold - 1..=200 - gold).contains(&w.stock[GD as usize]) }); assert_eq!(w.stock[s.res as usize], if s.wants { 90 } else { 110 });
            for _ in 0..400 { w.stock[GD as usize] = 200; w.stock[s.res as usize] = 100; if w.fair_act(2, k as i32, 50) < 0 { break; } } assert_eq!((w.fair_act(2, k as i32, 1), w.stalls()[k].left), (-3, 0));
        }
        assert_eq!((w.fair_act(2, 9, 1), w.fair_act(2, 0, 0)), (-1, -1)); same(&w);
        // the same goods are wanted at the next fair of that town, and there is some of everything again
        pass(&mut w, 5 * SEASON_DAYS * DAY); assert!(w.stalls().iter().zip(&stalls).all(|(a, b)| a.res == b.res && a.left > 0));
    }

    #[test]
    fn a_good_shot_wins_the_popinjay_once() {
        let mut w = at_fair(); let best = w.best_shot() as i32; assert!((2..5).contains(&best)); w.stock[GD as usize] = 100; let gold = 100;
        assert_eq!((w.fair_act(3, 5, 0), w.fair_act(3, 5, 0)), (5, -3)); assert_eq!((w.stock[GD as usize], w.fair.kings, w.fair.prizes), (gold + PRIZES[0], 1, 1)); same(&w);
        let mut w = at_fair(); w.stock[GD as usize] = 100; assert_eq!(w.fair_act(3, best, 0), best); assert_eq!((w.stock[GD as usize], w.fair.kings), (gold + PRIZES[0] / 2, 0));
        // an archer in the lord's place does what he can
        let mut birds = 0; for turn in 0..40 { let mut w = at_fair(); w.army[1] = 12; w.tick += turn * SEASON_DAYS * DAY; let n = w.fair_act(3, -1, 0); assert!((0..=5).contains(&n)); birds += n; } assert!((90..150).contains(&birds), "{birds} of 200");
    }

    #[test]
    fn bouts_go_to_whoever_knows_what_the_other_likes() {
        let (mut wise, mut dull) = (0, 0);
        for turn in 0..60u64 { for contest in [C_WRESTLE, C_JOUST] { for clever in [true, false] {
            let mut w = at_fair(); w.army[3] = 1; w.stock[GD as usize] = 100; w.tick += turn * SEASON_DAYS * DAY; w.fair_act(0, 0, 0); let likes = w.favourite(contest) as i32;
            let own = if clever { (likes + 2) % 3 } else { (likes + 1) % 3 }; let gold = w.stock[GD as usize];
            while w.bout_refusal(contest) == 0 { let was = w.fair.bouts[contest - 1]; let how = w.fight(contest as i32, own); let now = w.fair.bouts[contest - 1]; assert_eq!((now.ours - was.ours, now.theirs - was.theirs), match how { 1 => (1, 0), 2 => (0, 1), _ => (0, 0) }); }
            let b = w.fair.bouts[contest - 1]; assert!(b.over() && b.fought < 40); assert_eq!(w.bout_refusal(contest), -3); same(&w);
            let won = b.ours == BOUTS; assert_eq!(w.stock[GD as usize], gold - FEES[contest] + if won { PRIZES[contest] } else { 0 });
            if clever { wise += won as i32 } else { dull += won as i32 }
        } } }
        assert!(wise > 80 && dull < 50, "of 120: {wise} and {dull}");
        let mut w = at_fair(); w.army[3] = 0; assert_eq!((w.fair_act(4, 2, 0), w.fair_act(4, 0, 0), w.fair_act(4, 1, 5)), (-5, -1, -1)); w.stock[GD as usize] = 3; assert_eq!(w.fair_act(4, 1, 0), -6);
    }

    #[test]
    fn no_raiders_set_out_during_the_fair_and_its_toll_goes_to_who_holds_the_land() {
        let mut w = village(); w.fair_set(0); w.take_events(); let until = w.fair_next().until;
        while w.tick < until { w.step(); w.stock[GR as usize] = 400; assert_eq!((w.raid_warning_ticks, w.battle.is_some()), (0, false)); }
        assert!(told(&mut w).iter().all(|e| e.0 != FA_TOLL));
        let mut w = village(); w.fair_set(0); let town = w.fair_next().town; let j = w.fair_shire(town).expect("the fair stands in a territory"); w.shires_held.push(shires::Held { shire: j as u16, garrison: [0; NK], since: w.tick, seen: w.tick, unrest: 0, won: true, supplied: true }); w.take_events();
        pass(&mut w, FAIR_DAYS * DAY); assert_eq!(told(&mut w).iter().filter(|e| e.0 == FA_TOLL).count(), FAIR_DAYS as usize);
    }

    #[test]
    fn a_village_that_was_never_at_a_fair_is_saved_as_before_and_false_ones_are_refused() {
        let mut w = village(); assert_ne!(w.snapshot()[7], b'V'); w.fair_set(3); assert_eq!(w.snapshot()[7], b'V'); w.fair_act(1, 0, w.bid_least()); same(&w);
        w.fair.bids[0].price = -5; assert!(world_restore(&w.snapshot()).is_none());
    }
}
