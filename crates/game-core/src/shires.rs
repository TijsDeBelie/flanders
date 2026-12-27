//! Territories. The whole land is divided into some eighty of them, each round a marker stone, with a name and a nature. A village has the one its hall stands in; it holds others in one of two ways:
//! * **By building.** `SETTLED` of its buildings stand there. Whoever plays the village then settles the territory (`settle_shire`); when fewer are left, it lapses.
//! * **With soldiers.** An army beside the marker claims it and leaves up to `GARRISON` of its foot soldiers there. They eat like all others; without food one a day walks off, and
//!   outlaws from a camp nearby attack them now and then. When none is left the territory is lost, unless the village has built there.
//!
//! The land of a lord whom the village has brought down is its own at once, but the people there are in revolt (`conquer_shire`). Every day that they get food and gold and see soldiers brings
//! the end of the revolt a day nearer, and everything they lack puts it a day off; when that goes too far they drive the village out. Once calm they are loyal: such a territory stays
//! without soldiers. Soldiers are seen where an army of `WATCHMEN` has been in the last `WATCH` ticks, also one that only walks by on patrol; outlaws keep away from such land too.
//!
//! Under or near most stones there is something for the first who claims the land (`find`): each village finds it once.
//!
//! What lies round the hall pays nothing extra: the village stands on it. Every other territory pays `GOLD` coins a day and something of its nature.
//!
//! Who else holds what is told to a village by the game that holds them all (`set_shires_taken`), and is no part of its state: like the borders (borders.rs) it only decides whether an order is
//! given. A claim is therefore an order as a whole, also for land that the village has grown over: the copies on other computers do not know who else is there.
use super::*;
use std::rc::Rc;

pub const FIELDS: u8 = 0;
pub const WOODS: u8 = 1;
pub const HILLS: u8 = 2;
pub const WATERSIDE: u8 = 3;

/// One marker is looked for in every square of this many metres.
const SQUARE: f32 = 240.0;
/// How far the land of a marker reaches where no other is near, and how much its edge winds.
const REACH: f32 = 215.0;
const WINDING: f32 = 44.0;
/// An army this near a marker stands beside it.
pub const BESIDE: f32 = 14.0;
/// So many buildings make a territory the village's own.
pub const SETTLED: usize = 3;
/// How many soldiers stay, and how few will do.
pub const GARRISON: u32 = 4;
pub const GARRISON_LEAST: u32 = 2;
/// What a territory pays a day: in coins about a twentieth of what a grown village takes in, and of its good what feeds a garrison and some to spare, or the work of a small yard.
pub const GOLD: i32 = 15;
/// The chance a day that outlaws attack a garrison, as a share of that for a mineshaft (`shaft_attack_chance`): there is less to be had.
const ATTACK: f32 = 0.5;

/// What became of a territory (EV_SHIRE's `a`; `b` is the territory).
pub const SHIRE_LAPSED: i32 = 1;
pub const SHIRE_ATTACKED: i32 = 2;
pub const SHIRE_LOST: i32 = 3;
pub const SHIRE_DESERTED: i32 = 4;
pub const SHIRE_CALM: i32 = 5;
pub const SHIRE_ROSE: i32 = 6;
/// The people in revolt did not get what they want: this and the bits of what was missing (`Revolt::missing`).
pub const SHIRE_RESTLESS: i32 = 8;
/// There was something to find there: see `find`.
pub const SHIRE_FOUND: i32 = 16;

/// How many days a revolt lasts when the people have what they want, and at how many they drive the village out.
pub const REVOLT: u8 = 8;
pub const REVOLT_MOST: u8 = 14;
/// What the people of a territory in revolt want every day: the food of eight villagers, and about as many coins as two territories pay.
pub const REVOLT_MEALS: i32 = 200;
pub const REVOLT_GOLD: i32 = 30;
/// How large an army must be to be noticed, and how long its passing is remembered.
pub const WATCHMEN: u32 = 8;
pub const WATCH: u64 = 2 * DAY;

#[derive(Clone, Debug, PartialEq)]
pub struct Shire { pub name: String, pub x: f32, pub y: f32, pub nature: u8 }

impl Shire {
    /// What it pays a day beside the coins: a resource and how much of it.
    pub fn good(&self) -> (u8, i32) { match self.nature { WOODS => (W, 25), HILLS => (ST, 15), WATERSIDE => (FI, 110), _ => (GR, 150) } }
}

/// What there is to find in a territory.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Find { Nothing, Coins(i32), Goods(u8, i32), Soldiers(u32), Map }
/// How far an old map shows the land round its stone.
const MAPPED: f32 = 330.0;

/// What a village finds in a territory when it claims it for the first time.
pub fn find(seed: u64, j: usize) -> Find {
    let Some(s) = shires(seed).list.get(j).cloned() else { return Find::Nothing };
    let (luck, much) = (terrain::h01(seed ^ 0x5D1, j as i32, 0), terrain::h01(seed ^ 0x5D1, j as i32, 1));
    let good = s.good().0; let step = (much * 5.0) as i32;
    match luck {
        v if v < 0.22 => Find::Coins(40 + (much * 7.0) as i32 * 10),
        v if v < 0.44 => Find::Goods(good, if matches!(good, W | ST) { 60 + 10 * step } else { 200 + 50 * step }),
        v if v < 0.60 => Find::Soldiers(2 + (much * 3.0) as u32),
        v if v < 0.72 => Find::Map,
        _ => Find::Nothing,
    }
}

/// The territories of a land, with for every square the marker in it.
pub struct Shires { pub list: Vec<Shire>, squares: Vec<Option<u16>>, seed: u64 }

const N: i32 = (terrain::HALF / SQUARE) as i32;

