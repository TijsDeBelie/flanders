//! Animals (the browser's `wildlife.ts` and `animalmodels.ts`): deer, boar, rabbits and wolves
//! in the woods round the village; sheep, cows, chickens and pigs about its farms, houses,
//! pastures and sties, and about those of the other villages while they are in view. They graze, wander and run from people (and the wild ones from wolves,
//! which hunt them); each species walks, trots and gallops with its own stride, and each animal
//! has its own pace. Hunters shoot the wild game (`villagers.rs`). Only animals near the camera
//! move and are drawn. Only a look: nothing here is game state.

use std::collections::{BTreeMap, BTreeSet};

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    barriers::Barriers,
    camera::Orbit,
    character_art::{Actor, CharacterArt, Fabric},
    figure::{Crowd, FillCrowd, Geo},
    graphics::Quality,
    scene::WorldScene,
    session::Session,
};

/// Only animals this near the camera's focus move and are drawn.
const RANGE: f32 = 260.0;
/// How often it is looked up which other villages are near, in seconds.
const LOOK_ROUND: f32 = 1.0;
/// Whose farm animals are the player's own; those of the others go by their village's tag.
const OWN: i32 = i32::MIN;
/// How far fenced livestock wander from their pasture or sty (the browser's `GRAZING_RADIUS`).
const GRAZING_RADIUS: f32 = 3.65;
const PASTURE: u8 = 45;
const PIGSTY: u8 = 46;
const BLACK: u32 = 0x28211b;
const HORN: u32 = 0xdaceaa;

#[derive(Clone, Copy, PartialEq)]
enum Gait {
    Quad,
    Biped,
    Hop,
}

struct Spec {
    huntable: bool,
    gait: Gait,
    /// Speed while ambling and when fleeing, before each animal's own pace.
    walk: f32,
    run: f32,
    /// Ground covered by one full gait cycle at a walk.
    stride: f32,
    /// Where the head pivots, and the hips (front left, front right, back left, back right).
    neck: Vec3,
    legs: &'static [[f32; 3]],
    wolf: bool,
}

pub(crate) const DEER: usize = 0;
pub(crate) const BOAR: usize = 1;
pub(crate) const RABBIT: usize = 2;
pub(crate) const WOLF: usize = 3;
pub(crate) const SHEEP: usize = 4;
pub(crate) const COW: usize = 5;
pub(crate) const CHICKEN: usize = 6;
const PIG: usize = 7;
/// Those of the houses and the farms: they do not run from people.
pub(crate) const DOG: usize = 8;
pub(crate) const CAT: usize = 9;

const SPECIES: [Spec; 10] = [
    Spec {
        huntable: true,
        gait: Gait::Quad,
        walk: 1.2,
        run: 9.0,
        stride: 1.5,
        neck: Vec3::new(0.0, 1.14, 0.45),
        legs: &[
            [0.14, 0.91, 0.38],
            [-0.14, 0.91, 0.38],
            [0.14, 0.91, -0.4],
            [-0.14, 0.91, -0.4],
        ],
        wolf: false,
    },
    Spec {
        huntable: true,
        gait: Gait::Quad,
        walk: 1.1,
        run: 6.5,
        stride: 0.95,
        neck: Vec3::new(0.0, 0.64, 0.39),
        legs: &[
            [0.16, 0.46, 0.3],
            [-0.16, 0.46, 0.3],
            [0.16, 0.46, -0.3],
            [-0.16, 0.46, -0.3],
        ],
        wolf: false,
    },
    Spec {
        huntable: true,
        gait: Gait::Hop,
        walk: 0.9,
        run: 6.0,
        stride: 0.6,
        neck: Vec3::new(0.0, 0.275, 0.14),
        legs: &[],
        wolf: false,
    },
    Spec {
        huntable: false,
        gait: Gait::Quad,
        walk: 1.5,
        run: 10.0,
        stride: 1.4,
        neck: Vec3::new(0.0, 0.98, 0.42),
        legs: &[
            [0.12, 0.79, 0.34],
            [-0.12, 0.79, 0.34],
            [0.12, 0.79, -0.34],
            [-0.12, 0.79, -0.34],
        ],
        wolf: true,
    },
    Spec {
        huntable: false,
        gait: Gait::Quad,
        walk: 0.6,
        run: 4.0,
        stride: 0.7,
        neck: Vec3::new(0.0, 0.72, 0.37),
        legs: &[
            [0.14, 0.42, 0.25],
            [-0.14, 0.42, 0.25],
            [0.14, 0.42, -0.25],
            [-0.14, 0.42, -0.25],
        ],
        wolf: false,
    },
    Spec {
        huntable: false,
        gait: Gait::Quad,
        walk: 0.55,
        run: 3.5,
        stride: 1.2,
        neck: Vec3::new(0.0, 1.13, 0.55),
        legs: &[
            [0.18, 0.77, 0.42],
            [-0.18, 0.77, 0.42],
            [0.18, 0.77, -0.45],
            [-0.18, 0.77, -0.45],
        ],
        wolf: false,
    },
    Spec {
        huntable: false,
        gait: Gait::Biped,
        walk: 0.5,
        run: 3.0,
        stride: 0.3,
        neck: Vec3::new(0.0, 0.34, 0.1),
        legs: &[[0.05, 0.2, 0.0], [-0.05, 0.2, 0.0]],
        wolf: false,
    },
    Spec {
        huntable: false,
        gait: Gait::Quad,
        walk: 0.68,
        run: 3.7,
        stride: 0.72,
        neck: Vec3::new(0.0, 0.59, 0.31),
        legs: &[
            [0.16, 0.41, 0.23],
            [-0.16, 0.41, 0.23],
            [0.16, 0.41, -0.39],
            [-0.16, 0.41, -0.39],
        ],
        wolf: false,
    },
    Spec {
        huntable: false,
        gait: Gait::Quad,
        walk: 1.05,
        run: 6.0,
        stride: 0.8,
        neck: Vec3::new(0.0, 0.55, 0.27),
        legs: &[
            [0.072, 0.42, 0.2],
            [-0.072, 0.42, 0.2],
            [0.072, 0.42, -0.2],
            [-0.072, 0.42, -0.2],
        ],
        wolf: false,
    },
    Spec {
        huntable: false,
        gait: Gait::Quad,
        walk: 0.6,
        run: 6.5,
        stride: 0.45,
        neck: Vec3::new(0.0, 0.27, 0.16),
        legs: &[
            [0.04, 0.2, 0.13],
            [-0.04, 0.2, 0.13],
            [0.04, 0.2, -0.13],
            [-0.04, 0.2, -0.13],
        ],
        wolf: false,
    },
];

/// The dog or the cat of the house that stands here, if it has one.
fn pet_of(x: f32, z: f32) -> Option<usize> {
    let mixed = x.to_bits().wrapping_mul(0x9e37_79b1) ^ z.to_bits().wrapping_mul(0x85eb_ca77);
    match (mixed ^ mixed >> 15).wrapping_mul(0x2545_f491) >> 24 & 7 {
        0 => Some(DOG),
        1 | 2 => Some(CAT),
        _ => None,
    }
}

/// The most dogs, and the most cats, of the player's village and of another one.
const PETS: [usize; 2] = [7, 3];

/// How far a dog or a cat leans back when it sits, and the turn of its hind legs then.
const SITS: f32 = 0.5;

/// How much lower the whole animal is when it sits like that, and how its front and hind legs turn, so that all feet
/// stay on the ground.
fn seated(legs: &[[f32; 3]]) -> (f32, f32, f32) {
    let ([_, long, front], (sin, cos)) = (legs[0], SITS.sin_cos());
    let low = long - 2.0 * front * sin;
    (long * cos + front * sin - long, -SITS, (low / long).clamp(0.0, 1.0).acos() - SITS)
}

// ---- the models (animalmodels.ts) -------------------------------------------------------------

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn ellipsoid(size: [f32; 3], hex: u32, at: [f32; 3]) -> Geo {
    Geo::ellipsoid(Vec3::from(size), hex, Vec3::from(at), 0.0, 1)
}

fn pitched(size: [f32; 3], hex: u32, at: [f32; 3], pitch: f32, detail: u32) -> Geo {
    Geo::ellipsoid(Vec3::from(size), hex, Vec3::from(at), pitch, detail)
}

fn taper(from: [f32; 3], to: [f32; 3], foot: f32, tip: f32, hex: u32) -> Geo {
    Geo::taper(Vec3::from(from), Vec3::from(to), foot, tip, hex)
}

fn eyes(x: f32, y: f32, z: f32, r: f32, googly: bool) -> Geo {
    if googly {
        // One bigger than the other, each looking its own way (the browser's `eyes`).
        return both(|side| {
            let size = r * if side < 0.0 { 2.2 } else { 2.85 };
            let ball = Vec3::new(
                side * (x + size * 0.25),
                y + side * size * 0.32,
                z + size * 0.33,
            );
            let pupil = ball + Vec3::new(side * 0.52, -side * 0.41, 0.64) * size;
            let glint = pupil + Vec3::new(0.09, 0.13, 0.31) * size;
            ellipsoid([size * 0.92, size, size * 0.83], 0xfff8e8, ball.into())
                .with(ellipsoid([size * 0.46, size * 0.46, size * 0.34], 0x151318, pupil.into()))
                .with(ellipsoid([size * 0.14, size * 0.15, size * 0.09], 0xffffff, glint.into()))
        });
    }
    pitched([r * 0.66, r, r], BLACK, [x, y, z], 0.0, 0).with(pitched(
        [r * 0.66, r, r],
        BLACK,
        [-x, y, z],
        0.0,
        0,
    ))
}

