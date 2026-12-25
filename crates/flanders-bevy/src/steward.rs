//! The village while you are away (web/src/steward.ts `VillageWatch`): when the window loses
//! focus, or nobody has touched the game for two minutes, the village either waits for you or the
//! steward keeps it going at normal speed for up to one village day, stopping for trouble. When
//! you are back after a while, the steward says what happened and the clock waits until you
//! resume it. With friends in the room the village goes on while you look elsewhere, for they are
//! waiting: it stops after five minutes, and goes on by itself when you are back.

use bevy::{
    input::{keyboard::KeyboardInput, mouse::MouseButtonInput},
    prelude::*,
    window::PrimaryWindow,
};

use crate::session::Session;

/// Nobody touching the game this long counts as away (steward.ts `IDLE_MS`).
const IDLE: f64 = 120.0;
/// The same with others in the room, where leaving the window does not count by itself.
const IDLE_TOGETHER: f64 = 300.0;
/// Away this long, the player reviews before the clock goes on (`REVIEW_AFTER_MS`).
const REVIEW_AFTER: f64 = 30.0;
/// The steward's longest shift: one village day.
const SHIFT: u64 = game_core::DAY;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Mode {
    /// The village waits for your return.
    #[default]
    Pause,
    /// The steward keeps routine work going.
    Steward,
}

/// Why the steward stopped: a crisis (its bit in `steward_status`) or the end of the shift.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stop {
    Crisis(u8),
    Shift,
}

#[derive(Clone, Copy, Debug)]
struct Shift {
    since: f64,
    idle: bool,
    start_tick: u64,
    ticks: u64,
    stop: Option<Stop>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Report {
    ticks: u64,
    stop: Option<Stop>,
}

#[derive(Resource, Default)]
pub(crate) struct Watch {
    pub(crate) mode: Mode,
    shift: Option<Shift>,
    review: Option<Report>,
    touched_at: f64,
    /// The clock was stopped by the watch (and goes on again when the player is back).
    held: bool,
}

impl Watch {
    #[cfg(test)]
    fn away(&self) -> bool {
        self.shift.is_some()
    }

    fn working(&self) -> bool {
        self.shift.is_some_and(|s| s.stop.is_none())
            && self.review.is_none()
            && self.mode == Mode::Steward
    }

    fn observe(&mut self, now: f64, hidden: bool, company: bool, tick: u64) {
        let untouched = now - self.touched_at;
        let gone = if company { untouched >= IDLE_TOGETHER } else { hidden || untouched >= IDLE };
        if self.shift.is_none() && gone {
            self.shift = Some(Shift {
                since: now,
                idle: !hidden,
                start_tick: tick,
                ticks: 0,
                stop: None,
            });
        }
    }

    /// A human is back: keep the clock held while they review a long absence or an urgent stop.
    fn present(&mut self, now: f64) {
        self.touched_at = now;
        if let Some(shift) = self.shift.take()
            && (shift.idle || shift.stop.is_some() || now - shift.since >= REVIEW_AFTER)
        {
            let before = self.review;
            self.review = Some(Report {
                ticks: before.map_or(0, |r| r.ticks) + shift.ticks,
                stop: shift.stop.or(before.and_then(|r| r.stop)),
            });
        }
    }

    /// The line the Village pane shows while a report waits.
    pub(crate) fn report_line(&self) -> Option<String> {
        let report = self.review?;
        let hours = report.ticks as f64 * 24.0 / SHIFT as f64;
        let mut line = if hours >= 1.0 {
            format!(
                "Welcome back. The steward oversaw {} village hours.",
                hours.round()
            )
        } else if report.ticks > 0 {
            "Welcome back. The steward oversaw a short shift.".to_string()
        } else {
            "Welcome back. The village clock stopped while you were away.".to_string()
        };
        match report.stop {
            Some(Stop::Shift) => line.push_str(" The steward finished a full day on watch."),
            Some(Stop::Crisis(bit)) => {
                if let Some(why) = crate::village_report::risks(1 << bit).first() {
                    line.push(' ');
                    line.push_str(why);
                }
            }
            None => {}
        }
        line.push_str(" Resume the village when you are ready.");
        Some(line)
    }

    /// What the mode means, as the browser's `watch-policy`.
    pub(crate) fn policy(&self) -> &'static str {
        match self.mode {
            Mode::Pause => {
                "While you are away the village waits for your return. Battles already underway finish at normal speed."
            }
            Mode::Steward => {
                "While you are away routine work continues at normal speed for up to one village day. The steward stops for trouble or decisions."
            }
        }
    }
}

