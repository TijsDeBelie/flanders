//! The siege of the Crown and the punitive army (siege_crown.rs; docs/FEUDAL-PLAN.md "Phase 2c as built").
use super::*;
use crate::siege_crown::*;

const SEED: u64 = 7;

fn city() -> World { World::royal_city(SEED) }
fn rs(w: &World) -> &RoyalSiege { w.royal.as_ref().expect("the royal city") }
fn rs_mut(w: &mut World) -> &mut RoyalSiege { w.royal.as_mut().expect("the royal city") }
/// Every royal soldier on the field falls (not through the fight: the stage's bookkeeping is what is tested).
fn kill_royals(w: &mut World) { if let Some(b) = w.battle.as_mut() { for u in b.units.iter_mut().filter(|u| u.side == 0) { u.alive = false; u.hp = 0.0; } } }
/// All the men the Crown has put on the field this fight, alive or dead.
fn fielded(w: &World) -> u32 { w.battle.as_ref().map_or(0, |b| b.units.iter().filter(|u| u.side == 0).map(|u| u.men()).sum()) }
fn copy(w: &World) -> World { world_restore(&w.snapshot()).expect("restores") }
fn rebel() -> World { let mut w = World::new(1337, 0, 0); w.stock = [3000; N_RES]; w.army = [40, 10, 10, 0, 0, 0]; w }
fn day(w: &mut World, d: u64) { w.tick = d * DAY; w.opinion_day(); w.crown_day(); }
fn has_event(w: &World, a: i32) -> bool { w.events.chunks(4).any(|e| e[0] == EV_CROWN && e[1] == a) }
const ARMY: [u32; NK] = [100, 60, 80, 40, 10, 10];

#[test]
fn the_stages_go_from_the_bridge_walls_in_to_the_keep() {
    let w = city();
    let (cx, cy) = terrain::ROYAL_CITY;
    let d: Vec<f32> = (0..N_STAGES as i32).map(|s| { let f = w.royal_front(s); (f[2] - cx).hypot(f[3] - cy) }).collect();
    for s in 1..N_STAGES { assert!(d[s] < d[s - 1], "stage {s} lies inside stage {}: {d:?}", s - 1); }
    assert!(d[0] > royal::R_OUTER + 100.0 && d[1] > royal::R_OUTER + 50.0, "the two bridge walls stand out on the bridge: {d:?}");
    let st = w.royal_status();
    assert_eq!(st[0], 0, "the outer bridge wall is fought first");
    assert_eq!((st[5], st[11], st[12]), (0, 0, 0), "as built the city is whole and quiet (its roads are no damaged works)");
    assert_eq!(st[16..23], STAGE_GARRISON.map(|g| g as i32)); assert!(STAGE_GARRISON.iter().sum::<u32>() >= 2000);
    assert_eq!(st[3] as u32, RESERVE_CAP);
}

#[test]
fn a_stage_falls_when_its_garrison_is_spent_and_the_attackers_go_on_to_the_next() {
    let mut w = city();
    assert_eq!(w.royal_assault(&ARMY, 5, 0), 0);
    assert_eq!(w.royal_assault(&ARMY, 6, 0), -3, "one fight at a time");
    assert_eq!(w.royal_assault(&[10, 0, 0, 0, 0, 0], 5, 0), 1, "the same village joins its own assault");
    let posts = w.battle.as_ref().unwrap().units.iter().filter(|u| u.side == 0 && u.held).count();
    assert!(posts > 0, "crossbowmen stand on the bridge wall");
    for _ in 0..200 { if rs(&w).stage > 0 { break; } kill_royals(&mut w); w.royal_step(); }
    assert_eq!(rs(&w).stage, 1, "the outer bridge wall has fallen");
    assert_eq!(rs(&w).garrison[0], 0); assert_eq!(rs(&w).garrison[1] + fielded(&w), STAGE_GARRISON[1], "the next stage's men come out");
    assert!(w.battle.is_some(), "the attackers go straight on to the inner bridge wall");
    assert!(has_event(&w, CR_STAGE));
    assert_eq!(rs(&w).lost, STAGE_GARRISON[0], "every man of the first stage counted, four to a royal soldier");
}