impl Shires {
    /// The territory that (x, y) lies in; none out at sea and on the Royal March.
    pub fn at(&self, x: f32, y: f32) -> Option<usize> {
        // (the borders follow no ruler)
        let wind = |salt: u64| (terrain::fbm(self.seed ^ salt, x * 0.021, y * 0.021, 2) - 0.5) * WINDING;
        let (x, y) = (x + wind(0x51), y + wind(0x52));
        let (ci, cj) = ((x / SQUARE).floor() as i32 + N, (y / SQUARE).floor() as i32 + N);
        let mut best = (REACH * REACH, None);
        for j in (cj - 1).max(0)..=(cj + 1).min(2 * N - 1) { for i in (ci - 1).max(0)..=(ci + 1).min(2 * N - 1) {
            let Some(k) = self.squares[(j * 2 * N + i) as usize] else { continue };
            let s = &self.list[k as usize]; let d = (s.x - x).powi(2) + (s.y - y).powi(2);
            if d < best.0 { best = (d, Some(k as usize)); }
        } }
        best.1
    }
    /// The marker that somebody at (x, y) stands beside.
    pub fn beside(&self, x: f32, y: f32) -> Option<usize> { self.list.iter().position(|s| (s.x - x).hypot(s.y - y) < BESIDE) }
}

/// The territories of a land, worked out once.
pub fn shires(seed: u64) -> Rc<Shires> {
    thread_local! { static KNOWN: std::cell::RefCell<Vec<Rc<Shires>>> = const { std::cell::RefCell::new(Vec::new()) }; }
    KNOWN.with(|c| {
        if let Some(v) = c.borrow().iter().find(|v| v.seed == seed) { return v.clone(); }
        let v = Rc::new(survey(seed));
        let mut b = c.borrow_mut(); if b.len() > 3 { b.remove(0); } b.push(v.clone());
        v
    })
}

fn survey(seed: u64) -> Shires {
    let sites = terrain::sites(seed);
    let (places, shafts, tunnels) = (terrain::neutrals(seed), terrain::mineshafts(seed), terrain::tunnels(seed));
    let mut out = Shires { list: vec![], squares: vec![None; (4 * N * N) as usize], seed };
    let height = |x: f32, y: f32| terrain::base_height_s(seed, &sites, x, y);
    let wet = |x: f32, y: f32| { let h = height(x, y); h < 1.4 || h < terrain::river_surface_at(seed, &sites, x, y) + 0.3 };
    let fit = |x: f32, y: f32, others: &[Shire]| {
        let near = |px: f32, py: f32, r: f32| (px - x).hypot(py - y) < r;
        x.abs() < terrain::HALF - 90.0 && y.abs() < terrain::HALF - 90.0
            && !others.iter().any(|s| near(s.x, s.y, 110.0)) && !sites.iter().any(|s| near(s.0, s.1, 60.0))
            && !places.iter().any(|p| near(p.1, p.2, 45.0)) && !shafts.iter().any(|p| near(p.1, p.2, 45.0))
            && !tunnels.iter().any(|t| near(t[0], t[1], 30.0) || near(t[2], t[3], 30.0))
            && height(x, y) < 42.0 && terrain::placement_slope(seed, &sites, x, y) < 0.45
            && !wet(x, y) && !(0..6).any(|k| { let a = k as f32 * std::f32::consts::TAU / 6.0; wet(x + a.cos() * 9.0, y + a.sin() * 9.0) })
    };
    for cj in 0..2 * N { for ci in 0..2 * N {
        let found = (0..8).find_map(|turn| {
            let at = |c: i32, salt: u64| (((c - N) as f32 + 0.15 + 0.7 * terrain::h01(seed ^ (salt + turn * 16), ci, cj)) * SQUARE).round();
            let (x, y) = (at(ci, 0x5A1), at(cj, 0x5A2));
            fit(x, y, &out.list).then_some((x, y))
        });
        let Some((x, y)) = found else { continue };
        let round: Vec<(f32, f32)> = [30.0f32, 60.0, 90.0].iter().flat_map(|&r| (0..8).map(move |k| { let a = (k as f32 + r * 0.1) * std::f32::consts::TAU / 8.0; (x + a.cos() * r, y + a.sin() * r) })).collect();
        let share = |of: &dyn Fn(f32, f32) -> f32| round.iter().map(|p| of(p.0, p.1)).sum::<f32>() / round.len() as f32;
        let water = share(&|x, y| f32::from(u8::from(wet(x, y))));
        let slope = |x: f32, y: f32| terrain::placement_slope(seed, &sites, x, y);
        let woods = share(&|x, y| terrain::tree_density(seed, x, y, height(x, y), slope(x, y), &sites));
        let nature = if water > 0.3 { WATERSIDE } else if height(x, y) > 17.0 || share(&slope) > 0.27 { HILLS } else if woods > 0.3 { WOODS } else { FIELDS };
        out.squares[(cj * 2 * N + ci) as usize] = Some(out.list.len() as u16);
        let name = name(seed, out.list.len() as i32, nature, &out.list);
        out.list.push(Shire { name, x, y, nature });
    } }
    out
}

const FIRST: [&str; 48] = ["Alden", "Assel", "Berken", "Bever", "Bosse", "Dender", "Drie", "Eke", "Elze", "Ever", "Gaver", "Gode", "Haze", "Heuse", "Hulster", "Ingel", "Kalle", "Kerse", "Lede", "Lever", "Lisse", "Lovel", "Machel",
    "Merel", "Moer", "Munk", "Nieuwer", "Noker", "Ooster", "Oude", "Pitte", "Roese", "Ruise", "Scheld", "Snelle", "Stave", "Stekel", "Tielt", "Vinke", "Vosse", "Waar", "Wester", "Wille", "Winge", "Wulver", "Zande", "Zomer", "Zwijn"];
const LAST: [&[&str]; 4] = [&["gem", "zele", "velde", "kouter", "akker"], &["hout", "rode", "loo", "bos"], &["berg", "hille", "hove", "kerke"], &["beke", "meers", "donk", "dijk", "brugge"]];

