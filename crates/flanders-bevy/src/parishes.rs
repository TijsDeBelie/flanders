//! What stands beside the boundary stone of a territory that was brought to the faith (game-core's faith.rs): a wooden
//! cross where a priest has preached, then a wayside shrine, and at last a small church. In the last part of his errand the
//! priest himself stands at the stone, and people of the land listen to him.

use bevy::{gltf::Gltf, light::NotShadowCaster, prelude::*};

use crate::{
    barriers::{Barriers, Standing},
    building_shapes,
    camera::Orbit,
    figure::{Crowd, Draw, FillCrowd, Geo, Look, Pose, hat, tool},
    scene::{NativeBuildingLibrary, WorldScene},
    session::Session,
    territories,
    wardrobe::{self, Wear},
};

pub(crate) struct ParishPlugin;

impl Plugin for ParishPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Open>().add_systems(Startup, prepare).add_systems(Update, ((raise, by_distance).chain(), preach.in_set(FillCrowd)));
    }
}

/// How far from the stone each of the three stands (the trees leave a glade of nine metres round it).
const AWAY: [f32; 3] = [2.4, 3.4, 5.2];
/// Past this the church is not drawn.
const SIGHT: f32 = 620.0;

#[derive(Component)]
struct Hallowed;

/// A church, and where it is.
#[derive(Component)]
struct Church(Vec3);

/// What stands beside a stone, and where.
#[derive(Clone, Copy, PartialEq)]
struct Sight {
    stone: Vec2,
    at: Vec3,
    level: u8,
}

/// The territories a priest is on his way to where the stone still stands free.
#[derive(Resource, Default)]
struct Open(Vec<usize>);

#[derive(Resource)]
struct ParishArt {
    painted: Handle<StandardMaterial>,
    cross: Handle<Mesh>,
    shrine: Handle<Mesh>,
}

/// A cross of two beams, standing on the ground.
fn beams(tall: f32, wide: f32, thick: f32, hex: u32) -> Geo {
    Geo::boxed(Vec3::new(thick, tall + 0.6, thick), hex, Vec3::Y * (tall * 0.5 - 0.3))
        .with(Geo::boxed(Vec3::new(wide, thick, thick * 0.9), hex, Vec3::Y * tall * 0.72))
}

fn cross() -> Geo {
    let stones = [(0.42, 0.1), (-0.36, 0.3), (0.12, -0.44), (-0.2, -0.36), (0.3, 0.42)];
    stones.iter().fold(beams(2.7, 1.35, 0.17, 0x5d4730), |all, &(x, z)| {
        all.with(Geo::sphere(0.27, 6, 4, 0x635f56).moved(Vec3::new(x, 0.02, z)))
    })
}

