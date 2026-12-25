//! Companies (company.rs): blocks that form up and march without a soldier ever standing in a building, orders that are checked, and state that survives a snapshot.
use super::*;
use crate::combat_tests::put_t;
use crate::company::{CO_STRIDE, DOUBLE_RANK, HOLD_FIRE, SET_FLAGS};
use crate::tactics::{AGGRESSIVE, FALL_BACK, HOLD};
use std::f32::consts::FRAC_PI_2;

/// A flat village with a standing army and a small raid far off to the west (time to form up before anyone arrives).
fn village(army: [u32; NK]) -> World {
    let mut w = World::new(1337, 0, 0);
    assert_eq!(w.flatten(70, 6.0), 0);
    w.stock = [3000; N_RES]; w.population = 12;
    w.army = army;
    w
}

fn hall(w: &World) -> (f32, f32) { (w.buildings[0].x, w.buildings[0].y) }

/// Start the fight (a small raid from the far west) and let the companies be made.
fn fight(w: &mut World) {
    assert!(w.begin_battle([2, 0, 0, 0, 0, 0], std::f32::consts::PI, 0));
    // the raiders stand far off, so the fight lasts and nobody meets them while the companies form up and march
    let (hx, hy) = hall(w);
    for u in w.battle.as_mut().unwrap().units.iter_mut().filter(|u| u.side == 1) { u.x = hx - 900.0; u.y = hy; }
    w.battle_substep();
}

/// The first company of this side and kind.
fn company(w: &World, side: u8, kind: u8) -> u16 {
    w.battle_companies_flat().chunks(CO_STRIDE).find(|c| c[1] as u8 == side && c[2] as u8 == kind && c[4] > 0.0).map(|c| c[0] as u16).expect("a company")
}

fn members(w: &World, co: u16) -> Vec<(f32, f32)> {
    w.battle.as_ref().unwrap().units.iter().filter(|u| u.co == co && u.alive).map(|u| (u.x, u.y)).collect()
}

/// Put a company's soldiers on a clear patch of ground, in a loose crowd round (x, y).
fn gather(w: &mut World, co: u16, x: f32, y: f32) {
    // the nearest clear spots to a loose grid round (x, y), one each
    let n = w.battle.as_ref().unwrap().units.iter().filter(|u| u.co == co).count();
    let mut spots: Vec<(f32, f32)> = vec![];
    'next: for k in 0..n {
        let (gx, gy) = (x + (k % 6) as f32 * 1.2, y + (k / 6) as f32 * 1.2);
        for r in 0..40 {
            for a in 0..16 {
                let t = a as f32 * std::f32::consts::TAU / 16.0;
                let (px, py) = (gx + t.cos() * r as f32 * 0.6, gy + t.sin() * r as f32 * 0.6);
                if !w.member_blocked_inner(px, py, 0) && !spots.iter().any(|s| (s.0 - px).hypot(s.1 - py) < 1.0) { spots.push((px, py)); continue 'next; }
            }
        }
        panic!("no clear ground near ({x}, {y})");
    }
    let b = w.battle.as_mut().unwrap();
    for (u, s) in b.units.iter_mut().filter(|u| u.co == co).zip(spots) { (u.x, u.y) = s; u.hx = u.x; u.hy = u.y; u.held = false; }
}

#[test]
fn every_soldier_gets_a_company_of_his_kind_and_army_and_none_is_too_big() {
    let mut w = village([40, 12, 0, 7, 0, 0]);
    fight(&mut w);
    let b = w.battle.as_ref().unwrap();
    for u in b.units.iter().filter(|u| u.alive) {
        if company::eligible(u) {
            assert!(u.co > 0, "a soldier of the army stands in a company");
            let c = &b.tactics.companies[u.co as usize - 1];
            assert!(c.kind == u.kind && c.side == u.side && c.det == u.det);
        } else { assert_eq!(u.co, 0, "bosses, engines, militia and guards keep their own ways"); }
    }
    for id in 1..=b.tactics.companies.len() as u16 { assert!(b.units.iter().filter(|u| u.co == id).count() <= company::CO_MAX); }
    let spears = w.battle_companies_flat().chunks(CO_STRIDE).filter(|c| c[1] == 0.0 && c[2] == 0.0).count();
    assert_eq!(spears, 2, "40 spearmen make two companies");
}

