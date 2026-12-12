//! Display quality presets.
//!
//! Low and Medium reproduce the browser game's presets of the same name, so the
//! two clients can be compared side by side. High and Ultra use the native
//! renderer's extra effects: ambient occlusion, contact shadows, a soft glow on
//! the brightest light, sharper anti-aliasing, shadow cascades that follow the
//! camera out to map height, and (Ultra) a gentle miniature depth of field.

use std::{fs, path::PathBuf};

use bevy::{
    anti_alias::smaa::{Smaa, SmaaPreset},
    core_pipeline::prepass::{DepthPrepass, NormalPrepass},
    light::{CascadeShadowConfig, CascadeShadowConfigBuilder, DirectionalLightShadowMap},
    pbr::{ContactShadows, ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel},
    post_process::{
        bloom::{Bloom, BloomCompositeMode, BloomPrefilter},
        dof::{DepthOfField, DepthOfFieldMode},
    },
    prelude::*,
};
use serde::{Deserialize, Serialize};

use crate::{camera::Orbit, scene::Graphics, ui_fonts::UiFonts};

#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Low,
    Medium,
    #[default]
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

    pub(crate) fn next(self) -> Self {
        Self::ALL[(Self::ALL.iter().position(|&q| q == self).unwrap_or(0) + 1) % Self::ALL.len()]
    }

    /// Shadow map resolution per cascade; zero turns the sun's shadows off, as the browser's Low preset does.
    fn shadow_map(self) -> usize {
        match self {
            Self::Low => 0,
            Self::Medium => 1024,
            Self::High => 2048,
            Self::Ultra => 4096,
        }
    }

    /// Native effects beyond the browser presets.
    fn enhanced(self) -> bool {
        matches!(self, Self::High | Self::Ultra)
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

/// The saved preset, or High when none was chosen.
pub fn load() -> Quality {
    settings_path()
        .and_then(|path| fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice::<Saved>(&bytes).ok())
        .and_then(|saved| saved.quality)
        .unwrap_or_default()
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
        app.add_systems(PostStartup, apply_quality).add_systems(
            Update,
            (
                cycle_quality,
                apply_quality.run_if(resource_changed::<Quality>),
                follow_camera,
                fade_notice,
            )
                .chain(),
        );
    }
}

