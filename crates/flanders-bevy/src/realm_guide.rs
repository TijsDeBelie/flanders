use std::{env, fs, path::PathBuf};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::{
    Action,
    page::{self, Block, Look},
};
use crate::{session::Session, storage::replace_snapshot, ui_fonts::UiFonts};

const CHAPTERS: [&str; 10] = ["manor", "crown", "homage", "fiefs", "siege", "harbour", "thieves", "town", "fair", "captains"];
/// The chapters on their tabs.
const TABS: [&str; 10] = ["Manor", "Crown", "Homage", "Church", "Siege", "Harbour", "Thieves", "Town", "Fair", "Captains"];
pub(super) const MANOR_CHAPTER: usize = 0;
pub(super) const CROWN_CHAPTER: usize = 1;
pub(super) const CHURCH_CHAPTER: usize = 3;
pub(super) const SIEGE_CHAPTER: usize = 4;
pub(super) const HARBOUR_CHAPTER: usize = 5;
pub(super) const THIEVES_CHAPTER: usize = 6;
pub(super) const TOWN_CHAPTER: usize = 7;
pub(super) const FAIR_CHAPTER: usize = 8;
pub(super) const CAPTAINS_CHAPTER: usize = 9;
/// In what order they stand.
const TAB_ORDER: [usize; 10] = [MANOR_CHAPTER, TOWN_CHAPTER, CROWN_CHAPTER, 2, CHURCH_CHAPTER, FAIR_CHAPTER, HARBOUR_CHAPTER, CAPTAINS_CHAPTER, THIEVES_CHAPTER, SIEGE_CHAPTER];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum SiegeOrder {
    March,
    Ransom,
    Crown,
    TurnBack,
}
const DEMANDS: [(u8, &str, &[&str]); 4] = [
    (
        game_core::CH_TRIBUTE,
        "The Crown's tribute",
        &["Send the carts", "Pay later"],
    ),
    (
        game_core::CH_SUMMONS,
        "A summons to the host",
        &["Send soldiers", "Pay scutage", "Refuse"],
    ),
    (
        game_core::CH_AID,
        "An aid for the king",
        &["Pay the aid", "Refuse"],
    ),
    (
        game_core::CH_PROGRESS,
        "The royal progress",
        &["Lodge the court", "Turn the king away"],
    ),
];

#[derive(Deserialize)]
struct Lesson {
    day: u64,
    title: String,
    #[serde(rename = "where")]
    place: String,
    text: String,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Settings {
    unlock_all_realm: bool,
}

pub(super) struct Guide {
    lessons: Vec<Lesson>,
    settings: Settings,
    path: Option<PathBuf>,
    pub(super) open: bool,
    chapter: usize,
    notice: String,
    march_armed: bool,
    holding: usize,
    /// The neighbour whom wrath is aimed at, or a thief is sent to (a tag).
    aim: i32,
    /// The voyage that is being planned.
    chart: super::harbour_page::Chart,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Decree {
    /// The villeins' week-work in steps of a quarter, 0 to 3.
    Demesne(u8),
    Dues(u8),
    Harvest,
    Manumission,
    Licence,
    Truce,
}

impl Decree {
    fn chapter(self) -> usize {
        match self {
            Self::Demesne(_) | Self::Dues(_) | Self::Harvest | Self::Manumission => 0,
            Self::Licence => CROWN_CHAPTER,
            Self::Truce => 3,
        }
    }

