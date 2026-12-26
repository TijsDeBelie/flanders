//! Talking to the other players in a room.
//!
//! Enter opens a line to type in, Enter sends it and Esc closes it. What somebody says stays over the map for a
//! while; with the line open the last ones are all there. Alone in a room of one, or outside a room, there is nothing.
#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.

use std::collections::VecDeque;

use bevy::{
    input::{ButtonState, keyboard::{Key, KeyboardInput}},
    prelude::*,
    ui::FocusPolicy,
};

use crate::together::Together;

/// The longest line, in characters.
pub(crate) const LONGEST: usize = 200;
const KEPT: usize = 60;
/// How many lines are shown: while playing, and while typing.
const FEW: usize = 5;
const MANY: usize = 12;
/// Seconds a line stays while playing.
const STAYS: f64 = 14.0;
/// Nobody gets to say more than this many lines in this many seconds.
const BURST: usize = 6;
const BURST_IN: f64 = 6.0;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    /// Empty for something the game says.
    pub name: String,
    pub text: String,
    /// Which player it is, for the colour of the name; 0 is ourselves.
    pub who: usize,
    at: f64,
}

#[derive(Resource, Default)]
pub(crate) struct Chat {
    lines: VecDeque<Line>,
    typing: bool,
    draft: String,
    /// What we said that still has to go out.
    outbox: Vec<String>,
    recent: Vec<(String, f64)>,
    changed: u64,
}

/// What a player may say: one line, not too long, without signs that steer the text.
pub(crate) fn clean(text: &str) -> String {
    let steers = |c: char| c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let line: String = text.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(|&c| !steers(c)).take(LONGEST).collect();
    line.trim().to_owned()
}

impl Chat {
    fn push(&mut self, line: Line) {
        self.lines.push_back(line);
        if self.lines.len() > KEPT {
            self.lines.pop_front();
        }
        self.changed += 1;
    }

    /// Player `id` says something. Whoever goes on too fast is not heard for a moment.
    pub(crate) fn hear(&mut self, id: &str, name: &str, who: usize, text: &str, now: f64) -> bool {
        let text = clean(text);
        self.recent.retain(|(_, at)| now - at < BURST_IN);
        if text.is_empty() || self.recent.iter().filter(|(from, _)| from == id).count() >= BURST {
            return false;
        }
        self.recent.push((id.into(), now));
        self.push(Line { name: name.into(), text, who, at: now });
        true
    }

    /// The game tells something here.
    pub(crate) fn note(&mut self, text: &str, now: f64) {
        self.push(Line { name: String::new(), text: text.into(), who: 0, at: now });
    }

    pub(crate) fn take_outbox(&mut self) -> Vec<String> {
        std::mem::take(&mut self.outbox)
    }

    /// Types a line, and sends it with `enter` (for a rehearsal).
    pub(crate) fn rehearse(&mut self, text: &str, enter: bool, now: f64) {
        self.typing = true;
        self.key(&Key::Space, Some(text), now);
        if enter {
            self.key(&Key::Enter, None, now);
        }
    }

    fn close(&mut self) {
        self.typing = false;
        self.draft.clear();
        self.changed += 1;
    }

    /// One key while typing.
    fn key(&mut self, key: &Key, text: Option<&str>, now: f64) {
        self.changed += 1;
        match key {
            Key::Enter => {
                let said = clean(&self.draft);
                if !said.is_empty() {
                    self.push(Line { name: "You".into(), text: said.clone(), who: 0, at: now });
                    self.outbox.push(said);
                }
                self.close();
            }
            Key::Escape => self.close(),
            Key::Backspace => {
                self.draft.pop();
            }
            _ => {
                let room = LONGEST.saturating_sub(self.draft.chars().count());
                self.draft.extend(text.unwrap_or_default().chars().filter(|c| !c.is_control()).take(room));
            }
        }
    }

    /// The lines to show now, the oldest first.
    fn shown(&self, now: f64) -> Vec<&Line> {
        let (most, all) = if self.typing { (MANY, true) } else { (FEW, false) };
        let first = self.lines.len().saturating_sub(most);
        self.lines.iter().skip(first).filter(|line| all || now - line.at < STAYS).collect()
    }
}

#[derive(Component)]
struct ChatPanel;
#[derive(Component)]
struct ChatLines;
/// The line to type in; a click on it starts typing.
#[derive(Component)]
struct ChatInput;
#[derive(Component)]
struct ChatDraft;

pub struct ChatPlugin;

impl Plugin for ChatPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Chat>()
            .add_systems(Startup, layout)
            .add_systems(PreUpdate, keys.in_set(crate::confirm::ModalInput))
            .add_systems(Update, (press, show).chain());
    }
}

