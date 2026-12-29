//! Flames, smoke and dust (the browser's `fx.ts` `Effects2`): burning buildings and grass
//! throw flames and a leaning column of smoke, the nearest fire lights its surroundings, and
//! stones land in a burst of dust. Each kind of particle is a pool drawn as one mesh of
//! camera-facing quads, rebuilt every frame from the living particles only.

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    image::ImageSampler,
    light::NotShadowCaster,
    prelude::*,
    render::render_resource::{Extent3d, PrimitiveTopology, TextureDimension, TextureFormat},
};

use crate::{
    gpu_effects::{Burst, Kind},
    graphics::Quality,
    scene::{Graphics, WorldScene},
    session::Session,
};

/// The way the wind blows (the browser's `WIND`): smoke leans with it.
const WIND: Vec2 = Vec2::new(0.925_7, 0.378_7);
const FLAME_CAPACITY: usize = 2600;
const SMOKE_CAPACITY: usize = 1800;
const DUST_CAPACITY: usize = 500;

pub(crate) struct EffectsPlugin;

impl Plugin for EffectsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Effects>()
            .add_systems(Startup, prepare)
            .add_systems(PostStartup, apply_budget)
            .add_systems(
                Update,
                (
                    apply_budget.run_if(
                        resource_changed::<Quality>
                            .or_else(resource_changed::<crate::renderer_options::RendererOptions>)
                            .or_else(resource_changed::<crate::settings::Prefs>),
                    ),
                    tag_chimneys,
                    chimneys.run_if(|graphics: Res<Graphics>| graphics.software),
                    falling_leaves.run_if(|graphics: Res<Graphics>| graphics.software),
                    burn,
                    wounds,
                    draw,
                )
                    .chain(),
            );
    }
}

fn falling_leaves(
    time: Res<crate::simclock::SimClock>,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    session: Option<NonSend<Session>>,
    camera: Option<Single<&Transform, With<Camera3d>>>,
    forest: Option<Res<crate::forest::Forest>>,
    scene: Res<WorldScene>,
    mut effects: ResMut<Effects>,
    mut cooldown: Local<f32>,
) {
    let (Some(session), Some(camera), Some(forest)) = (session, camera, forest) else {
        return;
    };
    if options.resolve(*quality, &graphics, crate::renderer_options::Group::Effects)
        != Quality::Ultra
        || !session.is_running()
    {
        return;
    }
    let autumn = crate::atmosphere::autumn(session.world().tick());
    if autumn < 0.1 {
        return;
    }
    *cooldown -= time.delta_secs();
    if *cooldown > 0.0 {
        return;
    }
    *cooldown = 0.22 / autumn;
    let trees = forest.trees_near(camera.translation.xz(), 36.0);
    if trees.is_empty() {
        return;
    }
    let index = (effects.random() * trees.len() as f32) as usize;
    let Some(&tree) = trees.get(index) else {
        return;
    };
    let Some(ground) = scene.ground().height(tree) else {
        return;
    };
    let leaf = effects.random();
    let at = Vec3::new(
        tree.x + (leaf - 0.5) * 2.0,
        ground + 3.2 + leaf * 2.8,
        tree.y,
    );
    effects.dust.emit(
        at,
        Vec3::new(WIND.x * 2.1, -0.3, WIND.y * 2.1),
        2.3,
        0.24,
        0.12,
        [0.55 + leaf * 0.27, 0.15 + leaf * 0.27, 0.035],
        0.88,
    );
}

/// One pool of particles: where each is, how it moves, how long it lives, and how its size
/// and colour run over its life.
struct Pool {
    capacity: usize,
    gravity: f32,
    drag: f32,
    live: Vec<Particle>,
    cursor: usize,
}

#[derive(Clone, Copy)]
struct Particle {
    at: Vec3,
    velocity: Vec3,
    age: f32,
    life: f32,
    size: (f32, f32),
    colour: [f32; 3],
    alpha: f32,
}

impl Pool {
    fn new(capacity: usize, gravity: f32, drag: f32) -> Self {
        Self {
            capacity,
            gravity,
            drag,
            live: Vec::with_capacity(capacity),
            cursor: 0,
        }
    }

    /// (with the smoke switched off there is room for none)
    fn limit(&mut self, capacity: usize) {
        self.capacity = capacity;
        self.live.truncate(capacity);
        self.cursor = self.cursor.checked_rem(capacity).unwrap_or(0);
    }

