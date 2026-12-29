use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use bevy::{
    asset::RenderAssetUsages,
    gltf::{Gltf, GltfMaterial},
    mesh::Indices,
    prelude::*,
    render::render_resource::PrimitiveTopology,
};
use game_core::{GATE_HALF, WallPiece, World, link_wall_pieces};

use crate::{
    atmosphere::SceneMotion,
    building_surfaces::{self, BuildingMaterial},
    scene::{ModelLibrary, WorldScene},
    session::Session,
    terrain::FARTHEST,
};

#[path = "wall_fittings.rs"]
mod fittings;
use fittings::{Battery, CROSSBOW, GUN, IVY, LEAVES, Post};

const WALL: u8 = 2;
const TOWER: u8 = 3;
const FENCE: u8 = 21;
const GATE: u8 = 22;
const HEIGHT: [f32; 4] = [2.4, 3.0, 3.8, 4.4];
const WIDTH: [f32; 4] = [0.8, 1.2, 2.2, 2.6];
const PARAPET: [f32; 4] = [0.0, 0.5, 0.7, 0.9];
const PARAPET_WIDTH: f32 = 0.24;
const RAMPART: u32 = 16;
const STAIR: u32 = 1;
pub(crate) const TOWER_HALF: [f32; 4] = [1.6, 1.95, 2.05, 2.45];
pub(crate) const TOWER_FLOOR: [f32; 4] = [4.95, 4.25, 6.85, 8.65];
const WOOD: usize = 0;
const IRON: usize = 4;
const WHITE: [f32; 4] = [1.0; 4];
const WALK: [f32; 4] = [0.74, 0.68, 0.60, 1.0];
const CAP: [f32; 4] = [1.12, 1.10, 1.06, 1.0];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum WallBrush {
    Stone,
    Option(u8),
    Crossbowman,
}

pub(crate) const BRUSHES: &[(WallBrush, &str)] = &[
    (WallBrush::Stone, "Stone"),
    (WallBrush::Option(0), "Stairs"),
    (WallBrush::Option(4), "Rampart"),
    (WallBrush::Crossbowman, "Crossbowman"),
    (WallBrush::Option(2), "Hoarding"),
    (WallBrush::Option(1), "Banners"),
    (WallBrush::Option(3), "Braziers"),
    (WallBrush::Option(7), "Ivy"),
];

/// The connected run edited as a group. Towers meet a run without joining two selections.
pub(crate) fn connected_run(world: &World, selected: u32) -> Vec<WallPiece> {
    let pieces: Vec<_> = world.wall_pieces().into_iter()
        .filter(|piece| matches!(piece.kind, WALL | GATE | FENCE))
        .collect();
    let Some(start) = pieces.iter().position(|piece| piece.b == selected as usize) else {
        return Vec::new();
    };
    let (_, adjacent) = link_wall_pieces(&pieces);
    let mut pending = vec![start];
    let mut visited = BTreeSet::from([start]);
    while let Some(index) = pending.pop() {
        pending.extend(adjacent[index].iter().copied().filter(|&next| visited.insert(next)));
    }
    visited.into_iter().map(|index| pieces[index]).collect()
}

pub(crate) fn pieces_along(world: &World, start: Vec2, end: Vec2) -> Vec<WallPiece> {
    let segment = end - start;
    let mut pieces: Vec<_> = world.wall_pieces().into_iter()
        .filter(|piece| matches!(piece.kind, WALL | GATE))
        .filter_map(|piece| {
            let at = Vec2::new(piece.x, piece.y);
            let distance = (at - start).dot(segment) / segment.length_squared().max(0.001);
            let fraction = distance.clamp(0.0, 1.0);
            (at.distance_squared(start + segment * fraction) <= 2.6_f32.powi(2))
                .then_some((fraction, piece))
        })
        .collect();
    pieces.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.b.cmp(&b.1.b)));
    pieces.into_iter().map(|(_, piece)| piece).collect()
}

/// The flight of stairs this piece would get, in scene coordinates.
pub(crate) fn stair_mesh(world: &World, piece: WallPiece, origin: Vec2) -> Option<Mesh> {
    let pieces = world.wall_pieces();
    let (edges, adjacent) = link_wall_pieces(&pieces);
    let boundary = boundary(&pieces, &edges);
    let i = pieces.iter().position(|other| other.b == piece.b)?;
    let at = point(piece);
    let axis = adjacent[i].first().map_or_else(
        || Vec2::from_angle(-f32::from(piece.rot) * std::f32::consts::FRAC_PI_4),
        |&other| (point(pieces[other]) - at).normalize_or(Vec2::X),
    );
    let mut batches = BTreeMap::new();
    let mut draw = WallDraw {
        world,
        origin,
        boundary: &boundary,
        batches: &mut batches,
        leaves: &mut Vec::new(),
    };
    draw.stair(at, axis, tier(piece), piece.options & RAMPART != 0);
    let mut parts = batches.into_values().map(Builder::mesh);
    let mut whole = parts.next()?;
    for part in parts {
        whole.merge(&part).ok()?;
    }
    whole.remove_attribute(Mesh::ATTRIBUTE_COLOR);
    Some(whole)
}

type Batch = (i32, i32, usize);
type Batches = BTreeMap<Batch, Builder>;

#[derive(PartialEq)]
pub struct Layout {
    pieces: Vec<WallPiece>,
    closed: Vec<u32>,
    terrain: u32,
}

#[derive(Component)]
struct GateLeaf {
    at: Vec2,
    push: Vec2,
}

pub struct WallGeometry {
    leaves: Vec<(GateLeaf, usize, Mesh)>,
    pub meshes: Vec<(usize, Mesh)>,
    pub joined_towers: BTreeSet<usize>,
}

impl Layout {
    pub fn from_world(world: &World) -> Self {
        Self {
            pieces: world.wall_pieces(),
            closed: world.gates_shut_flat(),
            terrain: world.terrain_version(),
        }
    }

