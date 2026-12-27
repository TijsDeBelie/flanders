#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.

use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    ui::{FocusPolicy, RelativeCursorPosition, UiSystems},
};
use crate::{
    camera::Orbit,
    construction::{ConstructionInput, ConstructionMenu},
    help::HelpState,
    map_art::Canvas,
    scene::WorldScene,
    session::Session,
    terrain::RADIUS,
};

/// The map's pixels a side, and how large the small map shows them.
const SIDE: usize = 384;
const SHOWN: f32 = 192.0;
const MARGIN: f32 = 6.0;
/// How wide the whole card is, with its edges.
pub(crate) const CARD: f32 = SHOWN + 2.0 * (MARGIN + 1.0);
const DIAMETER: f32 = RADIUS * 2.0;

pub struct MinimapPlugin;

impl Plugin for MinimapPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, layout)
            .add_systems(
                PreUpdate,
                recenter
                    .after(crate::key_bindings::BindingsInput)
                    .after(UiSystems::Focus)
                    .after(ConstructionInput),
            )
            .add_systems(Update, (update_map, fold));
    }
}

#[derive(Component)]
pub(crate) struct MapArea;

#[derive(Component)]
struct MapPanel;

#[derive(Component)]
pub(crate) struct MapCaption;
#[derive(Component)]
struct MapHint;
#[derive(Component)]
struct MapChevron;

/// A click on the caption folds the map away to its caption, as in the browser.
#[allow(clippy::type_complexity)]
fn fold(
    caption: Query<&Interaction, (Changed<Interaction>, With<MapCaption>)>,
    keys: Res<crate::key_bindings::StrategyKeys>,
    menu: Res<ConstructionMenu>,
    help: Res<HelpState>,
    mut map: Query<&mut Node, (With<MapArea>, Without<MapHint>)>,
    mut hint: Query<&mut Node, (With<MapHint>, Without<MapArea>)>,
    mut row: Query<
        &mut Node,
        (
            With<crate::map_layers::LayerRow>,
            Without<MapArea>,
            Without<MapHint>,
        ),
    >,
    mut chevron: Query<&mut Text, With<MapChevron>>,
) {
    let key = keys.just_pressed(KeyCode::KeyN) && !menu.is_open() && !help.captures_input();
    if !key
        && !caption
            .iter()
            .any(|interaction| *interaction == Interaction::Pressed)
    {
        return;
    }
    for mut node in &mut map {
        node.display = if node.display == Display::None {
            Display::Flex
        } else {
            Display::None
        };
        let open = node.display != Display::None;
        for mut hint in &mut hint {
            hint.display = if open { Display::Flex } else { Display::None };
        }
        for mut row in &mut row {
            row.display = if open { Display::Flex } else { Display::None };
        }
        for mut text in &mut chevron {
            text.0 = if open { "▾" } else { "▸" }.into();
        }
    }
}

#[derive(Resource)]
pub(crate) struct MapPixels {
    pub(crate) image: Handle<Image>,
    /// The land by itself; with what nobody has seen dimmed; and with everything on it.
    base: Vec<u8>,
    land: Vec<u8>,
    drawn: Vec<u8>,
    explored: Vec<u8>,
    revision: Option<(u64, bool)>,
    /// Whose the land is, and in which territory every pixel lies.
    held: crate::territories::Land,
    cells: Vec<u8>,
    view: [Vec2; 4],
    waited: f32,
}