    #[allow(clippy::too_many_arguments)]
    fn emit(
        &mut self,
        at: Vec3,
        velocity: Vec3,
        life: f32,
        s0: f32,
        s1: f32,
        colour: [f32; 3],
        alpha: f32,
    ) {
        if self.capacity == 0 {
            return;
        }
        let particle = Particle {
            at,
            velocity,
            age: 0.0,
            life,
            size: (s0, s1),
            colour,
            alpha,
        };
        if self.live.len() < self.capacity {
            self.live.push(particle);
        } else {
            let i = self.cursor % self.capacity;
            self.live[i] = particle;
            self.cursor += 1;
        }
    }

    fn update(&mut self, dt: f32) {
        let drag = 1.0 - self.drag * dt;
        let gravity = self.gravity * dt;
        self.live.retain_mut(|p| {
            p.age += dt;
            if p.age >= p.life {
                return false;
            }
            p.velocity *= drag;
            p.at += p.velocity * dt;
            p.velocity.y += gravity;
            true
        });
    }

    /// Camera-facing quads for every living particle, fading in over the first 15% of its life
    /// and out over the rest (as the browser's points do).
    fn mesh(&self, right: Vec3, up: Vec3) -> Mesh {
        let n = self.live.len();
        let mut positions = Vec::with_capacity(n * 4);
        let mut colours = Vec::with_capacity(n * 4);
        let mut uvs = Vec::with_capacity(n * 4);
        let mut indices = Vec::with_capacity(n * 6);
        for (k, p) in self.live.iter().enumerate() {
            let u = p.age / p.life;
            let half = (p.size.0 + (p.size.1 - p.size.0) * u) * 0.5;
            let fade = if u < 0.15 {
                u / 0.15
            } else {
                1.0 - (u - 0.15) / 0.85
            };
            let (r, h) = (right * half, up * half);
            positions.extend(
                [p.at - r - h, p.at + r - h, p.at + r + h, p.at - r + h].map(|v| v.to_array()),
            );
            let colour = [p.colour[0], p.colour[1], p.colour[2], p.alpha * fade];
            colours.extend([colour; 4]);
            uvs.extend([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]);
            let b = (k * 4) as u32;
            indices.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
        }
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(bevy::mesh::Indices::U32(indices))
    }
}

/// The three pools, a little randomness, and how many particles each fire owes.
#[derive(Resource)]
pub(crate) struct Effects {
    flames: Pool,
    smoke: Pool,
    dust: Pool,
    owed: Vec<f32>,
    seed: u32,
    time: f32,
    density: f32,
    blood: Vec<Vec3>,
    gpu: bool,
    bursts: Vec<Burst>,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            flames: Pool::new(FLAME_CAPACITY, 3.0, 0.8),
            smoke: Pool::new(SMOKE_CAPACITY, 0.8, 0.4),
            dust: Pool::new(DUST_CAPACITY, -3.0, 1.4),
            owed: Vec::new(),
            seed: 0x6669_7265,
            time: 0.0,
            density: 1.0,
            blood: Vec::new(),
            gpu: false,
            bursts: Vec::new(),
        }
    }
}

fn apply_budget(
    prefs: Res<crate::settings::Prefs>,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    gpu: Res<crate::gpu_effects::GpuParticles>,
    mut effects: ResMut<Effects>,
) {
    effects.gpu = gpu.0;

    let density = if prefs.smoke {
        options
            .resolve(*quality, &graphics, crate::renderer_options::Group::Effects)
            .particle_density()
    } else {
        0.0
    };
    effects.density = density;
    effects
        .flames
        .limit((FLAME_CAPACITY as f32 * density) as usize);
    effects
        .smoke
        .limit((SMOKE_CAPACITY as f32 * density) as usize);
    effects
        .dust
        .limit((DUST_CAPACITY as f32 * density) as usize);
}

impl Effects {
    fn count(&self, base: usize) -> usize {
        (base as f32 * self.density).round() as usize
    }

    fn random(&mut self) -> f32 {
        self.seed = self
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / 16_777_216.0
    }

    /// A puff of the thin plume over an open fire (camps.ts `update`).
    pub(crate) fn hearth_smoke(&mut self, at: Vec3) {
        let (jx, jz) = (self.random() - 0.5, self.random() - 0.5);
        let up = 1.0 + self.random() * 0.5;
        self.smoke.emit(
            at,
            Vec3::new(jx * 0.3, up, jz * 0.3),
            3.5,
            0.6,
            2.6,
            [0.42, 0.4, 0.38],
            0.35,
        );
    }