#[test]
fn waves_come_out_of_the_stage_gate_up_to_its_garrison() {
    let mut w = city();
    rs_mut(&mut w).garrison[0] = 1500;   // (more than one field holds, for the test)
    assert_eq!(w.royal_assault(&ARMY, 5, 0), 0);
    let gate = w.royal_front(0);
    let field = |w: &World| w.battle.as_ref().unwrap().units.iter().filter(|u| u.side == 0 && u.alive && !u.held && u.kind != ARCHER).count() as u32;
    assert!(field(&w) > 0 && w.battle.as_ref().unwrap().units.iter().filter(|u| u.side == 0 && u.alive).count() as u32 <= FIELD_BODIES);
    assert_eq!(fielded(&w) + rs(&w).garrison[0], 1500, "nobody is made up");
    for u in w.battle.as_ref().unwrap().units.iter().filter(|u| u.side == 0 && !u.held && u.weight > 1) {
        assert!((u.x - gate[2]).hypot(u.y - gate[3]) < 80.0, "the wave comes out of the gate (a column of six behind it)");
        assert!(u.weight <= ROYAL_WEIGHT);
    }
    let waves = rs(&w).waves;
    kill_royals(&mut w); w.royal_step();
    assert!(rs(&w).waves > waves, "a new wave when too few are left");
    assert_eq!(fielded(&w) + rs(&w).garrison[0], 1500);
    let full = World::royal_city(SEED);
    let mut big = full; rs_mut(&mut big).garrison[ST_OUTER as usize] = 1500; rs_mut(&mut big).stage = ST_OUTER;
    assert_eq!(big.royal_assault(&ARMY, 5, 0), 0);
    let bodies = big.battle.as_ref().unwrap().units.iter().filter(|u| u.side == 0).count() as u32;
    assert!(bodies <= FIELD_BODIES + POSTS_MAX, "no more than a field's worth of bodies ({bodies})");
    assert!(rs(&big).garrison[ST_OUTER as usize] > 0, "the rest wait behind the gate for the next wave");
}

#[test]
fn a_royal_soldier_stands_for_four_men() {
    let mut u = Unit::new(0, 0, 0.0, 0.0, 0.0);
    let one = unit_stat(&u);
    u.set_weight(ROYAL_WEIGHT);
    let st = unit_stat(&u);
    assert_eq!(st.hp, one.hp * 4.0); assert_eq!(st.dmg, one.dmg * 4.0); assert_eq!(u.maxhp, one.hp * 4.0); assert_eq!(u.men(), 4);
    assert_eq!(st.speed, one.speed); assert_eq!(st.range, one.range);
    // in a real fight: the dead are counted in men
    let mut w = city();
    assert_eq!(w.royal_assault(&ARMY, 5, tactics::EQUIP_MASK), 0);
    for _ in 0..40 { w.royal_step(); if w.battle.is_none() { break; } }
    let b = w.battle.as_ref().expect("still fighting");
    let dead: u32 = b.units.iter().filter(|u| u.side == 0 && !u.alive && !u.escaped).map(|u| u.men()).sum();
    assert!(dead > 0); assert_eq!(b.def_dead, dead, "each royal soldier down counts as the men he stood for");
    assert_eq!(w.battle_men()[0], b.units.iter().filter(|u| u.side == 0 && u.alive).map(|u| u.men()).sum::<u32>());
    assert_eq!(w.battle_weights().len(), b.units.len());
}

#[test]
fn repairs_wait_for_quiet_and_stop_while_a_siege_camp_stands() {
    let mut w = city();
    let i = w.buildings.iter().position(|b| b.kind == WALL && b.tier >= 2).unwrap();
    let max = battle::max_hp(WALL, w.buildings[i].tier);
    w.buildings[i].hp = max * 0.5; rs_mut(&mut w).garrison[2] = 100; rs_mut(&mut w).touched = w.tick;
    for _ in 0..(CROWN_QUIET - 2) { w.royal_step(); }
    assert_eq!(w.buildings[i].hp, max * 0.5, "nothing mends before the city is quiet");
    assert_eq!(w.royal_status()[5], 4);
    for _ in 0..300 { w.royal_watch(true, false); w.royal_step(); }
    assert_eq!(w.buildings[i].hp, max * 0.5, "nothing mends while a siege camp stands");
    assert_eq!(w.royal_status()[5], 2);
    for _ in 0..(CROWN_QUIET + 4) { w.royal_step(); }
    assert!((w.buildings[i].hp - max * (0.5 + CROWN_MEND as f32 / 100.0)).abs() < 0.01, "a tenth mended at the first mending");
    assert_eq!(rs(&w).garrison[2], 100 + GARRISON_REFILL, "the garrison refills from the reserve");
    for _ in 0..(MEND_EVERY * 6) { w.royal_step(); }
    assert_eq!(w.buildings[i].hp, max, "whole again after a few minutes");
}

