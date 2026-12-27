//! The ships of the Great Harbour (docs/HARBOUR.md): those that lie at its quays and at anchor, the one on the stocks, and how a ship that sails by comes in between the moles, lies at the quay for a while and goes out again.
//! All in the harbour's own axes: `e` from the quay inland, `n` along the quay to the south.

use bevy::prelude::*;
use game_core::harbour_ground::SLIP;

use super::{
    Circuit,
    hulls::{Kind, half_beam, half_long},
};

/// Where the ship on the stocks stands: how far inland, how high her waterline is, and how steep the slip.
pub(super) const STOCKS: (f32, f32, f32) = (29.0, 5.5, 0.108);
/// How far out the timbers on the quay reach.
const FENDER: f32 = -2.95;

#[derive(Clone, Copy, Debug)]
pub(super) enum What {
    Ship(Kind),
    Boat,
    Stocks,
}

/// Something that lies in the harbour.
#[derive(Component, Debug)]
pub(super) struct Berth {
    pub what: What,
    /// On the map.
    pub at: Vec2,
    pub heading: f32,
    pub phase: f32,
}

impl Berth {
    pub(super) fn sway(&self) -> f32 {
        match self.what {
            What::Ship(kind) => kind.sway(),
            _ => 2.4,
        }
    }
}

const NORTH: f32 = std::f32::consts::PI;
const SOUTH: f32 = 0.0;
const EAST: f32 = std::f32::consts::FRAC_PI_2;

/// What lies in the harbour of this world, always.
pub(super) fn berths(seed: u64) -> Vec<Berth> {
    let harbour = game_core::harbour(seed);
    let at_quay = |kind: Kind| FENDER - half_beam(kind) - 0.35;
    let ships = [
        // the great carrack is unloaded under the crane
        (Kind::Carrack, at_quay(Kind::Carrack), -56.4, SOUTH),
        (Kind::Buss, at_quay(Kind::Buss), -154.0, SOUTH),
        (Kind::Cog, at_quay(Kind::Cog), 146.0, NORTH),
        // and these lie at anchor
        (Kind::Caravel, -122.0, -92.0, 0.7),
        (Kind::Cog, -104.0, -136.0, 0.9),
        (Kind::Buss, -116.0, 146.0, 0.5),
    ];
    let boats = [(24.0, -5.3, EAST), (33.0, 5.4, EAST), (46.0, -5.2, -EAST), (61.0, 5.3, EAST), (70.0, -5.4, EAST), (-4.6, 22.0, SOUTH), (-4.7, 122.0, NORTH), (-14.0, -88.0, 1.2), (-105.0, -78.0, 2.6)];
    ships.into_iter().map(|(kind, e, n, heading)| (What::Ship(kind), e, n, heading))
        .chain(boats.into_iter().map(|(e, n, heading)| (What::Boat, e, n, heading)))
        .chain([(What::Stocks, STOCKS.0, SLIP.0, EAST)])
        .enumerate()
        .map(|(i, (what, e, n, heading))| Berth { what, at: harbour.at(e, n).into(), heading, phase: i as f32 * 1.7 })
        .collect()
}

/// Off the mouth: here the lane over the sea passes.
pub(super) const ROADS: Vec2 = Vec2::new(-330.0, -84.0);
/// The way in from the roads, along the south quay, and out again. A ship lies still at `INN`.
const WAY: [(f32, f32); 26] = [
    (-262.0, -66.0), (-224.0, -47.0), (-186.0, -28.6), (-140.0, -19.0), (-100.0, -14.0), (-66.0, -5.0), (-40.0, 10.0), (-20.0, 31.0), (-11.4, 52.0), (-9.6, 70.0), (-9.6, 84.0),
    (-10.4, 97.0), (-15.0, 113.0), (-26.0, 128.0), (-42.0, 136.0), (-60.0, 135.0), (-78.0, 126.0), (-94.0, 110.0), (-110.0, 88.0), (-128.0, 62.0), (-148.0, 36.0), (-170.0, 14.0),
    (-198.0, -5.5), (-232.0, -20.0), (-262.0, -29.0), (-292.0, -38.0),
];
const INN: usize = 10;

