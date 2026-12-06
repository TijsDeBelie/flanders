//! Towers in the line of a wall join its run (wallnet.rs), a building put in the place of a wall piece is checked as it would be with the piece gone
//! (`can_place_replacing`), a pen stroke's check foresees the pieces before it (`place_batch_check`), and walls step down slopes instead of asking for level ground.
use super::*;

fn rich() -> World { let mut w = World::new(1337, 0, 0); w.stock = [5000; N_RES]; w }

/// A straight run of wall pieces 6 apart, east from (dx, dy), as the pen spaces them. None if any piece cannot stand there.
fn run(w: &mut World, dx: i32, dy: i32, n: i32) -> Option<Vec<usize>> {
    let mut out = vec![];
    for k in 0..n { if w.place(WALL, dx + 6 * k, dy, 0) < 0 { return None; } out.push(w.buildings.len() - 1); }
    Some(out)
}

/// A spot near the hall where a run of `n` pieces stands (flat enough, clear of everything), with the run laid.
fn run_somewhere(w: &mut World, n: i32) -> (i32, i32, Vec<usize>) {
    for dy in (-40..=40).step_by(8) { for dx in [-50, -30, 14, 24] {
        let before = w.buildings.len();
        if let Some(r) = run(w, dx, dy, n) { return (dx, dy, r); }
        w.buildings.truncate(before); w.after_change();
    } }
    panic!("no room for a wall run");
}

/// Does some solid wall line pass within `r` of (x, y)?
fn on_wall_line(w: &World, x: f32, y: f32, r: f32) -> bool {
    w.wall_lines().0.iter().any(|s| {
        let (dx, dy) = (s.bx - s.ax, s.by - s.ay); let l2 = (dx * dx + dy * dy).max(1e-6);
        let t = (((x - s.ax) * dx + (y - s.ay) * dy) / l2).clamp(0.0, 1.0);
        (x - (s.ax + dx * t)).hypot(y - (s.ay + dy * t)) < r
    })
}

#[test]
fn a_tower_dropped_onto_a_wall_piece_takes_its_place_and_the_run_closes_up_to_it() {
    let mut w = rich();
    let (dx, dy, r) = run_somewhere(&mut w, 5);
    let mid = r[2];
    let (mx, my) = (w.buildings[mid].x, w.buildings[mid].y);
    assert_eq!(w.can_place(TOWER, dx + 12, dy), -3, "the piece itself is in the way of a plain placement");
    let want = w.can_place_replacing(TOWER, dx + 12, dy, mid as u32);
    assert_eq!(want, 0, "with the piece pulled down the tower fits");
    assert!(w.demolish(mid as u32));
    assert_eq!(w.can_place(TOWER, dx + 12, dy), want, "the check foresaw what place says after the demolition");
    assert!(w.place(TOWER, dx + 12, dy, 0) >= 0);
    // the runs either side reach the tower: no gap where the walls meet it
    for x in [mx - 3.0, mx - 4.5, mx + 3.0, mx + 4.5] { assert!(on_wall_line(&w, x, my, 1.0), "a wall between the piece and the tower at {}", x - mx); }
    // and soldiers cannot slip through beside the tower
    for off in [-3.5f32, 3.5] { assert!(w.member_blocked_inner(mx + off, my, 0), "blocked at {off} from the tower"); }
}

#[test]
fn towers_join_only_walls_and_only_close_by() {
    let mut w = rich();
    let (dx, dy, _) = run_somewhere(&mut w, 2);
    let (ex, ey) = (w.ox as f32 + dx as f32 + 6.0, w.oy as f32 + dy as f32);
    // a tower 9 beyond the end of the run is too far to join
    if w.place(TOWER, dx + 15, dy, 0) >= 0 { assert!(!on_wall_line(&w, ex + 6.0, ey, 1.0), "no wall out to a tower 9 away"); w.buildings.pop(); w.after_change(); }
    // one 6 beyond it joins
    assert!(w.place(TOWER, dx + 12, dy, 0) >= 0, "a tower at the end of the run");
    assert!(on_wall_line(&w, ex + 3.0, ey, 1.0), "the run goes on to the tower");
    // a second tower 6 beyond that is not joined to the first by a wall of its own
    if w.place(TOWER, dx + 18, dy, 0) >= 0 { assert!(!on_wall_line(&w, ex + 9.0, ey, 1.0), "two towers alone make no wall"); }
}

