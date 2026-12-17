use std::{
    collections::BTreeMap,
    f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU},
    sync::Arc,
};

use bevy::{gltf::Gltf, mesh::morph::MorphWeights, prelude::*};
use game_core::World;

use crate::{
    atmosphere::SceneMotion,
    camera::sample_benchmark,
    scene::{ModelLibrary, WorldScene},
    session::Session,
    ships::Circuit,
    terrain::WaterTiles,
    water::{LOW_TIDE, tide},
};

pub(crate) struct HarborPlugin;

impl Plugin for HarborPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (sync_harbor, position_vessels)
                .chain()
                .after(crate::terrain::refresh_foundations)
                .before(sample_benchmark),
        );
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Port {
    at: Vec2,
    turn: f32,
    tier: f32,
}

#[derive(Clone, Copy, PartialEq)]
struct Cut {
    at: Vec2,
    river: bool,
    width: f32,
}

#[derive(Clone, Resource)]
pub(crate) struct HarborLayout {
    ports: Vec<Port>,
    cuts: Vec<Cut>,
    terrain: u32,
}

impl HarborLayout {
    pub(crate) fn from_world(world: &World) -> Self {
        let mut layout = Self {
            ports: Vec::new(),
            cuts: Vec::new(),
            terrain: world.terrain_version(),
        };
        for row in world.buildings_flat().chunks_exact(10) {
            let at = Vec2::new(row[2], row[3]);
            match row[0] as u8 {
                35 => layout.ports.push(Port {
                    at,
                    turn: f32::from(row[4] as u8 & 7) * FRAC_PI_4,
                    tier: row[1],
                }),
                24 | 32 => layout.cuts.push(Cut {
                    at,
                    river: row[0] == 32.0,
                    width: row[4],
                }),
                _ => {}
            }
        }
        layout
    }
}

#[derive(Clone, Copy, Component, Debug, PartialEq)]
struct Berth {
    at: Vec2,
    heading: f32,
    scale: f32,
}

const HULL_POINTS: [(f32, f32); 13] = [
    (0., 0.),
    (0., 1.55),
    (0., -1.55),
    (2.6, 1.28),
    (2.6, -1.28),
    (-2.6, 1.28),
    (-2.6, -1.28),
    (4.3, 0.65),
    (4.3, -0.65),
    (-4.25, 0.65),
    (-4.25, -0.65),
    (5.47, 0.),
    (-5.2, 0.),
];

fn turn(point: Vec2, yaw: f32) -> Vec2 {
    Vec2::from_angle(-yaw).rotate(point)
}

fn find_berth(port: Port, depth: impl Fn(Vec2) -> f32) -> Option<Berth> {
    let along_pier = port.turn - FRAC_PI_2;
    let home_scale = 0.77 + port.tier * 0.08;
    let scales = [home_scale, home_scale * 0.76, home_scale * 0.56];
    let berth = |at, heading, scale| {
        HULL_POINTS
            .iter()
            .all(|&(x, z)| {
                let sample = at + turn(Vec2::new(x, z) * scale, heading);
                let pier = turn(sample - port.at, -port.turn);
                let crosses_pier = pier.x > 0.64 && pier.x < 3.76 && pier.y > 1.8 && pier.y < 13.2;
                !crosses_pier && depth(sample) > 0.03 + 0.48 * scale
            })
            .then_some(Berth { at, heading, scale })
    };
    for scale in scales {
        for along in [9.8, 12.3, 15.0, 7.2, 4.6] {
            for across in [5.25, -0.85, 6.8, -2.4] {
                let at = port.at + turn(Vec2::new(across, along), port.turn);
                if let Some(berth) = berth(at, along_pier, scale) {
                    return Some(berth);
                }
            }
        }
    }
    let quay = port.at + turn(Vec2::new(2.2, 7.8), port.turn);
    for step in 0..=20 {
        let radius = 4.0 + step as f32 * 1.4;
        let count = (radius * PI / 0.85).ceil() as usize;
        for i in 0..count {
            let angle = along_pier + i as f32 * TAU / count as f32;
            let at = quay + Vec2::from_angle(-angle) * radius;
            if depth(at) < 0.3 {
                continue;
            }
            for scale in scales {
                for j in 0..8 {
                    if let Some(berth) = berth(at, along_pier + j as f32 * PI / 8.0, scale) {
                        return Some(berth);
                    }
                }
            }
        }
    }
    None
}

