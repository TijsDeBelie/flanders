//! The words of the Village pane's steward line and its Winter and Workers sheets, worked out
//! from the core's numbers (`steward_status`, `winter_numbers`, `staffing_flat`,
//! `staffing_totals`). Kept free of Bevy so the wording is tested on its own, as the browser's
//! steward.ts, winter.ts and workview.ts are.

/// What each steward flag means, in the core's order of urgency.
const RISKS: [&str; 7] = [
    "The village needs orders in an active battle.",
    "Scouts spotted raiders. Review your defences.",
    "A fire needs your attention.",
    "An outbreak needs your attention.",
    "The larder is low. Check your food supply and workers.",
    "The village needs firewood for winter.",
    "A visitor or village event needs a decision.",
];

/// "263 meals in stores · 160 firewood · 0 ruins" from `steward_status`.
pub(crate) fn stores_line(status: &[i32]) -> String {
    let at = |index: usize| status.get(index).copied().unwrap_or(0);
    let ruins = at(3);
    format!(
        "{} meals in stores · {} firewood · {ruins} {}",
        at(1),
        at(2),
        if ruins == 1 { "ruin" } else { "ruins" }
    )
}

/// The steward's warnings, most urgent first.
pub(crate) fn risks(flags: i32) -> Vec<&'static str> {
    RISKS
        .iter()
        .enumerate()
        .filter(|(index, _)| flags & (1 << index) != 0)
        .map(|(_, text)| *text)
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tone {
    Plain,
    Good,
    Bad,
}

/// One row of the Winter sheet.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Line {
    pub title: String,
    pub text: String,
    pub tone: Tone,
}

fn days(tenths: i32) -> String {
    if tenths < 0 {
        return "no limit".into();
    }
    let days = f64::from(tenths) / 10.0;
    if days >= 10.0 {
        format!("{} days", (days).round())
    } else {
        format!("{days:.1} days")
    }
}

/// Days from tenths of a day: "4.5 days", "12 days" from ten on.
fn spell_days(tenths: i32) -> String {
    match tenths {
        ..0 => "no limit".into(),
        100.. => format!("{} days", (tenths + 5) / 10),
        _ => format!("{}.{} days", tenths / 10, tenths % 10),
    }
}

/// What the season means for the village (winter.ts `winterTip`).
pub(crate) fn winter_tip(numbers: &[i32], season: u8) -> String {
    let at = |index: usize| numbers.get(index).copied().unwrap_or(0);
    let (grain, hay) = (at(0), at(1));
    let wood = format!(
        "Firewood {} ({}/day in winter, {} of it).",
        at(13),
        at(2),
        spell_days(at(3))
    );
    if season == 3 {
        let warm = if at(5) == 1 {
            "The village is warm.".into()
        } else if at(4) == 1 {
            "\n!COLD for a day!".into()
        } else {
            format!("\n!COLD for {} days!", at(4))
        };
        if at(14) == 1 {
            return format!("Winter, the last day. {warm}\nFarms make {grain}% grain ({hay}% with haystacks).\n{wood}\nClick for details.");
        }
        return format!(
            "Winter, {} days left. {warm}\nFarms make {grain}% grain ({hay}% with haystacks).\n{wood}\nClick for details.",
            at(14)
        );
    }
    if at(8) == 1 {
        return format!("Winter comes tomorrow.\n{wood}\nFarms will make {grain}% grain then ({hay}% with haystacks).\nClick for details.");
    }
    format!(
        "{} days until winter.\n{wood}\nFarms will make {grain}% grain then ({hay}% with haystacks).\nClick for details.",
        at(8)
    )
}

