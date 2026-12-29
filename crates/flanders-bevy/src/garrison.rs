//! The soldiers of a village at peace, as in the browser (tools/assets/src/render/army.ts): the standing
//! army drilling before the barracks with its engines, archers pacing the tops of towers and keeps,
//! crossbowmen on the walls, guards who walk their rounds through the village and along the wall
//! walks. In a raid the guards on the walls take bows to the crenels nearest the raiders.

use std::f32::consts::{PI, TAU};

use bevy::{gltf::Gltf, prelude::*};
use game_core::World;

use crate::{
    field_art::Stage,
    figure::{Crowd, Draw, FillCrowd, Look, Pose},
    projectiles::Volley,
    scene::{ModelLibrary, WorldScene, walk_ground},
    session::{Session, SideColours, soldier_look},
    simclock::SimClock,
    villagers::Village,
};

const WALL: u8 = 2;
const TOWER: u8 = 3;
const BARRACKS: u8 = 19;
const GATE: u8 = 22;
const KEEP: u8 = 26;
/// Fences, moats, bridges and shaped ground: no guard walks out to these.
const NO_ROUND: [u8; 6] = [21, 23, 24, 32, 33, 34];
/// How high and how far out archers stand, by tier.
const TOWER_TOP: [f32; 4] = [5.2, 4.6, 7.3, 9.1];
const TOWER_RING: [f32; 4] = [1.0, 1.35, 1.68, 2.02];
const KEEP_TOP: [f32; 4] = [6.4, 8.9, 11.5, 14.1];
const KEEP_RING: [f32; 4] = [1.9, 2.8, 3.3, 3.7];
const WALL_TOP: [f32; 4] = [2.4, 3.0, 3.8, 4.4];

/// How far out and how high archers stand on a tower or keep, or none for other buildings.
pub(crate) fn roof(kind: u8, tier: usize) -> Option<(f32, f32)> {
    let tier = tier.min(3);
    match kind {
        TOWER => Some((TOWER_RING[tier], TOWER_TOP[tier])),
        KEEP => Some((KEEP_RING[tier], KEEP_TOP[tier])),
        _ => None,
    }
}
/// How far apart the crossbowmen on one piece of wall stand.
const POST_GAP: f32 = 0.7;
/// How far the guards on the walls shoot.
const BOWSHOT: f32 = 48.0;
/// How often the village is looked at for changes, in seconds.
const LOOK_AGAIN: f32 = 0.5;

pub(crate) struct GarrisonPlugin;

impl Plugin for GarrisonPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Garrison>()
            .add_systems(Update, stand.in_set(FillCrowd));
    }
}

/// An archer's stroll round the top of a tower.
#[derive(Clone, Copy, Debug)]
struct Stroll {
    middle: Vec2,
    ring: f32,
    from: f32,
    swing: f32,
    rate: f32,
    phase: f32,
    walked: f32,
    last: f32,
}

#[derive(Clone, Copy, Debug)]
enum Duty {
    Drill(usize),
    Watch,
    Stroll(Stroll),
}

struct Soldier {
    at: Vec3,
    yaw: f32,
    look: Look,
    duty: Duty,
}

/// Somebody on a round.
#[derive(Clone, Copy, Default)]
struct Walker {
    at: Vec2,
    yaw: f32,
    speed: f32,
    gait: f32,
    wait: f32,
}

impl Walker {
    /// A step towards `to`; whether it is already there.
    fn step(&mut self, to: Vec2, pace: f32, near: f32, dt: f32) -> bool {
        let way = to - self.at;
        let far = way.length();
        if far < near {
            return true;
        }
        let step = far.min(pace * dt);
        self.at += way / far * step;
        self.face(way, dt * 6.0);
        self.speed += (step / dt.max(0.001) - self.speed) * (dt * 5.0).min(1.0);
        self.gait += PI * step / (0.55 + 0.13 * self.speed);
        false
    }

    /// Turns a share of the way towards `way`; how far it still had to turn.
    fn face(&mut self, way: Vec2, share: f32) -> f32 {
        let turn = way.x.atan2(way.y) - self.yaw;
        let turn = turn.sin().atan2(turn.cos());
        self.yaw += turn * share.min(1.0);
        turn
    }

