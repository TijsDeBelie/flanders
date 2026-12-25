use std::{
    collections::VecDeque,
    sync::Arc,
    thread::{self, JoinHandle},
};

use bevy::{gltf::Gltf, prelude::*};

use crate::{
    atmosphere::SceneMotion,
    camera::{Orbit, sample_benchmark},
    figure::{Crowd, Draw, FillCrowd, Look, Pose, hat, tool},
    scene::{ModelLibrary, PendingModels, WorldScene},
    water::tide,
};

const HALF: f32 = 1200.0;
const CELL: f32 = 6.0;
const SIDE: usize = 400;
const ROUTE_FLEET_LIMIT: usize = 10;
const CARDINALS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const DIAGONALS: [(i32, i32); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];

pub(crate) struct ShipPlugin;

impl Plugin for ShipPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (launch_ships, sail_ships).chain().before(sample_benchmark),
        )
        .add_systems(Update, man_the_deck.in_set(FillCrowd).after(sail_ships));
    }
}

#[derive(Resource)]
pub(crate) struct PendingShips(JoinHandle<Vec<Voyage>>);

impl PendingShips {
    pub(crate) fn new(seed: u64) -> Self {
        Self(thread::spawn(move || {
            // The browser samples the nearest 2.5-unit terrain vertex for each 6-unit cell.
            // Five consecutive cells repeat that alignment 30 units farther on.
            let mut water = vec![false; SIDE * SIDE];
            let across = SIDE / 5;
            for z in 0..5 {
                for x in 0..5 {
                    let nearest =
                        |phase| (((phase as f32 + 0.5) * CELL) / 2.5).round() * 2.5 - HALF;
                    let samples = game_core::terrain_land_rows(
                        seed,
                        nearest(x),
                        nearest(z),
                        across as u32,
                        CELL * 5.0,
                        0,
                        across as u32,
                    );
                    for (i, sample) in samples.chunks_exact(2).enumerate() {
                        let column = x + 5 * (i % across);
                        let row = z + 5 * (i / across);
                        water[row * SIDE + column] = sample[0] < -0.4;
                    }
                }
            }
            routes(&water, SIDE)
        }))
    }
}

#[derive(Debug)]
pub(crate) struct Circuit {
    points: Vec<Vec2>,
    legs: Vec<f32>,
}

impl Circuit {
    pub(crate) fn new(mut points: Vec<Vec2>) -> Option<Self> {
        points.dedup();
        let mut legs = vec![0.0];
        for pair in points.windows(2) {
            legs.push(legs.last().unwrap() + pair[0].distance(pair[1]));
        }
        (legs.last().copied()? > 0.001).then_some(Self { points, legs })
    }

    pub(crate) fn length(&self) -> f32 {
        self.legs.last().copied().unwrap_or_default()
    }

    fn pose(&self, distance: f32) -> (Vec2, Vec2) {
        self.sample(distance.rem_euclid(self.length()))
    }

    pub(crate) fn sample(&self, distance: f32) -> (Vec2, Vec2) {
        let distance = distance.clamp(0.0, self.length());
        let next = self
            .legs
            .partition_point(|&leg| leg <= distance)
            .min(self.legs.len() - 1);
        let a = self.points[next - 1];
        let b = self.points[next];
        let t = (distance - self.legs[next - 1]) / (self.legs[next] - self.legs[next - 1]);
        (a.lerp(b, t), (b - a).normalize_or_zero())
    }
}

#[derive(Debug)]
struct Voyage {
    route: Arc<Circuit>,
    offset: f32,
    speed: f32,
    phase: f32,
}

#[derive(Component)]
struct SailingShip {
    voyage: Voyage,
    heading: f32,
    last_time: f32,
}

fn launch_ships(
    mut commands: Commands,
    pending: Option<Res<PendingShips>>,
    loading: Option<Res<PendingModels>>,
    library: Option<Res<ModelLibrary>>,
    files: Res<Assets<Gltf>>,
    scene: Res<WorldScene>,
) {
    let Some(pending) = pending else { return };
    if loading.is_some() {
        return;
    }
    let template = library
        .as_ref()
        .and_then(|library| files.get(&library.0))
        .and_then(|file| file.named_scenes.get("lake-ship"));
    let Some(template) = template else {
        commands.remove_resource::<PendingShips>();
        return;
    };
    if !pending.0.is_finished() {
        return;
    }
    let template = template.clone();
    let origin = scene.ground().origin();
    commands.queue(move |world: &mut World| {
        let Some(pending) = world.remove_resource::<PendingShips>() else {
            return;
        };
        let Ok(voyages) = pending.0.join() else {
            warn!("Could not find routes for the native lake ships");
            return;
        };
        info!("Placed {} lake ships", voyages.len());
        for voyage in voyages {
            let (point, _) = voyage.route.pose(voyage.offset);
            let at = point - origin;
            world.spawn((
                WorldAssetRoot(template.clone()),
                crate::water::Wake,
                Transform::from_xyz(at.x, tide(0.0) + 0.12, at.y)
                    .with_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2)),
                SailingShip {
                    voyage,
                    heading: 0.0,
                    last_time: -1.0,
                },
            ));
        }
    });
}

