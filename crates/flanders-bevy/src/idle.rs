//! Leaves out steps that would change nothing.
//!
//! Bevy lays out every panel every frame, the closed ones too, and Avian steps its world every frame, also when nothing
//! in it can move. Together that is a fair part of a frame, for a result that is nearly always the one of the frame before.

use avian3d::prelude::{PhysicsSystems, RigidBody};
use bevy::{
    prelude::*,
    text::{EmSize, RemSize},
    ui::{
        ComputedStackIndex, ComputedUiRenderTargetInfo, ContentSize, FixedNode, IgnoreScroll,
        LayoutConfig, UiSystems,
    },
};

/// Frames that physics goes on after the last moving body is gone, to put everything away.
const TIDY: u32 = 30;

pub(crate) struct IdlePlugin;

impl Plugin for IdlePlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(PostUpdate, UiSystems::Layout.run_if(layout_changed))
            .configure_sets(PostUpdate, UiSystems::Stack.run_if(stack_changed));
        for set in [
            PhysicsSystems::First,
            PhysicsSystems::Prepare,
            PhysicsSystems::StepSimulation,
            PhysicsSystems::Writeback,
            PhysicsSystems::Last,
        ] {
            app.configure_sets(PostUpdate, set.run_if(resource_equals(Moving(true))));
        }
        app.init_resource::<Moving>()
            .add_systems(PostUpdate, anything_moving.before(PhysicsSystems::First));
    }
}

/// Everything that `ui_layout_system` reads. The systems themselves remember when they last ran, so what changed in
/// between is not lost on them.
pub(crate) type LayoutInput = Or<(
    Or<(
        Changed<Node>,
        Changed<EmSize>,
        Changed<ContentSize>,
        Changed<ComputedUiRenderTargetInfo>,
        Changed<UiTransform>,
        Changed<ScrollPosition>,
        Changed<Outline>,
    )>,
    Or<(
        Changed<LayoutConfig>,
        Changed<IgnoreScroll>,
        Added<FixedNode>,
        Changed<Children>,
        Changed<ChildOf>,
    )>,
)>;

fn layout_changed(
    changed: Query<(), (With<Node>, LayoutInput)>,
    rem: Res<RemSize>,
    mut nodes: RemovedComponents<Node>,
    mut children: RemovedComponents<Children>,
    mut parents: RemovedComponents<ChildOf>,
    mut outlines: RemovedComponents<Outline>,
    mut scrolls: RemovedComponents<ScrollPosition>,
    mut sticky: RemovedComponents<IgnoreScroll>,
    mut configs: RemovedComponents<LayoutConfig>,
    mut fixed: RemovedComponents<FixedNode>,
    all: Query<(), With<Node>>,
) -> bool {
    // Each of them is read to the end, or it would count again in the next frame.
    let mut removed = nodes.read().count() > 0;
    for kind in [
        children.read().collect::<Vec<_>>(),
        parents.read().collect(),
        outlines.read().collect(),
        scrolls.read().collect(),
        sticky.read().collect(),
        configs.read().collect(),
        fixed.read().collect(),
    ] {
        // Children come and go in the village too.
        removed |= kind.into_iter().any(|entity| all.contains(entity));
    }
    removed || rem.is_changed() || !changed.is_empty()
}

type StackInput = Or<(
    Added<Node>,
    Changed<ZIndex>,
    Changed<GlobalZIndex>,
    Changed<Children>,
    Changed<ChildOf>,
)>;

fn stack_changed(
    changed: Query<(), (With<ComputedStackIndex>, StackInput)>,
    mut nodes: RemovedComponents<ComputedStackIndex>,
    mut children: RemovedComponents<Children>,
    mut parents: RemovedComponents<ChildOf>,
    mut local: RemovedComponents<ZIndex>,
    mut global: RemovedComponents<GlobalZIndex>,
    all: Query<(), With<ComputedStackIndex>>,
) -> bool {
    let mut removed = nodes.read().count() > 0;
    for kind in [
        children.read().collect::<Vec<_>>(),
        parents.read().collect(),
        local.read().collect(),
        global.read().collect(),
    ] {
        removed |= kind.into_iter().any(|entity| all.contains(entity));
    }
    removed || !changed.is_empty()
}

/// Whether physics has anything to do.
#[derive(Resource, Default, PartialEq)]
struct Moving(bool);

fn anything_moving(bodies: Query<&RigidBody>, mut moving: ResMut<Moving>, mut quiet: Local<u32>) {
    *quiet = if bodies.iter().any(|body| !body.is_static()) {
        0
    } else {
        quiet.saturating_add(1)
    };
    moving.set_if_neq(Moving(*quiet < TIDY));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<RemSize>();
        app
    }

    fn ask(app: &mut App) -> (bool, bool) {
        let layout = app.world_mut().run_system_cached(layout_changed).unwrap();
        let stack = app.world_mut().run_system_cached(stack_changed).unwrap();
        app.world_mut().clear_trackers();
        (layout, stack)
    }

    #[test]
    fn the_interface_is_laid_out_only_after_a_change() {
        let mut app = app();
        let panel = app.world_mut().spawn(Node::default()).id();
        let label = app.world_mut().spawn((Node::default(), ChildOf(panel))).id();
        assert_eq!(ask(&mut app), (true, true));
        assert_eq!(ask(&mut app), (false, false));

        app.world_mut().get_mut::<Node>(label).unwrap().width = px(20);
        assert_eq!(ask(&mut app), (true, false));
        app.world_mut().entity_mut(label).insert(ZIndex(2));
        assert_eq!(ask(&mut app), (false, true));
        app.world_mut().entity_mut(label).remove::<ZIndex>();
        assert_eq!(ask(&mut app), (false, true));
        app.world_mut().get_mut::<ScrollPosition>(panel).unwrap().y = 5.0;
        assert_eq!(ask(&mut app), (true, false));
        app.world_mut().entity_mut(label).insert(Outline::default());
        assert_eq!(ask(&mut app), (true, false));
        app.world_mut().entity_mut(label).remove::<Outline>();
        assert_eq!(ask(&mut app), (true, false));
        app.world_mut().entity_mut(label).despawn();
        assert_eq!(ask(&mut app), (true, true));
        assert_eq!(ask(&mut app), (false, false));
    }

    #[test]
    fn what_happens_in_the_village_leaves_the_interface_alone() {
        let mut app = app();
        app.world_mut().spawn(Node::default());
        ask(&mut app);
        let house = app.world_mut().spawn(Transform::default()).id();
        let door = app.world_mut().spawn((Transform::default(), ChildOf(house))).id();
        assert_eq!(ask(&mut app), (false, false));
        app.world_mut().entity_mut(door).despawn();
        assert_eq!(ask(&mut app), (false, false));
    }

    #[test]
    fn physics_rests_a_little_after_the_last_moving_body() {
        let mut app = App::new();
        app.init_resource::<Moving>().add_systems(Update, anything_moving);
        let moving = |app: &mut App| {
            app.update();
            app.world().resource::<Moving>().0
        };
        app.world_mut().spawn(RigidBody::Static);
        for _ in 0..TIDY {
            moving(&mut app);
        }
        assert!(!moving(&mut app));
        let stone = app.world_mut().spawn(RigidBody::Dynamic).id();
        assert!(moving(&mut app));
        app.world_mut().entity_mut(stone).despawn();
        assert!(moving(&mut app));
        for _ in 0..TIDY {
            moving(&mut app);
        }
        assert!(!moving(&mut app));
    }
}