    fn stand(&mut self, dt: f32) {
        self.wait -= dt;
        self.speed *= 0.8;
    }
}

struct Guard {
    walker: Walker,
    look: Look,
    rounds: Vec<Vec2>,
    next: usize,
    route: Vec<Vec2>,
    leg: usize,
}

struct WallGuard {
    walker: Walker,
    height: f32,
    look: Look,
    bow: Look,
    points: Vec<Vec3>,
    i: usize,
    back: bool,
    alert: bool,
    shot: f32,
}

#[derive(Resource, Default)]
pub(crate) struct Garrison {
    checked: f32,
    seen: Vec<u32>,
    soldiers: Vec<Soldier>,
    guards: Vec<Guard>,
    on_walls: Vec<WallGuard>,
    engines: Vec<Entity>,
    bridges: Vec<f32>,
    shown: bool,
}

/// The village a garrison belongs to, and what its soldiers wear.
pub(crate) struct Post<'a> {
    pub world: &'a World,
    pub colours: SideColours,
    pub models: Option<&'a Gltf>,
    pub ground: &'a crate::terrain::Ground,
}

/// One figure stands for a few men, so a big army costs little to draw.
fn shown(count: u32) -> usize {
    if count <= 3 {
        count as usize
    } else {
        10.min(count.div_ceil(4) as usize)
    }
}

fn place(row: &[f32]) -> Vec2 {
    Vec2::new(row[2], row[3])
}

/// Where the standing army stands: for each figure its kind, place and row. Engines (4 a catapult,
/// 5 a ram) stand in rows of four behind the men.
fn drill(army: &[u32], yard: Vec2, yaw: f32) -> Vec<(u8, Vec2, usize)> {
    let (sin, cos) = yaw.sin_cos();
    let spot = |across: f32, along: f32| {
        yard + Vec2::new(across * cos + along * sin, along * cos - across * sin)
    };
    let count = |kind: usize| army.get(kind).map_or(0, |&n| shown(n));
    let men: Vec<u8> = (0..4u8)
        .flat_map(|kind| std::iter::repeat_n(kind, count(usize::from(kind))))
        .collect();
    let mut out: Vec<_> = men
        .iter()
        .enumerate()
        .map(|(k, &kind)| {
            let row = k / 8;
            (kind, spot(((k % 8) as f32 - 3.5) * 1.6, row as f32 * 1.7), row)
        })
        .collect();
    let first = men.len().div_ceil(8) as f32 * 1.7 + if men.is_empty() { 0.0 } else { 1.4 };
    let (catapults, rams) = (count(4), count(5));
    let columns = (catapults + rams).clamp(1, 4);
    out.extend((0..catapults + rams).map(|i| {
        let across = ((i % columns) as f32 - (columns - 1) as f32 * 0.5) * 4.4;
        let row = i / columns;
        let kind = if i < catapults { 4 } else { 5 };
        (kind, spot(across, first + row as f32 * 4.4), row)
    }));
    out
}

/// Where the army can stand in rows without anybody standing in a rock or a house: where it belongs, or as near to that as
/// can be. Where there is no such place, those who have no room stay indoors.
fn parade(army: &[u32], yard: Vec2, yaw: f32, stands: impl Fn(u8, Vec2) -> bool) -> Vec<(u8, Vec2, usize)> {
    const STEP: f32 = 1.5;
    const REACH: i32 = 16;
    let mut places: Vec<IVec2> = (-REACH..=REACH).flat_map(|x| (-REACH..=REACH).map(move |y| IVec2::new(x, y))).collect();
    places.sort_unstable_by_key(|at| (at.length_squared(), at.x, at.y));
    let mut best: (usize, Vec<_>) = (0, Vec::new());
    for place in places {
        let mut rows = drill(army, yard + place.as_vec2() * STEP, yaw);
        let all = rows.len();
        rows.retain(|&(kind, at, _)| stands(kind, at));
        if rows.len() == all {
            return rows;
        }
        if rows.len() > best.0 {
            best = (rows.len(), rows);
        }
    }
    best.1
}

