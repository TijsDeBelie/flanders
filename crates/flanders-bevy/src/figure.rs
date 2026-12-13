//! Articulated people, as the browser's `Crowd` (render/crowd.ts): a figure is a root entity with
//! a joint hierarchy under it (pelvis and thighs, shins; torso, head and hat; upper arms,
//! forearms and the tool in the right hand). Every frame the caller hands the plugin a list of
//! [`Draw`]s; each is shown by one pooled figure, whose joints are turned by the same gait and
//! poses as the browser's, so feet never slide and fast walkers take longer strides. Bevy
//! batches the parts that share a mesh and a colour into one draw.

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

/// The storybook proportions of the browser's figures: a big head on a slightly rounder body.
const HEAD_SCALE: f32 = 1.38;
const HEAD_LIFT: f32 = 0.035;
const TORSO_ROUND: f32 = 1.12;
const WOOD: u32 = 0x6b4a2e;
const IRON: u32 = 0xaab0b8;
const DARK: u32 = 0x3a3a40;

pub(crate) mod hat {
    pub const STRAW: u8 = 0;
    pub const HOOD: u8 = 1;
    pub const CAP: u8 = 2;
    pub const HELM: u8 = 3;
    pub const KETTLE: u8 = 4;
    pub const COIF: u8 = 6;
    pub const BANDIT: u8 = 7;
}

pub(crate) mod tool {
    pub const AXE: u8 = 1;
    pub const PICK: u8 = 2;
    pub const HAMMER: u8 = 3;
    pub const FORK: u8 = 4;
    pub const STAFF: u8 = 8;
    pub const BUCKET: u8 = 10;
    pub const HOE: u8 = 12;
    pub const BOW: u8 = 6;
}

const TOOL_ROT: [f32; 13] = [
    0.0, -0.2, -0.2, -0.3, -0.1, -0.15, 0.0, -0.9, -0.1, -0.2, 0.0, -0.3, 0.0,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Pose {
    #[default]
    Idle,
    Walk,
    Work,
    Fight,
}

/// One person to show this frame, in scene coordinates.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Draw {
    pub at: Vec3,
    pub yaw: f32,
    pub pose: Pose,
    /// Walking: the gait angle (advances with the distance walked); otherwise a clock in seconds.
    pub phase: f32,
    pub speed: f32,
    pub look: Look,
    pub scale: f32,
    /// 0..1 of a swing still to come (a bucket thrown), or none.
    pub swing: Option<f32>,
}

/// What a person wears and carries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Look {
    pub body: u32,
    pub legs: u32,
    pub skin: u32,
    pub hat: Option<u8>,
    /// 0 for empty hands.
    pub tool: u8,
    pub dress: bool,
}

/// The people to draw this frame, filled by whoever moves them (see villagers.rs).
#[derive(Resource, Default)]
pub(crate) struct Crowd {
    pub people: Vec<Draw>,
}

pub(crate) struct FigurePlugin;

impl Plugin for FigurePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Crowd>()
            .add_systems(Startup, prepare)
            .add_systems(PostUpdate, pose.before(TransformSystems::Propagate));
    }
}

#[derive(Resource)]
struct Parts {
    torso: Handle<Mesh>,
    head: Handle<Mesh>,
    thigh: Handle<Mesh>,
    shin: Handle<Mesh>,
    upper_arm: Handle<Mesh>,
    fore: Handle<Mesh>,
    dress: Handle<Mesh>,
    hats: Vec<Handle<Mesh>>,
    tools: Vec<Handle<Mesh>>,
    plain: Handle<StandardMaterial>,
    tinted: HashMap<u32, Handle<StandardMaterial>>,
}

impl Parts {
    fn tint(
        &mut self,
        materials: &mut Assets<StandardMaterial>,
        hex: u32,
    ) -> Handle<StandardMaterial> {
        self.tinted
            .entry(hex)
            .or_insert_with(|| materials.add(cloth(hex)))
            .clone()
    }
}

fn cloth(hex: u32) -> StandardMaterial {
    StandardMaterial {
        base_color: rgb(hex),
        perceptual_roughness: 0.85,
        metallic: 0.05,
        reflectance: 0.3,
        ..default()
    }
}

