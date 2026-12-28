//! The placement ghost. While a building is chosen, a see-through copy of it stands under the
//! pointer on a ring that follows the ground: green where it can be built, red with a cross in it
//! where it cannot (so that the mark does not depend on telling the two colours apart).
//! Red rings mark whatever is in the way, and a short note beside the pointer says why. Ground
//! brushes (paint, planting, levelling) show their reach as a ring too.

use bevy::{
    asset::RenderAssetUsages,
    gltf::Gltf,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use game_core::footprint_of;

use crate::{
    afloat::Afloat,
    construction::ConstructionMenu,
    ground_tools::{ADDED, BrushView, CUT, GroundUnder, in_units},
    placement::{self, BRIDGE, ROAD, RoadPlan, Target},
    scene::{ModelLibrary, WorldScene},
    session::{Session, refusal},
    stroke_ghost::{Look, Piece, Shape},
};

const OK: Color = Color::srgba(0.36, 0.86, 0.42, 0.42);
const BAD: Color = Color::srgba(0.92, 0.25, 0.2, 0.42);
pub(crate) const OK_RING: [f32; 4] = [0.45, 0.95, 0.5, 0.95];
pub(crate) const BAD_RING: [f32; 4] = [1.0, 0.3, 0.24, 0.95];
const BRUSH_RING: [f32; 4] = [0.96, 0.86, 0.55, 0.9];
const OBSTACLE_RING: [f32; 4] = [1.0, 0.22, 0.16, 0.85];
const NODE_RING: [f32; 4] = [0.98, 0.93, 0.72, 0.8];
const REACH_RING: [f32; 4] = [0.96, 0.78, 0.36, 0.7];
const JOIN_RING: [f32; 4] = [1.0, 0.88, 0.54, 0.94];
const GROW_RING: [f32; 4] = [0.62, 1.0, 0.69, 0.94];
const NO_ROOM_RING: [f32; 4] = [1.0, 0.54, 0.35, 0.94];
const AREA_LINE: [f32; 4] = [1.0, 0.74, 0.25, 0.94];
const ROAD_LINE: [f32; 4] = [0.95, 0.87, 0.6, 0.75];
const ROAD_BAD: [f32; 4] = [1.0, 0.42, 0.3, 0.75];
const BUILDERS_YARD: u8 = 20;
/// How far from its hut a forester plants.
const FORESTER_REACH: f32 = 60.0;

pub struct GhostPlugin;

impl Plugin for GhostPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .init_resource::<GhostPreview>()
            .init_resource::<HeldPointer>()
            .init_resource::<HeldStroke>()
            .add_systems(Update, hold_stroke.after(preview).before(update_ghost))
            .add_systems(First, hold_pointer)
            .add_systems(Update, (preview, update_ghost, paint_ghost_parts).chain())
            .add_systems(Update, show_chosen);
    }
}

/// `--ghost KIND`: chooses that building at the start and holds the pointer near the middle of
/// the window (or where `--pointer` says), so a headless capture shows the ghost.
#[derive(Resource, Default)]
pub(crate) struct GhostPreview(pub Option<u8>);

/// `--pointer X Y`: holds the pointer at that share of the window, so a headless capture shows what
/// comes up there.
#[derive(Resource, Default)]
pub(crate) struct HeldPointer(pub Option<Vec2>);

/// `--stroke SHAPE X Y`: with `--ghost`, the pen has gone down at that share of the window, so a
/// capture shows the stroke from there to the pointer.
#[derive(Resource, Default)]
pub(crate) struct HeldStroke(pub Option<(crate::pen::Shape, Vec2)>);

fn hold_stroke(
    held: Res<HeldStroke>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    scene: Res<WorldScene>,
    mut pen: ResMut<crate::pen::Pen>,
    mut buttons: ResMut<ButtonInput<MouseButton>>,
) {
    let Some((shape, share)) = held.0 else {
        return;
    };
    // (letting go would build it)
    buttons.press(MouseButton::Left);
    let at = share * window.size();
    if let Ok(ray) = camera.0.viewport_to_world(camera.1, at)
        && let Some(ground) = scene.ground().pick(ray)
    {
        pen.shape = shape;
        pen.start = Some((ground, at));
    }
}

fn hold_pointer(held: Res<HeldPointer>, mut window: Single<&mut Window>) {
    let Some(share) = held.0 else { return };
    let at = share * window.size();
    if window.cursor_position() != Some(at) {
        window.set_cursor_position(Some(at));
    }
}

fn preview(
    preview: Res<GhostPreview>,
    held: Res<HeldPointer>,
    session: Option<NonSendMut<Session>>,
    mut window: Single<&mut Window>,
) {
    let (Some(kind), Some(mut session)) = (preview.0, session) else {
        return;
    };
    if !session.is_village() {
        return;
    }
    if session.placing().is_none() {
        session.choose_building(kind);
    }
    let centre = held.0.unwrap_or(Vec2::new(0.4, 0.55)) * window.size();
    if window.cursor_position() != Some(centre) {
        window.set_cursor_position(Some(centre));
    }
}

/// How far a gate or tower going into a wall is drawn before the wall it replaces, which would
/// hide it: the depth's last bits, about a fifth of the way to the camera.
const THROUGH_THE_WALL: f32 = 2_500_000.0;

/// Why most of the pieces that cannot be laid cannot.
fn main_refusal(kind: u8, codes: &[i32]) -> Option<&'static str> {
    let mut counts = std::collections::BTreeMap::<i32, usize>::new();
    for &code in codes.iter().filter(|&&code| code != 0) {
        *counts.entry(code).or_default() += 1;
    }
    let (&code, _) = counts.iter().max_by_key(|(_, count)| **count)?;
    Some(refusal(kind, code))
}

fn lower_first(words: &str) -> String {
    let mut letters = words.chars();
    letters
        .next()
        .map(|first| first.to_lowercase().chain(letters).collect())
        .unwrap_or_default()
}

#[derive(Resource)]
struct GhostMaterials {
    model: Handle<StandardMaterial>,
}

