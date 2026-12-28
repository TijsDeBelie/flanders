//! The free companies (docs/MERCENARIES.md): five captains and their men, who live in a fortress in the hills (mercenary_fort.rs) and fight for whoever pays them.
//!
//! * **Hiring**: a captain who has no lord comes at once. One who has a lord comes to whoever offers him more, unless his lord goes higher within half a day (`ANSWER`).
//! * **His men** join the village's own army and can be sent wherever it goes. They fall in battle like the others; those who are left go with him when he leaves.
//! * **The wage** is paid every morning. One morning without it he waits, on the second he and his men take what they can carry, set a fire and leave. A lord whose own soldiers are twice as many
//!   can drive them out in time.
//! * **What he is good at** helps the whole village as long as he serves it.
//!
//! Every village keeps its own idea of whom the captains serve; the game that holds several of them tells each what the others offer (`captain_heard`), and whoever pays most has him.
use super::*;

pub const CAPTAINS: usize = 5;
/// Jan the Boar and his Brabanters: a raid brings half as much loot again.
pub const BOAR: usize = 0;
/// Lanfranco of Genoa and his crossbowmen: soldiers are trained half as fast again.
pub const GENOA: usize = 1;
/// Sir Hugh and the White Company: renown.
pub const WHITE: usize = 2;
/// Griet and her engines: engines are built twice as fast.
pub const GRIET: usize = 3;
/// Ferran and the men of the mountains: armies march faster.
pub const FERRAN: usize = 4;

/// The soldiers of each company in the first year, and what its captain asks for a day at least.
const COMPANY: [[u32; NK]; CAPTAINS] = [[16, 0, 4, 0, 0, 0], [2, 16, 0, 0, 0, 0], [0, 0, 6, 6, 0, 0], [6, 0, 0, 0, 2, 1], [0, 4, 14, 0, 0, 0]];
const WAGE: [i32; CAPTAINS] = [12, 14, 28, 18, 16];
/// They look for work from this day on.
pub const OPEN_DAY: u64 = 8;
/// So long a captain waits for his lord to go higher, and so many of them serve one village at most.
pub const ANSWER: u64 = DAY / 2;
pub const MOST: usize = 2;
/// Two villages that hired the same free captain at nearly the same moment: within so many ticks the higher wage decides.
const AT_ONCE: u64 = 60;
/// How long a captain who was not paid wants nothing to do with a village, and what he asks of it for as long again.
const GRUDGE: u64 = 10 * DAY;
const DEAREST: i32 = 2000;

pub const LOOT_PCT: i32 = 150;
pub const DRILL_PCT: u32 = 150;
pub const MARCH: f32 = 1.2;
pub const WHITE_RENOWN: u32 = 25;

/// What an event of the captains says (EV_CAPTAIN's `a`; `b` is the captain).
pub const CA_JOINED: i32 = 1;   // he and his men have come
pub const CA_OFFER: i32 = 2;    // somebody offers him more than the village does
pub const CA_KEPT: i32 = 3;     // the village went higher: he stays
pub const CA_LOST: i32 = 4;     // he has gone to whoever offered more
pub const CA_BEATEN: i32 = 5;   // somebody went higher than the village's own offer
pub const CA_UNPAID: i32 = 6;   // he was not paid this morning
pub const CA_PLUNDER: i32 = 7;  // not paid again: his men took what they could and left
pub const CA_DRIVEN: i32 = 8;   // the same, but the village's own soldiers drove them out in time
pub const CA_FALLEN: i32 = 9;   // none of his men are left
pub const CA_OPEN: i32 = 10;    // the captains look for work

/// Whom a captain serves, and who offers him more.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Post {
    /// `NOBODY`, this village (`ME`) or the tag of another one; what he gets there a day, and since when.
    pub lord: i32,
    pub wage: i32,
    pub since: u64,
    /// The highest offer that waits for an answer, and when it was made.
    pub bidder: i32,
    pub bid: i32,
    pub at: u64,
    /// How many of his men he has, in percent.
    pub strong: u8,
}
impl Default for Post { fn default() -> Self { Self { lord: NOBODY, wage: 0, since: 0, bidder: NOBODY, bid: 0, at: 0, strong: 100 } } }
pub use crate::fair::{ME, NOBODY};

/// What this village has to do with one captain.
#[derive(Clone, Copy, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Deal {
    /// His men in the village's army.
    pub men: [u32; NK],
    /// Mornings without a wage.
    pub owed: u8,
    /// He was not paid here once: until then he does not come, and as long again he asks half as much more.
    pub grudge: u64,
}

/// The captains, as a village knows them (hashed, snapshot layout W).
#[derive(Clone, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Mercs {
    pub posts: [Post; CAPTAINS],
    pub deals: [Deal; CAPTAINS],
    /// Men of captains who have left, still out with the village's armies: they go as soon as they are back.
    leaving: [u32; NK],
    /// What the last company that was not paid took with it.
    pub taken: [(u8, i32); 3],
    /// Over the whole game: captains hired, taken from another lord, kept when another lord wanted them, and not paid.
    pub hired: u32,
    pub won_over: u32,
    pub kept: u32,
    pub cheated: u32,
}