/// A pillar with a niche, a roof of slate and a gilded cross; a candle burns before the saint. It looks to -z.
fn shrine() -> Geo {
    const STONE: u32 = 0x8b8474;
    const TRIM: u32 = 0x9d9583;
    const SLATE: u32 = 0x4c525a;
    let block = |x: f32, y: f32, z: f32, up: f32, hex: u32| Geo::boxed(Vec3::new(x, y, z), hex, Vec3::Y * (up + y * 0.5));
    // (the niche: a back, two sides and a lintel round a dark hollow)
    let niche = Geo::boxed(Vec3::new(1.0, 1.15, 0.2), STONE, Vec3::new(0.0, 2.17, 0.34))
        .with(Geo::boxed(Vec3::new(0.2, 1.15, 0.7), STONE, Vec3::new(-0.42, 2.17, 0.0)))
        .with(Geo::boxed(Vec3::new(0.2, 1.15, 0.7), STONE, Vec3::new(0.42, 2.17, 0.0)))
        .with(Geo::boxed(Vec3::new(0.66, 1.1, 0.04), 0x3a4d6e, Vec3::new(0.0, 2.17, 0.22)));
    let saint = Geo::cylinder(0.1, 0.17, 0.62, 8, 0x8b3a34)
        .moved(Vec3::new(0.0, 1.95, 0.02))
        .with(Geo::sphere(0.1, 8, 6, 0xe2c19c).moved(Vec3::new(0.0, 2.36, 0.02)))
        .with(Geo::cylinder(0.16, 0.16, 0.02, 10, 0xe0b34c).turned(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)).moved(Vec3::new(0.0, 2.38, 0.09)));
    let candle = |x: f32| {
        Geo::cylinder(0.03, 0.03, 0.16, 6, 0xf0e8cf).moved(Vec3::new(x, 1.7, -0.24)).with(Geo::sphere(0.035, 6, 4, 0xffd27a).moved(Vec3::new(x, 1.82, -0.24)))
    };
    let (front, back, eave, ridge) = (-0.48, 0.56, 2.86, 3.5);
    let corner = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
    let slope = |side: f32| {
        let (a, b, c, d) = (corner(side * 0.68, eave, front), corner(side * 0.68, eave, back), corner(0.0, ridge, back), corner(0.0, ridge, front));
        if side > 0.0 { [[a, d, c], [a, c, b]] } else { [[a, c, d], [a, b, c]] }
    };
    let (left, right) = (slope(-1.0), slope(1.0));
    let gable = |z: f32| [corner(-0.62, eave, z), corner(0.62, eave, z), corner(0.0, ridge - 0.06, z)];
    let turned = |[a, b, c]: [Vec3; 3]| [b, a, c];
    let roof = Geo::triangles(&[left[0], left[1], right[0], right[1]], SLATE)
        .with(Geo::triangles(&[turned(left[0]), turned(left[1]), turned(right[0]), turned(right[1])], 0x33302c))
        .with(Geo::triangles(&[gable(front + 0.08), turned(gable(front + 0.08)), gable(back - 0.08), turned(gable(back - 0.08))], TRIM));
    let flowers = [(0.62, -0.5, 0xc8503f_u32), (-0.55, -0.6, 0xe0c24a), (0.2, -0.74, 0xd9d3e8), (-0.16, -0.7, 0xb84f7a)];
    let flowers = flowers.iter().fold(Geo::default(), |all, &(x, z, hex)| {
        all.with(Geo::sphere(0.13, 6, 4, 0x4d6a35).moved(Vec3::new(x, 0.12, z))).with(Geo::sphere(0.08, 6, 4, hex).moved(Vec3::new(x, 0.24, z - 0.02)))
    });
    block(1.7, 1.0, 1.7, -0.7, 0x6b675d)
        .with(block(1.25, 0.22, 1.1, 0.3, TRIM))
        .with(block(0.86, 1.0, 0.7, 0.5, STONE))
        .with(block(1.16, 0.14, 0.98, 1.48, TRIM))
        .with(niche)
        .with(saint)
        .with(candle(-0.2))
        .with(candle(0.2))
        .with(block(1.14, 0.14, 0.96, 2.74, TRIM))
        .with(roof)
        .with(beams(0.62, 0.36, 0.07, 0xd9b45a).moved(Vec3::Y * (ridge - 0.02)))
        .with(flowers)
}

fn prepare(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    commands.insert_resource(ParishArt {
        painted: materials.add(StandardMaterial { perceptual_roughness: 0.9, ..default() }),
        cross: meshes.add(cross().mesh()),
        shrine: meshes.add(shrine().mesh()),
    });
}

/// The most level place at this distance from a stone, with its height: away from the water, and of two alike the southern one,
/// where the light is. Nothing that somebody built may be in the way.
fn site(ground: &crate::terrain::Ground, stone: Vec2, away: f32, wide: f32, built: &[(Vec2, f32)]) -> Option<(Vec2, f32)> {
    let places = (0..8).filter_map(|k| {
        let way = Vec2::from_angle(std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::TAU / 8.0);
        let at = stone + way * away;
        if built.iter().any(|(on, radius)| on.distance(at) < radius + wide + 0.8) {
            return None;
        }
        let heights: Option<Vec<f32>> = [Vec2::ZERO, Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y].iter().map(|&side| ground.height_afar(at + side * wide)).collect();
        let heights = heights?;
        let (low, high) = heights.iter().fold((f32::MAX, f32::MIN), |(low, high), &h| (low.min(h), high.max(h)));
        (low > 0.4).then_some((high - low + k.min(8 - k) as f32 * 0.04, at, low))
    });
    places.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, at, low)| (at, low))
}