/// The way a wall piece runs: towards its nearest neighbour within 7, else its own rotation.
fn wall_along(rows: &[&[f32]], own: &[f32]) -> Vec2 {
    rows.iter()
        .filter(|row| matches!(row[0] as u8, WALL | GATE))
        .map(|row| place(row) - place(own))
        .filter(|way| (0.01..49.0).contains(&way.length_squared()))
        .min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
        .map_or_else(
            || Vec2::from_angle(-own[4] * std::f32::consts::FRAC_PI_4),
            Vec2::normalize,
        )
}

/// The rounds of the village guard: just inside the outermost building in each of six directions,
/// and inside the walls where there are walls.
fn rounds(rows: &[&[f32]]) -> Vec<Vec2> {
    const SECTORS: usize = 6;
    let Some(hall) = rows.first() else {
        return Vec::new();
    };
    let middle = place(hall);
    let sector = |way: Vec2| {
        (((way.y.atan2(way.x) + PI) / TAU * SECTORS as f32) as usize) % SECTORS
    };
    let mut wall = [f32::INFINITY; SECTORS];
    for row in rows.iter().skip(1) {
        if matches!(row[0] as u8, WALL | GATE) {
            let way = place(row) - middle;
            let k = sector(way);
            wall[k] = wall[k].min(way.length());
        }
    }
    let mut best: [Option<(f32, Vec2)>; SECTORS] = [None; SECTORS];
    for row in rows.iter().skip(1) {
        let kind = row[0] as u8;
        if matches!(kind, WALL | GATE) || NO_ROUND.contains(&kind) {
            continue;
        }
        let way = place(row) - middle;
        let (far, k) = (way.length(), sector(way));
        if far > 7.0 && far <= wall[k] - 2.5 && best[k].is_none_or(|(least, _)| far > least) {
            let off = game_core::footprint_of(kind, row[1] as u8) + 2.0;
            best[k] = Some((far, place(row) - way / far * off));
        }
    }
    let points: Vec<Vec2> = best.into_iter().flatten().map(|(_, at)| at).collect();
    if points.len() >= 2 {
        return points;
    }
    let reach = 9.0 + hall[1];
    (0..4)
        .map(|q| middle + Vec2::from_angle(q as f32 * 1.57) * reach)
        .collect()
}

