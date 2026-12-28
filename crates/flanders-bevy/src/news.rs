#![allow(deprecated)] // Interaction gives the notices their hit areas.
//! What happens in the village, said in words: the texts of the core's events (the
//! browser's `EVENT_TEXT` in data.ts, `crownEventText`, `manorEventText` in manor.ts),
//! shown as short-lived notices and kept in the village chronicle (C).

use std::collections::VecDeque;

use bevy::prelude::*;
use serde::Deserialize;

use crate::{
    construction::{CoversWorld, bell},
    ui_fonts::UiFonts,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Good,
    Bad,
    Info,
}

const RESOURCES: [&str; game_core::GOODS] = [
    "wood",
    "planks",
    "stone",
    "clay",
    "bricks",
    "iron ore",
    "iron",
    "gold ore",
    "gold",
    "charcoal",
    "grain",
    "tools",
    "fish",
    "smoked fish",
    "bread",
    "meat",
    "smoked meat",
    "wool",
    "cloth",
];

const HEROES: [&str; 12] = [
    "Sir Aldric",
    "Dame Isolde",
    "Lord Godfrey",
    "Lady Maud",
    "Sir Baldwin",
    "Dame Hawise",
    "Lord Roland",
    "Lady Eleanor",
    "Sir Hugh",
    "Dame Alys",
    "Lord Edmund",
    "Lady Cecily",
];

const CROWN_REFUSALS: [&str; 10] = [
    "",
    "the Crown deals with you no more (its opinion is -50 or worse)",
    "you are at war with the Crown",
    "your tribute is more than ten days overdue",
    "the Crown does not want that good today",
    "it is over the Crown's quota for today",
    "the price asked was too high",
    "nothing was owed",
    "the goods were not worth the licence",
    "you hold the licence already",
];

const RING_NAMES: [&str; 7] = [
    "the outer bridge wall",
    "the inner bridge wall",
    "the bridge-head fort",
    "the outer wall",
    "the inner wall",
    "the castle",
    "the keep",
];

#[derive(Deserialize)]
struct Decisions {
    choices: Vec<NamedChoice>,
    foci: Vec<NamedFocus>,
}

#[derive(Deserialize)]
struct NamedChoice {
    title: String,
    options: Vec<String>,
}

#[derive(Deserialize)]
struct NamedFocus {
    name: String,
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
struct Boss {
    name: String,
    names: Vec<String>,
    gold: i64,
    iron: i64,
}

/// The names the texts need: decisions, units and bosses, from the same data as the browser.
pub struct Texts {
    decisions: Decisions,
    units: Vec<Named>,
    bosses: Vec<Boss>,
}

impl Texts {
    pub fn load() -> Self {
        Self {
            decisions: serde_json::from_str(include_str!(
                "../texts/village-decisions.json"
            ))
            .expect("valid shared village decisions"),
            units: serde_json::from_str(&game_core::units()).expect("valid unit catalogue"),
            bosses: serde_json::from_str(&game_core::bosses()).expect("valid boss catalogue"),
        }
    }

    fn boss_title(&self, kind: i64, name: i64) -> String {
        let Some(boss) = usize::try_from(kind - 1)
            .ok()
            .and_then(|k| self.bosses.get(k))
        else {
            return "A boss".into();
        };
        let count = boss.names.len().max(1) as i64;
        let pick = name.rem_euclid(count) as usize;
        format!(
            "{}, the {}",
            boss.names.get(pick).map_or("Someone", String::as_str),
            boss.name
        )
    }

    /// The boss part of a battle report: kind, name, fell, in his lair (bosses.ts `reportBoss`).
    fn report_boss(report: &[i32]) -> Option<(i64, i64, bool, bool)> {
        let at = report.len().checked_sub(6).filter(|_| report.len() >= 20)?;
        (report[at] >= 1).then(|| {
            (
                report[at].into(),
                report[at + 1].into(),
                report[at + 2] > 0,
                report[at + 3] > 0,
            )
        })
    }

