//! How animals move. A foot that is put down stays where it is until it is lifted, and the leg follows from that, so
//! no foot slides, whatever the animal does. How long its steps are, and when it walks, trots or gallops, follows from
//! its size and its speed (Alexander and Jayes, 1983): animals of any size move alike at the same v²/gh.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use super::kinds::{Bones, CHEST, EARS, HEAD, JOINTS, Kind, LEGS, Leg, NAPE, NECK, RUMP, TAIL, TIP, TRUNK};

const GRAVITY: f32 = 9.81;

/// What an animal is doing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Mood {
    /// It stands or walks and looks about.
    Calm,
    /// With its mouth at the ground; a hen pecks.
    Grazes,
    Afraid,
    /// Glad to see somebody: its tail goes.
    Glad,
    /// How far a dog or a cat has sat down.
    Sits(f32),
    /// How long it has been dead, and to which side it fell.
    Dead(f32, f32),
}

/// Where an animal is and what it does there. Its speed is what it covers, in metres a second.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Moment {
    pub at: Vec3,
    pub yaw: f32,
    pub speed: f32,
    /// How large it is for its kind.
    pub size: f32,
    pub mood: Mood,
    /// A number of its own, so that no two do the same at once.
    pub seed: f32,
    /// Somebody sits on it: how far it is in its stride, in strides. Its back then moves as `back` says.
    pub ridden: Option<f32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Gait {
    Walk,
    Trot,
    Gallop,
}

#[derive(Clone, Copy, Debug, Default)]
struct Foot {
    /// Where it stands, or came from, on the map.
    at: Vec3,
    /// How far it is on its way to the next place, from nothing to one; one when it stands.
    way: f32,
    /// How high the ground is where it is going.
    ground: f32,
    /// How long it has stood, in parts of the time that it stands.
    stood: f32,
    /// Where it is now.
    now: Vec3,
}

/// The way an animal moves its body, which goes on from one picture to the next.
#[derive(Clone, Debug)]
pub(crate) struct Walker {
    /// How far it is in its stride, in strides.
    stride: f32,
    /// When somebody rides it: how many strides a second it takes, how fast it goes, and how fast they say.
    rate: f32,
    went: f32,
    said: f32,
    held: bool,
    gait: Gait,
    /// When in the stride each foot comes down.
    beats: [f32; 4],
    feet: [Foot; 4],
    last: Option<Moment>,
    clock: f32,
    /// How far its head is down, up, turned aside, and how far it sits.
    low: f32,
    high: f32,
    aside: f32,
    sits: f32,
    /// How much the ground rises before it.
    slope: f32,
    /// How fast it turns.
    turns: f32,
    /// How far it bows to reach the grass, and sinks so that its feet reach the ground.
    bow: f32,
    sinks: f32,
    /// How much longer its neck is as it reaches for the grass.
    long: f32,
}

/// How long a stride is at this speed, for legs as long as `height`.
pub(crate) fn stride(height: f32, speed: f32) -> f32 {
    let quick = speed * speed / (GRAVITY * height);
    (2.4 * height * quick.powf(0.34)).max(height * 0.55)
}

/// Which gait an animal takes, that now has this one.
pub(crate) fn gait(height: f32, speed: f32, now: Gait) -> Gait {
    let quick = speed * speed / (GRAVITY * height);
    let (trot, gallop) = match now {
        Gait::Walk => (0.60, 3.2),
        Gait::Trot => (0.42, 3.2),
        Gait::Gallop => (0.42, 2.3),
    };
    if quick > gallop {
        Gait::Gallop
    } else if quick > trot {
        Gait::Trot
    } else {
        Gait::Walk
    }
}

/// When each foot comes down, in strides: front left, front right, hind left, hind right.
fn beats(kind: Kind, gait: Gait) -> [f32; 4] {
    match (kind, gait) {
        // (it hops: the hind feet together, then one front foot after the other)
        (Kind::Rabbit, _) => [0.42, 0.50, 0.0, 0.03],
        (Kind::Chicken, _) => [0.0, 0.0, 0.0, 0.5],
        // each hind foot comes down just before the front foot on its side
        (_, Gait::Walk) => [0.25, 0.75, 0.0, 0.5],
        // two by two, crosswise
        (_, Gait::Trot) => [0.5, 0.0, 0.0, 0.5],
        // horses and cattle: left, right, left, right; the others go round
        (Kind::Horse | Kind::Cow, Gait::Gallop) => [0.38, 0.50, 0.0, 0.12],
        (_, Gait::Gallop) => [0.56, 0.46, 0.0, 0.10],
    }
}

/// How much an animal walks, trots and gallops at this speed: one passes into the next.
fn mix(height: f32, speed: f32) -> [f32; 3] {
    let quick = speed * speed / (GRAVITY * height);
    let moves = (speed / (0.35 * height.sqrt())).min(1.0);
    let (trot, gallop) = (smooth((quick - 0.42) / 0.23), smooth((quick - 2.4) / 0.9));
    [1.0 - trot, trot * (1.0 - gallop), gallop].map(|much| much * moves)
}

/// For how much of a stride this long a foot stands: no farther than the leg can reach.
fn stands(kind: Kind, height: f32, speed: f32, long: f32) -> f32 {
    let quick = (speed * speed / (GRAVITY * height)).max(0.02);
    let most = match kind {
        Kind::Chicken => 1.1,
        Kind::Rabbit => 1.3,
        _ => 0.92,
    };
    (0.52 * quick.powf(-0.14)).clamp(0.2, 0.72).min(most * height / long)
}

