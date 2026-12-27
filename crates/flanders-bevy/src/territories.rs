//! Territories as they are seen (the rules are in game-core's shires.rs): every village has a colour of its own, the
//! land it holds is tinted with it on the maps, and on the ground dashes in that colour run along its border. A
//! marker stone stands in the middle of every territory, with the banner of whoever holds it.

use std::{collections::HashMap, sync::Arc};

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
};
use game_core::{World, shires};

use crate::{camera::Orbit, figure::Geo, map_art::Rgb, scene::WorldScene, session::Session, wild::Place};

/// The kind of a territory's marker among the wild places (wild.rs).
pub(crate) const KIND: u8 = 7;
/// Within this of a marker the pointer is on it.
pub(crate) const RADIUS: f32 = 5.0;
pub(crate) const NATURES: [&str; 4] = ["Fields", "Woods", "Hills", "Waterside"];

/// The land as squares of this many metres, for tracing borders and tinting the map.
const CELL: f32 = 4.0;
const SIDE: usize = 600;
const CORNER: f32 = -1200.0;
const GROUND: Grid = Grid { first: Vec2::splat(CORNER + CELL * 0.5), width: SIDE, step: CELL };
/// No territory: out at sea, or too far from any marker.
pub(crate) const NOBODY: u8 = 255;

/// Colours that can be told apart on the land, for villages whose own is too much like another's.
const COLOURS: [Rgb; 10] = [
    [196, 58, 44],
    [226, 164, 44],
    [142, 74, 176],
    [48, 140, 66],
    [40, 166, 166],
    [156, 88, 40],
    [214, 104, 160],
    [120, 128, 140],
    [32, 62, 128],
    [150, 190, 60],
];
/// Colours closer to each other than this look alike.
const ALIKE: f32 = 80.0;

/// The territory that a text names: the longest name in it.
pub(crate) fn named_in(seed: u64, text: &str) -> Option<(usize, String)> {
    let map = shires::shires(seed);
    let named = map.list.iter().enumerate().filter(|(_, shire)| !shire.name.is_empty() && text.contains(&shire.name));
    named.max_by_key(|(_, shire)| shire.name.len()).map(|(j, shire)| (j, shire.name.clone()))
}

pub(crate) struct TerritoriesPlugin;

impl Plugin for TerritoriesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Borders>()
            .add_systems(Startup, prepare)
            .add_systems(Update, (trace, lay, markers).chain().after(crate::terrain::refresh_foundations));
    }
}

/// Who holds which territory, and in which colour everybody is drawn.
#[derive(Clone, Default, PartialEq, Debug)]
pub(crate) struct Land {
    holders: Vec<Option<i32>>,
    /// Those that a hall stands in.
    homes: Vec<usize>,
    /// Where everybody lives (`World::home_land`), in the order of the colours.
    lived: Vec<Vec<[f32; 3]>>,
    colours: Vec<(i32, Rgb)>,
}

impl Land {
    pub(crate) fn of(session: &Session) -> Self {
        let world = session.world();
        let mine = session.my_tag();
        let mut held = world.shires_for_others(mine);
        let mut lived = vec![world.home_land()];
        for rival in session.rivals().iter().filter(|rival| !rival.is_ruin()) {
            held.extend(rival.world.shires_for_others(rival.tag));
            lived.push(rival.world.home_land());
        }
        // (of two who both took it, the first)
        held.sort_by_key(|taken| std::cmp::Reverse((taken.since, taken.tag)));
        let homes = held.iter().filter(|taken| taken.since == 0).map(|taken| usize::from(taken.shire)).collect();
        let mut holders = vec![None; shires::shires(world.map_seed()).list.len()];
        for taken in held {
            if let Some(holder) = holders.get_mut(usize::from(taken.shire)) {
                *holder = Some(taken.tag);
            }
        }
        Self { holders, homes, lived, colours: colours(session) }
    }

    pub(crate) fn colour(&self, tag: i32) -> Option<Rgb> {
        self.colours.iter().find(|(of, _)| *of == tag).map(|(_, colour)| *colour)
    }

    pub(crate) fn holder(&self, shire: usize) -> Option<i32> {
        self.holders.get(shire).copied().flatten()
    }

    pub(crate) fn is_home(&self, shire: usize) -> bool {
        self.homes.contains(&shire)
    }

