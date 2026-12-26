//! The cities a computer lord can build (see docs/PVE.md): the plan of each, how well it is defended, and what its lord is better at than others.
//!
//! An `Ai` (ai.rs) plays by the rules of the player. What sets one lord above another are the `Gift`s of the city: supplies from lands of its own, better builders, masons or drill-masters.
//! Nothing of this is saved: everything follows from the number of the plan, so the plans of 0..10 must keep their lists as they are (a save counts its plots).
use crate::catalog::*;

/// How well a city is defended, from hardly at all to a siege worth remembering.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Grade { Open, Watched, Strong, Stronghold }

/// What a lord is better at than the others.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gift {
    /// Buildings go up in half the time.
    Builders,
    /// Thicker walls, sooner in stone, and engines on the towers.
    Masons,
    /// More soldiers under arms, many of them veterans in good armour.
    Drill,
    /// Bread for every winter.
    Granaries,
    /// Coin from trade: worth a raid, and enough to pay raiders off.
    Merchants,
}

pub struct City { pub name: &'static str, pub grade: Grade, pub gifts: &'static [Gift] }

/// Number of plans.
pub const LAYOUTS: u32 = 20;
use Gift::*;
use Grade::*;
pub const CITIES: [City; LAYOUTS as usize] = [
    City { name: "Ring town", grade: Watched, gifts: &[] },
    City { name: "Grid town", grade: Watched, gifts: &[Builders] },
    City { name: "Crossroads", grade: Watched, gifts: &[Merchants] },
    City { name: "Crescent", grade: Open, gifts: &[Builders] },
    City { name: "Riverside street", grade: Open, gifts: &[] },
    City { name: "Citadel", grade: Stronghold, gifts: &[Masons, Granaries] },
    City { name: "Farmstead", grade: Open, gifts: &[Granaries] },
    City { name: "Walled square", grade: Strong, gifts: &[Granaries] },
    City { name: "Spiral", grade: Watched, gifts: &[Granaries] },
    City { name: "Twin hamlets", grade: Open, gifts: &[] },
    City { name: "Scattered farms", grade: Open, gifts: &[Granaries] },
    City { name: "Woodland clearing", grade: Open, gifts: &[] },
    City { name: "Market town", grade: Open, gifts: &[Merchants] },
    City { name: "Abbey lands", grade: Open, gifts: &[Granaries, Merchants] },
    City { name: "Village green", grade: Watched, gifts: &[Builders] },
    City { name: "Smiths' town", grade: Watched, gifts: &[Drill] },
    City { name: "Palisade fort", grade: Strong, gifts: &[Drill, Builders] },
    City { name: "Border keep", grade: Strong, gifts: &[Drill] },
    City { name: "Bastion town", grade: Stronghold, gifts: &[Masons, Builders] },
    City { name: "Castle town", grade: Stronghold, gifts: &[Masons, Drill] },
];

/// The soldiers of each city, in percent of what `Ai::muster` works out for its grade. Found by the balancing tool (docs/BALANCE.md): thick walls need fewer men, a village green more.
pub const MEN_PCT: [u32; LAYOUTS as usize] = [134, 97, 35, 49, 94, 35, 116, 35, 148, 111, 87, 94, 65, 87, 101, 94, 87, 37, 35, 75];
#[cfg(any(test, feature = "tuning"))]
thread_local! { pub static MEN_TRIED: std::cell::Cell<[u32; LAYOUTS as usize]> = const { std::cell::Cell::new(MEN_PCT) }; }
pub(crate) fn men_pct(layout: u32) -> u32 {
    #[cfg(any(test, feature = "tuning"))]
    return MEN_TRIED.with(|m| m.get()[(layout % LAYOUTS) as usize]);
    #[cfg(not(any(test, feature = "tuning")))]
    MEN_PCT[(layout % LAYOUTS) as usize]
}

pub fn city(layout: u32) -> &'static City { &CITIES[(layout % LAYOUTS) as usize] }

#[derive(Clone, Copy)]
pub(crate) struct Plot { pub kind: u8, pub dx: i32, pub dy: i32 }

pub(crate) fn polar(r: f32, deg: f32) -> (i32, i32) { let a = deg.to_radians(); ((a.cos() * r).round() as i32, (a.sin() * r).round() as i32) }

