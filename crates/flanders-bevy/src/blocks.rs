//! Villages that stand far off, as a few large shapes.
//!
//! A house is some twenty-five parts, so eight villages and the royal city are forty thousand of them. The engine goes
//! over every part in every frame, also when nobody looks that way. Farther off than a hundred metres or so the houses that
//! stand together are therefore one block, with one shape for each material. They are never put up as separate parts:
//! every model is made ready once ([`FarModels`]), in the lighter shapes of `building_lod.rs`, and a block is
//! copied together from those on another thread. What sets one house apart from the next, such as its shade, its age and
//! the light in its windows, is told by the corners (`building_surface.wesl`).
//!
//! The graphics card draws a model that stands in many places faster than a block of the same houses, as every house in a
//! block has corners of its own. A village is small enough for that not to matter, but the royal city has hundreds of the
//! same few houses: it is only in blocks for who is nowhere near it.
//!
//! A building site, a ruin and a burning house stand by themselves at any distance, and so does what sits at the water.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    math::Affine3A,
    mesh::{Indices, MeshTag, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
};

use crate::{
    atmosphere::SceneMotion,
    building_lod::{FAR_SHAPES, FarSources},
    building_surfaces::{BLOCK_TAG, BuildingMaterial, BuildingShell, Weathered, is_window},
    graphics::Quality,
    mesh_memory::{compact, weight},
    moving_parts::{Rotor, is_fitted, is_rotor},
};

/// How many models, and how many blocks, are worked on at a time.
const MODELS: usize = 3;
const BLOCKS: usize = 2;
/// A block that came near is gone after this many frames, also when its houses are still not all there. (Making all of the
/// royal city ready takes a while, and until then nobody should see a gap.)
const LEAVING: u32 = 3600;
/// How much of the blocks goes to the graphics card in a frame, in bytes.
const BYTES_A_FRAME: usize = 1024 * 1024;
/// The side of a block, in a village and in the royal city, in metres.
const SIDE: f32 = 110.0;
const CITY_SIDE: f32 = 300.0;
const CITY: f32 = 500.0;

/// From how far off a house is part of a block, and from where the block has the next lighter shape, in metres.
pub(crate) struct Reach([f32; FAR_SHAPES]);

/// Whether a place that is this large, in metres from its hall, is the royal city.
fn is_city(reach: f32) -> bool {
    reach > CITY
}

impl Reach {
    /// For a place that is this large. None where every house keeps all its parts.
    pub(crate) fn of(quality: Quality, reach: f32) -> Option<Self> {
        match quality {
            Quality::Low | Quality::Medium if is_city(reach) => Some(Self([700.0; FAR_SHAPES])),
            Quality::High if is_city(reach) => Some(Self([1100.0; FAR_SHAPES])),
            // (its far models are light already; past the second of these its mills stand still)
            Quality::Low => Some(Self([175.0, 260.0, 600.0, f32::INFINITY])),
            Quality::Medium => Some(Self([135.0, 250.0, 430.0, 770.0])),
            Quality::High => Some(Self([212.0, 394.0, 682.0, 1226.0])),
            Quality::Ultra => None,
        }
    }

    /// Which shape a block has at this distance: 0 is separate houses.
    fn level(&self, distance: f32, now: usize) -> usize {
        const SLACK: f32 = 10.0;
        self.0
            .iter()
            .enumerate()
            .take_while(|(at, from)| distance > **from + if now > *at { -SLACK } else { SLACK })
            .count()
    }
}

/// A model, and which extras hang on it: some take the place of a part of it.
pub(crate) type ModelKey = (Handle<WorldAsset>, u32);

/// A house as a block has it.
#[derive(Clone)]
pub(crate) struct FarHouse {
    pub models: Vec<ModelKey>,
    pub place: Transform,
    pub shell: BuildingShell,
    pub kind: u8,
    /// Plain boxes of stone and wood that belong to it: the plinth in the ground and the goods at its door.
    pub boxes: Vec<PlainBox>,
}

#[derive(Clone)]
pub(crate) struct PlainBox {
    pub material: Handle<StandardMaterial>,
    pub place: Transform,
    pub shadow: bool,
}

impl FarHouse {
    /// The same number for the same model in the same place.
    fn spot(&self) -> u64 {
        let mut hash = DefaultHasher::new();
        self.models.hash(&mut hash);
        bits(&self.place).hash(&mut hash);
        hash.finish()
    }

    /// The same number for a house that looks the same, in the same place.
    fn stamp(&self) -> u64 {
        let mut hash = DefaultHasher::new();
        (self.spot(), self.shell.tag(false)).hash(&mut hash);
        self.boxes.iter().for_each(|part| bits(&part.place).hash(&mut hash));
        hash.finish()
    }
}

fn bits(place: &Transform) -> [u32; 16] {
    place.to_matrix().to_cols_array().map(f32::to_bits)
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Look {
    House(Handle<BuildingMaterial>),
    Plain(Handle<StandardMaterial>),
}

/// What makes one mesh of a block.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Kind {
    look: Look,
    tangents: bool,
    shadow: bool,
}

/// Corners and faces.
#[derive(Clone, Default)]
struct Shape {
    at: Vec<Vec3>,
    normals: Vec<Vec3>,
    uv: Vec<[f32; 2]>,
    /// None of them, or one for each corner.
    tangents: Vec<[f32; 4]>,
    colours: Vec<[f32; 4]>,
    faces: Vec<u32>,
}

