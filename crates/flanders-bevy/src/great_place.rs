//! What the great places have in common that the game makes in code and that lie on the old land (thieves_den.rs, mercenary_fort.rs): they are made on another thread, each part in a form for
//! near by and one for afar, their windows give light at night, and their fires leap.

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    atmosphere::SceneMotion,
    barriers::Cuts,
    building_surfaces::BuildingMaterial,
    great_harbour::{halo, panes},
    masonry::{self, Build},
};

pub(crate) struct GreatPlacePlugin;

impl Plugin for GreatPlacePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Lights>().add_systems(Update, (show, burn).chain());
    }
}

/// A part of such a place: its name, how high its middle is, and what makes it.
pub(crate) type Part<Plan> = (&'static str, Vec3, fn(&mut Build, Plan));
/// The parts as they are drawn, near by and from afar, and what of them stands in the way.
pub(crate) type Forms = (Vec<[Vec<Option<Mesh>>; 2]>, Cuts);

/// Makes the parts; those with `true` stand in the way of who walks there. `stands`: how high one stands at a place.
pub(crate) fn make<Plan: Copy>(parts: &[Part<Plan>], solid: &[bool], plan: Plan, stands: impl Fn(Vec2) -> f32) -> Forms {
    let mut cuts = Cuts::default();
    let forms = parts.iter().zip(solid).map(|(part, &solid)| [true, false].map(|fine| {
        let mut b = Build::new(fine);
        part.2(&mut b, plan);
        if fine && solid {
            b.parts.iter().for_each(|shape| cuts.add(shape, &stands));
        }
        b.parts.into_iter().map(|part| (!part.indices.is_empty()).then(|| part.mesh())).collect()
    })).collect();
    cuts.fill();
    (forms, cuts)
}

#[derive(Component)]
pub(crate) struct Section {
    /// The place that it belongs to.
    pub of: &'static str,
    fine: bool,
    /// Where its middle is in the scene.
    at: Vec3,
    /// How far it can be seen, and how far with all that is on it.
    sight: (f32, f32),
}

/// A fire, or the light round it.
#[derive(Component)]
struct Blaze {
    flame: Option<(f32, f32)>,
    sight: f32,
}

#[derive(Resource, Default)]
struct Lights {
    glass: Vec<Handle<StandardMaterial>>,
    glow: Vec<Handle<StandardMaterial>>,
    last: Option<f32>,
}

/// All that is needed to put such a place up.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Raising<'w, 's> {
    pub commands: Commands<'w, 's>,
    pub paint: masonry::Paint<'w>,
    pub meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<BuildingMaterial>>,
    pub plain: ResMut<'w, Assets<StandardMaterial>>,
    pub images: ResMut<'w, Assets<Image>>,
    lights: ResMut<'w, Lights>,
    there: Query<'w, 's, &'static Section>,
}

impl Raising<'_, '_> {
    pub(crate) fn stands(&self, name: &str) -> bool {
        self.there.iter().any(|section| section.of == name)
    }

