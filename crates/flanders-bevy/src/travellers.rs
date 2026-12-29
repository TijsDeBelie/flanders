//! Journeys between villages (the browser's `journey.ts` and `travellers.ts`): every errand on
//! the road is drawn as the procession that fits it, walking the path chained between the two
//! villages (`World::link_points`): carts and horses for goods, a rider with a scroll for a pact,
//! white flags for peace, two banners and a guard for an alliance, a herald with a laden pack
//! horse for an envoy, a garlanded carriage for a wedding, a lone rider with a red banner for war,
//! soldiers marching to the Crown's campaign and the Crown's army marching on the village. A
//! caravan that vanishes on the road was waylaid: robbers stand round its carts for a while.
//!
//! The people are figures from the crowd (figure.rs); carts, flags and banners are boxes, balls
//! and cones gathered into one mesh rebuilt every frame. A caption floats over each procession.

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages, camera::visibility::NoFrustumCulling, prelude::*,
    render::render_resource::PrimitiveTopology,
};
use game_core::World;

use crate::afloat::Afloat;
use crate::camera::OnScreen as _;
use crate::{
    camera::Orbit,
    figure::{Crowd, Draw, FillCrowd, Geo, Look, Pose, hat, tool},
    scene::WorldScene,
    session::Session,
    wardrobe::Wear,
};

pub(crate) struct TravellersPlugin;

impl Plugin for TravellersPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Travellers>()
            .add_systems(Startup, prepare)
            .add_systems(
                Update,
                ((follow, draw).chain().in_set(FillCrowd), captions).chain(),
            );
    }
}

// ---------- the journeys (journey.ts) ----------

/// The kinds of journey, as the core numbers them (and the page's own: 8 the Crown's summons,
/// 9 the Crown's punitive army).
mod jk {
    pub const TRADE: i32 = 0;
    pub const PEACE: i32 = 1;
    pub const ALLIANCE: i32 = 2;
    pub const ENVOY: i32 = 3;
    pub const MARRIAGE: i32 = 4;
    pub const CARAVAN: i32 = 6;
    pub const DEFY: i32 = 7;
    pub const SUMMONS: i32 = 8;
    pub const PUNITIVE: i32 = 9;
    pub const RECLAIM: i32 = 10;
    /// (not of the core: a mule train from a mine, see `World::mule_trains`)
    pub const MULES: i32 = 90;
}
const STRIDE: usize = 7;
const CROWN_TAG: i32 = -1;
/// The mines have no tag of their own: the first is this, and the others count down from it.
const SHAFT_TAG: i32 = i32::MIN + 1000;
const CROWN_AT: Vec2 = Vec2::new(2300.0, 0.0);
const ROYAL_COLOUR: u32 = 0xd4af37;
/// The colour of each village's people on the road: yours, then the neighbours'.
const MY_COLOUR: u32 = 0x2f5fa8;
const RIVAL_COLOURS: [u32; 3] = [0xb02a2a, 0x3a7a3a, 0x7a3a8a];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Journey {
    kind: i32,
    to: i32,
    a: i32,
    b: i32,
    escort: i32,
    start: i64,
    arrive: i64,
}

fn parse(flat: &[i32]) -> Vec<Journey> {
    flat.chunks_exact(STRIDE)
        .map(|j| Journey {
            kind: j[0],
            to: j[1],
            a: j[2],
            b: j[3],
            escort: j[4],
            start: i64::from(j[5]),
            arrive: i64::from(j[6]),
        })
        .collect()
}

/// How far along the road at tick `t`: 0 when it sets out, 1 when it arrives.
fn progress(j: &Journey, t: f64) -> f32 {
    if j.arrive <= j.start {
        return 1.0;
    }
    ((t - j.start as f64) / (j.arrive - j.start) as f64).clamp(0.0, 1.0) as f32
}

/// The tick a procession is drawn at: it only ever moves forward, smoothly, and never gets
/// ahead of the next tick the core will make.
#[derive(Default)]
struct TickClock {
    shown: f64,
    tick: Option<u64>,
    at: f64,
    rate: f64,
}

impl TickClock {
    fn update(&mut self, tick: u64, now: f64, dt: f64) -> f64 {
        let Some(last) = self.tick else {
            self.tick = Some(tick);
            self.at = now;
            self.shown = tick as f64;
            self.rate = 1.0;
            return self.shown;
        };
        if tick != last {
            let dts = now - self.at;
            if tick > last && dts > 1e-3 {
                let r = ((tick - last) as f64 / dts).min(40.0);
                self.rate = self.rate * 0.7 + r * 0.3;
            }
            if tick < last || tick - last > 50 {
                self.shown = tick as f64;
            }
            self.tick = Some(tick);
            self.at = now;
        }
        let t = tick as f64;
        self.shown += self.rate * dt;
        if self.shown > t + 0.999 {
            self.shown = t + 0.999;
        }
        if self.shown < t {
            self.shown += (t - self.shown) * (dt * 6.0).min(1.0) + 1e-9;
        }
        if self.shown < t - 0.001 && t - self.shown < 0.02 {
            self.shown = t;
        }
        self.shown
    }
}

/// A polyline in world coordinates with its running lengths.
#[derive(Clone, Default)]
struct Road {
    pts: Vec<Vec2>,
    cum: Vec<f32>,
    len: f32,
}

impl Road {
    fn new(pts: Vec<Vec2>) -> Self {
        let mut cum = Vec::with_capacity(pts.len());
        let mut total = 0.0;
        for (k, p) in pts.iter().enumerate() {
            if k > 0 {
                total += p.distance(pts[k - 1]);
            }
            cum.push(total);
        }
        Self {
            pts,
            cum,
            len: total,
        }
    }

    /// The point `s` units along (clamped to the ends) and the way it is heading there.
    fn point(&self, s: f32) -> (Vec2, f32) {
        let n = self.cum.len();
        match n {
            0 => return (Vec2::ZERO, 0.0),
            1 => return (self.pts[0], 0.0),
            _ => {}
        }
        let c = s.clamp(0.0, self.len);
        let mut lo = self
            .cum
            .partition_point(|&v| v <= c)
            .saturating_sub(1)
            .min(n - 2);
        while lo < n - 2 && self.cum[lo + 1] - self.cum[lo] < 1e-9 {
            lo += 1;
        }
        let seg = self.cum[lo + 1] - self.cum[lo];
        let t = if seg > 1e-9 {
            (c - self.cum[lo]) / seg
        } else {
            0.0
        };
        let (a, b) = (self.pts[lo], self.pts[lo + 1]);
        (a.lerp(b, t), (b.x - a.x).atan2(b.y - a.y))
    }

    /// The heading at `s`, averaged a few units either side so a figure turns round a corner.
    fn heading(&self, s: f32) -> f32 {
        let (a, b) = (self.point(s - 3.0).0, self.point(s + 3.0).0);
        if a.distance(b) > 1e-6 {
            (b.x - a.x).atan2(b.y - a.y)
        } else {
            self.point(s).1
        }
    }
}

/// The part of a polyline between `from` units in and `to` units short of its end (a short road
/// is kept whole).
fn trim(pts: &[Vec2], from: f32, to: f32) -> Vec<Vec2> {
    let r = Road::new(pts.to_vec());
    if pts.len() < 2 || r.len < 8.0 || from + to > r.len * 0.6 {
        return pts.to_vec();
    }
    let mut out = vec![r.point(from).0];
    for k in 1..r.cum.len() - 1 {
        if r.cum[k] > from + 1e-6 && r.cum[k] < r.len - to - 1e-6 {
            out.push(r.pts[k]);
        }
    }
    out.push(r.point(r.len - to).0);
    out
}

