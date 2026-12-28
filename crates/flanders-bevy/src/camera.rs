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
    window::{CursorIcon, SystemCursorIcon},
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
        app.init_resource::<Hand>()
            .add_systems(Startup, spawn_camera)
            .add_systems(Update, (orbit, (sample_benchmark, show_hand)).chain())
            .add_systems(
                PostUpdate,
                hide_strategy_ui
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            );
    }
}

/// The camera pose shown this frame. Input moves `goal`, and the shown pose eases towards it,
/// so pans, zooms and minimap jumps glide instead of stepping.
#[derive(Component)]
pub(crate) struct Orbit {
    centre: Vec3,
    yaw: f32,
    pitch: f32,
    distance: f32,
    goal: Pose,
    /// How hard the view still shakes, and for how long it has.
    shaking: (f32, f32),
}

#[derive(Clone, Copy)]
struct Pose {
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
    /// The view's direction when sampling began; the sweep turns on from there (keeps `--yaw`).
    start_yaw: Option<f32>,
    still: bool,
    focus_offset: Vec2,
}

impl Benchmark {
    /// How many frames have been timed.
    pub(crate) fn taken(&self) -> usize {
        self.samples.len()
    }

    /// Has every sample been taken?
    pub(crate) fn finished(&self) -> bool {
        self.samples.len() >= self.frames
    }

    pub fn new(
        frames: usize,
        warmup: usize,
        capture: Option<PathBuf>,
        still: bool,
        focus_offset: Vec2,
    ) -> Self {
        Self {
            frames,
            warmup,
            samples: Vec::with_capacity(frames),
            capture,
            start_yaw: None,
            still,
            focus_offset,
        }
    }
}

impl Orbit {
    pub(crate) fn centre(&self) -> Vec3 {
        self.centre
    }

    /// The distance from the camera to the point it orbits, as currently shown.
    pub(crate) fn distance(&self) -> f32 {
        self.distance
    }

    /// How far the view looks down, in radians above the horizon, as currently shown.
    pub(crate) fn pitch(&self) -> f32 {
        self.pitch
    }

    /// Glides the view to a new centre.
    /// Where the camera is heading.
    pub(crate) fn goal_centre(&self) -> Vec3 {
        self.goal.centre
    }

    /// Puts the camera somewhere at once, without a glide.
    pub(crate) fn pose(&mut self, centre: Vec3, yaw: f32, pitch: f32, distance: f32) {
        (self.centre, self.yaw, self.pitch, self.distance) = (centre, yaw, pitch, distance);
        self.goal = Pose { centre, yaw, pitch, distance };
    }

    pub(crate) fn set_view_centre(&mut self, centre: Vec3) {
        self.centre = centre;
    }

    pub(crate) fn recenter(&mut self, centre: Vec3) {
        self.goal.centre = centre;
    }

    /// Flies to a place anywhere on the map, to look at it from this far.
    pub(crate) fn visit(&mut self, at: Vec2, distance: f32, ground: &Ground) {
        let y = ground.height_afar(at).unwrap_or(0.0).max(0.0);
        self.goal.centre = Vec3::new(at.x, y, at.y);
        self.goal.distance = distance;
    }

    /// Looks down steeply enough to see the ground between trees.
    pub(crate) fn from_above(&mut self) {
        self.goal.pitch = self.goal.pitch.max(1.12);
    }

    /// Gives the view a knock: something heavy came down.
    pub(crate) fn shake(&mut self, hard: f32) {
        self.shaking = ((self.shaking.0 + hard).min(1.2), 0.0);
    }

    /// How far the eye is off its place now, dying out within half a second.
    fn sway(&mut self, seconds: f32) -> Vec3 {
        let (hard, t) = self.shaking;
        if hard < 0.002 {
            return Vec3::ZERO;
        }
        self.shaking = (hard * (-9.0 * seconds).exp(), t + seconds);
        let (x, y, z) = ((t * 71.0).cos(), (t * 97.0).cos(), (t * 83.0).sin());
        Vec3::new(x, y * 0.6, z) * hard * 0.4
    }

