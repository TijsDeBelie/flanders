//! The cloth town: wool, weavers and the Cloth Hall with its belfry (docs/CLOTH.md), the first great building that stands in a village itself.
//!
//! * **Cloth.** Pastures give wool beside their meat (`WOOL`), weavers make cloth of it, and the Cloth Hall sells it (`SALE`); the ships of the Great Harbour get more for it.
//! * **The belfry** grows in stages, which are the tiers of the hall: the hall, the tower (raiders are seen sooner), the bell (it calls the guilds to arms and people to a fire) and the golden dragon on
//!   top. Whoever plunders a town takes its dragon home.
//! * **Freedoms** (`F_*`) are granted by the lord and kept in a chest in the tower: each gives something and costs something. The higher the tower, the more of them (`SLOTS`).
//! * **Guilds** (`G_*`): weavers, butchers, smiths and masons. Each has its goodwill from 0 to 100. They ask for things (`Ask`); below `STRIKE_AT` a trade lays down its work, above `WILLING` it works
//!   faster. When the bell calls, each guild that means well sends men with goedendags, who are good against riders.
//! * **A free city** (`letter`, `declare`): with the dragon on the tower, four freedoms and the guilds on its side a town can buy its freedom from the Crown, or take it and beat the army that comes.
//!
//! The rolls are hashes of the seed, the village's place and the day, never the village's own luck.
use super::*;

/// What a pasture gives beside its meat, each time.
pub(crate) const WOOL: i32 = 2;
/// The hall sells this much cloth at a time for this much gold, without and with the freedom from toll.
pub(crate) const SALE: &[(u8, i32)] = &[(GD, 12)];
pub(crate) const SALE_FREE: &[(u8, i32)] = &[(GD, 16)];
/// A workplace whose guild does not work (`Building::status`).
pub(crate) const STATUS_STRIKE: u8 = 9;
/// The seconds a watchman on the tower wins when raiders come.
pub(crate) const WATCH: u32 = 30;

pub const G_WEAVERS: u8 = 0;
pub const G_BUTCHERS: u8 = 1;
pub const G_SMITHS: u8 = 2;
pub const G_MASONS: u8 = 3;
pub const N_GUILDS: usize = 4;

/// Judges of their own, freedom from toll, the staple of wool, the right to bear arms, town air that makes free.
pub const F_ALDERMEN: u8 = 0;
pub const F_TOLL: u8 = 1;
pub const F_STAPLE: u8 = 2;
pub const F_ARMS: u8 = 3;
pub const F_AIR: u8 = 4;
pub const N_FREEDOMS: usize = 5;
/// How many freedoms the chest holds at each stage of the belfry.
pub const SLOTS: [usize; 4] = [1, 2, 3, 5];
/// What judges of their own take off crime.
pub(crate) const ALDERMEN_LAW: i32 = 12;

const START: i32 = 50;
/// Below this a guild lays down its work, and from this on it takes it up again.
pub const STRIKE_AT: i32 = 20;
const STRIKE_OVER: i32 = 35;
/// From this on a guild sends men when the bell calls, and from this on it works harder.
pub const LOYAL: i32 = 40;
pub const WILLING: i32 = 70;
/// How much faster the work goes then, in percent, and how much faster all work goes by the work bell.
const ZEAL: u32 = 10;
const WORK_BELL: u32 = 5;
/// Soldiers it takes to break a strike.
pub const BREAKERS: u32 = 10;
/// Men that a guild sends at most, and one for so many people.
const GUILDSMEN: u32 = 6;
const PEOPLE_EACH: u32 = 15;
pub(crate) const GUILDSMAN_HP: f32 = 70.0;

/// How long a guild waits for what it asked, and how many days there are at least between two of them.
pub const WAITS: u64 = 4;
const ASK_EVERY: u64 = 5;

/// What a free city needs, and what the Crown's letter costs.
pub const FREE_FREEDOMS: u32 = 4;
pub const FREE_GOODWILL: i32 = 50;
pub const FREE_PEOPLE: u32 = 80;
pub const LETTER: [(u8, i32); 2] = [(GD, 500), (LK, 120)];
pub const LETTER_OPINION: i32 = 25;
/// What is paid for the gilded copper of a dragon that has no tower to stand on.
const SCRAP: i32 = 150;

pub const A_GOODS: u8 = 0;
pub const A_FREEDOM: u8 = 1;
pub const A_REST: u8 = 2;
/// A guild wants something: goods (`res` and `amount`), a freedom (`res` is which) or a day of rest.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Ask { pub guild: u8, pub kind: u8, pub res: u8, pub amount: i32, pub until: u64 }

/// What an event of the town says (EV_TOWN's `a`; `b` is a number).
pub const TO_BEGUN: i32 = 1;       // the hall stands: the guilds are founded
pub const TO_ASK: i32 = 2;         // a guild asks for something: b = which guild
pub const TO_ANGRY: i32 = 3;       // nobody answered it
pub const TO_STRIKE: i32 = 4;      // it lays down its work
pub const TO_STRIKE_OVER: i32 = 5; // it works again
pub const TO_DRAGON_LOST: i32 = 6; // plunderers took the dragon: b = the village they came from
pub const TO_DRAGON_WON: i32 = 7;  // ours is on the tower now (b = 1), or was sold for its copper (b = 0)
pub const TO_FREE: i32 = 8;        // a free city: b = 0 by the letter, 1 by the sword
pub const TO_CRUSHED: i32 = 9;     // the Crown's army won: b = the freedom it tore up, -1 none
pub const TO_RISEN: i32 = 10;      // the town declared itself free: the Crown's army is on its way

