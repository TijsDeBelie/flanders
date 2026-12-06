//! Opinion with reasons, honour and defiance: phase 1 of the feudal realm (docs/FEUDAL-PLAN.md 3.2, 3.5 "Breaking the bond").
//!
//! The rules, in one place (every peer runs them identically: they depend only on this world's own state and the commands its owner signed):
//! * How another village and this one stand (`relation`) is no longer one number but the sum of **opinion modifiers**, each with a reason (`Opinion`), clamped to -100..100.
//!   There is at most one modifier per village and reason: a new gift adds to the gift modifier (up to its cap), a new attack renews the attack modifier.
//!   Some modifiers fade towards nothing as the old number did (gifts, trade, old feelings, war: positive 1 every 3 days, negative 1 every 2), others last a fixed time
//!   (`until`), and two are worked out when asked and never stored: being married into each other's house (+25, and the old floor of 20 while the marriage holds),
//!   and the other village's honour ((honour - 50) / 5), which only the page knows (it reads it off its copy of that village) and passes in (`relation_with_honour`).
//! * **Honour** (0..100, 50 at the start) belongs to the village: war without defiance costs 25, a defiance of a village that did us no wrong 10. Below 50 it comes back
//!   1 point every 10 days.
//! * **Defiance** is a journey (`JK_DEFY`). When the herald arrives it ends every treaty and the marriage with that village and is remembered (`defied`). A war that
//!   arrives at least `DEFY_DAYS` and less than `DEFY_LASTS` days after a defiance against the same village, or against a village that wronged us (attacked us, defied us,
//!   made war on us without defiance, all within their modifiers' time), is lawful; any other war is **war without defiance**: honour -25, and the target, when it hears of
//!   it, holds it against us for 120 days (-50).
//! * The other side learns of a defiance or a declaration through its own command (`hear`, the `heard` op of the page), so nothing of one village's world is ever changed
//!   by another's.
use super::*;

/// One reason another village feels the way it does about this one. `until` 0: no end date (it fades, or lasts while its cause does).
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Opinion { pub tag: i32, pub reason: u8, pub value: i16, pub until: u64 }

/// Old feelings and other dealings (what the relation was before it had reasons, and anything else): fades.
pub const OP_OLD: u8 = 0;
/// Gifts and envoys: +8 an envoy, a caravan of gifts by its worth, up to `GIFT_CAP`; fades.
pub const OP_GIFT: u8 = 1;
/// Honest trade: +2 a caravan settled, up to `TRADE_CAP`; fades.
pub const OP_TRADE: u8 = 2;
/// Married into our house: +25 while the marriage holds (worked out, not stored).
pub const OP_MARRIED: u8 = 3;
/// They attacked us: -40 for 60 days.
pub const OP_ATTACKED: u8 = 4;
/// They defied us: -20 for 60 days.
pub const OP_DEFIED: u8 = 5;
/// We defied them: -20 for 60 days.
pub const OP_WE_DEFIED: u8 = 6;
/// They made war on us without defiance: -50 for 120 days.
pub const OP_TREACHERY: u8 = 7;
/// We heard they made war on someone else without defiance: -15 for 120 days.
pub const OP_HEARD: u8 = 8;
/// War between us (declared by either side): fades like old feelings.
pub const OP_WAR: u8 = 9;
/// Their honour: (honour - 50) / 5 (worked out from what the page knows of them, never stored).
pub const OP_HONOUR: u8 = 10;
// The Crown's reasons (tag `crown::CROWN`, see crown.rs):
/// A tenant-in-chief of the Crown: +15 while the bond holds (worked out, not stored).
pub const OP_FEALTY: u8 = 11;
/// Tribute paid on time: +10 for 30 days.
pub const OP_TRIBUTE_PAID: u8 = 12;
/// Tribute overdue: a loss that grows with each day it is late (1, 2, ... 5 a day, down to -60); fades once paid.
pub const OP_TRIBUTE_LATE: u8 = 13;
/// A summons answered: +10 for 30 days with soldiers, +5 with scutage.
pub const OP_SUMMONS_ANSWERED: u8 = 14;
/// A summons refused: -30 for 90 days (a broken oath).
pub const OP_SUMMONS_REFUSED: u8 = 15;
/// An aid paid: +8 for 30 days.
pub const OP_AID_PAID: u8 = 16;
/// An aid refused: -20 for 60 days.
pub const OP_AID_REFUSED: u8 = 17;
/// The royal progress was feasted: +20 for 30 days (a good feast) or -10 (a poor one).
pub const OP_FEAST: u8 = 18;
/// The king was turned away: -40 for 120 days.
pub const OP_TURNED_AWAY: u8 = 19;
/// A licence to crenellate bought or traded for: +5 for 30 days.
pub const OP_LICENCE: u8 = 20;
/// Crown suspicion: -2 a day while stone walls, stone towers or a keep stand without a licence (down to -40); it eases 1 a day once they are licensed or gone.
pub const OP_SUSPICION: u8 = 21;
pub const N_REASONS: u8 = 22;

