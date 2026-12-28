//! Trade over sea: the guild of the Great Harbour (harbour_city.rs) as a third power beside the Crown and the Church (docs/HARBOUR.md).
//!
//! It begins with the first market. From then on:
//! * **Ships** are bought at the yard (`HULLS`), as many and as fine ones as the village's rank in the guild allows. They wear, are repaired with planks, and can be sold again.
//! * **Voyages** (`Plan`): a ship takes goods to a port (`PORTS`) that wants them, and brings back gold or something that port sells. Prices are agreed when she sails (`quote`), they change every few
//!   days and are the same for every village. Busses can fish for herring too, galleys can hunt pirates.
//! * **Danger**: storms (worse in autumn and winter) and pirates. What is insured is paid for by the guild. The rolls are hashes of the seed, the village's place, the ship and the tick she
//!   sailed, never the village's own luck.
//! * **Standing** with the guild grows with every voyage and makes the rank (`RANKS`): more ships, farther ports, better prices, a lower premium.
//! * **A foreign ship** lies at the quay for a few days now and then (`visitor`), the same one for everybody, and sells one thing and buys another.
//! * What does not fit in the stores is sold at the quay, and gold that does not fit waits with the guild (`purse`).
use super::*;
pub use crate::catalog::{BR, GD, GR, IO, SF, W};

/// The tag of the Great Harbour, beside those of the Crown and the Church.
pub const HARBOUR: i32 = -4;

pub const S_BUSS: u8 = 0;
pub const S_COG: u8 = 1;
pub const S_CARAVEL: u8 = 2;
pub const S_GALLEY: u8 = 3;
pub const S_CARRACK: u8 = 4;
pub const N_HULLS: usize = 5;
/// A kind of ship: what she takes on board, how fast she is, how much of the usual danger of storms and of pirates there is for her (all in percent), the rank it takes, and what she costs.
#[derive(Clone, Copy, Debug)]
pub struct Hull { pub hold: i32, pub speed: u64, pub storm: i32, pub pirates: i32, pub rank: usize, pub cost: &'static [(u8, i32)] }
pub const HULLS: [Hull; N_HULLS] = [
    Hull { hold: 50, speed: 90, storm: 90, pirates: 100, rank: 0, cost: &[(GD, 120), (PL, 80), (W, 60)] },
    Hull { hold: 120, speed: 100, storm: 100, pirates: 100, rank: 0, cost: &[(GD, 220), (PL, 140), (W, 120), (TL, 15)] },
    Hull { hold: 90, speed: 140, storm: 80, pirates: 50, rank: 1, cost: &[(GD, 320), (PL, 160), (W, 80), (TL, 25)] },
    Hull { hold: 70, speed: 115, storm: 130, pirates: 15, rank: 2, cost: &[(GD, 420), (PL, 220), (IR, 40), (TL, 30)] },
    Hull { hold: 300, speed: 90, storm: 60, pirates: 40, rank: 3, cost: &[(GD, 700), (PL, 500), (W, 300), (IR, 100), (TL, 60)] },
];

/// A port over sea: how many days there and back take, the danger of storms and pirates in percent, the rank it takes to trade there, and what it wants and sells with the usual price in percent
/// of what the goods are worth.
#[derive(Clone, Copy, Debug)]
pub struct Port { pub days: u64, pub storm: i32, pub pirates: i32, pub rank: usize, pub wants: &'static [(u8, i32)], pub sells: &'static [(u8, i32)] }
pub const N_PORTS: usize = 6;
/// Caen, London, Bergen, Lübeck, Lisbon, Venice.
pub const PORTS: [Port; N_PORTS] = [
    Port { days: 1, storm: 4, pirates: 2, rank: 0, wants: &[(PL, 145), (CL, 165), (CH, 145)], sells: &[(ST, 80), (GR, 85)] },
    Port { days: 1, storm: 5, pirates: 5, rank: 0, wants: &[(BR, 145), (SF, 155), (BD, 160)], sells: &[(IO, 85), (CH, 80), (WL, 100)] },
    Port { days: 2, storm: 12, pirates: 3, rank: 1, wants: &[(GR, 200), (BD, 185), (TL, 150), (LK, 150)], sells: &[(SF, 70), (W, 75)] },
    Port { days: 2, storm: 7, pirates: 10, rank: 1, wants: &[(SF, 175), (BR, 165), (ST, 175), (LK, 150)], sells: &[(PL, 70), (IR, 85)] },
    Port { days: 3, storm: 9, pirates: 9, rank: 2, wants: &[(TL, 180), (SM, 190), (BR, 195), (LK, 175)], sells: &[(GO, 75), (TL, 85)] },
    Port { days: 4, storm: 10, pirates: 14, rank: 3, wants: &[(IR, 205), (PL, 230), (BD, 225), (LK, 195)], sells: &[(TL, 75), (BR, 70)] },
];
/// Not a port: the herring grounds (a buss) and the pirates' coast (a galley).
pub const FISHING: u8 = 100;
pub const HUNT: u8 = 101;
const FISHING_DAYS: u64 = 1;
const HUNT_DAYS: u64 = 2;
const FISHING_STORM: i32 = 4;
/// Herring by season in percent: they come in autumn.
const HERRING: [i32; 4] = [90, 100, 150, 60];
const HUNT_WON: u64 = 75;
/// So many days after a hunt there are half as many pirates.
const HUNTED_DAYS: u64 = 6;

/// A rank in the guild: from which standing on, how many ships, what is added to prices, and the premium of an insurance (both in percent).
#[derive(Clone, Copy, Debug)]
pub struct Rank { pub from: i32, pub ships: usize, pub bonus: i32, pub premium: i32 }
/// Guest, merchant, shipowner, alderman.
pub const RANKS: [Rank; 4] = [Rank { from: 0, ships: 1, bonus: 0, premium: 12 }, Rank { from: 12, ships: 2, bonus: 3, premium: 10 }, Rank { from: 35, ships: 3, bonus: 6, premium: 8 }, Rank { from: 70, ships: 5, bonus: 10, premium: 6 }];
pub fn rank(standing: i32) -> usize { RANKS.iter().rposition(|r| standing >= r.from).unwrap_or(0) }

/// Prices change after so many days, by at most so many percent either way.
const PRICES_HOLD: u64 = 3;
const WOBBLE: i32 = 15;
/// What a voyage does to a ship without any storm.
const WEAR: i32 = 4;
/// A foreign ship comes every so many days and stays for so many.
const VISIT_EVERY: u64 = 6;
pub const VISIT_DAYS: u64 = 3;
/// What it sells and buys, in percent of what the goods are worth.
const VISIT_SELLS: i32 = 75;
const VISIT_BUYS: i32 = 165;
const PURSE_MOST: i32 = 1_000_000;
const LOG: usize = 6;

/// What an event of the harbour says (EV_SEA's `a`; `b` is a number).
pub const SE_BEGUN: i32 = 1;  // the first market: the guild asks the village in
pub const SE_HOME: i32 = 2;   // a ship came home, or never will: b = the number of the voyage (see `Sea::log`)
pub const SE_RANK: i32 = 3;   // a higher rank: b = which
pub const SE_VISIT: i32 = 4;  // a foreign ship lies at the quay: b = the port she is from

/// Where a ship goes, with what, what she brings back (gold: nothing but the money), how many quarters of the hold are filled, and whether it is insured.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Plan { pub port: u8, pub out: u8, pub back: u8, pub quarters: u8, pub insured: bool }
impl Plan {
    pub fn pack(self) -> i32 { i32::from(self.port) | i32::from(self.out) << 8 | i32::from(self.back) << 16 | i32::from(self.quarters.min(7)) << 24 | i32::from(self.insured) << 28 }
    pub fn unpack(n: i32) -> Self { Self { port: n as u8, out: (n >> 8) as u8, back: (n >> 16) as u8, quarters: (n >> 24 & 7) as u8, insured: n >> 28 & 1 == 1 } }
}
/// What a voyage takes and brings if all goes well.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Quote {
    pub out: i32, pub back: i32,
    /// The gold she brings home, and what has to be paid before she sails (for goods that cost more than hers fetch, and the premium).
    pub coins: i32, pub pay: i32,
    pub premium: i32,
    pub ticks: u64,
    /// In percent.
    pub storm: i32, pub pirates: i32,
}

