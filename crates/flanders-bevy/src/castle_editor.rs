#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.

use std::{fs, io, path::PathBuf};

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    ui::FocusPolicy,
    window::WindowResizeConstraints,
};
use game_core::World;

const SIDE: usize = 440;
const EXTENT: f32 = 112.0;
const PANEL: Color = Color::srgb_u8(46, 37, 26);
const BUTTON: Color = Color::srgb_u8(67, 55, 39);
const INK: Color = Color::srgb_u8(238, 224, 193);
const FIELDS: [(&str, i32, i32); 8] = [
    ("Gate angle", 0, 359),
    ("Outer tower spacing", 4, 12),
    ("Inner tower spacing", 4, 12),
    ("Outer wall tier", 2, 3),
    ("Inner wall tier", 2, 3),
    ("Keep offset east", -12, 12),
    ("Keep offset south", -46, -34),
    ("Keep rotation", 0, 7),
];

type Layout = [i32; 9];

pub fn run(path: PathBuf) -> Result<(), String> {
    let shipped: Layout = World::royal_castle_layout()
        .try_into()
        .expect("castle layout schema");
    let layout = match fs::File::open(&path) {
        Ok(file) => {
            serde_json::from_reader(file).map_err(|error| format!("{}: {error}", path.display()))?
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => shipped,
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    let world = World::preview_royal_castle(crate::DEFAULT_SEED, &layout)
        .ok_or_else(|| format!("invalid Crown castle layout {}", path.display()))?;
    let result = App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Flanders · Crown castle editor".into(),
                resolution: (920, 600).into(),
                resize_constraints: WindowResizeConstraints {
                    min_width: 900.0,
                    min_height: 550.0,
                    ..default()
                },
                ..default()
            }),
            ..default()
        }))
        .add_plugins(crate::ui_fonts::UiFontsPlugin)
        .insert_resource(ClearColor(Color::srgb_u8(32, 27, 21)))
        .insert_resource(Draft {
            layout,
            shipped,
            path,
        })
        .insert_resource(InitialPreview(preview(&world)))
        .add_systems(Startup, layout_ui)
        .add_systems(Update, edit)
        .run();
    if result.is_success() {
        Ok(())
    } else {
        Err(format!("Crown castle editor exited with {result:?}"))
    }
}

#[derive(Resource)]
struct Draft {
    layout: Layout,
    shipped: Layout,
    path: PathBuf,
}

#[derive(Resource)]
struct InitialPreview(Vec<u8>);

#[derive(Clone, Copy, Component)]
enum Action {
    Adjust(usize, i32),
    Reset,
    Save,
}

#[derive(Component)]
struct FieldValue(usize);

#[derive(Component)]
struct Status;

#[derive(Component)]
struct Preview;

fn layout_ui(
    mut commands: Commands,
    draft: Res<Draft>,
    mut initial: ResMut<InitialPreview>,
    mut images: ResMut<Assets<Image>>,
    fonts: Res<crate::ui_fonts::UiFonts>,
) {
    commands.spawn(Camera2d);
    let image = images.add(Image::new(
        Extent3d {
            width: SIDE as u32,
            height: SIDE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        std::mem::take(&mut initial.0),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    ));
    commands.remove_resource::<InitialPreview>();
    commands.spawn(Node {
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        flex_wrap: FlexWrap::Wrap,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        padding: UiRect::all(Val::Px(14.0)),
        row_gap: Val::Px(14.0),
        column_gap: Val::Px(14.0),
        ..default()
    }).with_children(|root| {
        root.spawn((
            BackgroundColor(PANEL),
            Node {
                flex_direction: FlexDirection::Column,
                width: Val::Px(408.0),
                max_width: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(12.0)),
                row_gap: Val::Px(5.0),
                ..default()
            },
        )).with_children(|form| {
            form.spawn((Text::new("Crown castle editor"), TextFont::from_font_size(24.0).with_font(fonts.display.clone()), TextColor(INK)));
            form.spawn((Text::new("Gate angle starts east and increases towards south. Hold Shift to change it by 15 degrees."), TextFont::from_font_size(14.0), TextColor(INK)));
            for (index, (label, _, _)) in FIELDS.iter().enumerate() {
                form.spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(4.0),
                    ..default()
                }).with_children(|row| {
                    row.spawn((
                        Text::new(*label),
                        TextFont::from_font_size(15.0),
                        TextColor(INK),
                        Node { flex_grow: 1.0, ..default() },
                    ));
                    button(row, "-", Action::Adjust(index, -1));
                    row.spawn((
                        FieldValue(index),
                        Text::new(draft.layout[index + 1].to_string()),
                        TextFont::from_font_size(15.0),
                        TextColor(INK),
                        Node { width: Val::Px(42.0), ..default() },
                    ));
                    button(row, "+", Action::Adjust(index, 1));
                });
            }
            form.spawn(Node { column_gap: Val::Px(4.0), flex_wrap: FlexWrap::Wrap, ..default() })
                .with_children(|row| {
                    button(row, "Save layout", Action::Save);
                    button(row, "Reset to shipped layout", Action::Reset);
                });
            form.spawn((
                Status,
                Text::new(draft.path.display().to_string()),
                TextFont::from_font_size(14.0),
                TextColor(INK),
            ));
        });
        root.spawn((
            Preview,
            ImageNode::new(image),
            Node {
                width: Val::Px(SIDE as f32),
                height: Val::Px(SIDE as f32),
                max_width: Val::Percent(100.0),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BorderColor::all(Color::srgb_u8(122, 95, 55)),
            children![(
                Text::new("N"),
                TextColor(INK),
                TextFont::from_font_size(15.0),
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(3.0),
                    left: Val::Percent(49.0),
                    ..default()
                },
            )],
        ));
    });
}

