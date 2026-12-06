//! Optional objectives for announced bandit raids. The raid can still be fought to its usual
//! conclusion if the objective is lost. Player sieges and boss encounters use their own rules.
use super::*;
use crate::military::Battle;

const GATE_SECS: f32 = 55.0;
const CARAVAN_SECS: f32 = 42.0;
const CAPTURE_SECS: f32 = 7.0;
const WAGON_REACH: f32 = 8.0;
pub(crate) const DEFEND_REACH: f32 = 11.0;
/// A field army of the village standing this near the wagon when raiders come joins the fight by itself and guards it (see battle::defence_step).
pub(crate) const GUARD_REACH: f32 = 22.0;
const RESCUE_GRAIN: i32 = 45;

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Kind { Gate = 1, Caravan = 2 }

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(crate) struct RaidObjective {
    pub kind: Kind,
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
    pub lost: bool,
}

impl RaidObjective {
    fn limit(self) -> f32 { match self.kind { Kind::Gate => GATE_SECS, Kind::Caravan => CARAVAN_SECS } }

    pub(crate) fn flat(self, combat_time: f32) -> Vec<f32> {
        let limit = self.limit();
        vec![self.kind as u8 as f32, self.x, self.y, (limit - combat_time).max(0.0), self.pressure / CAPTURE_SECS, self.lost as u8 as f32]
    }

    pub(crate) fn held(self, battle_time: f32) -> bool {
        !self.lost && battle_time >= battle::DEPLOY_SECS + self.limit()
            && (self.kind == Kind::Gate || self.pressure == 0.0)
    }

    pub(crate) fn valid(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.x.abs() <= MAP_LIMIT && self.y.abs() <= MAP_LIMIT
            && (0.0..=CAPTURE_SECS).contains(&self.pressure)
    }

    pub(crate) fn hash(self, mix: &mut dyn FnMut(u64)) {
        mix(self.kind as u8 as u64);
        for v in [self.x, self.y, self.pressure] { mix(v.to_bits() as u64); }
        mix(self.lost as u64);
    }
}

impl World {
    pub(crate) fn warned_raid_objective(&self) -> Option<RaidObjective> {
        if self.raid_warning_boss { return None; }
        let angle = self.raid_warning_angle;
        let (x, y) = (self.ox as f32, self.oy as f32);
        let (dy, dx) = angle.sin_cos();
        let approach = |bx: f32, by: f32| (bx - x) * dx + (by - y) * dy;
        let objective = |kind, x, y| Some(RaidObjective { kind, x, y, pressure: 0.0, lost: false });
        if self.raid_warning_rf < 0.55 {
            let gate = self.buildings.iter().filter(|b| b.kind == GATE && b.hp > 0.0 && approach(b.x, b.y) >= 0.0)
                .max_by(|a, b| approach(a.x, a.y).total_cmp(&approach(b.x, b.y)));
            if let Some(g) = gate { return objective(Kind::Gate, g.x, g.y); }
        }
        if self.raid_warning_rf >= 0.82 { return None; }
        // Look for a dry staging area within the town approaches even if the road network is new.
        for radius in [26.0, 34.0, 19.0] {
            for offset in [0.0, 0.55, -0.55, 1.1, -1.1] {
                let (dy, dx) = (angle + offset).sin_cos();
                let (px, py) = (x + radius * dx, y + radius * dy);
                if !Self::infrastructure_in_bounds(px, py) || self.buildings.iter().any(|b| {
                    !is_edit(b.kind) && b.kind != ROAD && (b.x - px).hypot(b.y - py) < footprint(b.kind, b.tier) + 4.0
                }) { continue; }
                if [(0.0, 0.0), (2.0, 0.0), (-2.0, 0.0), (0.0, 2.0), (0.0, -2.0)].into_iter().all(|(ox, oy)| {
                    let (ax, ay) = (px + ox, py + oy);
                    !self.ground_is_wet(ax, ay, self.height_at(ax, ay))
                        && (self.height_at(ax, ay) - self.height_at(px, py)).abs() < 1.3
                }) { return objective(Kind::Caravan, px, py); }
            }
        }
        None
    }

    pub(crate) fn gate_objective_index(&self, o: RaidObjective) -> Option<usize> {
        self.buildings.iter().position(|g| g.kind == GATE && g.x == o.x && g.y == o.y && g.hp > 0.0)
    }

