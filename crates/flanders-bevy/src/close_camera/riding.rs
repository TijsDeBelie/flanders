//! Riding: who walks about can whistle for a saddled horse from the village's stable, get on and ride. It is a way to
//! look round only: the rules of the game know nothing of it.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;
use game_core::World;

use super::{CloseCamera, Ride, View, Ways};
use crate::figure::{Crowd, Draw, Geo, Look, Pose};

/// How near the horse has to be to get on.
const REACH: f32 = 4.0;
/// How near it comes when it is called.
const BESIDE: f32 = 2.3;
/// From how far off it comes by itself; from farther it is set down out of sight, this far behind who calls.
const EARSHOT: f32 = 45.0;
const OUT_OF_SIGHT: f32 = 14.0;
/// Metres a second: at a trot, at a gallop, and backwards.
const TROT: f32 = 6.5;
const GALLOP: f32 = 12.0;
const BACKWARDS: f32 = 1.3;
/// Who rides sits this far behind the middle of the horse.
pub(super) const SEAT_BACK: f32 = 0.12;
/// The eyes of who rides, above the ground.
pub(super) const EYES: f32 = 2.32;
/// How far behind the rider the camera stands that shows them.
const BEHIND: f32 = 6.4;

pub(super) const NO_STABLE: &str = "You need a stable to ride. Build one first.";
const BURNING: &str = "The stable is burning. Put out the fire first.";
const NO_WAY: &str = "Your horse cannot get here.";

const COAT: u32 = 0x5a3a24;
const BLANKET: u32 = 0x7c2b2b;
const LEATHER: u32 = 0x4a2f1c;
const GOLD: u32 = 0xb98a35;
const IRON: u32 = 0x6d6a66;
/// The left hand holds the rein here.
const HAND: Vec3 = Vec3::new(0.07, 1.74, 0.29);
/// The end of the iron in the horse's mouth, on its left side.
const BIT: Vec3 = Vec3::new(0.062, 1.37, 1.25);
/// The foot rests here, on the horse's left side.
const STIRRUP: Vec3 = Vec3::new(0.37, 0.87, 0.23);

/// The horse that was taken out of the stable, in scene coordinates.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Horse {
    pub at: Vec3,
    /// Which way it looks, as `Draw::yaw`.
    pub yaw: f32,
    pub speed: f32,
    /// How far its legs are in their stride.
    pub phase: f32,
    /// On its way to who called it.
    coming: bool,
    /// How long it has come no nearer.
    stuck: f32,
}

#[derive(Default)]
pub(super) struct Riding {
    pub horse: Option<Horse>,
    /// Where on the map the stable is that it came from.
    home: Option<Vec2>,
    pub on: bool,
    /// The rider is seen from behind.
    pub outside: bool,
    /// How long until the stables are looked at again.
    looked: f32,
    /// `--ride`
    pub staged: Option<Ride>,
}

/// What became of a whistle, a rider and so on: something to tell, or to hear.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Heard {
    Nothing,
    Whistle,
    /// The horse blows through its nose as somebody gets on.
    Snort,
    Note(&'static str),
}

fn ahead(yaw: f32) -> Vec2 {
    Vec2::new(yaw.sin(), yaw.cos())
}

/// The shortest way round from one angle to another.
fn turn_between(from: f32, to: f32) -> f32 {
    (to - from + PI).rem_euclid(TAU) - PI
}

/// The finished stables on the map: where, how large, and whether they burn.
fn stables(world: &World) -> Vec<(Vec2, f32, bool)> {
    let health = world.building_health();
    world
        .buildings_flat()
        .chunks_exact(10)
        .enumerate()
        .filter(|(_, b)| b[0] == 47.0 && b[6] == 0.0)
        .map(|(i, b)| {
            let burning = health.get(i * 3 + 2).is_some_and(|burning| *burning != 0.0);
            (Vec2::new(b[2], b[3]), game_core::footprint_of(47, b[1] as u8), burning)
        })
        .collect()
}

impl Horse {
    fn standing(at: Vec3, yaw: f32) -> Self {
        Self { at, yaw, speed: 0.0, phase: 0.0, coming: false, stuck: 0.0 }
    }