/// A figure grows out of the ground at the ends of the road over `ramp` units.
fn fade(s: f32, len: f32) -> f32 {
    let e = s.min(len - s);
    if e <= 0.0 {
        0.0
    } else if e >= 3.0 {
        1.0
    } else {
        let u = e / 3.0;
        u * u * (3.0 - 2.0 * u)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    GuardRider,
    Drover,
    WalkerStaff,
    Cart,
    Courier,
    Attendant,
    WhiteFlag,
    Olive,
    White,
    Standard,
    Soldier,
    Guard,
    Herald,
    GiftHorse,
    PackMule,
    Outrider,
    Carriage,
    WarRider,
}

/// One figure or group in the procession: `back` units behind the head, `side` to one side.
#[derive(Clone, Copy, Debug)]
struct Unit {
    role: Role,
    back: f32,
    side: f32,
    n: u32,
    flag: u8,
}

const fn unit(role: Role, back: f32, side: f32) -> Unit {
    Unit {
        role,
        back,
        side,
        n: 0,
        flag: 0,
    }
}

/// Carts in a caravan: one for a small load, more for a bigger one, up to six.
fn carts_for(amount: i32) -> u32 {
    (1 + (amount.max(1) - 1) / 90).clamp(1, 6) as u32
}

/// Who walks in a journey of this kind.
fn party(j: &Journey) -> Vec<Unit> {
    use Role::*;
    match j.kind {
        jk::MULES => {
            let mut u = vec![unit(WalkerStaff, 0.0, 0.9)];
            let mules = (1 + j.b / 5).clamp(1, 4) as u32;
            u.extend((0..mules).map(|n| Unit { n, ..unit(PackMule, 1.5 + n as f32 * 3.6, 0.0) }));
            let tail = 1.5 + mules as f32 * 3.6;
            u.extend((0..j.escort.clamp(0, 6) as u32).map(|n| Unit {
                n,
                ..unit(Soldier, if n < 2 { 2.0 } else { tail + (n / 2) as f32 * 1.6 }, if n % 2 == 0 { -1.6 } else { 1.6 })
            }));
            u
        }
        jk::CARAVAN => {
            let mut u = Vec::new();
            if j.escort > 0 {
                u.push(unit(GuardRider, 0.0, -1.2));
                if j.escort > 2 {
                    u.push(unit(GuardRider, 0.0, 1.2));
                }
            } else {
                u.push(unit(Drover, 0.0, 0.0));
            }
            let at = 4.0;
            let n = carts_for(j.b);
            for k in 0..n {
                u.push(Unit {
                    n: k,
                    ..unit(Cart, at + 4.0 + k as f32 * 8.5, 0.0)
                });
            }
            let tail = at + 4.0 + n as f32 * 8.5 + 1.5;
            u.push(unit(
                if j.escort > 0 {
                    GuardRider
                } else {
                    WalkerStaff
                },
                tail,
                0.0,
            ));
            if j.escort > 5 {
                u.push(unit(GuardRider, tail + 3.0, 1.2));
            }
            u
        }
        jk::TRADE => vec![unit(Courier, 0.0, 0.0), unit(Attendant, 5.5, 0.0)],
        jk::PEACE => vec![
            unit(WhiteFlag, 0.0, 0.0),
            unit(Olive, 3.4, 0.9),
            unit(White, 5.6, -0.9),
        ],
        jk::ALLIANCE => vec![
            unit(Standard, 0.0, -1.7),
            Unit {
                flag: 1,
                ..unit(Standard, 0.0, 1.7)
            },
            unit(Guard, 5.0, -1.2),
            unit(Guard, 5.0, 1.2),
            unit(Guard, 7.6, -1.2),
            unit(Guard, 7.6, 1.2),
        ],
        jk::ENVOY => vec![
            unit(Herald, 0.0, 0.0),
            unit(GiftHorse, 5.0, 0.0),
            unit(WalkerStaff, 9.0, 0.9),
        ],
        jk::SUMMONS => {
            let mut u = vec![Unit {
                flag: if j.to == CROWN_TAG { 0 } else { 1 },
                ..unit(Standard, 0.0, 0.0)
            }];
            let pairs = ((j.a + 4) / 5).clamp(1, 12) as u32;
            for k in 0..pairs {
                for side in [-0.9, 0.9] {
                    u.push(Unit {
                        n: k,
                        ..unit(Soldier, 3.5 + k as f32 * 2.2, side)
                    });
                }
            }
            u
        }
        jk::PUNITIVE => {
            let mut u = vec![
                unit(Standard, 0.0, 0.0),
                unit(GuardRider, 2.0, -1.6),
                unit(GuardRider, 2.0, 1.6),
            ];
            let ranks = ((j.a + 19) / 20).clamp(2, 16) as u32;
            for k in 0..ranks {
                for side in [-1.2, 0.0, 1.2] {
                    u.push(Unit {
                        n: k,
                        ..unit(Soldier, 6.0 + k as f32 * 2.2, side)
                    });
                }
            }
            u
        }
        jk::RECLAIM => vec![
            unit(Herald, 0.0, 0.0),
            unit(WalkerStaff, 4.0, 0.9),
            unit(WalkerStaff, 4.0, -0.9),
        ],
        jk::MARRIAGE => vec![
            unit(Outrider, 0.0, -1.1),
            unit(Outrider, 0.0, 1.1),
            unit(Carriage, 9.0, 0.0),
            unit(Outrider, 19.0, -1.1),
            unit(Outrider, 19.0, 1.1),
        ],
        _ => vec![unit(WarRider, 0.0, 0.0)],
    }
}

/// How long the line is, head to tail.
fn span_of(units: &[Unit]) -> f32 {
    units
        .iter()
        .map(|u| {
            u.back
                + match u.role {
                    Role::Cart => 5.0,
                    Role::Carriage => 7.0,
                    _ => 0.0,
                }
        })
        .fold(0.0, f32::max)
}

/// The caption over a journey. `from` and `to` are the villages' names ("you" for your own).
fn describe(j: &Journey, from: &str, to: &str) -> String {
    match j.kind {
        jk::CARAVAN => {
            let res = crate::campaign::RESOURCE_NAMES
                .get((j.a & 63) as usize)
                .map(|n| n.to_lowercase())
                .unwrap_or_else(|| "goods".into());
            format!("Caravan from {from} to {to}: {} {res}", j.b)
        }
        jk::MULES => {
            let ore = crate::campaign::RESOURCE_NAMES.get(j.a as usize).map_or_else(|| "ore".into(), |n| n.to_lowercase());
            let guards = match j.escort {
                0 => String::new(),
                1 => ", 1 guard".into(),
                n => format!(", {n} guards"),
            };
            format!("Mule train from {from}: {} {ore}{guards}", j.b)
        }
        jk::TRADE => format!("Trade pact offered by {from} to {to}"),
        jk::PEACE => format!("Peace offered by {from} to {to}"),
        jk::ALLIANCE => format!("Alliance offered by {from} to {to}"),
        jk::ENVOY => format!("Envoy with gifts from {from} to {to}"),
        jk::MARRIAGE => format!("Wedding party from {from} to {to}"),
        jk::DEFY => format!("Herald of defiance from {from} to {to}"),
        jk::PUNITIVE => format!("The Crown's punitive army, {} men, marches on {to}", j.a),
        jk::RECLAIM => format!(
            "The bailiff of {from} rides to {to} to demand {} runaway villein{} back",
            j.a,
            if j.a == 1 { "" } else { "s" }
        ),
        jk::SUMMONS if to == "the Crown" => {
            format!("{} soldiers of {from} answer the Crown's summons", j.a)
        }
        jk::SUMMONS => format!(
            "{} soldiers come home to {to} from the Crown's campaign",
            j.a
        ),
        _ => format!("Herald of war from {from} to {to}"),
    }
}

// ---------- keeping track of what is on the road ----------

/// A village as the travellers see it: where it is and what is on its list.
struct Place {
    key: String,
    tag: i32,
    name: String,
    at: Vec2,
    radius: f32,
    colour: u32,
    tick: u64,
    journeys: Vec<i32>,
}

struct Live {
    j: Journey,
    from: String,
    road: Road,
    units: Vec<Unit>,
    span: f32,
    p: f32,
    last_tick: u64,
    colour: u32,
    colour2: u32,
    speed: f32,
    text: String,
}

struct Ghost {
    road: Road,
    units: Vec<Unit>,
    head: f32,
    colour: u32,
    colour2: u32,
    born: f32,
    j: Journey,
    seed: u32,
}

#[derive(Resource, Default)]
pub(crate) struct Travellers {
    lives: HashMap<String, Live>,
    ghosts: Vec<Ghost>,
    clocks: HashMap<String, TickClock>,
    roads: HashMap<String, Road>,
    royal_road: Option<Vec<Vec2>>,
    t: f32,
    /// The captions to show this frame: where (scene) and what.
    captions: Vec<(Vec3, String, bool)>,
    /// The `road` start panel: one procession of every kind walking side by side past this
    /// point (world coordinates), in place of the real journeys.
    pub(crate) preview: Option<Vec2>,
}

impl Travellers {
    /// One procession of every kind on parallel roads past `centre`, walking up and down a
    /// stretch of road in view.
    fn show_all(&mut self, dt: f32, centre: Vec2) {
        self.t += dt;
        self.ghosts.clear();
        let kinds = [
            (jk::CARAVAN, 3),
            (jk::CARAVAN, 0),
            (jk::TRADE, 0),
            (jk::PEACE, 0),
            (jk::ALLIANCE, 0),
            (jk::ENVOY, 0),
            (jk::MARRIAGE, 0),
            (5, 0),
            (jk::DEFY, 0),
            (jk::SUMMONS, 0),
            (jk::PUNITIVE, 0),
            (jk::RECLAIM, 0),
            (jk::MULES, 3),
        ];
        let t = self.t;
        for (row, (kind, escort)) in kinds.into_iter().enumerate() {
            let id = format!("preview{row}");
            let y = centre.y + 26.0 + row as f32 * 6.5;
            let life = self.lives.entry(id).or_insert_with(|| {
                let j = Journey {
                    kind,
                    to: if kind == jk::SUMMONS { CROWN_TAG } else { 1 },
                    a: match kind {
                        jk::CARAVAN => row as i32 * 3,
                        jk::MULES => 5,
                        _ => 60,
                    },
                    b: if kind == jk::MULES { 12 } else { 260 },
                    escort,
                    start: 0,
                    arrive: 1,
                };
                let units = party(&j);
                let (from, to) = if kind == jk::SUMMONS {
                    ("you", "the Crown")
                } else {
                    ("you", "Ghent")
                };
                Live {
                    j,
                    from: "me".into(),
                    road: Road::new(vec![
                        Vec2::new(centre.x - 90.0, y),
                        Vec2::new(centre.x + 90.0, y),
                    ]),
                    span: span_of(&units),
                    units,
                    p: 0.0,
                    last_tick: 0,
                    colour: MY_COLOUR,
                    colour2: RIVAL_COLOURS[0],
                    speed: 1.6,
                    text: describe(&j, from, to),
                }
            });
            // up the road and round again, the head passing the middle every while
            let total = life.road.len + life.span;
            let head = (90.0 + life.span * 0.5 - 12.0) + ((t * 1.6) % 24.0);
            life.p = (head / total).clamp(0.01, 0.99);
        }
    }

    /// Read the villages' lists and move every procession on.
    fn update(
        &mut self,
        dt: f32,
        places: &[Place],
        road_for: &mut dyn FnMut(&Place, &Place) -> Vec<Vec2>,
    ) {
        self.t += dt;
        let now = f64::from(self.t);
        let mut seen = std::collections::HashSet::new();
        let mut ticks: HashMap<&str, u64> = HashMap::new();
        for v in places {
            let clock = self.clocks.entry(v.key.clone()).or_default();
            let td = clock.update(v.tick, now, f64::from(dt));
            let rate = clock.rate as f32;
            ticks.insert(&v.key, v.tick);
            for j in parse(&v.journeys) {
                let Some(to) = places.iter().find(|p| p.tag == j.to && p.key != v.key) else {
                    continue;
                };
                let id = format!(
                    "{}|{}|{}|{}|{}|{}|{}",
                    v.key, j.kind, j.to, j.start, j.arrive, j.a, j.b
                );
                seen.insert(id.clone());
                let key = format!("{}>{}", v.key, to.key);
                if !self.roads.contains_key(&key) {
                    let pts = road_for(v, to);
                    let len = Road::new(pts.clone()).len;
                    let road = Road::new(trim(
                        &pts,
                        v.radius.min(len * 0.3),
                        to.radius.min(len * 0.3),
                    ));
                    if self.roads.len() > 64 {
                        self.roads.clear();
                    }
                    self.roads.insert(key.clone(), road);
                }
                let road = &self.roads[&key];
                let life = self.lives.entry(id).or_insert_with(|| {
                    let units = party(&j);
                    Live {
                        j,
                        from: v.key.clone(),
                        road: road.clone(),
                        span: span_of(&units),
                        units,
                        p: 0.0,
                        last_tick: v.tick,
                        colour: v.colour,
                        colour2: to.colour,
                        speed: 1.0,
                        text: describe(&j, &v.name, &to.name),
                    }
                });
                life.j = j;
                life.last_tick = v.tick;
                life.p = progress(&j, td);
                let dur = (j.arrive - j.start).max(1) as f32;
                life.speed = ((life.road.len + life.span) / dur * rate).clamp(0.8, 6.5);
            }
        }
        let gone: Vec<String> = self
            .lives
            .keys()
            .filter(|id| !seen.contains(*id))
            .cloned()
            .collect();
        for id in gone {
            let Some(life) = self.lives.remove(&id) else {
                continue;
            };
            // A caravan that vanished before it arrived was waylaid (but not when the copy was
            // only rebuilt).
            let stepped = ticks
                .get(life.from.as_str())
                .is_some_and(|&t| t >= life.last_tick && t - life.last_tick <= 5);
            if matches!(life.j.kind, jk::CARAVAN | jk::MULES) && life.p < 0.97 && life.p > 0.02 && stepped {
                let seed = self.ghosts.len() as u32;
                self.ghosts.push(Ghost {
                    head: life.p * (life.road.len + life.span),
                    road: life.road,
                    units: life.units,
                    colour: life.colour,
                    colour2: life.colour2,
                    born: self.t,
                    j: life.j,
                    seed,
                });
            }
        }
        let t = self.t;
        self.ghosts.retain(|g| t - g.born < 14.0);
    }
}

/// The villages in view: yours, the computer's neighbours and the Crown.
fn places(session: &Session) -> Vec<Place> {
    let world = session.world();
    let my_tag = session.my_tag();
    let me_at = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
    let mut mine = world.journeys_flat();
    let (mut crown, service) = (Vec::new(), world.crown_service_flat());
    for s in service.chunks_exact(4) {
        let (set, back, road, n) = (s[0], s[1], s[2].max(1), s[3]);
        mine.extend([jk::SUMMONS, CROWN_TAG, n, 0, 0, set, set + road]);
        crown.extend([jk::SUMMONS, my_tag, n, 0, 0, back - road, back]);
    }
    let war = world.crown_war_flat();
    if war.get(1).copied().unwrap_or(0) != 0 && war.len() > 13 {
        crown.extend([
            jk::PUNITIVE,
            my_tag,
            war[3],
            0,
            0,
            war[12],
            war[12] + war[13],
        ]);
    }
    let mut out = vec![Place {
        key: "me".into(),
        tag: my_tag,
        name: "you".into(),
        at: me_at,
        radius: world.build_radius() as f32,
        // the village's flag colour, as its soldiers wear
        colour: crate::flag::Flag::unpack(world.style()).map_or(MY_COLOUR, |flag| {
            crate::flag::PALETTE[usize::from(flag.c1) % 16]
        }),
        tick: world.tick(),
        journeys: mine,
    }];
    for (k, rival) in session.rivals().iter().enumerate() {
        let (x, z) = rival.origin();
        out.push(Place {
            // (with the tag: another village may take the place of a fallen one)
            key: format!("r{k}:{}", rival.tag),
            tag: rival.tag,
            name: rival.name.into(),
            at: Vec2::new(x, z),
            radius: rival.world.build_radius() as f32,
            colour: RIVAL_COLOURS[k % RIVAL_COLOURS.len()],
            tick: rival.world.tick(),
            journeys: rival.world.journeys_flat(),
        });
    }
    let trains = world.mule_trains();
    for (shaft, x, z) in world.mule_shafts() {
        out.push(Place {
            key: format!("shaft{shaft}"),
            tag: SHAFT_TAG - shaft as i32,
            name: "the mine".into(),
            at: Vec2::new(x, z),
            radius: 6.0,
            colour: MY_COLOUR,
            tick: world.tick(),
            journeys: trains
                .iter()
                .filter(|train| train.shaft == shaft)
                .flat_map(|t| [jk::MULES, my_tag, i32::from(t.good), t.amount, t.guards as i32, t.start as i32, t.due as i32])
                .collect(),
        });
    }
    out.push(Place {
        key: "crown".into(),
        tag: CROWN_TAG,
        name: "the Crown".into(),
        at: CROWN_AT,
        radius: 270.0,
        colour: ROYAL_COLOUR,
        tick: world.tick(),
        journeys: crown,
    });
    out
}

fn flat_points(flat: &[f32]) -> Vec<Vec2> {
    flat.chunks_exact(2)
        .map(|p| Vec2::new(p[0], p[1]))
        .collect()
}

fn follow(time: Res<crate::simclock::SimClock>, session: Option<NonSend<Session>>, mut travellers: ResMut<Travellers>) {
    let Some(session) = session else { return };
    let travellers = &mut *travellers;
    if let Some(centre) = travellers.preview {
        travellers.show_all(time.delta_secs(), centre);
        return;
    }
    let list = places(&session);
    if travellers.royal_road.is_none() {
        let mut road = flat_points(&World::royal_road_flat(session.world().map_seed()));
        road.truncate(road.len().saturating_sub(2)); // the royal bridge's deck
        travellers.royal_road = Some(road);
    }
    let royal = travellers.royal_road.clone().unwrap_or_default();
    let world_of = |p: &Place| -> Option<&World> {
        if p.key == "me" {
            Some(session.world())
        } else {
            p.key
                .strip_prefix('r')
                .and_then(|k| k.split(':').next()?.parse::<usize>().ok())
                .and_then(|k| session.rivals().get(k))
                .map(|r| &*r.world)
        }
    };
    let crown_road = |from: &Place| {
        let mut pts = vec![from.at];
        pts.extend(royal.iter().copied());
        pts.push(CROWN_AT);
        pts
    };
    let mut road_for = |a: &Place, b: &Place| -> Vec<Vec2> {
        if b.tag == CROWN_TAG {
            return crown_road(a);
        }
        if a.tag == CROWN_TAG {
            let mut pts = crown_road(b);
            pts.reverse();
            return pts;
        }
        if let Some(shaft) = a.key.strip_prefix("shaft").and_then(|shaft| shaft.parse().ok()) {
            return flat_points(&session.world().mule_way(shaft));
        }
        let mut pts = world_of(a)
            .map(|w| flat_points(&w.link_points(b.at.x, b.at.y)))
            .unwrap_or_default();
        if pts.len() < 2 {
            pts = world_of(b)
                .map(|w| flat_points(&w.link_points(a.at.x, a.at.y)))
                .unwrap_or_default();
            pts.reverse();
        }
        if pts.len() < 2 {
            pts = vec![a.at, b.at];
        }
        pts
    };
    travellers.update(time.delta_secs(), &list, &mut road_for);
}

// ---------- drawing ----------

const GOODS: [u32; 12] = [
    0x7a5230, 0xc9a56a, 0x9a9a9a, 0xb5693a, 0xa4553b, 0x6a5a50, 0x8a8a90, 0xb0902a, 0xe0b030,
    0x2a2a2a, 0xd9b95a, 0x777777,
];
const HORSES: [u32; 6] = [0x6b4a32, 0x4a3626, 0x8a6a4a, 0x5a4030, 0xb09878, 0x3c2c22];
const SKINS: [u32; 5] = [0xe8c4a0, 0xd9a877, 0xc68e63, 0xf0d2b4, 0xb98055];
const WOOD: u32 = 0x7a5a3a;
const DARK: u32 = 0x3a2a1c;
const GOLD: u32 = 0xe0b030;
const WHITE: u32 = 0xf4f4ee;
const RED: u32 = 0xb01c1c;
const ROSE: u32 = 0xe28aa8;

fn lighter(hex: u32, f: f32) -> u32 {
    let c = |shift: u32| {
        let v = ((hex >> shift) & 0xff) as f32;
        ((v + (255.0 - v) * f).round() as u32).min(255) << shift
    };
    c(16) | c(8) | c(0)
}

#[derive(Clone, Copy)]
enum Prim {
    Box,
    Cyl,
    Ball,
    Cloth,
    Cone,
}

/// Where a figure stands: scene position and heading.
#[derive(Clone, Copy)]
struct Frame {
    at: Vec3,
    yaw: f32,
}

/// The shapes everything but the people is made of, gathered into one mesh each frame.
#[derive(Resource)]
struct Shapes {
    unit: [Geo; 5],
    mesh: Handle<Mesh>,
    entity: Entity,
}

#[derive(Default)]
struct Batch {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colours: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

/// The parts of one frame's drawing: the shapes and the people.
struct Painter<'a> {
    shapes: &'a [Geo; 5],
    batch: Batch,
    people: &'a mut Vec<Draw>,
    t: f32,
}

impl Painter<'_> {
    /// A shape centred at (lx, ly, lz) in the frame `f`, of size (sx, sy, sz), turned further by
    /// (rx, ry, rz) (three.js 'YXZ'); everything scaled by `k` as the figure grows and shrinks.
    #[allow(clippy::too_many_arguments)]
    fn prim(&mut self, prim: Prim, f: Frame, k: f32, l: Vec3, size: Vec3, hex: u32, rot: Vec3) {
        if k < 0.04 || self.batch.positions.len() > 400_000 {
            return;
        }
        let (s, c) = f.yaw.sin_cos();
        let at = f.at + Vec3::new((l.x * c + l.z * s) * k, l.y * k, (-l.x * s + l.z * c) * k);
        let q = Quat::from_rotation_y(f.yaw) * Quat::from_euler(EulerRot::YXZ, rot.y, rot.x, rot.z);
        let scale = size * k;
        let colour = Color::srgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
            .to_linear()
            .to_f32_array();
        let (positions, normals, _, indices) = self.shapes[prim as usize].raw();
        let base = self.batch.positions.len() as u32;
        for (p, n) in positions.iter().zip(normals) {
            let v = at + q * (Vec3::from(*p) * scale);
            let m = (q * (Vec3::from(*n) / scale.max(Vec3::splat(1e-4)))).normalize_or_zero();
            self.batch.positions.push(v.to_array());
            self.batch.normals.push(m.to_array());
            self.batch.colours.push(colour);
        }
        self.batch.indices.extend(indices.iter().map(|i| base + i));
    }

    fn part(&mut self, prim: Prim, f: Frame, k: f32, l: [f32; 3], size: [f32; 3], hex: u32) {
        self.prim(prim, f, k, l.into(), size.into(), hex, Vec3::ZERO);
    }

    fn pole(&mut self, f: Frame, k: f32, lx: f32, lz: f32, h: f32, hex: u32) {
        self.part(Prim::Cyl, f, k, [lx, h / 2.0, lz], [0.09, h, 0.09], hex);
    }

    /// A flag on a pole of height `h`, streaming back from the pole, fluttering.
    #[allow(clippy::too_many_arguments)]
    fn flag(
        &mut self,
        f: Frame,
        k: f32,
        lx: f32,
        lz: f32,
        h: f32,
        w: f32,
        ht: f32,
        hex: u32,
        seed: f32,
        trim: Option<u32>,
    ) {
        self.pole(f, k, lx, lz, h, DARK);
        self.part(Prim::Ball, f, k, [lx, h + 0.05, lz], [0.2; 3], GOLD);
        let fl = (self.t * 4.5 + seed).sin() * 0.3;
        let turn = Vec3::new(0.0, std::f32::consts::FRAC_PI_2 + fl, 0.0);
        let y = h - ht * 0.5 - 0.1;
        self.prim(
            Prim::Cloth,
            f,
            k,
            Vec3::new(lx, y, lz),
            Vec3::new(w, ht, 1.0),
            hex,
            turn,
        );
        if let Some(edge) = trim {
            self.prim(
                Prim::Cloth,
                f,
                k,
                Vec3::new(lx, y, lz + 0.01),
                Vec3::new(w * 0.98, ht * 0.22, 1.6),
                edge,
                turn,
            );
        }
    }

    /// A herald's banner: a long pennant of five strips rippling one after another, edged, with
    /// crossed swords (war) or an olive wreath (peace) across it.
    #[allow(clippy::too_many_arguments)]
    fn banner(
        &mut self,
        f: Frame,
        k: f32,
        lx: f32,
        lz: f32,
        h: f32,
        w: f32,
        ht: f32,
        seed: f32,
        colours: [u32; 4],
        taper: f32,
        swords: bool,
    ) {
        let [a, b, edge, pole] = colours;
        self.pole(f, k, lx, lz, h, pole);
        self.part(Prim::Ball, f, k, [lx, h + 0.08, lz], [0.3; 3], GOLD);
        self.part(
            Prim::Cone,
            f,
            k,
            [lx, h + 0.35, lz],
            [0.14, 0.5, 0.14],
            GOLD,
        );
        let (n, top) = (5, h - 0.15);
        let sw = w / n as f32;
        let (mut x, mut z) = (lx, lz);
        let (mut ex, mut ez, mut ea) = (lx, lz, std::f32::consts::FRAC_PI_2);
        for i in 0..n {
            let fi = i as f32;
            let ang = std::f32::consts::FRAC_PI_2
                + (self.t * 5.0 + seed - fi * 0.9).sin() * (0.12 + 0.07 * fi);
            let sh = ht * (1.0 - taper * fi);
            let turn = Vec3::new(0.0, ang, 0.0);
            let hex = if i % 2 == 1 { b } else { a };
            self.prim(
                Prim::Cloth,
                f,
                k,
                Vec3::new(x, top - sh / 2.0, z),
                Vec3::new(sw * 1.04, sh, 1.0),
                hex,
                turn,
            );
            self.prim(
                Prim::Cloth,
                f,
                k,
                Vec3::new(x, top - 0.06, z + 0.01),
                Vec3::new(sw * 1.04, 0.12, 1.6),
                edge,
                turn,
            );
            self.prim(
                Prim::Cloth,
                f,
                k,
                Vec3::new(x, top - sh + 0.06, z + 0.01),
                Vec3::new(sw * 1.04, 0.1, 1.6),
                edge,
                turn,
            );
            x += ang.cos() * sw;
            z -= ang.sin() * sw;
            if i == 0 {
                (ex, ez, ea) = (x, z, ang);
            }
        }
        let ey = top - ht * 0.5;
        let (dx, dz) = (ea.cos(), -ea.sin());
        if swords {
            for r in [-0.7, 0.7] {
                self.prim(
                    Prim::Box,
                    f,
                    k,
                    Vec3::new(ex, ey, ez),
                    Vec3::new(1.15, 0.13, 0.2),
                    GOLD,
                    Vec3::new(0.0, ea, r),
                );
            }
        } else {
            for q in 0..9 {
                let th = q as f32 / 9.0 * std::f32::consts::TAU;
                let (c, v) = (0.4 * th.cos(), 0.4 * th.sin());
                let hex = if q % 2 == 1 { 0x8aa84a } else { 0x4f7a2c };
                self.part(
                    Prim::Ball,
                    f,
                    k,
                    [ex + dx * c, ey + v, ez + dz * c],
                    [0.22, 0.16, 0.22],
                    hex,
                );
            }
            self.part(Prim::Ball, f, k, [ex, ey, ez], [0.26; 3], GOLD);
        }
    }

    fn wheel(&mut self, f: Frame, k: f32, lx: f32, lz: f32, r: f32, hex: u32) {
        self.prim(
            Prim::Cyl,
            f,
            k,
            Vec3::new(lx, r, lz),
            Vec3::new(r * 2.0, 0.14, r * 2.0),
            hex,
            Vec3::new(0.0, 0.0, std::f32::consts::FRAC_PI_2),
        );
    }

    /// The two-wheeled cart of a caravan, its load piled in the colour of what it carries under
    /// a strip of the sender's colour.
    fn cart(&mut self, f: Frame, k: f32, load: u32, colour: u32) {
        self.part(Prim::Box, f, k, [0.0, 0.7, 0.0], [1.5, 0.28, 2.5], WOOD);
        for sx in [-0.72, 0.72] {
            self.part(Prim::Box, f, k, [sx, 0.98, 0.0], [0.1, 0.5, 2.5], 0x6a4a2a);
        }
        self.part(
            Prim::Box,
            f,
            k,
            [0.0, 0.98, -1.2],
            [1.5, 0.5, 0.1],
            0x6a4a2a,
        );
        for sz in [-0.75, 0.75] {
            for sx in [-0.9, 0.9] {
                self.wheel(f, k, sx, sz, 0.5, DARK);
            }
        }
        self.part(Prim::Box, f, k, [0.0, 1.3, 0.0], [1.3, 0.62, 2.1], load);
        self.part(
            Prim::Box,
            f,
            k,
            [0.0, 1.78, 0.1],
            [1.0, 0.4, 1.6],
            lighter(load, 0.25),
        );
        self.part(Prim::Box, f, k, [0.0, 1.64, 0.55], [1.36, 0.1, 0.5], colour);
        for sx in [-0.4, 0.4] {
            self.part(Prim::Box, f, k, [sx, 0.9, 2.3], [0.08, 0.08, 2.3], DARK);
        }
    }

    /// A person on the road (walking, or standing still when `still`).
    #[allow(clippy::too_many_arguments)]
    fn person(&mut self, f: Frame, k: f32, s: f32, speed: f32, still: bool, look: Look, seed: u32) {
        if k < 0.05 {
            return;
        }
        let phase = if still {
            self.t + seed as f32
        } else {
            crate::figure::steps(look.mounted, speed) * s
        };
        let skin = if look.skin == 0 {
            SKINS[seed as usize % SKINS.len()]
        } else {
            look.skin
        };
        // (each in their own clothes for the road)
        let plain = look.wear == Wear::Plain && !look.dress && !look.armor;
        let wear = if plain { [Wear::Cloak, Wear::Jerkin, Wear::Plain][seed as usize % 3] } else { look.wear };
        self.people.push(Draw {
            at: f.at,
            yaw: f.yaw,
            pose: if still { Pose::Idle } else { Pose::Walk },
            phase,
            speed: if still { 0.0 } else { speed },
            look: Look {
                skin,
                body: if look.body == 0 { 0x8c7a3b } else { look.body },
                wear,
                who: if look.who == 0 { crate::wardrobe::someone(seed as f32) } else { look.who },
                ..look
            },
            scale: k,
            swing: None,
        });
    }

    /// A horse with nobody on it, and a blanket in the owner's colour.
    fn horse(
        &mut self,
        f: Frame,
        k: f32,
        s: f32,
        speed: f32,
        still: bool,
        coat: u32,
        blanket: Option<u32>,
    ) {
        self.person(
            f,
            k,
            s,
            speed,
            still,
            Look {
                mounted: true,
                riderless: true,
                coat,
                ..Default::default()
            },
            0,
        );
        if let Some(b) = blanket {
            self.part(Prim::Box, f, k, [0.0, 1.26, 0.05], [0.56, 0.08, 0.95], b);
        }
    }
}