/// A village's cloth town (hashed, snapshot layout U).
#[derive(Clone, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Town {
    /// A cloth hall has stood here.
    pub begun: bool,
    /// The freedoms granted, a bit each.
    pub freedoms: u8,
    pub goodwill: [i32; N_GUILDS],
    pub strike: [bool; N_GUILDS],
    /// Until when a guild has its day of rest.
    rest: [u64; N_GUILDS],
    pub ask: Option<Ask>,
    /// The day after the last question.
    asked: u64,
    /// The hall sells nothing: the cloth is kept for the ships.
    pub keeps: bool,
    /// The dragon on the tower came from another town.
    pub stolen: bool,
    pub free: bool,
    /// The town said it is free and waits for the Crown's army.
    pub rising: bool,
    pub given: u32,
    pub strikes: u32,
}

impl Town {
    pub(crate) fn valid(&self, tick: u64) -> bool {
        let far = tick + 60 * DAY;
        self.freedoms < 1 << N_FREEDOMS && self.goodwill.iter().all(|g| (0..=100).contains(g)) && self.rest.iter().all(|&t| t <= far) && self.asked <= tick / DAY + 1
            && self.ask.is_none_or(|a| (a.guild as usize) < N_GUILDS && a.until <= far && match a.kind { A_GOODS => (a.res as usize) < N_RES && (1..=10_000).contains(&a.amount), A_FREEDOM => (a.res as usize) < N_FREEDOMS, A_REST => true, _ => false })
    }
    pub(crate) fn mix(&self, mix: &mut dyn FnMut(u64)) {
        if *self == Self::default() { return; }
        let bits = [self.begun, self.keeps, self.stolen, self.free, self.rising].iter().chain(&self.strike).fold(1u64, |n, &b| n << 1 | b as u64);
        mix(0x436c_6f74_68 ^ bits); mix(self.freedoms as u64 | (self.given as u64) << 8 | (self.strikes as u64) << 40);
        for g in self.goodwill { mix(g as u64); }
        for t in self.rest { mix(t); }
        mix(self.asked);
        if let Some(a) = self.ask { mix(a.guild as u64 | (a.kind as u64) << 8 | (a.res as u64) << 16 | (a.amount as u64) << 32); mix(a.until); }
    }
    pub fn has(&self, freedom: u8) -> bool { self.freedoms & 1 << freedom != 0 }
}

/// The guild that does the work of a building.
pub fn guild_of(kind: u8) -> Option<u8> {
    Some(match kind {
        WEAVER | CLOTH_HALL => G_WEAVERS,
        PASTURE | PIGSTY | SMOKEHOUSE | FISHING_HUT | BAKERY | LODGE => G_BUTCHERS,
        9 | 10 | 11 | 12 | 13 | 14 => G_SMITHS,        // (iron mine, gold mine, charcoal burner, smelter, blacksmith, mint)
        5 | 6 | 7 | 8 | WATERWHEEL | BUILDERS => G_MASONS,   // (sawmill, quarry, clay pit, brickworks)
        _ => return None,
    })
}
/// A villager of a guild who came with his goedendag.
pub(crate) fn is_guildsman(u: &Unit) -> bool { guildsman(u.kind, u.maxhp) }
/// Whether a fighter of this kind with this much health at most is one of a guild, and not just a villager.
pub fn guildsman(kind: u8, maxhp: f32) -> bool { kind == MILITIA && maxhp > UNITS[MILITIA as usize].hp + 0.01 }

impl World {
    pub fn town(&self) -> &Town { &self.town }
    /// The stage of the belfry (0 the hall alone, 1 the tower, 2 the bell, 3 the dragon), None without a hall.
    pub fn belfry(&self) -> Option<u8> { self.buildings.iter().find(|b| b.kind == CLOTH_HALL && b.hp > 0.0).map(|b| b.tier) }
    /// Works out again what stage the belfry has: it is asked for too often to look for the hall each time.
    pub(crate) fn see_belfry(&mut self) { self.belfry_now = self.belfry(); }
    /// Whether the belfry has come to this stage.
    pub(crate) fn belfry_from(&self, stage: u8) -> bool { self.belfry_now.is_some_and(|t| t >= stage) }
    /// A freedom that counts: it is granted, and the hall stands.
    pub(crate) fn freedom(&self, f: u8) -> bool { self.town.freedoms != 0 && self.belfry_now.is_some() && self.town.has(f) }
    fn town_roll(&self, k: u64) -> u64 { (terrain::h01(self.seed ^ 0xC107 ^ (self.tick / DAY).wrapping_mul(0x9E37_79B9), self.ox.wrapping_add(k as i32 * 7919), self.oy) * 1_000_000.0) as u64 }

