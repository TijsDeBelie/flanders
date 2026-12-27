//! Villagers who live in the houses and walk to their workplaces and back, as the browser's
//! `People` (render/people.ts): one walker per villager (up to 260), each with a home and a
//! workplace from the village's residents and staff. They walk the core's routes over the
//! invisible lines and the village paths (`World::walk_route`), faster on better roads. Workers of
//! a producing building pull a hand cart of its goods to the nearest storehouse on the way home.
//! Every staffed workplace always shows a worker or two at work. While something burns and the
//! village has a well, up to eight of them run a bucket brigade. They shelter indoors in a battle.
//! The figures themselves are drawn by figure.rs.

use std::collections::HashMap;

use bevy::{light::NotShadowCaster, prelude::*};
use game_core::{World, doors::door_info, footprint_of};

use crate::{
    figure::{Crowd, Draw, Geo, Look, Pose, hat, mix, tool},
    scene::WorldScene,
    session::{Session, TICKS_PER_SECOND},
};

const STRIDE: usize = 10;
const MAX: usize = 260;
const TOWN_HALL: u8 = 15;
const WELL: u8 = 16;
const HUNTER: u8 = 18;
const BARRACKS: u8 = 19;
const STOREHOUSE: u8 = 25;
const BUILDERS: u8 = 20;
const PASTURE: u8 = 45;
const PIGSTY: u8 = 46;

pub(crate) const SKIN: [u32; 5] = [0xe8c4a0, 0xd9a877, 0xc68e63, 0xf0d2b4, 0xb98055];
pub(crate) const PLAIN: [u32; 9] = [
    0x8c3b2f, 0x3b5f8c, 0x5f7a3b, 0x8c7a3b, 0x6b4a7a, 0x7a5a3b, 0x4a6b6b, 0xb08a4a, 0x7a3b4a,
];
pub(crate) const DRESS: [u32; 6] = [0x9a4a5a, 0x4a6a9a, 0x6a8a4a, 0xa88a4a, 0x7a5a8a, 0xb0706a];
const LEGS: u32 = 0x4a3a2a;

/// The look of the workers of a kind of building: hat, tool and the colours they wear.
fn work_look(kind: u8) -> Option<(Option<u8>, u8, &'static [u32])> {
    Some(match kind {
        1 => (Some(hat::STRAW), tool::HOE, &[0x8a7a4a, 0x6b7a3a, 0x9a8a5a]),
        4 => (Some(hat::CAP), tool::AXE, &[0x5a6b3a, 0x7a4a2a, 0x6a5a3a]),
        5 => (Some(hat::CAP), tool::HAMMER, &[0x8a6b4a, 0x7a5a3a]),
        6 => (Some(hat::KETTLE), tool::PICK, &[0x7a7a7a, 0x8a8070]),
        7 => (Some(hat::STRAW), tool::PICK, &[0x9a6a3a, 0x8a5a2a]),
        8 => (Some(hat::CAP), tool::HAMMER, &[0x9a4a3a, 0x7a3a2a]),
        9 => (Some(hat::HELM), tool::PICK, &[0x5a5a60, 0x4a4a52]),
        10 => (Some(hat::HELM), tool::PICK, &[0x8a7a4a, 0x6a6030]),
        11 => (Some(hat::BANDIT), tool::FORK, &[0x3a3a3a, 0x2f2a26]),
        12 | 13 => (Some(hat::CAP), tool::HAMMER, &[0x4a3a30, 0x3a2a22]),
        14 => (Some(hat::CAP), tool::STAFF, &[0x7a6a2a, 0x6a5a20]),
        18 => (Some(hat::HOOD), tool::BOW, &[0x3f5a30, 0x4a6a38]),
        20 => (
            Some(hat::CAP),
            tool::HAMMER,
            &[0x8a6b4a, 0x7a5a3a, 0x6a5a40],
        ),
        28 => (Some(hat::CAP), 0, &[0x756084, 0x6e553a, 0x643a3b]),
        PASTURE => (
            Some(hat::HOOD),
            tool::STAFF,
            &[0x747447, 0x806241, 0x845b49],
        ),
        PIGSTY => (
            Some(hat::CAP),
            tool::BUCKET,
            &[0x795844, 0x86654a, 0x686044],
        ),
        _ => return None,
    })
}

/// One of each look a villager can wear, for the `figures` and `showcase` lineups: the
/// townsfolk (men with and without a hat, women in a dress, a child), then every trade's
/// worker at work, then a fire-fighter with a bucket.
pub(crate) fn variants() -> Vec<(Look, crate::figure::Pose, f32)> {
    use crate::figure::Pose;
    let man = Look {
        body: PLAIN[1],
        legs: LEGS,
        skin: SKIN[0],
        ..Default::default()
    };
    let woman = |body: u32, skin: u32, hat: Option<u8>| Look {
        body,
        legs: body,
        skin,
        hat,
        dress: true,
        ..Default::default()
    };
    let mut out = vec![
        (
            Look {
                hat: Some(hat::CAP),
                ..man
            },
            Pose::Idle,
            1.0,
        ),
        (
            Look {
                body: PLAIN[0],
                skin: SKIN[2],
                hat: Some(hat::STRAW),
                ..man
            },
            Pose::Walk,
            1.0,
        ),
        (
            Look {
                body: PLAIN[6],
                skin: SKIN[4],
                ..man
            },
            Pose::Idle,
            1.0,
        ),
        (woman(DRESS[0], SKIN[1], Some(hat::COIF)), Pose::Idle, 1.0),
        (woman(DRESS[1], SKIN[3], None), Pose::Walk, 1.0),
        (
            Look {
                body: PLAIN[2],
                skin: SKIN[3],
                ..man
            },
            Pose::Walk,
            0.68,
        ),
    ];
    for kind in 0..52u8 {
        if let Some((hat, tool, colours)) = work_look(kind) {
            let pose = if tool == 0 { Pose::Idle } else { Pose::Work };
            out.push((
                Look {
                    body: colours[0],
                    legs: LEGS,
                    skin: SKIN[kind as usize % SKIN.len()],
                    hat,
                    tool,
                    ..Default::default()
                },
                pose,
                1.0,
            ));
        }
    }
    out.push((
        Look {
            body: PLAIN[7],
            skin: SKIN[1],
            tool: tool::BUCKET,
            ..man
        },
        Pose::Walk,
        1.0,
    ));
    out
}

/// The colour of the goods a workplace's workers haul to the storehouse, if they haul.
fn load(kind: u8) -> Option<u32> {
    Some(match kind {
        1 => 0xd9b95a,
        4 => 0x7a5230,
        5 | 29 => 0xc9a56a,
        6 => 0x9a9a9a,
        7 => 0xb5693a,
        8 => 0xa4553b,
        9 => 0x6a5a50,
        10 => 0xb0902a,
        11 => 0x2a2a2a,
        12 => 0x8a8a90,
        13 => 0x777777,
        14 => 0xe0b030,
        30 => 0x6a9a3a,
        41 => 0xaab8be,
        42 => 0x9a6a2e,
        43 => 0xd9a860,
        PASTURE => 0xa16457,
        PIGSTY => 0xb37362,
        _ => return None,
    })
}

fn hand_load(kind: u8) -> Option<u8> {
    match kind {
        1 | 29 | 43 => Some(tool::SACK),
        4 => Some(tool::LOG),
        30 | 41 | 42 => Some(tool::BASKET),
        _ => None,
    }
}

/// How much faster than open ground one walks a road of this surface (none: no road).
fn road_speed(level: Option<u8>) -> f32 {
    level.map_or(1.0, |l| 1.25 * (1.0 + 0.08 * f32::from(l.min(3))))
}

fn hash(seed: f32, k: f32) -> f32 {
    let x = ((seed * 12.9898 + k * 78.233).sin() * 43758.547) as f64;
    (x - x.floor()) as f32
}

pub(crate) struct VillagersPlugin;

impl Plugin for VillagersPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Roster>()
            .add_systems(Startup, cart_parts)
            .add_systems(
                Update,
                (walk.in_set(crate::figure::FillCrowd), draw_carts, follow, overhear, tell_of_homes).chain(),
            );
    }
}

#[derive(Clone, Copy)]
struct Place {
    kind: u8,
    at: Vec2,
    radius: f32,
    door: Option<f32>,
}

