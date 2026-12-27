//! Field armies on the map (the browser's `FieldView`, tools/assets/src/render/field.ts): the soldiers on
//! the way the simulation walks, in dispatch order; the captain's banner; a dotted line to where
//! an army is going with a little flag there; boats on the water; and the camp it makes where it
//! stops, with guards on patrol, horses at the trough and the siege engines in rows. A chosen
//! army stands in a golden ring, and its route is laid on the ground. The armies of the other
//! villages are drawn the same way in their own colours, so that one marching on you is seen.

use std::{
    collections::{BTreeMap, HashMap},
    f32::consts::{FRAC_PI_2, PI, TAU},
};

use bevy::{
    camera::{primitives::Aabb, visibility::NoFrustumCulling},
    gltf::Gltf,
    light::NotShadowCaster,
    math::Vec3A,
    prelude::*,
};
use game_core::{World, footprint_of};

use crate::{
    atmosphere::SceneMotion,
    camera::Orbit,
    camp_art::{TENT_BACK, TENT_FRONT, TENT_HALF, TENT_HIGH},
    camp_layout::{Camp, Place},
    construction::ConstructionMenu,
    field_art::{
        Banner, CLOTH_AT, CampFire, CampView, FieldArt, Marks, OverlayMaterial, Pitched, Stage, launch_boat,
        selection_ring,
    },
    figure::{Crowd, Draw, FillCrowd, Look, Pose, hat, tool},
    forest::Forest,
    march_file::{ARRIVED, FORMING, Files, IDLE, Marcher, Spot},
    scene::{ModelLibrary, WorldScene, drawn_walk_ground},
    session::{Session, friend_colour},
    simclock::SimClock,
};

/// The army states of the core (march.rs) besides those of march_file.rs.
const FELLING: u8 = 2;
const FIGHTING: u8 = 8;
/// The length of a siege engine, for its tilt on a slope.
pub(crate) const SIEGE_LENGTH: f32 = 3.2;
/// Metres a second.
const PATROL_SPEED: f32 = 1.15;
const HORSE_COATS: [u32; 6] = [0x896044, 0x4a3426, 0x2e2622, 0xa89478, 0x6b4a30, 0x9b9488];
/// How far round an army its camp may be put (rings of 4 units), and how much in the way its
/// clearest site there may be before none is pitched (each tent among trees, on a slope or in
/// water costs 3; a camp in an ordinary wood comes to 20 to 40).
const CAMP_SEARCH_RINGS: usize = 3;
const CAMP_MAX_COST: f32 = 46.0;
/// The most soldiers of one camp who sit by its fires; the others are in their tents.
const MAX_SEATED: usize = 9;
/// The most dots on one route, and the space between them.
const MAX_DOTS: usize = 160;
const DOT_GAP: f32 = 1.7;

pub(crate) struct FieldPlugin;

impl Plugin for FieldPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<OverlayMaterial>::default())
            .init_resource::<FieldView>()
            .init_resource::<Camps>()
            .add_systems(Startup, prepare)
            .add_systems(
                Update,
                (rehearse, (sync, advance.in_set(FillCrowd), find_axles, route).chain()),
            );
    }
}

fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut overlays: ResMut<Assets<OverlayMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let art = FieldArt::new(&mut meshes, &mut materials, &mut overlays, &mut images);
    commands.insert_resource(art);
}

/// A tent of no size.
#[derive(Component)]
struct Rehearsal;

/// Has the shaders for cloth made while the game loads and after another graphics quality is chosen, as `paint_map` does for
/// the ground: the tents of the first camp or tournament would come half a second after their shadows.
fn rehearse(
    mut commands: Commands,
    quality: Res<crate::graphics::Quality>,
    art: Option<Res<FieldArt>>,
    old: Query<Entity, With<Rehearsal>>,
    mut left: Local<u32>,
) {
    if *left > 0 {
        *left -= 1;
        if *left == 0 {
            for entity in &old {
                commands.entity(entity).despawn();
            }
        }
    }
    let Some(art) = art.filter(|art| quality.is_changed() || art.is_added()) else { return };
    *left = 600;
    for (mesh, material) in art.tent() {
        commands.spawn((
            Rehearsal,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_xyz(0.0, -80.0, 0.0).with_scale(Vec3::splat(1.0e-3)),
            NoFrustumCulling,
            NotShadowCaster,
        ));
    }
}

/// How far along its track a group's first soldier is shown: it glides from one tick of the
/// simulation to the next.
struct Progress {
    from: f32,
    to: f32,
    gap: f32,
    points: usize,
    since: f32,
    lasts: f32,
}

impl Progress {
    fn at(&self, t: f32) -> f32 {
        let share = if self.lasts > 0.0 {
            ((t - self.since) / self.lasts).min(1.0)
        } else {
            1.0
        };
        self.from + (self.to - self.from) * share
    }
}

struct Member {
    kind: u8,
    at: Vec2,
    yaw: f32,
    gait: f32,
    speed: f32,
    seed: f32,
    visible: bool,
    afloat: bool,
    boat: Option<Entity>,
    guard: bool,
    /// Sits by a fire of the camp.
    seated: bool,
    on_post: bool,
    arrived: bool,
}

struct Engine {
    entity: Entity,
    ram: bool,
    at: Vec2,
    yaw: f32,
    height: f32,
    visible: bool,
    afloat: bool,
    arrived: bool,
    /// How far it has rolled, for its wheels.
    rolled: f32,
    axles: Vec<Entity>,
}

/// What a camp's layout was made for.
#[derive(Clone, Copy, PartialEq)]
struct LaidFor {
    at: Vec2,
    yaw: f32,
    size: (usize, usize, usize),
}

struct Army {
    ours: bool,
    /// Where the army stands on the map, and where the simulation has it.
    at: Vec2,
    target: Vec2,
    heading: f32,
    state: u8,
    units: [usize; 6],
    members: Vec<Member>,
    engines: Vec<Engine>,
    progress: HashMap<u8, Progress>,
    /// What is left of its way, without the place it stands.
    way: Vec<[f32; 3]>,
    banner: Banner,
    marks: Option<Marks>,
    camp: Option<CampView>,
    layout: Option<Camp>,
    laid_for: Option<LaidFor>,
    /// When another army's camp last came up where this one stands.
    clashed: f32,
    in_camp: usize,
    horses: Vec<(Place, u32)>,
    /// Another village's army, far from where the camera looks.
    away: bool,
}

impl Army {
    fn moving(&self) -> bool {
        matches!(self.state, 1..=4 | 6 | 7)
    }

    fn facing(&self) -> f32 {
        FRAC_PI_2 - self.heading
    }

    fn destination(&self) -> Option<Vec2> {
        self.way.last().map(|leg| Vec2::new(leg[0], leg[1]))
    }
}

/// What the pointer found of an army.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Banner,
    Troops,
    Camp,
    Engine,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Hit {
    pub army: u32,
    pub part: Part,
    pub distance: f32,
}

/// A route planned for the pointer, shown instead of the chosen army's own.
#[derive(Clone, PartialEq)]
pub(crate) struct Preview {
    pub points: Vec<[f32; 3]>,
    pub possible: bool,
}

/// The armies in one village's books, and what their marches need of its world.
#[derive(Default)]
struct Host {
    armies: BTreeMap<u32, Army>,
    files: Files,
    bridges: Vec<f32>,
}