    /// The thick black smoke over the camp a raid sets out from, fourteen puffs a second.
    pub(crate) fn beacon_smoke(&mut self, at: Vec3, dt: f32) {
        if self.random() >= dt * 14.0 {
            return;
        }
        let mut off = || self.random() - 0.5;
        let (x, z, vx, vz) = (off() * 2.0, off() * 2.0, off() * 0.6, off() * 0.6);
        let up = 3.0 + self.random() * 1.5;
        self.smoke.emit(
            at + Vec3::new(x, 0.0, z),
            Vec3::new(vx, up, vz),
            7.0,
            2.0,
            7.0,
            [0.1, 0.09, 0.09],
            0.7,
        );
    }

    pub(crate) fn take_gpu_bursts(&mut self) -> Vec<Burst> {
        std::mem::take(&mut self.bursts)
    }

    fn gpu(&mut self, kind: Kind, at: Vec3, count: u32, kick: Vec3) -> bool {
        if !self.gpu {
            return false;
        }
        if self.bursts.len() < 96 {
            self.bursts.push(Burst {
                kind,
                at,
                count,
                kick,
            });
        }
        true
    }

    pub(crate) fn wheel_spray(&mut self, at: Vec3, kick: Vec3, wetness: f32) {
        let kind = if wetness > 0.25 {
            Kind::Mud
        } else {
            Kind::Dust
        };
        self.gpu(kind, at, 4, kick);
    }

    /// A stone lands (or something heavy falls): dust thrown up and out, with a few flames
    /// when `big`.
    pub(crate) fn burst(&mut self, at: Vec3, big: bool) {
        let at = at + Vec3::Y * 0.3;
        if self.gpu(Kind::Dust, at, if big { 35 } else { 8 }, Vec3::Y * 2.2) {
            if big {
                self.gpu(Kind::Embers, at, 9, Vec3::Y * 1.1);
            }
            return;
        }
        for i in 0..self.count(if big { 40 } else { 8 }) {
            let a = self.random() * std::f32::consts::TAU;
            let s = 1.0 + self.random() * 4.0;
            let up = 2.0 + self.random() * 4.0;
            let life = 1.2 + self.random() * 1.2;
            self.dust.emit(
                at,
                Vec3::new(a.cos() * s, up, a.sin() * s),
                life,
                1.2,
                3.2,
                [0.45, 0.38, 0.3],
                0.7,
            );
            if big && i % 3 == 0 {
                let up = 2.0 + self.random() * 3.0;
                self.flames.emit(
                    at,
                    Vec3::new(a.cos() * s * 0.5, up, a.sin() * s * 0.5),
                    0.6,
                    1.4,
                    0.4,
                    [1.0, 0.55, 0.15],
                    0.9,
                );
            }
        }
    }

    /// A boss's slam (`ground` is the ground where he struck): a ring of dust and small stones
    /// thrown outward.
    pub(crate) fn slam(&mut self, ground: Vec3, reach: f32) {
        let at = ground + Vec3::Y * 0.3;
        let ring = self.count(44);
        for i in 0..ring {
            let a = i as f32 / ring as f32 * std::f32::consts::TAU + self.random() * 0.1;
            let s = reach * (1.2 + self.random() * 0.8);
            let (up, life) = (0.6 + self.random() * 1.4, 0.7 + self.random() * 0.5);
            let v = Vec3::new(a.cos() * s, up, a.sin() * s);
            self.dust
                .emit(at, v, life, 0.8, 2.6, [0.5, 0.42, 0.33], 0.8);
        }
        for _ in 0..self.count(8) {
            let (a, s) = (
                self.random() * std::f32::consts::TAU,
                2.0 + self.random() * 3.0,
            );
            let v = Vec3::new(a.cos() * s, 3.0 + self.random() * 3.0, a.sin() * s);
            self.dust
                .emit(at, v, 0.6, 0.3, 0.15, [0.4, 0.37, 0.33], 1.0);
        }
    }

