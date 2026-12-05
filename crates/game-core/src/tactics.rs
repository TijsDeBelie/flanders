//! Battle orders, army equipment and blows in flight. The world is the authority for all three.
use super::*;
use crate::military::{Battle, Unit};

pub const PADDED_ARMOR: u16 = 1;
pub const MAIL_ARMOR: u16 = 2;
pub const SPEAR_DRILL: u16 = 4;
pub const FIRE_ARROWS: u16 = 8;
pub const TEMPERED_BLADES: u16 = 16;
pub const CAVALRY_TACK: u16 = 32;
pub const SIEGE_SLINGS: u16 = 64;
pub const RAM_SHOES: u16 = 128;
/// The library's studies (bits 8-15 of the same mask): made at a Library of the tier the table gives, not at the barracks.
pub const CROP_ROTATION: u16 = 1 << 8;
pub const WHEELBARROWS: u16 = 1 << 9;
pub const MASONRY: u16 = 1 << 10;
pub const GUILDS: u16 = 1 << 11;
pub const COOPERAGE: u16 = 1 << 12;
pub const DRILL_MANUALS: u16 = 1 << 13;
pub const YEW_LONGBOWS: u16 = 1 << 14;
pub const BALLISTICS: u16 = 1 << 15;
/// Every study a village may hold.
pub const TECH_MASK: u16 = u16::MAX;
/// What an army carries into another village's fight: its equipment (the armoury's studies and the longbows), not what its village knows at home.
pub const EQUIP_MASK: u16 = 255 | YEW_LONGBOWS;
/// Where a study is made. Every study is made at the library since rules revision 4 (the armoury's were made at the barracks before).
pub const AT_BARRACKS: u8 = 0;
pub const AT_LIBRARY: u8 = 1;

/// (name, what it does, the tier of the building it needs, the studies it needs first, its cost, where it is made).
const UPGRADES: [(&str, &str, u8, u16, &[Amount], u8); 16] = [
    ("Padded armor", "All trained troops and siege crews take less damage.", 0, 0, &[(W, 30), (GD, 15)], AT_LIBRARY),
    ("Mail and iron plating", "Further protects all trained troops and siege crews.", 2, PADDED_ARMOR, &[(IR, 35), (GD, 40)], AT_LIBRARY),
    ("Braced spears", "Spearmen deal more damage to mounted enemies.", 1, 0, &[(TL, 12), (W, 35)], AT_LIBRARY),
    ("Fire arrows", "Archers can ignite buildings and deal more damage on a hit.", 1, 0, &[(PL, 30), (GD, 25)], AT_LIBRARY),
    ("Tempered blades", "Swordsmen deal more damage in melee.", 2, 0, &[(IR, 25), (CH, 18)], AT_LIBRARY),
    ("Cavalry tack", "Knights move faster in battle and deliver a stronger charge.", 2, 0, &[(IR, 14), (GD, 35)], AT_LIBRARY),
    ("Reinforced catapult slings", "Catapults fire farther and recover faster between shots.", 3, 0, &[(PL, 45), (TL, 20)], AT_LIBRARY),
    ("Iron ram shoes", "Battering rams deal more damage to buildings.", 2, 0, &[(IR, 25), (PL, 30)], AT_LIBRARY),
    ("Crop rotation", "Fields wear their soil 40% slower and a resting field recovers half again as fast.", 0, 0, &[(GR, 120), (PL, 20), (GD, 20)], AT_LIBRARY),
    ("Wheelbarrows", "A workplace with no road to the castle works at three quarters of its pace instead of half.", 0, 0, &[(PL, 40), (IR, 10), (GD, 15)], AT_LIBRARY),
    ("Masonry", "Walls, gates, towers, keeps and the hall take 20% less from rams, engines and blows.", 1, 0, &[(ST, 80), (BR, 30), (GD, 30)], AT_LIBRARY),
    ("Guilds", "The craft guilds keep the books: taxes bring in 10% more.", 1, 0, &[(GD, 60), (PL, 30)], AT_LIBRARY),
    ("Cooperage", "Barrels and bins: the stores hold a fifth more of everything.", 1, CROP_ROTATION, &[(PL, 60), (IR, 15), (GD, 25)], AT_LIBRARY),
    ("Drill manuals", "Recruits train 25% faster.", 0, 0, &[(PL, 25), (GD, 30)], AT_LIBRARY),
    ("Yew longbows", "Archers shoot 15% farther.", 2, DRILL_MANUALS, &[(W, 60), (PL, 40), (GD, 40)], AT_LIBRARY),
    ("Ballistics", "Crossbow and gun batteries hit 25% harder and reach 10% farther.", 3, MASONRY, &[(IR, 40), (TL, 15), (GD, 60)], AT_LIBRARY),
];

