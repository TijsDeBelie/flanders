//! A picture that the graphics card refuses costs that picture, not the game.
//!
//! Bevy ends the game at the first drawing error. One in passing leaves out one picture and is over. When they keep
//! coming it is mostly a setting that this card cannot draw, and as settings are kept, the game would end again at
//! every start: so it goes back to safe ones. Only when these do not help either, or the card itself is gone (its driver
//! stopped, or was replaced), is there nothing left but to stop: then the game starts again in the same village.

use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use bevy::{
    app::AppExit,
    prelude::*,
    render::error_handler::{ErrorType, RenderErrorHandler, RenderErrorPolicy},
};

use crate::{
    graphics::{Quality, QualityTransition},
    news::Tone,
    renderer_options::RendererOptions,
    session::Session,
};

pub(crate) struct RefusedPicturePlugin;

impl Plugin for RefusedPicturePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Refused>()
            .add_systems(Update, remember)
            .insert_resource(RenderErrorHandler(|error, game, _| {
                if matches!(error.ty, ErrorType::Validation)
                    && game.get_resource_or_init::<Refused>().bearable(Instant::now())
                {
                    return RenderErrorPolicy::Ignore;
                }
                error!("The game stops: {:?} error while drawing", error.ty);
                GAVE_UP.store(true, Ordering::Relaxed);
                game.write_message(AppExit::error());
                RenderErrorPolicy::StopRendering
            }))
            .add_systems(Update, back_to_safe_settings.run_if(|refused: Res<Refused>| refused.pictures > FEW));
    }
}

/// Whether this game was started because the graphics card gave up, and when.
static BEGUN: OnceLock<(bool, Instant)> = OnceLock::new();
/// Where the village that is played now is kept.
static VILLAGE: Mutex<Option<PathBuf>> = Mutex::new(None);
static GAVE_UP: AtomicBool = AtomicBool::new(false);

/// How long the game must have gone well before it may start again a second time.
const GOOD: Duration = Duration::from_secs(600);

pub(crate) fn begin(came_back: bool) {
    let _ = BEGUN.set((came_back, Instant::now()));
}

/// The village to start again in. None when the card gave up shortly before too: it would only go on like that.
fn village() -> Option<PathBuf> {
    let (came_back, begun) = *BEGUN.get()?;
    may_go_on(came_back, begun.elapsed()).then(|| VILLAGE.lock().ok()?.clone()).flatten()
}

/// The same, once the game has closed, if the graphics card was the reason.
pub(crate) fn left_off() -> Option<PathBuf> {
    GAVE_UP.load(Ordering::Relaxed).then(village).flatten()
}

/// What to say about how the game ended; nothing when somebody ended it.
pub(crate) fn last_words(end: &AppExit) -> Option<&'static str> {
    words(end, GAVE_UP.load(Ordering::Relaxed))
}

/// How Bevy ends a game when somebody presses Ctrl+C in the terminal it was started from.
const CTRL_C: u8 = 130;

fn words(end: &AppExit, gave_up: bool) -> Option<&'static str> {
    match end {
        AppExit::Success => None,
        AppExit::Error(_) if gave_up => {
            Some("Flanders had to stop because the graphics card could not go on. Your village is saved.")
        }
        AppExit::Error(code) if code.get() == CTRL_C => None,
        AppExit::Error(_) => Some("Flanders had to stop because something went wrong. Your village is saved."),
    }
}

/// Without a graphics card some of the drawing fails before Bevy hears of it, and ends the game on the spot. Then it
/// starts again from the last save. False when it does not.
pub(crate) fn starts_again(panic: &std::panic::PanicHookInfo) -> bool {
    // (more than one thread may fail: the others wait here until the first has done it)
    static AGAIN: OnceLock<bool> = OnceLock::new();
    panic.location().is_some_and(|at| draws(at.file()))
        && *AGAIN.get_or_init(|| village().is_some_and(|village| crate::save_library::spawn_again(&village).is_ok()))
}

/// Whether this source file belongs to what talks to the graphics card.
fn draws(file: &str) -> bool {
    ["wgpu", "bevy_render"].iter().any(|part| file.contains(part))
}

fn may_go_on(came_back: bool, played: Duration) -> bool {
    !came_back || played > GOOD
}

fn remember(session: Option<NonSend<Session>>, mut last: Local<Option<PathBuf>>) {
    let now = session.as_ref().filter(|session| session.is_campaign()).and_then(|session| session.checkpoint_path());
    if last.as_deref() != now {
        *last = now.map(Path::to_path_buf);
        if let Ok(mut village) = VILLAGE.lock() {
            village.clone_from(&last);
        }
    }
}

/// The pictures refused one after another.
#[derive(Resource, Default)]
struct Refused {
    pictures: u32,
    since: Option<Instant>,
    last: Option<Instant>,
    /// There are no safer settings than those that go wrong now.
    hopeless: bool,
}