    /// How a battle at home ended: the lines, and whether each is also announced
    /// (main.ts `onLocalReport`).
    fn battle(&self, report: &[i32]) -> Vec<(String, Tone, bool)> {
        use Tone::*;
        let &[_, won, tag, _, dead, lost, ..] = report else {
            return Vec::new();
        };
        let won = won != 0;
        let mut lines = Vec::new();
        if let Some((kind, name, fell, lair)) = Self::report_boss(report) {
            let title = self.boss_title(kind, name);
            let prize = usize::try_from(kind - 1)
                .ok()
                .and_then(|k| self.bosses.get(k))
                .map_or(String::new(), |b| format!(" +{} gold, +{} iron.", b.gold, b.iron));
            let text = match (fell, lair) {
                (true, true) => format!("{title}, is dead and his lair is cleared!{prize}"),
                (true, false) => format!("{title}, has fallen!{prize}"),
                (false, true) => format!("{title}, held his lair: your army was beaten back."),
                (false, false) if won => {
                    format!("The raiders were beaten back, but {title}, still lives.")
                }
                (false, false) => format!("{title}, ravaged the village."),
            };
            let good = fell || (won && !lair);
            lines.push((text, if good { Good } else { Bad }, true));
            if lair {
                return lines;
            }
        }
        let who = if tag == 0 { "The bandits" } else { "The invaders" };
        lines.push(if won {
            let text = match dead {
                ..=0 => format!("{who} were driven off, and none of yours fell."),
                1 => format!("{who} were driven off. One defender fell."),
                _ => format!("{who} were driven off. {dead} defenders fell."),
            };
            (text, Good, false)
        } else {
            let text = match lost {
                ..=0 => format!("{who} plundered the village, but every building still stands."),
                1 => format!("{who} plundered the village. One building was lost."),
                _ => format!("{who} plundered the village. {lost} buildings were lost."),
            };
            (text, Bad, false)
        });
        if tag != 0 && !won {
            lines.push(("Your village was sacked!".into(), Bad, true));
        }
        lines
    }