    pub(crate) fn apply(self, world: &mut game_core::World) -> &'static str {
        let result = match self {
            Self::Demesne(step) => world.realm_act(6, i32::from(step)),
            Self::Dues(mask) => world.realm_act(7, world.manor_flat()[4] ^ i32::from(mask)),
            Self::Harvest => world.realm_act(8, 1),
            Self::Manumission => world.realm_act(9, 0),
            Self::Licence => world.buy_licence(),
            Self::Truce => {
                return if world.bishop_act(u8::from(world.bishop_flat()[1] == 0)) {
                    "Sunday truce updated"
                } else {
                    "The bishop refused the change"
                };
            }
        };
        match (self, result) {
            (Self::Demesne(_), 0) => "Demesne updated",
            (Self::Dues(_), 0) => "Manorial dues updated",
            (Self::Harvest, 0) => "Boon-work called",
            (Self::Harvest, -4) => "Available during harvest when no boon-work is active",
            (Self::Manumission, 0) => "Villeins freed",
            (Self::Manumission, -3) => "Requires a Courthouse",
            (Self::Manumission, -4) => "Available once per court week",
            (Self::Manumission, -5) => "There are no villeins to free",
            (Self::Licence, 0) => "Licence granted",
            (Self::Licence, -1) => "Licence already held",
            (Self::Licence, -22) => "The Crown has embargoed your village",
            (_, -6) => "Insufficient resources",
            _ => "This action is unavailable",
        }
    }
}

impl Guide {
    pub(super) fn load() -> Self {
        let mut lessons: std::collections::BTreeMap<String, Lesson> =
            serde_json::from_str(include_str!("../texts/realm-lessons.json"))
                .expect("valid shared realm lessons");
        let path = settings_path();
        let settings = path
            .as_ref()
            .and_then(|path| fs::read(path).ok())
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        Self {
            lessons: CHAPTERS
                .map(|key| lessons.remove(key).expect("all realm chapters"))
                .into(),
            settings,
            path,
            open: false,
            chapter: 0,
            notice: String::new(),
            march_armed: false,
            holding: 0,
            aim: 0,
            chart: super::harbour_page::Chart::default(),
        }
    }

    /// Whether the Homage chapter is open, and the day it opens.
    pub(super) fn homage_open(&self, tick: u64) -> (bool, u64) {
        (self.unlocked(2, tick), self.lessons[2].day)
    }

    /// The chapter that opens on this day and where to find it, unless all are open already.
    pub(super) fn opens_on(&self, day: u64) -> Option<(&str, &str)> {
        let lesson = self.lessons.iter().find(|lesson| lesson.day == day)?;
        (!self.settings.unlock_all_realm).then_some((&lesson.title, &lesson.place))
    }

    fn unlocked(&self, chapter: usize, tick: u64) -> bool {
        self.settings.unlock_all_realm || tick / game_core::DAY + 1 >= self.lessons[chapter].day
    }

    pub(super) fn choose(&mut self, chapter: usize) {
        self.chapter = chapter;
        self.notice.clear();
        self.march_armed = false;
    }

    pub(super) fn toggle_setting(&mut self) {
        self.settings.unlock_all_realm = !self.settings.unlock_all_realm;
        self.notice.clear();
        self.march_armed = false;
        let Some(path) = &self.path else { return };
        let Some(parent) = path.parent() else { return };
        let bytes = serde_json::to_vec(&self.settings).expect("settings serialize");
        if let Err(error) = fs::create_dir_all(parent).and_then(|()| replace_snapshot(path, &bytes))
        {
            warn!(
                "Could not save realm settings to {}: {error}",
                path.display()
            );
            self.notice = "Change applied for this session".into();
        }
    }

    pub(super) fn decree(&mut self, session: &mut Session, decree: Decree) {
        if self.unlocked(decree.chapter(), session.world().tick()) {
            self.notice = session.apply_decree(decree).into();
        }
    }

    /// Sends a bailiff to a neighbour for the runaway villeins there.
    pub(super) fn bailiff(&mut self, session: &mut Session, neighbour: usize) {
        if self.unlocked(0, session.world().tick()) {
            self.notice = session
                .send_errand(neighbour, crate::campaign::Errand::Reclaim)
                .unwrap_or_else(|refusal| refusal);
        }
    }

