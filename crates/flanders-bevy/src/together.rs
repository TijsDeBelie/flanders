#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! Play together: a room for villages on the same land, over the native network (net.rs).
//!
//! A room starts from nothing for everybody: whoever opens or joins one founds a new village for it, and
//! goes on with that one the next time (save_library.rs keeps the room's name beside the save). A village
//! that grew up alone never enters a room, and is kept as it is. Computer lords come only when a player asks
//! them to (together/computers.rs), and found a village like everybody else.
//!
//! One player hosts and copies an invite to the clipboard. The others copy it and press
//! "Join from clipboard"; a place for their village is found by lobby.rs. Anyone in the room can invite more.
//!
//! Every few seconds each player says who they are and how their village stands, and now and then sends the whole
//! village. The others are neighbours then (campaign/players.rs): this file carries what they send each other.
//! It also keeps the time of a room: that goes as fast as the slowest player wants, and it does not stop while
//! somebody else's soldiers are fighting in the village.

mod computers;

use std::collections::BTreeMap;

pub(crate) use computers::forget;

use bevy::{app::{AppExit, RunFixedMainLoop, RunFixedMainLoopSystems}, prelude::*, ui::FocusPolicy};

use crate::{
    chat::Chat,
    net::{self, Invite, Notice, Request},
    peers::{Hello, Message, SILENCE},
    session::Session,
};

const HELLO_EVERY: f64 = 3.0;
/// A greeting is answered sooner than that, but never sooner than this after the last one.
const HELLO_GAP: f64 = 0.3;
const LETTERS_GAP: f64 = 0.25;
/// Seconds between two pictures of our village: usually, during a battle here, and for somebody who has none.
const VILLAGE_EVERY: f64 = 10.0;
const VILLAGE_IN_BATTLE: f64 = 2.0;
const VILLAGE_WANTED: f64 = 3.0;
/// A player not heard from for this long is dropped from the list.
const FORGET_AFTER: f64 = 40.0;
/// How long a site is kept for somebody who chose it and was not heard from since. Founding a village and loading the
/// game takes half a minute at most.
const ARRIVAL: f64 = 90.0;
/// More players than ever fit on the land: whoever comes after these is not listened to.
pub(crate) const CROWD: usize = 64;

/// A room to enter at start (`--room`, `--join CODE`).
#[derive(Resource, Default, Clone, Debug, PartialEq)]
pub(crate) enum StartRoom {
    #[default]
    None,
    /// Open this new room.
    Host(String),
    /// Go back into the room the village was founded for.
    Again(String),
    Join(String),
}

impl StartRoom {
    pub(crate) fn new_room() -> Self {
        Self::Host(new_room(crate::DEFAULT_SEED))
    }

    /// The name of the room, if there is one to go to.
    pub(crate) fn world(&self) -> Option<String> {
        match self {
            Self::None => None,
            Self::Host(world) | Self::Again(world) => Some(world.clone()),
            Self::Join(code) => Invite::decode(code).ok().map(|invite| invite.world),
        }
    }
}

/// A name nobody else uses: the seed of the land, and eight random signs.
fn new_room(seed: u64) -> String {
    use ring::rand::SecureRandom;
    let mut id = [0; 4];
    if ring::rand::SystemRandom::new().fill(&mut id).is_err() {
        warn!("No random numbers for the room's name");
    }
    format!("{seed}-{:08x}", u32::from_be_bytes(id))
}

/// The seed of a room's land, or `None` for something that is not the name of a room.
pub(crate) fn seed_of(world: &str) -> Option<u64> {
    let (seed, id) = world.split_once('-')?;
    (id.len() == 8 && id.bytes().all(|sign| sign.is_ascii_hexdigit())).then(|| seed.parse().ok())?
}

/// Whether a player on the land of `seed` can go where the invite leads.
pub(crate) fn check_invite(code: &str, seed: u64) -> Result<Invite, String> {
    let invite = Invite::decode(code)?;
    match seed_of(&invite.world) {
        Some(land) if land == seed => Ok(invite),
        Some(_) => Err("That invite is for another map.".into()),
        None => Err("That invite comes from an older version of the game: ask your friend to update and to send a new one.".into()),
    }
}

/// Somebody in the room, or on the way to it.
#[derive(Clone, Debug, Default)]
struct Player {
    /// Empty until they said it.
    name: String,
    hello: Hello,
    /// The same game and land as ours: only then can the two villages meet.
    fits: bool,
    route: Option<bool>,
    /// Heard lately.
    here: bool,
    heard: f64,
    /// Why their village cannot be shown.
    trouble: Option<&'static str>,
    /// Their number in the chat, for its colour.
    number: usize,
}

#[derive(Resource, Default)]
pub(crate) struct Together {
    open: bool,
    link: Option<net::Link>,
    /// Our id, and whether a relay answers, once that is known.
    online: Option<(String, Option<bool>)>,
    world: Option<String>,
    /// The room this village was founded for; it stays when the player leaves for a while.
    home: Option<String>,
    invite: Option<String>,
    /// Copy the next invite to the clipboard as soon as it is known.
    copy_invite: bool,
    players: BTreeMap<String, Player>,
    /// How to reach each member, for coming back without a new invite.
    members: BTreeMap<String, String>,
    /// Whether they are still to be kept beside the save.
    unsaved: bool,
    met: usize,
    /// Who is on the way in, which site they chose, and when they last said so.
    arriving: BTreeMap<String, ((i32, i32), f64)>,
    notice: String,
    /// The computer lords this game runs, whether those of an earlier day were called back, and how many more were asked for.
    court: computers::Court,
    recalled: bool,
    wanted: usize,
    hello_at: f64,
    letters_at: f64,
    village_at: f64,
    /// The village as it was last sent.
    sent: Option<(u64, u64)>,
    /// How fast this player wants time to go, and how fast it goes with the others there (0: not in a room).
    wish: f32,
    pace: f32,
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

