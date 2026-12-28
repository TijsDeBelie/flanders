//! Static game data: resources and building definitions.

pub const W: u8 = 0; // wood
pub const PL: u8 = 1; // planks
pub const ST: u8 = 2; // stone
pub const CL: u8 = 3; // clay (dirt)
pub const BR: u8 = 4; // bricks
pub const IO: u8 = 5; // iron ore
pub const IR: u8 = 6; // iron ingots
pub const GO: u8 = 7; // gold ore
pub const GD: u8 = 8; // gold coins
pub const CH: u8 = 9; // charcoal
pub const GR: u8 = 10; // grain
pub const TL: u8 = 11; // tools
pub const FI: u8 = 12; // raw fish
pub const SF: u8 = 13; // smoked fish (food: eaten before grain)
pub const BD: u8 = 14; // bread (food: baked from grain)
pub const ME: u8 = 15; // game meat (food: from the hunter's lodge)
pub const SM: u8 = 16; // smoked meat (food: smoked in a smokehouse set to meat)
pub const WL: u8 = 17; // wool (a pasture gives it beside its meat)
pub const LK: u8 = 18; // cloth (Flemish: laken)
pub const N_RES: usize = 19;

pub type Amount = (u8, i32);

/// requirement: 0 none, 1 needs a deposit of `req_arg` kind nearby, 2 needs forest
pub struct Def {
    pub name: &'static str,
    pub cat: u8,
    pub r: f32,
    pub weight: u32,
    pub cost: &'static [Amount],
    pub jobs: u32,
    pub inputs: &'static [Amount],
    pub outputs: &'static [Amount],
    pub cycle: u32,
    pub req: u8,
    pub req_arg: u8,
    pub housing: u32,
    pub max_slope: f32,
    pub pad: bool,
    pub desc: &'static str,
}

pub const TOWN_HALL: u8 = 15;
pub const WELL: u8 = 16;
pub const CHAPEL: u8 = 17;
pub const WALL: u8 = 2;
pub const TOWER: u8 = 3;
pub const HOUSE: u8 = 0;
pub const FARM: u8 = 1;
#[allow(dead_code)]
pub const LODGE: u8 = 18;
pub const BARRACKS: u8 = 19;
pub const BUILDERS: u8 = 20;
pub const FENCE: u8 = 21;
pub const GATE: u8 = 22;
pub const DRAWBRIDGE: u8 = 23;
pub const MOAT: u8 = 24;
pub const STOREHOUSE: u8 = 25;
pub const KEEP: u8 = 26;
pub const COURTHOUSE: u8 = 27;
pub const MARKET: u8 = 28;
#[allow(dead_code)]
pub const WATERWHEEL: u8 = 29;
pub const GARDEN: u8 = 30;
pub const PARK: u8 = 31;
pub const RIVER: u8 = 32;
pub const RAISE: u8 = 33;
pub const LOWER: u8 = 34;
pub const PORT: u8 = 35;
pub const TOLL: u8 = 36;
pub const ROAD: u8 = 37;
pub const BRIDGE: u8 = 38;
pub const HOSPITAL: u8 = 39;
pub const GRAVEYARD: u8 = 40;
pub const FISHING_HUT: u8 = 41;
#[allow(dead_code)]   // named for the tests; the building is found through its table row
pub const SMOKEHOUSE: u8 = 42;
pub const BAKERY: u8 = 43;
pub const PLAZA: u8 = 44;
pub const PASTURE: u8 = 45;
pub const PIGSTY: u8 = 46;
pub const STABLE: u8 = 47;
pub const FORESTER: u8 = 48;
pub const EMBASSY: u8 = 49;
pub const FIRE_STATION: u8 = 50;
pub const LIBRARY: u8 = 51;
pub const SITE: u8 = 52;
/// (After the site: its number is in every saved village.)
pub const PRISON: u8 = 53;
pub const WEAVER: u8 = 54;
pub const CLOTH_HALL: u8 = 55;

/// Highest upgrade tier of a building: simple fences, drawbridges and moats do not upgrade.
pub fn max_tier(kind: u8) -> u8 { match kind { FENCE | DRAWBRIDGE | MOAT | RIVER | RAISE | LOWER | PLAZA | STABLE | SITE => 0, PASTURE | PIGSTY => 2, _ => 3 } }   // (a road has its four surfaces: dirt, gravel, cobbles, flagstones)

/// Pieces that reshape the ground instead of standing on it.
pub fn is_edit(kind: u8) -> bool { matches!(kind, MOAT | RIVER | RAISE | LOWER) }

