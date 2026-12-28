//! The Great Fair on its field (game-core's `fair.rs`, docs/FAIR.md): a street of stalls with the pole of the town in the
//! middle, the platform where the lots are sold, the mast of the popinjay, the ring of the wrestlers and the lists of the
//! joust. It stands there as long as the fair lasts. What the rules know is seen here: which lot is on the platform and
//! which birds are down; the rest is only for show.
//!
//! Places on the field are told from its middle: x along the street, z across it.

use std::f32::consts::{PI, TAU};

use bevy::{light::NotShadowCaster, prelude::*, tasks::AsyncComputeTaskPool};
use game_core::{
    World,
    fair,
};

use crate::{
    atmosphere::SceneMotion,
    audio::{Sfx, Sound},
    barriers::{Barriers, Standing},
    camp_art::Piece,
    camp_layout::{Camp, Store},
    close_camera::CloseCamera,
    fair_art::{self, CREAM, PLATFORM, STEPS},
    field::Camps,
    field_art::{FieldArt, Stage, colour},
    figure::{Crowd, Draw, FillCrowd, Look, Pose, hat, steps, tool},
    forest::Forest,
    scene::{WorldScene, drawn_walk_ground},
    session::Session,
    simclock::SimClock,
    tourney::{DARK, Day, Land, Lists, Place, dice, watcher},
    wardrobe::Wear,
};

/// The colours of the towns, in the order of their names.
const TOWN_COLOURS: [u32; fair::N_TOWNS] = [0xa8322c, 0x2b4f8f, 0x7a2436, 0x35603c, 0xb5762a];
const GOLD: u32 = 0xc79a3a;
/// From how far off the fair is seen, and from how far off its people.
const SIGHT: f32 = 1000.0;
const PEOPLE: f32 = 260.0;

/// The stalls: where they stand, and which way they look (1: towards +z).
const STALLS: [(f32, f32, f32); 12] = [
    (-21.0, 4.4, -1.0),
    (-15.0, 4.4, -1.0),
    (-9.0, 4.4, -1.0),
    (9.0, 4.4, -1.0),
    (15.0, 4.4, -1.0),
    (21.0, 4.4, -1.0),
    (-22.0, -8.8, 1.0),
    (-16.0, -8.8, 1.0),
    (-10.0, -8.8, 1.0),
    (10.0, -8.8, 1.0),
    (16.0, -8.8, 1.0),
    (22.0, -8.8, 1.0),
];
const POLE: Vec2 = Vec2::new(0.0, -2.4);
const STAGE: Vec2 = Vec2::new(0.0, -22.0);
const MAST: Vec2 = Vec2::new(-24.5, -19.0);
const SHOOTERS: Vec2 = Vec2::new(-15.5, -14.0);
const RING: Vec2 = Vec2::new(19.5, -19.5);
const LISTS: f32 = 17.0;
const GATES: [f32; 2] = [-29.5, 29.5];
const FIRES: [Vec2; 2] = [Vec2::new(-28.0, 4.5), Vec2::new(29.0, -8.5)];
/// The pavilions of the merchants, and their wagons.
const TENTS: [(f32, f32, f32); 4] = [(-10.0, -27.0, 0.3), (10.0, -27.5, -0.3), (-30.0, 10.0, 2.0), (30.0, 9.5, -2.0)];
const WAGONS: [(f32, f32, f32, Store); 5] = [
    (-7.0, -30.5, 0.4, Store::Wagon),
    (4.5, -29.5, 0.1, Store::Cart),
    (27.5, -14.5, 1.9, Store::Wagon),
    (-29.5, -11.0, 1.2, Store::Cart),
    (13.5, -29.0, 0.9, Store::Hay),
];
/// Seconds in which the birds of the popinjay come down one by one when others shoot, and then are put back.
const SHOT_EVERY: f32 = 9.0;

pub(crate) struct GreatFairPlugin;

impl Plugin for GreatFairPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GreatFair>().init_resource::<Popinjay>().add_systems(Update, (stage_it, hold.in_set(FillCrowd), fly).chain());
    }
}

/// `--fair TICKS`: time goes on at once to so long after the opening of the next fair, for pictures.
#[derive(Resource)]
pub(crate) struct Staged(pub u32);

fn stage_it(mut commands: Commands, staged: Option<Res<Staged>>, session: Option<NonSendMut<Session>>, scene: Option<Res<WorldScene>>) {
    let (Some(staged), Some(mut session), Some(scene)) = (staged, session, scene) else { return };
    session.show_fair(staged.0);
    let world = session.world();
    let at = Vec2::from(world.fairground(world.fair_next().town)) - scene.ground().origin();
    info!("The fair stands at {:.1} {:.1} from the hall", at.x, at.y);
    commands.remove_resource::<Staged>();
}

/// The field with its heights.
#[derive(Clone)]
struct Field {
    along: Vec2,
    /// Every two metres, in the axes of the scene, from a corner on.
    heights: Vec<f32>,
}

const STEP: f32 = 2.0;
const SIDE: usize = 39;

impl Field {
    fn new(along: Vec2, height: impl Fn(Vec2) -> f32) -> Self {
        let reach = STEP * (SIDE - 1) as f32 * 0.5;
        let heights = (0..SIDE * SIDE).map(|i| height(Vec2::new((i % SIDE) as f32, (i / SIDE) as f32) * STEP - reach)).collect();
        Self { along, heights }
    }

    /// From the middle, in the axes of the scene.
    fn way(&self, at: Vec2) -> Vec2 {
        self.along * at.x + self.along.perp() * at.y
    }

