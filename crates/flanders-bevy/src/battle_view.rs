#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! What a fight puts on the map beside its soldiers (tools/assets/src/render/army.ts, siegeworks.ts and
//! the labels of main.ts): the attackers' ladders, bridges, siege towers and saps, the marks
//! under a boss, health bars, the orders and the objective, and a plate over each of your armies.

use std::{
    collections::{BTreeMap, HashMap},
    f32::consts::{FRAC_PI_2, PI},
};

use bevy::{light::NotShadowCaster, prelude::*, ui::FocusPolicy};

use crate::afloat::Afloat;
use crate::camera::OnScreen as _;
use crate::{
    construction::ConstructionMenu,
    figure::Geo,
    joinery::{FRAME, Joinery, SAWN},
    help::HelpState,
    scene::{ScenePalette, WorldScene},
    session::Session,
    simclock::SimClock,
};

/// Raw hides: the hair side, and the darker stains.
const HIDE: u32 = 0x84654a;
const HIDE_DARK: u32 = 0x4b3526;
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
    use crate::{
        figure::{Look, hat, tool},
        wardrobe::Wear,
    };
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
            cap: 0x1d1c22,
            tool: tool::STAFF,
            wear: Wear::Habit,
            who: 9,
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
            wear: Wear::Jerkin,
            over: 0x4a3a28,
            who: 6,
            ..default()
        },
    };
    if !enraged {
        return look;
    }
    // (in a few steps: each colour needs a picture of its arms)
    let heat = 0.25 + 0.04 * ((t * 7.0).sin() * 3.0).round();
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

fn at(x: f32, y: f32, z: f32) -> Transform {
    Transform::from_xyz(x, y, z)
}

fn ladder() -> Joinery {
    let (high, lean) = (3.8_f32, 0.9_f32);
    let mut ladder = Joinery::default();
    for side in [-0.3, 0.3] {
        ladder.beam(Vec3::new(side, 0.0, 0.0), Vec3::new(side, high, -lean), 0.09, SAWN);
    }
    for rung in 1..9 {
        let t = rung as f32 / 9.0;
        ladder.board(at(0.0, high * t, -lean * t), Vec3::new(0.68, 0.06, 0.06), SAWN);
    }
    ladder
}

fn crossing(planks: u8) -> Joinery {
    let mut crossing = Joinery::default();
    let length = f32::from(planks) * 0.5;
    for side in [-0.9, 0.9] {
        let place = at(side, -0.15, -2.75 + length * 0.5);
        crossing.board(place, Vec3::new(0.2, 0.18, length), FRAME);
    }
    for plank in 0..planks {
        let askew = Quat::from_rotation_y((f32::from(plank) * 2.4).sin() * 0.03);
        let place = at(0.0, 0.0, -2.5 + f32::from(plank) * 0.5).with_rotation(askew);
        crossing.board(place, Vec3::new(2.6, 0.12, 0.46), SAWN);
    }
    crossing
}

fn gangway() -> Joinery {
    let mut gangway = Joinery::default();
    for plank in 0..5 {
        let place = at(plank as f32 * 0.37 - 0.74, 0.0, 0.0);
        gangway.board(place, Vec3::new(0.35, 0.1, 2.6), SAWN);
    }
    for batten in [-1.0, 0.0, 1.0] {
        gangway.board(at(0.0, 0.08, batten), Vec3::new(1.84, 0.07, 0.12), FRAME);
    }
    gangway
}

/// Boards from `low` to `high` side by side over the face of the tower at 1.66 from its middle
/// that is turned by `turn`, but for those that `open` leaves out.
fn clad(tower: &mut Joinery, turn: f32, low: f32, high: f32, open: impl Fn(f32) -> bool) {
    let turn = Quat::from_rotation_y(turn);
    for board in 0..11 {
        let across = board as f32 * 0.305 - 1.525;
        if open(across) {
            continue;
        }
        let ragged = (board as f32 * 5.3 + low).sin() * 0.07;
        let middle = Vec3::new(across, (low + ragged + high) * 0.5, 1.66);
        let place = Transform::from_translation(turn * middle).with_rotation(turn);
        tower.board(place, Vec3::new(0.285, high - low - ragged, 0.07), SAWN);
    }
}