#[test]
fn a_ruin_is_rebuilt_and_a_fallen_stage_retaken_in_quiet_times() {
    let mut w = city();
    let i = w.buildings.iter().position(|b| b.kind == WALL && b.tier >= 2).unwrap();
    let n = w.buildings.len();
    w.buildings[i].hp = 0.0; w.collect_destroyed();
    assert!(!w.ruins.is_empty() && w.buildings.len() == n - 1);
    rs_mut(&mut w).stage = 2; rs_mut(&mut w).touched = w.tick;
    for _ in 0..(CROWN_QUIET + RETAKE_EVERY) { w.royal_step(); }
    assert!(w.ruins.is_empty(), "the breach is closed");
    assert_eq!(rs(&w).stage, 1, "the Crown takes back a fallen stage");
}

#[test]
fn the_reserve_refills_slowly_and_half_as_fast_while_the_kings_road_is_held() {
    let mut w = city();
    rs_mut(&mut w).reserve = 1000;
    for _ in 0..DAY { w.royal_step(); }
    assert_eq!(rs(&w).reserve, 1000 + RESERVE_REFILL);
    for _ in 0..DAY { w.royal_watch(false, true); w.royal_step(); }
    assert_eq!(rs(&w).reserve, 1000 + RESERVE_REFILL + RESERVE_REFILL / 2);
    assert_eq!(w.royal_status()[7], 1);
    rs_mut(&mut w).reserve = RESERVE_CAP;
    for _ in 0..DAY { w.royal_step(); }
    assert_eq!(rs(&w).reserve, RESERVE_CAP, "never above the cap");
}

#[test]
fn going_against_the_crown_is_war_and_the_keep_taken_is_a_ransom_or_the_crown() {
    let mut w = rebel();
    let honour = w.honour();
    let id = w.det_form(&[20, 0, 0, 0, 0, 0]); assert!(id > 0);
    assert_eq!(w.crown_assault(id), vec![20, 0, 0, 0, 0, 0]);
    assert_eq!(w.honour(), honour - 25, "without a defiance it is a felony"); assert!(w.relation(CROWN) <= -80);
    assert!(has_event(&w, CR_SIEGE)); assert_eq!(w.crown_war_flat()[0], 1);
    // the ransom
    let mut r = copy(&w);
    let coin = r.stock[GD as usize];
    assert_eq!(r.crown_siege_end(1), 0);
    assert_eq!(r.relation(CROWN), 0, "the Crown's opinion starts again from nothing");
    let carts: i32 = r.crown.returns.iter().filter(|c| c.res == GD).map(|c| c.amount).sum();
    assert_eq!(carts + r.stock[GD as usize] - coin, RANSOM[0].1, "the ransom comes by cart");
    assert_eq!(r.crown_war_flat()[7] as u64, RANSOM_PAUSE_DAYS); assert_eq!(r.crown_war_flat()[9], 2);
    for d in 1..RANSOM_PAUSE_DAYS { day(&mut r, d); assert_eq!(r.crown.demand, 0, "no demand for a year"); assert_eq!(r.crown.owed, [0; 3]); }
    assert_eq!(r.crown_siege_end(1), -1, "the siege is over");
    // the crown
    let mut k = copy(&w);
    assert_eq!(k.crown_siege_end(2), 0);
    assert!(k.crown_siege.king); assert_eq!(k.realm.title, 3);
    k.stock[GD as usize] = 10; let g = k.stock[GD as usize]; day(&mut k, 10);
    assert_eq!(k.stock[GD as usize], g + ROYAL_INCOME[0].1, "the royal city's income"); assert_eq!(k.crown.demand, 0, "nobody demands anything of a king");
    let id = k.det_form(&[5, 0, 0, 0, 0, 0]); assert!(k.crown_assault(id).is_empty(), "a king does not besiege himself");
    // the royal city's side of it
    let mut c = city(); rs_mut(&mut c).captive = true; rs_mut(&mut c).stage = N_STAGES as u8;
    assert_eq!(c.royal_assault(&ARMY, 5, 0), -2, "the king is taken: nothing to attack");
    let mut c2 = copy(&c);
    assert_eq!(c.royal_resolve(1, 5), 0); assert!(!rs(&c).captive && rs(&c).held_by == 0);
    assert_eq!(c2.royal_resolve(2, 5), 0); assert_eq!(rs(&c2).held_by, 5); assert_eq!(c2.royal_assault(&ARMY, 5, 0), -2);
}