#[cfg(not(feature = "tuning"))]
pub static DEFS: [Def; 56] = DEF_TABLE;
/// (The balancing tool tries other prices: see tuning.rs. The game never does.)
#[cfg(feature = "tuning")]
pub static DEFS: std::sync::LazyLock<[Def; 56]> = std::sync::LazyLock::new(|| { let mut t = DEF_TABLE; for (i, d) in t.iter_mut().enumerate() { if let Some(cost) = crate::tuning::price(false, i) { d.cost = cost; } } t });
const DEF_TABLE: [Def; 56] = [
    Def { name: "House", cat: 0, r: 3.2, weight: 1, cost: &[(W, 12)], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 5, max_slope: 0.35, pad: true, desc: "Homes for your villagers: 5, then 12, 20 and 30 at each better tier." },
    Def { name: "Farm", cat: 1, r: 6.5, weight: 2, cost: &[(W, 25)], jobs: 2, inputs: &[], outputs: &[(GR, 10)], cycle: 8, req: 0, req_arg: 0, housing: 0, max_slope: 0.22, pad: true, desc: "Grows grain to feed the village. Needs flat ground." },
    Def { name: "Wall", cat: 4, r: 2.4, weight: 1, cost: &[(ST, 5)], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 2.4, pad: true, desc: "A wall segment. Rotate with R and chain them into a curtain wall." },
    Def { name: "Watchtower", cat: 4, r: 3.2, weight: 3, cost: &[(ST, 25), (PL, 10)], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 0.7, pad: true, desc: "Station archers inside to repel raids. Empty towers do not defend. Upgrade it into a stone tower." },
    Def { name: "Woodcutter", cat: 2, r: 3.2, weight: 1, cost: &[(W, 15)], jobs: 2, inputs: &[], outputs: &[(W, 5)], cycle: 6, req: 2, req_arg: 0, housing: 0, max_slope: 0.6, pad: true, desc: "Fells trees. Must stand near a forest." },
    Def { name: "Sawmill", cat: 3, r: 4.5, weight: 2, cost: &[(W, 30)], jobs: 2, inputs: &[(W, 3)], outputs: &[(PL, 2)], cycle: 6, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "Saws logs into planks." },
    Def { name: "Quarry", cat: 2, r: 4.5, weight: 2, cost: &[(W, 25), (PL, 5)], jobs: 3, inputs: &[], outputs: &[(ST, 3)], cycle: 8, req: 1, req_arg: 0, housing: 0, max_slope: 0.8, pad: true, desc: "Cuts stone. Build it next to a stone outcrop." },
    Def { name: "Clay Pit", cat: 2, r: 4.0, weight: 1, cost: &[(W, 20)], jobs: 2, inputs: &[], outputs: &[(CL, 4)], cycle: 6, req: 1, req_arg: 1, housing: 0, max_slope: 0.5, pad: true, desc: "Digs clay (dirt) from a clay bank." },
    Def { name: "Brickworks", cat: 3, r: 4.0, weight: 2, cost: &[(W, 20), (ST, 15)], jobs: 2, inputs: &[(CL, 3), (CH, 1)], outputs: &[(BR, 3)], cycle: 10, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "Fires clay and charcoal into bricks." },
    Def { name: "Iron Mine", cat: 2, r: 4.2, weight: 3, cost: &[(PL, 20), (W, 20)], jobs: 4, inputs: &[], outputs: &[(IO, 2)], cycle: 10, req: 1, req_arg: 2, housing: 0, max_slope: 0.9, pad: true, desc: "Mines iron ore from a rich vein." },
    Def { name: "Gold Mine", cat: 2, r: 4.2, weight: 3, cost: &[(PL, 30), (ST, 10), (TL, 3)], jobs: 4, inputs: &[], outputs: &[(GO, 1)], cycle: 14, req: 1, req_arg: 3, housing: 0, max_slope: 0.9, pad: true, desc: "Mines gold ore. Veins are small and precious." },
    Def { name: "Charcoal Burner", cat: 3, r: 3.5, weight: 1, cost: &[(W, 15)], jobs: 1, inputs: &[(W, 4)], outputs: &[(CH, 2)], cycle: 10, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "Smoulders wood into charcoal, the fuel of every furnace." },
    Def { name: "Smelter", cat: 3, r: 4.0, weight: 3, cost: &[(ST, 30), (W, 20)], jobs: 3, inputs: &[(IO, 2), (CH, 1)], outputs: &[(IR, 1)], cycle: 12, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "A bloomery furnace that turns ore and charcoal into iron." },
    Def { name: "Blacksmith", cat: 3, r: 4.0, weight: 2, cost: &[(PL, 15), (ST, 15)], jobs: 2, inputs: &[(IR, 1), (CH, 1)], outputs: &[(TL, 1)], cycle: 10, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "Forges iron into tools and weapons." },
    Def { name: "Mint", cat: 3, r: 3.8, weight: 3, cost: &[(ST, 40), (BR, 10)], jobs: 2, inputs: &[(GO, 2), (CH, 1)], outputs: &[(GD, 6)], cycle: 14, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "Strikes coin from gold ore: three coins for every ore." },
    Def { name: "Town Hall", cat: 5, r: 6.0, weight: 6, cost: &[], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 8, max_slope: 9.0, pad: true, desc: "The heart of your settlement. Upgrade it into a manor, keep and castle." },
    Def { name: "Well", cat: 5, r: 2.0, weight: 1, cost: &[(ST, 8)], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "Clean water makes plague outbreaks rarer. Keeps 20 villagers content per tier (up to +6 happiness); a better well counts for more against the plague." },
    Def { name: "Chapel", cat: 5, r: 4.0, weight: 2, cost: &[(ST, 30), (PL, 10)], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "Prayer and healing. Greatly reduces plague. Keeps 30 villagers content per tier (up to +20 happiness). Grows into a cathedral." },
    Def { name: "Hunter's Lodge", cat: 1, r: 3.6, weight: 2, cost: &[(W, 25), (PL, 5)], jobs: 2, inputs: &[], outputs: &[(ME, 5)], cycle: 10, req: 2, req_arg: 0, housing: 0, max_slope: 0.6, pad: true, desc: "Hunters stalk deer and boar in the forest and bring back meat. Needs forest nearby. Meat is a treat, not a meal: while there is some on the table the village is happier (up to +6). A smokehouse set to meat smokes it." },
    Def { name: "Barracks", cat: 4, r: 5.0, weight: 4, cost: &[(PL, 25), (ST, 30), (TL, 2)], jobs: 2, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "Trains spearmen, archers, swordsmen, knights and catapults. Upgrade it to train better troops." },
    Def { name: "Builders' Yard", cat: 5, r: 4.5, weight: 2, cost: &[(PL, 20), (ST, 10), (TL, 2)], jobs: 3, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "Carpenters and masons who repair damaged buildings and rebuild ruins on their own, using your stores." },
    Def { name: "Spiked Logs", cat: 4, r: 1.8, weight: 1, cost: &[(W, 3)], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 2.6, pad: true, desc: "The simplest barrier: a row of sharpened logs. Drag the wall pen to draw a long fence quickly." },
    Def { name: "Gate", cat: 4, r: 2.4, weight: 2, cost: &[(PL, 12), (ST, 6)], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 2.2, pad: true, desc: "A gateway through your wall. Place it on a wall piece to turn that piece into a gate; your people and armies pass through." },
    Def { name: "Drawbridge", cat: 4, r: 3.2, weight: 2, cost: &[(PL, 30), (TL, 1)], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 9.0, pad: false, desc: "Spans a moat. Your armies cross it freely. Raise or lower it from its pane; it is drawn up on its own when raiders attack. Rotate with R." },
    Def { name: "Moat", cat: 4, r: 2.0, weight: 1, cost: &[(W, 2)], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 9.0, pad: false, desc: "A water-filled ditch. Attackers wade through slowly and armies need a bridge or boats to cross. Drag the pen to dig a long moat." },
    Def { name: "Storehouse", cat: 3, r: 4.2, weight: 2, cost: &[(W, 25), (PL, 15)], jobs: 1, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "Carts bring goods here. Each storehouse raises how much of every resource you can keep." },
    Def { name: "Keep", cat: 4, r: 6.5, weight: 6, cost: &[(ST, 63), (PL, 25), (BR, 6)], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 0.4, pad: true, desc: "A fortified stronghold on a mound. Station archers on its walls; it anchors a moat and wall ring." },
    Def { name: "Courthouse", cat: 5, r: 4.5, weight: 3, cost: &[(PL, 30), (ST, 25)], jobs: 2, inputs: &[], outputs: &[(GD, 2)], cycle: 30, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "The bailiff holds court and collects fines and taxes in coin. Keeps 50 villagers content per tier (up to +8 happiness)." },
    Def { name: "Market", cat: 5, r: 5.5, weight: 2, cost: &[(W, 30), (PL, 10)], jobs: 2, inputs: &[(GR, 3)], outputs: &[(GD, 2)], cycle: 20, req: 0, req_arg: 0, housing: 0, max_slope: 0.25, pad: true, desc: "Traders buy surplus grain and pay in coin. Keeps 40 villagers content per tier (up to +8 happiness)." },
    Def { name: "Waterwheel", cat: 3, r: 3.6, weight: 2, cost: &[(W, 25), (PL, 15), (TL, 1)], jobs: 1, inputs: &[(W, 3)], outputs: &[(PL, 3)], cycle: 6, req: 3, req_arg: 0, housing: 0, max_slope: 0.6, pad: true, desc: "A mill wheel turned by water drives a saw. Must stand beside a river, lake or moat inside your land: if your land reaches no water yet, grow it towards some or dig a moat." },
    Def { name: "Garden", cat: 1, r: 3.4, weight: 1, cost: &[(W, 10)], jobs: 1, inputs: &[], outputs: &[(GR, 4)], cycle: 9, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "Vegetable and herb beds tended by one villager. Keeps 10 villagers content per tier (up to +8 happiness)." },
    Def { name: "Park", cat: 5, r: 4.0, weight: 1, cost: &[(W, 10), (ST, 4)], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 0.4, pad: true, desc: "Trees, paths and benches. Keeps 15 villagers content per tier (up to +16 happiness); fresh air makes plague outbreaks rarer." },
    Def { name: "River", cat: 6, r: 1.9, weight: 1, cost: &[(W, 2)], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 9.0, pad: false, desc: "Digs a channel with flowing water, in the direction you draw. Drag the pen from high ground towards a lake or the sea." },
    Def { name: "Raise Ground", cat: 6, r: 1.9, weight: 1, cost: &[(W, 2)], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 9.0, pad: false, desc: "Heaps earth into a mound or dike. Raise it in the water to make land." },
    Def { name: "Lower Ground", cat: 6, r: 1.9, weight: 1, cost: &[(W, 2)], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 9.0, pad: false, desc: "Digs the ground away. Dig deep enough and it fills with water." },
    Def { name: "Port", cat: 5, r: 5.5, weight: 3, cost: &[(PL, 40), (ST, 20), (W, 30)], jobs: 3, inputs: &[], outputs: &[], cycle: 0, req: 3, req_arg: 0, housing: 0, max_slope: 0.5, pad: true, desc: "Merchant ships call here. Stock you have plenty of is sold for gold, and grain is bought when you run short. Must stand on the shore. Better tiers trade more." },
    Def { name: "Toll Post", cat: 5, r: 3.0, weight: 2, cost: &[(W, 20), (PL, 10)], jobs: 1, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 0.5, pad: true, desc: "A keeper and a barrier on the road: travellers pay a toll. The busier the roads round it, the more it earns. Place it beside a path." },
    Def { name: "Road", cat: 6, r: 1.0, weight: 0, cost: &[(W, 1)], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 1.2, pad: false, desc: "A dirt road you lay yourself: click the points of the road and it runs in a smooth curve through them. A road end near the node at the end of a building's own path, a square's node or another road snaps onto it. Workplaces need a road to the castle to work at full pace; people and soldiers prefer roads, they level the ground. Upgrade a stretch to gravel, cobbles and flagstones, and line it with trees, hedges, benches and lanterns. A road joined to your village also widens the land you can build on, and may lead out beyond its edge." },
    Def { name: "Bridge", cat: 4, r: 2.0, weight: 2, cost: &[(PL, 10), (W, 8)], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 9.0, pad: false, desc: "Spans a moat, river or narrow water. Click near the water: it snaps to the banks, finds the shortest way over and puts supports in the middle where the span needs them. Costs more planks the longer it is. Starts as a wooden footbridge; upgrade it to timber, stone and a great stone bridge, which span wider." },
    Def { name: "Infirmary", cat: 5, r: 4.2, weight: 3, cost: &[(ST, 40), (PL, 25), (W, 20)], jobs: 3, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "Monks and nurses tend the sick in a ward of beds with a herb garden. Every bed cures people during a plague and fewer die; it needs its staff. Upgrade it into a hospital, a great hospital and a royal hospital for more beds." },
    Def { name: "Graveyard", cat: 5, r: 3.6, weight: 2, cost: &[(ST, 20), (W, 10)], jobs: 1, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 0.4, pad: true, desc: "Consecrated ground where the dead are laid to rest. A gravedigger buries them; when plots run out, or there is no one to bury, bodies lie unburied and sickness and misery follow. Upgrade it for more plots." },
    Def { name: "Fishing Hut", cat: 1, r: 3.0, weight: 1, cost: &[(W, 20), (PL, 6)], jobs: 1, inputs: &[], outputs: &[(FI, 4)], cycle: 8, req: 3, req_arg: 0, housing: 0, max_slope: 0.6, pad: true, desc: "A fisher's hut on the bank with a jetty, nets and drying racks. Stands at the edge of a river, lake, sea or moat inside your land and lands fish: if your land reaches no water yet, grow it towards some or dig a moat. Villagers eat fish raw, or you can smoke it to make it more filling." },
    Def { name: "Smokehouse", cat: 3, r: 3.4, weight: 1, cost: &[(W, 25), (ST, 10)], jobs: 1, inputs: &[(FI, 3), (W, 1)], outputs: &[(SF, 3)], cycle: 8, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "Uses a slow wood fire to smoke fish, or meat when set to meat. Smoked fish feeds more villagers than raw fish; smoked meat, like meat, lifts the mood but is not a meal." },
    Def { name: "Bakery", cat: 1, r: 3.4, weight: 1, cost: &[(W, 25), (ST, 10)], jobs: 1, inputs: &[(GR, 3), (W, 1)], outputs: &[(BD, 4)], cycle: 8, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "A brick oven and a trough for kneading: grain is milled and baked into bread. Raw grain only half-fills; bread is twice as filling, so build a bakery beside your farms." },
    Def { name: "Plaza", cat: 5, r: 5.0, weight: 1, cost: &[(ST, 25)], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "A paved square. It has four connection nodes, one on each side, where roads you lay snap on; people cross it on the way. Choose its design: benches, trees, a fountain, lanterns." },
    Def { name: "Pasture", cat: 1, r: 7.0, weight: 2, cost: &[(W, 30), (PL, 6)], jobs: 2, inputs: &[], outputs: &[(ME, 7)], cycle: 12, req: 0, req_arg: 0, housing: 0, max_slope: 0.29, pad: true, desc: "Herders raise sheep and cattle for meat, a treat that lifts the mood (it is not a meal), and shear the sheep for wool. Livestock graze during the warmer seasons and need grain in winter. The grain reserve protects your larder from winter feed use." },
    Def { name: "Pigsty", cat: 1, r: 7.0, weight: 2, cost: &[(W, 24), (PL, 6)], jobs: 2, inputs: &[(GR, 2)], outputs: &[(ME, 8)], cycle: 12, req: 0, req_arg: 0, housing: 0, max_slope: 0.29, pad: true, desc: "Pig keepers feed grain to pigs and produce meat year-round. Meat lifts the mood but feeds nobody, so the grain the pigs eat is food the village does not get. Feeding leaves your grain reserve for the village." },
    Def { name: "Stable", cat: 5, r: 5.2, weight: 0, cost: &[(W, 20), (PL, 8)], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 0.35, pad: true, desc: "Houses the village's horses. Its upgrades make caravans, riders and knights quicker: each one counts once across the village, however many stables you build." },
    Def { name: "Forester", cat: 2, r: 3.2, weight: 1, cost: &[(W, 20), (PL, 4)], jobs: 1, inputs: &[], outputs: &[], cycle: 10, req: 0, req_arg: 0, housing: 0, max_slope: 0.6, pad: true, desc: "Plants young trees over time in an area you choose, so a forest grows back where woodcutters and hunters work. Trees take a day and a half to grow; a woodcutter fells grown planted trees before the wild forest. Select it and pick Plant zone to choose the area. It also lets felled woodland in its zone grow back. A better forester plants faster and wider." },
    Def { name: "Embassy", cat: 5, r: 24.0, weight: 3, cost: &[(PL, 40), (ST, 40), (W, 20), (GD, 30)], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "A vast walled castle-like compound: a keep with a great hall, chapel, granary, armoury and blacksmith; gardens, a well, guard houses, an archery range and a dungeon; and a little hall for every other city with that city's flag on its roof. Upgrade it to send more parties out at once. Open its Diplomacy tab to send caravans, envoys, treaties, wedding parties, heralds and armies to other villages. Its four upgrades make each kind of party travel faster." },
    Def { name: "Fire Station", cat: 5, r: 3.8, weight: 2, cost: &[(PL, 20), (ST, 15), (W, 10)], jobs: 2, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "A staffed fire brigade with its own water cart and ladders. Within its reach it fights any fire with or without a well, douses burning buildings faster and wets down the neighbours so sparks rarely take. Two stations in reach work together, and a staffed station beats back forest fires in its reach. A better station has more firefighters and reaches farther." },
    Def { name: "Library", cat: 5, r: 4.4, weight: 3, cost: &[(ST, 40), (PL, 30), (GD, 20)], jobs: 2, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "Scholars and scribes: every study of the village is made here, the armoury's and the library's own. A better library opens deeper studies (crop rotation, masonry, longbows, ballistics...)." },
    Def { name: "Construction site", cat: u8::MAX, r: 0.0, weight: 0, cost: &[], jobs: 0, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 0.0, pad: true, desc: "The village's builders are working here." },
    Def { name: "Prison", cat: 5, r: 5.2, weight: 3, cost: &[(ST, 45), (PL, 20), (GD, 15)], jobs: 2, inputs: &[], outputs: &[], cycle: 0, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "Guards, cells, a pillory and a gallows. With guards in it there is less crime, and thieves are caught more often: you decide what becomes of them. Room for 3 prisoners at each tier." },
    Def { name: "Weaver", cat: 3, r: 4.0, weight: 2, cost: &[(PL, 20), (W, 20), (ST, 10), (TL, 2)], jobs: 3, inputs: &[(WL, 4)], outputs: &[(LK, 1)], cycle: 12, req: 0, req_arg: 0, housing: 0, max_slope: 0.3, pad: true, desc: "Spins wool and weaves it into cloth. The wool comes from the sheep in your pastures. A cloth hall sells the cloth; ships get more for it." },
    Def { name: "Cloth Hall", cat: 5, r: 9.0, weight: 6, cost: &[(ST, 140), (PL, 80), (GD, 80), (TL, 4)], jobs: 4, inputs: &[(LK, 2)], outputs: crate::cloth::SALE, cycle: 12, req: 0, req_arg: 0, housing: 0, max_slope: 0.25, pad: true, desc: "The pride of a Flemish town: it sells your cloth, and the guilds meet here. Raise it in stages: first the hall, then the tower, the bell and the golden dragon. In the tower stands the chest with the freedoms of your town. One in each village." },
];