#[derive(Resource, Default)]
pub(crate) struct FieldView {
    own: Host,
    /// The armies of the other villages by their tag, with the art dyed in their colours.
    others: BTreeMap<i32, (Host, FieldArt)>,
    seen: Option<(u64, u64)>,
    t: f32,
    rings: Vec<Entity>,
    /// Scene coordinates are map coordinates less this.
    origin: Vec2,
    pub(crate) preview: Option<Preview>,
}

/// What the camps that stand now do to the land round them.
#[derive(Resource, Default)]
pub(crate) struct Camps {
    pub fires: Vec<CampFire>,
    /// How they are laid out, and a number that goes up when that changes.
    pub grounds: Vec<Camp>,
    pub version: u32,
    /// The lists of a tournament.
    pub lists: Option<Camp>,
}

fn whole(value: f32) -> usize {
    value.max(0.0) as usize
}

fn sync(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    art: Option<Res<FieldArt>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut field: ResMut<FieldView>,
    mut stage: Stage,
) {
    let (Some(session), Some(art)) = (session, art) else {
        return;
    };
    let world = session.world();
    let now = (session.revision(), world.tick());
    if field.seen == Some(now) {
        return;
    }
    let field = &mut *field;
    field.seen = Some(now);
    field.origin = scene.ground().origin();
    let t = field.t;
    field.own.follow(world, t, &art, &mut stage);
    let mut gone: Vec<i32> = field.others.keys().copied().collect();
    for (tag, world) in session.other_places() {
        if world.det_flat().is_empty() {
            continue;
        }
        gone.retain(|&old| old != tag);
        let (host, art) = field
            .others
            .entry(tag)
            .or_insert_with(|| (Host::default(), art.redyed(&mut materials)));
        host.follow(world, t, art, &mut stage);
    }
    for tag in gone {
        if let Some((host, _)) = field.others.remove(&tag) {
            for army in host.armies.into_values() {
                army.disband(&mut stage);
            }
        }
    }
}

impl Army {
    /// Takes down all that was put up for it.
    fn disband(self, stage: &mut Stage) {
        stage.drop(self.banner.root);
        if let Some(marks) = self.marks {
            marks.clear(stage);
        }
        if let Some(camp) = self.camp {
            camp.clear(stage);
        }
        for engine in self.engines {
            stage.drop(engine.entity);
        }
        for boat in self.members.iter().filter_map(|member| member.boat) {
            stage.drop(boat);
        }
    }

    /// Puts it out of sight, far from where the camera looks.
    fn hide(&mut self, stage: &mut Stage) {
        stage.show(self.banner.root, false);
        if let Some(marks) = &self.marks {
            marks.hide(stage);
        }
        if let Some(camp) = &mut self.camp {
            camp.hide(stage);
        }
        for engine in &mut self.engines {
            engine.visible = false;
            stage.show(engine.entity, false);
        }
        for member in &mut self.members {
            member.visible = false;
            if let Some(boat) = member.boat {
                stage.show(boat, false);
            }
        }
    }
}

impl Host {
    /// Takes over where the simulation has the armies now.
    fn follow(&mut self, world: &World, t: f32, art: &FieldArt, stage: &mut Stage) {
        self.bridges = crate::scene::spans(world);
        self.files = Files::of(world);
        let flat = world.det_flat();
        let mut gone: Vec<u32> = self.armies.keys().copied().collect();
        for (row, ally) in flat.chunks_exact(17).zip(world.det_ally_flat()) {
            let id = row[0] as u32;
            gone.retain(|&old| old != id);
            let at = Vec2::new(row[1], row[2]);
            let army = self.armies.entry(id).or_insert_with(|| Army {
                ours: ally == 0,
                at,
                target: at,
                heading: 0.0,
                state: IDLE,
                units: [0; 6],
                members: Vec::new(),
                engines: Vec::new(),
                progress: HashMap::new(),
                way: Vec::new(),
                banner: Banner::raise(stage, art),
                marks: None,
                camp: None,
                layout: None,
                laid_for: None,
                clashed: -9.0,
                in_camp: 0,
                horses: Vec::new(),
                away: false,
            });
            army.ours = ally == 0;
            army.target = at;
            army.state = row[8] as u8;
            army.heading = row[14];
            army.way = world
                .det_path(id)
                .chunks_exact(3)
                .skip(1)
                .map(|leg| [leg[0], leg[1], leg[2]])
                .collect();
            let units = [
                whole(row[3]),
                whole(row[4]),
                whole(row[5]),
                whole(row[6]),
                whole(row[7]),
                whole(row[16]),
            ];
            if units != army.units {
                muster(army, id, units, stage);
            }
            for group in [0, 3, 4] {
                let Some(track) = self.files.track(id, group) else {
                    army.progress.remove(&group);
                    continue;
                };
                let next = Progress {
                    from: track.dispatch,
                    to: track.dispatch,
                    gap: track.gap,
                    points: track.points.len(),
                    since: t,
                    lasts: 0.0,
                };
                let progress = match army.progress.get(&group) {
                    Some(old)
                        if old.to == next.to && old.gap == next.gap && old.points == next.points =>
                    {
                        continue;
                    }
                    Some(old)
                        if old.gap == next.gap && old.to < next.to && next.to - old.to < 30.0 =>
                    {
                        Progress {
                            from: old.at(t),
                            lasts: (t - old.since).clamp(0.12, 3.0),
                            ..next
                        }
                    }
                    _ => next,
                };
                army.progress.insert(group, progress);
            }
        }
        for id in gone {
            if let Some(army) = self.armies.remove(&id) {
                army.disband(stage);
            }
        }
    }
}

/// Fits the drawn soldiers and engines to what the army has now, keeping those who stay.
fn muster(army: &mut Army, id: u32, units: [usize; 6], stage: &mut Stage) {
    army.units = units;
    let mut old = std::mem::take(&mut army.members).into_iter();
    // Spearmen lead, then swordsmen, archers and riders.
    for kind in [0u8, 2, 1, 3] {
        for _ in 0..units[usize::from(kind)] {
            let i = army.members.len();
            let previous = old.next();
            let member = match previous {
                Some(member) if member.kind == kind => member,
                other => {
                    if let Some(boat) = other.and_then(|member| member.boat) {
                        stage.drop(boat);
                    }
                    Member {
                        kind,
                        at: army.at,
                        yaw: 0.0,
                        gait: 0.0,
                        speed: 0.0,
                        seed: i as f32 * 1.7 + id as f32 * 5.3,
                        visible: false,
                        afloat: false,
                        boat: None,
                        guard: false,
                        seated: false,
                        on_post: false,
                        arrived: false,
                    }
                }
            };
            army.members.push(member);
        }
    }
    for boat in old.filter_map(|member| member.boat) {
        stage.drop(boat);
    }
    let (mut catapults, mut rams): (Vec<_>, Vec<_>) = std::mem::take(&mut army.engines)
        .into_iter()
        .partition(|engine| !engine.ram);
    for (engines, wanted, ram) in [(&mut catapults, units[4], false), (&mut rams, units[5], true)] {
        while engines.len() > wanted {
            if let Some(engine) = engines.pop() {
                stage.drop(engine.entity);
            }
        }
        while engines.len() < wanted {
            let entity = stage
                .commands
                .spawn((Transform::default(), Visibility::Hidden))
                .id();
            engines.push(Engine {
                entity,
                ram,
                at: army.at,
                yaw: 0.0,
                height: 0.0,
                visible: false,
                afloat: false,
                arrived: false,
                rolled: 0.0,
                axles: Vec::new(),
            });
        }
    }
    army.engines = catapults.into_iter().chain(rams).collect();
}

