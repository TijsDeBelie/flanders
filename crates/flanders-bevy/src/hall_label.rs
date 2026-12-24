//! The title over the town hall, as the browser's `.lbl.hall`: your name and how grand the hall has grown, shown once the
//! camera has drawn back a little.

use bevy::prelude::*;

use crate::camera::OnScreen as _;
use crate::{
    camera::Orbit, scene::WorldScene, session::Session, settings::Prefs, title::clean_name, ui_fonts::UiFonts,
};

#[derive(Component)]
struct HallLabel;

#[derive(Component)]
struct HallName;

#[derive(Component)]
struct HallTier;

pub(crate) struct HallLabelPlugin;

impl Plugin for HallLabelPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, layout).add_systems(Update, hall_label);
    }
}

fn layout(mut commands: Commands, fonts: Res<UiFonts>) {
    // The title over the town hall: under every panel, as the browser's labels.
    commands
        .spawn((
            HallLabel,
            GlobalZIndex(-1),
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|label| {
            label.spawn((
                HallName,
                Text::new(""),
                TextFont::from_font_size(14.0).with_font(fonts.roman.clone()),
                TextColor(Color::WHITE),
                TextShadow {
                    offset: Vec2::new(0.0, 1.5),
                    color: Color::srgba(0.0, 0.0, 0.0, 0.85),
                },
            ));
            label.spawn((
                HallTier,
                Text::new(""),
                TextFont::from_font_size(11.0),
                TextColor(Color::WHITE),
                TextShadow {
                    offset: Vec2::new(0.0, 1.0),
                    color: Color::srgba(0.0, 0.0, 0.0, 0.85),
                },
            ));
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn hall_label(
    session: Option<NonSend<Session>>,
    prefs: Res<Prefs>,
    scene: Res<WorldScene>,
    ui_scale: Res<UiScale>,
    orbit: Single<&Orbit>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    label: Single<(Entity, &mut Node, &mut Visibility, &ComputedNode), With<HallLabel>>,
    mut name: Single<&mut Text, (With<HallName>, Without<HallTier>)>,
    mut tier: Single<&mut Text, (With<HallTier>, Without<HallName>)>,
    (mut commands, atlas, mut icon): (
        Commands,
        Option<Res<crate::construction::ledger::IconAtlas>>,
        Local<bool>,
    ),
) {
    let (entity, mut node, mut visibility, computed) = label.into_inner();
    // The town hall's own icon heads the label (the atlas is made with the ledger).
    if !*icon && let Some(atlas) = atlas {
        *icon = true;
        let badge = commands
            .spawn(crate::construction::icon_node(&atlas.0, 15, 22.0))
            .id();
        commands.entity(entity).insert_children(0, &[badge]);
    }
    let hall = session
        .as_ref()
        .filter(|session| session.is_village())
        .and_then(|session| {
            session
                .world()
                .buildings_flat()
                .chunks_exact(10)
                .find(|building| building[0] as u8 == 15)
                .map(|building| (Vec2::new(building[2], building[3]), building[1] as u8))
        });
    let (camera, transform) = camera.into_inner();
    let placed = hall
        .filter(|_| orbit.distance() > 28.0)
        .and_then(|(at, level)| {
            let ground = scene.ground();
            let local = at - ground.origin();
            let y = ground.height(local).unwrap_or(0.0) + 7.0 + f32::from(level) * 3.5;
            camera
                .on_screen(transform, Vec3::new(local.x, y, local.y))
                .map(|screen| (screen / ui_scale.0, level))
        });
    let Some((screen, level)) = placed else {
        if *visibility != Visibility::Hidden {
            *visibility = Visibility::Hidden;
        }
        return;
    };
    if *visibility != Visibility::Inherited {
        *visibility = Visibility::Inherited;
    }
    let words = clean_name(&prefs.name);
    if name.0 != words {
        name.0 = words;
    }
    let grade = crate::village_report::tier_name(15, level).to_uppercase();
    if tier.0 != grade {
        tier.0 = grade;
    }
    // Centred over the hall, standing on the point (its size is known from the last frame).
    let size = computed.size() * computed.inverse_scale_factor();
    let left = Val::Px(screen.x - size.x * 0.5);
    let top = Val::Px(screen.y - size.y);
    if node.left != left {
        node.left = left;
    }
    if node.top != top {
        node.top = top;
    }
}