/// More than this in a row do not pass by themselves.
const FEW: u32 = 8;
/// After so long without one, the next is a new case.
const PAUSE: Duration = Duration::from_secs(3);
/// Settings get so long to help. (It takes a few seconds to change them.)
const PATIENCE: Duration = Duration::from_secs(20);

impl Refused {
    fn bearable(&mut self, now: Instant) -> bool {
        if self.last.is_none_or(|last| now.duration_since(last) > PAUSE) {
            *self = Self::default();
        }
        self.pictures += 1;
        self.last = Some(now);
        !self.hopeless && now.duration_since(*self.since.get_or_insert(now)) < PATIENCE
    }
}

/// What to go back to from settings that cannot be drawn; `plain` are those of the preset, without changes.
fn safer(quality: Quality, plain: bool) -> Option<Quality> {
    match quality {
        Quality::High | Quality::Ultra => Some(Quality::Medium),
        _ if !plain => Some(quality),
        Quality::Medium => Some(Quality::Low),
        Quality::Low => None,
    }
}

fn back_to_safe_settings(
    mut refused: ResMut<Refused>,
    mut transition: ResMut<QualityTransition>,
    quality: Res<Quality>,
    options: Res<RendererOptions>,
    session: Option<NonSendMut<Session>>,
) {
    if transition.active() {
        return;
    }
    let Some(safe) = safer(*quality, !options.custom() && options.scale() == 100) else {
        refused.hopeless = true;
        return;
    };
    warn!("The graphics card refuses to draw these settings: back to {}", safe.name());
    transition.request(safe, true);
    (refused.pictures, refused.since) = (0, None);
    if let Some(mut session) = session {
        session.tell("The graphics card could not draw with these settings. Safe ones are set now.".into(), Tone::Bad);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_picture_now_and_then_is_bearable_and_an_endless_stream_is_not() {
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut refused = Refused::default();
        for minute in 1..200 {
            assert!(refused.bearable(at(60 * minute)) && refused.pictures == 1);
        }
        let mut refused = Refused::default();
        assert!((0..20).all(|second| refused.bearable(at(second))));
        assert!(refused.pictures > FEW && !refused.bearable(at(20)));
        // Nothing left to try: at once.
        let mut refused = Refused { hopeless: true, last: Some(start), ..default() };
        assert!(!refused.bearable(at(1)));
    }

    #[test]
    fn a_card_that_gives_up_again_and_again_ends_the_game() {
        assert!(may_go_on(false, Duration::from_secs(5)), "the first time, however soon");
        assert!(!may_go_on(true, Duration::from_secs(30)));
        assert!(may_go_on(true, Duration::from_secs(3600)));
        assert_eq!(left_off(), None, "nothing went wrong");
        assert!(draws(r"C:\cargo\registry\src\wgpu-30.0.2\src\util\device.rs"));
        assert!(!draws("crates/flanders-bevy/src/session.rs"));
    }

    #[test]
    fn only_a_card_that_gave_up_gets_the_blame() {
        assert_eq!(words(&AppExit::Success, false), None);
        assert_eq!(words(&AppExit::from_code(CTRL_C), false), None, "whoever pressed it knows why");
        let [card, other] = [true, false].map(|gave_up| words(&AppExit::error(), gave_up).expect("something to say"));
        assert!(card.contains("graphics card") && !other.contains("graphics card"));
        for text in [card, other] {
            assert!(crate::dutch::of(text).is_some_and(|dutch| dutch.contains("Je dorp is opgeslagen")), "{text}");
        }
    }

    #[test]
    fn every_setting_leads_to_the_safest_in_a_few_steps() {
        for quality in Quality::ALL {
            let (mut now, mut steps) = (Some(quality), 0);
            let mut plain = false;
            while let Some(quality) = now {
                (now, plain, steps) = (safer(quality, plain), true, steps + 1);
                assert!(steps < 5);
            }
        }
        assert_eq!(safer(Quality::Medium, false), Some(Quality::Medium));
        assert_eq!(safer(Quality::Medium, true), Some(Quality::Low));
    }

    #[test]
    fn a_stream_of_refused_pictures_brings_safe_settings_back() {
        let mut app = App::new();
        app.add_plugins(RefusedPicturePlugin)
            .insert_resource(Quality::Ultra)
            .init_resource::<QualityTransition>()
            .init_resource::<RendererOptions>();
        let now = Instant::now();
        for _ in 0..FEW {
            app.world_mut().resource_mut::<Refused>().bearable(now);
        }
        app.update();
        assert!(!app.world().resource::<QualityTransition>().active());
        app.world_mut().resource_mut::<Refused>().bearable(now);
        app.update();
        let asked = app.world_mut().resource_mut::<QualityTransition>().take_request();
        assert_eq!(asked, Some((Quality::Medium, true)));
        assert_eq!(app.world().resource::<Refused>().pictures, 0);
    }
}