fn rgb(hex: u32) -> Color {
    Color::srgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// The entities of one pooled figure.
#[derive(Component)]
struct Figure {
    look: Option<Look>,
    pelvis: Entity,
    torso: Entity,
    head: Entity,
    hat: Entity,
    dress: Entity,
    thigh: [Entity; 2],
    shin: [Entity; 2],
    arm: [Entity; 2],
    fore: [Entity; 2],
    tool: Entity,
}

fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let head_frame = |g: Geo| g.scaled(Vec3::splat(HEAD_SCALE)).moved(Vec3::Y * HEAD_LIFT);
    let hats = hats()
        .into_iter()
        .map(|g| meshes.add(head_frame(g).mesh()))
        .collect();
    let tools = tools().into_iter().map(|g| meshes.add(g.mesh())).collect();
    commands.insert_resource(Parts {
        torso: meshes.add(torso().mesh()),
        head: meshes.add(head().mesh()),
        thigh: meshes.add(Geo::boxed(Vec3::new(0.17, 0.4, 0.19), 0xffffff, Vec3::Y * -0.2).mesh()),
        shin: meshes.add(
            Geo::boxed(Vec3::new(0.15, 0.38, 0.17), 0xffffff, Vec3::Y * -0.19)
                .with(Geo::boxed(
                    Vec3::new(0.14, 0.09, 0.27),
                    0x2a2018,
                    Vec3::new(0.0, -0.36, 0.05),
                ))
                .mesh(),
        ),
        upper_arm: meshes
            .add(Geo::boxed(Vec3::new(0.12, 0.29, 0.13), 0xffffff, Vec3::Y * -0.145).mesh()),
        fore: meshes.add(
            Geo::boxed(Vec3::new(0.105, 0.28, 0.115), 0xffffff, Vec3::Y * -0.14)
                .with(Geo::sphere(0.06, 6, 5, 0xffffff).moved(Vec3::Y * -0.3))
                .mesh(),
        ),
        dress: meshes.add(dress().mesh()),
        hats,
        tools,
        plain: materials.add(cloth(0xffffff)),
        tinted: HashMap::new(),
    });
}

// ---- the joints -------------------------------------------------------------------------------

/// A joint `(x, y, z)` from its parent, turned by these angles in the browser's 'YXZ' order.
fn joint(x: f32, y: f32, z: f32, rx: f32, ry: f32, rz: f32) -> Transform {
    Transform::from_xyz(x, y, z).with_rotation(Quat::from_euler(EulerRot::YXZ, ry, rx, rz))
}

fn positive(v: f32) -> f32 {
    v.max(0.0)
}

/// The local transforms of every joint of a figure in this pose, as crowd.ts `add`.
#[derive(Debug, PartialEq)]
struct Rig {
    root: Transform,
    pelvis: Transform,
    torso: Transform,
    head: Transform,
    thigh: [Transform; 2],
    shin: [Transform; 2],
    arm: [Transform; 2],
    fore: [Transform; 2],
    tool: Transform,
}