    /// Whose every square is, as the place of its owner among the colours (`NOBODY` for free land), and whether they
    /// live there. A village has the land it lives on, the part nearest to its hall where two meet, and the
    /// territories it holds.
    fn whose(&self, cells: &[u8], grid: Grid) -> (Vec<u8>, Vec<bool>) {
        let holder = |cell: u8| {
            let tag = self.holder(usize::from(cell))?;
            self.colours.iter().position(|(of, _)| *of == tag).map(|at| at as u8)
        };
        let holders: Vec<u8> = (0..=255).map(|cell| holder(cell).unwrap_or(NOBODY)).collect();
        let mut owners: Vec<u8> = cells.iter().map(|cell| holders[usize::from(*cell)]).collect();
        let mut nearest = vec![f32::MAX; cells.len()];
        let height = (cells.len() / grid.width) as f32;
        for (owner, circles) in self.lived.iter().enumerate() {
            let Some(hall) = circles.first().map(|hall| Vec2::new(hall[0], hall[1])) else { continue };
            for &[x, y, radius] in circles {
                let middle = Vec2::new(x, y);
                let low = ((middle - radius - grid.first) / grid.step).ceil().max(Vec2::ZERO);
                let high = ((middle + radius - grid.first) / grid.step).floor().min(Vec2::new(grid.width as f32, height) - 1.0);
                for row in low.y as i32..=high.y as i32 {
                    for column in low.x as i32..=high.x as i32 {
                        let at = grid.first + Vec2::new(column as f32, row as f32) * grid.step;
                        let (square, far) = (row as usize * grid.width + column as usize, at.distance_squared(hall));
                        if at.distance_squared(middle) <= radius * radius && far < nearest[square] {
                            (owners[square], nearest[square]) = (owner as u8, far);
                        }
                    }
                }
            }
        }
        (owners, nearest.into_iter().map(|far| far < f32::MAX).collect())
    }

    /// Tints a map: the land of every village in its colour with a darker edge, and thin dotted lines between
    /// territories. `cells` says for every pixel which territory it lies in, or that it is water.
    pub(crate) fn tint(&self, data: &mut [u8], cells: &[u8], grid: Grid) {
        let (owners, lived) = self.whose(cells, grid);
        let width = grid.width;
        let height = cells.len() / width;
        for y in 0..height {
            for x in 0..width {
                let at = y * width + x;
                let cell = cells[at];
                if cell == NOBODY {
                    continue;
                }
                // (the squares beside this one, `far` pixels away; the sea is no border)
                let beside = |far: usize| {
                    let left = (x >= far).then(|| at - far);
                    let right = (x + far < width).then(|| at + far);
                    let up = (y >= far).then(|| at - far * width);
                    let down = (y + far < height).then(|| at + far * width);
                    [left, right, up, down].into_iter().flatten().filter(|other| cells[*other] != NOBODY)
                };
                let mine = self.colours.get(usize::from(owners[at])).map(|(_, colour)| *colour);
                let (colour, strength) = match mine {
                    Some(colour) if beside(1).chain(beside(2)).any(|other| owners[other] != owners[at]) => (colour.map(|c| (f32::from(c) * 0.62) as u8), 0.95),
                    Some(_) | None if !lived[at] && beside(1).any(|other| cells[other] > cell) && (x + y) % 6 < 3 => ([38, 32, 20], 0.6),
                    Some(colour) => (colour, 0.46),
                    None => continue,
                };
                for (channel, wanted) in data[at * 4..at * 4 + 3].iter_mut().zip(colour) {
                    *channel = (f32::from(*channel) + (f32::from(wanted) - f32::from(*channel)) * strength) as u8;
                }
            }
        }
    }
}

/// The colour of every village, the player's first.
fn colours(session: &Session) -> Vec<(i32, Rgb)> {
    let others = session.rivals().iter().filter(|rival| !rival.is_ruin()).map(|rival| rival.tag);
    let wanted: Vec<_> = std::iter::once(session.my_tag()).chain(others).map(|tag| (tag, session.livery(tag))).collect();
    told_apart(&wanted)
}

/// Everybody's own colour where it can be told from those before it, and another where it cannot.
fn told_apart(wanted: &[(i32, Option<u32>)]) -> Vec<(i32, Rgb)> {
    let apart = |a: Rgb, b: Rgb| a.iter().zip(b).map(|(a, b)| (f32::from(*a) - f32::from(b)).powi(2)).sum::<f32>().sqrt();
    let mut given: Vec<(i32, Rgb)> = Vec::new();
    for &(tag, own) in wanted {
        let own = own.map(|hex| {
            let [_, r, g, b] = hex.to_be_bytes();
            [r, g, b]
        });
        let nearest = |colour: Rgb| given.iter().map(|(_, other)| apart(colour, *other)).fold(f32::MAX, f32::min);
        let colour = own.into_iter().chain(COLOURS).find(|colour| nearest(*colour) > ALIKE);
        let colour = colour.unwrap_or_else(|| COLOURS.into_iter().max_by(|a, b| nearest(*a).total_cmp(&nearest(*b))).unwrap_or_default());
        given.push((tag, colour));
    }
    given
}

/// The squares of a map: `width` in a row, their middles `step` metres apart from `first` on.
#[derive(Clone, Copy)]
pub(crate) struct Grid {
    pub first: Vec2,
    pub width: usize,
    pub step: f32,
}