    /// A wall section or siege tower comes down: a column of dust, chunks thrown out, and a
    /// pall of smoke over the rubble.
    pub(crate) fn collapse(&mut self, ground: Vec3, reach: f32) {
        let at = ground + Vec3::Y * 0.4;
        if self.gpu(Kind::Dust, at, 48, Vec3::Y * 3.2) {
            self.gpu(Kind::Smoke, at, 18, Vec3::Y * 0.6);
            return;
        }
        for _ in 0..self.count(36) {
            let (a, s) = (
                self.random() * std::f32::consts::TAU,
                reach * (0.3 + self.random() * 0.9),
            );
            let from = at + Vec3::new(a.cos() * 0.8, 0.0, a.sin() * 0.8);
            let v = Vec3::new(
                a.cos() * s * 0.5,
                3.0 + self.random() * 4.5,
                a.sin() * s * 0.5,
            );
            let life = 1.6 + self.random() * 1.4;
            self.dust
                .emit(from, v, life, 0.9, 3.4, [0.5, 0.45, 0.38], 0.75);
        }
        for _ in 0..self.count(14) {
            let (a, s) = (
                self.random() * std::f32::consts::TAU,
                2.5 + self.random() * 4.0,
            );
            let v = Vec3::new(a.cos() * s, 4.0 + self.random() * 4.0, a.sin() * s);
            let life = 0.9 + self.random() * 0.5;
            self.dust.emit(
                at + Vec3::Y * 0.6,
                v,
                life,
                0.35,
                0.2,
                [0.42, 0.38, 0.33],
                1.0,
            );
        }
        for _ in 0..self.count(12) {
            let from = at
                + Vec3::new(
                    (self.random() - 0.5) * 3.0,
                    0.5,
                    (self.random() - 0.5) * 3.0,
                );
            let v = Vec3::new(
                (self.random() - 0.5) * 0.8,
                1.2 + self.random() * 1.4,
                (self.random() - 0.5) * 0.8,
            );
            let life = 3.2 + self.random() * 1.6;
            self.smoke
                .emit(from, v, life, 1.4, 4.2, [0.36, 0.34, 0.32], 0.5);
        }
    }

    /// A warlord's horn: a ring of gold light spreading out over the field.
    pub(crate) fn horn(&mut self, ground: Vec3, reach: f32) {
        let at = ground + Vec3::Y * 1.6;
        let life = 1.1;
        let ring = self.count(70);
        for i in 0..ring {
            let a = i as f32 / ring as f32 * std::f32::consts::TAU;
            let s = reach / life * 0.9;
            let v = Vec3::new(a.cos() * s, 0.2, a.sin() * s);
            self.flames
                .emit(at, v, life, 1.5, 0.7, [1.0, 0.78, 0.28], 0.55);
        }
    }

    /// An upgrade is finished: gold sparks rise all round the foot of the building.
    pub(crate) fn raised(&mut self, ground: Vec3, reach: f32) {
        let sparks = self.count(64);
        for i in 0..sparks {
            let a = (i as f32 + self.random()) / sparks as f32 * std::f32::consts::TAU;
            let out = reach * (0.85 + self.random() * 0.3);
            let from = ground + Vec3::new(a.cos() * out, 0.3 + self.random() * 0.8, a.sin() * out);
            let v = Vec3::new(a.cos() * 0.25, 2.2 + self.random() * 2.6, a.sin() * 0.25);
            let life = 1.1 + self.random() * 0.9;
            self.flames.emit(from, v, life, 0.42, 0.08, [1.0, 0.8, 0.34], 0.85);
        }
    }

    /// A crossbow bolt strikes home: bright sparks off mail thrown back the way it came, and a
    /// puff of grit.
    pub(crate) fn bolt_hit(&mut self, at: Vec3, from: Vec3) {
        let back = (from - at).xz().normalize_or(Vec2::X);
        if self.gpu(
            Kind::Embers,
            at,
            6,
            Vec3::new(back.x * 2.8, 0.2, back.y * 2.8),
        ) {
            return;
        }
        for _ in 0..self.count(6) {
            let s = 2.0 + self.random() * 3.0;
            let side = (self.random() - 0.5) * 2.4;
            let v = Vec3::new(
                (back.x - back.y * side) * s,
                1.0 + self.random() * 2.0,
                (back.y + back.x * side) * s,
            );
            let life = 0.12 + self.random() * 0.1;
            self.flames
                .emit(at, v, life, 0.18, 0.05, [1.0, 0.85, 0.45], 1.0);
        }
        let v = Vec3::new(back.x * 0.6, 0.5, back.y * 0.6);
        self.dust
            .emit(at - Vec3::Y * 0.3, v, 0.5, 0.5, 1.2, [0.45, 0.4, 0.34], 0.6);
    }

