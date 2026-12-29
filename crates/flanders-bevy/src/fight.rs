//! The soldiers in a fight, in the player's own village and in every other place, as
//! tools/assets/src/render/army.ts draws them: they walk from where one tick left them to where the next
//! one has them, lunge when they strike, flinch when they are hit and fall where they stood.
//! Archers in a tower stand on its roof, crossbowmen wind their bows, catapults throw, rams swing
//! and whoever has to cross water does so on a raft.
//!
//! A tick lasts two seconds. The browser only shows the blow that was under way at the end of it;
//! here a soldier who is known to be fighting goes on striking at the pace of his weapon, and the
//! arrows of one tick leave one after another, each together with the archer who looses it.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::{camera::primitives::Aabb, gltf::Gltf, prelude::*};
use game_core::World;

use crate::{
    battle_view::{BossMark, Marks, boss_look, boss_size},
    building_surfaces::BuildingMaterial,
    field_art::Stage,
    figure::{Crowd, Draw, FillCrowd, Geo, Look, Pose, mix},
    joinery::{FRAME, Joinery, SAWN},
    scene::{ModelLibrary, ScenePalette, WorldScene},
    session::{Session, SideColours, guildsman_look, soldier_look},
    simclock::SimClock,
    terrain::Ground,
    walls::WallTops,
};

/// How far from the eye a soldier is drawn.
const DRAWN: f32 = 360.0;
/// A soldier who stands for several men has a comrade at his shoulder up to this far away, and
/// only every other one of them is drawn beyond the second distance.
const SHOULDER: f32 = 80.0;
const THINNED: f32 = 200.0;
/// Ticks after which a fight that has just come into view is taken to be going on.
const QUIET: u8 = 2;
/// How long he flinches, a crossbow takes to wind and a catapult to throw, in seconds.
const HURT: f32 = 0.3;
const WINDING: f32 = 2.6;
const THROW: f32 = 1.0;
/// The catapult's arm at rest and at the top of its throw.
const ARM_REST: f32 = -0.68;
const ARM_THROW: f32 = 1.9;
const RAM: u8 = 5;
const CATAPULT: u8 = 4;
const CROSSBOW: u8 = 7;

pub(crate) struct FightPlugin;

impl Plugin for FightPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OwnFight>()
            .init_resource::<Toll>()
            .init_resource::<High>()
            .add_systems(Startup, prepare)
            .add_systems(
                Update,
                (
                    draw_own.in_set(FillCrowd),
                    (find_parts, work_engines, fill_cups).chain().after(FillCrowd),
                ),
            );
    }
}

/// The fight in the player's own village.
#[derive(Resource, Default)]
pub(crate) struct OwnFight(Fight);

/// Who was struck and who fell, for the blood and the bodies.
#[derive(Resource, Default)]
pub(crate) struct Toll {
    /// Where, and whether it killed him.
    pub struck: Vec<(Vec3, bool)>,
    pub felled: Vec<Felled>,
}

/// A soldier who fell, as he was drawn last.
#[derive(Clone, Copy)]
pub(crate) struct Felled {
    pub at: Vec3,
    pub yaw: f32,
    pub size: f32,
    pub look: Look,
    /// Seconds since they fell (0, but for the bodies that `--gore` stages).
    pub ago: f32,
}

/// The soldiers who stand well above the ground, on a wall or a tower: where on the map, and how
/// high their feet are.
#[derive(Resource, Default)]
pub(crate) struct High(Vec<(Vec2, f32)>);

impl High {
    /// The height of the feet of whoever stands here above the ground.
    pub(crate) fn at(&self, at: Vec2) -> Option<f32> {
        self.0
            .iter()
            .map(|&(place, height)| (place.distance_squared(at), height))
            .filter(|&(distance, _)| distance < 1.5 * 1.5)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, height)| height)
    }
}

#[derive(Resource)]
pub(crate) struct FightArt {
    raft: Handle<Mesh>,
    plain: Handle<StandardMaterial>,
}

/// Five logs with two poles lashed across them.
fn raft() -> Joinery {
    let mut raft = Joinery::default();
    let log = Geo::cylinder(0.17, 0.17, 1.0, 8, 0xffffff);
    for i in -2..=2_i32 {
        // no two trunks end on one line
        let (long, on) = (1.7 + (i as f32 * 2.7).sin() * 0.14, (i as f32 * 1.9).cos() * 0.06);
        let place = Transform::from_xyz(i as f32 * 0.32, 0.0, on)
            .with_rotation(Quat::from_rotation_x(FRAC_PI_2))
            .with_scale(Vec3::new(1.0, long, 1.0));
        raft.round(&log, place, SAWN.map(|c| c * (0.9 + 0.12 * (i as f32 * 4.1).sin())));
    }
    for z in [-0.55, 0.55] {
        raft.board(Transform::from_xyz(0.0, 0.18, z), Vec3::new(1.62, 0.09, 0.15), FRAME);
    }
    raft
}

fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(FightArt {
        raft: meshes.add(raft().mesh()),
        plain: materials.add(StandardMaterial {
            perceptual_roughness: 0.92,
            ..default()
        }),
    });
}

/// How long after its tick a shot is loosed, so that a volley does not leave as one.
pub(crate) fn loosed_after(shot: &[f32], tick: f32) -> f32 {
    scatter(shot[1] * 0.37 + shot[2] * 0.73 + shot[3] * 0.11) * spread(tick)
}

