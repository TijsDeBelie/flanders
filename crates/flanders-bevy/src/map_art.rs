//! Draws what the maps show over the land: villages with their buildings, armies, tunnels, the wild
//! places as small signs, unexplored ground and what the camera sees (web/src/ui/minimap.ts). The
//! small map, the village's map and the realm's map all use it. Shapes are signed distances with a
//! soft edge, so they stay clean at every size.

use bevy::prelude::*;
use game_core::{FOG_CELL, FOG_NX, FOG_NY, World};

use crate::{session::Session, territories::Land};

pub(crate) type Rgb = [u8; 3];

pub(crate) const HOME: Rgb = [95, 143, 224];
pub(crate) const RIVAL: Rgb = [224, 95, 95];
pub(crate) const CROWN: Rgb = [232, 195, 74];
pub(crate) const CHURCH: Rgb = [236, 230, 246];
pub(crate) const HARBOUR: Rgb = [104, 200, 196];
pub(crate) const THIEVES: Rgb = [196, 120, 150];
pub(crate) const COMPANIES: Rgb = [214, 108, 62];
const FAIR: Rgb = [246, 176, 96];
const RAIDERS: Rgb = [255, 45, 26];
const DARK: Rgb = [14, 11, 8];
const PALE: Rgb = [255, 233, 168];

/// A picture of a square stretch of the world.
pub(crate) struct Canvas<'a> {
    pub(crate) data: &'a mut [u8],
    pub(crate) width: usize,
    /// The place of the picture's first corner in the world, and its pixels to a unit.
    pub(crate) corner: Vec2,
    pub(crate) scale: f32,
}

