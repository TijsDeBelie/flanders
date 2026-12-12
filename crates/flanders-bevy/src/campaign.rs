//! The computer-run villages of a solo game (the browser's PVE setup in main.ts and pve.ts):
//! two neighbours on village sites a good way off, each run by the core's `Ai` with one of
//! the demo layouts. They grow, answer offers, sell goods and raid the player by the same
//! rules as the browser game.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use game_core::{World, ai::Ai, village_sites};

use crate::news::Tone;

pub const AI_COUNT: usize = 2;
const AI_NAMES: [&str; 10] = [
    "Lord Baldric",
    "Lady Ysolde",
    "Sir Hubert",
    "Dame Agnes",
    "Lord Wymund",
    "Lady Cecily",
    "Sir Osmund",
    "Dame Mabel",
    "Lord Reynald",
    "Lady Joan",
];
/// Journey kinds (render/journey.ts `JK`).
const JK_TRADE: i32 = 0;
const JK_PEACE: i32 = 1;
const JK_ALLIANCE: i32 = 2;
const JK_ENVOY: i32 = 3;
const JK_MARRIAGE: i32 = 4;
const JK_WAR: i32 = 5;
const JK_DEFY: i32 = 7;
const JK_RECLAIM: i32 = 10;
const RESOURCES: usize = 17;
const RIVALS_MAGIC: &[u8; 8] = b"FLRIVAL1";

/// The browser's xorshift stream (pve.ts `stream`), for the same choices from the same names.
fn stream(seed: u32) -> impl FnMut() -> f64 {
    let mut s = if seed == 0 { 0x9e37_79b9 } else { seed };
    move || {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        f64::from(s) / 4_294_967_296.0
    }
}

/// FNV-1a over UTF-16 code units, as pve.ts `hashString`.
pub fn hash_string(text: &str) -> u32 {
    text.encode_utf16().fold(2_166_136_261_u32, |h, unit| {
        (h ^ u32::from(unit)).wrapping_mul(16_777_619)
    })
}

/// The short tag a key goes by in the core (net/wire.ts `tagOf`).
pub fn tag_of(key: &str) -> i32 {
    let h = key
        .encode_utf16()
        .fold(7_i64, |h, unit| (h * 31 + i64::from(unit)) % 2_147_483_000);
    (h + 1) as i32
}

pub fn ai_key(n: usize) -> String {
    format!("pve-computer-{}-village-key", n + 1)
}

pub fn ai_name(world: &str, n: usize) -> &'static str {
    AI_NAMES[((u64::from(hash_string(world)) + n as u64 * 3) % AI_NAMES.len() as u64) as usize]
}

pub fn pick_layouts(world: &str, player: &str, layouts: u32, count: usize) -> Vec<u32> {
    let mut rnd = stream(hash_string(&format!("{world}|{player}|pve")));
    let mut pool: Vec<u32> = (0..layouts).collect();
    let mut out = Vec::new();
    while out.len() < count && !pool.is_empty() {
        let at = (rnd() * pool.len() as f64).floor() as usize;
        out.push(pool.remove(at.min(pool.len() - 1)));
    }
    out
}

pub fn pick_sites(sites: &[(f32, f32)], mine: usize, count: usize) -> Vec<usize> {
    const GAP: f32 = 150.0;
    const FAR: f32 = 500.0;
    let Some(&me) = sites.get(mine) else {
        return Vec::new();
    };
    let distance = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
    let mut order: Vec<(usize, f32)> = sites
        .iter()
        .enumerate()
        .map(|(i, &s)| (i, distance(s, me)))
        .filter(|&(i, d)| i != mine && d > 120.0)
        .collect();
    order.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    // Sites at least `FAR` away come first; the sort is stable, as in the browser.
    order.sort_by_key(|&(_, d)| d < FAR);
    let mut out: Vec<usize> = Vec::new();
    for &(i, _) in &order {
        if out.len() >= count {
            break;
        }
        if out.iter().all(|&o| distance(sites[o], sites[i]) >= GAP) {
            out.push(i);
        }
    }
    for &(i, _) in &order {
        if out.len() >= count {
            break;
        }
        if !out.contains(&i) {
            out.push(i);
        }
    }
    out
}