/// A smooth line through all of these.
fn smooth(points: &[Vec2]) -> Vec<Vec2> {
    const STEPS: usize = 6;
    let last = points.len() - 1;
    let mut line = vec![points[0]];
    for k in 0..last {
        let (a, b, c, d) = (points[k.saturating_sub(1)], points[k], points[k + 1], points[(k + 2).min(last)]);
        line.extend((1..=STEPS).map(|s| {
            let t = s as f32 / STEPS as f32;
            (b * 2.0 + (c - a) * t + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t * t + (b * 3.0 - a - c * 3.0 + d) * t * t * t) * 0.5
        }));
    }
    line
}

/// Takes a round over the sea (a closed line) into the harbour, at the pass that comes nearest to it. Gives the new line and the point of it where a ship lies at the quay.
pub(super) fn put_in(seed: u64, round: &[Vec2]) -> Option<(Vec<Vec2>, usize)> {
    /// Over this way on both sides of the roads a ship leaves its lane.
    const TURN: f32 = 150.0;
    let harbour = game_core::harbour(seed);
    let on_map = |p: Vec2| Vec2::from(harbour.at(p.x, p.y));
    let mouth = on_map(Vec2::from(WAY[2]));
    let open = &round[..round.len() - 1];
    let nearest = (0..open.len()).min_by(|&a, &b| open[a].distance_squared(mouth).total_cmp(&open[b].distance_squared(mouth)))?;
    // where it leaves the lane, and where it comes back to it
    let go = |mut at: usize, step: usize| {
        let mut gone = 0.0;
        while gone < TURN {
            let next = (at + step) % open.len();
            gone += open[at].distance(open[next]);
            at = next;
        }
        at
    };
    let (leave, back) = (go(nearest, open.len() - 1), go(nearest, 1));
    let before = open[(leave + open.len() - 1) % open.len()];
    let after = open[(back + 1) % open.len()];
    let mut way = vec![before, open[leave]];
    way.extend(WAY.iter().map(|&p| on_map(p.into())));
    way.extend([open[back], after]);
    let detour = smooth(&way);
    // (`smooth` gives six points for each leg; its first and last leg lie on the lane)
    let mut line = detour[6..detour.len() - 6].to_vec();
    let quay = (2 + INN) * 6 - 6;
    let mut at = (back + 1) % open.len();
    while at != leave {
        line.push(open[at]);
        at = (at + 1) % open.len();
    }
    line.push(line[0]);
    Some((line, quay))
}

/// Where a ship that comes and goes lies: the village's own ones at anchor in the middle of the basin, and a foreign one at the quay (`FOREIGN`). How it comes in from the open sea, and how it leaves.
#[derive(Debug)]
pub(super) struct Mooring {
    pub inward: Circuit,
    pub outward: Circuit,
}
pub(super) const FOREIGN: usize = 5;

