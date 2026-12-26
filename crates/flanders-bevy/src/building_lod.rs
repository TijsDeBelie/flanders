//! Lighter shapes for buildings that stand far off.
//!
//! The building kit is made of beams, stones and boards with bevelled edges: fine up close, but at a hundred metres a
//! bevel is a fraction of a pixel and still costs as much as a wall. For every building part in use lighter meshes are
//! made in the background, in which the corners of one piece that lie within a hand's breadth are one corner, except for
//! those on opposite sides of a thin board, and in which the faces that nobody outside can see are left out
//! ([`crate::outside`]). What is left keeps its own normals and texture coordinates, so the look stays. Farther off a
//! nail or a stone is less than a pixel and goes altogether, and of a beam or a board only the broad side stays.
//!
//! A shape goes to the graphics card when the camera is first at the distance it is for. All shapes of the walls of the
//! royal city together are hundreds of megabytes, of which a player at home sees next to nothing.

use bevy::{
    asset::RenderAssetUsages,
    camera::primitives::Aabb,
    math::Affine3A,
    mesh::{Indices, MeshTag, PrimitiveTopology, VertexAttributeValues},
    platform::collections::{HashMap, HashSet},
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
};

use crate::{
    building_surfaces::{BuildingMaterial, BuildingShell, WINDOW_TAG},
    camera::shrinking,
    door_motion::{DrawbridgeRoot, Hinge},
    graphics::Quality,
    mesh_memory::{Choosing, MeshRoom, compact, on_card},
    outside,
    scene::Graphics,
};

/// The distance from which each lighter mesh is used, and how close two corners are to become one, both in metres. At
/// 70 metres a pixel of a full-size window covers about 6 centimetres, and a corner moves by a part of this distance.
const LEVELS: [(f32, f32); 5] = [(70.0, 0.07), (125.0, 0.12), (240.0, 0.25), (420.0, 0.45), (760.0, 0.8)];
/// The first of them in which leaves are fewer and larger, and in which what is finer than a pixel is left out.
const FEWER_LEAVES_FROM: usize = 2;
const NOTHING_FINE_FROM: usize = 2;
/// So many of them are for so far off that nobody misses a part for a moment.
const FAR_OFF: usize = 4;
/// How many of them, the last ones, a block of houses far off is made of (blocks.rs).
pub(crate) const FAR_SHAPES: usize = 4;
/// So a part does not change to and fro at the boundary.
const SLACK: f32 = 5.0;
const PER_TASK: usize = 2;
const TASKS: usize = 4;
/// How finely a building, and a wide stretch of wall, is looked at for the faces nobody sees, in metres a pixel: 6
/// centimetres is what a pixel of the screen covers at 70 metres.
const FINE: f32 = 0.06;
const COARSE: f32 = 0.12;
/// Anything lighter than this is not worth a second mesh, unless some of its faces are out of sight.
const LEAST: usize = 60;

pub(crate) struct BuildingLodPlugin;

impl Plugin for BuildingLodPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Shapes>()
            .add_observer(forget)
            .add_systems(
                PostUpdate,
                (adopt, make, choose)
                    .chain()
                    .in_set(Choosing)
                    .after(TransformSystems::Propagate)
                    .before(bevy::camera::visibility::VisibilitySystems::CalculateBounds)
                    // A mesh and the part that shows it get to the graphics card in the same frame.
                    .before(bevy::asset::AssetEventSystems),
            );
    }
}

/// For masonry that is no building but also gets lighter shapes: the walls of another village. The pieces with the same
/// number stand together, and hide each other's faces.
#[derive(Component)]
pub(crate) struct LighterFarOff(pub u32);

/// Its mesh is not on the graphics card, so nobody sees it yet: that depends on how far off it turns out to be.
#[derive(Component)]
pub(crate) struct Unseen;

/// Keeps a mesh ready for the graphics card without sending it there.
pub(crate) fn kept(mut mesh: Mesh) -> Mesh {
    mesh.asset_usage = RenderAssetUsages::MAIN_WORLD;
    mesh
}

/// The mesh a building part has up close, and which of its shapes it shows now.
#[derive(Component)]
struct Part {
    of: Key,
    full: Handle<Mesh>,
    level: usize,
    /// No other part has this mesh.
    own: bool,
}

/// A mesh in the model it belongs to: what hides its faces is not the same in another.
type Key = (Option<AssetId<WorldAsset>>, AssetId<Mesh>);
type Lighter = [Option<Handle<Mesh>>; LEVELS.len()];
type Made = Vec<(Key, [Option<Mesh>; LEVELS.len()])>;

/// A mesh with its place in the model.
struct Piece {
    mesh: Handle<Mesh>,
    place: Affine3A,
    two_sided: bool,
    /// It moves, so other faces show later, or others use it too.
    whole: bool,
    /// It is lit at night, and a light shows however small it is.
    window: bool,
}

struct Model {
    id: Option<AssetId<WorldAsset>>,
    pieces: Vec<Piece>,
}

#[derive(Resource, Default)]
struct Shapes {
    ready: HashMap<Key, Lighter>,
    asked: HashSet<Key>,
    waiting: Vec<Model>,
    tasks: Vec<Task<Made>>,
}

