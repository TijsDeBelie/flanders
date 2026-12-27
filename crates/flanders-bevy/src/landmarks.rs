//! Fixed daylight views of the same art shipped in the native building library.
use bevy::{asset::LoadState, gltf::Gltf, prelude::*};

use crate::{
    camera::Orbit,
    graphics::Quality,
    renderer_options::{Group, RendererOptions},
    scene::{Graphics, NATIVE_BUILDINGS, WorldScene},
};

// Turn the approaches towards the afternoon sun, with the arcade roofs providing shade.
const FACING: Quat = Quat::from_xyzw(0.0, 1.0, 0.0, 0.0);

pub(crate) struct LandmarkPlugin;
impl Plugin for LandmarkPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                present.before(crate::camera::sample_benchmark),
                visitors.in_set(crate::figure::FillCrowd),
                find_fountains,
            ),
        );
    }
}

#[derive(Component)]
pub(crate) struct Fountain;

fn find_fountains(mut commands: Commands, names: Query<(Entity, &Name), Added<Name>>) {
    for (entity, name) in &names {
        if name.as_str().starts_with("landmark-fountain-spout") {
            commands.entity(entity).insert(Fountain);
        }
    }
}

#[derive(Resource)]
pub(crate) struct LandmarkShot {
    pub(crate) centre: Vec3,
    variant: u8,
    library: Handle<Gltf>,
    model: Option<Entity>,
    lens: Option<f32>,
    pub(crate) error: Option<String>,
}

impl LandmarkShot {
    pub(crate) fn ready(&self) -> bool {
        self.model.is_some()
    }

    pub(crate) fn grass_patch(&self) -> (Vec2, Vec2) {
        let radii = match self.variant {
            0 => Vec2::splat(4.6),
            1 => Vec2::new(4.5, 6.5),
            _ => Vec2::new(3.8, 3.4),
        };
        (self.centre.xz(), radii)
    }

    pub(crate) fn camera_pose(&self) -> (Vec3, Vec3, f32) {
        let (eye, target, lens) = match self.variant {
            0 => (
                Vec3::new(8.9, 8.6, 11.0),
                Vec3::new(0.0, 1.05, -0.4),
                49.0_f32,
            ),
            1 => (
                Vec3::new(-5.65, 1.75, 8.18),
                Vec3::new(0.6, 2.28, 1.80),
                66.0,
            ),
            2 => (
                Vec3::new(-2.9, 1.66, 4.8),
                Vec3::new(-0.78, 1.67, -1.35),
                62.0,
            ),
            _ => (
                Vec3::new(2.63, 1.58, 4.15),
                Vec3::new(0.39, 0.87, 0.28),
                63.0,
            ),
        };
        (
            self.centre + FACING * eye,
            self.centre + FACING * target,
            lens,
        )
    }

    pub(crate) fn new(
        variant: u8,
        world: &game_core::World,
        scene: &WorldScene,
        server: &AssetServer,
    ) -> Self {
        let origin = scene.ground().origin();
        let buildings = world.buildings_flat();
        let deposits = world.deposits_flat();
        let height = |p: Vec2| world.height_at(p.x, p.y);
        let position = [33.0, 48.0, 62.0]
            .into_iter()
            .flat_map(|radius| {
                (0..12).map(move |step| {
                    Vec2::from_angle(step as f32 * std::f32::consts::TAU / 12.0) * radius
                })
            })
            .min_by(|a, b| {
                let score = |at: Vec2| {
                    let p = origin + at;
                    let surface = height(p);
                    let variance = [
                        Vec2::new(-5.0, -5.0),
                        Vec2::new(5.0, -5.0),
                        Vec2::new(-5.0, 5.0),
                        Vec2::new(5.0, 5.0),
                        Vec2::new(6.0, -8.0),
                        Vec2::new(-9.0, -11.0),
                    ]
                    .into_iter()
                    .map(|offset| (height(p + offset) - surface).abs())
                    .sum::<f32>();
                    let overlap = buildings
                        .chunks_exact(10)
                        .filter(|b| {
                            let radius = game_core::footprint_of(b[0] as u8, b[1] as u8);
                            Vec2::new(b[2], b[3]).distance(p) < 11.0 + radius
                        })
                        .count();
                    let deposit_overlap = deposits
                        .chunks_exact(5)
                        .filter(|d| {
                            d[4] > 0.0
                                && Vec2::new(d[1], d[2]).distance_squared(p) < 13.0_f32.powi(2)
                        })
                        .count();
                    variance
                        + overlap as f32 * 25.0
                        + deposit_overlap as f32 * 23.0
                        + if surface < 1.0 { 35.0 } else { 0.0 }
                };
                score(*a).total_cmp(&score(*b))
            })
            .unwrap_or(Vec2::new(33.0, 0.0));
        Self {
            centre: Vec3::new(position.x, height(position + origin) + 0.04, position.y),
            variant,
            library: crate::mesh_memory::load_waiting(server, NATIVE_BUILDINGS),
            model: None,
            lens: None,
            error: None,
        }
    }
}

