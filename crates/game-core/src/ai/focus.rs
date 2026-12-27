//! What a computer lord does with a turn: first what matters most now (bread and goods, defence, soldiers, or going out), then the one thing on that list that helps most.
//!
//! A turn is one look at the village (`PLAN_EVERY` ticks). The needs are read off the village itself. A need that has had to wait grows, so no lord forgets his walls for his fields.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, serde::Serialize, serde::Deserialize)]
pub enum Focus { Resources, Defence, Soldiers, Offence }
use Focus::*;
pub const FOCUSES: [Focus; 4] = [Resources, Defence, Soldiers, Offence];

/// One thing a lord can do with his turn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Act {
    Raise(u8), Improve(Kinds), Buy, Haystack,
    Mend, Wall, Thicken, FitOut, Study(Kinds),
    Recruit, Engine,
    Raid, Explore,
}
/// Which part of the village an improvement or a study is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kinds { Economy, Defence, Army }

impl Kinds {
    pub(super) fn has(self, kind: u8) -> bool {
        match self { Kinds::Defence => matches!(kind, TOWER | KEEP), Kinds::Army => kind == BARRACKS, Kinds::Economy => !matches!(kind, TOWER | KEEP | BARRACKS | WALL | GATE | FENCE) }
    }
}

/// What an `Ai` remembers of its turns. Kept beside the saved fields of older games: see `Ai::snapshot`.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Mind {
    pub focus: Option<Focus>,
    /// When each focus last had its turn.
    pub last: [u64; 4],
}

impl Ai {
    /// How pressing each focus is now, about 0 to 100, before patience runs out.
    pub(crate) fn needs(&self, w: &World) -> [i32; 4] {
        let day = w.tick / DAY; let pop = w.population; let force = Self::force(w);
        let grade = self.city().grade; let warned = w.raid_warning_ticks > 0;
        let wants = self.wants(w);
        // bread first, then roofs and goods
        let meals = food_stock(w) * 10 / (pop + force).max(1) as i64;
        let mut goods = match meals { ..10 => 100, ..20 => 85, ..40 => 55, _ => 18 };
        if wants.iter().any(|k| Kinds::Economy.has(*k)) { goods = goods.max(46); }
        // (every house full and bread enough: a village that does not grow falls behind, whatever its walls)
        if meals >= 20 && w.population + 3 >= w.capacity() && wants.contains(&HOUSE) { goods = goods.max(74); }
        if [(W, 60), (PL, 30), (ST, 30)].iter().any(|&(r, n)| w.stock[r as usize] < n) { goods += 10; }
        // what is broken, what is still open, what is still low
        let hall = w.buildings[0].hp / battle::max_hp(TOWN_HALL, w.buildings[0].tier);
        let hurt = w.buildings.iter().filter(|b| b.hp < 0.8 * battle::max_hp(b.kind, b.tier)).count() as i32 + w.ruins.len() as i32;
        let mut guard = if hall < 0.8 { 95 } else { (hurt * 6).min(60) };
        let line = self.wall_plan(w).len() as i32;
        if line > 0 && day >= 4 && count(w, BARRACKS) > 0 { guard = guard.max(30 + 45 * self.gaps(w).min(line as usize) as i32 / line); }
        if wants.iter().any(|k| Kinds::Defence.has(*k) || *k == WALL) { guard = guard.max(52); }
        if warned { guard += 20; }
        // men
        let due = self.muster(w).max(1) as i32;
        let mut men = if wants.contains(&BARRACKS) { 78 } else if count(w, BARRACKS) == 0 { 0 } else { ((due - force as i32) * 85 / due).max(5) };
        if warned { men += 15; }
        // the road
        let mut road = if day < 4 { 0 } else { 14 + 10 * self.aggr as i32 };
        if self.may_raid(w).is_some() { road += 35; }
        if self.wants_land(w) { road += 20; }
        match grade { Grade::Open => { goods += 8; guard -= 12; } Grade::Watched => {} _ => { guard += 8; men += 5; } }
        match self.aggr { 0 => { goods += 5; road -= 8; } 2 => { men += 5; road += 6; } _ => {} }
        [goods, guard, men, road]
    }

    /// The needs with what waiting adds to them.
    fn pressing(&self, w: &World) -> Vec<Focus> {
        let needs = self.needs(w);
        let score = |f: Focus| { let waited = w.tick.saturating_sub(self.mind.last[f as usize]) / PLAN_EVERY; if needs[f as usize] <= 0 { 0 } else { needs[f as usize] + (3 * waited as i32).min(45) } };
        let mut order: Vec<Focus> = FOCUSES.into_iter().filter(|&f| score(f) > 0).collect();
        order.sort_by_key(|&f| (std::cmp::Reverse(score(f)), f as u8));
        order
    }