/// Where a place `s` units along the road and `side` to one side of it stands in the scene.
fn frame_at(road: &Road, s: f32, side: f32, world: &World, origin: Vec2) -> Frame {
    let (p, _) = road.point(s);
    let yaw = road.heading(s);
    let (sn, c) = yaw.sin_cos();
    let at = Vec2::new(p.x + side * c, p.y - side * sn);
    let y = crate::scene::walk_ground(world, &[], at);
    Frame {
        at: Vec3::new(at.x - origin.x, y, at.y - origin.y),
        yaw,
    }
}

/// One procession: its figures at their places `back` units behind the head, each growing in
/// and out at the ends of the road.
#[allow(clippy::too_many_arguments)]
fn procession(
    paint: &mut Painter,
    world: &World,
    origin: Vec2,
    road: &Road,
    units: &[Unit],
    head: f32,
    colours: (u32, u32),
    speed: f32,
    still: bool,
    j: &Journey,
    seed: u32,
) {
    use Role::*;
    let (colour, colour2) = colours;
    let len = road.len;
    for (idx, u) in units.iter().enumerate() {
        let idx = idx as u32 + 1;
        let s = head - u.back;
        let k = fade(s, len);
        let sd = seed * 7 + idx * 3 + u.n;
        if k < 0.05 {
            continue;
        }
        let at = |ds: f32, side: f32| frame_at(road, s + ds, side, world, origin);
        let f = at(0.0, u.side);
        let sdf = sd as f32;
        let walker = |body: u32, hat: Option<u8>, tool: u8, legs: u32| Look {
            body,
            hat,
            tool,
            legs,
            ..Default::default()
        };
        let rider = |look: Look| Look {
            mounted: true,
            ..look
        };
        let armed = |body: u32, shield: u32| Look {
            body,
            hat: Some(hat::HELM),
            tool: tool::SPEAR,
            shield: Some((0, shield)),
            legs: 0x5a5a62,
            armor: true,
            ..Default::default()
        };
        match u.role {
            GuardRider => paint.person(f, k, s, speed, still, rider(armed(colour, colour)), sd),
            Drover => paint.person(
                f,
                k,
                s,
                speed,
                still,
                rider(walker(0x7a5a3a, Some(hat::STRAW), 0, 0x4a3a2a)),
                sd,
            ),
            WalkerStaff => paint.person(
                f,
                k,
                s,
                speed,
                still,
                walker(0x6a5a3a, Some(hat::HOOD), tool::STAFF, 0x4a3a2a),
                sd,
            ),
            Cart => {
                let goods = if j.kind == jk::CARAVAN {
                    GOODS.get((j.a & 63) as usize).copied().unwrap_or(0x9a7a4a)
                } else {
                    0x9a7a4a
                };
                paint.cart(f, k, goods, colour);
                let hf = at(3.9, u.side);
                paint.horse(
                    hf,
                    k,
                    s + 3.9,
                    speed,
                    still,
                    HORSES[u.n as usize % HORSES.len()],
                    Some(colour),
                );
                let hat = if u.n % 2 == 1 { hat::STRAW } else { hat::CAP };
                paint.person(
                    at(3.9, u.side + 1.5),
                    k,
                    s + 3.9,
                    speed,
                    still,
                    walker(0x7a5a3a, Some(hat), tool::STAFF, 0x4a3a2a),
                    sd,
                );
            }
            Courier => {
                paint.person(
                    f,
                    k,
                    s,
                    speed,
                    still,
                    rider(walker(colour, Some(hat::CAP), 0, 0x3a3a40)),
                    sd,
                );
                paint.prim(
                    Prim::Cyl,
                    f,
                    k,
                    Vec3::new(0.42, 1.78, 0.5),
                    Vec3::new(0.12, 0.6, 0.12),
                    0xf0e6c8,
                    Vec3::new(std::f32::consts::FRAC_PI_2 - 0.2, 0.0, 0.0),
                );
                paint.part(Prim::Ball, f, k, [0.42, 1.77, 0.8], [0.17; 3], RED);
                paint.flag(f, k, -0.3, -0.7, 4.6, 1.6, 1.0, colour, sdf, Some(GOLD));
            }
            Attendant => {
                paint.person(
                    f,
                    k,
                    s,
                    speed,
                    still,
                    walker(colour, Some(hat::CAP), 0, 0x4a3a2a),
                    sd,
                );
                paint.part(
                    Prim::Box,
                    f,
                    k,
                    [0.0, 1.1, 0.38],
                    [0.52, 0.34, 0.36],
                    0x6a3a22,
                );
                paint.part(Prim::Box, f, k, [0.0, 1.13, 0.57], [0.1, 0.1, 0.04], GOLD);
            }
            WhiteFlag => {
                paint.person(
                    f,
                    k,
                    s,
                    speed,
                    still,
                    Look { cap: WHITE, ..walker(WHITE, Some(hat::HOOD), 0, 0xd8d4c8) },
                    sd,
                );
                paint.banner(
                    f,
                    k,
                    0.45,
                    0.05,
                    4.2,
                    2.8,
                    1.7,
                    sdf,
                    [0xf6f2e6, 0xe8e2d0, 0xd9a93a, 0x6a4a2a],
                    0.06,
                    false,
                );
            }
            Olive => {
                paint.person(
                    f,
                    k,
                    s,
                    speed,
                    still,
                    Look { cap: 0xe8e4d4, ..walker(0xe8e4d4, Some(hat::HOOD), 0, 0xd8d4c8) },
                    sd,
                );
                paint.prim(
                    Prim::Cyl,
                    f,
                    k,
                    Vec3::new(0.45, 1.1, 0.4),
                    Vec3::new(0.05, 1.1, 0.05),
                    0x6a4a2a,
                    Vec3::new(0.6, 0.0, 0.0),
                );
                for q in 0..7 {
                    let a = q as f32 / 6.0;
                    let side = if q % 2 == 1 { 0.14 } else { -0.14 };
                    let hex = if q % 2 == 1 { 0x8aa84a } else { 0x5f8a34 };
                    paint.prim(
                        Prim::Ball,
                        f,
                        k,
                        Vec3::new(0.45 + side, 1.2 + a * 0.55, 0.32 + a * 0.5),
                        Vec3::new(0.2, 0.1, 0.34),
                        hex,
                        Vec3::new(0.5, 0.0, 0.3),
                    );
                }
            }
            White => paint.person(
                f,
                k,
                s,
                speed,
                still,
                Look { cap: 0xe8e4d4, ..walker(0xe8e4d4, Some(hat::HOOD), 0, 0xd8d4c8) },
                sd,
            ),
            Standard => {
                let own = if u.flag == 0 { colour } else { colour2 };
                paint.person(
                    f,
                    k,
                    s,
                    speed,
                    still,
                    walker(own, Some(hat::CAP), 0, 0x3a3a40),
                    sd,
                );
                paint.flag(
                    f,
                    k,
                    0.38,
                    0.1,
                    4.4,
                    1.7,
                    1.15,
                    own,
                    sdf + f32::from(u.flag) * 2.0,
                    Some(GOLD),
                );
            }
            Soldier => {
                let own = if j.to == CROWN_TAG { colour } else { colour2 };
                paint.person(f, k, s, speed, still, armed(own, own), sd);
            }
            Guard => {
                let own = if u.side < 0.0 { colour } else { colour2 };
                paint.person(f, k, s, speed, still, armed(0xb8bec6, own), sd);
            }
            Herald => {
                paint.person(
                    f,
                    k,
                    s,
                    speed,
                    still,
                    walker(colour, Some(hat::CAP), tool::STAFF, 0xe0d8c0),
                    sd,
                );
                let turn = std::f32::consts::FRAC_PI_2 + (paint.t * 5.0 + sdf).sin() * 0.3;
                paint.prim(
                    Prim::Cloth,
                    f,
                    k,
                    Vec3::new(0.1, 1.9, 0.15),
                    Vec3::new(0.5, 0.35, 1.0),
                    GOLD,
                    Vec3::new(0.0, turn, 0.0),
                );
            }
            PackMule => {
                paint.horse(f, k, s, speed, still, [0x5a4a3a, 0x7a6a58, 0x463a30][u.n as usize % 3], None);
                let ore = GOODS.get(j.a as usize).copied().unwrap_or(0x9a7a4a);
                for sx in [-0.55, 0.55] {
                    paint.part(Prim::Box, f, k, [sx, 1.05, -0.05], [0.4, 0.5, 0.8], 0x8a6a44);
                    paint.part(Prim::Box, f, k, [sx, 1.33, -0.05], [0.32, 0.12, 0.68], ore);
                }
            }
            GiftHorse => {
                paint.horse(f, k, s, speed, still, 0xb09878, Some(colour));
                for sx in [-0.62, 0.62] {
                    paint.part(
                        Prim::Box,
                        f,
                        k,
                        [sx, 1.1, 0.0],
                        [0.42, 0.52, 0.85],
                        0x7a4a2a,
                    );
                    paint.part(Prim::Box, f, k, [sx, 1.1, 0.0], [0.44, 0.08, 0.87], GOLD);
                }
                paint.part(
                    Prim::Box,
                    f,
                    k,
                    [0.0, 1.62, -0.1],
                    [0.72, 0.46, 0.95],
                    0x9a3a2a,
                );
                paint.part(Prim::Box, f, k, [0.0, 1.62, 0.38], [0.12, 0.14, 0.04], GOLD);
                paint.part(Prim::Box, f, k, [0.0, 1.86, -0.1], [0.74, 0.07, 0.97], GOLD);
                paint.part(
                    Prim::Ball,
                    f,
                    k,
                    [0.15, 1.95, -0.45],
                    [0.5, 0.4, 0.5],
                    0xd9c9a0,
                );
                paint.part(Prim::Ball, f, k, [-0.18, 1.62, -0.7], [0.22; 3], colour);
            }
            Outrider => {
                let body = if idx % 2 == 1 { ROSE } else { 0xf0e0c0 };
                paint.person(
                    f,
                    k,
                    s,
                    speed,
                    still,
                    rider(walker(body, Some(hat::CAP), 0, 0x4a3a50)),
                    sd,
                );
                let cloth = if idx % 2 == 1 { WHITE } else { ROSE };
                paint.flag(f, k, 0.45, -0.2, 2.9, 0.9, 0.5, cloth, sdf, None);
            }
            Carriage => {
                paint.part(Prim::Box, f, k, [0.0, 0.95, 0.0], [1.9, 0.5, 3.1], 0xf3e6e6);
                paint.part(Prim::Box, f, k, [0.0, 0.7, 0.0], [2.0, 0.1, 3.2], GOLD);
                for sz in [-1.0, 1.0] {
                    for sx in [-1.05, 1.05] {
                        paint.wheel(f, k, sx, sz, 0.62, GOLD);
                    }
                }
                for sz in [-1.3, 1.3] {
                    for sx in [-0.85, 0.85] {
                        paint.part(Prim::Cyl, f, k, [sx, 2.0, sz], [0.1, 2.2, 0.1], GOLD);
                    }
                }
                paint.part(
                    Prim::Box,
                    f,
                    k,
                    [0.0, 3.15, 0.0],
                    [2.1, 0.14, 3.4],
                    0xfaf4ee,
                );
                paint.part(Prim::Cone, f, k, [0.0, 3.55, 0.0], [1.2, 0.8, 1.2], ROSE);
                paint.part(Prim::Ball, f, k, [0.0, 4.0, 0.0], [0.3; 3], GOLD);
                for q in 0..9 {
                    let a = q as f32 / 8.0;
                    let (z, sag) = (-1.5 + a * 3.0, (a * std::f32::consts::PI).sin() * 0.35);
                    let hex = if q % 2 == 1 { 0xe86a9a } else { 0x5a9a4a };
                    for sx in [-1.0, 1.0] {
                        paint.part(Prim::Ball, f, k, [sx, 2.95 - sag, z], [0.26; 3], hex);
                    }
                }
                for (sx, sz) in [(-1.05, -1.5), (1.05, -1.5), (-1.05, 1.5), (1.05, 1.5)] {
                    let cloth = if (sx > 0.0) == (sz > 0.0) {
                        ROSE
                    } else {
                        WHITE
                    };
                    paint.flag(f, k, sx, sz, 3.6, 0.9, 0.35, cloth, sdf + sx + sz, None);
                }
                paint.part(Prim::Box, f, k, [0.0, 1.35, -0.2], [0.9, 0.5, 0.8], ROSE);
                let seat = Frame {
                    at: f.at + Vec3::Y * 0.95 * k,
                    ..f
                };
                let bride = Look {
                    body: 0xfaf4ee,
                    dress: true,
                    hat: Some(hat::COIF),
                    skin: 0xf0d2b4,
                    legs: 0xfaf4ee,
                    ..Default::default()
                };
                paint.person(seat, k, s, speed, true, bride, sd);
                for sx in [-0.7, 0.7] {
                    let hf = at(4.4, u.side + sx);
                    paint.horse(
                        hf,
                        k,
                        s + 4.4,
                        speed,
                        still,
                        0xe8e4dc,
                        Some(if sx > 0.0 { ROSE } else { WHITE }),
                    );
                }
                for sx in [-0.5, 0.5] {
                    paint.part(Prim::Box, f, k, [sx, 0.9, 2.6], [0.08, 0.08, 2.6], DARK);
                }
            }
            WarRider => {
                let look = Look {
                    body: 0x8a1c1c,
                    hat: Some(hat::GREAT),
                    legs: 0x2a2a30,
                    armor: true,
                    shield: Some((0, RED)),
                    mounted: true,
                    ..Default::default()
                };
                paint.person(f, k, s, speed, still, look, sd);
                paint.banner(
                    f,
                    k,
                    0.45,
                    0.05,
                    5.2,
                    3.0,
                    1.9,
                    sdf,
                    [0xc01c1c, 0xa81414, 0x1a1a1a, 0x2a1a10],
                    0.17,
                    true,
                );
                paint.prim(
                    Prim::Cone,
                    f,
                    k,
                    Vec3::new(-0.4, 1.95, 0.55),
                    Vec3::new(0.3, 0.9, 0.3),
                    GOLD,
                    Vec3::new(1.1, 0.0, 0.2),
                );
            }
        }
    }
}