    /// The text and tone of one core event `[kind, a, b, _]`.
    pub fn event(&self, kind: i64, a: i64, b: i64) -> (String, Tone) {
        use Tone::*;
        let res = |r: i64| {
            usize::try_from(r)
                .ok()
                .and_then(|r| RESOURCES.get(r))
                .copied()
                .unwrap_or("goods")
        };
        let s = |n: i64| if n == 1 { "" } else { "s" };
        match kind {
            0 => (format!("A bountiful harvest! +{a} grain."), Good),
            1 if a == 1 => ("Plague breaks out! One villager falls ill.".into(), Bad),
            1 => (format!("Plague breaks out! {a} villagers fall ill."), Bad),
            2 => (
                match b {
                    ..=0 => format!("The raiders pillaged the village: {a} gold stolen."),
                    1 => format!("The raiders pillaged the village: {a} gold stolen, one defender fell."),
                    _ => format!("The raiders pillaged the village: {a} gold stolen, {b} defenders fell."),
                },
                Bad,
            ),
            3 => ("The attackers were beaten back!".into(), Good),
            27 => (
                if b == 1 {
                    format!("The Warlord's raiders took {a} coins and left.")
                } else {
                    format!("The bandits took {a} coins and left.")
                },
                Info,
            ),
            28 => (
                if a == 1 {
                    if b != 0 {
                        "The gate held against the raid.".into()
                    } else {
                        "The raiders breached the gate.".into()
                    }
                } else if b != 0 {
                    format!(
                        "The supply caravan escaped.{}",
                        if b > 1 { format!(" +{} grain.", b - 1) } else { String::new() }
                    )
                } else {
                    "The raiders seized the supply caravan.".into()
                },
                if b != 0 { Good } else { Bad },
            ),
            4 => (format!("A merchant caravan pays {a} gold for passage."), Good),
            5 => ("Famine! A villager starves.".into(), Bad),
            6 => ("The plague has passed.".into(), Good),
            7 => (
                if a != 0 {
                    if b != 0 {
                        "An army marches on your village!".into()
                    } else if a == 1 {
                        "Bandits attack! One raider approaches.".into()
                    } else {
                        format!("Bandits attack! {a} raiders approach.")
                    }
                } else {
                    "A battle begins.".into()
                },
                Bad,
            ),
            8 => ("Fire! A building has caught alight.".into(), Bad),
            9 => ("A building has been destroyed.".into(), Bad),
            11 => (
                "Villagers put out the fire with water from the well.".into(),
                Good,
            ),
            13 => ("The builders finished repairing a building.".into(), Good),
            14 => ("The builders raised a ruined building again.".into(), Good),
            16 => (
                "A bitter winter without firewood: someone froze to death.".into(),
                Bad,
            ),
            18 => (
                format!(
                    "{}: the village waits for your word.",
                    self.choice(a).map_or("A decision", |c| c.title.as_str())
                ),
                Info,
            ),
            19 if a == 4 => (
                if b != 0 {
                    format!(
                        "The village turns to {} for eight days.",
                        self.decisions
                            .foci
                            .get(b as usize)
                            .map_or("a new focus".into(), |f| f.name.to_lowercase())
                    )
                } else {
                    "You turned down every focus the reeve proposed.".into()
                },
                Info,
            ),
            19 => (
                format!(
                    "You decided: {}",
                    self.choice(a)
                        .and_then(|c| c.options.get(b as usize))
                        // (what comes along says between brackets what it costs)
                        .map_or("", |option| if a < 11 { option } else { option.split(" (").next().unwrap_or_default() })
                ),
                Info,
            ),
            30 => match a {
                1 => (
                    "An unhappy family packs up and leaves the village.".into(),
                    Bad,
                ),
                2 => (
                    if b == 1 {
                        "The pay chest is empty: a soldier deserts.".into()
                    } else {
                        format!("The pay chest is empty: {b} soldiers desert.")
                    },
                    Bad,
                ),
                3 => (
                    format!(
                        "The Crown grants you a title: you are now {}. Grant a charter at the town hall.",
                        match b {
                            1 => "a Baron",
                            2 => "a Count",
                            _ => "a Duke",
                        }
                    ),
                    Good,
                ),
                _ => ("The village's focus has run its course.".into(), Info),
            },
            31 => crown(a, b, res),
            35 => happened(a, b),
            32 => manor(a, b),
            33 => (format!("The builders finished work on the {}.", crate::village_report::tier_name(a as u8, 0)), Good),
            22 => (
                format!("Bodies lie unburied and sickness spreads: {a} dead have no grave."),
                Bad,
            ),
            23 => (
                format!("The church held a service. The tithe brought {a} gold."),
                Good,
            ),
            24 => match a {
                1 => (
                    "War is declared: treaties and marriage with them are ended.".into(),
                    Bad,
                ),
                2 => ("A royal marriage joins two houses.".into(), Good),
                3 => ("A gift was received and will be remembered.".into(), Good),
                4 => (
                    if b != 0 {
                        format!(
                            "Your defiance was delivered. They had done you no wrong: your honour falls by {b}."
                        )
                    } else {
                        "Your defiance was delivered. They had wronged you: it costs no honour."
                            .into()
                    },
                    Info,
                ),
                5 => (
                    format!(
                        "War without defiance: your honour falls by {b}, and others will think less of you."
                    ),
                    Bad,
                ),
                6 => (
                    "A neighbour has defied you: treaties and marriage with them are ended."
                        .into(),
                    Bad,
                ),
                7 => (
                    if b != 0 {
                        "A neighbour has declared war on you without defiance!".into()
                    } else {
                        "A neighbour who defied you has declared war.".into()
                    },
                    Bad,
                ),
                _ => ("A foreign envoy was received with gifts.".into(), Info),
            },
            21 => {
                let hero = HEROES[a.rem_euclid(12) as usize];
                if b == -1 {
                    (
                        format!("{hero} has fallen. You may take another lord into your service."),
                        Bad,
                    )
                } else if b > 0 {
                    (format!("{hero} has grown into a level {b} commander."), Good)
                } else {
                    (format!("{hero} takes command of your defence."), Good)
                }
            }
            17 => (
                format!("Robbers waylaid a caravan: {a} {} lost.", res(b)),
                Bad,
            ),
            15 => {
                if a >= 0 {
                    (
                        format!("Merchants at your port bought {} for {a} gold.", res(b)),
                        Good,
                    )
                } else {
                    (format!("Merchants sold you grain for {} gold.", -a), Info)
                }
            }
            10 => (
                format!(
                    "A new {} finished training.",
                    usize::try_from(a)
                        .ok()
                        .and_then(|u| self.units.get(u))
                        .map_or("soldier", |u| u.name.as_str())
                ),
                Good,
            ),
            25 => {
                let title = self.boss_title(a >> 4, a & 15);
                if b == 2 {
                    (
                        format!(
                            "{title}, has pitched a plague camp outside the village and the sickness will not die down. Send a fast raid to kill him."
                        ),
                        Bad,
                    )
                } else {
                    (format!("{title}, has fallen!"), Good)
                }
            }
            26 => ("Your army goes into a lair.".into(), Info),
            29 => match a {
                1 => (
                    "Outlaws have moved back into a bandit camp you cleared. It is stronger now."
                        .into(),
                    Bad,
                ),
                2 => (
                    "Outlaws have sacked an abbey. The monks can take no tithe and send no herbs for a while."
                        .into(),
                    Bad,
                ),
                3 => (
                    "Outlaws attacked your mineshaft: half its garrison fell.".into(),
                    Bad,
                ),
                4 => (
                    "Outlaws took your mineshaft: its garrison is dead.".into(),
                    Bad,
                ),
                _ => (
                    format!(
                        "The monks heal your sick{} for your tithe.",
                        if b > 0 { format!(" ({b})") } else { String::new() }
                    ),
                    Good,
                ),
            },
            _ => {
                let _ = s;
                ("Something happened.".into(), Info)
            }
        }
    }

    fn choice(&self, index: i64) -> Option<&NamedChoice> {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.decisions.choices.get(i))
    }
}

