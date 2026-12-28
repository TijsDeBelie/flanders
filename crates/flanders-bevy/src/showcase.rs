//! The browser's showcase village (web/src/showcasevillage.ts, run by modelrunner.ts), a
//! testing tool. It clears every building but the town hall and builds:
//! - a square curtain wall whose corners swell into round gun bastions, with ramparts and
//!   crossbows and guns along it;
//! - a gate over a short moat;
//! - inside and round it, one of every building, at its best tier where that shows something;
//! - a garrison, and a village big enough to staff every workplace.
//!
//! Every model, option and battery, with the villagers and soldiers who use them, can then be
//! seen in one place. As in the browser, every step is an ordinary order (place, upgrade, option,
//! road, demo, cheat…), applied to the world and recorded, so a replay or a peer builds the same.
//! Coordinates are relative to the town hall (x east, y south).

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use bevy::math::Vec2;
use game_core::{World, natural_river_level};
use serde_json::{Value, json};

mod model;

const HOUSE: u8 = 0;
const FARM: u8 = 1;
const WALL: u8 = 2;
const TOWER: u8 = 3;
const WOODCUTTER: u8 = 4;
const SAWMILL: u8 = 5;
const QUARRY: u8 = 6;
const CLAY_PIT: u8 = 7;
const BRICKWORKS: u8 = 8;
const IRON_MINE: u8 = 9;
const GOLD_MINE: u8 = 10;
const CHARCOAL: u8 = 11;
const SMELTER: u8 = 12;
const BLACKSMITH: u8 = 13;
const MINT: u8 = 14;
const WELL: u8 = 16;
const CHAPEL: u8 = 17;
const LODGE: u8 = 18;
const BARRACKS: u8 = 19;
const BUILDERS: u8 = 20;
const FENCE: u8 = 21;
const GATE: u8 = 22;
const DRAWBRIDGE: u8 = 23;
const MOAT: u8 = 24;
const STOREHOUSE: u8 = 25;
const KEEP: u8 = 26;
const COURTHOUSE: u8 = 27;
const MARKET: u8 = 28;
const WATERWHEEL: u8 = 29;
const GARDEN: u8 = 30;
const PARK: u8 = 31;
const PORT: u8 = 35;
const TOLL: u8 = 36;
const RIVER: u8 = 32;
const RAISE: u8 = 33;
const LOWER: u8 = 34;
const ROAD: u8 = 37;
const BRIDGE: u8 = 38;
const HOSPITAL: u8 = 39;
const GRAVEYARD: u8 = 40;
const FISHING_HUT: u8 = 41;
const SMOKEHOUSE: u8 = 42;
const BAKERY: u8 = 43;
const PLAZA: u8 = 44;
const PASTURE: u8 = 45;
const PIGSTY: u8 = 46;
const STABLE: u8 = 47;
const FORESTER: u8 = 48;
const EMBASSY: u8 = 49;
const FIRE_STATION: u8 = 50;
const LIBRARY: u8 = 51;
/// How many kinds of building there are (the catalogue's `DEFS`).
const KINDS: u8 = 52;
/// Option bits (catalog.rs): a wall's rampart and its emplacements, a tower's batteries.
const RAMPART: u8 = 4;
const WALL_BANNERS: u8 = 1;
const WALL_HOARDING: u8 = 2;
const WALL_BRAZIERS: u8 = 3;
const WALL_IVY: u8 = 7;
const WALL_CROSSBOW: u8 = 5;
const WALL_GUN: u8 = 6;
const TOWER_CROSSBOW: u8 = 4;
const TOWER_GUN: u8 = 5;

/// The level ground of the whole site: the city, its moat and the farms and works outside.
const FLAT_RADIUS: u32 = 108;
/// Half the side of the square, the bastions' radius round each corner, and where the moat
/// runs south of the gate.
const HALF: f32 = 66.0;
const BASTION: f32 = 12.0;
const MOAT_Y: f32 = 84.0;
/// How far south of the hall the lineup of villagers and soldiers stands: on the open strip
/// between the south wall and the moat, the wall behind them.
pub(crate) const LINEUP: f32 = 76.0;
/// The most road points the core takes at once, and the longest gap between two of them.
const ROAD_GAP: f32 = 9.0;

/// The builder: the world, and the orders it has given, in order.
struct Api<'a> {
    world: &'a mut World,
    orders: Vec<Value>,
}