    pub fn on_strike(&self, guild: u8) -> bool { self.belfry_now.is_some() && self.town.strike.get(guild as usize).is_some_and(|&s| s) }
    /// Nobody works in this building today: its guild is on strike, or has the day off.
    pub(crate) fn idle_guild(&self, kind: u8) -> bool {
        self.belfry_now.is_some() && guild_of(kind).is_some_and(|g| self.town.strike[g as usize] || self.tick < self.town.rest[g as usize])
    }
    /// How fast the work goes by the guilds, in percent.
    pub(crate) fn guild_pace(&self, kind: u8) -> u32 {
        if self.belfry_now.is_none() { return 100; }
        if self.idle_guild(kind) { return 0; }
        100 + if self.belfry_from(2) { WORK_BELL } else { 0 } + if guild_of(kind).is_some_and(|g| self.town.goodwill[g as usize] >= WILLING) { ZEAL } else { 0 }
    }
    /// What the belfry and the freedoms do to happiness.
    pub(crate) fn town_happy(&self) -> i32 {
        let Some(stage) = self.belfry_now else { return 0 };
        [0, 1, 2, 6][stage.min(3) as usize] + if self.freedom(F_AIR) { 4 } else { 0 } + if self.town.free { 5 } else { 0 } - 3 * self.town.strike.iter().filter(|&&s| s).count() as i32
    }
    /// The happiness that the belfry, its freedoms and strikes give or cost.
    pub fn town_mood(&self) -> i32 { self.town_happy() }
    pub(crate) fn town_renown(&self) -> u32 { self.belfry_now.map_or(0, |t| [10, 25, 40, 100][t.min(3) as usize]) + if self.town.free { 100 } else { 0 } }

    /// The men the guilds send when the bell calls.
    pub fn guildsmen(&self) -> u32 {
        if !self.belfry_from(2) { return 0; }
        let each = (self.population / PEOPLE_EACH).min(GUILDSMEN);
        let guilds = (0..N_GUILDS).filter(|&g| self.town.goodwill[g] >= LOYAL && !self.town.strike[g]).count() as u32;
        each * guilds * if self.freedom(F_ARMS) { 3 } else { 2 } / 2
    }

    fn goodwill_add(&mut self, guild: u8, by: i32) { let g = &mut self.town.goodwill[guild as usize]; *g = (*g + by).clamp(0, 100); }
    fn all_guilds(&mut self, by: i32) { for g in 0..N_GUILDS as u8 { self.goodwill_add(g, by); } }
    /// Where the goodwill of the guilds is heading: freedoms and low taxes please them, hard rule does not.
    pub fn goodwill_heading(&self) -> i32 {
        let r = &self.realm;
        (42 + 6 * self.town.freedoms.count_ones() as i32 + match r.tax { realm::TAX_HIGH => -15, realm::TAX_LOW => 8, _ => 0 } - if r.long_hours { 10 } else { 0 } - if r.rations == realm::RATIONS_LEAN { 8 } else { 0 }
            - if self.happiness() < 40 { 10 } else { 0 } + if self.town.free { 10 } else { 0 }).clamp(0, 100)
    }

    /// Once a day.
    pub(crate) fn town_day(&mut self) {
        self.see_belfry();
        if self.belfry_now.is_none() { return; }
        if !self.town.begun {
            self.town.begun = true; self.town.goodwill = [START; N_GUILDS]; self.town.asked = self.tick / DAY - self.tick / DAY % 2;
            self.push_event(EV_TOWN, TO_BEGUN, 0);
        }
        if self.freedom(F_STAPLE) { let cap = self.storage_cap(); self.gain(ledger::EX_PORT, WL, 10 + self.population as i32 / 5, cap); }
        let heading = self.goodwill_heading();
        for g in 0..N_GUILDS {
            let far = heading - self.town.goodwill[g];
            let by = if self.town.strike[g] { 2 } else { far.signum() * if far.abs() > 20 { 2 } else { 1 } };
            self.goodwill_add(g as u8, by);
        }
        if let Some(a) = self.town.ask.filter(|a| self.tick >= a.until) {
            self.town.ask = None; self.goodwill_add(a.guild, -15); self.push_event(EV_TOWN, TO_ANGRY, a.guild as i32);
        }
        for g in 0..N_GUILDS {
            let will = self.town.goodwill[g];
            if !self.town.strike[g] && will < STRIKE_AT { self.town.strike[g] = true; self.town.strikes = self.town.strikes.saturating_add(1); self.push_event(EV_TOWN, TO_STRIKE, g as i32); }
            else if self.town.strike[g] && will >= STRIKE_OVER { self.end_strike(g); }
        }
        self.guild_asks();
    }
    fn end_strike(&mut self, g: usize) { self.town.strike[g] = false; self.push_event(EV_TOWN, TO_STRIKE_OVER, g as i32); }

    /// Now and then a guild wants something.
    fn guild_asks(&mut self) {
        let day = self.tick / DAY;
        if self.town.ask.is_some() || self.battle.is_some() || self.town.rising || day + 1 < self.town.asked + ASK_EVERY || self.town_roll(1) % 100 >= 45 { return; }
        let guild = (self.town_roll(2) % N_GUILDS as u64) as u8;
        if self.town.strike[guild as usize] { return; }
        let until = self.tick + WAITS * DAY;
        // the freedom that is most in its interest, while there is room for one more in the chest
        let dream = [F_TOLL, F_AIR, F_ARMS, F_ALDERMEN][guild as usize];
        let wants = [dream, F_STAPLE, F_AIR].into_iter().find(|&f| !self.town.has(f));
        let ask = match self.town_roll(3) % 100 {
            0..=34 if wants.is_some() && self.free_slots() > 0 => Ask { guild, kind: A_FREEDOM, res: wants.unwrap_or(0), amount: 0, until },
            35..=49 => Ask { guild, kind: A_REST, res: 0, amount: 0, until },
            _ => {
                let list: [(u8, i32); 3] = [[(WL, 25), (GD, 30), (W, 60)], [(GR, 60), (GD, 30), (SM, 12)], [(CH, 25), (IR, 10), (GD, 35)], [(ST, 45), (PL, 35), (GD, 30)]][guild as usize];
                let (res, base) = list[(self.town_roll(4) % 3) as usize];
                Ask { guild, kind: A_GOODS, res, amount: (base * (40 + self.population as i32) / 80 + 4) / 5 * 5, until }
            }
        };
        self.town.ask = Some(ask); self.town.asked = day + 1;
        self.push_event(EV_TOWN, TO_ASK, guild as i32);
    }