    /// Goes on for `dt` seconds towards `wish` (a direction, or nothing to halt) at up to `most` metres a second.
    /// Below zero it steps back.
    fn go(&mut self, ways: &Ways, wish: Vec2, most: f32, dt: f32) {
        let mut most = most;
        if wish != Vec2::ZERO && most > 0.0 {
            let turn = turn_between(self.yaw, wish.x.atan2(wish.y));
            // (the faster it goes, the wider it turns)
            let nimble = 3.4 - 1.5 * (self.speed / GALLOP).clamp(0.0, 1.0);
            self.yaw += turn.clamp(-nimble * dt, nimble * dt);
            most *= (1.25 - turn.abs() / 1.6).clamp(0.12, 1.0);
        }
        let change = if most.abs() > self.speed.abs() { 5.5 } else { 10.0 };
        self.speed += (most - self.speed).clamp(-change * dt, change * dt);
        let away = self.speed * dt;
        let steps = (away.abs() / 0.25).ceil().max(1.0);
        let from = self.at;
        for _ in 0..steps as usize {
            self.at = ways.step(self.at, ahead(self.yaw) * away / steps);
        }
        let moved = self.at.xz().distance(from.xz());
        if away.abs() > 0.001 && moved < away.abs() * 0.5 {
            // It does not run into a wall: it comes to a stop.
            self.speed *= (-9.0 * dt).exp();
        }
        self.phase += moved * crate::figure::steps(true, self.speed.abs());
        self.phase %= TAU * 64.0;
    }
}

impl Riding {
    /// Looks now and then whether the stable still stands, and lets the horse wait beside it.
    pub(super) fn look(&mut self, ways: &mut Ways, dt: f32) {
        self.looked -= dt;
        if self.on || self.looked > 0.0 {
            return;
        }
        self.looked = 1.0;
        let all = stables(ways.near[0].1);
        if self.home.is_some_and(|home| all.iter().any(|(at, ..)| *at == home)) {
            return;
        }
        (self.horse, self.home) = (None, None);
        let Some(&(at, size, _)) = all.first() else { return };
        ways.riding = true;
        let door = at - ways.ground.origin() + Vec2::splat((size + 1.6) * std::f32::consts::FRAC_1_SQRT_2);
        self.horse = ways.free_near(door, 0.5).map(|spot| Horse::standing(spot, 0.7));
        self.home = self.horse.map(|_| at);
        ways.riding = false;
    }

    /// Nobody walks or rides any more.
    pub(super) fn leave(&mut self) {
        (self.on, self.outside) = (false, false);
        if let Some(horse) = &mut self.horse {
            (horse.speed, horse.coming) = (0.0, false);
        }
    }

    /// `--ride`: puts somebody on a horse, stable or not. Whether they ride on by themselves.
    pub(super) fn goes_on(&mut self, ways: &mut Ways, floor: Vec3, arriving: bool) -> bool {
        let Some(staged) = self.staged.filter(|_| !arriving) else { return false };
        if !self.on {
            ways.riding = true;
            let at = ways.free_near(floor.xz(), 0.5).unwrap_or(floor);
            ways.riding = false;
            self.horse = Some(Horse::standing(at, if staged == Ride::Beside { 1.2 } else { 0.0 }));
            (self.on, self.outside) = (true, matches!(staged, Ride::Behind | Ride::Beside));
        }
        matches!(staged, Ride::Go | Ride::Behind)
    }

    /// Whether the horse stands near enough to get on.
    pub(super) fn near(&self, from: Vec2) -> bool {
        self.horse.is_some_and(|horse| horse.at.xz().distance(from) < REACH)
    }