    pub fn geometry(&self, world: &World, origin: Vec2) -> WallGeometry {
        let (edges, adjacent) = link_wall_pieces(&self.pieces);
        let joined_towers = self
            .pieces
            .iter()
            .zip(&adjacent)
            .filter_map(|(piece, neighbors)| {
                (piece.kind == TOWER && !neighbors.is_empty()).then_some(piece.b)
            })
            .collect();
        let towers = curtain_towers(&self.pieces, &adjacent);
        let boundary = boundary(&self.pieces, &edges);
        let mut batches = BTreeMap::new();
        let mut leaves = Vec::new();
        let mut draw = WallDraw {
            world,
            origin,
            boundary: &boundary,
            batches: &mut batches,
            leaves: &mut leaves,
        };
        let axis = |index: usize| {
            let at = point(self.pieces[index]);
            match adjacent[index].as_slice() {
                [a, b, ..] if self.pieces[index].kind == GATE => {
                    (point(self.pieces[*b]) - point(self.pieces[*a])).normalize_or_zero()
                }
                [a, ..] => (point(self.pieces[*a]) - at).normalize_or_zero(),
                [] => Vec2::from_angle(
                    -f32::from(self.pieces[index].rot) * std::f32::consts::FRAC_PI_4,
                ),
            }
        };
        let end = |index: usize, toward: Vec2| {
            let piece = self.pieces[index];
            let at = point(piece);
            match piece.kind {
                GATE => {
                    let along = axis(index);
                    at + along * (GATE_HALF + 0.7) * (toward - at).dot(along).signum()
                }
                TOWER => at + (toward - at).normalize_or_zero() * (TOWER_HALF[tier(piece)] - 0.25),
                _ => at,
            }
        };
        let mitre = |index: usize, other: usize, normal: Vec2, half: f32| {
            let [a, b] = adjacent[index].as_slice() else {
                return 0.0;
            };
            if self.pieces[index].kind != WALL || towers[index] {
                return 0.0;
            }
            let beside = if *a == other { *b } else { *a };
            let at = point(self.pieces[index]);
            (bend(self.pieces[index], self.pieces[*a], self.pieces[*b]).min(1.4) * 0.5).tan()
                * half
                * normal.dot(point(self.pieces[beside]) - at).signum()
        };
        // A plain joint in a straight run: its buttress stands a little proud of the wall's faces.
        let buttress = |index: usize| {
            self.pieces[index].kind == WALL
                && tier(self.pieces[index]) >= 1
                && !towers[index]
                && match adjacent[index].as_slice() {
                    [a, b] => bend(self.pieces[index], self.pieces[*a], self.pieces[*b]) < 0.02,
                    _ => true,
                }
        };
        // A gun stands on whichever of its piece's runs has the most clear walk between the posts
        // at its two ends, in the middle of that stretch.
        let guns: Vec<Option<Battery>> = self
            .pieces
            .iter()
            .enumerate()
            .map(|(i, &piece)| {
                let level = tier(piece);
                if piece.kind != WALL
                    || level == 0
                    || piece.options & RAMPART == 0
                    || piece.options & (CROSSBOW | GUN) == 0
                {
                    return None;
                }
                let clear = |k: usize| {
                    if towers[k] || self.pieces[k].kind != WALL {
                        WIDTH[level] * 0.8 + 1.28
                    } else {
                        1.0
                    }
                };
                adjacent[i]
                    .iter()
                    .map(|&to| {
                        let length = point(piece).distance(point(self.pieces[to]));
                        let first = clear(i);
                        let last = length
                            - if self.pieces[to].kind == GATE {
                                GATE_HALF + 1.9
                            } else {
                                clear(to)
                            };
                        let at = if last >= first { (first + last) * 0.5 } else { length * 0.5 };
                        (last - first, Battery { to, at })
                    })
                    .reduce(|best, next| if next.0 > best.0 { next } else { best })
                    .map(|(_, gun)| gun)
            })
            .collect();
        for (i, j) in edges {
            let (a, b) = (self.pieces[i], self.pieces[j]);
            let (at, to) = (point(a), point(b));
            if a.kind == FENCE {
                draw.fence(at, to, a.b.min(b.b));
                continue;
            }
            if a.kind != WALL && b.kind != WALL {
                continue;
            }
            if a.kind != GATE
                && b.kind != GATE
                && self.pieces.iter().any(|gate| {
                    gate.kind == GATE && distance_to_segment(point(*gate), at, to) < GATE_HALF + 0.4
                })
            {
                continue;
            }
            let start = end(i, to);
            let stop = end(j, at);
            if (stop - start).dot(to - at) <= 0.0 || start.distance(stop) <= 0.4 {
                continue;
            }
            let level = match (a.kind == WALL, b.kind == WALL) {
                (true, true) => tier(a).min(tier(b)),
                (true, false) => tier(a),
                _ => tier(b),
            };
            let width = WIDTH[level]
                * if a.kind == WALL && b.kind == WALL && a.options & b.options & RAMPART != 0 {
                    1.6
                } else {
                    1.0
                };
            let along = (stop - start).normalize();
            let normal = along.perp();
            let length = start.distance(stop);
            let ports = [(i, j, false), (j, i, true)]
                .into_iter()
                .filter_map(|(from, to, back)| {
                    let gun = guns[from].filter(|gun| gun.to == to)?;
                    let at = if back { length - gun.at } else { gun.at };
                    Some([at - 0.75, at + 0.75])
                })
                .collect();
            if level >= 1 {
                // each piece that has ivy grows it over its own half of the run, clear of a tower's
                // footing; where a buttress stands proud of the face the leaves climb over it
                let own = |piece: WallPiece| {
                    WIDTH[tier(piece)] * if piece.options & RAMPART != 0 { 0.8 } else { 0.5 }
                };
                let proud = |k: usize| if buttress(k) { own(self.pieces[k]) + 0.2 } else { 0.0 };
                let (near, far) = (proud(i), proud(j));
                let (near_top, far_top) = (HEIGHT[tier(a)] - 0.45, HEIGHT[tier(b)] - 0.45);
                let depth = |s: f32, h: f32| {
                    let near = if s < near && h < near_top { near } else { 0.0 };
                    let far = if s > length - far && h < far_top { far } else { 0.0 };
                    (width * 0.5).max(near).max(far)
                };
                for (k, piece, back) in [(i, a, false), (j, b, true)] {
                    if piece.kind != WALL || piece.options & IVY == 0 {
                        continue;
                    }
                    let clear = if towers[k] { own(piece) + 0.5 } else { 0.0 };
                    let range = if back {
                        [length * 0.5, length - clear]
                    } else {
                        [clear, length * 0.5]
                    };
                    draw.ivy(start, along, range, level, piece.b, depth);
                }
            }
            draw.run(Run {
                ports,
                start,
                stop,
                width,
                level,
                mitres: [
                    mitre(i, j, normal, width * 0.5),
                    -mitre(j, i, normal, width * 0.5),
                ],
                stairs: [
                    a.kind == WALL && a.options & STAIR != 0,
                    b.kind == WALL && b.options & STAIR != 0,
                ],
                id: a.b.min(b.b),
            });
        }
        for (i, piece) in self.pieces.iter().copied().enumerate() {
            let at = point(piece);
            let direction = axis(i);
            let level = tier(piece);
            match piece.kind {
                WALL => {
                    if adjacent[i].is_empty() {
                        if level >= 1 && piece.options & IVY != 0 {
                            let half = WIDTH[level] * 0.5;
                            draw.ivy(at - direction * 2.4, direction, [0.0, 4.8], level, piece.b, |_, _| half);
                        }
                        draw.run(Run {
                            ports: Vec::new(),
                            start: at - direction * 2.4,
                            stop: at + direction * 2.4,
                            width: WIDTH[level],
                            level,
                            mitres: [0.0; 2],
                            stairs: [false; 2],
                            id: piece.b,
                        });
                        draw.post(at, direction, level, piece.options, true);
                    } else if towers[i]
                        || adjacent[i].len() != 2
                        || bend(
                            piece,
                            self.pieces[adjacent[i][0]],
                            self.pieces[adjacent[i][1]],
                        ) < 0.02
                    {
                        draw.post(at, direction, level, piece.options, towers[i]);
                    }
                    if piece.options & STAIR != 0 {
                        draw.stair(at, direction, level, piece.options & RAMPART != 0);
                    }
                    let way = |to: usize| (point(self.pieces[to]) - at).normalize_or(direction);
                    let ways: Vec<Vec2> = if adjacent[i].is_empty() {
                        vec![direction]
                    } else {
                        adjacent[i].iter().map(|&to| way(to)).collect()
                    };
                    let ports: Vec<Vec<f32>> = if adjacent[i].is_empty() {
                        vec![Vec::new()]
                    } else {
                        let gun = |from: usize, to: usize| {
                            guns[from].filter(|gun| gun.to == to).map(|gun| gun.at)
                        };
                        adjacent[i]
                            .iter()
                            .map(|&to| {
                                let length = at.distance(point(self.pieces[to]));
                                gun(i, to).into_iter().chain(gun(to, i).map(|at| length - at)).collect()
                            })
                            .collect()
                    };
                    draw.fit_post(&Post {
                        at,
                        ways: &ways,
                        ports: &ports,
                        level,
                        options: piece.options,
                        tower: towers[i] || adjacent[i].is_empty(),
                        gun: guns[i].map(|gun| (way(gun.to), gun.at)),
                    });
                }
                GATE => draw.gate(
                    at,
                    direction,
                    level,
                    piece.options,
                    self.closed.contains(&(piece.b as u32)),
                ),
                TOWER if !adjacent[i].is_empty() => {
                    let style = adjacent[i]
                        .iter()
                        .map(|&j| tier(self.pieces[j]))
                        .max()
                        .unwrap_or(level);
                    draw.pillar(
                        at,
                        direction,
                        TOWER_HALF[level],
                        draw.height(at) + TOWER_FLOOR[level],
                        style,
                        false,
                    );
                }
                FENCE if adjacent[i].is_empty() => {
                    draw.fence(at - direction * 1.8, at + direction * 1.8, piece.b)
                }
                _ => {}
            }
        }
        let meshes = batches
            .into_iter()
            .map(|((_, _, style), builder)| (style, builder.mesh()))
            .collect();
        WallGeometry {
            meshes,
            leaves: leaves
                .into_iter()
                .map(|(leaf, style, builder)| (leaf, style, builder.mesh()))
                .collect(),
            joined_towers,
        }
    }
}

/// The lines that divide inside from outside.
fn boundary(pieces: &[WallPiece], edges: &[(usize, usize)]) -> Vec<(Vec2, Vec2)> {
    edges
        .iter()
        .filter(|&&(a, _)| pieces[a].kind != FENCE)
        .map(|&(a, b)| (point(pieces[a]), point(pieces[b])))
        .collect()
}