/// What came of something that came along (`game_core::happenings`).
fn happened(a: i64, b: i64) -> (String, Tone) {
    use Tone::*;
    use game_core::happenings as hap;
    match a as i32 {
        hap::HAP_RELIC_TRUE => ("The priest kneels: the relic is real. People come from far to see it.".into(), Good),
        hap::HAP_RELIC_FALSE => ("The relic is a chicken bone. The whole village laughs, and the seller is gone.".into(), Bad),
        hap::HAP_SHIP_BACK => (format!("The ship is back from England. Your share is {b} coins."), Good),
        hap::HAP_SHIP_LOST => (format!("The ship went down in a storm, and your {b} coins with it."), Bad),
        hap::HAP_THIEF_AGAIN => (format!("The thief you pardoned came back and left with {b} grain."), Bad),
        hap::HAP_TOURNEY => (format!("The heralds ride out: a tournament! {b} of your knights take part."), Good),
        hap::HAP_TOURNEY_OURS => (format!("One of your own knights wins the tournament! The guests leave {b} coins behind."), Good),
        hap::HAP_TOURNEY_GUEST => {
            let who = crate::tourney::GUESTS.get((b & 0xff) as usize).map_or("A guest", |(name, _)| *name);
            (format!("{who} wins the tournament. The guests leave {} coins behind.", b >> 8), Info)
        }
        hap::HAP_TOURNEY_BROKEN => ("Raiders! The tournament is broken off.".into(), Bad),
        _ => ("Something happened in the village.".into(), Info),
    }
}

fn crown(a: i64, b: i64, res: impl Fn(i64) -> &'static str) -> (String, Tone) {
    use Tone::*;
    let goods = |v: i64| res(v & 31);
    let n = |v: i64| v >> 5;
    let s = |n: i64| if n == 1 { "" } else { "s" };
    match a {
        1 => (
            "The Crown asks for its tribute this season. Send carts east before it falls due."
                .into(),
            Info,
        ),
        2 => (
            format!("The Crown received {} {} of your tribute.", n(b), goods(b)),
            Good,
        ),
        3 => {
            if b != 0 {
                (
                    "Your tribute is paid in full and on time. The king is pleased.".into(),
                    Good,
                )
            } else {
                (
                    "Your tribute is paid at last. The king forgives slowly.".into(),
                    Info,
                )
            }
        }
        4 => (
            format!(
                "Your tribute is {b} day{} overdue: the Crown's favour falls more each day.",
                s(b)
            ),
            Bad,
        ),
        5 => (
            format!(
                "The Crown sent your cart of {} back: {}.",
                goods(b),
                usize::try_from(n(b))
                    .ok()
                    .and_then(|i| CROWN_REFUSALS.get(i))
                    .copied()
                    .unwrap_or("refused")
            ),
            Bad,
        ),
        6 => (
            format!(
                "The Crown took your goods: {} {} are on the way back to you.",
                n(b),
                goods(b)
            ),
            Good,
        ),
        7 => (
            format!("A cart came back from the Crown with {} {}.", n(b), goods(b)),
            Good,
        ),
        8 => (
            format!(
                "{b} soldier{} came home from the king's campaign, with plunder and experience.",
                s(b)
            ),
            Good,
        ),
        9 => (
            match b {
                1 => "With your new title the Crown grants you a licence to crenellate.",
                2 => "The Crown accepts your goods for a licence to crenellate.",
                _ => {
                    "You bought the licence to crenellate: stone walls, towers and a keep are lawful."
                }
            }
            .into(),
            Good,
        ),
        10 => (
            "The Crown sends a warning: refuse it again while it thinks this ill of you and it will act."
                .into(),
            Bad,
        ),
        11 => ("Your gift reached the Crown.".into(), Good),
        12 => (
            "The Crown has heard of stone walls built without its licence: its suspicion grows every day they stand. Buy a licence at the town hall."
                .into(),
            Bad,
        ),
        13 => (
            format!(
                "Your renown is enough for {}, but the Crown does not think well enough of you yet (it wants 20).",
                match b {
                    1 => "a barony",
                    2 => "a county",
                    _ => "a duchy",
                }
            ),
            Info,
        ),
        14 => (
            format!(
                "The Crown has lost patience: a punitive army of {b} men marches on your village from the royal city. Pay what is owed and a fine before it arrives to turn it back."
            ),
            Bad,
        ),
        15 => (
            "The royal punitive army has reached your village and attacks!".into(),
            Bad,
        ),
        16 => (
            format!(
                "You paid the Crown its due and a fine ({b} coin): the punitive army turns back."
            ),
            Good,
        ),
        17 => (
            if b != 0 {
                "Your army goes against the royal city. You defied the king first: this is war, not felony."
            } else {
                "Your army goes against the royal city without a defiance: a felony. Your honour suffers and the king will not forget."
            }
            .into(),
            Bad,
        ),
        18 => (
            "Your siege of the royal city has failed. The king is furious: his punitive army marches on you."
                .into(),
            Bad,
        ),
        19 => (
            format!(
                "The king pays a ransom of {b} coin and more for his freedom. The Crown is restored and asks nothing of you for a year."
            ),
            Good,
        ),
        20 => (
            "You have taken the crown! Your village rules the realm, and the royal city pays you its income."
                .into(),
            Good,
        ),
        21 => (
            format!("The royal city pays its king {b} coin and its goods."),
            Good,
        ),
        22 => (
            format!(
                "The punitive army plundered {b} coin and goods for the Crown and marches home."
            ),
            Bad,
        ),
        23 => (
            if b >= 7 {
                "The keep has fallen: the king is your prisoner!".into()
            } else {
                format!(
                    "A ring of the royal city has fallen. Next: {}.",
                    usize::try_from(b)
                        .ok()
                        .and_then(|i| RING_NAMES.get(i))
                        .copied()
                        .unwrap_or("the keep")
                )
            },
            Good,
        ),
        _ => ("News from the Crown.".into(), Info),
    }
}