impl Canvas<'_> {
    fn size(&self) -> Vec2 {
        Vec2::new(self.width as f32, (self.data.len() / 4 / self.width) as f32)
    }

    fn pixel(&self, at: Vec2) -> Vec2 {
        (at - self.corner) * self.scale
    }

    /// Fills the shape whose signed distance (in pixels, from `middle`) is `shape`.
    fn fill(&mut self, middle: Vec2, reach: f32, colour: Rgb, alpha: f32, shape: impl Fn(Vec2) -> f32) {
        let size = self.size();
        let low = (middle - reach - 1.0).floor().max(Vec2::ZERO);
        let high = (middle + reach + 1.0).ceil().min(size);
        for y in low.y as usize..high.y.max(0.0) as usize {
            for x in low.x as usize..high.x.max(0.0) as usize {
                let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - middle;
                let cover = (0.5 - shape(at)).clamp(0.0, 1.0) * alpha;
                if cover > 0.0 {
                    let first = (y * self.width + x) * 4;
                    for (channel, wanted) in self.data[first..first + 3].iter_mut().zip(colour) {
                        *channel = (f32::from(*channel)
                            + (f32::from(wanted) - f32::from(*channel)) * cover)
                            as u8;
                    }
                }
            }
        }
    }

    fn ring(&mut self, at: Vec2, radius: f32, colour: Rgb) {
        let (middle, radius) = (self.pixel(at), radius * self.scale);
        self.fill(middle, radius + 1.0, colour, 0.8, |p| (p.length() - radius).abs() - 0.7);
    }

    /// A line between two places of the world; `dash` gives the length of its strokes and gaps.
    fn line(&mut self, from: Vec2, to: Vec2, half: f32, colour: Rgb, dash: Option<f32>) {
        // (only the part that can be seen, or a far corner would cost as much as the whole map)
        let Some((from, to)) = clip(self.pixel(from), self.pixel(to), self.size()) else {
            return;
        };
        let length = from.distance(to);
        let steps = (length / 0.5).ceil().max(1.0) as usize;
        for step in 0..=steps {
            let along = length * step as f32 / steps as f32;
            if dash.is_some_and(|dash| along % (dash * 1.7) > dash) {
                continue;
            }
            let at = from.lerp(to, step as f32 / steps as f32);
            self.fill(at, half, colour, 0.6, |p| p.length() - half);
        }
    }

    fn diamond(&mut self, at: Vec2, reach: f32, colour: Rgb) {
        let middle = self.pixel(at);
        let shape = |p: Vec2| (p.x.abs() + p.y.abs() - reach) * 0.707;
        self.fill(middle, reach + 1.5, DARK, 0.85, |p| shape(p) - 1.0);
        self.fill(middle, reach, colour, 1.0, shape);
    }

    /// A little tent.
    fn tent(&mut self, at: Vec2, reach: f32, colour: Rgb) {
        let middle = self.pixel(at);
        let shape = |p: Vec2| ((p.x.abs() * 1.5 - p.y - reach) * 0.55).max(p.y - reach * 0.75);
        self.fill(middle, reach * 1.6, DARK, 0.9, |p| shape(p) - 1.2);
        self.fill(middle, reach * 1.6, colour, 1.0, shape);
    }

    /// A village: how far its land reaches and a box for every building, seen from above.
    fn village(&mut self, world: &World, colour: Rgb, seen: &impl Fn(Vec2) -> f32) {
        const ROAD: u8 = 37;
        let buildings = world.buildings_flat();
        // (roads first: they run under the rest)
        for roads in [true, false] {
            for building in buildings.chunks_exact(10) {
                let (kind, tier) = (building[0] as u8, building[1] as u8);
                if (kind == ROAD) != roads {
                    continue;
                }
                let at = Vec2::new(building[2], building[3]);
                let (tint, least) = match kind {
                    15 => ([255, 211, 77], 2.0),
                    2 | 3 | 19 | 21 | 22 | 26 => ([212, 212, 212], 1.0),
                    0 => ([240, 226, 189], 1.1),
                    1 => ([196, 178, 92], 1.4),
                    ROAD => ([201, 180, 138], 0.7),
                    _ => (colour, 1.3),
                };
                let half = (game_core::footprint(kind, tier) * 0.8 * self.scale).max(least);
                let middle = self.pixel(at);
                let shown = seen(at);
                let square = |p: Vec2| p.x.abs().max(p.y.abs()) - half;
                if !roads {
                    self.fill(middle, half + 0.6, DARK, 0.55 * shown, |p| square(p) - 0.6);
                }
                self.fill(middle, half, tint, shown, square);
            }
        }
    }

    /// The sign of a wild place: a cross for an abbey, a tower for a ruined castle, crossed blades
    /// for a camp of bandits, a banner with a skull for a lair, a green mark for the sick, a pit
    /// for a mineshaft and a house for a free village.
    fn sign(&mut self, at: Vec2, kind: u8, done: bool, size: f32, seen: f32) {
        let middle = self.pixel(at);
        let unit = 1.0 / size;
        let shown = seen * if done && !matches!(kind, 5 | 6) { 0.5 } else { 1.0 };
        let colour = match kind {
            3 => [192, 57, 43],
            4 => [111, 191, 74],
            5 if done => [91, 143, 216],
            5 => [185, 176, 160],
            6 => [226, 196, 145],
            _ => PALE,
        };
        let shape = |p: Vec2| sign_shape(kind, p * unit) * size;
        self.fill(middle, 6.0 * size, DARK, 0.8 * shown, |p| shape(p) - 1.1);
        self.fill(middle, 5.0 * size, colour, shown, shape);
        let inside = |p: Vec2| sign_detail(kind, p * unit) * size;
        let mark = if kind == 3 { PALE } else { DARK };
        self.fill(middle, 5.0 * size, mark, shown, inside);
    }
}

/// The part of a line that lies in the picture.
fn clip(from: Vec2, to: Vec2, size: Vec2) -> Option<(Vec2, Vec2)> {
    let way = to - from;
    let (mut first, mut last) = (0.0f32, 1.0f32);
    for (start, step, high) in [(from.x, way.x, size.x), (from.y, way.y, size.y)] {
        if step.abs() < 1e-6 {
            if start < 0.0 || start > high {
                return None;
            }
            continue;
        }
        let (a, b) = (-start / step, (high - start) / step);
        first = first.max(a.min(b));
        last = last.min(a.max(b));
    }
    (first < last).then(|| (from + way * first, from + way * last))
}

fn slab(p: Vec2, middle: Vec2, half: Vec2) -> f32 {
    let d = (p - middle).abs() - half;
    d.max(Vec2::ZERO).length() + d.x.max(d.y).min(0.0)
}

