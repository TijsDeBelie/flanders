use std::collections::BTreeMap;

use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    ecs::system::SystemParamItem,
    light::ClusteredDecal,
    material::OpaqueRendererMethod,
    mesh::MeshTag,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    reflect::Reflectable,
    render::{
        render_resource::{
            AsBindGroup, AsBindGroupError, BindGroupBuilder, BindGroupLayout, BindGroupLayoutEntry,
            BindlessDescriptor, BindlessSlabResourceLimit, Extent3d, ShaderType, TextureDimension,
            TextureFormat,
        },
        renderer::RenderDevice,
    },
    shader::ShaderRef,
};

use crate::{atmosphere::SceneMotion, graphics::Quality, scene::WorldScene};

pub(crate) struct BuildingSurfacesPlugin;

impl Plugin for BuildingSurfacesPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "building_surface.wesl");
        app.add_plugins(MaterialPlugin::<BuildingMaterial>::default())
            .init_resource::<Weathered>()
            .add_systems(Startup, prepare_finish)
            .add_systems(
                PostUpdate,
                (
                    weather_imported_buildings,
                    (find_finish, project_finish).chain(),
                    tint_roofs,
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

    /// What the shader needs to know of one part, packed in its mesh tag. A material for each
    /// building's shade, age and damage would do too, but the renderer prepares a draw group for
    /// every material: that took half of each frame.
    pub(crate) fn tag(self, window: bool) -> u32 {
        const SET: u32 = 1 << 31;
        SET | u32::from(self.variation & 15)
            | u32::from(self.damage.min(3)) << 4
            | u32::from(self.burning) << 6
            | u32::from(self.charred) << 7
            | u32::from(self.age.min(3)) << 8
            | u32::from(self.occupied) << 10
            | if window { WINDOW_TAG } else { 0 }
    }
}

/// This bit of a mesh tag is set for a window.
pub(crate) const WINDOW_TAG: u32 = 1 << 11;

/// The mesh tag of a block of houses in one mesh (blocks.rs): there each corner has the tag of its own house.
pub(crate) const BLOCK_TAG: u32 = 1 << 30;

/// The kit has hundreds of materials, and a material that cannot share its bindings is drawn, culled and
/// prepared as a group of its own, in the shadows too. Where the graphics card allows it ("bindless") they
/// therefore share one set. That works for pictures but not for buffers, so the weather comes as a picture.
#[derive(Asset, Reflect, Debug, Clone)]
pub(crate) struct Together<T: Asset + FromReflect + Reflectable>(pub T);

pub(crate) type BuildingWeather = Together<Weather>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
#[data(50, BuildingPlace, binding_array(101))]
#[bindless(index_table(range(50..52), binding(100)))]
pub(crate) struct Weather {
    origin: Vec4,
    /// `SceneMotion::climate`.
    #[texture(51)]
    climate: Handle<Image>,
}

#[derive(Clone, Default, ShaderType)]
struct BuildingPlace {
    origin: Vec4,
}

impl From<&Weather> for BuildingPlace {
    fn from(weather: &Weather) -> Self {
        Self { origin: weather.origin }
    }
}

/// Bevy asks both halves of an extended material whether the graphics card lets them share, and each answers by the
/// number of samplers it has itself: `StandardMaterial` has many and `Weather` none, so on a card with few (any card
/// under DirectX 12) one would share and the other not, which stops the game. The weather therefore goes by the answer
/// of the standard material.
fn alone(device: &RenderDevice, force_no_bindless: bool) -> bool {
    force_no_bindless || !StandardMaterial::bindless_supported(device)
}

impl<T: AsBindGroup + Asset + FromReflect + Reflectable> AsBindGroup for Together<T> {
    type Data = T::Data;
    type Param = T::Param;

    fn label() -> &'static str {
        T::label()
    }

    fn bindless_slot_count() -> Option<BindlessSlabResourceLimit> {
        T::bindless_slot_count()
    }

    fn bindless_supported(device: &RenderDevice) -> bool {
        !alone(device, false) && T::bindless_supported(device)
    }

    fn bindless_descriptor() -> Option<BindlessDescriptor> {
        T::bindless_descriptor()
    }

    fn bind_group_data(&self) -> Self::Data {
        self.0.bind_group_data()
    }

    fn build_bind_group(
        &self,
        layout: &BindGroupLayout,
        device: &RenderDevice,
        param: &mut SystemParamItem<'_, '_, Self::Param>,
        force_no_bindless: bool,
        output: &mut BindGroupBuilder,
    ) -> Result<(), AsBindGroupError> {
        self.0
            .build_bind_group(layout, device, param, alone(device, force_no_bindless), output)
    }

    fn bind_group_layout_entries(
        device: &RenderDevice,
        force_no_bindless: bool,
    ) -> Vec<BindGroupLayoutEntry> {
        T::bind_group_layout_entries(device, alone(device, force_no_bindless))
    }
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
        extension: Together(Weather {
            origin: origin.extend(0.0).extend(0.0),
            climate: motion.climate.clone(),
        }),
    }
}

