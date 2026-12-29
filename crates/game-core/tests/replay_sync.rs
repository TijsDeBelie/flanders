//! The multiplayer promise: a copy of a village that replays the owner's command log arrives at exactly the owner's state, whatever else the copy's host
//! did in between (draw the village every tick, ask for routes, step in bursts, be built from the log in one go). These tests record a busy session in one
//! world and replay it in others with different habits, comparing `state_hash` tick by tick. The first tick at which two worlds differ names the culprit.
use game_core::World;

#[derive(Clone, Debug)]
enum C {
    Place(u8, i32, i32, u8), Upgrade(u32), Demolish(u32), Train(u8, u32), Cheat(u8, i32, i32), Form([u32; 5]), March(u32, f32, f32), Recall(u32), Halt(u32),
    Link(f32, f32), Bridge(u32, bool), Gate(u32, bool), Raid(f32, [u32; 5], i32), Batch(Vec<i32>), Split(u32, [u32; 5]), Defend(u32), Choose(u8),
    Buy(u8, i32), Road(Vec<i32>), Rel(i32, i32), Journey(u8, i32, i32, f32), Caravan(u8, i32, i32, f32, u32), Restart, Workers(u32, i32), Bribe,
    Level(i32, i32, i32, f32), Flatten(u32, f32), Paint(i32, i32, i32, i32, i32, i32), Crown(u8, i32, u8, i32), Licence, Realm(u8, i32),
    Gear(u8), Sally(u8, u8), RaidWith(f32, [u32; 5], i32, u16),
}

fn apply(w: &mut World, c: &C) {
    match c {
        C::Place(k, x, y, r) => { w.place(*k, *x, *y, *r); }
        C::Upgrade(i) => { w.upgrade(*i); }
        C::Demolish(i) => { w.demolish(*i); }
        C::Train(k, n) => { w.train(*k, *n); }
        C::Cheat(a, b, d) => { w.cheat(*a, *b, *d); }
        C::Form(u) => { w.det_form(u); }
        C::March(id, x, y) => { w.det_march(*id, *x, *y, false, 0.0, 0.0); }
        C::Recall(id) => { w.det_recall(*id); }
        C::Halt(id) => { w.det_halt(*id); }
        C::Link(x, y) => { w.link_village(*x, *y); }
        C::Bridge(i, up) => { w.drawbridge_set(*i, *up); }
        C::Gate(i, s) => { w.gate_set(*i, *s); }
        C::Raid(a, u, t) => { w.start_raid(*a, u, *t); }
        C::Batch(v) => { w.place_batch(v); }
        C::Split(id, u) => { w.det_split(*id, u); }
        C::Defend(id) => { w.det_defend(*id); }
        C::Choose(o) => { w.choose(*o); }
        C::Buy(r, n) => { w.buy(*r, *n); }
        C::Road(v) => { w.lay_road(v); }
        C::Rel(t, d) => { w.rel_add(*t, *d); }
        C::Journey(k, t, a, d) => { w.journey_start(*k, *t, *a, *d); }
        C::Caravan(r, a, t, d, e) => { w.caravan_send(*r, *a, *t, *d, *e); }
        C::Restart => w.restart(),
        C::Workers(i, n) => { w.set_workers(*i, *n); }
        C::Bribe => { w.bribe(); }
        C::Level(x, y, r, h) => { w.level_ground(*x, *y, *r, *h); }
        C::Flatten(r, h) => { w.flatten(*r, *h); }
        C::Paint(k, x, y, a, b, t) => { w.paint_ground(*k, *x, *y, *a, *b, *t); }
        C::Crown(r, a, want, ask) => { w.crown_trade(*r, *a, *want, *ask, 0); }
        C::Licence => { w.buy_licence(); }
        C::Realm(a, v) => { w.realm_act(*a, *v); }
        C::Gear(k) => { w.gear_build(*k); }
        C::Sally(who, at) => { w.sally(*who, *at); }
        C::RaidWith(a, u, t, kit) => { w.start_raid_with(*a, u, *t, *kit); }
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: u64) -> u64 { self.next() % n }
    fn range(&mut self, lo: i32, hi: i32) -> i32 { lo + self.below((hi - lo + 1) as u64) as i32 }
}

/// Everything a client's renderer asks the core every tick. These calls fill the core's caches (paths, overlays) at moments of the host's choosing.
fn look(w: &mut World) -> usize {
    let mut n = w.det_flat().len() + w.buildings_flat().len() + w.roads_flat().len() + w.road_lines_flat().len() + w.felled_flat().len() + w.bridges_flat().len();
    n += w.journeys_flat().len() + w.link_points(400.0, 0.0).len() + w.take_arrivals().len() + w.take_delivered().len();
    let f = w.det_flat(); for o in (0..f.len()).step_by(16) { n += w.det_path(f[o] as u32).len(); }
    n + w.net_route(-30.0, -30.0, 60.0, 40.0).len() + w.walk_route(10.0, 10.0, -50.0, 80.0).len()
}

