#![allow(deprecated)] // Interaction gives the map pins their hit areas.

use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
    ui::{FocusPolicy, RelativeCursorPosition},
};
use game_core::{FOG_CELL, FOG_NX, FOG_NY, World};

use crate::{
    camera::Orbit,
    map_art::{self, Canvas},
    map_layers::Layers,
    session::Session,
};

const WIDTH: usize = FOG_NX as usize * 10;
const HEIGHT: usize = FOG_NY as usize * 10;
const CELL: f32 = FOG_CELL / 10.0;
const CORNER: Vec2 = Vec2::splat(-FOG_CELL * FOG_NY as f32 * 0.5);
const EXTENT: Vec2 = Vec2::new(WIDTH as f32 * CELL, HEIGHT as f32 * CELL);
pub(crate) const ASPECT: f32 = WIDTH as f32 / HEIGHT as f32;

const HOME: [u8; 3] = [142, 187, 253];
const RIVAL: [u8; 3] = [248, 145, 127];
const CROWN: [u8; 3] = [241, 202, 102];

#[derive(Component)]
pub(crate) struct RegionSurface;

#[derive(Clone, Copy, PartialEq, Component)]
pub(crate) enum Destination {
    Home,
    Neighbour(usize),
    Crown,
}

#[derive(PartialEq)]
struct Pin {
    at: Vec2,
    name: &'static str,
    destination: Destination,
    color: [u8; 3],
}

#[derive(Default)]
pub(crate) struct Cache {
    seed: Option<u64>,
    /// The land being drawn, beside the game: it is a second's work.
    task: Option<Task<Vec<u8>>>,
    base: Vec<u8>,
    /// The land with what nobody has seen dimmed.
    land: Vec<u8>,
    explored: Vec<u8>,
    image: Handle<Image>,
    pins: Vec<Pin>,
    elapsed: f32,
}

pub(crate) fn world_position(uv: Vec2) -> Vec2 {
    CORNER + uv * EXTENT
}

fn uv(at: Vec2) -> Vec2 {
    (at - CORNER) / EXTENT
}

pub(crate) fn render(
    mut commands: Commands,
    layers: Res<Layers>,
    session: Option<NonSend<Session>>,
    time: Res<Time<Real>>,
    mut images: ResMut<Assets<Image>>,
    surface: Single<Entity, With<RegionSurface>>,
    camera: Single<(&Camera, &GlobalTransform, &Orbit), With<Camera3d>>,
    mut cache: Local<Cache>,
) {
    let Some(session) = session.filter(|session| session.is_village()) else { return };
    let world = session.world();
    let open = layers.map && !layers.local_map;
    // Drawn once a world, a little after the village has loaded or when the map is first opened.
    if cache.seed != Some(world.map_seed()) && (open || time.elapsed_secs() > 20.0) {
        cache.seed = Some(world.map_seed());
        cache.base.clear();
        let village = world.snapshot();
        cache.task = Some(AsyncComputeTaskPool::get().spawn(async move {
            game_core::world_restore(&village).map_or_else(Vec::new, |world| landscape(&world))
        }));
    }
    if !open {
        cache.elapsed = 0.25;
        return;
    }
    cache.elapsed += time.delta_secs();
    if cache.elapsed < 0.25 && !layers.is_changed() {
        return;
    }
    cache.elapsed = 0.0;
    if let Some(land) = cache.task.as_mut().and_then(|task| block_on(poll_once(task))) {
        cache.task = None;
        let mut image = Image::new(
            Extent3d {
                width: WIDTH as u32,
                height: HEIGHT as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            land.clone(),
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        image.sampler = ImageSampler::linear();
        cache.image = images.add(image);
        cache.land = land.clone();
        cache.base = land;
        cache.explored.clear();
        commands
            .entity(*surface)
            .insert(ImageNode::new(cache.image.clone()));
    }
    let mut villages = vec![(world, "Home", Destination::Home, HOME)];
    villages.extend(session.rivals().iter().enumerate().map(|(index, rival)| {
        (
            &rival.world,
            rival.name,
            Destination::Neighbour(index),
            RIVAL,
        )
    }));
    if let Some(royal) = session.royal_city() {
        villages.push((royal, "Royal city", Destination::Crown, CROWN));
    }
    let pins: Vec<_> = villages
        .iter()
        .map(|&(village, name, destination, color)| Pin {
            at: Vec2::new(village.origin_x() as f32, village.origin_y() as f32),
            name,
            destination,
            color,
        })
        .collect();
    if cache.pins != pins {
        commands
            .entity(*surface)
            .despawn_children()
            .with_children(|map| {
                for pin in &pins {
                    let at = uv(pin.at);
                    map.spawn((
                        pin.destination,
                        Interaction::None,
                    RelativeCursorPosition::default(),
                        FocusPolicy::Block,
                        crate::audio::ClickSound,
                        UiTransform::from_translation(Val2::percent(-50.0, -135.0)),
                        BackgroundColor(Color::srgba_u8(40, 31, 22, 230)),
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Percent(at.x * 100.0),
                            top: Val::Percent(at.y * 100.0),
                            padding: UiRect::axes(Val::Px(4.0), Val::Px(2.0)),
                            ..default()
                        },
                        children![(
                            Text::new(pin.name),
                            TextFont::from_font_size(13.0),
                            TextColor(Color::srgb_u8(pin.color[0], pin.color[1], pin.color[2])),
                        )],
                    ));
                }
            });
        cache.pins = pins;
    }
    if cache.base.is_empty() {
        return;
    }
    let cache = &mut *cache;
    let scale = 1.0 / CELL;
    let explored = world.explored_flat();
    if cache.explored != explored {
        cache.land.copy_from_slice(&cache.base);
        map_art::dim_unseen(&mut cache.land, WIDTH, CORNER, scale, &explored);
        cache.explored = explored;
    }
    let Some(mut image) = images.get_mut(&cache.image) else {
        return;
    };
    let Some(data) = image.data.as_mut() else {
        return;
    };
    data.copy_from_slice(&cache.land);
    let mut canvas = Canvas { data, width: WIDTH, corner: CORNER, scale };
    map_art::draw_realm(&mut canvas, &session, layers.deposits, true);
    let home = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
    let (camera, eye, orbit) = *camera;
    if let Some(view) = map_art::view_corners(camera, eye, orbit.centre().y, 2400.0) {
        map_art::draw_view(&mut canvas, &view.map(|at| at + home), true);
    }
}

fn landscape(world: &World) -> Vec<u8> {
    let first = CORNER + Vec2::splat(CELL * 0.5);
    let land = world.natural_land_region(first.x, first.y, WIDTH as u32, HEIGHT as u32, CELL);
    let mut heights: Vec<f32> = land.iter().map(|[height, _]| *height).collect();
    map_art::join_rivers(&mut heights, WIDTH);
    // The slope is read over a few cells: over one alone the hills would look flat.
    const BESIDE: usize = 3 * (WIDTH + 1);
    heights
        .iter()
        .enumerate()
        .flat_map(|(i, &height)| {
            let previous = land[i.saturating_sub(BESIDE)][0];
            let next = land[(i + BESIDE).min(land.len() - 1)][0];
            crate::minimap::terrain_colour(height, previous - next)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regional_coordinates_cover_the_core_fog_grid() {
        assert_eq!(world_position(Vec2::ZERO), Vec2::new(-1200.0, -1200.0));
        assert_eq!(world_position(Vec2::ONE), Vec2::new(3000.0, 1200.0));
        let at = Vec2::new(2460.0, -630.0);
        assert!(world_position(uv(at)).distance(at) < 0.001);
    }
}