    /// The key: gets on or off, or whistles. `floor` is where somebody stands who looks to `forward`.
    pub(super) fn mount(&mut self, ways: &mut Ways, floor: &mut Vec3, forward: Vec2) -> Heard {
        if self.on {
            self.get_off(ways, floor);
            return Heard::Nothing;
        }
        self.looked = 0.0;
        self.look(ways, 0.0);
        let Some(mut horse) = self.horse else {
            return Heard::Note(if stables(ways.near[0].1).is_empty() { NO_STABLE } else { NO_WAY });
        };
        if self.near(floor.xz()) {
            horse.coming = false;
            horse.speed = 0.0;
            self.horse = Some(horse);
            self.on = true;
            *floor = horse.at;
            return Heard::Snort;
        }
        if stables(ways.near[0].1).iter().all(|(.., burning)| *burning) {
            return Heard::Note(BURNING);
        }
        if horse.at.xz().distance(floor.xz()) > EARSHOT && !self.set_down(ways, *floor, forward, OUT_OF_SIGHT) {
            return Heard::Note(NO_WAY);
        }
        if let Some(horse) = &mut self.horse {
            (horse.coming, horse.stuck) = (true, 0.0);
        }
        Heard::Whistle
    }

    /// Puts the horse on a free spot this far behind somebody.
    fn set_down(&mut self, ways: &mut Ways, floor: Vec3, forward: Vec2, far: f32) -> bool {
        ways.riding = true;
        let spot = ways.free_near(floor.xz() - forward * far, 0.5).filter(|spot| spot.distance(floor) < far * 2.0 + 6.0);
        ways.riding = false;
        let Some(at) = spot else { return false };
        let to = floor.xz() - at.xz();
        self.horse = Some(Horse { coming: true, ..Horse::standing(at, to.x.atan2(to.y)) });
        true
    }

    /// The horse stays here, and who rode it stands beside it.
    pub(super) fn get_off(&mut self, ways: &mut Ways, floor: &mut Vec3) {
        self.on = false;
        self.outside = false;
        let Some(horse) = &mut self.horse else { return };
        horse.speed = 0.0;
        ways.riding = false;
        let left = ahead(horse.yaw).perp();
        let beside = [-1.1, 1.1, -1.5, 1.5].into_iter().find_map(|side| {
            let to = horse.at.xz() + left * side;
            let y = ways.stand(to, horse.at)?;
            let spot = Vec3::new(to.x, y, to.y);
            (!ways.held(spot)).then_some(spot)
        });
        *floor = beside.or_else(|| ways.free_near(horse.at.xz(), 0.4)).unwrap_or(horse.at);
    }

    /// A called horse comes, and one that waits stands still.
    pub(super) fn come(&mut self, ways: &mut Ways, floor: Vec3, forward: Vec2, dt: f32) {
        if self.on {
            return;
        }
        let Some(horse) = &mut self.horse else { return };
        let to = floor.xz() - horse.at.xz();
        let far = to.length();
        if !horse.coming || far < BESIDE {
            horse.coming = false;
            horse.speed = 0.0;
            return;
        }
        ways.riding = true;
        horse.go(ways, to / far, (far * 0.9).clamp(1.6, TROT), dt);
        ways.riding = false;
        let nearer = far - floor.xz().distance(horse.at.xz());
        horse.stuck = if nearer > 0.4 * dt { (horse.stuck - dt).max(0.0) } else { horse.stuck + dt };
        if horse.stuck > 1.6 {
            // Something is in its way: it has found another one, behind the back of who called.
            horse.stuck = 0.0;
            if far > 7.0 && !self.set_down(ways, floor, forward, 4.5) && let Some(horse) = &mut self.horse {
                horse.coming = false;
            }
        }
    }

    /// Rides on for `dt` seconds: `wish` is where to, over the ground, and `back` steps backwards.
    pub(super) fn ride(&mut self, ways: &mut Ways, wish: Vec2, back: bool, fast: bool, dt: f32) {
        let Some(horse) = &mut self.horse else { return };
        // The upgrades of the stable count, though not in full: in the village it would be too fast to steer.
        let swift = 1.0 + (ways.near[0].1.cavalry_speed_percent() as f32 - 100.0) * 0.005;
        let most = match (wish != Vec2::ZERO, back) {
            (_, true) => -BACKWARDS,
            (false, _) => 0.0,
            _ => if fast { GALLOP * swift } else { TROT * swift },
        };
        ways.riding = true;
        horse.go(ways, wish, most, dt);
        // A house was built on the spot, or a gate fell shut.
        if most != 0.0 && horse.speed.abs() < 0.8 {
            horse.stuck += dt;
            if horse.stuck > 0.6 {
                horse.stuck = 0.0;
                if ways.held(horse.at) {
                    horse.at = ways.free_near(horse.at.xz(), 0.5).unwrap_or(horse.at);
                }
            }
        } else {
            horse.stuck = 0.0;
        }
        ways.riding = false;
    }
}