/// Resources needed to upgrade to `new_tier` (1..=3).
pub fn upgrade_cost(weight: u32, new_tier: u8) -> Vec<Amount> {
    let w = weight as i32;
    match new_tier {
        1 => vec![(PL, 8 * w), (ST, 4 * w)],
        2 => vec![(ST, 16 * w), (BR, 8 * w), (PL, 6 * w)],
        _ => vec![(ST, 30 * w), (IR, 8 * w), (GD, 6 * w), (BR, 12 * w)],
    }
}

/// Upgrade cost for a particular building: the weight-based cost, plus tools for the Iron Mine (its first level needs none, so a village can start on iron without tools).
pub fn upgrade_cost_for(kind: u8, new_tier: u8) -> Vec<Amount> {
    if kind == ROAD { return road_upgrade_cost(new_tier); }
    // the stages of the belfry: the tower, the bell, the golden dragon (cloth.rs)
    if kind == CLOTH_HALL { return match new_tier { 1 => vec![(ST, 160), (BR, 120), (PL, 40), (GD, 60)], 2 => vec![(GD, 90), (IR, 40), (CH, 30)], _ => vec![(GD, 200), (LK, 30), (IR, 10)] }; }
    let d = &DEFS[kind as usize];
    let mut v = upgrade_cost(d.weight, new_tier);
    if d.name == "Iron Mine" { v.push((TL, 1 + new_tier as i32)); }
    v
}

