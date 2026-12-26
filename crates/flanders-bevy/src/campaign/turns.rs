//! The computer lords play their turns on other threads. A turn is short, until something was built: then
//! the village works out its paths again, and the game stood still for a tenth of a second, with eight
//! villages every few seconds. A copy of the village plays the turn now, while the village itself can still
//! be looked at. Whoever changes the village in the meantime (`DerefMut`) makes that turn void, and it is
//! played again: so a turn always comes out as if it had been played on the spot.

use std::ops::{Deref, DerefMut};

use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use game_core::{World, ai::Ai};

/// The world of another village.
pub struct Town {
    world: World,
    turn: Option<Turn>,
}

enum Turn {
    Playing(Task<Played>),
    Done(Played),
}

/// A village after its turn, its lord, and what the lord asks for.
pub(super) struct Played {
    pub world: World,
    pub ai: Ai,
    pub request: Vec<i32>,
}

/// One tick of a village and its lord; a ruin has nobody who gives orders.
pub(super) fn play_turn(mut world: World, mut ai: Ai, ruin: bool) -> Played {
    world.step();
    world.take_events();
    let request = if ruin { Default::default() } else { ai.step(&mut world) };
    Played { world, ai, request }
}

impl From<World> for Town {
    fn from(world: World) -> Self {
        Self { world, turn: None }
    }
}

impl Deref for Town {
    type Target = World;

    fn deref(&self) -> &World {
        &self.world
    }
}

impl DerefMut for Town {
    fn deref_mut(&mut self) -> &mut World {
        self.turn = None;
        &mut self.world
    }
}

impl Town {
    /// Lets a copy of the village play its turn on another thread; without other threads it waits until it is asked for.
    pub(super) fn begin(&mut self, ai: &Ai, ruin: bool) {
        let Some(pool) = AsyncComputeTaskPool::try_get() else { return };
        let (world, ai) = (self.world.clone(), ai.clone());
        self.turn = Some(Turn::Playing(pool.spawn(async move {
            let played = play_turn(world, ai, ruin);
            // (what the game asks of a village where something was built)
            played.world.warm();
            played
        })));
    }

    /// Whether its turn is being played or was played.
    pub(super) fn has_begun(&self) -> bool {
        self.turn.is_some()
    }

    /// Whether its turn can be had without waiting.
    pub(super) fn is_ready(&mut self) -> bool {
        if let Some(Turn::Playing(task)) = &mut self.turn {
            let Some(played) = block_on(poll_once(task)) else { return false };
            self.turn = Some(Turn::Done(played));
        }
        self.turn.is_some() || AsyncComputeTaskPool::try_get().is_none()
    }

    /// The turn that was played on another thread, once it is done; none when it has to be played here.
    pub(super) fn played(&mut self) -> Option<Played> {
        match self.turn.take()? {
            Turn::Playing(task) => Some(block_on(task)),
            Turn::Done(played) => Some(played),
        }
    }
}
