//! Where a chosen building really goes, as in the browser (main.ts `buildingTarget`,
//! `buildingSnap`, `wallSnap`, `roadPoint`). Mills, fishing huts and ports move to the shore,
//! drawbridges to the moat, toll posts to the road, mines and quarries to their deposit, and a
//! gate or a tower takes the place of a piece of wall. The ghost and the click both ask here, so
//! what the ghost shows is what is built.

use bevy::prelude::*;
use game_core::{World, link_wall_pieces};

const WALL: u8 = 2;
const TOWER: u8 = 3;
const GATE: u8 = 22;
const DRAWBRIDGE: u8 = 23;
const MOAT: u8 = 24;
const WATERWHEEL: u8 = 29;
const RIVER: u8 = 32;
pub(crate) const RAISE: u8 = 33;
const LOWER: u8 = 34;
const PORT: u8 = 35;
const TOLL: u8 = 36;
pub(crate) const ROAD: u8 = 37;
pub(crate) const BRIDGE: u8 = 38;
const FISHING_HUT: u8 = 41;
/// A tower joins a wall at most this far away (wallnet.rs `TOWER_REACH`).
const TOWER_REACH: f32 = 7.2;
/// The longest stretch between two points of a road (roadtool.ts `MAX_GAP`).
const ROAD_GAP: f32 = 9.0;
/// The core lays at most this many points of a road in one order.
pub(crate) const ROAD_POINTS: usize = 64;

/// What placing needs of the building catalogue.
#[derive(serde::Deserialize)]
struct Rule {
    #[serde(default)]
    req: u8,
    #[serde(default, rename = "reqArg")]
    arg: u8,
    #[serde(default)]
    cost: Vec<(usize, i32)>,
    #[serde(default)]
    weight: f32,
}

fn rule(kind: u8) -> Option<&'static Rule> {
    static RULES: std::sync::OnceLock<Vec<Rule>> = std::sync::OnceLock::new();
    RULES
        .get_or_init(|| {
            serde_json::from_str(&game_core::catalog()).expect("valid building catalogue")
        })
        .get(kind as usize)
}

/// How heavy a building is: how hard it lands when it is put down (0 to 6).
pub(crate) fn weight(kind: u8) -> f32 {
    rule(kind).map_or(1.0, |rule| rule.weight)
}

/// The kind of deposit a mine, quarry or clay pit must stand against.
pub(crate) fn deposit_wanted(kind: u8) -> Option<u8> {
    rule(kind)
        .filter(|rule| rule.req == 1)
        .map(|rule| rule.arg)
}

pub(crate) fn is_earthwork(kind: u8) -> bool {
    matches!(kind, RAISE | LOWER)
}

/// A bridge as it would stand (`World::bridge_preview`), in map coordinates.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Crossing {
    pub(crate) centre: Vec2,
    pub(crate) angle: f32,
    pub(crate) length: f32,
    pub(crate) water: f32,
    pub(crate) planks: i32,
    pub(crate) wood: i32,
}

/// The spot, turn and answer for a building tried under the pointer.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Target {
    /// Relative to the village's origin, as `World::place` takes it.
    pub(crate) cell: IVec2,
    pub(crate) rotation: u8,
    /// 0 when it can be built, else the core's reason.
    pub(crate) code: i32,
    /// The wall piece that makes way for a gate or a tower.
    pub(crate) replaces: Option<u32>,
    pub(crate) crossing: Option<Crossing>,
}

fn cell_of(at: Vec2) -> IVec2 {
    (at + 0.5).floor().as_ivec2()
}

fn origin(world: &World) -> Vec2 {
    Vec2::new(world.origin_x() as f32, world.origin_y() as f32)
}

