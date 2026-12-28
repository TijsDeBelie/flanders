//! One's own body, as far as one can see it: whoever looks down sees their chest, arms and legs, and their shadow on the
//! ground. The head is where the eyes are, so that is left out (figure.rs).

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use super::{CloseCamera, View};
use crate::figure::{Crowd, Draw, Look, Pose, hat};

/// The middle of the body is this far behind the eyes: far enough to see past the chest, and not into the empty collar.
const BEHIND: f32 = 0.30;
/// Below this one stands still.
const STILL: f32 = 0.25;

/// Whoever walks about or rides is always the same person.
pub(super) fn me() -> Look {
    Look { body: 0x7c2b2b, legs: 0x3a3230, skin: 0xe0b48c, hat: Some(hat::CAP), wear: crate::wardrobe::Wear::Cloak, who: 14, ..default() }
}

/// The body of who sits on a horse, from the figure of the two together.
pub(super) fn seated(rider: Draw) -> Draw {
    Draw { at: rider.at - Vec3::new(rider.yaw.sin(), 0.0, rider.yaw.cos()) * super::riding::SEAT_BACK - Vec3::Y * 0.06, look: seen(rider.look), ..rider }
}

/// (the collar of the cloak would stand before the eyes)
fn seen(look: Look) -> Look {
    Look { wear: crate::wardrobe::Wear::Plain, headless: true, ..look }
}

/// How the body goes: which way it looks, how fast it walks and how far its legs are in their stride.
#[derive(Default)]
pub(super) struct Gait {
    last: Option<Vec2>,
    yaw: f32,
    pace: f32,
    phase: f32,
}

impl Gait {
    /// Goes on to `here` in `dt` seconds, with the eyes turned to `gaze` (an angle round the vertical).
    fn go(&mut self, here: Vec2, gaze: f32, dt: f32) {
        let gone = here - self.last.replace(here).unwrap_or(here);
        let far = gone.length();
        let turn = (gaze - self.yaw + PI).rem_euclid(TAU) - PI;
        // (a jump is no step: the walk begins, or a boat has put somebody down)
        if far > 1.0 || dt <= 0.0 {
            (self.yaw, self.pace) = (gaze, 0.0);
            return;
        }
        // the body turns along with the head, at once while it walks and else a little later
        let quick = if self.pace > STILL { 16.0 } else { 9.0 };
        self.yaw += turn * (1.0 - (-quick * dt).exp());
        let ahead = Vec2::new(gaze.sin(), gaze.cos());
        let back = if gone.dot(ahead) < -0.3 * far { -1.0 } else { 1.0 };
        self.pace += (far / dt - self.pace) * (1.0 - (-14.0 * dt).exp());
        self.phase = (self.phase + back * PI * far / (0.55 + 0.13 * self.pace)).rem_euclid(TAU * 64.0);
    }
}

pub(super) fn draw(close: Res<CloseCamera>, time: Res<Time>, mut crowd: ResMut<Crowd>, mut gait: Local<Gait>) {
    // (from the camera that glides down one would see somebody without a head)
    let there = close.view == View::Walk && !close.riding.on && !close.shooting.on && !close.arriving && close.glide.as_ref().is_none_or(super::Glide::lands);
    if !there {
        *gait = Gait::default();
        return;
    }
    // Which way the eyes look, as `Draw::yaw`. On a ship only one's own steps count, and one turns along with her.
    let gaze = close.yaw + PI;
    let here = close.on_deck().map_or(close.floor.xz(), |deck| deck.xz());
    gait.go(here, gaze, time.delta_secs().min(0.1));
    let walks = gait.pace > STILL;
    crowd.own = Some(Draw {
        at: close.floor - Vec3::new(gaze.sin(), 0.0, gaze.cos()) * BEHIND,
        yaw: gait.yaw,
        pose: if walks { Pose::Walk } else { Pose::Idle },
        phase: if walks { gait.phase } else { time.elapsed_secs() },
        speed: if walks { gait.pace } else { 0.0 },
        look: seen(me()),
        scale: 1.0,
        swing: None,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_legs_go_as_fast_as_the_ground_and_backwards_when_one_steps_back() {
        const DT: f32 = 1.0 / 60.0;
        let mut gait = Gait::default();
        let mut at = Vec2::new(40.0, 3.0);
        for _ in 0..120 {
            at += Vec2::Y * 2.8 * DT;
            gait.go(at, 0.0, DT);
        }
        assert!((gait.pace - 2.8).abs() < 0.05, "{}", gait.pace);
        // (two steps of nearly a metre each second and a half)
        let before = gait.phase;
        gait.go(at + Vec2::Y * 0.1, 0.0, DT);
        assert!(gait.phase > before);
        let before = gait.phase;
        gait.go(at, 0.0, DT);
        assert!(gait.phase < before, "backwards");
        // put down elsewhere it stands still, and the body looks where the eyes look
        gait.go(Vec2::new(-300.0, 0.0), 2.0, DT);
        assert_eq!((gait.pace, gait.yaw), (0.0, 2.0));
    }
}
