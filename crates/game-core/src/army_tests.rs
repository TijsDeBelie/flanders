//! Mixed armies on the march (foot soldiers, riders, siege engines): they keep together, and halting, splitting and merging leave every part where it is.
use super::*;
use crate::march::*;

fn world() -> World {
    let mut w = World::new(1337, 0, 0);
    w.stock = [2000; N_RES];
    assert_eq!(w.flatten(64, 6.0), 0);
    w
}

fn det(w: &World, id: u32) -> &Det { w.dets.iter().find(|d| d.id == id).expect("no such army") }
fn group(d: &Det, riders: bool) -> Option<&Grp> { d.grp.iter().find(|g| (g.units[3] > 0) == riders) }

/// A mixed army, set out from where it mustered towards a point some way off (through a stretch of forest).
fn marching(units: [u32; NK]) -> (World, u32, (f32, f32)) {
    let mut w = world();
    w.army = units;
    let id = w.det_form(&units);
    assert!(id > 0);
    for _ in 0..30 { w.step(); }
    let (x, y) = { let d = det(&w, id); (d.x, d.y) };
    // (engines cannot cut their way through a forest without soldiers: those try the other ways out of the village)
    let to = [(160.0, 40.0), (-150.0, 30.0), (20.0, 150.0), (30.0, -150.0), (-110.0, -110.0)].into_iter().map(|(dx, dy)| (x + dx, y + dy))
        .find(|&(tx, ty)| w.det_march(id, tx, ty, false, 0.0, 0.0) == 0).expect("somewhere to march to");
    (w, id, to)
}

#[test]
fn the_riders_and_engines_of_a_marching_army_keep_with_the_foot_soldiers() {
    let (mut w, id, _) = marching([10, 6, 4, 4, 2, 1]);
    let (mut riders_ahead, mut engines_behind) = (0.0f32, 0.0f32);
    let mut ticks = 0;
    for t in 0..400 {
        w.step(); ticks = t;
        let d = det(&w, id);
        if matches!(d.state, S_IDLE | S_FORMATION) { break; }
        if t < 5 || d.wi >= d.path.len() { continue; }
        if let Some(g) = group(d, true) { riders_ahead = riders_ahead.max((g.x - d.x).hypot(g.y - d.y)); }
        if let Some(g) = group(d, false) { if g.speed > 0.0 { engines_behind = engines_behind.max((g.x - d.x).hypot(g.y - d.y)); } }
    }
    assert!(ticks < 400, "the army got there");
    assert!(riders_ahead < 30.0, "the knights rode beside the column, not off on their own: {riders_ahead} from the head at most");
    assert!(engines_behind < 60.0, "the soldiers did not leave their moving engines far behind: {engines_behind}");
}

#[test]
fn a_halted_army_gathers_where_its_head_stands() {
    let (mut w, id, _) = marching([10, 6, 4, 4, 2, 1]);
    for _ in 0..60 { w.step(); }
    let (hx, hy) = { let d = det(&w, id); assert!(!d.grp.is_empty(), "the riders and engines march apart"); (d.x, d.y) };
    w.det_halt(id);
    let mut done = false;
    for _ in 0..80 {
        w.step();
        let d = det(&w, id);
        assert!((d.x - hx).hypot(d.y - hy) < 0.01, "the head stays where it stopped");
        if d.state == S_IDLE && d.grp.is_empty() { done = true; break; }
    }
    assert!(done, "the riders and engines came to it and it made camp");
}

#[test]
fn splitting_a_marching_army_leaves_each_part_where_it_is() {
    let (mut w, id, to) = marching([10, 6, 4, 4, 2, 1]);
    for _ in 0..40 { w.step(); }
    let d = det(&w, id).clone();
    let riders = group(&d, true).expect("riders apart").clone();
    let engines = group(&d, false).expect("engines apart").clone();
    let knights = w.det_split(id, &[0, 0, 0, 4, 0, 0]);
    assert!(knights > 0);
    let k = det(&w, knights);
    assert_eq!((k.x, k.y), (riders.x, riders.y), "the knights are where they were riding");
    assert!(k.grp.is_empty() && k.wi < k.path.len() && k.state == S_MARCH, "and ride on");
    let rest = det(&w, id);
    assert_eq!((rest.x, rest.y), (d.x, d.y), "the foot soldiers stay where they were");
    assert_eq!(rest.grp.len(), 1, "with their engines still apart");
    let foot = w.det_split(id, &[10, 6, 4, 0, 0, 0]);
    assert!(foot > 0);
    let e = det(&w, id);
    assert_eq!((e.x, e.y), (engines.x, engines.y), "the engines left on their own are where they were");
    assert!(e.wi < e.path.len(), "and go on");
    // all three get where they were going, the knights first
    let mut first = None;
    for t in 0..500 {
        w.step();
        if first.is_none() && det(&w, knights).wi >= det(&w, knights).path.len() { first = Some(t); }
        if [id, knights, foot].iter().all(|&i| matches!(det(&w, i).state, S_IDLE | S_FORMATION)) { break; }
    }
    for i in [id, knights, foot] { let d = det(&w, i); assert!((d.x - to.0).hypot(d.y - to.1) < 30.0, "army {i} got there"); }
    assert!(first.is_some_and(|t| t < 60), "the knights on their own ride at their own pace: {first:?}");
}