    fn height(&self, off: Vec2) -> f32 {
        let grid = (off / STEP + (SIDE - 1) as f32 * 0.5).clamp(Vec2::ZERO, Vec2::splat(SIDE as f32 - 1.001));
        let (cell, part) = (grid.floor().as_uvec2(), grid.fract());
        let h = |x: u32, y: u32| self.heights[((cell.y + y) as usize) * SIDE + (cell.x + x) as usize];
        h(0, 0).lerp(h(1, 0), part.x).lerp(h(0, 1).lerp(h(1, 1), part.x), part.y)
    }

    /// A place on the ground of the field, from its middle.
    fn spot(&self, at: Vec2) -> Vec3 {
        let off = self.way(at);
        Vec3::new(off.x, self.height(off), off.y)
    }

    /// Which way somebody looks who looks this way.
    fn yaw(&self, way: Vec2) -> f32 {
        let way = self.way(way);
        way.x.atan2(way.y)
    }

    /// Something that stands here with its front to `way`, its foot as high as the highest ground within `half` of it.
    fn stand(&self, at: Vec2, way: Vec2, half: Vec2) -> Transform {
        let side = way.perp();
        let high = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (0.0, 0.0)]
            .iter()
            .map(|&(x, z)| self.spot(at + side * x * half.x + way * z * half.y).y)
            .fold(f32::MIN, f32::max);
        Transform::from_translation(self.spot(at).with_y(high)).with_rotation(Quat::from_rotation_y(self.yaw(way)))
    }

    fn stage(&self) -> Transform {
        self.stand(STAGE, Vec2::Y, Vec2::new(PLATFORM.x + 0.9, PLATFORM.z))
    }

    /// The mast looks at who shoots at it.
    fn mast(&self) -> Transform {
        self.stand(MAST, (SHOOTERS - MAST).normalize(), Vec2::ZERO)
    }
}

/// What stands on the field: which of the stalls, tents, wagons and so on there was room for.
#[derive(Clone, Default, PartialEq, Debug)]
struct Plan {
    stalls: Vec<usize>,
    tents: Vec<usize>,
    wagons: Vec<usize>,
    fires: Vec<usize>,
    gates: Vec<usize>,
    stage: bool,
    mast: bool,
    ring: bool,
    lists: bool,
}

impl Plan {
    /// Leaves out what would stand in a house, on a rock or in the water.
    fn new(free: impl Fn(Vec2, f32) -> bool) -> Self {
        let which = |count: usize, fits: &dyn Fn(usize) -> bool| (0..count).filter(|&k| fits(k)).collect::<Vec<_>>();
        Self {
            stalls: which(STALLS.len(), &|k| free(Vec2::new(STALLS[k].0, STALLS[k].1), 2.6)),
            tents: which(TENTS.len(), &|k| free(Vec2::new(TENTS[k].0, TENTS[k].1), 2.4)),
            wagons: which(WAGONS.len(), &|k| free(Vec2::new(WAGONS[k].0, WAGONS[k].1), 2.0)),
            fires: which(FIRES.len(), &|k| free(FIRES[k], 1.8)),
            gates: which(GATES.len(), &|k| free(Vec2::new(GATES[k], POLE.y), 3.2)),
            stage: free(STAGE, 4.8),
            mast: free(MAST, 1.5),
            ring: free(RING, 4.0),
            lists: [-18.0, -9.0, 0.0, 9.0, 18.0].iter().all(|&x| free(Vec2::new(x, LISTS), 5.5)),
        }
    }
}

/// What walks and halts somebody on the field, in scene coordinates.
#[derive(Default)]
pub(crate) struct FairWalk {
    /// The middle and the front of the platform, and how high the ground is that it stands on.
    platform: Option<(Vec3, Vec2)>,
    pub walls: Barriers,
}

impl FairWalk {
    fn new(field: &Field, plan: &Plan, middle: Vec2) -> Self {
        let mut walls = Barriers::default();
        let at = |x: f32, z: f32| middle + field.way(Vec2::new(x, z));
        for (x, z, way) in plan.stalls.iter().map(|&k| STALLS[k]) {
            walls.wall(at(x - 1.35, z + 0.1 * way), at(x + 1.35, z + 0.1 * way), 1.05);
        }
        for (x, z, _) in plan.tents.iter().map(|&k| TENTS[k]) {
            walls.round(at(x, z), 2.2);
        }
        for (x, z, ..) in plan.wagons.iter().map(|&k| WAGONS[k]) {
            walls.round(at(x, z), 1.3);
        }
        for fire in plan.fires.iter().map(|&k| FIRES[k]) {
            walls.round(at(fire.x, fire.y), 0.75);
        }
        for x in plan.gates.iter().map(|&k| GATES[k]) {
            for side in [-2.6, 2.6] {
                walls.round(at(x, POLE.y + side), 0.12);
            }
        }
        walls.round(at(POLE.x, POLE.y), 1.25);
        if plan.mast {
            walls.round(at(MAST.x, MAST.y), 0.25);
        }
        if plan.ring {
            let post = |k: usize| RING + Vec2::from_angle(PI * 0.5 + (k as f32 + 0.5) * TAU / 12.0) * fair_art::RING;
            for k in 0..11 {
                walls.wall(at(post(k).x, post(k).y), at(post(k + 1).x, post(k + 1).y), 0.05);
            }
        }
        let platform = plan.stage.then(|| {
            let (half, deep) = (PLATFORM.x, PLATFORM.z);
            let edge = |x: f32, z: f32| at(STAGE.x + x, STAGE.y + z);
            // one goes up by its steps only, and does not walk through the cloth behind it
            walls.wall(edge(half, -deep), edge(half, deep), 0.06);
            walls.wall(edge(-half, deep), edge(half, deep), 0.06);
            walls.wall(edge(-half, -deep), edge(half, -deep), 0.06);
            for z in [-1.0, 1.0] {
                walls.wall(edge(-half, z * 0.92), edge(-half, z * deep), 0.06);
            }
            walls.wall(edge(2.2, -0.7), edge(3.3, -0.7), 0.3);
            (Vec3::new(middle.x, 0.0, middle.y) + field.stage().translation, field.along)
        });
        Self { platform, walls }
    }