fn adopt(
    mut commands: Commands,
    mut shapes: ResMut<Shapes>,
    added: Query<
        (Entity, &Mesh3d, &MeshMaterial3d<BuildingMaterial>, Option<&LighterFarOff>, Option<&MeshTag>),
        Added<MeshMaterial3d<BuildingMaterial>>,
    >,
    parents: Query<&ChildOf>,
    buildings: Query<(Option<&WorldAssetRoot>, Has<DrawbridgeRoot>), With<BuildingShell>>,
    places: Query<(Option<&Transform>, Has<Hinge>)>,
    (materials, meshes): (Res<Assets<BuildingMaterial>>, Res<Assets<Mesh>>),
) {
    if added.is_empty() {
        return;
    }
    let mut models: HashMap<(Entity, u32), (bool, Model)> = HashMap::new();
    for (entity, mesh, material, wall, tag) in &added {
        let mut place = Affine3A::IDENTITY;
        let mut moves = false;
        let mut step = |at: Entity| {
            if let Ok((transform, hinge)) = places.get(at) {
                place = transform.map_or(Affine3A::IDENTITY, Transform::compute_affine) * place;
                moves |= hinge;
            }
        };
        step(entity);
        let mut found = None;
        for parent in parents.iter_ancestors(entity) {
            if wall.is_some() {
                found = Some((parent, None, false));
            } else if let Ok((model, bridge)) = buildings.get(parent) {
                // (without a model of its own it is put together from shapes that others share)
                found = Some((parent, model.map(|model| model.0.id()), bridge || model.is_none()));
            }
            if found.is_some() {
                break;
            }
            step(parent);
        }
        let Some((root, id, whole)) = found else {
            continue;
        };
        let of = (id, mesh.id());
        commands.entity(entity).insert(Part {
            of,
            full: mesh.0.clone(),
            level: 0,
            own: wall.is_some(),
        });
        if meshes.get(&mesh.0).is_some_and(|mesh| !on_card(mesh)) {
            commands.entity(entity).insert(Unseen);
        }
        let (new, model) = models.entry((root, wall.map_or(0, |wall| wall.0))).or_insert_with(|| {
            let pieces = Vec::new();
            (false, Model { id, pieces })
        });
        *new |= shapes.asked.insert(of);
        model.pieces.push(Piece {
            mesh: mesh.0.clone(),
            place,
            two_sided: materials
                .get(&material.0)
                .is_none_or(|material| material.base.cull_mode.is_none()),
            whole: moves || whole,
            window: tag.is_some_and(|tag| tag.value & WINDOW_TAG != 0),
        });
    }
    shapes.waiting.extend(models.into_values().filter_map(|(new, model)| new.then_some(model)));
}

/// Walls that are pulled down do not come back, and neither do their shapes.
fn forget(gone: On<Remove<Part>>, parts: Query<&Part>, mut shapes: ResMut<Shapes>) {
    if let Ok(part) = parts.get(gone.entity)
        && part.own
    {
        shapes.asked.remove(&part.of);
        shapes.ready.remove(&part.of);
    }
}

/// Hands models to the other threads and takes over what they made: one of each in a frame while somebody plays, as the
/// largest take a few milliseconds to copy.
fn make(
    quality: Res<Quality>,
    opening: Option<Res<crate::opening::Opening>>,
    mut shapes: ResMut<Shapes>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    if shapes.tasks.is_empty() && (shapes.waiting.is_empty() || !used(*quality)) {
        return;
    }
    let a_frame = if opening.is_some_and(|opening| opening.covers()) { TASKS } else { 1 };
    let mut made = Vec::new();
    let mut room = a_frame;
    shapes.tasks.retain_mut(|task| match (room > 0).then(|| block_on(poll_once(task))).flatten() {
        Some(all) => {
            made.extend(all);
            room -= 1;
            false
        }
        None => true,
    });
    for (id, lighter) in made {
        // (it may be gone by now)
        if shapes.asked.contains(&id) {
            let lighter = lighter.map(|mesh| mesh.map(|mesh| meshes.add(kept(mesh))));
            shapes.ready.insert(id, lighter);
        }
    }
    for _ in 0..a_frame {
        if shapes.tasks.len() >= TASKS || shapes.waiting.is_empty() {
            break;
        }
        let rest = shapes.waiting.len().saturating_sub(PER_TASK);
        let batch = shapes
            .waiting
            .split_off(rest)
            .into_iter()
            .map(|model| Sources::of(model, &meshes))
            .collect::<Vec<_>>();
        shapes.tasks.push(
            AsyncComputeTaskPool::get()
                .spawn(async move { batch.into_iter().flat_map(Sources::lighter).map(|(of, made)| (of, made.map(|mesh| mesh.map(compact)))).collect() }),
        );
    }
}

/// Low has the browser's models, which have lighter versions of their own, and Ultra keeps every detail.
fn used(quality: Quality) -> bool {
    matches!(quality, Quality::Medium | Quality::High)
}

fn level(quality: Quality, distance: f32, now: usize) -> usize {
    if !used(quality) {
        return 0;
    }
    let reach = if quality == Quality::High { 1.6 } else { 1.0 };
    LEVELS
        .iter()
        .enumerate()
        .take_while(|(at, (from, _))| {
            let slack = if now > *at { -SLACK } else { SLACK };
            distance > from * reach + slack
        })
        .count()
}

