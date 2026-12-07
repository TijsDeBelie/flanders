//! Companies: the soldiers of one kind from one army, at most `CO_MAX` of them, ordered about as one block.
//!
//! A company with an order of its own (`mode` HOLD, FOCUS or FALL_BACK) marches as a formed block: a front of `files` soldiers and as many ranks as it takes. Its front's middle (`cx`, `cy`)
//! walks the route to the goal at the pace of its slowest soldier and turns slowly towards where it should face, and every soldier walks to his place in the ranks. Until a foe is close
//! (`contact`) a soldier keeps his place; then he fights as he always did (see battle.rs), and the ranks behind close up as men fall, because places are given out again from the front each
//! step to whoever is nearest.
//!
//! No place in the ranks is ever inside a building, a wall or fence, a field or water: the front is fitted to the free width where it stands (`co_fit`: a narrow street turns the block into a
//! column), and a place that would fall inside something slides along its rank, or back to a rank behind (`co_slots`). The obstacles are the same ones the march's soldiers use (members.rs).
//!
//! A company without an order of its own follows its troop group's order (tactics.rs) exactly as before. Companies are worked out from the battle's soldiers when they first appear
//! (`ensure_companies`), so every way soldiers enter a fight (a raid, an army that joins, reinforcements, guests) gets them the same way.
use super::*;
use crate::members::Obst;
use crate::military::{Battle, Unit};
use crate::tactics::{AGGRESSIVE, DEFENSIVE, FALL_BACK, FOCUS, HOLD};
use crate::world_math::{atan2, cos, hypot, sin};
use std::f32::consts::{PI, TAU};

/// At most this many soldiers in one company.
pub const CO_MAX: usize = 30;
/// Flags: archers do not shoot (unless a foe is upon them); the block stands twice as deep on half the front.
pub const HOLD_FIRE: u8 = 1;
pub const DOUBLE_RANK: u8 = 2;
/// `co_order` mode that only sets the flags and leaves the order as it is.
pub const SET_FLAGS: u8 = 8;
/// Numbers per company in `battle_companies_flat`.
pub const CO_STRIDE: usize = 17;
/// How close a foe must come before a soldier on foot leaves his place to fight (beyond his weapon's reach).
pub const CONTACT: f32 = 2.5;
/// How far around an attack's point the company goes for the enemy once it has marched there.
pub const FOCUS_REACH: f32 = 8.0;
/// How fast a block turns (radians a second).
const TURN_RATE: f32 = 0.9;
/// A block waits for its stragglers when they are on average this far from their places.
const STRAGGLE: f32 = 2.2;
/** ... but no longer than this at a time: they catch up on the march (the block goes at 85% of the slowest one's pace). */
const MAX_WAIT: f32 = 2.5;
/// No more companies than this in one battle (a guard against a flood of tiny ones).
const MAX_COMPANIES: usize = 600;
/// The longest route a block keeps.
const MAX_ROUTE: usize = 64;

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Company {
    pub side: u8, pub kind: u8, pub det: u32,
    pub mode: u8,              // 0 none (the group's order), HOLD (march there and stand), FOCUS (march there and attack), FALL_BACK
    pub stance: u8,            // 0, AGGRESSIVE or DEFENSIVE
    pub flags: u8,             // HOLD_FIRE | DOUBLE_RANK
    pub files: u8,             // the front it should have (before DOUBLE_RANK and the fit to the free width)
    pub gx: f32, pub gy: f32,  // the goal: where the middle of the front should stand
    pub gfx: f32, pub gfy: f32, // which way it should face there
    pub cx: f32, pub cy: f32,  // the middle of the front now
    pub fx: f32, pub fy: f32,  // which way it faces now
    pub route: Vec<[f32; 2]>,  // the way still to go (the goal is the last point)
    pub calm: f32,             // seconds since one of its soldiers was last in contact with a foe
    pub waited: f32,           // seconds it has stood waiting for its stragglers (it goes on after `MAX_WAIT`)
}