    /// The height of the platform or its steps at a place in the scene.
    pub(crate) fn floor(&self, at: Vec2) -> Option<f32> {
        let (foot, along) = self.platform?;
        let off = at - foot.xz();
        let (x, z) = (off.dot(along), off.dot(along.perp()));
        if z.abs() <= PLATFORM.z && x.abs() <= PLATFORM.x {
            return Some(foot.y + PLATFORM.y);
        }
        let step = STEPS.iter().find(|step| -x > PLATFORM.x && -x <= step.0).filter(|_| z.abs() <= 0.85)?;
        Some(foot.y + step.1)
    }
}

/// The popinjay: where one shoots from and where its birds are, in scene coordinates, and how long ago each was shot down.
#[derive(Resource, Default)]
pub(crate) struct Popinjay {
    pub place: Option<(Vec3, [Vec3; 5])>,
    /// Something stands where the mast has to be.
    pub no_room: bool,
    pub down: [Option<f32>; 5],
    /// The lord shoots, so nobody else does.
    pub lord: bool,
    /// `--shoot`: the lord aims and shoots without a mouse, for pictures.
    pub alone: bool,
    /// The bolt that flies now: from where, to where, and how much of the way it has gone.
    pub bolt: Option<(Vec3, Vec3, f32)>,
}

impl Popinjay {
    pub(crate) fn put_back(&mut self) {
        self.down = [None; 5];
    }
}

/// How far the bolt of a crossbow flies in a second.
pub(crate) const BOLT: f32 = 48.0;

type Made = [Option<Mesh>; 5];

struct Built {
    roots: Vec<Entity>,
    birds: Vec<Entity>,
    bolt: Entity,
    lot: Option<(u8, Entity)>,
    glow: Vec<Entity>,
    flames: Vec<Entity>,
}

/// The fair that stands now.
#[derive(Resource, Default)]
pub(crate) struct GreatFair {
    of: Option<(u64, u32, i32)>,
    field: Option<(Field, Vec2)>,
    plan: Plan,
    job: Option<bevy::tasks::Task<Made>>,
    built: Option<Built>,
    lists: Lists,
    t: f32,
    /// The last bid that was cheered.
    bid: (usize, i32),
    cheer: f32,
    art: Option<[Handle<StandardMaterial>; 2]>,
}

impl GreatFair {
    /// The barrier and the fences of its lists.
    pub(crate) fn fences(&self) -> &[[Vec2; 2]] {
        &self.lists.fences
    }

    fn take_down(&mut self, camps: &mut Camps, stage: &mut Stage, standing: &mut Standing, popinjay: &mut Popinjay) {
        if let Some(built) = self.built.take() {
            for root in built.roots.into_iter().chain(built.lot.map(|lot| lot.1)) {
                stage.drop(root);
            }
        }
        self.lists.close(stage);
        if !camps.fair.is_empty() {
            camps.fair.clear();
        }
        standing.fair = FairWalk::default();
        standing.changes += 1;
        *popinjay = Popinjay { alone: popinjay.alone, ..default() };
        *self = Self { art: self.art.take(), ..default() };
    }
}

fn make(field: &Field, plan: &Plan, hex: u32) -> Made {
    let mut piece = Piece::default();
    for &k in &plan.stalls {
        let (x, z, way) = STALLS[k];
        let cloth = [hex, 0x2b4f8f, 0xa8322c, 0x35603c, GOLD][(k * 2) % 5];
        fair_art::stall(&mut piece, field.stand(Vec2::new(x, z), Vec2::Y * way, Vec2::new(1.6, 1.1)), cloth, k);
    }
    for (x, z, turn, kind) in plan.wagons.iter().map(|&k| WAGONS[k]) {
        piece.store(field.stand(Vec2::new(x, z), Vec2::from_angle(turn), Vec2::ZERO), kind);
    }
    for x in plan.gates.iter().map(|&k| GATES[k]) {
        fair_art::gate(&mut piece, field.stand(Vec2::new(x, POLE.y), Vec2::X, Vec2::ZERO), hex);
    }
    for fire in plan.fires.iter().map(|&k| FIRES[k]) {
        for turn in [0.4, 2.5, 4.6] {
            let out = Vec2::from_angle(turn);
            piece.store(field.stand(fire + out * 1.75, out, Vec2::ZERO), Store::Bench);
        }
        let mut hearth = Piece::default();
        hearth.hearth(true);
        let foot = field.stand(fire, Vec2::Y, Vec2::ZERO);
        piece.join(hearth, foot);
    }
    fair_art::pole(&mut piece, field.stand(POLE, Vec2::Y, Vec2::splat(0.8)), hex);
    let top = field.spot(POLE) + Vec3::Y * fair_art::POLE;
    for (k, (x, z, way)) in STALLS.iter().enumerate().filter(|(k, _)| plan.stalls.contains(k) && matches!(k, 0 | 2 | 3 | 5 | 6 | 8 | 9 | 11)).map(|(k, stall)| (k, *stall)) {
        let eaves = field.stand(Vec2::new(x, z), Vec2::Y * way, Vec2::new(1.6, 1.1)).transform_point(Vec3::new(0.0, 2.76, 0.05));
        fair_art::pennants(&mut piece, top, eaves, [hex, if k % 2 == 0 { CREAM } else { GOLD }]);
    }
    if plan.stage {
        fair_art::platform(&mut piece, field.stage(), hex);
    }
    if plan.mast {
        fair_art::mast(&mut piece, field.mast(), hex);
    }
    if plan.ring {
        fair_art::ring(&mut piece, |x, z| field.spot(RING + Vec2::new(x, z)), hex);
    }
    piece.mesh_parts()
}