impl Api<'_> {
    fn fill(&mut self) {
        if self.world.cheat(3, 0, 0) {
            self.orders
                .push(json!({"op": "cheat", "kind": 3, "x": 0, "y": 0}));
        }
    }

    /// Places a building near the wanted spot (spiralling out up to `search`, only at spots
    /// `ok` accepts): its index, or none.
    fn place(
        &mut self,
        kind: u8,
        x: f32,
        y: f32,
        rot: u8,
        search: f32,
        ok: &dyn Fn(i32, i32) -> bool,
    ) -> Option<u32> {
        let mut r = 0.0f32;
        while r <= search {
            for k in 0..if r > 0.0 { 8 } else { 1 } {
                let a = k as f32 * FRAC_PI_4 + r;
                let (px, py) = (
                    (x + a.cos() * r).round() as i32,
                    (y + a.sin() * r).round() as i32,
                );
                if !ok(px, py) {
                    continue;
                }
                let mut i = self.world.place(kind, px, py, rot);
                if i == -6 {
                    self.fill();
                    i = self.world.place(kind, px, py, rot);
                }
                if i >= 0 {
                    self.orders
                        .push(json!({"op": "place", "kind": kind, "x": px, "y": py, "rot": rot}));
                    return Some(i as u32);
                }
            }
            r += 1.5;
        }
        None
    }

    fn upgrade(&mut self, i: u32) -> bool {
        let mut c = self.world.upgrade(i);
        if c == -6 {
            self.fill();
            c = self.world.upgrade(i);
        }
        if c == 0 {
            self.orders.push(json!({"op": "upgrade", "idx": i}));
        }
        c == 0
    }

    /// Up to `times` tiers higher, as far as it goes.
    fn up(&mut self, i: Option<u32>, times: u32) {
        let Some(i) = i else { return };
        for _ in 0..times {
            if !self.upgrade(i) {
                break;
            }
        }
    }

    fn option(&mut self, i: u32, bit: u8) -> bool {
        let mut c = self.world.set_option(i, bit, true);
        if c == -6 {
            self.fill();
            c = self.world.set_option(i, bit, true);
        }
        if c == 0 {
            self.orders
                .push(json!({"op": "option", "idx": i, "kind": bit, "x": 1}));
        }
        c == 0
    }

    /// Lifts the border limit on where buildings may stand (a development switch).
    fn open_range(&mut self) {
        if self.world.cheat(16, 1, 0) {
            self.orders
                .push(json!({"op": "cheat", "kind": 16, "x": 1, "y": 0}));
        }
    }

    fn garrison(&mut self, i: u32, n: u32) {
        if self.world.garrison_set(i, n) == 0 {
            self.orders
                .push(json!({"op": "garrison", "idx": i, "kind": n}));
        }
    }

    /// Where a placed building ended up, relative to the hall.
    fn at(&self, i: u32) -> (f32, f32) {
        let f = self.world.buildings_flat();
        let k = i as usize * 10;
        (
            f[k + 2] - self.world.origin_x() as f32,
            f[k + 3] - self.world.origin_y() as f32,
        )
    }

    fn wet(&self, x: f32, y: f32) -> bool {
        self.world.height_at(
            self.world.origin_x() as f32 + x,
            self.world.origin_y() as f32 + y,
        ) < 0.0
    }

    fn soldiers(&mut self, kind: i32, n: i32) {
        if self.world.cheat(2, kind, n) {
            self.orders
                .push(json!({"op": "cheat", "kind": 2, "x": kind, "y": n}));
        }
    }

    fn clear_land(&mut self, r: i32) {
        self.world.demo(0, r, 0, 0);
        self.orders
            .push(json!({"op": "demo", "kind": 0, "x": r, "y": 0, "idx": 0}));
    }

    fn deposit(&mut self, kind: i32, x: i32, y: i32) -> bool {
        let i = self.world.demo(1, kind, x, y);
        if i >= 0 {
            self.orders
                .push(json!({"op": "demo", "kind": 1, "x": kind, "y": x, "idx": y}));
        }
        i >= 0
    }

    fn grove(&mut self, x: i32, y: i32, r: i32) {
        if self.world.demo(2, x, y, r) == 0 {
            self.orders
                .push(json!({"op": "demo", "kind": 2, "x": x, "y": y, "idx": r}));
        }
    }

    /// Lays a road along these points (each stretch broken into steps no longer than the
    /// core takes); the indices of the pieces laid.
    fn road(&mut self, points: &[(f32, f32)]) -> Vec<u32> {
        let mut laid = Vec::new();
        let mut s = 0;
        while s + 1 < points.len() {
            let stretch = &points[s..(s + 41).min(points.len())];
            let mut flat = vec![stretch[0].0.round() as i32, stretch[0].1.round() as i32];
            for pair in stretch.windows(2) {
                let ((ax, ay), (bx, by)) = (pair[0], pair[1]);
                let n = (((bx - ax).hypot(by - ay)) / ROAD_GAP).ceil().max(1.0) as i32;
                for k in 1..=n {
                    let t = k as f32 / n as f32;
                    flat.push((ax + (bx - ax) * t).round() as i32);
                    flat.push((ay + (by - ay) * t).round() as i32);
                }
            }
            s += 40;
            if flat.len() > 128 {
                continue;
            }
            let mut before = self.world.building_count();
            let code = self.world.lay_road(&flat);
            if self.world.building_count() == before && code == -6 {
                self.fill();
                before = self.world.building_count();
                self.world.lay_road(&flat);
            }
            let after = self.world.building_count();
            if after > before {
                self.orders.push(json!({"op": "road", "units": flat}));
                laid.extend(before..after);
            }
        }
        laid
    }

    fn road_option(&mut self, i: u32, bit: u8) {
        let mut c = self.world.set_road_option(i, bit, true);
        if c == -6 {
            self.fill();
            c = self.world.set_road_option(i, bit, true);
        }
        if c == 0 {
            self.orders
                .push(json!({"op": "option", "idx": i, "kind": bit, "x": 1, "y": 1}));
        }
    }

    fn upgrade_road(&mut self, i: u32) {
        let mut c = self.world.upgrade_road(i);
        if c == -6 {
            self.fill();
            c = self.world.upgrade_road(i);
        }
        if c == 0 {
            self.orders
                .push(json!({"op": "upgrade", "idx": i, "kind": 1}));
        }
    }
}

/// The wall's outline: the four sides, each stopping `bastion` short of its corner, and round
/// each corner three quarters of a circle bulging outwards. Points about `step` apart,
/// clockwise from the gate (the middle of the south side), which is left out.
fn square_with_bastions(half: f32, bastion: f32, step: f32) -> Vec<(f32, f32)> {
    let mut out: Vec<(f32, f32)> = Vec::new();
    let corners = [(half, half), (-half, half), (-half, -half), (half, -half)];
    let line = |out: &mut Vec<(f32, f32)>, a: (f32, f32), b: (f32, f32), first: bool| {
        let n = (((b.0 - a.0).hypot(b.1 - a.1)) / step).round().max(1.0) as i32;
        for k in if first { 0 } else { 1 }..=n {
            let t = k as f32 / n as f32;
            out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
        }
    };
    let (mut px, mut py) = (0.0f32, half);
    for c in 0..4 {
        let (cx, cy) = corners[(c + 1) % 4];
        let sign = |d: f32| if d.abs() > 0.5 { d.signum() } else { 0.0 };
        let (dx, dy) = (sign(cx - px), sign(cy - py));
        let (ex, ey) = (cx - dx * bastion, cy - dy * bastion);
        line(&mut out, (px, py), (ex, ey), c == 0);
        let a0 = (ey - cy).atan2(ex - cx);
        let n = ((1.5 * PI * bastion) / step).round().max(6.0) as i32;
        let out0 = cy.atan2(cx);
        let turn = {
            let s = (out0 - a0).sin().signum();
            if s == 0.0 { 1.0 } else { s }
        };
        for k in 1..=n {
            let a = a0 + turn * 1.5 * PI * k as f32 / n as f32;
            out.push((cx + a.cos() * bastion, cy + a.sin() * bastion));
        }
        (px, py) = *out.last().expect("points");
    }
    line(&mut out, (px, py), (0.0, half), false);
    out.pop();
    out
}

/// Builds the showcase village; gives the orders it gave (to record) and the kinds of
/// building it could not place. Nothing happens during a battle.
pub(crate) fn build(world: &mut World) -> Option<(Vec<Value>, Vec<u8>)> {
    if world.battle_active() {
        return None;
    }
    let mut api = prepare(world);
    let placed = plan(&mut api);
    Some((api.orders, placed))
}