/// Where the eyes of the rider are, or the camera behind them, and which way it looks.
pub(super) fn view(close: &CloseCamera, horse: &Horse, ways: &Ways) -> Transform {
    let gaze = Quat::from_euler(EulerRot::YXZ, close.yaw, close.pitch, 0.0);
    let bob = crate::figure::seat_rises(horse.speed.abs(), horse.phase);
    let seat = horse.at - ahead(horse.yaw).extend(0.0).xzy() * SEAT_BACK;
    if !close.riding.outside {
        // who looks down bends over, past their own chest
        let down = ((-close.pitch - 0.2) / 0.8).clamp(0.0, 1.0);
        let over = (gaze * Vec3::NEG_Z).with_y(0.0).normalize_or_zero() * 0.24 * down * down * (3.0 - 2.0 * down);
        return Transform::from_translation(seat + over + Vec3::Y * (EYES + bob)).with_rotation(gaze);
    }
    let gaze = Quat::from_euler(EulerRot::YXZ, close.yaw, close.pitch.clamp(-1.2, 0.3) - 0.14, 0.0);
    let head = seat + Vec3::Y * 2.5;
    let clear = ways.clear_behind(head, head + gaze * Vec3::Z * BEHIND);
    let eye = head + gaze * Vec3::Z * (BEHIND * clear).max(1.2);
    let ground = crate::scene::drawn_walk_ground(ways.ground, ways.near[0].1, &ways.bridges, eye.xz() + ways.ground.origin());
    Transform::from_translation(eye.with_y(eye.y.max(ground + 0.5))).with_rotation(gaze)
}

/// The horse as a figure: with its rider when that is seen from outside.
fn figure(horse: &Horse, rider: bool, t: f32) -> Draw {
    let walks = horse.speed.abs() > 0.15;
    Draw {
        at: horse.at,
        yaw: horse.yaw,
        pose: if walks { Pose::Walk } else { Pose::Idle },
        phase: if walks { horse.phase } else { t },
        speed: horse.speed.abs(),
        look: Look {
            mounted: true,
            riderless: !rider,
            coat: COAT,
            ..super::body::me()
        },
        scale: 1.0,
        swing: None,
    }
}

/// A saddle with its reins held, or not: one of the two is shown.
#[derive(Component)]
pub(super) struct Saddle {
    held: bool,
}

