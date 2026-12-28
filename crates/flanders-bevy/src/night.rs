use bevy::{
    asset::RenderAssetUsages,
    camera::primitives::CubemapLayout,
    image::ImageSampler,
    light::{
        AtmosphereEnvironmentMapLight, IrradianceVolume, NotShadowCaster, NotShadowReceiver,
        PointLightTexture,
    },
    mesh::Indices,
    prelude::*,
    render::render_resource::{Extent3d, PrimitiveTopology, TextureDimension, TextureFormat},
};
const HOUSE: u8 = 0;
const WALL: u8 = 2;
const TOWN_HALL: u8 = 15;
const GATE: u8 = 22;
const KEEP: u8 = 26;
const MARKET: u8 = 28;

use crate::{
    atmosphere::{SceneMotion, smooth},
    field_art::CampFire,
    graphics::{PhysicalSky, Quality},
    scene::{Graphics, WorldScene},
    session::Session,
};

pub(crate) struct NightPlugin;

impl Plugin for NightPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, prepare)
            .add_systems(Update, (lamps, pools, probes));
    }
}

#[derive(Resource)]
struct NightArt {
    orb: Handle<Mesh>,
    glow: Handle<StandardMaterial>,
    torch: Handle<Image>,
    window: Handle<Image>,
}

#[derive(Component)]
struct Lamp(usize);

#[derive(Component)]
struct VillageProbe;
/// A probe without light that stays with the camera. Without any in view the engine makes new programs for all it draws,
/// and until those are ready the land is missing: leaving the village showed seconds of bare haze.
#[derive(Component)]
struct AlwaysInView;

#[derive(Component)]
struct LocalReflection;

#[derive(Clone, Copy)]
struct Flame {
    at: Vec3,
    power: f32,
    range: f32,
    window: bool,
    /// It has a flame of its own already: only its light is missing.
    seen: bool,
}

fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let mut cookie = |window: bool| {
        let n = 32;
        let mut bytes = Vec::new();
        for face in 0..6 {
            for y in 0..n {
                for x in 0..n {
                    let p =
                        (Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / n as f32) * 2.0 - Vec2::ONE;
                    let level = if window {
                        let cross = smooth(0.06, 0.14, p.x.abs()) * smooth(0.07, 0.15, p.y.abs());
                        0.20 + cross * 0.80
                    } else {
                        0.74 + ((p.x * 11.0 + p.y * 7.0 + face as f32).sin() * 0.5 + 0.5) * 0.26
                    };
                    bytes.push((level * 255.0) as u8);
                }
            }
        }
        let mut image = Image::new(
            Extent3d {
                width: n,
                height: n * 6,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            bytes,
            TextureFormat::R8Unorm,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.sampler = ImageSampler::linear();
        images.add(image)
    };
    commands.insert_resource(NightArt {
        torch: cookie(false),
        window: cookie(true),
        glow: materials.add(StandardMaterial {
            base_color: Color::srgb(0.92, 0.48, 0.15),
            emissive: LinearRgba::new(1.7, 0.47, 0.11, 1.0),
            ..default()
        }),
        orb: meshes.add(Sphere::new(0.105).mesh().ico(0).expect("torch mesh")),
    });
}

/// A patch of ground that a window, a door or a lantern shines on: where, how wide across and how
/// deep, which way it falls, and how bright.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Pool {
    at: Vec2,
    size: Vec2,
    toward: Vec2,
    strength: f32,
}

/// The light that falls out of the houses. Only the few nearest lamps are real lights; this is one
/// drawing for the whole village, which brightens the ground that is there.
#[derive(Component)]
struct Pools;

#[derive(Default)]
struct PoolsDrawn {
    entity: Option<Entity>,
    material: Option<Handle<StandardMaterial>>,
    sources: Vec<Pool>,
    ground: Option<u32>,
    looks_again: f32,
}

/// What a warm light makes of ground in moonlight: so many times its red, green and blue.
const LAMPLIGHT: Vec3 = Vec3::new(6.6, 3.2, 1.7);

