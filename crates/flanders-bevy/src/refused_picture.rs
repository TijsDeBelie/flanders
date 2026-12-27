//! A picture that the graphics card refuses costs that picture, not the game.
//!
//! Bevy ends the game at the first drawing error. One in passing leaves out one picture and is over. When they keep
//! coming it is mostly a setting that this card cannot draw, and as settings are kept, the game would end again at
//! every start: so it goes back to safe ones. Only when these do not help either, or the card itself is gone, is there
//! nothing left but to stop.

use std::time::{Duration, Instant};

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
            .insert_resource(RenderErrorHandler(|error, game, _| {
                if matches!(error.ty, ErrorType::Validation)
                    && game.get_resource_or_init::<Refused>().bearable(Instant::now())
                {
                    return RenderErrorPolicy::Ignore;
                }
                error!("The game stops: {:?} error while drawing", error.ty);
                game.write_message(AppExit::error());
                RenderErrorPolicy::StopRendering
            }))
            .add_systems(Update, back_to_safe_settings.run_if(|refused: Res<Refused>| refused.pictures > FEW));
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
