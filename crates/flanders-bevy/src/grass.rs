use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    light::NotShadowCaster,
    material::OpaqueRendererMethod,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::{
        render_resource::{AsBindGroup, PrimitiveTopology},
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};
use game_core::{World, footprint_of};
use std::collections::{BTreeMap, BTreeSet};

use crate::{
    atmosphere,
    camera::Orbit,
    scene::{Graphics, WorldScene},
    session::Session,
};

const MASK_CELL: f32 = 16.0;

#[derive(Clone, Copy, PartialEq)]
struct Mask {
    a: Vec2,
    b: Vec2,
    radius: f32,
}

impl Mask {
    fn covers(self, point: Vec2) -> bool {
        let axis = self.b - self.a;
        let t = ((point - self.a).dot(axis) / axis.length_squared().max(0.001)).clamp(0.0, 1.0);
        point.distance_squared(self.a + axis * t) < self.radius * self.radius
    }
}

#[derive(Default, PartialEq)]
pub(crate) struct Clearance {
    cells: BTreeMap<(i32, i32), Vec<Mask>>,
    /// Forest left standing inside land that was cleared as a whole: [x, z, radius].
    groves: Vec<[f32; 3]>,
}

/// The squares of the land in which something was cleared or grew again since; all of them when that cannot be told.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Cleared {
    All,
    Squares(BTreeSet<(i32, i32)>),
}

impl Default for Cleared {
    fn default() -> Self {
        Self::Squares(BTreeSet::new())
    }
}

impl Cleared {
    pub(crate) fn none(&self) -> bool {
        matches!(self, Self::Squares(squares) if squares.is_empty())
    }

    pub(crate) fn add(&mut self, more: Self) {
        match (&mut *self, more) {
            (Self::Squares(squares), Self::Squares(more)) => squares.extend(more),
            _ => *self = Self::All,
        }
    }

    /// Whether any of it lies between these corners (map coordinates).
    pub(crate) fn within(&self, low: Vec2, high: Vec2) -> bool {
        let Self::Squares(squares) = self else { return true };
        let (low, high) = (cell(low), cell(high));
        (low.0..=high.0).any(|x| squares.range((x, low.1)..=(x, high.1)).next().is_some())
    }
}

impl Clearance {
    /// What is different from `old`.
    pub(crate) fn since(&self, old: &Self) -> Cleared {
        if self.groves != old.groves {
            return Cleared::All;
        }
        let keys = self.cells.keys().chain(old.cells.keys());
        Cleared::Squares(keys.filter(|key| self.cells.get(key) != old.cells.get(key)).copied().collect())
    }

    pub(crate) fn new(world: &World) -> Self {
        let mut clearance = Self::of_neighbour(world, false);
        // The ground of the abbeys, ruins and camps that have been found.
        for place in world.neutrals_flat().chunks_exact(4) {
            let Some(radius) = crate::wild_art::PLACE_RADIUS.get(place[0] as usize) else {
                continue;
            };
            let centre = Vec2::new(place[1], place[2]);
            clearance.add(Mask {
                a: centre,
                b: centre,
                radius: radius * 0.85,
            });
        }
        clearance
    }

    /// The houses and roads of any village; for trees also what it has felled or burnt.
    pub(crate) fn of_neighbour(world: &World, for_trees: bool) -> Self {
        let mut clearance = Self::default();
        if for_trees {
            clearance.add_felled(world);
        }
        for (index, building) in world.buildings_flat().chunks_exact(10).enumerate() {
            let kind = world
                .planned_kind(index as u32)
                .unwrap_or(building[0] as u8);
            if matches!(kind, 24 | 32 | 33 | 34 | 37) {
                continue;
            }
            let centre = Vec2::new(building[2], building[3]);
            let footprint = footprint_of(kind, building[1] as u8);
            let r = footprint * 1.15;
            let radius = if kind == 31 {
                footprint * 0.96
            } else if r >= 20.0 {
                r
            } else {
                (r * 0.78 - 1.2).max(0.5)
            };
            clearance.add(Mask {
                a: centre,
                b: centre,
                radius: radius + 0.6,
            });
        }
        for road in world.roads_flat().chunks_exact(6) {
            clearance.add(Mask {
                a: Vec2::new(road[0], road[1]),
                b: Vec2::new(road[2], road[3]),
                radius: 2.0,
            });
        }
        clearance
    }

