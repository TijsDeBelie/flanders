//! The Royal March and the royal city (royal_march.rs, royal.rs; docs/FEUDAL-PLAN.md phase 2b).
use super::*;

const SEEDS: [u64; 6] = [1, 7, 42, 1337, 2026, 99999];

/// A stream of sample points (xorshift), the same on every run.
fn points(seed: u64, n: usize, x0: f32, x1: f32) -> Vec<(f32, f32)> {
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut r = || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; (s >> 40) as f32 / 16_777_216.0 };
    (0..n).map(|_| (x0 + (x1 - x0) * r(), -1200.0 + 2400.0 * r())).collect()
}

/// In the west the causeway to the Holy Isle comes ashore (holy_isle.rs has tests of its own).
fn by_the_causeway(seed: u64, x: f32, y: f32) -> bool { x < 0.0 && terrain::royal_march::poly_dist(&terrain::isle(seed).road, x, y) < 41.0 }
/// And on that coast lies the Great Harbour with its moles and the road to its gate (harbour_land.rs has tests of its own).
fn by_the_harbour(seed: u64, x: f32, y: f32) -> bool {
    if x > -800.0 { return false; }
    let m = terrain::harbour(seed); let (e, n) = (x - m.quay.0, y - m.quay.1);
    // (the feet of the moles and the salt meadows round the town reach far out under water)
    (-275.0..275.0).contains(&e) && n.abs() < 330.0 || terrain::royal_march::poly_dist(&m.road, x, y) < 41.0
}

#[test]
fn the_old_land_is_unchanged_bit_for_bit() {
    for seed in SEEDS {
        let s = terrain::sites(seed);
        let m = terrain::march(seed);
        let mut changed = 0;
        for (x, y) in points(seed, 40_000, -1200.0, 1200.0).into_iter().chain(points(seed ^ 5, 20_000, 950.0, 1200.0)) {
            let old = terrain::old_land(seed, &s, x, y);
            let new = terrain::land_with_march(seed, &s, x, y);
            if old.0.to_bits() == new.0.to_bits() && old.1.to_bits() == new.1.to_bits() { continue; }
            // only sea the land bridge rises out of, next to the bridge, ever changes; ground that was land never does
            assert!(old.0 < 1.0, "seed {seed}: ({x}, {y}) was land at {} and is now {}", old.0, new.0);
            assert!(royal_march_dist(&m, x, y) < 160.0 || by_the_causeway(seed, x, y) || by_the_harbour(seed, x, y), "seed {seed}: ({x}, {y}) changed away from the land bridge");
            assert!(new.0 >= old.0);
            changed += 1;
        }
        // west of the March's join every height is what it was (the whole old map is sampled on a grid)
        for j in 0..=96 { for i in 0..=96 {
            let (x, y) = (-1200.0 + i as f32 * 25.0 * 2200.0 / 2400.0, -1200.0 + j as f32 * 25.0);
            if x >= 1000.0 || by_the_causeway(seed, x, y) || by_the_harbour(seed, x, y) { continue; }
            assert_eq!(terrain::base_height_s(seed, &s, x, y).to_bits(), terrain::old_land(seed, &s, x, y).0.to_bits());
        } }
        assert!(changed < 3000, "seed {seed}: {changed} points changed");
    }
}

fn royal_march_dist(m: &terrain::royal_march::March, x: f32, y: f32) -> f32 {
    m.spine.windows(2).map(|w| { let (a, b) = (w[0], w[1]); let (dx, dy) = (b.0 - a.0, b.1 - a.1); let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0); (x - a.0 - dx * t).hypot(y - a.1 - dy * t) }).fold(f32::MAX, f32::min)
}

#[test]
fn sites_deposits_and_wild_places_do_not_move() {
    // all of these come from the old land alone
    for seed in SEEDS {
        let s = terrain::sites(seed);
        assert!(s.iter().all(|p| p.0.abs() <= 900.0 && p.1.abs() <= 900.0));
        for d in terrain::deposits(seed) { assert!(d.x <= 1200.0); }
        for n in terrain::neutrals(seed) { assert!(n.1 <= 1200.0); }
    }
}