#[derive(Clone, Copy, PartialEq)]
enum Duty {
    None,
    /// Bucket brigade: 0 to the well, 1 filling, 2 to the fire, 3 throwing, 4 thrown.
    Fire(u8),
    /// Builders' crew: 0 choosing a job, 1 walking there, 2 hammering.
    Crew(u8),
    /// A hunter's shift (the browser's `hunt`): 0 looking for game, 1 stalking it, 2 aiming,
    /// 3 walking to the kill, 4 carrying it back to the lodge.
    Hunt(u8),
}

struct Agent {
    /// Who this is (villager_names): the named specialists first, then new ids as people come.
    id: u32,
    name: String,
    at: Vec2,
    yaw: f32,
    home: usize,
    work: usize,
    route: Vec<Vec2>,
    next: usize,
    dwell: f32,
    going_to_work: bool,
    seed: f32,
    look: Look,
    scale: f32,
    base: f32,
    gait: f32,
    pace: f32,
    /// Pulling a cart of goods to this storehouse.
    haul: Option<usize>,
    /// The goods are in the storehouse: home from there.
    homeward: bool,
    cart_yaw: f32,
    duty: Duty,
    timer: f32,
    fire: Option<(Vec2, f32)>,
    /// What is left of a hunter's shift, and the animal stalked.
    shift: f32,
    prey: Option<usize>,
    /// The village (`Routes::layout`) in which there is no dry way to where they want to go.
    stuck: Option<u64>,
}

impl Agent {
    fn rand(&self, k: f32) -> f32 {
        hash(self.seed, k)
    }
    fn walking(&self) -> bool {
        self.next < self.route.len()
    }
}

#[derive(Default)]
struct People {
    agents: Vec<Agent>,
    places: Vec<Place>,
    layout: Vec<f32>,
    /// Who lives here (`Register`), their home and their work, for each of the agents.
    roster: Vec<(u32, usize, usize)>,
    terrain: u32,
    staff: Vec<(usize, usize)>,
    stores: Vec<usize>,
    wells: Vec<Vec2>,
    fires: Vec<(Vec2, f32)>,
    /// Buckets thrown this frame, from where to where (world coordinates), for the effects.
    throws: Vec<(Vec2, Vec2)>,
    /// Arrows a hunter shot this frame, from where to where (world coordinates).
    arrows: Vec<(Vec2, Vec2)>,
    /// Damaged buildings, ruins and roads being paved, for the builders: where and how far out.
    jobs: Vec<(Vec2, f32)>,
    routes: crate::villager_routes::Routes,
    /// Those who look ill, and whether with sores (only in the blood and gore mode).
    ill: (std::collections::HashSet<u32>, bool),
    /// The homes from which no dry way leads to the hall, in the village as it was then.
    cut_off: (Option<u64>, std::collections::HashSet<usize>),
    roads: HashMap<(i32, i32), Vec<[f32; 5]>>,
    bridges: Vec<f32>,
    clock: f32,
    synced: f32,
}

impl People {
    /// Takes the village's buildings, residents and workers; rebuilds the walkers when they change.
    fn sync(&mut self, world: &World, living: &[u32]) {
        let buildings = world.buildings_flat();
        let terrain = world.terrain_version();
        let layout_changed = terrain != self.terrain
            || buildings.len() != self.layout.len()
            || buildings
                .chunks_exact(STRIDE)
                .zip(self.layout.chunks_exact(STRIDE))
                .any(|(a, b)| a[..5] != b[..5]);
        if layout_changed {
            // (a building has another number when one before it is gone)
            let old: Vec<Vec2> = self.places.iter().map(|place| place.at).collect();
            let new: HashMap<[u32; 2], usize> =
                buildings.chunks_exact(STRIDE).enumerate().map(|(i, b)| ([b[2].to_bits(), b[3].to_bits()], i)).collect();
            let moved = |i: usize| {
                let at = old.get(i)?;
                new.get(&[at.x.to_bits(), at.y.to_bits()]).copied()
            };
            for agent in &mut self.agents {
                agent.home = moved(agent.home).unwrap_or(usize::MAX);
                agent.work = moved(agent.work).unwrap_or(usize::MAX);
            }
            self.terrain = terrain;
            self.bridges = crate::scene::spans(world);
            self.places = buildings
                .chunks_exact(STRIDE)
                .enumerate()
                .map(|(index, b)| {
                    let (kind, tier, rot) = (b[0] as u8, b[1] as u8, b[4] as i32);
                    let planned = world.planned_kind(index as u32).unwrap_or(kind);
                    let walled = matches!(planned, 2 | 21..=24 | 32..=34 | 36..=38 | 44);
                    let door = (!walled).then(|| {
                        let d = door_info(planned, tier);
                        let th = (rot & 7) as f32 * std::f32::consts::FRAC_PI_4;
                        let (s, c) = th.sin_cos();
                        (-d[4] * s + d[5] * c).atan2(d[4] * c + d[5] * s)
                    });
                    Place {
                        kind,
                        at: Vec2::new(b[2], b[3]),
                        radius: footprint_of(planned, tier),
                        door,
                    }
                })
                .collect();
            self.stores = (0..self.places.len())
                .filter(|&i| self.places[i].kind == STOREHOUSE)
                .collect();
            self.wells = self
                .places
                .iter()
                .filter(|p| p.kind == WELL)
                .map(|p| p.at)
                .collect();
            self.roads.clear();
            let tiers = world.road_tiers_flat();
            for (k, s) in world.roads_flat().chunks_exact(6).enumerate() {
                let (lo, hi) = (
                    Vec2::new(s[0], s[1]).min(Vec2::new(s[2], s[3])),
                    Vec2::new(s[0], s[1]).max(Vec2::new(s[2], s[3])),
                );
                for a in ((lo.x - 2.0) / 8.0).floor() as i32..=((hi.x + 2.0) / 8.0).floor() as i32 {
                    for b in
                        ((lo.y - 2.0) / 8.0).floor() as i32..=((hi.y + 2.0) / 8.0).floor() as i32
                    {
                        self.roads.entry((a, b)).or_default().push([
                            s[0],
                            s[1],
                            s[2],
                            s[3],
                            f32::from(tiers.get(k).copied().unwrap_or(0)),
                        ]);
                    }
                }
            }
        }
        self.layout = buildings;

        let mut homes = Vec::new();
        let mut works = Vec::new();
        self.staff.clear();
        for (i, b) in self.layout.chunks_exact(STRIDE).enumerate() {
            let (staff, residents) = (b[8] as usize, b[9] as usize);
            homes.extend(std::iter::repeat_n(i, residents));
            let kind = b[0] as u8;
            if kind != TOWN_HALL && kind != BARRACKS && staff > 0 {
                works.extend(std::iter::repeat_n(i, staff));
                self.staff.push((i, staff));
            }
        }
        let living = &living[..MAX.min(living.len()).min(homes.len())];
        let same = |a: &Agent, id: &u32| a.id == *id;
        if self.agents.len() > living.len() || !self.agents.iter().zip(living).all(|(a, id)| same(a, id)) {
            let still: std::collections::HashSet<u32> = living.iter().copied().collect();
            self.agents.retain(|agent| still.contains(&agent.id));
            // (they come in one order; if not, this is another village)
            if !self.agents.iter().zip(living).all(|(a, id)| same(a, id)) {
                self.agents.clear();
            }
        }
        let agents = &self.agents;
        let of = |place: fn(&Agent) -> usize| -> Vec<Option<usize>> { (0..living.len()).map(|i| agents.get(i).map(place)).collect() };
        let kinds: Vec<u8> = self
            .layout
            .chunks_exact(STRIDE)
            .map(|b| b[0] as u8)
            .collect();
        // (the hall is no work)
        let now = of(|agent| agent.work).into_iter().map(|work| work.filter(|&work| kinds.get(work).is_some_and(|&kind| kind != TOWN_HALL)));
        let works = crate::villager_names::workplaces(&works, &kinds, &now.collect::<Vec<_>>(), |i| young(living[i]));
        let homes = crate::villager_names::homes(&homes, &of(|agent| agent.home));
        let roster: Vec<(u32, usize, usize)> = living.iter().zip(homes).zip(works).map(|((&id, home), work)| (id, home, work)).collect();
        if !layout_changed && roster == self.roster {
            return;
        }
        self.roster = roster;
        for (i, &(id, home, work)) in self.roster.iter().enumerate() {
            if i == self.agents.len() {
                let seed = seed_of(id);
                let start = arrival_spot(world, &self.places, home, seed, &self.agents);
                let hall = self.layout.get(2..4).unwrap_or(&[0.0, 0.0]);
                self.agents.push(Agent {
                    id,
                    name: crate::villager_names::name(id, hall[0], hall[1]),
                    at: start,
                    yaw: 0.0,
                    home,
                    work,
                    route: Vec::new(),
                    next: 0,
                    dwell: hash(seed, 1.0) * 12.0,
                    going_to_work: false,
                    seed,
                    look: Look::default(),
                    scale: 1.0,
                    base: 1.4,
                    gait: hash(seed, 11.0) * std::f32::consts::TAU,
                    pace: 0.0,
                    haul: None,
                    homeward: false,
                    cart_yaw: 0.0,
                    duty: Duty::None,
                    timer: 0.0,
                    fire: None,
                    shift: 0.0,
                    prey: None,
                    stuck: None,
                });
            }
            let places = &self.places;
            let a = &mut self.agents[i];
            let changed = a.home != home || a.work != work;
            a.home = home;
            a.work = work;
            if changed || layout_changed {
                a.route.clear();
                a.next = 0;
                a.dwell = a.rand(2.0) * 3.0;
                a.haul = None;
                a.homeward = false;
                a.going_to_work = false;
            }
            let kind = places.get(work).map_or(TOWN_HALL, |p| p.kind);
            dress(
                a,
                if kind == game_core::SITE {
                    BUILDERS
                } else {
                    kind
                },
            );
        }
    }

