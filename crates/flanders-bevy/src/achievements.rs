//! Achievements: what a player has done, over all the villages they ever ruled. They are kept on this
//! computer beside the settings, not in a save, and change nothing of the game: an achievement is only
//! looked up in the village (or counted here, for what a village does not remember, such as raids
//! beaten). A banner says so when one is earned, and a page shows them all.
//!
//! Only games of the player's own count: no replays, showcases or staged worlds.
#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.

use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use bevy::{
    prelude::*,
    ui::{FocusPolicy, UiTransform, Val2, VisualBox},
};
use game_core::{DAY, World};
use serde::{Deserialize, Serialize};

use crate::{
    audio::{Sfx, Sound},
    confirm::{Confirm, ModalInput},
    construction::{icon_node, ledger::IconAtlas},
    news::Tone,
    session::Session,
    ui_fonts::UiFonts,
};

const INK: Color = Color::srgb_u8(52, 36, 22);
const INK_SOFT: Color = Color::srgb_u8(104, 82, 57);
const WINE: Color = Color::srgb_u8(138, 32, 26);
const RULE: Color = Color::srgb_u8(172, 140, 91);
const GOLD: Color = Color::srgb_u8(201, 152, 52);
const CREAM: Color = Color::srgb_u8(248, 236, 208);

/// Seconds a banner stays, and takes to come and go.
const STAY: f32 = 5.5;
const SLIDE: f32 = 0.35;

/// What the village has now, and what this player has counted.
#[derive(Default, Clone, Debug)]
struct Facts {
    kinds: Vec<u32>,
    people: u32,
    buildings: u32,
    hall: u32,
    soldiers: u32,
    gold: u32,
    /// Percent, once there are twenty people to be happy.
    content: u32,
    children: u32,
    /// The second year reached without losing anybody to hunger or cold.
    gentle_winter: bool,
    pacts: u32,
    camps: u32,
    neighbours_fallen: u32,
    king: bool,
    peace: bool,
    company: u32,
    raids: u32,
    bosses: u32,
    secrets: u32,
    /// Territories held, how many sorts of land are among them, and how many were won over after a revolt.
    land: u32,
    natures: u32,
    calmed: u32,
    /// Whether this player has ever ridden a horse.
    rode: bool,
    tourneys: u32,
    /// Territories with a church, demands of the Church that were met, and how often wrath was called down.
    churches: u32,
    kept: u32,
    wrath: u32,
    /// The part of the scale between hell (-2) and heaven (2).
    grace: i32,
    /// Voyages over sea, hunts for pirates that were won, and the rank in the guild of the harbour.
    voyages: u32,
    hunts: u32,
    guild: u32,
    /// Thieves caught, prisoners hanged, and raids on the den.
    caught: u32,
    hanged: u32,
    dens: u32,
    /// The golden dragon stands on the belfry; it came from another town; the village is a free city.
    dragon: bool,
    taken: bool,
    free: bool,
    /// At the Great Fair: lots bought, contests won, fairs where the village shot best, birds down at this fair, and
    /// treasures.
    lots: u32,
    prizes: u32,
    kings: u32,
    birds: u32,
    treasures: u32,
    /// Captains of the free companies: hired, taken from another lord, and not paid.
    captains: u32,
    won_over: u32,
    cheated: u32,
}

