//! Takes the pictures of the buildings that the upgrade page shows (`--panel portraits`, a
//! development tool): every kind at every tier, one after the other on the same plot, saved as
//! `KIND-TIER.png` in the directory that `FLANDERS_PORTRAITS` names. `tools/portraits.py` says how
//! to start it, and cuts the pictures to size for the game.

use std::path::PathBuf;

use bevy::{
    camera::primitives::Aabb,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};

use crate::{camera::Orbit, scene::WorldScene, session::Session};

/// Frames for a building to be built and its surfaces to load before its picture is taken, and
/// after that until the next one is put there.
const SETTLE: u32 = 75;
const AFTER: u32 = 4;
/// Before the first one: the land, the models and the shaders have to be there.
const START: u32 = 1800;
/// The part of the window's height that is cut out (`SHARE` in tools/portraits.py), and how much
/// of that the building fills.
const SHARE: f32 = 0.62;
const FILLS: f32 = 0.99;

#[derive(Resource)]
pub(crate) struct Portraits {
    to: PathBuf,
    /// The buildings that are still to be photographed, the next one last.
    left: Vec<(u8, u8)>,
    now: Option<(u8, u8)>,
    frames: u32,
    /// Frames until the first picture may be taken.
    start: u32,
}

impl Portraits {
    pub(crate) fn begin() -> Option<Self> {
        let to = PathBuf::from(std::env::var_os("FLANDERS_PORTRAITS")?);
        std::fs::create_dir_all(&to).ok()?;
        let mut left = crate::showcase::portrait_list();
        // (a few kinds only, to try something: `FLANDERS_PORTRAIT_KINDS=0,3,17`)
        if let Ok(only) = std::env::var("FLANDERS_PORTRAIT_KINDS") {
            let only: Vec<u8> = only.split(',').filter_map(|kind| kind.trim().parse().ok()).collect();
            left.retain(|(kind, _)| only.contains(kind));
        }
        left.reverse();
        Some(Self { to, left, now: None, frames: 0, start: START })
    }
}

pub(crate) struct PortraitsPlugin;

impl Plugin for PortraitsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, take.before(TransformSystems::Propagate).run_if(resource_exists::<Portraits>));
    }
}

#[allow(clippy::too_many_arguments)]
fn take(
    mut commands: Commands,
    mut portraits: ResMut<Portraits>,
    session: Option<NonSendMut<Session>>,
    scene: Res<WorldScene>,
    camera: Option<Single<(&mut Orbit, &mut Transform), With<Camera3d>>>,
    mut interface: Query<&mut Visibility, (With<Node>, Without<ChildOf>)>,
    mut people: Query<&mut Transform, (With<crate::figure::Figure>, Without<Camera3d>)>,
    parts: Query<(&Aabb, &GlobalTransform), With<Mesh3d>>,
    mut at: Local<Vec2>,
    mut frame: Local<Option<(Vec3, f32)>>,
    mut prefs: ResMut<crate::settings::Prefs>,
    mut exit: MessageWriter<AppExit>,
) {
    if prefs.trees {
        // (a tree may stand right before the camera)
        prefs.trees = false;
    }
    let (Some(mut session), Some(camera)) = (session, camera) else { return };
    let (mut orbit, mut transform) = camera.into_inner();
    for mut visible in &mut interface {
        visible.set_if_neq(Visibility::Hidden);
    }
    // (nobody walks through the picture)
    for mut place in &mut people {
        place.scale = Vec3::splat(0.0001);
    }
    session.set_running(false);
    portraits.start = portraits.start.saturating_sub(1);
    if portraits.now.is_none() || portraits.start == 0 || portraits.frames + 4 < LOOK {
        portraits.frames += 1;
    }
    // The first of a kind brings its surfaces with it.
    let settle = if portraits.now.is_some_and(|(_, tier)| tier == 0) { SETTLE * 3 } else { SETTLE };
    if portraits.now.is_none() || portraits.frames > settle + AFTER {
        let Some(next) = portraits.left.pop() else {
            if portraits.frames > SETTLE * 6 {
                exit.write(AppExit::Success);
            }
            portraits.now = Some((0, 0));
            return;
        };
        portraits.now = Some(next);
        portraits.frames = 0;
        let (kind, tier) = next;
        match session.portrait(kind, tier) {
            Some(place) => {
                *at = place - scene.ground().origin();
                *frame = None;
            }
            None => {
                println!("no picture of {kind}-{tier}");
                portraits.frames = SETTLE * 3 + AFTER;
            }
        }
    }
    let (kind, tier) = portraits.now.unwrap_or_default();
    let reach = game_core::footprint(kind, tier);
    // (what crosses a river or a ditch is as high as the land beside it, not as the bed)
    let beside = [-16.0, 16.0].map(|y| scene.ground().height(*at + Vec2::Y * y).unwrap_or(0.0));
    let land = beside[0].midpoint(beside[1]);
    let height = if kind == 23 { land } else { scene.ground().height(*at).unwrap_or(0.0) };
    let foot = at.extend(height.max(0.0)).xzy();
    let flat = crate::showcase::lies_in_the_ground(kind);
    if portraits.frames == LOOK {
        *frame = Some(if flat {
            (at.extend(land).xzy(), 32.0)
        } else {
            framing(foot, reach, at_least(kind), parts.iter())
        });
    }
    let (middle, distance) = frame.unwrap_or((foot, 12.0 + reach * 4.0));
    orbit.pose(middle, YAW, if flat { 0.72 } else { PITCH }, distance);
    *transform = orbit.transform(scene.ground());
    if portraits.frames == settle
        && let Some((kind, tier)) = portraits.now
    {
        let path = portraits.to.join(format!("{kind}-{tier}.png"));
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
    }
}