/// How high the trunk goes with the steps, and how far the nose goes up.
fn sway(kind: Kind, height: f32, speed: f32, strides: f32) -> (f32, f32) {
    let [walk, trot, gallop] = mix(height, speed);
    let beat = strides * TAU;
    match kind {
        Kind::Rabbit => {
            let much = walk + trot + gallop;
            let up = height * much * (0.27 + 0.16 * (beat - 0.86 * TAU).cos()) * (0.55 + 0.45 * gallop);
            (up, much * 0.20 * (beat - 0.12 * TAU).cos())
        }
        Kind::Chicken => (height * (walk + trot + gallop) * 0.05 * (2.0 * beat).cos(), -0.10 * (trot + gallop)),
        _ => {
            let stood = stands(kind, height, speed, stride(height, speed)) * PI;
            let up = 0.010 * walk * (2.0 * beat + 0.8).sin() - trot * (0.012 + 0.028 * (2.0 * (beat - stood)).cos())
                + gallop * (0.052 * (beat - 0.9 * TAU).cos() - 0.03);
            (height * up, 0.012 * walk * (2.0 * beat).sin() + gallop * 0.085 * (beat - 0.15 * TAU).cos())
        }
    }
}

/// How the back of an animal moves that somebody rides, or that is far away: where a place on it is, seen from where
/// the animal stands.
pub(crate) fn back(kind: Kind, bones: &Bones, speed: f32, strides: f32) -> Transform {
    let (up, nose_up) = sway(kind, bones.height, speed, strides);
    let middle = bones.joints[TRUNK];
    let turn = turn(-nose_up);
    Transform { translation: middle + Vec3::Y * up - turn * middle, rotation: turn, ..Transform::IDENTITY }
}

/// An animal far away, in a few pieces: its trunk, how its neck turns, and its legs.
pub(crate) fn afar(kind: Kind, bones: &Bones, now: &Moment, strides: f32, clock: f32) -> (Transform, Quat, [Quat; 4]) {
    let height = bones.height;
    let speed = now.speed / now.size;
    if let Mood::Dead(since, side) = now.mood {
        let falls = smooth(since / 0.75).powf(1.6);
        let place = Transform {
            translation: Vec3::Y * (bones.fore.at[0].x + 0.10 * height) * falls,
            rotation: Quat::from_rotation_z(falls * PI * 0.5 * side),
            ..Transform::IDENTITY
        };
        let legs = [-0.30, -0.46, 0.40, 0.22].map(|swing| turn(swing * if kind == Kind::Chicken { 0.0 } else { falls }));
        return (place, turn(0.5 * falls), legs);
    }
    if let Mood::Sits(much) = now.mood {
        // its shoulders stay over its front feet
        let shoulder = Vec3::new(0.0, bones.fore.at[0].y, bones.fore.at[0].z);
        let lean = turn(-0.74 * much);
        let place = Transform { translation: shoulder - lean * shoulder, rotation: lean, ..Transform::IDENTITY };
        return (place, turn(0.6 * much), [0.74 * much, 0.74 * much, -0.75 * much, -0.75 * much].map(turn));
    }
    let long = stride(height, speed);
    let stands = stands(kind, height, speed, long);
    let kind_of = gait(height, speed, Gait::Trot);
    let moves = (speed / (0.35 * height.sqrt())).min(1.0);
    let legs = beats(kind, kind_of).map(|beat| {
        let phase = (strides - beat).rem_euclid(1.0);
        let along = if phase < stands { 0.5 - phase / stands } else { smooth((phase - stands) / (1.0 - stands)) - 0.5 };
        turn(-(along * stands * long / height * moves).atan())
    });
    // the mouth at the grass, now and then up
    let grazes = now.mood == Mood::Grazes && (clock * 0.21).sin() + 0.5 * (clock * 0.083).sin() > -0.85;
    let neck = if grazes {
        let reaches = bones.mouth - bones.joints[NECK];
        let rises = reaches.y.atan2(reaches.z);
        rises + (bones.joints[NECK].y / reaches.length()).min(0.93).asin()
    } else {
        0.0
    };
    (back(kind, bones, speed, strides), turn(neck), legs)
}

