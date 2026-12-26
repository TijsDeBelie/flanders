//! The balancing tool (docs/BALANCE.md): lets soldiers, defences and whole computer lords fight each other, changes what is out of balance a little at a time until it no longer is, and prints
//! what it would change. It changes nothing in the game.
//!
//!     cargo run --profile fast -p game-core --features tuning --example balance -- [soldiers] [defences] [lords] [league]
use game_core::arena::{self, Amount, FENCE, GATE, KEEP, MAN, N_RES, TOWER, WALL};
use game_core::cities::{city, Grade, CITIES, LAYOUTS, MEN_PCT, MEN_TRIED};
use game_core::league::{test_of_strength, League};
use game_core::tuning;

const GOODS: [&str; N_RES] = ["wood", "planks", "stone", "clay", "bricks", "iron ore", "iron", "gold ore", "gold", "charcoal", "grain", "tools", "fish", "smoked fish", "bread", "meat", "herbs"];
const GRADES: [Grade; 4] = [Grade::Open, Grade::Watched, Grade::Strong, Grade::Stronghold];

fn threads() -> usize { std::env::var("THREADS").ok().and_then(|n| n.parse().ok()).unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get().saturating_sub(4).max(2))) }

/// Do the jobs on every spare core, answers in the order of the jobs.
fn all<J: Sync, R: Send>(jobs: &[J], work: impl Fn(&J) -> R + Sync) -> Vec<R> {
    let next = std::sync::atomic::AtomicUsize::new(0); let out = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| { for _ in 0..threads().min(jobs.len()) { s.spawn(|| loop { let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed); let Some(job) = jobs.get(i) else { break }; let r = work(job); out.lock().unwrap().push((i, r)); }); } });
    let mut v = out.into_inner().unwrap(); v.sort_by_key(|x| x.0); v.into_iter().map(|x| x.1).collect()
}

fn goods(cost: &[Amount]) -> String { cost.iter().map(|&(r, n)| format!("{n} {}", GOODS[r as usize])).collect::<Vec<_>>().join(", ") }

/// The same goods in whole numbers, as near to `coins` as they go while keeping their proportions.
fn priced(cost: &[Amount], coins: f32) -> Vec<Amount> {
    let factor = coins / arena::coins(cost).max(1.0);
    let mut best = (f32::MAX, cost.to_vec());
    for k in -40..=40 { let f = factor * (1.0 + k as f32 / 100.0); let try_: Vec<Amount> = cost.iter().map(|&(r, n)| (r, ((n as f32 * f).round() as i32).max(1))).collect(); let off = (arena::coins(&try_) - coins).abs() + (k as f32).abs() * 0.01; if off < best.0 { best = (off, try_); } }
    best.1
}

/// Soldiers: change the price of each until it does as well for its coins as it should. A kind that needs a better barracks may be a little better than its price.
fn soldiers(changes: &mut Vec<String>) {
    const SHOULD: [f32; 4] = [0.46, 0.46, 0.54, 0.56];
    let seeds: Vec<u64> = (1..=8).collect(); let first: [f32; 4] = std::array::from_fn(|k| arena::unit_coins(k) + MAN); let mut price = first; let mut worth = [0.0f32; 4]; let mut start = [0.0f32; 4]; let mut should = SHOULD;
    for round in 0..9 {
        let jobs: Vec<(usize, u64, f32)> = (0..4).flat_map(|k| seeds.iter().flat_map(move |&s| [600.0, 1500.0].map(|purse| (k, s, purse)))).collect();
        let r = all(&jobs, |&(k, s, purse)| arena::soldier_worth(k, &price, &[s], purse));
        worth = std::array::from_fn(|k| { let v: Vec<f32> = jobs.iter().zip(&r).filter(|(j, _)| j.0 == k).map(|(_, x)| *x).collect(); v.iter().sum::<f32>() / v.len() as f32 });
        if round == 0 { start = worth; }
        eprintln!("round {round}: prices {price:.1?} worth {worth:.2?}");
        // (a kind on its own does better than a mixed army at the same price, so the four together sit above a half: what counts is how they lie beside each other)
        let lift = (worth.iter().sum::<f32>() - SHOULD.iter().sum::<f32>()) / 4.0; should = SHOULD.map(|s| s + lift);
        if (0..4).all(|k| (worth[k] - should[k]).abs() < 0.03) || round == 8 { break; }
        for k in 0..4 { price[k] *= (1.0 + 1.1 * (worth[k] - should[k])).clamp(0.75, 1.35); }
        let drift = first.iter().sum::<f32>() / price.iter().sum::<f32>(); for p in &mut price { *p = (*p * drift).max(MAN + 3.0); }   // (it is about what they cost beside each other: all together they stay as dear as they were)
    }
    println!("## Soldiers\n\n| Soldier | Costs now | Worth now | Suggested | Worth then | Should be |\n|---|---|---|---|---|---|");
    for k in 0..4 {
        let now = arena::unit_goods(k); let then = priced(&now, price[k] - MAN);
        println!("| {} | {} | {:.2} | {} | {:.2} | {:.2} |", arena::unit_name(k), goods(&now), start[k], if then == now { "as it is".into() } else { goods(&then) }, worth[k], should[k]);
        if then != now { changes.push(tuning::line(true, k, &then)); }
    }
    println!();
}

