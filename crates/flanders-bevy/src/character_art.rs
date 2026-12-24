//! Shared skinned character artwork and animation graphs.

use std::collections::BTreeMap;

use bevy::{
    animation::{
        AnimatedBy, AnimationTargetId,
        graph::{AnimationGraph, AnimationGraphHandle, AnimationNodeIndex},
    },
    asset::embedded_asset,
    gltf::{GltfMesh, GltfNode, GltfSkin},
    image::ImageLoaderSettings,
    light::NotShadowCaster,
    mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};

use crate::{
    figure::{Draw, Pose, tool},
    pbr_textures::AssetDirectory,
};

pub(crate) const PERSON_PACK: &str = "people/people.glb";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fabric {
    Linen,
    Hose,
    Skin,
    Leather,
    Hair,
    Eyes,
    Sclera,
    Trim,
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
}

pub(crate) struct Person {
    pub(crate) skeleton: Vec<Bone>,
    joints: Vec<usize>,
    inverse: Handle<SkinnedMeshInverseBindposes>,
    levels: [Level; 3],
    motion_level: Option<Level>,
    graph: Handle<AnimationGraph>,
    clips: BTreeMap<String, AnimationNodeIndex>,
}

pub(crate) struct Actor {
    pub(crate) root: Entity,
    pub(crate) bones: Vec<Entity>,
    pub(crate) tabard: Option<Entity>,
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
    let cadence = match clip {
        1 => 1.35,
        2 => 2.05,
        0 => 0.68,
        _ => 1.0,
    };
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
    if directory.0.join("people/motion.png").is_file() {
        art.motion = Some(
            server
                .load_builder()
                .with_settings(|settings: &mut ImageLoaderSettings| settings.is_srgb = false)
                .load("people/motion.png"),
        );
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
    mut render_meshes: ResMut<Assets<Mesh>>,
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
        let motion_level = if species == "person" {
            let distant: &Level = &levels[2];
            distant
                .primitives
                .iter()
                .map(|part| {
                    let mesh = motion_mesh(render_meshes.get(&part.mesh)?)?;
                    Some(Part {
                        mesh: render_meshes.add(mesh),
                        fabric: part.fabric,
                    })
                })
                .collect::<Option<Vec<_>>>()
                .map(|primitives| Level {
                    primitives,
                    transform: distant.transform,
                })
        } else {
            None
        };
        Some(Person {
            skeleton,
            joints,
            inverse,
            levels,
            motion_level,
            graph: graphs.add(graph),
            clips,
        })
    };
    art.person = make_art("person");
    if art.person.is_none() {
        warn!("{PERSON_PACK} is missing the model or part of its skeleton");
    }
    for species in [
        "horse", "ox", "sheep", "pig", "chicken", "deer", "boar", "wolf", "rabbit",
    ] {
        if let Some(animal) = make_art(species) {
            art.animals.insert(species, animal);
        }
    }
    art.pending = None;
}

fn motion_mesh(source: &Mesh) -> Option<Mesh> {
    if !source.contains_attribute(Mesh::ATTRIBUTE_UV_1) {
        return None;
    }
    let mut mesh = source.clone();
    // Bevy selects the skinned PBR pipeline from the vertex layout. Atlas-driven bodies
    // have no skin uniform, so their render meshes must have a matching rigid layout.
    mesh.remove_attribute(Mesh::ATTRIBUTE_JOINT_INDEX);
    mesh.remove_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT);
    Some(mesh)
}

impl Person {
    pub(crate) fn has_motion_mesh(&self) -> bool {
        self.motion_level.is_some()
    }

