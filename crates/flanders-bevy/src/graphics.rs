//! Display quality presets.
//!
//! Low, Medium and High use the game's own painted lighting; Low and Medium with smaller geometry budgets.
//! High adds ambient occlusion, water that mirrors, finer trees and textures, and shadow cascades that
//! follow the camera out to map height. It has to stay above 40 frames a second on a laptop.
//!
//! Ultra leaves the painted light behind for Bevy's physically based lighting, with bloom: the sky is Bevy's scattering atmosphere, the sun and moon
//! shine at real illuminance through a camera exposure, the atmosphere lights
//! every surface as an environment map (blue from above, warm round the sun,
//! reflected in still water), and Bevy's filmic tonemapper replaces the
//! game's colour grade. It also has contact shadows and fog with light shafts.

mod loading;

use std::{fs, path::PathBuf};

use bevy::{
    anti_alias::{
        contrast_adaptive_sharpening::ContrastAdaptiveSharpening,
        smaa::{Smaa, SmaaPreset},
    },
    camera::Exposure,
    core_pipeline::{
        prepass::{DepthPrepass, NormalPrepass},
        tonemapping::{DebandDither, Tonemapping},
    },
    light::{
        Atmosphere, AtmosphereEnvironmentMapLight, CascadeShadowConfig, CascadeShadowConfigBuilder,
        DirectionalLightShadowMap, EnvironmentMapLight, FogVolume, GeneratedEnvironmentMapLight,
        ShadowFilteringMethod, SunDisk, VolumetricFog, VolumetricLight,
        atmosphere::ScatteringMedium,
    },
    pbr::{
        AtmosphereSettings, ContactShadows, ScreenSpaceAmbientOcclusion,
        ScreenSpaceAmbientOcclusionQualityLevel, ScreenSpaceTransmission,
        ScreenSpaceTransmissionQuality,
    },
    post_process::{
        bloom::{Bloom, BloomCompositeMode, BloomPrefilter},
    },
    prelude::*,
    render::{
        renderer::RenderDevice,
        view::{ColorGrading, ColorGradingGlobal, ColorGradingSection},
    },
};
use serde::{Deserialize, Serialize};

use crate::{
    camera::Orbit,
    colour_grade::SceneExposure,
    renderer_options::{self, Group, RendererOptions},
    scene::Graphics,
    ui_fonts::UiFonts,
};

/// Whether the scene is lit with Bevy's physical sky (Ultra) rather than the game's own painted light.
#[derive(Resource, Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct PhysicalSky(pub bool);

/// Camera exposure (EV100) by day and by night under the physical sky. By night it is the engine's own, as below Ultra:
/// lamps and windows then shine as brightly there.
pub(crate) const DAY_EV100: f32 = 13.0;
/// The sun's size for Ultra's soft shadows (PCSS), in shadow-map terms: larger is softer.
const SUN_SOFTNESS: f32 = 3.0;
const SUN_SHADOW_RESOLUTION: u32 = 2048;
pub(crate) const NIGHT_EV100: f32 = 9.7;

/// The ground haze that the light shafts of Ultra shine through.
#[derive(Component)]
pub(crate) struct GroundHaze;

#[derive(Resource, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Low,
    #[default]
    Medium,
    High,
    Ultra,
}

impl Quality {
    pub const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Ultra];

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|quality| quality.name().eq_ignore_ascii_case(name))
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::Ultra => "Ultra",
        }
    }

    fn shadow_maps(self) -> bool {
        self != Self::Low
    }

    /// Native effects beyond the browser presets.
    pub(crate) fn enhanced(self) -> bool {
        matches!(self, Self::High | Self::Ultra)
    }

    /// Whether the light comes from Bevy's physical sky. High had it too, but it took more than a
    /// third of the frame there and washed the colours out: High now is Medium's light with finer
    /// trees, textures, shade in the corners and water that mirrors.
    fn physical(self) -> bool {
        self == Self::Ultra
    }

    pub(crate) fn for_renderer(self, graphics: &Graphics) -> Self {
        if graphics.software { Self::Low } else { self }
    }

    pub(crate) fn grass_budget(self) -> (f32, usize, f32) {
        match self {
            Self::Low => (60.0, 4_000, 1.25),
            Self::Medium => (115.0, 9_000, 1.25),
            Self::High => (160.0, 40_000 / 9, 0.95),
            Self::Ultra => (220.0, 120_000 / 9, 0.68),
        }
    }

    pub(crate) fn forest_detail(self) -> f32 {
        [0.55, 0.8, 1.0, 1.45][self as usize]
    }

    pub(crate) fn terrain_detail(self) -> f32 {
        [0.45, 0.7, 1.0, 1.25][self as usize]
    }

    pub(crate) fn reflection_steps(self) -> u32 {
        [0, 0, 24, 40][self as usize]
    }

    pub(crate) fn particle_density(self) -> f32 {
        [0.25, 0.5, 1.0, 2.0][self as usize]
    }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Saved {
    quality: Option<Quality>,
}