    pub(super) fn bishop(&mut self, session: &mut Session, action: u8) {
        // (whom the soldiers serve first stands on the page of the homage)
        let chapter = if action >= 5 { 2 } else { CHURCH_CHAPTER };
        if self.unlocked(chapter, session.world().tick()) || session.world().faith().begun {
            self.notice = session.bishop_act(action).into();
        }
    }

    /// Is the Crown's chapter on the page, and may its carts go yet?
    /// How we stand with the king, also for whoever watches a replay.
    pub(super) fn shows_crown(&self, session: &Session) -> bool {
        self.chapter == CROWN_CHAPTER && self.unlocked(CROWN_CHAPTER, session.world().tick())
    }

    pub(super) fn shows_crown_market(&self, session: &Session) -> bool {
        self.shows_crown(session) && !session.is_replay()
    }

    pub(super) fn fiefs_open(&self, session: &Session) -> bool {
        self.unlocked(2, session.world().tick())
    }

    /// An order to do with the Church. (Its page is open as soon as there is a priest.)
    pub(super) fn church(&mut self, session: &mut Session, order: crate::session::faith::ChurchOrder) {
        self.notice = session.church_order(order);
    }

    /// An order to do with the Great Harbour. (Its page is always open.)
    pub(super) fn harbour(&mut self, session: &mut Session, order: crate::session::voyages::HarbourOrder) {
        self.notice = session.harbour_order(order);
    }

    /// An order to do with thieves. (Their page is always open.)
    pub(super) fn thieves(&mut self, session: &mut Session, order: crate::session::crime::ThiefOrder) {
        self.notice = session.thief_order(order);
    }

    /// An order to do with the cloth town. (Its page is always open.)
    pub(super) fn town(&mut self, session: &mut Session, order: crate::session::town::TownOrder) {
        self.notice = session.town_order(order);
    }

    /// An order at the Great Fair. (Its page is always open.)
    pub(super) fn fair(&mut self, session: &mut Session, order: crate::session::fair::FairOrder) {
        self.notice = session.fair_order(order);
    }

    /// An order to do with the captains. (Their page is always open.)
    pub(super) fn captain(&mut self, session: &mut Session, order: crate::session::mercenaries::CaptainOrder) {
        self.notice = session.captain_order(order);
    }

    pub(super) fn chart(&mut self, session: &Session, pick: super::harbour_page::Pick) {
        self.chart.pick(session.world(), pick);
        self.notice.clear();
    }

    pub(super) fn aim(&mut self, tag: i32) {
        self.aim = tag;
        self.notice.clear();
    }

    /// Builds or grants a holding; what came of it.
    pub(super) fn fief(&mut self, session: &mut Session, action: u8, site: u32) -> &str {
        if self.fiefs_open(session) {
            self.notice = session.fief_act(action, site).into();
        }
        &self.notice
    }

    pub(super) fn next_holding(&mut self, world: &game_core::World) {
        let count = holding_sites(world).len().max(1);
        self.holding = (self.holding + 1) % count;
    }

    pub(super) fn answer_crown(&mut self, session: &mut Session, demand: u8, option: u8) {
        if self.unlocked(CROWN_CHAPTER, session.world().tick()) {
            self.notice = session.answer_choice(demand, option).into();
        }
    }

    pub(super) fn siege(&mut self, session: &mut Session, order: SiegeOrder, army: Option<u32>) {
        if !self.unlocked(SIEGE_CHAPTER, session.world().tick()) {
            return;
        }
        let result = match order {
            SiegeOrder::March => {
                let result = session.march_on_crown(army, self.march_armed);
                self.march_armed = result.is_err() && !self.march_armed && army.is_some();
                result
            }
            SiegeOrder::Ransom => session.choose_siege_outcome(crate::royal_siege::Outcome::Ransom),
            SiegeOrder::Crown => session.choose_siege_outcome(crate::royal_siege::Outcome::Crown),
            SiegeOrder::TurnBack => session.turn_back_punitive(),
        };
        if !matches!(order, SiegeOrder::March) {
            self.march_armed = false;
        }
        self.notice = result.unwrap_or_else(|refusal| refusal);
    }