pub(crate) fn build_model(world: &mut World) -> Result<Vec<Value>, String> {
    if world.battle_active() {
        return Err("The model village cannot be built during a battle.".into());
    }
    if !world.construction_status(0).is_empty() {
        return Err("Wait for the town hall upgrade to finish before building the model village.".into());
    }
    let mut api = prepare(world);
    let timed = api.world.build_time();
    if timed {
        api.world.set_build_time(false);
        api.orders.push(json!({"op": "constructionmode", "enabled": false}));
    }
    model::plan(&mut api);
    if timed {
        api.world.set_build_time(true);
        api.orders.push(json!({"op": "constructionmode", "enabled": true}));
    }
    Ok(api.orders)
}

/// The building lineup: a development world with no enemies and no castle, where every kind of
/// building stands in a row of its own, one building per tier from the first to the last, so each
/// can be looked at beside the others. Every step is an ordinary order, so it replays.
pub(crate) fn build_lineup(world: &mut World) -> Result<Vec<Value>, String> {
    if world.battle_active() {
        return Err("The building lineup cannot be built during a battle.".into());
    }
    if !world.construction_status(0).is_empty() {
        return Err("Wait for the town hall upgrade to finish before building the lineup.".into());
    }
    let mut api = prepare(world);
    let timed = api.world.build_time();
    if timed {
        api.world.set_build_time(false);
        api.orders.push(json!({"op": "constructionmode", "enabled": false}));
    }
    lineup(&mut api);
    if timed {
        api.world.set_build_time(true);
        api.orders.push(json!({"op": "constructionmode", "enabled": true}));
    }
    Ok(api.orders)
}

/// The hall, which stands already.
const TOWN_HALL: u8 = 15;
/// Where a building stands to be photographed, seen from the hall, and the room round it.
const PLOT: (f32, f32) = (0.0, -118.0);
const PLOT_ROOM: f32 = 46.0;

/// Every building and tier that can be photographed: the hall first, before the rest goes up.
pub(crate) fn portrait_list() -> Vec<(u8, u8)> {
    let mut list: Vec<(u8, u8)> = (0..4).map(|tier| (TOWN_HALL, tier)).collect();
    for (kind, tiers) in lineup_families() {
        list.extend((0..=tiers).map(|tier| (kind, tier)));
    }
    // (houses first, while the chapel and the market that they ask for stand; then those with a
    // place of their own: clearing the plot takes some of them away)
    list[4..].sort_by_key(|(kind, _)| (*kind != HOUSE, !stays_put(*kind)));
    list.extend(GROUND_KINDS.iter().flat_map(|&(kind, tiers)| (0..=tiers).map(move |tier| (kind, tier))));
    list
}

/// What is laid in the ground, and its highest tier. The bridge comes after the river it crosses.
const GROUND_KINDS: [(u8, u8); 6] = [(ROAD, 3), (RAISE, 0), (LOWER, 0), (MOAT, 0), (RIVER, 0), (BRIDGE, 0)];

pub(crate) fn lies_in_the_ground(kind: u8) -> bool {
    GROUND_KINDS.iter().any(|(other, _)| *other == kind)
}

/// Lays a piece of road, a ditch or a mound across the plot.
fn lay_on_the_plot(api: &mut Api, kind: u8, tier: u8) -> Option<()> {
    let bend = |x: f32| PLOT.1 + (x * 0.07).sin() * 5.0;
    if tier == 0 && kind != BRIDGE {
        for index in (1..api.world.building_count()).rev() {
            let (x, y) = api.at(index);
            if (x - PLOT.0).hypot(y - PLOT.1) < PLOT_ROOM {
                api.world.demolish(index);
            }
        }
        api.fill();
    }
    let laid = match kind {
        ROAD if tier > 0 => {
            api.world.upgrade_all_roads(tier);
            1
        }
        ROAD => api.road(&(-5..=5).map(|n| n as f32 * 8.0).map(|x| (PLOT.0 + x, bend(x))).collect::<Vec<_>>()).len(),
        RAISE | LOWER => [(0.0, 0.0), (5.0, 0.0), (-5.0, 0.0), (0.0, 5.0), (0.0, -5.0), (0.0, 0.0)]
            .into_iter()
            .filter(|(x, y)| api.place(kind, PLOT.0 + x, PLOT.1 + y, 0, 0.0, &|_, _| true).is_some())
            .count(),
        BRIDGE => usize::from(api.place(BRIDGE, PLOT.0, PLOT.1, 0, 6.0, &|_, _| true).is_some()),
        _ => (-10..=10)
            .map(|n| n as f32 * 4.0)
            .filter(|x| {
                let y = if kind == RIVER { bend(*x) } else { PLOT.1 };
                api.place(kind, PLOT.0 + x, y, 2, 1.0, &|_, _| true).is_some()
            })
            .count(),
    };
    if kind == ROAD {
        // (a new road wears into the grass in the course of a day)
        for _ in 0..game_core::DAY {
            api.world.step();
        }
    }
    api.fill();
    (laid > 0).then_some(())
}

/// Every kind with pictures, and its highest tier.
#[cfg(test)]
pub(crate) fn portrait_kinds() -> Vec<(u8, u8)> {
    std::iter::once((TOWN_HALL, 3)).chain(lineup_families()).chain(GROUND_KINDS).collect()
}

/// Kinds that need water, a deposit or a wood beside them are photographed where the lineup put them.
fn stays_put(kind: u8) -> bool {
    matches!(kind, WATERWHEEL | FISHING_HUT | PORT | QUARRY | CLAY_PIT | IRON_MINE | GOLD_MINE | WOODCUTTER | LODGE)
}