fn settings_path() -> Option<PathBuf> {
    crate::construction::realm_guide::settings_directory()
        .map(|dir| dir.join("native-graphics.json"))
}

/// The saved preset; none when nobody chose one yet (`card_memory.rs` then takes what suits the card).
pub fn load() -> Option<Quality> {
    settings_path()
        .and_then(|path| fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice::<Saved>(&bytes).ok())
        .and_then(|saved| saved.quality)
}

pub(crate) fn save(quality: Quality) {
    let Some(path) = settings_path() else { return };
    let bytes = serde_json::to_vec(&Saved {
        quality: Some(quality),
    })
    .expect("graphics settings serialize");
    let written = path
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| crate::storage::replace_snapshot(&path, &bytes));
    if let Err(error) = written {
        warn!(
            "Could not save graphics settings to {}: {error}",
            path.display()
        );
    }
}

pub struct GraphicsPlugin;

impl Plugin for GraphicsPlugin {
    fn build(&self, app: &mut App) {
        loading::register(app);
        app.init_resource::<PhysicalSky>()
            .init_resource::<QualityTransition>()
            .add_systems(Startup, spawn_atmosphere)
            .add_systems(PostStartup, apply_quality)
            .add_systems(
                Update,
                (
                    open_display_settings,
                    switch_quality,
                    loading::paint,
                    apply_quality.run_if(
                        resource_changed::<Quality>.or_else(resource_changed::<RendererOptions>),
                    ),
                    follow_camera,
                )
                    .chain(),
            );
    }
}

fn open_display_settings(
    keys: Res<ButtonInput<KeyCode>>,
    transition: Res<QualityTransition>,
    mut settings: ResMut<crate::settings::SettingsScreen>,
) {
    if keys.just_pressed(KeyCode::F10) && !transition.active() {
        settings.show_display();
    }
}

#[derive(Resource, Default)]
pub(crate) struct QualityTransition(Option<Switch>);

enum Switch {
    Requested(Quality, bool),
    Covered(Quality, bool, Entity, u8),
    Applying(Entity, u8),
    Settled(Entity, u8),
}

impl QualityTransition {
    pub(crate) fn active(&self) -> bool {
        self.0.is_some()
    }

    /// A preset asked for that is not being applied yet. On the title screen there is no village to redraw, so it is
    /// put in place without the cover.
    pub(crate) fn take_request(&mut self) -> Option<(Quality, bool)> {
        let Some(Switch::Requested(quality, reset_custom)) = self.0 else {
            return None;
        };
        self.0 = None;
        Some((quality, reset_custom))
    }

    pub(crate) fn request(&mut self, quality: Quality, reset_custom: bool) {
        if !self.active() {
            self.0 = Some(Switch::Requested(quality, reset_custom));
        }
    }
}

fn switch_quality(
    mut commands: Commands,
    mut transition: ResMut<QualityTransition>,
    mut quality: ResMut<Quality>,
    mut options: ResMut<RendererOptions>,
    graphics: Res<Graphics>,
    photos: Res<crate::pbr_textures::PhotoSets>,
    fonts: Res<UiFonts>,
    backdrop: Res<loading::Backdrop>,
    native: Option<Res<crate::scene::PendingNativeBuildings>>,
) {
    let Some(switch) = transition.0.take() else {
        return;
    };
    transition.0 = match switch {
        Switch::Requested(target, reset) => {
            let overlay = loading::spawn(&mut commands, &fonts, &backdrop, target);
            Some(Switch::Covered(target, reset, overlay, 2))
        }
        Switch::Covered(target, reset, overlay, frames) if frames > 0 => {
            Some(Switch::Covered(target, reset, overlay, frames - 1))
        }
        Switch::Covered(target, reset, overlay, _) => {
            if reset {
                options.use_preset();
            }
            *quality = target;
            save(target);
            renderer_options::persist(&mut commands);
            Some(Switch::Applying(overlay, 3))
        }
        Switch::Applying(overlay, frames) if frames > 0 => {
            Some(Switch::Applying(overlay, frames - 1))
        }
        Switch::Applying(overlay, _)
            if native.is_some()
                || !photos.ready_for(options.resolve(*quality, &graphics, Group::Textures)) =>
        {
            Some(Switch::Applying(overlay, 0))
        }
        Switch::Applying(overlay, _) => Some(Switch::Settled(overlay, 2)),
        Switch::Settled(overlay, frames) if frames > 0 => {
            Some(Switch::Settled(overlay, frames - 1))
        }
        Switch::Settled(overlay, _) => {
            commands.entity(overlay).despawn();
            None
        }
    };
}

