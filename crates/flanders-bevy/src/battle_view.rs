#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! What a fight puts on the map beside its soldiers (web/src/render/army.ts, siegeworks.ts and
//! the labels of main.ts): the attackers' ladders, bridges, siege towers and saps, the marks
//! under a boss, health bars, the orders and the objective, and a plate over each of your armies.

use std::{
    collections::{BTreeMap, HashMap},
    f32::consts::{FRAC_PI_2, FRAC_PI_4},
};

use bevy::{light::NotShadowCaster, prelude::*, ui::FocusPolicy};

use crate::camera::OnScreen as _;
use crate::{
    construction::ConstructionMenu,
    figure::Geo,
    help::HelpState,
    scene::WorldScene,
    session::Session,
    simclock::SimClock,
};

const WOOD: u32 = 0x7a5a36;
const DARK_WOOD: u32 = 0x4c3822;
const PLANK: u32 = 0x8a6a42;
const HIDE: u32 = 0x8c7a58;
const IRON: u32 = 0x40444a;
const EARTH: u32 = 0x5a4630;
/// Planks in a crossing thrown over a moat.
const PLANKS: usize = 11;
/// How high over a soldier's feet his health bar stands.
const OVER_HEAD: f32 = 2.1;
const BARS: usize = 60;
const PINS: usize = 12;
const PLATES: usize = 16;
const PLATE_FAR: f32 = 240.0;

const TOWER_DOCKED: u8 = 1;
const TOWER_WRECK: u8 = 3;
const SAP_FALLEN: u8 = 1;
const SAP_FILLED: u8 = 2;

pub(crate) struct BattleViewPlugin;

impl Plugin for BattleViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Marks>()
            .init_resource::<Works>()
            .add_systems(Startup, (prepare, layout))
            .add_systems(
                Update,
                (
                    siege_works,
                    boss_marks.after(crate::figure::FillCrowd),
                    health_bars.after(crate::figure::FillCrowd),
                    pins,
                    army_plates,
                    pick_plate,
                ),
            );
    }
}

/// Who needs a mark over him this frame; filled where the soldiers are drawn (session.rs).
#[derive(Resource, Default)]
pub(crate) struct Marks {
    pub boss: Option<BossMark>,
    /// Where a wounded soldier stands, whether he is an attacker, and his share of health.
    pub wounded: Vec<(Vec3, bool, f32)>,
}

#[derive(Clone, Copy)]
pub(crate) struct BossMark {
    pub at: Vec3,
    pub yaw: f32,
    pub kind: u8,
    pub name: i32,
    pub share: f32,
    pub enraged: bool,
    /// His war horn is sounding.
    pub horn: bool,
}

/// One of the core's bosses (`game_core::bosses`).
#[derive(serde::Deserialize)]
struct BossDef {
    name: String,
    names: Vec<String>,
}

/// "Garrick, the Warlord" (bosses.ts `bossTitle`); `kind` counts from 1.
pub(crate) fn boss_title(kind: u8, name: i32) -> String {
    use std::sync::OnceLock;
    static BOSSES: OnceLock<Vec<BossDef>> = OnceLock::new();
    let bosses =
        BOSSES.get_or_init(|| serde_json::from_str(&game_core::bosses()).unwrap_or_default());
    let boss = usize::from(kind)
        .checked_sub(1)
        .and_then(|index| bosses.get(index))
        .filter(|boss| !boss.names.is_empty());
    boss.map_or_else(
        || "A boss".into(),
        |boss| {
            let own = &boss.names[name.rem_euclid(boss.names.len() as i32) as usize];
            format!("{own}, the {}", boss.name)
        },
    )
}

/// How much taller than a soldier each boss is drawn, and how high his health bar stands.
pub(crate) fn boss_size(kind: u8) -> (f32, f32) {
    match kind {
        1 => (1.5, 3.6),
        3 => (1.15, 2.8),
        4 => (1.7, 4.2),
        _ => (2.4, 5.4),
    }
}

/// A boss's figure (army.ts `drawBoss`), glowing red as his rage beats.
pub(crate) fn boss_look(kind: u8, enraged: bool, t: f32) -> crate::figure::Look {
    use crate::figure::{Look, hat, tool};
    let look = match kind {
        1 => Look {
            body: 0x7a1f1f,
            legs: 0x5a5a62,
            skin: 0xd9a877,
            hat: Some(hat::GREAT),
            tool: tool::SWORD,
            shield: Some((1, 0x7a1f1f)),
            mounted: true,
            armor: true,
            ..default()
        },
        3 => Look {
            body: 0x24242b,
            legs: 0x24242b,
            skin: 0xcfc6b0,
            hat: Some(hat::HOOD),
            tool: tool::STAFF,
            ..default()
        },
        4 => Look {
            body: 0x8c929e,
            legs: 0x8c929e,
            skin: 0xd9a877,
            hat: Some(hat::GREAT),
            tool: tool::SWORD,
            shield: Some((1, 0x2c3a5a)),
            mounted: true,
            armor: true,
            ..default()
        },
        _ => Look {
            body: 0x6f7f4a,
            legs: 0x4a3a2a,
            skin: 0x8a9a62,
            tool: tool::CLUB,
            ..default()
        },
    };
    if !enraged {
        return look;
    }
    let heat = 0.25 + 0.12 * (t * 7.0).sin();
    let channel = |shift: u32| {
        let (from, to) = (
            ((look.body >> shift) & 255) as f32,
            ((0xff5a2a >> shift) & 255) as f32,
        );
        ((from + (to - from) * heat).round() as u32) << shift
    };
    Look {
        body: channel(16) | channel(8) | channel(0),
        ..look
    }
}