struct ChannelRoute {
    line: Circuit,
    closed: bool,
}

const LINK: f32 = 6.6;
fn cuts_cell(at: Vec2) -> (i32, i32) {
    let cell = (at / LINK).floor().as_ivec2();
    (cell.x, cell.y)
}

fn channel_routes(cuts: &[Cut]) -> Vec<ChannelRoute> {
    let mut routes = Vec::new();
    let mut used = vec![false; cuts.len()];
    let mut tiles = BTreeMap::<_, Vec<usize>>::new();
    for (i, cut) in cuts.iter().enumerate() {
        tiles.entry(cuts_cell(cut.at)).or_default().push(i);
    }
    for start in 0..cuts.len() {
        if std::mem::replace(&mut used[start], true) {
            continue;
        }
        let mut chain = vec![cuts[start]];
        loop {
            let end = chain.last().unwrap().at;
            let (x, z) = cuts_cell(end);
            let mut nearest = None;
            let mut limit = LINK * LINK;
            for x in x - 1..=x + 1 {
                for z in z - 1..=z + 1 {
                    for &index in tiles.get(&(x, z)).into_iter().flatten() {
                        if used[index] {
                            continue;
                        }
                        let distance = end.distance_squared(cuts[index].at);
                        if distance < limit
                            || (distance == limit && nearest.is_some_and(|i| index < i))
                        {
                            limit = distance;
                            nearest = Some(index);
                        }
                    }
                }
            }
            let Some(index) = nearest else { break };
            used[index] = true;
            chain.push(cuts[index]);
        }
        if chain.len() < 10 {
            continue;
        }
        let wide = chain.iter().map(|cut| cut.width).sum::<f32>() >= 2.5 * chain.len() as f32;
        if !wide && !chain.iter().any(|cut| cut.river) {
            continue;
        }
        let mut points: Vec<_> = chain.into_iter().map(|cut| cut.at).collect();
        let closed = points[0].distance_squared(*points.last().unwrap()) < 7.5 * 7.5;
        if closed {
            points.push(points[0]);
        }
        if let Some(line) = Circuit::new(points) {
            routes.push(ChannelRoute { line, closed });
        }
        if routes.len() == 6 {
            break;
        }
    }
    routes
}

#[derive(Component)]
struct Rowboat {
    route: Arc<ChannelRoute>,
    distance: f32,
    direction: f32,
    speed: f32,
    phase: f32,
    heading: f32,
    last_time: f32,
}

impl Rowboat {
    fn advance(&mut self, time: f32) -> (Vec2, f32) {
        let delta = (time - self.last_time).max(0.0);
        self.last_time = time;
        let length = self.route.line.length();
        self.distance += self.direction * self.speed * delta;
        if self.route.closed {
            self.distance = self.distance.rem_euclid(length);
        } else if self.distance > length {
            self.distance = length;
            self.direction = -1.0;
        } else if self.distance < 0.0 {
            self.distance = 0.0;
            self.direction = 1.0;
        }
        let edge = (length * 0.5).min(0.01);
        let (point, path) = self
            .route
            .line
            .sample(self.distance.clamp(edge, length - edge));
        let tangent = path * self.direction;
        let turn = (tangent.x.atan2(tangent.y) - self.heading + PI).rem_euclid(TAU) - PI;
        self.heading += turn * (delta * 2.0).min(1.0);
        (point, self.heading - FRAC_PI_2)
    }
}

#[derive(Default)]
struct HarborViews {
    layout: Option<HarborLayout>,
    revision: Option<u64>,
    moored: Vec<(Berth, Entity)>,
    boats: Vec<Entity>,
}