    fn add(&mut self, mask: Mask) {
        let low = cell(mask.a.min(mask.b) - Vec2::splat(mask.radius));
        let high = cell(mask.a.max(mask.b) + Vec2::splat(mask.radius));
        for z in low.1..=high.1 {
            for x in low.0..=high.0 {
                self.cells.entry((x, z)).or_default().push(mask);
            }
        }
    }

    fn add_felled(&mut self, world: &World) {
        self.groves.extend(world.groves_flat().as_chunks::<3>().0);
        for clearings in [world.felled_flat(), world.scorch_flat()] {
            for disc in clearings.chunks_exact(3) {
                let centre = Vec2::new(disc[0], disc[1]);
                self.add(Mask {
                    a: centre,
                    b: centre,
                    radius: disc[2],
                });
            }
        }
    }

    pub(crate) fn for_trees(world: &World) -> Self {
        let mut masks = Self::new(world);
        masks.add_felled(world);
        for place in world.neutrals_flat().chunks_exact(4) {
            let Some(radius) = crate::wild_art::PLACE_RADIUS.get(place[0] as usize) else {
                continue;
            };
            let centre = Vec2::new(place[1], place[2]);
            masks.add(Mask {
                a: centre,
                b: centre,
                radius: radius + 2.0,
            });
        }
        for rock in world
            .deposits_flat()
            .chunks_exact(5)
            .filter(|rock| rock[4] > 0.0)
        {
            let centre = Vec2::new(rock[1], rock[2]);
            masks.add(Mask {
                a: centre,
                b: centre,
                radius: 5.0,
            });
        }
        masks
    }

    pub(crate) fn blocked(&self, point: Vec2) -> bool {
        // A forest cleared as a whole keeps the groves that were left standing in it (trees.ts
        // `clipped`); a house, a road or a felled tree is clear in a grove too.
        const WHOLE: f32 = 30.0;
        let mut cleared = false;
        for mask in self.cells.get(&cell(point)).into_iter().flatten() {
            if mask.covers(point) {
                if mask.radius < WHOLE {
                    return true;
                }
                cleared = true;
            }
        }
        cleared
            && !self
                .groves
                .iter()
                .any(|[x, z, radius]| point.distance(Vec2::new(*x, *z)) < *radius)
    }
}

fn cell(point: Vec2) -> (i32, i32) {
    let c = (point / MASK_CELL).floor().as_ivec2();
    (c.x, c.y)
}

pub struct GrassPlugin;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(crate) struct GrassWind {
    #[storage(100, read_only)]
    clock: Handle<ShaderBuffer>,
    #[storage(101, read_only)]
    trail_grid: Handle<ShaderBuffer>,
    #[texture(102)]
    #[sampler(103)]
    trail: Handle<Image>,
}

impl MaterialExtension for GrassWind {
    fn vertex_shader() -> ShaderRef {
        "embedded://flanders_bevy/grass.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "embedded://flanders_bevy/grass.wesl".into()
    }

    fn enable_prepass() -> bool {
        false
    }
}

pub(crate) type GrassMaterial = ExtendedMaterial<StandardMaterial, GrassWind>;

impl Plugin for GrassPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "grass.wesl");
        app.add_plugins(MaterialPlugin::<GrassMaterial>::default())
            .add_systems(Startup, prepare_trails)
            .add_systems(
                Update,
                (draw_grass, update_trails, crate::crops::draw_crops)
                    .after(crate::terrain::refresh_foundations),
            );
    }
}

#[derive(Default)]
pub(crate) struct GrassPatch {
    focus: Option<Vec2>,
    quality: Option<crate::graphics::Quality>,
    entity: Option<Entity>,
    live_clearance: Option<Clearance>,
    landscape: Option<(u32, u32, u32)>,
    gallery: Option<(Vec2, Vec2)>,
    /// The painted ground it grows on, and whether the flowers are out.
    season: Option<(u32, bool)>,
}