pub const GIFT_CAP: i32 = 30;
pub const TRADE_CAP: i32 = 20;
pub const MARRIED_BONUS: i32 = 25;
/// While married the relation never falls below this.
pub const MARRIED_FLOOR: i32 = 20;
/// Most opinion modifiers a village keeps (the weakest goes when a stronger one comes and the list is full).
pub const MAX_OPINIONS: usize = 256;
/// How many defiances and wars a village remembers.
pub const MAX_DEFIED: usize = 32;
pub const MAX_WARS: usize = 32;

pub const HONOUR_START: i32 = 50;
pub const HONOUR_WAR_WITHOUT_DEFIANCE: i32 = 25;
pub const HONOUR_UNJUST_DEFIANCE: i32 = 10;
/// Honour below `HONOUR_START` comes back one point every this many days.
pub const HONOUR_RECOVER_DAYS: u64 = 10;
/// A war is lawful from this many days after the defiance arrived (a day is `DAY` ticks; the heralds themselves take a day or two on the road)...
pub const DEFY_DAYS: u64 = 1;
/// ...until this many days after it.
pub const DEFY_LASTS: u64 = 30;
/// How long a war is remembered in `wars`.
pub const WAR_MEMORY_DAYS: u64 = 120;

/// What `hear` is told of: a defiance (`JK_DEFY`), a declaration of war (`JK_WAR`), an envoy (`JK_ENVOY`), a wedding (`JK_MARRIAGE`), or news of a war without
/// defiance someone else made (`HEAR_TREACHERY`).
pub const HEAR_TREACHERY: u8 = 8;

/// The value and the length in days of the modifiers that last a fixed time.
fn timed(reason: u8) -> Option<(i32, u64)> {
    match reason {
        OP_ATTACKED => Some((-40, 60)), OP_DEFIED | OP_WE_DEFIED => Some((-20, 60)), OP_TREACHERY => Some((-50, 120)), OP_HEARD => Some((-15, 120)),
        OP_TRIBUTE_PAID => Some((10, 30)), OP_SUMMONS_REFUSED => Some((-30, 90)), OP_AID_PAID => Some((8, 30)), OP_AID_REFUSED => Some((-20, 60)), OP_TURNED_AWAY => Some((-40, 120)), OP_LICENCE => Some((5, 30)),
        _ => None,
    }
}
/// Modifiers that fade towards nothing day by day.
fn fades(reason: u8) -> bool { matches!(reason, OP_OLD | OP_GIFT | OP_TRADE | OP_WAR | OP_TRIBUTE_LATE) }
/// Modifiers that are worked out when asked, never stored.
pub(crate) fn worked_out(reason: u8) -> bool { matches!(reason, OP_MARRIED | OP_HONOUR | OP_FEALTY) }
/// The most a stacking modifier can reach either way.
/// (War reaches -200, so that a declaration brings even a devoted village down to -80: the old `-80 - max(r, 0)`.)
fn cap(reason: u8) -> (i32, i32) { match reason { OP_GIFT => (-100, GIFT_CAP), OP_TRADE => (-100, TRADE_CAP), OP_WAR => (-200, 100), OP_TRIBUTE_LATE => (-60, 0), OP_SUSPICION => (-40, 0), _ => (-100, 100) } }

/// What a village's honour adds to how others feel about it: (honour - 50) / 5, so -10..10.
#[wasm_bindgen]
pub fn honour_opinion(honour: i32) -> i32 { (honour.clamp(0, 100) - HONOUR_START) / 5 }