fn both(f: impl Fn(f32) -> Geo) -> Geo {
    f(-1.0).with(f(1.0))
}

fn leg(w: f32, length: f32, hex: u32, hoof: u32) -> Geo {
    taper(
        [0.0, 0.012, 0.0],
        [0.0, -length, 0.0],
        w * 0.67,
        w * 0.39,
        hex,
    )
    .with(Geo::boxed(
        v(w * 1.02, length * 0.11, w * 1.35),
        hoof,
        v(0.0, -length * 0.95, w * 0.13),
    ))
}

fn body(species: usize) -> Geo {
    match species {
        DOG => pitched([0.108, 0.135, 0.31], 0xd9b98f, [0.0, 0.50, -0.03], 0.0, 2)
            .coat(0xd9b98f, 0xf6ead2, |p| (0.47 - p.y) * 7.0)
            .with(ellipsoid([0.118, 0.155, 0.155], 0xd9b98f, [0.0, 0.505, 0.17]))
            .with(taper([0.0, 0.55, -0.30], [0.0, 0.67, -0.44], 0.034, 0.024, 0xc7a47a))
            .with(taper([0.0, 0.67, -0.44], [0.0, 0.80, -0.45], 0.024, 0.010, 0xe6d2b0)),
        CAT => pitched([0.066, 0.076, 0.185], 0xe0d6c8, [0.0, 0.235, -0.01], 0.0, 2)
            .coat(0xe0d6c8, 0x8d8478, |p| (p.y - 0.2) * 5.0 * (0.4 + (p.z * 58.0).sin().max(0.0)))
            .with(taper([0.0, 0.27, -0.17], [0.0, 0.36, -0.27], 0.021, 0.018, 0xb9af9f))
            .with(taper([0.0, 0.36, -0.27], [0.0, 0.50, -0.25], 0.018, 0.012, 0xa39887)),
        DEER => pitched([0.25, 0.28, 0.62], 0xb07b42, [0.0, 1.02, -0.03], 0.0, 2)
            .coat(0xb07b42, 0xf0dbb5, |p| {
                (0.99 - p.y) * 2.8 + if p.z < -0.47 { 0.65 } else { 0.0 }
            })
            .with(pitched(
                [0.085, 0.086, 0.15],
                0xe6d1a9,
                [0.0, 1.09, -0.6],
                -0.38,
                0,
            )),
        BOAR => pitched([0.29, 0.31, 0.57], 0x715544, [0.0, 0.67, 0.0], 0.12, 2)
            .coat(0x715544, 0x332722, |p| {
                (p.y - 0.7) * 3.8 + (13.0 * p.z + p.x * 6.0).sin().abs() * 0.23
            })
            .with(pitched(
                [0.094, 0.12, 0.42],
                0x44332a,
                [0.0, 0.9, 0.12],
                0.06,
                1,
            ))
            .with(taper(
                [0.0, 0.75, -0.46],
                [0.0, 0.66, -0.66],
                0.038,
                0.014,
                0x4d3a30,
            )),
        RABBIT => ellipsoid([0.165, 0.165, 0.25], 0xab9176, [0.0, 0.194, -0.035])
            .shaded(|p| 0.8 + 0.15 * (p.y * 17.0 + p.z * 21.0).cos())
            .with(ellipsoid(
                [0.073, 0.073, 0.082],
                0xf0e2cd,
                [0.0, 0.22, -0.269],
            ))
            .with(both(|s| {
                ellipsoid([0.066, 0.05, 0.16], 0x8f795f, [s * 0.106, 0.067, -0.085])
            })),
        WOLF => pitched([0.211, 0.25, 0.57], 0x888883, [0.0, 0.89, 0.0], 0.0, 2)
            .coat(0x888883, 0x454b4b, |p| {
                (p.y - 0.72) * 2.7 + 0.12 * (p.z * 21.0).cos()
            })
            .with(pitched(
                [0.104, 0.113, 0.34],
                0x535652,
                [0.0, 0.765, -0.636],
                -0.52,
                1,
            )),
        SHEEP => pitched([0.36, 0.33, 0.48], 0xf4efdb, [0.0, 0.63, -0.027], 0.0, 2)
            .coat(0xf4efdb, 0xb6ad99, |p| {
                (0.7 - p.y) * 1.85 + 0.19 * (37.0 * p.x + 23.0 * p.z).sin()
            })
            .with(ellipsoid([0.25, 0.24, 0.28], 0xebe4d1, [0.0, 0.71, 0.205]))
            .with(pitched(
                [0.085, 0.12, 0.1],
                0xe5dbca,
                [0.0, 0.64, -0.46],
                -0.4,
                1,
            )),
        COW => pitched([0.33, 0.42, 0.72], 0xe9e0ca, [0.0, 0.95, -0.035], 0.0, 2)
            .coat(0xe9e0ca, 0x805438, |p| {
                0.13 + 1.5
                    * (5.0 * p.x + 12.0 * p.z + (8.0 * p.y).sin()).cos()
                    * (5.0 * p.y - 3.0 * p.z).sin()
            })
            .with(taper(
                [0.0, 0.98, -0.673],
                [0.0, 0.57, -0.716],
                0.031,
                0.02,
                0xb5a084,
            ))
            .with(ellipsoid(
                [0.049, 0.074, 0.041],
                0x6c4a36,
                [0.0, 0.55, -0.727],
            )),
        CHICKEN => ellipsoid([0.132, 0.132, 0.194], 0xc59458, [0.0, 0.255, -0.011])
            .with(both(|s| {
                pitched(
                    [0.057, 0.092, 0.135],
                    0x9d673d,
                    [s * 0.102, 0.25, -0.039],
                    -0.17,
                    1,
                )
            }))
            .with(taper(
                [-0.027, 0.276, -0.126],
                [-0.071, 0.433, -0.256],
                0.05,
                0.006,
                0x805637,
            ))
            .with(taper(
                [0.0, 0.276, -0.126],
                [0.0, 0.433, -0.256],
                0.05,
                0.006,
                0x805637,
            ))
            .with(taper(
                [0.027, 0.276, -0.126],
                [0.071, 0.433, -0.256],
                0.05,
                0.006,
                0x805637,
            )),
        _ => pitched([0.30, 0.30, 0.53], 0xe9a491, [0.0, 0.64, -0.08], 0.0, 2)
            .coat(0xe9a491, 0x9c7867, |p| {
                ((p.z * 7.0 + p.x * 9.0).sin() + (p.y * 13.0).cos() - 1.3).max(0.0) * 0.8
            })
            // the curly tail (the browser's torus), as two short bends
            .with(taper(
                [0.0, 0.7, -0.58],
                [0.06, 0.74, -0.64],
                0.025,
                0.02,
                0xbb756d,
            ))
            .with(taper(
                [0.06, 0.74, -0.64],
                [0.02, 0.69, -0.68],
                0.02,
                0.012,
                0xbb756d,
            )),
    }
}