/// A signed distance: a sign about 9 across, upright.
fn sign_shape(kind: u8, p: Vec2) -> f32 {
    let slab = |x: f32, y: f32, w: f32, h: f32| slab(p, Vec2::new(x, y), Vec2::new(w, h));
    match kind {
        0 => slab(0.0, 0.0, 1.2, 4.2).min(slab(0.0, -0.8, 3.4, 1.2)),
        1 => slab(0.0, 1.5, 3.5, 2.5)
            .min(slab(-2.8, -2.0, 0.7, 1.4))
            .min(slab(0.0, -1.6, 0.8, 1.0))
            .min(slab(2.8, -2.0, 0.7, 1.4)),
        2 => {
            let turned = Vec2::new(p.x + p.y, p.y - p.x) * std::f32::consts::FRAC_1_SQRT_2;
            let blade = |q: Vec2| (q.x.abs() - 0.6).max(q.y.abs() - 5.0);
            blade(turned).min(blade(turned.perp()))
        }
        // (a banner with a notch at its foot)
        3 => slab(0.0, 0.0, 3.4, 4.4).max(1.6 - (p.x.abs() * 0.75 + 4.6 - p.y)),
        4 => p.length() - 3.9,
        5 => (p.x.abs() * 0.868 - (p.y + 3.6) * 0.496).max(p.y - 3.6),
        _ => slab(0.0, 1.4, 3.0, 2.2)
            .min((p.x.abs() * 0.6 - (p.y + 4.2) * 0.8).max(p.y + 0.8)),
    }
}

/// What is drawn on a sign: a skull, a mark, the way into the pit; nothing on the others.
fn sign_detail(kind: u8, p: Vec2) -> f32 {
    match kind {
        3 => p.distance(Vec2::new(0.0, -1.2)) - 1.5,
        4 => slab(p, Vec2::ZERO, Vec2::new(2.0, 0.45)).min(slab(p, Vec2::ZERO, Vec2::new(0.45, 2.0))),
        5 => slab(p, Vec2::new(0.0, 2.2), Vec2::new(1.1, 1.3)),
        6 => slab(p, Vec2::new(0.0, 2.4), Vec2::new(0.7, 1.2)),
        _ => f32::MAX,
    }
}

/// Joins the cells of a river narrower than a cell of the map: it is a line then, not a row of dots.
pub(crate) fn join_rivers(heights: &mut [f32], width: usize) {
    const WAYS: [IVec2; 4] = [IVec2::X, IVec2::Y, IVec2::ONE, IVec2::new(1, -1)];
    let size = IVec2::new(width as i32, (heights.len() / width) as i32);
    // (twice: a river that runs askew leaves gaps of two cells)
    for _ in 0..2 {
        let land = heights.to_vec();
        let water = |at: IVec2| {
            (at.cmpge(IVec2::ZERO).all() && at.cmplt(size).all())
                .then(|| land[at.y as usize * width + at.x as usize])
                .filter(|height| *height < 0.0)
        };
        for (index, height) in heights.iter_mut().enumerate().filter(|(_, height)| **height >= 0.0) {
            let at = IVec2::new((index % width) as i32, (index / width) as i32);
            let between = WAYS
                .iter()
                .find_map(|way| Some(water(at + way)?.max(water(at - way)?)));
            if let Some(depth) = between {
                *height = depth;
            }
        }
    }
}

/// How the land looks under everything else: what nobody has seen is dimmed.
pub(crate) fn dim_unseen(data: &mut [u8], width: usize, corner: Vec2, scale: f32, explored: &[u8]) {
    let edge = Vec2::splat(FOG_NY as f32 * FOG_CELL * 0.5);
    let cell = |at: f32| (at / FOG_CELL).floor() as i32;
    let isle = Vec2::from(game_core::HOLY_ISLE);
    for (row, line) in data.chunks_exact_mut(width * 4).enumerate() {
        let y = cell(corner.y + (row as f32 + 0.5) / scale + edge.y);
        for (column, rgba) in line.chunks_exact_mut(4).enumerate() {
            let x = cell(corner.x + (column as f32 + 0.5) / scale + edge.x);
            // (west of the old map only the isle is known, and the sea round it: the light fades there)
            let dim = if x < 0 {
                let at = corner + Vec2::new(column as f32 + 0.5, row as f32 + 0.5) / scale;
                (158.0 * ((at.distance(isle) - 230.0) / 230.0).clamp(0.0, 1.0)) as u16
            } else if explored_at(explored, x, y) {
                0
            } else {
                158
            };
            if dim > 0 {
                for (channel, fog) in rgba[..3].iter_mut().zip([8u16, 10, 14]) {
                    *channel = ((u16::from(*channel) * (255 - dim) + fog * dim) / 255) as u8;
                }
            }
        }
    }
}

/// Whether the land at `at` (map coordinates) has been seen.
pub(crate) fn is_explored(explored: &[u8], at: Vec2) -> bool {
    let cell = ((at + Vec2::splat(FOG_NY as f32 * FOG_CELL * 0.5)) / FOG_CELL).floor().as_ivec2();
    explored_at(explored, cell.x, cell.y)
}

