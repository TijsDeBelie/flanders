//! What the wall designer's brush would do to the piece under the pointer: a note beside the
//! pointer, and for the stairs a see-through copy of the flight (web/src/main.ts `stairHover`,
//! `wallTools.preview` in wallbrush.ts).

use bevy::{light::NotShadowCaster, prelude::*};
use game_core::{WallPiece, World};

use crate::{
    afloat::Afloat,
    construction::{ConstructionMenu, RESOURCES},
    scene::WorldScene,
    session::Session,
    walls::{BRUSHES, WallBrush, pieces_along, stair_mesh},
};

const WALL: u8 = 2;
const GATE: u8 = 22;
const STAIRS: WallBrush = WallBrush::Option(0);

pub(crate) struct WallHoverPlugin;

impl Plugin for WallHoverPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(Update, hover);
    }
}

/// The flight of stairs before it is built.
#[derive(Component)]
struct Flight;

#[derive(Component)]
#[require(Afloat)]
struct Note;

fn setup(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    let material = materials.add(StandardMaterial {
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.9,
        ..default()
    });
    commands.spawn((
        Flight,
        MeshMaterial3d(material),
        NotShadowCaster,
        Transform::default(),
        Visibility::Hidden,
    ));
    commands.spawn((
        Note,
        Text::new(""),
        TextFont::from_font_size(14.0),
        TextColor(Color::srgb_u8(238, 224, 193)),
        BackgroundColor(Color::srgba_u8(46, 37, 26, 225)),
        Node {
            position_type: PositionType::Absolute,
            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        },
        GlobalZIndex(5),
        Visibility::Hidden,
    ));
}

/// What one dab of a brush does to a piece.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    Option { bit: u8, on: bool },
    Post,
    Dismiss,
    Raise(u8),
    /// Nothing, for this reason.
    Skip(&'static str),
    Has,
    HasNot,
}

/// wallbrush.ts `stepFor`; `posted` is the crossbowmen on the piece and the most it holds.
fn step(brush: WallBrush, piece: WallPiece, posted: (u32, u32), undo: bool) -> Step {
    if piece.kind != WALL && !(piece.kind == GATE && brush == WallBrush::Stone) {
        return Step::Skip("not a wall piece");
    }
    match brush {
        WallBrush::Stone if undo => Step::Skip("a wall is never lowered"),
        WallBrush::Stone if piece.tier >= 2 => Step::Skip("already stone"),
        WallBrush::Stone => Step::Raise(2 - piece.tier),
        WallBrush::Crossbowman if undo && posted.0 > 0 => Step::Dismiss,
        WallBrush::Crossbowman if undo => Step::Skip("nobody posted here"),
        WallBrush::Crossbowman if piece.tier < 2 => Step::Skip("crossbowmen need a stone wall"),
        WallBrush::Crossbowman if posted.0 < posted.1 => Step::Post,
        WallBrush::Crossbowman => Step::Skip("no room for more crossbowmen"),
        WallBrush::Option(bit) => match (piece.options & (1 << bit) != 0, undo) {
            (true, true) => Step::Option { bit, on: false },
            (false, true) => Step::HasNot,
            (true, false) => Step::Has,
            (false, false) => Step::Option { bit, on: true },
        },
    }
}

/// Why the brush leaves this piece as it is, if it does. Stone is only laid where the whole raise
/// can be paid: no piece is left half raised, in timber.
pub(crate) fn refusal(world: &World, brush: WallBrush, piece: WallPiece, undo: bool) -> Option<String> {
    let posted = (
        world.garrison_flat().get(piece.b).copied().unwrap_or(0),
        world.garrison_cap(piece.b as u32),
    );
    let step = step(brush, piece, posted, undo);
    match step {
        Step::Skip(why) => return Some(why.into()),
        Step::Has => return Some("it is there already".into()),
        Step::HasNot => return Some("there is none here".into()),
        Step::Option { bit, on: true } => {
            if let Some(why) = blocker_words(world.option_blocker(piece.b as u32, bit)) {
                return Some(why.into());
            }
        }
        _ => {}
    }
    let mut need = [0; 64];
    for pair in price(piece, step).chunks_exact(2) {
        need[pair[0] as usize & 63] += pair[1];
    }
    let short = world.stocks().iter().zip(need).any(|(stock, need)| *stock < need);
    short.then(|| match step {
        Step::Raise(_) => "not enough resources to raise it to stone".into(),
        _ => "not enough resources".into(),
    })
}

