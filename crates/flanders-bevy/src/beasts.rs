//! The animals: how they are made (`shape.rs`, `kinds.rs`), how they move (`gait.rs`), and how they are drawn. All of
//! them, the horses under riders too, are sculpted when the game starts, so nothing of them is in the asset pack.
//!
//! Close by an animal is one skin over all its bones. Far away it is a few stiff pieces of the same shape.

mod gait;
mod kinds;
mod shape;

use std::sync::{LazyLock, Mutex, OnceLock};

use bevy::{
    asset::RenderAssetUsages,
    camera::{primitives::Aabb, visibility::NoAutoAabb},
    light::NotShadowCaster,
    mesh::{
        Indices, PrimitiveTopology, VertexAttributeValues,
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    },
    prelude::*,
};

pub(crate) use gait::{Moment, Mood, afar, stride};
pub(crate) use kinds::{Bones, Kind};

use crate::figure::Geo;
use gait::Walker;
use kinds::{CHEST, HEAD, KINDS as ALL, LEGS, Made, NECK, RUMP, TAIL, TIP, TRUNK};
use shape::Skin;

/// The animals that have been sculpted.
static MADE: [OnceLock<Made>; ALL.len()] = [const { OnceLock::new() }; ALL.len()];

/// The bones of every kind.
static BONES: LazyLock<[Bones; ALL.len()]> = LazyLock::new(|| ALL.map(kinds::bones));

pub(crate) fn bones(kind: Kind) -> &'static Bones {
    &BONES[kind as usize]
}

/// This animal; it is sculpted now if it has not been yet.
fn made(kind: Kind) -> &'static Made {
    MADE[kind as usize].get_or_init(|| kinds::made(kind))
}

/// How the back of a ridden horse moves (`figure.rs`): `phase` is how far it is in its stride, in radians.
pub(crate) fn horse_back(speed: f32, phase: f32) -> Transform {
    gait::back(Kind::Horse, bones(Kind::Horse), speed / HORSE_SIZE, phase / std::f32::consts::TAU)
}

/// How the legs of such a horse stand far away.
pub(crate) fn horse_legs(speed: f32, phase: f32) -> [Transform; 4] {
    let bones = bones(Kind::Horse);
    let now = Moment { at: Vec3::ZERO, yaw: 0.0, speed, size: HORSE_SIZE, mood: Mood::Calm, seed: 0.0, ridden: Some(0.0) };
    let (.., legs) = afar(Kind::Horse, bones, &now, phase / std::f32::consts::TAU, 0.0);
    std::array::from_fn(|k| Transform::from_translation(bones.leg(k).at[0]).with_rotation(legs[k]))
}

/// How large riders' horses are for their kind.
pub(crate) const HORSE_SIZE: f32 = 1.08;

/// What lies on a horse is made in these units, in which a rider's horse is this large.
const HARNESS: f32 = HORSE_SIZE / 1.05;

/// Where the foot of the head and the mouth of a horse are, for its bridle.
pub(crate) fn horse_head() -> (Vec3, Vec3) {
    let bones = bones(Kind::Horse);
    (bones.joints[HEAD] * HARNESS, bones.mouth * HARNESS)
}

