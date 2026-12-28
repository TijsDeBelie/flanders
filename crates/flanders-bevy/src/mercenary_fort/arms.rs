//! The arms of the five captains, painted here: for the banners on their towers and for their page. Those of three are near to what history knows: the cross of Genoa, the shells of the
//! Englishman who led the White Company, the bars of Aragon.

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use game_core::mercenaries::{BOAR, FERRAN, GENOA, GRIET};

const GOLD: Vec3 = Vec3::new(0.86, 0.63, 0.18);
const RED: Vec3 = Vec3::new(0.66, 0.11, 0.09);
const BLACK: Vec3 = Vec3::new(0.09, 0.07, 0.07);
const WHITE: Vec3 = Vec3::new(0.94, 0.92, 0.86);

fn oval(p: Vec2, at: (f32, f32), half: (f32, f32), turn: f32) -> bool {
    let q = Vec2::from_angle(-turn).rotate(p - Vec2::from(at)) / Vec2::from(half);
    q.length_squared() < 1.0
}

fn within(p: Vec2, corners: &[(f32, f32)]) -> bool {
    let mut inside = false;
    for (k, &a) in corners.iter().enumerate() {
        let b = corners[(k + 1) % corners.len()];
        if (a.1 > p.y) != (b.1 > p.y) && p.x < (b.0 - a.0) * (p.y - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
    }
    inside
}

/// The colour at a place: y from -1 (below) to 1 (above), x as far as the cloth is wide.
fn colour(captain: usize, p: Vec2) -> Vec3 {
    match captain {
        BOAR => {
            // a black boar, walking to the pole
            let body = oval(p, (0.12, 0.05), (0.62, 0.36), 0.0) || oval(p, (-0.28, 0.12), (0.4, 0.4), 0.0) || oval(p, (-0.62, 0.0), (0.28, 0.2), 0.5) || within(p, &[(-0.62, 0.12), (-0.98, -0.2), (-0.9, -0.34), (-0.55, -0.2)]);
            let legs = [(-0.42, 0.06), (-0.2, 0.0), (0.38, 0.04), (0.58, 0.0)].iter().any(|&(x, bend)| within(p, &[(x - 0.1, -0.1), (x + 0.11, -0.1), (x + 0.05 - bend, -0.72), (x - 0.09 - bend, -0.72)]));
            let mane = p.x > -0.6 && p.x < 0.3 && p.y > 0.2 && p.y < 0.5 + 0.09 * (p.x * 42.0).sin().abs() - (p.x + 0.25).powi(2) * 0.8;
            let ear = within(p, &[(-0.52, 0.3), (-0.38, 0.62), (-0.32, 0.3)]);
            let tail = (p - Vec2::new(0.82, 0.2)).length() < 0.13 && (p - Vec2::new(0.82, 0.2)).length() > 0.07;
            if oval(p, (-0.6, 0.12), (0.045, 0.045), 0.0) || within(p, &[(-0.8, -0.16), (-0.72, -0.17), (-0.84, 0.1)]) {
                WHITE
            } else if body || legs || mane || ear || tail {
                BLACK
            } else {
                GOLD
            }
        }
        GENOA => if p.x.abs() < 0.2 || p.y.abs() < 0.2 { RED } else { WHITE },
        GRIET => {
            // a golden gun on its wheel
            let gun = Vec2::from_angle(-0.28).rotate(p - Vec2::new(-0.05, 0.3));
            let thick = if gun.x < -0.42 { 0.13 } else { 0.21 - 0.05 * gun.x };
            let barrel = gun.y.abs() < thick && gun.x > -0.75 && gun.x < 0.85;
            let rings = [-0.42, 0.15, 0.78].iter().any(|x| (gun.x - x).abs() < 0.055) && gun.y.abs() < thick + 0.06;
            let hub = p - Vec2::new(-0.12, -0.3);
            let far = hub.length();
            let spoke = (hub.to_angle() * 4.0).sin().abs() * far < 0.13;
            if gun.x > 0.79 && gun.y.abs() < 0.09 && gun.x < 0.86 {
                BLACK
            } else if barrel || rings || (far < 0.5 && far > 0.38) || far < 0.12 || (far < 0.4 && spoke) {
                GOLD
            } else {
                RED
            }
        }
        FERRAN => {
            // four red bars on gold
            let across = (p.x / 1.0).clamp(-1.35, 1.35);
            if ((across + 1.35) / 0.3).floor() as i32 % 2 == 1 { RED } else { GOLD }
        }
        _ => {
            // a black chevron with three golden shells on white
            let bow = p.y + p.x.abs() * 0.95 - 0.42;
            let shell = [(0.0, 0.17), (-0.56, -0.36), (0.56, -0.36)].iter().any(|&(x, y)| {
                let q = p - Vec2::new(x, y);
                let fan = q.length() < 0.155 + 0.018 * (q.to_angle() * 9.0).cos() && q.y > -0.08;
                fan || (q.x.abs() < 0.065 && q.y > -0.15 && q.y < 0.0)
            });
            if shell { GOLD } else if bow.abs() < 0.3 { BLACK } else { WHITE }
        }
    }
}

/// The arms of a captain as a picture, so many points wide and high, the pole at the left.
pub(crate) fn image(captain: usize, w: u32, h: u32) -> Image {
    let wide = w as f32 / h as f32;
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let mut sum = Vec3::ZERO;
            for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let (u, v) = ((x as f32 + dx) / w as f32, (y as f32 + dy) / h as f32);
                let p = Vec2::new((u * 2.0 - 1.0) * wide, 1.0 - v * 2.0);
                let edge = (wide - p.x.abs()).min(1.0 - p.y.abs());
                sum += if edge < 0.045 { GOLD * 0.72 } else { colour(captain, p) };
            }
            // (woven cloth: every thread a little lighter or darker)
            let weave = 0.97 + 0.03 * ((x * 7 + y * 13) % 5) as f32 / 4.0;
            data.extend((sum * 0.25 * weave).to_array().map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8));
            data.push(255);
        }
    }
    let size = Extent3d { width: w, height: h, depth_or_array_layers: 1 };
    Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_captain_has_arms_of_his_own() {
        let all: Vec<Vec<u8>> = (0..game_core::mercenaries::CAPTAINS).map(|k| image(k, 56, 40).data.expect("a picture")).collect();
        for (i, a) in all.iter().enumerate() {
            assert_eq!(a.len(), 56 * 40 * 4);
            for b in &all[i + 1..] {
                let differ = a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(a, b)| a[0].abs_diff(b[0]) as u32 + a[2].abs_diff(b[2]) as u32 > 60).count();
                assert!(differ > 500, "{differ}");
            }
        }
    }
}
