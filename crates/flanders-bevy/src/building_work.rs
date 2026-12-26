use bevy::prelude::*;

use crate::scene::{ScenePalette, Surface};

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct WorkArt {
    stage: u8,
    upgrade: bool,
}

impl WorkArt {
    pub(crate) fn new(tier: u32, done: u32, total: u32) -> Self {
        Self {
            stage: ((done * 6) / total.max(1)).min(5) as u8,
            upgrade: tier != 0,
        }
    }

    pub(crate) fn shows_building(self) -> bool {
        self.upgrade || self.stage == 5
    }

    pub(crate) fn draw(
        self,
        parts: &mut ChildSpawnerCommands,
        palette: &ScenePalette,
        width: f32,
        height: f32,
        simple: bool,
    ) {
        let stage = if simple {
            if self.stage < 3 { 0 } else { 2 }
        } else {
            self.stage
        };
        let half = width * 0.5;
        if stage >= 1 && !self.upgrade {
            block(
                parts,
                palette,
                Surface::Stone,
                Vec3::new(0.0, 0.09, 0.0),
                Vec3::new(width, 0.23, width),
            );
        }
        let span = half
            + if self.upgrade || stage >= 3 {
                0.65
            } else {
                0.08
            };
        let top = if stage >= 4 {
            height + 0.5
        } else {
            height * 0.7
        };
        for x in [-span, span] {
            for z in [-span, span] {
                let high = if stage < 2 { 0.56 } else { top };
                block(
                    parts,
                    palette,
                    Surface::Timber,
                    Vec3::new(x, high * 0.5, z),
                    Vec3::new(0.14, high, 0.14),
                );
            }
        }
        if stage < 2 {
            return;
        }
        for y in [0.8, (top - 0.25).max(0.8)] {
            for side in [-span, span] {
                block(
                    parts,
                    palette,
                    Surface::Timber,
                    Vec3::new(0.0, y, side),
                    Vec3::new(span * 2.0, 0.14, 0.14),
                );
                block(
                    parts,
                    palette,
                    Surface::Timber,
                    Vec3::new(side, y, 0.0),
                    Vec3::new(0.14, 0.14, span * 2.0),
                );
            }
        }
        if matches!(stage, 3 | 4) && !self.upgrade {
            let wall = height * (f32::from(stage) * 0.13);
            for side in [-half, half] {
                block(
                    parts,
                    palette,
                    Surface::Stone,
                    Vec3::new(side, wall * 0.5, 0.0),
                    Vec3::new(0.24, wall, width),
                );
            }
            block(
                parts,
                palette,
                Surface::Timber,
                Vec3::new(0.0, wall * 0.5, -half),
                Vec3::new(width, wall, 0.21),
            );
        }
        if stage == 4 && !self.upgrade {
            for x in [-half, 0.0, half] {
                for side in [-1.0, 1.0] {
                    let a = Vec3::new(x, top * 0.72, side * half);
                    let b = Vec3::new(x, top, 0.0);
                    beam(parts, palette, a, b);
                }
            }
        }
        for row in 0..(5 - stage).min(3) {
            for x in [-0.24, 0.0, 0.24] {
                block(
                    parts,
                    palette,
                    Surface::Timber,
                    Vec3::new(half + 0.65 + x, 0.12 + f32::from(row) * 0.14, half),
                    Vec3::new(0.21, 0.13, 1.35),
                );
            }
        }
    }
}

pub(crate) fn icicles(parts: &mut ChildSpawnerCommands, palette: &ScenePalette, tier: u8) {
    let (length, span, eave) = match tier {
        0 => (5.2, 2.2, 1.31),
        1 => (6.0, 2.55, 4.18),
        2 => (4.5, 2.8, 4.37),
        _ => (4.8, 3.15, 5.2),
    };
    for side in [-1.0, 1.0] {
        for i in 0..7 {
            let along = length * ((i as f32 + 0.5) / 7.0 - 0.5);
            let (x, z) = if tier < 2 {
                (along, side * span)
            } else {
                (side * span, along)
            };
            let drop = 0.12 + ((i * 13 + tier as usize * 7) % 17) as f32 * 0.013;
            parts.spawn((
                Mesh3d(palette.icicle.clone()),
                MeshMaterial3d(palette.ice.clone()),
                Transform::from_xyz(x, eave - drop * 0.45, z)
                    .with_rotation(Quat::from_rotation_x(std::f32::consts::PI))
                    .with_scale(Vec3::new(0.055, drop, 0.055)),
            ));
        }
    }
}

pub(crate) fn damage(
    parts: &mut ChildSpawnerCommands,
    palette: &ScenePalette,
    width: f32,
    stage: u8,
) {
    for i in 0..usize::from(stage) * 4 {
        let turn = i as f32 * 2.399963;
        let at = Vec2::from_angle(turn) * width * (0.32 + (i % 5) as f32 * 0.056);
        let scale = (0.52 + (i % 3) as f32 * 0.17) * width.min(6.0) / 4.0;
        let transform = Transform::from_xyz(at.x, 0.18 + (i % 3) as f32 * 0.11, at.y)
            .with_rotation(Quat::from_euler(EulerRot::YXZ, turn, 0.31, 0.29))
            .with_scale(Vec3::new(scale * 1.7, scale * 0.5, scale * 0.7));
        parts.spawn((
            Mesh3d(palette.unit_box.clone()),
            MeshMaterial3d(
                palette.surfaces[if i % 3 == 0 {
                    Surface::Timber
                } else {
                    Surface::Stone
                } as usize]
                    .clone(),
            ),
            transform,
        ));
    }
}

pub(crate) fn stores(
    parts: &mut ChildSpawnerCommands,
    palette: &ScenePalette,
    kind: u8,
    tier: u8,
    amount: u8,
) {
    for at in crates_at(kind, tier, amount) {
        block(parts, palette, Surface::Timber, at, CRATE);
    }
}

/// How large a crate of goods is, and where they stand beside the door.
pub(crate) const CRATE: Vec3 = Vec3::new(0.54, 0.42, 0.51);

pub(crate) fn crates_at(kind: u8, tier: u8, amount: u8) -> impl Iterator<Item = Vec3> {
    let ((x, z), (nx, nz)) = game_core::doors::door_local(kind, tier);
    (0..amount).map(move |i| {
        let offset = 0.64 + f32::from(i / 2) * 0.65;
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        Vec3::new(x + nx * 0.9 + nz * offset * side, 0.21, z + nz * 0.9 - nx * offset * side)
    })
}

fn block(
    parts: &mut ChildSpawnerCommands,
    palette: &ScenePalette,
    surface: Surface,
    at: Vec3,
    size: Vec3,
) {
    parts.spawn((
        Mesh3d(palette.unit_box.clone()),
        MeshMaterial3d(palette.surfaces[surface as usize].clone()),
        Transform::from_translation(at).with_scale(size),
    ));
}

fn beam(parts: &mut ChildSpawnerCommands, palette: &ScenePalette, a: Vec3, b: Vec3) {
    let direction = b - a;
    parts.spawn((
        Mesh3d(palette.unit_box.clone()),
        MeshMaterial3d(palette.surfaces[Surface::Timber as usize].clone()),
        Transform::from_translation((a + b) * 0.5)
            .with_rotation(Quat::from_rotation_arc(Vec3::Y, direction.normalize()))
            .with_scale(Vec3::new(0.15, direction.length(), 0.15)),
    ));
}
