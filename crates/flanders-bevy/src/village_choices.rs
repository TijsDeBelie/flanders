use bevy::{prelude::*, ui::FocusPolicy};
use serde::Deserialize;

use super::{Action, ConstructionMenu, RESOURCES, bell::Bell};
use crate::{
    news::{News, Tone},
    session::Session,
    terms::{Said, said},
    ui_fonts::UiFonts,
};

const MAX_OPTIONS: u8 = 5;
const LETTER: Color = Color::srgb_u8(249, 241, 219);
const INK: Color = Color::srgb_u8(42, 29, 16);
const BUTTON: Color = Color::srgb_u8(228, 213, 176);

pub(super) fn button_color(interaction: Interaction) -> Color {
    if interaction == Interaction::None {
        BUTTON
    } else {
        Color::srgb_u8(246, 237, 214)
    }
}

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
    /// A focus area's name and what it does (data.ts `FOCI`).
    pub(super) fn focus(&self, id: usize) -> Option<(&str, &str)> {
        self.foci
            .get(id)
            .map(|focus| (focus.name.as_str(), focus.effect.as_str()))
    }

    pub(super) fn load() -> Self {
        serde_json::from_str(include_str!("../texts/village-decisions.json"))
            .expect("valid shared village decisions")
    }
}

#[derive(Component, Default)]
pub(super) struct DecisionPanel {
    pub(super) kind: Option<u8>,
    pub(super) notice: &'static str,
}

#[derive(Component)]
pub(super) enum DecisionText {
    Title,
    Body,
}

#[derive(Component)]
pub(super) struct DecisionOption(u8);

#[derive(Component)]
pub(super) struct OptionLabel;

/// What the village asks, as a letter at the top of the sheet under the bell.
pub(super) fn layout(sheet: &mut ChildSpawnerCommands, fonts: &UiFonts) {
    sheet
        .spawn((
            DecisionPanel::default(),
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(LETTER),
            BorderColor::all(Color::srgb_u8(162, 116, 42)),
            Node {
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(Val::Px(11.0), Val::Px(9.0)),
                row_gap: Val::Px(5.0),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|panel| {
            panel.spawn((
                DecisionText::Title,
                said("", TextFont::from_font_size(17.0).with_font(fonts.display.clone()), INK),
            ));
            panel.spawn((
                DecisionText::Body,
                said("", TextFont::from_font_size(14.5).with_font(fonts.roman.clone()), INK),
            ));
            for option in 0..MAX_OPTIONS {
                panel.spawn((
                    DecisionOption(option),
                    Action::Choose(option),
                    Interaction::None,
                    FocusPolicy::Block,
                    crate::audio::ClickSound,
                    BackgroundColor(BUTTON),
                    Node {
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        ..default()
                    },
                    children![(
                        OptionLabel,
                        Text::new(""),
                        TextFont::from_font_size(14.5).with_font(fonts.roman.clone()),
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
    definitions: Res<Definitions>,
    panel: Option<Single<(&mut DecisionPanel, &mut Node)>>,
    mut text: Query<(&DecisionText, &mut Said)>,
    mut options: Query<(&DecisionOption, &Children, &mut Node), Without<DecisionPanel>>,
    mut labels: Query<&mut Text, With<OptionLabel>>,
    mut previous: Local<Option<ViewState>>,
    mut bell: ResMut<Bell>,
    mut news: Option<ResMut<News>>,
    mut told: Local<Option<(u8, bool)>>,
) {
    let (Some(session), Some(panel)) = (session, panel) else {
        return;
    };
    let (mut decision, mut node) = panel.into_inner();
    let obscured = menu.is_open();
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
    // A line says that there is a question, and once more on its last day; the bell keeps it.
    let asked = kind.map(|kind| (kind, waiting[2] == 0));
    if asked != *told {
        bell.asks(asked.is_some());
        if let (Some((kind, last)), Some(news)) = (asked, news.as_mut())
            && let Some(definition) = definitions.choices.get(usize::from(kind))
        {
            let (words, tone) = if last {
                ("the last day to decide.", Tone::Bad)
            } else {
                ("your people await your word.", Tone::Info)
            };
            news.notice(format!("{}: {words}", definition.title), tone);
        }
        *told = asked;
    }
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
    // (how many strangers, how much grain, and what the man with the cart has)
    let about = world.choice_about().to_string();
    let good = RESOURCES.get(usize::from(world.fence_offer().0)).copied().unwrap_or("goods");
    let counted = |text: &str| text.replace("{n}", &about).replace("{good}", good);
    for (part, mut text) in &mut text {
        text.text = match part {
            DecisionText::Title => definition.title.clone(),
            DecisionText::Body => format!("{}\n{due}", counted(&definition.story)),
        };
        if matches!(part, DecisionText::Body) && !decision.notice.is_empty() {
            text.text.push('\n');
            text.text.push_str(decision.notice);
        }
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
            definition.options.get(index).map(|option| counted(option))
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