/// The ways guards walk on the walls (tools/assets/src/render/walls.ts `buildWalks`): for every connected
/// stretch of stone wall with a stair, from the foot of the stair along every piece of the stretch,
/// coming back the same way at a dead end; and how many of the points are the stair's. World
/// coordinates.
pub(crate) fn guard_walks(world: &World) -> Vec<(Vec<Vec3>, usize)> {
    let pieces = world.wall_pieces();
    let (edges, adjacent) = link_wall_pieces(&pieces);
    let boundary = boundary(&pieces, &edges);
    let draw = WallDraw {
        world,
        origin: Vec2::ZERO,
        boundary: &boundary,
        batches: &mut BTreeMap::new(),
        leaves: &mut Vec::new(),
    };
    let stone = |i: usize| matches!(pieces[i].kind, WALL | GATE) && tier(pieces[i]) >= 1;
    let floor = |i: usize| {
        let (at, level) = (point(pieces[i]), tier(pieces[i]));
        let up = if pieces[i].kind == GATE {
            (HEIGHT[level] + 1.5 + level as f32 * 0.25).max(5.4) + 0.3
        } else {
            HEIGHT[level]
        };
        vertex(at, draw.height(at) + up)
    };
    let mut seen = BTreeSet::new();
    let mut walks = Vec::new();
    for first in 0..pieces.len() {
        if !stone(first) || !seen.insert(first) {
            continue;
        }
        let mut stretch = vec![first];
        let mut k = 0;
        while k < stretch.len() {
            for &next in &adjacent[stretch[k]] {
                if stone(next) && seen.insert(next) {
                    stretch.push(next);
                }
            }
            k += 1;
        }
        let stairs = stretch.iter().copied().find(|&i| {
            pieces[i].kind == WALL && pieces[i].options & STAIR != 0 && !adjacent[i].is_empty()
        });
        let Some(start) = stairs.filter(|_| stretch.len() > 1) else {
            continue;
        };
        let (at, level) = (point(pieces[start]), tier(pieces[start]));
        let axis = (point(pieces[adjacent[start][0]]) - at).normalize_or_zero();
        let normal = axis.perp() * draw.inside(at + axis * 1.2, axis.perp());
        let wide = pieces[start].options & RAMPART != 0;
        let off = WIDTH[level] * if wide { 0.8 } else { 0.5 } + 0.62;
        let steps = (HEIGHT[level] / 0.34).ceil();
        let foot = at + axis * (1.4 + steps * 0.34) + normal * off;
        let landing = at + axis * 0.9 + normal * off;
        let mut walk = vec![
            vertex(foot, draw.height(foot)),
            vertex(landing, draw.height(at) + HEIGHT[level]),
        ];
        // depth first, stepping back over the same pieces
        let mut visited = BTreeSet::from([start]);
        let mut path = vec![start];
        walk.push(floor(start));
        while let Some(&here) = path.last() {
            let next = adjacent[here]
                .iter()
                .copied()
                .find(|&next| stone(next) && visited.insert(next));
            if let Some(next) = next {
                path.push(next);
            } else {
                path.pop();
            }
            if let Some(&here) = path.last() {
                walk.push(floor(here));
            }
        }
        walks.push((walk, 2));
    }
    walks
}

/// Where soldiers stand on the walls: on the wall walk, and on top of the towers and gates in it. The rules
/// of a battle only know that somebody is at the post by a piece of wall, a step or two to any side of it.
#[derive(Default)]
pub(crate) struct WallTops(Vec<WallTop>);

struct WallTop {
    at: Vec2,
    kind: Top,
    /// The height of the floor above the ground (of a gate: above the sea).
    floor: f32,
    /// How far from the middle of the walk or the roof there is room to stand.
    room: f32,
}

enum Top {
    /// The ways along the wall to the next pieces, and how far there is walk that way.
    Walk(Vec<(Vec2, f32)>),
    Tower,
    /// The way along the wall.
    Gate(Vec2),
}

/// How far the back foot of a man who fights is behind him.
const LEG: f32 = 0.55;

impl WallTops {
    pub(crate) fn of(world: &World) -> Self {
        Self::among(&world.wall_pieces(), |at| world.height_at(at.x, at.y).max(-0.3))
    }

    fn among(pieces: &[WallPiece], ground: impl Fn(Vec2) -> f32) -> Self {
        let (_, adjacent) = link_wall_pieces(pieces);
        let towers = curtain_towers(pieces, &adjacent);
        let top = |i: usize| {
            let (piece, level) = (pieces[i], tier(pieces[i]));
            let at = point(piece);
            let turned = Vec2::from_angle(-f32::from(piece.rot) * std::f32::consts::FRAC_PI_4);
            let half = WIDTH[level] * if piece.options & RAMPART != 0 { 0.8 } else { 0.5 };
            match piece.kind {
                _ if level == 0 => None,
                WALL if towers[i] || adjacent[i].is_empty() => {
                    let floor = HEIGHT[level] + [0.35, 0.9, 0.9, 1.5][level] + 0.28;
                    Some(WallTop { at, kind: Top::Tower, floor, room: (half + 0.4 - LEG).max(0.3) })
                }
                WALL => {
                    let ways = adjacent[i].iter().map(|&next| {
                        let to = point(pieces[next]) - at;
                        let kept = match pieces[next].kind {
                            GATE => GATE_HALF + 1.7,
                            TOWER => TOWER_HALF[tier(pieces[next])] + 0.4,
                            _ if towers[next] => WIDTH[tier(pieces[next])] * 0.8 + 0.7,
                            _ => to.length() * 0.5,
                        };
                        (to.normalize_or_zero(), (to.length() - kept).max(0.0))
                    });
                    let room = (half - PARAPET_WIDTH - LEG).max(0.0);
                    Some(WallTop { at, kind: Top::Walk(ways.collect()), floor: HEIGHT[level], room })
                }
                GATE => {
                    let along = match adjacent[i].as_slice() {
                        [a, b, ..] => (point(pieces[*b]) - point(pieces[*a])).normalize_or(turned),
                        [a] => (point(pieces[*a]) - at).normalize_or(turned),
                        [] => turned,
                    };
                    let ground = [at, at - along * GATE_HALF, at + along * GATE_HALF]
                        .map(&ground)
                        .into_iter()
                        .fold(f32::MIN, f32::max);
                    let half = (0.72 + level as f32 * 0.06).max(WIDTH[level] * 0.5 + 0.12);
                    let floor = ground + (HEIGHT[level] + 1.5 + level as f32 * 0.25).max(5.4) - 0.08;
                    Some(WallTop { at, kind: Top::Gate(along), floor, room: (half - LEG).max(0.0) })
                }
                _ => None,
            }
        };
        Self((0..pieces.len()).filter_map(top).collect())
    }

    /// Where he stands whom the rules have at the post `at`, and how high.
    pub(crate) fn stand(&self, world: &World, at: Vec2) -> Option<Vec3> {
        self.stand_on(|at| world.height_at(at.x, at.y).max(-0.3), at)
    }

    fn stand_on(&self, ground: impl Fn(Vec2) -> f32, at: Vec2) -> Option<Vec3> {
        let top = self
            .0
            .iter()
            .map(|top| (top.at.distance_squared(at), top))
            .filter(|(far, _)| *far < 4.5 * 4.5)
            .min_by(|a, b| a.0.total_cmp(&b.0))?
            .1;
        let off = at - top.at;
        // (beside the walk he stands as far along it as he was from the middle: those of one post keep their distance)
        let along = |way: Vec2, most: f32| {
            let (on, aside) = (off.dot(way), off.dot(way.perp()));
            let on = if aside.abs() > top.room { off.length().copysign(on) } else { on };
            top.at + way * on.clamp(-most, most) + way.perp() * aside.clamp(-top.room, top.room)
        };
        Some(match &top.kind {
            Top::Tower => {
                let stand = top.at + off.clamp_length_max(top.room);
                vertex(stand, ground(top.at) + top.floor)
            }
            Top::Gate(way) => vertex(along(*way, GATE_HALF - 0.4), top.floor),
            Top::Walk(ways) => {
                let (way, most) = *ways.iter().max_by(|a, b| off.dot(a.0).total_cmp(&off.dot(b.0)))?;
                let aside = off.dot(way.perp()).abs();
                // (who is straight beside the middle can go either way, and goes where there is more room)
                let longest = ways.iter().max_by(|a, b| a.1.total_cmp(&b.1)).filter(|longest| {
                    aside > top.room && off.dot(way) < aside * 0.5 && most < off.length() && most < longest.1
                });
                let stand = longest.map_or_else(
                    || along(way, most),
                    |&(way, most)| {
                        let aside = off.dot(way.perp()).clamp(-top.room, top.room);
                        top.at + way * off.length().min(most) + way.perp() * aside
                    },
                );
                vertex(stand, ground(stand) + top.floor)
            }
        })
    }
}

fn point(piece: WallPiece) -> Vec2 {
    Vec2::new(piece.x, piece.y)
}

fn tier(piece: WallPiece) -> usize {
    usize::from(piece.tier.min(3))
}

fn distance_to_segment(at: Vec2, a: Vec2, b: Vec2) -> f32 {
    let line = b - a;
    let along = ((at - a).dot(line) / line.length_squared().max(0.0001)).clamp(0.0, 1.0);
    at.distance(a + line * along)
}