/// The warning as autumn begins and a last call on its final day (winter.ts `winterWarning`):
/// the words, and whether the firewood is short. `day` is the day of the season, from 1.
pub(crate) fn winter_warning(numbers: &[i32], season: u8, day: u64) -> Option<(String, bool)> {
    let at = |index: usize| numbers.get(index).copied().unwrap_or(0);
    let short = (0..100).contains(&at(3));
    match (season, day) {
        (2, 1) => Some((
            format!(
                "Winter comes in {} days. Farms will make only {}% grain and the village will burn {} firewood a day: stock up.",
                at(8),
                at(0),
                at(2)
            ),
            short,
        )),
        (2, 10) if at(3) < 0 => Some(("Winter starts tomorrow.".into(), false)),
        (2, 10) => Some((
            format!(
                "Winter starts tomorrow. Firewood for {}{}",
                spell_days(at(3)),
                if short {
                    ": not enough for the whole winter, cut more wood!"
                } else {
                    "."
                }
            ),
            short,
        )),
        _ => None,
    }
}

/// The rows of the Winter sheet: what winter does here, with this village's numbers
/// (`winter_numbers`, the headcount, the season 0..3, the food reserve text and the stock limits).
pub(crate) fn winter_lines(
    numbers: &[i32],
    population: u32,
    season: u8,
    food: (String, bool),
    reserves: (i32, i32),
) -> Vec<Line> {
    let at = |index: usize| numbers.get(index).copied().unwrap_or(0);
    let (grain, grain_hay, per_day, left_tenths, cold_days, warm, grace, chance) =
        (at(0), at(1), at(2), at(3), at(4), at(5) == 1, at(6), at(7));
    let (to_winter, beds, sheds, wood, winter_left, shed_saves) =
        (at(8), at(9), at(10), at(13), at(14), at(15));
    let (step, max, hospital_grace, sheds_per_log) =
        (at(17), at(18), at(19), at(20));
    let winter = season == 3;
    let left = (left_tenths >= 0).then(|| f64::from(left_tenths) / 10.0);
    let enough = left.is_none_or(|left| left >= if winter { f64::from(winter_left) } else { 10.0 });
    let plain = |title: String, text: String| Line {
        title,
        text,
        tone: Tone::Plain,
    };
    let sheds_text = if sheds == 0 {
        format!("Every {sheds_per_log} woodsheds on houses save one log each time wood is burned.")
    } else if shed_saves > 0 {
        format!("Your woodsheds save {shed_saves} a day.")
    } else {
        format!("It takes {sheds_per_log} woodsheds to save a log. You have {sheds}.")
    };
    let mut lines = vec![
        plain(
            format!("Farms make {grain}% of the usual grain"),
            format!(
                "With haystacks beside the field: {grain_hay}%. Winter does not touch fish and game."
            ),
        ),
        Line {
            title: "Food reserves".into(),
            text: food.0,
            tone: if food.1 { Tone::Bad } else { Tone::Plain },
        },
        plain(
            format!("Firewood: {per_day} a day for {population} villagers"),
            format!(
                "{sheds_text} Sharing the wood halves what is burned."
            ),
        ),
        Line {
            title: if left.is_none() {
                "No firewood is burned right now".into()
            } else {
                format!("Firewood left: {}", days(left_tenths))
            },
            text: format!(
                "{wood} in store{}. {}",
                if winter {
                    format!(" and {winter_left} winter days to go")
                } else if to_winter == 1 {
                    ", winter comes tomorrow and lasts 10 days".into()
                } else {
                    format!(", winter is {to_winter} days away and lasts 10 days")
                },
                if enough {
                    "That should do."
                } else {
                    "That will not last the winter: cut more wood or buy firewood when winter begins."
                }
            ),
            tone: if enough { Tone::Good } else { Tone::Bad },
        },
        Line {
            title: "If the village goes cold".into(),
            text: format!(
                "Only when the wood runs out. Everybody is unhappy at once, and after {grace} cold days somebody may die: {step}% more chance each day, up to {max}%.{}{}",
                if beds > 0 {
                    String::new()
                } else {
                    format!(" A staffed hospital gives {hospital_grace} more days.")
                },
                if warm {
                    String::new()
                } else if cold_days == 1 {
                    format!(" It has been cold for a day: {chance}% chance today.")
                } else {
                    format!(" It has been cold for {cold_days} days: {chance}% chance today.")
                }
            ),
            tone: if warm { Tone::Plain } else { Tone::Bad },
        },
        plain(
            "What helps".into(),
            "Haystacks, woodsheds, woodcutters, a staffed hospital, and the firewood for sale when winter begins (60 gold for 80 wood).".into(),
        ),
    ];
    let (grain_kept, wood_kept) = reserves;
    if grain_kept > 0 || wood_kept > 0 {
        lines.push(plain(
            "Stock limits".into(),
            format!("{grain_kept} grain and {wood_kept} wood protected from automatic spending."),
        ));
    }
    lines
}

