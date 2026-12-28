//! What people have on their heads and in their hands: hats and helmets, tools, weapons and shields. A tool is held at its
//! origin and goes up from there; a hat stands on a head whose neck begins at the origin, with the eyes 0.205 m higher.

use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::{Geo, IRON, LEATHER, WOOD};

const STEEL: u32 = 0xb4bac2;
const BRASS: u32 = 0xa8874a;
const CORD: u32 = 0xc9b98f;
const PALE_WOOD: u32 = 0xb08a58;

fn at(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// A handle from this height to that one, a little thinner at its ends and not quite straight.
fn handle(from: f32, to: f32, thick: f32, hex: u32) -> Geo {
    let points: Vec<Vec3> = (0..=6)
        .map(|k| {
            let t = k as f32 / 6.0;
            at(0.004 * (t * 9.0).sin(), from + (to - from) * t, 0.003 * (t * 7.0 + 1.0).cos())
        })
        .collect();
    let radii: Vec<f32> = (0..=6).map(|k| thick * (1.0 - 0.18 * (k as f32 / 3.0 - 1.0).powi(4))).collect();
    Geo::rod(&points, &radii, 7, hex).shaded(|p| 0.90 + 0.10 * (p.y * 47.0 + p.x * 180.0).sin())
}

/// A bar that bends through these points.
fn bent(points: &[[f32; 3]], thick: &[f32], segments: u32, hex: u32) -> Geo {
    Geo::rod(&points.iter().map(|&point| Vec3::from(point)).collect::<Vec<_>>(), thick, segments, hex)
}

// ---- hats -------------------------------------------------------------------------------------

/// Cloth or mail down the back and the sides of the head, open round the face: for each height half its width, half its
/// depth and how far its middle is to the front, and from what angle (from the front) it begins.
type Fall = [f32; 5];

/// Round the head: as deep as a head is.
const fn round(y: f32, r: f32, opening: f32) -> Fall {
    [y, r, r * 1.06, -0.013, opening]
}

/// Round the neck and over the shoulders.
const SHOULDERS: [Fall; 5] = [
    [-0.008, 0.297, 0.172, -0.028, 0.0],
    [0.032, 0.272, 0.146, -0.040, 0.0],
    [0.067, 0.234, 0.120, -0.046, 0.0],
    [0.092, 0.184, 0.102, -0.046, 0.30],
    [0.110, 0.143, 0.104, -0.036, 0.85],
];

fn curtain(sections: &[Fall], ripple: f32, colour: u32) -> Geo {
    const SEGMENTS: u32 = 22;
    let mut positions = Vec::new();
    let mut uvs = Vec::new();
    for &[y, wide, deep, ahead, opening] in sections {
        for i in 0..=SEGMENTS {
            let u = i as f32 / SEGMENTS as f32;
            let turn = opening + (TAU - 2.0 * opening) * u;
            let (sin, cos) = turn.sin_cos();
            let fold = 1.0 + ripple * (turn * 7.0).sin();
            // (a back is flatter than an oval)
            let cos = if cos < 0.0 && y < 0.1 { -1.05 * (-cos).powf(0.62) } else { cos };
            positions.push(at(wide * sin * fold, y, deep * cos * fold + ahead));
            uvs.push([u * 0.62, -y]);
        }
    }
    let stride = SEGMENTS + 1;
    let (mut corners, mut normals, mut picture, mut indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    // (on the shoulders it looks up)
    let lies = |y: f32| ((0.12 - y) / 0.04).clamp(0.0, 1.0) * ((y + 0.05) / 0.07).clamp(0.0, 1.0);
    // (both sides: one looks into it from the front)
    for side in [1.0_f32, -1.0] {
        let base = corners.len() as u32;
        for (place, &uv) in positions.iter().zip(&uvs) {
            corners.push((*place - side.min(0.0) * at(-place.x, 0.0, -place.z) * 0.02).to_array());
            normals.push((Vec3::new(place.x, 0.0, place.z + 0.03).normalize_or(Vec3::Z).lerp(Vec3::Y, 0.55 * lies(place.y)).normalize_or(Vec3::Y) * side).to_array());
            picture.push(uv);
        }
        for row in 0..sections.len() as u32 - 1 {
            for i in 0..SEGMENTS {
                let a = base + row * stride + i;
                let b = a + stride;
                // (the sections go from the bottom to the top, and round by the left hand)
                let quad = [a, a + 1, b + 1, a, b + 1, b];
                indices.extend(if side > 0.0 { quad } else { [quad[0], quad[2], quad[1], quad[3], quad[5], quad[4]] });
            }
        }
    }
    let shade = |p: &[f32; 3]| 0.90 + 0.10 * (p[0].atan2(p[2]) * 7.0).sin();
    let tint = Color::srgb_u8((colour >> 16) as u8, (colour >> 8) as u8, colour as u8).to_linear();
    let colours = corners.iter().map(|p| [tint.red * shade(p), tint.green * shade(p), tint.blue * shade(p), 1.0]).collect();
    Geo::from_parts(corners, normals, picture, colours, indices)
}

/// Something turned round the head, a little longer than it is wide.
fn oval(shape: Geo) -> Geo {
    shape.scaled(at(1.0, 1.0, 1.10)).moved(Vec3::NEG_Z * 0.011)
}

fn shell(profile: &[(f32, f32)], colour: u32) -> Geo {
    oval(Geo::lathe(&[profile], 26, colour))
}

/// A brim from the inside out: how far from the middle and how high, above and below.
fn brim(inner: f32, outer: f32, seat: f32, drop: f32, colour: u32) -> Geo {
    oval(Geo::lathe(
        &[&[
            (inner, seat - 0.005),
            (outer - 0.006, seat - drop - 0.004),
            (outer, seat - drop),
            (outer - 0.006, seat - drop + 0.004),
            (inner, seat + 0.004),
        ]],
        26,
        colour,
    ))
}

fn rivets(count: u32, radius: f32, y: f32, colour: u32) -> Geo {
    (0..count).fold(Geo::default(), |all, k| {
        let turn = TAU * k as f32 / count as f32;
        all.with(Geo::sphere(0.005, 6, 3, colour).moved(at(radius * turn.sin(), y, 1.10 * radius * turn.cos() - 0.011)))
    })
}

/// The shoulders below something round the head.
fn over_shoulders(low: &[Fall], head: &[Fall]) -> Vec<Fall> {
    low.iter().chain(&SHOULDERS).chain(head).copied().collect()
}

/// Mail from the rim of a helmet down to the shoulders.
fn aventail() -> Geo {
    let head = [round(0.136, 0.118, 1.12), round(0.190, 0.114, 1.12), round(0.255, 0.110, 0.95)];
    curtain(&over_shoulders(&[[-0.040, 0.306, 0.184, -0.022, 0.0]], &head), 0.010, 0x7d838a)
}

/// In the order of `hat`. Hoods, caps, rolls of cloth and felt hats are white: they are dyed (`Look::cap_dye`).
pub(crate) fn hats() -> Vec<Geo> {
    let straw = |p: Vec3| {
        let out = p.xz().length();
        0.88 + 0.12 * (out * 420.0 + p.y * 300.0).sin() * (p.x.atan2(p.z) * 40.0).cos()
    };
    let wave = |shape: Geo, much: f32| {
        // a brim that is not quite flat
        let bend = move |p: Vec3| much * (p.x.atan2(p.z) * 2.0 + 0.6).sin() * ((p.xz().length() - 0.11) / 0.1).clamp(0.0, 1.0);
        shape.bent_up(bend)
    };
    let plate = |from: f32, to: f32, low: f32, high: f32, r: f32| {
        // a piece of a helmet round the face, from one angle to another
        let (mut positions, mut normals, mut indices) = (Vec::new(), Vec::new(), Vec::new());
        let steps = 10;
        for (row, y) in [low, high].into_iter().enumerate() {
            for i in 0..=steps {
                let turn = from + (to - from) * i as f32 / steps as f32;
                let (sin, cos) = turn.sin_cos();
                let ridge = 1.0 + 0.05 * (1.0 - (turn.abs() / 0.5).min(1.0));
                positions.push([r * sin, y, 1.12 * r * cos * ridge - 0.004]);
                normals.push([sin, 0.0, cos]);
                if row == 1 && i > 0 {
                    let a = i as u32;
                    let above = steps as u32 + 1 + a;
                    indices.extend([a - 1, a, above, a - 1, above, above - 1]);
                }
            }
        }
        let grey = Color::srgb_u8(0x9a, 0xa1, 0xa9).to_linear().to_f32_array();
        let (uvs, colours) = (positions.iter().map(|p| [p[0], -p[1]]).collect(), vec![grey; positions.len()]);
        Geo::from_parts(positions, normals, uvs, colours, indices)
    };
    vec![
        // 0 a wide straw hat for the fields
        wave(
            shell(&[(0.109, 0.262), (0.113, 0.285), (0.104, 0.318), (0.082, 0.341), (0.045, 0.352), (0.0, 0.354)], 0xcbab6c)
                .with(brim(0.106, 0.232, 0.268, 0.030, 0xd2b478)),
            0.012,
        )
        .shaded(straw)
        .with(shell(&[(0.112, 0.268), (0.1165, 0.270), (0.1165, 0.288), (0.111, 0.291)], 0x6e4a34)),
        // 1 a hood that lies on the shoulders, with its long tail down the back
        curtain(
            &over_shoulders(
                &[[-0.090, 0.304, 0.190, -0.014, 0.0], [-0.084, 0.318, 0.202, -0.014, 0.0]],
                &[round(0.136, 0.116, 1.12), round(0.165, 0.116, 1.10), round(0.210, 0.116, 0.94), round(0.256, 0.113, 0.70)],
            ),
            0.018,
            0xf0f0f0,
        )
        .with(shell(&[(0.113, 0.250), (0.116, 0.272), (0.102, 0.306), (0.072, 0.335), (0.034, 0.352), (0.0, 0.357)], 0xffffff))
        .with(bent(
            &[[0.0, 0.330, -0.075], [0.006, 0.290, -0.140], [0.012, 0.215, -0.158], [0.016, 0.130, -0.166], [0.010, 0.045, -0.186]],
            &[0.034, 0.030, 0.022, 0.017, 0.010],
            7,
            0xd4d4d4,
        )),
        // 2 a felt cap with a rolled edge that hangs to one side, and a feather
        Geo::sphere(1.0, 18, 9, 0xffffff)
            .scaled(at(0.134, 0.060, 0.142))
            .turned(Quat::from_rotation_z(-0.16))
            .moved(at(0.014, 0.298, -0.014))
            .with(shell(&[(0.106, 0.240), (0.120, 0.243), (0.125, 0.258), (0.119, 0.272), (0.104, 0.276)], 0xc6bfba))
            .with(
                Geo::blade(&[(0.0, 0.003, 0.002), (0.05, 0.013, 0.003), (0.13, 0.011, 0.003), (0.19, 0.001, 0.001)], 0xffffff)
                    // (as light as it is whatever the colour of the cap)
                    .shaded(|_| 3.2)
                    .turned(Quat::from_euler(EulerRot::YXZ, FRAC_PI_2, 0.0, 0.0) * Quat::from_rotation_z(0.55))
                    .moved(at(-0.112, 0.262, 0.035)),
            ),
        // 3 a pointed helmet with a guard for the nose, and mail behind it
        shell(&[(0.110, 0.240), (0.1155, 0.254), (0.113, 0.283), (0.097, 0.322), (0.066, 0.360), (0.030, 0.389), (0.0, 0.402)], 0x9ba1a8)
            .with(shell(&[(0.112, 0.236), (0.1205, 0.238), (0.1205, 0.262), (0.113, 0.265)], 0x7b8187))
            .with(Geo::boxed(at(0.020, 0.088, 0.007), 0x8b9198, at(0.0, 0.205, 0.128)))
            .with((0..4).fold(Geo::default(), |all, k| {
                let turn = Quat::from_rotation_y(k as f32 * FRAC_PI_2);
                let rib = [[0.0, 0.262, 0.123], [0.0, 0.322, 0.103], [0.0, 0.362, 0.068], [0.0, 0.400, 0.004]];
                all.with(bent(&rib, &[0.006, 0.006, 0.005, 0.004], 4, 0x7b8187).turned(turn))
            }))
            .with(rivets(10, 0.121, 0.250, BRASS))
            .with(aventail()),
        // 4 the foot soldier's iron hat, with a comb and a wide brim
        shell(&[(0.110, 0.244), (0.113, 0.266), (0.106, 0.298), (0.084, 0.328), (0.045, 0.347), (0.0, 0.352)], 0x9aa1a8)
            .with(brim(0.106, 0.186, 0.262, 0.036, 0x888f97))
            .with(Geo::slab(&[(-0.112, 0.262, 0.001), (-0.095, 0.322, 0.004), (-0.045, 0.358, 0.005), (0.045, 0.358, 0.005), (0.095, 0.322, 0.004), (0.112, 0.262, 0.001), (0.0, 0.30, 0.006)], 0xa6adb4).turned(Quat::from_rotation_y(FRAC_PI_2)).moved(at(0.0, 0.006, -0.011)))
            .with(rivets(12, 0.114, 0.268, 0xbfc5ca))
            .with(aventail()),
        // 5 the knight's great helmet: closed but for a slit before the eyes
        shell(&[(0.121, 0.216), (0.124, 0.250), (0.118, 0.296), (0.092, 0.332), (0.050, 0.350), (0.0, 0.356)], 0x9aa1a9)
            .with(curtain(&[round(0.030, 0.129, 0.98), round(0.100, 0.127, 0.98), round(0.216, 0.122, 0.98)], 0.0, 0x959ca4))
            .with(plate(-1.10, 1.10, 0.030, 0.193, 0.124))
            .with(Geo::boxed(at(0.018, 0.160, 0.006), BRASS, at(0.0, 0.110, 0.142)))
            .with(shell(&[(0.121, 0.214), (0.1285, 0.216), (0.1285, 0.232), (0.123, 0.234)], BRASS))
            .with([-1.0, 1.0].into_iter().fold(Geo::default(), |all, side: f32| {
                let holes = (0..6).fold(Geo::default(), |all, k| {
                    let (column, row) = ((k % 2) as f32, (k / 2) as f32);
                    let turn = side * (0.30 + 0.17 * column);
                    let place = at(0.1255 * turn.sin(), 0.075 + 0.030 * row, 0.141 * turn.cos() - 0.004);
                    all.with(Geo::sphere(0.0062, 6, 3, 0x22252a).moved(place))
                });
                all.with(holes)
            }))
            .with(aventail()),
        // 6 a woman's veil over a close cap
        curtain(
            &[
                [-0.110, 0.186, 0.150, -0.062, 1.50],
                [-0.030, 0.186, 0.146, -0.060, 1.46],
                [0.040, 0.158, 0.132, -0.056, 1.42],
                [0.090, 0.134, 0.130, -0.036, 1.34],
                round(0.160, 0.118, 1.18),
                round(0.215, 0.114, 0.98),
                round(0.262, 0.109, 0.62),
            ],
            0.022,
            0xe2dac8,
        )
        .with(shell(&[(0.106, 0.250), (0.110, 0.268), (0.100, 0.302), (0.075, 0.328), (0.040, 0.343), (0.0, 0.347)], 0xe6dfce))
        .with(shell(&[(0.108, 0.246), (0.1135, 0.248), (0.1125, 0.264), (0.107, 0.266)], 0xbfae90)),
        // 7 an outlaw's hood with a cloth before his mouth
        curtain(
            &over_shoulders(&[[-0.070, 0.314, 0.196, -0.016, 0.0]], &[round(0.136, 0.117, 1.05), round(0.160, 0.117, 1.02), round(0.215, 0.116, 0.86), round(0.258, 0.112, 0.62)]),
            0.022,
            0x3d3a36,
        )
        .with(shell(&[(0.112, 0.250), (0.115, 0.272), (0.100, 0.306), (0.070, 0.333), (0.0, 0.350)], 0x45413c))
        .with({
            let cloth = plate(-1.15, 1.15, 0.070, 0.168, 0.106);
            cloth.scaled(at(0.93, 1.0, 1.02)).recoloured(0x5b2f2a)
        }),
        // 8 a merchant's roll of cloth, with its end over the shoulder
        {
            let ring: Vec<Vec3> = (0..=20)
                .map(|k| {
                    let turn = k as f32 / 20.0 * TAU;
                    at(0.112 * turn.sin(), 0.266 + 0.006 * (turn * 3.0).sin(), 0.122 * turn.cos() - 0.011)
                })
                .collect();
            let thick: Vec<f32> = (0..=20).map(|k| 0.030 + 0.003 * (k as f32 * 2.1).sin()).collect();
            Geo::rod(&ring, &thick, 8, 0xffffff)
                .shaded(|p| 0.86 + 0.14 * (p.x.atan2(p.z) * 16.0 + p.y * 60.0).sin())
                .with(shell(&[(0.108, 0.262), (0.100, 0.300), (0.070, 0.326), (0.0, 0.338)], 0xdadada))
                .with(bent(
                    &[[-0.090, 0.300, 0.0], [-0.142, 0.268, 0.006], [-0.156, 0.180, 0.010], [-0.152, 0.080, 0.022], [-0.150, 0.0, 0.050]],
                    &[0.030, 0.036, 0.026, 0.026, 0.020],
                    6,
                    0xeaeaea,
                ))
        },
        // 9 a broad felt hat for the road
        wave(
            shell(&[(0.108, 0.260), (0.112, 0.284), (0.102, 0.322), (0.072, 0.342), (0.0, 0.350)], 0xffffff).with(brim(0.106, 0.196, 0.266, 0.004, 0xe0e0e0)),
            -0.022,
        ),
    ]
}

// ---- tools ------------------------------------------------------------------------------------

/// A tilting lance up to so far before the hand.
fn lance(reach: f32) -> Geo {
    let stripe = 0.31;
    let thick = |y: f32| 0.046 - 0.006 * y;
    let mut all = Geo::taper(Vec3::Y * -0.75, Vec3::Y * -0.08, 0.036, 0.040, WOOD).with(Geo::cylinder(0.035, 0.15, 0.17, 10, IRON).moved(Vec3::Y * 0.17));
    for k in 0..(reach / stripe).ceil() as usize {
        let (from, to) = (k as f32 * stripe - 0.08, ((k + 1) as f32 * stripe).min(reach + 0.02) - 0.08);
        all = all.with(Geo::taper(Vec3::Y * from, Vec3::Y * to, thick(from), thick(to), if k % 2 == 0 { 0xb23a2e } else { 0xe6dcc4 }));
    }
    all
}

/// Logs that were split, side by side: where each lies, how thick it is and how far it is turned.
fn logs() -> Geo {
    [(0.0, 0.0, 0.052, 0.4), (0.0, 0.092, 0.047, 2.0), (0.075, 0.045, 0.045, 3.6)].into_iter().fold(Geo::default(), |all, (y, z, r, turn): (f32, f32, f32, f32)| {
        let long = 0.60 + 0.05 * turn.sin();
        let bark = Geo::lathe(&[&[(r, -long * 0.5), (r * 1.04, 0.0), (r, long * 0.5)]], 8, 0x5c4129).shaded(|p| 0.82 + 0.18 * (p.x.atan2(p.z) * 9.0 + p.y * 14.0).sin());
        let ends = Geo::lathe(&[&[(0.0, -long * 0.5), (r, -long * 0.5)], &[(r, long * 0.5), (0.0, long * 0.5)]], 8, 0xc9a672);
        all.with(bark.with(ends).turned(Quat::from_rotation_z(FRAC_PI_2) * Quat::from_rotation_y(turn)).moved(at(0.16, y, z)))
    })
}

/// In the order of `tool`, which begins at 1.
pub(crate) fn tools() -> Vec<Geo> {
    let b = |w, h, d, hex, x, y, z| Geo::boxed(at(w, h, d), hex, at(x, y, z));
    // the edge of a blade goes before
    let ahead = Quat::from_rotation_y(-FRAC_PI_2);
    let bow = {
        let stave: Vec<Vec3> = (-8..=8)
            .map(|k| {
                let t = k as f32 / 8.0;
                // (the ends turn away from the archer again)
                at(0.0, 0.66 * t, -0.20 * t.abs().powf(1.8) + 0.035 * ((t.abs() - 0.8) / 0.2).max(0.0).powi(2))
            })
            .collect();
        let thick: Vec<f32> = (-8..=8).map(|k| 0.0165 - 0.010 * (k as f32 / 8.0).abs().powf(1.4)).collect();
        let ends = [stave[0], stave[16]];
        Geo::rod(&stave, &thick, 7, 0x9a6a3a)
            .with(Geo::cylinder(0.020, 0.020, 0.13, 8, LEATHER))
            .with(Geo::rod(&ends, &[0.0035], 4, 0xe4dcc4))
    };
    let sword = {
        let steel = Geo::blade(&[(0.095, 0.027, 0.0060), (0.50, 0.023, 0.0052), (0.76, 0.018, 0.0042), (0.86, 0.011, 0.0030), (0.91, 0.001, 0.0010)], 0xd3d8de);
        // (a groove down the middle, and edges that shine)
        steel
            .shaded(|p| if p.x.abs() < 0.004 && p.y < 0.62 { 0.62 } else { 1.0 })
            .with(bent(&[[-0.105, 0.112, 0.0], [-0.055, 0.092, 0.0], [0.0, 0.088, 0.0], [0.055, 0.092, 0.0], [0.105, 0.112, 0.0]], &[0.012, 0.010, 0.012, 0.010, 0.012], 6, BRASS))
            .with(Geo::lathe(&[&[(0.013, -0.080), (0.0165, -0.040), (0.0175, 0.010), (0.015, 0.080)]], 8, 0x4a2f20).shaded(|p| 0.80 + 0.20 * (p.y * 260.0).sin()))
            .with(Geo::sphere(0.027, 10, 6, BRASS).scaled(at(1.0, 0.95, 0.60)).moved(Vec3::Y * -0.102))
            .turned(ahead)
    };
    let bucket = {
        let stave = |p: Vec3| if (p.x.atan2(p.z) * 7.0).sin().abs() < 0.16 { 0.62 } else { 0.92 + 0.08 * (p.y * 60.0).sin() };
        let wood = Geo::lathe(&[&[(0.0, -0.40), (0.100, -0.40)], &[(0.102, -0.40), (0.128, -0.17)], &[(0.128, -0.17), (0.115, -0.17)], &[(0.115, -0.17), (0.092, -0.385)], &[(0.092, -0.385), (0.0, -0.385)]], 16, 0x84603c).shaded(stave);
        let hoop = |y: f32, r: f32| Geo::lathe(&[&[(r, y - 0.011), (r + 0.004, y - 0.011), (r + 0.006, y + 0.011), (r, y + 0.011)]], 16, 0x5c6066);
        wood.with(hoop(-0.355, 0.106)).with(hoop(-0.205, 0.123)).moved(at(BUCKET_AT.x, 0.0, BUCKET_AT.y)).with(bent(
            &[
                [BUCKET_AT.x - 0.124, -0.185, BUCKET_AT.y],
                [BUCKET_AT.x - 0.098, -0.070, BUCKET_AT.y * 0.6],
                [-0.030, 0.0, 0.0],
                [0.030, 0.0, 0.0],
                [BUCKET_AT.x + 0.108, -0.070, BUCKET_AT.y * 0.6],
                [BUCKET_AT.x + 0.124, -0.185, BUCKET_AT.y],
            ],
            &[0.006, 0.006, 0.011, 0.011, 0.006, 0.006],
            5,
            0x5c6066,
        ))
    };
    let crossbow = {
        let stock = Geo::boxed(at(0.046, 0.40, 0.058), 0x7a5230, at(0.0, 0.30, 0.0)).with(Geo::boxed(at(0.040, 0.36, 0.046), 0x6e4829, at(0.0, -0.06, 0.006)));
        let arms = bent(&[[-0.34, 0.375, 0.0], [-0.24, 0.445, 0.0], [-0.12, 0.485, 0.0], [0.0, 0.495, 0.0], [0.12, 0.485, 0.0], [0.24, 0.445, 0.0], [0.34, 0.375, 0.0]], &[0.007, 0.011, 0.014, 0.016, 0.014, 0.011, 0.007], 6, 0x8f969e);
        let string = bent(&[[-0.34, 0.375, 0.0], [0.0, 0.175, -0.034], [0.34, 0.375, 0.0]], &[0.0035], 4, 0xe4dcc4);
        // (level, the back of the bow is below and what lies on the stock is above it: that is away from z)
        let bolt = bent(&[[0.0, 0.19, -0.036], [0.0, 0.54, -0.036]], &[0.0055], 5, PALE_WOOD).with(Geo::cone(0.011, 0.045, 5, STEEL).moved(at(0.0, 0.56, -0.036)));
        let stirrup = bent(&[[-0.035, 0.50, 0.0], [-0.045, 0.56, 0.0], [-0.030, 0.605, 0.0], [0.030, 0.605, 0.0], [0.045, 0.56, 0.0], [0.035, 0.50, 0.0]], &[0.006], 5, IRON);
        let lashing = Geo::boxed(at(0.056, 0.070, 0.070), 0x4a3320, at(0.0, 0.485, 0.0));
        let trigger = bent(&[[0.0, 0.16, 0.030], [0.0, 0.05, 0.062], [0.0, -0.10, 0.056]], &[0.006], 5, IRON);
        stock.with(arms).with(string).with(bolt).with(stirrup).with(lashing).with(trigger).with(Geo::sphere(0.018, 7, 4, 0xd8cdb4).moved(at(0.0, 0.175, -0.026)))
    };
    let basket = {
        let weave = |p: Vec3| 0.80 + 0.20 * ((p.x.atan2(p.z) * 16.0).sin() * (p.y * 190.0).sin()).signum();
        let r = |y: f32| 0.125 + 0.055 * ((y + 0.20) / 0.17).clamp(0.0, 1.0).powf(0.7);
        let side = [(r(-0.20), -0.20), (r(-0.15), -0.15), (r(-0.09), -0.09), (r(-0.03), -0.03)];
        let inside = [(0.166, -0.03), (0.150, -0.09)];
        let body = Geo::lathe(&[&[(0.0, -0.20), (0.125, -0.20)], &side, &inside], 20, 0xb08a52).shaded(weave);
        let rim: Vec<Vec3> = (0..=20).map(|k| at(0.176 * (k as f32 / 20.0 * TAU).sin(), -0.026, 0.176 * (k as f32 / 20.0 * TAU).cos())).collect();
        let arch: Vec<Vec3> = (0..=8).map(|k| { let a = k as f32 / 8.0 * PI; at(0.172 * a.cos(), -0.03 + 0.165 * a.sin(), 0.0) }).collect();
        let load = [(0.02, 0.05, 0xa8402c), (-0.07, 0.03, 0xb8883a), (0.07, -0.04, 0x9a3a2a), (-0.02, -0.07, 0xb5923e), (0.0, 0.0, 0xa84a30), (-0.09, -0.05, 0x8a9a3e), (0.09, 0.05, 0xb0813a)];
        let load = load.into_iter().fold(Geo::default(), |all, (x, z, hex)| all.with(Geo::sphere(0.044, 8, 5, hex).moved(at(x, -0.055, z))));
        body.with(Geo::rod(&rim, &[0.011], 6, 0x9a7440)).with(Geo::rod(&arch, &[0.009], 6, 0x9a7440)).with(load).moved(at(0.0, -0.12, 0.0)).turned(Quat::from_rotation_y(FRAC_PI_2)).moved(at(-0.055, -0.01, 0.0))
    };
    vec![
        // 1 a felling axe
        handle(-0.17, 0.74, 0.017, PALE_WOOD)
            .with(Geo::slab(&[(-0.036, 0.635, 0.019), (-0.036, 0.705, 0.019), (0.028, 0.702, 0.015), (0.118, 0.752, 0.004), (0.150, 0.700, 0.001), (0.152, 0.630, 0.001), (0.124, 0.572, 0.004), (0.040, 0.640, 0.015)], 0x9aa1a9))
            .turned(ahead),
        // 2 a pickaxe
        handle(-0.20, 0.76, 0.018, PALE_WOOD)
            .with(bent(&[[-0.310, 0.655, 0.0], [-0.190, 0.728, 0.0], [-0.050, 0.762, 0.0], [0.050, 0.762, 0.0], [0.190, 0.728, 0.0], [0.310, 0.655, 0.0]], &[0.004, 0.014, 0.022, 0.022, 0.014, 0.004], 6, 0x858c94))
            .with(b(0.060, 0.066, 0.052, 0x767d85, 0.0, 0.762, 0.0))
            .turned(ahead),
        // 3 a hammer
        handle(-0.12, 0.42, 0.015, PALE_WOOD)
            .with(b(0.110, 0.052, 0.050, 0x6a6f77, 0.012, 0.420, 0.0))
            .with(b(0.030, 0.062, 0.060, 0x7b8189, 0.072, 0.420, 0.0))
            .with(Geo::blade(&[(0.0, 0.026, 0.026), (0.060, 0.026, 0.003)], 0x6a6f77).turned(Quat::from_rotation_z(FRAC_PI_2)).moved(at(-0.043, 0.420, 0.0)))
            .turned(ahead),
        // 4 a pitchfork
        handle(-0.42, 1.12, 0.0155, PALE_WOOD).with([-1.0, 0.0, 1.0].into_iter().fold(Geo::cylinder(0.019, 0.022, 0.12, 8, 0x767d85).moved(Vec3::Y * 1.11), |all, side: f32| {
            all.with(bent(
                &[[0.0, 1.150, 0.0], [0.085 * side, 1.185, 0.004], [0.112 * side, 1.250, 0.014], [0.106 * side, 1.350, 0.018], [0.098 * side, 1.470, 0.002]],
                &[0.011, 0.010, 0.009, 0.007, 0.002],
                5,
                0x858c94,
            ))
        })),
        // 5 a spear with a blade like a leaf
        handle(-0.55, 1.62, 0.0150, 0x9a7448)
            .with(Geo::cone(0.021, 0.16, 8, 0x9aa1a9).moved(Vec3::Y * 1.66))
            .with(Geo::blade(&[(1.660, 0.013, 0.011), (1.715, 0.036, 0.009), (1.770, 0.034, 0.008), (1.870, 0.018, 0.006), (1.950, 0.001, 0.001)], 0xccd2d8))
            .with(Geo::cone(0.018, 0.10, 6, 0x858c94).turned(Quat::from_rotation_x(PI)).moved(Vec3::Y * -0.58)),
        // 6 a bow and its string
        bow,
        // 7 a sword
        sword,
        // 8 a staff for a long way
        bent(
            &[[0.004, -0.78, 0.0], [-0.008, -0.35, 0.006], [0.0, 0.0, 0.0], [0.012, 0.42, -0.006], [-0.004, 0.80, 0.004], [0.006, 1.02, 0.0]],
            &[0.013, 0.016, 0.017, 0.018, 0.019, 0.022],
            7,
            0x7a5534,
        )
        .with(Geo::ellipsoid(at(0.036, 0.030, 0.034), 0x6e4a2c, at(0.006, 1.035, 0.0), 0.3, 1)),
        // 9 a torch
        handle(-0.20, 0.56, 0.016, WOOD).with(Geo::cylinder(0.036, 0.026, 0.14, 8, 0x4a3a2a).moved(Vec3::Y * 0.60)).with(Geo::ellipsoid(at(0.045, 0.095, 0.045), 0xff9a2a, at(0.0, 0.74, 0.0), 0.0, 1)),
        // 10 a bucket
        bucket,
        // 11 a club
        Geo::lathe(&[&[(0.0, -0.18), (0.034, -0.17), (0.030, 0.0), (0.040, 0.24), (0.082, 0.52), (0.118, 0.74), (0.112, 0.88), (0.060, 0.95), (0.0, 0.96)]], 11, 0x5f432a)
            .shaded(|p| 0.82 + 0.18 * (p.x.atan2(p.z) * 5.0 + p.y * 17.0).sin())
            .with((0..9).fold(Geo::default(), |all, k| {
                let (turn, y) = (k as f32 * 2.4, 0.60 + 0.032 * k as f32);
                let r = if y > 0.72 { 0.116 } else { 0.098 };
                all.with(Geo::cone(0.016, 0.055, 5, IRON).turned(Quat::from_rotation_arc(Vec3::Y, at(turn.sin(), 0.15, turn.cos()).normalize())).moved(at(r * turn.sin(), y, r * turn.cos())))
            })),
        // 12 a hoe
        handle(-0.40, 1.21, 0.0155, PALE_WOOD)
            .with(bent(&[[0.0, 1.185, 0.0], [0.0, 1.215, 0.045], [0.0, 1.200, 0.090]], &[0.017, 0.012, 0.010], 6, 0x767d85))
            .with(Geo::slab(&[(-0.060, 0.0, 0.005), (0.060, 0.0, 0.005), (0.092, 0.165, 0.002), (-0.092, 0.165, 0.002)], 0x8f969e).turned(Quat::from_rotation_x(FRAC_PI_2)).moved(at(0.0, 1.198, 0.080))),
        // 13 a crossbow, drawn
        crossbow,
        // 14 a sack, tied at its neck
        Geo::lathe(&[&[(0.0, -0.245), (0.090, -0.235), (0.150, -0.180), (0.170, -0.080), (0.158, 0.020), (0.118, 0.110), (0.050, 0.170), (0.034, 0.190), (0.056, 0.232), (0.030, 0.240)]], 14, 0xbfa97a)
            .scaled(at(1.0, 1.0, 0.82))
            .shaded(|p| 0.90 + 0.10 * (p.x.atan2(p.z) * 6.0 + p.y * 9.0).sin())
            .with(Geo::cylinder(0.041, 0.041, 0.018, 9, CORD).scaled(at(1.0, 1.0, 0.86)).moved(Vec3::Y * 0.187))
            .moved(at(0.16, -0.01, 0.05)),
        // 15 split wood
        logs().moved(Vec3::Y * 0.03),
        // 16 a basket
        basket,
        // 17 a lance: striped, with a guard before the hand and a blunt crown for a tip
        lance(3.1).with(Geo::cylinder(0.05, 0.03, 0.09, 8, IRON).moved(Vec3::Y * 3.14)),
        // 18 what is left of it
        lance(0.95).with(Geo::cone(0.05, 0.30, 5, 0xd2b283).moved(at(0.012, 1.06, 0.0))).with(Geo::cone(0.03, 0.42, 4, 0xc49f6c).moved(at(-0.02, 1.10, 0.01))),
        // 19 a goedendag: a staff that grows thicker, bound with iron, and a point on it
        Geo::lathe(&[&[(0.0, -0.62), (0.014, -0.60), (0.0155, 0.10), (0.020, 0.50), (0.033, 0.84), (0.034, 0.90), (0.0, 0.905)]], 10, 0x8a6238)
            .shaded(|p| 0.88 + 0.12 * (p.x.atan2(p.z) * 3.0 + p.y * 9.0).sin())
            .with(Geo::cylinder(0.0375, 0.0360, 0.060, 10, IRON).moved(Vec3::Y * 0.880))
            .with(Geo::cylinder(0.0320, 0.0305, 0.022, 10, IRON).moved(Vec3::Y * 0.770))
            .with(Geo::cone(0.0155, 0.22, 4, 0xc4cad1).moved(Vec3::Y * 1.015)),
    ]
}

/// Where the middle of a bucket is from the hand (to the side and ahead), and how high the water stands in it.
pub(crate) const BUCKET_AT: Vec2 = Vec2::new(-0.065, 0.075);
pub(crate) const WATER: f32 = -0.215;

// ---- shields ----------------------------------------------------------------------------------

/// What part of the picture with somebody's arms shows them; a strip below it is white, for what has a colour of its own.
pub(crate) const PICTURE: f32 = 0.875;
pub(crate) const WHITE: [f32; 2] = [0.5, 0.965];

/// A shield whose edge is this far from the middle at each height, bent round its bearer.
fn board(rows: &[(f32, f32)], round: f32, dome: f32, edge: u32) -> Geo {
    const COLUMNS: usize = 8;
    let (top, low) = (rows[0].0, rows[rows.len() - 1].0);
    let most = rows.iter().fold(0.0_f32, |most, row| most.max(row.1));
    let middle = (top + low) * 0.5;
    let place = |row: usize, column: usize, back: f32| {
        let (y, wide) = rows[row];
        let x = wide * (column as f32 / COLUMNS as f32 * 2.0 - 1.0);
        let bulge = dome * (1.0 - ((x / most).powi(2) + ((y - middle) / (top - middle)).powi(2)).min(1.0));
        at(x, y, bulge - round * x * x - back)
    };
    let linear = |hex: u32| Color::srgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8).to_linear().to_f32_array();
    let (mut positions, mut normals, mut uvs, mut colours, mut indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (side, back) in [(1.0, 0.0), (-1.0, 0.016)] {
        let base = positions.len() as u32;
        for row in 0..rows.len() {
            for column in 0..=COLUMNS {
                let here = place(row, column, back);
                let flat = |a: usize, b: usize| place(b, column, back) - place(a, column, back);
                let up = flat((row + 1).min(rows.len() - 1), row.saturating_sub(1));
                let bend = 2.0 * round * here.x + 2.0 * dome * here.x / (most * most);
                let across = at(1.0, 0.0, -bend);
                positions.push(here.to_array());
                normals.push((across.cross(up).normalize_or(Vec3::Z) * side).to_array());
                if side > 0.0 {
                    uvs.push([0.5 + 0.49 * here.x / most, (top - here.y) / (top - low) * PICTURE]);
                    colours.push([1.0; 4]);
                } else {
                    // the boards at the back
                    let plank = if (here.x * 11.0).floor() as i32 % 2 == 0 { 0x7d5c3a } else { 0x6c4e30 };
                    uvs.push(WHITE);
                    colours.push(linear(plank));
                }
            }
        }
        let stride = COLUMNS as u32 + 1;
        for row in 0..rows.len() as u32 - 1 {
            for column in 0..COLUMNS as u32 {
                let a = base + row * stride + column;
                let quad = [a, a + stride, a + stride + 1, a, a + stride + 1, a + 1];
                indices.extend(if side > 0.0 { quad } else { [quad[0], quad[2], quad[1], quad[3], quad[5], quad[4]] });
            }
        }
    }
    let last = rows.len() - 1;
    let mut rim: Vec<Vec3> = (0..=COLUMNS).map(|column| place(0, column, 0.008)).collect();
    rim.extend((1..=last).map(|row| place(row, COLUMNS, 0.008)));
    rim.extend((1..COLUMNS).rev().map(|column| place(last, column, 0.008)).filter(|_| rows[last].1 > 0.02));
    rim.extend((0..=last).rev().map(|row| place(row, 0, 0.008)));
    let straps = [-0.075, 0.075].into_iter().fold(Geo::default(), |all, x: f32| all.with(Geo::boxed(at(0.034, 0.17, 0.010), 0x3f2a1a, at(x, 0.04, dome - round * x * x - 0.030))));
    Geo::from_parts(positions, normals, uvs, colours, indices).with(Geo::rod(&rim, &[0.0115], 6, edge).in_white()).with(straps.in_white())
}

/// Round with a boss, and pointed.
pub(crate) fn shields() -> Vec<Geo> {
    let round: Vec<(f32, f32)> = (0..=12)
        .map(|k| {
            let turn = k as f32 / 12.0 * PI;
            (0.33 * turn.cos(), (0.33 * turn.sin()).max(0.006))
        })
        .collect();
    let pointed = [(0.300, 0.255), (0.240, 0.262), (0.150, 0.262), (0.060, 0.254), (-0.030, 0.232), (-0.120, 0.194), (-0.210, 0.142), (-0.290, 0.082), (-0.350, 0.030), (-0.372, 0.004)];
    let nails = (0..8).fold(Geo::default(), |all, k| {
        let turn = k as f32 / 8.0 * TAU + 0.2;
        all.with(Geo::sphere(0.009, 6, 3, 0x9aa1a9).moved(at(0.295 * turn.sin(), 0.295 * turn.cos(), 0.012)))
    });
    let boss = Geo::dome(0.075, 14, 5, 1.35, 0xa4abb2).turned(Quat::from_rotation_x(FRAC_PI_2)).scaled(at(1.0, 1.0, 0.85)).moved(Vec3::Z * 0.030);
    let ring = Geo::cylinder(0.098, 0.102, 0.010, 16, 0x868d95).turned(Quat::from_rotation_x(FRAC_PI_2)).moved(Vec3::Z * 0.047);
    vec![board(&round, 0.0, 0.045, 0x6f767e).with(boss.with(ring).with(nails).in_white()), board(&pointed, 1.05, 0.0, 0x8f979f)]
}

/// An arrow, its point at the origin.
pub(crate) fn arrow(feather: u32) -> Geo {
    Geo::rod(&[Vec3::ZERO, Vec3::Y * 0.62], &[0.0045], 4, PALE_WOOD).with([0.0, PI * 2.0 / 3.0, PI * 4.0 / 3.0].into_iter().fold(Geo::default(), |all, turn| {
        let vane = Geo::slab(&[(0.004, 0.0, 0.0012), (0.022, 0.030, 0.0012), (0.022, 0.095, 0.0012), (0.004, 0.120, 0.0012)], feather);
        all.with(vane.turned(Quat::from_rotation_y(turn)).moved(Vec3::Y * 0.49))
    }))
}