/// A part of the attackers' works that is placed as one piece.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Piece {
    Ladder,
    /// A crossing with this many of its planks laid.
    Bridge(u8),
    Tower,
    /// The gangway a siege tower drops onto the wall.
    Gangway,
    Shed,
    Heap,
}

fn ladder() -> Geo {
    let (high, lean) = (3.8_f32, 0.9_f32);
    let rail = |side: f32| {
        Geo::taper(
            Vec3::new(side, 0.0, 0.0),
            Vec3::new(side, high, -lean),
            0.05,
            0.05,
            PLANK,
        )
    };
    (1..9).fold(rail(-0.3).with(rail(0.3)), |ladder, rung| {
        let t = rung as f32 / 9.0;
        ladder.with(Geo::boxed(
            Vec3::new(0.66, 0.06, 0.06),
            PLANK,
            Vec3::new(0.0, high * t, -lean * t),
        ))
    })
}

fn crossing(planks: u8) -> Geo {
    (0..planks).fold(Geo::default(), |bridge, plank| {
        bridge.with(Geo::boxed(
            Vec3::new(2.6, 0.14, 0.42),
            PLANK,
            Vec3::new(0.0, 0.0, -2.5 + f32::from(plank) * 0.5),
        ))
    })
}

/// A four-storey timber frame on wheels under wet hides; it faces +z.
fn siege_tower() -> Geo {
    let block = |x: f32, y: f32, z: f32, hex: u32, at: [f32; 3]| {
        Geo::boxed(Vec3::new(x, y, z), hex, Vec3::from(at))
    };
    let mut tower = Geo::default();
    for x in [-1.0, 1.0] {
        for z in [-1.0, 1.0] {
            tower = tower
                .with(block(0.28, 7.4, 0.28, WOOD, [x * 1.5, 4.1, z * 1.5]))
                .with(
                    Geo::cylinder(0.55, 0.55, 0.3, 12, DARK_WOOD)
                        .turned(Quat::from_rotation_z(FRAC_PI_2))
                        .moved(Vec3::new(x * 1.75, 0.55, z * 1.2)),
                );
        }
    }
    for y in [0.9, 3.0, 5.1, 7.3] {
        tower = tower.with(block(3.4, 0.2, 3.4, DARK_WOOD, [0.0, y, 0.0]));
    }
    for side in [-1.62, 1.62] {
        tower = tower
            .with(block(3.3, 6.2, 0.14, HIDE, [0.0, 4.0, side]))
            .with(block(0.14, 6.2, 3.3, HIDE, [side, 4.0, 0.0]));
    }
    tower = tower.with(block(3.6, 0.5, 3.6, WOOD, [0.0, 7.7, 0.0]));
    for x in [-1.5, -0.5, 0.5, 1.5] {
        tower = tower.with(block(0.3, 0.45, 0.3, WOOD, [x, 8.1, 1.7]));
    }
    tower
        .with(block(0.06, 1.1, 0.9, 0x8a1c1c, [0.0, 9.0, 0.0]))
        .with(block(0.06, 1.8, 0.06, DARK_WOOD, [0.0, 8.6, -0.4]))
}

/// The low roof under hides over a sapper's shaft.
fn sapping_shed() -> Geo {
    let block = |size: [f32; 3], hex: u32, at: [f32; 3]| {
        Geo::boxed(Vec3::from(size), hex, Vec3::from(at))
    };
    let mut shed = Geo::cylinder(0.01, 1.7, 1.2, 4, HIDE)
        .turned(Quat::from_rotation_y(FRAC_PI_4))
        .scaled(Vec3::new(1.5, 1.0, 1.0))
        .moved(Vec3::Y * 1.25);
    for x in [-1.2, 1.2] {
        for z in [-0.8, 0.8] {
            shed = shed.with(block([0.16, 1.2, 0.16], WOOD, [x, 0.6, z]));
        }
    }
    shed.with(block([0.5, 0.4, 0.8], DARK_WOOD, [0.2, 0.2, 1.0]))
        .with(block([0.1, 0.9, 0.1], IRON, [-0.9, 0.5, 1.1]))
}