/// Robbers round a waylaid caravan: they stand round the carts, swinging, then slip away.
fn robbers(paint: &mut Painter, world: &World, origin: Vec2, g: &Ghost, age: f32) {
    let k = if age > 11.0 {
        (1.0 - (age - 11.0) / 3.0).max(0.05)
    } else {
        1.0
    };
    let cart = g
        .units
        .iter()
        .find(|u| u.role == Role::Cart)
        .unwrap_or(&g.units[0]);
    let s = g.head - cart.back;
    for i in 0..4 {
        let side = if i % 2 == 1 { 2.0 } else { -2.0 };
        let ds = if i < 2 { 3.0 } else { -2.5 };
        let f = frame_at(&g.road, s + ds, side, world, origin);
        let turn = if i % 2 == 1 {
            -std::f32::consts::FRAC_PI_2
        } else {
            std::f32::consts::FRAC_PI_2
        };
        paint.people.push(Draw {
            at: f.at,
            yaw: f.yaw + turn,
            pose: Pose::Fight,
            phase: paint.t * 3.0 + i as f32 + g.seed as f32,
            speed: 0.0,
            look: Look {
                skin: SKINS[i % 5],
                tool: if i % 2 == 1 { tool::SWORD } else { tool::FORK },
                shield: None,
                ..crate::wardrobe::outlaw(0, crate::wardrobe::someone(g.seed as f32 + i as f32))
            },
            scale: k,
            swing: Some(((paint.t * 4.0 + i as f32 * 1.7).sin() + 1.0) / 2.0 * 0.9),
        });
    }
}