/// The colour an army's soldiers wear on the map.
fn look_of(kind: u8, colour: u32) -> Look {
    let base = Look {
        skin: 0xd9a877,
        ..default()
    };
    match kind {
        0 => Look {
            body: colour,
            hat: Some(hat::KETTLE),
            tool: tool::SPEAR,
            shield: Some((0, colour)),
            legs: 0x3a3a3a,
            ..base
        },
        1 => Look {
            body: 0x3f5a30,
            hat: Some(hat::HOOD),
            tool: tool::BOW,
            legs: 0x3a3228,
            ..base
        },
        2 => Look {
            body: 0x8a9098,
            hat: Some(hat::HELM),
            tool: tool::SWORD,
            shield: Some((1, colour)),
            legs: 0x4a4a52,
            armor: true,
            ..base
        },
        _ => Look {
            body: 0xb8bec6,
            hat: Some(hat::GREAT),
            tool: tool::SWORD,
            shield: Some((1, colour)),
            mounted: true,
            legs: 0x5a5a62,
            armor: true,
            ..base
        },
    }
}

/// What a camp has to keep off: water, steep ground, rocks and ore, buildings and standing
/// trees (tools/assets/src/campsite.ts), gathered once for a whole search of places.
struct Site<'a> {
    world: &'a World,
    discs: Vec<(Vec2, f32)>,
    trees: Vec<Vec2>,
}

impl<'a> Site<'a> {
    /// An army may camp on these: river, raised and lowered ground, roads (water is looked at
    /// on its own).
    const NOT_SOLID: [u8; 4] = [32, 33, 34, 37];

    fn near(
        world: &'a World,
        forest: Option<&Forest>,
        origin: Vec2,
        centre: Vec2,
        reach: f32,
    ) -> Self {
        let mut discs = Vec::new();
        let mut keep = |at: Vec2, radius: f32| {
            if at.distance(centre) < radius + reach {
                discs.push((at, radius));
            }
        };
        for b in world.buildings_flat().chunks_exact(10) {
            if !Self::NOT_SOLID.contains(&(b[0] as u8)) {
                keep(Vec2::new(b[2], b[3]), footprint_of(b[0] as u8, b[1] as u8));
            }
        }
        for d in world.deposits_flat().chunks_exact(5) {
            if d[4] > 0.0 {
                keep(Vec2::new(d[1], d[2]), 4.0);
            }
        }
        let trees = forest.map_or_else(Vec::new, |forest| {
            forest
                .trees_near(centre - origin, reach)
                .into_iter()
                .map(|at| at + origin)
                .collect()
        });
        Self {
            world,
            discs,
            trees,
        }
    }

    fn blocked(&self, at: Vec2, radius: f32) -> bool {
        if self
            .discs
            .iter()
            .any(|(centre, own)| centre.distance_squared(at) < (own + radius).powi(2))
        {
            return true;
        }
        let (mut low, mut high) = (f32::MAX, f32::MIN);
        for step in [
            Vec2::ZERO,
            Vec2::new(radius, 0.0),
            Vec2::new(-radius, 0.0),
            Vec2::new(0.0, radius),
            Vec2::new(0.0, -radius),
        ] {
            let p = at + step;
            let height = self.world.height_at(p.x, p.y);
            if height < self.world.walk_water_level(p.x, p.y).max(0.25) {
                return true;
            }
            low = low.min(height);
            high = high.max(height);
        }
        high - low > 0.5 + 0.45 * radius
            || self
                .trees
                .iter()
                .any(|tree| tree.distance_squared(at) < radius * radius)
    }
}

/// The yard another army's camp already takes: its middle and reach.
type Yard = (Vec2, f32);

fn overlaps(camp: &Camp, taken: &[Yard]) -> bool {
    taken
        .iter()
        .any(|&(middle, radius)| camp.middle.distance(middle) < camp.radius + radius + 2.0)
}

/// Where a camp may stand: at the army, or on rings 4 units apart round it, the clearest, and
/// only if it is clear enough. In a thick wood or by the water no camp is pitched and the
/// soldiers stand by their banner.
fn choose_site(
    world: &World,
    forest: Option<&Forest>,
    origin: Vec2,
    wanted: LaidFor,
    taken: &[Yard],
) -> Option<Camp> {
    let LaidFor {
        at,
        yaw,
        size: (troops, horses, engines),
    } = wanted;
    let first = Camp::lay(at, yaw, troops, horses, engines)?;
    let reach = 2.0 * first.radius + CAMP_SEARCH_RINGS as f32 * 4.0 + 8.0;
    let site = Site::near(world, forest, origin, at, reach);
    let mut best: Option<(f32, Camp)> = None;
    let mut consider = |camp: Camp| {
        let over = if overlaps(&camp, taken) { 50.0 } else { 0.0 };
        let least = best.as_ref().map_or(f32::INFINITY, |(cost, _)| *cost);
        let cost = camp.cost(least - over, |at, radius| site.blocked(at, radius)) + over;
        if cost < least {
            best = Some((cost, camp));
        }
        cost == 0.0
    };
    if !consider(first) {
        'search: for ring in 1..=CAMP_SEARCH_RINGS {
            let count = (6 + ring * 2).min(16);
            for i in 0..count {
                let turn = yaw + i as f32 / count as f32 * TAU + ring as f32 * 0.5;
                let beside = at + Vec2::new(turn.sin(), turn.cos()) * ring as f32 * 4.0;
                if let Some(camp) = Camp::lay(beside, yaw, troops, horses, engines)
                    && consider(camp)
                {
                    break 'search;
                }
            }
        }
    }
    best.filter(|(cost, _)| *cost <= CAMP_MAX_COST)
        .map(|(_, camp)| camp)
}

fn wrapped(angle: f32) -> f32 {
    angle.sin().atan2(angle.cos())
}

/// Points `gap` apart along a line, starting `phase` in: the dots of a dotted line.
fn dots_along(line: &[Vec2], gap: f32, phase: f32, most: usize) -> Vec<Vec2> {
    let mut dots = Vec::new();
    let (mut next, mut walked) = (phase.rem_euclid(gap), 0.0);
    for leg in line.windows(2) {
        let length = leg[0].distance(leg[1]);
        if length < 1e-6 {
            continue;
        }
        while next <= walked + length && dots.len() < most {
            dots.push(leg[0].lerp(leg[1], (next - walked) / length));
            next += gap;
        }
        walked += length;
    }
    dots
}

/// What an army looks at while it is moved on.
struct Surroundings<'a> {
    world: &'a World,
    files: &'a Files,
    t: f32,
}