impl Mercs {
    pub(crate) fn valid(&self, tick: u64) -> bool {
        self.posts.iter().all(|p| p.lord >= NOBODY && p.bidder >= NOBODY && (0..=DEAREST).contains(&p.wage) && (0..=DEAREST).contains(&p.bid) && p.since <= tick && p.at <= tick && p.strong <= 100)
            && self.deals.iter().all(|d| d.men.iter().all(|&n| n <= 1000) && d.owed < 3 && d.grudge <= tick + 2 * GRUDGE)
            && self.taken.iter().all(|t| (t.0 as usize) < N_RES && (0..=ARMY_MAX as i32 * 10).contains(&t.1)) && self.leaving.iter().all(|&n| n <= 5000)
    }
    pub(crate) fn mix(&self, mix: &mut dyn FnMut(u64)) {
        if *self == Self::default() { return; }
        mix(0x4672_6565 ^ self.hired as u64 ^ (self.won_over as u64) << 32); mix(self.kept as u64 | (self.cheated as u64) << 32);
        for p in &self.posts { mix(p.lord as u32 as u64 | (p.wage as u64) << 32); mix(p.bidder as u32 as u64 | (p.bid as u64) << 32); mix(p.since); mix(p.at << 8 | p.strong as u64); }
        for d in &self.deals { for n in d.men { mix(n as u64); } mix(d.grudge << 8 | d.owed as u64); }
        for n in self.leaving { mix(n as u64); } for t in self.taken { mix(t.0 as u64 | (t.1 as u64) << 8); }
    }
}

/// The least that beats an offer.
pub fn beats(wage: i32) -> i32 { wage + (wage / 6).max(2) }

impl World {
    pub fn mercs(&self) -> &Mercs { &self.mercs }
    /// Whether the captains look for work already.
    pub fn captains_open(&self) -> bool { self.tick >= OPEN_DAY * DAY }
    /// Whether this captain serves the village.
    pub fn has_captain(&self, k: usize) -> bool { self.mercs.posts.get(k).is_some_and(|p| p.lord == ME) }
    /// Whether other villages should hear soon what this one does with the captains: it offers something, has to answer, or has just hired one.
    pub fn captains_matter(&self) -> bool {
        self.mercs.posts.iter().any(|p| p.bidder == ME || p.lord == ME && (p.bidder != NOBODY || self.tick < p.since + AT_ONCE))
    }
    /// The soldiers of a company when it is whole: they grow with the years.
    pub fn company_of(&self, k: usize) -> [u32; NK] {
        let years = (100 + (self.tick / DAY).min(120) as u32) as f32 / 100.0;
        COMPANY[k.min(CAPTAINS - 1)].map(|n| (n as f32 * years).round() as u32)
    }
    fn company_now(&self, k: usize) -> [u32; NK] {
        let strong = self.mercs.posts[k].strong as u32;
        self.company_of(k).map(|n| if n == 0 { 0 } else { (n * strong / 100).max(1) })
    }
    /// What the captains of this village cost a day.
    pub fn captains_pay(&self) -> i32 { self.mercs.posts.iter().filter(|p| p.lord == ME).map(|p| p.wage).sum() }
    /// The least this village has to offer a captain.
    pub fn captain_least(&self, k: usize) -> i32 {
        let (p, d) = (&self.mercs.posts[k.min(CAPTAINS - 1)], &self.mercs.deals[k.min(CAPTAINS - 1)]);
        let asks = if d.grudge > 0 && self.tick < d.grudge + GRUDGE { WAGE[k] * 3 / 2 } else { WAGE[k] };
        if p.lord == NOBODY { asks } else { beats(p.wage.max(p.bid)).max(asks) }
    }
    /// Whether the village can offer captain `k` `wage` a day: 0 yes, -2 they do not look for work yet, -3 he serves it already and nobody offers more, -4 its own offer is the highest, -5 two
    /// captains are enough, -6 there is no gold for three days, -7 he wants nothing to do with it, -8 too little.
    pub fn captain_refusal(&self, k: usize, wage: i32) -> i32 {
        let Some(p) = self.mercs.posts.get(k) else { return -1 };
        if !self.captains_open() { return -2; }
        if p.lord == ME && p.bidder == NOBODY { return -3; }
        if p.bidder == ME { return -4; }
        if self.tick < self.mercs.deals[k].grudge { return -7; }
        if p.lord != ME && self.mercs.posts.iter().filter(|p| p.lord == ME || p.bidder == ME).count() >= MOST { return -5; }
        if wage < self.captain_least(k) || wage > DEAREST { return -8; }
        if self.stock[GD as usize] < wage * 3 { return -6; }
        0
    }
    fn captain_offer(&mut self, k: usize, wage: i32) -> i32 {
        let no = self.captain_refusal(k, wage); if no != 0 { return no; }
        let p = &mut self.mercs.posts[k];
        if p.lord == ME {
            (p.wage, p.bidder, p.bid) = (wage, NOBODY, 0);
            self.mercs.kept = self.mercs.kept.saturating_add(1); self.push_event(EV_CAPTAIN, CA_KEPT, k as i32);
        } else if p.lord == NOBODY { self.captain_joins(k, wage); }
        else { (p.bidder, p.bid, p.at) = (ME, wage, self.tick); }
        0
    }
    /// He comes with his men; the first day is paid at once.
    fn captain_joins(&mut self, k: usize, wage: i32) {
        self.captain_paid(wage);
        self.mercs.deals[k].men = self.company_now(k); self.mercs.deals[k].owed = 0;
        for (n, men) in self.army.iter_mut().zip(self.mercs.deals[k].men) { *n = n.saturating_add(men).min(ARMY_MAX); }
        let p = &mut self.mercs.posts[k];
        if p.lord != NOBODY { self.mercs.won_over = self.mercs.won_over.saturating_add(1); }
        *p = Post { lord: ME, wage, since: self.tick, bidder: NOBODY, bid: 0, at: self.tick, strong: p.strong };
        self.mercs.hired = self.mercs.hired.saturating_add(1);
        self.push_event(EV_CAPTAIN, CA_JOINED, k as i32);
    }
    fn captain_paid(&mut self, gold: i32) { self.stock[GD as usize] -= gold; let c = self.ledger.extra(ledger::EX_MERCHANTS); self.ledger.note(c, GD as usize, -gold); }