#[derive(Component)]
#[require(Afloat)]
struct Caption(usize);
const CAPTIONS: usize = 12;

fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mesh = meshes.add(Cuboid::default());
    let entity = commands
        .spawn((
            Name::new("Travellers"),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(materials.add(StandardMaterial {
                perceptual_roughness: 0.85,
                metallic: 0.03,
                double_sided: true,
                cull_mode: None,
                ..default()
            })),
            Transform::IDENTITY,
            Visibility::Hidden,
            NoFrustumCulling,
        ))
        .id();
    commands.insert_resource(Shapes {
        unit: [
            Geo::boxed(Vec3::ONE, 0xffffff, Vec3::ZERO),
            Geo::cylinder(0.5, 0.5, 1.0, 10, 0xffffff),
            Geo::sphere(0.5, 8, 6, 0xffffff),
            Geo::boxed(
                Vec3::new(1.0, 1.0, 0.025),
                0xffffff,
                Vec3::new(0.5, 0.0, 0.0),
            ),
            Geo::cone(0.5, 1.0, 8, 0xffffff),
        ],
        mesh,
        entity,
    });
    for index in 0..CAPTIONS {
        commands.spawn((
            Caption(index),
            Text::new(""),
            TextFont::from_font_size(11.0),
            TextColor(Color::WHITE),
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.7)),
            Node {
                position_type: PositionType::Absolute,
                padding: UiRect::axes(Val::Px(8.0), Val::Px(2.0)),
                border_radius: BorderRadius::all(Val::Px(9.0)),
                ..default()
            },
            GlobalZIndex(-1),
            Visibility::Hidden,
        ));
    }
}