/// A ship at sea.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Voyage { pub port: u8, pub from: u64, pub until: u64, pub out: u8, pub back: u8, pub coins: i32, pub goods: i32, storm: i32, pirates: i32, pub insured: bool }
/// A ship of the village: which name she has (a number: the game knows the names), and how sound her hull is, of 100.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Ship { pub kind: u8, pub name: u16, pub hull: i32, pub voyage: Option<Voyage> }

pub const T_NONE: u8 = 0;
pub const T_STORM: u8 = 1;
pub const T_PIRATES: u8 = 2;
pub const T_SUNK: u8 = 3;
/// How a voyage ended: what she brought, what went wrong, what was lost (in gold) and how much of it the guild paid.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Landed { pub no: u32, pub kind: u8, pub name: u16, pub port: u8, pub coins: i32, pub res: u8, pub goods: i32, pub trouble: u8, pub lost: i32, pub paid: i32, pub tick: u64 }

/// A foreign ship at the quay: from where, what she sells and buys, how much of it there is for each village, the prices (coins x 100), and until when she stays.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Visitor { pub no: u64, pub port: u8, pub kind: u8, pub sells: u8, pub sell_n: i32, pub sell_x100: i32, pub buys: u8, pub buy_n: i32, pub buy_x100: i32, pub until: u64 }

/// A village's dealings with the harbour (hashed, snapshot layout S).
#[derive(Clone, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Sea {
    /// The first market has been built.
    pub begun: bool,
    /// With the guild, 0 to 100.
    pub standing: i32,
    pub ships: Vec<Ship>,
    /// Gold that waits with the guild until there is room for it.
    pub purse: i32,
    /// How many ships were ever bought, how many voyages were made, pirates beaten and ships lost.
    pub built: u16,
    pub sailed: u32,
    pub hunts: u32,
    pub sunk: u32,
    /// Until when there are fewer pirates.
    hunted: u64,
    /// The last foreign ship that this village traded with, and what it took from her and sold to her.
    visit: (u64, i32, i32),
    pub log: Vec<Landed>,
}

fn is_voyage(port: u8) -> bool { (port as usize) < N_PORTS || port == FISHING || port == HUNT }
impl Sea {
    pub fn rank(&self) -> usize { rank(self.standing) }
    pub(crate) fn valid(&self, tick: u64) -> bool {
        let far = tick + 60 * DAY; let good = |r: u8| (r as usize) < N_RES; let much = |n: i32| (0..=PURSE_MOST).contains(&n);
        (0..=100).contains(&self.standing) && self.ships.len() <= 5 && much(self.purse) && self.hunted <= far && much(self.visit.1) && much(self.visit.2) && self.log.len() <= LOG
            && self.ships.iter().all(|s| (s.kind as usize) < N_HULLS && (1..=100).contains(&s.hull) && s.voyage.is_none_or(|v| is_voyage(v.port) && good(v.out) && good(v.back) && much(v.coins) && much(v.goods)
                && v.from <= tick && v.until > v.from && v.until <= far && (0..=100).contains(&v.storm) && (0..=100).contains(&v.pirates)))
            && self.log.iter().all(|l| (l.kind as usize) < N_HULLS && is_voyage(l.port) && good(l.res) && l.trouble <= T_SUNK && [l.coins, l.goods, l.lost, l.paid].into_iter().all(much) && l.tick <= tick)
    }
    pub(crate) fn mix(&self, mix: &mut dyn FnMut(u64)) {
        if *self == Self::default() { return; }
        mix(self.begun as u64 | (self.standing as u64) << 8 | (self.built as u64) << 32); mix(self.purse as u64); mix(self.sailed as u64 | (self.hunts as u64) << 32); mix(self.sunk as u64);
        for s in &self.ships {
            mix(s.kind as u64 | (s.name as u64) << 8 | (s.hull as u64) << 32);
            if let Some(v) = s.voyage { mix(v.port as u64 | (v.out as u64) << 8 | (v.back as u64) << 16 | (v.insured as u64) << 24); mix(v.from); mix(v.until); mix(v.coins as u64); mix(v.goods as u64); mix(v.storm as u64 | (v.pirates as u64) << 32); }
        }
        mix(self.hunted); mix(self.visit.0); mix(self.visit.1 as u64 | (self.visit.2 as u64) << 32);
        for l in &self.log { mix(l.no as u64 | (l.trouble as u64) << 32); mix(l.coins as u64 | (l.goods as u64) << 32); }
    }
}