/// What one tick brings is spread over this many seconds.
fn spread(tick: f32) -> f32 {
    (tick * 0.6).min(1.2)
}

fn scatter(seed: f32) -> f32 {
    ((seed * 12.9898).sin() * 43_758.547).rem_euclid(1.0)
}

fn ranged(kind: u8) -> bool {
    matches!(kind, 1 | CATAPULT | CROSSBOW)
}

/// How long a blow lasts, and how long he takes from one to the next.
fn pace(kind: u8, boss: bool) -> (f32, f32) {
    match kind {
        _ if boss => (0.6, 1.5),
        1 | CROSSBOW => (0.4, 1.6),
        2 => (0.55, 1.0),
        RAM => (0.5, 2.5),
        6 => (0.55, 1.4),
        _ => (0.55, 1.2),
    }
}

/// How far forward a blow carries him.
fn lunge(left: f32, length: f32, reach: f32) -> f32 {
    if left <= 0.0 {
        return 0.0;
    }
    ((1.0 - left / length).clamp(0.0, 1.0) * PI).sin() * reach
}

/// The arm of a catapult with this much of its throw left: up in a quarter of the time, then
/// winched back.
fn arm(left: f32) -> f32 {
    let gone = 1.0 - left / THROW;
    if left <= 0.0 {
        ARM_REST
    } else if gone < 0.25 {
        ARM_REST + gone / 0.25 * (ARM_THROW - ARM_REST)
    } else {
        ARM_THROW - (gone - 0.25) / 0.75 * (ARM_THROW - ARM_REST)
    }
}

/// The stone lies in the cup until the arm is up, and a new one once it is nearly down again.
fn loaded(left: f32) -> bool {
    left <= 0.0 || !(0.15..=0.8).contains(&(1.0 - left / THROW))
}

/// A tower or keep whose archers stand on its roof.
#[derive(Clone, Copy)]
struct Tower {
    at: Vec2,
    ring: f32,
    top: f32,
}

/// Where a tick has a soldier, in the map's coordinates.
#[derive(Clone, Copy, Debug)]
struct Spot {
    at: Vec2,
    /// Where he is drawn: up on a wall that is on the wall walk, not beside it.
    stand: Vec2,
    yaw: f32,
    /// The height of his feet, and how much of that is the wall under them.
    feet: f32,
    wall: f32,
    /// The surface of the water he is in.
    water: Option<f32>,
    /// On top of a tower: where he looks out from and which way that is.
    roof: Option<(Vec3, f32)>,
}

impl Spot {
    fn of(u: &[f32], world: &World, bridges: &[f32], towers: &[Tower], tops: &WallTops) -> Self {
        let at = Vec2::new(u[2], u[3]);
        // (for attackers the core's number is the depth of the water they wade through)
        let water = (u[0] == 1.0 && u[9] > 0.02).then(|| world.height_at(at.x, at.y) + u[9] - 0.12);
        let up = if water.is_some() { 0.0 } else { u[9] };
        let top = (up > 0.5).then(|| tops.stand(world, at)).flatten();
        let stand = top.map_or(at, |top| top.xz());
        let ground = crate::scene::walk_ground(world, bridges, stand);
        let wall = top.map_or(up, |top| top.y - ground);
        let archer = u[0] == 0.0 && u[1] == 1.0;
        let tower = towers
            .iter()
            .filter(|_| archer)
            .find(|tower| tower.at.distance_squared(at) < 2.6 * 2.6);
        let roof = tower.map(|tower| {
            let out = (at - tower.at).normalize_or(Vec2::X);
            let stand = tower.at + out * tower.ring;
            let floor = world.height_at(tower.at.x, tower.at.y) + tower.top;
            (Vec3::new(stand.x, floor, stand.y), out.x.atan2(out.y))
        });
        Self {
            at,
            stand,
            yaw: FRAC_PI_2 - u[8],
            feet: water.map_or(ground, |surface| surface.max(ground)) + wall,
            wall,
            water,
            roof,
        }
    }
}

struct Man {
    side: u8,
    kind: u8,
    /// One of a guild, whom the bell of the belfry called.
    guild: bool,
    /// His kind (from 1) and name, whether he is enraged and whether his horn sounds.
    boss: Option<(u8, i32, bool, bool)>,
    /// How many he stands for.
    men: u8,
    health: f32,
    share: f32,
    from: Spot,
    to: Spot,
    /// As drawn last, in scene coordinates.
    at: Vec3,
    yaw: f32,
    seed: f32,
    gait: f32,
    speed: f32,
    /// Seconds left of the blow, of the fighting he is known to be in, and until the next blow.
    blow: f32,
    busy: f32,
    next: f32,
    hurt: f32,
    winding: f32,
    throw: f32,
    /// Seconds until he looses, is struck or falls.
    looses: Option<f32>,
    struck: Option<f32>,
    falls: Option<f32>,
    rolled: f32,
    engine: Option<Entity>,
    raft: Option<Entity>,
}

