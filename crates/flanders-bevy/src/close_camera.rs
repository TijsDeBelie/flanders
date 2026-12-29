use bevy::{
    input::mouse::AccumulatedMouseMotion,
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

use game_core::{WallPiece, WallSegment, World};

use crate::{
    barriers::{Barriers, Standing},
    camera::Orbit,
    forest::Forest,
    photo::Photo,
    scene::WorldScene,
    session::Session,
    terrain::Ground,
    ui_fonts::UiFonts,
    villagers::{Roster, Village},
};
use aboard::Offer;
use riding::Heard;

pub(crate) use aboard::Boarding;

mod aboard;
mod body;
mod riding;
mod shooting;

pub(crate) struct CloseCameraPlugin;

impl Plugin for CloseCameraPlugin {
    fn build(&self, app: &mut App) {
        crate::building_shapes::prepare();
        app.init_resource::<CloseCamera>()
            .init_resource::<Standing>()
            .init_resource::<StartWalking>()
            .add_systems(
                PreUpdate,
                mode.after(crate::key_bindings::BindingsInput)
                    .after(crate::menu::escape)
                    .before(crate::construction::ConstructionInput),
            )
            // (after the villagers have walked: where the one who is followed stands now)
            .add_systems(Update, (travel, show_bar).chain().after(crate::villagers::walk).after(crate::ships::ShipsLie))
            .add_systems(
                Update,
                (glide, aboard::draw_veil)
                    .chain()
                    .after(travel)
                    .after(crate::camera::orbit)
                    .before(crate::camera::sample_benchmark),
            )
            .add_systems(Update, (shooting::settle, shooting::draw).chain().after(glide).after(travel))
            .add_systems(Update, (body::draw, riding::draw).chain().in_set(crate::figure::FillCrowd).after(travel));
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    #[default]
    Strategy,
    Walk,
    /// Behind somebody who is followed.
    Behind,
    Eyes,
}

#[derive(Clone, Copy)]
enum Subject {
    Villager,
    Soldier(usize),
}

/// The camera on its way down to the ground, or back up again.
struct Glide {
    from: Transform,
    /// The width of the view at the start and at the end.
    lens: [f32; 2],
    gone: f32,
    long: f32,
    down: bool,
}

impl Glide {
    /// There, but for a hand's breadth: from here on the own body is in sight.
    fn lands(&self) -> bool {
        self.gone > self.long * 0.97
    }

    /// How much of the way it has gone, along the ground and up or down. It goes down straight at the end, and up
    /// straight at the start: past the roofs, not through them.
    fn part(&self) -> [f32; 2] {
        let t = (self.gone / self.long).clamp(0.0, 1.0);
        let along = |from: f32, to: f32| {
            let t = ((t - from) / (to - from)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        if self.down { [along(0.0, 0.72), along(0.12, 1.0)] } else { [along(0.28, 1.0), along(0.0, 0.88)] }
    }

    /// Where the camera is on its way to `goal`.
    fn place(&self, goal: &Transform) -> Transform {
        let [aside, down] = self.part();
        let (from, to) = (self.from.translation, goal.translation);
        let at = from.lerp(to, aside).with_y(from.y.lerp(to.y, down));
        Transform::from_translation(at).with_rotation(self.from.rotation.slerp(goal.rotation, (aside + down) * 0.5))
    }
}

/// How long the way down takes, and the way up, in seconds.
const DOWN: f32 = 1.0;
const UP: f32 = 0.8;
/// What is farther off than this is not flown to: the screen goes dark for a moment.
const FAR: f32 = 420.0;
const DARK: f32 = 0.7;

#[derive(Resource, Default)]
pub(crate) struct CloseCamera {
    view: View,
    subject: Option<Subject>,
    /// The villager was chosen by this view, not from the list, so nobody is followed any more once it ends.
    picked: bool,
    /// Just set down: a good place to stand is still to be found.
    arriving: bool,
    /// Something to tell above the bar, and for how much longer.
    note: Option<(&'static str, f32)>,
    /// How long somebody has been walking against something.
    pushing: f32,
    yaw: f32,
    pitch: f32,
    floor: Vec3,
    gait: f32,
    /// How far back the camera behind somebody stands, from 0 to 1: less when something is in between.
    back: f32,
    old_lens: Option<(f32, f32)>,
    previous_cursor: Option<(CursorGrabMode, bool)>,
    riding: riding::Riding,
    aboard: aboard::Aboard,
    shooting: shooting::Shooting,
    /// The shooting at the popinjay begins now.
    shoots_first: bool,
    glide: Option<Glide>,
    /// (for a picture of it)
    held: Option<f32>,
    /// How much longer the screen stays dark, in seconds.
    dark: f32,
    /// How high the eyes are: they follow steps and slopes softly.
    eyes: f32,
    /// Started with `--walk`: the view also updates in a window that has no focus (captures).
    unattended: bool,
    /// How far a film has turned the head (`turn_head`).
    turned: f32,
}

/// `--walk`: start on foot at the middle of the village, or beside it by `offset` (`--focus-offset`), for captures and
/// checks of the first-person view.
#[derive(Resource, Default)]
pub(crate) struct StartWalking {
    pub on: bool,
    pub offset: Vec2,
    pub ride: Option<Ride>,
    /// `--glide`: the camera stays where it is so many seconds after the start of its way down.
    pub glide: Option<f32>,
    /// `--look`: so far up or down, as an angle.
    pub look: f32,
    /// `--aboard`, or the button on the page of the harbour.
    pub aboard: Option<Boarding>,
    /// The button of the popinjay on the page of the fair.
    pub shoots: bool,
}

/// `--ride still|go|behind|beside`: on horseback at once, standing, going straight on, that seen from behind, or standing
/// and seen from the side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ride {
    Still,
    Go,
    Behind,
    Beside,
}

impl Ride {
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name {
            "still" => Some(Self::Still),
            "go" => Some(Self::Go),
            "behind" => Some(Self::Behind),
            "beside" => Some(Self::Beside),
            _ => None,
        }
    }
}

pub(crate) fn strategy_controls(
    close: Res<CloseCamera>,
    photo: Res<Photo>,
    gallery: Option<Res<crate::landmarks::LandmarkShot>>,
) -> bool {
    !close.active() && !photo.on && gallery.is_none()
}

impl CloseCamera {
    /// Where the player stands, while walking about.
    pub(crate) fn feet(&self) -> Option<Vec3> {
        self.active().then_some(self.floor)
    }

    pub(crate) fn on_horseback(&self) -> bool {
        self.active() && self.riding.on
    }

    /// Looks so far to the left of where they looked at first, and so far up.
    pub(crate) fn turn_head(&mut self, left: f32, up: f32) {
        self.yaw += left - std::mem::replace(&mut self.turned, left);
        self.pitch = up;
    }

    /// Where somebody stands on the deck of a ship, in the ship's own axes.
    pub(crate) fn on_deck(&self) -> Option<Vec3> {
        self.active().then(|| self.aboard.place()).flatten()
    }

    pub(crate) fn active(&self) -> bool {
        self.view != View::Strategy
    }

    /// The view in words, for a report: which it is, whom it follows, and where it stands on the map.
    pub(crate) fn describe(&self, origin: Vec2) -> String {
        let whom = match self.subject {
            Some(Subject::Villager) => ", a villager",
            Some(Subject::Soldier(_)) => ", a soldier",
            None if self.riding.on => ", on horseback",
            None if self.aboard.active() => ", aboard a ship",
            None => "",
        };
        let at = self.floor.xz() + origin;
        match self.view {
            View::Strategy => "from above".into(),
            view => format!("{view:?}{whom} at {:.1}, {:.1} (height {:.1}), looks {:.2} round and {:.2} up", at.x, at.y, self.floor.y, self.yaw, self.pitch),
        }
    }

    /// Nobody is followed any more by this view.
    fn let_go(&mut self, roster: &mut Roster) {
        self.subject = None;
        if std::mem::take(&mut self.picked) {
            roster.follow = None;
        }
    }
}

#[derive(Component)]
struct WalkUi;

/// How far off somebody may be to be followed, at least.
const COMPANY: f32 = 150.0;
const NOBODY: &str = "Nobody is near enough to follow.";
const NO_MAST: &str = "There is no room for the mast of the popinjay. Send an archer instead.";
const SHUT: &str = "This gate is shut. You can open it from above.";
/// How long a note stays, in seconds.
const NOTE: f32 = 4.0;

/// The windows that lie over the game. On foot they are not in sight, so when one opens the walk ends.
#[derive(bevy::ecs::system::SystemParam)]
struct Windows<'w> {
    help: Res<'w, crate::help::HelpState>,
    menu: Res<'w, crate::construction::ConstructionMenu>,
    settings: Res<'w, crate::settings::SettingsScreen>,
    game_menu: Res<'w, crate::menu::GameMenu>,
    confirm: Res<'w, crate::confirm::Confirm>,
    layers: Res<'w, crate::map_layers::Layers>,
    together: Res<'w, crate::together::Together>,
}

impl Windows<'_> {
    fn open(&self) -> bool {
        self.help.is_open()
            || self.menu.is_open()
            || self.settings.is_open()
            || self.game_menu.is_open()
            || self.confirm.is_open()
            || self.layers.map
            || self.together.is_open()
    }
}

#[allow(clippy::too_many_arguments)]
fn mode(
    session: Option<NonSendMut<Session>>,
    scene: Res<WorldScene>,
    keys: Res<crate::key_bindings::StrategyKeys>,
    photo: Res<Photo>,
    gallery: Option<Res<crate::landmarks::LandmarkShot>>,
    windows: Windows,
    village: Option<Res<Village>>,
    mut close: ResMut<CloseCamera>,
    mut roster: ResMut<Roster>,
    mut camera: Single<(&mut Orbit, &Transform, &mut Projection, &Camera, &GlobalTransform), With<Camera3d>>,
    mut cursor: Option<Single<(&Window, &mut CursorOptions), With<PrimaryWindow>>>,
    mut start_walking: ResMut<StartWalking>,
    mut edges: Query<&mut crate::colour_grade::Edges, With<Camera3d>>,
    popinjay: Res<crate::great_fair::Popinjay>,
) {
    let Some(mut session) = session else {
        return;
    };
    let was_active = close.active();
    let mut offset = Vec2::ZERO;
    if std::mem::take(&mut start_walking.on) {
        offset = start_walking.offset;
        close.view = View::Walk;
        close.unattended = true;
        close.riding.staged = start_walking.ride;
        close.held = start_walking.glide;
        close.pitch = start_walking.look;
    }
    if let Some(ship) = start_walking.aboard.take() {
        close.view = View::Walk;
        close.aboard.wanted = Some(ship);
    }
    // (the fair is put up once one comes near)
    if start_walking.shoots && (popinjay.place.is_some() || popinjay.no_room) {
        start_walking.shoots = false;
        if popinjay.no_room {
            session.tell(NO_MAST.into(), crate::news::Tone::Info);
        } else {
            close.view = View::Walk;
            close.shoots_first = true;
        }
    }
    let ends = photo.on || gallery.is_some() || windows.open() || keys.just_pressed(KeyCode::Escape);
    if ends {
        // (a walk always ends here, whatever lies over the game)
        close.view = View::Strategy;
    } else if keys.just_pressed(KeyCode::KeyF) && (was_active || !windows.help.captures_input()) {
        let shifted = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        let rides = close.rides().is_some();
        if rides && shifted {
            close.riding.outside = !close.riding.outside;
        }
        let wanted = match (close.view, shifted) {
            (View::Walk, true) if rides => View::Walk,
            (View::Strategy, false) => View::Walk,
            (View::Strategy | View::Walk | View::Eyes, true) => View::Behind,
            (View::Behind, true) => View::Eyes,
            _ => View::Strategy,
        };
        if wanted == View::Eyes {
            close.yaw = 0.0;
            close.pitch = 0.0;
        }
        if wanted == View::Behind && close.subject.is_none() {
            let (middle, reach) = if was_active {
                (close.floor.xz(), COMPANY)
            } else {
                (camera.0.centre().xz(), camera.0.distance().max(COMPANY))
            };
            let middle = middle + scene.ground().origin();
            if let Some(index) = nearest_soldier(session.world(), middle, reach) {
                close.subject = Some(Subject::Soldier(index));
            } else {
                if roster.follow.is_none() && !roster.sheltering {
                    roster.follow = village.as_ref().and_then(|village| nearest(village.everyone().map(|(id, _, at)| (id, at)), middle, reach));
                    close.picked = roster.follow.is_some();
                }
                close.subject = roster.follow.filter(|_| !roster.sheltering).map(|_| Subject::Villager);
            }
        }
        if wanted != View::Behind || close.subject.is_some() {
            close.view = wanted;
        } else if was_active {
            close.note = Some((NOBODY, NOTE));
        } else {
            session.tell(NOBODY.into(), crate::news::Tone::Info);
        }
    } else if was_active && keys.just_pressed(KeyCode::Space) && !session.is_replay() {
        let running = session.is_running();
        session.set_running(!running);
    }
    if close.view != View::Walk {
        close.riding.leave();
        close.aboard.leave();
        close.shooting.leave();
        close.shoots_first = false;
    }
    if photo.on
        && let (Some(glide), Projection::Perspective(lens)) = (close.glide.take(), &mut *camera.2)
    {
        lens.fov = glide.lens[1];
    }
    if close.active() == was_active {
        return;
    }
    // On foot the screen edges stay clear: the strategy view's warm vignette would read as a dark band over the ground.
    for mut edges in &mut edges {
        edges.intensity = if close.active() { 0.08 } else { 0.34 };
    }
    let calm = (!close.unattended || close.held.is_some()) && !photo.on && gallery.is_none();
    let seen = if let Projection::Perspective(lens) = &*camera.2 { lens.fov } else { WIDE };
    // (whoever turns back halfway)
    let own = close.lens(seen);
    let down = close.active();
    close.glide = calm.then(|| Glide { from: *camera.1, lens: [seen; 2], gone: 0.0, long: if down { DOWN } else { UP }, down });
    if close.active() {
        let middle = camera.0.centre().xz();
        // Where the pointer is, that is where one wants to go; else in the middle of the view.
        let pointed = cursor
            .as_ref()
            .filter(|_| calm && !windows.menu.captures_input())
            .and_then(|cursor| cursor.0.cursor_position())
            .and_then(|at| camera.3.viewport_to_world(camera.4, at).ok())
            .and_then(|ray| spot_under(ray, scene.ground()))
            .filter(|at| at.distance(middle) < camera.0.distance() * 2.5);
        let start = pointed.unwrap_or(middle) + offset;
        close.floor = Vec3::new(start.x, camera.0.centre().y, start.y);
        close.arriving = true;
        close.note = None;
        close.yaw = camera.1.rotation.to_euler(EulerRot::YXZ).0;
        if !close.unattended {
            close.pitch = 0.0;
        }
        close.gait = 0.0;
        if let Projection::Perspective(lens) = &mut *camera.2 {
            close.old_lens = Some((own, lens.near));
            lens.fov = WIDE;
            lens.near = 0.065;
        }
    } else {
        close.let_go(&mut roster);
        camera.0.recenter(close.floor);
        camera.0.set_view_centre(close.floor);
        if let (Projection::Perspective(lens), Some((fov, near))) =
            (&mut *camera.2, close.old_lens.take())
        {
            lens.fov = fov;
            lens.near = near;
        }
    }
    if let (Projection::Perspective(lens), Some(glide)) = (&*camera.2, &mut close.glide) {
        glide.lens[1] = lens.fov;
    }
    if let Some(cursor) = &mut cursor {
        let (_, options) = &mut **cursor;
        if close.active() {
            close.previous_cursor = Some((options.grab_mode, options.visible));
            options.grab_mode = if cfg!(target_os = "linux") {
                CursorGrabMode::Confined
            } else {
                CursorGrabMode::Locked
            };
            options.visible = false;
        } else if let Some((mode, visible)) = close.previous_cursor.take() {
            options.grab_mode = mode;
            options.visible = visible;
        }
    }
}

/// The width of the view through somebody's own eyes.
const WIDE: f32 = 69.0 * std::f32::consts::PI / 180.0;

/// The place on the land or on the water that a ray points at.
fn spot_under(ray: Ray3d, ground: &Ground) -> Option<Vec2> {
    let at = ground.pick(ray)?;
    if ground.height_afar(at).is_some_and(|height| height > 0.0) {
        return Some(at);
    }
    // (a ship's deck is a little above the water)
    crate::camera::on_plane(ray, 1.5, 4000.0).map(|at| at.xz())
}

/// Takes the camera from above to the eyes of who walks, and back up again, instead of jumping there.
fn glide(time: Res<Time>, photo: Res<Photo>, mut close: ResMut<CloseCamera>, mut camera: Single<(&mut Transform, &mut Projection), With<Orbit>>) {
    if close.dark > 0.0 {
        close.dark -= time.delta_secs().min(0.05);
    }
    let landed = !(close.active() && close.arriving);
    let held = close.held;
    // (the photo mode has its own lens: `mode` puts this one back)
    let Some(glide) = close.glide.as_mut().filter(|_| !photo.on) else { return };
    // (the land there may still be on its way)
    if landed {
        glide.gone = held.unwrap_or(glide.gone + time.delta_secs().min(0.04));
    }
    let far = landed && glide.from.translation.distance(camera.0.translation) > FAR;
    let over = far || glide.gone >= glide.long;
    if !over {
        *camera.0 = glide.place(&camera.0);
    }
    if let Projection::Perspective(lens) = &mut *camera.1 {
        lens.fov = if over { glide.lens[1] } else { glide.lens[0].lerp(glide.lens[1], glide.part()[1]) };
    }
    if over {
        close.glide = None;
        close.dark = if far { DARK } else { 0.0 };
    }
}

/// Whoever is nearest to `middle` and no farther than `reach`.
fn nearest<T>(all: impl Iterator<Item = (T, Vec2)>, middle: Vec2, reach: f32) -> Option<T> {
    all.map(|(who, at)| (who, at.distance(middle)))
        .filter(|(_, away)| *away <= reach)
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(who, _)| who)
}

