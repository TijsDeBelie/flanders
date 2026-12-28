//! A village's flag (tools/assets/src/flag.ts): a pattern in two colours with an emblem in a third, and
//! the roof tile palette chosen beside it. It travels as one whole number, the village's `style`,
//! and is painted here into an RGBA picture for the interface.

pub(crate) const PALETTE: [u32; 16] = [
    0xb03030, 0xc4572b, 0xd9a21b, 0xe8d44d, 0x4a8a3a, 0x2f7a6a, 0x2f5fa8, 0x4a3a8a, 0x8a3a7a,
    0xe8e0cc, 0x9a9a9a, 0x2a2a2e, 0x6a4a2a, 0xd98aa0, 0x7ac0d8, 0x1f3f7a,
];
pub(crate) const PATTERNS: [&str; 10] = [
    "Plain",
    "Top and bottom",
    "Left and right",
    "Cross",
    "Saltire",
    "Chevron",
    "Diagonal band",
    "Stripes",
    "Quarters",
    "Border",
];
pub(crate) const EMBLEMS: [&str; 8] = [
    "None", "Circle", "Star", "Cross", "Tower", "Crown", "Sword", "Wheat",
];
/// The roof tile palettes (name, mean colour of the tiles).
pub(crate) const ROOFS: [(&str, [u8; 3]); 8] = [
    ("Terracotta", [170, 85, 54]),
    ("Slate blue", [74, 92, 122]),
    ("Moss green", [86, 118, 72]),
    ("Ochre", [196, 150, 64]),
    ("Plum", [118, 70, 104]),
    ("Charcoal", [66, 62, 68]),
    ("Rose clay", [196, 108, 104]),
    ("Sea teal", [52, 112, 120]),
];

/// What the clay tiles' colour is multiplied by for a palette (buildings.ts `roofTile`).
pub(crate) fn roof_tint(roof: u8) -> [f32; 3] {
    let wanted = ROOFS[usize::from(roof) % ROOFS.len()].1;
    std::array::from_fn(|channel| f32::from(wanted[channel]) / f32::from(ROOFS[0].1[channel]))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Flag {
    pub(crate) pattern: u8,
    pub(crate) c1: u8,
    pub(crate) c2: u8,
    pub(crate) c3: u8,
    pub(crate) emblem: u8,
    pub(crate) roof: u8,
}

/// flag.ts `DEFAULT_FLAG`.
pub(crate) const DEFAULT: Flag = Flag {
    pattern: 2,
    c1: 6,
    c2: 9,
    c3: 2,
    emblem: 2,
    roof: 0,
};

/// The colour of the palette that is most like this one.
pub(crate) fn nearest(hex: u32) -> u8 {
    let far = |other: u32| {
        let part = |shift: u32| ((hex >> shift & 255) as i32 - (other >> shift & 255) as i32).pow(2);
        part(16) + part(8) + part(0)
    };
    (0..16_u8).min_by_key(|&i| far(PALETTE[usize::from(i)])).unwrap_or(0)
}

impl Flag {
    /// flag.ts `packFlag`: never 0, so 0 can mean "no flag chosen".
    pub(crate) fn pack(self) -> u32 {
        (1 << 24)
            | u32::from(self.pattern)
            | (u32::from(self.c1) << 4)
            | (u32::from(self.c2) << 8)
            | (u32::from(self.c3) << 12)
            | (u32::from(self.emblem) << 16)
            | (u32::from(self.roof & 7) << 25)
    }

    /// flag.ts `unpackFlag`.
    pub(crate) fn unpack(n: u32) -> Option<Self> {
        if !(1 << 24..1 << 28).contains(&n) || n & (1 << 24) == 0 {
            return None;
        }
        let flag = Self {
            pattern: (n & 15) as u8,
            c1: ((n >> 4) & 15) as u8,
            c2: ((n >> 8) & 15) as u8,
            c3: ((n >> 12) & 15) as u8,
            emblem: ((n >> 16) & 15) as u8,
            roof: ((n >> 25) & 7) as u8,
        };
        (usize::from(flag.pattern) < PATTERNS.len() && usize::from(flag.emblem) < EMBLEMS.len())
            .then_some(flag)
    }

    /// flag.ts `randomFlag`, from a seed.
    pub(crate) fn random(seed: u64) -> Self {
        let mut state = seed ^ 0x9e37_79b9_7f4a_7c15;
        Self::drawn(|n| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % n) as u8
        })
    }

    /// The flag a computer city flies: made from its key, so the same one in the browser and on
    /// every computer (main.ts `computerFlag`).
    pub(crate) fn of_key(key: &str) -> Self {
        let mut h = key
            .encode_utf16()
            .fold(2_166_136_261_u32, |h, unit| (h ^ u32::from(unit)).wrapping_mul(16_777_619));
        Self::drawn(|n| {
            h = h.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (f64::from(h) / 4_294_967_296.0 * n as f64) as u8
        })
    }

    fn drawn(mut next: impl FnMut(u64) -> u8) -> Self {
        let c1 = next(16);
        let mut c2 = next(16);
        if c2 == c1 {
            c2 = (c2 + 5) % 16;
        }
        let mut c3 = next(16);
        if c3 == c1 || c3 == c2 {
            let up = (c3 + 3) % 16;
            c3 = if up == c1 || up == c2 {
                (c3 + 7) % 16
            } else {
                up
            };
        }
        Self {
            pattern: next(PATTERNS.len() as u64),
            c1,
            c2,
            c3,
            emblem: next(EMBLEMS.len() as u64),
            roof: next(ROOFS.len() as u64),
        }
    }
}