    /// How many more freedoms fit in the chest.
    pub fn free_slots(&self) -> usize { self.belfry_now.map_or(0, |t| SLOTS[t.min(3) as usize]).saturating_sub(self.town.freedoms.count_ones() as usize) }

    /// An order of the lord to do with his cloth town: 1 grant freedom `a`, 2 take it back, 3 give what the guild asks, 4 refuse it, 5 pay the strikers of guild `a`, 6 send soldiers to them, 7 keep the
    /// cloth (`a` 1) or sell it (0), 8 buy the letter of a free city, 9 declare the town free. 0 done; what is below 0 says why not.
    pub fn town_act(&mut self, action: u8, a: i32) -> i32 {
        self.see_belfry();
        if self.belfry_now.is_none() || !self.town.begun { return -2; }
        match action {
            1 => u8::try_from(a).map_or(-1, |f| self.grant(f)),
            2 => u8::try_from(a).map_or(-1, |f| self.revoke(f)),
            3 => self.give_guild(),
            4 => self.refuse_guild(),
            5 => u8::try_from(a).map_or(-1, |g| self.pay_strikers(g)),
            6 => u8::try_from(a).map_or(-1, |g| self.break_strike(g)),
            7 => { self.town.keeps = a != 0; 0 }
            8 => self.buy_letter(),
            9 => self.declare(),
            _ => -1,
        }
    }

    fn grant(&mut self, f: u8) -> i32 {
        if f as usize >= N_FREEDOMS || self.town.has(f) { return -1; }
        if self.free_slots() == 0 { return -3; }
        self.town.freedoms |= 1 << f; self.all_guilds(6);
        if let Some(a) = self.town.ask.filter(|a| a.kind == A_FREEDOM && a.res == f) { self.town.ask = None; self.town.given = self.town.given.saturating_add(1); self.goodwill_add(a.guild, 14); }
        0
    }
    fn revoke(&mut self, f: u8) -> i32 {
        if f as usize >= N_FREEDOMS || !self.town.has(f) { return -1; }
        if self.town.free { return -7; }
        self.town.freedoms &= !(1 << f); self.all_guilds(-25); self.cheer(-4, 4);
        0
    }
    /// Whether the lord can give what is asked: 0 yes, -1 nobody asks anything, -3 the chest is full, -6 he does not have it.
    pub fn give_refusal(&self) -> i32 {
        let Some(a) = self.town.ask else { return -1 };
        match a.kind { A_GOODS if self.stock[a.res as usize] < a.amount => -6, A_FREEDOM if self.free_slots() == 0 => -3, _ => 0 }
    }
    fn give_guild(&mut self) -> i32 {
        let no = self.give_refusal(); if no != 0 { return no; }
        let Some(a) = self.town.ask else { return -1 };
        if a.kind == A_FREEDOM { return self.grant(a.res); }
        self.town.ask = None; self.town.given = self.town.given.saturating_add(1);
        if a.kind == A_GOODS { self.stock[a.res as usize] -= a.amount; self.goodwill_add(a.guild, 12); }
        else { self.town.rest[a.guild as usize] = self.tick + DAY; self.goodwill_add(a.guild, 15); self.cheer(1, 2); }
        0
    }
    fn refuse_guild(&mut self) -> i32 {
        let Some(a) = self.town.ask.take() else { return -1 };
        self.goodwill_add(a.guild, -10); 0
    }

    /// What strikers want to go back to work.
    pub fn strike_price(&self) -> i32 { (30 + self.population as i32 / 2) / 5 * 5 * if self.freedom(F_ARMS) { 2 } else { 1 } }
    fn pay_strikers(&mut self, g: u8) -> i32 {
        if !self.on_strike(g) { return -1; }
        let price = self.strike_price(); if self.stock[GD as usize] < price { return -6; }
        self.stock[GD as usize] -= price;
        let will = &mut self.town.goodwill[g as usize]; *will = (*will).max(45);
        self.end_strike(g as usize); 0
    }
    /// Whether soldiers can break the strike of a guild: 0 yes, -1 it works, -5 the guilds bear arms, -8 too few soldiers at home.
    pub fn break_refusal(&self, g: u8) -> i32 {
        if !self.on_strike(g) { return -1; }
        if self.freedom(F_ARMS) { return -5; }
        if self.army.iter().sum::<u32>() < BREAKERS { return -8; }
        0
    }
    fn break_strike(&mut self, g: u8) -> i32 {
        let no = self.break_refusal(g); if no != 0 { return no; }
        self.all_guilds(-10); self.town.goodwill[g as usize] = 28;
        self.cheer(-5, 4); self.judge(-4);
        self.end_strike(g as usize); 0
    }