/// The workforce in numbers (`staffing_totals`).
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct Totals {
    pub adults: u32,
    pub workers: u32,
    pub children: u32,
    pub elders: u32,
    pub sick: u32,
    pub jobs: u32,
    pub placed: u32,
    pub idle: u32,
    pub efficiency: u32,
    pub promised: u32,
}

impl Totals {
    pub(crate) fn parse(flat: &[u32]) -> Self {
        let at = |index: usize| flat.get(index).copied().unwrap_or(0);
        Self {
            adults: at(0),
            workers: at(1),
            children: at(2),
            elders: at(3),
            sick: at(4),
            jobs: at(5),
            placed: at(6),
            idle: at(7),
            efficiency: at(8),
            promised: at(9),
        }
    }

    /// "Not working: …" and what is going on with the hands.
    pub(crate) fn note(&self) -> String {
        let housekeeping = self.adults.saturating_sub(self.sick + self.workers);
        let state = if self.jobs == 0 {
            "There are no workplaces yet.".to_string()
        } else if self.promised > self.workers {
            format!(
                "You asked for {} workers by hand but only {} are available: every building you set is scaled back, and the buildings left on auto get nothing.",
                self.promised, self.workers
            )
        } else if self.workers < self.jobs {
            format!(
                "{} jobs have nobody to do them. Food and wood workplaces are staffed first.",
                self.jobs - self.workers
            )
        } else if self.idle == 1 {
            "One worker has nothing to do: build more workplaces.".into()
        } else if self.idle > 0 {
            format!(
                "{} workers have nothing to do: build more workplaces.",
                self.idle
            )
        } else {
            "Every job is filled.".into()
        };
        format!(
            "Not working: {} children, {} elders, {} sick and {housekeeping} adults who keep house. {state}",
            self.children, self.elders, self.sick
        )
    }
}

/// The workplaces of one kind.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct Group {
    pub kind: u8,
    pub count: u32,
    pub staff: u32,
    pub max: u32,
    pub paused: u32,
    pub manual: u32,
}

/// One workplace (workview.ts `WorkRow`): `want` is -1 for automatic.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct WorkRow {
    pub idx: u32,
    pub kind: u8,
    pub tier: u8,
    pub max: i32,
    pub want: i32,
    pub staff: i32,
    pub scaled: bool,
    pub status: u8,
}

impl WorkRow {
    /// The workers it should have: all of them on auto, else what was asked for.
    pub(crate) fn wanted(&self) -> i32 {
        if self.want < 0 {
            self.max
        } else {
            self.want.min(self.max)
        }
    }

    /// Fewer hands than it could use (a paused one is on purpose, not short).
    pub(crate) fn understaffed(&self) -> bool {
        self.want != 0 && self.staff < self.wanted()
    }

    /// What it is doing, in a word (workview.ts `verdict`).
    pub(crate) fn verdict(&self, produces: bool) -> &'static str {
        if self.want == 0 {
            return "paused";
        }
        if self.staff == 0 {
            return "unstaffed";
        }
        if !produces {
            return "working";
        }
        match self.status {
            1 => "no input",
            2 => "no deposit",
            3 => "store full",
            7 => "dormant",
            8 => "stock reserved",
            9 => "guild not at work",
            4 => "idle",
            _ => "working",
        }
    }

    fn kept(&self, filter: u8, produces: bool) -> bool {
        match filter {
            1 => {
                self.understaffed()
                    || matches!(
                        self.verdict(produces),
                        "no input" | "store full" | "no deposit" | "unstaffed" | "stock reserved" | "guild not at work"
                    )
            }
            2 => self.understaffed(),
            3 => self.want == 0,
            4 => self.want >= 0,
            _ => true,
        }
    }
}

