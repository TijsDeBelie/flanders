//! The villagers' ways, planned on a thread of their own (web/src/walkrouter.ts and walk-route.worker.ts).
//!
//! Finding one can take a tenth of a second in a big village, and whenever people set out the game used to wait for each.
//! They only change how the village looks, never the game itself, so they are planned on a copy of it, which is renewed
//! when its layout changes.

use std::{
    collections::{HashSet, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};

use bevy::{platform::collections::HashMap, prelude::*};
use game_core::World;

use crate::barriers::Barriers;

/// How long the copy may lag behind the village before it is renewed, in seconds.
const RENEW: f32 = 1.5;
const KEPT: usize = 2048;

/// Where from and where to.
type Walk = [u32; 4];
/// A dry way, or none.
pub(crate) type Way = Option<Vec<Vec2>>;

enum Order {
    Village(Box<World>),
    Plan(u32, Walk),
}

struct Planner {
    orders: Sender<Order>,
    answers: Mutex<Receiver<(u32, Walk, Way)>>,
}

#[derive(Default)]
pub(crate) struct Routes {
    planner: Option<Planner>,
    /// Which copy of the village is the last one sent: what was asked about an earlier one is not planned any more.
    copy: Arc<AtomicU32>,
    layout: Option<u64>,
    age: f32,
    known: HashMap<Walk, Way>,
    asked: HashSet<Walk>,
}

impl Routes {
    /// Takes the answers in and keeps the copy up to date.
    pub(crate) fn update(&mut self, world: &World, dt: f32) {
        self.age += dt;
        let layout = world.march_revision();
        if self.layout != Some(layout) && (self.layout.is_none() || self.age > RENEW) {
            self.layout = Some(layout);
            self.age = 0.0;
            self.known.clear();
            self.asked.clear();
            self.copy.fetch_add(1, Ordering::Relaxed);
            self.send(Order::Village(Box::new(world.clone())));
        }
        let Some(planner) = &self.planner else { return };
        let Ok(answers) = planner.answers.lock() else { return };
        for (copy, walk, way) in answers.try_iter() {
            if copy != self.copy.load(Ordering::Relaxed) {
                continue;
            }
            self.asked.remove(&walk);
            if self.known.len() >= KEPT {
                self.known.clear();
            }
            self.known.insert(walk, way);
        }
    }

    /// Which village the ways are planned in: another number after something was built.
    pub(crate) fn layout(&self) -> Option<u64> {
        self.layout
    }

    /// The way from `start` to `goal`; nothing while it is being planned: ask again in a later frame.
    pub(crate) fn get(&mut self, start: Vec2, goal: Vec2) -> Option<Way> {
        let walk = [start.x, start.y, goal.x, goal.y].map(f32::to_bits);
        if let Some(way) = self.known.get(&walk) {
            return Some(way.clone());
        }
        if self.asked.insert(walk) {
            self.send(Order::Plan(self.copy.load(Ordering::Relaxed), walk));
        }
        None
    }

    fn send(&mut self, order: Order) {
        let copy = &self.copy;
        let planner = self.planner.get_or_insert_with(|| start(copy.clone()));
        if planner.orders.send(order).is_err() {
            // The thread is gone: begin again with a fresh copy.
            self.planner = None;
            self.layout = None;
            self.asked.clear();
        }
    }
}

fn start(latest: Arc<AtomicU32>) -> Planner {
    let (orders, inbox) = channel();
    let (outbox, answers) = channel();
    thread::spawn(move || {
        let mut village: Option<Paths> = None;
        while let Ok(order) = inbox.recv() {
            match order {
                Order::Village(copy) => {
                    // The first search maps the whole land: before anybody asks.
                    let (x, y) = (copy.origin_x() as f32, copy.origin_y() as f32);
                    copy.walk_route(x, y, x + 4.0, y + 4.0);
                    village = Some(Paths::new(*copy));
                }
                Order::Plan(copy, walk) => {
                    if copy != latest.load(Ordering::Relaxed) {
                        continue;
                    }
                    let [x0, y0, x1, y1] = walk.map(f32::from_bits);
                    let way = village
                        .as_mut()
                        .and_then(|village| village.plan(Vec2::new(x0, y0), Vec2::new(x1, y1)));
                    if outbox.send((copy, walk, way)).is_err() {
                        return;
                    }
                }
            }
        }
    });
    Planner {
        orders,
        answers: Mutex::new(answers),
    }
}

/// How far somebody looks for a way out between the houses, and how fine, in metres.
const AROUND: i32 = 16;
const FINE: f32 = 0.5;
/// How many places are tried before they give up: on land without a bridge there is none, and the others wait.
const TRIES: usize = 80;

/// A village, and how to walk through it.
pub(crate) struct Paths {
    world: World,
    /// Its buildings and walls as wide as they are drawn. The core keeps a wide circle free round each, so between
    /// houses that stand close together it sees no way where there is an alley.
    shapes: Option<Barriers>,
    /// A place from where most of the village can be reached.
    middle: Option<Option<Vec2>>,
    /// How to get from a spot to where the core knows the way.
    exits: HashMap<[u32; 2], Way>,
}

impl Paths {
    pub(crate) fn new(world: World) -> Self {
        Self { world, shapes: None, middle: None, exits: HashMap::new() }
    }

    /// A dry walk from `start` to `goal`, or none.
    pub(crate) fn plan(&mut self, start: Vec2, goal: Vec2) -> Way {
        if let Some(way) = self.walk(start, goal) {
            return Some(std::iter::once(start).chain(way).collect());
        }
        // A door in a yard between houses, or something was built where they stand: first out of there.
        let (mut out, back) = (self.exit(start)?, self.exit(goal)?);
        let (from, to) = (*out.last()?, *back.last()?);
        let middle = self.middle()?;
        // (both are connected with the middle, so if all else fails they go by there)
        out.extend(self.walk(from, to).or_else(|| {
            let mut way = self.walk(from, middle)?;
            way.extend(self.walk(middle, to)?);
            Some(way)
        })?);
        out.extend(back.into_iter().rev().skip(1));
        // (nobody goes to stand in something: they stop beside it)
        while let [.., _, last] = out[..]
            && self.shapes.as_ref().is_some_and(|shapes| shapes.block(last, 0.0))
        {
            out.pop();
        }
        Some(out)
    }

    /// The core's own way, without where it starts.
    fn walk(&self, from: Vec2, to: Vec2) -> Way {
        let flat = self.world.walk_route(from.x, from.y, to.x, to.y);
        (flat.len() >= 3 && flat[0] == 1.0)
            .then(|| flat[1..].chunks_exact(2).map(|p| Vec2::new(p[0], p[1])).collect())
    }

    /// Whether the core knows a way there and back: beside a wall it may know only one of the two.
    fn joined(&self, a: Vec2, b: Vec2) -> bool {
        self.walk(a, b).is_some() && self.walk(b, a).is_some()
    }

    fn free(&self, at: Vec2) -> bool {
        !self.world.member_blocked(at.x, at.y, 0)
    }

    /// Somewhere round the hall from where one gets out on most sides.
    fn middle(&mut self) -> Option<Vec2> {
        if let Some(known) = self.middle {
            return known;
        }
        let hall = Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32);
        let round = |far: f32, turn: f32| hall + Vec2::from_angle(turn) * far;
        let sides: Vec<Vec2> = (0..12).map(|i| round(34.0 + i as f32, i as f32 * 0.55)).filter(|&at| self.free(at)).take(6).collect();
        let found = (0..32)
            .map(|i| round(8.0 + i as f32 * 0.4, i as f32 * 2.4))
            .filter(|&at| self.free(at))
            .find(|&at| sides.iter().filter(|&&side| self.walk(at, side).is_some()).count() * 2 >= sides.len().max(1));
        self.middle = Some(found);
        found
    }

    /// The way from here to the nearest place that is connected with the rest of the village, between what is drawn.
    fn exit(&mut self, at: Vec2) -> Way {
        let key = at.to_array().map(f32::to_bits);
        if let Some(known) = self.exits.get(&key) {
            return known.clone();
        }
        let way = self.look_for_exit(at);
        if self.exits.len() >= KEPT {
            self.exits.clear();
        }
        self.exits.insert(key, way.clone());
        way
    }

    fn look_for_exit(&mut self, at: Vec2) -> Way {
        let middle = self.middle()?;
        if self.free(at) && self.joined(at, middle) {
            return Some(vec![at]);
        }
        let shapes = self.shapes.take().unwrap_or_else(|| {
            let mut shapes = Barriers::default();
            shapes.add_village(&self.world, Vec2::ZERO);
            shapes
        });
        let way = self.squeeze(&shapes, at, middle);
        self.shapes = Some(shapes);
        way
    }

    fn squeeze(&self, shapes: &Barriers, at: Vec2, middle: Vec2) -> Way {
        let place = |cell: IVec2| at + cell.as_vec2() * FINE;
        let reach = (AROUND as f32 / FINE) as i32;
        let dry = |at: Vec2| self.world.height_at(at.x, at.y) >= self.world.walk_water_level(at.x, at.y) + 0.2;
        // (who stands in something may walk out of it)
        let inside = shapes.block(at, 0.2);
        let mut from = HashMap::new();
        from.insert(IVec2::ZERO, IVec2::ZERO);
        let mut next = VecDeque::from([(IVec2::ZERO, inside)]);
        let mut tried: Vec<Vec2> = Vec::new();
        while let Some((cell, inside)) = next.pop_front() {
            let here = place(cell);
            if !inside && self.free(here) && tried.iter().all(|other| other.distance_squared(here) > 1.2 * 1.2) {
                if self.joined(here, middle) {
                    let mut way = vec![here];
                    let mut cell = cell;
                    while cell != IVec2::ZERO {
                        cell = from[&cell];
                        way.push(place(cell));
                    }
                    way.reverse();
                    return Some(straighten(shapes, way));
                }
                tried.push(here);
                if tried.len() == TRIES {
                    return None;
                }
            }
            for step in [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y, IVec2::ONE, IVec2::NEG_ONE, IVec2::new(1, -1), IVec2::new(-1, 1)] {
                let to = cell + step;
                let blocked = shapes.block(place(to), 0.2);
                if to.abs().max_element() > reach || from.contains_key(&to) || (blocked && !inside) || !dry(place(to)) {
                    continue;
                }
                from.insert(to, cell);
                next.push_back((to, blocked));
            }
        }
        None
    }
}