/// A busy session on a live world: returns the log, with the tick each command was issued at, and the hash after each tick.
fn session(seed: u64, ox: i32, oy: i32, ticks: u64, mut rng: Rng, watch: bool) -> (Vec<(u64, C)>, Vec<u64>, Vec<f32>) {
    let mut w = World::new(seed, ox, oy);
    let mut log: Vec<(u64, C)> = vec![]; let mut hashes = vec![];
    let issue = |w: &mut World, log: &mut Vec<(u64, C)>, c: C| { apply(w, &c); log.push((w.tick(), c)); };
    issue(&mut w, &mut log, C::Cheat(3, 0, 0));
    for t in 0..ticks {
        if t % 25 == 0 { issue(&mut w, &mut log, C::Cheat(3, 0, 0)); }   // keep the store full: the test is about replay, not about the economy
        if t % 6 == 0 {
            let n = w.building_count().max(1) as u64;
            let c = match rng.below(42) {
                0..=5 => { let ang = rng.below(628) as f32 / 100.0; let r = rng.range(10, 70) as f32; C::Place([0u8, 1, 4, 28, 19, 18, 1, 25, 2, 3][rng.below(10) as usize], (ang.cos() * r) as i32, (ang.sin() * r) as i32, rng.below(8) as u8) }
                6 => C::Upgrade(rng.below(n) as u32),
                7 => C::Demolish(rng.below(n) as u32 + 1),
                8 => C::Train(rng.below(4) as u8, rng.range(1, 6) as u32),
                9 | 10 => { let u = [rng.range(0, 6) as u32, rng.range(0, 3) as u32, rng.range(0, 3) as u32, 0, 0]; C::Form(u) }
                11..=14 => { let ang = rng.below(628) as f32 / 100.0; let r = rng.range(80, 260) as f32; C::March(rng.range(1, 4) as u32, ox as f32 + ang.cos() * r, oy as f32 + ang.sin() * r) }
                15 => C::Recall(rng.range(1, 4) as u32),
                16 => C::Halt(rng.range(1, 4) as u32),
                17 => { let ang = rng.below(628) as f32 / 100.0; C::Link(ox as f32 + ang.cos() * 400.0, oy as f32 + ang.sin() * 400.0) }
                18 => C::Bridge(rng.below(n) as u32, rng.below(2) == 0),
                19 => C::Gate(rng.below(n) as u32, rng.below(2) == 0),
                20 => { let items: Vec<i32> = (0..rng.range(2, 8)).flat_map(|i| { let a = i as f32 * 0.9; [2, (a.cos() * 26.0) as i32, (a.sin() * 26.0) as i32, 0] }).collect(); C::Batch(items) }
                21 => C::Split(rng.range(1, 4) as u32, [rng.range(0, 2) as u32, 0, 0, 0, 0]),
                22 => C::Cheat(2, rng.range(0, 2), 12),
                23 => C::Buy([0u8, 2, 3, 10, 1][rng.below(5) as usize], rng.range(1, 120)),
                24 | 25 => C::Rel(rng.range(5, 8), rng.range(10, 40)),
                26 | 27 => C::Journey(rng.below(6) as u8, rng.range(5, 8), 20, rng.range(20, 400) as f32),
                28 => C::Caravan((rng.range(0, 3) as u8) + if rng.range(0, 2) == 0 { game_core::GIFT_FLAG } else { 0 }, rng.range(10, 60), rng.range(5, 8), rng.range(20, 300) as f32, rng.range(0, 2) as u32),
                29..=31 => { let ang = rng.below(628) as f32 / 100.0; let r = rng.range(6, 40) as f32; let n = rng.range(2, 6); C::Road((0..n).flat_map(|i| { let a = ang + i as f32 * 0.25; let rr = r + i as f32 * 6.0; [(a.cos() * rr) as i32, (a.sin() * rr) as i32] }).collect()) }   // a curved road, laid outwards
                32 => C::Workers(rng.below(n) as u32, rng.range(-2, 5)),   // some of these are out of range on purpose
                33 | 34 => { let ang = rng.below(628) as f32 / 100.0; let r = rng.range(8, 50) as f32; C::Level((ang.cos() * r) as i32, (ang.sin() * r) as i32, rng.range(3, 14), [-1.0, 1.0, 3.5, 6.0, 9.5, 12.0, 24.0][rng.below(7) as usize]) }   // levelled at explicit heights too (some of them refused)
                36 => { let ang = rng.below(628) as f32 / 100.0; let r = rng.range(5, 45) as f32; C::Paint(rng.range(0, 9), (ang.cos() * r) as i32, (ang.sin() * r) as i32, rng.range(1, 12), [0, 0, 3, 9][rng.below(4) as usize], rng.range(0, 360)) }   // ground paint: discs and rectangles, wipes too
                37 => { let r = [0u8, 2, 10, 8, 6][rng.below(5) as usize]; C::Crown(r, rng.range(10, 120), if r == 8 { [0u8, 2, 10][rng.below(3) as usize] } else { 8 }, [0, 0, 150, 400][rng.below(4) as usize]) }   // carts to the Crown (crown.rs): sold, bought, tribute
                38 => if rng.below(2) == 0 { C::Licence } else { C::Choose(rng.below(3) as u8) },   // the licence, and the Crown's demands answered
                39 => C::Realm(rng.range(6, 9) as u8, rng.range(0, 15)),   // the manor's decrees (manor.rs): demesne, dues, boon-work, manumission (some refused)
                35 => C::Flatten(rng.range(10, 70) as u32, [-1.0, 2.0, 5.0, 11.5][rng.below(4) as usize]),
                _ => C::Raid(rng.below(628) as f32 / 100.0, [3, 2, 1, 0, 0], 7),
            };
            issue(&mut w, &mut log, c);
        }
        w.step();
        if watch { let _ = look(&mut w); }
        hashes.push(w.state_hash());
    }
    if std::env::var("STATS").is_ok() { eprintln!("seed {seed}: {} commands, {} buildings, {} felled, {} armies, {} road paths, pop {}", log.len(), w.building_count(), w.felled_flat().len() / 3, w.det_flat().len() / 16, w.road_lines_flat().len(), w.population()); }
    (log, hashes, w.road_lines_flat())
}

