use std::{
    io,
    path::PathBuf,
    thread::{self, JoinHandle},
};

use bevy::{
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
};
use game_core::{World, footprint_of};
use serde_json::{Value, json};

use crate::{
    construction::army_menu::ArmyAction,
    ground_tools::{self, Area, Brush, BrushKind, Stroke},
    journal::Journal,
    scene::{WorldScene, bridge_hit},
    storage::write_checkpoint,
};

pub(crate) const TICKS_PER_SECOND: f64 = 0.5;
const AUTOSAVE_TICKS: u64 = 30;
type SaveResult = (u64, io::Result<()>);

#[derive(Clone, Copy)]
pub(crate) enum WorldKind {
    Village,
    RoyalCity,
}

impl WorldKind {
    pub(crate) fn of(world: &World) -> Self {
        if world.royal_status().is_empty() {
            Self::Village
        } else {
            Self::RoyalCity
        }
    }

    pub(crate) fn step(self, world: &mut World) {
        match self {
            Self::Village => world.step(),
            Self::RoyalCity => world.royal_step(),
        }
    }
}

pub(crate) fn print_hashes(world: &World) {
    let hashes = world
        .state_hash_and_parts()
        .into_iter()
        .map(|hash| hash.to_string())
        .collect::<Vec<_>>()
        .join(" ");
    println!("replay {} {hashes}", world.tick());
}

/// The design option of a wall that makes it a rampart.
pub(crate) const RAMPART: u8 = 4;

pub struct Session {
    world: World,
    revision: u64,
    build: Option<BuildSelection>,
    brush: Option<Brush>,
    /// The ground tools as they were last used.
    tools: [Brush; 3],
    stroke: Option<Stroke>,
    /// The height last chosen for raised or lowered ground.
    earthwork_height: Option<i32>,
    strokes_laid: u32,
    ground_worked: u32,
    refused: u32,
    wall_brush: Option<crate::walls::WallBrush>,
    /// What each of the last strokes of the wall brush did, for Undo.
    wall_undo: Vec<Vec<WallUndo>>,
    /// What the stroke being drawn did (pieces), and why it left the last piece alone.
    wall_done: usize,
    wall_why: Option<String>,
    placement_result: Option<i32>,
    selected: Option<BuildingKey>,
    /// Buildings chosen together, the selected one first; it counts only while that one is still
    /// the selected building (`group`).
    group: Vec<BuildingKey>,
    /// A ruin clicked in the world (selected in place of a building).
    ruin: Option<RuinKey>,
    /// A wild place clicked in the world: where it lies on the map.
    place: Option<Vec2>,
    building_notice: &'static str,
    foundation: Option<(Vec2, Vec2)>,
    kind: WorldKind,
    running: bool,
    save: Option<PathBuf>,
    save_status: Option<SaveStatus>,
    save_at_exit: bool,
    saved_revision: Option<u64>,
    save_job: Option<JoinHandle<SaveResult>>,
    queued_save: Option<(u64, Vec<u8>, Option<Vec<u8>>)>,
    journal: Option<Journal>,
    replay_recording: Option<crate::replay_viewer::Recording>,
    replay_only: bool,
    /// Ticks that went by in a replay since it was asked (`take_replay_ticks`).
    replay_ticks: u64,
    fights: fights::Fights,
    /// The shots of the last tick, wherever they were fired.
    loosed: Vec<f32>,
    /// What came down from heaven and was not drawn yet.
    signs: Vec<faith::Sign>,
    /// How each fight that ended lately stood at its end, with the village's tag and the tick.
    ended: Vec<(i32, u64, Vec<f32>)>,
    projectiles: Vec<f32>,
    navigation: Option<JoinHandle<game_core::PreparedNavigation>>,
    navigation_started: bool,
    /// The paths to the neighbours as they are worked out for the village of this moment (`look_ahead`).
    paths: Option<Task<game_core::Ahead>>,
    /// Since which tick the village should be saved.
    autosave: Option<u64>,
    /// Core events not yet shown; the first batch, from before the window opened, goes to the chronicle only.
    events: Vec<i32>,
    loaded_events: Vec<i32>,
    /// The computer-run neighbours of a solo game, and what they said this tick.
    campaign: Option<crate::campaign::Campaign>,
    /// The speed the player pressed last, until the room has taken note (together.rs `keep_time`).
    asked_speed: Option<u8>,
    /// What there is to tell: the words, their tone, the tick, and whether they answer the player.
    notes: Vec<(String, crate::news::Tone, u64, bool)>,
    /// Armies marching to a wild place (army → the place's map position), to go in when they stop beside it.
    visits: Vec<(u32, Vec2)>,
    /// Armies walking along the border (army → the end of its present leg), and the land as `patrol` measures it.
    patrols: Vec<patrol::Patrol>,
    border_cells: Vec<u8>,
    /// Armies marching over to join another (army → the army it joins, tries), as main.ts `joinUps`.
    join_ups: Vec<(u32, u32, u8)>,
    /// The rally point being chosen on the ground: 0 the barracks', 1 the castle's.
    rally_pick: Option<u8>,
    /// The forester whose planting zone the next click on the ground sets.
    zone_pick: Option<BuildingKey>,
    /// Which buildings, goods and pages the village has come to know.
    discovery: crate::discovery::Discovery,
    /// Who lives in it.
    register: crate::register::Register,
    /// The tick and the revision when the register looked last.
    registered: Option<(u64, u64)>,
    /// The player wants no help from the crown until this tick.
    no_help_until: u64,
    /// Another village stands here now, so the chronicle starts on an empty page.
    new_chronicle: bool,
}

/// The number of the crown's letter among the questions (`Session::question`).
const CROWN_LETTER: u32 = u32::MAX;

pub(crate) mod crime;
pub(crate) mod faith;
mod patrol;
mod territories;
pub(crate) mod town;
pub(crate) mod fair;
pub(crate) mod mercenaries;
pub(crate) mod works;
mod fights;
pub(crate) mod voyages;
pub(crate) use territories::pays;

impl Session {
    pub fn new(mut world: World, save: Option<PathBuf>) -> Self {
        world.take_terrain_box();
        let loaded_events = world.take_events();
        let orders = save.as_deref().and_then(|path| std::fs::read(orders_path(path)).ok()).unwrap_or_default();
        let (visits, join_ups) = (read_visits(&orders, &world), read_join_ups(&orders, &world));
        Self {
            discovery: crate::discovery::Discovery::new(&world, save.as_deref()),
            register: crate::register::Register::new(&world, save.as_deref()),
            registered: None,
            no_help_until: 0,
            new_chronicle: false,
            events: Vec::new(),
            loaded_events,
            campaign: None,
            asked_speed: None,
            notes: Vec::new(),
            visits,
            patrols: read_patrols(&orders, &world).into_iter().map(|(army, to)| patrol::Patrol { army, to, missed: 0 }).collect(),
            border_cells: Vec::new(),
            join_ups,
            rally_pick: None,
            zone_pick: None,
            kind: WorldKind::of(&world),
            world,
            revision: 0,
            build: None,
            brush: None,
            tools: Brush::TOOLS,
            stroke: None,
            earthwork_height: None,
            strokes_laid: 0,
            ground_worked: 0,
            refused: 0,
            wall_brush: None,
            wall_undo: Vec::new(),
            wall_done: 0,
            wall_why: None,
            placement_result: None,
            selected: None,
            group: Vec::new(),
            ruin: None,
            place: None,
            building_notice: "",
            foundation: None,
            running: false,
            save,
            save_status: None,
            save_at_exit: false,
            saved_revision: None,
            save_job: None,
            queued_save: None,
            journal: None,
            replay_recording: None,
            replay_only: false,
            replay_ticks: 0,
            fights: fights::Fights::default(),
            loosed: Vec::new(),
            signs: Vec::new(),
            ended: Vec::new(),
            projectiles: Vec::new(),
            navigation: None,
            navigation_started: false,
            paths: None,
            autosave: None,
        }
    }

    /// Every frame: when something was built, the paths to the neighbours are worked out again on another thread
    /// (game-core's ahead.rs), before the village needs them. They took most of a second.
    fn look_ahead(&mut self) {
        if let Some(task) = &mut self.paths {
            let Some(ahead) = block_on(poll_once(task)) else { return };
            self.world.take_ahead(ahead);
            self.paths = None;
        }
        if self.world.paths_due().is_some()
            && let Some(pool) = AsyncComputeTaskPool::try_get()
        {
            let copy = self.world.clone();
            self.paths = Some(pool.spawn(async move { copy.look_ahead() }));
        }
    }

    /// Every frame: one of the neighbours plays the tick that the player's village has had already.
    fn breathe(&mut self) {
        let tick = self.world.tick();
        if let Some(campaign) = &mut self.campaign {
            let notes = &mut self.notes;
            campaign.breathe(&mut self.world, &mut |text, tone| notes.push((text, tone, tick, false)));
        }
        let behind = self.campaign.as_ref().is_some_and(crate::campaign::Campaign::is_behind);
        if self.autosave.is_some_and(|since| !behind || tick >= since + AUTOSAVE_TICKS / 2) {
            self.save();
        }
    }

    /// The neighbours are all as far as the player's village, as a save wants them.
    fn catch_up(&mut self) {
        let tick = self.world.tick();
        if let Some(campaign) = self.campaign.as_mut().filter(|campaign| campaign.is_behind()) {
            let notes = &mut self.notes;
            campaign.catch_up(&mut self.world, &mut |text, tone| notes.push((text, tone, tick, false)));
        }
    }

