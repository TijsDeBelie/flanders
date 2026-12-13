//! Gentle guidance for new players (web/src/goals.ts): a checklist that ticks itself off from what the village has. The next few goals show at
//! the top right; O hides or shows them.

use bevy::prelude::*;

use crate::session::Session;

/// What the village has, for the goals.
pub(crate) struct Counts {
    kinds: Vec<u32>,
    pop: u32,
    hall: u32,
    army: u32,
    pacts: u32,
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
            kinds,
            pop: world.population(),
            hall: buildings.get(1).map_or(0, |t| *t as u32),
            army: world.army().iter().sum(),
            pacts,
        }
    }

    fn n(&self, kind: usize) -> u32 {
        self.kinds.get(kind).copied().unwrap_or(0)
    }
}

type Goal = (&'static str, &'static str, fn(&Counts) -> bool);

pub(crate) const GOALS: [Goal; 17] = [
    (
        "Build a farm",
        "Your people need grain: food first, then homes",
        |c| c.n(1) >= 1,
    ),
    ("Build 2 houses", "Press B and choose a house", |c| {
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
];

#[derive(Resource)]
struct GoalsShown(bool);

#[derive(Component)]
struct GoalsText;

pub struct GoalsPlugin;

impl Plugin for GoalsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(GoalsShown(true))
            .add_systems(Startup, layout)
            .add_systems(Update, update);
    }
}

fn layout(mut commands: Commands) {
    commands.spawn((
        GoalsText,
        Text::new(""),
        TextFont::from_font_size(14.0),
        TextColor(Color::srgb_u8(243, 233, 205)),
        BackgroundColor(Color::srgba(0.16, 0.12, 0.08, 0.72)),
        ZIndex(1),
        Node {
            position_type: PositionType::Absolute,
            // Top left under the bar, as in the browser; the ledger has the right side.
            left: Val::Px(14.0),
            top: Val::Px(108.0),
            max_width: Val::Px(262.0),
            padding: UiRect::axes(Val::Px(10.0), Val::Px(7.0)),
            display: Display::None,
            ..default()
        },
    ));
}

fn update(
    keys: Res<ButtonInput<KeyCode>>,
    mut shown: ResMut<GoalsShown>,
    session: Option<NonSend<Session>>,
    text: Option<Single<(&mut Text, &mut Node), With<GoalsText>>>,
    mut previous: Local<Option<(u64, bool)>>,
) {
    if keys.just_pressed(KeyCode::KeyO) {
        shown.0 = !shown.0;
    }
    let (Some(session), Some(text)) = (session, text) else {
        return;
    };
    let state = (session.revision(), shown.0);
    if *previous == Some(state) {
        return;
    }
    *previous = Some(state);
    let (mut text, mut node) = text.into_inner();
    let counts = Counts::of(session.world());
    let done = GOALS.iter().filter(|(_, _, ok)| ok(&counts)).count();
    let next: Vec<String> = GOALS
        .iter()
        .filter(|(_, _, ok)| !ok(&counts))
        .take(3)
        .map(|(goal, detail, _)| {
            if detail.is_empty() {
                format!("- {goal}")
            } else {
                format!("- {goal}\n   {detail}")
            }
        })
        .collect();
    if !shown.0 || next.is_empty() || !matches!(session.kind(), crate::session::WorldKind::Village)
    {
        node.display = Display::None;
        return;
    }
    node.display = Display::Flex;
    text.0 = format!(
        "Goals {done}/{} (O hides)\n{}",
        GOALS.len(),
        next.join("\n")
    );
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
    }
}