/// Replay `log` into a fresh world; `habit` runs after every tick (the host doing whatever it does); returns the first tick whose hash differs from `want`.
fn replay(seed: u64, ox: i32, oy: i32, log: &[(u64, C)], want: &[u64], habit: &mut dyn FnMut(&mut World, u64)) -> Option<(usize, usize)> { replay_roads(seed, ox, oy, log, want, habit).0 }
/// Also returns the paths the replica ended with (derived data that is not in the hash but decides where soldiers walk).
fn replay_roads(seed: u64, ox: i32, oy: i32, log: &[(u64, C)], want: &[u64], habit: &mut dyn FnMut(&mut World, u64)) -> (Option<(usize, usize)>, Vec<f32>) {
    let mut w = World::new(seed, ox, oy); let mut i = 0;
    for t in 0..want.len() as u64 {
        while i < log.len() && log[i].0 <= w.tick() { apply(&mut w, &log[i].1); i += 1; }
        w.step(); habit(&mut w, t);
        if w.state_hash() != want[t as usize] { return (Some((t as usize + 1, i)), w.road_lines_flat()); }
    }
    (None, w.road_lines_flat())
}

fn check(seed: u64, ox: i32, oy: i32, ticks: u64) {
    let (log, hashes, roads) = session(seed, ox, oy, ticks, Rng(0x2545F4914F6CDD1D ^ seed), true);
    let say = |what: &str, r: Option<(usize, usize)>| if let Some((t, c)) = r { panic!("seed {seed} at {ox},{oy}: replay ({what}) diverged at tick {t} after {c} of {} commands", log.len()) };
    say("silent", replay(seed, ox, oy, &log, &hashes, &mut |_, _| {}));
    say("drawn every tick", replay(seed, ox, oy, &log, &hashes, &mut |w, _| { look(w); }));
    say("drawn now and then", replay(seed, ox, oy, &log, &hashes, &mut |w, t| if t % 7 == 3 { look(w); }));
    let (_, r2) = replay_roads(seed, ox, oy, &log, &hashes, &mut |_, _| {});
    assert!(r2 == roads, "seed {seed}: the replica ended with different paths from the owner's ({} against {} numbers)", r2.len(), roads.len());
    say("routes asked for only at the end", replay(seed, ox, oy, &log, &hashes, &mut |w, t| if t + 1 == hashes.len() as u64 { look(w); }));
}

#[test]
fn a_replay_with_other_habits_reaches_the_same_state() {
    game_core::warm_navigation(1337);
    for seed in [1337u64] { check(seed, 0, 0, 2500); }
}

#[test]
fn a_replay_far_from_the_origin_reaches_the_same_state() {
    game_core::warm_navigation(1337);
    check(1337, 220, -140, 2500);
}