#[test]
fn the_land_bridge_and_the_road_are_dry_and_the_city_stands_on_a_hill() {
    for seed in SEEDS {
        let s = terrain::sites(seed);
        let m = terrain::march(seed);
        let h = |x: f32, y: f32| terrain::base_height_s(seed, &s, x, y);
        // the road: dry all the way (but for the river under the royal bridge)
        let (d0, d1) = (m.deck[0], m.deck[2]);
        for w in m.road.windows(2) {
            let l = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1); let n = ((l / 2.0).ceil() as i32).max(1);
            for k in 0..=n {
                let t = k as f32 / n as f32; let (x, y) = (w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t);
                if x > d0 && x < d1 && y.abs() < 2.0 { continue; }
                assert!(h(x, y) > 0.6, "seed {seed}: the road is wet at ({x:.0}, {y:.0}): {}", h(x, y));
                assert!(terrain::river_surface_at(seed, &s, x, y) <= h(x, y) + 0.01, "seed {seed}: river over the road at ({x:.0}, {y:.0})");
            }
        }
        // the river runs under the royal bridge
        let mid = ((d0 + d1) / 2.0, 0.0);
        assert!(h(mid.0, mid.1) < 0.0 && terrain::river_surface_at(seed, &s, mid.0, mid.1) > 4.0, "seed {seed}: no river under the royal bridge");
        // the sea on both sides of the bridge
        let (bx, by) = m.spine[2];
        assert!(h(bx, by + 160.0) < -5.0 && h(bx, by - 160.0) < -5.0, "seed {seed}: the bridge is not a bridge of land");
        // the city's plateau
        let (cx, cy) = terrain::ROYAL_CITY;
        assert!((12.0..17.0).contains(&h(cx, cy)), "seed {seed}: the city at {}", h(cx, cy));
        for k in 0..24 { let a = k as f32 * std::f32::consts::TAU / 24.0; for r in [100.0, 200.0, 270.0] { assert!(h(cx + a.cos() * r, cy + a.sin() * r) > 10.0, "seed {seed}: the plateau at {r}"); } }
        // past the east edge, the sea floor
        for y in [-1100.0, 0.0, 1100.0] { assert_eq!(h(terrain::X_MAX, y), -9.0); }
    }
}

/// Writes the map of a few seeds to the scratch directory as PPM files (testing aid): `cargo test --release --lib dump_march -- --ignored`.
#[test]
#[ignore]
fn dump_march() {
    let dir = std::env::var("DUMP_DIR").unwrap_or_else(|_| "/tmp".into());
    for seed in [1337u64, 1, 42] {
        let s = terrain::sites(seed);
        let (w, hgt) = (840usize, 480usize);
        let mut img = format!("P6 {w} {hgt} 255\n").into_bytes();
        for j in 0..hgt { for i in 0..w {
            let (x, y) = (-1200.0 + i as f32 * 5.0, -1200.0 + j as f32 * 5.0);
            let g = terrain::base_height_s(seed, &s, x, y); let st = terrain::river_surface_at(seed, &s, x, y);
            let c: [u8; 3] = if g < st { [60, 110, 220] } else if g < 0.0 { [20, 50, 110] } else if g < 1.5 { [210, 200, 140] } else if g < 20.0 { [(60.0 + g * 4.0) as u8, (140.0 + g * 3.0) as u8, 60] } else { [(120.0 + g) .min(255.0) as u8, (120.0 + g).min(255.0) as u8, (120.0 + g).min(255.0) as u8] };
            img.extend(c);
        } }
        std::fs::write(format!("{dir}/march-{seed}.ppm"), img).unwrap();
    }
}