impl Garrison {
    fn sync(&mut self, post: &Post, stage: &mut Stage) {
        let &Post { world, colours, models, ground } = post;
        let origin = ground.origin();
        let flat = world.buildings_flat();
        let army = world.army();
        let garrison = world.garrison_flat();
        let look = |kind: u8, seed: f32| soldier_look(0, kind, seed, colours);
        let mut seen = vec![look(0, 0.0).body, look(0, 0.0).arms, world.terrain_version(), u32::from(models.is_some())];
        seen.extend(&army);
        for (row, &men) in flat.chunks_exact(10).zip(&garrison) {
            seen.extend(row[..5].iter().map(|v| v.to_bits()));
            seen.push(men);
        }
        seen.extend(world.options_flat());
        if seen == self.seen {
            return;
        }
        self.seen = seen;
        self.bridges = crate::scene::spans(world);
        let rows: Vec<&[f32]> = flat.chunks_exact(10).collect();
        let Some(&hall) = rows.first() else {
            return;
        };
        let ground = |at: Vec2| walk_ground(world, &self.bridges, at);
        let mut soldiers = Vec::new();
        let mut post = |kind: u8, at: Vec2, up: f32, yaw: f32, duty: Duty| {
            soldiers.push(Soldier {
                at: Vec3::new(at.x, ground(at) + up, at.y),
                yaw,
                look: look(kind, at.x * 3.1 + at.y),
                duty,
            });
        };
        // the standing army drills before the barracks, or beside the hall
        let (yard, yaw) = rows
            .iter()
            .find(|row| row[0] as u8 == BARRACKS)
            .map_or((place(hall) + 11.0, 0.0), |row| {
                let yaw = row[4] * std::f32::consts::FRAC_PI_4;
                (place(row) + Vec2::new(yaw.sin(), yaw.cos()) * 8.0, yaw)
            });
        for entity in self.engines.drain(..) {
            stage.commands.entity(entity).despawn();
        }
        let mut solid = crate::deposits::solid(world, Vec2::ZERO);
        solid.add_village(world, Vec2::ZERO);
        solid.add_buildings(world, Vec2::ZERO);
        let dry = |at: Vec2| world.height_at(at.x, at.y) > world.walk_water_level(at.x, at.y) + 0.2;
        let stands = |kind: u8, at: Vec2| !solid.block(at, if kind < 4 { 0.45 } else { 1.7 }) && dry(at);
        for (kind, at, row) in parade(&army, yard, yaw, stands) {
            if kind < 4 {
                post(kind, at, 0.0, yaw, Duty::Drill(row));
                continue;
            }
            let Some(model) = models.and_then(|m| m.named_scenes.get(format!("unit-0-{kind}").as_str()))
            else {
                continue;
            };
            let ahead = Vec2::new(yaw.sin(), yaw.cos()) * 1.6;
            let (nose, tail) = (ground(at + ahead), ground(at - ahead));
            let y = ground(at).max((nose + tail) * 0.5);
            let tilt = -(nose - tail).atan2(3.2) * 0.8;
            let local = at - origin;
            let engine = stage
                .commands
                .spawn((
                    Transform::from_xyz(local.x, y, local.y)
                        .with_rotation(Quat::from_euler(EulerRot::YXZ, yaw, tilt, 0.0)),
                    if self.shown { Visibility::Inherited } else { Visibility::Hidden },
                ))
                .id();
            stage.model(engine, model);
            self.engines.push(engine);
        }
        let tops = crate::walls::WallTops::of(world);
        for (row, &men) in rows.iter().zip(&garrison) {
            let (kind, tier, at) = (row[0] as u8, (row[1] as usize).min(3), place(row));
            let n = men as f32;
            if let Some((ring, top)) = roof(kind, tier) {
                // everybody stands on one floor, whatever the slope beneath the tower
                let floor = ground(at) + top;
                for j in 0..men {
                    let from = j as f32 / n * TAU + 0.4;
                    let stand = at + Vec2::from_angle(from) * ring;
                    let stroll = Stroll {
                        middle: at,
                        ring,
                        from,
                        swing: if men > 1 { (PI / n * 0.7).min(0.9) } else { 1.4 },
                        rate: 0.22 + 0.05 * ((j * 7) % 3) as f32,
                        phase: j as f32 * 2.3 + at.x * 0.1,
                        walked: 0.0,
                        last: from,
                    };
                    let up = floor - ground(stand);
                    post(1, stand, up, PI * 0.5 - from, Duty::Stroll(stroll));
                }
            } else if kind == WALL && men > 0 {
                let along = wall_along(&rows, row);
                let normal = along.perp();
                let out = normal * if (at - place(hall)).dot(normal) < 0.0 { -1.0 } else { 1.0 };
                let floor = ground(at) + WALL_TOP[tier];
                for j in 0..men {
                    let stand = at + along * (j as f32 - (n - 1.0) * 0.5) * POST_GAP;
                    // (where a tower stands on the wall they keep watch from its top)
                    let top = tops.stand(world, stand).unwrap_or(Vec3::new(stand.x, floor, stand.y));
                    post(7, top.xz(), top.y - ground(top.xz()), out.x.atan2(out.y), Duty::Watch);
                }
            }
        }
        self.soldiers = soldiers;

        let points = rounds(&rows);
        let mut old = std::mem::take(&mut self.guards).into_iter();
        for g in 0..2 * (hall[1] as usize + 1) {
            let mut rounds = points.clone();
            rounds.rotate_left(g % points.len());
            if g % 2 == 1 {
                rounds.reverse();
            }
            let k = g as f32;
            let walker = old.next().map_or_else(
                || Walker {
                    at: rounds[0] + Vec2::new(k.sin(), k.cos()) * 2.0,
                    gait: k,
                    ..default()
                },
                |guard| Walker { speed: 0.0, ..guard.walker },
            );
            self.guards.push(Guard {
                walker: Walker { wait: k * 1.3, ..walker },
                look: look(0, k),
                rounds,
                next: 0,
                route: Vec::new(),
                leg: 0,
            });
        }

        // two on each stretch of wall with a stair, one walking each way
        let mut old = std::mem::take(&mut self.on_walls).into_iter().peekable();
        for (points, stairs) in crate::walls::guard_walks(world) {
            for g in 0..if points.len() - stairs > 3 { 2 } else { 1 } {
                let id = self.on_walls.len() as f32;
                let same = old.next_if(|guard| guard.points.len() == points.len());
                let guard = same.unwrap_or_else(|| {
                    let i = if g == 0 { 0 } else { points.len() / 2 };
                    WallGuard {
                        walker: Walker {
                            at: points[i].xz(),
                            wait: g as f32 * 3.0,
                            gait: id,
                            ..default()
                        },
                        height: points[i].y,
                        look: Look::default(),
                        bow: Look::default(),
                        points: Vec::new(),
                        i,
                        back: g == 1,
                        alert: false,
                        shot: 0.4 + (id % 5.0) * 0.37,
                    }
                });
                self.on_walls.push(WallGuard {
                    points: points.clone(),
                    look: look(0, id + 3.0),
                    bow: look(1, id + 3.0),
                    ..guard
                });
            }
        }
    }

