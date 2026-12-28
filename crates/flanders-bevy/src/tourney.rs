//! A tournament as it is held: the lists on a flat place near the stable, with a barrier down the middle, pavilions at
//! both ends, a stand for the guests and people along the fence. Two knights at a time ride at each other until one is
//! unhorsed, all day long, and go to rest at night. Who wins in the end is in the rules (game-core's `happenings.rs`);
//! what is seen here changes nothing.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;
use game_core::{World, footprint_of};

use crate::{
    atmosphere::SceneMotion,
    audio::{Sfx, Sound},
    barriers::Barriers,
    camp_art::Piece,
    camp_layout::Camp,
    field::Camps,
    field_art::{FieldArt, Stage, colour},
    figure::{Crowd, Draw, FillCrowd, Geo, Look, Pose, hat, horse_back, tool},
    forest::Forest,
    joinery::{FRAME, SAWN},
    scene::{WorldScene, drawn_walk_ground},
    session::{Session, friend_colour},
    simclock::SimClock,
    wardrobe::{self, Wear},
};

/// Where a rider starts and halts, how long the barrier is, and where the fence stands: from the middle of the lists.
const START: f32 = 15.0;
const BARRIER: f32 = 11.5;
const FENCE: f32 = 5.0;
/// How far from the barrier a horse runs.
const LANE: f32 = 1.2;
/// The ground that is taken: half its length and half its width.
const HALF: Vec2 = Vec2::new(25.0, 10.0);
const CHARGE: f32 = 9.0;
const TROT: f32 = 3.0;
/// Seconds before the next course.
const REST: f32 = 3.2;
/// How long somebody who was unhorsed sits on the ground, and then stands.
const SITS: f32 = 2.2;
const STANDS: f32 = 3.2;
const WALK: f32 = 2.1;
const SPLINTERS: usize = 14;
const PENNANTS: usize = 8;
/// Darker than this nobody rides.
pub(crate) const DARK: f32 = 0.45;
pub(crate) const CREAM: u32 = 0xe9dfc6;

/// The guests who can win (`game_core::happenings::GUESTS`), and what colours they ride in.
pub(crate) const GUESTS: [(&str, [u32; 2]); game_core::happenings::GUESTS as usize] = [
    ("Sir Wouter of Aalst", [0xa8322c, 0xe6dcc4]),
    ("Sir Joost of Veurne", [0x2f6b3f, 0xd1a240]),
    ("Sir Arnulf of Kassel", [0x34343a, 0xd1a240]),
    ("Sir Gillis of Kortrijk", [0x7a2436, 0xe6dcc4]),
    ("Sir Boudewijn of Ypres", [0x2b4f8f, 0xd1a240]),
    ("Sir Zeger of Gavere", [0xc06a28, 0x34343a]),
    ("Sir Rogier of Damme", [0xd9d2c0, 0x2f6b3f]),
    ("Lady Isabeau of Lier", [0x6a3a7a, 0xe6dcc4]),
];

pub(crate) struct TourneyPlugin;

impl Plugin for TourneyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Lists>().add_systems(Update, hold.in_set(FillCrowd));
    }
}

/// `--tourney`: a tournament whether the rules hold one or not, for pictures.
#[derive(Resource)]
pub(crate) struct Staged;

/// Where the lists stand, on the map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    pub middle: Vec2,
    pub along: Vec2,
}

impl Place {
    /// A place in the lists: along the barrier, and to the right of who looks that way.
    pub(crate) fn at(&self, spot: Vec2) -> Vec2 {
        self.middle + self.along * spot.x + self.along.perp() * spot.y
    }

    /// The ground between the fences.
    pub(crate) fn trodden(&self) -> Camp {
        Camp::trampled([(-21.0, -FENCE), (21.0, -FENCE), (21.0, FENCE), (-21.0, FENCE)].map(|(x, z)| self.at(Vec2::new(x, z))))
    }

    pub(crate) fn yaw(&self, way: Vec2) -> f32 {
        let way = self.along * way.x + self.along.perp() * way.y;
        way.x.atan2(way.y)
    }
}

/// The lists and what goes on in them.
#[derive(Resource, Default)]
pub(crate) struct Lists {
    place: Option<Place>,
    /// For which tournament, and how much was built then: the place has to be looked at again.
    of: Option<(u64, u32)>,
    built: Option<Built>,
    show: Show,
    /// What stops who walks or rides here: the barrier and the fence, in scene coordinates.
    pub fences: Vec<[Vec2; 2]>,
}

impl Lists {
    /// Where to look for it on the map.
    pub(crate) fn middle(&self) -> Option<Vec2> {
        self.place.map(|place| place.middle)
    }
}

/// What was put up in the world.
struct Built {
    roots: Vec<Entity>,
    pennants: Vec<Entity>,
    /// The cloths of the two horses, and who wears them.
    cloths: [Entity; 2],
    worn: [Option<Option<u32>>; 2],
    splinters: Vec<Entity>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Rider {
    /// A guest, or a knight of the village.
    who: Option<u32>,
    /// From which end this course starts: -1 or 1.
    end: f32,
    /// How far along the course.
    gone: f32,
    speed: f32,
    phase: f32,
    yaw: f32,
    broken: bool,
    /// Where the rider fell, and how long ago.
    fell: Option<(Vec2, f32)>,
}

/// What just happened, to be heard and seen.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Moment {
    Ready,
    Hit { splinters: bool, fell: bool },
}