fn present(
    mut commands: Commands,
    mut gallery: Option<ResMut<LandmarkShot>>,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    scene: Res<WorldScene>,
    options: Res<RendererOptions>,
    assets: Res<Assets<Gltf>>,
    server: Res<AssetServer>,
    keys: Res<ButtonInput<KeyCode>>,
    camera: Option<Single<(&mut Orbit, &mut Transform, &mut Projection), With<Camera3d>>>,
    mut models: Query<&mut WorldAssetRoot>,
) {
    let (Some(gallery), Some(camera)) = (&mut gallery, camera) else {
        return;
    };
    if keys.just_pressed(KeyCode::Escape) {
        if let Some(model) = gallery.model {
            commands.entity(model).despawn();
        }
        let (_, _, mut projection) = camera.into_inner();
        if let Projection::Perspective(lens) = &mut *projection
            && let Some(fov) = gallery.lens
        {
            lens.fov = fov;
        }
        commands.remove_resource::<LandmarkShot>();
        crate::atmosphere::set_photo_phase(None);
        crate::atmosphere::set_photo_weather(None);
        return;
    }
    crate::atmosphere::set_photo_phase(Some(0.43));
    crate::atmosphere::set_photo_weather(Some(0));
    let origin = gallery.centre;
    let (mut eye, target, lens) = gallery.camera_pose();
    let (mut orbit, mut camera, mut projection) = camera.into_inner();
    if let Some(ground) = scene.ground().height(eye.xz()) {
        let height = eye.y - origin.y;
        eye.y = eye.y.max(ground + height);
    }
    orbit.set_view_centre(target);
    camera.set_if_neq(Transform::from_translation(eye).looking_at(target, Vec3::Y));
    if let Projection::Perspective(lens_config) = &mut *projection {
        if gallery.lens.is_none() {
            gallery.lens = Some(lens_config.fov);
        }
        lens_config.fov = lens.to_radians();
    }
    let Some(library) = assets.get(&gallery.library) else {
        if gallery.error.is_none()
            && let LoadState::Failed(error) = server.load_state(gallery.library.id())
        {
            let message = format!("Could not load {NATIVE_BUILDINGS}: {error}");
            warn!("{message}");
            gallery.error = Some(message);
        }
        return;
    };
    let preset = options.resolve(*quality, &graphics, Group::Textures);
    let level = usize::from(matches!(preset, Quality::Low | Quality::Medium));
    let name = match gallery.variant {
        0 => format!("building-31-0-0-0-0-kit-{level}"),
        1 => format!("building-15-2-0-0-0-kit-{level}"),
        _ => format!("landmark-stone-ruin-{level}"),
    };
    let Some(handle) = library.named_scenes.get(name.as_str()).cloned() else {
        if gallery.error.is_none() {
            let message =
                format!("Missing scene {name} in {NATIVE_BUILDINGS}; update the native assets");
            warn!("{message}");
            gallery.error = Some(message);
        }
        return;
    };
    gallery.error = None;
    if let Some(entity) = gallery.model {
        if let Ok(mut root) = models.get_mut(entity)
            && root.0 != handle
        {
            root.0 = handle;
        }
    } else {
        gallery.model = Some(
            commands
                .spawn((
                    WorldAssetRoot(handle),
                    crate::building_surfaces::BuildingShell::at(origin.xz()).condition(
                        0,
                        false,
                        false,
                        if gallery.variant >= 2 { 4 } else { 1 },
                    ),
                    Transform::from_translation(origin).with_rotation(FACING),
                ))
                .id(),
        );
    }
}

fn visitors(
    gallery: Option<Res<LandmarkShot>>,
    mut crowd: ResMut<crate::figure::Crowd>,
    time: Res<crate::simclock::SimClock>,
) {
    let Some(gallery) = gallery else { return };
    use crate::figure::{Draw, Look, Pose, hat};
    let spots = match gallery.variant {
        0 => [Vec3::new(-1.35, 0.13, 0.31), Vec3::new(1.40, 0.13, 0.19)],
        1 => [Vec3::new(-1.38, 0.40, 3.41), Vec3::new(2.36, 0.40, 3.35)],
        2 => [Vec3::new(-0.88, 0.03, 0.12), Vec3::new(2.95, 0.04, 0.90)],
        _ => [Vec3::new(-1.60, 0.03, 0.48), Vec3::new(2.51, 0.03, 0.26)],
    };
    for (i, foot) in spots.into_iter().enumerate() {
        crowd.people.push(Draw {
            at: gallery.centre + FACING * foot,
            yaw: std::f32::consts::PI + 2.4 - i as f32 * 0.9,
            pose: Pose::Idle,
            phase: time.elapsed_secs() + i as f32,
            look: Look {
                body: [0x526d7a, 0x893e3b][i],
                legs: 0x494237,
                skin: [0xc4835c, 0xa97755][i],
                hat: Some([hat::CAP, hat::HOOD][i]),
                wear: [crate::wardrobe::Wear::Jerkin, crate::wardrobe::Wear::Cloak][i],
                who: 77 + i as u8,
                ..default()
            },
            scale: 1.0,
            ..default()
        });
    }
}
