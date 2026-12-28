//! The ships that one can go aboard: where each of them is now, whether it lies still, and the plank from the quay to its rail.

use std::sync::Arc;

use bevy::prelude::*;

use super::{
    Guest, Harbour, SailingShip,
    decks::Deck,
    hulls::{self, Kind},
    port::{Berth, What},
};
use crate::great_harbour::{EDGE, HarbourWalk, QUAY};

/// A ship of the sea that somebody can walk about on.
pub(crate) struct Vessel {
    pub ship: Entity,
    kind: Kind,
    pub deck: Arc<Deck>,
    /// Where it is in the scene. Its bow is at +x.
    pub at: Transform,
    /// It lies at the quay or at anchor.
    pub still: bool,
    /// The number of its name when it is one of the village's own.
    pub own: Option<u32>,
    /// The plank from the quay to its rail.
    pub plank: Option<Laid>,
}

/// Where a plank lies: its foot on the quay (in the scene) and its end on the rail (in the ship's axes).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Laid {
    pub foot: Vec3,
    pub rail: Vec3,
}

impl Vessel {
    /// What kind of ship it is, in a word.
    pub(crate) fn name(&self) -> &'static str {
        crate::session::voyages::HULL_NAMES[(0..5).find(|&k| Kind::of(k) == Some(self.kind)).unwrap_or(0) as usize]
    }

    /// Which way its bow points, as an angle round the vertical.
    pub(crate) fn heading(&self) -> f32 {
        let bow = self.at.rotation * Vec3::X;
        bow.x.atan2(bow.z)
    }

    /// Where the plank lies on its rail, on the side of this place, in the ship's axes.
    pub(crate) fn rail(&self, from: Vec3) -> Vec3 {
        let side = if self.inside(from).z < 0.0 { -1.0 } else { 1.0 };
        hulls::rail(self.kind) * Vec3::new(1.0, 1.0, side)
    }

    /// A place of the scene in the ship's axes.
    pub(crate) fn inside(&self, at: Vec3) -> Vec3 {
        self.at.compute_affine().inverse().transform_point3(at)
    }

    pub(crate) fn half_long(&self) -> f32 {
        hulls::half_long(self.kind)
    }
}

/// All ships of the sea that are there now, as they lie in this frame.
#[derive(Resource, Default)]
pub(crate) struct Vessels {
    pub ships: Vec<Vessel>,
    pub(super) decks: Vec<(Kind, Arc<Deck>)>,
}

impl Vessels {
    pub(crate) fn get(&self, ship: Entity) -> Option<&Vessel> {
        self.ships.iter().find(|vessel| vessel.ship == ship)
    }

    /// The ship that lies or sails here, if there is one within `reach` of its side.
    pub(crate) fn under(&self, at: Vec2, reach: f32) -> Option<&Vessel> {
        let far = |vessel: &Vessel| {
            let near = vessel.inside(at.extend(vessel.at.translation.y).xzy());
            let side = hulls::half_beam(vessel.kind);
            Vec2::new(near.x.abs() - vessel.half_long(), near.z.abs() - side).max(Vec2::ZERO).length()
        };
        let nearest = self.ships.iter().min_by(|a, b| far(a).total_cmp(&far(b)))?;
        (far(nearest) <= reach).then_some(nearest)
    }
}

/// The longest plank there is.
const LONGEST: f32 = 7.5;

impl Vessel {
    /// The plank from the edge of this quay, if it lies there.
    fn plank_from(&self, quay: Vec2) -> Option<Laid> {
        let shore = Vec3::new(quay.x + EDGE + 0.7, QUAY + 0.09, self.at.translation.z);
        let rail = self.rail(shore);
        let end = self.at.transform_point(rail);
        let foot = shore.with_z(end.z);
        // (it lies along the quay, and near enough)
        let near = end.x < foot.x && foot.x - end.x < LONGEST && (self.at.rotation * Vec3::X).x.abs() < 0.3;
        near.then_some(Laid { foot, rail })
    }
}