#[derive(Clone, Debug, Default)]
struct Show {
    riders: [Rider; 2],
    /// How long the riders still wait, and how long the people cheer.
    rest: f32,
    cheer: f32,
    met: bool,
    bout: u32,
    course: u32,
    /// Everything has a time of its own, that stands still when the game does.
    t: f32,
    splinters: Vec<(Vec3, Vec3)>,
}

pub(crate) fn dice(a: u32, b: u32, c: u32) -> u32 {
    let mut x = a.wrapping_mul(0x9e37_79b1) ^ b.wrapping_mul(0x85eb_ca77) ^ c.wrapping_mul(0xc2b2_ae3d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^ (x >> 13)
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The way of a course that starts at this end: straight along the barrier, which is on the rider's left, and round
/// its end to the other side of it. Its length, and where one is after so many metres.
const TURN: f32 = 11.0;
const COURSE: f32 = 2.0 * START + TURN;

fn track(end: f32, gone: f32) -> Vec2 {
    let (from, side) = (end * START, -end * LANE);
    if gone <= 2.0 * START {
        return Vec2::new(from - end * gone, side);
    }
    // (a curve that swings out before it comes back)
    let t = ((gone - 2.0 * START) / TURN).min(1.0);
    let points = [
        Vec2::new(-from, side),
        Vec2::new(-from - end * 6.5, side - end * 2.6),
        Vec2::new(-from - end * 6.5, -side + end * 2.6),
        Vec2::new(-from, -side),
    ];
    let u = 1.0 - t;
    points[0] * u * u * u + points[1] * 3.0 * u * u * t + points[2] * 3.0 * u * t * t + points[3] * t * t * t
}

fn heading(end: f32, gone: f32) -> Vec2 {
    if gone >= COURSE - 0.01 {
        return Vec2::X * end;
    }
    (track(end, gone + 0.3) - track(end, gone)).normalize_or(Vec2::X * -end)
}

impl Show {
    fn begin(&mut self, luck: u32) {
        let rider = |who, end: f32| Rider { who, end, yaw: heading_yaw(Vec2::X * -end), ..default() };
        *self = Self { riders: [rider(None, -1.0), rider(Some(luck % GUESTS.len() as u32), 1.0)], rest: REST, ..default() };
    }

    /// Goes on for `dt` seconds. `champion` has to win when the day is almost over.
    fn step(&mut self, dt: f32, luck: u32, champion: Option<Option<u32>>) -> Option<Moment> {
        self.t += dt;
        self.cheer = (self.cheer - dt).max(0.0);
        for (at, speed) in &mut self.splinters {
            speed.y -= 9.8 * dt;
            *at += *speed * dt;
            if at.y < 0.03 {
                at.y = 0.03;
                *speed = Vec3::ZERO;
            }
        }
        if self.rest > 0.0 {
            let before = self.rest;
            self.rest -= dt;
            return (before > 1.6 && self.rest <= 1.6).then_some(Moment::Ready);
        }
        let mut home = true;
        for rider in &mut self.riders {
            let most = if rider.gone < START * 1.35 { CHARGE } else { TROT };
            let left = COURSE - rider.gone;
            let most = most.min(left * 1.1 + 0.25);
            rider.speed += (most - rider.speed).clamp(-5.5 * dt, 4.6 * dt);
            let moved = (rider.speed * dt).min(left);
            rider.gone += moved;
            rider.phase = (rider.phase + moved * crate::figure::steps(true, rider.speed)) % (TAU * 64.0);
            if left < 0.05 {
                rider.speed = 0.0;
            }
            let turn = (heading_yaw(heading(rider.end, rider.gone)) - rider.yaw + PI).rem_euclid(TAU) - PI;
            rider.yaw += turn.clamp(-3.6 * dt, 3.6 * dt);
            if let Some((_, since)) = &mut rider.fell {
                *since += dt;
            }
            home &= left < 0.05 && rider.fell.is_none_or(|(_, since)| since > STANDS + (START + 4.5) / WALK);
        }
        if !self.met && self.riders.iter().map(|rider| rider.gone).sum::<f32>() >= 2.0 * START {
            self.met = true;
            return Some(self.meet(luck, champion));
        }
        if home {
            let lost = self.riders.iter().position(|rider| rider.fell.is_some());
            if let Some(lost) = lost {
                // The next one rides against who won.
                (self.bout, self.course) = (self.bout + 1, 0);
                let winner = self.riders[1 - lost].who;
                let mut next = dice(luck, self.bout, 7) % (GUESTS.len() as u32 + 1);
                if Some(next) == winner || (next == GUESTS.len() as u32 && winner.is_none()) {
                    next = (next + 1) % GUESTS.len() as u32;
                }
                self.riders[lost].who = (next < GUESTS.len() as u32).then_some(next);
                if let Some(champion) = champion.filter(|champion| self.riders.iter().all(|rider| rider.who != *champion)) {
                    self.riders[lost].who = champion;
                }
            } else {
                self.course += 1;
            }
            // Everybody is now at the other end, on the other side of the barrier.
            for rider in &mut self.riders {
                (rider.end, rider.gone, rider.broken, rider.fell) = (-rider.end, 0.0, false, None);
            }
            (self.met, self.rest) = (false, REST);
        }
        None
    }

    /// The two meet: lances break, and sooner or later one of them falls.
    fn meet(&mut self, luck: u32, champion: Option<Option<u32>>) -> Moment {
        let throw = dice(luck, self.bout * 16 + self.course, 3);
        let falls = self.course >= 2 || throw % 10 < 3 + self.course * 2;
        let mut lost = (throw >> 8) as usize % 2;
        if let Some(best) = champion.and_then(|who| self.riders.iter().position(|rider| rider.who == who)) {
            lost = 1 - best;
        }
        let breaks = [falls && lost == 1 || throw >> 4 & 3 != 0, falls && lost == 0 || throw >> 6 & 3 != 0];
        for (rider, broken) in self.riders.iter_mut().zip(breaks) {
            rider.broken = broken;
        }
        if falls {
            let at = track(self.riders[lost].end, self.riders[lost].gone);
            self.riders[lost].fell = Some((at, 0.0));
        }
        self.cheer = if falls { 5.0 } else { 2.4 };
        self.splinters = if breaks.contains(&true) {
            (0..SPLINTERS as u32)
                .map(|i| {
                    let part = |k: u32| (dice(throw, i, k) & 0xffff) as f32 / 65535.0 - 0.5;
                    (Vec3::new(part(1) * 0.6, 2.0 + part(2) * 0.4, part(3) * 0.6), Vec3::new(part(4) * 7.0, 2.6 + part(5) * 3.5, part(6) * 7.0))
                })
                .collect()
        } else {
            Vec::new()
        };
        Moment::Hit { splinters: breaks.contains(&true), fell: falls }
    }
}

/// Which way somebody looks who goes this way in the lists, before the lists are turned.
fn heading_yaw(way: Vec2) -> f32 {
    way.y.atan2(way.x)
}

/// The free ground of a village: for the lists, and for whatever else needs a place of its own.
pub(crate) struct Land<'a> {
    world: &'a World,
    solid: Barriers,
    taken: Vec<(Vec2, f32)>,
    forest: &'a Forest,
    origin: Vec2,
}

impl<'a> Land<'a> {
    pub(crate) fn new(world: &'a World, forest: &'a Forest, camps: &Camps, origin: Vec2) -> Self {
        let mut solid = Barriers::default();
        solid.add_village(world, Vec2::ZERO);
        let buildings = world.buildings_flat();
        let discs = buildings.chunks_exact(10).map(|b| (Vec2::new(b[2], b[3]), footprint_of(b[0] as u8, b[1] as u8)));
        let ores = world.deposits_flat();
        let ores = ores.chunks_exact(5).filter(|d| d[4] > 0.0).map(|d| (Vec2::new(d[1], d[2]), 4.0));
        let yards = camps.grounds.iter().filter(|camp| !camp.tents.is_empty()).map(|camp| (camp.middle, camp.radius));
        let taken = discs.chain(ores).chain(yards).collect();
        Self { world, solid, taken, forest, origin }
    }

    /// Whether the lists can stand here.
    fn free(&self, place: Place) -> bool {
        self.open(place, HALF, 2.4)
    }

    /// Whether so much ground is free, half of it to each side, and no steeper than this from its lowest to its highest.
    fn open(&self, place: Place, half: Vec2, steep: f32) -> bool {
        const STEP: f32 = 3.0;
        let (mut low, mut high) = (f32::MAX, f32::MIN);
        let (columns, rows) = ((half.x / STEP).ceil() as i32, (half.y / STEP).ceil() as i32);
        // (from the middle outwards: what is in the way is found sooner)
        let mut spots: Vec<IVec2> = (-columns..=columns).flat_map(|i| (-rows..=rows).map(move |j| IVec2::new(i, j))).collect();
        spots.sort_by_key(|spot| spot.length_squared());
        spots.into_iter().all(|spot| {
            let spot = Vec2::new(spot.x as f32 * half.x / columns as f32, spot.y as f32 * half.y / rows as f32);
            let at = place.at(spot);
            let height = self.world.height_at(at.x, at.y);
            low = low.min(height);
            high = high.max(height);
            high - low < steep
                && height > self.world.walk_water_level(at.x, at.y).max(0.25) + 0.15
                && self.taken.iter().all(|(middle, own)| middle.distance_squared(at) > (own + 1.6).powi(2))
                && !self.solid.block(at, 2.2)
        }) && self.forest.trees_near(place.middle - self.origin, half.length()).iter().all(|tree| {
            let off = *tree + self.origin - place.middle;
            off.dot(place.along).abs() > half.x || off.dot(place.along.perp()).abs() > half.y
        })
    }

    /// Whether nothing stands within `room` of this place on the map, and it is dry.
    pub(crate) fn clear(&self, at: Vec2, room: f32) -> bool {
        self.taken.iter().all(|(middle, own)| middle.distance(at) > own + room)
            && !self.solid.block(at, room.min(2.2))
            && self.forest.trees_near(at - self.origin, room).is_empty()
            && self.world.height_at(at.x, at.y) > self.world.walk_water_level(at.x, at.y).max(0.25) + 0.15
    }

    /// The nearest free place to here of this size, half of it to each side.
    pub(crate) fn near(&self, near: Vec2, half: Vec2) -> Option<Place> {
        (2..22).find_map(|ring| {
            let (far, count) = (ring as f32 * 2.0, 8 + ring);
            (0..count).find_map(|i| {
                let way = Vec2::from_angle(i as f32 * TAU / count as f32 + ring as f32 * 0.7);
                let place = Place { middle: near + way * far, along: way.perp() };
                self.open(place, half, 1.0).then_some(place)
            })
        })
    }

    /// The nearest place to here.
    fn find(&self, near: Vec2) -> Option<Place> {
        (3..32).find_map(|ring| {
            let (far, count) = (ring as f32 * 4.0, 10 + ring);
            (0..count).find_map(|i| {
                let way = Vec2::from_angle(i as f32 * TAU / count as f32 + ring as f32 * 0.7);
                [0.25, 0.0, 0.125, 0.375].into_iter().find_map(|turn| {
                    let place = Place { middle: near + way * far, along: Vec2::from_angle(turn * TAU).rotate(way) };
                    self.free(place).then_some(place)
                })
            })
        })
    }
}

/// The barrier, the fence, the stand and the poles of the pennants, in scene coordinates, and where the pennants hang.
fn build(piece: &mut Piece, cloth: u32, spot: impl Fn(f32, f32) -> Vec3) -> Vec<Vec3> {
    let still = Transform::IDENTITY;
    let quad = |piece: &mut Piece, [a, b, c, d]: [Vec3; 4], hex: u32| {
        piece.add_plain(still, Geo::triangles(&[[a, b, c], [a, c, d]], hex));
    };
    let up = |at: Vec3, high: f32| at + Vec3::Y * high;
    // The barrier: posts, a rail, and a cloth in two colours over it.
    let posts = 12;
    let along = |i: i32| -BARRIER + 2.0 * BARRIER * i as f32 / posts as f32;
    for i in 0..=posts {
        let foot = spot(along(i), 0.0);
        piece.pole(still, [up(foot, -0.2), up(foot, 1.32)], [0.075, 0.07], FRAME);
        if i < posts {
            let next = spot(along(i + 1), 0.0);
            piece.pole(still, [up(foot, 1.28), up(next, 1.28)], [0.05, 0.05], SAWN);
            for side in [-1.0, 1.0] {
                for half in 0..2 {
                    let part = |k: f32, high: f32, out: f32| {
                        let x = along(i) + (along(i + 1) - along(i)) * k * 0.5;
                        up(spot(x, side * out), high)
                    };
                    let (k, hex) = (half as f32, if (i + half) % 2 == 0 { cloth } else { CREAM });
                    // (it bellies a little, and ends in a tongue)
                    quad(piece, [part(k, 1.33, 0.05), part(k + 1.0, 1.33, 0.05), part(k + 1.0, 0.42, 0.11), part(k, 0.42, 0.11)], hex);
                    piece.add_plain(still, Geo::triangles(&[[part(k, 0.42, 0.11), part(k + 1.0, 0.42, 0.11), part(k + 0.5, 0.22, 0.12)]], hex));
                }
            }
        }
    }
    // The fence on both long sides.
    let reach = START + 1.0;
    for side in [-1.0, 1.0] {
        let steps = 14;
        for i in 0..=steps {
            let x = |i: i32| -reach + 2.0 * reach * i as f32 / steps as f32;
            let foot = spot(x(i), side * FENCE);
            piece.pole(still, [up(foot, -0.2), up(foot, 1.05)], [0.05, 0.045], FRAME);
            if i < steps {
                let next = spot(x(i + 1), side * FENCE);
                for high in [0.55, 0.95] {
                    piece.pole(still, [up(foot, high), up(next, high)], [0.032, 0.032], SAWN);
                }
            }
        }
    }
    // The stand, behind the fence on the left.
    let floor = (0..5).map(|i| spot(-4.0 + 2.0 * i as f32, -7.6).y).fold(f32::MIN, f32::max) + STAND_HIGH;
    let deck = |x: f32, z: f32, y: f32| spot(x, z).with_y(floor + y);
    let (near, far) = (-6.3, -8.9);
    let side = (deck(1.0, 0.0, 0.0) - deck(0.0, 0.0, 0.0)).normalize();
    let level = Quat::from_rotation_y((-side.z).atan2(side.x));
    for i in 0..9 {
        let x = -4.0 + i as f32;
        if i < 8 {
            for j in 0..6 {
                let z = near + (far - near) * (j as f32 + 0.5) / 6.0;
                piece.wood.board(Transform::from_translation(deck(x + 0.5, z, -0.04)).with_rotation(level), Vec3::new(1.0, 0.07, 0.42), SAWN);
            }
            // a cloth along the front of the floor
            let hex = if i % 2 == 0 { cloth } else { CREAM };
            quad(piece, [deck(x, near + 0.03, 0.0), deck(x + 1.0, near + 0.03, 0.0), deck(x + 1.0, near + 0.05, -0.62), deck(x, near + 0.05, -0.62)], hex);
        }
        if i % 4 == 0 {
            for (z, high) in [(near, 2.65), (far, 2.21)] {
                let foot = spot(x, z);
                piece.pole(still, [up(foot, -0.2), deck(x, z, high)], [0.08, 0.06], FRAME);
            }
        }
    }
    piece.pole(still, [deck(-4.0, near, 0.85), deck(4.0, near, 0.85)], [0.04, 0.04], SAWN);
    piece.wood.board(Transform::from_translation(deck(0.0, -7.68, 0.22)).with_rotation(level), Vec3::new(7.4, 0.07, 0.36), FRAME);
    for i in 0..10 {
        // the roof, striped, with tongues along its front
        let x = |k: f32| -4.4 + 0.88 * (i as f32 + k);
        let hex = if i % 2 == 0 { cloth } else { CREAM };
        let (front, back) = (near + 0.45, far - 0.35);
        let middle = (front + back) * 0.5;
        quad(piece, [deck(x(0.0), front, 2.72), deck(x(1.0), front, 2.72), deck(x(1.0), middle, 2.58), deck(x(0.0), middle, 2.58)], hex);
        quad(piece, [deck(x(0.0), middle, 2.58), deck(x(1.0), middle, 2.58), deck(x(1.0), back, 2.16), deck(x(0.0), back, 2.16)], hex);
        quad(piece, [deck(x(0.0), front, 2.72), deck(x(1.0), front, 2.72), deck(x(1.0), front + 0.03, 2.48), deck(x(0.0), front + 0.03, 2.48)], hex);
        piece.add_plain(still, Geo::triangles(&[[deck(x(0.0), front + 0.03, 2.48), deck(x(1.0), front + 0.03, 2.48), deck(x(0.5), front + 0.04, 2.30)]], hex));
    }
    // Pennants on tall poles along both sides.
    (0..PENNANTS)
        .map(|i| {
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let foot = spot([-15.6, -7.0, 7.0, 15.6][i / 2], side * (FENCE + 0.25));
            piece.pole(still, [up(foot, -0.2), up(foot, 4.3)], [0.05, 0.03], FRAME);
            piece.add_plain(still, Geo::sphere(0.07, 6, 5, 0xc79a3a).moved(up(foot, 4.34)));
            up(foot, 4.2)
        })
        .collect()
}
const STAND_HIGH: f32 = 0.75;

/// The cloth over a horse: from its neck to its tail, down to its knees, in two colours with a hem.
fn horse_cloth([field, trim]: [u32; 2]) -> Geo {
    const ALONG: usize = 10;
    const DOWN: usize = 9;
    let point = |z: f32, down: f32, side: f32| {
        // over the back as that is, then straight down and a little out
        let bend = (down * 2.2).min(1.0) * PI * 0.5;
        let fall = (down - 1.0 / 2.2).max(0.0) / (1.0 - 1.0 / 2.2);
        let fold = 0.018 * (z * 26.0).sin() * fall;
        let over = crate::beasts::horse_side(z, bend) + Vec3::new(bend.sin(), bend.cos(), 0.0) * 0.022;
        Vec3::new(side * (over.x + 0.055 * fall + fold), over.y - 0.56 * fall, z)
    };
    let mut all = Geo::default();
    for side in [-1.0, 1.0] {
        for i in 0..ALONG {
            let z = |k: usize| -0.60 + 1.08 * k as f32 / ALONG as f32;
            for j in 0..DOWN {
                let d = |k: usize| k as f32 / DOWN as f32;
                let corners = [point(z(i), d(j), side), point(z(i + 1), d(j), side), point(z(i + 1), d(j + 1), side), point(z(i), d(j + 1), side)];
                let edge = j == DOWN - 1 || i == 0 || i == ALONG - 1;
                let checked = (i / 3 + j / 3) % 2 == 0;
                let hex = if edge || (j >= 3 && checked) { trim } else { field };
                let [a, b, c, e] = corners;
                all = all.with(Geo::triangles(&[[a, b, c], [a, c, e]], hex));
            }
        }
    }
    all
}

fn colours_of(who: Option<u32>, own: u32) -> [u32; 2] {
    who.and_then(|guest| GUESTS.get(guest as usize)).map_or([own, CREAM], |(_, colours)| *colours)
}

fn knight(who: Option<u32>, own: u32) -> Look {
    let [field, second] = colours_of(who, own);
    let sort = who.map_or(3, |who| who as u8);
    let arms = crate::flag::Flag {
        pattern: [2, 5, 3, 6, 1, 4][usize::from(sort) % 6],
        c1: crate::flag::nearest(field),
        c2: crate::flag::nearest(second),
        c3: crate::flag::nearest(second),
        emblem: 0,
        roof: 0,
    };
    Look { mounted: false, tool: 0, ..wardrobe::soldier(3, field, arms.pack(), 20 + sort) }
}

/// Somebody who watches, always the same one at the same place.
pub(crate) fn watcher(i: u32) -> (Look, f32) {
    let small = dice(i, 2, 11) % 7 == 0;
    let who = 1 + (dice(i, 7, 11) % 255) as u8;
    let look = wardrobe::townsfolk(dice(i, 1, 11) % 5 < 2, small, who, |k| (dice(i, 20 + k as u32, 11) & 0xffff) as f32 / 65536.0);
    (look, if small { 0.68 } else { 0.95 + 0.08 * (dice(i, 6, 11) % 8) as f32 / 8.0 })
}

#[allow(clippy::too_many_arguments)]
fn hold(
    session: Option<NonSend<Session>>,
    staged: Option<Res<Staged>>,
    clock: Res<SimClock>,
    scene: Res<WorldScene>,
    climate: Res<SceneMotion>,
    forest: Option<Res<Forest>>,
    art: Option<Res<FieldArt>>,
    mut camps: ResMut<Camps>,
    mut lists: ResMut<Lists>,
    mut crowd: ResMut<Crowd>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut sound: Option<ResMut<Sound>>,
    mut stage: Stage,
    mut orbit: Option<Single<&mut crate::camera::Orbit>>,
) {
    let world = session.as_ref().map(|session| session.world());
    let held = world.and_then(|world| {
        let staged = staged.is_some().then_some(game_core::happenings::Tourney { from: 0, until: u64::MAX, knights: 5, luck: 4 });
        world.tourney().or(staged).map(|tourney| (world, tourney))
    });
    let Some((world, tourney)) = held else {
        if lists.of.is_some() {
            take_down(&mut lists, &mut camps, &mut stage);
        }
        return;
    };
    let (Some(forest), Some(art)) = (forest, art) else { return };
    let lists = &mut *lists;
    let origin = scene.ground().origin();
    let of = (tourney.from, world.building_count());
    if lists.of != Some(of) {
        let land = Land::new(world, &forest, &camps, origin);
        let same = lists.of.is_some_and(|(from, _)| from == tourney.from);
        if !same || lists.place.is_some_and(|place| !land.free(place)) {
            take_down(lists, &mut camps, &mut stage);
            let stable = world.buildings_flat().chunks_exact(10).find(|b| b[0] == 47.0 && b[6] == 0.0).map(|b| Vec2::new(b[2], b[3]));
            lists.place = land.find(stable.unwrap_or(origin));
            lists.show.begin(tourney.luck);
            if let (Some(place), Some(orbit), true) = (lists.place, orbit.as_mut(), staged.is_some()) {
                let at = place.middle - origin;
                info!("The lists stand at {:.1} {:.1} from the hall", at.x, at.y);
                orbit.recenter(Vec3::new(at.x, world.height_at(place.middle.x, place.middle.y), at.y));
            }
        }
        lists.of = Some(of);
    }
    let Some(place) = lists.place else { return };
    if lists.built.is_none() {
        camps.version += 1;
        camps.lists = Some(place.trodden());
    }
    // (in its last sixth the winner of the day has to win)
    let champion = world.tourney_champion().filter(|_| tourney.until.saturating_sub(world.tick()) < game_core::happenings::TOURNEY_TIME / 6);
    let day = Day {
        own: friend_colour(world),
        luck: tourney.luck,
        champion,
        // Everybody goes home when it gets dark.
        light: climate.night() < DARK,
        many: (world.population() * 2 / 3).clamp(10, 30),
        dt: clock.delta_secs().clamp(0.0, 0.1),
    };
    let ground = |at: Vec2| drawn_walk_ground(scene.ground(), world, &[], at);
    lists.go_on(place, &day, origin, ground, &art, &mut materials, &mut stage, &mut crowd, sound.as_deref_mut());
}

/// How it goes in the lists at this moment.
pub(crate) struct Day {
    /// The colour of who holds the tournament.
    pub own: u32,
    pub luck: u32,
    /// Who has to win now.
    pub champion: Option<Option<u32>>,
    pub light: bool,
    /// How many people watch.
    pub many: u32,
    pub dt: f32,
}

impl Lists {
    /// Puts up what is not there yet and lets the riders and those who watch go on.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn go_on(
        &mut self,
        place: Place,
        day: &Day,
        origin: Vec2,
        ground: impl Fn(Vec2) -> f32,
        art: &FieldArt,
        materials: &mut Assets<StandardMaterial>,
        stage: &mut Stage,
        crowd: &mut Crowd,
        mut sound: Option<&mut Sound>,
    ) {
        let lists = self;
        let &Day { own, luck, champion, light, many, dt } = day;
        let spot = |x: f32, z: f32| {
            let at = place.at(Vec2::new(x, z));
            let local = at - origin;
            Vec3::new(local.x, ground(at), local.y)
        };
        let built = lists.built.get_or_insert_with(|| {
            let flat = |x: f32, z: f32| place.at(Vec2::new(x, z)) - origin;
            lists.fences = vec![[flat(-BARRIER, 0.0), flat(BARRIER, 0.0)]];
            lists.fences.extend([-1.0, 1.0].map(|side| [flat(-START - 1.0, side * FENCE), flat(START + 1.0, side * FENCE)]));
            lists.fences.push([flat(-4.0, -7.6), flat(4.0, -7.6)]);
            put_up(place, own, luck, art, materials, stage, &spot)
        });

        let show = &mut lists.show;
        let moment = if light || show.rest <= 0.0 { show.step(dt, luck, champion) } else { None };
        if let (Some(moment), Some(sound)) = (moment, sound.as_mut()) {
            let middle = spot(0.0, 0.0) + Vec3::Y;
            match moment {
                Moment::Ready => sound.play_at(Sfx::Fanfare, middle),
                Moment::Hit { splinters, fell } => {
                    sound.play_at(if splinters { Sfx::Lance } else { Sfx::Clash }, middle);
                    sound.play_at(Sfx::Cheer, middle + Vec3::Y * 2.0);
                    if fell {
                        sound.play_at(Sfx::Slam, middle);
                    }
                }
            }
        }
        for (i, &pennant) in built.pennants.iter().enumerate() {
            let way = 0.8 + 0.35 * (show.t * 1.3 + i as f32).sin() + 0.14 * (show.t * 5.1 + i as f32 * 2.0).sin();
            stage.turn(pennant, Quat::from_rotation_y(way));
        }
        for (i, &splinter) in built.splinters.iter().enumerate() {
            let flying = show.splinters.get(i).filter(|_| light);
            stage.show(splinter, flying.is_some());
            if let Some((at, speed)) = flying {
                let on = spot(at.x, at.z);
                let spin = if *speed == Vec3::ZERO { i as f32 } else { show.t * (9.0 + i as f32) };
                stage.place(splinter, Transform::from_translation(on + Vec3::Y * at.y).with_rotation(Quat::from_euler(EulerRot::YXZ, i as f32, spin, 0.0)));
            }
        }
        let riding = light || show.rest <= 0.0;
        for (i, rider) in show.riders.iter().enumerate() {
            stage.show(built.cloths[i], riding);
            if built.worn[i] != Some(rider.who) {
                built.worn[i] = Some(rider.who);
                let mesh = stage.meshes.add(horse_cloth(colours_of(rider.who, own)).mesh());
                stage.commands.entity(built.cloths[i]).insert(Mesh3d(mesh));
            }
            if !riding {
                continue;
            }
            let at = track(rider.end, rider.gone);
            // The lance comes down as they near each other, and goes up again after.
            let level = smooth(START - 10.5, START - 2.0, rider.gone) * (1.0 - smooth(START + 1.0, START + 5.0, rider.gone));
            let look = Look { mounted: true, coat: [0x5a4030, 0x8d8578][i], tool: if rider.broken { tool::STUMP } else { tool::LANCE }, ..knight(rider.who, own) };
            let mut draw = Draw {
                at: spot(at.x, at.y),
                yaw: place.yaw(Vec2::from_angle(rider.yaw)),
                pose: Pose::Joust,
                phase: rider.phase,
                speed: rider.speed,
                look,
                scale: 1.0,
                swing: Some(level),
            };
            if let Some((from, since)) = rider.fell {
                draw.look = Look { riderless: true, ..look };
                crowd.people.push(fallen(rider, from, since, knight(rider.who, own), &place, &spot));
            }
            stage.place(built.cloths[i], horse_back(&draw));
            crowd.people.push(draw);
        }
        if !light {
            return;
        }
        let cheers = show.cheer;
        let mut watch = |i: u32, at: Vec3, to: f32, (look, scale): (Look, f32), sits: bool| {
            // (not all at once, and not all of them)
            let mine = cheers > 0.0 && dice(i, 8, show.bout) % 4 != 0 && cheers > (dice(i, 9, 1) % 10) as f32 * 0.09;
            let pose = if mine && !sits { Pose::Cheer } else if sits { Pose::Sit } else { Pose::Idle };
            crowd.people.push(Draw { at, yaw: to, pose, phase: show.t + i as f32 * 1.7, look, scale, ..default() });
        };
        for i in 0..many {
            let part = |k: u32| (dice(i, k, 5) & 0xffff) as f32 / 65535.0;
            let side = if i % 5 < 3 { 1.0 } else { -1.0 };
            let share = (i as f32 + 0.6 * part(1)) / many as f32;
            let x = if side > 0.0 { -13.0 + 26.0 * share } else { let x = -8.0 + 16.0 * share; x + 5.5 * x.signum() };
            let z = side * (FENCE + 0.7 + 1.5 * part(2));
            watch(i, spot(x, z), place.yaw(Vec2::new((part(3) - 0.5) * 0.7, -side)), watcher(i), false);
        }
        let floor = (0..5).map(|i| spot(-4.0 + 2.0 * i as f32, -7.6).y).fold(f32::MIN, f32::max) + STAND_HIGH;
        for i in 0..6 {
            let robe = GUESTS[(luck as usize + i as usize) % GUESTS.len()].1[0];
            let look = Look { body: robe, legs: robe, skin: 0xe8c4a0, hat: Some(if i % 2 == 0 { hat::CHAPERON } else { hat::COIF }), dress: i % 2 == 1, wear: if i % 2 == 0 { Wear::Cloak } else { Wear::Plain }, who: 40 + i as u8 * 7, ..default() };
            watch(100 + i, spot(-3.0 + 1.2 * i as f32, -7.6).with_y(floor), place.yaw(Vec2::Y), (look, 1.0), true);
        }
        // The herald stands at the fence with his staff.
        let herald = Look { body: own, legs: CREAM, skin: 0xd9a877, hat: Some(hat::CAP), tool: tool::STAFF, who: 11, ..default() };
        watch(200, spot(0.0, -FENCE + 0.7), place.yaw(Vec2::Y), (herald, 1.0), false);
    }

    /// Starts anew here.
    pub(crate) fn open(&mut self, place: Place, luck: u32) {
        self.place = Some(place);
        self.show.begin(luck);
    }

    pub(crate) fn is_open(&self) -> bool {
        self.place.is_some()
    }

    /// Puts everything up again, on ground that is drawn at another height now; the jousting goes on.
    pub(crate) fn again(&mut self, stage: &mut Stage) {
        for root in self.built.take().into_iter().flat_map(|built| built.roots) {
            stage.drop(root);
        }
    }

    /// Takes everything away.
    pub(crate) fn close(&mut self, stage: &mut Stage) {
        for root in self.built.take().into_iter().flat_map(|built| built.roots) {
            stage.drop(root);
        }
        *self = Self::default();
    }
}