    /// How many other players are in the room now.
    pub(crate) fn company(&self) -> u32 {
        self.players.values().filter(|player| player.here && player.fits).count() as u32
    }

    /// Whether this village is one of a room. A village on its own shows nothing about rooms.
    pub(crate) fn shared(&self) -> bool {
        self.home.is_some()
    }

    /// Whether we are in the room now.
    pub(crate) fn in_room(&self) -> bool {
        self.world.is_some()
    }

    fn link(&mut self) -> &net::Link {
        self.link.get_or_insert_with(crate::lobby::link)
    }

    /// Goes on in a room that was entered while the village was founded.
    pub(crate) fn adopt(&mut self, lobby: crate::lobby::Lobby) {
        self.go_in(lobby.room, &lobby.invites);
        (self.link, self.online, self.invite) = (Some(lobby.link), lobby.online, lobby.own);
    }

    fn go_in(&mut self, world: String, invites: &[Invite]) {
        self.players.clear();
        self.arriving.clear();
        self.members = invites.iter().map(|invite| (invite.addr.id.to_string(), invite.encode())).collect();
        self.unsaved = !invites.is_empty();
        self.invite = None;
        self.copy_invite = false;
        self.home = Some(world.clone());
        self.world = Some(world);
        self.sent = None;
        self.court.dismiss(false);
        (self.recalled, self.wanted) = (false, 0);
        (self.hello_at, self.village_at) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    }

    fn host(&mut self, world: String, copy: bool, members: &[Invite]) {
        self.go_in(world.clone(), members);
        self.copy_invite = copy;
        self.link().send(Request::Join { world, invites: members.to_vec() });
        self.notice = if copy {
            "Opening the room… the invite is copied as soon as it is ready."
        } else {
            "Back in your room. Whoever was here can come back too, and you can invite others."
        }
        .into();
    }

    fn join(&mut self, code: &str, seed: u64, members: &[Invite]) {
        let invite = match check_invite(code, seed) {
            Ok(invite) => invite,
            Err(error) => {
                self.notice = error;
                return;
            }
        };
        self.notice = "Joining… this can take a few seconds through a strict firewall.".into();
        if self.world.as_ref() != Some(&invite.world) {
            let mut invites = members.to_vec();
            invites.push(invite);
            let world = invites.last().map(|invite| invite.world.clone()).unwrap_or_default();
            self.go_in(world.clone(), &invites);
            self.link().send(Request::Join { world, invites });
        }
    }

    fn leave(&mut self) {
        if let Some(link) = &self.link {
            if let Ok(body) = serde_json::to_vec(&Message::Bye) {
                link.send(Request::Broadcast(body));
            }
            link.send(Request::Leave);
        }
        self.court.dismiss(false);
        self.world = None;
        self.invite = None;
        self.notice = "You left the room. Your village goes on by itself, and you can go back in.".into();
    }

    /// Remembers how to reach a member. True when that is new.
    fn remember(&mut self, id: &str, code: &str) -> bool {
        if self.members.get(id).is_some_and(|known| known == code) {
            return false;
        }
        let fits = self.world.as_ref().is_some_and(|world| Invite::from_member(code, id, world).is_some());
        if !fits || self.members.len() >= 24 && !self.members.contains_key(id) {
            return false;
        }
        self.members.insert(id.into(), code.into());
        self.unsaved = true;
        true
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TogetherAction {
    Again,
    Copy,
    Computer,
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
            .add_systems(Update, (start_room, press, listen, speak, keep_court, update, count_players).chain())
            .add_systems(PreUpdate, rehearse_key.after(bevy::input::InputSystems).before(crate::confirm::ModalInput))
            .add_systems(Update, rehearse.run_if(resource_exists::<Rehearsal>))
            .add_systems(
                PreUpdate,
                rehearse_click.after(bevy::ui::UiSystems::Focus).before(crate::battle_controls::BattleInput),
            )
            .add_systems(Last, say_goodbye.run_if(on_message::<AppExit>))
            .add_systems(RunFixedMainLoop, keep_time.in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop));
    }
}

/// Whoever closes the game says so: the others need not wait until they miss us.
fn say_goodbye(mut together: ResMut<Together>) {
    together.court.dismiss(true);
    if let Some(link) = together.link.as_ref().filter(|_| together.in_room())
        && let Ok(body) = serde_json::to_vec(&Message::Bye)
    {
        link.part(body);
    }
}

/// Lets the computer lords live as fast as the village here, and lets those in who were asked for.
fn keep_court(mut together: ResMut<Together>, session: Option<NonSend<Session>>) {
    let Some(session) = session else { return };
    if !together.in_room() {
        return;
    }
    let quiet = together.bypass_change_detection();
    quiet.court.follow(session.world().tick(), session.is_running());
    let news = quiet.court.news();
    // (they come through the door like everybody else: with our invite)
    if (!quiet.recalled || quiet.wanted > 0)
        && let (Some(room), Some(own)) = (quiet.world.clone(), quiet.invite.as_deref().and_then(|code| Invite::decode(code).ok()))
        && quiet.court.is_ready()
    {
        let save = session.checkpoint_path();
        if !std::mem::replace(&mut quiet.recalled, true) {
            quiet.court.recall(&room, save, &own);
        }
        for _ in 0..std::mem::take(&mut quiet.wanted) {
            quiet.court.invite(&room, save, &own);
        }
    }
    if let Some(news) = news {
        together.notice = news;
    }
}