fn sail_ships(
    clock: Res<SceneMotion>,
    scene: Res<WorldScene>,
    mut ships: Query<(Entity, &mut SailingShip, &mut Transform)>,
    children: Query<&Children>,
    mut parts: Query<(&Name, &mut Transform), (Without<SailingShip>, Without<Mesh3d>)>,
) {
    let time = clock.elapsed_seconds();
    let origin = scene.ground().origin();
    let level = tide(time);
    for (entity, mut ship, mut transform) in &mut ships {
        let elapsed = if ship.last_time < 0.0 {
            0.0
        } else {
            time - ship.last_time
        };
        let phase = ship.voyage.phase;
        let (point, direction) = ship
            .voyage
            .route
            .pose(ship.voyage.offset + time * ship.voyage.speed);
        if elapsed > 0.0 || ship.last_time < 0.0 {
            let wanted = direction.x.atan2(direction.y);
            let pi = std::f32::consts::PI;
            let turn = (wanted - ship.heading + pi).rem_euclid(2.0 * pi) - pi;
            ship.heading += turn * (elapsed * 0.8).min(1.0);
            ship.last_time = time;
            let point = point - origin;
            transform.translation = Vec3::new(
                point.x,
                level + 0.12 + (time * 1.1 + phase).sin() * 0.08,
                point.y,
            );
            transform.rotation = Quat::from_euler(
                EulerRot::XYZ,
                (time * 0.9 + phase).sin() * 0.025,
                ship.heading - std::f32::consts::FRAC_PI_2,
                (time * 1.3 + phase).sin() * 0.035,
            );
        }
        for child in children.iter_descendants(entity) {
            if let Ok((name, mut part)) = parts.get_mut(child)
                && name.as_str() == "sail"
            {
                let rotation = Quat::from_rotation_y(
                    std::f32::consts::FRAC_PI_2 + (time * 1.7 + phase).sin() * 0.08,
                );
                if part.rotation != rotation {
                    part.rotation = rotation;
                }
            }
        }
    }
}

/// The three of a ship's crew: how far before the mast each stands, and what they wear
/// (ships.ts `drawShipCrew`).
const CREW: [(f32, u32, u8, u8); 3] = [
    (2.2, 0xb8342a, hat::CAP, tool::STAFF),
    (-0.6, 0x3b5f8c, hat::STRAW, 0),
    (-1.8, 0x8a7a4a, hat::CAP, 0),
];
/// How high the deck lies above the ship's waterline.
const DECK: f32 = 0.58;

/// The crew of a ship that lies like this. They stand on its deck, so they heave with it.
fn crew(ship: &Transform, time: f32) -> impl Iterator<Item = Draw> {
    let forward = ship.rotation * Vec3::X;
    let yaw = forward.x.atan2(forward.z);
    let ship = *ship;
    CREW.into_iter()
        .enumerate()
        .map(move |(i, (before, body, hat, tool))| Draw {
            at: ship.transform_point(Vec3::new(before, DECK, 0.0)),
            yaw,
            pose: Pose::Idle,
            phase: time + i as f32,
            look: Look {
                body,
                legs: 0x4a3c2c,
                skin: 0xd9a877,
                hat: Some(hat),
                tool,
                ..default()
            },
            scale: 0.95,
            ..default()
        })
}

fn man_the_deck(
    clock: Res<SceneMotion>,
    orbit: Option<Single<&Orbit>>,
    ships: Query<&Transform, With<SailingShip>>,
    mut crowd: ResMut<Crowd>,
) {
    // As far as other people are drawn (`crowdView` of main.ts).
    let (centre, near) = orbit.map_or((Vec2::ZERO, f32::MAX), |orbit| {
        let near = (orbit.distance() * 1.7 + 50.0).max(90.0);
        (orbit.centre().xz(), near)
    });
    for ship in &ships {
        if ship.translation.xz().distance(centre) < near {
            crowd.people.extend(crew(ship, clock.elapsed_seconds()));
        }
    }
}

