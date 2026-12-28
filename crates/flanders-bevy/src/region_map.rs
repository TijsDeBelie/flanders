#![allow(deprecated)] // Interaction gives the map pins their hit areas.

use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
    ui::{FocusPolicy, RelativeCursorPosition},
};
use game_core::{
    FOG_CELL, FOG_NX, FOG_NY, World,
    shires::{GOLD, Shire, shires},
};

use crate::{
    camera::Orbit,
    map_art::{self, Canvas},
    map_layers::Layers,
    session::Session,
    territories::{self, Grid, Land},
};

/// How far the map goes on to the west of the land that armies walk: to the edge of the sea round the Holy Isle.
const WEST: usize = ((-1200.0 - game_core::X_MIN) / FOG_CELL) as usize;
const WIDTH: usize = (FOG_NX as usize + WEST) * 10;
const HEIGHT: usize = FOG_NY as usize * 10;
const CELL: f32 = FOG_CELL / 10.0;
const CORNER: Vec2 = Vec2::new(-FOG_CELL * (FOG_NY as f32 * 0.5 + WEST as f32), -FOG_CELL * FOG_NY as f32 * 0.5);
const EXTENT: Vec2 = Vec2::new(WIDTH as f32 * CELL, HEIGHT as f32 * CELL);
const GRID: Grid = Grid { first: Vec2::new(CORNER.x + CELL * 0.5, CORNER.y + CELL * 0.5), width: WIDTH, step: CELL };
pub(crate) const ASPECT: f32 = WIDTH as f32 / HEIGHT as f32;

const HOME: [u8; 3] = [142, 187, 253];
const RIVAL: [u8; 3] = [248, 145, 127];
const CROWN: [u8; 3] = [241, 202, 102];
const CHURCH: [u8; 3] = [236, 230, 246];
const HARBOUR: [u8; 3] = [140, 218, 212];
const THIEVES: [u8; 3] = [226, 160, 186];
const COMPANIES: [u8; 3] = [240, 158, 112];
const FAIR: [u8; 3] = [246, 196, 128];

#[derive(Component)]
pub(crate) struct RegionSurface;

#[derive(Clone, Copy, PartialEq, Component)]
pub(crate) enum Destination {
    Home,
    Neighbour(usize),
    Crown,
    Church,
    Harbour,
    Den,
    Fort,
    Fair,
    Territory(usize),
}