fn rig(d: &Draw) -> Rig {
    let (phase, speed) = (d.phase, d.speed);
    let walk = d.pose == Pose::Walk;
    let fast = (speed / 4.0).clamp(0.0, 1.3);
    let stride = if walk {
        (0.26 + 0.17 * speed).clamp(0.3, 1.0)
    } else {
        0.0
    };
    let s = if walk { phase.sin() } else { 0.0 };
    let bob = if walk {
        phase.sin().abs() * (0.02 + 0.014 * speed.clamp(0.0, 5.0))
    } else {
        0.0
    };
    let lean = if walk { 0.03 + 0.13 * fast } else { 0.0 }
        + if d.pose == Pose::Fight { 0.1 } else { 0.0 }
        + if d.pose == Pose::Work {
            0.14 + 0.07 * (phase * 6.0).sin()
        } else {
            0.0
        };
    let twist = if walk { 0.12 * s * (0.6 + fast) } else { 0.0 };
    let idle = if d.pose == Pose::Idle {
        (phase * 1.5).sin()
    } else {
        0.0
    };

    let root = Transform::from_translation(d.at)
        .with_rotation(Quat::from_rotation_y(d.yaw))
        .with_scale(Vec3::splat(d.scale));
    let hip = 0.8;
    let pelvis = joint(0.0, hip + bob, 0.0, 0.0, 0.0, -twist * 0.6);
    let torso = joint(0.0, hip + bob + idle * 0.012, 0.0, lean, twist, 0.0);
    let head = joint(
        0.0,
        0.62,
        0.0,
        if d.pose == Pose::Fight {
            -0.08
        } else {
            -lean * 0.5
        },
        if d.pose == Pose::Idle {
            0.45 * (phase * 0.5).sin()
        } else {
            -twist * 0.8
        },
        0.0,
    );

    // legs: the thigh swings at the hip, the shin folds at the knee
    let knee = (0.45 + 0.22 * speed).clamp(0.4, 1.5);
    let (fl, fr, kl, kr) = if walk {
        (
            stride * s,
            -stride * s,
            knee * positive((phase - 0.3).cos()).powf(1.4) + 0.05,
            knee * positive(-(phase - 0.3).cos()).powf(1.4) + 0.05,
        )
    } else if d.pose == Pose::Fight {
        (0.4, -0.28, 0.25, 0.45)
    } else {
        let w = (phase * 0.35).sin() * 0.05;
        (w, -w, 0.04, 0.04 + positive((phase * 0.35).sin()) * 0.06)
    };
    let spread = if d.pose == Pose::Fight { 0.08 } else { 0.0 };
    let thigh = [
        joint(0.11, 0.0, 0.0, -fl, 0.0, spread),
        joint(-0.11, 0.0, 0.0, -fr, 0.0, -spread),
    ];
    let shin = [
        joint(0.0, -0.4, 0.0, kl, 0.0, 0.0),
        joint(0.0, -0.4, 0.0, kr, 0.0, 0.0),
    ];

    // arms swing opposite to the leg on the same side; elbows flex
    let t = d.look.tool;
    let mut ur = stride * 0.85 * s;
    let mut ul = -stride * 0.85 * s;
    let mut er = -(0.2 + 0.1 * speed + 0.3 * positive(ur));
    let mut el = -(0.2 + 0.1 * speed + 0.3 * positive(ul));
    match d.pose {
        Pose::Idle => {
            ur = 0.04 * idle;
            ul = -0.04 * idle;
            er = -0.12;
            el = -0.12;
        }
        Pose::Work => {
            let sw = (phase * 6.0).sin();
            ur = 0.9 + 0.7 * sw;
            er = -(0.5 + 0.9 * positive((phase * 6.0 + 1.0).sin()));
            ul = 0.5;
            el = -0.6;
        }
        Pose::Fight => {
            let sw = d.swing.unwrap_or(0.0);
            if sw > 0.0 {
                let k = ((1.0 - sw) * std::f32::consts::FRAC_PI_2).sin();
                ur = 2.4 - 2.3 * k;
                er = -0.9 * (1.0 - k);
            } else {
                ur = 1.0 + 0.1 * (phase * 4.0).sin();
                er = -0.9;
            }
            ul = 0.8;
            el = -0.8;
        }
        Pose::Walk => {}
    }
    if (t == tool::FORK || t == tool::STAFF) && d.pose != Pose::Fight {
        ur = 0.25;
        er = -0.9;
    }
    if t == tool::BOW {
        ur = 1.45;
        ul = 1.45;
        er = -0.1;
        el = -0.1;
    }
    if t == tool::BUCKET && d.pose != Pose::Fight {
        ur = 0.75;
        er = -0.85;
        ul = 0.35;
        el = -0.5;
    }
    let wrist = if t == tool::HOE {
        ur - er
            + if d.pose == Pose::Work {
                2.3 + 0.26 * (phase * 6.0).sin()
            } else {
                0.28
            }
    } else {
        TOOL_ROT[usize::from(t)]
            + match t {
                tool::AXE => -0.6,
                tool::FORK => -0.9,
                tool::BOW => -1.2,
                _ => 0.0,
            }
    };
    let arm_y = 0.56;
    Rig {
        root,
        pelvis,
        torso,
        head,
        thigh,
        shin,
        arm: [
            joint(0.29, arm_y, 0.0, -ur, 0.0, 0.0),
            joint(-0.29, arm_y, 0.0, -ul, 0.0, 0.0),
        ],
        fore: [
            joint(0.0, -0.29, 0.0, er, 0.0, 0.0),
            joint(0.0, -0.29, 0.0, el, 0.0, 0.0),
        ],
        tool: joint(0.0, -0.3, 0.04, wrist, 0.0, 0.0),
    }
}

// ---- the pool ---------------------------------------------------------------------------------

#[derive(Component)]
struct Joint;

fn spawn_figure(commands: &mut Commands, parts: &Parts) -> Entity {
    let mut part = |mesh: Option<&Handle<Mesh>>, shadow: bool| {
        let mut e = commands.spawn((Joint, Transform::default(), Visibility::Inherited));
        if let Some(mesh) = mesh {
            e.insert((Mesh3d(mesh.clone()), MeshMaterial3d(parts.plain.clone())));
        }
        if !shadow {
            e.insert(NotShadowCaster);
        }
        e.id()
    };
    let pelvis = part(None, true);
    let torso = part(Some(&parts.torso), true);
    let head = part(Some(&parts.head), false);
    let hat = part(Some(&parts.hats[0]), false);
    let dress = part(Some(&parts.dress), true);
    let thigh = [
        part(Some(&parts.thigh), true),
        part(Some(&parts.thigh), true),
    ];
    let shin = [
        part(Some(&parts.shin), false),
        part(Some(&parts.shin), false),
    ];
    let arm = [
        part(Some(&parts.upper_arm), true),
        part(Some(&parts.upper_arm), true),
    ];
    let fore = [
        part(Some(&parts.fore), false),
        part(Some(&parts.fore), false),
    ];
    let tool = part(Some(&parts.tools[0]), false);
    commands.entity(hat).insert(Transform::IDENTITY);
    commands.entity(head).add_child(hat);
    commands.entity(torso).add_children(&[head, arm[0], arm[1]]);
    commands.entity(arm[0]).add_child(fore[0]);
    commands.entity(arm[1]).add_child(fore[1]);
    commands.entity(fore[0]).add_child(tool);
    commands.entity(thigh[0]).add_child(shin[0]);
    commands.entity(thigh[1]).add_child(shin[1]);
    commands.entity(pelvis).add_children(&thigh);
    commands
        .spawn((
            Name::new("Person"),
            Transform::default(),
            Visibility::Hidden,
            Figure {
                look: None,
                pelvis,
                torso,
                head,
                hat,
                dress,
                thigh,
                shin,
                arm,
                fore,
                tool,
            },
        ))
        .add_children(&[pelvis, torso, dress])
        .id()
}

