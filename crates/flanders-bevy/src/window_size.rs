//! Keeps the interface from being laid out in a window with no area.
//!
//! A minimised or not-yet-shown window reports a size of 0x0 for a frame or two. Percent-sized panels (`max_width: 94%`
//! with padding) then come out with a negative size, and bevy_ui panics resolving their rounded corners. This showed
//! up as an intermittent crash at start-up of the showcase panels, and it would hit a player who minimises the game.

use bevy::{prelude::*, window::PrimaryWindow};

pub(crate) struct WindowSizePlugin;

impl Plugin for WindowSizePlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            PostUpdate,
            bevy::ui::UiSystems::Layout.run_if(window_has_area),
        );
    }
}

fn window_has_area(windows: Query<&Window, With<PrimaryWindow>>) -> bool {
    windows
        .iter()
        .all(|window| window.physical_width() > 0 && window.physical_height() > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::window::WindowResolution;

    #[test]
    fn layout_waits_for_a_window_with_area() {
        let mut world = World::new();
        assert!(world.run_system_cached(window_has_area).unwrap());
        let window = world
            .spawn((
                Window {
                    resolution: WindowResolution::new(0, 0),
                    ..default()
                },
                PrimaryWindow,
            ))
            .id();
        assert!(!world.run_system_cached(window_has_area).unwrap());
        world.get_mut::<Window>(window).unwrap().resolution = WindowResolution::new(1600, 1000);
        assert!(world.run_system_cached(window_has_area).unwrap());
    }
}
