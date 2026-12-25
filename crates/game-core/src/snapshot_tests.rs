//! A snapshot of a world must be the world: restored, it plays on exactly like the original (same state hash, same roads, same bytes when written again).
use super::*;
use crate::roadcheck::busy_village;

/// Play both worlds the same way for a while: some ticks, a few commands, a raid, an army sent out.
fn play_on(w: &mut World) {
    for round in 0..6 {
        for _ in 0..140 { w.step(); }
        w.cheat(3, 0, 0);
        let _ = w.place(HOUSE, 40 + round * 7, -45, 0);
        if round == 2 { w.cheat(2, 1, 12); let _ = w.send_army(&[0, 1, 2, 3]); }
        if round == 3 { let _ = w.upgrade(3); let _ = w.demolish(5); }
    }
}

fn same_world(a: &World, b: &World, what: &str) {
    assert_eq!(a.state_hash(), b.state_hash(), "{what}: state hash");
    assert_eq!(a.roads_flat(), b.roads_flat(), "{what}: roads");
    assert_eq!(a.road_lines_flat(), b.road_lines_flat(), "{what}: road lines");
    assert_eq!(a.road_tiers_flat(), b.road_tiers_flat(), "{what}: road surfaces");
    assert!(a.snapshot() == b.snapshot(), "{what}: written out again, the bytes differ");
}

#[test]
fn a_restored_world_is_the_same_world_and_plays_on_the_same() {
    for with_moat in [false, true] {
        let mut a = busy_village(with_moat);
        for _ in 0..500 { a.step(); }
        let bytes = a.snapshot();
        let mut b = world_restore(&bytes).expect("it restores");
        same_world(&a, &b, "just restored");
        play_on(&mut a); play_on(&mut b);
        same_world(&a, &b, "after playing on");
    }
}

#[test]
fn a_snapshot_in_the_middle_of_a_battle_restores_too() {
    let mut a = busy_village(true);
    assert!(a.start_raid(0.7, &[12, 6, 6, 2, 0, 0], 1), "a raid begins");
    for _ in 0..40 { a.step(); }
    let mut b = world_restore(&a.snapshot()).expect("it restores");
    same_world(&a, &b, "mid battle");
    for _ in 0..400 { a.step(); b.step(); }
    same_world(&a, &b, "after the battle");
}

#[test]
fn bad_bytes_are_refused() {
    let a = busy_village(false);
    let mut bytes = a.snapshot();
    assert!(world_restore(&[]).is_none());
    assert!(world_restore(b"nonsense, not a world").is_none());
    let mut other = bytes.clone(); other[7] = b'Z'; assert!(world_restore(&other).is_none(), "another layout version");
    bytes.truncate(bytes.len() / 2); assert!(world_restore(&bytes).is_none(), "cut short");
}

/// A snapshot is the player's own bytes, but a corrupt one (a bad disk, a half-written record, a hand-edited backup) must be refused,
/// not restored into a world that panics on its first tick: every field the rules use as an index is checked.
#[test]
fn a_snapshot_with_impossible_fields_is_refused() {
    let base = busy_village(false);
    assert!(world_restore(&base.snapshot()).is_some(), "the untouched village restores");
    let mine = DEFS.iter().position(|d| d.req == 1).expect("a kind that needs a deposit") as u8;
    let cases: Vec<(&str, Box<dyn Fn(&mut World)>)> = vec![
        ("a building of no kind", Box::new(|w| w.buildings[1].kind = 200)),
        ("a building of a kind past the catalogue", Box::new(|w| w.buildings[1].kind = DEFS.len() as u8)),
        ("a tier past the kind's last", Box::new(|w| { let k = w.buildings[1].kind; w.buildings[1].tier = max_tier(k) + 1; })),
        ("a building nowhere", Box::new(|w| w.buildings[1].x = f32::NAN)),
        ("a building with infinite hit points", Box::new(|w| w.buildings[1].hp = f32::INFINITY)),
        ("a mine on a deposit that is not there", Box::new(move |w| { w.buildings[1].kind = mine; w.buildings[1].tier = 0; w.buildings[1].aux = w.deposits.len() as i32 + 5; })),
        ("a ruin of no kind", Box::new(|w| { w.ruins.push([10.0, 10.0, 3.0, 99.0, 0.0, 0.0]); w.ruin_extra.push(RUIN_PLAIN); })),
        ("a ruin of half a kind", Box::new(|w| { w.ruins.push([10.0, 10.0, 3.0, 1.5, 0.0, 0.0]); w.ruin_extra.push(RUIN_PLAIN); })),
        ("a ruin nowhere", Box::new(|w| { w.ruins.push([f32::NAN, 10.0, 3.0, 1.0, 0.0, 0.0]); w.ruin_extra.push(RUIN_PLAIN); })),
        ("a bridge without an end", Box::new(|w| w.bridges.push([0.0, 0.0, 1e15, 0.0]))),
        ("a bridge nowhere", Box::new(|w| w.bridges.push([f32::NAN, 0.0, 5.0, 0.0]))),
        ("a fog map cut short", Box::new(|w| { w.explored.truncate(10); })),
        ("more wild places visited than there are", Box::new(|w| w.neutral_done.push(true))),
    ];
    for (what, spoil) in &cases {
        let mut w = busy_village(false);
        spoil(&mut w);
        assert!(world_restore(&w.snapshot()).is_none(), "{what}: refused");
    }
    // an army in the field: itself or its way far off the map
    for (what, spoil) in [("an army far off the map", 0u8), ("an army on its way to infinity", 1)] {
        let mut w = busy_village(false);
        w.army[0] += 5;
        assert!(w.det_form(&[5, 0, 0, 0, 0, 0]) > 0, "an army forms");
        let (x, y) = (w.dets[0].x, w.dets[0].y);
        assert!(world_restore(&w.snapshot()).is_some(), "a real army restores");
        if spoil == 0 { w.dets[0].x = 1e15; } else { w.dets[0].path = vec![march::Wp { x, y: f32::INFINITY, mode: 2 }]; w.dets[0].x = x; w.dets[0].y = y; }
        assert!(world_restore(&w.snapshot()).is_none(), "{what}: refused");
    }
    // in a battle: a soldier of no kind, a boss that is not one
    for (what, spoil) in [("a soldier of no kind", 0u8), ("a boss past the list", 1)] {
        let mut w = busy_village(false);
        assert!(w.start_raid(0.7, &[12, 6, 6, 2, 0, 0], 1), "a raid begins");
        let u = w.battle.as_mut().unwrap().units.iter_mut().find(|u| u.side == 1).unwrap();
        if spoil == 0 { u.kind = 50; } else { u.boss = N_BOSSES as u8 + 1; }
        assert!(world_restore(&w.snapshot()).is_none(), "{what}: refused");
    }
}

/// A village saved before the newer wild places were added has a shorter list of places visited: it is filled up with "not yet",
/// as a replay from the start would have it (the rules index the list by place).
#[test]
fn a_short_list_of_wild_places_visited_is_filled_up() {
    let mut w = busy_village(false);
    let n = w.neutral_done.len();
    w.neutral_done.truncate(n - 1);
    let back = world_restore(&w.snapshot()).expect("it restores");
    assert_eq!(back.neutral_done.len(), n);
    assert!(!back.neutral_done[n - 1]);
}