impl Man {
    fn new(u: &[f32], to: Spot, index: usize, origin: Vec2) -> Self {
        let seed = (to.at.x * 7.3 + to.at.y * 13.1 + index as f32).sin() * 3.7;
        Self {
            side: u[0] as u8,
            kind: u[1] as u8,
            guild: u[0] == 0.0 && game_core::cloth::guildsman(u[1] as u8, u[5]),
            boss: None,
            men: 1,
            health: u[4],
            share: 1.0,
            from: to,
            to,
            at: Vec3::new(to.stand.x - origin.x, to.feet, to.stand.y - origin.y),
            yaw: to.yaw,
            seed,
            gait: seed.abs() * 2.0,
            speed: 0.0,
            blow: 0.0,
            busy: 0.0,
            next: 0.0,
            hurt: 0.0,
            winding: 0.0,
            throw: 0.0,
            looses: None,
            struck: None,
            falls: None,
            rolled: 0.0,
            engine: None,
            raft: None,
        }
    }

    fn is_engine(&self) -> bool {
        self.boss.is_none() && matches!(self.kind, CATAPULT | RAM)
    }

    /// Whether he is on a horse.
    fn rides(&self) -> bool {
        self.boss.map_or(self.kind == 3, |(kind, ..)| matches!(kind, 1 | 4))
    }

    /// `gore` shows the blood of the wounded on their clothes.
    fn look(&self, colours: SideColours, now: f32, gore: bool) -> Look {
        let mut look = match self.boss {
            Some((kind, _, enraged, _)) => boss_look(kind, enraged, now),
            None if self.guild => guildsman_look(self.seed, colours),
            None => soldier_look(self.side, self.kind, self.seed, colours),
        };
        if self.hurt > 0.0 {
            // (one shade of it, or every man struck would need new materials frame after frame)
            return Look { body: mix(look.body, 0xff3a2a, 0.5), ..look };
        }
        if gore {
            look.blood = u8::from(self.share < 0.86) + u8::from(self.share < 0.45);
        }
        look
    }

    /// Takes over what a tick says about him. `fresh` is off while the fight has only just come
    /// into view: what happened before that is not shown as if it happens now.
    fn hear(&mut self, u: &[f32], to: Spot, men: u8, tick: f32, fresh: bool) {
        // from where he is drawn now, unless he is suddenly somewhere else altogether
        self.from = self.to;
        if self.from.at.distance_squared(to.at) > 40.0 * 40.0 {
            self.from = to;
        }
        self.to = to;
        self.men = men.max(1);
        self.share = if u[5] > 0.0 { u[4] / u[5] } else { 1.0 };
        let hit = u[4] < self.health - 0.01;
        self.health = u[4];
        self.boss = (u[10] > 0.0).then(|| (u[10] as u8, u[12] as i32, u[11] > 0.0, u[13] > 0.0));
        if !fresh {
            return;
        }
        let at = scatter(self.seed + self.health);
        if hit && self.kind != CATAPULT {
            self.struck = Some(at * spread(tick));
        }
        let (length, between) = pace(self.kind, self.boss.is_some());
        if u[7] > 0.0 && self.looses.is_none() && self.kind != CATAPULT {
            self.blow = self.blow.max(u[7].min(length));
            self.next = between;
            self.busy = (tick * 1.5).min(4.0);
        } else if hit && !ranged(self.kind) && self.kind != RAM {
            self.busy = self.busy.max(tick);
        }
    }

    /// Lets the time go by; returns whether he falls now.
    fn live(&mut self, dt: f32, toll: &mut Toll) -> bool {
        let due = |wait: &mut Option<f32>| {
            let left = wait.as_mut()?;
            *left -= dt;
            (*left <= 0.0).then(|| *wait = None)
        };
        for left in [&mut self.blow, &mut self.hurt, &mut self.winding, &mut self.throw] {
            *left = (*left - dt).max(0.0);
        }
        let (length, between) = pace(self.kind, self.boss.is_some());
        if due(&mut self.looses).is_some() {
            match self.kind {
                CATAPULT => self.throw = THROW,
                CROSSBOW => (self.blow, self.winding) = (length, WINDING + length),
                _ => self.blow = length,
            }
        }
        if due(&mut self.struck).is_some() {
            self.hurt = HURT;
            toll.struck.push((self.at + Vec3::Y * 1.1, false));
        }
        self.busy = (self.busy - dt).max(0.0);
        self.next -= dt;
        if self.busy > 0.0 && self.next <= 0.0 && self.speed < 0.3 && !ranged(self.kind) {
            self.blow = length;
            self.next = between * (0.9 + 0.2 * scatter(self.seed + self.busy));
        }
        due(&mut self.falls).is_some()
    }

