//! Shared skinned character artwork and animation graphs.

use std::{
    collections::{BTreeMap, HashMap},
    f32::consts::TAU,
};

use bevy::{
    animation::{
        AnimatedBy, AnimationTargetId,
        graph::{AnimationGraph, AnimationGraphHandle, AnimationNodeIndex},
    },
    asset::{RenderAssetUsages, embedded_asset},
    gltf::{GltfMesh, GltfNode, GltfSkin},
    light::NotShadowCaster,
    mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin},
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    shader::ShaderRef,
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
};

use crate::{
    clothes,
    figure::{Draw, Look, Pose, tool},
    mesh_memory::compact,
    pbr_textures::AssetDirectory,
    wardrobe::{Body, Outfit, Piece, SLOTS},
};

pub(crate) const PERSON_PACK: &str = "people/people.glb";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fabric {
    Linen,
    Hose,
    Skin,
    Leather,
    Hair,
    Eyes,
    Sclera,
    Trim,
    Plate,
}

struct Part {
    mesh: Handle<Mesh>,
    fabric: Fabric,
}

pub(crate) struct Bone {
    pub(crate) name: String,
    target: AnimationTargetId,
    pub(crate) parent: Option<usize>,
    pub(crate) bind: Transform,
    pub(crate) world_bind: Transform,
}

struct Level {
    primitives: Vec<Part>,
    transform: Transform,
}

#[derive(Resource, Default)]
pub(crate) struct CharacterArt {
    pending: Option<Handle<Gltf>>,
    pub(crate) person: Option<Person>,
    pub(crate) animals: BTreeMap<&'static str, Person>,
    pub(crate) motion: Option<Handle<Image>>,
    sewing: Option<Sewing>,
}

/// The clothes of people while they are sewn on another thread, and then while they go to the graphics card.
struct Sewing {
    person: Person,
    dressed: Dressed,
    task: Option<Task<Sewn>>,
    ready: Vec<(usize, Piece, Mesh)>,
}

/// Every piece by its level of detail (3: far away), and the movements of distant figures.
struct Sewn {
    pieces: Vec<(usize, Piece, Mesh)>,
    atlas: Image,
}

/// The number of the pieces for far away among the levels of detail.
const FAR: usize = 3;
/// How many pieces go to the graphics card in a frame.
const PIECES_A_FRAME: usize = 8;

pub(crate) struct Person {
    pub(crate) skeleton: Vec<Bone>,
    joints: Vec<usize>,
    inverse: Handle<SkinnedMeshInverseBindposes>,
    levels: [Level; 3],
    /// What only people have: their clothes, and how they move far away.
    dressed: Option<Dressed>,
    graph: Handle<AnimationGraph>,
    clips: BTreeMap<String, AnimationNodeIndex>,
}

struct Dressed {
    /// What can be worn, for each level of detail; the last is for far away, where the movements are in the atlas.
    pieces: [HashMap<Piece, Handle<Mesh>>; FAR + 1],
    /// The places at rest of the skeleton and the skirt together.
    inverse: Handle<SkinnedMeshInverseBindposes>,
    pelvis: usize,
    head: usize,
    /// For each bone the joint of a posture that turns it, between these two rotations.
    joints: Vec<Option<(Joint, Quat, Quat)>>,
}

/// The joints that a posture turns (the sides: 0 is left).
#[derive(Clone, Copy)]
enum Joint {
    Pelvis,
    Torso,
    Head,
    Thigh(usize),
    Shin(usize),
    Arm(usize),
    Fore(usize),
}

impl Joint {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "pelvis" => Self::Pelvis,
            "torso" => Self::Torso,
            "head" => Self::Head,
            "thigh-l" => Self::Thigh(0),
            "thigh-r" => Self::Thigh(1),
            "shin-l" => Self::Shin(0),
            "shin-r" => Self::Shin(1),
            "arm-l" => Self::Arm(0),
            "arm-r" => Self::Arm(1),
            "fore-l" => Self::Fore(0),
            "fore-r" => Self::Fore(1),
            _ => return None,
        })
    }
}

/// How the joints of a body are turned, each from its parent (`figure.rs` poses them).
#[derive(Clone, Copy)]
pub(crate) struct Posture {
    pub pelvis: Quat,
    pub torso: Quat,
    pub head: Quat,
    pub thigh: [Quat; 2],
    pub shin: [Quat; 2],
    pub arm: [Quat; 2],
    pub fore: [Quat; 2],
    /// The same legs as angles, for the skirt and the height of the hips.
    pub legs: [clothes::Leg; 2],
    /// How far a runner is off the ground.
    pub hop: f32,
}

impl Posture {
    fn of(&self, joint: Joint) -> Quat {
        match joint {
            Joint::Pelvis => self.pelvis,
            Joint::Torso => self.torso,
            Joint::Head => self.head,
            Joint::Thigh(side) => self.thigh[side],
            Joint::Shin(side) => self.shin[side],
            Joint::Arm(side) => self.arm[side],
            Joint::Fore(side) => self.fore[side],
        }
    }

    /// How far the whole body is above its place when standing upright.
    fn rise(&self) -> f32 {
        self.hop - clothes::sink(&self.legs, clothes::THIGH, clothes::SHIN)
    }
}

pub(crate) struct Actor {
    pub(crate) root: Entity,
    pub(crate) bones: Vec<Entity>,
    skirt: Vec<Entity>,
    /// How broad and how tall they are, and the size of their head.
    build: Vec3,
    pub(crate) head: Entity,
    pub(crate) hand: Entity,
    pub(crate) shield_arm: Entity,
    pub(crate) parts: Vec<(Entity, Fabric)>,
    pub(crate) playing: Option<&'static str>,
    pub(crate) level: usize,
    feet: Vec<Foot>,
    pub(crate) distant: bool,
    pub(crate) motion_clip: Option<u8>,
}