/// The see-through copy of the chosen building (a tower in a wall is its top alone).
#[derive(Component, PartialEq)]
struct GhostModel(u8, bool);

/// A plain box in the place of a model that was not read yet.
#[derive(Component)]
struct StandIn;

#[derive(Component)]
struct GhostRings;

/// The see-through shape of a whole stroke, or of the wall that closes up to a gate or tower.
#[derive(Component)]
struct StrokeShape;

#[derive(Component)]
struct ChosenRings;

#[derive(Component)]
#[require(Afloat)]
struct GhostNote;

fn setup(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let model = materials.add(StandardMaterial {
        base_color: OK,
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.8,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    commands.insert_resource(GhostMaterials { model });
    let ring_material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        depth_bias: NEARER,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        GhostRings,
        // A placeholder ring (hidden until used): an empty mesh would warn every frame.
        Mesh3d(meshes.add(ring_mesh(&[(Vec2::ZERO, 1.0, [0.0; 4])], &|_| None))),
        MeshMaterial3d(ring_material.clone()),
        NotShadowCaster,
        Transform::default(),
        Visibility::Hidden,
    ));
    commands.spawn((
        StrokeShape,
        Mesh3d(meshes.add(ring_mesh(&[(Vec2::ZERO, 1.0, [0.0; 4])], &|_| None))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            depth_bias: NEARER,
            double_sided: true,
            cull_mode: None,
            ..default()
        })),
        NotShadowCaster,
        Transform::default(),
        Visibility::Hidden,
    ));
    commands.spawn((
        ChosenRings,
        Mesh3d(meshes.add(ring_mesh(&[(Vec2::ZERO, 1.0, [0.0; 4])], &|_| None))),
        MeshMaterial3d(ring_material),
        NotShadowCaster,
        Transform::default(),
        Visibility::Hidden,
    ));
    commands.spawn((
        GhostNote,
        Text::new(""),
        TextFont::from_font_size(14.0),
        TextColor(Color::srgb_u8(238, 224, 193)),
        BackgroundColor(Color::srgba_u8(46, 37, 26, 225)),
        Node {
            position_type: PositionType::Absolute,
            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        },
        GlobalZIndex(5),
        Visibility::Hidden,
    ));
}

/// What is marked on the ground as chosen.
#[derive(PartialEq, Clone, Default)]
struct Chosen {
    group: Vec<crate::session::BuildingKey>,
    building: Option<crate::session::BuildingKey>,
    ruin: Option<crate::session::RuinKey>,
    place: Option<Vec2>,
    planting: Option<Vec2>,
    /// The building the pointer rests on: how far it reaches is shown too.
    pointed: Option<crate::session::BuildingKey>,
    /// The pointer is on the Upgrade button.
    upgrading: bool,
}

/// Rings round what is chosen: a building with how far it reaches, several buildings, a ruin or
/// a wild place (main.ts `selRing` and `covRefocus`).
fn show_chosen(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    photo: Res<crate::photo::Photo>,
    close: Res<crate::close_camera::CloseCamera>,
    upgrade: Res<crate::construction::UpgradePointed>,
    under: Res<crate::field_pointer::UnderPointer>,
    mut meshes: ResMut<Assets<Mesh>>,
    rings: Single<(&Mesh3d, &mut Visibility), With<ChosenRings>>,
    mut drawn: Local<Option<(u64, Chosen)>>,
) {
    let (mesh, mut visibility) = rings.into_inner();
    let session = session.filter(|_| !photo.on && !close.active());
    let chosen = session.as_ref().map(|session| Chosen {
        group: session.group().to_vec(),
        building: session.selected(),
        ruin: session.selected_ruin(),
        place: session.selected_place().map(|place| place.at),
        planting: session.picking_zone(),
        pointed: under.building().filter(|key| session.selected() != Some(*key)),
        upgrading: upgrade.0,
    });
    let (Some(session), Some(chosen)) = (session, chosen.filter(|chosen| *chosen != default()))
    else {
        visibility.set_if_neq(Visibility::Hidden);
        *drawn = None;
        return;
    };
    let now = (session.revision(), chosen);
    if drawn.as_ref() == Some(&now) {
        return;
    }
    let ground = scene.ground();
    let outlines: Vec<Ring> = chosen_rings(&session, &now.1)
        .into_iter()
        .map(|(at, radius, colour)| (at - ground.origin(), radius, colour))
        .collect();
    if outlines.is_empty() {
        visibility.set_if_neq(Visibility::Hidden);
    } else if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
        let decks = decks(session.world(), ground.origin());
        *mesh = ring_mesh(&outlines, &|at| over_water(ground.height(at)?, at, &decks));
        visibility.set_if_neq(Visibility::Inherited);
    }
    *drawn = Some(now);
}

/// Drawbridges, waterwheels and fishing huts stand over water: where, how wide and at what
/// height (render/ringheight.ts).
fn decks(world: &game_core::World, origin: Vec2) -> Vec<(Vec2, f32, f32)> {
    world
        .buildings_flat()
        .chunks_exact(10)
        .filter(|row| matches!(row[0] as u8, 23 | 29 | 41))
        .map(|row| {
            let radius = game_core::footprint(row[0] as u8, row[1] as u8) + 1.8;
            (Vec2::new(row[2], row[3]) - origin, radius, row[5])
        })
        .collect()
}

/// A ring lies on the water and on such a building's own floor, not on the bed under them.
fn over_water(ground: f32, at: Vec2, decks: &[(Vec2, f32, f32)]) -> Option<f32> {
    let deck = decks
        .iter()
        .filter(|(middle, radius, _)| middle.distance_squared(at) < radius * radius)
        .map(|deck| deck.2)
        .fold(0.0, f32::max);
    Some(ground.max(deck))
}