    /// Where people stand at a building: beside its door, a little apart from each other.
    fn spot(&self, building: usize, salt: f32) -> Vec2 {
        spot_of(&self.places, building, salt)
    }

    fn road_level(&self, at: Vec2) -> Option<u8> {
        let list = self
            .roads
            .get(&((at.x / 8.0).floor() as i32, (at.y / 8.0).floor() as i32))?;
        list.iter()
            .filter(|s| {
                let (a, b) = (Vec2::new(s[0], s[1]), Vec2::new(s[2], s[3]));
                let d = b - a;
                let t = ((at - a).dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0);
                at.distance(a + d * t) <= 1.5
            })
            .map(|s| s[4] as u8)
            .max()
    }

    fn update(
        &mut self,
        world: &World,
        dt: f32,
        speed: f32,
        mut wild: Option<(&mut crate::wildlife::Wildlife, Vec2)>,
    ) {
        self.clock += dt;
        self.routes.update(world, dt);
        // who is on fire duty? up to eight villagers, but only if there is a well to draw from
        let need = if !self.fires.is_empty() && !self.wells.is_empty() {
            8.min(self.agents.len() / 2)
        } else {
            0
        };
        // builders from a Builders' Yard go to work on damaged buildings and ruins while there is
        // something to mend
        for a in &mut self.agents {
            let builder = self
                .places
                .get(a.work)
                .is_some_and(|p| matches!(p.kind, BUILDERS | game_core::SITE))
                && !matches!(a.duty, Duty::Fire(_));
            if builder && !self.jobs.is_empty() && a.duty == Duty::None {
                a.duty = Duty::Crew(0);
                a.route.clear();
                a.next = 0;
                a.haul = None;
            } else if matches!(a.duty, Duty::Crew(_)) && (!builder || self.jobs.is_empty()) {
                a.duty = Duty::None;
                a.route.clear();
                a.next = 0;
                a.dwell = 1.0;
            }
        }
        let mut have = self
            .agents
            .iter()
            .filter(|a| matches!(a.duty, Duty::Fire(_)))
            .count();
        for a in &mut self.agents {
            if have < need && a.duty == Duty::None && a.look.tool != tool::BOW {
                a.duty = Duty::Fire(0);
                a.route.clear();
                a.haul = None;
                have += 1;
            } else if have > need && matches!(a.duty, Duty::Fire(_)) {
                a.duty = Duty::None;
                a.route.clear();
                a.dwell = 1.0 + a.rand(23.0) * 3.0;
                have -= 1;
            }
        }
        let vs = (0.8 + 0.35 * speed.max(0.5)).min(2.5);
        let step = dt.min(0.1);
        for i in 0..self.agents.len() {
            match self.agents[i].duty {
                Duty::Fire(stage) => self.fire_duty(i, stage, step),
                Duty::Crew(stage) => self.crew_duty(i, stage, step),
                Duty::Hunt(stage) => self.hunt_duty(
                    i,
                    stage,
                    step * speed.max(1.0),
                    wild.as_mut().map(|(w, o)| (&mut **w, *o)),
                ),
                Duty::None => {}
            }
            let level = self.road_level(self.agents[i].at);
            let hunter = self
                .places
                .get(self.agents[i].work)
                .is_some_and(|p| p.kind == HUNTER);
            let a = &mut self.agents[i];
            let busy = a.duty != Duty::None;
            let fighting = matches!(a.duty, Duty::Fire(_));
            let carrying = a.haul.is_some() || matches!(a.duty, Duty::Fire(2 | 3) | Duty::Hunt(4));
            let pace = a.base
                * vs
                * road_speed(level)
                * if carrying { 0.85 } else { 1.0 }
                * if fighting { 1.7 } else { 1.0 }
                * if matches!(a.duty, Duty::Hunt(1..)) {
                    1.35
                } else {
                    1.0
                };
            a.pace = 0.0;
            if a.walking() {
                let w = a.route[a.next];
                let to = w - a.at;
                let d = to.length();
                let mv = pace * step;
                let stride = 0.55 + 0.13 * pace;
                if d <= mv {
                    a.at = w;
                    a.next += 1;
                    a.gait += std::f32::consts::PI * d / stride;
                } else {
                    a.at += to / d * mv;
                    a.gait += std::f32::consts::PI * mv / stride;
                    let want = to.x.atan2(to.y);
                    let turn = (want - a.yaw + std::f32::consts::PI)
                        .rem_euclid(std::f32::consts::TAU)
                        - std::f32::consts::PI;
                    a.yaw += turn * (step * 9.0).min(1.0);
                }
                a.pace = pace;
                if !a.walking() {
                    a.route.clear();
                    a.next = 0;
                    if a.haul.take().is_some() {
                        a.homeward = true;
                    } else if !busy && a.going_to_work && hunter {
                        // a hunter's shift at the lodge: out after game
                        a.duty = Duty::Hunt(0);
                        a.shift = 40.0 + a.rand(8.0) * 30.0;
                        a.dwell = 0.5;
                    } else if !busy {
                        a.dwell = if a.going_to_work { 18.0 } else { 8.0 } * (0.6 + a.rand(4.0))
                            / speed.max(1.0);
                    }
                }
            } else if a.homeward && !busy {
                let (start, home) = (a.at, a.home);
                let goal = self.spot(home, 1.0);
                let Some(route) = self.routes.get(start, goal) else {
                    continue; // still being planned
                };
                let a = &mut self.agents[i];
                a.homeward = false;
                match route {
                    Some(route) => {
                        a.route = route;
                        a.next = 1;
                    }
                    None => a.dwell = 1.0,
                }
            } else if !busy {
                a.dwell -= step * speed.max(1.0);
                if a.dwell > 0.0 || self.places.is_empty() {
                    continue;
                }
                if a.stuck.is_some() && a.stuck == self.routes.layout() {
                    self.stay_near(i, world);
                    continue;
                }
                let going = !a.going_to_work;
                let from = if going { a.home } else { a.work };
                let mut to = if going { a.work } else { a.home };
                let mut haul = None;
                let work = self.places[a.work.min(self.places.len() - 1)];
                if !going && a.look.tool != tool::BOW && load(work.kind).is_some() {
                    let nearest = std::iter::once(0)
                        .chain(self.stores.iter().copied())
                        .min_by(|&p, &q| {
                            self.places[p]
                                .at
                                .distance_squared(work.at)
                                .total_cmp(&self.places[q].at.distance_squared(work.at))
                        })
                        .unwrap_or(0);
                    if nearest != a.work && self.places[nearest].at.distance_squared(work.at) > 49.0
                    {
                        to = nearest;
                        haul = Some(nearest);
                    }
                }
                if from == to {
                    self.agents[i].dwell = 4.0 + self.agents[i].rand(41.0) * 7.0;
                    continue;
                }
                let at = a.at;
                let (spot, goal) = (self.spot(from, 1.0), self.spot(to, 1.0));
                // Those who set out from the same door share a way.
                let start = if at.distance(spot) < 0.5 { spot } else { at };
                let Some(route) = self.routes.get(start, goal) else {
                    continue; // still being planned
                };
                let stand =
                    arrival_spot(world, &self.places, to, self.agents[i].seed, &self.agents);
                let a = &mut self.agents[i];
                match route {
                    Some(mut route) => {
                        if haul.is_none()
                            && route.last().is_some_and(|last| last.distance(stand) < 3.2)
                        {
                            route.push(stand);
                        }
                        a.going_to_work = going;
                        a.route = route;
                        a.next = 1;
                        a.haul = haul;
                    }
                    // no dry way there: they stay near by until something is built
                    None => {
                        a.stuck = self.routes.layout();
                        a.dwell = 1.0 + a.rand(41.0) * 3.0;
                    }
                }
            }
        }
    }

