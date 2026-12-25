//! The game's own yes/no question, as the browser's `#confirm` sheet: a title, a line of
//! text, Cancel and one gold main action. Esc, Cancel and a click beside the sheet mean no;
//! Enter means yes. While it is open nothing under it takes the pointer or the keyboard.
#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.

use bevy::{prelude::*, ui::FocusPolicy};

use crate::{
    session::{BuildingKey, Session},
    ui_fonts::UiFonts,
};

const PAPER: Color = Color::srgb_u8(239, 228, 200);
const PAPER_2: Color = Color::srgb_u8(228, 213, 176);
const PAPER_HOVER: Color = Color::srgb_u8(246, 237, 214);
const INK: Color = Color::srgb_u8(56, 40, 26);
const GOLD: Color = Color::srgb_u8(217, 181, 106);
const GOLD_HOVER: Color = Color::srgb_u8(236, 200, 122);
const GOLD_EDGE: Color = Color::srgb_u8(109, 77, 24);

/// What a yes does.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Then {
    /// Pull down this building (checked again on yes: the village may have changed meanwhile).
    Demolish(BuildingKey, bool),
    /// Clear the village and build the showcase village (a testing tool).
    Showcase,
    ModelVillage,
    BuildingLineup,
    /// Pull the whole village down and start again on the same ground.
    Restart,
    /// Bring back the village the last restart kept.
    RestoreArchive,
}

pub(crate) struct Question {
    pub title: String,
    pub text: String,
    pub yes: &'static str,
    pub no: &'static str,
    pub then: Then,
}

impl Question {
    /// Whether the whole village is to be pulled down for a new one on the same ground.
    pub(crate) fn restart(session: &Session) -> Self {
        let lost = session
            .restart_losses()
            .iter()
            .map(|line| format!("• {line}"))
            .collect::<Vec<_>>()
            .join("\n");
        Self {
            title: "Start the village again".into(),
            text: format!(
                "This pulls down your whole village and begins again from nothing, on the same ground, as if you had just arrived.\n\nWhat you lose\n{lost}\n\nWhat stays\n• Your name, your flag and the place of your village on the map.\n• Your settings (sound, graphics, controls).\n• A copy of this village, kept beside your save: you can bring it back once from the settings."
            ),
            yes: "Pull it all down",
            no: "Keep my village",
            then: Then::Restart,
        }
    }
}

/// The keys of whatever is modal (this question, the start screen) are read first: nothing
/// behind them sees a key they took.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ModalInput;

#[derive(Resource, Default)]
pub(crate) struct Confirm {
    open: Option<Question>,
    shown: bool,
    /// The page of an ending (ending.rs) lies over the game, which then leaves the pointer and the
    /// keys alone as it does under a question.
    covered: bool,
}

impl Confirm {
    pub(crate) fn ask(&mut self, question: Question) {
        self.open = Some(question);
        self.shown = false;
    }

    /// Something modal is up: a question, or the page of an ending.
    pub(crate) fn is_open(&self) -> bool {
        self.asks() || self.covered
    }

    /// A question waits for its answer.
    pub(crate) fn asks(&self) -> bool {
        self.open.is_some()
    }

    pub(crate) fn cover(&mut self, covered: bool) {
        self.covered = covered;
    }
}

#[derive(Component)]
struct Backdrop;

#[derive(Component, Clone, Copy, PartialEq)]
enum Part {
    Title,
    Text,
    Yes,
    No,
}

#[derive(Component, Clone, Copy, PartialEq)]
enum Answer {
    Yes,
    No,
}

pub struct ConfirmPlugin;

impl Plugin for ConfirmPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Confirm>()
            .add_systems(Startup, layout)
            // Before everything else reads the keys, so Esc and Enter answer only the question.
            .configure_sets(
                PreUpdate,
                ModalInput
                    .after(bevy::input::InputSystems)
                    .before(crate::help::HelpInput)
                    .before(crate::construction::ConstructionInput),
            )
            .add_systems(PreUpdate, (keys, show).chain().in_set(ModalInput))
            .add_systems(Update, buttons);
    }
}