    fn step(&mut self) {
        if self.replay_only {
            self.replay_ticks += 1;
            return;
        }
        self.install_navigation();
        let previous_tick = self.world.tick();
        let previous_terrain = self.world.terrain_version();
        // (whoever is nearly done is waited for: that is sooner than beginning again)
        if self.world.paths_next_step()
            && let Some(task) = self.paths.take()
        {
            self.world.take_ahead(block_on(task));
        }
        self.kind.step(&mut self.world);
        if let Some(campaign) = &mut self.campaign {
            let tick = self.world.tick();
            let notes = &mut self.notes;
            campaign.step(&mut self.world, &mut |text, tone| {
                notes.push((text, tone, tick, false))
            });
            self.take_conquests();
            if tick.is_multiple_of(60) {
                let fallen = crate::ending::has_fallen(&self.world);
                self.in_room(|room, village, say| room.fall(village, fallen, say));
            }
        }
        let terrain_changes = self.world.terrain_version().wrapping_sub(previous_terrain);
        if terrain_changes != 0 {
            let bounds = self.world.take_terrain_box();
            if let [x0, z0, x1, z1, count] = bounds.as_slice()
                && *count as u32 == terrain_changes
            {
                let origin = Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32);
                let low = Vec2::new(*x0, *z0) - origin;
                let high = Vec2::new(*x1, *z1) - origin;
                self.mark_ground_dirty((low + high) * 0.5, (high - low) * 0.5);
            } else {
                self.mark_ground_dirty(Vec2::ZERO, Vec2::splat(crate::terrain::RADIUS + 3.0));
            }
        }
        self.check_visits();
        self.check_join_ups();
        self.check_patrols();
        if self.world.tick().is_multiple_of(60) {
            self.tend_territories();
        }
        self.revision += 1;
        let mut events = self.world.take_events();
        self.hear_of_territories(&mut events);
        self.hear_of_faith(&mut events);
        self.hear_of_ships(&mut events);
        self.hear_of_crime(&mut events);
        self.hear_of_town(&mut events);
        self.hear_of_the_fair(&mut events);
        self.hear_of_the_captains(&mut events);
        self.hear_of_the_works(&mut events);
        self.discovery.hear(&events);
        self.events.extend(events);
        if self.world.tick().is_multiple_of(crate::discovery::EVERY) {
            self.discover();
        }
        let shots = self.world.take_shots();
        let available = (crate::projectiles::CAPACITY * 7)
            .saturating_sub(self.projectiles.len())
            .min(shots.len());
        self.projectiles.extend_from_slice(&shots[..available]);
        self.loosed = shots;
        let tick = self.world.tick();
        self.ended.retain(|&(_, at, _)| at + 40 > tick);
        let mine = self.my_tag();
        let mut close = |tag, world: &mut World| {
            let frame = world.take_last_battle_frame();
            if !frame.is_empty() {
                self.ended.push((tag, world.tick(), frame));
            }
        };
        close(mine, &mut self.world);
        // what flies in the other villages and before the royal city
        if let Some(campaign) = &mut self.campaign {
            let rivals = campaign.rivals.iter_mut().map(|rival| (rival.tag, &mut *rival.world));
            for (tag, world) in rivals.chain([(CROWN, &mut campaign.royal.world)]) {
                let shots = world.take_shots();
                let room = (crate::projectiles::CAPACITY * 7).saturating_sub(self.projectiles.len());
                self.projectiles.extend_from_slice(&shots[..room.min(shots.len())]);
                self.loosed.extend(shots);
                close(tag, world);
            }
        }
        if self.world.tick() > previous_tick && self.world.tick().is_multiple_of(AUTOSAVE_TICKS) {
            // (a save wants every neighbour to have had its turn: `breathe` waits for them)
            if self.campaign.as_ref().is_some_and(crate::campaign::Campaign::is_behind) {
                self.autosave.get_or_insert(self.world.tick());
            } else {
                self.save();
            }
        }
    }

    pub(crate) fn register(&self) -> &crate::register::Register {
        &self.register
    }

    /// What there is to tell of the villagers by name, now that so much has changed. The events that a line with a name
    /// says better are taken out.
    fn hear_of_people(&mut self, roster: &[crate::villagers::RosterRow]) -> Vec<crate::register::Line> {
        let now = Some((self.world.tick(), self.revision));
        if std::mem::replace(&mut self.registered, now) == now {
            return Vec::new();
        }
        // (a replay, or a battle of its own: as many people as there are, but nothing to tell)
        if !self.is_village() || self.replay_only {
            self.register.count(&self.world);
            return Vec::new();
        }
        self.register.follow(&self.world, roster, &mut self.events)
    }

    pub(crate) fn discovery(&self) -> &crate::discovery::Discovery {
        &self.discovery
    }

    pub(crate) fn discovery_mut(&mut self) -> &mut crate::discovery::Discovery {
        &mut self.discovery
    }

    /// Opens what the village has come to; the tidings say so.
    fn discover(&mut self) {
        let in_room = self.campaign.as_ref().is_some_and(|campaign| campaign.room().is_some());
        let new = self.discovery.look(&self.world, in_room);
        if let Some(words) = crate::discovery::told(&new) {
            self.report(words, crate::news::Tone::Info);
        }
    }

    pub(crate) fn prepare_navigation(&mut self) {
        if self.navigation_started {
            return;
        }
        let seed = self.world.map_seed();
        self.navigation = Some(thread::spawn(move || {
            game_core::PreparedNavigation::build(seed)
        }));
        self.navigation_started = true;
    }

    pub(crate) fn take_projectiles(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.projectiles)
    }

    /// Every shot of the last tick, as `World::take_shots` lists them.
    pub(crate) fn loosed(&self) -> &[f32] {
        &self.loosed
    }

    /// How a fight that ended after the tick `since` stood at its end.
    pub(crate) fn last_stand(&self, tag: i32, since: Option<u64>) -> Option<&[f32]> {
        let since = since?;
        self.ended
            .iter()
            .rev()
            .find(|&&(village, tick, _)| village == tag && tick > since)
            .map(|(.., frame)| &frame[..])
    }

    fn install_navigation(&mut self) {
        if self
            .navigation
            .as_ref()
            .is_some_and(|job| job.is_finished())
            && let Some(job) = self.navigation.take()
            && let Ok(grid) = job.join()
        {
            grid.install();
        }
    }

    pub(crate) fn world(&self) -> &World {
        &self.world
    }

    pub(crate) fn kind(&self) -> WorldKind {
        self.kind
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn is_replay(&self) -> bool {
        self.replay_only
    }

    pub(crate) fn is_recording_replay(&self) -> bool {
        self.replay_recording.is_some()
    }

    pub(crate) fn enter_replay(&mut self) {
        self.replay_only = true;
        self.running = false;
        self.loaded_events.clear();
    }

    pub(crate) fn take_replay_ticks(&mut self) -> u64 {
        std::mem::take(&mut self.replay_ticks)
    }

    /// Shows another moment of the replay. When it plays on, what was shot on the way there flies too.
    pub(crate) fn seek_replay(&mut self, bytes: &[u8], plays_on: bool) -> Result<(), String> {
        let mut world = game_core::world_restore(bytes).ok_or("The replay frame is invalid.")?;
        if !self.replay_only || world.map_seed() != self.world.map_seed()
            || world.origin_x() != self.world.origin_x() || world.origin_y() != self.world.origin_y()
        {
            return Err("The replay frame belongs to a different village.".into());
        }
        let redraw_ground = world.terrain_version() != self.world.terrain_version()
            || world.paint_version() != self.world.paint_version();
        world.take_terrain_box();
        world.take_events();
        self.projectiles.clear();
        self.loosed.clear();
        if plays_on && self.world.battle_active() && world.tick() == self.world.tick() + 1 {
            // (a recording has no arrows in the air: the old moment lives through its tick once more)
            self.world.step();
            self.loosed = self.world.take_shots();
            let room = (crate::projectiles::CAPACITY * 7).min(self.loosed.len());
            self.projectiles.extend_from_slice(&self.loosed[..room]);
            let (tag, frame) = (self.my_tag(), self.world.take_last_battle_frame());
            if !frame.is_empty() {
                self.ended = vec![(tag, world.tick(), frame)];
            }
        }
        self.world = world;
        self.paths = None;
        self.revision += 1;
        if redraw_ground {
            self.ground_changed_everywhere();
        }
        Ok(())
    }

    pub(crate) fn toggle_replay_recording(&mut self) -> Result<String, String> {
        if !self.is_village() || self.replay_only {
            return Err("Open a playable village first.".into());
        }
        if let Some(recording) = self.replay_recording.take() {
            return recording.finish_at(&self.world, self.revision)
                .map(|path| format!("Replay saved to {}", path.display()));
        }
        let mut recording = crate::replay_viewer::Recording::start()?;
        recording.capture(&self.world, self.revision);
        self.replay_recording = Some(recording);
        Ok("Recording the village. Choose Stop recording to save the replay.".into())
    }

    pub(crate) fn apply_decree(
        &mut self,
        decree: crate::construction::realm_guide::Decree,
    ) -> &'static str {
        use crate::construction::realm_guide::Decree;
        if self.journal.is_some() {
            let order = match decree {
                Decree::Demesne(step) => json!({"op":"realm","kind":6,"idx":step}),
                Decree::Dues(mask) => json!({"op":"realm","kind":7,"idx":self.world.manor_flat()[4] ^ i32::from(mask)}),
                Decree::Harvest => json!({"op":"realm","kind":8,"idx":1}),
                Decree::Manumission => json!({"op":"realm","kind":9,"idx":0}),
                Decree::Licence => json!({"op":"crown","kind":2}),
                Decree::Truce => {
                    json!({"op":"bishop","kind":u8::from(self.world.bishop_flat()[1] == 0)})
                }
            };
            self.record(order);
        }
        let result = decree.apply(&mut self.world);
        self.revision += 1;
        result
    }

    pub(crate) fn bishop_act(&mut self, action: u8) -> &'static str {
        if self.world.bishop_act(action) {
            self.record(json!({"op":"bishop","kind":action}));
            self.revision += 1;
            "The bishop acknowledged your decision"
        } else {
            "The bishop refuses. Check your standing and the cost of penance."
        }
    }

    pub(crate) fn fief_act(&mut self, action: u8, site: u32) -> &'static str {
        if self.world.fief_act(action, site) {
            self.record(json!({"op":"fief","kind":action,"idx":site}));
            self.revision += 1;
            match action {
                1 => "Manor House founded",
                2 => "Tower House founded",
                _ => "The knight and retainers joined your army",
            }
        } else {
            "The holding cannot be changed. Check your supplies and whether a battle is active."
        }
    }

    pub(crate) fn send_tribute(&mut self) -> &'static str {
        const GOLD: u8 = 8;
        let outstanding = self.world.tribute_cost();
        if outstanding.is_empty() {
            return "No tribute remains to dispatch";
        }
        let mut sent = false;
        for line in outstanding.chunks_exact(2) {
            let resource = line[0] as u8;
            let amount = line[1].min(500);
            if self.world.crown_trade(resource, amount, GOLD, 0, 0) == 0 {
                self.record(json!({"op":"crown","kind":1,"idx":resource,"x":amount,"y":GOLD,"rot":0,"ax":0}));
                sent = true;
            }
        }
        if sent {
            self.revision += 1;
            "Tribute carts set out for the Crown"
        } else {
            "The stores or carts cannot cover the tribute yet"
        }
    }

    pub(crate) fn answer_choice(&mut self, kind: u8, option: u8) -> &'static str {
        if self.world.choice_flat().first().copied() != Some(i32::from(kind)) {
            return "This decision is no longer available";
        }
        match self.world.choose(option) {
            0 => {
                self.revision += 1;
                self.record(json!({"op":"choose","kind":option}));
                "Decision recorded"
            }
            -6 => "Insufficient resources or troops at home",
            -8 => "The woodpile is already full",
            _ => "This option is unavailable",
        }
    }

    pub(crate) fn apply_army_order(
        &mut self,
        order: ArmyAction,
        selected: Option<u32>,
    ) -> (&'static str, Option<u32>) {
        self.install_navigation();
        let current_army = if matches!(
            order,
            ArmyAction::March(_)
                | ArmyAction::Recall
                | ArmyAction::Halt
                | ArmyAction::Patrol
                | ArmyAction::Split
                | ArmyAction::SplitPace
                | ArmyAction::SplitOff(_)
                | ArmyAction::Merge
        ) {
            selected.filter(|id| {
                self.world
                    .det_flat()
                    .chunks_exact(17)
                    .zip(self.world.det_ally_flat())
                    .any(|(army, ally)| ally == 0 && army[0] as u32 == *id)
            })
        } else {
            None
        };
        if self.journal.is_some() {
            let recorded = match (order, current_army) {
                (ArmyAction::Train(kind), _) => Some(json!({"op":"train","kind":kind,"x":1})),
                (ArmyAction::Cancel(kind), _) => Some(json!({"op":"untrain","kind":kind,"x":1})),
                (ArmyAction::Form, _) => Some(json!({"op":"form","units":self.world.army()})),
                (ArmyAction::Muster(counts), _) => {
                    let n = self.world.army().len().min(8);
                    Some(json!({"op":"form","units":counts[..n].to_vec()}))
                }
                (ArmyAction::Study(id), _) => Some(json!({"op":"research","kind":id})),
                (ArmyAction::Bridges, _) => Some(
                    json!({"op":"armybridge","kind":u8::from(!self.world.army_bridge_shortcuts())}),
                ),
                // (a march on a wild place is recorded by `send_to_place`, to the place's edge)
                (ArmyAction::March(at), Some(id)) if wild_place_near(&self.world, at).is_none() => {
                    Some(json!({"op":"march","idx":id,"x":at.x,"y":at.y}))
                }
                (ArmyAction::Recall, Some(id)) => Some(json!({"op":"recall","idx":id})),
                (ArmyAction::Halt, Some(id)) => Some(json!({"op":"halt","idx":id})),
                _ => None,
            };
            if let Some(recorded) = recorded {
                self.record(recorded);
            }
        }
        let mut formed = None;
        let result = match order {
            ArmyAction::Train(kind) => match self.world.train(kind, 1) {
                0 => "Recruit queued",
                -6 => "Insufficient resources",
                -11 => "Build a barracks first",
                -12 => "Upgrade your barracks first",
                -13 => "Not enough available recruits",
                _ => "Training unavailable",
            },
            ArmyAction::Cancel(kind) => {
                if self.world.train_cancel(kind, 1) == 0 {
                    "Recruit removed from queue"
                } else {
                    "No recruit of that type to cancel"
                }
            }
            ArmyAction::Form => {
                let id = self.world.det_form(&self.world.army());
                if id == 0 {
                    "No army could be formed from the standing troops"
                } else {
                    formed = Some(id);
                    "Army formed"
                }
            }
            ArmyAction::March(at) => {
                let Some(id) = current_army else {
                    return ("Select an army first", None);
                };
                self.forget_errands(id);
                if let Some(place) = wild_place_near(&self.world, at) {
                    return (self.send_to_place(id, place), None);
                }
                match self.world.det_march(id, at.x, at.y, false, 0.0, 0.0) {
                    0 => "Army marching",
                    -3 => "Siege engines need infantry to clear a way",
                    -5 => "The water is too wide to cross",
                    _ => "No route to that point",
                }
            }
            ArmyAction::Recall => {
                let Some(id) = current_army else {
                    return ("Select an army first", None);
                };
                self.forget_errands(id);
                if self.world.det_recall(id) == 0 {
                    "Army recalled"
                } else {
                    "The army cannot return now"
                }
            }
            ArmyAction::Halt => {
                let Some(id) = current_army else {
                    return ("Select an army first", None);
                };
                self.forget_errands(id);
                self.world.det_halt(id);
                "Halt order issued"
            }
            ArmyAction::Patrol => {
                let Some(id) = current_army else {
                    return ("Select an army first", None);
                };
                self.patrol(id)
            }
            ArmyAction::Muster(counts) => {
                let n = self.world.army().len().min(8);
                if counts[..n].iter().all(|&c| c == 0) {
                    return ("Choose how many soldiers to muster", None);
                }
                let id = self.world.det_form(&counts[..n]);
                if id == 0 {
                    "No army could be formed from those troops"
                } else {
                    formed = Some(id);
                    "Army formed"
                }
            }
            ArmyAction::Study(id) => match self.world.military_research(id) {
                0 => "Study complete",
                -1 => "Already studied",
                -3 => "Study what it needs first",
                -6 => "Insufficient resources",
                -35 => "Build a Library good enough first",
                _ => "This cannot be studied now",
            },
            ArmyAction::Gear(kind) => self.build_gear(kind),
            ArmyAction::GearAlong => self.turn_gear(),
            ArmyAction::Watch(fight) => self.watch_fight(fight),
            ArmyAction::Bridges => {
                let on = !self.world.army_bridge_shortcuts();
                self.world.army_set_bridge_shortcuts(on);
                if on {
                    "Armies may build bridges to shorten their way"
                } else {
                    "Armies build only where there is no other way"
                }
            }
            ArmyAction::Split | ArmyAction::SplitPace => {
                let Some(id) = current_army else {
                    return ("Select an army first", None);
                };
                self.split_army(id, matches!(order, ArmyAction::SplitPace))
            }
            ArmyAction::SplitOff(take) => {
                let Some(id) = current_army else {
                    return ("Select an army first", None);
                };
                if take.iter().all(|&n| n == 0) {
                    return ("Choose how many soldiers to split off", None);
                }
                if self.world.det_split(id, &take) == 0 {
                    "This army cannot be split like that."
                } else {
                    self.record(json!({"op":"split","idx":id,"units":take}));
                    "The army split in two. Select either half and give it its own orders."
                }
            }
            ArmyAction::Merge => {
                let Some(id) = current_army else {
                    return ("Select an army first", None);
                };
                self.forget_errands(id);
                self.merge_army(id)
            }
            ArmyAction::Select
            | ArmyAction::Pick(_)
            | ArmyAction::MusterStep(..)
            | ArmyAction::SplitStep(..) => {
                return ("", None);
            }
        };
        self.revision += 1;
        (result, formed)
    }

    /// How many villages of computer lords have fallen in this game.
    pub(crate) fn neighbours_fallen(&self) -> u32 {
        self.campaign.as_ref().map_or(0, crate::campaign::Campaign::fallen)
    }

    /// The other villages of this world: of computer lords in a game alone, of the other players in a room.
    pub(crate) fn rivals(&self) -> &[crate::campaign::Rival] {
        self.campaign.as_ref().map_or(&[], |c| c.rivals.as_slice())
    }

    pub(crate) fn royal_city(&self) -> Option<&World> {
        self.campaign.as_ref().map(|campaign| &campaign.royal.world)
    }

    pub(crate) fn holy_city(&self) -> Option<&World> {
        self.campaign.as_ref().map(|campaign| &campaign.holy)
    }

    pub(crate) fn harbour_city(&self) -> Option<&World> {
        self.campaign.as_ref().map(|campaign| &campaign.harbour)
    }

    /// The den of the thieves' guild.
    pub(crate) fn thieves_den(&self) -> Option<&World> {
        self.campaign.as_ref().map(|campaign| &campaign.den)
    }

    /// The fortress of the free companies.
    pub(crate) fn fortress(&self) -> Option<&World> {
        self.campaign.as_ref().map(|campaign| &campaign.fort)
    }

    /// This player's tag among the villages (treaties and journeys name villages by it).
    pub(crate) fn my_tag(&self) -> i32 {
        self.campaign.as_ref().map_or_else(crate::campaign::Campaign::local_tag, crate::campaign::Campaign::my_tag)
    }

    /// The neighbours, when this village is one of a room.
    pub(crate) fn room(&self) -> Option<&crate::campaign::Campaign> {
        self.campaign.as_ref().filter(|campaign| campaign.room().is_some())
    }

    /// Does something with the players of the room; what it tells goes to the player as news.
    pub(crate) fn in_room<T>(
        &mut self,
        act: impl FnOnce(&mut crate::campaign::Campaign, &mut World, crate::campaign::Say) -> T,
    ) -> Option<T> {
        let campaign = self.campaign.as_mut().filter(|campaign| campaign.room().is_some())?;
        let tick = self.world.tick();
        let told = self.notes.len();
        let notes = &mut self.notes;
        let result = act(campaign, &mut self.world, &mut |text, tone| notes.push((text, tone, tick, false)));
        if self.notes.len() != told {
            self.revision += 1;
        }
        Some(result)
    }

    /// Something of the world changed from outside: what shows it looks again.
    pub(crate) fn touch(&mut self) {
        self.revision += 1;
    }

    /// The letters for the other players, `all` of them or only those with news.
    pub(crate) fn letters(&mut self, all: bool) -> Vec<(String, crate::peers::Letter)> {
        self.campaign.as_mut().map(|campaign| campaign.letters(all)).unwrap_or_default()
    }

    /// What another player asks: a number, a title and the question.
    pub(crate) fn question(&self) -> Option<(u32, String, String)> {
        self.room().and_then(|room| room.question()).or_else(|| {
            let goods = self.crown_help()?;
            let body = format!(
                "Your stores are running low, and the crown does not let a new village go under. It offers {goods}, and asks nothing for it."
            );
            Some((CROWN_LETTER, "The benevolence of the crown".into(), body))
        })
    }

    /// What the crown would send for nothing: a village on its first day that runs out of something.
    pub(crate) fn crown_help(&self) -> Option<String> {
        if !self.is_village() || self.is_replay() || !self.discovery.may_be_helped() || self.world.tick() < self.no_help_until {
            return None;
        }
        Some(goods_in_words(&self.world.crown_help_due())).filter(|words| !words.is_empty())
    }

    /// Takes the crown's gift, or lets it wait.
    pub(crate) fn answer_crown(&mut self, yes: bool) {
        if !yes {
            self.no_help_until = self.world.tick() + game_core::DAY / 6;
            return;
        }
        let goods = goods_in_words(&self.world.crown_help());
        if goods.is_empty() {
            return;
        }
        self.discovery.helped();
        self.revision += 1;
        self.record(json!({"op":"crown","kind":7}));
        self.tell(format!("A cart of the crown brought {goods}."), crate::news::Tone::Good);
    }

    /// How many hours of the village's day whoever asks still waits for the answer.
    pub(crate) fn question_waits(&self) -> u64 {
        // (the crown's help is for the first day)
        let until = self.room().and_then(|room| room.question_until()).unwrap_or(game_core::DAY);
        (until.saturating_sub(self.world.tick()) * 24).div_ceil(game_core::DAY)
    }

    pub(crate) fn answer(&mut self, number: u32, yes: bool) {
        if number == CROWN_LETTER {
            return self.answer_crown(yes);
        }
        self.in_room(|room, village, say| room.answer(village, number, yes, say));
        self.revision += 1;
    }

    /// Whether another player's soldiers are fighting here.
    pub(crate) fn clash(&self) -> bool {
        self.room().is_some_and(|room| room.clash(&self.world))
    }

    /// The names of the other cities of this world.
    pub(crate) fn neighbour_names(&self) -> Vec<String> {
        self.rivals().iter().map(|rival| rival.name.to_string()).collect()
    }

    pub(crate) fn neighbours(&self) -> Vec<crate::campaign::NeighbourView> {
        self.campaign
            .as_ref()
            .map(|campaign| campaign.views(&self.world))
            .unwrap_or_default()
    }

    /// Sends an envoy, an offer or a caravan to a computer neighbour.
    pub(crate) fn send_errand(
        &mut self,
        index: usize,
        errand: crate::campaign::Errand,
    ) -> Result<String, String> {
        let Some(campaign) = &mut self.campaign else {
            return Err("There are no neighbours in this game.".into());
        };
        if index >= campaign.rivals.len() {
            return Err("Choose a neighbour first.".into());
        }
        let result = campaign.send(&mut self.world, index, errand);
        self.revision += 1;
        result
    }

    /// The feudal standing with a neighbour and the letters the player can send.
    pub(crate) fn feudal(
        &self,
        index: usize,
    ) -> Option<(String, Vec<crate::campaign::FeudalAction>)> {
        let campaign = self.campaign.as_ref()?;
        (index < campaign.rivals.len()).then(|| campaign.feudal(&self.world, index))
    }

    /// Performs a feudal action with a computer neighbour.
    pub(crate) fn feudal_order(
        &mut self,
        index: usize,
        order: crate::campaign::FeudalOrder,
    ) -> Result<String, String> {
        let Some(campaign) = &mut self.campaign else {
            return Err("There are no neighbours in this game.".into());
        };
        if index >= campaign.rivals.len() {
            return Err("Choose a neighbour first.".into());
        }
        let result = match order {
            crate::campaign::FeudalOrder::Letter(kind, arg) => {
                campaign.send_letter(&mut self.world, index, kind, arg)
            }
            crate::campaign::FeudalOrder::MusterService => campaign.muster_service(&mut self.world, index),
            crate::campaign::FeudalOrder::OrderPeace(other) => campaign.arbitrate(&mut self.world, index, other),
        };
        self.revision += 1;
        result
    }

    /// The war with the Crown for the Siege chapter, and whether the captive king waits for a choice.
    pub(crate) fn siege(&self) -> Option<(String, bool)> {
        let campaign = self.campaign.as_ref()?;
        Some((
            campaign.royal.summary(&self.world),
            campaign.royal.awaiting_choice(&self.world),
        ))
    }

    /// The selected army marches on the royal city; the first press warns of rebellion.
    pub(crate) fn march_on_crown(
        &mut self,
        army: Option<u32>,
        confirmed: bool,
    ) -> Result<String, String> {
        self.install_navigation();
        let Some(campaign) = &mut self.campaign else {
            return Err("The royal city is not part of this game.".into());
        };
        let Some(army) = army.filter(|id| {
            self.world
                .det_flat()
                .chunks_exact(17)
                .zip(self.world.det_ally_flat())
                .any(|(a, ally)| ally == 0 && a[0] as u32 == *id)
        }) else {
            return Err("Form and select an army in the Military pane first.".into());
        };
        if self.world.fair_peace() {
            return Err(crate::campaign::fair::peace_words(&self.world));
        }
        let result = campaign.royal.march(&mut self.world, army, confirmed);
        self.revision += 1;
        result
    }

    /// The keep fell: a ransom, or the crown.
    pub(crate) fn choose_siege_outcome(
        &mut self,
        outcome: crate::royal_siege::Outcome,
    ) -> Result<String, String> {
        let Some(campaign) = &mut self.campaign else {
            return Err("The royal city is not part of this game.".into());
        };
        let tick = self.world.tick();
        let notes = &mut self.notes;
        let result = campaign
            .royal
            .choose(&mut self.world, outcome, &mut |text, tone| {
                notes.push((text, tone, tick, false))
            });
        self.revision += 1;
        result
    }

    /// Pays off the Crown's punitive army.
    pub(crate) fn turn_back_punitive(&mut self) -> Result<String, String> {
        let result = crate::royal_siege::turn_back(&mut self.world);
        self.revision += 1;
        result
    }

    /// Marches a field army on a computer neighbour you are at war with.
    /// Marches the armies on a neighbour we are at war with, or (`help`) to an ally.
    pub(crate) fn march_on_neighbour(
        &mut self,
        armies: &[u32],
        index: usize,
        help: bool,
    ) -> Result<String, String> {
        self.install_navigation();
        let Some(campaign) = &mut self.campaign else {
            return Err("There are no neighbours in this game.".into());
        };
        if index >= campaign.rivals.len() {
            return Err("Choose a neighbour first.".into());
        }
        let ours: Vec<u32> = self
            .world
            .det_flat()
            .chunks_exact(17)
            .zip(self.world.det_ally_flat())
            .filter_map(|(army, ally)| (ally == 0).then_some(army[0] as u32))
            .collect();
        let mut result =
            Err("Form and select an army in the Military pane first.".to_string());
        let mut sent = 0;
        for &army in armies.iter().filter(|army| ours.contains(army)) {
            let order = if help {
                campaign.assist(&mut self.world, army, index)
            } else {
                campaign.attack(&mut self.world, army, index)
            };
            sent += usize::from(order.is_ok());
            if order.is_ok() || result.is_err() {
                result = order;
            }
        }
        if sent > 1 {
            let name = campaign.rivals[index].name;
            result = Ok(if help {
                format!("{sent} armies set out to help {name}.")
            } else {
                format!("{sent} armies set out for {name}. They attack when they arrive.")
            });
        }
        self.revision += 1;
        result
    }

    pub(crate) fn is_ally(&self, index: usize) -> bool {
        self.campaign.as_ref().is_some_and(|campaign| {
            index < campaign.rivals.len() && campaign.is_ally(&self.world, index)
        })
    }

    /// Sends an ally's soldiers home, or (`ours`) calls ours home from the ally.
    pub(crate) fn part_with_guests(&mut self, index: usize, ours: bool) -> Result<String, String> {
        let Some(campaign) = &mut self.campaign else {
            return Err("There are no neighbours in this game.".into());
        };
        if index >= campaign.rivals.len() {
            return Err("Choose a neighbour first.".into());
        }
        let result = if ours {
            campaign.recall_aid(&mut self.world, index)
        } else {
            campaign.send_guests_home(&mut self.world, index)
        };
        self.revision += 1;
        result
    }

    pub(crate) fn is_running(&self) -> bool {
        self.running
    }

    /// Pauses or resumes at the speed chosen before.
    pub(crate) fn set_running(&mut self, running: bool) {
        self.running = running;
    }

    pub(crate) fn set_speed(&mut self, multiplier: u8, clock: &mut Time<Fixed>) {
        self.running = multiplier > 0;
        if self.running {
            clock.set_timestep_hz(TICKS_PER_SECOND * f64::from(multiplier));
            self.asked_speed = Some(multiplier);
        }
    }

    pub(crate) fn take_asked_speed(&mut self) -> Option<u8> {
        self.asked_speed.take()
    }

    pub(crate) fn is_village(&self) -> bool {
        matches!(self.kind, WorldKind::Village)
    }

    pub(crate) fn command_battle(&mut self, group: u8, mode: u8, at: Vec2) -> bool {
        let tag = if self.is_village() {
            0
        } else {
            self.world.battle_tag()
        };
        if !self.world.battle_order(tag, group, mode, at.x, at.y) {
            return false;
        }
        if self.journal.is_some() {
            self.record(
                json!({"op":"battleorder","idx":group,"kind":mode,"x":at.x,"y":at.y,"tag":tag}),
            );
        }
        self.revision += 1;
        true
    }

    /// Orders for companies (main.ts `sendCoOrders`): applied to our copy of the battle and, in
    /// our own village, written into its history.
    pub(crate) fn order_companies(&mut self, orders: &[crate::companies::CoOrder]) -> bool {
        let tag = if self.is_village() {
            0
        } else {
            self.world.battle_tag()
        };
        let mut any = false;
        for o in orders {
            let files = o.files.min(30) as u8;
            if self
                .world
                .co_order(tag, o.id, o.mode, o.at.x, o.at.y, o.angle, files, o.flags)
            {
                any = true;
                if self.journal.is_some() {
                    let rot = u16::from(files) | (u16::from(o.flags) << 8);
                    self.record(json!({"op":"coorder","tag":tag,"idx":o.id,"kind":o.mode,"x":o.at.x,"y":o.at.y,"angle":o.angle,"rot":rot}));
                }
            }
        }
        if any {
            self.revision += 1;
        }
        any
    }

    pub(crate) fn record_to(&mut self, journal: Journal) {
        self.journal = Some(journal);
    }

    /// Whether this is the player's own saved village (`--play`), which the game menu may archive and start again.
    pub(crate) fn is_campaign(&self) -> bool {
        self.save_at_exit && self.save.is_some()
    }

    /// Whether Escape has something to cancel here: a building tool, a brush or a selection.
    pub(crate) fn has_tool(&self) -> bool {
        self.is_placing() || self.selected.is_some() || self.ruin.is_some() || self.place.is_some()
    }

    pub(crate) fn is_placing(&self) -> bool {
        self.build.is_some()
            || self.brush.is_some()
            || self.rally_pick.is_some()
            || self.zone_pick.is_some()
            || self.wall_brush.is_some()
    }

    pub(crate) fn clear_building_selection(&mut self) {
        self.selected = None;
        self.ruin = None;
        self.place = None;
        self.building_notice = "";
    }

    /// Saves the village now. False when it has no save file.
    pub(crate) fn save_now(&mut self) -> bool {
        if self.save.is_none() {
            return false;
        }
        self.save();
        true
    }

    /// Clear the trees and groves round the hall (a start panel's open ground).
    pub(crate) fn clear_for_preview(&mut self, radius: i32) {
        self.world.demo(0, radius, 0, 0);
        self.ground_changed_everywhere();
        self.revision += 1;
    }

    /// The answer to something the player just did: a slip on the screen, and a line in the chronicle.
    pub(crate) fn tell(&mut self, text: String, tone: crate::news::Tone) {
        self.notes.push((text, tone, self.world.tick(), true));
    }

    /// Something that happened by itself: it waits behind the bell.
    pub(crate) fn report(&mut self, text: String, tone: crate::news::Tone) {
        self.notes.push((text, tone, self.world.tick(), false));
    }

    /// Why the village cannot start again now (restart.ts `restartBlocker`), if it cannot.
    pub(crate) fn restart_blocker(&self) -> Option<&'static str> {
        if self.world.battle_active() {
            Some(
                "A battle is going on. Win it or lose it first: a village cannot start again in the middle of a fight.",
            )
        } else if !self.world.det_flat().is_empty() || self.world.away().iter().any(|&n| n > 0) {
            Some("Your armies are out of the village. Bring them home (or let them return) first.")
        } else {
            None
        }
    }

    /// What the restart dialog says is lost (restart.ts `lossLines`).
    pub(crate) fn restart_losses(&self) -> Vec<String> {
        let w = &self.world;
        let soldiers: u32 = w.army().iter().sum();
        let days = w.tick() / game_core::DAY + 1;
        vec![
            format!("Every building ({}), road, wall and field.", w.building_count()),
            "All changes to the land: raised, lowered and levelled ground, ditches, moats and the felled trees.".into(),
            "Every resource in store, and the market stock.".into(),
            format!(
                "Your people ({}), your soldiers{}, your armies and your lord.",
                w.population(),
                if soldiers > 0 { format!(" ({soldiers})") } else { String::new() }
            ),
            "Treaties, marriages and what other villages think of you; caravans and envoys on the road.".into(),
            "The ore, stone and clay deposits: they come back at their first size.".into(),
            format!("The calendar: all {days} days of this village start again from day 1."),
        ]
    }

    /// Where the village pulled down by the last restart is kept (one life).
    fn restart_archive(&self) -> Option<PathBuf> {
        let save = self.save.as_ref()?;
        let mut name = save.as_os_str().to_owned();
        name.push(".restart-archive");
        Some(PathBuf::from(name))
    }

    /// The day count and buildings of the village kept by the last restart, if there is one.
    pub(crate) fn restart_archive_facts(&self) -> Option<(u64, u32)> {
        let path = self.restart_archive()?;
        let (world, _) = crate::storage::load_checkpoint(&path).ok()?;
        Some((world.tick() / game_core::DAY + 1, world.building_count()))
    }

    /// Start the village again from nothing on the same ground (`World::restart`), keeping a
    /// copy of the old one beside the save so it can be brought back once.
    pub(crate) fn restart_village(&mut self) -> Result<(), String> {
        if let Some(why) = self.restart_blocker() {
            return Err(why.into());
        }
        if let Some(path) = self.restart_archive() {
            crate::storage::replace_snapshot(&path, &self.world.snapshot()).map_err(|error| {
                format!("The old village could not be kept ({error}), so nothing was changed.")
            })?;
            self.discovery.copy_beside(&path);
            self.register.copy_beside(&path);
        }
        if self.journal.take().is_some() {
            warn!("Stopped recording native orders: the village started again");
        }
        self.world.restart();
        self.discovery.begin_again(&self.world, None);
        self.register.begin_again(&self.world, None);
        self.no_help_until = 0;
        // (the end of the old village had stopped the time)
        self.running = true;
        self.after_replacing_village();
        self.notes.push((
            "Your village was pulled down. A new one begins on the same ground.".into(),
            crate::news::Tone::Good,
            0,
            true,
        ));
        Ok(())
    }

    /// Bring back the village the last restart kept; the village there is now is lost.
    pub(crate) fn restore_restart_archive(&mut self) -> Result<(), String> {
        if let Some(why) = self.restart_blocker() {
            return Err(why.into());
        }
        let path = self
            .restart_archive()
            .ok_or("There is no archived village to bring back.")?;
        let (world, _) = crate::storage::load_checkpoint(&path)?;
        if (world.origin_x(), world.origin_y()) != (self.world.origin_x(), self.world.origin_y()) {
            return Err("The archived village stood somewhere else on the map and cannot be brought back here.".into());
        }
        if self.journal.take().is_some() {
            warn!("Stopped recording native orders: the old village was brought back");
        }
        self.world = world;
        self.paths = None;
        self.discovery.begin_again(&self.world, Some(&path));
        self.register.begin_again(&self.world, Some(&path));
        let _ = std::fs::remove_file(crate::discovery::path_beside(&path));
        let _ = std::fs::remove_file(crate::register::path_beside(&path));
        let _ = std::fs::remove_file(&path);
        self.after_replacing_village();
        self.notes.push((
            "Your old village is back.".into(),
            crate::news::Tone::Good,
            self.world.tick(),
            true,
        ));
        Ok(())
    }

    /// Put everything shown back in step with a village replaced from the inside.
    fn after_replacing_village(&mut self) {
        self.build = None;
        self.brush = None;
        self.selected = None;
        self.ruin = None;
        self.place = None;
        self.projectiles.clear();
        self.events.clear();
        self.notes.clear();
        self.new_chronicle = true;
        self.ground_changed_everywhere();
        self.in_room(|room, village, _| room.new_life(village));
        self.revision += 1;
        self.save();
    }

    /// Where a village founded on the title screen is kept from now on.
    pub(crate) fn keep_at(&mut self, path: PathBuf) {
        self.discovery.keep_at(&path);
        self.register.keep_at(&path);
        self.save = Some(path);
    }

    pub(crate) fn save_on_close(&mut self) {
        self.save_at_exit = true;
    }

    /// Orders the core does not keep (the wild places armies are bound for, and the armies they are to join) go beside
    /// the save: without them a reload left the army standing where it stopped.
    fn save_orders(&self) {
        let Some(path) = self.save.as_deref() else {
            return;
        };
        let places = |bytes: &mut Vec<u8>, list: &[(u32, Vec2)]| {
            bytes.extend((list.len() as u32).to_le_bytes());
            for (army, place) in list {
                bytes.extend(army.to_le_bytes());
                bytes.extend(place.x.to_le_bytes());
                bytes.extend(place.y.to_le_bytes());
            }
        };
        let mut bytes = Vec::with_capacity(12 + self.visits.len() * 12);
        places(&mut bytes, &self.visits);
        bytes.extend((self.join_ups.len() as u32).to_le_bytes());
        for &(army, to, tries) in &self.join_ups {
            bytes.extend([army, to, tries.into()].into_iter().flat_map(u32::to_le_bytes));
        }
        places(&mut bytes, &self.patrols.iter().map(|patrol| (patrol.army, patrol.to)).collect::<Vec<_>>());
        if let Err(error) = crate::storage::replace_snapshot(&orders_path(path), &bytes) {
            error!("Could not save the armies' orders: {error}");
        }
    }

    /// Sends an army into a wild place (main.ts `sendToPlace`): at once when it stands beside it, otherwise
    /// it marches to the place's edge and goes in when it stops there (`check_visits`).
    fn send_to_place(&mut self, id: u32, place: WildPlace) -> &'static str {
        self.forget_errands(id);
        if place.done && place.kind == crate::territories::KIND {
            // (to hold a revolt down, or to stand guard)
            let to = place.at + Vec2::new(8.0, 0.0);
            return if self.world.det_march(id, to.x, to.y, false, 0.0, 0.0) == 0 {
                self.record(json!({"op":"march","idx":id,"x":to.x,"y":to.y}));
                "The army marches to the boundary stone"
            } else {
                "No route to that place"
            };
        }
        if place.done {
            return if place.kind == 5 {
                "You already hold this mineshaft"
            } else {
                "This place has already been used"
            };
        }
        let Some(army) = army_position(&self.world, id) else {
            return "Select an army first";
        };
        if place.kind == crate::territories::KIND
            && let Some(marker) = crate::territories::place(&self.world, place.at, 1.0)
            && let Err(text) = self.may_claim(marker.index as usize, id)
        {
            self.tell(text, crate::news::Tone::Bad);
            return "";
        }
        if army.distance(place.at) < VISIT_REACH {
            self.go_in(id, place.at);
            return "";
        }
        let side = (army - place.at).normalize_or(Vec2::X);
        let edge = place.at + side * 11.0;
        self.record(json!({"op":"march","idx":id,"x":edge.x,"y":edge.y}));
        match self.world.det_march(id, edge.x, edge.y, false, 0.0, 0.0) {
            0 => {
                self.visits.push((id, place.at));
                match place.kind {
                    0 => "The army marches on the abbey and will go in when it arrives",
                    1 => "The army marches on the ruined castle and will go in when it arrives",
                    2 => "The army marches on the bandit camp and will go in when it arrives",
                    3 => "The army marches on the lair and will go in when it arrives",
                    4 => {
                        "The army marches on the Plague Doctor's camp and will go in when it arrives"
                    }
                    7 => "The army marches to the boundary stone and will claim the territory when it arrives",
                    _ => "The army marches on the mineshaft and will go in when it arrives",
                }
            }
            -5 => "The water is too wide to cross",
            _ => "No route to that place",
        }
    }

    /// An army's soldiers by kind: spearmen, archers, swordsmen, knights, catapults, rams.
    pub(crate) fn army_units(&self, id: u32) -> Option<[u32; 6]> {
        let armies = self.world.det_flat();
        let army = armies.chunks_exact(17).find(|army| army[0] as u32 == id)?;
        Some([
            army[3] as u32,
            army[4] as u32,
            army[5] as u32,
            army[6] as u32,
            army[7] as u32,
            army[16] as u32,
        ])
    }

    /// Where an army stands and what it is doing (det_flat's x, y and state).
    fn army_at(&self, id: u32) -> Option<(Vec2, u8)> {
        let armies = self.world.det_flat();
        let army = armies.chunks_exact(17).find(|army| army[0] as u32 == id)?;
        Some((Vec2::new(army[1], army[2]), army[8] as u8))
    }

    /// Splits an army in two halves, or by pace (main.ts `detAction('split')` and `splitByPace`):
    /// the riders and the siege engines go on as armies of their own. Gives the new army.
    fn split_army(&mut self, id: u32, by_pace: bool) -> &'static str {
        let Some(units) = self.army_units(id) else {
            return "Select an army first";
        };
        let parts: Vec<[u32; 6]> = if by_pace {
            let parts = pace_parts(units);
            if parts.len() < 2 {
                return "Everybody in this army marches at the same pace.";
            }
            parts[1..].to_vec()
        } else {
            if units.iter().sum::<u32>() < 2 {
                return "This army is too small to split.";
            }
            vec![half_of(units)]
        };
        let mut made = false;
        for take in parts {
            let new = self.world.det_split(id, &take);
            if new == 0 {
                break;
            }
            self.record(json!({"op":"split","idx":id,"units":take}));
            made = true;
        }
        if !made {
            return "This army cannot be split like that.";
        }
        if by_pace {
            "Split by pace: the faster and slower parts now march on their own, at their own speed."
        } else {
            "The army split in two. Select either half and give it its own orders."
        }
    }

    /// The army joins the nearest other army of ours: at once when they stand together,
    /// otherwise it marches over and merges when it gets there (main.ts `joinArmy`).
    fn merge_army(&mut self, id: u32) -> &'static str {
        let Some((at, _)) = self.army_at(id) else {
            return "Select an army first";
        };
        let armies = self.world.det_flat();
        let allies = self.world.det_ally_flat();
        let best = armies
            .chunks_exact(17)
            .zip(allies)
            .filter(|(army, ally)| *ally == 0 && army[0] as u32 != id && army[8] as u8 != 8)
            .map(|(army, _)| (army[0] as u32, Vec2::new(army[1], army[2])))
            .min_by(|a, b| a.1.distance(at).total_cmp(&b.1.distance(at)));
        let Some((to, there)) = best else {
            return "There is no other army to merge with.";
        };
        self.join_ups.retain(|&(army, ..)| army != id && army != to);
        if there.distance(at) <= MERGE_REACH && self.world.det_merge(to, id) {
            self.record(json!({"op":"merge","idx":to,"kind":id}));
            return "The armies joined.";
        }
        if self.world.det_march(id, there.x, there.y, false, 0.0, 0.0) == 0 {
            self.record(json!({"op":"march","idx":id,"x":there.x,"y":there.y}));
            self.join_ups.push((id, to, 0));
            "The army marches to join the other."
        } else {
            "No route to the other army."
        }
    }

    /// Armies sent to join another merge with it once they are there; one that arrives after the
    /// other moved on follows it, twice at most (main.ts `checkJoinUps`).
    fn check_join_ups(&mut self) {
        if self.join_ups.is_empty() {
            return;
        }
        let pending = std::mem::take(&mut self.join_ups);
        for (id, to, tries) in pending {
            let (Some((a, state)), Some((b, theirs))) = (self.army_at(id), self.army_at(to)) else {
                continue;
            };
            if state == 8 || theirs == 8 {
                continue;
            }
            if a.distance(b) <= MERGE_REACH {
                if self.world.det_merge(to, id) {
                    self.record(json!({"op":"merge","idx":to,"kind":id}));
                    self.report(
                        format!("Army {id} joined army {to}."),
                        crate::news::Tone::Good,
                    );
                }
            } else if matches!(state, 0 | 5 | 10) {
                if tries >= 2 || !matches!(theirs, 0 | 10) {
                    self.report(
                        format!("Army {id} could not catch up with army {to}."),
                        crate::news::Tone::Info,
                    );
                } else if self.world.det_march(id, b.x, b.y, false, 0.0, 0.0) == 0 {
                    self.record(json!({"op":"march","idx":id,"x":b.x,"y":b.y}));
                    self.join_ups.push((id, to, tries + 1));
                }
            } else {
                self.join_ups.push((id, to, tries));
            }
        }
    }

    /// Armies sent to a wild place go in once they have stopped beside it; one stopped elsewhere forgets the errand.
    fn check_visits(&mut self) {
        if self.visits.is_empty() {
            return;
        }
        let armies = self.world.det_flat();
        let mut arrived = Vec::new();
        self.visits.retain(|&(id, place)| {
            let Some(army) = armies.chunks_exact(17).find(|army| army[0] as u32 == id) else {
                return false;
            };
            let state = army[8] as u8;
            if state != 0 && state != 5 {
                return true; // still on the way
            }
            if Vec2::new(army[1], army[2]).distance(place) < VISIT_REACH {
                arrived.push((id, place, state == 5));
            }
            false
        });
        for (id, place, moving) in arrived {
            if moving {
                self.record(json!({"op":"halt","idx":id}));
                self.world.det_halt(id);
            }
            self.go_in(id, place);
        }
    }

    /// An army goes into the wild place at `at`, or claims the territory whose marker stands there.
    fn go_in(&mut self, id: u32, at: Vec2) {
        match crate::territories::place(&self.world, at, 1.0) {
            Some(marker) => self.claim_territory(id, marker.index as usize),
            None => self.visit(id),
        }
    }

    /// An army goes into the wild place beside it (main.ts `visitPlace`); what happens goes to the news.
    fn visit(&mut self, id: u32) {
        use crate::news::Tone;
        let code = self.world.visit_neutral(id);
        let (text, tone) = match code {
            -2 => (
                "There is no place here to enter. March the army right up to an abbey, a ruin, a camp or a lair.",
                Tone::Info,
            ),
            -3 => ("This place has already been used.", Tone::Info),
            -4 => ("A fight is already on: finish it first.", Tone::Info),
            -5 => (
                "An army needs at least 3 foot soldiers to leave a garrison at a mineshaft.",
                Tone::Info,
            ),
            -7 => (
                "Outlaws have sacked this abbey: the monks have nothing to give for now.",
                Tone::Info,
            ),
            ..0 => return,
            0 => ("The monks heal your sick.", Tone::Good),
            1 => ("The ruin gives up its hoard.", Tone::Good),
            2 => (
                "The bandit camp is cleared and its coin is yours (stronger camps and bigger villages pay more).",
                Tone::Good,
            ),
            3 => ("Your army falls on the lair: the battle is on.", Tone::Info),
            4 => (
                "Your army storms the Plague Doctor's camp: kill the doctor to end the plague.",
                Tone::Info,
            ),
            5 => (
                "The mineshaft is yours: a garrison stays to hold it and ore comes home every day.",
                Tone::Good,
            ),
            _ => (
                "The camp was too strong: half your army fell. Try again with more men.",
                Tone::Bad,
            ),
        };
        if code >= 0 {
            self.record(json!({"op":"visit","idx":id}));
            self.revision += 1;
            }
        self.report(text.into(), tone);
    }

    fn record(&mut self, order: Value) {
        if let Some(journal) = &mut self.journal
            && let Err(error) = journal.record(self.world.tick(), order)
        {
            self.journal = None;
            error!("Stopped recording native orders: {error}");
        }
    }

    pub(crate) fn choose_building(&mut self, kind: u8) {
        self.discovery.learn(kind);
        self.discovery.seen(kind);
        self.build = Some(BuildSelection {
            kind,
            rotation: 0,
            height: self.earthwork_height.filter(|_| crate::placement::is_earthwork(kind)),
        });
        self.zone_pick = None;
        self.brush = None;
        self.wall_brush = None;
        self.placement_result = None;
        self.selected = None;
        self.ruin = None;
        self.place = None;
        self.building_notice = "";
    }

    /// Takes a building in hand by its number key, if it is open; says what it waits for if not.
    pub(crate) fn choose_known(&mut self, kind: u8) {
        use crate::discovery::{Facts, missing, name_of, step_of};
        if self.discovery.knows(kind) {
            self.choose_building(kind);
        } else if let Some(step) = step_of(kind) {
            let why = missing(step, &Facts::of(&self.world));
            self.tell(format!("{} is not open yet. {why}.", name_of(kind)), crate::news::Tone::Info);
        }
    }

    pub(crate) fn wall_brush(&self) -> Option<crate::walls::WallBrush> {
        self.wall_brush
    }

    /// The buildings chosen together (Shift+click); empty when it is only one.
    pub(crate) fn group(&self) -> &[BuildingKey] {
        if self.group.len() >= 2 && self.selected == self.group.first().copied() {
            &self.group
        } else {
            &[]
        }
    }

    /// Where the buildings of the group are in `buildings_flat` (those still standing).
    pub(crate) fn group_indices(&self) -> Vec<u32> {
        let group = self.group();
        if group.is_empty() {
            return Vec::new();
        }
        self.world
            .buildings_flat()
            .chunks_exact(10)
            .enumerate()
            .filter(|(index, building)| {
                group.contains(&BuildingKey::at_index(&self.world, *index, building))
            })
            .map(|(index, _)| index as u32)
            .collect()
    }

    /// Chooses these buildings of `buildings_flat` together.
    pub(crate) fn choose_group(&mut self, indices: &[u32]) {
        let flat = self.world.buildings_flat();
        let keys: Vec<_> = indices
            .iter()
            .filter_map(|&index| {
                let building = flat.get(index as usize * 10..index as usize * 10 + 10)?;
                Some(BuildingKey::at_index(&self.world, index as usize, building))
            })
            .collect();
        self.selected = keys.first().copied();
        self.group = keys;
        self.ruin = None;
        self.place = None;
        self.building_notice = "";
    }

    /// The whole wall the selected piece belongs to.
    pub(crate) fn choose_wall_run(&mut self) {
        let Some((index, _)) = self.inspect_building() else {
            return;
        };
        let run: Vec<_> = crate::walls::connected_run(&self.world, index)
            .iter()
            .map(|piece| piece.b as u32)
            .collect();
        self.choose_group(&run);
    }

    /// Every building of the selected one's kind and tier.
    pub(crate) fn choose_alike(&mut self) {
        let Some((index, tier)) = self.inspect_building() else {
            return;
        };
        let alike = self.alike(index, tier);
        self.choose_group(&alike);
    }

    /// The building at `index` and the others of its kind and tier.
    pub(crate) fn alike(&self, index: u32, tier: u8) -> Vec<u32> {
        let flat = self.world.buildings_flat();
        let Some(kind) = flat.get(index as usize * 10).copied() else {
            return Vec::new();
        };
        std::iter::once(index)
            .chain(
                flat.chunks_exact(10)
                    .enumerate()
                    .filter(|(other, building)| {
                        *other as u32 != index && building[0] == kind && building[1] as u8 == tier
                    })
                    .map(|(other, _)| other as u32),
            )
            .collect()
    }

    /// Every finished building of a kind at one tier.
    pub(crate) fn of_tier(&self, kind: u8, tier: u8) -> Vec<u32> {
        self.world
            .buildings_flat()
            .chunks_exact(10)
            .enumerate()
            .filter(|(_, building)| building[0] as u8 == kind && building[1] as u8 == tier)
            .map(|(index, _)| index as u32)
            .filter(|&index| self.world.construction_status(index).is_empty())
            .collect()
    }

    /// Shift+click: takes the building there into the group or out of it. False when nothing
    /// stands there.
    pub(crate) fn toggle_in_group(&mut self, at: Vec2, ray: Ray3d, origin: Vec2) -> bool {
        let Some(key) = self.building_at(at, ray, origin) else {
            return false;
        };
        let mut keys = match self.group() {
            [] => self.selected.into_iter().collect(),
            group => group.to_vec(),
        };
        if let Some(place) = keys.iter().position(|other| *other == key) {
            keys.remove(place);
        } else {
            keys.push(key);
        }
        self.selected = keys.first().copied();
        self.group = keys;
        self.ruin = None;
        self.place = None;
        self.building_notice = "";
        true
    }

    /// What upgrading `ids` would do with the stores as they are.
    pub(crate) fn upgrade_plan(&self, ids: &[u32]) -> crate::upgrades::Plan {
        crate::upgrades::plan(
            ids,
            &self.world.buildings_flat(),
            &self.world.stocks(),
            game_core::max_tier,
            crate::upgrades::cost,
        )
    }

    pub(crate) fn raise_plan(&self, ids: &[u32]) -> crate::upgrades::Raise {
        crate::upgrades::raise(
            ids,
            &self.world.buildings_flat(),
            &self.world.stocks(),
            game_core::max_tier,
            crate::upgrades::cost,
        )
    }

    /// Upgrades as many of `ids` as the stores can pay for, and says what was done and what was
    /// left out (main.ts `multiUpgrade`).
    pub(crate) fn upgrade_many(&mut self, ids: &[u32]) {
        use crate::news::Tone;
        let plan = self.upgrade_plan(ids);
        let codes = self.upgrade_in_order(&plan.go);
        let count = |wanted: &[i32]| codes.iter().filter(|code| wanted.contains(code)).count();
        let done = count(&[0]);
        let (room, busy, needs) = (count(&[-3]), count(&[-104, -14]), count(&[-31]));
        let poor = plan.poor + codes.len() - done - room - busy - needs;
        let held_up = if self.world.battle_active() {
            "during the battle"
        } else {
            "on fire"
        };
        let left_out: Vec<String> = [
            (plan.full, "already at the top"),
            (room, "without room to grow"),
            (busy, held_up),
            (needs, "waiting for what the village still lacks"),
            (poor, "the stores cannot pay for"),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, why)| format!("{count} {why}"))
        .collect();
        let left_out = left_out.join(", ");
        let work = if self.world.construction_status(ids.first().copied().unwrap_or(0)).is_empty() {
            "upgraded"
        } else {
            "queued for the builders"
        };
        match (done, left_out.is_empty()) {
            (0, true) => self.tell("Nothing here can be upgraded.".into(), Tone::Bad),
            (0, false) => self.tell(format!("Nothing was upgraded: {left_out}."), Tone::Bad),
            (1, true) => self.tell(format!("1 building {work}."), Tone::Good),
            (_, true) => self.tell(format!("{done} buildings {work}."), Tone::Good),
            (_, false) => self.tell(
                format!("{done} of {} {work}. Left out: {left_out}.", ids.len()),
                Tone::Info,
            ),
        }
    }

    /// Raises the wall pieces of the group to stone, as far as the stores go.
    pub(crate) fn raise_group(&mut self) {
        use crate::news::Tone;
        let plan = self.raise_plan(&self.group_indices());
        // Round by round: a piece two tiers short comes twice, and the core upgrades in order.
        let done = self
            .upgrade_in_order(&plan.steps)
            .iter()
            .filter(|code| **code == 0)
            .count();
        if done > 0 {
            self.tell(
                format!("{} wall pieces raised.", plan.pieces.min(done)),
                Tone::Good,
            );
        } else {
            self.tell("The wall could not be raised.".into(), Tone::Bad);
        }
    }

    /// The stone wall pieces of the group that have no rampart yet.
    pub(crate) fn rampart_pieces(&self) -> Vec<u32> {
        let flat = self.world.buildings_flat();
        let options = self.world.options_flat();
        self.group_indices()
            .into_iter()
            .filter(|&index| {
                let row = &flat[index as usize * 10..];
                row[0] as u8 == 2
                    && row[1] >= 2.0
                    && options.get(index as usize).copied().unwrap_or(0) & (1 << RAMPART) == 0
            })
            .collect()
    }

    pub(crate) fn rampart_group(&mut self) {
        use crate::news::Tone;
        let mut done = 0;
        for index in self.rampart_pieces() {
            if self.world.set_option(index, RAMPART, true) == 0 {
                self.record(json!({"op":"option","idx":index,"kind":RAMPART,"x":1}));
                done += 1;
            }
        }
        if done > 0 {
            self.revision += 1;
            self.tell(format!("{done} wall pieces are a rampart now."), Tone::Good);
        } else {
            self.tell("Not enough resources.".into(), Tone::Bad);
        }
    }

    /// Upgrades these one after another (the roads are worked out once), writes the orders down
    /// and gives the core's answer for each.
    fn upgrade_in_order(&mut self, ids: &[u32]) -> Vec<i32> {
        if ids.is_empty() {
            return Vec::new();
        }
        let codes = self.world.upgrade_batch(ids);
        let flat = self.world.buildings_flat();
        let origin = Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32);
        for (&index, _) in ids.iter().zip(&codes).filter(|(_, code)| **code == 0) {
            self.record(json!({"op":"upgrade","idx":index}));
            let row = &flat[index as usize * 10..];
            self.changed_foundation(row[0] as u8, row[1] as u8, Vec2::new(row[2], row[3]) - origin);
        }
        if codes.contains(&0) {
            self.revision += 1;
        }
        codes
    }

    pub(crate) fn can_undo_wall_stroke(&self) -> bool {
        !self.wall_undo.is_empty()
    }

    pub(crate) fn choose_wall_brush(&mut self, brush: Option<crate::walls::WallBrush>) {
        self.wall_brush = brush;
        if brush.is_some() {
            self.build = None;
            self.brush = None;
            self.rally_pick = None;
            self.placement_result = None;
        }
    }

    pub(crate) fn upgrade_wall_run(&mut self, stone: bool) {
        let Some((index, _)) = self.inspect_building() else { return };
        let pieces = crate::walls::connected_run(&self.world, index);
        let mut done = 0;
        for round in 0..if stone { 2 } else { 1 } {
            for piece in &pieces {
                if (!stone || (piece.kind != 21 && piece.tier + round < 2))
                    && self.upgrade_wall_piece(piece.b as u32)
                {
                    done += 1;
                }
            }
        }
        self.building_notice = if done > 0 {
            "Connected fortifications upgraded"
        } else {
            "No upgrades were possible. Check the supplies and whether a battle is active."
        };
    }

    fn upgrade_wall_piece(&mut self, index: u32) -> bool {
        if self.world.upgrade(index) != 0 {
            return false;
        }
        self.record(json!({"op":"upgrade","idx":index}));
        self.revision += 1;
        true
    }

    /// A stroke of the wall brush begins.
    fn begin_wall_stroke(&mut self) {
        self.wall_undo.push(Vec::new());
        self.wall_done = 0;
        self.wall_why = None;
    }

    /// The stroke is over: says why it did nothing, when it did nothing.
    fn end_wall_stroke(&mut self) {
        const KEPT: usize = 20;
        if self.wall_undo.last().is_some_and(Vec::is_empty) {
            self.wall_undo.pop();
        }
        let extra = self.wall_undo.len().saturating_sub(KEPT);
        self.wall_undo.drain(..extra);
        let why = self.wall_why.take();
        if self.wall_done > 0 {
            self.ground_worked += 1;
        } else if let (Some(why), Some(brush)) = (why, self.wall_brush) {
            let name = crate::walls::BRUSHES
                .iter()
                .find(|entry| entry.0 == brush)
                .map_or("Brush", |entry| entry.1);
            self.refused += 1;
            self.tell(format!("{name}: {why}."), crate::news::Tone::Bad);
        }
        self.wall_done = 0;
    }

    fn paint_wall_segment(&mut self, start: Vec2, end: Vec2, visited: &mut Vec<usize>, remove: bool) {
        use crate::walls::WallBrush;
        let Some(brush) = self.wall_brush else { return };
        for piece in crate::walls::pieces_along(&self.world, start, end) {
            if visited.contains(&piece.b) {
                continue;
            }
            visited.push(piece.b);
            if let Some(why) = crate::wall_hover::refusal(&self.world, brush, piece, remove) {
                self.wall_why = Some(why);
                continue;
            }
            let index = piece.b as u32;
            let (order, change) = match brush {
                WallBrush::Stone => {
                    for _ in piece.tier..2 {
                        if !self.upgrade_wall_piece(index) {
                            self.wall_why = Some("cannot be upgraded now".into());
                            break;
                        }
                        self.wall_done += 1;
                    }
                    continue;
                }
                WallBrush::Option(bit) => {
                    let on = !remove;
                    let code = self.world.set_option(index, bit, on);
                    if code != 0 {
                        self.wall_why = crate::wall_hover::blocker_words(code).map(Into::into);
                        continue;
                    }
                    (json!({"op":"option","idx":index,"kind":bit,"x":u8::from(on)}), WallChange::Option(bit, !on))
                }
                WallBrush::Crossbowman => {
                    let current = self.world.garrison_flat().get(piece.b).copied().unwrap_or(0);
                    let want = if remove { current.saturating_sub(1) } else { current + 1 };
                    let code = self.world.garrison_set(index, want);
                    if code != 0 {
                        self.wall_why = Some(
                            match code {
                                -2 => "there are no more archers in the barracks: train some first",
                                -3 => "this piece of wall has no room for more crossbowmen",
                                -4 => "not during a battle",
                                -6 => "not enough iron and tools to arm them with crossbows",
                                _ => "cannot do that now",
                            }
                            .into(),
                        );
                        continue;
                    }
                    (json!({"op":"garrison","idx":index,"kind":want}), WallChange::Garrison(current, want))
                }
            };
            let key = BuildingKey { kind: piece.kind, at: Vec2::new(piece.x, piece.y) };
            let birth = self.world.birth_flat()[piece.b];
            if self.wall_undo.is_empty() {
                self.wall_undo.push(Vec::new());
            }
            if let Some(stroke) = self.wall_undo.last_mut() {
                stroke.push(WallUndo { key, birth, change });
            }
            self.wall_done += 1;
            self.record(order);
            self.revision += 1;
        }
    }

    /// Takes the last stroke back: what it added comes off, the crossbowmen it posted go back to
    /// the barracks, and those it took down go back up. A wall raised to stone stays stone.
    pub(crate) fn undo_wall_stroke(&mut self) {
        use crate::news::Tone;
        let Some(changes) = std::iter::from_fn(|| self.wall_undo.pop()).find(|stroke| !stroke.is_empty())
        else {
            self.refused += 1;
            self.tell("Nothing to undo (raising to stone cannot be undone).".into(), Tone::Info);
            return;
        };
        let buildings = self.world.buildings_flat();
        let births = self.world.birth_flat();
        let (mut done, mut why) = (0, "");
        for undo in changes.into_iter().rev() {
            let Some(index) = buildings.chunks_exact(10).zip(&births)
                .position(|(row, birth)| BuildingKey::of(row) == undo.key && *birth == undo.birth)
            else {
                why = "a piece is gone";
                continue;
            };
            let index = index as u32;
            let order = match undo.change {
                WallChange::Option(bit, on) => {
                    if self.world.set_option(index, bit, on) != 0 {
                        why = "not enough resources";
                        continue;
                    }
                    json!({"op":"option","idx":index,"kind":bit,"x":u8::from(on)})
                }
                WallChange::Garrison(before, after) => {
                    if self.world.garrison_flat().get(index as usize) != Some(&after)
                        || self.world.garrison_set(index, before) != 0
                    {
                        why = "the crossbowmen have moved since";
                        continue;
                    }
                    json!({"op":"garrison","idx":index,"kind":before})
                }
            };
            done += 1;
            self.record(order);
            self.revision += 1;
        }
        if done > 0 {
            let pieces = if done == 1 { "piece" } else { "pieces" };
            let rest = if why.is_empty() { String::new() } else { format!(" (not all: {why})") };
            self.ground_worked += 1;
            self.tell(format!("Undone on {done} {pieces}{rest}."), Tone::Info);
        } else {
            self.refused += 1;
            self.tell(format!("Could not undo: {why}."), Tone::Bad);
        }
    }

    /// Takes a ground tool in hand (its place in `Brush::TOOLS`), as it was last used.
    pub(crate) fn choose_ground_tool(&mut self, tool: usize) {
        self.end_stroke(None);
        self.wall_brush = None;
        self.brush = Some(self.tools[tool]);
        self.zone_pick = None;
        self.build = None;
        self.selected = None;
        self.ruin = None;
        self.place = None;
        self.placement_result = None;
        self.building_notice = "";
    }

    /// The building being placed: kind and rotation (in eighths of a turn).
    pub(crate) fn placing(&self) -> Option<(u8, u8)> {
        self.build.map(|build| (build.kind, build.rotation))
    }

    /// Where the building in hand would go with the pointer at `at` (village coordinates).
    pub(crate) fn placement(&self, at: Vec2) -> Option<crate::placement::Target> {
        let build = self.build?;
        Some(crate::placement::target(
            &self.world,
            build.kind,
            build.rotation,
            at,
            build.height,
        ))
    }

    /// The ground tool in hand, with its settings.
    pub(crate) fn brush(&self) -> Option<Brush> {
        self.brush
    }

    /// Changes the settings of the ground tool in hand; they are kept for the next time.
    pub(crate) fn set_brush(&mut self, brush: Brush) {
        self.end_stroke(None);
        self.tools[brush.tool()] = brush;
        self.brush = Some(brush);
        self.placement_result = None;
    }

    /// The target height of the tool in hand, if it has one (inside: None for Auto).
    pub(crate) fn height_in_hand(&self) -> Option<Option<i32>> {
        if let Some(Brush { kind: BrushKind::Level { height }, .. }) = self.brush {
            return Some(height);
        }
        self.build
            .filter(|build| crate::placement::is_earthwork(build.kind))
            .map(|build| build.height)
    }

    pub(crate) fn set_height(&mut self, height: Option<i32>) {
        if let Some(brush) = self.brush
            && matches!(brush.kind, BrushKind::Level { .. })
        {
            self.set_brush(Brush { kind: BrushKind::Level { height }, ..brush });
        } else if let Some(build) = self.build.as_mut()
            && crate::placement::is_earthwork(build.kind)
        {
            build.height = height;
            self.earthwork_height = height;
        }
    }

    /// Half a unit higher or lower; from Auto it starts at the height of the hall's ground.
    pub(crate) fn step_height(&mut self, by: i32) {
        let Some(height) = self.height_in_hand() else { return };
        let hall = self.world.height_at(self.world.origin_x() as f32, self.world.origin_y() as f32);
        self.set_height(Some(ground_tools::stepped(height, by, hall)));
    }

    /// What the ground tool in hand shows at `at` (painttool.ts `hover`, main.ts `levelHover`).
    pub(crate) fn brush_view(&self, at: Vec2) -> Option<ground_tools::BrushView> {
        use crate::ghost::{BAD_RING, OK_RING};
        use ground_tools::BrushView;
        let brush = self.brush?;
        let cell = (at + 0.5).floor().as_ivec2();
        let radius = brush.radius;
        Some(match brush.kind {
            BrushKind::Paint(kind) if brush.area => {
                let name = brush.name();
                let Some(stroke) = &self.stroke else {
                    let words =
                        format!("{name}: press and drag from one corner of the area to the other");
                    return Some(BrushView { words, ..default() });
                };
                let area = Area::between(stroke.start, at, stroke.across);
                let code = if area.is_wide_enough() {
                    let (middle, half) = (area.middle, area.half);
                    self.world.paint_check(
                        i32::from(kind), middle.x, middle.y, half.x, half.y, area.turn,
                    )
                } else {
                    -24
                };
                let size = format!("{name}, {} by {}", area.half.x * 2, area.half.y * 2);
                let words = match code {
                    0 => format!("{size} · let go to paint it"),
                    _ if !area.is_wide_enough() => {
                        format!("{name}: drag to the opposite corner of the area")
                    }
                    code => format!("{size} · {}", paint_refusal(code)),
                };
                BrushView { area: Some((area, code == 0)), words, ..default() }
            }
            BrushKind::Paint(kind) => {
                let code = self.world.paint_check(i32::from(kind), cell.x, cell.y, radius, 0, 0);
                let colour = match crate::paint_map::colour(kind) {
                    _ if code != 0 => BAD_RING,
                    Some(colour) => colour.to_linear().with_alpha(1.0).to_f32_array(),
                    None => [1.0; 4],
                };
                let words = match code {
                    0 => format!("{}, {radius} wide · drag to paint · R changes the size", brush.name()),
                    code => paint_refusal(code).into(),
                };
                BrushView { ring: Some((radius as f32, colour)), words, ..default() }
            }
            BrushKind::Plant => {
                let wood = self.world.stocks().first().is_some_and(|&wood| wood > 0);
                let words = if wood {
                    format!(
                        "Plant trees, {radius} wide · 1 wood a tree, grown in a day and a half · R changes the size"
                    )
                } else {
                    "No wood to plant with.".into()
                };
                let colour = if wood { OK_RING } else { BAD_RING };
                BrushView { ring: Some((radius as f32, colour)), words, ..default() }
            }
            BrushKind::Level { height } => {
                let wanted = ground_tools::in_units(height);
                let code = self.world.level_check(cell.x, cell.y, radius, wanted);
                let cost: Vec<String> = World::level_cost_flat(radius)
                    .chunks_exact(2)
                    .map(|pair| {
                        let name = crate::construction::RESOURCES
                            .get(pair[0] as usize)
                            .copied()
                            .unwrap_or("");
                        format!("{} {}", pair[1], name.to_lowercase())
                    })
                    .collect();
                let cost = if cost.is_empty() {
                    String::new()
                } else {
                    format!(" · costs {}", cost.join(", "))
                };
                // The height it would get shows even while the wood or a building stands in the way.
                let planned = matches!(code, 0 | -6 | -26);
                let target = self.world.level_target(cell.x, cell.y, radius, wanted);
                let origin =
                    Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32);
                // The mean of the ground inside the patch tells filling from cutting.
                let mean = (0..13)
                    .map(|k| {
                        let reach = match k {
                            0 => 0.0,
                            k if k % 2 == 1 => 0.45,
                            _ => 0.9,
                        } * radius as f32;
                        let angle = (k as f32 - 1.0) * std::f32::consts::FRAC_PI_6;
                        let at = origin + cell.as_vec2() + Vec2::from_angle(angle) * reach;
                        self.world.height_at(at.x, at.y)
                    })
                    .sum::<f32>()
                    / 13.0;
                let (work, colour) = if (target - mean).abs() < 0.15 {
                    ("the ground is already about that height".to_string(), ground_tools::EVEN)
                } else if target > mean {
                    let by = target - mean;
                    (format!("earth added, about {by:.1} on average"), ground_tools::ADDED)
                } else {
                    let by = mean - target;
                    (format!("earth cut away, about {by:.1} on average"), ground_tools::CUT)
                };
                let words = match code {
                    0 => {
                        let auto = if height.is_none() { " (Auto)" } else { "" };
                        format!(
                            "Level {radius} wide to {target:.1}{auto}: {work}{cost} · R changes the size"
                        )
                    }
                    -6 => format!("{}{cost}", refusal(255, code)),
                    code => refusal(255, code).into(),
                };
                BrushView {
                    ring: Some((radius as f32, if code == 0 { OK_RING } else { BAD_RING })),
                    level: planned.then_some((target, colour)),
                    words,
                    ..default()
                }
            }
        })
    }

    /// Whether a stroke of a ground tool is under way: what is not needed at once waits for its end.
    pub(crate) fn is_painting(&self) -> bool {
        self.stroke.is_some()
    }

    /// Counts the strokes of paint, for the map that shows them.
    pub(crate) fn strokes_laid(&self) -> u32 {
        self.strokes_laid
    }

    /// Counts the work done on the ground and what was refused, for their sounds.
    pub(crate) fn ground_sounds(&self) -> [u32; 2] {
        [self.ground_worked, self.refused]
    }

    fn begin_stroke(&mut self, at: Vec2, across: Vec2) {
        self.end_stroke(None);
        let Some(brush) = self.brush else { return };
        if brush.tool() == ground_tools::LEVEL {
            self.level_at(at, brush);
            return;
        }
        self.stroke = Some(Stroke::new(brush, at, across));
        if !brush.area {
            self.dab(at, brush);
        }
    }

    fn drag_stroke(&mut self, at: Vec2) {
        let (Some(brush), Some(stroke)) = (self.brush, self.stroke.as_mut()) else {
            return;
        };
        if brush.area {
            stroke.last = at;
            return;
        }
        for next in ground_tools::dabs(stroke.last, at, brush.spacing()) {
            self.dab(next, brush);
        }
    }

    /// The button was let go at `at`; None where that is not on the ground, or without a brush.
    fn end_stroke(&mut self, at: Option<Vec2>) {
        use crate::news::Tone;
        let Some(stroke) = self.stroke else { return };
        if let Some(Brush { kind: BrushKind::Paint(kind), area: true, .. }) = self.brush {
            let area = Area::between(stroke.start, at.unwrap_or(stroke.last), stroke.across);
            if area.is_wide_enough() {
                let half = area.half;
                self.lay_paint(kind, area.middle, [half.x, half.y], area.turn);
            } else {
                self.tell("Drag from one corner of the area to the other.".into(), Tone::Info);
            }
        }
        let Some(stroke) = self.stroke.take() else { return };
        if stroke.changed {
            self.revision += 1;
            self.ground_worked += 1;
        }
        match (stroke.planted, stroke.refused) {
            (planted @ 1.., _) => {
                let s = if planted == 1 { "" } else { "s" };
                self.tell(format!("Planted {planted} tree{s}."), Tone::Good);
            }
            // (a stroke that only ran over the border here and there needs no message)
            (_, Some(code)) if !stroke.changed || code != -2 => {
                self.refused += 1;
                let planting = stroke.brush.kind == BrushKind::Plant;
                let why = match planting {
                    false => paint_refusal(code),
                    true if self.world.stocks().first().is_none_or(|&wood| wood < 1) => {
                        "No wood to plant with."
                    }
                    true => "No room to plant here: trees need free ground inside your land.",
                };
                self.tell(why.into(), Tone::Bad);
            }
            _ => {}
        }
    }

    /// One disc of a stroke of paint or trees.
    fn dab(&mut self, at: Vec2, brush: Brush) {
        let cell = (at + 0.5).floor().as_ivec2();
        let Some(stroke) = self.stroke.as_mut() else { return };
        stroke.last = at;
        if stroke.cell.replace(cell) == Some(cell) {
            return;
        }
        match brush.kind {
            BrushKind::Paint(kind) => self.lay_paint(kind, cell, [brush.radius, 0], 0),
            BrushKind::Plant => {
                // (asked here and not in the core, where the order has to do the same on every computer)
                let (x, y) = (self.world.origin_x() + cell.x, self.world.origin_y() + cell.y);
                let theirs = self.world.held_by(x as f32, y as f32).is_some();
                let planted = if theirs { -2 } else { self.world.plant_trees(cell.x, cell.y, brush.radius) };
                self.placement_result = Some(planted);
                if planted >= 0 {
                    // A planting attempt can advance the random stream without planting a tree.
                    self.record(json!({"op":"plant","x":cell.x,"y":cell.y,"kind":brush.radius}));
                }
                if let Some(stroke) = self.stroke.as_mut() {
                    stroke.changed |= planted >= 0;
                    stroke.planted += planted.max(0);
                    if planted <= 0 {
                        stroke.refused = Some(planted);
                    }
                }
            }
            BrushKind::Level { .. } => {}
        }
    }

    /// Paints a disc (`[radius, 0]`) or a turned rectangle (its half sides) as part of a stroke.
    fn lay_paint(&mut self, kind: u8, cell: IVec2, size: [i32; 2], turn: i32) {
        let (x, z) = (cell.x, cell.y);
        let code = self.world.paint_ground(i32::from(kind), x, z, size[0], size[1], turn);
        self.placement_result = Some(code);
        if let Some(stroke) = self.stroke.as_mut() {
            stroke.changed |= code == 0;
            if code != 0 {
                stroke.refused = Some(code);
            }
        }
        if code != 0 {
            return;
        }
        self.record(json!({"op":"paint","kind":kind,"x":x,"y":z,"units":size,"rot":turn}));
        self.strokes_laid += 1;
        // What the paint map shows needs no new ground; further out the ground itself is tinted.
        let reach = Vec2::new(size[0] as f32, size[1] as f32).length();
        if !crate::paint_map::shows(cell.as_vec2(), reach) {
            self.mark_ground_dirty(cell.as_vec2(), Vec2::splat(reach + 3.0));
        }
    }

    fn level_at(&mut self, at: Vec2, brush: Brush) {
        use crate::news::Tone;
        let BrushKind::Level { height } = brush.kind else { return };
        let cell = (at + 0.5).floor().as_ivec2();
        let height = ground_tools::in_units(height);
        let code = self.world.level_ground(cell.x, cell.y, brush.radius, height);
        self.placement_result = Some(code);
        if code != 0 {
            self.refused += 1;
            self.tell(format!("{}.", refusal(255, code)), Tone::Bad);
            return;
        }
        self.record(json!({"op":"level","kind":brush.radius,"x":cell.x,"y":cell.y,"h":height}));
        self.revision += 1;
        self.ground_worked += 1;
        // Restoring one ditch or crater can change ground beyond the graded patch.
        self.mark_ground_dirty(cell.as_vec2(), Vec2::splat(brush.radius as f32 + 32.0));
        self.tell("The ground is levelled.".into(), Tone::Good);
    }

    pub(crate) fn selected(&self) -> Option<BuildingKey> {
        self.selected
    }

    pub(crate) fn building_notice(&self) -> &'static str {
        self.building_notice
    }

    pub(crate) fn inspect_building(&self) -> Option<(u32, u8)> {
        self.find_building(self.selected?)
    }

    fn index_of(&self, key: BuildingKey) -> Option<u32> {
        self.find_building(key).map(|(index, _)| index)
    }

    /// The building's index and tier, if it still stands.
    pub(crate) fn find_building(&self, selected: BuildingKey) -> Option<(u32, u8)> {
        self.world
            .buildings_flat()
            .chunks_exact(10)
            .enumerate()
            .find(|(index, building)| {
                BuildingKey::at_index(&self.world, *index, building) == selected
            })
            .map(|(index, building)| (index as u32, building[1] as u8))
    }

    /// The building at a spot of the ground, or the bridge under the pointer.
    pub(crate) fn building_at(&self, at: Vec2, ray: Ray3d, origin: Vec2) -> Option<BuildingKey> {
        let buildings = self.world.buildings_flat();
        let spans = self.world.bridge_spans_flat();
        let bridge = spans
            .chunks_exact(10)
            .filter_map(|span| {
                bridge_hit(span, ray, origin).map(|distance| (span[0] as usize, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .and_then(|(index, _)| buildings.get(index * 10..index * 10 + 10))
            .map(BuildingKey::of);
        let ordinary = buildings
            .chunks_exact(10)
            .enumerate()
            .filter_map(|(index, building)| {
                let key = BuildingKey::at_index(&self.world, index, building);
                if key.kind == 38 {
                    return None;
                }
                let radius = footprint_of(key.kind, building[1] as u8);
                let distance = at.distance_squared(key.at);
                (distance <= radius * radius).then_some((key, distance))
            });
        bridge.or_else(|| {
            ordinary
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(key, _)| key)
        })
    }

    /// Which neighbour's village has a building standing at this place on the map.
    pub(crate) fn rival_at(&self, at: Vec2) -> Option<usize> {
        self.rival_building_at(at).map(|(index, ..)| index)
    }

    /// The neighbour's building standing at this place: whose it is, its kind and its tier.
    pub(crate) fn rival_building_at(&self, at: Vec2) -> Option<(usize, u8, u8)> {
        self.rivals().iter().enumerate().find_map(|(index, rival)| {
            // (no village reaches this far from its hall)
            if at.distance(Vec2::from(rival.origin())) > 400.0 {
                return None;
            }
            rival
                .world
                .buildings_flat()
                .chunks_exact(10)
                .find(|building| {
                    let radius = footprint_of(building[0] as u8, building[1] as u8);
                    at.distance_squared(Vec2::new(building[2], building[3])) <= radius * radius
                })
                .map(|building| (index, building[0] as u8, building[1] as u8))
        })
    }

    pub(crate) fn select_building(&mut self, at: Vec2, ray: Ray3d, origin: Vec2) {
        self.selected = self.building_at(at, ray, origin);
        self.group.clear();
        // Nothing standing there: a ruin, as the browser's pick on its rubble.
        self.ruin = if self.selected.is_none() {
            self.world
                .ruins_flat()
                .chunks_exact(6)
                .map(|ruin| (RuinKey::of(ruin), ruin[2]))
                .filter(|(key, radius)| at.distance(key.at) <= radius + 0.8)
                .min_by(|a, b| at.distance(a.0.at).total_cmp(&at.distance(b.0.at)))
                .map(|(key, _)| key)
        } else {
            None
        };
        self.place = (self.selected.is_none() && self.ruin.is_none() && self.is_village())
            .then(|| crate::wild::place_at(&self.world, at).map(|place| place.at))
            .flatten();
        self.building_notice = "";
    }

    /// The wild place chosen in the world, as the core tells it now.
    pub(crate) fn selected_place(&self) -> Option<crate::wild::Place> {
        crate::wild::Place::known(&self.world, self.place?)
    }

    /// Chooses the wild place at `at` (map coordinates) in place of any building.
    pub(crate) fn select_place(&mut self, at: Vec2) {
        self.clear_building_selection();
        self.place = Some(at);
    }

    /// Is this army on its way into a wild place?
    pub(crate) fn is_visiting(&self, army: u32) -> bool {
        self.visits.iter().any(|(id, _)| *id == army)
    }

    /// An army that stands beside a wild place goes in (main.ts `place:enter`).
    pub(crate) fn enter_place(&mut self, army: u32) {
        self.forget_errands(army);
        self.go_in(army, self.place.unwrap_or(Vec2::INFINITY));
    }

    /// Marches an army on the chosen place, to go in when it gets there (`place:send`).
    pub(crate) fn send_to_selected_place(&mut self, army: u32) {
        let Some(place) = self.selected_place() else {
            return;
        };
        let place = WildPlace {
            kind: place.kind,
            at: place.at,
            done: place.done,
        };
        let marching = self.visits.len();
        let text = self.send_to_place(army, place);
        if !text.is_empty() {
            let tone = if self.visits.len() > marching || text.starts_with("The army marches") {
                crate::news::Tone::Info
            } else {
                crate::news::Tone::Bad
            };
            self.tell(format!("{text}."), tone);
        }
        self.revision += 1;
    }

    /// Clears a deposit off the land for 40 wood and 10 tools (main.ts `buildDepositLabels`).
    pub(crate) fn clear_deposit(&mut self, index: u32) {
        use crate::news::Tone;
        let (text, tone) = match self.world.clear_deposit(index) {
            0 => {
                self.record(json!({"op":"clear","idx":index}));
                self.revision += 1;
                ("The deposit is cleared away.", Tone::Good)
            }
            -6 => ("Clearing takes 40 wood and 10 tools.", Tone::Bad),
            -4 => ("A mine or quarry is working it.", Tone::Bad),
            -2 => ("It lies outside your border.", Tone::Bad),
            _ => ("Nothing to clear.", Tone::Bad),
        };
        self.tell(text.into(), tone);
    }

    /// Pays the monks of the chosen abbey a tithe (main.ts `place:tithe`).
    pub(crate) fn pay_tithe(&mut self) {
        self.wild_act(1);
    }

    /// Gives the chosen mineshaft up: its garrison comes home (`place:abandon`).
    pub(crate) fn abandon_shaft(&mut self) {
        self.wild_act(2);
    }

    fn wild_act(&mut self, action: u8) {
        use crate::news::Tone;
        let Some(place) = self.selected_place() else {
            return;
        };
        let code = self.world.wild_act(action, place.index);
        if code >= 0 {
            self.record(json!({"op":"wild","kind":action,"idx":place.index}));
            self.revision += 1;
        }
        let (text, tone) = match (action, code) {
            (2, 0..) => (
                "The garrison leaves the mineshaft and marches home to the barracks.",
                Tone::Good,
            ),
            (_, 0) => ("The monks take your tithe and heal your sick.", Tone::Good),
            (_, 1..) => ("The monks take your tithe and pray for your village.", Tone::Good),
            (_, -6) => ("Not enough gold for the tithe.", Tone::Bad),
            (_, -7) => (
                "The abbey has been sacked: the monks take no tithe for now.",
                Tone::Bad,
            ),
            (1, -3) => ("Send an army to meet the monks first.", Tone::Bad),
            (_, -3) => ("That mineshaft is not yours.", Tone::Bad),
            _ => ("That cannot be done.", Tone::Bad),
        };
        self.tell(text.into(), tone);
    }

    /// Lays the road the core plans from the castle to the chosen mineshaft, in orders of up to
    /// 60 points that each start where the last ended (main.ts `place:road`).
    pub(crate) fn road_to_shaft(&mut self) {
        use crate::news::Tone;
        let Some(place) = self.selected_place() else {
            return;
        };
        let plan = self.world.shaft_road_plan(place.index);
        if plan.is_empty() {
            self.tell("There is no dry way to lay a road there.".into(), Tone::Bad);
            return;
        }
        let count = plan.len() / 2;
        let (mut start, mut code) = (0, 0);
        while code == 0 && start + 1 < count {
            let end = (start + 59).min(count - 1);
            let piece = &plan[start * 2..(end + 1) * 2];
            let free = self.world.road_before_border(piece);
            let stopped = free * 2 < piece.len();
            if free < 2 {
                code = -41;
                break;
            }
            let piece = &piece[..free * 2];
            code = self.world.lay_road(piece);
            if code == 0 && stopped {
                code = -41;
            }
            // Kept even when it stopped part way: what was laid is laid.
            self.record(json!({"op":"road","units":piece}));
            for at in piece.chunks_exact(2) {
                self.changed_foundation(37, 0, Vec2::new(at[0] as f32, at[1] as f32));
            }
            start = end;
        }
        self.revision += 1;
        if code == 0 {
            self.tell(
                "The road to the mineshaft is laid: its ore now comes home every day.".into(),
                Tone::Good,
            );
        } else {
            let why = refusal(37, code).to_lowercase();
            self.tell(
                format!("The road could not be laid all the way ({why}). Finish it with the road tool."),
                Tone::Bad,
            );
        }
    }

    pub(crate) fn upgrade_building(&mut self) {
        let (Some(key), Some((index, tier))) = (self.selected, self.inspect_building()) else {
            return;
        };
        if key.kind == 37 {
            let result = self.world.upgrade_road(index);
            self.road_result(result, json!({"op":"upgrade","idx":index,"kind":1}), "Road stretch resurfaced");
            return;
        }
        let result = self.world.upgrade(index);
        self.building_notice = match result {
            0 if !self.world.construction_status(index).is_empty() => "Upgrade queued",
            0 => "Upgraded",
            -3 => "A neighbour blocks the upgrade",
            -6 => "Insufficient resources",
            -10 => "Highest tier reached",
            -14 => "The building is on fire",
            -31 => "This house needs more village services",
            -104 => "Available after the battle",
            _ => "Upgrade unavailable",
        };
        if result == 0 {
            if self.journal.is_some() {
                self.record(json!({"op":"upgrade","idx":index}));
            }
            self.revision += 1;
            let origin = Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32);
            self.changed_foundation(key.kind, tier + 1, key.at - origin);
        }
    }

    pub(crate) fn selected_ruin(&self) -> Option<RuinKey> {
        self.ruin
    }

    /// The selected ruin's index in `World::ruins_flat`, if it is still there.
    fn ruin_index(&self) -> Option<u32> {
        let key = self.ruin?;
        self.world
            .ruins_flat()
            .chunks_exact(6)
            .position(|ruin| RuinKey::of(ruin) == key)
            .map(|index| index as u32)
    }

    /// What raising the selected ruin again costs, as (resource, count) pairs.
    pub(crate) fn ruin_cost(&self) -> Vec<i32> {
        self.ruin_index()
            .map(|index| self.world.rebuild_cost_of(index))
            .unwrap_or_default()
    }

    /// Raises the selected ruin again, as it was; the new building is selected.
    pub(crate) fn rebuild_ruin(&mut self) {
        let (Some(key), Some(index)) = (self.ruin, self.ruin_index()) else {
            return;
        };
        let code = self.world.rebuild(index);
        self.building_notice = match code {
            0 => "",
            -3 => "Something stands in the way",
            -6 => "Not enough resources",
            -104 => "Available after the battle",
            _ => "Cannot be rebuilt",
        };
        if code == 0 {
            if self.journal.is_some() {
                self.record(json!({"op":"rebuild","idx":index}));
            }
            self.revision += 1;
            self.ruin = None;
            self.place = None;
            self.selected = self
                .world
                .buildings_flat()
                .chunks_exact(10)
                .last()
                .map(BuildingKey::of);
            let origin = Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32);
            self.changed_foundation(key.kind, key.tier, key.at - origin);
        }
    }

    /// The steward's "Find a ruin": selects the ruin worth raising first and gives where it
    /// lies, in scene coordinates.
    pub(crate) fn select_recovery_ruin(&mut self) -> Option<Vec2> {
        let index = usize::try_from(self.world.recovery_ruin()).ok()?;
        let ruins = self.world.ruins_flat();
        let key = RuinKey::of(ruins.get(index * 6..index * 6 + 6)?);
        self.selected = None;
        self.ruin = Some(key);
        self.building_notice = "";
        Some(key.at - Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32))
    }

    /// Buys from the market's stalls; the answer is `World::buy`'s code (0 bought).
    pub(crate) fn buy(&mut self, resource: u8, count: i32) -> i32 {
        let code = self.world.buy(resource, count);
        if code == 0 {
            if self.journal.is_some() {
                self.record(json!({"op":"buy","kind":resource,"idx":count}));
            }
            self.revision += 1;
        }
        code
    }

    /// Selects the first building of a kind and gives where it stands, in scene coordinates.
    /// Selects the best building of `kind` (the highest tier), as main.ts `openLibrary`.
    pub(crate) fn select_best(&mut self, kind: u8) -> Option<Vec2> {
        let key = self
            .world
            .buildings_flat()
            .chunks_exact(10)
            .filter(|b| b[0] as u8 == kind)
            .max_by(|a, b| a[1].total_cmp(&b[1]))
            .map(BuildingKey::of)?;
        self.selected = Some(key);
        self.ruin = None;
        self.place = None;
        self.building_notice = "";
        Some(key.at - Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32))
    }

    /// Selects the building at `index` of `buildings_flat` and gives where it stands.
    pub(crate) fn select_index(&mut self, index: u32) -> Option<Vec2> {
        let flat = self.world.buildings_flat();
        let key = flat
            .get(index as usize * 10..index as usize * 10 + 10)
            .map(|building| BuildingKey::at_index(&self.world, index as usize, building))?;
        self.selected = Some(key);
        self.ruin = None;
        self.place = None;
        self.building_notice = "";
        Some(key.at - Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32))
    }

    pub(crate) fn select_first(&mut self, kind: u8) -> Option<Vec2> {
        let buildings = self.world.buildings_flat();
        // (one that stands goes before one that is still being built)
        let (key, _) = buildings
            .chunks_exact(10)
            .enumerate()
            .map(|(index, building)| (BuildingKey::at_index(&self.world, index, building), building[0] as u8 == game_core::SITE))
            .filter(|(key, _)| key.kind == kind)
            .min_by_key(|(_, site)| *site)?;
        self.selected = Some(key);
        self.ruin = None;
        self.place = None;
        self.building_notice = "";
        Some(key.at - Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32))
    }

    /// Selects a building of `kind` for the start panels (captures of a pane): a preview
    /// village has none, so one goes up beside the hall first, paid for by the preview.
    /// The start panels are for screenshots, not for play.
    pub(crate) fn preview_building(&mut self, kind: u8) -> Option<Vec2> {
        if !self
            .world
            .buildings_flat()
            .chunks_exact(10)
            .any(|building| building[0] as u8 == kind)
        {
            let before = self.world.stocks();
            self.world.cheat(3, 0, 0);
            let placed = [(22, 0), (-22, 0), (0, 22), (0, -22), (30, 30), (-30, -30)]
                .iter()
                .any(|&(dx, dy)| self.world.place(kind, dx, dy, 0) >= 0);
            // The stores go back to what they held, with some gold to spend.
            for (resource, (now, was)) in self.world.stocks().into_iter().zip(before).enumerate() {
                self.world.cheat(0, resource as i32, was - now);
            }
            self.world.cheat(0, 8, 200);
            if placed {
                self.revision += 1;
            }
        }
        self.select_first(kind)
    }

    /// A settled preview village for the `people` start panel: houses, workplaces, a storehouse
    /// and a well round the hall, and time for people to move in and go to work.
    /// Gives where the first staffed workplace stands (with its workers beside it), in scene coordinates.
    pub(crate) fn preview_village(&mut self) -> Option<Vec2> {
        let before = self.world.stocks();
        self.world.cheat(3, 0, 0);
        let plan: [(u8, i32, i32); 10] = [
            (0, 16, 6),
            (0, 16, -6),
            (0, -16, 6),
            (0, -16, -6),
            (0, 6, 17),
            (0, -6, 17),
            (4, 30, 10),
            (1, -30, 12),
            (25, 0, -24),
            (16, 8, -14),
        ];
        for (kind, dx, dy) in plan {
            for nudge in [0, 4, -4, 8] {
                if self.world.place(kind, dx + nudge, dy, 0) >= 0 {
                    break;
                }
            }
        }
        for (resource, (now, was)) in self.world.stocks().into_iter().zip(before).enumerate() {
            self.world
                .cheat(0, resource as i32, (was - now).max(0) + 200);
        }
        for _ in 0..400 {
            self.step();
        }
        self.revision += 1;
        let origin = Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32);
        self.world
            .buildings_flat()
            .chunks_exact(10)
            .find(|b| b[8] > 0.0 && !matches!(b[0] as u8, 15 | 19))
            .map(|b| Vec2::new(b[2], b[3]) - origin)
    }

    /// A testing tool from the settings (the browser's `cheat`): applied and, when it did
    /// something, recorded like any order. Other players never accept these.
    /// A computer village is lost from now on, whatever is left of it. Returns where it stood.
    pub(crate) fn give_up_neighbour(&mut self, index: usize) -> Option<(i32, i32)> {
        let now = self.world.tick();
        self.campaign.as_mut()?.give_up(index, now)
    }

    /// Places a building where the guide would, for a rehearsal.
    pub(crate) fn test_build(&mut self, kind: u8) -> Result<String, String> {
        let spot = crate::construction::tutorial::good_spot(&self.world, kind).ok_or("no place for it")?;
        let index = self.world.place(kind, spot.x as i32, spot.y as i32, 0);
        self.ground_changed_everywhere();
        self.revision += 1;
        if index >= 0 { Ok(format!("at {spot}")) } else { Err(format!("refused: {index}")) }
    }

    pub(crate) fn test_cheat(&mut self, action: u8, a: i32, b: i32) -> bool {
        let terrain = self.world.terrain_version();
        let done = self.world.cheat(action, a, b);
        if done {
            self.record(json!({"op":"cheat","kind":action,"x":a,"y":b}));
            self.revision += 1;
            if self.world.terrain_version() != terrain {
                self.ground_changed_everywhere();
            }
        }
        done
    }

    /// Levels the ground round the hall to `height` (a testing tool), recorded.
    pub(crate) fn level_ground(&mut self, radius: u32, height: f32) -> bool {
        let done = self.world.flatten(radius, height) == 0;
        if done {
            self.record(json!({"op":"flatten","x":radius,"y":(height * 10.0).round() as i32}));
            self.revision += 1;
            self.ground_changed_everywhere();
        }
        done
    }

    /// Sets the selected building alight (a testing tool); false when none is selected.
    pub(crate) fn burn_selected(&mut self) -> bool {
        self.inspect_building()
            .is_some_and(|(index, _)| self.test_cheat(5, index as i32, 0))
    }

    /// The `animals` start panel: the preview village with a pasture and a pigsty beside it.
    /// Gives where the pasture stands, in scene coordinates.
    pub(crate) fn preview_animals(&mut self) -> Option<Vec2> {
        // the woods cleared round the farms, so the herds are not hidden under the canopy
        self.world.demo(0, 48, 0, 0);
        self.ground_changed_everywhere();
        self.preview_village()?;
        self.world.cheat(3, 0, 0);
        let mut pasture = None;
        for kind in [45u8, 46] {
            // (as near as there is room)
            let around = (24..140).step_by(5).flat_map(|far| (0..16).map(move |k| (far, k as f32 * 0.393 + 1.2)));
            let placed = around.map(|(far, way)| Vec2::from_angle(way) * far as f32).find_map(|at| {
                let index = self.world.place(kind, at.x as i32, at.y as i32, 0);
                (index >= 0).then_some(index as usize)
            });
            if kind == 45 {
                pasture = placed;
            }
        }
        for _ in 0..200 {
            self.step();
        }
        self.revision += 1;
        let origin = Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32);
        let flat = self.world.buildings_flat();
        let i = pasture? * 10;
        Some(Vec2::new(flat[i + 2], flat[i + 3]) - origin)
    }

    /// The `fire` start panel: a house of the preview village set alight and burning for a
    /// few seconds. Gives where it stands, in scene coordinates.
    pub(crate) fn preview_fire(&mut self) -> Option<Vec2> {
        self.preview_village()?;
        let origin = Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32);
        let (index, at) = self
            .world
            .buildings_flat()
            .chunks_exact(10)
            .enumerate()
            .find(|(_, b)| b[0] == 0.0)
            .map(|(i, b)| (i, Vec2::new(b[2], b[3]) - origin))?;
        self.test_cheat(5, index as i32, 0);
        for _ in 0..40 {
            self.step();
        }
        self.revision += 1;
        Some(at)
    }

    /// The browser's showcase village (showcase.rs): every building at its best, walled, with
    /// a garrison, built by recorded orders. Gives the kinds it could not place and the hall's
    /// place in scene coordinates, or none during a battle.
    pub(crate) fn showcase_village(&mut self, origin: Vec2) -> Option<(Vec<u8>, Vec2)> {
        let (orders, missing) = crate::showcase::build(&mut self.world)?;
        if self.journal.is_some() {
            for order in orders {
                self.record(order);
            }
        }
        self.revision += 1;
        self.ground_changed_everywhere();
        let flat = self.world.buildings_flat();
        Some((missing, Vec2::new(flat[2], flat[3]) - origin))
    }

    /// This many swordsmen and as many knights in the field, out of nothing (for a rehearsal of a room).
    pub(crate) fn conjure_army(&mut self, count: u32) -> u32 {
        for kind in [2, 3] {
            self.test_cheat(2, kind, count as i32);
        }
        self.revision += 1;
        self.world.det_form(&[0, 0, count, count, 0, 0])
    }

    /// Twelve soldiers in the field and the first neighbour as an ally, for a picture of what can be
    /// asked of them. Returns the army and where that neighbour's hall stands.
    pub(crate) fn preview_ally(&mut self) -> Option<(u32, Vec2)> {
        self.test_cheat(2, 0, 9);
        self.test_cheat(2, 3, 3);
        let army = self.world.det_form(&[9, 0, 0, 3, 0, 0]);
        let campaign = self.campaign.as_mut()?;
        let tag = campaign.befriend(0);
        for treaty in [0, 2] {
            if treaty == 0 {
                self.world.rel_add(tag, 70);
            }
            self.world.treaty_set(tag, treaty, 30);
        }
        self.revision += 1;
        let (x, z) = campaign.rivals[0].origin();
        Some((army, Vec2::new(x, z)))
    }

    /// A large army with riders and siege engines in its camp, for a picture. Returns where it stands on the map.
    pub(crate) fn preview_camp(&mut self) -> Option<Vec2> {
        let men = [14, 10, 8, 6, 2, 2];
        for (kind, men) in men.into_iter().enumerate() {
            self.test_cheat(2, kind as i32, men as i32);
        }
        let army = self.world.det_form(&men);
        let hall = Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32);
        (0..24)
            .map(|i| hall + Vec2::from_angle(i as f32 * std::f32::consts::TAU / 12.0) * (80.0 + i as f32 * 3.0))
            .find(|to| self.world.det_march(army, to.x, to.y, false, 0.0, 0.0) == 0)?;
        self.let_pass(400);
        self.revision += 1;
        let armies = self.world.det_flat();
        armies.chunks_exact(17).find(|row| row[0] as u32 == army).map(|row| Vec2::new(row[1], row[2]))
    }

    pub(crate) fn let_pass(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.step();
        }
    }

    pub(crate) fn building_lineup(&mut self, origin: Vec2) -> Result<Vec2, String> {
        if !self.is_village() || self.is_replay() {
            return Err("Open a playable village to build the lineup.".into());
        }
        let orders = crate::showcase::build_lineup(&mut self.world)?;
        if self.journal.is_some() {
            for order in orders {
                self.record(order);
            }
        }
        self.clear_building_selection();
        self.revision += 1;
        self.ground_changed_everywhere();
        let flat = self.world.buildings_flat();
        Ok(Vec2::new(flat[2], flat[3]) - origin)
    }

    /// Puts up a building to be photographed (portraits.rs) and says where it stands. The
    /// village is not recorded from then on: this is no way to play.
    pub(crate) fn portrait(&mut self, kind: u8, tier: u8) -> Option<Vec2> {
        self.journal = None;
        let at = crate::showcase::portrait(&mut self.world, kind, tier);
        self.clear_building_selection();
        self.revision += 1;
        self.ground_changed_everywhere();
        at
    }

    pub(crate) fn model_village(&mut self, origin: Vec2) -> Result<Vec2, String> {
        if !self.is_village() || self.is_replay() {
            return Err("Open a playable village to build the model layout.".into());
        }
        let orders = crate::showcase::build_model(&mut self.world)?;
        if self.journal.is_some() {
            for order in orders {
                self.record(order);
            }
        }
        self.clear_building_selection();
        self.revision += 1;
        self.ground_changed_everywhere();
        let flat = self.world.buildings_flat();
        Ok(Vec2::new(flat[2], flat[3]) - origin)
    }

    /// A ruin for the `ruin` start panel: a preview hut burns down, then the steward's
    /// "Find a ruin" selects it. Gives where it lies, in scene coordinates.
    pub(crate) fn preview_ruin(&mut self) -> Option<Vec2> {
        if self.world.ruins_flat().is_empty() {
            self.preview_building(0)?;
            let index = self.inspect_building()?.0;
            self.world.set_fire(index);
            for _ in 0..2000 {
                if !self.world.ruins_flat().is_empty() {
                    break;
                }
                self.step();
            }
        }
        self.select_recovery_ruin()
    }

    /// What pulling the selected building down gives back, as the browser's `demolitionTip`.
    pub(crate) fn demolition_tip(&self) -> Option<String> {
        let (index, _) = self.inspect_building()?;
        let refund = self.world.demolition_refund_flat(index);
        let materials: Vec<String> = refund
            .chunks_exact(2)
            .map(|pair| {
                let name = crate::construction::RESOURCES
                    .get(pair[0] as usize)
                    .copied()
                    .unwrap_or("goods");
                format!("{} {}", pair[1], name.to_lowercase())
            })
            .collect();
        Some(if materials.is_empty() {
            "0 materials recovered.".to_string()
        } else {
            format!("Returns {} to your stock.", materials.join(", "))
        })
    }

    /// Archers into or out of the selected tower or keep, as the browser's garrison buttons.
    pub(crate) fn set_garrison(&mut self, order: crate::construction::GarrisonOrder) {
        use crate::construction::GarrisonOrder;
        let Some((index, _)) = self.inspect_building() else {
            return;
        };
        let current = self
            .world
            .garrison_flat()
            .get(index as usize)
            .copied()
            .unwrap_or(0);
        let cap = self.world.garrison_cap(index);
        let free = self.world.army().get(1).copied().unwrap_or(0);
        let want = match order {
            GarrisonOrder::More => current + 1,
            GarrisonOrder::Fewer => current.saturating_sub(1),
            GarrisonOrder::Empty => 0,
            GarrisonOrder::Fill => cap.min(current + free),
        };
        self.building_notice = match self.world.garrison_set(index, want) {
            0 => {
                self.record(json!({"op":"garrison","idx":index,"kind":want}));
                self.revision += 1;
                ""
            }
            -2 => "No archers free in the barracks: train some first",
            -3 => "The tower holds no more",
            -4 => "Available after the battle",
            _ => "Cannot do that",
        };
    }

    /// The question the browser asks before a building is pulled down, or `None` for the
    /// town hall (which cannot be demolished) and for no selection.
    pub(crate) fn demolition_question(&self) -> Option<crate::confirm::Question> {
        let (key, (index, tier)) = (self.selected?, self.inspect_building()?);
        if key.kind == 15 {
            return None;
        }
        let tip = self.demolition_tip()?;
        let site = self.world.buildings_flat()[index as usize * 10] as u8 == game_core::SITE;
        let name = crate::village_report::tier_name(key.kind, tier);
        Some(crate::confirm::Question {
            title: if site {
                format!("Cancel construction of the {name}?")
            } else {
                format!("Demolish the {name}?")
            },
            text: format!("{tip} This cannot be undone."),
            yes: if site { "Cancel site" } else { "Demolish" },
            no: if site { "Keep building" } else { "Cancel" },
            then: crate::confirm::Then::Demolish(key, site),
        })
    }

    /// Pulls down the building the question was about, if it still stands where it stood.
    pub(crate) fn demolish_building(&mut self, key: BuildingKey, site: bool) {
        let buildings = self.world.buildings_flat();
        let Some(index) = buildings
            .chunks_exact(10)
            .enumerate()
            .find(|(index, building)| BuildingKey::at_index(&self.world, *index, building) == key)
            .map(|(index, _)| index as u32)
        else {
            return;
        };
        let row = &buildings[index as usize * 10..];
        if (row[0] as u8 == game_core::SITE) != site {
            return;
        }
        let tier = row[1] as u8;
        if self.world.demolish(index) {
            if self.journal.is_some() {
                self.record(json!({"op":"demolish","idx":index}));
            }
            if self.selected == Some(key) {
                self.selected = None;
                self.ruin = None;
                self.place = None;
            }
            self.building_notice = "";
            self.revision += 1;
            let origin = Vec2::new(self.world.origin_x() as f32, self.world.origin_y() as f32);
            self.changed_foundation(key.kind, tier, key.at - origin);
        } else {
            self.building_notice = if self.world.battle_active() {
                "Available after the battle: nothing is pulled down while the fighting goes on"
            } else {
                "This cannot be demolished"
            };
        }
    }

    pub(crate) fn repair_building(&mut self) {
        let Some((index, _)) = self.inspect_building() else {
            return;
        };
        let result = self.world.repair(index);
        self.building_notice = match result {
            0 => "Repaired",
            -6 => "Insufficient resources",
            -14 => "The building is on fire",
            -15 => "Already in good condition",
            -104 => "Available after the battle",
            _ => "Repair unavailable",
        };
        if result == 0 {
            if self.journal.is_some() {
                self.record(json!({"op":"repair","idx":index}));
            }
            self.revision += 1;
        }
    }

    pub(crate) fn toggle_gate(&mut self) {
        let Some((index, _)) = self.inspect_building() else {
            return;
        };
        let close = !self.world.gates_shut_flat().contains(&index);
        self.building_notice = match self.world.gate_set(index, close) {
            0 => {
                if self.journal.is_some() {
                    self.record(json!({"op":"gate","idx":index,"kind":u8::from(close)}));
                }
                self.revision += 1;
                if self.world.gates_shut_flat().contains(&index) {
                    if close {
                        "Gate closed"
                    } else {
                        "Gate held shut during the battle"
                    }
                } else {
                    "Gate open"
                }
            }
            -2 => "A stone gatehouse is required",
            _ => "Gate unavailable",
        };
    }

    pub(crate) fn toggle_drawbridge(&mut self) {
        let Some((index, _)) = self.inspect_building() else {
            return;
        };
        let Some(raised) = self.world.drawbridge_raised(index) else {
            return;
        };
        self.building_notice = match self.world.drawbridge_set(index, !raised) {
            0 => {
                self.record(json!({"op":"bridge","idx":index,"kind":u8::from(!raised)}));
                self.revision += 1;
                if raised { "Drawbridge lowered" } else { "Drawbridge raised" }
            }
            -3 => "Wait until your troops have crossed the drawbridge",
            _ => "Drawbridge unavailable",
        };
    }

    /// Our armies in the field that can be sent to a fight (main.ts `freeArmyIds`).
    pub(crate) fn free_armies(&self) -> Vec<u32> {
        self.world
            .det_flat()
            .chunks_exact(17)
            .zip(self.world.det_ally_flat())
            .filter(|(army, ally)| {
                *ally == 0 && army[8] != 8.0 && army[3..8].iter().sum::<f32>() + army[16] > 0.0
            })
            .map(|(army, _)| army[0] as u32)
            .collect()
    }

    /// Sends armies out against the raiders (main.ts `orderDefend`).
    pub(crate) fn defend_with(&mut self, armies: &[u32]) {
        use crate::news::Tone;
        for &id in armies {
            let code = self.world.det_defend(id);
            if code == 0 {
                self.forget_errands(id);
                self.record(json!({"op":"defend","idx":id}));
                self.revision += 1;
                self.tell("The army marches out to meet the raiders.".into(), Tone::Good);
            } else {
                let why = match code {
                    -10 => "There is no fight to send them to.",
                    -1 => "That army cannot be sent.",
                    -3 => "Catapults need spearmen or swordsmen with them to cut a way through the forest.",
                    -5 => "That water is too wide to cross.",
                    _ => "No way through to the raiders.",
                };
                self.tell(why.into(), Tone::Bad);
            }
        }
    }

    /// Is an attacker within reach of this point on the map? Armies ordered there join the fight.
    pub(crate) fn foe_near(&self, at: Vec2) -> bool {
        const REACH: f32 = 18.0;
        self.world.battle_active()
            && self.world.battle_units_flat().chunks_exact(14).any(|unit| {
                unit[0] == 1.0
                    && unit[6] > 0.0
                    && Vec2::new(unit[2], unit[3]).distance(at) <= REACH
            })
    }

    /// Everyone at a post leaves it and marches on the raiders as an army (main.ts `doSally`).
    pub(crate) fn sally(&mut self) -> Option<u32> {
        use crate::news::Tone;
        let mut men = self.world.battle_standing();
        men.truncate(5);
        if men.iter().all(|&count| count == 0) {
            self.tell("Nobody is standing at their post.".into(), Tone::Info);
            return None;
        }
        let id = self.world.det_form(&men);
        if id == 0 {
            self.tell("The soldiers cannot leave their posts just now.".into(), Tone::Bad);
            return None;
        }
        self.record(json!({"op":"form","units":men}));
        self.revision += 1;
        self.defend_with(&[id]);
        Some(id)
    }

    /// Towers and keeps with room for archers, nearest the coming raid first: the building, how
    /// many stand there and how many more fit (main.ts `openGarrisons`).
    fn open_garrisons(&self) -> Vec<(u32, u32, u32)> {
        const WALL: f32 = 2.0;
        let world = &self.world;
        let target = match world.raid_objective()[..] {
            [_, x, z, ..] => Vec2::new(x, z),
            _ => {
                let angle = world.raid_warning_angle();
                let centre = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
                centre + Vec2::from_angle(angle) * world.raid_distance(angle)
            }
        };
        let inside = world.garrison_flat();
        let mut open: Vec<_> = world
            .buildings_flat()
            .chunks_exact(10)
            .enumerate()
            // (crossbowmen on the walls cost iron and tools: only the player posts them)
            .filter(|(_, building)| building[0] != WALL)
            .filter_map(|(index, building)| {
                let occupied = inside.get(index).copied()?;
                let room = world.garrison_cap(index as u32).saturating_sub(occupied);
                let away = Vec2::new(building[2], building[3]).distance_squared(target);
                (room > 0).then_some((away, index as u32, occupied, room))
            })
            .collect();
        open.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        open.into_iter()
            .map(|(_, index, occupied, room)| (index, occupied, room))
            .collect()
    }

    /// How many archers of the barracks would find a place in the towers.
    pub(crate) fn archers_for_towers(&self) -> u32 {
        let room: u32 = self.open_garrisons().iter().map(|(.., room)| room).sum();
        self.world.army().get(1).copied().unwrap_or(0).min(room)
    }

    /// Posts the free archers in the towers nearest the raid (main.ts `manRaidTowers`).
    pub(crate) fn man_towers(&mut self) {
        if self.world.raid_warning_ticks() == 0 || self.world.battle_active() {
            return;
        }
        let mut free = self.world.army().get(1).copied().unwrap_or(0);
        let mut posted = 0;
        for (index, occupied, room) in self.open_garrisons() {
            let add = room.min(free);
            if add == 0 {
                break;
            }
            if self.world.garrison_set(index, occupied + add) != 0 {
                continue;
            }
            self.record(json!({"op":"garrison","idx":index,"kind":occupied + add}));
            posted += add;
            free -= add;
        }
        if posted > 0 {
            self.revision += 1;
            let who = if posted == 1 { "archer has" } else { "archers have" };
            self.tell(
                format!("{posted} {who} taken up a post."),
                crate::news::Tone::Good,
            );
        }
    }

    /// What the village with this tag is called.
    pub(crate) fn name_of_tag(&self, tag: i32) -> String {
        if tag == CROWN {
            return "the Crown".into();
        }
        self.rivals()
            .iter()
            .find(|rival| rival.tag == tag)
            .map_or_else(|| "A rival".into(), |rival| rival.name.to_string())
    }

    pub(crate) fn bribe_raiders(&mut self) -> &'static str {
        match self.world.bribe() {
            0 => {
                self.record(json!({"op":"bribe"}));
                self.revision += 1;
                "The raiders accepted your payment"
            }
            -6 => "There is not enough gold in the treasury",
            _ => "The raiders will no longer take payment",
        }
    }

    pub(crate) fn workforce(&self, index: u32) -> Option<[i32; 5]> {
        let staffing = self.world.staffing_flat();
        let row: [i32; 5] = staffing
            .chunks_exact(5)
            .nth(index as usize)?
            .try_into()
            .ok()?;
        (row[1] > 0).then_some(row)
    }

    pub(crate) fn adjust_workers(&mut self, order: crate::construction::WorkerOrder) {
        let Some((index, _)) = self.inspect_building() else {
            return;
        };
        self.adjust_workers_at(index, order);
    }

    /// The same for any building (the Workers sheet's rows).
    pub(crate) fn adjust_workers_at(
        &mut self,
        index: u32,
        order: crate::construction::WorkerOrder,
    ) {
        use crate::construction::WorkerOrder;
        let Some([_, max, requested, staff, _]) = self.workforce(index) else {
            return;
        };
        let next = match order {
            WorkerOrder::Automatic => -1,
            WorkerOrder::Pause => 0,
            WorkerOrder::Change(delta) => {
                let current = if requested < 0 {
                    staff
                } else {
                    requested.min(max)
                };
                let next = (current + delta).clamp(0, max);
                if requested < 0 && next == max {
                    -1
                } else {
                    next
                }
            }
        };
        if next != requested && self.world.set_workers(index, next) == 0 {
            self.building_notice = "Workers updated";
            self.record(json!({"op":"workers","idx":index,"kind":next}));
            self.revision += 1;
        }
    }

    /// Raises or lowers the grain or firewood kept back from automatic spending.
    pub(crate) fn change_reserve(&mut self, wood: bool, delta: i32) {
        let reserves = self.world.reserves();
        let (mut grain, mut firewood) = (reserves[0], reserves[1]);
        let changed = if wood { &mut firewood } else { &mut grain };
        *changed = (*changed + delta).clamp(0, game_core::World::reserve_max());
        if (grain, firewood) != (reserves[0], reserves[1])
            && self.world.set_reserves(grain, firewood)
        {
            self.record(json!({"op":"reserve","x":grain,"y":firewood}));
            self.revision += 1;
        }
    }

    /// Staffs every workplace (or every one of a kind) alike: `each` workers, as far as there are
    /// jobs for them, none for 0, and as the village sees fit for -1.
    pub(crate) fn work_all(&mut self, kind: Option<u8>, each: i32) {
        let staffing = self.world.staffing_flat();
        let mut changed = 0;
        for (index, row) in staffing.chunks_exact(5).enumerate() {
            let to = each.min(row[1]);
            if row[1] <= 0 || kind.is_some_and(|kind| i32::from(kind) != row[0]) || row[2] == to {
                continue;
            }
            if self.world.set_workers(index as u32, to) == 0 {
                self.record(json!({"op":"workers","idx":index,"kind":to}));
                changed += 1;
            }
        }
        if changed > 0 {
            self.building_notice = "Workers updated";
            self.revision += 1;
            let what = if changed == 1 { "building is" } else { "buildings are" };
            let how = match each {
                0 => "paused".to_string(),
                1.. => "staffed alike".to_string(),
                _ => "staffed as the village sees fit".to_string(),
            };
            self.tell(format!("{changed} {what} {how}."), crate::news::Tone::Info);
        }
    }

    /// A decree or a charter from the town hall (main.ts `realm:` action): taxes, rations, long
    /// hours, muster, or a charter granted.
    pub(crate) fn realm_order(&mut self, act: u8, value: i32) {
        use crate::news::Tone;
        let code = self.world.realm_act(act, value);
        if code == 0 {
            self.record(json!({"op":"realm","kind":act,"idx":value}));
            self.revision += 1;
            if act == 5
                && let Some((name, effect)) = CHARTERS.get(value as usize)
            {
                self.tell(format!("{name} granted: {effect}."), Tone::Good);
            }
        } else {
            let why = match code {
                _ if act == 10 => tourney_refused(code),
                -2 => "Rise to a higher title to grant another charter.",
                -3 => "Build a Courthouse: the manor court frees villeins.",
                -4 => "The manor court frees villeins once a week.",
                -5 => "There are no villeins left to free.",
                _ => "That cannot be decreed.",
            };
            self.tell(why.to_string(), Tone::Bad);
        }
    }

    /// Why no tournament can be held now (none: it can).
    pub(crate) fn tourney_blocked(&self) -> Option<&'static str> {
        match self.world.tourney_refusal() {
            0 => {
                let stocks = self.world.stocks();
                let poor = game_core::happenings::TOURNEY_COST.iter().any(|&(good, much)| stocks[usize::from(good)] < much);
                poor.then(|| tourney_refused(-6))
            }
            code => Some(tourney_refused(code)),
        }
    }

    /// The neighbour whose village the player's soldiers are attacking.
    pub(crate) fn attack_abroad(&self) -> Option<&crate::campaign::Rival> {
        let mine = self.my_tag();
        self.rivals()
            .iter()
            .find(|rival| rival.world.battle_active() && rival.world.battle_tag() == mine)
    }

    /// Calls off that attack (main.ts `doRetreat`): the soldiers break off and run for home.
    pub(crate) fn retreat_abroad(&mut self) {
        let mine = self.my_tag();
        let fallen_back = self.campaign.as_mut().is_some_and(|campaign| {
            let Some(index) = campaign
                .rivals
                .iter_mut()
                .position(|rival| rival.world.battle_tag() == mine && rival.world.battle_retreat(mine))
            else {
                return false;
            };
            // (that was our picture of it: in another player's village they hear the horn themselves)
            campaign.call_off(index);
            true
        });
        if fallen_back {
            self.revision += 1;
            self.tell(
                "You sound the retreat. Your soldiers fall back.".into(),
                crate::news::Tone::Info,
            );
        }
    }

    /// Sends a cart of goods to the king (main.ts `crownCart`).
    pub(crate) fn crown_cart(&mut self, good: i32, amount: i32, want: i32) {
        use crate::news::Tone;
        let code = self
            .world
            .crown_trade(good as u8, amount, want as u8, 0, 0);
        if code == 0 {
            self.record(
                json!({"op":"crown","kind":1,"idx":good,"x":amount,"y":want,"rot":0,"ax":0}),
            );
            self.revision += 1;
            self.tell("The cart sets out for the king.".into(), Tone::Good);
            return;
        }
        let why = match code {
            -2 => format!(
                "Not enough {} in store.",
                crate::construction::RESOURCES
                    .get(good as usize)
                    .map_or("goods".into(), |name| name.to_lowercase())
            ),
            -4 => "Every cart is on the road: wait for one to come back, or upgrade the embassy.".into(),
            -7 => "Such a cart has just set out.".into(),
            _ => "That cart cannot go to the Crown.".into(),
        };
        self.tell(why, Tone::Bad);
    }

    /// Adds or removes a design option of the selected building (main.ts `opt:`).
    pub(crate) fn set_design_option(&mut self, bit: u8, on: bool, name: &str) {
        use crate::news::Tone;
        let Some((index, _)) = self.inspect_building() else {
            return;
        };
        if self.world.planned_kind(index) == Some(37) {
            let result = self.world.set_road_option(index, bit, on);
            self.road_result(result, json!({"op":"option","idx":index,"kind":bit,"x":u8::from(on),"y":1}), "Road stretch design updated");
            return;
        }
        match self.world.set_option(index, bit, on) {
            0 => {
                self.record(json!({"op":"option","idx":index,"kind":bit,"x":i32::from(on)}));
                self.revision += 1;
            }
            code @ (-11 | -12 | -33 | -34) => {
                self.tell(
                    format!("{name}: {}.", crate::construction::option_block(code, name)),
                    Tone::Bad,
                );
            }
            -6 => self.tell("Not enough resources.".to_string(), Tone::Bad),
            -10 => self.tell(
                "This building needs a better tier first.".to_string(),
                Tone::Bad,
            ),
            _ => self.tell("Cannot do that.".to_string(), Tone::Bad),
        }
    }

    pub(crate) fn resurface_roads(&mut self, tier: u8) {
        let result = self.world.upgrade_all_roads(tier);
        self.road_result(result, json!({"op":"upgrade","idx":tier,"kind":2}), "Kingdom roads resurfaced");
    }

    pub(crate) fn set_all_road_options(&mut self, bit: u8, on: bool) {
        let result = self.world.set_all_road_options(bit, on);
        self.road_result(result, json!({"op":"option","idx":0,"kind":bit,"x":u8::from(on),"y":2}), "Kingdom road design updated");
    }

    fn road_result(&mut self, result: i32, order: Value, notice: &'static str) {
        self.building_notice = match result {
            0 => {
                self.record(order);
                self.revision += 1;
                notice
            }
            -6 => "Not enough resources",
            -10 => "No road pieces can take this change",
            _ => "Road action unavailable",
        };
    }

    /// Takes a lord into service (main.ts `hero`).
    pub(crate) fn hire_lord(&mut self) {
        use crate::news::Tone;
        match self.world.hero_hire() {
            0 => {
                self.record(json!({"op":"hero"}));
                self.revision += 1;
                self.tell(
                    format!("{} enters the village's service.", self.world.hero_name()),
                    Tone::Good,
                );
            }
            -6 => self.tell("Not enough coin (150).".to_string(), Tone::Bad),
            -4 => self.tell("You already have a lord.".to_string(), Tone::Bad),
            _ => self.tell("Cannot do that.".to_string(), Tone::Bad),
        }
    }

    /// The village's flag (its `style`), or the default when none was chosen.
    pub(crate) fn flag(&self) -> crate::flag::Flag {
        crate::flag::Flag::unpack(self.world.style()).unwrap_or(crate::flag::DEFAULT)
    }

    /// Flies this flag from now on (main.ts `applyFlag`): part of the village's state.
    pub(crate) fn set_flag(&mut self, flag: crate::flag::Flag) {
        let n = flag.pack();
        if self.world.style() != n && self.world.set_style(n) {
            self.record(json!({"op":"style","kind":n}));
            self.revision += 1;
        }
    }

    /// Where new armies of the barracks (0) or the castle (1) gather, and whether the player chose it.
    pub(crate) fn rally(&self, which: u8) -> Option<(Vec2, bool)> {
        let r = self.world.rally_flat(u32::from(which));
        (r.len() == 3).then(|| (Vec2::new(r[0], r[1]), r[2] == 1.0))
    }

    /// The next click on the ground sets this rally point (main.ts `rally:0` / `rally:1`).
    pub(crate) fn pick_rally(&mut self, which: u8) {
        self.rally_pick = Some(which);
        self.tell(
            "Click the ground where new armies should gather.".into(),
            crate::news::Tone::Info,
        );
    }

    fn set_rally(&mut self, which: u8, at: Vec2) {
        if self.world.set_rally(u32::from(which), at.x, at.y, false) == 0 {
            self.record(json!({"op":"rally","kind":which,"x":at.x,"y":at.y}));
            self.revision += 1;
            self.tell(
                "New armies will gather there.".into(),
                crate::news::Tone::Good,
            );
        } else {
            self.tell(
                "New armies cannot gather there.".into(),
                crate::news::Tone::Bad,
            );
        }
    }

    /// The rally point goes back to the road in front of the building.
    pub(crate) fn reset_rally(&mut self, which: u8) {
        if self.world.set_rally(u32::from(which), 0.0, 0.0, true) == 0 {
            self.record(json!({"op":"rally","kind":2 + which}));
            self.revision += 1;
            self.tell(
                "New armies gather at the default spot again.".into(),
                crate::news::Tone::Good,
            );
        }
    }

    pub(crate) fn change_field_mode(&mut self, mode: u8) {
        let Some((index, _)) = self.inspect_building() else {
            return;
        };
        if self.world.set_field_mode(index, mode) == 0 {
            self.building_notice = "Production updated";
            self.record(json!({"op":"field","idx":index,"kind":mode}));
            self.revision += 1;
        }
    }

    pub(crate) fn take_foundation(&mut self) -> Option<(Vec2, Vec2)> {
        self.foundation.take()
    }

    fn place(&mut self, at: Vec2, build: BuildSelection) {
        let target =
            crate::placement::target(&self.world, build.kind, build.rotation, at, build.height);
        if target.code != 0 {
            self.placement_result = Some(target.code);
            self.refused += 1;
            return;
        }
        // A gate or a tower takes the place of the wall piece there.
        let mut wall_turn = 0;
        if let Some(index) = target.replaces {
            wall_turn = self
                .world
                .buildings_flat()
                .get(index as usize * 10 + 4)
                .map_or(0, |&turn| turn as u8);
            if !self.world.demolish(index) {
                self.placement_result = Some(-104);
                return;
            }
            self.record(json!({"op":"demolish","idx":index}));
            self.revision += 1;
        }
        let placed = self.put(build.kind, target.cell, target.rotation, build.height);
        self.placement_result = Some(placed);
        if placed < 0 && target.replaces.is_some() {
            self.put(2, target.cell, wall_turn, None);
        }
        if placed >= 0
            && build.kind == 22
            && let Some((cell, turn)) = crate::placement::bridge_before_gate(&self.world, target.cell)
            && self.put(23, cell, turn, None) >= 0
        {
            self.tell(
                "A drawbridge now spans the moat in front of the gate.".into(),
                crate::news::Tone::Good,
            );
        }
    }

    /// Builds one thing exactly here and records it; the core's answer (below zero: refused).
    fn put(&mut self, kind: u8, cell: IVec2, turn: u8, height: Option<i32>) -> i32 {
        let height = height.filter(|_| crate::placement::is_earthwork(kind));
        let placed = match height {
            Some(height) => {
                self.world
                    .place_earthwork(kind, cell.x, cell.y, turn, ground_tools::in_units(Some(height)))
            }
            None => self.world.place(kind, cell.x, cell.y, turn),
        };
        if placed >= 0 {
            let mut order = json!({"op":"place","kind":kind,"x":cell.x,"y":cell.y,"rot":turn});
            if height.is_some() {
                order["h"] = json!(ground_tools::in_units(height));
            }
            self.record(order);
            self.revision += 1;
            self.changed_foundation(kind, 0, cell.as_vec2());
        }
        placed
    }

    /// Lays the road drawn through `corners` (main.ts `roadCommit`).
    fn lay_road(&mut self, corners: &[Vec2]) {
        use crate::news::Tone;
        if corners.len() < 2 {
            return;
        }
        let points = crate::placement::subdivide(corners);
        if points.len() > crate::placement::ROAD_POINTS {
            self.tell(
                "That road is too long for one go: lay it in stretches.".into(),
                Tone::Bad,
            );
            return;
        }
        let flat: Vec<i32> = points
            .iter()
            .flat_map(|at| (*at + 0.5).floor().as_ivec2().to_array())
            .collect();
        // What lies beyond a neighbour's buildings is no part of the order.
        let mut flat = flat;
        let free = self.world.road_before_border(&flat);
        let stopped = free * 2 < flat.len();
        flat.truncate(free * 2);
        let before = self.world.building_count();
        let code = match self.world.lay_road(&flat) {
            _ if free < 2 => -41,
            code if code >= 0 && stopped => -41,
            code => code,
        };
        let made = self.world.building_count().saturating_sub(before);
        self.placement_result = Some(if made > 0 { 0 } else { code });
        if made == 0 {
            self.refused += 1;
            self.tell(format!("{}.", refusal(37, code)), Tone::Bad);
            return;
        }
        self.record(json!({"op":"road","units":flat}));
        self.revision += 1;
        for at in &points {
            self.changed_foundation(37, 0, *at);
        }
        let reaches = self.world.road_joined_flat().last() == Some(&1);
        let (text, tone) = if code < 0 {
            let why = refusal(37, code).to_lowercase();
            (format!("{made} points of the road laid, then: {why}."), Tone::Info)
        } else if reaches {
            ("Road laid. It reaches the castle.".into(), Tone::Good)
        } else {
            (
                "Road laid. It does not reach the castle yet: workplaces on it still work at half pace."
                    .into(),
                Tone::Info,
            )
        };
        self.tell(text, tone);
    }

    /// The next click on the ground sets where the selected forester plants (main.ts `zone`).
    pub(crate) fn pick_zone(&mut self) {
        self.zone_pick = self.selected;
        self.tell(
            "Click the ground where the forester should plant (within 60 of it).".into(),
            crate::news::Tone::Info,
        );
    }

    /// The forester whose zone is being chosen: where it stands (map coordinates).
    pub(crate) fn picking_zone(&self) -> Option<Vec2> {
        self.zone_pick.map(|key| key.at)
    }

    /// Plants round `at` (map coordinates) from now on; None: round the forester itself.
    pub(crate) fn set_zone(&mut self, key: BuildingKey, at: Option<Vec2>) {
        let Some(index) = self.index_of(key) else {
            return;
        };
        let (x, y) = at.map_or((i32::MIN, 0), |at| {
            let away = (at - key.at).round().as_ivec2();
            (away.x, away.y)
        });
        let (text, tone) = if self.world.set_plant_zone(index, x, y) == 0 {
            // (the browser's order for "round the hut" is 0, 0)
            let (x, y) = if at.is_some() { (x, y) } else { (0, 0) };
            self.record(json!({"op":"zone","idx":index,"x":x,"y":y}));
            self.revision += 1;
            ("The forester will plant there.", crate::news::Tone::Good)
        } else {
            (
                "Too far from the forester: the planting zone must be within 60 of it.",
                crate::news::Tone::Bad,
            )
        };
        self.tell(text.into(), tone);
    }

    /// Lays a pen stroke (`pen::pieces`) as one batch.
    fn place_pieces(&mut self, build: BuildSelection, points: &[Vec2], closed: bool) {
        let pieces = crate::pen::pieces(build.kind, build.rotation, points, closed);
        if pieces.is_empty() {
            return;
        }
        let height = build
            .height
            .filter(|_| crate::placement::is_earthwork(build.kind));
        // Pieces on a neighbour's land are no part of the order: the other computers do not know that border.
        let beyond: Vec<bool> =
            pieces.chunks_exact(4).map(|piece| self.world.beyond_border(build.kind, piece[1], piece[2])).collect();
        let ordered: Vec<i32> =
            pieces.chunks_exact(4).zip(&beyond).filter(|(_, beyond)| !**beyond).flat_map(|(piece, _)| piece).copied().collect();
        let mut laid = self.world.place_batch_height(&ordered, ground_tools::in_units(height)).into_iter();
        let results: Vec<i32> =
            beyond.iter().map_while(|&beyond| if beyond { Some(-41) } else { laid.next() }).collect();
        self.placement_result = results.iter().copied().max();
        if self.placement_result.is_some_and(|result| result < 0) {
            self.refused += 1;
        }
        let (text, tone) = stroke_words(build.kind, &results);
        self.tell(text, tone);
        if self.placement_result.is_some_and(|result| result >= 0) {
            if self.journal.is_some() {
                let mut order = json!({"op":"batch","units":ordered});
                if height.is_some() {
                    order["h"] = json!(ground_tools::in_units(height));
                }
                self.record(order);
            }
            self.revision += 1;
            for (piece, result) in pieces.chunks_exact(4).zip(results) {
                if result >= 0 {
                    self.changed_foundation(
                        build.kind,
                        0,
                        Vec2::new(piece[1] as f32, piece[2] as f32),
                    );
                }
            }
        }
    }

    fn changed_foundation(&mut self, kind: u8, tier: u8, position: Vec2) {
        let margin = Vec2::splat(footprint_of(kind, tier) * 1.8 + 10.0);
        self.mark_ground_dirty(position, margin);
    }

    /// After a testing tool or the showcase reshaped the ground anywhere: the whole ground is
    /// drawn again.
    fn ground_changed_everywhere(&mut self) {
        self.world.take_terrain_box();
        self.mark_ground_dirty(Vec2::ZERO, Vec2::splat(crate::terrain::RADIUS + 3.0));
    }

    fn mark_ground_dirty(&mut self, position: Vec2, margin: Vec2) {
        let low = position - margin;
        let high = position + margin;
        self.foundation = Some(
            self.foundation
                .map_or((low, high), |(previous_low, previous_high)| {
                    (previous_low.min(low), previous_high.max(high))
                }),
        );
    }

    fn save(&mut self) {
        self.autosave = None;
        if let Some(journal) = &self.journal
            && let Err(error) = journal.sync()
        {
            error!("Could not flush native orders: {error}");
        }
        self.save_orders();
        if self.save.is_some() {
            self.catch_up();
            self.saved_revision = Some(self.revision);
            self.register.save();
            if let Some(campaign) = &mut self.campaign {
                campaign.saving(self.world.tick());
            }
            self.queued_save = Some(self.checkpoint());
            self.poll_save();
        }
    }

    /// The player's snapshot and, in a solo game, the neighbours saved beside it.
    pub(crate) fn checkpoint_path(&self) -> Option<&std::path::Path> {
        self.save.as_deref()
    }

    pub(crate) fn checkpoint(&self) -> (u64, Vec<u8>, Option<Vec<u8>>) {
        let tick = self.world.tick();
        (
            tick,
            self.world.snapshot(),
            self.campaign
                .as_ref()
                .map(|campaign| campaign.snapshot(tick)),
        )
    }

    /// Adds the two computer-run neighbours of a solo game, restored from beside the
    /// checkpoint or grown to the village's tick. A village that was saved in a room goes back there.
    pub fn start_campaign(&mut self) {
        if let Some(room) = self.save.as_deref().and_then(crate::save_library::room_of) {
            return self.enter_room(&room, &crate::net::own_id());
        }
        if !self.is_village() {
            return;
        }
        let seed = self.world.map_seed();
        let started = std::time::Instant::now();
        let mut campaign = crate::campaign::Campaign::empty(
            seed,
            &self.world,
            &format!("seed-{seed}"),
            "player",
        );
        let tick = self.world.tick();
        let restored = self
            .save
            .as_deref()
            .and_then(|save| crate::campaign::read_rivals(save).find_map(|bytes| campaign.restore(&bytes, tick)));
        if restored.is_none() {
            campaign.first_lords(&mut self.world);
            if tick > 0 {
                campaign.grow_to(&self.world, tick);
            }
        }
        campaign.meet(&mut self.world);
        info!(
            "Computer neighbours {} in {:.0} ms",
            campaign
                .rivals
                .iter()
                .map(|r| r.name)
                .collect::<Vec<_>>()
                .join(" and "),
            started.elapsed().as_secs_f64() * 1000.0
        );
        self.notes.push((
            format!(
                "These villages are run by the computer: {}. They grow, trade and raid like real players, and now and then another lord settles in the land.",
                campaign
                    .rivals
                    .iter()
                    .map(|r| r.name)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            crate::news::Tone::Info,
            tick,
            false,
        ));
        self.campaign = Some(campaign);
        self.revision += 1;
    }

    /// Puts the village in `room`, where the neighbours are other players. `me` is the player's id on the network.
    pub(crate) fn enter_room(&mut self, room: &str, me: &str) {
        if !self.is_village() {
            return;
        }
        let tick = self.world.tick();
        let mut campaign = crate::campaign::Campaign::of_room(self.world.map_seed(), &self.world, room, me);
        let known = self
            .save
            .as_deref()
            .and_then(|save| crate::campaign::read_rivals(save).find_map(|bytes| campaign.restore(&bytes, tick)))
            .is_some();
        info!(
            // (not its name: whoever has that can come in)
            "Into the room: {} other villages known{}",
            campaign.rivals.len(),
            if known || tick == 0 { "" } else { ", nothing kept of this one" }
        );
        self.campaign = Some(campaign);
        self.revision += 1;
    }

    pub(crate) fn take_notes(&mut self) -> Vec<(String, crate::news::Tone, u64, bool)> {
        std::mem::take(&mut self.notes)
    }

    fn poll_save(&mut self) {
        if self.save_job.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(job) = self.save_job.take()
        {
            self.finish_save(job);
        }
        if self.save_job.is_none()
            && let Some(path) = self.save.clone()
            && let Some((tick, bytes, rivals)) = self.queued_save.take()
        {
            self.save_status = Some(SaveStatus::Saving);
            self.save_job = Some(thread::spawn(move || {
                (tick, write_all(&path, &bytes, rivals.as_deref()))
            }));
        }
    }

    fn finish_save(&mut self, job: JoinHandle<SaveResult>) {
        self.save_status = Some(match job.join() {
            Ok((tick, Ok(()))) => {
                if let Some(campaign) = &mut self.campaign {
                    campaign.saved(tick);
                }
                SaveStatus::Saved(tick)
            }
            Ok((_, Err(error))) => {
                error!("Could not save checkpoint: {error}");
                SaveStatus::Failed
            }
            Err(_) => {
                error!("Checkpoint writer exited unexpectedly");
                SaveStatus::Failed
            }
        });
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(recording) = self.replay_recording.take()
            && let Err(error) = recording.finish_at(&self.world, self.revision)
        {
            warn!("{error}");
        }
        if let Some(journal) = &self.journal
            && let Err(error) = journal.sync()
        {
            error!("Could not flush final native orders: {error}");
        }
        if let Some(job) = self.save_job.take() {
            self.finish_save(job);
        }
        if self.save_at_exit
            && (self.saved_revision != Some(self.revision)
                || self.save_status == Some(SaveStatus::Failed))
        {
            self.catch_up();
            self.register.save();
            self.queued_save = Some(self.checkpoint());
        }
        if let Some(path) = self.save.as_deref()
            && let Some((_, bytes, rivals)) = self.queued_save.take()
            && let Err(error) = write_all(path, &bytes, rivals.as_deref())
        {
            error!("Could not save final checkpoint: {error}");
        }
        if self.save_at_exit {
            self.save_orders();
        }
    }
}