/// How far each territory that has been seen was brought to the faith, by whichever village went farthest.
fn hallowed(session: &Session) -> Vec<(usize, Vec2, u8)> {
    let world = session.world();
    let mut found: Vec<(usize, u8)> = Vec::new();
    for village in session.rivals().iter().map(|rival| &*rival.world).chain([world]) {
        for &(j, level) in &village.faith().parishes {
            match found.iter_mut().find(|(other, _)| *other == usize::from(j)) {
                Some((_, most)) => *most = level.max(*most),
                None => found.push((usize::from(j), level)),
            }
        }
    }
    found.sort_unstable();
    let (stones, explored) = (territories::stones(world), world.explored_flat());
    let seen = found.into_iter().filter_map(|(j, level)| Some((j, *stones.get(j)?, level)));
    seen.filter(|(_, at, _)| crate::map_art::is_explored(&explored, *at)).collect()
}

fn raise(
    mut commands: Commands,
    scene: Res<WorldScene>,
    session: Option<NonSend<Session>>,
    art: Res<ParishArt>,
    library: Option<Res<NativeBuildingLibrary>>,
    models: Res<Assets<Gltf>>,
    old: Query<Entity, With<Hallowed>>,
    (mut open, mut standing): (ResMut<Open>, ResMut<Standing>),
    mut looked: Local<Option<(u64, usize)>>,
    mut shown: Local<(Vec<Sight>, Vec2, bool)>,
) {
    let Some(session) = session.filter(|session| session.is_village()) else { return };
    // (at once when a priest of the village has done his work, and now and then for the others)
    let done = session.world().faith().parishes.iter().map(|&(_, level)| usize::from(level)).sum::<usize>();
    let now = (session.world().tick() / 4, done);
    let ground = scene.ground();
    let church = library.and_then(|library| models.get(&library.0)).and_then(|models| models.named_scenes.get("building-17-0-0-0-0-kit-1").cloned());
    if *looked == Some(now) && shown.1 == ground.origin() && shown.2 == church.is_some() {
        return;
    }
    *looked = Some(now);
    let built = territories::built(&session);
    // (in the coordinates of the scene, like the ground)
    let around: Vec<(Vec2, f32)> = built.iter().map(|&(at, radius)| (at - ground.origin(), radius)).collect();
    let stones = territories::stones(session.world());
    open.0 = session.world().faith().missions.iter().map(|mission| usize::from(mission.shire)).filter(|&j| stones.get(j).is_some_and(|&stone| !territories::built_over(&built, stone))).collect();
    let sights = hallowed(&session).into_iter().filter(|(_, stone, _)| !territories::built_over(&built, *stone)).filter_map(|(_, stone, level)| {
        let (stone, level) = (stone - ground.origin(), level.clamp(1, 3));
        let step = usize::from(level) - 1;
        let (at, height) = site(ground, stone, AWAY[step], [0.4, 0.8, 3.0][step], &around)?;
        Some(Sight { stone, at: Vec3::new(at.x, height, at.y), level })
    });
    let wanted = (sights.collect::<Vec<_>>(), ground.origin(), church.is_some());
    if *shown == wanted {
        return;
    }
    for entity in &old {
        commands.entity(entity).despawn();
    }
    standing.holy = Barriers::default();
    standing.changes += 1;
    for &Sight { stone, at, level } in &wanted.0 {
        // (they all look towards the stone, where people gather)
        let to = stone - at.xz();
        let turn = (-to.x).atan2(-to.y);
        let facing = Quat::from_rotation_y(turn);
        match (&church, level) {
            (Some(church), 3) => {
                // (its doors are at the end of its own x)
                let turn = turn + std::f32::consts::FRAC_PI_2;
                let place = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(turn));
                if let Some(shape) = building_shapes::shape(17, 0, None) {
                    standing.holy.building(at.xz(), turn, at.y, shape);
                }
                commands.spawn((
                    Hallowed,
                    Church(at),
                    WorldAssetRoot(church.clone()),
                    crate::building_surfaces::BuildingShell::at(at.xz()).occupied(true),
                    place,
                    Visibility::Hidden,
                ));
            }
            _ => {
                let mesh = if level == 1 { &art.cross } else { &art.shrine };
                standing.holy.block_of(at.xz(), turn, Vec2::splat(if level == 1 { 0.32 } else { 0.82 }));
                let mut put = commands.spawn((Hallowed, Mesh3d(mesh.clone()), MeshMaterial3d(art.painted.clone()), Transform::from_translation(at).with_rotation(facing)));
                if level == 1 {
                    put.insert(NotShadowCaster);
                }
            }
        }
    }
    *shown = wanted;
}

