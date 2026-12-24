use std::{env, fs, path::PathBuf};

use bevy::{prelude::*, ui::FocusPolicy};
use serde::{Deserialize, Serialize};

use super::{ACTIVE, Action, BUTTON, PAPER_INK, button};
use crate::{help::HelpState, session::Session, storage::replace_snapshot};

const CHAPTERS: [&str; 5] = ["manor", "crown", "homage", "fiefs", "siege"];
pub(super) const MANOR_CHAPTER: usize = 0;
pub(super) const CROWN_CHAPTER: usize = 1;
pub(super) const SIEGE_CHAPTER: usize = 4;

#[derive(Clone, Copy)]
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
}

#[derive(Clone, Copy)]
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
            serde_json::from_str(include_str!("../../../web/src/realm-lessons.json"))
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
        }
    }

    /// Whether the Homage chapter is open, and the day it opens.
    pub(super) fn homage_open(&self, tick: u64) -> (bool, u64) {
        (self.unlocked(2, tick), self.lessons[2].day)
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
        if self.unlocked(3, session.world().tick()) {
            self.notice = session.bishop_act(action).into();
        }
    }

    /// Is the Crown's chapter on the page, and may its carts go yet?
    pub(super) fn shows_crown_market(&self, session: &Session) -> bool {
        self.chapter == CROWN_CHAPTER
            && !session.is_replay()
            && self.unlocked(CROWN_CHAPTER, session.world().tick())
    }

    pub(super) fn fiefs_open(&self, session: &Session) -> bool {
        self.unlocked(3, session.world().tick())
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
#[derive(Component)]
pub(super) struct RealmText;
#[derive(Component)]
pub(super) struct SettingLabel;
#[derive(Component)]
pub(super) struct RealmActions(usize);
#[derive(Component)]
pub(super) struct CrownResponses(u8);
#[derive(Component)]
pub(super) struct SiegeChoice;
#[derive(Component)]
pub(super) struct DomainActions;

pub(super) fn layout(commands: &mut Commands, guide: &Guide) {
    commands
        .spawn((RealmPanel, super::ledger::pane_bundle()))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(4.0),
                    row_gap: Val::Px(4.0),
                    ..default()
                })
                .with_children(|row| {
                    for (chapter, lesson) in guide.lessons.iter().enumerate() {
                        button(row, lesson.title.clone(), Action::Lesson(chapter));
                    }
                });
            panel.spawn((
                RealmText,
                Text::new(""),
                TextFont::from_font_size(16.0),
                TextColor(PAPER_INK),
            ));
            panel.spawn((
                DomainActions,
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(4.0),
                    display: Display::None,
                    ..default()
                },
            ));
            for (chapter, decrees) in [
                (
                    CROWN_CHAPTER,
                    &[(Decree::Licence, "Buy licence to crenellate")][..],
                ),
                (3, &[(Decree::Truce, "Toggle Sunday truce")]),
                (SIEGE_CHAPTER, &[][..]),
            ] {
                panel
                    .spawn((
                        RealmActions(chapter),
                        Node {
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(4.0),
                            row_gap: Val::Px(4.0),
                            ..default()
                        },
                    ))
                    .with_children(|row| {
                        for (decree, title) in decrees {
                            button(row, (*title).into(), Action::Decree(*decree));
                        }
                        if chapter == CROWN_CHAPTER {
                            button(row, "Send outstanding tribute".into(), Action::SendTribute);
                        }
                        if chapter == SIEGE_CHAPTER {
                            button(row, "Go to the royal city".into(), Action::VisitCity);
                            button(
                                row,
                                "March the selected army on the royal city".into(),
                                Action::Siege(SiegeOrder::March),
                            );
                            button(
                                row,
                                "Pay off the punitive army".into(),
                                Action::Siege(SiegeOrder::TurnBack),
                            );
                        }
                    });
            }
            panel.spawn((
                super::crown_market::CrownMarket,
                Node {
                    display: Display::None,
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(7.0),
                    ..default()
                },
            ));
            panel
                .spawn((
                    SiegeChoice,
                    Node {
                        display: Display::None,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(4.0),
                        row_gap: Val::Px(4.0),
                        ..default()
                    },
                ))
                .with_children(|row| {
                    button(
                        row,
                        "Take the ransom".into(),
                        Action::Siege(SiegeOrder::Ransom),
                    );
                    button(
                        row,
                        "Take the crown".into(),
                        Action::Siege(SiegeOrder::Crown),
                    );
                });
            for (demand, _, options) in DEMANDS {
                panel
                    .spawn((
                        CrownResponses(demand),
                        Node {
                            display: Display::None,
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(4.0),
                            row_gap: Val::Px(4.0),
                            ..default()
                        },
                    ))
                    .with_children(|row| {
                        for (option, label) in options.iter().enumerate() {
                            button(
                                row,
                                (*label).into(),
                                Action::CrownResponse {
                                    demand,
                                    option: option as u8,
                                },
                            );
                        }
                    });
            }
            panel.spawn((
                Action::RealmSetting,
                Interaction::None,
                FocusPolicy::Block,
                BackgroundColor(BUTTON),
                Node {
                    padding: UiRect::all(Val::Px(7.0)),
                    ..default()
                },
                children![(
                    SettingLabel,
                    Text::new(""),
                    TextFont::from_font_size(15.0),
                    TextColor(PAPER_INK)
                )],
            ));
        });
}