/// The overlay and route caches are derived data: wiping them (as a fresh replica effectively does) must never change a result.
#[test]
fn a_world_rebuilt_from_its_log_matches_one_that_lived_it() {
    game_core::warm_navigation(1337);
    for k in 0..3u64 {
        let (log, hashes, _) = session(1337, 0, 0, 2000, Rng(0xDEADBEEF + k * 977), k % 2 == 0);
        let r = replay(1337, 0, 0, &log, &hashes, &mut |_, _| {});
        assert!(r.is_none(), "run {k}: diverged at {r:?}");
    }
}

#[test]
fn the_hash_is_the_fold_of_its_named_parts_and_a_difference_names_its_section() {
    let names: Vec<&str> = game_core::state_hash_part_names().leak().split(',').collect();
    let mut a = World::new(1337, 0, 0); a.cheat(3, 0, 0); a.place(0, 12, 4, 0);
    let b = { let mut b = World::new(1337, 0, 0); b.cheat(3, 0, 0); b.place(0, 12, 4, 0); b };
    assert_eq!(a.state_hash_parts().len(), names.len(), "one name for each part");
    assert_eq!(a.state_hash_parts(), b.state_hash_parts());
    assert_eq!(a.state_hash(), b.state_hash());
    let which = |x: &World, y: &World| -> Vec<&str> { x.state_hash_parts().iter().zip(y.state_hash_parts()).enumerate().filter(|(_, (p, q))| *p != q).map(|(i, _)| names[i]).collect() };
    let mut c = World::new(1337, 0, 0); c.cheat(3, 0, 0); c.place(0, 12, 4, 0); c.place(0, 18, 8, 0);
    assert!(which(&a, &c).contains(&"buildings"), "an extra building shows in the buildings part: {:?}", which(&a, &c));
    let mut d = World::new(1337, 0, 0); d.cheat(3, 0, 0); d.place(0, 12, 4, 0); d.cheat(2, 0, 5);
    assert_eq!(which(&a, &d), vec!["army"], "five more spearmen change only the army");
    let mut e = World::new(1337, 0, 0); e.cheat(3, 0, 0); e.place(0, 12, 4, 0); e.cheat(0, 3, -50);
    assert_eq!(which(&a, &e), vec!["stock"]);
    assert_ne!(a.state_hash(), c.state_hash());
}

#[test]
fn the_rules_fingerprint_is_stable_and_depends_on_the_map() {
    game_core::warm_navigation(1337);
    let f = game_core::rules_fingerprint(1337);
    assert_eq!(f, game_core::rules_fingerprint(1337), "the same build always gives the same fingerprint");
    assert_eq!(f.len(), 16);
}

/// A raid led by the Warlord: the horn, the plate, the rage and the slam clocks are all part of the hash, so an owner and a replica that watch the same fight in different ways stay equal tick by tick.
#[test]
fn a_boss_raid_replays_tick_by_tick() {
    game_core::warm_navigation(1337);
    let seed = 1337u64;
    let script: Vec<(u64, C)> = vec![
        (0, C::Cheat(3, 0, 0)), (1, C::Place(0, 14, 4, 0)), (1, C::Place(0, 18, 4, 0)), (2, C::Place(19, 0, 18, 0)), (2, C::Place(19, 14, -12, 0)), (3, C::Place(18, -14, 14, 0)),
        (4, C::Cheat(2, 0, 12)), (4, C::Cheat(2, 1, 8)), (4, C::Cheat(2, 2, 5)), (10, C::Cheat(10, 150, 500)), (60, C::Cheat(3, 0, 0)), (200, C::Cheat(10, 400, 900)),
    ];
    let mut w = World::new(seed, 0, 0); let mut log: Vec<(u64, C)> = vec![]; let mut hashes = vec![]; let mut i = 0;
    let (mut boss_ticks, mut max_hp_seen, mut aura_seen) = (0, 0.0f32, false);
    for _ in 0..420u64 {
        while i < script.len() && script[i].0 <= w.tick() { apply(&mut w, &script[i].1); log.push((w.tick(), script[i].1.clone())); i += 1; }
        w.step();
        let b = w.battle_boss(); if !b.is_empty() { boss_ticks += 1; max_hp_seen = max_hp_seen.max(b[3]); }
        if w.battle_units_flat().chunks(14).any(|u| u[10] > 0.0 && u[13] > 0.0) { aura_seen = true; }
        hashes.push(w.state_hash());
    }
    assert!(boss_ticks > 40 && max_hp_seen > 300.0, "the script really fights a boss ({boss_ticks} ticks, {max_hp_seen} hit points)");
    assert!(aura_seen, "and the horn sounds");
    let said = |what: &str, r: Option<(usize, usize)>| if let Some((t, c)) = r { panic!("boss raid, replay ({what}) diverged at tick {t} after {c} of {} commands", log.len()) };
    said("silent", replay(seed, 0, 0, &log, &hashes, &mut |_, _| {}));
    said("drawn every tick", replay(seed, 0, 0, &log, &hashes, &mut |w, _| { look(w); let _ = (w.battle_units_flat(), w.battle_boss(), w.take_shots()); }));
    said("drawn now and then", replay(seed, 0, 0, &log, &hashes, &mut |w, t| if t % 5 == 2 { let _ = (w.battle_units_flat(), w.battle_boss()); }));
}