/// Writes the neighbours first: a checkpoint is never newer than the neighbours beside it
/// unless the second write fails, and then they are grown again on the next start.
pub(crate) fn write_all(path: &std::path::Path, snapshot: &[u8], rivals: Option<&[u8]>) -> io::Result<()> {
    if let Some(rivals) = rivals {
        crate::campaign::write_rivals(path, rivals)?;
    }
    write_checkpoint(path, snapshot)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SaveStatus {
    Saving,
    Saved(u64),
    Failed,
}

/// A ruin, known by what stood there and where (its index moves as others are rebuilt).
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct RuinKey {
    pub(crate) kind: u8,
    pub(crate) tier: u8,
    pub(crate) at: Vec2,
}

impl RuinKey {
    pub(crate) fn of(ruin: &[f32]) -> Self {
        Self {
            kind: ruin[3] as u8,
            tier: ruin[4] as u8,
            at: Vec2::new(ruin[0], ruin[1]),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct BuildingKey {
    pub(crate) kind: u8,
    at: Vec2,
}

struct WallUndo {
    key: BuildingKey,
    birth: u32,
    change: WallChange,
}

enum WallChange {
    Option(u8, bool),
    Garrison(u32, u32),
}

impl BuildingKey {
    fn of(building: &[f32]) -> Self {
        Self {
            kind: building[0] as u8,
            at: Vec2::new(building[2], building[3]),
        }
    }

    fn at_index(world: &World, index: usize, building: &[f32]) -> Self {
        let mut key = Self::of(building);
        if key.kind == game_core::SITE {
            key.kind = world.planned_kind(index as u32).unwrap_or(key.kind);
        }
        key
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct BuildSelection {
    kind: u8,
    rotation: u8,
    /// The height an earthwork is raised or lowered to (None: 2.2 up or down).
    height: Option<i32>,
}

/// Why a building cannot go where it was tried (`World::can_place` and `place` codes below zero).
pub(crate) fn refusal(kind: u8, code: i32) -> &'static str {
    match code {
        -2 if matches!(kind, 23 | 24 | 35 | 37 | 38) => "Outside the map you can build on",
        -2 => "Outside your village border: build more to grow it",
        -3 => "Something is in the way",
        -4 => "Too close to water",
        -5 => "Ground is too steep",
        -6 => "Not enough resources",
        -7 => "Must stand beside a deposit (V shows them)",
        -8 => "Must stand near forest",
        -16 if kind == 35 => "Choose a shore with enough open water for the pier",
        -16 => "Needs water beside it: a river, lake or moat",
        -21 => "Two points of the road are too far apart",
        -24 => "A patch to level is 3 to 14 wide",
        -25 => "No dry ground round it to level to: the patch is in water",
        -26 => "A building stands in it",
        -17 => "An ore or stone deposit is in the way",
        -18 if kind == 38 => "No water to bridge here: click closer to a moat, river or lake",
        -19 if kind == 38 => "Too wide for a footbridge: bridges of better tiers span more",
        -20 => "A gate must stand in a wall: click a wall piece",
        -27 => "Too far out. Lay a road here first.",
        -33 => "One village has one cloth hall",
        -41 if matches!(kind, 37 | 38) => "A neighbour has built there",
        -41 => "That land belongs to a neighbour",
        -104 => "Building is paused during battle",
        _ => "Cannot build here",
    }
}

/// Why the ground cannot be painted (painttool.ts `ERRORS`).
fn paint_refusal(code: i32) -> &'static str {
    match code {
        -2 => "Only your own land can be painted: keep the whole stroke inside the border.",
        -24 => "That is too big to paint in one go.",
        -30 => "This village holds as much paint as it can: paint over old strokes or wipe some.",
        _ => "That cannot be painted.",
    }
}

#[derive(Resource, Default)]
pub(crate) struct DeveloperWindowTitle;

pub struct SessionPlugin;

impl Plugin for SessionPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Time::<Fixed>::from_hz(TICKS_PER_SECOND))
            .init_resource::<Lineup>()
            .add_systems(
                PreUpdate,
                (controls, build_controls)
                    .chain()
                    .after(crate::key_bindings::BindingsInput)
                    .after(crate::battle_controls::BattleInput)
                    .after(crate::field_pointer::PointAtArmies)
                    .run_if(crate::close_camera::strategy_controls),
            )
            .add_systems(FixedUpdate, step)
            .add_systems(
                Update,
                (
                    poll_background_jobs,
                    draw_lineup.in_set(crate::figure::FillCrowd),
                    update_title.run_if(resource_exists::<DeveloperWindowTitle>),
                )
                    .chain(),
            );
    }
}

fn poll_background_jobs(
    session: Option<NonSendMut<Session>>,
    roster: Option<Res<crate::villagers::Roster>>,
    mut news: ResMut<crate::news::News>,
) {
    if let Some(mut session) = session {
        let session = &mut *session;
        if let Some(recording) = &mut session.replay_recording {
            recording.capture(&session.world, session.revision);
        }
        session.film_the_fights();
        session.install_navigation();
        session.look_ahead();
        session.breathe();
        session.poll_save();
        if std::mem::take(&mut session.new_chronicle) {
            news.begin_again();
        }
        if !session.loaded_events.is_empty() {
            let loaded = std::mem::take(&mut session.loaded_events);
            news.record_events(&loaded, false);
        }
        let people = session.hear_of_people(roster.as_ref().map_or(&[], |roster| &roster.rows));
        if !session.events.is_empty() {
            let events = std::mem::take(&mut session.events);
            news.record_events(&events, true);
        }
        for line in people {
            news.tell(line.text, line.tone, session.world.tick(), line.quiet);
        }
        let (bought, tick) = (session.world.last_report_bought(), session.world.tick());
        news.record_battle(&session.world.last_report(), bought, tick);
        for (text, tone, tick, answer) in session.take_notes() {
            news.say(text, tone, tick, answer);
        }
    }
}

fn controls(
    keys: Res<crate::key_bindings::StrategyKeys>,
    session: Option<NonSendMut<Session>>,
    help: Res<crate::help::HelpState>,
    menu: Res<crate::construction::ConstructionMenu>,
    game_menu: Option<Res<crate::menu::GameMenu>>,
) {
    if help.is_open() || menu.is_open() || game_menu.is_some_and(|m| m.is_open()) {
        return;
    }
    let Some(mut session) = session else { return };
    if session.is_replay() {
        return;
    }
    if keys.just_pressed(KeyCode::Space) {
        session.running = !session.running;
    }
    if !session.running && keys.just_pressed(KeyCode::Period) {
        session.step();
    }
    if keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight])
        && keys.just_pressed(KeyCode::KeyS)
    {
        session.save();
    }
}

