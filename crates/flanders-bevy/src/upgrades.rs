//! What can be upgraded, and what that costs (web/src/multiselect.ts `planUpgrade` and
//! `planRaise`), for one building, several chosen together, and the whole village.

const STRIDE: usize = 10;
const WALL: u8 = 2;
const GATE: u8 = 22;
const ROAD: u8 = 37;
const HOUSE: u8 = 0;
/// Walls and gates are of stone from this tier on.
const STONE: u8 = 2;

/// Resource and count.
pub(crate) type Cost = Vec<(usize, i32)>;

#[derive(Debug, Default, PartialEq, Clone)]
pub(crate) struct Plan {
    /// The buildings that will be upgraded, in order.
    pub go: Vec<u32>,
    /// How many are at their highest tier already.
    pub full: usize,
    /// How many the stores cannot pay for after the ones before them.
    pub poor: usize,
    /// What `go` costs together.
    pub total: Cost,
}

/// How a wall goes up to stone.
#[derive(Debug, Default, PartialEq, Clone)]
pub(crate) struct Raise {
    /// One building for every tier it goes up, in order.
    pub steps: Vec<u32>,
    pub pieces: usize,
    /// Pieces that stay behind because the stores run out.
    pub short: usize,
    pub total: Cost,
}

/// The stores while a plan spends from them.
struct Purse {
    left: Vec<i32>,
    spent: std::collections::BTreeMap<usize, i32>,
}

impl Purse {
    fn new(stocks: &[i32]) -> Self {
        Self {
            left: stocks.to_vec(),
            spent: Default::default(),
        }
    }

    fn pay(&mut self, cost: &Cost) -> bool {
        if !short(cost, &self.left).is_empty() {
            return false;
        }
        for &(resource, count) in cost {
            self.left[resource] -= count;
            *self.spent.entry(resource).or_default() += count;
        }
        true
    }

    fn total(self) -> Cost {
        self.spent.into_iter().collect()
    }
}

fn building(flat: &[f32], index: u32) -> Option<(u8, u8)> {
    let row = flat.get(index as usize * STRIDE..index as usize * STRIDE + 2)?;
    Some((row[0] as u8, row[1] as u8))
}

pub(crate) fn cost(kind: u8, tier: u8) -> Cost {
    game_core::upgrade_cost_flat(kind, tier)
        .chunks_exact(2)
        .map(|pair| (pair[0] as usize, pair[1]))
        .collect()
}

/// What the stores are short of for `cost`.
pub(crate) fn short(cost: &[(usize, i32)], stocks: &[i32]) -> Cost {
    cost.iter()
        .filter_map(|&(resource, count)| {
            let missing = count - stocks.get(resource).copied().unwrap_or(0);
            (missing > 0).then_some((resource, missing))
        })
        .collect()
}

/// Days until the stores have what is missing at today's steady rates; nothing when one of them
/// is not growing.
pub(crate) fn days_until(missing: &[(usize, i32)], rates: &[i32]) -> Option<f32> {
    missing
        .iter()
        .map(|&(resource, count)| {
            let rate = rates.get(resource).copied().unwrap_or(0);
            (rate > 0).then(|| count as f32 / rate as f32)
        })
        .try_fold(0.0_f32, |most, days| Some(most.max(days?)))
}

/// "about half a day", "about 3 days".
pub(crate) fn wait_text(days: f32) -> String {
    match days {
        d if d <= 0.3 => "in a few hours".into(),
        d if d <= 0.75 => "in about half a day".into(),
        d if d <= 1.4 => "in about a day".into(),
        d => format!("in about {} days", d.round()),
    }
}