fn bend(at: WallPiece, a: WallPiece, b: WallPiece) -> f32 {
    let a = (point(a) - point(at)).normalize_or_zero();
    let b = (point(b) - point(at)).normalize_or_zero();
    std::f32::consts::PI - a.dot(b).clamp(-1.0, 1.0).acos()
}

fn curtain_towers(pieces: &[WallPiece], adjacent: &[Vec<usize>]) -> Vec<bool> {
    let fixed = |i: usize| {
        let piece = pieces[i];
        piece.kind == WALL
            && (piece.tier == 0
                || adjacent[i].len() != 2
                || adjacent[i].iter().any(|&j| {
                    let other = pieces[j];
                    other.kind == WALL
                        && (other.tier < piece.tier
                            || piece.options & !other.options & RAMPART != 0)
                }))
    };
    let mut towers: Vec<_> = (0..pieces.len()).map(fixed).collect();
    let free: Vec<_> = pieces
        .iter()
        .enumerate()
        .map(|(i, piece)| piece.kind == WALL && !towers[i])
        .collect();
    let mut seen = vec![false; pieces.len()];
    let angles: Vec<_> = adjacent
        .iter()
        .enumerate()
        .map(|(i, neighbors)| match neighbors.as_slice() {
            [a, b] if free[i] => bend(pieces[i], pieces[*a], pieces[*b]),
            _ => 0.0,
        })
        .collect();
    for closed in [false, true] {
        for i in 0..pieces.len() {
            let starts = if closed {
                if free[i] {
                    adjacent[i]
                        .first()
                        .map(|&previous| (i, previous))
                        .into_iter()
                        .collect::<Vec<_>>()
                } else {
                    Vec::new()
                }
            } else if !free[i] {
                adjacent[i].iter().map(|&next| (next, i)).collect()
            } else {
                Vec::new()
            };
            for (mut current, mut previous) in starts {
                let mut run = Vec::new();
                while free[current] && !seen[current] {
                    seen[current] = true;
                    run.push(current);
                    let next = if adjacent[current][0] == previous {
                        adjacent[current][1]
                    } else {
                        adjacent[current][0]
                    };
                    (current, previous) = (next, current);
                }
                if !run.is_empty() {
                    space_towers(&run, closed, &angles, &mut towers);
                }
            }
        }
    }
    towers
}

fn space_towers(run: &[usize], closed: bool, angles: &[f32], towers: &mut [bool]) {
    let len = run.len() as i32;
    let mut chosen = if closed { Vec::new() } else { vec![-1, len] };
    let mut corners: Vec<_> = (0..len)
        .filter(|&i| angles[run[i as usize]] > 1.0)
        .collect();
    corners.sort_by(|&a, &b| angles[run[b as usize]].total_cmp(&angles[run[a as usize]]));
    for corner in corners {
        let clearance = if angles[run[corner as usize]] > 1.2 {
            2
        } else {
            3
        };
        if chosen.iter().all(|&other| {
            let distance = (other - corner).abs();
            (if closed {
                distance.min(len - distance)
            } else {
                distance
            }) >= clearance
        }) {
            chosen.push(corner);
        }
    }
    if chosen.is_empty() {
        chosen.push(0);
    }
    chosen.sort_unstable();
    if closed {
        chosen.push(chosen[0] + len);
    }
    for &post in &chosen {
        if (0..len).contains(&post) {
            towers[run[post as usize]] = true;
        }
    }
    for ends in chosen.windows(2) {
        let distance = ends[1] - ends[0];
        let count = (distance + 4) / 5;
        for i in 1..count {
            let post = (ends[0] + (distance * i * 2 + count) / (count * 2)).rem_euclid(len);
            towers[run[post as usize]] = true;
        }
    }
}

#[derive(Default)]
struct Builder {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

fn vertex(at: Vec2, y: f32) -> Vec3 {
    Vec3::new(at.x, y, at.y)
}

impl Builder {
    fn face<const N: usize>(&mut self, corners: [Vec3; N], uv: [[f32; 2]; N], color: [f32; 4]) {
        let normal = (corners[1] - corners[0])
            .cross(corners[2] - corners[0])
            .normalize_or_zero()
            .to_array();
        let first = self.positions.len() as u32;
        self.positions.extend(corners.map(|at| at.to_array()));
        self.normals.extend([normal; N]);
        self.uv.extend(uv);
        self.colors.extend([color; N]);
        for i in 1..N as u32 - 1 {
            self.indices.extend([first, first + i, first + i + 1]);
        }
    }

    fn side(
        &mut self,
        a: Vec2,
        b: Vec2,
        low: [f32; 2],
        high: [f32; 2],
        u: [f32; 2],
        tint: [f32; 4],
    ) {
        self.face(
            [
                vertex(a, low[0]),
                vertex(a, high[0]),
                vertex(b, high[1]),
                vertex(b, low[1]),
            ],
            [
                [u[0], -low[0] * 0.5],
                [u[0], -high[0] * 0.5],
                [u[1], -high[1] * 0.5],
                [u[1], -low[1] * 0.5],
            ],
            tint,
        );
    }

    fn block(&mut self, at: Vec2, axis: Vec2, half: Vec2, range: [f32; 2], tint: [f32; 4]) {
        let along = axis * half.x;
        let across = axis.perp() * half.y;
        let corners = [
            at - along - across,
            at + along - across,
            at + along + across,
            at - along + across,
        ];
        for i in 0..4 {
            let a = corners[i];
            let b = corners[(i + 1) % 4];
            self.side(
                a,
                b,
                [range[0]; 2],
                [range[1]; 2],
                [0.0, a.distance(b) * 0.5],
                tint,
            );
        }
        self.face(
            [corners[3], corners[2], corners[1], corners[0]].map(|at| vertex(at, range[1])),
            [[0.0, 0.0], [half.x, 0.0], [half.x, half.y], [0.0, half.y]],
            tint,
        );
        self.face(
            corners.map(|at| vertex(at, range[0])),
            [[0.0, 0.0], [half.x, 0.0], [half.x, half.y], [0.0, half.y]],
            tint,
        );
    }

    fn mesh(self) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(self.indices));
        crate::mesh_memory::add_tangents(&mut mesh);
        mesh
    }
}

struct Run {
    start: Vec2,
    stop: Vec2,
    width: f32,
    level: usize,
    mitres: [f32; 2],
    stairs: [bool; 2],
    /// Stretches of the outer parapet left open: a gun fires through them.
    ports: Vec<[f32; 2]>,
    id: usize,
}

/// See `WallDraw::inside`.
fn inner_side(boundary: &[(Vec2, Vec2)], hall: Vec2, at: Vec2, normal: Vec2) -> f32 {
    // the fewest walls that a look away from the wall crosses, but for one look through a gap
    let depth = |side: f32| {
        let away = normal * side;
        let from = at + away * 0.3;
        let mut walls = [0; 9];
        for (turn, walls) in walls.iter_mut().enumerate() {
            let ray = Vec2::from_angle((turn as f32 - 4.0) * 0.29 + 0.03).rotate(away);
            *walls = boundary
                .iter()
                .filter(|(a, b)| {
                    let edge = *b - *a;
                    let delta = *a - from;
                    let determinant = ray.perp_dot(edge);
                    determinant.abs() > 0.00001
                        && delta.perp_dot(edge) / determinant > 0.0
                        && (0.0..1.0).contains(&(delta.perp_dot(ray) / determinant))
                })
                .count();
        }
        walls.sort_unstable();
        walls[1]
    };
    match depth(1.0).cmp(&depth(-1.0)) {
        Ordering::Greater => 1.0,
        Ordering::Less => -1.0,
        Ordering::Equal if (hall - at).dot(normal) < 0.0 => -1.0,
        Ordering::Equal => 1.0,
    }
}

struct WallDraw<'a> {
    world: &'a World,
    origin: Vec2,
    boundary: &'a [(Vec2, Vec2)],
    batches: &'a mut Batches,
    leaves: &'a mut Vec<(GateLeaf, usize, Builder)>,
}

/// A mesh of the walls of another village.
pub(crate) struct WallPart {
    pub style: usize,
    pub tile: u32,
    pub at: Vec2,
    pub mesh: Mesh,
}

impl WallGeometry {
    /// Its meshes with their style and place, for a village whose gates nobody opens here, and
    /// the same number for those that stand together.
    pub(crate) fn parts(self) -> (Vec<WallPart>, BTreeSet<usize>) {
        let mut parts: Vec<WallPart> = Vec::new();
        for (style, mesh) in self.meshes {
            // they come tile by tile, with each style once
            let tile = parts.last().map_or(0, |last| last.tile + u32::from(style <= last.style));
            parts.push(WallPart { style, tile, at: Vec2::ZERO, mesh });
        }
        for (leaf, style, mesh) in self.leaves {
            let tile = parts.last().map_or(0, |last| last.tile + 1);
            parts.push(WallPart { style, tile, at: leaf.at, mesh });
        }
        for part in &mut parts {
            // (lighter ones for the distance are made from it: building_lod.rs)
            part.mesh.asset_usage = RenderAssetUsages::default();
        }
        (parts, self.joined_towers)
    }
}

