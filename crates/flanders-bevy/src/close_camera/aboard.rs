//! Aboard: who walks about can go over the plank onto a ship that lies at the quay, or take a boat to one at anchor, walk
//! about on it and sail along. Like riding it is a way to look round only: the rules of the game know nothing of it.

use bevy::prelude::*;

use super::{CloseCamera, NOTE, View, Ways};
use crate::{
    great_harbour::HarbourWalk,
    ships::vessels::{Vessel, Vessels},
};

/// How near the plank one has to be for the key, and how near to walk onto it.
const REACH: f32 = 4.5;
const ONTO: f32 = 1.1;
/// From this far a boat takes somebody to a ship at anchor.
const ROW: f32 = 170.0;
/// Metres a second, at a walk and in haste.
const PACE: f32 = 2.6;
const HASTE: f32 = 4.4;
/// How long the screen takes to go dark, and as long to come back.
const DARK: f32 = 0.55;
/// The eyes above the deck.
const EYES: f32 = 1.66;

const UNDER_WAY: &str = "You can go ashore when the ship lies in a harbour.";
const COMES: &str = "She is still on her way in. You can wait for her on the quay.";
const GONE: &str = "The ship has sailed out of sight of land. You are back on the quay.";

/// A ship to be put on: one of the village's own by the number of its name, or one of a kind (`--aboard`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Boarding {
    Own(u32),
    Kind { name: String, sails: bool },
}

impl Boarding {
    /// `cog`, or `sailing cog` for one that is under way.
    pub(crate) fn parse(words: &str) -> Self {
        let sails = words.strip_prefix("sailing ");
        Self::Kind { name: sails.unwrap_or(words).into(), sails: sails.is_some() }
    }

    fn fits(&self, vessel: &Vessel) -> bool {
        match self {
            Self::Own(name) => vessel.own == Some(*name),
            Self::Kind { name, sails } => vessel.name() == name && vessel.still != *sails,
        }
    }
}

/// Somebody on a ship: where, in the ship's own axes, and which way the ship looked a moment ago.
#[derive(Clone, Copy)]
struct Spot {
    ship: Entity,
    at: Vec3,
    heading: f32,
}

/// Over the plank: from a place on the quay (`shore`) by the foot of the plank to its end on the rail and the deck.
#[derive(Clone, Copy)]
struct Crossing {
    ship: Entity,
    shore: Vec3,
    foot: Vec3,
    rail: Vec3,
    deck: Vec3,
    to_ship: bool,
    gone: f32,
}

/// Where a boat goes.
#[derive(Clone, Copy)]
enum Boat {
    To(Entity),
    Ashore,
}

#[derive(Default)]
pub(super) struct Aboard {
    on: Option<Spot>,
    crossing: Option<Crossing>,
    /// In a boat, and for how long; whether it has arrived.
    boat: Option<(Boat, f32, bool)>,
    /// To be put on this ship as soon as it is there.
    pub wanted: Option<Boarding>,
    /// How high the eyes are, in the ship's axes: they follow the stairs softly.
    eyes: f32,
    /// What the key would do now, for the bar: whether it goes ashore, over a plank or by boat, and the ship's name.
    pub offer: Option<(Offer, String)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Offer {
    Board,
    Row,
    Ashore,
    /// Under way: nothing to do but look round.
    Sail,
}

/// What somebody wants who walks about.
#[derive(Clone, Copy)]
pub(super) struct Wish {
    /// Which way to go, and which way they look.
    pub go: Vec2,
    pub forward: Vec2,
    pub fast: bool,
    pub key: bool,
}

fn name(vessel: &Vessel, own: impl Fn(u32) -> String) -> String {
    vessel.own.map_or_else(|| vessel.name().to_string(), own)
}

/// Which way to look to see the bow.
fn to_the_bow(vessel: &Vessel) -> f32 {
    vessel.heading() + std::f32::consts::PI
}

impl Crossing {
    fn over(vessel: &Vessel, shore: Vec3, deck: Option<Vec3>, to_ship: bool) -> Option<Self> {
        let plank = vessel.plank?;
        Some(Self { ship: vessel.ship, shore, foot: plank.foot, rail: plank.rail, deck: deck.unwrap_or_else(|| landing(vessel, plank.rail)), to_ship, gone: 0.0 })
    }