/// A name in the manner of the land, which no other territory has.
fn name(seed: u64, k: i32, nature: u8, others: &[Shire]) -> String {
    let pick = |salt: u64, turn: i32, n: usize| (terrain::h01(seed ^ salt, k, turn) * n as f32) as usize % n;
    let last = LAST[nature as usize];
    (0..).map(|turn| (FIRST[pick(0x5B1, turn, FIRST.len())], last[pick(0x5B2, turn, last.len())]))
        // (the first half once each while they last)
        .enumerate().find(|(turn, (a, b))| !others.iter().any(|s| s.name.starts_with(a) && (*turn < 24 || s.name[a.len()..] == **b)))
        .map(|(_, (a, b))| format!("{a}{b}")).unwrap_or_default()
}

/// A territory that a village holds beside its own.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Held {
    pub shire: u16, pub garrison: [u32; NK], pub since: u64,
    /// When an army of the village was last there.
    pub seen: u64,
    /// How many days the revolt of its people still lasts; 0 when they are calm.
    pub unrest: u8,
    /// It was a fallen lord's: it needs no soldiers and no buildings to stay the village's own.
    pub won: bool,
    /// Whether the village sends food and gold while there is a revolt.
    pub supplied: bool,
}
impl Held {
    pub fn men(&self) -> u32 { self.garrison.iter().sum() }
    fn new(j: usize, garrison: [u32; NK], now: u64) -> Self { Self { shire: j as u16, garrison, since: now, seen: now, unrest: 0, won: false, supplied: true } }
}

/// What the people of a territory in revolt want, and whether the village has it for them now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Revolt { pub days: u8, pub food: bool, pub gold: bool, pub soldiers: bool, pub supplied: bool }
impl Revolt {
    /// What they do not get: bit 0 food, bit 1 gold, bit 2 soldiers.
    pub fn missing(&self) -> u8 { u8::from(!(self.food && self.supplied)) | u8::from(!(self.gold && self.supplied)) << 1 | u8::from(!self.soldiers) << 2 }
}

/// The territories in a snapshot, whether it was one of layout O (lib.rs, layout P), and where the village has looked for what there is to find.
pub(crate) fn read(block: &[u8]) -> Option<(Vec<Held>, bool, Vec<u16>)> {
    if let Ok(now) = bincode::deserialize(block) { return Some(now); }
    // (as it was before there was anything to find, and before there were revolts: each shorter, so that one never reads as the other)
    let searched = |held: &[Held]| held.iter().map(|h| h.shire).collect();
    if let Ok((held, timed)) = bincode::deserialize::<(Vec<Held>, bool)>(block) { let found = searched(&held); return Some((held, timed, found)); }
    let (held, timed): (Vec<(u16, [u32; NK], u64)>, bool) = bincode::deserialize(block).ok()?;
    let held: Vec<Held> = held.into_iter().map(|(j, garrison, since)| Held::new(j as usize, garrison, since)).collect();
    let found = searched(&held); Some((held, timed, found))
}

/// A territory that another village holds: `men` are its garrison, `armies` how many of its soldiers in the field stand beside the marker, and
/// `lived` says that its people hold it by living there. `since` is 0 for the one its hall stands in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Taken { pub shire: u16, pub tag: i32, pub men: u32, pub armies: u32, pub since: u64, pub lived: bool }
impl Taken {
    /// How many men it takes to drive off everybody who stands there, and how many of those fall.
    pub fn storming(&self) -> (u32, u32) { (storming(self.men.saturating_add(self.armies).min(100_000)).0, storming(self.men).1) }
    /// Who keeps a territory that two villages took at the same time: the one whose hall stands there, then the one that was first.
    fn before(&self, other: &Taken) -> bool { (self.since, self.tag) < (other.since, other.tag) }
}

/// Whether what a snapshot says of the territories held can be true: it may come from another player's computer.
pub(crate) fn valid(held: &[Held], found: &[u16], seed: u64, tick: u64, home: Option<usize>) -> bool {
    let n = shires(seed).list.len();
    if found.len() > n || found.iter().any(|&j| j as usize >= n) { return false; }
    // (every number by itself first: a sum of large ones could come out small)
    let garrison = |g: &[u32; NK]| g[..4].iter().all(|&n| n <= GARRISON) && g[4..].iter().all(|&n| n == 0) && g.iter().sum::<u32>() <= GARRISON;
    held.iter().enumerate().all(|(k, h)| (h.shire as usize) < n && home != Some(h.shire as usize) && garrison(&h.garrison) && h.since <= tick && h.seen <= tick
        && h.unrest <= REVOLT_MOST && (h.won || h.unrest == 0) && !held[..k].iter().any(|o| o.shire == h.shire))
}

/// What it takes to drive off a garrison of `men`: that many soldiers must come, and of those so many fall.
pub fn storming(men: u32) -> (u32, u32) { (men * 2 + GARRISON_LEAST, men.div_ceil(2)) }