/// What the goods are worth, whatever a village has of them: in coins x 100.
fn worth_x100(res: u8) -> i32 { PRICE[res as usize] * 100 }
/// A roll that is the same for every village of a world.
fn world_roll(seed: u64, day: u64, k: i32) -> u64 { (terrain::h01(seed ^ 0x5EA_7ADE ^ day.wrapping_mul(0x9E37_79B9), k * 7919, k) * 1_000_000.0) as u64 }

impl World {
    pub fn sea(&self) -> &Sea { &self.sea }
    /// What a port pays for a good (`wants`) or asks for it, in coins x 100 today; None if it does not deal in it.
    pub fn port_price(&self, port: u8, res: u8, wants: bool) -> Option<i32> {
        let p = PORTS.get(port as usize)?;
        let pct = if wants { p.wants.iter().find(|g| g.0 == res)?.1 } else { p.sells.iter().find(|g| g.0 == res)?.1 };
        let wave = world_roll(self.seed, self.tick / DAY / PRICES_HOLD, port as i32 * 64 + res as i32 * 2 + wants as i32) as i32 % (2 * WOBBLE + 1) - WOBBLE;
        let bonus = RANKS[self.sea.rank()].bonus;
        let staple = if self.freedom(cloth::F_STAPLE) { 10 } else { 0 };   // (merchants who must stop here first pay less: cloth.rs)
        Some(worth_x100(res) * (pct * (100 + wave) / 100) / 100 * (100 + if wants { bonus - staple } else { -bonus }) / 100)
    }
    pub fn ship_refusal(&self, kind: u8) -> i32 {
        let Some(h) = HULLS.get(kind as usize) else { return -1 };
        if !self.sea.begun { return -2; }
        if self.sea.rank() < h.rank { return -5; }
        if self.sea.ships.len() >= RANKS[self.sea.rank()].ships { return -3; }
        if !h.cost.iter().all(|&(r, n)| self.stock[r as usize] >= n) { return -6; }
        0
    }
    fn buy_ship(&mut self, kind: u8) -> i32 {
        let no = self.ship_refusal(kind); if no != 0 { return no; }
        for &(r, n) in HULLS[kind as usize].cost { self.stock[r as usize] -= n; }
        let name = self.sea.built; self.sea.built = self.sea.built.wrapping_add(1);
        self.sea.ships.push(Ship { kind, name, hull: 100, voyage: None }); 0
    }
    /// The planks and gold that make a ship sound again.
    pub fn refit_cost(&self, i: usize) -> [(u8, i32); 2] {
        let Some(s) = self.sea.ships.get(i) else { return [(PL, 0), (GD, 0)] };
        let hurt = 100 - s.hull; let planks = HULLS[s.kind as usize].cost.iter().find(|c| c.0 == PL).map_or(0, |c| c.1);
        [(PL, (planks * hurt + 199) / 200), (GD, (hurt + 3) / 4)]
    }
    /// What the guild gives for a ship.
    pub fn ship_worth(&self, i: usize) -> i32 { self.sea.ships.get(i).map_or(0, |s| HULLS[s.kind as usize].cost[0].1 * s.hull / 200) }
    fn at_home(&self, i: usize) -> bool { self.sea.ships.get(i).is_some_and(|s| s.voyage.is_none()) }