    fn new(centre: Vec3, yaw: f32, pitch: f32, distance: f32) -> Self {
        Self {
            shaking: (0.0, 0.0),
            centre,
            yaw,
            pitch,
            distance,
            goal: Pose {
                centre,
                yaw,
                pitch,
                distance,
            },
        }
    }

    /// Moves the shown pose towards the goal; frame-rate independent.
    fn ease(&mut self, seconds: f32) {
        let follow = |rate: f32| 1.0 - (-rate * seconds).exp();
        let turn = follow(22.0);
        self.yaw += (self.goal.yaw - self.yaw) * turn;
        self.pitch += (self.goal.pitch - self.pitch) * turn;
        // Zoom eases in log space so it feels the same near the ground and at map height.
        let zoom = follow(11.0);
        let before = self.distance;
        self.distance *= (self.goal.distance / self.distance).powf(zoom);
        // While it zooms the centre keeps step with the distance: what the pointer is on stays
        // under it all the way.
        let left = self.goal.distance - before;
        let glide = if left.abs() > before * 0.002 {
            ((self.distance - before) / left).clamp(0.0, 1.0)
        } else {
            follow(9.0)
        };
        self.centre += (self.goal.centre - self.centre) * glide;
        if self.centre.distance_squared(self.goal.centre) < 1e-6 {
            self.centre = self.goal.centre;
        }
    }

    fn snap(&mut self) {
        self.centre = self.goal.centre;
        self.yaw = self.goal.yaw;
        self.pitch = self.goal.pitch;
        self.distance = self.goal.distance;
    }

    pub(crate) fn transform(&self, ground: &Ground) -> Transform {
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
        if let Some(height) = ground.height_afar(eye.xz()) {
            eye.y = eye.y.max(height.max(0.0) + clearance);
        }
        // At street level the view lifts toward the horizon, as in the browser camera.
        let low = ((0.45 - self.pitch) / 0.4).clamp(0.0, 1.0);
        let lift = low * low * (1.4 + self.distance * 0.06);
        Transform::from_translation(eye).looking_at(self.centre + Vec3::Y * lift, Vec3::Y)
    }
}

/// The starting orbit distance and angles (radians), when given on the command line.
#[derive(Resource)]
pub struct StartZoom {
    pub distance: Option<f32>,
    pub yaw: Option<f32>,
    pub pitch: Option<f32>,
}

fn spawn_camera(
    mut commands: Commands,
    scene: Res<WorldScene>,
    graphics: Res<Graphics>,
    zoom: Res<StartZoom>,
) {
    let orbit = Orbit::new(
        Vec3::Y * scene.centre_height(),
        zoom.yaw.unwrap_or(-0.85),
        zoom.pitch.unwrap_or(0.65),
        zoom.distance
            .unwrap_or(if scene.is_royal() { 590.0 } else { 145.0 }),
    );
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
        crate::colour_grade::Edges::default(),
        DistanceFog {
            color: Color::srgb_u8(185, 205, 224),
            falloff: FogFalloff::ExponentialSquared { density: 0.0016 },
            ..default()
        },
        orbit.transform(scene.ground()),
        bevy::audio::SpatialListener::new(0.20),
        orbit,
    ));
}

/// How near the camera may come to what it looks at: 12 from above, and at a low tilt down to 4,
/// to stand in the street (camera.ts `minDistFor`).
fn nearest(pitch: f32) -> f32 {
    4.0 + 8.0 * ((pitch - 0.12) / 0.4).clamp(0.0, 1.0)
}
const FARTHEST: f32 = 1150.0;

/// Where the view's centre goes when the distance to it changes by `ratio`, for the spot under
/// the pointer to stay there (camerafx.ts `zoomAbout`).
fn zoom_about(centre: Vec3, spot: Vec3, ratio: f32) -> Vec3 {
    spot + (centre - spot) * ratio
}

/// The ground taken hold of with the middle button, or with Shift and the left one: the spot,
/// that stays under the pointer, and where the pointer was.
#[derive(Default)]
pub(crate) struct Grab {
    spot: Option<Vec3>,
    from: Vec2,
    dragging: bool,
}

/// So many pixels make a drag of a click.
const DRAG_PIXELS: f32 = 5.0;

