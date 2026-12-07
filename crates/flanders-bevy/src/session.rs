use std::path::PathBuf;

use bevy::{input::InputSystems, prelude::*};
use game_core::World;

use crate::{
    scene::{ScenePalette, TROOP_SIZE, TroopPose, battle_poses},
    storage::replace_snapshot,
};

const TICKS_PER_SECOND: f64 = 0.5;

#[derive(Clone, Copy)]
enum WorldKind {
    Village,
    RoyalCity,
}

impl WorldKind {
    fn of(world: &World) -> Self {
        if world.royal_status().is_empty() {
            Self::Village
        } else {
            Self::RoyalCity
        }
    }

    fn step(self, world: &mut World) {
        match self {
            Self::Village => world.step(),
            Self::RoyalCity => world.royal_step(),
        }
    }
}

pub fn advance(world: &mut World, ticks: u32, trace: bool) {
    let kind = WorldKind::of(world);
    if trace {
        print_hashes(world);
    }
    for _ in 0..ticks {
        kind.step(world);
        if trace {
            print_hashes(world);
        }
    }
}

fn print_hashes(world: &World) {
    let hashes = world
        .state_hash_and_parts()
        .into_iter()
        .map(|hash| hash.to_string())
        .collect::<Vec<_>>()
        .join(" ");
    println!("replay {} {hashes}", world.tick());
}

pub struct Session {
    world: World,
    kind: WorldKind,
    running: bool,
    save: Option<PathBuf>,
    save_status: Option<SaveStatus>,
    frame: Option<Vec<Option<TroopPose>>>,
    units: Vec<Option<Entity>>,
}

impl Session {
    pub fn new(world: World, save: Option<PathBuf>) -> Self {
        Self {
            kind: WorldKind::of(&world),
            frame: Some(battle_poses(&world)),
            world,
            running: false,
            save,
            save_status: None,
            units: Vec::new(),
        }
    }

    fn step(&mut self) {
        self.kind.step(&mut self.world);
        self.frame = Some(battle_poses(&self.world));
        // The native presentation will handle these queues when effects and event logs are ported.
        self.world.take_events();
        self.world.take_shots();
        self.world.take_last_battle_frame();
    }

    fn save(&mut self) {
        let Some(path) = self.save.as_deref() else {
            return;
        };
        self.save_status = Some(match replace_snapshot(path, &self.world.snapshot()) {
            Ok(()) => SaveStatus::Saved(self.world.tick()),
            Err(error) => {
                error!("could not save {}: {error}", path.display());
                SaveStatus::Failed
            }
        });
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SaveStatus {
    Saved(u64),
    Failed,
}

pub struct SessionPlugin;

impl Plugin for SessionPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Time::<Fixed>::from_hz(TICKS_PER_SECOND))
            .add_systems(PreUpdate, controls.after(InputSystems))
            .add_systems(FixedUpdate, step)
            .add_systems(
                Update,
                (update_units, interpolate_units, update_title).chain(),
            );
    }
}

fn controls(keys: Res<ButtonInput<KeyCode>>, session: Option<NonSendMut<Session>>) {
    let Some(mut session) = session else { return };
    if keys.just_pressed(KeyCode::Space) {
        session.running = !session.running;
    }
    if !session.running && keys.just_pressed(KeyCode::KeyN) {
        session.step();
    }
    if keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight])
        && keys.just_pressed(KeyCode::KeyS)
    {
        session.save();
    }
}

fn step(session: Option<NonSendMut<Session>>) {
    if let Some(mut session) = session
        && session.running
    {
        session.step();
    }
}

#[derive(Component)]
struct MovingTroop {
    from: Transform,
    to: Transform,
}

fn update_units(
    mut commands: Commands,
    session: Option<NonSendMut<Session>>,
    palette: Res<ScenePalette>,
    mut units: Query<(
        &Transform,
        &mut MovingTroop,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let Some(mut session) = session else { return };
    let Some(frame) = session.frame.take() else {
        return;
    };
    let origin = Vec3::new(
        session.world.origin_x() as f32,
        0.0,
        session.world.origin_y() as f32,
    );
    let keep = frame.len().min(session.units.len());
    for entity in session.units.drain(keep..).flatten() {
        commands.entity(entity).despawn();
    }
    session.units.resize(frame.len(), None);
    for (entity, pose) in session.units.iter_mut().zip(frame) {
        let Some(pose) = pose else {
            if let Some(id) = entity.take() {
                commands.entity(id).despawn();
            }
            continue;
        };
        let to = Transform::from_translation(pose.position - origin)
            .with_rotation(Quat::from_rotation_y(pose.yaw))
            .with_scale(TROOP_SIZE);
        let material = &palette.surfaces[pose.surface as usize];
        if let Some(id) = *entity {
            if let Ok((transform, mut troop, mut current_material)) = units.get_mut(id) {
                troop.from = *transform;
                troop.to = to;
                if current_material.0 != *material {
                    current_material.0 = material.clone();
                }
            }
        } else {
            *entity = Some(
                commands
                    .spawn((
                        Mesh3d(palette.unit_box.clone()),
                        MeshMaterial3d(material.clone()),
                        to,
                        MovingTroop { from: to, to },
                    ))
                    .id(),
            );
        }
    }
}

fn interpolate_units(
    session: Option<NonSend<Session>>,
    time: Res<Time<Fixed>>,
    mut units: Query<(&mut MovingTroop, &mut Transform)>,
) {
    let Some(session) = session else { return };
    let fraction = if session.running {
        time.overstep_fraction()
    } else {
        1.0
    };
    for (mut unit, mut transform) in &mut units {
        if !session.running {
            unit.from = unit.to;
            transform.set_if_neq(unit.to);
            continue;
        }
        transform.translation = unit.from.translation.lerp(unit.to.translation, fraction);
        transform.rotation = unit.from.rotation.slerp(unit.to.rotation, fraction);
    }
}

fn update_title(
    session: Option<NonSend<Session>>,
    mut window: Single<&mut Window>,
    mut previous: Local<Option<(bool, u64, Option<SaveStatus>)>>,
) {
    let Some(session) = session else { return };
    let state = (session.running, session.world.tick(), session.save_status);
    if *previous == Some(state) {
        return;
    }
    *previous = Some(state);
    let playback = if state.0 { "Running" } else { "Paused" };
    let save = match session.save_status {
        Some(SaveStatus::Saved(tick)) => format!(" · Saved tick {tick}"),
        Some(SaveStatus::Failed) => " · Save failed".into(),
        None if session.save.is_some() => " · Ctrl+S save".into(),
        None => String::new(),
    };
    window.title = format!(
        "Flanders · {playback} · Tick {} · Space play/pause · N step{save}",
        state.1
    );
}