type Points = &'static [(f32, f32)];
/// From the mouth to each place, and from there back to the mouth.
const PLACES: [(Points, Points); FOREIGN + 1] = [
    (&[(-100.0, -12.0), (-66.0, -8.0), (-38.0, 2.0), (-27.0, 18.0), (-35.0, 32.0), (-50.0, 36.0), (-64.0, 36.0)], &[(-90.0, 36.0), (-120.0, 30.0), (-150.0, 20.0), (-174.0, 7.0)]),
    (&[(-100.0, -14.0), (-72.0, -10.0), (-48.0, -10.0), (-37.0, -22.0), (-42.0, -36.0), (-56.0, -42.0), (-72.0, -42.0)], &[(-94.0, -41.0), (-120.0, -34.0), (-150.0, -19.0), (-174.0, -9.0)]),
    (&[(-100.0, -12.0), (-66.0, -7.0), (-40.0, 2.0), (-28.0, 22.0), (-28.0, 46.0), (-38.0, 60.0), (-51.0, 62.0), (-64.0, 62.0)], &[(-90.0, 62.0), (-120.0, 50.0), (-148.0, 32.0), (-174.0, 9.0)]),
    (&[(-100.0, -14.0), (-72.0, -10.0), (-49.0, -12.0), (-37.0, -28.0), (-36.0, -50.0), (-43.0, -65.0), (-56.0, -70.0), (-72.0, -70.0)], &[(-94.0, -67.0), (-118.0, -50.0), (-148.0, -27.0), (-174.0, -11.0)]),
    (&[(-100.0, -12.0), (-66.0, -7.0), (-40.0, 2.0), (-29.0, 24.0), (-28.0, 68.0), (-37.0, 85.0), (-50.0, 88.0), (-64.0, 88.0)], &[(-90.0, 86.0), (-116.0, 68.0), (-144.0, 40.0), (-172.0, 12.0)]),
    (&[(-100.0, -14.0), (-66.0, -10.0), (-42.0, -14.0), (-29.0, -34.0), (-27.0, -66.0), (-17.0, -88.0), (ALONGSIDE, -102.0), (ALONGSIDE, -112.0)], &[(-9.5, -122.0), (-17.0, -136.0), (-32.0, -143.0), (-52.0, -138.0), (-72.0, -120.0), (-90.0, -92.0), (-108.0, -64.0), (-136.0, -36.0), (-174.0, -10.0)]),
];
/// How far from the quay the middle of a foreign ship lies: the broadest of them fits.
const ALONGSIDE: f32 = -8.0;

/// The places of this world's harbour. Ships come from the side of the coast that is away from the Holy Isle, and leave to it.
pub(super) fn moorings(seed: u64) -> Vec<Mooring> {
    let harbour = game_core::harbour(seed);
    let south = harbour.quay.1 > 0.0;
    let from: Points = if south { &[(-560.0, 1000.0), (-500.0, 600.0), (-420.0, 260.0), (-340.0, 30.0), (-275.0, -58.0)] } else { &[(-560.0, -1000.0), (-500.0, -600.0), (-420.0, -290.0), (-330.0, -110.0), (-262.0, -66.0)] };
    let away: Points = if south { &[(-240.0, -24.0), (-290.0, -8.0), (-350.0, 70.0), (-440.0, 290.0), (-520.0, 600.0), (-580.0, 1000.0)] } else { &[(-240.0, -24.0), (-290.0, -52.0), (-350.0, -130.0), (-440.0, -310.0), (-520.0, -600.0), (-580.0, -1000.0)] };
    let line = |parts: &[&[(f32, f32)]]| {
        let points: Vec<Vec2> = parts.iter().flat_map(|part| part.iter()).map(|&(e, n)| harbour.at(e, n).into()).collect();
        Circuit::new(smooth(&points)).expect("a way has a length")
    };
    PLACES
        .into_iter()
        .map(|(inn, out)| Mooring {
            inward: line(&[from, &[(-224.0, -47.0), (-186.0, -28.6), (-140.0, -19.0)], inn]),
            outward: line(&[&inn[inn.len() - 1..], out, &[(-200.0, -8.0)], away]),
        })
        .collect()
}

impl Mooring {
    const EASE: f32 = 70.0;

    /// Where a ship is that has been on its way in or out for a way of `gone` at full speed; None when it is through.
    pub(super) fn pose(&self, inward: bool, gone: f32) -> Option<(Vec2, Vec2)> {
        let way = if inward { &self.inward } else { &self.outward };
        let all = way.length();
        let slow = all - Self::EASE;
        let at = if !inward {
            if gone < 2.0 * Self::EASE { gone * gone / (4.0 * Self::EASE) } else { gone - Self::EASE }
        } else if gone < slow {
            gone
        } else {
            let left = 1.0 - (gone - slow) / (2.0 * Self::EASE);
            if left <= 0.0 { all + 1.0 } else { all - Self::EASE * left * left }
        };
        (at < all).then(|| way.sample(at))
    }