#[test]
fn the_royal_city_is_laid_out_the_same_every_time_on_dry_ground() {
    let t = std::time::Instant::now();
    let a = World::royal_city(1337);
    let ms = t.elapsed().as_millis();
    let b = World::royal_city(1337);
    assert_eq!(a.state_hash(), b.state_hash(), "the same city on every page");
    assert_eq!(a.buildings.len(), b.buildings.len());
    println!("royal city: {} buildings in {ms} ms", a.buildings.len());
    let count = |k: u8| a.buildings.iter().filter(|b| b.kind == k).count();
    assert!(count(WALL) > 450 && count(TOWER) > 80 && count(GATE) >= 9 && count(DRAWBRIDGE) == 3 && count(MOAT) > 250 && count(KEEP) == 1 && count(HOUSE) > 100, "walls {} towers {} gates {} houses {}", count(WALL), count(TOWER), count(GATE), count(HOUSE));
    assert_eq!(a.buildings[0].kind, TOWN_HALL); assert_eq!(a.buildings[0].tier, 3);
    let (cx, cy) = terrain::ROYAL_CITY;
    for b in &a.buildings {
        if matches!(b.kind, MOAT | RIVER | LOWER | RAISE | DRAWBRIDGE | BRIDGE | ROAD) { continue; }
        let h = a.height_ground(b.x, b.y);
        let low_ok = matches!(b.kind, WALL | TOWER) && (b.x - cx).hypot(b.y - cy) > 330.0;   // (the walls across the land bridge run down the beach to the water's edge)
        assert!(h > if low_ok { 0.5 } else { 3.0 } && !a.ground_is_wet(b.x, b.y, h), "{} at ({:.0}, {:.0}) on wet or low ground: {h}", DEFS[b.kind as usize].name, b.x, b.y);
        assert!(b.pad_h.is_finite() && b.hp > 0.0);
    }
    // every wall of the top tier carries the rampart with crossbows and guns; the inner castle stands on its hill above the town, the town above the lists
    assert!(a.buildings.iter().filter(|b| b.kind == WALL && b.tier == 3).all(|b| b.opts & (1 << WALL_GUN_BIT) != 0));
    let h = |r: f32| a.height_at(cx, cy + r);
    assert!(h(70.0) > h(150.0) + 8.0, "the castle hill: {} over {}", h(70.0), h(150.0));
    assert!(h(150.0) > h(240.0) + 2.5, "the town's terrace: {} over {}", h(150.0), h(240.0));
    // the moat holds water and the neck ditch is dry and deep
    assert!(a.moat_water.iter().any(|p| (p[0] - cx).hypot(p[1] - cy) > 260.0));
    let neck = a.height_at(cx - 101.0, cy);
    assert!(neck < h(150.0) - 4.0 && !a.ground_is_wet(cx - 101.0, cy, neck), "the neck ditch at {neck}");
}

/// The royal city seen from above, as a PPM in DUMP_DIR (testing aid): `cargo test --release --lib dump_city -- --ignored`.
#[test]
#[ignore]
fn dump_city() {
    let dir = std::env::var("DUMP_DIR").unwrap_or_else(|_| "/tmp".into());
    let w = World::royal_city(1337);
    let (cx, cy) = terrain::ROYAL_CITY;
    let n = 700usize; let s = 1.0f32;
    let mut px = vec![[0u8; 3]; n * n];
    for j in 0..n { for i in 0..n {
        let (x, y) = (cx - 350.0 + i as f32 * s, cy - 350.0 + j as f32 * s);
        let g = w.height_ground(x, y);
        px[j * n + i] = if w.ground_is_wet(x, y, g) { [60, 110, 220] } else { let v = (60.0 + g * 6.0).min(255.0) as u8; [v / 2, v, v / 3] };
    } }
    for b in &w.buildings {
        let r = footprint(b.kind, b.tier).max(1.0);
        let c = match b.kind { WALL => [200, 200, 200], TOWER => [255, 255, 255], GATE => [255, 200, 0], HOUSE => [170, 90, 60], ROAD => [120, 100, 80], MOAT | RIVER => [30, 60, 200], LOWER => [90, 60, 30], DRAWBRIDGE | BRIDGE => [150, 100, 50], KEEP => [255, 0, 0], TOWN_HALL => [255, 0, 255], _ => [255, 160, 160] };
        if matches!(b.kind, MOAT | RIVER) { continue; }
        for dj in -(r as i32)..=(r as i32) { for di in -(r as i32)..=(r as i32) {
            if (di * di + dj * dj) as f32 > r * r { continue; }
            let (i, j) = (((b.x - cx + 350.0) / s) as i32 + di, ((b.y - cy + 350.0) / s) as i32 + dj);
            if i >= 0 && j >= 0 && (i as usize) < n && (j as usize) < n { px[j as usize * n + i as usize] = c; }
        } }
    }
    let mut img = format!("P6 {n} {n} 255\n").into_bytes(); for p in px { img.extend(p); }
    std::fs::write(format!("{dir}/city.ppm"), img).unwrap();
}