/// The warlord's standard without its cloth: the pole, its gilt tip and the war horn.
fn standard() -> Geo {
    let gold = 0xd9a93a;
    let mut standard = Geo::cylinder(0.05, 0.06, 4.6, 6, 0x5a3b22)
        .moved(Vec3::Y * 2.3)
        .with(Geo::cone(0.14, 0.4, 6, gold).moved(Vec3::Y * 4.8));
    let bend = |step: f32| {
        let turn = step * std::f32::consts::PI * 0.3 + 0.4;
        Vec3::new(0.15 + 0.2 * turn.cos(), 1.7 + 0.2 * turn.sin(), 0.1)
    };
    for step in 0..4 {
        let (from, to) = (bend(step as f32), bend(step as f32 + 1.0));
        standard = standard.with(Geo::taper(from, to, 0.05, 0.05, gold));
    }
    standard
}

/// Its red banner with the dark disc that is the warlord's mark, hung at the pole.
fn banner() -> Geo {
    let at = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
    let (a, b) = (at(0.03, -1.0, 0.0), at(1.53, -1.0, 0.0));
    let (c, d) = (at(1.53, 0.0, 0.0), at(0.03, 0.0, 0.0));
    let mark = Geo::cylinder(0.2, 0.2, 0.03, 10, 0x2a1a14)
        .turned(Quat::from_rotation_x(FRAC_PI_2))
        .moved(Vec3::new(0.78, -0.45, 0.0));
    Geo::triangles(&[[a, b, c], [a, c, d]], 0x9b2c22).with(mark)
}

#[derive(Resource)]
struct BattleArt {
    wood: Handle<StandardMaterial>,
    meshes: HashMap<Piece, Handle<Mesh>>,
    horn: Handle<StandardMaterial>,
    rage: Handle<StandardMaterial>,
}

/// The works on the field: the entities of each piece, used again from fight to fight.
#[derive(Resource, Default)]
struct Works {
    pool: HashMap<Piece, Vec<Entity>>,
    drawn: Option<(u64, Vec<u64>)>,
}

#[derive(Component)]
struct WorkPiece;

#[derive(Component, Clone, Copy, PartialEq)]
enum BossPart {
    Horn,
    Rage,
    Standard,
    Cloth,
}

fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let wood = materials.add(StandardMaterial {
        perceptual_roughness: 0.92,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let mut pieces = HashMap::from([
        (Piece::Ladder, meshes.add(ladder().mesh())),
        (Piece::Tower, meshes.add(siege_tower().mesh())),
        (
            Piece::Gangway,
            meshes.add(Geo::boxed(Vec3::new(1.8, 0.16, 2.6), WOOD, Vec3::ZERO).mesh()),
        ),
        (Piece::Shed, meshes.add(sapping_shed().mesh())),
        (Piece::Heap, meshes.add(Geo::cone(1.0, 1.0, 10, EARTH).mesh())),
    ]);
    for planks in 1..=PLANKS as u8 {
        pieces.insert(Piece::Bridge(planks), meshes.add(crossing(planks).mesh()));
    }
    let mut mark = |hex: u32| {
        materials.add(StandardMaterial {
            base_color: crate::field_art::colour(hex).with_alpha(0.0),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            double_sided: true,
            cull_mode: None,
            depth_bias: 40.0,
            ..default()
        })
    };
    let (horn, rage) = (mark(0xf2c94c), mark(0xc0301e));
    let flat = Quat::from_rotation_x(-FRAC_PI_2);
    let ring = Annulus::new(0.93, 1.0).mesh().resolution(48).build();
    for (part, mesh, material) in [
        (BossPart::Horn, ring.rotated_by(flat), &horn),
        (
            BossPart::Rage,
            Mesh::from(Circle::new(1.0)).rotated_by(flat),
            &rage,
        ),
        (BossPart::Standard, standard().mesh(), &wood),
        (BossPart::Cloth, banner().mesh(), &wood),
    ] {
        commands.spawn((
            part,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material.clone()),
            NotShadowCaster,
            Transform::default(),
            Visibility::Hidden,
        ));
    }
    commands.insert_resource(BattleArt {
        wood,
        meshes: pieces,
        horn,
        rage,
    });
}

