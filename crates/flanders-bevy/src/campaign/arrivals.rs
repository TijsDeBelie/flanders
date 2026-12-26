//! Lords who come later. A game of one player starts with two computer villages; every five to ten days another
//! lord settles in the land, until there are `MOST_LORDS`. Which city they build follows from the names of the game:
//! a poor one and a guarded one first, then now and again a fort or a stronghold (`game_core::cities`).
//!
//! Whoever comes late would be no match for anybody, so their village has some days behind it already: it grows on
//! a thread of its own and joins when it is done. Nobody marches on the player while another lord is at it, and
//! after an attack there is quiet for `QUIET`.

use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};

use game_core::{
    DAY, FirstPath, World,
    ai::{Ai, Focus},
    cities::{City, Gift, Grade, city},
};

use super::{Campaign, Lord, Rival, Say, Tone, ai_key, direction, hash_string, hopeless, pick_layouts, reached, stream, tag_of};

/// The most computer villages there are at a time, ruins included.
pub const MOST_LORDS: usize = 8;
/// How long after an attack by one lord the next one may come.
const QUIET: u64 = 4 * DAY;
/// No village is older than this when it joins.
const OLDEST: u64 = 40 * DAY;

/// When the lords come and march, and whose turn waits for the next frame.
#[derive(Default)]
pub(super) struct Pace {
    /// When the next lord comes; 0 until it is known.
    pub next: u64,
    /// Until when no lord may attack the player.
    pub quiet: u64,
    /// The villages that have not had the last tick yet (`Campaign::breathe`).
    pub owed: VecDeque<usize>,
    spread: bool,
    stepped: bool,
    growing: Option<Growing>,
}

impl Pace {
    /// As a save left it.
    pub fn resumed(next: u64, quiet: u64, owed: VecDeque<usize>) -> Self {
        Self { next, quiet, owed, ..Self::default() }
    }
}

/// A village that grows out of sight until it can join.
struct Growing {
    /// The ruin it takes the place of; none for a village more.
    slot: Option<usize>,
    number: usize,
    job: Option<JoinHandle<Option<Village>>>,
    stop: Arc<AtomicBool>,
    /// The village once it has grown, and the way there from the player's.
    grown: Option<Village>,
    way: Option<JoinHandle<Option<FirstPath>>>,
    found: Option<FirstPath>,
    /// How often the way was looked for: the player may build in the meantime.
    tries: u32,
}

type Village = Box<(World, Ai)>;

/// How often the way to a new village is looked for on another thread before it is done on the spot.
const TRIES: u32 = 4;

impl Drop for Growing {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The cities of a game in the order in which their lords come: the names shuffle them, and the grades take turns.
pub(super) fn city_order(world: &str, player: &str) -> Vec<u32> {
    use Grade::{Open, Strong, Stronghold, Watched};
    const TURNS: [Grade; 7] = [Open, Watched, Strong, Open, Stronghold, Watched, Open];
    let all = Ai::layout_count();
    let mut pool = pick_layouts(world, player, all, all as usize);
    let mut order = Vec::with_capacity(pool.len());
    for turn in TURNS.iter().cycle() {
        if pool.is_empty() {
            break;
        }
        let at = pool.iter().position(|&layout| city(layout).grade == *turn).unwrap_or(0);
        order.push(pool.remove(at));
    }
    order
}

/// How many ticks a village has behind it when it joins at `now`: the better it is defended, the further along.
fn head_start(now: u64, grade: Grade) -> u64 {
    let percent = match grade {
        Grade::Open => 50,
        Grade::Watched => 60,
        Grade::Strong => 70,
        Grade::Stronghold => 80,
    };
    let age = now.saturating_sub(4 * DAY) * percent / 100;
    age.min(OLDEST) / DAY * DAY
}

/// Plays a village by itself until it is `age` ticks old.
fn grow(mut world: World, mut ai: Ai, age: u64, stop: &AtomicBool) -> Option<Village> {
    while world.tick() < age || world.battle_active() {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        world.step();
        world.take_events();
        ai.step(&mut world);
    }
    (!hopeless(&world)).then(|| Box::new((world, ai)))
}

/// Finds the way from the player's village to one at `to`, perhaps in the place of the one at `gone`, on another
/// thread: it takes most of a second.
fn find_way(player: &World, gone: Option<(f32, f32)>, to: (f32, f32)) -> Option<JoinHandle<Option<FirstPath>>> {
    let copy = player.clone();
    let job = std::thread::Builder::new().name("way to a village".into()).stack_size(8 << 20);
    job.spawn(move || copy.path_to(gone, to.0, to.1)).ok()
}

impl Campaign {
    /// From five to ten days, never the same twice in a row, and always the same for the same game.
    fn next_arrival(&self, now: u64) -> u64 {
        let mut rnd = stream(hash_string(&format!("{}|{}|{now}|arrival", self.world_name, self.founded)));
        rnd();
        now + ((5.0 + 5.0 * rnd()) * DAY as f64) as u64
    }

