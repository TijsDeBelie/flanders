//! How far buildings reach: the one place the numbers live. The fire and shooting code read these constants and the interface reads them back through
//! `effect_radii` (see lib.rs), so what the player sees drawn on the ground is what the rules use.
use crate::catalog::*;

/// A well this close to a burning building supplies the bucket line at full strength.
pub const WELL_FULL_RANGE: f32 = 18.0;
/// ... this close, at half strength.
pub const WELL_HALF_RANGE: f32 = 36.0;
/// Each well this close to a building halves the chance a spark takes (two count).
pub const WELL_SPARK_RANGE: f32 = 16.0;
/// A staffed builders' yard this close sends carpenters to a fire.
pub const YARD_FIRE_RANGE: f32 = 45.0;
/// A staffed fire station this close to a burning building fights it with or without a well, and wets down its neighbours (sparks take half as often).
pub const STATION_RANGE: f32 = 50.0;
/// ... and this much farther for each tier above the first (50, 58, 66, 74).
pub const STATION_RANGE_PER_TIER: f32 = 8.0;
/// How far a fire station of this tier reaches.
pub fn station_range(tier: u8) -> f32 { STATION_RANGE + STATION_RANGE_PER_TIER * tier.min(3) as f32 }
/// How far a ground-level archer shoots.
pub const ARCHER_RANGE: f32 = 22.0;
/// How far a garrison shoots from a tower or keep.
pub const TOWER_RANGE: f32 = 44.0;
/// Archers on a wall walkway shoot this many times as far.
pub const WALL_HEIGHT_RANGE: f32 = 1.25;
/// High ground in battle: a bow or crossbow shooting at a foe whose natural ground lies lower reaches this much farther per unit of height between them
/// (and this much less per unit when shooting uphill). Only the ground counts: the height of a wall walk is already in `WALL_HEIGHT_RANGE`, and a tower's in `TOWER_RANGE`,
/// so a shooter on a wall or in a tower on a hill gets both.
pub const HIGH_GROUND_REACH: f32 = 0.03;
/// Shooting downhill helps up to this many units of height (so at most +24% reach)...
pub const HIGH_GROUND_MAX_DROP: f32 = 8.0;
/// ... and shooting uphill costs up to this many (at most -15% reach).
pub const HIGH_GROUND_MAX_RISE: f32 = 5.0;
/// The reach of a bow shooting from ground `dh` units above its target's ground (negative: uphill) is its reach times this.
pub fn height_reach(dh: f32) -> f32 {
    if dh >= 0.0 { 1.0 + dh.min(HIGH_GROUND_MAX_DROP) * HIGH_GROUND_REACH } else { 1.0 - (-dh).min(HIGH_GROUND_MAX_RISE) * HIGH_GROUND_REACH }
}

/// Effect codes of `effect_radii`.
pub const FX_FIRE_FULL: u8 = 0;
pub const FX_FIRE_HALF: u8 = 1;
pub const FX_SPARK_GUARD: u8 = 2;
pub const FX_YARD_HELP: u8 = 3;
pub const FX_SHOOT: u8 = 4;
/// Archers cannot shoot closer than this (the code has no such limit yet; the effect code is kept for the interface).
pub const FX_SHOOT_MIN: u8 = 5;
pub const FX_STATION: u8 = 6;

/// (radius, effect code, strength in percent) for a building of this kind and tier.
pub fn effect_radii(kind: u8, tier: u8) -> Vec<(f32, u8, u32)> {
    match kind {
        WELL => vec![(WELL_FULL_RANGE, FX_FIRE_FULL, 100), (WELL_HALF_RANGE, FX_FIRE_HALF, 50), (WELL_SPARK_RANGE, FX_SPARK_GUARD, 50)],
        BUILDERS => vec![(YARD_FIRE_RANGE, FX_YARD_HELP, 100)],
        FIRE_STATION => vec![(station_range(tier), FX_STATION, 100)],
        TOWER | KEEP => vec![(TOWER_RANGE, FX_SHOOT, 100)],
        WALL | GATE if tier >= 1 => vec![(ARCHER_RANGE * WALL_HEIGHT_RANGE, FX_SHOOT, 100)],
        _ => vec![],
    }
}

