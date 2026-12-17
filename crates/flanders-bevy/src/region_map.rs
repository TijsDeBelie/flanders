#![allow(deprecated)] // Interaction gives the map pins their hit areas.

use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    ui::{FocusPolicy, RelativeCursorPosition},
};
use game_core::{FOG_CELL, FOG_NX, FOG_NY, World};

use crate::{camera::Orbit, map_layers::Layers, session::Session};

const WIDTH: usize = FOG_NX as usize * 4;
const HEIGHT: usize = FOG_NY as usize * 4;
const CELL: f32 = FOG_CELL / 4.0;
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
    base: Vec<u8>,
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
    orbit: Single<&Orbit>,
    mut cache: Local<Cache>,
) {
    if !layers.map || layers.local_map {
        cache.elapsed = 0.25;
        return;
    }
    let Some(session) = session else { return };
    cache.elapsed += time.delta_secs();
    if cache.elapsed < 0.25 && !layers.is_changed() {
        return;
    }
    cache.elapsed = 0.0;
    let world = session.world();
    if cache.seed != Some(world.map_seed()) {
        cache.seed = Some(world.map_seed());
        cache.base = landscape(world);
        let mut image = Image::new(
            Extent3d {
                width: WIDTH as u32,
                height: HEIGHT as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            cache.base.clone(),
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        image.sampler = ImageSampler::nearest();
        cache.image = images.add(image);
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
    let Some(mut image) = images.get_mut(&cache.image) else {
        return;
    };
    let Some(data) = image.data.as_mut() else {
        return;
    };
    data.copy_from_slice(&cache.base);
    if layers.deposits {
        for (at, color) in crate::minimap::deposit_markers(&world.deposits_flat()) {
            mark(data, at, 1, color);
        }
    }
    for (village, _, _, color) in villages {
        for building in village.buildings_flat().chunks_exact(10) {
            mark(data, Vec2::new(building[2], building[3]), 0, color);
        }
        for army in village.det_flat().chunks_exact(17) {
            mark(data, Vec2::new(army[1], army[2]), 2, color);
        }
    }
    for place in world.neutrals_flat().chunks_exact(4) {
        mark(data, Vec2::new(place[1], place[2]), 1, [233, 193, 128]);
    }
    let explored = world.explored_flat();
    for (cell, rgba) in data.chunks_exact_mut(4).enumerate() {
        let fog = (cell / WIDTH / 4) * FOG_NX as usize + (cell % WIDTH / 4);
        if explored.get(fog) == Some(&0) {
            for (channel, shade) in rgba[..3].iter_mut().zip([8, 10, 14]) {
                *channel = ((*channel as u16 * 97 + shade * 158) / 255) as u8;
            }
        }
    }
    let home = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
    mark(data, home, 2, HOME);
    mark(data, orbit.centre().xz() + home, 1, [255, 255, 255]);
}

fn landscape(world: &World) -> Vec<u8> {
    let first = CORNER + Vec2::splat(CELL * 0.5);
    let land = world.natural_land_region(first.x, first.y, WIDTH as u32, HEIGHT as u32, CELL);
    land.iter()
        .enumerate()
        .flat_map(|(i, &[height, _])| {
            let previous = land[i.saturating_sub(WIDTH + 1)][0];
            let next = land[(i + WIDTH + 1).min(land.len() - 1)][0];
            crate::minimap::terrain_colour(height, previous - next)
        })
        .collect()
}

fn mark(data: &mut [u8], at: Vec2, radius: i32, color: [u8; 3]) {
    let cell = ((at - CORNER) / CELL).floor().as_ivec2();
    for y in (cell.y - radius).max(0)..=(cell.y + radius).min(HEIGHT as i32 - 1) {
        for x in (cell.x - radius).max(0)..=(cell.x + radius).min(WIDTH as i32 - 1) {
            let index = (y as usize * WIDTH + x as usize) * 4;
            data[index..index + 3].copy_from_slice(&color);
        }
    }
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