struct Foot {
    /// The bones from the hips down to the shin.
    chain: Vec<Entity>,
    sole: Vec3,
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(crate) struct CharacterMotion {
    #[texture(100)]
    atlas: Handle<Image>,
    #[uniform(101)]
    motion: Vec4,
    /// The scene clock (first value: seconds), which stands still while the village is paused.
    #[storage(102, read_only)]
    clock: Handle<bevy::render::storage::ShaderBuffer>,
}

impl MaterialExtension for CharacterMotion {
    fn vertex_shader() -> ShaderRef {
        "embedded://flanders_bevy/character_motion.wesl".into()
    }

    fn enable_prepass() -> bool {
        false
    }
}

pub(crate) type MotionMaterial = ExtendedMaterial<StandardMaterial, CharacterMotion>;

pub(crate) fn motion_material(
    atlas: Handle<Image>,
    color: Color,
    clip: u8,
    iron: bool,
    clock: Handle<bevy::render::storage::ShaderBuffer>,
) -> MotionMaterial {
    let cadence = DISTANT[usize::from(clip)].1;
    MotionMaterial {
        base: StandardMaterial {
            base_color: color,
            opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
            metallic: if iron { 0.68 } else { 0.0 },
            perceptual_roughness: if iron { 0.48 } else { 0.89 },
            ..default()
        },
        extension: CharacterMotion {
            atlas,
            motion: Vec4::new(f32::from(clip), cadence, 0.0, 0.0),
            clock,
        },
    }
}

pub(crate) fn register(app: &mut App) {
    embedded_asset!(app, "character_motion.wesl");
    app.add_plugins(MaterialPlugin::<MotionMaterial>::default());
}

pub(crate) fn load(
    mut art: ResMut<CharacterArt>,
    directory: Res<AssetDirectory>,
    server: Res<AssetServer>,
) {
    if directory.0.join(PERSON_PACK).is_file() {
        art.pending = Some(server.load(PERSON_PACK));
    }
}

pub(crate) fn prepare(
    mut art: ResMut<CharacterArt>,
    server: Res<AssetServer>,
    gltf: Res<Assets<Gltf>>,
    nodes: Res<Assets<GltfNode>>,
    meshes: Res<Assets<GltfMesh>>,
    skins: Res<Assets<GltfSkin>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    render_meshes: Res<Assets<Mesh>>,
    mut inverses: ResMut<Assets<SkinnedMeshInverseBindposes>>,
) {
    let Some(handle) = art.pending.as_ref() else {
        return;
    };
    if !server.is_loaded_with_dependencies(handle) {
        if matches!(server.load_state(handle), bevy::asset::LoadState::Failed(_)) {
            warn!("Could not load {PERSON_PACK}");
            art.pending = None;
        }
        return;
    }
    let Some(asset) = gltf.get(handle) else {
        return;
    };
    let make = |name: &'static str| {
        let rig = asset.named_nodes.get(format!("{name}-rig").as_str())?;
        let mut skeleton = Vec::new();
        let mut indices = BTreeMap::new();
        let mut stack = vec![(rig.clone(), None, Vec::<String>::new())];
        while let Some((entity, parent, mut path)) = stack.pop() {
            let node = nodes.get(&entity)?;
            if node.mesh.is_some() {
                continue;
            }
            path.push(node.name.clone());
            let world_bind = parent.map_or(node.transform, |i: usize| {
                let ancestor: &Bone = &skeleton[i];
                ancestor.world_bind.mul_transform(node.transform)
            });
            let i = skeleton.len();
            indices.insert(entity.id(), i);
            skeleton.push(Bone {
                name: node.name.clone(),
                target: path.iter().map(String::as_str).collect(),
                parent,
                bind: node.transform,
                world_bind,
            });
            for child in node.children.iter().rev() {
                stack.push((child.clone(), Some(i), path.clone()));
            }
        }
        let mut levels = Vec::new();
        let mut source_skin = None;
        for i in 0..3 {
            let template = nodes.get(asset.named_nodes.get(format!("{name}-lod-{i}").as_str())?)?;
            source_skin = template.skin.as_ref().and_then(|handle| skins.get(handle));
            let primitives = meshes
                .get(template.mesh.as_ref()?)?
                .primitives
                .iter()
                .filter_map(|p| {
                    let source = p.material.as_ref()?;
                    let name: &str =
                        asset.named_materials.iter().find_map(|(name, material)| {
                            (material == source).then_some(name.as_ref())
                        })?;
                    let fabric = match name {
                        "linen" => Fabric::Linen,
                        "hose" => Fabric::Hose,
                        "skin" => Fabric::Skin,
                        "leather" => Fabric::Leather,
                        "hair" => Fabric::Hair,
                        "eyes" => Fabric::Eyes,
                        "sclera" => Fabric::Sclera,
                        "trim" => Fabric::Trim,
                        _ => return None,
                    };
                    Some(Part {
                        mesh: p.mesh.clone(),
                        fabric,
                    })
                })
                .collect::<Vec<_>>();
            if primitives.is_empty() {
                return None;
            }
            levels.push(Level {
                primitives,
                transform: template.transform,
            });
        }
        let skin = source_skin?;
        let joints = skin
            .joints
            .iter()
            .map(|bone| indices.get(&bone.id()).copied())
            .collect::<Option<Vec<_>>>()?;
        let levels: [Level; 3] = levels.try_into().ok()?;
        Some((skeleton, joints, skin.inverse_bind_matrices.clone(), levels))
    };
    let mut make_art = |species: &'static str| {
        let (skeleton, joints, inverse, levels) = make(species)?;
        let mut graph = AnimationGraph::new();
        let mut clips = BTreeMap::new();
        let prefix = format!("{species}-");
        for (name, clip) in &asset.named_animations {
            let bare = if species == "person" {
                if name.contains('-') {
                    continue;
                }
                name.as_ref()
            } else {
                let Some(bare) = name.strip_prefix(&prefix) else {
                    continue;
                };
                bare
            };
            clips.insert(
                bare.to_string(),
                graph.add_clip(clip.clone(), 1.0, graph.root),
            );
        }
        info!(
            "Loaded {species} with three skinned LODs and {} clips",
            clips.len()
        );
        Some(Person {
            skeleton,
            joints,
            inverse,
            levels,
            dressed: None,
            graph: graphs.add(graph),
            clips,
        })
    };
    let person = make_art("person");
    for species in [
        "horse", "ox", "sheep", "pig", "chicken", "deer", "boar", "wolf", "rabbit",
    ] {
        if let Some(animal) = make_art(species) {
            art.animals.insert(species, animal);
        }
    }
    art.sewing = person.and_then(|person| person.sew(&render_meshes, &mut inverses));
    if art.sewing.is_none() {
        warn!("{PERSON_PACK} is missing the model or part of its skeleton");
    }
    art.pending = None;
}