#[test]
fn a_lost_siege_costs_the_crowns_opinion_and_brings_the_punitive_army() {
    let mut w = rebel();
    let id = w.det_form(&[20, 0, 0, 0, 0, 0]); w.crown_assault(id);
    assert_eq!(w.crown_siege_end(0), 0);
    assert!(w.relation(CROWN) <= SIEGE_LOST_OPINION);
    assert!(w.crown_siege.punitive.is_some(), "the punitive army is certain"); assert!(has_event(&w, CR_PUNITIVE));
    assert_eq!(w.crown_siege_end(7), -2);
}

#[test]
fn a_refusal_after_a_warning_sends_the_punitive_army_which_paying_turns_back() {
    let mut w = rebel(); w.realm.title = 2; w.rel_add(CROWN, -100);
    w.crown_punish_refusal();
    assert!(w.crown_siege.punitive.is_none(), "the first refusal is a warning");
    w.crown_punish_refusal();
    let p = w.crown_siege.punitive.expect("the second sends the punitive army");
    assert!(p.units[4] >= 1 && p.units[5] >= 1, "siege engines from a count up");
    let raid = w.bandit_force(0.5);
    let men = p.units.iter().take(4).sum::<u32>() * ROYAL_WEIGHT as u32;
    assert!(men >= raid.iter().take(4).sum::<u32>() * 3 / 2, "half again a raid ({men})");
    assert_eq!(p.arrive - p.start, w.crown_ticks());
    let f = w.crown_war_flat(); assert_eq!(f[1], 1); assert_eq!(f[6], p.price[2]);
    // paying turns it back
    let mut poor = copy(&w); poor.stock[GD as usize] = 0;
    assert_eq!(poor.crown_turn_back(), -6);
    let coin = w.stock[GD as usize];
    assert_eq!(w.crown_turn_back(), 0);
    assert!(w.crown_siege.punitive.is_none()); assert_eq!(w.stock[GD as usize], coin - p.price[2]); assert!(has_event(&w, CR_TURNED_BACK));
    assert_eq!(w.crown_turn_back(), -1);
}

#[test]
fn the_punitive_army_arrives_raids_like_a_raid_and_goes_home() {
    let mut w = rebel(); w.realm.title = 2; w.rel_add(CROWN, -100); w.army = [0; NK];
    w.crown_send_punitive();
    let p = w.crown_siege.punitive.unwrap();
    w.tick = p.arrive - 1; w.crown_punitive_step(); assert!(w.battle.is_none(), "not yet");
    w.tick = p.arrive; w.crown_punitive_step();
    let b = w.battle.as_ref().expect("it attacks");
    assert_eq!(b.tag, CROWN);
    assert!(b.units.iter().filter(|u| u.side == 1 && u.kind < 4).all(|u| u.weight == ROYAL_WEIGHT));
    assert!(w.crown_siege.punitive.is_none());
    let coin = w.stock[GD as usize];
    for _ in 0..3000 { w.step(); if w.battle.is_none() { break; } }
    assert!(w.battle.is_none(), "the raid ends");
    let took = coin - w.stock[GD as usize];
    let t = crown::TRIBUTE[2];
    assert!(took >= 0 && took <= t[2].max(40) + 1000, "it takes a tribute's worth at most ({took})");
}