/// Where the fair is that has to be seen now, and which it is.
fn wanted(world: &World) -> Option<(fair::FairDays, u32)> {
    Some((world.fair_now().filter(|_| world.fair_peace())?, world.building_count()))
}

/// Along which way the street of a town's fair goes.
fn street(town: u8) -> Vec2 {
    Vec2::from_angle(0.35 + f32::from(town) * 1.13)
}

#[allow(clippy::too_many_arguments)]
fn hold(
    session: Option<NonSend<Session>>,
    (clock, climate): (Res<SimClock>, Res<SceneMotion>),
    scene: Res<WorldScene>,
    forest: Option<Res<Forest>>,
    art: Option<Res<FieldArt>>,
    camera: Single<Entity, With<crate::camera::Orbit>>,
    (mut camps, mut standing, mut popinjay, mut fair, mut crowd): (ResMut<Camps>, ResMut<Standing>, ResMut<Popinjay>, ResMut<GreatFair>, ResMut<Crowd>),
    (mut materials, mut images): (ResMut<Assets<StandardMaterial>>, ResMut<Assets<Image>>),
    mut sound: Option<ResMut<Sound>>,
    mut stage: Stage,
) {
    let fair = &mut *fair;
    let eyes = stage.whereabouts(*camera);
    let world = session.as_ref().map(|session| session.world());
    let Some((world, (days, houses))) = world.and_then(|world| Some((world, wanted(world)?))) else {
        if fair.of.is_some() {
            fair.take_down(&mut camps, &mut stage, &mut standing, &mut popinjay);
        }
        return;
    };
    let (Some(forest), Some(art)) = (forest, art) else { return };
    let origin = scene.ground().origin();
    let middle = Vec2::from(world.fairground(days.town));
    let local = middle - origin;
    let ground = |at: Vec2| drawn_walk_ground(scene.ground(), world, &[], at);
    let away = eyes.distance(Vec3::new(local.x, world.height_at(middle.x, middle.y), local.y));
    if away > SIGHT && fair.of.is_none() {
        return;
    }
    // (the land far off is drawn more roughly until one comes near: then all of it is put up again)
    let level = [Vec2::ZERO, Vec2::X * 20.0, Vec2::Y * 20.0, Vec2::NEG_X * 20.0, Vec2::NEG_Y * 20.0].iter().map(|off| ground(middle + off)).sum::<f32>();
    let of = (days.no, houses, (level * 40.0).round() as i32);
    if fair.of != Some(of) {
        let field = Field::new(street(days.town), |off| ground(middle + off));
        let land = Land::new(world, &forest, &camps, origin);
        let plan = Plan::new(|at, room| land.clear(middle + field.way(at), room));
        let fresh = fair.of.is_none_or(|old| old.0 != of.0) || plan != fair.plan;
        if fresh {
            fair.take_down(&mut camps, &mut stage, &mut standing, &mut popinjay);
        } else if fair.of.is_some_and(|old| old.2 != of.2) {
            // (the ground is drawn finer now: what stands there stays until all of it can be put up again)
            fair.lists.again(&mut stage);
        }
        if fresh || fair.of.is_some_and(|old| old.2 != of.2) {
            standing.fair = FairWalk::new(&field, &plan, local);
            standing.changes += 1;
            let corner = |x: f32, z: f32| middle + field.way(Vec2::new(x, z));
            let yard = |x0: f32, z0: f32, x1: f32, z1: f32| Camp::trampled([corner(x0, z0), corner(x1, z0), corner(x1, z1), corner(x0, z1)]);
            camps.fair = vec![yard(-30.0, -6.6, 30.0, 2.0), yard(-6.0, -19.0, 6.0, -7.0), yard(RING.x - 3.0, RING.y - 3.0, RING.x + 3.0, RING.y + 3.0)];
            let lists = Place { middle: corner(0.0, LISTS), along: -field.along };
            if plan.lists {
                camps.fair.push(lists.trodden());
            }
            popinjay.no_room = !plan.mast;
            if plan.mast {
                let (mast, shoot) = (field.mast(), field.spot(SHOOTERS));
                let on = |at: Vec3| at + Vec3::new(local.x, 0.0, local.y);
                popinjay.place = Some((on(shoot), fair_art::PERCHES.map(|perch| on(mast.transform_point(perch.extend(0.0))))));
            }
            let (land, own, hex) = (field.clone(), plan.clone(), TOWN_COLOURS[usize::from(days.town).min(TOWN_COLOURS.len() - 1)]);
            fair.job = Some(AsyncComputeTaskPool::get().spawn(async move { make(&land, &own, hex) }));
            fair.field = Some((field, local));
            fair.plan = plan;
        }
        fair.of = Some(of);
    }
    let Some((field, _)) = fair.field.clone() else { return };
    let plan = fair.plan.clone();
    let place = |at: Vec3| at + Vec3::new(local.x, 0.0, local.y);
    if let Some(job) = &mut fair.job {
        let done = bevy::tasks::block_on(bevy::tasks::poll_once(job));
        if done.is_none() && fair.built.is_none() {
            return;
        }
        if let Some(parts) = done {
            fair.job = None;
            let blaze = fair.art.get_or_insert_with(|| blazes(&mut materials, &mut images)).clone();
            let built = put_up(parts, &field, &plan, (days.town, local), &art, blaze, &mut materials, &mut stage);
            if let Some(old) = fair.built.replace(built) {
                for root in old.roots.into_iter().chain(old.lot.map(|lot| lot.1)) {
                    stage.drop(root);
                }
            }
        }
    }
    let Some(built) = &mut fair.built else { return };

    let dt = clock.delta_secs().clamp(0.0, 0.1);
    fair.t += dt;
    let (t, night) = (fair.t, climate.night());
    let lot = world.lot_now();
    let shown = lot.map(|lot| lot.kind);
    if built.lot.map(|(kind, _)| kind) != shown {
        if let Some((_, old)) = built.lot.take() {
            stage.drop(old);
        }
        if let Some(kind) = shown.filter(|_| plan.stage) {
            let mut on = field.stage();
            on.translation = place(on.translation) + Vec3::Y * PLATFORM.y;
            let shape = stage.make(|piece| fair_art::lot(piece, Transform::IDENTITY, kind));
            built.lot = Some((kind, stage.shape(None, &shape, &art, on)));
        }
    }
    for (k, &bird) in built.birds.iter().enumerate() {
        let Some((_, perches)) = popinjay.place else { break };
        let facing = Quat::from_rotation_y(field.yaw((SHOOTERS - MAST).normalize()) + 0.5 * (k as f32 * 2.1).sin());
        let to = match popinjay.down[k] {
            None => Transform::from_translation(perches[k]).with_rotation(facing),
            Some(since) => {
                let foot = perches[k] + Vec3::new(facing.x * 0.6, 0.0, 0.8) * since.min(1.6);
                let low = ground(foot.xz() + origin) + 0.12;
                let y = (perches[k].y - 4.9 * since * since).max(low);
                let spin = if y > low { since * 7.0 } else { 1.5 };
                Transform::from_translation(foot.with_y(y)).with_rotation(facing * Quat::from_rotation_x(spin))
            }
        };
        stage.place(bird, to);
    }
    stage.show(built.bolt, popinjay.bolt.is_some());
    if let Some((from, to, gone)) = popinjay.bolt {
        stage.place(built.bolt, Transform::from_translation(from.lerp(to, gone)).looking_at(to + (to - from), Vec3::Y));
    }
    for (k, &flame) in built.flames.iter().enumerate() {
        let leap = 0.95 + 0.2 * (t * 9.0 + k as f32 * 2.0).sin() * (t * 5.7 + k as f32).sin();
        stage.place(flame, Transform::from_translation(place(field.spot(FIRES[plan.fires[k]])) + Vec3::Y * 0.12).with_rotation(Quat::from_rotation_y(0.6 * (t * 1.7).sin())).with_scale(Vec3::new(0.85, 0.85 * leap, 0.85)));
    }
    for (k, &glow) in built.glow.iter().enumerate() {
        stage.show(glow, night > 0.05);
        let at = place(field.spot(FIRES[plan.fires[k]])) + Vec3::Y * 0.7;
        stage.place(glow, Transform::from_translation(at).looking_at(at + (at - eyes), Vec3::Y).with_scale(Vec3::splat(2.0 + 4.0 * night)));
    }
    if away > PEOPLE * 1.3 {
        fair.lists.close(&mut stage);
        return;
    }
    // A bid is cheered, and the hammer that falls too.
    let bid = lot.map_or((usize::MAX, 0), |lot| (lot.i, world.fair().bids[lot.i].price));
    if bid != fair.bid {
        if fair.bid != (0, 0) || bid.1 > 0 {
            fair.cheer = 2.2;
            if let Some(sound) = sound.as_mut().filter(|_| dt > 0.0) {
                sound.play_at(if bid.0 == fair.bid.0 { Sfx::Cheer } else { Sfx::Coin }, place(field.stage().translation) + Vec3::Y * 2.0);
            }
        }
        fair.bid = bid;
    }
    fair.cheer -= dt;
    let light = night < DARK;
    let scene_of = Of { t, light, cheer: fair.cheer, lot: shown, seed: days.no as u32 * 8 + u32::from(days.town), hex: TOWN_COLOURS[usize::from(days.town)] };
    crowd.people.extend(people(&field, &plan, &scene_of).into_iter().map(|draw| Draw { at: place(draw.at), ..draw }));
    if plan.lists {
        let lists = Place { middle: middle + field.way(Vec2::Y * LISTS), along: -field.along };
        let luck = dice(days.no as u32, u32::from(days.town), 3);
        if !fair.lists.is_open() {
            fair.lists.open(lists, luck);
        }
        let day = Day { own: scene_of.hex, luck, champion: None, light, many: 26, dt };
        fair.lists.go_on(lists, &day, origin, ground, &art, &mut materials, &mut stage, &mut crowd, sound.as_deref_mut());
    }
}