/// How the colours of Ultra are graded: how many stops brighter, how strong the colours, and how much contrast.
fn ultra_colours(stops: f32, saturation: f32, contrast: f32) -> ColorGrading {
    let section = ColorGradingSection { contrast, ..default() };
    ColorGrading {
        global: ColorGradingGlobal { exposure: stops, post_saturation: saturation, ..default() },
        shadows: section,
        midtones: section,
        highlights: section,
    }
}

/// The planet's atmosphere. It is only drawn for cameras that carry `AtmosphereSettings`.
fn spawn_atmosphere(mut commands: Commands, mut media: ResMut<Assets<ScatteringMedium>>) {
    let medium = media.add(ScatteringMedium::earth(256, 256));
    commands.spawn(Atmosphere {
        // Flanders' fields and woods are darker than the planet-wide default.
        ground_albedo: Vec3::new(0.18, 0.22, 0.14),
        ..Atmosphere::earth(medium)
    });
    // A layer of haze over the map for the light shafts of Ultra; thin until the weather thickens it.
    // The village is drawn round the origin and the camera sees 1600 units at most.
    let size = Vec2::splat(3200.0);
    commands.spawn((
        GroundHaze,
        FogVolume {
            density_factor: 0.0,
            // Haze scatters light; it hardly absorbs any. With Bevy's default absorption the long
            // paths of a low view through it turned the horizon into a brown wall.
            absorption: 0.02,
            ..default()
        },
        Transform::from_xyz(0.0, 30.0, 0.0).with_scale(Vec3::new(size.x, 70.0, size.y)),
        Visibility::Hidden,
    ));
}