    /// Lets another lord come when it is time, and those who are ready join.
    pub(super) fn arrivals(&mut self, player: &mut World, now: u64, say: Say) {
        if self.room.is_some() {
            return;
        }
        self.join(player, now, say);
        if self.pace.next == 0 {
            self.pace.next = self.next_arrival(now);
        }
        if now < self.pace.next || self.pace.growing.is_some() {
            return;
        }
        if self.rivals.len() >= MOST_LORDS {
            self.pace.next = self.next_arrival(now);
        } else {
            self.begin(None, player, now, say);
        }
    }

    /// A new lord sets out: for a site of their own, or for one in the place of the ruin `slot`.
    pub(super) fn begin(&mut self, slot: Option<usize>, player: &mut World, now: u64, say: Say) {
        if self.pace.growing.is_some() {
            return;
        }
        let home = (player.origin_x(), player.origin_y());
        let spots = self.spots(home, slot);
        if spots.is_empty() {
            // (the land is full: perhaps later)
            if slot.is_none() {
                self.pace.next = self.next_arrival(now);
            }
            return;
        }
        let grade = city(self.layout_of(self.founded)).grade;
        self.set_out(slot, spots, head_start(now, grade), player, now, say);
    }

    pub(super) fn set_out(
        &mut self,
        slot: Option<usize>,
        spots: Vec<(i32, i32)>,
        age: u64,
        player: &mut World,
        now: u64,
        say: Say,
    ) {
        let (number, build_time) = (self.founded, player.build_time());
        // (while somebody plays even an empty field is made ready elsewhere)
        if age == 0 && !self.pace.spread {
            self.begin_here(slot, &spots, player, now, say);
            return;
        }
        let (seed, layout, tag) = (self.seed, self.layout_of(number), tag_of(&ai_key(number)));
        let stop = Arc::new(AtomicBool::new(false));
        let halt = stop.clone();
        let home = (player.origin_x() as f32, player.origin_y() as f32);
        let hall = |&(x, z): &(i32, i32)| (x as f32, z as f32);
        let near: Vec<_> = spots.iter().map(|spot| self.neighbours_of(hall(spot), slot, Some(player))).collect();
        let taken = self.shires_of_others(slot, Some(player));
        let job = std::thread::Builder::new().name("new village".into()).stack_size(8 << 20).spawn(move || {
            // (a place that no road leads to would be a village that nobody can visit)
            let way = |&(x, z): &(i32, i32)| World::new(seed, x, z).link_village(home.0, home.1) == 0;
            let at = spots.iter().position(way).unwrap_or(0);
            let mut world = World::new(seed, spots[at].0, spots[at].1);
            world.set_neighbours(near.into_iter().nth(at).unwrap_or_default());
            world.set_shires_taken(taken);
            if build_time {
                world.enable_build_time();
            }
            let mut village = grow(world, Ai::new(seed, number as u32, layout, tag), age, &halt)?;
            village.0.link_village(home.0, home.1);
            Some(village)
        });
        match job {
            Ok(job) => {
                let (grown, way, found, tries) = (None, None, None, 0);
                self.pace.growing = Some(Growing { slot, number, job: Some(job), stop, grown, way, found, tries });
            }
            Err(error) => bevy::log::warn!("A new village could not be grown: {error}"),
        }
    }

    /// A new lord begins with an empty field, at once.
    fn begin_here(&mut self, slot: Option<usize>, spots: &[(i32, i32)], player: &mut World, now: u64, say: Say) {
        let Some((x, z)) = reached(player, spots) else { return };
        let mut world = World::new(self.seed, x, z);
        if player.build_time() {
            world.enable_build_time();
        }
        let rival = self.found(world, now);
        self.settle(slot, rival, None, player, now, say);
    }

