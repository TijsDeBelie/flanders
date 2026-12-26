use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::Indices,
    prelude::*,
    render::render_resource::{AsBindGroup, PrimitiveTopology, ShaderType},
    shader::ShaderRef,
    window::PrimaryWindow,
};

pub(crate) struct SkyPlugin;

impl Plugin for SkyPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "sky.wesl");
        app.add_plugins(MaterialPlugin::<SkyMaterial>::default())
            .init_resource::<SkyLight>()
            .add_systems(Startup, spawn_sky)
            .add_systems(
                PostUpdate,
                sync_sky.before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            );
    }
}

#[derive(Clone, Copy, PartialEq, ShaderType, Reflect)]
struct SkyUniform {
    sun: Vec4,
    moon: Vec4,
    overcast: Vec4,
    /// Under the physical sky: the light falling on the clouds in lux (sun or moon), and 1 in w.
    clouds: Vec4,
    pixel_scale: f32,
    exposure: f32,
}

#[derive(Resource)]
pub(crate) struct SkyLight(SkyUniform);

impl Default for SkyLight {
    fn default() -> Self {
        let noon = crate::atmosphere::sun_at(0.5);
        Self::new(noon.sky_sun, noon.ray, noon.night, Vec3::ZERO, 0.0)
    }
}

impl SkyLight {
    /// Draw only the clouds, lit by `light` (lux and colour), over Bevy's atmosphere.
    pub(crate) fn with_physical_clouds(mut self, light: Vec3) -> Self {
        self.0.clouds = light.extend(1.0);
        self
    }

    pub(crate) fn new(direction: Vec3, moon: Vec3, night: f32, haze: Vec3, rain: f32) -> Self {
        let cutoff = 1.611_073_1;
        let angle = direction.y.clamp(-1.0, 1.0).acos();
        let energy = 1000.0 * (1.0 - ((angle - cutoff) / 1.5).exp()).max(0.0);
        Self(SkyUniform {
            sun: direction.extend(energy),
            moon: moon.extend(crate::atmosphere::smooth(0.35, 0.9, night)),
            overcast: haze.extend(0.85 * rain),
            clouds: Vec4::ZERO,
            pixel_scale: 1.0,
            exposure: crate::colour_grade::SceneExposure::from_night(night).multiplier,
        })
    }
}

#[derive(Asset, AsBindGroup, Reflect, Clone)]
pub(crate) struct SkyMaterial {
    #[uniform(0)]
    light: SkyUniform,
    stars: bool,
}

impl Material for SkyMaterial {
    fn vertex_shader() -> ShaderRef {
        "embedded://flanders_bevy/sky.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "embedded://flanders_bevy/sky.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        if self.stars {
            AlphaMode::Add
        } else {
            AlphaMode::Blend
        }
    }

    fn depth_bias(&self) -> f32 {
        // Both layers draw at reverse-Z zero. Leave space between their sort keys so even at an
        // oblique angle the mesh bounds cannot put the background in front of the stars.
        if self.stars { -9_900.0 } else { -10_000.0 }
    }
}

fn spawn_sky(
    mut commands: Commands,
    light: Res<SkyLight>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SkyMaterial>>,
) {
    let background = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![[-1., -1., 0.], [3., -1., 0.], [-1., 3., 0.]],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0; 2]; 3])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, vec![[0.0; 2]; 3]);
    for (mesh, stars) in [(background, false), (star_mesh(), true)] {
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(materials.add(SkyMaterial {
                light: light.0,
                stars,
            })),
            Transform::IDENTITY,
            if stars {
                Visibility::Hidden
            } else {
                Visibility::Visible
            },
            NoFrustumCulling,
            NotShadowCaster,
        ));
    }
}

fn sync_sky(
    light: Res<SkyLight>,
    physical: Res<crate::graphics::PhysicalSky>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut layers: Query<(&MeshMaterial3d<SkyMaterial>, &mut Visibility)>,
    mut materials: ResMut<Assets<SkyMaterial>>,
) {
    let settings = SkyUniform {
        pixel_scale: window.scale_factor(),
        ..light.0
    };
    for (handle, mut visibility) in &mut layers {
        let Some(material) = materials.get(handle.id()) else {
            continue;
        };
        // Under the physical sky Bevy's atmosphere draws the sky; this layer keeps only the
        // clouds over it, and the stars and moon stay.
        let shown = if material.stars {
            settings.moon.w > 0.001
        } else {
            !physical.0 || settings.clouds.w > 0.5
        };
        visibility.set_if_neq(if shown {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
        if material.light != settings
            && let Some(mut material) = materials.get_mut(handle.id())
        {
            material.light = settings;
        }
    }
}

fn star_mesh() -> Mesh {
    const COUNT: usize = 2_600;
    let mut positions = Vec::with_capacity((COUNT + 1) * 4);
    let mut corners = Vec::with_capacity(positions.capacity());
    let mut appearance = Vec::with_capacity(positions.capacity());
    let mut indices = Vec::with_capacity((COUNT + 1) * 6);
    let mut seed = 7u32;
    let mut random = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(seed) / 4_294_967_296.0
    };
    for i in 0..=COUNT {
        let (direction, diameter, tone) = if i == COUNT {
            ([0.0; 3], 34.0, -1.0)
        } else {
            let y = random() * 1.05 - 0.05;
            let angle = random() * std::f64::consts::TAU;
            let radius = (1.0 - y * y).sqrt();
            let size = 1.0 + random().powi(6) * 2.6;
            (
                [angle.cos() * radius, y, angle.sin() * radius].map(|v| v as f32),
                size as f32,
                random() as f32,
            )
        };
        positions.extend([direction; 4]);
        corners.extend([[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]]);
        appearance.extend([[diameter, tone]; 4]);
        let base = i as u32 * 4;
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, corners)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, appearance)
    .with_inserted_indices(Indices::U32(indices))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sky_uses_the_geometric_sun_and_the_above_horizon_night_light() {
        let noon = SkyLight::default().0;
        assert!(noon.sun.y > 0.7 && noon.sun.w > 0.0);
        assert_eq!(noon.moon.w, 0.0);
        let midnight = crate::atmosphere::sun_at(0.0);
        let night = SkyLight::new(
            midnight.sky_sun,
            midnight.ray,
            midnight.night,
            Vec3::ZERO,
            0.0,
        )
        .0;
        assert!(night.sun.y < -0.7 && night.moon.y > 0.0);
        assert_eq!(night.sun.w, 0.0);
        assert_eq!(night.moon.w, 1.0);
        assert_eq!(star_mesh().count_vertices(), 2_601 * 4);
    }
}