impl Surroundings<'_> {
    fn slot(&self, id: u32, army: &Army, group: u8, rank: usize) -> Option<Spot> {
        let dispatch = army.progress.get(&group).map(|progress| progress.at(self.t));
        if let Some(dispatch) = dispatch {
            let troops = army.members.len() + army.engines.len();
            let who = Marcher {
                army: id,
                group,
                rank,
                troops,
                state: army.state,
                facing: army.facing(),
            };
            return self.files.slot(self.world, who, dispatch);
        }
        // Standing with no road of their own: ranks round the banner, drawn in wherever a
        // building or water is in the way.
        if army.moving() && rank > 0 {
            return None;
        }
        let forward = Vec2::from_angle(army.heading);
        let offset = if rank == 0 {
            Vec2::ZERO
        } else {
            forward.perp() * ((rank % 6) as f32 - 2.5) * 1.3 - forward * (rank / 6) as f32 * 1.4
        };
        let reach = if rank == 0 {
            0.0
        } else {
            self.world.member_reach(
                army.target.x,
                army.target.y,
                offset.x,
                offset.y,
                offset.length(),
                0,
            )
        };
        Some(Spot {
            at: army.target + offset.normalize_or_zero() * reach,
            mode: 0,
            yaw: Some(army.facing()),
        })
    }

    /// Has the soldier of this rank got where the army is going? A standing army has all
    /// arrived.
    fn arrived(&self, id: u32, army: &Army, group: u8, rank: usize) -> bool {
        // taking position is still the camp: it must not come down and go up again
        if matches!(army.state, IDLE | ARRIVED | FORMING) {
            return true;
        }
        let (Some(track), Some(progress)) =
            (self.files.track(id, group), army.progress.get(&group))
        else {
            return false;
        };
        let Some(end) = track.from_end(0).filter(|_| army.moving() && track.points.len() >= 8)
        else {
            return false;
        };
        // the track only reaches as far as the army has got: it is there when that is the
        // destination
        if army.destination().is_some_and(|to| end.distance(to) > 3.0) {
            return false;
        }
        progress.at(self.t) - rank as f32 * track.gap >= track.length()
    }

    /// Where the camp belongs: where the march ends, facing the way the army came.
    fn camp_place(&self, id: u32, army: &Army) -> (Vec2, f32) {
        let track = [0, 3, 4]
            .into_iter()
            .find_map(|group| self.files.track(id, group));
        if let Some(track) = track
            && army.moving()
            && let (Some(end), Some(before)) = (track.from_end(0), track.from_end(1))
        {
            let at = army.destination().unwrap_or(end);
            let from = army
                .way
                .len()
                .checked_sub(2)
                .map_or(before, |i| Vec2::new(army.way[i][0], army.way[i][1]));
            let way = at - from;
            return (at, way.x.atan2(way.y));
        }
        (army.target, army.facing())
    }
}

#[allow(clippy::too_many_arguments)]
fn advance(
    session: Option<NonSend<Session>>,
    clock: Res<SimClock>,
    scene: Res<WorldScene>,
    menu: Res<ConstructionMenu>,
    orbit: Option<Single<&Orbit>>,
    forest: Option<Res<Forest>>,
    (library, gltfs): (Option<Res<ModelLibrary>>, Res<Assets<Gltf>>),
    art: Option<ResMut<FieldArt>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut overlays: ResMut<Assets<OverlayMaterial>>,
    mut field: ResMut<FieldView>,
    mut crowd: ResMut<Crowd>,
    mut stage: Stage,
    (climate, mut camps): (Res<SceneMotion>, ResMut<Camps>),
) {
    let (Some(session), Some(mut art)) = (session, art) else {
        camps.fires.clear();
        return;
    };
    let world = session.world();
    let colour = friend_colour(world);
    art.paint(colour, &mut materials);
    art.light_tents(climate.night(), &mut materials);
    let field = &mut *field;
    let dt = clock.delta_secs().clamp(0.0, 0.2);
    field.t += dt;
    let t = field.t;
    let origin = field.origin;
    // Soldiers are only drawn near what the camera looks at (`crowdView` of main.ts).
    let (centre, near) = orbit.map_or((origin, f32::MAX), |orbit| {
        (
            orbit.centre().xz() + origin,
            (orbit.distance() * 1.7 + 50.0).max(90.0),
        )
    });
    let moment = Moment {
        scene: &scene,
        forest: forest.as_deref(),
        models: library.as_ref().and_then(|library| gltfs.get(&library.0)),
        origin,
        centre,
        near,
        t,
        dt,
    };
    let mut left = Left::default();
    field
        .own
        .advance(world, colour, &moment, &art, &mut left, &mut crowd, &mut stage);
    for (tag, world) in session.other_places() {
        if let Some((host, art)) = field.others.get_mut(&tag) {
            for army in host.armies.values_mut() {
                army.away = army.target.distance(centre) > near + FAR_OFF;
            }
            let colour = session.livery(tag).unwrap_or(0xb03030);
            art.paint(colour, &mut materials);
            host.advance(world, colour, &moment, art, &mut left, &mut crowd, &mut stage);
        }
    }
    camps.fires = left.fires;
    let laid = || {
        let hosts = std::iter::once(&field.own).chain(field.others.values().map(|(host, _)| host));
        hosts.flat_map(|host| host.armies.values()).filter(|army| !army.away).filter_map(|army| army.layout.as_ref())
    };
    if !laid().chain(&camps.lists).eq(&camps.grounds) {
        camps.grounds = laid().chain(&camps.lists).cloned().collect();
        camps.version += 1;
    }
    let ground = |at: Vec2| {
        let height = drawn_walk_ground(scene.ground(), world, &field.own.bridges, at);
        let local = at - origin;
        Vec3::new(local.x, height, local.y)
    };

    // A golden ring under every chosen army.
    let chosen: Vec<Vec2> = menu
        .army_selection()
        .filter_map(|id| field.own.armies.get(&id))
        .map(|army| army.at)
        .collect();
    while field.rings.len() < chosen.len() {
        field.rings.push(selection_ring(&mut stage, &art));
    }
    for (i, &ring) in field.rings.iter().enumerate() {
        stage.show(ring, i < chosen.len());
        if let Some(&at) = chosen.get(i) {
            stage.place(
                ring,
                Transform::from_translation(ground(at) + Vec3::Y * 0.3)
                    .with_scale(Vec3::splat(2.8)),
            );
        }
    }
    if !chosen.is_empty()
        && let Some(mut material) = overlays.get_mut(&art.ring_material)
    {
        material
            .base
            .base_color
            .set_alpha(0.65 + (t * 4.0).sin() * 0.25);
    }
}

/// The armies of other villages this much farther off than the soldiers near the camera are drawn
/// not at all.
const FAR_OFF: f32 = 160.0;

/// What a frame looks like to every army that is moved on in it.
struct Moment<'a> {
    scene: &'a WorldScene,
    forest: Option<&'a Forest>,
    models: Option<&'a Gltf>,
    origin: Vec2,
    centre: Vec2,
    near: f32,
    t: f32,
    dt: f32,
}

/// What the armies leave behind as they are drawn: the ground their camps take, and what burns there.
#[derive(Default)]
struct Left {
    yards: Vec<Yard>,
    fires: Vec<CampFire>,
}