/// From this part of his errand on the priest is there, and nearer than this it is drawn.
const THERE: f32 = 0.7;
const WATCHED: f32 = 170.0;

/// The priest at the stone and those who listen, in a half circle before him.
fn preach(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    open: Res<Open>,
    camera: Option<Single<&GlobalTransform, With<Orbit>>>,
    time: Res<crate::simclock::SimClock>,
    mut crowd: ResMut<Crowd>,
) {
    let (Some(session), Some(camera)) = (session.filter(|session| session.is_village()), camera) else { return };
    let world = session.world();
    let missions = &world.faith().missions;
    if missions.is_empty() {
        return;
    }
    let (ground, now, clock) = (scene.ground(), world.tick(), time.elapsed_secs());
    let stones = territories::stones(world);
    for mission in missions {
        let part = now.saturating_sub(mission.from) as f32 / mission.until.saturating_sub(mission.from).max(1) as f32;
        let Some(&stone) = stones.get(usize::from(mission.shire)).filter(|_| part >= THERE && open.0.contains(&usize::from(mission.shire))) else { continue };
        let stone = stone - ground.origin();
        if camera.translation().xz().distance(stone) > WATCHED {
            continue;
        }
        let mut stand = |at: Vec2, to: Vec2, pose: Pose, phase: f32, look: Look| {
            let Some(height) = ground.height_afar(at) else { return };
            let way = to - at;
            crowd.people.push(Draw { at: Vec3::new(at.x, height, at.y), yaw: way.x.atan2(way.y), pose, phase, look, scale: 1.0, ..default() });
        };
        // (he lifts his arms now and then)
        let priest = stone + Vec2::new(1.5, 0.9);
        let lifted = (clock * 0.35).sin() > 0.55;
        let habit = Look { body: 0x2f2a27, legs: 0x2a2522, skin: 0xd2a07c, hat: Some(hat::HOOD), cap: 0x26221f, tool: if lifted { 0 } else { tool::STAFF }, dress: true, wear: Wear::Habit, who: 71, ..default() };
        let front = Vec2::new(0.35, 1.0).normalize();
        stand(priest, priest + front, if lifted { Pose::Cheer } else { Pose::Idle }, clock, habit);
        for k in 0..6_u32 {
            let turn = (k as f32 - 2.5) * 0.36;
            let at = priest + Vec2::from_angle(turn).rotate(front) * (3.0 + (k * 7 % 3) as f32 * 0.55);
            let who = 31 + k as u8 * 17;
            let look = wardrobe::townsfolk(k % 3 == 0, k == 4, who, |question| (f32::from(who) * 0.137 + question * 0.291).fract());
            stand(at, priest, Pose::Idle, clock + k as f32 * 1.7, look);
        }
    }
}

fn by_distance(camera: Option<Single<(&GlobalTransform, &Orbit)>>, mut churches: Query<(&Church, &mut Visibility)>) {
    let Some(camera) = camera else { return };
    let eye = camera.0.translation();
    for (Church(at), mut visibility) in &mut churches {
        let shown = eye.distance(*at) < SIGHT;
        visibility.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_territory_shows_how_far_the_faith_has_come() {
        let mut world = game_core::World::new(1337, 0, 0);
        for stone in territories::stones(&world) {
            world.reveal(stone.x, stone.y, 60.0);
        }
        let mut session = Session::new(world, None);
        assert!(hallowed(&session).is_empty());
        session.show_faith();
        let levels: Vec<u8> = hallowed(&session).iter().map(|(.., level)| *level).collect();
        let mut sorted = levels.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, [1, 2, 3], "a cross, a shrine and a church: {levels:?}");
    }
}
