//! Siege gear from home and the ordered sally (works.rs).
use super::*;
use crate::combat_tests::{east_wall, put_t};
use crate::siege::*;
use crate::works::*;

fn yard(tier: u8) -> World {
    let mut w = east_wall(2);
    let (hx, hy) = (w.buildings[0].x, w.buildings[0].y);
    put_t(&mut w, BARRACKS, tier, hx - 14.0, hy);
    for r in [W, PL, IR, TL] { w.stock[r as usize] = 200; }
    w
}

#[test]
fn siege_gear_is_built_at_a_good_barracks() {
    let mut w = yard(1);
    assert_eq!(w.gear_build(GEAR_TOWER), -2, "not at a small barracks");
    let mut w = yard(2);
    assert_eq!(w.gear_build(9), -1);
    assert_eq!(w.gear_build(GEAR_MINER), 0);
    assert_eq!((w.stock[W as usize], w.stock[TL as usize]), (175, 192), "it is paid for at once");
    assert_eq!(w.gear_build(GEAR_TOWER), -9, "one piece at a time");
    for _ in 0..GEAR_TIME[GEAR_MINER as usize] { w.works_step(); }
    assert_eq!(w.works().gear, [0, 1]);
    w.works.gear = [GEAR_MOST; 2];
    assert_eq!(w.gear_build(GEAR_TOWER), -7);
    w.works.gear = [0; 2]; w.stock[PL as usize] = 3;
    assert_eq!(w.gear_build(GEAR_TOWER), -6);
}

#[test]
fn an_army_takes_what_it_can_move_and_only_against_stone() {
    let mut w = yard(2);
    w.works.gear = [2, 1]; w.military_tech = 0xffff;
    assert_eq!(w.army_kit(&[30, 0, 0, 0, 0, 0], false), tactics::EQUIP_MASK, "nothing to bring against timber");
    assert_eq!(w.army_kit(&[3, 40, 2, 9, 0, 0], true), tactics::EQUIP_MASK, "five men on foot move nothing");
    let kit = w.army_kit(&[8, 0, 5, 0, 0, 0], true);
    assert_eq!(w.works().gear, [1, 0], "twelve move two: one of each");
    w.kit_back(kit);
    assert_eq!(w.works().gear, [2, 1], "whoever is not let in brings it home");
    w.gear_goes(false);
    assert_eq!(w.army_kit(&[30, 0, 0, 0, 0, 0], true), tactics::EQUIP_MASK, "unless told to leave it at home");
    // every pack survives the way to another village
    for pack in 0..16 { assert_eq!(gear_pack(gear_of(pack)), pack); }
}

#[test]
fn a_small_army_brings_its_own_tower_and_digs_at_once() {
    let mut home = yard(2);
    home.works.gear = [1, 1];
    let army = [12, 0, 0, 0, 0, 0];
    let kit = home.army_kit(&army, true);
    let mut w = east_wall(2);
    assert!(w.start_raid_with(0.0, &army, 7, kit));
    { let s = &w.battle.as_ref().unwrap().siege; assert_eq!((s.towers.len(), s.towers[0].hp), (1, TOWER_HP * TOWER_STRONG)); }
    let mut bare = east_wall(2);
    assert!(bare.start_raid_with(0.0, &army, 7, 0));
    assert!(bare.battle.as_ref().unwrap().siege.towers.is_empty(), "without gear there is none");
    let mut dug = false;
    for _ in 0..200 { w.step(); dug |= w.battle.as_ref().is_some_and(|b| !b.siege.saps.is_empty()); if !w.battle_active() { break; } }
    assert!(dug, "and the miners went to work, though there are ladders");
    // against timber the gear is of no use, and nothing of it is left behind
    let mut timber = east_wall(0);
    assert!(timber.start_raid_with(0.0, &army, 7, kit));
    assert!(timber.battle.as_ref().unwrap().siege.towers.is_empty() && timber.works().miners == 0);
}

/// A village with soldiers at their posts, and raiders at a dig under the east wall.
fn besieged(men: u32) -> World {
    let mut w = east_wall(2);
    let (hx, hy) = (w.buildings[0].x, w.buildings[0].y);
    w.army = [men, 0, 0, 0, 0, 0];
    assert!(w.start_raid(0.0, &[8, 0, 0, 0, 0, 0], 7));
    let b = w.battle.as_mut().unwrap();
    b.ladders = 0; b.siege.sap_allowed = 1; b.siege.towers.clear();
    b.siege.saps.push(Sap { x: hx + 24.0, y: hy, face: 0.0, secs: 400.0, done: 0.0, state: S_DIG });
    w
}