    /// What is still missing for a free city: the dragon, freedoms, a guild that does not mean well, people. (None of them: the town is ready.)
    pub fn free_wants(&self) -> [bool; 4] {
        [self.belfry() != Some(3), self.town.freedoms.count_ones() < FREE_FREEDOMS, (0..N_GUILDS).any(|g| self.town.strike[g] || self.town.goodwill[g] < FREE_GOODWILL), self.population < FREE_PEOPLE]
    }
    /// Why the town cannot become free: 0 it can, -2 it is not ready (`free_wants`), -7 it is free, or on its way, -9 it does not hold its land from the Crown, -10 there is fighting.
    pub fn free_refusal(&self) -> i32 {
        if self.town.free || self.town.rising { return -7; }
        if self.free_wants().contains(&true) { return -2; }
        if self.crown_siege.king || self.liege_tag() != CROWN || self.loyalist_round() != 0 { return -9; }
        if self.battle.is_some() || self.crown_siege.punitive.is_some() { return -10; }
        0
    }
    /// The same for the letter: also -6 not enough gold or cloth, -8 the Crown does not like the village enough.
    pub fn letter_refusal(&self) -> i32 {
        let no = self.free_refusal(); if no != 0 { return no; }
        if self.crown_opinion() < LETTER_OPINION { return -8; }
        if LETTER.iter().any(|&(r, n)| self.stock[r as usize] < n) { return -6; }
        0
    }
    fn buy_letter(&mut self) -> i32 {
        let no = self.letter_refusal(); if no != 0 { return no; }
        for (r, n) in LETTER { self.stock[r as usize] -= n; }
        self.set_free(0); 0
    }
    fn set_free(&mut self, how: i32) {
        self.town.free = true; self.town.rising = false;
        self.crown.owed = [0; 3]; self.crown.due = 0; self.crown.demand = 0;
        if matches!(self.choice, Some((k, _)) if crown::is_crown_choice(k)) { self.choice = None; }
        self.all_guilds(20); self.cheer(8, 10);
        self.push_event(EV_TOWN, TO_FREE, how);
    }
    /// The bell calls everybody to the square: the town belongs to nobody any more. The Crown sends twice the army it would send to whoever does not pay.
    fn declare(&mut self) -> i32 {
        let no = self.free_refusal(); if no != 0 { return no; }
        self.crown_send_punitive();
        let Some(p) = self.crown_siege.punitive.as_mut() else { return -10 };
        p.units = p.units.map(|n| (n * 2).min(300));
        self.town.rising = true;
        self.opinion_add(CROWN, OP_WAR, -60);
        self.push_event(EV_TOWN, TO_RISEN, 0);
        0
    }
    /// The Crown's army and the town have fought it out.
    pub(crate) fn town_fought_crown(&mut self, won: bool) {
        if !self.town.rising { return; }
        if won { self.set_free(1); return; }
        self.town.rising = false; self.all_guilds(-10);
        let lost = (0..N_FREEDOMS as u8).rev().find(|&f| self.town.has(f));
        if let Some(f) = lost { self.town.freedoms &= !(1 << f); }
        self.push_event(EV_TOWN, TO_CRUSHED, lost.map_or(-1, i32::from));
    }

    /// Plunderers of another village take the dragon off the tower.
    pub(crate) fn lose_dragon(&mut self, to: i32) -> bool {
        let Some(b) = self.buildings.iter_mut().find(|b| b.kind == CLOTH_HALL && b.hp > 0.0 && b.tier == 3) else { return false };
        b.tier = 2; b.hp = b.hp.min(battle::max_hp(CLOTH_HALL, 2));
        self.town.stolen = false; self.see_belfry();
        self.push_event(EV_TOWN, TO_DRAGON_LOST, to); true
    }
    /// Our soldiers bring a dragon home: it goes on our tower if that waits for one, else its copper is sold.
    pub(crate) fn win_dragon(&mut self) {
        let waits = self.buildings.iter().position(|b| b.kind == CLOTH_HALL && b.hp > 0.0 && b.tier == 2);
        if let Some(i) = waits {
            self.build_time.upgrades.retain(|work| work.building != i);
            self.finish_upgrade(i); self.town.stolen = true;
        } else { self.earn(GD, SCRAP); }
        self.see_belfry();
        self.push_event(EV_TOWN, TO_DRAGON_WON, waits.is_some() as i32);
    }

    /// Goodwill, a question, a strike and freedoms as a test or a picture wants them.
    pub fn town_set(&mut self, goodwill: i32, freedoms: u8, ask: Option<u8>) {
        self.see_belfry(); self.town.begun = true;
        self.town.goodwill = [goodwill; N_GUILDS]; self.town.freedoms = freedoms & 31;
        self.town.ask = ask.map(|kind| Ask { guild: G_WEAVERS, kind, res: if kind == A_GOODS { WL } else { F_TOLL }, amount: 30, until: self.tick + WAITS * DAY });
    }
}