    /// Where somebody is who has come this far, and whether that is the end.
    fn place(&self, vessel: &Vessel) -> (Vec3, bool) {
        let mut line = [self.shore, self.foot, vessel.at.transform_point(self.rail + Vec3::Y * 0.12), vessel.at.transform_point(self.deck)];
        if !self.to_ship {
            line.reverse();
        }
        let mut left = self.gone;
        for leg in line.windows(2) {
            let long = leg[0].distance(leg[1]);
            if left < long {
                return (leg[0].lerp(leg[1], left / long), false);
            }
            left -= long;
        }
        (line[3], true)
    }
}

/// Where one stands on the deck who comes over the rail here.
fn landing(vessel: &Vessel, rail: Vec3) -> Vec3 {
    vessel.deck.nearest(Vec3::new(rail.x, rail.y - 1.0, rail.z - rail.z.signum() * 0.8))
}

impl Aboard {
    pub(super) fn leave(&mut self) {
        *self = Self::default();
    }

    pub(super) fn active(&self) -> bool {
        self.on.is_some()
    }

    /// Where somebody stands on the deck, in the ship's axes.
    pub(super) fn place(&self) -> Option<Vec3> {
        self.on.map(|spot| spot.at)
    }

    /// How dark the screen is, from 0 to 1.
    pub(super) fn veil(&self) -> f32 {
        self.boat.map_or(0.0, |(_, gone, _)| (1.25 - (gone / DARK - 1.0).abs() * 1.25).clamp(0.0, 1.0))
    }

    fn stand(&mut self, vessel: &Vessel, at: Vec3) {
        self.on = Some(Spot { ship: vessel.ship, at, heading: vessel.heading() });
        self.eyes = at.y + EYES;
    }
}

/// Puts somebody on the ship that was asked for, or the one over which the walk begins.
pub(super) fn arrive(close: &mut CloseCamera, vessels: &Vessels, ways: &Ways) {
    let harbour = ways.harbour;
    let at = if let Some(wanted) = &close.aboard.wanted {
        // (of more than one the nearest to where the walk would begin)
        let away = |vessel: &&Vessel| vessel.at.translation.xz().distance_squared(close.floor.xz());
        let Some(vessel) = vessels.ships.iter().filter(|vessel| wanted.fits(vessel)).min_by(|a, b| away(a).total_cmp(&away(b))) else {
            if matches!(wanted, Boarding::Own(_)) && let Some(spot) = ashore(ways, harbour, close.floor) {
                close.aboard.wanted = None;
                (close.floor, close.arriving) = (spot, false);
                // (it looks over the water)
                close.yaw = std::f32::consts::FRAC_PI_2;
                close.note = Some((COMES, NOTE * 2.0));
            }
            return;
        };
        close.aboard.wanted = None;
        Some((vessel, landing(vessel, vessel.rail(vessel.at.transform_point(Vec3::Z)))))
    } else if close.arriving && harbour.is_none_or(|harbour| harbour.floor(close.floor.xz()).is_none()) {
        vessels.under(close.floor.xz(), 6.0).map(|vessel| (vessel, vessel.inside(close.floor)))
    } else {
        None
    };
    let Some((vessel, near)) = at else { return };
    close.aboard.stand(vessel, vessel.deck.nearest(near));
    close.arriving = false;
    (close.yaw, close.turned) = (to_the_bow(vessel), 0.0);
}

/// The ship at anchor that somebody on the pavement of the harbour looks at.
fn looked_at<'a>(vessels: &'a Vessels, harbour: &HarbourWalk, floor: Vec3, forward: Vec2) -> Option<&'a Vessel> {
    harbour.floor(floor.xz())?;
    let off = |vessel: &Vessel| {
        let to = vessel.at.translation.xz() - floor.xz();
        let far = to.length();
        let aside = forward.angle_to(to).abs() - (vessel.half_long() / far.max(1.0)).atan();
        (far < ROW && aside < 0.05).then_some(aside)
    };
    vessels
        .ships
        .iter()
        .filter(|vessel| vessel.still && vessel.plank.is_none())
        .filter_map(|vessel| Some((vessel, off(vessel)?)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(vessel, _)| vessel)
}