/// The outside of a horse so far (`z`) before its middle: where a line comes out that leaves the middle of its body at
/// this angle from straight up.
pub(crate) fn horse_side(z: f32, angle: f32) -> Vec3 {
    const Z: (f32, f32, usize) = (-0.75, 0.05, 28);
    const ROUND: (f32, usize) = (0.125, 17);
    const MIDDLE: f32 = 1.0;
    static SIDES: LazyLock<Vec<[f32; ROUND.1]>> = LazyLock::new(|| {
        let skin = &made(Kind::Horse).skins[0][0];
        let from = |i: usize| Vec3::new(0.0, MIDDLE, Z.0 + Z.1 * i as f32);
        let mut out = vec![[0.0_f32; ROUND.1]; Z.2];
        for face in &skin.faces {
            let [a, b, c] = face.map(|corner| skin.at[corner as usize]);
            let (low, high) = (a.z.min(b.z).min(c.z), a.z.max(b.z).max(c.z));
            for (i, sides) in out.iter_mut().enumerate() {
                let from = from(i);
                if from.z < low || from.z > high {
                    continue;
                }
                for (k, far) in sides.iter_mut().enumerate() {
                    let (sin, cos) = (k as f32 * ROUND.0).sin_cos();
                    let way = Vec3::new(sin, cos, 0.0);
                    let (ab, ac) = (b - a, c - a);
                    let across = way.cross(ac);
                    let much = ab.dot(across);
                    if much.abs() < 1e-9 {
                        continue;
                    }
                    let start = from - a;
                    let u = start.dot(across) / much;
                    let over = start.cross(ab);
                    let v = way.dot(over) / much;
                    if u >= -0.001 && v >= -0.001 && u + v <= 1.002 {
                        *far = far.max(ac.dot(over) / much);
                    }
                }
            }
        }
        out
    });
    let (z, angle_of) = (z / HARNESS, angle.abs());
    let (along, round) = (((z - Z.0) / Z.1).clamp(0.0, (Z.2 - 2) as f32), (angle_of / ROUND.0).min((ROUND.1 - 2) as f32 + 0.999));
    let (i, k) = (along as usize, round as usize);
    let (s, t) = (along - i as f32, round - k as f32);
    let row = |i: usize| SIDES[i][k] + (SIDES[i][k + 1] - SIDES[i][k]) * t;
    let far = row(i) + (row(i + 1) - row(i)) * s;
    Vec3::new(angle.sin() * far, MIDDLE + angle.cos() * far, z) * HARNESS
}

/// How far the steps of a horse go on for each metre, in radians.
pub(crate) fn horse_steps(speed: f32) -> f32 {
    let height = bones(Kind::Horse).height;
    std::f32::consts::TAU / (stride(height, speed / HORSE_SIZE) * HORSE_SIZE)
}

/// An animal in stiff pieces: its trunk, its neck and head about the foot of the neck, and its legs about their tops.
struct Pieces {
    trunk: Geo,
    head: Geo,
    legs: [Geo; 4],
}

/// A horse far away: its body with the neck and the head, and its legs.
pub(crate) fn stiff_horse() -> (Geo, [Geo; 4]) {
    let Pieces { trunk, head, legs } = pieces(Kind::Horse, 0);
    (trunk.with(head.moved(bones(Kind::Horse).joints[NECK])), legs)
}

fn pieces(kind: Kind, coat: usize) -> Pieces {
    let made = made(kind);
    let bones = &made.bones;
    let Some(skin) = made.skins[coat].last() else { unreachable!("every animal has a plain skin") };
    // which piece a joint belongs to
    let piece = |joint: u16| match joint as usize {
        TRUNK | CHEST | RUMP | TAIL | TIP => 0,
        joint if joint >= LEGS && !(kind == Kind::Chicken && joint < LEGS + 8) => 2 + (joint - LEGS) / 4,
        joint if joint >= LEGS => 0,
        _ => 1,
    };
    let part = |which: usize, about: Vec3| {
        let much = |corner: u32| -> f32 {
            let i = corner as usize;
            (0..4).filter(|&k| piece(skin.joints[i][k]) == which).map(|k| skin.weights[i][k]).sum()
        };
        // (the pieces lie over each other a little, so that no gap opens where they meet)
        let faces = skin.faces.iter().filter(|face| face.iter().map(|&corner| much(corner)).sum::<f32>() > 0.75);
        geo(skin, &skin.at, &skin.out, faces).moved(-about)
    };
    Pieces {
        trunk: part(0, Vec3::ZERO),
        head: part(1, bones.joints[NECK]),
        legs: std::array::from_fn(|k| part(2 + k, bones.leg(k).at[0])),
    }
}