impl Facts {
    fn of(session: &Session, tally: Tally, company: u32) -> Self {
        let world = session.world();
        let buildings = world.buildings_flat();
        let mut kinds = vec![0; 64];
        for building in buildings.chunks_exact(10) {
            if let Some(n) = kinds.get_mut(building[0] as usize) {
                *n += 1;
            }
        }
        let lost = world.vitals();
        let at = |index: usize| lost.get(index).copied().unwrap_or(0);
        let people = world.population();
        let map = game_core::shires::shires(world.map_seed());
        let calm: Vec<_> = world.shires_held().iter().filter(|held| world.revolt(held.shire.into()).is_none()).collect();
        let sorts = calm.iter().filter_map(|held| map.list.get(usize::from(held.shire))).fold(0u8, |sorts, of| sorts | 1 << of.nature);
        Self {
            land: calm.len() as u32,
            natures: sorts.count_ones(),
            calmed: calm.iter().filter(|held| held.won).count() as u32,
            people,
            buildings: world.building_count(),
            hall: buildings.get(1).map_or(0, |tier| *tier as u32),
            soldiers: world.army().iter().sum::<u32>() + world.guards(),
            gold: world.stocks().get(8).map_or(0, |gold| (*gold).max(0) as u32),
            content: if people >= 20 { world.happiness() } else { 0 },
            children: at(0),
            gentle_winter: world.year() >= 2 && at(6) + at(7) == 0,
            pacts: world.relations_flat().chunks_exact(4).filter(|row| row[2] == 1 || row[3] != 0).count() as u32,
            camps: world
                .neutrals_flat()
                .chunks_exact(4)
                .filter(|place| matches!(place[0] as u8, 2 | 3) && place[3] != 0.0)
                .count() as u32,
            neighbours_fallen: session.neighbours_fallen(),
            king: world.crown_is_king(),
            peace: world.raiders_broken(),
            company,
            raids: tally.raids,
            bosses: tally.bosses,
            secrets: tally.secrets.count_ones(),
            rode: tally.rode,
            tourneys: world.tourneys_held(),
            churches: world.faith().parishes.iter().filter(|(_, level)| *level == game_core::faith::PARISH_TOP).count() as u32,
            kept: world.faith().kept,
            wrath: world.faith().called,
            grace: game_core::faith::stage(world.faith().scale) as i32 - 2,
            voyages: world.sea().sailed,
            hunts: world.sea().hunts,
            guild: world.sea().rank() as u32,
            caught: world.crime().caught,
            hanged: world.crime().hanged,
            dens: world.crime().raids,
            dragon: world.belfry() == Some(3),
            taken: world.town().stolen,
            free: world.town().free,
            lots: world.fair().bought,
            prizes: world.fair().prizes,
            kings: world.fair().kings,
            birds: world.fair().shot.map_or(0, u32::from),
            treasures: world.fair().treasures.count_ones(),
            captains: world.mercs().hired,
            won_over: world.mercs().won_over,
            cheated: world.mercs().cheated,
            kinds,
        }
    }

    fn n(&self, kind: usize) -> u32 {
        self.kinds.get(kind).copied().unwrap_or(0)
    }
}

struct Feat {
    /// What it is called in the player's file: never change one.
    id: &'static str,
    title: &'static str,
    text: &'static str,
    /// Of the icon atlas: the kinds of building, then the goods from 52 on.
    icon: usize,
    need: u32,
    have: fn(&Facts) -> u32,
}

const fn feat(
    id: &'static str,
    title: &'static str,
    text: &'static str,
    icon: usize,
    need: u32,
    have: fn(&Facts) -> u32,
) -> Feat {
    Feat { id, title, text, icon, need, have }
}