/// What it costs to resurface one road piece (the stretch between it and its neighbours) with the surface of `new_tier`: gravel, cobbles, flagstones.
pub fn road_upgrade_cost(new_tier: u8) -> Vec<Amount> {
    match new_tier { 0 => vec![], 1 => vec![(ST, 1)], 2 => vec![(ST, 3), (PL, 1)], _ => vec![(ST, 5), (PL, 2), (BR, 1)] }
}

/// What it costs to bring one road piece from surface `from` up to surface `to`: every step in between is paid for.
pub fn road_resurface_cost(from: u8, to: u8) -> Vec<Amount> {
    let mut v: Vec<Amount> = vec![];
    for t in (from + 1)..=to { for (r, n) in road_upgrade_cost(t) { match v.iter_mut().find(|a| a.0 == r) { Some(a) => a.1 += n, None => v.push((r, n)) } } }
    v
}

/// What one design option costs on one road piece (a road has a piece every few paces, so each is far cheaper than a building's).
pub fn road_option_cost() -> Vec<Amount> { vec![(PL, 1), (ST, 1)] }

/// Option bits 0-3 are open from the start of the game; bits 4-7 are the second tier, unlocked by the building's own tier (the `Opt` third field, 2 or 3).
#[cfg(test)]
pub const OPT_BITS: usize = 8;
/// First bit of the second tier of options.
pub const TIER2_BIT: u8 = 4;