/// The first goods were seventeen, and that many are written in the body of a saved village (`World::stock`): whatever came later is written beside it (layout U).
pub(crate) const FIRST_GOODS: usize = 17;
pub(crate) mod first_goods {
    use super::{FIRST_GOODS, N_RES};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    pub fn serialize<S: Serializer>(all: &[i32; N_RES], out: S) -> Result<S::Ok, S::Error> {
        let mut first = [0i32; FIRST_GOODS]; first.copy_from_slice(&all[..FIRST_GOODS]); first.serialize(out)
    }
    pub fn deserialize<'a, D: Deserializer<'a>>(from: D) -> Result<[i32; N_RES], D::Error> {
        let first = <[i32; FIRST_GOODS]>::deserialize(from)?;
        let mut all = [0i32; N_RES]; all[..FIRST_GOODS].copy_from_slice(&first); Ok(all)
    }
}
pub(crate) mod first_goods_maybe {
    use super::{FIRST_GOODS, N_RES};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    pub fn serialize<S: Serializer>(all: &Option<[i32; N_RES]>, out: S) -> Result<S::Ok, S::Error> {
        all.map(|all| { let mut first = [0i32; FIRST_GOODS]; first.copy_from_slice(&all[..FIRST_GOODS]); first }).serialize(out)
    }
    pub fn deserialize<'a, D: Deserializer<'a>>(from: D) -> Result<Option<[i32; N_RES]>, D::Error> {
        let first = <Option<[i32; FIRST_GOODS]>>::deserialize(from)?;
        Ok(first.map(|first| { let mut all = [0i32; N_RES]; all[..FIRST_GOODS].copy_from_slice(&first); all }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A town of 90 people with a cloth hall at this stage.
    fn town(stage: u8) -> World {
        let mut w = World::new(1337, 0, 0);
        w.stock = [5000; N_RES]; w.population = 90; w.tick = 30 * DAY;
        let (x, y) = (w.ox as f32 + 40.0, w.oy as f32);
        let pad_h = w.height_at(x, y);
        w.buildings.push(Building { kind: CLOTH_HALL, tier: stage, x, y, rot: 0, pad_h, progress: 0, status: 1, aux: -1, staff: 0, residents: 0, hp: battle::max_hp(CLOTH_HALL, stage), burning: 0.0, garrison: 0, born: 0, opts: 0, fert: FERT_MAX, mode: 0, target: -1, beff: 100 });
        for _ in 0..12 { let h = w.buildings[0].clone(); w.buildings.push(Building { kind: HOUSE, tier: 2, hp: battle::max_hp(HOUSE, 2), x: x + 30.0, ..h }); }
        w.town_day(); w
    }

    #[test]
    fn wool_becomes_cloth_and_cloth_becomes_gold() {
        let mut w = town(0);
        for (kind, at) in [(WEAVER, 60.0), (PASTURE, 80.0)] {
            let mut b = w.buildings[1].clone(); b.kind = kind; b.y += at; b.hp = battle::max_hp(kind, 0); w.buildings.push(b);
        }
        for r in [WL, LK, GD, ME] { w.stock[r as usize] = 0; }
        for _ in 0..DAY { w.step(); }
        let flat = w.ledger_flat();
        let of = |kind: u8, res: u8| flat[3..].chunks_exact(4).find(|l| l[0] == kind as i32 && l[1] == res as i32).map_or((0, 0), |l| (l[2], l[3]));
        assert!(of(PASTURE, WL).0 > 0, "sheep give wool"); assert!(of(PASTURE, ME).0 > 0, "and still meat");
        assert!(of(WEAVER, WL).1 > 0 && of(WEAVER, LK).0 > 0, "weavers turn it into cloth");
        assert!(of(CLOTH_HALL, LK).1 > 0 && of(CLOTH_HALL, GD).0 > 0, "and the hall sells it");
        // a full store of wool does not keep the herders from their work
        w.stock[WL as usize] = w.storage_cap(); w.stock[ME as usize] = 0;
        for _ in 0..DAY / 2 { w.step(); w.stock[WL as usize] = w.storage_cap(); }
        assert!(w.stock[ME as usize] > 0);
        // and cloth can be kept for the ships
        w.stock[LK as usize] = 200; assert_eq!(w.town_act(7, 1), 0);
        for _ in 0..DAY / 2 { w.step(); w.stock[WL as usize] = 0; }
        assert!(w.stock[LK as usize] >= 200);
    }

    #[test]
    fn a_belfry_has_four_stages_and_each_gives_something() {
        let mood: Vec<i32> = (0..4).map(|stage| town(stage).town_happy()).collect();
        assert_eq!(mood, [0, 1, 2, 6]);
        assert!((0..4).map(|stage| town(stage).town_renown()).is_sorted());
        assert_eq!((town(1).guildsmen(), town(2).guildsmen()), (0, 24), "the bell calls the guilds");
        assert_eq!((town(1).guild_pace(FARM), town(2).guild_pace(FARM)), (100, 105), "and tells everybody when to work");
        for stage in 1..=3 { assert!(!upgrade_cost_for(CLOTH_HALL, stage).is_empty()); }
        assert!(upgrade_cost_for(CLOTH_HALL, 3).iter().any(|c| c.0 == LK), "the dragon's canopy is made of cloth");
    }

    #[test]
    fn there_is_one_cloth_hall_in_a_village() {
        let mut w = World::new(1337, 0, 0); w.stock = [9000; N_RES]; w.cheat(16, 1, 0); w.flatten(110, 5.0);
        let free = |w: &World| (0..900).map(|k| { let (a, r) = (k as f32 * 2.399_963, 20.0 + k as f32 * 0.12); ((a.cos() * r) as i32, (a.sin() * r) as i32) }).find(|&(x, y)| w.can_place(CLOTH_HALL, x, y) == 0);
        let (x, y) = free(&w).expect("room for a hall");
        assert!(w.place(CLOTH_HALL, x, y, 0) >= 0);
        assert!(free(&w).is_none());
        let codes: std::collections::BTreeSet<i32> = (0..900).map(|k| w.can_place(CLOTH_HALL, k % 60 - 30, k / 60 * 8 - 60)).collect();
        assert!(codes.contains(&-33) && !codes.contains(&0), "{codes:?}");
    }

    #[test]
    fn a_freedom_gives_something_and_costs_something() {
        let mut w = town(3); let before = |w: &World| (w.crime_causes()[5], w.tax_pct(), w.tribute_due_now()[0], w.guildsmen(), w.arrival_one_in(50), w.realm_pace(FARM, 50), w.strike_price());
        let was = before(&w);
        for f in 0..N_FREEDOMS as u8 { assert_eq!(w.town_act(1, f as i32), 0); assert_eq!(w.town_act(1, f as i32), -1); }
        let now = before(&w);
        assert_eq!(now.0, was.0 - ALDERMEN_LAW); assert!(now.1 < was.1, "judges of their own keep a part of the taxes");
        assert!(now.2 > was.2, "the Crown wants more tribute from a town without toll");
        assert_eq!(now.3, was.3 * 3 / 2); assert_eq!(now.6, was.6 * 2);
        assert!(now.4 < was.4 && now.5 < was.5, "serfs leave the fields for the town");
        let wool = w.stock[WL as usize]; w.stock[WL as usize] = 0; w.town_day(); assert!(w.stock[WL as usize] >= 10); w.stock[WL as usize] = wool;
        // taking one back makes everybody angry
        let will = w.town.goodwill; assert_eq!(w.town_act(2, F_AIR as i32), 0);
        assert!((0..N_GUILDS).all(|g| w.town.goodwill[g] < will[g] - 15)); assert!(!w.town.has(F_AIR));
        // the chest holds as many as the tower is high
        for (stage, slots) in SLOTS.into_iter().enumerate() {
            let mut w = town(stage as u8);
            assert_eq!((0..N_FREEDOMS as i32).filter(|&f| w.town_act(1, f) == 0).count(), slots);
        }
    }

    #[test]
    fn guilds_ask_and_an_angry_guild_lays_down_its_work() {
        let mut w = town(2); let mut asked = std::collections::BTreeSet::new();
        for _ in 0..200 {
            w.tick += DAY; w.town_day();
            if let Some(a) = w.town.ask {
                asked.insert((a.guild, a.kind)); assert!(w.town.valid(w.tick));
                assert_eq!(w.give_refusal(), 0); let will = w.town.goodwill[a.guild as usize];
                assert_eq!(w.town_act(3, 0), 0); assert!(w.town.goodwill[a.guild as usize] > will || will >= 90); assert!(w.town.ask.is_none());
            }
            w.town.goodwill = w.town.goodwill.map(|g| g.min(60));
        }
        assert!(asked.len() >= 8, "every guild asks for this and that: {asked:?}");
        assert_eq!(w.town_act(3, 0), -1);
        // nobody answers
        let mut w = town(2); w.town_set(30, 0, Some(A_GOODS));
        w.tick += WAITS * DAY; w.town_day();
        assert!(w.town.ask.is_none() && w.town.strike[G_WEAVERS as usize], "{:?}", w.town);
        assert_eq!((w.guild_pace(WEAVER), w.guild_pace(CLOTH_HALL), w.guild_pace(FARM)), (0, 0, 105));
        assert_eq!(w.guildsmen(), 0, "and the others do not feel like fighting either");
        // gold helps, and so do soldiers
        assert_eq!(w.town_act(6, G_WEAVERS as i32), -8); w.army[0] = 20;
        let mut paid = w.clone(); assert_eq!(paid.town_act(5, G_WEAVERS as i32), 0); assert!(!paid.on_strike(G_WEAVERS) && paid.stock[GD as usize] < 5000);
        assert_eq!(w.town_act(6, G_WEAVERS as i32), 0); assert!(!w.on_strike(G_WEAVERS)); assert!(w.town.goodwill[1] < paid.town.goodwill[1]);
        // left alone they go back to work in the end
        let mut w = town(2); w.town_set(10, 0, None); w.town_day(); assert_eq!(w.town.strikes, 4);
        for _ in 0..20 { w.tick += DAY; w.town.ask = None; w.town_day(); }
        assert!(w.town.strike.iter().all(|&s| !s), "{:?}", w.town);
    }

    #[test]
    fn the_guilds_fight_with_goedendags() {
        let mut w = town(2); assert!(w.begin_battle([10, 0, 0, 6, 0, 0], 0.0, 0));
        let guild = w.battle.as_ref().unwrap().units.iter().filter(|u| is_guildsman(u)).count();
        assert_eq!(guild, 24);
    }

    #[test]
    fn a_town_can_buy_its_freedom() {
        let mut w = town(3); w.town_set(70, 0, None);
        assert_eq!(w.free_refusal(), -2); assert_eq!(w.free_wants(), [false, true, false, false]);
        w.town_set(70, 0b1111, None); assert_eq!(w.free_refusal(), 0);
        let opinion = w.crown_opinion(); if opinion < LETTER_OPINION { assert_eq!(w.town_act(8, 0), -8); w.opinion_set(CROWN, OP_FEAST, 60, 30); }
        w.crown.owed = [50, 0, 0]; w.crown.due = w.tick + DAY;
        let gold = w.stock[GD as usize]; assert_eq!(w.town_act(8, 0), 0); assert_eq!(w.stock[GD as usize], gold - 500);
        assert!(w.town.free); assert_eq!(w.town_act(8, 0), -7); assert_eq!(w.town_act(2, 0), -7, "what a free city has nobody takes back");
        // it owes the Crown nothing any more
        for _ in 0..3 * SEASON_DAYS { w.tick += DAY; w.crown_day(); assert_eq!((w.crown.owed, w.crown.demand), ([0; 3], 0)); }
    }

    #[test]
    fn or_take_it_and_beat_the_army_that_comes() {
        for won in [true, false] {
            let mut w = town(3); w.town_set(70, 0b1111, None);
            let usual = w.punitive_force(); assert_eq!(w.town_act(9, 0), 0);
            assert_eq!(w.crown_siege.punitive.unwrap().units, usual.map(|n| (n * 2).min(300)));
            assert!(w.town.rising && !w.town.free); assert_eq!(w.town_act(9, 0), -7);
            w.tick = w.crown_siege.punitive.unwrap().arrive; w.crown_punitive_step(); assert!(w.battle.is_some());
            for u in w.battle.as_mut().unwrap().units.iter_mut() { if (u.side == 1) == won { u.alive = false; } }
            if !won { w.battle.as_mut().unwrap().pillage = 20.0; }
            w.check_battle_end(); assert!(w.battle.is_none());
            assert_eq!((w.town.free, w.town.rising), (won, false));
            assert_eq!(w.town.freedoms.count_ones(), if won { 4 } else { 3 });
        }
    }

    #[test]
    fn whoever_plunders_a_town_takes_its_dragon_home() {
        let mut w = town(3); w.begin_battle([30, 0, 10, 0, 0, 0], 0.0, 77);
        for u in w.battle.as_mut().unwrap().units.iter_mut() { if u.side == 0 { u.alive = false; } }
        w.battle.as_mut().unwrap().pillage = 20.0; w.check_battle_end();
        assert_eq!(w.belfry(), Some(2));
        let report = w.last_report(); let loot = &report[12..12 + N_RES + 1]; assert_eq!(loot[N_RES], 1, "the report says so");
        for (stage, then) in [(2, 3), (1, 1), (3, 3)] {
            let mut thief = town(stage); thief.stock[GD as usize] = 0; thief.away[0] = 30; thief.away_to = vec![(5, [30, 0, 0, 0, 0, 0])];
            thief.return_army_from(5, &[20, 0, 0, 0, 0, 0], loot);
            assert_eq!(thief.belfry(), Some(then)); assert_eq!(thief.town.stolen, stage == 2);
        }
        // bandits leave it where it is
        let mut w = town(3); w.begin_battle([30, 0, 10, 0, 0, 0], 0.0, 0);
        for u in w.battle.as_mut().unwrap().units.iter_mut() { if u.side == 0 { u.alive = false; } }
        w.battle.as_mut().unwrap().pillage = 20.0; w.check_battle_end(); assert_eq!(w.belfry(), Some(3));
    }

    #[test]
    fn a_computer_lord_runs_his_town() {
        for index in 0..6 {
            let mut lord = ai::Ai::new(3, index, 0, 1); let mut w = town(3);
            for _ in 0..60 {
                w.tick += DAY; w.town_day(); w.opinion_set(CROWN, OP_FEAST, 60, 30); for r in 0..N_RES { w.stock[r] = 600; }
                lord.run_town(&mut w);
            }
            assert_eq!(w.town.freedoms.count_ones(), 5); assert!(w.town.given >= 3 && w.town.strikes == 0, "{:?}", w.town);
        }
        let mut w = town(3); w.town_set(10, 0, None); w.town_day(); assert_eq!(w.town.strikes, 4);
        ai::Ai::new(3, 0, 0, 1).run_town(&mut w); assert!(w.town.strike.iter().all(|&s| !s), "gold makes them work again");
        let mut poor = town(0); poor.stock = [0; N_RES]; poor.town_set(50, 1, Some(A_GOODS)); let had = poor.town.clone();
        ai::Ai::new(3, 0, 0, 1).run_town(&mut poor); assert_eq!(poor.town, had, "he has nothing to give");
    }

    #[test]
    fn a_saved_town_comes_back_and_an_older_save_knows_no_cloth() {
        let mut w = town(3); w.town_set(63, 0b101, Some(A_REST)); w.stock[WL as usize] = 37; w.stock[LK as usize] = 41;
        for _ in 0..30 { w.step(); }
        let bytes = w.snapshot(); assert_eq!(&bytes[..8], CLOTH_SNAP_MAGIC);
        let mut back = world_restore(&bytes).expect("it can be read again");
        assert_eq!((back.town.clone(), back.stock, back.belfry_now), (w.town.clone(), w.stock, w.belfry_now)); assert_eq!(back.state_hash(), w.state_hash());
        for _ in 0..DAY { w.step(); back.step(); } assert_eq!(back.state_hash(), w.state_hash());
        // without anything of the kind the layout is the one it always was
        let plain = World::new(1337, 0, 0); let bytes = plain.snapshot(); assert!(bytes[7] < b'U');
        let old = world_restore(&bytes).unwrap(); assert_eq!((old.stock[WL as usize], old.town.clone()), (0, Town::default()));
        // and what makes no sense is refused
        let mut bad = town(3); bad.town.goodwill[0] = 400; assert!(world_restore(&bad.snapshot()).is_none());
    }
}