    /// Whether the village that was growing can join: it is done, and so is the way there.
    fn is_grown(&mut self, player: &mut World) -> bool {
        let Some(growing) = &mut self.pace.growing else { return false };
        if let Some(job) = growing.job.take_if(|job| job.is_finished()) {
            growing.grown = job.join().ok().flatten();
        }
        if growing.job.is_some() || growing.way.as_ref().is_some_and(|way| !way.is_finished()) {
            return false;
        }
        let Some(village) = growing.grown.as_ref().filter(|_| self.pace.spread) else { return true };
        // (no way at all is an answer too)
        let way = growing.way.take().and_then(|way| way.join().ok());
        let fits = way.as_ref().is_some_and(|way| way.as_ref().is_none_or(|way| player.is_as_for(way)));
        if fits || growing.tries >= TRIES {
            growing.found = way.flatten();
            return true;
        }
        growing.tries += 1;
        let gone = growing.slot.and_then(|slot| self.rivals.get(slot)).map(Rival::origin);
        growing.way = find_way(player, gone, (village.0.origin_x() as f32, village.0.origin_y() as f32));
        growing.way.is_none()
    }

    /// The village that was growing joins, once it is done.
    fn join(&mut self, player: &mut World, now: u64, say: Say) {
        if !self.is_grown(player) {
            return;
        }
        let Some(mut growing) = self.pace.growing.take() else { return };
        let slot = growing.slot;
        // (the land may have changed since: somebody else may be there, or the ruin may be gone)
        let still = growing.number == self.founded
            && slot.is_none_or(|index| self.rivals.get(index).is_some_and(Rival::is_ruin));
        match growing.grown.take().map(|village| *village) {
            Some((world, ai)) if still && world.tick() <= now => {
                let (born, report) = (now - world.tick(), world.last_report().first().copied());
                let mut rival = self.found(world, born);
                (rival.lord, rival.report_seq) = (Lord::Computer(ai), report.unwrap_or(-1));
                self.settle(slot, rival, growing.found.take(), player, now, say);
            }
            // nothing came of it: they begin with an empty field, like everybody
            _ if still => {
                let home = (player.origin_x(), player.origin_y());
                let spots = self.spots(home, slot);
                self.begin_here(slot, &spots, player, now, say);
            }
            _ => {}
        }
    }

    /// The village takes its place among the others, and the player hears of it. The way there may be known already.
    fn settle(
        &mut self,
        slot: Option<usize>,
        rival: Rival,
        way: Option<FirstPath>,
        player: &mut World,
        now: u64,
        say: Say,
    ) {
        let home = (player.origin_x() as f32, player.origin_y() as f32);
        let (name, side, grown) = (rival.name, direction(home, rival.origin()), rival.world.tick() > 0);
        let kind = rival.city().map_or("a village", |city| settled(city.grade));
        let gone = match slot {
            Some(index) => {
                self.marches.retain(|march| march.neighbour != index);
                self.pace.owed.retain(|&owed| owed != index);
                let old = std::mem::replace(&mut self.rivals[index], rival);
                self.graves.push((old.world.origin_x(), old.world.origin_y()));
                let (x, z) = old.origin();
                player.unlink_village(x, z);
                Some(old.name)
            }
            None => {
                self.rivals.push(rival);
                self.pace.next = self.next_arrival(now);
                None
            }
        };
        if let Some(way) = way {
            player.link_ahead(way);
        }
        self.meet(player);
        let mut text = if grown {
            format!("Word comes of {name}, who rules {kind} {side} of you.")
        } else {
            format!("{name} founds a new village {side} of you.")
        };
        if let Some(gone) = gone {
            text = format!("{text} The ruins of {gone}'s village are left to the grass.");
        }
        say(text, Tone::Info);
    }

    /// The plan of the city that computer village `number` of this game builds.
    pub(super) fn layout_of(&self, number: usize) -> u32 {
        self.layouts.get(number % self.layouts.len().max(1)).copied().unwrap_or(number as u32)
    }

    /// Whether this lord may march on the player today: one a day has the chance, and not so soon after another attack.
    pub(super) fn may_march(&self, index: usize, now: u64) -> bool {
        let lords = self.rivals.iter().enumerate().filter(|(_, rival)| !rival.is_player() && !rival.is_ruin());
        let lords: Vec<usize> = lords.map(|(at, _)| at).collect();
        now >= self.pace.quiet && lords.get((now / DAY) as usize % lords.len().max(1)) == Some(&index)
    }