    /// Embers rising off an enraged boss (a few times a second).
    pub(crate) fn rage(&mut self, at: Vec3) {
        if self.gpu(Kind::Embers, at, 3, Vec3::Y * 0.7) {
            return;
        }
        for _ in 0..self.count(3) {
            let from = at
                + Vec3::new(
                    (self.random() - 0.5) * 1.6,
                    self.random() * 1.8,
                    (self.random() - 0.5) * 1.6,
                );
            let v = Vec3::new(
                (self.random() - 0.5) * 0.6,
                1.2 + self.random() * 1.2,
                (self.random() - 0.5) * 0.6,
            );
            let red = 0.18 + self.random() * 0.2;
            self.flames
                .emit(from, v, 0.7, 0.9, 0.2, [1.0, red, 0.05], 0.8);
        }
    }

    /// A blow landing on a soldier: a few specks of blood and dust at chest height (more when
    /// it kills).
    pub(crate) fn take_blood(&mut self) -> Vec<Vec3> {
        std::mem::take(&mut self.blood)
    }

    pub(crate) fn hit(&mut self, at: Vec3, killed: bool) {
        if self.blood.len() < 80 {
            self.blood.push(at);
        }
        self.bleed(at, if killed { 14 } else { 6 }, Vec3::ZERO);
    }

    /// Drops of blood that fly off this way.
    pub(crate) fn bleed(&mut self, at: Vec3, drops: u32, way: Vec3) {
        if self.gpu(Kind::Blood, at, drops, way) {
            return;
        }
        for i in 0..self.count(drops as usize) {
            let (a, s) = (
                self.random() * std::f32::consts::TAU,
                0.6 + self.random() * 1.6,
            );
            let v = way + Vec3::new(a.cos() * s, 0.8 + self.random() * 1.6, a.sin() * s);
            let life = 0.5 + self.random() * 0.4;
            let colour = if i % 3 == 0 && way == Vec3::ZERO {
                [0.5, 0.4, 0.3]
            } else {
                [0.6, 0.08, 0.06]
            };
            self.dust.emit(at, v, life, 0.22, 0.5, colour, 0.85);
        }
    }

    /// A trail puff behind a flying stone or fire arrow.
    pub(crate) fn trail(&mut self, at: Vec3, fire: bool) {
        if self.gpu(Kind::Trail, at, 2, Vec3::ZERO) {
            if fire {
                self.gpu(Kind::Embers, at, 2, Vec3::ZERO);
            }
            return;
        }
        if fire {
            self.flames
                .emit(at, Vec3::Y * 0.5, 0.35, 0.6, 0.1, [1.0, 0.55, 0.15], 0.9);
            self.smoke
                .emit(at, Vec3::Y * 0.4, 1.2, 0.5, 2.0, [0.2, 0.2, 0.2], 0.3);
        } else {
            self.smoke
                .emit(at, Vec3::Y * 0.2, 0.8, 0.5, 1.4, [0.3, 0.28, 0.26], 0.4);
        }
    }

    /// A bucket of water thrown onto a burning building: droplets in an arc and a puff of
    /// steam where they land.
    pub(crate) fn water(&mut self, from: Vec3, to: Vec3) {
        let (t, g) = (0.75, 3.0);
        for _ in 0..self.count(16) {
            let jx = (self.random() - 0.5) * 1.4;
            let jz = (self.random() - 0.5) * 1.4;
            let lift = self.random() * 0.8;
            self.dust.emit(
                from,
                Vec3::new(
                    (to.x - from.x + jx) / t,
                    (to.y - from.y) / t + 0.5 * g * t + lift,
                    (to.z - from.z + jz) / t,
                ),
                t + 0.1,
                0.45,
                0.25,
                [0.55, 0.75, 0.95],
                0.85,
            );
        }
        for _ in 0..self.count(9) {
            let dx = (self.random() - 0.5) * 1.4;
            let dz = (self.random() - 0.5) * 1.4;
            let up = 1.2 + self.random();
            self.smoke.emit(
                to + Vec3::new(dx, 0.0, dz),
                Vec3::new(0.0, up, 0.0),
                1.6,
                1.0,
                3.6,
                [0.9, 0.92, 0.95],
                0.4,
            );
        }
    }
}