#[allow(clippy::too_many_arguments)]
fn pose(
    mut commands: Commands,
    crowd: Res<Crowd>,
    parts: Option<ResMut<Parts>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut figures: Query<(Entity, &mut Figure)>,
    mut transforms: Query<&mut Transform>,
    mut visibility: Query<&mut Visibility>,
    mut looks: Query<(&mut Mesh3d, &mut MeshMaterial3d<StandardMaterial>)>,
    mut pool: Local<Vec<Entity>>,
) {
    let Some(mut parts) = parts else {
        return;
    };
    // grow the pool (new figures are posed from the next frame on)
    while pool.len() < crowd.people.len() {
        let figure = spawn_figure(&mut commands, &parts);
        pool.push(figure);
    }
    for (index, &entity) in pool.iter().enumerate() {
        let Ok((_, mut figure)) = figures.get_mut(entity) else {
            continue;
        };
        let Some(draw) = crowd.people.get(index) else {
            if let Ok(mut v) = visibility.get_mut(entity) {
                v.set_if_neq(Visibility::Hidden);
            }
            continue;
        };
        if let Ok(mut v) = visibility.get_mut(entity) {
            v.set_if_neq(Visibility::Inherited);
        }
        if figure.look != Some(draw.look) {
            figure.look = Some(draw.look);
            dress_figure(
                &figure,
                &draw.look,
                &mut parts,
                &mut materials,
                &mut looks,
                &mut visibility,
            );
        }
        let rig = rig(draw);
        let mut set = |e: Entity, t: Transform| {
            if let Ok(mut transform) = transforms.get_mut(e) {
                *transform = t;
            }
        };
        set(entity, rig.root);
        set(figure.pelvis, rig.pelvis);
        set(figure.torso, rig.torso);
        set(figure.head, rig.head);
        set(figure.tool, rig.tool);
        for side in 0..2 {
            set(figure.thigh[side], rig.thigh[side]);
            set(figure.shin[side], rig.shin[side]);
            set(figure.arm[side], rig.arm[side]);
            set(figure.fore[side], rig.fore[side]);
        }
    }
}

