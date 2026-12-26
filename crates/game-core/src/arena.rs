//! What soldiers and defences are worth for their price, measured in fights at equal cost (docs/BALANCE.md). Not part of the game: only the tests and the balancing tool use it.
use crate::catalog::*;
pub use crate::catalog::{Amount, FENCE, GATE, KEEP, N_RES, TOWER, WALL};
use crate::league::places;
use crate::military::*;
use crate::{World, PRICE};

/// What a pair of hands is worth in coins: whoever carries a spear does not work the fields.
pub const MAN: f32 = 10.0;

pub fn coins(cost: &[Amount]) -> f32 { cost.iter().map(|&(r, n)| (PRICE[r as usize] * n) as f32).sum() }
pub fn unit_coins(kind: usize) -> f32 { coins(UNITS[kind].cost) }
pub fn unit_goods(kind: usize) -> Vec<Amount> { UNITS[kind].cost.to_vec() }
pub fn building_goods(kind: u8) -> Vec<Amount> { DEFS[kind as usize].cost.to_vec() }
pub fn unit_name(kind: usize) -> &'static str { UNITS[kind].name }
pub fn building_name(kind: u8) -> &'static str { DEFS[kind as usize].name }

/// Let `atk` march on a village with only `def` at home, and give back what share of each side did not live.
fn fight(w: &mut World, atk: [u32; NK], angle: f32) -> (f32, f32, bool) {
    let before = w.report_seq; let home: u32 = w.army.iter().sum::<u32>() + w.buildings.iter().map(|b| b.garrison as u32).sum::<u32>();
    if !w.start_raid(angle, &atk, 99) { return (0.0, 0.0, false); }
    let end = w.tick + 400; while w.report_seq == before && w.tick < end { w.step(); }
    let back: u32 = w.last_report().get(6..12).map_or(0, |r| r.iter().map(|&n| n.max(0) as u32).sum());
    let left: u32 = w.army.iter().sum::<u32>() + w.buildings.iter().map(|b| b.garrison as u32).sum::<u32>();
    let (sent, sacked) = (atk.iter().sum::<u32>(), w.last_report().get(1) == Some(&0));
    (1.0 - back as f32 / sent.max(1) as f32, 1.0 - (left as f32 / home.max(1) as f32).min(1.0), sacked)
}

/// An empty field with nothing but a hall in it.
fn field(seed: u64) -> World { let at = places(seed, 3, 150.0)[(seed % 3) as usize]; let mut w = World::new(seed, at.0, at.1); w.population = 4; w.children = 0; w.stock = [300; N_RES]; w }

/// How a kind of soldier does in the open against the same coins of every other kind and of a mixed army, attacking and defending: 0.5 is worth its price, more is a bargain.
/// `price[k]` is what one costs now, his hands included.
pub fn soldier_worth(kind: usize, price: &[f32; 4], seeds: &[u64], purse: f32) -> f32 {
    let men = |k: usize| ((purse / price[k]).round() as u32).max(1);
    let one = |k: usize| { let mut a = [0; NK]; a[k] = men(k); a };
    let mixed: [u32; NK] = std::array::from_fn(|k| if k < 4 { ((purse / 4.0 / price[k]).round() as u32).max(1) } else { 0 });
    let foes: Vec<[u32; NK]> = (0..4).filter(|&k| k != kind).map(one).chain([mixed, mixed]).collect();   // (most armies are mixed: that fight counts twice)
    let (mut sum, mut n) = (0.0, 0.0);
    for &seed in seeds { for foe in &foes { for home in [false, true] {
        let mut w = field(seed); let (def, atk) = if home { (one(kind), *foe) } else { (*foe, one(kind)) };
        w.army = def; let (fell, lost, _) = fight(&mut w, atk, (seed % 7) as f32 * 0.8);
        let (mine, theirs) = if home { (lost, fell) } else { (fell, lost) };
        sum += if mine + theirs < 0.02 { 0.5 } else { theirs / (mine + theirs) }; n += 1.0;
    } } }
    sum / n
}

/// A city grown by its lord to each of these days, as bytes (for `swapped`).
pub fn grown(seed: u64, layout: u32, days: &[u64]) -> Vec<Vec<u8>> {
    let sites = places(seed, 40, 150.0); let at = sites[(layout as usize * 5 + 3) % sites.len()];
    let mut w = World::new(seed, at.0, at.1); w.enable_build_time(); let mut ai = crate::ai::Ai::new(seed, layout, layout, 7);
    days.iter().map(|day| { while w.tick < day * crate::DAY || w.battle.is_some() { w.step(); ai.step(&mut w); w.take_events(); } w.snapshot() }).collect()
}

/// How many of this kind stand in it, counted by what they cost: a higher version costs about its first price again each time.
pub fn pieces(city: &[u8], kind: u8) -> u32 { crate::world_restore(city).map_or(0, |w| w.buildings.iter().filter(|b| b.kind == kind && b.hp > 0.0).map(|b| 1 + b.tier as u32).sum()) }

/// A grown city against armies of twice and three and a half times its own, as it stands or with every building of `without` taken away and `men` more spears and bows in their place:
/// (percent of the attackers who fall, percent of the attacks that sack it).
pub fn swapped(city: &[u8], without: &[u8], men: u32) -> (f32, f32) {
    let Some(mut w) = crate::world_restore(city) else { return (0.0, 0.0) };
    let own = w.army.iter().sum::<u32>() + w.guards();
    if !without.is_empty() {
        let posted: u32 = w.buildings.iter().filter(|b| without.contains(&b.kind) && b.kind != WALL).map(|b| b.garrison as u32).sum();
        w.retain_buildings(|b| !without.contains(&b.kind)); w.after_change();
        w.army[1] += posted + men / 2; w.army[0] += men - men / 2;
    }
    let bytes = w.snapshot(); let (mut fell, mut sacked) = (0.0, 0.0);
    for part in [2.0f32, 3.5] { let Some(v) = crate::world_restore(&bytes) else { return (0.0, 0.0) }; let r = crate::league::strike_from(&v, ((own.max(12) as f32 * part) as u32).min(420), &[0.7, 3.9]); fell += r.0 as f32; sacked += r.1 as f32; }
    (fell / 2.0, sacked / 2.0)
}