/// The work overview's filters and orders (workview.ts `FILTERS`, `SORTS`).
pub(crate) const WORK_FILTERS: [&str; 5] =
    ["All", "Problems", "Understaffed", "Paused", "Set by hand"];
pub(crate) const WORK_SORTS: [&str; 3] = ["By kind", "Most short", "Most workers"];

/// Every workplace from `staffing_flat` and `buildings_flat` (stride 10, tier at 1, status at 6).
pub(crate) fn work_rows(staffing: &[i32], buildings: &[f32]) -> Vec<WorkRow> {
    staffing
        .chunks_exact(5)
        .enumerate()
        .filter(|(_, row)| row[1] > 0)
        .map(|(i, row)| {
            let b = buildings.get(i * 10..i * 10 + 10);
            WorkRow {
                idx: i as u32,
                kind: row[0] as u8,
                tier: b.map_or(0, |b| b[1] as u8),
                max: row[1],
                want: row[2],
                staff: row[3].max(0),
                scaled: row[4] == 1,
                status: b.map_or(0, |b| b[6] as u8),
            }
        })
        .collect()
}

/// The rows kept by `filter`, grouped by kind and ordered by `sort` (workview.ts `group`); rows in
/// a group keep the order they were built in.
pub(crate) fn work_groups(
    rows: &[WorkRow],
    filter: u8,
    sort: u8,
    produces: impl Fn(u8) -> bool,
) -> Vec<(Group, Vec<WorkRow>)> {
    let mut groups: Vec<(Group, Vec<WorkRow>)> = Vec::new();
    for row in rows
        .iter()
        .filter(|row| row.kept(filter, produces(row.kind)))
    {
        let at = match groups.iter().position(|(group, _)| group.kind == row.kind) {
            Some(at) => at,
            None => {
                groups.push((
                    Group {
                        kind: row.kind,
                        ..Group::default()
                    },
                    Vec::new(),
                ));
                groups.len() - 1
            }
        };
        let (group, list) = &mut groups[at];
        group.count += 1;
        group.staff += row.staff as u32;
        group.max += row.max as u32;
        group.paused += u32::from(row.want == 0);
        group.manual += u32::from(row.want >= 0);
        list.push(*row);
    }
    let short =
        |list: &[WorkRow]| -> i32 { list.iter().map(|r| (r.wanted() - r.staff).max(0)).sum() };
    groups.sort_by(|(a, la), (b, lb)| match sort {
        1 => short(lb).cmp(&short(la)).then(a.kind.cmp(&b.kind)),
        2 => b.staff.cmp(&a.staff).then(a.kind.cmp(&b.kind)),
        _ => a.kind.cmp(&b.kind),
    });
    groups
}

/// What many buildings of one kind are doing, most of them first: "30 working · 9 store full".
pub(crate) fn doing(rows: &[WorkRow], produces: bool) -> String {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for verdict in rows.iter().map(|row| row.verdict(produces)) {
        match counts.iter_mut().find(|(said, _)| *said == verdict) {
            Some((_, count)) => *count += 1,
            None => counts.push((verdict, 1)),
        }
    }
    counts.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
    counts.iter().map(|(verdict, count)| format!("{count} {verdict}")).collect::<Vec<_>>().join(" · ")
}

/// What a kind of building made per day lately, from the core's ledger: (resource, per day),
/// most first. Empty until the ledger covers a little time.
pub(crate) fn kind_outputs(ledger: &[i32], kind: u8) -> Vec<(usize, i32)> {
    let Some(&covered) = ledger.first().filter(|&&covered| covered >= 30) else {
        return Vec::new();
    };
    let mut out: Vec<(usize, i32)> = ledger
        .get(3..)
        .unwrap_or_default()
        .chunks_exact(4)
        .filter(|line| line[0] == i32::from(kind) && line[2] > 0)
        .map(|line| {
            (
                line[1] as usize,
                (f64::from(line[2]) * game_core::DAY as f64 / f64::from(covered)).round() as i32,
            )
        })
        .collect();
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out
}

