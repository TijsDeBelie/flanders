//! The see-through shape of what a stroke of the pen will lay (the browser's render/pen.ts): the
//! run of palisade or fence that will stand, the cut of a moat or river, the houses, farms and
//! gardens of a row. Green where a piece can be laid and red where it cannot. It is one mesh,
//! made anew only when the pieces change.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

const OK: Vec3 = Vec3::new(0.33, 0.88, 0.48);
const BAD: Vec3 = Vec3::new(0.93, 0.27, 0.2);
const WATER: Vec3 = Vec3::new(0.3, 0.68, 0.95);
const BODY: f32 = 0.42;
const EDGE: f32 = 0.95;
/// Pieces farther apart than this are not joined.
const JOIN: f32 = 6.5;
/// How far apart the stations of a run lie, so it hugs the ground like what is built.
const STEP: f32 = 1.0;
/// The bank of a cut beyond its floor (the core's `CHANNEL_BANK`).
const BANK: f32 = 1.6;

/// How the pieces of a kind are drawn.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Look {
    /// A wall of this height and thickness; `stakes` gives it the points of a palisade.
    Wall { height: f32, thick: f32, stakes: bool },
    Fence,
    /// A cut with a floor of this half width.
    Ditch { floor: f32 },
    /// A building of this size with its middle at `offset`; `roof` is how much of its height
    /// the roof takes.
    House { size: Vec3, offset: Vec2, roof: f32 },
}

impl Look {
    /// The look of a kind laid with the pen; None for those that are marked with rings alone.
    /// The houses, farms and gardens are as large as their first models.
    pub(crate) fn of(kind: u8, turn: u8) -> Option<Self> {
        Some(match kind {
            0 => Self::House {
                size: Vec3::new(5.6, 4.0, 4.6),
                offset: Vec2::ZERO,
                roof: 1.8,
            },
            1 => Self::House {
                size: Vec3::new(10.5, 0.8, 12.2),
                offset: Vec2::new(0.0, -0.5),
                roof: 0.0,
            },
            30 => Self::House {
                size: Vec3::new(8.9, 0.8, 9.0),
                offset: Vec2::ZERO,
                roof: 0.0,
            },
            2 => Self::wall(0),
            21 => Self::Fence,
            24 => Self::Ditch { floor: 3.0 * (1.0 + 0.13 * f32::from(turn & 7)) },
            32 => Self::Ditch { floor: 2.0 },
            _ => return None,
        })
    }

    pub(crate) fn wall(tier: u8) -> Self {
        let level = usize::from(tier.min(3));
        Self::Wall {
            height: [2.4, 3.0, 3.8, 4.4][level],
            thick: [0.8, 1.2, 2.2, 2.6][level],
            stakes: level == 0,
        }
    }
}

/// One piece of a stroke: where it stands (scene), its turn in eighths, whether it can be laid.
#[derive(Clone, Copy)]
pub(crate) struct Piece {
    pub(crate) at: Vec2,
    pub(crate) turn: u8,
    pub(crate) ok: bool,
}

/// A place along a run: the way across it (longer in a bend, so the two sides stay level) and
/// whether what follows can be laid.
#[derive(Clone, Copy)]
struct Station {
    at: Vec2,
    side: Vec2,
    ok: bool,
}

type Height<'a> = &'a dyn Fn(Vec2) -> f32;

#[derive(Default)]
pub(crate) struct Shape {
    positions: Vec<[f32; 3]>,
    colours: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

fn paint(tint: Vec3, shade: f32, alpha: f32) -> [f32; 4] {
    (tint * shade).extend(alpha).to_array()
}

fn tint(ok: bool) -> Vec3 {
    if ok { OK } else { BAD }
}

impl Shape {
    fn face(&mut self, corners: &[Vec3], colour: [f32; 4]) {
        let first = self.positions.len() as u32;
        for corner in corners {
            self.positions.push(corner.to_array());
            self.colours.push(colour);
        }
        for next in 1..corners.len() as u32 - 1 {
            self.indices.extend([first, first + next, first + next + 1]);
        }
    }

    /// A slender bar from a to b: an edge that stays visible from every side.
    fn edge(&mut self, a: Vec3, b: Vec3, thick: f32, colour: [f32; 4]) {
        let along = (b - a).normalize_or(Vec3::X);
        let across = along.any_orthonormal_vector() * thick * 0.5;
        let up = along.cross(across);
        for way in [across + up, across - up] {
            self.face(&[a - way, b - way, b + way, a + way], colour);
        }
    }

