use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    prelude::*,
    render::render_resource::{AsBindGroup, PrimitiveTopology},
    shader::ShaderRef,
};

use crate::{atmosphere, camera::Orbit, session::Session};

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
struct RainMaterial {
    #[uniform(0)]
    focus: Vec4,
    /// The scene clock in seconds, which stands still while the village is paused (so does the rain).
    #[uniform(1)]
    clock: Vec4,
}

impl Material for RainMaterial {
    fn vertex_shader() -> ShaderRef {
        "embedded://flanders_bevy/rain.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "embedded://flanders_bevy/rain.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
}

pub struct RainPlugin;

impl Plugin for RainPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "rain.wesl");
        app.add_plugins(MaterialPlugin::<RainMaterial>::default())
            .add_systems(Startup, spawn_rain)
            .add_systems(Update, update_rain);
    }
}

fn spawn_rain(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<RainMaterial>>,
) {
    if session.is_none() {
        return;
    }
    let mut positions = Vec::with_capacity(11_200);
    let mut parameters = Vec::with_capacity(11_200);
    let mut seed = 0x7261_696eu32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / 16_777_216.0
    };
    for (count, layer) in [(2_000, 0.0), (3_600, 1.0)] {
        for _ in 0..count {
            let drop = [next(), next(), next()];
            positions.extend([drop, drop]);
            parameters.extend([[0.0, layer], [1.0, layer]]);
        }
    }
    let drops = Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, parameters);
    commands.spawn((
        Mesh3d(meshes.add(drops)),
        MeshMaterial3d(materials.add(RainMaterial { focus: Vec4::ZERO, clock: Vec4::ZERO })),
        Transform::IDENTITY,
        Visibility::Hidden,
        NoFrustumCulling,
        NotShadowCaster,
    ));
}

fn update_rain(
    session: Option<NonSend<Session>>,
    camera: Single<(&Orbit, &Transform)>,
    drops: Option<Single<(&mut Visibility, &MeshMaterial3d<RainMaterial>)>>,
    mut materials: ResMut<Assets<RainMaterial>>,
    motion: Res<atmosphere::SceneMotion>,
) {
    let Some(session) = session else { return };
    let Some(drops) = drops else { return };
    let (orbit, camera) = *camera;
    let centre = orbit.centre();
    let amount = atmosphere::rain(session.world().tick())
        * (1.0 - atmosphere::smooth(160.0, 330.0, camera.translation.y - centre.y));
    let (mut visible, handle) = drops.into_inner();
    if amount <= 0.02 {
        visible.set_if_neq(Visibility::Hidden);
        return;
    }
    visible.set_if_neq(Visibility::Visible);
    let focus = centre.lerp(camera.translation, 0.25).extend(amount);
    if let Some(material) = materials.get(handle.id())
        && (material.focus != focus || material.clock.x != motion.elapsed_seconds())
        && let Some(mut material) = materials.get_mut(handle.id())
    {
        material.focus = focus;
        material.clock = Vec4::new(motion.elapsed_seconds(), 0.0, 0.0, 0.0);
    }
}
