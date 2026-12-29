use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::{
        render_resource::{Extent3d, TextureDimension, TextureFormat},
        renderer::RenderDevice,
    },
};
use bevy_hanabi::prelude::*;

use crate::{
    atmosphere::SceneMotion,
    camera::Orbit,
    graphics::Quality,
    pbr_textures::AssetDirectory,
    scene::{Graphics, WorldScene},
    session::Session,
};

pub(crate) struct GpuWeatherPlugin;

impl Plugin for GpuWeatherPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(HanabiPlugin)
            .init_resource::<WeatherSources>()
            .init_resource::<GpuParticles>()
            .add_systems(Startup, prepare)
            .add_systems(Update, (sources, place_emitters).chain())
            .add_systems(PostUpdate, emit.after(EffectSystems::TickSpawners));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Smoke,
    Flame,
    Snow,
    Spray,
    Embers,
    Dust,
    Leaves,
    Pollen,
    Blood,
    Mud,
    Trail,
    WaterJet,
}

struct Style {
    kind: Kind,
    slots: usize,
    capacity: u32,
    life: f32,
    size: f32,
    growth: f32,
    colour: Vec3,
    opacity: f32,
    velocity: Vec3,
    spread: Vec3,
    region: Vec3,
    gravity: f32,
}

const STYLES: [Style; 12] = [
    Style {
        kind: Kind::WaterJet,
        slots: 6,
        capacity: 96,
        life: 0.74,
        size: 0.030,
        growth: 0.061,
        colour: Vec3::new(0.76, 0.91, 0.94),
        opacity: 0.53,
        velocity: Vec3::new(0.0, 1.18, 0.0),
        spread: Vec3::new(0.29, 0.63, 0.29),
        region: Vec3::new(0.041, 0.026, 0.041),
        gravity: -4.6,
    },
    Style {
        kind: Kind::Smoke,
        slots: 26,
        capacity: 256,
        life: 4.5,
        size: 0.62,
        growth: 5.2,
        colour: Vec3::new(0.61, 0.56, 0.52),
        opacity: 0.51,
        velocity: Vec3::new(0.31, 1.28, 0.15),
        spread: Vec3::new(0.42, 0.63, 0.42),
        region: Vec3::new(0.3, 0.22, 0.3),
        gravity: 0.13,
    },
    Style {
        kind: Kind::Flame,
        slots: 12,
        capacity: 256,
        life: 0.88,
        size: 0.36,
        growth: 1.45,
        colour: Vec3::new(2.9, 0.65, 0.11),
        opacity: 0.88,
        velocity: Vec3::new(0.10, 1.85, 0.11),
        spread: Vec3::new(0.86, 1.6, 0.76),
        region: Vec3::new(2.2, 0.75, 2.2),
        gravity: 0.7,
    },
    Style {
        kind: Kind::Snow,
        slots: 1,
        capacity: 8192,
        life: 8.5,
        size: 0.092,
        growth: 0.092,
        colour: Vec3::new(0.86, 0.93, 1.0),
        opacity: 0.88,
        velocity: Vec3::new(0.55, -1.35, 0.30),
        spread: Vec3::new(0.8, 0.6, 0.8),
        region: Vec3::new(56.0, 12.0, 56.0),
        gravity: -0.02,
    },
    Style {
        kind: Kind::Spray,
        slots: 11,
        capacity: 320,
        life: 0.70,
        size: 0.085,
        growth: 0.33,
        colour: Vec3::new(0.64, 0.80, 0.89),
        opacity: 0.5,
        velocity: Vec3::new(0.24, 0.75, 0.14),
        spread: Vec3::splat(1.2),
        region: Vec3::new(4.0, 0.07, 4.0),
        gravity: -2.7,
    },
    Style {
        kind: Kind::Embers,
        slots: 12,
        capacity: 256,
        life: 1.15,
        size: 0.046,
        growth: 0.022,
        colour: Vec3::new(4.0, 1.06, 0.25),
        opacity: 0.98,
        velocity: Vec3::new(0.2, 1.15, 0.1),
        spread: Vec3::splat(1.7),
        region: Vec3::new(1.2, 0.13, 1.2),
        gravity: -0.61,
    },
    Style {
        kind: Kind::Dust,
        slots: 12,
        capacity: 192,
        life: 1.63,
        size: 0.14,
        growth: 0.90,
        colour: Vec3::new(0.49, 0.40, 0.27),
        opacity: 0.42,
        velocity: Vec3::new(0.16, 0.19, 0.11),
        spread: Vec3::splat(0.51),
        region: Vec3::new(1.4, 0.18, 1.4),
        gravity: -0.07,
    },
    Style {
        kind: Kind::Leaves,
        slots: 1,
        capacity: 1536,
        life: 5.1,
        size: 0.19,
        growth: 0.17,
        colour: Vec3::new(0.65, 0.28, 0.073),
        opacity: 0.78,
        velocity: Vec3::new(0.9, -1.0, 0.43),
        spread: Vec3::splat(0.9),
        region: Vec3::new(44.0, 9.0, 44.0),
        gravity: 0.0,
    },
    Style {
        kind: Kind::Pollen,
        slots: 1,
        capacity: 1024,
        life: 5.2,
        size: 0.029,
        growth: 0.042,
        colour: Vec3::new(0.92, 0.82, 0.44),
        opacity: 0.64,
        velocity: Vec3::new(0.28, 0.09, 0.14),
        spread: Vec3::splat(0.29),
        region: Vec3::new(26.0, 3.2, 26.0),
        gravity: 0.0,
    },
    Style {
        kind: Kind::Blood,
        slots: 12,
        capacity: 128,
        life: 0.62,
        size: 0.055,
        growth: 0.040,
        colour: Vec3::new(0.52, 0.025, 0.016),
        opacity: 0.94,
        velocity: Vec3::Y,
        spread: Vec3::splat(1.0),
        region: Vec3::splat(0.12),
        gravity: -4.2,
    },
    Style {
        kind: Kind::Mud,
        slots: 8,
        capacity: 96,
        life: 0.64,
        size: 0.065,
        growth: 0.042,
        colour: Vec3::new(0.27, 0.17, 0.086),
        opacity: 0.82,
        velocity: Vec3::new(0.0, 0.8, 0.0),
        spread: Vec3::splat(1.25),
        region: Vec3::new(0.63, 0.05, 0.42),
        gravity: -3.4,
    },
    Style {
        kind: Kind::Trail,
        slots: 16,
        capacity: 72,
        life: 0.42,
        size: 0.092,
        growth: 0.31,
        colour: Vec3::new(0.53, 0.50, 0.45),
        opacity: 0.31,
        velocity: Vec3::new(0.0, 0.12, 0.0),
        spread: Vec3::splat(0.15),
        region: Vec3::splat(0.06),
        gravity: 0.0,
    },
];

