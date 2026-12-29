use bevy::{
    asset::RenderAssetUsages,
    camera::Exposure,
    light::{FogVolume, SunDisk},
    pbr::{DistanceFog, FogFalloff},
    prelude::*,
    render::{
        render_resource::{Extent3d, TextureDimension, TextureFormat},
        storage::ShaderBuffer,
    },
    shader::load_shader_library,
};

use crate::{
    colour_grade::SceneExposure,
    graphics::{DAY_EV100, NIGHT_EV100, PhysicalSky},
    session::Session,
};

/// Direct sunlight above the atmosphere, in lux, for the physical sky.
const SUNLIGHT: f32 = 128_000.0;
/// Far brighter than the real moon, so a village can be run by night.
const MOONLIGHT: f32 = 6_500.0;
/// Light from all round at night, so the sides turned from the moon keep their shape.
const NIGHT_FILL: f32 = 1_300.0;
const PLAIN_NIGHT_FILL: f32 = 1_400.0;

const DAY: u64 = 240;
const SEASON: u64 = 10 * DAY;
const YEAR: u64 = 4 * SEASON;
pub(crate) const NOON_SUN: f32 = 12_400.0;
const NOON_SKY: f32 = 560.0;
/// How much more than the plain sky light fills the shadows by day.
const SHADOW_FILL: f32 = 2.7;

pub(crate) fn noon_ambient() -> GlobalAmbientLight {
    GlobalAmbientLight {
        color: color(sun_at(0.5).sky),
        brightness: NOON_SKY,
        ..default()
    }
}

pub struct AtmospherePlugin;

impl Plugin for AtmospherePlugin {
    fn build(&self, app: &mut App) {
        load_shader_library!(app, "surface_weather.wesl");
        app.add_plugins(crate::sky::SkyPlugin)
            .init_resource::<WeatherState>()
            .add_systems(PreStartup, setup_scene_motion)
            .add_systems(Update, (weather, animate_scene, night_edges).chain());
    }
}

#[derive(Resource)]
pub(crate) struct SceneMotion {
    pub buffer: Handle<ShaderBuffer>,
    /// Snow, wetness and daylight as a picture of one pixel, for materials that share their bindings
    /// (`BuildingWeather`).
    pub climate: Handle<Image>,
    /// The light and the weather on the trees (`TreeLight`), in a picture for the same reason.
    pub trees: Handle<Image>,
    elapsed: f32,
    snowfall: f32,
    conditions: [f32; 5],
    wakes: Vec<[f32; 4]>,
}

impl SceneMotion {
    pub(crate) fn snow_cover(&self) -> f32 {
        self.conditions[1]
    }
    pub(crate) fn snowfall(&self) -> f32 {
        self.snowfall
    }
    pub(crate) fn autumn_leaves(&self) -> f32 {
        self.conditions[0]
    }
    pub(crate) fn wetness(&self) -> f32 {
        self.conditions[2]
    }
    pub(crate) fn night(&self) -> f32 {
        1.0 - self.conditions[3]
    }

    pub(crate) fn rain(&self) -> f32 {
        self.conditions[4]
    }

    /// Daylight, as the clouds' shade takes it.
    pub(crate) fn cloud_light(&self) -> f32 {
        self.conditions[3]
    }

    pub(crate) fn elapsed_seconds(&self) -> f32 {
        self.elapsed
    }
}

/// What all trees share: the clock of the wind, daylight for the clouds' shade and rain, the sun (with how far the spring
/// is in its fourth part), its light, the sky's, and how far the leaves have turned and snow lies.
#[derive(Default, PartialEq, Clone, Copy)]
pub(crate) struct TreeLight {
    pub elapsed: f32,
    pub cloud_light: f32,
    pub rain: f32,
    pub sun: Vec4,
    pub daylight: Vec3,
    pub sky: Vec3,
    pub seasons: Vec2,
}

impl TreeLight {
    const TEXELS: u32 = 5;

