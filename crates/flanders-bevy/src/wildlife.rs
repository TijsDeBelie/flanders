//! Animals (the browser's `wildlife.ts` and `animalmodels.ts`): deer, boar, rabbits and wolves
//! in the woods round the village; sheep, cows, chickens and pigs about its farms, houses,
//! pastures and sties, and about those of the other villages while they are in view. They graze, wander and run from people (and the wild ones from wolves,
//! which hunt them); each species walks, trots and gallops with its own stride (`beasts.rs`), and
//! each animal has its own pace. Hunters shoot the wild game (`villagers.rs`). Only animals near the camera
//! move and are drawn. Only a look: nothing here is game state.

use std::collections::{BTreeMap, BTreeSet};

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    barriers::Barriers,
    beasts::{self, Beast, Beasts, Joint, Kind, Moment, Mood},
    camera::Orbit,
    figure::{Crowd, FillCrowd, Geo},
    graphics::Quality,
    scene::WorldScene,
    session::Session,
};

/// Only animals this near the camera's focus move and are drawn.
const RANGE: f32 = 260.0;
/// How often it is looked up which other villages are near, in seconds.
const LOOK_ROUND: f32 = 1.0;
/// Whose farm animals are the player's own; those of the others go by their village's tag.
const OWN: i32 = i32::MIN;
/// How far fenced livestock wander from their pasture or sty (the browser's `GRAZING_RADIUS`).
const GRAZING_RADIUS: f32 = 3.65;
const PASTURE: u8 = 45;
const PIGSTY: u8 = 46;

struct Spec {
    kind: Kind,
    huntable: bool,
    /// Speed while ambling and when fleeing, in metres a second, before each animal's own pace.
    walk: f32,
    run: f32,
    /// How quickly it turns when it flees, in radians a second.
    nimble: f32,
    /// Whether it feeds where it stands, a step at a time.
    grazes: bool,
    wolf: bool,
}

pub(crate) const DEER: usize = 0;
pub(crate) const BOAR: usize = 1;
pub(crate) const RABBIT: usize = 2;
pub(crate) const WOLF: usize = 3;
pub(crate) const SHEEP: usize = 4;
pub(crate) const COW: usize = 5;
pub(crate) const CHICKEN: usize = 6;
const PIG: usize = 7;
/// Those of the houses and the farms: they do not run from people.
pub(crate) const DOG: usize = 8;
pub(crate) const CAT: usize = 9;

const SPECIES: [Spec; 10] = [
    Spec { kind: Kind::Deer, huntable: true, walk: 1.2, run: 10.5, nimble: 4.5, grazes: true, wolf: false },
    Spec { kind: Kind::Boar, huntable: true, walk: 1.1, run: 7.5, nimble: 4.5, grazes: true, wolf: false },
    Spec { kind: Kind::Rabbit, huntable: true, walk: 0.55, run: 7.5, nimble: 9.0, grazes: true, wolf: false },
    Spec { kind: Kind::Wolf, huntable: false, walk: 1.4, run: 11.0, nimble: 5.0, grazes: true, wolf: true },
    Spec { kind: Kind::Sheep, huntable: false, walk: 0.8, run: 5.0, nimble: 5.0, grazes: true, wolf: false },
    Spec { kind: Kind::Cow, huntable: false, walk: 0.9, run: 4.5, nimble: 3.0, grazes: true, wolf: false },
    Spec { kind: Kind::Chicken, huntable: false, walk: 0.45, run: 2.8, nimble: 9.0, grazes: true, wolf: false },
    Spec { kind: Kind::Pig, huntable: false, walk: 0.75, run: 4.2, nimble: 4.5, grazes: true, wolf: false },
    Spec { kind: Kind::Dog, huntable: false, walk: 1.15, run: 6.5, nimble: 7.0, grazes: false, wolf: false },
    Spec { kind: Kind::Cat, huntable: false, walk: 0.7, run: 7.0, nimble: 8.0, grazes: false, wolf: false },
];

/// The dog or the cat of the house that stands here, if it has one.
fn pet_of(x: f32, z: f32) -> Option<usize> {
    let mixed = x.to_bits().wrapping_mul(0x9e37_79b1) ^ z.to_bits().wrapping_mul(0x85eb_ca77);
    match (mixed ^ mixed >> 15).wrapping_mul(0x2545_f491) >> 24 & 7 {
        0 => Some(DOG),
        1 | 2 => Some(CAT),
        _ => None,
    }
}

/// The most dogs, and the most cats, of the player's village and of another one.
const PETS: [usize; 2] = [7, 3];

/// What besiegers throw when the player wants dead animals for stones.
pub(crate) const THROWN: [usize; 4] = [SHEEP, PIG, COW, CHICKEN];

/// A dead animal with stiff legs and its head hanging, its middle at zero, and half its size.
pub(crate) fn carcass(species: usize, googly: bool) -> (Geo, Vec3) {
    // (a calf: a whole cow is too much for the arm)
    let size = if species == COW { 0.7 } else { 1.0 };
    let all = beasts::limp(SPECIES[species].kind, 0, false, googly).scaled(Vec3::splat(size));
    let (low, high) = all.bounds();
    (all.moved((low + high) * -0.5), (high - low) * 0.5)
}

/// A pig in one piece, its legs drawn up a little (`jests.rs`).
pub(crate) fn whole_pig() -> Geo {
    beasts::limp(Kind::Pig, 0, true, false)
}

// ---- the animals ------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    Graze,
    Walk,
    Flee,
    Dead,
    Gone,
}

/// A building that keeps animals: its kind, tier and place, as they are in the building's row.
type Yard = [u32; 4];

#[derive(Clone)]
struct Animal {
    species: usize,
    at: Vec2,
    y: f32,
    yaw: f32,
    state: State,
    target: Vec2,
    timer: f32,
    home: Vec2,
    roam: f32,
    seed: f32,
    /// Farm animals: the village whose they are.
    owner: Option<i32>,
    /// The yard it belongs to, for a farm animal.
    yard: Yard,
    /// Its own number, which it keeps while the herds round it change.
    id: u32,
    pace: f32,
    speed: f32,
    /// How fast it really went just now: not when something is in its way.
    went: f32,
    /// How many strides it has made.
    strides: f32,
    head_clock: f32,
    dead_for: f32,
    /// How long a dog still walks along with whoever is near.
    along: f32,
    /// Fenced livestock stay within this distance of home.
    pen: Option<f32>,
    /// The way round something it was running into, and for how long it keeps to it.
    detour: Option<(Vec2, f32)>,
}

