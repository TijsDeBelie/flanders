#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.

use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, ImageSampler, ImageType},
    input::{
        ButtonState,
        keyboard::KeyboardInput,
        mouse::{AccumulatedMouseScroll, MouseScrollUnit},
    },
    prelude::*,
    ui::{FocusPolicy, UiSystems},
};
use serde::Deserialize;

#[path = "realm_guide.rs"]
pub(crate) mod realm_guide;
use realm_guide::{Decree, Guide, RealmPanel, SiegeOrder};
#[path = "army_menu.rs"]
pub(crate) mod army_menu;
#[path = "neighbours_menu.rs"]
pub(crate) mod neighbours_menu;
use army_menu::{ArmyAction, ArmyMenu, ArmyPanel};
use neighbours_menu::{NeighbourAction, NeighboursMenu};
#[path = "ledger.rs"]
pub(crate) mod ledger;
pub(crate) use ledger::Pane;
use ledger::{LedgerArea, LedgerScroll};
#[path = "bell.rs"]
pub(crate) mod bell;
#[path = "market.rs"]
mod market;
#[path = "page.rs"]
mod page;
#[path = "crown_market.rs"]
mod crown_market;
#[path = "church_page.rs"]
mod church_page;
#[path = "den_page.rs"]
mod den_page;
#[path = "town_page.rs"]
mod town_page;
#[path = "captains_page.rs"]
mod captains_page;
#[path = "fair_page.rs"]
mod fair_page;
#[path = "harbour_page.rs"]
mod harbour_page;
#[path = "crown_page.rs"]
mod crown_page;
#[path = "manor_page.rs"]
mod manor_page;
#[path = "topbar.rs"]
mod topbar;
#[path = "selected.rs"]
mod selected;
#[path = "wild_page.rs"]
mod wild_page;
#[path = "territory_page.rs"]
mod territory_page;
pub(crate) use selected::GarrisonOrder;
pub(crate) use selected::option_block;
#[path = "tutorial.rs"]
pub(crate) mod tutorial;
#[path = "growth_tree.rs"]
pub(crate) mod growth_tree;
#[path = "village_choices.rs"]
mod village_choices;
use topbar::StockStrip;
use village_choices::DecisionPanel;

use crate::{
    camera::Orbit,
    help::{HelpInput, HelpState},
    scene::WorldScene,
    session::{Session, TICKS_PER_SECOND},
    ui_fonts::UiFonts,
};

const INK: Color = Color::srgb_u8(238, 224, 193);
const BUTTON: Color = Color::srgb_u8(67, 55, 39);
const ACTIVE: Color = Color::srgb_u8(100, 79, 45);
const WOOD_EDGE: Color = Color::srgb_u8(107, 85, 54);
const PAPER: Color = Color::srgb_u8(239, 228, 200);
const PAPER_EDGE: Color = Color::srgb_u8(205, 185, 141);
pub(crate) const PAPER_INK: Color = Color::srgb_u8(56, 40, 26);
const PAPER_2: Color = Color::srgb_u8(228, 213, 176);
const BAD_INK: Color = Color::srgb_u8(176, 62, 46);
const GOLD: Color = Color::srgb_u8(217, 181, 106);
/// Whether the pointer is on the Upgrade button: the ground then shows the bigger building.
#[derive(Resource, Default)]
pub(crate) struct UpgradePointed(pub bool);

fn point_at_upgrade(buttons: Query<(&Action, &Interaction)>, mut pointed: ResMut<UpgradePointed>) {
    let on = buttons
        .iter()
        .any(|(action, on)| matches!(action, Action::Upgrade) && *on != Interaction::None);
    if pointed.0 != on {
        pointed.0 = on;
    }
}

pub(crate) const RESOURCES: [&str; game_core::GOODS] = [
    "Wood",
    "Planks",
    "Stone",
    "Clay",
    "Bricks",
    "Iron ore",
    "Iron",
    "Gold ore",
    "Gold",
    "Charcoal",
    "Grain",
    "Tools",
    "Fish",
    "Smoked fish",
    "Bread",
    "Meat",
    "Smoked meat",
    "Wool",
    "Cloth",
];
const CATEGORIES: [&str; 8] = [
    "Housing",
    "Food",
    "Gathering",
    "Industry",
    "Defence",
    "Civic",
    "Land",
    "Roads",
];
const LAND_CATEGORY: u8 = 6;
const ALL_CATEGORIES: u8 = u8::MAX;
/// A part of the interface that lies over the world: nothing under it reacts to the pointer.
#[derive(Component)]
pub(crate) struct CoversWorld;

/// How far the ledger reaches in from the right edge of the window.
pub(crate) const LEDGER_EDGE: f32 = ledger::RIGHT + ledger::WIDTH;

/// The ground tools' cards (ui.ts `PAINT_DESC` and the ones after it): the icon, the name, what the
/// tool does and the words that a search finds it by.
const GROUND_TOOLS: [(usize, &str, &str, &str); 3] = [
    (
        30,
        "Paint Ground",
        "Paints the ground with a brush or by dragging out an area: lush grass, dry meadow, packed earth, gravel, sand, a flower meadow, forest floor or mud. Wipe brings back the natural ground. It only changes the look.",
        "paint brush texture dirt gravel sand meadow flowers mud grass area wipe",
    ),
    (
        31,
        "Plant Trees",
        "Plants young trees with a brush, so forests can grow back for woodcutters and hunters. A Forester does it for you.",
        "forest wood tree forester grow saplings",
    ),
    (
        34,
        "Level Ground",
        "Levels a round patch to a height you choose, or to that of the land just outside it. Fills pits, cuts bumps and takes away any ditch or earthworks inside. Buildings in the patch must already stand at that height.",
        "flatten terrain height ditch",
    ),
];

#[derive(Deserialize, Default)]
struct Definition {
    id: u8,
    cat: u8,
    name: String,
    desc: String,
    cost: Vec<(usize, i32)>,
    #[serde(rename = "maxTier")]
    max_tier: u8,
    #[serde(default)]
    inputs: Vec<(usize, i32)>,
    #[serde(default)]
    outputs: Vec<(usize, i32)>,
    #[serde(default)]
    cycle: u32,
    #[serde(default)]
    jobs: u32,
    #[serde(default)]
    housing: u32,
    /// Design options (main.ts `opts`): name, what it does, the tier it needs.
    #[serde(default)]
    opts: Vec<DesignOption>,
    /// The smokehouse's meat recipe.
    #[serde(default, rename = "alternateRecipe")]
    alternate_recipe: Option<Recipe>,
    /// The pasture's winter feed.
    #[serde(default, rename = "winterRecipe")]
    winter_recipe: Option<Recipe>,
}

#[derive(Deserialize, Clone, Default)]
struct DesignOption {
    n: String,
    d: String,
    t: u8,
}

/// A building's inputs and outputs per cycle.
#[derive(Deserialize, Clone, Default)]
struct Recipe {
    #[serde(default)]
    inputs: Vec<(usize, i32)>,
    #[serde(default)]
    outputs: Vec<(usize, i32)>,
}

#[derive(Resource)]
pub(crate) struct ConstructionMenu {
    definitions: Vec<Definition>,
    open: bool,
    pointer_over: bool,
    category: u8,
    query: String,
    searching: bool,
    /// The Villagers sheet's search (main.ts `#villager-search`), and whether it takes the keys.
    villager_query: String,
    villager_typing: bool,
    /// The Workers sheet's filter and order (`village_report::WORK_FILTERS`, `WORK_SORTS`).
    work_filter: u8,
    work_sort: u8,
    /// Of which kinds of building the Workers sheet shows each one, though there are many.
    work_open: std::collections::BTreeSet<u8>,
    guide: Guide,
    army: ArmyMenu,
    neighbours: NeighboursMenu,
    /// Whether the ledger on the right is out (it folds away to the screen edge).
    shown: bool,
    pane: Pane,
    /// The pane to go back to when the selection is cleared.
    before_selection: Option<Pane>,
    /// Which sheets of the Village pane are open (`ledger::Section`).
    sections: [bool; ledger::SECTIONS],
    /// The sheet to scroll to, once it is laid out (in how many frames).
    scroll_to: Option<(ledger::Section, u8)>,
    /// The resource the Stock pane's breakdown shows.
    /// Whose comings and goings the Stock pane breaks down: a resource, or all the food.
    flow_resource: usize,
    rounds: topbar::Rounds,
    map_context: Option<MapContext>,
    map_context_revision: u64,
}

struct MapContext {
    anchor: Vec2,
    title: String,
    actions: Vec<(String, Action)>,
}

impl ConstructionMenu {
    fn new() -> Self {
        Self {
            definitions: serde_json::from_str(&game_core::catalog())
                .expect("valid building catalog"),
            open: true,
            pointer_over: false,
            category: ALL_CATEGORIES,
            query: String::new(),
            searching: false,
            villager_query: String::new(),
            villager_typing: false,
            work_filter: 0,
            work_sort: 0,
            work_open: default(),
            guide: Guide::load(),
            army: ArmyMenu::load(),
            neighbours: NeighboursMenu::new(),
            shown: true,
            pane: Pane::Build,
            before_selection: None,
            sections: [false; ledger::SECTIONS],
            scroll_to: None,
            flow_resource: 10,
            rounds: default(),
            map_context: None,
            map_context_revision: 0,
        }
    }

    #[cfg(test)]
    fn for_tests() -> Self {
        Self::new()
    }

    /// Whether the ledger takes the keyboard (typing a search). The ledger itself stays open
    /// beside the game, as in the browser, and only the pointer over it is kept from the world.
    pub(crate) fn is_open(&self) -> bool {
        self.searching || self.villager_typing
    }

    pub(crate) fn captures_input(&self) -> bool {
        self.is_open() || self.pointer_over
    }

    /// What is typed in the search box of the Build pane.
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// Whether the ledger stands open at the right of the window.
    pub(crate) fn shows_ledger(&self) -> bool {
        self.shown
    }

    fn show(&mut self, pane: Pane, session: &mut Session) {
        self.shown = true;
        self.pane = pane;
        session.discovery_mut().turn_to(pane);
        if pane == Pane::Military {
            session.prepare_navigation();
        }
        self.sync();
    }

    /// Unfolds a sheet of the Village page and brings it into view.
    fn open_section(&mut self, section: ledger::Section) {
        self.sections[section as usize] = true;
        self.scroll_to = Some((section, 3));
    }

    /// Mirrors the chosen pane into the flags the pane modules read.
    fn sync(&mut self) {
        self.open = self.shown && self.pane == Pane::Build;
        self.guide.open = self.shown && self.pane == Pane::Realm;
        self.army.open = self.shown && self.pane == Pane::Military;
        self.neighbours.open = self.shown && self.pane == Pane::Embassy;
        if !self.open {
            self.searching = false;
        }
        if !(self.shown && self.pane == Pane::Village) {
            self.villager_typing = false;
        }
    }

    pub(crate) fn order_march(&mut self, session: &mut Session, at: Vec2) {
        self.army.march_group(session, at, false);
    }

    pub(crate) fn open_neighbour(&mut self, index: usize, session: &mut Session) {
        self.neighbours.select(index);
        self.show(Pane::Embassy, session);
    }

    pub(crate) fn open_siege_chapter(&mut self, session: &mut Session) {
        self.guide.choose(realm_guide::SIEGE_CHAPTER);
        self.show(Pane::Realm, session);
    }

    pub(crate) fn open_military(&mut self, session: &mut Session) {
        self.show(Pane::Military, session);
    }