    /// The things that serve a focus, the most useful now first.
    pub(crate) fn choices(&self, w: &World, focus: Focus) -> Vec<Act> {
        let day = w.tick / DAY; let heads = (w.population + Self::force(w)) as i64; let hungry = food_stock(w) < heads * 2;
        let wants = self.wants(w);
        let mut list: Vec<(i32, Act)> = vec![];
        match focus {
            Resources => {
                for (i, &k) in wants.iter().filter(|k| Kinds::Economy.has(**k)).enumerate() { list.push((90 - 6 * i as i32 + if k == FARM && hungry { 30 } else { 0 }, Act::Raise(k))); }
                let short = [(W, 60), (PL, 40), (ST, 50), (TL, 4)].iter().filter(|&&(r, n)| w.stock[r as usize] < n).count() as i32;
                list.push((if food_stock(w) < heads * 5 { 95 } else { 40 + 12 * short }, Act::Buy));
                list.push((if w.season() == 2 { 80 } else if w.season() == 1 { 50 } else { 20 }, Act::Haystack));
                list.push((if day < 6 { 20 } else { 58 }, Act::Improve(Kinds::Economy)));
                if day >= 8 { list.push((35, Act::Study(Kinds::Economy))); }
            }
            Defence => {
                let hall = w.buildings[0].hp / battle::max_hp(TOWN_HALL, w.buildings[0].tier);
                list.push((if hall < 0.8 { 100 } else { 72 }, Act::Mend));
                let missing = self.gaps(w) as i32;
                if missing > 0 { list.push((60 + missing.min(30), Act::Wall)); }
                for &k in wants.iter().filter(|k| matches!(**k, TOWER | KEEP | WALL)) { list.push((if k == WALL { 40 } else { 68 }, Act::Raise(k))); }
                list.push((66 - missing.min(20), Act::Thicken));
                list.push((57, Act::Improve(Kinds::Defence)));
                list.push((50 + self.rng.clone().range(12) as i32, Act::FitOut));
                if day >= 8 { list.push((38, Act::Study(Kinds::Defence))); }
            }
            Soldiers => {
                if wants.contains(&BARRACKS) { list.push((100, Act::Raise(BARRACKS))); }
                if Self::force(w) < self.muster(w) { list.push((80, Act::Recruit)); }
                list.push((62, Act::Improve(Kinds::Army)));
                if day >= 8 { list.push((55, Act::Study(Kinds::Army))); }
            }
            Offence => {
                if self.may_raid(w).is_some() { list.push((80, Act::Raid)); }
                list.push((60, Act::Engine));
                list.push((if self.wants_land(w) { 85 } else { 50 }, Act::Explore));
            }
        }
        list.sort_by_key(|&(score, _)| std::cmp::Reverse(score));
        list.into_iter().map(|(_, act)| act).collect()
    }

    /// One turn: one focus, one deed. When nothing on the list can be done now (no planks, no room), the next most pressing one has the turn.
    pub(super) fn turn(&mut self, w: &mut World) {
        for focus in self.pressing(w) {
            let mut looks = 0;
            for act in self.choices(w, focus) {
                looks += 1; if looks > 8 { break; }
                if self.perform(w, act) {
                    self.mind.focus = Some(focus); self.mind.last[focus as usize] = w.tick;
                    return;
                }
            }
        }
    }

    fn perform(&mut self, w: &mut World, act: Act) -> bool {
        match act {
            Act::Raise(kind) => w.tick >= self.next_build && self.raise(w, kind),
            Act::Improve(part) => w.tick >= self.next_up && self.upgrades(w, part),
            Act::Buy => self.shop(w),
            Act::Haystack => Self::haystack(w),
            Act::Mend => self.mend(w),
            Act::Wall => self.wall_in(w),
            Act::Thicken => self.raise_walls(w),
            Act::FitOut => self.fit_out(w),
            Act::Study(part) => self.study(w, part),
            Act::Recruit => self.recruit(w),
            Act::Engine => self.engine(w),
            Act::Raid => self.consider_raid(w),
            Act::Explore => self.explore(w),
        }
    }

    /// What the lord is busy with, for whoever looks at the village.
    pub fn focus(&self) -> Option<Focus> { self.mind.focus }
}