    /// The player has been attacked: the others keep still for a while.
    pub(super) fn hold_back(&mut self, now: u64) {
        self.pace.quiet = now + QUIET;
    }

    /// A village can wait for its tick until a next frame, unless there is a fight or soldiers of the player are near.
    pub(super) fn put_off(&mut self, index: usize) -> bool {
        self.pace.stepped = true;
        let rival = &self.rivals[index];
        let waits = self.pace.spread
            && !rival.world.battle_active()
            && self.marches.iter().all(|march| march.neighbour != index);
        if waits {
            self.pace.owed.push_back(index);
        }
        waits
    }

    /// Every frame: one village that still has to play its tick does so. With eight of them, all in the frame of the
    /// tick itself would be felt.
    pub fn breathe(&mut self, player: &mut World, say: Say) {
        self.pace.spread = true;
        let next = self.pace.owed.iter().copied().find(|&index| !self.rivals[index].world.has_begun());
        if let Some(index) = next {
            self.start_turn(index, player);
        }
        if std::mem::take(&mut self.pace.stepped) {
            return;
        }
        let ready = self.pace.owed.iter().position(|&index| self.rivals[index].world.is_ready());
        if let Some(index) = ready.and_then(|at| self.pace.owed.remove(at)) {
            self.play(index, player, say);
        }
    }

    /// Whoever still has to play the last tick does so now: before the next one, and before a save.
    pub fn catch_up(&mut self, player: &mut World, say: Say) {
        while let Some(index) = self.pace.owed.pop_front() {
            self.play(index, player, say);
        }
    }

    /// Whether some village has not played the last tick yet.
    pub fn is_behind(&self) -> bool {
        !self.pace.owed.is_empty()
    }
}

impl Rival {
    /// The city its lord builds; another player builds what they like.
    pub fn city(&self) -> Option<&'static City> {
        match &self.lord {
            Lord::Computer(ai) => Some(city(ai.layout())),
            Lord::Player(_) => None,
        }
    }

    /// What its lord is busy with.
    pub fn focus(&self) -> Option<Focus> {
        match &self.lord {
            Lord::Computer(ai) => ai.focus(),
            Lord::Player(_) => None,
        }
    }
}

fn settled(grade: Grade) -> &'static str {
    match grade {
        Grade::Open => "a village without walls",
        Grade::Watched => "a town with a guard",
        Grade::Strong => "a fortified town",
        Grade::Stronghold => "a stronghold",
    }
}

/// How well a city is defended, in a word or two.
pub fn grade_words(grade: Grade) -> &'static str {
    match grade {
        Grade::Open => "Hardly any",
        Grade::Watched => "Guarded",
        Grade::Strong => "Fortified",
        Grade::Stronghold => "Stronghold",
    }
}

/// What a lord is better at than others.
pub fn gift_words(gift: Gift) -> &'static str {
    match gift {
        Gift::Builders => "Good builders: everything goes up in half the time.",
        Gift::Masons => "Good masons: thicker walls, and engines on the towers.",
        Gift::Drill => "Good drill-masters: more soldiers, many of them veterans.",
        Gift::Granaries => "Full granaries: bread for every winter.",
        Gift::Merchants => "Rich merchants: much gold to take, or to be bought off with.",
    }
}