/// Where a ray meets the level plane at a height, no farther off than `far`.
pub(crate) fn on_plane(ray: Ray3d, height: f32, far: f32) -> Option<Vec3> {
    let way = (height - ray.origin.y) / ray.direction.y;
    (ray.direction.y < -1e-4 && way > 0.0 && way < far).then(|| ray.origin + *ray.direction * way)
}

/// The shape of the pointer while the view is turned or the ground is dragged.
fn show_hand(
    mut commands: Commands,
    window: Single<Entity, With<Window>>,
    hand: Res<Hand>,
) {
    if !hand.is_changed() {
        return;
    }
    let mut window = commands.entity(*window);
    match hand.0 {
        Some(icon) => window.insert(CursorIcon::System(icon)),
        None => window.remove::<CursorIcon>(),
    };
}

#[derive(Resource, Default, PartialEq)]
pub(crate) struct Hand(Option<SystemCursorIcon>);

pub(crate) fn orbit(
    time: Res<Time>,
    scene: Res<WorldScene>,
    benchmark: Option<Res<Benchmark>>,
    gallery: Option<Res<crate::landmarks::LandmarkShot>>,
    close: Res<crate::close_camera::CloseCamera>,
    photo: Res<crate::photo::Photo>,
    help: Res<crate::help::HelpState>,
    menu: Res<crate::construction::ConstructionMenu>,
    keys: Res<crate::key_bindings::StrategyKeys>,
    (buttons, motion, scroll): (
        Res<ButtonInput<MouseButton>>,
        Res<AccumulatedMouseMotion>,
        Res<AccumulatedMouseScroll>,
    ),
    (window, mut grab, mut hand): (Single<&Window>, Local<Grab>, ResMut<Hand>),
    smoothing: Res<CameraSmoothing>,
    (prefs, session): (Res<crate::settings::Prefs>, Option<NonSend<crate::session::Session>>),
    mut cameras: Query<(&mut Orbit, &mut Transform, &Camera, &GlobalTransform)>,
    companies: Option<Res<crate::companies::CompanyControl>>,
) {
    let Ok((mut orbit, mut transform, camera, view)) = cameras.single_mut() else {
        return;
    };
    let mut shape = None;
    if benchmark.is_some() || gallery.is_some() || close.active() || photo.on {
        return;
    }
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let placing = session.as_ref().is_some_and(|session| session.is_placing());
    let in_battle = session.as_ref().is_some_and(|session| session.world().battle_active());
    if !(help.captures_input() || menu.captures_input()) {
        let ground = scene.ground();
        let cursor = window.cursor_position();
        let ray = cursor.and_then(|cursor| camera.viewport_to_world(view, cursor).ok());
        let orbit = &mut *orbit;
        let goal = &mut orbit.goal;
        let delta = motion.delta;
        // with companies selected in a battle, a right-drag forms them up instead
        let drawing = companies.as_ref().is_some_and(|c| c.wants_right());
        if buttons.pressed(MouseButton::Right) && !drawing {
            goal.yaw -= delta.x * 0.004;
            goal.pitch = (goal.pitch + delta.y * 0.004).clamp(0.03, 1.45);
            shape = (delta != Vec2::ZERO || hand.0.is_some()).then_some(SystemCursorIcon::Move);
        }
        let zoom = match scroll.unit {
            bevy::input::mouse::MouseScrollUnit::Line => scroll.delta.y * 0.12,
            bevy::input::mouse::MouseScrollUnit::Pixel => scroll.delta.y * 0.002,
        };
        let direction = |a, b| f32::from(keys.pressed(a)) - f32::from(keys.pressed(b));
        let dt = time.delta_secs() * prefs.camera_speed;
        let zoom = zoom + direction(KeyCode::Equal, KeyCode::Minus) * 1.4 * dt;
        let distance = (goal.distance * (-zoom).exp()).clamp(nearest(goal.pitch), FARTHEST);
        // The wheel goes towards what the pointer is on (not to the ends of the earth when that
        // is on the horizon).
        if scroll.delta.y != 0.0
            && distance != goal.distance
            && let Some(spot) = ray.and_then(|ray| ground.pick(ray))
        {
            let away = Vec3::new(spot.x, goal.centre.y, spot.y) - goal.centre;
            let spot = goal.centre + away.clamp_length_max(goal.distance * 2.5);
            goal.centre = zoom_about(goal.centre, spot, distance / goal.distance);
        }
        goal.distance = distance;
        goal.yaw += turn(&keys, placing) * 1.6 * dt;
        if !placing {
            goal.pitch = (goal.pitch + direction(KeyCode::PageUp, KeyCode::PageDown) * dt)
                .clamp(0.03, 1.45);
        }
        let forward = Vec3::new(-goal.yaw.sin(), 0.0, -goal.yaw.cos());
        let right = forward.cross(Vec3::Y);
        let hurry = if shift { 2.2 } else { 1.0 };
        let speed = goal.distance * 0.62 * hurry * dt;
        let along = f32::from(keys.any_pressed([KeyCode::KeyW, KeyCode::ArrowUp]))
            - f32::from(keys.any_pressed([KeyCode::KeyS, KeyCode::ArrowDown]));
        let across = f32::from(keys.any_pressed([KeyCode::KeyD, KeyCode::ArrowRight]))
            - f32::from(keys.any_pressed([KeyCode::KeyA, KeyCode::ArrowLeft]));
        goal.centre += (forward * along + right * across) * speed;
        // The ground is taken hold of, and the spot stays under the pointer.
        // (Shift and a click also send a chosen army.)
        let with_shift =
            shift && !placing && !in_battle && menu.army_selection().next().is_none();
        if buttons.just_pressed(MouseButton::Middle)
            || (with_shift && buttons.just_pressed(MouseButton::Left))
        {
            *grab = Grab {
                spot: ray.and_then(|ray| ground.pick(ray)).map(|at| {
                    Vec3::new(at.x, ground.height_afar(at).unwrap_or_default(), at.y)
                }),
                from: cursor.unwrap_or_default(),
                dragging: false,
            };
        }
        if let (Some(spot), Some(cursor), Some(ray)) = (grab.spot, cursor, ray) {
            if !grab.dragging && cursor.distance(grab.from) > DRAG_PIXELS {
                grab.dragging = true;
                goal.centre = orbit.centre;
            }
            if grab.dragging {
                shape = Some(SystemCursorIcon::Grabbing);
                if let Some(now) = on_plane(ray, spot.y, goal.distance * 8.0 + 200.0) {
                    let by = (spot - now).with_y(0.0);
                    goal.centre += by;
                    orbit.centre += by;
                }
            }
        }
        // An army on the march or the outer ring of a siege can be far from the hall.
        // The royal city lies farther still.
        goal.centre = ground.keep_in_view(goal.centre);
    }
    if !buttons.any_pressed([MouseButton::Middle, MouseButton::Left]) {
        *grab = Grab::default();
    }
    hand.set_if_neq(Hand(shape));
    if let Some(height) = scene.ground().height_afar(orbit.goal.centre.xz()) {
        orbit.goal.centre.y = height.max(0.0);
    }
    if smoothing.0 {
        orbit.ease(time.delta_secs().min(0.1));
    } else {
        orbit.snap();
    }
    let mut next = orbit.transform(scene.ground());
    next.translation += orbit.sway(time.delta_secs().min(0.1));
    if *transform != next {
        *transform = next;
    }
}