fn head(species: usize, googly: bool) -> Geo {
    match species {
        DOG => taper([0.0, -0.09, -0.08], [0.0, 0.12, 0.06], 0.092, 0.072, 0xd9b98f)
            .with(ellipsoid([0.082, 0.078, 0.105], 0xd9b98f, [0.0, 0.155, 0.085]))
            .with(ellipsoid([0.046, 0.042, 0.088], 0xf1e2c6, [0.0, 0.125, 0.195]))
            .with(ellipsoid([0.022, 0.018, 0.018], BLACK, [0.0, 0.142, 0.278]))
            .with(eyes(0.046, 0.180, 0.160, 0.014, googly))
            .with(both(|s| {
                taper([s * 0.068, 0.205, 0.055], [s * 0.112, 0.085, 0.075], 0.042, 0.020, 0xa98559)
            })),
        CAT => taper([0.0, -0.02, -0.04], [0.0, 0.045, 0.03], 0.045, 0.043, 0xe0d6c8)
            .with(ellipsoid([0.060, 0.053, 0.056], 0xe0d6c8, [0.0, 0.055, 0.042]))
            .with(ellipsoid([0.030, 0.021, 0.024], 0xfaf4e8, [0.0, 0.038, 0.090]))
            .with(ellipsoid([0.008, 0.006, 0.006], 0xb0706a, [0.0, 0.048, 0.113]))
            .with(eyes(0.029, 0.064, 0.086, 0.010, googly))
            .with(both(|s| {
                taper([s * 0.036, 0.092, 0.036], [s * 0.046, 0.146, 0.030], 0.024, 0.002, 0xb9af9f)
            })),
        DEER => taper([0.0, -0.22, -0.1], [0.0, 0.51, 0.25], 0.16, 0.082, 0xa17142)
            .with(pitched(
                [0.108, 0.123, 0.236],
                0xa47444,
                [0.0, 0.49, 0.33],
                0.31,
                1,
            ))
            .with(ellipsoid([0.071, 0.048, 0.075], BLACK, [0.0, 0.435, 0.526]))
            .with(eyes(0.088, 0.525, 0.396, 0.028, googly))
            .with(both(|s| {
                taper(
                    [s * 0.046, 0.52, 0.229],
                    [s * 0.21, 0.67, 0.19],
                    0.057,
                    0.009,
                    0xb18a64,
                )
                .with(taper(
                    [s * 0.061, 0.58, 0.29],
                    [s * 0.18, 0.93, 0.13],
                    0.028,
                    0.012,
                    HORN,
                ))
                .with(taper(
                    [s * 0.18, 0.93, 0.13],
                    [s * 0.21, 1.05, 0.07],
                    0.014,
                    0.002,
                    HORN,
                ))
                .with(taper(
                    [s * 0.13, 0.79, 0.196],
                    [s * 0.092, 0.97, 0.32],
                    0.015,
                    0.002,
                    HORN,
                ))
            })),
        BOAR => pitched([0.235, 0.225, 0.36], 0x5d4739, [0.0, 0.027, 0.22], 0.28, 1)
            .with(ellipsoid(
                [0.128, 0.08, 0.205],
                0x5d4438,
                [0.0, -0.068, 0.444],
            ))
            .with(ellipsoid(
                [0.12, 0.082, 0.054],
                0x8c6558,
                [0.0, -0.071, 0.625],
            ))
            .with(eyes(0.196, 0.079, 0.342, 0.036, googly))
            .with(both(|s| {
                taper(
                    [s * 0.15, 0.154, 0.105],
                    [s * 0.24, 0.313, 0.122],
                    0.073,
                    0.006,
                    0x724f41,
                )
                .with(taper(
                    [s * 0.104, -0.112, 0.47],
                    [s * 0.164, 0.022, 0.557],
                    0.041,
                    0.005,
                    HORN,
                ))
            })),
        RABBIT => ellipsoid([0.104, 0.112, 0.142], 0xaa8d73, [0.0, 0.012, 0.044])
            .with(ellipsoid(
                [0.057, 0.038, 0.054],
                0xd5b9a0,
                [0.0, -0.026, 0.144],
            ))
            .with(eyes(0.083, 0.03, 0.104, 0.025, googly))
            .with(both(|s| {
                pitched(
                    [0.044, 0.138, 0.035],
                    0xa3886f,
                    [s * 0.053, 0.189, 0.0],
                    -0.19,
                    1,
                )
                .with(pitched(
                    [0.027, 0.103, 0.012],
                    0xc29089,
                    [s * 0.053, 0.204, 0.03],
                    -0.19,
                    1,
                ))
            })),
        WOLF => pitched(
            [0.184, 0.195, 0.32],
            0x6d6f69,
            [0.0, -0.049, 0.052],
            -0.32,
            1,
        )
        .with(ellipsoid(
            [0.142, 0.147, 0.21],
            0x8a8b81,
            [0.0, 0.015, 0.211],
        ))
        .with(ellipsoid(
            [0.095, 0.084, 0.183],
            0xa09a8c,
            [0.0, -0.055, 0.38],
        ))
        .with(ellipsoid(
            [0.076, 0.057, 0.053],
            0x2d2d2a,
            [0.0, -0.038, 0.531],
        ))
        .with(eyes(0.116, 0.043, 0.287, 0.025, googly))
        .with(both(|s| {
            taper(
                [s * 0.085, 0.096, 0.149],
                [s * 0.118, 0.28, 0.077],
                0.063,
                0.004,
                0x71726a,
            )
        })),
        SHEEP => pitched(
            [0.124, 0.135, 0.165],
            0x524e48,
            [0.0, -0.018, 0.094],
            0.32,
            1,
        )
        .with(ellipsoid(
            [0.131, 0.074, 0.116],
            0xe2d8c1,
            [0.0, 0.088, 0.042],
        ))
        .with(eyes(0.098, 0.005, 0.152, 0.024, googly))
        .with(both(|s| {
            taper(
                [s * 0.075, 0.045, 0.046],
                [s * 0.22, 0.019, 0.0],
                0.046,
                0.009,
                0x635d53,
            )
        })),
        COW => pitched(
            [0.231, 0.245, 0.305],
            0xb79573,
            [0.0, -0.052, 0.009],
            0.52,
            1,
        )
        .with(pitched(
            [0.18, 0.211, 0.274],
            0xdaccad,
            [0.0, -0.045, 0.187],
            0.31,
            1,
        ))
        .with(ellipsoid(
            [0.163, 0.091, 0.107],
            0xb98980,
            [0.0, -0.139, 0.395],
        ))
        .with(eyes(0.154, 0.022, 0.276, 0.037, googly))
        .with(both(|s| {
            taper(
                [s * 0.118, 0.045, 0.136],
                [s * 0.298, 0.069, 0.063],
                0.077,
                0.018,
                0x9c714e,
            )
            .with(taper(
                [s * 0.112, 0.094, 0.161],
                [s * 0.179, 0.251, 0.133],
                0.041,
                0.005,
                HORN,
            ))
        })),
        CHICKEN => ellipsoid([0.08, 0.106, 0.086], 0xe1b170, [0.0, 0.022, 0.034])
            .with(taper(
                [0.0, 0.031, 0.101],
                [0.0, 0.017, 0.179],
                0.042,
                0.002,
                0xebb14b,
            ))
            .with(pitched(
                [0.021, 0.062, 0.06],
                0xb74436,
                [0.0, 0.119, 0.032],
                0.1,
                1,
            ))
            .with(ellipsoid(
                [0.023, 0.041, 0.033],
                0xa63d31,
                [0.0, -0.026, 0.093],
            ))
            .with(eyes(0.065, 0.051, 0.069, 0.019, googly)),
        _ => ellipsoid([0.225, 0.207, 0.26], 0xe3a18e, [0.0, 0.033, 0.16])
            .with(ellipsoid(
                [0.158, 0.11, 0.17],
                0xc97973,
                [0.0, -0.042, 0.321],
            ))
            .with(ellipsoid(
                [0.143, 0.083, 0.044],
                0xf2ada3,
                [0.0, -0.041, 0.466],
            ))
            .with(eyes(0.169, 0.094, 0.26, 0.029, googly))
            .with(both(|s| {
                pitched(
                    [0.027, 0.022, 0.012],
                    0x743d3c,
                    [s * 0.049, -0.039, 0.505],
                    0.0,
                    0,
                )
                .with(taper(
                    [s * 0.128, 0.145, 0.055],
                    [s * 0.249, 0.32, 0.102],
                    0.083,
                    0.006,
                    0xd98683,
                ))
            })),
    }
}

fn limb(species: usize) -> Option<Geo> {
    Some(match species {
        DEER => leg(0.1, 0.91, 0x805737, BLACK),
        BOAR => leg(0.105, 0.46, 0x594539, BLACK),
        RABBIT => return None,
        WOLF => leg(0.09, 0.79, 0x74746b, BLACK),
        SHEEP => leg(0.069, 0.42, 0x625a4e, BLACK),
        COW => leg(0.13, 0.77, 0xd1bd9e, BLACK),
        CHICKEN => leg(0.029, 0.2, 0xd09b44, 0xb67c36),
        DOG => leg(0.058, 0.42, 0xe3cba4, 0xf1e2c6),
        CAT => leg(0.034, 0.2, 0xd2c7b8, 0xfaf4e8),
        _ => leg(0.11, 0.41, 0xcc8a7a, 0x583636),
    })
}

/// What besiegers throw when the player wants dead animals for stones.
pub(crate) const THROWN: [usize; 4] = [SHEEP, PIG, COW, CHICKEN];

/// A dead animal with stiff legs and its head hanging, its middle at zero, and half its size.
pub(crate) fn carcass(species: usize, googly: bool) -> (Geo, Vec3) {
    let spec = &SPECIES[species];
    let hangs = Quat::from_euler(EulerRot::YXZ, 0.35, if species == CHICKEN { 1.3 } else { 0.6 }, 0.3);
    let mut all = body(species).with(head(species, googly).turned(hangs).moved(spec.neck));
    for (k, &hip) in spec.legs.iter().enumerate() {
        let Some(leg) = limb(species) else { break };
        let ahead = if hip[2] > 0.0 { -1.0 } else { 1.0 };
        let stiff = Quat::from_rotation_z(hip[0].signum() * (0.12 + 0.05 * k as f32))
            * Quat::from_rotation_x(ahead * (0.42 + 0.13 * (k % 3) as f32));
        all = all.with(leg.turned(stiff).moved(Vec3::from(hip)));
    }
    // (a calf: a whole cow is too much for the arm)
    let all = all.scaled(Vec3::splat(if species == COW { 0.7 } else { 1.0 }));
    let (low, high) = all.bounds();
    (all.moved((low + high) * -0.5), (high - low) * 0.5)
}

// ---- the animals ------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    Graze,
    Walk,
    Flee,
    Dead,
    Gone,
}

/// A building that keeps animals: its kind, tier and place, as they are in the building's row.
type Yard = [u32; 4];