    /// Moves him `share` of the way from one tick to the next. Returns whether he is afloat.
    fn walk(&mut self, share: f32, tick: f32, dt: f32, field: &Field) -> bool {
        let at = self.from.stand.lerp(self.to.stand, share);
        let mut way = self.from.stand.distance(self.to.stand) / tick;
        if share >= 1.0 {
            way = 0.0;
        }
        self.speed += (way - self.speed) * (dt * 5.0).min(1.0);
        if self.speed > 0.05 {
            self.gait += crate::figure::steps(self.rides(), self.speed) * self.speed * dt;
        }
        let turn = self.to.yaw - self.from.yaw;
        let turn = turn.sin().atan2(turn.cos());
        let facing = self.from.yaw + turn * (share * 3.0).min(1.0);
        if self.is_engine() {
            // heavy engines come round slowly
            let turn = facing - self.yaw;
            let turn = turn.sin().atan2(turn.cos());
            let most = 1.1 * dt + turn.abs() * (dt * 2.5).min(1.0);
            self.yaw += turn.clamp(-most, most);
        } else {
            self.yaw = facing;
        }
        let flat = at - field.origin;
        let before = self.at.xz();
        // the lie of the land between the two places, or the line between them where that is far
        // below it (a ditch he crosses on a plank, the bed of a stream)
        let between = self.from.feet + (self.to.feet - self.from.feet) * share;
        let mut feet = between;
        if field.near(flat) {
            let wall = self.from.wall + (self.to.wall - self.from.wall) * share;
            feet = (field.walk(at) + wall).max(between - 0.6);
        }
        let mut afloat = false;
        if let Some(surface) = self.from.water.into_iter().chain(self.to.water).reduce(f32::max) {
            afloat = field.walk(at) < surface - 0.3;
            if afloat {
                feet = surface + 0.12;
            }
        }
        self.at = Vec3::new(flat.x, feet, flat.y);
        if let Some((roof, out)) = self.to.roof {
            self.at = roof - Vec3::new(field.origin.x, 0.0, field.origin.y);
            if self.blow <= 0.0 {
                self.yaw = out;
            }
        } else if !afloat && dt > 0.0 {
            let ahead = Vec2::new(self.yaw.sin(), self.yaw.cos());
            self.rolled += (flat - before).dot(ahead);
        }
        afloat
    }

    /// Where the blow he strikes or the one he takes puts him.
    fn stance(&self) -> Vec3 {
        let (length, _) = pace(self.kind, self.boss.is_some());
        let reach = match self.boss {
            Some((1 | 4, ..)) => 0.7,
            Some(_) => 0.9,
            None if ranged(self.kind) => 0.0,
            None => 0.36,
        };
        let forward = lunge(self.blow, length, reach) - self.hurt / HURT * 0.16;
        self.at + Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos()) * forward
    }

    fn figure(&self, look: Look, now: f32) -> Draw {
        let (length, _) = pace(self.kind, self.boss.is_some());
        let walking = self.speed > 0.3 && self.blow <= 0.0;
        let pose = if walking {
            Pose::Walk
        } else if self.kind == CROSSBOW && self.boss.is_none() && self.winding > 0.0 && self.blow <= 0.0 {
            Pose::Work
        } else {
            Pose::Fight
        };
        Draw {
            at: self.stance(),
            yaw: self.yaw,
            pose,
            phase: if walking { self.gait } else { now + self.seed * 3.0 },
            speed: if walking { self.speed } else { 0.0 },
            look,
            scale: self.boss.map_or(1.0, |boss| boss_size(boss.0).0),
            swing: (pose == Pose::Fight).then(|| (self.blow / length).min(1.0)),
        }
    }

    fn pieces(&self) -> impl Iterator<Item = Entity> + use<> {
        self.engine.into_iter().chain(self.raft)
    }
}

/// The ground a fight is on.
pub(crate) struct Field<'a> {
    pub world: &'a World,
    pub ground: &'a Ground,
    pub origin: Vec2,
    pub eye: Vec3,
    bridges: &'a [f32],
}

impl Field<'_> {
    fn walk(&self, at: Vec2) -> f32 {
        crate::scene::drawn_walk_ground(self.ground, self.world, self.bridges, at)
    }

    fn near(&self, at: Vec2) -> bool {
        self.eye.xz().distance_squared(at) < 150.0 * 150.0
    }
}

/// What a frame needs to know of the time: the clock that stops when the game is paused, the
/// frame on that clock, how long a tick lasts and how long ago the last one was.
#[derive(Clone, Copy)]
pub(crate) struct Beat {
    pub now: f32,
    pub frame: f32,
    pub tick: f32,
    pub late: f32,
}

impl Beat {
    pub(crate) fn of(clock: &SimClock, ticks: &Time<Fixed>) -> Self {
        Self {
            now: clock.elapsed_secs(),
            frame: clock.delta_secs().min(0.2),
            tick: ticks.timestep().as_secs_f32().max(1e-3),
            late: ticks.overstep().as_secs_f32(),
        }
    }
}

/// What the fights are drawn with and on.
pub(crate) struct Props<'a, 'w, 's> {
    pub models: Option<&'a Gltf>,
    pub art: &'a FightArt,
    /// The painted wood of the walls, for the rafts.
    pub wood: Option<&'a Handle<BuildingMaterial>>,
    pub stage: &'a mut Stage<'w, 's>,
    pub marks: &'a mut Marks,
    pub toll: &'a mut Toll,
    pub high: &'a mut High,
    /// The blood and gore mode.
    pub gore: bool,
}

/// One fight, followed from tick to tick.
#[derive(Default)]
pub(crate) struct Fight {
    tick: Option<u64>,
    /// Seconds since that tick.
    since: f32,
    quiet: u8,
    men: Vec<Option<Man>>,
    bridges: Vec<f32>,
    /// Where one stands on the walls, and the walls that was for.
    tops: (Option<crate::walls::Layout>, WallTops),
    /// Engines and rafts nobody uses any more.
    left: Vec<Entity>,
}

impl Fight {
    /// Forgets it all: the place is out of sight.
    pub(crate) fn leave(&mut self, stage: &mut Stage) {
        self.left.extend(self.men.drain(..).flatten().flat_map(|man| man.pieces()));
        for piece in self.left.drain(..) {
            stage.drop(piece);
        }
        self.tick = None;
    }