    /// A solid with this foot and top, corner by corner the same way round.
    fn prism(&mut self, foot: [Vec3; 4], top: [Vec3; 4], tint: Vec3) {
        self.face(&top, paint(tint, 1.12, BODY));
        for i in 0..4 {
            let next = (i + 1) % 4;
            let shade = if i % 2 == 0 { 0.86 } else { 0.7 };
            self.face(&[foot[i], foot[next], top[next], top[i]], paint(tint, shade, BODY));
        }
    }

    /// The runs of pieces, cut into stations.
    fn runs(pieces: &[Piece], closed: bool) -> Vec<Vec<Station>> {
        let mut chain: Vec<Piece> = pieces.to_vec();
        if let (true, Some(&first)) = (closed && pieces.len() > 2, pieces.first()) {
            chain.push(first);
        }
        let mut runs = Vec::new();
        for part in chain.chunk_by(|a, b| a.at.distance(b.at) <= JOIN) {
            // one piece alone is a short stub along its turn
            let stub;
            let part = if let [piece] = part {
                let along = Vec2::from_angle(-f32::from(piece.turn & 7) * std::f32::consts::FRAC_PI_4);
                stub = [-1.2, 1.2].map(|by| Piece { at: piece.at + along * by, ..*piece });
                &stub[..]
            } else {
                part
            };
            let last = part.len() - 1;
            let loops = last > 1 && part[0].at.distance(part[last].at) < 0.01;
            let way = |i: usize| (part[i + 1].at - part[i].at).normalize_or(Vec2::X);
            let side = |i: usize| {
                let before = if i > 0 {
                    way(i - 1)
                } else if loops {
                    way(last - 1)
                } else {
                    way(0)
                };
                let after = if i < last {
                    way(i)
                } else if loops {
                    way(0)
                } else {
                    way(last - 1)
                };
                let middle = (before + after).normalize_or(after);
                middle.perp() / middle.dot(after).max(0.6)
            };
            let mut run = Vec::new();
            for i in 0..last {
                let (a, b) = (part[i], part[i + 1]);
                let ok = a.ok && b.ok;
                let steps = (a.at.distance(b.at) / STEP).ceil().max(1.0) as usize;
                run.push(Station { at: a.at, side: side(i), ok });
                run.extend((1..steps).map(|step| Station {
                    at: a.at.lerp(b.at, step as f32 / steps as f32),
                    side: way(i).perp(),
                    ok,
                }));
            }
            run.push(Station { at: part[last].at, side: side(last), ok: part[last].ok });
            runs.push(run);
        }
        runs
    }

    fn wall(&mut self, run: &[Station], (height, thick, stakes): (f32, f32, bool), ground: Height) {
        let half = thick * 0.5;
        let corner = |at: Vec2, side: Vec2, way: f32, up: f32| {
            let out = at + side * half * way;
            Vec3::new(out.x, ground(at) + up, out.y)
        };
        let last = run.len().saturating_sub(2);
        for (index, pair) in run.windows(2).enumerate() {
            let [a, b] = [pair[0], pair[1]];
            let tint = tint(a.ok);
            let shoulder = if stakes { height - 0.45 } else { height };
            for way in [-1.0, 1.0] {
                let shade = if way > 0.0 { 0.86 } else { 0.72 };
                self.face(
                    &[
                        corner(a.at, a.side, way, -0.25),
                        corner(b.at, b.side, way, -0.25),
                        corner(b.at, b.side, way, shoulder),
                        corner(a.at, a.side, way, shoulder),
                    ],
                    paint(tint, shade, BODY),
                );
            }
            // the ends of the run
            for (station, end) in [(a, index == 0), (b, index == last)] {
                if end {
                    let at = |way, up| corner(station.at, station.side, way, up);
                    self.face(
                        &[at(-1.0, -0.25), at(1.0, -0.25), at(1.0, shoulder), at(-1.0, shoulder)],
                        paint(tint, 0.78, BODY),
                    );
                }
            }
            let teeth = if stakes { 2 } else { 1 };
            for tooth in 0..teeth {
                let along = |t: f32| {
                    let t = (tooth as f32 + t) / teeth as f32;
                    (a.at.lerp(b.at, t), a.side.lerp(b.side, t))
                };
                let top = if stakes {
                    vec![(along(0.0), shoulder), (along(0.5), height), (along(1.0), shoulder)]
                } else {
                    vec![(along(0.0), height), (along(1.0), height)]
                };
                if stakes {
                    for way in [-1.0, 1.0] {
                        let tip: Vec<Vec3> =
                            top.iter().map(|&((at, side), up)| corner(at, side, way, up)).collect();
                        self.face(&tip, paint(tint, if way > 0.0 { 0.86 } else { 0.72 }, BODY));
                    }
                }
                for (i, ends) in top.windows(2).enumerate() {
                    let [((p, s), up), ((q, t), next)] = [ends[0], ends[1]];
                    self.face(
                        &[
                            corner(p, s, -1.0, up),
                            corner(q, t, -1.0, next),
                            corner(q, t, 1.0, next),
                            corner(p, s, 1.0, up),
                        ],
                        paint(tint, if i == 0 { 1.15 } else { 0.95 }, BODY),
                    );
                    for way in [-1.0, 1.0] {
                        self.edge(
                            corner(p, s, way, up),
                            corner(q, t, way, next),
                            0.07,
                            paint(tint, 1.1, EDGE),
                        );
                    }
                }
            }
        }
    }