/// Hands out the clothes once they are sewn; until then people are the plain figures.
pub(crate) fn finish_sewing(mut art: ResMut<CharacterArt>, mut meshes: ResMut<Assets<Mesh>>, mut images: ResMut<Assets<Image>>) {
    if art.sewing.is_none() {
        return;
    }
    let art = &mut *art;
    let Some(sewing) = &mut art.sewing else { return };
    if let Some(task) = &mut sewing.task {
        let Some(sewn) = block_on(poll_once(task)) else { return };
        sewing.task = None;
        sewing.ready = sewn.pieces;
        art.motion = Some(images.add(sewn.atlas));
    }
    for _ in 0..PIECES_A_FRAME {
        let Some((level, piece, mesh)) = sewing.ready.pop() else { break };
        sewing.dressed.pieces[level].insert(piece, meshes.add(mesh));
    }
    if sewing.ready.is_empty()
        && let Some(Sewing { mut person, dressed, .. }) = art.sewing.take()
    {
        person.dressed = Some(dressed);
        // (nobody wears the model's own clothes)
        for level in &mut person.levels {
            level.primitives.clear();
        }
        art.person = Some(person);
    }
}

/// How people move when they are far away: a figure in that pose at a share of the movement (which
/// starts again after the last), and how many times a second it repeats.
type Movement = (fn(f32) -> Draw, f32);
const DISTANT: [Movement; 9] = [
    (|t| distant_figure(Pose::Idle, 0, 1.6 * (t * TAU).sin(), 0.0), 0.12),
    (|t| distant_figure(Pose::Walk, 0, t * TAU, 1.3), 0.92),
    (|t| distant_figure(Pose::Walk, 0, t * TAU, 4.4), 1.95),
    (|t| distant_figure(Pose::Walk, tool::SACK, t * TAU, 1.1), 0.80),
    (|t| distant_figure(Pose::Work, tool::HAMMER, t * TAU / 6.0, 0.0), 1.05),
    (|t| Draw { swing: Some(1.0 - t), ..distant_figure(Pose::Fight, tool::SWORD, 0.0, 0.0) }, 1.0),
    (|_| distant_figure(Pose::Fight, tool::BOW, 0.0, 0.0), 1.0),
    (|t| distant_figure(Pose::Work, tool::FORK, t * TAU / 6.0, 0.0), 1.05),
    (|_| distant_figure(Pose::Sit, 0, 0.0, 0.0), 1.0),
];
/// How many poses the atlas holds of each movement (as `character_motion.wesl`).
const POSES: usize = 16;

fn distant_figure(pose: Pose, tool: u8, phase: f32, speed: f32) -> Draw {
    let mut draw = Draw { pose, phase, speed, scale: 1.0, ..default() };
    draw.look.tool = tool;
    draw
}

/// The movement a distant figure is drawn in.
pub(crate) fn distant_clip(draw: &Draw) -> u8 {
    match draw.pose {
        Pose::Idle | Pose::Lie => 0,
        Pose::Joust => 8,
        Pose::Sit => 8,
        Pose::Walk if tool::carried(draw.look.tool) => 3,
        Pose::Walk if draw.speed > 3.0 => 2,
        Pose::Walk => 1,
        Pose::Work if matches!(draw.look.tool, tool::HOE | tool::FORK) => 7,
        Pose::Work => 4,
        Pose::Fight if matches!(draw.look.tool, tool::BOW | tool::CROSSBOW) => 6,
        Pose::Fight | Pose::Cheer => 5,
    }
}

/// A number from 0 to 1 in 16 bits.
fn half(v: f32) -> u16 {
    let bits = v.clamp(0.0, 1.0).to_bits() + 0x1000;
    let exponent = ((bits >> 23) as i32 - 112).max(0);
    if exponent == 0 { 0 } else { (exponent as u16) << 10 | ((bits >> 13) & 0x3ff) as u16 }
}