/// A four-storey timber frame on wheels, boarded up; it faces +z, where the men come out on top.
fn siege_tower() -> Joinery {
    let mut tower = Joinery::default();
    let wheel = Geo::cylinder(0.6, 0.6, 0.2, 14, 0xffffff);
    let hub = Geo::cylinder(0.16, 0.16, 0.34, 8, 0xffffff);
    let on_axle = Quat::from_rotation_z(FRAC_PI_2);
    for z in [-1.15, 1.15] {
        tower.board(at(0.0, 0.6, z), Vec3::new(3.9, 0.2, 0.2), FRAME);
        for x in [-1.95, 1.95] {
            tower.round(&wheel, at(x, 0.6, z).with_rotation(on_axle), [0.7, 0.55, 0.4]);
            tower.round(&hub, at(x, 0.6, z).with_rotation(on_axle), [0.4, 0.31, 0.24]);
        }
    }
    for x in [-1.5, 1.5] {
        for z in [-1.5, 1.5] {
            tower.beam(Vec3::new(x, 0.75, z), Vec3::new(x, 8.6, z), 0.27, FRAME);
        }
    }
    // the floors, and the beams round them that show between the boards
    for (floor, y) in [0.95, 3.0, 5.0, 7.0].into_iter().enumerate() {
        tower.board(at(0.0, y, 0.0), Vec3::new(3.1, 0.12, 3.1), SAWN);
        for side in [-1.72, 1.72] {
            tower.board(at(side, y, 0.0), Vec3::new(0.14, 0.24, 3.72), FRAME);
            tower.board(at(0.0, y, side), Vec3::new(3.72, 0.24, 0.14), FRAME);
        }
        if floor < 3 {
            let (low, high) = (y + 0.15, y + 1.9);
            for x in [-1.75, 1.75] {
                let way = if floor % 2 == 0 { 1.0 } else { -1.0 };
                tower.beam(Vec3::new(x, low, -1.45 * way), Vec3::new(x, high, 1.45 * way), 0.13, FRAME);
            }
        }
    }
    for turn in [0.0, FRAC_PI_2, -FRAC_PI_2] {
        clad(&mut tower, turn, 1.0, 7.0, |_| false);
    }
    // behind, the way up stays open
    clad(&mut tower, PI, 1.0, 7.0, |across| across.abs() < 0.5);
    for side in [-0.42, 0.42] {
        tower.beam(Vec3::new(side, 0.3, -1.95), Vec3::new(side, 7.6, -1.72), 0.09, SAWN);
    }
    for rung in 0..18 {
        let y = 0.6 + rung as f32 * 0.39;
        tower.board(at(0.0, y, -1.95 + y * 0.031), Vec3::new(0.84, 0.06, 0.07), SAWN);
    }
    // breast-high boards round the top, open where the gangway falls
    for turn in [FRAC_PI_2, PI, -FRAC_PI_2] {
        clad(&mut tower, turn, 7.1, 8.1, |_| false);
        clad(&mut tower, turn, 8.1, 8.6, |across| (across * 3.28).round().rem_euclid(3.0) == 0.0);
    }
    clad(&mut tower, 0.0, 7.1, 8.6, |across| across.abs() < 1.0);
    tower.beam(Vec3::new(-1.3, 7.0, -1.3), Vec3::new(-1.3, 11.0, -1.3), 0.09, FRAME);
    tower
}

/// A raw hide as wide and high as this, hung with its middle at `place` and looking along +z.
fn raw_hide(size: Vec2, place: Transform, seed: f32) -> Geo {
    const N: usize = 6;
    let point = |i: usize, j: usize| {
        let (x, y) = (i as f32 / N as f32 - 0.5, j as f32 / N as f32 - 0.5);
        // drawn in at the middle, with ragged legs at its corners
        let waist = 0.72 + 1.1 * y * y + 0.06 * (y * 9.0 + seed).sin();
        let hem = 0.86 + 0.5 * x * x + 0.05 * (x * 11.0 + seed * 2.0).sin();
        let fold = 0.012 * (x * 9.0 + y * 4.0 + seed).sin();
        Vec3::new(x * size.x * waist, y * size.y * hem, 0.03 + fold)
    };
    let mut corners = Vec::new();
    for i in 0..N {
        for j in 0..N {
            let (a, b, c, d) = (point(i, j), point(i + 1, j), point(i + 1, j + 1), point(i, j + 1));
            corners.extend([[a, b, c], [a, c, d]]);
        }
    }
    Geo::triangles(&corners, HIDE)
        .coat(HIDE, HIDE_DARK, |at| {
            let stain = (at.x * 3.1 + seed).sin() * (at.y * 2.3 - seed).cos();
            (0.35 + 0.65 * stain).clamp(0.0, 1.0)
        })
        .turned(place.rotation)
        .moved(place.translation)
}

