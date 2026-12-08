use std::collections::BTreeMap;

use bevy::{
    asset::embedded_asset,
    material::OpaqueRendererMethod,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::{render_resource::AsBindGroup, storage::ShaderBuffer},
    shader::ShaderRef,
};

use crate::{atmosphere::SceneMotion, scene::WorldScene};

pub(crate) struct BuildingSurfacesPlugin;

impl Plugin for BuildingSurfacesPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "building_surface.wesl");
        app.add_plugins(MaterialPlugin::<BuildingMaterial>::default())
            .add_systems(PostUpdate, weather_imported_buildings);
    }
}

#[derive(Component)]
pub(crate) struct BuildingShell;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(crate) struct BuildingWeather {
    #[uniform(100)]
    origin: Vec4,
    #[storage(101, read_only)]
    clock: Handle<ShaderBuffer>,
}

impl MaterialExtension for BuildingWeather {
    fn fragment_shader() -> ShaderRef {
        "embedded://flanders_bevy/building_surface.wesl".into()
    }
}

pub(crate) type BuildingMaterial = ExtendedMaterial<StandardMaterial, BuildingWeather>;

pub(crate) fn material(
    mut base: StandardMaterial,
    origin: Vec2,
    motion: &SceneMotion,
) -> BuildingMaterial {
    base.opaque_render_method = OpaqueRendererMethod::Forward;
    BuildingMaterial {
        base,
        extension: BuildingWeather {
            origin: origin.extend(0.0).extend(0.0),
            clock: motion.buffer.clone(),
        },
    }
}

fn weather_imported_buildings(
    mut commands: Commands,
    added: Query<
        (Entity, &MeshMaterial3d<StandardMaterial>),
        Added<MeshMaterial3d<StandardMaterial>>,
    >,
    parents: Query<&ChildOf>,
    buildings: Query<(), With<BuildingShell>>,
    standard: Res<Assets<StandardMaterial>>,
    mut weathered: ResMut<Assets<BuildingMaterial>>,
    mut converted: Local<BTreeMap<AssetId<StandardMaterial>, Handle<BuildingMaterial>>>,
    motion: Res<SceneMotion>,
    scene: Res<WorldScene>,
) {
    for (entity, source) in &added {
        if !parents
            .iter_ancestors(entity)
            .any(|parent| buildings.contains(parent))
        {
            continue;
        }
        let Some(base) = standard.get(&source.0) else {
            continue;
        };
        let handle = converted.entry(source.0.id()).or_insert_with(|| {
            weathered.add(material(base.clone(), scene.ground().origin(), &motion))
        });
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(handle.clone()));
    }
}
