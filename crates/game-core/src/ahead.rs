//! Work that a village will need soon, done on another thread. When something is built the path network, the grids that armies march over and the invisible paths to every
//! other village are worked out again: most of a second with a few neighbours, and the game stood still for it. A copy of the village does it now, and hands over what it
//! found. Every part says which village it was worked out for, and is used only when the village still looks exactly like that: so this decides when the work is done, never
//! what comes out.
use super::*;

/// What a copy of a village worked out (see `World::look_ahead`).
pub struct Ahead { of: u64, links: Vec<Vec<(f32, f32)>>, copy: World }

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
        self.net_base = copy.net_base; self.ov_cache = copy.ov_cache; self.mem_cache = copy.mem_cache;
        self.ground_cache = copy.ground_cache; self.height_cache = copy.height_cache; self.march_heights = copy.march_heights;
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