/// All that people can wear, and how it moves far away: the atlas has a column for each corner and a row for each pose of
/// each movement (with these places of the bones).
fn sew_all(bodies: &[Body], bones: &clothes::Bones, poses: &[Vec<Mat4>]) -> Sewn {
    let all = Piece::all();
    let mut plain: Vec<Piece> = Vec::new();
    for piece in all.iter().filter_map(|piece| piece.from_afar()) {
        if !plain.contains(&piece) {
            plain.push(piece);
        }
    }
    let mut pieces = Vec::new();
    for (level, body) in bodies.iter().enumerate().take(2) {
        for &piece in &all {
            let mut mesh = body.sew(level, piece, bones).mesh();
            crate::mesh_memory::add_tangents(&mut mesh);
            pieces.push((level, piece, compact(mesh)));
        }
    }
    let far: Vec<_> = plain.into_iter().map(|piece| (piece, bodies[2].sew(2, piece, bones))).collect();
    let width: usize = far.iter().map(|(_, cloth)| cloth.corners()).sum();
    let mut texels = vec![[0_u16; 4]; width * poses.len()];
    let mut column = 0;
    for (piece, cloth) in far {
        for (row, places) in poses.iter().enumerate() {
            for (i, at) in cloth.bent(places).into_iter().enumerate() {
                // (the shader's range: 2 by 2.3 by 2 metres)
                let at = (at + Vec3::new(1.0, 0.2, 1.0)) / Vec3::new(2.0, 2.3, 2.0);
                texels[row * width + column + i] = [at.x, at.y, at.z, 1.0].map(half);
            }
        }
        let mesh = cloth.mesh();
        pieces.push((FAR, piece, distant_mesh(&mesh, column, width)));
        pieces.push((2, piece, compact(mesh)));
        column += cloth.corners();
    }
    info!("Sewed {} pieces of clothing; far away they have {width} corners", pieces.len());
    let atlas = Image::new(
        Extent3d { width: width as u32, height: poses.len() as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        texels.as_flattened().iter().flat_map(|v| v.to_le_bytes()).collect(),
        TextureFormat::Rgba16Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    Sewn { pieces, atlas }
}

/// A mesh whose corners are in the atlas from this column on.
fn distant_mesh(source: &Mesh, column: usize, width: usize) -> Mesh {
    let mut mesh = source.clone();
    let columns: Vec<[f32; 2]> = (0..source.count_vertices())
        .map(|i| [((column + i) as f32 + 0.5) / width as f32, 0.5])
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, columns);
    // Bevy selects the skinned PBR pipeline from the vertex layout. Atlas-driven bodies
    // have no skin uniform, so their render meshes must have a matching rigid layout.
    mesh.remove_attribute(Mesh::ATTRIBUTE_JOINT_INDEX);
    mesh.remove_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT);
    mesh
}

impl Person {
    fn joint(&self, name: &str) -> Option<u16> {
        let i = self.joints.iter().position(|&bone| self.skeleton[bone].name == name)?;
        u16::try_from(i).ok()
    }

    /// Starts to sew the clothes, and to work out the movements of distant figures.
    fn sew(self, meshes: &Assets<Mesh>, inverses: &mut Assets<SkinnedMeshInverseBindposes>) -> Option<Sewing> {
        let pair = |a: &str, b: &str| Some([self.joint(a)?, self.joint(b)?]);
        let bones = clothes::Bones {
            pelvis: self.joint("pelvis")?,
            torso: self.joint("torso")?,
            head: self.joint("head")?,
            thigh: pair("thigh-l", "thigh-r")?,
            shin: pair("shin-l", "shin-r")?,
            fore: pair("fore-l", "fore-r")?,
            arm: pair("arm-l", "arm-r")?,
            skirt: u16::try_from(self.joints.len()).ok()?,
        };
        let bodies = self
            .levels
            .iter()
            .map(|level| {
                Body::of(|fabric| level.primitives.iter().find(|part| part.fabric == fabric).and_then(|part| meshes.get(&part.mesh)))
            })
            .collect::<Option<Vec<_>>>()?;
        let rest: Vec<Mat4> = self
            .joints
            .iter()
            .map(|&bone| self.skeleton[bone].world_bind.to_matrix().inverse())
            .chain(clothes::SKIRT.map(|hinge| Mat4::from_translation(-hinge)))
            .collect();
        let joints: Vec<_> = self
            .skeleton
            .iter()
            .map(|bone| {
                let above = bone.parent.map_or(Quat::IDENTITY, |i| self.skeleton[i].world_bind.rotation);
                Some((Joint::named(&bone.name)?, above.inverse(), bone.world_bind.rotation))
            })
            .collect();
        let bone = |name: &str| self.skeleton.iter().position(|bone| bone.name == name);
        let (pelvis, head) = (bone("pelvis")?, bone("head")?);
        let poses: Vec<Vec<Mat4>> = (0..DISTANT.len() * POSES)
            .map(|row| {
                let draw = DISTANT[row / POSES].0((row % POSES) as f32 / POSES as f32);
                let places = self.places(&joints, &crate::figure::posture(&draw), pelvis);
                places.iter().zip(&rest).map(|(place, rest)| *place * *rest).collect()
            })
            .collect();
        let task = AsyncComputeTaskPool::get().spawn(async move { sew_all(&bodies, &bones, &poses) });
        let dressed = Dressed { pieces: default(), inverse: inverses.add(rest), pelvis, head, joints };
        Some(Sewing { person: self, dressed, task: Some(task), ready: Vec::new() })
    }

