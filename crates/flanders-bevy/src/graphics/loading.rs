use bevy::{
    asset::{embedded_asset, load_embedded_asset},
    prelude::*,
    ui::{BackgroundGradient, ColorStop, LinearGradient},
    window::PrimaryWindow,
};

use super::{Quality, QualityTransition, Switch};
use crate::{
    pbr_textures::PhotoSets,
    renderer_options::{Group, RendererOptions},
    scene::Graphics,
    ui_fonts::UiFonts,
};

const NIGHT: Color = Color::srgb(0.055, 0.050, 0.037);
const GOLD: Color = Color::srgb(0.77, 0.55, 0.25);
const CREAM: Color = Color::srgb(0.97, 0.92, 0.82);
const MUTED: Color = Color::srgb(0.79, 0.74, 0.64);

#[derive(Resource)]
pub(super) struct Backdrop(Handle<Image>);

#[derive(Component)]
pub(super) struct Cover;

#[derive(Component)]
pub(super) struct Fill;

#[derive(Component)]
pub(super) struct Glint;

#[derive(Component)]
pub(super) struct Detail;

pub(super) fn register(app: &mut App) {
    embedded_asset!(app, "loading-cover.jpg");
    app.add_systems(Startup, preload);
}

fn preload(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(Backdrop(load_embedded_asset!(
        assets.as_ref(),
        "loading-cover.jpg"
    )));
}

pub(super) fn spawn(
    commands: &mut Commands,
    fonts: &UiFonts,
    backdrop: &Backdrop,
    target: Quality,
) -> Entity {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::End,
                flex_direction: FlexDirection::Column,
                overflow: Overflow::clip(),
                ..default()
            },
            bevy::ui::FocusPolicy::Block,
            BackgroundColor(NIGHT),
            GlobalZIndex(110),
        ))
        .with_children(|screen| {
            screen.spawn((
                Cover,
                ImageNode::new(backdrop.0.clone()),
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
            ));
            screen.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundGradient(vec![
                    LinearGradient::to_top(vec![
                        ColorStop::new(NIGHT, Val::Percent(0.0)),
                        ColorStop::new(Color::srgba(0.055, 0.050, 0.037, 0.91), Val::Percent(24.0)),
                        ColorStop::new(Color::srgba(0.055, 0.050, 0.037, 0.27), Val::Percent(58.0)),
                        ColorStop::new(
                            Color::srgba(0.055, 0.050, 0.037, 0.10),
                            Val::Percent(100.0),
                        ),
                    ])
                    .into(),
                ]),
            ));
            screen
                .spawn(Node {
                    width: Val::Px(530.0),
                    max_width: Val::Percent(86.0),
                    margin: UiRect::bottom(Val::Percent(7.5)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(10.0),
                    ..default()
                })
                .with_children(|panel| {
                    panel.spawn((
                        Text::new("Preparing your village"),
                        TextFont::from_font_size(37.0).with_font(fonts.display.clone()),
                        TextColor(CREAM),
                        TextLayout::justify(Justify::Center),
                    ));
                    panel
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            justify_content: JustifyContent::SpaceBetween,
                            column_gap: Val::Px(12.0),
                            margin: UiRect::top(Val::Px(5.0)),
                            ..default()
                        })
                        .with_children(|labels| {
                            labels.spawn((
                                Text::new(format!("{} graphics", target.name())),
                                TextFont::from_font_size(17.0),
                                TextColor(CREAM),
                            ));
                            labels.spawn((
                                Detail,
                                Text::new("Starting the switch"),
                                TextFont::from_font_size(17.0),
                                TextColor(MUTED),
                            ));
                        });
                    panel
                        .spawn((
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Px(8.0),
                                border: UiRect::all(Val::Px(1.0)),
                                border_radius: BorderRadius::all(Val::Px(4.0)),
                                overflow: Overflow::clip(),
                                ..default()
                            },
                            BorderColor::all(Color::srgba(0.83, 0.75, 0.57, 0.36)),
                            BackgroundColor(Color::srgba(0.83, 0.75, 0.57, 0.14)),
                        ))
                        .with_children(|track| {
                            track
                                .spawn((
                                    Fill,
                                    Node {
                                        width: Val::Percent(5.0),
                                        height: Val::Percent(100.0),
                                        overflow: Overflow::clip(),
                                        ..default()
                                    },
                                    BackgroundColor(GOLD),
                                ))
                                .with_children(|fill| {
                                    fill.spawn((
                                        Glint,
                                        Node {
                                            position_type: PositionType::Absolute,
                                            width: Val::Percent(43.0),
                                            height: Val::Percent(100.0),
                                            ..default()
                                        },
                                        BackgroundGradient(vec![
                                            LinearGradient::to_right(vec![
                                                ColorStop::new(Color::NONE, Val::Percent(0.0)),
                                                ColorStop::new(
                                                    Color::srgba(1.0, 0.90, 0.68, 0.75),
                                                    Val::Percent(50.0),
                                                ),
                                                ColorStop::new(Color::NONE, Val::Percent(100.0)),
                                            ])
                                            .into(),
                                        ]),
                                    ));
                                });
                        });
                });
        })
        .id()
}