const FEATS: [Feat; 58] = [
    feat("first-house", "Hearth and home", "Build a house for your people.", 0, 1, |f| f.n(0)),
    feat("people-20", "Twenty souls", "Have 20 villagers.", 16, 20, |f| f.people),
    feat("people-50", "A market town", "Have 50 villagers.", 28, 50, |f| f.people),
    feat("people-100", "A city in the fields", "Have 100 villagers.", 44, 100, |f| f.people),
    feat("hall-1", "Lord of the manor", "Raise the town hall to a manor.", 27, 1, |f| f.hall),
    feat("hall-2", "Keeper of the keep", "Raise the town hall to a keep.", 26, 2, |f| f.hall),
    feat("hall-3", "Master of the castle", "Raise the town hall to a castle.", 15, 3, |f| f.hall),
    feat("buildings-50", "Builder", "Have 50 buildings in one village.", 20, 50, |f| f.buildings),
    feat("kinds-20", "Every trade", "Have 20 different kinds of building.", 13, 20, |f| {
        f.kinds.iter().filter(|n| **n > 0).count() as u32
    }),
    feat("children-10", "The next generation", "See 10 children born in one village.", 30, 10, |f| f.children),
    feat("gentle-winter", "No empty chair", "Reach the second year without losing anybody to hunger or cold.", 43, 1, |f| {
        u32::from(f.gentle_winter)
    }),
    feat("content-90", "Merry folk", "Have 20 villagers who are 90% happy.", 31, 90, |f| f.content),
    feat("gold-500", "A full chest", "Have 500 gold at once.", 60, 500, |f| f.gold),
    feat("pact", "Good neighbours", "Make a pact or a marriage with another village.", 49, 1, |f| f.pacts),
    feat("ride", "In the saddle", "Ride a horse from your stable.", 47, 1, |f| u32::from(f.rode)),
    feat("tourney", "The roar of the crowd", "Hold a tournament.", 27, 1, |f| f.tourneys),
    feat("company", "Good company", "Meet another player in a room.", 37, 1, |f| f.company),
    feat("outlast", "Outlast a rival", "See the village of a computer lord fall while yours stands.", 40, 1, |f| {
        f.neighbours_fallen
    }),
    feat("soldiers-20", "To arms", "Have 20 soldiers at home.", 19, 20, |f| f.soldiers),
    feat("walls-40", "Behind the walls", "Stand 40 pieces of wall around your people.", 2, 40, |f| f.n(2)),
    feat("raid-1", "Thrown back", "Beat raiders at your own village.", 3, 1, |f| f.raids),
    feat("raid-10", "Shield of the land", "Beat raiders 10 times, over all your villages.", 21, 10, |f| f.raids),
    feat("boss", "Giant slayer", "Beat an attack led by a warlord or an ogre.", 50, 1, |f| f.bosses),
    feat("camp", "Camp breaker", "Clear a bandit camp or a lair.", 18, 1, |f| f.camps),
    feat("peace", "The land at peace", "Have every bandit camp and lair near your village cleared at one time.", 17, 1, |f| {
        u32::from(f.peace)
    }),
    feat("land-1", "Beyond the fence", "Hold a territory beside your own.", 70, 1, |f| f.land),
    feat("land-5", "Wide lands", "Hold five territories at one time.", 77, 5, |f| f.land),
    feat("land-all", "A bit of everything", "Hold fields, woods, hills and waterside at one time.", 62, 4, |f| f.natures),
    feat("revolt", "Won hearts", "Calm the people of a fallen lord.", 72, 1, |f| f.calmed),
    feat("church-kept", "A faithful servant", "Bring the Church all it asks for, five times.", 17, 5, |f| f.kept),
    feat("church-land", "A light in the land", "Have a church in three territories.", 17, 3, |f| f.churches),
    feat("blessed", "Nearer to heaven", "Rule so well that your village is blessed.", 72, 1, |f| u32::from(f.grace == 2)),
    feat("damned", "The road to hell", "Rule so badly that your village is damned.", 71, 1, |f| u32::from(f.grace == -2)),
    feat("wrath", "Out of a clear sky", "Call down wrath on another village.", 22, 1, |f| f.wrath),
    feat("voyage-1", "Ship ahoy", "Send a ship over sea.", 35, 1, |f| f.voyages),
    feat("voyage-25", "Salt in the hair", "Have your ships make 25 voyages.", 35, 25, |f| f.voyages),
    feat("pirates", "Pirate hunter", "Beat the pirates three times with a galley.", 35, 3, |f| f.hunts),
    feat("guild", "Alderman", "Reach the highest rank in the guild of the harbour.", 35, 3, |f| f.guild),
    feat("thief-10", "Behind bars", "Catch ten thieves.", 95, 10, |f| f.caught),
    feat("den", "Into the lion's den", "Raid the den of the thieves.", 21, 1, |f| f.dens),
    feat("hanged-5", "The hanging judge", "Have five people hanged.", 40, 5, |f| f.hanged),
    feat("cloth-hall", "Cut from good cloth", "Build a cloth hall.", 94, 1, |f| f.n(55)),
    feat("dragon", "Here be a dragon", "Set the golden dragon on your belfry.", 94, 1, |f| u32::from(f.dragon)),
    feat("dragon-taken", "Dragon hunter", "Bring home the golden dragon of another town.", 94, 1, |f| u32::from(f.taken)),
    feat("free-city", "Town air", "Make your village a free city.", 94, 1, |f| u32::from(f.free)),
    feat("fair-lot", "Going, going, gone", "Buy something at the auction of the Great Fair.", 28, 1, |f| f.lots),
    feat("fair-king", "King of the popinjay", "Shoot better than everybody else at the Great Fair.", 19, 1, |f| f.kings),
    feat("fair-birds", "Not a feather left", "Shoot down all five birds at one fair.", 19, 5, |f| f.birds),
    feat("fair-prizes", "Champion of the fairs", "Win five contests at the Great Fair.", 27, 5, |f| f.prizes),
    feat("treasures", "A cabinet of wonders", "Own the relic, the tapestry and the lion.", 60, 3, |f| f.treasures),
    feat("captain", "Soldiers of fortune", "Hire a captain of the free companies.", 21, 1, |f| f.captains),
    feat("captain-won", "The highest bidder", "Hire a captain away from another lord.", 21, 1, |f| f.won_over),
    feat("captain-unpaid", "Penny wise", "Find out what a captain does who is not paid.", 28, 1, |f| f.cheated),
    feat("crown", "The crown is yours", "Take the royal city and wear the crown.", 14, 1, |f| u32::from(f.king)),
    feat("secret-1", "Curious", "Find something that no guide tells you about.", 36, 1, |f| f.secrets),
    feat("secret-4", "Nosy", "Find four of the village's secrets.", 29, 4, |f| f.secrets),
    feat("secret-8", "Court jester", "Find eight of the village's secrets.", 32, 8, |f| f.secrets),
    feat("secret-12", "A baker's dozen, less one", "Find twelve secrets. One keeps to certain days.", 7, 12, |f| {
        f.secrets
    }),
];