impl World {
    /// Add `delta` to the modifier of this reason for this village (a timed reason is renewed at its full value and length instead).
    pub(crate) fn opinion_add(&mut self, tag: i32, reason: u8, delta: i32) {
        if tag == 0 || reason >= N_REASONS || worked_out(reason) { return; }
        let now = self.tick;
        let (value, until) = match timed(reason) {
            Some((v, days)) => (v, now + days * DAY),
            None => {
                let (lo, hi) = cap(reason);
                let old = self.opinions.iter().find(|o| o.tag == tag && o.reason == reason).map_or(0, |o| o.value as i32);
                (old.saturating_add(delta).clamp(lo.min(old), hi.max(old)), 0)   // (a stack beyond its cap from before stays, but grows no further)
            }
        };
        self.opinion_put(tag, reason, value, until);
    }
    /// Set the modifier of this reason for this village to `value` for `days` days (a timed reason whose value depends on the deed: a feast, a summons answered).
    pub(crate) fn opinion_set(&mut self, tag: i32, reason: u8, value: i32, days: u64) {
        if tag == 0 || reason >= N_REASONS || worked_out(reason) { return; }
        let until = self.tick + days.max(1) * DAY;
        self.opinion_put(tag, reason, value.clamp(-100, 100), until);
    }
    fn opinion_put(&mut self, tag: i32, reason: u8, value: i32, until: u64) {
        if let Some(o) = self.opinions.iter_mut().find(|o| o.tag == tag && o.reason == reason) {
            o.value = value as i16; o.until = until;
        } else if value != 0 {
            if self.opinions.len() >= MAX_OPINIONS {
                // full: the weakest modifier makes way for a stronger one (the first of equals, so every peer drops the same)
                let (wi, weakest) = self.opinions.iter().enumerate().map(|(i, o)| (i, (o.value as i32).abs())).min_by_key(|&(i, a)| (a, i)).expect("the list is full");
                if weakest >= value.abs() { return; }
                self.opinions.remove(wi);
            }
            self.opinions.push(Opinion { tag, reason, value: value as i16, until });
        }
        self.opinions.retain(|o| o.value != 0);
    }
    fn opinion_in_force(&self, o: &Opinion) -> bool { o.until == 0 || o.until > self.tick }
    /// The modifiers of this village that are in force, stored and worked out (married), in a fixed order.
    fn opinions_of(&self, tag: i32) -> Vec<(u8, i32, u64)> {
        let mut v: Vec<(u8, i32, u64)> = self.opinions.iter().filter(|o| o.tag == tag && self.opinion_in_force(o)).map(|o| (o.reason, o.value as i32, o.until)).collect();
        if self.married.contains(&tag) { v.push((OP_MARRIED, MARRIED_BONUS, 0)); }
        if tag == crate::crown::CROWN {   // the Crown: our fealty, and our honour (this village's own, so it can be worked out here)
            v.push((OP_FEALTY, crate::crown::FEALTY_BONUS, 0));
            let h = honour_opinion(self.honour); if h != 0 { v.push((OP_HONOUR, h, 0)); }
        }
        v
    }
    fn relation_sum(&self, tag: i32, extra: i32) -> i32 {
        if tag == 0 { return 0; }
        let sum: i32 = self.opinions_of(tag).iter().map(|m| m.1).sum::<i32>() + extra;
        let floor = if self.married.contains(&tag) { MARRIED_FLOOR } else { -100 };
        sum.clamp(floor, 100)
    }
    /// Has this village wronged us lately (attacked us, defied us, made war on us without defiance, within those modifiers' time)? Then defying it costs no honour,
    /// and war on it is lawful.
    pub(crate) fn wronged_by(&self, tag: i32) -> bool {
        self.opinions.iter().any(|o| o.tag == tag && matches!(o.reason, OP_ATTACKED | OP_DEFIED | OP_TREACHERY) && self.opinion_in_force(o))
    }
    /// A defiance of ours against this village is in force for a war arriving now.
    fn defiance_in_force(&self, tag: i32) -> bool {
        let now = self.tick;
        self.defied.iter().any(|&(t, at)| t == tag && at + DEFY_DAYS * DAY <= now && now < at + DEFY_LASTS * DAY)
    }
    /// Our defiance reached that village: treaties and marriage end, and it costs honour unless they wronged us first.
    pub(crate) fn defiance_arrived(&mut self, tag: i32) {
        if tag == 0 { return; }
        let cost = if self.wronged_by(tag) { 0 } else { HONOUR_UNJUST_DEFIANCE };
        self.honour = (self.honour - cost).max(0);
        self.treaties.retain(|t| t.tag != tag); self.married.retain(|&m| m != tag);
        self.defied.retain(|d| d.0 != tag);
        if self.defied.len() >= MAX_DEFIED { self.defied.remove(0); }
        self.defied.push((tag, self.tick));
        self.opinion_add(tag, OP_WE_DEFIED, 0);
        self.push_event(EV_DIPLO, 4, cost);
    }
    /// Our declaration of war on this village takes effect: lawful after a defiance (or against a village that wronged us), otherwise war without defiance.
    /// Returns whether it was lawful.
    pub(crate) fn war_begins(&mut self, tag: i32) -> bool {
        let lawful = self.defiance_in_force(tag) || self.wronged_by(tag);
        if !lawful { self.honour = (self.honour - HONOUR_WAR_WITHOUT_DEFIANCE).max(0); self.push_event(EV_DIPLO, 5, HONOUR_WAR_WITHOUT_DEFIANCE); }
        if self.wars.len() >= MAX_WARS { self.wars.remove(0); }
        self.wars.push((tag, self.tick, lawful));
        lawful
    }
    /// The daily turn: timed modifiers run out, the fading ones fade (not with allies: they keep their feelings), honour comes back, old defiances and wars are forgotten.
    pub(crate) fn opinion_day(&mut self) {
        let now = self.tick; let day = now / DAY;
        let allies: Vec<i32> = self.treaties.iter().filter(|t| t.kind == TREATY_ALLIANCE).map(|t| t.tag).collect();
        for o in self.opinions.iter_mut() {
            if !fades(o.reason) || allies.contains(&o.tag) { continue; }
            if o.value > 0 && day % 3 == 0 { o.value -= 1; } else if o.value < 0 && day % 2 == 0 { o.value += 1; }
        }
        self.opinions.retain(|o| o.value != 0 && (o.until == 0 || o.until > now));
        if self.honour < HONOUR_START && day % HONOUR_RECOVER_DAYS == 0 { self.honour += 1; }
        self.defied.retain(|d| now < d.1 + DEFY_LASTS * DAY);
        self.wars.retain(|w| now < w.1 + WAR_MEMORY_DAYS * DAY);
    }
    /// Every village this world holds an opinion of, in the order first met.
    pub(crate) fn opinion_tags(&self) -> Vec<i32> {
        let mut tags: Vec<i32> = vec![];
        for o in &self.opinions { if !tags.contains(&o.tag) { tags.push(o.tag); } }
        tags
    }
    /// Saved before opinions had reasons: each old relation becomes one "old feelings" modifier that fades as the number did (less the marriage's bonus, which is
    /// now worked out, so the relation reads the same).
    pub(crate) fn convert_old_relations(&mut self) {
        for (tag, v) in std::mem::take(&mut self.old_relations) {
            let v = if self.married.contains(&tag) { v - MARRIED_BONUS } else { v };
            if tag != 0 && v != 0 && !self.opinions.iter().any(|o| o.tag == tag && o.reason == OP_OLD) && self.opinions.len() < MAX_OPINIONS {
                self.opinions.push(Opinion { tag, reason: OP_OLD, value: v.clamp(-100, 100) as i16, until: 0 });
            }
        }
    }
    /// The checks a restored snapshot's opinions, honour, defiances and wars must pass.
    pub(crate) fn feudal_valid(opinions: &[Opinion], honour: i32, defied: &[(i32, u64)], wars: &[(i32, u64, bool)]) -> bool {
        opinions.len() <= MAX_OPINIONS && (0..=100).contains(&honour) && defied.len() <= MAX_DEFIED && wars.len() <= MAX_WARS
            && opinions.iter().all(|o| o.tag != 0 && o.reason < N_REASONS && !worked_out(o.reason) && (if o.reason == OP_WAR { -200..=100 } else { -100..=100 }).contains(&o.value) && o.value != 0)
            && opinions.iter().enumerate().all(|(i, a)| !opinions[..i].iter().any(|b| b.tag == a.tag && b.reason == a.reason))
    }
}