impl World {
    /// The territory this village stands in.
    pub fn home_shire(&self) -> Option<usize> { shires(self.seed).at(self.ox as f32, self.oy as f32) }
    /// What it holds beside that.
    pub fn shires_held(&self) -> &[Held] { &self.shires_held }
    /// How many of those are not in revolt.
    pub fn shires_in_peace(&self) -> u32 { self.shires_held.iter().filter(|h| h.unrest == 0).count() as u32 }
    pub(crate) fn has_shires(&self) -> bool { !self.shires_held.is_empty() || !self.shires_found.is_empty() }
    pub fn holds_shire(&self, j: usize) -> bool { self.shires_held.iter().any(|h| h.shire as usize == j) || self.home_shire() == Some(j) }
    /// What this village holds, as the others have to respect it.
    pub fn shires_for_others(&self, tag: i32) -> Vec<Taken> {
        let map = shires(self.seed);
        let home = self.home_shire().map(|j| Taken { shire: j as u16, tag, men: 0, armies: 0, since: 0, lived: true });
        let armies = |j: u16| self.dets.iter().filter(|d| d.ally == 0 && map.beside(d.x, d.y) == Some(j as usize)).fold(0u32, |sum, d| d.units.iter().fold(sum, |sum, n| sum.saturating_add(*n)));
        home.into_iter().chain(self.shires_held.iter().map(|h| Taken { shire: h.shire, tag, men: h.men(), armies: armies(h.shire), since: h.since.max(1), lived: h.men() == 0 && !h.won })).collect()
    }
    /// The territory beside whose marker an army of this village stands, free to claim it.
    pub fn stands_at(&self, army: u32) -> Option<usize> {
        let d = self.dets.iter().find(|d| d.id == army && d.ally == 0 && d.state != march::S_FIGHT)?;
        shires(self.seed).beside(d.x, d.y)
    }
    /// Tells the village what others hold.
    pub fn set_shires_taken(&mut self, list: Vec<Taken>) { self.shires_taken = list; }
    pub fn shires_taken(&self) -> &[Taken] { &self.shires_taken }
    pub fn shire_taken(&self, j: usize) -> Option<Taken> { self.shires_taken.iter().filter(|t| t.shire as usize == j).min_by_key(|t| (t.since, t.tag)).copied() }
    /// What this village, whose tag is `tag`, holds although it is somebody else's: word of their claim came after ours.
    pub fn shires_to_yield(&self, tag: i32) -> Vec<usize> {
        self.shires_held.iter().map(|h| Taken { shire: h.shire, tag, men: 0, armies: 0, since: h.since.max(1), lived: false })
            .filter(|ours| self.shires_taken.iter().any(|t| t.shire == ours.shire && t.before(ours))).map(|t| t.shire as usize).collect()
    }

    /// Whether this village may claim a territory: 0 it may, -3 it has it, -8 another holds it and can lose it, -9 it is on another's land.
    pub fn shire_refusal(&self, j: usize) -> i32 {
        if self.holds_shire(j) { return -3; }
        if let Some(t) = self.shire_taken(j) { return if t.lived { -9 } else { -8 }; }
        let map = shires(self.seed);
        let Some(s) = map.list.get(j) else { return -2 };
        if self.held_by(s.x, s.y).is_some() { -9 } else { 0 }
    }

    /// An army claims the territory whose marker it stands beside, after `fallen` of its soldiers fell in driving off somebody else's. 0 done, -1 no such army, -2 no marker here, -3 it is ours,
    /// -4 a fight is on, -5 too few foot soldiers.
    pub fn claim_shire(&mut self, army: u32, fallen: u32) -> i32 {
        let Some(di) = self.dets.iter().position(|d| d.id == army && d.ally == 0) else { return -1 };
        let d = &self.dets[di];
        if d.state == march::S_FIGHT { return -4; }
        let Some(j) = shires(self.seed).beside(d.x, d.y) else { return -2 };
        if self.holds_shire(j) { return -3; }
        let mut units = d.units;
        let mut lost = fallen; for n in &mut units { let k = lost.min(*n); *n -= k; lost -= k; }
        if units[..4].iter().sum::<u32>() < GARRISON_LEAST { return -5; }
        let mut garrison = [0; NK]; let mut left = GARRISON;
        for k in 0..4 { let n = units[k].min(left); garrison[k] = n; units[k] -= n; left -= n; }
        let d = &mut self.dets[di]; d.units = units; d.grp.clear();
        let at = (d.x, d.y);
        if units.iter().all(|&n| n == 0) { self.dets.remove(di); }
        self.shires_held.push(Held::new(j, garrison, self.tick));
        self.reveal(at.0, at.1, 110.0);
        self.look_for_finds(j);
        0
    }

    /// The first time that this village claims a territory it looks round there.
    fn look_for_finds(&mut self, j: usize) {
        if self.shires_found.contains(&(j as u16)) { return; }
        self.shires_found.push(j as u16);
        let cap = self.storage_cap();
        match find(self.seed, j) {
            Find::Nothing => return,
            Find::Coins(n) => self.gain(ledger::EX_OTHER, GD, n, cap),
            Find::Goods(r, n) => self.gain(ledger::EX_OTHER, r, n, cap),
            Find::Soldiers(n) => self.army[0] = self.army[0].saturating_add(n),
            Find::Map => { let map = shires(self.seed); self.reveal(map.list[j].x, map.list[j].y, MAPPED); }
        };
        self.push_event(EV_SHIRE, SHIRE_FOUND, j as i32);
    }

    /// How many buildings stand in every territory: houses, workplaces and towers, not what only runs through it.
    fn built_in_shires(&self) -> Vec<usize> {
        let map = shires(self.seed); let mut of = vec![0; map.list.len()];
        for b in self.buildings.iter().skip(1).filter(|b| !is_edit(b.kind) && !matches!(b.kind, ROAD | BRIDGE | WALL | GATE | DRAWBRIDGE | MOAT | RIVER)) {
            if let Some(j) = map.at(b.x, b.y) { of[j] += 1; }
        }
        of
    }
    /// How many of its buildings stand in this territory.
    pub fn built_in_shire(&self, j: usize) -> usize { self.built_in_shires().get(j).copied().unwrap_or(0) }
    /// The territories that this village has grown into and that nobody holds.
    pub fn shires_to_settle(&self) -> Vec<usize> {
        self.built_in_shires().into_iter().enumerate().filter(|&(j, n)| n >= SETTLED && self.shire_refusal(j) == 0).map(|(j, _)| j).collect()
    }
    /// Takes a territory that the village has grown into: 0 done, -2 no such territory, -3 it is ours, -6 too little stands there.
    pub fn settle_shire(&mut self, j: usize) -> i32 {
        if j >= shires(self.seed).list.len() { return -2; }
        if self.holds_shire(j) { return -3; }
        if self.built_in_shire(j) < SETTLED { return -6; }
        self.shires_held.push(Held::new(j, [0; NK], self.tick));
        self.look_for_finds(j);
        0
    }