/// The soldiers of each raid request `Ai::step` hands back: `[1, six counts]` per request.
pub fn raid_requests(request: &[i32]) -> Vec<[u32; 6]> {
    request
        .chunks_exact(7)
        .filter(|r| r[0] == 1)
        .map(|r| std::array::from_fn(|k| r[1 + k].max(0) as u32))
        .collect()
}

/// The village sites of a world, nearest the centre first (as main.ts sorts them).
pub fn sorted_sites(seed: u64) -> Vec<(f32, f32)> {
    let mut sites: Vec<(f32, f32)> = village_sites(seed)
        .chunks_exact(2)
        .map(|s| (s[0], s[1]))
        .collect();
    sites.sort_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1)));
    sites
}

fn site_origin(site: (f32, f32)) -> (i32, i32) {
    let round = |v: f32| (f64::from(v) + 0.5).floor() as i32;
    (round(site.0), round(site.1))
}

pub struct Rival {
    pub name: &'static str,
    pub tag: i32,
    pub world: World,
    ai: Ai,
}

impl Rival {
    pub fn origin(&self) -> (f32, f32) {
        (self.world.origin_x() as f32, self.world.origin_y() as f32)
    }
}

pub struct Campaign {
    pub rivals: Vec<Rival>,
    my_tag: i32,
    frame: u32,
    report_seq: Option<i32>,
}

/// What the campaign tells the player.
pub type Say<'a> = &'a mut dyn FnMut(String, Tone);

impl Campaign {
    /// The local player's tag: stable across sessions so treaties and raids stay attributed.
    pub fn local_tag() -> i32 {
        tag_of("native-local-player")
    }

    /// Two computer neighbours for the player's village, grown to its tick.
    pub fn new(seed: u64, player: &mut World, world_name: &str, player_name: &str) -> Self {
        let sites = sorted_sites(seed);
        let me = (player.origin_x() as f32, player.origin_y() as f32);
        let mine = sites
            .iter()
            .enumerate()
            .min_by(|a, b| {
                let d = |s: &(f32, f32)| (s.0 - me.0).hypot(s.1 - me.1);
                d(a.1).total_cmp(&d(b.1))
            })
            .map_or(0, |(i, _)| i);
        let layouts = pick_layouts(world_name, player_name, Ai::layout_count(), AI_COUNT);
        let mut campaign = Self {
            rivals: Vec::new(),
            my_tag: Self::local_tag(),
            frame: 0,
            report_seq: Some(player.last_report().first().copied().unwrap_or(-1)),
        };
        for (n, site) in pick_sites(&sites, mine, AI_COUNT).into_iter().enumerate() {
            let (x, z) = site_origin(sites[site]);
            let tag = tag_of(&ai_key(n));
            let layout = layouts.get(n).copied().unwrap_or(n as u32);
            campaign.rivals.push(Rival {
                name: ai_name(world_name, n),
                tag,
                world: World::new(seed, x, z),
                ai: Ai::new(seed, n as u32, layout, tag),
            });
        }
        campaign.link(player);
        campaign
    }

    /// The roads between the player's village and each neighbour, for the armies of both.
    fn link(&mut self, player: &mut World) {
        let home = (player.origin_x() as f32, player.origin_y() as f32);
        for rival in &mut self.rivals {
            let (x, z) = rival.origin();
            if !player.link_exists(x, z) {
                player.link_village(x, z);
            }
            if !rival.world.link_exists(home.0, home.1) {
                rival.world.link_village(home.0, home.1);
            }
        }
    }

    /// The neighbours catch up with a saved village: they are not part of its history.
    pub fn grow_to(&mut self, player: &World, tick: u64) {
        for index in 0..self.rivals.len() {
            while self.rivals[index].world.tick() < tick {
                self.tick_ai(index, player, None);
            }
        }
    }