#[wasm_bindgen]
pub fn military_upgrades() -> String {
    let items = UPGRADES.iter().enumerate().map(|(i, (name, desc, tier, prereq, cost, at))| {
        let cost = cost.iter().map(|(r, n)| format!("[{r},{n}]")).collect::<Vec<_>>().join(",");
        format!("{{\"id\":{i},\"name\":\"{name}\",\"desc\":\"{desc}\",\"tier\":{tier},\"prereq\":{prereq},\"cost\":[{cost}],\"at\":{at}}}")
    }).collect::<Vec<_>>().join(",");
    format!("[{items}]")
}

pub const HOLD: u8 = 1;
pub const FOCUS: u8 = 2;
pub const FALL_BACK: u8 = 3;
pub const FLANK: u8 = 4;
/// Stances need no point: the group keeps fighting where it stands, harder and more exposed (AGGRESSIVE) or tighter and steadier (DEFENSIVE).
pub const AGGRESSIVE: u8 = 5;
pub const DEFENSIVE: u8 = 6;
pub const GROUPS: usize = 4;
pub const ROSTER_STRIDE: usize = 7;

#[derive(Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Order { pub mode: u8, pub x: f32, pub y: f32 }

/// `Strike::kind` of a crossbowman's bolt: it goes through armour and a boss's plate (0 a blow, 1 an arrow, 2 a battery's shot).
pub(crate) const BOLT: u8 = 3;

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(crate) struct Strike {
    pub attacker: usize, pub target: usize, pub at: f32, pub dmg: f32,
    pub x: f32, pub y: f32, pub reach: f32, pub kind: u8, pub splash: f32,
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Tactics {
    pub tech: [u16; 2],
    pub orders: [[Order; GROUPS]; 2],
    pub strikes: Vec<Strike>,
    #[serde(skip)] pub companies: Vec<crate::company::Company>,   // (stored in their own part of the snapshot, see `World::snapshot`)
}

impl Tactics {
    pub fn hash(&self, mix: &mut dyn FnMut(u64)) {
        for &tech in &self.tech { mix(tech as u64); }
        for o in self.orders.iter().flatten() { mix(o.mode as u64); mix(o.x.to_bits() as u64); mix(o.y.to_bits() as u64); }
        for s in &self.strikes {
            mix(s.attacker as u64); mix(s.target as u64); mix(s.kind as u64);
            for v in [s.at, s.dmg, s.x, s.y, s.reach, s.splash] { mix(v.to_bits() as u64); }
        }
        for c in &self.companies {
            mix(c.side as u64 | (c.kind as u64) << 8 | (c.mode as u64) << 16 | (c.stance as u64) << 24 | (c.flags as u64) << 32 | (c.files as u64) << 40); mix(c.det as u64);
            for v in [c.gx, c.gy, c.gfx, c.gfy, c.cx, c.cy, c.fx, c.fy, c.calm, c.waited] { mix(v.to_bits() as u64); }
            for p in &c.route { mix(p[0].to_bits() as u64); mix(p[1].to_bits() as u64); }
        }
    }

    pub fn tech_for(&self, u: &Unit) -> u16 {
        if u.boss != 0 || (u.kind as usize >= NK && u.kind != crate::military::CROSSBOW) { 0 } else { self.tech[u.side as usize] }   // (a wall's crossbowmen are the village's archers: its armour reaches them too)
    }

    pub fn order_for(&self, u: &Unit, tower_guard: bool) -> Order {
        if tower_guard || (u.held && u.pelev > 0.0) || u.boss != 0 || (u.side == 0 && !u.from_army && u.det == 0) {
            return Order::default();
        }
        if let Some(c) = self.company_of(u).filter(|c| c.mode != 0) { return Order { mode: c.mode, x: c.gx, y: c.gy }; }
        let group = match u.kind { 1 => 1, 3 => 2, 4 | 5 => 3, _ => 0 };
        self.orders[u.side as usize][group]
    }

    pub(crate) fn company_of(&self, u: &Unit) -> Option<&crate::company::Company> {
        if u.co == 0 { None } else { self.companies.get(u.co as usize - 1) }
    }

    /// The stance a soldier fights with: his company's if it has one, else his group's order (only AGGRESSIVE and DEFENSIVE change anything, see `stance_dealt`).
    pub fn stance_for(&self, u: &Unit, tower_guard: bool) -> u8 {
        if tower_guard || (u.held && u.pelev > 0.0) || u.boss != 0 || (u.side == 0 && !u.from_army && u.det == 0) { return 0; }
        if let Some(c) = self.company_of(u).filter(|c| c.stance != 0) { return c.stance; }
        let group = match u.kind { 1 => 1, 3 => 2, 4 | 5 => 3, _ => 0 };
        self.orders[u.side as usize][group].mode
    }
}

/// Damage dealt, damage taken and extra nerve for a group on a stance.
pub(crate) fn stance_dealt(mode: u8) -> f32 { match mode { AGGRESSIVE => 1.15, DEFENSIVE => 0.9, _ => 1.0 } }
pub(crate) fn stance_taken(mode: u8) -> f32 { match mode { AGGRESSIVE => 1.10, DEFENSIVE => 0.85, _ => 1.0 } }
pub(crate) fn stance_nerve(mode: u8) -> f32 { match mode { AGGRESSIVE => -0.05, DEFENSIVE => 0.10, _ => 0.0 } }
/// How far the group looks for a fight: an aggressive one farther, a defensive one not far from where it stands.
pub(crate) fn stance_reach(mode: u8) -> f32 { match mode { AGGRESSIVE => 1.5, DEFENSIVE => 0.7, _ => 1.0 } }

/// Weapon against armour: arrows glance off plate and bite the unarmoured; swords cut through armour. Bosses keep their own plate rules.
pub(crate) fn counter(attacker: &Unit, target: &Unit) -> f32 {
    if attacker.boss != 0 || target.boss != 0 { return 1.0; }
    let armor = UNITS[target.kind as usize].armor;
    match attacker.kind {
        1 if armor >= 3.0 => 0.8,
        1 if armor <= 0.0 => 1.15,
        2 if armor >= 2.0 => 1.12,
        _ => 1.0,
    }
}

/// Veterans (soldiers who came through a battle, see World::promote_veterans) have more hit points than their kind starts with, and hit a little harder.
pub const VET_HP: f32 = 1.15;
pub const VET_DMG: f32 = 1.10;
pub(crate) fn is_veteran(u: &Unit) -> bool { u.boss == 0 && (u.kind as usize) < NK && u.maxhp > UNITS[u.kind as usize].hp + 0.01 }
pub(crate) fn rank(u: &Unit) -> f32 { if is_veteran(u) { VET_DMG } else { 1.0 } }

/// How shaken a soldier is: 0 calm, above `BREAK_AT` it may run. Hurt men, a side that is losing, being outnumbered or hit from behind shake it; a leader near (the lord for the defenders, the boss for the raiders) and a banner steady it.
pub(crate) const BREAK_AT: f32 = 0.45;
pub(crate) fn stress(b: &Battle, i: usize, hpf: f32, side_ratio: f32, steadied: f32) -> f32 {
    let u = &b.units[i];
    let (mut friends, mut foes, mut behind) = (0u32, 0u32, false);
    for (j, o) in b.units.iter().enumerate() {
        if j == i || !o.alive { continue; }
        let (dx, dy) = (o.x - u.x, o.y - u.y);
        let d2 = dx * dx + dy * dy;
        if d2 > 81.0 { continue; }
        if o.side == u.side { friends += 1; } else {
            foes += 1;
            if d2 > 0.01 && dx * u.face.cos() + dy * u.face.sin() < -0.3 * d2.sqrt() { behind = true; }
        }
    }
    let crowd = (foes as f32 / (friends as f32 + 1.0) - 1.0).clamp(0.0, 2.0) * 0.1;
    (1.0 - hpf).clamp(0.0, 1.0) * 0.5 + (0.7 - side_ratio).max(0.0) * 1.2 + crowd + if behind { 0.12 } else { 0.0 } - steadied
}
pub(crate) fn break_chance(stress: f32) -> f32 { if stress > BREAK_AT { (0.01 + (stress - BREAK_AT) * 0.12).min(0.06) } else { 0.0 } }

/// Reward attacks from behind the defender's facing. Cavalry get the larger bonus.
pub(crate) fn rear_attack(u: &Unit, target: &Unit) -> f32 {
    let (x, y) = (u.x - target.x, u.y - target.y);
    let distance = x.hypot(y);
    if distance > 0.05 && x * target.face.cos() + y * target.face.sin() < -0.55 * distance {
        match u.kind { 3 => 1.45, 1 => 1.15, _ => 1.25 }
    } else { 1.0 }
}

/// A braced spearman must reach the hold point and face the incoming blow.
pub(crate) fn braced_against(b: &Battle, spear: &Unit, attacker: &Unit) -> bool {
    if spear.kind != 0 || spear.boss != 0 || spear.wading || spear.soak > 0.0 { return false; }
    let order = b.tactics.order_for(spear, false);
    if order.mode != HOLD || (spear.x - order.x).hypot(spear.y - order.y) > 6.0 { return false; }
    let (dx, dy) = (attacker.x - spear.x, attacker.y - spear.y);
    dx * spear.face.cos() + dy * spear.face.sin() > 0.45 * dx.hypot(dy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_glance_off_plate_and_swords_cut_armour() {
        let archer = Unit::new(1, 1, 0.0, 0.0, 0.0);
        let sword = Unit::new(1, 2, 0.0, 0.0, 0.0);
        let (light, heavy) = (Unit::new(0, 1, 1.0, 0.0, 0.0), Unit::new(0, 2, 1.0, 0.0, 0.0));
        assert!(counter(&archer, &light) > 1.0 && counter(&archer, &heavy) < 1.0);
        assert!(counter(&sword, &heavy) > 1.0 && counter(&sword, &light) == 1.0);
    }

    #[test]
    fn a_hurt_side_in_trouble_shakes_a_soldier_and_a_leader_steadies_him() {
        let w = World::new(1, 0, 0);
        let mut b = Battle { units: vec![Unit::new(1, 0, 0.0, 0.0, 0.0), Unit::new(0, 0, 3.0, 0.0, 0.0), Unit::new(0, 0, 0.0, 3.0, 0.0)], ..w.battle.clone().unwrap_or_else(|| { let mut w = World::new(1337, 0, 0); assert!(w.begin_battle([1, 0, 0, 0, 0, 0], 0.0, 42)); w.battle.take().unwrap() }) };
        b.units.truncate(3);
        let calm = stress(&b, 0, 1.0, 1.0, 0.0);
        let shaken = stress(&b, 0, 0.3, 0.3, 0.0);
        assert!(shaken > calm && break_chance(shaken) > 0.0 && break_chance(calm) == 0.0);
        assert!(stress(&b, 0, 0.3, 0.3, 0.3) < shaken);
    }

    #[test]
    fn veterans_are_told_apart_by_their_extra_hit_points() {
        let mut u = Unit::new(0, 0, 0.0, 0.0, 0.0);
        assert!(!is_veteran(&u) && rank(&u) == 1.0);
        u.maxhp *= VET_HP; u.hp = u.maxhp;
        assert!(is_veteran(&u) && rank(&u) == VET_DMG);
    }

    #[test]
    fn attacks_from_behind_and_armor_change_damage_when_a_blow_lands() {
        let mut w = World::new(1337, 0, 0);
        assert!(w.begin_battle([1, 0, 0, 0, 0, 0], 0.0, 42));
        let mut b = w.battle.take().unwrap();
        let target = Unit::new(0, 2, 20.0, 20.0, 0.0);
        let mut rider = Unit::new(1, 3, 22.0, 20.0, std::f32::consts::PI);
        assert_eq!(rear_attack(&rider, &target), 1.0);
        rider.x = 18.0;
        assert_eq!(rear_attack(&rider, &target), 1.45);
        b.units = vec![target, rider];
        b.tactics.tech[0] = PADDED_ARMOR | MAIL_ARMOR;
        let hp = b.units[0].hp;
        b.tactics.strikes.push(Strike { attacker: 1, target: 0, at: 1.0, dmg: 20.0, x: 20.0, y: 20.0, reach: 3.0, kind: 0, splash: 0.0 });
        b.units.insert(1, Unit::new(0, 0, 22.0, 20.0, 0.0));
        b.tactics.strikes[0].attacker = 2;
        b.tactics.strikes.push(Strike { attacker: 2, target: 1, ..b.tactics.strikes[0] });
        b.remove_unit(1);
        assert_eq!(b.tactics.strikes.len(), 1);
        assert_eq!(b.tactics.strikes[0].attacker, 1);
        World::battle_strikes(&mut b);
        assert_eq!(b.units[0].hp, hp);
        b.t = 1.0;
        World::battle_strikes(&mut b);
        assert!((b.units[0].hp - (hp - 9.2)).abs() < 0.01);
        assert!(b.tactics.strikes.is_empty());
    }

    #[test]
    fn deployment_gives_time_to_order_and_bracing_protects_the_front() {
        let mut w = World::new(1337, 0, 0);
        assert_eq!(w.flatten(70, 6.0), 0);
        assert!(w.begin_battle([0, 0, 0, 1, 0, 0], 0.0, 42));
        let b = w.battle.as_mut().unwrap();
        let mut spear = Unit::new(0, 0, 20.0, 20.0, 0.0);
        spear.from_army = true;
        b.units = vec![spear, Unit::new(1, 3, 22.4, 20.0, std::f32::consts::PI)];
        b.start_side = [1, 1];
        assert!(w.battle_order(0, 0, HOLD, 20.0, 20.0));
        assert!(w.battle_order(42, 2, FLANK, 22.4, 20.0));
        for _ in 0..24 { w.battle_substep(); }
        let b = w.battle.as_mut().unwrap();
        assert!(b.tactics.strikes.is_empty() && b.units.iter().all(|u| u.hp == u.maxhp));
        assert!(braced_against(b, &b.units[0], &b.units[1]));
        b.units[1].x = 18.0;
        assert!(!braced_against(b, &b.units[0], &b.units[1]));
        for _ in 0..8 { w.battle_substep(); }
        assert!(w.battle_active(), "a contact fight lasts beyond opening swings");
    }

    #[test]
    fn armoury_research_and_side_specific_orders_survive_a_checkpoint() {
        let mut w = World::new(1337, 0, 0);
        w.stock = [30_000; N_RES];
        assert_eq!(w.military_research(0), -35, "the armoury's studies are made at the library");
        assert!(w.place(BARRACKS, -20, 16, 0) >= 0);
        assert_eq!(w.military_research(0), -35, "a barracks alone does not do");
        let library = w.place(LIBRARY, 20, 16, 0);
        assert!(library >= 0);
        w.buildings[library as usize].tier = 2;
        assert_eq!(w.military_research(1), -3);
        assert_eq!(w.military_research(0), 0);
        assert_eq!(w.military_research(1), 0);
        assert_eq!(w.military_research(3), 0);
        w.army_set_bridge_shortcuts(true);
        assert!(w.start_raid_equipped(0.0, &[2, 1, 0, 1, 0, 0], 23, CAVALRY_TACK));
        assert!(!w.battle_order(22, 4, HOLD, 15.0, 17.0));
        assert!(w.battle_order(23, 2, FOCUS, 24.0, 20.0));
        assert!(w.battle_order(0, 4, FALL_BACK, 10.0, 23.0));
        let restored = world_restore(&w.snapshot()).unwrap();
        assert_eq!(restored.state_hash(), w.state_hash());
        assert_eq!(restored.military_tech(), PADDED_ARMOR | MAIL_ARMOR | FIRE_ARROWS);
        assert!(restored.army_bridge_shortcuts());
        let tactics = restored.battle.unwrap().tactics;
        assert_eq!(tactics.tech[1], CAVALRY_TACK);
        assert_eq!(tactics.orders[1][2].mode, FOCUS);
        assert_eq!(tactics.orders[0][0].mode, FALL_BACK);
    }
}

#[wasm_bindgen]
impl World {
    pub fn military_tech(&self) -> u16 { self.military_tech }

    /// Make a study at a library of the tier it needs (every study, the armoury's too, is made there since rules revision 4).
    /// 0 success, -1 invalid or already known, -2 (a study at the barracks: none since revision 4) the barracks is not good enough,
    /// -3 a study it needs first, -6 resources, -35 no library good enough.
    pub fn military_research(&mut self, id: u8) -> i32 {
        let Some(&(_, _, tier, prereq, cost, at)) = UPGRADES.get(id as usize) else { return -1 };
        let bit = 1u16 << id;
        if self.military_tech & bit != 0 { return -1; }
        let place = if at == AT_BARRACKS { BARRACKS } else { LIBRARY };
        if !self.buildings.iter().any(|b| b.kind == place && b.hp > 0.0 && b.tier >= tier) { return if at == AT_BARRACKS { -2 } else { -35 }; }
        if self.military_tech & prereq != prereq { return -3; }
        if !self.can_afford(cost) { return -6; }
        self.pay(cost);
        self.military_tech |= bit;
        if let Some(b) = &mut self.battle { b.tactics.tech[0] = self.military_tech; }
        0
    }

    pub fn army_bridge_shortcuts(&self) -> bool { self.auto_bridge }
    pub fn army_set_bridge_shortcuts(&mut self, on: bool) { self.auto_bridge = on; }

    /// Give a regiment of the local army an order. A nonzero tag controls the matching player attack.
    pub fn battle_order(&mut self, tag: i32, group: u8, mode: u8, x: f32, y: f32) -> bool {
        if mode > DEFENSIVE || (group as usize) > GROUPS || ((1..=FLANK).contains(&mode) && !Self::infrastructure_in_bounds(x, y)) { return false; }
        let Some(b) = self.battle.as_mut() else { return false };
        if b.bought || (tag != 0 && (tag != b.tag || b.lair >= 0)) { return false; }
        let side = usize::from(tag != 0);
        let order = if mode == 0 { Order::default() } else if mode >= AGGRESSIVE { Order { mode, x: 0.0, y: 0.0 } } else { Order { mode, x: (x * 8.0).round() / 8.0, y: (y * 8.0).round() / 8.0 } };
        if group as usize == GROUPS { b.tactics.orders[side].fill(order); }
        else { b.tactics.orders[side][group as usize] = order; }
        self.co_group_order(side, group, mode);
        true
    }

    /// Current modes for infantry, archers, cavalry and siege, in that order.
    pub fn battle_orders(&self, tag: i32) -> Vec<u8> {
        let Some(b) = &self.battle else { return vec![]; };
        if tag != 0 && (tag != b.tag || b.lair >= 0) { return vec![]; }
        b.tactics.orders[usize::from(tag != 0)].iter().map(|o| o.mode).collect()
    }

    /// The army roster for the command screen: for each side (0 defenders, 1 attackers) and each soldier kind (0..N_UNITS), `ROSTER_STRIDE` numbers laid out as
    /// [alive, hit points, most hit points, running away, steady after rallying, veterans, morale 0..1]. Index (side * N_UNITS + kind) * ROSTER_STRIDE.
    pub fn battle_roster(&self) -> Vec<f32> {
        let mut out = vec![0.0f32; 2 * N_UNITS * ROSTER_STRIDE];
        let Some(b) = &self.battle else { return vec![]; };
        let mut left = [0u32; 2]; for u in b.units.iter().filter(|u| u.alive) { left[u.side as usize] += 1; }
        for (i, u) in b.units.iter().enumerate().filter(|(_, u)| u.alive && (u.kind as usize) < N_UNITS) {
            let ratio = left[u.side as usize] as f32 / b.start_side[u.side as usize].max(1) as f32;
            let r = b.rout.get(i).copied().unwrap_or(0.0);
            let st = unit_stat(u);
            let morale = if r > 0.0 { 0.0 } else { (1.0 - tactics::stress(b, i, (u.hp / st.hp).min(1.0), ratio, 0.0)).clamp(0.0, 1.0) };
            let o = (u.side as usize * N_UNITS + u.kind as usize) * ROSTER_STRIDE;
            out[o] += 1.0; out[o + 1] += u.hp.max(0.0); out[o + 2] += u.maxhp;
            if r > 0.0 { out[o + 3] += 1.0; } else if r < 0.0 { out[o + 4] += 1.0; }
            if tactics::is_veteran(u) { out[o + 5] += 1.0; }
            out[o + 6] += morale;
        }
        for chunk in out.chunks_mut(ROSTER_STRIDE) { if chunk[0] > 0.0 { chunk[6] /= chunk[0]; } }
        out
    }

    /// Active orders on the requesting player's side: [group, mode, x, z] per order.
    pub fn battle_order_points(&self, tag: i32) -> Vec<f32> {
        let Some(b) = &self.battle else { return vec![]; };
        if b.bought || (tag != 0 && (tag != b.tag || b.lair >= 0)) { return vec![]; }
        b.tactics.orders[usize::from(tag != 0)].iter().enumerate().filter(|(_, o)| (1..=FLANK).contains(&o.mode))
            .flat_map(|(group, o)| [group as f32, o.mode as f32, o.x, o.y]).collect()
    }
}

impl World {
    /// Apply committed hits at contact or after the visual arrow flight. A wind-up can be dodged or interrupted.
    pub(crate) fn battle_strikes(b: &mut Battle) {
        let mut strikes = std::mem::take(&mut b.tactics.strikes);
        strikes.retain(|s| {
            if s.at > b.t { return true; }
            let target = &b.units[s.target];
            let attacker = &b.units[s.attacker];
            if s.kind == 0 && (!attacker.alive || (attacker.x - target.x).hypot(attacker.y - target.y) > s.reach) { return false; }
            let (tx, ty, side) = (target.x, target.y, target.side);
            if target.alive && (s.kind == 0 || (tx - s.x).hypot(ty - s.y) <= s.reach) {
                let brace = if s.kind == 0 && braced_against(b, target, attacker) { 0.7 } else { 1.0 };
                if s.kind == BOLT { Self::damage_pierce(b, s.target, s.dmg); } else { Self::damage_from(b, s.target, s.dmg * brace, s.kind == 2); }
            }
            if s.splash > 0.0 {
                for j in 0..b.units.len() {
                    let u = &b.units[j];
                    if u.alive && u.side == side && j != s.target && (u.x - s.x).hypot(u.y - s.y) < s.reach {
                        Self::damage_from(b, j, s.splash, true);
                    }
                }
            }
            false
        });
        b.tactics.strikes = strikes;
    }
}

#[cfg(test)]
mod stance_tests {
    use super::*;

    #[test]
    fn stances_need_no_point_and_change_what_a_group_deals_and_takes() {
        let mut w = World::new(1337, 0, 0);
        assert!(w.begin_battle([2, 0, 0, 0, 0, 0], 0.0, 0));
        assert!(w.battle_order(0, 4, AGGRESSIVE, 0.0, 0.0));
        assert!(w.battle_order(0, 0, DEFENSIVE, 1e9, 1e9), "a stance has no point to check");
        assert!(!w.battle_order(0, 0, DEFENSIVE + 1, 0.0, 0.0));
        assert!(!w.battle_order(0, 0, HOLD, 1e9, 1e9), "a position order still must be on the map");
        assert_eq!(w.battle_orders(0)[0], DEFENSIVE);
        assert!(w.battle_order_points(0).is_empty() || w.battle_order_points(0).chunks(4).all(|p| (1.0..=4.0).contains(&p[1])), "stances leave no pin on the field");
        assert!(stance_dealt(AGGRESSIVE) > 1.0 && stance_taken(AGGRESSIVE) > 1.0);
        assert!(stance_dealt(DEFENSIVE) < 1.0 && stance_taken(DEFENSIVE) < 1.0 && stance_nerve(DEFENSIVE) > 0.0);
    }
}

#[cfg(test)]
mod roster_tests {
    use super::*;

    #[test]
    fn the_roster_counts_each_side_and_kind_with_hit_points_and_morale() {
        let mut w = World::new(1337, 0, 0);
        w.army = [3, 0, 0, 0, 0, 0];
        assert!(w.battle_roster().is_empty());
        assert!(w.begin_battle([2, 1, 0, 0, 0, 0], 0.0, 0));
        let r = w.battle_roster();
        assert_eq!(r.len(), 2 * N_UNITS * ROSTER_STRIDE);
        let at = |side: usize, kind: usize| &r[(side * N_UNITS + kind) * ROSTER_STRIDE..][..ROSTER_STRIDE];
        assert_eq!(at(1, 0)[0], 2.0);
        assert_eq!(at(1, 1)[0], 1.0);
        assert!(at(0, 0)[0] >= 3.0, "the army and the hall guard stand");
        assert!(at(1, 0)[1] > 0.0 && at(1, 0)[1] <= at(1, 0)[2]);
        assert!(at(0, 0)[6] > 0.9, "fresh troops are steady: {}", at(0, 0)[6]);
        assert_eq!(at(1, 3)[0], 0.0);
    }
}