fn manor(a: i64, b: i64) -> (String, Tone) {
    use Tone::*;
    let s = |n: i64| if n == 1 { "" } else { "s" };
    let was = |n: i64| if n == 1 { "was" } else { "were" };
    match a {
        1 => (
            if b != 0 {
                "The custom of the manor is fixed: what the villeins owe today is what they will always owe. Raising it now breeds grievances."
            } else {
                "The custom of the manor is fixed: no dues and no demesne. Anything you levy from now on is above custom and breeds grievances."
            }
            .into(),
            Info,
        ),
        2 => (
            "A villein ran away from the manor to seek freedom in a chartered town.".into(),
            Bad,
        ),
        3 => (
            format!("The manor court sat: {b} coin in fines, and a grievance was settled."),
            Good,
        ),
        4 => (
            format!(
                "{b} villein{} bought {} freedom at the manor court.",
                s(b),
                if b == 1 { "his" } else { "their" }
            ),
            Good,
        ),
        5 => (
            format!(
                "The villeins grumble: {b} grievance{} against you. Grievances fade slowly; the manor court settles one a week.",
                s(b)
            ),
            Bad,
        ),
        6 => (
            if b != 0 {
                "The boon-work is called: the villeins bring in the harvest for three days, twice as fast."
            } else {
                "The boon-work is over."
            }
            .into(),
            Info,
        ),
        7 => (
            "The plague has thinned the village and labour is scarce. The villeins ask for their services to be commuted to rent, the free tenants for higher wages."
                .into(),
            Info,
        ),
        8 => (
            "You commuted the villeins' week-work to rent and granted the free tenants their wages. The people praise a good lord."
                .into(),
            Good,
        ),
        9 => (
            "A Statute of Labourers: wages are held down and services enforced. The villeins seethe."
                .into(),
            Bad,
        ),
        10 => (
            format!(
                "Peasants' revolt! {b} rebels have taken up pitchforks and scythes inside the village, with demands."
            ),
            Bad,
        ),
        11 => (
            "You met the rebels' demands: they lay down their arms and go home. Nobody was hurt."
                .into(),
            Good,
        ),
        12 => (
            if b != 0 {
                format!(
                    "The revolt is crushed: {b} rebel{} fell. Fear quiets half the grievances, for now.",
                    s(b)
                )
            } else {
                "The revolt is crushed. Fear quiets half the grievances, for now.".into()
            },
            Bad,
        ),
        13 => (
            "The rebels plundered the stores before they scattered.".into(),
            Bad,
        ),
        14 => (
            format!(
                "{b} runaway villein{} from another manor came to your chartered town and settled as free folk.",
                s(b)
            ),
            Good,
        ),
        15 => (
            format!(
                "{b} runaway villein{} {} sent back to your manor.",
                s(b),
                was(b)
            ),
            Good,
        ),
        16 => (
            format!("You sent {b} runaway villein{} back to their lord.", s(b)),
            Info,
        ),
        17 => (
            format!(
                "You kept {} runaway villein{} another lord demanded back. He will not forget it.",
                if b != 0 { b.to_string() } else { "the".into() },
                s(b)
            ),
            Info,
        ),
        18 => (
            "You lowered the villeins' burden below the custom of the manor: they call you a good lord."
                .into(),
            Good,
        ),
        19 => (
            "You ignored the labourers' petition. They grumble.".into(),
            Bad,
        ),
        _ => ("News from the manor.".into(), Info),
    }
}

/// One line of the chronicle.
#[derive(Clone)]
pub struct Entry {
    pub text: String,
    pub tone: Tone,
    pub day: u64,
}