/// Where `kind` goes when the pointer is at `at` (village coordinates). `height` is the chosen
/// height of an earthwork, in half units.
pub(crate) fn target(world: &World, kind: u8, rotation: u8, at: Vec2, height: Option<i32>) -> Target {
    let cell = cell_of(at);
    let plain = |code| Target {
        cell,
        rotation,
        code,
        replaces: None,
        crossing: None,
    };
    if kind == BRIDGE {
        let preview = world.bridge_preview(cell.x, cell.y);
        let code = preview.first().map_or(-18, |&code| code as i32);
        let crossing = preview.get(1..8).map(|p| Crossing {
            centre: Vec2::new(p[0], p[1]),
            angle: p[2],
            length: p[3],
            water: p[4],
            planks: p[5] as i32,
            wood: p[6] as i32,
        });
        return Target {
            crossing,
            ..plain(code)
        };
    }
    if matches!(kind, GATE | TOWER) {
        if let Some((index, piece, turn)) = wall_piece(world, kind, at + origin(world)) {
            let cell = cell_of(piece - origin(world));
            return Target {
                cell,
                rotation: turn,
                code: world.can_place_replacing(kind, cell.x, cell.y, index),
                replaces: Some(index),
                crossing: None,
            };
        }
        if kind == GATE {
            return plain(-20);
        }
    }
    let snapped = snap(world, kind, cell);
    if snapped.is_none() && matches!(kind, WATERWHEEL | PORT | FISHING_HUT) {
        return plain(-16);
    }
    let (cell, rotation) = snapped.unwrap_or((cell, rotation));
    let code = match height.filter(|_| is_earthwork(kind)) {
        Some(height) => {
            let height = crate::ground_tools::in_units(Some(height));
            world.earthwork_check(kind, cell.x, cell.y, height)
        }
        None => world.can_place(kind, cell.x, cell.y),
    };
    Target {
        cell,
        rotation,
        code,
        replaces: None,
        crossing: None,
    }
}

fn snap(world: &World, kind: u8, cell: IVec2) -> Option<(IVec2, u8)> {
    let spot = match kind {
        WATERWHEEL => world.waterwheel_snap(cell.x, cell.y),
        FISHING_HUT => world.fishing_hut_snap(cell.x, cell.y),
        PORT => world.port_snap(cell.x, cell.y),
        DRAWBRIDGE => world.drawbridge_snap(cell.x, cell.y),
        TOLL => world.toll_snap(cell.x, cell.y),
        _ => return beside_deposit(world, kind, cell),
    };
    (spot.len() >= 3).then(|| {
        (
            Vec2::new(spot[0], spot[1]).round().as_ivec2(),
            (spot[2] as i32).rem_euclid(8) as u8,
        )
    })
}

/// A mine, quarry or clay pit stands on the side of the nearest matching deposit the pointer is
/// on, its door away from it.
fn beside_deposit(world: &World, kind: u8, cell: IVec2) -> Option<(IVec2, u8)> {
    let wanted = deposit_wanted(kind)?;
    let home = origin(world);
    let pointer = home + cell.as_vec2();
    let deposit = world
        .deposits_flat()
        .chunks_exact(5)
        .filter(|deposit| deposit[0] == f32::from(wanted) && deposit[3] > 0.0)
        .map(|deposit| Vec2::new(deposit[1], deposit[2]))
        .filter(|at| at.distance(pointer) < 18.0 && world.height_at(at.x, at.y) >= 0.3)
        .min_by(|a, b| a.distance_squared(pointer).total_cmp(&b.distance_squared(pointer)))?;
    let mut side = pointer - deposit;
    if side.length() < 0.8 {
        side = home - deposit;
    }
    let step = std::f32::consts::PI / 12.0;
    let side = Vec2::from_angle((side.y.atan2(side.x) / step).round() * step);
    let off = if kind == 6 { 4.6 } else { 3.8 };
    let turn = (side.x.atan2(side.y) / std::f32::consts::FRAC_PI_4).round() as i32;
    Some((
        (deposit + side * off - home).round().as_ivec2(),
        turn.rem_euclid(8) as u8,
    ))
}

/// The wall piece a gate or tower at `at` (map coordinates) would replace: its building index,
/// where it stands, and the turn that lines the newcomer up with the wall.
fn wall_piece(world: &World, kind: u8, at: Vec2) -> Option<(u32, Vec2, u8)> {
    let socket = socket(world, kind, at)?;
    Some((socket.index, socket.at, socket.turn))
}

/// The wall piece that makes way, and the pieces that will close up to what comes there.
struct Socket {
    index: u32,
    at: Vec2,
    turn: u8,
    /// The neighbours: where, whether they are wall themselves, and their tier.
    ends: Vec<(Vec2, bool, u8)>,
    /// The tier of the piece that makes way.
    tier: u8,
}

/// What a gate or tower dropped onto a wall run is joined to (main.ts `wallSnap`).
pub(crate) struct Joins {
    /// The stretches of wall that will close up to it (map coordinates).
    pub(crate) spans: Vec<[Vec2; 2]>,
    /// The tier of that wall.
    pub(crate) tier: u8,
    /// The way the wall runs under a tower, which then stands on a block of masonry.
    pub(crate) base: Option<Vec2>,
}