    /// Where the bones of the body's meshes are in a posture, and then those of the skirt.
    fn places(
        &self,
        joints: &[Option<(Joint, Quat, Quat)>],
        posture: &Posture,
        pelvis: usize,
    ) -> Vec<Mat4> {
        let base = Mat4::from_translation(Vec3::Y * posture.rise());
        let mut world: Vec<Mat4> = Vec::with_capacity(self.skeleton.len());
        for (bone, joint) in self.skeleton.iter().zip(joints) {
            let above = bone.parent.map_or(base, |i| world[i]);
            world.push(above * turned(bone, joint, posture).to_matrix());
        }
        let mut skirt: Vec<Mat4> = Vec::with_capacity(4);
        for (i, local) in self.skirt_pose(posture, pelvis).into_iter().enumerate() {
            let above = clothes::HANGS_FROM[i].map_or(world[pelvis], |up| skirt[up]);
            skirt.push(above * local.to_matrix());
        }
        self.joints.iter().map(|&bone| world[bone]).chain(skirt).collect()
    }

    fn skirt_pose(&self, posture: &Posture, pelvis: usize) -> [Transform; 4] {
        let angles = clothes::drape(&posture.legs);
        let hips = self.skeleton[pelvis].world_bind;
        std::array::from_fn(|i| {
            let hinge = clothes::SKIRT[i];
            let turn = Quat::from_rotation_x(-angles[i]);
            match clothes::HANGS_FROM[i] {
                Some(up) => Transform::from_translation(hinge - clothes::SKIRT[up]).with_rotation(turn),
                None => Transform {
                    translation: hips.rotation.inverse() * (hinge - hips.translation),
                    rotation: hips.rotation.inverse() * turn,
                    scale: Vec3::ONE,
                },
            }
        })
    }

    /// Gives somebody the clothes, the face and the build that belong to this look.
    pub(crate) fn dress(&self, commands: &mut Commands, actor: &mut Actor, look: &Look) {
        let Some(dressed) = &self.dressed else { return };
        let size = look.features().size;
        actor.build = Vec3::new(size.x, if look.mounted { 1.0 } else { size.y }, if look.young { 1.22 } else { 1.0 });
        if actor.distant {
            commands.entity(actor.root).insert(Transform::from_scale(actor.build.xyx()));
        }
        let level = if actor.distant { FAR } else { actor.level };
        let outfit: Outfit = look.outfit();
        for (&(entity, _), piece) in actor.parts.iter().zip(outfit) {
            let piece = if level < 2 { piece } else { piece.and_then(Piece::from_afar) };
            match piece.and_then(|piece| dressed.pieces[level].get(&piece)) {
                Some(mesh) => commands.entity(entity).insert((Mesh3d(mesh.clone()), Visibility::Inherited)),
                None => commands.entity(entity).insert(Visibility::Hidden),
            };
        }
    }

    /// Puts somebody who was just made in a posture.
    pub(crate) fn stand(&self, commands: &mut Commands, actor: &Actor, posture: &Posture) {
        self.pose(actor, posture, |entity, place| {
            commands.entity(entity).insert(place);
        });
    }

    /// Puts the bones of a figure in a posture.
    pub(crate) fn pose(
        &self,
        actor: &Actor,
        posture: &Posture,
        mut set: impl FnMut(Entity, Transform),
    ) {
        let Some(dressed) = &self.dressed else {
            return;
        };
        let build = actor.build;
        set(actor.root, Transform::from_xyz(0.0, posture.rise() * build.y, 0.0).with_scale(build.xyx()));
        for (i, ((bone, joint), &entity)) in self.skeleton.iter().zip(&dressed.joints).zip(&actor.bones).enumerate() {
            let place = turned(bone, joint, posture);
            set(entity, if i == dressed.head { place.with_scale(Vec3::splat(build.z)) } else { place });
        }
        let skirt = self.skirt_pose(posture, dressed.pelvis);
        for (&entity, local) in actor.skirt.iter().zip(skirt) {
            set(entity, local);
        }
    }

    /// Takes the head away, and with it the hair and the hat.
    pub(crate) fn behead(&self, actor: &Actor, posture: &Posture, mut set: impl FnMut(Entity, Transform)) {
        let Some(dressed) = &self.dressed else { return };
        let head = dressed.head;
        if let (Some(bone), Some(joint), Some(&entity)) = (self.skeleton.get(head), dressed.joints.get(head), actor.bones.get(head)) {
            set(entity, turned(bone, joint, posture).with_scale(Vec3::splat(0.001)));
        }
    }

    /// Somebody far away, who still has to be dressed.
    pub(crate) fn spawn_distant(&self, commands: &mut Commands, parent: Entity) -> Actor {
        let root = commands.spawn((Transform::default(), Visibility::Inherited)).id();
        commands.entity(parent).add_child(root);
        let parts = SLOTS
            .map(|fabric| {
                let entity = commands.spawn((self.levels[2].transform, Visibility::Hidden, NotShadowCaster)).id();
                commands.entity(root).add_child(entity);
                (entity, fabric)
            })
            .into();
        Actor {
            root,
            bones: Vec::new(),
            skirt: Vec::new(),
            build: Vec3::ONE,
            head: root,
            hand: root,
            shield_arm: root,
            parts,
            playing: None,
            level: 2,
            feet: Vec::new(),
            distant: true,
            motion_clip: None,
        }
    }