impl Animal {
    fn domestic(&self) -> bool {
        self.owner.is_some()
    }

    fn pet(&self) -> bool {
        self.species >= DOG
    }

    /// How far a dog or a cat has sat down: it does so now and then, when it has nowhere to go.
    fn sitting(&self) -> f32 {
        if !self.pet() || self.state != State::Graze || self.speed > 0.15 {
            return 0.0;
        }
        let ease = ((self.head_clock * 0.23 + self.seed).sin() * 5.0 + 1.5).clamp(0.0, 1.0);
        ease * (1.0 - self.speed / 0.15).max(0.0)
    }

    /// How large it is for its kind.
    fn size(&self) -> f32 {
        if self.pet() {
            0.92 + (self.seed % 10.0) * 0.022
        } else if self.domestic() {
            0.94 + (self.seed % 10.0) * 0.012
        } else {
            0.95 + (self.seed % 10.0) * 0.012
        }
    }

    /// Which of the coats of its kind it has.
    fn coat(&self) -> usize {
        let any = self.id as usize;
        match self.species {
            // some stags among the hinds
            DEER => usize::from(any % 3 != 0),
            // a black sheep now and then
            SHEEP => usize::from(any % 9 == 0),
            COW => any % 3,
            // a cock for every few hens
            CHICKEN => if any % 6 == 0 { 3 } else { any % 3 },
            PIG => any % 3,
            DOG | CAT => self.seed as usize % 4,
            _ => 0,
        }
    }

    fn mood(&self) -> Mood {
        let sits = self.sitting();
        match self.state {
            State::Dead | State::Gone => Mood::Dead(self.dead_for, if self.seed > 50.0 { 1.0 } else { -1.0 }),
            _ if sits > 0.0 => Mood::Sits(sits),
            _ if self.along > 0.0 => Mood::Glad,
            State::Flee if !SPECIES[self.species].wolf => Mood::Afraid,
            State::Graze if SPECIES[self.species].grazes => Mood::Grazes,
            _ => Mood::Calm,
        }
    }

    /// Whether it takes a step or two while it grazes.
    fn ambles(&self, time: f32) -> bool {
        SPECIES[self.species].grazes && (time * 0.45 + self.seed).sin() > 0.35
    }

    /// How much room it needs before its nose.
    fn length(&self) -> f32 {
        match self.species {
            CHICKEN | RABBIT => 0.35,
            DOG => 0.55,
            CAT => 0.4,
            COW | DEER => 1.25,
            WOLF => 1.0,
            _ => 0.85,
        }
    }

    /// The way nearest to `wanted` that is free, when something stands right before it.
    fn way_round(&self, wanted: Vec2, barriers: &Barriers) -> Option<Vec2> {
        // (always round the same side first, so that it does not dither)
        let side = if self.seed > 50.0 { 1.0 } else { -1.0 };
        [0.5, 0.5, 1.0, 1.0, 1.5, 1.5, 2.0, 2.0, 2.6, 2.6, 3.14]
            .into_iter()
            .enumerate()
            .map(|(i, turn)| Vec2::from_angle(if i % 2 == 0 { side * turn } else { -side * turn }))
            .map(|turn| turn.rotate(wanted))
            .find(|way| {
                [0.6, 1.8, 3.0]
                    .iter()
                    .all(|far| !barriers.block(self.at + *way * (self.length() * 0.5 + far), 0.35))
            })
    }
}

/// The animals, and what the domestic ones were made from.
#[derive(Resource, Default)]
pub(crate) struct Wildlife {
    animals: Vec<Animal>,
    wild_ready: bool,
    /// The buildings each village's farm animals were made for.
    signs: BTreeMap<i32, BTreeSet<Yard>>,
    /// How many animals there have been, to number them.
    made: u32,
    seed: u32,
    time: f32,
    /// What they cannot walk through.
    barriers: Barriers,
    /// Counts each change of the herds; the entities follow when it moves on.
    generation: u32,
    spawned: Option<u32>,
    /// Whether the animals were made with googly eyes.
    googly: bool,
    /// How long the last step took.
    step: f32,
}