/// The top bar's button to this panel: it says how many others are here.
#[derive(Component)]
pub(crate) struct OnlineButton;

fn count_players(
    together: Res<Together>,
    button: Option<Single<(&Children, &mut Node), With<OnlineButton>>>,
    mut texts: Query<&mut Text>,
) {
    let Some(button) = button.filter(|button| together.is_changed() || button.1.is_added()) else {
        return;
    };
    let (button, mut node) = button.into_inner();
    let display = if together.shared() { Display::Flex } else { Display::None };
    if node.display != display {
        node.display = display;
    }
    let here = together.company();
    let label = if here == 0 {
        "Play together".to_string()
    } else {
        format!("Play together · {}", here + 1)
    };
    for &child in button {
        if let Ok(mut text) = texts.get_mut(child)
            && text.0 != label
        {
            text.0.clone_from(&label);
        }
    }
}

const PAPER: Color = Color::srgb_u8(239, 228, 200);
const PAPER_EDGE: Color = Color::srgb_u8(205, 185, 141);
const INK: Color = Color::srgb_u8(56, 40, 26);
const WIDTH: f32 = 430.0;

/// A button's colour: the invite is what the panel is for.
fn button_color(action: TogetherAction, touched: bool) -> Color {
    match (action, touched) {
        (TogetherAction::Copy | TogetherAction::Again, false) => Color::srgb_u8(217, 181, 106),
        (TogetherAction::Copy | TogetherAction::Again, true) => Color::srgb_u8(236, 200, 122),
        (_, false) => Color::srgb_u8(228, 213, 176),
        (_, true) => Color::srgb_u8(246, 237, 214),
    }
}