fn build_controls(
    keys: Res<crate::key_bindings::StrategyKeys>,
    raw_keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    scene: Res<WorldScene>,
    help: Res<crate::help::HelpState>,
    mut menu: ResMut<crate::construction::ConstructionMenu>,
    battle: Res<crate::battle_controls::BattleControls>,
    session: Option<NonSendMut<Session>>,
    mut pen: ResMut<crate::pen::Pen>,
    (time, pointed): (Res<Time<Real>>, Res<crate::field_pointer::Pointed>),
    mut wall_stroke: Local<Option<(Vec2, Vec<usize>)>>,
) {
    let Some(mut session) = session else { return };
    if help.captures_input() || menu.captures_input() || !session.is_village() || session.is_replay() {
        pen.start = None;
        *wall_stroke = None;
        // A stroke over the ground ends where the button is let go, over the interface too.
        if !mouse.pressed(MouseButton::Left) {
            session.end_stroke(None);
        }
        return;
    }
    if session.brush.is_none() || keys.just_pressed(KeyCode::Escape) {
        // (an area that was being dragged out is dropped, the paint of a brush stays)
        session.brush = None;
        session.end_stroke(None);
    }
    if session.wall_brush.is_some() {
        // By its letter: Z is not in the same place on every keyboard.
        if raw_keys.just_pressed(crate::key_bindings::lettered(KeyCode::KeyZ))
            && keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight])
        {
            session.undo_wall_stroke();
            *wall_stroke = None;
            return;
        }
        if keys.just_pressed(KeyCode::Escape) {
            session.choose_wall_brush(None);
            *wall_stroke = None;
            return;
        }
        for (index, key) in [
            KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4,
            KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8,
        ].into_iter().enumerate() {
            if keys.just_pressed(key) {
                session.choose_wall_brush(Some(crate::walls::BRUSHES[index].0));
                *wall_stroke = None;
            }
        }
        if !mouse.pressed(MouseButton::Left) {
            if wall_stroke.take().is_some() {
                session.end_wall_stroke();
            }
            return;
        }
        let at = window.cursor_position()
            .and_then(|cursor| camera.0.viewport_to_world(camera.1, cursor).ok())
            .and_then(|ray| scene.ground().pick(ray))
            .map(|at| at + scene.ground().origin());
        if let Some(at) = at {
            if mouse.just_pressed(MouseButton::Left) && !battle.consumed_click {
                session.begin_wall_stroke();
                *wall_stroke = Some((at, Vec::new()));
            }
            if let Some((previous, visited)) = wall_stroke.as_mut()
                && (mouse.just_pressed(MouseButton::Left) || previous.distance_squared(at) > 0.01)
            {
                let remove = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
                session.paint_wall_segment(*previous, at, visited, remove);
                *previous = at;
            }
        }
        return;
    }
    *wall_stroke = None;
    let drawing = session
        .build
        .filter(|build| crate::pen::spacing(build.kind).is_some());
    let road = session
        .build
        .is_some_and(|build| build.kind == crate::placement::ROAD);
    if drawing.is_none() && !road && (pen.start.is_some() || !pen.path.is_empty()) {
        pen.reset();
    }
    // 1..9 choose the buildings in catalog order, as in the browser (the cards show the key).
    for (n, key) in [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
    ]
    .into_iter()
    .enumerate()
    {
        if keys.just_pressed(key)
            && let Some(kind) = menu.hotkey_kind(n + 1)
        {
            session.choose_known(kind);
        }
    }
    // Esc first lets go of a path being drawn, then of the building.
    if keys.just_pressed(KeyCode::Escape) {
        session.rally_pick = None;
        session.zone_pick = None;
    }
    if keys.just_pressed(KeyCode::Escape) && !pen.path.is_empty() {
        pen.reset();
    } else if keys.just_pressed(KeyCode::Escape) {
        pen.reset();
        session.build = None;
        session.brush = None;
        session.placement_result = None;
        session.selected = None;
        session.ruin = None;
        session.place = None;
        session.building_notice = "";
    }
    if let Some(build) = session.build.as_mut()
        && keys.just_pressed(KeyCode::KeyR)
    {
        build.rotation = (build.rotation + 1) % 8;
    }
    if session.height_in_hand().is_some() {
        for (key, by) in [(KeyCode::PageUp, 1), (KeyCode::PageDown, -1)] {
            if keys.just_pressed(key) {
                session.step_height(by);
            }
        }
        if keys.just_pressed(KeyCode::Home) {
            session.set_height(None);
        }
    }
    if let Some(mut brush) = session.brush.filter(|_| !session.is_painting()) {
        let before = brush;
        if keys.just_pressed(KeyCode::KeyR) {
            brush.next_size();
        }
        for (key, larger) in [(KeyCode::BracketLeft, false), (KeyCode::BracketRight, true)] {
            if keys.just_pressed(key) {
                brush.resize(larger);
            }
        }
        if brush != before {
            session.set_brush(brush);
        }
    }
    let free = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    if let Some(build) = drawing
        && pen.shape == crate::pen::Shape::Path
    {
        if keys.just_pressed(KeyCode::Enter) && pen.path.len() >= 2 {
            let corners = std::mem::take(&mut pen.path);
            session.place_pieces(build, &corners, false);
            pen.reset();
        }
        if keys.just_pressed(KeyCode::Backspace) {
            pen.path.pop();
        }
    }
    if road {
        if keys.just_pressed(KeyCode::Enter) && pen.path.len() >= 2 {
            let corners = std::mem::take(&mut pen.path);
            session.lay_road(&corners);
            pen.reset();
        }
        if keys.just_pressed(KeyCode::Backspace) {
            pen.path.pop();
            if pen.path.is_empty() {
                pen.reset();
            }
        }
    }
    let released = if !mouse.pressed(MouseButton::Left) {
        pen.start.take()
    } else {
        None
    };
    let pressed = mouse.just_pressed(MouseButton::Left) && !battle.consumed_click;
    let pick = || {
        let cursor = window.cursor_position()?;
        let ray = camera.0.viewport_to_world(camera.1, cursor).ok()?;
        Some((cursor, scene.ground().pick(ray)?, ray))
    };
    // A stroke of paint or trees goes on while the button is held.
    if session.is_painting() && !pressed {
        let at = pick().map(|(_, at, _)| at);
        if let Some(at) = at {
            session.drag_stroke(at);
        }
        if !mouse.pressed(MouseButton::Left) {
            session.end_stroke(at);
        }
        return;
    }
    if !pressed && released.is_none() {
        return;
    }
    let Some((cursor, at, ray)) = pick() else {
        return;
    };
    if let Some((start, start_cursor)) = released
        && let Some(build) = drawing
    {
        // A drag lays the line or figure; a click lays one piece (a figure needs a drag).
        if cursor.distance_squared(start_cursor) > 64.0 {
            pen.start = Some((start, start_cursor));
            if let Some((corners, closed)) = pen.outline(at, free) {
                session.place_pieces(build, &corners, closed);
            }
            pen.start = None;
        } else if !pen.shape.is_figure() {
            session.place(start, build);
        }
        return;
    }
    if !pressed {
        return;
    }
    if let Some(which) = session.rally_pick.take() {
        session.set_rally(which, at + scene.ground().origin());
        return;
    }
    if let Some(key) = session.zone_pick.take() {
        session.set_zone(key, Some(at + scene.ground().origin()));
        return;
    }
    // An army under the pointer is chosen instead (selection_box.rs).
    if pointed.0.is_some() {
        return;
    }
    // Shift+click chooses several buildings; with an army chosen it sends that army instead.
    let origin = scene.ground().origin();
    if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight])
        && session.build.is_none()
        && session.brush.is_none()
        && menu.army_selection().next().is_none()
        && session.toggle_in_group(at + origin, ray, origin)
    {
        return;
    }
    if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) {
        menu.order_march(&mut session, at + scene.ground().origin());
    } else if let Some(build) = drawing {
        if pen.shape != crate::pen::Shape::Path {
            pen.start = Some((at, cursor));
            return;
        }
        // A click adds a corner; a click on the first corner closes the path and builds it, and a
        // quick second click on the last corner builds it open.
        let now = time.elapsed_secs_f64();
        if crate::pen::closes_path(&pen.path, at, crate::pen::CLOSE_WITHIN) {
            let corners = std::mem::take(&mut pen.path);
            session.place_pieces(build, &corners, true);
            pen.reset();
            return;
        }
        if let Some((when, last)) = pen.last_click
            && now - when < 0.4
            && last.distance(at) < 2.5
            && pen.path.len() >= 2
        {
            let corners = std::mem::take(&mut pen.path);
            session.place_pieces(build, &corners, false);
            pen.reset();
            return;
        }
        let corner = match pen.path.last() {
            Some(&last) if !free => crate::pen::snap45(last, at),
            _ => at,
        };
        pen.path.push(corner);
        pen.last_click = Some((now, at));
    } else if road {
        // Each click adds a point. A click on a node or a road ends it, and so does a quick
        // second click on the same spot.
        let (point, joined) = crate::placement::road_point(&session.world, at);
        let now = time.elapsed_secs_f64();
        let again = pen.last_click.is_some_and(|(when, last)| {
            now - when < 0.35 && last.distance(point) < 4.0
        });
        if pen.path.is_empty() {
            pen.joined = joined;
            pen.path.push(point);
        } else if !again {
            pen.path.push(point);
        }
        pen.last_click = Some((now, point));
        if pen.path.len() >= 2 && (again || joined) {
            let corners = std::mem::take(&mut pen.path);
            session.lay_road(&corners);
            pen.reset();
        }
    } else if let Some(build) = session.build {
        session.place(at, build);
    } else if session.brush.is_some() {
        let across = camera.1.right();
        session.begin_stroke(at, Vec2::new(across.x, across.z).normalize_or(Vec2::X));
    } else {
        let origin = scene.ground().origin();
        session.select_building(at + origin, ray, origin);
        if session.inspect_building().is_none()
            && let Some(index) = session.rival_at(at + origin)
        {
            menu.open_neighbour(index, &mut session);
            let name = session.rivals()[index].name;
            session.tell(
                format!("{name}'s village: trade, talk or march on it from the Neighbours page."),
                crate::news::Tone::Info,
            );
        }
    }
}