#[test]
fn carts_to_the_crown_take_the_real_way_to_the_royal_city() {
    for seed in SEEDS {
        let m = terrain::march(seed);
        let mut last: Option<(f32, u64)> = None;
        let mut sites = terrain::sites(seed);
        sites.sort_by(|a, b| (a.0 - m.head.0).hypot(a.1 - m.head.1).total_cmp(&(b.0 - m.head.0).hypot(b.1 - m.head.1)));
        for (x, y) in sites {
            let w = World::new(seed, x as i32, y as i32);
            let ticks = w.crown_ticks();
            let days = ticks as f32 / DAY as f32;
            assert!((1.2..4.5).contains(&days), "seed {seed}: ({x}, {y}) is {days:.1} days from the Crown");
            assert!(w.crown_distance() > m.road_length() * crown::KINGS_ROADS, "the king's road is part of the way");
            let d = (x - m.head.0).hypot(y - m.head.1);
            if let Some((ld, lt)) = last { if d > ld + 1.0 { assert!(ticks >= lt, "seed {seed}: further from the bridge, longer on the road"); } }
            last = Some((d, ticks));
        }
    }
}

#[test]
fn a_march_route_runs_from_the_home_site_over_the_land_bridge_to_the_royal_city() {
    for seed in [1337u64, 7] {
        let w = World::new(seed, 0, 0);
        let ns = march::nav_static(seed);
        let m = terrain::march(seed);
        let (gx, gy) = (terrain::ROYAL_CITY.0 - royal::R_MOAT - 25.0, terrain::ROYAL_CITY.1);
        let route = w.route_on_graph(&[10, 0, 0, 0, 0, 0], w.buildings[0].x, w.buildings[0].y + 12.0, gx, gy, false).expect("a way to the royal city");
        assert!(ns.east_built(), "the March's part of the grid was built for it");
        let end = route.last().unwrap();
        assert!((end.x - gx).hypot(end.y - gy) < 6.0);
        // it crosses onto the March over the land bridge and the royal bridge (the king's road: no ferry or field bridge is shorter)
        let near = |p: (f32, f32), r: f32| route.iter().any(|w| (w.x - p.0).hypot(w.y - p.1) < r);
        assert!(near(m.spine[2], 70.0), "seed {seed}: over the land bridge");
        assert!(near(((m.deck[0] + m.deck[2]) / 2.0, m.deck[1]), 30.0), "seed {seed}: over the royal bridge");
    }
}

#[test]
fn an_old_fog_map_moves_into_the_wider_grid() {
    let mut w = World::new(1337, 0, 0);
    let seen: Vec<usize> = w.explored.iter().enumerate().filter(|(_, &c)| c != 0).map(|(i, _)| i).collect();
    assert!(!seen.is_empty());
    let hash = w.state_hash();
    // as a world from before phase 2b had it: 60 x 60 over the old square
    let mut old = vec![0u8; 3600];
    for &i in &seen { let (c, r) = (i % FOG_NX as usize, i / FOG_NX as usize); assert!(c < 60); old[r * 60 + c] = 1; }
    w.explored = old;
    let bytes = w.snapshot();
    let back = world_restore(&bytes).expect("an old fog map still loads");
    assert_eq!(back.explored.len(), (FOG_NX * FOG_NY) as usize);
    assert_eq!(back.explored.iter().enumerate().filter(|(_, &c)| c != 0).map(|(i, _)| i).collect::<Vec<_>>(), seen, "the same cells seen, in the wider grid");
    assert_eq!(back.state_hash(), hash);
    // and the March can be seen
    let mut v = back; v.reveal(2300.0, 0.0, 100.0); assert!(v.is_seen(2300.0, 0.0));
}