    /// Takes over what the last tick made of the fight at the place with this `tag`.
    pub(crate) fn follow(
        &mut self,
        session: &Session,
        (tag, world): (i32, &World),
        origin: Vec2,
        beat: Beat,
    ) {
        let now = world.tick();
        if self.tick == Some(now) {
            return;
        }
        let before = self.tick.replace(now);
        self.since = beat.late.min(beat.tick);
        let on = world.battle_active();
        let units = if on {
            world.battle_units_flat()
        } else if self.men.is_empty() {
            return;
        } else {
            // the fight is over: how it ended, to see the last of them fall
            session.last_stand(tag, before).unwrap_or_default().to_vec()
        };
        if before.is_none_or(|before| now < before || now > before + 8) || self.men.is_empty() {
            self.quiet = QUIET;
        }
        let fresh = self.quiet == 0;
        self.quiet = self.quiet.saturating_sub(1);
        self.bridges = crate::scene::spans(world);
        let towers = if units.chunks_exact(14).any(|u| u[0] == 0.0 && u[1] == 1.0) {
            towers(world)
        } else {
            Vec::new()
        };
        if units.chunks_exact(14).any(|u| u[0] == 0.0 && u[9] > 0.5) {
            let layout = crate::walls::Layout::from_world(world);
            if self.tops.0.as_ref() != Some(&layout) {
                self.tops = (Some(layout), WallTops::of(world));
            }
        }
        let weights = world.battle_weights();
        let listed = units.len() / 14;
        let gone = self.men.drain(listed.min(self.men.len())..).flatten();
        self.left.extend(gone.flat_map(|man| man.pieces()));
        self.men.resize_with(listed, || None);
        for (index, (slot, u)) in self.men.iter_mut().zip(units.chunks_exact(14)).enumerate() {
            let old = slot
                .take()
                .filter(|man| (man.side, man.kind) == (u[0] as u8, u[1] as u8));
            let to = Spot::of(u, world, &self.bridges, &towers, &self.tops.1);
            if u[6] == 0.0 {
                // (who still has health has run from the field)
                *slot = match old {
                    Some(mut man) if fresh && u[4] <= 0.0 && man.falls.is_none() => {
                        man.falls = Some(scatter(man.seed) * spread(beat.tick));
                        (man.from, man.to) = (man.to, to);
                        Some(man)
                    }
                    Some(man) => {
                        self.left.extend(man.pieces());
                        None
                    }
                    None => None,
                };
                continue;
            }
            if !on {
                self.left.extend(old.iter().flat_map(Man::pieces));
                continue;
            }
            let mut man = old.unwrap_or_else(|| Man::new(u, to, index, origin));
            man.hear(u, to, weights.get(index).copied().unwrap_or(1), beat.tick, fresh);
            *slot = Some(man);
        }
        if fresh {
            self.loose(session.loosed(), beat.tick);
        }
        if self.men.iter().all(Option::is_none) {
            self.men.clear();
        }
    }

    /// Gives each shot of the tick to the man who stands where it came from.
    fn loose(&mut self, shots: &[f32], tick: f32) {
        for shot in shots.chunks_exact(7).filter(|shot| matches!(shot[0], 0.0 | 1.0)) {
            let from = Vec2::new(shot[1], shot[2]);
            let stone = shot[0] == 1.0;
            let archer = self
                .men
                .iter_mut()
                .flatten()
                .filter(|man| ranged(man.kind) && (man.kind == CATAPULT) == stone)
                .map(|man| (man.to.at.distance_squared(from), man))
                .filter(|(distance, man)| *distance < 2.0 * 2.0 && man.looses.is_none())
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, man)) = archer {
                man.looses = Some(loosed_after(shot, tick));
                man.blow = 0.0;
            }
        }
    }

    /// Draws everyone as he is this frame.
    pub(crate) fn draw(
        &mut self,
        (world, ground): (&World, &Ground),
        (origin, eye): (Vec2, Vec3),
        colours: SideColours,
        beat: Beat,
        props: &mut Props,
        out: &mut Vec<Draw>,
    ) {
        for piece in self.left.drain(..) {
            props.stage.drop(piece);
        }
        self.since += beat.frame;
        let share = (self.since / beat.tick).min(1.0);
        let field = Field { world, ground, origin, eye, bridges: &self.bridges };
        for (index, slot) in self.men.iter_mut().enumerate() {
            let Some(man) = slot else { continue };
            let falls = man.live(beat.frame, props.toll);
            let afloat = man.walk(share, beat.tick, beat.frame, &field);
            if falls {
                props.toll.struck.push((man.at + Vec3::Y * 1.1, true));
                if !man.is_engine() {
                    man.hurt = 0.0;
                    props.toll.felled.push(Felled {
                        at: man.at,
                        yaw: man.yaw,
                        size: man.boss.map_or(1.0, |boss| boss_size(boss.0).0),
                        look: man.look(colours, beat.now, props.gore),
                        ago: 0.0,
                    });
                }
                for piece in man.pieces() {
                    props.stage.drop(piece);
                }
                *slot = None;
                continue;
            }
            if man.to.roof.is_some() || man.to.wall > 0.5 {
                props.high.0.push((man.to.at, man.at.y));
            }
            let far = man.at.distance_squared(eye);
            let thinned = man.men > 1 && index % 2 == 1 && far > THINNED * THINNED;
            if far > DRAWN * DRAWN || thinned {
                for piece in man.pieces() {
                    props.stage.show(piece, false);
                }
                continue;
            }
            man.float(afloat, beat.now, props);
            if man.is_engine() {
                man.roll(afloat, beat.now, &field, props);
                continue;
            }
            if let Some((kind, name, enraged, horn)) = man.boss {
                props.marks.boss.get_or_insert(BossMark {
                    at: man.at,
                    yaw: man.yaw,
                    kind,
                    name,
                    share: man.share,
                    enraged,
                    horn,
                });
            } else if man.share < 0.999 {
                props.marks.wounded.push((man.at, man.side == 1, man.share));
            }
            let figure = man.figure(man.look(colours, beat.now, props.gore), beat.now);
            out.push(figure);
            if man.men > 1 && !afloat && man.to.wall < 0.3 && far < SHOULDER * SHOULDER {
                // his comrade, half a pace behind and to the side and a beat out of step
                let ahead = Vec2::new(man.yaw.sin(), man.yaw.cos());
                let side = Vec2::new(ahead.y, -ahead.x);
                let at = man.at.xz() + side * 0.85 - ahead * 0.6;
                let (length, _) = pace(man.kind, false);
                out.push(Draw {
                    at: Vec3::new(at.x, field.walk(at + origin), at.y),
                    phase: figure.phase + 0.7,
                    swing: figure.swing.map(|_| ((man.blow - 0.15) / length).clamp(0.0, 1.0)),
                    ..figure
                });
            }
        }
    }
}

