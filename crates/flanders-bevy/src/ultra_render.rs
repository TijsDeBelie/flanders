//! Optional render paths activate only after the device reports their required capabilities.
use bevy::prelude::*;

#[derive(Resource, Default)]
pub(crate) struct Capabilities {
    pub(crate) meshlets: bool,
    pub(crate) dlss: bool,
    pub(crate) ray_lighting: bool,
}

/// The ordinary building shader must leave a replacement material alone while it is active.
#[derive(Component)]
pub(crate) struct StandardShell;

pub(crate) struct UltraRenderPlugin;
impl Plugin for UltraRenderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Capabilities>();
        #[cfg(feature = "meshlets")]
        meshlets::install(app);
        #[cfg(feature = "nvidia")]
        nvidia::install(app);
        #[cfg(feature = "ray-tracing")]
        rays::install(app);
    }
}

pub(crate) fn prepare_app(_app: &mut App) {
    #[cfg(feature = "nvidia")]
    _app.insert_resource(bevy::anti_alias::dlss::DlssProjectId(uuid::uuid!(
        "b2653c52-6f0d-46a9-9f62-963940c6d96e"
    )));
}

#[cfg(feature = "meshlets")]
mod meshlets {
    use super::*;
    use crate::{
        building_surfaces::BuildingMaterial, graphics::Quality, renderer_options::RendererOptions,
    };
    use bevy::{
        mesh::{Indices, PrimitiveTopology},
        pbr::experimental::meshlet::{
            MESHLET_DEFAULT_VERTEX_POSITION_QUANTIZATION_FACTOR, MeshletMesh, MeshletMesh3d,
            MeshletPlugin,
        },
        render::renderer::RenderDevice,
        tasks::{AsyncComputeTaskPool, Task},
    };
    use futures_lite::future::{block_on, poll_once};
    use std::collections::HashMap;

    pub(super) fn install(app: &mut App) {
        app.add_plugins(MeshletPlugin {
            cluster_buffer_slots: 1 << 20,
        })
        .init_resource::<Bakes>()
        .add_systems(PreStartup, detect)
        .add_systems(Update, convert);
    }

    fn detect(device: Res<RenderDevice>, mut caps: ResMut<Capabilities>) {
        caps.meshlets = device
            .features()
            .contains(MeshletPlugin::required_wgpu_features());
    }

    enum Bake {
        Pending(Task<Option<MeshletMesh>>),
        Ready(Handle<MeshletMesh>),
        Unavailable,
    }

    #[derive(Resource, Default)]
    struct Bakes {
        entries: HashMap<AssetId<Mesh>, Bake>,
        materials: HashMap<AssetId<BuildingMaterial>, Handle<StandardMaterial>>,
    }

    #[derive(Component)]
    struct Original(Mesh3d, MeshMaterial3d<BuildingMaterial>);