    fn patrol(&mut self, village: &mut Village, dt: f32) {
        for (k, guard) in self.guards.iter_mut().enumerate() {
            if guard.walker.wait > 0.0 {
                guard.walker.stand(dt);
                continue;
            }
            let Some(&to) = guard.route.get(guard.leg) else {
                let next = (guard.next + 1) % guard.rounds.len();
                // the way is planned aside: until it is there the guard stands
                let Some(way) = village.way(guard.walker.at, guard.rounds[next]) else {
                    guard.walker.speed *= 0.8;
                    continue;
                };
                guard.next = next;
                guard.leg = 1;
                guard.route = way.unwrap_or_default();
                if guard.route.len() < 2 {
                    // no way on foot, a moat in between: it stays on its side
                    guard.route.clear();
                    guard.walker.wait = 3.0;
                }
                continue;
            };
            if guard.walker.step(to, 1.7, 0.15, dt) {
                guard.leg += 1;
                if guard.leg >= guard.route.len() {
                    guard.walker.wait = 2.0 + (k as f32 * 0.7) % 3.0;
                }
            }
        }
    }

    fn walk_walls(&mut self, dt: f32) {
        for (id, guard) in self.on_walls.iter_mut().enumerate() {
            guard.alert = false;
            if guard.walker.wait > 0.0 {
                guard.walker.stand(dt);
                continue;
            }
            if !guard.climb(1.5, dt) {
                continue;
            }
            let end = if guard.back { 0 } else { guard.points.len() - 1 };
            if guard.i == end {
                guard.back = !guard.back;
                guard.walker.wait = 4.0 + (id as f32 * 1.3) % 3.0;
            } else if guard.back {
                guard.i -= 1;
            } else {
                guard.i += 1;
            }
        }
    }

    /// Each guard goes along its walk to the crenel nearest the closest raider in range, turns to
    /// face it and looses an arrow every couple of seconds.
    fn defend(&mut self, foes: &[Vec2], arrows: &mut Vec<(Vec3, Vec2)>, t: f32, dt: f32) {
        for (id, guard) in self.on_walls.iter_mut().enumerate() {
            let own = guard.walker.at;
            let foe = foes
                .iter()
                .copied()
                .filter(|foe| foe.distance_squared(own) < BOWSHOT * BOWSHOT)
                .min_by(|a, b| a.distance_squared(own).total_cmp(&b.distance_squared(own)));
            guard.alert = foe.is_some();
            let Some(foe) = foe else {
                guard.walker.speed *= 0.8;
                continue;
            };
            let last = guard.points.len() - 1;
            let mut best = (0..=last)
                .min_by(|&a, &b| {
                    let far = |i: usize| guard.points[i].xz().distance_squared(foe);
                    far(a).total_cmp(&far(b))
                })
                .unwrap_or(guard.i);
            if id % 2 == 1 {
                // the second of a stretch a few points along, so the two do not stand on one spot
                best = if best > guard.points.len() / 2 {
                    best.saturating_sub(3)
                } else {
                    (best + 3).min(last)
                };
            }
            if !guard.climb(2.2, dt) {
                continue;
            }
            if guard.i != best {
                guard.i = if best > guard.i { guard.i + 1 } else { guard.i - 1 };
                continue;
            }
            guard.walker.speed *= 0.7;
            let turn = guard.walker.face(foe - own, dt * 6.0);
            guard.shot -= dt;
            if guard.shot <= 0.0 && turn.abs() < 0.4 {
                guard.shot = 1.7 + (id as f32 * 0.618 + t * 0.37).fract() * 1.2;
                arrows.push((Vec3::new(own.x, guard.height + 1.45, own.y), foe));
            }
        }
    }