impl Shape {
    fn of(mesh: &Mesh) -> Option<Self> {
        use VertexAttributeValues::{Float32x2, Float32x3, Float32x4, Unorm8x4};
        let read = |name| mesh.try_attribute(name).ok();
        let Float32x3(at) = read(Mesh::ATTRIBUTE_POSITION)? else { return None };
        let Float32x3(normals) = read(Mesh::ATTRIBUTE_NORMAL)? else { return None };
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
            return None;
        }
        Some(Self {
            at: at.iter().copied().map(Vec3::from).collect(),
            normals: normals.iter().copied().map(Vec3::from).collect(),
            uv: match read(Mesh::ATTRIBUTE_UV_0) {
                Some(Float32x2(uv)) => uv.clone(),
                _ => vec![[0.0; 2]; at.len()],
            },
            tangents: match read(Mesh::ATTRIBUTE_TANGENT) {
                Some(Float32x4(tangents)) => tangents.clone(),
                _ => Vec::new(),
            },
            colours: match read(Mesh::ATTRIBUTE_COLOR) {
                Some(Float32x4(colours)) => colours.clone(),
                Some(Unorm8x4(colours)) => colours.iter().map(|c| c.map(|part| f32::from(part) / 255.0)).collect(),
                _ => Vec::new(),
            },
            faces: mesh
                .try_indices()
                .map_or_else(|_| (0..at.len() as u32).collect(), |indices| indices.iter().map(|at| at as u32).collect()),
        })
    }

    /// Adds a copy of another shape in its place. (The faces of a mirrored part keep their order: its material shows
    /// the other side of them, as Bevy's reader of these files arranges.)
    fn add(&mut self, other: &Self, place: &Affine3A) {
        let first = self.at.len() as u32;
        let turned = place.matrix3.inverse().transpose();
        let mirrored = place.matrix3.determinant().signum();
        if !other.colours.is_empty() || !self.colours.is_empty() {
            self.colours.resize(self.at.len(), [1.0; 4]);
            self.colours.extend(&other.colours);
            self.colours.resize(self.at.len() + other.at.len(), [1.0; 4]);
        }
        self.at.extend(other.at.iter().map(|at| place.transform_point3(*at)));
        self.normals.extend(other.normals.iter().map(|normal| (turned * *normal).normalize_or_zero()));
        self.uv.extend(&other.uv);
        self.tangents.extend(other.tangents.iter().map(|[x, y, z, w]| {
            let along = (place.matrix3 * Vec3::new(*x, *y, *z)).normalize_or_zero();
            [along.x, along.y, along.z, w * mirrored]
        }));
        self.faces.extend(other.faces.iter().map(|at| at + first));
    }

    /// The mesh, with for each corner the tag of the house it belongs to.
    fn mesh(self, tags: Vec<[f32; 2]>) -> Mesh {
        let count = self.at.len();
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.at)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, tags);
        if !self.tangents.is_empty() {
            mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, self.tangents);
        }
        if !self.colours.is_empty() {
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colours);
        }
        mesh.insert_indices(if count <= usize::from(u16::MAX) {
            Indices::U16(self.faces.into_iter().map(|at| at as u16).collect())
        } else {
            Indices::U32(self.faces)
        });
        mesh
    }
}

/// All of a model that shares a material.
struct Part {
    look: Look,
    window: bool,
    shape: Shape,
}

/// The sails of a mill: they go on turning while the mill is near enough to see it.
#[derive(Clone)]
struct Sails {
    place: Affine3A,
    parts: Vec<(Handle<Mesh>, Look, bool, Affine3A)>,
}

struct Model {
    shapes: [Vec<Part>; FAR_SHAPES],
    sails: Vec<Sails>,
}

/// One mesh of a model.
struct Node {
    mesh: Handle<Mesh>,
    look: Look,
    window: bool,
    two_sided: bool,
    place: Affine3A,
    /// Which of the sails it is part of, and where.
    sail: Option<(usize, Affine3A)>,
}

enum Known {
    /// Part of it is fitted to where the building stands, so it cannot be in a block.
    Apart,
    Waiting(Vec<Node>, Vec<Affine3A>),
    Making,
    Made(Arc<Model>),
}

/// The models of the houses far off, ready to be copied.
#[derive(Resource, Default)]
pub(crate) struct FarModels {
    known: HashMap<ModelKey, Known>,
    order: Vec<ModelKey>,
    tasks: Vec<Task<(ModelKey, Model)>>,
}

/// All that a model is read from.
pub(crate) struct Kit<'a> {
    pub models: &'a Assets<WorldAsset>,
    pub standard: &'a Assets<StandardMaterial>,
    pub surfaces: &'a mut Assets<BuildingMaterial>,
    pub weathered: &'a mut Weathered,
    pub origin: Vec2,
    pub motion: &'a SceneMotion,
}

impl FarModels {
    /// Whether a house can be part of a block; its models are made ready if they are not yet.
    pub(crate) fn fit(&mut self, house: &FarHouse, kit: &mut Kit) -> bool {
        let mut all = true;
        for key in &house.models {
            if !self.known.contains_key(key) {
                let Some(model) = kit.models.get(&key.0) else { return false };
                let known = match read(model, key.1, kit) {
                    Some((nodes, sails)) => Known::Waiting(nodes, sails),
                    None => Known::Apart,
                };
                self.order.push(key.clone());
                self.known.insert(key.clone(), known);
            }
            all &= !matches!(self.known[key], Known::Apart);
        }
        all
    }