impl WallDraw<'_> {
    /// The hall of the village these walls are for.
    fn hall(&self) -> Vec2 {
        Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32)
    }

    fn height(&self, at: Vec2) -> f32 {
        self.world.height_at(at.x, at.y).max(-0.3)
    }

    fn batch(&mut self, at: Vec2, style: usize) -> &mut Builder {
        let tile = ((at - self.origin) / 64.0).floor().as_ivec2();
        self.batches.entry((tile.x, tile.y, style)).or_default()
    }

    /// Which side of the wall at `at` is the inner one: 1 along `normal`, -1 against it. It is the
    /// side with more walls between it and the open country, so it also holds for a ring within a
    /// ring; with no difference, the side of the hall (tools/assets/src/render/wallgraph.ts `insideSide`).
    fn inside(&self, at: Vec2, normal: Vec2) -> f32 {
        inner_side(self.boundary, self.hall(), at, normal)
    }

    fn run(&mut self, run: Run) {
        let length = run.start.distance(run.stop);
        let axis = (run.stop - run.start) / length;
        let normal = axis.perp();
        let centre = (run.start + run.stop) * 0.5;
        if (centre - self.origin).abs().max_element() > FARTHEST {
            return;
        }
        let (half, level) = (run.width * 0.5, run.level);
        let origin = self.origin;
        let sample = |s: f32, across: f32| {
            let t = s / length;
            let mitre = run.mitres[0] * (1.0 - t) + run.mitres[1] * t;
            run.start + axis * (s + across / half * mitre) + normal * across - origin
        };
        let ground = |s: f32| {
            let at = run.start + axis * s;
            let g = self.height(at);
            let low = g
                .min(self.height(at + normal * 3.0))
                .min(self.height(at - normal * 3.0))
                - 0.7;
            (low, g + HEIGHT[level])
        };
        let samples: Vec<_> = (0..=length.ceil() as usize)
            .map(|i| {
                let s = (i as f32).min(length);
                let (low, high) = ground(s);
                (s, low, high)
            })
            .collect();
        let inner = (run.stairs[0] || run.stairs[1] || !run.ports.is_empty())
            .then(|| self.inside(centre, normal));
        let mesh = self.batch(centre, level);
        for pair in samples.windows(2) {
            let (s, low, high) = pair[0];
            let (t, next_low, next_high) = pair[1];
            let u = (s + run.id as f32 * 0.37) * 0.5;
            let v = u + (t - s) * 0.5;
            mesh.side(
                sample(s, -half),
                sample(t, -half),
                [low, next_low],
                [high, next_high],
                [u, v],
                WHITE,
            );
            mesh.side(
                sample(t, half),
                sample(s, half),
                [next_low, low],
                [next_high, high],
                [v, u],
                WHITE,
            );
            mesh.face(
                [
                    vertex(sample(s, half), high),
                    vertex(sample(t, half), next_high),
                    vertex(sample(t, -half), next_high),
                    vertex(sample(s, -half), high),
                ],
                [[u, 0.0], [v, 0.0], [v, half], [u, half]],
                if level == 0 { WHITE } else { WALK },
            );
            if level == 0 {
                if t - s > 0.35 {
                    let middle = (s + t) * 0.5;
                    let deck = (high + next_high) * 0.5;
                    for side in [-1.0, 1.0] {
                        mesh.block(
                            sample(middle, side * (half + 0.028)),
                            axis,
                            Vec2::new(0.055, 0.043),
                            [deck - HEIGHT[level] + 0.15, deck - 0.09],
                            [0.78, 0.70, 0.58, 1.0],
                        );
                    }
                }
            } else {
                for side in [-1.0, 1.0] {
                    let (a, b, ya, yb, ua, ub) = if side < 0.0 {
                        (s, t, high, next_high, u, v)
                    } else {
                        (t, s, next_high, high, v, u)
                    };
                    for (below, height, relief, tint) in [
                        (HEIGHT[level] - 0.10, 0.24, 0.052, [0.83, 0.79, 0.72, 1.0]),
                        (0.32, 0.13, 0.035, CAP),
                    ] {
                        let a_out = sample(a, side * (half + relief));
                        let b_out = sample(b, side * (half + relief));
                        mesh.side(
                            a_out,
                            b_out,
                            [ya - below, yb - below],
                            [ya - below + height, yb - below + height],
                            [ua, ub],
                            tint,
                        );
                        let a_in = sample(a, side * half);
                        let b_in = sample(b, side * half);
                        mesh.face(
                            [
                                vertex(a_out, ya - below + height),
                                vertex(a_in, ya - below + height),
                                vertex(b_in, yb - below + height),
                                vertex(b_out, yb - below + height),
                            ],
                            [[ua, 0.0], [ua, relief], [ub, relief], [ub, 0.0]],
                            tint,
                        );
                    }
                }
            }
            if level == 0 {
                continue;
            }
            for side in [-1.0, 1.0] {
                if Some(side) == inner
                    && ((run.stairs[0] && s < 1.4) || (run.stairs[1] && t > length - 1.4))
                {
                    continue;
                }
                let stop = if level == 3 { t.min(s + 0.62) } else { t };
                if inner.is_some_and(|inner| inner != side)
                    && run.ports.iter().any(|port| s < port[1] && stop > port[0])
                {
                    continue;
                }
                let offset = side * (half - PARAPET_WIDTH * 0.5 + 0.035);
                let a = sample(s, offset);
                let b = sample(stop, offset);
                let base = high.min(next_high) - 0.04;
                mesh.block(
                    (a + b) * 0.5,
                    axis,
                    Vec2::new(a.distance(b) * 0.5, PARAPET_WIDTH * 0.5),
                    [
                        base,
                        base + PARAPET[level] + if level == 3 { 0.14 } else { 0.04 },
                    ],
                    WHITE,
                );
            }
        }
        for (i, (s, low, high)) in [samples[0], samples[samples.len() - 1]]
            .into_iter()
            .enumerate()
        {
            let sign = if i == 0 { 1.0 } else { -1.0 };
            mesh.side(
                sample(s, sign * half),
                sample(s, -sign * half),
                [low; 2],
                [high; 2],
                [0.0, half],
                WHITE,
            );
        }
    }

    fn pillar(&mut self, at: Vec2, axis: Vec2, half: f32, top: f32, style: usize, cap: bool) {
        if (at - self.origin).abs().max_element() > FARTHEST {
            return;
        }
        let mut base = self.height(at);
        for offset in [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y] {
            base = base.min(self.height(at + offset * (half + 2.5)));
        }
        let local = at - self.origin;
        let mesh = self.batch(at, style);
        mesh.block(local, axis, Vec2::splat(half), [base - 0.7, top], WHITE);
        if cap && style >= 1 {
            mesh.block(
                local,
                axis,
                Vec2::splat(half + 0.12),
                [top, top + 0.28],
                CAP,
            );
        }
    }

    fn post(&mut self, at: Vec2, axis: Vec2, level: usize, options: u32, tower: bool) {
        let wide = if options & RAMPART != 0 { 1.6 } else { 1.0 };
        let extra = if tower {
            [0.35, 0.9, 0.9, 1.5][level]
        } else {
            -0.75
        };
        self.pillar(
            at,
            axis,
            WIDTH[level] * wide * 0.5 + if tower { 0.28 } else { 0.2 },
            self.height(at) + HEIGHT[level] + extra,
            level,
            true,
        );
    }

    fn stair(&mut self, at: Vec2, axis: Vec2, level: usize, wide: bool) {
        if (at - self.origin).abs().max_element() > FARTHEST {
            return;
        }
        let normal = axis.perp() * self.inside(at + axis * 1.2, axis.perp());
        let half = WIDTH[level] * if wide { 0.8 } else { 0.5 };
        let off = half + 0.62;
        let top = self.height(at) + HEIGHT[level];
        let landing = at + axis * 0.9 + normal * (half + 0.58);
        let stone = [0.92, 0.90, 0.88, 1.0];
        let plank = [0.74, 0.59, 0.44, 1.0];
        let origin = self.origin;
        let base = self.height(landing) - 0.5;
        self.batch(landing, 2).block(
            landing - origin,
            axis,
            Vec2::new(0.505, 0.6),
            [base, top - 0.06],
            stone,
        );
        self.batch(landing, WOOD).block(
            landing - origin,
            axis,
            Vec2::new(0.51, 0.62),
            [top - 0.06, top + 0.02],
            plank,
        );
        let steps = (HEIGHT[level] / 0.34).ceil() as usize;
        for step in 1..steps {
            let distance = 1.4 + (step as f32 - 0.5) * 0.34;
            let tread = at + axis * distance + normal * off;
            let ground = self.height(tread);
            let top = (top - step as f32 * HEIGHT[level] / steps as f32).max(ground + 0.1);
            self.batch(tread, 2).block(
                tread - origin,
                axis,
                Vec2::new(0.175, 0.56),
                [ground - 0.5, top - 0.06],
                stone,
            );
            self.batch(tread, WOOD).block(
                tread - origin + axis * 0.02,
                axis,
                Vec2::new(0.2, 0.6),
                [top - 0.06, top + 0.03],
                plank,
            );
        }
    }

    fn gate(&mut self, at: Vec2, axis: Vec2, level: usize, options: u32, shut: bool) {
        if (at - self.origin).abs().max_element() > FARTHEST {
            return;
        }
        let half = (0.72 + level as f32 * 0.06).max(WIDTH[level] * 0.5 + 0.12);
        let a = at - axis * GATE_HALF;
        let b = at + axis * GATE_HALF;
        let ground = self.height(at).max(self.height(a)).max(self.height(b));
        let height = (HEIGHT[level] + 1.5 + level as f32 * 0.25).max(5.4);
        let top = ground + height;
        for side in [a, b] {
            self.pillar(side, axis, half, top, level, true);
        }
        let local = at - self.origin;
        let lintel = [top - 1.08, top - 0.08];
        self.batch(at, level).block(
            local,
            axis,
            Vec2::new(GATE_HALF, half + 0.07),
            lintel,
            WHITE,
        );
        if level >= 1 {
            let radius = GATE_HALF - half;
            let rise = radius * 0.53;
            let spring = lintel[0] - rise + 0.025;
            let shoulder = half + 0.104;
            let mesh = self.batch(at, level);
            for i in 0..15 {
                let angle0 = i as f32 * std::f32::consts::PI / 15.0 + 0.007;
                let angle1 = (i + 1) as f32 * std::f32::consts::PI / 15.0 - 0.007;
                let point = |angle: f32, trim: f32, across: f32| {
                    vertex(
                        local + axis * (angle.cos() * (radius + trim))
                            + axis.perp() * across,
                        spring + angle.sin() * (rise + trim),
                    )
                };
                let face = |across| {
                    [
                        point(angle0, 0.0, across),
                        point(angle0, 0.23, across),
                        point(angle1, 0.23, across),
                        point(angle1, 0.0, across),
                    ]
                };
                let uv = [[0.0, 0.23], [0.0, 0.0], [0.36, 0.0], [0.36, 0.23]];
                let tint = if i % 4 == 1 { WHITE } else { CAP };
                let farther = face(-shoulder);
                let nearer = face(shoulder);
                mesh.face([farther[3], farther[2], farther[1], farther[0]], uv, tint);
                mesh.face(nearer, uv, tint);
                mesh.face(
                    [farther[0], nearer[0], nearer[3], farther[3]],
                    [[0.0, 0.0], [0.0, 1.0], [0.3, 1.0], [0.3, 0.0]],
                    WALK,
                );
            }
        }
        if shut {
            let open = GATE_HALF - half + 0.12;
            let base = self.height(at) - 0.3;
            let high = lintel[0] + 0.02;
            let mut wood = Builder::default();
            let mut iron = Builder::default();
            wood.block(Vec2::ZERO, axis, Vec2::new(open, 0.16), [base, high], WHITE);
            for i in -4..=4 {
                wood.block(
                    axis * (i as f32 * open * 0.218),
                    axis,
                    Vec2::new(0.026, 0.174),
                    [base, high],
                    [0.80, 0.73, 0.63, 1.0],
                );
            }
            wood.block(
                Vec2::ZERO,
                axis,
                Vec2::new(0.05, 0.22),
                [base, high],
                [0.55, 0.55, 0.55, 1.0],
            );
            for fraction in [0.22, 0.52, 0.8] {
                let y = base + (high - base) * fraction;
                iron.block(
                    Vec2::ZERO,
                    axis,
                    Vec2::new(open, 0.19),
                    [y - 0.1, y + 0.1],
                    WHITE,
                );
            }
            for (style, builder) in [(WOOD, wood), (IRON, iron)] {
                self.leaves.push((
                    GateLeaf {
                        at: local,
                        push: axis.perp(),
                    },
                    style,
                    builder,
                ));
            }
        } else {
            for i in -3..=3 {
                self.batch(at, IRON).block(
                    local + axis * (i as f32 * 0.38),
                    axis,
                    Vec2::splat(0.05),
                    [lintel[0] - 1.0, lintel[0]],
                    WHITE,
                );
            }
        }
        self.fit_gate(at, axis, level, options, half, top);
        if level >= 1 && options & 8 != 0 {
            let inside = self.inside(at, axis.perp());
            let hut = at
                + axis * inside * (GATE_HALF + (1.35 - half).max(0.0) + 0.1)
                + axis.perp() * inside * (half + 1.25);
            let base = self.height(hut);
            let local = hut - self.origin;
            self.batch(hut, level).block(
                local,
                axis,
                Vec2::new(1.1, 0.9),
                [base - 0.3, base + 1.9],
                [0.85, 0.75, 0.6, 1.0],
            );
            self.batch(hut, level).block(
                local,
                axis,
                Vec2::new(1.35, 1.15),
                [base + 1.9, base + 2.1],
                [0.5, 0.35, 0.28, 1.0],
            );
        }
    }

    fn fence(&mut self, a: Vec2, b: Vec2, id: usize) {
        let count = (a.distance(b) / 0.62).round().max(2.0) as usize;
        let axis = (b - a).normalize_or_zero();
        let normal = axis.perp();
        let step = a.distance(b) / count as f32;
        let interior = if (self.hall() - (a + b) * 0.5).dot(normal) < 0.0 {
            -1.0
        } else {
            1.0
        };
        for i in 0..=count {
            let hash = ((id as f64 * 12.9898 + i as f64 * 78.233).sin() * 43758.5453)
                .rem_euclid(1.0) as f32;
            self.log(
                a.lerp(b, i as f32 / count as f32) + normal * ((hash - 0.5) * 0.14),
                1.9 + hash * 0.7,
                0.209 + hash * 0.051,
                hash,
            );
            if i < count && step > 0.05 {
                let rail = a + axis * (step * (i as f32 + 0.5)) + normal * interior * 0.196;
                let y = self.height(rail);
                let origin = self.origin;
                for offset in [0.61, 1.29] {
                    self.batch(rail, WOOD).block(
                        rail - origin,
                        axis,
                        Vec2::new(step * 0.51, 0.057),
                        [y + offset, y + offset + 0.105],
                        [0.75, 0.65, 0.53, 1.0],
                    );
                }
            }
        }
    }

    fn log(&mut self, at: Vec2, height: f32, radius: f32, variation: f32) {
        if (at - self.origin).abs().max_element() > FARTHEST {
            return;
        }
        let ground = self.height(at);
        let local = at - self.origin;
        let mesh = self.batch(at, WOOD);
        let sides = 9;
        let ring = |i: usize| {
            let angle = std::f32::consts::TAU * (i % sides) as f32 / sides as f32;
            let grain = 1.0 + (angle * 4.0 + variation * 9.0).sin() * 0.065;
            local + Vec2::from_angle(angle + variation) * radius * grain
        };
        let top = ground + height;
        let tip = local + Vec2::from_angle(variation * std::f32::consts::TAU) * radius * 0.25;
        for i in 0..sides {
            let (a, b) = (ring(i), ring(i + 1));
            let (u, v) = (i as f32 / sides as f32, (i + 1) as f32 / sides as f32);
            let tint = 0.85 + ((i as f32 * 4.74 + variation * 10.1).sin() + 1.0) * 0.09;
            mesh.side(
                a,
                b,
                [ground - 0.5; 2],
                [top; 2],
                [u, v],
                [tint, tint * 0.95, tint * 0.88, 1.0],
            );
            mesh.face(
                [vertex(b, top), vertex(a, top), vertex(tip, top + 0.42 + variation * 0.26)],
                [[v, 0.0], [u, 0.0], [(u + v) * 0.5, 0.3]],
                CAP,
            );
        }
    }
}