#[test]
fn defender_facing_keeps_the_browser_raid_checkpoint_bits() {
    let mut w = village([0, 1, 0, 0, 0, 0]);
    assert!(w.begin_battle([2, 0, 0, 0, 0, 0], std::f32::consts::PI, 0));
    let battle = w.battle.as_mut().unwrap();
    // Positions from the first divergent native and Wasm raid checkpoint.
    battle.spawn = [f32::from_bits(0xc2d5_fbc1), f32::from_bits(0xc395_5588)];
    let archer = battle.units.iter_mut().find(|unit| unit.side == 0 && unit.from_army && unit.kind == 1).unwrap();
    archer.x = f32::from_bits(0x4059_76ce);
    archer.y = f32::from_bits(0xc395_2c4c);
    battle.ensure_companies();
    let defenders = battle.tactics.companies.iter().find(|company| company.side == 0 && company.kind == 1).unwrap();
    assert_eq!([defenders.fx.to_bits(), defenders.fy.to_bits()], [0xbf7f_ffb9, 0xbb3f_3fc7]);
}

#[test]
fn a_line_ordered_through_a_row_of_houses_stands_round_them() {
    let mut w = village([26, 0, 0, 0, 0, 0]);
    let (hx, hy) = hall(&w);
    for k in -2..=2 { put_t(&mut w, HOUSE, 0, hx + k as f32 * 7.0, hy - 24.0); }
    fight(&mut w);
    let co = company(&w, 0, 0);
    gather(&mut w, co, hx - 6.0, hy - 12.0);
    // the front runs east-west straight through the houses, facing north
    let (gx, gy, face) = (hx, hy - 24.0, -FRAC_PI_2);
    let preview = w.co_preview(co, gx, gy, face, 26, 0);
    assert_eq!(preview.len(), 2 * members(&w, co).len());
    for p in preview.chunks(2) { assert!(!w.member_blocked_inner(p[0], p[1], 0), "a place in the ranks at ({:.1}, {:.1}) is inside something", p[0], p[1]); }
    assert!(w.co_order(0, co, HOLD, gx, gy, face, 26, 0));
    for _ in 0..160 { w.battle_substep(); }
    let at = members(&w, co);
    for &(x, y) in &at { assert!(!w.member_blocked_inner(x, y, 0), "a soldier stands inside a house at ({x:.1}, {y:.1})"); }
    // along the line (it is about 30 wide), just in front of or behind the houses
    let near = at.iter().filter(|p| (p.0 - gx).abs() < 20.0 && (p.1 - gy).abs() < 12.0).count();
    assert!(near * 10 >= at.len() * 9, "the company formed up at its point: {near} of {}", at.len());
}

