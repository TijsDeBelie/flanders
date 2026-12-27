#![allow(deprecated)] // Interaction gives the title its hit area.
//! The things that nobody tells the player about: villagers who lose their patience, a hen that
//! has had enough, words that the cook does not know. They are looks, sounds and lines only:
//! nothing here touches the village's rules, its saves or what other players see.
//!
//! Each one that is found is written down with the achievements (`achievements.rs`), which only
//! say how many there are. (Reading on spoils them.)

use std::{
    f32::consts::TAU,
    time::{SystemTime, UNIX_EPOCH},
};

use bevy::{
    input::{ButtonState, keyboard::{Key, KeyboardInput}},
    light::NotShadowCaster,
    prelude::*,
};

use crate::{
    afloat::Afloat,
    audio::{Sfx, Sound},
    camera::{OnScreen as _, Orbit},
    construction::{ConstructionMenu, bell::Bell},
    effects::Effects,
    figure::{Crowd, FillCrowd, Geo},
    news::Tone,
    scene::WorldScene,
    session::Session,
    settings::Prefs,
    ui_fonts::UiFonts,
    villagers::Village,
    wildlife::{self, Wildlife},
};

/// How many there are to find: a baker's dozen.
#[cfg(test)]
pub(crate) const COUNT: u32 = 13;

/// The place of each in the player's file: never change one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Secret {
    Patience,
    Talk,
    Hen,
    Dragon,
    Pigs,
    Word,
    Neighbour,
    Sky,
    Name,
    Feast,
    Dance,
    Well,
    Ringer,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Speaker {
    Villager(u32),
    Animal(u32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Flight {
    Dragon,
    Pigs,
}

#[derive(Resource, Default)]
pub(crate) struct Jests {
    /// One bit for each that was found.
    found: u32,
    now: f64,
    says: Option<(Speaker, String, f64)>,
    /// Until when the animals look like this, and whether they do so all day.
    googly: f64,
    all_day: bool,
    /// The hen that has had enough, and since when.
    hen: Option<(u32, f64)>,
    dance: f64,
    flight: Option<Flight>,
}

/// Seconds that a line stays over somebody's head, and that the larger jests last.
const LINE: f64 = 3.2;
const GOOGLY: f64 = 60.0;
const HEN: f64 = 40.0;
const DANCE: f64 = 20.0;

impl Jests {
    pub(crate) fn found(&self) -> u32 {
        self.found
    }

    pub(crate) fn googly(&self) -> bool {
        self.all_day || self.now < self.googly
    }

    /// How many times its own size an animal is.
    pub(crate) fn size(&self, animal: u32) -> f32 {
        let Some((_, since)) = self.hen.filter(|(hen, _)| *hen == animal) else { return 1.0 };
        let age = (self.now - since) as f32;
        let grown = (age / 0.6).min((HEN as f32 - age) / 1.5).clamp(0.0, 1.0);
        1.0 + 6.0 * grown * grown * (3.0 - 2.0 * grown)
    }

    fn find(&mut self, secret: Secret) {
        self.found |= 1 << secret as u32;
    }

    fn say(&mut self, who: Speaker, line: &str) {
        self.says = Some((who, line.into(), self.now + LINE));
    }
}

/// Did it happen so many times within so many seconds?
#[derive(Default)]
struct Often(Vec<f64>);

impl Often {
    fn again(&mut self, now: f64, times: usize, within: f64) -> bool {
        self.0.retain(|at| now - at < within);
        self.0.push(now);
        let often = self.0.len() >= times;
        if often {
            self.0.clear();
        }
        often
    }
}

/// What a villager says who is spoken to again and again, after the line of their trade.
const PATIENCE: [&str; 9] = [
    "Was there something else?",
    "I do have work to do, you know.",
    "My lord has a great deal of time today.",
    "That tickles.",
    "Stop that.",
    "Your father never poked people.",
    "I am counting, my lord. That was eight.",
    "Once more and I tell the animals.",
    "Right. You were warned.",
];

fn animal_lines(species: usize) -> [&'static str; 3] {
    match species {
        wildlife::DEER => ["(It stares at you.)", "(You stare back.)", "(Nobody wins.)"],
        wildlife::BOAR => ["Hrmpf.", "Hrmpf!", "(It remembers faces.)"],
        wildlife::RABBIT => ["(It twitches its nose.)", "(It twitches it again.)", "(That was all it knows.)"],
        wildlife::WOLF => ["(It looks at your legs.)", "(It thinks you are well fed.)", "Woof? No. Forget that."],
        wildlife::SHEEP => ["Baa.", "Baa?", "(It has lost its place and starts again.) Baa."],
        wildlife::COW => ["Moo.", "Mooo.", "(She would like to be milked, not questioned.)"],
        wildlife::CHICKEN => ["Tok.", "Tok tok.", "TOK."],
        wildlife::DOG => ["Woof.", "Woof! Woof!", "(It has decided that you are the best lord there is.)"],
        wildlife::CAT => ["Meow.", "(It looks straight through you.)", "(It was here before you.)"],
        _ => ["Oink.", "Oink oink.", "(It has rolled in something, and is proud of it.)"],
    }
}

/// What the village thinks of a word in the builder's book that it does not know.
fn word(typed: &str) -> Option<&'static str> {
    Some(match typed {
        "potato" | "potatoes" | "fries" | "frites" | "friet" | "frieten" | "frietkot" | "chips" | "aardappel" => {
            "The cook has never heard of it. Somebody will have to find America first."
        }
        "chocolate" | "chocolade" | "praline" => "Chocolate? The cook says that you can have a turnip.",
        "waffle" | "waffles" | "wafel" | "wafels" => "On Sunday, says the baker. If you are good.",
        "coffee" | "koffie" => "Nobody here is awake enough to know what that is.",
        "beer" | "bier" => "The brewer nods slowly, as at the name of an old friend.",
        "goedendag" => "Goedendag to you too! The knights of France never liked hearing it.",
        "unicorn" | "eenhoorn" => "There is one in the forest. It has asked not to be found.",
        "lion" | "leeuw" => "The lion is on the flag. He likes it there.",
        "manneken pis" => "That is what the river is for, my lord. Not the well.",
        "cheat" | "cheats" | "free gold" | "gratis goud" => "The treasurer has written your name in a small book.",
        _ => return None,
    })
}

fn flight(typed: &str) -> Option<Flight> {
    match typed {
        "dragon" | "dragons" | "draak" | "draken" => Some(Flight::Dragon),
        "flying pig" | "flying pigs" | "when pigs fly" | "vliegend varken" | "vliegende varkens" => Some(Flight::Pigs),
        _ => None,
    }
}

/// Some names are known here.
fn name(player: &str) -> Option<&'static str> {
    Some(match player.trim().to_lowercase().as_str() {
        "camelot" => "The builders whisper that it is only a model.",
        "arthur" | "king arthur" | "koning arthur" => {
            "Somebody has left a sword in a stone beside the hall. It is in the way, and it will not come out."
        }
        "robin hood" => "The sheriff has asked after you. Nobody has seen anything.",
        "reynaert" | "reinaert" | "reynard" => "The hens have asked for a lock on their door.",
        "jan breydel" | "breydel" | "pieter de coninck" => "The butchers of Bruges send their greetings, and a ham.",
        "napoleon" | "napoleon bonaparte" => "You are five hundred years early, and rather close to Waterloo.",
        "tijl" | "tijl uilenspiegel" | "uilenspiegel" => "Somebody has sewn all the left sleeves shut. You are smiling.",
        _ => return None,
    })
}