#[derive(Resource)]
pub struct WallViews {
    layout: Layout,
    pub joined_towers: BTreeSet<usize>,
    revision: Option<u64>,
    materials: [Handle<BuildingMaterial>; 7],
    /// The autumn colour the ivy was last given.
    autumn: f32,
    entities: Vec<Entity>,
    gates: Vec<Entity>,
    library: Option<AssetId<Gltf>>,
}

impl WallViews {
    /// The material of the walls of this tier: 0 timber, 1 to 3 stone.
    pub(crate) fn masonry(&self, tier: usize) -> Handle<BuildingMaterial> {
        self.materials[tier].clone()
    }

    pub fn spawn(
        layout: Layout,
        geometry: WallGeometry,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<BuildingMaterial>,
        origin: Vec2,
        motion: &SceneMotion,
    ) -> Self {
        let mut add = |base| materials.add(building_surfaces::material(base, origin, motion));
        let mut masonry = |rgb: u32| {
            add(StandardMaterial {
                base_color: Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8),
                perceptual_roughness: 0.91,
                ..default()
            })
        };
        let [wood, timber, stone, battlement, iron] =
            [0x67513b, 0x9a8b72, 0x88816e, 0xb5ab96, 0x393638].map(&mut masonry);
        let leaves = add(StandardMaterial {
            base_color: fittings::leaf_colour(0.0),
            perceptual_roughness: 0.95,
            double_sided: true,
            cull_mode: None,
            ..default()
        });
        let embers = add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.45, 0.12),
            emissive: LinearRgba::new(2.4, 0.7, 0.1, 1.0),
            ..default()
        });
        let materials = [wood, timber, stone, battlement, iron, leaves, embers];
        let mut views = Self {
            layout,
            joined_towers: BTreeSet::new(),
            revision: None,
            materials,
            autumn: 0.0,
            entities: Vec::new(),
            gates: Vec::new(),
            library: None,
        };
        views.replace(geometry, commands, meshes);
        views
    }

    fn replace(
        &mut self,
        geometry: WallGeometry,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
    ) {
        self.joined_towers = geometry.joined_towers;
        for entity in self.gates.drain(..) {
            commands.entity(entity).despawn();
        }
        for (leaf, style, mesh) in geometry.leaves {
            let at = Transform::from_xyz(leaf.at.x, 0.0, leaf.at.y);
            self.gates.push(
                commands
                    .spawn((
                        leaf,
                        at,
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(self.materials[style].clone()),
                    ))
                    .id(),
            );
        }
        let shared = self.entities.len().min(geometry.meshes.len());
        for entity in self.entities.drain(shared..) {
            commands.entity(entity).despawn();
        }
        for (index, (style, mesh)) in geometry.meshes.into_iter().enumerate() {
            let bundle = (
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(self.materials[style].clone()),
            );
            if index < shared {
                commands.entity(self.entities[index]).insert(bundle);
            } else {
                let entity = commands.spawn((bundle, Transform::IDENTITY)).id();
                self.entities.push(entity);
            }
        }
    }
}