impl Wildlife {
    /// The living animals: their number, their species and where they stand.
    pub(crate) fn seen(&self) -> impl Iterator<Item = (u32, usize, Vec3)> + '_ {
        self.animals
            .iter()
            .filter(|a| !matches!(a.state, State::Dead | State::Gone))
            .map(|a| (a.id, a.species, Vec3::new(a.at.x, a.y, a.at.y)))
    }

    /// The dead animals: where the body lies, which way, how large its bones are and for how long.
    pub(crate) fn dead(&self) -> impl Iterator<Item = (Vec3, f32, f32, f32)> + '_ {
        self.animals.iter().filter(|a| a.state == State::Dead).map(|a| {
            let (height, bones) = match a.species {
                DEER => (0.95, 1.2),
                BOAR => (0.5, 0.8),
                RABBIT => (0.2, 0.3),
                WOLF => (0.85, 0.9),
                SHEEP => (0.5, 0.8),
                COW => (0.9, 1.4),
                CHICKEN => (0.2, 0.25),
                DOG => (0.4, 0.55),
                CAT => (0.2, 0.3),
                _ => (0.45, 0.9),
            };
            // it rolled over about its feet
            let aside = if a.seed > 50.0 { -height } else { height };
            let at = a.at + Vec2::new(a.yaw.cos(), -a.yaw.sin()) * aside;
            (Vec3::new(at.x, a.y, at.y), a.yaw, bones, a.dead_for)
        })
    }

    fn random(&mut self) -> f32 {
        self.seed = self
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        self.seed as f32 / 4_294_967_296.0
    }

    fn make(&mut self, species: usize, at: Vec2, home: Vec2, roam: f32, owner: Option<i32>) -> Animal {
        self.made += 1;
        Animal {
            id: self.made,
            species,
            at,
            y: 0.0,
            yaw: self.random() * std::f32::consts::TAU,
            state: State::Graze,
            target: at,
            timer: self.random() * 6.0,
            home,
            roam,
            seed: self.random() * 100.0,
            owner,
            yard: Yard::default(),
            pace: 0.75 + self.random() * 0.55,
            speed: 0.0,
            went: 0.0,
            strides: self.random(),
            head_clock: self.random() * 10.0,
            dead_for: 0.0,
            along: 0.0,
            pen: None,
            detour: None,
        }
    }

    fn spawn_spot(
        &mut self,
        home: Vec2,
        reach: f32,
        species: usize,
        fenceless: bool,
        people: &[Vec2],
        ground: &dyn Fn(Vec2) -> Option<f32>,
    ) -> Option<(Vec2, f32)> {
        let spacing = |kind| match kind {
            CHICKEN | RABBIT | CAT => 0.30_f32,
            COW | DEER => 0.85,
            BOAR | PIG | WOLF => 0.64,
            _ => 0.53,
        };
        let radius = spacing(species);
        let mut best = None;
        for _ in 0..24 {
            let angle = self.random() * std::f32::consts::TAU;
            let at = home + Vec2::from_angle(angle) * (self.random().sqrt() * reach);
            let Some(y) = ground(at).filter(|&y| y >= 0.7 && !(fenceless && self.barriers.block(at, radius))) else {
                continue;
            };
            let room = self
                .animals
                .iter()
                .filter(|animal| !matches!(animal.state, State::Dead | State::Gone))
                .map(|animal| at.distance(animal.at) - radius - spacing(animal.species))
                .chain(
                    people
                        .iter()
                        .map(|person| at.distance(*person) - radius - 0.45),
                )
                .fold(f32::INFINITY, f32::min);
            if room >= 0.0 {
                return Some((at, y));
            }
            if best.is_none_or(|(space, _, _)| room > space) {
                best = Some((room, at, y));
            }
        }
        best.map(|(_, at, y)| (at, y))
    }

    /// Herds of game near the trees round the hall (scene coordinates).
    fn place_wild(
        &mut self,
        trees: &[Vec2],
        people: &[Vec2],
        ground: &dyn Fn(Vec2) -> Option<f32>,
    ) {
        self.generation += 1;
        if trees.is_empty() {
            return;
        }
        // species, herds, most in a herd
        for (species, herds, size) in [(DEER, 9, 4), (BOAR, 5, 2), (RABBIT, 9, 3), (WOLF, 3, 3)] {
            for _ in 0..herds {
                let tree = trees[(self.random() * trees.len() as f32) as usize % trees.len()];
                let n = 1 + (self.random() * size as f32) as usize;
                for _ in 0..n {
                    let Some((at, y)) = self.spawn_spot(tree, 6.0, species, true, people, ground)
                    else {
                        continue;
                    };
                    let mut animal = self.make(species, at, tree, 12.0, None);
                    animal.y = y;
                    self.animals.push(animal);
                }
            }
        }
    }

    fn parade(&mut self, middle: Vec2, ground: &dyn Fn(Vec2) -> Option<f32>) {
        self.generation += 1;
        self.animals.clear();
        for species in 0..SPECIES.len() {
            for row in 0..4 {
                let at = middle + Vec2::new(species as f32 * 2.6 - 11.7, row as f32 * 3.0 - 4.5);
                let mut animal = self.make(species, at, at, 6.0, None);
                animal.y = ground(at).unwrap_or(0.0);
                // (each row does something else: they graze, stand and look round, walk, and run)
                animal.yaw = 1.1;
                animal.timer = f32::MAX;
                animal.pace = 1.0;
                if row > 1 {
                    animal.state = if row == 2 { State::Walk } else { State::Flee };
                    animal.target = at + Vec2::from_angle(0.4) * 300.0;
                }
                self.animals.push(animal);
            }
        }
    }

    /// The farm animals of a village that is out of view go.
    fn leave(&mut self, owner: i32) {
        if self.signs.remove(&owner).is_some() {
            self.generation += 1;
            self.animals.retain(|a| a.owner != Some(owner));
        }
    }

    /// Farm animals follow the village's farms, small houses, pastures and sties.
    fn sync_domestic(
        &mut self,
        owner: i32,
        buildings: &[f32],
        origin: Vec2,
        people: &[Vec2],
        ground: &dyn Fn(Vec2) -> Option<f32>,
    ) {
        let keeps = |b: &[f32]| {
            matches!(b[0] as u8, PASTURE | PIGSTY | 1) || (b[0] == 0.0 && (b[1] <= 1.0 || pet_of(b[2], b[3]).is_some()))
        };
        let yard = |b: &[f32]| [b[0].to_bits(), b[1].to_bits(), b[2].to_bits(), b[3].to_bits()];
        let sign: BTreeSet<Yard> = buildings.chunks_exact(10).filter(|b| keeps(b)).map(yard).collect();
        if self.signs.get(&owner) == Some(&sign) {
            return;
        }
        // only the yards that came or went: the animals of all others stay where they are
        let old = self.signs.insert(owner, sign.clone()).unwrap_or_default();
        self.generation += 1;
        self.animals.retain(|a| a.owner != Some(owner) || sign.contains(&a.yard));
        for b in buildings.chunks_exact(10).filter(|b| keeps(b) && !old.contains(&yard(b))) {
            let (kind, tier) = (b[0] as u8, b[1] as u8);
            let at = Vec2::new(b[2], b[3]) - origin;
            let add = |me: &mut Self,
                       species: usize,
                       n: usize,
                       home: Vec2,
                       roam: f32,
                       pen: Option<f32>| {
                for _ in 0..n {
                    let reach = pen.map_or(roam * 0.65, |fence| fence - 0.3);
                    let Some((spot, y)) =
                        me.spawn_spot(home, reach, species, pen.is_none(), people, ground)
                    else {
                        continue;
                    };
                    let mut animal = me.make(species, spot, home, roam, Some(owner));
                    animal.y = y;
                    animal.yard = yard(b);
                    animal.pen = pen;
                    me.animals.push(animal);
                }
            };
            // (not in every street of a large village)
            let most = PETS[usize::from(owner != OWN)];
            let room = |me: &Self, pet| {
                me.animals.iter().filter(|a| a.owner == Some(owner) && a.species == pet).count() < most
            };
            match kind {
                PASTURE => {
                    add(
                        self,
                        SHEEP,
                        4 + tier as usize,
                        at,
                        4.5,
                        Some(GRAZING_RADIUS),
                    );
                    if tier > 0 {
                        add(self, COW, tier as usize, at, 4.5, Some(GRAZING_RADIUS));
                    }
                }
                PIGSTY => add(self, PIG, 4 + tier as usize, at, 4.5, Some(GRAZING_RADIUS)),
                1 => {
                    add(self, SHEEP, 2, at + Vec2::Y * 4.0, 5.0, None);
                    if pet_of(b[3], b[2]).is_some() && room(self, DOG) {
                        add(self, DOG, 1, at + Vec2::Y * 4.0, 7.0, None);
                    }
                }
                0 => {
                    if tier <= 1 {
                        add(self, CHICKEN, 2, at + Vec2::Y * 3.5, 4.0, None);
                    }
                    if let Some(pet) = pet_of(b[2], b[3]).filter(|&pet| room(self, pet)) {
                        add(self, pet, 1, at + Vec2::Y * 3.0, if pet == DOG { 8.0 } else { 5.0 }, None);
                    }
                }
                _ => {}
            }
        }
    }

    /// The nearest living game animal within `radius` of `at` (scene coordinates), for a hunter.
    pub(crate) fn nearest_game(&self, at: Vec2, radius: f32) -> Option<usize> {
        self.animals
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                SPECIES[a.species].huntable
                    && !a.domestic()
                    && !matches!(a.state, State::Dead | State::Gone)
            })
            .map(|(i, a)| (i, a.at.distance_squared(at)))
            .filter(|&(_, d)| d < radius * radius)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    pub(crate) fn position(&self, i: usize) -> Option<Vec2> {
        self.animals.get(i).map(|a| a.at)
    }

    pub(crate) fn alive(&self, i: usize) -> bool {
        self.animals
            .get(i)
            .is_some_and(|a| !matches!(a.state, State::Dead | State::Gone))
    }

    /// Shot: it falls where it stands.
    pub(crate) fn kill(&mut self, i: usize) {
        if let Some(a) = self.animals.get_mut(i) {
            a.state = State::Dead;
            a.dead_for = 0.0;
            a.speed = 0.0;
        }
    }

    /// Carried off by the hunter.
    pub(crate) fn remove(&mut self, i: usize) {
        if let Some(a) = self.animals.get_mut(i) {
            a.state = State::Gone;
            a.dead_for = 0.0;
        }
    }

    /// One step: fear, wandering, the wolves' hunt, and moving with each species' gait.
    fn update(
        &mut self,
        dt: f32,
        scares: &mut [Vec2],
        centre: Vec2,
        ground: &dyn Fn(Vec2) -> Option<f32>,
    ) {
        self.time += dt;
        self.step = dt;
        // from west to east: each animal then looks only at the people beside it
        scares.sort_unstable_by(|a, b| a.x.total_cmp(&b.x));
        let beside = |at: Vec2, far: f32| {
            let first = scares.partition_point(|s| s.x < at.x - far);
            scares[first..].iter().take_while(move |s| s.x <= at.x + far)
        };
        let wolves: Vec<Vec2> = self
            .animals
            .iter()
            .filter(|a| SPECIES[a.species].wolf && !matches!(a.state, State::Dead | State::Gone))
            .map(|a| a.at)
            .collect();
        let dogs: Vec<Vec2> = self.animals.iter().filter(|a| a.species == DOG).map(|a| a.at).collect();
        for i in 0..self.animals.len() {
            let mut a = self.animals[i].clone();
            let spec = &SPECIES[a.species];
            if a.state == State::Gone {
                a.dead_for += dt;
                if a.dead_for > 120.0 && !a.domestic() {
                    // new game comes into the wood
                    a.state = State::Graze;
                    let at = a.home + Vec2::new(self.random() - 0.5, self.random() - 0.5) * 8.0;
                    a.at = self.barriers.free_near(at, 0.8).unwrap_or(at);
                }
                self.animals[i] = a;
                continue;
            }
            if a.at.distance_squared(centre) > RANGE * RANGE {
                continue;
            }
            if a.state == State::Dead {
                a.dead_for += dt;
                if a.dead_for >= 75.0 {
                    a.state = State::Gone;
                    a.dead_for = 0.0;
                }
                self.animals[i] = a;
                continue;
            }
            // fear (and the wolves' hunt)
            let mut danger = Vec2::ZERO;
            let mut afraid = false;
            if a.pet() {
                // only a cat runs, and only from a dog
                for dog in dogs.iter().filter(|dog| a.species == CAT && dog.distance_squared(a.at) < 5.0) {
                    afraid = true;
                    danger += a.at - *dog;
                }
            } else if !spec.wolf {
                let near: f32 = if a.domestic() { 16.0 } else { 150.0 };
                for s in beside(a.at, near.sqrt()) {
                    if s.distance_squared(a.at) < near {
                        afraid = true;
                        danger += a.at - *s;
                    }
                }
                if !a.domestic() {
                    for w in &wolves {
                        if w.distance_squared(a.at) < 200.0 {
                            afraid = true;
                            danger += a.at - *w;
                        }
                    }
                }
            } else {
                let prey = self
                    .animals
                    .iter()
                    .enumerate()
                    .filter(|(_, o)| {
                        o.species <= RABBIT && !matches!(o.state, State::Dead | State::Gone)
                    })
                    .map(|(k, o)| (k, o.at.distance_squared(a.at)))
                    .filter(|&(_, d)| d < 900.0)
                    .min_by(|p, q| p.1.total_cmp(&q.1));
                if let Some((k, d)) = prey {
                    a.target = self.animals[k].at;
                    a.state = State::Flee;
                    if d < 3.0 {
                        self.animals[k].state = State::Dead;
                        self.animals[k].dead_for = 0.0;
                        a.state = State::Graze;
                        a.timer = 6.0;
                    }
                } else if a.state == State::Flee {
                    a.state = State::Graze;
                }
            }
            if afraid {
                a.state = State::Flee;
                a.target = a.at + danger.normalize_or(Vec2::X) * 14.0;
                a.timer = 0.0;
            } else if a.state == State::Flee && !spec.wolf {
                a.timer -= dt;
                if a.timer < -2.0 {
                    a.state = State::Graze;
                }
            }
            if a.state == State::Graze {
                a.timer -= dt;
                if a.timer <= 0.0 {
                    a.state = State::Walk;
                    let angle = self.random() * std::f32::consts::TAU;
                    let d = match a.pen {
                        None => 2.0 + self.random() * a.roam,
                        Some(pen) => 0.5 + self.random() * (pen - 0.65),
                    };
                    a.target = a.home + Vec2::from_angle(angle) * d;
                    if a.species == DOG && self.random() < 0.45 {
                        a.along = 8.0 + self.random() * 16.0;
                    }
                }
            }
            // a dog walks along with whoever comes by, but not too far from home
            let mut hurry = 1.0;
            if a.along > 0.0 {
                a.along -= dt;
                let friend = beside(a.at, 10.0)
                    .filter(|friend| friend.distance_squared(a.at) < 100.0 && friend.distance_squared(a.home) < 900.0)
                    .min_by(|p, q| p.distance_squared(a.at).total_cmp(&q.distance_squared(a.at)));
                match friend {
                    Some(friend) => {
                        let off = a.at - *friend;
                        a.target = *friend + off.normalize_or(Vec2::X) * 1.5;
                        a.state = if off.length() > 2.2 { State::Walk } else { State::Graze };
                        a.timer = 1.0;
                        hurry = (off.length() * 0.6).clamp(1.0, 3.2);
                    }
                    None => a.along = 0.0,
                }
            }
            // speed up to the wanted pace, turn smoothly, and move the gait on with the ground covered
            let flees = a.state == State::Flee;
            let mut want = match a.state {
                State::Graze if a.ambles(self.time) => spec.walk * 0.24,
                State::Walk => {
                    spec.walk * hurry * a.pace * (0.8 + 0.4 * (a.seed * 3.1 + self.time * 0.2).sin())
                }
                State::Flee => spec.run * (0.8 + 0.3 * a.pace),
                _ => 0.0,
            };
            let free = a.pen.is_none();
            if free && self.barriers.block(a.at, 0.1) {
                // something was built where it stands: out of there
                if let Some(out) = self.barriers.free_near(a.at, 0.8) {
                    a.at += (out - a.at).clamp_length_max(spec.run * dt);
                }
            }
            if let Some((way, left)) = a.detour {
                if a.state == State::Flee && left > dt {
                    a.detour = Some((way, left - dt));
                    a.target = a.at + way * 6.0;
                } else {
                    a.detour = None;
                }
            }
            let to = a.target - a.at;
            if matches!(a.state, State::Walk | State::Flee) && to.length() < 0.5 {
                a.state = State::Graze;
                a.timer = 3.0 + self.random() * 9.0;
                want = 0.0;
            }
            // it turns no faster than its feet hold, and slows down for a sharp turn
            let wanted = if a.state == State::Graze {
                a.yaw + 0.5 * (self.time * 0.31 + a.seed * 1.7).sin()
            } else {
                to.x.atan2(to.y)
            };
            let turn = (wanted - a.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            let (nimble, grip) = if flees { (spec.nimble, 11.0) } else { (spec.nimble * 0.5, 3.0) };
            want *= 1.0 - 0.8 * ((turn.abs() - 0.5) / 1.4).clamp(0.0, 1.0);
            // it takes a few steps to get up to speed, and to stop
            let gains = if flees { spec.run * 0.9 } else { spec.walk * 1.8 };
            let stops = if flees { spec.run * 1.4 } else { 2.0 + a.speed * 2.0 };
            a.speed += ((want - a.speed) * 5.0).clamp(-stops, gains) * dt;
            let before = a.at;
            if a.speed > 0.03 || want > 0.0 {
                let most = nimble.min(grip / a.speed.max(0.1));
                a.yaw += (turn * if flees { 8.0 } else { 3.5 }).clamp(-most, most) * dt;
                let mut step = a.speed * dt;
                let forward = Vec2::new(a.yaw.sin(), a.yaw.cos());
                if free && self.barriers.block(a.at + forward * (step + a.length()), 0.2) {
                    // a wall or a building: it turns away from it before it goes on
                    step = 0.0;
                    if a.state == State::Graze {
                        a.speed = 0.0;
                    } else if a.state != State::Flee {
                        a.state = State::Graze;
                        a.timer = 0.5 + self.random() * 2.0;
                        a.speed = 0.0;
                    } else {
                        a.speed = a.speed.min(spec.run * 0.25);
                        if a.detour.is_none()
                            && let Some(way) = a.way_round(to.normalize_or(forward), &self.barriers)
                        {
                            a.detour = Some((way, 0.9));
                        }
                    }
                }
                a.at += forward * step;
                if ground(a.at).is_none_or(|h| h < 0.7) {
                    // not into the water
                    a.at -= forward * step * 2.0;
                    a.state = State::Graze;
                    a.timer = 2.0;
                    a.speed = 0.0;
                }
            }
            if let Some(pen) = a.pen {
                let out = a.at - a.home;
                if out.length() > pen {
                    a.at = a.home + out * pen / out.length();
                    a.state = State::Graze;
                    a.timer = 0.8;
                    a.speed = 0.0;
                }
            }
            a.y = ground(a.at).unwrap_or(a.y);
            if dt > 0.0 {
                a.went = (a.at.distance(before) / dt).min(spec.run * 1.4);
                let size = a.size();
                a.strides += a.went * dt / (beasts::stride(beasts::bones(spec.kind).height, a.went / size) * size);
            }
            a.head_clock += dt;
            self.animals[i] = a;
        }
    }
}