    pub(crate) fn raid_objective_step(&mut self, b: &mut Battle, dt: f32) {
        let Some(mut o) = b.objective.filter(|o| !o.lost && !b.bought) else { return };
        if o.kind == Kind::Gate {
            o.lost = self.gate_objective_index(o).is_none();
        } else if b.t > battle::DEPLOY_SECS {
            let near = |side, radius| b.units.iter().enumerate().any(|(i, u)| {
                u.alive && !u.escaped && !u.wading && u.side == side && b.rout.get(i).copied().unwrap_or(0.0) <= 0.0
                    && (u.x - o.x).powi(2) + (u.y - o.y).powi(2) < radius * radius
            });
            if near(1, WAGON_REACH) && !near(0, DEFEND_REACH) { o.pressure = (o.pressure + dt).min(CAPTURE_SECS); }
            else { o.pressure = (o.pressure - dt * 0.5).max(0.0); }
            o.lost = o.pressure >= CAPTURE_SECS;
        }
        if o.lost { self.push_event(EV_RAID_OBJECTIVE, o.kind as i32, 0); }
        b.objective = Some(o);
    }

    pub(crate) fn reward_raid_objective(&mut self, o: RaidObjective) {
        let grain = if o.kind == Kind::Caravan {
            let before = self.stock[GR as usize];
            self.gain(ledger::EX_OTHER, GR, RESCUE_GRAIN, self.storage_cap());
            self.stock[GR as usize] - before
        } else { 0 };
        self.push_event(EV_RAID_OBJECTIVE, o.kind as i32, grain + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::military::Unit;

    fn village() -> World {
        let mut w = World::new(1337, 0, 0);
        w.stock = [2000; N_RES];
        assert_eq!(w.flatten(64, 6.0), 0);
        w.raid_warning_angle = 0.0;
        w.raid_warning_ticks = 1;
        w
    }

    #[test]
    fn the_announced_gate_can_be_held_or_lost_without_ending_the_fight() {
        let mut w = village();
        w.raid_warning_rf = 0.2;
        assert!(w.place(WALL, 24, 0, 0) >= 0);
        let gate = w.place(GATE, 30, 0, 0);
        assert!(gate >= 0, "gate placement returned {gate}");
        let warning = w.raid_objective();
        assert_eq!(&warning[..3], &[1.0, 30.0, 0.0]);
        w.step();
        assert_eq!(&w.raid_objective()[..3], &warning[..3]);

        let mut breached = world_restore(&w.snapshot()).unwrap();
        assert_eq!(breached.state_hash(), w.state_hash());
        breached.buildings[gate as usize].hp = 0.0;
        breached.battle_substep();
        assert!(breached.battle_active());
        assert_eq!(breached.raid_objective()[5], 1.0);

        w.battle.as_mut().unwrap().t = battle::DEPLOY_SECS + GATE_SECS - 0.25;
        w.battle_substep();
        assert!(!w.battle_active());
        assert_eq!(w.last_report()[1], 1);
        assert!(w.take_events().chunks_exact(4).any(|e| e[..3] == [EV_RAID_OBJECTIVE, 1, 1]));
    }

    #[test]
    fn soldiers_recover_a_contested_wagon_and_a_successful_escort_brings_grain() {
        let mut w = village();
        w.raid_warning_rf = 0.65;
        let [kind, x, y, ..] = w.raid_objective()[..] else { panic!("no wagon in the warning") };
        assert_eq!(kind, 2.0);
        w.step();
        let mut b = w.battle.take().unwrap();
        b.t = battle::DEPLOY_SECS + 1.0;
        b.units = vec![Unit::new(1, 0, x, y, 0.0), Unit::new(0, 0, x - 20.0, y, 0.0)];
        for _ in 0..16 { w.raid_objective_step(&mut b, 0.25); }
        assert!(b.objective.unwrap().pressure > 0.0);
        assert!(!b.objective.unwrap().held(battle::DEPLOY_SECS + CARAVAN_SECS));
        b.units[1].x = x - 7.0;
        for _ in 0..32 { w.raid_objective_step(&mut b, 0.25); }
        assert_eq!(b.objective.unwrap().pressure, 0.0);

        let mut seized = b.clone();
        seized.units[1].x = x - 20.0;
        for _ in 0..28 { w.raid_objective_step(&mut seized, 0.25); }
        assert!(seized.objective.unwrap().lost);

        w.stock[GR as usize] = 1;
        b.t = battle::DEPLOY_SECS + CARAVAN_SECS - 0.25;
        w.battle = Some(b);
        w.battle_substep();
        assert!(!w.battle_active());
        assert_eq!(w.stock[GR as usize], 1 + RESCUE_GRAIN);
    }

    /// The case a player reported: an army marched to the wagon and made camp there, and the raiders walked past it, took the wagon and burned the village.
    /// An army camped by the wagon joins the fight by itself, takes posts round the wagon and keeps it; one camped far off stays out of it.
    #[test]
    fn an_army_camped_by_the_wagon_joins_by_itself_and_keeps_it() {
        let run = |at: f32| {
            let mut w = village();
            w.raid_warning_rf = 0.65;
            let [kind, x, y, ..] = w.raid_objective()[..] else { panic!("no wagon in the warning") };
            assert_eq!(kind, 2.0);
            w.army = [8, 6, 0, 4, 0, 0];
            let id = w.det_form(&[8, 6, 0, 4, 0, 0]);
            assert!(id > 0);
            let d = w.dets.iter_mut().find(|d| d.id == id).unwrap();
            let (dx, dy) = (x - w.ox as f32, y - w.oy as f32); let l = dx.hypot(dy);
            (d.x, d.y) = (x + dx / l * at, y + dy / l * at);   // out beyond the wagon, on the raiders' side
            w.step();
            assert!(w.battle_active());
            let mut joined = false; let mut guards = 0;
            for _ in 0..400 {
                w.step(); w.stock[GR as usize] = 2000;
                let Some(b) = &w.battle else { break };
                if b.units.iter().any(|u| u.det == id) { joined = true; }
                guards = guards.max(b.units.iter().filter(|u| u.det == id && u.alive && u.held && (u.hx - x).hypot(u.hy - y) < DEFEND_REACH).count());
            }
            (joined, guards, w.take_events().chunks_exact(4).any(|e| e[..3] == [EV_RAID_OBJECTIVE, 2, 0]))
        };
        let (joined, guards, lost) = run(6.0);
        assert!(joined && guards >= 10, "the army by the wagon joined and posted guards round it ({guards})");
        assert!(!lost, "with the army guarding it the wagon is not taken");
        let (joined, _, _) = run(140.0);
        assert!(!joined, "an army camped far from the fight stays out of it");
    }


    /// The same player: the knights of the army had got to the wagon while the soldiers were still on the road. Only the part of a marching army that has come to the fight
    /// goes in: the knights at once, the soldiers when they arrive; nobody waits for a button, and nobody far off is pulled in.
    #[test]
    fn the_part_of_a_marching_army_that_has_arrived_joins_and_the_rest_when_it_comes() {
        let mut w = village();
        w.raid_warning_rf = 0.65;
        let [_, x, y, ..] = w.raid_objective()[..] else { panic!("no wagon") };
        w.raid_warning_ticks = 0;   // (held back: the raid starts once the knights are there)
        w.army = [14, 0, 0, 5, 0, 0];
        let id = w.det_form(&[14, 0, 0, 5, 0, 0]);
        let i = w.dets.iter().position(|d| d.id == id).unwrap();
        let (dx, dy) = (x - w.ox as f32, y - w.oy as f32); let l = dx.hypot(dy);
        (w.dets[i].x, w.dets[i].y) = (w.ox as f32 - dx / l * 70.0, w.oy as f32 - dy / l * 70.0);   // camped on the far side of the village from the raiders
        assert_eq!(w.det_march(id, x, y, false, 0.0, 0.0), 0, "the army sets out for the wagon");
        for _ in 0..3 { w.step(); }
        // (a march keeps its knights beside the column, see `pace_caps`; the knights of an army held up on the road, or of one whose soldiers are slower, can still be there first:
        // here they are put near the end of their way while the soldiers are far off)
        let i = w.dets.iter().position(|d| d.id == id).unwrap();
        let g = w.dets[i].grp.iter_mut().find(|g| g.units[3] > 0).expect("the knights ride apart");
        let n = g.path.len();
        assert!(n >= 2);
        (g.x, g.y) = (g.path[n - 2].x, g.path[n - 2].y); g.wi = n - 1;
        let knights_there = |w: &World| w.dets.iter().find(|d| d.id == id).is_some_and(|d| d.grp.iter().any(|g| g.units[3] > 0 && (g.x - x).hypot(g.y - y) < 18.0) && (d.x - x).hypot(d.y - y) > 40.0);
        let mut ahead = false;
        for _ in 0..40 { w.step(); w.stock[GR as usize] = 2000; if knights_there(&w) { ahead = true; break; } }
        assert!(ahead, "the knights are at the wagon, the soldiers still on the road");
        w.raid_warning_rf = 0.65; w.raid_warning_ticks = 1;
        w.step();
        assert!(w.battle_active());
        let in_fight = |w: &World, kind: u8| w.battle.as_ref().map_or(0, |b| b.units.iter().filter(|u| u.det != 0 && u.kind == kind).count());
        w.step();
        assert_eq!(in_fight(&w, 3), 5, "the knights that are there joined");
        assert_eq!(in_fight(&w, 0), 0, "the soldiers still on the road did not");
        assert!(w.dets.iter().any(|d| d.units[0] == 14 && d.state != march::S_FIGHT), "the soldiers march on as an army of their own");
        let mut foot = 0;
        for _ in 0..300 { w.step(); w.stock[GR as usize] = 2000; if !w.battle_active() { break; } foot = foot.max(in_fight(&w, 0)); }
        assert_eq!(foot, 14, "the soldiers joined when they came");
    }

}
