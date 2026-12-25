//! What a villager says when you walk up to them. The line depends on the moment (a battle, a storm, snow, night), on how the village
//! feels, and on the trade they work in; which of the fitting lines it is changes slowly, so a person does not babble.

/// What the speaker can see of the world.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Moment {
    pub battle: bool,
    pub night: f32,
    pub rain: f32,
    pub snow: f32,
    /// The village's happiness, 0..100.
    pub happiness: u32,
}

impl Moment {
    pub(crate) fn of(world: &game_core::World) -> Self {
        let tick = world.tick();
        Self {
            battle: world.battle_active(),
            night: crate::atmosphere::sun_at(crate::atmosphere::day_phase(tick, 0.0)).night,
            rain: crate::atmosphere::rain(tick),
            snow: crate::atmosphere::snow(tick),
            happiness: world.happiness(),
        }
    }
}

const BATTLE: &[&str] = &[
    "Get inside! They are at the gates!",
    "Is the wall holding? Tell me the wall is holding.",
    "Heaven help us. Stay close to the soldiers.",
    "I have hidden the children in the cellar.",
];
const STORM: &[&str] = &[
    "This rain has been coming down since matins.",
    "The roads will be mud to the knee by evening.",
    "My thatch had better hold.",
    "Good weather for the ducks, if no one else.",
];
const SNOW: &[&str] = &[
    "Mind the ice by the well.",
    "More firewood, that is what winter is. Firewood.",
    "My fingers have forgotten they are fingers.",
    "The snow is pretty from indoors.",
];
const NIGHT: &[&str] = &[
    "Late to be walking. Take a lantern.",
    "Quiet tonight. Too quiet, my wife says.",
    "Everyone with sense is in bed.",
    "Do you hear the owls?",
];
const UNHAPPY: &[&str] = &[
    "Things are hard, and nobody listens.",
    "The children are hungry. That is all I will say.",
    "We work and work, and for whom?",
    "Some are talking of leaving.",
];
const HAPPY: &[&str] = &[
    "A good place to live, this. Thank you for it.",
    "Fine day, friend. Fine village.",
    "My wife says we should have another child. I say, ask the reeve.",
    "We have never eaten so well.",
];
const PLAIN: &[&str] = &[
    "God keep you.",
    "Well met.",
    "Good morning to you.",
    "Another day, another loaf.",
    "Careful where you step.",
    "If you are lost, the market is that way. Probably.",
];

const FARM: &[&str] = &[
    "The soil is good this year. Do not tell the bailiff.",
    "Wheat does not sow itself, you know.",
    "A fallow field is not a lazy field, whatever they say.",
];
const FORGE: &[&str] = &[
    "Iron does not wait, and neither do I.",
    "Mind the sparks. Mind the anvil. Mind everything.",
    "A good blade takes a week; a bad one, an afternoon.",
];
const TIMBER: &[&str] = &[
    "Oak for beams, ash for handles, and never the other way round.",
    "I can tell a tree's age by the sound it makes when it falls.",
    "The saw sings if you keep it sharp.",
];
const STONE: &[&str] = &[
    "Stone is honest. It stays where you put it.",
    "Every wall you see was carried here by hand.",
    "The quarry took my father's back and gave us the church.",
];
const CHAPEL: &[&str] = &[
    "The bell calls three times a day, and I answer once, on a good day.",
    "Pray for the harvest, and for the weather, and for the reeve.",
    "Peace be with you, traveller.",
];
const HUNT: &[&str] = &[
    "The deer are shy this month.",
    "I have not seen a boar that big since my youth.",
    "Quiet now. You will scare the game.",
];
const GUARD: &[&str] = &[
    "Keep to the road and no one gets hurt.",
    "I sleep with one eye open, as the captain taught me.",
    "All quiet on the walls.",
];
const MARKET: &[&str] = &[
    "Fresh bread, fresh cheese, fresh gossip!",
    "A fair price for a fair man. Are you a fair man?",
    "Coin is lighter than grain, but it does not feed you.",
];
const HEALER: &[&str] = &[
    "Wash your hands, and drink only from the well.",
    "A fever breaks or it does not. Rest helps either way.",
    "Willow bark for pain, honey for wounds. That is half my art.",
];

/// The lines for a workplace kind (the game core's building kinds).
fn trade(kind: u8) -> &'static [&'static str] {
    match kind {
        1 | 30 => FARM,
        12..=14 => FORGE,
        4 | 5 | 20 | 48 => TIMBER,
        6 | 8..=10 => STONE,
        17 => CHAPEL,
        18 => HUNT,
        19 | 22 | 36 => GUARD,
        28 | 43 => MARKET,
        39 => HEALER,
        _ => PLAIN,
    }
}

fn mix(a: u32, b: u32) -> u32 {
    let mut x = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^ (x >> 12)
}

/// What villager `id`, working at a building of `kind`, says in `moment`. `slot` changes now and then (say every twenty seconds), so a person
/// who is still there says something else after a while; the same slot always gives the same words.
pub(crate) fn line(id: u32, kind: u8, moment: &Moment, slot: u32) -> &'static str {
    let pool: &[&[&str]] = if moment.battle {
        &[BATTLE]
    } else if moment.rain > 0.5 {
        &[STORM, trade(kind)]
    } else if moment.snow > 0.4 {
        &[SNOW, trade(kind)]
    } else if moment.night > 0.6 {
        &[NIGHT, PLAIN]
    } else if moment.happiness < 35 {
        &[UNHAPPY, trade(kind)]
    } else if moment.happiness > 75 {
        &[HAPPY, trade(kind), PLAIN]
    } else {
        &[trade(kind), PLAIN]
    };
    let h = mix(id, slot);
    let list = pool[(h >> 20) as usize % pool.len()];
    list[(h as usize) % list.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_battle_overrides_everything_and_lines_are_stable_per_slot() {
        let war = Moment { battle: true, night: 1.0, rain: 1.0, snow: 1.0, happiness: 0 };
        for id in 0..40 {
            assert!(BATTLE.contains(&line(id, 17, &war, 3)));
            assert_eq!(line(id, 17, &war, 3), line(id, 17, &war, 3));
        }
    }

    #[test]
    fn the_trade_and_the_mood_shape_the_words() {
        let calm = Moment { happiness: 55, ..Moment::default() };
        let mut forge = std::collections::BTreeSet::new();
        for slot in 0..200 {
            forge.insert(line(7, 13, &calm, slot));
        }
        assert!(forge.iter().any(|l| FORGE.contains(l)), "smiths talk about iron");
        assert!(forge.iter().all(|l| FORGE.contains(l) || PLAIN.contains(l)));
        let sad = Moment { happiness: 10, ..Moment::default() };
        assert!((0..60).any(|slot| UNHAPPY.contains(&line(3, 1, &sad, slot))));
        let storm = Moment { rain: 0.9, ..Moment::default() };
        assert!((0..60).any(|slot| STORM.contains(&line(3, 1, &storm, slot))));
    }

    #[test]
    fn every_line_fits_a_caption() {
        for list in [BATTLE, STORM, SNOW, NIGHT, UNHAPPY, HAPPY, PLAIN, FARM, FORGE, TIMBER, STONE, CHAPEL, HUNT, GUARD, MARKET, HEALER] {
            assert!(list.len() >= 3);
            for line in list {
                assert!(line.len() < 80, "{line}");
            }
        }
    }
}