#[test]
fn a_sally_goes_for_the_dig_and_comes_back() {
    let mut w = besieged(24);
    assert_eq!(w.sally(SALLY_FOOT, 9), -1);
    assert_eq!(w.sally(SALLY_RIDERS, AT_DIG), -3, "there are no riders");
    assert_eq!(w.sally(SALLY_FOOT, AT_TOWER), -4, "and no tower");
    let [foot, riders, archers, things] = w.sally_choice();
    assert!(foot > 0 && riders == 0 && archers == 0 && things & 1 << AT_DIG != 0 && things & 1 << AT_TOWER == 0);
    let (hx, hy) = (w.buildings[0].x, w.buildings[0].y);
    let nearest = |w: &World| w.battle.as_ref().map_or(f32::MAX, |b| b.units.iter().filter(|u| u.side == 0 && u.alive && u.from_army).map(|u| (u.x - hx - 24.0).hypot(u.y - hy)).fold(f32::MAX, f32::min));
    let before = nearest(&w);
    assert_eq!(w.sally(SALLY_FOOT, AT_DIG), 0);
    let mut after = before;
    for _ in 0..60 { w.step(); after = after.min(nearest(&w)); if !w.battle_active() { break; } }
    eprintln!("{before:.1} m from the dig, then {after:.1} m");
    assert!(after < 7.0 && after < before, "they stood beside the dig");
    // the dig is gone: they are called back by themselves
    if let Some(b) = w.battle.as_mut() { b.siege.saps.clear(); w.step(); }
    assert_eq!(w.works().sally.who, 0);
}

#[test]
fn a_sally_can_be_called_off_and_needs_a_fight() {
    let mut w = besieged(10);
    assert_eq!(w.sally(SALLY_FOOT, AT_FOES), 0);
    assert_eq!(w.sally(0, 0), 0);
    assert_eq!(*w.works(), Works { told: w.works().told, ..Works::default() });
    assert_eq!(east_wall(2).sally(SALLY_FOOT, AT_FOES), -10);
}

#[test]
fn a_wise_captain_goes_out_only_when_he_is_the_stronger() {
    assert_eq!(besieged(30).sally_wise(), Some((SALLY_FOOT | SALLY_RIDERS, AT_DIG)));
    assert_eq!(besieged(3).sally_wise(), None);
}

#[test]
fn a_village_is_told_of_each_new_dig() {
    let mut w = besieged(10);
    w.step();
    let events = w.take_events();
    assert!(events.chunks_exact(4).any(|e| e.contains(&EV_WORKS)) || events.contains(&EV_WORKS), "{events:?}");
    assert_eq!(w.works().told, 1);
}

/// Wave after wave brings towers along: the village can still be saved and opened.
#[test]
fn many_waves_with_towers_leave_a_village_that_opens_again() {
    let mut w = besieged(24);
    for wave in 0..20 {
        w.gear_arrives(gear_pack([3, 3]));
        // (they roll away from where they came, or are broken: there is room for the next ones)
        for (k, t) in w.battle.as_mut().unwrap().siege.towers.iter_mut().enumerate() { t.x += 30.0 + k as f32; if wave % 2 == 0 { t.state = T_WRECK; t.hp = 0.0; } }
        for t in &mut w.battle.as_mut().unwrap().siege.towers { t.x = t.x.min(200.0); }
    }
    assert_eq!(w.battle.as_ref().unwrap().siege.towers.len(), TOWERS_MOST);
    assert_eq!(world_restore(&w.snapshot()).expect("it opens again").state_hash(), w.state_hash());
}

#[test]
fn gear_and_a_sally_are_saved_and_checked() {
    let mut w = besieged(24);
    let plain = east_wall(2);
    assert_ne!(plain.snapshot()[7], b'X', "a village without any of it is written as before");
    w.works.gear = [2, 1]; w.works.making = 1; w.works.left = 33; w.works.stays = true;
    assert_eq!(w.sally(SALLY_FOOT, AT_DIG), 0);
    let bytes = w.snapshot();
    assert_eq!(bytes[7], b'X');
    let mut back = world_restore(&bytes).expect("it opens again");
    assert_eq!((back.works(), back.state_hash()), (w.works(), w.state_hash()));
    for _ in 0..80 { w.step(); back.step(); }
    assert_eq!(back.state_hash(), w.state_hash(), "and goes on the same");
    // whoever changes the file gets no village
    for spoil in [|k: &mut Works| k.gear[0] = 200, |k: &mut Works| k.making = 7, |k: &mut Works| k.sally.x = f32::NAN, |k: &mut Works| k.left = u32::MAX] {
        let mut bad = w.clone(); spoil(&mut bad.works);
        assert!(world_restore(&bad.snapshot()).is_none());
    }
}
