//! High ground in battle: bows reach farther downhill and less far uphill, blows up a slope are weaker and down it harder, and a soldier climbing in a fight is slower.
use super::*;
use crate::military::{Unit, ARCHER};

/// A level field (ground at 5) with a battle under way and nobody on it yet: the test puts its own soldiers on it. Returns the world and a spot on the field.
fn field() -> (World, (f32, f32)) {
    let mut w = World::new(1337, 0, 0);
    assert_eq!(w.flatten(110, 5.0), 0);
    assert!(w.begin_battle([1, 0, 0, 0, 0, 0], 0.0, 0));
    let b = w.battle.as_mut().unwrap();
    b.t = battle::DEPLOY_SECS;
    for u in &mut b.units { u.alive = false; }
    let at = (w.buildings[0].x + 30.0, w.buildings[0].y - 20.0);
    (w, at)
}

/// A hill: a flat top of radius `r` at height `h` round (x, y), easing into the field over 4 (the shoulder of a levelled patch).
fn hill(w: &mut World, x: f32, y: f32, r: f32, h: f32) { w.flats.push([x, y, r, h]); w.terrain_ver += 1; }

/// An attacker standing still where it is put (half way up a ladder: he can neither move nor strike back).
fn dummy(w: &mut World, x: f32, y: f32) -> usize {
    let b = w.battle.as_mut().unwrap();
    let mut u = Unit::new(1, 0, x, y, std::f32::consts::PI); u.climb = 50.0;
    b.units.push(u); b.units.len() - 1
}

fn ours(w: &mut World, kind: u8, x: f32, y: f32) -> usize {
    let b = w.battle.as_mut().unwrap();
    let mut u = Unit::new(0, kind, x, y, 0.0); u.cd = 0.0;
    b.units.push(u); b.units.len() - 1
}

/// Does an archer standing on ground `h_archer` loose at a foe `dist` east of him on ground `h_foe`?
fn archer_shoots(h_archer: f32, h_foe: f32, dist: f32) -> bool {
    let (mut w, (x, y)) = field();
    if h_archer != 5.0 { hill(&mut w, x, y, 3.0, h_archer); }
    if h_foe != 5.0 { hill(&mut w, x + dist, y, 3.0, h_foe); }
    assert_eq!(w.height_ground(x, y), h_archer);
    assert_eq!(w.height_ground(x + dist, y), h_foe);
    ours(&mut w, ARCHER, x, y);
    dummy(&mut w, x + dist, y);
    w.shots.clear();
    w.battle_substep();
    w.shots.iter().any(|s| s[6] == ARCHER as f32 && (s[1] - x).abs() < 0.5 && (s[2] - y).abs() < 0.5)
}

#[test]
fn an_archer_on_a_hill_reaches_further_than_on_the_flat() {
    let reach = crate::military::UNITS[ARCHER as usize].range + 2.5;   // (an archer with no post steps forward to shoot: see battle_substep)
    // on the flat: his reach and no farther
    assert!(archer_shoots(5.0, 5.0, reach - 0.25));
    assert!(!archer_shoots(5.0, 5.0, reach + 0.25));
    // six above his foe: 18% farther
    let far = reach * radii::height_reach(6.0);
    assert!((far - reach * 1.18).abs() < 1e-3);
    assert!(archer_shoots(11.0, 5.0, reach + 0.25), "from the hill he reaches past his reach on the flat");
    assert!(archer_shoots(11.0, 5.0, far - 0.25));
    assert!(!archer_shoots(11.0, 5.0, far + 0.25));
    // shooting up the hill: 15% less at most
    let short = reach * radii::height_reach(-6.0);
    assert!((short - reach * 0.85).abs() < 1e-3);
    assert!(!archer_shoots(5.0, 11.0, reach - 0.25), "uphill he falls short of his reach on the flat");
    assert!(archer_shoots(5.0, 11.0, short - 0.25));
}