/// Defences: take one kind away from grown cities and give them soldiers for the same money; change the price until the two hold a city equally well. What stands for years need not be paid
/// again after every fight, as men must: only a third of its price counts.
fn defences(changes: &mut Vec<String>) {
    const STANDS: f32 = 3.0;
    let kinds: [&[u8]; 4] = [&[TOWER], &[WALL, GATE], &[FENCE], &[KEEP]]; let seeds: [u64; 2] = [11, 1337];
    let towns: Vec<(u32, u64)> = (0..LAYOUTS).filter(|&l| city(l).grade >= Grade::Watched).flat_map(|l| seeds.iter().map(move |&s| (l, s))).collect();
    let grown: Vec<Vec<u8>> = all(&towns, |&(l, s)| arena::grown(s, l, &[24, 40])).into_iter().flatten().collect(); eprintln!("{} cities grown", grown.len()); let as_is = all(&grown, |c| arena::swapped(c, &[], 0));
    let man = (arena::unit_coins(0) + arena::unit_coins(1)) / 2.0 + MAN; let score = |x: (f32, f32)| x.0 + 100.0 - x.1;
    println!("## Defences\n\nGrown cities with and without them, the money they cost spent on spears and bows instead.\n\n| Defence | Costs now | With it: fallen, sacked | Without it | Soldiers for its price: fallen, sacked | Suggested |\n|---|---|---|---|---|---|");
    for what in kinds {
        let have: Vec<usize> = (0..grown.len()).filter(|&i| arena::pieces(&grown[i], what[0]) > 0).collect(); if have.is_empty() { continue; }
        let coins = |i: usize| what.iter().map(|&k| arena::pieces(&grown[i], k) as f32 * arena::coins(&arena::building_goods(k))).sum::<f32>();
        let mean = |v: &[(f32, f32)]| { let n = v.len() as f32; (v.iter().map(|x| x.0).sum::<f32>() / n, v.iter().map(|x| x.1).sum::<f32>() / n) };
        let with = mean(&have.iter().map(|&i| as_is[i]).collect::<Vec<_>>());
        let trial = |factor: f32| mean(&all(&have, |&i| arena::swapped(&grown[i], what, (coins(i) * factor / STANDS / man).round() as u32)));
        let (none, now) = (trial(0.0), trial(1.0));
        let (mut lo, mut hi) = (0.25f32, 4.0f32); let mut factor = 1.0;   // (what share of its price in soldiers does as well as it does)
        let (low, high) = (score(trial(lo)), score(trial(hi)));
        if score(with) <= low { factor = lo; } else if score(with) >= high { factor = hi; } else { for _ in 0..4 { factor = (lo * hi).sqrt(); if score(trial(factor)) < score(with) { lo = factor; } else { hi = factor; } } }
        let few = have.len() < 10;   // (too few to change a price for)
        eprintln!("{}: worth {factor:.2} times its price ({} cities)", arena::building_name(what[0]), have.len());
        for &k in what {
            let old = arena::building_goods(k); let part = (1.0 + (factor - 1.0) * 0.5).clamp(0.6, 1.5); let then = if few || (0.8..=1.25).contains(&factor) { old.clone() } else { priced(&old, arena::coins(&old) * part) };   // (half the way at a time: a price is felt in more than fights)
            println!("| {} | {} | {:.0}%, {:.0}% | {:.0}%, {:.0}% | {:.0}%, {:.0}% | {} |", arena::building_name(k), goods(&old), with.0, with.1, none.0, none.1, now.0, now.1, if few { format!("only {} cities have it: too few to say", have.len()) } else if then == old { format!("as it is (worth {factor:.1} times its price)") } else { format!("{} (worth {factor:.1} times its price)", goods(&then)) });
            if then != old { changes.push(tuning::line(false, k as usize, &then)); }
        }
    }
    println!();
}