/// Notices waiting to be shown and the village chronicle.
#[derive(Resource)]
pub struct News {
    texts: Texts,
    pub chronicle: VecDeque<Entry>,
    fresh: Vec<Entry>,
    revision: u64,
    /// How many lines of the chronicle were announced.
    told: u64,
    /// How many of those were bad news that the player did not cause a moment ago.
    grave: u64,
    cues: Vec<Tone>,
    /// The last battle report that was told (-1: none yet); not known before the first look.
    battle: Option<i32>,
}

const CHRONICLE_LENGTH: usize = 120;

impl Default for News {
    fn default() -> Self {
        Self {
            texts: Texts::load(),
            chronicle: VecDeque::new(),
            fresh: Vec::new(),
            revision: 0,
            told: 0,
            grave: 0,
            cues: Vec::new(),
            battle: None,
        }
    }
}

impl News {
    /// Records the core's event queue (`take_events`: kind, a, b, tick per event).
    pub fn record_events(&mut self, events: &[i32], announce: bool) {
        for event in events.chunks_exact(4) {
            let (text, tone) = self
                .texts
                .event(event[0].into(), event[1].into(), event[2].into());
            self.grave += u64::from(announce && tone == Tone::Bad);
            self.push(text, tone, event[3].max(0) as u64, announce);
        }
    }

    /// Tells how a battle ended, once. The report a village was loaded with is an old one, and
    /// raiders who were paid off won nothing and lost nothing.
    pub fn record_battle(&mut self, report: &[i32], bought: bool, tick: u64) {
        let number = report.first().copied().unwrap_or(-1);
        let new = self.battle.is_some_and(|told| number > told);
        self.battle = Some(number);
        if new && !bought {
            for (text, tone, announce) in self.texts.battle(report) {
                self.grave += u64::from(announce && tone == Tone::Bad);
                self.push(text, tone, tick, announce);
            }
        }
    }

    /// An empty chronicle, for another village.
    pub(crate) fn begin_again(&mut self) {
        self.chronicle.clear();
        self.fresh.clear();
        self.cues.clear();
        (self.told, self.grave, self.battle) = (0, 0, None);
        self.revision += 1;
    }

    /// Grows each time a line is added to the chronicle.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// How much has been told so far: the bell has a dot while some of it is unread.
    pub fn told(&self) -> u64 {
        self.told
    }

    /// How much bad news has come so far: what the bell counts.
    pub fn grave(&self) -> u64 {
        self.grave
    }

    /// The tones of the notices announced since the last call, for the sounds that go with them.
    pub fn take_cues(&mut self) -> Vec<Tone> {
        std::mem::take(&mut self.cues)
    }

    /// Adds a line said by the session (rivals, trade, the Crown). Only the answer to something the
    /// player just did is also shown on a slip; what merely happens waits behind the bell.
    pub fn say(&mut self, text: impl Into<String>, tone: Tone, tick: u64, answer: bool) {
        self.push(text.into(), tone, tick, true);
        if answer {
            self.fresh.extend(self.chronicle.front().cloned());
        } else {
            self.grave += u64::from(tone == Tone::Bad);
        }
    }

    /// Adds a line about the villagers, for behind the bell. A quiet one is only written in the chronicle.
    pub(crate) fn tell(&mut self, text: String, tone: Tone, tick: u64, quiet: bool) {
        self.grave += u64::from(tone == Tone::Bad && !quiet);
        self.push(text, tone, tick, !quiet);
    }

    /// Shows a passing notice without writing it in the chronicle (the answer to a toggle).
    pub fn notice(&mut self, text: impl Into<String>, tone: Tone) {
        self.fresh.push(Entry {
            text: text.into(),
            tone,
            day: 0,
        });
        self.revision += 1;
    }

    fn push(&mut self, text: String, tone: Tone, tick: u64, announce: bool) {
        let entry = Entry {
            text,
            tone,
            day: tick / game_core::DAY + 1,
        };
        if announce {
            self.cues.push(entry.tone);
            self.told += 1;
        }
        self.chronicle.push_front(entry);
        self.chronicle.truncate(CHRONICLE_LENGTH);
        self.revision += 1;
    }
}

pub struct NewsPlugin;

impl Plugin for NewsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<News>()
            .add_systems(Startup, layout)
            .add_systems(Update, (show_notices, fade_notices).chain());
    }
}

#[derive(Component)]
pub(crate) struct NoticeStack;

#[derive(Component)]
struct Notice {
    timer: Timer,
    text: String,
    times: u32,
}

const PAPER: Color = Color::srgb_u8(239, 228, 200);
const EDGE: Color = Color::srgb_u8(180, 152, 102);
const INK: Color = Color::srgb_u8(56, 40, 26);
/// Bad news is written in red, as a scribe would.
const RED_INK: Color = Color::srgb_u8(146, 44, 34);
/// More than this at once is only counted on the bell.
const MAX_NOTICES: usize = 2;
/// The most letters of a notice; the bell has the rest.
const SHORT: usize = 74;