    fn tick_ai(
        &mut self,
        index: usize,
        player: &World,
        raids: Option<&mut Vec<(usize, [u32; 6])>>,
    ) {
        let my_tag = self.my_tag;
        let rival = &mut self.rivals[index];
        if rival.world.tick().is_multiple_of(60) {
            let (x, z) = rival.origin();
            let home = (player.origin_x() as f32, player.origin_y() as f32);
            let road = ((home.0 - x).hypot(home.1 - z) * 1.15).min(2900.0);
            rival
                .ai
                .set_target(home.0, home.1, player.build_radius() as f32, my_tag, road);
            rival
                .ai
                .observe(player.army().iter().sum::<u32>() + player.guards());
        }
        rival.world.step();
        rival.world.take_events();
        let request = rival.ai.step(&mut rival.world);
        if let Some(raids) = raids {
            raids.extend(raid_requests(&request).into_iter().map(|u| (index, u)));
        }
    }

    /// One tick of every neighbour, after the player's village has stepped.
    pub fn step(&mut self, player: &mut World, say: Say) {
        self.frame = self.frame.wrapping_add(1);
        let now = player.tick();
        let mut raids = Vec::new();
        for index in 0..self.rivals.len() {
            self.tick_ai(index, player, Some(&mut raids));
            self.deliveries(index, player, now, say);
        }
        for (index, units) in raids {
            self.raid(index, player, units, say);
        }
        self.battle_report(player);
    }

    /// What a neighbour sent the player arrived: offers, envoys and caravans of goods.
    fn deliveries(&mut self, index: usize, player: &mut World, now: u64, say: Say) {
        let my_tag = self.my_tag;
        let rival = &mut self.rivals[index];
        let arrived = rival.world.take_arrivals();
        for a in arrived.chunks_exact(4) {
            let (kind, to, days, at) = (a[0], a[1], a[2], a[3]);
            if to != my_tag || now.saturating_sub(at.max(0) as u64) > 40 {
                continue;
            }
            if kind <= JK_ALLIANCE {
                answer_offer(rival, player, kind, days, say);
                if !player.has_treaty(rival.tag, kind as u8) {
                    rival.world.treaty_end(my_tag, kind as u8);
                }
            } else if !matches!(kind, JK_WAR | JK_DEFY | JK_MARRIAGE) {
                say(arrived_text(kind, rival.name), Tone::Good);
            }
        }
        let delivered = rival.world.take_delivered();
        for d in delivered.chunks_exact(3) {
            let (res, amount, to) = (d[0], d[1], d[2]);
            if to != my_tag {
                continue;
            }
            let paid = player.receive_goods_from(res as u8, amount, rival.tag);
            let gift = res & 64 != 0;
            let name = RESOURCE_NAMES
                .get((res & !64) as usize)
                .copied()
                .unwrap_or("goods");
            if paid < 0 {
                rival.world.caravan_returned(res as u8, amount, my_tag);
                say(
                    format!(
                        "{}'s caravan was turned back: we want nothing from a hostile village.",
                        rival.name
                    ),
                    Tone::Info,
                );
                continue;
            }
            rival.world.settle(res as u8, amount, my_tag, paid);
            say(
                if gift {
                    format!("{} sends us a gift: {amount} {name}.", rival.name)
                } else if paid > 0 {
                    format!(
                        "{}'s caravan arrived: {amount} {name}, we paid {paid} gold.",
                        rival.name
                    )
                } else {
                    format!("{}'s caravan arrived: {amount} {name}.", rival.name)
                },
                Tone::Good,
            );
        }
    }

    /// A neighbour's army stands at the border and attacks (main.ts `defendAgainst`).
    fn raid(&mut self, index: usize, player: &mut World, units: [u32; 6], say: Say) {
        let rival = &mut self.rivals[index];
        let (x, z) = rival.origin();
        let angle = (z - player.origin_y() as f32).atan2(x - player.origin_x() as f32);
        let tech = rival.world.military_tech();
        if player.start_raid_equipped(angle, &units, rival.tag, tech) {
            say(format!("{} attacks your village!", rival.name), Tone::Bad);
        } else if player.battle_active()
            && player.battle_tag() == rival.tag
            && player.battle_reinforce_equipped(rival.tag, &units, tech)
        {
            say(
                format!("{} sends more soldiers into the fight!", rival.name),
                Tone::Bad,
            );
        } else {
            rival.ai.refused(&mut rival.world, &units);
        }
    }

