//! The sun's shadow maps take turns: of the near and the far one, one is drawn each frame and the other stays as it was
//! drawn the frame before.
//!
//! Every map draws the village again, and the sun and the houses hardly move from one frame to the next. A resting map
//! keeps the view it was drawn with, so its shadows stay where they belong; only what moves casts a shadow that is one
//! frame old. When the camera moves so fast that the old view would no longer cover the screen, both are drawn.

use bevy::{
    light::{Cascades, SimulationLightSystems, cascade::Cascade},
    pbr::{LightEntity, ShadowView, ViewLightEntities, ViewShadowBindings, prepare_lights},
    platform::collections::HashMap,
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_resource::TextureId,
    },
};

/// How far a map may lag behind the camera, as a part of its width.
const LAG: f32 = 0.02;

/// Whether the even (0) or the odd (1) maps rest this frame.
#[derive(Resource, Default, Clone, ExtractResource)]
#[extract_app(RenderApp)]
struct Resting(Option<usize>);

pub(crate) struct ShadowTurnsPlugin;

impl Plugin for ShadowTurnsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Resting>()
            .add_plugins(ExtractResourcePlugin::<Resting>::default())
            .add_systems(
                PostUpdate,
                take_turns
                    .after(SimulationLightSystems::UpdateDirectionalLightCascades)
                    .before(SimulationLightSystems::UpdateLightFrusta),
            );
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.add_systems(
                Render,
                rest.in_set(RenderSystems::CreateViews).after(prepare_lights),
            );
        }
    }
}

/// Would the map as it was drawn `before` still do for what the camera sees `now`?
fn covers(before: &Cascade, now: &Cascade) -> bool {
    let turned = before.world_from_cascade.z_axis.dot(now.world_from_cascade.z_axis) < 0.999_99;
    let resized = (before.texel_size / now.texel_size - 1.0).abs() > LAG;
    let shift = now.clip_from_cascade.transform_vector3(
        now.world_from_cascade
            .inverse()
            .transform_point3(before.world_from_cascade.w_axis.truncate()),
    );
    // Clip space is two units wide.
    !turned && !resized && shift.truncate().abs().max_element() < 2.0 * LAG
}

fn take_turns(
    mut lights: Query<(Entity, &DirectionalLight, &mut Cascades)>,
    mut resting: ResMut<Resting>,
    mut drawn: Local<HashMap<(Entity, Entity), Vec<Cascade>>>,
    mut turn: Local<usize>,
) {
    *turn = 1 - *turn;
    let turn = *turn;
    let ready = lights
        .iter()
        .filter(|(_, light, _)| light.shadow_maps_enabled)
        .all(|(light, _, cascades)| {
            cascades.cascades.iter().all(|(view, now)| {
                now.len() > 1
                    && drawn.get(&(light, *view)).is_some_and(|before| {
                        before.len() == now.len()
                            && (before.iter().zip(now).skip(turn).step_by(2))
                                .all(|(before, now)| covers(before, now))
                    })
            })
        });
    resting.0 = ready.then_some(turn);
    for (light, sun, mut cascades) in &mut lights {
        if !sun.shadow_maps_enabled {
            continue;
        }
        for (view, now) in &mut cascades.cascades {
            let before = drawn.entry((light, *view)).or_default();
            if ready {
                for (now, before) in now.iter_mut().zip(&*before).skip(turn).step_by(2) {
                    *now = before.clone();
                }
            }
            before.clone_from(now);
        }
    }
}

/// Without its `ShadowView` a map is not drawn; `prepare_lights` puts it back every frame.
fn rest(
    mut commands: Commands,
    resting: Res<Resting>,
    views: Query<(&ViewLightEntities, &ViewShadowBindings)>,
    maps: Query<&LightEntity, With<ShadowView>>,
    mut texture: Local<Option<TextureId>>,
) {
    let Ok((lights, bindings)) = views.single() else {
        *texture = None;
        return;
    };
    // A new texture has nothing in it yet.
    let id = bindings.directional_light_depth_texture.id();
    if texture.replace(id) != Some(id) {
        return;
    }
    let Some(turn) = resting.0 else { return };
    for &map in &lights.lights {
        if let Ok(LightEntity::Directional { cascade_index, .. }) = maps.get(map)
            && cascade_index % 2 == turn
        {
            commands.entity(map).remove::<ShadowView>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cascade(at: Vec3, width: f32) -> Cascade {
        let world_from_cascade = Mat4::from_translation(at);
        let clip_from_cascade = Mat4::from_scale(Vec3::new(2.0 / width, 2.0 / width, 0.002));
        Cascade {
            world_from_cascade,
            clip_from_cascade,
            clip_from_world: clip_from_cascade * world_from_cascade.inverse(),
            texel_size: width / 2048.0,
        }
    }

    #[test]
    fn a_map_rests_only_while_it_still_covers_the_screen() {
        let before = cascade(Vec3::new(10.0, 0.0, 5.0), 200.0);
        assert!(covers(&before, &cascade(Vec3::new(11.0, 1.0, 5.0), 200.0)));
        assert!(!covers(&before, &cascade(Vec3::new(18.0, 0.0, 5.0), 200.0)));
        assert!(!covers(&before, &cascade(Vec3::new(10.0, 0.0, 5.0), 260.0)));
        // Nearer to or further from the sun makes no difference to what is covered.
        assert!(covers(&before, &cascade(Vec3::new(10.0, 0.0, 40.0), 200.0)));
        let mut turned = before.clone();
        turned.world_from_cascade *= Mat4::from_rotation_x(0.1);
        assert!(!covers(&before, &turned));
    }

    #[test]
    fn the_maps_take_turns() {
        let mut app = App::new();
        app.init_resource::<Resting>().add_systems(Update, take_turns);
        let camera = app.world_mut().spawn_empty().id();
        let sun = app
            .world_mut()
            .spawn((DirectionalLight { shadow_maps_enabled: true, ..default() }, Cascades::default()))
            .id();
        let mut step = |x: f32| {
            let now = vec![cascade(Vec3::X * x, 100.0), cascade(Vec3::X * x, 300.0)];
            app.world_mut().get_mut::<Cascades>(sun).unwrap().cascades.insert(camera, now);
            app.update();
            let at = app.world().get::<Cascades>(sun).unwrap().cascades[&camera]
                .iter()
                .map(|one| one.world_from_cascade.w_axis.x)
                .collect::<Vec<_>>();
            (app.world().resource::<Resting>().0, at)
        };
        assert_eq!(step(0.0), (None, vec![0.0, 0.0]));
        assert_eq!(step(0.5), (Some(0), vec![0.0, 0.5]));
        assert_eq!(step(1.0), (Some(1), vec![1.0, 0.5]));
        assert_eq!(step(1.5), (Some(0), vec![1.0, 1.5]));
        // A jump: both are drawn.
        assert_eq!(step(50.0), (None, vec![50.0, 50.0]));
    }
}