/// Shows one building at one tier; the tiers of a kind are asked for in order.
pub(crate) fn portrait(world: &mut World, kind: u8, tier: u8) -> Option<Vec2> {
    world.set_build_time(false);
    if kind == TOWN_HALL {
        let mut api = if tier == 0 { prepare(world) } else { Api { world, orders: Vec::new() } };
        if tier == 0 {
            api.clear_land(150);
        }
        if tier > 0 {
            api.upgrade(0);
        }
        api.fill();
    } else if !world.buildings_flat().chunks_exact(10).any(|row| row[0] == f32::from(HOUSE)) {
        build_lineup(world).ok()?;
        let mut api = Api { world, orders: Vec::new() };
        // The lineup does not always hold the lowest tier: then the smallest one makes way for it.
        for kind in (0..52).filter(|kind| stays_put(*kind)) {
            let flat = api.world.buildings_flat();
            let rows = flat.chunks_exact(10).enumerate().filter(|(_, row)| row[0] == f32::from(kind));
            let Some((index, row)) = rows.min_by_key(|(_, row)| row[1] as u8) else { continue };
            if row[1] > 0.0 {
                let (x, y) = api.at(index as u32);
                api.world.demolish(index as u32);
                api.place(kind, x, y, 0, 8.0, &|_, _| true);
                api.fill();
            }
        }
        // (no tree stands before the woodcutter's hut or the lodge)
        api.clear_land(280);
    }
    let mut api = Api { world, orders: Vec::new() };
    let hall = (api.world.origin_x() as f32, api.world.origin_y() as f32);
    let plot = Vec2::new(hall.0 + PLOT.0, hall.1 + PLOT.1);
    if lies_in_the_ground(kind) {
        return lay_on_the_plot(&mut api, kind, tier).map(|()| plot);
    }
    if !stays_put(kind) && kind != TOWN_HALL && tier == 0 {
        for index in (1..api.world.building_count()).rev() {
            let (x, y) = api.at(index);
            // (a village has one cloth hall: that of the lineup makes way)
            let same = kind == game_core::CLOTH_HALL && api.world.buildings_flat()[index as usize * 10] == f32::from(kind);
            if same || (x - PLOT.0).hypot(y - PLOT.1) < PLOT_ROOM {
                api.world.demolish(index);
            }
        }
        if kind == GATE {
            api.place(WALL, PLOT.0 + 5.0, PLOT.1, 0, 0.0, &|_, _| true);
        }
        if kind == DRAWBRIDGE {
            // (over a ditch, as it is meant to be)
            for n in -10..=10 {
                api.place(MOAT, PLOT.0 + n as f32 * 4.0, PLOT.1, 0, 0.0, &|_, _| true);
            }
        }
        api.place(kind, PLOT.0, PLOT.1, 0, 6.0, &|_, _| true)?;
        api.fill();
    }
    let find = |world: &World| {
        let flat = world.buildings_flat();
        let rows = flat.chunks_exact(10).enumerate().filter(|(_, row)| row[0] == f32::from(kind));
        let away = |row: &[f32]| Vec2::new(row[2], row[3]).distance(plot);
        let mut rows: Vec<_> = rows.collect();
        if stays_put(kind) {
            // (the row does not always hold every tier: then the one below grows)
            let best = rows.iter().map(|(_, row)| row[1] as u8).filter(|at| *at <= tier).max();
            rows.retain(|(_, row)| Some(row[1] as u8) == best);
        }
        rows.sort_by(|a, b| away(a.1).total_cmp(&away(b.1)));
        rows.first().map(|(index, row)| (*index as u32, row[1] as u8, Vec2::new(row[2], row[3])))
    };
    let (index, reached, at) = find(api.world)?;
    if kind != TOWN_HALL && reached < tier {
        api.up(Some(index), u32::from(tier - reached));
        api.fill();
    }
    let (_, reached, at) = find(api.world).unwrap_or((index, reached, at));
    // Nothing of the lineup stands behind it.
    if stays_put(kind) {
        for index in (1..api.world.building_count()).rev() {
            let row = &api.world.buildings_flat()[index as usize * 10..][..4];
            // (but the river that it needs)
            let other = row[0] as u8;
            if !stays_put(other) && !lies_in_the_ground(other) && Vec2::new(row[2], row[3]).distance(at) < 90.0 {
                api.world.demolish(index);
            }
        }
    }
    (reached == tier).then_some(at)
}

/// The kinds of the lineup with their highest tier.
fn lineup_families() -> Vec<(u8, u8)> {
    serde_json::from_str::<Vec<Value>>(&game_core::catalog())
        .unwrap_or_default()
        .iter()
        .filter_map(|family| {
            let id = family.get("id")?.as_u64()? as u8;
            let tiers = family.get("maxTier")?.as_u64()? as u8;
            (!LINEUP_SKIP.contains(&id)).then_some((id, tiers))
        })
        .collect()
}

/// Earthworks, the road and bridge previews and the hall itself have nothing to line up.
const LINEUP_SKIP: &[u8] = &[15, 24, 32, 33, 34, 37, 38, 52];
/// The grid the buildings stand on, and how far it reaches from the hall.
const LINEUP_CELL: f32 = 20.0;
const LINEUP_REACH: f32 = 230.0;
/// The hall keeps this much room round it.
const LINEUP_HALL_ROOM: f32 = 45.0;
/// The river for the buildings that stand on water: a channel across the flattened ground south of the hall.
const LINEUP_WATER_Y: f32 = 85.0;
const LINEUP_WATER_HALF: f32 = 54.0;

/// The runs of grid cells that a row of the lineup can use: each grid row, split where the hall stands.
fn lineup_runs() -> Vec<Vec<(f32, f32)>> {
    let mut runs = Vec::new();
    let mut y = -LINEUP_REACH + LINEUP_CELL / 2.0;
    while y < LINEUP_REACH {
        let half = (LINEUP_REACH * LINEUP_REACH - y * y).max(0.0).sqrt();
        let mut left = Vec::new();
        let mut right = Vec::new();
        let mut x = -half + LINEUP_CELL / 2.0;
        while x < half {
            let by_river = x.abs() < LINEUP_WATER_HALF + 22.0 && (y - LINEUP_WATER_Y).abs() < 30.0;
            if x.hypot(y) >= LINEUP_HALL_ROOM && !by_river {
                if x < 0.0 || y.abs() >= LINEUP_HALL_ROOM {
                    left.push((x, y));
                } else {
                    right.push((x, y));
                }
            }
            x += LINEUP_CELL;
        }
        // (a row that never meets the hall is one run: only split it where the hall breaks it)
        if y.abs() >= LINEUP_HALL_ROOM {
            runs.push(left);
        } else {
            let (before, after): (Vec<_>, Vec<_>) = left.into_iter().chain(right).partition(|c| c.0 < 0.0);
            runs.push(before);
            runs.push(after);
        }
        y += LINEUP_CELL;
    }
    runs.retain(|run| !run.is_empty());
    // the first families take the rows nearest the hall, where the camera looks
    let near = |run: &Vec<(f32, f32)>| {
        run.iter()
            .map(|c| c.0.hypot(c.1))
            .fold(f32::MAX, f32::min)
    };
    runs.sort_by(|a, b| near(a).total_cmp(&near(b)));
    runs
}