/// Puts up what was made for this field: the stalls and all that, the tents, the birds and the fires.
#[allow(clippy::too_many_arguments)]
fn put_up(
    parts: Made,
    field: &Field,
    plan: &Plan,
    (town, local): (u8, Vec2),
    art: &FieldArt,
    [flame, glow]: [Handle<StandardMaterial>; 2],
    materials: &mut Assets<StandardMaterial>,
    stage: &mut Stage,
) -> Built {
    let place = |at: Vec3| at + Vec3::new(local.x, 0.0, local.y);
    let shape = parts.map(|mesh| mesh.map(|mesh| stage.meshes.add(mesh)));
    let mut roots = vec![stage.shape(None, &shape, art, Transform::from_xyz(local.x, 0.0, local.y))];
    for (i, &k) in plan.tents.iter().enumerate() {
        let (x, z, turn) = TENTS[k];
        let hex = [TOWN_COLOURS[usize::from(town)], 0x2b4f8f, 0xa8322c, 0x35603c][i % 4];
        let dyed = art.dyed(colour(hex), materials);
        let mut to = field.stand(Vec2::new(x, z), Vec2::Y, Vec2::ZERO);
        (to.translation, to.rotation) = (place(to.translation), to.rotation * Quat::from_rotation_y(turn));
        roots.push(stage.pavilion(art, &dyed, to));
    }
    let mut birds = Vec::new();
    for k in 0..if plan.mast { 5 } else { 0 } {
        let mesh = stage.meshes.add(fair_art::bird(k).mesh());
        birds.push(stage.part(None, &mesh, art.plain(), Transform::IDENTITY));
    }
    let mesh = stage.meshes.add(crate::figure::Geo::boxed(Vec3::new(0.03, 0.03, 0.55), 0x6a4a2a, Vec3::ZERO).mesh());
    let bolt = stage.part(None, &mesh, art.plain(), Transform::IDENTITY);
    let (tongues, disc) = (stage.meshes.add(crate::camp_art::flame()), stage.meshes.add(Rectangle::new(1.0, 1.0)));
    let (mut flames, mut glows) = (Vec::new(), Vec::new());
    for &k in &plan.fires {
        let at = place(field.spot(FIRES[k]));
        flames.push(stage.part(None, &tongues, &flame, Transform::from_translation(at + Vec3::Y * 0.12)));
        glows.push(stage.part(None, &disc, &glow, Transform::from_translation(at + Vec3::Y * 0.7).with_scale(Vec3::splat(5.0))));
    }
    for &entity in flames.iter().chain(&glows) {
        stage.commands.entity(entity).insert(NotShadowCaster);
    }
    roots.extend(birds.iter().chain(&flames).chain(&glows).chain([&bolt]));
    Built { roots, birds, bolt, lot: None, glow: glows, flames }
}

