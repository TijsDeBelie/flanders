//! The lord shoots at the popinjay of the Great Fair himself: a crossbow, five bolts, and hands that are never quite still.
//! Where the birds are is in great_fair.rs, what the shooting brings in the rules (game-core's `fair.rs`).

use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;
use game_core::fair::ARROWS;

use super::{CloseCamera, View, WIDE};
use crate::{
    audio::{Sfx, Sound},
    figure::Geo,
    great_fair::{BOLT, Popinjay},
    session::{Session, fair::FairOrder},
};

/// How wide the view is while one aims.
const AIMS: f32 = 37.0 * std::f32::consts::PI / 180.0;
/// So near to the middle of a bird a bolt has to pass, in metres. (The one at the top is larger.)
const HIT: [f32; 5] = [0.36, 0.3, 0.3, 0.3, 0.3];
/// Seconds to draw the string again, and how long one looks on after the last bolt.
const WINDS: f32 = 1.5;
const LOOKS: f32 = 1.2;
/// How far a hand sways, as an angle.
const SWAY: f32 = 0.0135;

/// The shooting as it goes.
#[derive(Default)]
pub(super) struct Shooting {
    pub on: bool,
    left: u8,
    birds: u8,
    wait: f32,
    t: f32,
    kick: f32,
    end: f32,
    /// The bird that the bolt which flies now will bring down.
    will_hit: Option<usize>,
    /// How many birds came down, to be told to the rules.
    score: Option<u8>,
    /// What came of it, and for how much longer it is shown.
    told: Option<(String, f32)>,
}

impl Shooting {
    /// It ends here. Who has shot at all has had their turn.
    pub(super) fn leave(&mut self) {
        if self.on && self.left < ARROWS {
            self.score = Some(self.birds + u8::from(self.will_hit.is_some()));
        }
        *self = Self { score: self.score, told: self.told.take(), ..Self::default() };
    }

    pub(super) fn words(&self) -> Option<&str> {
        self.told.as_ref().map(|(words, _)| words.as_str())
    }

    /// For the bar: bolts left, and birds down.
    pub(super) fn counts(&self) -> (u8, u8) {
        (self.left, self.birds)
    }

    /// How far the hands are from where one looks: round, and up.
    fn sway(&self) -> Vec2 {
        let t = self.t;
        let drift = Vec2::new((t * 1.13).sin() + 0.55 * (t * 2.37 + 1.0).sin(), (t * 0.91 + 2.0).sin() + 0.5 * (t * 1.93).sin());
        drift * SWAY + Vec2::Y * 0.05 * self.kick
    }
}

/// Which bird a bolt from here in this direction brings down.
fn struck(from: Vec3, way: Vec3, birds: &[Vec3; 5], down: &[Option<f32>; 5]) -> Option<usize> {
    (0..5).filter(|&k| down[k].is_none()).filter(|&k| {
        let off = birds[k] - from;
        let along = off.dot(way);
        along > 0.0 && (off - way * along).length() < HIT[k]
    }).min_by(|&a, &b| birds[a].distance(from).total_cmp(&birds[b].distance(from)))
}

/// Where one looks to see all birds from here: round, and up.
fn towards(from: Vec3, birds: &[Vec3; 5]) -> (f32, f32) {
    bearing(from, birds.iter().sum::<Vec3>() / 5.0)
}

fn bearing(from: Vec3, to: Vec3) -> (f32, f32) {
    let way = (to - from).normalize();
    ((-way.x).atan2(-way.z), way.y.asin())
}

