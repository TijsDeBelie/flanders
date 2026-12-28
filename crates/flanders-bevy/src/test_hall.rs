#![allow(deprecated)] // Interaction gives the hall controls their hit areas.

use bevy::{prelude::*, ui::FocusPolicy};
use serde::Deserialize;

use crate::{
    camera::{CameraModeUi, Orbit},
    ui_fonts::UiFonts,
};

const OMIT: &[u8] = &[24, 32, 33, 34, 37, 38, game_core::SITE];
const COLUMNS: usize = 7;
pub(crate) const FLOOR: f32 = 5.0;

#[derive(Deserialize)]
pub(crate) struct Family {
    pub(crate) id: u8,
    pub(crate) name: String,
    #[serde(rename = "maxTier")]
    pub(crate) max_tier: u8,
}

#[derive(Resource)]
pub(crate) struct TestHall {
    pub(crate) families: Vec<Family>,
    selected: usize,
}

impl TestHall {
    pub(crate) fn load() -> Result<Self, String> {
        let mut families = serde_json::from_str::<Vec<Family>>(&game_core::catalog())
            .map_err(|error| error.to_string())?;
        families.retain(|family| !OMIT.contains(&family.id));
        if families.is_empty() {
            return Err("The building catalogue is empty.".into());
        }
        Ok(Self {
            families,
            selected: 0,
        })
    }

    pub(crate) fn family_centre(index: usize) -> Vec2 {
        Vec2::new(
            (index % COLUMNS) as f32 * 67.0 - 201.0,
            (index / COLUMNS) as f32 * 52.0 - 156.0,
        )
    }

    pub(crate) fn tier_position(index: usize, tier: u8) -> Vec2 {
        Self::family_centre(index)
            + Vec2::new(
                (f32::from(tier % 2) - 0.5) * 21.0,
                (f32::from(tier / 2) - 0.5) * 19.0,
            )
    }
}

pub(crate) fn launch() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    std::process::Command::new(exe)
        .arg("--test-hall")
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not open the test hall ({error})."))
}

pub(crate) struct TestHallPlugin;

impl Plugin for TestHallPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, layout.run_if(resource_exists::<TestHall>))
            .add_systems(Update, controls.run_if(resource_exists::<TestHall>));
    }
}

#[derive(Component)]
struct Label;

#[derive(Component, Clone, Copy)]
enum Action {
    Previous,
    Next,
    Close,
}

fn layout(mut commands: Commands, fonts: Res<UiFonts>) {
    commands
        .spawn((
            CameraModeUi,
            GlobalZIndex(18),
            BackgroundColor(Color::srgba_u8(40, 31, 22, 248)),
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(14.0),
                left: Val::Px(14.0),
                padding: UiRect::all(Val::Px(12.0)),
                row_gap: Val::Px(7.0),
                flex_direction: FlexDirection::Column,
                ..default()
            },
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new("Building test hall"),
                TextFont::from_font_size(20.0).with_font(fonts.display.clone()),
            ));
            panel.spawn((Label, Text::new(""), TextFont::from_font_size(15.0)));
            panel
                .spawn(Node {
                    column_gap: Val::Px(6.0),
                    ..default()
                })
                .with_children(|row| {
                    for (action, label) in [
                        (Action::Previous, "Previous building"),
                        (Action::Next, "Next building"),
                        (Action::Close, "Close hall"),
                    ] {
                        row.spawn((
                            action,
                            Interaction::None,
                            FocusPolicy::Block,
                            BackgroundColor(Color::srgb_u8(104, 77, 41)),
                            Node {
                                padding: UiRect::axes(Val::Px(9.0), Val::Px(5.0)),
                                ..default()
                            },
                            children![(Text::new(label), TextFont::from_font_size(14.0))],
                        ));
                    }
                });
        });
}

fn controls(
    mut hall: ResMut<TestHall>,
    mut camera: Single<&mut Orbit, With<Camera3d>>,
    mut label: Single<&mut Text, With<Label>>,
    buttons: Query<(&Action, &Interaction), Changed<Interaction>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut exit: MessageWriter<AppExit>,
    mut displayed: Local<Option<usize>>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
        return;
    }
    for (action, interaction) in &buttons {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match action {
            Action::Previous => {
                hall.selected = (hall.selected + hall.families.len() - 1) % hall.families.len()
            }
            Action::Next => hall.selected = (hall.selected + 1) % hall.families.len(),
            Action::Close => {
                exit.write(AppExit::Success);
                return;
            }
        }
    }
    if *displayed != Some(hall.selected) {
        *displayed = Some(hall.selected);
        let at = TestHall::family_centre(hall.selected);
        camera.recenter(Vec3::new(at.x, FLOOR, at.y));
        let family = &hall.families[hall.selected];
        label.0 = format!(
            "{} · {} of {} · {} tier{}",
            family.name,
            hall.selected + 1,
            hall.families.len(),
            family.max_tier + 1,
            if family.max_tier == 0 { "" } else { "s" },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hall_uses_catalogue_tiers_at_distinct_positions() {
        let hall = TestHall::load().unwrap();
        let keep = hall.families.iter().find(|family| family.id == 0).unwrap();
        assert_eq!(keep.max_tier, 3);
        assert!(
            hall.families
                .iter()
                .all(|family| !OMIT.contains(&family.id))
        );
        let mut positions = std::collections::HashSet::new();
        for (index, family) in hall.families.iter().enumerate() {
            for tier in 0..=family.max_tier {
                let at = TestHall::tier_position(index, tier);
                assert!(positions.insert((at.x.to_bits(), at.y.to_bits())));
            }
        }
    }
}