fn cycle_quality(
    keys: Res<ButtonInput<KeyCode>>,
    graphics: Res<Graphics>,
    mut quality: ResMut<Quality>,
    mut commands: Commands,
    fonts: Option<Res<UiFonts>>,
    notices: Query<Entity, With<QualityNotice>>,
) {
    if !keys.just_pressed(KeyCode::F10) || graphics.software {
        return;
    }
    *quality = quality.next();
    save(*quality);
    for notice in &notices {
        commands.entity(notice).despawn();
    }
    commands.spawn((
        QualityNotice(Timer::from_seconds(2.5, TimerMode::Once)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(64.0),
            right: Val::Px(18.0),
            padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
            border_radius: BorderRadius::all(Val::Px(6.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.12, 0.1, 0.08, 0.82)),
        GlobalZIndex(50),
        children![(
            Text::new(format!("Graphics: {}  (F10)", quality.name())),
            match fonts {
                Some(fonts) => TextFont::from_font_size(20.0).with_font(fonts.display.clone()),
                None => TextFont::from_font_size(20.0),
            },
            TextColor(Color::srgb(0.96, 0.91, 0.8)),
        )],
    ));
}

#[derive(Component)]
struct QualityNotice(Timer);

fn fade_notice(
    time: Res<Time<Real>>,
    mut commands: Commands,
    mut notices: Query<(Entity, &mut QualityNotice)>,
) {
    for (entity, mut notice) in &mut notices {
        if notice.0.tick(time.delta()).is_finished() {
            commands.entity(entity).despawn();
        }
    }
}

/// Adds or removes the camera and light components for the current preset.
fn apply_quality(
    mut commands: Commands,
    graphics: Res<Graphics>,
    quality: Res<Quality>,
    mut shadow_map: ResMut<DirectionalLightShadowMap>,
    cameras: Query<Entity, With<Camera3d>>,
    mut lights: Query<&mut DirectionalLight>,
) {
    let quality = if graphics.software {
        Quality::Low
    } else {
        *quality
    };
    let shadows = quality.shadow_map();
    if shadows > 0 {
        shadow_map.size = shadows;
    }
    for mut light in &mut lights {
        light.shadow_maps_enabled = shadows > 0;
        light.contact_shadows_enabled = quality.enhanced();
    }
    for camera in &cameras {
        let mut camera = commands.entity(camera);
        if quality.enhanced() {
            camera.insert((
                Msaa::Off,
                Smaa {
                    preset: if quality == Quality::Ultra {
                        SmaaPreset::Ultra
                    } else {
                        SmaaPreset::High
                    },
                },
                ScreenSpaceAmbientOcclusion {
                    quality_level: if quality == Quality::Ultra {
                        ScreenSpaceAmbientOcclusionQualityLevel::High
                    } else {
                        ScreenSpaceAmbientOcclusionQualityLevel::Medium
                    },
                    ..default()
                },
                ContactShadows {
                    linear_steps: 16,
                    thickness: 0.25,
                    length: 0.8,
                },
                // Only light far past white glows: lit windows, fires, the sun on snow and water.
                Bloom {
                    intensity: 0.06,
                    prefilter: BloomPrefilter {
                        threshold: 0.9,
                        threshold_softness: 0.35,
                    },
                    composite_mode: BloomCompositeMode::Additive,
                    ..Bloom::NATURAL
                },
            ));
        } else {
            camera
                .remove::<(
                    Smaa,
                    ScreenSpaceAmbientOcclusion,
                    ContactShadows,
                    Bloom,
                    DepthPrepass,
                    NormalPrepass,
                )>()
                .insert(Msaa::Sample4);
        }
        if quality == Quality::Ultra {
            camera.insert(DepthOfField {
                mode: DepthOfFieldMode::Gaussian,
                max_circle_of_confusion_diameter: 14.0,
                ..default()
            });
        } else {
            camera.remove::<DepthOfField>();
        }
    }
}

/// Shadow cascades and the miniature focus follow the orbit distance, so the
/// whole town keeps its shadows from map height and close-ups stay crisp.
fn follow_camera(
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    orbit: Option<Single<&Orbit>>,
    mut cascades: Query<&mut CascadeShadowConfig, With<DirectionalLight>>,
    mut focus: Query<&mut DepthOfField>,
    mut previous: Local<Option<(f32, Quality)>>,
) {
    let Some(orbit) = orbit else { return };
    let distance = orbit.distance();
    let changed = previous.is_none_or(|(last, last_quality)| {
        last_quality != *quality || (distance / last - 1.0).abs() > 0.04
    });
    if !changed && !quality.is_changed() {
        return;
    }
    *previous = Some((distance, *quality));
    if quality.enhanced() && !graphics.software {
        let config = CascadeShadowConfigBuilder {
            num_cascades: 4,
            minimum_distance: 0.5,
            first_cascade_far_bound: (distance * 0.45).clamp(12.0, 220.0),
            maximum_distance: (distance * 2.4 + 60.0).clamp(150.0, 1500.0),
            overlap_proportion: 0.2,
        }
        .build();
        for mut cascade in &mut cascades {
            *cascade = config.clone();
        }
    } else {
        let config = CascadeShadowConfigBuilder::default().build();
        for mut cascade in &mut cascades {
            *cascade = config.clone();
        }
    }
    for mut dof in &mut focus {
        // A sensor scaled with the focus distance keeps the blur a constant size on screen:
        // things at twice the focus distance soften by a few pixels, like a tilt-shift photo.
        dof.focal_distance = distance;
        dof.sensor_height = distance * 0.0055;
        dof.aperture_f_stops = 1.0;
        dof.max_depth = distance * 6.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_cycle_and_parse() {
        assert_eq!(Quality::Ultra.next(), Quality::Low);
        assert_eq!(Quality::parse("medium"), Some(Quality::Medium));
        assert_eq!(Quality::parse("Parity"), None);
        assert!(!Quality::Medium.enhanced());
        assert_eq!(Quality::Low.shadow_map(), 0);
    }
}
