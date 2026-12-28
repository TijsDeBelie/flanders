//! Builder allocation and the work performed on sites and tier upgrades.

use super::*;

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct BuildTime {
    pub enabled: bool,
    pub upgrades: Vec<UpgradeWork>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct UpgradeWork {
    pub building: usize,
    pub done: u32,
    pub workers: u32,
}

pub(crate) fn takes_time(kind: u8) -> bool {
    kind != SITE
        && !matches!(
            kind,
            ROAD | BRIDGE | DRAWBRIDGE | WALL | FENCE | GATE | PLAZA
        )
        && !is_edit(kind)
}

pub(crate) fn work_for(cost: &[Amount]) -> u32 {
    20 + 8 * cost
        .iter()
        .map(|&(_, quantity)| quantity.max(0) as u32)
        .sum::<u32>()
}

impl Building {
    pub(crate) fn size_kind(&self) -> u8 {
        if self.kind == SITE && self.mode != SITE {
            self.mode
        } else {
            self.kind
        }
    }

    pub(crate) fn foot(&self) -> f32 {
        footprint(self.size_kind(), self.tier)
    }
}

impl World {
    /// Change the rule for future work while applying a testing layout.
    pub fn set_build_time(&mut self, enabled: bool) {
        self.build_time.enabled = enabled;
    }

    /// Oldest sites receive the village's shared builders first.
    pub(crate) fn pending_work(&self) -> Vec<usize> {
        let mut sites: Vec<_> = self
            .buildings
            .iter()
            .enumerate()
            .filter(|(_, b)| b.kind == SITE && b.hp > 0.0 && b.burning <= 0.0)
            .map(|(i, _)| i)
            .collect();
        sites.sort_by_key(|&i| (self.buildings[i].born, i));
        sites.extend(self.build_time.upgrades.iter().filter_map(|upgrade| {
            let b = &self.buildings[upgrade.building];
            (b.hp > 0.0 && b.burning <= 0.0).then_some(upgrade.building)
        }));
        sites
    }

    pub(crate) fn reserve_builders(&self, workers: u32) -> (u32, Vec<(usize, u32)>) {
        if !self.build_time.enabled {
            return (workers, Vec::new());
        }
        let budget = (workers * 2 / 5).max(2).min(workers);
        let mut remaining = budget;
        let sites = self
            .pending_work()
            .into_iter()
            .map(|index| {
                let crew = remaining.min(4);
                remaining -= crew;
                (index, crew)
            })
            .collect();
        (workers - (budget - remaining), sites)
    }

    pub(crate) fn assign_builders(&mut self, mut crews: Vec<(usize, u32)>) {
        if !self.build_time.enabled {
            return;
        }
        for upgrade in &mut self.build_time.upgrades {
            upgrade.workers = 0;
        }
        for yard in self
            .buildings
            .iter()
            .filter(|b| b.kind == BUILDERS && b.staff > 0 && b.hp > 0.0 && b.burning <= 0.0)
        {
            let distance = |i: usize| {
                let at = &self.buildings[i];
                (at.x - yard.x).powi(2) + (at.y - yard.y).powi(2)
            };
            if let Some((_, crew)) = crews
                .iter_mut()
                .min_by(|a, b| distance(a.0).total_cmp(&distance(b.0)).then(a.0.cmp(&b.0)))
            {
                *crew += yard.staff;
            }
        }
        for (index, crew) in crews {
            let building = &mut self.buildings[index];
            if building.kind == SITE {
                building.staff = crew;
            } else if let Some(upgrade) = self
                .build_time
                .upgrades
                .iter_mut()
                .find(|work| work.building == index)
            {
                upgrade.workers = crew;
            }
        }
    }

    pub(crate) fn advance_build_work(&mut self) {
        if !self.build_time.enabled {
            return;
        }
        let mut complete = Vec::new();
        let pace = if self.mason_here() { 2 } else { 1 };   // (a master mason shows them how: happenings.rs)
        for (index, site) in self
            .buildings
            .iter_mut()
            .enumerate()
            .filter(|(_, b)| b.kind == SITE)
        {
            site.progress = site.progress.saturating_add(site.staff * pace);
            if site.progress >= work_for(DEFS[site.mode as usize].cost) {
                complete.push(index);
            }
        }
        for index in complete.iter().copied() {
            let (kind, x, y, rot) = {
                let site = &self.buildings[index];
                (site.mode, site.x, site.y, site.rot)
            };
            let pad_h = self.placement_height(kind, x, y, rot);
            let site = &mut self.buildings[index];
            site.kind = kind;
            site.progress = 0;
            site.status = if DEFS[kind as usize].cycle > 0 { 1 } else { 4 };
            site.born = self.tick as u32;
            site.hp = battle::max_hp(kind, 0);
            site.mode = 0;
            site.pad_h = pad_h;
            self.terrain_local(x, y, footprint(kind, 0) + 4.0);
            self.push_event(EV_BUILT, i32::from(kind), index as i32);
        }
        let mut finished_upgrades = Vec::new();
        self.build_time.upgrades.retain_mut(|upgrade| {
            upgrade.done = upgrade.done.saturating_add(upgrade.workers * pace);
            let b = &self.buildings[upgrade.building];
            let finished = upgrade.done >= work_for(&upgrade_cost_for(b.kind, b.tier + 1));
            if finished {
                finished_upgrades.push(upgrade.building);
            }
            !finished
        });
        for &index in &finished_upgrades {
            self.finish_upgrade(index);
            self.push_event(EV_BUILT, self.buildings[index].kind as i32, index as i32);
        }
        if !complete.is_empty() || !finished_upgrades.is_empty() {
            if !complete.is_empty() {
                self.terrain_bump_local();
            }
            self.after_change();
        }
    }

    pub(crate) fn placed_foot(&self, index: usize) -> f32 {
        let building = &self.buildings[index];
        if self
            .build_time
            .upgrades
            .iter()
            .any(|work| work.building == index)
        {
            footprint(building.kind, building.tier + 1)
        } else {
            building.foot()
        }
    }

    pub(crate) fn remove_building(&mut self, index: usize) -> Building {
        self.build_time.upgrades.retain_mut(|work| {
            if work.building == index {
                return false;
            }
            work.building -= usize::from(work.building > index);
            true
        });
        self.buildings.remove(index)
    }

    pub(crate) fn retain_buildings(&mut self, mut keep: impl FnMut(&Building) -> bool) {
        if self.build_time.upgrades.is_empty() {
            self.buildings.retain(keep);
            return;
        }
        let mut indices = Vec::with_capacity(self.buildings.len());
        let mut next = 0;
        self.buildings.retain(|b| {
            let kept = keep(b);
            indices.push(kept.then_some(next));
            next += usize::from(kept);
            kept
        });
        self.build_time.upgrades.retain_mut(|work| {
            if let Some(next) = indices[work.building] {
                work.building = next;
                true
            } else {
                false
            }
        });
    }

    pub(crate) fn validate_construction(&self) -> bool {
        if self.buildings.iter().any(|b| {
            b.kind == SITE
                && (!self.build_time.enabled
                    || b.tier != 0
                    || !takes_time(b.mode)
                    || b.progress >= work_for(DEFS[b.mode as usize].cost))
        }) {
            return false;
        }
        let mut seen = std::collections::BTreeSet::new();
        self.build_time.upgrades.iter().all(|upgrade| {
            self.build_time.enabled
                && seen.insert(upgrade.building)
                && self.buildings.get(upgrade.building).is_some_and(|b| {
                    takes_time(b.kind)
                        && b.tier < max_tier(b.kind)
                        && upgrade.done < work_for(&upgrade_cost_for(b.kind, b.tier + 1))
                })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn village() -> World {
        let mut world = World::new(1337, 0, 0);
        world.enable_build_time();
        world.flatten(80, 5.0);
        world.stock = [1000; N_RES];
        world
    }

    #[test]
    fn a_site_blocks_placement_and_becomes_a_house_at_the_same_index() {
        let mut world = village();
        let capacity = world.capacity();
        let site = world.place(HOUSE, 26, 12, 0) as usize;
        assert_eq!(site, 1);
        assert_eq!(world.buildings[site].kind, SITE);
        assert_eq!(world.capacity(), capacity);
        assert_eq!(world.can_place(HOUSE, 26, 12), -3);
        assert!(world.construction_status(site as u32)[4] > 0);
        for _ in 0..work_for(DEFS[HOUSE as usize].cost) {
            world.advance_build_work();
            if world.buildings[site].kind != SITE {
                break;
            }
        }
        assert_eq!(world.buildings[site].kind, HOUSE);
        assert_eq!(world.capacity(), capacity + 5);
        assert!(world.construction_status(site as u32).is_empty());
    }

    #[test]
    fn construction_round_trips_and_cancellation_refunds_all_materials() {
        let mut world = village();
        world.stock[cloth::FIRST_GOODS..].fill(0);   // (those make a layout of their own: cloth.rs)
        let before = world.stock[W as usize];
        let first = world.place(HOUSE, 26, 12, 0) as u32;
        let second = world.place(HOUSE, -26, 12, 0) as u32;
        assert_eq!(second, first + 1);
        world.step();
        let progress = world.construction_status(first);
        assert!(progress[2] > 0);
        assert_eq!(world.construction_status(second)[2], 0);
        assert_eq!(&world.snapshot()[..8], BUILD_TIME_SNAP_MAGIC);
        let mut restored = world_restore(&world.snapshot()).expect("restore construction");
        assert_eq!(restored.state_hash(), world.state_hash());
        assert_eq!(restored.construction_status(first), progress);
        world.step();
        restored.step();
        assert_eq!(restored.state_hash(), world.state_hash());
        assert!(restored.demolish(first));
        assert!(restored.demolish(first));
        assert_eq!(restored.stock[W as usize], before);
    }

    #[test]
    fn a_destroyed_site_leaves_no_ruin() {
        let mut world = village();
        let site = world.place(HOUSE, 26, 12, 0) as usize;
        world.buildings[site].hp = 0.0;
        world.collect_destroyed();
        assert_eq!(world.buildings.len(), 1);
        assert!(world.ruins.is_empty());
    }

    #[test]
    fn an_upgrade_keeps_its_building_after_an_earlier_index_is_removed() {
        let mut world = village();
        assert_eq!(world.place(HOUSE, 26, 12, 0), 1);
        assert_eq!(world.place(BUILDERS, -26, 12, 0), 2);
        for _ in 0..1000 {
            world.advance_build_work();
            if world.buildings[2].kind == BUILDERS {
                break;
            }
        }
        assert_eq!(world.buildings[2].kind, BUILDERS);
        assert_eq!(world.upgrade(2), 0);
        assert_eq!(world.buildings[2].tier, 0);
        assert_eq!(world.upgrade(2), -10);
        assert!(world.demolish(1));
        assert_eq!(world.construction_status(1)[1], 1);
        for _ in 0..1000 {
            world.advance_build_work();
            if world.buildings[1].tier > 0 {
                break;
            }
        }
        assert_eq!(world.buildings[1].tier, 1);
        assert!(world.construction_status(1).is_empty());
    }
}

#[wasm_bindgen]
impl World {
    /// New native villages opt into construction work. Older games keep instant building.
    pub fn enable_build_time(&mut self) {
        self.set_build_time(true);
    }

    pub fn build_time(&self) -> bool {
        self.build_time.enabled
    }

    /// Work a new building needs, in builder-seconds. Infrastructure is instant.
    pub fn build_work(&self, kind: u8) -> u32 {
        if self.build_time.enabled && takes_time(kind) {
            work_for(DEFS[kind as usize].cost)
        } else {
            0
        }
    }

    /// The kind whose footprint a building occupies, including sites.
    pub fn planned_kind(&self, index: u32) -> Option<u8> {
        self.buildings.get(index as usize).map(Building::size_kind)
    }

    /// [planned kind, target tier, work done, work required, workers], or empty.
    pub fn construction_status(&self, index: u32) -> Vec<u32> {
        let index = index as usize;
        let Some(b) = self.buildings.get(index) else {
            return vec![];
        };
        if b.kind == SITE {
            return vec![
                b.mode.into(),
                0,
                b.progress,
                work_for(DEFS[b.mode as usize].cost),
                b.staff,
            ];
        }
        self.build_time
            .upgrades
            .iter()
            .find(|work| work.building == index)
            .map_or_else(Vec::new, |upgrade| {
                let tier = b.tier + 1;
                vec![
                    b.kind.into(),
                    tier.into(),
                    upgrade.done,
                    work_for(&upgrade_cost_for(b.kind, tier)),
                    upgrade.workers,
                ]
            })
    }
}