/// The room a soldier of this kind takes in the ranks: across, front to back, and the margin level for obstacles (riders need more, see members.rs).
pub(crate) fn spacing(kind: u8) -> (f32, f32, u8) {
    match kind { 3 => (2.0, 2.6, 3), 1 => (1.3, 1.5, 0), _ => (1.15, 1.35, 0) }
}

/// The front a fresh company stands on.
fn default_files(kind: u8, n: usize) -> u8 {
    let w = match kind { 3 => 6, _ => 10 };
    w.min(n.max(1)) as u8
}

/// The troop group a kind belongs to (the same as tactics::order_for).
pub(crate) fn group_of(kind: u8) -> usize { match kind { 1 => 1, 3 => 2, 4 | 5 => 3, _ => 0 } }

/// Can this soldier stand in a company? Not a boss, an engine, a villager called to arms, or a guard of a tower or the hall: those keep their own ways.
pub(crate) fn eligible(u: &Unit) -> bool {
    u.alive && u.boss == 0 && u.kind <= 3 && !(u.side == 0 && !u.from_army && u.det == 0)
}

/// Is this soldier with his company now (alive, not running, not up on a wall post)?
fn present(b: &Battle, i: usize, id: u16) -> bool {
    let u = &b.units[i];
    u.co == id && u.alive && eligible(u) && b.rout.get(i).copied().unwrap_or(0.0) <= 0.0 && !(u.held && u.pelev > 0.0) && u.climb <= 0.0 && !u.wading
}

fn turn_towards(fx: f32, fy: f32, tx: f32, ty: f32, most: f32) -> (f32, f32) {
    let (a, t) = (atan2(fy, fx), atan2(ty, tx));
    let mut d = t - a;
    while d > PI { d -= TAU; }
    while d < -PI { d += TAU; }
    let a = a + d.clamp(-most, most);
    (cos(a), sin(a))
}

fn round8(v: f32) -> f32 { (v * 8.0).round() / 8.0 }

impl Battle {
    /// Give every soldier who can stand in a company and has none yet a company: one of his army and kind that has room, else a new one. Called each step (cheap when nobody is new).
    pub(crate) fn ensure_companies(&mut self) {
        if !self.units.iter().any(|u| u.co == 0 && eligible(u)) { return; }
        let n = self.units.len();
        let mut done = vec![false; n];
        for i in 0..n {
            if done[i] || self.units[i].co != 0 || !eligible(&self.units[i]) { continue; }
            let (side, det, kind) = (self.units[i].side, self.units[i].det, self.units[i].kind);
            let group: Vec<usize> = (i..n).filter(|&j| !done[j] && self.units[j].co == 0 && eligible(&self.units[j]) && self.units[j].side == side && self.units[j].det == det && self.units[j].kind == kind).collect();
            for &j in &group { done[j] = true; }
            let mut rest = group.as_slice();
            // top up a company of the same army and kind that has room
            for (ci, c) in self.tactics.companies.iter().enumerate() {
                if rest.is_empty() { break; }
                if c.side != side || c.det != det || c.kind != kind { continue; }
                let id = (ci + 1) as u16;
                let have = self.units.iter().filter(|u| u.co == id && u.alive).count();
                let take = CO_MAX.saturating_sub(have).min(rest.len());
                for &j in &rest[..take] { self.units[j].co = id; }
                rest = &rest[take..];
            }
            while !rest.is_empty() {
                if self.tactics.companies.len() >= MAX_COMPANIES { return; }
                let take = rest.len().min(CO_MAX);
                let id = (self.tactics.companies.len() + 1) as u16;
                let (mut mx, mut my) = (0.0f32, 0.0f32);
                for &j in &rest[..take] { self.units[j].co = id; mx += self.units[j].x; my += self.units[j].y; }
                let (mx, my) = (mx / take as f32, my / take as f32);
                // it faces the enemy: the attackers towards the village, the defenders towards where the attackers formed up
                let (fx, fy) = if side == 1 { (cos(self.angle + PI), sin(self.angle + PI)) } else {
                    let (dx, dy) = (self.spawn[0] - mx, self.spawn[1] - my); let l = hypot(dx, dy);
                    if l > 1e-3 { (dx / l, dy / l) } else { (1.0, 0.0) }
                };
                let files = default_files(kind, take);
                self.tactics.companies.push(Company { side, kind, det, files, cx: mx, cy: my, fx, fy, gx: mx, gy: my, gfx: fx, gfy: fy, calm: 99.0, ..Company::default() });
                rest = &rest[take..];
            }
        }
    }