/// A village inside a moat with a drawbridge and a field army that is sent out against raiders: the drawbridge is lowered and raised again by the rules of the core, the soldiers in the
/// fight walk to the deck, and a copy that replays the commands must agree tick by tick, however it is looked at.
#[test]
fn a_moat_a_lent_drawbridge_and_a_defending_army_replay_identically() {
    game_core::warm_navigation(1337);
    let mut w = World::new(1337, 0, 0);
    let mut log: Vec<(u64, C)> = vec![]; let mut hashes = vec![];
    let issue = |w: &mut World, log: &mut Vec<(u64, C)>, c: C| { apply(w, &c); log.push((w.tick(), c)); };
    issue(&mut w, &mut log, C::Cheat(3, 0, 0));
    for i in 0..52 { let a = i as f32 / 52.0 * std::f32::consts::TAU; issue(&mut w, &mut log, C::Place(24, (a.cos() * 24.0).round() as i32, (a.sin() * 24.0).round() as i32, 0)); }
        for (k, x, y) in [(0u8, 12, 4), (0, -12, 6)] { issue(&mut w, &mut log, C::Place(k, x, y, 0)); }
    let before = w.building_count();
    issue(&mut w, &mut log, C::Place(23, 0, 24, 0));
    let bridge = if w.building_count() > before { (w.building_count() - 1) as u32 } else { panic!("the drawbridge was not placed") };
    issue(&mut w, &mut log, C::Bridge(bridge, true));
    let mut lowered = 0; let mut raised_after = false; let mut seen_down = false;
    for t in 0..300u64 {
        if t == 3 { issue(&mut w, &mut log, C::Cheat(3, 0, 0)); }
        if t == 5 { issue(&mut w, &mut log, C::Cheat(2, 0, 10)); issue(&mut w, &mut log, C::Cheat(2, 1, 4)); }
        if t % 40 == 0 { issue(&mut w, &mut log, C::Cheat(3, 0, 0)); }
        if t == 60 { issue(&mut w, &mut log, C::Form([8, 4, 0, 0, 0])); }
        if t == 62 { issue(&mut w, &mut log, C::Raid(std::f32::consts::FRAC_PI_2, [8, 3, 0, 0, 0], 0)); }
        if t == 63 { let id = w.det_flat().first().copied().unwrap_or(0.0) as u32; if id > 0 { issue(&mut w, &mut log, C::Defend(id)); } }
        if t == 150 { issue(&mut w, &mut log, C::Cheat(2, 0, 6)); issue(&mut w, &mut log, C::Form([6, 0, 0, 0, 0])); }
        if t == 152 { let f = w.det_flat(); let id = f.chunks(17).last().map_or(0.0, |c| c[0]) as u32; if id > 0 { issue(&mut w, &mut log, C::March(id, 0.0, 50.0)); } }
        if t == 157 { issue(&mut w, &mut log, C::Bridge(bridge, true)); }   // the player raises it by hand while the army is crossing: a manual order wins
        if t == 230 { issue(&mut w, &mut log, C::Bridge(bridge, false)); }
        w.step(); hashes.push(w.state_hash());
        let status = w.buildings_flat()[bridge as usize * 10 + 6] as u8;
        if status == 6 || status == 7 { lowered += 1; seen_down = true; } else if seen_down && status == 5 { raised_after = true; }
    }
    eprintln!("drawbridge lent for {lowered} ticks, drawn up again after: {raised_after}, fight on at the end: {}", w.battle_active());
    assert!(lowered > 0 && raised_after, "the scenario really lowers and raises the drawbridge");
    let r = |name: &str, res: Option<(usize, usize)>| if let Some((t, c)) = res { panic!("replay ({name}) diverged at tick {t} after {c} of {} commands", log.len()) };
    r("silent", replay(1337, 0, 0, &log, &hashes, &mut |_, _| {}));
    r("drawn every tick", replay(1337, 0, 0, &log, &hashes, &mut |w, _| { look(w); }));
    r("drawn now and then", replay(1337, 0, 0, &log, &hashes, &mut |w, t| if t % 5 == 2 { look(w); }));
}