/// Labels of the ledger's categories that are not building kinds (`EXTRA_INFO` in flowrate.ts).
pub(crate) fn extra_label(key: &str) -> &str {
    match key {
        "villagers" => "Villagers eating",
        "soldiers" => "Soldiers eating",
        "winter" => "Winter firewood",
        "backup" => "Town hall reserve",
        "doves" => "Dovecotes",
        "tax" => "Taxes",
        "tithe" => "Church tithe",
        "toll" => "Toll posts",
        "port" => "Port trade",
        "harvest" => "Bountiful harvests",
        "merchants" => "Passing merchants",
        "orders" => "Your orders",
        "other" => "Raids, events and other",
        other => other,
    }
}

/// Where a resource came from and where it went over the ledger's span, per day: (category,
/// per day) most first, then the net change per day. A category below `kinds` is a building kind.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Flow {
    pub covered: i32,
    pub kinds: i32,
    pub sources: Vec<(i32, i32)>,
    pub sinks: Vec<(i32, i32)>,
    pub net: i32,
}

pub(crate) fn flow(ledger: &[i32], resource: usize) -> Flow {
    let (Some(&covered), Some(&kinds)) = (ledger.first(), ledger.get(1)) else {
        return Flow::default();
    };
    let per_day = |amount: i64| {
        if covered <= 0 {
            0
        } else {
            (amount as f64 * game_core::DAY as f64 / f64::from(covered)).round() as i32
        }
    };
    let mut out = Flow {
        covered,
        kinds,
        ..Flow::default()
    };
    let mut net = 0i64;
    for line in ledger.get(3..).unwrap_or_default().chunks_exact(4) {
        if line[1] as usize != resource {
            continue;
        }
        if line[2] > 0 {
            out.sources.push((line[0], per_day(i64::from(line[2]))));
        }
        if line[3] > 0 {
            out.sinks.push((line[0], per_day(i64::from(line[3]))));
        }
        net += i64::from(line[2]) - i64::from(line[3]);
    }
    out.sources.sort_by(|a, b| b.1.cmp(&a.1));
    out.sinks.sort_by(|a, b| b.1.cmp(&a.1));
    out.net = per_day(net);
    out
}