/// What day it is outside.
fn feast(month: u32, day: u32) -> Option<&'static str> {
    Some(match (month, day) {
        (1, 1) => "A good new year! The night watch is still singing.",
        (2, 14) => "Saint Valentine's. The smith has made a rose of iron, and will not say for whom.",
        (4, 1) => "Nothing is odd today. Do not look at the animals. Nothing is odd at all.",
        (7, 11) => "The feast of the Golden Spurs! The guilds are in no mood to be told anything.",
        (10, 31) => "The night watch saw a light in the old chapel. The night watch had been drinking.",
        (12, 6) => "Saint Nicholas came by in the night. Somebody's shoe is full of carrots.",
        (12, 24..=26) => "It is Christmas. The cook has made far too much, as is right.",
        _ => return None,
    })
}

const CODE: [&str; 10] =
    ["Up", "Up", "Down", "Down", "Left", "Right", "Left", "Right", "b", "a"];

/// How much of the old code has been pressed; true when it is whole.
#[derive(Default)]
struct Code(usize);

impl Code {
    fn press(&mut self, key: &Key) -> bool {
        let name = match key {
            Key::ArrowUp => "Up",
            Key::ArrowDown => "Down",
            Key::ArrowLeft => "Left",
            Key::ArrowRight => "Right",
            Key::Character(letter) if letter.eq_ignore_ascii_case("b") => "b",
            Key::Character(letter) if letter.eq_ignore_ascii_case("a") => "a",
            _ => "",
        };
        self.0 = match name {
            _ if name == CODE[self.0] => self.0 + 1,
            // (a third "up" still leaves two of them)
            "Up" => self.0.min(2).max(1),
            _ => 0,
        };
        let whole = self.0 == CODE.len();
        if whole {
            self.0 = 0;
        }
        whole
    }
}