    /// How many soldiers of each kind serve under captains: they have their wage from him, not from the village.
    pub fn hired_men(&self) -> [u32; NK] { std::array::from_fn(|u| self.mercs.deals.iter().map(|d| d.men[u]).sum()) }
    /// The village's soldiers of each kind, wherever they are.
    fn soldiers_all(&self) -> [u32; NK] {
        let mut all: [u32; NK] = std::array::from_fn(|k| self.army[k] + self.away[k]);
        for units in self.dets.iter().filter(|d| d.ally == 0).map(|d| &d.units).chain(self.wilds.shafts.iter().map(|s| &s.garrison)).chain(self.shires_held.iter().map(|h| &h.garrison)) { for k in 0..NK { all[k] += units[k]; } }
        all[0] += self.caravans.iter().map(|c| c.escort).sum::<u32>();
        all[1] += self.buildings.iter().filter(|b| matches!(b.kind, TOWER | KEEP | WALL)).map(|b| b.garrison as u32).sum::<u32>();
        all
    }
    /// So many of each kind fell in a battle, out of `among`: the captains' men had their share of it.
    pub(crate) fn captains_fell(&mut self, fell: &[u32; NK], among: &[u32; NK]) {
        let m = &mut self.mercs;
        for u in 0..NK {
            if fell[u] == 0 || among[u] == 0 { continue; }
            for n in m.deals.iter_mut().map(|d| &mut d.men[u]).chain([&mut m.leaving[u]]) { *n -= ((*n as u64 * fell[u] as u64).div_ceil(among[u] as u64) as u32).min(*n); }
        }
    }
    /// The soldiers who are in the village or in the field, of each kind.
    pub(crate) fn soldiers_near(&self) -> [u32; NK] { std::array::from_fn(|k| self.army[k] + self.dets.iter().filter(|d| d.ally == 0).map(|d| d.units[k]).sum::<u32>()) }
    /// An army that was before another village comes back with `survivors`.
    pub(crate) fn captains_come_home(&mut self, sent: &[u32; NK], survivors: &[u32]) {
        let fell = std::array::from_fn(|k| sent[k].saturating_sub(survivors.get(k).copied().unwrap_or(0)));
        let among = std::array::from_fn(|k| self.army[k].saturating_add(self.away[k]).max(sent[k]));
        self.captains_fell(&fell, &among);
    }
    /// What the Boar's men carry home from a raid.
    pub(crate) fn captains_loot(&self, n: i32) -> i32 { if self.has_captain(BOAR) { (n as i64 * LOOT_PCT as i64 / 100) as i32 } else { n } }
    /// How far the drill of soldiers of kind `k` gets with the Genoese to teach them, and the building of engines with Griet.
    pub(crate) fn captains_drill(&self, k: usize, share: u32) -> u32 {
        if k >= 4 { share * if self.has_captain(GRIET) { 2 } else { 1 } }
        else if self.has_captain(GENOA) { let much = share * DRILL_PCT; much / 100 + u32::from(self.tick % 2 == 0 && much % 100 > 0) }
        else { share }
    }
    pub(crate) fn captains_march(&self) -> f32 { if self.has_captain(FERRAN) { MARCH } else { 1.0 } }
    /// Nobody has more men than there are soldiers, and those whose captain has left go home.
    fn captains_muster(&mut self) {
        let m = &self.mercs; if m.leaving == [0; NK] && !m.posts.iter().any(|p| p.lord == ME) { return; }
        for u in 0..NK {
            let back = self.mercs.leaving[u].saturating_sub(self.away[u]);
            if back > 0 { self.army[u] -= back.min(self.army[u]); self.mercs.leaving[u] -= back; self.vets[u] = self.vets[u].min(self.army[u]); }
        }
        let all = self.soldiers_all();
        for u in 0..NK {
            let mut there = all[u] - self.mercs.leaving[u].min(all[u]);
            for d in &mut self.mercs.deals { d.men[u] = d.men[u].min(there); there -= d.men[u]; }
        }
        for k in 0..CAPTAINS {
            if self.has_captain(k) && self.mercs.deals[k].men == [0; NK] { self.captain_goes(k, NOBODY, 0); self.push_event(EV_CAPTAIN, CA_FALLEN, k as i32); }
        }
    }
    /// He leaves with those of his men who are left, for another lord or for the fortress. (Those who hold a tower, a shaft or a territory have settled there, and stay.)
    fn captain_goes(&mut self, k: usize, lord: i32, wage: i32) {
        let men = std::mem::take(&mut self.mercs.deals[k].men); self.mercs.deals[k].owed = 0;
        let mut found = 0;
        for u in 0..NK {
            let mut left = men[u];
            let n = left.min(self.army[u]); self.army[u] -= n; left -= n; self.vets[u] = self.vets[u].min(self.army[u]);
            for d in self.dets.iter_mut().filter(|d| d.ally == 0) { let n = left.min(d.units[u]); if n > 0 { d.units[u] -= n; left -= n; d.grp.clear(); } }
            let n = left.min(self.away[u].saturating_sub(self.mercs.leaving[u])); self.mercs.leaving[u] += n; left -= n;
            found += men[u] - left;
        }
        self.dets.retain(|d| d.units.iter().sum::<u32>() > 0);
        let whole = self.company_of(k).iter().sum::<u32>().max(1);
        self.mercs.posts[k] = Post { lord, wage, since: self.tick, bidder: NOBODY, bid: 0, at: self.tick, strong: (found * 100 / whole).clamp(20, 100) as u8 };
    }

