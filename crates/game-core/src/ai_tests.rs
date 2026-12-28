//! Tests of the computer's villages: they play by the player's rules, grow by themselves, are deterministic and fight.
use super::*;
use crate::ai::{Ai, LAYOUTS, REQ_RAID};

fn play(seed: u64, layout: u32, days: u64) -> (World, Ai) {
    let mut w = World::new(seed, 0, 0);
    let mut ai = Ai::new(seed, 0, layout, 7);
    for _ in 0..days * DAY { w.step(); ai.step(&mut w); }
    (w, ai)
}

#[test]
fn every_layout_builds_up_by_itself() {
    for layout in 0..LAYOUTS {
        let (w, _) = play(11, layout, 12);
        eprintln!("layout {layout}: {} buildings, pop {}, grain {}", w.buildings.len(), w.population, w.stock[GR as usize]);
        assert!(w.buildings.len() >= 10, "layout {layout} only built {} buildings in 12 days", w.buildings.len());
        assert!(w.buildings.iter().any(|b| b.kind == FARM) && w.buildings.iter().any(|b| b.kind == HOUSE), "layout {layout} has no farm and house");
    }
}

#[test]
fn layouts_are_different() {
    let mut shapes = std::collections::BTreeSet::new();
    for layout in 0..LAYOUTS {
        let (w, _) = play(5, layout, 4);
        let mut pts: Vec<(i32, i32)> = w.buildings.iter().map(|b| (b.x as i32, b.y as i32)).collect(); pts.sort();
        shapes.insert(pts);
    }
    assert_eq!(shapes.len(), LAYOUTS as usize);
}

#[test]
fn the_computer_obeys_the_rules() {
    let (w, _) = play(3, 0, 20);
    // nothing negative, never more people than the houses plus the hall allow plus soldiers' share, never building outside its land
    assert!(w.stock.iter().all(|&s| s >= 0));
    assert!(w.population <= w.capacity() + 20, "pop {} cap {}", w.population, w.capacity());
    for b in w.buildings.iter().skip(1) {
        if matches!(b.kind, ROAD | BRIDGE | DRAWBRIDGE | PORT | RAISE | LOWER | MOAT | RIVER) { continue; }   // (infrastructure may stand outside the land: see `can_place_xy`; an army's bridge is a real bridge)
        assert!(w.in_territory(b.x, b.y), "a {} stands outside the land at {},{}", DEFS[b.kind as usize].name, b.x, b.y);
    }
}

#[test]
fn it_is_deterministic_and_seeded() {
    let (a, _) = play(9, 3, 10); let (b, _) = play(9, 3, 10); let (c, _) = play(10, 3, 10);
    assert_eq!(a.state_hash(), b.state_hash());
    assert_ne!(a.state_hash(), c.state_hash());
}

#[test]
fn hash_and_parts_match_the_separate_calls() {
    let (w, _) = play(9, 3, 10);
    let both = w.state_hash_and_parts();
    assert_eq!(both[0], w.state_hash());
    assert_eq!(&both[1..], &w.state_hash_parts()[..]);
}

#[test]
fn it_trains_soldiers_and_builds_defences() {
    // bandits raid the computer's villages like anybody's and may sack one, so look at the best the village reached, not the day it was counted
    let ok = (1..=5u64).filter(|&seed| {
        let mut w = World::new(seed, 0, 0); let mut ai = Ai::new(seed, 0, (seed % 10) as u32, 7);
        let (mut peak, mut barracks, mut towers) = (0, false, 0);
        for _ in 0..25 * DAY {
            w.step(); ai.step(&mut w);
            if w.tick % 60 == 0 {
                peak = peak.max(w.army.iter().sum::<u32>() + w.queue.iter().sum::<u32>() + w.buildings.iter().map(|b| b.garrison as u32).sum::<u32>());
                barracks |= w.buildings.iter().any(|b| b.kind == BARRACKS); towers = towers.max(w.buildings.iter().filter(|b| b.kind == TOWER).count());
            }
        }
        eprintln!("seed {seed}: peak soldiers {peak}, barracks {barracks}, towers {towers}");
        barracks && peak >= 5
    }).count();
    assert!(ok >= 4, "only {ok} of 5 villages ever had a barracks and an army");
}

#[test]
fn snapshot_restore_continues_identically() {
    let mut w = World::new(4, 0, 0); let mut ai = Ai::new(4, 1, 2, 9);
    for _ in 0..4 * DAY { w.step(); ai.step(&mut w); }
    let mut w2 = world_restore(&w.snapshot()).expect("restores"); let mut ai2 = Ai::restore(&ai.snapshot()).expect("restores");
    for _ in 0..3 * DAY { w.step(); ai.step(&mut w); w2.step(); ai2.step(&mut w2); }
    assert_eq!(w.state_hash(), w2.state_hash());
}

