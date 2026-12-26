//! Crossbowmen: archers from the barracks posted on stone wall pieces (`garrison` of a WALL) and re-armed with a crossbow. In a raid they stand on the walk and
//! shoot bolts that go through armour.
use super::*;
use crate::battle::wall_walk_height;

fn put(w: &mut World, kind: u8, tier: u8, x: f32, y: f32) -> usize {
    let pad_h = w.base(x, y);
    w.buildings.push(Building { kind, tier, x, y, rot: 0, pad_h, progress: 0, status: 4, aux: -1, staff: 0, residents: 0, hp: battle::max_hp(kind, tier), burning: 0.0, garrison: 0, born: 0, opts: 0, fert: FERT_MAX, mode: 0, target: -1, beff: 100 });
    w.buildings.len() - 1
}

fn rich() -> World { let mut w = World::new(1337, 0, 0); w.stock = [2000; N_RES]; w.population = 60; w }

#[test]
fn crossbowmen_go_on_stone_walls_only_and_cost_a_crossbow_each() {
    let mut w = rich();
    let timber = put(&mut w, WALL, 1, 30.0, 30.0) as u32;
    let stone = put(&mut w, WALL, 2, 34.8, 30.0) as u32;
    w.army[1] = 5; w.stock[IR as usize] = 10; w.stock[TL as usize] = 10;   // (below what the stores hold, so the crossbows handed back are seen)
    assert_eq!(w.garrison_cap(timber), 0);
    assert_eq!(w.garrison_set(timber, 1), -1, "a timber wall carries nobody");
    assert_eq!(w.garrison_cap(stone), 2, "a stone piece holds two");
    let (ir, tl) = (w.stock[IR as usize], w.stock[TL as usize]);
    assert_eq!(w.garrison_set(stone, 2), 0);
    assert_eq!((w.army[1], w.stock[IR as usize], w.stock[TL as usize]), (3, ir - 2, tl - 2), "two archers leave the barracks and two crossbows are made");
    assert_eq!(w.garrison_set(stone, 3), -3, "no room for a third");
    assert_eq!(w.guards(), 2 + 2, "they count among the guards (with the hall's two)");
    assert_eq!(w.garrison_set(stone, 0), 0);
    assert_eq!((w.army[1], w.stock[IR as usize], w.stock[TL as usize]), (5, ir, tl), "they go back as archers and hand their crossbows in: taking them down costs nothing");
    w.stock[IR as usize] = 0;
    assert_eq!(w.garrison_set(stone, 1), -6, "no iron, no crossbow");
    w.army[1] = 0; w.stock[IR as usize] = 10;
    assert_eq!(w.garrison_set(stone, 1), -2, "and no archer, nobody to post");
}

#[test]
fn a_rampart_makes_room_and_takes_it_away_again() {
    let mut w = rich();
    let p = put(&mut w, WALL, 3, 30.0, 30.0) as u32;
    w.army[1] = 10;
    assert_eq!(w.garrison_cap(p), 3, "a battlement holds three");
    assert_eq!(w.set_option(p, RAMPART_BIT, true), 0);
    assert_eq!(w.garrison_cap(p), 5, "a rampart two more");
    assert_eq!(w.garrison_set(p, 5), 0);
    assert_eq!(w.set_option(p, RAMPART_BIT, false), 0);
    assert_eq!((w.buildings[p as usize].garrison, w.army[1]), (3, 7), "pulling the rampart down sends the two who no longer fit back to the barracks");
    w.stock[IR as usize] = 10; let ir = w.stock[IR as usize];
    assert!(w.demolish(p));
    assert_eq!(w.army[1], 10, "pulling the wall down sends the rest home");
    assert!(w.stock[IR as usize] >= ir + 3, "with their crossbows");
}

