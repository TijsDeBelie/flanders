use std::collections::BTreeMap;

use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    camera::visibility::NoFrustumCulling,
    light::ClusteredDecal,
    material::OpaqueRendererMethod,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::{
        render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};

use crate::{atmosphere::SceneMotion, graphics::Quality, scene::WorldScene};

pub(crate) struct BuildingSurfacesPlugin;

impl Plugin for BuildingSurfacesPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "building_surface.wesl");
        embedded_asset!(app, "building_impostor.wesl");
        app.add_plugins(MaterialPlugin::<BuildingMaterial>::default())
            .add_plugins(MaterialPlugin::<ImpostorMaterial>::default())
            .add_systems(Startup, prepare_finish)
            .add_systems(
                PostUpdate,
                (
                    weather_imported_buildings,
                    (find_finish, project_finish).chain(),
                ),
            );
    }
}

#[derive(Component, Clone, Copy)]
enum SurfaceFinish {
    Moss,
    DoorWear,
}

#[derive(Resource)]
struct FinishImages {
    moss: Handle<Image>,
    wear: Handle<Image>,
}

fn prepare_finish(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let make = |finish: SurfaceFinish| {
        const SIDE: u32 = 96;
        let mut pixels = Vec::with_capacity((SIDE * SIDE * 4) as usize);
        for y in 0..SIDE {
            for x in 0..SIDE {
                let u = (x as f32 + 0.5) / SIDE as f32;
                let v = (y as f32 + 0.5) / SIDE as f32;
                let grain = ((x.wrapping_mul(151) ^ y.wrapping_mul(251)).wrapping_mul(599)) % 997;
                let noise = grain as f32 / 996.0;
                let blotches = (u * 20.0 + v * 15.0).sin() * (v * 32.0 - u * 17.0).cos();
                let edge = (1.0 - (2.0 * u - 1.0).abs()).clamp(0.0, 1.0);
                let (color, opacity) = match finish {
                    SurfaceFinish::Moss => (
                        [67, 82, 43],
                        (v + noise * 0.2 + blotches * 0.15 - 0.33).clamp(0.0, 1.0)
                            * (1.0 - v.powi(10))
                            * edge.sqrt()
                            * 0.65,
                    ),
                    SurfaceFinish::DoorWear => (
                        [106, 81, 52],
                        (1.0 - (Vec2::new(u, v) * 2.0 - Vec2::ONE).length()).max(0.0)
                            * (0.32 + noise * 0.28 + blotches * 0.16),
                    ),
                };
                pixels.extend_from_slice(&color);
                pixels.push((opacity * 255.0) as u8);
            }
        }
        Image::new(
            Extent3d {
                width: SIDE,
                height: SIDE,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            pixels,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        )
    };
    commands.insert_resource(FinishImages {
        moss: images.add(make(SurfaceFinish::Moss)),
        wear: images.add(make(SurfaceFinish::DoorWear)),
    });
}

fn find_finish(mut commands: Commands, nodes: Query<(Entity, &Name), Added<Name>>) {
    for (entity, node) in &nodes {
        let finish = match node.as_str() {
            "native-decal-moss" => SurfaceFinish::Moss,
            "native-decal-wear" => SurfaceFinish::DoorWear,
            _ => continue,
        };
        commands.entity(entity).insert(finish);
    }
}

fn project_finish(
    mut commands: Commands,
    quality: Res<Quality>,
    graphics: Res<crate::scene::Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    images: Res<FinishImages>,
    added: Query<(), Added<SurfaceFinish>>,
    markers: Query<(Entity, &SurfaceFinish, Has<ClusteredDecal>)>,
) {
    if !quality.is_changed() && !options.is_changed() && added.is_empty() {
        return;
    }
    let enabled = matches!(
        options.resolve(
            *quality,
            &graphics,
            crate::renderer_options::Group::Textures
        ),
        Quality::High | Quality::Ultra
    );
    for (entity, finish, projected) in &markers {
        match (enabled, projected) {
            (true, false) => {
                commands.entity(entity).insert(ClusteredDecal {
                    base_color_texture: Some(match finish {
                        SurfaceFinish::Moss => images.moss.clone(),
                        SurfaceFinish::DoorWear => images.wear.clone(),
                    }),
                    ..default()
                });
            }
            (false, true) => {
                commands.entity(entity).remove::<ClusteredDecal>();
            }
            _ => {}
        }
    }
}

#[derive(Component, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct BuildingShell {
    variation: u8,
    damage: u8,
    age: u8,
    burning: bool,
    charred: bool,
    occupied: bool,
}

impl BuildingShell {
    pub(crate) fn at(position: Vec2) -> Self {
        let x = position.x.to_bits().wrapping_mul(0x9e37_79b9);
        let z = position.y.to_bits().wrapping_mul(0x85eb_ca6b);
        Self {
            variation: ((x.rotate_left(11) ^ z).wrapping_mul(0xc2b2_ae35) >> 28) as u8,
            damage: 0,
            age: 0,
            burning: false,
            charred: false,
            occupied: false,
        }
    }