#[test]
fn a_narrow_street_turns_the_block_into_a_column_and_nobody_walks_through_a_house() {
    let mut w = village([24, 0, 0, 0, 0, 0]);
    let (hx, hy) = hall(&w);
    let r = solid_radius(HOUSE, 0);
    let (sx, sy) = (hx + 40.0, hy);   // (out in the open, well away from the hall)
    for k in -3..=3 { put_t(&mut w, HOUSE, 0, sx - r - 1.7, sy + k as f32 * r * 1.6); put_t(&mut w, HOUSE, 0, sx + r + 1.7, sy + k as f32 * r * 1.6); }
    fight(&mut w);
    let o = w.obst();
    let (_, _, files) = w.co_fit(&o, sx, sy, 0.0, -1.0, 12, 24, 0, false);
    assert!(files <= 3, "a street 3.4 wide takes a front of {files}");
    let (_, _, open) = w.co_fit(&o, hx - 40.0, hy, 0.0, -1.0, 12, 24, 0, false);
    assert_eq!(open, 12, "the open field takes the whole front");
    // march up the street from the south end to beyond the north end
    let co = company(&w, 0, 0);
    // they start on open ground south of the street (clear of the hall and the houses) and march to beyond its north end
    let start = (sx - 3.0, sy + 3.0 * r * 1.6 + r + 6.0);
    gather(&mut w, co, start.0, start.1);
    for (x, y) in members(&w, co) { assert!(!w.member_blocked_inner(x, y, 0), "the test puts nobody inside anything: ({x:.1}, {y:.1})"); }
    let goal = (sx, sy - 3.0 * r * 1.6 - r - 10.0);
    assert!(w.co_order(0, co, HOLD, goal.0, goal.1, -FRAC_PI_2, 12, 0));
    for _ in 0..480 {
        w.battle_substep();
        for (x, y) in members(&w, co) { assert!(!w.member_blocked_inner(x, y, 0), "a soldier walked into a house at ({x:.1}, {y:.1})"); }
    }
    // it got there, by the street or round the end of the row: whichever way the paths go
    let there = members(&w, co).iter().filter(|p| (p.0 - goal.0).hypot(p.1 - goal.1) < 12.0).count();
    assert!(there * 10 >= members(&w, co).len() * 9, "the company reached its goal: {there} of {}", members(&w, co).len());
}

#[test]
fn double_rank_halves_the_front_and_doubles_the_depth() {
    let mut w = village([20, 0, 0, 0, 0, 0]);
    let (hx, hy) = hall(&w);
    fight(&mut w);
    let co = company(&w, 0, 0);
    let depth = |p: &[f32]| p.chunks(2).map(|q| q[1] - (hy - 30.0)).fold(f32::MIN, f32::max);   // (facing north, the ranks behind stand to the south)
    let width = |p: &[f32]| { let xs: Vec<f32> = p.chunks(2).map(|q| q[0]).collect(); xs.iter().cloned().fold(f32::MIN, f32::max) - xs.iter().cloned().fold(f32::MAX, f32::min) };
    let (one, two) = (w.co_preview(co, hx + 40.0, hy - 30.0, -FRAC_PI_2, 10, 0), w.co_preview(co, hx + 40.0, hy - 30.0, -FRAC_PI_2, 10, DOUBLE_RANK));
    assert!(width(&two) < width(&one) * 0.6 && depth(&two) > depth(&one) * 1.5, "one {:.1}x{:.1}, two {:.1}x{:.1}", width(&one), depth(&one), width(&two), depth(&two));
}

#[test]
fn archers_told_to_hold_their_fire_do_not_shoot() {
    let volleys = |hold: bool| {
        let mut w = village([0, 10, 0, 0, 0, 0]);
        let (hx, hy) = hall(&w);
        fight(&mut w);
        let co = company(&w, 0, 1);
        gather(&mut w, co, hx + 20.0, hy - 20.0);
        let b = w.battle.as_mut().unwrap();
        b.t = battle::DEPLOY_SECS + 1.0;
        for u in b.units.iter_mut().filter(|u| u.side == 1) { u.x = hx + 23.0; u.y = hy - 20.0 - radii::ARCHER_RANGE + 3.0; u.kind = RAM; u.hp = 5000.0; u.maxhp = 5000.0; }
        assert!(w.co_order(0, co, HOLD, hx + 23.0, hy - 19.0, -FRAC_PI_2, 10, if hold { HOLD_FIRE } else { 0 }));
        w.take_shots();
        let mut shots = 0;
        for _ in 0..8 { w.battle_substep(); shots += w.take_shots().chunks(7).filter(|s| s[0] == 0.0).count(); }
        shots
    };
    assert!(volleys(false) > 0, "archers in range shoot");
    assert_eq!(volleys(true), 0, "archers holding their fire do not");
}