    /// An order of the lord: 1 offers captain `k` `wage` a day (or goes higher than who wants him), 2 sends him away. 0: done; what is below 0 says why not (see `captain_refusal`; -9: not while
    /// there is a fight).
    pub fn captain_act(&mut self, action: u8, k: i32, wage: i32) -> i32 {
        let Some(k) = usize::try_from(k).ok().filter(|&k| k < CAPTAINS) else { return -1 };
        match action {
            1 => self.captain_offer(k, wage),
            2 if self.battle.is_some() => -9,
            2 if self.has_captain(k) => { self.captain_goes(k, NOBODY, 0); 0 }
            2 if self.mercs.posts[k].bidder == ME => { let p = &mut self.mercs.posts[k]; (p.bidder, p.bid) = (NOBODY, 0); 0 }
            _ => -1,
        }
    }

    /// What another village, `tag`, has to do with the captains, from that village as it is now. (`mine` is how it calls this one.) Of two that offer the same, the one with the lower tag goes first.
    pub fn captains_from(&mut self, theirs: &World, tag: i32, mine: i32) {
        if tag <= 0 || tag == ME || !self.captains_open() { return; }
        for (k, p) in theirs.mercs.posts.iter().enumerate() {
            if p.lord == ME { self.captain_heard(k, tag, p.wage, true, p.strong, tag < mine); continue; }
            let own = self.mercs.posts[k];
            if own.lord == tag {
                // he has left that village: for another one, or for the fortress
                if p.lord > 0 && p.lord != ME && p.lord != mine { self.mercs.posts[k] = Post { lord: p.lord, wage: p.wage, since: self.tick, ..own }; } else { self.captain_let_go(k, tag); }
            }
            if p.bidder == ME { self.captain_heard(k, tag, p.bid, false, 100, tag < mine); }
            else if own.bidder == tag { self.captain_let_go(k, tag); }
        }
    }
    /// What another village says about captain `k`: it has him (`holds`), or offers him `wage` a day. `strong` is how many of his men are left there; `first` if it goes before this one when both pay
    /// the same. Whether that changed anything here.
    fn captain_heard(&mut self, k: usize, tag: i32, wage: i32, holds: bool, strong: u8, first: bool) -> bool {
        if k >= CAPTAINS || !(WAGE[k]..=DEAREST).contains(&wage) { return false; }
        let (tick, p) = (self.tick, self.mercs.posts[k]);
        let more = |than: i32| wage > than || wage == than && first;
        if holds && p.lord == ME {
            // both hired him at the same moment, or he waited here long enough for a better offer: he goes
            let waited = p.bidder == tag && tick + 2 * AT_ONCE >= p.at + ANSWER;
            if (tick <= p.since + AT_ONCE || waited) && more(p.wage) {
                if self.battle.is_some() { return false; }
                self.captain_goes(k, tag, wage); self.push_event(EV_CAPTAIN, CA_LOST, k as i32); return true;
            }
            // else it is an offer like any other, and this village can still go higher
            if p.bidder == tag && p.bid >= wage || !more(p.wage) || wage < p.bid { return false; }
            let q = &mut self.mercs.posts[k]; (q.bidder, q.bid, q.at) = (tag, wage, if p.bidder == tag { p.at } else { tick });
            if p.bidder != tag { self.push_event(EV_CAPTAIN, CA_OFFER, k as i32); }
            return true;
        }
        if holds {
            if p.lord == tag && p.wage == wage { self.mercs.posts[k].strong = strong.min(100); return false; }
            if p.lord != NOBODY && p.lord != tag && wage < p.wage { return false; }
            // (an offer of this village that is too low now is off)
            let stands = p.bidder != NOBODY && p.bidder != tag && p.bid >= beats(wage);
            self.mercs.posts[k] = Post { lord: tag, wage, since: tick, strong: strong.min(100), ..if stands { p } else { Post::default() } };
            if p.bidder == ME && !stands { self.push_event(EV_CAPTAIN, CA_BEATEN, k as i32); }
            return true;
        }
        // an offer counts when it beats what is known; the same offer twice changes nothing
        if p.lord == NOBODY || p.lord == tag || wage < beats(p.wage) || p.bidder == tag && wage <= p.bid || p.bidder != NOBODY && !more(p.bid) { return false; }
        let q = &mut self.mercs.posts[k]; (q.bidder, q.bid, q.at) = (tag, wage, tick);
        if p.lord == ME { self.push_event(EV_CAPTAIN, CA_OFFER, k as i32); }
        if p.bidder == ME { self.push_event(EV_CAPTAIN, CA_BEATEN, k as i32); }
        true
    }
    /// Another village has nothing to do with captain `k` any more, or is gone.
    pub fn captain_let_go(&mut self, k: usize, tag: i32) {
        let tick = self.tick;
        let Some(p) = self.mercs.posts.get_mut(k).filter(|_| tag > 0 && tag != ME) else { return };
        if p.bidder == tag { (p.bidder, p.bid) = (NOBODY, 0); }
        if p.lord == tag {
            // (whoever still wants him has him)
            let at = if p.bidder == ME { tick.saturating_sub(ANSWER) } else { p.at };
            *p = Post { lord: NOBODY, wage: 0, since: tick, at, ..*p };
        }
    }
    /// What a computer lord would pay captain `k` a day at most.
    pub fn captain_purse(&self, k: usize) -> i32 {
        let keen = 90 + (terrain::h01(self.seed ^ 0xCA97, self.ox.wrapping_add(k as i32 * 977), self.oy) * 160.0) as i32;
        (WAGE[k.min(CAPTAINS - 1)] * keen / 100).min(self.stock[GD as usize] / 12)
    }