fn dress_figure(
    figure: &Figure,
    look: &Look,
    parts: &mut Parts,
    materials: &mut Assets<StandardMaterial>,
    meshes: &mut Query<(&mut Mesh3d, &mut MeshMaterial3d<StandardMaterial>)>,
    visibility: &mut Query<&mut Visibility>,
) {
    let body = parts.tint(materials, look.body);
    let legs = parts.tint(materials, look.legs);
    let skin = parts.tint(materials, look.skin);
    let mut paint = |e: Entity, material: &Handle<StandardMaterial>| {
        if let Ok((_, mut m)) = meshes.get_mut(e) {
            m.0 = material.clone();
        }
    };
    paint(figure.torso, &body);
    paint(figure.dress, &body);
    paint(figure.head, &skin);
    for side in 0..2 {
        paint(figure.thigh[side], &legs);
        paint(figure.shin[side], &legs);
        paint(figure.arm[side], &body);
        paint(figure.fore[side], &body);
    }
    let mut show = |e: Entity, on: bool| {
        if let Ok(mut v) = visibility.get_mut(e) {
            v.set_if_neq(if on {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
    };
    show(figure.dress, look.dress);
    show(figure.hat, look.hat.is_some());
    show(figure.tool, look.tool > 0);
    if let Some(h) = look.hat
        && let Ok((mut mesh, _)) = meshes.get_mut(figure.hat)
    {
        mesh.0 = parts.hats[usize::from(h).min(parts.hats.len() - 1)].clone();
    }
    if look.tool > 0
        && let Ok((mut mesh, _)) = meshes.get_mut(figure.tool)
    {
        mesh.0 = parts.tools[usize::from(look.tool - 1).min(parts.tools.len() - 1)].clone();
    }
}

// ---- geometry ---------------------------------------------------------------------------------

/// A small mesh with vertex colours, built from boxes and lathed shapes as the browser builds its
/// parts (the colour of a part multiplies the person's colour).
#[derive(Default, Clone)]
pub(crate) struct Geo {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colours: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

fn linear(hex: u32) -> [f32; 4] {
    rgb(hex).to_linear().to_f32_array()
}

impl Geo {
    /// A box of this size centred at `at`.
    pub(crate) fn boxed(size: Vec3, hex: u32, at: Vec3) -> Self {
        let mut g = Geo::default();
        let h = size * 0.5;
        let c = linear(hex);
        for (normal, u, v) in [
            (Vec3::X, Vec3::Y, Vec3::Z),
            (Vec3::NEG_X, Vec3::Z, Vec3::Y),
            (Vec3::Y, Vec3::Z, Vec3::X),
            (Vec3::NEG_Y, Vec3::X, Vec3::Z),
            (Vec3::Z, Vec3::X, Vec3::Y),
            (Vec3::NEG_Z, Vec3::Y, Vec3::X),
        ] {
            let base = g.positions.len() as u32;
            for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let p = (normal + u * a + v * b) * h + at;
                g.positions.push(p.to_array());
                g.normals.push(normal.to_array());
                g.colours.push(c);
            }
            g.quad(base, base + 1, base + 2, base + 3, normal);
        }
        g
    }

    /// Turns a profile of (radius, height) polylines round the y axis. Each polyline gets its own
    /// smooth normals, so a cylinder's caps keep a sharp edge.
    fn lathe(profiles: &[&[(f32, f32)]], segments: u32, hex: u32) -> Self {
        let mut g = Geo::default();
        let c = linear(hex);
        for profile in profiles {
            let base = g.positions.len() as u32;
            let n = profile.len();
            for s in 0..=segments {
                let a = s as f32 / segments as f32 * std::f32::consts::TAU;
                let (sin, cos) = a.sin_cos();
                for i in 0..n {
                    let (r, y) = profile[i];
                    let prev = profile[i.saturating_sub(1)];
                    let next = profile[(i + 1).min(n - 1)];
                    let (dr, dy) = (next.0 - prev.0, next.1 - prev.1);
                    let along = Vec2::new(dy, -dr).normalize_or(Vec2::Y);
                    g.positions.push([r * sin, y, r * cos]);
                    g.normals
                        .push(Vec3::new(along.x * sin, along.y, along.x * cos).to_array());
                    g.colours.push(c);
                }
            }
            for s in 0..segments {
                for i in 0..n as u32 - 1 {
                    let a = base + s * n as u32 + i;
                    let b = a + n as u32;
                    let outward =
                        Vec3::from(g.normals[a as usize]) + Vec3::from(g.normals[b as usize + 1]);
                    g.quad(a, b, b + 1, a + 1, outward);
                }
            }
        }
        g
    }

    /// A tapered cylinder (radius on top, at the bottom), centred, with caps.
    pub(crate) fn cylinder(top: f32, bottom: f32, height: f32, segments: u32, hex: u32) -> Self {
        let h = height * 0.5;
        Self::lathe(
            &[
                &[(0.0, -h), (bottom, -h)],
                &[(bottom, -h), (top, h)],
                &[(top, h), (0.0, h)],
            ],
            segments,
            hex,
        )
    }

    pub(crate) fn cone(radius: f32, height: f32, segments: u32, hex: u32) -> Self {
        let h = height * 0.5;
        Self::lathe(
            &[&[(0.0, -h), (radius, -h)], &[(radius, -h), (0.0, h)]],
            segments,
            hex,
        )
    }

    /// A sphere, or with `upto` < π only its cap down to that angle from the top.
    pub(crate) fn dome(radius: f32, segments: u32, rings: u32, upto: f32, hex: u32) -> Self {
        let profile: Vec<(f32, f32)> = (0..=rings)
            .rev()
            .map(|k| {
                let a = k as f32 / rings as f32 * upto;
                (radius * a.sin(), radius * a.cos())
            })
            .collect();
        Self::lathe(&[&profile], segments, hex)
    }

    pub(crate) fn sphere(radius: f32, segments: u32, rings: u32, hex: u32) -> Self {
        Self::dome(radius, segments, rings, std::f32::consts::PI, hex)
    }

    /// Two triangles over this quad, wound to face `outward`.
    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32, outward: Vec3) {
        let p = |i: u32| Vec3::from(self.positions[i as usize]);
        let face = (p(b) - p(a)).cross(p(c) - p(a)) + (p(c) - p(a)).cross(p(d) - p(a));
        if face.dot(outward) >= 0.0 {
            self.indices.extend([a, b, c, a, c, d]);
        } else {
            self.indices.extend([a, c, b, a, d, c]);
        }
    }

    pub(crate) fn with(mut self, other: Geo) -> Self {
        let base = self.positions.len() as u32;
        self.positions.extend(other.positions);
        self.normals.extend(other.normals);
        self.colours.extend(other.colours);
        self.indices
            .extend(other.indices.into_iter().map(|i| i + base));
        self
    }

    pub(crate) fn moved(mut self, by: Vec3) -> Self {
        for p in &mut self.positions {
            *p = (Vec3::from(*p) + by).to_array();
        }
        self
    }

    pub(crate) fn scaled(mut self, by: Vec3) -> Self {
        for (p, n) in self.positions.iter_mut().zip(&mut self.normals) {
            *p = (Vec3::from(*p) * by).to_array();
            *n = (Vec3::from(*n) / by).normalize_or_zero().to_array();
        }
        self
    }

    pub(crate) fn turned(mut self, by: Quat) -> Self {
        for (p, n) in self.positions.iter_mut().zip(&mut self.normals) {
            *p = (by * Vec3::from(*p)).to_array();
            *n = (by * Vec3::from(*n)).to_array();
        }
        self
    }

    /// Darkens (or lightens) the vertex colours by `f(position)`, as the browser's shadeVertices.
    fn shaded(mut self, f: impl Fn(Vec3) -> f32) -> Self {
        for (p, c) in self.positions.iter().zip(&mut self.colours) {
            let k = f(Vec3::from(*p));
            c[0] *= k;
            c[1] *= k;
            c[2] *= k;
        }
        self
    }

    pub(crate) fn mesh(self) -> Mesh {
        let count = self.positions.len();
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32, 0.0]; count])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colours)
        .with_inserted_indices(Indices::U32(self.indices))
    }

    #[cfg(test)]
    fn bounds(&self) -> (Vec3, Vec3) {
        self.positions.iter().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(lo, hi), p| (lo.min(Vec3::from(*p)), hi.max(Vec3::from(*p))),
        )
    }
}