/// Cloth or leather that lies over the back of a horse, so much over its coat: from `behind` to `before`, down to this
/// angle on either side.
fn over_back(hex: u32, [behind, before]: [f32; 2], down: f32, over: f32) -> Geo {
    const ALONG: usize = 8;
    const ROUND: usize = 18;
    let (mut at, mut normals, mut uvs, mut indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for i in 0..=ALONG {
        let z = behind + (before - behind) * i as f32 / ALONG as f32;
        for k in 0..=ROUND {
            let angle = down * (2.0 * k as f32 / ROUND as f32 - 1.0);
            let out = Vec3::new(angle.sin(), angle.cos(), 0.0);
            at.push((crate::beasts::horse_side(z, angle) + out * over).to_array());
            normals.push(Vec3::new(out.x / 0.29, out.y / 0.36, 0.0).normalize().to_array());
            uvs.push([k as f32 * 0.06, z]);
            if i < ALONG && k < ROUND {
                let first = (i * (ROUND + 1) + k) as u32;
                let next = first + ROUND as u32 + 1;
                indices.extend([first, next, first + 1, first + 1, next, next + 1]);
            }
        }
    }
    let colours = vec![[1.0; 4]; at.len()];
    Geo::from_parts(at, normals, uvs, colours, indices).tinted(hex)
}

/// The leather round the head of the horse: a band round the nose and one before the ears, joined over the cheeks.
fn bridle() -> Geo {
    let (head, mouth) = crate::beasts::horse_head();
    let along = (mouth - head).normalize();
    let up = along.cross(Vec3::X);
    let band = |back: f32, wide: f32, [low, high]: [f32; 2]| {
        let middle = mouth - along * back + up * (low + high) * 0.5;
        std::array::from_fn::<Vec3, 12, _>(|k| {
            let (sin, cos) = (k as f32 / 12.0 * TAU).sin_cos();
            middle + Vec3::X * sin * wide + up * cos * (high - low) * 0.5
        })
    };
    let nose = band(0.15, 0.076, [-0.052, 0.118]);
    let brow = band(0.42, 0.122, [-0.130, 0.178]);
    let mut all = Geo::default();
    for ring in [nose, brow] {
        for k in 0..12 {
            all = all.with(Geo::taper(ring[k], ring[(k + 1) % 12], 0.010, 0.010, LEATHER));
        }
    }
    for side in [1, -1] {
        let bit = BIT * Vec3::new(side as f32, 1.0, 1.0);
        let at = |ring: [Vec3; 12]| ring[(3 * side + 12) as usize % 12];
        all = all
            .with(Geo::taper(bit, at(nose), 0.010, 0.010, LEATHER))
            .with(Geo::taper(at(nose), at(brow), 0.010, 0.010, LEATHER))
            .with(Geo::sphere(0.022, 8, 6, IRON).scaled(Vec3::new(0.4, 1.0, 1.0)).moved(bit));
    }
    all
}

/// The saddle, its blanket and the reins, on a horse that stands at the origin. The reins are `held`, or lie over the
/// pommel.
fn saddle(held: bool) -> Geo {
    let boxed = |size: [f32; 3], hex, at: [f32; 3]| Geo::boxed(size.into(), hex, at.into());
    let knob = |size: [f32; 3], at: [f32; 3]| Geo::sphere(1.0, 12, 8, LEATHER).scaled(size.into()).moved(at.into());
    let mut all = bridle()
        .with(over_back(BLANKET, [-0.46, 0.40], 1.75, 0.012))
        .with(over_back(GOLD, [-0.49, -0.45], 1.76, 0.015))
        .with(over_back(GOLD, [0.39, 0.43], 1.76, 0.015))
        .with(over_back(LEATHER, [-0.27, 0.26], 1.30, 0.034))
        .with(knob([0.19, 0.10, 0.06], [0.0, 1.48, -0.27]))
        .with(knob([0.10, 0.10, 0.05], [0.0, 1.49, 0.25]));
    for side in [-1.0, 1.0] {
        // the strap, which hangs from under the seat, and the stirrup
        let foot = STIRRUP * Vec3::new(side, 1.0, 1.0);
        let (top, ring) = (Vec3::new(side * 0.32, 1.22, 0.08), foot + Vec3::Y * 0.13);
        all = all
            .with(Geo::taper(top, ring, 0.018, 0.014, LEATHER))
            .with(boxed([0.11, 0.015, 0.07], IRON, foot.to_array()))
            .with(Geo::taper(foot + Vec3::X * 0.055, ring, 0.008, 0.008, IRON))
            .with(Geo::taper(foot - Vec3::X * 0.055, ring, 0.008, 0.008, IRON));
        // the rein: from the hand to the bit it is taut, else it hangs down
        let from = if held { HAND * Vec3::new(side, 1.0, 1.0) } else { Vec3::new(side * 0.05, 1.56, 0.26) };
        let bit = BIT * Vec3::new(side, 1.0, 1.0);
        let slack = if held { 0.03 } else { 0.05 };
        let at = |k: usize| {
            let t = k as f32 / 6.0;
            let bow = 4.0 * t * (1.0 - t);
            from.lerp(bit, t) + Vec3::new(side * 0.105 * bow, -slack * bow, 0.0)
        };
        for k in 0..6 {
            all = all.with(Geo::taper(at(k), at(k + 1), 0.011, 0.011, LEATHER));
        }
    }
    all
}

/// Puts the horse among the figures of this frame, with its saddle on.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    mut commands: Commands,
    close: Res<CloseCamera>,
    time: Res<Time>,
    mut crowd: ResMut<Crowd>,
    mut saddles: Query<(&Saddle, &mut Transform, &mut Visibility)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut made: Local<bool>,
) {
    let Some(horse) = close.riding.horse.as_ref().filter(|_| close.active()) else {
        for (.., mut shown) in &mut saddles {
            shown.set_if_neq(Visibility::Hidden);
        }
        return;
    };
    let rider = close.riding.on && close.riding.outside;
    let draw = figure(horse, rider, time.elapsed_secs());
    crowd.people.push(draw);
    if close.riding.on && !rider {
        crowd.own = Some(super::body::seated(figure(horse, true, time.elapsed_secs())));
    }
    if !std::mem::replace(&mut *made, true) {
        let leather = materials.add(StandardMaterial {
            perceptual_roughness: 0.85,
            reflectance: 0.25,
            double_sided: true,
            cull_mode: None,
            ..default()
        });
        for held in [false, true] {
            commands.spawn((
                Saddle { held },
                Mesh3d(meshes.add(saddle(held).mesh())),
                MeshMaterial3d(leather.clone()),
                Transform::default(),
                Visibility::Hidden,
            ));
        }
    }
    for (saddle, mut place, mut shown) in &mut saddles {
        *place = crate::figure::horse_back(&draw);
        shown.set_if_neq(if saddle.held == close.riding.on { Visibility::Inherited } else { Visibility::Hidden });
    }
}