const SAWMILL_KIND: u8 = 5;
const CHARCOAL_KIND: u8 = 11;
const SMELTER_KIND: u8 = 12;
const BLACKSMITH_KIND: u8 = 13;

/// The wish list of a layout: where it would like each building, nearest the hall first within a kind. Buildings that need a deposit or forest are not listed (they are found by scanning).
pub(crate) fn plots(layout: u32) -> Vec<Plot> {
    let mut v: Vec<Plot> = Vec::new();
    let mut add = |kind: u8, (dx, dy): (i32, i32)| v.push(Plot { kind, dx, dy });
    let ring = |r: f32, n: u32, phase: f32| -> Vec<(i32, i32)> { (0..n).map(|k| polar(r, phase + 360.0 * k as f32 / n as f32)).collect() };
    match layout % LAYOUTS {
        0 => { // ring town
            for p in ring(17.0, 7, 10.0) { add(HOUSE, p); } for p in ring(27.0, 11, 25.0) { add(HOUSE, p); } for p in ring(37.0, 13, 5.0) { add(HOUSE, p); }
            for p in ring(52.0, 7, 20.0) { add(FARM, p); } for p in ring(66.0, 9, 5.0) { add(FARM, p); }
            for p in ring(44.0, 5, 40.0) { add(TOWER, p); }
            add(WELL, (0, 11)); add(MARKET, (-12, 0)); add(CHAPEL, (12, 0)); add(BARRACKS, (0, -15)); add(STOREHOUSE, (0, 14)); add(SAWMILL_KIND, (-12, -13)); add(BLACKSMITH_KIND, (12, -13));
        }
        1 => { // grid town
            for r in 0..5 { for c in 0..5 { if (r, c) != (0, 0) { add(HOUSE, (-24 + c * 11, 12 + r * 10)); } } }
            for c in 0..4 { add(FARM, (-36 + c * 24, 66)); add(FARM, (-36 + c * 24, -34)); }
            for c in 0..3 { add(FARM, (56, -20 + c * 24)); }
            for p in [(-34, 8), (34, 8), (-34, 70), (34, 70)] { add(TOWER, p); }
            add(WELL, (0, 10)); add(MARKET, (-18, -12)); add(CHAPEL, (18, -12)); add(BARRACKS, (36, -8)); add(STOREHOUSE, (0, -14)); add(SAWMILL_KIND, (-36, -8)); add(BLACKSMITH_KIND, (-36, -22));
        }
        2 => { // crossroads
            for k in 1..=5 { let d = 10 + k * 8; for p in [(d, 9), (d, -9), (-d, 9), (-d, -9), (9, d), (-9, d), (9, -d), (-9, -d)] { add(HOUSE, p); } }
            for p in [(62, 30), (62, -30), (-62, 30), (-62, -30), (30, 62), (-30, 62), (30, -62), (-30, -62), (74, 0), (-74, 0)] { add(FARM, p); }
            for p in [(48, 48), (-48, 48), (48, -48), (-48, -48)] { add(TOWER, p); }
            add(WELL, (0, 0)); add(MARKET, (14, 14)); add(CHAPEL, (-14, 14)); add(BARRACKS, (14, -14)); add(STOREHOUSE, (-14, -14)); add(SAWMILL_KIND, (24, 24)); add(BLACKSMITH_KIND, (-24, 24));
        }
        3 => { // crescent
            for p in (0..9).map(|k| polar(18.0, 200.0 + k as f32 * 17.0)) { add(HOUSE, p); } for p in (0..12).map(|k| polar(28.0, 195.0 + k as f32 * 13.0)) { add(HOUSE, p); }
            for p in (0..14).map(|k| polar(38.0, 190.0 + k as f32 * 11.5)) { add(HOUSE, p); }
            for p in (0..8).map(|k| polar(54.0, 10.0 + k as f32 * 20.0)) { add(FARM, p); } for p in (0..6).map(|k| polar(70.0, 20.0 + k as f32 * 25.0)) { add(FARM, p); }
            for p in (0..5).map(|k| polar(48.0, 200.0 + k as f32 * 35.0)) { add(TOWER, p); }
            add(WELL, (0, -10)); add(MARKET, (6, 12)); add(CHAPEL, (-6, 14)); add(BARRACKS, (18, 0)); add(STOREHOUSE, (14, 10)); add(SAWMILL_KIND, (22, -12)); add(BLACKSMITH_KIND, (24, 8));
        }
        4 => { // riverside street: a long east-west street
            for k in 0..9 { let x = -44 + k * 11; add(HOUSE, (x, 11)); add(HOUSE, (x, -11)); }
            for k in 0..6 { let x = -40 + k * 16; add(HOUSE, (x, 24)); }
            for k in 0..7 { let x = -48 + k * 16; add(FARM, (x, 40)); } for k in 0..6 { let x = -40 + k * 16; add(FARM, (x, -36)); }
            for p in [(-56, 0), (56, 0), (-30, 30), (30, 30)] { add(TOWER, p); }
            add(WELL, (0, 0)); add(MARKET, (-12, 0)); add(CHAPEL, (12, 0)); add(BARRACKS, (0, -22)); add(STOREHOUSE, (0, 22)); add(SAWMILL_KIND, (-22, -22)); add(BLACKSMITH_KIND, (22, -22));
        }
        5 => { // citadel: dense inside a wall ring
            for p in ring(15.0, 6, 0.0) { add(HOUSE, p); } for p in ring(23.0, 9, 15.0) { add(HOUSE, p); } for p in ring(31.0, 12, 0.0) { add(HOUSE, p); }
            for p in ring(40.0, 8, 22.0) { add(TOWER, p); }
            for p in ring(45.0, 32, 0.0) { add(WALL, p); }
            for p in ring(62.0, 8, 10.0) { add(FARM, p); } for p in ring(78.0, 8, 28.0) { add(FARM, p); }
            add(WELL, (0, 10)); add(MARKET, (-9, -8)); add(CHAPEL, (9, -8)); add(BARRACKS, (0, -18)); add(STOREHOUSE, (-18, 0)); add(SAWMILL_KIND, (18, 0)); add(BLACKSMITH_KIND, (0, 18));
        }
        6 => { // farmstead: farm-heavy
            for p in ring(17.0, 6, 30.0) { add(HOUSE, p); } for p in ring(26.0, 9, 0.0) { add(HOUSE, p); }
            for p in ring(40.0, 6, 0.0) { add(FARM, p); } for p in ring(56.0, 9, 20.0) { add(FARM, p); } for p in ring(72.0, 11, 0.0) { add(FARM, p); } for p in ring(86.0, 12, 15.0) { add(FARM, p); }
            for p in ring(33.0, 4, 45.0) { add(TOWER, p); }
            add(WELL, (0, 10)); add(MARKET, (-12, 0)); add(CHAPEL, (12, 0)); add(BARRACKS, (0, -15)); add(STOREHOUSE, (0, 14)); add(SAWMILL_KIND, (-12, -13)); add(BLACKSMITH_KIND, (12, -13));
        }
        7 => { // walled square
            for r in 0..4 { for c in 0..5 { add(HOUSE, (-24 + c * 12, 12 + r * 10)); } } for c in 0..5 { add(HOUSE, (-24 + c * 12, -14)); }
            for k in 0..15 { let t = -40 + k * 5; add(WALL, (t, -40)); add(WALL, (t, 50)); } for k in 1..14 { let t = -40 + k * 7; add(WALL, (-40, t)); add(WALL, (40, t)); }
            for p in [(-38, -38), (38, -38), (-38, 48), (38, 48)] { add(TOWER, p); }
            for c in 0..5 { add(FARM, (-48 + c * 24, 72)); add(FARM, (-48 + c * 24, -64)); }
            add(WELL, (0, 4)); add(MARKET, (-26, -2)); add(CHAPEL, (26, -2)); add(BARRACKS, (0, -26)); add(STOREHOUSE, (-26, -26)); add(SAWMILL_KIND, (26, -26)); add(BLACKSMITH_KIND, (30, 12));
        }
        8 => { // spiral
            for k in 0..34 { let a = 25.0 + k as f32 * 31.0; let r = 14.0 + k as f32 * 1.35; add(HOUSE, polar(r, a)); }
            for k in 0..12 { let a = 300.0 + k as f32 * 29.0; add(FARM, polar(60.0 + (k % 3) as f32 * 14.0, a)); }
            for p in ring(45.0, 4, 70.0) { add(TOWER, p); }
            add(WELL, (0, 9)); add(MARKET, (-11, 0)); add(CHAPEL, (11, 0)); add(BARRACKS, (0, -14)); add(STOREHOUSE, (-11, -11)); add(SAWMILL_KIND, (11, -11)); add(BLACKSMITH_KIND, (-11, 12));
        }
        9 => { // twin hamlets
            for h in [-32, 32] { for r in 0..3 { for c in 0..3 { add(HOUSE, (h - 10 + c * 10, -10 + r * 10)); } } }
            for k in 0..6 { add(FARM, (-60 + k * 24, 36)); add(FARM, (-60 + k * 24, -40)); }
            for p in [(-32, -26), (32, -26), (-32, 28), (32, 28)] { add(TOWER, p); }
            add(WELL, (0, 0)); add(MARKET, (0, 14)); add(CHAPEL, (0, -14)); add(BARRACKS, (-32, 20)); add(STOREHOUSE, (32, 20)); add(SAWMILL_KIND, (-48, 0)); add(BLACKSMITH_KIND, (48, 0));
        }
        10 => { // scattered farms: a dozen steadings far apart, each a farm with two houses beside it
            for k in 0..12 {
                let a = 15.0 + k as f32 * 137.5; let r = 27.0 + k as f32 * 5.6; let (x, y) = polar(r, a);
                add(FARM, (x, y)); let (sx, sy) = (if x < 0 { -1 } else { 1 }, if y < 0 { -1 } else { 1 });
                add(HOUSE, (x - sx * 13, y)); add(HOUSE, (x, y - sy * 13));
            }
            for p in ring(16.0, 3, 80.0) { add(HOUSE, p); }
            add(TOWER, (0, 36)); add(WELL, (0, 11)); add(MARKET, (-14, 6)); add(CHAPEL, (14, 6)); add(BARRACKS, (0, -17)); add(STOREHOUSE, (13, -11)); add(SAWMILL_KIND, (-13, -12));
        }
        11 => { // woodland clearing: huts huddled round the hall, the fields cut out of the trees on one side
            for p in ring(15.0, 6, 20.0) { add(HOUSE, p); } for p in ring(24.0, 10, 0.0) { add(HOUSE, p); } for p in ring(33.0, 12, 14.0) { add(HOUSE, p); }
            for k in 0..5 { add(FARM, polar(48.0, 40.0 + k as f32 * 25.0)); } for k in 0..6 { add(FARM, polar(66.0, 35.0 + k as f32 * 21.0)); }
            for k in 0..3 { add(SAWMILL_KIND, polar(44.0, 200.0 + k as f32 * 40.0)); }
            add(TOWER, (0, -40)); add(WELL, (0, 10)); add(MARKET, (-20, 26)); add(CHAPEL, (20, 26)); add(BARRACKS, (-42, 0)); add(STOREHOUSE, (42, 0));
        }
        12 => { // market town: a long market place with the houses of the merchants down both sides
            for k in 0..3 { add(MARKET, (-24 + k * 24, 18)); } add(PLAZA, (-12, 18)); add(PLAZA, (12, 18));
            for k in 0..8 { let x = -38 + k * 11; add(HOUSE, (x, 32)); add(HOUSE, (x, 42)); } for k in 0..3 { let y = -4 + k * 11; add(HOUSE, (-40, y)); add(HOUSE, (40, y)); }
            for k in 0..6 { add(HOUSE, (-28 + k * 11, -18)); }
            for k in 0..5 { add(FARM, (-48 + k * 24, 62)); add(FARM, (-48 + k * 24, -38)); } for k in 0..4 { add(FARM, (-36 + k * 24, -60)); }
            add(TOWER, (-52, 18)); add(TOWER, (52, 18)); add(WELL, (0, 11)); add(CHAPEL, (-18, 0)); add(STOREHOUSE, (18, 0)); add(STOREHOUSE, (28, 0)); add(BARRACKS, (54, 0)); add(SAWMILL_KIND, (-54, 0)); add(BLACKSMITH_KIND, (-54, -16));
        }
        13 => { // abbey lands: the church, its gardens and its graves in the middle, the tenants in one street
            add(CHAPEL, (0, -16)); add(GRAVEYARD, (-12, -20)); add(HOSPITAL, (14, -19)); for p in [(-13, -8), (13, -8), (-22, -14), (23, -12)] { add(GARDEN, p); } add(PARK, (-24, -4)); add(PARK, (24, -2));
            for k in 0..9 { let x = -44 + k * 11; add(HOUSE, (x, 14)); add(HOUSE, (x, 25)); }
            for k in 0..5 { add(FARM, (-52 + k * 26, 44)); add(FARM, (-52 + k * 26, -40)); add(FARM, (-52 + k * 26, -64)); }
            add(TOWER, (-56, 14)); add(WELL, (0, 11)); add(MARKET, (-36, 4)); add(STOREHOUSE, (36, 4)); add(BARRACKS, (58, 16)); add(SAWMILL_KIND, (-50, -4));
        }
        14 => { // village green: everything looks out on an open green
            for k in 0..14 { let a = (k as f32 * 360.0 / 14.0 + 6.0).to_radians(); add(HOUSE, ((a.cos() * 36.0).round() as i32, 16 + (a.sin() * 24.0).round() as i32)); }
            for k in 0..18 { let a = (k as f32 * 20.0).to_radians(); add(HOUSE, ((a.cos() * 47.0).round() as i32, 16 + (a.sin() * 35.0).round() as i32)); }
            add(WELL, (0, 14)); add(PARK, (-10, 20)); add(PARK, (10, 20)); add(PLAZA, (0, 26));
            for k in 0..5 { add(FARM, (-48 + k * 24, 70)); add(FARM, (-48 + k * 24, -38)); } for k in 0..3 { add(FARM, (66, -14 + k * 24)); add(FARM, (-66, -14 + k * 24)); }
            for p in [(-56, 16), (56, 16), (0, 58), (-30, -26), (30, -26)] { add(TOWER, p); }
            add(CHAPEL, (-16, -10)); add(MARKET, (18, -10)); add(BARRACKS, (0, -20)); add(STOREHOUSE, (32, -12)); add(SAWMILL_KIND, (-32, -12)); add(BLACKSMITH_KIND, (44, -14));
        }
        15 => { // smiths' town: tight rows of workshops and the houses of the smiths
            for r in 0..3 { for c in 0..7 { add(HOUSE, (-33 + c * 11, 14 + r * 19)); } } for c in 0..5 { add(HOUSE, (-22 + c * 11, -14)); }
            for k in 0..4 { add(if k % 2 == 0 { BLACKSMITH_KIND } else { CHARCOAL_KIND }, (-18 + k * 12, 24)); } for k in 0..3 { add(SMELTER_KIND, (-12 + k * 12, 43)); }
            for k in 0..5 { add(FARM, (-50 + k * 25, 72)); add(FARM, (-50 + k * 25, -52)); } for k in 0..2 { add(FARM, (64, -20 + k * 26)); add(FARM, (-64, -20 + k * 26)); }
            for p in [(-46, 14), (46, 14), (-46, 52), (46, 52), (0, -36)] { add(TOWER, p); }
            add(WELL, (0, 0)); add(MARKET, (-20, 0)); add(CHAPEL, (20, 0)); add(BARRACKS, (0, -26)); add(STOREHOUSE, (-34, 0)); add(SAWMILL_KIND, (34, 0));
        }
        16 => { // palisade fort: long rows of quarters behind spiked logs, with watchtowers where the way in is
            for r in [-26, 14, 24] { for c in 0..5 { add(HOUSE, (-20 + c * 10, r)); } } for p in [(-30, -8), (-30, 4), (30, -8), (30, 4)] { add(HOUSE, p); }
            for p in ring(64.0, 9, 10.0) { add(FARM, p); } for p in ring(84.0, 11, 0.0) { add(FARM, p); } for p in ring(54.0, 12, 0.0) { add(HOUSE, p); }
            for p in [(-7, 33), (7, 33), (-7, -34), (7, -34)] { add(TOWER, p); }
            add(WELL, (0, 10)); add(BARRACKS, (-17, 0)); add(BARRACKS, (17, 0)); add(STOREHOUSE, (0, -15)); add(CHAPEL, (-14, -14)); add(MARKET, (15, -15)); add(SAWMILL_KIND, (-56, 20)); add(BLACKSMITH_KIND, (56, 20));
        }
        17 => { // border keep: a keep, the soldiers and the stores in a walled ward, the people outside in front of it
            add(KEEP, (0, -20)); add(BARRACKS, (-19, -18)); add(BARRACKS, (19, -18)); add(STOREHOUSE, (-19, -4)); add(CHAPEL, (19, -4)); add(WELL, (0, 11)); add(STOREHOUSE, (-19, 8)); add(BLACKSMITH_KIND, (19, 8));
            for c in 0..5 { add(HOUSE, (-20 + c * 10, 21)); }
            for r in 0..3 { for c in 0..8 { add(HOUSE, (-39 + c * 11, 42 + r * 10)); } } for k in 0..4 { add(HOUSE, (-42, -18 + k * 11)); add(HOUSE, (42, -18 + k * 11)); }
            for k in 0..5 { add(FARM, (-52 + k * 26, 82)); add(FARM, (-52 + k * 26, -48)); add(FARM, (-52 + k * 26, -72)); } for k in 0..3 { add(FARM, (66, -20 + k * 26)); add(FARM, (-66, -20 + k * 26)); }
            add(TOWER, (-9, 24)); add(TOWER, (9, 24)); add(MARKET, (56, 44)); add(SAWMILL_KIND, (-56, 44));
        }
        18 => { // bastion town: streets like the spokes of a wheel inside a star of walls
            for k in 0..6 { for i in 0..3 { let (r, w) = (18.0 + i as f32 * 10.0, [0.0, 9.0, 7.0][i]); if i == 0 { add(HOUSE, polar(r, k as f32 * 60.0)); } else { add(HOUSE, polar(r, k as f32 * 60.0 - w)); add(HOUSE, polar(r, k as f32 * 60.0 + w)); } } }
            for (k, kind) in [BARRACKS, STOREHOUSE, MARKET, CHAPEL, BARRACKS, BLACKSMITH_KIND].into_iter().enumerate() { add(kind, polar(24.0, 30.0 + k as f32 * 60.0)); }
            for k in 0..6 { add(HOUSE, polar(33.0, 30.0 + k as f32 * 60.0)); }
            for p in ring(76.0, 11, 15.0) { add(FARM, p); } for p in ring(97.0, 13, 0.0) { add(FARM, p); } for p in ring(64.0, 6, 30.0) { add(FARM, p); }
            add(WELL, (0, 10)); add(KEEP, polar(44.0, 0.0)); add(SAWMILL_KIND, polar(43.0, 180.0));
        }
        _ => { // castle town: the lord's ward in the middle, the town round it, and a wall round each
            add(KEEP, (0, -20)); add(BARRACKS, (-18, -10)); add(BARRACKS, (18, -10)); add(CHAPEL, (-18, 5)); add(STOREHOUSE, (18, 5)); add(STOREHOUSE, (-9, 20)); add(BLACKSMITH_KIND, (9, 20)); add(WELL, (0, 11));
            for p in ring(39.0, 19, 9.0) { add(HOUSE, p); } for p in ring(49.0, 26, 0.0) { add(HOUSE, p); }
            for p in ring(77.0, 12, 0.0) { add(FARM, p); } for p in ring(98.0, 15, 12.0) { add(FARM, p); }
            add(MARKET, (0, 47)); add(MARKET, (0, -47)); add(SAWMILL_KIND, polar(68.0, 45.0));
        }
    }
    // nearest first within a kind (walls keep their ring order so a wall grows round the village, not outwards)
    let mut idx: Vec<usize> = (0..v.len()).collect();
    idx.sort_by(|&a, &b| {
        let (pa, pb) = (&v[a], &v[b]);
        pa.kind.cmp(&pb.kind).then_with(|| if pa.kind == WALL { a.cmp(&b) } else { ((pa.dx * pa.dx + pa.dy * pa.dy)).cmp(&(pb.dx * pb.dx + pb.dy * pb.dy)).then(a.cmp(&b)) })
    });
    idx.into_iter().map(|i| v[i]).collect()
}