    /// A battle at the player's village ended: a neighbour's survivors go home with the loot.
    fn battle_report(&mut self, player: &World) {
        let report = player.last_report();
        let Some(&seq) = report.first() else { return };
        if self.report_seq == Some(seq) {
            return;
        }
        self.report_seq = Some(seq);
        if report.len() < 12 + RESOURCES || report[2] == 0 {
            return;
        }
        if let Some(rival) = self.rivals.iter_mut().find(|r| r.tag == report[2]) {
            let survivors: Vec<u32> = report[6..12].iter().map(|&n| n.max(0) as u32).collect();
            rival
                .ai
                .returned(&mut rival.world, &survivors, &report[12..12 + RESOURCES]);
        }
    }

    /// The neighbours' worlds and controllers, for the save beside the player's checkpoint.
    pub fn snapshot(&self, tick: u64) -> Vec<u8> {
        let mut bytes = Vec::from(&RIVALS_MAGIC[..]);
        bytes.extend(tick.to_le_bytes());
        bytes.extend((self.rivals.len() as u32).to_le_bytes());
        for rival in &self.rivals {
            for part in [rival.world.snapshot(), rival.ai.snapshot()] {
                bytes.extend((part.len() as u32).to_le_bytes());
                bytes.extend(part);
            }
        }
        bytes
    }

    /// Restores the neighbours saved at `tick`; None when the file is missing, damaged or of another tick.
    pub fn restore(&mut self, bytes: &[u8], tick: u64) -> Option<()> {
        let mut at = bytes.strip_prefix(&RIVALS_MAGIC[..])?;
        let mut take = |n: usize| -> Option<&[u8]> {
            let (head, rest) = at.split_at_checked(n)?;
            at = rest;
            Some(head)
        };
        let saved_tick = u64::from_le_bytes(take(8)?.try_into().ok()?);
        let count = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
        if saved_tick != tick || count != self.rivals.len() {
            return None;
        }
        let mut restored = Vec::new();
        for _ in 0..count {
            let len = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
            let world = game_core::world_restore(take(len)?)?;
            let len = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
            let ai = Ai::restore(take(len)?)?;
            restored.push((world, ai));
        }
        for (rival, (world, ai)) in self.rivals.iter_mut().zip(restored) {
            if world.tick() != tick {
                return None;
            }
            rival.world = world;
            rival.ai = ai;
        }
        Some(())
    }
}

const RESOURCE_NAMES: [&str; RESOURCES] = [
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
];

fn answer_offer(rival: &Rival, player: &mut World, kind: i32, days: i32, say: Say) {
    let what = match kind {
        JK_ALLIANCE => "an alliance",
        JK_PEACE => "peace",
        _ => "a trade pact",
    };
    if player.treaty_acceptable_with(rival.tag, kind as u8, rival.world.honour())
        && player.treaty_set(rival.tag, kind as u8, days.max(0) as u32)
    {
        say(
            format!("{} offers {what} for {days} days. Agreed.", rival.name),
            Tone::Good,
        );
    } else {
        say(
            format!(
                "{} offers {what}, but we do not trust them enough. Refused.",
                rival.name
            ),
            Tone::Info,
        );
    }
}

fn arrived_text(kind: i32, from: &str) -> String {
    match kind {
        JK_TRADE => format!("{from} offers a trade pact."),
        JK_PEACE => format!("{from} offers peace."),
        JK_ALLIANCE => format!("{from} offers an alliance."),
        JK_ENVOY => format!("An envoy from {from} brings gifts."),
        JK_MARRIAGE => format!("A royal marriage joins your house to {from}'s."),
        JK_DEFY => format!("{from} has formally defied you: your bonds are ended."),
        JK_RECLAIM => format!("The bailiff of {from} demands runaway villeins back."),
        _ => format!("{from} has declared war on you!"),
    }
}