fn choose(
    mut commands: Commands,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    shapes: Res<Shapes>,
    camera: Query<(&GlobalTransform, &Projection), With<Camera3d>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut parts: Query<(Entity, &GlobalTransform, &mut Part, &mut Mesh3d, Option<&Aabb>, Has<Unseen>)>,
    mut room: ResMut<MeshRoom>,
    (mut previous, mut behind): (Local<Option<(Vec3, f32)>>, Local<bool>),
) {
    let Ok((eye, shrinking)) = camera.single().map(|(at, lens)| (at.translation(), shrinking(lens))) else {
        return;
    };
    let still = previous.is_some_and(|(before, lens)| before.distance_squared(eye) < 9.0 && (lens - shrinking).abs() < 0.02);
    // New parts and new shapes both change `Shapes`.
    if still && !quality.is_changed() && !shapes.is_changed() && !*behind {
        return;
    }
    *previous = Some((eye, shrinking));
    *behind = false;
    const NONE: &Lighter = &[const { None }; LEVELS.len()];
    for (entity, at, mut part, mut mesh, bounds, unseen) in &mut parts {
        let ready = shapes.ready.get(&part.of);
        if ready.is_none() && !unseen {
            continue;
        }
        // (a stretch of wall has its origin far from where it stands)
        let middle = if part.of.0.is_none() {
            bounds.map_or(Vec3::ZERO, |bounds| bounds.center.into())
        } else {
            Vec3::ZERO
        };
        let distance = at.transform_point(middle).distance(eye) * shrinking;
        let wanted = if graphics.full_building_detail { 0 } else { level(*quality, distance, part.level) };
        // Nobody misses what is far off for a moment. Nearby the full mesh stands there until there is a lighter one, as
        // it does where no lighter ones are made.
        if ready.is_none() && (part.own || wanted >= FAR_OFF) && wanted > 0 {
            continue;
        }
        let lighter = ready.unwrap_or(NONE);
        if wanted == part.level && !unseen {
            continue;
        }
        // Something else changed the mesh meanwhile: leave it alone.
        let shown = part.level.checked_sub(1).map_or(Some(&part.full), |at| lighter[at].as_ref());
        if shown.is_some_and(|shown| *shown != mesh.0) && mesh.0 != part.full {
            continue;
        }
        // Without a mesh for this level the one before it serves.
        let lighter = lighter[..wanted].iter().rev().find_map(Option::as_ref);
        let next = lighter.unwrap_or(&part.full).clone();
        // (from the full one others may still have to be made)
        let usage = lighter.map_or(RenderAssetUsages::default(), |_| RenderAssetUsages::RENDER_WORLD);
        if !room.bring(&mut meshes, &next, usage) {
            *behind = true;
            continue;
        }
        part.level = if ready.is_some() { wanted } else { 0 };
        if unseen {
            commands.entity(entity).remove::<Unseen>();
        }
        if mesh.0 != next {
            mesh.0 = next;
        }
    }
}

/// The meshes of a model of which only the shapes for far off are needed.
pub(crate) struct FarSources(Sources);

impl FarSources {
    /// `parts`: each mesh, where it is in the model, whether both its sides show, and whether it is a window.
    pub(crate) fn of(parts: impl Iterator<Item = (Handle<Mesh>, Affine3A, bool, bool)>, meshes: &Assets<Mesh>) -> Self {
        let pieces = parts
            .map(|(mesh, place, two_sided, window)| Piece { mesh, place, two_sided, whole: false, window })
            .collect();
        // (without a name of its own it is looked at less closely, which is all it needs)
        Self(Sources::of(Model { id: None, pieces }, meshes))
    }

    /// The last [`FAR_SHAPES`] shapes of every mesh, or each time the full one where that is light already.
    pub(crate) fn shapes(mut self, lighter: bool) -> HashMap<AssetId<Mesh>, [Mesh; FAR_SHAPES]> {
        if lighter {
            self.0.look();
        }
        let shapes = |source: &Source| {
            let mut made = if lighter { source.lighter() } else { [const { None }; LEVELS.len()] };
            let mut last = source.mesh.clone();
            let mut all = made.iter_mut().map(|made| {
                last = made.take().unwrap_or_else(|| last.clone());
                last.clone()
            });
            all.nth(LEVELS.len() - FAR_SHAPES - 1);
            std::array::from_fn(|_| all.next().expect("there is one for each distance"))
        };
        self.0.meshes.iter().map(|(id, source)| (*id, shapes(source))).collect()
    }
}

/// The meshes of a model.
struct Sources {
    id: Option<AssetId<WorldAsset>>,
    meshes: HashMap<AssetId<Mesh>, Source>,
    pieces: Vec<Piece>,
}

impl Sources {
    fn of(model: Model, meshes: &Assets<Mesh>) -> Self {
        let mut sources = HashMap::new();
        for piece in &model.pieces {
            if let Some(source) = meshes.get(&piece.mesh).and_then(Source::of) {
                sources.entry(piece.mesh.id()).or_insert(source).window |= piece.window;
            }
        }
        Self {
            id: model.id,
            meshes: sources,
            pieces: model.pieces,
        }
    }

    fn lighter(mut self) -> Made {
        self.look();
        let ids: HashSet<_> = self.pieces.iter().map(|piece| piece.mesh.id()).collect();
        let lighter = |id| self.meshes.get(&id).map_or([const { None }; LEVELS.len()], Source::lighter);
        ids.into_iter().map(|id| ((self.id, id), lighter(id))).collect()
    }

    /// Finds the faces that somebody outside can see.
    fn look(&mut self) {
        let shown: Vec<_> = self
            .pieces
            .iter()
            .filter(|piece| self.meshes.contains_key(&piece.mesh.id()))
            .collect();
        let surfaces: Vec<_> = shown
            .iter()
            .map(|piece| {
                let source = &self.meshes[&piece.mesh.id()];
                outside::Surface {
                    corners: &source.positions,
                    triangles: &source.triangles,
                    place: piece.place,
                    two_sided: piece.two_sided,
                }
            })
            .collect();
        // (a mesh may stand in more than one place)
        let pixel = if self.id.is_some() { FINE } else { COARSE };
        let mut seen: HashMap<AssetId<Mesh>, Vec<bool>> = HashMap::new();
        for (piece, of_piece) in shown.iter().zip(outside::seen(&surfaces, pixel)) {
            let all = seen.entry(piece.mesh.id()).or_insert_with(|| vec![false; of_piece.len()]);
            for (all, one) in all.iter_mut().zip(of_piece) {
                *all |= one || piece.whole;
            }
        }
        for (id, seen) in seen {
            self.meshes.get_mut(&id).expect("it was drawn").seen = seen;
        }
    }
}

