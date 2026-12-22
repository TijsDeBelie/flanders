use std::collections::BTreeSet;

use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    light::{ClusteredDecal, FogVolume},
    mesh::PrimitiveTopology,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::{
    atmosphere::{SceneMotion, day_phase, smooth},
    audio::{Sfx, Sound},
    camera::Orbit,
    effects::Effects,
    graphics::Quality,
    scene::{Graphics, WorldScene},
    session::Session,
};

pub(crate) struct StormPlugin;

impl Plugin for StormPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, prepare)
            .add_systems(Update, (lightning, morning_fog, ground_marks));
    }
}

#[derive(Resource)]
struct StormArt {
    bolt: Handle<StandardMaterial>,
    humidity: Handle<Image>,
    puddle: Handle<Image>,
    puddle_roughness: Handle<Image>,
    blood: Handle<Image>,
    scorch: Handle<Image>,
}

#[derive(Component)]
struct FogBank(usize);
#[derive(Component)]
struct Strike {
    born: f32,
    duration: f32,
}
#[derive(Component)]
struct Mark {
    born: f32,
    duration: f32,
}
#[derive(Component)]
struct Puddle(usize);

fn ground_image(style: u8) -> Image {
    let n: u32 = 64;
    let mut bytes = Vec::new();
    for y in 0..n {
        for x in 0..n {
            let p = (Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / n as f32) * 2.0 - Vec2::ONE;
            let angular = p.y.atan2(p.x);
            let margin = 0.80
                + 0.13 * (angular * 7.0 + f32::from(style)).sin()
                + 0.045 * (angular * 13.0).sin();
            let mask = 1.0 - smooth(margin * 0.55, margin, p.length());
            let (r, g, b, a) = match style {
                0 => (64, 86, 101, 100.0),
                1 => (88, 18, 12, 168.0),
                _ => (28, 25, 16, 189.0),
            };
            bytes.extend([r, g, b, (mask * a) as u8]);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: n,
            height: n,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        bytes,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

fn prepare(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let n = 16;
    let mut voxels = Vec::new();
    for z in 0..n {
        for y in 0..n {
            for x in 0..n {
                let p = Vec3::new(x as f32, y as f32, z as f32) / n as f32 * std::f32::consts::TAU;
                let eddies = (p.x + 0.52 * p.z.cos()).sin() * (p.z + p.y.cos()).cos();
                voxels.push(((0.57 + eddies * 0.37) * 255.0) as u8);
            }
        }
    }
    let mut humidity = Image::new(
        Extent3d {
            width: n,
            height: n,
            depth_or_array_layers: n,
        },
        TextureDimension::D3,
        voxels,
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    let mut sampler = bevy::image::ImageSamplerDescriptor::linear();
    sampler.address_mode_u = bevy::image::ImageAddressMode::Repeat;
    sampler.address_mode_v = bevy::image::ImageAddressMode::Repeat;
    sampler.address_mode_w = bevy::image::ImageAddressMode::Repeat;
    humidity.sampler = ImageSampler::Descriptor(sampler);
    commands.insert_resource(StormArt {
        bolt: materials.add(StandardMaterial {
            base_color: Color::linear_rgb(2.1, 3.1, 6.0),
            unlit: true,
            ..default()
        }),
        humidity: images.add(humidity),
        puddle: images.add(ground_image(0)),
        puddle_roughness: images.add(Image::new_fill(
            Extent3d {
                width: 4,
                height: 4,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &[0, 29, 0, 255],
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::RENDER_WORLD,
        )),
        blood: images.add(ground_image(1)),
        scorch: images.add(ground_image(2)),
    });
    for i in 0..3 {
        commands.spawn((
            FogBank(i),
            FogVolume {
                density_factor: 0.0,
                absorption: 0.027,
                ..default()
            },
            Visibility::Hidden,
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn lightning(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    art: Res<StormArt>,
    climate: Res<SceneMotion>,
    time: Res<crate::simclock::SimClock>,
    mut meshes: ResMut<Assets<Mesh>>,
    camera: Option<Single<(&Orbit, &GlobalTransform)>>,
    mut audio: Option<ResMut<Sound>>,
    mut strikes: Query<(Entity, &Strike, &mut Visibility, Option<&mut PointLight>)>,
    mut last: Local<Option<(u64, u64)>>,
    mut thunder: Local<Option<f32>>,
) {
    let (Some(session), Some(camera)) = (session, camera) else {
        return;
    };
    let now = time.elapsed_secs();
    if thunder.is_some_and(|at| now >= at) {
        if let Some(audio) = &mut audio {
            audio.play(Sfx::Thunder);
        }
        *thunder = None;
    }
    for (entity, strike, mut visible, light) in &mut strikes {
        let age = now - strike.born;
        if age >= strike.duration {
            commands.entity(entity).despawn();
        } else {
            let flash = (age < 0.079 || (0.16..0.23).contains(&age)) as u8 as f32;
            visible.set_if_neq(if flash > 0.0 {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
            if let Some(mut light) = light {
                light.intensity = flash * 3_900_000.0 * (1.0 - age / strike.duration);
            }
        }
    }
    let tick = session.world().tick();
    let interval = tick / 29;
    let key = (session.world().map_seed(), interval);
    let initial = last.is_none();
    if *last == Some(key) {
        return;
    }
    *last = Some(key);
    if initial || climate.rain() < 0.78 || interval.wrapping_mul(11).wrapping_add(key.0) % 4 != 0 {
        return;
    }
    let phase = (interval as f32 * 0.392 + 0.78).fract() * std::f32::consts::TAU;
    let point = camera.0.centre().xz() + Vec2::new(phase.sin(), phase.cos()) * 42.0;
    let y = scene.ground().height(point).unwrap_or(0.0);
    let base = Vec3::new(point.x, y + 0.4, point.y);
    let at = base + Vec3::Y * 58.0;
    let mut positions = Vec::new();
    let mut prior = Vec3::ZERO;
    for step in 1..=12 {
        let i = step as f32;
        let remaining = 1.0 - i / 12.0;
        let jitter = Vec3::new((i * 43.1 + phase).sin(), 0.0, (i * 63.0 - phase).cos());
        let next = Vec3::NEG_Y * i * (58.0 / 12.0) + jitter * 6.2 * remaining;
        positions.extend([prior.to_array(), next.to_array()]);
        if step == 4 || step == 8 {
            let branch = next + Vec3::new(6.7 * (i * 2.9).sin(), -7.3, 5.2 * (phase + i).cos());
            positions.extend([next.to_array(), branch.to_array()]);
        }
        prior = next;
    }
    let mesh = Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 28]);
    commands.spawn((
        Strike {
            born: now,
            duration: 0.28,
        },
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(art.bolt.clone()),
        Transform::from_translation(at),
        bevy::light::NotShadowCaster,
    ));
    commands.spawn((
        Strike {
            born: now,
            duration: 0.28,
        },
        PointLight {
            intensity: 3_900_000.0,
            range: 115.0,
            color: Color::srgb(0.71, 0.84, 1.0),
            ..default()
        },
        Transform::from_translation(base + Vec3::Y * 26.0),
    ));
    *thunder = Some(now + (camera.1.translation().distance(base) / 85.0).clamp(0.16, 2.4));
}

fn morning_fog(
    time: Res<crate::simclock::SimClock>,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    art: Res<StormArt>,
    camera: Option<Single<&Orbit, With<Camera3d>>>,
    mut banks: Query<(&FogBank, &mut Transform, &mut FogVolume, &mut Visibility)>,
) {
    let (Some(session), Some(camera)) = (session, camera) else {
        return;
    };
    let phase = day_phase(session.world().tick(), 0.0);
    let dawn = smooth(0.18, 0.265, phase) * (1.0 - smooth(0.29, 0.40, phase));
    let ultra = options.resolve(*quality, &graphics, crate::renderer_options::Group::Effects)
        == Quality::Ultra;
    for (bank, mut transform, mut volume, mut shown) in &mut banks {
        if !ultra || dawn < 0.025 {
            shown.set_if_neq(Visibility::Hidden);
            continue;
        }
        let offset = bank.0 as f32 - 1.0;
        let centre = camera.centre().xz() + Vec2::new(offset * 46.0, offset * 31.0);
        let mut lowest = centre;
        let mut surface = scene.ground().height(centre).unwrap_or(camera.centre().y);
        for x in [-22.0, 0.0, 22.0] {
            for z in [-22.0, 0.0, 22.0] {
                let at = centre + Vec2::new(x, z);
                if let Some(y) = scene.ground().height(at).filter(|y| *y < surface) {
                    lowest = at;
                    surface = y;
                }
            }
        }
        shown.set_if_neq(Visibility::Inherited);
        *transform = Transform::from_xyz(lowest.x, surface + 0.9, lowest.y)
            .with_scale(Vec3::new(61.0, 3.2, 45.0));
        volume.density_texture = Some(art.humidity.clone());
        volume.density_factor = dawn * 0.085;
        volume.density_texture_offset = Vec3::new(
            time.elapsed_secs() * 0.023,
            0.0,
            time.elapsed_secs() * 0.009,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn ground_marks(
    mut commands: Commands,
    time: Res<crate::simclock::SimClock>,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    art: Res<StormArt>,
    climate: Res<SceneMotion>,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    camera: Option<Single<&Orbit, With<Camera3d>>>,
    mut effects: ResMut<Effects>,
    mut marks: Query<(Entity, &Mark)>,
    mut puddles: Query<(&Puddle, &mut Transform, &mut Visibility)>,
    mut previous: Local<BTreeSet<(u32, u32)>>,
) {
    let (Some(session), Some(camera)) = (session, camera) else {
        return;
    };
    let now = time.elapsed_secs();
    let enabled = matches!(
        options.resolve(*quality, &graphics, crate::renderer_options::Group::Effects),
        Quality::High | Quality::Ultra
    );
    let mut total = 0;
    for (entity, mark) in &mut marks {
        if !enabled || now - mark.born >= mark.duration {
            commands.entity(entity).despawn();
        } else {
            total += 1;
        }
    }
    let mut add = |at: Vec3, size: f32, duration, tex: &Handle<Image>| {
        if !enabled || total >= 80 || at.distance(camera.centre()) > 90.0 {
            return;
        }
        total += 1;
        commands.spawn((
            Mark {
                born: now,
                duration,
            },
            ClusteredDecal {
                base_color_texture: Some(tex.clone()),
                ..default()
            },
            Transform::from_translation(at)
                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))
                .with_scale(Vec3::new(size, size, 0.85)),
        ));
    };
    for at in effects.take_blood() {
        let p = at.xz();
        let y = scene.ground().height(p).unwrap_or(at.y - 0.9);
        add(
            Vec3::new(p.x, y, p.y),
            1.1 + (p.x.sin() * 0.2),
            35.0,
            &art.blood,
        );
    }
    let origin = scene.ground().origin();
    let fires: BTreeSet<_> = session
        .world()
        .fires_flat()
        .chunks_exact(4)
        .filter(|f| f[0] != 0.0)
        .map(|f| (f[1].to_bits(), f[2].to_bits()))
        .collect();
    for &(x, z) in previous.difference(&fires) {
        let point = Vec2::new(f32::from_bits(x), f32::from_bits(z)) - origin;
        if let Some(h) = scene.ground().height(point) {
            add(Vec3::new(point.x, h, point.y), 3.8, 120.0, &art.scorch);
        }
    }
    *previous = fires;
    let wet = climate.wetness();
    if enabled && wet > 0.22 && puddles.is_empty() {
        for i in 0..12 {
            commands.spawn((
                Puddle(i),
                ClusteredDecal {
                    base_color_texture: Some(art.puddle.clone()),
                    metallic_roughness_texture: Some(art.puddle_roughness.clone()),
                    ..default()
                },
                Visibility::Hidden,
            ));
        }
    }
    let grid = (camera.centre().xz() / 9.0).floor() * 9.0;
    for (marker, mut transform, mut shown) in &mut puddles {
        if !enabled || wet < 0.18 {
            shown.set_if_neq(Visibility::Hidden);
            continue;
        }
        let i = marker.0 as f32;
        let p = grid + Vec2::new((i * 45.3).sin(), (i * 84.9).cos()) * (1.2 + i * 2.7);
        let Some(y) = scene.ground().height(p) else {
            shown.set_if_neq(Visibility::Hidden);
            continue;
        };
        let slope = [Vec2::X, Vec2::Y]
            .into_iter()
            .map(|d| (scene.ground().height(p + d).unwrap_or(y) - y).abs())
            .fold(0.0_f32, f32::max);
        if y < 0.55 || slope > 0.15 {
            shown.set_if_neq(Visibility::Hidden);
            continue;
        }
        let extent = wet * (0.58 + i * 0.23);
        *transform = Transform::from_xyz(p.x, y, p.y)
            .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))
            .with_scale(Vec3::new(extent * 1.09, extent * 0.83, 0.4));
        shown.set_if_neq(Visibility::Inherited);
    }
}