/// An optional design upgrade: (name, what it adds, lowest tier it can be added at).
pub type Opt = (&'static str, &'static str, u8);

/// Optional upgrades that slightly change a building's look and use (at most four per building). Each one is drawn inside the footprint of the building itself, so it can never run into a neighbour.
pub fn options(kind: u8) -> &'static [Opt] {
    match kind {
        HOUSE => &[("Chimney", "A second brick chimney on the ridge, with a curl of smoke. Gives the house room for one more villager.", 0), ("Flower boxes", "Window boxes and pots full of flowers. Each box adds +1 happiness (up to +6 from flowers).", 0), ("Woodshed", "A lean-to for firewood against the end wall. Stored firewood: the village burns less in winter.", 0), ("Dovecote", "A little tower for doves on the ridge. Brings in two grain a day.", 1), ("Loft room", "A bedroom under a dormer in the roof. Gives the house room for three more villagers.", 2), ("Kitchen garden", "Raised beds of cabbages, beans and herbs behind the house. Brings in three grain a day.", 2), ("Carved gable", "Carved and painted bargeboards and a sunburst on the gable end. +2 happiness (up to +10 from such pride).", 2), ("Cellar", "A stone-lined cellar with a hatch for firewood and roots. Stored firewood: the village burns less in winter, and the stores hold 25 more.", 2)],
        FARM => &[("Scarecrow", "Keeps the crows off the crop. This field works 10% faster.", 0), ("Haystacks", "Golden stacks beside the field. Winter harvest drops to 85% instead of 55%.", 0), ("Fenced yard", "A fence round the yard. This field works 5% faster.", 0), ("Barn", "A small timber barn at the field's edge. This field works 10% faster.", 1), ("Windmill", "A timber windmill grinds and lifts the grain. This field works 10% faster.", 2), ("Granary", "A raised granary on staddle stones. This field works 5% faster.", 2), ("Orchard", "Apple trees along the headland. +1 happiness (up to +10 from such pride).", 2), ("Bee skeps", "Straw hives for the blossom. This field works 5% faster.", 3)],
        WALL => &[("Stairs", "A stone stair up to the wall walk. For the look of it: defenders already stand on the walk of any wall above timber.", 1), ("Banners", "Pennants on the parapet. Defenders fight 1% harder (up to +15% in all).", 0), ("Hoarding", "A timber gallery over the outer face. Pours boiling oil on anyone on a ladder against it.", 2), ("Braziers", "Iron fire baskets for the night watch.", 1), ("Rampart", "Widens this piece of wall into a broad rampart with a gun platform behind the parapet: rams and siege engines do 40% less to it, and it can take a crossbow or gun emplacement.", 2), ("Crossbow emplacement", "A heavy crossbow on the rampart, worked by its own crew: armour-piercing bolts every 2.4 s, up to 54 far, through a boss's plate too. Needs the rampart and a Barracks that trains knights. One emplacement per piece.", 3), ("Gun emplacement", "A bronze cannon on the rampart: a ball every 6.5 s up to 64 far (not closer than 10) that smashes everyone where it lands. Burns a charcoal a shot. Needs the rampart and a Barracks that builds catapults. One emplacement per piece.", 3), ("Ivy", "Ivy climbing both faces of the stone, thickest where the wall is oldest. It reddens in autumn. Purely for looks.", 1)],
        TOWER => &[("Banner", "A pennant on a pole. Defenders fight 1% harder (up to +15% in all).", 0), ("Hoarding", "A timber gallery round the top. Pours boiling oil on anyone climbing the wall below.", 1), ("Spire", "A tall slate spire with a gilded tip on the roof. The village is proud of it: +1 happiness (up to +10 from such pride).", 1), ("Beacon", "A signal fire basket. Signal fire: two more villagers take up arms when raiders come (up to 8).", 0), ("Crossbow battery", "A heavy crossbow on a turntable at the top, worked by its own crew: armour-piercing bolts every 2.4 s, up to 54 far, through a boss's plate too. Needs a Barracks that trains knights. One battery per tower.", 2), ("Gun battery", "A bronze cannon behind gun ports: a ball every 6.5 s up to 64 far (not closer than 10) that smashes everyone where it lands. Burns a charcoal a shot. Needs a Barracks that builds catapults. One battery per tower.", 3), ("Ivy", "Ivy climbing the round stone shaft, all round but over the door. It reddens in autumn. Purely for looks.", 1)],
        GATE => &[("Banners", "Pennants either side of the gate. Defenders fight 1% harder (up to +15% in all).", 0), ("Braziers", "Fire baskets on the pillars. Welcoming light: +1 happiness (up to +10 from such pride).", 0), ("Spikes", "Iron spikes along the lintel. Defenders fight 1% harder (up to +15% in all).", 1), ("Guard hut", "A little lean-to for the gate guard. One more villager takes up arms when raiders come (up to 8).", 1)],
        DRAWBRIDGE => &[("Banners", "Pennants on the bridge posts. +1 happiness (up to +10 from such pride).", 0), ("Lanterns", "Lanterns at both ends. +1 happiness (up to +10 from such pride).", 0)],
        BARRACKS => &[("Banner pole", "A tall standard. Defenders fight 1% harder (up to +15% in all).", 0), ("Training dummies", "Straw dummies in the yard. Recruits train 25% faster.", 0), ("Armoury rack", "Racks of spears and shields. Defenders fight 4% harder (up to +15% in all).", 1), ("Stable", "A lean-to stable. For the look of it.", 1), ("Archery butts", "Straw targets and a shooting line. Recruits train 15% faster.", 2), ("Forge shed", "A smith's shed keeps the weapons sharp. Defenders fight 2% harder (up to +15% in all).", 2), ("Watch post", "A lookout platform over the yard. Two more villagers take up arms when raiders come (up to 8).", 2), ("Parade ground", "A drilled yard with a reviewing stand. Recruits train 25% faster.", 3)],
        KEEP => &[("Banner", "The lord's standard. Defenders fight 1% harder (up to +15% in all).", 0), ("Hoarding", "Wooden galleries on the battlements. They pour boiling oil on ladders.", 1), ("Turrets", "Round turrets: at the corners of a small keep, halfway along the walls of a great one. Two more villagers take up arms when raiders come (up to 8).", 2), ("Beacon", "A signal fire. Two more villagers take up arms when raiders come (up to 8).", 0)],
        TOWN_HALL => &[("Banner", "The village standard. Defenders fight 1% harder (up to +15% in all).", 0), ("Bell turret", "A bell for alarms. +1 happiness (up to +10 from such pride).", 1), ("Clock", "A clock face on the front. +1 happiness (up to +10 from such pride).", 2), ("Garden court", "Hedges and flower beds. +1 happiness (up to +10 from such pride).", 0)],
        CHAPEL => &[("Bell tower", "A small bell tower. +1 happiness (up to +10 from such pride).", 0), ("Stained glass", "Coloured windows. +1 happiness (up to +10 from such pride).", 1), ("Graveyard", "A walled burial ground. For the look of it.", 0), ("Lych gate", "A roofed gate at the churchyard. +1 happiness (up to +10 from such pride).", 0), ("Rose window", "A great round window over the door. +1 happiness (up to +10 from such pride).", 2), ("Cloister", "A covered walk round a small court. +1 happiness (up to +10 from such pride).", 2), ("Almshouse", "Rooms for the old and poor beside the church. Houses two more villagers.", 2), ("Relic shrine", "A gilded shrine holding a saint's relic. +2 happiness (up to +10 from such pride).", 3)],
        WELL => &[("Roof", "A little roof over the well. +1 happiness (up to +10 from such pride).", 0), ("Trough", "A stone trough beside it. +1 happiness (up to +10 from such pride).", 0)],
        BRIDGE => &[("Lanterns", "Lanterns on the posts at both ends. +1 happiness (up to +10 from such pride).", 0), ("Pennants", "Pennants on the end posts. +1 happiness (up to +10 from such pride).", 0)],
        HOSPITAL => &[("Herb garden", "A walled garden of healing herbs: patients recover a little faster.", 0), ("Quarantine ward", "A separate ward for the worst cases: fewer die.", 1), ("Chapel ward", "A chapel in the ward: the dying are comforted and spirits rise. +1 happiness (up to +10 from such pride).", 1), ("Banner", "The hospital's pennant. Defenders fight 1% harder (up to +15% in all).", 0)],
        GRAVEYARD => &[("Chapel of rest", "A small chapel by the gate: funerals bring comfort. +1 happiness (up to +10 from such pride).", 0), ("Memorial cross", "A tall stone cross for the village's dead. For the look of it.", 0), ("Yew trees", "Old yews, the churchyard's guardians. For the look of it.", 0), ("Charnel house", "A bone house, so old graves can be reused: 50% more plots.", 1)],
        PLAZA => &[("Benches", "Stone benches round the edge of the square. Purely for looks.", 0), ("Trees", "Lime trees in the corners, with shade for the benches. Purely for looks.", 0), ("Fountain", "A stone fountain in the middle. Purely for looks.", 0), ("Lanterns", "Lanterns on posts at the four nodes. Purely for looks.", 0)],
        STABLE => &[("Caravan horses", "Packhorses make newly dispatched caravans travel twice as fast. One equipped stable supplies the village. A burning stable cannot supply horses.", 0), ("Swift horses", "Better feed and shoeing: every horse in the village is 30% faster: caravans, envoys, treaty riders, heralds, wedding carriages and knights.", 0), ("Courier horses", "Fast riding horses: envoys, treaty riders and war heralds travel twice as fast.", 0), ("Warhorses", "Bred and trained for the charge: knights march 40% faster.", 0)],
        EMBASSY => &[("Merchants' hall", "A hall for the merchants' guild: newly dispatched caravans travel 75% faster.", 0), ("Herald's tower", "A tall tower where heralds are trained: envoys and war heralds travel twice as fast.", 0), ("Chancery", "Scribes ready every treaty in advance: treaty riders (trade pact, peace, alliance) travel twice as fast.", 0), ("Carriage house", "Fine carriages for royal weddings: wedding parties travel twice as fast.", 0)],
        MARKET => &[("Banner", "A pennant on a pole. Defenders fight 1% harder (up to +15% in all).", 0), ("Lanterns", "Lanterns at the door. +1 happiness (up to +10 from such pride).", 0), ("Awning", "A cloth awning. Shade for the workers: this building works 10% faster.", 0), ("Stone footing", "A stone plinth. A dry, solid floor: this building works 5% faster.", 1), ("Weigh house", "A public scale and a clerk keep the trading honest. This market works 10% faster.", 2), ("Striped canopies", "Rows of striped stall canopies. +1 happiness (up to +10 from such pride).", 2), ("Market cross", "A carved stone cross in the square. +1 happiness (up to +10 from such pride).", 2), ("Guild sign", "The traders' guild hangs its sign over the square. This market works 5% faster.", 3)],
        ROAD => &[("Trees", "Lime and oak trees along both verges of this stretch of road. Purely for looks.", 0), ("Hedges & flowers", "A low hedge and flower beds along the verge. Purely for looks.", 0), ("Benches", "Stone benches beside the road to rest on (needs a gravel road or better). Purely for looks.", 1), ("Lanterns", "Lamp posts that light the road at night (needs cobbles or better). Purely for looks.", 2)],
        MOAT | RIVER | RAISE | LOWER | FENCE | PASTURE | PIGSTY => &[],
        _ => &[("Banner", "A pennant on a pole. Defenders fight 1% harder (up to +15% in all).", 0), ("Lanterns", "Lanterns at the door. +1 happiness (up to +10 from such pride).", 0), ("Awning", "A cloth awning. Shade for the workers: this building works 10% faster.", 0), ("Stone footing", "A stone plinth. A dry, solid floor: this building works 5% faster.", 1)],
    }
}