/// The castle stands on its hill: the courtyard, the palace and the keep are at the hill's height, not down at the town's (the palace's pad once
/// pinned the middle of the hill to the town's height, so the castle stood in a pit).
#[test]
fn the_castle_stands_on_its_hill_not_in_a_pit() {
    for seed in [1u64, 1337] {
        let w = World::royal_city(seed);
        let (cx, cy) = terrain::ROYAL_CITY;
        for r in [0.0f32, 20.0, 40.0, 60.0, 85.0] {
            for a in [0.0f32, 1.6, 3.1, 4.7] {
                let h = w.height_at(cx + a.cos() * r, cy + a.sin() * r);
                assert!((h - royal::MOUND_H).abs() < 1.5, "seed {seed}: ground at r {r} a {a} is {h}, the hill is {}", royal::MOUND_H);
            }
        }
        let town = w.height_at(cx + 150.0, cy);
        assert!(royal::MOUND_H - town > 6.0, "the hill stands well above the town ({town})");
        for b in w.buildings.iter().filter(|b| matches!(b.kind, TOWN_HALL | KEEP)) { assert!((b.pad_h - royal::MOUND_H).abs() < 1.5, "kind {} pad {}", b.kind, b.pad_h); }
    }
}

/// The land bridge is held: two walls cross it from shore to shore, each with a gate on the king's road (so an army can pass) and towers.
#[test]
fn the_land_bridge_is_walled_across_with_a_gate_on_the_road() {
    for seed in [1u64, 1337, 2026] {
        let w = World::royal_city(seed);
        let m = terrain::march(seed);
        let on_road = |x: f32, y: f32| m.road.iter().any(|p| (p.0 - x).hypot(p.1 - y) < 3.0);
        // the bridge's gates: gates west of the city's own works, standing on the road
        let (cx, cy) = terrain::ROYAL_CITY;
        let gates: Vec<&Building> = w.buildings.iter().filter(|b| b.kind == GATE && (b.x - cx).hypot(b.y - cy) > 330.0 && (b.x - m.deck[2] - 12.0).hypot(b.y - m.deck[3]) > 20.0).collect();
        assert!(gates.len() >= 2, "seed {seed}: {} gates on the land bridge; all gates {:?}; spine {:?} .. {:?}; deck {:?}", gates.len(), w.buildings.iter().filter(|b| b.kind == GATE).map(|b| (b.x as i32, b.y as i32)).collect::<Vec<_>>(), m.spine.first(), m.spine.last(), m.deck);
        for g in &gates {
            assert!(on_road(g.x, g.y), "seed {seed}: the gate at ({}, {}) stands on the king's road", g.x, g.y);
            // the line it belongs to: wall and tower pieces within 230 of it, roughly square to the road; it must reach near the water on both sides
            let line: Vec<&Building> = w.buildings.iter().filter(|b| matches!(b.kind, WALL | TOWER) && (b.x - g.x).hypot(b.y - g.y) < 230.0 && (b.x - g.x).abs() < 12.0 + (b.y - g.y).abs() * 0.6).collect();
            assert!(line.iter().filter(|b| b.kind == TOWER).count() >= 4, "seed {seed}: towers on the line at ({}, {})", g.x, g.y);
            for side in [-1.0f32, 1.0] {
                let far = line.iter().filter(|b| (b.y - g.y) * side > 0.0).max_by(|a, b| (a.y - g.y).abs().total_cmp(&(b.y - g.y).abs())).expect("the wall runs out both ways");
                let (dx, dy) = (far.x - g.x, far.y - g.y); let l = dx.hypot(dy);
                let beyond = w.height_at(far.x + dx / l * 14.0, far.y + dy / l * 14.0);
                assert!(beyond < 1.5 || w.ground_is_wet(far.x + dx / l * 14.0, far.y + dy / l * 14.0, beyond), "seed {seed}: the wall ends at the water (ground {beyond} just past its end at ({}, {}))", far.x, far.y);
            }
        }
    }
}