#[test]
fn merging_brings_the_other_armys_riders_over_instead_of_moving_them_at_once() {
    let (mut w, id, _) = marching([10, 0, 0, 4, 0, 0]);
    for _ in 0..30 { w.step(); }
    let (hx, hy, rx, ry) = { let d = det(&w, id); let g = group(d, true).expect("riders apart"); (d.x, d.y, g.x, g.y) };
    let n = w.det_split(id, &[5, 0, 0, 0, 0, 0]);
    assert!(n > 0);
    assert!(w.det_merge(id, n));
    let d = det(&w, id);
    assert_eq!(d.units, [10, 0, 0, 4, 0, 0]);
    let g = group(d, true).expect("the riders still come over");
    assert_eq!((g.x, g.y), (rx, ry), "nobody jumped");
    assert!((d.x - hx).hypot(d.y - hy) < 0.01);
    for _ in 0..60 { w.step(); if det(&w, id).grp.is_empty() { break; } }
    assert!(det(&w, id).grp.is_empty(), "the riders joined the merged army");
}

#[test]
fn riders_with_engines_and_no_foot_soldiers_ride_beside_the_engines() {
    let (mut w, id, _) = marching([0, 0, 0, 4, 2, 0]);
    let d = det(&w, id);
    assert_eq!(d.grp.len(), 1, "the riders are a group beside the engines");
    let mut ahead = 0.0f32;
    for t in 0..80 { w.step(); let d = det(&w, id); if t > 5 && d.wi < d.path.len() { if let Some(g) = group(d, true) { ahead = ahead.max((g.x - d.x).hypot(g.y - d.y)); } } }
    assert!(ahead < 30.0, "they keep to the engines' pace: {ahead}");
}

/// The least distance between a soldier's place in one army's camp and one in another's.
fn closest_camps(w: &World, a: u32, b: u32) -> f32 {
    let (sa, sb) = (det(w, a).file.slots(), det(w, b).file.slots());
    assert!(!sa.is_empty() && !sb.is_empty(), "both armies made camp");
    sa.iter().flat_map(|p| sb.iter().map(move |q| (p.0 - q.0).hypot(p.1 - q.1))).fold(f32::MAX, f32::min)
}

#[test]
fn two_armies_formed_at_the_barracks_camp_side_by_side() {
    let mut w = world();
    w.army = [24, 0, 0, 0, 0, 0];
    let a = w.det_form(&[12, 0, 0, 0, 0, 0]);
    let b = w.det_form(&[12, 0, 0, 0, 0, 0]);
    assert!(a > 0 && b > 0);
    for _ in 0..30 { w.step(); }
    let gap = closest_camps(&w, a, b);
    assert!(gap > 1.0, "nobody stands in another army's place: {gap}");
}

#[test]
fn armies_sent_to_the_same_place_camp_side_by_side() {
    let (mut w, id, _) = marching([10, 6, 4, 4, 0, 0]);
    let knights = w.det_split(id, &[0, 0, 0, 4, 0, 0]);
    assert!(knights > 0);
    for _ in 0..300 { w.step(); if [id, knights].iter().all(|&i| det(&w, i).state == S_IDLE) { break; } }
    let gap = closest_camps(&w, id, knights);
    assert!(gap > 1.0, "the knights do not camp in the soldiers' places: {gap}");
}

/// Four mixed armies sent out from the barracks in four directions: one of them has to cross the river by boat.
fn four_ways() -> (World, Vec<u32>) {
    let mut w = world();
    w.army = [60, 30, 20, 20, 10, 5];
    let ids: Vec<u32> = (0..4).map(|_| w.det_form(&[12, 6, 4, 4, 2, 1])).collect();
    for _ in 0..25 { w.step(); }
    let (x, y) = { let d = det(&w, ids[0]); (d.x, d.y) };
    for (i, &id) in ids.iter().enumerate() { let a = i as f32 * 1.57; assert_eq!(w.det_march(id, x + a.cos() * 150.0, y + a.sin() * 150.0, false, 0.0, 0.0), 0); }
    (w, ids)
}

#[test]
fn an_army_crossing_by_boat_stays_in_its_boats() {
    let (mut w, ids) = four_ways();
    let mut afloat = 0;
    for _ in 0..200 {
        let before: Vec<_> = w.dets.iter().filter(|d| d.state == S_FERRY && d.phase == 1).map(|d| (d.id, d.sx, d.sy, d.path[d.wi])).collect();
        w.step();
        for (id, sx, sy, to) in before {
            let d = det(&w, id);
            if d.state != S_FERRY { continue; }
            afloat += 1;
            // on the water it goes straight from where it put out to the far bank, and nowhere else (it used to be lifted onto the nearest dry ground every few seconds and set off again)
            let (dx, dy) = (to.x - sx, to.y - sy);
            let off = ((d.x - sx) * dy - (d.y - sy) * dx).abs() / dx.hypot(dy).max(1e-3);
            assert!(off < 0.5, "army {id} left its crossing: {off} off the line");
        }
        if ids.iter().all(|&i| det(&w, i).state == S_IDLE) { break; }
    }
    assert!(afloat > 3, "an army did cross by boat ({afloat} ticks)");
    assert!(ids.iter().all(|&i| matches!(det(&w, i).state, S_IDLE | S_FORMATION)), "all four got there");
}

#[test]
fn a_route_for_siege_engines_near_the_river_does_not_search_the_whole_map() {
    let w = world();
    let _ = w.find_path(&[1, 0, 0, 0, 0, 0], 0.0, 0.0, 10.0, 0.0);   // (builds the map's grid)
    let s = std::time::Instant::now();
    let r = w.find_path(&[12, 6, 4, 4, 2, 1], -160.0, 36.0, -143.73445, 7.1116676);
    let took = s.elapsed();
    assert!(r.is_ok_and(|p| p.len() < 40), "the short way over the water, not the long way round");
    // the only dry way round is hundreds of waypoints long: searching the whole map for it at three road widths took over ten seconds
    assert!(took.as_secs_f32() < 1.5, "found in {took:?}");
}