    pub(crate) fn captains_happy(&self) -> i32 { -(self.mercs.posts.iter().enumerate().filter(|(k, p)| *k != WHITE && p.lord == ME).count() as i32) }
    /// What rough men in the streets do to happiness.
    pub fn captains_mood(&self) -> i32 { self.captains_happy() }
    pub(crate) fn captains_renown(&self) -> u32 { if self.has_captain(WHITE) { WHITE_RENOWN } else { 0 } }

    /// Every tick: who has fallen, whose offer is accepted, and in the morning the wages.
    pub(crate) fn captains_step(&mut self) {
        if !self.captains_open() { return; }
        if self.tick == OPEN_DAY * DAY { self.push_event(EV_CAPTAIN, CA_OPEN, 0); }
        if self.battle.is_some() { return; }
        self.captains_muster();
        for k in 0..CAPTAINS {
            let p = self.mercs.posts[k];
            if p.bidder == NOBODY || self.tick < p.at + ANSWER { continue; }
            if p.bidder != ME {
                if p.lord == ME { self.captain_goes(k, p.bidder, p.bid); self.push_event(EV_CAPTAIN, CA_LOST, k as i32); }
                else { self.mercs.posts[k] = Post { lord: p.bidder, wage: p.bid, since: self.tick, strong: p.strong, ..Post::default() }; }
            } else if self.stock[GD as usize] >= p.bid { self.captain_joins(k, p.bid); }
            else { let p = &mut self.mercs.posts[k]; (p.bidder, p.bid) = (NOBODY, 0); }
        }
        if self.tick % DAY != 0 { return; }
        for k in 0..CAPTAINS {
            let p = self.mercs.posts[k];
            // (new men come to a captain in his fortress)
            if p.lord == NOBODY { self.mercs.posts[k].strong = (p.strong + 10).min(100); }
            if p.lord != ME || self.tick < p.since + DAY / 2 { continue; }
            if self.stock[GD as usize] >= p.wage { self.captain_paid(p.wage); self.mercs.deals[k].owed = 0; continue; }
            if self.mercs.deals[k].owed == 0 { self.mercs.deals[k].owed = 1; self.push_event(EV_CAPTAIN, CA_UNPAID, k as i32); }
            else { self.captain_plunders(k); }
        }
    }
    fn captain_plunders(&mut self, k: usize) {
        self.mercs.cheated = self.mercs.cheated.saturating_add(1);
        self.mercs.deals[k].grudge = self.tick + GRUDGE;
        self.mercs.taken = [(0, 0); 3];
        let at_home = |men: [u32; NK]| -> u32 { (0..NK).map(|u| men[u].min(self.army[u])).sum() };
        let company = at_home(self.mercs.deals[k].men);
        let hired: u32 = self.mercs.deals.iter().map(|d| at_home(d.men)).sum();
        let loyal = self.army.iter().sum::<u32>().saturating_sub(hired);
        self.captain_goes(k, NOBODY, 0);
        if loyal >= 2 * company { self.push_event(EV_CAPTAIN, CA_DRIVEN, k as i32); return; }
        // what is worth most goes first
        let mut goods: Vec<(i32, usize)> = (0..N_RES).filter(|&r| self.stock[r] >= 10).map(|r| (self.stock[r].min(400) * PRICE[r], r)).collect();
        goods.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        for (slot, &(_, r)) in goods.iter().take(3).enumerate() {
            let n = (self.stock[r] * 18 / 100).clamp(1, 150);
            self.stock[r] -= n; self.mercs.taken[slot] = (r as u8, n);
            let c = self.ledger.extra(ledger::EX_MERCHANTS); self.ledger.note(c, r, -n);
        }
        let homes: Vec<usize> = (0..self.buildings.len()).filter(|&i| self.buildings[i].kind == HOUSE && self.buildings[i].hp > 0.0).collect();
        if !homes.is_empty() { let i = (terrain::h01(self.seed ^ self.tick, self.ox, k as i32) * homes.len() as f32) as usize; self.ignite(homes[i.min(homes.len() - 1)]); }
        self.cheer(-8, 4);
        self.push_event(EV_CAPTAIN, CA_PLUNDER, k as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn village() -> World {
        let mut w = World::new(1337, 0, 0); w.cheat(3, 0, 0); w.population = 60; w.stock = [400; N_RES]; w.stock[GD as usize] = 1000;
        w.tick = 12 * DAY + 1; w.take_events(); w
    }
    fn told(w: &mut World) -> Vec<(i32, i32)> { w.take_events().chunks(4).filter(|e| e[0] == EV_CAPTAIN).map(|e| (e[1], e[2])).collect() }
    fn same(w: &World) { let again = world_restore(&w.snapshot()).expect("a snapshot"); assert_eq!((again.mercs(), again.state_hash()), (w.mercs(), w.state_hash())); }
    fn pass(w: &mut World, ticks: u64) { for _ in 0..ticks { w.tick += 1; w.captains_step(); } }

    #[test]
    fn a_free_captain_comes_at_once_and_is_paid_every_morning() {
        let mut w = village(); let before = w.army;
        assert_eq!((w.captain_act(1, 9, 50), w.captain_act(1, 0, 3)), (-1, -8));
        assert_eq!(w.captain_act(1, BOAR as i32, 12), 0);
        assert_eq!(told(&mut w), [(CA_JOINED, 0)]);
        let men = w.mercs().deals[BOAR].men;
        assert_eq!(men, w.company_of(BOAR));
        for u in 0..NK { assert_eq!(w.army[u], before[u] + men[u]); }
        assert_eq!((w.stock[GD as usize], w.captains_pay(), w.captains_mood()), (988, 12, -1));
        assert_eq!(w.captain_act(1, BOAR as i32, 50), -3);
        same(&w);
        pass(&mut w, 3 * DAY);
        assert_eq!(w.stock[GD as usize], 988 - 36);
        // two are enough
        assert_eq!((w.captain_act(1, 1, 14), w.captain_act(1, 2, 28)), (0, -5));
        assert_eq!(w.captain_act(2, 0, 0), 0);
        assert!(!w.has_captain(BOAR) && w.army[2] == before[2], "his men went with him");
        assert_eq!(w.captain_act(1, 2, 28), 0);
        assert_eq!(w.captains_renown(), WHITE_RENOWN);
        same(&w);
        // and before the eighth day nobody looks for work
        let mut young = World::new(1337, 0, 0); young.stock[GD as usize] = 500;
        assert_eq!(young.captain_act(1, 0, 20), -2);
    }

    #[test]
    fn a_lord_who_does_not_pay_is_plundered_unless_his_own_men_are_many() {
        for own in [0u32, 80] {
            let mut w = village(); w.army = [own, 0, 0, 0, 0, 0];
            assert_eq!(w.captain_act(1, FERRAN as i32, 16), 0);
            w.stock[GD as usize] = 0; w.take_events();
            pass(&mut w, DAY);
            assert_eq!(told(&mut w), [(CA_UNPAID, FERRAN as i32)]);
            assert!(w.has_captain(FERRAN), "he waits a day");
            let goods: i32 = w.stock.iter().sum();
            pass(&mut w, DAY);
            assert_eq!(told(&mut w), [(if own == 0 { CA_PLUNDER } else { CA_DRIVEN }, FERRAN as i32)]);
            assert_eq!(w.army, [own, 0, 0, 0, 0, 0]);
            assert_eq!(goods - w.stock.iter().sum::<i32>(), if own == 0 { w.mercs().taken.iter().map(|t| t.1).sum() } else { 0 });
            assert!(own > 0 || w.mercs().taken[2].1 > 0);
            w.stock[GD as usize] = 500;
            assert_eq!(w.captain_act(1, FERRAN as i32, 100), -7, "he wants nothing to do with it");
            pass(&mut w, GRUDGE);
            assert_eq!(w.captain_least(FERRAN), 24, "and then he asks more");
            same(&w);
        }
        // paid late is paid
        let mut w = village(); w.captain_act(1, 0, 12); w.stock[GD as usize] = 0;
        pass(&mut w, DAY); w.stock[GD as usize] = 100; pass(&mut w, DAY);
        assert!(w.has_captain(0) && w.mercs().deals[0].owed == 0);
    }

    /// Two villages that hear of each other, as `a` 7 and `b` 9.
    fn talk(a: &mut World, b: &mut World) { let was = a.clone(); a.captains_from(b, 9, 7); b.captains_from(&was, 7, 9); }

    #[test]
    fn whoever_offers_more_gets_him_unless_his_lord_goes_higher_in_time() {
        let (mut a, mut b) = (village(), village());
        a.captain_act(1, 1, 14); talk(&mut a, &mut b); a.take_events();
        assert_eq!((b.mercs().posts[1].lord, b.mercs().posts[1].wage, b.captain_least(1)), (7, 14, 16));
        assert_eq!((b.captain_act(1, 1, 15), b.captain_act(1, 1, 16), b.captain_act(1, 1, 90)), (-8, 0, -4));
        talk(&mut a, &mut b); talk(&mut a, &mut b);
        assert_eq!(told(&mut a), [(CA_OFFER, 1)]);
        for w in [&mut a, &mut b] { pass(w, ANSWER / 2); }
        assert_eq!(a.captain_act(1, 1, 17), -8);
        assert_eq!(a.captain_act(1, 1, a.captain_least(1)), 0);
        assert_eq!((told(&mut a), a.mercs().kept), (vec![(CA_KEPT, 1)], 1));
        talk(&mut a, &mut b);
        assert_eq!(told(&mut b), [(CA_BEATEN, 1)]);
        for w in [&mut a, &mut b] { pass(w, ANSWER); }
        assert!(a.has_captain(1) && !b.has_captain(1));
        // the second time nobody answers
        let archers = a.army[1];
        assert_eq!(b.captain_act(1, 1, 40), 0); talk(&mut a, &mut b); same(&a); same(&b); a.take_events();
        for _ in 0..ANSWER / 10 + 1 { pass(&mut a, 10); pass(&mut b, 10); talk(&mut a, &mut b); }
        assert_eq!((told(&mut a), told(&mut b)), (vec![(CA_LOST, 1)], vec![(CA_JOINED, 1)]));
        assert_eq!((a.mercs().posts[1].lord, b.mercs().posts[1].lord, b.mercs().won_over), (9, ME, 1));
        assert_eq!(a.army[1], archers - a.company_of(1)[1]);
        // sent away, he is free for everybody
        b.captain_act(2, 1, 0); talk(&mut a, &mut b);
        assert_eq!((a.mercs().posts[1].lord, a.captain_least(1)), (NOBODY, 14));
    }

    #[test]
    fn never_do_two_villages_keep_the_same_captain() {
        // both hire him at the same moment: the higher wage has him, and else the first
        for (one, two, first) in [(12, 20, false), (20, 12, true), (12, 12, true)] {
            let (mut a, mut b) = (village(), village());
            a.captain_act(1, 0, one); b.captain_act(1, 0, two);
            for _ in 0..3 { talk(&mut a, &mut b); }
            assert_eq!((a.has_captain(0), b.has_captain(0)), (first, !first), "{one} against {two}");
        }
        // one was away for days, and meanwhile another village has hired him: that is an offer, which can be answered
        for answers in [false, true] {
            let (mut a, mut b) = (village(), village());
            a.captain_act(1, 2, 28); pass(&mut a, 3 * DAY);
            b.captain_act(1, 2, 40); pass(&mut b, DAY);
            talk(&mut a, &mut b);
            assert!(a.has_captain(2) && a.mercs().posts[2].bidder == 9);
            if answers { assert_eq!(a.captain_act(1, 2, a.captain_least(2)), 0); }
            for _ in 0..2 * ANSWER / 10 { pass(&mut a, 10); pass(&mut b, 10); talk(&mut a, &mut b); }
            assert_eq!((a.has_captain(2), b.has_captain(2)), (answers, !answers));
        }
        // three villages, each with a mind of its own
        let mut all = [village(), village(), village()]; const TAGS: [i32; 3] = [11, 12, 13];
        let mut roll = 7u64;
        for step in 0..3000 {
            roll = roll.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            let (who, k, much) = ((roll >> 33) as usize % 3, (roll >> 40) as i32 % 5, (roll >> 48) as i32 % 9);
            for w in &mut all { w.stock[GD as usize] = 5000; pass(w, 5); }
            if step < 2800 { let w = &mut all[who]; let wage = w.captain_least(k as usize) + much; if much == 0 { w.captain_act(2, k, 0); } else if wage < 300 { w.captain_act(1, k, wage); } }
            for i in 0..3 { for j in 0..3 { if i != j { let theirs = all[j].clone(); all[i].captains_from(&theirs, TAGS[j], TAGS[i]); } } }
        }
        for k in 0..CAPTAINS {
            let lords: Vec<usize> = (0..3).filter(|&i| all[i].has_captain(k)).collect();
            assert!(lords.len() <= 1, "captain {k} serves {lords:?}");
            for (i, w) in all.iter().enumerate() { let known = w.mercs().posts[k].lord; assert_eq!(known, match lords.first() { None => NOBODY, Some(&j) if j == i => ME, Some(&j) => TAGS[j] }, "what {i} knows of captain {k}"); }
        }
        // nonsense changes nothing
        let mut w = village(); w.captain_act(1, 2, 28);
        assert!(!w.captain_heard(2, 77, 5000, false, 100, true) && !w.captain_heard(9, 77, 100, true, 100, true) && !w.captain_heard(2, 77, 3, true, 100, true));
        let other = w.clone(); w.captains_from(&other, -3, 5); w.captains_from(&other, ME, 5);
        assert!(w.has_captain(2) && w.mercs().posts[2].bidder == NOBODY);
    }

    #[test]
    fn his_men_fall_with_the_others_and_none_come_out_of_nothing() {
        let mut w = village(); w.army = [20, 0, 0, 0, 0, 0];
        w.captain_act(1, BOAR as i32, 12); w.take_events();
        let men = w.mercs().deals[BOAR].men; assert_eq!(w.hired_men(), men);
        let own = w.army[0] - men[0];
        w.captains_fell(&[10, 0, 0, 0, 0, 0], &w.army.clone()); w.army[0] -= 10; pass(&mut w, 1);
        let left = w.mercs().deals[BOAR].men;
        assert_eq!(men[0] - left[0], (10 * men[0]).div_ceil(own + men[0]));
        // sent out they still count, and come back as his; when he leaves meanwhile, they follow him later
        assert!(w.send_army(&[left[0], 0, 0, 0, 0, 0])); pass(&mut w, 1);
        assert_eq!(w.mercs().deals[BOAR].men, left);
        w.army = [0; NK]; w.captain_act(2, 0, 0);
        assert_eq!(w.mercs().leaving[0], left[0]); same(&w);
        w.return_army(&[left[0] - 2, 0, 0, 0, 0, 0], &[]); pass(&mut w, 1);
        assert_eq!((w.army[0], w.mercs().leaving), (0, [0; NK]));
        // none are left
        w.captain_act(1, BOAR as i32, 12); w.take_events(); w.army = [0; NK]; pass(&mut w, 1);
        assert_eq!(told(&mut w), [(CA_FALLEN, 0)]);
        assert!(!w.has_captain(BOAR) && w.mercs().posts[0].strong == 20);
        same(&w);
        for turn in 0..200 { let n = turn as u32 % 23; w.army = [n, 3, n / 2, 1, 0, 0]; w.captain_act(1, turn % 5, 200); w.stock[GD as usize] = 900; w.army[turn as usize % 3] /= 2; pass(&mut w, 40);
            for u in 0..NK { assert!(w.hired_men()[u] <= w.soldiers_all()[u], "{turn}: {:?} of {:?}", w.mercs().deals, w.soldiers_all()); } }
    }

    #[test]
    fn computer_lords_hire_and_never_forget_to_pay() {
        let mut hired = 0;
        for tag in 1..=9 {
            let mut w = village(); w.army = [6, 4, 0, 0, 0, 0];
            let mut ai = crate::ai::Ai::new(1337 + tag as u64, tag as u32, tag as u32, tag);
            for step in 0..60 * DAY / 20 {
                pass(&mut w, 20); ai.keep_captains(&mut w);
                // (good days and lean ones)
                if step % 12 == 0 { w.stock[GD as usize] = if step / 360 % 2 == 0 { 600 } else { w.stock[GD as usize].min(70) }; }
            }
            hired += w.mercs().hired;
            assert_eq!(w.mercs().cheated, 0, "lord {tag} did not pay");
            assert!(w.mercs().posts.iter().filter(|p| p.lord == ME).count() <= 1);
        }
        assert!(hired >= 9, "only {hired} captains in sixty days with nine lords");
    }

    #[test]
    fn what_he_is_good_at_helps_the_village() {
        // the Boar's raids bring more
        let loot = |boar: bool| { let mut w = village(); if boar { w.captain_act(1, 0, 12); } w.army[0] = 20; w.send_army(&[10, 0, 0, 0, 0, 0]); let had = w.stock[W as usize]; let mut l = [0; N_RES]; l[W as usize] = 40; w.return_army(&[10, 0, 0, 0, 0, 0], &l); w.stock[W as usize] - had };
        assert_eq!((loot(false), loot(true)), (40, 60));
        // the men of the mountains march faster
        let speed = |k: Option<usize>| { let mut w = village(); if let Some(k) = k { w.captain_act(1, k as i32, 30); } w.march_speed(&[1, 0, 0, 0, 0, 0]) };
        assert!((speed(Some(FERRAN)) / speed(None) - MARCH).abs() < 1e-3 && speed(Some(BOAR)) == speed(None));
        // the Genoese drill, and Griet builds engines
        let trained = |k: Option<usize>, kind: usize| { let mut w = village(); w.place(BARRACKS, 14, 0, 0); let i = w.buildings.iter().position(|b| b.kind == BARRACKS).unwrap(); w.buildings[i].tier = 3; w.buildings[i].staff = 1;
            if let Some(k) = k { w.captain_act(1, k as i32, 30); } w.army = [0; NK]; w.queue[kind] = 5000; for _ in 0..600 { w.tick += 1; w.training_step(); } w.army[kind] };
        for (kind, k, pct) in [(0, GENOA, 150), (4, GRIET, 200)] {
            let (alone, with) = (trained(None, kind), trained(Some(k), kind));
            assert!(alone > 0 && (with * 100 / alone).abs_diff(pct) <= 25, "{with} instead of {alone}");
        }
        assert_eq!(trained(Some(GRIET), 0), trained(None, 0));
        // his men are paid by him
        let mut w = village(); w.army = [0; NK]; w.captain_act(1, 1, 14);
        assert_eq!(w.wages().2, 0); w.army[0] += 10; assert!(w.wages().2 > 0);
    }
}
