//! The pieces field armies are drawn with: the captain's banner (tools/assets/src/render/armybanner.ts),
//! the camp an army pitches where it stops (render/armycamp.ts), and the boats, flags and dots of
//! render/field.ts. What each army shows is decided in field.rs.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    ecs::system::SystemParam,
    light::NotShadowCaster,
    mesh::MeshVertexBufferLayoutRef,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::render_resource::{
        AsBindGroup, CompareFunction, PrimitiveTopology, RenderPipelineDescriptor,
        SpecializedMeshPipelineError,
    },
};

use crate::{
    camp_layout::{Camp, Store},
    figure::Geo,
};

const GOLD: u32 = 0xd9a93a;
const WOOD: u32 = 0x4a3420;
const LOG: u32 = 0x6e4e30;
const CANVAS: u32 = 0xe6dcc0;
/// The strips of a banner's pennant.
pub(crate) const STRIPS: usize = 5;
/// The pennant's length and its height at the pole.
const PENNANT: Vec2 = Vec2::new(2.0, 1.3);
/// Where the middle of the pennant hangs on the banner.
pub(crate) const CLOTH_AT: Vec3 = Vec3::new(1.0, 3.3, 0.0);
/// Seconds a part of the camp takes to come up.
const RISE: f32 = 0.7;

/// Marks that show through the ground and what stands on it: the ring under a chosen army and
/// its route.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub(crate) struct Overlay {}

impl MaterialExtension for Overlay {
    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(depth) = &mut descriptor.depth_stencil {
            depth.depth_compare = Some(CompareFunction::Always);
            depth.depth_write_enabled = Some(false);
        }
        Ok(())
    }
}

pub(crate) type OverlayMaterial = ExtendedMaterial<StandardMaterial, Overlay>;