    fn made(&self, key: &ModelKey) -> Option<&Arc<Model>> {
        match self.known.get(key) {
            Some(Known::Made(model)) => Some(model),
            _ => None,
        }
    }

    /// Makes the lighter shapes of the models that are waited for, on other threads.
    pub(crate) fn work(&mut self, quality: Quality, meshes: &Assets<Mesh>) {
        self.tasks.retain_mut(|task| match block_on(poll_once(task)) {
            Some((key, model)) => {
                self.known.insert(key, Known::Made(Arc::new(model)));
                false
            }
            None => true,
        });
        if self.tasks.len() >= MODELS || self.order.is_empty() {
            return;
        }
        // (one a frame: its meshes are copied)
        let key = self.order.remove(0);
        let Some(known) = self.known.get_mut(&key) else { return };
        if !matches!(known, Known::Waiting(..)) {
            return;
        }
        let Known::Waiting(nodes, sails) = std::mem::replace(known, Known::Making) else { return };
        let parts = nodes.iter().map(|node| (node.mesh.clone(), node.place, node.two_sided, node.window));
        let sources = FarSources::of(parts, meshes);
        let lighter = quality != Quality::Low;
        self.tasks.push(AsyncComputeTaskPool::get().spawn(async move { (key, make(nodes, sails, sources, lighter)) }));
    }
}

/// The parts of a model, or nothing when some are fitted to where it stands.
fn read(model: &WorldAsset, extras: u32, kit: &mut Kit) -> Option<(Vec<Node>, Vec<Affine3A>)> {
    let world = &model.world;
    let name = |at: Entity| world.get::<Name>(at).map_or("", Name::as_str);
    let mut nodes = Vec::new();
    let mut sails: Vec<(Entity, Affine3A)> = Vec::new();
    for part in world.iter_entities() {
        if is_fitted(name(part.id())) {
            return None;
        }
        let (Some(mesh), Some(material)) = (part.get::<Mesh3d>(), part.get::<MeshMaterial3d<StandardMaterial>>()) else {
            continue;
        };
        let above = |at: Entity| world.get::<ChildOf>(at).map(ChildOf::parent);
        let line: Vec<Entity> = std::iter::successors(Some(part.id()), |at| above(*at)).collect();
        // (the rooms are only there on Ultra, and an extra takes the place of some parts)
        let gone = line.iter().any(|at| {
            let name = name(*at);
            let until = name.strip_prefix("native-until:").and_then(|bit| bit.parse::<u8>().ok());
            name.starts_with("native-interior") || until.is_some_and(|bit| extras & (1 << bit) != 0)
        });
        if gone {
            continue;
        }
        let pose = |line: &[Entity]| {
            line.iter().rev().fold(Affine3A::IDENTITY, |place, at| {
                place * world.get::<Transform>(*at).map_or(Affine3A::IDENTITY, Transform::compute_affine)
            })
        };
        let base = kit.standard.get(&material.0)?;
        let window = is_window(line.iter().take(2).map(|at| name(*at)), base);
        let sail = line.iter().position(|at| is_rotor(name(*at))).map(|at| {
            let root = line[at];
            let index = sails.iter().position(|(sail, _)| *sail == root).unwrap_or_else(|| {
                sails.push((root, pose(&line[at..])));
                sails.len() - 1
            });
            (index, pose(&line[..at]))
        });
        nodes.push(Node {
            mesh: mesh.0.clone(),
            look: Look::House(kit.weathered.of(&material.0, base, kit.surfaces, kit.origin, kit.motion)),
            window,
            two_sided: base.cull_mode.is_none(),
            place: pose(&line),
            sail,
        });
    }
    Some((nodes, sails.into_iter().map(|(_, place)| place).collect()))
}

/// Puts what shares a material together, in each of the lighter shapes.
fn make(nodes: Vec<Node>, sails: Vec<Affine3A>, sources: FarSources, lighter: bool) -> Model {
    let meshes = sources.shapes(lighter);
    let shapes = std::array::from_fn(|level| {
        let mut parts: Vec<Part> = Vec::new();
        for node in &nodes {
            // (they turn by themselves while the block is near)
            if level == 0 && node.sail.is_some() {
                continue;
            }
            let Some(shape) = meshes.get(&node.mesh.id()).and_then(|shapes| Shape::of(&shapes[level])) else { continue };
            let same = |part: &&mut Part| {
                part.look == node.look
                    && part.window == node.window
                    && part.shape.tangents.is_empty() == shape.tangents.is_empty()
            };
            if let Some(part) = parts.iter_mut().find(same) {
                part.shape.add(&shape, &node.place);
            } else {
                let mut whole = Shape::default();
                whole.add(&shape, &node.place);
                parts.push(Part { look: node.look.clone(), window: node.window, shape: whole });
            }
        }
        parts
    });
    let sails = sails
        .into_iter()
        .enumerate()
        .map(|(index, place)| Sails {
            place,
            parts: nodes
                .iter()
                .filter_map(|node| {
                    let (_, own) = node.sail.filter(|(sail, _)| *sail == index)?;
                    Some((node.mesh.clone(), node.look.clone(), node.window, own))
                })
                .collect(),
        })
        .collect();
    Model { shapes, sails }
}