const PAPER: Color = Color::srgb(0.95, 0.91, 0.8);
const DIM: Color = Color::srgb(0.75, 0.7, 0.58);
const NAMES: [Color; 6] = [
    Color::srgb_u8(217, 181, 106),
    Color::srgb_u8(236, 130, 118),
    Color::srgb_u8(140, 200, 130),
    Color::srgb_u8(200, 150, 225),
    Color::srgb_u8(130, 185, 235),
    Color::srgb_u8(240, 190, 90),
];

/// The chat is as wide as the minimap under it, and wider only while one types.
fn width(typing: bool) -> Val {
    Val::Px(if typing { 360.0 } else { crate::minimap::CARD })
}

fn layout(mut commands: Commands) {
    // (a word longer than the box is broken)
    let wrap = TextLayout::new(Justify::Left, LineBreak::WordOrCharacter);
    commands
        .spawn((
            ChatPanel,
            FocusPolicy::Pass,
            GlobalZIndex(30),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(14.0),
                // (over the minimap)
                bottom: Val::Px(282.0),
                width: width(false),
                row_gap: Val::Px(4.0),
                flex_direction: FlexDirection::Column,
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|panel| {
            panel.spawn((
                ChatLines,
                FocusPolicy::Pass,
                Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(2.0), ..default() },
            ));
            panel
                .spawn((
                    ChatInput,
                    Interaction::None,
                    FocusPolicy::Block,
                    BackgroundColor(Color::srgba(0.16, 0.12, 0.08, 0.82)),
                    BorderColor::all(Color::srgb_u8(107, 85, 54)),
                    Node {
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        ..default()
                    },
                ))
                .with_children(|input| {
                    input.spawn((ChatDraft, crate::dutch::Verbatim, Text::new(""), wrap, TextFont::from_font_size(14.0), TextColor(DIM)));
                });
        });
}

/// While typing nothing else gets the keys. Enter starts it, unless that key has something else to do.
#[allow(clippy::too_many_arguments)]
fn keys(
    mut chat: ResMut<Chat>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut events: ResMut<Messages<KeyboardInput>>,
    together: Option<Res<Together>>,
    confirm: Res<crate::confirm::Confirm>,
    settings: Res<crate::settings::SettingsScreen>,
    (achievements, tree): (Res<crate::achievements::Achievements>, Res<crate::construction::growth_tree::GrowthTree>),
    menu: Option<Res<crate::construction::ConstructionMenu>>,
    (help, close): (Option<Res<crate::help::HelpState>>, Res<crate::close_camera::CloseCamera>),
    session: Option<NonSend<crate::session::Session>>,
    time: Res<Time<Real>>,
) {
    let in_room = together.is_some_and(|together| together.in_room());
    if chat.typing {
        if !in_room || confirm.is_open() {
            chat.close();
            return;
        }
        let pressed: Vec<KeyboardInput> =
            events.drain().filter(|event| event.state == ButtonState::Pressed).collect();
        for event in pressed {
            if chat.typing {
                chat.key(&event.logical_key, event.text.as_deref(), time.elapsed_secs_f64());
            }
        }
        keys.reset_all();
        return;
    }
    // (on foot the chat is not in sight, and would take the keys to walk with)
    let busy = close.active()
        || confirm.is_open()
        || settings.is_open()
        || achievements.is_open()
        || tree.is_open()
        || menu.is_some_and(|menu| menu.is_open())
        || help.is_some_and(|help| help.is_open())
        || session.is_none_or(|session| session.has_tool());
    if in_room && !busy && keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) {
        chat.typing = true;
        chat.changed += 1;
        events.clear();
        keys.reset_all();
    }
}

fn press(mut chat: ResMut<Chat>, input: Option<Single<&Interaction, (With<ChatInput>, Changed<Interaction>)>>) {
    if input.is_some_and(|input| **input == Interaction::Pressed) && !chat.typing {
        chat.typing = true;
        chat.changed += 1;
    }
}