/// The outline of the bigger building while the pointer is on the Upgrade button: green when
/// there is room, else with the neighbours in the way marked red (main.ts `showUpgradeOutline`).
fn grown(session: &Session) -> Vec<Ring> {
    let Some((index, tier)) = session.inspect_building() else {
        return Vec::new();
    };
    let world = session.world();
    let flat = world.buildings_flat();
    let ring = |index: u32, tier: Option<u8>, colour| {
        let row = &flat[index as usize * 10..];
        let radius = game_core::footprint(row[0] as u8, tier.unwrap_or(row[1] as u8)) + 1.1;
        (Vec2::new(row[2], row[3]), radius, colour)
    };
    let kind = flat[index as usize * 10] as u8;
    let bigger = tier < game_core::max_tier(kind)
        && game_core::footprint(kind, tier + 1) > game_core::footprint(kind, tier) + 0.01;
    if !bigger {
        return Vec::new();
    }
    let blockers = world.upgrade_blockers(index);
    let colour = if blockers.is_empty() { GROW_RING } else { NO_ROOM_RING };
    let mut rings = vec![ring(index, Some(tier + 1), colour)];
    rings.extend(blockers.into_iter().map(|other| ring(other, None, OBSTACLE_RING)));
    rings
}

/// The road anchors a new building would get (render/anchorghost.ts): each of its nodes, the road
/// it would join there, and the door that a stub of road leads from. Scene coordinates.
fn anchors(
    world: &game_core::World,
    kind: u8,
    cell: IVec2,
    rotation: u8,
) -> Vec<(Vec2, Option<Vec2>, Option<Vec2>)> {
    let origin = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
    let at = cell.as_vec2();
    let place = at + origin;
    let flat = world.node_preview(kind, 0, place.x, place.y, rotation & 7);
    let nodes: Vec<Vec2> =
        flat.chunks_exact(2).map(|node| Vec2::new(node[0], node[1]) - origin).collect();
    let door = (nodes.len() == 1 && kind != 23).then(|| {
        let door = game_core::doors::door_info(kind, 0);
        let turn = Vec2::from_angle(-f32::from(rotation & 7) * std::f32::consts::FRAC_PI_4);
        at + turn.rotate(Vec2::new(door[0], door[1]))
    });
    nodes
        .into_iter()
        .map(|node| {
            let near = node.round().as_ivec2();
            let snap = world.road_snap(near.x, near.y);
            let joins = (snap.len() == 4).then(|| Vec2::new(snap[0], snap[1]));
            (node, joins, door.filter(|door| door.distance(node) > 0.3))
        })
        .collect()
}

/// The rings of `chosen`, in map coordinates.
fn chosen_rings(session: &Session, chosen: &Chosen) -> Vec<Ring> {
    let world = session.world();
    let flat = world.buildings_flat();
    let round = |index: u32| {
        let row = &flat[index as usize * 10..];
        let radius = game_core::footprint(row[0] as u8, row[1] as u8) + 1.1;
        (Vec2::new(row[2], row[3]), radius, BRUSH_RING)
    };
    let mut rings: Vec<Ring> = Vec::new();
    if !chosen.group.is_empty() {
        rings.extend(session.group_indices().into_iter().map(round));
    } else if let Some((index, tier)) = chosen.building.and_then(|_| session.inspect_building()) {
        let ring = round(index);
        rings.push(ring);
        let kind = flat[index as usize * 10] as u8;
        for (radius, effect) in crate::reach::radii(world, index, kind, tier) {
            rings.push((ring.0, radius, crate::reach::colour(effect)));
        }
    } else if let Some(key) = chosen.ruin {
        let ruins = world.ruins_flat();
        let radius = ruins
            .chunks_exact(6)
            .find(|ruin| crate::session::RuinKey::of(ruin) == key)
            .map(|ruin| ruin[2] + 1.1);
        rings.extend(radius.map(|radius| (key.at, radius, BRUSH_RING)));
    } else if let Some(place) = session.selected_place() {
        let radius = crate::wild_art::PLACE_RADIUS.get(usize::from(place.kind)).copied().unwrap_or(2.2);
        rings.push((place.at, radius, BRUSH_RING));
    }
    if let Some((key, (index, tier))) =
        chosen.pointed.and_then(|key| Some((key, session.find_building(key)?)))
    {
        let row = &flat[index as usize * 10..];
        for (radius, effect) in crate::reach::radii(world, index, key.kind, tier) {
            let [r, g, b, a] = crate::reach::colour(effect);
            rings.push((Vec2::new(row[2], row[3]), radius, [r, g, b, a * 0.75]));
        }
    }
    if let Some(at) = chosen.planting {
        rings.push((at, FORESTER_REACH, REACH_RING));
    }
    if chosen.upgrading {
        rings.extend(grown(session));
    }
    rings
}

/// One ring on the ground: centre and radius (village coordinates) and its colour. A ring of
/// full strength (alpha 0.95 or more) also fills its disc faintly; fainter rings are outlines.
pub(crate) type Ring = (Vec2, f32, [f32; 4]);

/// A flat ribbon for each ring, lifted a little off the ground at every step so it hugs slopes.
pub(crate) fn ring_mesh(rings: &[Ring], height: &dyn Fn(Vec2) -> Option<f32>) -> Mesh {
    outline_mesh(rings, &[], &[], height)
}

/// A flat band along a line on the ground: its points, width and colour.
type Line = (Vec<Vec2>, f32, [f32; 4]);

/// Whether the ground is levelled under this kind, so its ghost stands at the pad's height
/// (main.ts `NOPAD` are the kinds that follow the ground).
fn on_a_pad(kind: u8) -> bool {
    !matches!(kind, 2 | 21 | 22 | 24 | 32 | 33 | 34 | 37 | 38)
}

/// A level disc in the air or in the ground: its middle, radius, height and colour.
type Disc = (Vec2, f32, f32, [f32; 4]);