pub(crate) fn joins(world: &World, kind: u8, target: &Target) -> Option<Joins> {
    let replaced = target.replaces?;
    let socket = socket(world, kind, target.cell.as_vec2() + origin(world))
        .filter(|socket| socket.index == replaced)?;
    let trim = if kind == TOWER {
        crate::walls::TOWER_HALF[0] - 0.25
    } else {
        game_core::GATE_HALF + 0.7
    };
    let spans = socket
        .ends
        .iter()
        .filter(|(end, wall, _)| *wall && end.distance(socket.at) - trim > 0.3)
        .map(|&(end, ..)| [end, socket.at + (end - socket.at).normalize_or_zero() * trim])
        .collect();
    let base = socket.ends.first().filter(|_| kind == TOWER);
    Some(Joins {
        spans,
        tier: socket.ends.iter().map(|end| end.2).max().unwrap_or(socket.tier).min(3),
        base: base.map(|&(end, ..)| (end - socket.at).normalize_or(Vec2::X)),
    })
}

fn socket(world: &World, kind: u8, at: Vec2) -> Option<Socket> {
    let reach = if kind == TOWER { 4.0 } else { 3.0 };
    let pieces = world.wall_pieces();
    let place = |index: usize| Vec2::new(pieces[index].x, pieces[index].y);
    let chosen = (0..pieces.len())
        .filter(|&index| pieces[index].kind == WALL && place(index).distance(at) < reach)
        .min_by(|&a, &b| place(a).distance(at).total_cmp(&place(b).distance(at)))?;
    let (_, adjacent) = link_wall_pieces(&pieces);
    let here = place(chosen);
    let ends: Vec<(Vec2, bool, u8)> = adjacent[chosen]
        .iter()
        .copied()
        .filter(|&next| match pieces[next].kind {
            WALL => true,
            GATE => kind == TOWER,
            TOWER => kind == GATE,
            _ => false,
        })
        .map(|next| (place(next), pieces[next].kind == WALL, pieces[next].tier))
        .filter(|(end, ..)| kind != TOWER || end.distance(here) <= TOWER_REACH)
        .collect();
    let index = pieces[chosen].b;
    let angle = match ends.as_slice() {
        [] => world
            .buildings_flat()
            .get(index * 10 + 4)
            .copied()
            .unwrap_or(0.0)
            * std::f32::consts::FRAC_PI_4,
        [(end, ..)] => -(end.y - here.y).atan2(end.x - here.x),
        [(a, ..), (b, ..), ..] => -(b.y - a.y).atan2(b.x - a.x),
    };
    let turn = (angle / std::f32::consts::FRAC_PI_4).round() as i32;
    Some(Socket {
        index: index as u32,
        at: here,
        turn: turn.rem_euclid(8) as u8,
        ends,
        tier: pieces[chosen].tier,
    })
}