/// The nearest of the player's soldiers who fights on foot or horseback, while there is a battle.
fn nearest_soldier(world: &World, middle: Vec2, reach: f32) -> Option<usize> {
    if !world.battle_active() {
        return None;
    }
    let troops = world.battle_units_flat();
    let standing = troops
        .chunks_exact(14)
        .enumerate()
        .filter(|(_, s)| s[6] != 0.0 && !matches!(s[1], 4.0 | 5.0))
        .map(|(index, s)| (index, Vec2::new(s[2], s[3])));
    nearest(standing, middle, reach)
}

/// How much room somebody on foot needs beside a wall, a gate, a building and the middle of a tree.
const WALL_ROOM: f32 = 0.3;
const GATE_ROOM: f32 = 0.05;
const HOUSE_ROOM: f32 = 0.26;
const TREE_ROOM: f32 = 0.6;
/// On horseback one needs more, but the horse wades.
const HORSE_ROOM: [f32; 4] = [0.75, 0.3, 0.7, 1.0];
const FORD: f32 = 0.45;
/// Who has pushed against something for this long may be shut in, in seconds.
const SHUT_IN: f32 = 1.2;
/// How far round the walker the villages are looked at.
const NEAR: f32 = 60.0;
/// Which ways are tried when the straight one is barred, so that one slides along a wall instead of standing still at it.
pub(crate) const TURNS: [f32; 9] = [0.0, 0.35, -0.35, 0.7, -0.7, 1.05, -1.05, 1.4, -1.4];

