#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! An arrow at the edge of the window that points to attackers who are out of sight (a click goes
//! there), and the camera that stays with them for a few seconds after a jump to them
//! (web/src/main.ts `updateFoeArrow`, `lookAtAttackers`, `updateFoeTrack`).

use bevy::{
    asset::RenderAssetUsages,
    input::mouse::MouseWheel,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    ui::FocusPolicy,
};
use game_core::World;

use crate::{
    afloat::{Afloat, Turned},
    camera::Orbit,
    scene::WorldScene,
    session::Session,
};

const SIZE: f32 = 38.0;
const MARGIN: f32 = 36.0;
const FOLLOW: f64 = 5.0;

pub(crate) struct FoeArrowPlugin;

impl Plugin for FoeArrowPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Tracking>()
            .add_systems(Startup, layout)
            .add_systems(
                Update,
                (point, press, follow)
                    .chain()
                    .run_if(crate::close_camera::strategy_controls),
            );
    }
}

/// The attackers the camera stays with, and until when.
#[derive(Resource, Default)]
pub(crate) struct Tracking {
    until: f64,
    asked: bool,
    /// Which village is attacked: 0 the player's own, then the others in their order.
    place: usize,
}

impl Tracking {
    pub(crate) fn begin(&mut self) {
        (self.asked, self.place) = (true, 0);
    }
}

#[derive(Component)]
#[require(Afloat)]
struct Arrow(usize);

fn layout(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands.spawn((
        Arrow(0),
        ImageNode::new(images.add(arrow_image())),
        Interaction::None,
        FocusPolicy::Block,
        GlobalZIndex(7),
        Turned::default(),
        Node {
            position_type: PositionType::Absolute,
            width: Val::Px(SIZE),
            height: Val::Px(SIZE),
            display: Display::None,
            ..default()
        },
    ));
}

