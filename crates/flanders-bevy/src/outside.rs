//! Which faces of a building anybody outside can see.
//!
//! A house is put together from blocks, boards and beams. Most of their faces lie against a wall or
//! inside another piece, and from some way off the narrow sides of what stands proud of a wall are
//! thinner than a pixel. Here the building is drawn small from all around, and a face that never
//! gets a pixel is one that a lighter shape for the distance can do without. The low sun looks in as
//! well: a face that keeps its light out must stay, or a streak of light lies in the shadow.

use bevy::{math::Affine3A, prelude::*};

/// From how high (radians above the horizon) and from how many sides it is looked at.
/// The last two look up: somebody on foot sees the roof of a tower from below.
const VIEWS: [(f32, usize); 8] =
    [(0.05, 8), (0.18, 8), (0.36, 8), (0.65, 8), (1.0, 6), (1.4, 4), (-0.12, 8), (-0.32, 8)];
/// A lighter shape is never closer than this, in metres: what is low is not seen from below.
const CLOSEST: f32 = 35.0;
/// The widest picture; what does not fit is drawn with larger pixels.
const WIDEST: f32 = 1200.0;

pub(crate) struct Surface<'a> {
    pub corners: &'a [Vec3],
    pub triangles: &'a [[u32; 3]],
    pub place: Affine3A,
    pub two_sided: bool,
}

/// For every surface which of its triangles are seen from somewhere, in pictures with pixels of
/// `pixel` metres.
pub(crate) fn seen(surfaces: &[Surface], pixel: f32) -> Vec<Vec<bool>> {
    let mut seen = vec![false; surfaces.iter().map(|surface| surface.triangles.len()).sum()];
    let placed: Vec<Vec<Vec3>> = surfaces
        .iter()
        .map(|surface| {
            surface.corners.iter().map(|at| surface.place.transform_point3(*at)).collect()
        })
        .collect();
    let mut picture = Vec::new();
    for (ring, (height, sides)) in VIEWS.into_iter().enumerate() {
        for side in 0..sides {
            let turn = (side as f32 + ring as f32 * 0.37) / sides as f32 * std::f32::consts::TAU;
            let toward = Vec3::new(
                height.cos() * turn.sin(),
                height.sin(),
                height.cos() * turn.cos(),
            );
            look(surfaces, &placed, (toward, pixel), &mut picture, &mut seen);
        }
    }
    let mut rest = seen.as_slice();
    surfaces
        .iter()
        .map(|surface| {
            let (own, others) = rest.split_at(surface.triangles.len());
            rest = others;
            own.to_vec()
        })
        .collect()
}