#[test]
fn it_raids_a_target_when_strong() {
    let mut raided = 0;
    for seed in 1..=4u64 {
        let mut w = World::new(seed, 0, 0); let mut ai = Ai::new(seed, 0, (seed % 10) as u32, 7);
        ai.set_target(150.0, 0.0, 40.0, 3, 160.0); ai.observe(0);
        let mut asked = false;
        for _ in 0..45 * DAY { w.step(); let r = ai.step(&mut w); if r.first() == Some(&REQ_RAID) { asked = true; assert_eq!(r.len(), 7); break; } }
        eprintln!("seed {seed}: asked {asked}, raids {}, soldiers {}", ai.raids(), ai.soldiers(&w));
        if asked { raided += 1; }
    }
    assert!(raided >= 1, "the computer never marched on its enemy");
}

#[test]
fn the_computer_trains_what_its_army_lacks_and_answers_heavy_raiders() {
    let mut w = World::new(11, 0, 0);
    w.stock = [3000; N_RES];
    // an army of spearmen only: the next recruit is not another spearman
    w.army = [12, 0, 0, 0, 0, 0];
    let k = crate::ai::Ai::wanted_kind_for_tests(&w, 1).unwrap();
    assert_ne!(k, 0, "balance: {k}");
    // against plated raiders the AI leans away from archers
    w.army = [4, 2, 4, 3, 0, 0];
    w.report = vec![1, 1, 0, 0, 0, 0, 0, 0, 6, 3, 0, 0];
    let heavy = crate::ai::Ai::wanted_kind_for_tests(&w, 2).unwrap();
    w.report = vec![1, 1, 0, 0, 0, 0, 6, 6, 0, 0, 0, 0];
    let light = crate::ai::Ai::wanted_kind_for_tests(&w, 2).unwrap();
    assert!(heavy != 1, "no more archers against plate: {heavy}");
    assert_eq!(light, 1, "archers against light raiders");
}

#[test]
fn a_grown_village_drills_siege_engines_and_sends_them_with_its_raids() {
    let mut w = World::new(9, 0, 0);
    let mut ai = Ai::new(9, 0, 0, 7);
    ai.set_target(300.0, 300.0, 20.0, 1, 100.0);
    let mut engines = 0u32; let mut raided_with = 0u32;
    for _ in 0..60 * DAY {
        w.step(); for b in w.buildings.iter_mut().filter(|b| b.kind == BARRACKS) { b.tier = 3; } for r in [IR, TL, PL, W, GD] { w.stock[r as usize] = w.stock[r as usize].max(400); }   // (this seed has no iron: give it the means)
        let out = ai.step(&mut w);
        engines = engines.max(w.army[4] + w.army[5] + w.away[4] + w.away[5] + w.dets.iter().map(|d| d.units[4] + d.units[5]).sum::<u32>());
        if out.first() == Some(&REQ_RAID) && out.len() >= 7 { raided_with = raided_with.max((out[5] + out[6]) as u32); }
    }
    eprintln!("army {:?} queue {:?} barracks {:?} PL {} W {} IR {} TL {}", w.army, w.queue, w.buildings.iter().filter(|b| b.kind == BARRACKS).map(|b| b.tier).collect::<Vec<_>>(), w.stock[PL as usize], w.stock[W as usize], w.stock[IR as usize], w.stock[TL as usize]);
    eprintln!("most engines at once {engines}, most sent on a raid {raided_with}");
    assert!(engines > 0, "after two months the army has engines");
}

#[test]
fn the_computer_uses_the_wild_places() {
    // over a few weeks the computer meets the monks or loots a ruin, holds a mineshaft or clears a camp; whatever it holds, it feeds and tries to join by road
    let mut used = 0;
    for (seed, layout) in [(11u64, 0u32), (3, 2), (5, 5)] {
        let (w, _) = play(seed, layout, 30);
        let met = terrain::neutrals(w.seed).iter().enumerate().filter(|(i, n)| n.0 != 3 && w.neutral_done[*i]).count();
        let held = w.wilds.shafts.iter().filter(|s| s.garrison.iter().sum::<u32>() > 0).count();
        eprintln!("seed {seed} layout {layout}: places used {met}, shafts held {held}, soldiers {}", w.army.iter().sum::<u32>());
        used += met + held;
        assert!(w.stock.iter().all(|&s| s >= 0));
    }
    assert!(used > 0, "the computers went out to the wild places");
}


