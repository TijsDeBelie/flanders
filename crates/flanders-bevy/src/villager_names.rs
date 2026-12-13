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

/// The workplaces of `count` villagers from the staffed slots (`staffed`, building indices;
/// `kinds`, each building's kind): the named specialists take a slot of their trade first.
pub(crate) fn workplaces(staffed: &[usize], kinds: &[u8], count: usize) -> Vec<usize> {
    let mut slots = staffed.to_vec();
    let mut work: Vec<Option<usize>> = vec![None; count];
    for (i, (_, jobs)) in NAMED.iter().enumerate().take(count) {
        work[i] = Some(0);
        for job in *jobs {
            if let Some(slot) = slots.iter().position(|&b| kinds.get(b) == Some(job)) {
                work[i] = Some(slots.remove(slot));
                break;
            }
        }
    }
    let mut next = 0;
    work.into_iter()
        .map(|building| {
            building.unwrap_or_else(|| {
                let b = slots.get(next).copied().unwrap_or(0);
                next += 1;
                b
            })
        })
        .collect()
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
        let work = workplaces(&[0, 0, 1, 2], &kinds, 4);
        assert_eq!(work[0], 2, "Realicus builds");
        assert_eq!(work[1], 1, "Logg cuts wood");
        assert_eq!(&work[2..], &[0, 0], "the rest take what is left in order");
        assert_eq!(job(1, 4), Some("Woodcutter"));
        assert_eq!(job(9, 4), None);
    }
}