fn holding_sites(world: &game_core::World) -> Vec<[f32; 4]> {
    world.manor_sites_flat().chunks_exact(4)
        .filter(|site| site[3] != 0.0 || world.fief_kind(site[0] as u32) != 0)
        .filter_map(|site| site.try_into().ok())
        .collect()
}

pub(super) fn domain_text(parent: &mut ChildSpawnerCommands, text: impl Into<String>) {
    parent.spawn((
        Text::new(text.into()),
        TextFont::from_font_size(15.0),
        TextColor(PAPER_INK),
    ));
}

pub(super) fn update_domain(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    menu: Res<super::ConstructionMenu>,
    panel: Option<Single<(Entity, &mut Node), With<DomainActions>>>,
    mut previous: Local<Option<(u64, usize, usize, bool)>>,
) {
    let (Some(session), Some(panel)) = (session, panel) else { return };
    let (entity, mut panel) = panel.into_inner();
    let guide = &menu.guide;
    let world = session.world();
    let chapter = guide.chapter;
    let visible = guide.open && matches!(chapter, 0 | 3) && guide.unlocked(chapter, world.tick());
    let state = (session.revision(), chapter, guide.holding, visible);
    if *previous == Some(state) {
        return;
    }
    *previous = Some(state);
    panel.display = if visible { Display::Flex } else { Display::None };
    commands.entity(entity).despawn_children();
    if !visible {
        return;
    }
    commands.entity(entity).with_children(|panel| {
        let group = Node {
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(4.0),
            row_gap: Val::Px(4.0),
            ..default()
        };
        if chapter == 0 {
            super::manor_page::orders(panel, &session);
            return;
        }
        let bishop = world.bishop_flat();
        panel.spawn(group.clone()).with_children(|row| {
            if world.bishop_vassal() {
                button(row, "Leave the bishop's protection".into(), Action::BishopOrder(4));
            } else if bishop[0] >= 20 && bishop[2] == 0 && world.liege_tag() == -1
                && world.realm_flat().get(13..).is_some_and(|charters| charters.contains(&4))
            {
                button(row, "Do homage to the bishop".into(), Action::BishopOrder(3));
            }
            let (priority, text) = if world.crown_precedence() {
                (5, "Prioritize local service")
            } else {
                (6, "Prioritize Crown service")
            };
            button(row, text.into(), Action::BishopOrder(priority));
            if bishop[2] != 0 {
                button(row, "Do penance (300 gold)".into(), Action::BishopOrder(2));
            }
        });
        let sites = holding_sites(world);
        if sites.is_empty() {
            domain_text(panel, "Clear an outlaw camp to found a holding there.");
            return;
        }
        let position = guide.holding % sites.len();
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
        domain_text(panel, format!("{title} · site {} of {}", position + 1, sites.len()));
        panel.spawn(group.clone()).with_children(|row| {
            button(row, "Look at the site".into(), Action::LookAt(at));
            if sites.len() > 1 {
                button(row, "Next holding".into(), Action::NextHolding);
            }
        });
        panel.spawn(group).with_children(|row| match record {
            None => {
                button(row, "Manor House (100 gold, 60 stone)".into(), Action::FiefOrder(1, site));
                button(row, "Tower House (150 gold, 60 stone)".into(), Action::FiefOrder(2, site));
            }
            Some([_, 1, 0]) => button(row, "Enfeoff a knight".into(), Action::FiefOrder(3, site)),
            _ => {}
        });
    });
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

type ViewState = (u64, usize, bool, bool, String);

pub(super) fn update(
    session: Option<NonSend<Session>>,
    menu: Res<super::ConstructionMenu>,
    help: Res<HelpState>,
    panel: Option<Single<&mut Node, With<RealmPanel>>>,
    mut text: Query<&mut Text, (With<RealmText>, Without<SettingLabel>)>,
    mut setting: Query<&mut Text, (With<SettingLabel>, Without<RealmText>)>,
    mut actions: Query<
        (&RealmActions, &mut Node),
        (
            Without<RealmPanel>,
            Without<CrownResponses>,
            Without<SiegeChoice>,
        ),
    >,
    mut responses: Query<(&CrownResponses, &mut Node), Without<RealmPanel>>,
    choice: Option<
        Single<
            &mut Node,
            (
                With<SiegeChoice>,
                Without<RealmPanel>,
                Without<CrownResponses>,
                Without<RealmActions>,
            ),
        >,
    >,
    mut previous: Local<Option<ViewState>>,
) {
    let (Some(session), Some(mut panel)) = (session, panel) else {
        return;
    };
    let guide = &menu.guide;
    let open = guide.open && !help.is_open();
    let all = guide.settings.unlock_all_realm;
    let state = (
        session.revision(),
        guide.chapter,
        open,
        all,
        guide.notice.clone(),
    );
    if previous.as_ref() == Some(&state) {
        return;
    }
    *previous = Some(state);
    panel.display = if open { Display::Flex } else { Display::None };
    if !open {
        return;
    }
    let world = session.world();
    let unlock = guide.unlocked(guide.chapter, world.tick());
    let active_demand = if guide.chapter == CROWN_CHAPTER && unlock {
        world.choice_flat().first().copied()
    } else {
        None
    };
    for (row, mut node) in &mut responses {
        node.display = if active_demand == Some(i32::from(row.0)) {
            Display::Flex
        } else {
            Display::None
        };
    }
    if let Some(mut choice) = choice {
        let waiting = guide.chapter == SIEGE_CHAPTER
            && unlock
            && session.siege().is_some_and(|(_, waiting)| waiting);
        choice.display = if waiting {
            Display::Flex
        } else {
            Display::None
        };
    }
    for (row, mut node) in &mut actions {
        node.display = if row.0 == guide.chapter && unlock {
            Display::Flex
        } else {
            Display::None
        };
    }
    if let Ok(mut setting) = setting.single_mut() {
        setting.0 = format!(
            "Unlock all feudal chapters  [{}]",
            if all { "On" } else { "Off" }
        );
    }
    if let Ok(mut text) = text.single_mut() {
        let lesson = &guide.lessons[guide.chapter];
        text.0 = if !unlock {
            format!("{} opens on Day {}", lesson.title, lesson.day)
        } else {
            let overview = match guide.chapter {
                0 => super::manor_page::text(world),
                CROWN_CHAPTER => {
                    let crown = world.crown_flat();
                    let licence = if crown[8] != 0 {
                        "Granted".into()
                    } else {
                        format!("{} gold", crown[9])
                    };
                    let mut summary = format!(
                        "Crown opinion {} | Licence {licence}\nTribute owed  {} grain, {} iron, {} gold\nCarts to the Crown {} | On their way home {}",
                        crown[0], crown[1], crown[2], crown[3], crown[21], crown[22]
                    );
                    if let Some((kind, title, labels)) = DEMANDS
                        .iter()
                        .find(|(kind, _, _)| active_demand == Some(i32::from(*kind)))
                    {
                        summary.push_str(&format!("\n\n{title}"));
                        if *kind == game_core::CH_SUMMONS {
                            summary.push_str(&format!(" ({} soldiers)", crown[7]));
                        }
                        for (option, label) in labels.iter().enumerate() {
                            let cost = world.choice_cost(option as u8);
                            let cost = cost
                                .chunks_exact(2)
                                .filter_map(|line| {
                                    super::RESOURCES
                                        .get(line[0] as usize)
                                        .map(|name| format!("{} {name}", line[1]))
                                })
                                .collect::<Vec<_>>()
                                .join(", ");
                            if !cost.is_empty() {
                                summary.push_str(&format!("\n{label} ({cost})"));
                            }
                        }
                    }
                    summary
                }
                2 => {
                    let liege = world.liege_tag();
                    format!(
                        "Honour {} | {}\nOpen Neighbours (P) to offer homage, answer letters and summon vassals.",
                        world.honour(),
                        if liege == -1 {
                            "Tenant of the Crown"
                        } else if world.bishop_vassal() {
                            "Vassal of the bishop"
                        } else {
                            "Holds from a neighbouring lord"
                        }
                    )
                }
                SIEGE_CHAPTER => session.siege().map_or_else(
                    || "The royal city is not part of this game.".into(),
                    |(summary, _)| summary,
                ),
                3 => {
                    let bishop = world.bishop_flat();
                    format!(
                        "Bishop opinion {} | Sunday truce {}",
                        bishop[0],
                        if bishop[1] == 0 { "Off" } else { "On" }
                    )
                }
                _ => String::new(),
            };
            [
                lesson.text.replace('’', "'"),
                overview,
                guide.notice.clone(),
            ]
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
        };
    }
}

pub(super) fn selected(guide: &Guide, action: Action) -> Option<Color> {
    match action {
        Action::RealmToggle if guide.open => Some(ACTIVE),
        Action::Lesson(chapter) if guide.chapter == chapter => Some(ACTIVE),
        Action::RealmSetting if guide.settings.unlock_all_realm => Some(ACTIVE),
        _ => None,
    }
}