/// The price of so many of a kind: "20 wood, 10 stone".
pub(crate) fn price(kind: u8, count: usize) -> String {
    let cost = rule(kind).map_or(&[][..], |rule| &rule.cost);
    cost.iter()
        .filter_map(|&(resource, each)| {
            let name = crate::campaign::RESOURCE_NAMES.get(resource as usize)?;
            Some(format!("{} {}", each as usize * count, name.to_lowercase()))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Which pieces of a stroke can be laid, each with those before it standing and paid for. An
/// earthwork may have a chosen height (in half units).
pub(crate) fn stroke_check(world: &World, pieces: &[i32], height: Option<i32>) -> Vec<i32> {
    let kind = pieces.first().map_or(0, |&kind| kind as u8);
    let Some(height) = height.filter(|_| is_earthwork(kind)) else {
        return world.place_batch_check(pieces);
    };
    let height = crate::ground_tools::in_units(Some(height));
    let stocks = world.stocks();
    let paid = rule(kind)
        .map_or(&[][..], |rule| &rule.cost)
        .iter()
        .map(|&(resource, each)| stocks.get(resource as usize).copied().unwrap_or(0) / each.max(1))
        .min()
        .unwrap_or(i32::MAX);
    pieces
        .chunks_exact(4)
        .zip(0..)
        .map(|(piece, index)| {
            if index < paid {
                world.earthwork_check(kind, piece[1], piece[2], height)
            } else {
                -6
            }
        })
        .collect()
}

/// The drawbridge a new gate gets when a moat or river lies just in front of it (main.ts
/// `autoBridge`): where it goes and its turn.
pub(crate) fn bridge_before_gate(world: &World, gate: IVec2) -> Option<(IVec2, u8)> {
    let home = origin(world);
    let gate = gate.as_vec2();
    let out = gate.normalize_or(Vec2::X);
    let mut best: Option<(f32, Vec2)> = None;
    for building in world.buildings_flat().chunks_exact(10) {
        match building[0] as u8 {
            DRAWBRIDGE => return None,
            MOAT | RIVER => {
                let at = Vec2::new(building[2], building[3]) - home;
                let away = at - gate;
                let distance = away.length();
                if distance < 11.0
                    && away.dot(out) > distance * 0.6
                    && best.is_none_or(|(nearest, _)| distance < nearest)
                {
                    best = Some((distance, at));
                }
            }
            _ => {}
        }
    }
    let (_, at) = best?;
    let turn = (out.x.atan2(out.y) / std::f32::consts::FRAC_PI_4).round() as i32;
    Some((at.round().as_ivec2(), turn.rem_euclid(8) as u8))
}

/// Where a point of a road clicked at `at` goes, and whether it joined a node or another road.
pub(crate) fn road_point(world: &World, at: Vec2) -> (Vec2, bool) {
    let cell = cell_of(at);
    match world.road_snap(cell.x, cell.y).get(..2) {
        Some(spot) => (Vec2::new(spot[0], spot[1]), true),
        None => (at, false),
    }
}

/// Extra points on long stretches, so every stretch is short enough for the core.
pub(crate) fn subdivide(points: &[Vec2]) -> Vec<Vec2> {
    let mut out: Vec<Vec2> = points.first().copied().into_iter().collect();
    for pair in points.windows(2) {
        let steps = (pair[0].distance(pair[1]) / ROAD_GAP).ceil().max(1.0) as usize;
        out.extend((1..=steps).map(|k| pair[0].lerp(pair[1], k as f32 / steps as f32)));
    }
    out
}

/// The smooth line through the points, as the core will draw the road.
pub(crate) fn curve(points: &[Vec2]) -> Vec<Vec2> {
    if points.len() < 2 {
        return points.to_vec();
    }
    let mut out = vec![points[0]];
    for i in 0..points.len() - 1 {
        let (p, q) = (points[i], points[i + 1]);
        let start = if i > 0 { (q - points[i - 1]) * 0.5 } else { q - p };
        let end = points.get(i + 2).map_or(q - p, |next| (*next - p) * 0.5);
        let steps = ((p.distance(q) / 1.5).ceil() as usize).clamp(2, 48);
        for k in 1..steps {
            let t = k as f32 / steps as f32;
            let (t2, t3) = (t * t, t * t * t);
            out.push(
                p * (2.0 * t3 - 3.0 * t2 + 1.0)
                    + start * (t3 - 2.0 * t2 + t)
                    + q * (3.0 * t2 - 2.0 * t3)
                    + end * (t3 - t2),
            );
        }
        out.push(q);
    }
    out
}

/// A road as the clicks so far and the pointer would make it.
#[derive(Clone, PartialEq, Debug, Default)]
pub(crate) struct RoadPlan {
    /// Each point and whether a piece can stand there.
    pub(crate) posts: Vec<(Vec2, bool)>,
    pub(crate) line: Vec<Vec2>,
    pub(crate) wood: i32,
    pub(crate) enough: bool,
}

impl RoadPlan {
    pub(crate) fn blocked(&self) -> usize {
        self.posts.iter().filter(|(_, free)| !free).count()
    }
}

/// `joined`: whether the first and the last point joined a node or a road.
pub(crate) fn road_plan(world: &World, corners: &[Vec2], joined: [bool; 2]) -> RoadPlan {
    let points = subdivide(corners);
    let last = points.len().saturating_sub(1);
    let posts: Vec<_> = points
        .iter()
        .enumerate()
        .map(|(index, &at)| {
            let on_road = (index == 0 && joined[0]) || (index == last && last > 0 && joined[1]);
            let cell = cell_of(at);
            (at, on_road || world.road_can(cell.x, cell.y) == 0)
        })
        .collect();
    let ends = usize::from(joined[0]) + usize::from(joined[1] && last > 0);
    let each: i32 = rule(ROAD).map_or(1, |rule| rule.cost.iter().map(|&(_, amount)| amount).sum());
    let wood = points.len().saturating_sub(ends).max(1) as i32 * each;
    RoadPlan {
        line: curve(&points),
        posts,
        wood,
        enough: world.stocks().first().is_some_and(|&stock| stock >= wood),
    }
}

/// What to do with the chosen building, shown beside the ghost.
pub(crate) fn hint(kind: u8, height: Option<i32>, target: &Target) -> String {
    match kind {
        PORT => "The pier turns toward open water by itself · click to build · Esc cancels".into(),
        GATE => "Click to turn this wall piece into a gate · Esc cancels".into(),
        TOWER if target.replaces.is_some() => {
            "Click to put the tower in the wall here · Esc cancels".into()
        }
        DRAWBRIDGE => "Lies square across the moat · click to build · Esc cancels".into(),
        TOLL => "Stands on the road, which runs through its gate · click to build".into(),
        BRIDGE => target.crossing.map_or_else(String::new, |crossing| {
            format!(
                "{:.0} units of water, {:.0} long · {} planks, {} wood · click to build",
                crossing.water, crossing.length, crossing.planks, crossing.wood
            )
        }),
        RAISE | LOWER => {
            let height = height.map_or_else(
                || format!("Auto ({})", if kind == RAISE { "+2.2" } else { "-2.2" }),
                |height| format!("to {:.1}", crate::ground_tools::in_units(Some(height))),
            );
            format!("{} the ground {height}", if kind == RAISE { "Raise" } else { "Lower" })
        }
        MOAT => format!(
            "{:.1}x wide · R makes it thinner or broader · Alt = any angle",
            1.0 + 0.13 * f32::from(target.rotation)
        ),
        _ => "Click to build · R rotates · Esc cancels".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roads_are_cut_into_short_stretches_and_drawn_smooth() {
        let corners = [Vec2::ZERO, Vec2::new(20.0, 0.0), Vec2::new(20.0, 5.0)];
        let points = subdivide(&corners);
        assert!(points.windows(2).all(|p| p[0].distance(p[1]) <= ROAD_GAP + 1e-3));
        assert_eq!(points.len(), 5);
        let line = curve(&points);
        assert_eq!(line.first(), points.first());
        assert_eq!(line.last(), points.last());
        assert!(points.iter().all(|p| line.iter().any(|q| q.distance(*p) < 1e-3)));
    }

    #[test]
    fn mines_and_quarries_know_their_deposit() {
        assert!((0..50).filter_map(deposit_wanted).count() >= 3);
        assert_eq!(deposit_wanted(0), None);
    }

    #[test]
    fn a_gate_takes_the_place_of_a_wall_piece_and_lines_up_with_it() {
        let mut world = World::new(7, 0, 0);
        world.cheat(3, 0, 0);
        let row = (0..60)
            .flat_map(|dy| [20 + dy, -20 - dy])
            .find(|&dy| (-2..=2).all(|k| world.can_place(WALL, k * 6, dy) == 0))
            .expect("a straight run of open ground");
        for k in -2..=2 {
            assert!(world.place(WALL, k * 6, row, 0) >= 0);
        }
        let home = origin(&world);
        let near = Vec2::new(1.4, row as f32 + 1.0);
        let gate = target(&world, GATE, 3, near, None);
        assert_eq!(gate.cell, IVec2::new(0, row), "it moves onto the piece");
        assert!(gate.replaces.is_some());
        assert_eq!(gate.rotation % 4, 0, "along the run, whatever turn was chosen");
        let away = target(&world, GATE, 0, near + Vec2::new(0.0, 12.0), None);
        assert_eq!(away.code, -20, "a gate needs a wall");
        assert_eq!(away.replaces, None);
        assert!(home.is_finite());
    }

    #[test]
    fn what_stands_at_the_shore_says_so_away_from_it() {
        let world = World::new(7, 0, 0);
        for kind in [WATERWHEEL, FISHING_HUT, PORT] {
            for step in 0..12 {
                let at = Vec2::from_angle(step as f32 * 0.5) * 30.0;
                let target = target(&world, kind, 0, at, None);
                let snapped = snap(&world, kind, cell_of(at));
                assert_eq!(target.code == -16 && snapped.is_none(), snapped.is_none());
                if let Some((cell, turn)) = snapped {
                    assert_eq!((target.cell, target.rotation), (cell, turn));
                }
            }
        }
    }
}
