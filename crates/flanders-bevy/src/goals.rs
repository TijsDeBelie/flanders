#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! Gentle guidance for new players (web/src/goals.ts): a checklist that ticks itself off from what the village has. The next few goals show at
//! the top left; O or a click on the header folds them.

use bevy::{prelude::*, ui::FocusPolicy};

use crate::{session::Session, ui_fonts::UiFonts};

/// What the village has, for the goals.
pub(crate) struct Counts {
    kinds: Vec<u32>,
    pub(crate) pop: u32,
    pub(crate) hall: u32,
    pub(crate) army: u32,
    pacts: u32,
    /// Bandit camps and lairs near the village, and how many of them are cleared.
    camps: Vec<u32>,
    peace: bool,
    king: bool,
}

impl Counts {
    pub(crate) fn of(world: &game_core::World) -> Self {
        let buildings = world.buildings_flat();
        let mut kinds = vec![0; 64];
        for b in buildings.chunks_exact(10) {
            if let Some(n) = kinds.get_mut(b[0] as usize) {
                *n += 1;
            }
        }
        let pacts = world
            .relations_flat()
            .chunks_exact(4)
            .filter(|r| r[3] != 0 || r[2] == 1)
            .count() as u32;
        Self {
            camps: world.raider_camps_cleared(),
            peace: world.raiders_broken(),
            king: world.crown_is_king(),
            kinds,
            pop: world.population(),
            hall: buildings.get(1).map_or(0, |t| *t as u32),
            army: world.army().iter().sum(),
            pacts,
        }
    }

    pub(crate) fn n(&self, kind: usize) -> u32 {
        self.kinds.get(kind).copied().unwrap_or(0)
    }
}

type Goal = (&'static str, &'static str, fn(&Counts) -> bool);

/// The goals that a village has outgrown, by the rank of its hall: whoever lives in a keep needs
/// no woodcutter to learn from.
const OUTGROWN: [(u32, usize); 2] = [(1, 7), (2, 12)];

/// Whether the goal is met, or has been passed by.
fn settled(index: usize, counts: &Counts) -> bool {
    GOALS[index].2(counts) || OUTGROWN.iter().any(|&(hall, first)| counts.hall >= hall && index < first)
}

/// The first goals of a village, and after them the two ways to win (ending.rs), so that a grown
/// village has something to reach for.
pub(crate) const GOALS: [Goal; 19] = [
    (
        "Build a farm",
        "Your people need grain: food first, then homes",
        |c| c.n(1) >= 1,
    ),
    ("Build 2 houses", "Press 1 and click the ground", |c| {
        c.n(0) >= 2
    }),
    (
        "Build a second farm",
        "More people eat more: a farm feeds about one house",
        |c| c.n(1) >= 2,
    ),
    ("Build a woodcutter near a forest", "", |c| c.n(4) >= 1),
    ("Build a sawmill for planks", "", |c| c.n(5) >= 1),
    (
        "Open a quarry at a stone outcrop",
        "Press V to find deposits",
        |c| c.n(6) >= 1,
    ),
    ("Build a hunter's lodge", "Venison feeds more people", |c| {
        c.n(18) >= 1
    }),
    ("Reach 20 villagers", "", |c| c.pop >= 20),
    (
        "Dig clay and fire bricks",
        "Clay pit + charcoal burner + brickworks",
        |c| c.n(7) >= 1 && c.n(8) >= 1,
    ),
    ("Dig an iron mine", "You need tools to build it", |c| {
        c.n(9) >= 1
    }),
    ("Raise a watchtower and a well", "", |c| {
        c.n(3) >= 1 && c.n(16) >= 1
    }),
    ("Upgrade the town hall to a manor", "", |c| c.hall >= 1),
    ("Build a barracks and train soldiers", "", |c| {
        c.n(19) >= 1 && c.army >= 5
    }),
    ("Build a mint and make gold", "", |c| c.n(14) >= 1),
    ("Upgrade the town hall to a keep", "", |c| c.hall >= 2),
    (
        "Make a pact with a neighbour",
        "Press P: send an envoy, then offer a trade pact",
        |c| c.pacts >= 1,
    ),
    ("Raise your castle", "", |c| c.hall >= 3),
    (
        "Win the crown of the realm",
        "Realm (G), The royal siege: march on the royal city, ring by ring",
        |c| c.king,
    ),
    (CAMPS, "", |c| c.peace),
];

