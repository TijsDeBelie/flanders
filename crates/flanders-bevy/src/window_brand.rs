use bevy::{ecs::system::NonSendMarker, prelude::*, window::PrimaryWindow, winit::WINIT_WINDOWS};

pub(crate) const TITLE: &str = "Flanders";

// Set the desktop icon from the same artwork used for the Windows executable.
pub(crate) fn apply_icon(
    _main_thread: NonSendMarker,
    window: Single<Entity, With<PrimaryWindow>>,
    mut applied: Local<bool>,
) {
    if *applied {
        return;
    }
    const SIDE: u32 = 64;
    let pixels = include_bytes!("../assets/flanders-icon.rgba");
    WINIT_WINDOWS.with_borrow(|windows| {
        if let Some(window) = windows.get_window(*window) {
            let icon = winit::window::Icon::from_rgba(pixels.to_vec(), SIDE, SIDE)
                .expect("the shipped window icon is 64 × 64 RGBA");
            window.set_window_icon(Some(icon));
            *applied = true;
        }
    });
}