/// The mesh with the corners of each piece that lie within `reach` of one another made one.
pub(crate) fn coarser(mesh: &Mesh, reach: f32) -> Option<Mesh> {
    let source = Source::of(mesh)?;
    let (spot, pieces) = source.pieces();
    let (corners, triangles) = source.merged(&spot, &pieces, reach);
    (!triangles.is_empty()).then(|| source.build(&corners, triangles))?
}

/// A plant whose leaves are bent cards of many triangles, with each card flat: two triangles. Its stems are left out.
pub(crate) fn flat_leaves(mesh: &Mesh) -> Option<Mesh> {
    let source = Source::of(mesh)?;
    let triangles = source.cards()?;
    (!triangles.is_empty()).then(|| source.build(&source.positions, triangles))?
}

/// Which faces of a piece stay far off, by the way that they look.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kept {
    All,
    Side(Vec3),
    Broad(Vec3),
    Nothing,
}

impl Kept {
    /// (How thick a piece is, is measured around the line between its farthest corners. That is rather too much than too
    /// little for a slender one, so nothing goes too soon.)
    fn of(corners: &[Vec3], largest: Vec3, least: f32) -> Self {
        let farthest = |from: Vec3| {
            let far = |at: &&Vec3| at.distance_squared(from);
            corners.iter().max_by(|a, b| far(a).total_cmp(&far(b))).copied().unwrap_or(from)
        };
        let one = farthest(corners.first().copied().unwrap_or_default());
        let along = farthest(one) - one;
        if along.length() < least {
            return Self::Nothing;
        }
        let along = along.normalize_or_zero();
        let aside = corners.iter().map(|at| (*at - one).reject_from(along)).fold(Vec3::ZERO, |widest, at| {
            if at.length_squared() > widest.length_squared() { at } else { widest }
        });
        let across = aside.normalize_or_zero();
        let wide = |way: Vec3| {
            let (low, high) = corners.iter().map(|at| at.dot(way)).fold((f32::MAX, f32::MIN), |(low, high), at| (low.min(at), high.max(at)));
            high - low
        };
        let up = along.cross(across);
        let (one, other) = (wide(across), wide(up));
        if one.max(other) < least {
            Self::Side(largest.normalize_or_zero())
        } else if one.min(other) < least {
            Self::Broad(if one < other { across } else { up })
        } else {
            Self::All
        }
    }
}

/// What a lighter mesh is made from.
struct Source {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    /// Which of them somebody outside can see.
    seen: Vec<bool>,
    window: bool,
    mesh: Mesh,
}

