//! The Royal March and the royal city (royal_march.rs, royal.rs; docs/FEUDAL-PLAN.md phase 2b).
use super::*;

const SEEDS: [u64; 6] = [1, 7, 42, 1337, 2026, 99999];

/// A stream of sample points (xorshift), the same on every run.
fn points(seed: u64, n: usize, x0: f32, x1: f32) -> Vec<(f32, f32)> {
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut r = || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; (s >> 40) as f32 / 16_777_216.0 };
    (0..n).map(|_| (x0 + (x1 - x0) * r(), -1200.0 + 2400.0 * r())).collect()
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
            assert!(royal_march_dist(&m, x, y) < 160.0, "seed {seed}: ({x}, {y}) changed away from the land bridge");
            assert!(new.0 >= old.0);
            changed += 1;
        }
        // west of the March's join every height is what it was (the whole old map is sampled on a grid)
        for j in 0..=96 { for i in 0..=96 {
            let (x, y) = (-1200.0 + i as f32 * 25.0 * 2200.0 / 2400.0, -1200.0 + j as f32 * 25.0);
            if x >= 1000.0 { continue; }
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