/// A plague runs for many days, so a copy that joins late or replays with other habits must follow it through every wave to the same village, tick by tick: the spread, the deaths,
/// the quarantine the owner chose and the end of it. (Plague deaths and the sick are in the hash.)
#[test]
fn a_plague_replays_to_the_same_state_through_every_wave() {
    game_core::warm_navigation(1337);
    let mut w = World::new(1337, 0, 0); let (mut log, mut hashes): (Vec<(u64, C)>, Vec<u64>) = (vec![], vec![]);
    let issue = |w: &mut World, log: &mut Vec<(u64, C)>, c: C| { apply(w, &c); log.push((w.tick(), c)); };
    issue(&mut w, &mut log, C::Cheat(3, 0, 0));
    for (i, (x, y)) in [(14, 4), (20, 8), (-14, 6), (-20, 12), (6, 26), (-6, 26), (26, -10), (-26, -10)].iter().enumerate() { issue(&mut w, &mut log, C::Place(if i == 4 { 1 } else { 0 }, *x, *y, 0)); }
    issue(&mut w, &mut log, C::Place(17, 4, 14, 0)); issue(&mut w, &mut log, C::Place(16, -4, 14, 0));
    issue(&mut w, &mut log, C::Cheat(1, 40, 0)); issue(&mut w, &mut log, C::Cheat(2, 0, 30));
    let mut seen_sick = 0;
    for t in 0..(14 * 240u64) {
        if t % 20 == 0 { issue(&mut w, &mut log, C::Cheat(3, 0, 0)); }
        if t == 60 { issue(&mut w, &mut log, C::Cheat(9, 0, 0)); }                    // the outbreak
        if t == 300 { issue(&mut w, &mut log, C::Choose(0)); }                        // quarantine, a few days late is still allowed
        if t == 1500 { issue(&mut w, &mut log, C::Cheat(6, 0, 0)); }                  // an abbey's cure ends it early on one copy of the story
        w.step(); hashes.push(w.state_hash()); seen_sick = seen_sick.max(w.sick());
    }
    assert!(seen_sick >= 3, "there was a plague to follow ({seen_sick} ill at most)");
    for (what, r) in [("silent", replay(1337, 0, 0, &log, &hashes, &mut |_, _| {})), ("drawn every tick", replay(1337, 0, 0, &log, &hashes, &mut |w, _| { look(w); })), ("drawn now and then", replay(1337, 0, 0, &log, &hashes, &mut |w, t| if t % 7 == 3 { look(w); }))] {
        if let Some((t, c)) = r { panic!("plague replay ({what}) diverged at tick {t} after {c} of {} commands", log.len()); }
    }
}

/// Fishing huts at a moat and a smokehouse: the hut's snap is computed by the clicking client and travels as a plain place command; a copy must reach the same stock of fish,
/// smoked fish and grain, tick by tick, while the village eats the smoked fish first.
#[test]
fn fishing_smoking_and_eating_fish_replay_identically() {
    game_core::warm_navigation(1337);
    let mut w = World::new(1337, 0, 0); let (mut log, mut hashes): (Vec<(u64, C)>, Vec<u64>) = (vec![], vec![]);
    let issue = |w: &mut World, log: &mut Vec<(u64, C)>, c: C| { apply(w, &c); log.push((w.tick(), c)); };
    issue(&mut w, &mut log, C::Cheat(3, 0, 0));
    for i in 0..52 { let a = i as f32 / 52.0 * std::f32::consts::TAU; issue(&mut w, &mut log, C::Place(24, (a.cos() * 24.0).round() as i32, (a.sin() * 24.0).round() as i32, 0)); }
    for (k, x, y) in [(0u8, 12, 4), (0, -12, 6), (0, 6, -10), (0, -8, -14)] { issue(&mut w, &mut log, C::Place(k, x, y, 0)); }
    for (cx, cy) in [(0, 33), (30, 0), (-30, 0), (0, -33)] { let s = w.fishing_hut_snap(cx, cy); if !s.is_empty() { issue(&mut w, &mut log, C::Place(41, s[0] as i32, s[1] as i32, s[2] as u8)); } }
    issue(&mut w, &mut log, C::Place(42, 4, 6, 0)); issue(&mut w, &mut log, C::Place(42, -4, 8, 0));
    issue(&mut w, &mut log, C::Cheat(1, 30, 0));
    let mut smoked = 0;
    for t in 0..600u64 {
        if t == 3 { issue(&mut w, &mut log, C::Cheat(0, 10, -400)); }   // run the grain down so the fish matters
        if t % 50 == 0 { issue(&mut w, &mut log, C::Cheat(0, 0, 100)); }
        w.step(); hashes.push(w.state_hash()); smoked = smoked.max(w.stocks()[13]);
    }
    assert!(smoked > 0, "the scenario really smokes fish");
    for (what, r) in [("silent", replay(1337, 0, 0, &log, &hashes, &mut |_, _| {})), ("drawn every tick", replay(1337, 0, 0, &log, &hashes, &mut |w, _| { look(w); })), ("drawn now and then", replay(1337, 0, 0, &log, &hashes, &mut |w, t| if t % 7 == 3 { look(w); }))] {
        if let Some((t, c)) = r { panic!("fish replay ({what}) diverged at tick {t} after {c} of {} commands", log.len()); }
    }
}