#[derive(Clone)]
struct Animal {
    species: usize,
    at: Vec2,
    y: f32,
    yaw: f32,
    state: State,
    target: Vec2,
    timer: f32,
    home: Vec2,
    roam: f32,
    seed: f32,
    /// Farm animals: the village whose they are.
    owner: Option<i32>,
    /// The yard it belongs to, for a farm animal.
    yard: Yard,
    /// Its own number, which it keeps while the herds round it change.
    id: u32,
    pace: f32,
    speed: f32,
    gait: f32,
    head_clock: f32,
    dead_for: f32,
    /// How long a dog still walks along with whoever is near.
    along: f32,
    /// Fenced livestock stay within this distance of home.
    pen: Option<f32>,
    /// The way round something it was running into, and for how long it keeps to it.
    detour: Option<(Vec2, f32)>,
}

impl Animal {
    fn domestic(&self) -> bool {
        self.owner.is_some()
    }

    fn pet(&self) -> bool {
        self.species >= DOG
    }

    /// How far a dog or a cat has sat down: it does so now and then, when it has nowhere to go.
    fn sitting(&self) -> f32 {
        if !self.pet() || self.state != State::Graze || self.speed > 0.15 {
            return 0.0;
        }
        let ease = ((self.head_clock * 0.23 + self.seed).sin() * 5.0 + 1.5).clamp(0.0, 1.0);
        ease * (1.0 - self.speed / 0.15).max(0.0)
    }

    /// How much room it needs before its nose.
    fn length(&self) -> f32 {
        match self.species {
            CHICKEN | RABBIT => 0.35,
            DOG => 0.55,
            CAT => 0.4,
            COW | DEER => 1.25,
            WOLF => 1.0,
            _ => 0.85,
        }
    }

    /// The way nearest to `wanted` that is free, when something stands right before it.
    fn way_round(&self, wanted: Vec2, barriers: &Barriers) -> Option<Vec2> {
        // (always round the same side first, so that it does not dither)
        let side = if self.seed > 50.0 { 1.0 } else { -1.0 };
        [0.5, 0.5, 1.0, 1.0, 1.5, 1.5, 2.0, 2.0, 2.6, 2.6, 3.14]
            .into_iter()
            .enumerate()
            .map(|(i, turn)| Vec2::from_angle(if i % 2 == 0 { side * turn } else { -side * turn }))
            .map(|turn| turn.rotate(wanted))
            .find(|way| {
                [0.6, 1.8, 3.0]
                    .iter()
                    .all(|far| !barriers.block(self.at + *way * (self.length() * 0.5 + far), 0.35))
            })
    }
}

/// The animals, and what the domestic ones were made from.
#[derive(Resource, Default)]
pub(crate) struct Wildlife {
    animals: Vec<Animal>,
    wild_ready: bool,
    /// The buildings each village's farm animals were made for.
    signs: BTreeMap<i32, BTreeSet<Yard>>,
    /// How many animals there have been, to number them.
    made: u32,
    seed: u32,
    time: f32,
    /// What they cannot walk through.
    barriers: Barriers,
    /// Counts each change of the herds; the entities follow when it moves on.
    generation: u32,
    spawned: Option<u32>,
    /// Whether the animals were made with googly eyes.
    googly: bool,
}