fn cloth_folds(p: Vec3) -> f32 {
    let around = p.x.atan2(p.z);
    0.92 + 0.07 * (around * 5.0 + p.y * 3.0).cos() + 0.03 * (p.y * 15.0 + around).sin()
}

fn torso() -> Geo {
    Geo::cylinder(0.205, 0.255, 0.62, 8, 0xffffff)
        .scaled(Vec3::new(1.0, 1.0, 0.75))
        .moved(Vec3::Y * 0.31)
        .shaded(cloth_folds)
        .with(
            Geo::cylinder(0.249, 0.254, 0.062, 8, 0x868078)
                .scaled(Vec3::new(1.0, 1.0, 0.78))
                .moved(Vec3::Y * 0.12),
        )
        .with(
            Geo::cylinder(0.148, 0.165, 0.048, 8, 0xe4d9c7)
                .scaled(Vec3::new(1.0, 1.0, 0.94))
                .moved(Vec3::Y * 0.599),
        )
        .with(Geo::boxed(
            Vec3::new(0.088, 0.074, 0.027),
            0xba9b69,
            Vec3::new(0.0, 0.12, 0.194),
        ))
        .with(Geo::boxed(
            Vec3::new(0.04, 0.12, 0.018),
            0xada395,
            Vec3::new(0.0, 0.53, 0.145),
        ))
        .scaled(Vec3::new(TORSO_ROUND, 1.0, TORSO_ROUND))
}

fn head() -> Geo {
    let mut g = Geo::sphere(0.155, 10, 7, 0xffffff)
        .scaled(Vec3::new(0.94, 1.13, 0.97))
        .moved(Vec3::Y * 0.135)
        // hair at the back and on top
        .shaded(|p| {
            if p.z < -0.068 && p.y > 0.145 {
                0.44
            } else {
                0.88 + 0.12 * (p.y * 3.5).min(1.0)
            }
        })
        .with(Geo::boxed(
            Vec3::new(0.038, 0.054, 0.042),
            0xf8f1e6,
            Vec3::new(0.0, 0.13, 0.15),
        ))
        .with(Geo::boxed(
            Vec3::new(0.064, 0.012, 0.018),
            0x95736c,
            Vec3::new(0.0, 0.07, 0.139),
        ));
    for side in [-1.0, 1.0] {
        g = g
            .with(Geo::boxed(
                Vec3::new(0.033, 0.014, 0.025),
                0x4e4036,
                Vec3::new(side * 0.059, 0.158, 0.135),
            ))
            .with(Geo::boxed(
                Vec3::new(0.031, 0.065, 0.052),
                0xe5cbb8,
                Vec3::new(side * 0.143, 0.123, 0.003),
            ));
    }
    g.scaled(Vec3::splat(HEAD_SCALE)).moved(Vec3::Y * HEAD_LIFT)
}