    /// The middle of a company's soldiers who are with it, and how many there are.
    pub(crate) fn company_middle(&self, id: u16) -> Option<(f32, f32, usize)> {
        let (mut x, mut y, mut n) = (0.0f32, 0.0f32, 0usize);
        for (i, u) in self.units.iter().enumerate() { if present(self, i, id) { x += u.x; y += u.y; n += 1; } }
        (n > 0).then(|| (x / n as f32, y / n as f32, n))
    }
}

impl World {
    /// Can a soldier (margin level `lvl`) stand here?
    pub(crate) fn co_free(&self, o: &Obst, x: f32, y: f32, lvl: u8) -> bool {
        x.is_finite() && y.is_finite() && x.abs() <= MAP_LIMIT && y.abs() <= MAP_LIMIT && !self.blocked_with(o, x, y, crate::members::margin(lvl))
    }

    /// How far from (x, y) one may stand along (ux, uy), at most `want`, stopping short of the first blocked place.
    fn co_reach(&self, o: &Obst, x: f32, y: f32, ux: f32, uy: f32, want: f32, lvl: u8) -> f32 {
        let mut free = 0.0f32; let mut t = 0.4f32;
        loop {
            let s = t.min(want);   // (steps of 0.4, and the last one exactly at `want`)
            if !self.co_free(o, x + ux * s, y + uy * s, lvl) { break; }
            free = s; if s >= want { break; } t += 0.4;
        }
        free
    }

    /// Where a block of `n` soldiers of this kind can stand with its front's middle near (cx, cy) facing (fx, fy), and on how wide a front (at most `want` files): the middle moves out of
    /// anything it is in, and the front shrinks to the free width there (a street makes a column).
    pub(crate) fn co_fit(&self, o: &Obst, cx: f32, cy: f32, fx: f32, fy: f32, want: usize, n: usize, kind: u8, settle: bool) -> (f32, f32, usize) {
        let want = want.clamp(1, CO_MAX).min(n.max(1));
        let first = self.co_fit_at(o, cx, cy, fx, fy, want, kind);
        if first.2 >= want || !settle { return first; }   // (on the march a block narrows through a gap and widens after it)
        // a front that is told to stand across a row of houses stands just in front of it or just behind it, where the whole front fits, rather than as a column among the houses;
        // only where nothing near has the room (a street) does it narrow
        let (_, dp, _) = spacing(kind);
        let mut best = first;
        for k in 1..=8 {
            for s in [1.0f32, -1.0] {
                let d = s * k as f32 * dp;
                let at = self.co_fit_at(o, cx + fx * d, cy + fy * d, fx, fy, want, kind);
                if at.2 >= want { return at; }
                if at.2 > best.2 + 2 { best = at; }
            }
        }
        best
    }

    /// `co_fit` at one place: the middle out of anything it is in, and the front the free width there allows.
    fn co_fit_at(&self, o: &Obst, cx: f32, cy: f32, fx: f32, fy: f32, want: usize, kind: u8) -> (f32, f32, usize) {
        let (sp, _, lvl) = spacing(kind);
        let (mut cx, mut cy) = (cx, cy);
        if !self.co_free(o, cx, cy, lvl) {
            'ring: for r in 1..=10 {
                for k in 0..16 {
                    let a = k as f32 * TAU / 16.0;
                    let (x, y) = (cx + cos(a) * r as f32 * sp * 0.75, cy + sin(a) * r as f32 * sp * 0.75);
                    if self.co_free(o, x, y, lvl) { (cx, cy) = (x, y); break 'ring; }
                }
            }
        }
        let half = (want as f32 - 1.0) * 0.5 * sp;
        let (rx, ry) = (-fy, fx);
        let side = self.co_reach(o, cx, cy, rx, ry, half, lvl).min(self.co_reach(o, cx, cy, -rx, -ry, half, lvl));
        let files = (1 + 2 * (side / sp + 0.05).floor() as usize).min(want).max(1);
        // an even front (one more file) fits where there is half a soldier's room more on each side
        let files = if want > files && side >= files as f32 * 0.5 * sp { files + 1 } else { files };
        (cx, cy, files.min(want))
    }

