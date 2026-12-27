//! Painting the ground: the player marks a disc or a rectangle of the village's land and gives it another surface (lush grass, dry meadow, packed earth, gravel, sand,
//! a flower meadow, forest floor, mud), or wipes earlier paint back to the natural ground. It changes only how the ground looks: no rule reads it, and it costs nothing.
//!
//! A stroke is `[x, y, half_w, half_h, rot, kind]` in world coordinates: `half_h == 0` is a disc of radius `half_w`; otherwise a rectangle turned by `rot` degrees
//! (whole degrees, 0..360). Later strokes are drawn over earlier ones; a stroke that wholly covers an earlier one takes it away, so painting the same spot again and again
//! does not grow the list. The client draws them (render/groundpaint.ts).
use super::*;

/// Ground kinds a stroke can lay; `PAINT_ERASE` puts the natural ground back.
pub const PAINT_ERASE: i32 = 0;
pub const PAINT_KINDS: i32 = 8;
/// A disc's radius, and a rectangle's half-sides, in whole units.
pub const PAINT_MIN: i32 = 1;
pub const PAINT_MAX_R: i32 = 16;
pub const PAINT_MAX_HALF: i32 = 60;
/// The most strokes a village keeps (a stroke covered by a later one is dropped, so this is rarely reached).
pub const MAX_PAINTS: usize = 6000;

/// A stroke's four corners (a disc: its bounding square), in world coordinates.
fn corners(p: &[f32; 6]) -> [(f32, f32); 4] {
    let (hw, hh) = if p[3] <= 0.0 { (p[2], p[2]) } else { (p[2], p[3]) };
    let a = if p[3] <= 0.0 { 0.0 } else { p[4].to_radians() };
    let (s, c) = (a.sin(), a.cos());
    [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)].map(|(u, v)| (p[0] + u * c - v * s, p[1] + u * s + v * c))
}

/// Is the point inside the stroke?
fn covers_point(p: &[f32; 6], x: f32, y: f32) -> bool {
    let (dx, dy) = (x - p[0], y - p[1]);
    if p[3] <= 0.0 { return dx.hypot(dy) <= p[2] + 1e-3; }
    let a = p[4].to_radians();
    let (s, c) = (a.sin(), a.cos());
    let (u, v) = (dx * c + dy * s, -dx * s + dy * c);
    u.abs() <= p[2] + 1e-3 && v.abs() <= p[3] + 1e-3
}