/// What one optional upgrade costs. A house's options are priced one by one, by what each is worth (a chimney is a few bricks; a loft room, which houses three, is real building work); the others
/// scale with the building's weight, and their second tier (bits 4-7, which need a better building) asks for bricks on top of planks and stone.
pub fn option_cost(kind: u8, bit: u8, weight: u32) -> Vec<Amount> {
    if kind == HOUSE {
        return match bit {
            0 => vec![(PL, 4), (BR, 6)],           // chimney: +1 villager
            1 => vec![(PL, 3), (CL, 4)],           // flower boxes: +1 happiness
            2 => vec![(PL, 6), (W, 10)],           // woodshed: firewood
            3 => vec![(PL, 6), (ST, 4)],           // dovecote: 2 grain a day
            4 => vec![(PL, 14), (BR, 8), (TL, 2)], // loft room: +3 villagers
            5 => vec![(PL, 6), (W, 12), (TL, 2)],  // kitchen garden: 3 grain a day
            6 => vec![(PL, 12), (GD, 4)],          // carved gable: +2 happiness
            _ => vec![(ST, 12), (PL, 6)],          // cellar: firewood and room for 25 more of everything
        };
    }
    if let Some(c) = battery_cost(kind, bit) { return c; }
    if (kind == WALL && bit == WALL_IVY_BIT) || (kind == TOWER && bit == TOWER_IVY_BIT) { return vec![(W, 2)]; }   // ivy: a few cuttings set at the foot
    let w = weight as i32;
    if bit >= TIER2_BIT { vec![(PL, 6 + 6 * w), (ST, 5 + 5 * w), (BR, 3 + 3 * w)] } else { vec![(PL, 4 + 4 * w), (ST, 3 + 3 * w)] }
}