// ---- drawing ------------------------------------------------------------------------------------

/// For pictures (`--panel animals`): some of every kind in rows where the camera looks.
#[derive(Resource, Default)]
pub(crate) struct Parade(Option<Vec2>);

/// What the animals are drawn with: their colours are in their skins.
#[derive(Resource)]
struct Hide(Handle<StandardMaterial>);

/// The animal an entity draws: its place in the list, its number, and all its bones when it is near.
#[derive(Component)]
struct Body(usize, u32, Option<Beast>);

#[derive(Component)]
struct Head;

#[derive(Component)]
struct Leg(usize);

pub(crate) struct WildlifePlugin;

impl Plugin for WildlifePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Wildlife>()
            .add_systems(Startup, prepare)
            .add_systems(Update, (live, draw).chain().after(FillCrowd));
    }
}

fn prepare(mut commands: Commands, session: Option<NonSend<Session>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    if session.is_some() {
        let hide = StandardMaterial { perceptual_roughness: 0.88, ..default() };
        commands.insert_resource(Hide(materials.add(hide)));
    }
}

#[allow(clippy::too_many_arguments)]
fn live(
    parade: Option<ResMut<Parade>>,
    time: Res<Time>,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    forest: Option<Res<crate::forest::Forest>>,
    orbit: Option<Single<&Orbit>>,
    (crowd, close, standing): (Res<Crowd>, Option<Res<crate::close_camera::CloseCamera>>, Res<crate::barriers::Standing>),
    clock: Res<Time<Real>>,
    mut looked: Local<Option<f32>>,
    (mut followed, mut built): (Local<Option<u64>>, Local<Vec<(i32, u64)>>),
    mut wildlife: ResMut<Wildlife>,
) {
    let (Some(session), Some(orbit)) = (session, orbit) else {
        return;
    };
    let ground = scene.ground();
    let height = |at: Vec2| ground.height_afar(at);
    let world = session.world();
    let origin = ground.origin();
    let centre = orbit.centre().xz();
    // (the player too, while walking about)
    let me = close.and_then(|close| close.feet());
    let mut scares: Vec<Vec2> = crowd.people.iter().map(|p| p.at.xz()).chain(me.map(|at| at.xz())).collect();
    let look = looked.is_none_or(|since| clock.elapsed_secs() - since >= LOOK_ROUND);
    if look || *followed != Some(session.revision()) {
        let near = session.places_near(centre + origin, RANGE);
        // (only when something was built or has fallen)
        let there = (i32::MIN, u64::from(standing.changes));
        let sign: Vec<(i32, u64)> =
            near.iter().map(|&(tag, place)| (tag, place.march_revision())).chain([there]).collect();
        if *built != sign {
            *built = sign;
            let mut barriers = Barriers::default();
            for (_, place) in near {
                barriers.add_village(place, origin);
                barriers.add_buildings(place, origin);
            }
            standing.join_to(&mut barriers, centre, RANGE * 2.0);
            wildlife.barriers = barriers;
        }
    }
    if !wildlife.wild_ready
        && let Some(forest) = forest
    {
        wildlife.wild_ready = true;
        wildlife.seed = (world.map_seed() % 1_000_003) as u32 + 17;
        let buildings = world.buildings_flat();
        let hall = buildings.get(2..4).map_or(Vec2::ZERO, |at| Vec2::new(at[0], at[1])) - origin;
        // (not inside the walls, where they could not have come)
        let open = wildlife.barriers.open_land(hall, 125.0);
        let trees: Vec<Vec2> =
            forest.trees_near(hall, 120.0).into_iter().filter(|&tree| open.has(tree)).collect();
        wildlife.place_wild(&trees, &scares, &height);
    }
    if *followed != Some(session.revision()) {
        *followed = Some(session.revision());
        wildlife.sync_domestic(OWN, &world.buildings_flat(), origin, &scares, &height);
    }
    let now = clock.elapsed_secs();
    if look {
        *looked = Some(now);
        for (tag, place) in session.other_places() {
            let hall = Vec2::new(place.origin_x() as f32, place.origin_y() as f32) - origin;
            let reach = crate::session::land_reach(tag, place);
            let away = hall.distance(centre) - reach;
            if away < RANGE && height(hall).is_some() {
                wildlife.sync_domestic(tag, &place.buildings_flat(), origin, &scares, &height);
            } else if away > RANGE + 60.0 {
                wildlife.leave(tag);
            }
        }
    }
    if let Some(mut parade) = parade
        && parade.0.is_none_or(|at| at.distance(centre) > 40.0)
    {
        parade.0 = Some(centre);
        wildlife.parade(centre, &height);
    }
    let dt = if session.is_running() {
        time.delta_secs().min(0.1)
    } else {
        0.0
    };
    wildlife.update(dt, &mut scares, centre, &height);
}