pub(crate) fn register_physics(app: &mut App) {
    app.add_systems(Update, shake_gates.after(update));
}

pub fn update(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    views: Option<ResMut<WallViews>>,
    scene: Res<WorldScene>,
    library: Option<Res<ModelLibrary>>,
    libraries: Res<Assets<Gltf>>,
    (gltf_materials, motion): (Res<Assets<GltfMaterial>>, Res<SceneMotion>),
    mut materials: ResMut<Assets<BuildingMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(mut views) = views else {
        return;
    };
    if let Some(library) = library
        && views.library != Some(library.0.id())
        && let Some(file) = libraries.get(&library.0)
    {
        // (the browser's next one is the stone of its stairs: the embers keep their own)
        for (style, target) in views.materials.iter().enumerate().take(fittings::EMBERS) {
            if let Some(source) = file
                .named_materials
                .get(format!("wall-material-{style}").as_str())
                .and_then(|material| gltf_materials.get(material))
                && let Some(mut current) = materials.get_mut(target)
            {
                let opaque_render_method = current.base.opaque_render_method;
                current.base = bevy::pbr::gltf::standard_material_from_gltf_material(source);
                current.base.opaque_render_method = opaque_render_method;
            }
        }
        views.library = Some(library.0.id());
    }
    let autumn = motion.autumn_leaves();
    if (views.autumn - autumn).abs() > 0.02
        && let Some(mut leaves) = materials.get_mut(&views.materials[LEAVES])
    {
        leaves.base.base_color = fittings::leaf_colour(autumn);
        views.autumn = autumn;
    }
    let Some(session) = session else {
        return;
    };
    if views.revision == Some(session.revision()) {
        return;
    }
    views.revision = Some(session.revision());
    let layout = Layout::from_world(session.world());
    if layout == views.layout {
        return;
    }
    let geometry = layout.geometry(session.world(), scene.ground().origin());
    views.replace(geometry, &mut commands, &mut meshes);
    views.layout = layout;
}