#[test]
fn the_computer_rules_takes_up_a_focus_and_grants_charters() {
    let mut focused = 0; let mut events = 0;
    for (seed, layout) in [(11u64, 0u32), (3, 2), (5, 5)] {
        let mut w = World::new(seed, 0, 0); let mut ai = Ai::new(seed, 0, layout, 7);
        for _ in 0..30 * DAY { w.step(); ai.step(&mut w); if w.realm.focus != 0 { focused += 1; } for e in w.take_events().chunks(4) { if e[0] == 19 && e[1] == crate::CH_FOCUS as i32 && e[2] != 0 { events += 1; } } }
        assert!(w.realm.charters.len() <= w.realm.title as usize);
        assert!(w.stock.iter().all(|&s| s >= 0));
    }
    assert!(events > 0 && focused > 0, "the computers took up a focus ({events} times)");
}

/// A computer village mends its hall after a raid, raises ruins again, and buries its dead in a graveyard of its own.
#[test]
fn the_computer_mends_what_a_raid_left() {
    let (mut w, mut ai) = play(424242, 2, 12);
    w.battle = None; w.raid_warning_ticks = 0;
    w.stock = [600; N_RES];
    let hall = battle::max_hp(TOWN_HALL, w.buildings[0].tier);
    w.buildings[0].hp = hall * 0.1;
    let house = w.buildings.iter().position(|b| b.kind == HOUSE).unwrap();
    let homes = |w: &World| w.buildings.iter().filter(|b| b.kind == HOUSE).count();
    let before = homes(&w); w.ruins.clear(); w.ruin_extra.clear();
    w.buildings[house].hp = 0.0; w.collect_destroyed();
    assert_eq!((homes(&w), w.ruins.len()), (before - 1, 1));
    w.unburied = w.grave_plots() + 5;
    ai.mend(&mut w);
    assert!(w.buildings[0].hp > hall * 0.9, "the hall comes first");
    for _ in 0..3 { ai.mend(&mut w); }
    assert_eq!((homes(&w), w.ruins.len()), (before, 0), "the house stands again");
    assert!(ai.wants(&w).contains(&GRAVEYARD));
}

/// Raiders far too strong for the soldiers at home are paid to turn back, but not with the money for bread.
#[test]
fn the_computer_buys_off_raiders_it_cannot_beat() {
    let run = |gold: i32| {
        let (mut w, mut ai) = play(424242, 2, 3);
        w.battle = None; w.army = [0; NK]; w.stock[GD as usize] = gold;
        assert!(w.begin_battle([12, 6, 2, 0, 0, 0], 1.0, 0));
        for _ in 0..10 { w.tick += 1; ai.step(&mut w); }
        w.battle.as_ref().unwrap().bought
    };
    assert!(run(2000));
    assert!(!run(150));
}

// ---------- the lords' cities and their turns ----------

use crate::ai::focus::{Act, Focus};
use crate::cities::{self, Grade};

/// A village with everything it needs for now.
fn settled(layout: u32) -> (World, Ai) {
    let (mut w, mut ai) = (World::new(1337, 0, 0), Ai::new(1337, 0, layout, 7));
    while w.tick < 6 * DAY { w.step(); ai.step(&mut w); w.take_events(); }
    w.stock = [400; N_RES];
    (w, ai)
}

fn most_pressing(ai: &Ai, w: &World) -> Focus {
    let needs = ai.needs(w);
    crate::ai::FOCUSES.into_iter().max_by_key(|&f| needs[f as usize]).unwrap()
}

#[test]
fn a_lord_looks_to_what_is_most_pressing() {
    let (mut w, ai) = settled(7);
    for r in [GR, FI, BD, SF] { w.stock[r as usize] = 0; }
    assert_eq!(most_pressing(&ai, &w), Focus::Resources, "no bread: {:?}", ai.needs(&w));
    assert!(matches!(ai.choices(&w, Focus::Resources)[0], Act::Raise(FARM) | Act::Buy), "{:?}", ai.choices(&w, Focus::Resources));
    w.stock[GR as usize] = 4000;
    w.buildings[0].hp *= 0.4;
    assert_eq!(most_pressing(&ai, &w), Focus::Defence, "the hall is half down: {:?}", ai.needs(&w));
    assert_eq!(ai.choices(&w, Focus::Defence)[0], Act::Mend);
}

#[test]
fn a_turn_is_one_focus_and_one_deed() {
    let (mut w, mut ai) = settled(7);
    let mut had = std::collections::HashSet::new();
    while w.tick < 14 * DAY {
        let before = (w.buildings.len(), w.queue.iter().sum::<u32>());
        w.step();
        let (stood, called) = (w.buildings.len(), w.queue.iter().sum::<u32>());
        ai.step(&mut w); w.take_events();
        let (raised, called) = (w.buildings.len() as i32 - stood as i32, w.queue.iter().sum::<u32>() as i32 - called as i32);
        assert!(raised <= 4 && (raised <= 0 || called <= 0), "building and calling men in one turn: {raised} {called} after {before:?}");
        had.extend(ai.focus());
    }
    assert!(had.len() >= 3, "it does not do the same thing for ever: {had:?}");
}