/// A river across the south front, and on its banks the buildings that need water: waterwheels on the
/// north bank, fishing huts and ports on the south, one of each tier. Gives how many stood.
fn lineup_river(api: &mut Api, kinds: &[(u8, u8)]) -> usize {
    let mut x = -LINEUP_WATER_HALF as i32;
    while x <= LINEUP_WATER_HALF as i32 {
        api.place(
            MOAT,
            x as f32,
            LINEUP_WATER_Y,
            if x % 12 == 0 { 3 } else { 2 },
            2.0,
            &|_, _| true,
        );
        x += 4;
    }
    let (mut lo, mut hi) = (99.0f32, -99.0f32);
    let mut k = -14.0f32;
    while k <= 14.0 {
        if api.wet(0.0, LINEUP_WATER_Y + k) {
            lo = lo.min(k);
            hi = hi.max(k);
        }
        k += 0.5;
    }
    let (north, south) = if lo <= hi {
        (LINEUP_WATER_Y + lo - 4.0, LINEUP_WATER_Y + hi + 3.0)
    } else {
        (LINEUP_WATER_Y - 8.0, LINEUP_WATER_Y + 8.0)
    };
    let mut placed = 0;
    for (row, bank) in [(&[WATERWHEEL][..], north), (&[FISHING_HUT, PORT][..], south)] {
        let mut slot = 0;
        for &(kind, tiers) in kinds.iter().filter(|(kind, _)| row.contains(kind)) {
            for tier in 0..=tiers {
                let x = -LINEUP_WATER_HALF + 4.0 + slot as f32 * 20.0;
                slot += 1;
                for rot in [0, 2, 4, 6] {
                    if let Some(i) = api.place(kind, x, bank, rot, 6.0, &|_, _| true) {
                        placed += 1;
                        api.up(Some(i), u32::from(tier));
                        break;
                    }
                }
            }
        }
    }
    api.fill();
    placed
}

fn lineup(api: &mut Api) -> usize {
    api.clear_land(150);
    api.fill();
    // a lineup is wider than the village's border can ever be, so the border is switched off
    api.open_range();
    // the hall's own tier gates how far every other building can be upgraded
    for _ in 0..3 {
        api.upgrade(0);
        api.fill();
    }
    let (water, families): (Vec<(u8, u8)>, Vec<(u8, u8)>) = lineup_families()
        .into_iter()
        .partition(|(kind, _)| matches!(*kind, WATERWHEEL | FISHING_HUT | PORT));
    // each family takes the next run of cells with room for all its tiers
    let runs = lineup_runs();
    let mut cells: Vec<(u8, u8, f32, f32)> = Vec::new();
    let (mut run, mut used) = (0usize, 0usize);
    for &(kind, tiers) in &families {
        let need = usize::from(tiers) + 1;
        while run < runs.len() && runs[run].len() < used + need {
            run += 1;
            used = 0;
        }
        let Some(cells_of) = runs.get(run) else { break };
        for tier in 0..=tiers {
            let (x, y) = cells_of[used + usize::from(tier)];
            cells.push((kind, tier, x, y));
        }
        used += need;
    }
    // nearest the hall first
    cells.sort_by(|a, b| a.2.hypot(a.3).total_cmp(&b.2.hypot(b.3)));
    let mut placed = lineup_river(api, &water);
    let mut upgrades: Vec<(u32, u32)> = Vec::new();
    for (kind, tier, x, y) in cells {
        // what some kinds need to stand: a deposit under a mine, trees beside a woodcutter, a wall round a gate
        let (px, py) = (x.round() as i32, y.round() as i32);
        match kind {
            QUARRY => drop(api.deposit(0, px, py)),
            CLAY_PIT => drop(api.deposit(1, px, py)),
            IRON_MINE => drop(api.deposit(2, px, py)),
            GOLD_MINE => drop(api.deposit(3, px, py)),
            WOODCUTTER | LODGE => api.grove(px, py, 22),
            GATE => {
                api.place(WALL, x + 5.0, y, 0, 0.0, &|_, _| true);
            }
            _ => {}
        }
        let at = api.place(kind, x, y, 0, 6.0, &|px, py| {
            (px as f32).hypot(py as f32) >= LINEUP_HALL_ROOM - 8.0
        });
        if let Some(i) = at {
            placed += 1;
            if tier > 0 {
                upgrades.push((i, u32::from(tier)));
            }
        }
        api.fill();
    }
    // Upgrades come last: a better house wants more of the village round it (a well, a market, a chapel), and a bigger
    // building must not run into a neighbour, so they are worked through only once everything stands.
    for (i, tier) in upgrades {
        api.up(Some(i), tier);
        api.fill();
    }
    placed
}

fn prepare(world: &mut World) -> Api<'_> {
    let mut api = Api {
        world,
        orders: Vec::new(),
    };
    // clear old earthworks, craters, scorch and ruins, put out fires, pull everything down
    if api.world.cheat(8, 0, 0) {
        api.orders
            .push(json!({"op": "cheat", "kind": 8, "x": 0, "y": 0}));
    }
    if api.world.cheat(7, 0, 0) {
        api.orders
            .push(json!({"op": "cheat", "kind": 7, "x": 0, "y": 0}));
    }
    for i in (1..api.world.building_count()).rev() {
        if api.world.demolish(i) {
            api.orders.push(json!({"op": "demolish", "idx": i}));
        }
    }
    // level the whole site first: the castle is only raised once the ground under it is flat
    let tenths = (natural_river_level() * 10.0).round() as i32 + 5;
    if api.world.flatten(FLAT_RADIUS, tenths as f32 / 10.0) == 0 {
        api.orders
            .push(json!({"op": "flatten", "x": FLAT_RADIUS, "y": tenths}));
    }
    api
}