    fn draw(&mut self, world: &World, drawn: &crate::terrain::Ground, t: f32, battle: bool, out: &mut Vec<Draw>) {
        let origin = drawn.origin();
        let mut push = |at: Vec3, yaw: f32, look: Look, pose: Pose, phase: f32, speed: f32, swing| {
            out.push(Draw {
                at: Vec3::new(at.x - origin.x, at.y, at.z - origin.y),
                yaw,
                pose,
                phase,
                speed,
                look,
                scale: 1.0,
                swing,
            });
        };
        let on_foot = |walker: &Walker, idle: f32| {
            if walker.speed > 0.3 {
                (Pose::Walk, walker.gait, walker.speed)
            } else {
                (Pose::Idle, t + idle, 0.0)
            }
        };
        for (id, guard) in self.on_walls.iter().enumerate() {
            let (pose, phase, speed) = on_foot(&guard.walker, id as f32);
            let look = if battle && guard.alert { guard.bow } else { guard.look };
            let at = guard.walker.at.extend(guard.height).xzy();
            push(at, guard.walker.yaw, look, pose, phase, speed, None);
        }
        if battle {
            return;
        }
        for (k, guard) in self.guards.iter().enumerate() {
            let (pose, phase, speed) = on_foot(&guard.walker, k as f32);
            let at = guard.walker.at;
            let at = at.extend(crate::scene::drawn_walk_ground(drawn, world, &self.bridges, at)).xzy();
            push(at, guard.walker.yaw, guard.look, pose, phase, speed, None);
        }
        for soldier in &mut self.soldiers {
            let idle = t + soldier.at.x;
            match &mut soldier.duty {
                Duty::Watch => push(soldier.at, soldier.yaw, soldier.look, Pose::Idle, idle, 0.0, None),
                Duty::Drill(row) => {
                    // now and then a whole row strikes together
                    let drilling = (t * 0.35 + *row as f32 * 0.9).sin() > 0.88;
                    let pose = if drilling { Pose::Fight } else { Pose::Idle };
                    let blow = drilling && (t * 5.0 + soldier.at.x).sin() > 0.0;
                    let swing = blow.then_some(0.6);
                    push(soldier.at, soldier.yaw, soldier.look, pose, idle, 0.0, swing);
                }
                Duty::Stroll(stroll) => {
                    let (angle, yaw, pace) = stroll.step(t);
                    let at = stroll.middle + Vec2::from_angle(angle) * stroll.ring;
                    let at = Vec3::new(at.x, soldier.at.y, at.y);
                    let (pose, phase) = if pace > 0.0 {
                        (Pose::Walk, stroll.walked * 4.5)
                    } else {
                        (Pose::Idle, idle)
                    };
                    push(at, yaw, soldier.look, pose, phase, pace, None);
                }
            }
        }
    }
}

impl Garrison {
    /// Puts the engines away: nobody looks at this village now.
    pub(crate) fn stand_down(&mut self, stage: &mut Stage) {
        self.shown = false;
        for &engine in &self.engines {
            stage.show(engine, false);
        }
    }