/// Points round the edge of a stroke: twelve on a disc's rim; a rectangle's corners and the middles of its sides.
fn outline(p: &[f32; 6]) -> Vec<(f32, f32)> {
    if p[3] <= 0.0 { return (0..12).map(|k| { let a = k as f32 * std::f32::consts::PI / 6.0; (p[0] + p[2] * a.cos(), p[1] + p[2] * a.sin()) }).collect(); }
    let a = p[4].to_radians(); let (s, c) = (a.sin(), a.cos());
    [(-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (-1.0, 1.0), (-1.0, 0.0)].iter()
        .map(|&(i, j): &(f32, f32)| { let (u, v) = (i * p[2], j * p[3]); (p[0] + u * c - v * s, p[1] + u * s + v * c) }).collect()
}

/// Does `outer` wholly cover `inner`? (A disc inside a disc by distance; anything else by the corners of `inner`, or of the square round it: exact for a rectangle, on the safe side for a disc.)
fn covers(outer: &[f32; 6], inner: &[f32; 6]) -> bool {
    if outer[3] <= 0.0 && inner[3] <= 0.0 { return (outer[0] - inner[0]).hypot(outer[1] - inner[1]) + inner[2] <= outer[2] + 1e-3; }
    corners(inner).iter().all(|&(x, y)| covers_point(outer, x, y))
}

#[wasm_bindgen]
impl World {
    /// 0 if a stroke could be painted, otherwise: -1 bad kind, -2 it reaches outside the village's land, -24 a size out of range, -30 the village holds too many strokes.
    /// `dx`, `dy` the middle from the town hall; `hw` the radius of a disc (`hh` 0) or the half-sides of a rectangle turned by `rot` degrees.
    pub fn paint_check(&self, kind: i32, dx: i32, dy: i32, hw: i32, hh: i32, rot: i32) -> i32 { self.paint_plan(kind, dx, dy, hw, hh, rot).map_or_else(|c| c, |_| 0) }

    /// Paint a stroke (see `paint_check`, which this returns). The ground's look is all it changes.
    pub fn paint_ground(&mut self, kind: i32, dx: i32, dy: i32, hw: i32, hh: i32, rot: i32) -> i32 {
        let p = match self.paint_plan(kind, dx, dy, hw, hh, rot) { Ok(p) => p, Err(c) => return c };
        self.paints.retain(|q| !covers(&p, q));
        // wiping bare ground leaves nothing to keep
        if kind == PAINT_ERASE && !self.paints.iter().any(|q| overlaps(&p, q)) { self.paint_ver += 1; return 0; }
        self.paints.push(p);
        self.paint_ver += 1;
        0
    }

    /// Every stroke: [x, y, half_w, half_h, rot (degrees), kind] each, oldest first.
    pub fn paints_flat(&self) -> Vec<f32> { self.paints.iter().flat_map(|p| *p).collect() }

    /// Goes up whenever the paint changes.
    pub fn paint_version(&self) -> u32 { self.paint_ver }
}

/// Could the two strokes share any ground? (Their bounding circles meet.)
fn overlaps(a: &[f32; 6], b: &[f32; 6]) -> bool {
    let ra = if a[3] <= 0.0 { a[2] } else { a[2].hypot(a[3]) };
    let rb = if b[3] <= 0.0 { b[2] } else { b[2].hypot(b[3]) };
    (a[0] - b[0]).hypot(a[1] - b[1]) < ra + rb
}

impl World {
    fn paint_plan(&self, kind: i32, dx: i32, dy: i32, hw: i32, hh: i32, rot: i32) -> Result<[f32; 6], i32> {
        if !(PAINT_ERASE..=PAINT_KINDS).contains(&kind) { return Err(-1); }
        if hh == 0 { if !(PAINT_MIN..=PAINT_MAX_R).contains(&hw) { return Err(-24); } }
        else if !(PAINT_MIN..=PAINT_MAX_HALF).contains(&hw) || !(PAINT_MIN..=PAINT_MAX_HALF).contains(&hh) || !(0..360).contains(&rot) { return Err(-24); }
        if !(-2000..=2000).contains(&dx) || !(-2000..=2000).contains(&dy) { return Err(-2); }
        let (x, y) = (self.ox.wrapping_add(dx) as f32, self.oy.wrapping_add(dy) as f32);
        if !self.is_ours(x, y) { return Err(-2); }
        let p = [x, y, hw as f32, hh as f32, if hh == 0 { 0.0 } else { rot as f32 }, kind as f32];
        // the whole stroke must lie in the village's own land, not only its middle (it would colour the ground over the border); wiping may reach out
        if kind != PAINT_ERASE && !outline(&p).iter().all(|&(px, py)| self.is_ours(px, py)) { return Err(-2); }
        if self.paints.len() >= MAX_PAINTS && !self.paints.iter().any(|q| covers(&p, q)) { return Err(-30); }
        Ok(p)
    }

    /// Are the saved strokes sound? (For a restored snapshot.)
    pub(crate) fn paints_valid(p: &[[f32; 6]]) -> bool {
        p.len() <= MAX_PAINTS && p.iter().all(|q| q.iter().all(|v| v.is_finite()) && q[2] >= 0.0 && q[2] <= PAINT_MAX_HALF as f32 && q[3] >= 0.0 && q[3] <= PAINT_MAX_HALF as f32 && (0.0..=PAINT_KINDS as f32).contains(&q[5]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stroke_must_stay_inside_the_village_land() {
        let mut w = World::new(7, 0, 0);
        let (hx, hy) = (w.buildings[0].x, w.buildings[0].y);
        // walk out from the hall to the last spot that is still the village's land
        let mut edge = 0; while w.in_territory(hx + (edge + 1) as f32, hy) { edge += 1; }
        assert!(edge > 8, "the hall holds some land");
        assert_eq!(w.paint_check(3, edge - 4, 0, 6, 0, 0), -2, "a disc with its middle inside but its rim over the border");
        assert_eq!(w.paint_check(3, edge - 4, 0, 2, 0, 0), 0, "a smaller one that stays inside");
        assert_eq!(w.paint_check(3, edge - 6, 0, 8, 2, 0), -2, "a long rectangle reaching over the border");
        assert_eq!(w.paint_check(3, edge - 6, 0, 8, 2, 90), 0, "the same turned to run along it");
        assert_eq!(w.paint_check(PAINT_ERASE, edge - 4, 0, 6, 0, 0), 0, "wiping may reach out");
    }

    #[test]
    fn strokes_are_kept_checked_and_covered_ones_dropped() {
        let mut w = World::new(7, 0, 0);
        assert_eq!(w.paint_ground(3, 10, 4, 3, 0, 0), 0);
        assert_eq!(w.paint_ground(5, 12, 4, 2, 0, 0), 0);
        assert_eq!(w.paints.len(), 2);
        // a rectangle over both takes them away
        assert_eq!(w.paint_ground(2, 11, 4, 8, 6, 0), 0);
        assert_eq!(w.paints.len(), 1);
        // turned 45 degrees, the rectangle still covers a small disc at its middle
        assert_eq!(w.paint_ground(4, 11, 4, 1, 0, 0), 0);
        assert_eq!(w.paint_ground(6, 11, 4, 5, 3, 45), 0);
        assert_eq!(w.paints.len(), 2);
        assert_eq!(w.paint_ground(9, 0, 0, 2, 0, 0), -1);
        assert_eq!(w.paint_ground(2, 0, 0, 0, 0, 0), -24);
        assert_eq!(w.paint_ground(2, 0, 0, 3, 3, 360), -24);
        assert_eq!(w.paint_ground(2, 1900, 0, 3, 0, 0), -2);
        let v = w.paint_version();
        // wiping where nothing is painted keeps nothing
        assert_eq!(w.paint_ground(PAINT_ERASE, -14, -12, 2, 0, 0), 0);
        assert_eq!(w.paints.len(), 2);
        assert!(w.paint_version() > v);
    }

    #[test]
    fn paint_survives_a_snapshot_and_is_in_the_hash() {
        let mut w = World::new(7, 0, 0);
        let h0 = w.state_hash();
        w.paint_ground(3, 10, 4, 6, 4, 30);
        assert_ne!(w.state_hash(), h0);
        let r = world_restore(&w.snapshot()).expect("restores");
        assert_eq!(r.paints_flat(), w.paints_flat());
        assert_eq!(r.state_hash(), w.state_hash());
    }
}
