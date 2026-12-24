//! Plays the game's sounds, in place of Bevy's `AudioPlugin`.
//!
//! Bevy opens the sound device while the app is being built, and on Windows that takes half a second to a second and a
//! half in which nothing can be shown. Here a thread of its own opens it, and the window does not wait. The parts the
//! game uses work as Bevy's: `AudioPlayer` with `PlaybackSettings`, `AudioSink`, and sounds with a place in the world.

use std::sync::{Mutex, mpsc};

use bevy::{
    audio::{
        AudioPlayer, AudioSink, AudioSinkPlayback, AudioSource, Decodable, PlaybackMode, PlaybackSettings,
        SpatialAudioSink, SpatialListener,
    },
    prelude::*,
    transform::TransformSystems,
};
use rodio::{DeviceSinkBuilder, Player, Source, SpatialPlayer, mixer::Mixer};

#[derive(Resource)]
struct Device {
    opening: Mutex<mpsc::Receiver<Mixer>>,
    mixer: Option<Mixer>,
}

/// A sound that takes its entity with it when it ends.
#[derive(Component)]
struct EndsWithSound;

pub(crate) struct SoundDevicePlugin;

impl Plugin for SoundDevicePlugin {
    fn build(&self, app: &mut App) {
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || match DeviceSinkBuilder::open_default_sink() {
            Ok(mut device) => {
                device.log_on_drop(false);
                if sender.send(device.mixer().clone()).is_ok() {
                    // The stream plays for as long as this thread keeps it.
                    loop {
                        std::thread::park();
                    }
                }
            }
            Err(error) => warn!("No sound: {error}"),
        });
        app.init_asset::<AudioSource>()
            .insert_resource(Device {
                opening: Mutex::new(receiver),
                mixer: None,
            })
            .add_systems(
                PostUpdate,
                (open, clean, listen, play)
                    .chain()
                    .after(TransformSystems::Propagate),
            );
    }
}

fn open(mut device: ResMut<Device>) {
    if device.mixer.is_none() {
        let opened = device.opening.lock().ok().and_then(|opening| opening.try_recv().ok());
        if opened.is_some() {
            device.mixer = opened;
        }
    }
}

fn ears(listeners: &Query<(&GlobalTransform, &SpatialListener)>) -> (Vec3, Vec3) {
    listeners.iter().next().map_or_else(
        || {
            let ears = SpatialListener::default();
            (ears.left_ear_offset, ears.right_ear_offset)
        },
        |(at, ears)| (at.transform_point(ears.left_ear_offset), at.transform_point(ears.right_ear_offset)),
    )
}

type Waiting = (Without<AudioSink>, Without<SpatialAudioSink>);

fn play(
    mut commands: Commands,
    device: Res<Device>,
    sources: Res<Assets<AudioSource>>,
    waiting: Query<(Entity, &AudioPlayer, &PlaybackSettings, Option<&GlobalTransform>), Waiting>,
    listeners: Query<(&GlobalTransform, &SpatialListener)>,
) {
    for (entity, player, settings, place) in &waiting {
        let once = matches!(settings.mode, PlaybackMode::Despawn);
        let Some(mixer) = &device.mixer else {
            // A click or a hammer blow is not worth hearing late; music and the wind wait for the device.
            if once {
                commands.entity(entity).despawn();
            }
            continue;
        };
        let Some(source) = sources.get(&player.0) else { continue };
        let sound = source.decoder();
        let mut entity = commands.entity(entity);
        if settings.spatial {
            let (left, right) = ears(&listeners);
            let at = place.map_or(Vec3::ZERO, GlobalTransform::translation);
            let sink = SpatialPlayer::connect_new(mixer, at.into(), left.into(), right.into());
            match settings.mode {
                PlaybackMode::Loop => sink.append(sound.repeat_infinite()),
                _ => sink.append(sound),
            }
            let mut sink = SpatialAudioSink::new(sink);
            begin(&mut sink, settings);
            entity.insert(sink);
        } else {
            let sink = Player::connect_new(mixer);
            match settings.mode {
                PlaybackMode::Loop => sink.append(sound.repeat_infinite()),
                _ => sink.append(sound),
            }
            let mut sink = AudioSink::new(sink);
            begin(&mut sink, settings);
            entity.insert(sink);
        }
        if once {
            entity.insert(EndsWithSound);
        }
    }
}

fn begin(sink: &mut impl AudioSinkPlayback, settings: &PlaybackSettings) {
    sink.set_speed(settings.speed);
    sink.set_volume(settings.volume);
    if settings.muted {
        sink.mute();
    }
    if settings.paused {
        sink.pause();
    }
}

/// Sounds with a place are heard from where the camera is now.
fn listen(sounds: Query<&SpatialAudioSink>, listeners: Query<(&GlobalTransform, &SpatialListener)>) {
    if sounds.is_empty() {
        return;
    }
    let (left, right) = ears(&listeners);
    for sound in &sounds {
        sound.set_ears_position(left, right);
    }
}

fn clean(
    mut commands: Commands,
    sounds: Query<(Entity, Option<&AudioSink>, Option<&SpatialAudioSink>), With<EndsWithSound>>,
) {
    for (entity, flat, spatial) in &sounds {
        if flat.is_some_and(AudioSinkPlayback::empty) || spatial.is_some_and(AudioSinkPlayback::empty) {
            commands.entity(entity).despawn();
        }
    }
}
