//! Work that a village will need soon, done on another thread. When something is built the path network, the grids that armies march over and the invisible paths to every
//! other village are worked out again: most of a second with a few neighbours, and the game stood still for it. A copy of the village does it now, and hands over what it
//! found. Every part says which village it was worked out for, and is used only when the village still looks exactly like that: so this decides when the work is done, never
//! what comes out.
use super::*;

/// What a copy of a village worked out (see `World::look_ahead`).
pub struct Ahead { of: u64, links: Vec<Vec<(f32, f32)>>, copy: World }

/// The invisible path to a village that is still to come, as a copy worked it out (see `World::path_to`): for which village, before and after a ruin made room.
pub struct FirstPath { from: u64, of: u64, to: (f32, f32), path: Vec<(f32, f32)>, copy: World }

impl World {
    /// Which village the invisible paths were worked out for: all they depend on, and the paths there were.
    pub(crate) fn links_key(&self, stamp: u64) -> u64 {
        let mut h = stamp.rotate_left(7) ^ 0x9e37_79b9_7f4a_7c15;
        let mut mix = |v: u64| { h ^= v; h = h.wrapping_mul(0x100_0000_01b3); };
        for pl in &self.links { mix(pl.len() as u64); for q in pl { mix(q.0.to_bits() as u64); mix(q.1.to_bits() as u64); } }
        h
    }

    /// The number of the village whose paths have to be worked out again; none when they are right, when they were worked out ahead already, and during a battle.
    pub fn paths_due(&mut self) -> Option<u64> {
        if self.links.is_empty() || self.buildings.is_empty() || self.battle.is_some() { return None; }
        let stamp = self.links_free_stamp();
        if stamp == self.link_stamp.get() { return None; }
        let key = self.links_key(stamp);
        (self.links_ahead.as_ref().map(|(of, _)| *of) != Some(key)).then_some(key)
    }

    /// Whether the next step is one that brings the paths up to date (see `refresh_links`).
    pub fn paths_next_step(&self) -> bool { (self.tick + 1) % 8 == 0 }

    /// Works out the paths and grids of this village as it stands: for a copy, on another thread.
    pub fn look_ahead(mut self) -> Ahead {
        let stamp = self.links_free_stamp();
        let of = self.links_key(stamp);
        let links = self.links_again();
        // (what is asked for next: the network and the grids with the new paths in them)
        self.links = links.clone();
        self.link_stamp.set(stamp);
        self.rebuild_roads();
        self.warm();
        Ahead { of, links, copy: self }
    }

    /// The network and the grids of the village as it stands, so that nobody has to wait for them.
    pub fn warm(&self) { self.net(); self.ov(); self.obst(); }

    /// Takes over what a copy of this village worked out.
    pub fn take_ahead(&mut self, ahead: Ahead) {
        let Ahead { of, links, copy } = ahead;
        self.links_ahead = Some((of, links));
        self.take_grids(copy);
    }

    fn take_grids(&mut self, copy: World) {
        self.net_base = copy.net_base; self.ov_cache = copy.ov_cache; self.mem_cache = copy.mem_cache;
        self.ground_cache = copy.ground_cache; self.height_cache = copy.height_cache; self.march_heights = copy.march_heights;
    }

    /// Works out the invisible path to a village that is still to come, perhaps in the place of the one at `gone`: for a copy, on another thread. None without a dry way.
    pub fn path_to(mut self, gone: Option<(f32, f32)>, tx: f32, ty: f32) -> Option<FirstPath> {
        let from = self.links_free_stamp();
        if let Some((x, y)) = gone { self.unlink_village(x, y); }
        let of = self.links_free_stamp();
        if self.link_exists(tx, ty) || self.link_village(tx, ty) != 0 { return None; }
        self.warm();
        Some(FirstPath { from, of, to: (tx, ty), path: self.links.last()?.clone(), copy: self })
    }

    /// Whether the village still looks as it did for this path.
    pub fn is_as_for(&mut self, first: &FirstPath) -> bool { self.links_free_stamp() == first.from }