/// A change made in the flag designer.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Edit {
    /// The next or the previous pattern.
    Pattern(i8),
    Emblem(i8),
    /// One of the three colours (0 main, 1 second, 2 emblem) set to a palette entry.
    Colour(u8, u8),
    Roof(u8),
    Random,
}

impl Edit {
    pub(crate) fn apply(self, flag: Flag, seed: u64) -> Flag {
        let step = |value: u8, by: i8, count: usize| {
            (i32::from(value) + i32::from(by)).rem_euclid(count as i32) as u8
        };
        match self {
            Edit::Pattern(by) => Flag {
                pattern: step(flag.pattern, by, PATTERNS.len()),
                ..flag
            },
            Edit::Emblem(by) => Flag {
                emblem: step(flag.emblem, by, EMBLEMS.len()),
                ..flag
            },
            Edit::Colour(0, c) => Flag { c1: c % 16, ..flag },
            Edit::Colour(1, c) => Flag { c2: c % 16, ..flag },
            Edit::Colour(_, c) => Flag { c3: c % 16, ..flag },
            Edit::Roof(r) => Flag {
                roof: r % 8,
                ..flag
            },
            Edit::Random => Flag::random(seed),
        }
    }
}

pub(crate) fn rgb(colour: u32) -> [u8; 3] {
    [(colour >> 16) as u8, (colour >> 8) as u8, colour as u8]
}

/// A w × h picture to paint into, as flag.ts `drawFlag` paints a canvas.
struct Canvas {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

impl Canvas {
    fn put(&mut self, x: usize, y: usize, c: [u8; 3]) {
        let i = (y * self.w + x) * 4;
        self.px[i..i + 3].copy_from_slice(&c);
        self.px[i + 3] = 255;
    }

    /// Fills every pixel whose centre passes `inside`.
    fn fill(&mut self, c: [u8; 3], inside: impl Fn(f32, f32) -> bool) {
        for y in 0..self.h {
            for x in 0..self.w {
                if inside(x as f32 + 0.5, y as f32 + 0.5) {
                    self.put(x, y, c);
                }
            }
        }
    }

    fn rect(&mut self, c: [u8; 3], x: f32, y: f32, w: f32, h: f32) {
        self.fill(c, |px, py| px >= x && px < x + w && py >= y && py < y + h);
    }

    fn poly(&mut self, c: [u8; 3], pts: &[(f32, f32)]) {
        self.fill(c, |px, py| {
            let mut inside = false;
            let mut j = pts.len() - 1;
            for i in 0..pts.len() {
                let ((xi, yi), (xj, yj)) = (pts[i], pts[j]);
                if (yi > py) != (yj > py) && px < (xj - xi) * (py - yi) / (yj - yi) + xi {
                    inside = !inside;
                }
                j = i;
            }
            inside
        });
    }