/// Where each piece of the works stands, from the core's lists. `height` is the ground's, in the
/// map's coordinates; `origin` turns those into the scene's.
fn placed(
    ladders: &[f32],
    bridges: &[f32],
    siege: &[f32],
    origin: Vec2,
    height: impl Fn(Vec2) -> f32,
) -> Vec<(Piece, Transform)> {
    let on_ground = |x: f32, z: f32, y: f32, facing: f32| {
        Transform::from_xyz(x - origin.x, y, z - origin.y)
            .with_rotation(Quat::from_rotation_y(FRAC_PI_2 - facing))
    };
    let mut all = Vec::new();
    for ladder in ladders.chunks_exact(4) {
        let (x, z) = (ladder[0], ladder[1]);
        let y = height(Vec2::new(x, z));
        all.push((Piece::Ladder, on_ground(x, z, y, ladder[2])));
    }
    for bridge in bridges.chunks_exact(4) {
        let laid = if bridge[3] >= 1.0 {
            PLANKS
        } else {
            (0..PLANKS)
                .filter(|plank| *plank as f32 / PLANKS as f32 <= bridge[3])
                .count()
        };
        if laid > 0 {
            let place = on_ground(bridge[0], bridge[1], 0.2, bridge[2]);
            all.push((Piece::Bridge(laid as u8), place));
        }
    }
    for work in siege.chunks_exact(7) {
        let (x, z, share, state) = (work[1], work[2], work[4], work[5] as u8);
        let base = on_ground(x, z, height(Vec2::new(x, z)), work[3]);
        if work[0] == 0.0 {
            // A battered tower sags; a wreck leans.
            let hull = if state == TOWER_WRECK {
                Transform::from_xyz(0.0, -0.8, 0.0)
                    .with_rotation(Quat::from_rotation_z(0.35))
                    .with_scale(Vec3::new(1.0, 0.55, 1.0))
            } else {
                Transform::from_scale(Vec3::new(1.0, 0.6 + 0.4 * share.max(0.35), 1.0))
            };
            let gangway = if state == TOWER_DOCKED {
                Transform::from_xyz(0.0, 7.0, 3.0)
            } else {
                Transform::from_xyz(0.0, 7.0, 1.9).with_rotation(Quat::from_rotation_x(-1.25))
            };
            all.push((Piece::Tower, base * hull));
            all.push((Piece::Gangway, base * hull * gangway));
        } else if state != SAP_FALLEN {
            let dug = if state == SAP_FILLED { 0.0 } else { share };
            let wide = 0.4 + 1.6 * dug;
            let heap = Transform::from_xyz(2.0, 0.4, 0.0).with_scale(Vec3::new(
                wide,
                0.3 + 1.2 * dug,
                wide,
            ));
            all.push((Piece::Heap, base * heap));
            if state != SAP_FILLED {
                all.push((Piece::Shed, base));
            }
        }
    }
    all
}

fn siege_works(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    art: Res<BattleArt>,
    mut works: ResMut<Works>,
    mut shown: Query<(&mut Transform, &mut Visibility), With<WorkPiece>>,
) {
    // the player's village and every other place where there is fighting
    let mut fields: Vec<&game_core::World> = Vec::new();
    if let Some(session) = &session {
        fields.push(session.world());
        fields.extend(session.other_places().into_iter().map(|(_, world)| world));
        fields.retain(|world| world.battle_active());
    }
    let now = session.as_ref().filter(|_| !fields.is_empty()).map(|session| {
        (session.revision(), fields.iter().map(|world| world.tick()).collect())
    });
    if works.drawn == now {
        return;
    }
    works.drawn = now;
    let ground = scene.ground();
    let origin = ground.origin();
    let wanted = fields.into_iter().flat_map(|world| {
        placed(
            &world.battle_ladders_flat(),
            &world.battle_bridges_flat(),
            &world.battle_siege_flat(),
            origin,
            |at| ground.height_afar(at - origin).unwrap_or(0.0),
        )
    });
    let mut used = HashMap::<Piece, usize>::new();
    for (piece, place) in wanted {
        let next = used.entry(piece).or_default();
        let entities = works.pool.entry(piece).or_default();
        if let Some((mut transform, mut visibility)) = entities
            .get(*next)
            .and_then(|entity| shown.get_mut(*entity).ok())
        {
            *transform = place;
            visibility.set_if_neq(Visibility::Inherited);
        } else {
            let entity = commands.spawn((
                WorkPiece,
                Mesh3d(art.meshes[&piece].clone()),
                MeshMaterial3d(art.wood.clone()),
                place,
                Visibility::Inherited,
            ));
            entities.insert(*next, entity.id());
        }
        *next += 1;
    }
    for (piece, entities) in &works.pool {
        let used = used.get(piece).copied().unwrap_or(0);
        for entity in entities.iter().skip(used) {
            if let Ok((_, mut visibility)) = shown.get_mut(*entity) {
                visibility.set_if_neq(Visibility::Hidden);
            }
        }
    }
}

