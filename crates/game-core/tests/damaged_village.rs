//! Another player's village comes over the network as a snapshot, and their game may have been changed. Whatever is in it, it is refused or it can be shown: a released game
//! stops at the first panic. This test damages real snapshots in thousands of places and does with them what the game does with a village that came in.
use game_core::{World, world_restore};
use std::panic::{AssertUnwindSafe, catch_unwind};

thread_local!(static WHERE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) });

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
}

/// A village with an army in the field and a fight at its walls.
fn villages() -> Vec<Vec<u8>> {
    game_core::warm_navigation(7);
    let mut w = World::new(7, 0, 0);
    for (k, x, y) in [(0u8, 12, 4), (0, 18, 8), (1, -14, 6), (4, 20, -10), (19, -20, 16), (3, 30, 30)] { w.place(k, x, y, 0); }
    w.cheat(3, 0, 0); for kind in 0..3 { w.cheat(2, kind, 20); }
    for _ in 0..200 { w.step(); }
    let calm = w.snapshot();
    w.start_raid(0.0, &[6, 4, 2, 0, 1, 0], 3);
    for _ in 0..12 { w.step(); }
    let mut all = vec![calm, w.snapshot()];
    if let Ok(list) = std::env::var("FLANDERS_SNAPSHOTS") { all.extend(list.split(';').filter_map(|path| std::fs::read(path).ok())); }
    all
}

/// What the game does with it: a few ticks, and everything it draws.
fn show(w: &mut World) {
    for _ in 0..10 { w.step(); w.take_events(); }
    let _ = (w.det_flat(), w.battle_units_flat(), w.det_groups_flat(), w.det_files_flat(), w.det_approaches_flat(), w.journeys_flat(), w.ruins_flat(), w.bridges_flat());
    let _ = (w.happiness(), w.capacity(), w.army(), w.guards(), w.snapshot());
}

#[test]
fn a_damaged_village_is_refused_or_harmless() {
    let rounds: u64 = std::env::var("ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(400);
    let (mut taken, mut broken, mut slow) = (0, Vec::new(), Vec::new());
    let first: u64 = std::env::var("FIRST").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    std::panic::set_hook(Box::new(|why| WHERE.with(|at| *at.borrow_mut() = why.location().map(ToString::to_string).unwrap_or_default())));
    for (which, whole) in villages().into_iter().enumerate() {
        assert!(world_restore(&whole).is_some(), "village {which} itself");
        for round in first..first + rounds {
            let mut r = Rng(0x9E37_79B9_7F4A_7C15 ^ (round + 1).wrapping_mul(0x1234_5678_9ABC_DEF1));
            let mut bytes = whole.clone();
            for _ in 0..1 + r.next() % 3 {
                let at = 8 + (r.next() % (bytes.len() as u64 - 8)) as usize;
                match r.next() % 4 {
                    0 => bytes[at] ^= 1 << (r.next() % 8),
                    1 => bytes[at] = 0xFF,
                    2 => { let end = (at + 4).min(bytes.len()); bytes[at..end].fill(0xFF); }
                    _ => { let end = (at + 4).min(bytes.len()); let odd = f32::NAN.to_le_bytes(); bytes[at..end].copy_from_slice(&odd[..end - at]); }
                }
            }
            // (on a thread of its own: a village that never ends must not stop the test)
            let (tell, told) = std::sync::mpsc::channel();
            let begin = std::time::Instant::now();
            std::thread::spawn(move || { let _ = tell.send(catch_unwind(AssertUnwindSafe(|| world_restore(&bytes).map(|mut w| show(&mut w)).is_some())).map_err(|why| (why, WHERE.take()))); });
            let Ok(result) = told.recv_timeout(std::time::Duration::from_secs(20)) else { slow.push(format!("village {which} round {round}: never ends")); if slow.len() > 8 { break; } continue };
            match result { Ok(true) => taken += 1, Ok(false) => {} Err((why, at)) => {
                let text = why.downcast_ref::<String>().cloned().or_else(|| why.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                broken.push(format!("village {which} round {round}: {text} ({at})"));
            } }
            if begin.elapsed().as_secs() >= 6 { slow.push(format!("village {which} round {round}: {:?}", begin.elapsed())); }
        }
    }
    let _ = std::panic::take_hook();
    assert!(taken > 0, "some damage does no harm");
    assert!(broken.is_empty() && slow.is_empty(), "{} panics, {} slow, {taken} taken:\n{}\n{}", broken.len(), slow.len(), broken[..broken.len().min(25)].join("\n"), slow.join("\n"));
}