fn sync_harbor(
    mut commands: Commands,
    library: Option<Res<ModelLibrary>>,
    files: Res<Assets<Gltf>>,
    initial: Option<Res<HarborLayout>>,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    water: Res<WaterTiles>,
    motion: Res<SceneMotion>,
    mut views: Local<HarborViews>,
) {
    let (Some(library), Some(initial)) = (library, initial) else {
        return;
    };
    let Some(models) = files.get(&library.0) else {
        return;
    };
    let revision = session.as_ref().map(|session| session.revision());
    let terrain_refreshed = scene.is_changed();
    if views.layout.is_some() && views.revision == revision && !terrain_refreshed {
        return;
    }
    views.revision = revision;
    let layout = session.as_ref().map_or_else(
        || (*initial).clone(),
        |session| HarborLayout::from_world(session.world()),
    );
    let ports_changed = terrain_refreshed
        || views.layout.as_ref().is_none_or(|old| {
            layout.ports != old.ports || layout.terrain != old.terrain || layout.cuts != old.cuts
        });
    let channels_changed = views
        .layout
        .as_ref()
        .is_none_or(|old| layout.cuts != old.cuts);
    let ground = scene.ground();
    let origin = ground.origin();
    if ports_changed {
        let mut previous = std::mem::take(&mut views.moored);
        if let Some(model) = models.named_scenes.get("moored-cog") {
            let depth = |at| {
                let local = at - origin;
                ground.height(local).map_or(f32::NEG_INFINITY, |land| {
                    water.level_at(ground, local, LOW_TIDE) - land
                })
            };
            for berth in layout
                .ports
                .iter()
                .copied()
                .filter_map(|port| find_berth(port, depth))
            {
                let entity = if let Some(index) =
                    previous.iter().position(|(existing, _)| *existing == berth)
                {
                    previous.swap_remove(index).1
                } else {
                    commands
                        .spawn((WorldAssetRoot(model.clone()), Transform::default(), berth))
                        .id()
                };
                views.moored.push((berth, entity));
            }
        }
        for (_, entity) in previous {
            commands.entity(entity).despawn();
        }
    }
    if channels_changed {
        for entity in views.boats.drain(..) {
            commands.entity(entity).despawn();
        }
        let rowboats = std::array::from_fn::<_, 4, _>(|i| {
            models.named_scenes.get(format!("rowboat-{i}").as_str())
        });
        if rowboats.iter().any(Option::is_some) {
            for (index, route) in channel_routes(&layout.cuts).into_iter().enumerate() {
                let length = route.line.length();
                let count = if route.closed && length > 90.0 { 2 } else { 1 };
                let route = Arc::new(route);
                for i in 0..count {
                    let Some(model) = rowboats[(index + i) % 4] else {
                        continue;
                    };
                    views.boats.push(
                        commands
                            .spawn((
                                WorldAssetRoot(model.clone()),
                                crate::water::Wake,
                                Transform::default(),
                                Rowboat {
                                    route: route.clone(),
                                    distance: length * i as f32 / count as f32 + index as f32 * 7.0,
                                    direction: 1.0,
                                    speed: 1.0 + 0.25 * (i % 3) as f32,
                                    phase: index as f32 * 5.3 + i as f32,
                                    heading: 0.0,
                                    last_time: motion.elapsed_seconds(),
                                },
                            ))
                            .id(),
                    );
                }
            }
        }
    }
    if ports_changed || channels_changed {
        debug!(
            berths = views.moored.len(),
            rowboats = views.boats.len(),
            "Updated village vessels"
        );
    }
    views.layout = Some(layout);
}