fn pools_of(rows: &[f32], origin: Vec2, lanterns: impl Iterator<Item = Vec3>, fires: &[CampFire]) -> Vec<Pool> {
    let round = |at: Vec3, reach, strength| Pool { at: at.xz(), size: Vec2::splat(reach), toward: Vec2::Y, strength };
    let mut pools: Vec<Pool> = lanterns.map(|at| round(at, 4.2, 0.8)).collect();
    pools.extend(fires.iter().map(|fire| if fire.torch { round(fire.at, 4.0, 0.6) } else { round(fire.at, 6.8, 1.0) }));
    for b in rows.chunks_exact(10) {
        let (kind, tier) = (b[0] as u8, b[1]);
        let occupied = b[8] + b[9] > 0.0;
        // (how far the light reaches, how bright it is, and whether it comes out at the back too)
        let (reach, strength, all_round) = match kind {
            HOUSE if occupied => (3.4 + tier * 0.5, 0.62, true),
            TOWN_HALL | KEEP => (6.5 + tier, 0.8, true),
            GATE => (5.0, 0.8, true),
            8 | 12 | 13 | MARKET | 43 if occupied => (5.0, 0.7, false),
            game_core::CLOTH_HALL if occupied => (9.0, 0.7, false),
            WALL | 1 | 21 | 23 | 24 | 30..=34 | 37 | 38 | 44 | 52 => continue,
            _ if occupied => (3.2, 0.45, false),
            _ => continue,
        };
        let at = Vec2::new(b[2], b[3]) - origin;
        let face = (Quat::from_rotation_y(b[4] * std::f32::consts::FRAC_PI_4) * Vec3::Z).xz();
        let wall = game_core::footprint_of(kind, tier as u8) * 0.72;
        let mut out = |toward: Vec2, share: f32| {
            pools.push(Pool {
                at: at + toward * (wall + reach * 0.42),
                size: Vec2::new(reach * 1.05, reach) * share.sqrt(),
                toward,
                strength: strength * share,
            });
        };
        out(face, 1.0);
        if all_round {
            out(face.perp(), 0.55);
            out(-face.perp(), 0.55);
        }
    }
    pools
}

/// How bright a pool is, so far out from its middle.
fn fading(out: f32) -> f32 {
    const FADES: [(f32, f32); 4] = [(0.0, 1.0), (0.36, 0.72), (0.7, 0.24), (1.0, 0.0)];
    let to = FADES.iter().position(|(at, _)| *at >= out).unwrap_or(3).max(1);
    let ((from, high), (to, low)) = (FADES[to - 1], FADES[to]);
    high + (low - high) * (out - from) / (to - from)
}