    /// The picture's bytes: five points of four half numbers. The clock is in two parts, or it would tick.
    pub(crate) fn bytes(&self) -> Vec<u8> {
        let turns = (self.elapsed / 8.0).floor();
        [
            Vec4::new(turns % 2048.0, self.elapsed - turns * 8.0, self.cloud_light, self.rain),
            self.sun,
            self.daylight.extend(0.0),
            self.sky.extend(0.0),
            self.seasons.extend(0.0).extend(0.0),
        ]
        .into_iter()
        .flat_map(|point| point.to_array())
        .flat_map(|value| half(value).to_le_bytes())
        .collect()
    }
}

/// A number in 16 bits, as graphics cards read them.
fn half(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = (bits >> 16 & 0x8000) as u16;
    match (bits >> 23 & 255) as i32 - 112 {
        ..=0 => sign,
        31.. => sign | 0x7bff,
        power => sign | ((power as u32) << 10 | bits >> 13 & 1023) as u16 + (bits >> 12 & 1) as u16,
    }
}

#[cfg(test)]
#[test]
fn half_numbers_keep_what_the_trees_need() {
    let back = |half: u16| {
        let (power, rest) = (i32::from(half >> 10 & 31), f32::from(half & 1023));
        let size = if power == 0 { 0.0 } else { (1.0 + rest / 1024.0) * 2f32.powi(power - 15) };
        if half >> 15 == 1 { -size } else { size }
    };
    for value in [0.0, 1.0, -1.0, 0.3333, -0.02, 7.996, 2047.0, 1e-9, 0.99999] {
        assert!((back(half(value)) - value).abs() <= value.abs() / 2048.0 + 1e-6, "{value}");
    }
    assert_eq!(back(half(1e9)), 65504.0);
}

