//! Villagers' names and trades (web/src/villagernames.ts): a few named specialists first, then
//! given and family names drawn from the village's position, with "the 2nd" once they run out.

const GIVEN: [&str; 28] = [
    "Adele",
    "Boudewijn",
    "Clara",
    "Diederik",
    "Elisabeth",
    "Filip",
    "Godelieve",
    "Hendrik",
    "Ida",
    "Jan",
    "Kathelijne",
    "Lieven",
    "Margriet",
    "Niklaas",
    "Odile",
    "Pieter",
    "Sibille",
    "Robrecht",
    "Trude",
    "Willem",
    "Beatrijs",
    "Gillis",
    "Lijsbeth",
    "Wouter",
    "Logg",
    "Real",
    "Realerend",
    "Realicus",
];
const FAMILY: [&str; 20] = [
    "Van den Berg",
    "Van den Bos",
    "Van Damme",
    "De Clercq",
    "De Smet",
    "Van de Velde",
    "De Vos",
    "Van den Broeck",
    "Van Dijk",
    "De Vries",
    "De Ridder",
    "Van der Molen",
    "Van Aelst",
    "Van Loo",
    "De Bruyn",
    "Maes",
    "Van Der Tree",
    "De Brosk",
    "Creatore",
    "Creatius Maximus",
];

const WOODCUTTER: u8 = 4;
const BUILDERS_YARD: u8 = 20;
const MARKET: u8 = 28;

/// The named specialists and the trades they take first.
pub(crate) const NAMED: [(&str, &[u8]); 6] = [
    ("REALICUS CREATIUS MAXIMUS", &[BUILDERS_YARD]),
    ("Logg VanDerTree", &[WOODCUTTER]),
    ("Dtree", &[WOODCUTTER]),
    ("RealCreate", &[BUILDERS_YARD]),
    ("RealCBro", &[BUILDERS_YARD]),
    ("RealCBroTwo", &[BUILDERS_YARD, MARKET]),
];

fn job_name(kind: u8) -> Option<&'static str> {
    match kind {
        WOODCUTTER => Some("Woodcutter"),
        BUILDERS_YARD => Some("Builder"),
        MARKET => Some("Market attendant"),
        _ => None,
    }
}

/// What somebody is called who works in a building of this kind.
pub(crate) fn trade(workplace_kind: u8) -> Option<&'static str> {
    Some(match workplace_kind {
        1 => "farmer",
        WOODCUTTER => "woodcutter",
        5 => "sawyer",
        6 => "stonecutter",
        7 => "clay digger",
        8 => "brickmaker",
        9 | 10 => "miner",
        11 => "charcoal burner",
        12 => "smelter",
        13 => "blacksmith",
        14 => "coiner",
        17 => "chaplain",
        18 => "hunter",
        BUILDERS_YARD | game_core::SITE => "builder",
        25 => "storekeeper",
        27 | 51 => "clerk",
        MARKET => "merchant",
        29 => "miller",
        30 | 31 => "gardener",
        35 => "boatman",
        36 => "toll collector",
        39 => "nurse",
        40 => "gravedigger",
        41 => "fisher",
        42 => "fish smoker",
        43 => "baker",
        45 => "shepherd",
        46 => "swineherd",
        47 => "stable hand",
        game_core::PRISON => "jailer",
        game_core::WEAVER => "weaver",
        game_core::CLOTH_HALL => "cloth merchant",
        48 => "forester",
        49 => "envoy",
        50 => "fire warden",
        _ => return None,
    })
}

/// The workplaces of the villagers from the staffed slots (`staffed`, building indices; `kinds`, each building's
/// kind). `now` has where each of them works at present, if anywhere. The named specialists take a slot of their trade
/// first, then everybody keeps the work they have, and who has none takes what is left: those of whom `last` is true
/// after the others.
pub(crate) fn workplaces(staffed: &[usize], kinds: &[u8], now: &[Option<usize>], last: impl Fn(usize) -> bool) -> Vec<usize> {
    let mut slots = staffed.to_vec();
    let mut work: Vec<Option<usize>> = vec![None; now.len()];
    for (i, (_, jobs)) in NAMED.iter().enumerate().take(now.len()) {
        work[i] = Some(0);
        for job in *jobs {
            if let Some(slot) = slots.iter().position(|&b| kinds.get(b) == Some(job)) {
                work[i] = Some(slots.remove(slot));
                break;
            }
        }
    }
    stay(&mut work, &mut slots, now);
    let mut seekers: Vec<usize> = (0..now.len()).filter(|&i| work[i].is_none()).collect();
    seekers.sort_by_key(|&i| last(i));
    for (i, slot) in seekers.into_iter().zip(slots) {
        work[i] = Some(slot);
    }
    work.into_iter().map(|building| building.unwrap_or(0)).collect()
}

/// The homes of the villagers: everybody stays where they live as long as there is a place, and the others move in
/// where there is one, spread over the village.
pub(crate) fn homes(places: &[usize], now: &[Option<usize>]) -> Vec<usize> {
    let mut free = places.to_vec();
    let mut homes = vec![None; now.len()];
    stay(&mut homes, &mut free, now);
    let mut next = 0;
    homes
        .into_iter()
        .map(|home| {
            home.or_else(|| {
                next = (next + 7) % free.len().max(1);
                (!free.is_empty()).then(|| free.remove(next))
            })
            .or_else(|| places.first().copied())
            .unwrap_or(0)
        })
        .collect()
}

