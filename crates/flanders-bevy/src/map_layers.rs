#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! The three buttons under the minimap, as in the browser: the full-screen map (M), how far wells
//! and towers reach (C) and the ore and stone deposits with what is left in them (V).

use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    prelude::*,
    render::render_resource::PrimitiveTopology,
    ui::{FocusPolicy, RelativeCursorPosition},
};
use game_core::radii::{self, FX_FIRE_FULL, FX_FIRE_HALF, FX_SHOOT, FX_YARD_HELP};

use crate::{
    camera::Orbit,
    construction::ConstructionMenu,
    ghost::{Ring, ring_mesh},
    help::HelpState,
    news::{News, Tone},
    region_map::{Destination, RegionSurface},
    scene::WorldScene,
    session::Session,
    ui_fonts::UiFonts,
};

const WELL: u8 = 16;
const TOWER: u8 = 3;
const YARD: u8 = 20;
const KEEP: u8 = 26;
/// Walls, roads and the like are not checked for a well (as `NO_FIRE_CHECK` in main.ts).
const NO_FIRE_CHECK: [u8; 7] = [2, 21, 22, 23, 37, 38, 44];
const DEPOSITS: [&str; 4] = ["Stone outcrop", "Clay bank", "Iron vein", "Gold vein"];
const LABELS: usize = 48;
const STRIDE: usize = 10;

const WOOD_3: Color = Color::srgb_u8(61, 48, 34);
const EDGE: Color = Color::srgb_u8(107, 85, 54);
const GOLD: Color = Color::srgb_u8(217, 181, 106);
const INK: Color = Color::srgb_u8(232, 220, 196);

pub struct MapLayersPlugin;

impl Plugin for MapLayersPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Layers>()
            .add_systems(Startup, setup)
            .add_systems(PreUpdate, keys.after(crate::confirm::ModalInput))
            .add_systems(
                Update,
                (
                    (press, map_scope, travel, full_map, crate::region_map::render).chain(),
                    look, reach, deposit_labels, walking_paths,
                ),
            );
    }
}

