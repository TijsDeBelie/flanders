//! The villagers' ways, planned on a thread of their own (web/src/walkrouter.ts and walk-route.worker.ts).
//!
//! Finding one can take a tenth of a second in a big village, and whenever people set out the game used to wait for each.
//! They only change how the village looks, never the game itself, so they are planned on a copy of it, which is renewed
//! when its layout changes.

use std::{
    collections::HashSet,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};

use bevy::{platform::collections::HashMap, prelude::*};
use game_core::World;

/// How long the copy may lag behind the village before it is renewed, in seconds.
const RENEW: f32 = 1.5;
const KEPT: usize = 2048;

/// Where from and where to.
type Walk = [u32; 4];
/// A dry way, or none.
pub(crate) type Way = Option<Vec<Vec2>>;

enum Order {
    Village(Vec<u8>),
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
            self.send(Order::Village(world.snapshot()));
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
        let mut village: Option<World> = None;
        while let Ok(order) = inbox.recv() {
            match order {
                Order::Village(bytes) => {
                    village = game_core::world_restore(&bytes);
                    // The first search maps the whole land: before anybody asks.
                    if let Some(village) = &village {
                        let (x, y) = (village.origin_x() as f32, village.origin_y() as f32);
                        village.walk_route(x, y, x + 4.0, y + 4.0);
                    }
                }
                Order::Plan(copy, walk) => {
                    if copy != latest.load(Ordering::Relaxed) {
                        continue;
                    }
                    let [x0, y0, x1, y1] = walk.map(f32::from_bits);
                    let way = village
                        .as_ref()
                        .and_then(|village| plan(village, Vec2::new(x0, y0), Vec2::new(x1, y1)));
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

/// A dry walk from `start` to `goal` over the core's walking network, or none.
fn plan(world: &World, start: Vec2, goal: Vec2) -> Way {
    let flat = world.walk_route(start.x, start.y, goal.x, goal.y);
    if flat.len() < 3 || flat[0] != 1.0 {
        return None;
    }
    let mut route = vec![start];
    route.extend(flat[1..].chunks_exact(2).map(|p| Vec2::new(p[0], p[1])));
    Some(route)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(way, plan(&world, start, goal));
        assert!(routes.asked.is_empty());
    }
}