/// What a house of `tier` and the one after it need of the village, from `World::house_needs`
/// (the tier each need starts at, then whether the village has it): the need, whether it is met,
/// and whether only the next tier asks for it.
pub(crate) fn needs_so_far(needs: &[i32], tier: u8) -> Vec<(&'static str, bool, bool)> {
    let tier = i32::from(tier);
    [
        "a second food besides grain (bread, fish or meat)",
        "a market",
        "a chapel",
        "tools in store",
        "a well",
    ]
    .into_iter()
    .enumerate()
    .filter_map(|(i, name)| {
        let (from, have) = (*needs.get(i)?, *needs.get(i + 5)? > 0);
        (from <= tier + 1).then_some((name, have, from > tier))
    })
    .collect()
}

/// What the village lacks for a house to grow to `tier`.
pub(crate) fn missing_needs(needs: &[i32], tier: u8) -> Vec<&'static str> {
    needs_so_far(needs, tier.saturating_sub(1))
        .into_iter()
        .filter(|(_, have, _)| !have)
        .map(|(name, ..)| name)
        .collect()
}

/// Which of `ids` go up a tier when they are paid for one after another, the first built first.
pub(crate) fn plan(
    ids: &[u32],
    flat: &[f32],
    stocks: &[i32],
    max_tier: impl Fn(u8) -> u8,
    cost: impl Fn(u8, u8) -> Cost,
) -> Plan {
    let mut ids = ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    let mut purse = Purse::new(stocks);
    let mut plan = Plan::default();
    for id in ids {
        let Some((kind, tier)) = building(flat, id) else {
            continue;
        };
        if tier >= max_tier(kind) {
            plan.full += 1;
        } else if purse.pay(&cost(kind, tier + 1)) {
            plan.go.push(id);
        } else {
            plan.poor += 1;
        }
    }
    plan.total = purse.total();
    plan
}

/// Raises the wall and gate pieces among `ids` to stone round by round, so a short stock leaves
/// the ring evenly built instead of one stretch finished and the rest bare.
pub(crate) fn raise(
    ids: &[u32],
    flat: &[f32],
    stocks: &[i32],
    max_tier: impl Fn(u8) -> u8,
    cost: impl Fn(u8, u8) -> Cost,
) -> Raise {
    let mut purse = Purse::new(stocks);
    let mut plan = Raise::default();
    let mut behind: Vec<(u32, u8, u8, bool)> = ids
        .iter()
        .filter_map(|&id| Some((id, building(flat, id)?)))
        .filter(|(_, (kind, tier))| {
            matches!(*kind, WALL | GATE) && *tier < STONE.min(max_tier(*kind))
        })
        .map(|(id, (kind, tier))| (id, kind, tier, false))
        .collect();
    behind.sort_unstable();
    behind.dedup();
    let mut moved = true;
    while moved {
        moved = false;
        for (id, kind, tier, stuck) in &mut behind {
            if *stuck || *tier >= STONE.min(max_tier(*kind)) {
                continue;
            }
            if purse.pay(&cost(*kind, *tier + 1)) {
                *tier += 1;
                plan.steps.push(*id);
                moved = true;
            } else {
                *stuck = true;
            }
        }
    }
    let mut raised = plan.steps.clone();
    raised.sort_unstable();
    raised.dedup();
    plan.pieces = raised.len();
    plan.short = behind.iter().filter(|(.., stuck)| *stuck).count();
    plan.total = purse.total();
    plan
}

/// Every building of one kind and tier that has a tier above it.
#[derive(Debug, PartialEq, Clone)]
pub(crate) struct Row {
    pub kind: u8,
    pub tier: u8,
    pub all: Vec<u32>,
    /// What one costs.
    pub cost: Cost,
    /// How many the stores can pay for now, on their own.
    pub payable: usize,
    /// What a house still needs of the village before it can grow.
    pub needs: Vec<&'static str>,
}