fn blazes(materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) -> [Handle<StandardMaterial>; 2] {
    let flame = StandardMaterial { base_color: Color::linear_rgb(5.2, 4.2, 3.4), unlit: true, alpha_mode: AlphaMode::Blend, double_sided: true, cull_mode: None, ..default() };
    let glow = StandardMaterial {
        base_color: LinearRgba::rgb(0.7, 0.34, 0.12).into(),
        base_color_texture: Some(images.add(crate::great_harbour::halo())),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        fog_enabled: false,
        double_sided: true,
        cull_mode: None,
        ..default()
    };
    [flame, glow].map(|material| materials.add(material))
}

/// The birds that were shot down fall, the bolt flies, and when the lord does not shoot others do.
fn fly(clock: Res<SimClock>, close: Res<CloseCamera>, mut popinjay: ResMut<Popinjay>, mut own: Local<f32>) {
    let dt = clock.delta_secs().clamp(0.0, 0.1);
    let popinjay = &mut *popinjay;
    if popinjay.place.is_none() {
        *own = 0.0;
        return;
    }
    for since in popinjay.down.iter_mut().flatten() {
        *since += dt;
    }
    if popinjay.lord {
        *own = 0.0;
        popinjay.lord = close.active();
        return;
    }
    let before = *own;
    *own += dt;
    let round = SHOT_EVERY * 7.0;
    if *own > round {
        *own -= round;
        popinjay.put_back();
        return;
    }
    let shot = (*own / SHOT_EVERY) as usize;
    if shot != (before / SHOT_EVERY) as usize && (1..=5).contains(&shot) {
        popinjay.down[[3, 1, 4, 2, 0][shot - 1]] = Some(0.0);
    }
}

/// What the people at the fair are told by: the time that has gone by, whether it is light, and what is being sold.
struct Of {
    t: f32,
    light: bool,
    cheer: f32,
    lot: Option<u8>,
    seed: u32,
    hex: u32,
}