    /// What a voyage of ship `i` would take and bring now, or why she cannot make it: -1 no such ship, port or good, -4 she is at sea, -5 the guild does not let the village trade there yet,
    /// -6 not enough gold, -7 none of these goods in store, -8 only a buss fishes and only a galley hunts, -9 there is nothing to sail for.
    pub fn quote(&self, i: usize, plan: Plan) -> Result<Quote, i32> {
        let s = self.sea.ships.get(i).ok_or(-1)?;
        if s.voyage.is_some() { return Err(-4); }
        let h = HULLS[s.kind as usize];
        let ticks = |days: u64| days * DAY * 100 / h.speed;
        let season = [100, 80, 150, 200][self.season() as usize];
        let storm = |pct: i32| (pct * h.storm * season / 10_000).clamp(1, 60);
        match plan.port {
            FISHING => return if s.kind == S_BUSS { Ok(Quote { back: h.hold * HERRING[self.season() as usize] / 100, ticks: ticks(FISHING_DAYS), storm: storm(FISHING_STORM), ..Quote::default() }) } else { Err(-8) },
            HUNT => return if s.kind == S_GALLEY { Ok(Quote { ticks: ticks(HUNT_DAYS), pirates: 100 - HUNT_WON as i32, ..Quote::default() }) } else { Err(-8) },
            _ => {}
        }
        let p = PORTS.get(plan.port as usize).ok_or(-1)?;
        if self.sea.rank() < p.rank { return Err(-5); }
        let room = h.hold * (plan.quarters.clamp(1, 4) as i32) / 4;
        let out = if plan.out == GD { 0 } else {
            if (plan.out as usize) >= N_RES { return Err(-1); }
            self.port_price(plan.port, plan.out, true).ok_or(-1)?;
            let n = room.min(self.stock[plan.out as usize]); if n <= 0 { return Err(-7); } n
        };
        let sale = if out > 0 { out * self.port_price(plan.port, plan.out, true).unwrap_or(0) / 100 } else { 0 };
        let (back, cost) = if plan.back == GD { (0, 0) } else {
            if (plan.back as usize) >= N_RES { return Err(-1); }
            let each = self.port_price(plan.port, plan.back, false).ok_or(-1)?;
            (h.hold, (h.hold * each + 99) / 100)
        };
        if out == 0 && back == 0 { return Err(-9); }
        let premium = if plan.insured { (sale.max(cost) * RANKS[self.sea.rank()].premium / 100).max(1) } else { 0 };
        let pirates = p.pirates * h.pirates / if self.tick < self.sea.hunted { 200 } else { 100 };
        let quote = Quote { out, back, coins: (sale - cost).max(0), pay: (cost - sale).max(0) + premium, premium, ticks: ticks(p.days), storm: storm(p.storm), pirates: pirates.max(1) };
        if self.stock[GD as usize] < quote.pay { return Err(-6); }
        Ok(quote)
    }
    fn sail(&mut self, i: usize, plan: Plan) -> i32 {
        let q = match self.quote(i, plan) { Ok(q) => q, Err(no) => return no };
        let trade = (plan.port as usize) < N_PORTS;
        self.stock[GD as usize] -= q.pay; if q.out > 0 { self.stock[plan.out as usize] -= q.out; }
        let c = self.ledger.extra(ledger::EX_PORT); self.ledger.note(c, GD as usize, -q.pay); if q.out > 0 { self.ledger.note(c, plan.out as usize, -q.out); }
        let back = match plan.port { FISHING => SF, HUNT => GD, _ => plan.back };
        self.sea.ships[i].voyage = Some(Voyage { port: plan.port, from: self.tick, until: self.tick + q.ticks, out: if q.out > 0 { plan.out } else { GD }, back, coins: q.coins, goods: q.back, storm: q.storm, pirates: q.pirates, insured: plan.insured && trade });
        0
    }

    /// Every tick: ships come home.
    pub(crate) fn sea_step(&mut self) {
        let mut i = 0;
        while i < self.sea.ships.len() {
            if self.sea.ships[i].voyage.is_some_and(|v| self.tick >= v.until) && !self.land_ship(i) { continue; }
            i += 1;
        }
    }
    /// How a voyage ends for a ship: her hull, the trouble she met, how much of what is on board is lost by it (in percent), and what a hunt brought. It is settled when she sails.
    fn fate(&self, s: &Ship, v: &Voyage) -> (i32, u8, i32, Option<i32>) {
        let (seed, ox, oy) = (self.seed, self.ox, self.oy);
        let roll = |k: i32| (terrain::h01(seed ^ 0x5A17 ^ v.from.wrapping_mul(0x9E37_79B9), ox.wrapping_add(s.name as i32 * 101 + k * 7919), oy) * 1_000_000.0) as u64;
        let (mut hull, mut trouble, mut share, mut won) = (s.hull - WEAR, T_NONE, 0, None);
        if v.port == HUNT {
            if roll(0) % 100 < HUNT_WON { won = Some(70 + (roll(1) % 90) as i32); }
            else { trouble = T_PIRATES; hull -= 25 + (roll(2) % 20) as i32; }
        } else if (roll(3) % 100) < v.storm as u64 {
            trouble = T_STORM; hull -= 15 + (roll(4) % 30) as i32; share = 20 + (roll(5) % 40) as i32;
        } else if v.port != FISHING && (roll(6) % 100) < v.pirates as u64 {
            trouble = T_PIRATES; hull -= 10; share = 60 + (roll(7) % 41) as i32;
        }
        if hull <= 0 { trouble = T_SUNK; share = 100; }
        (hull, trouble, share, won)
    }
    /// Whether this ship of the village comes home from the voyage she is on (for who draws her).
    pub fn sea_comes_home(&self, ship: usize) -> bool { self.sea.ships.get(ship).is_some_and(|s| s.voyage.is_none_or(|v| self.fate(s, &v).0 > 0)) }
    /// A ship's voyage is over: true if she still floats.
    fn land_ship(&mut self, i: usize) -> bool {
        let mut s = self.sea.ships[i]; let Some(v) = s.voyage.take() else { return true };
        let (hull, trouble, share, won) = self.fate(&s, &v);
        s.hull = hull;
        let (mut coins, mut standing) = (v.coins, 0);
        if let Some(prize) = won { coins = prize; standing = 6; self.sea.hunts = self.sea.hunts.saturating_add(1); self.sea.hunted = self.tick + HUNTED_DAYS * DAY; }
        let afloat = s.hull > 0;
        // what is lost, and what the guild pays of it
        let goods_worth = |n: i32| n * worth_x100(v.back) / 100;
        let (gold_lost, goods_lost) = (coins * share / 100, v.goods * share / 100);
        let lost = gold_lost + goods_worth(goods_lost) + if afloat { 0 } else { HULLS[s.kind as usize].cost[0].1 };
        let paid = if v.insured { gold_lost + goods_worth(goods_lost) + if afloat { 0 } else { HULLS[s.kind as usize].cost[0].1 / 2 } } else { 0 };
        let (coins, goods) = (coins - gold_lost, v.goods - goods_lost);
        self.sea.sailed = self.sea.sailed.saturating_add(1);
        if (v.port as usize) < N_PORTS { standing = 2 + ((v.coins + goods_worth(v.goods)) / 250).min(4); }
        if v.port == FISHING { standing = 1; }
        if afloat { self.sea.ships[i] = s; } else { standing = -3; self.sea.sunk = self.sea.sunk.saturating_add(1); self.sea.ships.remove(i); }
        // (what does not fit in the stores is sold on the quay)
        let room = (self.storage_cap() - self.stock[v.back as usize]).clamp(0, goods);
        if room > 0 { let cap = self.storage_cap(); self.gain(ledger::EX_PORT, v.back, room, cap); }
        self.sea.purse = self.sea.purse.saturating_add(coins + paid + goods_worth(goods - room)).min(PURSE_MOST);
        self.sea_pays();
        self.sea.log.push(Landed { no: self.sea.sailed, kind: s.kind, name: s.name, port: v.port, coins, res: v.back, goods, trouble, lost, paid, tick: self.tick });
        if self.sea.log.len() > LOG { self.sea.log.remove(0); }
        self.push_event(EV_SEA, SE_HOME, self.sea.sailed as i32);
        self.guild_add(standing);
        afloat
    }
    fn guild_add(&mut self, by: i32) {
        let was = self.sea.rank(); self.sea.standing = (self.sea.standing + by).clamp(0, 100);
        let now = self.sea.rank(); if now > was { self.push_event(EV_SEA, SE_RANK, now as i32); }
    }
    /// The guild hands over the gold it holds, as far as there is room.
    fn sea_pays(&mut self) {
        let cap = self.storage_cap(); let n = (cap - self.stock[GD as usize]).clamp(0, self.sea.purse);
        if n > 0 { self.sea.purse -= n; self.gain(ledger::EX_PORT, GD, n, cap); }
    }
    /// Once a day.
    pub(crate) fn sea_day(&mut self) {
        if !self.sea.begun {
            if !self.buildings.iter().any(|b| b.kind == MARKET && b.hp > 0.0) { return; }
            self.sea.begun = true; self.push_event(EV_SEA, SE_BEGUN, 0);
        }
        self.sea_pays();
        if let Some(v) = self.visitor() { if self.tick / DAY == (v.until / DAY).saturating_sub(VISIT_DAYS) { self.push_event(EV_SEA, SE_VISIT, v.port as i32); } }
    }