impl Source {
    fn of(mesh: &Mesh) -> Option<Self> {
        let floats = |name| {
            mesh.try_attribute(name)
                .ok()?
                .as_float3()
                .map(|all| all.iter().copied().map(Vec3::from_array).collect::<Vec<_>>())
        };
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
            return None;
        }
        let positions = floats(Mesh::ATTRIBUTE_POSITION)?;
        // (without indices each three vertices are a triangle)
        let triangles = mesh
            .try_indices()
            .map_or_else(|_| (0..positions.len() as u32).collect(), |indices| indices.iter().map(|index| index as u32).collect::<Vec<_>>())
            .as_chunks::<3>()
            .0
            .to_vec();
        Some(Self {
            positions,
            normals: floats(Mesh::ATTRIBUTE_NORMAL)?,
            seen: vec![true; triangles.len()],
            window: false,
            triangles,
            mesh: mesh.clone(),
        })
    }

    fn lighter(&self) -> [Option<Mesh>; LEVELS.len()] {
        let mut before = self.triangles.len();
        if before < LEAST && self.seen.iter().all(|seen| *seen) {
            return [const { None }; LEVELS.len()];
        }
        let (spot, pieces) = self.pieces();
        let leaves = self.leaves(&pieces);
        std::array::from_fn(|at| {
            let (corners, mut triangles) = if leaves && at >= FEWER_LEAVES_FROM {
                self.thinned(&spot, &pieces, at + 2 - FEWER_LEAVES_FROM)
            } else {
                self.merged(&spot, &pieces, LEVELS[at].1)
            };
            if at >= NOTHING_FINE_FROM && !leaves && !self.window {
                self.leave_out_fine(&spot, &pieces, LEVELS[at].1, &corners, &mut triangles);
            }
            // A mesh cannot be empty.
            if triangles.is_empty() {
                triangles.extend(self.triangles.first());
            }
            // Only where it pays.
            if triangles.is_empty() || triangles.len() * 10 > before * 9 {
                return None;
            }
            before = triangles.len();
            self.build(&corners, triangles)
        })
    }

    /// Whether this is a mass of leaves: a great many small pieces of a few triangles each.
    fn leaves(&self, pieces: &[Vec<usize>]) -> bool {
        const MANY: usize = 64;
        pieces.len() >= MANY && self.triangles.len() <= pieces.len() * 4
    }

    /// Two triangles for each piece, between the four corners it has on its picture.
    fn cards(&self) -> Option<Vec<[u32; 3]>> {
        const STEM: usize = 100;
        let VertexAttributeValues::Float32x2(uv) = self.mesh.try_attribute(Mesh::ATTRIBUTE_UV_0).ok()? else {
            return None;
        };
        let (spot, pieces) = self.pieces();
        let mut piece_of = vec![0; pieces.iter().map(Vec::len).sum()];
        for (piece, places) in pieces.iter().enumerate() {
            places.iter().for_each(|at| piece_of[*at] = piece);
        }
        let mut size = vec![0; pieces.len()];
        for [a, ..] in &self.triangles {
            size[piece_of[spot[*a as usize]]] += 1;
        }
        // The vertex furthest towards each corner of the picture.
        let mut corners = vec![[(f32::MIN, 0_u32); 4]; pieces.len()];
        for (vertex, [u, v]) in uv.iter().enumerate() {
            let best = &mut corners[piece_of[spot[vertex]]];
            for (best, far) in best.iter_mut().zip([-u - v, u - v, u + v, v - u]) {
                if far > best.0 {
                    *best = (far, vertex as u32);
                }
            }
        }
        let mut order: Vec<_> = corners.iter().zip(size).filter(|(_, size)| *size > 0 && *size <= STEM).map(|(at, _)| at.map(|c| c.1)).collect();
        order.sort_unstable();
        let place = |vertex: u32| self.positions[vertex as usize];
        Some(
            order
                .into_iter()
                .flat_map(|[a, b, c, d]| [[a, b, c], [a, c, d]])
                .filter_map(|[a, b, c]| {
                    let face = (place(b) - place(a)).cross(place(c) - place(a));
                    (face.length_squared() > 1e-10)
                        .then(|| if face.dot(self.normals[a as usize]) < 0.0 { [a, c, b] } else { [a, b, c] })
                })
                .collect(),
        )
    }

    /// One in `step`² of the pieces, each `step` times as large, so together they cover as much.
    fn thinned(&self, spot: &[usize], pieces: &[Vec<usize>], step: usize) -> (Vec<Vec3>, Vec<[u32; 3]>) {
        let mut places = vec![Vec3::ZERO; pieces.iter().map(Vec::len).sum()];
        for (vertex, at) in spot.iter().zip(&self.positions) {
            places[*vertex] = *at;
        }
        let mut order: Vec<_> = pieces.iter().collect();
        order.sort_by_key(|piece| piece.iter().min());
        let mut kept = vec![false; places.len()];
        for piece in order.into_iter().step_by(step * step) {
            let middle = piece.iter().map(|at| places[*at]).sum::<Vec3>() / piece.len() as f32;
            for at in piece {
                kept[*at] = true;
                places[*at] = middle + (places[*at] - middle) * step as f32;
            }
        }
        let triangles = self.in_sight().filter(|triangle| kept[spot[triangle[0] as usize]]).collect();
        (spot.iter().map(|at| places[*at]).collect(), triangles)
    }

    /// Leaves out the pieces that are smaller than `least`, from corner to corner. Of one that is only longer than that the side with the largest
    /// face stays, and of a board its two broad sides. `moved`: where the corners are now. (A strip along a cut edge may
    /// be the whole edge by then, so how a face looked before says nothing.)
    fn leave_out_fine(
        &self,
        spot: &[usize],
        pieces: &[Vec<usize>],
        least: f32,
        moved: &[Vec3],
        triangles: &mut Vec<[u32; 3]>,
    ) {
        let count = pieces.iter().map(Vec::len).sum();
        let mut places = vec![Vec3::ZERO; count];
        for (vertex, at) in spot.iter().zip(&self.positions) {
            places[*vertex] = *at;
        }
        let mut piece_of = vec![0; count];
        for (piece, corners) in pieces.iter().enumerate() {
            corners.iter().for_each(|at| piece_of[*at] = piece);
        }
        // Twice its area, along its normal.
        let face = |corners: &[Vec3], triangle: [u32; 3]| {
            let [a, b, c] = triangle.map(|vertex| corners[vertex as usize]);
            (b - a).cross(c - a)
        };
        let mut largest = vec![Vec3::ZERO; pieces.len()];
        for triangle in self.in_sight() {
            let (face, largest) = (face(&self.positions, triangle), &mut largest[piece_of[spot[triangle[0] as usize]]]);
            if face.length_squared() > largest.length_squared() {
                *largest = face;
            }
        }
        let kept: Vec<Kept> = pieces
            .iter()
            .zip(&largest)
            .map(|(corners, largest)| Kept::of(&corners.iter().map(|at| places[*at]).collect::<Vec<_>>(), *largest, least))
            .collect();
        triangles.retain(|triangle| {
            let towards = |way: Vec3| face(moved, *triangle).normalize_or_zero().dot(way);
            match kept[piece_of[spot[triangle[0] as usize]]] {
                Kept::All => true,
                Kept::Side(way) => towards(way) > 0.7,
                Kept::Broad(way) => towards(way).abs() > 0.5,
                Kept::Nothing => false,
            }
        });
    }

    fn in_sight(&self) -> impl Iterator<Item = [u32; 3]> {
        self.triangles.iter().zip(&self.seen).filter_map(|(triangle, seen)| seen.then_some(*triangle))
    }

    /// For each vertex the number of its place, as one corner has a vertex for each of its sides, and the places of each
    /// separate piece.
    fn pieces(&self) -> (Vec<usize>, Vec<Vec<usize>>) {
        let mut known = HashMap::new();
        let spot = self
            .positions
            .iter()
            .map(|at| {
                let next = known.len();
                *known.entry((*at * 5000.0).round().as_ivec3()).or_insert(next)
            })
            .collect::<Vec<_>>();
        let mut up: Vec<usize> = (0..known.len()).collect();
        fn root(up: &mut [usize], mut at: usize) -> usize {
            while up[at] != at {
                up[at] = up[up[at]];
                at = up[at];
            }
            at
        }
        for [a, b, c] in &self.triangles {
            let first = root(&mut up, spot[*a as usize]);
            for other in [b, c] {
                let other = root(&mut up, spot[*other as usize]);
                up[other] = first;
            }
        }
        let mut pieces: HashMap<usize, Vec<usize>> = HashMap::new();
        for at in 0..up.len() {
            pieces.entry(root(&mut up, at)).or_default().push(at);
        }
        (spot, pieces.into_values().collect())
    }

    /// The new place of every vertex, and the triangles that are still triangles.
    fn merged(&self, spot: &[usize], pieces: &[Vec<usize>], reach: f32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
        let count = pieces.iter().map(Vec::len).sum();
        let mut places = vec![Vec3::ZERO; count];
        // The sides that meet there.
        let mut sides: Vec<Vec<Vec3>> = vec![Vec::new(); count];
        for ((vertex, at), normal) in spot.iter().zip(&self.positions).zip(&self.normals) {
            places[*vertex] = *at;
            if !sides[*vertex].iter().any(|side| side.dot(*normal) > 0.99) {
                sides[*vertex].push(*normal);
            }
        }
        let mut corner = vec![usize::MAX; count];
        let mut moved = places.clone();
        for piece in pieces {
            let middle = piece.iter().map(|at| places[*at]).sum::<Vec3>() / piece.len() as f32;
            // From the outside in, so a piece keeps its size.
            let mut order = piece.clone();
            order.sort_by(|a, b| {
                let far = |at: usize| places[at].distance_squared(middle);
                far(*b).total_cmp(&far(*a)).then(a.cmp(b))
            });
            for at in 0..order.len() {
                let first = order[at];
                if corner[first] != usize::MAX {
                    continue;
                }
                let (mut sum, mut near) = (Vec3::ZERO, 0.0);
                let mut met: Vec<Vec3> = Vec::new();
                for other in &order[at..] {
                    if corner[*other] == usize::MAX
                        && places[*other].distance_squared(places[first]) < reach * reach
                        // The top of a slab must not sink to its foot.
                        && !sides[*other].iter().any(|side| met.iter().any(|met| met.dot(*side) < -0.5))
                    {
                        corner[*other] = first;
                        met.extend(&sides[*other]);
                        sum += places[*other];
                        near += 1.0;
                    }
                }
                moved[first] = sum / near;
            }
        }
        let mut seen = HashSet::new();
        let triangles = self
            .in_sight()
            .filter(|triangle| {
                let [a, b, c] = triangle.map(|vertex| corner[spot[vertex as usize]]);
                if a == b || b == c || a == c {
                    return false;
                }
                // The same triangle again, whichever corner it starts with; its back is another.
                let least = a.min(b).min(c);
                seen.insert(if a == least {
                    [a, b, c]
                } else if b == least {
                    [b, c, a]
                } else {
                    [c, a, b]
                })
            })
            .collect();
        let corners = spot.iter().map(|at| moved[corner[*at]]).collect();
        (corners, triangles)
    }

    /// Only the vertices still in use, one for all that are the same to the eye.
    fn build(&self, corners: &[Vec3], mut triangles: Vec<[u32; 3]>) -> Option<Mesh> {
        let shade = self
            .mesh
            .try_attribute(Mesh::ATTRIBUTE_UV_0)
            .ok()
            .and_then(|uv| match uv {
                VertexAttributeValues::Float32x2(uv) => Some(uv),
                _ => None,
            });
        let mut kept: Vec<usize> = Vec::new();
        let mut at_corner: HashMap<[u32; 3], Vec<u32>> = HashMap::new();
        for vertex in triangles.iter_mut().flatten() {
            let old = *vertex as usize;
            let same = at_corner.entry(corners[old].to_array().map(f32::to_bits)).or_default();
            let found = same.iter().copied().find(|new| {
                let other = kept[*new as usize];
                self.normals[old].dot(self.normals[other]) > 0.97
                    && shade.is_none_or(|uv| Vec2::from(uv[old]).distance_squared(Vec2::from(uv[other])) < 0.01)
            });
            *vertex = found.unwrap_or_else(|| {
                kept.push(old);
                same.push(kept.len() as u32 - 1);
                kept.len() as u32 - 1
            });
        }
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
        for (attribute, values) in self.mesh.try_attributes().ok()? {
            let values = if attribute.id == Mesh::ATTRIBUTE_POSITION.id {
                VertexAttributeValues::Float32x3(kept.iter().map(|at| corners[*at].to_array()).collect())
            } else {
                picked(values, &kept)?
            };
            mesh.insert_attribute(*attribute, values);
        }
        let flat = triangles.into_flattened();
        mesh.insert_indices(if kept.len() <= usize::from(u16::MAX) {
            Indices::U16(flat.into_iter().map(|index| index as u16).collect())
        } else {
            Indices::U32(flat)
        });
        Some(mesh)
    }
}