/// How many animals appear in a frame, and how many of them change between their finer and plainer looks: a whole herd at
/// once made the game stutter when a village came near.
const NEW_A_FRAME: usize = 8;
const CHANGES_A_FRAME: usize = 3;

/// How finely an animal at this distance is drawn: with all its bones close by (0) and a little further off (1), or as
/// a few stiff pieces. One that is drawn finely already stays so a little longer.
fn level(tier: Quality, distance: f32, has: Option<usize>) -> Option<usize> {
    let (near, far) = match tier {
        Quality::Low => (0.0, 24.0),
        Quality::Medium => (19.0, 48.0),
        _ => (34.0, 105.0),
    };
    let more = if has.is_some() { 6.0 } else { 0.0 };
    let more_near = if has == Some(0) { 4.0 } else { 0.0 };
    (distance < far + more).then_some(usize::from(distance >= near + more_near))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw(
    mut commands: Commands,
    (prefs, jests, scene): (Res<crate::settings::Prefs>, Res<crate::jests::Jests>, Res<WorldScene>),
    hide: Option<Res<Hide>>,
    beasts: Res<Beasts>,
    orbit: Option<Single<&Orbit>>,
    mut wildlife: ResMut<Wildlife>,
    quality: Res<Quality>,
    graphics: Res<crate::scene::Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    mut bodies: Query<
        (Entity, &mut Body, &mut Transform, &mut Visibility, &Children),
        (Without<Head>, Without<Leg>, Without<Joint>),
    >,
    mut heads: Query<&mut Transform, (With<Head>, Without<Body>, Without<Leg>, Without<Joint>)>,
    mut legs: Query<(&Leg, &mut Transform), (Without<Body>, Without<Head>, Without<Joint>)>,
    mut joints: Query<&mut Transform, With<Joint>>,
    seen: Query<&ViewVisibility>,
    mut frame: Local<u32>,
) {
    let (Some(hide), Some(orbit)) = (hide, orbit) else {
        return;
    };
    let material = &hide.0;
    // the animals' entities follow the herds: who stayed keeps the one it has
    let googly = prefs.googly_eyes || jests.googly();
    let eyes_changed = googly != wildlife.googly;
    if wildlife.spawned != Some(wildlife.generation) || eyes_changed {
        let mut unseen: BTreeMap<u32, usize> =
            wildlife.animals.iter().enumerate().map(|(i, a)| (a.id, i)).collect();
        for (entity, mut body, ..) in &mut bodies {
            match unseen.get(&body.1).filter(|_| !eyes_changed) {
                Some(&at) => {
                    body.0 = at;
                    unseen.remove(&body.1);
                }
                None => {
                    body.0 = usize::MAX;
                    commands.entity(entity).despawn();
                }
            }
        }
        // (those whose model is not ready yet come later)
        let mut all = true;
        let mut left = NEW_A_FRAME;
        for i in unseen.into_values() {
            let a = &wildlife.animals[i];
            let kind = SPECIES[a.species].kind;
            let Some(model) = beasts.get(kind).filter(|_| left > 0) else {
                all = false;
                continue;
            };
            left -= 1;
            let bones = beasts::bones(kind);
            let far = &model.afar[a.coat()];
            commands
                .spawn((
                    Body(i, a.id, None),
                    Mesh3d(far.trunk.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_xyz(a.at.x, a.y, a.at.y).with_rotation(Quat::from_rotation_y(a.yaw)),
                    Visibility::Hidden,
                ))
                .with_children(|animal| {
                    let place = Transform::from_translation(bones.neck());
                    let mut head =
                        animal.spawn((Head, Mesh3d(far.head.clone()), MeshMaterial3d(material.clone()), place));
                    if googly {
                        let eyes = (Mesh3d(model.googly[1].clone()), MeshMaterial3d(material.clone()), NotShadowCaster);
                        head.with_child(eyes);
                    }
                    for (k, leg) in far.legs.iter().enumerate().skip(if kind == Kind::Chicken { 2 } else { 0 }) {
                        animal.spawn((
                            Leg(k),
                            Mesh3d(leg.clone()),
                            MeshMaterial3d(material.clone()),
                            Transform::from_translation(bones.leg(k).at[0]),
                            NotShadowCaster,
                        ));
                    }
                });
        }
        wildlife.spawned = all.then_some(wildlife.generation);
        wildlife.googly = googly;
    }
    *frame = frame.wrapping_add(1);
    let centre = orbit.centre().xz();
    let ground = scene.ground();
    let height = |at: Vec2| ground.height_afar(at);
    let tier = options.resolve(*quality, &graphics, crate::renderer_options::Group::People);
    let mut changes = CHANGES_A_FRAME;
    for (entity, mut body, mut transform, mut visibility, children) in &mut bodies {
        let Some(a) = wildlife.animals.get(body.0) else {
            continue;
        };
        let kind = SPECIES[a.species].kind;
        let dead = a.state == State::Dead;
        // a body lies until it rots away (the browser's DECAY: drawn for 35 seconds)
        if !prefs.figures
            || a.state == State::Gone
            || (dead && a.dead_for >= 35.0)
            || a.at.distance_squared(centre) > RANGE * RANGE
        {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        visibility.set_if_neq(Visibility::Inherited);
        let now = Moment {
            at: Vec3::new(a.at.x, a.y, a.at.y),
            yaw: a.yaw,
            speed: a.went,
            size: a.size() * jests.size(a.id),
            mood: a.mood(),
            seed: a.seed,
            ridden: None,
        };
        // (a body sinks away in the end)
        let sunk = if dead { ((a.dead_for - 20.0) / 15.0).clamp(0.0, 1.0) * 0.25 } else { 0.0 };
        let stands = Transform::from_translation(now.at - Vec3::Y * sunk)
            .with_rotation(Quat::from_rotation_y(a.yaw))
            .with_scale(Vec3::splat(now.size));
        let distance = a.at.distance(centre);
        let has = body.2.as_ref().map(|beast| beast.level);
        let mut wanted = beasts.get(kind).and_then(|model| Some((model, level(tier, distance, has)?)));
        if has != wanted.map(|(_, level)| level) && changes == 0 {
            // (it keeps the looks it has until its turn)
            wanted = has.and_then(|level| Some((beasts.get(kind)?, level)));
        }
        if has != wanted.map(|(_, level)| level) {
            changes -= 1;
            let old = body.2.take();
            if let Some(beast) = &old {
                commands.entity(beast.root).despawn();
            }
            if let Some((model, level)) = wanted {
                body.2 = Some(model.spawn(&mut commands, entity, (a.coat(), level), material, googly, old));
                commands.entity(entity).remove::<Mesh3d>();
            } else if let Some(model) = beasts.get(kind) {
                commands.entity(entity).insert(Mesh3d(model.afar[a.coat()].trunk.clone()));
            }
            let pieces = if wanted.is_some() { Visibility::Hidden } else { Visibility::Inherited };
            for child in children.iter().filter(|child| heads.contains(*child) || legs.contains(*child)) {
                commands.entity(child).insert(pieces);
            }
        }
        if let Some(beast) = &mut body.2 {
            transform.set_if_neq(stands);
            // further off every other frame will do, and hardly ever where nobody looks
            let turn = frame.wrapping_add(a.id);
            let rests = if seen.get(beast.skin).is_ok_and(|seen| !seen.get()) {
                !turn.is_multiple_of(8)
            } else {
                distance > 26.0 && !turn.is_multiple_of(2)
            };
            beast.go(now, wildlife.step, rests, &height, |joint, place| {
                if let Ok(mut transform) = joints.get_mut(joint) {
                    *transform = place;
                }
            });
            continue;
        }
        let bones = beasts::bones(kind);
        let (trunk, neck, swings) = beasts::afar(kind, bones, &now, a.strides, a.head_clock + a.seed * 7.3);
        transform.set_if_neq(stands * trunk);
        for child in children {
            if let Ok(mut head) = heads.get_mut(*child) {
                head.rotation = neck;
            } else if let Ok((leg, mut place)) = legs.get_mut(*child) {
                place.rotation = swings[leg.0];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn farm_animals_follow_their_buildings() {
        let mut life = Wildlife::default();
        // a pasture of tier 1 and a small house
        let buildings = [
            45.0, 1.0, 10.0, 10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, //
            0.0, 0.0, 30.0, 10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
        ];
        life.sync_domestic(OWN, &buildings, Vec2::ZERO, &[], &|_| Some(1.0));
        let count =
            |life: &Wildlife, s: usize| life.animals.iter().filter(|a| a.species == s).count();
        assert_eq!(
            (
                count(&life, SHEEP),
                count(&life, COW),
                count(&life, CHICKEN)
            ),
            (5, 1, 2)
        );
        for (i, a) in life.animals.iter().enumerate() {
            assert_eq!(a.y, 1.0);
            for b in &life.animals[i + 1..] {
                assert!(a.at.distance(b.at) >= 0.6);
            }
        }
        // a neighbour with a farm comes into view: the village keeps its own animals
        let before: Vec<u32> = life.animals.iter().map(|a| a.id).collect();
        let farm = [1.0, 0.0, 300.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        life.sync_domestic(7, &farm, Vec2::ZERO, &[], &|_| Some(1.0));
        assert_eq!(count(&life, SHEEP), 7);
        assert!(before.iter().eq(life.animals[..before.len()].iter().map(|a| &a.id)));
        life.leave(7);
        assert_eq!(count(&life, SHEEP), 5);
        life.sync_domestic(OWN, &buildings[..10], Vec2::ZERO, &[], &|_| Some(1.0));
        assert_eq!(
            count(&life, CHICKEN),
            0,
            "the house is gone, and its hens with it"
        );
        // another one is built, and the herd in the pasture does not move for it
        let herd = |life: &Wildlife| -> Vec<(u32, Vec2)> {
            life.animals.iter().filter(|a| a.species != CHICKEN).map(|a| (a.id, a.at)).collect()
        };
        let before = herd(&life);
        life.sync_domestic(OWN, &buildings, Vec2::ZERO, &[], &|_| Some(1.0));
        assert_eq!((count(&life, CHICKEN), herd(&life)), (2, before));
    }

    #[test]
    fn some_houses_have_a_dog_and_some_a_cat() {
        let of = |pet| (0..400).filter(|&i| pet_of(i as f32 * 2.0, (i % 17) as f32 * 3.0) == Some(pet)).count();
        assert!((25..80).contains(&of(DOG)) && (60..150).contains(&of(CAT)), "{} {}", of(DOG), of(CAT));
    }

    #[test]
    fn a_dog_comes_along_and_does_not_run_away() {
        let mut life = Wildlife::default();
        let mut dog = life.make(DOG, Vec2::ZERO, Vec2::ZERO, 8.0, Some(OWN));
        dog.along = 20.0;
        life.animals.push(dog);
        for i in 0..150 {
            life.update(0.1, &mut [Vec2::new(6.0 + i as f32 * 0.05, 0.0)], Vec2::ZERO, &|_| Some(1.0));
        }
        assert!(life.animals[0].at.distance(Vec2::new(13.5, 0.0)) < 4.0, "{}", life.animals[0].at);
    }

    #[test]
    fn game_runs_from_people() {
        let mut life = Wildlife::default();
        let deer = life.make(DEER, Vec2::ZERO, Vec2::ZERO, 12.0, None);
        life.animals.push(deer);
        let flat = |_: Vec2| Some(5.0);
        for _ in 0..30 {
            life.update(0.05, &mut [Vec2::new(3.0, 0.0)], Vec2::ZERO, &flat);
        }
        assert!(
            life.animals[0].at.x < -1.0,
            "it ran away from the person: {:?}",
            life.animals[0].at
        );
    }

    /// Runs with a hunter close behind until this many steps have passed.
    fn chase(life: &mut Wildlife, steps: usize, mut each: impl FnMut(&Animal)) {
        let flat = |_: Vec2| Some(5.0);
        for i in 0..steps {
            let behind = Vec2::from_angle(i as f32 * 0.013) * 4.0;
            let hunters: Vec<Vec2> = life.animals.iter().map(|a| a.at + behind).collect();
            life.update(0.03, &mut hunters.clone(), Vec2::ZERO, &flat);
            life.animals.iter().for_each(&mut each);
        }
    }

    #[test]
    fn no_animal_goes_through_a_wall() {
        let mut life = Wildlife::default();
        let corners = [(-15.0, -15.0), (15.0, -15.0), (15.0, 15.0), (-15.0, 15.0)].map(Vec2::from);
        for i in 0..4 {
            life.barriers.wall(corners[i], corners[(i + 1) % 4], 0.6);
        }
        // some inside the walls, some outside
        for species in [DEER, BOAR, RABBIT, SHEEP] {
            for at in [Vec2::new(5.0, 3.0), Vec2::new(-8.0, 6.0), Vec2::new(25.0, 4.0)] {
                let animal = life.make(species, at, at, 12.0, None);
                life.animals.push(animal);
            }
        }
        let inside: Vec<bool> = life.animals.iter().map(|a| a.at.abs().max_element() < 15.0).collect();
        let first = life.animals[0].id;
        let mut ran = vec![0.0; life.animals.len()];
        let mut last: Vec<Vec2> = life.animals.iter().map(|a| a.at).collect();
        chase(&mut life, 4000, |a| {
            let i = (a.id - first) as usize;
            assert_eq!(a.at.abs().max_element() < 15.0, inside[i], "animal {i} crossed the wall at {}", a.at);
            ran[i] += a.at.distance(last[i]);
            last[i] = a.at;
        });
        // and they do not just stand still before it either
        assert!(ran.iter().all(|&far| far > 60.0), "{ran:?}");
    }

    #[test]
    fn an_animal_leaves_a_place_where_something_was_built() {
        let mut life = Wildlife::default();
        let deer = life.make(DEER, Vec2::ZERO, Vec2::ZERO, 12.0, None);
        life.animals.push(deer);
        life.barriers.wall(Vec2::new(-3.0, 0.0), Vec2::new(3.0, 0.0), 1.5);
        for _ in 0..60 {
            life.update(0.05, &mut [], Vec2::ZERO, &|_| Some(5.0));
        }
        assert!(!life.barriers.block(life.animals[0].at, 0.1), "{}", life.animals[0].at);
    }

    #[test]
    fn a_startled_deer_gets_up_to_speed_in_a_few_strides_and_turns_in_a_curve() {
        let mut life = Wildlife::default();
        let mut deer = life.make(DEER, Vec2::ZERO, Vec2::ZERO, 12.0, None);
        deer.yaw = 0.0;
        life.animals.push(deer);
        let (mut last, mut speeds) = (life.animals[0].clone(), Vec::new());
        for _ in 0..180 {
            let hunter = life.animals[0].at + Vec2::new(5.0, 0.0);
            life.update(1.0 / 60.0, &mut [hunter], Vec2::ZERO, &|_| Some(5.0));
            let a = &life.animals[0];
            assert!((a.speed - last.speed).abs() * 60.0 < 16.0, "{} after {}", a.speed, last.speed);
            assert!((a.yaw - last.yaw).abs() * 60.0 < 4.6, "it turned {} at once", a.yaw - last.yaw);
            speeds.push(a.speed);
            last = a.clone();
        }
        assert!(speeds[12] < 4.0 && speeds[179] > 8.5, "{} {}", speeds[12], speeds[179]);
    }

    #[test]
    fn animals_that_graze_take_a_step_now_and_then() {
        let mut life = Wildlife::default();
        for i in 0..6 {
            let at = Vec2::new(i as f32 * 10.0, 0.0);
            let mut sheep = life.make(SHEEP, at, at, 5.0, Some(OWN));
            sheep.timer = 1000.0;
            life.animals.push(sheep);
        }
        for _ in 0..600 {
            life.update(0.05, &mut [], Vec2::ZERO, &|_| Some(5.0));
        }
        for (i, a) in life.animals.iter().enumerate() {
            let far = a.at.distance(Vec2::new(i as f32 * 10.0, 0.0));
            assert!(a.state == State::Graze && (0.3..7.0).contains(&far), "sheep {i} went {far} m");
        }
    }

    #[test]
    fn an_animal_is_drawn_finer_the_nearer_it_is_and_does_not_flicker() {
        assert_eq!([5.0, 30.0, 60.0].map(|far| level(Quality::Medium, far, None)), [Some(0), Some(1), None]);
        assert_eq!([5.0, 30.0].map(|far| level(Quality::Low, far, None)), [Some(1), None]);
        for tier in [Quality::Low, Quality::Medium, Quality::High] {
            for tenth in 0..1300 {
                let at = tenth as f32 / 10.0;
                let first = level(tier, at, None);
                assert_eq!(level(tier, at + 0.5, first), first, "{at}");
            }
        }
    }
}
