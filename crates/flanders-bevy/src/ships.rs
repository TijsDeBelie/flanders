use std::{
    collections::VecDeque,
    sync::Arc,
    thread::{self, JoinHandle},
};

use bevy::{gltf::Gltf, light::NotShadowCaster, prelude::*};

use crate::{
    atmosphere::SceneMotion,
    session::Session,
    camera::{Orbit, sample_benchmark},
    figure::{Crowd, Draw, FillCrowd, Look, Pose, hat, tool},
    scene::{ModelLibrary, PendingModels, WorldScene},
    wardrobe::Wear,
    water::tide,
};

mod decks;
mod hulls;
mod port;
mod sea;
pub(crate) mod vessels;

use hulls::Kind;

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
            (launch_ships, sail_ships, lie_still, come_and_go, vessels::muster.in_set(ShipsLie), vessels::lay_planks, dress, row).chain().before(sample_benchmark),
        )
        .init_resource::<vessels::Vessels>()
        .add_systems(Update, man_the_deck.in_set(FillCrowd).after(sail_ships));
    }
}

/// After this every ship is where it is drawn.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ShipsLie;

#[derive(Resource)]
pub(crate) struct PendingShips(JoinHandle<Launch>);

type Launch = (Vec<Voyage>, Vec<port::Berth>, Vec<port::Mooring>, Option<Yard>);

/// The ships of the sea as they come from the yard: from near by and from afar, and what they are made of.
pub(crate) struct Yard {
    /// For each kind: under sail from near by and from afar, and the same with the sails furled.
    ships: Vec<(Kind, [hulls::Ship; 4])>,
    oar: Mesh,
    boat: Mesh,
    stocks: Mesh,
    plank: Mesh,
    decks: Vec<(Kind, Arc<decks::Deck>)>,
    planks: Image,
    sails: Image,
}

impl Yard {
    fn build() -> Option<Self> {
        let ships = hulls::KINDS.into_iter().map(|kind| Some((kind, [hulls::build(kind, true, false)?, hulls::build(kind, false, false)?, hulls::build(kind, true, true)?, hulls::build(kind, false, true)?]))).collect::<Option<_>>()?;
        let decks = hulls::KINDS.into_iter().map(|kind| (kind, Arc::new(decks::Deck::of(kind)))).collect();
        Some(Self { ships, oar: hulls::oar()?, boat: hulls::boat()?, stocks: hulls::stocks()?, plank: hulls::plank()?, decks, planks: hulls::planks(), sails: hulls::sails() })
    }
}

impl PendingShips {
    pub(crate) fn new(seed: u64) -> Self {
        Self(thread::spawn(move || {
            let yard = thread::spawn(Yard::build);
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
            let mut fleet = routes(&water, SIDE);
            fleet.extend(sea::fleet(seed));
            (fleet, port::berths(seed), port::moorings(seed), yard.join().ok().flatten())
        }))
    }
}

#[derive(Debug)]
pub(crate) struct Circuit {
    points: Vec<Vec2>,
    legs: Vec<f32>,
    call: Option<Call>,
}

/// Where on its round a ship lies still for a while, and for how long: both as a way at its usual speed.
#[derive(Debug, Clone, Copy)]
struct Call {
    at: f32,
    wait: f32,
}

/// Over this way a ship slows down before it lies still, and gets under way after.
const EASE: f32 = 70.0;

impl Circuit {
    pub(crate) fn new(mut points: Vec<Vec2>) -> Option<Self> {
        points.dedup();
        let mut legs = vec![0.0];
        for pair in points.windows(2) {
            legs.push(legs.last().unwrap() + pair[0].distance(pair[1]));
        }
        (legs.last().copied()? > 0.001).then_some(Self { points, legs, call: None })
    }

    pub(crate) fn length(&self) -> f32 {
        self.legs.last().copied().unwrap_or_default()
    }