pub(crate) fn colour(hex: u32) -> Color {
    Color::srgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn toward(hex: u32, target: Color, share: f32) -> Color {
    let (from, to) = (colour(hex).to_linear(), target.to_linear());
    from.mix(&to, share).into()
}

/// The shapes and materials every army shares.
#[derive(Resource, Clone)]
pub(crate) struct FieldArt {
    /// Vertex-coloured wood, canvas, stone and stores.
    plain: Handle<StandardMaterial>,
    gold: Handle<StandardMaterial>,
    /// The owner's colour, the same darkened, and the same paled (the shield's field).
    cloth: [Handle<StandardMaterial>; 3],
    water: Handle<StandardMaterial>,
    flame: Handle<StandardMaterial>,
    dots_material: Handle<StandardMaterial>,
    pub ring_material: Handle<OverlayMaterial>,
    pub route_material: Handle<OverlayMaterial>,
    painted: Option<u32>,

    banner_pole: Handle<Mesh>,
    banner_finial: Handle<Mesh>,
    banner_plate: Handle<Mesh>,
    banner_field: Handle<Mesh>,
    strips: [Handle<Mesh>; STRIPS],
    strip_edges: [Handle<Mesh>; STRIPS],
    flag_pole: Handle<Mesh>,
    flag_cloth: Handle<Mesh>,
    ring: Handle<Mesh>,
    tent: Handle<Mesh>,
    pennant: Handle<Mesh>,
    stones: Handle<Mesh>,
    flame_mesh: Handle<Mesh>,
    log: Handle<Mesh>,
    gate: Handle<Mesh>,
    trough: Handle<Mesh>,
    trough_water: Handle<Mesh>,
    boat: Handle<Mesh>,
}

/// A flat upright cloth or board between two corners in the xy plane.
fn sheet(low: Vec2, high: Vec2, z: f32, hex: u32) -> Geo {
    let at = |x: f32, y: f32| Vec3::new(x, y, z);
    let (a, b, c, d) = (
        at(low.x, low.y),
        at(high.x, low.y),
        at(high.x, high.y),
        at(low.x, high.y),
    );
    Geo::triangles(&[[a, b, c], [a, c, d]], hex)
}

fn boxed(w: f32, h: f32, d: f32, hex: u32, x: f32, y: f32, z: f32) -> Geo {
    Geo::boxed(Vec3::new(w, h, d), hex, Vec3::new(x, y, z))
}

fn post(top: f32, bottom: f32, height: f32, sides: u32, hex: u32) -> Geo {
    Geo::cylinder(top, bottom, height, sides, hex).moved(Vec3::Y * height * 0.5)
}

/// The boat a crossing army rows (`buildHull` and `makeBoat` of render/field.ts).
fn boat() -> Geo {
    // x, half-beam, sheer (top rail). The stem at +x rises higher than the stern.
    const STATIONS: [[f32; 3]; 8] = [
        [-3.15, 0.0, 0.72],
        [-2.45, 0.52, 0.58],
        [-1.55, 0.76, 0.49],
        [-0.45, 0.86, 0.45],
        [0.65, 0.87, 0.45],
        [1.7, 0.73, 0.53],
        [2.55, 0.43, 0.68],
        [3.32, 0.0, 0.95],
    ];
    const BANDS: [[f32; 2]; 9] = [
        [0.0, -0.32],
        [0.36, -0.14],
        [0.68, 0.05],
        [0.88, 0.23],
        [1.0, 0.45],
        [1.035, 0.51],
        [0.94, 0.48],
        [0.49, -0.12],
        [0.0, -0.18],
    ];
    const COLOURS: [u32; 8] = [
        0x513621, 0x6d442a, 0x845333, 0x93623c, 0x533921, 0x412d22, 0x714b30, 0x62442f,
    ];
    let mut hull = Geo::default();
    let vertex = |i: usize, j: usize, side: f32| {
        let ([x, beam, rail], [wide, low]) = (STATIONS[i], BANDS[j]);
        Vec3::new(
            x,
            low + (rail - 0.45) * (0.5 + 0.5 * wide),
            side * wide * beam,
        )
    };
    for side in [-1.0, 1.0] {
        for (j, hex) in COLOURS.into_iter().enumerate() {
            for i in 0..STATIONS.len() - 1 {
                let (a, b, c, d) = (
                    vertex(i, j, side),
                    vertex(i + 1, j, side),
                    vertex(i + 1, j + 1, side),
                    vertex(i, j + 1, side),
                );
                let shade = 0.94 + 0.05 * (i % 3) as f32;
                hull = hull.with(Geo::triangles(&[[a, b, d], [b, c, d]], hex).shaded(|_| shade));
            }
        }
    }
    const OAK: u32 = 0x8a623a;
    for x in [-1.22, -0.13, 1.04] {
        hull = hull.with(boxed(0.26, 0.09, 1.39, OAK, x, 0.31, 0.0));
    }
    for side in [-1.0, 1.0] {
        let shaft = Geo::cylinder(0.035, 0.038, 1.89, 6, 0x413021)
            .turned(Quat::from_rotation_x(FRAC_PI_2))
            .moved(Vec3::Z * side * 0.45);
        let paddle = boxed(0.19, 0.055, 0.43, OAK, 0.0, 0.0, side * 1.45);
        hull = hull.with(
            shaft
                .with(paddle)
                .turned(Quat::from_rotation_y(side * -0.29))
                .moved(Vec3::new(0.13, 0.3, side * 0.62)),
        );
    }
    hull
}

/// One of the stores round a camp, standing at the origin.
fn store(kind: Store) -> Geo {
    match kind {
        Store::Barrel => post(0.38, 0.34, 0.85, 8, 0x7a5530),
        Store::Crate => boxed(0.8, 0.7, 0.8, 0x9a7a4c, 0.0, 0.35, 0.0),
        Store::Hay => boxed(1.1, 0.6, 0.7, 0xc9b25a, 0.0, 0.3, 0.0),
        Store::Bench => Geo::cylinder(0.15, 0.15, 1.4, 6, LOG)
            .turned(Quat::from_rotation_z(FRAC_PI_2))
            .moved(Vec3::Y * 0.15),
        Store::SpearRack => {
            let mut rack = boxed(2.0, 0.08, 0.08, WOOD, 0.0, 1.0, 0.0);
            for x in [-0.9, 0.9] {
                rack = rack.with(post(0.05, 0.05, 1.2, 4, WOOD).moved(Vec3::X * x));
            }
            for i in 0..5 {
                let lean = Quat::from_euler(EulerRot::XYZ, -0.12, 0.0, (i as f32 - 2.0) * 0.05);
                rack = rack.with(
                    post(0.025, 0.025, 2.3, 4, 0x9aa0a8)
                        .turned(lean)
                        .moved(Vec3::new(-0.7 + i as f32 * 0.35, 0.0, 0.1)),
                );
            }
            rack
        }
        Store::Wagon => {
            let mut wagon = boxed(3.0, 0.3, 1.5, WOOD, 0.0, 0.8, 0.0)
                .with(boxed(2.6, 0.9, 1.3, CANVAS, 0.0, 1.4, 0.0));
            for x in [-1.0, 1.0] {
                for z in [-0.85, 0.85] {
                    wagon = wagon.with(
                        Geo::cylinder(0.5, 0.5, 0.12, 10, WOOD)
                            .turned(Quat::from_rotation_x(FRAC_PI_2))
                            .moved(Vec3::new(x, 0.5, z)),
                    );
                }
            }
            wagon
        }
        Store::Tower => {
            let mut tower = boxed(2.0, 0.12, 2.0, WOOD, 0.0, 3.1, 0.0).with(
                Geo::cone(1.8, 1.1, 4, CANVAS)
                    .faceted()
                    .turned(Quat::from_rotation_y(FRAC_PI_4))
                    .moved(Vec3::Y * 4.2),
            );
            for x in [-0.85, 0.85] {
                for z in [-0.85, 0.85] {
                    tower = tower.with(
                        post(0.1, 0.13, 3.6, 5, LOG)
                            .turned(Quat::from_euler(EulerRot::XYZ, -z * 0.06, 0.0, x * 0.06))
                            .moved(Vec3::new(x, 0.0, z)),
                    );
                }
            }
            tower
        }
    }
}

fn tent() -> Geo {
    let door = sheet(Vec2::new(-0.35, -0.525), Vec2::new(0.35, 0.525), 0.0, 0x2a2018)
        .turned(Quat::from_rotation_x(-0.42))
        .moved(Vec3::new(0.0, 0.45, 0.78));
    Geo::cone(1.7, 1.9, 4, CANVAS)
        .faceted()
        .turned(Quat::from_rotation_y(FRAC_PI_4))
        .moved(Vec3::Y * 0.95)
        .with(door)
        .with(post(0.035, 0.035, 1.1, 4, WOOD).moved(Vec3::Y * 1.85))
}

impl FieldArt {
    pub(crate) fn new(
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        overlays: &mut Assets<OverlayMaterial>,
    ) -> Self {
        let two_sided = StandardMaterial {
            perceptual_roughness: 0.92,
            double_sided: true,
            cull_mode: None,
            ..default()
        };
        let mut overlay = |base_color: Color| {
            overlays.add(OverlayMaterial {
                base: StandardMaterial {
                    base_color,
                    unlit: true,
                    alpha_mode: AlphaMode::Blend,
                    double_sided: true,
                    cull_mode: None,
                    depth_bias: 200.0,
                    ..default()
                },
                extension: Overlay {},
            })
        };
        let ring_material = overlay(colour(0xffd34d).with_alpha(0.9));
        let route_material = overlay(Color::WHITE.with_alpha(0.9));
        let cloth = || StandardMaterial {
            perceptual_roughness: 0.8,
            ..two_sided.clone()
        };
        let white = 0xffffff;
        let step = PENNANT.x / STRIPS as f32;
        let height = |i: usize| PENNANT.y * (1.0 - 0.16 * i as f32);
        // each strip hangs from its own top-left hinge
        let strips = std::array::from_fn(|i| {
            let half = step * 0.52;
            meshes.add(
                sheet(
                    Vec2::new(step * 0.5 - half, -height(i)),
                    Vec2::new(step * 0.5 + half, 0.0),
                    0.0,
                    white,
                )
                .mesh(),
            )
        });
        let strip_edges = std::array::from_fn(|i| {
            let (left, right) = (step * 0.5 - step * 0.52, step * 0.5 + step * 0.52);
            let mut edges = Geo::default();
            // in front of the cloth and behind it, so the hem shows from both sides
            for z in [-0.01, 0.01] {
                edges = edges
                    .with(sheet(Vec2::new(left, -0.1), Vec2::new(right, 0.0), z, GOLD))
                    .with(sheet(
                        Vec2::new(left, -height(i)),
                        Vec2::new(right, -height(i) + 0.09),
                        z,
                        GOLD,
                    ));
            }
            meshes.add(edges.mesh())
        });
        let shield = |top: f32, bottom: f32, thick: f32| {
            Geo::cylinder(top, bottom, thick, 6, white)
                .faceted()
                .turned(Quat::from_rotation_x(FRAC_PI_2))
                .mesh()
        };
        let mut gate = boxed(0.2, 0.22, 5.4, WOOD, 0.0, 3.2, 0.0);
        for z in [-2.7, 2.7] {
            gate = gate.with(post(0.16, 0.2, 3.4, 6, LOG).moved(Vec3::Z * z));
        }
        let mut trough = boxed(4.2, 0.55, 0.8, WOOD, 0.0, 0.275, 0.0);
        for x in [-1.7, 1.7] {
            trough = trough.with(boxed(0.2, 0.3, 0.7, WOOD, x, 0.1, 0.0));
        }
        Self {
            plain: materials.add(two_sided.clone()),
            gold: materials.add(StandardMaterial {
                base_color: colour(GOLD),
                perceptual_roughness: 0.4,
                metallic: 0.3,
                ..default()
            }),
            cloth: [
                materials.add(cloth()),
                materials.add(cloth()),
                materials.add(cloth()),
            ],
            water: materials.add(StandardMaterial {
                base_color: colour(0x3f8fd0),
                perceptual_roughness: 0.15,
                metallic: 0.1,
                ..default()
            }),
            flame: materials.add(StandardMaterial {
                base_color: colour(0xff9a2e),
                unlit: true,
                ..default()
            }),
            dots_material: materials.add(StandardMaterial {
                base_color: colour(0xfff1b8).with_alpha(0.9),
                unlit: true,
                alpha_mode: AlphaMode::Blend,
                double_sided: true,
                cull_mode: None,
                depth_bias: 60.0,
                ..default()
            }),
            ring_material,
            route_material,
            painted: None,
            banner_pole: meshes.add(post(0.07, 0.09, 4.6, 6, 0x3a2814).mesh()),
            banner_finial: meshes.add(
                Geo::sphere(0.16, 8, 6, white)
                    .moved(Vec3::Y * 4.68)
                    .with(Geo::cone(0.09, 0.45, 6, white).moved(Vec3::Y * 5.0))
                    .mesh(),
            ),
            banner_plate: meshes.add(shield(0.4, 0.3, 0.05)),
            banner_field: meshes.add(shield(0.28, 0.2, 0.07)),
            strips,
            strip_edges,
            flag_pole: meshes.add(post(0.05, 0.05, 2.6, 5, WOOD).mesh()),
            flag_cloth: meshes
                .add(sheet(Vec2::new(-0.5, -0.3), Vec2::new(0.5, 0.3), 0.0, white).mesh()),
            ring: meshes.add(
                Annulus::new(1.0, 1.15)
                    .mesh()
                    .resolution(40)
                    .build()
                    .rotated_by(Quat::from_rotation_x(-FRAC_PI_2)),
            ),
            tent: meshes.add(tent().mesh()),
            pennant: meshes
                .add(sheet(Vec2::new(0.005, -0.15), Vec2::new(0.555, 0.15), 0.0, white).mesh()),
            stones: meshes.add(post(0.55, 0.65, 0.16, 8, 0x55524c).faceted().mesh()),
            flame_mesh: meshes.add(
                Geo::cone(0.24, 0.7, 5, white)
                    .moved(Vec3::Y * 0.45)
                    .mesh(),
            ),
            log: meshes.add(post(0.03, 0.17, 1.9, 6, LOG).faceted().mesh()),
            gate: meshes.add(gate.mesh()),
            trough: meshes.add(trough.mesh()),
            trough_water: meshes.add(boxed(3.9, 0.02, 0.5, white, 0.0, 0.56, 0.0).mesh()),
            boat: meshes.add(boat().mesh()),
        }
    }

    /// The same art with cloth of its own, for another village's colours.
    pub(crate) fn redyed(&self, materials: &mut Assets<StandardMaterial>) -> Self {
        let own = |cloth: &Handle<StandardMaterial>| {
            let cloth = materials.get(cloth).cloned().unwrap_or_default();
            materials.add(cloth)
        };
        Self {
            cloth: self.cloth.each_ref().map(own),
            painted: None,
            ..self.clone()
        }
    }

    /// Dyes every banner, pennant and flag in the owner's colour.
    pub(crate) fn paint(&mut self, hex: u32, materials: &mut Assets<StandardMaterial>) {
        if self.painted == Some(hex) {
            return;
        }
        self.painted = Some(hex);
        let tones = [
            colour(hex),
            toward(hex, Color::BLACK, 0.22),
            toward(hex, Color::WHITE, 0.55),
        ];
        for (handle, tone) in self.cloth.iter().zip(tones) {
            if let Some(mut material) = materials.get_mut(handle) {
                material.base_color = tone;
            }
        }
    }

    /// A line of dots, rebuilt every frame: they run along the route.
    pub(crate) fn dots_mesh(points: &[Vec3]) -> Mesh {
        const SIDES: u32 = 8;
        let mut positions = Vec::with_capacity(points.len() * 9);
        let mut indices = Vec::with_capacity(points.len() * 24);
        for &at in points {
            let middle = positions.len() as u32;
            positions.push(at.to_array());
            for k in 0..SIDES {
                let round = Vec2::from_angle(k as f32 / SIDES as f32 * std::f32::consts::TAU) * 0.22;
                positions.push([at.x + round.x, at.y, at.z + round.y]);
                indices.extend([middle, middle + 1 + (k + 1) % SIDES, middle + 1 + k]);
            }
        }
        flat_mesh(positions, None, indices)
    }

    /// The route of a chosen army, laid on the ground: white for walking, orange where trees
    /// are felled, blue across water, and red where there is no way (`PathLine.set`).
    /// `points` are [x, z, mode] from the army on.
    pub(crate) fn route_mesh(
        points: &[[f32; 3]],
        possible: bool,
        height: impl Fn(Vec2) -> f32,
    ) -> Mesh {
        const COLOURS: [[f32; 3]; 3] = [[1.0, 1.0, 1.0], [1.0, 0.6, 0.15], [0.35, 0.7, 1.0]];
        let (mut positions, mut colours, mut indices) = (Vec::new(), Vec::new(), Vec::new());
        for leg in points.windows(2) {
            let (from, to) = (
                Vec2::new(leg[0][0], leg[0][1]),
                Vec2::new(leg[1][0], leg[1][1]),
            );
            let colour = if possible {
                *COLOURS.get(leg[1][2] as usize).unwrap_or(&COLOURS[0])
            } else {
                [1.0, 0.3, 0.25]
            };
            let way = to - from;
            let length = way.length();
            let steps = (length / 1.5).ceil().max(1.0) as usize;
            let across = way.perp() / length.max(1e-6) * 0.32;
            for step in 0..=steps {
                let at = from + way * (step as f32 / steps as f32);
                let y = height(at).max(0.3) + 0.35;
                let dash = if step % 2 == 0 { 1.0 } else { 0.55 };
                for edge in [at + across, at - across] {
                    positions.push([edge.x, y, edge.y]);
                    colours.push([colour[0] * dash, colour[1] * dash, colour[2] * dash, 1.0]);
                }
                if step > 0 {
                    let k = positions.len() as u32 - 4;
                    indices.extend([k, k + 1, k + 2, k + 1, k + 3, k + 2]);
                }
            }
        }
        flat_mesh(positions, Some(colours), indices)
    }
}

fn flat_mesh(positions: Vec<[f32; 3]>, colours: Option<Vec<[f32; 4]>>, indices: Vec<u32>) -> Mesh {
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(bevy::mesh::Indices::U32(indices));
    match colours {
        Some(colours) => mesh.with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours),
        None => mesh,
    }
}