/// The late-game defences: (kind, option bit) of each crossbow and gun battery, and of the rampart they need on a wall. Expensive on purpose: iron, tools and gold.
pub const RAMPART_BIT: u8 = 4;
pub const WALL_CROSSBOW_BIT: u8 = 5;
pub const WALL_GUN_BIT: u8 = 6;
pub const TOWER_CROSSBOW_BIT: u8 = 4;
pub const TOWER_GUN_BIT: u8 = 5;
/// Ivy on a stone wall piece and on a stone tower: only for the look, so it costs next to nothing.
pub const WALL_IVY_BIT: u8 = 7;
pub const TOWER_IVY_BIT: u8 = 6;
/// The barracks tier a crossbow battery needs (the one that trains knights) and a gun battery (the one that builds catapults).
pub const CROSSBOW_BARRACKS: u8 = 2;
pub const GUN_BARRACKS: u8 = 3;
/// Which weapon an option bit mounts on this kind: 1 crossbow, 2 gun, 0 none.
pub fn battery_of(kind: u8, bit: u8) -> u8 {
    match (kind, bit) { (WALL, WALL_CROSSBOW_BIT) | (TOWER, TOWER_CROSSBOW_BIT) => 1, (WALL, WALL_GUN_BIT) | (TOWER, TOWER_GUN_BIT) => 2, _ => 0 }
}
/// The weapon a building carries by its options: 1 crossbow, 2 gun, 0 none.
pub fn battery_mounted(kind: u8, opts: u16) -> u8 {
    match kind {
        WALL => if opts & (1 << WALL_GUN_BIT) != 0 { 2 } else if opts & (1 << WALL_CROSSBOW_BIT) != 0 { 1 } else { 0 },
        TOWER => if opts & (1 << TOWER_GUN_BIT) != 0 { 2 } else if opts & (1 << TOWER_CROSSBOW_BIT) != 0 { 1 } else { 0 },
        _ => 0,
    }
}
fn battery_cost(kind: u8, bit: u8) -> Option<Vec<Amount>> {
    if kind == WALL && bit == RAMPART_BIT { return Some(vec![(ST, 40), (BR, 20), (PL, 10)]); }
    Some(match battery_of(kind, bit) {
        1 => vec![(IR, 25), (TL, 12), (PL, 30), (GD, 15)],
        2 => vec![(IR, 60), (GD, 40), (TL, 20), (BR, 40), (CH, 30)],
        _ => return None,
    })
}
fn options_json(kind: u8) -> String {
    options(kind).iter().map(|o| format!("{{\"n\":\"{}\",\"d\":\"{}\",\"t\":{}}}", o.0, o.1, o.2)).collect::<Vec<_>>().join(",")
}