    fn bake(input: &Mesh) -> Option<MeshletMesh> {
        if input.primitive_topology() != PrimitiveTopology::TriangleList
            || input.count_vertices() < 384
        {
            return None;
        }
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default());
        for attribute in [
            Mesh::ATTRIBUTE_POSITION,
            Mesh::ATTRIBUTE_NORMAL,
            Mesh::ATTRIBUTE_UV_0,
        ] {
            mesh.insert_attribute(attribute, input.attribute(attribute)?.clone());
        }
        let indices = input
            .indices()
            .cloned()
            .unwrap_or_else(|| Indices::U32((0..input.count_vertices() as u32).collect()));
        if indices.len() % 3 != 0 {
            return None;
        }
        mesh.insert_indices(indices);
        MeshletMesh::from_mesh(&mesh, MESHLET_DEFAULT_VERTEX_POSITION_QUANTIZATION_FACTOR).ok()
    }

    fn convert(
        mut commands: Commands,
        quality: Res<Quality>,
        caps: Res<Capabilities>,
        options: Res<RendererOptions>,
        camera: Option<Single<&GlobalTransform, With<Camera3d>>>,
        meshes: Res<Assets<Mesh>>,
        surfaces: Res<Assets<BuildingMaterial>>,
        mut material_assets: ResMut<Assets<StandardMaterial>>,
        mut output: ResMut<Assets<MeshletMesh>>,
        mut bakes: ResMut<Bakes>,
        candidates: Query<(
            Entity,
            &Mesh3d,
            &MeshMaterial3d<BuildingMaterial>,
            &GlobalTransform,
        )>,
        active: Query<(Entity, &Original, &GlobalTransform)>,
    ) {
        let eye = camera.map_or(Vec3::splat(f32::INFINITY), |camera| camera.translation());
        let enabled = *quality == Quality::Ultra
            && caps.meshlets
            && options.meshlets
            && !options.ray_lighting;
        let near =
            |at: &GlobalTransform| at.translation().distance_squared(eye) <= 144.0_f32.powi(2);
        for (entity, original, at) in &active {
            if !enabled || !near(at) {
                commands
                    .entity(entity)
                    .remove::<(
                        Original,
                        MeshletMesh3d,
                        MeshMaterial3d<StandardMaterial>,
                        StandardShell,
                    )>()
                    .insert((original.0.clone(), original.1.clone()));
            }
        }
        let bakes = &mut *bakes;
        for bake in bakes.entries.values_mut() {
            if let Bake::Pending(task) = bake
                && let Some(result) = block_on(poll_once(task))
            {
                *bake = result.map_or(Bake::Unavailable, |mesh| Bake::Ready(output.add(mesh)));
            }
        }
        if !enabled {
            return;
        }
        let mut jobs = bakes
            .entries
            .values()
            .filter(|entry| matches!(entry, Bake::Pending(_)))
            .count();
        for (entity, mesh, surface, at) in &candidates {
            if !near(at) {
                continue;
            }
            let Some(material) = surfaces.get(surface) else {
                continue;
            };
            if !matches!(material.base.alpha_mode, AlphaMode::Opaque) {
                continue;
            }
            let id = mesh.0.id();
            match bakes.entries.get(&id) {
                Some(Bake::Ready(handle)) => {
                    let material = bakes
                        .materials
                        .entry(surface.0.id())
                        .or_insert_with(|| material_assets.add(material.base.clone()));
                    commands
                        .entity(entity)
                        .remove::<(Mesh3d, MeshMaterial3d<BuildingMaterial>)>()
                        .insert((
                            Original(mesh.clone(), surface.clone()),
                            StandardShell,
                            MeshletMesh3d(handle.clone()),
                            MeshMaterial3d(material.clone()),
                        ));
                }
                None if jobs < 2 && bakes.entries.len() < 96 => {
                    if let Some(source) = meshes.get(mesh).cloned() {
                        bakes.entries.insert(
                            id,
                            Bake::Pending(
                                AsyncComputeTaskPool::get().spawn(async move { bake(&source) }),
                            ),
                        );
                        jobs += 1;
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(feature = "nvidia")]
mod nvidia {
    use super::*;
    use crate::{graphics::Quality, renderer_options::RendererOptions};
    use bevy::anti_alias::{
        dlss::{Dlss, DlssSuperResolutionFeature, DlssSuperResolutionSupported},
        taa::TemporalAntiAliasing,
    };

    pub(super) fn install(app: &mut App) {
        app.add_systems(PreStartup, detect)
            .add_systems(PostUpdate, super_resolution);
    }

    fn detect(mut caps: ResMut<Capabilities>, sr: Option<Res<DlssSuperResolutionSupported>>) {
        caps.dlss = sr.is_some();
    }

    fn super_resolution(
        mut commands: Commands,
        quality: Res<Quality>,
        caps: Res<Capabilities>,
        options: Res<RendererOptions>,
        cameras: Query<(Entity, Has<Dlss<DlssSuperResolutionFeature>>), With<Camera3d>>,
    ) {
        let enabled = caps.dlss
            && options.dlss
            && matches!(*quality, Quality::High | Quality::Ultra)
            && !(caps.ray_lighting && options.ray_lighting && *quality == Quality::Ultra);
        for (entity, active) in &cameras {
            if enabled && !active {
                commands
                    .entity(entity)
                    .remove::<TemporalAntiAliasing>()
                    .insert(Dlss::<DlssSuperResolutionFeature>::default());
            } else if !enabled && active {
                let mut entity = commands.entity(entity);
                entity.remove::<Dlss<DlssSuperResolutionFeature>>();
                if *quality == Quality::Ultra && !options.ray_lighting {
                    entity.insert(TemporalAntiAliasing::default());
                }
            }
        }
    }
}

#[cfg(feature = "ray-tracing")]
mod rays {
    use super::*;
    use crate::{
        building_surfaces::BuildingMaterial, graphics::Quality, ground_material::GroundMaterial,
        renderer_options::RendererOptions,
    };
    use bevy::{
        anti_alias::{
            dlss::{Dlss, DlssRayReconstructionFeature, DlssRayReconstructionSupported},
            taa::TemporalAntiAliasing,
        },
        core_pipeline::prepass::DeferredPrepass,
        pbr::{DefaultOpaqueRendererMethod, OpaqueRendererMethod},
        render::renderer::RenderDevice,
    };
    use bevy_solari::prelude::{RaytracingMesh3d, SolariLighting, SolariPlugins};
    use std::collections::HashMap;

    pub(super) fn install(app: &mut App) {
        app.add_plugins(SolariPlugins)
            .insert_resource(DefaultOpaqueRendererMethod::forward())
            .add_systems(PreStartup, detect)
            .add_systems(
                PostUpdate,
                (
                    camera,
                    material::<BuildingMaterial>,
                    material::<GroundMaterial>,
                )
                    .chain(),
            );
    }

    fn detect(
        mut caps: ResMut<Capabilities>,
        rr: Option<Res<DlssRayReconstructionSupported>>,
        device: Res<RenderDevice>,
    ) {
        caps.ray_lighting = rr.is_some()
            && device
                .features()
                .contains(SolariPlugins::required_wgpu_features());
    }

    fn enabled(quality: Quality, caps: &Capabilities, options: &RendererOptions) -> bool {
        caps.ray_lighting && options.ray_lighting && quality == Quality::Ultra
    }

    fn camera(
        mut commands: Commands,
        quality: Res<Quality>,
        caps: Res<Capabilities>,
        options: Res<RendererOptions>,
        mut opaque: ResMut<DefaultOpaqueRendererMethod>,
        cameras: Query<(Entity, Has<SolariLighting>), With<Camera3d>>,
    ) {
        let on = enabled(*quality, &caps, &options);
        for (entity, active) in &cameras {
            if on == active {
                continue;
            }
            if on {
                *opaque = DefaultOpaqueRendererMethod::deferred();
                commands
                    .entity(entity)
                    .remove::<TemporalAntiAliasing>()
                    .insert((
                        SolariLighting::default(),
                        Dlss::<DlssRayReconstructionFeature>::default(),
                    ));
            } else {
                *opaque = DefaultOpaqueRendererMethod::forward();
                let mut entity = commands.entity(entity);
                entity.remove::<(
                    SolariLighting,
                    Dlss<DlssRayReconstructionFeature>,
                    DeferredPrepass,
                )>();
                if *quality == Quality::Ultra && !options.dlss {
                    entity.insert(TemporalAntiAliasing::default());
                }
            }
        }
    }

    trait RasterBase: Material {
        fn base(&self) -> StandardMaterial;
    }
    impl RasterBase for BuildingMaterial {
        fn base(&self) -> StandardMaterial {
            self.base.clone()
        }
    }
    impl RasterBase for GroundMaterial {
        fn base(&self) -> StandardMaterial {
            self.base.clone()
        }
    }

    #[derive(Component)]
    struct Original<M: Material>(Handle<M>);

    fn material<M: RasterBase>(
        mut commands: Commands,
        quality: Res<Quality>,
        caps: Res<Capabilities>,
        options: Res<RendererOptions>,
        source: Res<Assets<M>>,
        mut standard: ResMut<Assets<StandardMaterial>>,
        candidates: Query<(Entity, &Mesh3d, &MeshMaterial3d<M>)>,
        originals: Query<(Entity, &Original<M>)>,
        mut cached: Local<HashMap<AssetId<M>, Handle<StandardMaterial>>>,
    ) {
        if !enabled(*quality, &caps, &options) {
            for (entity, original) in &originals {
                commands
                    .entity(entity)
                    .remove::<(
                        Original<M>,
                        RaytracingMesh3d,
                        MeshMaterial3d<StandardMaterial>,
                        StandardShell,
                    )>()
                    .insert(MeshMaterial3d(original.0.clone()));
            }
            return;
        }
        for (entity, mesh, material) in &candidates {
            let Some(source) = source.get(material) else {
                continue;
            };
            let replacement = cached.entry(material.0.id()).or_insert_with(|| {
                let mut base = source.base();
                base.opaque_render_method = OpaqueRendererMethod::Deferred;
                standard.add(base)
            });
            commands
                .entity(entity)
                .remove::<MeshMaterial3d<M>>()
                .insert((
                    Original(material.0.clone()),
                    StandardShell,
                    RaytracingMesh3d(mesh.0.clone()),
                    MeshMaterial3d(replacement.clone()),
                ));
        }
    }
}