    /// The whole round, with the time in port as if it had sailed on.
    fn round(&self) -> f32 {
        self.length() + self.call.map_or(0.0, |call| call.wait + 2.0 * EASE)
    }

    /// How far along its line a ship is that has been under way for `gone`, and whether it lies in port.
    fn along(&self, gone: f32) -> (f32, bool) {
        let gone = gone.rem_euclid(self.round());
        let Some(call) = self.call else { return (gone, false) };
        let slow = call.at - EASE;
        let leaves = call.at + EASE + call.wait;
        if gone < slow {
            (gone, false)
        } else if gone < call.at + EASE {
            let left = 1.0 - (gone - slow) / (2.0 * EASE);
            (call.at - EASE * left * left, left < 0.45)
        } else if gone < leaves {
            (call.at, true)
        } else if gone < leaves + 2.0 * EASE {
            let part = (gone - leaves) / (2.0 * EASE);
            (call.at + EASE * part * part, part < 0.3)
        } else {
            (gone - call.wait - 2.0 * EASE, false)
        }
    }

    fn pose(&self, gone: f32) -> (Vec2, Vec2) {
        self.sample(self.along(gone).0)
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
    /// Which ship of the sea it is; those of the lakes are the small ones of the models.
    kind: Option<Kind>,
}

#[derive(Component)]
struct SailingShip {
    voyage: Voyage,
    heading: f32,
    last_time: f32,
    /// In port its sails are furled.
    in_port: bool,
}

/// One of the forms of a ship of the sea: for near by or for afar, under sail or with the sails furled.
#[derive(Component)]
struct Form {
    near: bool,
    furled: bool,
}

/// Something of the harbour that does not move: the ship on the stocks.
#[derive(Component)]
struct Ashore;

/// An oar, which side it goes to, and the place in the row (they do not all dip at once).
#[derive(Component)]
struct Oar(f32, f32);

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
        let Ok((voyages, berths, moorings, yard)) = pending.0.join() else {
            warn!("Could not find routes for the ships");
            return;
        };
        info!("Placed {} ships on the lakes and the sea", voyages.len());
        let shapes = yard.map(|mut yard| {
            world.insert_resource(vessels::Vessels { ships: Vec::new(), decks: std::mem::take(&mut yard.decks) });
            Shapes::new(world, yard)
        });
        for voyage in voyages {
            let (point, _) = voyage.route.pose(voyage.offset);
            let kind = voyage.kind;
            debug!("A ship ({kind:?}) at {point}");
            let at = point - origin;
            let ship = world.spawn((
                crate::water::Wake,
                Transform::from_xyz(at.x, tide(0.0) + 0.12, at.y)
                    .with_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2)),
                Visibility::default(),
                SailingShip {
                    voyage,
                    heading: 0.0,
                    last_time: -1.0,
                    in_port: false,
                },
            )).id();
            match (kind, &shapes) {
                (None, _) => {
                    world.entity_mut(ship).insert(WorldAssetRoot(template.clone()));
                }
                (Some(kind), Some(shapes)) => shapes.fit_out(world, ship, kind, true),
                (Some(_), None) => {
                    world.despawn(ship);
                }
            }
        }
        let Some(shapes) = shapes else { return };
        for berth in berths {
            let at = berth.at - origin;
            let place = Transform::from_xyz(at.x, tide(0.0), at.y).with_rotation(Quat::from_rotation_y(berth.heading - std::f32::consts::FRAC_PI_2));
            match berth.what {
                port::What::Ship(kind) => {
                    let ship = world.spawn((place, Visibility::default(), berth)).id();
                    shapes.fit_out(world, ship, kind, false);
                }
                port::What::Boat => {
                    world.spawn((place, Visibility::default(), berth, Mesh3d(shapes.boat.clone()), MeshMaterial3d(shapes.wood.clone())));
                }
                port::What::Stocks => {
                    // (the slip goes up, away from the water, and she stands on blocks)
                    let place = Transform { translation: Vec3::new(at.x, port::STOCKS.1, at.y), rotation: place.rotation * Quat::from_rotation_z(port::STOCKS.2), ..place };
                    world.spawn((place, Visibility::default(), Ashore, Mesh3d(shapes.stocks.clone()), MeshMaterial3d(shapes.wood.clone())));
                }
            }
        }
        world.insert_resource(Harbour { moorings, shapes: Arc::new(shapes) });
    });
}