    /// `link_village` with the path that a copy worked out; false, and nothing done, when the village has changed since.
    pub fn link_ahead(&mut self, first: FirstPath) -> bool {
        let FirstPath { of, to, path, copy, .. } = first;
        if self.links.len() >= 24 || self.link_exists(to.0, to.1) || self.links_free_stamp() != of { return false; }
        self.links.push(path);
        self.take_grids(copy);
        self.link_stamp.set(of);
        if !self.defer_roads { self.rebuild_roads(); }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linked() -> World {
        let mut w = World::new(1337, 0, 0);
        w.cheat(3, 0, 0); w.cheat(1, 0, 0);
        let (x, y) = terrain::sites(1337).into_iter().find(|&(x, y)| (300.0..900.0).contains(&x.hypot(y)) && w.link_village(x, y) == 0).expect("a neighbour within reach");
        assert!(w.link_exists(x, y));
        w
    }
    fn build(w: &mut World) {
        let at = (20..90).step_by(5).flat_map(|r| (0..12).map(move |a| { let a = a as f32 * 0.5236; ((r as f32 * a.cos()) as i32, (r as f32 * a.sin()) as i32) }));
        assert!(at.into_iter().any(|(x, y)| w.can_place(HOUSE, x, y) == 0 && w.place(HOUSE, x, y, 0) >= 0), "room for a house");
    }

    #[test]
    fn a_village_can_go_to_another_thread() { fn sends<T: Send + 'static>() {} sends::<World>(); sends::<Ahead>(); }

    #[test]
    fn paths_worked_out_ahead_are_the_same_paths() {
        let mut plain = linked();
        while plain.tick % 8 != 1 { plain.step(); }
        assert_eq!(plain.paths_due(), None);
        build(&mut plain);
        let mut ahead = plain.clone();
        let due = ahead.paths_due();
        assert!(due.is_some());
        let copy = ahead.clone();
        ahead.take_ahead(std::thread::spawn(move || copy.look_ahead()).join().unwrap());
        assert_eq!(ahead.paths_due(), None, "once is enough");
        for _ in 0..24 { plain.step(); ahead.step(); assert_eq!(plain.state_hash(), ahead.state_hash()); }
        assert!(plain.links == ahead.links && plain.roads == ahead.roads && ahead.links_ahead.is_none());
    }

    #[test]
    fn the_first_path_worked_out_ahead_is_the_same_path() {
        let mut plain = linked();
        build(&mut plain);
        let old = *plain.links[0].last().unwrap();
        let to = terrain::sites(1337).into_iter().find(|&(x, y)| x.hypot(y) < 1100.0 && !plain.link_exists(x, y) && plain.clone().link_village(x, y) == 0).expect("another neighbour");
        for gone in [None, Some(old)] {
            let (mut now, mut ahead) = (plain.clone(), plain.clone());
            let copy = ahead.clone();
            let first = std::thread::spawn(move || copy.path_to(gone, to.0, to.1)).join().unwrap().expect("a dry way");
            assert!(ahead.is_as_for(&first));
            if let Some((x, y)) = gone { assert!(now.unlink_village(x, y) && ahead.unlink_village(x, y)); }
            assert_eq!(now.link_village(to.0, to.1), 0);
            assert!(ahead.link_ahead(first));
            for _ in 0..24 { assert!(now.state_hash() == ahead.state_hash() && now.links == ahead.links && now.roads == ahead.roads); now.step(); ahead.step(); }
        }
        // (somebody built in the meantime)
        let first = plain.clone().path_to(None, to.0, to.1).unwrap();
        build(&mut plain);
        assert!(!plain.is_as_for(&first) && !plain.link_ahead(first) && !plain.link_exists(to.0, to.1));
    }

    #[test]
    fn paths_of_a_village_that_changed_since_are_not_used() {
        let mut plain = linked();
        while plain.tick % 8 != 1 { plain.step(); }
        build(&mut plain);
        let mut late = plain.clone();
        let old = late.clone().look_ahead();
        build(&mut plain); build(&mut late);
        late.take_ahead(old);
        assert!(late.paths_due().is_some(), "it has to be done again");
        for _ in 0..16 { plain.step(); late.step(); }
        assert!(plain.state_hash() == late.state_hash() && plain.links == late.links);
    }
}
