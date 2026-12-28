//! From what somebody wears and carries (`figure::Look`) to the pieces that are sewn for them (`clothes.rs` and
//! `figure/faces.rs`), with a face, hair and a height of their own.

use bevy::prelude::*;

use crate::{
    character_art::Fabric,
    clothes::{self, Bones, Cloth, Garment, Kit, Over},
    figure::{
        Look,
        faces::{self, Beard, Cut, Face},
        hat, tool,
    },
};

/// How somebody is dressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Wear {
    /// A tunic or a gown; with `Look::armor` mail under a surcoat.
    #[default]
    Plain,
    /// Leather without sleeves over a shirt.
    Jerkin,
    Apron,
    Cloak,
    /// Of a monk or a priest.
    Habit,
    /// The padded coat of a foot soldier.
    Gambeson,
    /// Padding over mail.
    Jack,
    /// Plate over mail, under a surcoat.
    Knight,
}

/// One thing that is sewn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Piece {
    Linen(Garment),
    Hose,
    Skin(Face),
    /// Of the skin only the hands, for the body one looks down on.
    Hands,
    Kit(Kit),
    Hair(Cut, Beard),
    Over(Over),
    Plate,
}

/// The places on a body for the pieces.
pub(crate) const SLOTS: [Fabric; 7] = [Fabric::Linen, Fabric::Hose, Fabric::Skin, Fabric::Leather, Fabric::Hair, Fabric::Trim, Fabric::Plate];

pub(crate) type Outfit = [Option<Piece>; SLOTS.len()];

impl Piece {
    pub(crate) fn all() -> Vec<Self> {
        let hair = Cut::ALL.into_iter().flat_map(|cut| {
            let beards = if cut.woman() { &Beard::ALL[..1] } else { &Beard::ALL[..] };
            beards.iter().map(move |&beard| Self::Hair(cut, beard))
        });
        Garment::ALL
            .map(Self::Linen)
            .into_iter()
            .chain([Self::Hose, Self::Plate, Self::Hands])
            .chain(Face::ALL.map(Self::Skin))
            .chain(Kit::ALL.map(Self::Kit))
            .chain(Over::ALL.map(Self::Over))
            .chain(hair)
            .collect()
    }

    /// What does for it far away, where most differences are too small to see.
    pub(crate) fn from_afar(self) -> Option<Self> {
        Some(match self {
            Self::Skin(_) | Self::Hands => Self::Skin(Face::Man),
            Self::Hair(cut, _) => Self::Hair(cut, Beard::None),
            Self::Kit(Kit::Soldier | Kit::Swordsman) => Self::Kit(Kit::Man),
            Self::Kit(Kit::Monk) => Self::Kit(Kit::Woman),
            // (his legs are the colour of steel then)
            Self::Plate => return None,
            other => other,
        })
    }
}

/// The parts of a body as they are in the model, for one level of detail.
pub(crate) struct Body {
    linen: Cloth,
    hose: Cloth,
    skin: Cloth,
    leather: Cloth,
    hair: Cloth,
    eyes: Option<Cloth>,
}

impl Body {
    /// From the parts of the model: what a part is called, and its mesh.
    pub(crate) fn of<'a>(part: impl Fn(Fabric) -> Option<&'a Mesh>) -> Option<Self> {
        let cloth = |fabric| Cloth::of(part(fabric)?);
        Some(Self {
            linen: cloth(Fabric::Linen)?,
            hose: cloth(Fabric::Hose)?,
            skin: clothes::close_hands(cloth(Fabric::Skin)?),
            leather: cloth(Fabric::Leather)?,
            hair: cloth(Fabric::Hair)?,
            eyes: cloth(Fabric::Eyes).zip(cloth(Fabric::Sclera)).map(|(iris, white)| clothes::eyes(&iris, &white)),
        })
    }

    pub(crate) fn sew(&self, level: usize, piece: Piece, bones: &Bones) -> Cloth {
        match piece {
            Piece::Linen(garment) => clothes::sew_linen(&self.linen, level, garment, bones),
            Piece::Hose => clothes::slim_legs(self.hose.clone(), bones),
            // (everybody has shoes, and bare toes would stick out of the plainest ones)
            Piece::Skin(face) => faces::skin(self.skin.cut(|at| at.y > 0.10), &self.hair, face, level),
            Piece::Hands => faces::skin(self.skin.cut(|at| at.y > 0.10 && at.y < 1.2), &Cloth::default(), Face::Man, level),
            Piece::Kit(kit) => {
                let kit = clothes::sew_kit(&self.leather, level, kit, bones);
                // (the eyes have colours of their own as well)
                match &self.eyes {
                    Some(eyes) if level < 2 => kit.with(eyes.clone()),
                    _ => kit,
                }
            }
            Piece::Hair(cut, beard) => faces::hair(&self.hair, &self.skin, (cut, beard), level, bones),
            Piece::Over(over) => clothes::sew_over(&self.linen, level, over, bones),
            Piece::Plate => clothes::sew_plate(&self.leather, &self.skin, level, bones),
        }
    }
}