    /// Somebody who cannot get to work walks a little round their home, and is counted if the hall is out of reach too.
    fn stay_near(&mut self, i: usize, world: &World) {
        let (at, home) = (self.agents[i].at, self.agents[i].home);
        let (door, hall) = (self.spot(home, 1.0), self.spot(0, 1.0));
        if home != 0
            && let Some(way) = self.routes.get(door, hall)
        {
            let layout = self.routes.layout();
            if self.cut_off.0 != layout {
                self.cut_off = (layout, Default::default());
            }
            if way.is_none() {
                self.cut_off.1.insert(home);
            }
        }
        let a = &mut self.agents[i];
        let round = if at.distance(door) < 14.0 { door } else { at };
        let turn = self.clock.floor();
        if let Some(to) = stroll(world, at, round, |k| hash(a.seed, turn + k)) {
            a.route = vec![at, to];
            a.next = 1;
        }
        a.dwell = 3.0 + hash(a.seed, turn) * 6.0;
    }

    /// A hunter's shift: find the nearest game within reach of the lodge, stalk to within
    /// bowshot, aim, shoot, walk to the kill and carry it back; home when the shift is over.
    fn hunt_duty(
        &mut self,
        i: usize,
        stage: u8,
        step: f32,
        wild: Option<(&mut crate::wildlife::Wildlife, Vec2)>,
    ) {
        let lodge = self.places.get(self.agents[i].work).map(|p| p.at);
        let spot = self.spot(self.agents[i].work, 3.0);
        let a = &mut self.agents[i];
        let (Some((wild, origin)), Some(lodge)) = (wild, lodge) else {
            a.duty = Duty::None;
            a.dwell = 5.0;
            return;
        };
        a.shift -= step;
        if a.walking() {
            return;
        }
        a.dwell -= step;
        if a.dwell > 0.0 {
            return;
        }
        match stage {
            0 => {
                if a.shift <= 0.0 {
                    // the shift is over: home (the walk home starts from the lodge)
                    a.duty = Duty::None;
                    a.dwell = 0.0;
                    return;
                }
                let Some(prey) = wild.nearest_game(lodge - origin, 55.0) else {
                    a.dwell = 4.0;
                    return;
                };
                let target = wild.position(prey).unwrap_or(lodge - origin) + origin;
                let to = target - a.at;
                let d = to.length().max(1e-3);
                a.prey = Some(prey);
                a.route = vec![a.at, a.at + to / d * (d - 13.0).max(0.0)];
                a.next = 1;
                a.duty = Duty::Hunt(1);
            }
            1 => {
                a.duty = Duty::Hunt(2);
                a.dwell = 1.0;
                if let Some(at) = a.prey.and_then(|p| wild.position(p)) {
                    let to = at + origin - a.at;
                    a.yaw = to.x.atan2(to.y);
                }
            }
            2 => match a.prey.filter(|&p| wild.alive(p)) {
                Some(prey) => {
                    let target = wild.position(prey).unwrap_or_default() + origin;
                    self.arrows.push((a.at, target));
                    wild.kill(prey);
                    a.route = vec![a.at, target];
                    a.next = 1;
                    a.duty = Duty::Hunt(3);
                }
                None => a.duty = Duty::Hunt(0),
            },
            3 => {
                if let Some(prey) = a.prey.take() {
                    wild.remove(prey);
                }
                a.route = vec![a.at, spot];
                a.next = 1;
                a.duty = Duty::Hunt(4);
            }
            _ => {
                a.duty = Duty::Hunt(0);
                a.dwell = 1.5;
            }
        }
    }

    /// Builders walk to the nearest job (with a little chance in the choice), hammer away for a
    /// few seconds, then move on to the next.
    fn crew_duty(&mut self, i: usize, stage: u8, step: f32) {
        if self.agents[i].walking() {
            return;
        }
        let Some(place) = self.places.get(self.agents[i].work).copied() else {
            return;
        };
        let clock = self.clock;
        let a = &mut self.agents[i];
        match stage {
            0 => {
                let chance = a.rand(30.0) * 6.0;
                let job = if place.kind == game_core::SITE {
                    Some((place.at, place.radius))
                } else {
                    self.jobs
                        .iter()
                        .copied()
                        .filter(|(at, _)| at.distance(place.at) + chance < 70.0)
                        .min_by(|p, q| p.0.distance(place.at).total_cmp(&q.0.distance(place.at)))
                };
                let Some((at, r)) = job else {
                    a.duty = Duty::None;
                    a.dwell = 1.0;
                    return;
                };
                let angle = a.rand(31.0 + clock.floor()) * std::f32::consts::TAU;
                a.fire = Some((at, r));
                a.route = vec![a.at, at + Vec2::from_angle(angle) * (r + 1.3)];
                a.next = 1;
                a.duty = Duty::Crew(1);
            }
            1 => {
                a.duty = Duty::Crew(2);
                a.timer = 3.5 + a.rand(33.0) * 3.0;
                if let Some((at, _)) = a.fire {
                    let to = at - a.at;
                    a.yaw = to.x.atan2(to.y);
                }
            }
            _ => {
                a.timer -= step;
                if a.timer <= 0.0 {
                    a.duty = Duty::Crew(0);
                }
            }
        }
    }

    /// The bucket brigade: fetch water from the well nearest the fire, throw it on, again.
    fn fire_duty(&mut self, i: usize, stage: u8, step: f32) {
        if self.agents[i].walking() || self.fires.is_empty() || self.wells.is_empty() {
            return;
        }
        let a = &mut self.agents[i];
        let straight = |from: Vec2, to: Vec2| vec![from, to];
        match stage {
            0 => {
                let fire = self.fires
                    [(a.rand(20.0) * self.fires.len() as f32) as usize % self.fires.len()];
                let well = self
                    .wells
                    .iter()
                    .copied()
                    .min_by(|p, q| {
                        p.distance_squared(fire.0)
                            .total_cmp(&q.distance_squared(fire.0))
                    })
                    .unwrap_or(fire.0);
                let angle = a.rand(21.0) * std::f32::consts::TAU;
                a.fire = Some(fire);
                a.route = straight(a.at, well + Vec2::from_angle(angle) * 1.6);
                a.next = 1;
                a.duty = Duty::Fire(1);
            }
            1 => {
                a.duty = Duty::Fire(2);
                a.timer = 0.9;
            }
            2 => {
                a.timer -= step;
                if a.timer > 0.0 {
                    return;
                }
                let (centre, r) = a.fire.unwrap_or(self.fires[0]);
                let angle =
                    (a.at.y - centre.y).atan2(a.at.x - centre.x) + (a.rand(22.0) - 0.5) * 1.4;
                a.route = straight(a.at, centre + Vec2::from_angle(angle) * (r + 2.4));
                a.next = 1;
                a.duty = Duty::Fire(3);
            }
            3 => {
                let (centre, _) = a.fire.unwrap_or(self.fires[0]);
                let to = centre - a.at;
                a.yaw = to.x.atan2(to.y);
                a.duty = Duty::Fire(4);
                a.timer = 0.7;
                self.throws.push((a.at, centre));
            }
            _ => {
                a.timer -= step;
                if a.timer <= 0.0 {
                    a.duty = Duty::Fire(0);
                }
            }
        }
    }