/// The game's name in the corner.
#[derive(Component)]
pub(crate) struct Title;

pub(crate) struct JestsPlugin;

impl Plugin for JestsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Jests>()
            .add_systems(Startup, layout)
            .add_systems(Update, (listen, click, take_off, fly).chain())
            .add_systems(PreUpdate, rehearse)
            .add_systems(Update, dance.after(FillCrowd))
            .add_systems(
                PostUpdate,
                speak
                    .after(bevy::transform::TransformSystems::Propagate)
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            );
    }
}

#[derive(Default)]
struct Heard {
    code: Code,
    query: String,
    rope: (bool, Often),
    title: Often,
    /// Since when the village has been on show, and what it has been told since.
    since: Option<f64>,
    greeted: bool,
    named: bool,
}

/// Words, keys, names and days.
fn listen(
    session: Option<NonSendMut<Session>>,
    time: Res<Time<Real>>,
    (menu, bell, prefs): (Res<ConstructionMenu>, Res<Bell>, Res<Prefs>),
    mut keyboard: MessageReader<KeyboardInput>,
    title: Query<&Interaction, (With<Title>, Changed<Interaction>)>,
    mut jests: ResMut<Jests>,
    mut sound: Option<ResMut<Sound>>,
    mut heard: Local<Heard>,
) {
    let now = time.elapsed_secs_f64();
    let jests = jests.bypass_change_detection();
    jests.now = now;
    let Some(mut session) = session.filter(|session| session.is_village() && !session.is_replay()) else {
        keyboard.clear();
        heard.since = None;
        return;
    };
    let mut play = |sfx| {
        if let Some(sound) = &mut sound {
            sound.play(sfx);
        }
    };
    let whole = keyboard
        .read()
        .filter(|key| key.state == ButtonState::Pressed && !key.repeat)
        .fold(false, |whole, key| heard.code.press(&key.logical_key) || whole);
    if whole && !session.world().battle_active() {
        jests.dance = now + DANCE;
        jests.find(Secret::Dance);
        play(Sfx::Horn);
        session.tell("Somebody has found the piper's old tune. The whole village knows the steps.".into(), Tone::Good);
    }

    let typed = menu.query().trim().to_lowercase();
    if heard.query != typed {
        heard.query = typed;
        if let Some(line) = word(&heard.query) {
            jests.find(Secret::Word);
            session.tell(line.into(), Tone::Info);
        } else if let Some(what) = flight(&heard.query) {
            let (secret, line, sfx) = match what {
                Flight::Dragon => {
                    (Secret::Dragon, "A dragon! The priest says that it was a heron.", Sfx::Thunder)
                }
                Flight::Pigs => {
                    (Secret::Pigs, "Everything that was promised for when pigs fly is due today.", Sfx::Bird)
                }
            };
            jests.flight = Some(what);
            jests.find(secret);
            play(sfx);
            session.tell(line.into(), Tone::Info);
        }
    }

    if heard.rope.0 != bell.is_open() {
        heard.rope.0 = bell.is_open();
        if heard.rope.1.again(now, 10, 9.0) {
            jests.find(Secret::Ringer);
            play(Sfx::Bell);
            session.tell("The ringer has gone for a lie-down. Kindly leave the rope alone.".into(), Tone::Info);
        }
    }
    if title.iter().any(|interaction| *interaction == Interaction::Pressed) && heard.title.again(now, 7, 7.0) {
        jests.find(Secret::Neighbour);
        play(Sfx::Voice);
        session.tell("A man called Ned waves from the next field: \u{201c}Howdily-doodily, neighbour!\u{201d}".into(), Tone::Good);
    }

    // The day and the name are remarked on once, when the village has been on show for a while.
    let since = now - *heard.since.get_or_insert(now);
    if !session.is_campaign() {
        return;
    }
    if since > 15.0 && !std::mem::replace(&mut heard.greeted, true) {
        let today = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let (_, month, day) = crate::achievements::civil(today);
        if let Some(line) = feast(month, day) {
            jests.all_day = (month, day) == (4, 1);
            jests.find(Secret::Feast);
            session.report(line.into(), Tone::Good);
        }
    }
    if since > 45.0 && !std::mem::replace(&mut heard.named, true)
        && let Some(line) = name(&prefs.name)
    {
        jests.find(Secret::Name);
        session.report(line.into(), Tone::Info);
    }
}