/// The gold ring of the war horn spreading over the field, the red glow of rage, and the
/// standard that rides behind the warlord.
fn boss_marks(
    clock: Res<SimClock>,
    marks: Res<Marks>,
    art: Res<BattleArt>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut parts: Query<(&BossPart, &mut Transform, &mut Visibility)>,
) {
    let t = clock.elapsed_secs();
    let boss = marks.boss;
    let spread = (t * 0.9).fract();
    for (part, mut transform, mut visibility) in &mut parts {
        let on = boss.filter(|boss| match part {
            BossPart::Horn => boss.horn,
            BossPart::Rage => boss.enraged,
            BossPart::Standard | BossPart::Cloth => boss.kind == 1,
        });
        let Some(boss) = on else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        let behind = boss.at - Vec3::new(boss.yaw.sin(), 0.0, boss.yaw.cos()) * 0.9 + Vec3::Y;
        let turn = Quat::from_rotation_y(boss.yaw + (t * 2.2).sin() * 0.12);
        *transform = match part {
            BossPart::Horn => Transform::from_translation(boss.at + Vec3::Y * 0.25)
                .with_scale(Vec3::splat(3.0 + spread * 29.0)),
            BossPart::Rage => {
                let wide = boss_size(boss.kind).0 * 1.7 + (t * 6.0).sin() * 0.3;
                Transform::from_translation(boss.at + Vec3::Y * 0.2).with_scale(Vec3::splat(wide))
            }
            BossPart::Standard => Transform::from_translation(behind).with_rotation(turn),
            BossPart::Cloth => Transform::from_translation(behind + Vec3::Y * 4.35)
                .with_rotation(turn * Quat::from_rotation_y((t * 3.1).sin() * 0.35)),
        };
    }
    let mut fade = |material: &Handle<StandardMaterial>, alpha: f32| {
        if let Some(mut material) = materials.get_mut(material) {
            material.base_color.set_alpha(alpha);
        }
    };
    if boss.is_some_and(|boss| boss.horn) {
        fade(&art.horn, 0.6 * (1.0 - spread));
    }
    if boss.is_some_and(|boss| boss.enraged) {
        fade(&art.rage, 0.28 + 0.1 * (t * 7.0).sin());
    }
}

#[derive(Component)]
struct UnitBar(usize);
#[derive(Component)]
struct BossBar;
#[derive(Component)]
struct BossName;
#[derive(Component)]
struct Fill;
#[derive(Component)]
struct Pin(usize);
#[derive(Component)]
pub(crate) struct ArmyPlate(usize, Option<u32>);

const PAPER: Color = Color::srgb_u8(236, 222, 190);
const INK: Color = Color::srgb_u8(56, 40, 26);
const CREAM: Color = Color::srgb_u8(253, 231, 183);
const DARK: Color = Color::srgba_u8(36, 28, 20, 225);
const EDGE: Color = Color::srgb_u8(110, 85, 50);
const GOLD: Color = Color::srgb_u8(217, 181, 106);
const FRIEND: Color = Color::srgb_u8(110, 160, 80);
const FOE: Color = Color::srgb_u8(200, 66, 48);

fn floating(width: Val, height: Val) -> Node {
    Node {
        position_type: PositionType::Absolute,
        width,
        height,
        display: Display::None,
        ..default()
    }
}

fn filling() -> impl Bundle {
    (
        Fill,
        Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        BackgroundColor(FRIEND),
    )
}