#[derive(Component)]
struct Layer(u8);

/// Fires in villages farther off than this are not drawn.
pub(crate) const FIRES_SEEN: f32 = 600.0;

/// The mouth of a chimney in a building model (an empty node the model export names `smoke`).
#[derive(Component)]
pub(crate) struct Chimney;

fn tag_chimneys(mut commands: Commands, named: Query<(Entity, &Name), Added<Name>>) {
    for (entity, name) in &named {
        if name.as_str() == "smoke" {
            commands.entity(entity).insert(Chimney);
        }
    }
}

/// Working buildings near the camera puff smoke from their chimneys a few times a second, a
/// light grey that leans with the wind (the browser's `Buildings.update`).
fn chimneys(
    time: Res<crate::simclock::SimClock>,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    camera: Option<Single<&Transform, With<Camera3d>>>,
    chimneys: Query<(&GlobalTransform, &InheritedVisibility), With<Chimney>>,
    mut effects: ResMut<Effects>,
    mut since: Local<f32>,
) {
    let (Some(session), Some(camera)) = (session, camera) else {
        return;
    };
    *since += time.delta_secs() * effects.density;
    if *since < 0.28 || chimneys.is_empty() {
        return;
    }
    *since %= 0.28;
    let origin = scene.ground().origin();
    let working: Vec<(Vec2, bool)> = session
        .world()
        .buildings_flat()
        .chunks_exact(10)
        .map(|b| (Vec2::new(b[2], b[3]) - origin, b[6] == 0.0))
        .collect();
    let eye = camera.translation.xz();
    for (at, shown) in &chimneys {
        let at = at.translation();
        if !shown.get() || at.xz().distance_squared(eye) > 260.0 * 260.0 {
            continue;
        }
        // the building the chimney belongs to: the nearest centre
        let works = working
            .iter()
            .min_by(|a, b| {
                a.0.distance_squared(at.xz())
                    .total_cmp(&b.0.distance_squared(at.xz()))
            })
            .is_some_and(|&(centre, on)| on && centre.distance(at.xz()) < 14.0);
        if !works {
            continue;
        }
        let lean = 0.3 + effects.random() * 0.3;
        let (jx, jz) = (effects.random() - 0.5, effects.random() - 0.5);
        let (ox, oz) = (effects.random() - 0.5, effects.random() - 0.5);
        let up = 0.9 + effects.random() * 0.5;
        effects.smoke.emit(
            at + Vec3::new(ox * 0.2, 0.0, oz * 0.2),
            Vec3::new(WIND.x * lean + jx * 0.15, up, WIND.y * lean + jz * 0.15),
            5.0,
            0.8,
            5.3,
            [0.62, 0.6, 0.58],
            0.5,
        );
    }
}

#[derive(Component)]
struct FireLight;

fn sprite() -> Image {
    const SIZE: u32 = 64;
    let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let d = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / SIZE as f32 * 2.0 - Vec2::ONE;
            // the browser's point: solid in the middle, soft to the rim
            let t = ((d.length() - 0.15) / 0.85).clamp(0.0, 1.0);
            let a = 1.0 - t * t * (3.0 - 2.0 * t);
            data.extend([255, 255, 255, (a * 255.0) as u8]);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

fn prepare(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    if session.is_none() {
        return;
    }
    let sprite = images.add(sprite());
    for (layer, alpha_mode) in [
        (0u8, AlphaMode::Blend),
        (1, AlphaMode::Blend),
        (2, AlphaMode::Add),
    ] {
        commands.spawn((
            Layer(layer),
            Mesh3d(meshes.add(Rectangle::new(1.0, 1.0))),
            Visibility::Hidden,
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color_texture: Some(sprite.clone()),
                unlit: true,
                alpha_mode,
                double_sided: true,
                cull_mode: None,
                fog_enabled: true,
                ..default()
            })),
            Transform::IDENTITY,
            NoFrustumCulling,
            NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ));
    }
    commands.spawn((
        FireLight,
        PointLight {
            color: Color::srgb_u8(255, 122, 42),
            intensity: 0.0,
            range: 34.0,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::IDENTITY,
    ));
}