/// The wet hides nailed over a siege tower against fire, and its pennant.
fn tower_hides() -> Geo {
    let mut hides = Geo::default();
    for (index, turn) in [0.0, FRAC_PI_2, -FRAC_PI_2].into_iter().enumerate() {
        let turn = Quat::from_rotation_y(turn);
        for patch in 0..6 {
            let seed = (index * 6 + patch) as f32 * 1.7;
            let across = (patch % 2) as f32 * 1.5 - 0.75 + seed.sin() * 0.12;
            let high = 2.1 + (patch / 2) as f32 * 1.85 + (seed * 2.0).cos() * 0.2;
            let tilt = Quat::from_rotation_z((seed * 3.0).sin() * 0.12);
            let place = Transform::from_translation(turn * Vec3::new(across, high, 1.8))
                .with_rotation(turn * tilt);
            hides = hides.with(raw_hide(Vec2::new(1.75, 2.0), place, seed));
        }
    }
    let pole = Vec3::new(-1.3, 0.0, -1.3);
    let point = |out: f32, y: f32, wave: f32| pole + Vec3::new(wave, y, out);
    let (top, low) = (10.9, 9.9);
    let (a, b) = (point(0.05, low, 0.0), point(0.05, top, 0.0));
    let (c, d) = (point(0.8, low + 0.12, 0.12), point(0.8, top - 0.12, 0.12));
    let tip = point(1.9, (top + low) * 0.5, -0.08);
    hides.with(Geo::triangles(&[[a, c, d], [a, d, b], [c, tip, d]], 0x9b2c22))
}

/// The low roof over a sapper's shaft, his spoil box and his pick.
fn sapping_shed() -> Joinery {
    let mut shed = Joinery::default();
    for x in [-1.2, 1.2] {
        for z in [-0.8, 0.8] {
            shed.beam(Vec3::new(x, 0.0, z), Vec3::new(x, 1.25, z), 0.16, FRAME);
        }
        shed.beam(Vec3::new(x, 1.2, -1.0), Vec3::new(x, 1.95, 0.0), 0.12, FRAME);
        shed.beam(Vec3::new(x, 1.95, 0.0), Vec3::new(x, 1.2, 1.0), 0.12, FRAME);
    }
    shed.board(at(0.0, 1.98, 0.0), Vec3::new(3.0, 0.12, 0.12), FRAME);
    for side in [-1.0, 1.0] {
        let slope = Quat::from_rotation_x(side * 0.63);
        for board in 0..8 {
            let place = at(board as f32 * 0.37 - 1.295, 1.62, side * 0.56).with_rotation(slope);
            shed.board(place, Vec3::new(0.35, 0.06, 1.35), SAWN);
        }
    }
    shed.board(at(0.2, 0.2, 1.3), Vec3::new(0.5, 0.4, 0.8), FRAME);
    shed.beam(Vec3::new(-0.9, 0.0, 1.3), Vec3::new(-0.75, 1.0, 1.15), 0.06, SAWN);
    shed
}

/// Hides over its roof, and the iron of the pick.
fn shed_hides() -> Geo {
    let mut hides = Geo::boxed(Vec3::new(0.06, 0.06, 0.6), IRON, Vec3::new(-0.75, 1.0, 1.15));
    for (index, x) in [-0.8, 0.1, 0.9].into_iter().enumerate() {
        for side in [0.0, PI] {
            let turn = Quat::from_rotation_y(side) * Quat::from_rotation_x(0.63 - FRAC_PI_2);
            let out = Quat::from_rotation_y(side) * Vec3::new(0.0, 0.0, 0.56);
            let place = Transform::from_translation(out + Vec3::new(x, 1.68, 0.0)).with_rotation(turn);
            hides = hides.with(raw_hide(Vec2::new(1.1, 1.5), place, index as f32 * 2.1 + side));
        }
    }
    hides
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
    /// What is not of wood, in its own colours.
    plain: Handle<StandardMaterial>,
    meshes: HashMap<Piece, Handle<Mesh>>,
    /// The hides on a piece.
    hides: HashMap<Piece, Handle<Mesh>>,
    horn: Handle<StandardMaterial>,
    rage: Handle<StandardMaterial>,
}