/// The mark of what is chosen, from its middle outward (render/selection.ts): a soft disc that
/// grows into a bright rim and fades out. Each band: how far out, how strong, how light.
const MARK: [(f32, f32, f32); 6] = [
    (0.0, 0.1, 0.0),
    (0.72, 0.18, 0.0),
    (0.86, 0.5, 0.1),
    (0.93, 1.0, 0.4),
    (0.98, 0.85, 0.0),
    (1.04, 0.0, 0.0),
];
/// The four short strokes just inside the rim.
const TICK: [(f32, f32, f32); 2] = [(0.79, 1.05, 0.6), (0.83, 1.05, 0.6)];

/// Whether a ring marks a thing that is chosen or in the way (and not a reach or a node).
fn marks(radius: f32, colour: [f32; 4]) -> bool {
    radius > 1.5 && (0.8..0.95).contains(&colour[3])
}

/// Whether a ring says no: it gets a cross as well as its colour.
fn says_no(radius: f32, colour: [f32; 4]) -> bool {
    radius > 0.75 && [BAD_RING, OBSTACLE_RING, NO_ROOM_RING].contains(&colour)
}

/// The two strokes of the cross in a ring, as bands on the ground.
fn cross(centre: Vec2, radius: f32, [r, g, b, _]: [f32; 4]) -> [Line; 2] {
    [0.25, 0.75].map(|turn| {
        let arm = Vec2::from_angle(turn * std::f32::consts::PI) * radius * 0.62;
        let points = (0..=12).map(|step| centre + arm * (step as f32 / 6.0 - 1.0)).collect();
        (points, (radius * 0.16).clamp(0.22, 0.9), [r, g, b, 0.9])
    })
}

/// Rings and lines lie so far above flat ground, and go up and down with it in pieces no longer than this.
const LIFT: f32 = 0.14;
const PIECE: f32 = 0.9;
/// They are drawn as if they were a little nearer (two to four parts in a thousand), so that from far off no crease of the
/// ground comes through; what stands before them still hides them.
pub(crate) const NEARER: f32 = 16_000.0;

/// Just above the ground, and a little higher where that is steep.
fn above(height: &dyn Fn(Vec2) -> Option<f32>, at: Vec2) -> Option<f32> {
    let here = height(at)?;
    let rise = |by: Vec2| (height(at + by).unwrap_or(here) - here).abs();
    Some(here + LIFT + (rise(Vec2::X * 0.5).max(rise(Vec2::Y * 0.5)) * 0.35).min(0.3))
}

/// The bands of a ring of this size, with more in between where two are far apart.
fn close_bands(bands: &[(f32, f32, f32)], radius: f32) -> Vec<(f32, f32, f32)> {
    let mut all = vec![bands[0]];
    for pair in bands.windows(2) {
        let (a, b) = (Vec3::from(pair[0]), Vec3::from(pair[1]));
        let parts = ((b.x - a.x) * radius / PIECE).ceil().max(1.0) as usize;
        all.extend((1..=parts).map(|k| <(f32, f32, f32)>::from(a.lerp(b, k as f32 / parts as f32))));
    }
    all
}

fn close_points(points: &[Vec2]) -> Vec<Vec2> {
    let mut all: Vec<Vec2> = points.first().copied().into_iter().collect();
    for pair in points.windows(2) {
        let parts = (pair[0].distance(pair[1]) / PIECE).ceil().max(1.0) as usize;
        all.extend((1..=parts).map(|k| pair[0].lerp(pair[1], k as f32 / parts as f32)));
    }
    all
}