impl Wildlife {
    /// The living animals: their number, their species and where they stand.
    pub(crate) fn seen(&self) -> impl Iterator<Item = (u32, usize, Vec3)> + '_ {
        self.animals
            .iter()
            .filter(|a| !matches!(a.state, State::Dead | State::Gone))
            .map(|a| (a.id, a.species, Vec3::new(a.at.x, a.y, a.at.y)))
    }

    /// The dead animals: where the body lies, which way, how large its bones are and for how long.
    pub(crate) fn dead(&self) -> impl Iterator<Item = (Vec3, f32, f32, f32)> + '_ {
        self.animals.iter().filter(|a| a.state == State::Dead).map(|a| {
            let (height, bones) = match a.species {
                DEER => (0.95, 1.2),
                BOAR => (0.5, 0.8),
                RABBIT => (0.2, 0.3),
                WOLF => (0.85, 0.9),
                SHEEP => (0.5, 0.8),
                COW => (0.9, 1.4),
                CHICKEN => (0.2, 0.25),
                DOG => (0.4, 0.55),
                CAT => (0.2, 0.3),
                _ => (0.45, 0.9),
            };
            // it rolled over about its feet
            let aside = if a.seed > 50.0 { -height } else { height };
            let at = a.at + Vec2::new(a.yaw.cos(), -a.yaw.sin()) * aside;
            (Vec3::new(at.x, a.y, at.y), a.yaw, bones, a.dead_for)
        })
    }

    fn random(&mut self) -> f32 {
        self.seed = self
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        self.seed as f32 / 4_294_967_296.0
    }

    fn make(&mut self, species: usize, at: Vec2, home: Vec2, roam: f32, owner: Option<i32>) -> Animal {
        self.made += 1;
        Animal {
            id: self.made,
            species,
            at,
            y: 0.0,
            yaw: self.random() * std::f32::consts::TAU,
            state: State::Graze,
            target: at,
            timer: self.random() * 6.0,
            home,
            roam,
            seed: self.random() * 100.0,
            owner,
            yard: Yard::default(),
            pace: 0.75 + self.random() * 0.55,
            speed: 0.0,
            gait: self.random() * std::f32::consts::TAU,
            head_clock: self.random() * 10.0,
            dead_for: 0.0,
            along: 0.0,
            pen: None,
            detour: None,
        }
    }

    fn spawn_spot(
        &mut self,
        home: Vec2,
        reach: f32,
        species: usize,
        fenceless: bool,
        people: &[Vec2],
        ground: &dyn Fn(Vec2) -> Option<f32>,
    ) -> Option<(Vec2, f32)> {
        let spacing = |kind| match kind {
            CHICKEN | RABBIT | CAT => 0.30_f32,
            COW | DEER => 0.85,
            BOAR | PIG | WOLF => 0.64,
            _ => 0.53,
        };
        let radius = spacing(species);
        let mut best = None;
        for _ in 0..24 {
            let angle = self.random() * std::f32::consts::TAU;
            let at = home + Vec2::from_angle(angle) * (self.random().sqrt() * reach);
            let Some(y) = ground(at).filter(|&y| y >= 0.7 && !(fenceless && self.barriers.block(at, radius))) else {
                continue;
            };
            let room = self
                .animals
                .iter()
                .filter(|animal| !matches!(animal.state, State::Dead | State::Gone))
                .map(|animal| at.distance(animal.at) - radius - spacing(animal.species))
                .chain(
                    people
                        .iter()
                        .map(|person| at.distance(*person) - radius - 0.45),
                )
                .fold(f32::INFINITY, f32::min);
            if room >= 0.0 {
                return Some((at, y));
            }
            if best.is_none_or(|(space, _, _)| room > space) {
                best = Some((room, at, y));
            }
        }
        best.map(|(_, at, y)| (at, y))
    }

    /// Herds of game near the trees round the hall (scene coordinates).
    fn place_wild(
        &mut self,
        trees: &[Vec2],
        people: &[Vec2],
        ground: &dyn Fn(Vec2) -> Option<f32>,
    ) {
        self.generation += 1;
        if trees.is_empty() {
            return;
        }
        // species, herds, most in a herd
        for (species, herds, size) in [(DEER, 9, 4), (BOAR, 5, 2), (RABBIT, 9, 3), (WOLF, 3, 3)] {
            for _ in 0..herds {
                let tree = trees[(self.random() * trees.len() as f32) as usize % trees.len()];
                let n = 1 + (self.random() * size as f32) as usize;
                for _ in 0..n {
                    let Some((at, y)) = self.spawn_spot(tree, 6.0, species, true, people, ground)
                    else {
                        continue;
                    };
                    let mut animal = self.make(species, at, tree, 12.0, None);
                    animal.y = y;
                    self.animals.push(animal);
                }
            }
        }
    }

    /// The farm animals of a village that is out of view go.
    fn leave(&mut self, owner: i32) {
        if self.signs.remove(&owner).is_some() {
            self.generation += 1;
            self.animals.retain(|a| a.owner != Some(owner));
        }
    }

    /// Farm animals follow the village's farms, small houses, pastures and sties.
    fn sync_domestic(
        &mut self,
        owner: i32,
        buildings: &[f32],
        origin: Vec2,
        people: &[Vec2],
        ground: &dyn Fn(Vec2) -> Option<f32>,
    ) {
        let keeps = |b: &[f32]| {
            matches!(b[0] as u8, PASTURE | PIGSTY | 1) || (b[0] == 0.0 && (b[1] <= 1.0 || pet_of(b[2], b[3]).is_some()))
        };
        let yard = |b: &[f32]| [b[0].to_bits(), b[1].to_bits(), b[2].to_bits(), b[3].to_bits()];
        let sign: BTreeSet<Yard> = buildings.chunks_exact(10).filter(|b| keeps(b)).map(yard).collect();
        if self.signs.get(&owner) == Some(&sign) {
            return;
        }
        // only the yards that came or went: the animals of all others stay where they are
        let old = self.signs.insert(owner, sign.clone()).unwrap_or_default();
        self.generation += 1;
        self.animals.retain(|a| a.owner != Some(owner) || sign.contains(&a.yard));
        for b in buildings.chunks_exact(10).filter(|b| keeps(b) && !old.contains(&yard(b))) {
            let (kind, tier) = (b[0] as u8, b[1] as u8);
            let at = Vec2::new(b[2], b[3]) - origin;
            let add = |me: &mut Self,
                       species: usize,
                       n: usize,
                       home: Vec2,
                       roam: f32,
                       pen: Option<f32>| {
                for _ in 0..n {
                    let reach = pen.map_or(roam * 0.65, |fence| fence - 0.3);
                    let Some((spot, y)) =
                        me.spawn_spot(home, reach, species, pen.is_none(), people, ground)
                    else {
                        continue;
                    };
                    let mut animal = me.make(species, spot, home, roam, Some(owner));
                    animal.y = y;
                    animal.yard = yard(b);
                    animal.pen = pen;
                    me.animals.push(animal);
                }
            };
            // (not in every street of a large village)
            let most = PETS[usize::from(owner != OWN)];
            let room = |me: &Self, pet| {
                me.animals.iter().filter(|a| a.owner == Some(owner) && a.species == pet).count() < most
            };
            match kind {
                PASTURE => {
                    add(
                        self,
                        SHEEP,
                        4 + tier as usize,
                        at,
                        4.5,
                        Some(GRAZING_RADIUS),
                    );
                    if tier > 0 {
                        add(self, COW, tier as usize, at, 4.5, Some(GRAZING_RADIUS));
                    }
                }
                PIGSTY => add(self, PIG, 4 + tier as usize, at, 4.5, Some(GRAZING_RADIUS)),
                1 => {
                    add(self, SHEEP, 2, at + Vec2::Y * 4.0, 5.0, None);
                    if pet_of(b[3], b[2]).is_some() && room(self, DOG) {
                        add(self, DOG, 1, at + Vec2::Y * 4.0, 7.0, None);
                    }
                }
                0 => {
                    if tier <= 1 {
                        add(self, CHICKEN, 2, at + Vec2::Y * 3.5, 4.0, None);
                    }
                    if let Some(pet) = pet_of(b[2], b[3]).filter(|&pet| room(self, pet)) {
                        add(self, pet, 1, at + Vec2::Y * 3.0, if pet == DOG { 8.0 } else { 5.0 }, None);
                    }
                }
                _ => {}
            }
        }
    }

    /// The nearest living game animal within `radius` of `at` (scene coordinates), for a hunter.
    pub(crate) fn nearest_game(&self, at: Vec2, radius: f32) -> Option<usize> {
        self.animals
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                SPECIES[a.species].huntable
                    && !a.domestic()
                    && !matches!(a.state, State::Dead | State::Gone)
            })
            .map(|(i, a)| (i, a.at.distance_squared(at)))
            .filter(|&(_, d)| d < radius * radius)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    pub(crate) fn position(&self, i: usize) -> Option<Vec2> {
        self.animals.get(i).map(|a| a.at)
    }

    pub(crate) fn alive(&self, i: usize) -> bool {
        self.animals
            .get(i)
            .is_some_and(|a| !matches!(a.state, State::Dead | State::Gone))
    }

    /// Shot: it falls where it stands.
    pub(crate) fn kill(&mut self, i: usize) {
        if let Some(a) = self.animals.get_mut(i) {
            a.state = State::Dead;
            a.dead_for = 0.0;
            a.speed = 0.0;
        }
    }

    /// Carried off by the hunter.
    pub(crate) fn remove(&mut self, i: usize) {
        if let Some(a) = self.animals.get_mut(i) {
            a.state = State::Gone;
            a.dead_for = 0.0;
        }
    }

    /// One step: fear, wandering, the wolves' hunt, and moving with each species' gait.
    fn update(
        &mut self,
        dt: f32,
        scares: &[Vec2],
        centre: Vec2,
        ground: &dyn Fn(Vec2) -> Option<f32>,
    ) {
        self.time += dt;
        let wolves: Vec<Vec2> = self
            .animals
            .iter()
            .filter(|a| SPECIES[a.species].wolf && !matches!(a.state, State::Dead | State::Gone))
            .map(|a| a.at)
            .collect();
        let dogs: Vec<Vec2> = self.animals.iter().filter(|a| a.species == DOG).map(|a| a.at).collect();
        for i in 0..self.animals.len() {
            let mut a = self.animals[i].clone();
            let spec = &SPECIES[a.species];
            if a.state == State::Gone {
                a.dead_for += dt;
                if a.dead_for > 120.0 && !a.domestic() {
                    // new game comes into the wood
                    a.state = State::Graze;
                    let at = a.home + Vec2::new(self.random() - 0.5, self.random() - 0.5) * 8.0;
                    a.at = self.barriers.free_near(at, 0.8).unwrap_or(at);
                }
                self.animals[i] = a;
                continue;
            }
            if a.at.distance_squared(centre) > RANGE * RANGE {
                continue;
            }
            if a.state == State::Dead {
                a.dead_for += dt;
                if a.dead_for >= 75.0 {
                    a.state = State::Gone;
                    a.dead_for = 0.0;
                }
                self.animals[i] = a;
                continue;
            }
            // fear (and the wolves' hunt)
            let mut danger = Vec2::ZERO;
            let mut afraid = false;
            if a.pet() {
                // only a cat runs, and only from a dog
                for dog in dogs.iter().filter(|dog| a.species == CAT && dog.distance_squared(a.at) < 5.0) {
                    afraid = true;
                    danger += a.at - *dog;
                }
            } else if !spec.wolf {
                let near = if a.domestic() { 16.0 } else { 150.0 };
                for s in scares {
                    if s.distance_squared(a.at) < near {
                        afraid = true;
                        danger += a.at - *s;
                    }
                }
                if !a.domestic() {
                    for w in &wolves {
                        if w.distance_squared(a.at) < 200.0 {
                            afraid = true;
                            danger += a.at - *w;
                        }
                    }
                }
            } else {
                let prey = self
                    .animals
                    .iter()
                    .enumerate()
                    .filter(|(_, o)| {
                        o.species <= RABBIT && !matches!(o.state, State::Dead | State::Gone)
                    })
                    .map(|(k, o)| (k, o.at.distance_squared(a.at)))
                    .filter(|&(_, d)| d < 900.0)
                    .min_by(|p, q| p.1.total_cmp(&q.1));
                if let Some((k, d)) = prey {
                    a.target = self.animals[k].at;
                    a.state = State::Flee;
                    if d < 3.0 {
                        self.animals[k].state = State::Dead;
                        self.animals[k].dead_for = 0.0;
                        a.state = State::Graze;
                        a.timer = 6.0;
                    }
                } else if a.state == State::Flee {
                    a.state = State::Graze;
                }
            }
            if afraid {
                a.state = State::Flee;
                a.target = a.at + danger.normalize_or(Vec2::X) * 14.0;
                a.timer = 0.0;
            } else if a.state == State::Flee && !spec.wolf {
                a.timer -= dt;
                if a.timer < -2.0 {
                    a.state = State::Graze;
                }
            }
            if a.state == State::Graze {
                a.timer -= dt;
                if a.timer <= 0.0 {
                    a.state = State::Walk;
                    let angle = self.random() * std::f32::consts::TAU;
                    let d = match a.pen {
                        None => 2.0 + self.random() * a.roam,
                        Some(pen) => 0.5 + self.random() * (pen - 0.65),
                    };
                    a.target = a.home + Vec2::from_angle(angle) * d;
                    if a.species == DOG && self.random() < 0.45 {
                        a.along = 8.0 + self.random() * 16.0;
                    }
                }
            }
            // a dog walks along with whoever comes by, but not too far from home
            let mut hurry = 1.0;
            if a.along > 0.0 {
                a.along -= dt;
                let friend = scares
                    .iter()
                    .filter(|friend| friend.distance_squared(a.at) < 100.0 && friend.distance_squared(a.home) < 900.0)
                    .min_by(|p, q| p.distance_squared(a.at).total_cmp(&q.distance_squared(a.at)));
                match friend {
                    Some(friend) => {
                        let off = a.at - *friend;
                        a.target = *friend + off.normalize_or(Vec2::X) * 1.5;
                        a.state = if off.length() > 2.2 { State::Walk } else { State::Graze };
                        a.timer = 1.0;
                        hurry = (off.length() * 0.6).clamp(1.0, 3.2);
                    }
                    None => a.along = 0.0,
                }
            }
            // speed up to the wanted pace, turn smoothly, and move the gait on with the ground covered
            let mut want = match a.state {
                State::Walk => {
                    spec.walk * hurry * a.pace * (0.8 + 0.4 * (a.seed * 3.1 + self.time * 0.2).sin())
                }
                State::Flee => spec.run * (0.8 + 0.3 * a.pace),
                _ => 0.0,
            };
            let free = a.pen.is_none();
            if free && self.barriers.block(a.at, 0.1) {
                // something was built where it stands: out of there
                if let Some(out) = self.barriers.free_near(a.at, 0.8) {
                    a.at += (out - a.at).clamp_length_max(spec.run * dt);
                }
            }
            if let Some((way, left)) = a.detour {
                if a.state == State::Flee && left > dt {
                    a.detour = Some((way, left - dt));
                    a.target = a.at + way * 6.0;
                } else {
                    a.detour = None;
                }
            }
            let to = a.target - a.at;
            if matches!(a.state, State::Walk | State::Flee) && to.length() < 0.5 {
                a.state = State::Graze;
                a.timer = 3.0 + self.random() * 9.0;
                want = 0.0;
            }
            a.speed += (want - a.speed) * (dt * if want > a.speed { 3.5 } else { 6.0 }).min(1.0);
            if a.speed > 0.05 {
                let wanted = to.x.atan2(to.y);
                let turn = (wanted - a.yaw + std::f32::consts::PI)
                    .rem_euclid(std::f32::consts::TAU)
                    - std::f32::consts::PI;
                a.yaw += turn * (dt * if a.state == State::Flee { 8.0 } else { 3.5 }).min(1.0);
                let mut step = a.speed * dt;
                let forward = Vec2::new(a.yaw.sin(), a.yaw.cos());
                if free && self.barriers.block(a.at + forward * (step + a.length()), 0.2) {
                    // a wall or a building: it turns away from it before it goes on
                    step = 0.0;
                    if a.state != State::Flee {
                        a.state = State::Graze;
                        a.timer = 0.5 + self.random() * 2.0;
                        a.speed = 0.0;
                    } else if a.detour.is_none()
                        && let Some(way) = a.way_round(to.normalize_or(forward), &self.barriers)
                    {
                        a.detour = Some((way, 0.9));
                    }
                }
                a.at += forward * step;
                a.gait += std::f32::consts::TAU * step
                    / (spec.stride * (1.0 + 0.12 * a.speed / spec.walk));
                if ground(a.at).is_none_or(|h| h < 0.7) {
                    // not into the water
                    a.at -= forward * step * 2.0;
                    a.state = State::Graze;
                    a.timer = 2.0;
                    a.speed = 0.0;
                }
            }
            if let Some(pen) = a.pen {
                let out = a.at - a.home;
                if out.length() > pen {
                    a.at = a.home + out * pen / out.length();
                    a.state = State::Graze;
                    a.timer = 0.8;
                    a.speed = 0.0;
                }
            }
            a.y = ground(a.at).unwrap_or(a.y);
            a.head_clock += dt;
            self.animals[i] = a;
        }
    }
}