fn shake_gates(
    session: Option<NonSend<Session>>,
    scene: Res<crate::scene::WorldScene>,
    time: Res<crate::simclock::SimClock>,
    mut gates: Query<(&GateLeaf, &mut Transform)>,
) {
    let Some(session) = session else {
        return;
    };
    if gates.is_empty() {
        return;
    }
    let world = session.world();
    let units = world.battle_units_flat();
    let origin = scene.ground().origin();
    let rams: Vec<_> = units
        .chunks_exact(14)
        .filter(|unit| unit[1] == 5.0 && unit[6] != 0.0 && unit[7] > 0.0)
        .collect();
    for (gate, mut transform) in &mut gates {
        let strike = rams
            .iter()
            .filter(|unit| (Vec2::new(unit[2], unit[3]) - origin).distance_squared(gate.at) < 30.0)
            .map(|unit| unit[7])
            .fold(0.0, f32::max);
        let offset = gate.push * (strike * 0.19 * (time.elapsed_secs() * 48.0).sin());
        let target = Vec3::new(gate.at.x + offset.x, 0.0, gate.at.y + offset.y);
        if transform.translation != target {
            transform.translation = target;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn soldiers_on_a_wall_stand_on_its_walk_its_towers_and_its_gate() {
        let piece = |i: usize, x: f32, kind: u8| WallPiece { b: i, x, y: 0.0, kind, rot: 0, tier: 2, options: 0 };
        let pieces: Vec<_> = [WALL, WALL, WALL, GATE, WALL, WALL, WALL]
            .into_iter()
            .enumerate()
            .map(|(i, kind)| piece(i, i as f32 * 6.0, kind))
            .collect();
        let tops = WallTops::among(&pieces, |_| 1.0);
        let (_, adjacent) = link_wall_pieces(&pieces);
        let towers = curtain_towers(&pieces, &adjacent);
        assert!(towers[0] && towers[6] && !towers[1], "{towers:?}");
        let half = WIDTH[2] * 0.5;
        for (i, piece) in pieces.iter().enumerate() {
            let mut stood: Vec<Vec3> = Vec::new();
            // the rules put them round the middle of the piece, 1.2 and 1.8 from it
            for (k, far) in [(0.5_f32, 1.2), (3.1, 1.2), (1.6, 1.8)] {
                let stand = tops.stand_on(|_| 1.0, point(*piece) + Vec2::from_angle(k) * far).unwrap();
                let up = stand.y - 1.0;
                if piece.kind == GATE {
                    // (the beam over the doorway ends 0.08 below the tops of its pillars)
                    let beam = HEIGHT[2] + 1.5 + 0.5 - 0.08;
                    assert!((up - beam).abs() < 1e-3 && stand.z.abs() < half, "{i}: {stand}");
                } else if towers[i] {
                    assert!((HEIGHT[2] + 1.1..HEIGHT[2] + 1.3).contains(&up), "{i}: {stand}");
                    assert!(stand.xz().distance(point(*piece)) < half + 0.3, "{i}: {stand}");
                } else {
                    assert!((up - HEIGHT[2]).abs() < 1e-3, "{i}: {stand}");
                    assert!(stand.z.abs() <= half - PARAPET_WIDTH - 0.25, "{i}: {stand}");
                }
                assert!(stood.iter().all(|other| other.distance(stand) > 0.45), "{i}: {stood:?} {stand}");
                stood.push(stand);
            }
        }
        // who stands on the walk already stays there, and nobody is lifted onto a wall far away
        assert_eq!(tops.stand_on(|_| 1.0, Vec2::new(7.4, 0.3)).unwrap().xz(), Vec2::new(7.4, 0.3));
        assert_eq!(tops.stand_on(|_| 1.0, Vec2::new(9.0, 9.0)), None);
    }

    #[test]
    fn only_a_tower_joined_to_a_wall_run_uses_the_masonry_base() {
        let tower = WallPiece {
            b: 7,
            x: 0.0,
            y: 0.0,
            kind: TOWER,
            rot: 0,
            tier: 2,
            options: 0,
        };
        let layout = Layout {
            pieces: vec![
                tower,
                WallPiece {
                    b: 12,
                    x: 6.0,
                    kind: WALL,
                    ..tower
                },
                WallPiece {
                    b: 23,
                    x: 30.0,
                    ..tower
                },
            ],
            closed: vec![],
            terrain: 0,
        };
        let world = World::new(1337, 0, 0);
        assert_eq!(
            layout.geometry(&world, Vec2::ZERO).joined_towers,
            BTreeSet::from([7])
        );
    }

    #[test]
    fn every_ring_of_the_royal_city_faces_outwards() {
        let city = World::new_royal_city(24_718_116_680_949);
        let hall = Vec2::new(city.origin_x() as f32, city.origin_y() as f32);
        let layout = Layout::from_world(&city);
        let (edges, _) = link_wall_pieces(&layout.pieces);
        let boundary = boundary(&layout.pieces, &edges);
        let draw = WallDraw {
            world: &city,
            origin: hall,
            boundary: &boundary,
            batches: &mut BTreeMap::new(),
            leaves: &mut Vec::new(),
        };
        let mut wrong = Vec::new();
        for (a, b) in &boundary {
            let normal = (*b - *a).normalize().perp();
            let middle = (*a + *b) * 0.5;
            let home = (hall - middle).normalize().dot(normal);
            // (a stretch that runs towards the middle has no side that faces it)
            if home.abs() > 0.5 && draw.inside(middle, normal) * home < 0.0 {
                wrong.push((middle - hall).length());
            }
        }
        assert!(boundary.len() > 300, "{}", boundary.len());
        assert!(wrong.is_empty(), "{} of {}: {wrong:.0?}", wrong.len(), boundary.len());
    }

    #[test]
    fn raised_portcullis_and_guardhouse_leave_the_passage_open() {
        let world = World::new(1337, 0, 0);
        let at = Vec2::new(15.0, 5.0);
        let mut batches = BTreeMap::new();
        let mut leaves = Vec::new();
        let mut draw = WallDraw {
            world: &world,
            origin: at,
            boundary: &[],
            batches: &mut batches,
            leaves: &mut leaves,
        };
        let ground = draw.height(at);
        draw.gate(at, Vec2::X, 2, 8, false);
        assert!(
            batches
                .values()
                .flat_map(|mesh| &mesh.positions)
                .all(|p| { p[0].abs() >= 1.6 || p[1] > ground + 3.0 }),
            "no pillar, hut or lowered bar inside the gateway"
        );

        assert!(leaves.is_empty());
        let mut draw = WallDraw {
            world: &world,
            origin: at,
            boundary: &[],
            batches: &mut batches,
            leaves: &mut leaves,
        };
        draw.gate(at, Vec2::X, 2, 8, true);
        let (_, _, leaf) = leaves
            .iter()
            .find(|(_, style, _)| *style == WOOD)
            .expect("closed gate has timber leaves");
        assert!(
            leaf.positions.iter().any(|point| {
                point[0].abs() < 0.1 && point[2].abs() < 0.25 && point[1] < ground
            })
        );
    }

    #[test]
    fn boxed_masonry_has_outward_normals_and_repeatable_uvs() {
        let mut builder = Builder::default();
        builder.block(Vec2::ZERO, Vec2::X, Vec2::splat(1.0), [0.0, 2.0], WHITE);
        assert_eq!(builder.normals[0], [0.0, 0.0, -1.0]);
        assert_eq!(builder.normals[16], [0.0, 1.0, 0.0]);
        let mesh = builder.mesh();
        assert!(
            matches!(mesh.attribute(Mesh::ATTRIBUTE_UV_0), Some(VertexAttributeValues::Float32x2(points)) if points.len() == 24)
        );
        assert!(mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_some());
    }

    #[test]
    fn straight_walls_keep_towers_evenly_spaced_between_end_posts() {
        let pieces: Vec<_> = (0..11)
            .map(|i| WallPiece {
                b: i,
                x: i as f32 * 6.0,
                y: 0.0,
                kind: WALL,
                rot: 0,
                tier: 3,
                options: 0,
            })
            .collect();
        let (_, adjacency) = link_wall_pieces(&pieces);
        let towers: Vec<_> = curtain_towers(&pieces, &adjacency)
            .into_iter()
            .enumerate()
            .filter_map(|(i, tower)| tower.then_some(i))
            .collect();
        assert_eq!(towers, [0, 5, 10]);
    }
}

/// The wall walks and the steps leading to them use the same height and width as the wall meshes.
/// A camera on the ground only steps onto the low end of a flight.
/// Half the width of the stone wall drawn at `at`: thick walls reach past the core's line.
pub(crate) fn half_width_at(pieces: &[WallPiece], at: Vec2) -> f32 {
    pieces
        .iter()
        .filter(|&&piece| piece.kind == WALL && point(piece).distance_squared(at) < 16.0)
        .map(|&piece| {
            let rampart = piece.options & RAMPART != 0;
            WIDTH[tier(piece)] * if rampart { 0.8 } else { 0.5 }
        })
        .fold(0.0, f32::max)
}

/// The tops of a village's walls and the stairs that lead up to them, for who walks there.
#[derive(Default)]
pub(crate) struct Walkways {
    walls: Vec<game_core::WallSegment>,
    pieces: Vec<WallPiece>,
    /// How each piece runs, and on which side of that its stairs stand: 1 along the normal, -1 against it.
    stairs: Vec<(Vec2, f32)>,
}

impl Walkways {
    pub(crate) fn new(world: &World, walls: Vec<game_core::WallSegment>, pieces: Vec<WallPiece>) -> Self {
        let (edges, adjacent) = link_wall_pieces(&pieces);
        let boundary = boundary(&pieces, &edges);
        let hall = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
        let stair = |(i, &piece): (usize, &WallPiece)| {
            let at = point(piece);
            let axis = adjacent[i].first().map_or_else(
                || Vec2::from_angle(-f32::from(piece.rot) * std::f32::consts::FRAC_PI_4),
                |&other| (point(pieces[other]) - at).normalize_or_zero(),
            );
            let side = if piece.options & STAIR != 0 { inner_side(&boundary, hall, at + axis * 1.2, axis.perp()) } else { 1.0 };
            (axis, side)
        };
        let stairs = pieces.iter().enumerate().map(stair).collect();
        Self { walls, pieces, stairs }
    }

    /// The height of the wall walk or the stair at `point`, for somebody who stood at the height `previous`.
    pub(crate) fn height(&self, world: &World, point: Vec2, previous: f32) -> Option<f32> {
        walk_height(world, self, point, previous)
    }
}

fn walk_height(world: &World, ways: &Walkways, point: Vec2, previous: f32) -> Option<f32> {
    let terrain = |p: Vec2| world.height_at(p.x, p.y);
    let Walkways { walls, pieces, stairs } = ways;
    let run_near = |p: Vec2, reach: f32| {
        walls.iter().any(|wall| {
            let a = Vec2::new(wall.ax, wall.ay);
            let b = Vec2::new(wall.bx, wall.by);
            distance_to_segment(p, a, b) <= reach
        })
    };
    let mut surface: Option<f32> = None;
    for (i, &piece) in pieces.iter().enumerate() {
        let at = self::point(piece);
        if piece.kind != WALL || at.distance_squared(point) > 11.0_f32.powi(2) {
            continue;
        }
        let level = tier(piece);
        let top = terrain(at) + HEIGHT[level];
        let half = WIDTH[level]
            * if piece.options & RAMPART != 0 {
                0.8
            } else {
                0.5
            };
        let (axis, side) = stairs[i];
        let offset = point - at;
        let along = offset.dot(axis);
        let across = offset.dot(axis.perp()) * side;
        let mut height = if previous >= top - 0.42 && run_near(point, half - 0.16) {
            Some(top)
        } else {
            None
        };
        // (the stairs stand on the inner side only)
        let beside = across - half;
        // At the head of the stairs a landing leads on to the wall walk.
        if piece.options & STAIR != 0
            && (-0.2..0.32).contains(&beside)
            && (0.39..=1.40).contains(&along)
            && previous >= top - 0.42
        {
            height = Some(top);
        }
        if piece.options & STAIR != 0 && (0.32..=1.28).contains(&beside) {
            let steps = (HEIGHT[level] / 0.34).ceil();
            if (0.39..=1.40 + steps * 0.34).contains(&along) {
                let step = ((along - 1.4) / 0.34).floor().max(0.0);
                let tread = (top - step * HEIGHT[level] / steps).max(terrain(point) + 0.1);
                height = Some(tread);
            }
        }
        if let Some(y) = height.filter(|y| *y <= previous + 0.48) {
            surface = Some(surface.map_or(y, |old| old.max(y)));
        }
    }
    surface
}