pub fn catalog_json() -> String {
    let amt = |a: &[Amount]| a.iter().map(|(r, n)| format!("[{},{}]", r, n)).collect::<Vec<_>>().join(",");
    let items: Vec<String> = DEFS.iter().enumerate().map(|(i, d)| {
        let alternate = match i as u8 {
            SMOKEHOUSE => format!(",\"alternateRecipe\":{{\"inputs\":[{}],\"outputs\":[{}]}}", amt(crate::SMOKE_MEAT_IN), amt(crate::SMOKE_MEAT_OUT)),
            PASTURE => format!(",\"winterRecipe\":{{\"inputs\":[{}],\"outputs\":[{}]}}", amt(crate::estate::WINTER_PASTURE_FEED), amt(d.outputs)),
            _ => String::new(),
        };
        format!(
            "{{\"id\":{},\"name\":\"{}\",\"cat\":{},\"r\":{},\"weight\":{},\"cost\":[{}],\"jobs\":{},\"inputs\":[{}],\"outputs\":[{}],\"cycle\":{},\"req\":{},\"reqArg\":{},\"housing\":{},\"maxTier\":{},\"opts\":[{}],\"desc\":\"{}\"{}}}",
            i, d.name, d.cat, d.r, d.weight, amt(d.cost), d.jobs, amt(d.inputs), amt(d.outputs), d.cycle, d.req, d.req_arg, d.housing, max_tier(i as u8), options_json(i as u8), d.desc, alternate
        )
    }).collect();
    format!("[{}]", items.join(","))
}