/// How far apart the pieces of a wall and of a row of spiked logs stand, so that they join up (wallnet.rs) and leave no gap.
const WALL_STEP: f32 = 6.0;
const FENCE_STEP: f32 = 4.7;

/// The walls of a city, piece by piece along the line: towers on the corners, and a gate (for spiked logs: an opening) in the middle of the sides named in `gates`.
/// How near and how far apart two neighbours in a wall may stand: nearer they cannot be built, farther they do not join (see `wallnet`). `tower`: one of the two is a tower.
pub(crate) fn joined(kind: u8, tower: bool) -> (f32, f32) {
    match (kind == FENCE, tower) { (false, false) => (4.4, 8.6), (false, true) => (5.2, crate::wallnet::TOWER_REACH), (true, false) => (3.2, 5.6), (true, true) => (4.6, 6.4) }
}

fn along(corners: &[(f32, f32)], gates: &[usize], kind: u8, out: &mut Vec<Plot>) {
    let step = if kind == FENCE { FENCE_STEP } else { WALL_STEP };
    for (side, &(ax, ay)) in corners.iter().enumerate() {
        let (bx, by) = corners[(side + 1) % corners.len()]; let long = (bx - ax).hypot(by - ay);
        let way_in = gates.contains(&side);
        let on = |t: f32| ((ax + (bx - ax) * t).round() as i32, (ay + (by - ay) * t).round() as i32);
        // the pieces of one side: `n` stretches, the outer two `end` long and the rest alike
        let laid = |n: i32, end: f32| -> Vec<(i32, i32)> { (0..=n).map(|i| on(if i == 0 { 0.0 } else if i == n { 1.0 } else if n == 2 { 0.5 } else { (end + (long - 2.0 * end) * (i - 1) as f32 / (n - 2) as f32) / long })).collect() };
        // on the grid a piece may land too near its neighbour to be built, or too far to join it: the spacing that keeps every pair apart and joined, nearest to the usual one
        let off = |line: &[(i32, i32)]| -> f32 { line.windows(2).enumerate().map(|(i, s)| {
            let d = ((s[1].0 - s[0].0) as f32).hypot((s[1].1 - s[0].1) as f32); let (least, most) = joined(kind, i == 0 || i + 2 == line.len());
            (d - step).abs() + if d < least || d > most { 100.0 } else { 0.0 }
        }).sum::<f32>() / line.len() as f32 };
        let usual = (long / step).round() as i32;
        let line = (usual - 2..=usual + 2).filter(|&n| n >= 2 && (!way_in || n % 2 == 0)).flat_map(|n| (0..=8).map(move |e| (n, step - 0.8 + 0.25 * e as f32))).map(|(n, end)| laid(n, end))
            .min_by(|a, b| off(a).total_cmp(&off(b))).unwrap_or_default();
        out.push(Plot { kind: TOWER, dx: ax.round() as i32, dy: ay.round() as i32 });
        for (i, &(dx, dy)) in line.iter().enumerate().take(line.len().saturating_sub(1)).skip(1) {
            let middle = way_in && i * 2 == line.len() - 1;
            if middle && kind == FENCE { continue; }
            out.push(Plot { kind: if middle { GATE } else { kind }, dx, dy });
        }
    }
}