/// Which territory each square lies in, in so many rows.
pub(crate) fn cells(seed: u64, grid: Grid, rows: usize) -> Vec<u8> {
    let map = shires::shires(seed);
    let Grid { first, width, step } = grid;
    (0..width * rows)
        .map(|at| {
            let at = first + Vec2::new((at % width) as f32, (at / width) as f32) * step;
            map.at(at.x, at.y).map_or(NOBODY, |j| j as u8)
        })
        .collect()
}

/// A marker as one of the places on the map (wild.rs), known or not.
pub(crate) fn place(world: &World, at: Vec2, reach: f32) -> Option<Place> {
    let map = shires::shires(world.map_seed());
    let (j, shire) = map.list.iter().enumerate().find(|(_, shire)| at.distance(Vec2::new(shire.x, shire.y)) < reach)?;
    // (where somebody lives the hall says whose it is)
    let home = world.home_shire() == Some(j) || world.shire_taken(j).is_some_and(|taken| taken.since == 0);
    if home || !crate::map_art::is_explored(&world.explored_flat(), at) {
        return None;
    }
    let men = world.shires_held().iter().find(|held| usize::from(held.shire) == j).map_or(0, shires::Held::men);
    Some(Place { kind: KIND, at: Vec2::new(shire.x, shire.y), done: world.holds_shire(j), index: j as u32, a: men as i32, ..Place::default() })
}

/// Where the markers stand.
pub(crate) fn stones(world: &World) -> Vec<Vec2> {
    shires::shires(world.map_seed()).list.iter().map(|shire| Vec2::new(shire.x, shire.y)).collect()
}

/// The marker nearest to the hall that has been seen (for pictures).
pub(crate) fn nearest(world: &World) -> Option<Vec2> {
    let hall = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
    let seen = stones(world).into_iter().filter(|at| place(world, *at, 1.0).is_some());
    seen.min_by(|a, b| a.distance(hall).total_cmp(&b.distance(hall)))
}

/// What the page of a territory tells beside the place itself.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Facts {
    pub name: String,
    pub nature: usize,
    pub good: (usize, i32),
    /// The colour of whoever holds it, as it is on the maps.
    pub colour: Option<Rgb>,
    /// Who else holds it, and how.
    pub holder: Option<(String, shires::Taken)>,
    pub at_war: bool,
    /// They are a player who is not in the room now.
    pub away: bool,
    pub built: usize,
    /// It was a fallen lord's, and how its people take it.
    pub won: bool,
    pub revolt: Option<shires::Revolt>,
    pub faith: Option<Preached>,
}

/// How far a territory has been brought to the faith.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Preached {
    pub land: usize,
    /// 0 nobody has been there, 1 a priest has preached, 2 a shrine, 3 a church.
    pub level: u8,
    /// A priest is on his way: how far he is, and the days left.
    pub going: Option<(f32, u64)>,
    /// What the next step costs or why it cannot be, and whether it can.
    pub next: (String, bool),
}

fn preached(world: &World, j: usize) -> Option<Preached> {
    let faith = world.faith();
    // (the village's own land has the chapel itself)
    if !faith.begun || world.home_shire() == Some(j) {
        return None;
    }
    let going = faith.missions.iter().find(|mission| usize::from(mission.shire) == j).map(|mission| {
        let part = world.tick().saturating_sub(mission.from) as f32 / (mission.until - mission.from).max(1) as f32;
        (part.min(1.0), mission.until.saturating_sub(world.tick()).div_ceil(game_core::DAY))
    });
    Some(Preached { land: j, level: world.parish(j), going, next: crate::session::faith::mission_words(world, j) })
}

pub(crate) fn facts(session: &Session, place: &Place) -> Option<Facts> {
    let world = session.world();
    let j = place.index as usize;
    let map = shires::shires(world.map_seed());
    let shire = map.list.get(j).filter(|_| place.kind == KIND)?;
    let (good, amount) = shire.good();
    let taken = world.shire_taken(j).filter(|_| !place.done);
    Some(Facts {
        name: shire.name.clone(),
        nature: usize::from(shire.nature),
        good: (usize::from(good), amount),
        at_war: taken.is_some_and(|taken| session.may_take_land_of(taken.tag)),
        colour: Some(taken.map_or(session.my_tag(), |taken| taken.tag))
            .filter(|_| place.done || taken.is_some())
            .and_then(|tag| colours(session).into_iter().find(|(of, _)| *of == tag))
            .map(|(_, colour)| colour),
        away: taken.is_some_and(|taken| session.is_away(taken.tag)),
        holder: taken.map(|taken| (session.name_of_tag(taken.tag), taken)),
        built: world.built_in_shire(j),
        won: world.shires_held().iter().any(|held| usize::from(held.shire) == j && held.won),
        revolt: world.revolt(j),
        faith: preached(world, j),
    })
}