pub(crate) fn draw_grass(
    mut commands: Commands,
    graphics: Res<Graphics>,
    quality: Res<crate::graphics::Quality>,
    options: Res<crate::renderer_options::RendererOptions>,
    scene: Res<WorldScene>,
    session: Option<NonSend<Session>>,
    camera: Single<&Orbit>,
    mut patch: Local<GrassPatch>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<GrassMaterial>>,
    motion: Res<atmosphere::SceneMotion>,
    trails: Res<GrassTrails>,
    (gallery, others, paint): (
        Option<Res<crate::landmarks::LandmarkShot>>,
        Res<crate::scene::lands::OtherClearings>,
        Res<crate::paint_map::PaintMap>,
    ),
) {
    if graphics.software {
        return;
    }
    let quality = options.resolve(
        *quality,
        &graphics,
        crate::renderer_options::Group::Vegetation,
    );
    let (radius, _, _) = quality.grass_budget();
    if session
        .as_ref()
        .is_some_and(|session| atmosphere::snow(session.world().tick()) > 0.4)
    {
        if let Some(entity) = patch.entity.take() {
            commands.entity(entity).despawn();
        }
        patch.focus = None;
        return;
    }
    let focus = camera.centre().xz();
    let gallery = gallery.as_ref().map(|view| view.grass_patch());
    let landscape = session.as_ref().map(|session| {
        let world = session.world();
        (world.terrain_version(), world.building_count(), others.version)
    });
    // Flowers from spring until the leaves turn.
    let blooming = session.as_ref().is_none_or(|session| {
        let tick = session.world().tick();
        atmosphere::autumn(tick) < 0.35 && atmosphere::snow(tick) <= 0.0
    });
    let season = Some((paint.grown, blooming));
    if !scene.is_changed()
        && patch.season == season
        && patch.quality == Some(quality)
        && landscape == patch.landscape
        && gallery == patch.gallery
        && patch
            .focus
            .is_some_and(|old| old.distance_squared(focus) < (radius * 0.2).powi(2))
    {
        return;
    }
    if landscape != patch.landscape {
        patch.live_clearance = session
            .as_ref()
            .map(|session| Clearance::new(session.world()));
        patch.landscape = landscape;
    }
    patch.focus = Some(focus);
    patch.quality = Some(quality);
    patch.gallery = gallery;
    patch.season = season;
    let masks = patch
        .live_clearance
        .as_ref()
        .unwrap_or_else(|| scene.clearance());
    let mesh = grass_mesh(&scene, focus, (masks, &others), quality, gallery, (&paint, blooming));
    if mesh.count_vertices() == 0 {
        if let Some(entity) = patch.entity.take() {
            commands.entity(entity).despawn();
        }
        return;
    }
    if let Some(entity) = patch.entity {
        commands.entity(entity).insert(Mesh3d(meshes.add(mesh)));
    } else {
        let material = materials.add(trails.material(&motion));
        patch.entity = Some(
            commands
                .spawn((
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(material),
                    Transform::IDENTITY,
                    NotShadowCaster,
                ))
                .id(),
        );
    }
}