fn batch_mesh(b: Batch) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, b.positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, b.normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, b.colours)
    .with_inserted_indices(bevy::mesh::Indices::U32(b.indices))
}

/// How far from the camera's centre a procession is still drawn.
const VIEW: f32 = 320.0;

fn draw(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    orbit: Option<Single<&Orbit>>,
    shapes: Option<Res<Shapes>>,
    mut travellers: ResMut<Travellers>,
    mut crowd: ResMut<Crowd>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut visibility: Query<&mut Visibility, With<Mesh3d>>,
) {
    let (Some(session), Some(shapes)) = (session, shapes) else {
        return;
    };
    let world = session.world();
    let origin = scene.ground().origin();
    let centre = orbit.map_or(Vec2::ZERO, |o| o.centre().xz()) + origin;
    let travellers = &mut *travellers;
    let mut paint = Painter {
        shapes: &shapes.unit,
        batch: Batch::default(),
        people: &mut crowd.people,
        t: travellers.t,
    };
    // The wagon a raid is after stands where it was stopped.
    if let [2.0, x, z, _, _, lost, ..] = world.raid_objective()[..]
        && lost <= 0.0
    {
        let angle = if world.battle_active() {
            world.battle_angle()
        } else {
            world.raid_warning_angle()
        };
        let at = Vec2::new(x, z);
        let y = crate::scene::walk_ground(world, &[], at);
        let frame = Frame {
            at: (at - origin).extend(y).xzy(),
            yaw: -angle - std::f32::consts::FRAC_PI_2,
        };
        paint.cart(frame, 1.0, GOODS[10], 0xf2ead8);
    }
    let mut captions = Vec::new();
    let mut lives: Vec<&Live> = travellers.lives.values().collect();
    lives.sort_by(|a, b| a.text.cmp(&b.text));
    for life in lives {
        if life.p <= 0.0 || life.p >= 1.0 {
            continue;
        }
        let head = life.p * (life.road.len + life.span);
        let (hp, _) = life.road.point(head.clamp(0.0, life.road.len));
        if hp.distance(centre) > VIEW + life.span {
            continue;
        }
        procession(
            &mut paint,
            world,
            origin,
            &life.road,
            &life.units,
            head,
            (life.colour, life.colour2),
            life.speed,
            false,
            &life.j,
            life.text.len() as u32,
        );
        let y = crate::scene::walk_ground(world, &[], hp)
            + if life.j.kind == jk::MARRIAGE {
                5.5
            } else {
                4.8
            };
        captions.push(((hp - origin).extend(y).xzy(), life.text.clone(), false));
    }
    for g in &travellers.ghosts {
        let age = travellers.t - g.born;
        let (hp, _) = g.road.point(g.head.min(g.road.len));
        if hp.distance(centre) > VIEW + 30.0 {
            continue;
        }
        procession(
            &mut paint,
            world,
            origin,
            &g.road,
            &g.units,
            g.head,
            (g.colour, g.colour2),
            0.0,
            true,
            &g.j,
            g.seed,
        );
        robbers(&mut paint, world, origin, g, age);
        let y = crate::scene::walk_ground(world, &[], hp) + 4.5;
        captions.push((
            (hp - origin).extend(y).xzy(),
            if g.j.kind == jk::MULES { "Mule train robbed by outlaws!" } else { "Caravan waylaid by robbers!" }.into(),
            true,
        ));
    }
    let batch = std::mem::take(&mut paint.batch);
    travellers.captions = captions;
    let Ok(mut shown) = visibility.get_mut(shapes.entity) else {
        return;
    };
    if batch.positions.is_empty() {
        shown.set_if_neq(Visibility::Hidden);
        return;
    }
    if let Some(mut mesh) = meshes.get_mut(&shapes.mesh) {
        *mesh = batch_mesh(batch);
        shown.set_if_neq(Visibility::Inherited);
    }
}