/// Which layers are on.
#[derive(Resource, Default)]
pub(crate) struct Layers {
    pub(crate) map: bool,
    pub(crate) local_map: bool,
    pub(crate) reach: bool,
    pub(crate) deposits: bool,
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Layer {
    Map,
    Reach,
    Deposits,
}

#[derive(Component)]
pub(crate) struct LayerRow;
#[derive(Component)]
struct FullMap;
#[derive(Component)]
struct FullMapImage;
#[derive(Component)]
struct MapScope(bool);
#[derive(Component)]
struct CloseMap;
#[derive(Component)]
struct ReachRings;

#[derive(Component)]
struct WalkingPaths;
#[derive(Component)]
struct DepositLabel(usize);

/// The row of buttons, spawned into the minimap card.
pub(crate) fn buttons(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            LayerRow,
            Node {
                column_gap: Val::Px(4.0),
                ..default()
            },
        ))
        .with_children(|row| {
            for (layer, label) in [
                (Layer::Map, "Map"),
                (Layer::Reach, "Reach"),
                (Layer::Deposits, "Deposits"),
            ] {
                row.spawn((
                    layer,
                    Interaction::None,
                    FocusPolicy::Block,
                    crate::audio::ClickSound,
                    BackgroundColor(WOOD_3),
                    BorderColor::all(EDGE),
                    Node {
                        flex_grow: 1.0,
                        flex_basis: Val::ZERO,
                        justify_content: JustifyContent::Center,
                        padding: UiRect::axes(Val::Px(4.0), Val::Px(4.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        ..default()
                    },
                    children![(
                        Text::new(label),
                        TextFont::from_font_size(12.5),
                        TextColor(INK),
                    )],
                ));
            }
        });
}

fn setup(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        WalkingPaths,
        Mesh3d(meshes.add(path_lines(vec![[0.0; 3]; 2], vec![[0.0; 4]; 2]))),
        MeshMaterial3d(materials.add(StandardMaterial {
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            depth_bias: 25.0,
            ..default()
        })),
        Transform::default(),
        NotShadowCaster,
        Visibility::Hidden,
    ));
    commands.spawn((
        ReachRings,
        Mesh3d(meshes.add(ring_mesh(&[(Vec2::ZERO, 1.0, [0.0; 4])], &|_| None))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::WHITE,
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            depth_bias: 30.0,
            double_sided: true,
            cull_mode: None,
            ..default()
        })),
        NotShadowCaster,
        Transform::default(),
        Visibility::Hidden,
    ));
    for index in 0..LABELS {
        commands.spawn((
            DepositLabel(index),
            Text::new(""),
            TextFont::from_font_size(12.5),
            TextColor(INK),
            BackgroundColor(Color::srgba_u8(36, 28, 20, 215)),
            BorderColor::all(EDGE),
            Node {
                position_type: PositionType::Absolute,
                padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..default()
            },
            GlobalZIndex(-1),
            Visibility::Hidden,
        ));
    }
    commands
        .spawn((
            FullMap,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(Color::srgba(0.04, 0.03, 0.02, 0.72)),
            GlobalZIndex(48),
            Node {
                position_type: PositionType::Absolute,
                left: Val::ZERO,
                right: Val::ZERO,
                top: Val::ZERO,
                bottom: Val::ZERO,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|backdrop| {
            backdrop
                .spawn((
                    BackgroundColor(Color::srgb_u8(47, 37, 27)),
                    BorderColor::all(EDGE),
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(8.0),
                        padding: UiRect::all(Val::Px(10.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(4.0)),
                        ..default()
                    },
                ))
                .with_children(|card| {
                    card.spawn(Node {
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(12.0),
                        ..default()
                    })
                    .with_children(|head| {
                        head.spawn((
                            Text::new("The Realm"),
                            TextFont::from_font_size(20.0).with_font(fonts.display.clone()),
                            TextColor(GOLD),
                        ));
                        head.spawn((
                            Text::new("Click to travel near home · Right-click a settlement to inspect"),
                            TextFont::from_font_size(13.0),
                            TextColor(Color::srgb_u8(185, 168, 136)),
                            Node {
                                flex_grow: 1.0,
                                ..default()
                            },
                        ));
                        head.spawn((
                            CloseMap,
                            Interaction::None,
                            crate::audio::ClickSound,
                            BackgroundColor(WOOD_3),
                            BorderColor::all(EDGE),
                            Node {
                                padding: UiRect::axes(Val::Px(8.0), Val::Px(2.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                border_radius: BorderRadius::all(Val::Px(3.0)),
                                ..default()
                            },
                            children![(
                                Text::new("✕"),
                                TextFont::from_font_size(14.0).with_font(fonts.symbols.clone()),
                                TextColor(INK),
                            )],
                        ));
                    });
                    card.spawn((
                        FullMapImage,
                        Interaction::None,
                        RelativeCursorPosition::default(),
                        FocusPolicy::Block,
                        Node {
                            width: Val::VMin(76.0),
                            height: Val::VMin(76.0),
                            display: Display::None,
                            ..default()
                        },
                    ));
                    card.spawn((
                        RegionSurface,
                        Interaction::None,
                        RelativeCursorPosition::default(),
                        FocusPolicy::Block,
                        Node {
                            width: Val::VMin(88.0),
                            height: Val::VMin(88.0 / crate::region_map::ASPECT),
                            ..default()
                        },
                    ));
                    card.spawn(Node {
                        column_gap: Val::Px(6.0),
                        ..default()
                    }).with_children(|row| {
                        for (scope, label) in [(false, "Realm"), (true, "Village")] {
                            row.spawn((
                                MapScope(scope),
                                Interaction::None,
                                FocusPolicy::Block,
                                crate::audio::ClickSound,
                                BackgroundColor(WOOD_3),
                                Node {
                                    padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                                    ..default()
                                },
                                children![(Text::new(label), TextFont::from_font_size(13.0), TextColor(INK))],
                            ));
                        }
                        row.spawn((
                            Layer::Deposits,
                            Interaction::None,
                            FocusPolicy::Block,
                            crate::audio::ClickSound,
                            BackgroundColor(WOOD_3),
                            BorderColor::all(EDGE),
                            Node {
                                padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                ..default()
                            },
                            children![(Text::new("Deposits"), TextFont::from_font_size(13.0), TextColor(INK))],
                        ));
                    });
                });
        });
}

/// Whether the keyboard is free for the layer keys (no typing, no screen over the game).
fn keys_free(
    menu: &ConstructionMenu,
    help: &HelpState,
    settings: &crate::settings::SettingsScreen,
    game_menu: &crate::menu::GameMenu,
) -> bool {
    !menu.is_open() && !help.captures_input() && !settings.is_open() && !game_menu.is_open()
}

#[allow(clippy::too_many_arguments)]
fn keys(
    mut keyboard: ResMut<ButtonInput<KeyCode>>,
    prefs: Res<crate::settings::Prefs>,
    menu: Res<ConstructionMenu>,
    help: Res<HelpState>,
    settings: Res<crate::settings::SettingsScreen>,
    game_menu: Res<crate::menu::GameMenu>,
    session: Option<NonSend<Session>>,
    mut layers: ResMut<Layers>,
    mut news: ResMut<News>,
) {
    let Some(session) = session.filter(|session| session.is_village()) else {
        return;
    };
    // Esc closes the map and goes no further (the game menu would open under it).
    if layers.map && keyboard.just_pressed(KeyCode::Escape) {
        layers.map = false;
        keyboard.reset(KeyCode::Escape);
        return;
    }
    if !keys_free(&menu, &help, &settings, &game_menu) {
        return;
    }
    let pressed = |key| keyboard.just_pressed(crate::key_bindings::assigned(&prefs.key_bindings, key));
    // V orders a fall-back while a battle is on (battle_controls.rs).
    let battle = session
        .world()
        .steward_status()
        .first()
        .is_some_and(|flags| flags & 1 != 0);
    if pressed(KeyCode::KeyM) {
        layers.map = !layers.map;
    }
    if pressed(KeyCode::KeyC) {
        toggle(&mut layers, Layer::Reach, &session, &mut news);
    }
    if !battle && pressed(KeyCode::KeyV) {
        toggle(&mut layers, Layer::Deposits, &session, &mut news);
    }
}

fn toggle(layers: &mut Layers, layer: Layer, session: &Session, news: &mut News) {
    match layer {
        Layer::Map => layers.map = !layers.map,
        Layer::Reach => {
            layers.reach = !layers.reach;
            if layers.reach {
                let (text, tone) = reach_summary(session);
                news.notice(text, tone);
            }
        }
        Layer::Deposits => layers.deposits = !layers.deposits,
    }
}

fn press(
    buttons: Query<(&Interaction, &Layer), Changed<Interaction>>,
    close: Query<&Interaction, (Changed<Interaction>, With<CloseMap>)>,
    session: Option<NonSend<Session>>,
    mut layers: ResMut<Layers>,
    mut news: ResMut<News>,
) {
    let Some(session) = session else { return };
    for (interaction, layer) in &buttons {
        if *interaction == Interaction::Pressed {
            toggle(&mut layers, *layer, &session, &mut news);
        }
    }
    if close
        .iter()
        .any(|interaction| *interaction == Interaction::Pressed)
    {
        layers.map = false;
    }
}

fn look(
    layers: Res<Layers>,
    mut buttons: Query<(&Layer, &Interaction, &mut BackgroundColor, &mut BorderColor)>,
) {
    for (layer, interaction, mut background, mut border) in &mut buttons {
        let on = match layer {
            Layer::Map => layers.map,
            Layer::Reach => layers.reach,
            Layer::Deposits => layers.deposits,
        };
        let fill = if on {
            Color::srgb_u8(92, 70, 40)
        } else if *interaction != Interaction::None {
            Color::srgb_u8(74, 58, 40)
        } else {
            WOOD_3
        };
        if background.0 != fill {
            background.0 = fill;
        }
        let edge = if on { GOLD } else { EDGE };
        *border = BorderColor::all(edge);
    }
}

fn map_scope(
    mut layers: ResMut<Layers>,
    mut tabs: Query<(&MapScope, &Interaction, &mut BackgroundColor)>,
) {
    if !layers.map {
        return;
    }
    for (scope, interaction, _) in &mut tabs {
        if *interaction == Interaction::Pressed && scope.0 != layers.local_map {
            layers.local_map = scope.0;
        }
    }
    for (scope, _, mut background) in &mut tabs {
        background.set_if_neq(BackgroundColor(if scope.0 == layers.local_map {
            Color::srgb_u8(92, 70, 40)
        } else {
            WOOD_3
        }));
    }
}

fn full_map(
    layers: Res<Layers>,
    pixels: Option<Res<crate::minimap::MapPixels>>,
    mut overlay: Single<&mut Node, (With<FullMap>, Without<FullMapImage>, Without<RegionSurface>)>,
    mut image: Single<(Entity, Option<&ImageNode>, &mut Node), (With<FullMapImage>, Without<RegionSurface>)>,
    mut region: Single<&mut Node, (With<RegionSurface>, Without<FullMapImage>)>,
    mut commands: Commands,
) {
    if !layers.is_changed() && !pixels.as_ref().is_some_and(|pixels| pixels.is_added()) {
        return;
    }
    overlay.display = if layers.map { Display::Flex } else { Display::None };
    image.2.display = if layers.local_map { Display::Flex } else { Display::None };
    region.display = if layers.local_map { Display::None } else { Display::Flex };
    if let Some(pixels) = pixels && image.1.is_none() {
        commands.entity(image.0).insert(ImageNode::new(pixels.image.clone()));
    }
}

fn travel(
    mouse: Res<ButtonInput<MouseButton>>,
    maps: Query<(&RelativeCursorPosition, &Interaction, Has<RegionSurface>), Or<(With<FullMapImage>, With<RegionSurface>)>>,
    pins: Query<(&Destination, &Interaction), Changed<Interaction>>,
    pin_hover: Query<(&Destination, &RelativeCursorPosition)>,
    scene: Res<WorldScene>,
    mut orbit: Single<&mut Orbit>,
    mut layers: ResMut<Layers>,
    mut menu: ResMut<ConstructionMenu>,
    session: Option<NonSendMut<Session>>,
    mut news: ResMut<News>,
) {
    if !layers.map {
        return;
    }
    if !layers.local_map && mouse.just_pressed(MouseButton::Right)
        && let Some(session) = session.as_ref()
        && let Some((&pin, _)) = pin_hover.iter().find(|(_, pointer)| pointer.cursor_over)
    {
        let result = match pin {
            Destination::Home => return,
            Destination::Neighbour(index) => session.inspect_neighbour(index),
            Destination::Crown => session.inspect_royal_city(),
        };
        if let Err(why) = result {
            news.notice(why, Tone::Bad);
        }
        return;
    }
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    if !layers.local_map
        && let Some(mut session) = session
        && let Some((&pin, _)) = pins.iter().find(|(_, interaction)| **interaction == Interaction::Pressed)
    {
        match pin {
            Destination::Home => crate::minimap::travel_to(Vec2::ZERO, &scene, &mut orbit),
            Destination::Neighbour(index) if index < session.rivals().len() => menu.open_neighbour(index, &mut session),
            Destination::Crown if session.royal_city().is_some() => menu.open_siege_chapter(&mut session),
            _ => return,
        }
        layers.map = false;
        return;
    }
    let Some((point, regional)) = maps
        .iter()
        .find(|(pointer, interaction, regional)| *regional != layers.local_map && pointer.cursor_over && **interaction == Interaction::Pressed)
        .and_then(|(pointer, _, regional)| pointer.normalized.map(|point| (point, regional)))
    else {
        return;
    };
    let point = if regional {
        let at = crate::region_map::world_position(point + Vec2::splat(0.5)) - scene.ground().origin();
        if at.abs().max_element() > crate::terrain::RADIUS {
            return;
        }
        at / (2.0 * crate::terrain::RADIUS)
    } else {
        point
    };
    crate::minimap::travel_to(point, &scene, &mut orbit);
    layers.map = false;
}

fn hex(colour: u32, alpha: f32) -> [f32; 4] {
    let channel = |shift: u32| ((colour >> shift) & 0xff) as f32 / 255.0;
    [channel(16), channel(8), channel(0), alpha]
}

/// The rings of every well, staffed builder's yard and manned tower, and an amber ring on each
/// building that burns with no well in reach.
fn reach_rings(session: &Session, origin: Vec2) -> (Vec<Ring>, usize, usize) {
    let world = session.world();
    let flat = world.buildings_flat();
    let garrison = world.garrison_flat();
    let mut rings = Vec::new();
    let mut wells = Vec::new();
    let mut manned = 0;
    for (index, building) in flat.chunks_exact(STRIDE).enumerate() {
        let (kind, tier) = (building[0] as u8, building[1] as u8);
        let at = Vec2::new(building[2], building[3]);
        let shown: &[u8] = match kind {
            WELL => {
                wells.push(at);
                &[FX_FIRE_FULL, FX_FIRE_HALF]
            }
            YARD if building[8] > 0.0 => &[FX_YARD_HELP],
            TOWER | KEEP if garrison.get(index).copied().unwrap_or(0) > 0 => {
                manned += 1;
                &[FX_SHOOT]
            }
            _ => &[],
        };
        for (radius, fx, _) in radii::effect_radii(kind, tier) {
            if !shown.contains(&fx) {
                continue;
            }
            let colour = match fx {
                FX_FIRE_FULL => hex(0x4aa8ff, 0.85),
                FX_FIRE_HALF => hex(0x7cc4ff, 0.7),
                FX_YARD_HELP => hex(0x58d6c0, 0.8),
                _ => hex(0xff6a3a, 0.85),
            };
            rings.push((at - origin, radius, colour));
        }
    }
    let mut open = 0;
    for building in flat.chunks_exact(STRIDE) {
        let (kind, tier) = (building[0] as u8, building[1] as u8);
        if kind == WELL
            || NO_FIRE_CHECK.contains(&kind)
            || game_core::flammability_of(kind, tier) < 0.1
        {
            continue;
        }
        let at = Vec2::new(building[2], building[3]);
        if wells
            .iter()
            .any(|well| well.distance(at) <= radii::WELL_HALF_RANGE)
        {
            continue;
        }
        open += 1;
        rings.push((
            at - origin,
            game_core::footprint(kind, tier) + 1.1,
            hex(0xffb23a, 0.95),
        ));
    }
    (rings, open, manned)
}

fn reach_summary(session: &Session) -> (String, Tone) {
    let (_, open, manned) = reach_rings(session, Vec2::ZERO);
    let wells = if open > 0 {
        format!(
            "{open} building{} no well reaches (amber)",
            if open == 1 { "" } else { "s" }
        )
    } else {
        "every building that can burn has a well within reach".into()
    };
    let towers = if manned > 0 {
        format!(
            " · {manned} manned tower{} shoot{} as far as the orange rings",
            if manned == 1 { "" } else { "s" },
            if manned == 1 { "s" } else { "" }
        )
    } else {
        " · no tower has archers stationed in it".into()
    };
    (
        format!("Coverage: {wells}{towers}."),
        if open > 0 { Tone::Info } else { Tone::Good },
    )
}

fn reach(
    layers: Res<Layers>,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    mut meshes: ResMut<Assets<Mesh>>,
    rings: Single<(&Mesh3d, &mut Visibility), With<ReachRings>>,
    mut drawn: Local<Option<u64>>,
) {
    let (mesh, mut visibility) = rings.into_inner();
    let Some(session) = session.filter(|_| layers.reach) else {
        *visibility = Visibility::Hidden;
        *drawn = None;
        return;
    };
    *visibility = Visibility::Inherited;
    if *drawn == Some(session.revision()) {
        return;
    }
    *drawn = Some(session.revision());
    let ground = scene.ground();
    let (list, _, _) = reach_rings(&session, ground.origin());
    let height = |point: Vec2| ground.height(point);
    if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
        *mesh = if list.is_empty() {
            ring_mesh(&[(Vec2::ZERO, 1.0, [0.0; 4])], &|_| None)
        } else {
            ring_mesh(&list, &height)
        };
    }
}

fn path_lines(positions: Vec<[f32; 3]>, colours: Vec<[f32; 4]>) -> Mesh {
    Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
}

fn walking_paths(
    prefs: Res<crate::settings::Prefs>,
    layers: Res<Layers>,
    photo: Res<crate::photo::Photo>,
    close: Res<crate::close_camera::CloseCamera>,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    mut meshes: ResMut<Assets<Mesh>>,
    lines: Single<(&Mesh3d, &mut Visibility), With<WalkingPaths>>,
    mut drawn: Local<Option<(u32, u32, u32, u64)>>,
) {
    let (mesh, mut visibility) = lines.into_inner();
    let Some(session) = session.filter(|_| prefs.show_paths && !layers.map && !photo.on && !close.active()) else {
        visibility.set_if_neq(Visibility::Hidden);
        *drawn = None;
        return;
    };
    let world = session.world();
    let replay_revision = if session.is_replay() { session.revision() } else { 0 };
    let state = (world.map_version(), world.terrain_version(), world.building_count(), replay_revision);
    if *drawn == Some(state) {
        return;
    }
    let graph = world.net_flat();
    let count = graph.first().copied().unwrap_or_default() as usize;
    let Some((nodes, edges)) = graph.get(2..).and_then(|body| body.split_at_checked(count * 2)) else {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    let mut positions = Vec::new();
    let mut colours = Vec::new();
    let ground = scene.ground();
    for edge in edges.chunks_exact(3) {
        let a = edge[0] as usize * 2;
        let b = edge[1] as usize * 2;
        let (Some(a), Some(b)) = (nodes.get(a..a + 2), nodes.get(b..b + 2)) else {
            continue;
        };
        let colour = if edge[2] > 0.5 { [1.0, 0.07, 0.035, 0.95] } else { [0.48, 0.018, 0.016, 0.85] };
        for node in [a, b] {
            let at = Vec2::new(node[0], node[1]) - ground.origin();
            let y = ground.height(at).unwrap_or_default().max(0.0) + 0.5;
            positions.push([at.x, y, at.y]);
            colours.push(colour);
        }
    }
    if positions.is_empty() {
        visibility.set_if_neq(Visibility::Hidden);
    } else if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
        *mesh = path_lines(positions, colours);
        visibility.set_if_neq(Visibility::Inherited);
    }
    *drawn = Some(state);
}

fn deposit_text(kind: f32, remaining: f32, max: f32, asleep: bool) -> String {
    let name = DEPOSITS.get(kind as usize).copied().unwrap_or("Deposit");
    if asleep {
        let percent = if max > 0.0 {
            (remaining * 100.0 / max).round().clamp(0.0, 100.0)
        } else {
            0.0
        };
        format!("{name} · dormant, recovering {percent}%")
    } else {
        format!("{name} · {} / {}", remaining.round(), max)
    }
}

#[allow(clippy::too_many_arguments)]
fn deposit_labels(
    layers: Res<Layers>,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    ui_scale: Res<UiScale>,
    orbit: Single<&Orbit>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut labels: Query<(&DepositLabel, &mut Text, &mut Node, &mut Visibility)>,
) {
    let Some(session) = session.filter(|_| layers.deposits) else {
        if layers.is_changed() {
            for (_, _, _, mut visibility) in &mut labels {
                *visibility = Visibility::Hidden;
            }
        }
        return;
    };
    let world = session.world();
    let flat = world.deposits_flat();
    let asleep = world.deposits_asleep();
    let ground = scene.ground();
    let (camera, transform) = camera.into_inner();
    let centre = orbit.centre().xz();
    let mut shown: Vec<(Vec2, String)> = Vec::new();
    for (index, deposit) in flat.chunks_exact(5).enumerate() {
        if deposit[4] <= 0.0 {
            continue;
        }
        let local = Vec2::new(deposit[1], deposit[2]) - ground.origin();
        if local.distance(centre) > 210.0 {
            continue;
        }
        let y = ground.height(local).unwrap_or(0.0) + 3.2;
        let Ok(screen) = camera.world_to_viewport(transform, Vec3::new(local.x, y, local.y)) else {
            continue;
        };
        let text = deposit_text(
            deposit[0],
            deposit[3],
            deposit[4],
            asleep.get(index).copied().unwrap_or(0) == 1,
        );
        shown.push((screen / ui_scale.0, text));
        if shown.len() == LABELS {
            break;
        }
    }
    for (label, mut text, mut node, mut visibility) in &mut labels {
        let Some((at, words)) = shown.get(label.0) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        *visibility = Visibility::Inherited;
        if text.0 != *words {
            text.0 = words.clone();
        }
        // Centred over the spot, standing on it (an estimate of the width keeps it steady).
        let left = Val::Px(at.x - words.chars().count() as f32 * 3.1 - 7.0);
        let top = Val::Px(at.y - 22.0);
        if node.left != left {
            node.left = left;
        }
        if node.top != top {
            node.top = top;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::deposit_text;

    #[test]
    fn deposit_labels_read_as_in_the_browser() {
        assert_eq!(
            deposit_text(2.0, 120.4, 400.0, false),
            "Iron vein · 120 / 400"
        );
        assert_eq!(
            deposit_text(0.0, 50.0, 200.0, true),
            "Stone outcrop · dormant, recovering 25%"
        );
    }
}