/// A goal that counts along.
const CAMPS: &str = "Break the raiders";

fn camps_line(camps: &[u32]) -> String {
    let [all, cleared] = camps[..] else { return String::new() };
    format!("Clear the bandit camps and lairs near your village, all at one time: {cleared} of {all}")
}

/// Whether the goal list is folded up under its header (O, or a click on the header).
#[derive(Resource)]
struct GoalsShown(bool);

#[derive(Component)]
pub(crate) struct GoalsCard;
#[derive(Component)]
struct GoalsHeader;
#[derive(Component)]
struct GoalsCount;
#[derive(Component)]
struct GoalsChevron;
#[derive(Component)]
struct GoalsList;

pub struct GoalsPlugin;

impl Plugin for GoalsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(GoalsShown(true))
            .add_systems(Startup, layout)
            .add_systems(Update, update);
    }
}

const GOLD_SOFT: Color = Color::srgb_u8(217, 181, 106);
const PAPER: Color = Color::srgb_u8(239, 228, 200);
const MUTED: Color = Color::srgb_u8(185, 169, 130);

/// The browser's goals card (style.css `#goals`): a dark card at the top left with a header that
/// folds it, and the next goals each with a box and a line of advice.
fn layout(mut commands: Commands, fonts: Res<UiFonts>) {
    commands
        .spawn((
            GoalsCard,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(Color::srgba_u8(29, 22, 15, 224)),
            BorderColor::all(Color::srgb_u8(107, 85, 54)),
            ZIndex(1),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(14.0),
                top: Val::Px(108.0),
                width: Val::Px(262.0),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                flex_direction: FlexDirection::Column,
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|card| {
            card.spawn((
                GoalsHeader,
                Interaction::None,
                crate::audio::ClickSound,
                Node {
                    align_items: AlignItems::Baseline,
                    column_gap: Val::Px(8.0),
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                    ..default()
                },
            ))
            .with_children(|header| {
                header.spawn((
                    Text::new("Goals"),
                    TextFont::from_font_size(15.0).with_font(fonts.display.clone()),
                    TextColor(GOLD_SOFT),
                ));
                header.spawn((
                    GoalsCount,
                    Text::new(""),
                    TextFont::from_font_size(12.0),
                    TextColor(MUTED),
                    Node {
                        flex_grow: 1.0,
                        ..default()
                    },
                ));
                header.spawn((
                    GoalsChevron,
                    Text::new("▾"),
                    TextFont::from_font_size(14.0).with_font(fonts.symbols.clone()),
                    TextColor(GOLD_SOFT),
                ));
            });
            card.spawn((
                GoalsList,
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(7.0),
                    padding: UiRect::new(Val::Px(10.0), Val::Px(10.0), Val::Px(2.0), Val::Px(10.0)),
                    ..default()
                },
            ));
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update(
    mut commands: Commands,
    keys: Res<crate::key_bindings::StrategyKeys>,
    mut shown: ResMut<GoalsShown>,
    session: Option<NonSend<Session>>,
    header: Query<&Interaction, (Changed<Interaction>, With<GoalsHeader>)>,
    mut card: Query<&mut Node, (With<GoalsCard>, Without<GoalsList>)>,
    mut list: Query<(Entity, &mut Node), (With<GoalsList>, Without<GoalsCard>)>,
    mut count: Query<&mut Text, (With<GoalsCount>, Without<GoalsChevron>)>,
    mut chevron: Query<&mut Text, (With<GoalsChevron>, Without<GoalsCount>)>,
    battle: Res<crate::battle_controls::BattleControls>,
    prefs: Res<crate::settings::Prefs>,
    guide: Res<crate::construction::tutorial::Guide>,
    mut previous: Local<Option<(u64, bool, bool)>>,
) {
    if keys.just_pressed(KeyCode::KeyO) || header.iter().any(|i| *i == Interaction::Pressed) {
        shown.0 = !shown.0;
    }
    let Some(session) = session else { return };
    // The battle view takes this corner of the screen, and so does the guide for new players.
    let covered = battle.screen_open() && session.world().battle_active()
        || guide.is_open()
        || matches!(prefs.guide, crate::construction::tutorial::Progress::Step(_));
    let state = (session.revision(), shown.0, covered);
    if *previous == Some(state) {
        return;
    }
    *previous = Some(state);
    let counts = Counts::of(session.world());
    let done = (0..GOALS.len()).filter(|&index| settled(index, &counts)).count();
    let next: Vec<_> = (0..GOALS.len())
        .filter(|&index| !settled(index, &counts))
        .map(|index| &GOALS[index])
        .take(3)
        .collect();
    let visible = !covered && !next.is_empty() && matches!(session.kind(), crate::session::WorldKind::Village);
    for mut node in &mut card {
        node.display = if visible {
            Display::Flex
        } else {
            Display::None
        };
    }
    if !visible {
        return;
    }
    for mut text in &mut count {
        text.0 = format!("{done}/{}", GOALS.len());
    }
    for mut text in &mut chevron {
        text.0 = if shown.0 { "▾" } else { "▸" }.into();
    }
    let Ok((list, mut node)) = list.single_mut() else {
        return;
    };
    node.display = if shown.0 {
        Display::Flex
    } else {
        Display::None
    };
    commands
        .entity(list)
        .despawn_children()
        .with_children(|list| {
            for (goal, detail, _) in next {
                list.spawn(Node {
                    column_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        Node {
                            width: Val::Px(13.0),
                            height: Val::Px(13.0),
                            margin: UiRect::top(Val::Px(3.0)),
                            flex_shrink: 0.0,
                            border: UiRect::all(Val::Px(1.5)),
                            border_radius: BorderRadius::all(Val::Px(2.0)),
                            ..default()
                        },
                        BorderColor::all(GOLD_SOFT),
                    ));
                    row.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        ..default()
                    })
                    .with_children(|words| {
                        words.spawn((
                            Text::new(*goal),
                            TextFont::from_font_size(14.0),
                            TextColor(PAPER),
                        ));
                        let detail = if *goal == CAMPS { camps_line(&counts.camps) } else { (*detail).into() };
                        if !detail.is_empty() {
                            words.spawn((
                                Text::new(detail),
                                TextFont::from_font_size(12.0),
                                TextColor(MUTED),
                            ));
                        }
                    });
                });
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_village_starts_at_the_first_goal() {
        let world = game_core::World::new(1337, 0, 0);
        let counts = Counts::of(&world);
        assert!(!GOALS[0].2(&counts));
        assert!(GOALS.iter().any(|(_, _, ok)| !ok(&counts)));
        assert!(!counts.king && !counts.peace);
        // A castle is past its first woodcutter, but may still want soldiers.
        let castle = Counts { hall: 3, ..counts };
        let open: Vec<_> = (0..GOALS.len()).filter(|&index| !settled(index, &castle)).map(|index| GOALS[index].0).collect();
        assert_eq!(open[0], "Build a barracks and train soldiers");
        assert!(!open.contains(&"Build a woodcutter near a forest"));
        assert_eq!(
            camps_line(&[5, 4]),
            "Clear the bandit camps and lairs near your village, all at one time: 4 of 5"
        );
    }
}