/// What is needed to put the pieces up and move them.
#[derive(SystemParam)]
pub(crate) struct Stage<'w, 's> {
    pub commands: Commands<'w, 's>,
    transforms: Query<'w, 's, &'static mut Transform>,
    visibility: Query<'w, 's, &'static mut Visibility>,
    models: Query<'w, 's, &'static WorldAssetRoot>,
    pub meshes: ResMut<'w, Assets<Mesh>>,
}

impl Stage<'_, '_> {
    /// Moves a piece (one spawned this frame has no components yet, so it is given them).
    pub(crate) fn place(&mut self, entity: Entity, to: Transform) {
        if let Ok(mut transform) = self.transforms.get_mut(entity) {
            transform.set_if_neq(to);
        } else {
            self.commands.entity(entity).insert(to);
        }
    }

    pub(crate) fn turn(&mut self, entity: Entity, to: Quat) {
        if let Ok(mut transform) = self.transforms.get_mut(entity)
            && transform.rotation != to
        {
            transform.rotation = to;
        }
    }

    /// Gives an entity a model of the asset pack, once.
    pub(crate) fn model(&mut self, entity: Entity, model: &Handle<WorldAsset>) {
        if self
            .models
            .get(entity)
            .is_ok_and(|current| current.0 == *model)
        {
            return;
        }
        self.commands
            .entity(entity)
            .insert(WorldAssetRoot(model.clone()));
    }