fn position_vessels(
    scene: Res<WorldScene>,
    water: Res<WaterTiles>,
    motion: Res<SceneMotion>,
    mut cogs: Query<(&Berth, &mut Transform)>,
    mut rowboats: Query<(Entity, &mut Rowboat, &mut Transform, &mut Visibility), Without<Berth>>,
    children: Query<&Children>,
    mut rowers: Query<&mut MorphWeights>,
) {
    let time = motion.elapsed_seconds();
    let ground = scene.ground();
    let origin = ground.origin();
    let tide = tide(time);
    for (berth, mut transform) in &mut cogs {
        let at = berth.at - origin;
        let wave = time + berth.at.x;
        let y = water.level_at(ground, at, tide) + 0.055 + (wave * 1.21).sin() * 0.038;
        let placed = Transform::from_xyz(at.x, y, at.y)
            .with_rotation(Quat::from_euler(
                EulerRot::XYZ,
                wave.sin() * 0.023,
                berth.heading,
                (wave * 0.83).sin() * 0.016,
            ))
            .with_scale(Vec3::splat(berth.scale));
        transform.set_if_neq(placed);
    }
    for (entity, mut boat, mut transform, mut visibility) in &mut rowboats {
        let (at, heading) = boat.advance(time);
        let at = at - origin;
        let surface = water.level_at(ground, at, tide);
        let afloat = ground.height(at).is_some_and(|land| surface - land > 0.04);
        visibility.set_if_neq(if afloat {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if afloat {
            let y = surface + 0.02 + (time * 1.6 + boat.phase).sin() * 0.04;
            let pitch = (time * 1.3 + boat.phase).sin() * 0.03;
            transform.set_if_neq(
                Transform::from_xyz(at.x, y, at.y).with_rotation(Quat::from_euler(
                    EulerRot::XYZ,
                    pitch,
                    heading,
                    0.0,
                )),
            );
            let weights = rowing_pose(time * 1.2 + boat.phase);
            for child in children.iter_descendants(entity) {
                if let Ok(mut rower) = rowers.get_mut(child)
                    && rower.weights().len() == weights.len()
                    && rower.weights() != weights
                {
                    rower.weights_mut().copy_from_slice(&weights);
                }
            }
        }
    }
}

fn rowing_pose(phase: f32) -> [f32; 3] {
    let frame = (phase / FRAC_PI_4).rem_euclid(4.0);
    let current = frame.floor() as usize;
    let next = (current + 1) % 4;
    let blend = frame.fract();
    [1, 2, 3].map(|key| {
        if key == current {
            1.0 - blend
        } else if key == next {
            blend
        } else {
            0.0
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_uses_the_first_clear_berth_and_checks_the_whole_hull() {
        let port = Port {
            at: Vec2::ZERO,
            turn: 0.0,
            tier: 0.0,
        };
        let open = find_berth(port, |_| 1.0).unwrap();
        assert_eq!(open.at, Vec2::new(5.25, 9.8));
        assert_eq!(open.heading, -FRAC_PI_2);
        let stern = open.at + turn(Vec2::new(-5.2, 0.0) * open.scale, open.heading);
        let next = find_berth(port, |at| {
            if at.distance_squared(stern) < 0.01 {
                0.1
            } else {
                1.0
            }
        })
        .unwrap();
        assert_ne!(open, next);
        assert!(find_berth(port, |_| 0.1).is_none());
    }

    #[test]
    fn rowboats_avoid_narrow_moats_and_turn_back_on_open_channels() {
        let mut cuts: Vec<_> = (0..12)
            .map(|i| Cut {
                at: Vec2::new(i as f32 * 4.0, 0.0),
                river: false,
                width: 2.0,
            })
            .collect();
        assert!(channel_routes(&cuts).is_empty());
        cuts[6].river = true;
        let mut routes = channel_routes(&cuts);
        assert_eq!(routes.len(), 1);
        let route = Arc::new(routes.remove(0));
        assert!(!route.closed);
        let mut boat = Rowboat {
            distance: route.line.length(),
            route,
            direction: 1.0,
            speed: 1.0,
            phase: 0.0,
            heading: 0.0,
            last_time: 0.0,
        };
        let (end, _) = boat.advance(1.0);
        let (back, _) = boat.advance(2.0);
        assert!(back.x < end.x);
        assert_eq!(boat.direction, -1.0);
        assert_eq!(rowing_pose(0.0), [0.0; 3]);
        assert_eq!(rowing_pose(FRAC_PI_4), [1.0, 0.0, 0.0]);
        assert_eq!(rowing_pose(3.5 * FRAC_PI_4), [0.0, 0.0, 0.5]);
    }
}