/// These faces of a skin whose corners are here.
fn geo<'a>(skin: &Skin, at: &[Vec3], out: &[Vec3], faces: impl Iterator<Item = &'a [u32; 3]>) -> Geo {
    let mut new = vec![u32::MAX; at.len()];
    let (mut positions, mut normals, mut colours, mut indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for corner in faces.flatten() {
        let i = *corner as usize;
        if new[i] == u32::MAX {
            new[i] = positions.len() as u32;
            positions.push(at[i].to_array());
            normals.push(out[i].to_array());
            colours.push(skin.colour[i].extend(1.0).to_array());
        }
        indices.push(new[i]);
    }
    let uvs = positions.iter().map(|&[x, y, _]| [x, y]).collect();
    Geo::from_parts(positions, normals, uvs, colours, indices)
}

/// An animal in one piece that hangs limp, or with its legs drawn up.
pub(crate) fn limp(kind: Kind, coat: usize, drawn_up: bool, googly: bool) -> Geo {
    let made = made(kind);
    let bones = &made.bones;
    let skin = &made.skins[coat][1];
    let joints = gait::limp(kind, bones, drawn_up);
    let (mut at, mut out) = (Vec::with_capacity(skin.at.len()), Vec::with_capacity(skin.at.len()));
    for i in 0..skin.at.len() {
        let (mut place, mut way) = (Vec3::ZERO, Vec3::ZERO);
        for k in 0..4 {
            let (joint, weight) = (skin.joints[i][k] as usize, skin.weights[i][k]);
            place += joints[joint].transform_point(skin.at[i] - bones.joints[joint]) * weight;
            way += joints[joint].rotation * skin.out[i] * weight;
        }
        at.push(place);
        out.push(way.normalize_or(Vec3::Y));
    }
    let whole = geo(skin, &at, &out, skin.faces.iter());
    if !googly {
        return whole;
    }
    let head = joints[HEAD];
    whole.with(googly_eyes(kind).turned(head.rotation).moved(head.translation))
}

/// Two eyes too large for this animal, one larger than the other, each looking its own way; about its head joint.
fn googly_eyes(kind: Kind) -> Geo {
    let (at, r) = made(kind).eye;
    let at = at - bones(kind).joints[HEAD];
    let eye = |side: f32| {
        let size = r * if side < 0.0 { 1.75 } else { 2.25 };
        let ball = Vec3::new(side * (at.x + size * 0.12), at.y + side * size * 0.32, at.z + size * 0.33);
        let pupil = ball + Vec3::new(side * 0.52, -side * 0.41, 0.64) * size;
        let glint = pupil + Vec3::new(0.09, 0.13, 0.31) * size;
        let part = |wide: [f32; 3], hex: u32, at: Vec3| Geo::ellipsoid(Vec3::from(wide) * size, hex, at, 0.0, 1);
        part([0.92, 1.0, 0.83], 0xfff8e8, ball)
            .with(part([0.46, 0.46, 0.34], 0x151318, pupil))
            .with(part([0.14, 0.15, 0.09], 0xffffff, glint))
    };
    eye(-1.0).with(eye(1.0))
}

/// The meshes of one kind before they go to the graphics card.
struct Shapes {
    kind: Kind,
    skins: Vec<[Mesh; 2]>,
    afar: Vec<(Mesh, Mesh, [Mesh; 4])>,
    googly: [Mesh; 2],
}

/// Those that wait for that.
static READY: Mutex<Vec<Shapes>> = Mutex::new(Vec::new());

impl Shapes {
    fn new(kind: Kind) -> Self {
        let made = made(kind);
        let bones = &made.bones;
        let eyes = googly_eyes(kind);
        Self {
            kind,
            skins: made.skins.iter().map(|coat| [0, 1].map(|level| skinned(&coat[level]))).collect(),
            afar: (0..made.skins.len())
                .map(|coat| {
                    let Pieces { trunk, head, legs } = pieces(kind, coat);
                    (trunk.quick_mesh(), head.quick_mesh(), legs.map(Geo::quick_mesh))
                })
                .collect(),
            googly: [Vec3::ZERO, bones.joints[HEAD] - bones.joints[NECK]].map(|by| eyes.clone().moved(by).quick_mesh()),
        }
    }
}

/// The meshes of one kind.
pub(crate) struct Model {
    kind: Kind,
    /// By coat: close by, and a little further off.
    skins: Vec<[Handle<Mesh>; 2]>,
    at_rest: Handle<SkinnedMeshInverseBindposes>,
    bounds: Aabb,
    /// By coat, far away.
    pub afar: Vec<Afar>,
    /// Googly eyes about its head, and about the foot of its neck.
    pub googly: [Handle<Mesh>; 2],
}

pub(crate) struct Afar {
    pub trunk: Handle<Mesh>,
    pub head: Handle<Mesh>,
    pub legs: [Handle<Mesh>; 4],
}

/// The models of the animals that are ready.
#[derive(Resource, Default)]
pub(crate) struct Beasts {
    models: [Option<Model>; ALL.len()],
}

impl Beasts {
    pub(crate) fn get(&self, kind: Kind) -> Option<&Model> {
        self.models[kind as usize].as_ref()
    }
}

impl Model {
    fn new(shapes: Shapes, meshes: &mut Assets<Mesh>, poses: &mut Assets<SkinnedMeshInverseBindposes>) -> Self {
        let made = made(shapes.kind);
        // (it may rear, stretch or fall over)
        let far = made.skins[0][0].at.iter().map(|at| at.length()).fold(0.0, f32::max) * 1.15;
        let at_rest = made.bones.joints.map(|joint| Mat4::from_translation(-joint)).to_vec();
        Self {
            kind: shapes.kind,
            skins: shapes.skins.into_iter().map(|levels| levels.map(|mesh| meshes.add(mesh))).collect(),
            at_rest: poses.add(SkinnedMeshInverseBindposes::from(at_rest)),
            bounds: Aabb::from_min_max(Vec3::new(-far, -0.3, -far), Vec3::splat(far)),
            afar: shapes
                .afar
                .into_iter()
                .map(|(trunk, head, legs)| Afar {
                    trunk: meshes.add(trunk),
                    head: meshes.add(head),
                    // (a chicken has two of them)
                    legs: legs.map(|leg| if leg.count_vertices() > 0 { meshes.add(leg) } else { Handle::default() }),
                })
                .collect(),
            googly: shapes.googly.map(|eyes| meshes.add(eyes)),
        }
    }

    /// An animal with all its bones, on this entity, which stands where the animal does. It had this body `before`.
    pub(crate) fn spawn(
        &self,
        commands: &mut Commands,
        parent: Entity,
        (coat, level): (usize, usize),
        material: &Handle<StandardMaterial>,
        googly: bool,
        before: Option<Beast>,
    ) -> Beast {
        let bones = bones(self.kind);
        let root = commands.spawn((Transform::default(), Visibility::Inherited)).id();
        commands.entity(parent).add_child(root);
        let joints: Vec<Entity> = bones
            .joints
            .iter()
            .map(|&at| commands.spawn((Joint, Transform::from_translation(at), Visibility::Inherited)).id())
            .collect();
        commands.entity(root).add_children(&joints);
        let skin = commands
            .spawn((
                Mesh3d(self.skins[coat][level].clone()),
                MeshMaterial3d(material.clone()),
                SkinnedMesh { inverse_bindposes: self.at_rest.clone(), joints: joints.clone() },
                self.bounds,
                NoAutoAabb,
                Transform::default(),
            ))
            .id();
        commands.entity(root).add_child(skin);
        if googly {
            let eyes = (Mesh3d(self.googly[0].clone()), MeshMaterial3d(material.clone()), NotShadowCaster);
            let eyes = commands.spawn(eyes).id();
            commands.entity(joints[HEAD]).add_child(eyes);
        }
        // (it goes on with the step that it was taking)
        let walker = before.map(|beast| beast.walker).unwrap_or_default();
        Beast { root, skin, level, kind: self.kind, joints, walker, waits: 0.0 }
    }
}

fn skinned(skin: &Skin) -> Mesh {
    // (the same kinds of values as people have, so that the graphics card draws both the same way)
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, skin.at.iter().map(Vec3::to_array).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, skin.out.iter().map(Vec3::to_array).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, skin.at.iter().map(|at| [at.z, at.y]).collect::<Vec<_>>())
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_COLOR,
            skin.colour.iter().map(|colour| colour.extend(1.0).to_array()).collect::<Vec<_>>(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(skin.joints.clone()))
        .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, skin.weights.clone())
        .with_inserted_indices(Indices::U32(skin.faces.as_flattened().to_vec()))
}