    /// One frame of the garrison's day. `t` and `dt` are the village's clock, `real` the wall's.
    pub(crate) fn live(
        &mut self,
        post: &Post,
        (t, dt, real): (f32, f32, f32),
        village: Option<&mut Village>,
        stage: &mut Stage,
        volley: &mut Volley,
        out: &mut Vec<Draw>,
    ) {
        let &Post { world, ground, .. } = post;
        let origin = ground.origin();
        let battle = world.battle_active();
        self.checked -= real;
        if self.checked <= 0.0 {
            self.checked = LOOK_AGAIN;
            self.sync(post, stage);
        }
        if self.shown == battle {
            self.shown = !battle;
            for &engine in &self.engines {
                stage.show(engine, !battle);
            }
        }
        if dt > 0.0 && battle {
            let foes: Vec<Vec2> = world
                .battle_units_flat()
                .chunks_exact(14)
                .filter(|unit| unit[0] == 1.0 && unit[6] != 0.0 && !matches!(unit[1] as u8, 4 | 5))
                .map(|unit| Vec2::new(unit[2], unit[3]))
                .collect();
            let mut arrows = Vec::new();
            self.defend(&foes, &mut arrows, t, dt);
            for (from, to) in arrows {
                let to = to - origin;
                if let Some(y) = ground.height_afar(to) {
                    volley.0.push((
                        Vec3::new(from.x - origin.x, from.y, from.z - origin.y),
                        Vec3::new(to.x, y + 1.0, to.y),
                    ));
                }
            }
        } else if dt > 0.0 {
            if let Some(village) = village {
                self.patrol(village, dt);
            }
            self.walk_walls(dt);
        }
        self.draw(world, ground, t, battle, out);
    }
}

impl WallGuard {
    /// A step towards the point it is going to, up or down with it; whether it is there.
    fn climb(&mut self, pace: f32, dt: f32) -> bool {
        self.i = self.i.min(self.points.len() - 1);
        let to = self.points[self.i];
        let far = self.walker.at.distance(to.xz());
        self.height += (to.y - self.height) * (pace * dt / far.max(0.001)).min(1.0);
        self.walker.step(to.xz(), pace, 0.12, dt)
    }
}