#[test]
fn orders_are_checked() {
    let mut w = village([12, 0, 0, 0, 0, 0]);
    fight(&mut w);
    let co = company(&w, 0, 0);
    let (hx, hy) = hall(&w);
    assert!(!w.co_order(42, co, HOLD, hx, hy, 0.0, 10, 0), "only the attacker's own tag orders the attackers");
    assert!(!w.co_order(0, 999, HOLD, hx, hy, 0.0, 10, 0), "no such company");
    assert!(!w.co_order(0, 0, HOLD, hx, hy, 0.0, 10, 0));
    assert!(!w.co_order(0, co, HOLD, 1e9, hy, 0.0, 10, 0), "off the map");
    assert!(!w.co_order(0, co, HOLD, f32::NAN, hy, 0.0, 10, 0));
    assert!(!w.co_order(0, co, HOLD, hx, hy, f32::INFINITY, 10, 0));
    assert!(!w.co_order(0, co, HOLD, hx, hy, 0.0, 0, 0), "a front of no files");
    assert!(!w.co_order(0, co, HOLD, hx, hy, 0.0, 31, 0));
    assert!(!w.co_order(0, co, HOLD, hx, hy, 0.0, 10, 4), "unknown flags");
    assert!(!w.co_order(0, co, 4, hx, hy, 0.0, 10, 0), "flank is a group order only");
    let attackers = company(&w, 1, 0);
    assert!(!w.co_order(0, attackers, HOLD, hx, hy, 0.0, 10, 0), "the other side's company");
    assert!(w.co_order(0, co, AGGRESSIVE, 0.0, 0.0, 0.0, 0, 0), "a stance needs no point");
    assert!(w.co_order(0, co, SET_FLAGS, 0.0, 0.0, 0.0, 0, HOLD_FIRE));
    assert!(w.co_order(0, co, FALL_BACK, hx + 1.03, hy, 0.4, 10, 0));
    let c = &w.battle.as_ref().unwrap().tactics.companies[co as usize - 1];
    assert_eq!((c.mode, c.stance, c.gx), (FALL_BACK, AGGRESSIVE, ((hx + 1.03) * 8.0).round() / 8.0), "the point is rounded like a group order's");
    // a troop group's order takes the company back into the group
    assert!(w.battle_order(0, 0, HOLD, hx, hy));
    let c = &w.battle.as_ref().unwrap().tactics.companies[co as usize - 1];
    assert_eq!((c.mode, c.stance), (0, AGGRESSIVE));
    assert!(w.battle_order(0, 4, 0, 0.0, 0.0));
    assert_eq!(w.battle.as_ref().unwrap().tactics.companies[co as usize - 1].stance, 0);
}

#[test]
fn companies_survive_a_snapshot_and_both_copies_go_on_alike() {
    let mut w = village([30, 8, 0, 4, 0, 0]);
    let (hx, hy) = hall(&w);
    fight(&mut w);
    let co = company(&w, 0, 0);
    assert!(w.co_order(0, co, HOLD, hx - 10.0, hy - 20.0, -FRAC_PI_2, 12, DOUBLE_RANK));
    let archers = company(&w, 0, 1);
    assert!(w.co_order(0, archers, HOLD, hx + 10.0, hy - 20.0, -FRAC_PI_2, 8, HOLD_FIRE));
    for _ in 0..3 { w.step(); }
    let bytes = w.snapshot();
    let mut back = world_restore(&bytes).expect("the snapshot reads back");
    assert_eq!(back.state_hash(), w.state_hash());
    assert_eq!(back.battle_unit_companies(), w.battle_unit_companies());
    for _ in 0..20 { w.step(); back.step(); }
    assert_eq!(back.state_hash(), w.state_hash(), "the copy marches the same way");
    // Snapshots from before companies still load and their soldiers regroup.
    let h = snapshot_at_layout(&bytes, b"FLWORLDH");
    assert!(world_restore(&h).is_some(), "a layout H snapshot (before ground paint) still loads");
    let old = snapshot_at_layout(&bytes, b"FLWORLDG");
    let mut old = world_restore(&old).expect("a layout G snapshot");
    assert!(old.battle.as_ref().unwrap().tactics.companies.is_empty());
    old.battle_substep();
    assert!(!old.battle.as_ref().unwrap().tactics.companies.is_empty());
}