fn step(session: Option<NonSendMut<Session>>) {
    if let Some(mut session) = session
        && session.running
    {
        session.step();
    }
}

/// The main colour of the village's flag, which its soldiers and their banners wear.
pub(crate) fn friend_colour(world: &World) -> u32 {
    crate::flag::Flag::unpack(world.style()).map_or(0x2f5fa8, |flag| {
        crate::flag::PALETTE[usize::from(flag.c1) % 16]
    })
}

/// The Crown's tag among the villages.
pub(crate) const CROWN: i32 = game_core::CROWN;
pub(crate) const CHURCH: i32 = -3;
pub(crate) const HARBOUR: i32 = -4;
pub(crate) const DEN: i32 = game_core::GUILD;
pub(crate) const FORT: i32 = -6;
/// What the soldiers of the computer neighbours and of the Crown wear without a flag of their own
/// (main.ts: the `Village`s it makes).
const LIVERIES: [u32; 8] = [0xb03030, 0xb08030, 0x6a3d8a, 0x2f7a4a, 0x2f7d8c, 0x8a4a2a, 0x70707a, 0xa04070];
const ROYAL: u32 = 0xd4af37;
const PAPAL: u32 = 0xf2ead0;
const GUILD: u32 = 0x1f6f78;
const THIEVES: u32 = 0x4a1c20;
const COMPANIES: u32 = 0x7a1f1a;