/// What stands in the way of somebody on foot, in the villages near by.
#[derive(Default)]
struct Obstacles {
    /// Which villages those are, how they were built and which of their gates were shut.
    of: Vec<(i32, u64, Vec<u32>)>,
    houses: Barriers,
    gates: Barriers,
    walls: Barriers,
    /// The walls without what sticks out of them, for who climbs the stairs that lean against them.
    cores: Barriers,
    /// The player's own walls can be climbed.
    walkways: crate::walls::Walkways,
    /// The barrier and the fences of a tournament.
    lists: Vec<[Vec2; 2]>,
}

impl Obstacles {
    fn add_lists(&mut self, fences: &[[Vec2; 2]]) {
        if self.lists != fences {
            self.lists = fences.to_vec();
            self.of.clear();
        }
    }

    fn look(&mut self, near: &[(i32, &World)], origin: Vec2) {
        let of: Vec<_> = near
            .iter()
            .map(|(tag, world)| (*tag, world.march_revision(), world.gates_shut_flat()))
            .collect();
        if self.of == of {
            return;
        }
        *self = Self { of, lists: std::mem::take(&mut self.lists), ..default() };
        for [from, to] in &self.lists {
            self.walls.wall(*from, *to, 0.15);
        }
        for (place, (_, world)) in near.iter().enumerate() {
            self.houses.add_buildings(world, origin);
            let (walls, doors) = world.wall_geometry();
            self.add_walls(world, (walls, world.wall_pieces()), origin, place == 0);
            let shut = &self.of[place].2;
            for door in doors.iter().filter(|door| shut.contains(&(door.b as u32))) {
                let (at, along) = (Vec2::new(door.x, door.y) - origin, Vec2::new(door.ux, door.uy) * 2.6);
                self.gates.wall(at - along, at + along, 0.4);
            }
        }
    }

    fn add_walls(&mut self, world: &World, (walls, pieces): (Vec<WallSegment>, Vec<WallPiece>), origin: Vec2, own: bool) {
        for wall in &walls {
            let (a, b) = (Vec2::new(wall.ax, wall.ay), Vec2::new(wall.bx, wall.by));
            // As thick as the stonework is drawn, which can differ from one end to the other.
            let middle = a.midpoint(b);
            for (from, to) in [(a, middle), (middle, b)] {
                let thick = wall.r.max(crate::walls::half_width_at(&pieces, from.midpoint(to)));
                self.walls.wall(from - origin, to - origin, thick);
            }
            self.cores.wall(a - origin, b - origin, wall.r);
        }
        if own {
            self.walkways = crate::walls::Walkways::new(world, walls, pieces);
        }
    }
}