#[test]
fn a_pen_stroke_check_sees_the_pieces_before_it_and_the_stores_running_dry() {
    let mut w = rich();
    let (dx, dy, _) = run_somewhere(&mut w, 1);
    w.buildings.pop(); w.after_change();
    // pieces 6 apart, then one only 3 past the last: each alone would be fine, but in the stroke the last is too close
    let stroke = [WALL as i32, dx, dy, 0, WALL as i32, dx + 6, dy, 0, WALL as i32, dx + 9, dy, 0];
    let alone: Vec<i32> = stroke.chunks(4).map(|c| w.can_place(WALL, c[1], c[2])).collect();
    assert_eq!(alone, vec![0, 0, 0]);
    let check = w.place_batch_check(&stroke);
    assert_eq!(check, vec![0, 0, -3]);
    // with stone for one piece only, the second runs out
    let stock = w.stock;
    w.stock[ST as usize] = 5;
    let check2 = w.place_batch_check(&stroke[..8]);
    assert_eq!(check2, vec![0, -6]);
    // and what the check said is what the stroke does
    let codes2: Vec<i32> = w.place_batch(&stroke[..8]).into_iter().map(|c| c.min(0)).collect();
    assert_eq!(codes2, check2);
    w.buildings.truncate(w.buildings.len() - 1); w.after_change(); w.stock = stock;
    let codes: Vec<i32> = w.place_batch(&stroke).into_iter().map(|c| c.min(0)).collect();
    assert_eq!(codes, check);
}

#[test]
fn a_wall_steps_down_a_slope_without_levelling_it_first() {
    // a stretch of hillside in a village's land: spots 6 apart with a drop of 1.5 or more between the first two, all open to a wall
    let mut found = None; let mut seen = std::collections::BTreeMap::new();
    'search: for seed in 1..40u64 {
        let mut w = World::new(seed, 0, 0); w.stock = [5000; N_RES];
        for dy in (-60..=60).step_by(3) { for dx in (-60..=60).step_by(3) {
            let (x, y) = (w.ox as f32 + dx as f32, w.oy as f32 + dy as f32);
            let drop = w.height_at(x, y) - w.height_at(x + 6.0, y);
            if drop.abs() < 1.5 || drop.abs() > 4.0 { continue; }
            // (the hall's own land is level: a tower up the hill claims the hillside for the village)
            let pad_h = w.base(x + 6.0, y + 11.0);
            w.buildings.push(Building { kind: TOWER, tier: 0, x: x + 6.0, y: y + 11.0, rot: 0, pad_h, progress: 0, status: 4, aux: -1, staff: 0, residents: 0, hp: battle::max_hp(TOWER, 0), burning: 0.0, garrison: 0, born: 0, opts: 0, fert: FERT_MAX, mode: 0, target: -1, beff: 100 });
            w.after_change();
            for k in 0..3 { *seen.entry(w.can_place(WALL, dx + 6 * k, dy)).or_insert(0) += 1; }
            if (0..3).all(|k| w.can_place(WALL, dx + 6 * k, dy) == 0) { found = Some((w, dx, dy)); break 'search; }
            w.buildings.pop(); w.after_change();
        } }
    }
    let (mut w, dx, dy) = found.unwrap_or_else(|| panic!("a hillside near a hall {seen:?}"));
    let codes = w.place_batch(&[WALL as i32, dx, dy, 0, WALL as i32, dx + 6, dy, 0, WALL as i32, dx + 12, dy, 0]);
    assert!(codes.iter().all(|&c| c >= 0), "a wall run is laid across the slope: {codes:?}");
    let n = w.buildings.len();
    let pads: Vec<f32> = w.buildings[n - 3..].iter().map(|b| b.pad_h).collect();
    assert!((pads[0] - pads[2]).abs() >= 1.0, "each piece stands at its own height, stepping down the slope: {pads:?}");
    let (x0, y0) = (w.ox as f32 + dx as f32, w.oy as f32 + dy as f32);
    for k in 1..12 { assert!(on_wall_line(&w, x0 + k as f32, y0, 1.0), "the run is unbroken down the slope at {k}"); }
}
