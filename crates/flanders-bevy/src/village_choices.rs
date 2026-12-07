use bevy::{prelude::*, ui::FocusPolicy};
use serde::Deserialize;

use super::{Action, BUTTON, ConstructionMenu, INK, PANEL, RESOURCES};
use crate::{help::HelpState, session::Session};

const MAX_OPTIONS: u8 = 5;

#[derive(Resource, Deserialize)]
pub(super) struct Definitions {
    choices: Vec<Choice>,
    foci: Vec<Focus>,
}

#[derive(Deserialize)]
struct Choice {
    title: String,
    story: String,
    options: Vec<String>,
}

#[derive(Deserialize)]
struct Focus {
    name: String,
    effect: String,
}

impl Definitions {
    pub(super) fn load() -> Self {
        serde_json::from_str(include_str!("../../../web/src/village-decisions.json"))
            .expect("valid shared village decisions")
    }
}

#[derive(Component, Default)]
pub(super) struct DecisionPanel {
    pub(super) kind: Option<u8>,
    pub(super) notice: &'static str,
}

#[derive(Component)]
pub(super) struct DecisionText;

#[derive(Component)]
pub(super) struct DecisionOption(u8);

#[derive(Component)]
pub(super) struct OptionLabel;

pub(super) fn layout(commands: &mut Commands) {
    commands
        .spawn((
            DecisionPanel::default(),
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(PANEL),
            ZIndex(2),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(18.0),
                top: Val::Px(60.0),
                width: Val::Px(490.0),
                max_width: Val::Percent(88.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(10.0)),
                row_gap: Val::Px(5.0),
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|panel| {
            panel.spawn((
                DecisionText,
                Text::new(""),
                TextFont::from_font_size(15.0),
                TextColor(INK),
            ));
            for option in 0..MAX_OPTIONS {
                panel.spawn((
                    DecisionOption(option),
                    Action::Choose(option),
                    Interaction::None,
                    FocusPolicy::Block,
                    BackgroundColor(BUTTON),
                    Node {
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                        ..default()
                    },
                    children![(
                        OptionLabel,
                        Text::new(""),
                        TextFont::from_font_size(14.0),
                        TextColor(INK)
                    )],
                ));
            }
        });
}

type ViewState = (u64, bool, &'static str);

pub(super) fn update(
    session: Option<NonSend<Session>>,
    menu: Res<ConstructionMenu>,
    help: Res<HelpState>,
    definitions: Res<Definitions>,
    panel: Option<Single<(&mut DecisionPanel, &mut Node)>>,
    title: Option<Single<&mut Text, (With<DecisionText>, Without<OptionLabel>)>>,
    mut options: Query<(&DecisionOption, &Children, &mut Node), Without<DecisionPanel>>,
    mut labels: Query<&mut Text, With<OptionLabel>>,
    mut previous: Local<Option<ViewState>>,
) {
    let (Some(session), Some(panel), Some(mut title)) = (session, panel, title) else {
        return;
    };
    let (mut decision, mut node) = panel.into_inner();
    let obscured = menu.is_open() || help.is_open();
    let world = session.world();
    let revision = session.revision();
    if *previous == Some((revision, obscured, decision.notice)) {
        return;
    }
    let waiting = world.choice_flat();
    let kind = waiting.first().map(|kind| *kind as u8).filter(|kind| {
        // Royal demands are answered in the Crown chapter after it opens.
        !(game_core::CH_TRIBUTE..=game_core::CH_PROGRESS).contains(kind)
    });
    if decision.kind != kind {
        decision.kind = kind;
        decision.notice = "";
    }
    *previous = Some((revision, obscured, decision.notice));
    let Some((kind, definition)) = kind
        .and_then(|kind| {
            definitions
                .choices
                .get(usize::from(kind))
                .map(|definition| (kind, definition))
        })
        .filter(|_| !obscured)
    else {
        node.display = Display::None;
        return;
    };
    node.display = Display::Flex;
    let due = match waiting[2] {
        0 => "Decide today".into(),
        1 => "1 day to decide".into(),
        days => format!("{days} days to decide"),
    };
    title.0 = format!("{}\n{}\n{due}", definition.title, definition.story);
    if !decision.notice.is_empty() {
        title.0.push('\n');
        title.0.push_str(decision.notice);
    }
    let offered = if kind == game_core::CH_FOCUS {
        world.focus_offer()
    } else {
        Vec::new()
    };
    for (option, children, mut option_node) in &mut options {
        let index = usize::from(option.0);
        let label = if kind == game_core::CH_FOCUS {
            if let Some(focus) = offered
                .get(index)
                .and_then(|id| definitions.foci.get(usize::from(*id)))
            {
                let cost = world.choice_cost(option.0);
                let price = cost
                    .chunks_exact(2)
                    .filter_map(|line| {
                        RESOURCES
                            .get(line[0] as usize)
                            .map(|name| format!("{} {name}", line[1]))
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                Some(format!("{} ({price})\n{}", focus.name, focus.effect))
            } else {
                (index == offered.len()).then(|| "None of them".to_owned())
            }
        } else {
            definition.options.get(index).cloned()
        };
        option_node.display = if let Some(label) = label {
            if let Some(mut text) = children
                .first()
                .and_then(|entity| labels.get_mut(*entity).ok())
            {
                text.0 = label;
            }
            Display::Flex
        } else {
            Display::None
        };
    }
}