fn show(
    mut commands: Commands,
    chat: Res<Chat>,
    together: Option<Res<Together>>,
    time: Res<Time<Real>>,
    panel: Option<Single<&mut Node, With<ChatPanel>>>,
    lines: Option<Single<Entity, With<ChatLines>>>,
    draft: Option<Single<(&mut Text, &mut TextColor), With<ChatDraft>>>,
    mut last: Local<(u64, usize, bool)>,
) {
    let (Some(mut panel), Some(lines), Some(draft)) = (panel, lines, draft) else { return };
    let in_room = together.is_some_and(|together| together.in_room());
    let display = if in_room { Display::Flex } else { Display::None };
    let width = width(chat.typing);
    if panel.display != display || panel.width != width {
        (panel.display, panel.width) = (display, width);
    }
    let now = time.elapsed_secs_f64();
    let shown = chat.shown(now);
    // (a line that blinks says where one types)
    let blink = chat.typing && now.fract() < 0.5;
    let state = (chat.changed, shown.len(), blink);
    if !in_room || *last == state {
        return;
    }
    let rebuild = (last.0, last.1) != (state.0, state.1);
    *last = state;
    let (mut text, mut colour) = draft.into_inner();
    let (words, ink) = if chat.typing {
        // Of a long line the end is the part one is typing.
        let long = chat.draft.chars().count();
        let end: String = chat.draft.chars().skip(long.saturating_sub(90)).collect();
        (format!("{end}{}", if blink { "|" } else { " " }), PAPER)
    } else {
        ("Enter: say something".to_string(), DIM)
    };
    if text.0 != words {
        text.0 = words;
    }
    colour.set_if_neq(TextColor(ink));
    if !rebuild {
        return;
    }
    commands.entity(*lines).despawn_related::<Children>().with_children(|parent| {
        for line in shown {
            parent
                .spawn((
                    FocusPolicy::Pass,
                    BackgroundColor(Color::srgba(0.1, 0.08, 0.05, 0.72)),
                    Node {
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        ..default()
                    },
                ))
                .with_children(|row| {
                    let named = !line.name.is_empty();
                    let head = if named { format!("{}: ", line.name) } else { line.text.clone() };
                    let ink = if named { NAMES[line.who % NAMES.len()] } else { DIM };
                    let wrap = TextLayout::new(Justify::Left, LineBreak::WordOrCharacter);
                    let mut head = row.spawn((Text::new(head), wrap, TextFont::from_font_size(14.0), TextColor(ink)));
                    if named {
                        head.insert(crate::dutch::Verbatim);
                    }
                    head.with_children(
                        |words| {
                            if named {
                                words.spawn((
                                    TextSpan::new(line.text.clone()),
                                    crate::dutch::Verbatim,
                                    TextFont::from_font_size(14.0),
                                    TextColor(PAPER),
                                ));
                            }
                        },
                    );
                });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_typed_and_sent_with_enter() {
        let mut chat = Chat { typing: true, ..default() };
        for letter in ["H", "a", "i", "l", "x"] {
            chat.key(&Key::Character(letter.into()), Some(letter), 1.0);
        }
        chat.key(&Key::Backspace, None, 1.0);
        chat.key(&Key::Space, Some(" "), 1.0);
        chat.key(&Key::Character("é".into()), Some("é"), 1.0);
        chat.key(&Key::Enter, Some("\r"), 1.0);
        assert_eq!(chat.take_outbox(), ["Hail é"]);
        assert!(!chat.typing && chat.take_outbox().is_empty());
        assert_eq!(chat.shown(2.0).len(), 1);
        assert!(chat.shown(1.0 + STAYS).is_empty(), "it does not stay over the map for ever");
        // nothing, or a line one thinks better of, is not sent
        for last in [Key::Enter, Key::Escape] {
            chat.typing = true;
            chat.key(&Key::Space, Some(" "), 3.0);
            chat.key(&last, None, 3.0);
            assert!(!chat.typing && chat.draft.is_empty() && chat.take_outbox().is_empty());
        }
        chat.typing = true;
        assert_eq!(chat.shown(99.0).len(), 1, "while typing one reads back");
        chat.key(&Key::Character("x".into()), Some(&"x".repeat(500)), 3.0);
        assert_eq!(chat.draft.len(), LONGEST);
    }

    #[test]
    fn what_others_say_is_one_plain_line_and_not_too_much_of_it() {
        assert_eq!(clean("  a\nb\t\u{7}c\u{202e}d "), "a b cd");
        assert_eq!(clean(&"é".repeat(999)).chars().count(), LONGEST);
        let mut chat = Chat::default();
        assert!(!chat.hear("a", "Ada", 1, " \n ", 0.0));
        let heard = (0..50).filter(|n| chat.hear("a", "Ada", 1, "hi", f64::from(*n) * 0.01)).count();
        assert_eq!(heard, BURST);
        assert!(chat.hear("b", "Bob", 2, "hi", 0.6), "the others are still heard");
        assert!(chat.hear("a", "Ada", 1, "hi", 0.6 + BURST_IN));
        for n in 0..200 {
            chat.hear("a", "Ada", 1, "hi", 100.0 * f64::from(n));
        }
        assert_eq!(chat.lines.len(), KEPT);
    }
}