/// Where all of them are, after they have moved.
pub(super) fn muster(
    mut vessels: ResMut<Vessels>,
    harbour: Option<Res<HarbourWalk>>,
    sailing: Query<(Entity, &Transform, &SailingShip)>,
    berths: Query<(Entity, &Transform, &Berth)>,
    guests: Query<(Entity, &Transform, &Guest)>,
) {
    let Vessels { ships, decks } = &mut *vessels;
    ships.clear();
    let mut add = |ship: Entity, kind: Kind, at: &Transform, still: bool, own: Option<u32>| {
        if let Some((_, deck)) = decks.iter().find(|(of, _)| *of == kind) {
            let mut vessel = Vessel { ship, kind, deck: deck.clone(), at: *at, still, own, plank: None };
            vessel.plank = harbour.as_ref().filter(|_| still).and_then(|harbour| vessel.plank_from(harbour.quay));
            ships.push(vessel);
        }
    };
    for (ship, at, sailing) in &sailing {
        if let Some(kind) = sailing.voyage.kind {
            add(ship, kind, at, sailing.in_port, None);
        }
    }
    for (ship, at, berth) in &berths {
        if let What::Ship(kind) = berth.what {
            add(ship, kind, at, true, None);
        }
    }
    for (ship, at, guest) in &guests {
        add(ship, guest.kind, at, guest.moves.is_none(), (guest.id < super::FOREIGN_SHIPS).then_some(guest.id));
    }
}

/// A plank from the quay to the ship that lies there.
#[derive(Component)]
pub(super) struct Plank;

/// Shows a plank for every ship that lies at the quay.
pub(super) fn lay_planks(mut commands: Commands, vessels: Res<Vessels>, harbour: Option<Res<Harbour>>, mut planks: Query<(&mut Transform, &mut Visibility), With<Plank>>) {
    let Some(harbour) = harbour else { return };
    let mut there = vessels.ships.iter().filter_map(|vessel| {
        let Laid { foot, rail } = vessel.plank?;
        let rail = vessel.at.transform_point(rail) + Vec3::Y * 0.09;
        // (it rests on the rail and sticks out a little over it)
        let way = (rail - foot).normalize();
        let (from, to) = (foot - way * 0.3, rail + way * 0.35);
        Some(Transform::from_translation(from.midpoint(to)).with_rotation(Quat::from_rotation_arc(Vec3::NEG_X, way)).with_scale(Vec3::new(from.distance(to), 1.0, 1.0)))
    });
    for (mut transform, mut visibility) in &mut planks {
        let place = there.next();
        visibility.set_if_neq(if place.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        if let Some(place) = place {
            transform.set_if_neq(place);
        }
    }
    for place in there {
        commands.spawn((Plank, Mesh3d(harbour.shapes.plank.clone()), MeshMaterial3d(harbour.shapes.wood.clone()), place, Visibility::Inherited));
    }
}

#[cfg(test)]
impl Vessels {
    /// One ship of this kind that lies at a quay.
    pub(crate) fn for_test(kind: u8, quay: Vec2, n: f32) -> Self {
        let kind = Kind::of(kind).unwrap();
        let at = Transform::from_xyz(quay.x - 3.3 - hulls::half_beam(kind), 0.0, quay.y + n).with_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2));
        let mut vessel = Vessel { ship: Entity::PLACEHOLDER, kind, deck: Arc::new(Deck::of(kind)), at, still: true, own: None, plank: None };
        vessel.plank = vessel.plank_from(quay);
        Self { ships: vec![vessel], decks: Vec::new() }
    }

    /// It goes this far and turns this much.
    pub(crate) fn sail(&mut self, by: Vec3, turn: f32) {
        let vessel = &mut self.ships[0];
        (vessel.still, vessel.plank) = (false, None);
        vessel.at.translation += by;
        vessel.at.rotate_y(turn);
    }
}