fn explored_at(explored: &[u8], x: i32, y: i32) -> bool {
    // (everybody knows the Holy Isle: its spire is seen from all the coast)
    x < 0 && (0..FOG_NY as i32).contains(&y) || (0..FOG_NX as i32).contains(&x)
        && (0..FOG_NY as i32).contains(&y)
        && explored[y as usize * FOG_NX as usize + x as usize] != 0
}

/// A lighter shade, to stand out on the same colour.
pub(crate) fn light(colour: Rgb) -> Rgb {
    colour.map(|c| 255 - (255 - c) / 2)
}

/// Everything that stands on the land and moves over it. `large`: the map fills the screen.
pub(crate) fn draw_realm(canvas: &mut Canvas, session: &Session, land: &Land, deposits: bool, large: bool) {
    let world = session.world();
    let explored = world.explored_flat();
    let seen = |at: Vec2| if is_explored(&explored, at) { 1.0 } else { 0.4 };
    let colour = |tag: i32, usual: Rgb| land.colour(tag).unwrap_or(usual);
    let size = if large { 1.7 } else { 1.5 };
    if deposits {
        for (at, colour) in crate::minimap::deposit_markers(&world.deposits_flat()) {
            let middle = canvas.pixel(at);
            canvas.fill(middle, 2.6 * size, DARK, 0.7, |p| p.length() - 1.9 * size);
            canvas.fill(middle, 2.0 * size, colour, 1.0, |p| p.length() - 1.4 * size);
        }
    }
    for tunnel in game_core::tunnels_flat(world.map_seed()).chunks_exact(4) {
        let ends = [Vec2::new(tunnel[0], tunnel[1]), Vec2::new(tunnel[2], tunnel[3])];
        for (half, colour) in [(size, DARK), (0.6 * size, PALE)] {
            canvas.line(ends[0], ends[1], half, colour, Some(3.2 * size));
        }
    }
    let origin = |world: &World| Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
    let others = session
        .rivals()
        .iter()
        .map(|rival| (&*rival.world, colour(rival.tag, RIVAL)))
        .chain(session.royal_city().map(|city| (city, CROWN)))
        .chain(session.holy_city().map(|city| (city, CHURCH)))
        .chain(session.harbour_city().map(|city| (city, HARBOUR)))
        .chain(session.thieves_den().map(|den| (den, THIEVES)))
        .chain(session.fortress().map(|fort| (fort, COMPANIES)));
    for (village, colour) in others.chain([(world, colour(session.my_tag(), HOME))]) {
        let at = origin(village);
        canvas.village(village, colour, &seen);
        // (how far the others' land reaches is tinted: territories.rs)
        if at.x.abs() > FOG_NY as f32 * FOG_CELL * 0.5 {
            canvas.ring(at, village.build_radius() as f32, colour);
        }
        if large {
            continue;
        }
        // (the small map has no names: the hall stands out)
        canvas.diamond(at, 1.6 * size, colour);
    }
    for place in world.neutrals_flat().chunks_exact(4) {
        let at = Vec2::new(place[1], place[2]);
        canvas.sign(at, place[0] as u8, place[3] != 0.0, size * 0.8, seen(at));
    }
    if let Some(at) = fair_place(world) {
        canvas.tent(at, 3.4 * size, FAIR);
    }
    for (village, colour) in session
        .rivals()
        .iter()
        .map(|rival| (&*rival.world, light(colour(rival.tag, RIVAL))))
        .chain([(world, light(colour(session.my_tag(), HOME)))])
    {
        for army in village.det_flat().chunks_exact(17) {
            canvas.diamond(Vec2::new(army[1], army[2]), 3.2 * size, colour);
        }
    }
    if let Some(foes) = crate::foe_arrow::foes(world) {
        // At the edge of the small map while they are further off.
        let reach = canvas.size() / canvas.scale;
        let rim = Vec2::splat(5.0 / canvas.scale);
        let at = foes.clamp(canvas.corner + rim, canvas.corner + reach - rim);
        canvas.diamond(at, 3.8 * size, RAIDERS);
    }
}

/// Where the Great Fair is, while it is open and on the day before.
pub(crate) fn fair_place(world: &World) -> Option<Vec2> {
    let next = world.fair_next();
    (next.no > 0 && world.tick() + game_core::DAY >= next.from).then(|| world.fairground(next.town).into())
}