/// Which way the held keys turn the camera: 1 to the left, -1 to the right (the browser's camera.ts).
/// Home and End set heights while something is being placed.
fn turn(keys: &ButtonInput<KeyCode>, placing: bool) -> f32 {
    let held = |keys: &ButtonInput<KeyCode>, letters: &[KeyCode], other: KeyCode| {
        keys.any_pressed(letters.iter().copied()) || (!placing && keys.pressed(other))
    };
    f32::from(held(keys, &[KeyCode::KeyQ, KeyCode::KeyX], KeyCode::Home))
        - f32::from(held(keys, &[KeyCode::KeyE], KeyCode::End))
}

/// Whether the camera eases towards its goal (on unless `--no-camera-smoothing`).
#[derive(Resource)]
pub struct CameraSmoothing(pub bool);

#[derive(Component)]
pub(crate) struct CameraModeUi;

#[derive(Component)]
struct HiddenStrategyUi(Visibility);

fn hide_strategy_ui(
    mut commands: Commands,
    close: Res<crate::close_camera::CloseCamera>,
    photo: Res<crate::photo::Photo>,
    gallery: Option<Res<crate::landmarks::LandmarkShot>>,
    replay: Option<Res<crate::replay_viewer::Tape>>,
    test_hall: Option<Res<crate::test_hall::TestHall>>,
    mut roots: Query<
        (Entity, &mut Visibility, Option<&mut HiddenStrategyUi>),
        (With<Node>, Without<ChildOf>, Without<CameraModeUi>),
    >,
) {
    let hide = close.active() || photo.on || gallery.is_some() || replay.is_some() || test_hall.is_some();
    for (entity, mut visibility, saved) in &mut roots {
        if hide {
            match saved {
                Some(mut previous) if *visibility != Visibility::Hidden => previous.0 = *visibility,
                None => {
                    commands
                        .entity(entity)
                        .insert(HiddenStrategyUi(*visibility));
                }
                _ => {}
            }
            visibility.set_if_neq(Visibility::Hidden);
        } else if let Some(previous) = saved {
            if *visibility == Visibility::Hidden {
                visibility.set_if_neq(previous.0);
            }
            commands.entity(entity).remove::<HiddenStrategyUi>();
        }
    }
}

