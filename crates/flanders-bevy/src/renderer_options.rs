//! Independent display options. Integer choices stay readable in the settings file.
use std::time::Duration;

use bevy::prelude::*;
use bevy_settings::{ReflectSettingsGroup, SaveSettingsDeferred, SettingsGroup, SettingsPlugin};

use crate::{graphics::Quality, scene::Graphics};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Group {
    Textures,
    Shadows,
    Vegetation,
    Water,
    Effects,
    Physics,
    People,
}

impl Group {
    pub(crate) const ALL: [Self; 7] = [
        Self::Textures,
        Self::Shadows,
        Self::Vegetation,
        Self::Water,
        Self::Effects,
        Self::Physics,
        Self::People,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Textures => "Textures",
            Self::Shadows => "Shadows",
            Self::Vegetation => "Vegetation",
            Self::Water => "Water",
            Self::Effects => "Effects",
            Self::Physics => "Physics",
            Self::People => "People and animals",
        }
    }
}

#[derive(Resource, Reflect, SettingsGroup)]
#[reflect(Resource, SettingsGroup, Default)]
#[settings_group(group = "graphics")]
pub(crate) struct RendererOptions {
    custom: bool,
    textures: u8,
    shadows: u8,
    vegetation: u8,
    water: u8,
    effects: u8,
    physics: u8,
    people: u8,
    scale_percent: u8,
    pub(crate) meshlets: bool,
    pub(crate) dlss: bool,
    pub(crate) ray_lighting: bool,
}

impl Default for RendererOptions {
    fn default() -> Self {
        Self {
            custom: false,
            textures: 2,
            shadows: 2,
            vegetation: 2,
            water: 2,
            effects: 2,
            physics: 2,
            people: 2,
            scale_percent: 100,
            meshlets: false,
            dlss: false,
            ray_lighting: false,
        }
    }
}

impl RendererOptions {
    pub(crate) fn custom(&self) -> bool {
        self.custom
    }

    pub(crate) fn use_preset(&mut self) {
        self.custom = false;
        self.scale_percent = 100;
        self.ray_lighting = false;
    }

    fn get(&self, group: Group) -> u8 {
        match group {
            Group::Textures => self.textures,
            Group::Shadows => self.shadows,
            Group::Vegetation => self.vegetation,
            Group::Water => self.water,
            Group::Effects => self.effects,
            Group::Physics => self.physics,
            Group::People => self.people,
        }
    }

    fn get_mut(&mut self, group: Group) -> &mut u8 {
        match group {
            Group::Textures => &mut self.textures,
            Group::Shadows => &mut self.shadows,
            Group::Vegetation => &mut self.vegetation,
            Group::Water => &mut self.water,
            Group::Effects => &mut self.effects,
            Group::Physics => &mut self.physics,
            Group::People => &mut self.people,
        }
    }

    fn make_custom(&mut self, preset: Quality) {
        if !self.custom {
            for group in Group::ALL {
                *self.get_mut(group) = preset as u8;
            }
            self.custom = true;
        }
    }

    pub(crate) fn cycle(&mut self, preset: Quality, group: Group) {
        self.make_custom(preset);
        let setting = self.get_mut(group);
        *setting = (*setting).min(3).wrapping_add(1) % 4;
    }

    pub(crate) fn resolve(&self, preset: Quality, graphics: &Graphics, group: Group) -> Quality {
        self.level(preset, group).for_renderer(graphics)
    }

    pub(crate) fn level(&self, preset: Quality, group: Group) -> Quality {
        if self.custom {
            Quality::ALL[usize::from(self.get(group).min(3))]
        } else {
            preset
        }
    }

    pub(crate) fn scale(&self) -> u8 {
        self.scale_percent.clamp(50, 100)
    }

    pub(crate) fn step_scale(&mut self, preset: Quality, delta: i8) {
        let scale = (i16::from(self.scale()) + 10 * i16::from(delta)).clamp(50, 100) as u8;
        // At the end of the range nothing changes, so the preset stays as well.
        if scale != self.scale() {
            self.make_custom(preset);
            self.scale_percent = scale;
        }
    }
}

pub(crate) struct RendererOptionsPlugin {
    pub(crate) force_preset: bool,
    pub(crate) scale: Option<u8>,
}
impl Plugin for RendererOptionsPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<RendererOptions>()
            .init_resource::<RendererOptions>()
            .add_plugins(SettingsPlugin::new("flanders"));
        if self.force_preset {
            app.world_mut()
                .resource_mut::<RendererOptions>()
                .use_preset();
        }
        if let Some(scale) = self.scale {
            app.world_mut().resource_mut::<RendererOptions>().scale_percent = scale;
        }
    }
}

pub(crate) fn persist(commands: &mut Commands) {
    commands.queue(SaveSettingsDeferred(Duration::from_millis(400)));
}