/// Every fire of the village (`World::fires_flat`: kind, x, y, radius) throws flames and
/// smoke at a rate that falls off with distance; the nearest lights its surroundings.
/// Those of the other villages burn too.
fn burn(
    time: Res<crate::simclock::SimClock>,
    graphics: Res<Graphics>,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    camera: Option<Single<&Transform, With<Camera3d>>>,
    mut effects: ResMut<Effects>,
    mut light: Option<
        Single<(&mut PointLight, &mut Transform), (With<FireLight>, Without<Camera3d>)>,
    >,
) {
    let (Some(session), Some(camera)) = (session, camera) else {
        return;
    };
    let dt = time.delta_secs().min(0.1);
    effects.time += dt;
    let ground = scene.ground();
    let origin = ground.origin();
    let eye = camera.translation;
    let fires = session.rows_near(eye.xz() + origin, FIRES_SEEN, game_core::World::fires_flat);
    let count = fires.len() / 4;
    effects.owed.resize(count, 0.0);
    let mut nearest: Option<(f32, Vec3, f32)> = None;
    for (i, fire) in fires.chunks_exact(4).enumerate() {
        let building = fire[0] == 0.0;
        let at = Vec2::new(fire[1], fire[2]) - origin;
        let radius = fire[3];
        let Some(gy) = ground.height_afar(at) else {
            continue;
        };
        let centre = Vec3::new(at.x, gy, at.y);
        let distance = centre.distance(eye).max(1.0);
        if nearest.is_none_or(|(d, ..)| distance < d) {
            nearest = Some((distance, centre, radius));
        }
        if !graphics.software {
            continue;
        }
        let rate = if building { 70.0 } else { 24.0 + radius * 8.0 } * (150.0 / distance).min(1.0);
        effects.owed[i] += rate * dt * effects.density;
        while effects.owed[i] >= 1.0 {
            effects.owed[i] -= 1.0;
            let a = effects.random() * std::f32::consts::TAU;
            let r = effects.random().sqrt() * if building { radius * 0.8 } else { radius };
            let spot = at + Vec2::new(a.cos(), a.sin()) * r;
            let y = if building {
                gy + 1.2 + effects.random() * 3.6
            } else {
                ground.height_afar(spot).unwrap_or(gy) + 0.3 + effects.random() * 1.2
            };
            let p = Vec3::new(spot.x, y, spot.y);
            let hot = effects.random();
            let (vx, vz) = (effects.random() - 0.5, effects.random() - 0.5);
            let up = 1.4 + effects.random() * 2.4;
            let life = 0.55 + effects.random() * 0.6;
            effects.flames.emit(
                p,
                Vec3::new(vx * 0.7, up, vz * 0.7),
                life,
                if building { 3.4 } else { 4.2 },
                0.6,
                [1.0, 0.35 + hot * 0.5, 0.05 + hot * 0.12],
                0.85,
            );
            if effects.random() < 0.55 {
                let lean = 0.6 + effects.random() * 0.6;
                let (jx, jz) = (effects.random() - 0.5, effects.random() - 0.5);
                let up = 1.6 + effects.random() * 1.2;
                let life = 3.0 + effects.random() * 2.5;
                effects.smoke.emit(
                    p + Vec3::Y * 1.4,
                    Vec3::new(WIND.x * lean + jx * 0.3, up, WIND.y * lean + jz * 0.7),
                    life,
                    3.2,
                    12.0,
                    [0.16, 0.15, 0.15],
                    0.55,
                );
            }
            if effects.random() < 0.05 {
                let (sx, sz) = (effects.random() - 0.5, effects.random() - 0.5);
                let up = 3.0 + effects.random() * 3.0;
                effects.flames.emit(
                    p,
                    Vec3::new(sx * 3.0, up, sz * 3.0),
                    0.9,
                    0.35,
                    0.1,
                    [1.0, 0.85, 0.3],
                    1.0,
                );
            }
        }
    }
    if let Some(light) = light.as_mut() {
        let (light, transform) = &mut **light;
        match nearest {
            Some((_, centre, radius)) => {
                let t = effects.time;
                let flicker = 0.8 + (t * 17.0).sin() * 0.12 + (t * 31.0).sin() * 0.08;
                // the browser's 90 + 25 per unit of radius (candela) in lumens
                light.intensity =
                    (90.0 + radius * 25.0) * 4.0 * std::f32::consts::PI * 300.0 * flicker;
                transform.translation = centre + Vec3::Y * 3.5;
            }
            None => light.intensity = 0.0,
        }
    }
    effects.flames.update(dt);
    effects.smoke.update(dt);
    effects.dust.update(dt);
}