/// Where somebody on foot can go. All places are in the scene's own coordinates.
struct Ways<'a> {
    ground: &'a Ground,
    /// The villages near by, the player's own first.
    near: Vec<(i32, &'a World)>,
    bridges: Vec<f32>,
    forest: Option<&'a Forest>,
    obstacles: &'a Obstacles,
    /// It is about a horse, not somebody on foot.
    riding: bool,
    /// The quays and walls of the Great Harbour.
    harbour: Option<&'a crate::great_harbour::HarbourWalk>,
    /// The stair and walls of the cathedral.
    cathedral: Option<&'a crate::cathedral::CathedralWalk>,
    /// Rocks, wild places and roadside churches.
    standing: Option<&'a Standing>,
}

impl<'a> Ways<'a> {
    fn new(
        ground: &'a Ground,
        near: Vec<(i32, &'a World)>,
        forest: Option<&'a Forest>,
        obstacles: &'a mut Obstacles,
    ) -> Self {
        obstacles.look(&near, ground.origin());
        let bridges = near.iter().flat_map(|(_, world)| crate::scene::spans(world)).collect();
        Self { ground, near, bridges, forest, obstacles, riding: false, harbour: None, cathedral: None, standing: None }
    }

    /// How high the ground is here, or the pavement that lies on it.
    fn ground_at(&self, at: Vec2) -> f32 {
        let ground = crate::scene::drawn_walk_ground(self.ground, self.near[0].1, &self.bridges, at + self.ground.origin());
        let harbour = self.harbour.and_then(|harbour| harbour.floor(at));
        let stair = self.cathedral.and_then(|cathedral| cathedral.floor(at));
        let church = self.standing.and_then(|standing| standing.floor(at));
        [harbour, stair, church, self.obstacles.houses.floor(at)].into_iter().flatten().fold(ground, f32::max)
    }

    /// Whether the harbour, the cathedral or something out in the land stands in the way here.
    fn masonry(&self, at: Vec2, room: f32) -> bool {
        self.harbour.is_some_and(|harbour| harbour.walls.block(at, room))
            || self.cathedral.is_some_and(|cathedral| cathedral.walls.block(at, room))
            || self.standing.is_some_and(|standing| standing.block(at, room))
    }

    /// The height at which somebody stands at `to` who comes from `from`; nothing when something is in the way.
    fn stand(&self, to: Vec2, from: Vec3) -> Option<f32> {
        let origin = self.ground.origin();
        let (point, world) = (to + origin, self.near[0].1);
        let edge = to.extend(0.0).xzy();
        if self.ground.keep_in_view(edge) != edge || self.ground.height_afar(to).is_none() {
            return None;
        }
        let ground = self.ground_at(to);
        let blocked = self.obstacles;
        let walkway = blocked.walkways.height(world, point, from.y).filter(|_| !self.riding);
        let [wall_room, gate_room, house_room, tree_room] =
            if self.riding { HORSE_ROOM } else { [WALL_ROOM, GATE_ROOM, HOUSE_ROOM, TREE_ROOM] };
        let dry = if self.riding { -FORD } else { 0.20 };
        let y = walkway.unwrap_or(ground);
        // A bridge's deck stands higher above its banks than an ordinary step.
        let bridge = |at: Vec2| crate::scene::on_bridge(&self.bridges, at);
        let step = if bridge(point) || bridge(from.xz() + origin) { 0.95 } else { 0.48 };
        let water = self
            .near
            .iter()
            .map(|(_, world)| world.walk_water_level(point.x, point.y))
            .fold(0.0, f32::max);
        let walls = if walkway.is_some() { &blocked.cores } else { &blocked.walls };
        let free = y < from.y + step
            && y >= water + dry
            && !(y - ground < 1.60 && walls.block(to, wall_room))
            && !blocked.gates.block(to, gate_room)
            && !blocked.houses.block(to, house_room)
            && !self.masonry(to, wall_room)
            && self.forest.is_none_or(|forest| forest.trees_near(to, tree_room).is_empty());
        free.then_some(y)
    }

    /// One step: straight on, or else along what is in the way.
    fn step(&self, at: Vec3, wish: Vec2) -> Vec3 {
        TURNS
            .iter()
            .find_map(|&turn| {
                let to = at.xz() + Vec2::from_angle(turn).rotate(wish) * turn.cos();
                self.stand(to, at).map(|y| Vec3::new(to.x, y, to.y))
            })
            .unwrap_or(at)
    }

    /// Whether somebody there stands inside something, or cannot leave: a house was built on the spot, a tree came
    /// up, a gate fell shut.
    fn held(&self, at: Vec3) -> bool {
        self.stand(at.xz(), at).is_none() || !around(12).any(|way| self.stand(at.xz() + way * 0.4, at).is_some())
    }

    /// Straight on to a place close by, in steps as small as somebody takes.
    fn go(&self, from: Vec3, to: Vec2) -> Option<Vec3> {
        const PARTS: u8 = 4;
        (1..=PARTS).try_fold(from, |at, part| {
            let next = from.xz().lerp(to, f32::from(part) / f32::from(PARTS));
            self.stand(next, at).map(|y| Vec3::new(next.x, y, next.y))
        })
    }

    /// Whether one gets out of here at all: a yard may have a fence all round it, or lie between houses and a wall.
    fn leads_away(&self, from: Vec3) -> bool {
        const STEP: f32 = 0.4;
        const FAR: i32 = 15;
        let mut heights = std::collections::HashMap::from([(IVec2::ZERO, from.y)]);
        // (outwards first: in the open that is a few steps)
        let mut next = std::collections::BTreeSet::from([(0, 0, 0)]);
        while let Some((far, x, z)) = next.pop_last() {
            if far > FAR * FAR {
                return true;
            }
            let cell = IVec2::new(x, z);
            let here = (from.xz() + cell.as_vec2() * STEP).extend(heights[&cell]).xzy();
            for way in [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y] {
                let to = cell + way;
                if heights.contains_key(&to) {
                    continue;
                }
                if let Some(there) = self.go(here, from.xz() + to.as_vec2() * STEP) {
                    heights.insert(to, there.y);
                    next.insert((to.length_squared(), to.x, to.y));
                }
            }
        }
        false
    }

    /// How much of the way from somebody's head back to the camera is clear, from 0 to 1.
    fn clear_behind(&self, head: Vec3, eye: Vec3) -> f32 {
        const STEPS: u8 = 14;
        const ROOM: f32 = 0.45;
        let blocked = self.obstacles;
        let barred = |step: &u8| {
            let at = head.lerp(eye, f32::from(*step) / f32::from(STEPS)).xz();
            // (the first bit is the person: whoever leans against a wall or comes out of a door)
            let room = if *step < 3 { 0.05 } else { ROOM };
            blocked.houses.block(at, room)
                || self.masonry(at, room)
                || blocked.walls.block(at, room)
                || blocked.gates.block(at, room)
                || self.forest.is_some_and(|forest| !forest.trees_near(at, room + 0.3).is_empty())
        };
        (1..=STEPS).find(barred).map_or(1.0, |step| f32::from(step - 1) / f32::from(STEPS))
    }

    /// The nearest place where somebody can stand and walk away from, if possible with this much room all round.
    fn free_near(&self, at: Vec2, room: f32) -> Option<Vec3> {
        let place = |to: Vec2| {
            // (from its own height: how one gets there does not matter)
            let spot = Vec3::new(to.x, self.ground_at(to), to.y);
            self.stand(to, spot).map(|_| spot)
        };
        let rings = || {
            let ring = |far: f32| around(12).map(move |way| at + way * far);
            std::iter::successors(Some(0.6_f32), |far| Some(far * 1.22 + 0.2)).take_while(|far| *far < 420.0).flat_map(ring)
        };
        [room, 0.4].into_iter().find_map(|room| {
            std::iter::once(at).chain(rings()).find_map(|to| {
                place(to).filter(|spot| around(8).all(|way| self.stand(to + way * room, *spot).is_some()) && self.leads_away(*spot))
            })
        })
    }
}

/// The directions all round, this many.
fn around(count: usize) -> impl Iterator<Item = Vec2> {
    (0..count).map(move |i| Vec2::from_angle(i as f32 * std::f32::consts::TAU / count as f32))
}

/// Half the width and depth of a building's solid mass; `None` where one can walk (fields, yards).
pub(crate) fn solid_box(kind: u8, tier: u8) -> Option<Vec2> {
    let radius = game_core::footprint_of(kind, tier);
    let tier_steps = f32::from(tier);
    match kind {
        1 | 2 | 16 | 21..=24 | 30..=34 | 37 | 38 | 40 | 44 | 48 => None,
        0 => Some(Vec2::new(1.95 + tier_steps * 0.25, 1.60 + tier_steps * 0.13)),
        15 => Some(Vec2::new(radius * 0.72, radius * 0.57)),
        // the solid mass the core keeps soldiers out of, less their elbow room
        _ => Some(Vec2::splat(game_core::solid_radius_of(kind, tier) - 0.3)),
    }
}

#[allow(clippy::too_many_arguments)]
fn travel(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    forest: Option<Res<Forest>>,
    time: Res<Time>,
    keys: Res<crate::key_bindings::StrategyKeys>,
    motion: Res<AccumulatedMouseMotion>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    mut roster: ResMut<Roster>,
    mut close: ResMut<CloseCamera>,
    mut camera: Single<(&mut Orbit, &mut Transform), With<Camera3d>>,
    (mut obstacles, lists, fair, mut popinjay, buttons): (
        Local<Obstacles>,
        Res<crate::tourney::Lists>,
        Res<crate::great_fair::GreatFair>,
        ResMut<crate::great_fair::Popinjay>,
        Res<ButtonInput<MouseButton>>,
    ),
    (vessels, standing, harbour, cathedral): (Res<crate::ships::vessels::Vessels>, Res<Standing>, Option<Res<crate::great_harbour::HarbourWalk>>, Option<Res<crate::cathedral::CathedralWalk>>),
    mut sound: Option<ResMut<crate::audio::Sound>>,
) {
    let Some(session) = session else {
        return;
    };
    if !close.active() {
        return;
    }
    let close = &mut *close;
    let world = session.world();
    let ground = scene.ground();
    let origin = ground.origin();
    let near = session.places_near(close.floor.xz() + origin, NEAR);
    obstacles.add_lists(&[&lists.fences, fair.fences()].concat());
    let mut ways = Ways::new(ground, near, forest.as_deref(), &mut obstacles);
    ways.harbour = harbour.as_deref();
    ways.cathedral = cathedral.as_deref();
    ways.standing = Some(&standing);
    if close.subject.is_none() {
        aboard::arrive(close, &vessels, &ways);
    }
    // Roomy, so that the first view is not pressed against a hall or a palisade. (The land far off may still be on its
    // way: then this waits for it.)
    if close.arriving
        && let Some(spot) = ways.free_near(close.floor.xz(), 2.2)
    {
        close.floor = spot;
        close.eyes = spot.y + 1.66;
        close.arriving = false;
    }
    if !close.unattended && window.is_none_or(|window| !window.focused) {
        return;
    }
    let dt = time.delta_secs().min(0.06);
    if let Some((_, left)) = &mut close.note {
        *left -= dt;
        if *left <= 0.0 {
            close.note = None;
        }
    }
    let bridges = &ways.bridges;
    close.pitch = (close.pitch - motion.delta.y * 0.0025).clamp(-1.43, 1.43);
    close.yaw -= motion.delta.x * 0.0025;
    let forward = -Vec2::new(close.yaw.sin(), close.yaw.cos());
    if let Some(subject) = close.subject {
        let target = match subject {
            Subject::Villager => roster.follow_view(),
            Subject::Soldier(index) => {
                let units = world.battle_units_flat();
                units
                    .get(index * 14..index * 14 + 14)
                    .filter(|s| s[6] != 0.0)
                    .map(|s| {
                        let p = Vec2::new(s[2], s[3]);
                        // (a knight sits higher)
                        let seat = if s[1] == 3.0 { crate::figure::SEAT } else { 0.0 };
                        let y = crate::scene::walk_ground(world, bridges, p) + s[9] + seat;
                        (
                            Vec3::new(p.x - origin.x, y, p.y - origin.y),
                            std::f32::consts::FRAC_PI_2 - s[8],
                        )
                    })
            }
        };
        if let Some((at, facing)) = target {
            let eyes = close.view == View::Eyes;
            let align = Quat::from_rotation_y(facing);
            let behind = align * Vec3::NEG_Z;
            let clear = ways.clear_behind(at + Vec3::Y * 1.6, at + behind * 4.2);
            // (at once when something comes in between, and slowly back again)
            close.back = if clear < close.back { clear } else { close.back.lerp(clear, 1.0 - (-2.5 * dt).exp()) };
            let snapped = if eyes {
                at + Vec3::Y * 1.61 - behind * 0.28
            } else {
                at + Vec3::Y * (1.9 + 0.9 * close.back) + behind * (4.2 * close.back).max(0.7)
            };
            let eye = if eyes {
                snapped
            } else {
                let target_y = crate::scene::drawn_walk_ground(ground, world, bridges, snapped.xz() + origin);
                let raised = Vec3::new(snapped.x, snapped.y.max(target_y + 0.55), snapped.z);
                if ways.obstacles.houses.block(raised.xz(), 0.0) {
                    at + Vec3::Y * 2.9 + behind * 0.1
                } else {
                    raised
                }
            };
            close.floor = at;
            camera.0.set_view_centre(at);
            let gaze = if eyes {
                Quat::from_euler(
                    EulerRot::YXZ,
                    facing + std::f32::consts::PI + close.yaw,
                    close.pitch,
                    0.0,
                )
            } else {
                Transform::from_translation(eye)
                    .looking_at(at + Vec3::Y * 1.2, Vec3::Y)
                    .rotation
            };
            let ease = if close.glide.is_some() { 1.0 } else { 1.0 - (-20.0 * dt).exp() };
            camera.1.translation = camera.1.translation.lerp(eye, ease);
            camera.1.rotation = gaze;
            return;
        }
        // Gone, or indoors: on foot from here.
        close.let_go(&mut roster);
        close.view = View::Walk;
        close.arriving = true;
        return;
    }
    let shoots = buttons.just_pressed(MouseButton::Left);
    if (close.shoots_first || close.shooting.on)
        && let Some(eyes) = shooting::aim(close, &mut popinjay, shoots, sound.as_deref_mut(), dt)
    {
        camera.0.set_view_centre(close.floor);
        *camera.1 = eyes;
        return;
    }
    let along =
        (i32::from(keys.pressed(KeyCode::KeyW)) - i32::from(keys.pressed(KeyCode::KeyS))) as f32;
    let across =
        (i32::from(keys.pressed(KeyCode::KeyD)) - i32::from(keys.pressed(KeyCode::KeyA))) as f32;
    let fast = keys.pressed(KeyCode::ShiftLeft);
    close.riding.look(&mut ways, dt);
    let along = if close.riding.goes_on(&mut ways, close.floor, close.arriving) { 1.0 } else { along };
    let wish = (forward * along + forward.perp() * across).normalize_or_zero();
    let mut wants = aboard::Wish { go: wish, forward, fast, key: keys.just_pressed(KeyCode::KeyR) };
    if !close.riding.on {
        let own = |name: u32| session.ship_name(name as u16).to_string();
        let harbour = ways.harbour;
        if let Some(eyes) = aboard::go(close, &vessels, harbour, &ways, &mut wants, own, dt) {
            camera.0.set_view_centre(close.floor);
            *camera.1 = Transform::from_translation(eyes).with_rotation(Quat::from_euler(EulerRot::YXZ, close.yaw, close.pitch, 0.0));
            return;
        }
    }
    if wants.key {
        let heard = close.riding.mount(&mut ways, &mut close.floor, forward);
        let sfx = match heard {
            Heard::Nothing => None,
            Heard::Whistle => Some(crate::audio::Sfx::Whistle),
            Heard::Snort => Some(crate::audio::Sfx::Snort),
            Heard::Note(note) => {
                close.note = Some((note, NOTE));
                None
            }
        };
        if let Some((sound, sfx)) = sound.as_mut().zip(sfx) {
            sound.play(sfx);
        }
    }
    close.riding.come(&mut ways, close.floor, forward, dt);
    if close.riding.on {
        let wish = (forward * along.max(0.0) + forward.perp() * across).normalize_or_zero();
        close.riding.ride(&mut ways, wish, along < 0.0 && wish == Vec2::ZERO, fast, dt);
        let Some(horse) = close.riding.horse else { return };
        close.floor = horse.at;
        camera.0.set_view_centre(horse.at);
        let next = riding::view(close, &horse, &ways);
        // (the ground goes up and down in small steps)
        let eased = camera.1.translation.lerp(next.translation, 1.0 - (-18.0 * dt).exp());
        camera.1.translation = if close.riding.outside { eased } else { next.translation.with_y(eased.y) };
        camera.1.rotation = next.rotation;
        close.eyes = eased.y;
        return;
    }
    let speed = if fast { 5.3 } else { 2.8 };
    let mut location = close.floor;
    if wish != Vec2::ZERO {
        location = ways.step(location, wish * speed * dt);
        close.pushing = if location == close.floor { close.pushing + dt } else { 0.0 };
        if close.pushing > 0.25 {
            if ways.held(location) {
                location = ways.free_near(location.xz(), 0.4).unwrap_or(location);
                close.pushing = 0.0;
            } else if ways.obstacles.gates.block(location.xz() + wish * 0.6, GATE_ROOM) {
                close.note = Some((SHUT, NOTE));
            } else if close.pushing > SHUT_IN {
                // (now and then: it takes a look all round)
                close.pushing = 0.3;
                if !ways.leads_away(location) {
                    location = ways.free_near(location.xz(), 0.4).unwrap_or(location);
                }
            }
        }
    } else if let Some(y) = ways.stand(location.xz(), location) {
        // (the ground may be dug away, or a hill arrive that somebody has cut level)
        location.y = y;
    } else if ways.ground.height_afar(location.xz()).is_some_and(|ground| ground > location.y + 0.6) {
        // (or be heaped up over somebody's head)
        location = ways.free_near(location.xz(), 0.4).unwrap_or(location);
    }
    let moved = location.xz().distance(close.floor.xz());
    close.gait += moved * 10.0;
    let bob = close.gait.sin() * (moved / dt.max(0.0001) * 0.016).min(0.075);
    let eye_height = (location.y + 1.66 + bob).max(location.y + 1.25);
    // (a jump is no step: a boat has put somebody down, or a horse)
    let old_height = if (close.eyes - eye_height).abs() > 3.0 { eye_height } else { close.eyes };
    let height = old_height.lerp(eye_height, 1.0 - (-21.0 * dt).exp());
    close.eyes = height;
    close.floor = location;
    camera.0.set_view_centre(location);
    *camera.1 = Transform::from_xyz(location.x, height, location.z).with_rotation(
        Quat::from_euler(EulerRot::YXZ, close.yaw, close.pitch, bob * 0.08),
    );
}

/// The bar at the foot of the screen: what this view is and which keys it has, and above it what there is to tell.
fn show_bar(
    mut commands: Commands,
    close: Res<CloseCamera>,
    fonts: Res<UiFonts>,
    bar: Query<Entity, With<WalkUi>>,
    prefs: Res<crate::settings::Prefs>,
    session: Option<NonSend<Session>>,
    roster: Res<Roster>,
    mut shown: Local<Vec<String>>,
) {
    let label = |key| crate::key_bindings::label(crate::key_bindings::assigned(&prefs.key_bindings, key));
    let mut lines = Vec::new();
    if close.active() {
        if session.is_some_and(|session| !session.is_running() && !session.is_replay()) {
            lines.push(format!("Time stands still. {} lets it go on.", label(KeyCode::Space)));
        }
        lines.extend(close.note.map(|(note, _)| note.to_string()));
        lines.extend(close.shooting.words().map(str::to_string));
        let who = match close.subject {
            Some(Subject::Soldier(_)) => "a soldier",
            _ => roster.following().unwrap_or("a villager"),
        };
        lines.push(match close.view {
            View::Behind => format!("Following {who}   ·   Shift+{0} through their eyes   ·   {0} exit", label(KeyCode::KeyF)),
            View::Eyes => format!(
                "Through the eyes of {who}   ·   Mouse look   ·   Shift+{0} from behind   ·   {0} exit",
                label(KeyCode::KeyF)
            ),
            _ if close.shooting.on => {
                let (left, birds) = close.shooting.counts();
                format!("Popinjay   ·   Mouse aim   ·   Click shoot   ·   Bolts left: {left}   ·   Birds down: {birds}   ·   {} exit", label(KeyCode::KeyF))
            }
            _ if close.riding.on => {
                let keys = [crate::key_bindings::movement_label(&prefs.key_bindings, ""), label(KeyCode::KeyR), label(KeyCode::KeyF)];
                let [ways, ride, view] = keys;
                if close.riding.outside {
                    format!("Ride   ·   {ways} move   ·   Shift gallop   ·   {ride} get off   ·   Shift+{view} through your own eyes   ·   {view} exit")
                } else {
                    format!("Ride   ·   {ways} move   ·   Shift gallop   ·   {ride} get off   ·   Shift+{view} see yourself   ·   {view} exit")
                }
            }
            _ if close.aboard.offer.is_some() => {
                let keys = [crate::key_bindings::movement_label(&prefs.key_bindings, ""), label(KeyCode::KeyR), label(KeyCode::KeyF)];
                let [ways, ride, view] = keys;
                match close.aboard.offer.as_ref() {
                    Some((Offer::Board, ship)) => format!("Walk   ·   {ways} move   ·   {ride} go aboard the {ship}   ·   {view} exit"),
                    Some((Offer::Row, ship)) => format!("Walk   ·   {ways} move   ·   {ride} take a boat to the {ship}   ·   {view} exit"),
                    Some((Offer::Ashore, ship)) => format!("On the {ship}   ·   {ways} move   ·   {ride} go ashore   ·   {view} exit"),
                    Some((Offer::Sail, ship)) => format!("On the {ship}, under sail   ·   {ways} move   ·   {view} exit"),
                    None => String::new(),
                }
            }
            _ if close.riding.horse.is_some() => {
                let keys = [crate::key_bindings::movement_label(&prefs.key_bindings, ""), label(KeyCode::KeyR), label(KeyCode::KeyF)];
                let [ways, ride, view] = keys;
                if close.riding.near(close.floor.xz()) {
                    format!("Walk   ·   {ways} move   ·   {ride} get on your horse   ·   Shift+{view} follow somebody near   ·   {view} exit")
                } else {
                    format!("Walk   ·   {ways} move   ·   {ride} whistle for your horse   ·   Shift+{view} follow somebody near   ·   {view} exit")
                }
            }
            _ => format!(
                "Walk   ·   {} move   ·   Mouse look   ·   Shift+{1} follow somebody near   ·   {1} exit",
                crate::key_bindings::movement_label(&prefs.key_bindings, ""),
                label(KeyCode::KeyF)
            ),
        });
    }
    if *shown == lines {
        return;
    }
    for entity in &bar {
        commands.entity(entity).despawn();
    }
    if !lines.is_empty() {
        commands
            .spawn((
                WalkUi,
                crate::camera::CameraModeUi,
                GlobalZIndex(100),
                Node {
                    position_type: PositionType::Absolute,
                    bottom: px(17),
                    left: px(17),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(4),
                    padding: UiRect::axes(px(13), px(8)),
                    ..default()
                },
                BackgroundColor(Color::srgba_u8(33, 24, 16, 222)),
            ))
            .with_children(|bar| {
                let last = lines.len() - 1;
                for (index, line) in lines.iter().enumerate() {
                    let ink = if index == last { Color::srgb_u8(245, 229, 198) } else { Color::srgb_u8(255, 217, 138) };
                    bar.spawn((
                        Text::new(line.clone()),
                        TextFont::from_font_size(15.0).with_font(fonts.display.clone()),
                        TextColor(ink),
                    ));
                }
            });
    }
    *shown = lines;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A village with a wall, a shut gate in it and houses, on level ground.
    pub(super) fn village() -> (World, Ground) {
        let mut world = World::new(1337, 0, 0);
        world.flatten(60, 5.0);
        let origin = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
        let ground = Ground::new(&world, origin);
        (world, ground)
    }

    fn walk(ways: &Ways, mut at: Vec3, towards: Vec2, steps: usize) -> Vec3 {
        for _ in 0..steps {
            at = ways.step(at, towards.normalize() * 0.0467);
        }
        at
    }

    fn spot(ground: &Ground, at: Vec2) -> Vec3 {
        Vec3::new(at.x, ground.height_afar(at).unwrap(), at.y)
    }

    #[test]
    fn nobody_starts_inside_the_hall_or_is_held_by_what_is_built_on_the_spot() {
        let (world, ground) = village();
        let mut obstacles = Obstacles::default();
        let ways = Ways::new(&ground, vec![(0, &world)], None, &mut obstacles);
        let inside = spot(&ground, Vec2::new(0.4, 0.3));
        assert!(ways.held(inside), "the hall stands here");
        assert_eq!(walk(&ways, inside, Vec2::X, 5), inside);
        let free = ways.free_near(inside.xz(), 2.2).unwrap();
        assert!(!ways.held(free));
        assert!(free.xz().length() < 25.0, "close by: {free}");
        for way in around(8) {
            assert!(walk(&ways, free, way, 40).xz().distance(free.xz()) > 1.0, "every way is open: {way}");
        }
    }

    /// The places within `reach` of here where one can go but from where one cannot come back.
    pub(super) fn traps(ways: &Ways, start: Vec3, reach: f32) -> Vec<Vec3> {
        const STEP: f32 = 0.35;
        const BESIDE: [IVec2; 8] =
            [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y, IVec2::ONE, IVec2::NEG_ONE, IVec2::new(1, -1), IVec2::new(-1, 1)];
        // (one stands on a wall as well as beside it, so a height belongs to a place)
        let place = |cell: IVec2| start.xz() + cell.as_vec2() * STEP;
        let level = |y: f32| (y * 4.0).round() as i32;
        let first = (IVec2::ZERO, level(start.y));
        let mut heights = std::collections::HashMap::from([(first, start.y)]);
        let mut back: std::collections::HashMap<_, Vec<_>> = Default::default();
        let mut next = vec![first];
        while let Some(here) = next.pop() {
            let from = place(here.0).extend(heights[&here]).xzy();
            for beside in BESIDE {
                let to = here.0 + beside;
                if place(to).distance(start.xz()) > reach {
                    continue;
                }
                if let Some(Vec3 { y, .. }) = ways.go(from, place(to)) {
                    let there = (to, level(y));
                    back.entry(there).or_default().push(here);
                    if heights.insert(there, y).is_none() {
                        next.push(there);
                    }
                }
            }
        }
        let mut home = std::collections::HashSet::from([first]);
        let mut next = vec![first];
        while let Some(here) = next.pop() {
            for &from in back.get(&here).into_iter().flatten() {
                if home.insert(from) {
                    next.push(from);
                }
            }
        }
        heights.iter().filter(|(cell, _)| !home.contains(cell)).map(|(cell, &y)| place(cell.0).extend(y).xzy()).collect()
    }

    #[test]
    fn wherever_one_goes_one_can_come_back_from() {
        let middle = |world: &World| Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
        // a village with nearly everything that can be built, close together
        let mut world = World::new(1337, 0, 0);
        world.flatten(70, 9.0);
        for (what, how) in [(16, 1), (3, 0)] {
            world.cheat(what, how, 0);
        }
        let mut built = 0;
        for kind in 0..game_core::SITE {
            let at = IVec2::new(i32::from(kind % 8) * 10 - 35, i32::from(kind / 8) * 10 - 30);
            built += i32::from(at.length_squared() > 200 && world.place(kind, at.x, at.y, kind % 8) >= 0);
        }
        assert!(built > 20, "{built} buildings");
        let look = |world: &World, origin: Vec2, start: Vec2, great: (Option<crate::great_harbour::HarbourWalk>, Option<crate::cathedral::CathedralWalk>)| {
            let ground = Ground::new(world, origin);
            let standing = Standing { rocks: crate::deposits::solid(world, origin), ..default() };
            let mut obstacles = Obstacles::default();
            let mut ways = Ways::new(&ground, vec![(0, world)], None, &mut obstacles);
            ways.standing = Some(&standing);
            (ways.harbour, ways.cathedral) = (great.0.as_ref(), great.1.as_ref());
            let start = ways.free_near(start, 1.5).expect("a place to stand");
            assert!(ways.leads_away(start));
            let traps = traps(&ways, start, 42.0);
            assert!(traps.is_empty(), "{} places, one at {}", traps.len(), traps[0]);
        };
        look(&world, middle(&world), Vec2::ZERO, (None, None));
        let holy = World::holy_city(1337);
        let church = Vec3::Y * holy.height_at(middle(&holy).x, middle(&holy).y);
        look(&holy, middle(&holy), Vec2::new(66.0, 0.0), (None, Some(crate::cathedral::CathedralWalk::whole(church))));
        let quay = Vec2::from(game_core::harbour(1337).quay);
        look(&World::harbour_city(1337), quay, Vec2::new(8.0, 10.0), (Some(crate::great_harbour::HarbourWalk::whole(Vec2::ZERO)), None));
    }

    #[test]
    fn nobody_comes_down_in_a_yard_without_a_way_out() {
        let (world, ground) = village();
        let mut obstacles = Obstacles::default();
        Ways::new(&ground, vec![(0, &world)], None, &mut obstacles);
        let yard = Vec2::new(24.0, -24.0);
        let corners = [(-2.8, -2.8), (2.8, -2.8), (2.8, 2.8), (-2.8, 2.8)].map(|at| yard + Vec2::from(at));
        for k in 0..4 {
            obstacles.walls.wall(corners[k], corners[(k + 1) % 4], 0.2);
        }
        let ways = Ways::new(&ground, vec![(0, &world)], None, &mut obstacles);
        assert!(!ways.leads_away(spot(&ground, yard)));
        let down = ways.free_near(yard, 0.4).unwrap();
        assert!(ways.leads_away(down) && (2.8..8.0).contains(&down.xz().distance(yard)), "{down}");
    }

    #[test]
    fn one_slides_along_a_wall_instead_of_standing_still_at_it() {
        let (world, ground) = village();
        let mut obstacles = Obstacles::default();
        Ways::new(&ground, vec![(0, &world)], None, &mut obstacles);
        // (a wall at an angle: to go along each axis by itself does not get past it)
        let along = Vec2::from_angle(std::f32::consts::FRAC_PI_4);
        let middle = Vec2::new(24.0, -24.0);
        obstacles.walls.wall(middle - along * 15.0, middle + along * 15.0, 0.4);
        let near = vec![(0, &world)];
        let ways = Ways::new(&ground, near, None, &mut obstacles);
        let start = spot(&ground, middle + along.perp() * 1.5);
        let end = walk(&ways, start, Vec2::from_angle(0.1), 300);
        assert!((end.xz() - start.xz()).dot(along) > 4.0, "along it: {start} to {end}");
        assert!((end.xz() - middle).dot(along.perp()) > 0.6, "not through it");
        // straight at it: it stops
        let end = walk(&ways, start, -along.perp(), 300);
        assert!((end.xz() - start.xz()).dot(along).abs() < 0.4);
    }

    #[test]
    fn the_stairs_lead_up_a_wall_and_along_its_top() {
        let (world, ground) = village();
        let origin = ground.origin();
        let mut obstacles = Obstacles::default();
        Ways::new(&ground, vec![(0, &world)], None, &mut obstacles);
        let middle = origin + Vec2::new(24.0, -24.0);
        // (its fourth piece has the stairs)
        let piece = |i: usize| WallPiece {
            b: 100 + i,
            x: middle.x + (i as f32 - 3.0) * 3.0,
            y: middle.y,
            kind: 2,
            rot: 0,
            tier: 2,
            options: u32::from(i == 3),
        };
        let wall = WallSegment { ax: middle.x - 9.0, ay: middle.y, bx: middle.x + 9.0, by: middle.y, r: 1.2 };
        obstacles.add_walls(&world, (vec![wall], (0..7).map(piece).collect()), origin, true);
        let ways = Ways::new(&ground, vec![(0, &world)], None, &mut obstacles);
        let foot = middle - origin;
        // Beside the wall there is no way up, and none through it.
        let start = spot(&ground, foot + Vec2::new(-7.0, 3.0));
        let end = walk(&ways, start, Vec2::NEG_Y, 200);
        assert!(end.y < start.y + 0.3 && end.z > foot.y + 0.5, "{start} to {end}");
        // (the hall is on the side where y is larger)
        let climbs = [-1.0_f32, 1.0].map(|side| [-1.0_f32, 1.0].into_iter().any(|way| {
            let beside = crate::walls::half_width_at(&[piece(3)], middle) + 0.8;
            let start = spot(&ground, foot + Vec2::new(way * 9.0, side * beside));
            let up = walk(&ways, start, Vec2::NEG_X * way, 170);
            if up.y < start.y + 2.0 {
                return false;
            }
            let top = walk(&ways, up, Vec2::NEG_Y * side, 24);
            let along = walk(&ways, top, Vec2::NEG_X * way, 60);
            (along.y - top.y).abs() < 0.3 && along.xz().distance(top.xz()) > 1.5
        }));
        assert!(climbs[1], "somebody can climb the stairs and walk along the top");
        assert!(!climbs[0], "no stairs are drawn on the outside");
    }

    #[test]
    fn a_shut_gate_does_not_hold_who_stands_in_it() {
        let (world, ground) = village();
        let mut obstacles = Obstacles::default();
        Ways::new(&ground, vec![(0, &world)], None, &mut obstacles);
        let gate = Vec2::new(30.0, 20.0);
        obstacles.gates.wall(gate - Vec2::X * 2.6, gate + Vec2::X * 2.6, 0.4);
        let ways = Ways::new(&ground, vec![(0, &world)], None, &mut obstacles);
        let at = spot(&ground, gate);
        assert!(ways.held(at));
        let free = ways.free_near(gate, 0.4).unwrap();
        assert!(!ways.held(free) && free.xz().distance(gate) < 3.0);
    }

    #[test]
    fn one_can_walk_far_from_home() {
        let (world, mut ground) = village();
        let distant = ground.distant(&world);
        ground.continue_on(&distant);
        let mut obstacles = Obstacles::default();
        let ways = Ways::new(&ground, vec![(0, &world)], None, &mut obstacles);
        for at in [Vec2::new(620.0, 90.0), Vec2::new(-560.0, 540.0), Vec2::new(60.0, 800.0)] {
            let start = ways.free_near(at, 2.2).unwrap();
            let far = around(8).map(|way| walk(&ways, start, way, 60).xz().distance(start.xz())).fold(0.0, f32::max);
            assert!(far > 2.0, "from {start}: {far}");
        }
    }

    /// The saved village has walls, houses, felled woods and water. (`SNAP` counts in another one.)
    #[test]
    fn nobody_is_held_wherever_a_walk_begins() {
        let saved = include_bytes!("../../game-core/src/testdata/army_stuck_at_castle.snap").to_vec();
        let bytes = std::env::var("SNAP").map_or(saved, |path| std::fs::read(path).unwrap());
        let world = game_core::world_restore(&bytes).unwrap();
        let origin = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
        let mut ground = Ground::new(&world, origin);
        let distant = ground.distant(&world);
        ground.continue_on(&distant);
        let forest = Forest::for_test(&world, &ground);
        let mut obstacles = Obstacles::default();
        let ways = Ways::new(&ground, vec![(0, &world)], Some(&forest), &mut obstacles);
        for (name, reach, stride) in [("village", 90, 6), ("land", 480, 30), ("far", 900, 90)] {
            let (mut all, mut held, mut free, mut moved) = (0, 0, 0.0, 0.0_f32);
            for x in (-reach..=reach).step_by(stride) {
                for z in (-reach..=reach).step_by(stride) {
                    let at = Vec2::new(x as f32, z as f32);
                    if name == "far" && at.abs().max_element() < 500.0 {
                        continue;
                    }
                    all += 1;
                    let Some(start) = ways.free_near(at, 2.2) else {
                        held += 1;
                        continue;
                    };
                    moved = moved.max(start.xz().distance(at));
                    let gone = around(8).map(|way| walk(&ways, start, way, 120).xz().distance(start.xz()));
                    let (sum, best) = gone.fold((0.0, 0.0_f32), |(sum, best), far| (sum + far, best.max(far)));
                    free += sum / 8.0 / 5.6;
                    held += i32::from(best < 2.0);
                }
            }
            println!("NEW {name}: {held} of {all} starts are held fast; {:.0}% of the free pace; set down at most {moved:.0} m off", free / all as f32 * 100.0);
            assert_eq!(held, 0, "{name}");
        }
    }

    #[test]
    fn the_nearest_one_is_followed_and_nobody_from_afar() {
        let all = [(1, Vec2::new(90.0, 0.0)), (2, Vec2::new(20.0, 5.0)), (3, Vec2::new(-40.0, 0.0))];
        assert_eq!(nearest(all.into_iter(), Vec2::ZERO, 150.0), Some(2));
        assert_eq!(nearest(all.into_iter(), Vec2::new(500.0, 0.0), 150.0), None);
    }
}
