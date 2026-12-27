//! Feudal agreements are local records. The client delivers only dispatches it has
//! seen arrive in its replica of the sender, then signs the recipient's receipt.
use super::*;

const LIMIT: usize = 64;
const TERM: u64 = 10 * DAY;
const MAX_DISPATCH_TRAVEL: u64 = 60 + (3000.0 / CARAVAN_SPEED) as u64;
const NEWS_SLOTS: usize = 8;
const NEWS_DEFIANCE: u8 = 32;
const NEWS_WAR: u8 = 33;
const NEWS_MARRIAGE: u8 = 34;

fn is_news(kind: u8) -> bool {
    matches!(kind, NEWS_DEFIANCE | NEWS_WAR | NEWS_MARRIAGE)
}
const PENANCE: i32 = 300;
const PAYMENT_CART: u8 = 128;
const BISHOP: i32 = -2;
const TOWER_GRANT: i32 = 4096;

pub(crate) fn payment_kind(resource: u8) -> Option<u8> {
    let kind = resource.checked_sub(PAYMENT_CART)?;
    matches!(kind, 6 | 13 | 24 | 29).then_some(kind)
}

pub(crate) fn display_cargo(resource: u8) -> u8 {
    if payment_kind(resource).is_some() {
        GD
    } else {
        resource
    }
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
struct Bond {
    tag: i32,
    lord: bool,
    terms: i32,
    refused: u8,
    year: u32,
    served: u16,
    release: u64,
    felony: bool,
    consent: bool,
    rank_granted: u8,
    rank_reported: u8,
    relief_rank: u8,
    contempt: u8,
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
struct Letter {
    tag: i32,
    id: i32,
    kind: u8,
    arg: i32,
    at: u64,
    start: u64,
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
struct Fief {
    site: u32,
    kind: u8,
    holder: i32,
    lord: i32,
}

#[derive(Clone, Default, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct Homage {
    bonds: Vec<Bond>,
    sent: Vec<Letter>,
    inbox: Vec<Letter>,
    read: Vec<(i32, i32)>,
    sequence: i32,
    bishop: i32,
    truce: bool,
    excommunicated: bool,
    fiefs: Vec<Fief>,
    kin: Vec<i32>,
    peers_at_peace: Vec<i32>,
    excommunicated_peers: Vec<i32>,
    bishop_vassals: Vec<i32>,
    rebel_lords: Vec<i32>,
    bishop_vassal: bool,
    follow_local_lord: bool,
    truce_broken: u64,
    wards: Vec<(i32, u8, bool)>,
    aid_since: u64,
    lost_fiefs: Vec<(i32, u32)>,
    epochs: Vec<(i32, i32)>,
    escheat_renown: u32,
    pub(crate) loyalist_round: u8,
}

/// How far the bishop's opinion goes up by itself.
const BISHOP_CONTENT: i32 = 40;

fn village(tag: i32) -> bool {
    tag > 0
}
// Bits 0–5: service days, 6–12: soldiers, 13: castle guard, 14: simple homage.
fn terms(n: i32) -> bool {
    (1..=32767).contains(&n) && (1..=40).contains(&(n & 63)) && (1..=100).contains(&(n >> 6 & 127))
}
fn letter(kind: u8, arg: i32) -> bool {
    match kind {
        1..=4 => terms(arg),
        5 => terms(arg) && arg < 8192,
        7 | 8 | 12 | 15 => arg == 0,
        6 => (0..=8000).contains(&arg),
        9 => (1..=500).contains(&arg),
        10 => (1..=3).contains(&arg),
        11 => village(arg),
        13 => (1..=500).contains(&arg),
        16 => (0..2 * TOWER_GRANT).contains(&arg),
        17 | 25 | 26 => (0..TOWER_GRANT).contains(&arg),
        18..=21 => arg == 0,
        14 | 27 => village(arg),
        28 => (0..=3).contains(&arg),
        30 | 31 => matches!(arg, 1 | 2),
        29 => (0..=3).contains(&arg),
        22 | 23 => (1..=5).contains(&arg),
        24 => (1..=500).contains(&arg),
        NEWS_DEFIANCE | NEWS_MARRIAGE => arg == 0,
        NEWS_WAR => matches!(arg, 0 | 1),
        _ => false,
    }
}

impl Homage {
    pub(crate) fn valid(&self, tick: u64, seed: u64) -> bool {
        self.loyalist_round <= 2
            && self.sequence >= 0
            && (-100..=100).contains(&self.bishop)
            && [
                &self.kin,
                &self.peers_at_peace,
                &self.excommunicated_peers,
                &self.bishop_vassals,
                &self.rebel_lords,
            ]
            .into_iter()
            .all(|list| {
                list.len() <= LIMIT
                    && list.windows(2).all(|p| p[0] < p[1])
                    && list.iter().copied().all(village)
            })
            && self.wards.len() <= LIMIT
            && self.aid_since <= tick
            && self.wards.iter().enumerate().all(|(i, &(tag, n, held))| {
                village(tag)
                    && (1..=5).contains(&n)
                    && !self.wards[..i]
                        .iter()
                        .any(|&(t, _, h)| t == tag && h == held)
            })
            && self.epochs.len() <= LIMIT
            && self.escheat_renown <= 1000
            && self.epochs.iter().enumerate().all(|(i, &(tag, epoch))| {
                village(tag)
                    && (1..=100_000).contains(&epoch)
                    && !self.epochs[..i].iter().any(|&(t, _)| t == tag)
            })
            && self.lost_fiefs.len() <= LIMIT
            && self
                .lost_fiefs
                .iter()
                .all(|&(tag, site)| village(tag) && fief_site(seed, site).is_some())
            && self.fiefs.len() <= LIMIT
            && self.fiefs.iter().enumerate().all(|(i, f)| {
                (1..=3).contains(&f.kind)
                    && fief_site(seed, f.site).is_some()
                    && (f.holder == 0 || village(f.holder))
                    && (f.lord == 0 || village(f.lord))
                    && !self.fiefs[..i].iter().any(|old| old.site == f.site)
            })
            && self.bonds.len() <= LIMIT
            && self.read.len() <= LIMIT
            && self.sent.len() <= LIMIT
            && self.inbox.len() <= LIMIT
            && self
                .bonds
                .iter()
                .filter(|b| b.lord && b.terms & 16384 == 0)
                .count()
                <= 1
            && self.bonds.iter().enumerate().all(|(i, b)| {
                village(b.tag)
                    && terms(b.terms)
                    && b.rank_granted <= 3
                    && b.rank_reported <= 3
                    && b.relief_rank <= 3
                    && !self.bonds[..i].iter().any(|old| old.tag == b.tag)
                    && b.release <= tick.saturating_add(40 * DAY)
            })
            && self.sent.iter().all(|l| {
                village(l.tag)
                    && l.id > 0
                    && l.id <= self.sequence
                    && letter(l.kind, l.arg)
                    && l.start <= tick
                    && l.start <= l.at
                    && l.at <= tick.saturating_add(MAX_DISPATCH_TRAVEL)
            })
            && self
                .inbox
                .iter()
                .all(|l| village(l.tag) && l.id > 0 && letter(l.kind, l.arg) && l.at <= tick)
            && self.read.iter().enumerate().all(|(i, &(tag, id))| {
                village(tag) && id > 0 && !self.read[..i].iter().any(|&(old, _)| old == tag)
            })
    }
    pub(crate) fn mix(&self, mix: &mut dyn FnMut(u64)) {
        for byte in bincode::serialize(self).expect("homage is serializable") {
            mix(u64::from(byte));
        }
    }
}

impl World {
    pub(crate) fn has_bond(&self, tag: i32) -> bool {
        self.homage.bonds.iter().any(|b| b.tag == tag)
    }
    pub(crate) fn break_homage(&mut self, tag: i32) {
        self.homage.bonds.retain(|b| b.tag != tag);
        self.homage.kin.retain(|&t| t != tag);
        self.homage.peers_at_peace.retain(|&t| t != tag);
        self.homage.fiefs.retain(|f| f.lord != tag);
        for f in &mut self.homage.fiefs {
            if f.holder == tag {
                f.holder = 0;
            }
        }
        self.homage.inbox.retain(|l| l.tag != tag);
        self.homage.sent.retain(|l| l.tag != tag || is_news(l.kind));
    }
    /// Replaying the sender's journey reproduces news even if the recipient was offline on arrival.
    pub(crate) fn remember_diplomacy_arrival(&mut self, tag: i32, journey: u8) {
        let (kind, arg) = match journey {
            JK_DEFY => (NEWS_DEFIANCE, 0),
            JK_WAR => (NEWS_WAR, i32::from(self.war_lawful(tag) == 1)),
            JK_MARRIAGE => (NEWS_MARRIAGE, 0),
            _ => return,
        };
        if !village(tag) || self.homage.sequence == i32::MAX {
            return;
        }
        let count = self.homage.sent.iter().filter(|l| is_news(l.kind)).count();
        if count >= NEWS_SLOTS || self.homage.sent.len() >= LIMIT {
            let slot = self
                .homage
                .sent
                .iter()
                .position(|l| is_news(l.kind))
                .or_else(|| {
                    self.homage
                        .sent
                        .iter()
                        .position(|l| self.tick.saturating_sub(l.at) >= 4 * TERM)
                });
            let Some(slot) = slot else {
                return;
            };
            self.homage.sent.remove(slot);
        }
        let at = self
            .homage
            .sent
            .iter()
            .rev()
            .find(|l| l.tag == tag)
            .map_or(self.tick, |l| self.tick.max(l.at));
        self.homage.sequence += 1;
        self.homage.sent.push(Letter {
            tag,
            id: self.homage.sequence,
            kind,
            arg,
            at,
            start: self.tick,
        });
    }

    pub(crate) fn homage_day(&mut self) {
        let year = self.year();
        for b in &mut self.homage.bonds {
            if b.release > 0 && !self.dets.iter().any(|d| d.ally == b.tag) {
                b.release = 0;
            }
            if b.year != year {
                b.year = year;
                b.served = 0;
                b.refused = 0;
            }
        }
        let expired: Vec<_> = self
            .homage
            .inbox
            .iter()
            .copied()
            .filter(|l| self.tick.saturating_sub(l.at) >= TERM)
            .collect();
        self.homage
            .inbox
            .retain(|l| self.tick.saturating_sub(l.at) < TERM);
        for l in expired {
            if l.kind == 5 {
                self.honour = (self.honour - 15).max(0);
                self.opinion_set(l.tag, OP_SUMMONS_REFUSED, -30, 90);
            } else if l.kind == 8 {
                self.honour = (self.honour - 10).max(0);
            } else if l.kind == 9 {
                self.honour = (self.honour - 5).max(0);
            }
        }
        let failures: Vec<_> = self
            .homage
            .sent
            .iter()
            .filter(|l| l.kind == 8 && self.tick.saturating_sub(l.at) >= TERM)
            .map(|l| l.tag)
            .collect();
        self.homage
            .sent
            .retain(|l| l.kind != 8 || self.tick.saturating_sub(l.at) < TERM);
        for lord in failures {
            self.opinion_set(lord, feudal::OP_FAILED_PROTECTION, -30, 60);
        }
        let income = self.fief_workers() as i32;
        if income > 0 {
            self.gain(ledger::EX_HARVEST, GR, income * 14, self.storage_cap());
        }
        let kept = self
            .buildings
            .iter()
            .filter(|b| b.kind == CHAPEL && b.hp > 0.0)
            .count() as i32;
        if kept > 0 || self.realm.has(realm::CH_PIETY) {
            // (chapels alone win his favour up to a point: beyond it he looks at what the village does for the Church, faith.rs)
            let most = BISHOP_CONTENT - self.homage.bishop;
            self.bishop_add((kept.min(3) + i32::from(self.realm.has(realm::CH_PIETY))).min(most.max(0)));
        }
    }
    pub(crate) fn bishop_add(&mut self, delta: i32) {
        self.homage.bishop = (self.homage.bishop + delta).clamp(-100, 100);
    }
    pub(crate) fn church_war(&mut self, tag: i32, lawful: bool) {
        self.sunday_hostilities();
        if !lawful { self.judge(-8); }
        if !lawful && (self.feudal_kin(tag) || self.homage.bishop_vassals.contains(&tag)) {
            self.bishop_add(-40);
            if self.homage.bishop < -60 {
                self.homage.excommunicated = true;
            }
        }
    }
    pub(crate) fn sunday_hostilities(&mut self) {
        let day = self.tick / DAY;
        if self.homage.truce && day % 7 == 6 && day != self.homage.truce_broken {
            self.homage.truce_broken = day;
            self.judge(-6);
            self.bishop_add(-20);
            self.honour = (self.honour - 5).max(0);
        }
    }

    fn can_add_bond(&self, tag: i32, lord: bool, arg: i32) -> bool {
        !self.has_bond(tag)
            && self.homage.bonds.len() < LIMIT
            && !(lord && arg & 16384 == 0 && self.liege_tag() != CROWN)
    }
    fn add_bond(&mut self, tag: i32, lord: bool, arg: i32) {
        self.homage.bonds.push(Bond {
            tag,
            lord,
            terms: arg,
            refused: 0,
            served: 0,
            release: 0,
            year: self.year(),
            felony: false,
            consent: false,
            rank_granted: 0,
            rank_reported: 0,
            relief_rank: 0,
            contempt: 0,
        });
    }
    pub(crate) fn homage_felony(&mut self, tag: i32) {
        if let Some(b) = self
            .homage
            .bonds
            .iter_mut()
            .find(|b| b.tag == tag && !b.lord)
        {
            b.felony = true;
        }
    }
    pub(crate) fn castle_guard_target(&self, tag: i32) -> Option<(f32, f32)> {
        if tag == 0
            || !self
                .homage
                .bonds
                .iter()
                .any(|b| b.tag == tag && !b.lord && b.terms & 8192 != 0)
        {
            return None;
        }
        self.buildings
            .iter()
            .find(|b| b.kind == TOWER && b.hp > 0.0)
            .map(|b| doors::door_world(b).0)
    }

    pub(crate) fn observe_service(&mut self, tag: i32, soldiers: u32) {
        let Some((dispatch, bond)) = self.dispatch_for_service(tag, soldiers) else {
            return;
        };
        let days = (self.homage.sent[dispatch].arg & 63) as u16;
        let b = &mut self.homage.bonds[bond];
        b.release = self.tick + u64::from(days) * DAY;
        b.served += days;
        self.homage.sent.remove(dispatch);
    }

    fn dispatch_for_service(&self, tag: i32, soldiers: u32) -> Option<(usize, usize)> {
        let dispatch = self.homage.sent.iter().rposition(|l| {
            l.tag == tag && l.kind == 5 && l.at <= self.tick && self.tick - l.at < TERM
        })?;
        let bond = self.homage.bonds.iter().position(|b| b.tag == tag && !b.lord)?;
        let b = &self.homage.bonds[bond];
        let terms = self.homage.sent[dispatch].arg;
        (soldiers >= (terms >> 6) as u32
            && b.release == 0
            && b.served + (terms & 63) as u16 <= (b.terms & 63) as u16)
            .then_some((dispatch, bond))
    }

    /// Host a contingent only if it can fulfil the specific summons it marched to answer.
    pub fn host_service_guests(&mut self, tag: i32, summons: i32, units: &[u32]) -> bool {
        let soldiers = units.iter().copied().fold(0, u32::saturating_add);
        self.dispatch_for_service(tag, soldiers)
            .is_some_and(|(dispatch, _)| self.homage.sent[dispatch].id == summons)
            && self.host_guests(tag, units)
    }

    /// Send reciprocal peace orders as one action. A peace order only changes the dispatch log.
    pub fn homage_order_peace(&mut self, first: i32, second: i32, first_distance: f32, second_distance: f32) -> bool {
        let sent = self.homage.sent.clone();
        let sequence = self.homage.sequence;
        if self.homage_send(first, 11, second, first_distance)
            && self.homage_send(second, 11, first, second_distance)
        {
            return true;
        }
        self.homage.sent = sent;
        self.homage.sequence = sequence;
        false
    }

    fn outstanding_demand(
        &self,
        tag: i32,
        kind: u8,
        matches: impl Fn(i32) -> bool,
    ) -> Option<usize> {
        self.homage.sent.iter().rposition(|l| {
            l.tag == tag
                && l.kind == kind
                && l.at <= self.tick
                && self.tick - l.at < 2 * TERM
                && matches(l.arg)
        })
    }
}

#[wasm_bindgen]
impl World {
    pub fn liege_tag(&self) -> i32 {
        if self.homage.bishop_vassal {
            return BISHOP;
        }
        self.homage
            .bonds
            .iter()
            .find(|b| b.lord && b.terms & 16384 == 0)
            .map_or(CROWN, |b| b.tag)
    }
    /// [tag, is our lord, terms, refusals, days served, service ends, felony].
    pub fn bonds_flat(&self) -> Vec<i32> {
        self.homage
            .bonds
            .iter()
            .flat_map(|b| {
                [
                    b.tag,
                    b.lord as i32,
                    b.terms,
                    b.refused.into(),
                    b.served.into(),
                    b.release as i32,
                    b.felony as i32,
                ]
            })
            .collect()
    }
    pub fn homage_offers(&self, tag: i32) -> Vec<u8> {
        self.homage
            .sent
            .iter()
            .filter(|l| {
                l.tag == tag
                    && matches!(l.kind, 1 | 2)
                    && self.tick < l.at.saturating_add(TERM)
                    && !self.has_bond(tag)
            })
            .map(|l| l.kind)
            .collect()
    }
    pub fn homage_inbox(&self) -> Vec<i32> {
        self.homage
            .inbox
            .iter()
            .flat_map(|l| [l.tag, l.kind.into(), l.arg, l.id])
            .collect()
    }
    /// Observed restart of another owner's village, as identified by its signed history.
    pub fn homage_epoch(&mut self, tag: i32, epoch: i32) -> bool {
        if !village(tag) || !(1..=100_000).contains(&epoch) {
            return false;
        }
        if let Some((_, known)) = self.homage.epochs.iter_mut().find(|r| r.0 == tag) {
            if *known >= epoch {
                return false;
            }
            *known = epoch;
        } else {
            if self.homage.epochs.len() >= LIMIT {
                return false;
            }
            self.homage.epochs.push((tag, epoch));
        }
        if self.homage.bonds.iter().any(|b| b.tag == tag && !b.lord) {
            self.homage.escheat_renown = (self.homage.escheat_renown + 10).min(1000);
        }
        self.break_homage(tag);
        self.homage.read.retain(|&(t, _)| t != tag);
        self.homage.wards.retain(|&(t, _, _)| t != tag);
        true
    }

    pub fn homage_seen(&self, tag: i32) -> i32 {
        self.homage
            .read
            .iter()
            .find(|r| r.0 == tag)
            .map_or(0, |r| r.1)
    }
    /// Arrived dispatches to this recipient, oldest first; [id, kind, argument].
    pub fn homage_letters(&self, to: i32, after: i32) -> Vec<i32> {
        self.homage
            .sent
            .iter()
            .filter(|l| l.tag == to && l.at <= self.tick && l.id > after)
            .flat_map(|l| [l.id, l.kind.into(), l.arg])
            .collect()
    }
    pub fn homage_send(&mut self, tag: i32, kind: u8, arg: i32, distance: f32) -> bool {
        if !village(tag)
            || !letter(kind, arg)
            || (kind == 16 && arg >= TOWER_GRANT)
            || is_news(kind)
            || !(0.0..=3000.0).contains(&distance)
            || self.homage.sequence == i32::MAX
        {
            return false;
        }
        let bond = self.homage.bonds.iter().find(|b| b.tag == tag).copied();
        let reply = self.homage.inbox.iter().position(|l| {
            l.tag == tag
                && match kind {
                    3 => l.kind == 1 && l.arg == arg,
                    4 => l.kind == 2 && l.arg == arg,
                    6 | 7 => l.kind == 5,
                    13 => l.kind == 9 && l.arg == arg,
                    15 => l.kind == 8,
                    19 => l.kind == 18,
                    20 => l.kind == 5,
                    26 => l.kind == 25 && l.arg == arg,
                    30 => i32::from(l.kind) == arg,
                    _ => false,
                }
        });
        let offer_open =
            |l: &Letter| matches!(l.kind, 1 | 2) && self.tick < l.at.saturating_add(TERM);
        let outgoing = self
            .homage
            .sent
            .iter()
            .any(|l| l.tag == tag && offer_open(l));
        let outstanding_liege = self
            .homage
            .sent
            .iter()
            .any(|l| l.kind == 1 && l.arg & 16384 == 0 && offer_open(l));
        let allowed = match kind {
            1 | 2 => {
                !outgoing
                    && !(kind == 1 && arg & 16384 == 0 && outstanding_liege)
                    && self.can_add_bond(tag, kind == 1, arg)
            }
            3 | 4 => {
                reply.is_some()
                    && !outgoing
                    && !(kind == 4 && arg & 16384 == 0 && outstanding_liege)
                    && self.can_add_bond(tag, kind == 4, arg)
            }
            5 => bond.is_some_and(|b| {
                !b.lord
                    && b.release == 0
                    && (arg & 63) + i32::from(b.served) <= b.terms & 63
                    && arg >> 6 <= b.terms >> 6 & 127
            }),
            6 | 7 | 13 | 15 => reply.is_some(),
            8 => bond.is_some_and(|b| b.lord) && self.battle.is_some(),
            9 => {
                bond.is_some_and(|b| !b.lord)
                    && self.homage.aid_since != 0
                    && self.tick.saturating_sub(self.homage.aid_since) < TERM
            }
            10 => {
                bond.is_some_and(|b| !b.lord && i32::from(b.rank_granted) < arg)
                    && i32::from(self.realm.title) > arg
                    && self.relation(tag) >= 20
            }
            11 => {
                bond.is_some_and(|b| !b.lord)
                    && self.homage.bonds.iter().any(|b| !b.lord && b.tag == arg)
                    && arg != tag
            }
            12 => bond.is_some_and(|b| !b.lord && b.felony),
            14 => {
                (bond.is_some() || self.feudal_kin(tag)) && self.battle_tag() == arg && tag != arg
            }
            16 => {
                bond.is_some_and(|b| !b.lord)
                    && self.homage.fiefs.iter().any(|f| {
                        f.site == arg as u32 && f.holder == 0 && f.lord == 0 && f.kind != 3
                    })
            }
            17 => {
                bond.is_some_and(|b| !b.lord)
                    && self
                        .homage
                        .fiefs
                        .iter()
                        .any(|f| f.site == arg as u32 && f.holder == tag)
            }
            18 => bond.is_some_and(|b| b.lord),
            19 | 30 => reply.is_some(),
            31 => {
                self.homage
                    .sent
                    .iter()
                    .any(|l| l.tag == tag && i32::from(l.kind) == arg && offer_open(l))
                    && !self.has_bond(tag)
            }
            20 => {
                reply.is_some()
                    && self.away_to.iter().any(|a| {
                        a.0 == tag
                            && a.1.iter().sum::<u32>()
                                >= (self.homage.inbox[reply.unwrap()].arg >> 6) as u32
                    })
            }
            21 => self.married.contains(&tag),
            22 => {
                self.has_treaty(tag, TREATY_PEACE)
                    && self.homage.wards.len() < LIMIT
                    && self.army[0] >= arg as u32
                    && !self.homage.wards.iter().any(|w| w.0 == tag && !w.2)
            }
            23 => {
                !self.has_treaty(tag, TREATY_PEACE)
                    && self.homage.wards.contains(&(tag, arg as u8, true))
            }
            24 => self.married.contains(&tag),
            25 => self.fief_raider(tag, arg as u32),
            29 => {
                bond.is_some_and(|b| {
                    b.lord
                        && b.relief_rank < self.realm.title
                        && b.rank_reported == self.realm.title
                }) && arg == i32::from(self.realm.title)
            }
            28 => {
                bond.is_some_and(|b| b.lord && i32::from(b.rank_reported) != arg)
                    && i32::from(self.realm.title) == arg
            }
            27 => {
                bond.is_some_and(|b| b.lord)
                    && self.homage.inbox.iter().any(|l| {
                        l.kind == 11
                            && l.tag == tag
                            && l.arg == arg
                            && self.tick.saturating_sub(l.at) < TERM
                    })
                    && self.wars.iter().any(|&(enemy, at, _)| {
                        enemy == arg
                            && self
                                .homage
                                .inbox
                                .iter()
                                .any(|l| l.kind == 11 && l.tag == tag && l.arg == arg && at >= l.at)
                    })
            }
            26 => {
                reply.is_some()
                    && self.homage.lost_fiefs.len() < LIMIT
                    && self
                        .homage
                        .fiefs
                        .iter()
                        .any(|f| f.site == arg as u32 && f.holder == 0)
                    && !self.feudal_peace(tag)
                    && !self.fief_defended(arg as u32)
            }
            _ => false,
        };
        if !allowed
            || self
                .homage
                .sent
                .iter()
                .any(|l| l.tag == tag && l.kind == kind && self.tick < l.at.saturating_add(TERM))
        {
            return false;
        }
        let cost = if kind == 6 {
            let summon = self.homage.inbox[reply.unwrap()].arg;
            (summon & 63) * (summon >> 6) * 2
        } else if kind == 29 {
            arg * 15
        } else if kind == 13 || kind == 24 {
            arg
        } else {
            0
        };
        if cost > 0
            && (self.stock[GD as usize] < cost
                || self.caravans.len() as u32 >= self.caravan_capacity())
        {
            return false;
        }
        // Keep undelivered letters. Finished letters remain available for several seasons.
        let ordinary = self.homage.sent.iter().filter(|l| !is_news(l.kind)).count();
        if ordinary >= LIMIT - NEWS_SLOTS || self.homage.sent.len() == LIMIT {
            let Some(i) = self
                .homage
                .sent
                .iter()
                .position(|l| !is_news(l.kind) && self.tick.saturating_sub(l.at) >= 4 * TERM)
            else {
                return false;
            };
            self.homage.sent.remove(i);
        }
        let tower_grant = kind == 16 && self.fief_kind(arg as u32) == 2;
        self.stock[GD as usize] -= cost;
        if let Some(i) = reply {
            self.homage.inbox.remove(i);
        }
        match kind {
            3 | 4 => self.add_bond(tag, kind == 4, arg),
            6 | 13 => self.honour = (self.honour + 1).min(100),
            20 => self.honour = (self.honour + 3).min(100),
            7 => self.honour = (self.honour - 15).max(0),
            12 => {
                self.break_homage(tag);
                self.opinion_set(tag, OP_ATTACKED, -40, 60);
            }
            15 => self.honour = (self.honour + 5).min(100),
            26 => {
                let site = arg as u32;
                self.homage.fiefs.retain(|f| f.site != site);
                if !self.homage.lost_fiefs.contains(&(tag, site)) {
                    self.homage.lost_fiefs.push((tag, site));
                }
                self.opinion_set(tag, feudal::OP_RIVAL_FIEF, -20, 120);
            }
            29 => {
                if let Some(b) = self.homage.bonds.iter_mut().find(|b| b.tag == tag) {
                    b.relief_rank = self.realm.title;
                }
                self.honour = (self.honour + 1).min(100);
            }
            31 => self
                .homage
                .sent
                .retain(|l| l.tag != tag || i32::from(l.kind) != arg),
            28 => {
                if let Some(b) = self.homage.bonds.iter_mut().find(|b| b.tag == tag) {
                    b.rank_reported = arg as u8;
                }
            }
            10 => {
                if let Some(b) = self.homage.bonds.iter_mut().find(|b| b.tag == tag) {
                    b.rank_granted = arg as u8;
                }
            }
            22 => {
                self.army[0] -= arg as u32;
                self.homage.wards.push((tag, arg as u8, false));
            }
            23 => self.homage.wards.retain(|w| *w != (tag, arg as u8, true)),
            16 | 17 => {
                self.homage
                    .fiefs
                    .iter_mut()
                    .find(|f| f.site == arg as u32)
                    .unwrap()
                    .holder = if kind == 16 { tag } else { 0 };
                if kind == 17 && !bond.unwrap().felony {
                    self.honour = (self.honour - 15).max(0);
                }
            }
            _ => {}
        }
        self.homage.sequence += 1;
        let prior = self
            .homage
            .sent
            .iter()
            .filter(|l| l.tag == tag)
            .map(|l| l.at)
            .max()
            .unwrap_or(0);
        let travel = if cost > 0 {
            let percent = self.caravan_speed_percent();
            let speed = CARAVAN_SPEED * percent as f32 / 100.0;
            60 * 100 / u64::from(percent) + (distance / speed) as u64
        } else {
            30 + (distance / 4.0) as u64
        };
        let at = (self.tick + travel).max(prior);
        if cost > 0 {
            self.caravans.push(Caravan {
                res: PAYMENT_CART + kind,
                amount: cost,
                to: tag,
                start: self.tick,
                eta: at,
                escort: 0,
            });
        }
        self.homage.sent.push(Letter {
            tag,
            id: self.homage.sequence,
            kind,
            arg: if kind == 6 {
                cost.min(8000)
            } else if tower_grant {
                arg + TOWER_GRANT
            } else {
                arg
            },
            at,
            start: self.tick,
        });
        true
    }
    pub fn homage_receive(&mut self, tag: i32, id: i32, kind: u8, arg: i32) -> bool {
        if !village(tag) || id <= self.homage_seen(tag) || !letter(kind, arg) {
            return false;
        }
        let reading = self.homage.read.iter().position(|r| r.0 == tag);
        if reading.is_none() && self.homage.read.len() == LIMIT {
            return false;
        }
        let b = self.homage.bonds.iter().position(|b| b.tag == tag);
        let lord = b.is_some_and(|i| self.homage.bonds[i].lord);
        if matches!(kind, 1 | 2 | 5 | 8 | 9 | 11 | 18 | 25) && self.homage.inbox.len() == LIMIT {
            return false;
        }
        let grant_site = (arg % TOWER_GRANT) as u32;
        match kind {
            NEWS_DEFIANCE => {
                self.hear(JK_DEFY, tag, false);
            }
            NEWS_WAR => {
                self.hear(JK_WAR, tag, arg == 1);
            }
            NEWS_MARRIAGE if !self.feudal_peace_broken(tag) => {
                self.hear(JK_MARRIAGE, tag, false);
            }
            1 | 2 if self.can_add_bond(tag, kind == 2, arg) => {
                self.store_homage(tag, id, kind, arg)
            }
            3 | 4
                if self.can_add_bond(tag, kind == 3, arg)
                    && self
                        .homage
                        .sent
                        .iter()
                        .any(|l| l.tag == tag && l.kind == kind - 2 && l.arg == arg) =>
            {
                self.add_bond(tag, kind == 3, arg)
            }
            5 if lord => {
                let b = &self.homage.bonds[b.unwrap()];
                if (arg & 63) > (b.terms & 63) || (arg >> 6) > (b.terms >> 6 & 127) {
                    self.opinion_set(tag, feudal::OP_FAILED_PROTECTION, -30, 60);
                } else if self.homage.follow_local_lord || !self.homage.rebel_lords.contains(&tag) {
                    self.store_homage(tag, id, kind, arg);
                }
            }
            9 if lord => self.store_homage(tag, id, kind, arg),
            11 if lord => {
                self.treaty_set(arg, TREATY_PEACE, 15);
                self.store_homage(tag, id, kind, arg);
            }
            8 if b.is_some() && !lord => self.store_homage(tag, id, kind, arg),
            6 | 13 if b.is_some() && !lord => {
                let demand = if kind == 6 { 5 } else { 9 };
                if let Some(i) = self.outstanding_demand(tag, demand, |requested| {
                    if kind == 6 {
                        arg == (requested & 63) * (requested >> 6) * 2
                    } else {
                        arg == requested
                    }
                }) {
                    let request = self.homage.sent.remove(i);
                    if kind == 6 {
                        let bond = &mut self.homage.bonds[b.unwrap()];
                        bond.served = bond.served.saturating_add((request.arg & 63) as u16);
                    }
                    self.gain(ledger::EX_OTHER, GD, arg, self.storage_cap());
                    if kind == 6 {
                        self.opinion_set(tag, OP_SUMMONS_ANSWERED, 5, 30);
                    } else {
                        self.opinion_set(tag, OP_AID_PAID, 8, 30);
                    }
                }
            }
            7 if b.is_some() && !lord => {
                if let Some(i) = self.outstanding_demand(tag, 5, |_| true) {
                    self.homage.sent.remove(i);
                    let bond = &mut self.homage.bonds[b.unwrap()];
                    bond.refused = bond.refused.saturating_add(1);
                    bond.felony |= bond.refused >= 3;
                    self.opinion_set(tag, OP_SUMMONS_REFUSED, -30, 90);
                }
            }
            10 if lord
                && i32::from(self.realm.title) + 1 == arg
                && i32::from(Self::title_of(self.renown())) >= arg =>
            {
                self.realm.title += 1;
                self.feudal_aid_occasion();
                self.push_event(EV_REALM, realm::R_TITLE, arg);
            }
            12 if lord => {
                self.break_homage(tag);
                self.realm.title = self.realm.title.saturating_sub(1);
                self.realm.charters.truncate(self.realm.title as usize);
                self.honour = (self.honour - 30).max(0);
            }
            14 if b.is_some() || self.feudal_kin(tag) => {
                self.opinion_set(arg, feudal::OP_ATTACKED_HOUSE, -20, 60)
            }
            15 if lord => {
                self.homage.sent.retain(|l| l.tag != tag || l.kind != 8);
                self.opinion_set(tag, OP_SUMMONS_ANSWERED, 10, 30);
            }
            16 if lord
                && self.homage.fiefs.len() < LIMIT
                && fief_site(self.seed, grant_site).is_some()
                && !self.homage.fiefs.iter().any(|f| f.site == grant_site) =>
            {
                self.homage.fiefs.push(Fief {
                    site: grant_site,
                    kind: if arg >= TOWER_GRANT { 2 } else { 1 },
                    holder: 0,
                    lord: tag,
                });
            }
            17 if lord => self
                .homage
                .fiefs
                .retain(|f| f.site != arg as u32 || f.lord != tag),
            18 if b.is_some() && !lord => self.store_homage(tag, id, kind, arg),
            19 if lord => self.homage.bonds[b.unwrap()].consent = true,
            20 if b.is_some_and(|i| !lord && self.homage.bonds[i].release != 0) => {
                self.opinion_set(tag, OP_SUMMONS_ANSWERED, 10, 30);
            }
            21 if self.married.contains(&tag) => self.honour = (self.honour + 5).min(100),
            22 if self.homage.wards.len() < LIMIT
                && !self.homage.wards.iter().any(|w| w.0 == tag && w.2) =>
            {
                self.homage.wards.push((tag, arg as u8, true))
            }
            23 if self.homage.wards.contains(&(tag, arg as u8, false)) => {
                self.homage.wards.retain(|w| *w != (tag, arg as u8, false));
                self.army[0] = self.army[0].saturating_add(arg as u32).min(ARMY_MAX);
            }
            30 => self
                .homage
                .sent
                .retain(|l| l.tag != tag || i32::from(l.kind) != arg),
            31 => {
                if self.homage.sent.iter().any(|l| {
                    l.tag == tag
                        && i32::from(l.kind) == arg + 2
                        && self.tick < l.at.saturating_add(TERM)
                }) {
                    self.break_homage(tag);
                }
                self.homage
                    .inbox
                    .retain(|l| l.tag != tag || i32::from(l.kind) != arg);
            }
            28 if b.is_some() && !lord => self.homage.bonds[b.unwrap()].rank_reported = arg as u8,
            29 if b.is_some_and(|i| {
                !lord
                    && i32::from(self.homage.bonds[i].rank_reported) == arg
                    && i32::from(self.homage.bonds[i].relief_rank) < arg
            }) =>
            {
                self.homage.bonds[b.unwrap()].relief_rank = arg as u8;
                self.gain(ledger::EX_OTHER, GD, arg * 15, self.storage_cap());
            }
            27 if b.is_some()
                && !lord
                && self
                    .homage
                    .sent
                    .iter()
                    .any(|l| l.kind == 11 && l.tag == tag && l.arg == arg) =>
            {
                let b = &mut self.homage.bonds[b.unwrap()];
                b.contempt = b.contempt.saturating_add(1);
                b.felony |= b.contempt >= 2;
                self.opinion_set(tag, OP_AID_REFUSED, -20, 60);
            }
            24 if self.married.contains(&tag) => {
                self.gain(ledger::EX_OTHER, GD, arg, self.storage_cap())
            }
            25 if !self.feudal_peace(tag)
                && self
                    .homage
                    .fiefs
                    .iter()
                    .any(|f| f.site == arg as u32 && f.holder == 0) =>
            {
                self.store_homage(tag, id, kind, arg);
            }
            26 if fief_site(self.seed, arg as u32).is_some()
                && self.homage.fiefs.len() < LIMIT
                && !self.homage.fiefs.iter().any(|f| f.site == arg as u32)
                && self
                    .homage
                    .sent
                    .iter()
                    .any(|l| l.kind == 25 && l.tag == tag && l.arg == arg) =>
            {
                self.homage.fiefs.push(Fief {
                    site: arg as u32,
                    kind: 1,
                    holder: 0,
                    lord: 0,
                });
                self.homage
                    .lost_fiefs
                    .retain(|&(_, site)| site != arg as u32);
            }
            _ => {}
        }
        if let Some(i) = reading {
            self.homage.read[i].1 = id;
        } else {
            self.homage.read.push((tag, id));
        }
        true
    }
    /// [opinion, Sunday truce enabled, excommunicated].
    pub fn bishop_flat(&self) -> Vec<i32> {
        vec![
            self.homage.bishop,
            self.homage.truce as i32,
            self.homage.excommunicated as i32,
        ]
    }
    pub fn bishop_vassal(&self) -> bool {
        self.homage.bishop_vassal
    }
    pub fn crown_precedence(&self) -> bool {
        !self.homage.follow_local_lord
    }

    pub fn bishop_act(&mut self, action: u8) -> bool {
        match action {
            0 | 1 => self.homage.truce = action == 1,
            2 if self.homage.excommunicated && self.stock[GD as usize] >= PENANCE => {
                self.stock[GD as usize] -= PENANCE;
                self.homage.excommunicated = false;
                self.homage.bishop = self.homage.bishop.max(-20);
            }
            3 if self.liege_tag() == CROWN
                && self.homage.bishop >= 20
                && !self.homage.excommunicated
                && self.realm.has(realm::CH_PIETY) =>
            {
                self.homage.bishop_vassal = true;
            }
            4 if self.homage.bishop_vassal => self.homage.bishop_vassal = false,
            5 | 6 => self.homage.follow_local_lord = action == 5,
            _ => return false,
        }
        true
    }
    pub fn fief_raider(&self, tag: i32, site: u32) -> bool {
        village(tag)
            && !self.feudal_peace(tag)
            && self.war_lawful(tag) >= 0
            && !self.has_treaty(tag, TREATY_PEACE)
            && self.homage.fiefs.len() < LIMIT
            && !self.homage.fiefs.iter().any(|f| f.site == site)
            && fief_site(self.seed, site).is_some_and(|(x, y)| {
                self.dets.iter().any(|d| {
                    d.ally == 0
                        && d.state == march::S_IDLE
                        && (x - d.x).hypot(y - d.y) < 14.0
                        && d.units.iter().sum::<u32>() >= 15
                })
            })
    }
    pub fn fief_defended(&self, site: u32) -> bool {
        let kind = self.fief_kind(site);
        let guards = if kind == 2 {
            10
        } else if kind == 3 {
            5
        } else {
            0
        };
        fief_site(self.seed, site).is_some_and(|(x, y)| {
            guards
                + self
                    .dets
                    .iter()
                    .filter(|d| {
                        d.ally == 0 && d.state == march::S_IDLE && (x - d.x).hypot(y - d.y) < 14.0
                    })
                    .map(|d| d.units.iter().sum::<u32>())
                    .sum::<u32>()
                >= 15
        })
    }
    pub fn fief_kind(&self, site: u32) -> u8 {
        self.homage
            .fiefs
            .iter()
            .find(|f| f.site == site)
            .map_or(0, |f| f.kind)
    }

    pub fn hostage_flat(&self) -> Vec<i32> {
        self.homage
            .wards
            .iter()
            .flat_map(|&(tag, n, held)| [tag, n.into(), held as i32])
            .collect()
    }
    pub fn feudal_relief(&self, tag: i32) -> u8 {
        self.homage
            .bonds
            .iter()
            .find(|b| {
                b.tag == tag
                    && b.lord
                    && b.relief_rank < self.realm.title
                    && b.rank_reported == self.realm.title
            })
            .map_or(0, |_| self.realm.title)
    }
    pub fn aid_available(&self) -> bool {
        self.homage.aid_since != 0 && self.tick.saturating_sub(self.homage.aid_since) < TERM
    }
    pub fn fiefs_flat(&self) -> Vec<i32> {
        self.homage
            .fiefs
            .iter()
            .flat_map(|f| [f.site as i32, f.kind.into(), f.holder])
            .collect()
    }
    pub fn fief_act(&mut self, kind: u8, site: u32) -> bool {
        if self.battle.is_some() || fief_site(self.seed, site).is_none() {
            return false;
        }
        let existing = self.homage.fiefs.iter().position(|f| f.site == site);
        match kind {
            1 | 2
                if existing.is_none()
                    && self.homage.fiefs.len() < LIMIT
                    && self.neutral_done.get(site as usize) == Some(&true) =>
            {
                let gold = if kind == 1 { 100 } else { 150 };
                if self.stock[GD as usize] < gold || self.stock[ST as usize] < 60 {
                    return false;
                }
                self.stock[GD as usize] -= gold;
                self.stock[ST as usize] -= 60;
                self.homage.fiefs.push(Fief {
                    site,
                    kind,
                    holder: 0,
                    lord: 0,
                });
            }
            3 if existing.is_some_and(|i| {
                let f = self.homage.fiefs[i];
                f.kind == 1 && f.holder == 0 && f.lord == 0
            }) =>
            {
                let f = &mut self.homage.fiefs[existing.unwrap()];
                f.kind = 3;
                // The knight and four retainers are supplied by the fee once.
                self.army[0] = self.army[0].saturating_add(4).min(ARMY_MAX);
                self.army[3] = self.army[3].saturating_add(1).min(ARMY_MAX);
            }
            _ => return false,
        }
        true
    }
    pub(crate) fn feudal_trade(&self, tag: i32) -> bool {
        self.has_bond(tag) || self.homage.peers_at_peace.contains(&tag)
    }

    pub fn feudal_kin(&self, tag: i32) -> bool {
        self.married.contains(&tag) || self.homage.kin.contains(&tag)
    }
    pub fn feudal_peace(&self, tag: i32) -> bool {
        self.has_bond(tag) || self.feudal_kin(tag) || self.homage.peers_at_peace.contains(&tag)
    }
    pub fn feudal_relatives(&mut self, kind: u8, tags: &[i32]) -> bool {
        if tags.len() > LIMIT
            || !tags.iter().copied().all(village)
            || !tags.windows(2).all(|p| p[0] < p[1])
        {
            return false;
        }
        let current = match kind {
            1 => &mut self.homage.kin,
            2 => &mut self.homage.peers_at_peace,
            3 => &mut self.homage.excommunicated_peers,
            4 => &mut self.homage.bishop_vassals,
            5 => &mut self.homage.rebel_lords,
            _ => return false,
        };
        if current == tags {
            return false;
        }
        *current = tags.to_vec();
        true
    }
    pub fn feudal_relation_tags(&self, kind: u8) -> Vec<i32> {
        match kind {
            1 => self.homage.kin.clone(),
            2 => self.homage.peers_at_peace.clone(),
            3 => self.homage.excommunicated_peers.clone(),
            4 => self.homage.bishop_vassals.clone(),
            5 => self.homage.rebel_lords.clone(),
            _ => vec![],
        }
    }

    pub fn marriage_consent(&self) -> bool {
        self.homage
            .bonds
            .iter()
            .filter(|b| b.lord && b.terms & 16384 == 0)
            .all(|b| b.consent)
    }
    #[cfg(test)]
    pub(crate) fn homage_excommunicate(&mut self) {
        self.homage.excommunicated = true;
    }
    pub fn feudal_excommunicated(&self) -> bool {
        self.homage.excommunicated
    }
    pub fn loyalist_round(&self) -> u8 {
        self.homage.loyalist_round
    }
    pub fn feudal_crown_eligible(&self) -> bool {
        self.realm.title == 3
            && self.homage.bonds.iter().filter(|b| !b.lord).count() >= 3
            && self
                .homage
                .bonds
                .iter()
                .filter(|b| !b.lord && b.rank_reported >= 2)
                .count()
                >= 2
    }
    pub fn guests_due_flat(&self) -> Vec<i32> {
        self.homage
            .bonds
            .iter()
            .filter(|b| !b.lord && b.release != 0 && b.release <= self.tick)
            .map(|b| b.tag)
            .collect()
    }
}

fn fief_site(seed: u64, site: u32) -> Option<(f32, f32)> {
    terrain::neutrals(seed)
        .get(site as usize)
        .filter(|n| n.0 == 2)
        .map(|n| (n.1, n.2))
}

impl World {
    pub(crate) fn feudal_aid_occasion(&mut self) {
        self.homage.aid_since = self.tick;
    }

    pub(crate) fn hostage_breach(&mut self, tag: i32, our_breach: bool) {
        let captured = self
            .homage
            .wards
            .iter()
            .any(|&(t, _, held)| t == tag && held != our_breach);
        if !captured {
            return;
        }
        self.homage
            .wards
            .retain(|&(t, _, held)| t != tag || held == our_breach);
        if our_breach {
            self.honour = (self.honour - 20).max(0);
        }
    }

    pub(crate) fn marriage_feudal(&mut self, tag: i32) {
        self.feudal_aid_occasion();
        if let Some(b) = self
            .homage
            .bonds
            .iter_mut()
            .find(|b| b.lord && b.terms & 16384 == 0)
        {
            let lord = b.tag;
            if b.consent {
                b.consent = false;
            } else if lord != tag {
                self.opinion_set(lord, OP_AID_REFUSED, -20, 60);
            }
        }
    }

    pub(crate) fn fief_watches(&self, places: &[(u8, f32, f32)], x: f32, y: f32) -> bool {
        self.homage.fiefs.iter().any(|f| {
            f.kind == 2
                && f.holder == 0
                && places
                    .get(f.site as usize)
                    .is_some_and(|n| (n.1 - x).hypot(n.2 - y) < 70.0)
        })
    }

    pub(crate) fn payment_robbed(&mut self, cart: &Caravan) {
        let Some(kind) = payment_kind(cart.res) else {
            return;
        };
        self.homage
            .sent
            .retain(|l| !(l.tag == cart.to && l.kind == kind && l.start == cart.start));
    }

    pub(crate) fn feudal_heralds(&self) -> impl Iterator<Item = [i32; 7]> + '_ {
        self.homage
            .sent
            .iter()
            .filter(|l| l.at > self.tick && !matches!(l.kind, 6 | 13 | 24 | 29) && !is_news(l.kind))
            .map(|l| [JK_ENVOY.into(), l.tag, 0, 0, 0, l.start as i32, l.at as i32])
    }

    pub(crate) fn excommunicated_peer(&self, tag: i32) -> bool {
        self.homage.excommunicated_peers.contains(&tag)
    }

    pub(crate) fn fief_workers(&self) -> u32 {
        (self
            .homage
            .fiefs
            .iter()
            .filter(|f| f.kind == 1 && f.holder == 0)
            .count() as u32)
            .min(self.adults().saturating_sub(self.sick) / 5)
    }

    pub(crate) fn overdue_guest_wages(&self) -> u32 {
        self.homage
            .bonds
            .iter()
            .filter(|b| !b.lord && b.release != 0 && b.release < self.tick)
            .map(|b| {
                self.dets
                    .iter()
                    .filter(|d| d.ally == b.tag)
                    .map(|d| d.units.iter().sum::<u32>())
                    .sum::<u32>()
            })
            .sum::<u32>()
            * 2
    }

    pub(crate) fn fief_knight_allowance(&self) -> u32 {
        let fees = self
            .homage
            .fiefs
            .iter()
            .filter(|f| f.kind == 3 && f.holder == 0)
            .count() as u32;
        fees.min(self.army[3]) + (4 * fees).min(self.army[0])
    }

    pub(crate) fn vassal_renown(&self) -> u32 {
        self.homage.escheat_renown
            + self
                .homage
                .bonds
                .iter()
                .filter(|b| !b.lord)
                .map(|b| 10 + 5 * u32::from(b.rank_reported))
                .sum::<u32>()
    }

    pub(crate) fn clear_guest_service(&mut self, tag: i32) {
        if let Some(b) = self.homage.bonds.iter_mut().find(|b| b.tag == tag) {
            b.release = 0;
        }
    }

    fn store_homage(&mut self, tag: i32, id: i32, kind: u8, arg: i32) {
        self.homage.inbox.retain(|l| l.tag != tag || l.kind != kind);
        self.homage.inbox.push(Letter {
            tag,
            id,
            kind,
            arg,
            at: self.tick,
            start: self.tick,
        });
    }
}