    pub(crate) fn army_selection(&self) -> impl Iterator<Item = u32> + '_ {
        self.army.selection()
    }

    pub(crate) fn select_armies(&mut self, session: &mut Session, ids: &[u32], add: bool, toggle: bool) {
        self.army.select(ids, add, toggle);
        if self.army.selected.is_some() {
            session.clear_building_selection();
            self.show(Pane::Military, session);
        }
    }

    pub(crate) fn march_preserving_spacing(&mut self, session: &mut Session, at: Vec2) {
        self.army.march_group(session, at, true);
    }

    pub(crate) fn open_map_context(
        &mut self,
        session: &mut Session,
        anchor: Vec2,
        at: Vec2,
        ray: Ray3d,
        origin: Vec2,
        army: Option<u32>,
    ) {
        if let Some(army) = army {
            self.open_army_context(session, anchor, army);
            return;
        }
        session.select_building(at + origin, ray, origin);
        let mut actions = vec![("Look here", Action::LookAt(at))];
        let mut marches = Vec::new();
        let title = if let Some((index, tier)) = session.inspect_building()
            && let Some(kind) = session.world().planned_kind(index)
        {
            let world = session.world();
            if self.definitions.get(kind as usize).is_some_and(|definition| tier < definition.max_tier) {
                actions.push(("Upgrade", Action::Upgrade));
            }
            if world.building_health().get(index as usize * 3..index as usize * 3 + 3)
                .is_some_and(|health| health[0] < health[1] * 0.995 && health[2] == 0.0)
            {
                actions.push(("Repair", Action::Repair));
            }
            if kind == 22 && tier >= 2 {
                let label = if world.gates_shut_flat().contains(&index) { "Open the gate" } else { "Close the gate" };
                actions.push((label, Action::ToggleGate));
            }
            if let Some(raised) = world.drawbridge_raised(index) {
                let label = if raised { "Lower the drawbridge" } else { "Raise the drawbridge" };
                actions.push((label, Action::ToggleDrawbridge));
            }
            if matches!(kind, 2 | 3 | 26) && world.garrison_cap(index) > 0 {
                actions.push(("Fill the garrison", Action::Garrison(selected::GarrisonOrder::Fill)));
                actions.push(("Empty the garrison", Action::Garrison(selected::GarrisonOrder::Empty)));
            }
            if matches!(kind, 15 | 49) {
                actions.push(("Neighbours", Action::Pane(Pane::Embassy)));
            }
            if kind != 15 {
                actions.push(("Demolish…", Action::Demolish));
            }
            crate::village_report::tier_name(kind, tier).to_string()
        } else if session.selected_ruin().is_some() {
            actions.push(("Rebuild", Action::Rebuild));
            "Ruins".to_string()
        } else {
            let rival = session.rival_at(at + origin);
            if let Some(index) = rival {
                actions.push(("March on this village…", Action::OpenNeighbour(index)));
            }
            actions.push(("Build here…", Action::Pane(Pane::Build)));
            marches = army_menu::home_armies(session.world());
            if session.world().army().iter().any(|&count| count > 0) {
                actions.push(("Muster everyone", Action::Army(ArmyAction::Form)));
            }
            rival.map_or("The land".to_string(), |index| {
                format!("{}'s village", session.rivals()[index].name)
            })
        };
        let actions = actions
            .into_iter()
            .map(|(name, action)| (name.to_string(), action))
            .chain(marches.into_iter().map(|army| {
                let name = format!("March Army {army} here");
                (name, Action::MarchHere { army, at: at + origin })
            }))
            .collect();
        self.map_context = Some(MapContext { anchor, title, actions });
        self.map_context_revision += 1;
    }

    /// What a right click on one of the armies offers (main.ts `openContext`).
    fn open_army_context(&mut self, session: &mut Session, anchor: Vec2, army: u32) {
        self.select_armies(session, &[army], false, false);
        let paces = session.army_units(army).map_or(0, |units| crate::session::pace_parts(units).len());
        let mut actions = vec![
            ("Halt (G)".to_string(), Action::Army(ArmyAction::Halt)),
            ("Send home (B)".to_string(), Action::Army(ArmyAction::Recall)),
            ("Patrol the border".to_string(), Action::Army(ArmyAction::Patrol)),
            ("Split in two".to_string(), Action::Army(ArmyAction::Split)),
        ];
        if paces > 1 {
            actions.push(("Split by pace (T)".to_string(), Action::Army(ArmyAction::SplitPace)));
        }
        actions.push(("Merge with nearest (J)".to_string(), Action::Army(ArmyAction::Merge)));
        let enter = Action::Place(wild_page::PlaceOrder::Enter(army));
        actions.push(("Enter the place here".to_string(), enter));
        self.map_context = Some(MapContext { anchor, title: format!("Army {army}"), actions });
        self.map_context_revision += 1;
    }

    pub(crate) fn close_map_context(&mut self) {
        if self.map_context.is_some() {
            self.map_context = None;
            self.map_context_revision += 1;
        }
    }

    pub(crate) fn has_map_context(&self) -> bool {
        self.map_context.is_some()
    }

    fn close_panels(&mut self) {
        self.shown = false;
        self.sync();
    }

    /// A key or a tab: a tab always shows its pane; a key shows it, or folds the ledger away
    /// when that pane is already showing.
    fn toggle(&mut self, action: Action, session: &mut Session) {
        let pane = match action {
            Action::Toggle => Pane::Build,
            Action::RealmToggle => Pane::Realm,
            Action::NeighboursToggle => Pane::Embassy,
            Action::Pane(pane) => pane,
            Action::ShowLedger => self.pane,
            Action::HideLedger => {
                self.close_panels();
                return;
            }
            _ => return,
        };
        if self.shown && self.pane == pane && !matches!(action, Action::Pane(_)) {
            self.close_panels();
        } else {
            self.show(pane, session);
        }
    }

    pub(crate) fn name(&self, kind: u8) -> &str {
        &self.definitions[usize::from(kind)].name
    }

    /// The kind the number key `n` (1..9) chooses, as in the browser: the buildable kinds in
    /// catalog order (category, then id).
    pub(crate) fn hotkey_kind(&self, n: usize) -> Option<u8> {
        let mut kinds: Vec<_> = self
            .definitions
            .iter()
            .filter(|definition| definition.id != 15)
            .map(|definition| (definition.cat, definition.id))
            .collect();
        kinds.sort_unstable();
        let kind = kinds.get(n.checked_sub(1)?)?.1;
        available(kind).then_some(kind)
    }

    fn hotkey_of(&self, kind: u8) -> Option<usize> {
        (1..=9).find(|&n| self.hotkey_kind(n) == Some(kind))
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ConstructionInput;

/// A panel to open once the village has loaded (`--panel`), for screenshots and quick checks.
#[derive(Resource, Default, Clone, Copy)]
pub(crate) struct StartPanel(Option<u8>);

impl StartPanel {
    /// Builds the showcase village and lines up the villagers and soldiers inside its gate.
    pub(crate) fn showcase() -> Self {
        Self(Some(23))
    }

    pub(crate) fn model_village() -> Self {
        Self(Some(35))
    }

    /// Every building kind in a row of its own, one per tier (a development world).
    pub(crate) fn building_lineup() -> Self {
        Self(Some(36))
    }

    pub(crate) fn parse(name: &str) -> Option<Self> {
        // select:KIND: a building of that kind goes up beside the hall and its page opens.
        if let Some(kind) = name.strip_prefix("select:") {
            let kind: u8 = kind.parse().ok()?;
            return (kind < 100).then_some(Self(Some(100 + kind)));
        }
        let index = [
            "build",
            "realm",
            "army",
            "neighbours",
            "menu",
            "together",
            "village",
            "stock",
            "settings",
            "winter",
            "workers",
            "map",
            "reach",
            "deposits",
            "flow",
            "reserves",
            "demolish",
            "search",
            "market",
            "ruin",
            "", // was the start screen, now a page of its own (title.rs)
            "people",
            "figures",
            "showcase",
            "fire",
            "animals",
            "road",
            "photo",
            "villagers",
            "battle",
            "flag",
            "courtyard",
            "shaded-lane",
            "ruined-arch",
            "ruin-basin",
            "model-village",
            "building-lineup",
            "upgrades",
            "group",
            "place",
            "crown",
            "march",
            "notes",
            "army-menu",
            "village-menu",
            "ally",
            "night",
            "follow",
            "paint",
            "plant",
            "level",
            "victory",
            "peace",
            "fallen",
            "achievements",
            "banner",
            "bell",
            "portraits",
            "tree",
            "report",
            "territory",
            "revolt",
            "war",
            "free",
            "land",
            "camp",
            "growth",
            "gameplay",
            "church",
            "wrath",
            "parish",
            "preach",
            "holy-city",
            "harbour",
            "harbour-page",
            "den",
            "thieves",
            "town",
            "free-city",
            "fair",
            "fortress",
            "captains",
            "sally",
        ]
        .iter()
        .position(|panel| !panel.is_empty() && *panel == name.to_ascii_lowercase())?;
        Some(Self(Some(index as u8)))
    }
}

/// An army in its camp.
const CAMP_PANEL: u8 = 65;

fn open_start_panel(
    mut commands: Commands,
    mut start: ResMut<StartPanel>,
    mut menu: ResMut<ConstructionMenu>,
    mut game_menu: ResMut<crate::menu::GameMenu>,
    mut together: ResMut<crate::together::Together>,
    mut settings: ResMut<crate::settings::SettingsScreen>,
    mut layers: ResMut<crate::map_layers::Layers>,
    mut confirm: ResMut<crate::confirm::Confirm>,
    (mut ending, mut achievements, mut travellers, mut photo, mut battle, mut bell, mut tree, mut report): (
        ResMut<crate::ending::Ending>,
        ResMut<crate::achievements::Achievements>,
        ResMut<crate::travellers::Travellers>,
        ResMut<crate::photo::Photo>,
        ResMut<crate::battle_controls::BattleControls>,
        ResMut<bell::Bell>,
        ResMut<growth_tree::GrowthTree>,
        ResMut<crate::report::Report>,
    ),
    session: Option<NonSendMut<Session>>,
    (camera, scene, assets): (
        Option<Single<&mut Orbit, With<Camera3d>>>,
        Res<WorldScene>,
        Res<AssetServer>,
    ),
) {
    let (Some(panel), Some(mut session)) = (start.0, session) else {
        return;
    };
    start.0 = None;
    if (31..=34).contains(&panel) {
        commands.insert_resource(crate::landmarks::LandmarkShot::new(
            panel - 31,
            session.world(),
            &scene,
            &assets,
        ));
        return;
    }
    if panel == 16 {
        // The question before a building comes down, over its Selected page.
        session.preview_building(0);
        if let Some(question) = session.demolition_question() {
            confirm.ask(question);
        }
        return;
    }
    if panel == 82 {
        // The notice of a fight unfolded, with the choice of a sally.
        commands.queue(crate::raid_alert::unfold);
        return;
    }
    if panel == 64 {
        // The town hall of a village that holds land, and the tidings about it.
        session.show_land();
        session.preview_building(15);
        bell.open();
        return;
    }
    if panel >= 100 {
        session.preview_building(panel - 100);
        return;
    }
    if (48..=50).contains(&panel) {
        session.choose_ground_tool(usize::from(panel - 48));
        return;
    }
    if (51..=53).contains(&panel) {
        use crate::ending::{Cause, End};
        ending.announce([End::Crown, End::Peace, End::Fallen(Cause::Hunger)][usize::from(panel - 51)]);
        return;
    }
    if (54..=55).contains(&panel) {
        achievements.stage(panel == 54);
        return;
    }
    if panel == 56 {
        bell.open();
        return;
    }
    if panel == 58 {
        tree.show();
        return;
    }
    if panel == 59 {
        report.ask();
        return;
    }
    if panel == 57 {
        if let Some(portraits) = crate::portraits::Portraits::begin() {
            crate::atmosphere::set_photo_phase(Some(0.43));
            crate::atmosphere::set_photo_weather(Some(0));
            // (at full speed, also behind another window)
            commands.insert_resource(bevy::winit::WinitSettings {
                focused_mode: bevy::winit::UpdateMode::Continuous,
                unfocused_mode: bevy::winit::UpdateMode::Continuous,
            });
            commands.insert_resource(portraits);
        }
        return;
    }
    if panel == 38 {
        // Every house of the first one's tier chosen together.
        session.select_first(0);
        session.choose_alike();
        return;
    }
    if panel == 68 {
        // A village with priests, a demand to meet and faith to spend.
        session.show_faith();
        menu.guide.choose(realm_guide::CHURCH_CHAPTER);
        menu.show(Pane::Realm, &mut session);
        return;
    }
    if panel == 74 {
        session.show_sea_trade();
        menu.guide.choose(realm_guide::HARBOUR_CHAPTER);
        menu.show(Pane::Realm, &mut session);
        return;
    }
    if panel == 76 {
        session.show_crime();
        menu.guide.choose(realm_guide::THIEVES_CHAPTER);
        menu.show(Pane::Realm, &mut session);
        return;
    }
    if panel == 78 {
        ending.announce(crate::ending::End::Free);
        return;
    }
    if panel == 77 {
        session.show_town();
        menu.guide.choose(realm_guide::TOWN_CHAPTER);
        menu.show(Pane::Realm, &mut session);
        return;
    }
    if panel == 79 {
        session.show_fair(12);
        menu.guide.choose(realm_guide::FAIR_CHAPTER);
        menu.show(Pane::Realm, &mut session);
        return;
    }
    if panel == 81 {
        session.show_captains();
        menu.guide.choose(realm_guide::CAPTAINS_CHAPTER);
        menu.show(Pane::Realm, &mut session);
        return;
    }
    if panel == 69 {
        session.show_wrath();
        return;
    }
    if panel == 40 {
        menu.guide.choose(realm_guide::CROWN_CHAPTER);
        menu.show(Pane::Realm, &mut session);
        return;
    }
    if panel == 46 {
        // The showcase village in the middle of the night.
        session.showcase_village(scene.ground().origin());
        session.let_pass(300);
        crate::atmosphere::set_photo_phase(Some(0.97));
        return;
    }
    if panel == 47 {
        // The camera with the first villager of the list.
        commands.queue(|world: &mut World| {
            world.resource_mut::<crate::villagers::Roster>().follow_first = true;
        });
        return;
    }
    if panel == 42 {
        settings.show_notes();
        return;
    }
    if (43..=45).contains(&panel) {
        // The right-click menus of an army and of a neighbour's village, and the Embassy with an ally.
        let Some((army, hall)) = session.preview_ally() else { return };
        let at = hall - scene.ground().origin();
        let anchor = Vec2::new(420.0, 260.0);
        match panel {
            43 => menu.open_army_context(&mut session, anchor, army),
            44 => menu.open_map_context(
                &mut session,
                anchor,
                at,
                Ray3d::new(Vec3::new(at.x, 200.0, at.y), Dir3::NEG_Y),
                scene.ground().origin(),
                None,
            ),
            _ => menu.show(Pane::Embassy, &mut session),
        }
        return;
    }
    if matches!(panel, 39 | 60..=63 | 70) {
        // The first wild place that has been found, or the nearest marker of a territory, chosen as if it were clicked.
        let origin = scene.ground().origin();
        if panel == 60 {
            session.tend_territories();
        }
        if panel == 61 {
            session.show_a_revolt();
        }
        if panel == 62 {
            session.show_a_war();
        }
        if panel == 70 {
            session.show_faith();
        }
        let found = match &session.world().neutrals_flat()[..] {
            _ if panel >= 60 => crate::territories::nearest(session.world()),
            [_, x, y, _, ..] => Some(Vec2::new(*x, *y)),
            _ => None,
        };
        if let Some(at) = found {
            session.select_place(at);
            if let Some(camera) = camera {
                let local = at - origin;
                let y = scene.ground().height(local).unwrap_or(scene.centre_height());
                camera.into_inner().recenter(Vec3::new(local.x, y, local.y));
            }
        }
        return;
    }
    if panel == 71 {
        // A priest at the stone of a territory, in the last part of his errand.
        session.show_faith();
        let abroad = session.priest_abroad();
        if let Some((_, there)) = abroad {
            session.let_pass(there);
        }
        if let (Some((stone, _)), Some(camera)) = (abroad, camera) {
            let local = stone - scene.ground().origin();
            let y = scene.ground().height_afar(local).unwrap_or(scene.centre_height());
            camera.into_inner().recenter(Vec3::new(local.x, y, local.y));
        }
        return;
    }
    if panel == 80 {
        if let (Some(fort), Some(camera)) = (session.fortress(), camera) {
            crate::map_layers::visit_fort(fort, &scene, &mut camera.into_inner());
        }
        return;
    }
    if panel == 75 {
        if let (Some(den), Some(camera)) = (session.thieves_den(), camera) {
            crate::map_layers::visit_den(den, &scene, &mut camera.into_inner());
        }
        return;
    }
    if matches!(panel, 72 | 73) {
        // (the flight itself, as from the Church's page)
        let city = if panel == 72 { session.holy_city() } else { session.harbour_city() };
        if let (Some(city), Some(camera)) = (city, camera) {
            crate::map_layers::visit_city(city, &scene, &mut camera.into_inner());
        }
        return;
    }
    if panel == CAMP_PANEL {
        let origin = scene.ground().origin();
        if let Some((at, camera)) = session.preview_camp().zip(camera) {
            let local = at - origin;
            let y = scene.ground().height_afar(local).unwrap_or(scene.centre_height());
            let (at, mut camera) = (Vec3::new(local.x, y, local.y), camera.into_inner());
            camera.recenter(at);
            // (there at once: what is drawn first there still has to be made ready before a picture)
            camera.set_view_centre(at);
        }
        return;
    }
    if panel == 36 {
        let origin = scene.ground().origin();
        match session.building_lineup(origin) {
            Ok(at) => {
                commands.insert_resource(crate::session::Lineup(false, None));
                if let Some(camera) = camera {
                    camera.into_inner().recenter(Vec3::new(at.x, scene.centre_height(), at.y));
                }
                let count = session.world().building_count();
                session.tell(format!("The building lineup is ready with {count} buildings."), crate::news::Tone::Good);
            }
            Err(why) => session.tell(why, crate::news::Tone::Bad),
        }
        return;
    }
    if panel == 35 {
        let origin = scene.ground().origin();
        match session.model_village(origin) {
            Ok(at) => {
                commands.insert_resource(crate::session::Lineup(false, None));
                if let Some(camera) = camera {
                    camera.into_inner().recenter(Vec3::new(at.x, scene.centre_height(), at.y));
                }
                let count = session.world().building_count();
                session.tell(format!("Your model village is ready with {count} buildings."), crate::news::Tone::Good);
            }
            Err(why) => session.tell(why, crate::news::Tone::Bad),
        }
        return;
    }
    if panel == 29 {
        // A raid on the village and the command screen over it.
        session.test_cheat(4, 200, 700);
        battle.open_screen();
        return;
    }
    if panel == 27 {
        // Photo mode, the interface gone but for its bar, the light held at dusk.
        photo.on = true;
        crate::atmosphere::set_photo_phase(Some(0.74));
        return;
    }
    if panel == 26 {
        // One procession of every kind walking past the hall: caravans, envoys, heralds,
        // the wedding party and the Crown's soldiers.
        session.clear_for_preview(110);
        let world = session.world();
        let flat = world.buildings_flat();
        let hall = Vec2::new(flat[2], flat[3]);
        travellers.preview = Some(hall);
        let origin = scene.ground().origin();
        if let Some(camera) = camera {
            let at = hall - origin + Vec2::new(0.0, 60.0);
            camera
                .into_inner()
                .recenter(Vec3::new(at.x, scene.centre_height(), at.y));
        }
        return;
    }
    if panel == 25 {
        // Sheep, cows, pigs and hens about the farms, pasture and sty of the preview village.
        let pasture = session.preview_animals();
        if let (Some(camera), Some(at)) = (camera, pasture) {
            camera.into_inner().recenter(Vec3::new(at.x, scene.centre_height(), at.y));
        }
        // (and some of every kind before the camera)
        commands.insert_resource(crate::wildlife::Parade::default());
        return;
    }
    if panel == 24 {
        // A burning house in the preview village: flames, smoke, firelight and the brigade.
        if let Some(at) = session.preview_fire()
            && let Some(camera) = camera
        {
            camera
                .into_inner()
                .recenter(Vec3::new(at.x, scene.centre_height(), at.y));
        }
        return;
    }
    if panel == 23 {
        // The showcase village, with every villager and soldier lined up before the gate.
        let origin = scene.ground().origin();
        if let Some((missing, hall)) = session.showcase_village(origin) {
            if !missing.is_empty() {
                let names: Vec<&str> = missing.iter().map(|&k| menu.name(k)).collect();
                warn!("The showcase village has no {}", names.join(", "));
            }
            // a road grows into the ground for a while before it can be seen
            session.let_pass(300);
            let at = hall + Vec2::new(0.0, crate::showcase::LINEUP);
            commands.insert_resource(crate::session::Lineup(true, Some(at)));
            if let Some(camera) = camera {
                camera
                    .into_inner()
                    .recenter(Vec3::new(at.x, scene.centre_height(), at.y));
            }
        }
        return;
    }
    if panel == 22 {
        // Villagers and soldiers lined up before the hall.
        commands.insert_resource(crate::session::Lineup(true, None));
        return;
    }
    if panel == 21 {
        // Villagers at home and at work in a settled preview village.
        if let Some(at) = session.preview_village()
            && let Some(camera) = camera
        {
            camera
                .into_inner()
                .recenter(Vec3::new(at.x, scene.centre_height(), at.y));
        }
        return;
    }
    if panel == 19 {
        // A ruin's page, with the rubble in view.
        if let Some(at) = session.preview_ruin()
            && let Some(camera) = camera
        {
            camera
                .into_inner()
                .recenter(Vec3::new(at.x, scene.centre_height(), at.y));
        }
        return;
    }
    if panel == 18 {
        // A market's stalls in the Selected pane (stores filled, so the buttons are live).
        session.preview_building(28);
        return;
    }
    if panel == 17 {
        // A search with no matches shows the count and the "Search all categories" chip.
        menu.show(Pane::Build, &mut session);
        menu.query = "zzz".into();
        return;
    }
    match panel {
        11 => layers.map = true,
        12 => layers.reach = true,
        13 => layers.deposits = true,
        _ => {}
    }
    if (11..=13).contains(&panel) {
        return;
    }
    if panel == 4 {
        game_menu.show();
        return;
    }
    if panel == 5 {
        together.show();
        return;
    }
    if panel == 8 {
        settings.show();
        return;
    }
    if panel == 67 {
        settings.show_gameplay();
        return;
    }
    let action = match panel {
        0 => Action::Pane(Pane::Build),
        1 => Action::Pane(Pane::Realm),
        2 => Action::Pane(Pane::Military),
        6 => Action::Pane(Pane::Village),
        7 => Action::Pane(Pane::Stock),
        9 => {
            menu.open_section(ledger::Section::Winter);
            Action::Pane(Pane::Village)
        }
        10 => {
            menu.open_section(ledger::Section::Work);
            Action::Pane(Pane::Village)
        }
        // The first field army chosen, for the route to where the pointer is.
        41 => {
            menu.army.apply(&mut session, army_menu::ArmyAction::Select);
            Action::Pane(Pane::Military)
        }
        66 => {
            menu.open_section(ledger::Section::Growth);
            Action::Pane(Pane::Village)
        }
        37 => {
            menu.open_section(ledger::Section::Upgrades);
            Action::Pane(Pane::Village)
        }
        28 => {
            menu.open_section(ledger::Section::Villagers);
            Action::Pane(Pane::Village)
        }
        30 => {
            // A flag of a cross and a crown, flown over the hall, and its designer open.
            session.set_flag(crate::flag::Flag {
                pattern: 3,
                c1: 0,
                c2: 9,
                c3: 2,
                emblem: 5,
                roof: 1,
            });
            menu.open_section(ledger::Section::Flag);
            Action::Pane(Pane::Village)
        }
        14 | 15 => {
            let section = if panel == 14 {
                ledger::Section::Flow
            } else {
                ledger::Section::Reserves
            };
            menu.sections[section as usize] = true;
            Action::Pane(Pane::Stock)
        }
        _ => Action::Pane(Pane::Embassy),
    };
    menu.toggle(action, &mut session);
}

pub struct ConstructionPlugin;
impl Plugin for ConstructionPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ConstructionMenu::new())
        .add_plugins((tutorial::TutorialPlugin, bell::BellPlugin, growth_tree::GrowthTreePlugin))
        .init_resource::<StartPanel>()
        .init_resource::<UpgradePointed>()
        .init_resource::<crate::building_pictures::Sheets>()
        .add_systems(Update, (point_at_upgrade, keep_typed))
        .insert_resource(village_choices::Definitions::load())
        .add_systems(
            PostUpdate,
            ledger::rest_out_of_view.after(UiSystems::PostLayout).before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
        )
        .add_systems(Startup, (layout, map_context_layout, topbar::spawn_rings))
        .add_systems(
            PreUpdate,
            input
                .in_set(ConstructionInput)
                .run_if(crate::close_camera::strategy_controls)
                .after(HelpInput)
                .after(crate::key_bindings::BindingsInput)
                .after(UiSystems::Focus),
        )
        .add_systems(
            Update,
            (
                update_palette,
                (topbar::update, topbar::explain, topbar::ring_the_makers),
                update_inspector,
                selected::update_details.after(update_inspector),
                crown_market::update,
                realm_guide::update,
                topbar::draw_faith,
                page::draw_switches,
                page::paint_arms,
                open_start_panel,
                army_menu::update,
                (army_menu::update_details, army_menu::update_gear, army_menu::update_fights),
                neighbours_menu::update,
                village_choices::update,
                (ledger::update_tabs, ledger::known_goods, ledger::scroll_to_section),
                ledger::update_panes,
                ledger::update_sheets,
                market::update_market,
                market::market_clicks,
                map_context_view,
            ),
        );
    }
}