    pub(super) fn send_tribute(&mut self, session: &mut Session) {
        if self.unlocked(CROWN_CHAPTER, session.world().tick()) {
            self.notice = session.send_tribute().into();
        }
    }
}

pub(crate) fn settings_directory() -> Option<PathBuf> {
    settings_path()?.parent().map(PathBuf::from)
}

fn settings_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let base = env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base =
        env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"));
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let base = env::var_os("XDG_CONFIG_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")));
    Some(base?.join("flanders").join("native-settings.json"))
}

#[derive(Component)]
pub(super) struct RealmPanel;
/// The chapter itself, and what stands under it.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) enum RealmPart {
    Chapter,
    Foot,
}

pub(super) fn layout(commands: &mut Commands) {
    commands
        .spawn((RealmPanel, super::ledger::pane_bundle()))
        .with_children(|panel| {
            panel.spawn((RealmPart::Chapter, page::body()));
            panel.spawn((super::crown_market::CrownMarket, page::body()));
            panel.spawn((RealmPart::Foot, page::body()));
        });
}

fn holding_sites(world: &game_core::World) -> Vec<[f32; 4]> {
    world.manor_sites_flat().chunks_exact(4)
        .filter(|site| site[3] != 0.0 || world.fief_kind(site[0] as u32) != 0)
        .filter_map(|site| site.try_into().ok())
        .collect()
}

/// Who holds from whom, the Crown at the top (main.ts `feudalTreeHtml`).
fn feudal_tree(session: &Session) -> String {
    const CHURCH: i32 = -2;
    struct Member<'a> {
        name: &'a str,
        tag: i32,
        world: &'a game_core::World,
    }
    fn branch(members: &[Member], lord: i32, depth: usize, shown: &mut Vec<i32>, out: &mut String) {
        for member in members.iter().filter(|member| member.world.liege_tag() == lord) {
            if shown.contains(&member.tag) {
                continue;
            }
            shown.push(member.tag);
            let title = member.world.realm_flat().get(4).copied().unwrap_or(0);
            let title = crate::campaign::TITLES.get(title as usize).copied().unwrap_or("");
            out.push_str(&format!("\n{}└ {} · {title}", "      ".repeat(depth), member.name));
            branch(members, member.tag, depth + 1, shown, out);
        }
    }
    let mut members = vec![Member {
        name: "You",
        tag: session.my_tag(),
        world: session.world(),
    }];
    members.extend(session.rivals().iter().map(|rival| Member {
        name: rival.name,
        tag: rival.tag,
        world: &rival.world,
    }));
    let mut shown = Vec::new();
    let mut out = "The Crown".to_string();
    branch(&members, -1, 0, &mut shown, &mut out);
    if members.iter().any(|member| member.world.liege_tag() == CHURCH) {
        out.push_str("\nThe Bishop");
        branch(&members, CHURCH, 0, &mut shown, &mut out);
    }
    // (a lord who is not in this world)
    for member in &members {
        if !shown.contains(&member.tag) {
            out.push_str(&format!("\n{} · holds from a distant lord", member.name));
        }
    }
    out
}

/// The heir who leads the village's armies, and the officers of the hall: the first villagers.
fn court(world: &game_core::World, roster: &crate::villagers::Roster) -> String {
    const OFFICES: [&str; 4] = ["Steward", "Marshal", "Chaplain", "Reeve"];
    let heir = world.hero_name();
    let mut out = if heir.is_empty() { String::new() } else { format!("Heir: {heir}\n") };
    let mut people: Vec<_> = roster.rows.iter().collect();
    people.sort_by_key(|row| row.id);
    let officers: Vec<_> = OFFICES
        .iter()
        .zip(people)
        .map(|(office, row)| format!("{office} {}", row.name))
        .collect();
    if !officers.is_empty() {
        out.push_str(&format!("{}\n", officers.join(" · ")));
    }
    out
}

