//! Computer lords playing against each other in one land, for measuring how they do (docs/BALANCE.md). Not part of the game: only the tests and the balancing tool use it.
use crate::ai::{Ai, REQ_RAID};
use crate::{terrain, World, DAY};
use crate::military::NK;

/// What a lord hears of another village, to choose whom to march on.
#[derive(Clone, Copy, Debug)]
pub struct Rumour { pub at: (f32, f32), pub soldiers: u32, pub gold: i32, pub tag: i32, /// It was robbed not long ago: there is nothing to take.
    pub bare: bool }

/// Whom a lord has his eye on: a village that is not too far, not too strong and worth the walk. Every lord has likes and dislikes of his own, so they do not all fall on the same one.
pub fn choose_target(from: (f32, f32), tag: i32, heard: &[Rumour]) -> Option<usize> {
    let score = |r: &Rumour| {
        let away = (r.at.0 - from.0).hypot(r.at.1 - from.1);
        let whim = (tag as i64 * 7919 + r.tag as i64 * 104_729).rem_euclid(97) as f32 / 97.0;
        (r.soldiers as f32 + 20.0) * (1.0 + away / 500.0) * (0.6 + 0.8 * whim) / (1.0 + r.gold.clamp(0, 3000) as f32 / 2000.0) * if r.bare { 6.0 } else { 1.0 }
    };
    heard.iter().enumerate().filter(|(_, r)| r.tag != tag).min_by(|(_, a), (_, b)| score(a).total_cmp(&score(b))).map(|(i, _)| i)
}

/// One lord at the table, and what became of him.
pub struct Seat {
    pub layout: u32,
    pub world: World,
    pub ai: Ai,
    tag: i32,
    seen: i32,
    pub sent: u32,
    pub won: u32,
    pub attacked: u32,
    pub sacked: u32,
    robbed: Option<u64>,
    /// The day it was over for him.
    pub fell: Option<u64>,
}

impl Seat {
    pub fn soldiers(&self) -> u32 { self.ai.soldiers(&self.world) }
    pub fn alive(&self) -> bool { self.fell.is_none() }
    fn at(&self) -> (f32, f32) { (self.world.origin_x() as f32, self.world.origin_y() as f32) }
    /// Nobody left to speak of, and nobody to defend them.
    fn is_over(&self) -> bool { self.world.population() < 8 && self.soldiers() < 4 }
}

pub struct League { pub seats: Vec<Seat>, pub day: u64 }

/// Village sites at least `gap` apart, nearest the middle of the land first.
pub fn places(seed: u64, count: usize, gap: f32) -> Vec<(i32, i32)> {
    let mut all = terrain::sites(seed); all.sort_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1)));
    let mut out: Vec<(i32, i32)> = vec![];
    for s in all { if out.len() == count { break; } let p = (s.0.round() as i32, s.1.round() as i32); if out.iter().all(|o| ((o.0 - p.0) as f32).hypot((o.1 - p.1) as f32) >= gap) { out.push(p); } }
    out
}

impl League {
    /// One lord for each plan in `layouts`, each on a site of his own.
    pub fn new(seed: u64, layouts: &[u32]) -> League {
        let seats = places(seed, layouts.len(), 150.0).into_iter().zip(layouts).enumerate().map(|(i, (at, &layout))| {
            let mut world = World::new(seed, at.0, at.1); world.enable_build_time(); let tag = 1000 + i as i32;
            Seat { layout, world, ai: Ai::new(seed, i as u32, layout, tag), tag, seen: 0, sent: 0, won: 0, attacked: 0, sacked: 0, robbed: None, fell: None }
        }).collect();
        League { seats, day: 0 }
    }

    /// What the lords hear of each other, and whom each has his eye on.
    fn aim(&mut self) {
        let now = self.seats[0].world.tick();
        let heard: Vec<(Rumour, u32)> = self.seats.iter().filter(|s| s.alive()).map(|s| (Rumour { at: s.at(), soldiers: s.world.army().iter().sum::<u32>() + s.world.guards(), gold: s.world.stock[crate::catalog::GD as usize], tag: s.tag, bare: s.robbed.is_some_and(|at| now < at + 8 * DAY) }, s.world.build_radius())).collect();
        let list: Vec<Rumour> = heard.iter().map(|h| h.0).collect();
        for seat in &mut self.seats {
            let me = seat.at();
            if let Some(k) = choose_target(me, seat.tag, &list) { let r = &list[k]; let away = (r.at.0 - me.0).hypot(r.at.1 - me.1); seat.ai.set_target(r.at.0, r.at.1, heard[k].1 as f32, r.tag, (away * 1.15).min(2900.0)); seat.ai.observe(r.soldiers); }
        }
    }