/// When and where one was earned.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Earned {
    /// Seconds since 1970.
    at: u64,
    day: u64,
}

/// What the player's villages do not remember themselves.
#[derive(Serialize, Deserialize, Clone, Copy, Default, Debug, PartialEq)]
#[serde(default)]
struct Tally {
    raids: u32,
    bosses: u32,
    /// One bit for each of the `jests.rs` that was found.
    secrets: u32,
    rode: bool,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
struct Book {
    earned: BTreeMap<String, Earned>,
    tally: Tally,
}

impl Book {
    fn load() -> Self {
        let Some(path) = file() else { return Self::default() };
        let Ok(bytes) = std::fs::read(&path) else { return Self::default() };
        serde_json::from_slice(&bytes).unwrap_or_else(|error| {
            // Never write over what could still be mended by hand.
            warn!("The achievements cannot be read ({error}); they are set aside");
            if let Err(error) = std::fs::rename(&path, path.with_extension("damaged.json")) {
                warn!("Could not set the damaged achievements aside: {error}");
            }
            Self::default()
        })
    }

    fn save(&self) {
        let (Some(path), Ok(bytes)) = (file(), serde_json::to_vec_pretty(self)) else { return };
        if let Err(error) = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| crate::storage::replace_snapshot(&path, &bytes))
        {
            warn!("Could not save the achievements: {error}");
        }
    }

    /// Writes down what has been reached, and tells which are new.
    fn earn(&mut self, facts: &Facts, day: u64, now: u64) -> Vec<usize> {
        let mut new = Vec::new();
        for (index, feat) in FEATS.iter().enumerate() {
            if (feat.have)(facts) >= feat.need && !self.earned.contains_key(feat.id) {
                self.earned.insert(feat.id.into(), Earned { at: now, day });
                new.push(index);
            }
        }
        new
    }

    fn count(&self) -> usize {
        FEATS.iter().filter(|feat| self.earned.contains_key(feat.id)).count()
    }
}