/// A raid of knights on a village with a stone wall between the raiders and the hall: the wall's crossbowmen (none or `n`), and how hurt the raiders are after `secs`.
fn raid_on_wall(n: u8, secs: f32) -> (f32, usize) {
    let mut w = rich();
    let (hx, hy) = (w.buildings[0].x, w.buildings[0].y);
    let p = put(&mut w, WALL, 3, hx + 20.0, hy);
    w.buildings[p].opts |= 1 << RAMPART_BIT;
    w.army[1] = 10;
    if n > 0 { assert_eq!(w.garrison_set(p as u32, n as u32), 0); }
    assert!(w.start_raid(0.0, &[0, 0, 0, 6, 0, 0], 0));
    let b = w.battle.as_ref().unwrap();
    let posted: Vec<&Unit> = b.units.iter().filter(|u| u.side == 0 && u.kind == CROSSBOW).collect();
    assert_eq!(posted.len(), n as usize, "every crossbowman stands on his wall");
    assert!(posted.iter().all(|u| u.held && u.pelev == wall_walk_height(3) && u.elev > 0.0 && (u.x - (hx + 20.0)).hypot(u.y - hy) < 1.8), "up on the walk of his own piece");
    for _ in 0..(secs / 0.25) as u32 { if w.battle.is_none() { break; } w.battle_substep(); }
    let b = w.battle.as_ref().expect("the fight is still on");
    let hurt: f32 = b.units.iter().filter(|u| u.side == 1).map(|u| u.maxhp - u.hp.max(0.0)).sum();
    let shooting = b.units.iter().filter(|u| u.side == 0 && u.kind == CROSSBOW && u.alive && (u.x - (hx + 20.0)).hypot(u.y - hy) < 1.8).count();
    (hurt, shooting)
}

#[test]
fn crossbowmen_shoot_from_their_wall_and_bolts_go_through_armour() {
    let (none, _) = raid_on_wall(0, 45.0);
    let (five, held) = raid_on_wall(5, 45.0);
    eprintln!("damage done to six knights in 45 s: no crossbowmen {none:.0}, five {five:.0}");
    assert!(five > none + 60.0, "five crossbowmen hurt the knights ({five:.0} against {none:.0})");
    assert!(held >= 1, "and they stay on their piece of wall while they shoot");
}

#[test]
fn a_bolt_ignores_armour() {
    let mut w = rich();
    assert!(w.start_raid(0.0, &[0, 0, 0, 1, 0, 0], 0));
    let b = w.battle.as_mut().unwrap();
    let k = b.units.iter().position(|u| u.side == 1 && u.kind == 3).unwrap();
    let hp = b.units[k].hp;
    World::damage_unit(b, k, 20.0);
    let blow = hp - b.units[k].hp;
    let hp = b.units[k].hp;
    World::damage_pierce(b, k, 20.0);
    let bolt = hp - b.units[k].hp;
    assert!(blow < 20.0 && (bolt - 20.0).abs() < 0.01, "a knight's armour takes something off a blow ({blow}) but nothing off a bolt ({bolt})");
}

#[test]
fn crossbowmen_who_fall_are_gone_and_those_left_come_back() {
    let mut w = rich();
    let (hx, hy) = (w.buildings[0].x, w.buildings[0].y);
    let p = put(&mut w, WALL, 2, hx + 20.0, hy);
    w.army[1] = 2;
    assert_eq!(w.garrison_set(p as u32, 2), 0);
    assert!(w.start_raid(0.0, &[2, 0, 0, 0, 0, 0], 0));
    { let b = w.battle.as_mut().unwrap(); let j = b.units.iter().position(|u| u.kind == CROSSBOW).unwrap(); b.units[j].alive = false; b.units[j].hp = 0.0; for u in b.units.iter_mut().filter(|u| u.side == 1) { u.alive = false; u.hp = 0.0; } }
    for _ in 0..40 { if w.battle.is_none() { break; } w.battle_substep(); }
    assert!(w.battle.is_none(), "the raid is over");
    assert_eq!(w.buildings[p].garrison, 1, "the one who fell is gone from the wall");
    assert_eq!(w.army[1], 0, "the other is still on it");
}

#[test]
fn on_a_bent_wall_they_line_up_along_the_wall_not_along_the_piece_s_turn() {
    // an L: the corner piece is turned along x (rot 0), but its only neighbour lies along y. The client lines its men up towards the neighbour (`wallAlong`): so must the core.
    let mut w = rich();
    let (hx, hy) = (w.buildings[0].x, w.buildings[0].y);
    let (cx, cy) = (hx + 20.0, hy);
    let p = put(&mut w, WALL, 2, cx, cy);
    put(&mut w, WALL, 2, cx, cy + 4.8);
    assert_eq!(w.wall_along(p), (0.0, 1.0), "towards the neighbouring piece");
    w.army[1] = 4;
    assert_eq!(w.garrison_set(p as u32, 2), 0);
    assert!(w.start_raid(0.0, &[2, 0, 0, 0, 0, 0], 0));
    let b = w.battle.as_ref().unwrap();
    let men: Vec<&Unit> = b.units.iter().filter(|u| u.kind == CROSSBOW && (u.hx, u.hy) == (cx, cy)).collect();
    assert_eq!(men.len(), 2);
    for u in &men { assert!((u.x - cx).abs() < 1e-4 && (u.y - cy).abs() > 0.3 && u.elev == wall_walk_height(2), "on the wall line, up on the walk: ({}, {})", u.x - cx, u.y - cy); }
    let gap = (men[0].y - men[1].y).abs();
    assert!((gap - crate::battle::WALL_POST_GAP).abs() < 1e-4, "spaced as the client draws them");
}