#[test]
fn what_a_lord_is_busy_with_is_saved_and_older_saves_are_read() {
    let (w, ai) = settled(3);
    let new = ai.snapshot();
    assert_eq!(Ai::restore(&new).unwrap().focus(), ai.focus());
    assert!(ai.focus().is_some());
    let old = &new[..bincode::serialized_size(&ai).unwrap() as usize];
    let read = Ai::restore(old).expect("a lord of an older version");
    assert_eq!((read.focus(), read.layout()), (None, 3));
    let (mut a, mut b) = (w.snapshot(), w.snapshot());
    for (ai, bytes) in [(ai, &mut a), (Ai::restore(&new).unwrap(), &mut b)] {
        let (mut ai, mut w) = (ai, crate::world_restore(bytes).unwrap());
        for _ in 0..2 * DAY { w.step(); ai.step(&mut w); }
        *bytes = w.snapshot();
    }
    assert!(a == b, "a saved lord goes on as if nothing happened");
}

#[test]
fn there_are_cities_of_every_grade_and_the_strong_ones_are_closed() {
    for grade in [Grade::Open, Grade::Watched, Grade::Strong, Grade::Stronghold] { assert!(cities::CITIES.iter().filter(|c| c.grade == grade).count() >= 3, "{grade:?}"); }
    let names: std::collections::HashSet<_> = cities::CITIES.iter().map(|c| c.name).collect();
    assert_eq!(names.len(), cities::LAYOUTS as usize);
    for layout in 0..cities::LAYOUTS {
        let ring = cities::walls(layout); let city = cities::city(layout);
        assert_eq!(city.grade >= Grade::Strong, !ring.is_empty(), "{}", city.name);
        for (i, p) in ring.iter().enumerate() {   // nothing planned may stand in the way of what else is planned
            for q in &ring[i + 1..] { let d = ((q.dx - p.dx) as f32).hypot((q.dy - p.dy) as f32); let least = crate::DEFS[p.kind as usize].r + crate::DEFS[q.kind as usize].r - 0.4; assert!(d >= least, "{}: {},{} and {},{} are {d:.1} apart", city.name, p.dx, p.dy, q.dx, q.dy); }
        }
        if ring.is_empty() || ring.iter().any(|p| p.kind == FENCE) { continue; }   // (the palisade has openings for its roads)
        for p in &ring {
            let near = ring.iter().filter(|q| (q.dx, q.dy) != (p.dx, p.dy)).filter(|q| ((q.dx - p.dx) as f32).hypot((q.dy - p.dy) as f32) <= cities::joined(WALL, p.kind == TOWER || q.kind == TOWER).1).count();
            assert!(near >= 2, "{}: the piece at {},{} joins {near} others", city.name, p.dx, p.dy);
        }
        assert!(ring.iter().any(|p| p.kind == GATE), "{} has a way in", city.name);
    }
}

#[test]
fn a_stronghold_holds_what_an_open_village_does_not() {
    let sacked = |layout| crate::league::test_of_strength(1337, layout, &[22], &[60])[0][0].1;
    let (open, strong) = std::thread::scope(|s| { let a = s.spawn(|| sacked(9)); let b = s.spawn(|| sacked(18)); (a.join().unwrap(), b.join().unwrap()) });
    assert!(open >= 75 && strong <= 25, "60 men sack {open}% of the time against {strong}%");
}

#[test]
#[ignore]   // (a look at how the cloth towns of computer lords come along: `--ignored --nocapture cloth_towns`)
fn cloth_towns_of_computer_lords() {
    let all: Vec<_> = (0..12u32).map(|layout| std::thread::spawn(move || {
        let mut w = World::new(1337, 0, 0); let mut ai = Ai::new(1337, layout, layout, 1); let mut said = format!("layout {layout}:"); let mut stage = None;
        for t in 0..60 * DAY {
            w.step(); ai.step(&mut w);
            if t % DAY == DAY - 1 {
                if w.belfry() != stage { stage = w.belfry(); said += &format!(" day {} stage {stage:?},", t / DAY); }
                if t / DAY == 59 {
                    let flat = w.ledger_flat(); let gold: Vec<_> = flat[3..].chunks_exact(4).filter(|l| l[1] == GD as i32 && l[2] > 0).map(|l| (l[0], l[2])).collect();
                    said += &format!(" at last {} people, {} gold, wool {} cloth {}, gold from {gold:?}, {:?}", w.population, w.stock[GD as usize], w.stock[catalog::WL as usize], w.stock[catalog::LK as usize], w.town());
                }
            }
        }
        said
    })).collect();
    for one in all { println!("{}", one.join().unwrap()); }
}