#[derive(Component)]
struct Emitter {
    kind: Kind,
    slot: usize,
    owed: f32,
    next: u32,
    last: f32,
    lifetime: f32,
}

#[derive(Clone, Copy)]
struct Source {
    kind: Kind,
    at: Vec3,
    rate: f32,
    count: u32,
    wind: Vec3,
    illumination: Vec4,
}

#[derive(Clone, Copy)]
pub(crate) struct Burst {
    pub kind: Kind,
    pub at: Vec3,
    pub count: u32,
    pub kick: Vec3,
}

#[derive(Resource, Default)]
struct WeatherSources(Vec<Source>);

#[derive(Resource, Default)]
pub(crate) struct GpuParticles(pub(crate) bool);

fn alpha_atlas(frames: u32) -> Image {
    let n = 32;
    let side = n * frames;
    let mut alpha = Vec::new();
    for y in 0..side {
        for x in 0..side {
            let frame = x / n + y / n * frames;
            let p = (Vec2::new((x % n) as f32 + 0.5, (y % n) as f32 + 0.5) / n as f32) * 2.0
                - Vec2::ONE;
            let cloud = if frames == 1 {
                1.0
            } else {
                0.82 + 0.18
                    * (11.0 * p.x + 7.0 * p.y + frame as f32 * 0.29).sin()
                    * (9.0 * p.y - p.x * 4.5).sin()
            };
            let shape = (1.0 - p.length_squared()).max(0.0).powf(1.45);
            alpha.push((cloud * shape * 255.0) as u8);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        alpha,
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

fn prepare(
    mut commands: Commands,
    mut assets: ResMut<Assets<EffectAsset>>,
    mut images: ResMut<Assets<Image>>,
    directory: Res<AssetDirectory>,
    server: Res<AssetServer>,
    graphics: Res<Graphics>,
    device: Option<Res<RenderDevice>>,
    mut gpu: ResMut<GpuParticles>,
) {
    gpu.0 = !graphics.software && device.is_some_and(|device| device.limits().max_bind_groups >= 4);
    if !gpu.0 {
        return;
    }
    let circle = images.add(alpha_atlas(1));
    let smoke = if directory.0.join("fx/smoke.png").is_file() {
        server.load("fx/smoke.png")
    } else {
        images.add(alpha_atlas(4))
    };
    for style in STYLES {
        let smoke_animation = style.kind == Kind::Smoke;
        let writer = ExprWriter::new();
        let initial_wind = writer.add_property("wind", Vec3::ZERO.into());
        let wind = writer.prop(initial_wind);
        let light = writer.add_property("illumination", Vec4::ONE.into());
        let light = writer.prop(light).expr();
        let random = writer.rand(VectorType::VEC3F) - writer.lit(Vec3::splat(0.5));
        let velocity =
            (writer.lit(style.velocity) + random * writer.lit(style.spread) + wind).expr();
        let age = writer.lit(0.0).expr();
        let life = (writer.lit(style.life)
            * (writer.lit(0.8) + writer.rand(ScalarType::Float) * writer.lit(0.4)))
        .expr();
        let position = SetPositionBoxModifier {
            center: writer.lit(Vec3::ZERO).expr(),
            extent: writer.lit(style.region).expr(),
            dimension: ShapeDimension::Volume,
        };
        let accel = AccelModifier::new(writer.lit(Vec3::Y * style.gravity).expr());
        let sprite_index = ((writer.attr(Attribute::AGE) / writer.attr(Attribute::LIFETIME))
            * writer.lit(15.0))
        .cast(ScalarType::Int)
        .expr();
        let mut module = writer.finish();
        // Effects whose slots have the same names share the picture of whichever is drawn first (bevy_hanabi 0.20), so
        // the smoke's has a name of its own.
        module.add_texture_slot(if smoke_animation { "smoke" } else { "shape" }, SlotDimension::D2);
        let mut colours = bevy_hanabi::Gradient::new();
        colours.add_key(0.0, style.colour.extend(0.0));
        colours.add_key(0.16, style.colour.extend(style.opacity));
        colours.add_key(0.63, (style.colour * 0.86).extend(style.opacity * 0.64));
        colours.add_key(1.0, (style.colour * 0.75).extend(0.0));
        let mut sizes = bevy_hanabi::Gradient::new();
        sizes.add_key(0.0, Vec3::splat(style.size));
        sizes.add_key(1.0, Vec3::splat(style.growth));
        let mut effect = EffectAsset::new(
            style.capacity,
            SpawnerSettings::rate(0.0.into()).with_starts_active(false),
            module,
        )
        .with_simulation_condition(SimulationCondition::WhenVisible)
        .with_simulation_space(SimulationSpace::Global)
        .init(position)
        .init(SetAttributeModifier::new(Attribute::VELOCITY, velocity))
        .init(SetAttributeModifier::new(Attribute::AGE, age))
        .init(SetAttributeModifier::new(Attribute::LIFETIME, life))
        .init(SetAttributeModifier::new(Attribute::HDR_COLOR, light))
        .update(accel)
        .render(ParticleTextureModifier {
            texture_slot: 0,
            sample_mapping: ImageSampleMapping::ModulateOpacityFromR,
        })
        .render(ColorOverLifetimeModifier {
            gradient: colours,
            blend: ColorBlendMode::Modulate,
            mask: ColorBlendMask::RGBA,
        })
        .render(SizeOverLifetimeModifier {
            gradient: sizes,
            screen_space_size: false,
        })
        .render(OrientModifier::new(OrientMode::ParallelCameraDepthPlane));
        if smoke_animation {
            effect = effect
                .update(SetAttributeModifier::new(
                    Attribute::SPRITE_INDEX,
                    sprite_index,
                ))
                .render(FlipbookModifier {
                    sprite_grid_size: UVec2::splat(4),
                });
        }
        let handle = assets.add(effect);
        let image = if smoke_animation {
            smoke.clone()
        } else {
            circle.clone()
        };
        for slot in 0..style.slots {
            commands.spawn((
                Emitter {
                    kind: style.kind,
                    slot,
                    owed: 0.0,
                    next: 0,
                    last: f32::NEG_INFINITY,
                    lifetime: style.life * 1.2,
                },
                ParticleEffect::new(handle.clone()),
                EffectMaterial {
                    images: vec![image.clone()],
                },
                EffectProperties::default(),
                Transform::default(),
                Visibility::Hidden,
                bevy::camera::visibility::NoFrustumCulling,
            ));
        }
    }
}

/// How far from the camera particles are made.
const SEEN: f32 = 225.0;

/// Where a smithy's forge throws embers (true) and a mill's wheel spray. Looked up twice a
/// second: a large city has too many buildings to go through for every frame.
#[derive(Default)]
struct Works {
    next: f32,
    at: Vec<(bool, Vec3)>,
}

impl Works {
    fn look(&mut self, near: &[(i32, &game_core::World)], origin: Vec2, now: f32) {
        if now < self.next {
            return;
        }
        self.next = now + 0.5;
        self.at.clear();
        for (_, world) in near {
            for b in world.buildings_flat().chunks_exact(10) {
                if !matches!(b[0], 13.0 | 29.0) || b[8] <= 0.0 {
                    continue;
                }
                let smithy = b[0] == 13.0;
                let point = Vec2::new(b[2], b[3]) - origin;
                let forward = Quat::from_rotation_y(b[4] * std::f32::consts::FRAC_PI_4) * Vec3::Z;
                let before = if smithy { 2.4 } else { 3.0 };
                self.at.push((smithy, Vec3::new(point.x, b[5] + 0.95, point.y) + forward * before));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn sources(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    weather: Res<SceneMotion>,
    gpu: Res<GpuParticles>,
    camera: Option<Single<(&Orbit, &GlobalTransform), With<Camera3d>>>,
    chimneys: Query<(&GlobalTransform, &InheritedVisibility), With<crate::effects::Chimney>>,
    fountains: Query<(&GlobalTransform, &InheritedVisibility), With<crate::landmarks::Fountain>>,
    mut output: ResMut<WeatherSources>,
    mut effects: ResMut<crate::effects::Effects>,
    time: Res<Time<Real>>,
    camps: Res<crate::field::Camps>,
    mut works: Local<Works>,
) {
    let (Some(session), Some(camera)) = (session, camera) else {
        return;
    };
    output.0.clear();
    if !gpu.0 {
        return;
    }
    let ground = scene.ground();
    let origin = ground.origin();
    let eye = camera.1.translation();
    let near = session.places_near(eye.xz() + origin, SEEN);
    let focus = camera.0.centre().lerp(eye, 0.34).xz();
    let y = ground.height(focus).unwrap_or(camera.0.centre().y);
    let at = Vec3::new(focus.x, y, focus.y);
    let storm = weather.rain();
    let snow = weather.snow_cover();
    let cold = weather.snowfall();
    let wind = Vec3::new(0.92, 0.0, 0.38) * (0.32 + storm * 2.0);
    let night = weather.night();
    let fires: Vec<f32> = near.iter().flat_map(|(_, world)| world.fires_flat()).collect();
    let mut add_source = |kind, at: Vec3, rate: f32, wind, count| {
        if (rate > 0.02 || count > 0) && at.distance_squared(eye) < SEEN * SEEN {
            let emissive = matches!(kind, Kind::Flame | Kind::Embers);
            let near_fire = fires
                .chunks_exact(4)
                .map(|fire| {
                    let centre = Vec2::new(fire[1], fire[2]) - origin;
                    1.0 - (centre.distance(at.xz()) / (fire[3] + 8.0)).clamp(0.0, 1.0)
                })
                .fold(0.0_f32, f32::max);
            let illumination = if emissive {
                Vec4::ONE
            } else {
                let daylight = Vec3::ONE.lerp(Vec3::new(0.37, 0.43, 0.59), night);
                (daylight + Vec3::new(0.51, 0.30, 0.11) * near_fire).extend(1.0)
            };
            output.0.push(Source {
                kind,
                at,
                rate,
                count,
                wind,
                illumination,
            });
        }
    };
    for burst in effects.take_gpu_bursts() {
        add_source(burst.kind, burst.at, 0.0, burst.kick, burst.count);
    }
    let mut add = |kind, at, rate, wind| add_source(kind, at, rate, wind, 0);
    for (transform, shown) in &fountains {
        if shown.get() {
            add(
                Kind::WaterJet,
                transform.translation(),
                35.0 * (1.0 - snow),
                wind * 0.10,
            );
        }
    }
    add(Kind::Snow, at + Vec3::Y * 7.5, cold * 380.0, wind * 0.64);
    add(
        Kind::Leaves,
        at + Vec3::Y * 5.0,
        weather.autumn_leaves() * 32.0,
        wind,
    );
    // (there is none over the open water)
    let meadow = if ground.height_afar(focus).is_some_and(|y| y > -0.5) { 16.0 } else { 0.0 };
    add(
        Kind::Pollen,
        at + Vec3::Y * 1.8,
        (1.0 - night) * (1.0 - storm) * (1.0 - snow) * meadow,
        wind * 0.12,
    );
    if storm > 0.15 {
        for (x, z) in [(0.0, 0.0), (3.4, 1.0), (-3.5, 0.0), (0.6, 3.8), (0.2, -3.2)] {
            let p = focus + Vec2::new(x, z);
            if let Some(y) = ground.height(p) {
                add(
                    Kind::Spray,
                    Vec3::new(p.x, y + 0.025, p.y),
                    storm * 40.0,
                    wind * 0.15,
                );
            }
        }
    }
    for f in fires.chunks_exact(4) {
        let point = Vec2::new(f[1], f[2]) - origin;
        let Some(y) = ground.height_afar(point) else {
            continue;
        };
        let centre = Vec3::new(point.x, y, point.y);
        let roof = if f[0] == 0.0 { 2.0 } else { 0.16 };
        add(
            Kind::Flame,
            centre + Vec3::Y * roof * 0.65,
            47.0 + f[3] * 5.0,
            wind * 0.26,
        );
        add(
            Kind::Smoke,
            centre + Vec3::Y * roof,
            21.0 + f[3] * 2.0,
            wind,
        );
        add(
            Kind::Embers,
            centre + Vec3::Y * (roof + 0.8),
            18.0 + f[3] * 2.0,
            wind * 0.80,
        );
    }
    works.look(&near, origin, time.elapsed_secs());
    for &(smithy, at) in &works.at {
        if smithy {
            add(Kind::Embers, at, 30.0, wind * 0.6);
        } else {
            add(Kind::Spray, at, 32.0, wind * 0.20);
        }
    }
    for fire in camps.fires.iter().filter(|fire| !fire.torch) {
        add(Kind::Smoke, fire.at + Vec3::Y * 0.7, 2.6, wind * 0.6);
        add(Kind::Embers, fire.at + Vec3::Y * 0.3, 5.0, wind * 0.4);
    }
    for (transform, shown) in &chimneys {
        if shown.get() {
            let low_smoke = -Vec3::Y * (cold * (1.0 - storm) * 0.86);
            add(
                Kind::Smoke,
                transform.translation(),
                4.1,
                wind * 0.73 + low_smoke,
            );
        }
    }
    for (_, world) in &near {
        for unit in world.battle_units_flat().chunks_exact(14).step_by(6) {
            if unit[6] == 0.0 || unit[7] > 0.0 {
                continue;
            }
            let p = Vec2::new(unit[2], unit[3]) - origin;
            if let Some(h) = ground.height_afar(p) {
                add(
                    Kind::Dust,
                    Vec3::new(p.x, h + 0.09, p.y),
                    (1.0 - storm) * 12.0,
                    wind * 0.36,
                );
            }
        }
    }
    output.0.sort_by(|a, b| {
        (b.count > 0).cmp(&(a.count > 0)).then_with(|| {
            a.at.distance_squared(eye)
                .total_cmp(&b.at.distance_squared(eye))
        })
    });
}

fn place_emitters(
    prefs: Res<crate::settings::Prefs>,
    time: Res<crate::simclock::SimClock>,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    sources: Res<WeatherSources>,
    mut emitters: Query<(
        &mut Emitter,
        &mut Transform,
        &mut EffectProperties,
        &mut Visibility,
    )>,
) {
    let density = options
        .resolve(*quality, &graphics, crate::renderer_options::Group::Effects)
        .particle_density();
    let dt = time.delta_secs().min(0.10);
    let now = time.elapsed_secs();
    for (mut emitter, mut transform, properties, mut shown) in &mut emitters {
        let source = sources
            .0
            .iter()
            .filter(|source| prefs.smoke && source.kind == emitter.kind)
            .nth(emitter.slot);
        if let Some(source) = source {
            transform.translation = source.at;
            let mut properties =
                EffectProperties::set_if_changed(properties, "wind", source.wind.into());
            EffectProperties::set_if_changed(
                properties.reborrow(),
                "illumination",
                source.illumination.into(),
            );
            emitter.owed += (source.rate * dt + source.count as f32) * density;
            emitter.next = emitter.owed.floor() as u32;
            emitter.owed -= emitter.next as f32;
            emitter.last = now;
        } else {
            emitter.next = 0;
            emitter.owed = 0.0;
        }
        shown.set_if_neq(if now - emitter.last <= emitter.lifetime {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

fn emit(mut emitters: Query<(&Emitter, &mut EffectSpawner)>) {
    for (emitter, mut spawner) in &mut emitters {
        spawner.spawn_count = emitter.next;
    }
}