/// A red arrowhead that points right, with a dark edge to stand out on snow and grass alike.
fn arrow_image() -> Image {
    const N: u32 = 76;
    let outline = [
        Vec2::new(0.94, 0.5),
        Vec2::new(0.12, 0.1),
        Vec2::new(0.32, 0.5),
        Vec2::new(0.12, 0.9),
    ];
    let inside = |at: Vec2| {
        // the head is two triangles that share its spine
        let side = |a: Vec2, b: Vec2| (b - a).perp_dot(at - a);
        let within = |a: Vec2, b: Vec2, c: Vec2| {
            let sides = [side(a, b), side(b, c), side(c, a)];
            sides.iter().all(|&s| s >= 0.0) || sides.iter().all(|&s| s <= 0.0)
        };
        let [tip, top, notch, foot] = outline;
        within(tip, top, notch) || within(tip, notch, foot)
    };
    let edge = |at: Vec2| {
        (0..4)
            .map(|i| {
                let (a, b) = (outline[i], outline[(i + 1) % 4]);
                let t = ((at - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
                at.distance(a + (b - a) * t)
            })
            .fold(f32::INFINITY, f32::min)
    };
    let mut pixels = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            let at = (Vec2::new(x as f32, y as f32) + 0.5) / N as f32;
            let far = if inside(at) { -edge(at) } else { edge(at) };
            let cover = (0.5 - far * N as f32).clamp(0.0, 1.0);
            let shade = ((0.06 - far) / 0.06).clamp(0.0, 1.0) * 0.75;
            let alpha = cover.max(shade);
            let red = if alpha > 0.0 { cover / alpha } else { 0.0 };
            pixels.extend([255.0 * red, 74.0 * red, 54.0 * red, 255.0 * alpha].map(|v| v as u8));
        }
    }
    Image::new(
        Extent3d { width: N, height: N, depth_or_array_layers: 1 },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// The middle of the attackers still on their feet (defence.ts `foeCentroid`).
pub(crate) fn foes(world: &World) -> Option<Vec2> {
    if !world.battle_active() || !world.battle_lair().is_empty() {
        return None;
    }
    let units = world.battle_units_flat();
    let (sum, count) = units
        .chunks_exact(14)
        .filter(|unit| unit[0] == 1.0 && unit[6] > 0.0)
        .fold((Vec2::ZERO, 0.0), |(sum, count), unit| {
            (sum + Vec2::new(unit[2], unit[3]), count + 1.0)
        });
    (count > 0.0).then(|| sum / count)
}

pub(crate) fn attacked(world: &World) -> bool {
    foes(world).is_some()
}

/// The villages in the browser's order: the player's own first.
fn villages(session: &Session) -> impl Iterator<Item = &World> {
    let others = session.other_places().into_iter().map(|(_, world)| world);
    std::iter::once(session.world()).chain(others)
}

/// Where the arrow to a point stands, and its angle (defence.ts `edgeArrow`); none when the point
/// is in sight. `toward` runs from the middle of the window to the point, down and right.
fn edge_arrow(toward: Vec2, window: Vec2, behind: bool) -> Option<(Vec2, f32)> {
    let half = window * 0.5;
    if !behind && toward.x.abs() <= half.x && toward.y.abs() <= half.y {
        return None;
    }
    let way = if behind { -toward } else { toward };
    let way = if way.length_squared() < 1e-6 { Vec2::Y } else { way };
    let room = (half - MARGIN).max(Vec2::ONE) / way.abs().max(Vec2::splat(1e-6));
    Some((half + way * room.min_element(), way.y.atan2(way.x)))
}

/// The arrow keeps off what stands along the edges: the bar, the guide, the ledger and the companies.
fn clear_of_the_panels(at: Vec2, window: Vec2, ledger: bool) -> Vec2 {
    let right = if ledger { crate::construction::LEDGER_EDGE } else { 0.0 };
    let least = Vec2::new(322.0, 146.0) + SIZE * 0.5;
    let most = window - Vec2::new(right, 62.0) - SIZE * 0.5;
    at.min(most).max(least.min(window * 0.5))
}

fn point(
    session: Option<NonSend<Session>>,
    (scene, menu): (Res<WorldScene>, Res<crate::construction::ConstructionMenu>),
    window: Single<&Window>,
    ui_scale: Res<UiScale>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    photo: Res<crate::photo::Photo>,
    time: Res<Time<Real>>,
    arrow: Single<(&mut Arrow, &mut Node, &mut Afloat, &mut Turned, &mut ImageNode)>,
) {
    let (mut arrow, mut node, mut spot, mut turn, mut image) = arrow.into_inner();
    let size = window.size() / ui_scale.0;
    let ground = scene.ground();
    let place = session
        .filter(|session| session.is_village() && !photo.on)
        .and_then(|session| {
            let (place, foe) = villages(&session)
                .enumerate()
                .find_map(|(place, world)| Some((place, foes(world)?)))?;
            let at = foe - ground.origin();
            let at = Vec3::new(at.x, ground.height_afar(at).unwrap_or(0.0), at.y);
            let (camera, view) = *camera;
            let seen = view.affine().inverse().transform_point3(at);
            let clip = camera.clip_from_view() * seen.extend(1.0);
            let behind = clip.w <= 0.0;
            // (behind the camera the division turns the picture round, as three.js does)
            let on = Vec2::new(clip.x, -clip.y) / clip.w.abs().max(1e-4) * clip.w.signum();
            Some((place, edge_arrow(on * size * 0.5, size, behind)?))
        });
    let display = if place.is_some() { Display::Flex } else { Display::None };
    if node.display != display {
        node.display = display;
    }
    let Some((place, (at, angle))) = place else {
        return;
    };
    arrow.0 = place;
    let at = clear_of_the_panels(at, size, menu.shows_ledger());
    spot.set_if_neq(Afloat { at, anchor: Vec2::splat(0.5) });
    turn.set_if_neq(Turned(Rot2::radians(angle)));
    let pulse = (time.elapsed_secs() * std::f32::consts::TAU / 1.2).cos() * 0.5 + 0.5;
    image.color = Color::WHITE.with_alpha(0.55 + 0.45 * pulse);
}

fn press(
    arrow: Single<(&Arrow, &Interaction), Changed<Interaction>>,
    mut tracking: ResMut<Tracking>,
) {
    let (arrow, interaction) = arrow.into_inner();
    if *interaction == Interaction::Pressed {
        (tracking.asked, tracking.place) = (true, arrow.0);
    }
}

/// Stays with the attackers; any key, button or turn of the wheel gives the camera back.
fn follow(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut wheel: MessageReader<MouseWheel>,
    mut tracking: ResMut<Tracking>,
    camera: Option<Single<&mut Orbit, With<Camera3d>>>,
) {
    let turned = wheel.read().count() > 0;
    let now = time.elapsed_secs_f64();
    let begins = tracking.asked;
    if begins {
        tracking.asked = false;
        tracking.until = now + FOLLOW;
    } else if tracking.until <= 0.0 {
        return;
    } else if now > tracking.until
        || turned
        || keys.get_just_pressed().len() + mouse.get_just_pressed().len() > 0
    {
        tracking.until = 0.0;
        return;
    }
    let target = session
        .as_ref()
        .and_then(|session| foes(villages(session).nth(tracking.place)?));
    let (Some(target), Some(camera)) = (target, camera) else {
        tracking.until = 0.0;
        return;
    };
    let mut camera = camera.into_inner();
    let ground = scene.ground();
    let at = target - ground.origin();
    if begins {
        camera.visit(at, 70.0, ground);
    } else {
        let y = ground.height_afar(at).unwrap_or(0.0).max(0.0);
        camera.recenter(Vec3::new(at.x, y, at.y));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrow_stands_at_the_edge_towards_what_is_out_of_sight() {
        let window = Vec2::new(1600.0, 900.0);
        assert!(edge_arrow(Vec2::new(300.0, -200.0), window, false).is_none());
        let (at, angle) = edge_arrow(Vec2::new(3000.0, 0.0), window, false).unwrap();
        assert_eq!((at, angle), (Vec2::new(1564.0, 450.0), 0.0));
        let (at, angle) = edge_arrow(Vec2::new(0.0, -2000.0), window, false).unwrap();
        assert!((at - Vec2::new(800.0, 36.0)).length() < 0.01);
        assert!((angle + std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        // behind the camera everything is mirrored, and even the middle is out of sight
        let (at, _) = edge_arrow(Vec2::new(200.0, 0.0), window, true).unwrap();
        assert_eq!(at.x, 36.0);
        assert!(edge_arrow(Vec2::ZERO, window, true).is_some());
    }

    #[test]
    fn the_arrow_keeps_off_the_panels() {
        let window = Vec2::new(1280.0, 800.0);
        let free = |at| clear_of_the_panels(at, window, true);
        assert_eq!(free(Vec2::new(600.0, 764.0)), Vec2::new(600.0, 719.0), "over the companies");
        assert_eq!(free(Vec2::new(1244.0, 300.0)), Vec2::new(875.0, 300.0), "beside the ledger");
        assert_eq!(free(Vec2::new(36.0, 36.0)), Vec2::new(341.0, 165.0), "past the guide, under the bar");
        assert_eq!(clear_of_the_panels(Vec2::new(1244.0, 300.0), window, false).x, 1244.0);
    }

    #[test]
    fn the_arrow_is_red_inside_and_clear_at_the_corners() {
        let image = arrow_image();
        let data = image.data.as_ref().unwrap();
        let at = |x: usize, y: usize| &data[(y * 76 + x) * 4..][..4];
        assert_eq!(at(45, 38), [255, 74, 54, 255]);
        assert_eq!(at(0, 0)[3], 0);
        assert_eq!(at(75, 75)[3], 0);
    }
}