fn layout(mut commands: Commands) {
    for index in 0..BARS {
        commands.spawn((
            UnitBar(index),
            floating(Val::Px(24.0), Val::Px(4.0)),
            BackgroundColor(Color::srgba_u8(0, 0, 0, 150)),
            GlobalZIndex(-2),
            children![filling()],
        ));
    }
    commands.spawn((
        BossBar,
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(2.0),
            ..floating(Val::Px(180.0), Val::Auto)
        },
        GlobalZIndex(-1),
        children![
            (
                BossName,
                Text::new(""),
                TextFont::from_font_size(14.0),
                TextColor(CREAM),
                TextShadow::default(),
            ),
            (
                Node {
                    width: Val::Px(120.0),
                    height: Val::Px(7.0),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba_u8(0, 0, 0, 170)),
                BorderColor::all(EDGE),
                children![filling()],
            ),
        ],
    ));
    for index in 0..PINS {
        commands.spawn((
            Pin(index),
            Text::new(""),
            TextFont::from_font_size(13.0),
            TextColor(CREAM),
            TextLayout::justify(Justify::Center),
            BackgroundColor(DARK),
            BorderColor::all(EDGE),
            Node {
                padding: UiRect::axes(Val::Px(7.0), Val::Px(2.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..floating(Val::Auto, Val::Auto)
            },
            GlobalZIndex(-1),
        ));
    }
    for index in 0..PLATES {
        commands.spawn((
            ArmyPlate(index, None),
            Interaction::None,
            FocusPolicy::Block,
            crate::audio::ClickSound,
            Text::new(""),
            TextFont::from_font_size(13.0),
            TextColor(INK),
            BackgroundColor(PAPER),
            BorderColor::all(EDGE),
            Node {
                padding: UiRect::axes(Val::Px(7.0), Val::Px(2.0)),
                border: UiRect::new(Val::Px(4.0), Val::Px(1.0), Val::Px(1.0), Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..floating(Val::Auto, Val::Auto)
            },
            GlobalZIndex(-1),
        ));
    }
}

pub(crate) fn hide(node: &mut Mut<Node>) {
    if node.display != Display::None {
        node.display = Display::None;
    }
}

/// Shows a label with the middle of its foot at `at`.
fn stand(node: &mut Mut<Node>, size: Vec2, at: Vec2) {
    let wanted = Vec2::new(at.x - size.x * 0.5, at.y - size.y);
    put(node, wanted);
}

/// Shows an element with its corner at `at`. It stays put for less than a pixel: its size comes in whole pixels, so one
/// that is centred on something would else hop to and fro, with the whole interface laid out again for every hop.
pub(crate) fn put(node: &mut Mut<Node>, at: Vec2) {
    let near = |old: Val, new: f32| matches!(old, Val::Px(old) if (old - new).abs() < 0.75);
    if !near(node.left, at.x) || !near(node.top, at.y) {
        node.left = Val::Px(at.x);
        node.top = Val::Px(at.y);
    }
    if node.display != Display::Flex {
        node.display = Display::Flex;
    }
}

type Eye<'w, 's> = Single<'w, 's, (&'static Camera, &'static GlobalTransform), With<Camera3d>>;

#[allow(clippy::type_complexity)]
fn health_bars(
    marks: Res<Marks>,
    photo: Res<crate::photo::Photo>,
    ui_scale: Res<UiScale>,
    eye: Eye,
    mut bars: Query<(&UnitBar, &mut Node, &Children), (Without<Fill>, Without<BossBar>)>,
    boss_bar: Single<(&mut Node, &ComputedNode), (With<BossBar>, Without<Fill>)>,
    mut name: Single<&mut Text, With<BossName>>,
    mut fills: Query<(&mut Node, &mut BackgroundColor, &ChildOf), With<Fill>>,
    boxes: Query<&ChildOf, (Without<Fill>, Without<UnitBar>)>,
    bar_entity: Single<Entity, With<BossBar>>,
) {
    let (camera, view) = *eye;
    let on_screen = |at: Vec3| Some(camera.on_screen(view, at)? / ui_scale.0);
    let mut near: Vec<_> = marks
        .wounded
        .iter()
        .filter(|_| !photo.on)
        .map(|(at, foe, share)| (*at + Vec3::Y * OVER_HEAD, *foe, *share))
        .collect();
    near.sort_by(|a, b| {
        let away = |at: Vec3| at.distance_squared(view.translation());
        away(a.0).total_cmp(&away(b.0))
    });
    let shown: Vec<_> = near
        .into_iter()
        .filter_map(|(at, foe, share)| Some((on_screen(at)?, foe, share)))
        .take(BARS)
        .collect();
    let fill_to = |node: &mut Mut<Node>, share: f32| {
        let width = Val::Percent((share.clamp(0.0, 1.0) * 100.0).round());
        if node.width != width {
            node.width = width;
        }
    };
    for (bar, mut node, children) in &mut bars {
        let Some((at, foe, share)) = shown.get(bar.0) else {
            hide(&mut node);
            continue;
        };
        stand(&mut node, Vec2::new(24.0, 4.0), *at);
        for child in children {
            if let Ok((mut fill, mut colour, _)) = fills.get_mut(*child) {
                fill_to(&mut fill, *share);
                colour.set_if_neq(BackgroundColor(if *foe { FOE } else { FRIEND }));
            }
        }
    }
    let (mut node, _) = boss_bar.into_inner();
    let boss = marks.boss.filter(|_| !photo.on).and_then(|boss| {
        let over = Vec3::Y * boss_size(boss.kind).1;
        Some((on_screen(boss.at + over)?, boss))
    });
    let Some((at, boss)) = boss else {
        hide(&mut node);
        return;
    };
    stand(&mut node, Vec2::new(180.0, 28.0), at);
    let title = boss_title(boss.kind, boss.name);
    if name.0 != title {
        name.0 = title;
    }
    for (mut fill, mut colour, parent) in &mut fills {
        if boxes.get(parent.parent()).is_ok_and(|up| up.parent() == *bar_entity) {
            fill_to(&mut fill, boss.share);
            let hue = if boss.enraged { FOE } else { GOLD };
            colour.set_if_neq(BackgroundColor(hue));
        }
    }
}

const ORDERS: [&str; 7] = [
    "Automatic",
    "Hold line",
    "Attack here",
    "Fall back",
    "Flank",
    "Aggressive",
    "Defensive",
];
const TROOPS: [&str; 4] = ["Infantry", "Archers", "Knights", "Siege"];

/// The orders given in a fight, gathered by the point they are for (battlefield.ts `orderPins`).
fn order_pins(points: &[f32]) -> Vec<(Vec2, String)> {
    let mut places = Vec::<(Vec2, BTreeMap<usize, Vec<&str>>)>::new();
    for point in points.chunks_exact(4) {
        let (Some(troops), mode) = (TROOPS.get(point[0] as usize), point[1] as usize) else {
            continue;
        };
        if mode < 1 || mode >= ORDERS.len() {
            continue;
        }
        let at = Vec2::new(point[2], point[3]);
        let index = places
            .iter()
            .position(|(place, _)| *place == at)
            .unwrap_or_else(|| {
                places.push((at, BTreeMap::new()));
                places.len() - 1
            });
        places[index].1.entry(mode).or_default().push(troops);
    }
    places
        .into_iter()
        .map(|(at, modes)| {
            let lines: Vec<String> = modes
                .into_iter()
                .map(|(mode, troops)| {
                    let who = if troops.len() == TROOPS.len() {
                        "All troops".into()
                    } else {
                        troops.join(", ")
                    };
                    format!("{} · {who}", ORDERS[mode])
                })
                .collect();
            (at, lines.join("\n"))
        })
        .collect()
}

pub(crate) fn objective_name(kind: f32) -> &'static str {
    if kind == 1.0 {
        "Hold the gate"
    } else {
        "Protect the caravan"
    }
}

fn pins(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    photo: Res<crate::photo::Photo>,
    help: Res<HelpState>,
    ui_scale: Res<UiScale>,
    eye: Eye,
    mut labels: Query<(&Pin, &mut Text, &mut Node, &ComputedNode)>,
) {
    let mut wanted = Vec::new();
    if let Some(session) = session.filter(|_| !photo.on && !help.is_open()) {
        let world = session.world();
        if world.battle_active() || (world.raid_warning_ticks() > 0 && world.raid_spotted()) {
            wanted = order_pins(&world.battle_order_points(0))
                .into_iter()
                .map(|(at, text)| (at, 0.85, text))
                .collect();
            if let [kind, x, z, _, _, lost, ..] = world.raid_objective()[..]
                && lost <= 0.0
            {
                wanted.push((Vec2::new(x, z), 5.8, objective_name(kind).into()));
            }
        }
    }
    let ground = scene.ground();
    let (camera, view) = *eye;
    let shown: Vec<_> = wanted
        .into_iter()
        .filter_map(|(at, up, text)| {
            let local = at - ground.origin();
            let y = ground.height_afar(local).unwrap_or(0.0).max(0.0) + up;
            let screen = camera
                .on_screen(view, Vec3::new(local.x, y, local.y))?;
            Some((screen / ui_scale.0, text))
        })
        .collect();
    for (pin, mut text, mut node, size) in &mut labels {
        let Some((at, words)) = shown.get(pin.0) else {
            hide(&mut node);
            continue;
        };
        if text.0 != *words {
            text.0.clone_from(words);
        }
        stand(&mut node, size.size() * size.inverse_scale_factor(), *at);
    }
}

/// Finds a free height for a plate at `at`: where another already stands it goes above or below.
fn stacked(at: Vec2, taken: &[Vec2], high: f32) -> Option<Vec2> {
    [0.0, -high, high, -2.0 * high, 2.0 * high]
        .map(|shift| at + Vec2::Y * shift)
        .into_iter()
        .find(|spot| {
            !taken
                .iter()
                .any(|other| (other.x - spot.x).abs() < 80.0 && (other.y - spot.y).abs() < high)
        })
}

#[allow(clippy::type_complexity)]
fn army_plates(
    session: Option<NonSend<Session>>,
    menu: Res<ConstructionMenu>,
    scene: Res<WorldScene>,
    photo: Res<crate::photo::Photo>,
    help: Res<HelpState>,
    ui_scale: Res<UiScale>,
    eye: Eye,
    mut plates: Query<(
        &mut ArmyPlate,
        &mut Text,
        &mut Node,
        &mut BorderColor,
        &mut BackgroundColor,
        &ComputedNode,
    )>,
) {
    /// The state of an army that is not in the field.
    const AWAY: f32 = 8.0;
    let (camera, view) = *eye;
    let ground = scene.ground();
    let mut shown = Vec::new();
    let mut hue = EDGE;
    if let Some(session) =
        session.filter(|session| session.is_village() && !photo.on && !help.is_open())
    {
        let world = session.world();
        hue = crate::field_art::colour(crate::session::friend_colour(world));
        let chosen: Vec<u32> = menu.army_selection().collect();
        let mut armies = Vec::new();
        for row in world.det_flat().chunks_exact(17) {
            let id = row[0] as u32;
            if row[8] == AWAY {
                continue;
            }
            let local = Vec2::new(row[1], row[2]) - ground.origin();
            let y = ground.height_afar(local).unwrap_or(0.0).max(0.0) + 4.4;
            let at = Vec3::new(local.x, y, local.y);
            let far = at.distance(view.translation());
            if far > PLATE_FAR {
                continue;
            }
            let men = row[3..8].iter().sum::<f32>() + row[16];
            armies.push((!chosen.contains(&id), far, id, men as u32, at));
        }
        armies.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut taken = Vec::new();
        for (unchosen, _, id, men, at) in armies {
            let Some(screen) = camera.on_screen(view, at) else {
                continue;
            };
            let Some(spot) = stacked(screen / ui_scale.0, &taken, 26.0) else {
                continue;
            };
            taken.push(spot);
            shown.push((spot, id, format!("Army {id}   {men}"), !unchosen));
        }
    }
    for (mut plate, mut text, mut node, mut border, mut paper, size) in &mut plates {
        let Some((at, id, words, chosen)) = shown.get(plate.0) else {
            hide(&mut node);
            continue;
        };
        if plate.1 != Some(*id) {
            plate.1 = Some(*id);
        }
        if text.0 != *words {
            text.0.clone_from(words);
        }
        let around = if *chosen { GOLD } else { EDGE };
        let edges = BorderColor {
            left: hue,
            ..BorderColor::all(around)
        };
        border.set_if_neq(edges);
        let sheet = if *chosen {
            Color::srgb_u8(252, 240, 208)
        } else {
            PAPER
        };
        paper.set_if_neq(BackgroundColor(sheet));
        stand(&mut node, size.size() * size.inverse_scale_factor(), *at);
    }
}

fn pick_plate(
    session: Option<NonSendMut<Session>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut menu: ResMut<ConstructionMenu>,
    plates: Query<(&ArmyPlate, &Interaction), Changed<Interaction>>,
) {
    let Some(mut session) = session else { return };
    for (plate, interaction) in &plates {
        if let (Interaction::Pressed, Some(id)) = (interaction, plate.1) {
            let add = keys.any_pressed([
                KeyCode::ShiftLeft,
                KeyCode::ShiftRight,
                KeyCode::ControlLeft,
                KeyCode::ControlRight,
            ]);
            menu.select_armies(&mut session, &[id], add, add);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bosses_have_their_own_names() {
        assert_eq!(boss_title(1, 0), "Garrick, the Warlord");
        assert_eq!(boss_title(2, 5), "Thokk, the Ogre of the Marches");
        assert_eq!(boss_title(0, 0), "A boss");
        assert_eq!(boss_title(99, 0), "A boss");
    }

    #[test]
    fn orders_for_one_point_share_a_pin() {
        let pins = order_pins(&[
            0.0, 1.0, 5.0, 6.0, // the infantry hold here
            1.0, 1.0, 5.0, 6.0, // and the archers
            2.0, 4.0, 9.0, 9.0, // the knights flank there
            3.0, 0.0, 1.0, 1.0, // no order
        ]);
        assert_eq!(pins.len(), 2);
        assert_eq!(pins[0].1, "Hold line · Infantry, Archers");
        assert_eq!(pins[1].1, "Flank · Knights");
        let all: Vec<f32> = (0..4).flat_map(|group| [group as f32, 2.0, 1.0, 1.0]).collect();
        assert_eq!(order_pins(&all)[0].1, "Attack here · All troops");
    }

    #[test]
    fn works_stand_where_the_attackers_built_them() {
        let siege = [
            0.0, 10.0, 20.0, 0.0, 1.0, 1.0, 5.0, // a tower at the wall
            1.0, 30.0, 20.0, 0.0, 0.5, 0.0, 0.0, // a sap being dug
            1.0, 40.0, 20.0, 0.0, 1.0, 1.0, 0.0, // one that has fallen in
        ];
        let half_built = [5.0, 5.0, 0.0, 0.5];
        let all = placed(
            &[1.0, 2.0, 0.0, 0.0],
            &half_built,
            &siege,
            Vec2::new(1.0, 2.0),
            |_| 3.0,
        );
        let pieces: Vec<Piece> = all.iter().map(|(piece, _)| *piece).collect();
        assert_eq!(
            pieces,
            [
                Piece::Ladder,
                Piece::Bridge(6),
                Piece::Tower,
                Piece::Gangway,
                Piece::Heap,
                Piece::Shed,
            ]
        );
        assert_eq!(all[0].1.translation, Vec3::new(0.0, 3.0, 0.0));
        // The gangway of a docked tower reaches out ahead of it, toward the wall.
        let ahead = all[3].1.translation - all[2].1.translation;
        assert!(ahead.x > 2.9 && ahead.y > 6.0, "{ahead}");
    }

    #[test]
    fn plates_of_armies_side_by_side_are_stacked() {
        let at = Vec2::new(100.0, 100.0);
        assert_eq!(stacked(at, &[], 26.0), Some(at));
        let up = stacked(at, &[at], 26.0).unwrap();
        assert_eq!(up, Vec2::new(100.0, 74.0));
        assert!(stacked(at, &[at, up], 26.0).unwrap().y > 100.0);
    }
}
