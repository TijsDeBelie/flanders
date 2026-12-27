//! Whose land is whose. A village only builds on its own land, and that land grows with what stands on it: so two villages that grow towards each other come to claim the same ground. There
//! the nearest hall has it, and the border runs halfway between the two. What a village knows of its neighbours is told to it by the game that holds them all; it is no part of the village, of
//! its saves or of its state, and only decides where something new may stand: what was built before stays.
//!
//! On the computers of other players the orders of this village are carried out without knowing its neighbours. So the border may only decide about an order as a whole, which is then never
//! given, and not about what a village does by itself (foresters plant) or does in part: a road or a stroke of trees that would stop at the border must be cut before it is ordered
//! (`road_before_border`, `held_by`).
use super::*;

/// A village near this one, and the land it holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Neighbour { pub tag: i32, pub hall: (f32, f32), land: Vec<[f32; 4]> }

impl Neighbour {
    /// Whether this village claims the ground here (who holds it, see `World::held_by`).
    pub fn claims(&self, x: f32, y: f32) -> bool { self.land.iter().any(|c| (x - c[0]).powi(2) + (y - c[1]).powi(2) <= c[2] * c[2]) }
    /// Its land as circles [x, y, radius].
    pub fn circles(&self) -> Vec<[f32; 3]> { self.land.iter().map(|c| [c[0], c[1], c[2]]).collect() }
}

/// Villages further apart than this have no border in common.
pub const BORDERS_MEET: f32 = 700.0;

impl World {
    /// This village as its neighbours have to respect it: where its hall is, and for everything that stands how far it claims land and how much room it takes.
    pub fn as_neighbour(&self, tag: i32) -> Neighbour {
        let land = self.buildings.iter().filter(|b| b.kind != ROAD).map(|b| [b.x, b.y, self.claim(b), b.foot()]).filter(|c| c[2] > 0.0).collect();
        Neighbour { tag, hall: (self.ox as f32, self.oy as f32), land }
    }

    /// Whether a village with its hall here can have a border with this one.
    pub fn borders_on(&self, hall: (f32, f32)) -> bool { (hall.0 - self.ox as f32).hypot(hall.1 - self.oy as f32) < BORDERS_MEET }

    /// Tells the village who live round it.
    pub fn set_neighbours(&mut self, list: Vec<Neighbour>) { self.neighbours = list; }
    pub fn neighbours(&self) -> &[Neighbour] { &self.neighbours }

    /// The neighbour whose land this is: it claims the ground, and its hall is nearer than ours. Further from our hall than houses can stand without a road, whoever holds the territory
    /// (shires.rs) has a say as well.
    pub fn held_by(&self, x: f32, y: f32) -> Option<i32> {
        let ours = (x - self.ox as f32).powi(2) + (y - self.oy as f32).powi(2);
        let near = self.neighbours.iter().find(|n| (x - n.hall.0).powi(2) + (y - n.hall.1).powi(2) < ours && n.claims(x, y)).map(|n| n.tag);
        if near.is_some() || self.shires_taken.is_empty() || ours <= TERRITORY_MAX * TERRITORY_MAX { return near; }
        let j = shires::shires(self.seed).at(x, y)?;
        self.shire_taken(j).filter(|_| !self.holds_shire(j)).map(|t| t.tag)
    }

    /// The land it lives on, as discs [x, y, radius]: the hall's circle first, then what is built beyond that, without the roads.
    pub fn home_land(&self) -> Vec<[f32; 3]> {
        let Some(hall) = self.buildings.first() else { return vec![] }; let wide = self.claim(hall);
        let beyond = self.buildings.iter().skip(1).filter(|b| !matches!(b.kind, ROAD | BRIDGE)).map(|b| [b.x, b.y, self.claim(b)]);
        std::iter::once([hall.x, hall.y, wide]).chain(beyond.filter(|c| c[2] > 0.0 && (c[0] - hall.x).hypot(c[1] - hall.y) + c[2] > wide)).collect()
    }

    /// Is this spot inside the village's land, and not on that of a neighbour?
    pub fn is_ours(&self, x: f32, y: f32) -> bool { self.in_territory(x, y) && self.held_by(x, y).is_none() }

    /// Whether a neighbour's buildings keep a building of this kind from (dx, dy) relative to the origin: a stroke of several pieces leaves these out before it is ordered.
    pub fn beyond_border(&self, kind: u8, dx: i32, dy: i32) -> bool { self.kept_out(kind, (self.ox + dx) as f32, (self.oy + dy) as f32) }

    /// How many of these road points ([dx, dy] relative to the origin) come before the first that a neighbour's buildings are in the way of.
    pub fn road_before_border(&self, flat: &[i32]) -> usize {
        flat.chunks_exact(2).take_while(|c| !self.beyond_border(ROAD, c[0], c[1])).count()
    }