    pub(crate) fn show(&mut self, entity: Entity, on: bool) {
        let wanted = if on {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if let Ok(mut visibility) = self.visibility.get_mut(entity) {
            visibility.set_if_neq(wanted);
        } else {
            self.commands.entity(entity).insert(wanted);
        }
    }

    fn part(
        &mut self,
        parent: Option<Entity>,
        mesh: &Handle<Mesh>,
        material: &Handle<StandardMaterial>,
        at: Transform,
    ) -> Entity {
        let mut part = self.commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            at,
            Visibility::Inherited,
        ));
        if let Some(parent) = parent {
            part.insert(ChildOf(parent));
        }
        part.id()
    }

    fn group(&mut self, parent: Option<Entity>, at: Transform) -> Entity {
        let mut group = self.commands.spawn((at, Visibility::Inherited));
        if let Some(parent) = parent {
            group.insert(ChildOf(parent));
        }
        group.id()
    }

    pub(crate) fn drop(&mut self, entity: Entity) {
        self.commands.entity(entity).despawn();
    }
}

fn turned(at: Vec3, yaw: f32) -> Transform {
    Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw))
}

/// An army's captain's banner: a dark pole with a golden ball and spear-head, and a long pennant
/// of five strips in two tones of the owner's colour, narrowing towards the tip, edged in gold,
/// with a gold shield on the first strips.
pub(crate) struct Banner {
    pub root: Entity,
    cloth: Entity,
    strips: [Entity; STRIPS],
}