impl Stroll {
    /// Where on the ring the archer is at `t`, which way they look and how fast they walk: they
    /// walk while the swing is fast and look out over the wall near the ends of it. On a walkway
    /// too cramped for a stroll they only turn slowly on the spot.
    fn step(&mut self, t: f32) -> (f32, f32, f32) {
        let phase = t * self.rate + self.phase;
        if self.swing * self.ring < 0.7 {
            return (self.from, PI * 0.5 - self.from + (phase * 0.6).sin() * 0.8, 0.0);
        }
        let angle = self.from + phase.sin() * self.swing;
        let pace = phase.cos();
        let walking = pace.abs() > 0.3;
        if walking {
            self.walked += (angle - self.last).abs() * self.ring;
        }
        self.last = angle;
        if walking {
            let way = Vec2::from_angle(angle).perp() * pace.signum();
            let speed = (self.swing * self.rate * pace.abs() * self.ring).min(1.1);
            (angle, way.x.atan2(way.y), speed)
        } else {
            (angle, PI * 0.5 - angle, 0.0)
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stand(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    clock: Res<SimClock>,
    time: Res<Time>,
    library: Option<Res<ModelLibrary>>,
    libraries: Res<Assets<Gltf>>,
    mut garrison: ResMut<Garrison>,
    village: Option<ResMut<Village>>,
    mut stage: Stage,
    mut crowd: ResMut<Crowd>,
    mut volley: ResMut<Volley>,
) {
    let Some(session) = session else { return };
    let post = Post {
        world: session.world(),
        colours: session.colours(),
        models: library.and_then(|library| libraries.get(&library.0)),
        ground: scene.ground(),
    };
    let clock = (clock.elapsed_secs(), clock.delta_secs().min(0.2), time.delta_secs());
    let village = village.map(ResMut::into_inner);
    garrison.live(&post, clock, village, &mut stage, &mut volley, &mut crowd.people);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: u8, tier: u8, x: f32, z: f32) -> [f32; 10] {
        [f32::from(kind), f32::from(tier), x, z, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]
    }

    #[test]
    fn a_squad_stands_for_the_army_and_engines_stand_behind_it() {
        let posts = drill(&[3, 0, 9, 200, 2, 1], Vec2::ZERO, 0.0);
        let count = |kind: u8| posts.iter().filter(|post| post.0 == kind).count();
        assert_eq!([0, 1, 2, 3, 4, 5].map(count), [3, 0, 3, 10, 2, 1]);
        let men = posts.iter().filter(|p| p.0 < 4).map(|p| p.1.y).fold(0.0, f32::max);
        assert!(posts.iter().filter(|p| p.0 >= 4).all(|p| p.1.y > men + 2.0));
        assert!(drill(&[0; 6], Vec2::ZERO, 0.0).is_empty());
    }

    #[test]
    fn the_parade_moves_aside_for_a_rock() {
        let army = [40, 20, 0, 0, 2, 0];
        let rock = Vec2::new(1.0, 1.0);
        let clear = |_: u8, at: Vec2| at.distance(rock) > 2.0;
        let all = drill(&army, Vec2::ZERO, 0.4);
        let moved = parade(&army, Vec2::ZERO, 0.4, clear);
        assert_eq!(moved.len(), all.len());
        assert!(moved.iter().all(|post| clear(0, post.1)));
        assert!(moved[0].1.distance(all[0].1) < 12.0);
        assert_eq!(parade(&army, Vec2::ZERO, 0.4, |_, _| true)[0].1, all[0].1);
        // (in a crowded town those who have no room stay indoors)
        let few = parade(&army, Vec2::ZERO, 0.4, |_, at| at.x > 0.0 && at.x < 3.0);
        assert!(!few.is_empty() && few.len() < all.len());
    }

    #[test]
    fn rounds_stay_inside_the_walls() {
        let all = [
            row(15, 1, 0.0, 0.0),
            row(0, 0, 20.0, 3.0),
            row(0, 0, 60.0, 4.0),
            row(0, 0, -30.0, 2.0),
            row(WALL, 2, 40.0, 3.0),
        ];
        let rows: Vec<&[f32]> = all.iter().map(|row| &row[..]).collect();
        let points = rounds(&rows);
        assert_eq!(points.len(), 2);
        assert!(points.iter().all(|at| at.length() < 40.0));
        assert_eq!(rounds(&rows[..1]).len(), 4, "a lone hall is walked round");
    }

    #[test]
    fn an_archer_strolls_only_where_there_is_room() {
        let mut roomy = Stroll {
            middle: Vec2::ZERO,
            ring: 2.0,
            from: 0.4,
            swing: 0.9,
            rate: 0.22,
            phase: 0.0,
            walked: 0.0,
            last: 0.4,
        };
        let mut cramped = Stroll { ring: 1.0, swing: 0.3, ..roomy };
        let (mut walked, mut looked) = (false, false);
        for frame in 0..2000 {
            let t = frame as f32 / 60.0;
            let (angle, _, pace) = roomy.step(t);
            assert!((angle - 0.4).abs() <= 0.9 + 1e-4);
            walked |= pace > 0.0;
            looked |= pace == 0.0;
            assert_eq!(cramped.step(t).0, 0.4);
        }
        assert!(walked && looked && roomy.walked > 1.0);
    }

    #[test]
    fn a_guard_follows_the_wall_and_shoots_at_raiders_in_range() {
        let points: Vec<Vec3> = (0..12).map(|i| Vec3::new(i as f32 * 4.0, 3.8, 0.0)).collect();
        let mut garrison = Garrison::default();
        garrison.on_walls.push(WallGuard {
            walker: Walker::default(),
            height: 0.0,
            look: Look::default(),
            bow: Look::default(),
            points,
            i: 0,
            back: false,
            alert: false,
            shot: 0.4,
        });
        for _ in 0..600 {
            garrison.walk_walls(1.0 / 30.0);
        }
        let guard = &garrison.on_walls[0];
        assert!(guard.walker.at.x > 20.0 && (guard.height - 3.8).abs() < 0.01);
        let mut arrows = Vec::new();
        for frame in 0..900 {
            let t = frame as f32 / 30.0;
            garrison.defend(&[Vec2::new(8.0, 20.0)], &mut arrows, t, 1.0 / 30.0);
        }
        assert!(garrison.on_walls[0].alert && arrows.len() >= 5);
        assert!((garrison.on_walls[0].walker.at.x - 8.0).abs() < 0.5);
        let before = arrows.len();
        garrison.defend(&[Vec2::new(8.0, 90.0)], &mut arrows, 40.0, 5.0);
        assert!(!garrison.on_walls[0].alert && arrows.len() == before);
    }
}