    fn line(&mut self, c: [u8; 3], a: (f32, f32), b: (f32, f32), width: f32) {
        self.fill(c, |px, py| {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let t = (((px - a.0) * dx + (py - a.1) * dy) / (dx * dx + dy * dy).max(1e-6))
                .clamp(0.0, 1.0);
            let (qx, qy) = (a.0 + dx * t - px, a.1 + dy * t - py);
            qx * qx + qy * qy <= width * width * 0.25
        });
    }
}

/// Paints the flag into a w × h RGBA picture (flag.ts `drawFlag`).
pub(crate) fn paint(flag: Flag, w: usize, h: usize) -> Vec<u8> {
    let colour = |i: u8| rgb(PALETTE[usize::from(i) % 16]);
    let (c1, c2, c3) = (colour(flag.c1), colour(flag.c2), colour(flag.c3));
    let mut g = Canvas {
        w,
        h,
        px: vec![0; w * h * 4],
    };
    let (wf, hf) = (w as f32, h as f32);
    g.rect(c1, 0.0, 0.0, wf, hf);
    match flag.pattern {
        1 => g.rect(c2, 0.0, hf / 2.0, wf, hf / 2.0),
        2 => g.rect(c2, wf / 2.0, 0.0, wf / 2.0, hf),
        3 => {
            g.rect(c2, 0.0, hf * 0.4, wf, hf * 0.2);
            g.rect(c2, wf * 0.3, 0.0, wf * 0.2, hf);
        }
        4 => {
            g.poly(
                c2,
                &[
                    (0.0, 0.0),
                    (wf * 0.12, 0.0),
                    (wf, hf * 0.88),
                    (wf, hf),
                    (wf * 0.88, hf),
                    (0.0, hf * 0.12),
                ],
            );
            g.poly(
                c2,
                &[
                    (wf, 0.0),
                    (wf, hf * 0.12),
                    (wf * 0.12, hf),
                    (0.0, hf),
                    (0.0, hf * 0.88),
                    (wf * 0.88, 0.0),
                ],
            );
        }
        5 => g.poly(
            c2,
            &[
                (0.0, hf * 0.25),
                (wf / 2.0, hf * 0.7),
                (wf, hf * 0.25),
                (wf, hf * 0.5),
                (wf / 2.0, hf * 0.95),
                (0.0, hf * 0.5),
            ],
        ),
        6 => g.poly(
            c2,
            &[
                (0.0, hf * 0.7),
                (0.0, hf),
                (wf * 0.35, hf),
                (wf, hf * 0.3),
                (wf, 0.0),
                (wf * 0.65, 0.0),
            ],
        ),
        7 => {
            for i in 0..4 {
                g.rect(c2, 0.0, hf * (0.1 + i as f32 * 0.25), wf, hf * 0.12);
            }
        }
        8 => {
            g.rect(c2, 0.0, 0.0, wf / 2.0, hf / 2.0);
            g.rect(c2, wf / 2.0, hf / 2.0, wf / 2.0, hf / 2.0);
        }
        9 => {
            let lw = (hf * 0.1).max(2.0);
            g.fill(c2, |x, y| x < lw || y < lw || x > wf - lw || y > hf - lw);
        }
        _ => {}
    }
    let (cx, cy, r) = (wf / 2.0, hf / 2.0, wf.min(hf) * 0.26);
    match flag.emblem {
        1 => g.fill(c3, |x, y| (x - cx).powi(2) + (y - cy).powi(2) <= r * r),
        2 => {
            let pts: Vec<(f32, f32)> = (0..10)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                    let rr = if i % 2 == 1 { r * 0.45 } else { r * 1.1 };
                    (cx + a.cos() * rr, cy + a.sin() * rr)
                })
                .collect();
            g.poly(c3, &pts);
        }
        3 => {
            g.rect(c3, cx - r * 0.25, cy - r, r * 0.5, r * 2.0);
            g.rect(c3, cx - r, cy - r * 0.25, r * 2.0, r * 0.5);
        }
        4 => {
            g.rect(c3, cx - r * 0.6, cy - r * 0.2, r * 1.2, r * 1.2);
            for dx in [-0.6, -0.15, 0.3] {
                g.rect(c3, cx + r * dx, cy - r * 0.6, r * 0.3, r * 0.45);
            }
        }
        5 => g.poly(
            c3,
            &[
                (cx - r, cy + r * 0.6),
                (cx - r, cy - r * 0.5),
                (cx - r * 0.5, cy),
                (cx, cy - r * 0.8),
                (cx + r * 0.5, cy),
                (cx + r, cy - r * 0.5),
                (cx + r, cy + r * 0.6),
            ],
        ),
        6 => {
            g.poly(
                c3,
                &[
                    (cx - r * 0.12, cy - r),
                    (cx + r * 0.12, cy - r),
                    (cx + r * 0.12, cy + r * 0.5),
                    (cx - r * 0.12, cy + r * 0.5),
                ],
            );
            g.rect(c3, cx - r * 0.5, cy + r * 0.3, r, r * 0.16);
        }
        7 => {
            let lw = (r * 0.14).max(1.5);
            g.line(c3, (cx, cy + r), (cx, cy - r * 0.6), lw);
            for i in 0..3 {
                let y0 = cy + r * (0.5 - i as f32 * 0.4);
                let y1 = cy + r * (0.1 - i as f32 * 0.4);
                g.line(c3, (cx, y0), (cx - r * 0.55, y1), lw);
                g.line(c3, (cx, y0), (cx + r * 0.55, y1), lw);
            }
        }
        _ => {}
    }
    g.px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terracotta_leaves_the_tiles_as_they_are() {
        assert_eq!(roof_tint(0), [1.0; 3]);
        let [red, _, blue] = roof_tint(1);
        assert!(red < 0.5 && blue > 2.0, "slate blue: {red} {blue}");
    }

    #[test]
    fn a_flag_packs_as_in_the_browser() {
        // flag.ts: packFlag(DEFAULT_FLAG) = 1<<24 | 2 | 6<<4 | 9<<8 | 2<<12 | 2<<16
        assert_eq!(
            DEFAULT.pack(),
            (1 << 24) | 2 | (6 << 4) | (9 << 8) | (2 << 12) | (2 << 16)
        );
        assert_eq!(Flag::unpack(DEFAULT.pack()), Some(DEFAULT));
        assert_eq!(Flag::unpack(0), None);
        assert_eq!(Flag::unpack((1 << 24) | 12), None, "no such pattern");
        for seed in 0..50 {
            let flag = Flag::random(seed);
            assert_eq!(Flag::unpack(flag.pack()), Some(flag));
            assert_ne!(flag.c1, flag.c2);
        }
    }

    #[test]
    fn a_computer_city_flies_the_flag_it_has_in_the_browser() {
        // what flag.ts and main.ts `computerFlag` give for these keys
        assert_eq!(Flag::of_key("pve-computer-1-village-key").pack(), 16_834_135);
        assert_eq!(Flag::of_key("pve-computer-2-village-key").pack(), 251_967_378);
    }

    #[test]
    fn the_picture_shows_the_pattern_and_emblem() {
        let w = 60;
        let px = paint(DEFAULT, w, 40);
        let at = |x: usize, y: usize| {
            [
                px[(y * w + x) * 4],
                px[(y * w + x) * 4 + 1],
                px[(y * w + x) * 4 + 2],
            ]
        };
        assert_eq!(at(2, 2), rgb(PALETTE[6]), "left half the main colour");
        assert_eq!(at(57, 2), rgb(PALETTE[9]), "right half the second");
        assert_eq!(at(30, 20), rgb(PALETTE[2]), "a star in the middle");
    }
}

