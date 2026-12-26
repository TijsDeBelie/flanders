//! Labels that go along with something in the picture: the name over a village, the words over a cart, the bars over
//! soldiers, the note beside the pointer. They move with every step of the camera, and through their `Node` each of
//! those steps would have the whole interface laid out again (a fifth of a frame). Here only the label is moved.

use bevy::{
    math::Affine2,
    prelude::*,
    ui::{UiGlobalTransform, UiSystems},
};

/// The middle of a label's foot.
pub(crate) const FOOT: Vec2 = Vec2::new(0.5, 1.0);

/// Where a label stands. It has no parent, and its `Node` says nothing about its place.
#[derive(Component, Clone, Copy, Default, PartialEq, Debug)]
pub(crate) struct Afloat {
    /// A point in the window, in the interface's own pixels.
    pub at: Vec2,
    /// Which point of the label is there, as a share of its size: zero is the corner at the top left.
    pub anchor: Vec2,
}

impl Afloat {
    /// With the middle of its foot at a point.
    pub(crate) fn over(at: Vec2) -> Self {
        Self { at, anchor: FOOT }
    }

    /// With its corner at a point.
    pub(crate) fn corner(at: Vec2) -> Self {
        Self { at, anchor: Vec2::ZERO }
    }
}

/// Turns something round its middle, with what is in it. A `UiTransform` that turns has everything laid out again too.
#[derive(Component, Clone, Copy, Default, PartialEq, Debug)]
pub(crate) struct Turned(pub Rot2);

pub(crate) struct AfloatPlugin;

impl Plugin for AfloatPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, (drift, turn).chain().after(UiSystems::Layout).before(UiSystems::PostLayout));
    }
}

/// Moves the labels to their places, on whole pixels so that the letters stay sharp. A new layout puts them back in the
/// corner of the window; they are taken from there again in the same frame.
pub(crate) fn drift(
    labels: Query<(Entity, &Afloat, &ComputedNode)>,
    mut places: Query<&mut UiGlobalTransform>,
    children: Query<&Children>,
) {
    for (label, afloat, node) in &labels {
        if node.is_empty() {
            continue;
        }
        let corner = (afloat.at / node.inverse_scale_factor() - afloat.anchor * node.size()).round();
        let Ok(place) = places.get(label) else {
            continue;
        };
        let shift = corner + node.size() * 0.5 - place.translation;
        if shift.abs().max_element() < 0.01 {
            continue;
        }
        for part in std::iter::once(label).chain(children.iter_descendants(label)) {
            if let Ok(mut place) = places.get_mut(part) {
                let mut moved = place.affine();
                moved.translation += shift;
                *place = moved.into();
            }
        }
    }
}

fn turn(turned: Query<(Entity, &Turned)>, mut places: Query<&mut UiGlobalTransform>, children: Query<&Children>) {
    for (entity, Turned(rotation)) in &turned {
        let Ok(old) = places.get(entity).map(|place| place.affine()) else {
            continue;
        };
        let new = Affine2::from_mat2_translation((*rotation).into(), old.translation);
        if new.abs_diff_eq(old, 1e-4) {
            continue;
        }
        let change = new * old.inverse();
        for part in std::iter::once(entity).chain(children.iter_descendants(entity)) {
            if let Ok(mut place) = places.get_mut(part) {
                *place = (change * place.affine()).into();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_turns_takes_its_parts_along_and_comes_back() {
        let mut app = App::new();
        app.add_systems(Update, turn);
        let bell = app.world_mut().spawn((Turned::default(), UiGlobalTransform::from_xy(20.0, 10.0))).id();
        let clapper = app.world_mut().spawn((UiGlobalTransform::from_xy(20.0, 16.0), ChildOf(bell))).id();
        let at = |app: &App, part| app.world().get::<UiGlobalTransform>(part).unwrap().translation;
        for (degrees, wanted) in [(90.0, Vec2::new(14.0, 10.0)), (0.0, Vec2::new(20.0, 16.0))] {
            app.world_mut().get_mut::<Turned>(bell).unwrap().0 = Rot2::degrees(degrees);
            app.update();
            assert_eq!(at(&app, bell), Vec2::new(20.0, 10.0));
            assert!(at(&app, clapper).distance(wanted) < 0.01, "{}", at(&app, clapper));
        }
    }

    #[test]
    fn a_label_takes_what_is_in_it_along() {
        let mut app = App::new();
        app.add_systems(Update, drift);
        let node = |width, height| ComputedNode {
            size: Vec2::new(width, height),
            inverse_scale_factor: 0.5,
            ..default()
        };
        // laid out in the corner of the window, at two pixels of the screen for one of the interface
        let label = app
            .world_mut()
            .spawn((Afloat::over(Vec2::new(100.0, 50.2)), node(40.0, 20.0), UiGlobalTransform::from_xy(20.0, 10.0)))
            .id();
        let name = app
            .world_mut()
            .spawn((node(10.0, 10.0), UiGlobalTransform::from_xy(15.0, 5.0), ChildOf(label)))
            .id();
        let at = |app: &App, part| app.world().get::<UiGlobalTransform>(part).unwrap().translation;
        app.update();
        assert_eq!((at(&app, label), at(&app, name)), (Vec2::new(200.0, 90.0), Vec2::new(195.0, 85.0)));
        *app.world_mut().get_mut::<Afloat>(label).unwrap() = Afloat::corner(Vec2::new(10.0, 10.0));
        app.update();
        assert_eq!((at(&app, label), at(&app, name)), (Vec2::new(40.0, 30.0), Vec2::new(35.0, 25.0)));
    }
}