/// Why an option cannot be added yet (the core's `option_blocker`).
pub(crate) fn blocker_words(code: i32) -> Option<&'static str> {
    Some(match code {
        0 => return None,
        -6 => "not enough resources",
        -10 => "this piece needs a better tier first",
        -11 => "needs a Barracks",
        -12 => "needs a Barracks that trains knights",
        -33 => "one weapon here: remove the other first",
        -34 => "needs the Rampart first",
        _ => "not now",
    })
}

fn price(piece: WallPiece, step: Step) -> Vec<i32> {
    match step {
        Step::Raise(_) => (piece.tier + 1..=2)
            .flat_map(|tier| game_core::upgrade_cost_flat(piece.kind, tier))
            .collect(),
        Step::Option { bit, on: true } => World::option_cost_for_flat(WALL, bit),
        _ => Vec::new(),
    }
}

/// "12 stone, 4 wood" from the core's [resource, amount, ...].
fn cost_words(flat: &[i32]) -> String {
    let mut total = std::collections::BTreeMap::<i32, i32>::new();
    for pair in flat.chunks_exact(2) {
        *total.entry(pair[0]).or_default() += pair[1];
    }
    let words: Vec<String> = total
        .into_iter()
        .filter_map(|(what, n)| Some(format!("{n} {}", RESOURCES.get(what as usize)?.to_lowercase())))
        .collect();
    words.join(", ")
}