/// What somebody is born with, or grew.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Features {
    pub face: Face,
    pub cut: Cut,
    pub beard: Beard,
    pub hair: u32,
    /// How tall and how broad, by the usual size.
    pub size: Vec2,
}

/// Mail is this grey, whoever wears it.
pub(crate) const MAIL: u32 = 0x70757b;
const HAIR: [u32; 6] = [0x2a1d15, 0x4b3426, 0x775236, 0x3a2a20, 0x6a3a22, 0xa88450];
const GREY: u32 = 0x8d8a84;
const LEATHERS: [u32; 4] = [0x5a4530, 0x6b5138, 0x483829, 0x4c4238];
const CLOAKS: [u32; 4] = [0x5f3f34, 0x46503c, 0x414c58, 0x5a5348];
const UNDYED: u32 = 0xcfc4ac;
pub(crate) const SKINS: [u32; 5] = [0xe8c4a0, 0xd9a877, 0xc68e63, 0xf0d2b4, 0xb98055];
/// What plants dye wool: madder, woad, weld, undyed, walnut, woad over weld, russet, the grey of the sheep, weak madder.
pub(crate) const DYES: [u32; 9] = [0x7b5149, 0x56616b, 0xa0916e, 0xafa697, 0x65574b, 0x686e59, 0x7f6555, 0x83807c, 0x8e6f65];
pub(crate) const GOWNS: [u32; 7] = [0x7b5149, 0x56616b, 0xa0916e, 0x715960, 0x686e59, 0x917c6b, 0x5c5f70];
pub(crate) const HOSE: [u32; 4] = [0x4a3f34, 0x5a5348, 0x3f3a36, 0x6b5540];
/// The rags of outlaws, and the boards of their shields.
const RAGS: [u32; 4] = [0x5a4a38, 0x4a4238, 0x564d35, 0x47403c];
const BOARDS: [u32; 3] = [0x6a5236, 0x5a4a3a, 0x70583c];
const HORSES: [u32; 4] = [0, 0x5a4030, 0x8d8578, 0x3a2c24];

/// One of so many, always the same for the same person and question.
fn choice(who: u32, question: u32, of: u32) -> u32 {
    let mut v = who.wrapping_mul(0x9e37_79b1) ^ question.wrapping_mul(0x85eb_ca6b).wrapping_add(0x27d4_eb2f);
    v ^= v >> 15;
    v = v.wrapping_mul(0x2c1b_3c6d);
    v ^= v >> 12;
    v = v.wrapping_mul(0x297a_2d39);
    (v ^ v >> 15) % of
}

/// The number of somebody's features, from whatever they are known by.
pub(crate) fn someone(seed: f32) -> u8 {
    1 + (((seed * 12.9898).sin() * 43_758.547).rem_euclid(1.0) * 254.0) as u8
}