/// A bone of an animal.
#[derive(Component)]
pub(crate) struct Joint;

/// An animal that is drawn with all its bones.
pub(crate) struct Beast {
    pub root: Entity,
    /// What is drawn.
    pub skin: Entity,
    pub level: usize,
    kind: Kind,
    joints: Vec<Entity>,
    walker: Walker,
    /// How long it has been since its bones moved.
    waits: f32,
}

impl Beast {
    /// It moves on. One that `rests` (it is far away or out of sight) does so less often.
    pub(crate) fn go(
        &mut self,
        now: Moment,
        dt: f32,
        rests: bool,
        ground: &dyn Fn(Vec2) -> Option<f32>,
        mut set: impl FnMut(Entity, Transform),
    ) {
        self.waits += dt;
        if rests || self.waits <= 0.0 {
            return;
        }
        let all = self.walker.go(self.kind, bones(self.kind), now, std::mem::take(&mut self.waits).min(0.25), ground);
        for (&joint, place) in self.joints.iter().zip(all) {
            set(joint, place);
        }
    }
}

pub(crate) struct BeastsPlugin;

impl Plugin for BeastsPlugin {
    fn build(&self, app: &mut App) {
        // They are sculpted beside everything else that has to start, the horse first, which people need.
        let threads = std::thread::available_parallelism().map_or(2, |count| count.get() / 2).clamp(1, 6);
        for first in 0..threads {
            std::thread::spawn(move || {
                for kind in ALL.into_iter().rev().skip(first).step_by(threads) {
                    let shapes = Shapes::new(kind);
                    if let Ok(mut ready) = READY.lock() {
                        ready.push(shapes);
                    }
                }
            });
        }
        app.init_resource::<Beasts>().add_systems(PreUpdate, bring);
    }
}