    /// The length of the way in as `pose` counts it, with the slowing down at its end.
    pub(super) fn way_in(&self) -> f32 {
        self.inward.length() + Self::EASE
    }

    /// Where it lies, and where its bow points.
    pub(super) fn place(&self) -> (Vec2, Vec2) {
        self.inward.sample(self.inward.length())
    }
}

/// Points along a ship from its stern to its bow.
fn line(kind: Kind, at: Vec2, way: Vec2) -> [Vec2; 7] {
    std::array::from_fn(|k| at + way * (k as f32 / 3.0 - 1.0) * (half_long(kind) - half_beam(kind)))
}

/// How much water there is between the sides of two ships.
fn gap((kind, at, way): Afloat, (other, there, lies): Afloat) -> f32 {
    let own = line(kind, at, way);
    let near = line(other, there, lies).into_iter().flat_map(|b| own.map(|a| a.distance(b))).fold(f32::MAX, f32::min);
    near - half_beam(kind) - half_beam(other)
}

/// A ship somewhere: what it is, where, and where its bow points.
pub(super) type Afloat = (Kind, Vec2, Vec2);

/// Whether a ship that starts on its way now meets nobody; `others` are the ships that will be under way in so many
/// seconds.
pub(super) fn clear(mooring: &Mooring, kind: Kind, inward: bool, pace: f32, others: impl Fn(f32) -> Vec<Afloat>) -> bool {
    (0..)
        .map(|step| step as f32 * 1.5)
        .map_while(|t| Some((t, mooring.pose(inward, t * pace)?)))
        .all(|(t, (at, way))| others(t).into_iter().all(|other| other.1.distance(at) > 70.0 || gap((kind, at, way), other) > 7.0))
}

#[cfg(test)]
mod tests {
    use super::super::sea;
    use super::*;

    #[test]
    fn a_ship_soon_finds_its_way_clear() {
        for seed in [24_718_116_680_949, 1337, 7, 42, 2024] {
            let (fleet, all) = (sea::fleet(seed), moorings(seed));
            let round = fleet[0].route.round() / fleet[0].speed;
            let mut longest = 0;
            for (place, mooring) in all.iter().enumerate() {
                for inward in [true, false] {
                    for from in 0..12 {
                        let now = round * from as f32 / 12.0;
                        let waits = (0..200).find(|&k| {
                            let start = now + k as f32 * 2.0;
                            clear(mooring, Kind::Cog, inward, super::super::PACE, |t| {
                                let pose = |ship: &super::super::Voyage| ship.route.pose(ship.offset + (start + t) * ship.speed);
                                fleet.iter().map(|ship| (ship.kind.unwrap(), pose(ship))).map(|(kind, (at, way))| (kind, at, way)).collect()
                            })
                        });
                        longest = longest.max(waits.unwrap_or_else(|| panic!("world {seed}: place {place} never gets away ({inward})")) * 2);
                    }
                }
            }
            eprintln!("world {seed}: waits at most {longest} s");
            assert!(longest < 240, "world {seed}: {longest}");
        }
    }

    #[test]
    fn ships_come_in_lie_at_the_quay_and_go_without_touching_anything() {
        for seed in [24_718_116_680_949, 1337, 7, 42, 2024] {
            let (fleet, berths) = (sea::fleet(seed), berths(seed));
            let harbour = game_core::harbour(seed);
            let quay = Vec2::from(harbour.quay);
            let inn = quay + Vec2::from(WAY[INN]);
            let round = fleet[0].route.round();
            let (mut lay, mut least) = (0, f32::MAX);
            // (they are all alike and follow each other: after the time between two of them it starts over, but for their size)
            for step in 0..(round / 4.0) as usize {
                let gone = step as f32 * 4.0;
                let there: Vec<_> = fleet.iter().map(|ship| (ship.kind.unwrap(), ship.route.pose(ship.offset + gone))).filter(|(_, (at, _))| at.distance(quay) < 700.0).collect();
                lay += usize::from(there.iter().any(|(_, (at, _))| at.distance(inn) < 0.5));
                for (i, &(kind, (at, way))) in there.iter().enumerate() {
                    let own = line(kind, at, way);
                    let mut keep = |other: Kind, others: [Vec2; 7]| {
                        let gap = own.iter().flat_map(|a| others.iter().map(move |b| a.distance(*b))).fold(f32::MAX, f32::min) - half_beam(kind) - half_beam(other);
                        least = least.min(gap);
                    };
                    for &(other, (at, way)) in &there[i + 1..] {
                        keep(other, line(other, at, way));
                    }
                    for berth in &berths {
                        if let What::Ship(other) = berth.what {
                            keep(other, line(other, berth.at, Vec2::new(berth.heading.sin(), berth.heading.cos())));
                        }
                    }
                }
            }
            eprintln!("world {seed}: {} ships, {:.0} % of the time one lies at the quay, never nearer than {least:.1}", fleet.len(), lay as f32 * 400.0 / round);
            assert!(least > 2.0, "world {seed}: {least}");
            assert!(lay as f32 * 4.0 / round > 0.2);
        }
    }