/// One flat mesh with every pool: full in the middle, nothing at the rim.
fn pool_mesh(pools: &[Pool], height: &dyn Fn(Vec2) -> Option<f32>) -> Mesh {
    let (mut positions, mut colours, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    for pool in pools {
        let Some(level) = height(pool.at) else { continue };
        // (a wide one follows the ground in more steps, or the grass comes through it)
        let wide = pool.size.max_element();
        let (rings, steps, above) = if wide > 5.5 { (wide.ceil() as u32, 36, 0.16) } else { (3, 12, 0.09) };
        let start = positions.len() as u32;
        let across = pool.toward.perp();
        let mut point = |at: Vec2, share: f32| {
            let y = height(at).unwrap_or(level) + above;
            positions.push([at.x, y, at.y]);
            colours.push([1.0, 1.0, 1.0, pool.strength * share]);
        };
        point(pool.at, 1.0);
        for ring in 1..=rings {
            let out = if rings == 3 { [0.36, 0.7, 1.0][ring as usize - 1] } else { ring as f32 / rings as f32 };
            for step in 0..steps {
                let turn = Vec2::from_angle(step as f32 / steps as f32 * std::f32::consts::TAU);
                let to = across * turn.x * pool.size.x + pool.toward * turn.y * pool.size.y;
                point(pool.at + to * out, fading(out));
            }
        }
        for step in 0..steps {
            let next = (step + 1) % steps;
            indices.extend([start, start + 1 + next, start + 1 + step]);
            for ring in 0..rings - 1 {
                let (a, b) = (start + 1 + ring * steps, start + 1 + (ring + 1) * steps);
                indices.extend([a + step, a + next, b + step, b + step, a + next, b + next]);
            }
        }
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
        .with_inserted_indices(Indices::U32(indices))
}

#[allow(clippy::too_many_arguments)]
fn pools(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    climate: Res<SceneMotion>,
    (roadside, camps): (Res<crate::roadside::Roadside>, Res<crate::field::Camps>),
    time: Res<Time<Real>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut shown: Query<&mut Visibility, With<Pools>>,
    mut drawn: Local<PoolsDrawn>,
) {
    let night = smooth(0.35, 0.95, climate.night());
    let lit = night > 0.01 && session.is_some();
    for mut visibility in &mut shown {
        visibility.set_if_neq(if lit { Visibility::Inherited } else { Visibility::Hidden });
    }
    let Some(session) = session.filter(|_| lit) else { return };
    let material = drawn
        .material
        .get_or_insert_with(|| {
            materials.add(StandardMaterial {
                base_color: Color::NONE,
                unlit: true,
                // (the ground keeps its grass and stones: it is multiplied, not covered)
                alpha_mode: AlphaMode::Multiply,
                fog_enabled: false,
                depth_bias: 6.0,
                double_sided: true,
                cull_mode: None,
                ..default()
            })
        })
        .clone();
    let wanted = LinearRgba::new(LAMPLIGHT.x, LAMPLIGHT.y, LAMPLIGHT.z, night);
    if materials
        .get(&material)
        .is_some_and(|now| (now.base_color.to_linear().alpha - night).abs() > 0.01)
        && let Some(mut now) = materials.get_mut(&material)
    {
        now.base_color = wanted.into();
    }
    let world = session.world();
    let ground_version = Some(world.terrain_version());
    if time.elapsed_secs() < drawn.looks_again && drawn.ground == ground_version {
        return;
    }
    drawn.looks_again = time.elapsed_secs() + 2.0;
    let ground = scene.ground();
    let sources = pools_of(&world.buildings_flat(), ground.origin(), roadside.all_lanterns().copied(), &camps.fires);
    if drawn.ground == ground_version && drawn.sources == sources {
        return;
    }
    let mesh = Mesh3d(meshes.add(pool_mesh(&sources, &|at| ground.height(at))));
    (drawn.ground, drawn.sources) = (ground_version, sources);
    match drawn.entity {
        Some(entity) => {
            commands.entity(entity).insert(mesh);
        }
        None => {
            let entity = commands.spawn((
                Pools,
                mesh,
                MeshMaterial3d(material),
                NotShadowCaster,
                NotShadowReceiver,
            ));
            drawn.entity = Some(entity.id());
        }
    }
}

/// How far from the camera lamps throw light.
const LAMPS_SEEN: f32 = 150.0;

fn scan_lamps(
    session: &Session,
    scene: &WorldScene,
    lanterns: &crate::roadside::Roadside,
    fires: &[CampFire],
    eye: Vec3,
) -> Vec<Flame> {
    let ground = scene.ground();
    let origin = ground.origin();
    // a lantern draws its own light: only what it throws on the street is added here
    let mut sources: Vec<Flame> = lanterns
        .all_lanterns()
        .filter(|at| eye.distance_squared(**at) < LAMPS_SEEN.powi(2))
        .map(|&at| Flame {
            at,
            power: 900.0,
            range: 11.0,
            window: true,
            seen: true,
        })
        .collect();
    sources.extend(fires.iter().filter(|fire| eye.distance_squared(fire.at) < LAMPS_SEEN.powi(2)).map(|fire| Flame {
        at: fire.at + Vec3::Y * if fire.torch { 0.2 } else { 0.35 },
        power: if fire.torch { 800.0 } else { 1700.0 },
        range: if fire.torch { 9.0 } else { 14.0 },
        window: false,
        seen: true,
    }));
    let near = |of: fn(&game_core::World) -> Vec<f32>| {
        session.rows_near(eye.xz() + origin, LAMPS_SEEN, of)
    };
    for b in near(game_core::World::buildings_flat).chunks_exact(10) {
        let kind = b[0] as u8;
        let occupied = b[8] + b[9] > 0.0;
        let at = Vec2::new(b[2], b[3]) - origin;
        let index = (b[2] * 7.3 + b[3] * 9.1).abs() as u32;
        let (lumens, height, range) = match kind {
            GATE => (1150.0, 3.2, 15.0),
            WALL if index.is_multiple_of(3) => (700.0, 3.8 + b[1] * 0.9, 12.0),
            HOUSE if occupied => (500.0, 1.65 + b[1] * 0.17, 7.0),
            TOWN_HALL | KEEP => (2100.0, 4.0, 19.0),
            8 | 12 | 13 | MARKET | 43 if occupied => (1200.0, 2.1, 13.0),
            _ => continue,
        };
        let face = Quat::from_rotation_y(b[4] * std::f32::consts::FRAC_PI_4) * Vec3::Z;
        let offset = if kind == WALL {
            0.65
        } else {
            game_core::footprint_of(kind, b[1] as u8) * 0.73
        };
        let Some(y) = ground.height_afar(at) else {
            continue;
        };
        let centre = Vec3::new(at.x, y + height, at.y) + face * offset;
        if eye.distance_squared(centre) < LAMPS_SEEN.powi(2) {
            sources.push(Flame {
                at: centre,
                power: lumens,
                range,
                window: kind == HOUSE,
                seen: kind == HOUSE,
            });
        }
    }
    let mut camps = Vec::new();
    for unit in near(game_core::World::battle_units_flat).chunks_exact(14) {
        if unit[0] != 1.0 || unit[6] == 0.0 {
            continue;
        }
        let point = Vec2::new(unit[2], unit[3]) - origin;
        if camps
            .iter()
            .any(|at: &Vec2| at.distance_squared(point) < 34.0_f32.powi(2))
        {
            continue;
        }
        if let Some(y) = ground.height_afar(point) {
            let at = Vec3::new(point.x, y + 0.48, point.y);
            camps.push(point);
            sources.push(Flame {
                at,
                power: 1250.0,
                range: 13.0,
                window: false,
                seen: false,
            });
        }
        if camps.len() == 4 {
            break;
        }
    }
    sources.sort_by(|a, b| {
        a.at.distance_squared(eye)
            .total_cmp(&b.at.distance_squared(eye))
    });
    sources
}

#[allow(clippy::too_many_arguments)]
fn lamps(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    art: Res<NightArt>,
    climate: Res<SceneMotion>,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    time: Res<crate::simclock::SimClock>,
    (roadside, camps): (Res<crate::roadside::Roadside>, Res<crate::field::Camps>),
    eye: Option<Single<&GlobalTransform, With<Camera3d>>>,
    mut lamps: Query<(
        Entity,
        &Lamp,
        &mut PointLight,
        &mut Transform,
        &mut Visibility,
        Option<&PointLightTexture>,
        Has<Mesh3d>,
    )>,
    mut sources: Local<Vec<Flame>>,
    mut scan: Local<f32>,
) {
    let (Some(session), Some(eye)) = (session, eye) else {
        return;
    };
    let preset = options.resolve(*quality, &graphics, crate::renderer_options::Group::Effects);
    let count = match preset {
        Quality::Ultra => 40,
        Quality::High => 24,
        Quality::Medium => 7,
        Quality::Low => 0,
    };
    let night = climate.night();
    let now = time.elapsed_secs();
    if count > 0 && night > 0.025 && (now > *scan || quality.is_changed()) {
        *scan = now + 0.45;
        *sources = scan_lamps(&session, &scene, &roadside, &camps.fires, eye.translation());
    }
    for (entity, lamp, mut light, mut transform, mut shown, texture, lit) in &mut lamps {
        let source = sources
            .get(lamp.0)
            .filter(|_| lamp.0 < count && night > 0.025);
        if let Some(source) = source {
            let n = source.at.x * 8.0 + source.at.z * 11.0;
            let flame = 0.84 + 0.13 * (now * 15.0 + n).sin() + 0.08 * (now * 24.0 - n).cos();
            light.intensity = source.power * night * flame * 13.0;
            light.range = source.range;
            light.shadow_maps_enabled = preset == Quality::Ultra && lamp.0 < 3;
            transform.translation = source.at;
            shown.set_if_neq(Visibility::Inherited);
            if source.seen && lit {
                commands.entity(entity).remove::<Mesh3d>();
            } else if !source.seen && !lit {
                commands.entity(entity).insert(Mesh3d(art.orb.clone()));
            }
            if preset == Quality::Ultra {
                let image = if source.window {
                    &art.window
                } else {
                    &art.torch
                };
                if texture.is_none_or(|texture| texture.image != *image) {
                    commands.entity(entity).insert(PointLightTexture {
                        image: image.clone(),
                        cubemap_layout: CubemapLayout::SequenceVertical,
                    });
                }
            } else if texture.is_some() {
                commands.entity(entity).remove::<PointLightTexture>();
            }
        } else {
            light.intensity = 0.0;
            light.shadow_maps_enabled = false;
            shown.set_if_neq(Visibility::Hidden);
        }
    }
    for slot in lamps.iter().count()..count.min(sources.len()) {
        commands.spawn((
            Lamp(slot),
            PointLight {
                color: Color::srgb(1.0, 0.67, 0.37),
                intensity: 0.0,
                radius: 0.19,
                ..default()
            },
            MeshMaterial3d(art.glow.clone()),
            Visibility::Hidden,
        ));
    }
}

const CELLS: UVec3 = UVec3::new(9, 5, 9);

fn ambient_cubes(scene: &WorldScene, world: &game_core::World, centre: Vec3, size: Vec3) -> Image {
    let origin = scene.ground().origin();
    let blocks: Vec<(Vec3, f32, f32)> = world
        .buildings_flat()
        .chunks_exact(10)
        .filter(|b| {
            !matches!(
                b[0] as u8,
                1 | 16 | 21 | 23 | 24 | 30..=34 | 37 | 38 | 44 | 52
            )
        })
        .filter_map(|b| {
            let at = Vec2::new(b[2], b[3]) - origin;
            let y = scene.ground().height(at)?;
            let footprint = game_core::footprint_of(b[0] as u8, b[1] as u8);
            (at.distance(centre.xz()) < size.x * 0.9).then_some((
                Vec3::new(at.x, y, at.y),
                footprint * 0.72,
                2.45 + b[1] * 1.15,
            ))
        })
        .collect();
    let mut bytes = Vec::new();
    let cells = CELLS.as_vec3() - Vec3::ONE;
    for z in 0..(CELLS.z * 3) {
        for y in 0..(CELLS.y * 2) {
            for x in 0..CELLS.x {
                let p = (Vec3::new(x as f32, (y % CELLS.y) as f32, (z % CELLS.z) as f32) / cells
                    - Vec3::splat(0.5))
                    * size
                    + centre;
                let axis = (z / CELLS.z) as usize;
                let dir = [Vec3::X, Vec3::Y, Vec3::Z][axis] * if y >= CELLS.y { 1.0 } else { -1.0 };
                let blocked = blocks.iter().any(|&(base, width, height)| {
                    [1.5, 3.5, 7.5].into_iter().any(|reach| {
                        let ray = p + dir * reach;
                        ray.y > base.y
                            && ray.y < base.y + height
                            && (ray.xz() - base.xz()).abs().max_element() < width
                    })
                });
                let ground = scene.ground().height(p.xz()).unwrap_or(0.0);
                let warmth = [0.47_f32, 0.39, 0.31];
                let sky = [0.60, 0.68, 0.84];
                let blend = if dir.y > 0.0 {
                    0.92_f32
                } else if dir.y < 0.0 {
                    0.10
                } else {
                    0.52
                };
                let dim = if blocked { 0.38 } else { 1.0 } * if p.y < ground { 0.25 } else { 1.0 };
                bytes.extend(
                    warmth
                        .into_iter()
                        .zip(sky)
                        .map(|(bounce, blue)| ((bounce.lerp(blue, blend)) * dim * 255.0_f32) as u8),
                );
                bytes.push(255);
            }
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: CELLS.x,
            height: CELLS.y * 2,
            depth_or_array_layers: CELLS.z * 3,
        },
        TextureDimension::D3,
        bytes,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

#[allow(clippy::too_many_arguments)]
fn probes(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    climate: Res<SceneMotion>,
    physical: Res<PhysicalSky>,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    mut images: ResMut<Assets<Image>>,
    mut probes: Query<(Entity, &mut IrradianceVolume), With<VillageProbe>>,
    reflection: Query<Entity, Or<(With<LocalReflection>, With<AlwaysInView>)>>,
    cameras: Query<Entity, With<Camera3d>>,
    mut stamp: Local<Option<(Vec2, u32, u32, u32, bool)>>,
) {
    let Some(session) = session else {
        return;
    };
    let world = session.world();
    let origin = scene.ground().origin();
    // (its strength is in the physical sky's units: in the painted light it would drown the picture)
    let enabled = physical.0
        && matches!(
            options.resolve(*quality, &graphics, crate::renderer_options::Group::Effects),
            Quality::High | Quality::Ultra
        );
    if !enabled {
        if stamp.take().is_some() {
            for (entity, _) in &probes {
                commands.entity(entity).despawn();
            }
            for entity in &reflection {
                commands.entity(entity).despawn();
            }
        }
        return;
    }
    let buildings = world.buildings_flat();
    let Some(hall) = buildings.get(..10) else {
        return;
    };
    let key = (
        origin,
        hall[1] as u32,
        world.terrain_version(),
        world.building_count(),
        physical.0,
    );
    if *stamp == Some(key) {
        for (_, mut volume) in &mut probes {
            let wanted = 125.0 * (1.0 - climate.night() * 0.92);
            if (volume.intensity - wanted).abs() > 0.5 {
                volume.intensity = wanted;
            }
        }
        return;
    }
    *stamp = Some(key);
    for (entity, _) in &probes {
        commands.entity(entity).despawn();
    }
    for entity in &reflection {
        commands.entity(entity).despawn();
    }
    let c = Vec2::new(hall[2], hall[3]) - origin;
    let centre = Vec3::new(c.x, hall[5] + 8.0, c.y);
    let reach = 25.0 + 14.0 * hall[1];
    let size = Vec3::new(reach, 21.0 + 3.0 * hall[1], reach);
    let voxels = images.add(ambient_cubes(&scene, world, centre, size));
    for camera in &cameras {
        commands.spawn((
            AlwaysInView,
            IrradianceVolume { voxels: voxels.clone(), intensity: 0.0, ..default() },
            Transform::from_xyz(0.0, 0.0, -2.0),
            ChildOf(camera),
        ));
    }
    commands.spawn((
        VillageProbe,
        IrradianceVolume {
            voxels,
            intensity: 125.0,
            ..default()
        },
        Transform::from_translation(centre).with_scale(size),
    ));
    for kind in [MARKET, KEEP] {
        let Some(b) = buildings.chunks_exact(10).find(|b| b[0] as u8 == kind) else {
            continue;
        };
        let at = Vec3::new(b[2] - origin.x, b[5] + 5.0, b[3] - origin.y);
        commands.spawn((
            LocalReflection,
            LightProbe::default(),
            AtmosphereEnvironmentMapLight {
                intensity: 0.48,
                size: UVec2::splat(32),
                ..default()
            },
            Transform::from_translation(at).with_scale(Vec3::new(32.0, 17.0, 32.0)),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_house_lights_the_street_only_while_somebody_is_home() {
        let house = |people: f32| [0.0, 1.0, 20.0, 30.0, 0.0, 0.0, 0.0, 1.0, people, 0.0];
        assert!(pools_of(&house(0.0), Vec2::ZERO, std::iter::empty(), &[]).is_empty());
        let lit = pools_of(&house(3.0), Vec2::ZERO, std::iter::empty(), &[]);
        assert_eq!(lit.len(), 3);
        assert!(lit[0].at.y > 30.0, "the brightest one lies before the front door");
        assert!(lit[1..].iter().all(|side| side.strength < lit[0].strength));
        let mesh = pool_mesh(&lit, &|_| Some(2.0));
        assert_eq!(mesh.count_vertices(), 3 * 37);
    }
}