/// A house for the other thread.
struct Copied {
    models: Vec<Arc<Model>>,
    place: Affine3A,
    shell: BuildingShell,
    boxes: Vec<PlainBox>,
    spot: u64,
}

/// A mesh of a block, or none if it is still as it was.
type Made = Vec<(Kind, u64, Option<Mesh>)>;

/// Copies the houses of a block together. `old` tells what its meshes were made from before.
fn assemble(houses: &[Copied], middle: Vec3, level: usize, old: &HashMap<Kind, u64>) -> Made {
    let unit = &Shape::of(&Cuboid::new(1.0, 1.0, 1.0).into()).unwrap_or_default();
    /// (its shape, its place, the tag of its corners, and a number that changes with any of these)
    type Piece<'a> = (&'a Shape, Affine3A, u32, u64);
    let mut kinds: HashMap<Kind, Vec<Piece>> = HashMap::new();
    let away = Affine3A::from_translation(-middle);
    for house in houses {
        let place = away * house.place;
        for part in house.models.iter().flat_map(|model| &model.shapes[level]) {
            let kind = Kind { look: part.look.clone(), tangents: !part.shape.tangents.is_empty(), shadow: true };
            // (a light in the house shows in its windows only: the rest need not be made again for it)
            let tag = if part.window { house.shell } else { house.shell.occupied(false) }.tag(part.window);
            kinds.entry(kind).or_default().push((&part.shape, place, tag, house.spot));
        }
        for part in &house.boxes {
            let kind = Kind { look: Look::Plain(part.material.clone()), tangents: false, shadow: part.shadow };
            let own = bits(&part.place).iter().fold(house.spot, |all, bits| all.rotate_left(5) ^ u64::from(*bits));
            kinds.entry(kind).or_default().push((unit, place * part.place.compute_affine(), 0, own));
        }
    }
    let make = |(kind, pieces): (Kind, Vec<Piece>)| {
        let mut hash = DefaultHasher::new();
        (level, middle.to_array().map(f32::to_bits)).hash(&mut hash);
        pieces.iter().for_each(|(_, _, tag, spot)| (tag, spot).hash(&mut hash));
        let hash = hash.finish();
        if old.get(&kind) == Some(&hash) {
            return (kind, hash, None);
        }
        let (mut whole, mut tags) = (Shape::default(), Vec::new());
        for (shape, place, tag, _) in pieces {
            whole.add(shape, &place);
            // (the twelve lowest bits are all there is, and a corner has them as a plain number)
            tags.resize(whole.at.len(), [(tag & 0xfff) as f32, 0.0]);
        }
        let mut mesh = compact(whole.mesh(tags));
        // (sixteen bits are enough for a tag)
        let _ = mesh.compress_uv1();
        (kind, hash, Some(mesh))
    };
    kinds.into_iter().map(make).collect()
}

struct Job {
    task: Task<Made>,
    of: Of,
}

/// What a block is made from: its houses may be others by the time it is there.
struct Of {
    stamp: u64,
    level: usize,
    houses: HashSet<u64>,
}

struct Arriving {
    of: Of,
    meshes: Made,
    ready: Vec<(Kind, u64, Option<Handle<Mesh>>)>,
}

/// What stands there of a block.
struct Shown {
    of: Of,
    meshes: HashMap<Kind, (u64, Entity)>,
    sails: HashMap<(u64, usize), Entity>,
}

impl Shown {
    fn take_down(self, commands: &mut Commands) {
        for entity in self.meshes.into_values().map(|(_, entity)| entity).chain(self.sails.into_values()) {
            commands.entity(entity).despawn();
        }
    }
}

/// Houses that stand together.
#[derive(Default)]
struct Block {
    houses: Vec<FarHouse>,
    stamps: Vec<u64>,
    stamp: u64,
    middle: Vec3,
    /// The shape it should have now, 0 for separate houses.
    level: usize,
    job: Option<Job>,
    arriving: Option<Arriving>,
    shown: Option<Shown>,
    /// For how many frames it has waited for its houses to stand by themselves.
    leaving: u32,
}

pub(crate) type Cell = (i32, i32);

/// Where a house is found again: its block, and its own number there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Address {
    pub cell: Cell,
    stamp: u64,
}

/// How a house is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Drawn {
    Separate,
    /// Part of a block that is there.
    InBlock,
    /// The block it will be part of is still on its way.
    Awaited,
}

/// What is left of the work for this frame, for all villages together.
pub(crate) struct Turn {
    jobs: usize,
    bytes: usize,
}

impl Turn {
    pub(crate) fn of<'a>(villages: impl Iterator<Item = &'a Blocks>) -> Self {
        let running = villages.flat_map(|blocks| blocks.cells.values()).filter(|block| block.job.is_some()).count();
        Self { jobs: BLOCKS.saturating_sub(running), bytes: BYTES_A_FRAME }
    }
}

/// The blocks of one village.
#[derive(Default)]
pub(crate) struct Blocks {
    cells: BTreeMap<Cell, Block>,
    /// From where the shapes were chosen.
    eye: Option<Vec3>,
}

