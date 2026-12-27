//! Faces: skin with colour in it, hair in several cuts, and beards. They are made from the head of `people.glb`, whose
//! crown is at y = 1.75 m, its eyes at 1.633, its mouth at 1.5625 and its chin at 1.53.

use bevy::prelude::*;
use std::f32::consts::TAU;

use super::Geo;
use crate::clothes::{Bones, Cloth, Weights, between, whole};

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Face {
    #[default]
    Man,
    /// With stubble, and lines.
    Rough,
    Woman,
    /// Without hair on top.
    Bald,
}

impl Face {
    pub(crate) const ALL: [Self; 4] = [Self::Man, Self::Rough, Self::Woman, Self::Bald];
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Cut {
    #[default]
    Short,
    /// Down to the jaw, with a fringe.
    Page,
    /// Only a ring of it.
    Ring,
    /// A woman's: in a knot, in two braids, or loose down the back.
    Knot,
    Braids,
    Loose,
}

impl Cut {
    pub(crate) const ALL: [Self; 6] = [Self::Short, Self::Page, Self::Ring, Self::Knot, Self::Braids, Self::Loose];

    pub(crate) fn woman(self) -> bool {
        matches!(self, Self::Knot | Self::Braids | Self::Loose)
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Beard {
    #[default]
    None,
    Moustache,
    Short,
    Full,
}

impl Beard {
    pub(crate) const ALL: [Self; 4] = [Self::None, Self::Moustache, Self::Short, Self::Full];
}

fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How much of a round spot there is at a place: 1 in its middle, 0 from this far on.
fn spot(at: Vec3, middle: [f32; 2], size: [f32; 2]) -> f32 {
    let off = Vec2::new((at.x.abs() - middle[0]) / size[0], (at.y - middle[1]) / size[1]).length();
    if at.z < 0.02 { 0.0 } else { smooth(1.0, 0.35, off) }
}

/// Where a beard of this kind grows, from 0 to 1.
fn grows(beard: Beard, at: Vec3) -> f32 {
    if beard == Beard::None || !(1.49..1.62).contains(&at.y) {
        return 0.0;
    }
    let x = at.x.abs();
    let lip = smooth(1.5645, 1.570, at.y) * smooth(1.586, 1.578, at.y) * smooth(0.036, 0.026, x) * smooth(0.055, 0.070, at.z);
    if beard == Beard::Moustache {
        return lip;
    }
    let cheek = 1.563 + 0.55 * (x - 0.030).max(0.0);
    let jaw = smooth(cheek + 0.007, cheek - 0.008, at.y) * smooth(-0.030, -0.006, at.z) * smooth(1.503, 1.522, at.y);
    let mouth = Vec2::new(x / 0.026, (at.y - 1.5615) / 0.0065).length();
    jaw.max(lip) * if at.z > 0.05 { smooth(0.95, 1.5, mouth) } else { 1.0 }
}

pub(crate) fn skin(body: Cloth, hair: &Cloth, face: Face, level: usize) -> Cloth {
    let woman = face == Face::Woman;
    // Skin and hair of the model are one surface, cut in two along a ragged line: here all of it is skin, down to the
    // wrists. (Hair lies on it.)
    let under = hair.clone().evened([1.0; 3]);
    // (from afar the hair has holes that would show)
    let under = if face == Face::Bald || level == 2 { under } else { under.cut(|at| at.z > -0.055 && at.y < 1.735) };
    let whole = body.with(under).clipped(|at| if at.y > 1.2 { 1.0 } else { 0.935 - at.y });
    let mut cloth = whole.eased(10, |at| ridge(at)).painted(move |at| {
        if at.y < 1.40 {
            // hands: darker between the fingers, and used to work
            let low = smooth(0.90, 0.78, at.y);
            return [1.0 - 0.05 * low, 1.0 - 0.13 * low, 1.0 - 0.15 * low];
        }
        let lips = spot(at, [0.0, 1.5622], [0.032, 0.0105]) * smooth(0.070, 0.080, at.z);
        let cheeks = spot(at, [0.052, 1.592], [0.034, 0.030]);
        let sockets = spot(at, [0.034, 1.637], [0.030, 0.017]);
        let nose = spot(at, [0.0, 1.592], [0.017, 0.013]) * smooth(0.09, 0.105, at.z);
        let ears = smooth(0.082, 0.092, at.x.abs()) * smooth(1.57, 1.59, at.y) * smooth(1.67, 1.65, at.y);
        let chin = smooth(1.536, 1.512, at.y) * smooth(0.085, 0.045, at.z);
        let stubble = if face == Face::Rough { grows(Beard::Short, at) } else { 0.0 };
        let lines = if face == Face::Rough || face == Face::Bald {
            spot(at, [0.0, 1.685], [0.055, 0.020]) * (0.5 + 0.5 * (at.y * 900.0).sin()) + spot(at, [0.040, 1.582], [0.010, 0.022])
        } else {
            0.0
        };
        let red = if woman { 1.0 } else { 0.62 };
        let mut tint = [1.0_f32; 3];
        for (much, with) in [
            (lips * red, [0.80, 0.42, 0.42]),
            (cheeks * if woman { 0.8 } else { 0.6 }, [1.0, 0.80, 0.77]),
            (nose * 0.6, [1.0, 0.82, 0.78]),
            (ears * 0.8, [0.96, 0.76, 0.72]),
            (sockets * if woman { 0.35 } else { 0.55 }, [0.74, 0.64, 0.62]),
            (chin, [0.72, 0.64, 0.61]),
            (stubble * 0.75, [0.64, 0.62, 0.63]),
            (lines * 0.35, [0.74, 0.66, 0.62]),
        ] {
            for k in 0..3 {
                tint[k] *= 1.0 + (with[k] - 1.0) * much;
            }
        }
        tint
    });
    if woman {
        cloth = cloth.shaped(|at, _| slender(at));
    }
    cloth.smoothed().unwoven()
}

/// Where the model's own brows bulge, in a frown.
fn ridge(at: Vec3) -> f32 {
    if at.z < 0.035 { 0.0 } else { smooth(1.6370, 1.6425, at.y) * smooth(1.690, 1.676, at.y) * smooth(0.080, 0.066, at.x.abs()) }
}

/// A woman's face: a narrower jaw, a smaller nose and a thinner neck.
fn slender(at: Vec3) -> Vec3 {
    if at.y < 1.40 {
        // (and slender hands and arms, round the middle of the hand)
        if at.x.abs() < 0.15 {
            return at;
        }
        let middle = Vec3::new(0.287_f32.copysign(at.x), at.y, -0.055);
        return middle + (at - middle) * 0.92;
    }
    let jaw = smooth(1.615, 1.545, at.y) * smooth(1.47, 1.52, at.y);
    let neck = smooth(1.530, 1.505, at.y);
    let nose = spot(at, [0.0, 1.598], [0.022, 0.034]) * smooth(0.085, 0.100, at.z);
    let z = at.z - 0.35 * nose * (at.z - 0.088).max(0.0) - 0.05 * jaw * (at.z - 0.02).max(0.0);
    Vec3::new(at.x * (1.0 - 0.075 * jaw - 0.10 * neck) * (1.0 - 0.15 * nose), at.y, z + 0.10 * neck * (-0.045 - z))
}

/// How far inside the hair a place on the head is (in metres, about): in front of this line there is none.
fn hairline(cut: Cut, at: Vec3) -> f32 {
    // from the nape up past the ear to the forehead: how far to the front the hair comes at each height
    const MAN: [(f32, f32); 11] = [
        (1.560, -0.105), (1.572, -0.066), (1.594, -0.048), (1.602, -0.028), (1.606, 0.010), (1.640, 0.021), (1.662, 0.030), (1.680, 0.044), (1.692, 0.062), (1.700, 0.086), (1.704, 0.130),
    ];
    const WOMAN: [(f32, f32); 10] = [
        (1.556, -0.105), (1.572, -0.062), (1.600, -0.040), (1.615, -0.012), (1.632, 0.010), (1.655, 0.024), (1.676, 0.040), (1.692, 0.058), (1.703, 0.080), (1.709, 0.130),
    ];
    let line: &[(f32, f32)] = if cut.woman() { &WOMAN } else { &MAN };
    let next = line.iter().position(|row| row.0 >= at.y).unwrap_or(line.len() - 1).max(1);
    let (a, b) = (line[next - 1], line[next]);
    let front = a.1 + (b.1 - a.1) * ((at.y - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    let mut inside = (front - at.z).min(at.y - line[0].0);
    // not on the ears
    let ear = Vec3::new((at.x.abs() - 0.098) / 0.0145, (at.y - 1.622) / 0.041, (at.z + 0.010) / 0.026).length();
    inside = inside.min((ear - 1.0) * 0.02);
    if cut == Cut::Ring {
        // (higher at the back)
        inside = inside.min(1.676 - 0.10 * at.z - at.y).min(0.022 - at.z);
    }
    inside
}

/// Both brows, drawn on the face.
fn brows(face: &Cloth, woman: bool, level: usize) -> Geo {
    let steps = [9, 5][level.min(1)];
    let (thick, high) = if woman { (0.0021, 0.0022) } else { (0.0040, 0.0) };
    let (mut positions, mut normals, mut colours, mut indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for side in [-1.0_f32, 1.0] {
        let base = positions.len() as u32;
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            let x = side * (0.0125 + 0.0440 * t);
            let y = 1.6478 + high + 0.0062 * (t * 2.45).sin() - 0.0050 * t * t;
            // thickest before the middle, and thin at its end
            let half = thick * (0.72 + 0.6 * t - 1.22 * t * t * t);
            for (row, off) in [(-1.0, 0.0004), (0.0, 0.0030), (1.0, 0.0004)] {
                let at = y + row * half;
                positions.push([x, at, face.front(x, at).unwrap_or(0.07) + off]);
                normals.push(Vec3::new(side * 0.35 * t, 0.35 * row, 1.0).normalize().to_array());
                let light = 0.82 + 0.18 * (t * 60.0 + row).sin();
                colours.push([light, light, light, 1.0]);
            }
            if k > 0 {
                let a = base + (k as u32 - 1) * 3;
                for row in 0..2 {
                    let (p, q) = (a + row, a + row + 3);
                    indices.extend(if side > 0.0 { [p, q, q + 1, p, q + 1, p + 1] } else { [p, q + 1, q, p, p + 1, q + 1] });
                }
            }
        }
    }
    let uvs = vec![[0.5, 0.5]; positions.len()];
    Geo::from_parts(positions, normals, uvs, colours, indices)
}

/// Hair and beard of somebody, in greys that are multiplied by its colour.
pub(crate) fn hair(hair: &Cloth, skin: &Cloth, (cut, beard): (Cut, Beard), level: usize, bones: &Bones) -> Cloth {
    let head = |_: Vec3| whole(bones.head);
    let all = skin.cut(|at| at.y > 1.535).with(hair.clone()).eased(10, ridge).smoothed();
    let mut cloth = all
        .clipped(|at| hairline(cut, at))
        .evened([1.0; 3])
        .shaped(|at, normal| {
            // it lies on the head, thickest at the crown
            let deep = smooth(0.0, 0.014, hairline(cut, at));
            at + normal * (0.0008 + deep * (0.0030 + 0.0030 * smooth(1.68, 1.74, at.y)))
        })
        .painted(|at| {
            let around = at.x.atan2(at.z + 0.012);
            let edge = 0.86 + 0.14 * smooth(0.0, 0.010, hairline(cut, at));
            [(0.86 + 0.14 * (around * 31.0 + (at.y * 38.0).sin() * 1.6).sin()) * edge; 3]
        });
    if cut.woman() {
        // parted in the middle
        cloth = cloth.painted(|at| [1.0 - 0.35 * smooth(0.0045, 0.0, at.x.abs()) * smooth(-0.05, 0.0, at.z); 3]);
    }
    if level < 2 {
        let forehead = all.cut(|at| at.z > 0.03 && (1.63..1.68).contains(&at.y));
        cloth.hang(brows(&forehead, cut.woman(), level), bones.head);
    }
    let sides = [30, 16, 9][level];
    // hair round the head from one angle to another: height, how far out, and how far back its middle is
    let fall = |rounds: &[(f32, f32, f32)], from: f32, to: f32, ripple: f32, weights: &dyn Fn(Vec3) -> Weights| {
        let mut geo = Vec::new();
        for (side, inside) in [(1.0_f32, 0.0), (-1.0, 0.006)] {
            let (mut positions, mut normals, mut colours, mut indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            for &(y, r, back) in rounds {
                for c in 0..=sides {
                    let share = c as f32 / sides as f32;
                    let turn = from + (to - from) * share;
                    let (sin, cos) = turn.sin_cos();
                    // (its edges lie against the head)
                    let edge = (share.min(1.0 - share) * 8.0).min(1.0);
                    let lock = ripple * (turn * 11.0 + y * 20.0).sin();
                    let out = r * (0.82 + 0.18 * edge) + lock * edge - inside;
                    positions.push([out * sin, y, 1.10 * out * cos + back]);
                    normals.push([sin * side, 0.12 * side, cos * side]);
                    let light = (0.84 + 0.16 * (turn * 29.0 + (y * 40.0).sin()).sin()) * if side > 0.0 { 1.0 } else { 0.5 };
                    colours.push([light, light, light, 1.0]);
                }
            }
            let stride = sides as u32 + 1;
            for row in 0..rounds.len() as u32 - 1 {
                for c in 0..sides as u32 {
                    let (a, b) = (row * stride + c, (row + 1) * stride + c);
                    let quad = [a, b, a + 1, a + 1, b, b + 1];
                    indices.extend(if side > 0.0 { quad } else { [quad[0], quad[2], quad[1], quad[3], quad[5], quad[4]] });
                }
            }
            let uvs = vec![[0.5, 0.5]; positions.len()];
            geo.push(Geo::from_parts(positions, normals, uvs, colours, indices));
        }
        let mut out = Cloth::default();
        for part in geo {
            out.lay(part, weights);
        }
        out
    };
    let grey = 0xe6e6e6;
    match cut {
        Cut::Short | Cut::Ring => {}
        Cut::Page => {
            let rounds = [(1.722, 0.080, -0.012), (1.700, 0.093, -0.012), (1.665, 0.1005, -0.013), (1.620, 0.1035, -0.015), (1.580, 0.1030, -0.017), (1.552, 0.0985, -0.019), (1.546, 0.090, -0.019)];
            cloth = cloth.with(fall(&rounds, 1.16, TAU - 1.16, 0.0020, &head));
            cloth = cloth.with(fall(&[(1.728, 0.074, -0.004), (1.714, 0.0875, -0.007), (1.696, 0.0945, -0.008), (1.680, 0.0955, -0.008)], -1.20, 1.20, 0.0013, &head));
        }
        Cut::Knot => {
            cloth.hang(Geo::sphere(0.040, 12, 7, grey).scaled(Vec3::new(1.05, 0.95, 0.85)).shaded(|p| 0.80 + 0.20 * (p.x.atan2(p.y) * 8.0 + p.z * 120.0).sin()).moved(Vec3::new(0.0, 1.652, -0.128)), bones.head);
        }
        Cut::Braids => {
            for side in [-1.0_f32, 1.0] {
                // over the shoulder to the chest
                let way = [[0.080, 1.612, -0.030], [0.096, 1.560, -0.016], [0.108, 1.505, 0.020], [0.104, 1.440, 0.082], [0.096, 1.370, 0.128], [0.092, 1.290, 0.152], [0.088, 1.235, 0.156]];
                let count = [28, 16, 7][level];
                let at = |t: f32| {
                    let t = t * (way.len() - 1) as f32;
                    let i = (t as usize).min(way.len() - 2);
                    let p = Vec3::from(way[i]).lerp(Vec3::from(way[i + 1]), t - i as f32);
                    Vec3::new(p.x * side, p.y, p.z)
                };
                let line: Vec<Vec3> = (0..=count).map(|k| at(k as f32 / count as f32)).collect();
                let thick: Vec<f32> = (0..=count).map(|k| (0.0150 + 0.0034 * (k as f32 * 2.1).sin()) * if k == count { 0.4 } else { 1.0 }).collect();
                let braid = Geo::rod(&line, &thick, if level == 0 { 7 } else { 5 }, grey).shaded(|p| 0.78 + 0.22 * (p.y * 210.0 + p.x * 260.0).sin());
                cloth.lay(braid, |at| between(bones.torso, bones.head, smooth(1.46, 1.58, at.y)));
            }
        }
        Cut::Loose => {
            let rounds = [(1.715, 0.080, -0.016), (1.680, 0.095, -0.016), (1.630, 0.100, -0.020), (1.560, 0.106, -0.030), (1.500, 0.122, -0.052), (1.430, 0.134, -0.074), (1.340, 0.136, -0.082), (1.255, 0.122, -0.088), (1.245, 0.108, -0.088)];
            let weights = |at: Vec3| between(bones.torso, bones.head, smooth(1.44, 1.60, at.y));
            cloth = cloth.with(fall(&rounds, 1.62, TAU - 1.62, 0.0034, &weights));
        }
    }
    if level < 2 && beard != Beard::None {
        let deep = match beard {
            Beard::Full => 0.0135,
            Beard::Short => 0.0055,
            _ => 0.0060,
        };
        cloth = cloth.with(
            skin.shell(
                |at| grows(beard, at),
                |at, normal, much| {
                    let mut to = at + normal * (deep * much.sqrt() - 0.0015);
                    if beard == Beard::Full {
                        // it hangs from the chin
                        let chin = smooth(1.560, 1.525, at.y) * smooth(0.055, 0.015, at.x.abs()) * smooth(0.02, 0.07, at.z);
                        to += Vec3::new(0.0, -0.030, 0.008) * chin * much;
                    }
                    to
                },
            )
            .evened([0.92; 3])
            .smoothed()
            .painted(|at| [0.80 + 0.20 * (at.x * 520.0 + (at.y * 260.0).sin() * 0.8).sin(); 3]),
        );
    }
    cloth.unwoven()
}