#[test]
#[ignore]
fn dump_bridge_width() {
    for seed in [1u64, 7, 42, 1337, 2026, 99999] {
        let w = World::royal_city(seed); let m = terrain::march(seed); let sp = &m.spine;
        let total: f32 = sp.windows(2).map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)).sum();
        let mut row = vec![];
        for i in 0..=20 { let at = i as f32 / 20.0; let (mut left, mut p) = (total * at, sp[0]);
            for q in sp.windows(2) { let l = (q[1].0 - q[0].0).hypot(q[1].1 - q[0].1); if left <= l { let t = left / l.max(1e-3); p = (q[0].0 + (q[1].0 - q[0].0) * t, q[0].1 + (q[1].1 - q[0].1) * t); break; } left -= l; p = q[1]; }
            let mut wsum = 0; for s in [-1.0f32, 1.0] { let mut r = 0; while r < 400 && w.height_at(p.0, p.1 + s * r as f32) >= 3.6 { r += 2; } wsum += r; }
            row.push(format!("{at:.2}:{}@{:.0}", wsum, p.0)); }
        println!("seed {seed}: {}", row.join(" "));
    }
}

#[test]
fn the_castle_editor_uses_the_shipped_rules_and_updates_siege_anchors() {
    let shipped = World::royal_castle_layout();
    assert!(World::preview_royal_castle(1337, &shipped[..8]).is_none());
    let mut layout = shipped.clone();
    layout[2] = 0;
    assert!(World::preview_royal_castle(1337, &layout).is_none());
    let city = World::royal_city(1337);
    let unchanged = World::preview_royal_castle(1337, &shipped).unwrap();
    assert_eq!(city.state_hash(), unchanged.state_hash());

    let layout = [1, 180, 8, 6, 3, 2, 8, -42, 3];
    let edited = World::preview_royal_castle(1337, &layout).unwrap();
    let (cx, cy) = terrain::ROYAL_CITY;
    let keep = edited.buildings.iter().find(|building| building.kind == KEEP).unwrap();
    assert_eq!((keep.x, keep.y, keep.rot), (cx + 8.0, cy - 42.0, 3));
    assert_eq!(&edited.royal_front(6)[2..], &[keep.x, keep.y]);
    let gate = edited.royal_front(5);
    assert!((gate[2] - (cx - royal::R_CASTLE_OUT)).abs() < 0.1);
    assert!((gate[3] - cy).abs() < 0.1);
    assert_ne!(city.state_hash(), edited.state_hash());
}

/// The king's road leads from the west gate of the outer wall to the west gate of the town wall, and no road of the city runs through a wall or up a cliff. (The gates of a ring used
/// to come back in the order they stand in it: the road then ran from the west straight through the castle to the south-east gate, and the siege looked for its gates there too.)
#[test]
fn no_road_of_the_royal_city_runs_through_a_wall_or_up_a_cliff() {
    let (cx, cy) = terrain::ROYAL_CITY;
    for seed in [7u64, 4242, 24718116680949] {
        let w = World::new_royal_city(seed);
        for stage in [3, 4] { let g = w.royal_front(stage); assert!(g[2] < cx - 190.0 && (g[3] - cy).abs() < 70.0, "seed {seed}: the gate of stage {stage} stands in the west: {g:?}"); }
        let walls: Vec<&Building> = w.buildings.iter().filter(|b| b.kind == WALL).collect();
        let mut ramp = 0;
        for r in &w.roads {
            let [ax, ay, ah, bx, by, bh] = *r;
            let l = (bx - ax).hypot(by - ay);
            if l < 0.1 || (ax - cx).hypot(ay - cy) > royal::R_OUTER + 20.0 { continue; }
            for k in 0..=4 {
                let t = k as f32 / 4.0; let (x, y) = (ax + (bx - ax) * t, ay + (by - ay) * t);
                let near = walls.iter().map(|b| (b.x - x).hypot(b.y - y)).fold(f32::MAX, f32::min);
                assert!(near > 2.4, "seed {seed}: the road at ({:.0}, {:.0}) runs through a wall", x - cx, y - cy);
            }
            let hill = (ax - cx).hypot(ay - cy).min((bx - cx).hypot(by - cy));
            assert!((ah - bh).abs() / l < 0.6, "seed {seed}: the road at ({:.0}, {:.0}) climbs {:.1} in {l:.1}", ax - cx, ay - cy, ah - bh);
            if hill < 113.0 && (ah - bh).abs() > 0.2 { ramp += 1; assert!((ax - cx).abs() < 2.0 && ay > cy, "seed {seed}: the only way up the castle hill is its ramp"); }
        }
        assert!(ramp > 3, "seed {seed}: the ramp climbs the hill");
    }
}