impl Man {
    /// Puts a raft under him while he is on the water.
    fn float(&mut self, afloat: bool, t: f32, props: &mut Props) {
        if afloat && self.raft.is_none() {
            let raft = (
                Mesh3d(props.art.raft.clone()),
                Transform::default(),
                Visibility::Inherited,
            );
            let mut raft = props.stage.commands.spawn(raft);
            match props.wood {
                Some(wood) => raft.insert(MeshMaterial3d(wood.clone())),
                None => raft.insert(MeshMaterial3d(props.art.plain.clone())),
            };
            self.raft = Some(raft.id());
        }
        let Some(raft) = self.raft else { return };
        props.stage.show(raft, afloat);
        if !afloat {
            return;
        }
        let seed = self.seed;
        let place = if self.is_engine() {
            Transform::from_translation(self.at + Vec3::Y * ((t * 3.1 + seed).sin() * 0.025 - 0.28))
                .with_rotation(Quat::from_rotation_y(self.yaw))
                .with_scale(Vec3::new(1.6, 1.0, 2.8))
        } else {
            let turn = self.yaw + FRAC_PI_2 + (t * 2.0 + seed).sin() * 0.12;
            let pitch = (t * 1.7 + seed * 3.0).sin() * 0.08;
            let roll = (t * 2.3 + seed * 2.0).sin() * 0.14;
            Transform::from_translation(self.at + Vec3::Y * ((t * 3.1 + seed).sin() * 0.07 - 0.28))
                .with_rotation(Quat::from_euler(EulerRot::YXZ, turn, pitch, roll))
        };
        props.stage.place(raft, place);
    }

    /// Places a catapult or ram on the slope it stands on, and works its parts.
    fn roll(&mut self, afloat: bool, t: f32, field: &Field, props: &mut Props) {
        let name = format!("unit-{}-{}", self.side, self.kind);
        let Some(model) = props.models.and_then(|m| m.named_scenes.get(name.as_str())) else {
            return;
        };
        let engine = *self.engine.get_or_insert_with(|| {
            let engine = (Transform::default(), Visibility::Inherited, Engine::default());
            props.stage.commands.spawn(engine).id()
        });
        props.stage.model(engine, model);
        props.stage.show(engine, true);
        let mut at = self.at;
        let mut tilt = 0.0;
        if afloat {
            at.y += (t * 3.1 + self.seed).sin() * 0.025;
        } else {
            let ahead = Vec2::new(self.yaw.sin(), self.yaw.cos()) * crate::field::SIEGE_LENGTH * 0.5;
            let here = at.xz() + field.origin;
            let (nose, tail) = (field.walk(here + ahead), field.walk(here - ahead));
            tilt = -(nose - tail).atan2(crate::field::SIEGE_LENGTH) * 0.8;
            at.y = at.y.max((nose + tail) * 0.5);
        }
        let turned = Quat::from_euler(EulerRot::YXZ, self.yaw, tilt, 0.0);
        props.stage.place(engine, Transform::from_translation(at).with_rotation(turned));
        let radius = if self.kind == RAM { 0.43 } else { 0.46 };
        props.stage.commands.entity(engine).insert(Motion {
            arm: arm(self.throw),
            loaded: loaded(self.throw),
            log: lunge(self.blow, pace(RAM, false).0, 0.9),
            wheels: (self.rolled / radius) % TAU,
        });
    }
}