#[test]
fn crossbowmen_wear_the_village_s_armour_but_never_light_their_bolts() {
    let mut w = rich();
    let (hx, hy) = (w.buildings[0].x, w.buildings[0].y);
    let p = put(&mut w, WALL, 2, hx + 20.0, hy);
    w.army[1] = 2;
    assert_eq!(w.garrison_set(p as u32, 1), 0);
    assert!(w.start_raid(0.0, &[1, 0, 0, 0, 0, 0], 0));
    let b = w.battle.as_mut().unwrap();
    b.tactics.tech[0] = tactics::MAIL_ARMOR | tactics::FIRE_ARROWS;
    let c = b.units.iter().find(|u| u.kind == CROSSBOW).unwrap().clone();
    assert_eq!(b.tactics.tech_for(&c) & tactics::MAIL_ARMOR, tactics::MAIL_ARMOR, "the armoury's mail reaches the wall's crossbowmen");
    let militia = Unit::new(0, MILITIA, 0.0, 0.0, 0.0);
    assert_eq!(b.tactics.tech_for(&militia), 0, "the conscripts still fight in their own clothes");
}

#[test]
fn the_ai_mans_its_stone_walls_once_its_towers_are_full() {
    let mut w = rich();
    let (hx, hy) = (w.buildings[0].x, w.buildings[0].y);
    put(&mut w, BARRACKS, 0, hx - 20.0, hy);
    let p = put(&mut w, WALL, 2, hx + 20.0, hy);
    w.army[1] = 6;
    let mut ai = crate::ai::Ai::new(1337, 0, 0, 7);
    ai.man_posts(&mut w);
    assert_eq!(w.buildings[p].garrison, 1, "no tower to man: a crossbowman goes up on the wall");
    w.stock[IR as usize] = 2;
    ai.man_posts(&mut w);
    assert_eq!(w.buildings[p].garrison, 1, "but not with the last of the iron");
}

#[test]
fn posted_archers_and_crossbowmen_still_eat() {
    let mut w = rich();
    let (hx, hy) = (w.buildings[0].x, w.buildings[0].y);
    let wall = put(&mut w, WALL, 2, hx + 20.0, hy) as u32;
    let tower = put(&mut w, TOWER, 0, hx - 20.0, hy) as u32;
    w.army[1] = 40;
    let before = w.appetite();
    assert_eq!(w.garrison_set(wall, 2), 0);
    assert_eq!(w.garrison_set(tower, 4), 0);
    assert_eq!(w.appetite(), before, "moving archers from the barracks onto a wall or into a tower does not stop them eating");
}

#[test]
fn a_crossbowman_shoots_the_knight_not_the_spearman_in_front_of_him() {
    let mut w = rich();
    let (hx, hy) = (w.buildings[0].x, w.buildings[0].y);
    let p = put(&mut w, WALL, 3, hx + 20.0, hy);
    w.army[1] = 4;
    assert_eq!(w.garrison_set(p as u32, 3), 0);
    assert!(w.start_raid(0.0, &[8, 0, 0, 2, 0, 0], 0));
    let reach = UNITS[CROSSBOW as usize].range * radii::WALL_HEIGHT_RANGE;
    let (mut seen, mut bolts, mut at_knights) = (0usize, 0, 0);
    for _ in 0..400 {
        if w.battle.is_none() { break; }
        w.battle_substep();
        let Some(b) = w.battle.as_ref() else { break };
        let strikes = &b.tactics.strikes;
        if strikes.len() < seen { seen = 0; }
        for s in &strikes[seen..] {
            if s.kind != tactics::BOLT { continue; }
            let a = &b.units[s.attacker];
            let knight_near = b.units.iter().any(|f| f.alive && f.side == 1 && f.kind == 3 && (f.x - a.x).hypot(f.y - a.y) <= reach - 1.0);
            if knight_near { bolts += 1; if b.units[s.target].kind == 3 { at_knights += 1; } }
        }
        seen = strikes.len();
    }
    assert!(bolts >= 3, "the crossbowmen shot while a knight was in reach ({bolts})");
    assert_eq!(at_knights, bolts, "every bolt loosed with a knight in reach went at a knight");
}