fn ashore(ways: &Ways, harbour: Option<&HarbourWalk>, from: Vec3) -> Option<Vec3> {
    // (the edge of the quay across from where the ship lies)
    let at = harbour.map_or(from.xz(), |harbour| harbour.quay + Vec2::new(4.6, (from.z - harbour.quay.y).clamp(-150.0, 130.0)));
    ways.free_near(at, 0.5)
}

/// One moment aboard, on the plank or in a boat. Gives where the eyes are, or nothing for somebody who walks on land.
/// Takes the key when it was meant for a ship.
pub(super) fn go(close: &mut CloseCamera, vessels: &Vessels, harbour: Option<&HarbourWalk>, ways: &Ways, wish: &mut Wish, own: impl Fn(u32) -> String, dt: f32) -> Option<Vec3> {
    let mut boat_lands = None;
    if let Some((boat, gone, landed)) = &mut close.aboard.boat {
        *gone += dt;
        wish.key = false;
        if *gone >= DARK && !*landed {
            *landed = true;
            boat_lands = Some(*boat);
        }
        if *gone >= DARK * 2.0 {
            close.aboard.boat = None;
        }
    }
    match boat_lands {
        Some(Boat::To(ship)) => {
            if let Some(vessel) = vessels.get(ship) {
                let deck = landing(vessel, vessel.rail(close.floor));
                close.aboard.stand(vessel, deck);
            }
        }
        Some(Boat::Ashore) => {
            close.aboard.on = None;
            close.floor = ashore(ways, harbour, close.floor).unwrap_or(close.floor);
        }
        None => {}
    }
    if let Some(mut crossing) = close.aboard.crossing.take() {
        wish.key = false;
        close.aboard.offer = None;
        let Some(vessel) = vessels.get(crossing.ship) else { return lost(close, ways, harbour) };
        // (who walks on goes faster)
        crossing.gone += if wish.fast { HASTE } else { PACE } * dt;
        let (at, there) = crossing.place(vessel);
        let moved = at.distance(close.floor);
        close.floor = at;
        close.eyes = at.y + EYES;
        close.gait += moved * 10.0;
        if !there {
            close.aboard.crossing = Some(crossing);
        } else if crossing.to_ship {
            close.aboard.stand(vessel, crossing.deck);
        }
        return Some(at + Vec3::Y * EYES);
    }
    let Some(mut spot) = close.aboard.on else {
        // on land: is there a ship to go to?
        let near = |vessel: &&Vessel| vessel.plank.is_some_and(|plank| plank.foot.distance(close.floor) < REACH);
        let at_plank = vessels.ships.iter().find(near);
        let row = harbour.filter(|_| at_plank.is_none() && !close.riding.near(close.floor.xz())).and_then(|harbour| looked_at(vessels, harbour, close.floor, wish.forward));
        close.aboard.offer = at_plank.map(|vessel| (Offer::Board, name(vessel, &own))).or_else(|| row.map(|vessel| (Offer::Row, name(vessel, &own))));
        if let Some(vessel) = at_plank {
            let onto = vessel.plank.is_some_and(|plank| {
                let over = (vessel.at.transform_point(plank.rail) - plank.foot).xz().normalize_or_zero();
                plank.foot.distance(close.floor) < ONTO && wish.go.dot(over) > 0.7
            });
            if onto || wish.key {
                wish.key = false;
                close.aboard.crossing = Crossing::over(vessel, close.floor, None, true);
            }
        } else if let Some(vessel) = row.filter(|_| wish.key) {
            wish.key = false;
            close.aboard.boat = Some((Boat::To(vessel.ship), 0.0, false));
        }
        return None;
    };
    let Some(vessel) = vessels.get(spot.ship) else { return lost(close, ways, harbour) };
    // The ship turns, and who stands on it turns along.
    let heading = vessel.heading();
    close.yaw += heading - spot.heading;
    spot.heading = heading;
    let go = (vessel.at.rotation.inverse() * wish.go.extend(0.0).xzy()).xz().normalize_or_zero();
    let before = spot.at;
    if go != Vec2::ZERO {
        spot.at = vessel.deck.step(spot.at, go * if wish.fast { HASTE } else { PACE } * dt);
    }
    let moved = spot.at.xz().distance(before.xz());
    close.gait += moved * 10.0;
    let bob = close.gait.sin() * (moved / dt.max(0.0001) * 0.012).min(0.05);
    close.aboard.eyes = close.aboard.eyes.lerp(spot.at.y + EYES, 1.0 - (-11.0 * dt).exp());
    close.aboard.on = Some(spot);
    close.floor = vessel.at.transform_point(spot.at);
    close.eyes = close.floor.y + EYES;
    close.aboard.offer = Some((if vessel.still { Offer::Ashore } else { Offer::Sail }, name(vessel, own)));
    let eyes = vessel.at.transform_point(spot.at.with_y(close.aboard.eyes + bob));
    // Off again: over the plank for who stands near it, else by boat.
    let plank = vessel.plank.map(|plank| (plank, landing(vessel, plank.rail)));
    let onto = plank.is_some_and(|(plank, deck)| spot.at.distance(deck) < ONTO && go.y * plank.rail.z.signum() > 0.7 && moved < 0.3 * PACE * dt);
    if !(onto || std::mem::take(&mut wish.key)) || close.aboard.boat.is_some() {
        return Some(eyes);
    }
    if !vessel.still {
        close.note = Some((UNDER_WAY, NOTE));
        return Some(eyes);
    }
    let shore = plank.filter(|(_, deck)| spot.at.distance(*deck) < REACH).and_then(|(plank, _)| ways.free_near(plank.foot.xz() + Vec2::X * 1.2, 0.4));
    if let Some(shore) = shore {
        close.aboard.crossing = Crossing::over(vessel, shore, Some(spot.at), false);
        close.aboard.on = None;
    } else {
        close.aboard.boat = Some((Boat::Ashore, 0.0, false));
    }
    Some(eyes)
}