/// Everything in the village that could go up a tier, what can be paid for now first. Roads
/// have their own page.
pub(crate) fn overview(
    flat: &[f32],
    stocks: &[i32],
    house_needs: &[i32],
    busy: impl Fn(u32) -> bool,
    max_tier: impl Fn(u8) -> u8,
    cost: impl Fn(u8, u8) -> Cost,
) -> Vec<Row> {
    let mut groups = std::collections::BTreeMap::<(u8, u8), Vec<u32>>::new();
    for (index, row) in flat.chunks_exact(STRIDE).enumerate() {
        let (kind, tier) = (row[0] as u8, row[1] as u8);
        if kind != ROAD && kind != game_core::SITE && tier < max_tier(kind) && !busy(index as u32) {
            groups.entry((kind, tier)).or_default().push(index as u32);
        }
    }
    let mut rows: Vec<Row> = groups
        .into_iter()
        .map(|((kind, tier), all)| {
            let needs = if kind == HOUSE {
                missing_needs(house_needs, tier + 1)
            } else {
                Vec::new()
            };
            let payable = if needs.is_empty() {
                plan(&all, flat, stocks, &max_tier, &cost).go.len()
            } else {
                0
            };
            Row {
                kind,
                tier,
                cost: cost(kind, tier + 1),
                payable,
                needs,
                all,
            }
        })
        .collect();
    rows.sort_by_key(|row| row.payable == 0);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(buildings: &[(u8, u8)]) -> Vec<f32> {
        buildings
            .iter()
            .flat_map(|&(kind, tier)| {
                let mut row = [0.0; STRIDE];
                (row[0], row[1]) = (f32::from(kind), f32::from(tier));
                row
            })
            .collect()
    }

    /// Ten wood for every tier, whatever the building.
    fn wood(_: u8, tier: u8) -> Cost {
        vec![(0, 10 * i32::from(tier))]
    }

    #[test]
    fn a_plan_pays_for_one_after_another() {
        let flat = flat(&[(5, 0), (5, 3), (5, 1), (5, 0)]);
        let plan = plan(&[3, 0, 1, 2, 3], &flat, &[25], |_| 3, wood);
        assert_eq!(plan.go, [0, 3]);
        assert_eq!((plan.full, plan.poor), (1, 1));
        assert_eq!(plan.total, [(0, 20)]);
    }

    #[test]
    fn a_wall_goes_up_evenly() {
        // A fence (21) stays as it is; two palisades both reach tier 1 before one reaches stone.
        let flat = flat(&[(2, 0), (21, 0), (2, 0), (2, 2)]);
        let plan = raise(&[0, 1, 2, 3], &flat, &[40], |_| 3, wood);
        assert_eq!(plan.steps, [0, 2, 0]);
        assert_eq!((plan.pieces, plan.short), (2, 1));
        assert_eq!(plan.total, [(0, 40)]);
    }

    #[test]
    fn the_overview_starts_with_what_can_be_paid() {
        let flat = flat(&[(4, 1), (6, 0), (6, 0), (37, 0), (6, 3)]);
        let rows = overview(&flat, &[15], &[], |index| index == 2, |_| 3, wood);
        let seen: Vec<_> = rows
            .iter()
            .map(|row| (row.kind, row.tier, row.all.len(), row.payable))
            .collect();
        assert_eq!(seen, [(6, 0, 1, 1), (4, 1, 1, 0)]);
    }

    #[test]
    fn houses_wait_for_what_their_next_tier_needs() {
        // As the core gives them: the tier each need starts at, then whether the village has it.
        let needs = [1, 2, 2, 3, 3, 0, 1, 0, 0, 1];
        assert_eq!(missing_needs(&needs, 1).len(), 1);
        assert_eq!(missing_needs(&needs, 2)[1], "a chapel");
        assert_eq!(missing_needs(&needs, 3).len(), 3);
    }

    #[test]
    fn the_wait_is_for_the_slowest_of_the_missing_goods() {
        assert_eq!(days_until(&[(0, 20), (1, 5)], &[10, 1]), Some(5.0));
        assert_eq!(days_until(&[(0, 20)], &[0]), None);
        assert_eq!(wait_text(5.0), "in about 5 days");
        assert_eq!(short(&vec![(0, 12), (1, 3)], &[10, 3]), [(0, 2)]);
    }
}