    /// Play on to this day.
    pub fn play(&mut self, day: u64) {
        while self.seats[0].world.tick() < day * DAY {
            if self.seats[0].world.tick() % (DAY / 4) == 0 { self.aim(); }
            let mut raids: Vec<(usize, i32, [u32; NK])> = vec![];
            for (i, seat) in self.seats.iter_mut().enumerate() {
                seat.world.step(); seat.world.take_events();
                if !seat.alive() { continue; }
                let asked = seat.ai.step(&mut seat.world);
                for r in asked.chunks_exact(1 + NK) { if r[0] == REQ_RAID { raids.push((i, seat.ai.target_tag(), std::array::from_fn(|k| r[1 + k].max(0) as u32))); } }
                if seat.world.tick() > 15 * DAY && seat.world.tick() % 60 == 0 && !seat.world.battle_active() && seat.is_over() { seat.fell = Some(seat.world.tick() / DAY); }
            }
            for (from, to, units) in raids {
                let stone = self.seats.iter().any(|s| s.tag == to && s.world.stone_walls());
                let (at, tag, kit) = (self.seats[from].at(), self.seats[from].tag, self.seats[from].world.army_kit(&units, stone));
                let ok = self.seats.iter_mut().find(|s| s.tag == to && s.alive()).is_some_and(|s| { let home = s.at(); s.world.start_raid_with((at.1 - home.1).atan2(at.0 - home.0), &units, tag, kit) });
                let seat = &mut self.seats[from];
                if ok { seat.sent += 1; } else { seat.world.kit_back(kit); seat.ai.refused(&mut seat.world, &units); }
            }
            for i in 0..self.seats.len() {
                let report = self.seats[i].world.last_report();
                if report.len() < 12 || report[0] == self.seats[i].seen { continue; }
                self.seats[i].seen = report[0];
                let held = report[1] != 0;
                self.seats[i].attacked += 1; self.seats[i].sacked += !held as u32;
                if !held { self.seats[i].robbed = Some(self.seats[i].world.tick()); }
                let survivors: Vec<u32> = report[6..12].iter().map(|&n| n.max(0) as u32).collect();
                if let Some(who) = self.seats.iter_mut().find(|s| s.tag == report[2]) { who.won += !held as u32; let loot = report[12..].iter().take(17).copied().collect::<Vec<_>>(); who.ai.returned(&mut who.world, &survivors, &loot); }
            }
        }
        self.day = day;
    }
}

/// Attacks by `men` (spears, bows and swords in equal parts, with rams and engines) from four sides on a village as it stands: (percent of the men who fall, percent of attacks that sack it).
pub fn strike(w: &World, men: u32) -> (u32, u32) { strike_from(w, men, &[0.7, 2.2, 3.9, 5.4]) }

pub fn strike_from(w: &World, men: u32, sides: &[f32]) -> (u32, u32) {
    let snap = w.snapshot(); let (mut fell, mut all, mut sacked) = (0u32, 0u32, 0u32);
    for &angle in sides {
        let Some(mut v) = crate::world_restore(&snap) else { return (0, 0) }; v.battle = None; v.raid_warning_ticks = 0;
        let before = v.report_seq; let a = men / 3; let army = [a, men - 2 * a, a, 0, men / 20, men / 10];
        if !v.start_raid(angle, &army, 99) { return (0, 0); }
        let end = v.tick + 400; while v.report_seq == before && v.tick < end { v.step(); }
        let total: u32 = army.iter().sum(); let home: u32 = v.last_report()[6..12].iter().map(|&x| x.max(0) as u32).sum();
        fell += total.saturating_sub(home); all += total; sacked += (v.last_report()[1] == 0) as u32;
    }
    (fell * 100 / all.max(1), sacked * 100 / sides.len().max(1) as u32)
}

/// A lord on his own, grown to each of these days, and what attacks of these sizes do to him then: one row a day.
pub fn test_of_strength(seed: u64, layout: u32, days: &[u64], men: &[u32]) -> Vec<Vec<(u32, u32)>> {
    let sites = places(seed, 40, 150.0); let at = sites[(layout as usize * 5 + 3) % sites.len()];
    let mut w = World::new(seed, at.0, at.1); w.enable_build_time(); let mut ai = Ai::new(seed, layout, layout, 7);
    days.iter().map(|&d| { while w.tick < d * DAY { w.step(); ai.step(&mut w); w.take_events(); } men.iter().map(|&n| strike(&w, n)).collect() }).collect()
}