#[test]
fn the_siege_survives_a_snapshot_and_is_hashed() {
    let mut w = city();
    assert_eq!(w.royal_assault(&ARMY, 5, 0), 0);
    for _ in 0..12 { w.royal_step(); }
    let back = world_restore(&w.snapshot()).expect("a royal city in the middle of an assault restores");
    assert_eq!(back.royal, w.royal); assert_eq!(back.state_hash(), w.state_hash());
    assert!(back.battle.as_ref().unwrap().units.iter().zip(&w.battle.as_ref().unwrap().units).all(|(a, b)| a.weight == b.weight));
    let (mut a, mut b) = (w, back);
    for _ in 0..20 { a.royal_step(); b.royal_step(); }
    assert_eq!(a.state_hash(), b.state_hash(), "and goes on the same");
    let mut other = world_restore(&a.snapshot()).unwrap(); rs_mut(&mut other).reserve -= 1; assert_ne!(other.state_hash(), a.state_hash(), "the reserve is in the hash");
    let mut other = world_restore(&a.snapshot()).unwrap(); other.battle.as_mut().unwrap().units.iter_mut().find(|u| u.weight > 1).unwrap().weight = 2; assert_ne!(other.state_hash(), a.state_hash(), "weights are in the hash");
    let spoils: [fn(&mut World); 3] = [|w| w.royal.as_mut().unwrap().garrison[0] = 99_999, |w| w.royal.as_mut().unwrap().stage = 99, |w| w.royal.as_mut().unwrap().reserve = RESERVE_CAP + 1];
    for spoil in spoils { let mut bad = world_restore(&a.snapshot()).unwrap(); spoil(&mut bad); assert!(world_restore(&bad.snapshot()).is_none()); }
    // the village's side
    let mut v = rebel(); v.rel_add(CROWN, -100); v.crown_send_punitive();
    let back = world_restore(&v.snapshot()).unwrap();
    assert_eq!(back.crown_siege, v.crown_siege); assert_eq!(back.state_hash(), v.state_hash());
    let mut other = world_restore(&v.snapshot()).unwrap(); other.crown_siege.punitive = None; assert_ne!(other.state_hash(), v.state_hash());
    let mut bad = world_restore(&v.snapshot()).unwrap(); bad.crown_siege.outcome = 9; assert!(world_restore(&bad.snapshot()).is_none());
}

/// Turn a snapshot of the newest layout into one of layout K: the manor's block (M) and the siege's block (L) are dropped.
fn as_layout_k(bytes: &[u8]) -> Vec<u8> {
    snapshot_at_layout(bytes, b"FLWORLDK")
}

#[test]
fn a_snapshot_from_before_the_siege_still_loads() {
    let mut w = rebel(); w.realm.title = 1; w.rel_add(CROWN, -30); w.crown.owed = [5, 0, 10]; w.stock[cloth::FIRST_GOODS..].fill(0);
    let back = world_restore(&as_layout_k(&w.snapshot())).expect("an older snapshot restores");
    assert_eq!(back.crown_siege, siege_crown::CrownWar::default()); assert_eq!(back.crown, w.crown); assert_eq!(back.relation(CROWN), w.relation(CROWN));
    assert_eq!(back.state_hash(), w.state_hash(), "a village that never fought its liege hashes as before");
}

#[test]
fn the_siege_replays_the_same() {
    let run = || {
        let mut w = city();
        assert_eq!(w.royal_assault(&ARMY, 5, tactics::EQUIP_MASK), 0);
        for t in 0..400u32 { if t % 3 == 0 { w.royal_watch(true, t % 2 == 0); } w.royal_step(); }
        (w.state_hash(), w.royal_status(), w.last_report())
    };
    let a = run(); assert_eq!(a, run());
    let punish = || {
        let mut w = rebel(); w.realm.title = 2; w.rel_add(CROWN, -100); w.crown_send_punitive();
        for _ in 0..(w.crown_ticks() + 400) { w.step(); }
        (w.state_hash(), w.stock, w.crown.owed)
    };
    assert_eq!(punish(), punish());
}

/// The full wave's cost in a test: a loose bound (the bench below prints the numbers).
#[test]
fn a_full_wave_is_not_too_slow() {
    if cfg!(debug_assertions) { return; }
    let mut w = city();
    rs_mut(&mut w).garrison[0] = 1000;
    assert_eq!(w.royal_assault(&ARMY, 5, 0), 0);
    for _ in 0..12 { w.royal_step(); }
    let t = std::time::Instant::now();
    for _ in 0..20 { w.royal_step(); }
    let ms = t.elapsed().as_secs_f64() * 1000.0 / 20.0;
    assert!(ms < 60.0, "{ms} ms a tick");
}