fn file() -> Option<PathBuf> {
    crate::construction::realm_guide::settings_directory().map(|dir| dir.join("achievements.json"))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Banner {
    One(usize),
    /// So many at once, from a village that was there before.
    Many(usize),
}

#[derive(Resource, Default)]
pub(crate) struct Achievements {
    book: Book,
    /// How far each is, for the page.
    have: Vec<u32>,
    banners: VecDeque<Banner>,
    /// Seconds the first banner has been out.
    age: f32,
    /// Whether the village on show has been looked at before.
    met: bool,
    /// The last battle at home that was counted, and whether the one going on has a leader.
    battle: Option<i32>,
    led: bool,
    open: bool,
    drawn: bool,
}

impl Achievements {
    pub(crate) fn show(&mut self) {
        self.open = true;
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// A banner and a page with something on it, for a picture.
    pub(crate) fn stage(&mut self, page: bool) {
        for index in [0, 1, 4, 13, 18] {
            self.book.earned.insert(FEATS[index].id.into(), Earned { at: 1_766_534_400, day: 3 + index as u64 });
        }
        if page {
            self.open = true;
        } else {
            self.banners.push_back(Banner::One(18));
        }
    }
}

/// How the chronicle begins the line about an achievement; the banner is its notice.
pub(crate) const TOLD: &str = "Achievement: ";
/// `raid_alert::make_room` keeps it at the head of the notices.
const BANNER_TOP: f32 = 108.0;

#[derive(Component)]
pub(crate) struct BannerPlate(Banner);
#[derive(Component)]
struct Screen;
#[derive(Component)]
struct CloseButton;

pub(crate) struct AchievementsPlugin;

impl Plugin for AchievementsPlugin {
    fn build(&self, app: &mut App) {
        // (the title screen brings it too, but not every game starts there)
        bevy::asset::embedded_asset!(app, "title/parchment.png");
        app.insert_resource(Achievements { book: Book::load(), ..default() })
            .add_systems(PreUpdate, keys.in_set(ModalInput))
            .add_systems(Update, (watch, banner, press, draw).chain());
    }
}

/// Looks at the village about once a second.
fn watch(
    session: Option<NonSendMut<Session>>,
    together: Option<Res<crate::together::Together>>,
    jests: Res<crate::jests::Jests>,
    close: Option<Res<crate::close_camera::CloseCamera>>,
    time: Res<Time<Real>>,
    mut achievements: ResMut<Achievements>,
    mut next: Local<f64>,
) {
    let Some(mut session) = session.filter(|session| session.is_village() && session.is_campaign() && !session.is_replay())
    else {
        return;
    };
    let now = time.elapsed_secs_f64();
    if now < *next {
        return;
    }
    *next = now + 1.0;
    let achievements = achievements.bypass_change_detection();
    let mut changed = achievements.battles(session.world());
    let secrets = achievements.book.tally.secrets | jests.found();
    changed |= std::mem::replace(&mut achievements.book.tally.secrets, secrets) != secrets;
    if close.is_some_and(|close| close.on_horseback()) {
        changed |= !std::mem::replace(&mut achievements.book.tally.rode, true);
    }
    let company = together.map_or(0, |together| together.company());
    let facts = Facts::of(&session, achievements.book.tally, company);
    achievements.have = FEATS.iter().map(|feat| (feat.have)(&facts)).collect();
    let day = session.world().tick() / DAY + 1;
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let new = achievements.book.earn(&facts, day, seconds);
    changed |= !new.is_empty();
    if !std::mem::replace(&mut achievements.met, true) && new.len() > 1 {
        achievements.banners.push_back(Banner::Many(new.len()));
    } else {
        for index in new {
            session.report(format!("{TOLD}{}.", FEATS[index].title), Tone::Good);
            achievements.banners.push_back(Banner::One(index));
        }
    }
    if changed {
        achievements.book.save();
    }
}

impl Achievements {
    /// Counts the raids that were beaten at home. True when there is a new one.
    fn battles(&mut self, world: &World) -> bool {
        let report = world.last_report();
        let last = report.first().copied().unwrap_or(-1);
        let before = self.battle.replace(last);
        let won = before.is_some_and(|before| before != last)
            && report.get(1) == Some(&1)
            && !world.last_report_bought();
        if won {
            self.book.tally.raids += 1;
            self.book.tally.bosses += u32::from(self.led);
        }
        // (a fight at a lair has a leader too, but that is not a raid)
        if !world.battle_active() {
            self.led = false;
        } else if world.battle_lair().is_empty() {
            self.led |= !world.battle_boss().is_empty();
        }
        won
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Shows the banners one after the other, when nothing more urgent is going on.
#[allow(clippy::too_many_arguments)]
fn banner(
    mut commands: Commands,
    mut achievements: ResMut<Achievements>,
    session: Option<NonSend<Session>>,
    confirm: Res<Confirm>,
    opening: Res<crate::opening::Opening>,
    (time, fonts, atlas, mut sound): (Res<Time<Real>>, Res<UiFonts>, Option<Res<IconAtlas>>, Option<ResMut<Sound>>),
    mut plates: Query<(Entity, &BannerPlate, &Interaction, &mut UiTransform)>,
) {
    let achievements = achievements.bypass_change_detection();
    if let Some((plate, shown, interaction, mut transform)) = plates.iter_mut().next() {
        achievements.age += time.delta_secs().min(0.1);
        let pressed = *interaction == Interaction::Pressed;
        if pressed {
            achievements.open = true;
        }
        if achievements.age >= STAY || pressed || achievements.banners.front() != Some(&shown.0) {
            commands.entity(plate).despawn();
            achievements.banners.pop_front();
            return;
        }
        let out = smooth(achievements.age / SLIDE).min(smooth((STAY - achievements.age) / SLIDE));
        transform.set_if_neq(UiTransform::from_translation(Val2::px(0.0, (out - 1.0) * 150.0)));
        return;
    }
    let Some(&next) = achievements.banners.front() else { return };
    let busy = session.is_none_or(|session| session.world().battle_active() || session.attack_abroad().is_some());
    let Some(atlas) = atlas.filter(|_| !busy && !confirm.is_open() && !opening.covers() && !achievements.open) else {
        return;
    };
    achievements.age = 0.0;
    if let Some(sound) = &mut sound {
        sound.play(Sfx::Bell);
    }
    let (icon, title, text) = match next {
        Banner::One(index) => (FEATS[index].icon, FEATS[index].title.to_string(), FEATS[index].text.to_string()),
        Banner::Many(count) => (
            15,
            format!("{count} achievements"),
            "For what you had already built. Click here to see them.".into(),
        ),
    };
    commands
        .spawn((
            BannerPlate(next),
            Interaction::None,
            FocusPolicy::Block,
            crate::audio::ClickSound,
            UiTransform::from_translation(Val2::px(0.0, -150.0)),
            BackgroundColor(Color::srgb_u8(239, 228, 200)),
            BorderColor::all(GOLD),
            GlobalZIndex(11),
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(14.0),
                top: Val::Px(BANNER_TOP),
                width: Val::Px(crate::news::COLUMN),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(7.0)),
                column_gap: Val::Px(10.0),
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..default()
            },
        ))
        .with_children(|plate| {
            medal(plate, &atlas.0, icon, Val::Px(34.0), true);
            plate.spawn(Node { flex_direction: FlexDirection::Column, flex_shrink: 1.0, ..default() }).with_children(|words| {
                words.spawn((
                    Text::new("Achievement"),
                    TextFont::from_font_size(12.0),
                    TextColor(WINE),
                ));
                words.spawn((
                    Text::new(title),
                    TextFont::from_font_size(16.5).with_font(fonts.display.clone()),
                    TextColor(INK),
                ));
                words.spawn((Text::new(text), TextFont::from_font_size(13.0), TextColor(INK_SOFT)));
            });
        });
}

/// The icon on a round piece of gold, or of grey for one that is still to be earned.
fn medal(parent: &mut ChildSpawnerCommands, icons: &Handle<Image>, icon: usize, size: Val, earned: bool) {
    parent
        .spawn((
            BackgroundColor(if earned { GOLD } else { RULE.with_alpha(0.25) }),
            BorderColor::all(if earned { Color::srgb_u8(140, 98, 26) } else { RULE }),
            Node {
                width: size,
                height: size,
                flex_shrink: 0.0,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border: UiRect::all(Val::Px(2.0)),
                border_radius: BorderRadius::MAX,
                ..default()
            },
        ))
        .with_children(|disc| {
            let (mut image, node) = icon_node(icons, icon, 0.0);
            image.color = if earned { Color::WHITE } else { Color::srgba(1.0, 1.0, 1.0, 0.4) };
            disc.spawn((image, Node { width: Val::Percent(68.0), height: Val::Percent(68.0), ..node }));
        });
}

fn keys(mut keys: ResMut<ButtonInput<KeyCode>>, mut achievements: ResMut<Achievements>, confirm: Res<Confirm>) {
    if !achievements.open || confirm.asks() {
        return;
    }
    if keys.any_just_pressed([KeyCode::Escape, KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space]) {
        achievements.open = false;
    }
    keys.reset_all();
}

fn press(
    mut achievements: ResMut<Achievements>,
    mut button: Query<(&Interaction, &mut BackgroundColor), (With<CloseButton>, Changed<Interaction>)>,
) {
    for (interaction, mut ground) in &mut button {
        if *interaction == Interaction::Pressed {
            achievements.open = false;
        }
        let lit = *interaction != Interaction::None;
        ground.set_if_neq(BackgroundColor(if lit { Color::srgb_u8(170, 47, 34) } else { WINE }));
    }
}

pub(crate) fn v(share: f32) -> Val {
    Val::VMin(share)
}

pub(crate) fn font(size: f32) -> TextFont {
    TextFont::from_font_size(FontSize::VMin(size))
}

/// "12 of 20", or nothing for what is either done or not.
fn progress(feat: &Feat, have: u32) -> Option<String> {
    (feat.need > 1).then(|| format!("{} of {}", have.min(feat.need), feat.need))
}

/// The year, the month (from 1) and the day of a moment, by the calendar of the whole world
/// (days from civil, H. Hinnant).
pub(crate) fn civil(seconds: u64) -> (i64, u32, u32) {
    let days = (seconds / 86_400) as i64 + 719_468;
    let (era, of_era) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted + 2) / 5 + 1;
    let month = (shifted + 2) % 12;
    (year + era * 400 + i64::from(month < 2), month as u32 + 1, day as u32)
}

fn date(seconds: u64) -> String {
    const MONTHS: [&str; 12] = [
        "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November",
        "December",
    ];
    let (year, month, day) = civil(seconds);
    format!("{day} {} {year}", MONTHS[month as usize - 1])
}

fn draw(
    mut commands: Commands,
    mut achievements: ResMut<Achievements>,
    fonts: Res<UiFonts>,
    server: Res<AssetServer>,
    atlas: Option<Res<IconAtlas>>,
    mut images: ResMut<Assets<Image>>,
    mut own_icons: Local<Option<Handle<Image>>>,
    screens: Query<Entity, With<Screen>>,
) {
    if achievements.open == achievements.drawn {
        return;
    }
    let achievements = achievements.bypass_change_detection();
    achievements.drawn = achievements.open;
    for screen in &screens {
        commands.entity(screen).despawn();
    }
    if !achievements.open {
        return;
    }
    // On the start screen there is no village yet, and so no icons of its pages.
    let icons = atlas.map_or_else(
        || own_icons.get_or_insert_with(|| crate::construction::icon_atlas(&mut images)).clone(),
        |atlas| atlas.0.clone(),
    );
    let count = achievements.book.count();
    commands
        .spawn((
            Screen,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(Color::srgba(0.03, 0.02, 0.01, 0.6)),
            GlobalZIndex(57),
            Node {
                position_type: PositionType::Absolute,
                left: Val::ZERO,
                right: Val::ZERO,
                top: Val::ZERO,
                bottom: Val::ZERO,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|screen| {
            screen
                .spawn((
                    ImageNode {
                        image_mode: NodeImageMode::Sliced(TextureSlicer {
                            border: BorderRect::from(72.0),
                            max_corner_scale: 1.0,
                            ..default()
                        }),
                        visual_box: VisualBox::BorderBox,
                        ..ImageNode::new(server.load(crate::title::PARCHMENT))
                    },
                    Node {
                        width: v(156.0),
                        max_width: Val::Percent(96.0),
                        max_height: Val::Percent(96.0),
                        padding: UiRect::axes(v(6.0), v(3.8)),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: v(1.2),
                        ..default()
                    },
                ))
                .with_children(|page| {
                    page.spawn((
                        Text::new("Achievements"),
                        font(4.4).with_font(fonts.display.clone()),
                        TextColor(WINE),
                    ));
                    page.spawn((
                        Text::new(format!("{count} of {} earned, in all your villages together", FEATS.len())),
                        font(2.1),
                        TextColor(INK_SOFT),
                        Node { margin: UiRect::top(v(-1.4)), ..default() },
                    ));
                    page.spawn(Node {
                        display: Display::Grid,
                        width: Val::Percent(100.0),
                        grid_template_columns: RepeatedGridTrack::flex(4, 1.0),
                        column_gap: v(1.6),
                        row_gap: v(0.8),
                        ..default()
                    })
                    .with_children(|grid| {
                        for (index, feat) in FEATS.iter().enumerate() {
                            let earned = achievements.book.earned.get(feat.id);
                            let have = achievements.have.get(index).copied().unwrap_or(0);
                            card(grid, feat, earned, have, &icons, &fonts);
                        }
                    });
                    page.spawn((
                        CloseButton,
                        Interaction::None,
                        FocusPolicy::Block,
                        crate::audio::ClickSound,
                        BackgroundColor(WINE),
                        Node {
                            padding: UiRect::axes(v(3.0), v(0.8)),
                            border_radius: BorderRadius::all(v(0.4)),
                            ..default()
                        },
                    ))
                    .with_child((
                        Text::new("Close"),
                        font(2.4).with_font(fonts.roman.clone()),
                        TextColor(CREAM),
                    ));
                });
        });
}

fn card(
    grid: &mut ChildSpawnerCommands,
    feat: &Feat,
    earned: Option<&Earned>,
    have: u32,
    icons: &Handle<Image>,
    fonts: &UiFonts,
) {
    let done = earned.is_some();
    grid.spawn((
        BackgroundColor(if done { Color::srgba_u8(255, 246, 216, 150) } else { Color::NONE }),
        BorderColor::all(if done { GOLD } else { RULE.with_alpha(0.5) }),
        Node {
            min_height: v(8.4),
            padding: UiRect::axes(v(0.9), v(0.6)),
            column_gap: v(1.0),
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(v(0.5)),
            ..default()
        },
    ))
    .with_children(|card| {
        medal(card, icons, feat.icon, v(5.0), done);
        card.spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_shrink: 1.0,
            flex_basis: Val::ZERO,
            row_gap: v(0.25),
            ..default()
        })
        .with_children(|words| {
            words.spawn((
                Text::new(feat.title),
                font(2.0).with_font(fonts.roman.clone()),
                TextColor(if done { INK } else { INK_SOFT }),
            ));
            words.spawn((Text::new(feat.text), font(1.55), TextColor(INK_SOFT)));
            if let Some(earned) = earned {
                words.spawn((
                    Text::new(format!("Day {} · {}", earned.day, date(earned.at))),
                    font(1.45),
                    TextColor(WINE),
                ));
            } else if let Some(line) = progress(feat, have) {
                words
                    .spawn(Node { align_items: AlignItems::Center, column_gap: v(0.9), ..default() })
                    .with_children(|row| {
                        row.spawn((
                            BackgroundColor(RULE.with_alpha(0.3)),
                            Node {
                                flex_grow: 1.0,
                                height: v(0.6),
                                border_radius: BorderRadius::all(v(0.3)),
                                ..default()
                            },
                        ))
                        .with_child((
                            BackgroundColor(GOLD),
                            Node {
                                width: Val::Percent(100.0 * have.min(feat.need) as f32 / feat.need as f32),
                                height: Val::Percent(100.0),
                                border_radius: BorderRadius::all(v(0.3)),
                                ..default()
                            },
                        ));
                        row.spawn((Text::new(line), font(1.4), TextColor(INK_SOFT)));
                    });
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_achievement_has_its_own_name_and_a_goal() {
        let names: std::collections::BTreeSet<_> = FEATS.iter().map(|feat| feat.id).collect();
        assert_eq!(names.len(), FEATS.len());
        let nothing = Facts::default();
        for feat in &FEATS {
            assert!(feat.need > 0 && (feat.have)(&nothing) < feat.need, "{} is earned by nothing", feat.id);
            assert!(feat.text.ends_with('.') && feat.text.len() < 72, "{}", feat.id);
        }
    }

    #[test]
    fn one_is_earned_once_and_kept() {
        let mut book = Book::default();
        let facts = Facts { kinds: vec![2], people: 23, ..default() };
        assert_eq!(book.earn(&facts, 4, 100), vec![0, 1]);
        assert!(book.earn(&facts, 5, 200).is_empty());
        // the village shrinks again: what was earned stays
        assert!(book.earn(&Facts::default(), 6, 300).is_empty());
        assert_eq!((book.count(), book.earned["people-20"].day), (2, 4));
        let text = serde_json::to_vec(&book).unwrap();
        assert_eq!(serde_json::from_slice::<Book>(&text).unwrap(), book);
        assert_eq!(serde_json::from_slice::<Book>(b"{}").unwrap(), Book::default(), "an older file");
    }

    #[test]
    fn a_new_village_has_earned_nothing_yet() {
        let session = Session::new(World::new(1337, 0, 0), None);
        let facts = Facts::of(&session, Tally::default(), 0);
        assert_eq!(Book::default().earn(&facts, 1, 0), Vec::<usize>::new());
    }

    #[test]
    fn only_raids_beaten_at_home_after_the_first_look_count() {
        let mut world = World::new(1337, 0, 0);
        let mut achievements = Achievements::default();
        assert!(!achievements.battles(&world), "what was before does not count");
        assert!(world.start_raid(0.0, &[1, 0, 0, 0, 0, 0], 0));
        for _ in 0..40 * DAY {
            world.step();
            if !world.battle_active() {
                break;
            }
            assert!(!achievements.battles(&world));
        }
        let won = world.last_report().get(1) == Some(&1);
        assert_eq!(achievements.battles(&world), won);
        assert!(!achievements.battles(&world), "only once");
        assert_eq!(achievements.book.tally, Tally { raids: u32::from(won), ..default() });
    }

    #[test]
    fn dates_are_right() {
        assert_eq!(date(0), "1 January 1970");
        assert_eq!(date(951_782_400), "29 February 2000");
        assert_eq!(date(1_798_070_400), "24 December 2026");
    }
}
