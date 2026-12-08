use std::path::PathBuf;

use bevy::{
    app::AppExit,
    asset::LoadState,
    camera::Hdr,
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    pbr::{DistanceFog, FogFalloff},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    world_serialization::WorldInstance,
};

use crate::{
    colour_grade::SceneExposure,
    scene::{Graphics, PendingModels, WorldScene},
    terrain::Ground,
};

pub struct OrbitPlugin;

impl Plugin for OrbitPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_camera)
            .add_systems(Update, (orbit, sample_benchmark).chain());
    }
}

#[derive(Component)]
pub(crate) struct Orbit {
    centre: Vec3,
    yaw: f32,
    pitch: f32,
    distance: f32,
}

#[derive(Resource)]
pub struct Benchmark {
    frames: usize,
    warmup: usize,
    samples: Vec<f64>,
    capture: Option<PathBuf>,
}

impl Benchmark {
    pub fn new(frames: usize, warmup: usize, capture: Option<PathBuf>) -> Self {
        Self {
            frames,
            warmup,
            samples: Vec::with_capacity(frames),
            capture,
        }
    }
}

impl Orbit {
    pub(crate) fn centre(&self) -> Vec3 {
        self.centre
    }

    pub(crate) fn recenter(&mut self, centre: Vec3, ground: &Ground, transform: &mut Transform) {
        self.centre = centre;
        *transform = self.transform(ground);
    }

    fn transform(&self, ground: &Ground) -> Transform {
        let horizontal = self.distance * self.pitch.cos();
        let offset = Vec3::new(
            self.yaw.sin() * horizontal,
            self.distance * self.pitch.sin(),
            self.yaw.cos() * horizontal,
        );
        let mut eye = self.centre + offset;
        let clearance = if self.pitch < 0.3 {
            1.6 + self.pitch * 3.0
        } else {
            2.5
        };
        if let Some(height) = ground.height(eye.xz()) {
            eye.y = eye.y.max(height.max(0.0) + clearance);
        }
        // At street level the view lifts toward the horizon, as in the browser camera.
        let low = ((0.45 - self.pitch) / 0.4).clamp(0.0, 1.0);
        let lift = low * low * (1.4 + self.distance * 0.06);
        Transform::from_translation(eye).looking_at(self.centre + Vec3::Y * lift, Vec3::Y)
    }
}

fn spawn_camera(mut commands: Commands, scene: Res<WorldScene>, graphics: Res<Graphics>) {
    let orbit = Orbit {
        centre: Vec3::Y * scene.centre_height(),
        yaw: -0.85,
        pitch: 0.65,
        distance: if scene.is_royal() { 590.0 } else { 145.0 },
    };
    commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: 45.0_f32.to_radians(),
            near: 0.5,
            far: 1600.0,
            ..default()
        }),
        Hdr,
        Tonemapping::None,
        DebandDither::Disabled,
        SceneExposure::from_night(0.0),
        if graphics.software {
            Msaa::Off
        } else {
            Msaa::default()
        },
        DistanceFog {
            color: Color::srgb_u8(185, 205, 224),
            falloff: FogFalloff::ExponentialSquared { density: 0.0016 },
            ..default()
        },
        orbit.transform(scene.ground()),
        orbit,
    ));
}