pub fn focus_words(focus: Focus) -> &'static str {
    match focus {
        Focus::Resources => "Goods",
        Focus::Defence => "Defence",
        Focus::Soldiers => "Soldiers",
        Focus::Offence => "War",
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::*;

    fn start() -> (World, Campaign) {
        let site = site_origin(sorted_sites(1337)[0]);
        let mut player = World::new(1337, site.0, site.1);
        let campaign = Campaign::new(1337, &mut player, "seed-1337", "player");
        (player, campaign)
    }

    fn play(player: &mut World, campaign: &mut Campaign, ticks: u64) -> Vec<String> {
        let mut said = Vec::new();
        for _ in 0..ticks {
            player.step();
            campaign.step(player, &mut |text, _| said.push(text));
        }
        said
    }

    #[test]
    fn poor_and_strong_cities_take_turns() {
        for world in ["seed-1337", "flanders", "x"] {
            let order = city_order(world, "player");
            let mut all = order.clone();
            all.sort_unstable();
            assert_eq!(all, (0..Ai::layout_count()).collect::<Vec<_>>(), "every city once");
            let grades: Vec<Grade> = order.iter().map(|&layout| city(layout).grade).collect();
            assert_eq!(grades[..2], [Grade::Open, Grade::Watched], "the first two leave a beginner alone");
            assert!(grades[..MOST_LORDS].contains(&Grade::Strong) && grades[..MOST_LORDS].contains(&Grade::Stronghold));
        }
        assert_ne!(city_order("a", "player"), city_order("b", "player"));
    }

    #[test]
    fn a_lord_comes_every_five_to_ten_days_until_the_land_is_full() {
        let (mut player, mut campaign) = start();
        play(&mut player, &mut campaign, 60);
        let first = campaign.pace.next;
        assert!((5 * DAY..=10 * DAY + 60).contains(&first), "{first}");
        let mut gaps = std::collections::HashSet::new();
        for more in 1..=MOST_LORDS {
            campaign.pace.next = player.tick();
            let said = play(&mut player, &mut campaign, 60);
            let now = player.tick();
            assert_eq!(campaign.rivals.len(), (AI_COUNT + more).min(MOST_LORDS));
            assert_eq!(said.iter().any(|text| text.contains("founds a new village")), AI_COUNT + more <= MOST_LORDS, "{said:?}");
            let gap = campaign.pace.next - now;
            assert!((5 * DAY..=10 * DAY).contains(&gap), "{gap}");
            gaps.insert(gap / 60);
        }
        assert!(gaps.len() > 3, "{gaps:?}");
        for (i, a) in campaign.rivals.iter().enumerate() {
            for b in &campaign.rivals[..i] {
                assert!(a.name != b.name && a.tag != b.tag);
                assert!((a.origin().0 - b.origin().0).hypot(a.origin().1 - b.origin().1) >= 150.0);
            }
        }
        // all of them come back from a save, each on their own calendar
        let (tick, saved) = (player.tick(), campaign.snapshot(player.tick()));
        let mut fresh = Campaign::new(1337, &mut player, "seed-1337", "player");
        fresh.restore(&saved, tick).expect("the save is whole");
        assert_eq!((fresh.rivals.len(), fresh.pace.next), (MOST_LORDS, campaign.pace.next));
        assert_eq!(saved, fresh.snapshot(tick));
    }

    #[test]
    fn whoever_comes_late_has_a_village_already() {
        assert_eq!(head_start(5 * DAY, Grade::Open), 0);
        assert!(head_start(40 * DAY, Grade::Stronghold) > head_start(40 * DAY, Grade::Open));
        assert_eq!(head_start(900 * DAY, Grade::Stronghold), OLDEST);
        let (mut player, mut campaign) = start();
        play(&mut player, &mut campaign, 2 * DAY + 30);
        let site = campaign.spots((player.origin_x(), player.origin_y()), None);
        let now = player.tick();
        campaign.set_out(None, site, 2 * DAY, &mut player, now, &mut |_, _| {});
        assert_eq!(campaign.rivals.len(), AI_COUNT, "it grows first");
        let mut said = Vec::new();
        for _ in 0..600 {
            said.extend(play(&mut player, &mut campaign, 60));
            if campaign.rivals.len() > AI_COUNT {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let new = campaign.rivals.last().unwrap();
        assert!(campaign.rivals.len() == AI_COUNT + 1 && new.world.building_count() > 3, "{said:?}");
        assert_eq!(new.world.tick() + new.born, player.tick());
        assert!(said.iter().any(|text| text.contains(new.name) && text.contains("rules a")), "{said:?}");
    }

    #[test]
    fn in_a_game_that_is_played_nobody_waits_for_the_way_to_a_new_lord() {
        let (mut player, mut campaign) = start();
        play(&mut player, &mut campaign, 60);
        campaign.breathe(&mut player, &mut |_, _| {});
        campaign.pace.next = player.tick();
        let (mut said, mut ways) = (Vec::new(), 0);
        for _ in 0..1200 {
            said.extend(play(&mut player, &mut campaign, 1));
            ways += usize::from(campaign.pace.growing.as_ref().is_some_and(|growing| growing.way.is_some()));
            if campaign.rivals.len() > AI_COUNT {
                break;
            }
            campaign.catch_up(&mut player, &mut |_, _| {});
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        assert!(campaign.rivals.len() == AI_COUNT + 1 && ways > 0, "{said:?}");
        let new = campaign.rivals.last().unwrap();
        let (hall, home) = (new.origin(), (player.origin_x() as f32, player.origin_y() as f32));
        assert!(player.link_exists(hall.0, hall.1) && new.world.link_exists(home.0, home.1));
        assert!(said.iter().any(|text| text.contains("founds a new village")), "{said:?}");
        assert_eq!(new.world.tick() + new.born, player.tick());
    }

    #[test]
    fn a_turn_on_another_thread_is_the_same_turn() {
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut quiet = |_: String, _: Tone| {};
        let ((mut here, mut plain), (mut there, mut apart)) = (start(), start());
        plain.breathe(&mut here, &mut quiet);
        apart.breathe(&mut there, &mut quiet);
        let state = |campaign: &Campaign, tick| campaign.snapshot(tick);
        for tick in 1..=5 * DAY {
            for (player, campaign) in [(&mut here, &mut plain), (&mut there, &mut apart)] {
                player.step();
                campaign.step(player, &mut quiet);
            }
            // one plays them on the spot, the other lets both begin elsewhere; now and then somebody meddles
            plain.catch_up(&mut here, &mut quiet);
            for index in 0..AI_COUNT {
                apart.start_turn(index, &there);
                assert!(apart.rivals[index].world.has_begun());
            }
            if tick % 97 == 0 {
                apart.rivals[0].world.take_events();
                assert!(!apart.rivals[0].world.has_begun(), "whoever changes a village makes its turn void");
            }
            apart.catch_up(&mut there, &mut quiet);
            if tick % 40 == 0 {
                assert_eq!(state(&plain, tick), state(&apart, tick), "tick {tick}");
            }
        }
        assert!(apart.rivals.iter().all(|rival| rival.world.tick() == 5 * DAY && rival.world.building_count() > 5));
    }

    #[test]
    fn the_villages_take_turns_between_two_ticks() {
        let (mut player, mut campaign) = start();
        play(&mut player, &mut campaign, 20);
        let mut quiet = |_: String, _: Tone| {};
        campaign.breathe(&mut player, &mut quiet);
        player.step();
        campaign.step(&mut player, &mut quiet);
        let ticks = |campaign: &Campaign| campaign.rivals.iter().map(|rival| rival.world.tick()).collect::<Vec<_>>();
        assert_eq!((ticks(&campaign), campaign.is_behind()), (vec![20, 20], true));
        campaign.breathe(&mut player, &mut quiet);
        assert_eq!(ticks(&campaign), [20, 20], "the frame of the tick has enough to do");
        // (with other threads a turn may take a few frames, and either may be done first)
        for _ in 0..2000 {
            campaign.breathe(&mut player, &mut quiet);
            if ticks(&campaign) != [20, 20] {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(ticks(&campaign).iter().sum::<u64>(), 41, "one village a frame");
        // a save in between is whole too
        let saved = campaign.snapshot(21);
        let mut fresh = Campaign::new(1337, &mut player, "seed-1337", "player");
        fresh.restore(&saved, 21).expect("one tick behind is not damaged");
        assert!(fresh.is_behind());
        for campaign in [&mut campaign, &mut fresh] {
            campaign.catch_up(&mut player, &mut quiet);
            assert_eq!((ticks(campaign), campaign.is_behind()), (vec![21, 21], false));
        }
        let hashes = |campaign: &Campaign| campaign.rivals.iter().map(|rival| rival.world.state_hash()).collect::<Vec<_>>();
        assert_eq!(hashes(&campaign), hashes(&fresh));
    }

    #[test]
    fn one_lord_at_a_time_marches_on_the_player() {
        let (_, mut campaign) = start();
        for day in 0..6 {
            let who: Vec<bool> = (0..2).map(|index| campaign.may_march(index, day * DAY + 5)).collect();
            assert_eq!(who.iter().filter(|&&may| may).count(), 1);
            assert_eq!(who[(day % 2) as usize], true);
        }
        campaign.hold_back(DAY);
        assert!((0..2).all(|index| !campaign.may_march(index, DAY + QUIET - 1)));
        assert!((0..2).any(|index| campaign.may_march(index, DAY + QUIET)));
        campaign.rivals[0].fallen = Some(0);
        assert!((6..9).all(|day| campaign.may_march(1, day * DAY)), "a ruin has no turn");
    }
}