    /// An animal, which plays the movements of its model, or a person who still has to be dressed (`dress`) and to be
    /// put in a posture (`stand`).
    pub(crate) fn spawn(&self, commands: &mut Commands, parent: Entity, level: usize) -> Actor {
        let mut root = commands.spawn((Transform::default(), Visibility::Inherited));
        if self.dressed.is_none() {
            root.insert((AnimationPlayer::default(), AnimationGraphHandle(self.graph.clone())));
        }
        let root = root.id();
        commands.entity(parent).add_child(root);
        let mut bones = Vec::with_capacity(self.skeleton.len());
        let mut sockets = [root; 3];
        for bone in &self.skeleton {
            let mut joint = commands.spawn((bone.bind, Visibility::Inherited));
            if self.dressed.is_none() {
                joint.insert((bone.target, AnimatedBy(root)));
            }
            let joint = joint.id();
            commands
                .entity(bone.parent.map_or(root, |index| bones[index]))
                .add_child(joint);
            bones.push(joint);
            if let Some(index) = ["head", "fore-r", "fore-l"]
                .iter()
                .position(|name| *name == bone.name)
            {
                let socket = commands
                    .spawn((
                        Transform::from_rotation(bone.world_bind.rotation.inverse()),
                        Visibility::Inherited,
                    ))
                    .id();
                commands.entity(joint).add_child(socket);
                sockets[index] = socket;
            }
        }
        let joints: Vec<_> = self.joints.iter().map(|&i| bones[i]).collect();
        let mut skirt: Vec<Entity> = Vec::new();
        if let Some(dressed) = &self.dressed {
            for up in clothes::HANGS_FROM {
                let joint = commands.spawn((Transform::default(), Visibility::Inherited)).id();
                commands
                    .entity(up.map_or(bones[dressed.pelvis], |up| skirt[up]))
                    .add_child(joint);
                skirt.push(joint);
            }
        }
        let joints: Vec<_> = joints.into_iter().chain(skirt.iter().copied()).collect();
        let feet = ["shin-l", "shin-r"]
            .into_iter()
            .filter_map(|name| {
                let i = self.skeleton.iter().position(|bone| bone.name == name)?;
                // The sole sits as far below the knee joint as the joint is above the ground.
                let drop = self.skeleton[i].world_bind.translation.y;
                let sole =
                    self.skeleton[i].world_bind.rotation.inverse() * Vec3::new(0.0, -drop, 0.02);
                let mut chain = Vec::new();
                let mut next = Some(i);
                while let Some(index) = next {
                    chain.push(bones[index]);
                    next = self.skeleton[index].parent;
                }
                chain.push(root);
                chain.reverse();
                Some(Foot { chain, sole })
            })
            .collect();
        let inverse = self.dressed.as_ref().map_or(&self.inverse, |dressed| &dressed.inverse);
        let skin = SkinnedMesh { inverse_bindposes: inverse.clone(), joints };
        let place = self.levels[level].transform;
        let mut parts = Vec::with_capacity(SLOTS.len());
        if self.dressed.is_some() {
            for fabric in SLOTS {
                parts.push((commands.spawn((place, Visibility::Hidden, skin.clone())).id(), fabric));
            }
        }
        for part in &self.levels[level].primitives {
            parts.push((commands.spawn((Mesh3d(part.mesh.clone()), place, skin.clone())).id(), part.fabric));
        }
        for &(entity, _) in &parts {
            commands.entity(root).add_child(entity);
        }
        Actor {
            root,
            bones,
            skirt,
            build: Vec3::ONE,
            head: sockets[0],
            hand: sockets[1],
            shield_arm: sockets[2],
            parts,
            playing: None,
            level,
            feet,
            distant: false,
            motion_clip: None,
        }
    }

    pub(crate) fn animate_animal(
        &self,
        actor: &mut Actor,
        player: &mut AnimationPlayer,
        speed: f32,
        phase: f32,
        idle: f32,
        stopped: bool,
    ) {
        let clip = if stopped || speed < 0.15 {
            "idle"
        } else if speed > 1.75 {
            "run"
        } else {
            "walk"
        };
        if actor.playing != Some(clip) {
            player.stop_all();
            actor.playing = Some(clip);
        }
        let time = if stopped {
            0.0
        } else if clip == "idle" {
            idle.rem_euclid(1.0)
        } else {
            phase.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU
        };
        if let Some(&node) = self.clips.get(clip) {
            player
                .play(node)
                .repeat()
                .set_speed(0.0)
                .set_seek_time(time);
        }
    }
}

fn turned(bone: &Bone, joint: &Option<(Joint, Quat, Quat)>, posture: &Posture) -> Transform {
    joint.map_or(bone.bind, |(joint, before, after)| Transform {
        rotation: before * posture.of(joint) * after,
        ..bone.bind
    })
}

/// Turns a leg so that the foot is `lift` higher: the turned thigh and shin (in the world).
fn reach(hip: Vec3, knee: Vec3, ankle: Vec3, lift: f32, forward: Vec3) -> Option<(Quat, Quat)> {
    let old_upper = knee - hip;
    let old_lower = ankle - knee;
    let (a, b) = (old_upper.length(), old_lower.length());
    let goal = ankle + Vec3::Y * lift - hip;
    if a.min(b) < 0.002 || goal.length_squared() < 0.00001 {
        return None;
    }
    let direction = goal.normalize_or_zero();
    let distance = goal.length().clamp((a - b).abs() + 0.001, a + b - 0.001);
    let cut = (a * a + distance * distance - b * b) / (2.0 * distance);
    // the knee stays on the side where it is, or goes forwards
    let planar = old_upper - direction * direction.dot(old_upper);
    let ahead = forward - direction * direction.dot(forward);
    let bend = if planar.length_squared() > 0.0004 { planar } else { ahead };
    let desired_upper =
        direction * cut + bend.normalize_or_zero() * (a * a - cut * cut).max(0.0).sqrt();
    let desired_lower = direction * distance - desired_upper;
    Some((
        Quat::from_rotation_arc(old_upper.normalize(), desired_upper.normalize()),
        Quat::from_rotation_arc(old_lower.normalize(), desired_lower.normalize()),
    ))
}