    /// Everyone to draw (walkers and the workers shown at their workplaces), in scene
    /// coordinates.
    fn draws(&self, world: &World, origin: Vec2, out: &mut Vec<Draw>) {
        let ground = |at: Vec2| crate::scene::walk_ground(world, &self.bridges, at);
        let t = self.clock;
        let mut present: HashMap<usize, usize> = HashMap::new();
        for a in &self.agents {
            let walking = a.walking();
            if !walking
                && let Some(p) = self.places.get(a.work)
                && a.at.distance(p.at) <= p.radius + 4.5
            {
                *present.entry(a.work).or_default() += 1;
            }
            let pose = if walking {
                Pose::Walk
            } else if matches!(a.duty, Duty::Fire(4) | Duty::Hunt(2)) {
                Pose::Fight
            } else if a.duty == Duty::Crew(2) {
                Pose::Work
            } else if a.duty == Duty::None
                && a.work > 0
                && a.going_to_work
                && a.look.tool != 0
                && a.look.tool != tool::BOW
            {
                Pose::Work
            } else {
                Pose::Idle
            };
            let mut look = a.look;
            // (never the children)
            let ill = a.scale > 0.85 && self.ill.0.contains(&a.id);
            let mut pose = pose;
            let mut yaw = a.yaw + if walking { 0.0 } else { (t * 0.9 + a.seed).sin() * 0.35 };
            if ill {
                look.skin = mix(look.skin, 0xa9ad7c, 0.55);
                (look.ill, look.sores) = (true, self.ill.1);
                let at_rest = !walking && a.duty == Duty::None && !a.going_to_work;
                if at_rest && hash(a.id as f32 * 0.37, 8.1) < 0.4 {
                    // too weak to stand: on the ground, away from the house
                    pose = Pose::Lie;
                    look.tool = 0;
                    if let Some(place) = self.places.get(a.home) {
                        let to = place.at - a.at;
                        yaw = to.x.atan2(to.y);
                    }
                }
            }
            if matches!(a.duty, Duty::Fire(_)) {
                look.tool = tool::BUCKET;
            } else if walking
                && a.haul.is_some()
                && let Some(tool) = self
                    .places
                    .get(a.work)
                    .and_then(|place| hand_load(place.kind))
            {
                look.tool = tool;
            }
            out.push(Draw {
                at: (a.at - origin).extend(ground(a.at)).xzy(),
                yaw,
                pose,
                phase: if walking { a.gait } else { t + a.seed },
                speed: if walking { a.pace } else { 0.0 },
                look,
                scale: a.scale,
                swing: (a.duty == Duty::Fire(4)).then(|| (a.timer / 0.7).max(0.05)),
            });
        }
        // every staffed workplace shows one or two of its workers at work beside it
        for &(b, staff) in &self.staff {
            let Some(place) = self.places.get(b) else {
                continue;
            };
            let need = staff
                .min(2)
                .saturating_sub(present.get(&b).copied().unwrap_or(0));
            for k in 0..need {
                let at = self.spot(b, 7.0 + k as f32 * 5.0);
                let seed = (b * 13 + k * 7) as f32;
                let r = |j: f32| hash(seed, j);
                let look = work_look(place.kind);
                let woman = look.is_none() && r(1.0) < 0.5;
                let body = match look {
                    Some((_, _, colours)) => {
                        colours[(r(2.0) * colours.len() as f32) as usize % colours.len()]
                    }
                    None if woman => DRESS[(r(2.0) * DRESS.len() as f32) as usize % DRESS.len()],
                    None => PLAIN[(r(2.0) * PLAIN.len() as f32) as usize % PLAIN.len()],
                };
                let to = place.at - at;
                out.push(Draw {
                    at: (at - origin).extend(ground(at)).xzy(),
                    yaw: to.x.atan2(to.y) + (t * 0.7 + seed).sin() * 0.25,
                    pose: Pose::Work,
                    phase: t * 1.1 + seed,
                    speed: 0.0,
                    look: Look {
                        body,
                        legs: if woman { DRESS[0] } else { LEGS },
                        skin: SKIN[(r(3.0) * SKIN.len() as f32) as usize % SKIN.len()],
                        hat: look.and_then(|l| l.0),
                        tool: look.map_or(0, |l| l.1),
                        dress: woman,
                        ..Default::default()
                    },
                    scale: 1.0 + (r(4.0) - 0.5) * 0.1,
                    swing: None,
                });
            }
        }
    }
}

/// Work for the builders, as the browser's: damaged buildings that are not burning, ruins, and
/// the front of every road still being paved.
fn jobs(world: &World, places: &[Place]) -> Vec<(Vec2, f32)> {
    let mut jobs = Vec::new();
    for (index, (place, hp)) in places
        .iter()
        .zip(world.building_health().chunks_exact(3))
        .enumerate()
    {
        if (hp[1] > 0.0 && hp[0] / hp[1] < 0.95 && hp[2] <= 0.0)
            || world
                .construction_status(index as u32)
                .get(4)
                .is_some_and(|workers| *workers > 0)
        {
            jobs.push((place.at, place.radius));
        }
    }
    for ruin in world.ruins_flat().chunks_exact(6) {
        jobs.push((Vec2::new(ruin[0], ruin[1]), ruin[2]));
    }
    let born = world.birth_flat();
    let tick = world.tick() as f32;
    for road in world.roads_flat().chunks_exact(6) {
        let birth = |i: f32| {
            (i >= 0.0)
                .then(|| born.get(i as usize).copied())
                .flatten()
                .unwrap_or(0) as f32
        };
        let p = (tick - birth(road[4]).max(birth(road[5])) - 360.0) / 900.0;
        if p > 0.0 && p < 1.0 {
            let (a, b) = (Vec2::new(road[0], road[1]), Vec2::new(road[2], road[3]));
            jobs.push((b + (a - b) * p, 0.6));
        }
    }
    jobs
}

/// A dry spot round here that one can walk to in a straight line.
fn stroll(world: &World, from: Vec2, round: Vec2, chance: impl Fn(f32) -> f32) -> Option<Vec2> {
    let dry = |at: Vec2| world.height_at(at.x, at.y) >= world.walk_water_level(at.x, at.y) + 0.25;
    (0..8).find_map(|k| {
        let k = k as f32 * 7.0;
        let to = round + Vec2::from_angle(chance(k + 1.0) * std::f32::consts::TAU) * (1.0 + 7.0 * chance(k + 2.0));
        let steps = (from.distance(to) / 0.5).ceil().max(1.0);
        // (their own doorstep counts as part of the house)
        let free = |at: Vec2| at.distance(from) < 1.5 || !world.member_blocked(at.x, at.y, 0);
        (1..=steps as usize).map(|step| from.lerp(to, step as f32 / steps)).all(|at| dry(at) && free(at)).then_some(to)
    })
}

fn spot_of(places: &[Place], building: usize, salt: f32) -> Vec2 {
    let Some(p) = places.get(building) else {
        return Vec2::ZERO;
    };
    let b = building as f32;
    let jitter = ((b * 91.7 + salt * 17.3).sin() * 43758.547) % 1.0;
    let angle = match p.door {
        Some(door) => door + jitter * 1.2,
        None => jitter * std::f32::consts::TAU,
    };
    let reach = p.radius + 1.3 + (b * 3.1 + salt).sin().abs() * 0.8;
    p.at + Vec2::from_angle(angle) * reach
}

/// Keep the route network's shared doorway, with individual places to stand outside it.
fn arrival_spot(
    world: &World,
    places: &[Place],
    building: usize,
    seed: f32,
    people: &[Agent],
) -> Vec2 {
    let door = spot_of(places, building, 1.0);
    let Some(place) = places.get(building) else {
        return door;
    };
    let away = (door - place.at).normalize_or(Vec2::Y);
    let side = away.perp();
    let mut best = None;
    for attempt in 0..28 {
        let salt = seed + attempt as f32 * 3.7;
        let width = 2.25 + 0.10 * attempt as f32;
        let stand = door
            + side * ((hash(salt, 66.0) * 2.0 - 1.0) * width)
            + away * (0.25 + hash(salt, 16.0) * (1.4 + 0.07 * attempt as f32));
        if world.height_at(stand.x, stand.y) < 0.55
            || places
                .iter()
                .any(|other| stand.distance_squared(other.at) < (other.radius + 0.15).powi(2))
        {
            continue;
        }
        let clear = people
            .iter()
            .map(|person| person.at.distance_squared(stand))
            .fold(f32::INFINITY, f32::min);
        if clear >= 0.85_f32.powi(2) {
            return stand;
        }
        if best.is_none_or(|(distance, _)| clear > distance) {
            best = Some((clear, stand));
        }
    }
    best.map_or(door, |(_, stand)| stand)
}