/// A soldier of this kind in the colour of his lord, with these arms (`Look::arms`).
pub(crate) fn soldier(kind: u8, livery: u32, arms: u32, who: u8) -> Look {
    let n = usize::from(who);
    let base = Look { who, arms, body: livery, cap: livery, skin: SKINS[n % 5], legs: HOSE[n / 5 % 4], ..default() };
    match kind {
        0 => Look { wear: Wear::Gambeson, hat: Some(hat::KETTLE), tool: tool::SPEAR, shield: Some((0, livery)), ..base },
        1 => Look { wear: Wear::Jerkin, hat: Some(hat::HOOD), tool: tool::BOW, ..base },
        2 => Look { armor: true, hat: Some(hat::HELM), tool: tool::SWORD, shield: Some((1, livery)), legs: 0x4a4a52, ..base },
        3 => Look {
            armor: true,
            wear: Wear::Knight,
            hat: Some(hat::GREAT),
            tool: tool::SWORD,
            shield: Some((1, livery)),
            mounted: true,
            coat: HORSES[n % 4],
            ..base
        },
        _ => Look { armor: true, wear: Wear::Jack, hat: Some(hat::KETTLE), tool: tool::CROSSBOW, ..base },
    }
}

/// An outlaw who fights as that kind of soldier, in what he could find.
pub(crate) fn outlaw(kind: u8, who: u8) -> Look {
    let n = usize::from(who);
    let shield = Some((0, BOARDS[n % 3]));
    let base = Look {
        who,
        arms: crate::figure::patterns::BARE,
        body: RAGS[n / 3 % 4],
        cap: RAGS[n / 4 % 4],
        skin: SKINS[n % 5],
        legs: 0x2f2a26,
        hat: Some(hat::BANDIT),
        wear: [Wear::Jerkin, Wear::Plain, Wear::Cloak, Wear::Jerkin][n / 2 % 4],
        ..default()
    };
    match kind {
        0 => Look { tool: tool::SPEAR, shield, ..base },
        1 => Look { tool: tool::BOW, wear: Wear::Jerkin, ..base },
        2 => Look { tool: tool::AXE, shield, wear: Wear::Gambeson, ..base },
        3 => Look { tool: tool::SWORD, shield, wear: Wear::Cloak, mounted: true, coat: HORSES[n % 4], ..base },
        _ => Look { tool: tool::CROSSBOW, wear: Wear::Gambeson, ..base },
    }
}

/// Somebody without a trade; `draw` answers each question with a number from 0 to 1.
pub(crate) fn townsfolk(woman: bool, child: bool, who: u8, draw: impl Fn(f32) -> f32) -> Look {
    let pick = |list: &[u32], k: f32| list[(draw(k) * list.len() as f32) as usize % list.len()];
    let base = Look { who, young: child, skin: pick(&SKINS, 6.0), ..default() };
    if woman {
        let body = pick(&GOWNS, 5.0);
        return Look {
            body,
            legs: body,
            dress: true,
            hat: (draw(4.0) < if child { 0.15 } else { 0.5 }).then_some(hat::COIF),
            wear: if !child && draw(13.0) < 0.45 { Wear::Apron } else { Wear::Plain },
            ..base
        };
    }
    let hats = [Some(hat::CAP), Some(hat::STRAW), Some(hat::FELT), Some(hat::HOOD), Some(hat::CHAPERON), Some(hat::CAP), None, None, None];
    let wear = [Wear::Plain, Wear::Jerkin, Wear::Plain, Wear::Cloak, Wear::Jerkin, Wear::Plain, Wear::Plain];
    Look {
        body: pick(&DYES, 5.0),
        legs: pick(&HOSE, 14.0),
        hat: if child && draw(4.0) < 0.7 { None } else { hats[(draw(4.0) * 9.0) as usize % 9] },
        wear: if child { Wear::Plain } else { wear[(draw(13.0) * 7.0) as usize % 7] },
        ..base
    }
}

impl Look {
    /// The number that their features are drawn from.
    pub(crate) fn whose(&self) -> u8 {
        if self.who != 0 { self.who } else { 1 + choice(self.skin ^ self.legs.rotate_left(9), 0, 255) as u8 }
    }

    pub(crate) fn woman(&self) -> bool {
        self.dress && self.wear != Wear::Habit
    }

    /// In plate from head to foot.
    pub(crate) fn knight(&self) -> bool {
        self.wear == Wear::Knight || self.armor && self.wear == Wear::Plain && self.hat == Some(hat::GREAT)
    }