fn outline_mesh(
    rings: &[Ring],
    lines: &[Line],
    discs: &[Disc],
    height: &dyn Fn(Vec2) -> Option<f32>,
) -> Mesh {
    const STEPS: usize = 72;
    let mut positions = Vec::new();
    let mut colours = Vec::new();
    let mut indices = Vec::new();
    for &(centre, radius, colour) in rings {
        let fallback = height(centre).unwrap_or(0.0);
        let full = std::f32::consts::TAU;
        let mut arc = |bands: &[(f32, f32, f32)], from: f32, to: f32| {
            let start = positions.len() as u32;
            // (short pieces, that go up and down with the ground: large rings cut through every hill)
            let steps = ((to - from) * radius / PIECE).ceil().max((to - from) / full * STEPS as f32) as usize;
            let bands = close_bands(bands, radius);
            for step in 0..=steps {
                let angle = from + (to - from) * step as f32 / steps as f32;
                let direction = Vec2::from_angle(angle);
                for &(out, strength, light) in &bands {
                    let point = centre + direction * radius * out;
                    let y = above(height, point).unwrap_or(fallback + LIFT);
                    positions.push([point.x, y, point.y]);
                    let bright = |channel: f32| channel + (1.0 - channel) * light;
                    let [r, g, b, a] = colour;
                    colours.push([bright(r), bright(g), bright(b), a * strength]);
                }
            }
            let row = bands.len() as u32;
            for step in 0..steps as u32 {
                for band in 0..row - 1 {
                    let a = start + step * row + band;
                    indices.extend([a, a + row, a + 1, a + 1, a + row, a + row + 1]);
                }
            }
        };
        if marks(radius, colour) {
            arc(&MARK, 0.0, full);
            for corner in 0..4 {
                let middle = (corner as f32 + 0.5) * std::f32::consts::FRAC_PI_2;
                arc(&TICK, middle - 0.16, middle + 0.16);
            }
            continue;
        }
        let half = (radius * 0.1).clamp(0.3, 0.8) * 0.5 / radius;
        arc(&[(1.0 - half, 1.0, 0.0), (1.0 + half, 1.0, 0.0)], 0.0, full);
        // The footprint itself, filled faintly, so the spot reads from far off as in the browser.
        if colour[3] >= 0.95 {
            let strength = 1.0 / colour[3];
            arc(&[(0.0, 0.3 * strength, 0.0), (1.0 - half, 0.18 * strength, 0.0)], 0.0, full);
        }
    }
    let crosses: Vec<Line> = rings
        .iter()
        .filter(|&&(_, radius, colour)| says_no(radius, colour))
        .flat_map(|&(centre, radius, colour)| cross(centre, radius, colour))
        .collect();
    for (points, width, colour) in lines.iter().chain(&crosses) {
        let start = positions.len() as u32;
        let points = &close_points(points);
        for (index, &at) in points.iter().enumerate() {
            let before = points[index.saturating_sub(1)];
            let after = points[(index + 1).min(points.len() - 1)];
            let side = (after - before).normalize_or(Vec2::X).perp() * *width * 0.5;
            for point in [at - side, at + side] {
                let y = above(height, point).or_else(|| above(height, at)).unwrap_or(LIFT);
                positions.push([point.x, y, point.y]);
                colours.push(*colour);
            }
        }
        // A line that cannot be laid is broken into dashes.
        let mut run = 0.0;
        for step in 0..points.len().saturating_sub(1) {
            run += points[step].distance(points[step + 1]);
            if *colour == ROAD_BAD && run % 5.0 > 3.0 {
                continue;
            }
            let a = start + step as u32 * 2;
            indices.extend([a, a + 1, a + 2, a + 2, a + 1, a + 3]);
        }
    }
    // The level that the ground would get, with a curtain down (or up) to the ground as it is, so
    // the earth to add or to cut away is seen from the side as well.
    for &(centre, radius, level, colour) in discs {
        let middle = positions.len() as u32;
        positions.push([centre.x, level + 0.08, centre.y]);
        colours.push(colour);
        let faint = [colour[0], colour[1], colour[2], colour[3] * 0.55];
        for step in 0..=STEPS {
            let angle = step as f32 / STEPS as f32 * std::f32::consts::TAU;
            let point = centre + Vec2::from_angle(angle) * radius;
            let ground = height(point).unwrap_or(level);
            positions.extend([[point.x, level + 0.08, point.y], [point.x, ground, point.y]]);
            colours.extend([colour, faint]);
        }
        for step in 0..STEPS as u32 {
            let a = middle + 1 + step * 2;
            indices.extend([middle, a + 2, a, a, a + 1, a + 2, a + 2, a + 1, a + 3]);
        }
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
    .with_inserted_indices(Indices::U32(indices))
}

#[derive(PartialEq)]
struct Shown {
    cell: IVec2,
    kind: Option<(u8, u8)>,
    target: Option<Target>,
    height: Option<i32>,
    brush: Option<BrushView>,
    revision: u64,
    stroke: Option<Vec<i32>>,
    road: Option<RoadPlan>,
    shape: crate::pen::Shape,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_ghost(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    (window, ui_scale): (Single<&Window>, Res<UiScale>),
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    scene: Res<WorldScene>,
    menu: Res<ConstructionMenu>,
    library: Option<Res<ModelLibrary>>,
    gltfs: Res<Assets<Gltf>>,
    ghost_materials: Res<GhostMaterials>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut models: Query<(Entity, &GhostModel, &mut Transform, Has<StandIn>)>,
    (rings, shape): (
        Single<(&Mesh3d, &mut Visibility), (With<GhostRings>, Without<GhostModel>)>,
        Single<(&Mesh3d, &mut Visibility), (With<StrokeShape>, Without<GhostRings>)>,
    ),
    note: Single<
        (&mut Text, &mut Afloat, &mut Visibility),
        (With<GhostNote>, Without<GhostRings>, Without<StrokeShape>, Without<GhostModel>),
    >,
    (pen, keys, mut under): (
        Res<crate::pen::Pen>,
        Res<ButtonInput<KeyCode>>,
        ResMut<GroundUnder>,
    ),
    mut shown: Local<Option<Shown>>,
) {
    let (ring_mesh_handle, mut ring_visibility) = rings.into_inner();
    let (shape_mesh, mut shape_visibility) = shape.into_inner();
    let (mut text, mut note_place, mut note_visibility) = note.into_inner();
    let placing = session.as_ref().and_then(|session| session.placing());
    let brushing = session.as_ref().is_some_and(|session| session.brush().is_some());
    let cursor = window.cursor_position();
    let at = cursor.and_then(|cursor| {
        let ray = camera.0.viewport_to_world(camera.1, cursor).ok()?;
        scene.ground().pick(ray)
    });
    let (Some(session), Some(at), Some(cursor)) = (session, at, cursor) else {
        shape_visibility.set_if_neq(Visibility::Hidden);
        hide(
            &mut commands,
            &models,
            &mut ring_visibility,
            &mut note_visibility,
        );
        *shown = None;
        return;
    };
    if (placing.is_none() && !brushing) || menu.captures_input() {
        shape_visibility.set_if_neq(Visibility::Hidden);
        hide(
            &mut commands,
            &models,
            &mut ring_visibility,
            &mut note_visibility,
        );
        *shown = None;
        return;
    }
    let cell = (at + 0.5).floor().as_ivec2();
    let world = session.world();
    let brush = session.brush_view(at);
    let now = GroundUnder {
        here: session.height_in_hand().and_then(|_| scene.ground().height(at)),
        patch: brush.as_ref().and_then(|view| view.level).map(|(level, _)| level),
    };
    under.set_if_neq(now);
    // A pen stroke under way: every piece it would lay.
    let free = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    let pen_kind = placing.filter(|(kind, _)| crate::pen::spacing(*kind).is_some());
    let stroke = pen_kind
        .and_then(|(kind, rotation)| {
            let (corners, closed) = pen.outline(at, free)?;
            Some(crate::pen::pieces(kind, rotation, &corners, closed))
        })
        .filter(|pieces| !pieces.is_empty());
    // The road the clicks so far and the pointer would make.
    let road = placing.filter(|(kind, _)| *kind == ROAD).map(|_| {
        let (point, joined) = placement::road_point(world, at);
        let mut corners = pen.path.clone();
        corners.push(point);
        placement::road_plan(world, &corners, [pen.joined || corners.len() == 1 && joined, joined])
    });
    let target = if stroke.is_some() || road.is_some() {
        None
    } else {
        session.placement(at)
    };
    let state = Shown {
        cell,
        kind: placing,
        target,
        height: session.height_in_hand().flatten(),
        brush: brush.clone(),
        revision: session.revision(),
        stroke: stroke.clone(),
        road: road.clone(),
        shape: pen.shape,
    };
    // (on the right of the picture the note stands left of the pointer, clear of the ledger)
    let left = cursor.x > window.width() * 0.55;
    note_place.set_if_neq(Afloat {
        at: cursor / ui_scale.0 + Vec2::new(if left { -18.0 } else { 18.0 }, 16.0),
        anchor: if left { Vec2::X } else { Vec2::ZERO },
    });
    if shown.as_ref() == Some(&state) {
        return;
    }
    let ground = scene.ground();
    let origin = ground.origin();
    let decks = placing.map_or_else(Vec::new, |_| decks(world, origin));
    let height = |point: Vec2| over_water(ground.height(point)?, point, &decks);
    let foot = |point: Vec2| ground.height_afar(point).unwrap_or(0.0).max(0.0);
    let mut shape = Shape::default();
    let mut floor_under = None;
    let mut ring_list: Vec<Ring> = Vec::new();
    let mut lines: Vec<Line> = Vec::new();
    let mut discs: Vec<Disc> = Vec::new();
    // While a road is drawn, the nodes it can join stand out.
    if road.is_some() {
        ring_list.extend(
            world
                .road_nodes_flat()
                .chunks_exact(4)
                .map(|node| Vec2::new(node[0], node[1]) - origin)
                .filter(|node| node.distance(at) < 90.0)
                .map(|node| (node, 0.8, NODE_RING)),
        );
    }
    match placing {
        Some(_) if let Some(road) = &road => {
            for (entity, ..) in &models {
                commands.entity(entity).despawn();
            }
            let blocked = road.blocked();
            ring_list.extend(road.posts.iter().map(|&(post, free)| {
                (post, 0.7, if free { OK_RING } else { BAD_RING })
            }));
            let good = blocked == 0 && road.enough;
            lines.push((road.line.clone(), 1.1, if good { ROAD_LINE } else { ROAD_BAD }));
            text.0 = if pen.path.is_empty() {
                "Click the points of the road. It joins building nodes and other roads; lay it to the castle · Esc cancels"
                    .into()
            } else {
                let mut words = format!("{} points, {} wood", road.posts.len(), road.wood);
                if !road.enough {
                    words += " (not enough wood)";
                }
                if blocked > 0 {
                    words += &format!(" · {blocked} of the points cannot be laid");
                }
                words + " · double-click or Enter builds, Backspace takes the last point back"
            };
            *note_visibility = Visibility::Inherited;
        }
        Some((kind, turn)) if let Some(pieces) = &stroke => {
            for (entity, ..) in &models {
                commands.entity(entity).despawn();
            }
            let codes = placement::stroke_check(world, pieces, state.height);
            let good = codes.iter().filter(|&&code| code == 0).count();
            let laid: Vec<Piece> = pieces
                .chunks_exact(4)
                .zip(&codes)
                .map(|(piece, code)| Piece {
                    at: Vec2::new(piece[1] as f32, piece[2] as f32),
                    turn: piece[3] as u8,
                    ok: *code == 0,
                })
                .collect();
            if let Some(look) = Look::of(kind, turn) {
                shape.stroke(&laid, look, pen.closes(at), &foot);
                let bad = laid.iter().filter(|piece| !piece.ok);
                ring_list.extend(bad.map(|piece| (piece.at, 1.6, OBSTACLE_RING)));
            } else {
                let radius = footprint_of(kind, 0).clamp(0.8, 3.0);
                for piece in &laid {
                    ring_list.push((piece.at, radius, if piece.ok { OK_RING } else { BAD_RING }));
                    if let Some(level) = state.height.filter(|_| piece.ok) {
                        let colour = if kind == placement::RAISE { ADDED } else { CUT };
                        discs.push((piece.at, 1.2, in_units(Some(level)), colour));
                    }
                }
            }
            let action = if pen.shape == crate::pen::Shape::Path {
                "double-click or Enter to build"
            } else {
                "release to build"
            };
            let price = match placement::price(kind, good) {
                price if good > 0 && !price.is_empty() => format!(" · {price}"),
                _ => String::new(),
            };
            let why = main_refusal(kind, &codes);
            text.0 = if good == 0 && let Some(why) = why {
                format!("None of the {} pieces can be laid: {}", codes.len(), lower_first(why))
            } else {
                let why = why.map_or(String::new(), |why| format!(" ({})", lower_first(why)));
                format!(
                    "{good} of {} pieces can be laid{why}{price} · {action} · Alt = any angle",
                    codes.len()
                )
            };
            *note_visibility = Visibility::Inherited;
        }
        Some((kind, rotation)) => {
            let target = target.unwrap_or(Target {
                cell,
                rotation,
                code: -3,
                replaces: None,
                crossing: None,
            });
            let (cell, code) = (target.cell, target.code);
            let centre = cell.as_vec2();
            let ok = code >= 0;
            // The wall closes up to a gate or tower that takes the place of a piece of it.
            let joins = placement::joins(world, kind, &target);
            if let Some(joins) = &joins {
                for span in &joins.spans {
                    shape.span(span.map(|end| end - origin), joins.tier, ok, &foot);
                }
                if let Some(axis) = joins.base {
                    let (half, top) = (crate::walls::TOWER_HALF[0], crate::walls::TOWER_FLOOR[0]);
                    shape.block(centre, axis, half, top, ok, foot(centre));
                }
            }
            let in_wall = joins.is_some_and(|joins| joins.base.is_some());
            let ring = if ok { OK_RING } else { BAD_RING };
            if let Some(crossing) = target.crossing {
                let half = Vec2::from_angle(crossing.angle) * crossing.length * 0.5;
                let middle = crossing.centre - origin;
                ring_list.extend([middle - half, middle + half].map(|end| (end, 1.4, ring)));
            } else if kind != BRIDGE {
                ring_list.push((centre, footprint_of(kind, 0).max(0.8), ring));
            }
            for (radius, effect) in crate::reach::of_kind(kind, 0) {
                ring_list.push((centre, radius, crate::reach::colour(effect)));
            }
            let nodes = target.crossing.is_none().then(|| anchors(world, kind, cell, target.rotation));
            for (node, joins, door) in nodes.into_iter().flatten() {
                ring_list.push((node, 0.78, [ring[0], ring[1], ring[2], 0.94]));
                ring_list.extend(joins.map(|at| (at, 1.32, JOIN_RING)));
                if let Some(door) = door {
                    lines.push((vec![door, node], 0.34, ring));
                }
            }
            if kind == BUILDERS_YARD {
                ring_list.push((centre, 70.0, REACH_RING));
            }
            if matches!(code, -3 | -17) && target.replaces.is_none() {
                for mark in world
                    .placement_obstructions(kind, cell.x, cell.y)
                    .chunks_exact(3)
                {
                    ring_list.push((Vec2::new(mark[0], mark[1]) - origin, mark[2], OBSTACLE_RING));
                }
            }
            // The height chosen for raised or lowered ground.
            if let Some(level) = state.height.filter(|_| ok && placement::is_earthwork(kind)) {
                let colour = if kind == placement::RAISE { ADDED } else { CUT };
                discs.push((centre, 1.2, in_units(Some(level)), colour));
            }
            if let Some(mut material) = materials.get_mut(&ghost_materials.model) {
                material.base_color = if ok { OK } else { BAD };
                material.depth_bias = if target.replaces.is_some() { THROUGH_THE_WALL } else { 0.0 };
            }
            let transform = match target.crossing {
                // A plain deck from bank to bank, as long as the bridge would be.
                Some(crossing) => {
                    let half = Vec2::from_angle(crossing.angle) * crossing.length * 0.5;
                    let middle = crossing.centre - origin;
                    let bank = |end: Vec2| height(end).unwrap_or(0.0);
                    let level = (bank(middle - half) + bank(middle + half)) * 0.5;
                    Transform::from_xyz(middle.x, level + 0.1, middle.y)
                        .with_rotation(Quat::from_rotation_y(-crossing.angle))
                        .with_scale(Vec3::new(crossing.length, 1.0, 1.0))
                }
                None => {
                    let yaw = if kind == 24 {
                        0.0
                    } else {
                        f32::from(target.rotation) * std::f32::consts::FRAC_PI_4
                    };
                    let on = centre + origin;
                    let level = if matches!(kind, 23 | 29 | 35 | 41) || on_a_pad(kind) {
                        world.placement_height(kind, on.x, on.y, target.rotation)
                    } else {
                        height(centre).unwrap_or(0.0)
                    };
                    if matches!(kind, 23 | 29 | 41) {
                        floor_under = Some((centre, footprint_of(kind, 0).max(0.8) + 1.0, level));
                    }
                    Transform::from_xyz(centre.x, level, centre.y)
                        .with_rotation(Quat::from_rotation_y(yaw))
                }
            };
            if kind == BRIDGE && target.crossing.is_none() {
                for (entity, ..) in &models {
                    commands.entity(entity).despawn();
                }
                text.0 = refusal(kind, code).into();
                *note_visibility = Visibility::Inherited;
                *ring_visibility = Visibility::Hidden;
                *shown = Some(state);
                return;
            }
            // (its race, jetty or piles are fitted to the place as those of the real one will be)
            let floor = transform.translation;
            let on = floor.xz() + origin;
            let place = [on.x, on.y, floor.y];
            let site = crate::moving_parts::Site {
                kind,
                at: floor.xz(),
                yaw: transform.rotation.to_euler(EulerRot::YXZ).0,
                floor: floor.y,
                clearance: crate::moving_parts::clearance(world, kind, place, target.rotation),
            };
            // (the browser shows it where only the price stands in the way, too)
            let levels = crate::terrain::LevelsGround(
                (on_a_pad(kind) && !matches!(kind, 23 | 29 | 35 | 41) && !placement::is_earthwork(kind))
                    .then(|| game_core::footprint(kind, 0) * 1.15 + 0.5)
                    .filter(|_| (ok || code == -6) && target.replaces.is_none()),
            );
            let mut current = false;
            let library = library.as_deref().and_then(|library| gltfs.get(&library.0));
            for (entity, model, mut model_transform, stands_in) in &mut models {
                if *model == GhostModel(kind, in_wall) && !(stands_in && library.is_some()) {
                    *model_transform = transform;
                    commands.entity(entity).insert((site, levels));
                    current = true;
                } else {
                    commands.entity(entity).despawn();
                }
            }
            if !current {
                spawn_model(
                    &mut commands,
                    GhostModel(kind, in_wall),
                    (transform, site, levels),
                    library,
                    &ghost_materials,
                    &mut meshes,
                );
            }
            text.0 = if ok && pen_kind.is_some() {
                let shape = format!("{}: {}", pen.shape.label(), pen.shape.hint());
                if kind == 24 || placement::is_earthwork(kind) {
                    format!("{} · {shape}", placement::hint(kind, state.height, &target))
                } else {
                    shape
                }
            } else if ok {
                placement::hint(kind, state.height, &target)
            } else {
                session.refusal_at(kind, code, centre + origin)
            };
            *note_visibility = Visibility::Inherited;
        }
        None => {
            for (entity, ..) in &models {
                commands.entity(entity).despawn();
            }
            let view = brush.unwrap_or_default();
            let centre = cell.as_vec2();
            ring_list.extend(view.ring.map(|(radius, colour)| (centre, radius, colour)));
            if let (Some((radius, _)), Some((level, colour))) = (view.ring, view.level) {
                discs.push((centre, radius, level, colour));
            }
            if let Some((area, free)) = view.area {
                lines.push((area.outline(), 0.5, if free { AREA_LINE } else { BAD_RING }));
            }
            text.0 = view.words;
            *note_visibility = Visibility::Inherited;
        }
    }
    let outlined = !(ring_list.is_empty() && lines.is_empty() && discs.is_empty());
    if outlined && let Some(mut mesh) = meshes.get_mut(&ring_mesh_handle.0) {
        *mesh = outline_mesh(&ring_list, &lines, &discs, &|point| {
            let level = height(point)?;
            Some(match floor_under {
                Some((middle, radius, floor)) if middle.distance(point) < radius => level.max(floor),
                _ => level,
            })
        });
    }
    let shape = shape.mesh();
    shape_visibility.set_if_neq(if shape.is_some() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    if let (Some(shape), Some(mut mesh)) = (shape, meshes.get_mut(&shape_mesh.0)) {
        *mesh = shape;
    }
    *ring_visibility = if outlined { Visibility::Inherited } else { Visibility::Hidden };
    *shown = Some(state);
}

fn hide(
    commands: &mut Commands,
    models: &Query<(Entity, &GhostModel, &mut Transform, Has<StandIn>)>,
    rings: &mut Visibility,
    note: &mut Visibility,
) {
    for (entity, ..) in models {
        commands.entity(entity).despawn();
    }
    *rings = Visibility::Hidden;
    *note = Visibility::Hidden;
}

fn spawn_model(
    commands: &mut Commands,
    model: GhostModel,
    place: (Transform, crate::moving_parts::Site, crate::terrain::LevelsGround),
    models: Option<&Gltf>,
    materials: &GhostMaterials,
    meshes: &mut Assets<Mesh>,
) {
    let GhostModel(kind, in_wall) = model;
    let scene = models.filter(|_| kind != BRIDGE).and_then(|models| {
        let prefix = format!("building-{kind}-0-");
        let wall = if in_wall { "-wall" } else { "" };
        models
            .named_scenes
            .get(format!("{prefix}0-0-0{wall}").as_str())
            .or_else(|| {
                models
                    .named_scenes
                    .iter()
                    .filter(|(name, _)| name.starts_with(&prefix) && !name.ends_with("-lod"))
                    .min_by_key(|(name, _)| name.len())
                    .map(|(_, scene)| scene)
            })
            .cloned()
    });
    let mut ghost = commands.spawn((model, place, Visibility::default()));
    match scene {
        Some(scene) => {
            ghost.insert(WorldAssetRoot(scene));
        }
        None if kind == BRIDGE => {
            ghost.with_child((
                Mesh3d(meshes.add(Cuboid::new(1.0, 0.3, 3.0))),
                MeshMaterial3d(materials.model.clone()),
                NotShadowCaster,
            ));
        }
        None => {
            let width = footprint_of(kind, 0) * 1.45;
            if models.is_none() {
                ghost.insert(StandIn);
            }
            ghost.with_child((
                Mesh3d(meshes.add(Cuboid::new(width, 2.4, width))),
                MeshMaterial3d(materials.model.clone()),
                Transform::from_xyz(0.0, 1.2, 0.0),
                NotShadowCaster,
            ));
        }
    }
}

/// Gives every mesh that the ghost's model spawns the see-through material, and no shadow.
fn paint_ghost_parts(
    mut commands: Commands,
    added: Query<Entity, Added<Mesh3d>>,
    parents: Query<&ChildOf>,
    ghosts: Query<(), With<GhostModel>>,
    materials: Res<GhostMaterials>,
) {
    for entity in &added {
        if parents
            .iter_ancestors(entity)
            .any(|ancestor| ghosts.contains(ancestor))
        {
            commands
                .entity(entity)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert((MeshMaterial3d(materials.model.clone()), NotShadowCaster));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    /// A ground of flat triangles, 2.5 to a side as in the game, with ridges and hollows.
    fn hills(at: Vec2) -> Option<f32> {
        let corner = |x: f32, z: f32| (x * 0.9).sin() * 1.6 + (z * 0.7).cos() * 1.4 + (x * 0.37 + z * 0.53).sin() * 2.0;
        let grid = at / 2.5;
        let (cell, d) = (grid.floor(), grid.fract_gl());
        let at = |i: f32, k: f32| corner(cell.x + i, cell.y + k);
        Some(if d.x >= d.y {
            at(0.0, 0.0) + (at(1.0, 0.0) - at(0.0, 0.0)) * d.x + (at(1.0, 1.0) - at(1.0, 0.0)) * d.y
        } else {
            at(0.0, 0.0) + (at(0.0, 1.0) - at(0.0, 0.0)) * d.y + (at(1.0, 1.0) - at(0.0, 1.0)) * d.x
        })
    }

    #[test]
    fn rings_and_lines_stay_above_hilly_ground() {
        let rings = [
            (Vec2::new(3.0, 5.0), 70.0, REACH_RING),
            (Vec2::new(-20.0, 9.0), 7.0, OK_RING),
            (Vec2::new(31.0, -8.0), 9.0, OBSTACLE_RING),
            (Vec2::new(0.0, 0.0), 26.0, BRUSH_RING),
        ];
        let lines = [(vec![Vec2::new(-30.0, 2.0), Vec2::new(24.0, 17.0)], 1.1, ROAD_LINE)];
        let mesh = outline_mesh(&rings, &lines, &[], &hills);
        let Some(VertexAttributeValues::Float32x3(corners)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!() };
        let Some(Indices::U32(indices)) = mesh.indices() else { panic!() };
        let (mut under, mut deepest) = (0, 0.0_f32);
        for triangle in indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(corners[triangle[k] as usize]));
            for at in [(a + b) * 0.5, (b + c) * 0.5, (a + c) * 0.5, (a + b + c) / 3.0] {
                let over = at.y - hills(at.xz()).unwrap();
                assert!(over < 1.2, "{over} above the ground");
                under += usize::from(over < 0.0);
                deepest = deepest.min(over);
            }
        }
        assert!(indices.len() < 60_000, "{}", indices.len());
        // (a hand's breadth at a sharp ridge: `NEARER` sees to that)
        assert!(deepest > -0.12 && under * 100 < indices.len(), "{under} of {} under it, {deepest}", indices.len() / 3 * 4);
    }
}