/// The bishop, who speaks for the Church in this land.
fn bishop(session: &Session) -> Vec<Block> {
    let world = session.world();
    let bishop = world.bishop_flat();
    let truce = bishop[1] != 0;
    let mut out = Vec::new();
    if bishop[2] != 0 {
        out.push(Block::Warning("Excommunicated: chapels give no happiness.".into()));
    }
    let mut orders = vec![Block::Switch {
        name: "Truce of God".into(),
        what: "No war on Sundays. Starting one then costs 20 opinion and 5 honour.".into(),
        on: truce,
        action: Action::Decree(Decree::Truce),
    }];
    if world.bishop_vassal() {
        orders.push(Block::offer("The bishop is your lord", "His protection, for your service", "Leave him", Some(Action::BishopOrder(4)), Look::Stern));
    } else if bishop[0] >= 20
        && bishop[2] == 0
        && world.liege_tag() == -1
        && world.realm_flat().get(13..).is_some_and(|charters| charters.contains(&4))
    {
        orders.push(Block::offer("Homage to the bishop", "He protects you, and you serve him", "Do homage", Some(Action::BishopOrder(3)), Look::Plain));
    }
    if bishop[2] != 0 {
        orders.push(Block::offer("Penance", "He takes you back into the Church", "300 gold", Some(Action::BishopOrder(2)), Look::Plain));
    }
    out.push(Block::Card("The bishop", orders));
    out
}

fn fiefs(world: &game_core::World, chosen: usize) -> Vec<Block> {
    let sites = holding_sites(world);
    if sites.is_empty() {
        return vec![Block::Text("Clear an outlaw camp to found a holding there.".into())];
    }
    let position = chosen % sites.len();
    let [id, x, z, _] = sites[position];
    let site = id as u32;
    let at = Vec2::new(x - world.origin_x() as f32, z - world.origin_y() as f32);
    let holding = world.fiefs_flat();
    let record = holding.chunks_exact(3).find(|entry| entry[0] as u32 == site);
    let title = match record {
        Some([_, _, holder]) if *holder != 0 => "Granted to a vassal",
        Some([_, 1, _]) => "Manor House",
        Some([_, 2, _]) => "Tower House",
        Some([_, 3, _]) => "Knight's fee",
        _ => "Cleared camp",
    };
    let mut look = vec![("Look at it".to_string(), Some(Action::LookAt(at)), Look::Plain)];
    if sites.len() > 1 {
        look.push(("Next holding".into(), Some(Action::NextHolding), Look::Plain));
    }
    let mut out = vec![
        Block::Text(format!("{title}, {} of {}", position + 1, sites.len())),
        Block::Buttons(look),
    ];
    match record {
        None => out.extend([
            Block::offer("Manor House", "100 gold, 60 stone", "Build", Some(Action::FiefOrder(1, site)), Look::Plain),
            Block::offer("Tower House", "150 gold, 60 stone", "Build", Some(Action::FiefOrder(2, site)), Look::Plain),
        ]),
        Some([_, 1, 0]) => out.push(Block::offer(
            "A knight for this manor",
            "He holds it from you and serves you with his men",
            "Grant it",
            Some(Action::FiefOrder(3, site)),
            Look::Plain,
        )),
        _ => {}
    }
    out
}

/// What the king asks now, with an answer on every line and what it costs.
fn demand(world: &game_core::World) -> Option<Block> {
    let asked = world.choice_flat().first().copied()?;
    let &(kind, title, labels) = DEMANDS.iter().find(|(kind, ..)| i32::from(*kind) == asked)?;
    let mut card = Vec::new();
    if kind == game_core::CH_SUMMONS {
        card.push(Block::Text(format!("The king asks for {} soldiers.", world.crown_flat()[7])));
    }
    for (option, label) in labels.iter().enumerate() {
        let cost = world
            .choice_cost(option as u8)
            .chunks_exact(2)
            .filter_map(|line| {
                let name = super::RESOURCES.get(line[0] as usize)?;
                Some(format!("{} {}", line[1], name.to_lowercase()))
            })
            .collect::<Vec<_>>()
            .join(", ");
        let action = Action::CrownResponse { demand: kind, option: option as u8 };
        card.push(Block::offer(*label, cost, "Answer", Some(action), Look::Plain));
    }
    Some(Block::Card(title, card))
}