/// The neighbours are saved beside the checkpoint, with this suffix.
pub fn rivals_path(checkpoint: &Path) -> PathBuf {
    let mut name = checkpoint.as_os_str().to_owned();
    name.push(".rivals");
    PathBuf::from(name)
}

pub fn write_rivals(checkpoint: &Path, bytes: &[u8]) -> io::Result<()> {
    crate::storage::replace_snapshot(&rivals_path(checkpoint), bytes)
}

pub fn read_rivals(checkpoint: &Path) -> Option<Vec<u8>> {
    fs::read(rivals_path(checkpoint)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_match_the_browser_helpers() {
        // The same hashes as pve.ts and net/wire.ts.
        assert_eq!(hash_string(""), 2_166_136_261);
        assert_eq!(hash_string("a"), 0xe40c_292c);
        assert_eq!(tag_of(""), 8);
        assert_eq!(tag_of("a"), 7 * 31 + 97 + 1);
        let layouts = pick_layouts("flanders", "player", 10, 2);
        assert_eq!(layouts.len(), 2);
        assert_ne!(layouts[0], layouts[1]);
        assert_eq!(
            raid_requests(&[1, 4, 0, 2, 0, 0, 0, 0, 9, 9, 9, 9, 9, 9]),
            vec![[4, 0, 2, 0, 0, 0]]
        );
    }

    #[test]
    fn sites_are_far_and_apart() {
        let sites = [
            (0.0, 0.0),
            (130.0, 0.0),
            (600.0, 0.0),
            (650.0, 0.0),
            (0.0, 700.0),
        ];
        assert_eq!(pick_sites(&sites, 0, 2), vec![2, 4]);
    }

    #[test]
    fn neighbours_grow_and_survive_a_save() {
        let seed = 1337;
        let sites = sorted_sites(seed);
        let (x, z) = site_origin(sites[0]);
        let mut player = World::new(seed, x, z);
        let mut campaign = Campaign::new(seed, &mut player, "seed-1337", "player");
        assert_eq!(campaign.rivals.len(), AI_COUNT);
        let mut said = Vec::new();
        for _ in 0..400 {
            player.step();
            campaign.step(&mut player, &mut |text, _| said.push(text));
        }
        let built: u32 = campaign
            .rivals
            .iter()
            .map(|r| r.world.building_count())
            .sum();
        assert!(built > 2, "the computer villages should build ({built})");
        let tick = player.tick();
        let saved = campaign.snapshot(tick);
        let hashes: Vec<u64> = campaign
            .rivals
            .iter()
            .map(|r| r.world.state_hash())
            .collect();
        let mut fresh = Campaign::new(seed, &mut player, "seed-1337", "player");
        assert!(fresh.restore(&saved, tick).is_some());
        assert!(fresh.restore(&saved, tick + 1).is_none());
        let restored: Vec<u64> = fresh.rivals.iter().map(|r| r.world.state_hash()).collect();
        assert_eq!(hashes, restored);
    }
}

#[cfg(test)]
mod long_tests {
    use super::*;

    #[test]
    #[ignore = "slow: plays twenty game days"]
    fn neighbours_raid_the_player() {
        let seed = 1337;
        let sites = sorted_sites(seed);
        let (x, z) = site_origin(sites[0]);
        let mut player = World::new(seed, x, z);
        let mut campaign = Campaign::new(seed, &mut player, "seed-1337", "player");
        let mut said = Vec::new();
        for _ in 0..(20 * game_core::DAY) {
            player.step();
            campaign.step(&mut player, &mut |text, _| said.push(text));
        }
        for r in &campaign.rivals {
            eprintln!(
                "{} buildings={} pop={}",
                r.name,
                r.world.building_count(),
                r.world.population()
            );
        }
        eprintln!("{said:#?}");
    }
}