/// Everybody at the fair but those round the lists, from its middle.
fn people(field: &Field, plan: &Plan, of: &Of) -> Vec<Draw> {
    let mut out = Vec::with_capacity(110);
    let part = |i: u32, k: u32| (dice(i, 40 + k, of.seed) & 0xffff) as f32 / 65535.0;
    // (at night only some are left)
    let stays = |i: u32| of.light || i % 3 == 0;
    let mut put = |i: u32, at: Vec2, way: Vec2, pose: Pose, (look, scale): (Look, f32), rise: f32| {
        if stays(i) {
            out.push(Draw { at: field.spot(at) + Vec3::Y * rise, yaw: field.yaw(way), pose, phase: of.t + i as f32 * 1.7, look, scale, ..default() });
        }
    };
    let merchant = |i: u32| {
        let robe = [0x7a2436, 0x2b4f8f, 0x5a3566, 0x35603c, 0x8a5a24, 0x3a3a44][dice(i, 1, of.seed) as usize % 6];
        let cap = if i % 2 == 0 { hat::CHAPERON } else { hat::FELT };
        (Look { body: robe, legs: 0x3a3230, skin: [0xe0b48c, 0xc99668, 0xecc8a4][i as usize % 3], hat: Some(cap), wear: Wear::Cloak, who: 1 + (dice(i, 2, of.seed) % 250) as u8, ..default() }, 1.0)
    };
    for &k in &plan.stalls {
        let (x, z, way) = STALLS[k];
        let k = k as u32;
        put(k * 3, Vec2::new(x + 0.5 * (part(k, 1) - 0.5), z + 0.05 * way), Vec2::Y * way, Pose::Idle, merchant(k), 0.0);
        for j in 0..1 + dice(k, 3, of.seed) % 2 {
            let i = 40 + k * 3 + j;
            let at = Vec2::new(x - 0.8 + 1.5 * j as f32 + 0.4 * part(i, 2), z + way * (2.0 + 0.35 * part(i, 3)));
            let look = watcher(i);
            put(i, at, Vec2::new(0.5 * (part(i, 4) - 0.5), -way), Pose::Idle, look, 0.0);
        }
    }
    if plan.stage {
        let floor = field.stage().translation.y + PLATFORM.y;
        let up = |at: Vec2| floor - field.spot(at).y;
        let seller = Look { body: of.hex, legs: CREAM, skin: 0xd9a877, hat: Some(hat::CHAPERON), wear: Wear::Cloak, tool: tool::STAFF, who: 21, ..default() };
        let at = STAGE + Vec2::new(-2.6, 0.9);
        put(300, at, Vec2::Y, if of.cheer > 0.0 { Pose::Cheer } else { Pose::Idle }, (seller, 1.0), up(at));
        let at = STAGE + Vec2::new(2.75, -1.25);
        put(303, at, Vec2::new(-0.3, 1.0), Pose::Idle, merchant(303), up(at));
        match of.lot {
            Some(fair::L_HORSES) => {
                for (k, x) in [-0.7, 1.1].into_iter().enumerate() {
                    let at = STAGE + Vec2::new(x, 0.1);
                    let horse = Look { mounted: true, riderless: true, coat: [0x3a2c24, 0xb9b0a2][k], ..default() };
                    put(306 + 3 * k as u32, at, Vec2::new(0.15, 1.0), Pose::Idle, (horse, 1.0), up(at));
                }
            }
            Some(fair::L_MASON) => {
                let at = STAGE + Vec2::new(0.4, 0.6);
                let mason = Look { body: 0x6a7a8a, legs: 0x4a3a2a, skin: 0xd9a877, hat: Some(hat::COIF), wear: Wear::Apron, tool: tool::HAMMER, who: 33, ..default() };
                put(306, at, Vec2::Y, Pose::Idle, (mason, 1.04), up(at));
            }
            _ => {}
        }
        for i in 0..27 {
            let (row, place) = (i / 9, i % 9);
            let own = 400 + i;
            let at = STAGE + Vec2::new((place as f32 - 4.0) * 1.12 + 0.6 * (part(own, 1) - 0.5) + 0.5 * (row % 2) as f32, 4.1 + 1.35 * row as f32 + 0.5 * part(own, 2));
            let cheers = of.cheer > 0.4 * part(own, 3) && dice(own, 4, of.seed) % 3 != 0;
            put(own, at, (STAGE - at).normalize(), if cheers && of.light { Pose::Cheer } else { Pose::Idle }, watcher(own), 0.0);
        }
    }
    if plan.mast {
        let to = (MAST - SHOOTERS).normalize();
        for k in 0..3 {
            let at = SHOOTERS + to.perp() * (1.7 * (k as f32 + 1.0)) - to * 0.4 * k as f32;
            let look = Look { body: [0x35603c, 0x8f2f2b, 0x8a5a24][k], legs: 0x3a3230, skin: 0xd9a877, hat: Some(hat::CAP), wear: Wear::Jerkin, tool: tool::CROSSBOW, who: 50 + k as u8, ..default() };
            put(500 + 3 * k as u32, at, to, [Pose::Fight, Pose::Fight, Pose::Idle][k], (look, 1.0), 0.0);
        }
        for i in 0..8 {
            let own = 520 + i;
            let at = SHOOTERS - to * (2.4 + 1.6 * part(own, 1)) + to.perp() * (-2.8 + 0.85 * i as f32);
            put(own, at, (MAST - at).normalize(), Pose::Idle, watcher(own), 0.0);
        }
    }
    if plan.ring {
        // They go round each other, and every now and then one lunges.
        let turn = of.t * 0.35;
        for k in 0..2 {
            let out = Vec2::from_angle(turn + PI * k as f32);
            let lunge = ((of.t * 0.7 + 1.9 * k as f32).sin() * 3.0 - 2.0).max(0.0);
            let look = Look { body: [0xd8cdb2, 0x9a5a34][k], legs: [0x3a3230, 0x54402e][k], skin: [0xe0b48c, 0xc99668][k], wear: Wear::Plain, who: 70 + k as u8, ..default() };
            if of.light {
                put(600 + 3 * k as u32, RING + out * (0.55 - 0.16 * lunge), -out, Pose::Fight, (look, 1.06), 0.0);
            }
        }
        for i in 0..13 {
            let own = 620 + i;
            let out = Vec2::from_angle(PI * 0.5 + 0.35 + (TAU - 0.7) * (i as f32 + 0.5 * part(own, 1)) / 13.0) * (fair_art::RING + 0.8 + 0.7 * part(own, 2));
            let cheers = of.light && (of.t * 0.7).sin() > 0.9 && dice(own, 5, of.seed) % 2 == 0;
            put(own, RING + out, -out.normalize(), if cheers { Pose::Cheer } else { Pose::Idle }, watcher(own), 0.0);
        }
    }
    for &k in &plan.fires {
        for (j, turn) in [0.4f32, 2.5, 4.6].into_iter().enumerate() {
            let own = 702 + (k * 3 + j) as u32 * 3;
            let out = Vec2::from_angle(turn);
            put(own, FIRES[k] + out * 1.75, -out, Pose::Sit, watcher(own), 0.0);
        }
    }
    // People who stroll through the street, up and down.
    const LANES: [f32; 5] = [-5.6, -4.9, 0.0, 0.7, 1.3];
    for i in 0..if of.light { 16u32 } else { 5 } {
        let own = 800 + i;
        let (look, scale) = watcher(own);
        let pace = 0.85 + 0.5 * part(own, 1);
        let long = 54.0;
        let gone = of.t * pace + part(own, 2) * 2.0 * long;
        let lap = gone.rem_euclid(2.0 * long);
        let (x, way) = if lap < long { (lap - long * 0.5, 1.0) } else { (long * 1.5 - lap, -1.0) };
        let at = Vec2::new(x, LANES[i as usize % 5] + 0.3 * (x * 0.16 + own as f32).sin());
        out.push(Draw { at: field.spot(at), yaw: field.yaw(Vec2::X * way), pose: Pose::Walk, phase: gone * steps(false, pace), speed: pace, look, scale, ..default() });
    }
    out
}