    /// The foreign ship at the quay now, if there is one.
    pub fn visitor(&self) -> Option<Visitor> {
        if !self.sea.begun { return None; }
        let day = self.tick / DAY; let no = day / VISIT_EVERY; let roll = |k: i32| world_roll(self.seed, no, 5000 + k);
        let from = no * VISIT_EVERY + roll(0) % (VISIT_EVERY - VISIT_DAYS + 1);
        if !(from..from + VISIT_DAYS).contains(&day) { return None; }
        let port = (roll(1) % N_PORTS as u64) as u8; let p = PORTS[port as usize];
        let (sells, buys) = (p.sells[roll(2) as usize % p.sells.len()].0, p.wants[roll(3) as usize % p.wants.len()].0);
        // (as much gold's worth of everything: more of what is cheap; and a bigger village gets more)
        let much = |r: u8, k: i32| (160 + (roll(k) % 80) as i32) * 100 / worth_x100(r) * (self.population as i32 + 40).min(200) / 100 / 10 * 10;
        let kind = [S_COG, S_COG, S_BUSS, S_COG, S_CARAVEL, S_GALLEY][port as usize];
        Some(Visitor { no, port, kind, sells, sell_n: much(sells, 4).max(10), sell_x100: worth_x100(sells) * VISIT_SELLS / 100, buys, buy_n: much(buys, 5).max(10), buy_x100: worth_x100(buys) * VISIT_BUYS / 100, until: (from + VISIT_DAYS) * DAY })
    }
    /// How much of what the foreign ship sells and buys is left for this village.
    pub fn visitor_left(&self) -> [i32; 2] {
        let Some(v) = self.visitor() else { return [0; 2] };
        let (took, gave) = if self.sea.visit.0 == v.no { (self.sea.visit.1, self.sea.visit.2) } else { (0, 0) };
        [(v.sell_n - took).max(0), (v.buy_n - gave).max(0)]
    }
    /// Buys from the foreign ship (or sells to her) as much as there is, is wanted, fits and can be paid, at most `n`: how much it was, or -2 there is no such ship, -6 no gold for one, -7 no room or none in store, -3 all gone.
    fn deal(&mut self, buying: bool, no: i32, n: i32) -> i32 {
        let Some(v) = self.visitor().filter(|v| v.no as i32 == no) else { return -2 };
        let left = self.visitor_left(); let cap = self.storage_cap(); let gold = self.stock[GD as usize];
        if n < 1 { return -1; }
        if left[usize::from(!buying)] == 0 { return -3; }
        let n = n.min(left[usize::from(!buying)]);
        let (res, n) = if buying {
            let n = n.min(cap - self.stock[v.sells as usize]); if n <= 0 { return -7; }
            let n = n.min((gold as i64 * 100 / v.sell_x100 as i64) as i32); if n <= 0 { return -6; }
            (v.sells, n)
        } else { let n = n.min(self.stock[v.buys as usize]); if n <= 0 { return -7; } (v.buys, n) };
        if self.sea.visit.0 != v.no { self.sea.visit = (v.no, 0, 0); }
        let c = self.ledger.extra(ledger::EX_PORT);
        if buying {
            let cost = (n * v.sell_x100 + 99) / 100;
            self.stock[GD as usize] = (gold - cost).max(0); self.ledger.note(c, GD as usize, -cost); self.sea.visit.1 += n; self.gain(ledger::EX_PORT, res, n, cap);
        } else {
            self.stock[res as usize] -= n; self.ledger.note(c, res as usize, -n); self.sea.visit.2 += n;
            self.sea.purse = (self.sea.purse + n * v.buy_x100 / 100).min(PURSE_MOST); self.sea_pays();
        }
        n
    }