// ---- the flag on the village's buildings ----------------------------------------------------

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

/// Flies the village's flag on the flag poles of its buildings (the models' `village-flag`
/// cloths, as buildings.ts `flagOf`), and again whenever it changes.
pub(crate) struct FlagPlugin;

impl Plugin for FlagPlugin {
    fn build(&self, app: &mut App) {
        crate::physics_cloth::register(app);
        app.init_resource::<FlagLook>()
            .add_systems(Update, (tag_flags, dress_flags).chain());
    }
}

/// A flag cloth of a building model.
#[derive(Component)]
struct VillageFlag;

/// The material the cloth wears, for the style it was dressed in.
#[derive(Component)]
struct Dressed(u32);

#[derive(Resource, Default)]
struct FlagLook {
    style: u32,
    material: Option<Handle<StandardMaterial>>,
    /// The same with the buildings' weather (snow, rain), for cloths already converted by
    /// `building_surfaces`.
    weathered: Option<Handle<crate::building_surfaces::BuildingMaterial>>,
}

/// The flag as a picture (w × h), for a texture or the interface.
pub(crate) fn image(flag: Flag, w: u32, h: u32) -> Image {
    Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        paint(flag, w as usize, h as usize),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    )
}

fn tag_flags(mut commands: Commands, named: Query<(Entity, &Name), Added<Name>>) {
    for (entity, name) in &named {
        if name.as_str() == "village-flag" {
            commands.entity(entity).insert(VillageFlag);
        }
    }
}