#[cfg(test)]
mod tests {
    use game_core::fair::FIELD;

    use super::*;

    fn level() -> (Field, Plan) {
        (Field::new(street(1), |off| 3.0 + off.x * 0.02), Plan::new(|_, _| true))
    }

    #[test]
    fn everything_stands_on_the_field_and_nothing_in_something_else() {
        let (_, plan) = level();
        assert_eq!((plan.stalls.len(), plan.tents.len(), plan.wagons.len(), plan.lists), (12, 4, 5, true));
        // each with how much room it takes
        let mut all: Vec<(String, Vec2, f32)> = vec![("pole".into(), POLE, 1.3), ("stage".into(), STAGE, 4.4), ("mast".into(), MAST, 0.3), ("ring".into(), RING, 3.6)];
        all.extend(STALLS.iter().enumerate().map(|(k, s)| (format!("stall {k}"), Vec2::new(s.0, s.1), 2.0)));
        all.extend(TENTS.iter().enumerate().map(|(k, s)| (format!("tent {k}"), Vec2::new(s.0, s.1), 2.3)));
        all.extend(WAGONS.iter().enumerate().map(|(k, s)| (format!("wagon {k}"), Vec2::new(s.0, s.1), 1.4)));
        all.extend(FIRES.iter().enumerate().map(|(k, at)| (format!("fire {k}"), *at, 1.9)));
        for x in -4..=4 {
            all.push((format!("lists {x}"), Vec2::new(x as f32 * 5.0, LISTS), 5.0));
        }
        for (i, a) in all.iter().enumerate() {
            assert!(a.1.length() + a.2 < FIELD + 0.5, "{} is off the field: {}", a.0, a.1.length() + a.2);
            for b in all[i + 1..].iter().filter(|b| !(a.0.starts_with("lists") && b.0.starts_with("lists"))) {
                assert!(a.1.distance(b.1) > a.2 + b.2, "{} stands in {}: {}", a.0, b.0, a.1.distance(b.1) - a.2 - b.2);
            }
        }
    }

    #[test]
    fn nobody_stands_in_a_stall_or_walks_through_the_pole() {
        let (field, plan) = level();
        let walk = FairWalk::new(&field, &plan, Vec2::ZERO);
        for lot in 0..fair::N_LOTS as u8 {
            for step in 0..60 {
                let of = Of { t: step as f32 * 3.7, light: true, cheer: if step % 4 == 0 { 1.0 } else { 0.0 }, lot: Some(lot), seed: 8 + u32::from(lot), hex: 0xa8322c };
                let all = people(&field, &plan, &of);
                assert!((95..150).contains(&all.len()), "{}", all.len());
                for draw in &all {
                    // (who sells stands in the stall, who is sold or sells on the platform)
                    let sells = STALLS.iter().any(|s| draw.at.xz().distance(field.way(Vec2::new(s.0, s.1))) < 0.5);
                    let on_stage = draw.at.y > field.stage().translation.y + 0.5;
                    let sits = draw.pose == Pose::Sit;
                    if !sells && !on_stage && !sits {
                        assert!(!walk.walls.block(draw.at.xz(), 0.2), "{:?} at {}", draw.pose, draw.at);
                    }
                    assert!(draw.at.is_finite() && draw.at.xz().length() < FIELD);
                }
            }
        }
        // at night there are fewer
        let night = Of { t: 5.0, light: false, cheer: 0.0, lot: None, seed: 3, hex: 0xa8322c };
        assert!(people(&field, &plan, &night).len() < 50);
    }

    #[test]
    fn one_goes_up_the_steps_of_the_platform_and_not_through_its_sides() {
        let (field, plan) = level();
        let middle = Vec2::new(40.0, -7.0);
        let walk = FairWalk::new(&field, &plan, middle);
        let at = |x: f32, z: f32| middle + field.way(STAGE + Vec2::new(x, z));
        let ground = field.stage().translation.y;
        let mut last = field.spot(STAGE + Vec2::new(-5.4, 0.0)).y;
        for k in 0..60 {
            let x = -5.4 + k as f32 * 0.1;
            let here = walk.floor(at(x, 0.0)).unwrap_or(field.spot(STAGE + Vec2::new(x, 0.0)).y);
            assert!(here - last < 0.48, "a step of {} at {x}", here - last);
            assert!(!walk.walls.block(at(x, 0.0), 0.3), "{x}");
            last = here;
        }
        assert!((last - ground - PLATFORM.y).abs() < 1e-3);
        assert!(walk.walls.block(at(PLATFORM.x, 0.0), 0.3) && walk.walls.block(at(0.0, PLATFORM.z), 0.3));
        assert_eq!(walk.floor(at(0.0, 6.0)), None);
    }

    #[test]
    fn the_whole_fair_is_not_too_heavy() {
        let (field, plan) = level();
        let parts = make(&field, &plan, 0xa8322c);
        let triangles: usize = parts.iter().flatten().filter_map(|mesh| mesh.indices()).map(|indices| indices.len() / 3).sum();
        eprintln!("{triangles} triangles");
        assert!(triangles < 60_000, "{triangles}");
    }
}