/// Where a point of the scene is on the screen.
pub(crate) trait OnScreen {
    fn on_screen(&self, view: &GlobalTransform, at: Vec3) -> Option<Vec2>;
}

impl OnScreen for Camera {
    /// A point level with the camera itself has no place: Bevy gives infinity, and quits when a label is put there.
    fn on_screen(&self, view: &GlobalTransform, at: Vec3) -> Option<Vec2> {
        self.world_to_viewport(view, at).ok().filter(|at| at.is_finite())
    }
}

/// How much smaller things look through this lens than through that of the view from above, for which the distances are at
/// which things get lighter. On foot the lens is wider, so what is nearer covers the same number of pixels; a photograph can
/// bring it closer.
pub(crate) fn shrinking(lens: &Projection) -> f32 {
    match lens {
        Projection::Perspective(lens) => (lens.fov * 0.5).tan() / 22.5_f32.to_radians().tan(),
        _ => 1.0,
    }
}

pub(crate) fn sample_benchmark(
    mut commands: Commands,
    benchmark: Option<ResMut<Benchmark>>,
    scene: Res<WorldScene>,
    models: Option<Res<PendingModels>>,
    native: Option<Res<crate::scene::PendingNativeBuildings>>,
    gallery: Option<Res<crate::landmarks::LandmarkShot>>,
    forest: Option<Res<crate::forest::PendingForest>>,
    ships: Option<Res<crate::ships::PendingShips>>,
    time: Res<Time<Real>>,
    (quality, graphics, options, photos): (
        Res<crate::graphics::Quality>,
        Res<crate::scene::Graphics>,
        Res<crate::renderer_options::RendererOptions>,
        Res<crate::pbr_textures::PhotoSets>,
    ),
    server: Res<AssetServer>,
    scenes: Query<(&WorldAssetRoot, Option<&WorldInstance>)>,
    spawner: Res<WorldInstanceSpawner>,
    mut cameras: Query<(&mut Orbit, &mut Transform)>,
    mut exit: MessageWriter<AppExit>,
    (close, film): (Res<crate::close_camera::CloseCamera>, Option<Res<crate::film::Film>>),
) {
    let Some(mut benchmark) = benchmark else {
        return;
    };
    if let Some(error) = gallery.as_ref().and_then(|view| view.error.as_ref()) {
        eprintln!("{error}");
        exit.write(AppExit::error());
        return;
    }
    if models.is_some()
        || native.is_some()
        || forest.is_some()
        || ships.is_some()
        || !photos.ready_for(options.resolve(
            *quality,
            &graphics,
            crate::renderer_options::Group::Textures,
        ))
        || gallery.as_ref().is_some_and(|view| !view.ready())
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
    // `--walk`: the first-person view keeps its own camera, and so does a film
    let on_foot = close.active() || film.is_some();
    if benchmark.still && gallery.is_none() && !on_foot {
        let centre =
            orbit.goal.centre + Vec3::new(benchmark.focus_offset.x, 0.0, benchmark.focus_offset.y);
        orbit.centre = centre;
        if let Some(height) = scene.ground().height_afar(centre.xz()) {
            orbit.centre.y = height.max(0.0);
        }
        let next = orbit.transform(scene.ground());
        if *transform != next {
            *transform = next;
        }
    }
    // (from the start: what comes into view only when the measuring begins is not ready to be drawn yet)
    if !benchmark.still && gallery.is_none() && !on_foot {
        let measured = if benchmark.warmup > 0 { 0 } else { benchmark.samples.len() + 1 };
        let progress = measured as f32 / benchmark.frames as f32;
        let start = *benchmark.start_yaw.get_or_insert(orbit.yaw);
        orbit.yaw = start + progress * 0.6;
        orbit.goal.yaw = orbit.yaw;
        // A start panel may have moved the view to what it shows.
        orbit.centre = orbit.goal.centre;
        if let Some(height) = scene.ground().height_afar(orbit.centre.xz()) {
            orbit.centre.y = height.max(0.0);
        }
        *transform = orbit.transform(scene.ground());
    }
    if benchmark.warmup > 0 {
        benchmark.warmup -= 1;
        return;
    }
    if benchmark.samples.is_empty() {
        println!("benchmark_ready_ms={:.0}", time.elapsed_secs_f64() * 1000.0);
    }
    benchmark.samples.push(time.delta_secs_f64() * 1000.0);
    if benchmark.samples.len() == benchmark.frames {
        benchmark.samples.sort_by(f64::total_cmp);
        let percentile =
            |p: f64| benchmark.samples[((benchmark.samples.len() - 1) as f64 * p).round() as usize];
        println!(
            "frames={} p50_ms={:.2} p95_ms={:.2} p99_ms={:.2} max_ms={:.2} over_50ms={}",
            benchmark.frames,
            percentile(0.50),
            percentile(0.95),
            percentile(0.99),
            // (one frame in a thousand is below the percentiles, but everybody sees the game stand still)
            percentile(1.0),
            benchmark.samples.iter().filter(|&&ms| ms > 50.0).count()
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

#[cfg(test)]
mod turn_tests {
    use super::*;

    #[test]
    fn zooming_keeps_the_pointers_spot_under_it() {
        let spot = Vec3::new(60.0, 0.0, -25.0);
        let mut orbit = Orbit::new(Vec3::ZERO, 0.4, 0.8, 145.0);
        let ratio = 0.55;
        orbit.goal.centre = zoom_about(orbit.goal.centre, spot, ratio);
        orbit.goal.distance *= ratio;
        // seen from the centre the spot keeps the same place in the picture on the way there
        let place = |orbit: &Orbit| (spot - orbit.centre) / orbit.distance;
        let before = place(&orbit);
        for _ in 0..40 {
            orbit.ease(1.0 / 60.0);
            assert!(place(&orbit).distance(before) < 0.004, "{}", place(&orbit));
        }
        assert!((orbit.distance - 145.0 * ratio).abs() < 0.5);
    }

    #[test]
    fn the_camera_comes_down_to_the_street_only_when_it_looks_along_it() {
        assert_eq!(nearest(0.03), 4.0);
        assert_eq!(nearest(1.2), 12.0);
        let level = Ray3d::new(Vec3::Y * 10.0, Dir3::X);
        assert!(on_plane(level, 0.0, 1e6).is_none(), "the horizon is nowhere");
    }

    #[test]
    fn turning_left_looks_left() {
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::KeyQ);
        // from looking north, a little to the left is north-west
        let yaw = turn(&keys, false) * 0.1;
        let forward = Vec3::new(-yaw.sin(), 0.0, -yaw.cos());
        assert!(forward.x < 0.0 && forward.z < 0.0, "{forward}");
        keys.press(KeyCode::End);
        assert_eq!(turn(&keys, false), 0.0);
        assert_eq!(turn(&keys, true), 1.0, "End sets a height while placing");
    }
}