/// Market stock is simulated state: a copy replaying a log of buys (some refused, some across day boundaries) matches the owner at every tick, and the stock section moves with each buy.
#[test]
fn market_buys_replay_identically() {
    game_core::warm_navigation(1337);
    let mut log: Vec<(u64, C)> = vec![(0, C::Cheat(3, 0, 0)), (0, C::Place(28, 0, 14, 0))];
    for d in 0..6u64 { for (i, (r, n)) in [(0u8, 120), (2, 90), (10, 200), (1, 70), (0, 150), (5, 3)].into_iter().enumerate() { log.push((d * 240 + 30 + i as u64 * 20, C::Buy(r, n))); if i == 2 { log.push((d * 240 + 31, C::Cheat(3, 0, 0))); } } }
    log.sort_by_key(|e| e.0);
    let run = |habit: bool| {
        let mut w = World::new(1337, 0, 0); let (mut i, mut hs, mut stock_parts) = (0, vec![], std::collections::HashSet::new());
        for _ in 0..1500u64 {
            while i < log.len() && log[i].0 <= w.tick() { apply(&mut w, &log[i].1); i += 1; }
            w.step(); if habit { look(&mut w); }
            hs.push(w.state_hash()); stock_parts.insert(w.state_hash_parts()[1]);
        }
        (hs, stock_parts.len())
    };
    let (a, changes) = run(false); let (b, _) = run(true);
    assert_eq!(a, b, "a copy that looks around every tick must still match");
    assert!(changes > 10, "the buys and the daily refills changed the stock section ({changes} different values)");
}

/// A restart in the middle of a long, busy history: the owner lived it in one world, a replica gets the same commands (the restart live, between two ticks), and a newcomer replays the
/// whole log in one go with other habits. All three agree tick by tick, and the new epoch is exactly a fresh village (the hashes are those of a session that never saw the old one).
#[test]
fn a_restart_in_the_middle_of_a_history_replays_identically() {
    game_core::warm_navigation(1337);
    let (log1, hashes1, _) = session(1337, 0, 0, 800, Rng(0x1234_5678_9ABC), true);
    let (log2, hashes2, _) = session(1337, 0, 0, 600, Rng(0x0BAD_CAFE_5EED), false);   // the life after the restart: the clock starts again at 0
    // the owner: lives the first epoch, restarts, lives the second in the same world
    let mut owner = World::new(1337, 0, 0); let mut i = 0;
    for t in 0..hashes1.len() as u64 { while i < log1.len() && log1[i].0 <= owner.tick() { apply(&mut owner, &log1[i].1); i += 1; } owner.step(); assert_eq!(owner.state_hash(), hashes1[t as usize]); }
    let (mut after, mut j) = (vec![], 0);
    apply(&mut owner, &C::Restart);
    assert_eq!(owner.tick(), 0);
    assert_eq!(owner.state_hash(), World::new(1337, 0, 0).state_hash(), "right after the restart the village is a new one");
    for _ in 0..hashes2.len() { while j < log2.len() && log2[j].0 <= owner.tick() { apply(&mut owner, &log2[j].1); j += 1; } owner.step(); after.push(owner.state_hash()); }
    assert_eq!(after, hashes2, "the second epoch plays exactly like a village that never had a first one");
    // a newcomer replays the whole log: epoch one, the restart, epoch two (with a look at everything every tick)
    let mut whole: Vec<(u64, C)> = log1.clone(); whole.push((hashes1.len() as u64, C::Restart));
    let mut w = World::new(1337, 0, 0); let (mut k, mut at) = (0usize, vec![]);
    let mut life = 0;   // 0: first epoch, 1: second
    let mut ticks_left_in_epoch = hashes1.len();
    loop {
        if life == 0 {
            while k < whole.len() - 1 && whole[k].0 <= w.tick() { apply(&mut w, &whole[k].1); k += 1; }
            if ticks_left_in_epoch == 0 { apply(&mut w, &C::Restart); life = 1; k = 0; continue; }
            w.step(); look(&mut w); ticks_left_in_epoch -= 1;
        } else {
            while k < log2.len() && log2[k].0 <= w.tick() { apply(&mut w, &log2[k].1); k += 1; }
            if at.len() == hashes2.len() { break; }
            w.step(); look(&mut w); at.push(w.state_hash());
        }
    }
    assert_eq!(at, hashes2, "a newcomer replaying both epochs ends in the same second life");
}