impl Host {
    /// Moves the armies on and draws them.
    #[allow(clippy::too_many_arguments)]
    fn advance(
        &mut self,
        world: &World,
        colour: u32,
        moment: &Moment,
        art: &FieldArt,
        Left { yards, fires }: &mut Left,
        crowd: &mut Crowd,
        stage: &mut Stage,
    ) {
        let Self { armies, files, bridges } = self;
        let Moment { scene, forest, models, origin, centre, near, t, dt } = moment;
        let (origin, centre, near, t, dt) = (*origin, *centre, *near, *t, *dt);
        let ground = |at: Vec2| {
            let height = drawn_walk_ground(scene.ground(), world, bridges, at);
            let local = at - origin;
            Vec3::new(local.x, height, local.y)
        };
        let waterline = |at: Vec2| world.walk_water_level(at.x, at.y).max(0.25);
        let around = Surroundings { world, files, t };
        for (&id, army) in armies {
            if army.away {
                army.at = army.target;
                army.hide(stage);
                continue;
            }
            let seed = id as f32;
            let fighting = army.state == FIGHTING;
            let leader = around.slot(id, army, 0, 0);
            let parked = army.state == FORMING
                || (matches!(army.state, IDLE | ARRIVED)
                    && around.files.track(id, 0).is_some_and(|track| track.parked()));
            army.at = leader
                .filter(|_| !parked)
                .map_or(army.target, |spot| spot.at);
            stage.show(army.banner.root, !fighting);
            let mut foot = ground(army.at);
            if leader.is_some_and(|spot| spot.mode == 2) {
                foot.y = waterline(army.at) + 0.05;
            }
            stage.place(army.banner.root, Transform::from_translation(foot));
            army.banner.wave(stage, t, seed);

            // Who has got there: every kind counts, and the first one starts the camp.
            let riders_apart = army.progress.contains_key(&3);
            let engines_apart = army.progress.contains_key(&4);
            let (mut foot_rank, mut rider_rank) = (0, 0);
            let ranks: Vec<(u8, usize)> = army
                .members
                .iter()
                .map(|member| {
                    let (group, rank) = if member.kind == 3 && riders_apart {
                        (3, &mut rider_rank)
                    } else {
                        (0, &mut foot_rank)
                    };
                    *rank += 1;
                    (group, *rank - 1)
                })
                .collect();
            let engine_rank = |i: usize| {
                if engines_apart {
                    (4, i)
                } else {
                    (0, foot_rank + i)
                }
            };
            let there: Vec<bool> = ranks
                .iter()
                .map(|&(group, rank)| !fighting && around.arrived(id, army, group, rank))
                .collect();
            let engines_there: Vec<bool> = (0..army.engines.len())
                .map(|i| {
                    let (group, rank) = engine_rank(i);
                    !fighting && around.arrived(id, army, group, rank)
                })
                .collect();
            for (member, &there) in army.members.iter_mut().zip(&there) {
                member.arrived = there;
            }
            for (engine, &there) in army.engines.iter_mut().zip(&engines_there) {
                engine.arrived = there;
            }
            let soldiers_there = there.iter().filter(|&&there| there).count();
            let riders_there = army
                .members
                .iter()
                .filter(|member| member.arrived && member.kind == 3)
                .count();
            let arrived = soldiers_there + engines_there.iter().filter(|&&there| there).count();
            let total = army.members.len() + army.engines.len();

            // The camp, built up as the soldiers get there and struck when the army moves on.
            if fighting || arrived == 0 {
                army.layout = None;
                army.laid_for = None;
                if let Some(camp) = &mut army.camp {
                    camp.hide(stage);
                }
            } else {
                let (at, yaw) = around.camp_place(id, army);
                let wanted = LaidFor {
                    at,
                    yaw,
                    size: (army.members.len(), army.units[3].min(6), army.engines.len()),
                };
                // The army with the higher number gives way when two camps come up in one place.
                let clash = t - army.clashed > 0.5
                    && army
                        .layout
                        .as_ref()
                        .is_some_and(|camp| overlaps(camp, yards));
                if clash {
                    army.clashed = t;
                }
                let settled = army.laid_for.is_some_and(|laid| {
                    laid.size == wanted.size
                        && laid.at.distance(at) <= 2.0
                        && wrapped(laid.yaw - yaw).abs() <= 0.7
                });
                if clash || !settled {
                    army.layout = choose_site(world, *forest, origin, wanted, yards);
                    army.laid_for = Some(wanted);
                }
                if army.layout.is_none()
                    && let Some(camp) = &mut army.camp
                {
                    camp.hide(stage);
                }
            }
            let share = arrived as f32 / total.max(1) as f32;
            let up = |count: usize| (count as f32 * share - 1e-6).ceil().max(0.0) as usize;
            army.in_camp = if army.layout.is_some() {
                soldiers_there
            } else {
                0
            };
            army.horses.clear();
            let (mut watch, mut seats) = (0, 0);
            if let Some(layout) = &army.layout {
                watch = up(layout.guards).min(layout.guards);
                let camp = army
                    .camp
                    .get_or_insert_with(|| CampView::new(stage, art));
                camp.show(
                    stage,
                    art,
                    layout,
                    Pitched {
                        tents: up(layout.tents.len()),
                        logs: up(layout.stakes.len()),
                        trough: riders_there > 0,
                        stores: share >= 0.5,
                    },
                    t,
                    ground,
                    fires,
                );
                if share >= 0.5 {
                    seats = up(layout.seats.len().min(MAX_SEATED));
                }
                yards.push((layout.middle, layout.radius));
                let coats = HORSE_COATS.iter().copied().cycle();
                army.horses
                    .extend(layout.horses.iter().copied().zip(coats).take(riders_there));
            }

            // The soldiers.
            let slots: Vec<Option<Spot>> = ranks
                .iter()
                .zip(&there)
                .map(|(&(group, rank), &there)| {
                    let hidden = fighting || (there && army.layout.is_some());
                    (!hidden)
                        .then(|| around.slot(id, army, group, rank))
                        .flatten()
                })
                .collect();
            let (mut posted, mut seated) = (0, 0);
            for (i, (member, slot)) in army.members.iter_mut().zip(slots).enumerate() {
                // The first foot soldiers there stand watch: they patrol inside the fence. The
                // others are in their tents; a rider's horse stands at the trough.
                let post = army
                    .layout
                    .as_ref()
                    .filter(|_| member.arrived && member.kind != 3 && posted < watch)
                    .map(|camp| {
                        let start = posted as f32 * camp.patrol_length / camp.guards.max(1) as f32;
                        posted += 1;
                        camp.patrol_at(t * PATROL_SPEED + start)
                    });
                member.guard = post.is_some();
                // The next ones sit by the fires.
                let seat = army
                    .layout
                    .as_ref()
                    .filter(|_| !member.guard && member.arrived && member.kind != 3 && seated < seats)
                    .map(|camp| {
                        seated += 1;
                        camp.seats[seated - 1]
                    });
                if member.seated != seat.is_some() {
                    member.seated = seat.is_some();
                    member.on_post = false;
                }
                let post = post.or(seat);
                member.on_post &= post.is_some();
                let mut spot = slot;
                if let Some(post) = post {
                    let way = post.at - member.at;
                    let distance = way.length();
                    spot = Some(if member.on_post || !member.visible || distance < 0.3 {
                        member.on_post = true;
                        Spot {
                            at: post.at,
                            mode: 0,
                            yaw: Some(post.yaw),
                        }
                    } else {
                        // on the way to the post they walk there
                        Spot {
                            at: member.at + way / distance * distance.min(5.0 * dt),
                            mode: 0,
                            yaw: Some(way.x.atan2(way.y)),
                        }
                    });
                }
                let Some(spot) = spot else {
                    member.visible = false;
                    if let Some(boat) = member.boat {
                        stage.show(boat, false);
                    }
                    continue;
                };
                let moved = if member.visible {
                    spot.at.distance(member.at)
                } else {
                    0.0
                };
                member.at = spot.at;
                member.visible = true;
                member.afloat = spot.mode == 2;
                if let Some(yaw) = spot.yaw {
                    member.yaw = yaw;
                }
                if dt > 0.0 {
                    member.speed += (moved / dt - member.speed) * (dt * 8.0).min(1.0);
                }
                if !member.afloat {
                    member.gait += PI * moved / (0.55 + 0.13 * member.speed);
                }
                if member.afloat && member.boat.is_none() {
                    member.boat = Some(launch_boat(stage, art));
                }
                if let Some(boat) = member.boat {
                    stage.show(boat, member.afloat);
                    if member.afloat {
                        let local = member.at - origin;
                        let bob = 0.04 + (t * 2.0 + member.at.x).sin() * 0.04;
                        stage.place(
                            boat,
                            Transform::from_xyz(local.x, waterline(member.at) + bob, local.y)
                                .with_rotation(Quat::from_rotation_y(member.yaw - FRAC_PI_2))
                                .with_scale(Vec3::splat(0.25)),
                        );
                    }
                }
                if member.at.distance_squared(centre) > near * near {
                    continue;
                }
                crowd
                    .people
                    .push(figure(army.state, i, member, colour, t, |at| {
                        let mut foot = ground(at);
                        if member.afloat {
                            foot.y = waterline(at) - 0.21;
                        }
                        foot
                    }));
            }
            for (place, coat) in &army.horses {
                if place.at.distance_squared(centre) <= near * near {
                    crowd.people.push(Draw {
                        at: ground(place.at),
                        yaw: place.yaw,
                        pose: Pose::Idle,
                        phase: t + place.at.x,
                        look: Look {
                            mounted: true,
                            riderless: true,
                            coat: *coat,
                            ..default()
                        },
                        scale: 1.0,
                        ..default()
                    });
                }
            }

            // The siege engines.
            let slots: Vec<Option<Spot>> = (0..army.engines.len())
                .map(|i| {
                    let (group, rank) = engine_rank(i);
                    (!fighting)
                        .then(|| around.slot(id, army, group, rank))
                        .flatten()
                })
                .collect();
            for (i, (engine, slot)) in army.engines.iter_mut().zip(slots).enumerate() {
                let parking = army
                    .layout
                    .as_ref()
                    .filter(|_| engine.arrived)
                    .and_then(|camp| camp.engines.get(i));
                let spot = slot.map(|slot| match parking {
                    // an engine that has got there drives into its place in the rows outside the gate
                    Some(place) => {
                        let from = if engine.visible { engine.at } else { slot.at };
                        let way = place.at - from;
                        let turn = wrapped(place.yaw - engine.yaw);
                        Spot {
                            at: from + way.clamp_length_max(5.0 * dt),
                            mode: 0,
                            yaw: Some(engine.yaw + turn.clamp(-3.0 * dt, 3.0 * dt)),
                        }
                    }
                    None => slot,
                });
                stage.show(engine.entity, spot.is_some());
                let Some(spot) = spot else {
                    engine.visible = false;
                    continue;
                };
                let yaw = spot.yaw.unwrap_or(engine.yaw);
                let ahead = Vec2::new(yaw.sin(), yaw.cos());
                let afloat = spot.mode == 2;
                if engine.visible && !afloat && !engine.afloat {
                    engine.rolled += (spot.at - engine.at).dot(ahead);
                    let radius = if engine.ram { 0.43 } else { 0.46 };
                    for &axle in &engine.axles {
                        stage.turn(axle, Quat::from_rotation_x((engine.rolled / radius) % TAU));
                    }
                }
                (engine.at, engine.yaw, engine.afloat, engine.visible) = (spot.at, yaw, afloat, true);
                let half = SIEGE_LENGTH * 0.5;
                let (nose, tail) = (
                    ground(spot.at + ahead * half).y,
                    ground(spot.at - ahead * half).y,
                );
                let mut at = ground(spot.at);
                let mut tilt = -(nose - tail).atan2(SIEGE_LENGTH) * 0.8;
                at.y = at.y.max((nose + tail) * 0.5);
                if afloat {
                    at.y = waterline(spot.at) + 0.05;
                    tilt = 0.0;
                }
                engine.height = at.y;
                stage.place(
                    engine.entity,
                    Transform::from_translation(at).with_rotation(Quat::from_euler(
                        EulerRot::YXZ,
                        yaw,
                        tilt,
                        0.0,
                    )),
                );
                // The model comes with the asset pack, which may arrive later than the army.
                let name = if engine.ram { "unit-0-5" } else { "unit-0-4" };
                if let Some(model) = models.and_then(|models| models.named_scenes.get(name)) {
                    stage.model(engine.entity, model);
                }
            }

            // The dotted line to where it is going, and the flag there.
            let going = army
                .destination()
                .filter(|to| army.moving() && to.distance(army.at) > 2.5);
            if let Some(to) = going {
                let marks = army
                    .marks
                    .get_or_insert_with(|| Marks::lay(stage, art));
                let line: Vec<Vec2> = std::iter::once(army.at)
                    .chain(army.way.iter().map(|leg| Vec2::new(leg[0], leg[1])))
                    .collect();
                let dots: Vec<Vec3> = dots_along(&line, DOT_GAP, t * 1.6, MAX_DOTS)
                    .into_iter()
                    .map(|at| ground(at) + Vec3::Y * 0.22)
                    .collect();
                marks.draw(stage, &dots, ground(to), t, seed);
            } else if let Some(marks) = &army.marks {
                marks.hide(stage);
            }
        }
    }
}