/// Hands the animals that are ready to the graphics card, one a frame.
fn bring(
    mut beasts: ResMut<Beasts>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut poses: ResMut<Assets<SkinnedMeshInverseBindposes>>,
) {
    if let Some(shapes) = READY.try_lock().ok().and_then(|mut ready| ready.pop()) {
        let kind = shapes.kind;
        beasts.models[kind as usize] = Some(Model::new(shapes, &mut meshes, &mut poses));
    }
}

#[cfg(test)]
mod tests {
    use super::{
        kinds::{JOINTS, NAPE},
        *,
    };

    const DT: f32 = 1.0 / 60.0;

    fn moment(kind: Kind, z: f32, speed: f32) -> Moment {
        let _ = kind;
        Moment { at: Vec3::new(0.0, 0.0, z), yaw: 0.0, speed, size: 1.0, mood: Mood::Calm, seed: 3.0, ridden: None }
    }

    /// The speed at which animals of any size move alike.
    fn alike(kind: Kind, quick: f32) -> f32 {
        (quick * 9.81 * bones(kind).height).sqrt()
    }

    /// Where the sole under the toe of this leg is, on the map.
    fn sole(kind: Kind, joints: &[Transform; JOINTS], now: &Moment, k: usize) -> Vec3 {
        let bones = bones(kind);
        let leg = bones.leg(k);
        let toe = leg.at[4] + Vec3::Z * 0.035 * bones.height;
        now.at + Quat::from_rotation_y(now.yaw) * joints[LEGS + k * 4 + 3].transform_point(toe - leg.at[3]) * now.size
    }

    fn feet(kind: Kind) -> std::ops::Range<usize> {
        if kind == Kind::Chicken { 2..4 } else { 0..4 }
    }

    #[test]
    fn a_foot_that_stands_does_not_slide() {
        for kind in ALL {
            // (a rabbit's hind feet are far under its belly when it runs)
            let gaits: &[f32] = if kind == Kind::Rabbit { &[0.2] } else { &[0.2, 1.4, 6.0] };
            for &quick in gaits {
                let speed = alike(kind, quick);
                let mut walker = Walker::default();
                let mut stood = [None; 4];
                for i in 0..360 {
                    let now = moment(kind, i as f32 * DT * speed, speed);
                    let joints = walker.go(kind, bones(kind), now, DT, &|_| Some(0.0));
                    for k in feet(kind) {
                        let at = sole(kind, &joints, &now, k);
                        let (here, before) = (walker.stands_at(k), stood[k]);
                        if let (Some(place), Some((was, first))) = (here, before)
                            && place == was
                            && i > 90
                        {
                            let far = at.distance(first);
                            assert!(far < 0.004, "{kind:?} at {speed:.1} m/s: foot {k} slides {far:.3} m");
                        }
                        stood[k] = match (here, before) {
                            (Some(place), Some((was, first))) if place == was => Some((was, first)),
                            (Some(place), _) => Some((place, at)),
                            (None, _) => None,
                        };
                    }
                }
            }
        }
    }