/// The colours of the two sides in a fight (army.ts `friend` and `foe`): the village's soldiers
/// wear its flag's main colour; raiders are bandits in brown, a neighbour's soldiers its colour.
#[derive(Clone, Copy)]
pub(crate) struct SideColours {
    friend: u32,
    foe: u32,
    /// The flags on their shields (`Look::arms`).
    arms: [u32; 2],
}

/// What came of a stroke of walls, moat or road pieces: how many were laid, and why others were
/// not (main.ts `penCommit`).
fn stroke_words(kind: u8, results: &[i32]) -> (String, crate::news::Tone) {
    use crate::news::Tone;
    const NO_MATERIALS: i32 = -6;
    let laid = results.iter().filter(|&&result| result >= 0).count();
    let unpaid = results.iter().filter(|&&result| result == NO_MATERIALS).count();
    let blocked = results.len() - laid - unpaid;
    if laid == 0 {
        let text = if unpaid > 0 { "Not enough resources." } else { "Nothing could be built there." };
        return (text.into(), Tone::Bad);
    }
    let name = crate::village_report::tier_name(kind, 0).to_lowercase();
    let rest = match (blocked, unpaid) {
        (0, 0) => String::new(),
        (blocked, 0) => format!(" ({blocked} had no room)"),
        (0, unpaid) => format!(" (you ran out of materials for {unpaid} more)"),
        (blocked, unpaid) => {
            format!(" ({blocked} had no room, and you ran out of materials for {unpaid} more)")
        }
    };
    let tone = if blocked + unpaid > 0 { Tone::Info } else { Tone::Good };
    (format!("Built: {name} × {laid}{rest}."), tone)
}