    /// An order of the lord to do with the harbour: 1 buy a ship of kind `a`, 2 ship `a` sails (`b`: a packed `Plan`), 3 repair ship `a`, 4 sell her, 5 buy `b` from foreign ship `a`, 6 sell her `b`.
    /// 0 or more: done; what is below 0 says why not.
    pub fn sea_act(&mut self, action: u8, a: i32, b: i32) -> i32 {
        let i = usize::try_from(a).unwrap_or(usize::MAX);
        match action {
            1 => u8::try_from(a).map_or(-1, |kind| self.buy_ship(kind)),
            2 => self.sail(i, Plan::unpack(b)),
            3 | 4 if !self.at_home(i) => if i < self.sea.ships.len() { -4 } else { -1 },
            3 => {
                if self.sea.ships[i].hull >= 100 { return -7; }
                let cost = self.refit_cost(i); if cost.iter().any(|&(r, n)| self.stock[r as usize] < n) { return -6; }
                for (r, n) in cost { self.stock[r as usize] -= n; }
                self.sea.ships[i].hull = 100; 0
            }
            4 => { let worth = self.ship_worth(i); self.sea.ships.remove(i); self.sea.purse = (self.sea.purse + worth).min(PURSE_MOST); self.sea_pays(); 0 }
            5 | 6 => self.deal(action == 5, a, b),
            _ => -1,
        }
    }
    /// For pictures and tests: a standing with the guild.
    #[doc(hidden)]
    pub fn sea_set(&mut self, standing: i32) { self.sea.begun = true; self.sea.standing = standing.clamp(0, 100); }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn town(standing: i32) -> World {
        let mut w = World::new(1337, 0, 0);
        w.cheat(3, 0, 0);
        for (k, x, y) in [(HOUSE, 12, 4), (HOUSE, 18, 8), (HOUSE, -12, 14), (FARM, -14, 6), (MARKET, 4, -22)] { w.place(k, x, y, 0); }
        assert!(w.buildings.iter().any(|b| b.kind == MARKET));
        w.cheat(1, 20, 0); w.sea_set(standing); w
    }
    fn full(w: &mut World) { let cap = w.storage_cap(); w.stock = [cap; N_RES]; }
    fn told(w: &mut World) -> Vec<(i32, i32)> { w.take_events().chunks(4).filter(|e| e[0] == EV_SEA).map(|e| (e[1], e[2])).collect() }
    fn same(w: &World) { let again = world_restore(&w.snapshot()).expect("a snapshot"); assert_eq!((again.sea(), again.state_hash()), (w.sea(), w.state_hash())); }
    const TO_LONDON: Plan = Plan { port: 1, out: BR, back: GD, quarters: 4, insured: false };

    #[test]
    fn the_guild_opens_with_the_first_market_and_ships_cost_what_they_cost() {
        let mut bare = World::new(1337, 0, 0); bare.sea_day(); assert_eq!(*bare.sea(), Sea::default()); assert_ne!(bare.snapshot()[7], b'S');
        assert_eq!(bare.sea_act(1, 0, 0), -2);
        let mut w = town(0); w.sea = Sea::default(); w.take_events(); w.sea_day(); assert_eq!(told(&mut w)[0], (SE_BEGUN, 0)); full(&mut w);
        assert_eq!((w.ship_refusal(S_CARAVEL), w.ship_refusal(9)), (-5, -1));
        let had = w.stock; assert_eq!(w.sea_act(1, S_COG as i32, 0), 0);
        for &(r, n) in HULLS[S_COG as usize].cost { assert_eq!(w.stock[r as usize], had[r as usize] - n); }
        assert_eq!(w.sea_act(1, S_BUSS as i32, 0), -3, "a guest has one ship");
        w.sea_set(12); assert_eq!(w.sea_act(1, S_BUSS as i32, 0), 0);
        assert_eq!((w.sea_act(4, 0, 0), w.sea().ships.len(), w.sea().ships[0].kind), (0, 1, S_BUSS));
        same(&w); let old = snapshot_at_layout(&w.snapshot(), b"FLWORLDN"); assert_eq!(*world_restore(&old).expect("an older one").sea(), Sea::default());
        assert_eq!([0, 11, 12, 34, 35, 69, 70, 100].map(rank), [0, 0, 1, 1, 2, 2, 3, 3]);
    }