    #[test]
    fn animals_walk_with_two_or_three_feet_down_and_gallop_with_none_now_and_then() {
        for kind in ALL.into_iter().filter(|kind| !matches!(kind, Kind::Chicken | Kind::Rabbit)) {
            let down = |quick: f32| -> Vec<usize> {
                let speed = alike(kind, quick);
                let mut walker = Walker::default();
                (0..360)
                    .map(|i| {
                        walker.go(kind, bones(kind), moment(kind, i as f32 * DT * speed, speed), DT, &|_| Some(0.0));
                        (0..4).filter(|&k| walker.stands_at(k).is_some()).count()
                    })
                    .skip(120)
                    .collect()
            };
            let walk = down(0.15);
            assert!(walk.iter().all(|&feet| feet >= 2) && walk.contains(&3), "{kind:?} walks: {walk:?}");
            let gallop = down(7.0);
            assert!(gallop.contains(&0) && gallop.iter().all(|&feet| feet <= 2), "{kind:?} gallops: {gallop:?}");
        }
    }

    #[test]
    fn steps_are_as_long_and_as_quick_as_those_of_real_animals() {
        // (metres a second, and the metres and strides a second that people have measured, about)
        for (kind, speed, long, often) in [
            (Kind::Horse, 1.6, 1.2..1.9, 0.8..1.3),
            (Kind::Horse, 3.6, 2.0..2.8, 1.2..1.8),
            (Kind::Horse, 12.0, 4.6..6.6, 1.8..2.6),
            (Kind::Cow, 1.0, 0.8..1.6, 0.6..1.2),
            (Kind::Dog, 1.0, 0.5..0.95, 1.1..2.0),
            (Kind::Cat, 0.7, 0.25..0.55, 1.4..2.6),
            (Kind::Deer, 10.0, 4.0..6.0, 1.7..2.6),
        ] {
            let stride = stride(bones(kind).height, speed);
            assert!(long.contains(&stride) && often.contains(&(speed / stride)), "{kind:?} at {speed} m/s: {stride:.2} m");
        }
    }

    #[test]
    fn a_grazing_animal_has_its_mouth_at_the_grass() {
        for kind in [Kind::Deer, Kind::Boar, Kind::Rabbit, Kind::Sheep, Kind::Cow, Kind::Pig, Kind::Horse] {
            let (mut walker, bones) = (Walker::default(), bones(kind));
            let mut lowest = f32::MAX;
            for _ in 0..900 {
                let now = Moment { mood: Mood::Grazes, ..moment(kind, 0.0, 0.0) };
                let joints = walker.go(kind, bones, now, DT, &|_| Some(0.0));
                let mouth = joints[HEAD].transform_point(bones.mouth - bones.joints[HEAD]).y;
                assert!(mouth > -0.06 * bones.height, "{kind:?} has its mouth in the ground: {mouth}");
                lowest = lowest.min(mouth);
            }
            assert!(lowest < 0.10 * bones.height, "{kind:?} does not reach the grass: {lowest}");
        }
    }

    #[test]
    fn a_dog_and_a_cat_sit_with_their_rump_down_and_their_feet_on_the_ground() {
        for kind in [Kind::Dog, Kind::Cat] {
            let (mut walker, bones) = (Walker::default(), bones(kind));
            let now = Moment { mood: Mood::Sits(1.0), ..moment(kind, 0.0, 0.0) };
            let mut joints = [Transform::IDENTITY; JOINTS];
            for _ in 0..240 {
                joints = walker.go(kind, bones, now, DT, &|_| Some(0.0));
            }
            assert!(joints[RUMP].translation.y < bones.joints[RUMP].y * 0.62, "{kind:?}: {}", joints[RUMP].translation);
            assert!(joints[HEAD].translation.y > bones.joints[HEAD].y, "{kind:?} holds its head up");
            for k in 0..4 {
                assert!(sole(kind, &joints, &now, k).y.abs() < 0.012, "{kind:?}: foot {k}");
            }
        }
    }