/// Soldiers struck in battle: blood and dust where a blow lands, more when it kills, and embers
/// off an enraged boss (army.ts `onHit`, fx.ts `rageSpark`).
fn wounds(
    time: Res<crate::simclock::SimClock>,
    marks: Res<crate::battle_view::Marks>,
    mut toll: ResMut<crate::fight::Toll>,
    mut effects: ResMut<Effects>,
    mut ember: Local<f32>,
    prefs: Res<crate::settings::Prefs>,
    mut fallen: ResMut<crate::remains::Fallen>,
    mut sound: Option<ResMut<crate::audio::Sound>>,
) {
    for (at, died) in toll.struck.drain(..) {
        effects.hit(at, died);
        if !prefs.gore {
            continue;
        }
        // twice more, each its own way, and what falls on the ground
        for k in 0..if died { 3 } else { 1 } {
            let a = effects.random() * std::f32::consts::TAU;
            let way = Vec3::new(a.cos(), 0.9, a.sin()) * (0.8 + effects.random() * 1.2);
            effects.bleed(at + Vec3::Y * 0.12 * k as f32, if died { 26 } else { 16 }, way);
            let far = 0.3 + effects.random() * if died { 1.3 } else { 0.8 };
            let size = 0.35 + effects.random() * if died { 0.75 } else { 0.4 };
            fallen.splash(at - Vec3::Y * 1.1 + Vec3::new(a.cos(), 0.0, a.sin()) * far, size, a, time.elapsed_secs());
        }
        if died && let Some(sound) = &mut sound {
            sound.play_at(crate::audio::Sfx::Gash, at);
        }
    }
    *ember -= time.delta_secs();
    if *ember <= 0.0 {
        *ember = 0.25;
        if let Some(boss) = marks.boss.filter(|boss| boss.enraged) {
            effects.rage(boss.at);
        }
    }
}

fn draw(
    effects: Res<Effects>,
    camera: Option<Single<&Transform, With<Camera3d>>>,
    mut layers: Query<(&Layer, &Mesh3d, &mut Visibility)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(camera) = camera else { return };
    let (right, up) = (camera.right().as_vec3(), camera.up().as_vec3());
    for (layer, mesh, mut visibility) in &mut layers {
        let pool = match layer.0 {
            0 => &effects.dust,
            1 => &effects.smoke,
            _ => &effects.flames,
        };
        if pool.live.is_empty() {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        visibility.set_if_neq(Visibility::Inherited);
        if let Some(mut target) = meshes.get_mut(&mesh.0) {
            *target = pool.mesh(right, up);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoke_can_be_switched_off_and_on_again() {
        let mut pool = Pool::new(4, 0.0, 0.0);
        let puff = |pool: &mut Pool| pool.emit(Vec3::ZERO, Vec3::Y, 1.0, 1.0, 2.0, [1.0; 3], 1.0);
        for _ in 0..7 {
            puff(&mut pool);
        }
        pool.limit(0);
        puff(&mut pool);
        pool.update(0.1);
        assert!(pool.live.is_empty());
        pool.limit(4);
        puff(&mut pool);
        assert_eq!(pool.live.len(), 1);
    }

    #[test]
    fn particles_rise_fade_and_die() {
        let mut pool = Pool::new(4, 0.0, 0.0);
        pool.emit(Vec3::ZERO, Vec3::Y, 1.0, 1.0, 2.0, [1.0; 3], 1.0);
        pool.update(0.5);
        assert_eq!(pool.live.len(), 1);
        assert!((pool.live[0].at.y - 0.5).abs() < 1e-4);
        let mesh = pool.mesh(Vec3::X, Vec3::Y);
        assert_eq!(mesh.count_vertices(), 4);
        pool.update(0.6);
        assert!(pool.live.is_empty(), "gone at the end of its life");
    }

    #[test]
    fn a_full_pool_reuses_its_oldest_slots() {
        let mut pool = Pool::new(2, 0.0, 0.0);
        for k in 0..5 {
            pool.emit(
                Vec3::splat(k as f32),
                Vec3::ZERO,
                1.0,
                1.0,
                1.0,
                [1.0; 3],
                1.0,
            );
        }
        assert_eq!(pool.live.len(), 2);
    }
}