    #[test]
    fn a_voyage_takes_goods_and_brings_gold_or_goods() {
        let mut w = town(0); full(&mut w); w.sea_act(1, S_COG as i32, 0); full(&mut w); w.stock[GD as usize] = 100;
        let q = w.quote(0, TO_LONDON).unwrap();
        assert_eq!((q.out, q.back, q.pay, q.ticks), (120, 0, 0, DAY)); assert!((400..700).contains(&q.coins), "{q:?}");
        assert_eq!(Plan::unpack(TO_LONDON.pack()), TO_LONDON);
        let bricks = w.stock[BR as usize]; assert_eq!(w.sea_act(2, 0, TO_LONDON.pack()), 0);
        assert_eq!((w.stock[BR as usize], w.sea_act(2, 0, TO_LONDON.pack()), w.sea_act(3, 0, 0), w.sea_act(4, 0, 0)), (bricks - 120, -4, -4, -4)); same(&w);
        w.sea.ships[0].voyage.as_mut().unwrap().storm = 0; w.sea.ships[0].voyage.as_mut().unwrap().pirates = 0; w.stock[GD as usize] = 0; w.take_events();
        w.tick += DAY - 1; w.sea_step(); assert!(w.sea().ships[0].voyage.is_some()); w.tick += 1; w.sea_step();
        let cap = w.storage_cap(); assert_eq!((w.stock[GD as usize] + w.sea().purse, w.stock[GD as usize]), (q.coins, q.coins.min(cap)));
        assert_eq!((w.sea().ships[0].hull, w.sea().sailed, w.sea().log[0].trouble), (96, 1, T_NONE)); assert!(w.sea().standing >= 3); assert_eq!(told(&mut w)[0], (SE_HOME, 1)); same(&w);
        // goods for the way back are paid out of the sale, or by the village
        let home = Plan { back: IO, insured: true, ..TO_LONDON }; let q2 = w.quote(0, home).unwrap(); assert!(q2.back == 120 && q2.coins < q.coins && q2.pay == q2.premium && q2.premium > 0, "{q2:?}");
        let empty = Plan { out: GD, back: CH, ..TO_LONDON }; w.stock[GD as usize] = 500; let q3 = w.quote(0, empty).unwrap(); assert!(q3.pay > 100 && q3.coins == 0);
        w.stock[GD as usize] = q3.pay - 1; assert_eq!(w.quote(0, empty), Err(-6));
        assert_eq!([w.quote(0, Plan { out: GD, ..TO_LONDON }), w.quote(0, Plan { out: IR, ..TO_LONDON }), w.quote(0, Plan { port: 5, ..TO_LONDON }), w.quote(0, Plan { port: FISHING, ..TO_LONDON }), w.quote(0, Plan { port: 77, ..TO_LONDON }), w.quote(7, TO_LONDON)], [Err(-9), Err(-1), Err(-5), Err(-8), Err(-1), Err(-1)]);
        w.stock[BR as usize] = 0; assert_eq!(w.quote(0, TO_LONDON), Err(-7));
        // what finds no room is sold
        full(&mut w); w.stock[GD as usize] = 200; w.sea_act(2, 0, Plan { out: BR, back: CH, ..TO_LONDON }.pack()); full(&mut w); w.stock[GD as usize] = 0; let v = w.sea.ships[0].voyage.as_mut().unwrap(); (v.storm, v.pirates) = (0, 0); let coins = v.coins;
        w.tick += DAY; w.sea_step(); assert_eq!((w.stock[CH as usize], w.stock[GD as usize] + w.sea().purse), (w.storage_cap(), coins + 120 * PRICE[CH as usize]));
    }

    #[test]
    fn storms_and_pirates_take_their_share_and_the_guild_pays_what_is_insured() {
        let run = |storm: i32, pirates: i32, insured: bool, hull: i32| {
            let mut w = town(0); full(&mut w); w.sea_act(1, S_COG as i32, 0); full(&mut w); w.sea_act(2, 0, Plan { insured, ..TO_LONDON }.pack()); w.stock[GD as usize] = 0;
            w.sea.ships[0].hull = hull; let v = w.sea.ships[0].voyage.as_mut().unwrap(); (v.storm, v.pirates) = (storm, pirates); let coins = v.coins;
            w.tick += DAY; w.sea_step(); same(&w); (coins, w.stock[GD as usize] + w.sea().purse, w.sea().ships.first().map(|s| s.hull), w.sea().log[0])
        };
        let (all, got, hull, log) = run(100, 0, false, 100); assert!(got < all && got >= all * 2 / 5 && hull.unwrap() < 85 && log.trouble == T_STORM && log.lost == all - got && log.paid == 0, "{all} {got} {hull:?} {log:?}");
        let (all, got, hull, log) = run(0, 100, false, 100); assert!(got <= all * 2 / 5 && hull == Some(86) && log.trouble == T_PIRATES);
        let (all, got, ..) = run(0, 100, true, 100); assert_eq!(all, got);
        let (_, got, hull, log) = run(100, 0, false, 10); assert_eq!((got, hull, log.trouble), (0, None, T_SUNK));
        let (all, got, ..) = run(100, 0, true, 10); assert_eq!(got, all + HULLS[S_COG as usize].cost[0].1 / 2);
        // winter is worse, a galley fears no pirates, and a worn ship can be mended
        let mut w = town(100); full(&mut w); w.sea_act(1, S_COG as i32, 0); full(&mut w); w.sea_act(1, S_GALLEY as i32, 0); full(&mut w);
        let bergen = Plan { port: 2, out: GR, back: GD, quarters: 2, insured: false }; let (cog, galley) = (w.quote(0, bergen).unwrap(), w.quote(1, bergen).unwrap()); assert!(galley.pirates < cog.pirates.max(2) && galley.ticks < cog.ticks && cog.out == 60);
        w.tick = 35 * DAY; assert_eq!(w.season(), 3); assert!(w.quote(0, bergen).unwrap().storm > cog.storm);
        w.sea.ships[0].hull = 40; let cost = w.refit_cost(0); full(&mut w); let had = w.stock; assert_eq!((w.sea_act(3, 0, 0), w.sea().ships[0].hull, w.sea_act(3, 0, 0)), (0, 100, -7)); assert!(cost[0].1 > 20); for (r, n) in cost { assert_eq!(w.stock[r as usize], had[r as usize] - n); }
    }