/// How a soldier of an army on the map is drawn: walking, on guard, felling a tree or seated in
/// a boat.
fn figure(
    state: u8,
    index: usize,
    member: &Member,
    colour: u32,
    t: f32,
    ground: impl Fn(Vec2) -> Vec3,
) -> Draw {
    let felling = state == FELLING && index == 0;
    let walking = member.speed > 0.35 && !member.afloat;
    let mut look = look_of(member.kind, colour);
    if member.guard {
        look.hat = Some(hat::HELM);
        look.armor = true;
        look.tool = tool::SPEAR;
        look.shield = Some((0, colour));
    }
    let sits = member.seated && member.on_post && !walking;
    if sits {
        look.tool = 0;
        look.shield = None;
        if index.is_multiple_of(3) {
            look.hat = None;
        }
    }
    if felling {
        look.tool = tool::AXE;
        look.shield = None;
        look.mounted = false;
    }
    if member.afloat {
        look.mounted = false;
        look.tool = 0;
        look.shield = None;
    }
    Draw {
        at: ground(member.at),
        yaw: member.yaw,
        pose: if member.afloat || sits {
            Pose::Sit
        } else if felling {
            Pose::Work
        } else if walking {
            Pose::Walk
        } else {
            Pose::Idle
        },
        phase: if walking {
            member.gait
        } else {
            t + member.seed
        },
        speed: member.speed,
        look,
        scale: if member.afloat { 0.9 } else { 1.0 },
        swing: None,
    }
}