fn towers(world: &World) -> Vec<Tower> {
    let buildings = world.buildings_flat();
    buildings
        .chunks_exact(10)
        .filter_map(|b| {
            let (ring, top) = crate::garrison::roof(b[0] as u8, b[1] as usize)?;
            Some(Tower { at: Vec2::new(b[2], b[3]), ring, top })
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_own(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    // (not its `Transform`: the stage may change those)
    camera: Option<Single<&GlobalTransform, With<Camera3d>>>,
    (clock, ticks): (Res<SimClock>, Res<Time<Fixed>>),
    (library, libraries): (Option<Res<ModelLibrary>>, Res<Assets<Gltf>>),
    (art, palette): (Option<Res<FightArt>>, Option<Res<ScenePalette>>),
    mut own: ResMut<OwnFight>,
    mut stage: Stage,
    mut crowd: ResMut<Crowd>,
    (mut marks, mut toll, mut high): (ResMut<Marks>, ResMut<Toll>, ResMut<High>),
    prefs: Res<crate::settings::Prefs>,
) {
    marks.boss = None;
    marks.wounded.clear();
    high.0.clear();
    let (Some(session), Some(camera), Some(art)) = (session, camera, art) else {
        return;
    };
    let world = session.world();
    let ground = scene.ground();
    let origin = ground.origin();
    let beat = Beat::of(&clock, &ticks);
    own.0.follow(&session, (session.my_tag(), world), origin, beat);
    own.0.draw(
        (world, ground),
        (origin, camera.translation()),
        session.colours(),
        beat,
        &mut Props {
            models: library.and_then(|library| libraries.get(&library.0)),
            art: &art,
            wood: palette.as_ref().and_then(|palette| Some(&palette.masonry.as_ref()?[0])),
            stage: &mut stage,
            marks: &mut marks,
            toll: &mut toll,
            high: &mut high,
            gore: prefs.gore,
        },
        &mut crowd.people,
    );
}

/// The moving parts of a siege engine's model, once it has loaded.
#[derive(Component, Default)]
struct Engine {
    arm: Option<Entity>,
    stone: Option<Entity>,
    log: Option<Entity>,
    axles: Vec<Entity>,
}

/// How those parts are set this frame.
#[derive(Component, Clone, Copy, PartialEq)]
struct Motion {
    arm: f32,
    loaded: bool,
    log: f32,
    wheels: f32,
}

/// Finds the parts by where they sit in the model (`buildCatapult` and `buildRam` of crowd.ts),
/// so that an older asset pack does as well.
fn find_parts(
    mut engines: Query<(Entity, &mut Engine)>,
    children: Query<&Children>,
    nodes: Query<&Transform, Without<Engine>>,
    meshes: Query<(&Aabb, &ChildOf), With<Mesh3d>>,
) {
    for (root, mut engine) in &mut engines {
        if !engine.axles.is_empty() {
            continue;
        }
        let mut found = Engine::default();
        for part in children.iter_descendants(root) {
            if let Ok((bounds, node)) = meshes.get(part)
                && crate::field::is_axle(bounds.half_extents)
            {
                found.axles.push(node.parent());
            }
            let Ok(place) = nodes.get(part) else { continue };
            let sits = |x: f32, y: f32, z: f32| place.translation.distance(Vec3::new(x, y, z)) < 0.03;
            if sits(0.0, 1.69, 0.45) {
                found.arm = Some(part);
            } else if sits(0.0, 0.35, -2.3) {
                found.stone = Some(part);
            } else if sits(0.0, 1.19, 0.0) {
                found.log = Some(part);
            }
        }
        if !found.axles.is_empty() {
            *engine = found;
        }
    }
}

/// The dead animal in a catapult's cup, and whether its eyes are googly.
#[derive(Component, Clone, Copy, PartialEq)]
struct InCup(usize, bool);

/// Lays a dead animal in the cup in place of the stone, when the player wants that.
fn fill_cups(
    mut commands: Commands,
    (prefs, jests): (Res<crate::settings::Prefs>, Res<crate::jests::Jests>),
    (scene, dead): (Res<WorldScene>, Option<ResMut<crate::projectiles::Carcasses>>),
    engines: Query<(&Engine, &Motion, &GlobalTransform)>,
    children: Query<&Children>,
    mut cups: Query<(&mut InCup, &mut Mesh3d, &mut Transform)>,
    mut stones: Query<&mut Visibility, (With<Mesh3d>, Without<InCup>)>,
) {
    let Some(mut dead) = dead.filter(|_| prefs.carcasses || !cups.is_empty()) else { return };
    let googly = prefs.googly_eyes || jests.googly();
    for (engine, motion, place) in &engines {
        let Some(stone) = engine.stone else { continue };
        let parts = children.get(stone).map_or(&[][..], |parts| &parts[..]);
        let cup = parts.iter().copied().find(|&part| cups.contains(part));
        for &part in parts {
            if let Ok(mut shown) = stones.get_mut(part) {
                shown.set_if_neq(if prefs.carcasses { Visibility::Hidden } else { Visibility::Inherited });
            }
        }
        if !prefs.carcasses {
            if let Some(cup) = cup {
                commands.entity(cup).despawn();
            }
            continue;
        }
        let animal = dead.next(place.translation().xz() + scene.ground().origin());
        let wanted = InCup(animal, googly);
        match cup.and_then(|cup| cups.get_mut(cup).ok()) {
            // (the next one is laid in while the cup is empty)
            Some((mut lies, mut mesh, mut at)) if !motion.loaded && *lies != wanted => {
                (*lies, mesh.0, *at) = (wanted, dead.mesh(animal, googly), dead.in_cup(animal));
            }
            Some(_) => {}
            None => {
                let looks = (Mesh3d(dead.mesh(animal, googly)), MeshMaterial3d(dead.hide.clone()));
                commands.entity(stone).with_child((wanted, looks, dead.in_cup(animal)));
            }
        }
    }
}

fn work_engines(
    engines: Query<(&Engine, &Motion), Or<(Changed<Engine>, Changed<Motion>)>>,
    mut nodes: Query<&mut Transform, Without<Engine>>,
    mut shown: Query<&mut Visibility, Without<Engine>>,
) {
    for (engine, motion) in &engines {
        let mut set = |part: Option<Entity>, change: &dyn Fn(&mut Transform)| {
            if let Some(mut node) = part.and_then(|part| nodes.get_mut(part).ok()) {
                let mut to = *node;
                change(&mut to);
                node.set_if_neq(to);
            }
        };
        set(engine.arm, &|node| node.rotation = Quat::from_rotation_x(motion.arm));
        set(engine.log, &|node| node.translation.z = motion.log);
        for &axle in &engine.axles {
            set(Some(axle), &|node| node.rotation = Quat::from_rotation_x(motion.wheels));
        }
        if let Some(mut stone) = engine.stone.and_then(|stone| shown.get_mut(stone).ok()) {
            stone.set_if_neq(if motion.loaded { Visibility::Inherited } else { Visibility::Hidden });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot(x: f32, yaw: f32) -> Spot {
        Spot { at: Vec2::new(x, 0.0), stand: Vec2::new(x, 0.0), yaw, feet: 0.0, wall: 0.0, water: None, roof: None }
    }

    /// side, kind, x, y, health, most, alive, blow, face, height, boss, phase, name, aura
    fn unit(kind: f32, x: f32, health: f32, blow: f32) -> [f32; 14] {
        [0.0, kind, x, 0.0, health, 100.0, 1.0, blow, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]
    }

    fn man(kind: f32) -> Man {
        Man::new(&unit(kind, 0.0, 100.0, 0.0), spot(0.0, 0.0), 3, Vec2::ZERO)
    }

    #[test]
    fn a_struck_man_flinches_once_and_strikes_back() {
        let (mut man, mut toll) = (man(0.0), Toll::default());
        man.hear(&unit(0.0, 0.0, 80.0, 0.0), spot(0.0, 0.0), 1, 2.0, true);
        let (mut hurt, mut blows, mut before) = (0, 0, 0.0);
        for _ in 0..120 {
            man.live(1.0 / 60.0, &mut toll);
            hurt += usize::from(man.hurt > HURT - 0.001);
            blows += usize::from(man.blow > before);
            before = man.blow;
        }
        assert_eq!((hurt, toll.struck.len()), (1, 1));
        assert!((1..=2).contains(&blows), "{blows}");
        assert!(!toll.struck[0].1, "he lives");
    }

    #[test]
    fn what_happened_before_the_fight_came_into_view_is_not_shown() {
        let (mut man, mut toll) = (man(0.0), Toll::default());
        man.hear(&unit(0.0, 0.0, 50.0, 0.5), spot(0.0, 0.0), 1, 2.0, false);
        for _ in 0..120 {
            assert!(!man.live(1.0 / 60.0, &mut toll));
            assert_eq!((man.blow, man.hurt), (0.0, 0.0));
        }
        assert!(toll.struck.is_empty());
    }

    #[test]
    fn a_catapult_throws_its_stone_and_loads_the_next() {
        let (mut catapult, mut toll) = (man(4.0), Toll::default());
        let mut fight = Fight { men: vec![None], ..default() };
        assert!((arm(catapult.throw) - ARM_REST).abs() < 1e-5 && loaded(catapult.throw));
        catapult.to = spot(1.0, 0.0);
        fight.men[0] = Some(catapult);
        // an archer's arrow is not his
        fight.loose(&[0.0, 1.0, 0.0, 30.0, 0.0, 0.0, 1.0], 2.0);
        assert!(fight.men[0].as_ref().unwrap().looses.is_none());
        fight.loose(&[1.0, 1.2, 0.0, 30.0, 0.0, 0.0, 4.0], 2.0);
        let catapult = fight.men[0].as_mut().unwrap();
        let (mut highest, mut empty) = (ARM_REST, 0);
        for _ in 0..180 {
            catapult.live(1.0 / 60.0, &mut toll);
            highest = f32::max(highest, arm(catapult.throw));
            empty += usize::from(!loaded(catapult.throw));
        }
        assert!(highest > 1.7, "{highest}");
        assert!((30..50).contains(&empty), "{empty}");
        assert!(loaded(catapult.throw) && arm(catapult.throw) == ARM_REST);
    }

    #[test]
    fn shots_leave_within_their_tick() {
        for i in 0..200 {
            let shot = [0.0, i as f32 * 1.7, i as f32 * -0.9, 40.0, 3.0, 0.0, 1.0];
            for tick in [2.0, 1.0, 0.25] {
                let wait = loosed_after(&shot, tick);
                assert!(wait >= 0.0 && wait < tick, "{wait} of {tick}");
            }
        }
    }

    #[test]
    fn whoever_stands_high_is_found_by_where_he_stands() {
        let high = High(vec![(Vec2::new(4.0, 0.0), 9.0), (Vec2::new(5.0, 0.0), 3.0)]);
        assert_eq!(high.at(Vec2::new(4.4, 0.0)), Some(9.0));
        assert_eq!(high.at(Vec2::new(4.8, 0.0)), Some(3.0));
        assert_eq!(high.at(Vec2::new(9.0, 0.0)), None);
    }
}