#[derive(Component)]
struct PalettePanel;

#[derive(Component)]
struct MapContextPanel;

fn map_context_layout(mut commands: Commands) {
    commands.spawn((
        MapContextPanel,
        Interaction::None,
        FocusPolicy::Block,
        GlobalZIndex(16),
        BackgroundColor(Color::srgba_u8(40, 31, 22, 248)),
        BorderColor::all(Color::srgb_u8(143, 111, 65)),
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            width: Val::Px(202.0),
            padding: UiRect::all(Val::Px(8.0)),
            border: UiRect::all(Val::Px(1.0)),
            row_gap: Val::Px(3.0),
            flex_direction: FlexDirection::Column,
            ..default()
        },
    ));
}

fn map_context_view(
    mut commands: Commands,
    menu: Res<ConstructionMenu>,
    window: Single<&Window>,
    scale: Res<UiScale>,
    panel: Single<(Entity, &mut Node), With<MapContextPanel>>,
    mut drawn: Local<Option<u64>>,
) {
    if *drawn == Some(menu.map_context_revision) {
        return;
    }
    *drawn = Some(menu.map_context_revision);
    let (entity, mut panel) = panel.into_inner();
    commands.entity(entity).despawn_children();
    let Some(context) = &menu.map_context else {
        panel.display = Display::None;
        return;
    };
    let cursor = context.anchor / scale.0;
    let height = 41.0 + context.actions.len() as f32 * 33.0;
    panel.display = Display::Flex;
    panel.left = Val::Px(cursor.x.min((window.width() / scale.0 - 204.0).max(0.0)));
    panel.top = Val::Px(cursor.y.min((window.height() / scale.0 - height).max(0.0)));
    commands.entity(entity).with_children(|panel| {
        panel.spawn((
            Text::new(context.title.clone()),
            TextFont::from_font_size(16.0),
            TextColor(INK),
        ));
        for (name, action) in &context.actions {
            dark_button(panel, name.clone(), *action, ());
        }
    });
}
#[derive(Component)]
struct PaletteEntries;
#[derive(Component)]
struct Inspector;
#[derive(Component)]
struct InspectionText;
#[derive(Component)]
struct InspectionTitle;
#[derive(Component, Clone, Copy, PartialEq)]
enum InspectorTools {
    /// Rebuild: a ruin's.
    Ruin,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum WorkerOrder {
    Automatic,
    Pause,
    Change(i32),
}

#[derive(Clone, Copy, Component, PartialEq, Debug)]
enum Action {
    Toggle,
    /// Opens the page with every building and what it takes.
    Tree,
    /// Everything open from the start, or step by step (discovery.rs).
    Everything,
    Search,
    Playback(u8),
    Home,
    LookAt(Vec2),
    /// Chooses this army and sends it to a place on the map (the right-click menu).
    MarchHere { army: u32, at: Vec2 },
    /// Opens a neighbour's page in the Embassy.
    OpenNeighbour(usize),
    Category(u8),
    Select(u8),
    /// Takes a ground tool in hand (`ground_tools::Brush::TOOLS`).
    GroundTool(usize),
    Upgrade,
    /// Asks first, as the browser does, then pulls the selected building down.
    Demolish,
    /// Raises the selected ruin again.
    Rebuild,
    /// Archers into or out of the selected tower or keep.
    Garrison(selected::GarrisonOrder),
    /// The steward's "Find a ruin".
    FindRuin,
    /// The Military pane's "Open the Library": select the best library and look at it.
    OpenLibrary,
    /// A road's "Go to the town hall": the works on every road of the kingdom are on its page.
    OpenHall,
    /// Follow a villager with the camera (None: stop following).
    Follow(Option<u32>),
    /// The population pill: the Village pane open at the Villagers sheet.
    Villagers,
    /// Choose the rally point of the barracks (0) or the castle (1) on the ground.
    Rally(u8),
    /// Type in the Villagers sheet's search.
    SearchVillagers,
    /// The Workers sheet: a filter, an order, one building's workers, and looking at it.
    WorkFilter(u8),
    WorkSort(u8),
    /// Shows each building of a kind on the Workers sheet, or only how they do together.
    WorkOpen(u8),
    WorkRow(u32, WorkerOrder),
    WorkGo(u32),
    /// Add (true) or remove a design option of the selected building (main.ts `opt:`).
    DesignOption(u8, bool),
    ResurfaceRoads(u8),
    AllRoadOptions(u8, bool),
    UpgradeWallRun(bool),
    SelectWallRun,
    /// Choose every building of the selected one's kind and tier.
    ChooseAlike,
    /// Upgrade the buildings chosen together, raise their walls to stone, make them ramparts.
    UpgradeGroup,
    RaiseGroup,
    RampartGroup,
    ClearSelection,
    /// The Upgrades sheet: upgrade as many of a kind and tier as the stores can pay for, only
    /// one of them, or choose them all.
    UpgradeAll(u8, u8),
    UpgradeOne(u8, u8),
    ChooseAll(u8, u8),
    UndoWallStroke,
    WallBrush(Option<crate::walls::WallBrush>),
    /// Take a lord into the barracks' service (main.ts `hero`).
    HireLord,
    /// Its rally point back to the default.
    RallyReset(u8),
    /// While away: the village waits (false) or the steward minds it (true).
    StewardMode(bool),
    /// A change in the flag designer (Village pane).
    Flag(crate::flag::Edit),
    Repair,
    ToggleGate,
    ToggleDrawbridge,
    Workers(WorkerOrder),
    Field(u8),
    /// A town hall decree or charter: `realm_act(act, value)`.
    Realm(u8, i8),
    Choose(u8),
    RealmToggle,
    Lesson(usize),
    Decree(Decree),
    /// Send a bailiff to this neighbour for the runaway villeins there.
    Bailiff(usize),
    BishopOrder(u8),
    /// An order to do with the Church, and the neighbour (a tag) whom wrath is aimed at, or a thief is sent to.
    Church(crate::session::faith::ChurchOrder),
    AimWrath(i32),
    /// The Church's page of the Realm.
    ChurchPage,
    /// An order to do with the Great Harbour, a choice for the next voyage, and the page of both.
    Harbour(crate::session::voyages::HarbourOrder),
    Chart(harbour_page::Pick),
    HarbourPage,
    /// An order to do with thieves, and their page.
    Thieves(crate::session::crime::ThiefOrder),
    ThievesPage,
    /// An order to do with the cloth town, and its page.
    Town(crate::session::town::TownOrder),
    TownPage,
    /// An order to do with the captains of the free companies, and their page.
    Captain(crate::session::mercenaries::CaptainOrder),
    CaptainsPage,
    /// An order at the Great Fair, its page, and the player's own turn at the popinjay.
    Fair(crate::session::fair::FairOrder),
    FairPage,
    Popinjay,
    FiefOrder(u8, u32),
    /// A cart to the king: `amount` of `good`, for `want` (gold, a good or the licence).
    CrownCart {
        good: i32,
        amount: i32,
        want: i32,
    },
    /// An order for the chosen wild place.
    Place(wild_page::PlaceOrder),
    NextHolding,
    SendTribute,
    CrownResponse {
        demand: u8,
        option: u8,
    },
    RealmSetting,
    Army(ArmyAction),
    NeighboursToggle,
    Neighbour(NeighbourAction),
    Siege(SiegeOrder),
    /// Flies to the royal city.
    VisitCity,
    VisitHolyCity,
    VisitHarbour,
    VisitDen,
    VisitFort,
    VisitFair,
    /// Walks about on the own ship with this number of a name.
    Board(u16),
    Pane(Pane),
    /// Fold a sheet of the Village pane (true: only open it, and show the pane).
    Section(ledger::Section, bool),
    /// Staff workplaces alike, every one or one kind: that many in each, none (0), or as many as
    /// the village decides (-1).
    WorkAll {
        kind: Option<u8>,
        each: i32,
    },
    /// The Villagers sheet, narrowed to who works in this kind of building.
    FindWorkers(u8),
    /// The forester's zone: choose it on the ground (true), or round the hut again.
    PlantZone(bool),
    /// The Realm page at the manor's chapter.
    ManorAffairs,
    /// The Stock page at the reserves.
    AdjustReserves,
    /// Show what makes and uses a resource (a row of the Stock pane).
    Flow(usize),
    /// The same from the top bar, where the Stock pane may not be open.
    FlowOf(usize),
    /// Look at the next building that makes or uses a store.
    NextBehind(usize),
    /// Change the grain or firewood reserve by so much.
    Reserve {
        wood: bool,
        delta: i32,
    },
    Settings,
    Together,
    /// Buys from the market's stalls (market.rs).
    Buy {
        resource: u8,
        count: i32,
    },
    /// The steward's "Visit market": select the market and go to it.
    VisitMarket,
    /// Widens a search with no matches to every category, keeping the words typed.
    SearchAll,
    HideLedger,
    ShowLedger,
}

#[derive(Component)]
struct Entry(u8, String, u8, [String; 2]);

/// The name of a group in the list of everything that can be built.
#[derive(Component)]
struct GroupHead(u8);

#[derive(Component)]
struct CatalogQuery;

/// "N matches" under the search, shown while a search or a category narrows the list.
#[derive(Component)]
struct CatalogCount;

/// "No matching buildings or tools." with a chip to search every category.
#[derive(Component)]
struct CatalogEmpty;

/// Whether every word typed starts a word of the entry, as the browser's search does.
/// What somebody typed stays as it is in every language; the hint in an empty field does not.
fn keep_typed(
    mut commands: Commands,
    menu: Res<ConstructionMenu>,
    field: Query<(Entity, Has<crate::dutch::Verbatim>), With<CatalogQuery>>,
) {
    let typed = menu.searching || !menu.query.is_empty();
    for (field, verbatim) in &field {
        if typed && !verbatim {
            commands.entity(field).insert(crate::dutch::Verbatim);
        } else if verbatim && !typed {
            commands.entity(field).remove::<crate::dutch::Verbatim>();
        }
    }
}

fn catalog_matches(haystack: &str, query: &str) -> bool {
    let words: Vec<&str> = haystack
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    query
        .split(|character: char| !character.is_alphanumeric())
        .filter(|term| !term.is_empty())
        .all(|term| words.iter().any(|word| word.starts_with(term)))
}

/// What a button does, where its word alone does not say it (the browser's titles).
fn tip_of(action: &Action) -> Option<&'static str> {
    use crate::{campaign::Errand, walls::WallBrush};
    use neighbours_menu::NeighbourAction as Neighbour;
    Some(match action {
        Action::Neighbour(order) => match order {
            Neighbour::Send(Errand::Envoy) => {
                "Send an envoy with gifts, once every 3 days: relations improve when he arrives"
            }
            Neighbour::Send(Errand::TradePact) => {
                "Offer a trade pact: both villages trade more, and an alliance needs one"
            }
            Neighbour::Send(Errand::Peace) => "Offer to end the war",
            Neighbour::Send(Errand::Alliance) => {
                "An alliance needs a trade pact and warm relations"
            }
            Neighbour::Send(Errand::Marriage) => {
                "Marry into their house: it needs good relations, and binds when the wedding party arrives"
            }
            Neighbour::Send(Errand::Defy) => {
                "Formally renounce your bond with them: treaties and marriage end when the herald arrives, and a war a day or more later is lawful. Costs 10 honour unless they wronged you first"
            }
            Neighbour::Send(Errand::War) => {
                "A herald rides to them; when he arrives treaties end and relations collapse. Without a defiance in force it costs 25 honour, and everyone thinks less of you"
            }
            Neighbour::Send(Errand::Reclaim) => "A bailiff rides out to bring your runaway villeins back",
            Neighbour::Gift(_) => {
                "A gift is not paid for, but relations improve. A village that loathes you turns it back"
            }
            Neighbour::Attack => "The selected army marches on this village",
            Neighbour::Help => "The selected armies go and stand with your ally",
            Neighbour::CallHome => "Ask your ally to send your soldiers, who are guests in their village, home",
            Neighbour::SendHome => "Send your ally's soldiers, who are guests in your village, home",
            Neighbour::Visit => "Look at this village",
            _ => return None,
        },
        Action::WallBrush(Some(brush)) => match brush {
            WallBrush::Stone => "Raise the pieces you touch to stone",
            WallBrush::Crossbowman => "Post a crossbowman from the barracks on each piece you touch",
            WallBrush::Option(0) => "A stone stair up to the wall walk",
            WallBrush::Option(1) => "Pennants on the parapet: defenders fight 1% harder (up to +15% in all)",
            WallBrush::Option(2) => "A timber gallery over the outer face: it pours boiling oil on anyone on a ladder",
            WallBrush::Option(3) => "Iron fire baskets for the night watch",
            WallBrush::Option(4) => "A broad walk with a gun platform: rams and siege engines do 40% less to it, and it takes a crossbow or a gun",
            WallBrush::Option(7) => "Ivy up both faces of the stone. It reddens in autumn",
            WallBrush::Option(_) => return None,
        },
        Action::UndoWallStroke => "Take the last stroke back (Ctrl+Z), up to twenty of them",
        Action::WorkRow(_, order) | Action::Workers(order) => match order {
            WorkerOrder::Automatic => "Let the village decide how many work here",
            WorkerOrder::Pause => "Nobody works here until you say so",
            WorkerOrder::Change(_) => return None,
        },
        Action::WorkAll { kind: None, .. } => {
            "Hand every building back to automatic staffing"
        }
        Action::WorkAll { kind: Some(_), each: 0 } => "Nobody works in any building of this kind",
        Action::WorkAll { kind: Some(_), each: -1 } => {
            "Let the village decide for every building of this kind"
        }
        Action::WorkAll { .. } => "Give every building of this kind as many workers",
        Action::WorkGo(_) | Action::LookAt(_) => "Look at it",
        Action::HireLord => "A lord leads your defenders and grows with every battle won",
        Action::Rally(_) => "Click the place where new soldiers gather",
        Action::RallyReset(_) => "New soldiers gather at the usual place again",
        Action::PlantZone(true) => "Choose where the forester plants",
        Action::PlantZone(false) => "The forester plants round the hut again",
        Action::ChooseAlike => "Select every building of this kind and tier",
        Action::FindRuin => "Look at the next ruin",
        Action::VisitCity => "Fly to the royal city",
        Action::VisitHolyCity => "Fly to the Holy City, on its isle in the west",
        Action::VisitHarbour => "Fly to the Great Harbour, on the west coast",
        Action::VisitDen => "Fly to the den of the thieves, in the woods at the edge of the land",
        Action::VisitFort => "Fly to the fortress of the free companies, in the hills",
        Action::VisitFair => "Fly to the field where the fair is held",
        Action::Popinjay => "Take a crossbow and stand under the mast. You have five shots",
        Action::Board(_) => "Walk about on her deck",
        Action::NextBehind(_) => "Look at the next building that makes or uses it",
        Action::HideLedger => "Hide the panel (H)",
        Action::ShowLedger => "Show the panel (H)",
        Action::StewardMode(false) => "While you are away the village waits for your return",
        Action::StewardMode(true) => "While you are away routine work goes on for up to one village day",
        Action::Home => "Go to your town hall",
        Action::Together => "Play with others in this world",
        Action::Settings => "Display, sound, controls, your data (F10)",
        Action::Playback(0) => "Pause",
        Action::Playback(1) => "Normal speed (calm)",
        Action::Playback(2) => "Fast, twice the speed",
        Action::Playback(4) => "Very fast, four times the speed",
        Action::Repair => "Mend the damage for part of the price",
        Action::Demolish => "Pull it down; part of the price comes back",
        Action::SelectWallRun => "Select every wall piece joined to this one",
        Action::Army(order) => match order {
            ArmyAction::Halt => "The army stops where it is",
            ArmyAction::Recall => "The army marches back to the barracks",
            ArmyAction::Patrol => "Walks round your land until it gets another order. Outlaws leave land alone where 8 soldiers or more pass, and people in revolt see them",
            ArmyAction::Split => "Split the army in two halves",
            ArmyAction::SplitPace => "Riders, foot and engines each march at their own pace",
            ArmyAction::Merge => "Join the nearest other army; it marches over when that is far away",
            ArmyAction::Form => "Everyone in the barracks takes the field as one army",
            ArmyAction::Gear(0) => "Soldiers walk from it onto a stone wall. Six soldiers on foot bring it along",
            ArmyAction::Gear(_) => "Soldiers dig under a stone wall until it falls, half as fast again. Six soldiers on foot bring it along",
            ArmyAction::Watch(_) => "Opens in a window of its own",
            ArmyAction::GearAlong => "On: an army that attacks a village with stone walls takes what it can move, and leaves it there. Off: it all stays in store",
            ArmyAction::Cancel(_) => "Take one out of the queue and get its cost back",
            ArmyAction::Bridges => "On: armies may spend planks on a bridge that shortens their way across water. Off: they bridge only where no way over land or an existing bridge is left",
            _ => return None,
        },
        Action::Church(order) => {
            use crate::session::faith::ChurchOrder;
            match order {
                ChurchOrder::Ordain => "A priest brings 2 faith a day, or goes out to bring a territory to the faith",
                ChurchOrder::Preach(_) => "A territory brings 1 faith a day once a priest has preached there, 2 with a shrine and 4 with a church",
                ChurchOrder::Bring => "Bring it all and the Church thinks better of you, with more faith and a step nearer to heaven",
                ChurchOrder::Refuse => "Costs faith and standing, but less than letting the days pass",
                ChurchOrder::Bless(_) => return None,
                ChurchOrder::Strike(..) => "It brings you nearer to hell, and they will know who did it",
            }
        }
        Action::ChurchPage => "Priests, blessings and what the Church asks for",
        Action::HarbourPage => "Buy ships, and send goods to London, Venice and other ports",
        Action::Harbour(crate::session::voyages::HarbourOrder::Repair(_)) => "A ship with a weak hull may sink in a storm",
        Action::Harbour(crate::session::voyages::HarbourOrder::Sell(_)) => "She is gone for good",
        Action::ThievesPage => "Crime, who sits in your prison, and the guild of thieves",
        Action::TownPage => "The guilds, their freedoms, and the way to a free city",
        Action::Town(order) => {
            use crate::session::town::TownOrder;
            match order {
                TownOrder::Grant(_) => "Every guild likes you better for it",
                TownOrder::Revoke(_) => "Every guild loses 25 goodwill, and people are unhappy for days",
                TownOrder::Give => "The guild's goodwill rises",
                TownOrder::Refuse => "Costs 10 goodwill, but less than letting the days pass",
                TownOrder::Pay(_) => "They go back to work at once",
                TownOrder::Break(_) => "They go back to work at once, but every guild and the people hold it against you",
                TownOrder::Keep(_) => "Ports over the sea pay more for cloth than your own hall",
                TownOrder::Letter => "The Crown asks nothing of you any more, and it stays your friend",
                TownOrder::Declare => "Beat the army that comes and you are free. Lose, and one freedom is torn up",
            }
        }
        Action::Thieves(order) => {
            use crate::session::crime::ThiefOrder;
            use game_core::crime::{V_FINE, V_FREE, V_PILLORY, V_WORK};
            match order {
                ThiefOrder::Judge(_, V_FREE) => "A step nearer to heaven, but crime rises a little",
                ThiefOrder::Judge(_, V_FINE) => "30 gold for you; crime hardly notices",
                ThiefOrder::Judge(_, V_PILLORY) => "Crime falls a little, and people have something to laugh at",
                ThiefOrder::Judge(_, V_WORK) => "Brings wood or stone every day for 6 days, as long as there are guards",
                ThiefOrder::Judge(..) => "Crime falls most, but it brings you nearer to hell. Without a courthouse people call it murder",
                ThiefOrder::Pay => "The guild's own thieves stay away. It brings you a little nearer to hell",
                ThiefOrder::Hire(..) => "A thief who is caught tells who paid for it. It brings you nearer to hell",
                ThiefOrder::Raid => "If it goes well you bring gold home and crime falls. If not, a few soldiers stay behind. The guild does no business with you for 10 days",
            }
        }
        Action::Chart(harbour_page::Pick::Quarters(_)) => "How much she takes along, if you have it",
        Action::Decree(realm_guide::Decree::Manumission) => {
            "Free tenants are 10% more productive and pay rent instead of service"
        }
        _ => return None,
    })
}