impl Blocks {
    /// Sorts the houses of a village into blocks, and tells for each where it is. (None for what is no part of one.)
    pub(crate) fn sort(&mut self, houses: Vec<Option<FarHouse>>, hall: Vec2, reach: f32) -> Vec<Option<Address>> {
        let side = if is_city(reach) { CITY_SIDE } else { SIDE };
        for block in self.cells.values_mut() {
            block.houses.clear();
            block.stamps.clear();
        }
        let addresses = houses
            .into_iter()
            .map(|house| {
                let house = house?;
                let at = ((house.place.translation.xz() - hall) / side).round();
                let address = Address { cell: (at.x as i32, at.y as i32), stamp: house.stamp() };
                let block = self.cells.entry(address.cell).or_default();
                let middle = hall + at * side;
                block.middle = Vec3::new(middle.x, 0.0, middle.y);
                block.houses.push(house);
                block.stamps.push(address.stamp);
                Some(address)
            })
            .collect();
        for block in self.cells.values_mut() {
            let mut hash = DefaultHasher::new();
            block.stamps.hash(&mut hash);
            block.stamp = hash.finish();
        }
        self.eye = None;
        addresses
    }

    pub(crate) fn drawn(&self, address: &Address) -> Drawn {
        let Some(block) = self.cells.get(&address.cell).filter(|block| block.level > 0) else {
            return Drawn::Separate;
        };
        if block.shown.as_ref().is_some_and(|shown| shown.of.houses.contains(&address.stamp)) {
            Drawn::InBlock
        } else {
            Drawn::Awaited
        }
    }

    /// Chooses the shape of every block by how far off its nearest house is. True when that changes how houses are drawn.
    pub(crate) fn choose(&mut self, eye: Vec3, shrinking: f32, reach: Option<&Reach>) -> bool {
        if self.eye.is_some_and(|before| before.distance_squared(eye) < 9.0) {
            return false;
        }
        self.eye = Some(eye);
        let mut changed = false;
        for block in self.cells.values_mut() {
            let away = |house: &FarHouse| house.place.translation.distance_squared(eye);
            let near = block.houses.iter().map(away).fold(f32::INFINITY, f32::min).sqrt() * shrinking;
            let level = reach.map_or(0, |reach| reach.level(near, block.level));
            changed |= (level == 0) != (block.level == 0);
            block.level = level;
        }
        changed
    }

    /// Whether houses are missing from the picture because their block has not come yet.
    pub(crate) fn awaited(&self) -> bool {
        self.cells.values().any(|block| block.level > 0 && !block.houses.is_empty() && block.shown.is_none())
    }

    /// How many blocks stand there.
    pub(crate) fn count(&self) -> usize {
        self.cells.values().filter(|block| block.shown.is_some()).count()
    }

    /// The camera or the quality changed in a way that `choose` cannot see.
    pub(crate) fn look_again(&mut self) {
        self.eye = None;
    }

    /// Brings every block a little further. True when houses are drawn differently from now on. A block that came near
    /// stays until all its houses are `separate`.
    pub(crate) fn step(
        &mut self,
        root: Entity,
        turn: &mut Turn,
        (commands, meshes): (&mut Commands, &mut Assets<Mesh>),
        models: &FarModels,
        separate: impl Fn(Cell) -> bool,
    ) -> bool {
        let mut changed = false;
        for (cell, block) in &mut self.cells {
            if block.level == 0 || block.houses.is_empty() {
                (block.job, block.arriving) = (None, None);
                block.leaving += 1;
                if block.shown.is_some()
                    && (block.houses.is_empty() || block.leaving > LEAVING || separate(*cell))
                {
                    block.shown.take().expect("it was there").take_down(commands);
                }
                continue;
            }
            block.leaving = 0;
            if let Some(mut job) = block.job.take() {
                match block_on(poll_once(&mut job.task)) {
                    Some(meshes) => block.arriving = Some(Arriving { of: job.of, meshes, ready: Vec::new() }),
                    None => block.job = Some(job),
                }
            }
            if let Some(arriving) = &mut block.arriving {
                while turn.bytes > 0
                    && let Some((kind, made_from, mesh)) = arriving.meshes.pop()
                {
                    let mesh = mesh.map(|mesh| {
                        turn.bytes = turn.bytes.saturating_sub(weight(&mesh));
                        meshes.add(mesh)
                    });
                    arriving.ready.push((kind, made_from, mesh));
                }
                if arriving.meshes.is_empty() {
                    block.put_up(root, commands, models);
                    changed = true;
                }
                continue;
            }
            let current = block.shown.as_ref().is_some_and(|shown| (shown.of.stamp, shown.of.level) == (block.stamp, block.level));
            if !current && block.job.is_none() && turn.jobs > 0
                && let Some(job) = block.begin(models)
            {
                block.job = Some(job);
                turn.jobs -= 1;
            }
        }
        self.cells.retain(|_, block| !block.houses.is_empty() || block.shown.is_some());
        changed
    }
}

