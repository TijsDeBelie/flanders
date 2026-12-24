//! The people of the other villages and of the royal city: their villagers go about their work,
//! their guards walk their rounds, and the armies that fight there are drawn where they stand
//! (each `Village` of web/src/village.ts has its own `people` and `army`).

use bevy::{gltf::Gltf, prelude::*};
use game_core::World;

use crate::{
    battle_view::Marks,
    field_art::Stage,
    fight::{Beat, Fight, FightArt, High, Props, Toll},
    figure::{Crowd, FillCrowd},
    garrison::{Garrison, Post},
    projectiles::Volley,
    scene::{ModelLibrary, WorldScene},
    session::Session,
    simclock::SimClock,
    villagers::Village,
};

/// How far from the view a place's people still go about, and how far a figure is drawn.
const AWAKE: f32 = 420.0;
const DRAWN: f32 = 360.0;

pub(crate) struct LandsPeoplePlugin;

impl Plugin for LandsPeoplePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Folk>().add_systems(
            Update,
            // after the player's own people, so that these keep the figures they have
            live.in_set(FillCrowd)
                .after(crate::garrison::stand)
                .after(crate::villagers::walk)
                .after(crate::fight::draw_own),
        );
    }
}

#[derive(Resource, Default)]
pub(crate) struct Folk(Vec<Company>);

impl Folk {
    /// The villagers of the places near the view, each with its world.
    pub(crate) fn awake<'a>(
        &'a mut self,
        session: &'a Session,
    ) -> impl Iterator<Item = (&'a World, &'a mut Village)> {
        let places = session.other_places().into_iter().map(|(_, world)| world);
        places.zip(&mut self.0).filter(|(_, c)| c.awake).map(|(world, c)| (world, &mut c.people))
    }
}

#[derive(Default)]
struct Company {
    people: Village,
    garrison: Garrison,
    fight: Fight,
    awake: bool,
}

#[allow(clippy::too_many_arguments)]
fn live(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    // (not its `Transform`: the stage may change those)
    camera: Option<Single<&GlobalTransform, With<Camera3d>>>,
    (clock, time, ticks): (Res<SimClock>, Res<Time>, Res<Time<Fixed>>),
    (library, libraries): (Option<Res<ModelLibrary>>, Res<Assets<Gltf>>),
    (art, palette): (Option<Res<FightArt>>, Option<Res<crate::scene::ScenePalette>>),
    mut folk: ResMut<Folk>,
    mut stage: Stage,
    mut crowd: ResMut<Crowd>,
    (mut marks, mut toll, mut high): (ResMut<Marks>, ResMut<Toll>, ResMut<High>),
    mut volley: ResMut<Volley>,
) {
    let (Some(session), Some(camera), Some(art)) = (session, camera, art) else {
        return;
    };
    let ground = scene.ground();
    let origin = ground.origin();
    let eye = camera.translation();
    let models = library.and_then(|library| libraries.get(&library.0));
    let places = session.other_places();
    if folk.0.len() < places.len() {
        folk.0.resize_with(places.len(), Company::default);
    }
    let beat = Beat::of(&clock, &ticks);
    for (company, (tag, world)) in folk.0.iter_mut().zip(places) {
        let hall = Vec2::new(world.origin_x() as f32, world.origin_y() as f32) - origin;
        let reach = if tag == crate::session::CROWN { 270.0 } else { 120.0 };
        let awake = eye.xz().distance(hall) < AWAKE + reach && eye.y < AWAKE * 1.5;
        if !awake {
            if company.awake {
                company.garrison.stand_down(&mut stage);
                company.fight.leave(&mut stage);
            }
            company.awake = false;
            continue;
        }
        company.awake = true;
        let colours = session.colours_at(tag, world);
        let first = crowd.people.len();
        let speed = session.is_running().then(|| {
            (1.0 / ticks.timestep().as_secs_f64() / crate::session::TICKS_PER_SECOND) as f32
        });
        let people = &mut crowd.people;
        company.people.live(world, clock.delta_secs(), speed, origin, people);
        company.garrison.live(
            &Post { world, colours, models, ground },
            (beat.now, beat.frame, time.delta_secs()),
            Some(&mut company.people),
            &mut stage,
            &mut volley,
            people,
        );
        let mut kept = first;
        for i in first..people.len() {
            if people[i].at.distance_squared(eye) < DRAWN * DRAWN {
                people.swap(kept, i);
                kept += 1;
            }
        }
        people.truncate(kept);
        company.fight.follow(&session, (tag, world), origin, beat);
        company.fight.draw(
            (world, ground),
            (origin, eye),
            colours,
            beat,
            &mut Props {
                models,
                art: &art,
                wood: palette.as_ref().and_then(|palette| Some(&palette.masonry.as_ref()?[0])),
                stage: &mut stage,
                marks: &mut marks,
                toll: &mut toll,
                high: &mut high,
            },
            people,
        );
    }
}