    #[test]
    fn ships_of_the_village_find_their_way_in_and_out() {
        for seed in [24_718_116_680_949, 1337, 7, 42, 2024] {
            let (all, berths) = (moorings(seed), berths(seed));
            let kinds = |place: usize| if place == FOREIGN { &[Kind::Cog, Kind::Caravel, Kind::Galley][..] } else { &[Kind::Galley, Kind::Carrack][..] };
            let mut least = f32::MAX;
            for (place, mooring) in all.iter().enumerate() {
                let (end, bow) = mooring.place();
                let (start, first) = mooring.pose(false, 0.0).unwrap();
                assert!(end.distance(start) < 0.1 && bow.dot(first) > 0.95, "world {seed}: place {place} faces {bow}, leaves {first}");
                for &kind in kinds(place) {
                    for inward in [true, false] {
                        for (at, way) in (0..).map_while(|k| mooring.pose(inward, k as f32 * 5.0)) {
                            let own = line(kind, at, way);
                            for p in own {
                                let ground = game_core::terrain_land_rows(seed, p.x, p.y, 1, 1.0, 0, 1)[0];
                                assert!(ground < -2.5, "world {seed}: place {place}, a {kind:?} on ground at {ground}, at {:?}", p - Vec2::from(game_core::harbour(seed).quay));
                            }
                            let moored = berths.iter().filter_map(|berth| match berth.what {
                                What::Ship(other) => Some((other, berth.at, Vec2::new(berth.heading.sin(), berth.heading.cos()))),
                                _ => None,
                            });
                            let others = all.iter().enumerate().filter(|(k, _)| *k != place).map(|(k, other)| (if k == FOREIGN { Kind::Galley } else { Kind::Cog }, other.place().0, other.place().1));
                            for (other, there, lies) in moored.chain(others) {
                                if there.distance(at) > 80.0 { continue; }
                                let gap = own.iter().flat_map(|a| line(other, there, lies).map(|b| a.distance(b))).fold(f32::MAX, f32::min) - half_beam(kind) - half_beam(other);
                                assert!(gap > 1.0, "world {seed}: place {place}, a {kind:?} {gap:.1} from a {other:?}, at {:?} ({inward})", at - Vec2::from(game_core::harbour(seed).quay));
                                least = least.min(gap);
                            }
                        }
                    }
                }
            }
            eprintln!("world {seed}: never nearer than {least:.1}");
        }
    }

    #[test]
    fn what_lies_in_the_harbour_floats() {
        for seed in [24_718_116_680_949, 1337, 7, 42] {
            for berth in berths(seed) {
                let What::Ship(kind) = berth.what else { continue };
                let way = Vec2::new(berth.heading.sin(), berth.heading.cos());
                for at in line(kind, berth.at, way) {
                    let ground = game_core::terrain_land_rows(seed, at.x, at.y, 1, 1.0, 0, 1)[0];
                    assert!(ground < -4.0, "world {seed}: a {kind:?} on ground at {ground}, at {at}");
                }
            }
        }
    }
}