/// The frame in which the building's models are looked at, and from where the camera sees it.
const LOOK: u32 = 30;
const YAW: f32 = 0.62;
const PITCH: f32 = 0.36;

/// The height of what is drawn in one piece with its fence or with the walls beside it, so that its
/// parts do not tell how large it is: a gate, a drawbridge, a garden, a park, a graveyard.
fn at_least(kind: u8) -> Option<f32> {
    match kind {
        22 => Some(6.4),
        23 => Some(5.0),
        // (its wheel turns beside the house)
        29 => Some(5.6),
        30 | 31 | 40 => Some(2.2),
        _ => None,
    }
}

/// Where the camera looks and how far it stands to have all of a building in the picture.
fn framing<'a>(foot: Vec3, reach: f32, at_least: Option<f32>, parts: impl Iterator<Item = (&'a Aabb, &'a GlobalTransform)>) -> (Vec3, f32) {
    let (mut low, mut high) = (foot - Vec3::new(1.0, 0.0, 1.0), foot + Vec3::new(1.0, 1.5, 1.0));
    let mut count = 0;
    for (bounds, place) in parts {
        let corners = corners(bounds.min().into(), bounds.max().into()).map(|corner| place.transform_point(corner));
        let least = corners.into_iter().fold(Vec3::MAX, Vec3::min);
        let most = corners.into_iter().fold(Vec3::MIN, Vec3::max);
        let middle = least.midpoint(most);
        // (its own parts only: not the land, nor what stands beside it)
        let own = middle.xz().distance(foot.xz()) < reach && (most - least).xz().max_element() < reach * 2.6;
        if own && most.y > foot.y + 0.4 {
            low = low.min(least.max(foot - Vec3::new(reach, 0.0, reach) * 1.15));
            high = high.max(most.min(foot + Vec3::new(reach * 1.15, 60.0, reach * 1.15)));
            count += 1;
        }
    }
    if count < 2 || at_least.is_some() {
        let tall = at_least.unwrap_or(2.2);
        let around = Vec3::new(reach, 0.0, reach) * if at_least.is_some() { 1.08 } else { 0.9 };
        low = low.min(foot - around);
        high = high.max(foot + around + Vec3::Y * tall);
    }
    println!("{count} parts, {:.1} x {:.1} and {:.1} high", high.x - low.x, high.z - low.z, high.y - low.y);
    let middle = low.midpoint(high);
    let toward = Vec3::new(YAW.sin() * PITCH.cos(), PITCH.sin(), YAW.cos() * PITCH.cos());
    let right = Vec3::Y.cross(toward).normalize();
    let up = toward.cross(right);
    let half = (45.0_f32.to_radians() * 0.5).tan() * SHARE * FILLS;
    let distance = corners(low, high)
        .into_iter()
        .map(|corner| corner - middle)
        .map(|to| (to.dot(up).abs() / half).max(to.dot(right).abs() / (half * 1.5)) + to.dot(toward))
        .fold(6.0, f32::max);
    (middle, distance)
}

fn corners(low: Vec3, high: Vec3) -> [Vec3; 8] {
    std::array::from_fn(|n| {
        let pick = |bit: usize, axis: usize| if n >> bit & 1 == 0 { low[axis] } else { high[axis] };
        Vec3::new(pick(0, 0), pick(1, 1), pick(2, 2))
    })
}