fn layout(mut commands: Commands, fonts: Res<crate::ui_fonts::UiFonts>) {
    commands
        .spawn((
            TogetherPanel,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(PAPER),
            BorderColor::all(PAPER_EDGE),
            GlobalZIndex(41),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                top: Val::Px(120.0),
                margin: UiRect::left(Val::Px(-WIDTH / 2.0)),
                width: Val::Px(WIDTH),
                max_width: Val::Percent(94.0),
                padding: UiRect::axes(Val::Px(18.0), Val::Px(14.0)),
                row_gap: Val::Px(9.0),
                flex_direction: FlexDirection::Column,
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(4.0)),
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new("Play together"),
                TextFont::from_font_size(22.0).with_font(fonts.display.clone()),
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
                        (TogetherAction::Again, "Go back in"),
                        (TogetherAction::Copy, "Copy the invite"),
                        (TogetherAction::Computer, "Invite a computer lord"),
                        (TogetherAction::Leave, "Leave room"),
                        (TogetherAction::Back, "Close"),
                    ] {
                        row.spawn((
                            TogetherButton(action),
                            crate::audio::ClickSound,
                            Interaction::None,
                            FocusPolicy::Block,
                            BackgroundColor(button_color(action, false)),
                            Node {
                                padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                                border_radius: BorderRadius::all(Val::Px(4.0)),
                                ..default()
                            },
                        ))
                        .with_children(|button| {
                            button.spawn((
                                Text::new(title),
                                TextFont::from_font_size(15.0),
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
    let start = std::mem::take(&mut *start);
    if start == StartRoom::None {
        return;
    }
    // Nobody brings a head start: the village is new, or it was founded for this very room.
    let own = session.checkpoint_path().and_then(crate::save_library::room_of);
    if session.world().tick() > 0 && (own.is_none() || own != start.world()) {
        warn!("This village did not start in that room: a room needs a new village");
        return;
    }
    together.open = !matches!(start, StartRoom::Again(_));
    let members = session.checkpoint_path().map(crate::save_library::members_of).unwrap_or_default();
    match start {
        StartRoom::None => {}
        StartRoom::Host(world) => together.host(world, true, &[]),
        StartRoom::Again(world) => together.host(world, false, &members),
        StartRoom::Join(code) => together.join(&code, seed, &members),
    }
}

fn press(
    mut together: ResMut<Together>,
    mut session: Option<NonSendMut<Session>>,
    buttons: Query<(&TogetherButton, &Interaction), Changed<Interaction>>,
    clipboard: Option<ResMut<Clipboard>>,
) {
    let Some(action) = buttons
        .iter()
        .find(|(_, i)| **i == Interaction::Pressed)
        .map(|(b, _)| b.0)
    else {
        return;
    };
    match action {
        TogetherAction::Again => {
            if let Some(world) = together.home.clone() {
                let members: Vec<_> =
                    together.members.values().filter_map(|code| Invite::decode(code).ok()).collect();
                together.host(world, false, &members);
            }
        }
        TogetherAction::Copy => match together.invite.clone() {
            Some(invite) => copy(&mut together, clipboard, &invite),
            None => together.notice = "The invite is not ready yet: try again in a moment.".into(),
        },
        TogetherAction::Computer => {
            if together.court.len() + together.wanted < computers::MOST {
                together.wanted += 1;
                together.notice =
                    "A computer lord is on the way: it takes some seconds to find a place. It lives in your game, and is away when you are.".into();
            }
        }
        TogetherAction::Leave => {
            together.leave();
            for (id, _) in std::mem::take(&mut together.players) {
                session.as_mut().and_then(|session| session.in_room(|room, village, say| room.left(village, &id, say)));
            }
        }
        TogetherAction::Back => together.open = false,
    }
}

fn copy(together: &mut Together, clipboard: Option<ResMut<Clipboard>>, invite: &str) {
    info!("Invite: {invite}");
    // (a rehearsal must not take the place of what somebody has copied: see `Rehearsal`)
    let clipboard = clipboard.filter(|_| std::env::var_os("FLANDERS_NO_CLIPBOARD").is_none());
    together.notice = match clipboard.map(|mut c| c.set_text(invite.to_string())) {
        Some(Ok(())) => "Invite copied: send it to your friends (chat, mail…).".into(),
        _ => "The clipboard is not available: the invite is in the game's log.".into(),
    };
}

/// Takes in what the others sent.
fn listen(
    mut together: ResMut<Together>,
    mut chat: ResMut<Chat>,
    time: Res<Time<Real>>,
    session: Option<NonSendMut<Session>>,
    clipboard: Option<ResMut<Clipboard>>,
) {
    // (nothing is taken from the network before there is a village to tell)
    let Some(mut session) = session else { return };
    let Some(notices) = together.link.as_ref().map(net::Link::drain) else {
        return;
    };
    let together = &mut *together;
    let now = time.elapsed_secs_f64();
    let seed = session.world().map_seed();
    let own_rules = crate::lobby::rules(seed);
    let mut clipboard = clipboard;
    let mut new_members = Vec::new();
    for notice in notices {
        match notice {
            Notice::Online { id, relayed } => together.online = Some((id, relayed)),
            Notice::Error(error) => {
                warn!("Network: {error}");
                together.notice = error;
            }
            // (whatever still came in after we left)
            _ if together.world.is_none() => {}
            Notice::Invite(code) => {
                together.invite = Some(code.clone());
                together.hello_at = f64::NEG_INFINITY;
                if std::mem::take(&mut together.copy_invite) {
                    copy(together, clipboard.take(), &code);
                }
            }
            Notice::Neighbour { id, up } => {
                if up {
                    together.hello_at = f64::NEG_INFINITY;
                } else if let Some(player) = together.players.get_mut(&id) {
                    player.route = None;
                }
            }
            Notice::Route { id, direct } => together.players.entry(id).or_default().route = Some(direct),
            Notice::Village { from, life, snapshot } => {
                let Some(player) = together.players.get_mut(&from) else { continue };
                if !player.fits || player.hello.life != life {
                    continue;
                }
                let started = std::time::Instant::now();
                let Some(world) = game_core::world_restore(&snapshot) else {
                    player.trouble = Some("their village could not be read");
                    continue;
                };
                let hello = player.hello.clone();
                let result = session.in_room(|room, village, say| room.village_came(village, &from, &hello, world, say));
                session.touch();
                player.trouble = result.and_then(Result::err);
                let took = started.elapsed();
                if took.as_millis() > 12 {
                    debug!("A player's village took {:.0} ms to take in", took.as_secs_f64() * 1000.0);
                }
            }
            Notice::Message { from, body } => match serde_json::from_slice::<Message>(&body) {
                Ok(Message::Hello(hello)) => {
                    let fits = hello.v == net::PROTOCOL && hello.seed == seed && hello.rules == own_rules;
                    if hello.arriving {
                        // They look for a place: say at once which ones are taken.
                        together.hello_at = together.hello_at.min(now - HELLO_EVERY);
                        if let Some(site) = hello.site
                            && (together.arriving.len() < CROWD || together.arriving.contains_key(&from))
                        {
                            together.arriving.insert(from, (site, now));
                        }
                        continue;
                    }
                    together.arriving.remove(&from);
                    if fits && together.remember(&from, &hello.invite) {
                        new_members.extend(Invite::decode(&hello.invite));
                    }
                    if !together.players.contains_key(&from) {
                        if together.players.len() >= CROWD {
                            continue;
                        }
                        together.hello_at = f64::NEG_INFINITY;
                    }
                    let player = together.players.entry(from.clone()).or_default();
                    if player.number == 0 {
                        together.met += 1;
                        player.number = together.met;
                    }
                    player.hello = Hello { name: clean_name(&hello.name), pace: fair_pace(hello.pace), ..*hello };
                    player.name.clone_from(&player.hello.name);
                    (player.fits, player.heard) = (fits, now);
                    if !std::mem::replace(&mut player.here, true) {
                        chat.note(&format!("{} is here.", player.name), now);
                    }
                    if fits {
                        let hello = player.hello.clone();
                        session.in_room(|room, village, say| room.greeted(village, &from, &hello, say));
                    }
                }
                Ok(Message::Mail { to, letter }) => {
                    if together.online.as_ref().is_some_and(|(me, _)| *me == to) {
                        session.in_room(|room, village, say| room.letter_came(village, &from, letter, say));
                        session.touch();
                    }
                }
                Ok(Message::Chat { text }) => {
                    if let Some(player) = together.players.get_mut(&from).filter(|player| !player.name.is_empty()) {
                        player.heard = now;
                        chat.hear(&from, &player.name, player.number, &text, now);
                    }
                }
                Ok(Message::Bye) => {
                    if let Some(player) = together.players.get_mut(&from) {
                        player.heard = f64::NEG_INFINITY;
                    }
                }
                Err(_) => {}
            },
        }
    }
    if together.world.is_none() {
        return;
    }
    // (also those who were met in the lobby: without them nobody finds the room again)
    if together.unsaved
        && let (Some(home), Some(path)) = (&together.home, session.checkpoint_path())
    {
        let members: Vec<&str> = together.members.values().map(String::as_str).collect();
        if let Err(error) = crate::save_library::set_members(path, home, &members) {
            warn!("Could not keep the members of the room: {error}");
        }
        together.unsaved = false;
    }
    if !new_members.is_empty() {
        together.link().send(Request::Know(new_members));
    }
    for (id, player) in &mut together.players {
        if player.here && now - player.heard > SILENCE {
            player.here = false;
            chat.note(&format!("{} has left.", player.name), now);
            session.in_room(|room, village, say| room.left(village, id, say));
        }
    }
    together.arriving.retain(|_, (_, said)| now - *said < ARRIVAL);
    together.players.retain(|_, player| now - player.heard < FORGET_AFTER || player.route.is_some());
}

/// Says who we are, what happened, what was typed, and now and then how the whole village looks.
fn speak(
    mut together: ResMut<Together>,
    mut chat: ResMut<Chat>,
    time: Res<Time<Real>>,
    session: Option<NonSendMut<Session>>,
    prefs: Res<crate::settings::Prefs>,
) {
    let Some(mut session) = session else { return };
    let said = if chat.is_changed() { chat.take_outbox() } else { Vec::new() };
    if together.world.is_none() || together.link.is_none() {
        return;
    }
    let together = &mut *together;
    let now = time.elapsed_secs_f64();
    let send = |together: &mut Together, message: &Message| {
        if let Ok(body) = serde_json::to_vec(message) {
            together.link().send(Request::Broadcast(body));
        }
    };
    for text in said {
        send(together, &Message::Chat { text });
    }
    let (life, have, taken) = session
        .room()
        .map(|room| {
            let known = room.rivals.iter().filter_map(|rival| rival.peer());
            let origins = room.rivals.iter().map(|rival| (rival.world.origin_x(), rival.world.origin_y()));
            (room.room().map_or(0, |room| room.life), known.map(|peer| peer.id.clone()).collect(), origins.collect())
        })
        .unwrap_or_default();
    // (a moment after the last one at the soonest, however many arrive at once)
    let greet = now - together.hello_at >= HELLO_EVERY
        && (together.hello_at.is_finite() || now - together.letters_at >= HELLO_GAP);
    if greet {
        (together.hello_at, together.letters_at) = (now, now);
        let running = session.is_running();
        let world = session.world();
        let hello = Hello {
            v: net::PROTOCOL,
            name: player_name(&prefs.name),
            computer: false,
            seed: world.map_seed(),
            rules: crate::lobby::rules(world.map_seed()),
            life,
            tick: world.tick(),
            running,
            pace: together.wish,
            buildings: world.building_count(),
            people: world.population(),
            soldiers: world.army().iter().sum::<u32>() + world.guards(),
            site: Some((world.origin_x(), world.origin_y())),
            arriving: false,
            invite: together.invite.clone().unwrap_or_default(),
            taken,
            have,
            claimed: together.arriving.iter().map(|(id, (site, _))| (id.clone(), *site)).collect(),
            changes: true,
        };
        send(together, &Message::Hello(Box::new(hello)));
    }
    if greet || now - together.letters_at >= LETTERS_GAP {
        for (to, letter) in session.letters(greet) {
            together.letters_at = now;
            send(together, &Message::Mail { to, letter });
        }
    }
    // (whoever has not been greeted does not know whose village it is, and would throw it away)
    if life == 0 || together.company() == 0 || !together.hello_at.is_finite() {
        return;
    }
    let me = together.online.as_ref().map(|(me, _)| me.as_str()).unwrap_or_default();
    let wanted = together
        .players
        .values()
        .any(|player| player.here && player.fits && !player.hello.have.iter().any(|id| id == me));
    let state = (life, session.revision());
    // (the others hear a bid at the fair before the hammer falls, and an offer to a captain in time to go higher)
    let every = match (wanted || session.world().leads_a_lot() || session.world().captains_matter(), session.world().battle_active()) {
        (_, true) => VILLAGE_IN_BATTLE,
        (true, _) => VILLAGE_WANTED,
        _ => VILLAGE_EVERY,
    };
    let renewed = together.sent.is_none_or(|(of, _)| of != life);
    if renewed || now - together.village_at >= every && (wanted || together.sent != Some(state)) {
        (together.village_at, together.sent) = (now, Some(state));
        let village = session.world().snapshot();
        let whole = together.players.values().any(|player| player.here && player.fits && !player.hello.changes);
        together.link().send(Request::Village { life, village, whole });
    }
}

/// With others in the room time goes as fast as the slowest of them wants, and it goes on while somebody's soldiers
/// fight here.
/// How fast another player wants time to go, or 0 if they said nothing sensible: the clock cannot take any number.
fn fair_pace(pace: f32) -> f32 {
    if pace >= 1.0 { pace.min(f32::from(u8::MAX)) } else { 0.0 }
}

fn keep_time(
    mut together: ResMut<Together>,
    mut chat: ResMut<Chat>,
    session: Option<NonSendMut<Session>>,
    mut clock: ResMut<Time<Fixed>>,
    time: Res<Time<Real>>,
) {
    use crate::session::TICKS_PER_SECOND;
    let Some(mut session) = session else { return };
    let together = together.bypass_change_detection();
    let now = (1.0 / clock.timestep().as_secs_f64() / TICKS_PER_SECOND) as f32;
    let differ = |a: f32, b: f32| (a - b).abs() > 0.01;
    let asked = session.take_asked_speed().map(f32::from);
    if !together.in_room() {
        if together.pace > 0.0 && differ(together.wish, now) {
            clock.set_timestep_hz(TICKS_PER_SECOND * f64::from(together.wish));
        }
        (together.wish, together.pace) = (0.0, 0.0);
        return;
    }
    // (whoever plays an older game, or has not said it yet, plays at the normal speed)
    let others = together.players.values().filter(|player| player.here && player.fits);
    let slowest = others
        .map(|player| (if player.hello.pace > 0.0 { player.hello.pace } else { 1.0 }, player.name.as_str()))
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let chosen = asked.or_else(|| (together.pace == 0.0 || differ(now, together.pace)).then_some(now));
    if let Some(wish) = chosen {
        together.wish = wish;
    }
    let pace = slowest.map_or(together.wish, |(pace, _)| pace.min(together.wish)).max(1.0);
    if let (Some(wish), Some((slowest, name))) = (asked, slowest)
        && slowest < wish
    {
        let text = format!("Time goes as fast as the slowest player wants: {name} has chosen ×{slowest:.0}.");
        chat.note(&text, time.elapsed_secs_f64());
    }
    if differ(pace, now) {
        clock.set_timestep_hz(TICKS_PER_SECOND * f64::from(pace));
    }
    together.pace = pace;
    if !session.is_running() && session.clash() {
        session.set_running(true);
    }
}

/// Something to do in the village, asked for by `--title-script "ready+5 do say Hello"`. For trying a room out with two
/// copies of the game: the words are those of `rehearse`.
#[derive(Resource)]
pub(crate) struct Rehearsal(pub String);

/// `do key Enter`: a key pressed for one frame.
fn rehearse_key(
    mut commands: Commands,
    what: Option<Res<Rehearsal>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut held: Local<Option<KeyCode>>,
) {
    if let Some(key) = held.take() {
        keys.release(key);
    }
    let Some(name) = what.as_ref().and_then(|what| what.0.strip_prefix("key ")) else { return };
    let key = match name {
        "Enter" => KeyCode::Enter,
        "Escape" => KeyCode::Escape,
        "Left" => KeyCode::ArrowLeft,
        "Right" => KeyCode::ArrowRight,
        "I" => KeyCode::KeyI,
        "B" => KeyCode::KeyB,
        "U" => KeyCode::KeyU,
        _ => KeyCode::Space,
    };
    info!("REHEARSAL key {key:?}");
    keys.press(key);
    *held = Some(key);
    commands.remove_resource::<Rehearsal>();
}

/// `do click Show me where`: presses the button, tab or switch with these words on it for one frame,
/// with the mouse button down, since some controls listen to that.
fn rehearse_click(
    mut commands: Commands,
    what: Option<Res<Rehearsal>>,
    texts: Query<(Entity, &Text, &InheritedVisibility, &ComputedNode)>,
    parents: Query<&ChildOf>,
    mut buttons: Query<&mut Interaction>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut held: Local<Option<Entity>>,
) {
    if let Some(button) = held.take() {
        mouse.release(MouseButton::Left);
        if let Ok(mut button) = buttons.get_mut(button) {
            *button = Interaction::None;
        }
    }
    let Some(words) = what.as_ref().and_then(|what| what.0.strip_prefix("click ")) else { return };
    let shown = || texts.iter().filter(|(_, _, seen, node)| seen.get() && node.size().min_element() > 0.0);
    let found = shown()
        .find(|(_, text, ..)| text.0 == words)
        .or_else(|| shown().find(|(_, text, ..)| text.0.contains(words)))
        .and_then(|(entity, ..)| {
            std::iter::once(entity).chain(parents.iter_ancestors(entity)).find(|&entity| buttons.contains(entity))
        });
    info!("REHEARSAL click {words:?} -> {found:?}");
    if let Some(mut button) = found.and_then(|button| buttons.get_mut(button).ok()) {
        *button = Interaction::Pressed;
        mouse.press(MouseButton::Left);
    }
    *held = found;
    commands.remove_resource::<Rehearsal>();
}

#[allow(clippy::too_many_arguments)]
fn rehearse(
    mut commands: Commands,
    what: Res<Rehearsal>,
    session: Option<NonSendMut<Session>>,
    mut chat: ResMut<Chat>,
    mut clock: ResMut<Time<Fixed>>,
    time: Res<Time<Real>>,
    scene: Res<crate::scene::WorldScene>,
    camera: Option<Single<&mut crate::camera::Orbit, With<Camera3d>>>,
    mut together: ResMut<Together>,
    mut prefs: ResMut<crate::settings::Prefs>,
    mut tree: ResMut<crate::construction::growth_tree::GrowthTree>,
    news: Res<crate::news::News>,
) {
    use crate::{campaign::Errand, construction::tutorial::Progress as Guide};
    if what.0.starts_with("key ") || what.0.starts_with("click ") {
        return;
    }
    commands.remove_resource::<Rehearsal>();
    let Some(mut session) = session else { return };
    let (word, rest) = what.0.split_once(' ').unwrap_or((&what.0, ""));
    let number = |at: usize| rest.split(' ').nth(at).and_then(|word| word.parse::<i32>().ok()).unwrap_or(0);
    let result = match word {
        "say" | "type" => {
            chat.rehearse(rest, word == "say", time.elapsed_secs_f64());
            Ok(String::new())
        }
        "speed" => {
            clock.set_timestep_hz(crate::session::TICKS_PER_SECOND * f64::from(number(0)));
            Ok(String::new())
        }
        "model" => session.model_village(scene.ground().origin()).map(|_| String::new()),
        "rich" => Ok(session.test_cheat(3, 0, 0).to_string()),
        "build" => session.test_build(number(0) as u8),
        "spend" => Ok(session.test_cheat(0, number(0), -number(1)).to_string()),
        "next" => {
            if let Guide::Step(step) = prefs.guide {
                prefs.guide = Guide::Step(step + 1);
            }
            Ok(format!("{:?}", prefs.guide))
        }
        "tree" => {
            tree.show();
            Ok(String::new())
        }
        "fond" => {
            session.in_room(|room, village, _| room.endear(0, village, number(0)));
            Ok(String::new())
        }
        "envoy" => session.send_errand(0, Errand::Envoy),
        "trade" => session.send_errand(0, Errand::TradePact),
        "peace" => session.send_errand(0, Errand::Peace),
        "alliance" => session.send_errand(0, Errand::Alliance),
        "war" => session.send_errand(0, Errand::War),
        "sell" => {
            session.send_errand(0, Errand::Caravan { res: number(0) as u8, amount: number(1), gift: false })
        }
        "attack" | "help" => {
            let army = session.conjure_army(number(0).max(1) as u32);
            session.march_on_neighbour(&[army], 0, word == "help")
        }
        "claim" | "storm" => session.rehearse_land(number(0).max(1) as u32, word == "storm"),
        "recall" => session.part_with_guests(0, true),
        "retreat" => {
            session.retreat_abroad();
            Ok(String::new())
        }
        "yes" | "no" => match session.question() {
            Some((number, title, _)) => {
                session.answer(number, word == "yes");
                Ok(title)
            }
            None => Err("nobody asks anything".into()),
        },
        "home" => {
            if let Some(mut camera) = camera {
                camera.visit(Vec2::ZERO, number(0) as f32, scene.ground());
            }
            Ok(String::new())
        }
        "look" => {
            if let Some(mut camera) = camera {
                let at = Vec2::new(number(0) as f32, number(1) as f32) - scene.ground().origin();
                camera.visit(at, number(2) as f32, scene.ground());
            }
            Ok(String::new())
        }
        "fell" => session.give_up_neighbour(0).map(|(x, z)| format!("{x} {z}")).ok_or_else(|| "no neighbour".into()),
        "visit" => match (session.rivals().first(), camera) {
            (Some(rival), Some(mut camera)) => {
                let (x, z) = rival.origin();
                let at = Vec2::new(x, z) - scene.ground().origin();
                camera.visit(at, number(0) as f32, scene.ground());
                Ok(rival.name.into())
            }
            _ => Err("nobody to visit".into()),
        },
        "close" => {
            together.close();
            Ok(String::new())
        }
        "report" => {
            let told = news.chronicle.iter().take(number(0) as usize);
            Ok(told.map(|entry| format!("[{}] {}", entry.day, entry.text)).collect::<Vec<_>>().join(" "))
        }
        _ => Err("an unknown word".into()),
    };
    let world = session.world();
    let others: Vec<_> = session
        .neighbours()
        .iter()
        .map(|n| format!("{} here={:?} {} buildings, {:?}", n.name, n.player, n.buildings, n.standing))
        .collect();
    info!(
        "REHEARSAL {:?} -> {result:?} | land {:?} others' {:?} | day {} tick {} pace {} | knows {} | stocks {:?} people {} happy {} | gold {} | army {:?} away {:?} field {} | battle {} by {} | at ({}, {}) | {} in the room | {others:?}",
        what.0,
        world.shires_held().iter().map(|held| (held.shire, held.men())).collect::<Vec<_>>(),
        world.shires_taken().iter().map(|taken| (taken.shire, taken.men)).collect::<Vec<_>>(),
        world.tick() / game_core::DAY + 1,
        world.tick(),
        together.pace,
        crate::discovery::STEPS.iter().filter(|step| session.discovery().knows(step.kind)).count(),
        world.stocks(),
        world.population(),
        world.happiness(),
        world.stocks()[8],
        world.army(),
        world.away(),
        world.det_flat().len() / 17,
        world.battle_active(),
        world.battle_tag(),
        world.origin_x(),
        world.origin_y(),
        together.company(),
    );
}

/// What we are called in a room: FLANDERS_NAME, or else the name of the start screen.
pub(crate) fn player_name(chosen: &str) -> String {
    std::env::var("FLANDERS_NAME").unwrap_or_else(|_| crate::title::clean_name(chosen))
}

fn clean_name(name: &str) -> String {
    // (nor signs that nobody sees, or that turn the line around)
    let name: String = crate::chat::clean(name).chars().take(40).collect();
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
        None if together.link.is_none() => "You are not in the room now.".into(),
        None | Some((_, None)) => "Connecting to the network…".into(),
        Some((_, Some(true))) => "Online: friends can join from anywhere.".into(),
        Some((_, Some(false))) => "Online without a relay: only players on this network can join.".into(),
    });
    if let Some(world) = &together.world {
        lines.push("Send them the invite. Press Enter to talk, and see the Neighbours page to visit, trade, make a treaty or go to war. Time goes as fast as the slowest of you wants.\n".into());
        if together.invite.is_none() {
            lines.push("Waiting for this computer's addresses…".into());
        }
        if together.players.values().all(|player| player.name.is_empty()) {
            lines.push("Nobody else is in the room yet.".into());
        }
        let connected = together.players.values().any(|player| player.route.is_some());
        for player in together.players.values().filter(|player| !player.name.is_empty()) {
            let hello = &player.hello;
            let route = match (now - player.heard > SILENCE, player.route) {
                (true, _) => "not heard for a while",
                (_, Some(_)) => "",
                (_, None) if connected => "through another player",
                (_, None) => "looking for them",
            };
            let route = if route.is_empty() { String::new() } else { format!(" · {route}") };
            let trouble = if player.fits {
                player.trouble.map(|why| format!(" · {why}")).unwrap_or_default()
            } else if hello.seed != seed_of(world).unwrap_or_default() {
                " · on another land".into()
            } else {
                " · another version of the game: update both".into()
            };
            lines.push(format!(
                "{}{} · {} people, {} soldiers · day {}{route}{}{trouble}",
                player.name,
                if hello.computer { " (computer)" } else { "" },
                hello.people,
                hello.soldiers,
                hello.tick / game_core::DAY + 1,
                if hello.running { "" } else { " · paused" },
            ));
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
            TogetherAction::Computer => in_room && together.court.len() + together.wanted < computers::MOST,
            TogetherAction::Again => !in_room,
            TogetherAction::Back => true,
        };
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
        let next = button_color(button.0, *interaction != Interaction::None);
        if colour.0 != next {
            colour.0 = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_room_has_its_own_name_and_an_invite_from_elsewhere_is_refused() {
        let (one, other) = (new_room(1337), new_room(1337));
        assert_ne!(one, other);
        assert_eq!(seed_of(&one), Some(1337));
        assert_eq!(StartRoom::Again(one.clone()).world(), Some(one.clone()));
        for name in ["1337", "1337-", "1337-xyz", "-0011aabb", "1337-0011aabbcc", "../../1-00112233"] {
            assert_eq!(seed_of(name), None, "{name}");
        }
        let key = iroh::SecretKey::from_bytes(&[7; 32]);
        let code = |world: &str| Invite { world: world.into(), addr: iroh::EndpointAddr::new(key.public()) }.encode();
        assert_eq!(check_invite(&code(&one), 1337).unwrap().world, one);
        assert_eq!(StartRoom::Join(code(&one)).world(), Some(one.clone()));
        assert!(check_invite(&code(&one), 42).unwrap_err().contains("another map"));
        assert!(check_invite(&code("1337"), 1337).unwrap_err().contains("older version"), "a room without a name of its own");
        assert!(check_invite("hello", 1337).is_err());
    }

    #[test]
    fn another_player_cannot_stop_the_clock_or_send_us_elsewhere() {
        for (said, heard) in [(2.0, 2.0), (1.0, 1.0), (0.0, 0.0), (1e-30, 0.0), (-4.0, 0.0), (f32::NAN, 0.0), (f32::INFINITY, 255.0)] {
            assert_eq!(fair_pace(said), heard, "{said}");
        }
        let room = new_room(1337);
        let (eve, bob) = ([5; 32], [6; 32]);
        let id = |key: &[u8; 32]| iroh::SecretKey::from_bytes(key).public();
        let code = Invite { world: room.clone(), addr: iroh::EndpointAddr::new(id(&eve)) }.encode();
        let from = |who: &[u8; 32], world: &str| Invite::from_member(&code, &id(who).to_string(), world).is_some();
        assert!(from(&eve, &room));
        assert!(!from(&bob, &room), "an invite for somebody else");
        assert!(!from(&eve, &new_room(1337)), "another room");
        assert!(Invite::from_member(&format!("{code}{}", " ".repeat(5000)), &id(&eve).to_string(), &room).is_none());
    }

    #[test]
    fn whoever_was_met_while_joining_is_kept_and_so_is_the_own_invite() {
        let room = new_room(1337);
        let invite = |n: u8| Invite {
            world: room.clone(),
            addr: iroh::EndpointAddr::new(iroh::SecretKey::from_bytes(&[n; 32]).public()),
        };
        let (host, own, third) = (invite(1), invite(2), invite(3));
        let mut together = Together::default();
        together.adopt(crate::lobby::Lobby {
            link: net::start(iroh::SecretKey::from_bytes(&[2; 32]), net::Relays::None),
            online: None,
            room: room.clone(),
            invites: vec![host.clone()],
            own: Some(own.encode()),
            site: (0, 0),
        });
        assert!(together.unsaved && together.members.len() == 1);
        assert_eq!(together.invite, Some(own.encode()));
        together.unsaved = false;
        assert!(!together.remember(&host.addr.id.to_string(), &host.encode()) && !together.unsaved);
        assert!(together.remember(&third.addr.id.to_string(), &third.encode()) && together.unsaved);
    }

    #[test]
    fn hello_round_trips_and_names_are_cleaned() {
        let hello = Message::Hello(Box::new(Hello {
            v: net::PROTOCOL,
            name: "Lady Ysolde".into(),
            seed: 1337,
            life: u64::MAX,
            site: Some((10, -4)),
            ..Default::default()
        }));
        let bytes = serde_json::to_vec(&hello).unwrap();
        assert_eq!(serde_json::from_slice::<Message>(&bytes).unwrap(), hello);
        assert_eq!(clean_name("  \u{7}Sir\u{0} Hubert "), "Sir Hubert");
        assert_eq!(clean_name(" "), "A lord");
        assert_eq!(clean_name(&"x".repeat(90)).len(), 40);
    }
}