pub(super) fn paint(
    transition: Res<QualityTransition>,
    time: Res<Time<Real>>,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<RendererOptions>,
    photos: Res<PhotoSets>,
    native: Option<Res<crate::scene::PendingNativeBuildings>>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    mut cover: Query<&mut Node, (With<Cover>, Without<Fill>, Without<Glint>)>,
    mut fill: Query<&mut Node, (With<Fill>, Without<Cover>, Without<Glint>)>,
    mut glint: Query<&mut Node, (With<Glint>, Without<Cover>, Without<Fill>)>,
    mut detail: Query<&mut Text, With<Detail>>,
) {
    let (Ok(mut fill), Ok(mut glint), Ok(mut detail)) =
        (fill.single_mut(), glint.single_mut(), detail.single_mut())
    else {
        return;
    };
    let (wanted, message) = match transition.0.as_ref() {
        Some(Switch::Covered(..)) => (12.0, "Starting the switch"),
        Some(Switch::Applying(..)) => {
            let textures = options.resolve(*quality, &graphics, Group::Textures);
            let fraction = photos.fraction_prepared(textures);
            if native.is_some() {
                (24.0 + 43.0 * fraction, "Loading village models")
            } else if fraction < 1.0 {
                (24.0 + 67.0 * fraction, "Preparing terrain and materials")
            } else {
                (93.0, "Applying lighting and shadows")
            }
        }
        Some(Switch::Settled(..)) => (100.0, "Ready to return"),
        _ => return,
    };
    if let (Ok(mut cover), Some(window)) = (cover.single_mut(), window) {
        let aspect = (window.width() / window.height().max(1.0)).max(0.1);
        let width = (16.0 / 9.0 / aspect).max(1.0) * 100.0;
        let height = (aspect / (16.0 / 9.0)).max(1.0) * 100.0;
        cover.width = Val::Percent(width);
        cover.height = Val::Percent(height);
        cover.left = Val::Percent((100.0 - width) * 0.5);
        cover.top = Val::Percent((100.0 - height) * 0.5);
    }
    let previous = match fill.width {
        Val::Percent(value) => value,
        _ => 0.0,
    };
    let ease = 1.0 - (-time.delta_secs() * 6.0).exp();
    fill.width = Val::Percent(if wanted >= 100.0 {
        100.0
    } else {
        previous + (wanted - previous).max(0.0) * ease
    });
    glint.left = Val::Percent(-45.0 + time.elapsed_secs().rem_euclid(1.8) * (150.0 / 1.8));
    if detail.0 != message {
        detail.0 = message.to_owned();
    }
}