fn coordinates(cell: usize, side: usize) -> IVec2 {
    IVec2::new((cell % side) as i32, (cell / side) as i32)
}

fn cell_at(point: IVec2, side: usize) -> Option<usize> {
    (point.x >= 0 && point.y >= 0 && point.x < side as i32 && point.y < side as i32)
        .then(|| point.y as usize * side + point.x as usize)
}

fn adjacent(cell: usize, side: usize) -> impl Iterator<Item = usize> {
    let at = coordinates(cell, side);
    CARDINALS
        .into_iter()
        .filter_map(move |(x, z)| cell_at(at + IVec2::new(x, z), side))
}

fn flood(start: usize, side: usize, mut visit: impl FnMut(usize) -> bool) -> Vec<usize> {
    if !visit(start) {
        return Vec::new();
    }
    let mut stack = vec![start];
    let mut cells = Vec::new();
    while let Some(cell) = stack.pop() {
        cells.push(cell);
        stack.extend(adjacent(cell, side).filter(|&next| visit(next)));
    }
    cells
}

fn routes(water: &[bool], side: usize) -> Vec<Voyage> {
    let mut labels = vec![usize::MAX; water.len()];
    let mut fleet = Vec::new();
    for start in 0..water.len() {
        let body = flood(start, side, |cell| {
            if !water[cell] || labels[cell] != usize::MAX {
                return false;
            }
            labels[cell] = start;
            true
        });
        if body.len() < 60
            || body.iter().any(|&cell| {
                let p = coordinates(cell, side);
                p.min_element() == 0 || p.max_element() == side as i32 - 1
            })
        {
            continue;
        }
        let clear = |cell, ring: i32| {
            let at = coordinates(cell, side);
            (-ring..=ring).all(|z| {
                (-ring..=ring).all(|x| {
                    cell_at(at + IVec2::new(x, z), side)
                        .is_some_and(|neighbor| labels[neighbor] == start)
                })
            })
        };
        let deep = |ring| {
            body.iter()
                .copied()
                .filter(|&cell| clear(cell, ring))
                .collect::<Vec<_>>()
        };
        let mut eligible = deep(2);
        if eligible.len() < 20 {
            eligible = deep(1);
        }
        let mut mask = vec![false; water.len()];
        for &cell in &eligible {
            mask[cell] = true;
        }
        let mut connected = Vec::new();
        for cell in eligible {
            let block = flood(cell, side, |cell| std::mem::take(&mut mask[cell]));
            if block.len() > connected.len() {
                connected = block;
            }
        }
        if connected.len() < 20 {
            continue;
        }
        for &cell in &connected {
            mask[cell] = true;
        }
        let Some(circuit) = lake_circuit(&connected, &mask, side) else {
            continue;
        };
        let route = Arc::new(circuit);
        let count = (1 + body.len() / 120).min(3);
        for i in 0..count {
            let index = fleet.len();
            fleet.push(Voyage {
                route: route.clone(),
                offset: route.length() * i as f32 / count as f32,
                speed: 2.0 + 0.4 * (index % 3) as f32,
                phase: index as f32 * 3.1,
            });
            if fleet.len() == ROUTE_FLEET_LIMIT {
                return fleet;
            }
        }
    }
    fleet
}

fn lake_circuit(cells: &[usize], mask: &[bool], side: usize) -> Option<Circuit> {
    let mut stops = vec![cells[0]];
    while stops.len() < 5 {
        let mut best = 0;
        let mut greatest = -1;
        for &cell in cells {
            let at = coordinates(cell, side);
            let distance = stops
                .iter()
                .map(|&stop| (at - coordinates(stop, side)).length_squared())
                .min()?;
            if distance > greatest {
                best = cell;
                greatest = distance;
            }
        }
        stops.push(best);
    }
    let centre: Vec2 = stops
        .iter()
        .map(|&stop| coordinates(stop, side).as_vec2())
        .sum::<Vec2>()
        / stops.len() as f32;
    stops.sort_by(|&a, &b| {
        let angle = |cell| {
            let at = coordinates(cell, side).as_vec2() - centre;
            at.y.atan2(at.x)
        };
        angle(a).total_cmp(&angle(b))
    });
    let mut path = vec![stops[0]];
    for i in 0..stops.len() {
        let leg = shortest_path(stops[i], stops[(i + 1) % stops.len()], mask, side)?;
        let mut at = 0;
        while at + 1 < leg.len() {
            let next = ((at + 2)..leg.len())
                .rev()
                .find(|&next| line_in_water(leg[at], leg[next], mask, side))
                .unwrap_or(at + 1);
            path.push(leg[next]);
            at = next;
        }
    }
    let half = side as f32 * CELL / 2.0;
    Circuit::new(
        path.into_iter()
            .map(|cell| {
                (coordinates(cell, side).as_vec2() + Vec2::splat(0.5)) * CELL - Vec2::splat(half)
            })
            .collect(),
    )
}