#[cfg(test)]
#[test]
fn a_stroke_tells_what_was_laid_and_why_not_all() {
    let words = |results: &[i32]| stroke_words(2, results).0;
    assert!(words(&[4, 5, 6]).ends_with("× 3."));
    assert!(words(&[4, -1, -6, -6]).ends_with(
        "× 1 (1 had no room, and you ran out of materials for 2 more)."
    ));
    assert_eq!(words(&[-6, -1]), "Not enough resources.");
    assert_eq!(words(&[-1]), "Nothing could be built there.");
}

/// How far from its hall a village may have built.
pub(crate) fn land_reach(tag: i32, world: &World) -> f32 {
    match tag {
        CROWN => 270.0,
        CHURCH => 145.0,
        HARBOUR => 345.0, // (its moles)
        DEN => 62.0,
        FORT => 128.0,
        _ => (world.build_radius() as f32).max(120.0),
    }
}

impl Session {
    /// The villages besides the player's, and at the end the royal city, that of the Church, the Great Harbour, the thieves' den and the mercenaries' fortress, each with its tag.
    pub(crate) fn other_places(&self) -> Vec<(i32, &World)> {
        let rivals = self.rivals().iter().map(|rival| (rival.tag, &*rival.world));
        let cities = [(CROWN, self.royal_city()), (CHURCH, self.holy_city()), (HARBOUR, self.harbour_city()), (DEN, self.thieves_den()), (FORT, self.fortress())];
        rivals.chain(cities.into_iter().filter_map(|(tag, city)| Some((tag, city?)))).collect()
    }

    /// Why something cannot be built here (`refusal`), with the name of whoever holds the land.
    pub(crate) fn refusal_at(&self, kind: u8, code: i32, at: Vec2) -> String {
        let holder = (code == -41).then(|| self.world.held_by(at.x, at.y)).flatten();
        match holder.and_then(|tag| self.rivals().iter().find(|rival| rival.tag == tag)) {
            Some(rival) if !matches!(kind, 37 | 38) => format!("That land belongs to {}", rival.name),
            _ => refusal(kind, code).into(),
        }
    }

    /// The villages of whose land some lies within `reach` of a spot on the map, the player's own
    /// first, each with its tag.
    pub(crate) fn places_near(&self, at: Vec2, reach: f32) -> Vec<(i32, &World)> {
        let near = |(tag, world): &(i32, &World)| {
            let hall = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
            hall.distance(at) < reach + land_reach(*tag, world)
        };
        std::iter::once((self.my_tag(), &self.world))
            .chain(self.other_places().into_iter().filter(near))
            .collect()
    }

    /// The rows that `of` gives for each of those villages, the player's own first.
    pub(crate) fn rows_near(
        &self,
        at: Vec2,
        reach: f32,
        of: impl Fn(&World) -> Vec<f32>,
    ) -> Vec<f32> {
        self.places_near(at, reach).into_iter().flat_map(|(_, world)| of(world)).collect()
    }

    /// What the soldiers of the village with this tag wear; none for bandits.
    pub(crate) fn livery(&self, tag: i32) -> Option<u32> {
        let own = |world: &World| {
            crate::flag::Flag::unpack(world.style())
                .map(|flag| crate::flag::PALETTE[usize::from(flag.c1) % 16])
        };
        if tag == self.my_tag() {
            return Some(friend_colour(&self.world));
        }
        if tag == CROWN {
            return Some(self.royal_city().and_then(own).unwrap_or(ROYAL));
        }
        if tag == CHURCH {
            return Some(PAPAL);
        }
        if tag == HARBOUR {
            return Some(GUILD);
        }
        if tag == DEN {
            return Some(THIEVES);
        }
        if tag == FORT {
            return Some(COMPANIES);
        }
        let n = self.rivals().iter().position(|rival| rival.tag == tag)?;
        Some(own(&self.rivals()[n].world).unwrap_or(LIVERIES[n % LIVERIES.len()]))
    }

    /// The flag of the village with this tag as the soldiers have it on their shields, or 0 for one without.
    pub(crate) fn arms(&self, tag: i32) -> u32 {
        let style = if tag == self.my_tag() {
            self.world.style()
        } else if tag == CROWN {
            self.royal_city().map_or(0, World::style)
        } else {
            self.rivals().iter().find(|rival| rival.tag == tag).map_or(0, |rival| rival.world.style())
        };
        crate::flag::Flag::unpack(style).map_or(0, |_| style)
    }

    pub(crate) fn colours_at(&self, tag: i32, world: &World) -> SideColours {
        let mut colours = SideColours::of(world);
        colours.friend = self.livery(tag).unwrap_or(colours.friend);
        let foe = match world.battle_tag() {
            0 => SideColours::BANDITS,
            tag => self.livery(tag).unwrap_or(0xb02a2a),
        };
        colours.foe = pick_foe(colours.friend, foe);
        colours.arms = [tag, world.battle_tag()].map(|tag| self.arms(tag));
        colours
    }

    /// The colours of the two sides in the player's own village.
    pub(crate) fn colours(&self) -> SideColours {
        self.colours_at(self.my_tag(), &self.world)
    }
}

impl SideColours {
    const BANDITS: u32 = 0x4a3a2a;

    fn of(world: &World) -> Self {
        let friend = friend_colour(world);
        let wanted = if world.battle_tag() == 0 {
            Self::BANDITS
        } else {
            0xb02a2a
        };
        Self {
            friend,
            foe: pick_foe(friend, wanted),
            arms: [crate::flag::Flag::unpack(world.style()).map_or(0, |_| world.style()), 0],
        }
    }
}

fn colour_distance(a: u32, b: u32) -> f32 {
    let channel = |c: u32, shift: u32| ((c >> shift) & 255) as f32;
    [16, 8, 0]
        .iter()
        .map(|&shift| (channel(a, shift) - channel(b, shift)).powi(2))
        .sum::<f32>()
        .sqrt()
}

/// fight.ts `pickFoe`: the attackers' colour, unless it is too close to the defenders' to tell apart.
fn pick_foe(defenders: u32, wanted: u32) -> u32 {
    [wanted, 0xb02a2a, 0xe0c030, 0x202020, 0xffffff]
        .into_iter()
        .find(|&c| colour_distance(c, defenders) > 90.0)
        .unwrap_or(wanted)
}

/// How a soldier of `kind` on `side` (0 the village, 1 the attackers) looks, as the browser's
/// ArmyView.look: the village's soldiers in its colour, bandits with hoods and axes.
pub(crate) fn soldier_look(side: u8, kind: u8, seed: f32, colours: SideColours) -> crate::figure::Look {
    use crate::{
        figure::{Look, hat, tool},
        wardrobe::{self, Wear},
    };
    let (colour, arms) = if side == 0 { (colours.friend, colours.arms[0]) } else { (colours.foe, colours.arms[1]) };
    let who = wardrobe::someone(seed);
    match kind {
        0..=3 | 7 if side == 1 && colours.foe == SideColours::BANDITS => wardrobe::outlaw(kind, who),
        0..=3 | 7 => wardrobe::soldier(kind, colour, arms, who),
        // militia: villagers with pitchforks
        _ => {
            let n = usize::from(who);
            Look {
                who,
                body: wardrobe::DYES[n % 9],
                legs: wardrobe::HOSE[n / 9 % 4],
                skin: wardrobe::SKINS[n / 4 % 5],
                hat: [Some(hat::CAP), Some(hat::STRAW), Some(hat::HOOD), Some(hat::FELT)][n / 3 % 4],
                wear: [Wear::Plain, Wear::Jerkin][n / 2 % 2],
                tool: tool::FORK,
                ..Default::default()
            }
        }
    }
}

/// One of a guild in arms: a padded coat in the colours of the town, a kettle hat and a goedendag.
pub(crate) fn guildsman_look(seed: f32, colours: SideColours) -> crate::figure::Look {
    use crate::{figure::tool, wardrobe};
    let look = wardrobe::soldier(0, colours.friend, colours.arms[0], wardrobe::someone(seed));
    crate::figure::Look { tool: tool::GOEDENDAG, shield: None, ..look }
}