/// How a dead animal hangs in the air: its legs stiff, or drawn up, and its head down.
pub(crate) fn limp(kind: Kind, bones: &Bones, drawn_up: bool) -> [Transform; JOINTS] {
    let trunk = Bone { to: bones.joints[TRUNK], turn: Quat::IDENTITY, from: bones.joints[TRUNK] };
    let hangs = if drawn_up { 0.0 } else { 0.45 };
    let aside = Quat::from_rotation_y(0.5 * hangs);
    let neck = trunk.next(bones.joints[NECK], aside * turn(hangs));
    let nape = neck.next(bones.joints[NAPE], aside * turn(hangs * 0.8));
    let head = nape.next(bones.joints[HEAD], aside * turn(hangs * 0.4));
    let mut all = [Transform::IDENTITY; JOINTS];
    for (joint, bone) in [(NECK, neck), (NAPE, nape), (HEAD, head)] {
        all[joint] = bone.placed();
    }
    for (joint, on) in [
        (TRUNK, trunk),
        (CHEST, trunk),
        (RUMP, trunk),
        (TAIL, trunk),
        (TIP, trunk),
        (EARS, head),
        (EARS + 1, head),
    ] {
        all[joint] = on.next(bones.joints[joint], Quat::IDENTITY).placed();
    }
    for k in 0..4 {
        let leg = bones.leg(k);
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        let ahead = if k < 2 { -1.0 } else { 1.0 };
        let wing = kind == Kind::Chicken && k < 2;
        let (swing, fold) = match (wing, drawn_up) {
            (true, _) => (0.0, 0.0),
            (_, true) => (0.35 * ahead, 0.75),
            (_, false) => (ahead * (0.36 + 0.10 * (k % 3) as f32), 0.12),
        };
        let out = Quat::from_rotation_z(side * if wing { 0.5 } else { 0.10 + 0.04 * k as f32 });
        let upper = trunk.next(leg.at[0], out * turn(swing));
        let lower = upper.next(leg.at[1], turn(leg.folds[0] * fold));
        let shin = lower.next(leg.at[2], turn(leg.folds[1] * fold));
        let hoof = shin.next(leg.at[3], turn(0.4));
        for (i, bone) in [upper, lower, shin, hoof].into_iter().enumerate() {
            all[LEGS + k * 4 + i] = bone.placed();
        }
    }
    all
}