fn grass_mesh(
    scene: &WorldScene,
    focus: Vec2,
    (masks, others): (&Clearance, &crate::scene::lands::OtherClearings),
    quality: crate::graphics::Quality,
    gallery: Option<(Vec2, Vec2)>,
    (paint, blooming): (&crate::paint_map::PaintMap, bool),
) -> Mesh {
    let (radius, max_tufts, cell_size) = quality.grass_budget();
    let ground = scene.ground();
    let origin = ground.origin();
    let focus = focus + origin;
    let low = ((focus - Vec2::splat(radius)) / cell_size)
        .floor()
        .as_ivec2();
    let high = ((focus + Vec2::splat(radius)) / cell_size)
        .ceil()
        .as_ivec2();
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    let mut anchors = Vec::new();
    let mut wind = Vec::new();
    let blades = clump(matches!(
        quality,
        crate::graphics::Quality::High | crate::graphics::Quality::Ultra
    ));
    let mut tufts = Vec::new();
    for z in low.y..=high.y {
        for x in low.x..=high.x {
            let random = |seed| hash(x, z, seed);
            let point = Vec2::new(x as f32 + random(1), z as f32 + random(2)) * cell_size;
            let distance = point.distance(focus);
            if distance > radius {
                continue;
            }
            let drift = (point.x * 0.09 + (point.y * 0.05).sin() * 2.0).sin()
                * (point.y * 0.08 - point.x * 0.03).cos()
                * 0.5
                + 0.5;
            // Painted meadow grows thicker than the open ground, and nothing on painted earth.
            let kind = paint.kind_at(point);
            let (thick, height_of) = match kind {
                1 | 6 => (0.7, 0.95),
                2 => (0.85, 1.25),
                7 => (0.25, 0.55),
                kind if crate::paint_map::is_bare(kind) => continue,
                _ => (0.12 + drift * 0.5, 0.55 + drift * 0.45),
            };
            let density = thick * (1.0 - 0.88 * atmosphere::smooth(42.0, 64.0, distance));
            if random(3) > density {
                continue;
            }
            let local = point - origin;
            let Some((height, ground_color)) = ground.grass_sample(local, kind > 0) else {
                continue;
            };
            let ground_color = match crate::paint_map::colour(kind).map(|painted| painted.to_linear().to_vec3()) {
                // a dry meadow is straw, not the yellow of its ground
                Some(painted) if kind == 2 => painted.lerp(STRAW, 0.35),
                Some(painted) => painted,
                None => ground_color,
            };
            if masks.blocked(point)
                || others.bars_grass(point)
                || gallery.is_some_and(|(centre, radii)| {
                    ((local - centre) / radii).length_squared() < 1.0
                })
            {
                continue;
            }
            let fade = 1.0 - ((distance - radius * 0.75) / (radius * 0.25)).max(0.0);
            let tall = height_of * (0.7 + random(4) * 0.6) * fade;
            let wide = 0.8 + random(6) * 0.7;
            let angle = random(5) * std::f32::consts::TAU;
            let rotation = Quat::from_rotation_y(angle);
            let root = Vec3::new(local.x, height - 0.05, local.y);
            let grey = ground_color.dot(Vec3::new(0.2126, 0.7152, 0.0722));
            let color = ground_color.lerp(Vec3::splat(grey), 0.18) * (0.9 + random(7) * 0.16);
            // Here and there a tuft with flowers; close together in a painted flower meadow.
            let share = match kind {
                6 => 0.62,
                2 => 0.12,
                7 => 0.0,
                _ => 0.085 * atmosphere::smooth(0.35, 0.7, drift),
            };
            let bloom = (blooming && distance < BLOOM_REACH && random(8) < share)
                .then(|| BLOOMS[(random(9) * BLOOMS.len() as f32) as usize % BLOOMS.len()]);
            tufts.push((distance, point, root, rotation, color, wide, tall, angle, bloom));
        }
    }
    if tufts.len() > max_tufts {
        tufts.select_nth_unstable_by(max_tufts, |a, b| a.0.total_cmp(&b.0));
        tufts.truncate(max_tufts);
    }
    let heads = flower_heads();
    for (_, point, root, rotation, color, wide, tall, angle, bloom) in tufts {
        for (position, shade) in &blades {
            let part = *position * Vec3::new(wide, tall, wide);
            positions.push((root + rotation * part).to_array());
            colors.push((color * *shade).extend(wide).to_array());
            anchors.push(point.to_array());
            wind.push([position.y, angle]);
        }
        let Some(petals) = bloom else { continue };
        for (position, part) in &heads {
            // The flowers keep their size, whatever the grass round them does.
            let at = *position * Vec3::new(wide, 0.55 + tall * 0.45, wide);
            positions.push((root + rotation * at).to_array());
            let shade = match part {
                Head::Stem => color * 0.7,
                Head::Heart => Vec3::new(0.76, 0.48, 0.05),
                Head::Petal(light) => petals * *light,
            };
            colors.push(shade.extend(wide).to_array());
            anchors.push(point.to_array());
            wind.push([position.y, angle]);
        }
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, anchors)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, wind)
}

/// The straw that dry meadow grass leans to.
const STRAW: Vec3 = Vec3::new(0.60, 0.47, 0.17);
/// How far from the view's middle single flowers are drawn; the ground shows them further off.
const BLOOM_REACH: f32 = 90.0;
/// Daisies, buttercups, clover and poppies (linear colours), the common ones more than once.
const BLOOMS: [Vec3; 6] = [
    Vec3::new(0.86, 0.84, 0.74),
    Vec3::new(0.86, 0.84, 0.74),
    Vec3::new(0.88, 0.60, 0.04),
    Vec3::new(0.88, 0.60, 0.04),
    Vec3::new(0.66, 0.24, 0.42),
    Vec3::new(0.62, 0.05, 0.03),
];

#[derive(Clone, Copy)]
enum Head {
    Stem,
    Heart,
    Petal(f32),
}