pub(crate) struct StewardPlugin;

impl Plugin for StewardPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Watch>().add_systems(Update, watch);
    }
}

#[allow(clippy::too_many_arguments)]
fn watch(
    time: Res<Time<Real>>,
    session: Option<NonSendMut<Session>>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    benchmark: Option<Res<crate::camera::Benchmark>>,
    together: Res<crate::together::Together>,
    mut keys: MessageReader<KeyboardInput>,
    mut buttons: MessageReader<MouseButtonInput>,
    mut moved: MessageReader<CursorMoved>,
    mut clock: ResMut<Time<Fixed>>,
    mut watch: ResMut<Watch>,
) {
    let touched = keys.read().count() + buttons.read().count() + moved.read().count() > 0;
    // captures and benchmarks run unwatched
    let (Some(mut session), Some(window)) = (session, window) else {
        return;
    };
    if benchmark.is_some() || !session.is_village() {
        return;
    }
    let now = time.elapsed_secs_f64();
    let tick = session.world().tick();
    let hidden = !window.focused;
    let company = together.company() > 0;
    let battle = session.world().battle_active();
    if touched && !hidden {
        let held = watch.held;
        watch.present(now);
        if company {
            watch.review = None;
        }
        if watch.review.is_none() && held {
            watch.held = false;
            session.set_running(true);
        }
    } else {
        watch.observe(now, hidden, company, tick);
    }
    // A report waits until the clock is set going again (Resume village, Space, a speed button).
    if watch.review.is_some() {
        if !watch.held {
            if session.is_running() && !battle {
                session.set_running(false);
            }
            watch.held = true;
        } else if session.is_running() {
            watch.review = None;
            watch.held = false;
        }
        return;
    }
    let Some(mut shift) = watch.shift else {
        return;
    };
    if battle {
        // a battle already underway goes on at normal speed
        return;
    }
    if watch.mode == Mode::Steward && shift.stop.is_none() {
        shift.ticks = tick.saturating_sub(shift.start_tick);
        let flags = session
            .world()
            .steward_status()
            .first()
            .copied()
            .unwrap_or(0);
        shift.stop = (0..7)
            .find(|bit| flags & (1 << bit) != 0)
            .map(|bit| Stop::Crisis(bit as u8))
            .or((shift.ticks >= SHIFT).then_some(Stop::Shift));
        watch.shift = Some(shift);
    }
    if watch.working() {
        if session.is_running()
            && clock.timestep().as_secs_f64() < 1.0 / crate::session::TICKS_PER_SECOND - 1e-9
        {
            session.set_speed(1, &mut clock);
        }
    } else if session.is_running() {
        session.set_running(false);
        watch.held = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_absence_waits_for_review() {
        let mut watch = Watch::default();
        watch.present(0.0);
        watch.observe(10.0, true, false, 100);
        assert!(watch.away());
        watch.present(20.0);
        assert!(watch.review.is_none(), "a short absence needs no review");
        watch.observe(30.0, true, false, 100);
        watch.present(80.0);
        assert!(watch.review.is_some(), "away 50 s: the steward reports");
        assert!(watch.report_line().unwrap().contains("clock stopped"));
    }

    #[test]
    fn friends_do_not_wait_for_somebody_who_looks_elsewhere() {
        let mut watch = Watch::default();
        watch.present(0.0);
        watch.observe(10.0, true, true, 0);
        watch.observe(200.0, false, true, 0);
        assert!(!watch.away());
        watch.observe(301.0, true, true, 0);
        assert!(watch.away());
    }

    #[test]
    fn idleness_counts_as_away() {
        let mut watch = Watch::default();
        watch.present(0.0);
        watch.observe(60.0, false, false, 0);
        assert!(!watch.away());
        watch.observe(130.0, false, false, 0);
        assert!(watch.away());
        watch.mode = Mode::Steward;
        assert!(watch.working());
        watch.shift.as_mut().unwrap().ticks = SHIFT;
        watch.shift.as_mut().unwrap().stop = Some(Stop::Shift);
        assert!(!watch.working());
        watch.present(140.0);
        let line = watch.report_line().unwrap();
        assert!(
            line.contains("24 village hours") && line.contains("full day"),
            "{line}"
        );
    }
}