/// The pixel of `SceneMotion::climate`.
fn climate([_, snow, wetness, cloud_light, _]: [f32; 5]) -> [u8; 4] {
    [snow, wetness, cloud_light, 0.0].map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn setup_scene_motion(
    mut commands: Commands,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut images: ResMut<Assets<Image>>,
) {
    let mut initial = vec![[0.0; 4]; 14];
    initial[0][1] = crate::water::tide(0.0);
    // Daylight, as `conditions` below: a village that opens paused by day never writes the buffer,
    // and its windows would glow.
    initial[1][1] = 1.0;
    let buffer = buffers.add(ShaderBuffer::from(initial));
    let conditions = [0.0, 0.0, 0.0, 1.0, 0.0];
    commands.insert_resource(SceneMotion {
        buffer,
        climate: images.add(Image::new(
            Extent3d::default(),
            TextureDimension::D2,
            climate(conditions).to_vec(),
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
        )),
        trees: images.add(Image::new(
            Extent3d { width: TreeLight::TEXELS, ..default() },
            TextureDimension::D2,
            TreeLight::default().bytes(),
            TextureFormat::Rgba16Float,
            RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
        )),
        elapsed: 0.0,
        snowfall: 0.0,
        conditions,
        wakes: Vec::new(),
    });
}

fn animate_scene(
    session: Option<NonSend<Session>>,
    time: Res<Time>,
    weather: Res<WeatherState>,
    mut motion: ResMut<SceneMotion>,
    (mut buffers, mut images): (ResMut<Assets<ShaderBuffer>>, ResMut<Assets<Image>>),
    vessels: Query<(&Transform, &Visibility), With<crate::water::Wake>>,
    camera: Option<Single<&Transform, With<Camera3d>>>,
    quality: Res<crate::graphics::Quality>,
) {
    let Some(session) = session else { return };
    let conditions = [
        weather.autumn,
        weather.snow,
        weather.wetness,
        weather.cloud_light,
        weather.rain,
    ];
    let elapsed = if session.is_running() {
        motion.elapsed + time.delta_secs().min(0.1)
    } else {
        motion.elapsed
    };
    let mut wakes = Vec::new();
    if matches!(
        *quality,
        crate::graphics::Quality::High | crate::graphics::Quality::Ultra
    ) && let Some(camera) = camera
    {
        let world = session.world();
        let origin = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
        let eye = camera.translation.xz();
        let mut sources = Vec::new();
        for (transform, visibility) in &vessels {
            if *visibility != Visibility::Hidden {
                let at = transform.translation.xz();
                let direction = (transform.rotation * Vec3::Z).xz().normalize_or_zero();
                sources.push((at, direction));
            }
        }
        for bridge in crate::scene::spans(world).chunks_exact(10) {
            let centre = Vec2::new(bridge[1], bridge[2]) - origin;
            let span = Vec2::from_angle(bridge[3]) * (bridge[4] * 0.21);
            sources.extend([(centre - span, Vec2::ZERO), (centre + span, Vec2::ZERO)]);
        }
        sources.retain(|(at, _)| at.distance_squared(eye) < 120.0 * 120.0);
        sources
            .sort_by(|(a, _), (b, _)| a.distance_squared(eye).total_cmp(&b.distance_squared(eye)));
        wakes.extend(
            sources
                .into_iter()
                .take(12)
                .map(|(at, direction)| [at.x, at.y, direction.x, direction.y]),
        );
    }
    if elapsed == motion.elapsed && conditions == motion.conditions && wakes == motion.wakes {
        return;
    }
    if climate(conditions) != climate(motion.conditions)
        && let Some(mut picture) = images.get_mut(&motion.climate)
    {
        picture.data = Some(climate(conditions).to_vec());
    }
    motion.elapsed = elapsed;
    motion.snowfall = weather.snowfall;
    motion.conditions = conditions;
    motion.wakes = wakes;
    if let Some(mut buffer) = buffers.get_mut(&motion.buffer) {
        buffer.clear();
        let [autumn, snow, wetness, cloud_light, rain] = conditions;
        buffer.extend([
            [elapsed, crate::water::tide(elapsed), autumn, snow],
            [wetness, cloud_light, rain, motion.wakes.len() as f32],
        ]);
        buffer.extend(motion.wakes.iter().copied());
        buffer.extend(std::iter::repeat_n([0.0; 4], 12 - motion.wakes.len()));
    }
}

pub(crate) fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(crate) fn snow(tick: u64) -> f32 {
    let season = (tick % YEAR) as f32 / SEASON as f32;
    let winter = if season < 1.0 { season + 4.0 } else { season };
    smooth(3.0, 3.15, winter) * (1.0 - smooth(3.8, 4.015, winter))
}

pub(crate) fn autumn(tick: u64) -> f32 {
    let season = (tick % YEAR) as f32 / SEASON as f32;
    smooth(2.05, 2.5, season) * (1.0 - smooth(3.05, 3.3, season))
}

pub(crate) fn rain(tick: u64) -> f32 {
    let time = tick % YEAR;
    let day = time / DAY;
    let season = (time / SEASON) as usize;
    let random = |n: f64| {
        let value = (day as f64 * 127.1 + n * 311.7).sin() * 43_758.5453;
        (value - value.floor()) as f32
    };
    if season == 3 || random(1.0) > [0.45, 0.25, 0.5][season] {
        return 0.0;
    }
    let start = 0.1 + random(2.0) * 0.6;
    let end = start + 0.1 + random(3.0) * 0.18;
    let time_in_day = (time % DAY) as f32 / DAY as f32;
    (0.55 + 0.45 * random(4.0))
        * smooth(start, start + 0.04, time_in_day)
        * (1.0 - smooth(end, end + 0.05, time_in_day))
}

#[derive(Resource, Default)]
struct WeatherState {
    phase: Option<f32>,
    snow: f32,
    snowfall: f32,
    autumn: f32,
    rain: f32,
    wetness: f32,
    cloud_light: f32,
    /// How far the camera stood from what it looks at.
    height: f32,
}

/// How thick the haze is for a camera this far up. Haze lies low: seen from a mountain the land
/// below is clear, while the same distance along the ground is lost in it. Without this the whole
/// country was one blue plain at night from high up.
fn thin_air(height: f32) -> f32 {
    (360.0 / height.max(1.0)).clamp(0.3, 1.0)
}

#[allow(clippy::too_many_arguments)]
fn weather(
    session: Option<NonSend<Session>>,
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    physical: Res<PhysicalSky>,
    mut state: ResMut<WeatherState>,
    mut light: Single<(&mut DirectionalLight, &mut Transform, Option<&mut SunDisk>)>,
    mut fog: Single<&mut DistanceFog>,
    mut grade: Query<&mut SceneExposure>,
    mut exposure: Query<&mut Exposure>,
    mut haze: Query<&mut FogVolume, With<crate::graphics::GroundHaze>>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut clear: ResMut<ClearColor>,
    mut backdrop: ResMut<crate::sky::SkyLight>,
    orbit: Option<Single<&crate::camera::Orbit>>,
) {
    let Some(session) = session else { return };
    let tick = session.world().tick();
    let height = orbit.map_or(0.0, |orbit| orbit.distance());
    let fraction = if session.is_running() {
        fixed.overstep_fraction()
    } else {
        0.0
    };
    let phase = day_phase(tick, fraction);
    let mut rain = rain(tick);
    state.snow = snow(tick);
    let snowfall_time = (tick % (DAY * 3)) as f32 / DAY as f32;
    state.snowfall = state.snow
        * (smooth(0.13, 0.41, snowfall_time) * (1.0 - smooth(0.8, 1.15, snowfall_time))
            + 0.66 * smooth(1.63, 1.86, snowfall_time) * (1.0 - smooth(2.08, 2.45, snowfall_time)));
    match PHOTO_WEATHER.load(std::sync::atomic::Ordering::Relaxed) {
        1 => {
            rain = 0.0;
            state.snowfall = 0.0;
            // (not the last patches of a thaw either)
            if state.snow < 0.05 {
                state.snow = 0.0;
            }
        }
        2 => {
            rain = 1.0;
            state.snowfall = 0.0;
        }
        3 => {
            rain = 0.0;
            state.snow = 1.0;
            state.snowfall = 0.9;
        }
        _ => {}
    }
    state.autumn = autumn(tick);
    let wet_rate = if rain > state.wetness { 0.35 } else { 0.02 };
    state.wetness += (rain - state.wetness) * (time.delta_secs() * wet_rate).clamp(0.0, 1.0);
    // (settings that were just applied put the camera back to broad daylight, also when time stands still at night)
    let anew = physical.is_changed() || grade.iter_mut().any(|grade| grade.is_changed()) || exposure.iter_mut().any(|exposure| exposure.is_changed());
    if !anew
        && state
            .phase
            .is_some_and(|previous| (previous - phase).abs() < 0.0008)
        && (state.rain - rain).abs() < 0.01
        && (rain != 0.0 || state.rain == 0.0)
        && (thin_air(state.height) - thin_air(height)).abs() < 0.01
    {
        return;
    }
    state.phase = Some(phase);
    state.rain = rain;
    state.height = height;
    let Sun {
        ray,
        sky_sun,
        daylight,
        warm,
        night,
        sky,
    } = sun_at(phase);
    state.cloud_light = 1.0 - night;
    for mut grade in &mut grade {
        grade.multiplier = SceneExposure::from_night(night).multiplier;
    }
    if physical.0 {
        // Bevy's atmosphere reddens and dims a low sun by itself, so the light stays white
        // at real strength. Once the sun is well below the horizon the moon takes over,
        // opposite it in the sky; the swap happens while both are dark.
        let sun_up = smooth(-0.07, 0.03, sky_sun.y);
        let (toward, illuminance, tint) = if sky_sun.y > -0.07 {
            (sky_sun, SUNLIGHT * sun_up * (1.0 - 0.8 * rain), Vec3::ONE)
        } else {
            let moon_up = smooth(-0.07, -0.25, sky_sun.y);
            (
                -sky_sun,
                MOONLIGHT * moon_up * (1.0 - 0.6 * rain),
                Vec3::new(0.5, 0.6, 1.0),
            )
        };
        light.0.color = color(tint);
        light.0.illuminance = illuminance;
        if let Some(disk) = light.2.as_mut() {
            // The star layer paints the moon; the atmosphere only draws the sun's disc.
            disk.intensity = if sky_sun.y > -0.07 { 1.0 } else { 0.0 };
        }
        *light.1 = Transform::from_translation(toward).looking_at(Vec3::ZERO, Vec3::Y);
        for mut exposure in &mut exposure {
            exposure.ev100 = DAY_EV100.lerp(NIGHT_EV100, night) - 1.3 * rain;
        }
        // Morning mist after sunrise, and rain, thicken the haze the light shafts shine through.
        let mist = smooth(0.2, 0.26, phase) * (1.0 - smooth(0.3, 0.42, phase));
        for mut volume in &mut haze {
            volume.density_factor = 0.0004 + 0.006 * mist + 0.01 * rain;
            volume.fog_color = color(Vec3::new(1.0, 0.97, 0.92).lerp(Vec3::splat(0.85), rain));
        }
    } else {
        light.0.color = color(daylight);
        light.0.illuminance =
            (NOON_SUN - warm * 3_900.0).lerp(MOONLIGHT, night) * (1.0 - 0.72 * rain);
        *light.1 = Transform::from_translation(ray).looking_at(Vec3::ZERO, Vec3::Y);
    }
    let night_fog = Vec3::new(0.05, 0.08, 0.17);
    let haze = Vec3::new(0.58 + warm * 0.2, 0.67 - warm * 0.1, 0.78 - warm * 0.2)
        .lerp(night_fog, night)
        .lerp(
            Vec3::new(0.52, 0.55, 0.58).lerp(night_fog, night),
            0.65 * rain,
        );
    let moon = if physical.0 { -sky_sun } else { ray };
    let backdrop_light = crate::sky::SkyLight::new(sky_sun, moon, night, haze, rain);
    *backdrop = if physical.0 {
        backdrop_light
            .with_physical_clouds(light.0.color.to_linear().to_vec3() * light.0.illuminance)
    } else {
        backdrop_light
    };
    fog.color = color(haze);
    // Haze lit by the sun: looking toward it, the distance glows warm instead of staying a flat grey-blue.
    fog.directional_light_color = color(daylight * (0.14 * (1.0 - night) * (1.0 - rain)));
    fog.directional_light_exponent = 40.0;
    // The physical sky adds its own aerial perspective, so its haze is lighter.
    let haze_scale = if physical.0 { 0.55 } else { 1.0 };
    fog.falloff = FogFalloff::ExponentialSquared {
        density: (0.0016 + 0.0042 * rain) * haze_scale * thin_air(height),
    };
    ambient.color = color(sky);
    ambient.brightness = if physical.0 {
        // The atmosphere's environment light does this job, but under a forest canopy the ground is lit by almost
        // nothing else: by day keep a real fill so shade reads as shade, not as a black floor.
        NIGHT_FILL + 5_000.0 * (1.0 - night) * (1.0 - 0.3 * rain)
    } else {
        // The browser's sky environment and hemisphere light fill the faces turned away from the sun.
        // (a fuller fill by day: shadows under trees and walls are dim, not black)
        (NOON_SKY * SHADOW_FILL).lerp(PLAIN_NIGHT_FILL, night) * (1.0 - 0.15 * rain)
    };
    clear.0 = fog.color;
}

/// The warm vignette at the screen's edges (the browser's) turns a deep blue at night, where the
/// brown would lie over the dark as a haze.
fn night_edges(
    motion: Res<SceneMotion>,
    photo: Res<crate::photo::Photo>,
    mut all: Query<&mut crate::colour_grade::Edges>,
) {
    if photo.cinema {
        return;
    }
    let edge = Color::srgb_u8(38, 27, 12).mix(&Color::srgb_u8(7, 11, 26), motion.night());
    for mut edges in &mut all {
        if edges.colour != edge {
            edges.colour = edge;
        }
    }
}

/// The hour photo mode holds the light at (photo.rs), as f32 bits; NaN when the game's clock
/// rules.
static PHOTO_WEATHER: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub(crate) fn set_photo_weather(weather: Option<u8>) {
    PHOTO_WEATHER.store(
        weather.map_or(0, |mode| mode + 1),
        std::sync::atomic::Ordering::Relaxed,
    );
}

static PHOTO_PHASE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x7fc0_0000);

