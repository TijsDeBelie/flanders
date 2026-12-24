#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! Play together: the room of this world, over the native network (net.rs).
//!
//! One player hosts and copies an invite to the clipboard. The others copy it and press
//! "Join from clipboard". Anyone in the room can invite more. Every few seconds each
//! player says who they are and how their village stands, and the panel lists everyone in
//! the room with how their connection goes: straight between the two machines, or through
//! a relay when a firewall blocks the direct way.

use std::collections::BTreeMap;

use bevy::{prelude::*, ui::FocusPolicy};
use serde::{Deserialize, Serialize};

use crate::{
    net::{self, Invite, Notice, Relays, Request},
    session::Session,
};

const HELLO_EVERY: f64 = 5.0;
/// A player not heard from for this long is dropped from the list.
const FORGET_AFTER: f64 = 40.0;

/// A room to enter at start (`--room`, `--join CODE`).
#[derive(Resource, Default, Clone)]
pub(crate) enum StartRoom {
    #[default]
    None,
    Host,
    Join(String),
}

/// What a player says about themselves to the room.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "t", rename_all = "lowercase")]
enum Message {
    Hello {
        v: u32,
        name: String,
        seed: u64,
        rules: String,
        tick: u64,
        buildings: u32,
        people: u32,
        soldiers: u32,
        site: (i32, i32),
    },
}

#[derive(Clone, Debug, Default)]
struct Player {
    name: String,
    rules: bool,
    seed: u64,
    tick: u64,
    buildings: u32,
    people: u32,
    soldiers: u32,
    route: Option<bool>,
    connected: bool,
    heard: f64,
}

#[derive(Resource, Default)]
pub(crate) struct Together {
    open: bool,
    link: Option<net::Link>,
    /// Our id, and whether a relay answered.
    online: Option<(String, bool)>,
    world: Option<String>,
    invite: Option<String>,
    /// Copy the next invite to the clipboard as soon as it is known.
    copy_invite: bool,
    players: BTreeMap<String, Player>,
    notice: String,
    hello_at: f64,
    /// The rules fingerprint of one world, by seed.
    rules: Option<(u64, String)>,
}

impl Together {
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn show(&mut self) {
        self.open = true;
    }

    pub(crate) fn close(&mut self) {
        self.open = false;
    }

    /// Kept, because working it out founds a village and plays 600 ticks of it: doing that
    /// every frame cost most of the frame rate while in a room.
    fn rules(&mut self, seed: u64) -> String {
        match &self.rules {
            Some((of, rules)) if *of == seed => rules.clone(),
            _ => {
                let rules = game_core::rules_fingerprint(seed);
                self.rules = Some((seed, rules.clone()));
                rules
            }
        }
    }

    fn link(&mut self) -> &net::Link {
        self.link.get_or_insert_with(|| {
            // FLANDERS_LAN=1 keeps the game off the internet: local network only.
            let relays = if std::env::var_os("FLANDERS_LAN").is_some() {
                Relays::None
            } else {
                Relays::Public
            };
            net::start(net::load_key(), relays)
        })
    }

    fn host(&mut self, world: String) {
        self.players.clear();
        self.invite = None;
        self.copy_invite = true;
        self.world = Some(world.clone());
        self.link().send(Request::Join {
            world,
            invites: Vec::new(),
        });
        self.hello_at = f64::NEG_INFINITY;
        self.notice = "Opening the room… the invite is copied as soon as it is ready.".into();
    }

    fn join(&mut self, code: &str, seed: u64) {
        let invite = match Invite::decode(code) {
            Ok(invite) => invite,
            Err(error) => {
                self.notice = error;
                return;
            }
        };
        if invite.world != seed.to_string() {
            self.notice = format!(
                "That invite is for the world with seed {}. Start the game with --seed {} to join it.",
                invite.world, invite.world
            );
            return;
        }
        self.players.clear();
        self.invite = None;
        self.copy_invite = false;
        self.world = Some(invite.world.clone());
        self.link().send(Request::Join {
            world: invite.world.clone(),
            invites: vec![invite],
        });
        self.hello_at = f64::NEG_INFINITY;
        self.notice = "Joining… this can take a few seconds through a strict firewall.".into();
    }