fn dress() -> Geo {
    Geo::cylinder(0.22, 0.37, 0.65, 10, 0xe2dbd0)
        .scaled(Vec3::new(1.0, 1.0, 0.8))
        .moved(Vec3::Y * 0.453)
        .shaded(|p| if p.y < 0.15 { 0.54 } else { cloth_folds(p) })
}

fn hats() -> Vec<Geo> {
    let cyl = |t, b, h, hex, y| Geo::cylinder(t, b, h, 12, hex).moved(Vec3::Y * y);
    let cone = |r, h, hex, y, z| Geo::cone(r, h, 10, hex).moved(Vec3::new(0.0, y, z));
    let cap = |r, upto, hex, y| Geo::dome(r, 10, 6, upto, hex).moved(Vec3::Y * y);
    let half = std::f32::consts::FRAC_PI_2;
    vec![
        // 0 straw hat
        cyl(0.36, 0.36, 0.03, 0xd9bf6a, 0.22).with(cone(0.19, 0.2, 0xcfb25a, 0.33, 0.0)),
        // 1 hood
        cone(0.2, 0.36, 0x4d6b3a, 0.3, -0.02).with(cyl(0.2, 0.2, 0.08, 0x4d6b3a, 0.12)),
        // 2 cap with feather
        cap(0.17, half, 0x7a3b2f, 0.14)
            .with(cyl(0.2, 0.2, 0.03, 0x4a2a20, 0.14))
            .with(Geo::boxed(
                Vec3::new(0.03, 0.18, 0.03),
                0xe8e0c8,
                Vec3::new(0.1, 0.3, -0.06),
            )),
        // 3 helmet with nasal
        cap(0.18, std::f32::consts::PI / 1.7, IRON, 0.12).with(Geo::boxed(
            Vec3::new(0.03, 0.14, 0.03),
            IRON,
            Vec3::new(0.0, 0.1, 0.17),
        )),
        // 4 kettle hat
        cap(0.17, half, 0x8a9098, 0.14).with(cyl(0.31, 0.31, 0.025, 0x7c828a, 0.17)),
        // 5 great helm with plume
        Geo::boxed(Vec3::new(0.33, 0.42, 0.32), 0x9aa0a8, Vec3::Y * 0.1)
            .with(Geo::boxed(
                Vec3::new(0.2, 0.03, 0.04),
                DARK,
                Vec3::new(0.0, 0.14, 0.17),
            ))
            .with(cone(0.06, 0.2, 0xb03030, 0.44, -0.02)),
        // 6 white coif
        cyl(0.2, 0.2, 0.06, 0xd8d4c8, 0.12).with(cone(0.19, 0.28, 0xd8d4c8, 0.3, -0.02)),
        // 7 dark skullcap
        cap(0.17, half, 0x30343a, 0.15).with(cyl(0.2, 0.2, 0.03, 0x1a1c20, 0.14)),
    ]
}