    /// Takes a territory of a lord whom the village has brought down; its people rise at once. 0 done, -2 no such territory, -3 it is ours.
    pub fn conquer_shire(&mut self, j: usize) -> i32 {
        let map = shires(self.seed); let Some(s) = map.list.get(j) else { return -2 };
        if self.holds_shire(j) { return -3; }
        self.shires_held.push(Held { unrest: REVOLT, won: true, ..Held::new(j, [0; NK], self.tick) });
        self.reveal(s.x, s.y, 110.0);
        0
    }
    /// Ends a revolt at once, with so many soldiers to hold the land (for pictures and tests).
    #[doc(hidden)]
    pub fn calm_shire(&mut self, j: usize, men: usize) {
        for h in self.shires_held.iter_mut().filter(|h| h.shire as usize == j) { h.unrest = 0; h.garrison[0] = men as u32; }
    }
    /// Sends food and gold to the people in revolt there every day, or stops that. 0 done, -3 there is no revolt of ours.
    pub fn supply_shire(&mut self, j: usize, on: bool) -> i32 {
        let Some(h) = self.shires_held.iter_mut().find(|h| h.shire as usize == j && h.unrest > 0) else { return -3 };
        h.supplied = on; 0
    }
    /// The revolt in a territory of this village, if there is one.
    pub fn revolt(&self, j: usize) -> Option<Revolt> { self.shires_held.iter().find(|h| h.shire as usize == j && h.unrest > 0).map(|h| self.revolt_of(h)) }
    fn revolt_of(&self, h: &Held) -> Revolt {
        Revolt { days: h.unrest, food: self.food() >= REVOLT_MEALS, gold: self.stock[GD as usize] >= REVOLT_GOLD, soldiers: self.patrolled(h), supplied: h.supplied }
    }
    /// Whether soldiers have been there lately.
    fn patrolled(&self, h: &Held) -> bool { self.tick - h.seen < WATCH }
    /// A day of a revolt: they get what there is for them. What becomes of it is told; false when they have driven the village out.
    fn revolt_day(&mut self, h: &mut Held) -> bool {
        let now = self.revolt_of(h); let missing = now.missing();
        if missing & 1 == 0 { self.eat_units(REVOLT_MEALS as i64 * self.meal_units() as i64); }
        if missing & 2 == 0 { self.stock[GD as usize] -= REVOLT_GOLD; }
        h.unrest = if missing == 0 { h.unrest - 1 } else { h.unrest + missing.count_ones() as u8 };
        let what = if h.unrest == 0 { SHIRE_CALM } else if h.unrest > REVOLT_MOST { SHIRE_ROSE } else if missing > 0 { SHIRE_RESTLESS + missing as i32 } else { return true };
        self.push_event(EV_SHIRE, what, h.shire as i32);
        what != SHIRE_ROSE
    }

    /// Calls a garrison home. The territory is given up, unless it is to be kept (`keep`) and the village has built there. 0 given up, 1 kept, -3 it is not ours to give.
    pub fn leave_shire(&mut self, j: usize, keep: bool) -> i32 {
        let Some(k) = self.shires_held.iter().position(|h| h.shire as usize == j) else { return -3 };
        for (n, g) in self.army.iter_mut().zip(&mut self.shires_held[k].garrison) { *n = n.saturating_add(*g); *g = 0; }
        if keep && self.built_in_shire(j) >= SETTLED { return 1; }
        self.shires_held.remove(k);
        0
    }
    /// Another village has driven off the garrison here.
    pub fn lose_shire(&mut self, j: usize) { self.shires_held.retain(|h| h.shire as usize != j); }