/// Draws the building as somebody in the direction `toward` sees it, and notes what shows. The
/// triangles of all surfaces are counted on.
fn look(
    surfaces: &[Surface],
    placed: &[Vec<Vec3>],
    (toward, pixel): (Vec3, f32),
    picture: &mut Vec<(f32, u32)>,
    seen: &mut [bool],
) {
    let right = Vec3::Y.cross(toward).normalize();
    let up = toward.cross(right);
    let flat: Vec<Vec<Vec3>> = placed
        .iter()
        .map(|all| {
            all.iter().map(|at| Vec3::new(at.dot(right), at.dot(up), at.dot(toward))).collect()
        })
        .collect();
    let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
    for at in flat.iter().flatten() {
        low = low.min(*at);
        high = high.max(*at);
    }
    let size = (high - low).truncate();
    if !size.is_finite() || size.min_element() < 0.0 {
        return;
    }
    let scale = (1.0 / pixel).min(WIDEST / size.max_element().max(0.001));
    let (wide, tall) = ((size.x * scale) as usize + 1, (size.y * scale) as usize + 1);
    picture.clear();
    picture.resize(wide * tall, (f32::MIN, u32::MAX));
    let mut number = 0;
    for (surface, flat) in surfaces.iter().zip(&flat) {
        // a mirrored part has its corners the other way round
        let facing = surface.place.matrix3.determinant().signum();
        for triangle in surface.triangles {
            number += 1;
            let [a, b, c] = triangle.map(|at| {
                let at = flat[at as usize] - low;
                Vec3::new(at.x * scale, at.y * scale, at.z)
            });
            let area = (b - a).truncate().perp_dot((c - a).truncate());
            if area.abs() < 1e-6 || area * facing < 0.0 && !surface.two_sided {
                continue;
            }
            let (least, most) = (a.min(b).min(c), a.max(b).max(c));
            let span = |least: f32, most: f32, end: usize| {
                let first = (least - 0.5).ceil().max(0.0) as usize;
                first..((most - 0.5).floor() + 1.0).clamp(0.0, end as f32) as usize
            };
            for y in span(least.y, most.y, tall) {
                for x in span(least.x, most.x, wide) {
                    let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let share = |from: Vec3, to: Vec3| {
                        (to - from).truncate().perp_dot(at - from.truncate()) / area
                    };
                    let [u, v, w] = [share(b, c), share(c, a), share(a, b)];
                    if u < 0.0 || v < 0.0 || w < 0.0 {
                        continue;
                    }
                    let near = a.z * u + b.z * v + c.z * w;
                    let spot = &mut picture[y * wide + x];
                    if near > spot.0 {
                        *spot = (near, number - 1);
                    }
                }
            }
        }
    }
    // (from below only what is high enough: the rest is behind the ground)
    let floor = placed.iter().flatten().map(|at| at.y).fold(f32::MAX, f32::min);
    let least = if toward.y < 0.0 { floor - CLOSEST * toward.y } else { f32::MIN };
    let mut last = u32::MAX;
    for (at, (near, number)) in picture.iter().enumerate() {
        if *number != last && *number != u32::MAX {
            let height = up.y * (((at / wide) as f32 + 0.5) / scale + low.y) + toward.y * (near + low.z);
            if height < least {
                continue;
            }
            last = *number;
            if let Some(seen) = seen.get_mut(*number as usize) {
                *seen = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The corners and the twelve triangles of a box, seen from outside.
    fn block(half: Vec3) -> (Vec<Vec3>, Vec<[u32; 3]>) {
        let corners = (0..8)
            .map(|i| {
                let side = |bit: i32| if i & bit == 0 { -1.0 } else { 1.0 };
                half * Vec3::new(side(1), side(2), side(4))
            })
            .collect();
        let faces = [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]];
        let triangles = faces.iter().flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]]).collect();
        (corners, triangles)
    }

    fn surface<'a>(
        (corners, triangles): &'a (Vec<Vec3>, Vec<[u32; 3]>),
        place: Affine3A,
        two_sided: bool,
    ) -> Surface<'a> {
        Surface { corners, triangles, place, two_sided }
    }

    fn faces(seen: &[bool]) -> Vec<bool> {
        seen.chunks_exact(2).map(|pair| pair[0] || pair[1]).collect()
    }

    #[test]
    fn all_but_the_foot_of_a_house_is_seen() {
        let house = block(Vec3::new(3.0, 2.0, 4.0));
        for place in [Affine3A::IDENTITY, Affine3A::from_scale(Vec3::new(-1.0, 1.0, 1.0))] {
            let seen = seen(&[surface(&house, place, false)], 0.08);
            assert_eq!(faces(&seen[0]), [true, true, false, true, true, true]);
        }
    }

    #[test]
    fn a_block_on_the_wall_shows_its_front_and_what_is_indoors_nothing() {
        let house = block(Vec3::splat(3.0));
        // it stands two centimetres proud of the wall at x = 3
        let stone = block(Vec3::new(0.1, 0.2, 0.3));
        let table = block(Vec3::splat(0.5));
        let seen = seen(&[
            surface(&house, Affine3A::IDENTITY, false),
            surface(&stone, Affine3A::from_translation(Vec3::new(2.92, 0.3, 0.0)), false),
            surface(&table, Affine3A::IDENTITY, true),
        ], 0.08);
        let stone = faces(&seen[1]);
        assert!(stone[1], "its front");
        assert!(!stone[0] && !stone[2], "its back and its foot");
        assert!(seen[2].iter().all(|seen| !seen));
    }

    #[test]
    fn the_underside_of_a_high_roof_is_seen_and_that_of_a_low_one_is_not() {
        let (tower, roof) = (block(Vec3::new(3.0, 8.0, 3.0)), block(Vec3::new(4.0, 0.2, 4.0)));
        let underside = |tall: f32| {
            let post = Affine3A::from_scale(Vec3::new(1.0, tall, 1.0)) * Affine3A::from_translation(Vec3::Y * 8.0);
            let cap = Affine3A::from_translation(Vec3::Y * (tall * 16.0 + 0.2));
            faces(&seen(&[surface(&tower, post, false), surface(&roof, cap, false)], 0.06)[1])[2]
        };
        assert!(underside(1.0));
        assert!(!underside(0.15));
    }

    #[test]
    fn a_leaf_is_seen_from_both_sides() {
        let corners = vec![Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Z];
        let under = (corners, vec![[0, 1, 2]]);
        assert!(!seen(&[surface(&under, Affine3A::IDENTITY, false)], 0.08)[0][0]);
        assert!(seen(&[surface(&under, Affine3A::IDENTITY, true)], 0.08)[0][0]);
    }
}
