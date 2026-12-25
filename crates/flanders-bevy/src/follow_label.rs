//! The name over the villager whom the camera follows (the browser's `#follow-marker`).

use bevy::prelude::*;

use crate::{camera::OnScreen as _, ui_fonts::UiFonts, villagers::Roster};

#[derive(Component)]
struct FollowLabel;

pub(crate) struct FollowLabelPlugin;

impl Plugin for FollowLabelPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, layout).add_systems(
            PostUpdate,
            place
                .after(bevy::transform::TransformSystems::Propagate)
                .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
        );
    }
}

fn layout(mut commands: Commands, fonts: Res<UiFonts>) {
    commands.spawn((
        FollowLabel,
        GlobalZIndex(-1),
        Visibility::Hidden,
        Text::new(""),
        TextFont::from_font_size(12.0).with_font(fonts.roman.clone()),
        TextColor(Color::srgb_u8(255, 229, 172)),
        TextLayout::no_wrap(),
        Node {
            position_type: PositionType::Absolute,
            padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        },
        BackgroundColor(Color::srgba_u8(41, 32, 21, 232)),
    ));
}

fn place(
    roster: Res<Roster>,
    close: Res<crate::close_camera::CloseCamera>,
    ui_scale: Res<UiScale>,
    camera: Option<Single<(&Camera, &GlobalTransform), With<Camera3d>>>,
    label: Single<
        (&mut UiTransform, &mut Text, &mut Visibility, &ComputedNode),
        With<FollowLabel>,
    >,
) {
    let (mut pose, mut text, mut visibility, computed) = label.into_inner();
    let spot = camera
        .filter(|_| !close.active())
        .zip(roster.follow_view())
        .zip(roster.following())
        .and_then(|((camera, (at, _)), name)| {
            let (camera, view) = camera.into_inner();
            Some((camera.on_screen(view, at + Vec3::Y * 2.1)? / ui_scale.0, name))
        });
    let Some((spot, name)) = spot else {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    if text.0 != name {
        text.0 = name.into();
    }
    // Moved as a picture, not laid out again: it goes along with every step.
    let size = computed.size() * computed.inverse_scale_factor();
    pose.set_if_neq(UiTransform::from_translation(Val2::px(
        spot.x - size.x * 0.5,
        spot.y - size.y,
    )));
    visibility.set_if_neq(Visibility::Inherited);
}