/// How far a back bends as the animal gallops.
fn supple(kind: Kind) -> f32 {
    match kind {
        Kind::Wolf | Kind::Dog | Kind::Cat => 0.26,
        Kind::Rabbit => 0.30,
        Kind::Deer => 0.17,
        Kind::Sheep | Kind::Boar | Kind::Pig => 0.12,
        Kind::Horse | Kind::Cow => 0.07,
        Kind::Chicken => 0.0,
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn wrap(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

fn turn(x: f32) -> Quat {
    Quat::from_rotation_x(x)
}

/// A joint's place and turn: what was at `from` when the animal was made is at `to` now.
#[derive(Clone, Copy)]
struct Bone {
    to: Vec3,
    turn: Quat,
    from: Vec3,
}

impl Bone {
    fn carries(&self, p: Vec3) -> Vec3 {
        self.to + self.turn * (p - self.from)
    }

    /// A bone that hangs on this one.
    fn next(&self, from: Vec3, turn: Quat) -> Bone {
        Bone { to: self.carries(from), turn: self.turn * turn, from }
    }

    fn placed(&self) -> Transform {
        Transform { translation: self.to, rotation: self.turn, ..Transform::IDENTITY }
    }
}

impl Default for Walker {
    fn default() -> Self {
        Self {
            stride: 0.0,
            rate: 0.0,
            went: 0.0,
            said: 0.0,
            held: false,
            gait: Gait::Walk,
            beats: [0.25, 0.75, 0.0, 0.5],
            feet: [Foot::default(); 4],
            last: None,
            clock: 0.0,
            low: 0.0,
            high: 0.0,
            aside: 0.0,
            sits: 0.0,
            slope: 0.0,
            turns: 0.0,
            bow: 0.0,
            long: 0.0,
            sinks: 0.0,
        }
    }
}

/// How a leg lies when its ankle is there, counted from its top.
fn reach(leg: &Leg, to: Vec3) -> (Quat, f32, f32) {
    // the more it folds, the shorter it is
    let far = to.length_squared();
    let (mut low, mut high) = (leg.straight[0], leg.drawn[0]);
    for _ in 0..11 {
        let middle = (low + high) * 0.5;
        if leg.folded(middle).0.length_squared() > far { low = middle } else { high = middle }
    }
    let (now, first, second) = leg.folded((low + high) * 0.5);
    (Quat::from_rotation_arc(now.normalize_or(Vec3::NEG_Y), to.normalize_or(Vec3::NEG_Y)), first, second)
}

impl Walker {
    /// The next moment of its life, `dt` later: where all joints are, seen from the animal.
    pub(crate) fn go(
        &mut self,
        kind: Kind,
        bones: &Bones,
        now: Moment,
        dt: f32,
        ground: &dyn Fn(Vec2) -> Option<f32>,
    ) -> [Transform; JOINTS] {
        let mut now = now;
        self.held = now.ridden.is_some();
        if let (Some(phase), true) = (now.ridden, dt > 0.0) {
            // (its steps go with those of who moves it)
            let step = self.last.map_or(0.0, |last| now.at.xz().distance(last.at.xz()));
            let strides = (phase - self.stride).rem_euclid(1.0).min(0.5);
            let soon = 1.0 - (-dt * 9.0_f32).exp();
            let far = step > bones.height * 2.0;
            self.went += (if far { now.speed } else { step / dt } - self.went) * soon;
            self.rate += (strides / dt - self.rate) * soon;
            self.said = now.speed;
            if now.speed < 0.05 {
                // (it stands: what its rider counts now is something else)
                (now.ridden, self.rate, self.went) = (Some(self.stride), 0.0, 0.0);
            }
            now.speed = self.went;
        }
        let fresh = self.last.is_none_or(|last| {
            last.at.xz().distance(now.at.xz()) > (now.speed.max(last.speed) * dt * 3.0).max(bones.height * now.size)
        });
        let last = if fresh { now } else { self.last.unwrap_or(now) };
        self.last = Some(now);
        self.clock += dt;
        if let Mood::Dead(since, side) = now.mood {
            return fallen(kind, bones, since, side);
        }
        self.pace(kind, bones, &now, &last, dt, fresh);
        self.step(kind, bones, &now, dt, fresh, ground);
        self.posture(kind, bones, &now, dt, fresh)
    }

    fn pace(&mut self, kind: Kind, bones: &Bones, now: &Moment, last: &Moment, dt: f32, fresh: bool) {
        let speed = now.speed / now.size;
        self.gait = gait(bones.height, speed, self.gait);
        let soon = if fresh { 1.0 } else { 1.0 - (-dt * 5.0_f32).exp() };
        for (beat, wanted) in self.beats.iter_mut().zip(beats(kind, self.gait)) {
            *beat += ((wanted - *beat + 0.5).rem_euclid(1.0) - 0.5) * soon;
        }
        match now.ridden {
            Some(phase) => self.stride = phase,
            None => self.stride += speed * dt / stride(bones.height, speed),
        }
        let turns = if dt > 0.0 { wrap(now.yaw - last.yaw) / dt } else { 0.0 };
        self.turns += (turns.clamp(-6.0, 6.0) - self.turns) * (1.0 - (-dt * 10.0_f32).exp());
    }

    /// How long its strides are now.
    fn long(&self, height: f32, now: &Moment) -> f32 {
        let speed = now.speed / now.size;
        let usual = stride(height, speed);
        if now.ridden.is_some() && self.rate > 0.1 { (speed / self.rate).clamp(usual * 0.4, usual * 2.0) } else { usual }
    }

    fn step(
        &mut self,
        kind: Kind,
        bones: &Bones,
        now: &Moment,
        dt: f32,
        fresh: bool,
        ground: &dyn Fn(Vec2) -> Option<f32>,
    ) {
        let height = bones.height;
        let speed = now.speed / now.size;
        let long = self.long(height, now);
        let stands = stands(kind, height, speed, long);
        let goes = speed > 0.06;
        let (ahead, aside) = (Vec2::new(now.yaw.sin(), now.yaw.cos()), Vec2::new(now.yaw.cos(), -now.yaw.sin()));
        let feet = if kind == Kind::Chicken { 2..4 } else { 0..4 };
        let up: Vec<bool> = self.feet.iter().map(|foot| foot.way < 1.0).collect();
        for k in feet {
            let mut place = bones.leg(k).at[4];
            // who sits has the hind feet under the belly
            if k >= 2 {
                place.z += self.sits * height * 0.36;
                place.x *= 1.0 + self.sits * 0.35;
            }
            // who grazes stands with one front foot before the other
            if k < 2 && !goes {
                place.z += self.low * height * if k == 0 { 0.26 } else { -0.10 };
            }
            let rest = now.at.xz() + (ahead * place.z + aside * place.x) * now.size;
            let phase = (self.stride - self.beats[k]).rem_euclid(1.0);
            let foot = &mut self.feet[k];
            let lost = foot.at.xz().distance(rest) > (stands * long + height) * now.size;
            if fresh || lost {
                // it begins where it would be in its stride
                let back = if goes { stands * long * (0.5 - (phase / stands).min(1.0)) } else { 0.0 };
                let at = rest + ahead * back * now.size;
                let y = ground(at).unwrap_or(now.at.y);
                *foot = Foot { at: at.extend(y).xzy(), way: 1.0, ground: y, stood: 0.0, now: at.extend(y).xzy() };
            }
            let stood_well = foot.way >= 1.0;
            let far_off = foot.at.xz().distance(rest) / (height * now.size);
            let lifts = if goes {
                phase > stands
            } else {
                // it stands: a foot that is out of place goes back, never two on one side
                far_off > 0.10 && !up[k ^ 1] && !up[k ^ 2]
            };
            if stood_well && lifts {
                foot.way = 0.0;
                foot.stood = 0.0;
            }
            if foot.way < 1.0 {
                // how long it still takes, and where the body will be when the foot comes down
                let left = if !goes {
                    (1.0 - foot.way) * 0.34 * height.sqrt()
                } else if phase > stands {
                    (1.0 - phase) * long / speed
                } else {
                    // (it is late)
                    (1.0 - foot.way) * 0.25 * (1.0 - stands) * long / speed
                };
                foot.way = if left <= dt * 0.5 { 1.0 } else { foot.way + (1.0 - foot.way) * dt / (left + dt) };
                let yaw = now.yaw + self.turns * left;
                let half = now.yaw + self.turns * left * 0.5;
                let (then, there) = (Vec2::new(yaw.sin(), yaw.cos()), Vec2::new(yaw.cos(), -yaw.sin()));
                let on = if goes { stands * long * 0.5 } else { 0.0 };
                let body = now.at.xz() + Vec2::new(half.sin(), half.cos()) * now.speed * left;
                let to = body + (then * (place.z + on) + there * place.x) * now.size;
                foot.ground = ground(to).unwrap_or(now.at.y);
                let t = smooth(foot.way);
                let [walk, trot, gallop] = mix(height, speed);
                let mut lift = if goes { 0.10 * walk + 0.17 * trot + 0.24 * gallop } else { 0.07 } * height;
                if kind == Kind::Rabbit {
                    lift *= 1.5;
                }
                let high = (foot.way.powf(0.8) * PI).sin().max(0.0) * lift * now.size;
                let at = foot.at.xz().lerp(to, t);
                let y = foot.at.y + (foot.ground - foot.at.y) * t + high;
                foot.now = Vec3::new(at.x, y, at.y);
                if foot.way >= 1.0 {
                    foot.at = Vec3::new(to.x, foot.ground, to.y);
                    foot.now = foot.at;
                }
            } else {
                foot.now = foot.at;
                foot.stood = if goes { (phase / stands).min(1.0) } else { 0.0 };
            }
        }
    }

    fn posture(&mut self, kind: Kind, bones: &Bones, now: &Moment, dt: f32, fresh: bool) -> [Transform; JOINTS] {
        let height = bones.height;
        let speed = now.speed / now.size;
        let moves = (speed / (0.35 * height.sqrt())).min(1.0);
        let [walk, trot, gallop] = mix(height, speed);
        let beat = self.stride * TAU;
        let bird = kind == Kind::Chicken;
        let hops = kind == Kind::Rabbit;
        let ease = |rate: f32| if fresh { 1.0 } else { 1.0 - (-dt * rate).exp() };
        let clock = self.clock + now.seed * 7.3;

        // what it does with its head, and whether it sits
        let grazes = now.mood == Mood::Grazes;
        let low = if !grazes {
            0.0
        } else if bird {
            // two or three pecks, and then it looks up
            let peck = (clock * 1.1).sin() + 0.4 * (clock * 0.37).sin();
            if peck > 0.0 { smooth((clock * 11.0).sin() * 1.6 + 0.6) } else { 0.0 }
        } else {
            // now and then it looks up
            if (clock * 0.21).sin() + 0.5 * (clock * 0.083).sin() > -0.85 { 1.0 } else { 0.0 }
        };
        self.low += (low - self.low) * ease(if bird { 22.0 } else { 2.2 });
        let high = if now.mood == Mood::Afraid { 1.0 } else { 0.0 };
        self.high += (high - self.high) * ease(6.0);
        let look = (clock * 0.31).sin() + 0.6 * (clock * 0.17 + 2.0).sin();
        let aside = if moves > 0.3 { (self.turns * 0.18).clamp(-0.5, 0.5) } else { look * 0.42 * (1.0 - 0.75 * self.low) };
        self.aside += (aside - self.aside) * ease(if bird { 14.0 } else { 3.0 });
        let sits = if let Mood::Sits(much) = now.mood { much } else { 0.0 };
        self.sits += (sits - self.sits) * ease(4.0);

        // the ground below it: how high at its front feet, and at its hind feet
        let height_at = |pair: [usize; 2]| {
            pair.map(|k| {
                let foot = &self.feet[k];
                foot.at.y + (foot.ground - foot.at.y) * if foot.way < 1.0 { foot.way } else { 1.0 }
            })
            .iter()
            .sum::<f32>()
                * 0.5
        };
        let (fore, hind) = if bird { (height_at([2, 3]), height_at([2, 3])) } else { (height_at([0, 1]), height_at([2, 3])) };
        let apart = (bones.fore.at[4].z - bones.hind.at[4].z) * now.size;
        let slope = if bird || now.ridden.is_some() { 0.0 } else { ((fore - hind) / apart).clamp(-0.7, 0.7).atan() };
        self.slope += (slope - self.slope) * ease(9.0);
        let raised = ((fore + hind) * 0.5 - now.at.y) / now.size;

        // the trunk goes up and down with the steps
        let (up, nose_up) = sway(kind, height, if now.ridden.is_some() { self.said / now.size } else { speed }, self.stride);
        let bends = if hops {
            supple(kind) * (walk + trot + gallop) * (beat - 0.93 * TAU).cos()
        } else {
            supple(kind) * gallop * (beat - 0.95 * TAU).cos()
        };
        let mut roll = 0.022 * walk * beat.sin();
        if !hops && !bird {
            roll += (-self.turns * speed / GRAVITY * 0.5).clamp(-0.22, 0.22);
        }
        let sway = height * 0.014 * walk * beat.cos() * if bird { 3.0 } else { 1.0 };
        let mut trunk = Bone {
            to: bones.joints[TRUNK] + Vec3::new(sway, up + raised, 0.0),
            turn: turn(-(nose_up + self.slope)) * Quat::from_rotation_z(roll),
            from: bones.joints[TRUNK],
        };
        if now.ridden.is_some() {
            // it goes under who sits on it
            trunk.to = bones.joints[TRUNK] + Vec3::Y * up;
            trunk.turn = turn(-nose_up);
        }
        if self.bow > 0.001 {
            // the shoulders go down between the front legs, the hips stay
            let hip = Vec3::new(0.0, bones.hind.at[0].y, bones.hind.at[0].z);
            let before = trunk.carries(hip);
            trunk.turn *= turn(self.bow);
            trunk.to += before - trunk.carries(hip);
        }
        if self.sits > 0.001 {
            // the shoulders stay over the front feet, the rump goes down
            let shoulder = Vec3::new(0.0, bones.fore.at[0].y, bones.fore.at[0].z);
            let lean = turn(-0.74 * self.sits);
            trunk.to += shoulder - (trunk.from + lean * (shoulder - trunk.from));
            trunk.to += Vec3::new(0.0, if kind == Kind::Cat { 0.05 } else { -0.02 }, -0.10) * height * self.sits;
            trunk.turn *= lean;
        }
        let mut chest = trunk.next(bones.joints[CHEST], turn(bends * 0.8 + 0.05 * self.low));
        let mut rump = trunk.next(bones.joints[RUMP], turn(-bends));
        // no farther from the ground than its legs are long
        let (mut short, mut tall) = (0.0_f32, 0.0_f32);
        for k in if bird { 2..4 } else { 0..4 } {
            let foot = &self.feet[k];
            if foot.way < 1.0 {
                continue;
            }
            let leg = bones.leg(k);
            let top = if k < 2 { &chest } else { &rump }.carries(leg.at[0]);
            let place = Quat::from_rotation_y(-now.yaw) * (foot.now - now.at) / now.size;
            let ankle = place + (leg.at[3] - leg.at[4]);
            let most = leg.straight[1] * 0.995;
            let along = (top - ankle) * Vec3::new(1.0, 0.0, 1.0);
            let high = top.y - ankle.y;
            short = short.max(high - (most * most - along.length_squared()).max(0.0).sqrt());
            // nor nearer than they are when they are drawn up
            tall = tall.max((leg.drawn[1].powi(2) - along.length_squared()).max(0.0).sqrt() * 1.01 - high);
        }
        let short = if tall > 0.0 && short <= 0.0 { -tall.min(0.3 * height) } else { short.min(0.22 * height) };
        let short = if now.ridden.is_some() { 0.0 } else { short };
        self.sinks += (0.0 - self.sinks) * ease(7.0);
        self.sinks = if short >= 0.0 { self.sinks.max(short) } else { self.sinks.min(short) };
        for bone in [&mut trunk, &mut chest, &mut rump] {
            bone.to.y -= self.sinks;
        }

        // neck and head
        let mut all = [Transform::IDENTITY; JOINTS];
        let (neck, nape, head) = self.neck(kind, bones, &chest, [walk, trot, gallop], beat, clock);
        // it bows until its mouth is at the grass
        let mouth = head.carries(bones.mouth);
        let above = (mouth.y - mouth.z * self.slope.tan()) / height - 0.015;
        let wants = |now: f32, most: f32| if self.low > 0.5 { (now + above).clamp(0.0, most) } else { 0.0 };
        let (long, bow) = (wants(self.long, 0.50), if self.long > 0.45 { wants(self.bow, 0.20) } else { self.bow * 0.9 });
        if bird {
            // (it tips forward to peck)
            (self.long, self.bow) = (0.40 * self.low, 0.55 * self.low);
        } else {
            self.long += (long - self.long) * ease(6.0);
            self.bow += (bow - self.bow) * ease(4.0);
        }
        for (joint, bone) in [(TRUNK, trunk), (CHEST, chest), (RUMP, rump), (NECK, neck), (NAPE, nape), (HEAD, head)] {
            all[joint] = bone.placed();
        }
        for side in 0..2 {
            // an ear turns now and then, and lies back in a fright
            let mine = clock * 1.3 + side as f32 * 2.7;
            let flick = ((mine.sin() - 0.93).max(0.0) * 14.0) * (clock * 19.0).sin();
            let sign = if side == 0 { 1.0 } else { -1.0 };
            let turned = Quat::from_rotation_y(sign * 0.35 * flick) * turn(-0.55 * self.high * gallop.max(0.35) - 0.2 * flick.abs());
            all[EARS + side] = head.next(bones.joints[EARS + side], turned).placed();
        }
        self.tail(kind, bones, &rump, now, [walk, trot, gallop], beat, clock, &mut all);
        self.legs(kind, bones, now, &chest, &rump, clock, &mut all);
        all
    }

    fn neck(
        &self,
        kind: Kind,
        bones: &Bones,
        chest: &Bone,
        [walk, trot, gallop]: [f32; 3],
        beat: f32,
        clock: f32,
    ) -> (Bone, Bone, Bone) {
        let bird = kind == Kind::Chicken;
        // (down is above zero)
        let nod = 0.055 * walk * (2.0 * beat + 0.4).sin() + 0.02 * trot * (2.0 * beat).sin();
        let mut down = nod + gallop * (0.16 + 0.10 * (beat - 0.62 * TAU).cos()) - 0.16 * self.high * (1.0 - gallop);
        let mut head_down = -down * 0.6 - 0.10 * self.high;
        if self.held {
            // its rider has the reins
            (down, head_down) = (nod * 0.3, 0.0);
        }
        // level again when the trunk is not
        down += self.slope * 0.5 + self.sits * 0.48;
        head_down += self.slope * 0.3 + self.sits * 0.26;
        if bird {
            // the head stays where it is while the body goes on, and then catches up
            let step = (self.stride * 2.0).rem_euclid(1.0);
            let back = if step < 0.62 { 1.0 - 2.0 * step / 0.62 } else { -1.0 + 2.0 * smooth((step - 0.62) / 0.38) };
            let much = 0.30 * (walk + trot + gallop).min(1.0);
            (down, head_down) = (down + back * much, head_down - back * much);
        }
        // (a neck that reaches for the grass is a little longer)
        let (long, share) = (self.long, 0.55 + 0.25 * smooth(self.low));
        let bend = |down: f32, head_down: f32, aside: f32| {
            let sideways = Quat::from_rotation_y(aside * 0.4);
            let neck = chest.next(bones.joints[NECK], sideways * turn(down * share));
            let mut nape = neck.next(bones.joints[NAPE], sideways * turn(down * (1.0 - share)));
            nape.to += (nape.to - neck.to) * long;
            let mut head = nape.next(bones.joints[HEAD], Quat::from_rotation_y(aside * 0.45) * turn(head_down));
            head.to += (head.to - nape.to) * long;
            (neck, nape, head)
        };
        if self.low < 0.004 || self.held {
            return bend(down, head_down, if self.held { 0.0 } else { self.aside });
        }
        // how far the neck has to go down for the mouth to be at the grass, the face nearly upright
        let snout = bones.mouth - bones.joints[HEAD];
        let hangs = (-snout.y).atan2(snout.z);
        let face = if bird { 1.50 } else { 1.15 };
        let grass = 0.012 * bones.height;
        let nibbles = if bird { 0.0 } else { 0.05 * (clock * 5.5).sin() + 0.03 * (clock * 2.1).sin() };
        let tilt = chest.turn.to_euler(EulerRot::YXZ).1;
        // (the neck hangs steeply at most, it does not curl under the chest)
        let rises = bones.joints[HEAD] - bones.joints[NECK];
        let (mut from, mut to) = (0.0, rises.y.atan2(rises.z) + if bird { 1.4 } else { 1.42 } - tilt);
        for _ in 0..9 {
            let middle = (from + to) * 0.5;
            let (_, _, head) = bend(middle, face - hangs - middle - tilt, 0.0);
            let mouth = head.carries(bones.mouth);
            if mouth.y > grass + mouth.z * self.slope.tan() { from = middle } else { to = middle }
        }
        let least = (from + to) * 0.5;
        let much = smooth(self.low);
        let deep = least - 0.04 * nibbles.max(0.0);
        bend(
            down + (deep - down) * much,
            head_down + (face - hangs - least - tilt + nibbles - head_down) * much,
            self.aside,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn tail(
        &self,
        kind: Kind,
        bones: &Bones,
        rump: &Bone,
        now: &Moment,
        [walk, trot, gallop]: [f32; 3],
        beat: f32,
        clock: f32,
        all: &mut [Transform; JOINTS],
    ) {
        // (up is above zero)
        let (mut tip, mut tip_up) = (0.0, 0.0);
        let (up, side);
        match kind {
            Kind::Cow | Kind::Horse => {
                // at the flies, now and then
                let flies = smooth(((clock * 0.6).sin() + 0.4 * (clock * 0.23).sin() - 0.2) * 2.0) * (1.0 - gallop);
                side = 0.42 * flies * (clock * 3.4).sin();
                tip = 0.6 * flies * (clock * 3.4 - 1.0).sin();
                up = 0.12 * trot + gallop * (0.75 + 0.10 * beat.sin());
            }
            Kind::Dog => {
                let wag = if now.mood == Mood::Glad { 1.0 } else { 0.25 };
                side = 0.55 * wag * (clock * if wag > 0.5 { 15.0 } else { 4.0 }).sin();
                tip = side * 0.8;
                up = -0.5 * gallop;
            }
            Kind::Cat => {
                side = 0.22 * (clock * 1.3).sin();
                tip = 0.5 * (clock * 1.3 - 1.2).sin();
                up = -0.75 * gallop + 0.42 * self.sits;
                // (it lies round its feet)
                tip_up = -1.25 * self.sits;
                tip += 0.9 * self.sits;
            }
            Kind::Wolf => {
                side = 0.10 * (walk + trot) * beat.sin();
                tip = side;
                up = 0.10 * trot + 0.75 * gallop;
            }
            Kind::Deer | Kind::Sheep | Kind::Rabbit | Kind::Pig | Kind::Boar => {
                let flick = smooth((clock * 0.9).sin() * 6.0 - 4.6);
                side = 0.5 * flick * (clock * 22.0).sin();
                up = if matches!(kind, Kind::Deer | Kind::Boar) { 1.0 * self.high } else { 0.0 };
            }
            Kind::Chicken => {
                up = 0.10 * (clock * 0.7).sin();
                side = 0.06 * (walk + trot) * beat.sin();
            }
        }
        let tail = rump.next(bones.joints[TAIL], Quat::from_rotation_y(side) * turn(up));
        all[TAIL] = tail.placed();
        all[TIP] = tail.next(bones.joints[TIP], Quat::from_rotation_y(tip) * turn(up * 0.3 + tip_up)).placed();
    }

    #[allow(clippy::too_many_arguments)]
    fn legs(
        &self,
        kind: Kind,
        bones: &Bones,
        now: &Moment,
        chest: &Bone,
        rump: &Bone,
        clock: f32,
        all: &mut [Transform; JOINTS],
    ) {
        let height = bones.height;
        let back = Quat::from_rotation_y(-now.yaw);
        let toe_up = if matches!(kind, Kind::Rabbit | Kind::Chicken) { 0.0 } else { 0.12 };
        for k in 0..4 {
            let leg = bones.leg(k);
            let body = if k < 2 { chest } else { rump };
            let joints = LEGS + k * 4;
            if kind == Kind::Chicken && k < 2 {
                // a wing: folded, or flapping as it runs
                let sign = if k == 0 { 1.0 } else { -1.0 };
                let flaps = self.high * (0.35 + 0.35 * (clock * 34.0).sin());
                let wing = body.next(leg.at[0], Quat::from_rotation_z(sign * flaps));
                for (i, joint) in all[joints..joints + 4].iter_mut().enumerate() {
                    *joint = Bone { to: wing.carries(leg.at[i]), turn: wing.turn, from: leg.at[i] }.placed();
                }
                continue;
            }
            let foot = &self.feet[k];
            let place = back * (foot.now - now.at) / now.size;
            // the heel comes up before the foot leaves, the foot hangs, and comes down flat
            let [_, trot, gallop] = mix(height, now.speed / now.size);
            let quick = 0.45 + 0.55 * (trot + gallop);
            let bent = if foot.way < 1.0 {
                let w = foot.way;
                let hangs = 0.75 + 0.45 * smooth(w / 0.3);
                hangs * (1.0 - smooth((w - 0.35) / 0.6)) - toe_up * smooth((w - 0.6) / 0.3) * (1.0 - smooth((w - 0.93) / 0.07))
            } else {
                0.75 * smooth((foot.stood - 0.68) / 0.32)
            } * quick;
            // (it rolls over the toe)
            let toe = Vec3::Z * 0.035 * height;
            let hoof = turn(bent);
            let ankle = place + toe + hoof * (leg.at[3] - leg.at[4] - toe);
            let mut top = body.carries(leg.at[0]);
            // (the shoulder and the hip give a little)
            let away = ankle - top;
            let far = away.length();
            let gives = far - far.clamp(leg.drawn[1] * 1.002, leg.straight[1] * 0.998);
            top += away.normalize_or_zero() * gives.clamp(-0.12 * height, 0.12 * height);
            let (lies, first, second) = reach(&leg, ankle - top);
            let upper = Bone { to: top, turn: lies, from: leg.at[0] };
            let lower = upper.next(leg.at[1], turn(first));
            let shin = lower.next(leg.at[2], turn(second - first));
            let hoof = Bone { to: shin.carries(leg.at[3]), turn: hoof, from: leg.at[3] };
            for (i, bone) in [upper, lower, shin, hoof].into_iter().enumerate() {
                all[joints + i] = bone.placed();
            }
        }
    }

    /// Where a foot stands now, on the map, when it does.
    #[cfg(test)]
    pub(crate) fn stands_at(&self, k: usize) -> Option<Vec3> {
        (self.feet[k].way >= 1.0).then_some(self.feet[k].at)
    }
}

/// It falls on its side and lies there.
fn fallen(kind: Kind, bones: &Bones, since: f32, side: f32) -> [Transform; JOINTS] {
    let falls = smooth(since / 0.75).powf(1.6);
    let roll = Quat::from_rotation_z(falls * PI * 0.5 * side);
    let bird = kind == Kind::Chicken;
    let thick = bones.fore.at[0].x + 0.10 * bones.height;
    let mut all = [Transform::IDENTITY; JOINTS];
    let put = |bone: Bone| {
        let bone = Bone { to: roll * bone.to + Vec3::Y * thick * falls, turn: roll * bone.turn, from: bone.from };
        bone.placed()
    };
    let trunk = Bone { to: bones.joints[TRUNK], turn: Quat::IDENTITY, from: bones.joints[TRUNK] };
    let neck = trunk.next(bones.joints[NECK], turn(0.45 * falls));
    let nape = neck.next(bones.joints[NAPE], turn(0.25 * falls));
    // (antlers and horns do not go into the ground)
    let twist = if matches!(kind, Kind::Deer | Kind::Cow) { -0.55 * side * falls } else { 0.0 };
    let head = nape.next(bones.joints[HEAD], turn(-0.25 * falls) * Quat::from_rotation_z(twist));
    for (joint, bone) in [
        (TRUNK, trunk),
        (CHEST, trunk.next(bones.joints[CHEST], Quat::IDENTITY)),
        (RUMP, trunk.next(bones.joints[RUMP], Quat::IDENTITY)),
        (NECK, neck),
        (NAPE, nape),
        (HEAD, head),
        (TAIL, trunk.next(bones.joints[TAIL], turn(-0.2 * falls))),
        (EARS, head.next(bones.joints[EARS], Quat::IDENTITY)),
        (EARS + 1, head.next(bones.joints[EARS + 1], Quat::IDENTITY)),
    ] {
        all[joint] = put(bone);
        if joint == TAIL {
            all[TIP] = put(bone.next(bones.joints[TIP], turn(-0.2 * falls)));
        }
    }
    for k in 0..4 {
        let leg = bones.leg(k);
        let swing = if k < 2 { -0.38 } else { 0.30 } + if k % 2 == 0 { 0.10 } else { -0.08 };
        let much = if bird { 0.0 } else { falls };
        let upper = trunk.next(leg.at[0], turn(swing * much));
        let lower = upper.next(leg.at[1], turn(leg.folds[0] * 0.25 * much));
        let shin = lower.next(leg.at[2], turn(leg.folds[1] * 0.30 * much));
        let hoof = shin.next(leg.at[3], turn(0.35 * much));
        for (i, bone) in [upper, lower, shin, hoof].into_iter().enumerate() {
            all[LEGS + k * 4 + i] = put(bone);
        }
    }
    all
}