/// Where the camera is while it looks at a place outside the map: an arrow at the rim, on that side.
pub(crate) fn draw_away(canvas: &mut Canvas, at: Vec2) {
    let (size, at) = (canvas.size(), canvas.pixel(at));
    if at.cmpge(Vec2::ZERO).all() && at.cmple(size).all() {
        return;
    }
    let tip = at.clamp(Vec2::splat(16.0), size - 16.0);
    let way = (at - tip).normalize_or(Vec2::X);
    let arrow = |p: Vec2| {
        let (along, aside) = (p.dot(way), p.perp_dot(way).abs());
        // (its point is ahead, and its back is hollow)
        (along * 0.5 + aside * 0.87 - 6.0).max(-along - 6.0 + aside * 0.45)
    };
    canvas.fill(tip, 16.0, DARK, 0.85, |p| arrow(p) - 2.2);
    canvas.fill(tip, 14.0, [255, 255, 255], 1.0, arrow);
}

/// What the camera sees, as its outline on the land.
pub(crate) fn draw_view(canvas: &mut Canvas, corners: &[Vec2; 4], large: bool) {
    for n in 0..4 {
        let half = if large { 1.1 } else { 0.9 };
        canvas.line(corners[n], corners[(n + 1) % 4], half, [255, 255, 255], None);
    }
}

/// The corners of the picture on level ground at `height`, no further than `farthest` from the
/// camera (a camera that looks at the sky sees no end of land). Scene coordinates.
pub(crate) fn view_corners(
    camera: &Camera,
    view: &GlobalTransform,
    height: f32,
    farthest: f32,
) -> Option<[Vec2; 4]> {
    let size = camera.logical_viewport_size()?;
    let mut corners = [Vec2::ZERO; 4];
    for (corner, (u, v)) in corners.iter_mut().zip([(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]) {
        let ray = camera.viewport_to_world(view, size * Vec2::new(u, v)).ok()?;
        let flat = ray.direction.xz();
        let along = if ray.direction.y < -1e-4 {
            (height - ray.origin.y) / ray.direction.y
        } else {
            f32::MAX
        };
        let along = along.clamp(0.0, farthest / flat.length().max(1e-4));
        *corner = ray.origin.xz() + flat * along;
    }
    Some(corners)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas(data: &mut [u8]) -> Canvas<'_> {
        Canvas { data, width: 40, corner: Vec2::splat(-20.0), scale: 1.0 }
    }

    #[test]
    fn shapes_stay_inside_the_picture_and_in_their_place() {
        let mut data = vec![0; 40 * 40 * 4];
        let mut map = canvas(&mut data);
        map.diamond(Vec2::ZERO, 3.0, [200, 0, 0]);
        for far in [Vec2::splat(-400.0), Vec2::splat(19.9), Vec2::new(0.0, 900.0)] {
            map.diamond(far, 3.0, [0, 200, 0]);
        }
        map.line(Vec2::new(-900.0, 10.0), Vec2::new(900.0, 10.0), 0.8, [0, 0, 200], None);
        map.line(Vec2::new(-900.0, 90.0), Vec2::new(900.0, 95.0), 0.8, [255, 255, 255], None);
        let at = |x: usize, y: usize| &data[(y * 40 + x) * 4..][..3];
        assert_eq!(at(20, 20)[0], 200);
        assert_eq!(at(5, 5), [0, 0, 0]);
        assert!(at(0, 30)[2] > 150 && at(39, 30)[2] > 150);
        assert!(!data.contains(&255));
    }

    #[test]
    fn a_narrow_river_is_a_line_on_the_map() {
        let mut land = vec![3.0; 100];
        for cell in [40, 42, 53, 65, 67] {
            land[cell] = -1.0;
        }
        join_rivers(&mut land, 10);
        assert!([41, 66].iter().all(|cell| land[*cell] < 0.0));
        assert_eq!(land.iter().filter(|height| **height < 0.0).count(), 7);
    }

    #[test]
    fn every_wild_place_has_a_sign_of_its_own() {
        let mut signs = Vec::new();
        for kind in 0..7 {
            let mut data = vec![90; 40 * 40 * 4];
            canvas(&mut data).sign(Vec2::ZERO, kind, false, 1.5, 1.0);
            let drawn = data.chunks_exact(4).filter(|rgba| rgba[..3] != [90; 3]).count();
            assert!((60..500).contains(&drawn), "sign {kind} covers {drawn}");
            assert!(!signs.contains(&data));
            signs.push(data);
        }
    }
}