fn picked(values: &VertexAttributeValues, kept: &[usize]) -> Option<VertexAttributeValues> {
    fn pick<T: Copy>(all: &[T], kept: &[usize]) -> Vec<T> {
        kept.iter().map(|at| all[*at]).collect()
    }
    use VertexAttributeValues::{Float32x2, Float32x3, Float32x4, Unorm8x4, Unorm16x4};
    Some(match values {
        Float32x2(all) => Float32x2(pick(all, kept)),
        Float32x3(all) => Float32x3(pick(all, kept)),
        Float32x4(all) => Float32x4(pick(all, kept)),
        Unorm8x4(all) => Unorm8x4(pick(all, kept)),
        Unorm16x4(all) => Unorm16x4(pick(all, kept)),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box with every edge cut off, flat shaded.
    fn beam(half: Vec3, bevel: f32, at: Vec3) -> Vec<[Vec3; 3]> {
        let mut faces: Vec<Vec<Vec3>> = Vec::new();
        for axis in 0..3 {
            for side in [-1.0, 1.0] {
                let corner = |u: f32, v: f32| {
                    let mut p = Vec3::ZERO;
                    p[axis] = half[axis] * side;
                    p[(axis + 1) % 3] = (half[(axis + 1) % 3] - bevel) * u;
                    p[(axis + 2) % 3] = (half[(axis + 2) % 3] - bevel) * v;
                    p
                };
                let mut face = vec![corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
                if side < 0.0 {
                    face.reverse();
                }
                faces.push(face);
            }
        }
        // The strips along the twelve edges and the eight cut corners.
        let point = |signs: Vec3, axis: usize| {
            let mut p = signs * (half - bevel);
            p[axis] = signs[axis] * half[axis];
            p
        };
        for axis in 0..3 {
            let (b, c) = ((axis + 1) % 3, (axis + 2) % 3);
            for (sb, sc) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
                let mut low = Vec3::ZERO;
                (low[axis], low[b], low[c]) = (-1.0, sb, sc);
                let mut high = low;
                high[axis] = 1.0;
                let mut strip = vec![point(low, b), point(high, b), point(high, c), point(low, c)];
                if (strip[1] - strip[0]).cross(strip[2] - strip[0]).dot(low + high) < 0.0 {
                    strip.reverse();
                }
                faces.push(strip);
            }
        }
        for signs in 0..8 {
            let signs = Vec3::new(
                if signs & 1 == 0 { -1.0 } else { 1.0 },
                if signs & 2 == 0 { -1.0 } else { 1.0 },
                if signs & 4 == 0 { -1.0 } else { 1.0 },
            );
            let mut cut = vec![point(signs, 0), point(signs, 1), point(signs, 2)];
            if (cut[1] - cut[0]).cross(cut[2] - cut[0]).dot(signs) < 0.0 {
                cut.reverse();
            }
            faces.push(cut);
        }
        faces
            .iter()
            .flat_map(|face| (1..face.len() - 1).map(|i| [face[0] + at, face[i] + at, face[i + 1] + at]))
            .collect()
    }

    fn mesh(triangles: &[[Vec3; 3]]) -> Mesh {
        let normals = triangles
            .iter()
            .flat_map(|[a, b, c]| [(b - a).cross(c - a).normalize().to_array(); 3])
            .collect::<Vec<_>>();
        let count = triangles.len() as u32 * 3;
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(
                Mesh::ATTRIBUTE_POSITION,
                triangles.iter().flatten().map(|at| at.to_array()).collect::<Vec<_>>(),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0_f32, 0.0]; count as usize])
            .with_inserted_indices(Indices::U32((0..count).collect()))
    }

    #[test]
    fn a_bevelled_beam_becomes_a_plain_box() {
        // Two beams that nearly touch: they stay two.
        let half = Vec3::new(1.0, 0.15, 0.15);
        let mut all = beam(half, 0.02, Vec3::ZERO);
        all.extend(beam(half, 0.02, Vec3::Y * 0.31));
        assert_eq!(all.len(), 88);
        let source = Source::of(&mesh(&all)).unwrap();
        let light = source.lighter()[0].take().unwrap();
        assert_eq!(light.indices().unwrap().len(), 2 * 12 * 3);
        assert_eq!(light.count_vertices(), 2 * 24);
        let positions = light.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
        let normals = light.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap().as_float3().unwrap();
        let indices = light.indices().unwrap().iter().collect::<Vec<_>>();
        for [a, b, c] in indices.as_chunks::<3>().0 {
            let [p, q, r] = [a, b, c].map(|at| Vec3::from(positions[*at]));
            let flat = (q - p).cross(r - p).normalize();
            assert!(flat.dot(Vec3::from(normals[*a])) > 0.99);
        }
        let low = positions.iter().map(|at| Vec3::from(*at)).reduce(Vec3::min).unwrap();
        assert!(low.distance(-half) < 0.03);
    }

    #[test]
    fn a_thin_slab_keeps_its_height() {
        let half = Vec3::new(2.0, 0.03, 1.0);
        let all = beam(half, 0.005, Vec3::ZERO).repeat(2);
        let source = Source::of(&mesh(&all)).unwrap();
        for light in source.lighter().into_iter().flatten() {
            let positions = light.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
            let top = positions.iter().map(|at| at[1]).fold(f32::MIN, f32::max);
            assert!(top > 0.02, "{top}");
            assert!(light.indices().unwrap().len() < all.len() * 3 / 2);
        }
    }

    #[test]
    fn what_is_finer_than_a_pixel_goes_far_off() {
        let faces = |half: Vec3, window: bool| {
            // (with a wall beside it, as a mesh cannot be empty)
            let mut all = beam(Vec3::splat(3.0), 0.02, Vec3::X * 20.0);
            all.extend(beam(half, 0.01, Vec3::ZERO));
            let source = Source { window, ..Source::of(&mesh(&all)).unwrap() };
            // (where a shape is no lighter than the one before it, that one serves)
            let light = source.lighter().into_iter().take(NOTHING_FINE_FROM + 1).flatten().last();
            light.unwrap().indices().unwrap().len() / 3 - 12
        };
        let [stone, beam] = [Vec3::splat(0.06), Vec3::new(1.5, 0.03, 0.04)];
        let [board, chest] = [Vec3::new(1.5, 0.05, 1.0), Vec3::new(1.5, 0.5, 1.0)];
        assert_eq!([stone, board, chest].map(|half| faces(half, false)), [0, 4, 12]);
        // (one side of it, and the cut edges that look the same way)
        assert!((2..=4).contains(&faces(beam, false)), "a beam neither goes nor stays whole");
        assert!(faces(stone, true) > 0, "a window stays, however small");
    }

    #[test]
    fn a_part_far_off_gets_its_lighter_mesh_and_back() {
        AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        app.add_plugins(AssetPlugin::default())
            .init_asset::<Mesh>()
            .init_asset::<BuildingMaterial>()
            .insert_resource(Quality::Medium)
            .insert_resource(Graphics {
                full_building_detail: false,
                software: false,
            })
            .init_resource::<Shapes>()
            .insert_resource(MeshRoom::plenty())
            .add_systems(Update, (adopt, make, choose).chain());
        let full = app
            .world_mut()
            .resource_mut::<Assets<Mesh>>()
            .add(mesh(&beam(Vec3::splat(0.5), 0.02, Vec3::ZERO).repeat(2)));
        let camera = app
            .world_mut()
            .spawn((Camera3d::default(), GlobalTransform::from_xyz(0.0, 0.0, 300.0)))
            .id();
        let house = app.world_mut().spawn(BuildingShell::at(Vec2::ZERO)).id();
        let part = app
            .world_mut()
            .spawn((
                Mesh3d(full.clone()),
                MeshMaterial3d::<BuildingMaterial>::default(),
                GlobalTransform::default(),
                ChildOf(house),
            ))
            .id();
        let shown = |app: &App| app.world().get::<Mesh3d>(part).unwrap().0.clone();
        for _ in 0..500 {
            app.update();
            if shown(&app) != full {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_ne!(shown(&app), full);
        *app.world_mut().get_mut::<GlobalTransform>(camera).unwrap() = GlobalTransform::from_xyz(0.0, 0.0, 20.0);
        app.update();
        assert_eq!(shown(&app), full);
    }

    #[test]
    fn a_wall_far_off_stays_off_the_graphics_card_until_somebody_comes_near() {
        AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        app.add_plugins(AssetPlugin::default())
            .init_asset::<Mesh>()
            .init_asset::<BuildingMaterial>()
            .insert_resource(Quality::Medium)
            .insert_resource(Graphics {
                full_building_detail: false,
                software: false,
            })
            .init_resource::<Shapes>()
            .insert_resource(MeshRoom::plenty())
            .add_observer(forget)
            .add_systems(Update, (adopt, make, choose).chain());
        let full = app
            .world_mut()
            .resource_mut::<Assets<Mesh>>()
            .add(kept(mesh(&beam(Vec3::splat(0.5), 0.02, Vec3::ZERO).repeat(2))));
        let camera = app
            .world_mut()
            .spawn((Camera3d::default(), GlobalTransform::from_xyz(0.0, 0.0, 300.0)))
            .id();
        let village = app.world_mut().spawn_empty().id();
        let wall = app
            .world_mut()
            .spawn((
                Mesh3d(full.clone()),
                MeshMaterial3d::<BuildingMaterial>::default(),
                GlobalTransform::default(),
                LighterFarOff(1),
                Unseen,
                ChildOf(village),
            ))
            .id();
        let on_card = |app: &App, mesh: &Handle<Mesh>| {
            let mesh = app.world().resource::<Assets<Mesh>>().get(mesh).unwrap();
            mesh.asset_usage.contains(RenderAssetUsages::RENDER_WORLD)
        };
        let shown = |app: &App| app.world().get::<Mesh3d>(wall).unwrap().0.clone();
        for _ in 0..500 {
            app.update();
            if !app.world().entity(wall).contains::<Unseen>() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(!app.world().entity(wall).contains::<Unseen>());
        assert_ne!(shown(&app), full);
        assert!(on_card(&app, &shown(&app)) && !on_card(&app, &full));
        *app.world_mut().get_mut::<GlobalTransform>(camera).unwrap() = GlobalTransform::from_xyz(0.0, 0.0, 20.0);
        app.update();
        assert_eq!(shown(&app), full);
        assert!(on_card(&app, &full));
        // Pulled down, it leaves nothing behind.
        app.world_mut().despawn(wall);
        let shapes = app.world().resource::<Shapes>();
        assert!(shapes.ready.is_empty() && shapes.asked.is_empty());
    }

    #[test]
    fn a_wide_lens_makes_things_smaller_and_a_long_one_larger() {
        let through = |fov: f32| {
            shrinking(&Projection::Perspective(PerspectiveProjection { fov: fov.to_radians(), ..default() }))
        };
        assert!((through(45.0) - 1.0).abs() < 0.001);
        assert_eq!(level(Quality::Medium, 60.0 * through(45.0), 0), 0);
        assert_eq!(level(Quality::Medium, 60.0 * through(69.0), 0), 1, "on foot");
        assert_eq!(level(Quality::Medium, 100.0 * through(22.0), 0), 0, "in a photograph from afar");
    }

    #[test]
    fn further_off_is_lighter_and_does_not_flicker() {
        assert_eq!(level(Quality::Medium, 30.0, 0), 0);
        assert_eq!(level(Quality::Medium, 100.0, 0), 1);
        assert_eq!(level(Quality::Medium, 200.0, 0), 2);
        assert_eq!(level(Quality::Medium, 300.0, 0), 3);
        assert_eq!(level(Quality::Medium, 600.0, 0), 4);
        assert_eq!(level(Quality::Medium, 900.0, 0), 5);
        for (now, distance) in [(0, 71.0), (1, 69.0), (1, 126.0), (2, 124.0)] {
            assert_eq!(level(Quality::Medium, distance, now), now);
        }
        assert_eq!(level(Quality::High, 100.0, 0), 0);
        assert_eq!(level(Quality::Ultra, 300.0, 0), 0);
        assert_eq!(level(Quality::Low, 300.0, 0), 0);
    }
}