impl CloseCamera {
    /// How wide the view is, or will be as soon as the camera has come down or gone up.
    pub(crate) fn lens(&self, now: f32) -> f32 {
        self.glide.as_ref().map_or(now, |glide| glide.lens[1])
    }

    pub(crate) fn rides(&self) -> Option<&Horse> {
        self.riding.horse.as_ref().filter(|_| self.riding.on && self.view == View::Walk)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Obstacles, around, tests::village};
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    #[test]
    fn the_feet_of_a_rider_are_in_the_stirrups() {
        let draw = figure(&Horse::standing(Vec3::ZERO, 0.0), true, 0.0);
        let back = crate::figure::horse_back(&draw);
        for (foot, side) in crate::figure::rider_feet(&draw).into_iter().zip([1.0, -1.0]) {
            let stirrup = back.transform_point(STIRRUP * Vec3::new(side, 1.0, 1.0));
            assert!(foot.distance(stirrup) < 0.12, "{foot} is not in {stirrup}");
        }
    }

    fn stable_horse(ways: &mut Ways, at: Vec2) -> Horse {
        ways.riding = true;
        let spot = ways.free_near(at, 0.5).unwrap();
        ways.riding = false;
        Horse::standing(spot, 0.0)
    }

    #[test]
    fn without_a_stable_there_is_no_horse() {
        let (world, ground) = village();
        let mut obstacles = Obstacles::default();
        let mut ways = Ways::new(&ground, vec![(0, &world)], None, &mut obstacles);
        let mut riding = Riding::default();
        let mut floor = ways.free_near(Vec2::new(20.0, 0.0), 1.0).unwrap();
        let before = floor;
        assert_eq!(riding.mount(&mut ways, &mut floor, Vec2::X), Heard::Note(NO_STABLE));
        assert!(!riding.on && floor == before);
    }

    #[test]
    fn a_called_horse_comes_and_is_got_on_and_off() {
        let (world, ground) = village();
        let mut obstacles = Obstacles::default();
        let mut ways = Ways::new(&ground, vec![(0, &world)], None, &mut obstacles);
        let mut floor = ways.free_near(Vec2::new(26.0, 4.0), 1.0).unwrap();
        for (far, behind) in [(Vec2::new(26.0, -26.0), false), (Vec2::new(-26.0, 3.0), true)] {
            let horse = stable_horse(&mut ways, far);
            let mut riding = Riding { horse: Some(Horse { coming: true, ..horse }), ..default() };
            assert!(!riding.near(floor.xz()));
            let mut seconds = 0.0;
            while riding.horse.unwrap().coming && seconds < 40.0 {
                riding.come(&mut ways, floor, Vec2::X, DT);
                seconds += DT;
            }
            assert!(riding.near(floor.xz()), "past the hall: {behind}, after {seconds} s: {:?}", riding.horse);
            riding.on = true;
            riding.get_off(&mut ways, &mut floor);
            assert!(!riding.on && !ways.held(floor));
            assert!((0.8..3.5).contains(&floor.distance(riding.horse.unwrap().at)));
        }
    }