/// The works on the field: the entities of each piece, used again from fight to fight.
#[derive(Resource, Default)]
struct Works {
    pool: HashMap<Piece, Vec<Entity>>,
    drawn: Option<(u64, Vec<u64>)>,
    /// How the siege towers and their gangways roll on, in the order of the pool.
    rolling: HashMap<(Piece, usize), Roll>,
}

/// A siege tower goes on at every tick, and those are seconds apart: in between it is drawn on its way.
#[derive(Clone, Copy)]
struct Roll {
    from: Vec3,
    to: Vec3,
    since: f32,
    takes: f32,
}

impl Roll {
    /// Farther than this it did not roll there: it is another tower.
    const FAR: f32 = 6.0;

    fn standing(at: Vec3) -> Self {
        Self { from: at, to: at, since: 0.0, takes: 1.0 }
    }

    fn at(&self, now: f32) -> Vec3 {
        self.from.lerp(self.to, ((now - self.since) / self.takes).clamp(0.0, 1.0))
    }

    /// From where it is drawn now on to the next place, in the time a tick takes.
    fn on(&mut self, to: Vec3, now: f32, takes: f32) {
        if self.to == to {
            return;
        }
        let from = self.at(now);
        *self = if from.distance(to) > Self::FAR { Self::standing(to) } else { Self { from, to, since: now, takes } };
    }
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
    let plain = materials.add(StandardMaterial {
        perceptual_roughness: 0.92,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let mut pieces = HashMap::from([
        (Piece::Ladder, meshes.add(ladder().mesh())),
        (Piece::Tower, meshes.add(siege_tower().mesh())),
        (Piece::Gangway, meshes.add(gangway().mesh())),
        (Piece::Shed, meshes.add(sapping_shed().mesh())),
        (Piece::Heap, meshes.add(Geo::cone(1.0, 1.0, 10, EARTH).mesh())),
    ]);
    let hides = HashMap::from([
        (Piece::Tower, meshes.add(tower_hides().mesh())),
        (Piece::Shed, meshes.add(shed_hides().mesh())),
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
        (BossPart::Standard, standard().mesh(), &plain),
        (BossPart::Cloth, banner().mesh(), &plain),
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
        plain,
        meshes: pieces,
        hides,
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
    (art, palette): (Res<BattleArt>, Res<ScenePalette>),
    (clock, ticks): (Res<SimClock>, Res<Time<Fixed>>),
    mut works: ResMut<Works>,
    mut shown: Query<(&mut Transform, &mut Visibility), With<WorkPiece>>,
) {
    let time = clock.elapsed_secs();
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
    let works = &mut *works;
    if works.drawn == now {
        for (&(piece, index), roll) in works.rolling.iter().filter(|(_, roll)| roll.from != roll.to) {
            if let Some(&entity) = works.pool.get(&piece).and_then(|all| all.get(index))
                && let Ok((mut transform, _)) = shown.get_mut(entity)
            {
                transform.translation = roll.at(time);
            }
        }
        return;
    }
    let takes = ticks.timestep().as_secs_f32().max(1e-3);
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
    for (piece, mut place) in wanted {
        let next = used.entry(piece).or_default();
        if matches!(piece, Piece::Tower | Piece::Gangway) {
            let roll = works.rolling.entry((piece, *next)).or_insert(Roll::standing(place.translation));
            roll.on(place.translation, time, takes);
            place.translation = roll.at(time);
        }
        let entities = works.pool.entry(piece).or_default();
        if let Some((mut transform, mut visibility)) = entities
            .get(*next)
            .and_then(|entity| shown.get_mut(*entity).ok())
        {
            *transform = place;
            visibility.set_if_neq(Visibility::Inherited);
        } else {
            let shape = Mesh3d(art.meshes[&piece].clone());
            let mut entity = commands.spawn((WorkPiece, shape, place, Visibility::Inherited));
            match &palette.masonry {
                Some([wood, _]) if piece != Piece::Heap => entity.insert(MeshMaterial3d(wood.clone())),
                _ => entity.insert(MeshMaterial3d(art.plain.clone())),
            };
            if let Some(hides) = art.hides.get(&piece) {
                entity.with_child((Mesh3d(hides.clone()), MeshMaterial3d(art.plain.clone())));
            }
            entities.insert(*next, entity.id());
        }
        *next += 1;
    }
    works.rolling.retain(|(piece, index), _| *index < used.get(piece).copied().unwrap_or(0));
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
    mut parts: Query<(&BossPart, &mut Transform, &mut Visibility, &Mesh3d)>,
    (scene, mut meshes): (Res<crate::scene::WorldScene>, ResMut<Assets<Mesh>>),
) {
    let t = clock.elapsed_secs();
    let boss = marks.boss;
    let spread = (t * 0.9).fract();
    for (part, mut transform, mut visibility, mesh) in &mut parts {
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
            // (it spreads over hill and dale)
            BossPart::Horn => {
                if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
                    let ring = (boss.at.xz(), 3.0 + spread * 29.0, [1.0, 1.0, 1.0, 0.7]);
                    *mesh = crate::ghost::ring_mesh(&[ring], &|at| scene.ground().height(at));
                }
                Transform::IDENTITY
            }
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
#[require(Afloat)]
struct UnitBar(usize);
#[derive(Component)]
#[require(Afloat)]
struct BossBar;
#[derive(Component)]
struct BossName;
#[derive(Component)]
struct Fill;
#[derive(Component)]
#[require(Afloat)]
struct Pin(usize);
#[derive(Component)]
#[require(Afloat)]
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
                border: UiRect::all(Val::Px(1.5)),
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

/// Shows a label at a place in the window.
pub(crate) fn show(node: &mut Mut<Node>, label: &mut Mut<Afloat>, place: Afloat) {
    label.set_if_neq(place);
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
    mut bars: Query<(&UnitBar, &mut Node, &mut Afloat, &Children), (Without<Fill>, Without<BossBar>)>,
    boss_bar: Single<(&mut Node, &mut Afloat), (With<BossBar>, Without<Fill>)>,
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
    for (bar, mut node, mut place, children) in &mut bars {
        let Some((at, foe, share)) = shown.get(bar.0) else {
            hide(&mut node);
            continue;
        };
        show(&mut node, &mut place, Afloat::over(*at));
        for child in children {
            if let Ok((mut fill, mut colour, _)) = fills.get_mut(*child) {
                fill_to(&mut fill, *share);
                colour.set_if_neq(BackgroundColor(if *foe { FOE } else { FRIEND }));
            }
        }
    }
    let (mut node, mut place) = boss_bar.into_inner();
    let boss = marks.boss.filter(|_| !photo.on).and_then(|boss| {
        let over = Vec3::Y * boss_size(boss.kind).1;
        Some((on_screen(boss.at + over)?, boss))
    });
    let Some((at, boss)) = boss else {
        hide(&mut node);
        return;
    };
    show(&mut node, &mut place, Afloat::over(at));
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
    mut labels: Query<(&Pin, &mut Text, &mut Node, &mut Afloat)>,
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
    for (pin, mut text, mut node, mut place) in &mut labels {
        let Some((at, words)) = shown.get(pin.0) else {
            hide(&mut node);
            continue;
        };
        if text.0 != *words {
            text.0.clone_from(words);
        }
        show(&mut node, &mut place, Afloat::over(*at));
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
        &mut Afloat,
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
    for (mut plate, mut text, mut node, mut border, mut paper, mut place) in &mut plates {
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
        border.set_if_neq(BorderColor::all(if *chosen { GOLD } else { hue }));
        let sheet = if *chosen {
            Color::srgb_u8(252, 240, 208)
        } else {
            PAPER
        };
        paper.set_if_neq(BackgroundColor(sheet));
        show(&mut node, &mut place, Afloat::over(*at));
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
    fn a_siege_tower_rolls_on_between_the_ticks() {
        let mut roll = Roll::standing(Vec3::ZERO);
        let mut last = Vec3::ZERO;
        // a tick every two seconds, and one that comes a little late
        for frame in 1..=600 {
            let now = frame as f32 / 60.0;
            roll.on(Vec3::X * ((frame - (frame % 7 == 0) as i32) / 120) as f32 * 1.8, now, 2.0);
            let at = roll.at(now);
            let moved = at.x - last.x;
            assert!((-1e-4..0.035).contains(&moved), "{frame}: {moved}");
            assert!(frame < 130 || moved > 0.005 || frame % 120 < 9, "{frame}: it stands still");
            last = at;
        }
        assert!(last.x > 6.0);
        // another tower far away is not on its way there
        roll.on(Vec3::Z * 50.0, 11.0, 2.0);
        assert_eq!(roll.at(11.0), Vec3::Z * 50.0);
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