    pub(crate) fn spawn_distant(&self, commands: &mut Commands, parent: Entity) -> Actor {
        let level = self.motion_level.as_ref().expect("motion mesh selected");
        let root = commands
            .spawn((Transform::default(), Visibility::Inherited))
            .id();
        commands.entity(parent).add_child(root);
        let parts = level
            .primitives
            .iter()
            .map(|part| {
                let entity = commands
                    .spawn((Mesh3d(part.mesh.clone()), level.transform, NotShadowCaster))
                    .id();
                commands.entity(root).add_child(entity);
                (entity, part.fabric)
            })
            .collect();
        Actor {
            root,
            bones: Vec::new(),
            tabard: None,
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

    pub(crate) fn spawn(&self, commands: &mut Commands, parent: Entity, level: usize) -> Actor {
        let root = commands
            .spawn((
                Transform::default(),
                Visibility::Inherited,
                AnimationPlayer::default(),
                AnimationGraphHandle(self.graph.clone()),
            ))
            .id();
        commands.entity(parent).add_child(root);
        let mut bones = Vec::with_capacity(self.skeleton.len());
        let mut sockets = [root; 3];
        for bone in &self.skeleton {
            let joint = commands
                .spawn((
                    bone.bind,
                    Visibility::Inherited,
                    bone.target,
                    AnimatedBy(root),
                ))
                .id();
            commands
                .entity(bone.parent.map_or(root, |index| bones[index]))
                .add_child(joint);
            bones.push(joint);
            if let Some(index) = ["head", "fore-l", "fore-r"]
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
                chain.reverse();
                Some(Foot { chain, sole })
            })
            .collect();
        let parts = self.levels[level]
            .primitives
            .iter()
            .map(|part| {
                let entity = commands
                    .spawn((
                        Mesh3d(part.mesh.clone()),
                        self.levels[level].transform,
                        SkinnedMesh {
                            inverse_bindposes: self.inverse.clone(),
                            joints: joints.clone(),
                        },
                    ))
                    .id();
                commands.entity(root).add_child(entity);
                (entity, part.fabric)
            })
            .collect();
        Actor {
            root,
            bones,
            tabard: None,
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

    pub(crate) fn tabard_anchor(&self, actor: &Actor) -> Option<(Entity, Transform)> {
        let i = self.skeleton.iter().position(|bone| bone.name == "torso")?;
        let bone = &self.skeleton[i];
        let rest = Transform::from_xyz(0.0, 0.81, 0.147);
        let local =
            Transform::from_matrix(bone.world_bind.to_matrix().inverse() * rest.to_matrix());
        Some((*actor.bones.get(i)?, local))
    }

    pub(crate) fn play_death(&self, player: &mut AnimationPlayer) {
        if let Some(&clip) = self.clips.get("die") {
            player.play(clip).set_speed(1.3);
        }
    }

    pub(crate) fn animate(&self, actor: &mut Actor, player: &mut AnimationPlayer, draw: &Draw) {
        let clip = match draw.pose {
            Pose::Idle => "idle",
            Pose::Sit => "sit",
            Pose::Walk if tool::carried(draw.look.tool) => "carry",
            Pose::Walk => "walk",
            Pose::Work => match draw.look.tool {
                tool::AXE => "chop",
                tool::FORK => "reap",
                tool::HOE => "sow",
                tool::HAMMER => "hammer",
                tool::PICK => "smith",
                _ => "churn",
            },
            Pose::Fight => match draw.look.tool {
                tool::BOW | tool::CROSSBOW => "shoot",
                tool::SPEAR => "thrust",
                _ => "slash",
            },
        };
        if actor.playing != Some(clip) {
            player.stop_all();
            actor.playing = Some(clip);
        }
        let time = match draw.pose {
            Pose::Walk => draw.phase.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU,
            Pose::Fight => 1.0 - draw.swing.unwrap_or(0.35),
            _ => draw.phase.rem_euclid(1.0),
        };
        let blend = if clip == "walk" {
            ((draw.speed - 2.4) / 2.4).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if let Some(&node) = self.clips.get(clip) {
            player
                .play(node)
                .repeat()
                .set_speed(0.0)
                .set_weight(1.0 - blend)
                .set_seek_time(time);
        }
        if clip == "walk"
            && let Some(&node) = self.clips.get("run")
        {
            player
                .play(node)
                .repeat()
                .set_speed(0.0)
                .set_weight(blend)
                .set_seek_time(time);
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

impl Actor {
    pub(crate) fn fit_feet(
        &self,
        root: Transform,
        transforms: &mut Query<&mut Transform, Without<crate::figure::Figure>>,
        ground: &crate::terrain::Ground,
    ) {
        for foot in &self.feet {
            let [ancestors @ .., thigh, shin] = foot.chain.as_slice() else {
                continue;
            };
            let Some(parent) = ancestors.iter().try_fold(root, |pose, entity| {
                Some(pose.mul_transform(*transforms.get(*entity).ok()?))
            }) else {
                continue;
            };
            let (Ok(thigh_local), Ok(shin_local)) = (transforms.get(*thigh), transforms.get(*shin))
            else {
                continue;
            };
            let upper = parent.mul_transform(*thigh_local);
            let lower = upper.mul_transform(*shin_local);
            let hip = upper.translation;
            let knee = lower.translation;
            let ankle = lower.transform_point(foot.sole);
            if ankle.y - root.translation.y > 0.16 * root.scale.y {
                continue;
            }
            let Some(y) = ground.height(ankle.xz()) else {
                continue;
            };
            let delta = (y + 0.015 - ankle.y).clamp(-0.15, 0.15);
            if delta.abs() < 0.008 {
                continue;
            }
            let old_upper = knee - hip;
            let old_lower = ankle - knee;
            let (a, b) = (old_upper.length(), old_lower.length());
            let goal = ankle + Vec3::Y * delta - hip;
            if a.min(b) < 0.002 || goal.length_squared() < 0.00001 {
                continue;
            }
            let direction = goal.normalize_or_zero();
            let distance = goal.length().clamp((a - b).abs() + 0.001, a + b - 0.001);
            let cut = (a * a + distance * distance - b * b) / (2.0 * distance);
            let planar = old_upper - direction * direction.dot(old_upper);
            let forward = root.rotation * Vec3::Z;
            let bend = if planar.length_squared() > 0.00001 {
                planar
            } else {
                forward - direction * direction.dot(forward)
            };
            let desired_upper =
                direction * cut + bend.normalize_or_zero() * (a * a - cut * cut).max(0.0).sqrt();
            let desired_lower = direction * distance - desired_upper;
            let upper_rotation =
                Quat::from_rotation_arc(old_upper.normalize(), desired_upper.normalize())
                    * upper.rotation;
            let lower_rotation =
                Quat::from_rotation_arc(old_lower.normalize(), desired_lower.normalize())
                    * lower.rotation;
            if let Ok(mut transform) = transforms.get_mut(*thigh) {
                transform.rotation = parent.rotation.inverse() * upper_rotation;
            }
            if let Ok(mut transform) = transforms.get_mut(*shin) {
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
    fn motion_mesh_preserves_atlas_coordinates_and_uses_the_rigid_pipeline_layout() {
        let mut original: Mesh = Rectangle::new(1.0, 1.0).into();
        assert!(motion_mesh(&original).is_none());
        original.insert_attribute(Mesh::ATTRIBUTE_UV_1, vec![[0.25, 0.75]; 4]);
        original.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(vec![[0; 4]; 4]),
        );
        original.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, vec![[1.0, 0.0, 0.0, 0.0]; 4]);

        let distant = motion_mesh(&original).expect("distant mesh");
        assert_eq!(distant.count_vertices(), original.count_vertices());
        assert!(matches!(
            distant.attribute(Mesh::ATTRIBUTE_UV_1),
            Some(VertexAttributeValues::Float32x2(uv)) if uv == &vec![[0.25, 0.75]; 4]
        ));
        assert!(!distant.contains_attribute(Mesh::ATTRIBUTE_JOINT_INDEX));
        assert!(!distant.contains_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT));
        assert!(original.contains_attribute(Mesh::ATTRIBUTE_JOINT_INDEX));
        assert!(original.contains_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT));
    }
}