fn orbit(
    time: Res<Time>,
    scene: Res<WorldScene>,
    benchmark: Option<Res<Benchmark>>,
    help: Res<crate::help::HelpState>,
    menu: Res<crate::construction::ConstructionMenu>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    mut cameras: Query<(&mut Orbit, &mut Transform)>,
) {
    let Ok((mut orbit, mut transform)) = cameras.single_mut() else {
        return;
    };
    if benchmark.is_some() || help.captures_input() || menu.captures_input() {
        return;
    }
    let delta = motion.delta;
    if buttons.pressed(MouseButton::Right) {
        orbit.yaw -= delta.x * 0.004;
        orbit.pitch = (orbit.pitch + delta.y * 0.004).clamp(0.03, 1.45);
    }
    let zoom = match scroll.unit {
        bevy::input::mouse::MouseScrollUnit::Line => scroll.delta.y * 0.12,
        bevy::input::mouse::MouseScrollUnit::Pixel => scroll.delta.y * 0.002,
    };
    orbit.distance = (orbit.distance * (-zoom).exp()).clamp(18.0, 1150.0);
    let forward = Vec3::new(-orbit.yaw.sin(), 0.0, -orbit.yaw.cos());
    let right = forward.cross(Vec3::Y);
    let speed = orbit.distance * 0.62 * time.delta_secs();
    let along = keys.pressed(KeyCode::KeyW) as i32 - keys.pressed(KeyCode::KeyS) as i32;
    let across = keys.pressed(KeyCode::KeyD) as i32 - keys.pressed(KeyCode::KeyA) as i32;
    orbit.centre += (forward * along as f32 + right * across as f32) * speed;
    if buttons.pressed(MouseButton::Middle) {
        let scale = orbit.distance * 0.0016;
        orbit.centre += (-right * delta.x + forward * delta.y) * scale;
    }
    orbit.centre.x = orbit.centre.x.clamp(-480.0, 480.0);
    orbit.centre.z = orbit.centre.z.clamp(-480.0, 480.0);
    if let Some(height) = scene.ground().height(orbit.centre.xz()) {
        orbit.centre.y = height.max(0.0);
    }
    *transform = orbit.transform(scene.ground());
}

pub(crate) fn sample_benchmark(
    mut commands: Commands,
    benchmark: Option<ResMut<Benchmark>>,
    scene: Res<WorldScene>,
    models: Option<Res<PendingModels>>,
    forest: Option<Res<crate::forest::PendingForest>>,
    ships: Option<Res<crate::ships::PendingShips>>,
    time: Res<Time<Real>>,
    server: Res<AssetServer>,
    scenes: Query<(&WorldAssetRoot, Option<&WorldInstance>)>,
    spawner: Res<WorldInstanceSpawner>,
    mut cameras: Query<(&mut Orbit, &mut Transform)>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut benchmark) = benchmark else {
        return;
    };
    if models.is_some()
        || forest.is_some()
        || ships.is_some()
        || benchmark.samples.len() == benchmark.frames
    {
        return;
    }
    for (scene, instance) in &scenes {
        if let LoadState::Failed(error) = server.load_state(scene.0.id()) {
            eprintln!("could not load benchmark reference: {error}");
            exit.write(AppExit::error());
            return;
        }
        if !instance.is_some_and(|id| spawner.instance_is_ready(**id)) {
            return;
        }
    }
    let Ok((mut orbit, mut transform)) = cameras.single_mut() else {
        return;
    };
    if benchmark.warmup > 0 {
        benchmark.warmup -= 1;
        return;
    }
    benchmark.samples.push(time.delta_secs_f64() * 1000.0);
    let progress = benchmark.samples.len() as f32 / benchmark.frames as f32;
    orbit.yaw = -0.85 + progress * 0.6;
    *transform = orbit.transform(scene.ground());
    if benchmark.samples.len() == benchmark.frames {
        benchmark.samples.sort_by(f64::total_cmp);
        let percentile =
            |p: f64| benchmark.samples[((benchmark.samples.len() - 1) as f64 * p).round() as usize];
        println!(
            "frames={} p50_ms={:.2} p95_ms={:.2} p99_ms={:.2}",
            benchmark.frames,
            percentile(0.50),
            percentile(0.95),
            percentile(0.99)
        );
        if let Some(path) = benchmark.capture.take() {
            commands.spawn(Screenshot::primary_window()).observe(
                move |capture: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                    let saved = capture
                        .image
                        .clone()
                        .try_into_dynamic()
                        .map_err(|error| error.to_string())
                        .and_then(|image| image.save(&path).map_err(|error| error.to_string()));
                    if let Err(error) = saved {
                        eprintln!("{}: {error}", path.display());
                        exit.write(AppExit::error());
                    } else {
                        println!("capture={}", path.display());
                        exit.write(AppExit::Success);
                    }
                },
            );
        } else {
            exit.write(AppExit::Success);
        }
    }
}
