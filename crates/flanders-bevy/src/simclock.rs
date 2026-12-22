//! The clock for everything that should stand still while the village is paused: birds, wildlife, doors, storms,
//! smoke and sparks, cloth and ragdolls, carts and travellers. It runs with the real frame time and stops when the
//! simulation is paused. The camera and the interface keep using the plain `Time`, so the view can still move.

use bevy::prelude::*;

use crate::session::Session;

#[derive(Resource, Default)]
pub(crate) struct SimClock {
    delta: f32,
    elapsed: f32,
}

impl SimClock {
    pub(crate) fn delta_secs(&self) -> f32 {
        self.delta
    }

    pub(crate) fn elapsed_secs(&self) -> f32 {
        self.elapsed
    }

    fn advance(&mut self, running: bool, frame: f32) {
        self.delta = if running { frame } else { 0.0 };
        self.elapsed += self.delta;
    }
}

pub(crate) struct SimClockPlugin;

impl Plugin for SimClockPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SimClock>().add_systems(First, advance);
    }
}

fn advance(time: Res<Time>, session: Option<NonSend<Session>>, mut clock: ResMut<SimClock>) {
    // Without a session (the menus) nothing is paused.
    let running = session.is_none_or(|session| session.is_running());
    clock.advance(running, time.delta_secs());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stands_still_while_paused() {
        let mut clock = SimClock::default();
        clock.advance(true, 0.5);
        clock.advance(false, 0.5);
        clock.advance(false, 0.5);
        assert_eq!((clock.delta_secs(), clock.elapsed_secs()), (0.0, 0.5));
        clock.advance(true, 0.25);
        assert_eq!(clock.elapsed_secs(), 0.75);
    }
}