/// The ship is not there any more.
fn lost(close: &mut CloseCamera, ways: &Ways, harbour: Option<&HarbourWalk>) -> Option<Vec3> {
    close.aboard.leave();
    close.floor = ashore(ways, harbour, close.floor).unwrap_or(close.floor);
    close.note = Some((GONE, NOTE * 2.0));
    None
}

/// The dark that comes over the screen while a boat is on its way.
#[derive(Component)]
pub(super) struct Veil;

pub(super) fn draw_veil(mut commands: Commands, close: Res<CloseCamera>, mut veil: Query<(Entity, &mut BackgroundColor), With<Veil>>) {
    let boat = if close.view == View::Walk { close.aboard.veil() } else { 0.0 };
    let dark = boat.max((close.dark / 0.5).clamp(0.0, 1.0));
    if let Some((entity, mut colour)) = veil.iter_mut().next() {
        if dark > 0.0 {
            colour.0 = Color::BLACK.with_alpha(dark);
        } else {
            commands.entity(entity).despawn();
        }
    } else if dark > 0.0 {
        commands.spawn((
            Veil,
            crate::camera::CameraModeUi,
            Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
            BackgroundColor(Color::BLACK.with_alpha(dark)),
            GlobalZIndex(90),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::{super::tests::village, *};

    const STEP: f32 = 1.0 / 60.0;

    fn moment(close: &mut CloseCamera, vessels: &Vessels, harbour: &HarbourWalk, ways: &Ways, go: Vec2, key: bool) -> bool {
        let mut wish = Wish { go, forward: Vec2::NEG_X, fast: false, key };
        super::go(close, vessels, Some(harbour), ways, &mut wish, |_| "Maria".into(), STEP).is_some()
    }

    #[test]
    fn one_goes_over_the_plank_sails_along_and_comes_ashore_again() {
        let (world, ground) = village();
        let mut obstacles = super::super::Obstacles::default();
        let harbour = HarbourWalk::for_test(Vec2::new(60.0, 0.0));
        let mut ways = Ways::new(&ground, vec![(0, &world)], None, &mut obstacles);
        ways.harbour = Some(&harbour);
        for kind in 0..5 {
            let mut vessels = Vessels::for_test(kind, harbour.quay, 84.0);
            let plank = vessels.ships[0].plank.expect("it lies at the quay");
            let mut close = CloseCamera { view: View::Walk, floor: plank.foot + Vec3::X * 1.5, ..default() };
            // near the plank the bar offers to go aboard, and to walk on takes one there
            moment(&mut close, &vessels, &harbour, &ways, Vec2::ZERO, false);
            assert!(matches!(close.aboard.offer, Some((Offer::Board, _))), "{kind}");
            moment(&mut close, &vessels, &harbour, &ways, Vec2::ZERO, true);
            let mut last = close.floor;
            for _ in 0..600 {
                moment(&mut close, &vessels, &harbour, &ways, Vec2::ZERO, false);
                assert!(close.floor.distance(last) < 0.1, "{kind}: from {last} to {}", close.floor);
                last = close.floor;
            }
            assert!(close.aboard.active() && matches!(close.aboard.offer, Some((Offer::Ashore, _))), "{kind}");
            // it sails, turns and rolls: who is on it stays on the same plank of the deck, and cannot leave
            let deck = close.on_deck().unwrap();
            for step in 0..600 {
                vessels.sail(Vec3::new(-0.1, 0.02 * (step as f32 * 0.1).sin(), 0.05), 0.002);
                moment(&mut close, &vessels, &harbour, &ways, Vec2::ZERO, step == 300);
            }
            assert_eq!(close.on_deck(), Some(deck), "{kind}");
            assert!(close.note.is_some_and(|(note, _)| note == UNDER_WAY), "{kind}");
            assert!((close.yaw - 1.2).abs() < 0.01, "{kind}: the view turns with the ship: {}", close.yaw);
            assert!(close.floor.distance(vessels.ships[0].at.translation) < 30.0);
            // back at the quay
            vessels = Vessels::for_test(kind, harbour.quay, 84.0);
            moment(&mut close, &vessels, &harbour, &ways, Vec2::ZERO, false);
            moment(&mut close, &vessels, &harbour, &ways, Vec2::ZERO, true);
            for _ in 0..600 {
                moment(&mut close, &vessels, &harbour, &ways, Vec2::ZERO, false);
            }
            assert!(!close.aboard.active() && close.aboard.crossing.is_none(), "{kind}");
            assert!(close.floor.x > harbour.quay.x - 2.6, "{kind}: on the quay, at {}", close.floor);
        }
    }

    #[test]
    fn a_boat_goes_to_a_ship_at_anchor_and_who_loses_the_ship_is_back_on_the_quay() {
        let (world, ground) = village();
        let mut obstacles = super::super::Obstacles::default();
        let harbour = HarbourWalk::for_test(Vec2::new(60.0, 0.0));
        let mut ways = Ways::new(&ground, vec![(0, &world)], None, &mut obstacles);
        ways.harbour = Some(&harbour);
        let mut vessels = Vessels::for_test(1, harbour.quay - Vec2::X * 64.0, 84.0);
        vessels.ships[0].plank = None;
        let mut close = CloseCamera { view: View::Walk, floor: Vec3::new(harbour.quay.x, 3.3, 84.0), ..default() };
        moment(&mut close, &vessels, &harbour, &ways, Vec2::ZERO, true);
        assert!(matches!(close.aboard.offer, Some((Offer::Row, _))));
        let mut darkest = 0.0_f32;
        for _ in 0..90 {
            moment(&mut close, &vessels, &harbour, &ways, Vec2::ZERO, false);
            darkest = darkest.max(close.aboard.veil());
        }
        assert!(close.aboard.active() && darkest > 0.99 && close.aboard.veil() == 0.0);
        vessels.ships.clear();
        moment(&mut close, &vessels, &harbour, &ways, Vec2::ZERO, false);
        assert!(!close.aboard.active() && close.floor.x > harbour.quay.x - 2.6);
        assert!(close.note.is_some_and(|(note, _)| note == GONE));
    }
}