/// How an assault goes (balance): `VARIANT="notech atktech w1" cargo test --release -p game-core --lib explore_assault -- --ignored --nocapture`.
#[test]
#[ignore]
fn explore_assault() {
    let mut w = city();
    let v = std::env::var("VARIANT").unwrap_or_default();
    if v.contains("nogun") { w.stock[CH as usize] = 0; }
    if v.contains("nobat") { for b in w.buildings.iter_mut() { b.opts &= !((1 << WALL_CROSSBOW_BIT) | (1 << WALL_GUN_BIT) | (1 << TOWER_CROSSBOW_BIT) | (1 << TOWER_GUN_BIT)); } }
    if v.contains("notech") { w.military_tech = 0; }
    let tech: u16 = if v.contains("atktech") { tactics::EQUIP_MASK } else { 0 };
    if v.contains("w1") { if let Some(r) = w.royal.as_mut() { r.garrison[0] = 60; } }
    let t0 = std::time::Instant::now();
    assert_eq!(w.royal_assault(&[100, 60, 80, 40, 10, 10], 5, tech), 0);
    println!("begin {:?}", t0.elapsed());
    let mut last = std::time::Instant::now();
    for t in 0..2400 {
        let (nb, tt) = (w.buildings.len(), std::time::Instant::now());
        let engines = w.battle.as_ref().map_or(0, |b| b.units.iter().filter(|u| u.alive && u.side == 1 && u.kind >= 4).count());
        let towers = w.battle.as_ref().map_or(0, |b| b.siege.towers.len() + b.siege.saps.len());
        w.royal_step();
        let ms = tt.elapsed().as_secs_f64() * 1000.0;
        if ms > 12.0 { println!("  slow tick {t}: {ms:.1} ms, buildings {} -> {}, engines {engines}, towers/saps {towers}", nb, w.buildings.len()); }
        if t % 50 == 0 || w.battle.is_none() {
            let st = w.royal_status();
            let men = w.battle_men();
            println!("t {t} stage {} state {} bodies {} men {:?} waves {} garrison {:?} lost {} ms/tick {:.2}", st[0], st[5], st[8], men, st[10], &st[16..23], st[15], last.elapsed().as_secs_f64() * 1000.0 / 50.0);
            last = std::time::Instant::now();
        }
        if w.battle.is_none() { println!("report {:?}", w.last_report()); break; }
    }
}

/// The cost of a full wave: 250 weighted royal bodies (1000 men) against the biggest army a raid takes (300 bodies, engines too) at the outer wall across the land
/// bridge (stone walls with crossbows and guns). `cargo test --release -p game-core --lib bench_royal_wave -- --ignored --nocapture`
#[test]
#[ignore]
fn bench_royal_wave() {
    battle::CHECK_GRID.store(false, std::sync::atomic::Ordering::Relaxed);
    let mut w = city();
    w.royal.as_mut().unwrap().garrison[0] = 1000;
    assert_eq!(w.royal_assault(&[100, 60, 80, 40, 10, 10], 5, 0), 0);
    for _ in 0..12 { w.royal_step(); }
    let (bodies, men) = w.battle.as_ref().map_or((0, 0), |b| b.units.iter().filter(|u| u.alive && u.side == 0).fold((0, 0), |(n, m), u| (n + 1, m + u.men())));
    let atk = w.battle.as_ref().map_or(0, |b| b.units.iter().filter(|u| u.alive && u.side == 1).count());
    let t = std::time::Instant::now(); let mut ticks = 0; let mut worst = 0.0f64;
    for _ in 0..40 { if w.battle.is_none() { break; } let t1 = std::time::Instant::now(); w.royal_step(); worst = worst.max(t1.elapsed().as_secs_f64() * 1000.0); ticks += 1; }
    let ms = t.elapsed().as_secs_f64() * 1000.0 / ticks.max(1) as f64;
    println!("BENCH royal wave: royal bodies {bodies} ({men} men), attackers {atk}, ticks {ticks}, ms/tick {ms:.2}, worst tick {worst:.2}, hash {}", w.state_hash());
}