#[test]
fn the_high_ground_bonus_is_capped() {
    assert_eq!(radii::height_reach(0.0), 1.0);
    assert!((radii::height_reach(40.0) - 1.24).abs() < 1e-6);
    assert!((radii::height_reach(-40.0) - 0.85).abs() < 1e-6);
    assert_eq!(battle::melee_height(1.0), 1.0);
    assert_eq!(battle::melee_height(-1.0), 1.0);
    assert_eq!(battle::uphill_pace(-1.0), 1.0);
    assert!((battle::uphill_pace(5.0) - 0.7).abs() < 1e-6);
}

/// The blow a spearman of ours deals to a foe 2.4 east of him, with the ground shaped by `shape` (given the two places).
fn blow(shape: impl Fn(&mut World, (f32, f32), (f32, f32))) -> (f32, f32) {
    let (mut w, (x, y)) = field();
    let (me, foe) = ((x, y), (x + 2.4, y));
    shape(&mut w, me, foe);
    let rise = w.height_ground(foe.0, foe.1) - w.height_ground(me.0, me.1);
    let i = ours(&mut w, 0, me.0, me.1);
    dummy(&mut w, foe.0, foe.1);
    w.battle_substep();
    let b = w.battle.as_ref().unwrap();
    let s = b.tactics.strikes.iter().find(|s| s.attacker == i).expect("the spearman strikes");
    (s.dmg, rise)
}

#[test]
fn a_blow_up_a_slope_is_weaker_and_down_it_harder() {
    let (flat, r0) = blow(|_, _, _| {});
    assert_eq!(r0, 0.0);
    let (up, r1) = blow(|w, _, foe| hill(w, foe.0 + 2.0, foe.1, 1.5, 11.0));
    assert!(r1 > battle::UPHILL_MELEE_RISE, "the foe stands higher: {r1}");
    let (down, r2) = blow(|w, me, _| hill(w, me.0 - 2.0, me.1, 1.5, 11.0));
    assert!(r2 < -battle::UPHILL_MELEE_RISE, "the foe stands lower: {r2}");
    eprintln!("blow on the flat {flat}, uphill {up} (rise {r1:.2}), downhill {down} (rise {r2:.2})");
    assert!((up / flat - battle::UPHILL_MELEE).abs() < 1e-4);
    assert!((down / flat - battle::DOWNHILL_MELEE).abs() < 1e-4);
}

/// How far a spearman of ours walks in one step back towards his post 8 east of him (no foe near), with the ground shaped by `shape`.
fn walked(shape: impl Fn(&mut World, (f32, f32))) -> (f32, f32) {
    let (mut w, (x, y)) = field();
    shape(&mut w, (x, y));
    let i = ours(&mut w, 0, x, y);
    { let u = &mut w.battle.as_mut().unwrap().units[i]; u.hx = x + 8.0; u.hy = y; }
    dummy(&mut w, x - 90.0, y);   // (far out of reach: nobody to fight)
    let h0 = w.height_ground(x, y);
    w.battle_substep();
    let u = &w.battle.as_ref().unwrap().units[i];
    let d = (u.x - x).hypot(u.y - y);
    (d, w.height_ground(u.x, u.y) - h0)
}

#[test]
fn walking_uphill_in_a_battle_is_slower() {
    let (flat, _) = walked(|_, _| {});
    let pace = crate::military::UNITS[0].speed * 0.25;
    assert!((flat - pace).abs() < 1e-4, "on the flat a full step: {flat} of {pace}");
    // half way up the shoulder of a hill whose top lies ahead of him
    let (up, climbed) = walked(|w, at| hill(w, at.0 + 5.0, at.1, 2.0, 11.0));
    assert!(climbed > 0.3, "he climbed: {climbed}");
    eprintln!("a step on the flat {flat}, uphill {up} (climbed {climbed:.2})");
    assert!(up < flat * 0.8 && up >= flat * (1.0 - battle::UPHILL_SLOPE_MAX * battle::UPHILL_SLOW) - 1e-4, "uphill he is slower, but not by more than the cap: {up} of {flat}");
    // the same slope walked down: no slower than on the flat
    let (down, dropped) = walked(|w, at| hill(w, at.0 - 4.0, at.1, 2.0, 11.0));
    assert!(dropped < -0.3, "he went down: {dropped}");
    assert!((down - flat).abs() < 1e-4, "downhill a full step: {down}");
}