pub fn effect_radii_json(kind: u8, tier: u8) -> String {
    let items: Vec<String> = effect_radii(kind, tier).iter().map(|(r, fx, pct)| format!("{{\"r\":{},\"fx\":{},\"pct\":{}}}", r, fx, pct)).collect();
    format!("[{}]", items.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{battle, military, Building, World, FERT_MAX};

    fn put_t(w: &mut World, kind: u8, x: f32, y: f32) {
        let pad_h = w.base(x, y);
        w.buildings.push(Building { kind, tier: 0, x, y, rot: 0, pad_h, progress: 0, status: 4, aux: -1, staff: 0, residents: 0, hp: battle::max_hp(kind, 0), burning: 0.0, garrison: 0, born: 0, opts: 0, fert: FERT_MAX, mode: 0, target: -1, beff: 100 });
    }
    /// Hit points a burning house loses in one fire step with `kind` standing `dist` away from it.
    fn loss(kind: u8, dist: f32, staff: u32) -> f32 {
        let mut w = World::new(1337, 0, 0); w.population = 40;
        put_t(&mut w, HOUSE, 200.0, 200.0);
        put_t(&mut w, kind, 200.0 + dist, 200.0);
        let n = w.buildings.len() - 1; w.buildings[n].staff = staff;
        let h = n - 1; w.buildings[h].burning = 30.0; let hp0 = w.buildings[h].hp;
        w.fire_substep();
        hp0 - w.buildings[h].hp
    }

    #[test]
    fn the_radii_the_interface_gets_are_the_ones_fire_fighting_uses() {
        let find = |kind, fx| effect_radii(kind, 0).iter().find(|e| e.1 == fx).map(|e| e.0).unwrap();
        let (full, half, yard) = (find(WELL, FX_FIRE_FULL), find(WELL, FX_FIRE_HALF), find(BUILDERS, FX_YARD_HELP));
        let e = 0.5;
        assert!(loss(WELL, full - e, 0) < loss(WELL, full + e, 0), "inside the full range helps more than just outside it");
        assert!(loss(WELL, half - e, 0) < loss(WELL, half + e, 0), "inside the half range helps, outside it does not");
        assert_eq!(loss(WELL, half + e, 0), loss(WELL, 300.0, 0), "beyond the half range nothing helps");
        assert!(loss(BUILDERS, yard - e, 3) < loss(BUILDERS, yard + e, 3), "a staffed yard helps inside its range only");
    }

    #[test]
    fn towers_and_keeps_have_their_own_range() {
        assert_eq!(military::UNITS[1].range, ARCHER_RANGE);
        assert_eq!(effect_radii(TOWER, 0)[0].0, TOWER_RANGE);
        assert_eq!(effect_radii(KEEP, 2)[0].0, TOWER_RANGE);
        assert_eq!(effect_radii(WALL, 2)[0].0, military::UNITS[1].range * WALL_HEIGHT_RANGE);
        assert!(effect_radii(WALL, 0).is_empty() && effect_radii(HOUSE, 0).is_empty());
        assert!(effect_radii_json(WELL, 0).starts_with("[{\"r\":18,\"fx\":0,\"pct\":100}"));
    }

    #[test]
    fn garrison_fires_to_the_coverage_boundary_in_battle() {
        let fires = |kind, distance: f32| {
            let mut w = World::new(1337, 0, 0);
            assert_eq!(w.flatten(110, 5.0), 0);   // on level ground (a tower on a hill reaches farther downhill: height_tests.rs)
            let (x, y) = (14.0, 12.0);
            put_t(&mut w, kind, x, y);
            w.buildings.last_mut().unwrap().garrison = 1;
            assert!(w.begin_battle([1, 0, 0, 0, 0, 0], 0.0, 0));
            w.battle.as_mut().unwrap().t = crate::battle::DEPLOY_SECS;
            for u in &mut w.battle.as_mut().unwrap().units {
                if u.side == 1 { u.x = x + distance; u.y = y; u.climb = 5.0; }
                else { u.cd = 0.0; }
            }
            w.battle_substep();
            w.shots.iter().any(|s| s[6] == 1.0 && (s[1] - x).hypot(s[2] - y) < 1.5)
        };
        for kind in [TOWER, KEEP] {
            assert!(fires(kind, TOWER_RANGE - 0.25));
            assert!(!fires(kind, TOWER_RANGE + 0.25));
        }
    }
}