/// The places of ships that come and go, and what a ship is made of.
#[derive(Resource)]
struct Harbour {
    moorings: Vec<port::Mooring>,
    shapes: Arc<Shapes>,
}

/// A ship of the village, or the foreign one, in the harbour: which it is, its place, and whether it is on its way in or out (and since when).
#[derive(Component, Debug)]
struct Guest {
    id: u32,
    place: usize,
    kind: Kind,
    moves: Option<(bool, f32)>,
    heading: Option<f32>,
    /// When the voyage began that it comes home from.
    from: Option<u64>,
}

type Parts = (Handle<Mesh>, Handle<Mesh>);

/// What every ship of the sea is put together from.
struct Shapes {
    ships: Vec<(Kind, [Parts; 4])>,
    oar: Handle<Mesh>,
    boat: Handle<Mesh>,
    stocks: Handle<Mesh>,
    plank: Handle<Mesh>,
    wood: Handle<StandardMaterial>,
    cloth: Handle<StandardMaterial>,
}

impl Shapes {
    fn new(world: &mut World, yard: Yard) -> Self {
        let mut images = world.resource_mut::<Assets<Image>>();
        let (planks, sails) = (images.add(yard.planks), images.add(yard.sails));
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        // (both sides show: the inside of the hull above the deck, and the back of a sail)
        let material = |picture, roughness| StandardMaterial {
            base_color_texture: Some(picture),
            perceptual_roughness: roughness,
            reflectance: 0.25,
            double_sided: true,
            cull_mode: None,
            ..default()
        };
        // (the sun shines through a sail)
        let canvas = StandardMaterial { diffuse_transmission: 0.45, ..material(sails, 0.95) };
        let (wood, cloth) = (materials.add(material(planks, 0.82)), materials.add(canvas));
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let ships = yard.ships.into_iter().map(|(kind, forms)| (kind, forms.map(|ship| (meshes.add(ship.wood), meshes.add(ship.cloth))))).collect();
        Self { ships, oar: meshes.add(yard.oar), boat: meshes.add(yard.boat), stocks: meshes.add(yard.stocks), plank: meshes.add(yard.plank), wood, cloth }
    }

    /// `sails`: whether it ever leaves the quay.
    fn fit_out(&self, world: &mut World, ship: Entity, kind: Kind, sails: bool) {
        let Some((_, forms)) = self.ships.iter().find(|(of, _)| *of == kind) else { return };
        for (k, (wood, cloth)) in forms.iter().enumerate() {
            let (near, furled) = (k % 2 == 0, k >= 2);
            if !furled && !sails {
                continue;
            }
            let form = world.spawn((Form { near, furled }, Transform::default(), Visibility::Hidden, ChildOf(ship))).id();
            world.spawn((Mesh3d(wood.clone()), MeshMaterial3d(self.wood.clone()), ChildOf(form)));
            world.spawn((Mesh3d(cloth.clone()), MeshMaterial3d(self.cloth.clone()), ChildOf(form)));
            if near && !furled && kind == Kind::Galley {
                for (place, (at, side)) in hulls::oars().enumerate() {
                    let row = (place / 2) as f32 * 0.05;
                    world.spawn((Oar(side, row), Mesh3d(self.oar.clone()), MeshMaterial3d(self.wood.clone()), NotShadowCaster, stroke(at, side, 0.0), ChildOf(form)));
                }
            }
        }
    }
}