/// Our own village's flags (within its border of the hall) take the flag; a rival's keep its banner.
#[allow(clippy::type_complexity)]
fn dress_flags(
    mut commands: Commands,
    session: Option<NonSend<crate::session::Session>>,
    scene: Res<crate::scene::WorldScene>,
    mut look: ResMut<FlagLook>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    (mut weathered, motion): (
        ResMut<Assets<crate::building_surfaces::BuildingMaterial>>,
        Res<crate::atmosphere::SceneMotion>,
    ),
    flags: Query<(Entity, &GlobalTransform, &Children, Option<&Dressed>), With<VillageFlag>>,
    mut cloths: Query<&mut MeshMaterial3d<StandardMaterial>>,
    mut weathered_cloths: Query<
        &mut MeshMaterial3d<crate::building_surfaces::BuildingMaterial>,
        Without<MeshMaterial3d<StandardMaterial>>,
    >,
) {
    let Some(session) = session else { return };
    let world = session.world();
    let style = world.style();
    if look.material.is_none() || look.style != style {
        let flag = Flag::unpack(style).unwrap_or(DEFAULT);
        let texture = images.add(image(flag, 96, 64));
        let cloth = StandardMaterial {
            // (dyed wool: at full strength white and blue shone out of the dark at night)
            base_color: Color::linear_rgb(0.62, 0.60, 0.57),
            base_color_texture: Some(texture),
            perceptual_roughness: 0.8,
            double_sided: true,
            cull_mode: None,
            ..default()
        };
        look.weathered = Some(weathered.add(crate::building_surfaces::material(
            cloth.clone(),
            scene.ground().origin(),
            &motion,
        )));
        look.material = Some(materials.add(cloth));
        look.style = style;
    }
    let (Some(material), Some(weathered_material)) =
        (look.material.clone(), look.weathered.clone())
    else {
        return;
    };
    let buildings = world.buildings_flat();
    let Some(hall) = buildings.get(2..4) else {
        return;
    };
    let hall = Vec2::new(hall[0], hall[1]) - scene.ground().origin();
    let reach = world.build_radius() as f32 + 20.0;
    for (entity, at, children, dressed) in &flags {
        if dressed.is_some_and(|d| d.0 == style) || *at == GlobalTransform::IDENTITY {
            continue;
        }
        if at.translation().xz().distance(hall) > reach {
            // a neighbour's flag: leave its banner, and stop looking at it
            commands.entity(entity).insert(Dressed(style));
            continue;
        }
        for part in std::iter::once(entity).chain(children.iter()) {
            if let Ok(mut cloth) = cloths.get_mut(part) {
                cloth.0 = material.clone();
            }
            if let Ok(mut cloth) = weathered_cloths.get_mut(part) {
                cloth.0 = weathered_material.clone();
            }
        }
        commands.entity(entity).insert(Dressed(style));
    }
}