fn layout(
    mut commands: Commands,
    scene: Res<WorldScene>,
    session: Option<NonSend<Session>>,
    mut images: ResMut<Assets<Image>>,
    fonts: Res<crate::ui_fonts::UiFonts>,
) {
    if !session.is_some_and(|session| session.is_village()) {
        return;
    }
    let ground = scene.ground();
    let height = |local: Vec2| {
        // The last vertex belongs to the boundary, which Ground::height excludes.
        ground
            .height(local.clamp(Vec2::splat(-RADIUS + 3.0), Vec2::splat(RADIUS - 3.0)))
            .unwrap_or(0.0)
    };
    let place = |pixel: usize| point_for_pixel(pixel % SIDE, pixel / SIDE);
    let mut heights: Vec<f32> = (0..SIDE * SIDE).map(|pixel| height(place(pixel))).collect();
    crate::map_art::join_rivers(&mut heights, SIDE);
    let mut base = Vec::with_capacity(SIDE * SIDE * 4);
    for (pixel, level) in heights.into_iter().enumerate() {
        let a = height(place(pixel) - Vec2::splat(5.0));
        let b = height(place(pixel) + Vec2::splat(5.0));
        base.extend_from_slice(&terrain_colour(level, a - b));
    }
    let mut image = Image::new(
        Extent3d {
            width: SIDE as u32,
            height: SIDE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        base.clone(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    let image = images.add(image);
    commands.insert_resource(MapPixels {
        image: image.clone(),
        land: base.clone(),
        drawn: base.clone(),
        base,
        explored: Vec::new(),
        revision: None,
        held: default(),
        cells: Vec::new(),
        view: [Vec2::ZERO; 4],
        waited: 0.0,
    });
    commands
        .spawn((
            MapPanel,
            ZIndex(1),
            // The browser's minimap card (style.css `#minimap-card`).
            BackgroundColor(Color::srgb_u8(47, 37, 27)),
            BorderColor::all(Color::srgb_u8(107, 85, 54)),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(14.0),
                bottom: Val::Px(14.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(MARGIN)),
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..default()
            },
        ))
        .with_children(|panel| {
            let gold = Color::srgb_u8(217, 181, 106);
            panel
                .spawn((
                    MapCaption,
                    Interaction::None,
                    FocusPolicy::Block,
                    crate::audio::ClickSound,
                    Node {
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Baseline,
                        column_gap: Val::Px(8.0),
                        padding: UiRect::new(Val::Px(2.0), Val::Px(2.0), Val::ZERO, Val::Px(2.0)),
                        ..default()
                    },
                ))
                .with_children(|caption| {
                    caption.spawn((
                        Text::new("REALM"),
                        TextFont::from_font_size(12.0).with_font(fonts.display.clone()),
                        TextColor(gold),
                    ));
                    caption.spawn((
                        MapHint,
                        Text::new("click to travel"),
                        TextFont::from_font_size(11.0).with_font(fonts.display.clone()),
                        TextColor(gold),
                        Node {
                            flex_grow: 1.0,
                            ..default()
                        },
                    ));
                    caption.spawn((
                        MapChevron,
                        Text::new("▾"),
                        TextFont::from_font_size(12.0).with_font(fonts.symbols.clone()),
                        TextColor(gold),
                    ));
                });
            panel
                .spawn((
                    MapArea,
                    Interaction::None,
                    RelativeCursorPosition::default(),
                    FocusPolicy::Block,
                    ImageNode::new(image),
                    Node {
                        width: Val::Px(SHOWN),
                        height: Val::Px(SHOWN),
                        overflow: Overflow::clip(),
                        ..default()
                    },
                ))
                ;
            crate::map_layers::buttons(panel);
        });
}

fn recenter(
    mouse: Res<ButtonInput<MouseButton>>,
    pointer: Option<Single<&RelativeCursorPosition, With<MapArea>>>,
    help: Res<HelpState>,
    menu: Res<ConstructionMenu>,
    scene: Res<WorldScene>,
    mut orbit: Single<&mut Orbit>,
) {
    if !mouse.just_pressed(MouseButton::Left) || help.captures_input() || menu.is_open() {
        return;
    }
    let Some(point) = pointer
        .filter(|pointer| pointer.cursor_over)
        .and_then(|pointer| pointer.normalized)
    else {
        return;
    };
    travel_to(point, &scene, &mut orbit);
}

/// Moves the camera to a point of the map (0..1 across, from its top left corner).
pub(crate) fn travel_to(point: Vec2, scene: &WorldScene, orbit: &mut Orbit) {
    let at = (point * DIAMETER).clamp(Vec2::splat(-RADIUS + 3.0), Vec2::splat(RADIUS - 3.0));
    let y = scene
        .ground()
        .height(at)
        .unwrap_or(scene.centre_height())
        .max(0.0);
    orbit.recenter(Vec3::new(at.x, y, at.y));
}

fn update_map(
    session: Option<NonSend<Session>>,
    pixels: Option<ResMut<MapPixels>>,
    mut images: ResMut<Assets<Image>>,
    scene: Res<WorldScene>,
    help: Res<HelpState>,
    menu: Res<ConstructionMenu>,
    layers: Res<crate::map_layers::Layers>,
    time: Res<Time<Real>>,
    camera: Single<(&Camera, &GlobalTransform, &Orbit), With<Camera3d>>,
    panel: Option<Single<&mut Node, With<MapPanel>>>,
) {
    let (Some(session), Some(mut pixels), Some(mut panel)) = (session, pixels, panel) else {
        return;
    };
    let visible = !help.is_open() && !menu.is_open();
    let display = if visible {
        Display::Flex
    } else {
        Display::None
    };
    if panel.display != display {
        panel.display = display;
    }
    let pixels = &mut *pixels;
    pixels.waited += time.delta_secs();
    if !visible && !layers.map || pixels.waited < 0.1 {
        return;
    }
    let revision = (session.revision(), layers.deposits);
    let (camera, eye, orbit) = *camera;
    let scale = SIDE as f32 / DIAMETER;
    let view = crate::map_art::view_corners(camera, eye, orbit.centre().y, DIAMETER * 2.0)
        .unwrap_or([orbit.centre().xz(); 4]);
    let same = pixels.revision == Some(revision);
    if same && view.iter().zip(&pixels.view).all(|(a, b)| a.distance(*b) * scale < 0.5) {
        return;
    }
    pixels.waited = 0.0;
    let origin = scene.ground().origin();
    let corner = origin - Vec2::splat(RADIUS);
    if !same {
        let explored = session.world().explored_flat();
        let held = crate::territories::Land::of(&session);
        let grid = crate::territories::Grid { first: corner + Vec2::splat(0.5 / scale), width: SIDE, step: 1.0 / scale };
        if pixels.cells.is_empty() {
            pixels.cells = crate::territories::cells(session.world().map_seed(), grid, SIDE);
            // (nobody owns the water)
            for (cell, colour) in pixels.cells.iter_mut().zip(pixels.base.chunks_exact(4)) {
                if colour[2] > colour[1].saturating_add(8) {
                    *cell = crate::territories::NOBODY;
                }
            }
        }
        if pixels.explored != explored || pixels.held != held {
            pixels.land.copy_from_slice(&pixels.base);
            held.tint(&mut pixels.land, &pixels.cells, grid);
            pixels.held = held;
            crate::map_art::dim_unseen(&mut pixels.land, SIDE, corner, scale, &explored);
            pixels.explored = explored;
        }
        pixels.drawn.copy_from_slice(&pixels.land);
        let mut canvas = Canvas { data: &mut pixels.drawn, width: SIDE, corner, scale };
        crate::map_art::draw_realm(&mut canvas, &session, &pixels.held, layers.deposits, false);
        pixels.revision = Some(revision);
    }
    pixels.view = view;
    let Some(mut image) = images.get_mut(&pixels.image) else {
        return;
    };
    let Some(data) = image.data.as_mut() else {
        return;
    };
    data.copy_from_slice(&pixels.drawn);
    let mut canvas = Canvas { data, width: SIDE, corner, scale };
    crate::map_art::draw_view(&mut canvas, &view.map(|at| at + origin), false);
    crate::map_art::draw_away(&mut canvas, orbit.centre().xz() + origin);
}

fn point_for_pixel(column: usize, row: usize) -> Vec2 {
    (Vec2::new(column as f32 + 0.5, row as f32 + 0.5) / SIDE as f32 - Vec2::splat(0.5)) * DIAMETER
}

pub(crate) fn terrain_colour(height: f32, relief: f32) -> [u8; 4] {
    let colour = if height < 0.0 {
        Vec3::new(46.0, 104.0, 140.0) - Vec3::new(14.0, 26.0, 26.0) * (-height / 4.0).min(1.0)
    } else if height < 1.4 {
        Vec3::new(217.0, 197.0, 140.0)
    } else if height < 28.0 {
        Vec3::new(96.0, 138.0, 62.0) + Vec3::new(40.0, -4.0, 14.0) * (height / 28.0)
    } else if height < 62.0 {
        Vec3::new(128.0, 128.0, 110.0) + Vec3::new(20.0, 12.0, 30.0) * ((height - 28.0) / 34.0)
    } else {
        Vec3::splat(236.0)
    };
    let lit = (colour * (1.0 + (relief * 0.12).clamp(-1.0, 1.0) * 0.35)).min(Vec3::splat(255.0));
    [lit.x as u8, lit.y as u8, lit.z as u8, 255]
}

pub(crate) fn deposit_markers(deposits: &[f32]) -> impl Iterator<Item = (Vec2, [u8; 3])> + '_ {
    let colors = [[212, 202, 184], [199, 125, 90], [175, 186, 203], [251, 204, 65]];
    deposits.chunks_exact(5).filter_map(move |deposit| {
        let color = *colors.get(deposit[0] as usize)?;
        (deposit[3] > 0.0).then_some((Vec2::new(deposit[1], deposit[2]), color))
    })
}