    pub(crate) fn occupied(mut self, occupied: bool) -> Self {
        self.occupied = occupied;
        self
    }

    pub(crate) fn condition(mut self, damage: u8, burning: bool, charred: bool, age: u8) -> Self {
        self.damage = damage;
        self.burning = burning;
        self.charred = charred;
        self.age = age;
        self
    }
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(crate) struct BuildingWeather {
    #[uniform(100)]
    origin: Vec4,
    #[storage(101, read_only)]
    clock: Handle<ShaderBuffer>,
    #[uniform(102)]
    condition: Vec4,
    #[uniform(103)]
    window: f32,
}

impl MaterialExtension for BuildingWeather {
    fn fragment_shader() -> ShaderRef {
        "embedded://flanders_bevy/building_surface.wesl".into()
    }
}

pub(crate) type BuildingMaterial = ExtendedMaterial<StandardMaterial, BuildingWeather>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
struct BuildingImpostor {
    #[uniform(100)]
    origin: Vec4,
    #[storage(101, read_only)]
    clock: Handle<ShaderBuffer>,
}

impl MaterialExtension for BuildingImpostor {
    fn vertex_shader() -> ShaderRef {
        "embedded://flanders_bevy/building_impostor.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        Self::vertex_shader()
    }

    fn enable_prepass() -> bool {
        false
    }
}

type ImpostorMaterial = ExtendedMaterial<StandardMaterial, BuildingImpostor>;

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
            condition: Vec4::ZERO,
            window: 0.0,
        },
    }
}

fn weather_imported_buildings(
    mut commands: Commands,
    added: Query<
        (Entity, &MeshMaterial3d<StandardMaterial>),
        (
            Added<MeshMaterial3d<StandardMaterial>>,
            Without<crate::ultra_render::StandardShell>,
        ),
    >,
    parents: Query<&ChildOf>,
    buildings: Query<&BuildingShell>,
    names: Query<&Name>,
    standard: Res<Assets<StandardMaterial>>,
    mut weathered: ResMut<Assets<BuildingMaterial>>,
    mut cards: ResMut<Assets<ImpostorMaterial>>,
    mut impostors: Local<BTreeMap<AssetId<StandardMaterial>, Handle<ImpostorMaterial>>>,
    mut converted: Local<
        BTreeMap<(AssetId<StandardMaterial>, BuildingShell, bool), Handle<BuildingMaterial>>,
    >,
    motion: Res<SceneMotion>,
    scene: Res<WorldScene>,
) {
    for (entity, source) in &added {
        let Some(shell) = parents
            .iter_ancestors(entity)
            .find_map(|parent| buildings.get(parent).ok())
        else {
            continue;
        };
        let Some(base) = standard.get(&source.0) else {
            continue;
        };
        let is_card = std::iter::once(entity)
            .chain(parents.iter_ancestors(entity))
            .any(|node| {
                names
                    .get(node)
                    .is_ok_and(|name| name.as_str() == "native-building-impostor")
            });
        if is_card {
            let handle = impostors.entry(source.0.id()).or_insert_with(|| {
                let mut base = base.clone();
                base.opaque_render_method = OpaqueRendererMethod::Forward;
                cards.add(ImpostorMaterial {
                    base,
                    extension: BuildingImpostor {
                        origin: scene.ground().origin().extend(0.0).extend(0.0),
                        clock: motion.buffer.clone(),
                    },
                })
            });
            commands
                .entity(entity)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert((
                    MeshMaterial3d(handle.clone()),
                    NoFrustumCulling,
                    bevy::light::NotShadowCaster,
                ));
            continue;
        }
        let window = names
            .get(entity)
            .is_ok_and(|name| name.as_str().starts_with("native-window"))
            || parents.get(entity).ok().is_some_and(|parent| {
                names
                    .get(parent.parent())
                    .is_ok_and(|name| name.as_str().starts_with("native-window"))
            });
        let handle = converted
            .entry((source.0.id(), *shell, window))
            .or_insert_with(|| {
                let mut building = material(base.clone(), scene.ground().origin(), &motion);
                building.extension.origin.z = (f32::from(shell.variation % 4) - 1.5) * 0.036;
                building.extension.origin.w = (f32::from(shell.variation / 4) + 1.0) * 0.027;
                building.extension.condition = Vec4::new(
                    f32::from(shell.damage),
                    shell.burning as u8 as f32,
                    shell.charred as u8 as f32,
                    f32::from(shell.age) / 3.0,
                );
                building.extension.window = if window {
                    if shell.occupied { 1.0 } else { 0.14 }
                } else {
                    0.0
                };
                weathered.add(building)
            });
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(handle.clone()));
    }
}