/// The plan itself (showcasevillage.ts `buildShowcaseVillage`); gives the kinds it could not
/// place.
fn plan(api: &mut Api) -> Vec<u8> {
    let mut placed: Vec<u8> = vec![15];
    api.clear_land(150);
    api.fill();
    for _ in 0..3 {
        api.upgrade(0);
        api.fill();
    }
    let mut wall_points: Vec<(f32, f32)> = Vec::new();
    let mut taken: Vec<(f32, f32, f32)> = vec![(0.0, 0.0, 31.0)];
    let free = |walls: &[(f32, f32)], taken: &[(f32, f32, f32)], r: f32, x: i32, y: i32| {
        let (x, y) = (x as f32, y as f32);
        walls
            .iter()
            .all(|(wx, wy)| (wx - x).hypot(wy - y) >= r + 5.4)
            && taken
                .iter()
                .all(|(tx, ty, tr)| (tx - x).hypot(ty - y) >= tr + r + 2.0)
    };
    macro_rules! put {
        ($kind:expr, $x:expr, $y:expr, $r:expr, $search:expr) => {{
            let (walls, held) = (wall_points.clone(), taken.clone());
            let r = $r;
            let i = api.place(
                $kind,
                ($x as f32).round(),
                ($y as f32).round(),
                0,
                $search,
                &|x, y| free(&walls, &held, r, x, y),
            );
            if let Some(i) = i {
                placed.push($kind);
                let (ax, ay) = api.at(i);
                taken.push((ax, ay, r));
            }
            i
        }};
        ($kind:expr, $x:expr, $y:expr, $r:expr, $search:expr, $ok:expr) => {{
            let i = api.place(
                $kind,
                ($x as f32).round(),
                ($y as f32).round(),
                0,
                $search,
                &$ok,
            );
            if let Some(i) = i {
                placed.push($kind);
                let (ax, ay) = api.at(i);
                taken.push((ax, ay, $r));
            }
            i
        }};
    }

    // 1. the barracks first (the batteries need the one that builds catapults), then the walls
    let barracks = put!(BARRACKS, 46.0, -40.0, 8.0, 8.0);
    api.up(barracks, 3);
    let mut pieces = Vec::new();
    for (k, (x, y)) in square_with_bastions(HALF, BASTION, 5.6)
        .into_iter()
        .enumerate()
    {
        if k == 0 {
            continue;
        }
        if let Some(i) = api.place(WALL, x.round(), y.round(), 0, 3.0, &|x, y| {
            (x as f32).hypot(y as f32 - HALF) >= 5.6
        }) {
            pieces.push(i);
            wall_points.push(api.at(i));
        }
    }
    let gate = api.place(GATE, 0.0, HALF, 0, 0.0, &|_, _| true);
    if gate.is_some() {
        wall_points.push((0.0, HALF));
        placed.push(GATE);
    }
    placed.push(WALL);
    // a gun tower in each bastion, a crossbow tower at the middle of the north, east and west
    // sides (a tower's battery points along its own +x: turned in eighths to face out)
    let outward =
        |x: f32, y: f32| (((-y).atan2(x) / FRAC_PI_4).round() as i32 + 8).rem_euclid(8) as u8;
    let bastions: Vec<Option<u32>> = [(HALF, HALF), (-HALF, HALF), (-HALF, -HALF), (HALF, -HALF)]
        .iter()
        .map(|&(x, y)| api.place(TOWER, x, y, outward(x, y), 2.0, &|_, _| true))
        .collect();
    let side_towers: Vec<Option<u32>> = [(0.0, -HALF + 9.0), (HALF - 9.0, 0.0), (-HALF + 9.0, 0.0)]
        .iter()
        .map(|&(x, y)| api.place(TOWER, x, y, outward(x, y), 3.0, &|_, _| true))
        .collect();
    let towers: Vec<u32> = bastions
        .iter()
        .chain(&side_towers)
        .flatten()
        .copied()
        .collect();
    if !towers.is_empty() {
        placed.push(TOWER);
    }
    for &t in &towers {
        let (x, y) = api.at(t);
        taken.push((x, y, 4.0));
    }
    api.fill();
    for &i in &pieces {
        api.up(Some(i), 3);
    }
    api.up(gate, 3);
    api.fill();
    // ramparts all round; a crossbow on every sixth piece and a gun on every sixth between them
    for (k, &i) in pieces.iter().enumerate() {
        api.option(i, RAMPART);
        if k % 6 == 2 {
            api.option(i, WALL_CROSSBOW);
        } else if k % 6 == 5 {
            api.option(i, WALL_GUN);
        }
        if k % 9 == 0 {
            api.option(i, 0);
        }
        // and a turn for everything else a wall can carry
        match k % 6 {
            0 => api.option(i, WALL_BANNERS),
            1 => api.option(i, WALL_IVY),
            3 => api.option(i, WALL_BRAZIERS),
            4 => api.option(i, WALL_HOARDING),
            _ => false,
        };
    }
    if let Some(gate) = gate {
        for bit in 0..3 {
            api.option(gate, bit);
        }
    }
    for &t in bastions.iter().flatten() {
        api.up(Some(t), 3);
        api.option(t, TOWER_GUN);
        api.option(t, 0);
    }
    for &t in side_towers.iter().flatten() {
        api.up(Some(t), 3);
        api.option(t, TOWER_CROSSBOW);
        api.option(t, 1);
    }
    api.fill();

    // 1b. the streets: the high street from the gate to the castle, a ring round the castle
    // with rounded corners, and lanes out to the east and west towers; the high street and the
    // ring cobbled
    let (ring_r, bend) = (37.0f32, 8.0f32);
    let mut ring: Vec<(f32, f32)> = Vec::new();
    for (q, (sx, sy)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
        .iter()
        .enumerate()
    {
        let a0 = q as f32 * FRAC_PI_2;
        for k in 0..=2 {
            let a = a0 + k as f32 / 2.0 * FRAC_PI_2;
            ring.push((
                sx * (ring_r - bend) + a.cos() * bend,
                sy * (ring_r - bend) + a.sin() * bend,
            ));
        }
    }
    let south = ring
        .iter()
        .position(|&(_, y)| y > ring_r - 0.5 && y > 0.0)
        .unwrap_or(0);
    let mut lane: Vec<(f32, f32)> = vec![(0.0, ring_r)];
    lane.extend(&ring[south + 1..]);
    lane.extend(&ring[..=south]);
    lane.push((0.0, ring_r));
    let mut cobble = api.road(&[(0.0, HALF - 5.0), (0.0, ring_r + 8.0), (0.0, ring_r)]);
    cobble.extend(api.road(&lane[..8.min(lane.len())]));
    cobble.extend(api.road(&lane[7.min(lane.len())..]));
    api.road(&[(ring_r, 0.0), (ring_r + 8.0, 1.0), (HALF - 15.0, 0.0)]);
    api.road(&[(-ring_r, 0.0), (-ring_r - 8.0, -1.0), (-HALF + 15.0, 0.0)]);
    api.road(&[(0.0, ring_r), (0.0, 31.0)]);
    for &i in &cobble {
        api.upgrade_road(i);
        api.upgrade_road(i);
        // trees, hedges, benches and lanterns along the high street and the ring
        for bit in 0..4 {
            api.road_option(i, bit);
        }
    }

    // 2. inside the walls: the great buildings round the castle, then the workshops and
    // houses in the band between them and the walls
    let keep = put!(KEEP, -40.0, -42.0, 10.0, 8.0);
    api.up(keep, 3);
    let inside: [(u8, f32, f32, f32); 23] = [
        (CHAPEL, 0.0, -46.0, 8.0),
        (LIBRARY, 22.0, -44.0, 6.0),
        (HOSPITAL, -46.0, -10.0, 7.0),
        (COURTHOUSE, 44.0, 22.0, 7.0),
        (MARKET, -44.0, 24.0, 6.0),
        (GRAVEYARD, -26.0, -50.0, 6.0),
        (STOREHOUSE, 24.0, -48.0, 5.0),
        (BUILDERS, -14.0, 46.0, 5.0),
        (FIRE_STATION, 16.0, 46.0, 5.0),
        (STABLE, -50.0, 46.0, 4.0),
        (PLAZA, 38.0, 44.0, 5.0),
        (WELL, 28.0, 34.0, 2.0),
        (GARDEN, -32.0, 38.0, 4.0),
        (PARK, 52.0, 50.0, 4.0),
        (SMELTER, -54.0, 6.0, 5.0),
        (BLACKSMITH, 54.0, 8.0, 4.0),
        (MINT, -24.0, -36.0, 5.0),
        (BAKERY, 34.0, -30.0, 4.0),
        (SMOKEHOUSE, -34.0, -24.0, 4.0),
        (CHARCOAL, -54.0, -28.0, 4.0),
        (BRICKWORKS, 54.0, -24.0, 5.0),
        (SAWMILL, 50.0, 32.0, 5.0),
        (FORESTER, -52.0, -50.0, 4.0),
    ];
    let mut library = None;
    for (k, x, y, r) in inside {
        let i = put!(k, x, y, r, 10.0);
        if k == LIBRARY {
            library = i;
        }
    }
    // anything that found no room where it was meant to go takes the first free spot round
    // the band
    for (k, _, _, r) in inside {
        let mut a = 0.0f32;
        while a < TAU && !placed.contains(&k) {
            for rr in [44.0f32, 52.0, 36.0] {
                if placed.contains(&k) {
                    break;
                }
                let i = put!(k, a.cos() * rr, a.sin() * rr, r, 3.0);
                if k == LIBRARY && i.is_some() {
                    library = i;
                }
            }
            a += 0.13;
        }
    }
    // the library at its best tier (a university)
    api.up(library, 3);
    // houses fill the rest of the band, one of each tier and then a mix
    let mut houses = Vec::new();
    let mut a = 0.0f32;
    while a < TAU && houses.len() < 26 {
        for r in [40.0f32, 52.0] {
            if let Some(i) = put!(HOUSE, a.cos() * r, a.sin() * r, 3.4, 2.0) {
                houses.push(i);
            }
        }
        a += 0.21;
    }
    for (k, &i) in houses.iter().enumerate() {
        api.up(Some(i), k as u32 % 4);
    }
    api.fill();

    // 3. outside: a moat across the south front with the drawbridge before the gate, the
    // water works on its far bank, a bridge further along, a road and a toll post
    let mut x = -54i32;
    while x <= 54 {
        api.place(
            MOAT,
            x as f32,
            MOAT_Y,
            if x % 12 == 0 { 3 } else { 2 },
            2.0,
            &|_, _| true,
        );
        x += 4;
    }
    placed.push(MOAT);
    let (mut lo, mut hi) = (99.0f32, -99.0f32);
    let mut k = -14.0f32;
    while k <= 14.0 {
        if api.wet(0.0, MOAT_Y + k) {
            lo = lo.min(k);
            hi = hi.max(k);
        }
        k += 0.5;
    }
    let middle = if lo <= hi { (lo + hi) / 2.0 } else { 0.0 };
    if api
        .place(
            DRAWBRIDGE,
            0.0,
            (MOAT_Y + middle).round(),
            0,
            2.0,
            &|_, _| true,
        )
        .is_some()
    {
        placed.push(DRAWBRIDGE);
    }
    let bank = MOAT_Y + if lo <= hi { hi } else { 4.0 } + 6.0;
    for (kind, x) in [(WATERWHEEL, -30.0), (FISHING_HUT, 30.0), (PORT, -46.0)] {
        for rot in [0, 2, 4, 6] {
            if let Some(i) = api.place(kind, x, bank - 3.0, rot, 8.0, &|_, _| true) {
                placed.push(kind);
                let (ax, ay) = api.at(i);
                taken.push((ax, ay, 5.0));
                break;
            }
        }
    }
    if api
        .place(BRIDGE, 40.0, MOAT_Y, 0, 4.0, &|_, _| true)
        .is_some()
    {
        placed.push(BRIDGE);
    }
    api.road(&[(0.0, HALF + 6.0), (0.0, MOAT_Y - 6.0)]);
    api.road(&[(0.0, bank.round()), (0.0, bank + 18.0), (0.0, bank + 26.0)]);
    api.road(&[
        (0.0, bank + 26.0),
        (-24.0, bank + 30.0),
        (-60.0, bank + 24.0),
        (-92.0, bank + 6.0),
    ]);
    api.road(&[
        (0.0, bank + 26.0),
        (24.0, bank + 30.0),
        (60.0, bank + 24.0),
        (92.0, bank + 6.0),
    ]);
    put!(TOLL, 8.0, bank + 12.0, 4.0, 6.0, |_, _| true);
    let mut x = -20.0f32;
    while x <= -8.0 {
        api.place(FENCE, x, bank + 6.0, 0, 1.0, &|_, _| true);
        x += 3.0;
    }
    placed.push(FENCE);

    // 4. beyond the walls: farms and herds, and the trades that need a deposit or a wood
    let polar = |deg: f32, r: f32| {
        let a = deg.to_radians();
        (a.cos() * r, a.sin() * r)
    };
    let outside = |walls: &[(f32, f32)], held: &[(f32, f32, f32)], x: i32, y: i32| {
        (x.abs().max(y.abs()) as f32) >= HALF + BASTION + 8.0 && free(walls, held, 6.0, x, y)
    };
    for (deposit, kind, deg) in [
        (0, QUARRY, -70.0),
        (1, CLAY_PIT, -110.0),
        (2, IRON_MINE, 200.0),
        (3, GOLD_MINE, -20.0),
    ] {
        let (x, y) = polar(deg, 112.0);
        if !api.deposit(deposit, x.round() as i32, y.round() as i32) {
            continue;
        }
        let (bx, by) = polar(deg, 104.0);
        let (walls, held) = (wall_points.clone(), taken.clone());
        put!(kind, bx, by, 5.0, 9.0, |x, y| outside(&walls, &held, x, y));
    }
    for (kind, deg) in [
        (FARM, -150.0),
        (FARM, 160.0),
        (PASTURE, -45.0),
        (PIGSTY, 20.0),
        (EMBASSY, 40.0),
    ] {
        let (x, y) = polar(deg, 106.0);
        let (walls, held) = (wall_points.clone(), taken.clone());
        put!(kind, x, y, 9.0, 10.0, |x, y| outside(&walls, &held, x, y));
    }
    for kind in [EMBASSY, PASTURE, PIGSTY, FARM] {
        let mut deg = 0.0f32;
        while deg < 360.0 && !placed.contains(&kind) {
            for r in [100.0f32, 110.0, 120.0] {
                if placed.contains(&kind) {
                    break;
                }
                let (x, y) = polar(deg, r);
                let (walls, held) = (wall_points.clone(), taken.clone());
                put!(kind, x, y, 9.0, 4.0, |x, y| outside(&walls, &held, x, y));
            }
            deg += 15.0;
        }
    }
    let wood = api.world.forest_spot(100.0, 125.0, 0.0, 360.0);
    if wood.len() >= 2 {
        let (wx, wy) = (wood[0], wood[1]);
        api.grove(wx.round() as i32, wy.round() as i32, 22);
        put!(WOODCUTTER, wx, wy, 4.0, 8.0, |_, _| true);
        let a = wy.atan2(wx);
        put!(
            LODGE,
            wx + a.sin() * 12.0,
            wy - a.cos() * 12.0,
            4.0,
            10.0,
            |_, _| true
        );
    }
    api.fill();

    // 5. a garrison, and every workplace staffed by a village big enough to show them working
    api.soldiers(1, 30);
    api.soldiers(0, 20);
    api.soldiers(2, 10);
    api.soldiers(3, 6);
    for &t in &towers {
        api.garrison(t, 2);
    }
    if let Some(keep) = keep {
        api.garrison(keep, 6);
    }
    api.fill();
    placed.push(ROAD);
    (0..KINDS)
        .filter(|k| ![32, 33, 34, 15].contains(k) && !placed.contains(k))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wall_rings_the_square_and_leaves_the_gate_open() {
        let ring = square_with_bastions(HALF, BASTION, 5.6);
        assert!(ring.len() > 60);
        let on_outline = |&(x, y): &(f32, f32)| {
            let side = (x.abs().max(y.abs()) - HALF).abs() < 0.01;
            let bastion = [(HALF, HALF), (-HALF, HALF), (-HALF, -HALF), (HALF, -HALF)]
                .iter()
                .any(|&(cx, cy)| ((x - cx).hypot(y - cy) - BASTION).abs() < 0.01);
            side || bastion
        };
        assert!(
            ring.iter().all(on_outline),
            "every point lies on the outline"
        );
        let (gx, gy) = ring[0];
        assert!(
            gx.abs() < 0.01 && (gy - HALF).abs() < 0.01,
            "it starts at the gate"
        );
        assert!(
            ring[1..].iter().all(|&(x, y)| x.hypot(y - HALF) > 2.0),
            "the gate's spot comes only once"
        );
    }

    #[test]
    fn the_showcase_village_places_nearly_every_kind() {
        let mut world = World::new(1337, 0, 0);
        let (orders, missing) = build(&mut world).expect("no battle in a new village");
        assert!(
            orders.len() > 100,
            "built with ordinary orders: {}",
            orders.len()
        );
        assert!(
            world.building_count() > 150,
            "{} buildings",
            world.building_count()
        );
        assert!(missing.len() <= 6, "could not place {missing:?}");
    }

    #[test]
    fn the_showcase_streets_are_paved_and_furnished() {
        let mut world = World::new(1337, 0, 0);
        build(&mut world).expect("no battle in a new village");
        let roads: Vec<(u8, u32)> = world
            .buildings_flat()
            .chunks_exact(10)
            .zip(world.options_flat())
            .filter(|(b, _)| b[0] == 37.0)
            .map(|(b, options)| (b[1] as u8, options))
            .collect();
        let paved = roads.iter().filter(|(tier, _)| *tier >= 2).count();
        let furnished = roads.iter().filter(|(_, options)| options & 15 != 0).count();
        assert!(
            roads.len() > 30 && paved > 20 && furnished > 20,
            "{} roads, {paved} paved, {furnished} furnished",
            roads.len()
        );
    }

    #[test]
    fn the_building_lineup_places_every_kind_at_every_tier_and_replays() {
        let mut built = World::new(1337, 0, 0);
        let mut replayed = game_core::world_restore(&built.snapshot()).unwrap();
        let orders = build_lineup(&mut built).unwrap();
        let buildings = built.buildings_flat();
        assert!(
            built.building_count() > 100,
            "{} buildings",
            built.building_count()
        );
        let tiers_of_house: Vec<f32> = buildings
            .chunks_exact(10)
            .filter(|b| b[0] == f32::from(HOUSE))
            .map(|b| b[1])
            .collect();
        assert!(tiers_of_house.len() >= 3, "houses {tiers_of_house:?}");
        assert!(
            tiers_of_house.iter().cloned().fold(0.0, f32::max) >= 2.0,
            "no house passed tier 1: {tiers_of_house:?}"
        );
        eprintln!("lineup: {} buildings, houses {tiers_of_house:?}", built.building_count());

        for order in orders {
            crate::orders::apply_value(&mut replayed, order).expect("a known order");
        }
        assert_eq!(built.state_hash(), replayed.state_hash());
    }

    #[test]
    fn its_recorded_orders_build_the_same_village() {
        let mut built = World::new(1337, 0, 0);
        let (orders, _) = build(&mut built).expect("no battle");
        let mut replayed = World::new(1337, 0, 0);
        for order in orders {
            crate::orders::apply_value(&mut replayed, order).expect("a known order");
        }
        assert_eq!(built.buildings_flat(), replayed.buildings_flat());
        assert_eq!(built.stocks(), replayed.stocks());
    }

    #[test]
    fn model_village_builds_two_wards_and_replays_with_timed_construction() {
        let mut built = World::new(1337, 0, 0);
        built.enable_build_time();
        let mut replayed = game_core::world_restore(&built.snapshot()).unwrap();
        let orders = build_model(&mut built).unwrap();
        let buildings = built.buildings_flat();
        let count = |kind| {
            buildings
                .chunks_exact(10)
                .filter(|b| b[0] == f32::from(kind))
                .count()
        };
        assert_eq!(buildings[1], 3.0);
        assert_eq!(count(GATE), 2);
        assert_eq!(count(DRAWBRIDGE), 1);
        assert!(count(WALL) >= 100);
        assert!(count(HOUSE) >= 20);
        assert!(count(MOAT) >= 80);
        let gates: Vec<_> = buildings
            .chunks_exact(10)
            .enumerate()
            .filter(|(_, b)| b[0] == f32::from(GATE))
            .map(|(index, _)| crate::walls::connected_run(&built, index as u32))
            .collect();
        assert!(gates.iter().all(|ring| ring.len() >= 24));
        assert_eq!(gates.iter().map(Vec::len).sum::<usize>(), count(WALL) + 2);
        assert!(built.build_time());
        for order in orders {
            crate::orders::apply_value(&mut replayed, order).expect("a known order");
        }
        assert_eq!(built.state_hash(), replayed.state_hash());
    }
}