    /// Once a day: every territory pays, garrisons eat (`appetite`), desert when there is nothing to eat, and are attacked.
    pub(crate) fn shires_step(&mut self) {
        if self.shires_held.is_empty() { return; }
        if self.tick % 10 == 0 {
            let map = shires(self.seed);
            for d in self.dets.iter().filter(|d| d.ally == 0 && d.units.iter().sum::<u32>() >= WATCHMEN) {
                let Some(j) = map.at(d.x, d.y) else { continue };
                if let Some(h) = self.shires_held.iter_mut().find(|h| h.shire as usize == j) { h.seen = self.tick; }
            }
        }
        if self.tick % DAY != 0 { return; }
        let (day, cap, hungry) = (self.tick / DAY, self.storage_cap(), self.food() == 0);
        let (map, built) = (shires(self.seed), self.built_in_shires());
        for h in std::mem::take(&mut self.shires_held) {
            let (j, s) = (h.shire as usize, &map.list[h.shire as usize]);
            let mut h = h;
            if h.unrest > 0 { if self.revolt_day(&mut h) { self.shires_held.push(h); } continue; }
            let ours = h.won || built[j] >= SETTLED;
            if h.men() == 0 && !ours { self.push_event(EV_SHIRE, SHIRE_LAPSED, j as i32); continue; }
            let (r, n) = s.good();
            self.gain(ledger::EX_OTHER, GD, GOLD, cap); self.gain(ledger::EX_OTHER, r, n, cap);
            let what = if h.men() == 0 { 0 }
                else if hungry { if let Some(n) = h.garrison.iter_mut().rev().find(|n| **n > 0) { *n -= 1; } SHIRE_DESERTED }
                else {
                    let near = self.nearest_outlaws(s.x, s.y);
                    let attacked = near < wilds::OUTLAW_REACH && !self.patrolled(&h) && terrain::h01(self.seed ^ 0x5C1, j as i32, day as i32) < ATTACK * World::shaft_attack_chance(near, h.men());
                    if attacked { let mut fall = h.men().div_ceil(2); for n in &mut h.garrison { let k = fall.min(*n); *n -= k; fall -= k; } SHIRE_ATTACKED } else { 0 }
                };
            let lost = what != 0 && h.men() == 0 && !ours;
            if what != 0 { self.push_event(EV_SHIRE, if lost { SHIRE_LOST } else { what }, j as i32); }
            if !lost { self.shires_held.push(h); }
        }
    }
    /// The soldiers who hold territories: they eat like all others.
    pub(crate) fn shire_guards(&self) -> u32 { self.shires_held.iter().map(Held::men).sum() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rich() -> World { let mut w = World::new(1337, 0, 0); w.stock = [30000; N_RES]; w.cheat(3, 0, 0); w }
    /// An army of so many spearmen beside a free marker, and which one.
    fn army_at_a_marker(w: &mut World, men: u32) -> (u32, usize) {
        let map = shires(w.seed);
        let j = (0..map.list.len()).filter(|&j| w.shire_refusal(j) == 0 && !w.in_territory(map.list[j].x, map.list[j].y))
            .min_by(|&a, &b| w.nearest_outlaws(map.list[b].x, map.list[b].y).total_cmp(&w.nearest_outlaws(map.list[a].x, map.list[a].y))).unwrap();
        w.army[0] += men; let id = w.det_form(&[men, 0, 0, 0, 0, 0]); assert!(id > 0);
        let d = w.dets.iter_mut().find(|d| d.id == id).unwrap(); d.x = map.list[j].x + 5.0; d.y = map.list[j].y;
        (id, j)
    }

    #[test]
    fn every_land_is_divided_into_territories_of_all_natures() {
        for seed in [1337, 7, 42, 4242, 99] {
            let map = shires(seed); let mut of = [0; 4];
            for (k, s) in map.list.iter().enumerate() {
                of[s.nature as usize] += 1;
                assert_eq!(map.at(s.x, s.y), Some(k), "a marker stands in its own territory");
                assert!(terrain::base_height(seed, s.x, s.y) > 1.4 && !s.name.is_empty());
                assert!(!map.list[..k].iter().any(|o| o.name == s.name || (o.x - s.x).hypot(o.y - s.y) < 100.0), "{}", s.name);
            }
            let share = |of: u8| map.list.iter().filter(|s| s.nature == of).count();
            println!("{seed}: {} territories {of:?} {:?}", map.list.len(), map.list.iter().take(9).map(|s| s.name.as_str()).collect::<Vec<_>>());
            assert!((45..=110).contains(&map.list.len()) && (0..4).all(|k| share(k) >= 4), "{seed}: {} {of:?}", map.list.len());
            for &(x, y) in &terrain::sites(seed) { assert!(map.at(x, y).is_some(), "a village stands in a territory: {seed} {x} {y}"); }
        }
    }

    #[test]
    fn an_army_claims_a_territory_which_pays_until_it_is_given_up() {
        let mut w = rich(); let (id, j) = army_at_a_marker(&mut w, 10);
        assert!(!w.holds_shire(j));
        assert_eq!((w.claim_shire(id, 0), w.claim_shire(id, 0), w.shire_refusal(j)), (0, -3, -3));
        assert_eq!((w.dets[0].units[0], w.shires_held()[0].men(), w.shire_guards()), (6, 4, 4));
        let s = shires(w.seed).list[j].clone(); let (r, n) = s.good();
        w.stock = [100; N_RES]; let before = w.stock; w.tick = DAY; w.shires_step();
        assert_eq!((w.stock[GD as usize] - before[GD as usize], w.stock[r as usize] - before[r as usize]), (GOLD, n));
        let home = w.army[0];
        assert_eq!((w.leave_shire(j, true), w.army[0], w.holds_shire(j), w.leave_shire(j, true)), (0, home + 4, false, -3));
        assert_eq!((w.settle_shire(j), w.settle_shire(999)), (-6, -2), "where nothing is built only soldiers hold land");
    }

    #[test]
    fn what_a_village_grows_over_is_its_own_until_it_shrinks() {
        let mut w = rich(); let map = shires(w.seed);
        assert!(w.shires_held().is_empty() && w.home_shire().is_some());
        let at = (0..map.list.len()).filter(|&j| w.home_shire() != Some(j)).min_by(|&a, &b| map.list[a].x.hypot(map.list[a].y).total_cmp(&map.list[b].x.hypot(map.list[b].y))).unwrap();
        let s = &map.list[at];
        for k in 0..SETTLED {
            assert!(!w.shires_to_settle().contains(&at) && w.settle_shire(at) == -6);
            let mut house = w.buildings[0].clone(); house.kind = HOUSE; house.x = s.x + 9.0 * k as f32; house.y = s.y; w.buildings.push(house);
        }
        assert!(w.shires_to_settle().contains(&at));
        w.set_shires_taken(vec![Taken { shire: at as u16, tag: 7, men: 3, armies: 0, since: 9, lived: false }]);
        assert!(!w.shires_to_settle().contains(&at) && w.shire_refusal(at) == -8);
        w.set_shires_taken(vec![]);
        assert_eq!((w.settle_shire(at), w.settle_shire(at)), (0, -3));
        w.tick = DAY; w.shires_step(); assert!(w.holds_shire(at));
        w.buildings.pop(); w.events.clear(); w.tick = 2 * DAY; w.shires_step();
        assert!(!w.holds_shire(at)); assert_eq!(w.events[..3], [EV_SHIRE, SHIRE_LAPSED, at as i32]);
    }

    #[test]
    fn the_first_to_claim_a_territory_finds_what_is_there_once() {
        let kinds = |seed: u64| (0..shires(seed).list.len()).fold([0; 5], |mut of, j| { of[match find(seed, j) { Find::Nothing => 0, Find::Coins(_) => 1, Find::Goods(..) => 2, Find::Soldiers(_) => 3, Find::Map => 4 }] += 1; of });
        for seed in [1337, 7, 42] { let of = kinds(seed); println!("{seed}: {of:?}"); assert!(of.iter().all(|&n| n >= 2) && of[0] * 2 < of.iter().sum::<i32>(), "{of:?}"); }
        let mut w = rich(); let map = shires(w.seed);
        for j in 0..map.list.len() {
            if w.home_shire() == Some(j) { continue; }
            w.stock = [100; N_RES]; w.events.clear();
            let (before, men) = (w.stock, w.army[0]); w.army[0] += 4; let id = w.det_form(&[4, 0, 0, 0, 0, 0]);
            let d = w.dets.iter_mut().find(|d| d.id == id).unwrap(); d.x = map.list[j].x + 5.0; d.y = map.list[j].y;
            assert_eq!(w.claim_shire(id, 0), 0);
            let (coins, goods) = (w.stock[GD as usize] - before[GD as usize], (0..N_RES).filter(|&r| r != GD as usize).map(|r| w.stock[r] - before[r]).sum::<i32>());
            let got = (coins, goods, w.army[0] - men, w.events.first() == Some(&EV_SHIRE));
            assert_eq!(got, match find(w.seed, j) { Find::Nothing => (0, 0, 0, false), Find::Coins(n) => (n, 0, 0, true), Find::Goods(_, n) => (0, n, 0, true), Find::Soldiers(n) => (0, 0, n, true), Find::Map => (0, 0, 0, true) }, "{j}");
            // given up and claimed again there is nothing more
            w.leave_shire(j, false); let kept = w.stock; w.look_for_finds(j); assert_eq!(w.stock, kept);
        }
        let again = world_restore(&w.snapshot()).unwrap(); assert_eq!((&again.shires_found, again.state_hash()), (&w.shires_found, w.state_hash()), "it is remembered without any land");
    }

    #[test]
    fn calm_land_adds_to_the_renown() {
        let mut w = rich(); let (id, _) = army_at_a_marker(&mut w, 4); let before = w.renown();
        assert_eq!(w.claim_shire(id, 0), 0); assert_eq!(w.renown(), before + crate::realm::SHIRE_RENOWN);
        w.shires_held[0].unrest = 3; assert_eq!(w.renown(), before);
    }

    #[test]
    fn a_hungry_garrison_walks_off_one_by_one() {
        let mut w = rich(); let (id, j) = army_at_a_marker(&mut w, 4); assert_eq!(w.claim_shire(id, 0), 0);
        assert!(w.dets.is_empty(), "all of them stay");
        w.stock = [0; N_RES]; w.meal_credit = 0;
        for day in 1..=4 { assert!(w.holds_shire(j), "{day}"); w.stock = [0; N_RES]; w.tick = day * DAY; w.shires_step(); }
        assert!(!w.holds_shire(j));
    }

    #[test]
    fn the_land_out_there_belongs_to_whoever_holds_the_territory() {
        let mut w = rich(); let map = shires(w.seed);
        let (j, s) = map.list.iter().enumerate().find(|(_, s)| s.x.hypot(s.y) > TERRITORY_MAX + 60.0).unwrap();
        assert_eq!(w.held_by(s.x, s.y), None);
        w.set_shires_taken(vec![Taken { shire: j as u16, tag: 7, men: 4, armies: 0, since: 1, lived: false }, Taken { shire: w.home_shire().unwrap() as u16, tag: 7, men: 4, armies: 0, since: 1, lived: false }]);
        assert_eq!((w.held_by(s.x, s.y), w.can_place(HOUSE, s.x as i32, s.y as i32)), (Some(7), -41));
        assert_eq!(w.held_by(20.0, 0.0), None, "nobody has a say in what is built round the hall");
    }

    #[test]
    fn what_others_hold_can_be_taken_unless_they_live_there() {
        let mut w = rich(); let (id, j) = army_at_a_marker(&mut w, 10);
        assert_eq!((w.stands_at(id), w.stands_at(id + 1)), (Some(j), None));
        w.claim_shire(id, 0); let told = w.shires_for_others(5);
        assert!(told[0].lived && !told[1].lived, "the hall's own territory is safe");
        assert_eq!((told[1].men, told[1].armies, told[1].storming()), (4, 6, (22, 2)), "whoever stands beside the marker helps to hold it");
        w.shires_held[0].garrison = [0; NK]; assert!(w.shires_for_others(5)[1].lived);
        w.lose_shire(j); w.dets.clear(); w.conquer_shire(j); let told = w.shires_for_others(5);
        assert!(!told[1].lived && told[1].storming() == (2, 0), "a conquered one without soldiers is anybody's");
        let mut w = rich(); w.set_shires_taken(told);
        assert_eq!(w.shire_refusal(j), if w.home_shire() == Some(j) { -3 } else { -8 });
    }

    #[test]
    fn of_two_who_took_a_territory_the_first_keeps_it() {
        let mut w = rich(); w.tick = 500; let (id, j) = army_at_a_marker(&mut w, 6); w.claim_shire(id, 0);
        let mut yields = |since: u64, tag: i32| { w.set_shires_taken(vec![Taken { shire: j as u16, tag, men: 4, armies: 0, since, lived: false }]); !w.shires_to_yield(5).is_empty() };
        assert!(yields(0, 9) && yields(499, 9) && yields(500, 4) && !yields(500, 6) && !yields(501, 4));
        let other = w.shires_for_others(5); assert_eq!((other.len(), other[0].since, other[1].since, other[1].men), (2, 0, 500, 4));
    }

    #[test]
    fn territories_are_saved_and_counted() {
        let mut w = rich(); let (old, empty) = (w.snapshot(), w.state_hash());
        let (id, j) = army_at_a_marker(&mut w, 9); w.claim_shire(id, 1);
        assert_ne!(w.state_hash(), empty);
        let again = world_restore(&w.snapshot()).unwrap();
        assert_eq!((again.shires_held(), again.state_hash()), (w.shires_held(), w.state_hash()));
        assert!(again.holds_shire(j) && again.snapshot() == w.snapshot() && w.dets[0].units[0] == 4);
        assert!(world_restore(&old).unwrap().shires_held().is_empty());
        w.enable_build_time(); let again = world_restore(&w.snapshot()).unwrap();
        assert!(again.build_time() && again.holds_shire(j) && again.state_hash() == w.state_hash());
    }

    #[test]
    fn a_snapshot_with_impossible_garrisons_is_refused() {
        let mut w = rich(); w.tick = 500; let (id, _) = army_at_a_marker(&mut w, 6); w.claim_shire(id, 0);
        let (good, home) = (w.shires_held[0], w.home_shire());
        let mut with = |held: Vec<Held>| { w.shires_held = held; world_restore(&w.snapshot()).is_some() };
        assert!(with(vec![good]));
        for garrison in [[1 << 31, 1 << 31, 0, 0, 0, 0], [5, 0, 0, 0, 0, 0], [3, 2, 0, 0, 0, 0], [0, 0, 0, 0, 1, 0]] { assert!(!with(vec![Held { garrison, ..good }]), "{garrison:?}"); }
        assert!(!with(vec![good, good]) && !with(vec![Held { shire: 999, ..good }]) && !with(vec![Held { since: 501, ..good }]));
        assert!(!with(vec![Held { seen: 501, ..good }]) && !with(vec![Held { unrest: 3, ..good }]) && !with(vec![Held { unrest: 99, won: true, ..good }]) && with(vec![Held { unrest: 3, won: true, ..good }]));
        let home = home.unwrap() as u16; assert!(!with(vec![Held { shire: home, ..good }]), "its own territory is no entry");
    }

    #[test]
    fn the_people_of_a_fallen_lord_are_won_over_with_food_gold_and_soldiers() {
        let day = |w: &mut World| { w.stock = [3000; N_RES]; for _ in 0..DAY { w.step(); } w.shires_held.first().map(|h| h.unrest) };
        let told = |w: &mut World| w.take_events().chunks_exact(4).filter(|e| e[0] == EV_SHIRE).map(|e| e[1]).collect::<Vec<_>>();
        let mut w = rich(); let (id, j) = army_at_a_marker(&mut w, 10);
        assert_eq!((w.conquer_shire(j), w.conquer_shire(j), w.conquer_shire(9999)), (0, -3, -2));
        assert!(w.holds_shire(j) && w.shires_for_others(1).iter().any(|t| t.shire as usize == j && t.men == 0));
        let again = world_restore(&w.snapshot()).unwrap(); assert_eq!((again.revolt(j), again.state_hash()), (w.revolt(j), w.state_hash()));
        // everything they want: a day less every day, and in the end they are loyal without soldiers
        for left in (0..REVOLT).rev() { assert_eq!(day(&mut w), Some(left)); }
        assert_eq!(told(&mut w), [SHIRE_CALM]); assert_eq!(w.revolt(j), None);
        w.dets.retain(|d| d.id != id); day(&mut w); day(&mut w); day(&mut w); assert!(w.holds_shire(j) && told(&mut w).is_empty());
        // no soldiers: they remember the last for two days, then it grows until they drive us out
        let mut w = rich(); w.conquer_shire(j);
        assert_eq!((day(&mut w), day(&mut w), day(&mut w)), (Some(REVOLT - 1), Some(REVOLT), Some(REVOLT + 1)));
        assert_eq!(told(&mut w), [SHIRE_RESTLESS + 4; 2]);
        // nothing at all: that goes fast
        assert_eq!(w.supply_shire(j, false), 0); assert_eq!(w.revolt(j).unwrap().missing(), 7);
        assert_eq!((day(&mut w), day(&mut w)), (Some(REVOLT + 4), None)); assert!(!w.holds_shire(j)); assert_eq!(told(&mut w), [SHIRE_RESTLESS + 7, SHIRE_ROSE]);
    }

    #[test]
    fn a_patrol_that_walks_by_is_remembered() {
        let mut w = rich(); let (id, j) = army_at_a_marker(&mut w, 8); w.conquer_shire(j); w.tick = 10 * DAY;
        assert!(!w.revolt(j).unwrap().soldiers); w.shires_step(); assert!(w.revolt(j).unwrap().soldiers);
        w.dets.iter_mut().find(|d| d.id == id).unwrap().units[0] = 7; w.tick += WATCH; w.shires_held[0].unrest = REVOLT; w.shires_step();
        assert!(!w.revolt(j).unwrap().soldiers, "seven are too few");
    }

    #[test]
    fn saves_of_before_the_revolts_are_still_read() {
        let block = bincode::serialize(&(vec![(5u16, [1u32, 2, 0, 0, 0, 0], 77u64), (9, [0; NK], 80)], true)).unwrap();
        assert_eq!(read(&block), Some((vec![Held::new(5, [1, 2, 0, 0, 0, 0], 77), Held::new(9, [0; NK], 80)], true, vec![5, 9])));
        let new = (vec![Held { unrest: 3, won: true, ..Held::new(5, [0; NK], 9) }], false);
        assert_eq!(read(&bincode::serialize(&new).unwrap()), Some((new.0.clone(), new.1, vec![5])));
        let new = (new.0, new.1, vec![5u16, 7]);
        assert_eq!(read(&bincode::serialize(&new).unwrap()), Some(new));
    }

    /// Four soldiers eat no more than what the fields or the waterside they hold bring in.
    #[test]
    fn a_garrison_costs_less_than_its_territory_pays() {
        let eaten = |guards: bool| {
            let mut w = rich(); w.shires_found = (0..shires(w.seed).list.len() as u16).collect(); if guards { let (id, _) = army_at_a_marker(&mut w, 4); w.claim_shire(id, 0); }
            let food = |w: &World| w.food_units(); w.population = 20;
            let before = food(&w); for _ in 0..DAY - 1 { w.rng = Rng(5); w.step(); } before - food(&w)
        };
        let (with, without) = (eaten(true), eaten(false)); let grain = (with - without) as f32 / 15.0;
        assert!((100.0..150.0).contains(&grain), "{grain}");
    }
}