fn layout(mut commands: Commands, fonts: Res<UiFonts>) {
    commands
        .spawn((
            Backdrop,
            Answer::No,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
            GlobalZIndex(60),
            Node {
                position_type: PositionType::Absolute,
                left: Val::ZERO,
                right: Val::ZERO,
                top: Val::ZERO,
                bottom: Val::ZERO,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|screen| {
            screen
                .spawn((
                    Interaction::None,
                    FocusPolicy::Block,
                    BackgroundColor(PAPER),
                    BorderColor::all(Color::srgba_u8(0, 0, 0, 64)),
                    Node {
                        width: Val::Px(460.0),
                        max_width: Val::Percent(92.0),
                        padding: UiRect::all(Val::Px(20.0)),
                        row_gap: Val::Px(12.0),
                        flex_direction: FlexDirection::Column,
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        ..default()
                    },
                ))
                .with_children(|sheet| {
                    sheet.spawn((
                        Part::Title,
                        Text::new(""),
                        TextFont::from_font_size(26.0).with_font(fonts.display.clone()),
                        TextColor(INK),
                    ));
                    sheet.spawn((
                        Part::Text,
                        Text::new(""),
                        TextFont::from_font_size(16.0),
                        TextColor(INK),
                        Node {
                            margin: UiRect::bottom(Val::Px(4.0)),
                            ..default()
                        },
                    ));
                    sheet
                        .spawn(Node {
                            column_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|row| {
                            for (part, answer, background, edge, text) in [
                                (Part::No, Answer::No, PAPER_2, INK, INK),
                                (
                                    Part::Yes,
                                    Answer::Yes,
                                    GOLD,
                                    GOLD_EDGE,
                                    Color::srgb_u8(29, 21, 13),
                                ),
                            ] {
                                row.spawn((
                                    answer,
                                    Interaction::None,
                                    FocusPolicy::Block,
                                    BackgroundColor(background),
                                    BorderColor::all(edge),
                                    Node {
                                        flex_grow: 1.0,
                                        flex_basis: Val::ZERO,
                                        justify_content: JustifyContent::Center,
                                        padding: UiRect::axes(Val::Px(14.0), Val::Px(7.0)),
                                        border: UiRect::all(Val::Px(1.0)),
                                        border_radius: BorderRadius::all(Val::Px(3.0)),
                                        ..default()
                                    },
                                ))
                                .with_child((
                                    part,
                                    Text::new(""),
                                    TextFont::from_font_size(16.0).with_font(fonts.roman.clone()),
                                    TextColor(text),
                                ));
                            }
                        });
                });
        });
}

fn keys(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut confirm: ResMut<Confirm>,
    mut session: Option<NonSendMut<Session>>,
    mut start: ResMut<crate::construction::StartPanel>,
) {
    if !confirm.asks() {
        return;
    }
    let yes = keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter);
    let no = keys.just_pressed(KeyCode::Escape);
    // The question has the keyboard: nothing behind it sees these keys.
    keys.reset_all();
    if yes {
        answer(
            &mut confirm,
            session.as_deref_mut(),
            &mut start,
            Answer::Yes,
        );
    } else if no {
        answer(&mut confirm, session.as_deref_mut(), &mut start, Answer::No);
    }
}

fn answer(
    confirm: &mut Confirm,
    session: Option<&mut Session>,
    start: &mut crate::construction::StartPanel,
    answer: Answer,
) {
    let Some(question) = confirm.open.take() else {
        return;
    };
    let Some(session) = session else {
        return;
    };
    if answer == Answer::No {
        return;
    }
    match question.then {
        Then::Demolish(key, site) => session.demolish_building(key, site),
        Then::Showcase => *start = crate::construction::StartPanel::showcase(),
        Then::ModelVillage => *start = crate::construction::StartPanel::model_village(),
        Then::BuildingLineup => *start = crate::construction::StartPanel::building_lineup(),
        Then::Restart => {
            if let Err(why) = session.restart_village() {
                session.tell(why, crate::news::Tone::Bad);
            }
        }
        Then::RestoreArchive => {
            if let Err(why) = session.restore_restart_archive() {
                session.tell(why, crate::news::Tone::Bad);
            }
        }
    }
}

fn buttons(
    mut confirm: ResMut<Confirm>,
    mut session: Option<NonSendMut<Session>>,
    mut start: ResMut<crate::construction::StartPanel>,
    mut answers: Query<
        (&Answer, &Interaction, &mut BackgroundColor, Has<Backdrop>),
        Changed<Interaction>,
    >,
) {
    let mut chosen = None;
    for (choice, interaction, mut background, backdrop) in &mut answers {
        if *interaction == Interaction::Pressed {
            chosen = Some(*choice);
        }
        if backdrop {
            continue;
        }
        let hover = *interaction != Interaction::None;
        background.0 = match (choice, hover) {
            (Answer::Yes, false) => GOLD,
            (Answer::Yes, true) => GOLD_HOVER,
            (Answer::No, false) => PAPER_2,
            (Answer::No, true) => PAPER_HOVER,
        };
    }
    if let Some(choice) = chosen {
        answer(&mut confirm, session.as_deref_mut(), &mut start, choice);
    }
}

fn show(
    mut confirm: ResMut<Confirm>,
    mut backdrop: Single<&mut Node, With<Backdrop>>,
    mut texts: Query<(&Part, &mut Text)>,
) {
    let open = confirm.asks();
    let display = if open { Display::Flex } else { Display::None };
    if backdrop.display != display {
        backdrop.display = display;
    }
    if confirm.shown || !open {
        confirm.shown = open && confirm.shown;
        return;
    }
    confirm.shown = true;
    let Some(question) = confirm.open.as_ref() else {
        return;
    };
    for (part, mut text) in &mut texts {
        text.0 = match part {
            Part::Title => question.title.clone(),
            Part::Text => question.text.clone(),
            Part::Yes => question.yes.into(),
            Part::No => question.no.into(),
        };
    }
}