// ---- drawing ------------------------------------------------------------------------------------

/// A pig in one piece, its legs drawn up a little (`jests.rs`).
pub(crate) fn whole_pig() -> Geo {
    let spec = &SPECIES[PIG];
    let whole = body(PIG).with(head(PIG, false).moved(spec.neck));
    let Some(leg) = limb(PIG) else { return whole };
    spec.legs.iter().fold(whole, |pig, at| {
        pig.with(leg.clone().turned(Quat::from_rotation_x(0.9)).moved(Vec3::from(*at)))
    })
}

#[derive(Resource)]
struct Parts {
    bodies: Vec<Handle<Mesh>>,
    /// By species, with their own eyes and with googly ones.
    heads: [Vec<Handle<Mesh>>; 2],
    legs: Vec<Option<Handle<Mesh>>>,
    material: Handle<StandardMaterial>,
    coats: [Handle<StandardMaterial>; 7],
    /// What the light coats of dogs and cats are coloured with.
    pets: [[Handle<StandardMaterial>; 4]; 2],
}

impl Parts {
    fn material(&self, a: &Animal) -> &Handle<StandardMaterial> {
        if a.pet() { &self.pets[a.species - DOG][a.seed as usize % 4] } else { &self.material }
    }
}

/// The animal an entity draws: its place in the list, its number, and its finer model when near.
#[derive(Component)]
struct Body(usize, u32, Option<Actor>);

#[derive(Component)]
struct Head;

#[derive(Component)]
struct Leg(usize);

pub(crate) struct WildlifePlugin;

impl Plugin for WildlifePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Wildlife>()
            .add_systems(Startup, prepare)
            .add_systems(Update, (live, draw).chain().after(FillCrowd));
    }
}

fn prepare(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if session.is_none() {
        return;
    }
    commands.insert_resource(Parts {
        bodies: (0..SPECIES.len())
            .map(|s| meshes.add(body(s).mesh()))
            .collect(),
        heads: [false, true].map(|googly| {
            (0..SPECIES.len())
                .map(|s| meshes.add(head(s, googly).mesh()))
                .collect()
        }),
        legs: (0..SPECIES.len())
            .map(|s| limb(s).map(|g| meshes.add(g.mesh())))
            .collect(),
        material: materials.add(StandardMaterial {
            perceptual_roughness: 0.92,
            ..default()
        }),
        pets: [[0xffffff, 0x8a6a52, 0x7d7a78, 0xc98f5c], [0xe89a55, 0x77757a, 0xffffff, 0x4a4644]].map(|coats| {
            coats.map(|rgb: u32| {
                materials.add(StandardMaterial {
                    base_color: Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8),
                    perceptual_roughness: 0.92,
                    ..default()
                })
            })
        }),
        coats: [
            0xd7cab0, 0x846347, 0x9b5630, 0xd7927b, 0x4c3428, 0xe9aa5d, 0x32221d,
        ]
        .map(|rgb| {
            materials.add(StandardMaterial {
                base_color: Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8),
                perceptual_roughness: 0.9,
                ..default()
            })
        }),
    });
}

#[allow(clippy::too_many_arguments)]
fn live(
    time: Res<Time>,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    forest: Option<Res<crate::forest::Forest>>,
    orbit: Option<Single<&Orbit>>,
    (crowd, close, standing): (Res<Crowd>, Option<Res<crate::close_camera::CloseCamera>>, Res<crate::barriers::Standing>),
    clock: Res<Time<Real>>,
    mut looked: Local<Option<f32>>,
    (mut followed, mut built): (Local<Option<u64>>, Local<Vec<(i32, u64)>>),
    mut wildlife: ResMut<Wildlife>,
) {
    let (Some(session), Some(orbit)) = (session, orbit) else {
        return;
    };
    let ground = scene.ground();
    let height = |at: Vec2| ground.height_afar(at);
    let world = session.world();
    let origin = ground.origin();
    let centre = orbit.centre().xz();
    // (the player too, while walking about)
    let me = close.and_then(|close| close.feet());
    let scares: Vec<Vec2> = crowd.people.iter().map(|p| p.at.xz()).chain(me.map(|at| at.xz())).collect();
    let look = looked.is_none_or(|since| clock.elapsed_secs() - since >= LOOK_ROUND);
    if look || *followed != Some(session.revision()) {
        let near = session.places_near(centre + origin, RANGE);
        // (only when something was built or has fallen)
        let there = (i32::MIN, u64::from(standing.changes));
        let sign: Vec<(i32, u64)> =
            near.iter().map(|&(tag, place)| (tag, place.march_revision())).chain([there]).collect();
        if *built != sign {
            *built = sign;
            let mut barriers = Barriers::default();
            for (_, place) in near {
                barriers.add_village(place, origin);
                barriers.add_buildings(place, origin);
            }
            standing.join_to(&mut barriers, centre, RANGE * 2.0);
            wildlife.barriers = barriers;
        }
    }
    if !wildlife.wild_ready
        && let Some(forest) = forest
    {
        wildlife.wild_ready = true;
        wildlife.seed = (world.map_seed() % 1_000_003) as u32 + 17;
        let buildings = world.buildings_flat();
        let hall = buildings.get(2..4).map_or(Vec2::ZERO, |at| Vec2::new(at[0], at[1])) - origin;
        // (not inside the walls, where they could not have come)
        let open = wildlife.barriers.open_land(hall, 125.0);
        let trees: Vec<Vec2> =
            forest.trees_near(hall, 120.0).into_iter().filter(|&tree| open.has(tree)).collect();
        wildlife.place_wild(&trees, &scares, &height);
    }
    if *followed != Some(session.revision()) {
        *followed = Some(session.revision());
        wildlife.sync_domestic(OWN, &world.buildings_flat(), origin, &scares, &height);
    }
    let now = clock.elapsed_secs();
    if look {
        *looked = Some(now);
        for (tag, place) in session.other_places() {
            let hall = Vec2::new(place.origin_x() as f32, place.origin_y() as f32) - origin;
            let reach = crate::session::land_reach(tag, place);
            let away = hall.distance(centre) - reach;
            if away < RANGE && height(hall).is_some() {
                wildlife.sync_domestic(tag, &place.buildings_flat(), origin, &scares, &height);
            } else if away > RANGE + 60.0 {
                wildlife.leave(tag);
            }
        }
    }
    let dt = if session.is_running() {
        time.delta_secs().min(0.1)
    } else {
        0.0
    };
    wildlife.update(dt, &scares, centre, &height);
}

/// How many animals appear in a frame, and how many of them change between their finer and plainer looks: a whole herd at
/// once made the game stutter when a village came near.
const NEW_A_FRAME: usize = 8;
const CHANGES_A_FRAME: usize = 3;