fn words(world: &World, piece: WallPiece, name: &str, step: Step, posted: (u32, u32)) -> String {
    let tier = crate::village_report::tier_name(piece.kind, piece.tier);
    let what = match step {
        Step::Skip(why) => why.into(),
        Step::Has => format!("already has {}", name.to_lowercase()),
        Step::HasNot => format!("no {} here", name.to_lowercase()),
        Step::Option { on: false, .. } | Step::Dismiss => "click to take it away".into(),
        Step::Raise(1) => "click to raise to stone (1 upgrade)".into(),
        Step::Raise(times) => format!("click to raise to stone ({times} upgrades)"),
        Step::Post => format!("click to post a crossbowman ({} of {})", posted.0, posted.1),
        Step::Option { .. } => "click to add".into(),
    };
    let cost = price(piece, step);
    let blocked = match step {
        Step::Option { bit, on: true } => blocker_words(world.option_blocker(piece.b as u32, bit)),
        _ => None,
    };
    let mut words = format!("{name}\n{tier} · {}", blocked.unwrap_or(&what));
    if !cost.is_empty() {
        words += &format!("\nCosts {}", cost_words(&cost));
    }
    words
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn hover(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    (window, ui_scale): (Single<&Window>, Res<UiScale>),
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    scene: Res<WorldScene>,
    menu: Res<ConstructionMenu>,
    keys: Res<ButtonInput<KeyCode>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    flight: Single<
        (Entity, &MeshMaterial3d<StandardMaterial>, &mut Visibility),
        (With<Flight>, Without<Note>),
    >,
    note: Single<(&mut Text, &mut Afloat, &mut Visibility), With<Note>>,
    mut drawn: Local<Option<(usize, u64)>>,
) {
    let (flight, material, mut flight_seen) = flight.into_inner();
    let (mut text, mut place, mut note_seen) = note.into_inner();
    let undo = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let origin = scene.ground().origin();
    let found = (|| {
        let session = session.as_ref()?;
        let brush = session.wall_brush().filter(|_| !menu.captures_input())?;
        let cursor = window.cursor_position()?;
        let ray = camera.0.viewport_to_world(camera.1, cursor).ok()?;
        let at = scene.ground().pick(ray)? + origin;
        let near = |piece: &WallPiece| Vec2::new(piece.x, piece.y).distance_squared(at);
        let piece = pieces_along(session.world(), at, at)
            .into_iter()
            .min_by(|a, b| near(a).total_cmp(&near(b)))?;
        Some((session, brush, cursor, piece))
    })();
    let Some((session, brush, cursor, piece)) = found else {
        note_seen.set_if_neq(Visibility::Hidden);
        flight_seen.set_if_neq(Visibility::Hidden);
        *drawn = None;
        return;
    };
    let world = session.world();
    let posted = (
        world.garrison_flat().get(piece.b).copied().unwrap_or(0),
        world.garrison_cap(piece.b as u32),
    );
    let step = step(brush, piece, posted, undo);
    let name = BRUSHES.iter().find(|entry| entry.0 == brush).map_or("", |entry| entry.1);
    let says = words(world, piece, name, step, posted);
    if text.0 != says {
        text.0 = says;
    }
    place.set_if_neq(Afloat::corner(cursor / ui_scale.0 + Vec2::new(18.0, 16.0)));
    note_seen.set_if_neq(Visibility::Inherited);

    if brush != STAIRS || step == Step::Has || piece.kind != WALL {
        flight_seen.set_if_neq(Visibility::Hidden);
        *drawn = None;
        return;
    }
    let now = (piece.b, session.revision());
    if *drawn != Some(now) {
        *drawn = Some(now);
        if let Some(mesh) = stair_mesh(world, piece, origin) {
            commands.entity(flight).insert(Mesh3d(meshes.add(mesh)));
        }
    }
    let colour = if matches!(step, Step::Option { on: true, .. }) {
        Color::srgba(0.36, 0.86, 0.42, 0.5)
    } else {
        Color::srgba(0.92, 0.25, 0.2, 0.5)
    };
    if materials.get(&material.0).is_some_and(|m| m.base_color != colour)
        && let Some(mut material) = materials.get_mut(&material.0)
    {
        material.base_color = colour;
    }
    flight_seen.set_if_neq(Visibility::Inherited);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(kind: u8, tier: u8, options: u32) -> WallPiece {
        WallPiece { b: 0, x: 0.0, y: 0.0, kind, rot: 0, tier, options }
    }

    #[test]
    fn a_brush_says_what_it_would_do() {
        let timber = piece(WALL, 0, 0);
        let stone = piece(WALL, 2, 1);
        assert_eq!(step(WallBrush::Stone, timber, (0, 0), false), Step::Raise(2));
        assert_eq!(step(WallBrush::Stone, stone, (0, 2), false), Step::Skip("already stone"));
        assert_eq!(step(STAIRS, stone, (0, 2), false), Step::Has);
        assert_eq!(step(STAIRS, stone, (0, 2), true), Step::Option { bit: 0, on: false });
        assert_eq!(step(STAIRS, timber, (0, 0), false), Step::Option { bit: 0, on: true });
        assert_eq!(step(WallBrush::Crossbowman, stone, (1, 2), false), Step::Post);
        assert_eq!(step(WallBrush::Crossbowman, stone, (1, 2), true), Step::Dismiss);
        let gate = piece(GATE, 1, 0);
        assert_eq!(step(WallBrush::Stone, gate, (0, 0), false), Step::Raise(1));
        assert_eq!(step(STAIRS, gate, (0, 0), false), Step::Skip("not a wall piece"));
    }

    #[test]
    fn a_price_is_added_up() {
        assert_eq!(cost_words(&[0, 3, 2, 4, 0, 5]), format!(
            "8 {}, 4 {}",
            RESOURCES[0].to_lowercase(),
            RESOURCES[2].to_lowercase()
        ));
    }
}