fn homage(session: &Session, roster: &crate::villagers::Roster, holding: usize) -> Vec<Block> {
    let world = session.world();
    let lord = if world.liege_tag() == -1 {
        "The Crown"
    } else if world.bishop_vassal() {
        "The bishop"
    } else {
        "A neighbour"
    };
    let mut out = vec![
        Block::Stats(vec![(world.honour().to_string(), "Your honour"), (lord.into(), "Your lord")]),
        Block::Card("Who holds from whom", vec![Block::Text(feudal_tree(session))]),
    ];
    let court = court(world, roster);
    if !court.is_empty() {
        out.push(Block::Card("Your court", vec![Block::Text(court.trim_end().to_string())]));
    }
    out.push(Block::offer(
        "Homage, letters and vassals",
        "On the page of each neighbour",
        "Neighbours (P)",
        Some(Action::Pane(super::Pane::Embassy)),
        Look::Plain,
    ));
    let crown_first = world.crown_precedence();
    out.push(Block::Card(
        "Whom your soldiers serve first",
        vec![Block::Choice(vec![
            ("Your own lord".into(), Action::BishopOrder(5), !crown_first),
            ("The Crown".into(), Action::BishopOrder(6), crown_first),
        ])],
    ));
    out.push(Block::Card("Fiefs", fiefs(world, holding)));
    out
}

fn siege(session: &Session) -> Vec<Block> {
    let Some((summary, waiting)) = session.siege() else {
        return vec![Block::Text("The royal city is not part of this game.".into())];
    };
    let mut out = Vec::new();
    if waiting {
        out.push(Block::Card(
            "The keep has fallen",
            vec![
                Block::offer("A ransom", "The king pays, and keeps his crown", "Take it", Some(Action::Siege(SiegeOrder::Ransom)), Look::Plain),
                Block::offer("The crown", "Flanders is yours, and you will have to hold it", "Take it", Some(Action::Siege(SiegeOrder::Crown)), Look::Plain),
            ],
        ));
    }
    out.push(Block::Card("The royal city", vec![
        Block::Text(summary),
        Block::Buttons(vec![("Go to the royal city".into(), Some(Action::VisitCity), Look::Plain)]),
    ]));
    out.push(Block::Card("Orders", vec![
        Block::offer("March on the city", "The army you selected goes; the king calls it rebellion", "March", Some(Action::Siege(SiegeOrder::March)), Look::Stern),
        Block::offer("The king's punitive army", "Pay, and it goes home", "Pay it off", Some(Action::Siege(SiegeOrder::TurnBack)), Look::Plain),
    ]));
    out
}

