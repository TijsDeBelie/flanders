//! The land round the other villages and the royal city, shaped as their own worlds shape it
//! (`refreshTerrain` in web/src/main.ts).
//!
//! The ground far from the player is a coarse grid in tiles of 320 units. Where another village
//! stands, such a tile gives way to a cell as fine as the player's own ground. A point belongs to
//! the village nearest to it, so two neighbours never pull at the same ground; the royal city has
//! its part of the world to itself.

use std::collections::{BTreeMap, HashSet};

use super::*;

/// A cell's side in steps and in units: one tile of the coarse ground.
const CELL: usize = 4 * TILE;
pub(crate) const CELL_SIZE: f32 = CELL as f32 * STEP;
/// Samples past a cell's edges, so that slopes and rivers run on across them.
const MARGIN: usize = 3;
const SIDE: usize = CELL + 1 + 2 * MARGIN;
/// The cells the player's own fine ground takes, each way.
const INNER: i32 = ((GRID - 1) / CELL) as i32;

/// A tile of the coarse ground or its water, by its cell.
#[derive(Component)]
pub(crate) struct CoarseTile(pub IVec2);

/// Another village on the map, or the royal city.
#[derive(Clone)]
pub(crate) struct Owner {
    pub world: World,
    /// Whether all it touches is its own, whoever is nearer (the great cities).
    pub alone: bool,
}

impl Owner {
    pub(crate) fn centre(&self) -> Vec2 {
        Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32)
    }
}

/// The heights and colours of a cell, with its margin.
pub(super) struct Fine {
    heights: Vec<f32>,
    colors: Vec<[f32; 4]>,
}

/// The finished ground of one cell.
pub(crate) struct LandCell {
    pub key: IVec2,
    /// Changes whenever the look of the cell does.
    pub stamp: u64,
    fine: Arc<Fine>,
    /// And whether it is a hill that somebody raised.
    ground: Vec<(Mesh, bool)>,
    water: Vec<Mesh>,
}

/// Ground this much above the land as it was casts a shadow. Without one a low sun shone right through the mound of the
/// royal city, on the walls and banks behind it.
const RAISED: f32 = 5.0;

impl LandCell {
    /// How much its meshes bring to the graphics card, in bytes.
    pub(crate) fn weight(&self) -> usize {
        self.ground.iter().map(|(mesh, _)| mesh).chain(&self.water).map(crate::mesh_memory::weight).sum()
    }

    pub(crate) fn spawn(
        self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        ground: &Handle<GroundMaterial>,
        water: &Handle<crate::water::WaterMaterial>,
    ) -> Entity {
        commands
            .spawn((Transform::IDENTITY, Visibility::default()))
            .with_children(|cell| {
                for (mesh, raised) in self.ground {
                    let mut tile = cell.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(ground.clone())));
                    if !raised {
                        tile.insert(bevy::light::NotShadowCaster);
                    }
                }
                for mesh in self.water {
                    cell.spawn((
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(water.clone()),
                        bevy::light::NotShadowCaster,
                    ));
                }
            })
            .id()
    }
}

/// A part of the player's fine ground that belongs to a neighbour.
pub(crate) struct Adopted {
    pub(super) first: UVec2,
    pub(super) last: UVec2,
    pub(super) points: Vec<(usize, f32, [f32; 4])>,
}

/// All the land of a group of villages.
#[derive(Default)]
pub(crate) struct Land {
    pub cells: Vec<LandCell>,
    pub adopted: Vec<Adopted>,
    pub channels: Vec<Channel>,
    pub pads: Vec<[f32; 3]>,
    pub centres: Vec<Vec2>,
}

/// What the ground of the scene takes over from the villages round the player
/// (`refresh_foundations` does so).
#[derive(Resource, Default)]
pub(crate) struct LandChanges {
    pub adopted: Vec<Adopted>,
    pub channels: Option<Vec<Channel>>,
    pub pads: Vec<[f32; 3]>,
    pub centres: Vec<Vec2>,
    cells: Vec<(IVec2, Arc<Fine>)>,
    pub horizons: Vec<Box<Ground>>,
}

impl LandChanges {
    pub(crate) fn add_cell(&mut self, cell: &LandCell) {
        self.cells.push((cell.key, cell.fine.clone()));
    }

    pub(super) fn take_cells(&mut self) -> Vec<(IVec2, Arc<Fine>)> {
        std::mem::take(&mut self.cells)
    }
}