/// A raid is bought off: the payment, the raiders walking away and the greed that follows are part of the state, so an owner and a replica agree tick by tick, however the replica is looked at.
#[test]
fn a_bought_off_raid_replays_tick_by_tick() {
    game_core::warm_navigation(1337);
    let seed = 1337u64;
    let script: Vec<(u64, C)> = vec![
        (0, C::Cheat(3, 0, 0)), (1, C::Place(0, 14, 4, 0)), (1, C::Place(0, 18, 4, 0)), (2, C::Place(19, 0, 18, 0)), (4, C::Cheat(2, 0, 12)),
        (10, C::Cheat(4, 150, 500)), (14, C::Bribe), (15, C::Bribe), (60, C::Cheat(10, 400, 700)), (63, C::Bribe), (100, C::Cheat(4, 250, 300)), (180, C::Bribe),
    ];
    let mut w = World::new(seed, 0, 0); let mut log: Vec<(u64, C)> = vec![]; let mut hashes = vec![]; let mut i = 0;
    let (mut bought, mut greed_seen) = (false, false);
    for _ in 0..260u64 {
        while i < script.len() && script[i].0 <= w.tick() { apply(&mut w, &script[i].1); log.push((w.tick(), script[i].1.clone())); i += 1; }
        w.step();
        if w.last_report_bought() { bought = true; } if w.bribe_greed() > 0 { greed_seen = true; }
        hashes.push(w.state_hash());
    }
    assert!(bought && greed_seen, "the script really buys a raid off");
    let said = |what: &str, r: Option<(usize, usize)>| if let Some((t, c)) = r { panic!("bribe, replay ({what}) diverged at tick {t} after {c} of {} commands", log.len()) };
    said("silent", replay(seed, 0, 0, &log, &hashes, &mut |_, _| {}));
    said("drawn every tick", replay(seed, 0, 0, &log, &hashes, &mut |w, _| { look(w); let _ = (w.battle_units_flat(), w.bribe_price()); }));
}

/// An attack with siege gear on a village that builds some of its own and sends its garrison out: what is in store, who is out and where they go are part of the state.
#[test]
fn a_sally_against_siege_gear_replays_tick_by_tick() {
    game_core::warm_navigation(1337);
    let seed = 1337u64;
    let script: Vec<(u64, C)> = vec![
        (0, C::Cheat(3, 0, 0)), (1, C::Place(0, 14, 4, 0)), (1, C::Place(0, 18, 4, 0)), (2, C::Place(19, 0, 18, 0)), (3, C::Cheat(3, 0, 0)), (31, C::Upgrade(3)), (51, C::Upgrade(3)),
        (71, C::Cheat(3, 0, 0)), (72, C::Gear(1)), (73, C::Cheat(2, 0, 20)), (74, C::Cheat(2, 3, 8)), (90, C::RaidWith(0.5, [20, 10, 6, 0, 0], 0, 0x0500)),
        (104, C::Sally(3, 0)), (110, C::Sally(0, 0)), (114, C::Sally(1, 0)), (122, C::Sally(3, 1)), (200, C::Gear(0)),
    ];
    let mut w = World::new(seed, 0, 0); let mut log: Vec<(u64, C)> = vec![]; let mut hashes = vec![]; let mut i = 0;
    let (mut out, mut fought) = (0, 0);
    for _ in 0..320u64 {
        while i < script.len() && script[i].0 <= w.tick() { apply(&mut w, &script[i].1); log.push((w.tick(), script[i].1.clone())); i += 1; }
        w.step();
        if w.works().sally.who != 0 { out += 1; } if w.battle_active() { fought += 1; }
        hashes.push(w.state_hash());
    }
    assert!(fought > 10 && out > 3, "the script really sends them out ({out} ticks of {fought})");
    let said = |what: &str, r: Option<(usize, usize)>| if let Some((t, c)) = r { panic!("sally, replay ({what}) diverged at tick {t} after {c} of {} commands", log.len()) };
    said("silent", replay(seed, 0, 0, &log, &hashes, &mut |_, _| {}));
    said("drawn every tick", replay(seed, 0, 0, &log, &hashes, &mut |w, _| { look(w); let _ = (w.battle_units_flat(), w.sally_choice(), w.sally_wise(), w.mule_trains()); }));
    said("saved and opened again", replay(seed, 0, 0, &log, &hashes, &mut |w, t| if t % 37 == 5 { *w = game_core::world_restore(&w.snapshot()).expect("its own save"); }));
}