/// The width of the column in which the notices come.
pub(crate) const COLUMN: f32 = 290.0;

fn layout(mut commands: Commands) {
    commands.spawn((
        NoticeStack,
        Node {
            position_type: PositionType::Absolute,
            // `raid_alert::make_room` keeps it beside the ledger, clear of the other panels.
            top: Val::Px(108.0),
            right: Val::Px(14.0),
            width: Val::Px(COLUMN),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            row_gap: Val::Px(5.0),
            ..default()
        },
        GlobalZIndex(11),
    ));
}

fn show_notices(
    mut commands: Commands,
    mut news: ResMut<News>,
    fonts: Res<UiFonts>,
    bell: Res<bell::Bell>,
    stack: Single<Entity, With<NoticeStack>>,
    mut notices: Query<(Entity, &mut Notice, &Children)>,
    mut words: Query<&mut Text>,
) {
    if news.fresh.is_empty() {
        return;
    }
    let mut fresh: Vec<(Entry, u32)> = Vec::new();
    for entry in std::mem::take(&mut news.fresh) {
        // (what is in the chronicle can be read on the open sheet)
        if bell.is_open() && entry.day > 0 || entry.text.starts_with(crate::achievements::TOLD) {
            continue;
        }
        // What is on the screen already, or comes several times at once, is counted instead of repeated.
        if let Some((_, times)) = fresh.iter_mut().find(|(other, _)| other.text == entry.text) {
            *times += 1;
        } else if let Some((_, mut notice, children)) = notices.iter_mut().find(|(_, notice, _)| notice.text == entry.text) {
            notice.times += 1;
            notice.timer.reset();
            if let Some(mut text) = children.first().and_then(|child| words.get_mut(*child).ok()) {
                text.0 = counted(&short(&notice.text), notice.times);
            }
        } else {
            fresh.push((entry, 1));
        }
    }
    // Many events in one tick (a battle report, a burning street): the latest few are shown.
    let skip = fresh.len().saturating_sub(MAX_NOTICES);
    let mut shown: Vec<_> = notices.iter().collect();
    shown.sort_by(|a, b| a.1.timer.elapsed().cmp(&b.1.timer.elapsed()).reverse());
    let excess = (shown.len() + fresh.len() - skip).saturating_sub(MAX_NOTICES);
    for (entity, ..) in shown.into_iter().take(excess) {
        commands.entity(entity).despawn();
    }
    for (entry, times) in fresh.into_iter().skip(skip) {
        let bad = entry.tone == Tone::Bad;
        let seconds = if bad { 7.0 } else { 5.0 };
        let child = commands
            .spawn((
                Notice { timer: Timer::from_seconds(seconds, TimerMode::Once), text: entry.text.clone(), times },
                bell::Opens(true),
                CoversWorld,
                Interaction::None,
                bevy::ui::FocusPolicy::Block,
                bell::slide(0.0),
                Node {
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    max_width: Val::Px(COLUMN),
                    ..default()
                },
                BackgroundColor(PAPER),
                BorderColor::all(EDGE),
                children![(
                    Text::new(counted(&short(&entry.text), times)),
                    TextFont::from_font_size(14.0).with_font(fonts.roman.clone()),
                    TextColor(if bad { RED_INK } else { INK }),
                )],
            ))
            .id();
        commands.entity(*stack).add_child(child);
    }
}

/// The first sentence of a text, or as many whole words of it as fit on a notice.
fn short(text: &str) -> String {
    if text.chars().count() <= SHORT {
        return text.into();
    }
    if let Some((first, _)) = text.split_once(". ").filter(|(first, _)| first.chars().count() < SHORT) {
        return format!("{first}.");
    }
    let mut kept = String::new();
    for word in text.split(' ') {
        if kept.chars().count() + word.chars().count() + 2 > SHORT {
            break;
        }
        if !kept.is_empty() {
            kept.push(' ');
        }
        kept.push_str(word);
    }
    format!("{}…", kept.trim_end_matches([',', ';', ':']))
}

pub(crate) fn counted(text: &str, times: u32) -> String {
    if times > 1 { format!("{text} (×{times})") } else { text.into() }
}