/// How an oar lies at this moment of the stroke (in radians): through the water to the stern, and through the air to the bow.
fn stroke(at: Vec3, side: f32, beat: f32) -> Transform {
    let turned = if side > 0.0 { 0.0 } else { std::f32::consts::PI };
    // (the blade goes back while it is in the water)
    let (sweep, lift) = (beat.cos() * 0.34, (-beat.sin()).max(0.0) * 0.17);
    Transform::from_translation(at).with_rotation(Quat::from_rotation_y(turned + side * sweep) * Quat::from_rotation_x(-lift))
}

fn row(clock: Res<SceneMotion>, forms: Query<&InheritedVisibility, With<Form>>, mut oars: Query<(&Oar, &ChildOf, &mut Transform)>) {
    let time = clock.elapsed_seconds();
    for (&Oar(side, late), form, mut transform) in &mut oars {
        if forms.get(form.parent()).is_ok_and(|seen| seen.get()) {
            transform.set_if_neq(stroke(transform.translation, side, time * 2.1 - late));
        }
    }
}

/// Past this the haze hides a ship.
const SIGHT: f32 = 1350.0;
/// Up to here a ship of the sea has all its ropes and planks.
const NEAR: f32 = 280.0;

fn sail_ships(
    clock: Res<SceneMotion>,
    scene: Res<WorldScene>,
    camera: Option<Single<&GlobalTransform, With<Orbit>>>,
    mut ships: Query<(Entity, &mut SailingShip, &mut Transform, &mut Visibility)>,
    children: Query<&Children>,
    mut parts: Query<(&Name, &mut Transform), (Without<SailingShip>, Without<Mesh3d>)>,
) {
    let time = clock.elapsed_seconds();
    let origin = scene.ground().origin();
    let level = tide(time);
    let eye = camera.map(|camera| camera.translation().xz());
    for (entity, mut ship, mut transform, mut visibility) in &mut ships {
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
        ship.in_port = ship.voyage.route.along(ship.voyage.offset + time * ship.voyage.speed).1;
        let hidden = eye.is_some_and(|eye| eye.distance(point - origin) > SIGHT);
        visibility.set_if_neq(if hidden { Visibility::Hidden } else { Visibility::Inherited });
        if hidden {
            continue;
        }
        if elapsed > 0.0 || ship.last_time < 0.0 {
            let sway = ship.voyage.kind.map_or(1.0, Kind::sway);
            let wanted = direction.x.atan2(direction.y);
            let pi = std::f32::consts::PI;
            let turn = (wanted - ship.heading + pi).rem_euclid(2.0 * pi) - pi;
            // (it starts out along its course)
            ship.heading += if ship.last_time < 0.0 { turn } else { turn * (elapsed * 0.8 * sway).min(1.0) };
            ship.last_time = time;
            let point = point - origin;
            transform.translation = Vec3::new(
                point.x,
                level + if sway < 1.0 { 0.0 } else { 0.12 } + (time * 1.1 + phase).sin() * 0.08,
                point.y,
            );
            transform.rotation = Quat::from_euler(
                EulerRot::XYZ,
                (time * 0.9 + phase).sin() * 0.025 * sway,
                ship.heading - std::f32::consts::FRAC_PI_2,
                (time * 1.3 + phase).sin() * 0.035 * sway,
            );
        }
        if ship.voyage.kind.is_some() {
            continue;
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

/// What lies at the quays and at anchor only goes up and down with the water.
fn lie_still(
    clock: Res<SceneMotion>,
    camera: Option<Single<&GlobalTransform, With<Orbit>>>,
    mut ships: Query<(&port::Berth, &mut Transform, &mut Visibility), Without<Ashore>>,
    mut ashore: Query<(&Transform, &mut Visibility), With<Ashore>>,
) {
    let time = clock.elapsed_seconds();
    let level = tide(time);
    let eye = camera.map(|camera| camera.translation().xz());
    let seen = |at: Vec3, sight: f32| eye.is_none_or(|eye| eye.distance(at.xz()) < sight);
    for (berth, mut place, mut visibility) in &mut ships {
        let sight = if matches!(berth.what, port::What::Boat) { NEAR } else { SIGHT };
        let shown = seen(place.translation, sight);
        visibility.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
        if !shown {
            continue;
        }
        let (sway, phase) = (berth.sway(), berth.phase);
        place.translation.y = level + (time * 1.1 + phase).sin() * 0.05;
        place.rotation = Quat::from_rotation_y(berth.heading - std::f32::consts::FRAC_PI_2)
            * Quat::from_euler(EulerRot::XYZ, (time * 0.8 + phase).sin() * 0.012 * sway, 0.0, (time * 0.6 + phase).sin() * 0.008 * sway);
    }
    for (place, mut visibility) in &mut ashore {
        visibility.set_if_neq(if seen(place.translation, SIGHT * 0.7) { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// The number of the first foreign ship; the village's own go by the numbers of their names.
const FOREIGN_SHIPS: u32 = 1 << 20;
/// How fast ships come in and leave.
const PACE: f32 = 8.0;

/// Which ships of the village lie in the harbour or come home, and which foreign one is there; with when the voyage of
/// one at sea began and in how many ticks she is home.
fn guests(session: &Session) -> Vec<(u32, Kind, Option<(u64, u64)>)> {
    let world = session.world();
    let own = world.sea().ships.iter().enumerate().filter(|(i, _)| world.sea_comes_home(*i)).filter_map(|(_, ship)| {
        let away = ship.voyage.map(|voyage| (voyage.from, voyage.until.saturating_sub(world.tick())));
        Some((u32::from(ship.name), Kind::of(ship.kind)?, away))
    });
    let foreign = world.visitor().and_then(|visitor| Some((FOREIGN_SHIPS + visitor.no as u32, Kind::of(visitor.kind)?, None)));
    own.chain(foreign).collect()
}

/// The village's own ships and the foreign one: they lie in the harbour, sail out when they are sent, and are back at
/// their place when their voyage is over.
fn come_and_go(
    mut commands: Commands,
    (clock, ticks): (Res<SceneMotion>, Res<Time<Fixed>>),
    scene: Res<WorldScene>,
    session: Option<NonSend<Session>>,
    harbour: Option<Res<Harbour>>,
    camera: Option<Single<&GlobalTransform, With<Orbit>>>,
    mut ships: Query<(Entity, &mut Guest, &mut Transform, &mut Visibility)>,
    passing: Query<&SailingShip>,
    (mut known, mut look_again): (Local<Option<Vec<u32>>>, Local<f32>),
) {
    let (Some(session), Some(harbour)) = (session, harbour) else { return };
    let time = clock.elapsed_seconds();
    let origin = scene.ground().origin();
    let level = tide(time);
    let eye = camera.map(|camera| camera.translation().xz());
    let present = guests(&session);
    // (nobody sets out while there would be another ship in the way: every other second is soon enough to look)
    let looks = time >= *look_again || time + 2.0 < *look_again;
    if looks {
        *look_again = time + 2.0;
    }
    let under_way: Vec<(usize, Kind, bool, f32)> = ships.iter().filter_map(|(_, guest, ..)| guest.moves.map(|(inward, since)| (guest.place, guest.kind, inward, since))).collect();
    let clear = |place: usize, kind: Kind, inward: bool| {
        looks
            && port::clear(&harbour.moorings[place], kind, inward, PACE, |t| {
                let passing = passing.iter().map(|ship| &ship.voyage).filter_map(|voyage| {
                    let (at, way) = voyage.route.pose(voyage.offset + (time + t) * voyage.speed);
                    Some((voyage.kind?, at, way))
                });
                let others = under_way.iter().filter(|(other, ..)| *other != place).filter_map(|&(other, kind, inward, since)| {
                    let (at, way) = harbour.moorings[other].pose(inward, (time + t - since).max(0.0) * PACE)?;
                    Some((kind, at, way))
                });
                passing.chain(others).collect()
            })
    };
    // (one at a time: whoever sets out now is not among those under way yet)
    let mut sets_out = false;
    let mut taken = [false; port::FOREIGN + 1];
    let mut here = Vec::new();
    for (entity, mut guest, mut transform, mut visibility) in &mut ships {
        let mooring = &harbour.moorings[guest.place];
        let stays = present.iter().any(|(id, _, away)| *id == guest.id && away.is_none_or(|(from, _)| guest.from == Some(from)));
        if guest.moves.is_none() && !stays && !sets_out && clear(guest.place, guest.kind, false) {
            sets_out = true;
            guest.moves = Some((false, time));
        }
        let under_way = guest.moves.map(|(inward, since)| (inward, mooring.pose(inward, (time - since).max(0.0) * PACE)));
        let (at, way) = match under_way {
            Some((false, None)) => {
                commands.entity(entity).despawn();
                continue;
            }
            Some((_, Some(pose))) => pose,
            _ => {
                guest.moves = None;
                mooring.place()
            }
        };
        taken[guest.place] = true;
        here.push(guest.id);
        let wanted = way.x.atan2(way.y);
        let turn = guest.heading.map_or(0.0, |heading| (wanted - heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI);
        let heading = guest.heading.map_or(wanted, |heading| heading + turn * 0.06);
        guest.heading = Some(heading);
        let at = at - origin;
        let seen = eye.is_none_or(|eye| eye.distance(at) < SIGHT);
        visibility.set_if_neq(if seen { Visibility::Inherited } else { Visibility::Hidden });
        let (sway, phase) = (guest.kind.sway() * if guest.moves.is_some() { 1.0 } else { 0.4 }, guest.place as f32 * 2.3);
        transform.translation = Vec3::new(at.x, level + (time * 1.1 + phase).sin() * 0.06, at.y);
        transform.rotation = Quat::from_euler(
            EulerRot::XYZ,
            (time * 0.9 + phase).sin() * 0.025 * sway,
            heading - std::f32::consts::FRAC_PI_2,
            (time * 1.3 + phase).sin() * 0.035 * sway,
        );
    }
    // (who was away comes in from the sea; who is new, or was there when the game was opened, lies there at once)
    let own: Vec<u32> = session.world().sea().ships.iter().map(|ship| u32::from(ship.name)).collect();
    for (id, kind, away) in present {
        let foreign = id >= FOREIGN_SHIPS;
        let place = if foreign { (!taken[port::FOREIGN]).then_some(port::FOREIGN) } else { (0..port::FOREIGN).find(|&place| !taken[place]) };
        let Some(place) = place.filter(|_| !here.contains(&id)) else { continue };
        let sails = harbour.moorings[place].way_in() / PACE;
        let left = away.map(|(_, left)| left as f32 * ticks.timestep().as_secs_f32());
        if left.is_some_and(|left| left > sails) {
            continue;
        }
        taken[place] = true;
        let moves = match (&*known, left) {
            (None, left) => left.map(|left| (true, time - (sails - left))),
            (Some(known), left) if left.is_some() || foreign || known.contains(&id) => {
                if sets_out || !clear(place, kind, true) {
                    continue;
                }
                sets_out = true;
                Some((true, time))
            }
            _ => None,
        };
        let guest = Guest { id, place, kind, moves, heading: None, from: away.map(|(from, _)| from) };
        let shapes = harbour.shapes.clone();
        commands.queue(move |world: &mut World| {
            let ship = world.spawn((guest, Transform::default(), Visibility::Hidden)).id();
            shapes.fit_out(world, ship, kind, true);
        });
    }
    if known.as_ref() != Some(&own) {
        *known = Some(own);
    }
}

/// Shows the form of each ship that fits how far it is, and whether it is under sail.
fn dress(
    camera: Option<Single<&GlobalTransform, With<Orbit>>>,
    ships: Query<(&Transform, Option<&SailingShip>, Option<&Guest>)>,
    mut forms: Query<(&Form, &ChildOf, &mut Visibility)>,
) {
    let eye = camera.map(|camera| camera.translation().xz());
    for (form, ship, mut visibility) in &mut forms {
        let Ok((at, sailing, guest)) = ships.get(ship.parent()) else { continue };
        let near = eye.is_some_and(|eye| at.translation.xz().distance(eye) < NEAR);
        let furled = sailing.is_none_or(|ship| ship.in_port) && guest.is_none_or(|guest| guest.moves.is_none());
        visibility.set_if_neq(if form.near == near && form.furled == furled { Visibility::Inherited } else { Visibility::Hidden });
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
                who: 21 + i as u8 * 40,
                wear: [Wear::Jerkin, Wear::Plain, Wear::Plain][i % 3],
                ..default()
            },
            scale: 0.95,
            ..default()
        })
}

/// The crew of a ship of the sea, each at their own place.
fn hands(kind: Kind, ship: &Transform, time: f32) -> impl Iterator<Item = Draw> {
    let forward = ship.rotation * Vec3::X;
    let yaw = forward.x.atan2(forward.z);
    let ship = *ship;
    kind.crew().into_iter().enumerate().map(move |(i, (at, look))| {
        let rows = kind == Kind::Galley && look.tool == 0 && at.x.abs() < 12.0;
        Draw {
            at: ship.transform_point(at),
            // (who rows looks to the stern)
            yaw: if rows { yaw + std::f32::consts::PI } else { yaw + [0.0, 0.9, -1.3, 2.4, 0.3][i % 5] },
            pose: if rows { Pose::Sit } else { Pose::Idle },
            phase: time + i as f32,
            look,
            scale: 1.0,
            ..default()
        }
    })
}

fn man_the_deck(
    clock: Res<SceneMotion>,
    orbit: Option<Single<&Orbit>>,
    ships: Query<(&Transform, &SailingShip)>,
    berths: Query<(&Transform, &port::Berth)>,
    guests: Query<(&Transform, &Guest)>,
    mut crowd: ResMut<Crowd>,
) {
    // As far as other people are drawn (`crowdView` of main.ts).
    let (centre, near) = orbit.map_or((Vec2::ZERO, f32::MAX), |orbit| {
        let near = (orbit.distance() * 1.7 + 50.0).max(90.0);
        (orbit.centre().xz(), near)
    });
    for (at, ship) in &ships {
        if at.translation.xz().distance(centre) < near {
            match ship.voyage.kind {
                Some(kind) => crowd.people.extend(hands(kind, at, clock.elapsed_seconds())),
                None => crowd.people.extend(crew(at, clock.elapsed_seconds())),
            }
        }
    }
    for (at, berth) in &berths {
        if let port::What::Ship(kind) = berth.what
            && at.translation.xz().distance(centre) < near
        {
            // (nobody rows in the harbour)
            crowd.people.extend(hands(kind, at, clock.elapsed_seconds()).filter(|hand| hand.pose != Pose::Sit));
        }
    }
    for (at, guest) in &guests {
        if at.translation.xz().distance(centre) < near {
            let rows = guest.moves.is_some();
            crowd.people.extend(hands(guest.kind, at, clock.elapsed_seconds()).filter(|hand| rows || hand.pose != Pose::Sit));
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
                kind: None,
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
        straighten(&leg, mask, side, &mut path);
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

/// Adds a way from cell to cell to `path`, with only the cells where it has to bend.
fn straighten(leg: &[usize], mask: &[bool], side: usize, path: &mut Vec<usize>) {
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
        let mut voyages = PendingShips::new(24_718_116_680_949).0.join().unwrap().0;
        assert!(voyages.len() > 10, "no ships on the sea");
        voyages.truncate(10); // (those of the sea come after the ten of the lakes)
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