/// The look of a villager from where they work (the unemployed are townsfolk: men, women and
/// children going about their day), and their own walking pace.
/// What the looks and the ways of a villager are drawn from.
fn seed_of(id: u32) -> f32 {
    id as f32 * 1.7 + 3.0
}

/// Whether this villager is a child, unless they have work.
pub(crate) fn young(id: u32) -> bool {
    hash(seed_of(id), 8.0) < 0.18
}

fn dress(a: &mut Agent, kind: u8) {
    let seed = a.seed;
    let r = |k: f32| hash(seed, k);
    let pick = |list: &[u32], k: f32| list[(r(k) * list.len() as f32) as usize % list.len()];
    let skin = pick(&SKIN, 6.0);
    let hunter = kind == HUNTER;
    if let Some((hat, tool, colours)) = work_look(kind) {
        a.look = Look {
            body: pick(colours, 5.0),
            legs: LEGS,
            skin,
            hat,
            tool,
            dress: false,
            ..Default::default()
        };
        a.scale = 1.0 + (r(9.0) - 0.5) * 0.1;
    } else {
        let woman = r(7.0) < 0.5;
        let child = young(a.id);
        let hat = if woman {
            (r(4.0) < 0.5).then_some(hat::COIF)
        } else if r(4.0) < 0.4 {
            Some(hat::CAP)
        } else if r(4.0) < 0.6 {
            Some(hat::STRAW)
        } else {
            None
        };
        let body = if woman {
            pick(&DRESS, 5.0)
        } else {
            pick(&PLAIN, 5.0)
        };
        let dress = woman && !child;
        a.look = Look {
            body,
            legs: if dress { body } else { LEGS },
            skin,
            hat,
            tool: 0,
            dress,
            ..Default::default()
        };
        a.scale = if child {
            0.68
        } else {
            1.0 + (r(9.0) - 0.5) * 0.1
        };
    }
    a.base = (1.0 + r(12.0) * 0.7)
        * if a.scale < 0.8 { 1.1 } else { 1.0 }
        * if hunter { 1.12 } else { 1.0 };
}

#[derive(Resource, Default)]
pub(crate) struct Village(People);

impl People {
    /// Twice a second: who lives here, what burns and what there is to mend. Whether it was time.
    fn look_again(&mut self, world: &World, living: &[u32], dt: f32) -> bool {
        self.synced -= dt;
        if self.synced > 0.0 {
            return false;
        }
        self.synced = 0.5;
        self.sync(world, living);
        self.fires = world
            .fires_flat()
            .chunks_exact(4)
            .filter(|f| f[0] == 0.0)
            .map(|f| (Vec2::new(f[1], f[2]), f[3]))
            .collect();
        self.jobs = jobs(world, &self.places);
        true
    }
}

impl Village {
    /// One frame in a village that is not the player's; `speed` is none while the game stands still.
    pub(crate) fn live(
        &mut self,
        world: &World,
        dt: f32,
        speed: Option<f32>,
        origin: Vec2,
        out: &mut Vec<Draw>,
    ) {
        let people = &mut self.0;
        let living: Vec<u32> = (0..world.population().min(MAX as u32)).collect();
        people.look_again(world, &living, dt);
        if world.battle_active() {
            return;
        }
        if let Some(speed) = speed {
            people.update(world, dt, speed, None);
        }
        people.arrows.clear();
        people.throws.clear();
        people.draws(world, origin, out);
    }

    /// Everyone: their number, the kind of building they work at and where they are (map coordinates).
    pub(crate) fn everyone(&self) -> impl Iterator<Item = (u32, u8, Vec2)> + '_ {
        let people = &self.0;
        people.agents.iter().map(|a| (a.id, people.places.get(a.work).map_or(TOWN_HALL, |p| p.kind), a.at))
    }

    /// Where everyone who is under way now walks (map coordinates).
    pub(crate) fn walkers(&self) -> impl Iterator<Item = Vec2> + '_ {
        self.0.agents.iter().filter(|a| a.walking() && a.pace > 0.2).map(|a| a.at)
    }

    /// The way from one place to another on foot; nothing while it is still being planned.
    pub(crate) fn way(&mut self, from: Vec2, to: Vec2) -> Option<crate::villager_routes::Way> {
        self.0.routes.get(from, to)
    }
}

/// When to tell of homes without a way to the hall. They are found one after the other, as their people set out, and all
/// over again after everything that is built; the player hears of it once, when their number has settled.
#[derive(Default)]
struct CutOff {
    seen: usize,
    /// How long that number has been the same, in seconds.
    steady: f32,
    told: usize,
    since: f32,
}

impl CutOff {
    fn tell(&mut self, homes: usize, dt: f32) -> bool {
        self.steady = if homes == self.seen { self.steady + dt } else { 0.0 };
        self.seen = homes;
        self.since += dt;
        if homes == 0 && self.steady > 90.0 {
            self.told = 0;
        }
        let tell = homes > self.told && self.steady > 15.0 && (self.told == 0 || self.since > 300.0);
        if tell {
            (self.told, self.since) = (homes, 0.0);
        }
        tell
    }
}

/// Tells the player, behind the bell, when the people of some homes cannot get to the hall.
fn tell_of_homes(session: Option<NonSendMut<Session>>, village: Option<Res<Village>>, time: Res<Time<Real>>, mut cut_off: Local<CutOff>) {
    let (Some(mut session), Some(village)) = (session, village) else { return };
    if !session.is_running() {
        return;
    }
    let homes = village.0.cut_off.1.len();
    if cut_off.tell(homes, time.delta_secs()) {
        session.report(
            format!("No dry way leads from {homes} of your homes to the town hall, so the people there stay near their door. Lay a bridge or a road."),
            crate::news::Tone::Info,
        );
    }
}

/// A villager in the Village pane's list (main.ts `villagers`).
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct RosterRow {
    pub(crate) id: u32,
    pub(crate) name: String,
    /// The workplace's kind (15, the hall, for those without one).
    pub(crate) kind: u8,
    pub(crate) job: Option<&'static str>,
    pub(crate) child: bool,
    pub(crate) ill: bool,
}

/// The villagers by name, and the one the camera follows (main.ts `followVillager`).
#[derive(Resource, Default)]
pub(crate) struct Roster {
    pub(crate) rows: Vec<RosterRow>,
    pub(crate) sheltering: bool,
    pub(crate) follow: Option<u32>,
    /// Follow the first of them as soon as they are known (`--panel follow`).
    pub(crate) follow_first: bool,
    /// Where the followed villager stands now (scene coordinates).
    at: Option<Vec3>,
    yaw: f32,
    /// Where the camera was last sent: when it is moved elsewhere, the following stops.
    sent: Option<Vec3>,
}

impl Roster {
    pub(crate) fn follow_view(&self) -> Option<(Vec3, f32)> {
        self.at.map(|at| (at, self.yaw))
    }