fn fade_notices(
    time: Res<Time<Real>>,
    bell: Res<bell::Bell>,
    mut commands: Commands,
    mut notices: Query<(Entity, &mut Notice, &mut BackgroundColor, &mut BorderColor, &mut UiTransform, &Children)>,
    mut inks: Query<&mut TextColor>,
) {
    for (entity, mut notice, mut background, mut edge, mut place, children) in &mut notices {
        // (the open sheet says it already: what came just before it goes at once)
        if bell.is_changed() && bell.is_open() && notice.timer.remaining_secs() > 0.2 {
            let nearly = notice.timer.duration().saturating_sub(std::time::Duration::from_millis(200));
            notice.timer.set_elapsed(nearly);
        }
        notice.timer.tick(time.delta());
        let left = notice.timer.remaining_secs();
        if notice.timer.is_finished() {
            commands.entity(entity).despawn();
        } else {
            let alpha = (left / 0.5).min(1.0);
            background.set_if_neq(BackgroundColor(PAPER.with_alpha(alpha)));
            edge.set_if_neq(BorderColor::all(EDGE.with_alpha(alpha)));
            place.set_if_neq(bell::slide(notice.timer.elapsed_secs() / 0.18));
            if let Some(mut ink) = children.first().and_then(|child| inks.get_mut(*child).ok()) {
                let faded = ink.0.with_alpha(alpha);
                ink.set_if_neq(TextColor(faded));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_match_the_browser() {
        let texts = Texts::load();
        assert_eq!(
            texts.event(0, 12, 0),
            ("A bountiful harvest! +12 grain.".into(), Tone::Good)
        );
        assert_eq!(
            texts.event(31, 2, 5 * 32 + 10).0,
            "The Crown received 5 grain of your tribute."
        );
        assert_eq!(
            texts.event(32, 4, 1).0,
            "1 villein bought his freedom at the manor court."
        );
        assert_eq!(texts.event(99, 0, 0).0, "Something happened.");
        let report = |won: i32, tag: i32, boss: [i32; 4]| {
            let mut report = vec![4, won, tag, 0, 3, 2];
            report.extend([0; 18]);
            report.extend(boss);
            report.extend([0, 0]);
            report
        };
        let told = |report: &[i32]| -> Vec<String> {
            texts.battle(report).into_iter().map(|line| line.0).collect()
        };
        assert_eq!(told(&report(1, 0, [0; 4])), ["The bandits were driven off. 3 defenders fell."]);
        assert_eq!(
            told(&report(0, 9, [0; 4])),
            ["The invaders plundered the village. 2 buildings were lost.", "Your village was sacked!"]
        );
        let fell = told(&report(1, 0, [1, 0, 1, 0]));
        assert!(fell[0].contains("has fallen! +") && fell.len() == 2, "{fell:?}");
        assert_eq!(told(&report(0, 0, [1, 0, 0, 1])).len(), 1, "a lair is not our village");
        assert!(told(&[]).is_empty());
        let mut news = News::default();
        news.record_battle(&report(1, 0, [0; 4]), false, 10);
        assert!(news.chronicle.is_empty(), "the report it was loaded with");
        let mut next = report(1, 0, [0; 4]);
        next[0] = 5;
        news.record_battle(&next, false, 20);
        news.record_battle(&next, false, 21);
        assert_eq!(news.chronicle.len(), 1);
        next[0] = 6;
        news.record_battle(&next, true, 30);
        assert_eq!(news.chronicle.len(), 1, "paid off");
        assert!(texts.event(10, 0, 0).0.starts_with("A new "));
    }

    #[test]
    fn what_happens_waits_behind_the_bell() {
        let mut news = News::default();
        news.record_events(&[0, 1, 0, 5], true);
        news.say("The caravan of Bob arrives.", Tone::Info, 6, false);
        assert!(news.fresh.is_empty(), "no slip over the village");
        assert_eq!((news.told(), news.chronicle.len()), (2, 2));
        news.say("Not enough resources.", Tone::Bad, 7, true);
        assert_eq!(news.fresh.len(), 1);
        assert_eq!((news.told(), news.chronicle.len()), (3, 3));
        let before = news.grave();
        news.say("Bob's soldiers burn your farm.", Tone::Bad, 8, false);
        assert_eq!((before, news.grave()), (0, 1), "the bell counts bad news, not answers");
        news.begin_again();
        assert_eq!((news.told(), news.grave(), news.chronicle.len()), (0, 0, 0), "another village, another chronicle");
    }

    #[test]
    fn a_notice_is_one_short_line() {
        assert_eq!(short("Fire! A building has caught alight."), "Fire! A building has caught alight.");
        assert_eq!(
            short("Your watchtower sights bandits. They set out from the camp 210 paces away: clear it and the raids come less often."),
            "Your watchtower sights bandits."
        );
        let long = short("Your renown is enough for a barony, but the Crown does not think well enough of you yet (it wants 20).");
        assert!(long.ends_with('…') && long.chars().count() <= SHORT, "{long}");
    }

    #[test]
    fn chronicle_keeps_the_latest_entries() {
        let mut news = News::default();
        for tick in 0..200 {
            news.record_events(&[0, 1, 0, tick], true);
        }
        assert_eq!(news.chronicle.len(), CHRONICLE_LENGTH);
        assert_eq!(news.chronicle[0].day, 199 / game_core::DAY + 1);
    }
}
