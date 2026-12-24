//! What buildings reach: fire help, archers and crossbowmen (web/src/coverage.ts). Every radius
//! comes from the core (`game_core::radii`); here they get their words and their colours.

use std::sync::OnceLock;

use game_core::{
    World,
    radii::{
        FX_FIRE_FULL, FX_FIRE_HALF, FX_SHOOT, FX_SPARK_GUARD, FX_STATION, FX_YARD_HELP,
        effect_radii,
    },
};

/// The reach of the crossbowmen on a stone wall (it depends on who is posted there, so the
/// core's list by kind and tier does not have it).
const FX_BOLT: u8 = 64;
const WALL: u8 = 2;
const TOWER: u8 = 3;
const KEEP: u8 = 26;
const ARCHER: usize = 1;
const CROSSBOWMAN: usize = 7;

/// A radius and what happens inside it.
pub(crate) type Reach = (f32, u8);

pub(crate) fn of_kind(kind: u8, tier: u8) -> Vec<Reach> {
    effect_radii(kind, tier)
        .into_iter()
        .map(|(radius, effect, _)| (radius, effect))
        .collect()
}

/// How much farther than an archer a crossbowman shoots.
fn crossbow_share() -> f32 {
    static SHARE: OnceLock<f32> = OnceLock::new();
    *SHARE.get_or_init(|| {
        let units: Vec<serde_json::Value> =
            serde_json::from_str(&game_core::units()).unwrap_or_default();
        let range = |unit: usize| units.get(unit).and_then(|unit| unit["range"].as_f64());
        match (range(CROSSBOWMAN), range(ARCHER)) {
            (Some(bolt), Some(arrow)) if arrow > 0.0 => (bolt / arrow) as f32,
            _ => 1.0,
        }
    })
}

/// The radii of the building at `index` as it stands.
pub(crate) fn radii(world: &World, index: u32, kind: u8, tier: u8) -> Vec<Reach> {
    let mut radii = of_kind(kind, tier);
    let posted = world.garrison_flat().get(index as usize).copied();
    if kind == WALL
        && posted.unwrap_or(0) > 0
        && let Some((reach, _)) = radii.iter().find(|(_, effect)| *effect == FX_SHOOT)
    {
        radii.push((reach * crossbow_share(), FX_BOLT));
    }
    radii
}

/// Blue for water, orange for shooting, as in the browser.
pub(crate) fn colour(effect: u8) -> [f32; 4] {
    let (hex, alpha) = match effect {
        FX_FIRE_FULL => (0x4aa8ff, 0.85),
        FX_FIRE_HALF => (0x7cc4ff, 0.7),
        FX_SPARK_GUARD => (0x9fe0ff, 0.45),
        FX_YARD_HELP => (0x58d6c0, 0.8),
        FX_STATION => (0xe0623a, 0.8),
        FX_BOLT => (0xb8c4d6, 0.8),
        _ => (0xff6a3a, 0.85),
    };
    let light = crate::field_art::colour(hex).to_linear();
    [light.red, light.green, light.blue, alpha]
}

fn short(radius: f32) -> String {
    format!("{}", (radius * 10.0).round() / 10.0)
}

/// A building's reach in words, a line for each kind of help.
pub(crate) fn lines(radii: &[Reach], empty_tower: bool) -> Vec<String> {
    let of = |wanted: u8| {
        radii
            .iter()
            .find(|(_, effect)| *effect == wanted)
            .map(|(radius, _)| short(*radius))
    };
    let mut lines = Vec::new();
    match (of(FX_FIRE_FULL), of(FX_FIRE_HALF)) {
        (Some(full), Some(half)) => lines.push(format!("Fire help: {full} full / {half} half")),
        (Some(full), None) => lines.push(format!("Fire help: {full} full")),
        (None, Some(half)) => lines.push(format!("Fire help: {half} half")),
        _ => {}
    }
    if let Some(spark) = of(FX_SPARK_GUARD) {
        lines.push(format!("Sparks take half as often within {spark}"));
    }
    if let Some(yard) = of(FX_YARD_HELP) {
        lines.push(format!("Carpenters fight fires within {yard}"));
    }
    if let Some(station) = of(FX_STATION) {
        lines.push(format!(
            "Fire brigade within {station}: fights fires without a well, sparks take half as often"
        ));
    }
    if let Some(shoot) = of(FX_SHOOT) {
        let note = if empty_tower { " · no archers inside yet" } else { "" };
        lines.push(format!("Archers shoot {shoot}{note}"));
    }
    if let Some(bolt) = of(FX_BOLT) {
        lines.push(format!("Crossbowmen shoot {bolt}, through armour"));
    }
    lines
}

/// The words for the building at `index`.
pub(crate) fn words(world: &World, index: u32, kind: u8, tier: u8) -> Vec<String> {
    let manned = world.garrison_flat().get(index as usize).copied().unwrap_or(0) > 0;
    lines(
        &radii(world, index, kind, tier),
        matches!(kind, TOWER | KEEP) && !manned,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_well_and_a_tower_say_how_far_they_reach() {
        let well = lines(&of_kind(16, 0), false);
        assert!(well[0].starts_with("Fire help: 18 full / "), "{well:?}");
        let tower = lines(&of_kind(TOWER, 0), true);
        assert!(tower[0].starts_with("Archers shoot ") && tower[0].ends_with("no archers inside yet"));
        assert!(lines(&of_kind(0, 0), false).is_empty());
    }

    #[test]
    fn bolts_fly_farther_than_arrows() {
        assert!(crossbow_share() > 1.0);
    }
}