/// The name of a building at a tier, as the browser's `tierName` (data.ts `TIER_NAMES`).
pub(crate) fn tier_name(kind: u8, tier: u8) -> &'static str {
    const GENERIC: &[&str] = &["Rustic", "Timber", "Stone", "Fortified"];
    let names: &[&str] = match kind {
        0 => &["Hut", "Cottage", "Stone House", "Manor House"],
        1 => &["Small Farm", "Farmstead", "Grange", "Great Farm"],
        2 => &["Plank Wall", "Timber Wall", "Stone Wall", "Battlement"],
        3 => &["Wooden Lookout", "Timber Fort", "Stone Tower", "Bastion"],
        4 => &[
            "Woodcutter's Hut",
            "Logging Camp",
            "Lumber Yard",
            "Great Lumber Camp",
        ],
        5 => &["Pit Saw", "Sawmill", "Water Sawmill", "Great Sawmill"],
        6 => &["Stone Pit", "Quarry", "Deep Quarry", "Great Quarry"],
        7 => &["Clay Hole", "Clay Pit", "Deep Clay Pit", "Great Clay Works"],
        8 => &["Clamp Kiln", "Brick Kiln", "Brickworks", "Great Brickworks"],
        9 => &["Shallow Mine", "Iron Mine", "Deep Mine", "Great Mine"],
        10 => &[
            "Panning Camp",
            "Gold Mine",
            "Deep Gold Mine",
            "Great Gold Mine",
        ],
        11 => &[
            "Charcoal Clamp",
            "Charcoal Burner",
            "Charcoal Works",
            "Great Charcoal Works",
        ],
        12 => &["Bloomery", "Smelter", "Blast Furnace", "Great Foundry"],
        13 => &["Forge", "Smithy", "Blacksmith", "Master Smithy"],
        14 => &["Coin Press", "Mint", "Royal Mint", "Great Mint"],
        15 => &["Longhall", "Manor", "Keep", "Castle"],
        16 => &["Well", "Stone Well", "Fountain", "Great Fountain"],
        17 => &["Chapel", "Church", "Abbey", "Cathedral"],
        18 => &[
            "Hunting Cabin",
            "Hunter's Lodge",
            "Forester's Hall",
            "Hunting Manor",
        ],
        19 => &["Drill Yard", "Garrison", "Barracks", "Fortress"],
        20 => &[
            "Carpenter's Shed",
            "Builders' Yard",
            "Masons' Lodge",
            "Guild Hall",
        ],
        21 => &["Spiked Logs"],
        22 => &[
            "Wooden Gate",
            "Timber Gate",
            "Stone Gatehouse",
            "Fortified Gatehouse",
        ],
        23 => &["Drawbridge"],
        24 => &["Moat"],
        25 => &[
            "Storehouse",
            "Warehouse",
            "Stone Warehouse",
            "Great Warehouse",
        ],
        26 => &["Motte Tower", "Stone Keep", "Great Keep", "Citadel"],
        27 => &["Moot Hall", "Courthouse", "Assize Hall", "Royal Court"],
        28 => &[
            "Market Stalls",
            "Market Square",
            "Market Hall",
            "Grand Market",
        ],
        29 => &["Mill Wheel", "Watermill", "Stone Mill", "Great Mill"],
        30 => &[
            "Kitchen Garden",
            "Herb Garden",
            "Walled Garden",
            "Pleasure Garden",
        ],
        31 => &["Green", "Park", "Gardens", "Royal Park"],
        32 => &["River"],
        33 => &["Raised Ground"],
        34 => &["Lowered Ground"],
        35 => &["Landing Stage", "Harbour", "Port", "Great Port"],
        36 => &["Toll Post", "Toll House", "Toll Gate", "Customs House"],
        37 => &[
            "Dirt Track",
            "Gravel Road",
            "Cobbled Road",
            "Flagstone Road",
        ],
        38 => &[
            "Footbridge",
            "Timber Bridge",
            "Stone Bridge",
            "Great Bridge",
        ],
        39 => &["Infirmary", "Hospice", "Hospital", "Great Hospital"],
        40 => &["Burial Ground", "Graveyard", "Cemetery", "Great Necropolis"],
        41 => &[
            "Fishing Hut",
            "Fisher's Cottage",
            "Fishing Wharf",
            "Fishery",
        ],
        42 => &["Smokehouse", "Smokery", "Great Smokery", "Fish Hall"],
        43 => &["Bakery", "Bakehouse", "Great Bakehouse", "Royal Bakery"],
        44 => &["Plaza"],
        45 => &["Sheepfold", "Grazing Yard", "Cattle Pasture"],
        46 => &["Pigsty", "Pig Farm", "Piggery"],
        47 => &["Stable"],
        48 => &[
            "Forester",
            "Forester's Lodge",
            "Woodwarden's Hall",
            "Royal Forestry",
        ],
        49 => &[
            "Embassy",
            "Great Embassy",
            "Royal Embassy",
            "Imperial Embassy",
        ],
        50 => &[
            "Fire Station",
            "Fire Brigade",
            "Fire Hall",
            "Royal Fire Guard",
        ],
        51 => &["Scriptorium", "Library", "Great Library", "University"],
        53 => &["Lock-up", "Jail", "Prison", "Dungeon"],
        54 => &["Weaver", "Weavers' House", "Weaving Hall", "Weavers' Guild"],
        55 => &["Cloth Hall", "Cloth Hall with Tower", "Belfry", "Belfry of the Golden Dragon"],
        _ => GENERIC,
    };
    names
        .get(usize::from(tier))
        .or(names.last())
        .copied()
        .unwrap_or("Building")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autumn_warns_of_winter_twice() {
        let mut numbers = [0; 21];
        (numbers[0], numbers[2], numbers[3], numbers[8]) = (25, 12, 45, 10);
        let first = winter_warning(&numbers, 2, 1).unwrap();
        assert!(first.0.contains("in 10 days") && first.0.contains("12 firewood") && first.1);
        let last = winter_warning(&numbers, 2, 10).unwrap();
        assert!(last.0.contains("Firewood for 4.5 days: not enough") && last.1);
        numbers[3] = 200;
        let ready = winter_warning(&numbers, 2, 10).unwrap();
        assert_eq!(ready, ("Winter starts tomorrow. Firewood for 20 days.".into(), false));
        assert_eq!(winter_warning(&numbers, 2, 5), None);
        assert_eq!(winter_warning(&numbers, 1, 1), None);
    }

    #[test]
    fn many_workplaces_are_told_together() {
        let farm = WorkRow { want: -1, staff: 2, max: 2, ..WorkRow::default() };
        let rows = [farm, WorkRow { status: 3, ..farm }, farm, WorkRow { want: 0, ..farm }, farm, WorkRow { status: 3, ..farm }];
        assert_eq!(doing(&rows, true), "3 working · 2 store full · 1 paused");
        assert_eq!(doing(&[], true), "");
    }

    #[test]
    fn steward_names_stores_and_risks_in_order() {
        assert_eq!(
            stores_line(&[0, 263, 160, 1]),
            "263 meals in stores · 160 firewood · 1 ruin"
        );
        assert_eq!(
            stores_line(&[0, 2, 3, 0]),
            "2 meals in stores · 3 firewood · 0 ruins"
        );
        assert_eq!(
            risks(0b10100),
            vec![
                "A fire needs your attention.",
                "The larder is low. Check your food supply and workers."
            ]
        );
    }

    #[test]
    fn winter_sheet_warns_when_the_wood_will_not_last() {
        let mut numbers = vec![0; 21];
        numbers[0] = 25;
        numbers[2] = 12;
        numbers[3] = 40; // 4 days of wood
        numbers[5] = 1;
        numbers[8] = 7;
        numbers[13] = 48;
        numbers[20] = 4;
        let lines = winter_lines(&numbers, 8, 1, ("Food".into(), false), (0, 0));
        assert_eq!(lines[0].title, "Farms make 25% of the usual grain");
        let wood = &lines[3];
        assert_eq!(wood.title, "Firewood left: 4.0 days");
        assert_eq!(wood.tone, Tone::Bad);
        assert!(wood.text.starts_with("48 in store, winter is 7 days away"));
        assert_eq!(lines.len(), 6);
        assert_eq!(
            winter_lines(&numbers, 8, 1, ("Food".into(), false), (10, 0)).len(),
            7
        );
    }

    #[test]
    fn workplaces_group_by_kind_and_skip_homes() {
        let staffing = [4, 2, -1, 2, 0, 1, 0, -1, 0, 0, 4, 2, 0, 0, 0, 2, 3, 2, 1, 1];
        let rows = work_rows(&staffing, &[]);
        let groups: Vec<Group> = work_groups(&rows, 0, 0, |_| true)
            .into_iter()
            .map(|(g, _)| g)
            .collect();
        assert_eq!(groups.len(), 2);
        assert_eq!(
            groups[0],
            Group {
                kind: 2,
                count: 1,
                staff: 1,
                max: 3,
                paused: 0,
                manual: 1
            }
        );
        assert_eq!(
            (groups[1].count, groups[1].staff, groups[1].paused),
            (2, 2, 1)
        );
        // the paused one alone under "Paused"; by most workers the smiths' kind (4) comes first
        let paused = work_groups(&rows, 3, 0, |_| true);
        assert_eq!((paused.len(), paused[0].1[0].idx), (1, 2));
        assert_eq!(work_groups(&rows, 0, 2, |_| true)[0].0.kind, 4);
        // "Problems": understaffed or unstaffed, not the paused one
        let problems = work_groups(&rows, 1, 0, |_| true);
        assert!(problems.iter().flat_map(|(_, r)| r).all(|r| r.want != 0));
        let totals = Totals::parse(&[10, 5, 2, 1, 1, 8, 5, 0, 62, 0]);
        assert!(totals.note().ends_with(
            "3 jobs have nobody to do them. Food and wood workplaces are staffed first."
        ));
        assert_eq!(
            kind_outputs(&[120, 50, 0, 4, 0, 10, 0, 3, 0, 5, 0], 4),
            vec![(0, 20)]
        );
    }
}