impl Banner {
    pub(crate) fn raise(stage: &mut Stage, art: &FieldArt) -> Self {
        let root = stage.group(None, Transform::IDENTITY);
        stage.part(Some(root), &art.banner_pole, &art.plain, Transform::IDENTITY);
        stage.part(Some(root), &art.banner_finial, &art.gold, Transform::IDENTITY);
        let cloth = stage.group(Some(root), Transform::from_translation(CLOTH_AT));
        let step = PENNANT.x / STRIPS as f32;
        let strips = std::array::from_fn(|i| {
            let strip = stage.group(Some(cloth), Self::hinge(i, 0.0));
            let tone = &art.cloth[i % 2];
            stage.part(Some(strip), &art.strips[i], tone, Transform::IDENTITY);
            stage.part(
                Some(strip),
                &art.strip_edges[i],
                &art.plain,
                Transform::IDENTITY,
            );
            strip
        });
        let shield = Transform::from_xyz(step * 0.9 - PENNANT.x * 0.5, 0.0, 0.0);
        stage.part(Some(cloth), &art.banner_plate, &art.gold, shield);
        stage.part(Some(cloth), &art.banner_field, &art.cloth[2], shield);
        Self {
            root,
            cloth,
            strips,
        }
    }

    fn hinge(strip: usize, turn: f32) -> Transform {
        let step = PENNANT.x / STRIPS as f32;
        turned(
            Vec3::new(
                strip as f32 * step - PENNANT.x * 0.5,
                PENNANT.y * 0.5,
                0.0,
            ),
            turn,
        )
    }