fn chapter(guide: &Guide, session: &Session, roster: &crate::villagers::Roster) -> Vec<Block> {
    let world = session.world();
    let lesson = &guide.lessons[guide.chapter];
    let tabs = TAB_ORDER.map(|chapter| (TABS[chapter].to_string(), Action::Lesson(chapter), chapter == guide.chapter)).into();
    let mut out = vec![Block::Choice(tabs), Block::Heading("Your realm", lesson.title.clone())];
    let early = guide.chapter == CHURCH_CHAPTER && world.faith().begun || matches!(guide.chapter, HARBOUR_CHAPTER | THIEVES_CHAPTER | TOWN_CHAPTER | FAIR_CHAPTER | CAPTAINS_CHAPTER);
    if !early && !guide.unlocked(guide.chapter, world.tick()) {
        out.push(Block::Text(format!("This chapter opens on day {}. What it will be about:", lesson.day)));
        out.push(Block::Muted(lesson.text.replace('\u{2019}', "'")));
        return out;
    }
    out.push(Block::Muted(lesson.text.replace('\u{2019}', "'")));
    if !guide.notice.is_empty() {
        out.push(Block::Slip(guide.notice.clone()));
    }
    out.extend(match guide.chapter {
        MANOR_CHAPTER => super::manor_page::page(session),
        CROWN_CHAPTER => demand(world).into_iter().chain(super::crown_page::page(world)).collect(),
        2 => homage(session, roster, guide.holding),
        SIEGE_CHAPTER => siege(session),
        HARBOUR_CHAPTER => super::harbour_page::page(session, guide.chart),
        THIEVES_CHAPTER => super::den_page::page(session, guide.aim),
        TOWN_CHAPTER => super::town_page::page(session),
        FAIR_CHAPTER => super::fair_page::page(session),
        CAPTAINS_CHAPTER => super::captains_page::page(session),
        _ => super::church_page::page(session, guide.aim).into_iter().chain(bishop(session)).collect(),
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unlocks_each_chapter_at_the_browser_day_boundary() {
        let mut guide = Guide::load();
        guide.settings.unlock_all_realm = false;
        assert!(guide.unlocked(0, 0));
        for chapter in 1..5 {
            let first_tick = chapter as u64 * game_core::DAY;
            assert!(!guide.unlocked(chapter, first_tick - 1));
            assert!(guide.unlocked(chapter, first_tick));
        }
        guide.settings.unlock_all_realm = true;
        assert!((0..5).all(|chapter| guide.unlocked(chapter, 0)));
    }

    #[test]
    fn a_locked_decree_cannot_mutate_the_village() {
        let mut guide = Guide::load();
        guide.settings.unlock_all_realm = false;
        let world = game_core::World::new(1337, 0, 0);
        let before = world.state_hash();
        let mut session = Session::new(world, None);
        guide.decree(&mut session, Decree::Truce);
        assert_eq!(session.world().state_hash(), before);
        guide.settings.unlock_all_realm = true;
        guide.decree(&mut session, Decree::Truce);
        assert_ne!(session.world().state_hash(), before);
    }
}

type ViewState = (u64, usize, (usize, i32), bool, bool, String, usize);

pub(super) fn update(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    roster: Res<crate::villagers::Roster>,
    menu: Res<super::ConstructionMenu>,
    fonts: Res<UiFonts>,
    panel: Option<Single<&mut Node, With<RealmPanel>>>,
    mut parts: Query<(Entity, &RealmPart, &mut Node), Without<RealmPanel>>,
    mut previous: Local<Option<ViewState>>,
    mut seen: Local<[Option<Vec<Block>>; 2]>,
) {
    let (Some(session), Some(mut panel)) = (session, panel) else {
        return;
    };
    let guide = &menu.guide;
    let open = guide.open;
    let all = guide.settings.unlock_all_realm;
    let state = (
        session.revision(),
        guide.chapter,
        (guide.holding, guide.aim),
        open,
        all,
        guide.notice.clone(),
        roster.rows.len().min(4),
    );
    if previous.as_ref() == Some(&state) {
        return;
    }
    *previous = Some(state);
    panel.display = if open { Display::Flex } else { Display::None };
    if !open {
        return;
    }
    for (entity, part, mut node) in &mut parts {
        let blocks = match part {
            RealmPart::Chapter => chapter(guide, &session, &roster),
            RealmPart::Foot => vec![Block::Switch {
                name: "All chapters from the start".into(),
                what: "Instead of one more every day".into(),
                on: all,
                action: Action::RealmSetting,
            }],
        };
        page::refresh(&mut commands, (entity, &mut node), &fonts, &mut seen[*part as usize], Some(blocks));
    }
}