/// No ring of the city has a hole in it: nobody gets from inside a ring to outside it but through a gate. (A tower two pieces from a gate's own tower used to leave the stretch
/// between them open: each piece joined the tower beside it and its neighbour on the far side.)
#[test]
fn the_rings_of_the_royal_city_are_closed() {
    const CELL: f32 = 0.75; const SIDE: usize = 760;
    let (cx, cy) = terrain::ROYAL_CITY;
    for seed in [7u64, 24718116680949] {
        let w = World::new_royal_city(seed);
        let (segs, doors) = w.wall_lines();
        let mut solid = vec![false; SIDE * SIDE];
        let at = |i: usize| (i as f32 - SIDE as f32 / 2.0) * CELL;
        let mut mark = |ax: f32, ay: f32, bx: f32, by: f32, r: f32| {
            let cell = |v: f32| ((v / CELL + SIDE as f32 / 2.0).round().max(0.0) as usize).min(SIDE - 1);
            for i in cell(ax.min(bx) - r)..=cell(ax.max(bx) + r) { for j in cell(ay.min(by) - r)..=cell(ay.max(by) + r) {
                let (dx, dy) = (bx - ax, by - ay); let t = (((at(i) - ax) * dx + (at(j) - ay) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
                if (at(i) - ax - dx * t).hypot(at(j) - ay - dy * t) <= r { solid[i * SIDE + j] = true; }
            } }
        };
        for s in &segs { mark(s.ax - cx, s.ay - cy, s.bx - cx, s.by - cy, s.r); }
        for d in &doors { let h = wallnet::GATE_HALF; mark(d.x - cx - d.ux * h, d.y - cy - d.uy * h, d.x - cx + d.ux * h, d.y - cy + d.uy * h, 1.3); }
        for ring in [royal::R_CASTLE_IN, royal::R_CASTLE_OUT, royal::R_INNER, royal::R_OUTER] {
            let mut seen = vec![false; SIDE * SIDE];
            let start = ((ring - 8.0) / CELL + SIDE as f32 / 2.0) as usize * SIDE + SIDE / 2;
            let mut todo = vec![start]; seen[start] = true;
            while let Some(c) = todo.pop() {
                let (i, j) = (c / SIDE, c % SIDE); let r = at(i).hypot(at(j));
                assert!(r < ring + 9.0, "seed {seed}: the ring at {ring} is open near ({:.0}, {:.0})", at(i), at(j));
                if r < ring - 10.0 { continue; }
                for n in [c - 1, c + 1, c - SIDE, c + SIDE] { if !seen[n] && !solid[n] { seen[n] = true; todo.push(n); } }
            }
        }
        // and the king's road comes right up to the town's west gate, on both sides
        let g = w.royal_front(4); let l = (g[2] - cx).hypot(g[3] - cy); let (ux, uy) = ((g[2] - cx) / l, (g[3] - cy) / l);
        for side in [-1.0f32, 1.0] {
            let (x, y) = (g[2] + ux * 7.0 * side, g[3] + uy * 7.0 * side);
            assert!(w.buildings.iter().any(|b| b.kind == ROAD && (b.x - x).hypot(b.y - y) < 4.0), "seed {seed}: no road at the west gate, side {side}");
        }
    }
}