/// Finds the axles of an engine's model once it has loaded: the only parts as wide as the frame
/// and as round as a wheel.
fn find_axles(
    mut field: ResMut<FieldView>,
    children: Query<&Children>,
    parts: Query<(&Aabb, &ChildOf), With<Mesh3d>>,
) {
    let field = field.bypass_change_detection();
    let others = field.others.values_mut().map(|(host, _)| host);
    let waiting = std::iter::once(&mut field.own)
        .chain(others)
        .flat_map(|host| host.armies.values_mut())
        .flat_map(|army| &mut army.engines)
        .filter(|engine| engine.axles.is_empty());
    for engine in waiting {
        engine.axles = children
            .iter_descendants(engine.entity)
            .filter_map(|part| parts.get(part).ok())
            .filter(|(bounds, _)| is_axle(bounds.half_extents))
            .map(|(_, node)| node.parent())
            .collect();
    }
}

pub(crate) fn is_axle(half: Vec3A) -> bool {
    half.x > 0.8 && (0.38..0.52).contains(&half.y) && (0.38..0.52).contains(&half.z)
}

#[derive(Component)]
struct RouteRibbon;

/// The chosen army's remaining route, or the one planned to the pointer.
fn route(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    menu: Res<ConstructionMenu>,
    scene: Res<WorldScene>,
    art: Option<Res<FieldArt>>,
    field: Res<FieldView>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut ribbon: Query<(&Mesh3d, &mut Visibility), With<RouteRibbon>>,
    mut drawn: Local<Option<Preview>>,
) {
    let (Some(session), Some(art)) = (session, art) else {
        return;
    };
    let chosen = menu
        .army_selection()
        .next()
        .and_then(|id| field.own.armies.get(&id));
    let wanted = chosen
        .and_then(|army| {
            field.preview.clone().or_else(|| {
                let mut points = vec![[army.target.x, army.target.y, 0.0]];
                points.extend(&army.way);
                Some(Preview {
                    points,
                    possible: true,
                })
            })
        })
        .filter(|route| route.points.len() >= 2 && !session.world().battle_active());
    if *drawn == wanted {
        return;
    }
    drawn.clone_from(&wanted);
    let Some(route) = wanted else {
        for (_, mut visibility) in &mut ribbon {
            visibility.set_if_neq(Visibility::Hidden);
        }
        return;
    };
    let ground = scene.ground();
    let points: Vec<[f32; 3]> = route
        .points
        .iter()
        .map(|p| [p[0] - field.origin.x, p[1] - field.origin.y, p[2]])
        .collect();
    let mesh = FieldArt::route_mesh(&points, route.possible, |at| {
        ground.height_afar(at).unwrap_or_else(|| {
            let at = at + field.origin;
            session.world().height_at(at.x, at.y)
        })
    });
    if let Ok((handle, mut visibility)) = ribbon.single_mut() {
        let _ = meshes.insert(handle.id(), mesh);
        visibility.set_if_neq(Visibility::Inherited);
    } else {
        commands.spawn((
            RouteRibbon,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(art.route_material.clone()),
            NotShadowCaster,
            NoFrustumCulling,
            Transform::default(),
            Visibility::Inherited,
        ));
    }
}

/// The boxes round what is drawn of an army (tools/assets/src/render/armypick.ts): the lowest and the
/// highest corner.
mod bounds {
    use super::{TENT_BACK, TENT_FRONT, TENT_HALF, TENT_HIGH};
    use bevy::prelude::Vec3;
    pub const FOOT: [Vec3; 2] = [Vec3::new(-0.48, -0.08, -0.4), Vec3::new(0.48, 1.95, 0.4)];
    pub const MOUNTED: [Vec3; 2] = [Vec3::new(-0.65, -0.08, -0.95), Vec3::new(0.65, 2.75, 1.35)];
    pub const ENGINE: [Vec3; 2] = [Vec3::new(-1.03, -0.08, -1.8), Vec3::new(1.03, 2.35, 2.25)];
    pub const POLE: [Vec3; 2] = [Vec3::new(-0.2, -0.08, -0.2), Vec3::new(0.2, 4.6, 0.2)];
    pub const TENT: [Vec3; 2] = [Vec3::new(-TENT_HALF, -0.08, -TENT_BACK), Vec3::new(TENT_HALF, TENT_HIGH, TENT_FRONT)];
    pub const TROUGH: [Vec3; 2] = [Vec3::new(-2.2, -0.08, -0.5), Vec3::new(2.2, 0.8, 0.5)];
    pub const HORSE: [Vec3; 2] = [Vec3::new(-0.45, -0.08, -1.0), Vec3::new(0.45, 1.9, 1.0)];
    pub const FLAG: [Vec3; 2] = [Vec3::new(-1.0, -0.65, -0.1), Vec3::new(1.0, 0.65, 0.1)];
}

/// How far along a ray it enters a box that stands at `at`, turned by `yaw`.
fn enters(ray: Ray3d, [low, high]: [Vec3; 2], at: Vec3, yaw: f32) -> Option<f32> {
    let back = Quat::from_rotation_y(-yaw);
    let (origin, way) = (back * (ray.origin - at), back * *ray.direction);
    let (mut near, mut far) = (0.0f32, f32::MAX);
    for axis in 0..3 {
        if way[axis].abs() < 1e-8 {
            if origin[axis] < low[axis] || origin[axis] > high[axis] {
                return None;
            }
            continue;
        }
        let a = (low[axis] - origin[axis]) / way[axis];
        let b = (high[axis] - origin[axis]) / way[axis];
        near = near.max(a.min(b));
        far = far.min(a.max(b));
    }
    (near <= far).then_some(near)
}

impl Host {
    /// The army under a ray (in scene coordinates): its banner, soldiers, engines and camp.
    fn pick(
        &self,
        world: &World,
        scene: &WorldScene,
        ray: Ray3d,
        (origin, t): (Vec2, f32),
    ) -> Option<Hit> {
        let ground = |at: Vec2| {
            let height = drawn_walk_ground(scene.ground(), world, &self.bridges, at);
            let local = at - origin;
            Vec3::new(local.x, height, local.y)
        };
        let mut best: Option<Hit> = None;
        for (&army, view) in &self.armies {
            if view.state == FIGHTING || view.away {
                continue;
            }
            let mut test = |shape, at: Vec3, yaw: f32, part| {
                if let Some(distance) = enters(ray, shape, at, yaw)
                    && best.is_none_or(|hit| distance < hit.distance)
                {
                    best = Some(Hit {
                        army,
                        part,
                        distance,
                    });
                }
            };
            let foot = ground(view.at);
            test(bounds::POLE, foot, 0.0, Part::Banner);
            let sway = Banner::sway(t, army as f32);
            test(bounds::FLAG, foot + CLOTH_AT, sway, Part::Banner);
            for member in view.members.iter().filter(|member| member.visible) {
                let shape = if member.kind == 3 {
                    bounds::MOUNTED
                } else {
                    bounds::FOOT
                };
                test(shape, ground(member.at), member.yaw, Part::Troops);
            }
            for engine in view.engines.iter().filter(|engine| engine.visible) {
                let local = engine.at - origin;
                let at = Vec3::new(local.x, engine.height, local.y);
                test(bounds::ENGINE, at, engine.yaw, Part::Engine);
            }
            let camp = view.camp.as_ref().filter(|camp| camp.is_up());
            if let (Some(camp), Some(layout)) = (camp, &view.layout) {
                for tent in layout.tents.iter().take(camp.standing_tents()) {
                    test(bounds::TENT, ground(tent.at), tent.yaw, Part::Camp);
                }
                if let Some(trough) = layout.trough.filter(|_| camp.has_trough()) {
                    let yaw = trough.yaw - FRAC_PI_2;
                    test(bounds::TROUGH, ground(trough.at), yaw, Part::Camp);
                }
                for (horse, _) in &view.horses {
                    test(bounds::HORSE, ground(horse.at), horse.yaw, Part::Camp);
                }
            }
        }
        best
    }
}