impl Actor {
    /// On uneven ground each foot is as much higher or lower as the ground is there.
    pub(crate) fn fit_feet(
        &self,
        figure: Transform,
        transforms: &mut Query<&mut Transform, Without<crate::figure::Figure>>,
        ground: &crate::terrain::Ground,
    ) {
        let place = figure.translation;
        // (not on a wall, a bridge, a floor or a boat)
        if ground.height(place.xz()).is_none_or(|y| (y - place.y).abs() > 0.12) {
            return;
        }
        let mut legs = Vec::with_capacity(2);
        for foot in &self.feet {
            let [ancestors @ .., thigh, shin] = foot.chain.as_slice() else {
                return;
            };
            let Some(parent) = ancestors.iter().try_fold(figure, |pose, entity| {
                Some(pose.mul_transform(*transforms.get(*entity).ok()?))
            }) else {
                return;
            };
            let (Ok(thigh_local), Ok(shin_local)) = (transforms.get(*thigh), transforms.get(*shin))
            else {
                return;
            };
            let upper = parent.mul_transform(*thigh_local);
            let lower = upper.mul_transform(*shin_local);
            let ankle = lower.transform_point(foot.sole);
            let Some(y) = ground.height(ankle.xz()) else {
                return;
            };
            let rise = (y - place.y).clamp(-0.2, 0.2);
            legs.push((*thigh, *shin, parent, upper, lower, ankle, rise));
        }
        // the hips go down with the lower foot
        let down = legs.iter().map(|leg| leg.6).fold(0.0, f32::min);
        if legs.iter().all(|leg| leg.6.abs() < 0.008) {
            return;
        }
        if let Ok(mut root) = transforms.get_mut(self.root) {
            root.translation.y += down / figure.scale.y;
        }
        let forward = figure.rotation * Vec3::Z;
        for (thigh, shin, parent, upper, lower, ankle, rise) in legs {
            let Some((a, b)) =
                reach(upper.translation, lower.translation, ankle, rise - down, forward)
            else {
                continue;
            };
            let upper_rotation = a * upper.rotation;
            let lower_rotation = b * lower.rotation;
            if let Ok(mut transform) = transforms.get_mut(thigh) {
                transform.rotation = parent.rotation.inverse() * upper_rotation;
            }
            if let Ok(mut transform) = transforms.get_mut(shin) {
                transform.rotation = upper_rotation.inverse() * lower_rotation;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn distant_meshes_find_their_corners_in_the_atlas_and_need_no_bones() {
        let mut original: Mesh = Rectangle::new(1.0, 1.0).into();
        original.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(vec![[0; 4]; 4]),
        );
        original.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, vec![[1.0, 0.0, 0.0, 0.0]; 4]);

        let distant = distant_mesh(&original, 8, 16);
        assert!(matches!(
            distant.attribute(Mesh::ATTRIBUTE_UV_1),
            Some(VertexAttributeValues::Float32x2(uv)) if uv[0] == [8.5 / 16.0, 0.5] && uv[3] == [11.5 / 16.0, 0.5]
        ));
        assert!(!distant.contains_attribute(Mesh::ATTRIBUTE_JOINT_INDEX));
        assert!(!distant.contains_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT));
        assert!(original.contains_attribute(Mesh::ATTRIBUTE_JOINT_INDEX));
    }

    #[test]
    fn halves_are_what_the_graphics_card_reads() {
        for (v, bits) in [(0.0, 0), (0.5, 0x3800), (1.0, 0x3c00), (0.25, 0x3400), (0.75, 0x3a00)] {
            assert_eq!(half(v), bits, "{v}");
        }
    }

    #[test]
    fn every_distant_movement_is_chosen_for_its_own_pose() {
        for (i, (figure, _)) in DISTANT.iter().enumerate() {
            assert_eq!(usize::from(distant_clip(&figure(0.3))), i);
        }
    }

    /// The bones of the model, as it stands at rest (`people.glb`).
    fn person() -> Person {
        let down = Quat::from_rotation_x(std::f32::consts::PI);
        let mut skeleton: Vec<Bone> = Vec::new();
        for (name, parent, at, rotation) in [
            ("person-rig", None, Vec3::ZERO, Quat::IDENTITY),
            ("pelvis", Some(0), Vec3::new(0.0, 0.917, -0.041), Quat::IDENTITY),
            ("thigh-l", Some(1), Vec3::new(0.109, 0.938, -0.034), down),
            ("shin-l", Some(2), Vec3::new(0.109, 0.528, -0.034), down),
            ("thigh-r", Some(1), Vec3::new(-0.109, 0.938, -0.034), down),
            ("shin-r", Some(4), Vec3::new(-0.109, 0.528, -0.034), down),
            ("torso", Some(0), Vec3::new(0.0, 1.034, -0.007), Quat::IDENTITY),
            ("head", Some(6), Vec3::new(0.0, 1.463, -0.04), Quat::IDENTITY),
            ("arm-l", Some(6), Vec3::new(0.203, 1.401, -0.062), down),
            ("fore-l", Some(8), Vec3::new(0.253, 1.166, -0.07), down),
            ("arm-r", Some(6), Vec3::new(-0.203, 1.401, -0.062), down),
            ("fore-r", Some(10), Vec3::new(-0.253, 1.166, -0.07), down),
        ] {
            let world_bind = Transform::from_translation(at).with_rotation(rotation);
            let above = parent.map_or(Transform::IDENTITY, |i: usize| skeleton[i].world_bind);
            skeleton.push(Bone {
                name: name.into(),
                target: std::iter::once(name).collect(),
                parent,
                bind: Transform::from_matrix(above.to_matrix().inverse() * world_bind.to_matrix()),
                world_bind,
            });
        }
        let level = || Level { primitives: Vec::new(), transform: Transform::IDENTITY };
        Person {
            joints: (1..skeleton.len()).collect(),
            skeleton,
            inverse: Handle::default(),
            levels: [level(), level(), level()],
            dressed: None,
            graph: Handle::default(),
            clips: BTreeMap::new(),
        }
    }