    /// The places in the ranks of a block of `n`, front rank first, none of them blocked and none on top of another. The middle of each rank is (cx, cy) moved back by its depth.
    pub(crate) fn co_slots(&self, o: &Obst, cx: f32, cy: f32, fx: f32, fy: f32, files: usize, n: usize, kind: u8) -> Vec<(f32, f32)> {
        let (sp, dp, lvl) = spacing(kind);
        let files = files.max(1);
        let (rx, ry) = (-fy, fx);
        let mut out: Vec<(f32, f32)> = Vec::with_capacity(n);
        let near = |out: &[(f32, f32)], x: f32, y: f32| out.iter().any(|p| (p.0 - x).powi(2) + (p.1 - y).powi(2) < (sp * 0.6).powi(2));
        let ranks = n.div_ceil(files);
        for i in 0..n {
            let (rank, file) = (i / files, i % files);
            let in_rank = files.min(n - rank * files);
            let off = file as f32 - (in_rank as f32 - 1.0) * 0.5;
            let mut found = None;
            // its own place, else along its rank, else in a rank further back
            'look: for back in 0..=(ranks + 4) {
                if back > 0 && back <= rank { continue; }   // (the ranks in front of its own are full)
                let depth = if back == 0 { rank } else { back };
                let (bx, by) = (cx - fx * depth as f32 * dp, cy - fy * depth as f32 * dp);
                for k in 0..=(files + 2) {
                    for s in if k == 0 { [0.0f32, 0.0] } else { [1.0f32, -1.0] } {
                        let o2 = if back == 0 { off + s * k as f32 } else { s * k as f32 };
                        let (x, y) = (bx + rx * o2 * sp, by + ry * o2 * sp);
                        if self.co_free(o, x, y, lvl) && !near(&out, x, y) { found = Some((x, y)); break 'look; }
                    }
                }
            }
            out.push(found.unwrap_or((cx, cy)));
        }
        out
    }

    /// A unit direction from (x, y) towards (tx, ty) that a soldier can take for `step` without walking into anything, sliding round what is in the way (as `member_step` does). Anything goes
    /// for one who is already inside something (he walks out). None when there is no way.
    pub(crate) fn co_dir(&self, o: &Obst, x: f32, y: f32, tx: f32, ty: f32, step: f32, lvl: u8) -> Option<(f32, f32)> {
        let (dx, dy) = (tx - x, ty - y); let d = hypot(dx, dy);
        if !(d > 1e-4) || !(step > 0.0) { return None; }
        let m = crate::members::margin(lvl);
        if !self.co_free(o, x, y, lvl) { return Some((dx / d, dy / d)); }
        let s = step.min(d); let base = atan2(dy, dx);
        for a in [0.0f32, 0.45, -0.45, 0.9, -0.9, 1.4, -1.4, 2.0, -2.0] {
            let (c, sn) = (cos(base + a), sin(base + a));
            if o.movement_clear((x, y), (x + c * s, y + sn * s), m) { return Some((c, sn)); }
        }
        None
    }