/// The name of a territory on the map, and what it pays its holder if that is the player.
#[derive(PartialEq)]
struct Label {
    at: Vec2,
    name: String,
    pays: Option<String>,
    held: bool,
    shire: usize,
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
    task: Option<Task<(Vec<u8>, Vec<u8>)>>,
    base: Vec<u8>,
    /// In which territory every pixel lies, and whose they were when `land` was drawn.
    cells: Vec<u8>,
    held: Land,
    labels: Vec<Label>,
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
        let village = world.clone();
        cache.task = Some(AsyncComputeTaskPool::get().spawn(async move {
            landscape(&village)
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
    if let Some((land, cells)) = cache.task.as_mut().and_then(|task| block_on(poll_once(task))) {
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
        cache.cells = cells;
        cache.base = land;
        cache.explored.clear();
        commands
            .entity(*surface)
            .insert(ImageNode::new(cache.image.clone()));
    }
    let held = Land::of(&session);
    let explored = world.explored_flat();
    let ink = |tag: i32, usual: map_art::Rgb| held.colour(tag).map_or(usual, |colour| map_art::light(map_art::light(colour)));
    let mut villages = vec![(world, "Home", Destination::Home, ink(session.my_tag(), HOME))];
    villages.extend(session.rivals().iter().enumerate().map(|(index, rival)| {
        (
            &*rival.world,
            rival.name,
            Destination::Neighbour(index),
            ink(rival.tag, RIVAL),
        )
    }));
    if let Some(royal) = session.royal_city() {
        villages.push((royal, "Royal city", Destination::Crown, CROWN));
    }
    if let Some(holy) = session.holy_city() {
        villages.push((holy, "Holy Isle", Destination::Church, CHURCH));
    }
    if let Some(harbour) = session.harbour_city() {
        villages.push((harbour, "Great Harbour", Destination::Harbour, HARBOUR));
    }
    if let Some(den) = session.thieves_den() {
        villages.push((den, "Thieves' den", Destination::Den, THIEVES));
    }
    if let Some(fort) = session.fortress() {
        villages.push((fort, "Free Companies", Destination::Fort, COMPANIES));
    }
    let mut pins: Vec<_> = villages
        .iter()
        .map(|&(village, name, destination, color)| Pin {
            at: Vec2::new(village.origin_x() as f32, village.origin_y() as f32),
            name,
            destination,
            color,
        })
        .collect();
    if let Some(at) = map_art::fair_place(world) {
        pins.push(Pin { at, name: "The Great Fair", destination: Destination::Fair, color: FAIR });
    }
    let labels = labels(world, &held, &explored, &pins);
    if cache.pins != pins || cache.labels != labels {
        commands
            .entity(*surface)
            .despawn_children()
            .with_children(|map| {
                for label in &labels {
                    put_label(map, label);
                }
                for tunnel in game_core::tunnels_flat(world.map_seed()).chunks_exact(4) {
                    name_tunnel(map, Vec2::new(tunnel[0] + tunnel[2], tunnel[1] + tunnel[3]) * 0.5);
                }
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
        (cache.pins, cache.labels) = (pins, labels);
    }
    if cache.base.is_empty() {
        return;
    }
    let cache = &mut *cache;
    let scale = 1.0 / CELL;
    if cache.explored != explored || cache.held != held {
        cache.land.copy_from_slice(&cache.base);
        held.tint(&mut cache.land, &cache.cells, GRID);
        cache.held = held;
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
    map_art::draw_realm(&mut canvas, &session, &cache.held, layers.deposits, true);
    let home = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
    let (camera, eye, orbit) = *camera;
    if let Some(view) = map_art::view_corners(camera, eye, orbit.centre().y, 2400.0) {
        map_art::draw_view(&mut canvas, &view.map(|at| at + home), true);
    }
}

/// The names of the territories that have been seen; where somebody lives the village's own name stands.
fn labels(world: &World, held: &Land, explored: &[u8], pins: &[Pin]) -> Vec<Label> {
    let map = shires(world.map_seed());
    // (not under the name of a village)
    let under = |shire: &Shire| pins.iter().any(|pin| (uv(Vec2::new(shire.x, shire.y)) - uv(pin.at) + Vec2::new(0.0, 0.028)).abs().cmplt(Vec2::new(0.05, 0.026)).all());
    let seen = map.list.iter().enumerate().filter(|(j, shire)| !held.is_home(*j) && !under(shire) && map_art::is_explored(explored, Vec2::new(shire.x, shire.y)));
    seen.map(|(j, shire)| Label {
        at: Vec2::new(shire.x, shire.y),
        name: shire.name.clone(),
        pays: world.holds_shire(j).then(|| {
            if let Some(revolt) = world.revolt(j) {
                return format!("In revolt: {} day{}", revolt.days, if revolt.days == 1 { "" } else { "s" });
            }
            let (good, amount) = shire.good();
            format!("+{GOLD} gold +{amount} {}", crate::campaign::RESOURCE_NAMES[usize::from(good)])
        }),
        held: held.holder(j).is_some(),
        shire: j,
    })
    .collect()
}

/// What the dashed line is.
fn name_tunnel(map: &mut ChildSpawnerCommands, middle: Vec2) {
    let at = uv(middle);
    map.spawn((
        Text::new("Tunnel"),
        TextFont::from_font_size(11.0),
        TextColor(Color::srgb_u8(255, 233, 168)),
        TextShadow { offset: Vec2::splat(1.0), color: Color::srgba(0.0, 0.0, 0.0, 0.75) },
        Node { position_type: PositionType::Absolute, left: Val::Percent(at.x * 100.0 + 0.9), top: Val::Percent(at.y * 100.0 - 1.2), ..default() },
    ));
}

fn put_label(map: &mut ChildSpawnerCommands, label: &Label) {
    let at = uv(label.at);
    let ink = if label.held { Color::srgb_u8(255, 248, 228) } else { Color::srgba_u8(244, 236, 214, 225) };
    map.spawn((
        Destination::Territory(label.shire),
        Interaction::None,
        RelativeCursorPosition::default(),
        FocusPolicy::Block,
        crate::audio::ClickSound,
        UiTransform::from_translation(Val2::percent(-50.0, -50.0)),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(at.x * 100.0),
            top: Val::Percent(at.y * 100.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            ..default()
        },
    ))
    .with_children(|lines| {
        let shadow = TextShadow { offset: Vec2::splat(1.0), color: Color::srgba(0.0, 0.0, 0.0, 0.75) };
        lines.spawn((Text::new(label.name.clone()), TextFont::from_font_size(12.0), TextColor(ink), shadow, crate::dutch::Verbatim));
        if let Some(pays) = &label.pays {
            lines.spawn((
                BackgroundColor(Color::srgba_u8(40, 31, 22, 220)),
                Node { padding: UiRect::axes(Val::Px(4.0), Val::Px(1.0)), border_radius: BorderRadius::all(Val::Px(6.0)), ..default() },
                children![(Text::new(pays.clone()), TextFont::from_font_size(11.0), TextColor(Color::srgb_u8(241, 214, 140)))],
            ));
        }
    });
}

/// The land as it looks from above, and in which territory every pixel of it lies.
fn landscape(world: &World) -> (Vec<u8>, Vec<u8>) {
    let first = GRID.first;
    let land = world.natural_land_region(first.x, first.y, WIDTH as u32, HEIGHT as u32, CELL);
    let mut heights: Vec<f32> = land.iter().map(|[height, _]| *height).collect();
    map_art::join_rivers(&mut heights, WIDTH);
    // The slope is read over a few cells: over one alone the hills would look flat.
    const BESIDE: usize = 3 * (WIDTH + 1);
    let mut cells = territories::cells(world.map_seed(), GRID, HEIGHT);
    for (cell, height) in cells.iter_mut().zip(&heights) {
        if *height < 0.0 {
            *cell = territories::NOBODY;
        }
    }
    let land = heights
        .iter()
        .enumerate()
        .flat_map(|(i, &height)| {
            let previous = land[i.saturating_sub(BESIDE)][0];
            let next = land[(i + BESIDE).min(land.len() - 1)][0];
            crate::minimap::terrain_colour(height, previous - next)
        })
        .collect();
    (land, cells)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regional_coordinates_cover_the_core_fog_grid() {
        assert_eq!(world_position(Vec2::ZERO), Vec2::new(-2160.0, -1200.0));
        assert_eq!(world_position(Vec2::ONE), Vec2::new(3000.0, 1200.0));
        let at = Vec2::new(-1760.0, -630.0);
        assert!(world_position(uv(at)).distance(at) < 0.001);
    }
}