/// The same way without the corners that are not needed.
fn straighten(shapes: &Barriers, way: Vec<Vec2>) -> Vec<Vec2> {
    let clear = |a: Vec2, b: Vec2| {
        let steps = (a.distance(b) / 0.25).ceil().max(1.0) as u32;
        (0..=steps).all(|i| !shapes.block(a.lerp(b, i as f32 / steps as f32), 0.2))
    };
    let mut straight = vec![way[0]];
    let mut last = 0;
    while last + 1 < way.len() {
        let next = (last + 1..way.len()).rev().find(|&next| clear(way[last], way[next])).unwrap_or(last + 1);
        straight.push(way[next]);
        last = next;
    }
    straight
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_stands_in_something_that_was_built_there_walks_out_of_it() {
        let mut world = World::new(1337, 0, 0);
        world.flatten(40, 5.0);
        let hall = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
        let mut paths = Paths::new(world);
        let (inside, outside) = (hall + Vec2::new(0.5, 0.2), hall + Vec2::new(24.0, 6.0));
        assert!(!paths.free(inside) && paths.free(outside));
        let way = paths.plan(inside, outside).expect("a way out");
        assert_eq!((way[0], *way.last().unwrap()), (inside, outside));
        assert!(paths.free(way[way.len() - 2]));
        let back = paths.plan(outside, inside).expect("a way to its side");
        assert!(back.len() >= 2 && paths.free(*back.last().unwrap()));
    }

    #[test]
    fn a_door_in_a_yard_between_houses_has_a_way_out_through_the_alley() {
        let mut world = World::new(1337, 0, 0);
        world.flatten(60, 5.0);
        let hall = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
        // Eight houses round a yard, with alleys that the core finds too narrow.
        let yard = Vec2::new(26.0, 0.0);
        for (x, y) in [(-6, -6), (0, -6), (6, -6), (6, 0), (6, 6), (0, 6), (-6, 6), (-6, 0)] {
            assert!(world.place(0, yard.x as i32 + x, yard.y as i32 + y, 0) >= 0, "a house at {x} {y}");
        }
        let (door, away) = (hall + yard, hall + Vec2::new(-24.0, 6.0));
        let mut paths = Paths::new(world);
        assert!(paths.walk(door, away).is_none(), "for the core the yard is closed");
        let way = paths.plan(door, away).expect("a way out between the houses");
        let mut shapes = Barriers::default();
        shapes.add_village(&paths.world, Vec2::ZERO);
        for leg in way.windows(2) {
            for i in 0..=20 {
                assert!(!shapes.block(leg[0].lerp(leg[1], i as f32 / 20.0), 0.0), "not through a house: {leg:?}");
            }
        }
        let back = paths.plan(away, door).expect("and a way back in");
        assert_eq!((back[0], *back.last().unwrap()), (away, door));
    }

    #[test]
    fn a_way_is_planned_aside_and_is_the_one_the_village_would_give() {
        let mut world = World::new(1337, 0, 0);
        world.flatten(18, 5.0);
        let middle = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
        let (start, goal) = (middle + Vec2::new(6.0, 1.0), middle + Vec2::new(-8.0, 9.0));
        let mut routes = Routes::default();
        routes.update(&world, 0.0);
        assert_eq!(routes.get(start, goal), None);
        let mut way = None;
        for _ in 0..6000 {
            routes.update(&world, 0.01);
            way = routes.get(start, goal);
            if way.is_some() {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(5));
        }
        let way = way.expect("an answer within half a minute");
        assert!(way.is_some());
        assert_eq!(way, Paths::new(world).plan(start, goal));
        assert!(routes.asked.is_empty());
    }
}