    fn leave(&mut self) {
        if let Some(link) = &self.link {
            link.send(Request::Leave);
        }
        self.world = None;
        self.invite = None;
        self.players.clear();
        self.notice = "You left the room.".into();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TogetherAction {
    Host,
    Join,
    Copy,
    Leave,
    Back,
}

#[derive(Component)]
struct TogetherPanel;
#[derive(Component)]
struct TogetherText;
#[derive(Component)]
struct TogetherButton(TogetherAction);

pub struct TogetherPlugin;

impl Plugin for TogetherPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Together>()
            .init_resource::<StartRoom>()
            .add_systems(Startup, layout)
            .add_systems(Update, (start_room, press, listen, update, count_players).chain());
    }
}

/// The top bar's button to this panel: it says how many others are here.
#[derive(Component)]
pub(crate) struct OnlineButton;

fn count_players(
    together: Res<Together>,
    button: Option<Single<&Children, With<OnlineButton>>>,
    mut texts: Query<&mut Text>,
) {
    let Some(button) = button.filter(|_| together.is_changed()) else {
        return;
    };
    let here = together
        .players
        .values()
        .filter(|player| player.connected)
        .count();
    let label = if here == 0 {
        "Play together".to_string()
    } else {
        format!("Play together · {}", here + 1)
    };
    for &child in *button {
        if let Ok(mut text) = texts.get_mut(child)
            && text.0 != label
        {
            text.0.clone_from(&label);
        }
    }
}

const PANEL: Color = Color::srgb(0.16, 0.12, 0.08);
const BUTTON: Color = Color::srgb(0.33, 0.26, 0.17);
const HOVER: Color = Color::srgb(0.45, 0.35, 0.22);
const INK: Color = Color::srgb(0.95, 0.91, 0.8);

fn layout(mut commands: Commands) {
    commands
        .spawn((
            TogetherPanel,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(PANEL),
            GlobalZIndex(41),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                top: Val::Px(90.0),
                margin: UiRect::left(Val::Px(-300.0)),
                width: Val::Px(600.0),
                max_width: Val::Percent(94.0),
                padding: UiRect::all(Val::Px(18.0)),
                row_gap: Val::Px(10.0),
                flex_direction: FlexDirection::Column,
                border_radius: BorderRadius::all(Val::Px(6.0)),
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new("Play together"),
                TextFont::from_font_size(26.0),
                TextColor(INK),
            ));
            panel.spawn((
                TogetherText,
                Text::new(""),
                TextFont::from_font_size(15.0),
                TextColor(INK),
            ));
            panel
                .spawn(Node {
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(6.0),
                    ..default()
                })
                .with_children(|row| {
                    for (action, title) in [
                        (TogetherAction::Host, "Host and copy invite"),
                        (TogetherAction::Join, "Join from clipboard"),
                        (TogetherAction::Copy, "Copy invite again"),
                        (TogetherAction::Leave, "Leave room"),
                        (TogetherAction::Back, "Back (Esc)"),
                    ] {
                        row.spawn((
                            TogetherButton(action),
                            crate::audio::ClickSound,
                            Interaction::None,
                            FocusPolicy::Block,
                            BackgroundColor(BUTTON),
                            Node {
                                padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                                border_radius: BorderRadius::all(Val::Px(4.0)),
                                ..default()
                            },
                        ))
                        .with_children(|button| {
                            button.spawn((
                                Text::new(title),
                                TextFont::from_font_size(16.0),
                                TextColor(INK),
                            ));
                        });
                    }
                });
        });
}

fn start_room(
    mut start: ResMut<StartRoom>,
    mut together: ResMut<Together>,
    session: Option<NonSend<Session>>,
) {
    let Some(session) = session else { return };
    let seed = session.world().map_seed();
    match std::mem::take(&mut *start) {
        StartRoom::None => return,
        StartRoom::Host => together.host(seed.to_string()),
        StartRoom::Join(code) => together.join(&code, seed),
    }
    together.open = true;
}