/// Goes on with it. The place where the eyes are and where they look, as long as it lasts.
pub(super) fn aim(close: &mut CloseCamera, popinjay: &mut Popinjay, shoots: bool, sound: Option<&mut Sound>, dt: f32) -> Option<Transform> {
    let Some((stand, birds)) = popinjay.place else {
        close.shooting.leave();
        return None;
    };
    if std::mem::take(&mut close.shoots_first) {
        close.shooting = Shooting { on: true, left: ARROWS, wait: 1.0, ..default() };
        close.floor = stand;
        close.arriving = false;
        close.eyes = stand.y + 1.66;
        (close.yaw, close.pitch) = towards(stand + Vec3::Y * 1.66, &birds);
        popinjay.put_back();
        popinjay.lord = true;
        popinjay.bolt = None;
    }
    let mut shoots = shoots;
    if popinjay.alone && let Some(next) = popinjay.down.iter().position(Option::is_none) {
        let (yaw, pitch) = bearing(stand + Vec3::Y * 1.66, birds[next]);
        let much = 1.0 - (-3.0 * dt).exp();
        close.yaw += (yaw - close.yaw) * much;
        close.pitch += (pitch - close.pitch) * much;
        let off = Vec2::new(close.yaw - yaw, close.pitch - pitch) + close.shooting.sway();
        shoots = off.length() < 0.012;
    }
    let shooting = &mut close.shooting;
    if !shooting.on {
        return None;
    }
    shooting.t += dt;
    shooting.wait -= dt;
    shooting.kick *= (-7.0 * dt).exp();
    let sway = shooting.sway();
    let eyes = stand + Vec3::Y * 1.66;
    let gaze = Quat::from_euler(EulerRot::YXZ, close.yaw + sway.x, close.pitch + sway.y, 0.0);
    let mut heard = None;
    if let Some((from, to, gone)) = &mut popinjay.bolt {
        *gone += dt * BOLT / from.distance(*to).max(1.0);
        if *gone >= 1.0 {
            let at = *to;
            popinjay.bolt = None;
            if let Some(k) = shooting.will_hit.take() {
                popinjay.down[k] = Some(0.0);
                shooting.birds += 1;
                heard = Some((Sfx::Cheer, at));
            }
        }
    } else if shooting.left == 0 {
        shooting.end += dt;
        if shooting.end > LOOKS {
            shooting.leave();
            popinjay.lord = false;
            return None;
        }
    } else if shoots && shooting.wait <= 0.0 && close.glide.is_none() {
        let way = gaze * Vec3::NEG_Z;
        shooting.will_hit = struck(eyes, way, &birds, &popinjay.down);
        let far = shooting.will_hit.map_or(70.0, |k| birds[k].distance(eyes));
        popinjay.bolt = Some((eyes + gaze * Vec3::new(0.0, -0.1, -0.7), eyes + way * far, 0.0));
        shooting.left -= 1;
        shooting.wait = WINDS;
        shooting.kick = 1.0;
        heard = Some((Sfx::Slam, eyes));
    }
    if let Some((sound, (sfx, at))) = sound.zip(heard) {
        sound.play_at(sfx, at);
    }
    Some(Transform::from_translation(eyes).with_rotation(gaze))
}

/// Tells the rules how many birds came down, and the lord what that brought.
pub(super) fn settle(session: Option<NonSendMut<Session>>, time: Res<Time>, mut close: ResMut<CloseCamera>) {
    if close.shooting.score.is_none() && close.shooting.told.is_none() {
        return;
    }
    let Some(mut session) = session else { return };
    if let Some((_, left)) = &mut close.shooting.told {
        *left -= time.delta_secs();
        if *left <= 0.0 {
            close.shooting.told = None;
        }
    }
    if let Some(birds) = close.shooting.score.take() {
        let words = session.fair_order(FairOrder::Shot(birds));
        if close.active() {
            close.shooting.told = Some((words, 7.0));
        } else {
            session.tell(words, crate::news::Tone::Info);
        }
    }
}