fn button(parent: &mut ChildSpawnerCommands, label: &str, action: Action) {
    parent.spawn((
        action,
        Interaction::None,
        FocusPolicy::Block,
        BackgroundColor(BUTTON),
        Node {
            padding: UiRect::axes(Val::Px(9.0), Val::Px(4.0)),
            ..default()
        },
        children![(
            Text::new(label),
            TextFont::from_font_size(15.0),
            TextColor(INK)
        )],
    ));
}

fn edit(
    actions: Query<(&Action, &Interaction), Changed<Interaction>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut draft: ResMut<Draft>,
    mut values: Query<(&FieldValue, &mut Text), Without<Status>>,
    mut status: Single<&mut Text, With<Status>>,
    preview_image: Single<&ImageNode, With<Preview>>,
    mut images: ResMut<Assets<Image>>,
) {
    for (action, interaction) in &actions {
        if *interaction != Interaction::Pressed {
            continue;
        }
        let mut layout = draft.layout;
        match *action {
            Action::Save => {
                let bytes = format!(
                    "{}\n",
                    serde_json::to_string(&layout).expect("layout serializes")
                );
                status.0 = crate::storage::replace_snapshot(&draft.path, bytes.as_bytes())
                    .map(|()| format!("Saved {}", draft.path.display()))
                    .unwrap_or_else(|error| format!("{}: {error}", draft.path.display()));
                continue;
            }
            Action::Reset => layout = draft.shipped,
            Action::Adjust(index, direction) => {
                let (_, min, max) = FIELDS[index];
                let step =
                    if index == 0 && keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) {
                        15
                    } else {
                        1
                    };
                layout[index + 1] = (layout[index + 1] + direction * step).clamp(min, max);
            }
        }
        if layout == draft.layout {
            continue;
        }
        let Some(world) = World::preview_royal_castle(crate::DEFAULT_SEED, &layout) else {
            status.0 = "The game rejected this layout".into();
            continue;
        };
        if let Some(mut image) = images.get_mut(&preview_image.image) {
            image.data = Some(preview(&world));
        }
        draft.layout = layout;
        for (field, mut text) in &mut values {
            text.0 = layout[field.0 + 1].to_string();
        }
        status.0 = "Unsaved changes".into();
    }
}

fn preview(world: &World) -> Vec<u8> {
    let scale = SIDE as f32 / (2.0 * EXTENT);
    let mut image = Vec::with_capacity(SIDE * SIDE * 4);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let at =
                (Vec2::new(x as f32, y as f32) + Vec2::splat(0.5)) / scale - Vec2::splat(EXTENT);
            image.extend_from_slice(if at.length_squared() <= 94.0_f32.powi(2) {
                &[48, 61, 45, 255]
            } else {
                &[32, 36, 28, 255]
            });
        }
    }
    let origin = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
    for building in world.buildings_flat().chunks_exact(10) {
        let centre = Vec2::new(building[2], building[3]) - origin;
        if centre.length_squared() > 102.0_f32.powi(2) {
            continue;
        }
        let (half_size, round, colour) = match building[0] as u8 {
            2 if building[1] >= 3.0 => (Vec2::splat(3.8), true, [210, 200, 186, 255]),
            2 => (Vec2::splat(3.8), true, [172, 162, 147, 255]),
            3 => (Vec2::splat(3.2), true, [224, 203, 160, 255]),
            22 => (Vec2::new(4.0, 2.0), false, [189, 146, 113, 255]),
            26 => (Vec2::new(6.0, 5.0), false, [224, 164, 95, 255]),
            15 => (Vec2::new(16.0, 13.5), false, [136, 158, 131, 255]),
            _ => continue,
        };
        let rotation = Vec2::from_angle(building[4] * std::f32::consts::FRAC_PI_4);
        let centre = (centre + Vec2::splat(EXTENT)) * scale;
        let radius = half_size.length() * scale;
        let lo = (centre - Vec2::splat(radius))
            .floor()
            .as_ivec2()
            .max(IVec2::ZERO);
        let hi = (centre + Vec2::splat(radius))
            .ceil()
            .as_ivec2()
            .min(IVec2::splat(SIDE as i32 - 1));
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let point = (Vec2::new(x as f32, y as f32) + Vec2::splat(0.5) - centre) / scale;
                let filled = if round {
                    point.length_squared() <= half_size.x * half_size.x
                } else {
                    rotation.rotate(point).abs().cmple(half_size).all()
                };
                if filled {
                    let offset = (y as usize * SIDE + x as usize) * 4;
                    image[offset..offset + 4].copy_from_slice(&colour);
                }
            }
        }
    }
    image
}