/// The browser's window glass (buildings.ts `glass`), in its four shades: the only dark blue,
/// half-metallic, smooth surface of its models. Its glow has no strength in the file, as the
/// browser sets that by the hour.
fn is_glass(base: &StandardMaterial) -> bool {
    let colour = base.base_color.to_linear();
    (base.metallic - 0.3).abs() < 0.01
        && (base.perceptual_roughness - 0.2).abs() < 0.01
        && colour.blue < 0.08
        && colour.red < colour.green
        && colour.green < colour.blue
}

/// Whether a part is a window that is lit at night. `names` are its own and that of the part it hangs from.
pub(crate) fn is_window<'a>(mut names: impl Iterator<Item = &'a str>, base: &StandardMaterial) -> bool {
    names.any(|name| name.starts_with("native-window")) || is_glass(base)
}

/// Colours the clay tiles in the palette chosen beside the village's flag, as the browser does.
fn tint_roofs(
    session: Option<NonSend<crate::session::Session>>,
    sets: Res<crate::pbr_textures::PhotoSets>,
    mut changes: MessageReader<AssetEvent<BuildingMaterial>>,
    mut materials: ResMut<Assets<BuildingMaterial>>,
    mut new: Local<Vec<AssetId<BuildingMaterial>>>,
    mut tiles: Local<BTreeMap<AssetId<BuildingMaterial>, LinearRgba>>,
    mut painted: Local<u8>,
) {
    new.extend(changes.read().filter_map(|change| match change {
        AssetEvent::Added { id } => Some(*id),
        _ => None,
    }));
    let Some(session) = session.filter(|_| sets.names_known()) else {
        return;
    };
    let roof = session.flag().roof;
    if *painted != roof {
        *painted = roof;
        for (id, plain) in tiles.iter() {
            if let Some(mut material) = materials.get_mut(*id) {
                material.base.base_color = tiled(*plain, roof);
            }
        }
    }
    for id in new.drain(..) {
        let Some(plain) = materials
            .get(id)
            .filter(|material| sets.is_roof_tile(id, material))
            .map(|material| material.base.base_color.to_linear())
        else {
            continue;
        };
        tiles.insert(id, plain);
        if roof != 0
            && let Some(mut material) = materials.get_mut(id)
        {
            material.base.base_color = tiled(plain, roof);
        }
    }
}

/// The tiles' `plain` colour in a roof palette.
fn tiled(plain: LinearRgba, roof: u8) -> Color {
    let [red, green, blue] = crate::flag::roof_tint(roof);
    Color::linear_rgba(
        plain.red * red,
        plain.green * green,
        plain.blue * blue,
        plain.alpha,
    )
}

/// The materials of the models as the buildings have them, by the one in the file.
#[derive(Resource, Default)]
pub(crate) struct Weathered(BTreeMap<AssetId<StandardMaterial>, Handle<BuildingMaterial>>);

impl Weathered {
    pub(crate) fn of(
        &mut self,
        source: &Handle<StandardMaterial>,
        base: &StandardMaterial,
        materials: &mut Assets<BuildingMaterial>,
        origin: Vec2,
        motion: &SceneMotion,
    ) -> Handle<BuildingMaterial> {
        self.0.entry(source.id()).or_insert_with(|| materials.add(material(base.clone(), origin, motion))).clone()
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
    mut converted: ResMut<Weathered>,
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
        let above = parents.get(entity).ok().map(ChildOf::parent);
        let near = [Some(entity), above].into_iter().flatten().filter_map(|at| names.get(at).ok());
        let window = is_window(near.map(Name::as_str), base);
        let handle = converted.of(&source.0, base, &mut weathered, scene.ground().origin(), &motion);
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert((
                MeshMaterial3d(handle),
                MeshTag::new(shell.tag(window)),
            ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_holds_all_that_sets_a_building_apart() {
        let plain = BuildingShell::at(Vec2::new(12.0, -7.5));
        let worn = plain.occupied(true).condition(2, true, false, 3);
        let tag = worn.tag(true);
        // Read as building_surface.wesl does.
        assert_eq!(tag & 15, u32::from(plain.variation));
        assert_eq!(((tag >> 4) & 3, (tag >> 8) & 3), (2, 3));
        assert_eq!(((tag >> 6) & 1, (tag >> 7) & 1), (1, 0));
        assert_eq!(((tag >> 10) & 1, (tag >> 11) & 1), (1, 1));
        assert_eq!(tag >> 31, 1);
        assert_ne!(plain.tag(false), plain.tag(true));
    }
}