impl Block {
    /// Starts to copy the houses together, once all their models are ready.
    fn begin(&self, models: &FarModels) -> Option<Job> {
        let houses = self
            .houses
            .iter()
            .map(|house| {
                Some(Copied {
                    models: house.models.iter().map(|key| models.made(key).cloned()).collect::<Option<_>>()?,
                    place: house.place.compute_affine(),
                    shell: house.shell,
                    boxes: house.boxes.clone(),
                    spot: house.spot(),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let old = self.shown.iter().flat_map(|shown| &shown.meshes).map(|(kind, (hash, _))| (kind.clone(), *hash)).collect();
        let (middle, level) = (self.middle, self.level);
        let task = AsyncComputeTaskPool::get().spawn(async move { assemble(&houses, middle, level - 1, &old) });
        Some(Job { task, of: Of { stamp: self.stamp, level, houses: self.stamps.iter().copied().collect() } })
    }

    /// Puts up what has come, in the place of what stood there.
    fn put_up(&mut self, root: Entity, commands: &mut Commands, models: &FarModels) {
        let Some(come) = self.arriving.take() else { return };
        let old = self.shown.take();
        let (mut before, mut turning) = old.map_or_else(default, |old| (old.meshes, old.sails));
        let mut shown = Shown { of: come.of, meshes: HashMap::new(), sails: HashMap::new() };
        for (kind, made_from, mesh) in come.ready {
            let same = if mesh.is_none() { before.remove(&kind) } else { None };
            let entity = match (same, mesh) {
                (Some((_, entity)), _) => entity,
                (None, None) => continue,
                (None, Some(mesh)) => {
                    let place = Transform::from_translation(self.middle);
                    let mut part = commands.spawn((Mesh3d(mesh), place, MeshTag::new(BLOCK_TAG), InBlock, ChildOf(root)));
                    match &kind.look {
                        Look::House(material) => part.insert(MeshMaterial3d(material.clone())),
                        Look::Plain(material) => part.insert(MeshMaterial3d(material.clone())),
                    };
                    if !kind.shadow {
                        part.insert(NotShadowCaster);
                    }
                    part.id()
                }
            };
            shown.meshes.insert(kind, (made_from, entity));
        }
        if shown.of.level == 1 {
            let there = self.houses.iter().zip(&self.stamps).filter(|(_, stamp)| shown.of.houses.contains(stamp));
            for (house, _) in there {
                let sails = house.models.iter().filter_map(|key| models.made(key)).flat_map(|model| &model.sails);
                for (index, sails) in sails.enumerate() {
                    let key = (house.spot(), index);
                    let entity = turning.remove(&key).unwrap_or_else(|| sails.put_up(house, root, commands));
                    shown.sails.insert(key, entity);
                }
            }
        }
        for entity in before.into_values().map(|(_, entity)| entity).chain(turning.into_values()) {
            commands.entity(entity).despawn();
        }
        self.shown = Some(shown);
    }
}

impl Sails {
    fn put_up(&self, house: &FarHouse, root: Entity, commands: &mut Commands) -> Entity {
        let place = pose(house.place.compute_affine() * self.place);
        let rotor = Rotor::new(house.place.translation.xz(), house.kind, place.rotation);
        commands
            .spawn((place, Visibility::default(), rotor, ChildOf(root)))
            .with_children(|parts| {
                for (mesh, look, window, own) in &self.parts {
                    let mut part = parts.spawn((Mesh3d(mesh.clone()), pose(*own), MeshTag::new(house.shell.tag(*window))));
                    match look {
                        Look::House(material) => part.insert(MeshMaterial3d(material.clone())),
                        Look::Plain(material) => part.insert(MeshMaterial3d(material.clone())),
                    };
                }
            })
            .id()
    }
}

fn pose(place: Affine3A) -> Transform {
    Transform::from_matrix(place.into())
}

/// A mesh of a block: it is as wide as many houses, so it hides nothing by itself (covered.rs).
#[derive(Component)]
pub(crate) struct InBlock;

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{asset::uuid::Uuid, ecs::world::CommandQueue};

    fn unit() -> Mesh {
        Cuboid::new(1.0, 1.0, 1.0).into()
    }

    fn surface(index: u128) -> Handle<BuildingMaterial> {
        Handle::Uuid(Uuid::from_u128(index), std::marker::PhantomData)
    }

    fn model(index: u128) -> ModelKey {
        (Handle::Uuid(Uuid::from_u128(index), std::marker::PhantomData), 0)
    }

    /// A wall of one material and a window of another beside it.
    fn cottage() -> Arc<Model> {
        let part = |look, window, at: Vec3| {
            let mut shape = Shape::default();
            shape.add(&Shape::of(&unit()).unwrap(), &Affine3A::from_translation(at));
            Part { look: Look::House(surface(look)), window, shape }
        };
        let shapes = std::array::from_fn(|_| vec![part(1, false, Vec3::Y), part(2, true, Vec3::new(2.0, 1.0, 0.0))]);
        Arc::new(Model { shapes, sails: Vec::new() })
    }

    fn house(at: Vec3, occupied: bool) -> FarHouse {
        FarHouse {
            models: vec![model(9)],
            place: Transform::from_translation(at).with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
            shell: BuildingShell::at(at.xz()).occupied(occupied),
            kind: 0,
            boxes: Vec::new(),
        }
    }

    fn copied(house: &FarHouse) -> Copied {
        Copied {
            models: vec![cottage()],
            place: house.place.compute_affine(),
            shell: house.shell,
            boxes: house.boxes.clone(),
            spot: house.spot(),
        }
    }

    /// The tag of every corner, as the shader reads it.
    fn tags(mesh: &Mesh) -> Vec<u32> {
        let range = mesh.final_uv_ranges[1].unwrap();
        let Some(VertexAttributeValues::Unorm16x2(tags)) = mesh.attribute(Mesh::ATTRIBUTE_UV_1) else { panic!() };
        let read = |tag: u16| range.min.x + (range.max.x - range.min.x) * f32::from(tag) / 65535.0;
        tags.iter().map(|[tag, _]| read(*tag).round() as u32).collect()
    }

    fn middle_of(mesh: &Mesh, corners: std::ops::Range<usize>) -> Vec3 {
        let at = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
        let count = corners.len() as f32;
        at[corners].iter().copied().map(Vec3::from).sum::<Vec3>() / count
    }

    #[test]
    fn a_block_has_every_house_in_its_place_with_its_own_tag() {
        let houses = [house(Vec3::new(100.0, 3.0, 40.0), true), house(Vec3::new(120.0, 5.0, 40.0), false)];
        let all: Vec<Copied> = houses.iter().map(copied).collect();
        let middle = Vec3::new(110.0, 0.0, 40.0);
        let made = assemble(&all, middle, 0, &HashMap::new());
        assert_eq!(made.len(), 2, "one mesh for each material");
        for (kind, _, mesh) in &made {
            let mesh = mesh.as_ref().unwrap();
            let window = kind.look == Look::House(surface(2));
            assert_eq!((mesh.count_vertices(), mesh.indices().unwrap().len()), (48, 72));
            let tags = tags(mesh);
            for (at, house) in houses.iter().enumerate() {
                // (the window is two metres along x, which a quarter turn brings to -z)
                let part = if window { Vec3::new(0.0, 1.0, -2.0) } else { Vec3::Y };
                let found = middle + middle_of(mesh, at * 24..(at + 1) * 24);
                assert!(found.distance(house.place.translation + part) < 1e-3, "{found}");
                let tag = tags[at * 24] | 1 << 31;
                let light = window && at == 0;
                assert_eq!(tag, house.shell.occupied(light).tag(window));
            }
        }
        // the same again: nothing has to be made
        let old: HashMap<Kind, u64> = made.into_iter().map(|(kind, hash, _)| (kind, hash)).collect();
        assert!(assemble(&all, middle, 0, &old).iter().all(|(.., mesh)| mesh.is_none()));
        // the light in one house goes out: only the windows are made again
        let dark = [copied(&house(Vec3::new(100.0, 3.0, 40.0), false)), copied(&houses[1])];
        for (kind, _, mesh) in assemble(&dark, middle, 0, &old) {
            assert_eq!(mesh.is_some(), kind.look == Look::House(surface(2)));
        }
        // and a crate at the door is a mesh of its own
        let mut goods = houses.clone();
        let place = Transform::from_xyz(1.0, 0.2, 3.0);
        goods[1].boxes.push(PlainBox { material: Handle::default(), place, shadow: true });
        let goods: Vec<Copied> = goods.iter().map(copied).collect();
        let made = assemble(&goods, middle, 0, &old);
        assert_eq!((made.len(), made.iter().filter(|(.., mesh)| mesh.is_some()).count()), (3, 1));
    }

    #[test]
    fn a_mirrored_and_stretched_part_keeps_its_faces_and_directions() {
        let mut mesh = unit();
        mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, vec![[1.0_f32, 0.0, 0.0, 1.0]; 24]);
        let place = Affine3A::from_scale(Vec3::new(-2.0, 1.0, 1.0));
        let mut shape = Shape::default();
        shape.add(&Shape::of(&unit()).unwrap(), &Affine3A::IDENTITY);
        assert!(shape.tangents.is_empty() && shape.colours.is_empty());
        let mut shape = Shape::default();
        shape.add(&Shape::of(&mesh).unwrap(), &place);
        assert_eq!(shape.tangents[0], [-1.0, 0.0, 0.0, -1.0]);
        for (at, normal) in shape.at.iter().zip(&shape.normals) {
            assert!((normal.length() - 1.0).abs() < 1e-5);
            assert!(at.dot(*normal) > 0.0, "it looks outwards");
        }
    }

    #[test]
    fn a_house_without_colours_beside_one_with_them_is_white() {
        let plain = Shape::of(&unit()).unwrap();
        let mut red = plain.clone();
        red.colours = vec![[1.0, 0.0, 0.0, 1.0]; 24];
        let mut whole = Shape::default();
        for shape in [&plain, &red, &plain] {
            whole.add(shape, &Affine3A::IDENTITY);
        }
        assert_eq!(whole.colours.len(), 72);
        assert_eq!([0, 24, 48].map(|at| whole.colours[at][1]), [1.0, 0.0, 1.0]);
    }

    #[test]
    fn a_shape_does_not_change_back_and_forth_at_its_distance() {
        let reach = Reach::of(Quality::Medium, 200.0).unwrap();
        assert_eq!([50.0, 140.0, 200.0, 300.0, 600.0, 2000.0].map(|far| reach.level(far, 0)), [0, 0, 1, 2, 3, 4]);
        assert_eq!(reach.level(140.0, 1), 1);
        assert_eq!(reach.level(120.0, 1), 0);
        assert!(Reach::of(Quality::Ultra, 200.0).is_none());
        // the city is in blocks only for who is far away, and then at once in the lightest
        let city = Reach::of(Quality::Medium, 600.0).unwrap();
        assert_eq!([400.0, 705.0, 800.0].map(|far| city.level(far, 0)), [0, 0, 4]);
        assert_eq!([800.0, 695.0, 680.0].map(|far| city.level(far, 4)), [4, 4, 0]);
        for quality in [Quality::Low, Quality::Medium, Quality::High] {
            // past this the sails stand still (moving_parts.rs)
            assert!(Reach::of(quality, 200.0).unwrap().0[1] >= 250.0);
        }
    }

    struct Village {
        world: World,
        blocks: Blocks,
        models: FarModels,
        meshes: Assets<Mesh>,
        root: Entity,
    }

    impl Village {
        fn new() -> Self {
            AsyncComputeTaskPool::get_or_init(Default::default);
            let mut world = World::new();
            let root = world.spawn_empty().id();
            let models = FarModels { known: [(model(9), Known::Made(cottage()))].into_iter().collect(), ..default() };
            Self { world, blocks: Blocks::default(), models, meshes: Assets::default(), root }
        }

        fn look(&mut self, eye: Vec3) -> bool {
            self.blocks.look_again();
            self.blocks.choose(eye, 1.0, Reach::of(Quality::Medium, 200.0).as_ref())
        }

        /// Steps until a block has come, or for a while.
        fn wait(&mut self, separate: bool) -> bool {
            for _ in 0..500 {
                let mut queue = CommandQueue::default();
                let mut commands = Commands::new(&mut queue, &self.world);
                let mut turn = Turn::of(std::iter::once(&self.blocks));
                let new =
                    self.blocks.step(self.root, &mut turn, (&mut commands, &mut self.meshes), &self.models, |_| separate);
                queue.apply(&mut self.world);
                if new {
                    return true;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            false
        }

        fn shapes(&mut self) -> usize {
            self.world.query::<&InBlock>().iter(&self.world).count()
        }
    }

    #[test]
    fn a_block_comes_and_goes_without_a_gap() {
        let mut village = Village::new();
        let homes = |second| vec![Some(house(Vec3::ZERO, true)), Some(house(Vec3::new(12.0, 0.0, 0.0), second)), None];
        let old = village.blocks.sort(homes(true), Vec2::ZERO, 200.0);
        assert!(old[2].is_none());
        let first = old[0].unwrap();
        assert_eq!(village.blocks.drawn(&first), Drawn::Separate, "nobody looked yet");
        village.look(Vec3::Z * 400.0);
        assert_eq!(village.blocks.drawn(&first), Drawn::Awaited);
        assert!(village.wait(false));
        assert_eq!((village.blocks.drawn(&first), village.shapes()), (Drawn::InBlock, 2));

        // one house changes: it is drawn by itself until the block has it, and the block stays meanwhile
        let new = village.blocks.sort(homes(false), Vec2::ZERO, 200.0);
        village.look(Vec3::Z * 400.0);
        assert_eq!(new[0], old[0]);
        assert_eq!([0, 1].map(|at: usize| village.blocks.drawn(&new[at].unwrap())), [Drawn::InBlock, Drawn::Awaited]);
        assert_eq!(village.shapes(), 2);
        assert!(village.wait(false));
        assert_eq!((village.blocks.drawn(&new[1].unwrap()), village.shapes()), (Drawn::InBlock, 2));

        // somebody comes near: the block stays until the houses stand
        assert!(village.look(Vec3::Z * 60.0));
        assert_eq!(village.blocks.drawn(&first), Drawn::Separate);
        assert!(!village.wait(false));
        assert_eq!(village.shapes(), 2);
        assert!(!village.wait(true));
        assert_eq!(village.shapes(), 0);
    }

    #[test]
    fn a_block_does_not_wait_for_ever() {
        let mut village = Village::new();
        village.blocks.sort(vec![Some(house(Vec3::ZERO, true))], Vec2::ZERO, 200.0);
        village.look(Vec3::Z * 400.0);
        assert!(village.wait(false));
        village.look(Vec3::Z * 60.0);
        village.blocks.cells.get_mut(&(0, 0)).unwrap().leaving = LEAVING - 100;
        for shapes in [2, 0] {
            assert_eq!(village.shapes(), shapes);
            assert!(!village.wait(false));
        }
    }

    #[test]
    fn a_house_that_changes_while_its_block_is_made_is_not_taken_for_drawn() {
        let mut village = Village::new();
        village.blocks.sort(vec![Some(house(Vec3::ZERO, true))], Vec2::ZERO, 200.0);
        village.look(Vec3::Z * 400.0);
        let mut queue = CommandQueue::default();
        let mut turn = Turn::of(std::iter::once(&village.blocks));
        let mut commands = Commands::new(&mut queue, &village.world);
        village.blocks.step(village.root, &mut turn, (&mut commands, &mut village.meshes), &village.models, |_| false);
        assert!(village.blocks.cells[&(0, 0)].job.is_some());
        let new = village.blocks.sort(vec![Some(house(Vec3::X, true))], Vec2::ZERO, 200.0)[0].unwrap();
        village.look(Vec3::Z * 400.0);
        assert!(village.wait(false));
        assert_eq!(village.blocks.drawn(&new), Drawn::Awaited);
        assert!(village.wait(false));
        assert_eq!(village.blocks.drawn(&new), Drawn::InBlock);
    }

    #[test]
    fn a_village_that_is_gone_leaves_no_block() {
        let mut village = Village::new();
        village.blocks.sort(vec![Some(house(Vec3::ZERO, true))], Vec2::ZERO, 200.0);
        village.look(Vec3::Z * 400.0);
        assert!(village.wait(false));
        village.blocks.sort(Vec::new(), Vec2::ZERO, 200.0);
        village.look(Vec3::Z * 400.0);
        assert!(!village.wait(false));
        assert_eq!((village.shapes(), village.blocks.cells.len()), (0, 0));
    }
}