    fn fence(&mut self, run: &[Station], ground: Height) {
        for pair in run.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            for up in [0.55, 1.05] {
                let end = |at: Vec2| Vec3::new(at.x, ground(at) + up, at.y);
                self.edge(end(a.at), end(b.at), 0.16, paint(tint(a.ok), 1.0, 0.8));
            }
        }
    }

    /// The cut of a moat or river: its water between the two banks, laid on the ground.
    fn ditch(&mut self, run: &[Station], floor: f32, ground: Height) {
        let bank = floor + BANK;
        let corner = |station: Station, out: f32, up: f32| {
            let at = station.at + station.side * out;
            Vec3::new(at.x, ground(at) + up, at.y)
        };
        for pair in run.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let tint = tint(a.ok);
            let water = if a.ok { WATER } else { BAD };
            for (from, to, colour) in [
                (-bank, -floor, paint(tint, 0.9, 0.5)),
                (-floor, 0.0, paint(water, 1.0, 0.5)),
                (0.0, floor, paint(water, 1.0, 0.5)),
                (floor, bank, paint(tint, 0.9, 0.5)),
            ] {
                self.face(
                    &[
                        corner(a, from, 0.14),
                        corner(b, from, 0.14),
                        corner(b, to, 0.14),
                        corner(a, to, 0.14),
                    ],
                    colour,
                );
            }
            for out in [-bank, bank] {
                self.edge(corner(a, out, 0.2), corner(b, out, 0.2), 0.12, paint(tint, 1.1, EDGE));
            }
        }
    }

    fn house(&mut self, piece: Piece, (size, offset, roof): (Vec3, Vec2, f32), ground: Height) {
        let turn = Vec2::from_angle(-f32::from(piece.turn & 7) * std::f32::consts::FRAC_PI_4);
        let middle = piece.at + turn.rotate(offset);
        let level = ground(middle);
        let point = |x: f32, up: f32, z: f32| {
            let at = middle + turn.rotate(Vec2::new(x * size.x, z * size.z) * 0.5);
            Vec3::new(at.x, level + up, at.y)
        };
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let eaves = size.y - roof;
        let foot = corners.map(|(x, z)| point(x, -0.3, z));
        let top = corners.map(|(x, z)| point(x, eaves, z));
        let tint = tint(piece.ok);
        let line = paint(tint, 1.1, EDGE);
        self.prism(foot, top, tint);
        for i in 0..4 {
            self.edge(top[i], top[(i + 1) % 4], 0.1, line);
            self.edge(foot[i].with_y(level + 0.1), top[i], 0.1, line);
            self.edge(
                foot[i].with_y(level + 0.1),
                foot[(i + 1) % 4].with_y(level + 0.1),
                0.1,
                line,
            );
        }
        if roof > 0.0 {
            let ridge = [-1.0, 1.0].map(|x| point(x, size.y, 0.0));
            self.face(&[top[0], top[1], ridge[1], ridge[0]], paint(tint, 1.15, BODY));
            self.face(&[top[2], top[3], ridge[0], ridge[1]], paint(tint, 0.9, BODY));
            self.face(&[top[1], top[2], ridge[1]], paint(tint, 0.75, BODY));
            self.face(&[top[3], top[0], ridge[0]], paint(tint, 0.75, BODY));
            self.edge(ridge[0], ridge[1], 0.12, line);
            for (corner, end) in [(0, 0), (3, 0), (1, 1), (2, 1)] {
                self.edge(top[corner], ridge[end], 0.1, line);
            }
        }
    }

    /// A small post where a piece stands.
    fn post(&mut self, piece: Piece, half: f32, height: f32, ground: Height) {
        let level = ground(piece.at);
        let ring = |up: f32| {
            [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                .map(|(x, z)| Vec3::new(piece.at.x + x * half, level + up, piece.at.y + z * half))
        };
        self.prism(ring(-0.1), ring(height), tint(piece.ok));
    }

    /// Adds a whole stroke.
    pub(crate) fn stroke(&mut self, pieces: &[Piece], look: Look, closed: bool, ground: Height) {
        match look {
            Look::House { size, offset, roof } => {
                for &piece in pieces {
                    self.house(piece, (size, offset, roof), ground);
                }
            }
            Look::Ditch { floor } => {
                for run in Self::runs(pieces, closed) {
                    self.ditch(&run, floor, ground);
                }
            }
            Look::Wall { height, thick, stakes } => {
                for run in Self::runs(pieces, closed) {
                    self.wall(&run, (height, thick, stakes), ground);
                }
                for &piece in pieces {
                    self.post(piece, thick * 0.5 + 0.08, height + 0.12, ground);
                }
            }
            Look::Fence => {
                for run in Self::runs(pieces, closed) {
                    self.fence(&run, ground);
                }
                for &piece in pieces {
                    self.post(piece, 0.13, 1.3, ground);
                }
            }
        }
    }

    /// A stretch of wall between two points, as it closes up to a new gate or tower.
    pub(crate) fn span(&mut self, ends: [Vec2; 2], tier: u8, ok: bool, ground: Height) {
        let Look::Wall { height, thick, stakes } = Look::wall(tier) else {
            return;
        };
        let pieces = ends.map(|at| Piece { at, turn: 0, ok });
        for run in Self::runs(&pieces, false) {
            self.wall(&run, (height, thick, stakes), ground);
        }
    }

    /// The block of masonry under a tower in a wall, lying along `axis`.
    pub(crate) fn block(&mut self, at: Vec2, axis: Vec2, half: f32, height: f32, ok: bool, level: f32) {
        let (u, v) = (axis * half, axis.perp() * half);
        let ring = |up: f32| {
            [-u - v, u - v, u + v, v - u].map(|by| {
                let at = at + by;
                Vec3::new(at.x, level + up, at.y)
            })
        };
        let (foot, top) = (ring(-0.3), ring(height));
        self.prism(foot, top, tint(ok));
        for i in 0..4 {
            self.edge(foot[i], top[i], 0.09, paint(tint(ok), 1.1, EDGE));
            self.edge(top[i], top[(i + 1) % 4], 0.09, paint(tint(ok), 1.1, EDGE));
        }
    }

    pub(crate) fn mesh(self) -> Option<Mesh> {
        if self.indices.is_empty() {
            return None;
        }
        let normals = vec![[0.0, 1.0, 0.0]; self.positions.len()];
        Some(
            Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colours)
            .with_inserted_indices(Indices::U32(self.indices)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(places: &[[f32; 2]]) -> Vec<Piece> {
        places
            .iter()
            .map(|&at| Piece { at: at.into(), turn: 0, ok: true })
            .collect()
    }

    #[test]
    fn a_run_is_joined_and_breaks_at_a_gap() {
        let pieces = row(&[[0.0, 0.0], [6.0, 0.0], [12.0, 0.0], [30.0, 0.0]]);
        let runs = Shape::runs(&pieces, false);
        assert_eq!(runs.len(), 2, "the last piece stands alone");
        assert!(runs[0].windows(2).all(|pair| pair[0].at.distance(pair[1].at) <= STEP + 1e-4));
        assert_eq!(runs[0].last().map(|end| end.at), Some(Vec2::new(12.0, 0.0)));
        assert_eq!(runs[1].len(), 4, "a stub of one piece");
    }

    #[test]
    fn a_closed_figure_meets_itself_without_a_seam() {
        let pieces = row(&[[0.0, 0.0], [6.0, 0.0], [6.0, 6.0], [0.0, 6.0]]);
        let runs = Shape::runs(&pieces, true);
        let [run] = &runs[..] else { panic!("one run") };
        let (first, last) = (run[0], run[run.len() - 1]);
        assert!(first.at.distance(last.at) < 1e-4 && first.side.distance(last.side) < 1e-4);
        // in a square bend the wall reaches out to its corner
        assert!((first.side.length() - 2.0_f32.sqrt()).abs() < 0.01, "{}", first.side);
    }

    #[test]
    fn a_long_stroke_stays_light() {
        let places: Vec<[f32; 2]> = (0..400).map(|i| [i as f32 * 4.0, 0.0]).collect();
        for kind in [0, 1, 2, 21, 24, 30, 32] {
            let mut shape = Shape::default();
            shape.stroke(&row(&places), Look::of(kind, 7).unwrap(), false, &|_| 0.0);
            assert!(shape.indices.len() / 3 < 120_000, "{kind}: {}", shape.indices.len() / 3);
            assert!(shape.positions.iter().flatten().all(|v| v.is_finite()));
            assert!(shape.mesh().is_some());
        }
        assert_eq!(Look::of(33, 0), None);
    }
}