fn draw(
    mut commands: Commands,
    (prefs, jests): (Res<crate::settings::Prefs>, Res<crate::jests::Jests>),
    parts: Option<Res<Parts>>,
    orbit: Option<Single<&Orbit>>,
    mut wildlife: ResMut<Wildlife>,
    art: Res<CharacterArt>,
    quality: Res<Quality>,
    graphics: Res<crate::scene::Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    mut players: Query<&mut AnimationPlayer>,
    mut bodies: Query<
        (
            Entity,
            &mut Body,
            &mut Transform,
            &mut Visibility,
            &Children,
        ),
        (Without<Head>, Without<Leg>),
    >,
    mut heads: Query<&mut Transform, (With<Head>, Without<Body>, Without<Leg>)>,
    mut legs: Query<(&Leg, &mut Transform), (Without<Body>, Without<Head>)>,
) {
    let (Some(parts), Some(orbit)) = (parts, orbit) else {
        return;
    };
    // the animals' entities follow the herds: who stayed keeps the one it has
    let googly = prefs.googly_eyes || jests.googly();
    let eyes_changed = googly != wildlife.googly;
    if wildlife.spawned != Some(wildlife.generation) || eyes_changed {
        let mut unseen: BTreeMap<u32, usize> =
            wildlife.animals.iter().enumerate().map(|(i, a)| (a.id, i)).collect();
        for (entity, mut body, ..) in &mut bodies {
            match unseen.get(&body.1).filter(|_| !eyes_changed) {
                Some(&at) => {
                    body.0 = at;
                    unseen.remove(&body.1);
                }
                None => {
                    body.0 = usize::MAX;
                    commands.entity(entity).despawn();
                }
            }
        }
        let all = unseen.len() <= NEW_A_FRAME;
        for i in unseen.into_values().take(NEW_A_FRAME) {
            let a = &wildlife.animals[i];
            let spec = &SPECIES[a.species];
            commands
                .spawn((
                    Body(i, a.id, None),
                    Mesh3d(parts.bodies[a.species].clone()),
                    MeshMaterial3d(parts.material(a).clone()),
                    Transform::from_xyz(a.at.x, a.y, a.at.y)
                        .with_rotation(Quat::from_rotation_y(a.yaw)),
                    Visibility::Hidden,
                ))
                .with_children(|animal| {
                    animal.spawn((
                        Head,
                        Mesh3d(parts.heads[usize::from(googly)][a.species].clone()),
                        MeshMaterial3d(parts.material(a).clone()),
                        Transform::from_translation(spec.neck),
                    ));
                    if let Some(leg) = &parts.legs[a.species] {
                        for k in 0..spec.legs.len() {
                            animal.spawn((
                                Leg(k),
                                Mesh3d(leg.clone()),
                                MeshMaterial3d(parts.material(a).clone()),
                                Transform::from_translation(Vec3::from(spec.legs[k])),
                                NotShadowCaster,
                            ));
                        }
                    }
                });
        }
        wildlife.spawned = all.then_some(wildlife.generation);
        wildlife.googly = googly;
    }
    let centre = orbit.centre().xz();
    let mut changes = CHANGES_A_FRAME;
    for (entity, mut body, mut transform, mut visibility, children) in &mut bodies {
        let Some(a) = wildlife.animals.get(body.0) else {
            continue;
        };
        let spec = &SPECIES[a.species];
        let dead = a.state == State::Dead;
        // a body lies until it rots away (the browser's DECAY: drawn for 35 seconds)
        if !prefs.figures
            || a.state == State::Gone
            || (dead && a.dead_for >= 35.0)
            || a.at.distance_squared(centre) > RANGE * RANGE
        {
            *visibility = Visibility::Hidden;
            continue;
        }
        *visibility = Visibility::Inherited;
        let moving = a.speed > 0.15;
        let ratio = a.speed / spec.walk;
        let gallop = spec.gait == Gait::Quad && ratio > 3.6;
        let trot = spec.gait == Gait::Quad && ratio > 1.7 && !gallop;
        let phase = a.gait;
        let (mut bob, mut pitch) = (0.0, 0.0);
        if spec.gait == Gait::Hop {
            let hop = if moving {
                (phase * 0.5).sin().abs()
            } else {
                0.0
            };
            bob = hop * (0.1 + 0.05 * ratio);
            pitch = if moving {
                (phase * 0.5).cos() * 0.35
            } else {
                0.0
            };
        } else if moving {
            bob = phase.sin().abs()
                * if gallop {
                    0.12
                } else if trot {
                    0.05
                } else {
                    0.025
                };
            pitch = phase.sin() * if gallop { 0.09 } else { 0.03 };
        }
        let sits = a.sitting();
        let (lower, front, hind) = if sits > 0.0 { seated(spec.legs) } else { default() };
        if sits > 0.0 {
            (bob, pitch) = (-lower * sits, -SITS * sits);
        }
        let side = if a.seed > 50.0 { 1.0 } else { -1.0 };
        let size = if a.pet() {
            0.92 + (a.seed % 10.0) * 0.022
        } else if a.domestic() {
            1.0
        } else {
            0.95 + (a.seed % 10.0) * 0.012
        };
        *transform = if dead {
            // rolled onto its side about its feet
            let rot = ((a.dead_for - 12.0) / 23.0).clamp(0.0, 1.0);
            Transform::from_xyz(a.at.x, a.y + 0.28 - rot * 0.15, a.at.y).with_rotation(
                Quat::from_euler(
                    EulerRot::YXZ,
                    a.yaw,
                    0.0,
                    std::f32::consts::FRAC_PI_2 * side,
                ),
            )
        } else {
            Transform::from_xyz(a.at.x, a.y + bob, a.at.y).with_rotation(Quat::from_euler(
                EulerRot::YXZ,
                a.yaw,
                pitch,
                0.0,
            ))
        }
        .with_scale(Vec3::splat(size * jests.size(a.id)));
        let native = match a.species {
            DEER => ("deer", 0),
            BOAR => ("boar", 0),
            RABBIT => ("rabbit", 0),
            WOLF => ("wolf", 0),
            SHEEP => ("sheep", 0),
            COW => ("ox", 1),
            CHICKEN => ("chicken", 2),
            PIG => ("pig", 3),
            // (these have no finer model)
            DOG | CAT => ("", 0),
            _ => unreachable!("wildlife species has a model"),
        };
        let tier = options.resolve(*quality, &graphics, crate::renderer_options::Group::People);
        let distance = a.at.distance(centre);
        let margin = if body.2.is_some() { 7.0 } else { 0.0 };
        let skinned_range = if tier == Quality::Medium { 48.0 } else { 105.0 };
        // Googly eyes are part of the browser's animals, so those stand in for the finer ones.
        let mut wanted = if tier != Quality::Low && !googly && distance < skinned_range + margin {
            let level = if distance < 19.0 || tier != Quality::Medium && distance < 29.0 {
                0
            } else if distance < 40.0 || tier != Quality::Medium && distance < 75.0 {
                1
            } else {
                2
            };
            art.animals
                .get(native.0)
                .map(|model| (model, native.1, level))
        } else {
            None
        };
        let has = body.2.as_ref().map(|actor| actor.level);
        if has != wanted.as_ref().map(|(_, _, level)| *level) && changes == 0 {
            // (it keeps the looks it has until its turn)
            wanted = has.and_then(|level| art.animals.get(native.0).map(|model| (model, native.1, level)));
        }
        if has != wanted.as_ref().map(|(_, _, level)| *level) {
            changes = changes.saturating_sub(1);
            if let Some(actor) = body.2.take() {
                commands.entity(actor.root).despawn();
            }
            if let Some((model, coat, level)) = wanted {
                let actor = model.spawn(&mut commands, entity, level);
                for &(part, fabric) in &actor.parts {
                    let color = match fabric {
                        Fabric::Linen | Fabric::Hose | Fabric::Trim | Fabric::Plate => coat,
                        Fabric::Skin if a.species != PIG => 5,
                        Fabric::Skin => 3,
                        Fabric::Eyes | Fabric::Sclera => 6,
                        Fabric::Leather | Fabric::Hair => 4,
                    };
                    let material = if art.animals.contains_key("deer") {
                        &parts.material
                    } else {
                        &parts.coats[color]
                    };
                    commands
                        .entity(part)
                        .insert(MeshMaterial3d(material.clone()));
                }
                body.2 = Some(actor);
                commands.entity(entity).remove::<Mesh3d>();
            } else {
                commands
                    .entity(entity)
                    .insert(Mesh3d(parts.bodies[a.species].clone()));
            }
            for child in children {
                if heads.contains(*child) || legs.contains(*child) {
                    commands.entity(*child).insert(if wanted.is_some() {
                        Visibility::Hidden
                    } else {
                        Visibility::Inherited
                    });
                }
            }
        }
        if let Some((model, _, _)) = wanted {
            if let Some(actor) = &mut body.2
                && let Ok(mut player) = players.get_mut(actor.root)
            {
                model.animate_animal(actor, &mut player, a.speed, phase, a.head_clock, dead);
            }
            continue;
        }
        // head: grazers drop it to the ground and chew, walkers nod, the startled raise it
        let t = a.head_clock;
        let (mut head_pitch, mut head_yaw) = (0.0, 0.0);
        if dead {
            head_pitch = 0.4;
        } else if a.pet() && a.state == State::Graze {
            // it looks about, and up at whoever it walks with
            head_pitch = SITS * sits + (t * 0.7 + a.seed).sin() * 0.12 - if a.along > 0.0 { 0.25 } else { 0.0 };
            head_yaw = (t * 0.45 + a.seed).sin() * 0.6;
        } else if a.state == State::Graze {
            let low = if a.domestic() || spec.gait == Gait::Biped {
                1.0
            } else {
                0.85
            };
            head_pitch = if spec.gait == Gait::Biped {
                (t * 5.0 + a.seed).sin().max(0.0) * 1.1
            } else {
                (0.75 + (t * 2.2).sin() * 0.08)
                    * low
                    * if (t * 0.35 + a.seed).sin() > -0.55 {
                        1.0
                    } else {
                        -0.1
                    }
            };
            head_yaw = (t * 0.5 + a.seed).sin() * 0.25;
        } else if a.state == State::Flee {
            head_pitch = -0.15;
        } else if moving {
            head_pitch = (phase + 0.6).sin() * if spec.gait == Gait::Biped { 0.5 } else { 0.1 };
        }
        let offsets: &[f32] = if spec.gait == Gait::Biped {
            &[0.0, std::f32::consts::PI]
        } else if gallop {
            &[0.0, 0.3, 2.4, 2.7]
        } else if trot {
            &[0.0, std::f32::consts::PI, std::f32::consts::PI, 0.0]
        } else {
            &[
                0.0,
                std::f32::consts::PI,
                std::f32::consts::FRAC_PI_2,
                std::f32::consts::PI * 1.5,
            ]
        };
        let amplitude = if !moving {
            0.0
        } else if spec.gait == Gait::Biped {
            0.7
        } else if gallop {
            0.95
        } else if trot {
            0.6
        } else {
            0.38
        };
        for child in children {
            if let Ok(mut head) = heads.get_mut(*child) {
                head.rotation = Quat::from_euler(EulerRot::YXZ, head_yaw, head_pitch, 0.0);
            } else if let Ok((leg, mut leg_transform)) = legs.get_mut(*child) {
                let k = leg.0;
                let swing = if dead {
                    if k % 2 == 1 { 0.7 } else { -0.5 }
                } else if sits > 0.0 {
                    sits * if k < 2 { front } else { hind }
                } else {
                    amplitude * (phase + offsets[k % offsets.len()]).sin()
                };
                leg_transform.rotation =
                    Quat::from_euler(EulerRot::XYZ, -swing, 0.0, if dead { 0.3 } else { 0.0 });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_animal_stands_on_its_feet() {
        for species in 0..SPECIES.len() {
            let spec = &SPECIES[species];
            let Some(leg) = limb(species) else { continue };
            let (low, _) = leg.bounds();
            for hip in spec.legs {
                let foot = hip[1] + low.y;
                assert!(foot.abs() < 0.08, "species {species}: feet at {foot}");
            }
        }
    }

    #[test]
    fn farm_animals_follow_their_buildings() {
        let mut life = Wildlife::default();
        // a pasture of tier 1 and a small house
        let buildings = [
            45.0, 1.0, 10.0, 10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, //
            0.0, 0.0, 30.0, 10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
        ];
        life.sync_domestic(OWN, &buildings, Vec2::ZERO, &[], &|_| Some(1.0));
        let count =
            |life: &Wildlife, s: usize| life.animals.iter().filter(|a| a.species == s).count();
        assert_eq!(
            (
                count(&life, SHEEP),
                count(&life, COW),
                count(&life, CHICKEN)
            ),
            (5, 1, 2)
        );
        for (i, a) in life.animals.iter().enumerate() {
            assert_eq!(a.y, 1.0);
            for b in &life.animals[i + 1..] {
                assert!(a.at.distance(b.at) >= 0.6);
            }
        }
        // a neighbour with a farm comes into view: the village keeps its own animals
        let before: Vec<u32> = life.animals.iter().map(|a| a.id).collect();
        let farm = [1.0, 0.0, 300.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        life.sync_domestic(7, &farm, Vec2::ZERO, &[], &|_| Some(1.0));
        assert_eq!(count(&life, SHEEP), 7);
        assert!(before.iter().eq(life.animals[..before.len()].iter().map(|a| &a.id)));
        life.leave(7);
        assert_eq!(count(&life, SHEEP), 5);
        life.sync_domestic(OWN, &buildings[..10], Vec2::ZERO, &[], &|_| Some(1.0));
        assert_eq!(
            count(&life, CHICKEN),
            0,
            "the house is gone, and its hens with it"
        );
        // another one is built, and the herd in the pasture does not move for it
        let herd = |life: &Wildlife| -> Vec<(u32, Vec2)> {
            life.animals.iter().filter(|a| a.species != CHICKEN).map(|a| (a.id, a.at)).collect()
        };
        let before = herd(&life);
        life.sync_domestic(OWN, &buildings, Vec2::ZERO, &[], &|_| Some(1.0));
        assert_eq!((count(&life, CHICKEN), herd(&life)), (2, before));
    }

    #[test]
    fn a_dog_or_a_cat_sits_with_its_feet_on_the_ground() {
        for species in [DOG, CAT] {
            let legs = SPECIES[species].legs;
            let (lower, front, hind) = seated(legs);
            for (k, hip) in legs.iter().enumerate() {
                let body = Transform::from_xyz(0.0, -lower, 0.0).with_rotation(Quat::from_rotation_x(-SITS));
                let leg = Transform::from_translation(Vec3::from(*hip))
                    .with_rotation(Quat::from_rotation_x(-if k < 2 { front } else { hind }));
                let foot = body.mul_transform(leg).transform_point(Vec3::NEG_Y * hip[1]);
                assert!(foot.y.abs() < 0.01, "species {species}, leg {k}: {foot}");
            }
        }
    }

    #[test]
    fn some_houses_have_a_dog_and_some_a_cat() {
        let of = |pet| (0..400).filter(|&i| pet_of(i as f32 * 2.0, (i % 17) as f32 * 3.0) == Some(pet)).count();
        assert!((25..80).contains(&of(DOG)) && (60..150).contains(&of(CAT)), "{} {}", of(DOG), of(CAT));
    }

    #[test]
    fn a_dog_comes_along_and_does_not_run_away() {
        let mut life = Wildlife::default();
        let mut dog = life.make(DOG, Vec2::ZERO, Vec2::ZERO, 8.0, Some(OWN));
        dog.along = 20.0;
        life.animals.push(dog);
        for i in 0..150 {
            life.update(0.1, &[Vec2::new(6.0 + i as f32 * 0.05, 0.0)], Vec2::ZERO, &|_| Some(1.0));
        }
        assert!(life.animals[0].at.distance(Vec2::new(13.5, 0.0)) < 4.0, "{}", life.animals[0].at);
    }

    #[test]
    fn game_runs_from_people() {
        let mut life = Wildlife::default();
        let deer = life.make(DEER, Vec2::ZERO, Vec2::ZERO, 12.0, None);
        life.animals.push(deer);
        let flat = |_: Vec2| Some(5.0);
        for _ in 0..30 {
            life.update(0.05, &[Vec2::new(3.0, 0.0)], Vec2::ZERO, &flat);
        }
        assert!(
            life.animals[0].at.x < -1.0,
            "it ran away from the person: {:?}",
            life.animals[0].at
        );
    }

    /// Runs with a hunter close behind until this many steps have passed.
    fn chase(life: &mut Wildlife, steps: usize, mut each: impl FnMut(&Animal)) {
        let flat = |_: Vec2| Some(5.0);
        for i in 0..steps {
            let behind = Vec2::from_angle(i as f32 * 0.013) * 4.0;
            let hunters: Vec<Vec2> = life.animals.iter().map(|a| a.at + behind).collect();
            life.update(0.03, &hunters, Vec2::ZERO, &flat);
            life.animals.iter().for_each(&mut each);
        }
    }

    #[test]
    fn no_animal_goes_through_a_wall() {
        let mut life = Wildlife::default();
        let corners = [(-15.0, -15.0), (15.0, -15.0), (15.0, 15.0), (-15.0, 15.0)].map(Vec2::from);
        for i in 0..4 {
            life.barriers.wall(corners[i], corners[(i + 1) % 4], 0.6);
        }
        // some inside the walls, some outside
        for species in [DEER, BOAR, RABBIT, SHEEP] {
            for at in [Vec2::new(5.0, 3.0), Vec2::new(-8.0, 6.0), Vec2::new(25.0, 4.0)] {
                let animal = life.make(species, at, at, 12.0, None);
                life.animals.push(animal);
            }
        }
        let inside: Vec<bool> = life.animals.iter().map(|a| a.at.abs().max_element() < 15.0).collect();
        let first = life.animals[0].id;
        let mut ran = vec![0.0; life.animals.len()];
        let mut last: Vec<Vec2> = life.animals.iter().map(|a| a.at).collect();
        chase(&mut life, 4000, |a| {
            let i = (a.id - first) as usize;
            assert_eq!(a.at.abs().max_element() < 15.0, inside[i], "animal {i} crossed the wall at {}", a.at);
            ran[i] += a.at.distance(last[i]);
            last[i] = a.at;
        });
        // and they do not just stand still before it either
        assert!(ran.iter().all(|&far| far > 60.0), "{ran:?}");
    }

    #[test]
    fn an_animal_leaves_a_place_where_something_was_built() {
        let mut life = Wildlife::default();
        let deer = life.make(DEER, Vec2::ZERO, Vec2::ZERO, 12.0, None);
        life.animals.push(deer);
        life.barriers.wall(Vec2::new(-3.0, 0.0), Vec2::new(3.0, 0.0), 1.5);
        for _ in 0..60 {
            life.update(0.05, &[], Vec2::ZERO, &|_| Some(5.0));
        }
        assert!(!life.barriers.block(life.animals[0].at, 0.1), "{}", life.animals[0].at);
    }
}
