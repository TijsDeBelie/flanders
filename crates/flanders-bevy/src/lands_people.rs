//! The people of the other villages and of the royal city: their villagers go about their work,
//! their guards walk their rounds, and the armies that fight there are drawn where they stand
//! (each `Village` of web/src/village.ts has its own `people` and `army`).

use bevy::{gltf::Gltf, prelude::*};
use game_core::World;

use crate::{
    battle_view::Marks,
    field_art::Stage,
    figure::{Crowd, Draw, FillCrowd, Pose},
    garrison::{Garrison, Post},
    projectiles::Volley,
    scene::{ModelLibrary, TROOP_SIZE, TroopPose, WorldScene, battle_poses},
    session::{Session, SideColours, soldier_look},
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
                .after(crate::session::draw_soldiers),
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

/// The soldiers of a fight, moved smoothly from one tick to the next.
#[derive(Default)]
struct Fight {
    tick: Option<u64>,
    troops: Vec<Option<Troop>>,
    engines: Vec<Entity>,
}

struct Troop {
    from: (Vec3, f32),
    to: TroopPose,
    gait: f32,
    seed: f32,
}

impl Fight {
    fn follow(&mut self, world: &World) {
        if self.tick == Some(world.tick()) {
            return;
        }
        self.tick = Some(world.tick());
        let poses = if world.battle_active() { battle_poses(world) } else { Vec::new() };
        self.troops.resize_with(poses.len(), || None);
        for (troop, pose) in self.troops.iter_mut().zip(poses) {
            *troop = pose.map(|pose| match troop.take() {
                // (somebody else has this place in the list when he is of another kind)
                Some(old) if (old.to.side, old.to.kind) == (pose.side, pose.kind) => Troop {
                    from: (old.to.position, old.to.yaw),
                    to: pose,
                    ..old
                },
                _ => {
                    let at = pose.position;
                    let seed = (at.x * 7.3 + at.z * 13.1).sin() * 3.7;
                    Troop { from: (at, pose.yaw), gait: seed.abs(), seed, to: pose }
                }
            });
        }
    }
}

impl Troop {
    /// Where he stands and which way he faces, `share` of the way from one tick to the next.
    fn at(&self, share: f32) -> (Vec3, f32) {
        let turn = self.to.yaw - self.from.1;
        let turn = turn.sin().atan2(turn.cos());
        let feet = Vec3::Y * TROOP_SIZE.y * 0.5;
        (
            self.from.0.lerp(self.to.position, share) - feet,
            self.from.1 + turn * share,
        )
    }
}

/// The step of the clock: how far between two ticks, how long a tick lasts, how long the frame.
#[derive(Clone, Copy)]
struct Beat {
    share: f32,
    tick: f32,
    now: f32,
    frame: f32,
    running: bool,
}

impl Fight {
    #[allow(clippy::too_many_arguments)]
    fn draw(
        &mut self,
        colours: SideColours,
        beat: Beat,
        (origin, eye): (Vec2, Vec3),
        models: Option<&Gltf>,
        stage: &mut Stage,
        marks: &mut Marks,
        out: &mut Vec<Draw>,
    ) {
        let origin = Vec3::new(origin.x, 0.0, origin.y);
        let mut engines = 0;
        for troop in self.troops.iter_mut().flatten() {
            let (at, yaw) = troop.at(if beat.running { beat.share } else { 1.0 });
            let at = at - origin;
            if at.distance_squared(eye) > DRAWN * DRAWN {
                continue;
            }
            let (side, kind) = (troop.to.side, troop.to.kind);
            if matches!(kind, 4 | 5) {
                let name = format!("unit-{side}-{kind}");
                let Some(model) = models.and_then(|m| m.named_scenes.get(name.as_str())) else {
                    continue;
                };
                if engines == self.engines.len() {
                    let engine = (Transform::default(), Visibility::Inherited);
                    self.engines.push(stage.commands.spawn(engine).id());
                }
                let engine = self.engines[engines];
                engines += 1;
                stage.model(engine, model);
                let turned = Quat::from_rotation_y(yaw);
                stage.place(engine, Transform::from_translation(at).with_rotation(turned));
                stage.show(engine, true);
                continue;
            }
            let way = troop.from.0.xz().distance(troop.to.position.xz());
            let speed = if beat.running { way / beat.tick } else { 0.0 };
            let walking = speed > 0.3;
            if walking {
                troop.gait += std::f32::consts::PI * speed * beat.frame / (0.55 + 0.13 * speed);
            }
            if troop.to.share < 0.999 {
                marks.wounded.push((at, side == 1, troop.to.share));
            }
            // a blow every second or so, each soldier in his own time
            let blow = (beat.now / 1.2 + troop.seed).fract();
            out.push(Draw {
                at,
                yaw,
                pose: if walking { Pose::Walk } else { Pose::Fight },
                phase: if walking { troop.gait } else { beat.now + troop.seed * 3.0 },
                speed: if walking { speed } else { 0.0 },
                look: soldier_look(side, kind, troop.seed, colours),
                scale: 1.0,
                swing: (!walking).then(|| (1.0 - blow * 3.0).max(0.0)),
            });
        }
        for &engine in self.engines.iter().skip(engines) {
            stage.show(engine, false);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn live(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    // (not its `Transform`: the stage may change those)
    camera: Option<Single<&GlobalTransform, With<Camera3d>>>,
    (clock, time, ticks): (Res<SimClock>, Res<Time>, Res<Time<Fixed>>),
    library: Option<Res<ModelLibrary>>,
    libraries: Res<Assets<Gltf>>,
    mut folk: ResMut<Folk>,
    mut stage: Stage,
    mut crowd: ResMut<Crowd>,
    mut marks: ResMut<Marks>,
    mut volley: ResMut<Volley>,
) {
    let (Some(session), Some(camera)) = (session, camera) else {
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
    let beat = Beat {
        share: ticks.overstep_fraction(),
        tick: ticks.timestep().as_secs_f32().max(1e-3),
        now: time.elapsed_secs(),
        frame: time.delta_secs(),
        running: session.is_running(),
    };
    for (company, (tag, world)) in folk.0.iter_mut().zip(places) {
        let hall = Vec2::new(world.origin_x() as f32, world.origin_y() as f32) - origin;
        let reach = if tag == crate::session::CROWN { 270.0 } else { 120.0 };
        let awake = eye.xz().distance(hall) < AWAKE + reach && eye.y < AWAKE * 1.5;
        if !awake {
            if company.awake {
                company.garrison.stand_down(&mut stage);
                for &engine in &company.fight.engines {
                    stage.show(engine, false);
                }
                company.fight.tick = None;
                company.fight.troops.clear();
            }
            company.awake = false;
            continue;
        }
        company.awake = true;
        let colours = session.colours_at(tag, world);
        let first = crowd.people.len();
        let speed = beat.running.then(|| {
            (1.0 / ticks.timestep().as_secs_f64() / crate::session::TICKS_PER_SECOND) as f32
        });
        let people = &mut crowd.people;
        company.people.live(world, clock.delta_secs(), speed, origin, people);
        company.garrison.live(
            &Post { world, colours, models, ground },
            (clock.elapsed_secs(), clock.delta_secs().min(0.2), beat.frame),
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
        company.fight.follow(world);
        company.fight.draw(colours, beat, (origin, eye), models, &mut stage, &mut marks, people);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_soldier_walks_from_one_tick_to_the_next() {
        let pose = |x: f32, yaw: f32| TroopPose {
            position: Vec3::new(x, TROOP_SIZE.y * 0.5, 0.0),
            yaw,
            side: 0,
            kind: 0,
            share: 1.0,
            boss: None,
            surface: crate::scene::Surface::Defenders,
        };
        let troop = Troop {
            from: (pose(2.0, 0.0).position, 3.0),
            to: pose(4.0, -3.0),
            gait: 0.0,
            seed: 0.0,
        };
        let (at, yaw) = troop.at(0.5);
        assert!((at - Vec3::new(3.0, 0.0, 0.0)).length() < 1e-5);
        // the short way round, not back through the front
        assert!((yaw - std::f32::consts::PI).abs() < 0.01, "{yaw}");
        assert!((troop.at(1.0).0.x - 4.0).abs() < 1e-5);
    }
}