fn press(
    mut together: ResMut<Together>,
    buttons: Query<(&TogetherButton, &Interaction), Changed<Interaction>>,
    session: Option<NonSend<Session>>,
    clipboard: Option<ResMut<Clipboard>>,
) {
    let Some(action) = buttons
        .iter()
        .find(|(_, i)| **i == Interaction::Pressed)
        .map(|(b, _)| b.0)
    else {
        return;
    };
    let Some(session) = session else {
        together.notice = "Playing together needs a live village (--live).".into();
        return;
    };
    let seed = session.world().map_seed();
    match action {
        TogetherAction::Host => together.host(seed.to_string()),
        TogetherAction::Join => {
            let text = clipboard.and_then(|mut c| c.fetch_text().poll_result());
            match text {
                Some(Ok(text)) => together.join(&text, seed),
                _ => {
                    together.notice =
                        "Copy the invite your friend sent you, then press Join again.".into();
                }
            }
        }
        TogetherAction::Copy => match together.invite.clone() {
            Some(invite) => copy(&mut together, clipboard, &invite),
            None => together.notice = "Host a room first.".into(),
        },
        TogetherAction::Leave => together.leave(),
        TogetherAction::Back => together.open = false,
    }
}

fn copy(together: &mut Together, clipboard: Option<ResMut<Clipboard>>, invite: &str) {
    info!("Invite: {invite}");
    together.notice = match clipboard.map(|mut c| c.set_text(invite.to_string())) {
        Some(Ok(())) => "Invite copied: send it to your friends (chat, mail…).".into(),
        _ => "The clipboard is not available: the invite is in the game's log.".into(),
    };
}

fn listen(
    mut together: ResMut<Together>,
    time: Res<Time<Real>>,
    session: Option<NonSend<Session>>,
    clipboard: Option<ResMut<Clipboard>>,
) {
    let Some(notices) = together.link.as_ref().map(net::Link::drain) else {
        return;
    };
    let now = time.elapsed_secs_f64();
    let own_rules = session
        .as_ref()
        .map(|s| together.rules(s.world().map_seed()));
    let mut clipboard = clipboard;
    let mut someone_new = false;
    for notice in notices {
        match notice {
            Notice::Online { id, relayed } => together.online = Some((id, relayed)),
            Notice::Invite(code) => {
                together.invite = Some(code.clone());
                if std::mem::take(&mut together.copy_invite) {
                    copy(&mut together, clipboard.take(), &code);
                }
            }
            Notice::Neighbour { id, up } => {
                let player = together.players.entry(id).or_default();
                player.connected = up;
                player.heard = now;
                if up {
                    someone_new = true;
                } else {
                    player.route = None;
                }
            }
            Notice::Route { id, direct } => {
                if let Some(player) = together.players.get_mut(&id) {
                    player.route = Some(direct);
                }
            }
            Notice::Message { from, body } => {
                let Ok(Message::Hello {
                    v,
                    name,
                    seed,
                    rules,
                    tick,
                    buildings,
                    people,
                    soldiers,
                    site: _,
                }) = serde_json::from_slice::<Message>(&body)
                else {
                    continue;
                };
                let player = together.players.entry(from).or_default();
                player.name = clean_name(&name);
                player.rules = v == net::PROTOCOL && own_rules.as_ref() == Some(&rules);
                player.seed = seed;
                player.tick = tick;
                player.buildings = buildings;
                player.people = people;
                player.soldiers = soldiers;
                player.heard = now;
            }
            Notice::Error(error) => {
                warn!("Network: {error}");
                together.notice = error;
            }
        }
    }
    together
        .players
        .retain(|_, p| p.connected || now - p.heard < FORGET_AFTER);
    if together.world.is_none() {
        return;
    }
    if (someone_new || now - together.hello_at >= HELLO_EVERY)
        && let Some(session) = session
    {
        together.hello_at = now;
        let world = session.world();
        let name = together
            .online
            .as_ref()
            .map(|(id, _)| format!("Lord {}", &id[..id.len().min(6)]))
            .unwrap_or_else(|| "Lord".into());
        let hello = Message::Hello {
            v: net::PROTOCOL,
            name: std::env::var("FLANDERS_NAME").unwrap_or(name),
            seed: world.map_seed(),
            rules: together.rules(world.map_seed()),
            tick: world.tick(),
            buildings: world.building_count(),
            people: world.population(),
            soldiers: world.army().iter().sum::<u32>() + world.guards(),
            site: (world.origin_x(), world.origin_y()),
        };
        if let Ok(body) = serde_json::to_vec(&hello) {
            together.link().send(Request::Broadcast(body));
        }
    }
}