/// Who was unhorsed: flies off backwards, sits there, gets up and walks to the fence and out.
fn fallen(rider: &Rider, from: Vec2, since: f32, look: Look, place: &Place, spot: &impl Fn(f32, f32) -> Vec3) -> Draw {
    const FLIGHT: f32 = 0.55;
    let back = rider.end;
    let share = (since / FLIGHT).min(1.0);
    let lands = from + Vec2::new(back * 1.7, -rider.end * 0.9);
    let walked = (since - STANDS).max(0.0) * WALK;
    let out = Vec2::new(back * (START + 6.0), -rider.end * 3.4);
    let way = (out - lands).normalize_or(Vec2::X);
    let at = from.lerp(lands, share) + way * walked.min(lands.distance(out));
    let high = if share < 1.0 { 0.9 * (1.0 - share) + 1.6 * share * (1.0 - share) } else { 0.0 };
    let walks = since > STANDS;
    let first = heading_yaw(Vec2::X * -back);
    let turn = ((heading_yaw(way) - first + PI).rem_euclid(TAU) - PI) * smooth(STANDS - 0.7, STANDS, since);
    Draw {
        at: spot(at.x, at.y) + Vec3::Y * high,
        yaw: place.yaw(Vec2::from_angle(first + turn)),
        pose: if walks { Pose::Walk } else if since > SITS { Pose::Idle } else { Pose::Sit },
        phase: if walks { walked * 4.4 } else { since },
        speed: if walks { WALK } else { 0.0 },
        look,
        scale: 1.0,
        swing: None,
    }
}