    /// How far the cloth has swung round the pole.
    pub(crate) fn sway(t: f32, seed: f32) -> f32 {
        (t * 3.0 + seed).sin() * 0.2
    }

    /// Each strip turns a little after the one before it, more towards the tip, and the whole
    /// cloth sways about the pole.
    pub(crate) fn wave(&self, stage: &mut Stage, t: f32, seed: f32) {
        stage.place(self.cloth, turned(CLOTH_AT, Self::sway(t, seed)));
        for (i, &strip) in self.strips.iter().enumerate() {
            let turn = (t * 5.0 + seed - i as f32 * 0.9).sin() * (0.1 + 0.06 * i as f32);
            stage.place(strip, Self::hinge(i, turn));
        }
    }
}

/// The dotted line from an army to where it is going, and the little flag there.
pub(crate) struct Marks {
    dots: Entity,
    dots_mesh: Handle<Mesh>,
    flag: Entity,
    cloth: Entity,
}

impl Marks {
    pub(crate) fn lay(stage: &mut Stage, art: &FieldArt) -> Self {
        let dots_mesh = stage.meshes.add(FieldArt::dots_mesh(&[Vec3::ZERO]));
        let dots = stage.part(None, &dots_mesh, &art.dots_material, Transform::IDENTITY);
        stage
            .commands
            .entity(dots)
            .insert((NotShadowCaster, NoFrustumCulling));
        let flag = stage.group(None, Transform::IDENTITY);
        stage.part(Some(flag), &art.flag_pole, &art.plain, Transform::IDENTITY);
        let cloth = stage.part(
            Some(flag),
            &art.flag_cloth,
            &art.cloth[0],
            Transform::from_xyz(0.5, 2.25, 0.0),
        );
        Self {
            dots,
            dots_mesh,
            flag,
            cloth,
        }
    }

    pub(crate) fn draw(
        &self,
        stage: &mut Stage,
        dots: &[Vec3],
        destination: Vec3,
        t: f32,
        seed: f32,
    ) {
        stage.show(self.dots, !dots.is_empty());
        if !dots.is_empty() {
            let _ = stage
                .meshes
                .insert(self.dots_mesh.id(), FieldArt::dots_mesh(dots));
        }
        stage.show(self.flag, true);
        stage.place(self.flag, Transform::from_translation(destination));
        stage.place(
            self.cloth,
            turned(Vec3::new(0.5, 2.25, 0.0), (t * 3.0 + seed).sin() * 0.3),
        );
    }

    pub(crate) fn hide(&self, stage: &mut Stage) {
        stage.show(self.dots, false);
        stage.show(self.flag, false);
    }

    pub(crate) fn clear(&self, stage: &mut Stage) {
        stage.drop(self.dots);
        stage.drop(self.flag);
    }
}

pub(crate) fn launch_boat(stage: &mut Stage, art: &FieldArt) -> Entity {
    stage.part(None, &art.boat, &art.plain, Transform::IDENTITY)
}

/// The ring under a chosen army.
pub(crate) fn selection_ring(stage: &mut Stage, art: &FieldArt) -> Entity {
    stage
        .commands
        .spawn((
            Mesh3d(art.ring.clone()),
            MeshMaterial3d(art.ring_material.clone()),
            NotShadowCaster,
            Transform::default(),
            Visibility::Hidden,
        ))
        .id()
}

/// How much of a camp is up.
#[derive(Clone, Copy)]
pub(crate) struct Pitched {
    pub tents: usize,
    pub logs: usize,
    pub trough: bool,
    pub stores: bool,
}

struct TentView {
    root: Entity,
    pennant: Entity,
    born: Option<f32>,
}

impl TentView {
    fn new(stage: &mut Stage, art: &FieldArt, parent: Entity, commander: bool) -> Self {
        let root = stage.group(Some(parent), Transform::IDENTITY);
        stage.part(Some(root), &art.tent, &art.plain, Transform::IDENTITY);
        let pennant = stage.part(
            Some(root),
            &art.pennant,
            if commander { &art.gold } else { &art.cloth[0] },
            Transform::from_xyz(0.0, 2.7, 0.0),
        );
        Self {
            root,
            pennant,
            born: None,
        }
    }
}

/// What an army pitches where it has stopped: tents round fires, a fence of spiked logs, a
/// watering trough and stores. Each part rises out of the ground when its turn comes.
pub(crate) struct CampView {
    root: Entity,
    visible: bool,
    tents: Vec<TentView>,
    fires: Vec<(Entity, Entity)>,
    logs: Vec<(Entity, Option<f32>)>,
    gate: Entity,
    gate_flames: [Entity; 2],
    trough: Entity,
    trough_born: Option<f32>,
    /// The stores and the commander's pavilion, made once for a layout.
    stores: Option<(Entity, Handle<Mesh>)>,
    commander: Option<TentView>,
    laid: Option<Camp>,
}