fn clean_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
    let name = name.trim();
    if name.is_empty() {
        "A lord".into()
    } else {
        name.into()
    }
}

fn describe(together: &Together, now: f64) -> String {
    let mut lines = Vec::new();
    lines.push(match &together.online {
        None if together.link.is_some() => "Connecting to the network…".into(),
        None => "Host a room for this world and send the invite to your friends, or join a friend's room with the invite they sent you.".into(),
        Some((_, true)) => "Online. Connections go straight between players where the network allows; behind a strict firewall they go through a relay over HTTPS.".into(),
        Some((_, false)) => "Online without a relay: only players on this local network or with an open path can join.".into(),
    });
    if let Some(world) = &together.world {
        lines.push(format!("Room: the world with seed {world}."));
        if together.invite.is_none() {
            lines.push("Waiting for this computer's addresses…".into());
        }
    }
    if together.world.is_some() {
        if together.players.is_empty() {
            lines.push("Nobody else is in the room yet.".into());
        }
        for player in together.players.values() {
            let name = if player.name.is_empty() {
                "Someone (introducing…)".to_string()
            } else {
                player.name.clone()
            };
            let route = match (player.connected, player.route) {
                (false, _) => "connection lost".to_string(),
                (true, Some(true)) => "direct".into(),
                (true, Some(false)) => "through a relay".into(),
                (true, None) => "connecting".into(),
            };
            let village = if player.name.is_empty() {
                String::new()
            } else {
                format!(
                    " · {} buildings, {} people, {} soldiers · day {}",
                    player.buildings,
                    player.people,
                    player.soldiers,
                    player.tick / game_core::DAY + 1
                )
            };
            let warning = if !player.name.is_empty() && !player.rules {
                if player.seed.to_string() != *together.world.as_ref().unwrap_or(&String::new()) {
                    " · another world"
                } else {
                    " · another game version"
                }
            } else {
                ""
            };
            let quiet = if now - player.heard > 15.0 {
                " · quiet"
            } else {
                ""
            };
            lines.push(format!("• {name}{village} · {route}{warning}{quiet}"));
        }
    }
    if !together.notice.is_empty() {
        lines.push(together.notice.clone());
    }
    lines.join("\n")
}

fn update(
    together: Res<Together>,
    time: Res<Time<Real>>,
    panel: Option<Single<&mut Node, With<TogetherPanel>>>,
    mut text: Query<&mut Text, With<TogetherText>>,
    mut buttons: Query<
        (
            &TogetherButton,
            &Interaction,
            &mut BackgroundColor,
            &mut Node,
        ),
        Without<TogetherPanel>,
    >,
) {
    let Some(mut panel) = panel else { return };
    let display = if together.open {
        Display::Flex
    } else {
        Display::None
    };
    if panel.display != display {
        panel.display = display;
    }
    if !together.open {
        return;
    }
    let value = describe(&together, time.elapsed_secs_f64());
    if let Ok(mut text) = text.single_mut()
        && text.0 != value
    {
        text.0 = value;
    }
    let in_room = together.world.is_some();
    for (button, interaction, mut colour, mut node) in &mut buttons {
        let shown = match button.0 {
            TogetherAction::Copy | TogetherAction::Leave => in_room,
            _ => true,
        };
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
        let next = if *interaction == Interaction::None {
            BUTTON
        } else {
            HOVER
        };
        if colour.0 != next {
            colour.0 = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hello_round_trips_and_names_are_cleaned() {
        let hello = Message::Hello {
            v: net::PROTOCOL,
            name: "Lady Ysolde".into(),
            seed: 1337,
            rules: "r".into(),
            tick: 40,
            buildings: 3,
            people: 9,
            soldiers: 1,
            site: (10, -4),
        };
        let bytes = serde_json::to_vec(&hello).unwrap();
        assert_eq!(serde_json::from_slice::<Message>(&bytes).unwrap(), hello);
        assert_eq!(clean_name("  \u{7}Sir\u{0} Hubert "), "Sir Hubert");
        assert_eq!(clean_name(" "), "A lord");
        assert_eq!(clean_name(&"x".repeat(90)).len(), 40);
    }
}