    #[test]
    fn busses_fish_and_galleys_hunt() {
        let mut w = town(100); full(&mut w); w.sea_act(1, S_BUSS as i32, 0); full(&mut w); w.sea_act(1, S_GALLEY as i32, 0); full(&mut w); w.stock[SF as usize] = 0;
        assert_eq!(w.sea_act(2, 0, Plan { port: FISHING, ..TO_LONDON }.pack()), 0); w.sea.ships[0].voyage.as_mut().unwrap().storm = 0;
        w.tick += 2 * DAY; w.sea_step(); assert!(w.stock[SF as usize] >= 45, "{}", w.stock[SF as usize]);
        let (mut won, mut lost) = (0, 0);
        for _ in 0..40 {
            full(&mut w); w.stock[GD as usize] = 0; w.sea.purse = 0; w.sea.ships[1].hull = 100; w.sea.hunted = 0; let had = w.sea().hunts;
            assert_eq!(w.sea_act(2, 1, Plan { port: HUNT, ..TO_LONDON }.pack()), 0); w.tick += 2 * DAY; w.sea_step();
            if w.sea().hunts > had { won += 1; assert!(w.stock[GD as usize] >= 70); let venice = Plan { port: 5, out: PL, back: GD, quarters: 4, insured: false }; let fewer = w.quote(0, venice).unwrap().pirates; w.sea.hunted = 0; assert!(fewer < w.quote(0, venice).unwrap().pirates); } else { lost += 1; assert_eq!((w.stock[GD as usize], w.sea().log.last().unwrap().trouble), (0, T_PIRATES)); }
        }
        assert!(won > 20 && lost > 2, "{won} {lost}");
    }

    #[test]
    fn a_foreign_ship_comes_now_and_then_the_same_for_everybody() {
        let (mut a, mut b) = (town(0), World::new(1337, 900, 400)); b.sea_set(50);
        let (mut days, mut froms, mut came) = (0, vec![], 0);
        for day in 0..120 {
            (a.tick, b.tick) = (day * DAY, day * DAY); a.take_events(); a.sea_day(); came += told(&mut a).iter().filter(|e| e.0 == SE_VISIT).count();
            let (v, u) = (a.visitor(), b.visitor()); assert_eq!(v.map(|v| (v.no, v.port, v.sells, v.sell_x100, v.until)), u.map(|v| (v.no, v.port, v.sells, v.sell_x100, v.until)));
            if let Some(v) = v { days += 1; if !froms.contains(&v.port) { froms.push(v.port); } }
        }
        assert_eq!((days, came), (60, 20)); assert!(froms.len() >= 4, "{froms:?}");
        a.tick = (0..).map(|d| d * DAY).find(|&t| { a.tick = t; a.visitor().is_some() }).unwrap();
        let v = a.visitor().unwrap(); full(&mut a); a.stock[v.sells as usize] = 0; a.stock[GD as usize] = 500; let no = v.no as i32;
        assert_eq!((a.sea_act(5, no, 10), a.stock[v.sells as usize], a.visitor_left()[0]), (10, 10, v.sell_n - 10)); assert!(a.stock[GD as usize] < 500);
        a.stock[GD as usize] = 5000; let rest = a.sea_act(5, no, 9999); assert_eq!((rest, a.sea_act(5, no, 1), a.visitor_left()[0]), (v.sell_n - 10, -3, 0));
        a.stock[GD as usize] = 0; assert_eq!(a.sea_act(6, no, 10), 10); assert_eq!(a.stock[GD as usize], 10 * v.buy_x100 / 100); assert_eq!((a.sea_act(6, no + 1, 5), a.sea_act(6, no, 0)), (-2, -1)); same(&a);
    }

    #[test]
    fn trade_pays_but_is_no_gold_mine() {
        // every port, with every ship that may go there: what a day at sea earns over what the goods are worth at home
        for standing in [0, 12, 35, 100] {
            let mut w = town(standing); full(&mut w);
            for kind in 0..N_HULLS as u8 { if HULLS[kind as usize].rank > w.sea().rank() { continue; }
                w.sea.ships = vec![Ship { kind, name: 0, hull: 100, voyage: None }];
                for port in 0..N_PORTS as u8 { if PORTS[port as usize].rank > w.sea().rank() { continue; }
                    for &(out, _) in PORTS[port as usize].wants { for day in 0..30 {
                        w.tick = day * DAY; let q = w.quote(0, Plan { port, out, back: GD, quarters: 4, insured: false }).unwrap();
                        let home = q.out * PRICE[out as usize]; let gain = (q.coins * (100 - q.storm * 2 / 5 - q.pirates * 4 / 5) / 100 - home) * DAY as i32 / q.ticks as i32;
                        assert!(gain > 0 && gain < HULLS[kind as usize].cost[0].1 * 3 / 2, "{kind} to {port} with {out}: {gain} a day, {q:?}");
                    } }
                }
            }
        }
    }

    #[test]
    fn a_computer_lord_ships_what_he_has_too_much_of() {
        let mut w = town(0); full(&mut w); let mut lord = ai::Ai::new(3, 0, 0, 1); let cap = w.storage_cap();
        lord.trade_at_sea(&mut w); assert_eq!(w.sea().ships.len(), 1);
        full(&mut w); w.stock[GD as usize] = 0; lord.trade_at_sea(&mut w); let v = w.sea().ships[0].voyage.expect("under way"); assert!((v.port as usize) < N_PORTS && v.out != GD, "{v:?}");
        // a poor one keeps what he has
        let mut poor = town(0); poor.stock = [cap / 3; N_RES]; let had = poor.stock; lord.trade_at_sea(&mut poor); assert_eq!((poor.stock, poor.sea().ships.len()), (had, 0));
    }

    #[test]
    fn a_damaged_log_is_refused() {
        let w = { let mut w = town(20); full(&mut w); w.sea_act(1, 1, 0); full(&mut w); w.sea_act(2, 0, TO_LONDON.pack()); w };
        type Change = fn(&mut Sea);
        let bad: [Change; 6] = [|s| s.standing = 101, |s| s.ships[0].kind = 9, |s| s.ships[0].hull = 0, |s| s.purse = -1, |s| s.ships[0].voyage.as_mut().unwrap().port = 50, |s| s.ships = vec![s.ships[0]; 6]];
        same(&w); for (k, change) in bad.into_iter().enumerate() { let mut w = world_restore(&w.snapshot()).unwrap(); change(&mut w.sea); assert!(world_restore(&w.snapshot()).is_none(), "{k}"); }
    }
}
