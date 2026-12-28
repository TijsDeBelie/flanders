//! Where one can walk on the ships of the sea. It is worked out from the ships as they are drawn, so that nobody goes through a
//! mast, a barrel or a parapet, and every ladder that is there can be climbed. All in a ship's own axes: x to the bow, y up from
//! the waterline.

use bevy::prelude::*;

use super::hulls::{self, Kind};

/// The size of the squares on which the floors are kept.
const CELL: f32 = 0.125;
/// How high a step is at most, how much room a head needs, and half the width of who walks there.
const STEP: f32 = 0.47;
/// What is lower than this beside somebody is not in the way: the next treads of a steep stair.
const KNEE: f32 = 0.68;
const TALL: f32 = 1.75;
const BODY: f32 = 0.25;
/// Between these heights somebody can be on a ship.
const LOW: f32 = 0.6;
const HIGH: f32 = 11.5;

/// The floors of one kind of ship: the heights on which one can stand on each square, from low to high.
pub(crate) struct Deck {
    corner: Vec2,
    wide: usize,
    /// Where the heights of each square begin.
    first: Vec<u32>,
    floors: Vec<f32>,
}

impl Deck {
    pub(super) fn of(kind: Kind) -> Self {
        let (points, corners) = hulls::bare(kind);
        let half = Vec2::new(hulls::half_long(kind) + 4.0, hulls::half_beam(kind) + 1.5);
        let size = (half * 2.0 / CELL).ceil().as_uvec2();
        let (wide, deep) = (size.x as usize, size.y as usize);
        let square = |x: f32, z: f32| {
            let at = (Vec2::new(x, z) + half) / CELL;
            (at.min_element() >= 0.0 && at.x < wide as f32 && at.y < deep as f32).then(|| at.y as usize * wide + at.x as usize)
        };
        // what is on each square, and whether it is flat enough to stand on
        let mut columns: Vec<Vec<(f32, bool)>> = vec![Vec::new(); wide * deep];
        for face in corners.chunks_exact(3) {
            let [mut a, mut b, mut c] = [face[0], face[1], face[2]].map(|k| points[k as usize]);
            if a.y.max(b.y).max(c.y) < LOW || a.y.min(b.y).min(c.y) > HIGH {
                continue;
            }
            let flat = (b - a).cross(c - a).normalize_or_zero().y.abs() > 0.75;
            // (from the corner across its shortest side: a long thin one takes few steps that way)
            for _ in 0..2 {
                if b.distance(c) > a.distance(b).min(a.distance(c)) {
                    (a, b, c) = (b, c, a);
                }
            }
            let steps = |far: f32| (far / (CELL * 0.6)).ceil().max(1.0) as usize;
            let along = steps(a.distance(b).max(a.distance(c)));
            for i in 0..=along {
                let t = i as f32 / along as f32;
                let (from, to) = (a.lerp(b, t), a.lerp(c, t));
                let across = steps(from.distance(to));
                for j in 0..=across {
                    let at = from.lerp(to, j as f32 / across as f32);
                    if (LOW..HIGH).contains(&at.y)
                        && let Some(square) = square(at.x, at.z)
                    {
                        columns[square].push((at.y, flat));
                    }
                }
            }
        }
        // the crew are in the way as well
        for (at, _) in kind.crew() {
            for k in 0..17 {
                let way = Vec2::from_angle(k as f32 * 0.74) * if k == 0 { 0.0 } else { 0.16 };
                if let Some(square) = square(at.x + way.x, at.z + way.y) {
                    columns[square].extend((1..8).map(|k| (at.y + k as f32 * 0.22, false)));
                }
            }
        }
        for column in &mut columns {
            column.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        let taken = |square: usize, low: f32, high: f32| {
            let column = &columns[square];
            column.get(column.partition_point(|point| point.0 <= low)).is_some_and(|point| point.0 < high)
        };
        let reach = (BODY / CELL).ceil() as isize;
        let beside: Vec<(isize, isize)> = (-reach..=reach)
            .flat_map(|z| (-reach..=reach).map(move |x| (x, z)))
            .filter(|&(x, z)| ((x * x + z * z) as f32).sqrt() * CELL <= BODY)
            .collect();
        let mut floors: Vec<Vec<f32>> = (0..columns.len())
            .map(|here| {
                let (x, z) = ((here % wide) as isize, (here / wide) as isize);
                let middle = (Vec2::new(x as f32, z as f32) + 0.5) * CELL - half;
                let mut stand: Vec<f32> = Vec::new();
                for &(y, flat) in &columns[here] {
                    if !flat || taken(here, y + 0.2, y + TALL) || !hulls::on_board(kind, Vec3::new(middle.x, y, middle.y)) {
                        continue;
                    }
                    let free = beside.iter().all(|&(dx, dz)| {
                        let (x, z) = (x + dx, z + dz);
                        let inside = x >= 0 && z >= 0 && (x as usize) < wide && (z as usize) < deep;
                        inside && !taken(z as usize * wide + x as usize, y + KNEE, y + TALL)
                    });
                    match stand.last_mut() {
                        // (a plank on a plank)
                        Some(last) if free && y - *last < 0.25 => *last = y,
                        _ if free => stand.push(y),
                        _ => {}
                    }
                }
                stand
            })
            .collect();
        // only what hangs together: nobody steps onto the rail, or into a castle that has no ladder
        keep_largest(&mut floors, wide);
        let mut first = vec![0];
        for here in &floors {
            first.push(first[first.len() - 1] + here.len() as u32);
        }
        Self { corner: -half, wide, first, floors: floors.concat() }
    }

    fn at(&self, place: Vec2) -> &[f32] {
        let at = (place - self.corner) / CELL;
        if at.min_element() < 0.0 || at.x >= self.wide as f32 {
            return &[];
        }
        let square = at.y as usize * self.wide + at.x as usize;
        self.first.get(square..square + 2).map_or(&[], |ends| &self.floors[ends[0] as usize..ends[1] as usize])
    }

    /// The height at which somebody stands there who comes from the height `from`.
    fn stand(&self, place: Vec2, from: f32) -> Option<f32> {
        self.at(place).iter().rev().copied().find(|floor| (floor - from).abs() <= STEP)
    }

    /// One step over the deck: straight on, or else along what is in the way.
    pub(crate) fn step(&self, at: Vec3, wish: Vec2) -> Vec3 {
        // (in short pieces: a quick step could otherwise go over a parapet)
        let pieces = (wish.length() / CELL).ceil().max(1.0);
        (0..pieces as usize).fold(at, |at, _| {
            crate::close_camera::TURNS
                .iter()
                .find_map(|&turn| {
                    let to = at.xz() + Vec2::from_angle(turn).rotate(wish / pieces) * turn.cos();
                    self.stand(to, at.y).map(|y| Vec3::new(to.x, y, to.y))
                })
                .unwrap_or(at)
        })
    }

    /// The nearest place to stand to this one.
    pub(crate) fn nearest(&self, from: Vec3) -> Vec3 {
        let mut best = (f32::MAX, Vec3::ZERO);
        for (square, ends) in self.first.windows(2).enumerate() {
            let at = self.corner + (Vec2::new((square % self.wide) as f32, (square / self.wide) as f32) + 0.5) * CELL;
            for &y in &self.floors[ends[0] as usize..ends[1] as usize] {
                let place = Vec3::new(at.x, y, at.y);
                let far = place.distance_squared(from);
                if far < best.0 {
                    best = (far, place);
                }
            }
        }
        best.1
    }
}

/// Leaves only the largest part of the floors in which one can walk from anywhere to anywhere.
fn keep_largest(floors: &mut [Vec<f32>], wide: usize) {
    let mut part: Vec<Vec<usize>> = floors.iter().map(|here| vec![0; here.len()]).collect();
    let mut sizes = vec![0_usize];
    for start in 0..floors.len() {
        for k in 0..floors[start].len() {
            if part[start][k] != 0 {
                continue;
            }
            let name = sizes.len();
            sizes.push(0);
            part[start][k] = name;
            let mut left = vec![(start, k)];
            while let Some((square, k)) = left.pop() {
                sizes[name] += 1;
                let y = floors[square][k];
                let column = square % wide;
                let around = [
                    (column > 0).then(|| square - 1),
                    (column + 1 < wide).then_some(square + 1),
                    square.checked_sub(wide),
                    (square + wide < floors.len()).then_some(square + wide),
                ];
                for next in around.into_iter().flatten() {
                    for (k, there) in floors[next].iter().enumerate() {
                        if (there - y).abs() <= STEP && part[next][k] == 0 {
                            part[next][k] = name;
                            left.push((next, k));
                        }
                    }
                }
            }
        }
    }
    let largest = (1..sizes.len()).max_by_key(|&name| sizes[name]).unwrap_or(0);
    for (here, part) in floors.iter_mut().zip(part) {
        let mut names = part.into_iter();
        here.retain(|_| names.next() == Some(largest));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many square metres of floor there are between two heights.
    fn room(deck: &Deck, low: f32, high: f32) -> f32 {
        deck.floors.iter().filter(|y| (low..high).contains(y)).count() as f32 * CELL * CELL
    }

    /// The heights of the floors of each ship, and how much room each has at least.
    fn levels(kind: Kind) -> &'static [(f32, f32, f32)] {
        match kind {
            Kind::Cog => &[(1.2, 2.2, 90.0), (4.0, 4.3, 25.0)],
            Kind::Buss => &[(0.8, 2.0, 40.0)],
            Kind::Caravel => &[(1.0, 2.0, 50.0), (3.2, 3.5, 20.0)],
            Kind::Galley => &[(1.6, 1.9, 20.0), (2.65, 2.9, 25.0)],
            // (the poop and the top of the forecastle are equally high)
            Kind::Carrack => &[(2.2, 3.6, 180.0), (6.1, 6.4, 80.0), (6.65, 6.95, 18.0), (8.75, 9.1, 85.0)],
        }
    }

    #[test]
    fn every_floor_of_a_ship_can_be_reached() {
        for kind in hulls::KINDS {
            let deck = Deck::of(kind);
            for &(low, high, least) in levels(kind) {
                let room = room(&deck, low, high);
                assert!(room >= least, "{kind:?}: {room:.1} square metres between {low} and {high}");
            }
        }
    }

    #[test]
    fn nobody_walks_off_a_ship_or_through_its_mast() {
        for kind in hulls::KINDS {
            let deck = Deck::of(kind);
            let mut at = deck.nearest(Vec3::new(2.0, 1.5, 1.0));
            let (mut way, mut highest, mut lowest) = (0.3_f32, f32::MIN, f32::MAX);
            for step in 0..60_000_u32 {
                if step % 40 == 0 {
                    way = (step.wrapping_mul(0x9e37_79b1) >> 8) as f32 * 0.01;
                }
                let next = deck.step(at, Vec2::from_angle(way) * 0.09);
                assert!(next.distance(at) < 0.75, "{kind:?}: from {at} to {next}");
                at = next;
                (highest, lowest) = (highest.max(at.y), lowest.min(at.y));
                assert!(at.x.abs() < hulls::half_long(kind) + 3.4 && at.z.abs() < hulls::half_beam(kind) + 0.1, "{kind:?}: {at}");
                assert!(kind.crew().iter().all(|(hand, _)| hand.distance(at) > 0.2), "{kind:?}: through a sailor at {at}");
            }
            assert!(lowest > LOW && highest < HIGH, "{kind:?}: {lowest} to {highest}");
        }
    }
}