    /// Move the blocks with orders one step on and work out each soldier's place: per unit, the place in the ranks if his company is formed up and marching or standing.
    pub(crate) fn company_plan(&self, b: &mut Battle, dt: f32) -> Vec<Option<(f32, f32)>> {
        let mut plan: Vec<Option<(f32, f32)>> = vec![None; b.units.len()];
        if b.tactics.companies.iter().all(|c| c.mode == 0) { return plan; }
        let o = self.obst();
        for ci in 0..b.tactics.companies.len() {
            let c = &b.tactics.companies[ci];
            if !matches!(c.mode, HOLD | FOCUS | FALL_BACK) { continue; }
            let id = (ci + 1) as u16;
            let members: Vec<usize> = (0..b.units.len()).filter(|&i| present(b, i, id)).collect();
            if members.is_empty() { continue; }
            let pace = members.iter().map(|&i| crate::military::unit_stat(&b.units[i]).speed).fold(f32::MAX, f32::min) * if c.mode == FALL_BACK { 1.0 } else { 0.85 };
            let want = if c.flags & DOUBLE_RANK != 0 { (c.files as usize).div_ceil(2) } else { c.files as usize };
            let settle = c.route.is_empty() || hypot(c.gx - c.cx, c.gy - c.cy) < 1.0;   // (only where it comes to a stand does the front move off a row of houses)
            let (cx, cy, files) = self.co_fit(&o, c.cx, c.cy, c.fx, c.fy, want, members.len(), c.kind, settle);
            let slots = self.co_slots(&o, cx, cy, c.fx, c.fy, files, members.len(), c.kind);
            // places go to whoever is nearest, front rank first: the ranks close up from behind as men fall
            let mut free = members.clone();
            let mut lag = 0.0f32;
            for &(sx, sy) in &slots {
                let (k, d2) = free.iter().enumerate().map(|(k, &i)| (k, (b.units[i].x - sx).powi(2) + (b.units[i].y - sy).powi(2)))
                    .fold((0usize, f32::MAX), |a, z| if z.1 < a.1 { z } else { a });
                let i = free.swap_remove(k);
                plan[i] = Some((sx, sy));
                lag += d2.sqrt();
                if free.is_empty() { break; }
            }
            let lag = lag / members.len() as f32;
            // the block moves on when its soldiers are in their places and no foe holds it (falling back, it goes regardless)
            let c = &mut b.tactics.companies[ci];
            c.calm += dt;
            let going = c.mode == FALL_BACK || (c.calm >= 1.0 && (lag < STRAGGLE || c.waited >= MAX_WAIT));
            c.waited = if going || c.calm < 1.0 { 0.0 } else { c.waited + dt };
            let mut ahead = hypot(c.gx - c.cx, c.gy - c.cy);
            if going {
                let mut step = pace * dt;
                while step > 0.0 {
                    let Some(&[wx, wy]) = c.route.first() else { break };
                    let (dx, dy) = (wx - c.cx, wy - c.cy); let d = hypot(dx, dy);
                    if d <= step { (c.cx, c.cy) = (wx, wy); step -= d; c.route.remove(0); }
                    else { c.cx += dx / d * step; c.cy += dy / d * step; step = 0.0; }
                }
                ahead = hypot(c.gx - c.cx, c.gy - c.cy);
            }
            // it faces the way it goes, and turns to face the way it was told once nearly there
            let (tx, ty) = match c.route.first() {
                Some(&[wx, wy]) if ahead > 3.0 => { let (dx, dy) = (wx - c.cx, wy - c.cy); let l = hypot(dx, dy); if l > 0.3 { (dx / l, dy / l) } else { (c.gfx, c.gfy) } }
                _ => (c.gfx, c.gfy),
            };
            let (tx, ty) = if c.mode == FALL_BACK && ahead > 3.0 { (c.fx, c.fy) } else { (tx, ty) };   // (falling back, it keeps its face to the enemy)
            (c.fx, c.fy) = turn_towards(c.fx, c.fy, tx, ty, TURN_RATE * dt);
        }
        plan
    }

    /// Set a company's route from where its front stands now to its goal.
    fn co_route(&self, c: &mut Company) {
        let lvl = spacing(c.kind).2;
        let mut route: Vec<[f32; 2]> = self.member_route_inner(c.cx, c.cy, c.gx, c.gy, lvl).chunks(2).map(|p| [p[0], p[1]]).collect();
        route.retain(|p| p[0].is_finite() && p[1].is_finite());
        if route.last().is_some_and(|p| hypot(p[0] - c.gx, p[1] - c.gy) < 0.5) { route.pop(); }
        route.truncate(MAX_ROUTE - 1);
        route.push([c.gx, c.gy]);
        c.route = route;
    }