/// A label whose foot is no lower than this only peeps out from behind the bars at the top of the screen.
pub(crate) const UNDER_THE_BARS: f32 = 74.0;

fn captions(
    travellers: Res<Travellers>,
    ui_scale: Res<UiScale>,
    orbit: Option<Single<&Orbit>>,
    camera: Option<Single<(&Camera, &GlobalTransform), With<Camera3d>>>,
    mut labels: Query<(
        &Caption,
        &mut Text,
        &mut Afloat,
        &mut Visibility,
        &mut BackgroundColor,
    )>,
) {
    let near = orbit.is_some_and(|o| o.distance() < 220.0);
    let mut shown: Vec<(Vec2, &str, bool)> = Vec::new();
    if let (true, Some(camera)) = (near, camera) {
        let (camera, transform) = camera.into_inner();
        for (at, text, robbed) in &travellers.captions {
            if let Some(screen) = camera.on_screen(transform, *at).map(|screen| screen / ui_scale.0).filter(|at| at.y > UNDER_THE_BARS) {
                shown.push((screen, text, *robbed));
            }
        }
    }
    for (label, mut text, mut place, mut visibility, mut background) in &mut labels {
        let Some((at, words, robbed)) = shown.get(label.0) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        if text.0 != *words {
            text.0 = (*words).to_owned();
        }
        let colour = if *robbed {
            Color::srgba_u8(122, 16, 16, 224)
        } else {
            Color::srgba(0.0, 0.0, 0.0, 0.7)
        };
        background.set_if_neq(BackgroundColor(colour));
        place.set_if_neq(Afloat::over(*at));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn journey(kind: i32, start: i64, arrive: i64) -> Journey {
        Journey {
            kind,
            to: 7,
            a: 2,
            b: 200,
            escort: 0,
            start,
            arrive,
        }
    }

    #[test]
    fn roads_measure_and_trim() {
        let road = Road::new(vec![
            Vec2::ZERO,
            Vec2::new(0.0, 10.0),
            Vec2::new(10.0, 10.0),
        ]);
        assert_eq!(road.len, 20.0);
        let (p, yaw) = road.point(15.0);
        assert!((p - Vec2::new(5.0, 10.0)).length() < 1e-4);
        assert!((yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-4);
        let long = vec![Vec2::ZERO, Vec2::new(0.0, 100.0)];
        let t = trim(&long, 10.0, 20.0);
        assert_eq!(t, vec![Vec2::new(0.0, 10.0), Vec2::new(0.0, 80.0)]);
        assert_eq!(fade(0.0, 50.0), 0.0);
        assert_eq!(fade(25.0, 50.0), 1.0);
    }

    #[test]
    fn every_errand_has_its_procession() {
        let caravan = party(&journey(jk::CARAVAN, 0, 100));
        assert_eq!(caravan.iter().filter(|u| u.role == Role::Cart).count(), 3);
        assert_eq!(party(&journey(jk::MARRIAGE, 0, 1)).len(), 5);
        assert_eq!(party(&journey(5, 0, 1))[0].role, Role::WarRider);
        let summons = Journey {
            a: 23,
            ..journey(jk::SUMMONS, 0, 1)
        };
        assert_eq!(party(&summons).len(), 1 + 2 * 5);
        assert!(describe(&journey(jk::CARAVAN, 0, 1), "you", "Ghent").contains("200"));
    }

    #[test]
    fn processions_walk_and_robbed_caravans_leave_ghosts() {
        let mut list = vec![i32::default(); 0];
        list.extend([jk::CARAVAN, 7, 2, 200, 0, 0, 100]);
        let mut places = vec![
            Place {
                key: "me".into(),
                tag: 1,
                name: "you".into(),
                at: Vec2::ZERO,
                radius: 20.0,
                colour: MY_COLOUR,
                tick: 50,
                journeys: list,
            },
            Place {
                key: "r0".into(),
                tag: 7,
                name: "Ghent".into(),
                at: Vec2::new(400.0, 0.0),
                radius: 20.0,
                colour: RIVAL_COLOURS[0],
                tick: 50,
                journeys: Vec::new(),
            },
        ];
        let mut travellers = Travellers::default();
        let mut road = |a: &Place, b: &Place| vec![a.at, b.at];
        travellers.update(0.1, &places, &mut road);
        let life = travellers
            .lives
            .values()
            .next()
            .expect("a caravan on the road");
        assert!(
            (life.p - 0.5).abs() < 0.02,
            "half way at tick 50: {}",
            life.p
        );
        assert!(
            (life.road.len - 360.0).abs() < 1e-3,
            "trimmed at both borders"
        );
        places[0].journeys.clear();
        places[0].tick = 51;
        travellers.update(0.1, &places, &mut road);
        assert!(travellers.lives.is_empty());
        assert_eq!(travellers.ghosts.len(), 1, "waylaid on the road");
    }

    #[test]
    fn the_clock_never_runs_ahead() {
        let mut clock = TickClock::default();
        assert_eq!(clock.update(10, 0.0, 0.0), 10.0);
        let mut last = 10.0;
        for k in 1..100 {
            let t = clock.update(10 + k / 10, k as f64 * 0.01, 0.01);
            assert!(t >= last && t < (10 + k / 10) as f64 + 1.0);
            last = t;
        }
    }
}