/// The walls round a city (empty: it has none), in the order of their line.
pub(crate) fn walls(layout: u32) -> Vec<Plot> {
    let round = |r: f32, n: u32, phase: f32| -> Vec<(f32, f32)> { (0..n).map(|k| { let a = (phase + 360.0 * k as f32 / n as f32).to_radians(); (a.cos() * r, a.sin() * r) }).collect() };
    let mut out = vec![];
    match layout % LAYOUTS {
        5 => along(&round(47.0, 8, 22.5), &[1, 5], WALL, &mut out),
        7 => along(&[(-40.0, -40.0), (40.0, -40.0), (40.0, 50.0), (-40.0, 50.0)], &[0, 2], WALL, &mut out),
        16 => along(&round(44.0, 6, 0.0), &[1, 4], FENCE, &mut out),
        17 => along(&[(-30.0, -30.0), (30.0, -30.0), (30.0, 30.0), (-30.0, 30.0)], &[0, 2], WALL, &mut out),
        18 => along(&(0..12).map(|k| { let a = (k as f32 * 30.0).to_radians(); let r = if k % 2 == 0 { 58.0 } else { 44.0 }; (a.cos() * r, a.sin() * r) }).collect::<Vec<_>>(), &[2, 8], WALL, &mut out),
        19 => { along(&round(31.0, 8, 22.5), &[1, 5], WALL, &mut out); along(&round(61.0, 8, 22.5), &[1, 5], WALL, &mut out); }
        _ => {}
    }
    out
}