/// The `figures` start panel: villagers and every kind of soldier of both sides in rows where the
/// camera looked when they came, facing it, and before them everything that people do, seen from
/// the side.
#[derive(Resource, Default)]
pub(crate) struct Lineup(pub bool, pub Option<Vec2>);

fn draw_lineup(
    lineup: Res<Lineup>,
    session: Option<NonSend<Session>>,
    time: Res<Time>,
    scene: Res<WorldScene>,
    camera: Option<Single<(&Transform, &crate::camera::Orbit), With<Camera3d>>>,
    mut crowd: ResMut<crate::figure::Crowd>,
    mut stand: Local<Option<(Vec2, Vec2)>>,
) {
    use crate::figure::Pose;
    let (true, Some(session), Some(camera)) = (lineup.0, session, camera) else {
        *stand = None;
        return;
    };
    // (they come along when the camera goes somewhere else, and stay put while it goes round them)
    let wanted = lineup.1.unwrap_or(camera.1.centre().xz());
    let (centre, toward) = match *stand {
        Some(stand) if stand.0.distance(wanted) < 40.0 => stand,
        _ => *stand.insert((wanted, (camera.0.translation.xz() - wanted).normalize_or(Vec2::Y))),
    };
    let across = toward.perp();
    let villagers = crate::villagers::variants();
    let mut soldiers = Vec::new();
    let colours = SideColours::of(&session.world);
    for side in [0u8, 1] {
        for kind in [0u8, 1, 2, 7, 6, 3] {
            soldiers.push((
                soldier_look(side, kind, kind as f32 + 0.3, colours),
                Pose::Idle,
                1.0,
            ));
        }
    }
    soldiers.push((soldier_look(0, 0, 4.1, colours), Pose::Walk, 1.0));
    soldiers.extend([(5.3, Pose::Idle), (6.9, Pose::Fight), (8.1, Pose::Walk)].map(|(seed, pose)| (guildsman_look(seed, colours), pose, 1.0)));
    soldiers.push((soldier_look(1, 2, 2.7, colours), Pose::Fight, 1.0));
    let t = time.elapsed_secs();
    for (row, depth) in [(villagers, 0.0f32), (soldiers, 4.0)] {
        draw_row(
            &mut crowd,
            &scene,
            row,
            centre - toward * depth,
            toward,
            across,
            t,
        );
    }
    if lineup.1.is_none() {
        for (row, women) in [false, true].into_iter().enumerate() {
            let line = centre + toward * (3.0 + 3.0 * row as f32);
            for (i, mut draw) in deeds(women, t).into_iter().enumerate() {
                let at = line + across * (i as f32 - 7.5) * 1.7;
                draw.at = at.extend(scene.ground().height(at).unwrap_or(0.0)).xzy();
                draw.yaw = across.x.atan2(across.y) + if i % 2 == 0 { 0.0 } else { 0.6 };
                crowd.people.push(draw);
            }
        }
    }
}

/// Somebody in the middle of everything that people do.
fn deeds(woman: bool, t: f32) -> Vec<crate::figure::Draw> {
    use crate::figure::{Draw, Pose, tool};
    let (person, _, _) = crate::villagers::variants().swap_remove(if woman { 3 } else { 0 });
    let deed = |pose: Pose, tool: u8, phase: f32, speed: f32| {
        let mut draw = Draw { pose, phase, speed, look: person, scale: 1.0, ..default() };
        draw.look.tool = tool;
        draw
    };
    let quarter = std::f32::consts::FRAC_PI_2;
    let blow = 1.0 - (t * 0.8).fract();
    vec![
        deed(Pose::Idle, 0, t, 0.0),
        deed(Pose::Walk, 0, 0.0, 1.3),
        deed(Pose::Walk, 0, quarter, 1.3),
        deed(Pose::Walk, 0, t * 4.0, 1.3),
        deed(Pose::Walk, 0, t * 9.0, 4.2),
        deed(Pose::Walk, tool::SACK, t * 3.6, 1.1),
        deed(Pose::Work, 0, t, 0.0),
        deed(Pose::Work, tool::HAMMER, t, 0.0),
        deed(Pose::Work, tool::AXE, t, 0.0),
        deed(Pose::Work, tool::HOE, t, 0.0),
        deed(Pose::Work, tool::FORK, t, 0.0),
        deed(Pose::Sit, 0, t, 0.0),
        Draw { swing: Some(blow), ..deed(Pose::Fight, tool::SWORD, t, 0.0) },
        Draw { swing: Some(blow), ..deed(Pose::Fight, tool::SPEAR, t, 0.0) },
        deed(Pose::Fight, tool::BOW, t, 0.0),
        deed(Pose::Fight, tool::CROSSBOW, t, 0.0),
    ]
}

/// A row of figures across `centre`, each facing along `toward`.
fn draw_row(
    crowd: &mut crate::figure::Crowd,
    scene: &WorldScene,
    row: Vec<(crate::figure::Look, crate::figure::Pose, f32)>,
    centre: Vec2,
    toward: Vec2,
    across: Vec2,
    t: f32,
) {
    use crate::figure::{Draw, Pose};
    let count = row.len() as f32;
    for (i, (look, pose, scale)) in row.into_iter().enumerate() {
        let spacing = if look.mounted { 2.4 } else { 1.4 };
        let at = centre + across * (i as f32 - (count - 1.0) * 0.5) * spacing;
        let height = scene.ground().height(at).unwrap_or(0.0);
        crowd.people.push(Draw {
            at: at.extend(height).xzy(),
            yaw: toward.x.atan2(toward.y),
            pose,
            phase: if pose == Pose::Walk {
                t * 4.0
            } else {
                t + i as f32
            },
            speed: if pose == Pose::Walk { 1.4 } else { 0.0 },
            look,
            scale,
            swing: None,
        });
    }
}

#[derive(PartialEq, Eq)]
struct TitleState {
    running: bool,
    tick: u64,
    save: Option<SaveStatus>,
    build: Option<BuildSelection>,
    brush: Option<Brush>,
    placement_result: Option<i32>,
}

fn update_title(
    session: Option<NonSend<Session>>,
    menu: Res<crate::construction::ConstructionMenu>,
    mut window: Single<&mut Window>,
    mut previous: Local<Option<TitleState>>,
) {
    let Some(session) = session else { return };
    let state = TitleState {
        running: session.running,
        tick: session.world.tick(),
        save: session.save_status,
        build: session.build,
        brush: session.brush,
        placement_result: session.placement_result,
    };
    if previous.as_ref() == Some(&state) {
        return;
    }
    let playback = if state.running { "Running" } else { "Paused" };
    let save = match session.save_status {
        Some(SaveStatus::Saving) => " · Saving".into(),
        Some(SaveStatus::Saved(tick)) => format!(" · Saved tick {tick}"),
        Some(SaveStatus::Failed) => " · Save failed".into(),
        None if session.save.is_some() => " · Ctrl+S save".into(),
        None => String::new(),
    };
    let build = match (session.build, session.brush) {
        (Some(build), _) => {
            let work = session.world.build_work(build.kind);
            let result = match session.placement_result {
                Some(code) if code < 0 => format!(" · {}", refusal(build.kind, code)),
                Some(_) if work != 0 => " · Construction started".into(),
                Some(_) => " · Built".into(),
                None => String::new(),
            };
            let rotation = if build.kind == 24 {
                format!("Width {} · R widen", build.rotation + 1)
            } else if build.kind == 38 {
                "Snaps to the banks".into()
            } else {
                format!("{}° · R rotate", u16::from(build.rotation) * 45)
            };
            let guide = if build.kind == 38 {
                "Click near water to build"
            } else if crate::pen::spacing(build.kind).is_some() {
                "Draw with the pen below · Alt any angle"
            } else {
                "Click to build"
            };
            let time = if work == 0 {
                String::new()
            } else {
                format!(" · About {} s with three builders", work.div_ceil(3))
            };
            format!(
                " · {} · {rotation}{time} · {guide} · Esc cancel{result}",
                menu.name(build.kind)
            )
        }
        (None, Some(brush)) => {
            let height = match brush.kind {
                BrushKind::Level { height: Some(height) } => {
                    format!(" to {:.1}", ground_tools::in_units(Some(height)))
                }
                _ => String::new(),
            };
            let size = if brush.area { "Area".into() } else { format!("{} wide", brush.radius) };
            format!(" · {}{height} · {size} · Esc cancel", brush.name())
        }
        (None, None) if matches!(session.kind, WorldKind::Village) => {
            " · B build · 1 House · 2 Farm · 3 Storehouse · 4 Well".into()
        }
        (None, None) => String::new(),
    };
    window.title = format!(
        "Belfry · {playback} · Tick {} · Space play/pause · N step{save}{build}",
        state.tick
    );
    *previous = Some(state);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_strokes_use_browser_spacing_angles_and_endpoints() {
        use crate::pen::{pieces, snap45};
        assert_eq!(
            pieces(24, 2, &[Vec2::new(0.0, -0.5), Vec2::new(8.7, -0.5)], false),
            [24, 0, 0, 2, 24, 4, 0, 2, 24, 9, 0, 2],
        );
        let end = snap45(Vec2::ZERO, Vec2::new(9.0, 8.0));
        assert_eq!(
            pieces(2, 0, &[Vec2::ZERO, end], false),
            [2, 0, 0, 7, 2, 4, 4, 7, 2, 9, 9, 7],
        );
        let long = pieces(2, 0, &[Vec2::ZERO, Vec2::new(3000.0, 0.0)], false);
        assert_eq!(long.len(), 1600);
        assert_eq!(&long[1596..], &[2, 2394, 0, 0]);
    }

    #[test]
    fn a_stroke_paints_along_the_drag_and_counts_as_one_change() {
        let mut session = Session::new(World::new(24_718_116_680_949, 0, -300), None);
        session.choose_ground_tool(ground_tools::PAINT);
        let brush = session.brush().unwrap();
        session.set_brush(Brush { kind: BrushKind::Paint(4), radius: 2, ..brush });
        let before = session.revision();
        session.begin_stroke(Vec2::new(10.0, 10.0), Vec2::X);
        session.drag_stroke(Vec2::new(22.0, 10.0));
        assert!(session.is_painting() && session.strokes_laid() > 5);
        assert_eq!(session.revision(), before);
        assert!(session.take_foundation().is_none(), "the paint map shows it");
        session.end_stroke(Some(Vec2::new(22.0, 10.0)));
        assert!(!session.is_painting());
        assert_eq!(session.revision(), before + 1);
        assert_eq!(session.ground_sounds(), [1, 0]);

        // An area is laid when the button is let go, and dropped when the tool is put away.
        session.set_brush(Brush { area: true, ..brush });
        let laid = session.strokes_laid();
        session.begin_stroke(Vec2::new(10.0, 14.0), Vec2::X);
        session.drag_stroke(Vec2::new(24.0, 20.0));
        assert_eq!(session.strokes_laid(), laid);
        assert_eq!(
            session.brush_view(Vec2::new(24.0, 20.0)).unwrap().area,
            Some((Area { middle: IVec2::new(17, 17), half: IVec2::new(7, 3), turn: 0 }, true))
        );
        session.end_stroke(None);
        assert_eq!(session.strokes_laid(), laid + 1);
        session.begin_stroke(Vec2::new(10.0, 14.0), Vec2::X);
        session.drag_stroke(Vec2::new(24.0, 20.0));
        session.brush = None;
        session.end_stroke(None);
        assert_eq!(session.strokes_laid(), laid + 1);

        // Off the land it is refused, once and with the reason.
        session.choose_ground_tool(ground_tools::PAINT);
        assert!(session.brush().unwrap().area, "the settings are kept");
        session.set_brush(Brush { area: false, ..brush });
        session.begin_stroke(Vec2::new(1500.0, 0.0), Vec2::X);
        session.drag_stroke(Vec2::new(1520.0, 0.0));
        session.end_stroke(None);
        assert_eq!(session.ground_sounds()[1], 1);
    }

    #[test]
    fn heights_are_kept_for_the_next_piece_of_raised_ground() {
        let mut session = Session::new(World::new(24_718_116_680_949, 0, -300), None);
        session.choose_building(33);
        assert_eq!(session.height_in_hand(), Some(None));
        session.set_height(Some(15));
        session.choose_building(0);
        assert_eq!(session.height_in_hand(), None);
        session.set_height(Some(9));
        session.choose_building(34);
        assert_eq!(session.height_in_hand(), Some(Some(15)));
        session.choose_ground_tool(ground_tools::LEVEL);
        session.step_height(1);
        let from_the_ground = session.height_in_hand().flatten().unwrap();
        session.step_height(1);
        assert_eq!(session.height_in_hand(), Some(Some(from_the_ground + 1)));
        session.choose_building(34);
        assert_eq!(session.height_in_hand(), Some(Some(15)));
    }

    #[test]
    fn a_click_beside_a_wild_place_means_that_place() {
        // [kind, x, y, done]: an abbey, a used ruin, the plague camp (never "done") and a manor site.
        let places = [
            0.0, 100.0, 0.0, 0.0, //
            1.0, 120.0, 0.0, 1.0, //
            4.0, -50.0, 40.0, 1.0, //
            6.0, 0.0, 200.0, 0.0,
        ];
        let abbey = wild_place_in(&places, Vec2::new(108.0, 3.0)).expect("the abbey");
        assert_eq!((abbey.kind, abbey.done), (0, false));
        let ruin = wild_place_in(&places, Vec2::new(116.0, 0.0)).expect("the nearer ruin");
        assert_eq!((ruin.kind, ruin.done), (1, true));
        let camp = wild_place_in(&places, Vec2::new(-45.0, 40.0)).expect("the plague camp");
        assert_eq!((camp.kind, camp.done), (4, false));
        assert!(
            wild_place_in(&places, Vec2::new(0.0, 200.0)).is_none(),
            "manor sites are not entered"
        );
        assert!(
            wild_place_in(&places, Vec2::new(60.0, 0.0)).is_none(),
            "an ordinary march"
        );
    }

    #[test]
    fn an_army_splits_in_two_and_joins_again() {
        let mut world = World::new(24_718_116_680_949, 0, -300);
        assert!(world.cheat(2, 0, 12));
        let mut session = Session::new(world, None);
        let army = session.world.det_form(&session.world.army());
        let before = session.army_units(army).expect("formed");
        let total: u32 = before.iter().sum();
        assert!(total >= 2, "{before:?}");
        session.split_army(army, false);
        let ids: Vec<u32> = session
            .world
            .det_flat()
            .chunks_exact(17)
            .map(|a| a[0] as u32)
            .collect();
        assert_eq!(ids.len(), 2, "two armies after the split");
        let split: u32 = ids
            .iter()
            .map(|&id| session.army_units(id).unwrap().iter().sum::<u32>())
            .sum();
        assert_eq!(split, total, "nobody lost");
        session.merge_army(ids[1]);
        assert_eq!(
            session.world.det_flat().chunks_exact(17).count(),
            1,
            "joined again"
        );
        assert_eq!(
            session.army_units(ids[0]).unwrap().iter().sum::<u32>(),
            total
        );
        let kind = (0..6).find(|&k| before[k] > 0).unwrap();
        let mut take = [0u32; 6];
        take[kind] = 1;
        let (said, _) = session.apply_army_order(ArmyAction::SplitOff(take), Some(ids[0]));
        assert!(said.starts_with("The army split"), "{said}");
        assert_eq!(session.world.det_flat().chunks_exact(17).count(), 2);
        assert_eq!(half_of([1, 0, 0, 0, 0, 0]), [1, 0, 0, 0, 0, 0]);
        assert_eq!(pace_parts([3, 0, 1, 2, 0, 1]).len(), 3);
    }

    #[test]
    fn saved_visits_return_for_armies_still_in_the_field() {
        let mut world = World::new(24_718_116_680_949, 0, -300);
        assert!(world.cheat(2, 0, 12));
        let army = world.det_form(&world.army());
        assert!(army > 0, "an army formed");
        let mut bytes = 3u32.to_le_bytes().to_vec();
        for (id, x, y) in [
            (army, 40.0f32, -12.5f32),
            (999, 1.0, 2.0),
            (army, f32::NAN, 0.0),
        ] {
            bytes.extend(id.to_le_bytes());
            bytes.extend(x.to_le_bytes());
            bytes.extend(y.to_le_bytes());
        }
        assert_eq!(
            read_visits(&bytes, &world),
            [(army, Vec2::new(40.0, -12.5))]
        );
        assert_eq!(read_visits(&bytes[..10], &world), [], "a cut-off file");
        assert_eq!(read_visits(&[], &world), []);
        assert_eq!(read_join_ups(&bytes, &world), [], "saved before they were kept");
        assert!(world.cheat(2, 0, 12));
        let other = world.det_form(&world.army());
        assert!(other > 0 && other != army);
        for word in [4, army, other, 1, army, 999, 0, army, army, 0, other, army, 77] {
            bytes.extend(word.to_le_bytes());
        }
        assert_eq!(read_join_ups(&bytes, &world), [(army, other, 1), (other, army, 2)]);
        assert_eq!(read_visits(&bytes, &world).len(), 1);
        assert_eq!(read_join_ups(&bytes[..bytes.len() - 1], &world), [(army, other, 1)], "a cut-off file");
    }

    #[test]
    fn a_burned_building_refreshes_terrain_near_its_foundation() {
        let mut world = World::new(24_718_116_680_949, 0, -300);
        world.cheat(3, 0, 0);
        let house = world.place(0, 0, 16, 0);
        assert!(house > 0);
        world.set_fire(house as u32);
        let mut session = Session::new(world, None);
        let changed = (0..256).find_map(|_| {
            session.step();
            let bounds = session.take_foundation();
            if session.world.ruins_flat().is_empty() {
                return None;
            }
            Some(bounds.expect("destroying the house should mark its foundation dirty"))
        });
        let (low, high) = changed.expect("the fire should leave a terrain change");
        let house = Vec2::new(0.0, 16.0);
        assert!(house.cmpge(low).all() && house.cmple(high).all());
        assert!((high - low).max_element() < 80.0);
    }

    #[test]
    fn a_village_starts_again_and_comes_back_once() {
        let dir = std::env::temp_dir().join(format!("flanders-restart-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let save = dir.join("village.snapshot");
        let mut world = World::new(24_718_116_680_949, 0, -300);
        world.cheat(3, 0, 0);
        assert!(world.place(0, 0, 16, 0) > 0);
        for _ in 0..50 {
            world.step();
        }
        let before = (world.building_count(), world.tick());
        let mut session = Session::new(world, Some(save));
        assert!(session.restart_losses()[0].contains(&before.0.to_string()));
        session
            .restart_village()
            .expect("nothing blocks a quiet village");
        assert_eq!(session.world.tick(), 0);
        assert!(session.world.building_count() < before.0);
        assert_eq!(session.restart_archive_facts().map(|f| f.1), Some(before.0));
        session
            .restore_restart_archive()
            .expect("the old village comes back");
        assert_eq!(
            (session.world.building_count(), session.world.tick()),
            before
        );
        assert!(session.restart_archive_facts().is_none(), "only once");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// "80 wood, 20 planks and 40 stone", from [good, amount] each.
fn goods_in_words(goods: &[i32]) -> String {
    let names: Vec<String> = goods
        .chunks_exact(2)
        .map(|good| {
            let name = crate::campaign::RESOURCE_NAMES.get(good[0] as usize).copied().unwrap_or("goods");
            format!("{} {}", good[1], name.to_lowercase())
        })
        .collect();
    crate::discovery::list(&names)
}

fn orders_path(checkpoint: &std::path::Path) -> PathBuf {
    let mut name = checkpoint.as_os_str().to_owned();
    name.push(".orders");
    PathBuf::from(name)
}

/// The visits saved by `save_orders`, for the armies still in the field. A damaged file loses only its orders.
fn read_visits(bytes: &[u8], world: &World) -> Vec<(u32, Vec2)> {
    read_places(bytes, 0, world)
}

/// The armies on patrol, saved behind the visits and the armies that are to join another.
fn read_patrols(bytes: &[u8], world: &World) -> Vec<(u32, Vec2)> {
    let behind = |start: usize| {
        let count = bytes.get(start..start.checked_add(4)?)?;
        (u32::from_le_bytes([count[0], count[1], count[2], count[3]]) as usize).checked_mul(12)?.checked_add(start + 4)
    };
    behind(0).and_then(behind).map_or_else(Vec::new, |start| read_places(bytes, start, world))
}

fn read_places(bytes: &[u8], start: usize, world: &World) -> Vec<(u32, Vec2)> {
    let word = |at: usize| bytes.get(at..at.checked_add(4)?).map(|b| [b[0], b[1], b[2], b[3]]);
    let Some(count) = word(start).map(u32::from_le_bytes) else {
        return Vec::new();
    };
    let armies = world.det_flat();
    (0..count.min(500) as usize)
        .map_while(|i| {
            let at = start + 4 + i * 12;
            Some((
                u32::from_le_bytes(word(at)?),
                Vec2::new(
                    f32::from_le_bytes(word(at + 4)?),
                    f32::from_le_bytes(word(at + 8)?),
                ),
            ))
        })
        .filter(|(army, place)| {
            place.is_finite() && armies.chunks_exact(17).any(|a| a[0] as u32 == *army)
        })
        .collect()
}

/// The armies on their way to join another, saved behind the visits by `save_orders`.
fn read_join_ups(bytes: &[u8], world: &World) -> Vec<(u32, u32, u8)> {
    let word = |at: usize| bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let Some(start) = word(0).and_then(|visits| (visits as usize).checked_mul(12)?.checked_add(4)) else {
        return Vec::new();
    };
    let count = start.checked_add(4).and_then(|_| word(start)).unwrap_or(0);
    let armies = world.det_flat();
    let there = |army: u32| armies.chunks_exact(17).any(|a| a[0] as u32 == army);
    (0..count.min(500) as usize)
        .map_while(|i| {
            let at = start + 4 + i * 12;
            Some((word(at)?, word(at + 4)?, word(at + 8)?.min(2) as u8))
        })
        .filter(|&(army, to, _)| army != to && there(army) && there(to))
        .collect()
}

/// How close an army must stand to a wild place to go in (lib.rs `visit_neutral`).
const VISIT_REACH: f32 = 14.0;

/// A wild place as the core lists it (`neutrals_flat`): kind 0 abbey, 1 ruined castle, 2 bandit camp,
/// 3 lair, 4 the Plague Doctor's camp, 5 an abandoned mineshaft (6, a manor site, is not entered).
#[derive(Clone, Copy)]
struct WildPlace {
    kind: u8,
    at: Vec2,
    done: bool,
}

/// The wild place a click at `at` (map coordinates) means, if any: the nearest one within reach of the click.
fn wild_place_near(world: &World, at: Vec2) -> Option<WildPlace> {
    wild_place_in(&world.neutrals_flat(), at).or_else(|| {
        let marker = crate::territories::place(world, at, crate::territories::RADIUS)?;
        Some(WildPlace { kind: marker.kind, at: marker.at, done: marker.done })
    })
}

fn wild_place_in(places: &[f32], at: Vec2) -> Option<WildPlace> {
    places
        .chunks_exact(4)
        .filter(|place| place[0] < 5.5)
        .map(|place| WildPlace {
            kind: place[0] as u8,
            at: Vec2::new(place[1], place[2]),
            done: place[3] > 0.5 && place[0] != 4.0,
        })
        .filter(|place| place.at.distance(at) < 16.0)
        .min_by(|a, b| a.at.distance(at).total_cmp(&b.at.distance(at)))
}

fn army_position(world: &World, id: u32) -> Option<Vec2> {
    world
        .det_flat()
        .chunks_exact(17)
        .find(|army| army[0] as u32 == id)
        .map(|army| Vec2::new(army[1], army[2]))
}

/// Why a tournament cannot be held (game-core's `hold_tourney`).
const fn tourney_refused(code: i32) -> &'static str {
    match code {
        -1 => "A tournament is being held.",
        -3 => "A tournament needs a stable that is not on fire.",
        -4 => "There is no tournament while there is fighting.",
        -5 => "A tournament needs two knights at home.",
        -6 => "A tournament costs 100 gold and 80 grain.",
        -20 => "The knights still have bruises from the last tournament.",
        _ => "There can be no tournament now.",
    }
}

/// The charters a titled lord may grant (data.ts `CHARTERS`): name and effect.
pub(crate) const CHARTERS: [(&str, &str); 5] = [
    ("Market charter", "taxes +10%"),
    ("Mining charter", "mines, quarries and clay pits +15%"),
    ("Military charter", "training +25%, wages −25%"),
    ("Farming charter", "farms +10%"),
    ("Charter of piety", "happiness +4"),
];

/// Within this distance two armies merge at once (the core's limit, `det_merge_inner`).
const MERGE_REACH: f32 = 10.0;

/// The parts of an army that march at different paces: the foot, the riders, the siege engines.
pub(crate) fn pace_parts(u: [u32; 6]) -> Vec<[u32; 6]> {
    [
        [u[0], u[1], u[2], 0, 0, 0],
        [0, 0, 0, u[3], 0, 0],
        [0, 0, 0, 0, u[4], u[5]],
    ]
    .into_iter()
    .filter(|part| part.iter().any(|&n| n > 0))
    .collect()
}

/// Half of each kind for a split in two (at least one soldier goes).
fn half_of(u: [u32; 6]) -> [u32; 6] {
    let mut take = u.map(|n| n / 2);
    if take.iter().all(|&n| n == 0)
        && let Some(last) = (0..6).rev().find(|&k| u[k] > 0)
    {
        take[last] = 1;
    }
    take
}