/// How far round a building its world shapes the ground (main.ts `refreshTerrain`).
fn shaped(kind: u8, tier: u8) -> f32 {
    match kind {
        38 => 38.0,
        23 => 25.0,
        _ => (game_core::footprint_of(kind, tier) * 1.2 + 10.0).max(16.0),
    }
}

/// Surveys the land of these villages. `lattice` is the corner of the player's ground, `origin`
/// the player's hall. Only the land of the villages that have `changed` is done again, and what is
/// not in `drawn` yet.
pub(crate) fn survey(
    owners: &[Owner],
    changed: &[bool],
    lattice: Vec2,
    origin: Vec2,
    drawn: &[IVec2],
) -> Land {
    let cell_of = |at: Vec2| ((at - lattice) / CELL_SIZE).floor().as_ivec2();
    let inside = |key: IVec2| key.min_element() >= 0 && key.max_element() < INNER;
    let mut touched = BTreeMap::<(i32, i32), Vec<usize>>::new();
    let mut boxes = Vec::new();
    for (index, owner) in owners.iter().enumerate() {
        let mut bounds = (Vec2::INFINITY, Vec2::NEG_INFINITY);
        for (i, b) in owner.world.buildings_flat().chunks_exact(10).enumerate() {
            let kind = owner.world.planned_kind(i as u32).unwrap_or(b[0] as u8);
            let (at, reach) = (Vec2::new(b[2], b[3]), Vec2::splat(shaped(kind, b[1] as u8)));
            bounds = (bounds.0.min(at - reach), bounds.1.max(at + reach));
            let (low, high) = (cell_of(at - reach), cell_of(at + reach));
            for z in low.y..=high.y {
                for x in low.x..=high.x {
                    let owners = touched.entry((x, z)).or_default();
                    if owners.last() != Some(&index) {
                        owners.push(index);
                    }
                }
            }
        }
        boxes.push(bounds);
    }
    for key in drawn {
        touched.entry((key.x, key.y)).or_default();
    }
    let keys: Vec<(IVec2, Vec<usize>)> = touched
        .into_iter()
        .map(|((x, z), owners)| (IVec2::new(x, z), owners))
        .filter(|(key, _)| !inside(*key))
        .collect();
    let fine: HashSet<IVec2> = keys.iter().map(|(key, _)| *key).collect();
    // (a cell that comes new changes the edge of those beside it; one that nobody touches any more waits until all is done again)
    let drawn: HashSet<IVec2> = drawn.iter().copied().collect();
    let new = |key: IVec2| fine.contains(&key) && !drawn.contains(&key);
    let all = changed.iter().all(|changed| *changed);
    let keys: Vec<_> = keys
        .into_iter()
        .filter(|(key, owners)| {
            let beside = [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y];
            all || new(*key)
                || owners.iter().any(|&owner| changed[owner])
                || beside.into_iter().any(|way| new(*key + way))
        })
        .collect();
    let surveyor = Surveyor::new(owners, origin);
    let channels: Vec<Channel> = owners
        .iter()
        .flat_map(|owner| owner.world.channel_surfaces())
        .collect();
    let mut cells = Vec::new();
    std::thread::scope(|scope| {
        let share = keys.len().div_ceil(4).max(1);
        let jobs: Vec<_> = keys
            .chunks(share)
            .map(|keys| {
                // (a world cannot be shared between threads: each has its own copy)
                let (own, fine, channels) = (owners.to_vec(), &fine, &channels);
                scope.spawn(move || {
                    let surveyor = Surveyor::new(&own, origin);
                    keys.iter()
                        .map(|(key, owners)| {
                            let open = |way: IVec2| {
                                let beside = *key + way;
                                !fine.contains(&beside) && !inside(beside)
                            };
                            surveyor.cell(*key, owners, lattice, channels, open)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for job in jobs {
            cells.extend(job.join().expect("a cell of land is surveyed"));
        }
    });
    let adopted = boxes
        .iter()
        .enumerate()
        .filter(|(index, _)| changed[*index])
        .filter_map(|(index, &(low, high))| surveyor.adopt(index, low, high, lattice))
        .collect();
    let edge = lattice + Vec2::splat((GRID - 1) as f32 * STEP);
    Land {
        cells,
        adopted,
        channels: channels
            .into_iter()
            .filter(|([x, z, reach, _], _)| {
                x + reach > lattice.x && z + reach > lattice.y && x - reach < edge.x && z - reach < edge.y
            })
            .collect(),
        pads: owners.iter().flat_map(|owner| building_pads(&owner.world)).collect(),
        centres: surveyor.centres,
    }
}

struct Surveyor<'a> {
    owners: &'a [Owner],
    centres: Vec<Vec2>,
    paints: Vec<(PaintIndex, Vec<f32>)>,
    palette: Palette,
    origin: Vec2,
}

impl<'a> Surveyor<'a> {
    fn new(owners: &'a [Owner], origin: Vec2) -> Self {
        Self {
            owners,
            centres: owners.iter().map(Owner::centre).collect(),
            paints: owners
                .iter()
                .map(|owner| {
                    (PaintIndex::new(&owner.world.paints_flat()), owner.world.scorch_flat())
                })
                .collect(),
            palette: Palette::new(),
            origin,
        }
    }

    /// Whether this ground is this village's: no other, nor the player, is nearer.
    fn owns(&self, index: usize, at: Vec2) -> bool {
        if self.owners[index].alone {
            return true;
        }
        let own = at.distance_squared(self.centres[index]);
        at.distance_squared(self.origin) >= own
            && self.centres.iter().all(|centre| at.distance_squared(*centre) >= own)
    }

    fn cell(
        &self,
        key: IVec2,
        owners: &[usize],
        lattice: Vec2,
        channels: &[Channel],
        open: impl Fn(IVec2) -> bool,
    ) -> LandCell {
        let corner = lattice + key.as_vec2() * CELL_SIZE - Vec2::splat(MARGIN as f32 * STEP);
        let point = |i: usize| corner + Vec2::new((i % SIDE) as f32, (i / SIDE) as f32) * STEP;
        let side = SIDE as u32;
        let natural = self.owners[0]
            .world
            .natural_land_region(corner.x, corner.y, side, side, STEP);
        let land = natural;
        let rivers: Vec<f32> = land.iter().map(|sample| sample[1]).collect();
        let natural: Vec<f32> = land.iter().map(|sample| sample[0]).collect();
        let mut heights = natural.clone();
        let mut whose = vec![None; SIDE * SIDE];
        for &index in owners {
            let own = self.owners[index]
                .world
                .terrain_region(corner.x, corner.y, side, side, STEP);
            for (i, height) in own.into_iter().enumerate() {
                if !self.owns(index, point(i)) {
                    continue;
                }
                // (two of the great cities may both reach into a cell: each brings what it changed)
                if whose[i].is_none() || (height - natural[i]).abs() > 0.01 {
                    heights[i] = height;
                }
                let nearer = |other: usize| point(i).distance_squared(self.centres[index]) < point(i).distance_squared(self.centres[other]);
                if whose[i].is_none_or(nearer) {
                    whose[i] = Some(index);
                }
            }
        }
        // where the coarse ground lies beside it, the edge follows the coarse ground's long steps
        for (way, start, along) in [
            (IVec2::NEG_Y, MARGIN * SIDE + MARGIN, 1),
            (IVec2::Y, (MARGIN + CELL) * SIDE + MARGIN, 1),
            (IVec2::NEG_X, MARGIN * SIDE + MARGIN, SIDE),
            (IVec2::X, MARGIN * SIDE + MARGIN + CELL, SIDE),
        ] {
            if !open(way) {
                continue;
            }
            // (and it goes through the same riverbeds: `Ground::sample`)
            let coarse = |at: usize| {
                if land[at][1] == 0.0 || land[at][1] - land[at][0] > 1.0 {
                    return natural[at];
                }
                let round = std::array::from_fn::<_, 9, _>(|k| land[at + 2 * (k / 3 * SIDE + k % 3) - 2 * SIDE - 2]);
                riverbed(&round).map_or(natural[at], |wet| wet[0])
            };
            for k in 0..=CELL {
                let (from, part) = (start + k / 4 * 4 * along, (k % 4) as f32 / 4.0);
                let next = if part > 0.0 { coarse(from + 4 * along) } else { 0.0 };
                heights[start + k * along] = coarse(from) * (1.0 - part) + next * part;
            }
        }
        let normals: Vec<Vec3> = (0..SIDE * SIDE)
            .map(|i| normal_on(&heights, SIDE, STEP, i % SIDE, i / SIDE))
            .collect();
        let colors: Vec<[f32; 4]> = (0..SIDE * SIDE)
            .map(|i| {
                let (paint, scorch) = &self.paints[whose[i].unwrap_or(0)];
                let scorch: &[f32] = if whose[i].is_some() { scorch } else { &[] };
                let edit = (heights[i] - natural[i]).abs();
                self.palette
                    .color(point(i), heights[i], 1.0 - normals[i].y, edit, paint, scorch)
            })
            .collect();
        let mut stamp = 0xcbf2_9ce4_8422_2325_u64;
        let mut mark = |value: f32| {
            stamp = (stamp ^ u64::from(value.to_bits())).wrapping_mul(0x0100_0000_01b3);
        };
        heights.iter().copied().for_each(&mut mark);
        colors.iter().flatten().copied().for_each(&mut mark);

        let offset = corner - self.origin;
        let rivers = crate::water::Surface::new(SIDE, &rivers);
        let near: Vec<Channel> = if channels.iter().any(|([x, z, reach, _], _)| {
            let away = (Vec2::new(*x, *z) - corner - Vec2::splat(SIDE as f32 * STEP * 0.5)).abs();
            away.max_element() < SIDE as f32 * STEP * 0.5 + reach
        }) {
            channels.to_vec()
        } else {
            Vec::new()
        };
        near.iter()
            .for_each(|(channel, _)| channel.iter().copied().for_each(&mut mark));
        let basins = ChannelSurface::new(&near, corner, STEP, SIDE);
        let mut ground = Vec::new();
        let mut water = Vec::new();
        for z in (MARGIN..MARGIN + CELL).step_by(TILE) {
            for x in (MARGIN..MARGIN + CELL).step_by(TILE) {
                let mut corners = (z..=z + TILE).flat_map(|z| (x..=x + TILE).map(move |x| z * SIDE + x));
                let raised = corners.any(|i| heights[i] - natural[i] > RAISED);
                ground.push((tile(&heights, &normals, &colors, (x, z), offset), raised));
                water.extend(rivers.tile(
                    offset,
                    STEP,
                    &heights,
                    x..x + TILE,
                    z..z + TILE,
                    Some(&basins),
                ));
            }
        }
        let own = MARGIN..MARGIN + CELL;
        water.extend(basins.mesh_within(offset, STEP, SIDE, &heights, own.clone(), own));
        LandCell {
            key,
            stamp,
            fine: Arc::new(Fine { heights, colors }),
            ground,
            water,
        }
    }

    /// The part of the player's fine ground that belongs to this village.
    fn adopt(&self, index: usize, low: Vec2, high: Vec2, lattice: Vec2) -> Option<Adopted> {
        let limit = Vec2::splat((GRID - 1) as f32);
        let (low, high) = ((low - lattice) / STEP, (high - lattice) / STEP);
        if self.owners[index].alone || high.min_element() < 0.0 || (low - limit).max_element() > 0.0 {
            return None;
        }
        let first = low.floor().clamp(Vec2::ZERO, limit).as_uvec2();
        let last = high.ceil().clamp(Vec2::ZERO, limit).as_uvec2();
        let size = last - first + UVec2::ONE;
        let from = lattice + first.as_vec2() * STEP;
        let world = &self.owners[index].world;
        let heights = world.terrain_region(from.x, from.y, size.x, size.y, STEP);
        let natural = world.natural_land_region(from.x, from.y, size.x, size.y, STEP);
        let (paint, scorch) = &self.paints[index];
        let (wide, deep) = (size.x as usize, size.y as usize);
        let mut points = Vec::new();
        for z in 0..deep {
            for x in 0..wide {
                let at = from + Vec2::new(x as f32, z as f32) * STEP;
                if !self.owns(index, at) {
                    continue;
                }
                let i = z * wide + x;
                let height = |x: usize, z: usize| heights[z * wide + x];
                let normal = Vec3::new(
                    height(x.saturating_sub(1), z) - height((x + 1).min(wide - 1), z),
                    STEP * 2.0,
                    height(x, z.saturating_sub(1)) - height(x, (z + 1).min(deep - 1)),
                )
                .normalize();
                let edit = (heights[i] - natural[i][0]).abs();
                let color = self
                    .palette
                    .color(at, heights[i], 1.0 - normal.y, edit, paint, scorch);
                let row = first.y as usize + z;
                points.push((row * GRID + first.x as usize + x, heights[i], color));
            }
        }
        (!points.is_empty()).then_some(Adopted { first, last, points })
    }
}

fn tile(
    heights: &[f32],
    normals: &[Vec3],
    colors: &[[f32; 4]],
    (x0, z0): (usize, usize),
    offset: Vec2,
) -> Mesh {
    let row = TILE + 1;
    let samples = || (0..row * row).map(|i| ((z0 + i / row) * SIDE + x0 + i % row, i));
    let positions: Vec<[f32; 3]> = samples()
        .map(|(at, i)| {
            let flat = offset + Vec2::new((x0 + i % row) as f32, (z0 + i / row) as f32) * STEP;
            [flat.x, heights[at], flat.y]
        })
        .collect();
    let normals: Vec<[f32; 3]> = samples().map(|(at, _)| normals[at].to_array()).collect();
    let colors: Vec<[f32; 4]> = samples().map(|(at, _)| colors[at]).collect();
    let mut indices = Vec::with_capacity(TILE * TILE * 6);
    for z in 0..TILE {
        for x in 0..TILE {
            let at = (z0 + z) * SIDE + x0 + x;
            let nw = (z * row + x) as u16;
            let (ne, sw, se) = (nw + 1, nw + row as u16, nw + row as u16 + 1);
            if follows_falling_diagonal(heights[at], heights[at + SIDE], heights[at + 1], heights[at + SIDE + 1]) {
                indices.extend([nw, sw, se, nw, se, ne]);
            } else {
                indices.extend([nw, sw, ne, sw, se, ne]);
            }
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U16(indices))
}

impl Ground {
    /// The corner the cells of the other villages are counted from.
    pub(crate) fn lattice(&self) -> Vec2 {
        self.corner
    }

    fn cell_at(&self, point: Vec2) -> (IVec2, Vec2) {
        let steps = (point + self.origin - self.corner) / CELL_SIZE;
        let key = steps.floor();
        (key.as_ivec2(), (steps - key) * CELL as f32 + Vec2::splat(MARGIN as f32))
    }

    pub(super) fn height_beside(&self, point: Vec2) -> Option<f32> {
        if self.fine.is_empty() {
            return None;
        }
        let (key, grid) = self.cell_at(point);
        Self::height_in(&self.fine.get(&key)?.heights, SIDE, grid)
    }

    /// Grass on a neighbour's ground, as `grass_sample` finds it on the player's.
    pub(super) fn grass_beside(&self, point: Vec2) -> Option<(f32, Vec3)> {
        let height = self.height_beside(point)?;
        let (key, grid) = self.cell_at(point);
        let fine = self.fine.get(&key)?;
        let (x, z) = (grid.x.round() as usize, grid.y.round() as usize);
        let color = Vec4::from_array(fine.colors[z * SIDE + x]).truncate();
        (height >= 0.9
            && normal_on(&fine.heights, SIDE, STEP, x, z).y > 0.55
            && color.y - color.x.max(color.z) >= 0.015)
            .then_some((height, color))
    }

    /// The heights alone, for work on another thread.
    pub(crate) fn sketch(&self) -> Self {
        Self {
            origin: self.origin,
            corner: self.corner,
            step: self.step,
            heights: self.heights.clone(),
            base_heights: Vec::new(),
            colors: Vec::new(),
            rivers: Vec::new(),
            channels: Vec::new(),
            pads: Vec::new(),
            far: self.far.clone(),
            fine: self.fine.clone(),
            others: Vec::new(),
            other_pads: Vec::new(),
            east: self.east,
            west: self.west,
        }
    }

    /// Lays surveyed land into a sketch.
    pub(crate) fn lay(&mut self, land: &Land) {
        for cell in &land.cells {
            self.fine.insert(cell.key, cell.fine.clone());
        }
        for &(index, height, _) in land.adopted.iter().flat_map(|part| &part.points) {
            self.heights[index] = height;
        }
    }

    /// Whether the fine ground of a neighbour lies here, beyond the player's own.
    pub(crate) fn has_cell(&self, key: IVec2) -> bool {
        self.fine.contains_key(&key)
    }

    /// The coarse ground round the royal city, which goes on where the player's ends.
    pub(crate) fn beyond(world: &World, origin: Vec2, lattice: Vec2) -> Self {
        let centre = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
        let half = ((GRID - 1) / TILE / 2) as i32;
        let first = ((centre - lattice) / CELL_SIZE).round().as_ivec2() - IVec2::splat(half);
        let corner = lattice + first.as_vec2() * CELL_SIZE;
        Self::sample(world, origin, corner, DISTANT_STEP)
    }

    pub(super) fn spawn_beyond(
        &self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        ground: &Handle<GroundMaterial>,
        water: &Handle<crate::water::WaterMaterial>,
        lattice: Vec2,
    ) {
        let first = ((self.corner - lattice) / CELL_SIZE).round().as_ivec2();
        let surface = crate::water::Surface::new(GRID, &self.rivers);
        let (low, high) = coarse_cells();
        for (x, z) in Self::positions() {
            let key = first + IVec2::new((x / TILE) as i32, (z / TILE) as i32);
            if key.cmpge(low).all() && key.cmplt(high).all() {
                continue; // the ground round the player reaches this far
            }
            self.spawn_coarse((x, z), key, None, &surface, commands, meshes, ground, water);
        }
    }

    #[expect(clippy::too_many_arguments)]
    pub(super) fn spawn_coarse(
        &self,
        (x, z): (usize, usize),
        key: IVec2,
        inner: Option<&Ground>,
        surface: &crate::water::Surface,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        ground: &Handle<GroundMaterial>,
        water: &Handle<crate::water::WaterMaterial>,
    ) {
        commands.spawn((
            Mesh3d(meshes.add(self.tile_mesh((x, z), 1, inner))),
            MeshMaterial3d(ground.clone()),
            bevy::light::NotShadowCaster,
            Transform::IDENTITY,
            CoarseTile(key),
        ));
        let sheet = surface.tile(
            self.corner - self.origin,
            self.step,
            &self.heights,
            x..x + TILE,
            z..z + TILE,
            None,
        );
        if let Some(mesh) = sheet {
            commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(water.clone()),
                bevy::light::NotShadowCaster,
                Transform::IDENTITY,
                CoarseTile(key),
            ));
        }
    }

    /// Keeps the camera's focus over ground that is drawn.
    pub(crate) fn keep_in_view(&self, centre: Vec3) -> Vec3 {
        let mut kept = centre;
        let (west, east) = (self.west.unwrap_or(-REACH), self.east.unwrap_or(REACH));
        kept.x = kept.x.clamp(west.min(-REACH), east.max(REACH));
        kept.z = kept.z.clamp(-REACH, REACH);
        if kept.x.abs() > REACH {
            // the March is as wide as the old land, and so is the sea round the Holy Isle
            kept.z = kept.z.clamp(-MARCH - self.origin.y, MARCH - self.origin.y);
        }
        kept
    }
}

/// Half the depth of the land from north to south.
const MARCH: f32 = 1150.0;
/// How far past the royal city and the Holy Isle the view may go.
pub(super) const PAST_CITY: f32 = 640.0;

/// The cells the coarse ground round the player covers: from, and up to but without.
pub(super) fn coarse_cells() -> (IVec2, IVec2) {
    let first = -((DISTANT_INNER / TILE) as i32);
    (
        IVec2::splat(first),
        IVec2::splat(first + ((GRID - 1) / TILE) as i32),
    )
}

/// Takes the coarse tiles away where a finer cell has come in their place.
pub(crate) fn uncover(scene: Res<WorldScene>, mut tiles: Query<(&CoarseTile, &mut Visibility)>) {
    if !scene.is_changed() {
        return;
    }
    let ground = scene.ground();
    for (tile, mut visibility) in &mut tiles {
        visibility.set_if_neq(if ground.has_cell(tile.0) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: u64 = 24_718_116_680_949;

    fn land(owner: World, alone: bool, origin: Vec2) -> (Ground, Land, World) {
        let player = World::new(SEED, origin.x as i32, origin.y as i32);
        let ground = Ground::new(&player, origin);
        let owner = Owner { world: owner, alone };
        let land = survey(std::slice::from_ref(&owner), &[true], ground.lattice(), origin, &[]);
        (ground, land, owner.world)
    }

    #[test]
    fn the_royal_city_gets_its_own_mound_and_moat() {
        let city = World::new_royal_city(SEED);
        let (mut ground, land, city) = land(city, true, Vec2::ZERO);
        assert!((8..=30).contains(&land.cells.len()), "{} cells", land.cells.len());
        assert!(land.adopted.is_empty() && land.channels.is_empty());
        assert!(land.cells.iter().any(|cell| cell.water.len() > 1));
        for cell in &land.cells {
            assert_eq!(cell.ground.len(), 16);
        }
        // the mound casts a shadow, the fields round it do not
        let tiles = land.cells.iter().flat_map(|cell| &cell.ground);
        let raised = tiles.clone().filter(|(_, raised)| *raised).count();
        assert!(raised >= 9 && raised * 2 < tiles.count(), "{raised} tiles are raised");
        ground.lay(&land);
        let keep = Vec2::new(2300.0, 0.0);
        let height = ground.height_afar(keep).expect("the city is on the map");
        assert!((height - city.height_at(keep.x, keep.y)).abs() < 0.5, "{height}");
    }

    #[test]
    fn a_neighbour_shapes_only_the_ground_nearest_to_it() {
        let mut neighbour = World::new(SEED, 600, 0);
        neighbour.cheat(3, 0, 0);
        let free = (10..70).rev().find(|&far| neighbour.level_check(-far, 0, 5, 22.0) == 0);
        assert_eq!(neighbour.level_ground(-free.expect("free ground"), 0, 5, 22.0), 0);
        let (ground, land, _) = land(neighbour, false, Vec2::ZERO);
        assert!(!land.cells.is_empty());
        for adopted in &land.adopted {
            for &(index, _, _) in &adopted.points {
                let at = ground.corner
                    + Vec2::new((index % GRID) as f32, (index / GRID) as f32) * STEP;
                assert!(at.x >= 300.0 - 0.01, "{at} is the player's");
            }
        }
    }

    #[test]
    fn only_the_land_of_who_built_is_surveyed_again() {
        let at = |x: i32, z: i32| Owner { world: World::new(SEED, x, z), alone: false };
        let owners = [at(1500, 0), at(-1500, 0)];
        let ground = Ground::new(&World::new(SEED, 0, 0), Vec2::ZERO);
        let first = survey(&owners, &[true, true], ground.lattice(), Vec2::ZERO, &[]);
        let drawn: Vec<IVec2> = first.cells.iter().map(|cell| cell.key).collect();
        let again = survey(&owners, &[true, false], ground.lattice(), Vec2::ZERO, &drawn);
        assert!(!again.cells.is_empty() && again.cells.len() < first.cells.len());
        for cell in &again.cells {
            let before = first.cells.iter().find(|other| other.key == cell.key).expect("a cell it had");
            assert_eq!(cell.stamp, before.stamp, "nothing changed at {}", cell.key);
        }
        assert_eq!(again.centres, first.centres);
        // what is not drawn yet comes too, whoever changed
        let rest = survey(&owners, &[true, false], ground.lattice(), Vec2::ZERO, &[]);
        assert_eq!(rest.cells.len(), first.cells.len());
    }

    #[test]
    fn a_cell_meets_the_coarse_ground_without_a_gap() {
        let city = World::new_royal_city(SEED);
        let (ground, land, city) = land(city, true, Vec2::ZERO);
        let fine: HashSet<IVec2> = land.cells.iter().map(|cell| cell.key).collect();
        let beyond = Ground::beyond(&city, Vec2::ZERO, ground.lattice());
        let mut edges = 0;
        for cell in &land.cells {
            if fine.contains(&(cell.key + IVec2::NEG_Y)) {
                continue;
            }
            edges += 1;
            for k in 0..=CELL {
                let at = ground.lattice()
                    + cell.key.as_vec2() * CELL_SIZE
                    + Vec2::new(k as f32 * STEP, 0.0);
                let Some(coarse) = beyond.height(at - beyond.origin()) else {
                    continue;
                };
                let own = cell.fine.heights[MARGIN * SIDE + MARGIN + k];
                assert!((own - coarse).abs() < 0.05, "{at}: {own} beside {coarse}");
            }
        }
        assert!(edges > 2);
    }

    #[test]
    fn the_view_reaches_the_royal_city() {
        let player = World::new(SEED, 0, 0);
        let mut ground = Ground::new(&player, Vec2::ZERO);
        let far = Vec3::new(2300.0, 0.0, 1600.0);
        assert_eq!(ground.keep_in_view(far).x, REACH);
        ground.east = Some(2300.0 + PAST_CITY);
        assert_eq!(ground.keep_in_view(far), Vec3::new(2300.0, 0.0, MARCH));
    }
}