#[test]
fn a_battle_with_places_off_the_map_is_refused() {
    let mut w = village([30, 8, 0, 4, 0, 0]);
    fight(&mut w);
    assert!(world_restore(&w.snapshot()).is_some());
    // a soldier walks to his place a metre at a time: one ten million kilometres away would never be reached
    let far = 1e10;
    type Change = fn(&mut crate::military::Battle, f32);
    let changes: [Change; 7] = [
        |b, far| b.tactics.companies[0].cx = far,
        |b, far| b.tactics.companies[0].gy = far,
        |b, far| b.tactics.companies[0].route = vec![[0.0, far]],
        |b, far| b.tactics.companies[0].fx = far,
        |b, far| b.tactics.orders[0][0].x = far,
        |b, far| b.siege.towers.push(crate::siege::Tower { x: far, y: 0.0, face: 0.0, hp: 1.0, state: 0, load: 0.0, carried: 0 }),
        |b, far| b.siege.saps.push(crate::siege::Sap { x: 0.0, y: far, face: 0.0, secs: 1.0, done: 0.0, state: 0 }),
    ];
    for (k, change) in changes.into_iter().enumerate() {
        let mut odd = world_restore(&w.snapshot()).unwrap();
        change(odd.battle.as_mut().unwrap(), far);
        assert!(world_restore(&odd.snapshot()).is_none(), "change {k}");
    }
}

#[test]
fn a_damaged_company_block_is_refused() {
    let mut w = village([12, 0, 0, 0, 0, 0]);
    fight(&mut w);
    let mut bytes = snapshot_at_layout(&w.snapshot(), b"FLWORLDH");
    let n = bytes.len();
    bytes[n - 4..].copy_from_slice(&(u32::MAX).to_le_bytes());
    assert!(world_restore(&bytes).is_none());
}

#[test]
fn when_men_fall_the_ranks_behind_close_up_to_the_front() {
    let mut w = village([24, 0, 0, 0, 0, 0]);
    let (hx, hy) = hall(&w);
    fight(&mut w);
    let co = company(&w, 0, 0);
    gather(&mut w, co, hx + 40.0, hy - 10.0);
    let (gx, gy) = (hx + 40.0, hy - 30.0);
    assert!(w.co_order(0, co, HOLD, gx, gy, -FRAC_PI_2, 8, 0));   // three ranks of eight, facing north
    for _ in 0..200 { w.battle_substep(); }
    let front = |w: &World| members(w, co).iter().filter(|p| (p.1 - gy).abs() < 0.8).count();
    assert_eq!(front(&w), 8, "the front rank stands full");
    // the whole front rank falls
    let b = w.battle.as_mut().unwrap();
    let fallen: Vec<usize> = b.units.iter().enumerate().filter(|(_, u)| u.co == co && u.alive && (u.y - gy).abs() < 0.8).map(|(i, _)| i).collect();
    for i in fallen { b.units[i].alive = false; b.units[i].hp = 0.0; }
    assert_eq!(front(&w), 0);
    for _ in 0..60 { w.battle_substep(); }
    assert_eq!(front(&w), 8, "men from behind stepped up into the front rank");
    assert_eq!(members(&w, co).len(), 16);
}