    /// Puts it up with its middle at `middle` in the scene. `fires`: where, and how large.
    pub(crate) fn put_up<Plan>(&mut self, name: &'static str, (middle, origin): (Vec3, Vec2), parts: &[Part<Plan>], shapes: Vec<[Vec<Option<Mesh>>; 2]>, fires: &[(Vec3, f32)], sight: (f32, f32)) {
        let solid = self.paint.materials(&mut self.materials, origin);
        let picture = self.images.add(panes());
        let glass = self.plain.add(StandardMaterial {
            base_color_texture: Some(picture.clone()),
            emissive_texture: Some(picture),
            perceptual_roughness: 0.3,
            ..default()
        });
        for (&(part_name, high, _), forms) in parts.iter().zip(shapes) {
            for (fine, shapes) in [true, false].into_iter().zip(forms) {
                let section = Section { of: name, fine, at: middle + high, sight };
                let root = self.commands.spawn((Name::new(part_name), section, Transform::from_translation(middle), Visibility::Hidden)).id();
                for (index, mesh) in shapes.into_iter().enumerate() {
                    let Some(mesh) = mesh else { continue };
                    let part = (Mesh3d(self.meshes.add(mesh)), ChildOf(root));
                    match solid.get(index) {
                        Some(material) => self.commands.spawn((part, material.clone())),
                        None => self.commands.spawn((part, MeshMaterial3d(glass.clone()), NotShadowCaster)),
                    };
                }
            }
        }
        let bright = StandardMaterial { unlit: true, double_sided: true, cull_mode: None, ..default() };
        let flame = self.plain.add(StandardMaterial { base_color: Color::linear_rgb(5.2, 4.2, 3.4), alpha_mode: AlphaMode::Blend, ..bright.clone() });
        let glow = self.plain.add(StandardMaterial {
            base_color: Color::BLACK,
            base_color_texture: Some(self.images.add(halo())),
            alpha_mode: AlphaMode::Add,
            fog_enabled: false,
            ..bright
        });
        let (tongues, disc) = (self.meshes.add(crate::camp_art::flame()), self.meshes.add(Rectangle::new(1.0, 1.0)));
        for (k, &(at, size)) in fires.iter().enumerate() {
            let (at, sight) = (middle + at, sight.0 * 0.6);
            let light = Transform::from_translation(at + Vec3::Y * size * 0.5).with_scale(Vec3::splat(size * 9.0));
            self.commands.spawn((Blaze { flame: Some((k as f32 * 2.3, size)), sight }, Mesh3d(tongues.clone()), MeshMaterial3d(flame.clone()), Transform::from_translation(at), NotShadowCaster));
            self.commands.spawn((Blaze { flame: None, sight }, Mesh3d(disc.clone()), MeshMaterial3d(glow.clone()), light, NotShadowCaster));
        }
        self.lights.glass.push(glass);
        self.lights.glow.push(glow);
        self.lights.last = None;
    }
}

fn show(
    camera: Single<&Transform, With<Camera3d>>,
    mut forms: Query<(&Section, &mut Visibility), Without<Blaze>>,
    mut fires: Query<(&Blaze, &Transform, &mut Visibility), Without<Camera3d>>,
) {
    let seen = |shown: bool| if shown { Visibility::Inherited } else { Visibility::Hidden };
    for (form, mut visibility) in &mut forms {
        let away = camera.translation.distance(form.at);
        visibility.set_if_neq(seen(away < form.sight.0 && (away < form.sight.1) == form.fine));
    }
    for (blaze, place, mut visibility) in &mut fires {
        visibility.set_if_neq(seen(camera.translation.distance(place.translation) < blaze.sight));
    }
}

/// The fires leap, and at night they and the windows give light.
fn burn(
    motion: Res<SceneMotion>,
    camera: Single<&Transform, (With<Camera3d>, Without<Blaze>)>,
    mut lights: ResMut<Lights>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut fires: Query<(&Blaze, &mut Transform, &Visibility)>,
) {
    let t = motion.elapsed_seconds();
    for (blaze, mut place, visible) in &mut fires {
        if *visible == Visibility::Hidden {
            continue;
        }
        if let Some((own, size)) = blaze.flame {
            let leap = 0.9 + 0.16 * (t * 8.0 + own).sin() * (t * 5.1 + own * 3.0).sin();
            place.scale = Vec3::new(size, size * 1.3 * leap, size);
            place.rotation = Quat::from_rotation_y(own + 0.5 * (t * 1.3 + own).sin());
        } else {
            let facing = Transform::from_translation(place.translation).looking_at(camera.translation, Vec3::Y).rotation;
            place.set_if_neq(Transform { rotation: facing, ..*place });
        }
    }
    let night = motion.night();
    if lights.glass.is_empty() || lights.last.is_some_and(|last| (last - night).abs() < 0.02) {
        return;
    }
    lights.last = Some(night);
    let shine = 0.02 + night * 2.0;
    for glass in &lights.glass {
        if let Some(mut material) = materials.get_mut(glass) {
            material.emissive = LinearRgba::rgb(shine, shine * 0.55, shine * 0.22);
        }
    }
    let level = night * 0.8;
    for glow in &lights.glow {
        if let Some(mut material) = materials.get_mut(glow) {
            material.base_color = LinearRgba::rgb(level, level * 0.48, level * 0.17).into();
        }
    }
}