/// Adds or removes the camera and light components for the current preset.
fn apply_quality(
    mut commands: Commands,
    graphics: Res<Graphics>,
    quality: Res<Quality>,
    custom: Res<RendererOptions>,
    mut physical: ResMut<PhysicalSky>,
    shadow_map: ResMut<DirectionalLightShadowMap>,
    device: Res<RenderDevice>,
    cameras: Query<Entity, With<Camera3d>>,
    mut lights: Query<(Entity, &mut DirectionalLight)>,
    mut haze: Query<&mut Visibility, With<GroundHaze>>,
) {
    let shadow_quality = custom.resolve(*quality, &graphics, Group::Shadows);
    let water_quality = custom.resolve(*quality, &graphics, Group::Water);
    let quality = quality.for_renderer(&graphics);
    // Keep a single atlas resolution across live preset changes. A four-cascade
    // 4096² atlas uses 256 MiB before the render cache's previous textures.
    let adapter_limit = device.limits().max_texture_dimension_2d;
    let size = SUN_SHADOW_RESOLUTION.min(adapter_limit) as usize;
    shadow_map
        .map_unchanged(|map| &mut map.size)
        .set_if_neq(size);
    let shadows = shadow_quality.shadow_maps();
    let sky = quality.physical();
    let shafts = quality == Quality::Ultra;
    physical.set_if_neq(PhysicalSky(sky));
    for (entity, mut light) in &mut lights {
        light.shadow_maps_enabled = shadows;
        light.contact_shadows_enabled = shafts && shadow_quality == Quality::Ultra;
        // Ultra: soft sun shadows (PCSS) whose edges widen with the distance to what casts them.
        // Their noise is averaged out by TAA (see below).
        light.soft_shadow_size =
            (shafts && shadow_quality == Quality::Ultra).then_some(SUN_SOFTNESS);
        let mut entity = commands.entity(entity);
        if sky {
            entity.insert(SunDisk::EARTH);
        } else {
            entity.remove::<SunDisk>();
        }
        if shafts {
            entity.insert(VolumetricLight);
        } else {
            entity.remove::<VolumetricLight>();
        }
    }
    for mut visibility in &mut haze {
        *visibility = if shafts {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    for camera in &cameras {
        let mut camera = commands.entity(camera);
        if sky {
            camera.insert((
                SceneExposure {
                    tonemap: 0,
                    ..SceneExposure::from_night(0.0)
                },
                AtmosphereSettings {
                    // The map is a few kilometres across at most; spend the slices where the town is.
                    aerial_view_lut_max_distance: 6_000.0,
                    ..default()
                },
                // The sky's ambient and reflection map is filtered every frame; at 128 that filtering
                // measured about 10 ms of GPU on High (irradiance 7.9, radiance 1.2, downsampling 1.1),
                // the atmosphere dispatch itself 0.09. A quarter of the texels is plenty for ambient light.
                AtmosphereEnvironmentMapLight {
                    size: UVec2::splat(if shafts { 128 } else { 64 }),
                    ..default()
                },
                // (No `AutoExposure`: it brings the average of every picture close to white. The weather sets the exposure.)
                Exposure { ev100: DAY_EV100 },
                ultra_colours(-0.3, 1.25, 1.05),
                Tonemapping::TonyMcMapface,
                DebandDither::Enabled,
            ));
        } else {
            camera
                .remove::<(
                    AtmosphereSettings,
                    AtmosphereEnvironmentMapLight,
                    GeneratedEnvironmentMapLight,
                    EnvironmentMapLight,
                    Exposure,
                )>()
                .insert((
                    ColorGrading::default(),
                    SceneExposure {
                        smooth_edges: u32::from(quality != Quality::Ultra && !graphics.software),
                        ..SceneExposure::from_night(0.0)
                    },
                    Tonemapping::None,
                    DebandDither::Disabled,
                ));
        }
        if shafts {
            camera.insert(VolumetricFog {
                ambient_intensity: 0.0,
                step_count: 48,
                ..default()
            });
        } else {
            camera.remove::<VolumetricFog>();
        }
        if quality.enhanced() {
            if quality == Quality::Ultra {
                // (Not `TemporalAntiAliasing`: trees and grass are not in the prepass it goes by, and vanished.)
                camera.insert((Smaa { preset: SmaaPreset::Ultra }, ShadowFilteringMethod::Gaussian));
            } else {
                camera
                    .remove::<Smaa>()
                    // (the edges are smoothed where the colours are graded, in the same go: SMAA took 3 ms)
                    .insert(ShadowFilteringMethod::Hardware2x2);
            }
            camera.insert((
                ScreenSpaceAmbientOcclusion {
                    quality_level: if quality == Quality::Ultra {
                        ScreenSpaceAmbientOcclusionQualityLevel::High
                    } else {
                        ScreenSpaceAmbientOcclusionQualityLevel::Medium
                    },
                    ..default()
                },
                // The opaque scene copied before the water draws: its reflections are traced in it (water.wesl).
                ScreenSpaceTransmission {
                    steps: 1,
                    quality: ScreenSpaceTransmissionQuality::Low,
                },
            ));
            if sky {
                // Only light far past white glows: lit windows, fires, the sun on snow and water.
                camera.insert(Bloom {
                    intensity: 0.06,
                    prefilter: BloomPrefilter {
                        threshold: 0.9,
                        threshold_softness: 0.35,
                    },
                    composite_mode: BloomCompositeMode::Additive,
                    ..Bloom::NATURAL
                });
            } else {
                camera.remove::<Bloom>();
            }
            if shafts && shadow_quality == Quality::Ultra {
                camera.insert(ContactShadows {
                    linear_steps: 16,
                    thickness: 0.16,
                    length: 0.60,
                });
            } else {
                camera.remove::<ContactShadows>();
            }
        } else {
            camera
                .remove::<(
                    Smaa,
                    ScreenSpaceAmbientOcclusion,
                    ScreenSpaceTransmission,
                    ContactShadows,
                    Bloom,
                    DepthPrepass,
                    NormalPrepass,
                )>()
                // The edges are smoothed where the colours are graded, as on High. Two samples a pixel took two
                // milliseconds more over a large village on an integrated GPU, and flickered more in flight. The shadow
                // maps are sharp enough to do without the soft filter, which takes nine samples for each pixel.
                .insert(ShadowFilteringMethod::Hardware2x2);
        }
        // (No `OcclusionCulling`: with it buildings in plain sight were missing for seconds after a village opened, and it
        // saved half a millisecond.)
        if water_quality.enhanced() && !quality.enhanced() {
            camera.insert((
                DepthPrepass,
                ScreenSpaceTransmission {
                    steps: 1,
                    quality: ScreenSpaceTransmissionQuality::Low,
                },
            ));
        }
        // Sharpening offsets the softness of smoothed edges and of upscaling; a picture at full resolution
        // does not need it, and the extra full-screen pass is costly on integrated GPUs.
        if quality == Quality::Ultra || custom.scale() < 100 {
            camera.insert(ContrastAdaptiveSharpening {
                sharpening_strength: 0.35,
                ..default()
            });
        } else {
            camera.remove::<ContrastAdaptiveSharpening>();
        }
    }
}

/// Shadow cascades follow the orbit distance so they cover the town from map height.
fn follow_camera(
    quality: Res<Quality>,
    custom: Res<RendererOptions>,
    graphics: Res<Graphics>,
    orbit: Option<Single<&Orbit>>,
    mut cascades: Query<&mut CascadeShadowConfig, With<DirectionalLight>>,
    mut previous: Local<Option<(f32, Quality)>>,
) {
    let Some(orbit) = orbit else { return };
    let quality = custom.resolve(*quality, &graphics, Group::Shadows);
    let distance = orbit.distance();
    let changed = previous.is_none_or(|(last, last_quality)| {
        last_quality != quality || (distance / last - 1.0).abs() > 0.04
    });
    if !changed {
        return;
    }
    *previous = Some((distance, quality));
    if quality.enhanced() && !graphics.software {
        // Every cascade draws the casters in it again, and on the overview that is most of the town. Measured on the
        // building lineup at High: switching shadows off took the frame from about 140 ms to 105 ms, the opaque pass itself
        // stayed near 37 ms. Three cascades with a shorter reach (the fourth was not visible) is the cheap part of that.
        let ultra = quality == Quality::Ultra;
        let config = CascadeShadowConfigBuilder {
            num_cascades: if ultra { 4 } else { 3 },
            minimum_distance: 0.5,
            first_cascade_far_bound: (distance * 0.45).clamp(12.0, 220.0),
            maximum_distance: if ultra {
                (distance * 2.4 + 60.0).clamp(150.0, 1500.0)
            } else {
                (distance * 1.6 + 60.0).clamp(150.0, 900.0)
            },
            overlap_proportion: 0.2,
        }
        .build();
        for mut cascade in &mut cascades {
            *cascade = config.clone();
        }
    } else {
        let config = plain_shadows(distance).build();
        for mut cascade in &mut cascades {
            *cascade = config.clone();
        }
    }
}

/// Medium's shadows. The engine's own reach is always 150 m: at the usual zoom that ends in the
/// middle of the village, and at night, when most of it is in shadow, the edge is a line across
/// the screen. Two cascades instead of four pay for the longer reach.
fn plain_shadows(distance: f32) -> CascadeShadowConfigBuilder {
    CascadeShadowConfigBuilder {
        num_cascades: 2,
        minimum_distance: 0.5,
        first_cascade_far_bound: (distance * 0.8).clamp(20.0, 260.0),
        maximum_distance: (distance * 2.0 + 60.0).clamp(150.0, 900.0),
        overlap_proportion: 0.1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_parse() {
        assert_eq!(Quality::parse("medium"), Some(Quality::Medium));
        assert_eq!(Quality::parse("Parity"), None);
        assert!(!Quality::Medium.enhanced());
        assert!(Quality::High.enhanced() && !Quality::High.physical());
        assert!(!Quality::Low.shadow_maps());
        assert!(Quality::Medium.shadow_maps());
    }

    #[test]
    fn shadows_reach_past_what_the_camera_looks_at() {
        for distance in [4.0, 40.0, 150.0, 420.0] {
            let shadows = plain_shadows(distance);
            assert!(shadows.maximum_distance > distance * 1.5);
            assert!(shadows.first_cascade_far_bound < shadows.maximum_distance);
        }
    }
}