pub(crate) fn set_photo_phase(phase: Option<f32>) {
    PHOTO_PHASE.store(
        phase.unwrap_or(f32::NAN).to_bits(),
        std::sync::atomic::Ordering::Relaxed,
    );
}

pub(crate) fn photo_phase() -> Option<f32> {
    let p = f32::from_bits(PHOTO_PHASE.load(std::sync::atomic::Ordering::Relaxed));
    (!p.is_nan()).then_some(p)
}

/// The time of day (0..1, 0.5 noon), or the hour photo mode holds.
pub(crate) fn day_phase(tick: u64, fraction: f32) -> f32 {
    photo_phase()
        .unwrap_or_else(|| ((tick % DAY) as f32 / DAY as f32 + fraction / DAY as f32 + 0.3).fract())
}

pub(crate) struct Sun {
    pub ray: Vec3,
    pub sky_sun: Vec3,
    pub daylight: Vec3,
    pub night: f32,
    pub warm: f32,
    pub sky: Vec3,
}

pub(crate) fn sun_at(phase: f32) -> Sun {
    // A summer-noon peak of 46 degrees, not 52: longer shadows and a warmer light all day, as in the reference pictures.
    let elevation = 46.0 * (std::f32::consts::TAU * (phase - 0.25)).sin();
    let night = 1.0 - smooth(-9.0, 7.0, elevation);
    let warm = 1.0 - (elevation / 40.0).clamp(0.0, 1.0);
    let azimuth = (90.0 + (phase - 0.25) * 360.0).to_radians();
    let sky_elevation = elevation.to_radians();
    let sky_sun = Vec3::new(
        azimuth.sin() * sky_elevation.cos(),
        sky_elevation.sin(),
        azimuth.cos() * sky_elevation.cos(),
    );
    let light_elevation = if elevation > 3.0 {
        elevation
    } else {
        3.0 + (3.0 - elevation) * 0.5
    }
    .to_radians();
    let ray = Vec3::new(
        azimuth.sin() * light_elevation.cos(),
        light_elevation.sin(),
        azimuth.cos() * light_elevation.cos(),
    );
    let daylight =
        Vec3::new(1.0, 0.945 - warm * 0.2, 0.85 - warm * 0.38).lerp(Vec3::new(0.5, 0.6, 1.0), night);

    let sky = Vec3::new(0.66, 0.77, 0.93).lerp(Vec3::new(0.35, 0.44, 0.72), night);
    Sun {
        ray,
        sky_sun,
        daylight,
        night,
        warm,
        sky,
    }
}

fn color(rgb: Vec3) -> Color {
    Color::linear_rgb(rgb.x, rgb.y, rgb.z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_land_stays_visible_from_high_up() {
        let seen = |far: f32| (-(0.0016 * thin_air(far) * far).powi(2)).exp();
        assert!(seen(900.0) > 0.65, "{}", seen(900.0));
        assert_eq!(thin_air(200.0), 1.0, "near the ground nothing changes");
    }

    #[test]
    fn winter_snow_melts_by_the_next_spring_day() {
        assert!(snow(0) < 0.015);
        assert_eq!(snow(DAY), 0.0);
        assert!((rain(342) - 0.722_562_1).abs() < 0.000_1);
        assert_eq!(snow(342), 0.0);
        assert_eq!(snow(7950), 1.0);
        assert_eq!(rain(7950), 0.0);
        assert_eq!(autumn(4800), 0.0);
        assert_eq!(autumn(6000), 1.0);
        assert_eq!(autumn(8000), 0.0);
    }
}