fn put_up(
    place: Place,
    own: u32,
    luck: u32,
    art: &FieldArt,
    materials: &mut Assets<StandardMaterial>,
    stage: &mut Stage,
    spot: &impl Fn(f32, f32) -> Vec3,
) -> Built {
    let mut hang = Vec::new();
    let made = stage.make(|piece| hang = build(piece, own, spot));
    let mut roots = vec![stage.shape(None, &made, art, Transform::IDENTITY)];
    let mut pennants = Vec::new();
    for (i, at) in hang.into_iter().enumerate() {
        let hex = if i % 2 == 0 { own } else { GUESTS[(luck as usize + i) % GUESTS.len()].1[0] };
        let cloth = Geo::triangles(&[[Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, -0.62, 0.0), Vec3::new(1.5, -0.31, 0.0)]], hex);
        let mesh = stage.meshes.add(cloth.mesh());
        let pennant = stage.part(None, &mesh, art.plain(), Transform::from_translation(at));
        roots.push(pennant);
        pennants.push(pennant);
    }
    for (i, (x, z)) in [(-21.0, -3.8), (-21.0, 3.8), (21.0, 3.8), (21.0, -3.8)].into_iter().enumerate() {
        let hex = if i == 0 { own } else { GUESTS[(luck as usize + i) % GUESTS.len()].1[0] };
        let dyed = art.dyed(colour(hex), materials);
        let to = Transform::from_translation(spot(x, z)).with_rotation(Quat::from_rotation_y(place.yaw(Vec2::X * -x.signum())));
        roots.push(stage.pavilion(art, &dyed, to));
    }
    let nothing = stage.meshes.add(Geo::boxed(Vec3::splat(0.001), 0, Vec3::ZERO).mesh());
    let cloths = [0, 1].map(|_| stage.part(None, &nothing, art.plain(), Transform::IDENTITY));
    let wood = stage.meshes.add(Geo::boxed(Vec3::new(0.035, 0.03, 0.34), 0xb08a58, Vec3::ZERO).mesh());
    let splinters: Vec<_> = (0..SPLINTERS).map(|_| stage.part(None, &wood, art.plain(), Transform::IDENTITY)).collect();
    roots.extend(cloths);
    roots.extend(&splinters);
    Built { roots, pennants, cloths, worn: [None; 2], splinters }
}