impl CampView {
    pub(crate) fn new(stage: &mut Stage, art: &FieldArt) -> Self {
        let root = stage.group(None, Transform::IDENTITY);
        let gate = stage.part(Some(root), &art.gate, &art.plain, Transform::IDENTITY);
        let gate_flames = [-2.7, 2.7].map(|z| {
            stage.part(
                Some(gate),
                &art.pennant,
                &art.cloth[0],
                turned(Vec3::new(0.0, 3.0, z), FRAC_PI_2),
            );
            stage.part(
                Some(gate),
                &art.flame_mesh,
                &art.flame,
                Transform::from_xyz(0.0, 3.45, z),
            )
        });
        let trough = stage.part(Some(root), &art.trough, &art.plain, Transform::IDENTITY);
        stage.part(
            Some(trough),
            &art.trough_water,
            &art.water,
            Transform::IDENTITY,
        );
        Self {
            root,
            visible: true,
            tents: Vec::new(),
            fires: Vec::new(),
            logs: Vec::new(),
            gate,
            gate_flames,
            trough,
            trough_born: None,
            stores: None,
            commander: None,
            laid: None,
        }
    }

    pub(crate) fn is_up(&self) -> bool {
        self.visible
    }

    /// How many of its tents stand.
    pub(crate) fn standing_tents(&self) -> usize {
        self.tents.iter().filter(|tent| tent.born.is_some()).count()
    }

    pub(crate) fn has_trough(&self) -> bool {
        self.trough_born.is_some()
    }

    /// Shows the parts of `camp` that are up. `ground` gives the height at a place, `scene` turns
    /// a place into scene coordinates.
    pub(crate) fn show(
        &mut self,
        stage: &mut Stage,
        art: &FieldArt,
        camp: &Camp,
        up: Pitched,
        t: f32,
        ground: impl Fn(Vec2) -> Vec3,
    ) {
        if !self.visible {
            stage.show(self.root, true);
            self.visible = true;
        }
        if self.laid.as_ref() != Some(camp) {
            self.furnish(stage, art, camp, &ground);
        }
        while self.tents.len() < camp.tents.len() {
            let tent = TentView::new(stage, art, self.root, false);
            self.tents.push(tent);
        }
        for (i, tent) in self.tents.iter_mut().enumerate() {
            let place = camp.tents.get(i).filter(|_| i < up.tents);
            stage.show(tent.root, place.is_some());
            let Some(place) = place else {
                tent.born = None;
                continue;
            };
            // each tent rises on its own, from the moment its turn comes
            let k = ((t - *tent.born.get_or_insert(t)) / RISE).min(1.0);
            stage.place(
                tent.root,
                turned(ground(place.at) - Vec3::Y * (1.0 - k) * 1.6, place.yaw)
                    .with_scale(Vec3::splat(0.4 + 0.6 * k)),
            );
            stage.place(
                tent.pennant,
                turned(Vec3::Y * 2.7, (t * 3.0 + i as f32).sin() * 0.35),
            );
        }
        while self.fires.len() < camp.fires.len() {
            let stones = stage.part(
                Some(self.root),
                &art.stones,
                &art.plain,
                Transform::IDENTITY,
            );
            let flame = stage.part(
                Some(stones),
                &art.flame_mesh,
                &art.flame,
                Transform::IDENTITY,
            );
            stage.commands.entity(flame).insert(NotShadowCaster);
            self.fires.push((stones, flame));
        }
        for (i, &(stones, flame)) in self.fires.iter().enumerate() {
            let fire = camp.fires.get(i).filter(|fire| up.tents >= fire.after);
            stage.show(stones, fire.is_some());
            if let Some(fire) = fire {
                stage.place(stones, Transform::from_translation(ground(fire.at)));
                let i = i as f32;
                let flicker = 0.8 + 0.35 * (t * 11.0 + i * 2.1).sin() * (t * 7.3 + i).sin();
                stage.place(
                    flame,
                    Transform::from_scale(Vec3::new(1.0, flicker, 1.0)),
                );
            }
        }

        let logs = camp.stakes.len().min(up.logs);
        while self.logs.len() < logs {
            let log = stage.part(Some(self.root), &art.log, &art.plain, Transform::IDENTITY);
            self.logs.push((log, None));
        }
        for (i, (log, born)) in self.logs.iter_mut().enumerate() {
            stage.show(*log, i < logs);
            if i >= logs {
                *born = None;
                continue;
            }
            let k = ((t - *born.get_or_insert(t)) / RISE).min(1.0);
            let stake = camp.stakes[i];
            let lean = 0.42 + ((i * 7) % 5) as f32 * 0.03;
            stage.place(
                *log,
                Transform::from_translation(ground(stake.at) - Vec3::Y * (1.0 - k) * 1.2)
                    .with_rotation(Quat::from_euler(EulerRot::YXZ, stake.yaw, lean, 0.0))
                    .with_scale(Vec3::new(1.0, 0.85 + ((i * 3) % 4) as f32 * 0.07, 1.0)),
            );
        }

        if let Some((stores, _)) = &self.stores {
            stage.show(*stores, up.stores);
        }
        if let (Some(tent), Some(place)) = (&self.commander, camp.commander) {
            stage.show(tent.root, up.stores);
            stage.place(
                tent.root,
                turned(ground(place.at), place.yaw).with_scale(Vec3::splat(1.6)),
            );
            stage.place(
                tent.pennant,
                turned(Vec3::Y * 2.7, (t * 2.4).sin() * 0.35),
            );
        }

        // the gate stands once the fence is started
        let gate = camp.gate.filter(|_| logs > 0);
        stage.show(self.gate, gate.is_some());
        if let Some([a, b]) = gate {
            stage.place(
                self.gate,
                turned(ground((a.at + b.at) / 2.0), a.yaw + FRAC_PI_2),
            );
            for (i, (&flame, z)) in self.gate_flames.iter().zip([-2.7, 2.7]).enumerate() {
                let i = i as f32;
                let flicker = 0.7 + 0.35 * (t * 12.0 + i * 2.0).sin() * (t * 7.1 + i).sin();
                stage.place(
                    flame,
                    Transform::from_xyz(0.0, 3.45, z).with_scale(Vec3::new(0.8, flicker, 0.8)),
                );
            }
        }

        let trough = camp.trough.filter(|_| up.trough);
        stage.show(self.trough, trough.is_some());
        if let Some(place) = trough {
            let k = ((t - *self.trough_born.get_or_insert(t)) / RISE).min(1.0);
            stage.place(
                self.trough,
                turned(
                    ground(place.at) - Vec3::Y * (1.0 - k) * 0.6,
                    place.yaw - FRAC_PI_2,
                ),
            );
        } else {
            self.trough_born = None;
        }
    }