#[wasm_bindgen]
impl World {
    /// How the village with this tag and this one stand, -100 (hostile) to 100 (devoted): the sum of the reasons (see `opinion_flat`).
    pub fn relation(&self, tag: i32) -> i32 { self.relation_sum(tag, 0) }
    /// The same, with what their honour adds when it is known (the page reads it off its copy of their village): for showing and for answering offers, never stored.
    pub fn relation_with_honour(&self, tag: i32, their_honour: i32) -> i32 { self.relation_sum(tag, honour_opinion(their_honour)) }
    /// Old feelings and other dealings (what callers without a reason of their own add). Kept for the tests, the replays and the computer's villages.
    pub fn rel_add(&mut self, tag: i32, delta: i32) { self.opinion_add(tag, OP_OLD, delta); }
    /// Why that village feels the way it does: [reason, value, days left (0: no end date)] each (reasons: OP_*; the honour term is not in it, see `honour_opinion`).
    pub fn opinion_flat(&self, tag: i32) -> Vec<i32> {
        self.opinions_of(tag).into_iter().flat_map(|(r, v, until)| [r as i32, v, if until == 0 { 0 } else { (until.saturating_sub(self.tick)).div_ceil(DAY) as i32 }]).collect()
    }
    /// The village's honour, 0..100 (50 at the start).
    pub fn honour(&self) -> i32 { self.honour }
    /// Would a war on this village that arrived now be lawful (a defiance in force, or they wronged us)? Otherwise it costs `HONOUR_WAR_WITHOUT_DEFIANCE`.
    pub fn war_lawful_now(&self, tag: i32) -> bool { self.defiance_in_force(tag) || self.wronged_by(tag) }
    /// Our defiances: [tag, tick it arrived] each.
    pub fn defied_flat(&self) -> Vec<i32> { self.defied.iter().flat_map(|&(t, at)| [t, at as i32]).collect() }
    /// Our wars of the last `WAR_MEMORY_DAYS` days: [tag, tick, lawful 0/1] each.
    pub fn war_record_flat(&self) -> Vec<i32> { self.wars.iter().flat_map(|&(t, at, l)| [t, at as i32, l as i32]).collect() }
    /// Was our latest war on this village lawful? -1 when we have not made war on it lately. (The other side reads this off its copy of our village when the herald arrives.)
    pub fn war_lawful(&self, tag: i32) -> i32 { self.wars.iter().rev().find(|w| w.0 == tag).map_or(-1, |w| w.2 as i32) }
    /// This village hears of something another village (tag) did that concerns it, through its own owner's command: `kind` JK_DEFY (they defied us: treaties and marriage
    /// end, -20), JK_WAR (they declared war: treaties and marriage end, the war's feelings, and -50 for 120 days when `lawful` is false), JK_ENVOY (their gifts), JK_MARRIAGE
    /// (the wedding binds), HEAR_TREACHERY (they made war on somebody else without defiance: -15). Returns 0, or -1 for nonsense.
    pub fn hear(&mut self, kind: u8, tag: i32, lawful: bool) -> i32 {
        if tag == 0 { return -1; }
        match kind {
            JK_DEFY => { self.treaties.retain(|t| t.tag != tag); self.married.retain(|&m| m != tag); self.opinion_add(tag, OP_DEFIED, 0); self.push_event(EV_DIPLO, 6, 0); }
            JK_WAR => {
                self.treaties.retain(|t| t.tag != tag); self.married.retain(|&m| m != tag);
                let r = self.relation(tag); self.opinion_add(tag, OP_WAR, -80 - r.max(0));
                if !lawful { self.opinion_add(tag, OP_TREACHERY, 0); }
                self.push_event(EV_DIPLO, 7, !lawful as i32);
            }
            JK_ENVOY => { self.opinion_add(tag, OP_GIFT, 8); self.push_event(EV_DIPLO, 0, 0); }
            JK_MARRIAGE => { if !self.married.contains(&tag) { self.married.push(tag); self.push_event(EV_DIPLO, 2, 0); } }
            HEAR_TREACHERY => { self.opinion_add(tag, OP_HEARD, 0); }
            _ => return -1,
        }
        0
    }
}
