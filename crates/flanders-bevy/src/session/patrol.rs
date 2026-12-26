//! Armies that walk along the border of the player's land until they get another order. To the rules every leg is a
//! march like any other, so the same happens on every computer; where the next one leads is decided here.

use bevy::math::Vec2;
use serde_json::json;

use super::Session;
use crate::{news::Tone, territories};

/// How many points of the border (12 m apart) one leg goes on.
const LEG: usize = 7;
/// An army that marches further than this from the end of its leg was sent somewhere else.
const ASTRAY: f32 = 20.0;
/// How many ticks pass before the next place is tried when there was no way to one.
const PAUSE: u64 = 4;

/// An army on patrol: where its present leg ends, and how many places in a row it could not walk to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Patrol {
    pub army: u32,
    pub to: Vec2,
    pub missed: usize,
}

/// Where a patrol that was at `from` goes next, and how many legs there are all round.
fn onward(border: &[Vec<Vec2>], from: Vec2) -> Option<(Vec2, usize)> {
    let near = |line: &[Vec2]| {
        let far = line.iter().map(|at| at.distance_squared(from)).enumerate();
        far.min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0, f32::MAX))
    };
    let line = border.iter().min_by(|a, b| near(a).1.total_cmp(&near(b).1)).filter(|line| !line.is_empty())?;
    let (start, far) = near(line);
    // (somebody who comes from elsewhere goes to the border first)
    let on = if far < 1.0 { LEG } else { 0 };
    Some((line[(start + on) % line.len()], line.len() / LEG))
}

impl Session {
    /// Is this army walking along the border?
    pub(crate) fn is_on_patrol(&self, army: u32) -> bool {
        self.patrols.iter().any(|patrol| patrol.army == army)
    }

    /// The army leaves whatever it was sent to do.
    pub(super) fn forget_errands(&mut self, army: u32) {
        self.visits.retain(|(id, _)| *id != army);
        self.patrols.retain(|patrol| patrol.army != army);
    }

    /// Sends a patrol on to the next place. Where it cannot walk there, that place is passed over and the next one is
    /// tried a little later: looking for a way that does not exist takes long. Nothing when it has tried all round.
    fn next_leg(&mut self, Patrol { army, to, missed }: Patrol) -> Option<Patrol> {
        if self.border_cells.is_empty() {
            self.border_cells = territories::patrol_cells(self.world.map_seed());
        }
        let (to, legs) = onward(&territories::patrol_lines(self, &self.border_cells), to)?;
        let at = super::army_position(&self.world, army)?;
        // (no boats and no new bridges for a walk along the border, and no long way round)
        let walks = self.world.walk_length(army, to.x, to.y).is_some_and(|far| far < at.distance(to) * 2.5 + 80.0);
        if walks && self.world.det_march(army, to.x, to.y, false, 0.0, 0.0) == 0 {
            self.record(json!({"op":"march","idx":army,"x":to.x,"y":to.y}));
            return Some(Patrol { army, to, missed: 0 });
        }
        (missed < legs).then_some(Patrol { army, to, missed: missed + 1 })
    }

    /// Sends an army to walk along the border.
    pub(super) fn patrol(&mut self, army: u32) -> &'static str {
        let Some((at, men)) = super::army_position(&self.world, army).zip(self.army_units(army)) else {
            return "Select an army first";
        };
        self.forget_errands(army);
        let Some(patrol) = self.next_leg(Patrol { army, to: at, missed: 0 }) else {
            return "The army finds no way along the border";
        };
        self.patrols.push(patrol);
        if men.iter().sum::<u32>() < game_core::shires::WATCHMEN {
            "The army patrols the border, but with fewer than 8 soldiers nobody takes notice"
        } else {
            "The army patrols the border until it gets another order"
        }
    }

    /// Armies on patrol that have come to the end of a leg go on; those with another order are left to it.
    pub(super) fn check_patrols(&mut self) {
        if self.patrols.is_empty() {
            return;
        }
        let armies = self.world.det_flat();
        for patrol in std::mem::take(&mut self.patrols) {
            let Patrol { army, to, missed } = patrol;
            let Some(state) = armies.chunks_exact(17).find(|row| row[0] as u32 == army).map(|row| row[8] as u8) else {
                continue;
            };
            match state {
                // waiting, arrived, or stuck
                0 | 5 | 9 if missed == 0 || self.world.tick().is_multiple_of(PAUSE) => match self.next_leg(patrol) {
                    Some(patrol) => self.patrols.push(patrol),
                    None => self.report(format!("Army {army} finds no way on along the border and waits for orders."), Tone::Info),
                },
                // about to try again, or in a fight
                0 | 5 | 8 | 9 => self.patrols.push(patrol),
                // going home
                7 => {}
                _ => {
                    let path = self.world.det_path(army);
                    if path.chunks_exact(3).last().is_none_or(|end| to.distance(Vec2::new(end[0], end[1])) < ASTRAY) {
                        self.patrols.push(patrol);
                    }
                }
            }
        }
    }
}