    /// The stores gathered into one mesh on the ground, and the commander's pavilion.
    fn furnish(
        &mut self,
        stage: &mut Stage,
        art: &FieldArt,
        camp: &Camp,
        ground: &impl Fn(Vec2) -> Vec3,
    ) {
        self.laid = Some(camp.clone());
        if let Some((stores, mesh)) = self.stores.take() {
            stage.drop(stores);
            stage.meshes.remove(&mesh);
        }
        if let Some(tent) = self.commander.take() {
            stage.drop(tent.root);
        }
        if !camp.stores.is_empty() {
            let mut all = Geo::default();
            for (place, kind) in &camp.stores {
                all = all.with(
                    store(*kind)
                        .turned(Quat::from_rotation_y(place.yaw))
                        .moved(ground(place.at)),
                );
            }
            let mesh = stage.meshes.add(all.mesh());
            let entity = stage.part(Some(self.root), &mesh, &art.plain, Transform::IDENTITY);
            self.stores = Some((entity, mesh));
        }
        self.commander = camp
            .commander
            .map(|_| TentView::new(stage, art, self.root, true));
    }

    /// The camp is struck: everything goes, and rises again from nothing the next time.
    pub(crate) fn hide(&mut self, stage: &mut Stage) {
        if !self.visible {
            return;
        }
        self.visible = false;
        stage.show(self.root, false);
        for tent in &mut self.tents {
            tent.born = None;
        }
        for (_, born) in &mut self.logs {
            *born = None;
        }
        self.trough_born = None;
    }

    pub(crate) fn clear(self, stage: &mut Stage) {
        stage.drop(self.root);
        if let Some((_, mesh)) = self.stores {
            stage.meshes.remove(&mesh);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_route_is_dashed_and_red_where_there_is_no_way() {
        let points = [[0.0, 0.0, 0.0], [6.0, 0.0, 0.0], [6.0, 3.0, 2.0]];
        let colours = |possible| {
            let mesh = FieldArt::route_mesh(&points, possible, |_| 1.0);
            let Some(bevy::mesh::VertexAttributeValues::Float32x4(colours)) =
                mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!("the route has colours");
            };
            colours.clone()
        };
        let open = colours(true);
        assert_eq!(open[0], [1.0, 1.0, 1.0, 1.0]);
        assert_eq!(open[2], [0.55, 0.55, 0.55, 1.0]);
        // The leg over water is blue.
        assert_eq!(open[10], [0.35, 0.7, 1.0, 1.0]);
        assert_eq!(colours(false)[0], [1.0, 0.3, 0.25, 1.0]);
    }

    #[test]
    fn stores_stand_on_the_ground() {
        for kind in [
            Store::Barrel,
            Store::Crate,
            Store::SpearRack,
            Store::Hay,
            Store::Wagon,
            Store::Bench,
            Store::Tower,
        ] {
            let (low, high) = store(kind).bounds();
            assert!(low.y.abs() < 0.12, "{kind:?} stands at {}", low.y);
            assert!(high.y > 0.25);
        }
    }
}