#[derive(Default)]
struct Clicks {
    /// Where the button went down.
    from: Option<Vec2>,
    /// Who was clicked last, how often in a row, and when.
    last: Option<(Speaker, usize, f64)>,
    kinds: u32,
    well: Often,
}

/// How many clicks in a row this is on somebody: a pause makes them forget.
fn in_a_row(last: &mut Option<(Speaker, usize, f64)>, who: Speaker, now: f64) -> usize {
    let times = match *last {
        Some((before, times, at)) if before == who && now - at < 6.0 => times + 1,
        _ => 0,
    };
    *last = Some((who, times, now));
    times
}

fn click(
    session: Option<NonSendMut<Session>>,
    (scene, menu, close): (Res<WorldScene>, Res<ConstructionMenu>, Res<crate::close_camera::CloseCamera>),
    buttons: Res<ButtonInput<MouseButton>>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    (village, animals): (Option<Res<Village>>, Res<Wildlife>),
    mut jests: ResMut<Jests>,
    mut sound: Option<ResMut<Sound>>,
    mut clicks: Local<Clicks>,
) {
    let Some(mut session) = session else { return };
    let cursor = if close.active() { Some(window.size() * 0.5) } else { window.cursor_position() };
    let free = !menu.captures_input()
        && !session.is_placing()
        && !session.is_replay()
        && session.is_village()
        && !session.world().battle_active();
    if buttons.just_pressed(MouseButton::Left) {
        clicks.from = cursor.filter(|_| free);
    }
    if !buttons.just_released(MouseButton::Left) {
        return;
    }
    let (Some(from), Some(cursor)) = (clicks.from.take(), cursor) else { return };
    if !free || from.distance(cursor) > 5.0 {
        return;
    }
    let (camera, view) = *camera;
    let ground = scene.ground();
    let origin = ground.origin();
    let jests = jests.bypass_change_detection();
    let now = jests.now;
    // How far the pointer is from somebody so tall, when it is on them.
    let on = |foot: Vec3, tall: f32| {
        let (low, high) = (camera.on_screen(view, foot)?, camera.on_screen(view, foot + Vec3::Y * tall)?);
        let away = low.midpoint(high).distance(cursor);
        (away <= (low.distance(high) * 0.6).max(10.0)).then_some(away)
    };
    let person = village.as_ref().and_then(|village| {
        village
            .everyone()
            .filter_map(|(id, kind, at)| {
                let at = at - origin;
                let foot = Vec3::new(at.x, ground.height(at)?, at.y);
                Some((on(foot, 1.8)?, id, kind, foot))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    });
    let animal = animals
        .seen()
        .filter_map(|(id, species, foot)| Some((on(foot, 0.9 * jests.size(id))?, id, species, foot)))
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let mut play = |sfx, at| {
        if let Some(sound) = &mut sound {
            sound.play_at(sfx, at);
        }
    };
    if let Some((_, id, species, foot)) = animal.filter(|animal| person.is_none_or(|person| animal.0 < person.0)) {
        let who = Speaker::Animal(id);
        let times = in_a_row(&mut clicks.last, who, now);
        let lines = animal_lines(species);
        clicks.kinds |= 1 << species;
        if clicks.kinds.count_ones() >= 3 {
            jests.find(Secret::Talk);
        }
        if species == wildlife::CHICKEN && times >= 6 && jests.size(id) == 1.0 {
            jests.hen = Some((id, now));
            jests.find(Secret::Hen);
            jests.say(who, "BAWK.");
            play(Sfx::Slam, foot);
        } else {
            jests.say(who, lines[times.min(2)]);
            play(Sfx::Bird, foot);
        }
    } else if let Some((_, id, kind, foot)) = person {
        let who = Speaker::Villager(id);
        let times = in_a_row(&mut clicks.last, who, now);
        if times == 0 {
            let line = crate::barks::line(id, kind, &crate::barks::Moment::of(session.world()), (now / 20.0) as u32);
            jests.say(who, line);
        } else {
            jests.say(who, PATIENCE[(times - 1) % PATIENCE.len()]);
            if times % PATIENCE.len() == 0 {
                jests.googly = now + GOOGLY;
                jests.find(Secret::Patience);
            }
        }
        play(Sfx::Voice, foot);
    } else if let Ok(ray) = camera.viewport_to_world(view, cursor) {
        if let Some(at) = ground.pick(ray) {
            let well = session.building_at(at + origin, ray, origin).is_some_and(|key| key.kind == WELL);
            if well && clicks.well.again(now, 3, 5.0) {
                let y = ground.height(at).unwrap_or(0.0);
                play(Sfx::Coin, Vec3::new(at.x, y, at.y));
                jests.find(Secret::Well);
                session.tell(
                    "You toss a coin in the well and make a wish. It was the treasurer's coin; that was his wish too.".into(),
                    Tone::Info,
                );
            }
        } else {
            let sun = crate::atmosphere::sun_at(crate::atmosphere::day_phase(session.world().tick(), 0.0)).sky_sun;
            let near = |light: Vec3| ray.direction.dot(light) > 0.9985;
            if near(sun) {
                jests.find(Secret::Sky);
                session.tell("The sun does not like to be poked. It will go down now, in its own time.".into(), Tone::Info);
            } else if near(-sun) {
                jests.find(Secret::Sky);
                play(Sfx::Owl, view.translation());
                session.tell("You reach for the moon. An owl laughs.".into(), Tone::Info);
            }
        }
    }
}

const WELL: u8 = 16;

/// `--title-script "ready+5 do jest dragon"`: to see one without looking for it.
fn rehearse(
    mut commands: Commands,
    what: Option<Res<crate::together::Rehearsal>>,
    mut jests: ResMut<Jests>,
    (animals, village): (Res<Wildlife>, Option<Res<Village>>),
    (scene, camera): (Res<WorldScene>, Option<Single<&mut Orbit, With<Camera3d>>>),
) {
    let Some(word) = what.as_ref().and_then(|what| what.0.strip_prefix("jest ")) else { return };
    let now = jests.now;
    let mut look = None;
    match word {
        "dragon" => jests.flight = Some(Flight::Dragon),
        "pigs" => jests.flight = Some(Flight::Pigs),
        "dance" => {
            jests.dance = now + DANCE;
            look = village.and_then(|village| village.everyone().nth(2)).map(|(.., at)| at - scene.ground().origin());
        }
        "poke" => {
            if let Some((id, kind, at)) = village.as_ref().and_then(|village| village.everyone().nth(2)) {
                look = Some(at - scene.ground().origin());
                jests.say(Speaker::Villager(id), crate::barks::line(id, kind, &crate::barks::Moment::default(), 3));
            }
        }
        "googly" => jests.googly = now + GOOGLY,
        _ => {
            if let Some((id, _, foot)) = animals.seen().find(|(_, species, _)| *species == wildlife::CHICKEN) {
                look = Some(foot.xz());
                jests.hen = Some((id, now));
                jests.say(Speaker::Animal(id), "BAWK.");
            }
        }
    }
    if let (Some(at), Some(mut camera)) = (look, camera) {
        camera.visit(at, 26.0, scene.ground());
    }
    commands.remove_resource::<crate::together::Rehearsal>();
}

/// The steps that everybody knows.
fn dance(jests: Res<Jests>, mut crowd: ResMut<Crowd>) {
    if jests.now >= jests.dance {
        return;
    }
    let time = jests.now as f32;
    for person in &mut crowd.people {
        // each a little after the neighbour to the west, so that it goes through the village as a wave
        let beat = time * 8.0 - person.at.x * 0.35;
        person.at.y += beat.sin().abs() * 0.32;
        person.yaw += (time * 0.8 - person.at.z * 0.05).fract() * TAU;
    }
}

// ---- what is said --------------------------------------------------------------------------------

#[derive(Component)]
#[require(Afloat)]
struct Bubble;

fn layout(mut commands: Commands, fonts: Res<UiFonts>) {
    commands.spawn((
        Bubble,
        GlobalZIndex(-1),
        Visibility::Hidden,
        Text::new(""),
        TextFont::from_font_size(14.0).with_font(fonts.roman.clone()),
        TextColor(Color::srgb_u8(52, 36, 22)),
        TextLayout::no_wrap(),
        Node {
            position_type: PositionType::Absolute,
            padding: UiRect::axes(Val::Px(9.0), Val::Px(4.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(8.0)),
            ..default()
        },
        BorderColor::all(Color::srgb_u8(172, 140, 91)),
        BackgroundColor(Color::srgb_u8(243, 233, 205)),
    ));
}

fn speak(
    jests: Res<Jests>,
    scene: Res<WorldScene>,
    village: Option<Res<Village>>,
    animals: Res<Wildlife>,
    ui_scale: Res<UiScale>,
    camera: Option<Single<(&Camera, &GlobalTransform), With<Camera3d>>>,
    bubble: Single<(&mut Afloat, &mut Text, &mut Visibility), With<Bubble>>,
) {
    let (mut place, mut text, mut visibility) = bubble.into_inner();
    let ground = scene.ground();
    let spot = jests.says.as_ref().filter(|(_, _, until)| jests.now < *until).and_then(|(who, line, _)| {
        let head = match *who {
            Speaker::Villager(id) => {
                let at = village?.everyone().find(|(other, ..)| *other == id)?.2 - ground.origin();
                Vec3::new(at.x, ground.height(at)? + 2.1, at.y)
            }
            Speaker::Animal(id) => animals.seen().find(|(other, ..)| *other == id)?.2 + Vec3::Y * (1.3 * jests.size(id)),
        };
        let (camera, view) = camera?.into_inner();
        Some((camera.on_screen(view, head)? / ui_scale.0, line))
    });
    let Some((at, line)) = spot else {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    if text.0 != *line {
        text.0.clone_from(line);
    }
    place.set_if_neq(Afloat::over(at));
    visibility.set_if_neq(Visibility::Inherited);
}

// ---- what flies over -----------------------------------------------------------------------------

/// Something in the air: what, when it came, from where, and which way it goes.
#[derive(Component)]
struct Flyer {
    what: Flight,
    since: f64,
    from: Vec3,
    heading: Vec3,
    /// Where it flies among the others.
    place: Vec3,
    size: f32,
}

/// A wing on the one side (1) or the other (-1).
#[derive(Component)]
struct Flap(f32);

/// Seconds from one side to the other.
const CROSSING: f64 = 15.0;

fn dragon() -> (Geo, Geo) {
    const SCALES: u32 = 0x5d2230;
    const BELLY: u32 = 0xb98a4e;
    const HORN: u32 = 0xd9c9a3;
    let v = Vec3::new;
    let part = |size: Vec3, hex, at| Geo::ellipsoid(size, hex, at, 0.0, 1);
    let mut body = part(v(0.55, 0.5, 1.5), SCALES, Vec3::ZERO)
        .with(part(v(0.42, 0.36, 1.25), BELLY, v(0.0, -0.2, 0.1)))
        .with(Geo::taper(v(0.0, 0.15, 1.1), v(0.0, 0.8, 2.3), 0.36, 0.2, SCALES))
        .with(part(v(0.25, 0.22, 0.42), SCALES, v(0.0, 0.9, 2.55)))
        .with(part(v(0.16, 0.12, 0.34), SCALES, v(0.0, 0.8, 2.95)))
        .with(Geo::taper(v(0.0, 0.05, -1.2), v(0.0, 0.1, -3.0), 0.34, 0.16, SCALES))
        .with(Geo::taper(v(0.0, 0.1, -3.0), v(0.0, 0.45, -4.6), 0.16, 0.04, SCALES))
        // the end of its tail
        .with(Geo::triangles(&[[v(-0.42, 0.45, -4.5), v(0.0, 0.5, -5.4), v(0.42, 0.45, -4.5)]], BELLY));
    for side in [-1.0, 1.0] {
        body = body
            .with(Geo::taper(v(side * 0.12, 1.05, 2.4), v(side * 0.24, 1.42, 1.95), 0.07, 0.015, HORN))
            .with(part(v(0.05, 0.05, 0.06), 0xffd34d, v(side * 0.19, 0.98, 2.72)))
            // (its feet, drawn up)
            .with(Geo::taper(v(side * 0.36, -0.25, -0.6), v(side * 0.42, -0.62, -1.25), 0.17, 0.08, SCALES))
            .with(Geo::taper(v(side * 0.34, -0.22, 0.8), v(side * 0.4, -0.6, 0.4), 0.12, 0.06, SCALES));
    }
    for step in 0..9 {
        let z = 1.2 - step as f32 * 0.42;
        let y = 0.47 - (z * 0.32).powi(2) * 0.55;
        body = body.with(Geo::taper(v(0.0, y - 0.1, z), v(0.0, y + 0.24, z - 0.16), 0.09, 0.01, HORN));
    }
    let (shoulder, wrist, tip) = (v(0.0, 0.0, 0.6), v(2.1, 0.3, 0.85), v(4.9, 0.05, -0.4));
    let fingers = [v(3.6, -0.05, -1.75), v(2.0, -0.08, -2.0), v(0.0, 0.0, -1.1)];
    let wing = Geo::triangles(
        &[
            [wrist, tip, fingers[0]],
            [wrist, fingers[0], fingers[1]],
            [wrist, fingers[1], fingers[2]],
            [shoulder, wrist, fingers[2]],
        ],
        0x8c3b3a,
    )
    .with(Geo::taper(shoulder, wrist, 0.12, 0.08, SCALES))
    .with(Geo::taper(wrist, tip, 0.08, 0.02, SCALES))
    .with(Geo::taper(wrist, fingers[0], 0.05, 0.015, SCALES))
    .with(Geo::taper(wrist, fingers[1], 0.05, 0.015, SCALES));
    (body, wing)
}

/// A pig as those in the pens, and a wing that is rather small for it.
fn pig() -> (Geo, Geo) {
    let v = Vec3::new;
    let feathers = |from: f32, to: f32, back: f32| {
        [v(from, 0.0, 0.16), v(to, 0.04, 0.0), v(from, 0.0, back)]
    };
    let wing = Geo::triangles(
        &[feathers(0.0, 0.95, -0.12), feathers(0.0, 0.75, -0.3), feathers(0.0, 0.5, -0.42)],
        0xf7f2e6,
    );
    (wildlife::whole_pig(), wing)
}

fn take_off(
    mut commands: Commands,
    mut jests: ResMut<Jests>,
    scene: Res<WorldScene>,
    view: Option<Single<(&Transform, &Orbit), With<Camera3d>>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if jests.flight.is_none() {
        return;
    }
    let (Some(what), Some(view)) = (jests.flight.take(), view) else { return };
    let (view, orbit) = view.into_inner();
    // From one side of the picture to the other, between the camera and the village.
    let across = view.right().with_y(0.0).normalize_or(Vec3::X);
    let datum = scene.centre_height();
    let centre = orbit.centre();
    let middle = centre.lerp(view.translation, 0.3).with_y(datum + ((view.translation.y - datum) * 0.5).clamp(13.0, 90.0));
    let distance = middle.distance(view.translation).clamp(25.0, 260.0);
    let from = middle - across * distance * 1.9;
    let material = materials.add(StandardMaterial {
        perceptual_roughness: 0.85,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let ((body, wing), count, size, root) = match what {
        Flight::Dragon => (dragon(), 1, distance * 0.055, v2(0.3, 0.3)),
        Flight::Pigs => (pig(), 7, distance * 0.055, v2(0.16, 0.62)),
    };
    let (body, wing) = (meshes.add(body.mesh()), meshes.add(wing.mesh()));
    for index in 0..count {
        let row = (index as f32 / 2.0).ceil();
        let side = if index % 2 == 0 { -1.0 } else { 1.0 };
        commands
            .spawn((
                Flyer {
                    what,
                    since: jests.now + f64::from(index % 3) * 0.1,
                    from,
                    heading: across * (distance * 3.8 / CROSSING as f32),
                    place: Vec3::new(side * row * 1.9, (index % 3) as f32 * 0.25, -row * 1.7) * size,
                    size,
                },
                Mesh3d(body.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(from).with_scale(Vec3::splat(size)),
                Visibility::default(),
            ))
            .with_children(|flyer| {
                for side in [1.0, -1.0] {
                    flyer.spawn((
                        Flap(side),
                        Mesh3d(wing.clone()),
                        MeshMaterial3d(material.clone()),
                        Transform::from_xyz(side * root.x, root.y, 0.1).with_scale(Vec3::new(side, 1.0, 1.0)),
                        NotShadowCaster,
                    ));
                }
            });
    }
}

fn v2(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

fn fly(
    mut commands: Commands,
    jests: Res<Jests>,
    mut effects: ResMut<Effects>,
    mut flyers: Query<(Entity, &Flyer, &mut Transform, &Children)>,
    mut wings: Query<(&Flap, &mut Transform), Without<Flyer>>,
) {
    for (entity, flyer, mut transform, children) in &mut flyers {
        let age = jests.now - flyer.since;
        if age > CROSSING {
            commands.entity(entity).despawn();
            continue;
        }
        let age = age.max(0.0) as f32;
        let turn = Quat::from_rotation_arc(Vec3::Z, flyer.heading.normalize());
        let beat = age * if flyer.what == Flight::Dragon { 4.2 } else { 13.0 };
        let bob = Vec3::Y * (beat.cos() * 0.12 + (age * 0.9).sin() * 0.5) * flyer.size;
        transform.translation = flyer.from + flyer.heading * age + turn * flyer.place + bob;
        transform.rotation = turn * Quat::from_rotation_z((age * 0.7).sin() * 0.14);
        for child in children {
            if let Ok((side, mut wing)) = wings.get_mut(*child) {
                wing.rotation = Quat::from_rotation_z(side.0 * (beat.sin() * 0.62 + 0.18));
            }
        }
        // It breathes fire over the middle of the village, at nobody.
        if flyer.what == Flight::Dragon && (6.4..8.6).contains(&age) {
            let mouth = transform.transform_point(Vec3::new(0.0, 0.72, 3.2 + (age * 37.0).fract() * 1.6));
            effects.trail(mouth, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_as_many_as_the_book_says() {
        assert_eq!(Secret::Ringer as u32 + 1, COUNT);
        let mut jests = Jests::default();
        jests.find(Secret::Dance);
        jests.find(Secret::Dance);
        jests.find(Secret::Patience);
        assert_eq!(jests.found().count_ones(), 2);
    }

    #[test]
    fn the_old_code_is_heard_in_order_only() {
        let key = |name: &str| match name {
            "Up" => Key::ArrowUp,
            "Down" => Key::ArrowDown,
            "Left" => Key::ArrowLeft,
            "Right" => Key::ArrowRight,
            letter => Key::Character(letter.into()),
        };
        let mut code = Code::default();
        let heard: Vec<bool> = CODE.iter().map(|name| code.press(&key(name))).collect();
        assert_eq!(heard.iter().filter(|whole| **whole).count(), 1);
        assert!(heard[9]);
        // one "up" too many does no harm, a wrong key does
        assert!(!code.press(&key("Up")));
        assert!(CODE.iter().map(|name| code.press(&key(name))).any(|whole| whole));
        for name in &CODE[..6] {
            code.press(&key(name));
        }
        code.press(&key("x"));
        assert!(!CODE[6..].iter().map(|name| code.press(&key(name))).any(|whole| whole));
    }

    #[test]
    fn often_means_within_a_short_while() {
        let mut slow = Often::default();
        assert!(!(0..20).any(|n| slow.again(f64::from(n) * 3.0, 7, 7.0)));
        let mut quick = Often::default();
        let heard: Vec<bool> = (0..14).map(|n| quick.again(100.0 + f64::from(n) * 0.3, 7, 7.0)).collect();
        assert_eq!(heard.iter().filter(|often| **often).count(), 2, "and then it starts again");
        assert!(heard[6]);
    }

    #[test]
    fn somebody_who_is_left_alone_forgets() {
        let mut last = None;
        let (a, b) = (Speaker::Villager(1), Speaker::Villager(2));
        assert_eq!([0.0, 1.0, 2.0].map(|now| in_a_row(&mut last, a, now)), [0, 1, 2]);
        assert_eq!(in_a_row(&mut last, b, 3.0), 0);
        assert_eq!(in_a_row(&mut last, a, 4.0), 0);
        assert_eq!(in_a_row(&mut last, a, 30.0), 0);
    }

    #[test]
    fn the_hen_grows_and_shrinks_again() {
        let mut jests = Jests { now: 10.0, hen: Some((4, 10.0)), ..default() };
        assert_eq!((jests.size(4), jests.size(5)), (1.0, 1.0));
        jests.now = 20.0;
        assert_eq!(jests.size(4), 7.0);
        jests.now = 10.0 + HEN + 1.0;
        assert_eq!(jests.size(4), 1.0);
    }

    #[test]
    fn the_lines_are_short_and_the_words_do_not_hide_a_building() {
        let days = (1..=12).flat_map(|month| (1..=31).filter_map(move |day| feast(month, day)));
        let words = ["potato", "chocolate", "waffle", "coffee", "beer", "goedendag", "unicorn", "lion", "manneken pis", "cheat"];
        let names = ["Camelot", " king arthur", "Robin Hood", "reynaert", "Breydel", "NAPOLEON", "tijl"];
        let lines: Vec<_> = days
            .chain(words.iter().map(|typed| word(typed).unwrap()))
            .chain(names.iter().map(|player| name(player).unwrap()))
            .chain(PATIENCE)
            .collect();
        assert!(lines.iter().all(|line| line.len() < 110), "{lines:?}");
        assert!(name("Traveller").is_none() && word("house").is_none() && flight("house").is_none());
        for (building, _) in crate::showcase::portrait_kinds() {
            let known = crate::village_report::tier_name(building, 0).to_lowercase();
            assert!(word(&known).is_none() && flight(&known).is_none(), "{known}");
        }
    }

    #[test]
    fn what_flies_has_a_body_and_wings() {
        for (body, wing) in [dragon(), pig()] {
            let ((low, high), (_, tip)) = (body.bounds(), wing.bounds());
            assert!(high.z - low.z > 0.9 && tip.x > 0.8);
        }
    }
}