/// Three flowers on their stems: shallow cups of six petals round a yellow heart.
fn flower_heads() -> Vec<(Vec3, Head)> {
    const PETALS: usize = 6;
    let mut parts = Vec::with_capacity(3 * (3 + PETALS * 3));
    for (turn, away, height, size) in [(0.4, 0.13, 1.02, 0.085), (2.6, 0.24, 0.84, 0.075), (4.5, 0.2, 0.93, 0.07)] {
        let out = Vec3::new(f32::cos(turn), 0.0, f32::sin(turn));
        let side = out.cross(Vec3::Y);
        let top = out * away + Vec3::Y * height;
        let foot = out * away * 0.4;
        parts.extend([foot - side * 0.012, foot + side * 0.012, top].map(|at| (at, Head::Stem)));
        // The cup leans out, so it shows from above and from the side.
        let up = (Vec3::Y + out * 0.55).normalize();
        let across = up.cross(side).normalize();
        let rim = |step: usize| {
            let angle = step as f32 / PETALS as f32 * std::f32::consts::TAU;
            top + (side * angle.cos() + across * angle.sin()) * size + up * size * 0.3
        };
        for petal in 0..PETALS {
            let light = if petal % 2 == 0 { 1.0 } else { 0.84 };
            parts.extend([
                (top, Head::Heart),
                (rim(petal), Head::Petal(light)),
                (rim(petal + 1), Head::Petal(light)),
            ]);
        }
    }
    parts
}

fn hash(x: i32, z: i32, salt: i32) -> f32 {
    let value =
        (f64::from(x) * 127.1 + f64::from(z) * 311.7 + f64::from(salt) * 74.7).sin() * 43_758.5453;
    (value - value.floor()) as f32
}

fn clump(curved: bool) -> Vec<(Vec3, Vec3)> {
    let mut seed = 7u64;
    let mut random = || {
        seed = (seed * 16_807) % 2_147_483_647;
        seed as f32 / 2_147_483_647.0
    };
    let mut blade = Vec::with_capacity(if curved { 81 } else { 27 });
    for i in 0..9 {
        let angle = i as f32 / 9.0 * std::f32::consts::TAU + random() * 0.6;
        let r = 0.05 + random() * 0.12;
        let w = 0.07 + random() * 0.05;
        let h = 0.55 + random() * 0.45;
        let lean = 0.12 + random() * 0.3;
        let axis = Vec3::new(angle.cos(), 0.0, angle.sin());
        let across = Vec3::new((angle + 1.57).cos(), 0.0, (angle + 1.57).sin());
        let centre = r * axis;
        let tip = 0.85 + random() * 0.2;
        let left = (centre - w * across, Vec3::splat(0.45));
        let right = (centre + w * across, Vec3::splat(0.45));
        let apex = (
            centre + lean * axis + Vec3::Y * h,
            Vec3::new(1.06, 1.03, 0.84) * tip,
        );
        if curved {
            let middle = centre + lean * 0.32 * axis + Vec3::Y * h * 0.58;
            let mid_left = (middle - w * 0.62 * across, Vec3::splat(0.77));
            let mid_right = (middle + w * 0.62 * across, Vec3::splat(0.82));
            blade.extend([
                left, right, mid_left, mid_left, right, mid_right, mid_left, mid_right, apex,
            ]);
        } else {
            blade.extend([left, right, apex]);
        }
    }
    blade
}

const TRAIL_SIZE: usize = 96;
const TRAIL_STEP: f32 = 0.42;
const TRAIL_EDGE: f32 = TRAIL_SIZE as f32 * TRAIL_STEP;

#[derive(Resource)]
pub(crate) struct GrassTrails {
    texture: Handle<Image>,
    grid: Handle<ShaderBuffer>,
    origin: Option<Vec2>,
    positions: BTreeMap<Entity, Vec2>,
    update_in: f32,
}

impl GrassTrails {
    pub(crate) fn material(&self, motion: &atmosphere::SceneMotion) -> GrassMaterial {
        GrassMaterial {
            base: StandardMaterial {
                cull_mode: None,
                perceptual_roughness: 1.0,
                opaque_render_method: OpaqueRendererMethod::Forward,
                ..default()
            },
            extension: GrassWind {
                clock: motion.buffer.clone(),
                trail_grid: self.grid.clone(),
                trail: self.texture.clone(),
            },
        }
    }
}