impl FieldView {
    /// The army of ours (or of an ally with us) under a ray.
    pub(crate) fn pick(&self, world: &World, scene: &WorldScene, ray: Ray3d) -> Option<Hit> {
        self.own.pick(world, scene, ray, (self.origin, self.t))
    }

    /// The army of another village under a ray: whose it is.
    pub(crate) fn pick_foreign(
        &self,
        session: &Session,
        scene: &WorldScene,
        ray: Ray3d,
    ) -> Option<(i32, Hit)> {
        session
            .other_places()
            .into_iter()
            .filter_map(|(tag, world)| {
                let (host, _) = self.others.get(&tag)?;
                Some((tag, host.pick(world, scene, ray, (self.origin, self.t))?))
            })
            .min_by(|a, b| a.1.distance.total_cmp(&b.1.distance))
    }

    /// What is seen of another village's army: "35 spearmen, 9 rams · on the march".
    pub(crate) fn foreign_words(&self, tag: i32, army: u32) -> Option<String> {
        let army = self.others.get(&tag)?.0.armies.get(&army)?;
        let doing = if army.moving() {
            "on the march"
        } else if army.layout.is_some() {
            "in camp"
        } else {
            "standing ready"
        };
        Some(format!("{} · {doing}", counted(army.units, 0..6)))
    }

    /// Where every army of ours is drawn (map coordinates).
    pub(crate) fn ours(&self) -> impl Iterator<Item = (u32, Vec2)> + '_ {
        self.own.armies
            .iter()
            .filter(|(_, army)| army.ours)
            .map(|(&id, army)| (id, army.at))
    }

    pub(crate) fn is_ours(&self, army: u32) -> bool {
        self.own.armies.get(&army).is_some_and(|army| army.ours)
    }

    /// The kinds of soldiers and engines in an army, for the march planner.
    pub(crate) fn units(&self, army: u32) -> Option<[usize; 6]> {
        self.own.armies.get(&army).map(|army| army.units)
    }

    pub(crate) fn position(&self, army: u32) -> Option<Vec2> {
        self.own.armies.get(&army).map(|army| army.at)
    }

    /// "12 soldiers", for the note beside the pointer.
    pub(crate) fn strength(&self, army: u32) -> usize {
        self.units(army).map_or(0, |units| units.iter().sum())
    }

    /// What a camp tells the player: how many troops are in it (of the whole army while some
    /// are still on the road), what kinds, and the engines beside it.
    pub(crate) fn camp_text(&self, army: u32) -> Option<String> {
        let army = self.own.armies.get(&army)?;
        army.layout.as_ref()?;
        Some(camp_text(army.in_camp, army.units))
    }
}

/// "8 spearmen, 1 archer": how many there are of each of these kinds.
fn counted(units: [usize; 6], kinds: std::ops::Range<usize>) -> String {
    const NAMES: [[&str; 2]; 6] = [
        ["spearman", "spearmen"],
        ["archer", "archers"],
        ["swordsman", "swordsmen"],
        ["knight", "knights"],
        ["catapult", "catapults"],
        ["ram", "rams"],
    ];
    kinds
        .filter(|&kind| units[kind] > 0)
        .map(|kind| format!("{} {}", units[kind], NAMES[kind][usize::from(units[kind] != 1)]))
        .collect::<Vec<_>>()
        .join(", ")
}

fn camp_text(here: usize, units: [usize; 6]) -> String {
    let list = |kinds| counted(units, kinds);
    let of: usize = units[..4].iter().sum();
    let mut text = if here >= of {
        format!("{of} troops in camp")
    } else {
        format!("{here} of {of} troops in camp (the rest are on the way)")
    };
    let (kinds, engines) = (list(0..4), list(4..6));
    if !kinds.is_empty() {
        text += &format!(" · {kinds}");
    }
    if !engines.is_empty() {
        text += &format!(" · {engines} parked outside");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_run_along_the_route() {
        let line = [Vec2::ZERO, Vec2::new(3.0, 0.0), Vec2::new(3.0, 3.0)];
        let dots = dots_along(&line, 1.7, 0.5, 160);
        assert_eq!(dots.len(), 4);
        assert!(dots[1].abs_diff_eq(Vec2::new(2.2, 0.0), 1e-5));
        assert!(dots[2].abs_diff_eq(Vec2::new(3.0, 0.9), 1e-5));
        // The pattern repeats after one gap, and never grows past the most.
        assert_eq!(dots_along(&line, 1.7, 2.2, 160), dots);
        assert_eq!(dots_along(&line, 0.1, 0.0, 10).len(), 10);
    }

    #[test]
    fn the_head_glides_between_ticks() {
        let progress = Progress {
            from: 4.0,
            to: 8.0,
            gap: 1.0,
            points: 8,
            since: 10.0,
            lasts: 2.0,
        };
        assert_eq!(progress.at(10.0), 4.0);
        assert_eq!(progress.at(11.0), 6.0);
        assert_eq!(progress.at(15.0), 8.0);
    }

    #[test]
    fn a_ray_enters_a_turned_box() {
        let ray = Ray3d::new(Vec3::new(0.0, 1.0, -10.0), Dir3::Z);
        let at = Vec3::new(1.5, 0.0, 0.0);
        // The trough is long along x: beside the ray until it is turned away from it.
        assert!(enters(ray, bounds::TROUGH, at - Vec3::Y * -0.5, 0.0).is_some());
        assert!(enters(ray, bounds::TROUGH, at - Vec3::Y * -0.5, FRAC_PI_2).is_none());
        let hit = enters(ray, bounds::FOOT, Vec3::ZERO, 0.0).unwrap();
        assert!((hit - 9.6).abs() < 1e-4);
        assert!(enters(ray, bounds::FOOT, Vec3::Z * -20.0, 0.0).is_none());
    }

    #[test]
    fn a_camp_says_who_is_in_it() {
        assert_eq!(
            camp_text(12, [8, 4, 0, 0, 1, 0]),
            "12 troops in camp · 8 spearmen, 4 archers · 1 catapult parked outside"
        );
        assert!(camp_text(3, [8, 4, 0, 0, 0, 0]).starts_with("3 of 12 troops in camp (the rest"));
    }

    #[test]
    fn camps_keep_clear_of_each_other() {
        let camp = Camp::lay(Vec2::ZERO, 0.0, 10, 0, 0).unwrap();
        assert!(!overlaps(&camp, &[]));
        assert!(overlaps(&camp, &[(camp.middle, 5.0)]));
        assert!(!overlaps(&camp, &[(camp.middle + Vec2::X * 100.0, 5.0)]));
    }
}