/// The note beside the pointer when it is on a marker.
pub(crate) fn tip(session: &Session, place: &Place, armies: usize) -> Option<String> {
    let facts = facts(session, place)?;
    let whose = match (&facts.holder, place.done) {
        (_, true) if facts.revolt.is_some() => "yours, in revolt".to_string(),
        (_, true) => "yours".to_string(),
        (Some((who, _)), _) => who.clone(),
        _ => "nobody's".to_string(),
    };
    let more = if armies > 0 && !place.done { " · right-click to send the selected armies" } else { "" };
    Some(format!("{} · {} · {whose} · click for details{more}", facts.name, NATURES[facts.nature]))
}

/// The lines along the borders, from near to high up: how wide they are. On the screen they stay about as thin.
const WIDTHS: [f32; 5] = [0.4, 0.9, 2.0, 4.2, 9.0];
/// Up to which distance of the camera each of them is drawn.
const UPTO: [f32; 5] = [70.0, 150.0, 330.0, 700.0, f32::MAX];

#[derive(Component)]
struct Band(usize);

type Outlines = Vec<(Rgb, Vec<Vec2>)>;

#[derive(Resource, Default)]
struct Borders {
    seed: Option<u64>,
    cells: Option<Arc<Vec<u8>>>,
    surveying: Option<Task<Vec<u8>>>,
    land: Land,
    /// How often land has changed hands.
    changes: u32,
    tracing: Option<Task<Outlines>>,
    lines: Outlines,
    /// The bands that still have to be laid along the lines, and how long ago the ground under them changed.
    left: Vec<usize>,
    moved: Option<f32>,
    looked: f32,
}

#[derive(Resource)]
struct MarkerArt {
    material: Handle<StandardMaterial>,
    stones: HashMap<Option<Rgb>, Handle<Mesh>>,
}

/// The dashes of a border, as on a map: nobody takes them for a stream. The first row is for the line, the second for
/// the tint beside it.
fn dashes() -> Image {
    const LONG: usize = 32;
    let row = (0..LONG).map(|at| match at {
        1..20 => 255,
        0 | 20 => 150,
        _ => 40,
    });
    let data = row.chain([255; LONG]).flat_map(|strength| [255, 255, 255, strength]).collect();
    let size = Extent3d { width: LONG as u32, height: 2, depth_or_array_layers: 1 };
    let mut image = Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: ImageAddressMode::Repeat, ..ImageSamplerDescriptor::linear() });
    image
}

fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let material = materials.add(StandardMaterial {
        base_color_texture: Some(images.add(dashes())),
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        alpha_mode: AlphaMode::Blend,
        depth_bias: 26.0,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    for band in 0..WIDTHS.len() {
        commands.spawn((
            Band(band),
            Mesh3d(meshes.add(ribbon(&Vec::new(), WIDTHS[band], &|_| None))),
            MeshMaterial3d(material.clone()),
            NotShadowCaster,
            Transform::default(),
            Visibility::Hidden,
        ));
    }
    let material = materials.add(StandardMaterial { perceptual_roughness: 0.95, double_sided: true, cull_mode: None, ..default() });
    commands.insert_resource(MarkerArt { material, stones: HashMap::new() });
}

/// Works out where the borders run, beside the game, whenever land has changed hands.
fn trace(time: Res<Time<Real>>, session: Option<NonSend<Session>>, mut borders: ResMut<Borders>) {
    let borders = borders.bypass_change_detection();
    let Some(session) = session.filter(|session| session.is_village()) else {
        return;
    };
    let seed = session.world().map_seed();
    if borders.seed != Some(seed) {
        *borders = Borders { seed: Some(seed), ..default() };
        borders.surveying = Some(AsyncComputeTaskPool::get().spawn(async move { cells(seed, GROUND, SIDE) }));
    }
    if let Some(cells) = borders.surveying.as_mut().and_then(|task| block_on(poll_once(task))) {
        (borders.surveying, borders.cells) = (None, Some(Arc::new(cells)));
    }
    if let Some(lines) = borders.tracing.as_mut().and_then(|task| block_on(poll_once(task))) {
        borders.tracing = None;
        borders.lines = lines;
        borders.left = (0..WIDTHS.len()).collect();
    }
    borders.looked += time.delta_secs();
    let Some(cells) = borders.cells.clone().filter(|_| borders.looked > 0.5 && borders.tracing.is_none()) else {
        return;
    };
    borders.looked = 0.0;
    let land = Land::of(&session);
    if land != borders.land {
        borders.land = land.clone();
        borders.changes += 1;
        borders.tracing = Some(AsyncComputeTaskPool::get().spawn(async move { outlines(&land, &cells, GROUND) }));
    }
}

/// The land as squares of 12 m, for armies that walk along the border.
const WALK: Grid = Grid { first: Vec2::splat(CORNER + 6.0), width: 200, step: 12.0 };

pub(crate) fn patrol_cells(seed: u64) -> Vec<u8> {
    cells(seed, WALK, WALK.width)
}

/// The way along the border of the player's land, a little inside it: a closed line for every piece of land.
pub(crate) fn patrol_lines(session: &Session, cells: &[u8]) -> Vec<Vec<Vec2>> {
    const INSIDE: f32 = 9.0;
    let rings = rings(&Land::of(session), cells, WALK).into_iter();
    // (the player is the first owner; a sliver between two circles is no land to walk round)
    rings
        .filter(|(owner, line)| *owner == 0 && line.len() >= 14)
        .map(|(_, line)| {
            let n = line.len();
            (0..n).map(|k| line[k] + (line[(k + 1) % n] - line[(k + n - 1) % n]).normalize_or_zero().perp() * INSIDE).collect()
        })
        .collect()
}

/// The edge of everybody's land as closed lines in the colour of each. Map coordinates.
fn outlines(land: &Land, cells: &[u8], grid: Grid) -> Outlines {
    rings(land, cells, grid).into_iter().map(|(owner, line)| (land.colours[usize::from(owner)].1, line)).collect()
}

/// The edge of everybody's land as closed lines, with the land on the side of `Vec2::perp`, and whose it is by its place
/// among the colours.
fn rings(land: &Land, cells: &[u8], grid: Grid) -> Vec<(u8, Vec<Vec2>)> {
    let side = grid.width;
    let (owners, _) = land.whose(cells, grid);
    let owner = |x: i32, y: i32| {
        let inside = (0..side as i32).contains(&x) && (0..side as i32).contains(&y);
        inside.then(|| owners[y as usize * side + x as usize]).filter(|owner| *owner != NOBODY)
    };
    // (for every corner the edges that start there: whose they are and where they end)
    let mut edges: HashMap<(i32, i32), Vec<(u8, (i32, i32))>> = HashMap::new();
    for y in 0..side as i32 {
        for x in 0..side as i32 {
            let Some(of) = owner(x, y) else { continue };
            for (beside, from, to) in [((x, y - 1), (x, y), (x + 1, y)), ((x + 1, y), (x + 1, y), (x + 1, y + 1)), ((x, y + 1), (x + 1, y + 1), (x, y + 1)), ((x - 1, y), (x, y + 1), (x, y))] {
                if owner(beside.0, beside.1) != Some(of) {
                    edges.entry(from).or_default().push((of, to));
                }
            }
        }
    }
    let mut starts: Vec<_> = edges.keys().copied().collect();
    starts.sort_unstable();
    let mut lines = Vec::new();
    for start in starts {
        while let Some((of, mut next)) = edges.get_mut(&start).and_then(Vec::pop) {
            let mut line = vec![start];
            while next != start {
                line.push(next);
                let Some(on) = edges.get_mut(&next) else { break };
                let Some(at) = on.iter().position(|(whose, _)| *whose == of) else { break };
                next = on.swap_remove(at).1;
            }
            let line = line.into_iter().map(|(x, y)| Vec2::new(x as f32, y as f32) * grid.step + grid.first - grid.step * 0.5).collect();
            lines.push((of, rounded(line)));
        }
    }
    lines
}

/// Takes the steps of the squares out of a closed line.
fn rounded(mut line: Vec<Vec2>) -> Vec<Vec2> {
    let n = line.len();
    for _ in 0..7 {
        line = (0..n).map(|k| (line[(k + n - 1) % n] + line[k] * 2.0 + line[(k + 1) % n]) * 0.25).collect();
    }
    line
}

/// How much of a line shows on ground of this height: all of it on land, less over a river, and nothing at sea.
fn over_water(level: Option<f32>) -> f32 {
    level.map_or(0.0, |level| 0.45 + level.clamp(0.0, 0.5) * 1.1 + (level + 1.5).clamp(-1.5, 0.0) * 0.3).max(0.0)
}

/// A line along closed borders (scene coordinates), laid on the ground, with a tint that fades into the land.
fn ribbon(lines: &Outlines, width: f32, height: &dyn Fn(Vec2) -> Option<f32>) -> Mesh {
    // How far in, and how strong.
    let across = [(0.0, 0.0), (width * 0.2, 0.85), (width * 0.8, 0.85), (width * 1.1, 0.3), (width * 3.0 + 2.0, 0.12), (width * 6.0 + 6.0, 0.0)];
    let (mut positions, mut colours, mut uvs, mut indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for ([r, g, b], line) in lines {
        let n = line.len();
        let first = positions.len() as u32;
        let [r, g, b, _] = Color::srgb_u8(*r, *g, *b).to_linear().to_f32_array();
        // (a whole number of dashes goes round, each about nine times as long as the line is wide)
        let step = |k: usize| line[k].distance(line[(k + 1) % n]);
        let round = (0..n).map(step).sum::<f32>().max(1.0);
        let dash = (round / (width * 9.0)).round().max(1.0) / round;
        let mut gone = 0.0;
        for k in 0..=n {
            let at = line[k % n];
            let along = gone * dash;
            gone += step(k % n);
            let k = k % n;
            let inward = (line[(k + 1) % n] - line[(k + n - 1) % n]).normalize_or_zero().perp();
            for (far, strength) in across {
                let at = at + inward * far;
                let level = height(at);
                positions.push([at.x, level.unwrap_or(0.0).max(0.0) + 0.16 + width * 0.05, at.y]);
                colours.push([r, g, b, strength * over_water(level)]);
                uvs.push([along, if far < width { 0.25 } else { 0.75 }]);
            }
        }
        let row = across.len() as u32;
        for k in 0..n as u32 {
            let next = k + 1;
            for band in 0..row - 1 {
                let (a, b) = (first + k * row + band, first + next * row + band);
                indices.extend([a, b, a + 1, a + 1, b, b + 1]);
            }
        }
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len().max(3)];
    if positions.is_empty() {
        (positions, colours, uvs, indices) = (vec![[0.0; 3]; 3], vec![[0.0; 4]; 3], vec![[0.0; 2]; 3], vec![0, 1, 2]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices))
}

/// Lays the bands (one a frame) and shows the one that fits the view.
#[allow(clippy::too_many_arguments)]
fn lay(
    scene: Res<WorldScene>,
    layers: Res<crate::map_layers::Layers>,
    photo: Res<crate::photo::Photo>,
    close: Res<crate::close_camera::CloseCamera>,
    orbit: Single<&Orbit>,
    time: Res<Time<Real>>,
    mut changes: MessageReader<crate::terrain::GroundHeightChange>,
    mut borders: ResMut<Borders>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut bands: Query<(&Band, &Mesh3d, &mut Visibility)>,
) {
    let ground = scene.ground();
    let borders = borders.bypass_change_detection();
    // (a little after the ground was last levelled somewhere they are laid again)
    if changes.read().count() > 0 {
        borders.moved = Some(0.0);
    } else if let Some(since) = &mut borders.moved {
        *since += time.delta_secs();
        if *since > 1.5 {
            borders.moved = None;
            borders.left = (0..WIDTHS.len()).collect();
        }
    }
    let next = borders.left.pop();
    let shown = !borders.lines.is_empty() && !layers.map && !photo.on && !close.active();
    let fits = UPTO.iter().position(|upto| orbit.distance() < *upto);
    for (band, mesh, mut visibility) in &mut bands {
        if next == Some(band.0)
            && let Some(mut mesh) = meshes.get_mut(&mesh.0)
        {
            let lines = borders.lines.iter().map(|(colour, line)| (*colour, line.iter().map(|at| *at - ground.origin()).collect())).collect();
            *mesh = ribbon(&lines, WIDTHS[band.0], &|at| ground.height_afar(at));
        }
        visibility.set_if_neq(if shown && fits == Some(band.0) { Visibility::Inherited } else { Visibility::Hidden });
    }
}

#[derive(Component)]
struct Marker;

/// A stone on two steps; with it the banner of whoever holds the territory.
fn stone(banner: Option<Rgb>) -> Geo {
    const GREY: u32 = 0x9b968a;
    let block = |size: Vec3, up: f32, hex: u32| Geo::boxed(size, hex, Vec3::Y * (up + size.y * 0.5));
    let stone = block(Vec3::new(1.9, 1.1, 1.9), -0.8, 0x7d7a70)
        .with(block(Vec3::new(1.3, 0.28, 1.3), 0.3, 0x8d897d))
        .with(block(Vec3::new(0.72, 1.35, 0.5), 0.58, GREY))
        .with(block(Vec3::new(0.86, 0.2, 0.64), 1.93, 0xaaa598));
    let Some([r, g, b]) = banner else { return stone };
    let colour = u32::from_be_bytes([0, r, g, b]);
    let dark = u32::from_be_bytes([0, (f32::from(r) * 0.6) as u8, (f32::from(g) * 0.6) as u8, (f32::from(b) * 0.6) as u8]);
    let at = |x: f32, y: f32| Vec3::new(x, y, -0.72);
    // (a cloth that ends in two points)
    let cloth = |low: f32, high: f32, wide: f32, hex: u32| {
        let (a, b, c, d, notch) = (at(-wide, low), at(wide, low), at(wide, high), at(-wide, high), at(0.0, low + 0.55));
        Geo::triangles(&[[a, notch, d], [notch, c, d], [notch, b, c]], hex)
    };
    stone
        .with(Geo::cylinder(0.07, 0.1, 7.4, 6, 0x5a4632).moved(Vec3::new(0.0, 3.0, -0.6)))
        .with(Geo::boxed(Vec3::new(1.9, 0.1, 0.1), 0x5a4632, Vec3::new(0.0, 6.3, -0.66)))
        .with(Geo::sphere(0.17, 6, 4, 0xd9b45a).moved(Vec3::new(0.0, 6.8, -0.6)))
        .with(cloth(3.1, 6.25, 0.82, colour))
        .with(cloth(3.0, 3.55, 0.82, dark).moved(Vec3::Z * -0.02))
}

/// Puts up the markers of the territories that have been seen, each with its holder's banner.
/// Every building of every village that stands on the map, with how far it reaches.
pub(crate) fn built(session: &Session) -> Vec<(Vec2, f32)> {
    let villages = session.rivals().iter().map(|rival| &*rival.world).chain([session.world()]);
    villages
        .flat_map(|village| village.buildings_flat().chunks_exact(10).map(|b| (Vec2::new(b[2], b[3]), game_core::footprint_of(b[0] as u8, b[1] as u8))).collect::<Vec<_>>())
        .collect()
}

/// A boundary stone that somebody built over is not there any more.
pub(crate) fn built_over(built: &[(Vec2, f32)], stone: Vec2) -> bool {
    built.iter().any(|(on, radius)| on.distance(stone) < radius + 1.2)
}

fn markers(
    mut commands: Commands,
    scene: Res<WorldScene>,
    session: Option<NonSend<Session>>,
    borders: Res<Borders>,
    mut art: ResMut<MarkerArt>,
    mut meshes: ResMut<Assets<Mesh>>,
    old: Query<Entity, With<Marker>>,
    mut shown: Local<(Vec<(usize, Option<Rgb>)>, Vec2, (u64, u32))>,
) {
    let Some(session) = session.filter(|session| session.is_village()) else {
        return;
    };
    let world = session.world();
    let ground = scene.ground();
    let now = (world.tick() / 20, borders.changes);
    if now == shown.2 && !shown.0.is_empty() && shown.1 == ground.origin() {
        return;
    }
    shown.2 = now;
    let map = shires::shires(world.map_seed());
    let explored = world.explored_flat();
    let built = built(&session);
    let wanted: Vec<(usize, Option<Rgb>)> = map
        .list
        .iter()
        .enumerate()
        .filter(|(j, shire)| {
            let at = Vec2::new(shire.x, shire.y);
            crate::map_art::is_explored(&explored, at) && !borders.land.is_home(*j) && !built_over(&built, at)
        })
        .map(|(j, _)| (j, borders.land.holder(j).and_then(|tag| borders.land.colour(tag))))
        .collect();
    if shown.0 == wanted && shown.1 == ground.origin() {
        return;
    }
    for marker in &old {
        commands.entity(marker).despawn();
    }
    for &(j, colour) in &wanted {
        let at = Vec2::new(map.list[j].x, map.list[j].y) - ground.origin();
        let Some(height) = ground.height_afar(at) else { continue };
        let mesh = art.stones.entry(colour).or_insert_with(|| meshes.add(stone(colour).mesh())).clone();
        commands.spawn((Marker, Mesh3d(mesh), MeshMaterial3d(art.material.clone()), Transform::from_xyz(at.x, height, at.y).with_scale(Vec3::splat(1.5))));
    }
    (shown.0, shown.1) = (wanted, ground.origin());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_leads_to_the_land_it_names() {
        for (j, shire) in shires::shires(1337).list.iter().enumerate() {
            assert_eq!(named_in(1337, &format!("{} is given up.", shire.name)), Some((j, shire.name.clone())));
        }
        assert_eq!(named_in(1337, "The caravan of Bob arrives."), None);
    }

    #[test]
    fn nobodys_colour_looks_like_anothers() {
        let blue = 0x2f5fa8;
        let given = told_apart(&[(1, Some(blue)), (2, Some(blue)), (3, Some(0x3060a0)), (4, None), (5, Some(0xb03030)), (6, Some(0xb08030)), (7, None), (8, None), (9, None), (10, None)]);
        assert_eq!(given[0].1, [0x2f, 0x5f, 0xa8], "the player keeps the colour of their own flag");
        for (k, (_, a)) in given.iter().enumerate() {
            for (_, b) in &given[..k] {
                let apart: i32 = a.iter().zip(b).map(|(a, b)| (i32::from(*a) - i32::from(*b)).pow(2)).sum();
                assert!(apart > 50 * 50, "{a:?} {b:?}");
            }
        }
    }

    /// Three territories side by side: 0 is the first village's, 1 and 2 the second's.
    fn land() -> Land {
        Land { holders: vec![Some(5), Some(9), Some(9), None], homes: vec![0], lived: vec![Vec::new(), Vec::new()], colours: vec![(5, [200, 0, 0]), (9, [0, 0, 200])] }
    }

    #[test]
    fn a_border_runs_round_all_the_land_of_a_village() {
        let side = 40;
        let cells: Vec<u8> = (0..side * side)
            .map(|at| match (at % side, at / side) {
                (x, y) if !(5..35).contains(&y) || !(5..35).contains(&x) => 3,
                (5..15, _) => 0,
                (15..25, _) => 1,
                _ => 2,
            })
            .collect();
        let grid = Grid { first: Vec2::ZERO, width: side, step: CELL };
        let lines = outlines(&land(), &cells, grid);
        assert_eq!(lines.len(), 2, "no line between two territories of one village");
        // The first lives on a round piece of the second's land, but not where the second is nearer.
        let mut lived = land();
        lived.lived = vec![vec![[60.0, 80.0, 24.0]], vec![[90.0, 80.0, 10.0]]];
        let (owners, there) = lived.whose(&cells, grid);
        let at = |x: usize, y: usize| (owners[y * side + x], there[y * side + x]);
        assert_eq!([at(18, 20), at(20, 20), at(20, 9), at(8, 20)], [(0, true), (1, true), (1, false), (0, false)]);
        for (colour, line) in &lines {
            let middle = line.iter().sum::<Vec2>() / line.len() as f32;
            let n = line.len();
            let area: f32 = (0..n).map(|k| line[k].perp_dot(line[(k + 1) % n])).sum::<f32>() * 0.5;
            let squares = if colour[0] > 0 { 10 * 30 } else { 20 * 30 };
            assert!((area / (CELL * CELL * squares as f32) - 1.0).abs() < 0.05, "{area}");
            let inward = (0..n).filter(|&k| (line[(k + 1) % n] - line[k]).perp().dot(middle - line[k]) > 0.0).count();
            assert!(inward * 20 > n * 19, "the band lies on the land it belongs to: {inward} of {n}");
        }
    }

    #[test]
    fn dashes_close_round_the_land_and_cross_a_river_but_not_the_sea() {
        let line: Vec<Vec2> = (0..60).map(|k| Vec2::from_angle(k as f32 / 60.0 * std::f32::consts::TAU) * 100.0).collect();
        // Land to the north, a river in the middle, and the deep sea in the south.
        let height = |at: Vec2| Some(if at.y < -20.0 { 4.0 } else if at.y < 20.0 { -0.3 } else { -6.0 });
        let mesh = ribbon(&vec![([200, 0, 0], line)], 2.0, &height);
        let Some(bevy::mesh::VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else { panic!() };
        let Some(bevy::mesh::VertexAttributeValues::Float32x4(colours)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else { panic!() };
        let (row, last) = (6, uvs.last().unwrap()[0]);
        assert_eq!(uvs.len(), 61 * row);
        assert!((last - last.round()).abs() < 1e-3 && (30.0..40.0).contains(&last), "{last} dashes");
        let strength = |k: usize| colours[k * row + 1][3];
        assert!(strength(45) > 0.8 && strength(15) == 0.0, "{} {}", strength(45), strength(15));
        assert!((0.2..0.6).contains(&strength(0)), "{}", strength(0));
    }

    #[test]
    fn a_map_is_tinted_inside_and_darker_at_the_edge() {
        let cells: Vec<u8> = (0..30 * 30).map(|at| if at % 30 < 10 { 0 } else if at % 30 < 20 { 3 } else { NOBODY }).collect();
        let mut data = vec![100; 30 * 30 * 4];
        land().tint(&mut data, &cells, Grid { first: Vec2::ZERO, width: 30, step: CELL });
        let at = |x: usize| [data[(15 * 30 + x) * 4], data[(15 * 30 + x) * 4 + 2]];
        assert!(at(4)[0] > 130 && at(4)[1] < 70, "{:?}", at(4));
        assert!(at(9)[1] < 20, "{:?}", at(9));
        assert_eq!((at(25), at(15)), ([100, 100], [100, 100]), "the sea and free land stay as they are");
    }

    #[test]
    fn every_marker_is_a_place_that_can_be_pointed_at() {
        let mut world = World::new(1337, 0, 0);
        let map = shires::shires(1337);
        let far = map.list.iter().position(|shire| shire.x.hypot(shire.y) > 400.0).unwrap();
        let at = Vec2::new(map.list[far].x, map.list[far].y);
        assert!(place(&world, at, RADIUS).is_none(), "nobody has seen it");
        world.reveal(at.x, at.y, 60.0);
        let found = place(&world, at + Vec2::X * 3.0, RADIUS).unwrap();
        assert_eq!((found.at, found.index as usize, found.done), (at, far, false));
        assert!(place(&world, at + Vec2::X * 9.0, RADIUS).is_none());
        let home = &map.list[world.home_shire().unwrap()];
        assert!(place(&world, Vec2::new(home.x, home.y), 1.0).is_none(), "the hall is its marker");
    }
}