    #[test]
    fn a_gallop_ends_before_a_wall_and_a_house() {
        let (world, ground) = village();
        let mut obstacles = Obstacles::default();
        Ways::new(&ground, vec![(0, &world)], None, &mut obstacles);
        let wall = 34.0;
        obstacles.walls.wall(Vec2::new(wall, -40.0), Vec2::new(wall, 40.0), 0.5);
        let mut ways = Ways::new(&ground, vec![(0, &world)], None, &mut obstacles);
        let mut riding = Riding { horse: Some(stable_horse(&mut ways, Vec2::new(16.0, 14.0))), on: true, ..default() };
        let mut fastest = 0.0_f32;
        for _ in 0..420 {
            riding.ride(&mut ways, Vec2::X, false, true, DT);
            let horse = riding.horse.unwrap();
            fastest = fastest.max(horse.speed);
            assert!(horse.at.x < wall - 0.9, "through the wall: {horse:?}");
        }
        assert!(fastest > 7.0, "it did gallop: {fastest}");
        // and into the hall in the middle of the village
        for _ in 0..900 {
            let to = -riding.horse.unwrap().at.xz().normalize();
            riding.ride(&mut ways, to, false, true, DT);
            assert!(!ways.obstacles.houses.block(riding.horse.unwrap().at.xz(), 0.5));
        }
        // it can still turn round and leave
        let from = riding.horse.unwrap().at;
        for _ in 0..240 {
            riding.ride(&mut ways, from.xz().normalize(), false, false, DT);
        }
        assert!(riding.horse.unwrap().at.distance(from) > 8.0);
    }

    #[test]
    fn it_steps_back_and_halts() {
        let (world, ground) = village();
        let mut obstacles = Obstacles::default();
        let mut ways = Ways::new(&ground, vec![(0, &world)], None, &mut obstacles);
        let start = stable_horse(&mut ways, Vec2::new(24.0, 10.0));
        let mut riding = Riding { horse: Some(start), on: true, ..default() };
        for _ in 0..60 {
            riding.ride(&mut ways, Vec2::ZERO, true, false, DT);
        }
        let back = riding.horse.unwrap();
        assert!((back.at - start.at).xz().dot(ahead(start.yaw)) < -0.7);
        for _ in 0..30 {
            riding.ride(&mut ways, Vec2::ZERO, false, false, DT);
        }
        assert_eq!(riding.horse.unwrap().speed, 0.0);
    }

    #[test]
    fn a_horse_waits_beside_the_first_stable() {
        let bytes = include_bytes!("../../../game-core/src/testdata/army_stuck_at_castle.snap");
        let world = game_core::world_restore(bytes).unwrap();
        let origin = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
        let ground = crate::terrain::Ground::new(&world, origin);
        let mut obstacles = Obstacles::default();
        let mut ways = Ways::new(&ground, vec![(0, &world)], None, &mut obstacles);
        let mut riding = Riding::default();
        riding.look(&mut ways, 0.0);
        assert_eq!(riding.horse.is_some(), !stables(&world).is_empty());
        if let (Some(horse), Some(home)) = (riding.horse, riding.home) {
            assert!(horse.at.xz().distance(home - origin) < 25.0);
        }
    }

    #[test]
    fn every_way_round_is_the_short_one() {
        for from in around(8).map(|way| way.to_angle()) {
            for to in around(8).map(|way| way.to_angle() + TAU) {
                assert!(turn_between(from, to).abs() <= PI + 1e-4);
            }
        }
        assert!((turn_between(3.0, -3.0) - (TAU - 6.0)).abs() < 1e-4);
    }
}