fn tools() -> Vec<Geo> {
    let shaft = |r: f32, h: f32, y: f32| Geo::cylinder(r, r, h, 6, WOOD).moved(Vec3::Y * y);
    let b = |w, h, d, hex, x, y, z| Geo::boxed(Vec3::new(w, h, d), hex, Vec3::new(x, y, z));
    let point = |r, h, x, y| Geo::cone(r, h, 4, IRON).moved(Vec3::new(x, y, 0.0));
    let bow = (0..7).fold(b(0.01, 0.9, 0.01, 0xd8d0b8, 0.0, 0.0, 0.0), |g, k| {
        let a = (k as f32 / 6.0 - 0.5) * std::f32::consts::PI;
        g.with(
            b(0.04, 0.24, 0.04, WOOD, 0.0, 0.0, 0.0)
                .turned(Quat::from_rotation_x(a))
                .moved(Vec3::new(0.0, a.sin() * 0.46, a.cos() * 0.46 - 0.0)),
        )
    });
    vec![
        // 1 axe
        shaft(0.03, 0.9, 0.3)
            .with(b(0.26, 0.2, 0.035, IRON, 0.13, 0.66, 0.0))
            .with(b(0.06, 0.06, 0.05, IRON, 0.01, 0.6, 0.0)),
        // 2 pickaxe
        shaft(0.03, 0.95, 0.3)
            .with(b(0.55, 0.06, 0.06, IRON, 0.0, 0.76, 0.0))
            .with(point(0.03, 0.12, 0.3, 0.76))
            .with(point(0.03, 0.12, -0.3, 0.76)),
        // 3 hammer
        shaft(0.03, 0.55, 0.18).with(b(0.2, 0.13, 0.13, DARK, 0.0, 0.5, 0.0)),
        // 4 pitchfork
        shaft(0.025, 1.5, 0.5)
            .with(b(0.28, 0.04, 0.04, IRON, 0.0, 1.25, 0.0))
            .with(b(0.03, 0.22, 0.03, IRON, -0.12, 1.36, 0.0))
            .with(b(0.03, 0.22, 0.03, IRON, 0.0, 1.36, 0.0))
            .with(b(0.03, 0.22, 0.03, IRON, 0.12, 1.36, 0.0)),
        // 5 spear
        shaft(0.025, 1.9, 0.7).with(Geo::cone(0.05, 0.28, 5, IRON).moved(Vec3::Y * 1.78)),
        // 6 bow
        bow,
        // 7 sword
        b(0.073, 0.71, 0.025, 0xd6dae0, 0.0, 0.48, 0.0)
            .with(Geo::cone(0.043, 0.17, 4, 0xd6dae0).moved(Vec3::Y * 0.91))
            .with(b(0.26, 0.04, 0.055, 0xb49a59, 0.0, 0.1, 0.0)),
        // 8 staff
        shaft(0.025, 1.7, 0.5).with(Geo::sphere(0.07, 6, 5, 0xc8b070).moved(Vec3::Y * 1.38)),
        // 9 torch
        shaft(0.025, 1.0, 0.3).with(Geo::sphere(0.09, 6, 5, 0xff9a2a).moved(Vec3::Y * 0.85)),
        // 10 water bucket
        Geo::cylinder(0.15, 0.11, 0.26, 10, 0x6a4a2e)
            .moved(Vec3::new(0.0, -0.16, 0.12))
            .with(Geo::cylinder(0.155, 0.155, 0.03, 10, IRON).moved(Vec3::new(0.0, -0.05, 0.12)))
            .with(Geo::cylinder(0.13, 0.13, 0.02, 10, 0x4a8ac8).moved(Vec3::new(0.0, -0.03, 0.12)))
            .with(b(0.3, 0.025, 0.025, IRON, 0.0, 0.0, 0.12)),
        // 11 club
        Geo::cylinder(0.05, 0.05, 0.5, 7, WOOD)
            .moved(Vec3::Y * 0.1)
            .with(Geo::cylinder(0.2, 0.07, 0.62, 8, 0x5a3b22).moved(Vec3::Y * 0.62)),
        // 12 hoe
        Geo::cylinder(0.03, 0.025, 1.45, 6, WOOD)
            .moved(Vec3::Y * 0.5)
            .with(b(0.26, 0.065, 0.24, IRON, 0.0, 1.2, 0.105))
            .with(b(0.07, 0.12, 0.08, DARK, 0.0, 1.17, 0.0)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_standing_person_stands_on_the_ground_and_reaches_head_height() {
        let d = Draw {
            scale: 1.0,
            ..default()
        };
        let rig = rig(&d);
        // the sole of a foot: through the hip, thigh, shin and the shoe's bottom
        let foot = rig.root.to_matrix()
            * rig.pelvis.to_matrix()
            * rig.thigh[0].to_matrix()
            * rig.shin[0].to_matrix();
        let sole = foot.transform_point3(Vec3::new(0.0, -0.405, 0.05));
        assert!(sole.y.abs() < 0.06, "the feet stand on the ground: {sole}");
        let crown = (rig.root.to_matrix() * rig.torso.to_matrix() * rig.head.to_matrix())
            .transform_point3(Vec3::Y * head().bounds().1.y);
        assert!((1.75..2.05).contains(&crown.y), "a head's height: {crown}");
    }

    #[test]
    fn walkers_swing_their_legs_in_turn() {
        let at = |phase: f32| {
            rig(&Draw {
                pose: Pose::Walk,
                phase,
                speed: 1.4,
                scale: 1.0,
                ..default()
            })
        };
        let (a, b) = (
            at(std::f32::consts::FRAC_PI_2),
            at(-std::f32::consts::FRAC_PI_2),
        );
        let forward = |rig: &Rig, side: usize| (rig.thigh[side].rotation * Vec3::NEG_Y).z;
        assert!(forward(&a, 0) > 0.1 && forward(&a, 1) < -0.1);
        assert!(forward(&b, 0) < -0.1 && forward(&b, 1) > 0.1);
    }

    #[test]
    fn shapes_face_outward() {
        for g in [
            Geo::boxed(Vec3::ONE, 0xffffff, Vec3::ZERO),
            Geo::cylinder(0.5, 0.5, 1.0, 8, 0xffffff),
            Geo::sphere(0.5, 8, 6, 0xffffff),
        ] {
            for tri in g.indices.chunks(3) {
                let p = |i: u32| Vec3::from(g.positions[i as usize]);
                let n = (p(tri[1]) - p(tri[0])).cross(p(tri[2]) - p(tri[0]));
                let centre = (p(tri[0]) + p(tri[1]) + p(tri[2])) / 3.0;
                if n.length() > 1e-6 && centre.length() > 1e-3 {
                    assert!(n.dot(centre) >= -1e-5, "a face turned inward at {centre}");
                }
            }
        }
    }
}