/// Lords: change how many soldiers each city keeps until armies of 60, 120 and 200 men take it about as often as they should.
fn lords() {
    const MEN: [u32; 3] = [60, 120, 200];
    const DAYS: [u64; 2] = [22, 40];
    // percent of attacks that should sack it, by grade and army, about the 22nd and the 40th day
    const SHOULD: [[[f32; 3]; 2]; 4] = [[[90.0, 98.0, 100.0], [75.0, 95.0, 100.0]], [[50.0, 85.0, 97.0], [30.0, 70.0, 92.0]], [[12.0, 45.0, 80.0], [4.0, 25.0, 60.0]], [[4.0, 22.0, 55.0], [0.0, 8.0, 35.0]]];
    let seeds: Vec<u64> = std::env::var("SEEDS").ok().map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or(vec![11, 1337]); let rounds: usize = std::env::var("ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(5);
    let mut best: Option<(f32, [u32; LAYOUTS as usize], Vec<Vec<Vec<(u32, u32)>>>)> = None; let mut pct = MEN_PCT; let mut rows: Vec<Vec<Vec<(u32, u32)>>> = vec![]; let jobs: Vec<(u32, u64)> = (0..LAYOUTS).flat_map(|l| seeds.iter().map(move |&s| (l, s))).collect();
    let of = |rows: &Vec<Vec<Vec<(u32, u32)>>>, pick: &dyn Fn(u32) -> bool, d: usize, m: usize| { let v: Vec<f32> = jobs.iter().zip(rows).filter(|(j, _)| pick(j.0)).map(|(_, r)| r[d][m].1 as f32).collect(); v.iter().sum::<f32>() / v.len().max(1) as f32 };
    for round in 0..rounds {
        rows = all(&jobs, |&(l, s)| { MEN_TRIED.with(|m| m.set(pct)); test_of_strength(s, l, &DAYS, &MEN) });
        let miss = |pick: &dyn Fn(u32) -> bool, g: Grade| { let mut sum = 0.0; for d in 0..2 { for m in 0..3 { sum += of(&rows, pick, d, m) - SHOULD[g as usize][d][m]; } } sum / 6.0 };
        let grade: Vec<f32> = GRADES.iter().map(|&g| miss(&|l| city(l).grade == g, g)).collect(); let own: Vec<f32> = (0..LAYOUTS).map(|l| miss(&|x| x == l, city(l).grade)).collect();
        eprintln!("round {round}: soldiers {pct:?}% grades off by {grade:.0?}, cities by {own:.0?} (more than 0: too easily sacked)");
        let sum = grade.iter().map(|o| o.abs()).sum::<f32>() + own.iter().map(|o| o.abs()).sum::<f32>() / 5.0;
        if best.as_ref().is_none_or(|b| sum < b.0) { best = Some((sum, pct, rows.clone())); }
        if round + 1 == rounds || own.iter().all(|o| o.abs() < 8.0) { break; }
        // (a few dozen fights a city leave much to chance: what the whole grade shows counts for a third)
        for l in 0..LAYOUTS as usize { let o = own[l] * 0.67 + grade[city(l as u32).grade as usize] * 0.33; pct[l] = (pct[l] as f32 * (1.0 + 1.2 * o / 100.0).clamp(0.7, 1.4)).round().clamp(35.0, 220.0) as u32; }
    }
    if let Some(b) = best { (pct, rows) = (b.1, b.2); }
    println!("## Computer lords\n\nSoldiers of each city, in percent of the rule in `Ai::muster`: now {MEN_PCT:?}, suggested {pct:?}.\n\nPercent of attacks that sack the city (what it should be):\n\n| City | Grade | day 22: 60 men | 120 | 200 | day 40: 60 men | 120 | 200 |\n|---|---|---|---|---|---|---|---|");
    let cell = |pick: &dyn Fn(u32) -> bool| (0..2).flat_map(|d| (0..3).map(move |m| (d, m))).map(|(d, m)| format!("{:.0}", of(&rows, pick, d, m))).collect::<Vec<_>>();
    for g in GRADES { let c = cell(&|l| city(l).grade == g); println!("| **all** | {g:?} | {} |", c.iter().enumerate().map(|(i, x)| format!("{x} ({:.0})", SHOULD[g as usize][i / 3][i % 3])).collect::<Vec<_>>().join(" | ")); for l in (0..LAYOUTS).filter(|&l| city(l).grade == g) { println!("| {} | {:?} | {} |", CITIES[l as usize].name, city(l).gifts, cell(&|x| x == l).join(" | ")); } }
    println!();
}

/// A land full of lords who march on each other, with the prices of the game or those in `PRICES`.
fn league() {
    let days = [20u64, 40, 60]; let seeds: Vec<u64> = std::env::var("SEEDS").ok().map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or((1..=8).collect());
    // two of each grade at every table, never the same eight
    let table = |seed: u64| -> Vec<u32> { let mut out = vec![]; for g in GRADES { let of: Vec<u32> = (0..LAYOUTS).filter(|&l| city(l).grade == g).collect(); for k in 0..2 { out.push(of[(seed as usize * 2 + k) % of.len()]); } } let n = out.len(); out.rotate_left(seed as usize % n); out };
    let rows = all(&seeds, |&seed| { let mut l = League::new(seed, &table(seed)); days.map(|d| { l.play(d); l.seats.iter().map(|s| (city(s.layout).grade, s.world.population(), s.soldiers(), s.sent, s.won, s.attacked, s.sacked, s.alive(), s.world.army())).collect::<Vec<_>>() }) });
    println!("## Lords against each other ({} lands, 8 lords each)\n\n| Day | Grade | People | Soldiers | Marches | Won | Attacked | Sacked | Still there |\n|---|---|---|---|---|---|---|---|---|", seeds.len());
    for (d, day) in days.into_iter().enumerate() { for g in GRADES {
        let v: Vec<_> = rows.iter().flat_map(|r| r[d].iter()).filter(|s| s.0 == g).collect(); let n = v.len().max(1) as f32; let av = |f: &dyn Fn(usize) -> u32| (0..v.len()).map(f).sum::<u32>() as f32 / n;
        println!("| {day} | {g:?} | {:.0} | {:.0} | {:.1} | {:.1} | {:.1} | {:.1} | {:.0}% |", av(&|i| v[i].1), av(&|i| v[i].2), av(&|i| v[i].3), av(&|i| v[i].4), av(&|i| v[i].5), av(&|i| v[i].6), 100.0 * v.iter().filter(|s| s.7).count() as f32 / n);
    } }
    let army: Vec<u32> = (0..6).map(|k| rows.iter().flat_map(|r| r[2].iter()).map(|s| s.8[k]).sum()).collect(); let total: u32 = army.iter().sum::<u32>().max(1);
    println!("\nWhat they have in the barracks on the last day: {}.\n", (0..6).map(|k| format!("{} {}%", arena::unit_name(k), army[k] * 100 / total)).collect::<Vec<_>>().join(", "));
}

fn main() {
    let asked: Vec<String> = std::env::args().skip(1).collect(); let does = |what: &str| asked.is_empty() || asked.iter().any(|a| a == what);
    let mut changes = vec![];
    if does("soldiers") { soldiers(&mut changes); }
    if does("defences") { defences(&mut changes); }
    if does("lords") { lords(); }
    if does("league") { league(); }
    if !changes.is_empty() {
        let line = changes.join(";"); println!("The suggested prices for another run: `{}={line}`\n", tuning::ENV);
        if does("league") {   // the same lands again, with these prices
            println!("# With the suggested prices\n"); let me = std::env::current_exe().expect("this program");
            let _ = std::process::Command::new(me).arg("league").env(tuning::ENV, &line).status();
        }
    }
}