/// A button on the parchment of the ledger.
fn button(parent: &mut ChildSpawnerCommands, text: String, action: Action) {
    button_marked(parent, text, action, ());
}

/// A button that also carries `marker` (for one whose words or display change).
fn button_marked(
    parent: &mut ChildSpawnerCommands,
    text: String,
    action: Action,
    marker: impl Bundle,
) {
    // The Selected pane's actions are the browser's sheet buttons: paper with an ink edge.
    let sheet = matches!(
        action,
        Action::Upgrade
            | Action::Repair
            | Action::Demolish
            | Action::Rebuild
            | Action::ToggleGate
            | Action::ToggleDrawbridge
            | Action::ResurfaceRoads(_)
            | Action::AllRoadOptions(_, _)
            | Action::UpgradeWallRun(_)
            | Action::SelectWallRun
            | Action::UndoWallStroke
            | Action::WallBrush(_)
            | Action::Workers(_)
            | Action::Field(_)
    );
    let tip = tip_of(&action);
    let mut button = parent.spawn((
        Node {
            padding: UiRect::axes(Val::Px(9.0), Val::Px(6.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        },
        Interaction::None,
        FocusPolicy::Block,
        BorderColor::all(if sheet { PAPER_INK } else { page::EDGE }),
        BackgroundColor(PAPER_2),
        action,
        marker,
        ledger::PaperStyle,
        crate::audio::ClickSound,
        children![(
            Text::new(text),
            TextFont::from_font_size(15.0),
            TextColor(PAPER_INK)
        )],
    ));
    if let Some(tip) = tip {
        button.insert(crate::tooltip::Tip::new(tip));
    }
}

/// A button on dark wood: the bar at the top, and the menu under a right-click.
fn dark_button(
    parent: &mut ChildSpawnerCommands,
    text: String,
    action: Action,
    marker: impl Bundle,
) {
    let tip = tip_of(&action);
    let mut button = parent.spawn((
        Node {
            padding: UiRect::axes(Val::Px(9.0), Val::Px(6.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            align_items: AlignItems::Center,
            ..default()
        },
        Interaction::None,
        FocusPolicy::Block,
        BorderColor::all(WOOD_EDGE),
        BackgroundColor(BUTTON),
        action,
        marker,
        crate::audio::ClickSound,
        children![(Text::new(text), TextFont::from_font_size(15.0), TextColor(INK))],
    ));
    if let Some(tip) = tip {
        button.insert(crate::tooltip::Tip::new(tip));
    }
}

/// A city's flag with its name under it.
fn flag_button(
    parent: &mut ChildSpawnerCommands,
    picture: Handle<Image>,
    name: String,
    chosen: bool,
    action: Action,
) {
    parent.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(3.0),
            padding: UiRect::all(Val::Px(5.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        },
        Interaction::None,
        FocusPolicy::Block,
        BorderColor::all(if chosen { PAPER_INK } else { PAPER_EDGE }),
        BackgroundColor(PAPER),
        action,
        ledger::PaperStyle,
        crate::audio::ClickSound,
        children![
            (
                ImageNode::new(picture),
                Node { width: Val::Px(66.0), height: Val::Px(42.0), ..default() },
            ),
            (Text::new(name), TextFont::from_font_size(13.0), TextColor(PAPER_INK)),
        ],
    ));
}

const BUILDING_ICONS: usize = 52;
/// The first goods have their pictures in a row; those of the pasture and the loom came later (see [`good_icon`]).
const HUD_ICONS: usize = BUILDING_ICONS + 17;

/// The place of a good's picture in the sheet.
pub(crate) fn good_icon(good: usize) -> usize {
    if good < 17 { BUILDING_ICONS + good } else { 91 + good - 17 }
}

/// The place of a building's picture in the sheet. (Those that came after the goods had theirs have the last ones.)
pub(crate) fn building_icon(kind: u8) -> usize {
    match kind {
        game_core::PRISON => 95,
        game_core::WEAVER => 93,
        game_core::CLOTH_HALL => 94,
        _ => usize::from(kind),
    }
}

pub(crate) fn icon_node(icons: &Handle<Image>, index: usize, size: f32) -> (ImageNode, Node) {
    let at = Vec2::new((index % 12) as f32, (index / 12) as f32) * 32.0;
    (
        ImageNode {
            image: icons.clone(),
            rect: Some(Rect {
                min: at,
                max: at + Vec2::splat(32.0),
            }),
            ..default()
        },
        Node {
            width: Val::Px(size),
            height: Val::Px(size),
            flex_shrink: 0.0,
            ..default()
        },
    )
}

fn group_head(parent: &mut ChildSpawnerCommands, fonts: &UiFonts, category: u8) {
    parent.spawn((
        GroupHead(category),
        Text::new(CATEGORIES.get(usize::from(category)).copied().unwrap_or("")),
        TextFont::from_font_size(17.0).with_font(fonts.display.clone()),
        TextColor(PAPER_INK),
        Node {
            margin: UiRect::top(Val::Px(8.0)),
            flex_shrink: 0.0,
            ..default()
        },
    ));
}

fn building_card(
    parent: &mut ChildSpawnerCommands,
    definition: &Definition,
    (action, detail): (Action, String),
    hotkey: Option<usize>,
    fonts: &UiFonts,
    icons: &Handle<Image>,
    picture: Option<ImageNode>,
) {
    parent
        .spawn((
            Node {
                flex_grow: 1.0,
                column_gap: Val::Px(10.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..default()
            },
            Interaction::None,
            FocusPolicy::Block,
            action,
            BorderColor::all(PAPER_EDGE),
            BackgroundColor(PAPER),
        ))
        .with_children(|row| {
            let (width, height) = if picture.is_some() { (74.0, 50.0) } else { (38.0, 38.0) };
            row.spawn((
                Node {
                    width: Val::Px(width),
                    height: Val::Px(height),
                    flex_shrink: 0.0,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    ..default()
                },
                BorderColor::all(PAPER_EDGE),
                BackgroundColor(Color::srgb_u8(228, 213, 176)),
            ))
            .with_children(|badge| {
                let whole = Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    border_radius: BorderRadius::all(Val::Px(2.0)),
                    ..default()
                };
                match picture {
                    Some(picture) => badge.spawn((picture, whole)),
                    None => badge.spawn(icon_node(icons, building_icon(definition.id as u8), 26.0)),
                };
            });
            row.spawn((Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                row_gap: Val::Px(4.0),
                min_width: Val::ZERO,
                ..default()
            },))
                .with_children(|words| {
                    words
                        .spawn(Node {
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|title| {
                            title.spawn((
                                Text::new(definition.name.clone()),
                                TextFont::from_font_size(17.0).with_font(fonts.roman.clone()),
                                TextColor(PAPER_INK),
                            ));
                            if matches!(action, Action::Select(_)) {
                                title.spawn((
                                    growth_tree::NewMark(definition.id),
                                    Node {
                                        display: Display::None,
                                        padding: UiRect::axes(Val::Px(6.0), Val::Px(1.0)),
                                        margin: UiRect::new(Val::Px(8.0), Val::Auto, Val::ZERO, Val::ZERO),
                                        border_radius: BorderRadius::all(Val::Px(3.0)),
                                        ..default()
                                    },
                                    BackgroundColor(page::CHOSEN),
                                    children![(
                                        Text::new("new"),
                                        TextFont::from_font_size(11.5),
                                        TextColor(PAPER_INK),
                                    )],
                                ));
                            }
                            // The number key that chooses it (the browser's `.key`).
                            if let Some(key) = hotkey {
                                title.spawn((
                                    Node {
                                        padding: UiRect::axes(Val::Px(5.0), Val::Px(0.0)),
                                        border: UiRect::all(Val::Px(1.0)),
                                        border_radius: BorderRadius::all(Val::Px(2.0)),
                                        ..default()
                                    },
                                    BorderColor::all(PAPER_EDGE),
                                    children![(
                                        Text::new(key.to_string()),
                                        TextFont::from_font_size(11.0),
                                        TextColor(Color::srgb_u8(110, 90, 67)),
                                    )],
                                ));
                            }
                        });
                    words.spawn((
                        Text::new(definition.desc.clone()),
                        TextFont::from_font_size(13.0),
                        TextColor(Color::srgb_u8(110, 90, 67)),
                    ));
                    // The cost as the browser shows it: each resource's icon and the amount.
                    if definition.id == 38 || definition.cost.is_empty() {
                        words.spawn((
                            Text::new(detail),
                            TextFont::from_font_size(13.0),
                            TextColor(PAPER_INK),
                        ));
                    } else {
                        words
                            .spawn(Node {
                                column_gap: Val::Px(10.0),
                                align_items: AlignItems::Center,
                                flex_wrap: FlexWrap::Wrap,
                                ..default()
                            })
                            .with_children(|cost| {
                                for (resource, count) in &definition.cost {
                                    amount(cost, icons, *resource, *count);
                                }
                            });
                    }
                    // What it makes (ui.ts `io`): inputs › outputs, how often and with how many.
                    if definition.cycle > 0 {
                        words
                            .spawn(Node {
                                column_gap: Val::Px(5.0),
                                align_items: AlignItems::Center,
                                flex_wrap: FlexWrap::Wrap,
                                ..default()
                            })
                            .with_children(|io| {
                                for (resource, count) in &definition.inputs {
                                    amount(io, icons, *resource, *count);
                                }
                                if !definition.inputs.is_empty() {
                                    io.spawn((
                                        Text::new("›"),
                                        TextFont::from_font_size(13.0),
                                        TextColor(SOFT_INK),
                                    ));
                                }
                                for (resource, count) in &definition.outputs {
                                    amount(io, icons, *resource, *count);
                                }
                                io.spawn((
                                    Text::new(format!(
                                        "every {}s · {} worker{}",
                                        definition.cycle,
                                        definition.jobs,
                                        if definition.jobs == 1 { "" } else { "s" }
                                    )),
                                    TextFont::from_font_size(12.5),
                                    TextColor(SOFT_INK),
                                ));
                            });
                    } else if definition.housing > 0 {
                        words.spawn((
                            Text::new(format!("Houses {} villagers", definition.housing)),
                            TextFont::from_font_size(12.5),
                            TextColor(SOFT_INK),
                        ));
                    }
                });
        });
}

const SOFT_INK: Color = Color::srgb_u8(110, 90, 67);

/// A resource icon and an amount, as the browser writes costs and recipes.
/// The picture with all the small icons (`icon_node` cuts one out).
pub(crate) fn icon_atlas(images: &mut Assets<Image>) -> Handle<Image> {
    images.add(
        Image::from_buffer(
            include_bytes!("../assets/ui-icons.png"),
            ImageType::Extension("png"),
            CompressedImageFormats::NONE,
            true,
            ImageSampler::linear(),
            RenderAssetUsages::RENDER_WORLD,
        )
        .expect("the browser HUD icon atlas is a PNG"),
    )
}

fn amount(parent: &mut ChildSpawnerCommands, icons: &Handle<Image>, resource: usize, count: i32) {
    parent
        .spawn(Node {
            column_gap: Val::Px(3.0),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|pair| {
            pair.spawn(icon_node(icons, good_icon(resource), 15.0));
            pair.spawn((
                Text::new(count.to_string()),
                TextFont::from_font_size(13.5),
                TextColor(PAPER_INK),
            ));
        });
}

fn layout(
    mut commands: Commands,
    menu: Res<ConstructionMenu>,
    session: Option<NonSend<Session>>,
    fonts: Res<UiFonts>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(session) = session.filter(|session| session.is_village()) else {
        return;
    };
    let icons = icon_atlas(&mut images);
    let photos = crate::building_pictures::small_sheet(&mut images);
    commands.insert_resource(ledger::IconAtlas(icons.clone()));
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::ZERO,
                right: Val::ZERO,
                top: Val::ZERO,
                padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)),
                column_gap: Val::Px(10.0),
                align_items: AlignItems::FlexStart,
                justify_content: JustifyContent::SpaceBetween,
                ..default()
            },
            ZIndex(2),
        ))
        .with_children(|bar| {
            bar.spawn(topbar::panel(Node {
                flex_direction: FlexDirection::Column,
                flex_shrink: 0.0,
                row_gap: Val::Px(3.0),
                ..default()
            }))
            .with_children(|village| {
                village
                    .spawn(Node {
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(12.0),
                        padding: UiRect::left(Val::Px(6.0)),
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            crate::jests::Title,
                            Interaction::None,
                            crate::dutch::Verbatim,
                            Text::new(crate::window_brand::TITLE),
                            TextFont::from_font_size(25.0).with_font(fonts.display.clone()),
                            TextColor(GOLD),
                        ));
                        row.spawn((
                            Node { flex_direction: FlexDirection::Column, ..default() },
                            children![
                                (
                                    StockStrip::Date,
                                    topbar::season_note(),
                                    Text::new(""),
                                    TextFont::from_font_size(13.0).with_font(fonts.roman.clone()),
                                    TextColor(INK)
                                ),
                                (
                                    topbar::obligations_line(),
                                    Text::new(""),
                                    TextFont::from_font_size(12.0),
                                    TextColor(GOLD)
                                ),
                            ],
                        ));
                    });
                village.spawn(Node::default()).with_children(|row| {
                    for stock in [
                        StockStrip::Population,
                        StockStrip::Happiness,
                        StockStrip::Faith,
                        StockStrip::Workforce,
                        StockStrip::Army,
                        StockStrip::Sick,
                    ] {
                        topbar::pill(row, stock, &fonts, &icons);
                    }
                });
            });
            bar.spawn((
                topbar::Treasury,
                topbar::panel(Node {
                    flex_wrap: FlexWrap::Wrap,
                    row_gap: Val::Px(2.0),
                    min_width: Val::ZERO,
                    ..default()
                }),
            ))
            .with_children(|treasury| {
                for (index, group) in topbar::STORES.iter().enumerate() {
                    treasury.spawn(topbar::group(index)).with_children(|row| {
                        for &store in *group {
                            topbar::pill(row, StockStrip::Resource(store), &fonts, &icons);
                        }
                    });
                }
            });
            bar.spawn(topbar::panel(Node {
                flex_shrink: 0.0,
                column_gap: Val::Px(2.0),
                ..default()
            }))
            .with_children(|speed| {
                for (index, (multiplier, label)) in [
                    (0, "Pause"),
                    (1, "Normal speed"),
                    (2, "Double speed"),
                    (4, "Quadruple speed"),
                ]
                .into_iter()
                .enumerate()
                {
                    speed
                        .spawn((
                            Node {
                                padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
                                min_width: Val::Px(34.0),
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::Center,
                                border: UiRect::all(Val::Px(1.0)),
                                border_radius: BorderRadius::all(Val::Px(3.0)),
                                ..default()
                            },
                            Interaction::None,
                            FocusPolicy::Block,
                            Action::Playback(multiplier),
                            BackgroundColor(BUTTON),
                            BorderColor::all(Color::srgb_u8(107, 85, 54)),
                            AccessibleLabel(label.into()),
                            crate::tooltip::Tip::new(
                                tip_of(&Action::Playback(multiplier)).unwrap_or(label),
                            ),
                        ))
                        .with_children(|button| {
                            button.spawn(icon_node(&icons, HUD_ICONS + 4 + index, 18.0));
                        });
                }
                let gap = || Node { width: Val::Px(8.0), ..default() };
                speed.spawn(gap());
                dark_button(speed, "Home".into(), Action::Home, ());
                dark_button(
                    speed,
                    "Play together".into(),
                    Action::Together,
                    crate::together::OnlineButton,
                );
                dark_button(speed, "Settings".into(), Action::Settings, ());
                speed.spawn(gap());
                bell::button(speed);
                speed.spawn(crate::help::button(Node {
                    min_width: Val::Px(34.0),
                    ..default()
                }));
            });
        });
    realm_guide::layout(&mut commands);
    army_menu::layout(&mut commands, &menu.army, &fonts, &icons);
    neighbours_menu::layout(&mut commands, &fonts);
    ledger::layout(&mut commands, &fonts, &icons, &menu.definitions);
    bell::layout(&mut commands, &fonts, |sheet| village_choices::layout(sheet, &fonts));
    commands
        .spawn((
            Inspector,
            // The ledger's Selected page, as the browser's `#pane-sel`.
            ledger::pane_bundle(),
        ))
        .with_children(|panel| {
            selected::eyebrow(panel);
            panel.spawn((
                InspectionTitle,
                Text::new(""),
                TextFont::from_font_size(26.0).with_font(fonts.display.clone()),
                TextColor(PAPER_INK),
            ));
            panel.spawn((
                InspectionText,
                Text::new(""),
                TextFont::from_font_size(15.0),
                TextColor(PAPER_INK),
            ));
            selected::layout(panel);
            for (tools, actions) in [(InspectorTools::Ruin, &[("Rebuild", Action::Rebuild)][..])] {
                panel
                    .spawn((
                        tools,
                        Node {
                            display: Display::None,
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(5.0),
                            row_gap: Val::Px(5.0),
                            ..default()
                        },
                    ))
                    .with_children(|row| {
                        for (label, action) in actions {
                            button(row, (*label).into(), *action);
                        }
                    });
            }
            market::layout(panel);
        });
    commands
        .spawn((
            PalettePanel,
            LedgerArea,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(PAPER),
            BorderColor::all(Color::srgba_u8(0, 0, 0, 64)),
            ZIndex(2),
            Node {
                padding: UiRect::ZERO,
                row_gap: Val::ZERO,
                overflow: Overflow::clip(),
                ..ledger::slot()
            },
        ))
        .with_children(|panel| {
            panel.spawn((
                Node {
                    margin: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                    padding: UiRect::axes(Val::Px(9.0), Val::Px(7.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    ..default()
                },
                Interaction::None,
                FocusPolicy::Block,
                Action::Search,
                BorderColor::all(PAPER_EDGE),
                BackgroundColor(Color::srgb_u8(248, 240, 216)),
                children![(
                    CatalogQuery,
                    Text::new("Search buildings, tools or outputs…"),
                    TextFont::from_font_size(16.0),
                    TextColor(PAPER_INK)
                )],
            ));
            panel.spawn((
                CatalogCount,
                Text::new(""),
                TextFont::from_font_size(13.0),
                TextColor(ledger::INK_SOFT),
                Node {
                    display: Display::None,
                    margin: UiRect::new(Val::Px(14.0), Val::Px(12.0), Val::ZERO, Val::Px(2.0)),
                    ..default()
                },
            ));
            panel
                .spawn(Node {
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(5.0),
                    row_gap: Val::Px(5.0),
                    padding: UiRect::all(Val::Px(12.0)),
                    ..default()
                })
                .with_children(|buttons| {
                    button(buttons, "All".into(), Action::Category(ALL_CATEGORIES));
                    for (category, label) in CATEGORIES.iter().enumerate() {
                        if category as u8 == LAND_CATEGORY
                            || menu
                                .definitions
                                .iter()
                                .any(|entry| entry.cat as usize == category && available(entry.id))
                        {
                            button(buttons, (*label).into(), Action::Category(category as u8));
                        }
                    }
                });
            panel
                .spawn((
                    PaletteEntries,
                    LedgerScroll,
                    Node {
                        flex_grow: 1.0,
                        min_height: Val::ZERO,
                        padding: UiRect::all(Val::Px(12.0)),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(4.0),
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                ))
                .with_children(|entries| {
                    entries
                        .spawn((
                            CatalogEmpty,
                            Node {
                                display: Display::None,
                                flex_wrap: FlexWrap::Wrap,
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(12.0),
                                row_gap: Val::Px(8.0),
                                padding: UiRect::vertical(Val::Px(6.0)),
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ))
                        .with_children(|empty| {
                            empty.spawn((
                                Text::new("No matching buildings or tools."),
                                TextFont::from_font_size(15.0),
                                TextColor(ledger::INK_SOFT),
                            ));
                            button(empty, "Search all categories".into(), Action::SearchAll);
                        });
                    let mut catalog: Vec<_> = menu
                        .definitions
                        .iter()
                        .filter(|definition| available(definition.id))
                        .collect();
                    catalog.sort_by_key(|definition| (definition.cat, definition.id));
                    let mut group = None;
                    for definition in catalog {
                        if group != Some(definition.cat) {
                            group = Some(definition.cat);
                            group_head(entries, &fonts, definition.cat);
                        }
                        let cost = definition
                            .cost
                            .iter()
                            .map(|(resource, count)| format!("{count} {}", RESOURCES[*resource]))
                            .collect::<Vec<_>>()
                            .join(", ");
                        let mut detail = if definition.id == 38 {
                            "Cost depends on span".into()
                        } else {
                            cost
                        };
                        let work = session.world().build_work(definition.id);
                        if work > 0 {
                            detail.push_str(&format!(
                                " · About {} s with three builders",
                                work.div_ceil(3)
                            ));
                        }
                        entries
                            .spawn((
                                Entry(
                                    definition.cat,
                                    format!("{} {} {detail}", definition.name, definition.desc)
                                        .to_lowercase(),
                                    definition.id,
                                    [definition.name.to_string(), definition.desc.to_string()],
                                ),
                                Node {
                                    display: Display::None,
                                    flex_shrink: 0.0,
                                    ..default()
                                },
                            ))
                            .with_children(|row| {
                                building_card(
                                    row,
                                    definition,
                                    (Action::Select(definition.id), detail),
                                    menu.hotkey_of(definition.id),
                                    &fonts,
                                    &icons,
                                    photos.as_ref().and_then(|sheet| crate::building_pictures::small(sheet, definition.id)),
                                )
                            });
                    }
                    group_head(entries, &fonts, LAND_CATEGORY);
                    for (tool, (icon, name, desc, words)) in GROUND_TOOLS.into_iter().enumerate() {
                        let card = Definition {
                            id: icon as u8,
                            name: name.into(),
                            desc: desc.into(),
                            ..default()
                        };
                        let cost = match tool {
                            crate::ground_tools::PAINT => "Free",
                            crate::ground_tools::PLANT => "1 wood a tree",
                            _ => "Wood and stone, more for a larger patch",
                        };
                        entries
                            .spawn((
                                Entry(LAND_CATEGORY, format!("{name} {desc} {words}").to_lowercase(), crate::discovery::EARTHWORK, [name.into(), desc.into()]),
                                Node {
                                    display: Display::None,
                                    flex_shrink: 0.0,
                                    ..default()
                                },
                            ))
                            .with_children(|row| {
                                let action = (Action::GroundTool(tool), cost.into());
                                building_card(row, &card, action, None, &fonts, &icons, None)
                            });
                    }
                    entries.spawn((
                        growth_tree::Foot,
                        Node { margin: UiRect::top(Val::Px(10.0)), ..page::body() },
                    ));
                });
        });
}

/// Everything can be built from the menu but the town hall (ui.ts `BUILDABLE`).
fn available(id: u8) -> bool {
    id != 15 && id != game_core::SITE
}

fn input(
    keys: Res<crate::key_bindings::StrategyKeys>,
    mut keyboard: MessageReader<KeyboardInput>,
    help: Res<HelpState>,
    mut menu: ResMut<ConstructionMenu>,
    areas: Query<
        (Ref<Interaction>, Option<&Action>),
        Or<(
            With<Action>,
            With<PalettePanel>,
            With<Inspector>,
            With<RealmPanel>,
            With<ArmyPanel>,
            With<DecisionPanel>,
            With<LedgerArea>,
            With<crate::goals::GoalsCard>,
            With<crate::minimap::MapArea>,
            With<crate::minimap::MapCaption>,
            With<crate::map_layers::Layer>,
            With<crate::pen::PenBar>,
            With<crate::pen::Shape>,
            With<MapContextPanel>,
            Or<(With<crate::raid_alert::RaidAlert>, With<CoversWorld>)>,
        )>,
    >,
    mut session: Option<NonSendMut<Session>>,
    wheel: Res<AccumulatedMouseScroll>,
    mut scrolls: Query<
        (&mut ScrollPosition, &ComputedNode, Has<PaletteEntries>),
        With<LedgerScroll>,
    >,
    mut decision: Option<Single<&mut DecisionPanel>>,
    mut clock: ResMut<Time<Fixed>>,
    mut camera: Option<Single<&mut Orbit, With<Camera3d>>>,
    scene: Res<WorldScene>,
    mut settings: ResMut<crate::settings::SettingsScreen>,
    mut together: ResMut<crate::together::Together>,
    (mut start_walking, real_time, layers, mut confirm, opening, mut roster, mut watch): (
        ResMut<crate::close_camera::StartWalking>,
        Res<Time<Real>>,
        Res<crate::map_layers::Layers>,
        ResMut<crate::confirm::Confirm>,
        Res<crate::opening::Opening>,
        ResMut<crate::villagers::Roster>,
        ResMut<crate::steward::Watch>,
    ),
) {
    let Some(session) = session.as_mut().filter(|session| session.is_village() && !session.is_replay()) else {
        return;
    };
    // An open Settings sheet or full map covers the world: nothing under it reacts to the pointer.
    let pointer_over = settings.is_open()
        || confirm.is_open()
        || opening.covers()
        || layers.map
        || areas
            .iter()
            .any(|(interaction, _)| *interaction != Interaction::None);
    if menu.pointer_over != pointer_over {
        menu.pointer_over = pointer_over;
    }
    if help.captures_input() || confirm.is_open() || opening.covers() {
        keyboard.clear();
        return;
    }
    if menu.open && menu.searching {
        for event in keyboard
            .read()
            .filter(|event| event.state == ButtonState::Pressed)
        {
            match event.key_code {
                KeyCode::Escape => {
                    menu.query.clear();
                    menu.searching = false;
                }
                KeyCode::Enter => menu.searching = false,
                KeyCode::Backspace => {
                    menu.query.pop();
                }
                _ => {
                    if let Some(text) = &event.text {
                        let left = 80usize.saturating_sub(menu.query.chars().count());
                        menu.query.extend(
                            text.chars()
                                .filter(|character| !character.is_control())
                                .take(left),
                        );
                    }
                }
            }
        }
        if keys.just_pressed(KeyCode::Escape) {
            return;
        }
    } else if menu.villager_typing {
        for event in keyboard
            .read()
            .filter(|event| event.state == ButtonState::Pressed)
        {
            match event.key_code {
                KeyCode::Escape => {
                    menu.villager_query.clear();
                    menu.villager_typing = false;
                }
                KeyCode::Enter => menu.villager_typing = false,
                KeyCode::Backspace => {
                    menu.villager_query.pop();
                }
                _ => {
                    if let Some(text) = &event.text {
                        let left = 40usize.saturating_sub(menu.villager_query.chars().count());
                        menu.villager_query.extend(
                            text.chars()
                                .filter(|character| !character.is_control())
                                .take(left),
                        );
                    }
                }
            }
        }
        if keys.just_pressed(KeyCode::Escape) {
            return;
        }
    } else {
        keyboard.clear();
    }
    // "/" opens the Build pane and starts a fresh search, as in the browser.
    if !menu.is_open() && keys.just_pressed(KeyCode::Slash) && !help.captures_input() {
        menu.show(Pane::Build, session);
        menu.query.clear();
        menu.searching = true;
        return;
    }
    // H folds the ledger away or brings it back, as in the browser (in a battle H holds the line).
    if !menu.is_open() && keys.just_pressed(KeyCode::KeyH) && !session.world().battle_active() {
        let action = if menu.shown {
            Action::HideLedger
        } else {
            Action::ShowLedger
        };
        menu.toggle(action, session);
        return;
    }
    // Tab selects the next field army. (F is for walking: it also called out the whole barracks when a walk ended.)
    if !menu.is_open() && !session.world().battle_active() {
        if menu.pane == Pane::Military && menu.army.selected.is_some() {
            if keys.just_pressed(KeyCode::KeyB) {
                menu.army.apply(session, ArmyAction::Recall);
                return;
            }
            if keys.just_pressed(KeyCode::KeyG) {
                menu.army.apply(session, ArmyAction::Halt);
                return;
            }
        }
        for (key, order) in [
            (KeyCode::Tab, army_menu::ArmyAction::Select),
            (KeyCode::KeyJ, army_menu::ArmyAction::Merge),
            (KeyCode::KeyT, army_menu::ArmyAction::SplitPace),
        ] {
            if keys.just_pressed(key) {
                menu.army.apply(session, order);
                return;
            }
        }
    }
    // U upgrades what is selected (in a battle it doubles the ranks).
    if !menu.is_open()
        && keys.just_pressed(KeyCode::KeyU)
        && !session.world().battle_active()
        && !session.is_placing()
        && session.selected().is_some()
    {
        if session.group().is_empty() {
            session.upgrade_building();
        } else {
            let group = session.group_indices();
            session.upgrade_many(&group);
        }
        return;
    }
    for (key, action) in [
        (KeyCode::KeyB, Action::Toggle),
        (KeyCode::KeyG, Action::RealmToggle),
        (KeyCode::KeyP, Action::NeighboursToggle),
    ] {
        if !menu.is_open() && keys.just_pressed(key) {
            menu.toggle(action, session);
            return;
        }
    }
    if menu.is_open() && keys.just_pressed(KeyCode::Escape) {
        menu.close_panels();
        menu.pointer_over = true;
        return;
    }
    // `pointer_over` also holds while a sheet covers the world; the wheel belongs to that sheet.
    let covered = settings.is_open() || layers.map;
    if menu.shown && menu.pointer_over && !covered && wheel.delta.y != 0.0 {
        let scale = if wheel.unit == MouseScrollUnit::Line {
            34.0
        } else {
            1.0
        };
        // Only the pane on show has a size; the folded ones measure nothing.
        for (mut position, node, _) in &mut scrolls {
            if node.size().y <= 0.0 {
                continue;
            }
            let maximum =
                ((node.content_size().y - node.size().y) * node.inverse_scale_factor()).max(0.0);
            position.0.y = (position.0.y - wheel.delta.y * scale).clamp(0.0, maximum);
        }
    }
    for (interaction, action) in &areas {
        if !interaction.is_changed() || *interaction != Interaction::Pressed {
            continue;
        }
        // a click anywhere else ends typing in the villagers' search
        if menu.villager_typing && !matches!(action, Some(Action::SearchVillagers)) {
            menu.villager_typing = false;
        }
        match action {
            Some(Action::LookAt(at)) => {
                if let Some(camera) = camera.as_mut() {
                    let y = scene.ground().height(*at).unwrap_or(scene.centre_height());
                    camera.recenter(Vec3::new(at.x, y, at.y));
                }
            }
            Some(Action::Search) => {
                menu.searching = true;
                menu.villager_typing = false;
            }
            Some(Action::SearchVillagers) => {
                menu.villager_typing = true;
                menu.searching = false;
            }
            Some(Action::SearchAll) => {
                menu.category = ALL_CATEGORIES;
                menu.searching = true;
            }
            // (growth_tree.rs)
            Some(Action::Tree | Action::Everything) => {}
            Some(Action::Settings) => settings.show(),
            Some(Action::Together) => together.show(),
            Some(Action::Playback(multiplier)) => session.set_speed(*multiplier, &mut clock),
            Some(Action::Home) => {
                if let Some(camera) = camera {
                    camera
                        .into_inner()
                        .recenter(Vec3::Y * scene.centre_height());
                }
                return;
            }
            Some(
                action @ (Action::Toggle
                | Action::RealmToggle
                | Action::NeighboursToggle
                | Action::Pane(_)
                | Action::HideLedger
                | Action::ShowLedger),
            ) => menu.toggle(*action, session),
            Some(Action::Category(category)) => {
                menu.category = *category;
                menu.query.clear();
                menu.searching = false;
                for (mut position, _, palette) in &mut scrolls {
                    if palette {
                        position.0.y = 0.0;
                    }
                }
            }
            // Choosing a tool leaves the ledger open beside the world, as in the browser.
            Some(Action::Select(kind)) => {
                session.choose_building(*kind);
                menu.searching = false;
            }
            Some(Action::GroundTool(tool)) => {
                session.choose_ground_tool(*tool);
                menu.searching = false;
            }
            Some(Action::Upgrade) => session.upgrade_building(),
            Some(Action::Repair) => session.repair_building(),
            Some(Action::Rebuild) => session.rebuild_ruin(),
            Some(Action::Garrison(order)) => session.set_garrison(*order),
            Some(Action::Follow(id)) => roster.follow = *id,
            Some(Action::Flag(edit)) => {
                let seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(1, |t| t.as_nanos() as u64);
                let flag = edit.apply(session.flag(), seed);
                session.set_flag(flag);
            }
            Some(Action::StewardMode(on)) => {
                watch.mode = if *on {
                    crate::steward::Mode::Steward
                } else {
                    crate::steward::Mode::Pause
                };
            }
            Some(Action::Rally(which)) => session.pick_rally(*which),
            Some(Action::HireLord) => session.hire_lord(),
            Some(Action::DesignOption(bit, on)) => {
                let name = session
                    .selected()
                    .and_then(|key| menu.definitions.iter().find(|d| d.id == key.kind))
                    .and_then(|d| d.opts.get(usize::from(*bit)))
                    .map_or_else(|| "That".to_string(), |o| o.n.clone());
                session.set_design_option(*bit, *on, &name);
            }
            Some(Action::RallyReset(which)) => session.reset_rally(*which),
            Some(Action::Villagers) => {
                menu.open_section(ledger::Section::Villagers);
                menu.show(Pane::Village, session);
            }
            Some(action @ (Action::OpenLibrary | Action::OpenHall)) => {
                let kind = if matches!(action, Action::OpenHall) { 15 } else { 51 };
                let Some(at) = session.select_best(kind) else {
                    if kind == 51 {
                        session.tell(
                            "Build a Library first: every study is made there.".into(),
                            crate::news::Tone::Info,
                        );
                    }
                    return;
                };
                if let Some(camera) = camera {
                    let y = scene
                        .ground()
                        .height(at)
                        .unwrap_or(scene.centre_height())
                        .max(0.0);
                    camera.into_inner().recenter(Vec3::new(at.x, y, at.y));
                }
                menu.show(Pane::Selected, session);
                return;
            }
            Some(Action::FindRuin) => {
                if let Some(at) = session.select_recovery_ruin()
                    && let Some(camera) = camera
                {
                    let y = scene
                        .ground()
                        .height(at)
                        .unwrap_or(scene.centre_height())
                        .max(0.0);
                    camera.into_inner().recenter(Vec3::new(at.x, y, at.y));
                }
                return;
            }
            Some(Action::Demolish) => {
                if let Some(question) = session.demolition_question() {
                    confirm.ask(question);
                }
            }
            Some(Action::ToggleGate) => session.toggle_gate(),
            Some(Action::ToggleDrawbridge) => session.toggle_drawbridge(),
            Some(Action::ResurfaceRoads(tier)) => session.resurface_roads(*tier),
            Some(Action::AllRoadOptions(bit, on)) => session.set_all_road_options(*bit, *on),
            Some(Action::UpgradeWallRun(stone)) => session.upgrade_wall_run(*stone),
            Some(Action::SelectWallRun) => session.choose_wall_run(),
            Some(Action::ChooseAlike) => session.choose_alike(),
            Some(Action::UpgradeGroup) => {
                let group = session.group_indices();
                session.upgrade_many(&group);
            }
            Some(Action::RaiseGroup) => session.raise_group(),
            Some(Action::RampartGroup) => session.rampart_group(),
            Some(Action::ClearSelection) => session.clear_building_selection(),
            Some(Action::UpgradeAll(kind, tier)) => {
                let all = session.of_tier(*kind, *tier);
                session.upgrade_many(&all);
            }
            Some(Action::UpgradeOne(kind, tier)) => {
                let one: Vec<_> = session.of_tier(*kind, *tier).into_iter().take(1).collect();
                session.upgrade_many(&one);
            }
            Some(Action::ChooseAll(kind, tier)) => {
                let all = session.of_tier(*kind, *tier);
                session.choose_group(&all);
                menu.show(Pane::Selected, session);
                return;
            }
            Some(Action::UndoWallStroke) => session.undo_wall_stroke(),
            Some(Action::WallBrush(brush)) => session.choose_wall_brush(*brush),
            Some(Action::Workers(order)) => session.adjust_workers(*order),
            Some(Action::WorkFilter(filter)) => menu.work_filter = *filter,
            Some(Action::WorkSort(sort)) => menu.work_sort = *sort,
            Some(Action::WorkOpen(kind)) => {
                if !menu.work_open.remove(kind) {
                    menu.work_open.insert(*kind);
                }
            }
            Some(Action::WorkRow(index, order)) => session.adjust_workers_at(*index, *order),
            Some(Action::WorkGo(index)) => {
                if let Some(at) = session.select_index(*index) {
                    if let Some(camera) = camera {
                        let y = scene
                            .ground()
                            .height(at)
                            .unwrap_or(scene.centre_height())
                            .max(0.0);
                        camera.into_inner().recenter(Vec3::new(at.x, y, at.y));
                    }
                    menu.show(Pane::Selected, session);
                }
                return;
            }
            Some(Action::Section(section, open_only)) => {
                let open = &mut menu.sections[*section as usize];
                *open = *open_only || !*open;
                if *open_only {
                    menu.scroll_to = Some((*section, 3));
                    menu.show(Pane::Village, session);
                }
            }
            Some(Action::WorkAll { kind, each }) => session.work_all(*kind, *each),
            Some(Action::FindWorkers(kind)) => {
                let name = menu
                    .definitions
                    .iter()
                    .find(|definition| definition.id == *kind)
                    .map(|definition| definition.name.clone());
                menu.villager_query = name.unwrap_or_default();
                menu.open_section(ledger::Section::Villagers);
                menu.show(Pane::Village, session);
            }
            Some(Action::PlantZone(true)) => session.pick_zone(),
            Some(Action::PlantZone(false)) => {
                if let Some(key) = session.selected() {
                    session.set_zone(key, None);
                }
            }
            Some(Action::ManorAffairs) => {
                menu.guide.choose(realm_guide::MANOR_CHAPTER);
                menu.show(Pane::Realm, session);
            }
            Some(Action::AdjustReserves) => {
                menu.sections[ledger::Section::Reserves as usize] = true;
                menu.show(Pane::Stock, session);
            }
            Some(Action::FlowOf(store)) => {
                menu.flow_resource = *store;
                menu.sections[ledger::Section::Flow as usize] = true;
                menu.show(Pane::Stock, session);
                for (mut position, ..) in &mut scrolls {
                    position.0.y = 0.0;
                }
            }
            Some(Action::NextBehind(store)) => {
                let now = real_time.elapsed_secs();
                let menu = &mut *menu;
                let at = topbar::next_behind(
                    &mut menu.rounds,
                    &menu.definitions,
                    session,
                    *store,
                    now,
                );
                if let (Some(at), Some(camera)) = (at, camera.as_mut()) {
                    let y = scene.ground().height(at).unwrap_or(scene.centre_height());
                    camera.recenter(Vec3::new(at.x, y, at.y));
                }
            }
            Some(Action::Flow(resource)) => {
                menu.flow_resource = *resource;
                menu.sections[ledger::Section::Flow as usize] = true;
                for (mut position, ..) in &mut scrolls {
                    position.0.y = 0.0;
                }
            }
            Some(Action::Reserve { wood, delta }) => session.change_reserve(*wood, *delta),
            Some(Action::Field(mode)) => session.change_field_mode(*mode),
            Some(Action::Realm(act, value)) => session.realm_order(*act, i32::from(*value)),
            Some(Action::Choose(option)) => {
                if let Some(panel) = decision.as_mut()
                    && let Some(kind) = panel.kind
                {
                    panel.notice = session.answer_choice(kind, *option);
                }
            }
            Some(Action::Lesson(chapter)) => menu.guide.choose(*chapter),
            Some(Action::Decree(decree)) => menu.guide.decree(session, *decree),
            Some(Action::Bailiff(index)) => menu.guide.bailiff(session, *index),
            Some(Action::BishopOrder(action)) => menu.guide.bishop(session, *action),
            Some(Action::Church(order)) => menu.guide.church(session, *order),
            Some(Action::AimWrath(tag)) => menu.guide.aim(*tag),
            Some(Action::Harbour(order)) => menu.guide.harbour(session, *order),
            Some(Action::Chart(pick)) => menu.guide.chart(session, *pick),
            Some(Action::Thieves(order)) => menu.guide.thieves(session, *order),
            Some(Action::Town(order)) => menu.guide.town(session, *order),
            Some(Action::Fair(order)) => menu.guide.fair(session, *order),
            Some(Action::Captain(order)) => menu.guide.captain(session, *order),
            Some(Action::CaptainsPage) => {
                menu.guide.choose(realm_guide::CAPTAINS_CHAPTER);
                menu.show(Pane::Realm, session);
            }
            Some(Action::Popinjay) => {
                start_walking.shoots = true;
                if let Some(camera) = camera.as_mut() {
                    crate::map_layers::visit_fair(session.world(), &scene, camera);
                }
            }
            Some(Action::FairPage) => {
                menu.guide.choose(realm_guide::FAIR_CHAPTER);
                menu.show(Pane::Realm, session);
            }
            Some(Action::TownPage) => {
                menu.guide.choose(realm_guide::TOWN_CHAPTER);
                menu.show(Pane::Realm, session);
            }
            Some(Action::ThievesPage) => {
                menu.guide.choose(realm_guide::THIEVES_CHAPTER);
                menu.show(Pane::Realm, session);
            }
            Some(Action::HarbourPage) => {
                menu.guide.choose(realm_guide::HARBOUR_CHAPTER);
                menu.show(Pane::Realm, session);
            }
            Some(Action::ChurchPage) => {
                menu.guide.choose(realm_guide::CHURCH_CHAPTER);
                menu.show(Pane::Realm, session);
            }
            Some(Action::FiefOrder(action, site)) => {
                let from_page = menu.pane == Pane::Selected;
                let said = menu.guide.fief(session, *action, *site).to_string();
                if from_page && !said.is_empty() {
                    session.tell(said, crate::news::Tone::Info);
                }
            }
            Some(Action::CrownCart { good, amount, want }) => {
                session.crown_cart(*good, *amount, *want);
            }
            Some(Action::Place(order)) => match *order {
                wild_page::PlaceOrder::Enter(army) => session.enter_place(army),
                wild_page::PlaceOrder::Send(army) => session.send_to_selected_place(army),
                wild_page::PlaceOrder::Tithe => session.pay_tithe(),
                wild_page::PlaceOrder::Abandon => session.abandon_shaft(),
                wild_page::PlaceOrder::Road => session.road_to_shaft(),
                wild_page::PlaceOrder::Leave => session.leave_territory(),
                wild_page::PlaceOrder::Supply => session.supply_territory(),
                wild_page::PlaceOrder::Preach(j) => {
                    let said = session.church_order(crate::session::faith::ChurchOrder::Preach(j));
                    session.tell(said, crate::news::Tone::Info);
                }
            },
            Some(Action::NextHolding) => menu.guide.next_holding(session.world()),
            Some(Action::SendTribute) => menu.guide.send_tribute(session),
            Some(Action::CrownResponse { demand, option }) => {
                menu.guide.answer_crown(session, *demand, *option)
            }
            Some(Action::RealmSetting) => menu.guide.toggle_setting(),
            Some(Action::VisitCity | Action::VisitHolyCity | Action::VisitHarbour) => {
                let city = match action {
                    Some(Action::VisitHolyCity) => session.holy_city(),
                    Some(Action::VisitHarbour) => session.harbour_city(),
                    _ => session.royal_city(),
                };
                if let (Some(city), Some(camera)) = (city, camera.as_mut()) {
                    crate::map_layers::visit_city(city, &scene, camera);
                }
            }
            Some(Action::VisitDen) => {
                if let (Some(den), Some(camera)) = (session.thieves_den(), camera.as_mut()) {
                    crate::map_layers::visit_den(den, &scene, camera);
                }
            }
            Some(Action::VisitFort) => {
                if let (Some(fort), Some(camera)) = (session.fortress(), camera.as_mut()) {
                    crate::map_layers::visit_fort(fort, &scene, camera);
                }
            }
            Some(Action::VisitFair) => {
                if let Some(camera) = camera.as_mut() {
                    crate::map_layers::visit_fair(session.world(), &scene, camera);
                }
            }
            Some(Action::Board(name)) => start_walking.aboard = Some(crate::close_camera::Boarding::Own(u32::from(*name))),
            Some(Action::Neighbour(NeighbourAction::Visit)) => {
                if let (Some(rival), Some(camera)) =
                    (session.rivals().get(menu.neighbours.selected()), camera.as_mut())
                {
                    let ground = scene.ground();
                    let at = Vec2::from(rival.origin()) - ground.origin();
                    camera.visit(at, crate::map_layers::NEIGHBOUR_VIEW, ground);
                }
            }
            Some(Action::Siege(order)) => {
                let army = menu.army.selected;
                menu.guide.siege(session, *order, army)
            }
            Some(Action::Army(order)) => menu.army.apply(session, *order),
            Some(Action::MarchHere { army, at }) => {
                menu.select_armies(session, &[*army], false, false);
                menu.order_march(session, *at);
            }
            Some(Action::OpenNeighbour(index)) => menu.open_neighbour(*index, session),
            Some(Action::Neighbour(order)) => {
                let armies: Vec<u32> = menu.army.selection().collect();
                menu.neighbours.apply(session, *order, &armies)
            }
            // market.rs answers these.
            Some(Action::Buy { .. } | Action::VisitMarket) | None => (),
        }
    }
}

fn update_palette(
    menu: Res<ConstructionMenu>,
    panel: Option<Single<&mut Node, With<PalettePanel>>>,
    mut entries: Query<(&Entry, &mut Node), Without<PalettePanel>>,
    mut buttons: Query<
        (
            &Action,
            &Interaction,
            &mut BackgroundColor,
            Has<ledger::PaperStyle>,
            Has<selected::GoldStyle>,
            Has<page::Chosen>,
            Has<page::Quiet>,
        ),
        Without<ledger::Tab>,
    >,
    mut search: Query<
        (&mut Text, &mut Node, Has<CatalogCount>),
        (
            Or<(With<CatalogQuery>, With<CatalogCount>)>,
            Without<Entry>,
            Without<PalettePanel>,
        ),
    >,
    mut empty: Query<
        &mut Node,
        (
            With<CatalogEmpty>,
            Without<CatalogQuery>,
            Without<Entry>,
            Without<PalettePanel>,
            Without<CatalogCount>,
        ),
    >,
    mut heads: Query<(&GroupHead, &mut Node), (Without<Entry>, Without<PalettePanel>, Without<CatalogQuery>, Without<CatalogCount>, Without<CatalogEmpty>)>,
    session: Option<NonSend<Session>>,
    clock: Res<Time<Fixed>>,
    watch: Res<crate::steward::Watch>,
    mut known: Local<Option<u64>>,
) {
    let discovery = session.as_ref().map(|session| session.discovery());
    let revision = discovery.map(|discovery| discovery.revision());
    let opened = std::mem::replace(&mut *known, revision) != revision;
    if let Some(mut panel) = panel.filter(|_| menu.is_changed() || opened) {
        panel.display = if menu.open {
            Display::Flex
        } else {
            Display::None
        };
        let query = menu.query.to_lowercase();
        // As in the browser, a category narrows a search too; an empty list offers all categories.
        let mut shown = 0;
        let mut groups = 0u32;
        for (entry, mut node) in &mut entries {
            let visible = (menu.category == ALL_CATEGORIES || menu.category == entry.0)
                && discovery.is_none_or(|discovery| discovery.knows(entry.2))
                && (catalog_matches(&entry.1, &query)
                    || crate::dutch::on()
                        && catalog_matches(&entry.3.each_ref().map(|text| crate::dutch::say(text).to_lowercase()).join(" "), &query));
            shown += usize::from(visible);
            groups |= u32::from(visible) << entry.0;
            node.display = if visible {
                Display::Flex
            } else {
                Display::None
            };
        }
        for (head, mut node) in &mut heads {
            let visible = menu.category == ALL_CATEGORIES && groups & (1 << head.0) != 0;
            node.display = if visible { Display::Flex } else { Display::None };
        }
        let narrowed = !query.trim().is_empty() || menu.category != ALL_CATEGORIES;
        for (mut text, mut node, count) in &mut search {
            text.0 = if count {
                node.display = if narrowed {
                    Display::Flex
                } else {
                    Display::None
                };
                format!("{shown} {}", if shown == 1 { "match" } else { "matches" })
            } else if query.is_empty() && !menu.searching {
                "Search buildings, tools or outputs…".into()
            } else if menu.searching {
                format!("{}|", menu.query)
            } else {
                menu.query.clone()
            };
        }
        for mut node in &mut empty {
            node.display = if shown == 0 {
                Display::Flex
            } else {
                Display::None
            };
        }
    }
    for (action, interaction, mut color, paper_style, gold, chosen, quiet) in &mut buttons {
        if matches!(
            action,
            Action::HideLedger | Action::ShowLedger | Action::Villagers
        ) {
            continue;
        }
        let selected = match action {
            Action::Toggle => menu.open,
            Action::Playback(speed) => session.as_ref().is_some_and(|session| {
                if session.is_running() {
                    *speed > 0
                        && (1.0 / clock.timestep().as_secs_f64() / TICKS_PER_SECOND).round() as u8
                            == *speed
                } else {
                    *speed == 0
                }
            }),
            Action::Category(category) => menu.category == *category,
            Action::WorkFilter(filter) => menu.work_filter == *filter,
            Action::WorkSort(sort) => menu.work_sort == *sort,
            Action::NeighboursToggle => menu.neighbours.open,
            Action::StewardMode(on) => (watch.mode == crate::steward::Mode::Steward) == *on,
            _ => chosen,
        };
        let next = if gold {
            // The browser's `.primary`: gold, a little brighter under the pointer.
            if *interaction != Interaction::None {
                Color::srgb_u8(236, 200, 122)
            } else {
                GOLD
            }
        } else if matches!(action, Action::Choose(_)) {
            village_choices::button_color(*interaction)
        } else if matches!(action, Action::Search | Action::SearchVillagers) {
            Color::srgb_u8(248, 240, 216)
        } else if matches!(action, Action::Select(_) | Action::GroundTool(_)) {
            // (the card of what is in hand stays lit)
            let in_hand = session.as_ref().is_some_and(|session| match action {
                Action::Select(kind) => session.placing().is_some_and(|(placed, _)| placed == *kind),
                Action::GroundTool(tool) => {
                    session.brush().is_some_and(|brush| brush.tool() == *tool)
                }
                _ => false,
            });
            if in_hand {
                Color::srgb_u8(247, 222, 158)
            } else if *interaction != Interaction::None {
                Color::srgb_u8(248, 240, 216)
            } else {
                Color::srgb_u8(243, 233, 205)
            }
        } else if quiet || matches!(action, Action::Section(_, false) | Action::Flow(_)) {
            if *interaction != Interaction::None {
                Color::srgba_u8(160, 120, 60, 40)
            } else {
                Color::NONE
            }
        } else if paper_style
            || matches!(
                action,
                Action::Category(_)
                    | Action::SearchAll
                    | Action::Select(_)
            )
        {
            match (selected, *interaction != Interaction::None) {
                (true, false) => page::CHOSEN,
                (true, true) => Color::srgb_u8(244, 221, 164),
                (false, true) => Color::srgb_u8(248, 240, 216),
                (false, false) => PAPER_2,
            }
        } else if selected || *interaction != Interaction::None {
            ACTIVE
        } else {
            BUTTON
        };
        if color.0 != next {
            color.0 = next;
        }
    }
}

type InspectionState = (
    u64,
    usize,
    Option<crate::session::BuildingKey>,
    Option<crate::session::RuinKey>,
    &'static str,
    bool,
    Option<Vec2>,
);

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_inspector(
    session: Option<NonSend<Session>>,
    mut menu: ResMut<ConstructionMenu>,
    panel: Option<Single<&mut Node, With<Inspector>>>,
    mut tools: Query<(&InspectorTools, &mut Node), Without<Inspector>>,
    text: Option<Single<&mut Text, (With<InspectionText>, Without<InspectionTitle>)>>,
    title: Option<Single<&mut Text, (With<InspectionTitle>, Without<InspectionText>)>>,
    mut text_node: Query<
        &mut Node,
        (
            With<InspectionText>,
            Without<Inspector>,
            Without<InspectorTools>,
        ),
    >,
    mut previous: Local<Option<InspectionState>>,
    mut last_selected: Local<(
        Option<crate::session::BuildingKey>,
        Option<crate::session::RuinKey>,
        Option<Vec2>,
    )>,
) {
    let (Some(session), Some(mut panel), Some(mut text), Some(mut title)) =
        (session, panel, text, title)
    else {
        return;
    };
    // A new selection opens the Selected page; clearing it goes back to the pane before.
    let selected = session.selected();
    let ruin = session.selected_ruin();
    let place = session.selected_place();
    let place_at = place.map(|place| place.at);
    if (selected, ruin, place_at) != *last_selected {
        *last_selected = (selected, ruin, place_at);
        if (selected.is_some() || ruin.is_some() || place.is_some()) && menu.pane != Pane::Selected {
            menu.before_selection = Some(menu.pane);
            menu.pane = Pane::Selected;
            menu.shown = true;
            menu.sync();
        }
    }
    if selected.is_none() && ruin.is_none() && place.is_none() && menu.pane == Pane::Selected {
        menu.pane = menu.before_selection.take().unwrap_or(Pane::Build);
        menu.sync();
    }
    let state = (
        session.revision(),
        session.group().len(),
        selected,
        ruin,
        session.building_notice(),
        !(menu.shown && menu.pane == Pane::Selected),
        place_at,
    );
    if *previous == Some(state) {
        return;
    }
    *previous = Some(state);
    panel.display = Display::None;
    if state.5 {
        return;
    }
    if let Some(ruin) = ruin {
        // A ruin's page, as the browser's: what stood there, and raising it again.
        panel.display = Display::Flex;
        let definition = &menu.definitions[usize::from(ruin.kind)];
        title.0 = crate::village_report::tier_name(ruin.kind, ruin.tier).into();
        let mut label = format!(
            "{}: burnt or smashed down\nRebuild it as it was, for less than a new one.",
            definition.name
        );
        add_cost(&mut label, "Rebuild cost", &session.ruin_cost());
        label.push_str(
            "\nA Builders' Yard will rebuild ruins and mend damaged buildings on its own while \
             you have the materials.",
        );
        if !state.4.is_empty() {
            label.push('\n');
            label.push_str(state.4);
        }
        text.0 = label;
        for mut node in &mut text_node {
            node.display = Display::Flex;
        }
        for (tools, mut row) in &mut tools {
            row.display = if *tools == InspectorTools::Ruin {
                Display::Flex
            } else {
                Display::None
            };
        }
        return;
    }
    if let Some(place) = place {
        // The rest of a wild place's page is wild_page.rs's.
        panel.display = Display::Flex;
        title.0 = crate::territories::facts(&session, &place).map_or_else(|| place.name().into(), |facts| facts.name);
        text.0.clear();
        for (_, mut row) in &mut tools {
            row.display = Display::None;
        }
        for mut node in &mut text_node {
            node.display = Display::None;
        }
        return;
    }
    let (Some(key), Some((index, tier))) = (state.2, session.inspect_building()) else {
        return;
    };
    panel.display = Display::Flex;
    // The rest of a building's page is selected.rs's.
    title.0 = match session.group().len() {
        0 => crate::village_report::tier_name(key.kind, tier).into(),
        count => format!("{count} buildings"),
    };
    text.0.clear();
    let _ = index;
    for (_, mut row) in &mut tools {
        row.display = Display::None;
    }
    for mut node in &mut text_node {
        node.display = Display::None;
    }
}

fn add_cost(label: &mut String, operation: &str, cost: &[i32]) {
    if cost.is_empty() {
        return;
    }
    label.push_str(&format!(
        "\n{operation} {}",
        cost.chunks_exact(2)
            .map(|pair| format!("{} {}", pair[1], RESOURCES[pair[0] as usize]))
            .collect::<Vec<_>>()
            .join(", ")
    ));
}

#[cfg(test)]
mod tests {
    use super::catalog_matches;

    #[test]
    fn search_words_start_words_of_the_entry() {
        let entry = "farm grows grain on open fields 20 wood";
        assert!(catalog_matches(entry, ""));
        assert!(catalog_matches(entry, "gra"));
        assert!(catalog_matches(entry, "farm  wood"));
        assert!(!catalog_matches(entry, "rain"));
        assert!(!catalog_matches(entry, "farm stone"));
    }
}