    pub(crate) fn following(&self) -> Option<&str> {
        let id = self.follow?;
        self.rows
            .iter()
            .find(|row| row.id == id)
            .map(|row| row.name.as_str())
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn walk(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    time: Res<crate::simclock::SimClock>,
    clock: Res<Time<Fixed>>,
    mut crowd: ResMut<Crowd>,
    village: Option<ResMut<Village>>,
    mut effects: ResMut<crate::effects::Effects>,
    mut roster: ResMut<Roster>,
    (mut wildlife, mut volley): (
        ResMut<crate::wildlife::Wildlife>,
        ResMut<crate::projectiles::Volley>,
    ),
    (prefs, staged): (Res<crate::settings::Prefs>, Option<Res<crate::gore::Staged>>),
) {
    let Some(session) = session else { return };
    let Some(mut village) = village else {
        commands.insert_resource(Village::default());
        return;
    };
    let world = session.world();
    let people = &mut village.0;
    let dt = time.delta_secs();
    let register = session.register();
    if people.look_again(world, register.living(), dt) {
        let staged = staged.is_some();
        let ill = |id: u32| register.is_ill(id) || staged && hash(id as f32 * 0.73, 3.3) < 0.5;
        let span = world.plague_span();
        let plague = span[0] > 0 && u64::from(span[0]) <= world.tick() && world.plague_active();
        let looks = people.agents.iter().map(|agent| agent.id).filter(|&id| prefs.gore && ill(id)).collect();
        people.ill = (looks, plague || staged);
        let rows: Vec<RosterRow> = people
            .agents
            .iter()
            .map(|a| {
                let kind = people.places.get(a.work).map_or(TOWN_HALL, |p| p.kind);
                RosterRow {
                    id: a.id,
                    name: a.name.clone(),
                    kind,
                    job: crate::villager_names::job(a.id, kind),
                    child: a.scale < 0.8,
                    ill: register.is_ill(a.id),
                }
            })
            .collect();
        if roster.rows != rows {
            roster.rows = rows;
        }
    }
    // villagers shelter indoors during a battle
    let sheltering = world.battle_active();
    if roster.sheltering != sheltering {
        roster.sheltering = sheltering;
    }
    if sheltering {
        roster.at = None;
        return;
    }
    if session.is_running() {
        let speed = (1.0 / clock.timestep().as_secs_f64() / TICKS_PER_SECOND) as f32;
        let origin = scene.ground().origin();
        people.update(world, dt, speed, Some((&mut wildlife, origin)));
    }
    let ground = scene.ground();
    let origin = ground.origin();
    for (from, to) in people.arrows.drain(..) {
        let (from, to) = (from - origin, to - origin);
        if let (Some(y0), Some(y1)) = (ground.height(from), ground.height(to)) {
            volley.0.push((
                Vec3::new(from.x, y0 + 1.4, from.y),
                Vec3::new(to.x, y1 + 0.6, to.y),
            ));
        }
    }
    for (from, to) in people.throws.drain(..) {
        let (from, to) = (from - origin, to - origin);
        if let (Some(y0), Some(y1)) = (ground.height(from), ground.height(to)) {
            effects.water(
                Vec3::new(from.x, y0 + 1.3, from.y),
                Vec3::new(to.x, y1 + 1.5, to.y),
            );
        }
    }
    people.draws(world, scene.ground().origin(), &mut crowd.people);
    let target = roster.follow.and_then(|id| {
        let a = people.agents.iter().find(|a| a.id == id)?;
        let at = a.at - origin;
        Some((Vec3::new(at.x, ground.height(at)?, at.y), a.yaw))
    });
    roster.at = target.map(|(at, _)| at);
    if let Some((_, yaw)) = target {
        roster.yaw = yaw;
    }
}

/// The camera goes along with the followed villager; moving it yourself stops the following.
/// How near the walker must be to hear a villager, in metres.
const HEARING: f32 = 4.5;

#[derive(Component)]
struct Overheard;

/// On foot among the villagers, the nearest one who is close enough says something, shown as a caption above the help bar.
#[allow(clippy::too_many_arguments)]
fn overhear(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    close: Res<crate::close_camera::CloseCamera>,
    village: Option<Res<Village>>,
    camera: Option<Single<&Transform, With<Camera3d>>>,
    time: Res<crate::simclock::SimClock>,
    fonts: Res<crate::ui_fonts::UiFonts>,
    mut caption: Query<(Entity, &mut Text, &mut Visibility), With<Overheard>>,
) {
    let near = (|| {
        let (session, village, camera) = (session?, village?, camera?);
        if !close.active() {
            return None;
        }
        let world = session.world();
        let origin = scene.ground().origin();
        let eye = Vec2::new(camera.translation.x, camera.translation.z) + origin;
        let agent = village
            .0
            .agents
            .iter()
            .filter(|a| a.at.distance(eye) < HEARING)
            .min_by(|a, b| a.at.distance(eye).total_cmp(&b.at.distance(eye)))?;
        let kind = village.0.places.get(agent.work).map_or(TOWN_HALL, |p| p.kind);
        let moment = crate::barks::Moment::of(world);
        let slot = (time.elapsed_secs() / 20.0) as u32;
        let words = crate::barks::line(agent.id, kind, &moment, slot);
        Some(format!("{}: \u{201c}{words}\u{201d}", agent.name))
    })();
    match (near, caption.single_mut()) {
        (Some(text), Ok((_, mut shown, mut visibility))) => {
            if shown.0 != text {
                shown.0 = text;
            }
            *visibility = Visibility::Inherited;
        }
        (Some(text), Err(_)) => {
            commands.spawn((
                Overheard,
                crate::camera::CameraModeUi,
                GlobalZIndex(100),
                Node {
                    position_type: PositionType::Absolute,
                    bottom: px(76),
                    left: percent(50),
                    margin: UiRect::left(px(-330)),
                    width: px(660),
                    padding: UiRect::axes(px(16), px(9)),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                BackgroundColor(Color::srgba_u8(33, 24, 16, 214)),
                Text::new(text),
                TextLayout::justify(Justify::Center),
                TextFont::from_font_size(17.0).with_font(fonts.roman.clone()),
                TextColor(Color::srgb_u8(245, 229, 198)),
            ));
        }
        (None, Ok((_, _, mut visibility))) => *visibility = Visibility::Hidden,
        (None, Err(_)) => {}
    }
}

fn follow(
    mut roster: ResMut<Roster>,
    orbit: Option<Single<&mut crate::camera::Orbit>>,
    close: Res<crate::close_camera::CloseCamera>,
    photo: Res<crate::photo::Photo>,
) {
    if close.active() || photo.on {
        roster.sent = None;
        return;
    }
    let Some(mut orbit) = orbit else { return };
    if roster.follow_first && let Some(first) = roster.rows.first().map(|row| row.id) {
        (roster.follow, roster.follow_first) = (Some(first), false);
    }
    if roster.follow.is_none() {
        roster.sent = None;
        return;
    }
    if let Some(sent) = roster.sent
        && orbit.goal_centre().distance(sent) > 0.5
    {
        roster.follow = None;
        roster.sent = None;
        return;
    }
    match roster.at {
        Some(at) => {
            orbit.recenter(at);
            roster.sent = Some(at);
        }
        // gone (moved away, or indoors in a battle): stop
        None if roster.sent.is_some() => {
            roster.follow = None;
            roster.sent = None;
        }
        None => {}
    }
}

// ---- hand carts -------------------------------------------------------------------------------

#[derive(Resource)]
struct CartParts {
    frame: Handle<Mesh>,
    load: Handle<Mesh>,
    plain: Handle<StandardMaterial>,
    loads: HashMap<u32, Handle<StandardMaterial>>,
}

#[derive(Component)]
struct Cart(Entity);

fn cart_parts(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let wood = 0x7a5a3a;
    let dark = 0x3a2a1c;
    let mut frame = Geo::boxed(Vec3::new(1.1, 0.3, 1.6), wood, Vec3::Y * 0.55).with(Geo::boxed(
        Vec3::new(0.08, 0.08, 1.5),
        dark,
        Vec3::new(0.0, 0.85, 1.1),
    ));
    for side in [-1.0, 1.0] {
        frame = frame.with(
            Geo::cylinder(0.38, 0.38, 0.1, 10, dark)
                .turned(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2))
                .moved(Vec3::new(side * 0.6, 0.38, 0.0)),
        );
    }
    commands.insert_resource(CartParts {
        frame: meshes.add(frame.mesh()),
        load: meshes.add(Geo::boxed(Vec3::new(0.95, 0.5, 1.35), 0xffffff, Vec3::Y * 0.9).mesh()),
        plain: materials.add(StandardMaterial {
            perceptual_roughness: 0.9,
            ..default()
        }),
        loads: HashMap::new(),
    });
}

#[allow(clippy::too_many_arguments)]
fn draw_carts(
    mut commands: Commands,
    time: Res<crate::simclock::SimClock>,
    mut effects: ResMut<crate::effects::Effects>,
    climate: Res<crate::atmosphere::SceneMotion>,
    mut dust_at: Local<f32>,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    (village, folk): (Option<ResMut<Village>>, Option<ResMut<crate::lands_people::Folk>>),
    parts: Option<ResMut<CartParts>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut carts: Query<(&Cart, &mut Transform, &mut Visibility)>,
    mut loads: Query<&mut MeshMaterial3d<StandardMaterial>, Without<Cart>>,
    mut pool: Local<Vec<Entity>>,
) {
    let (Some(session), Some(mut village), Some(mut parts)) = (session, village, parts) else {
        return;
    };
    let origin = scene.ground().origin();
    let mut shown = 0;
    let emit = time.elapsed_secs() >= *dust_at;
    if emit {
        *dust_at = time.elapsed_secs() + 0.14;
    }
    // the player's own, then those of the other places near the view
    let mut villages = vec![(session.world(), &mut village.0)];
    let mut folk = folk;
    if let Some(folk) = &mut folk {
        villages.extend(folk.awake(&session).map(|(world, village)| (world, &mut village.0)));
    }
    let carts_of = villages.into_iter().flat_map(|(world, people)| {
        let People { agents, places, bridges, .. } = people;
        let (places, bridges, hidden) = (&*places, &*bridges, world.battle_active());
        agents.iter_mut().map(move |a| (a, world, places, bridges, hidden))
    });
    for (a, world, places, bridges, hidden) in carts_of {
        if hidden
            || a.haul.is_none()
            || !a.walking()
            || places.get(a.work).and_then(|place| hand_load(place.kind)).is_some()
        {
            continue;
        }
        let turn = (a.yaw - a.cart_yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        a.cart_yaw += turn * 0.12;
        let back = Vec2::new(a.cart_yaw.sin(), a.cart_yaw.cos());
        let at = a.at - back * 2.1;
        let colour = places.get(a.work).and_then(|p| load(p.kind)).unwrap_or(0x9a7a4a);
        if shown == pool.len() {
            let load = commands
                .spawn((
                    Mesh3d(parts.load.clone()),
                    MeshMaterial3d(parts.plain.clone()),
                    NotShadowCaster,
                ))
                .id();
            let cart = commands
                .spawn((
                    Name::new("Hand cart"),
                    Cart(load),
                    Mesh3d(parts.frame.clone()),
                    MeshMaterial3d(parts.plain.clone()),
                    Transform::default(),
                    Visibility::Hidden,
                ))
                .add_child(load)
                .id();
            pool.push(cart);
        }
        let Ok((cart, mut transform, mut visibility)) = carts.get_mut(pool[shown]) else {
            shown += 1;
            continue;
        };
        let ground = |point| crate::scene::walk_ground(world, bridges, point);
        let forward = back * 0.62;
        let sideways = back.perp() * 0.68;
        let pitch = ((ground(at + forward) - ground(at - forward)) / 1.24).atan();
        let roll = ((ground(at + sideways) - ground(at - sideways)) / 1.36).atan();
        let bump = (time.elapsed_secs() * 16.0 + at.dot(Vec2::new(0.9, 0.7))).sin() * 0.015;
        *transform = Transform::from_translation((at - origin).extend(ground(at) + bump).xzy())
            .with_rotation(Quat::from_euler(EulerRot::YXZ, a.cart_yaw, pitch, roll));
        if emit {
            let kick = Vec3::new(back.x * -0.65, 0.22, back.y * -0.65);
            effects.wheel_spray(
                transform.translation + Vec3::Y * 0.10,
                kick,
                climate.wetness(),
            );
        }
        visibility.set_if_neq(Visibility::Inherited);
        let material = parts
            .loads
            .entry(colour)
            .or_insert_with(|| {
                materials.add(StandardMaterial {
                    base_color: Color::srgb_u8(
                        (colour >> 16) as u8,
                        (colour >> 8) as u8,
                        colour as u8,
                    ),
                    perceptual_roughness: 0.95,
                    ..default()
                })
            })
            .clone();
        if let Ok(mut m) = loads.get_mut(cart.0)
            && m.0 != material
        {
            m.0 = material;
        }
        shown += 1;
    }
    for &entity in &pool[shown.min(pool.len())..] {
        if let Ok((_, _, mut visibility)) = carts.get_mut(entity) {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn homes_without_a_way_are_told_of_once() {
        let mut cut_off = CutOff::default();
        let mut told = Vec::new();
        let mut look = |homes: usize, seconds: usize| {
            for _ in 0..seconds {
                if cut_off.tell(homes, 1.0) {
                    told.push(homes);
                }
            }
        };
        // (found one after the other, and again after something was built)
        (1..=14).for_each(|homes| look(homes, 4));
        look(14, 60);
        look(0, 10);
        (1..=14).for_each(|homes| look(homes, 4));
        look(14, 400);
        // (one more home, a bridge, and trouble again much later)
        look(15, 60);
        look(0, 120);
        look(2, 400);
        assert_eq!(told, [14, 15, 2]);
    }

    #[test]
    fn residents_of_the_same_hall_start_apart() {
        let mut world = World::new(1337, 0, 0);
        world.flatten(18, 5.0);
        let mut people = People::default();
        let living: Vec<u32> = (0..world.population()).collect();
        people.sync(&world, &living);

        assert!(people.agents.len() > 1);
        for (index, resident) in people.agents.iter().enumerate() {
            assert_eq!(resident.home, 0);
            for other in &people.agents[index + 1..] {
                assert!(resident.at.distance(other.at) >= 0.8);
            }
        }
        let before: Vec<_> = people.agents.iter().map(|resident| resident.at).collect();
        people.sync(&world, &living);
        assert!(people.agents.iter().map(|resident| resident.at).eq(before.iter().copied()));

        // somebody dies and somebody else comes: the others stay who and where they are
        let mut after = living.clone();
        after.remove(7);
        after.push(40);
        people.sync(&world, &after);
        assert!(people.agents.iter().map(|resident| resident.id).eq(after.iter().copied()));
        assert_eq!(people.agents[7].at, before[8]);
        // another village
        people.sync(&world, &[3, 2, 1]);
        assert!(people.agents.iter().map(|resident| resident.id).eq([3, 2, 1]));
    }

    #[test]
    fn workers_and_townsfolk_dress_as_in_the_browser() {
        let mut a = People::default();
        a.places = vec![Place {
            kind: 4,
            at: Vec2::ZERO,
            radius: 2.0,
            door: None,
        }];
        let mut agent = Agent {
            id: 0,
            name: String::new(),
            at: Vec2::ZERO,
            yaw: 0.0,
            home: 0,
            work: 0,
            route: vec![],
            next: 0,
            dwell: 0.0,
            going_to_work: false,
            seed: 3.0,
            look: Look::default(),
            scale: 1.0,
            base: 1.0,
            gait: 0.0,
            pace: 0.0,
            haul: None,
            homeward: false,
            cart_yaw: 0.0,
            duty: Duty::None,
            timer: 0.0,
            fire: None,
            shift: 0.0,
            prey: None,
            stuck: None,
        };
        dress(&mut agent, 4);
        assert_eq!(agent.look.tool, tool::AXE, "a woodcutter carries an axe");
        assert_eq!(agent.look.hat, Some(hat::CAP));
        for seed in 0..40 {
            agent.seed = seed as f32 * 1.7 + 3.0;
            dress(&mut agent, TOWN_HALL);
            assert_eq!(agent.look.tool, 0, "townsfolk carry nothing");
            assert!(
                (1.0..=1.9).contains(&agent.base),
                "a walking pace: {}",
                agent.base
            );
        }
        assert_eq!(road_speed(None), 1.0);
        assert!(road_speed(Some(3)) > road_speed(Some(0)));
    }

    #[test]
    fn people_stand_outside_the_building_by_its_door() {
        let places = vec![Place {
            kind: 1,
            at: Vec2::new(10.0, 4.0),
            radius: 3.0,
            door: Some(0.0),
        }];
        for salt in [1.0, 3.0, 7.0] {
            let at = spot_of(&places, 0, salt);
            let d = at.distance(places[0].at);
            assert!((4.2..=5.2).contains(&d), "beside the building: {d}");
            assert!(at.x > places[0].at.x, "on the side of its door");
        }
    }
}