    pub(crate) fn garment(&self) -> Garment {
        match self.wear {
            Wear::Gambeson => Garment::Coat,
            Wear::Jack | Wear::Knight => Garment::Mail,
            Wear::Habit => Garment::Habit,
            _ if self.armor => Garment::Mail,
            _ if self.dress => Garment::Gown,
            _ => Garment::Tunic,
        }
    }

    /// What they have on over it, and its colour.
    pub(crate) fn outer(&self) -> Option<(Over, u32)> {
        let who = u32::from(self.whose());
        let own = |else_: u32| if self.over == 0 { else_ } else { self.over };
        Some(match self.wear {
            Wear::Jerkin => (Over::Jerkin, own(LEATHERS[choice(who, 1, 4) as usize])),
            Wear::Apron => (Over::Apron, own(UNDYED)),
            Wear::Cloak => (Over::Cloak, own(CLOAKS[choice(who, 2, 4) as usize])),
            Wear::Habit => (Over::Cowl, own(crate::figure::mix(self.body, 0x000000, 0.12))),
            Wear::Jack => (Over::Jack, own(self.body)),
            Wear::Knight => (Over::Surcoat, own(self.body)),
            Wear::Plain if self.armor => (Over::Surcoat, own(self.body)),
            Wear::Plain | Wear::Gambeson => return None,
        })
    }

    /// What their hat is dyed with; white for what has colours of its own, and a little less for what shines in the sun.
    pub(crate) fn cap_dye(&self) -> u32 {
        let usual: &[u32] = match self.hat {
            Some(hat::HOOD) => &[0x57644e, 0x6a4a34, 0x4c5560, 0x7a5236, 0x5b5248],
            Some(hat::CAP) => &[0x7c4a3e, 0x5a6248, 0x4f5a6a, 0x6b5a3a, 0x8a7a5e],
            Some(hat::CHAPERON) => &[0x7a2f33, 0x3f4f62, 0x5a3f58, 0x7a5a2c],
            Some(hat::FELT) => &[0x5a5148, 0x453a32, 0x6a5a48],
            Some(hat::HELM | hat::KETTLE | hat::GREAT) => return 0xbcc0c4,
            Some(hat::COIF) => return 0xe6dfd2,
            _ => return 0xffffff,
        };
        if self.cap != 0 { self.cap } else { usual[choice(u32::from(self.whose()), 11, usual.len() as u32) as usize] }
    }

    fn kit(&self) -> Kit {
        let fights = self.armor || self.shield.is_some() || matches!(self.wear, Wear::Gambeson | Wear::Jack | Wear::Knight);
        match self.tool {
            _ if self.wear == Wear::Habit => Kit::Monk,
            _ if self.dress => Kit::Woman,
            tool::BOW => Kit::Archer,
            tool::SWORD => Kit::Swordsman,
            _ if self.knight() => Kit::Swordsman,
            _ if fights => Kit::Soldier,
            _ => Kit::Man,
        }
    }

    pub(crate) fn features(&self) -> Features {
        let who = u32::from(self.whose());
        let (woman, young) = (self.woman(), self.young);
        // (what lies close round the head leaves no room for much hair)
        let close = matches!(self.hat, Some(hat::HOOD | hat::HELM | hat::KETTLE | hat::GREAT | hat::COIF | hat::BANDIT));
        let (mut face, mut cut) = if woman {
            (Face::Woman, [Cut::Knot, Cut::Braids, Cut::Loose, Cut::Knot, Cut::Braids][choice(who, 3, 5) as usize])
        } else {
            let cut = [Cut::Short, Cut::Page, Cut::Ring, Cut::Short, Cut::Page, Cut::Short, Cut::Page][choice(who, 4, if young { 2 } else { 7 }) as usize];
            (if young || choice(who, 5, 5) > 1 { Face::Man } else { Face::Rough }, cut)
        };
        if self.wear == Wear::Habit && self.hat.is_none() {
            cut = Cut::Ring;
        }
        if close {
            cut = Cut::Short;
        }
        if cut == Cut::Ring {
            face = Face::Bald;
        }
        let beard = if woman || young || matches!(self.hat, Some(hat::GREAT | hat::BANDIT)) {
            Beard::None
        } else {
            [Beard::None, Beard::Short, Beard::Full, Beard::None, Beard::Moustache, Beard::Short, Beard::None, Beard::Full][choice(who, 6, 8) as usize]
        };
        let old = !young && (cut == Cut::Ring && choice(who, 7, 2) == 0 || choice(who, 7, 9) == 0);
        // (among people with a dark skin nobody is fair)
        let hair = if old { GREY } else { HAIR[choice(who, 8, if self.skin & 0xff > 0x90 { 6 } else { 4 }) as usize] };
        let share = |question: u32| choice(who, question, 101) as f32 / 100.0;
        let tall = 0.945 + 0.115 * share(9) - if woman { 0.035 } else { 0.0 };
        let wide = 0.965 + 0.085 * share(10) - if woman { 0.045 } else { 0.0 };
        Features { face, cut, beard, hair, size: if young { Vec2::ONE } else { Vec2::new(wide, tall) } }
    }