    /// The companies a side may order: `tag` 0 the village's own (side 0), else the attacker with that tag (side 1). Guests' soldiers (another village's) are not ours to order.
    fn co_side(&self, tag: i32) -> Option<u8> {
        let b = self.battle.as_ref()?;
        if b.bought || (tag != 0 && (tag != b.tag || b.lair >= 0)) { return None; }
        Some(u8::from(tag != 0))
    }

    fn co_guest(&self, det: u32) -> bool { det != 0 && self.dets.iter().any(|d| d.id == det && d.ally != 0) }

    /// A troop group's order clears what the companies of that group were told: the group's order is theirs again. A stance clears only their stances.
    pub(crate) fn co_group_order(&mut self, side: usize, group: u8, mode: u8) {
        let Some(b) = self.battle.as_mut() else { return };
        for c in b.tactics.companies.iter_mut().filter(|c| c.side as usize == side && (group as usize >= crate::tactics::GROUPS || group_of(c.kind) == group as usize)) {
            if mode < AGGRESSIVE { c.mode = 0; c.route.clear(); }
            if mode == 0 || mode >= AGGRESSIVE { c.stance = 0; }
        }
    }
}

#[wasm_bindgen]
impl World {
    /// Give one company an order. `co` is its number (from `battle_companies_flat`); `tag` as in `battle_order`. Modes: 0 clear its order (the group's order is its own again), HOLD march
    /// to (x, y) and stand there facing `angle`, FOCUS march there and attack what is near, FALL_BACK go there facing the enemy, AGGRESSIVE or DEFENSIVE its stance, SET_FLAGS only `flags`
    /// (HOLD_FIRE, DOUBLE_RANK). `files` is the front it should stand on (1..=CO_MAX). False when the order is not allowed or makes no sense.
    #[allow(clippy::too_many_arguments)]
    pub fn co_order(&mut self, tag: i32, co: u16, mode: u8, x: f32, y: f32, angle: f32, files: u8, flags: u8) -> bool {
        let Some(side) = self.co_side(tag) else { return false };
        let Some(b) = self.battle.as_ref() else { return false };
        let Some(c) = (co as usize).checked_sub(1).and_then(|k| b.tactics.companies.get(k)) else { return false };
        if c.side != side || self.co_guest(c.det) || flags > (HOLD_FIRE | DOUBLE_RANK) { return false; }
        let moving = matches!(mode, HOLD | FOCUS | FALL_BACK);
        if !(moving || matches!(mode, 0 | AGGRESSIVE | DEFENSIVE | SET_FLAGS)) { return false; }
        if moving && (!x.is_finite() || !y.is_finite() || !angle.is_finite() || x.abs() > INFRASTRUCTURE_LIMIT || y.abs() > INFRASTRUCTURE_LIMIT || files == 0 || files as usize > CO_MAX) { return false; }
        let middle = b.company_middle(co);
        let mut c = c.clone();
        match mode {
            0 => { c.mode = 0; c.stance = 0; c.route.clear(); }
            AGGRESSIVE | DEFENSIVE => c.stance = mode,
            SET_FLAGS => c.flags = flags,
            _ => {
                let a = (angle * 64.0).round() / 64.0;
                let was = matches!(c.mode, HOLD | FOCUS | FALL_BACK);
                (c.mode, c.gx, c.gy, c.gfx, c.gfy, c.files, c.flags) = (mode, round8(x), round8(y), cos(a), sin(a), files, flags);
                // a block that is not on the move forms up where its soldiers are: the front's middle half its depth ahead of their middle
                if !was {
                    if let Some((mx, my, n)) = middle {
                        let depth = (n.div_ceil(c.files.max(1) as usize) as f32 - 1.0) * 0.5 * spacing(c.kind).1;
                        (c.cx, c.cy) = (mx + c.fx * depth, my + c.fy * depth);
                    }
                }
                self.co_route(&mut c);
            }
        }
        if let Some(b) = self.battle.as_mut() { b.tactics.companies[co as usize - 1] = c; }
        true
    }