/// A crossbow as its owner sees it: the bolt lies along -z, its tip at the front.
fn crossbow() -> [Geo; 2] {
    const WOOD: u32 = 0x563519;
    const DARK: u32 = 0x3b2a1c;
    const IRON: u32 = 0x55565a;
    // (narrow at the nose, thick where the lock is, and a butt to lean the cheek on)
    let along = [-0.36, -0.3, -0.1, 0.04, 0.12, 0.2, 0.36, 0.4].map(|z| Vec3::new(0.0, -0.024 - 0.03 * (z - 0.1_f32).max(0.0), z));
    let stock = Geo::rod(&along, &[0.014, 0.017, 0.019, 0.025, 0.026, 0.022, 0.031, 0.024], 10, WOOD)
        .with(Geo::boxed(Vec3::new(0.026, 0.012, 0.42), 0x8a6034, Vec3::new(0.0, -0.004, -0.14)))
        .with(Geo::boxed(Vec3::new(0.007, 0.003, 0.4), DARK, Vec3::new(0.0, 0.003, -0.14)))
        .with(Geo::boxed(Vec3::new(0.05, 0.03, 0.07), 0x6f5a3a, Vec3::new(0.0, -0.012, 0.085)))
        .with(Geo::cylinder(0.017, 0.017, 0.022, 10, 0xc9bd9a).turned(Quat::from_rotation_z(FRAC_PI_2)).moved(Vec3::new(0.0, 0.002, 0.075)))
        .with(Geo::taper(Vec3::new(0.0, -0.05, 0.1), Vec3::new(0.0, -0.09, 0.27), 0.006, 0.004, IRON));
    // the bow, bent back, bound to the stock
    let half = |side: f32| [Vec3::new(0.0, 0.0, -0.33), Vec3::new(side * 0.12, 0.0, -0.32), Vec3::new(side * 0.22, 0.0, -0.28), Vec3::new(side * 0.29, 0.0, -0.21)];
    let mut bow = Geo::cylinder(0.026, 0.026, 0.05, 8, 0x9a8560).turned(Quat::from_rotation_x(FRAC_PI_2)).moved(Vec3::new(0.0, -0.005, -0.33));
    for side in [-1.0, 1.0] {
        bow = bow.with(Geo::rod(&half(side), &[0.016, 0.014, 0.011, 0.007], 6, DARK));
    }
    // the stirrup at its nose
    let loop_of = |k: i32| {
        let turn = k as f32 * std::f32::consts::PI / 6.0;
        Vec3::new(turn.cos() * 0.045, -0.01, -0.36 - turn.sin() * 0.075)
    };
    let stirrup = Geo::rod(&(0..=6).map(loop_of).collect::<Vec<_>>(), &[0.006; 7], 5, IRON);
    let string = [-1.0, 1.0].into_iter().fold(Geo::default(), |all, side| all.with(Geo::taper(Vec3::new(side * 0.29, 0.0, -0.21), Vec3::new(0.0, 0.008, 0.07), 0.0022, 0.0022, 0xc9bf9c)));
    let bolt = Geo::cylinder(0.006, 0.006, 0.34, 6, 0xb08a58)
        .turned(Quat::from_rotation_x(FRAC_PI_2))
        .with(Geo::cone(0.011, 0.045, 6, IRON).turned(Quat::from_rotation_x(-FRAC_PI_2)).moved(Vec3::Z * -0.19))
        .with(Geo::boxed(Vec3::new(0.045, 0.002, 0.07), 0xa8322c, Vec3::Z * 0.12))
        .moved(Vec3::new(0.0, 0.016, -0.12));
    [stock.with(bow).with(stirrup).with(hand(-1.0, -0.13)).with(hand(1.0, 0.17)), string.with(bolt)]
}

/// A hand round the stock, and the arm it belongs to. `side` is -1 for the left one.
fn hand(side: f32, z: f32) -> Geo {
    let skin = super::body::me().skin;
    let sleeve = super::body::me().body;
    let at = |x: f32, y: f32, off: f32| Vec3::new(x * side, y, z + off);
    let mut hand = Geo::ellipsoid(Vec3::new(0.036, 0.02, 0.046), skin, at(0.012, -0.062, 0.012), 0.0, 2);
    for k in 0..4 {
        let off = -0.034 + 0.021 * k as f32;
        let finger = [at(0.0, -0.066, off), at(-0.03, -0.054, off), at(-0.036, -0.03, off - 0.002), at(-0.027, -0.013, off - 0.004)];
        hand = hand.with(Geo::rod(&finger, &[0.0105, 0.01, 0.0095, 0.008], 7, skin));
    }
    let thumb = [at(0.034, -0.058, 0.02), at(0.038, -0.034, 0.0), at(0.03, -0.014, -0.022)];
    let (wrist, elbow) = (at(0.034, -0.078, 0.055), at(0.2, -0.26, 0.42));
    hand.with(Geo::rod(&thumb, &[0.013, 0.012, 0.009], 7, skin))
        .with(Geo::taper(at(0.02, -0.068, 0.03), wrist, 0.024, 0.026, skin))
        .with(Geo::taper(wrist.lerp(elbow, 0.02), wrist.lerp(elbow, 0.09), 0.034, 0.036, 0xd8cdb2))
        .with(Geo::taper(wrist.lerp(elbow, 0.08), elbow, 0.036, 0.062, sleeve))
}

#[derive(Component)]
pub(super) enum Held {
    Bow,
    Bolt,
    /// The little ring in the middle of the screen.
    Sight,
}