    /// The pieces for each of the `SLOTS`.
    pub(crate) fn outfit(&self) -> Outfit {
        let (garment, features) = (self.garment(), self.features());
        [
            Some(Piece::Linen(garment)),
            (!garment.long()).then_some(Piece::Hose),
            Some(if self.headless { Piece::Hands } else { Piece::Skin(features.face) }),
            Some(Piece::Kit(self.kit())),
            (!self.headless).then_some(Piece::Hair(features.cut, features.beard)),
            self.outer().map(|(over, _)| Piece::Over(over)),
            self.knight().then_some(Piece::Plate),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn everybody() -> impl Iterator<Item = Look> {
        let wear = [Wear::Plain, Wear::Jerkin, Wear::Apron, Wear::Cloak, Wear::Habit, Wear::Gambeson, Wear::Jack, Wear::Knight];
        let hats = std::iter::once(None).chain((0..10).map(Some));
        hats.flat_map(move |hat| wear.into_iter().map(move |wear| (hat, wear))).flat_map(|(hat, wear)| {
            (0..64_u32).map(move |i| Look {
                hat,
                wear,
                who: (i * 4 + 1) as u8,
                dress: i % 4 == 1,
                armor: i % 4 == 2,
                young: i % 8 == 3,
                tool: (i % 19) as u8,
                skin: 0xe8c4a0,
                ..default()
            })
        })
    }

    #[test]
    fn every_piece_that_somebody_wears_is_sewn() {
        let sewn = Piece::all();
        for look in everybody() {
            for piece in look.outfit().into_iter().flatten() {
                assert!(sewn.contains(&piece), "{piece:?} of {look:?}");
                assert!(piece.from_afar().is_none_or(|piece| sewn.contains(&piece)), "{piece:?} from afar");
            }
        }
    }

    #[test]
    fn women_and_children_have_no_beards_and_nothing_sticks_out_of_a_helmet() {
        for look in everybody() {
            let features = look.features();
            assert!(features.beard == Beard::None || !look.woman() && !look.young, "{look:?}");
            assert_eq!(features.cut.woman(), look.woman() && !matches!(look.hat, Some(hat::HOOD | hat::HELM | hat::KETTLE | hat::GREAT | hat::COIF | hat::BANDIT)));
            assert!((0.88..1.08).contains(&features.size.x) && (0.88..1.08).contains(&features.size.y), "{:?}", features.size);
            if matches!(look.hat, Some(hat::HELM | hat::KETTLE | hat::GREAT)) {
                assert_eq!(features.cut, Cut::Short);
            }
        }
    }

    #[test]
    fn a_village_has_many_faces_and_everybody_keeps_theirs() {
        let looks: Vec<Look> = (1..=60).map(|who| Look { who, skin: 0xe8c4a0, ..default() }).collect();
        let kinds: std::collections::HashSet<_> = looks.iter().map(|look| (look.features().cut, look.features().beard, look.features().hair)).collect();
        assert!(kinds.len() > 20, "only {} kinds", kinds.len());
        let look = looks[7];
        // (what they carry or wear changes nothing about them)
        assert_eq!(look.features(), Look { tool: tool::SACK, body: 0x123456, blood: 2, ..look }.features());
    }
}