    /// Where the soldiers of company `co` would stand if told to form up with the middle of the front at (x, y) facing `angle` on `files` files (and `flags`): [x, y] per soldier, front
    /// rank first. It changes nothing: the client shows it while the player drags out a line.
    pub fn co_preview(&self, co: u16, x: f32, y: f32, angle: f32, files: u8, flags: u8) -> Vec<f32> {
        let Some(b) = self.battle.as_ref() else { return vec![] };
        let Some(c) = (co as usize).checked_sub(1).and_then(|k| b.tactics.companies.get(k)) else { return vec![] };
        if ![x, y, angle].iter().all(|v| v.is_finite()) || x.abs() > INFRASTRUCTURE_LIMIT || y.abs() > INFRASTRUCTURE_LIMIT { return vec![]; }
        let Some((_, _, n)) = b.company_middle(co) else { return vec![] };
        let o = self.obst();
        let (fx, fy) = (cos(angle), sin(angle));
        let files = (files.max(1) as usize).min(CO_MAX);
        let want = if flags & DOUBLE_RANK != 0 { files.div_ceil(2) } else { files };
        let (cx, cy, fit) = self.co_fit(&o, x, y, fx, fy, want, n, c.kind, true);
        self.co_slots(&o, cx, cy, fx, fy, fit, n, c.kind).iter().flat_map(|p| [p.0, p.1]).collect()
    }

    /// The companies in the fight, `CO_STRIDE` numbers each: [number, side, kind, army, soldiers with it, middle x, middle y, facing x, facing y, files, mode, flags, stance, goal x, goal y,
    /// hit points share 0..1, morale 0..1]. Company number k is at index (k - 1) * CO_STRIDE; one with nobody left has 0 soldiers.
    pub fn battle_companies_flat(&self) -> Vec<f32> {
        let Some(b) = &self.battle else { return vec![] };
        let mut left = [0u32; 2]; for u in b.units.iter().filter(|u| u.alive) { left[u.side as usize] += 1; }
        let mut out = Vec::with_capacity(b.tactics.companies.len() * CO_STRIDE);
        for (ci, c) in b.tactics.companies.iter().enumerate() {
            let id = (ci + 1) as u16;
            let (mut n, mut mx, mut my, mut hp, mut max, mut morale) = (0u32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for (i, u) in b.units.iter().enumerate().filter(|(_, u)| u.co == id && u.alive) {
                n += 1; mx += u.x; my += u.y; hp += u.hp.max(0.0); max += u.maxhp;
                let r = b.rout.get(i).copied().unwrap_or(0.0);
                let ratio = left[u.side as usize] as f32 / b.start_side[u.side as usize].max(1) as f32;
                morale += if r > 0.0 { 0.0 } else { (1.0 - crate::tactics::stress(b, i, (u.hp / u.maxhp.max(1.0)).min(1.0), ratio, 0.0)).clamp(0.0, 1.0) };
            }
            let k = n.max(1) as f32;
            out.extend_from_slice(&[id as f32, c.side as f32, c.kind as f32, c.det as f32, n as f32, mx / k, my / k, c.fx, c.fy, c.files as f32, c.mode as f32, c.flags as f32, c.stance as f32,
                c.gx, c.gy, if max > 0.0 { hp / max } else { 0.0 }, morale / k]);
        }
        out
    }

    /// Each soldier's company number, in the order of `battle_units_flat` (0: in none).
    pub fn battle_unit_companies(&self) -> Vec<u16> {
        self.battle.as_ref().map_or(vec![], |b| b.units.iter().map(|u| u.co).collect())
    }

    /// The way company `co` still has to go to its goal: [x, y] per point, starting with where its front stands now. Empty when it is not on the move.
    pub fn company_route(&self, co: u16) -> Vec<f32> {
        let Some(b) = &self.battle else { return vec![] };
        let Some(c) = (co as usize).checked_sub(1).and_then(|k| b.tactics.companies.get(k)) else { return vec![] };
        if !matches!(c.mode, HOLD | FOCUS | FALL_BACK) || hypot(c.gx - c.cx, c.gy - c.cy) < 1.0 { return vec![]; }
        std::iter::once([c.cx, c.cy]).chain(c.route.iter().copied()).flat_map(|p| p).collect()
    }
}