/// Holds the crossbow before the eyes, and widens or narrows the view.
#[allow(clippy::type_complexity)]
pub(super) fn draw(
    mut commands: Commands,
    time: Res<Time>,
    close: Res<CloseCamera>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut camera: Single<(&Transform, &mut Projection), (With<crate::camera::Orbit>, Without<Held>)>,
    mut held: Query<(Entity, &Held, &mut Visibility, Option<&mut Transform>)>,
) {
    let shooting = &close.shooting;
    let on = shooting.on && close.glide.is_none() && close.view == View::Walk;
    if close.view == View::Walk && close.glide.is_none() && let Projection::Perspective(lens) = &mut *camera.1 {
        let wanted = if on { AIMS } else { WIDE };
        if (lens.fov - wanted).abs() > 1e-4 {
            lens.fov = if (lens.fov - wanted).abs() < 0.004 { wanted } else { lens.fov.lerp(wanted, 1.0 - (-6.0 * time.delta_secs()).exp()) };
        }
    }
    if held.is_empty() {
        if on {
            let material = materials.add(StandardMaterial { perceptual_roughness: 0.75, double_sided: true, cull_mode: None, ..default() });
            for (part, geo) in [Held::Bow, Held::Bolt].into_iter().zip(crossbow()) {
                commands.spawn((part, Mesh3d(meshes.add(geo.mesh())), MeshMaterial3d(material.clone()), Transform::IDENTITY, Visibility::Hidden, bevy::light::NotShadowCaster));
            }
            commands.spawn((
                Held::Sight,
                crate::camera::CameraModeUi,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(50.0),
                    top: Val::Percent(50.0),
                    width: Val::Px(14.0),
                    height: Val::Px(14.0),
                    margin: UiRect { left: Val::Px(-7.0), top: Val::Px(-7.0), ..default() },
                    border: UiRect::all(Val::Px(1.5)),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BorderColor::all(Color::srgba(0.95, 0.9, 0.78, 0.85)),
                bevy::ui::FocusPolicy::Pass,
                Visibility::Hidden,
            ));
        }
        return;
    }
    // (it goes down while the string is drawn)
    let winds = if shooting.left == 0 { 1.0 } else { (shooting.wait / WINDS).clamp(0.0, 1.0) };
    let low = (winds * std::f32::consts::PI).sin().max(if shooting.left == 0 { 1.0 } else { 0.0 }) * (1.0 - (shooting.kick * 3.0).min(1.0));
    let arms = Transform::from_xyz(0.0, -0.185 - 0.2 * low, -0.74 + 0.06 * shooting.kick).with_rotation(Quat::from_rotation_x(-0.45 * low + 0.05 * shooting.kick));
    for (entity, part, mut visibility, place) in &mut held {
        if !on {
            commands.entity(entity).despawn();
            continue;
        }
        let shown = match part {
            Held::Bow => true,
            Held::Bolt => shooting.left > 0 && shooting.wait < WINDS * 0.45,
            Held::Sight => low < 0.1,
        };
        visibility.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
        if let Some(mut place) = place {
            *place = *camera.0 * arms;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn birds() -> [Vec3; 5] {
        crate::fair_art::PERCHES.map(|perch| Vec3::new(perch.x, perch.y, -10.0))
    }

    /// Shoots until it is over, aiming at one bird after the other (or beside them), each time the hands are still enough.
    fn shoot(steady: f32) -> u8 {
        let mut close = CloseCamera { view: View::Walk, shoots_first: true, ..default() };
        let mut popinjay = Popinjay { place: Some((Vec3::ZERO, birds())), ..default() };
        let eyes = Vec3::Y * 1.66;
        for _ in 0..60 * 120 {
            let target = popinjay.down.iter().position(Option::is_none).unwrap_or(0);
            let way = (birds()[target] - eyes).normalize();
            (close.yaw, close.pitch) = ((-way.x).atan2(-way.z), way.y.asin());
            let pulls = close.shooting.sway().length() < steady;
            if aim(&mut close, &mut popinjay, pulls, None, 1.0 / 60.0).is_none() {
                break;
            }
        }
        assert!(!close.shooting.on && !popinjay.lord);
        let score = close.shooting.score.take().expect("a score");
        assert_eq!(usize::from(score), popinjay.down.iter().flatten().count());
        score
    }

    #[test]
    fn who_waits_until_the_hands_are_still_hits_and_who_does_not_misses() {
        assert_eq!(shoot(0.008), 5);
        assert!(shoot(1.0) < 5, "{}", shoot(1.0));
    }

    #[test]
    fn who_leaves_after_a_shot_has_had_their_turn() {
        let mut close = CloseCamera { view: View::Walk, shoots_first: true, ..default() };
        let mut popinjay = Popinjay { place: Some((Vec3::ZERO, birds())), ..default() };
        assert!(aim(&mut close, &mut popinjay, false, None, 0.016).is_some());
        close.shooting.leave();
        assert_eq!(close.shooting.score, None, "nothing was shot");
        close.shoots_first = true;
        for _ in 0..200 {
            aim(&mut close, &mut popinjay, true, None, 0.016);
        }
        close.shooting.leave();
        assert!(close.shooting.score.is_some() && !close.shooting.on);
        // and when the fair is over there is nothing to shoot at
        close.shoots_first = true;
        popinjay.place = None;
        assert!(aim(&mut close, &mut popinjay, true, None, 0.016).is_none());
    }
}