fn take_down(lists: &mut Lists, camps: &mut Camps, stage: &mut Stage) {
    lists.close(stage);
    if camps.lists.take().is_some() {
        camps.version += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_course_runs_along_the_barrier_and_round_its_end() {
        for end in [-1.0, 1.0] {
            assert_eq!(track(end, 0.0), Vec2::new(end * START, -end * LANE));
            // (where it ends the next one starts, from the other end)
            assert!(track(end, COURSE).distance(track(-end, 0.0)) < 1e-3);
            assert!(heading(end, COURSE).distance(heading(-end, 0.0)) < 1e-3);
            let steps = (COURSE * 10.0) as usize;
            for i in 0..steps {
                let (a, b) = (track(end, i as f32 * 0.1), track(end, (i + 1) as f32 * 0.1));
                assert!(a.distance(b) < 0.25, "{a} {b}");
                assert!(a.x.abs() > BARRIER + 0.6 || a.y.abs() > 1.0, "through the barrier at {a}");
                assert!(a.x.abs() < HALF.x && a.y.abs() < FENCE - 0.5, "out of the lists at {a}");
            }
        }
    }

    #[test]
    fn riders_meet_in_the_middle_and_one_falls_within_three_courses() {
        for luck in 0..12 {
            let mut show = Show::default();
            show.begin(luck);
            let (mut hits, mut falls, mut bouts) = (0, 0, show.bout);
            for _ in 0..(300 * 30) {
                if let Some(Moment::Hit { fell, .. }) = show.step(1.0 / 30.0, luck, None) {
                    hits += 1;
                    let [a, b] = show.riders.map(|rider| track(rider.end, rider.gone));
                    assert!(a.x.abs() < 1.0 && b.x.abs() < 1.0 && (a.y - b.y).abs() > 2.0, "{a} {b}");
                    assert!(show.riders.iter().all(|rider| rider.speed > 7.0), "at full gallop");
                    falls += u32::from(fell);
                }
                if show.bout != bouts {
                    bouts = show.bout;
                    assert_ne!(show.riders[0].who, show.riders[1].who, "nobody rides against themself");
                }
            }
            assert!(hits >= 12 && falls >= 4 && hits <= 3 * (falls + 1), "{hits} courses, {falls} falls");
        }
    }

    #[test]
    fn the_winner_of_the_day_wins_at_its_end() {
        for luck in 0..12 {
            for champion in [None, Some(3)] {
                let mut show = Show::default();
                show.begin(luck);
                let mut last = None;
                for i in 0..(400 * 30) {
                    let now = (i > 200 * 30).then_some(champion);
                    show.step(1.0 / 30.0, luck, now);
                    if let Some(lost) = show.riders.iter().position(|rider| rider.fell.is_some()) {
                        last = Some(show.riders[1 - lost].who);
                    }
                }
                assert_eq!(last, Some(champion), "{luck}");
            }
        }
    }

    #[test]
    fn the_cloth_of_a_horse_hangs_clear_of_the_ground() {
        let (low, high) = horse_cloth([0xff0000, 0xffffff]).bounds();
        assert!(low.y > 0.4 && high.y < 1.65 && high.x < 0.45, "{low} {high}");
    }
}