fn prepare_trails(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let mut image = Image::new(
        bevy::render::render_resource::Extent3d {
            width: TRAIL_SIZE as u32,
            height: TRAIL_SIZE as u32,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        vec![0; TRAIL_SIZE * TRAIL_SIZE],
        bevy::render::render_resource::TextureFormat::R8Unorm,
        RenderAssetUsages::default(),
    );
    image.sampler = bevy::image::ImageSampler::linear();
    commands.insert_resource(GrassTrails {
        texture: images.add(image),
        grid: buffers.add(ShaderBuffer::from(vec![[0.0_f32; 4]])),
        origin: None,
        positions: BTreeMap::new(),
        update_in: 0.0,
    });
}

fn update_trails(
    quality: Res<crate::graphics::Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    time: Res<Time>,
    camera: Single<&Orbit>,
    figures: Query<(Entity, &Transform, &Visibility), With<crate::figure::Figure>>,
    mut trails: ResMut<GrassTrails>,
    mut images: ResMut<Assets<Image>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    if options.resolve(
        *quality,
        &graphics,
        crate::renderer_options::Group::Vegetation,
    ) != crate::graphics::Quality::Ultra
    {
        if trails.origin.take().is_some()
            && let Some(mut grid) = buffers.get_mut(&trails.grid)
        {
            grid.clear();
            grid.extend([[0.0_f32; 4]]);
        }
        trails.positions.clear();
        return;
    }
    trails.update_in -= time.delta_secs();
    if trails.update_in > 0.0 {
        return;
    }
    trails.update_in = 0.085;
    let centre = camera.centre().xz();
    let origin = (centre / 10.0).floor() * 10.0 - Vec2::splat(TRAIL_EDGE * 0.5);
    let Some(mut image) = images.get_mut(&trails.texture) else {
        return;
    };
    let Some(data) = image.data.as_mut() else {
        return;
    };
    if trails.origin != Some(origin) {
        data.fill(0);
        trails.origin = Some(origin);
        if let Some(mut grid) = buffers.get_mut(&trails.grid) {
            grid.clear();
            grid.extend([[origin.x, origin.y, TRAIL_EDGE, 1.0]]);
        }
    }
    for pixel in data.iter_mut() {
        *pixel = pixel.saturating_sub(20);
    }
    let mut next = BTreeMap::new();
    for (entity, transform, visibility) in &figures {
        if *visibility == Visibility::Hidden {
            continue;
        }
        let at = transform.translation.xz();
        let pixel = ((at - origin) / TRAIL_STEP).floor().as_ivec2();
        if pixel.min_element() < 1 || pixel.max_element() >= TRAIL_SIZE as i32 - 1 {
            continue;
        }
        next.insert(entity, at);
        if trails
            .positions
            .get(&entity)
            .is_none_or(|old| old.distance_squared(at) < 0.0025)
        {
            continue;
        }
        for dy in -1..=1 {
            for dx in -1..=1 {
                let i = (pixel.y + dy) as usize * TRAIL_SIZE + (pixel.x + dx) as usize;
                let pressure = if dx == 0 && dy == 0 { 255 } else { 135 };
                data[i] = data[i].max(pressure);
            }
        }
    }
    trails.positions = next;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_squares_where_something_was_built_count_as_changed() {
        let mask = |x: f32, z: f32, radius| Mask { a: Vec2::new(x, z), b: Vec2::new(x, z), radius };
        let village = |masks: &[Mask]| {
            let mut clearance = Clearance::default();
            masks.iter().for_each(|mask| clearance.add(*mask));
            clearance
        };
        let old = village(&[mask(100.0, 100.0, 5.0), mask(-300.0, 40.0, 5.0)]);
        assert!(village(&[mask(100.0, 100.0, 5.0), mask(-300.0, 40.0, 5.0)]).since(&old).none());
        let new = village(&[mask(100.0, 100.0, 5.0), mask(500.0, 40.0, 5.0)]);
        let mut changed = new.since(&old);
        let near = |changed: &Cleared, x: f32, z: f32| changed.within(Vec2::new(x - 20.0, z - 20.0), Vec2::new(x + 20.0, z + 20.0));
        assert!(near(&changed, 500.0, 40.0) && near(&changed, -300.0, 40.0), "what came and what went");
        assert!(!near(&changed, 100.0, 100.0) && !near(&changed, 0.0, 0.0));
        changed.add(Cleared::All);
        assert!(near(&changed, 0.0, 0.0));
        let grove = Clearance { groves: vec![[0.0, 0.0, 9.0]], ..village(&[mask(100.0, 100.0, 5.0)]) };
        assert_eq!(grove.since(&old), Cleared::All);
    }
}