/// Whoever has no place yet keeps the one they have `now`, if it is still among the `slots`.
fn stay(places: &mut [Option<usize>], slots: &mut Vec<usize>, now: &[Option<usize>]) {
    let mut left = std::collections::HashMap::new();
    for &slot in slots.iter() {
        *left.entry(slot).or_insert(0_usize) += 1;
    }
    let mut kept = std::collections::HashMap::new();
    for (place, now) in places.iter_mut().zip(now) {
        if let (None, Some(now)) = (*place, *now)
            && let Some(left) = left.get_mut(&now).filter(|left| **left > 0)
        {
            *left -= 1;
            *kept.entry(now).or_insert(0_usize) += 1;
            *place = Some(now);
        }
    }
    slots.retain(|slot| match kept.get_mut(slot) {
        Some(taken) if *taken > 0 => {
            *taken -= 1;
            false
        }
        _ => true,
    });
}

/// A villager's trade by name, when they have one (the named specialists').
pub(crate) fn job(id: u32, workplace_kind: u8) -> Option<&'static str> {
    let jobs = NAMED.get(id as usize)?.1;
    let profession = if jobs.contains(&workplace_kind) {
        workplace_kind
    } else {
        *jobs.first()?
    };
    job_name(profession)
}

fn ordinal(n: u32) -> String {
    let suffix = match (n % 100, n % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// A villager's name: the same for the same village and id as in the browser.
pub(crate) fn name(id: u32, village_x: f32, village_z: f32) -> String {
    if let Some((person, _)) = NAMED.get(id as usize) {
        return (*person).to_string();
    }
    let salt = ((village_x.round() as i32).wrapping_mul(37)
        ^ (village_z.round() as i32).wrapping_mul(73)) as u32;
    let index = id as usize - NAMED.len();
    let combinations = GIVEN.len() * FAMILY.len();
    let slot = index % GIVEN.len();
    let given = GIVEN[(slot + salt as usize) % GIVEN.len()];
    let family = FAMILY[(index / GIVEN.len() + slot * 3 + (salt >> 6) as usize) % FAMILY.len()];
    let full = format!("{given} {family}");
    let reserved = NAMED
        .iter()
        .any(|(person, _)| person.eq_ignore_ascii_case(&full));
    let generation = (index / combinations) as u32 + if reserved { 2 } else { 1 };
    if generation == 1 {
        full
    } else {
        format!("{full} the {}", ordinal(generation))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_the_browser() {
        assert_eq!(name(0, 0.0, 0.0), "REALICUS CREATIUS MAXIMUS");
        // browser: salt 0, index 0 → GIVEN[0] FAMILY[0]
        assert_eq!(name(6, 0.0, 0.0), "Adele Van den Berg");
        // index 1: GIVEN[1], FAMILY[(0 + 3) % 20]
        assert_eq!(name(7, 0.0, 0.0), "Boudewijn De Clercq");
        assert!(name(6 + 28 * 20, 0.0, 0.0).ends_with("the 2nd"));
        assert_eq!(ordinal(11), "11th");
        assert_eq!(ordinal(23), "23rd");
    }

    #[test]
    fn specialists_take_their_trade_first() {
        // buildings: 0 farm (2), 1 woodcutter (4), 2 builders' yard (20)
        let kinds = [2, 4, 20];
        let work = workplaces(&[0, 0, 1, 2], &kinds, &[None; 4], |_| false);
        assert_eq!(work[0], 2, "Realicus builds");
        assert_eq!(work[1], 1, "Logg cuts wood");
        assert_eq!(&work[2..], &[0, 0], "the rest take what is left in order");
        assert_eq!(job(1, 4), Some("Woodcutter"));
        assert_eq!(job(9, 4), None);
    }

    #[test]
    fn everybody_keeps_their_work_and_their_home() {
        let kinds = [1; 9];
        // six specialists without a slot of their trade, then four others
        let mut now = [None; 10];
        (now[6], now[8]) = (Some(5), Some(3));
        let work = workplaces(&[1, 3, 5, 5], &kinds, &now, |i| i == 7);
        assert_eq!(&work[6..], &[5, 5, 3, 1], "they stay, and who comes last takes the last place");
        let work = workplaces(&[1, 3], &kinds, &now, |i| i == 7);
        assert_eq!(&work[6..], &[1, 0, 3, 0], "whose place is gone takes the next free one, and the child goes without");

        let now = [Some(4), None, Some(2), Some(4), Some(4)];
        let at = homes(&[2, 4, 4, 6, 7], &now);
        assert_eq!((at[0], at[2], at[3]), (4, 2, 4));
        let mut moved = [at[1], at[4]];
        moved.sort_unstable();
        assert_eq!(moved, [6, 7], "the house was full, and a newcomer finds a bed");
        assert_eq!(homes(&[], &now[..1]), [0]);
    }

    #[test]
    fn who_works_somewhere_has_a_trade() {
        for kind in [1, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 18, 20, 28, 43, 45, 46, 48] {
            assert!(trade(kind).is_some(), "{kind}");
        }
        assert_eq!(trade(15), None, "nobody without work");
    }
}