    /// Moves a point of the body at rest with one of its bones, and with the skirt.
    struct Moved(Vec<Mat4>, Person);

    impl Moved {
        fn new(draw: &Draw) -> Self {
            let person = person();
            let joints: Vec<_> = person
                .skeleton
                .iter()
                .map(|bone| {
                    let above =
                        bone.parent.map_or(Quat::IDENTITY, |i| person.skeleton[i].world_bind.rotation);
                    Some((Joint::named(&bone.name)?, above.inverse(), bone.world_bind.rotation))
                })
                .collect();
            let places = person.places(&joints, &crate::figure::posture(draw), 1);
            Self(places, person)
        }

        fn with(&self, bone: &str, at: [f32; 3]) -> Vec3 {
            let i = self.1.joint(bone).expect("a bone of the skeleton");
            let rest = self.1.skeleton[self.1.joints[usize::from(i)]].world_bind;
            (self.0[usize::from(i)] * rest.to_matrix().inverse()).transform_point3(at.into())
        }

        fn soles(&self) -> [f32; 2] {
            [("shin-l", 0.12), ("shin-r", -0.12)].map(|(shin, x)| {
                self.with(shin, [x, 0.0, -0.11]).y.min(self.with(shin, [x, 0.0, 0.11]).y)
            })
        }
    }

    #[test]
    fn a_foot_is_always_on_the_ground_and_none_goes_through_it() {
        for (i, (figure, _)) in DISTANT.iter().enumerate() {
            for step in 0..32 {
                let draw = figure(step as f32 / 32.0);
                let feet = Moved::new(&draw).soles();
                let lowest = feet[0].min(feet[1]);
                let most = if draw.speed > 2.4 { 0.09 } else { 0.03 };
                assert!(
                    (-0.03..most).contains(&lowest),
                    "movement {i} at {step}: the feet are at {feet:?}"
                );
            }
        }
    }

    #[test]
    fn a_standing_foot_keeps_its_place_while_the_body_walks_on() {
        let speed = 1.3;
        let stride = 0.55 + 0.13 * speed;
        let foot = |phase: f32| {
            let moved = Moved::new(&distant_figure(Pose::Walk, 0, phase, speed));
            moved.with("shin-l", [0.12, 0.0, -0.03]).z + phase / std::f32::consts::PI * stride
        };
        let places: Vec<f32> = (0..=10).map(|i| foot((0.55 + 0.09 * i as f32) * std::f32::consts::PI)).collect();
        let (least, most) = places.iter().fold((9.0_f32, -9.0_f32), |(a, b), &z| (a.min(z), b.max(z)));
        assert!(most - least < 0.09, "the foot slides {} m: {places:?}", most - least);
    }

    #[test]
    fn hands_work_and_strike_in_front_and_knees_bend_forwards() {
        for (i, (figure, _)) in DISTANT.iter().enumerate() {
            for step in 0..16 {
                let draw = figure(step as f32 / 16.0);
                let moved = Moved::new(&draw);
                if matches!(draw.pose, Pose::Work | Pose::Fight | Pose::Sit) {
                    let hand = moved.with("fore-r", [-0.3, 0.85, -0.05]);
                    assert!(hand.z > 0.03, "movement {i} at {step}: the hand is at {hand}");
                }
                for (shin, x) in [("shin-l", 0.109), ("shin-r", -0.109)] {
                    let thigh = shin.replace("shin", "thigh");
                    let hip = moved.with(&thigh, [x, 0.938, -0.034]);
                    let knee = moved.with(shin, [x, 0.528, -0.034]);
                    let ankle = moved.with(shin, [x, 0.06, -0.034]);
                    let straight = hip.lerp(ankle, (hip.y - knee.y) / (hip.y - ankle.y));
                    assert!(knee.z > straight.z - 0.005, "movement {i} at {step}: a knee bends backwards");
                }
            }
        }
    }

    #[test]
    fn the_legs_stay_inside_the_skirt() {
        for clip in [0, 1, 3, 4] {
            for step in 0..16 {
                let draw = DISTANT[clip].0(step as f32 / 16.0);
                let moved = Moved::new(&draw);
                let first = moved.1.joints.len();
                for y in [0.60, 0.56, 0.40, 0.25] {
                    // the cloth in front and behind at this height at rest, and the leg there
                    let depth = 0.212 + (0.56 - y) * 0.19;
                    let low = if y < 0.5 { 1 } else { 0 };
                    let cloth = |half: usize, side: f32| {
                        let hinge = clothes::SKIRT[half + low];
                        (moved.0[first + half + low] * Mat4::from_translation(-hinge))
                            .transform_point3(Vec3::new(0.0, y, -0.034 + side * depth))
                            .z
                    };
                    for (shin, x) in [("shin-l", 0.12), ("shin-r", -0.12)] {
                        let bone = if y > 0.528 { shin.replace("shin", "thigh") } else { shin.into() };
                        let front = moved.with(&bone, [x, y, 0.025]).z;
                        let back = moved.with(&bone, [x, y, -0.125]).z;
                        assert!(
                            front < cloth(0, 1.0) + 0.02 && back > cloth(2, -1.0) - 0.02,
                            "movement {clip} at {step}: the leg at {y} m is from {back} to {front}, the skirt from {} to {}",
                            cloth(2, -1.0),
                            cloth(0, 1.0),
                        );
                    }
                }
            }
        }
    }
}