    #[test]
    fn a_ridden_horse_carries_its_rider_and_its_feet_stay_on_the_ground() {
        let kind = Kind::Horse;
        for speed in [1.6, 4.0, 11.0] {
            let mut walker = Walker::default();
            let mut phase = 0.0;
            let mut stood = [None; 4];
            for i in 0..400 {
                phase += horse_steps(speed) * speed * DT;
                let strides = phase / std::f32::consts::TAU;
                let at = Vec3::Z * (i as f32 * DT * speed);
                let now = Moment { at, size: HORSE_SIZE, ridden: Some(strides), ..moment(kind, 0.0, speed) };
                let joints = walker.go(kind, bones(kind), now, DT, &|_| Some(0.0));
                if i < 150 {
                    continue;
                }
                // the back is where the rider thinks that it is
                let seat = Vec3::new(0.0, 1.45, 0.0);
                let back = joints[TRUNK].transform_point(seat - bones(kind).joints[TRUNK]);
                let thinks = horse_back(speed, phase).transform_point(seat);
                assert!(back.distance(thinks) < 0.012, "at {speed} m/s: {back} {thinks}");
                for k in 0..4 {
                    let at = sole(kind, &joints, &now, k);
                    stood[k] = match (walker.stands_at(k), stood[k]) {
                        (Some(place), Some((was, first))) if place == was => {
                            let far = at.distance(first);
                            assert!(far < 0.02, "at {speed} m/s: foot {k} slides {far:.3} m");
                            Some((was, first))
                        }
                        (Some(place), _) => Some((place, at)),
                        (None, _) => None,
                    };
                }
            }
        }
    }

    #[test]
    fn the_back_of_a_horse_is_where_its_cloths_lie() {
        for i in -11..=10 {
            let z = i as f32 * 0.05;
            let top = horse_side(z, 0.0);
            assert!((1.40..1.62).contains(&top.y) && top.x == 0.0 && (top.z - z).abs() < 0.001, "{top}");
            for side in [-1.0, 1.0] {
                let beside = horse_side(z, side * 1.5);
                assert!((0.24..0.38).contains(&(beside.x * side)), "{beside}");
            }
        }
    }

    #[test]
    fn who_is_far_away_stands_on_the_ground_too() {
        for kind in ALL {
            let bones = bones(kind);
            let still = moment(kind, 0.0, 0.0);
            let (place, _, legs) = afar(kind, bones, &still, 0.3, 0.0);
            for k in feet(kind) {
                let leg = bones.leg(k);
                let foot = place.transform_point(leg.at[0] + legs[k] * (leg.at[4] - leg.at[0]));
                assert!(foot.y.abs() < 0.04 * bones.height, "{kind:?}: foot {k} at {foot}");
            }
            let Pieces { trunk, head, legs } = pieces(kind, 0);
            let (low, _) = legs[2].bounds();
            assert!((low.y + bones.leg(2).at[0].y).abs() < 0.03, "{kind:?}: the leg ends at {low}");
            assert!(trunk.bounds().1.y > 0.5 * bones.height && head.bounds().1.z > 0.0);
        }
    }

    #[test]
    fn an_animal_is_a_closed_skin_with_bones_in_it() {
        for kind in ALL {
            let made = made(kind);
            for (coat, levels) in made.skins.iter().enumerate() {
                let counts: Vec<usize> = levels.iter().map(|skin| skin.faces.len()).collect();
                assert!(counts[0] < 7000 && counts[1] < 2200 && counts[2] < 800, "{kind:?} {coat}: {counts:?}");
                for skin in levels {
                    let (low, high) =
                        skin.at.iter().fold((Vec3::MAX, Vec3::MIN), |(low, high), at| (low.min(*at), high.max(*at)));
                    assert!(low.y > -0.02 && low.y < 0.02, "{kind:?} stands at {}", low.y);
                    assert!(high.x < 0.75 && low.x > -0.75, "{kind:?} is as wide as {low} {high}");
                    for (joints, weights) in skin.joints.iter().zip(&skin.weights) {
                        assert!((weights.iter().sum::<f32>() - 1.0).abs() < 0.01);
                        assert!(joints.iter().all(|&joint| usize::from(joint) < JOINTS));
                    }
                    assert!(skin.at.iter().chain(&skin.out).chain(&skin.colour).all(|value| value.is_finite()));
                }
            }
        }
    }

    #[test]
    fn a_dead_animal_lies_on_the_ground() {
        for kind in ALL {
            let mut walker = Walker::default();
            let now = Moment { mood: Mood::Dead(5.0, 1.0), ..moment(kind, 0.0, 0.0) };
            let joints = walker.go(kind, bones(kind), now, DT, &|_| Some(0.0));
            let (trunk, height) = (joints[TRUNK].translation, bones(kind).height);
            assert!(trunk.y > 0.0 && trunk.y < 0.45 * height.max(0.25), "{kind:?} lies at {trunk}");
            assert!(joints[NAPE].translation.y < 0.6 * height.max(0.25), "{kind:?}: {}", joints[NAPE].translation);
        }
    }
}