fn shortest_path(from: usize, to: usize, water: &[bool], side: usize) -> Option<Vec<usize>> {
    let mut previous = vec![usize::MAX; water.len()];
    previous[from] = from;
    let mut queue = VecDeque::from([from]);
    while let Some(cell) = queue.pop_front() {
        if cell == to {
            let mut path = vec![to];
            let mut cursor = to;
            while cursor != from {
                cursor = previous[cursor];
                path.push(cursor);
            }
            path.reverse();
            return Some(path);
        }
        let at = coordinates(cell, side);
        for (x, z) in CARDINALS.into_iter().chain(DIAGONALS) {
            let Some(next) = cell_at(at + IVec2::new(x, z), side) else {
                continue;
            };
            if !water[next] || previous[next] != usize::MAX {
                continue;
            }
            if x != 0
                && z != 0
                && !(water[cell_at(at + IVec2::new(x, 0), side)?]
                    && water[cell_at(at + IVec2::new(0, z), side)?])
            {
                continue;
            }
            previous[next] = cell;
            queue.push_back(next);
        }
    }
    None
}

fn line_in_water(from: usize, to: usize, water: &[bool], side: usize) -> bool {
    let start = coordinates(from, side);
    let end = coordinates(to, side);
    let samples = (2 * (end - start).abs().max_element()).max(1);
    (0..=samples).all(|i| {
        let at = start
            .as_vec2()
            .lerp(end.as_vec2(), i as f32 / samples as f32)
            .round()
            .as_ivec2();
        cell_at(at, side).is_some_and(|cell| water[cell])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flanders_fleet_matches_the_browser_lake_layout() {
        let voyages = PendingShips::new(24_718_116_680_949).0.join().unwrap();
        // The Flanders seed at the browser's initial tide, before its scene clock advances.
        let expected = [
            (-735., -765., 289.2489),
            (-735., -765., 289.2489),
            (-735., -765., 289.2489),
            (-81., -603., 274.1913),
            (-81., -603., 274.1913),
            (-81., -603., 274.1913),
            (-813., -615., 158.4427),
            (-813., -615., 158.4427),
            (-237., -609., 117.9411),
            (393., -207., 136.6637),
        ];
        assert_eq!(voyages.len(), expected.len());
        for (voyage, (x, z, length)) in voyages.iter().zip(expected) {
            assert_eq!(voyage.route.points[0], Vec2::new(x, z));
            assert!((voyage.route.length() - length).abs() < 0.001);
        }
    }

    #[test]
    fn a_ships_crew_stands_on_its_deck_and_looks_ahead() {
        let heading = 0.7_f32;
        let ship = Transform::from_xyz(40.0, 1.0, -30.0).with_rotation(Quat::from_rotation_y(
            heading - std::f32::consts::FRAC_PI_2,
        ));
        let people: Vec<Draw> = crew(&ship, 3.0).collect();
        assert_eq!(people.len(), 3);
        let ahead = Vec3::new(heading.sin(), 0.0, heading.cos());
        for (person, (before, ..)) in people.iter().zip(CREW) {
            assert!((person.yaw - heading).abs() < 1e-4);
            let wanted = ship.translation + ahead * before + Vec3::Y * DECK;
            assert!(person.at.distance(wanted) < 1e-3);
        }
    }

    #[test]
    fn fleet_sails_a_closed_route_around_an_island_and_skips_open_ocean() {
        let side = 32;
        let at = |x, z| z * side + x;
        let mut water = vec![false; side * side];
        for z in 1..28 {
            for x in 8..30 {
                water[at(x, z)] = !(14..=21).contains(&x) || !(9..=18).contains(&z);
            }
        }
        for z in 0..side {
            for x in 0..5 {
                water[at(x, z)] = true;
            }
        }
        let fleet = routes(&water, side);
        assert_eq!(fleet.len(), 3);
        let route = &fleet[0].route;
        assert_eq!(route.points.first(), route.points.last());
        for i in 0..512 {
            let (point, heading) = route.pose(route.length() * i as f32 / 512.0);
            let cell = ((point + Vec2::splat(side as f32 * CELL / 2.0)) / CELL)
                .floor()
                .as_ivec2();
            assert!(water[cell_at(cell, side).unwrap()]);
            assert!(cell.x >= 8 && heading.is_normalized());
        }
    }
}