    /// Whether a neighbour keeps this from being built here. Roads and bridges run on through anybody's land, but not through what stands there.
    pub(crate) fn kept_out(&self, kind: u8, x: f32, y: f32) -> bool {
        if !matches!(kind, ROAD | BRIDGE) { return self.held_by(x, y).is_some(); }
        self.neighbours.iter().any(|n| n.land.iter().any(|c| (x - c[0]).hypot(y - c[1]) < c[3] + 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rich(x: i32) -> World { let mut w = World::new(1337, x, 0); w.stock = [30000; N_RES]; w.cheat(3, 0, 0); for _ in 0..3 { w.upgrade(0); } w }

    #[test]
    fn nobody_builds_on_the_land_of_a_neighbour_and_the_border_runs_halfway() {
        let (mut w, other) = (rich(0), rich(100));
        assert!(w.in_territory(70.0, 0.0) && other.in_territory(70.0, 0.0) && other.in_territory(30.0, 0.0), "both claim this ground");
        let spots: Vec<(i32, i32)> = (10..90).step_by(4).flat_map(|x| (-40..=40).step_by(4).map(move |y| (x, y))).filter(|&(x, y)| w.can_place(HOUSE, x, y) == 0).collect();
        assert!(spots.iter().any(|s| s.0 > 54) && spots.iter().any(|s| s.0 < 46), "{spots:?}");
        let before = w.state_hash();
        w.set_neighbours(vec![other.as_neighbour(7)]);
        assert_eq!(w.state_hash(), before, "neighbours are no part of the village");
        for &(x, y) in &spots {
            let theirs = x > 50 && other.in_territory(x as f32, y as f32);
            assert_eq!(w.can_place(HOUSE, x, y), if theirs { -41 } else { 0 }, "{x} {y}");
            assert_eq!(w.held_by(x as f32, y as f32), theirs.then_some(7));
        }
        let &(x, y) = spots.iter().find(|s| w.held_by(s.0 as f32, s.1 as f32).is_some()).unwrap();
        assert_eq!((w.place(HOUSE, x, y, 0), w.paint_check(1, x, y, 2, 0, 0)), (-41, -2));
        assert!(!w.in_territory(110.0, 0.0) && w.can_place(HOUSE, 110, 0) == -41, "whose land it is comes before how far it is");
        w.set_neighbours(vec![]);
        assert!(w.place(HOUSE, x, y, 0) >= 0, "the land of the fallen is free");
    }

    #[test]
    fn a_road_runs_on_to_the_neighbours_hall_but_not_through_it() {
        let (mut w, other) = (rich(0), rich(100));
        w.set_neighbours(vec![other.as_neighbour(7)]);
        assert_eq!(w.can_place(ROAD, 100, 0), -41);
        assert!((52..70).any(|x| w.can_place(ROAD, x, 0) == 0), "the land between is open to roads");
    }

    #[test]
    fn orders_do_the_same_on_a_computer_that_does_not_know_the_neighbours() {
        let (mut w, other) = (rich(0), rich(100)); let mut copy = w.clone();
        w.set_neighbours(vec![other.as_neighbour(7)]);
        let (mut given, mut refused) = (0, 0);
        for x in (20..100).step_by(7) { for y in [-20, 0, 20] {
            if w.place(HOUSE, x, y, 0) >= 0 { given += 1; assert!(copy.place(HOUSE, x, y, 0) >= 0); } else { refused += 1; }
            let h = w.height_at(x as f32, y as f32); if w.level_ground(x, y, 4, h) == 0 { given += 1; assert_eq!(copy.level_ground(x, y, 4, h), 0); }
        } }
        assert!(given > 4 && refused > 4, "{given} {refused}");
        let road: Vec<i32> = (0..40).flat_map(|k| [40 + k * 2, 30 - k]).collect();
        let free = w.road_before_border(&road); assert!((2..40).contains(&free), "{free}");
        assert_ne!(w.lay_road(&road[..free * 2]), -41); copy.lay_road(&road[..free * 2]);
        assert_eq!(w.plant_trees(48, 10, 8), copy.plant_trees(48, 10, 8), "a stroke of trees by the border");
        for _ in 0..2 * DAY { w.step(); copy.step(); }
        assert_eq!(w.state_hash(), copy.state_hash());
    }

    #[test]
    fn a_link_to_a_village_that_is_gone_can_be_taken_away() {
        let mut w = World::new(1337, 0, 0); assert_eq!(w.link_village(300.0, 0.0), 0);
        assert!(w.unlink_village(300.0, 0.0) && !w.link_exists(300.0, 0.0) && !w.unlink_village(300.0, 0.0));
    }
}
