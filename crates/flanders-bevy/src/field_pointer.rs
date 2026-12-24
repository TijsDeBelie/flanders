//! The pointer over field armies (web/src/main.ts `pickArmy`, `queueMarchPreview` and
//! `drawMarchPreview`): which army is under it, a note saying what that is, and while an army is
//! chosen the way it would march to the pointer, planned on a thread of its own.

use std::{
    sync::{
        Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};

use bevy::{input::InputSystems, prelude::*};
use game_core::World;

use crate::camera::OnScreen as _;
use crate::{
    battle_controls::BattleInput,
    construction::{ConstructionInput, ConstructionMenu},
    field::{FieldView, Part, Preview},
    scene::WorldScene,
    session::{Session, TICKS_PER_SECOND},
};

/// A click or the pointer this near an army's place on the screen still means that army.
const NEAR_PIXELS: f32 = 34.0;
/// Seconds between two plans while the pointer moves.
const PLAN_EVERY: f32 = 0.14;
const PLANKS: usize = 1;
const WOOD: usize = 0;

/// Finds the army under the pointer, before the clicks of this frame are handled.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PointAtArmies;

pub(crate) struct FieldPointerPlugin;

impl Plugin for FieldPointerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Pointed>()
            .init_resource::<OverPlace>()
            .init_resource::<Planner>()
            .add_systems(Startup, layout)
            .add_systems(
                PreUpdate,
                point
                    .in_set(PointAtArmies)
                    .after(InputSystems)
                    .after(ConstructionInput)
                    .after(BattleInput),
            )
            .add_systems(Update, (over_place, plan, note).chain().before(crate::figure::FillCrowd));
    }
}

/// The army of ours under the pointer, and what of it was hit (nothing for one that is only near).
#[derive(Resource, Default)]
pub(crate) struct Pointed(pub Option<(u32, Option<Part>)>);

/// The wild place under the pointer, when no army is.
#[derive(Resource, Default)]
struct OverPlace(Option<crate::wild::Place>);

#[derive(Component)]
struct PointerNote;

fn layout(mut commands: Commands) {
    commands.spawn((
        PointerNote,
        Text::new(""),
        TextFont::from_font_size(14.0),
        TextColor(Color::srgb_u8(238, 224, 193)),
        BackgroundColor(Color::srgba_u8(46, 37, 26, 225)),
        Node {
            position_type: PositionType::Absolute,
            max_width: Val::Px(340.0),
            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        },
        GlobalZIndex(5),
        Visibility::Hidden,
    ));
}

/// May the pointer choose armies and send them now?
fn free(session: &Session, menu: &ConstructionMenu, buttons: &ButtonInput<MouseButton>) -> bool {
    !menu.captures_input()
        && !session.is_placing()
        && !session.is_replay()
        && session.is_village()
        && !session.world().battle_active()
        && !buttons.any_pressed([MouseButton::Right, MouseButton::Middle])
}

fn point(
    session: Option<NonSend<Session>>,
    menu: Res<ConstructionMenu>,
    buttons: Res<ButtonInput<MouseButton>>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    close: Res<crate::close_camera::CloseCamera>,
    scene: Res<WorldScene>,
    field: Res<FieldView>,
    mut pointed: ResMut<Pointed>,
) {
    pointed.0 = None;
    let (Some(session), Some(cursor)) = (session, window.cursor_position()) else {
        return;
    };
    if close.active() || !free(&session, &menu, &buttons) {
        return;
    }
    let (camera, view) = *camera;
    let Ok(ray) = camera.viewport_to_world(view, cursor) else {
        return;
    };
    let world = session.world();
    let ground = scene.ground();
    if let Some(hit) = field.pick(world, &scene, ray) {
        // not one behind a hill
        let land = ground.pick(ray).map(|at| {
            let height = ground.height_afar(at).unwrap_or(0.0);
            ray.origin.distance(Vec3::new(at.x, height, at.y))
        });
        if land.is_none_or(|land| land + 0.2 >= hit.distance) && field.is_ours(hit.army) {
            pointed.0 = Some((hit.army, Some(hit.part)));
        }
        return;
    }
    pointed.0 = on_screen(&field, &scene, camera, view)
        .map(|(army, at)| (army, at.distance(cursor)))
        .filter(|(_, distance)| *distance <= NEAR_PIXELS)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(army, _)| (army, None));
}

fn over_place(
    session: Option<NonSend<Session>>,
    menu: Res<ConstructionMenu>,
    buttons: Res<ButtonInput<MouseButton>>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    close: Res<crate::close_camera::CloseCamera>,
    scene: Res<WorldScene>,
    pointed: Res<Pointed>,
    mut over: ResMut<OverPlace>,
) {
    let (camera, view) = *camera;
    let place = session
        .filter(|session| {
            pointed.0.is_none() && !close.active() && free(session, &menu, &buttons)
        })
        .and_then(|session| {
            let ray = camera
                .viewport_to_world(view, window.cursor_position()?)
                .ok()?;
            let at = scene.ground().pick(ray)? + scene.ground().origin();
            crate::wild::place_at(session.world(), at)
        });
    if over.0 != place {
        over.0 = place;
    }
}

/// Every army of ours in front of the camera, and where it stands in the window.
pub(crate) fn on_screen<'a>(
    field: &'a FieldView,
    scene: &'a WorldScene,
    camera: &'a Camera,
    view: &'a GlobalTransform,
) -> impl Iterator<Item = (u32, Vec2)> + 'a {
    field.ours().filter_map(move |(army, at)| {
        let local = at - scene.ground().origin();
        let y = scene.ground().height_afar(local).unwrap_or(0.0).max(0.0) + 1.5;
        let at = camera
            .on_screen(view, Vec3::new(local.x, y, local.y))?;
        Some((army, at))
    })
}

/// A march to plan: the army, where from and where to.
#[derive(Clone, Copy, PartialEq)]
struct Question {
    army: u32,
    units: [u32; 6],
    from: Vec2,
    to: Vec2,
    revision: u64,
}

struct Order {
    /// The village as it is now, when it changed since the last plan.
    village: Option<Vec<u8>>,
    question: Question,
}

/// Plans marches on a thread of its own: finding a way through a wide forest takes longer than
/// a frame.
#[derive(Resource, Default)]
struct Planner {
    thread: Option<(Sender<Order>, Mutex<Receiver<(Question, Vec<f32>)>>)>,
    sent_revision: Option<u64>,
    in_flight: Option<Question>,
    answer: Option<(Question, Vec<f32>)>,
    waited: f32,
}

impl Planner {
    fn start() -> (Sender<Order>, Mutex<Receiver<(Question, Vec<f32>)>>) {
        let (orders, inbox) = channel::<Order>();
        let (outbox, answers) = channel();
        thread::spawn(move || {
            let mut village: Option<World> = None;
            while let Ok(order) = inbox.recv() {
                if let Some(bytes) = order.village {
                    village = game_core::world_restore(&bytes);
                }
                let Question {
                    units, from, to, ..
                } = order.question;
                let plan = village.as_ref().map_or_else(Vec::new, |village| {
                    village.plan_march(&units, from.x, from.y, to.x, to.y)
                });
                if outbox.send((order.question, plan)).is_err() {
                    return;
                }
            }
        });
        (orders, Mutex::new(answers))
    }

    fn ask(&mut self, question: Question, world: &World) {
        let village = (self.sent_revision != Some(question.revision)).then(|| world.snapshot());
        let (orders, _) = self.thread.get_or_insert_with(Self::start);
        if orders.send(Order { village, question }).is_ok() {
            self.sent_revision = Some(question.revision);
            self.in_flight = Some(question);
        } else {
            self.thread = None;
            self.sent_revision = None;
        }
    }

    fn collect(&mut self) {
        let Some((_, answers)) = &self.thread else {
            return;
        };
        let answer = answers.lock().ok().and_then(|answers| answers.try_iter().last());
        if let Some(answer) = answer {
            self.in_flight = None;
            self.answer = Some(answer);
        }
    }
}

fn plan(
    time: Res<Time<Real>>,
    session: Option<NonSend<Session>>,
    menu: Res<ConstructionMenu>,
    buttons: Res<ButtonInput<MouseButton>>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    close: Res<crate::close_camera::CloseCamera>,
    scene: Res<WorldScene>,
    pointed: Res<Pointed>,
    mut field: ResMut<FieldView>,
    mut planner: ResMut<Planner>,
) {
    planner.collect();
    planner.waited += time.delta_secs();
    let question = session.as_ref().and_then(|session| {
        let army = menu.army_selection().next()?;
        if close.active() || pointed.0.is_some() || !free(session, &menu, &buttons) {
            return None;
        }
        let ray = camera
            .0
            .viewport_to_world(camera.1, window.cursor_position()?)
            .ok()?;
        Some(Question {
            army,
            units: field.units(army)?.map(|count| count as u32),
            from: field.position(army)?,
            to: scene.ground().pick(ray)? + scene.ground().origin(),
            revision: session.world().march_revision(),
        })
    });
    let (Some(session), Some(question)) = (session, question) else {
        planner.answer = None;
        if field.preview.is_some() {
            field.preview = None;
        }
        return;
    };
    let same = |other: &Question| {
        other.army == question.army
            && other.revision == question.revision
            && other.units == question.units
            && other.to.distance(question.to) < 1.0
    };
    let known = planner.answer.as_ref().is_some_and(|(asked, _)| same(asked));
    if !known && planner.in_flight.is_none() && planner.waited > PLAN_EVERY {
        planner.waited = 0.0;
        planner.ask(question, session.world());
    }
    // The last answer stays up until the next one is there.
    let shown = planner
        .answer
        .as_ref()
        .filter(|(asked, plan)| asked.army == question.army && !plan.is_empty())
        .map(|(asked, plan)| preview(asked.from, asked.to, plan, &session.world().stocks()));
    if field.preview != shown {
        field.preview = shown;
    }
}

/// The planned way as a route on the ground: red and straight where there is none, and red
/// where the stores cannot pay for the crossings.
fn preview(from: Vec2, to: Vec2, plan: &[f32], stocks: &[i32]) -> Preview {
    let start = [from.x, from.y, 0.0];
    if plan[0] != 1.0 {
        return Preview {
            points: vec![start, [to.x, to.y, 0.0]],
            possible: false,
        };
    }
    let points = std::iter::once(start)
        .chain(
            plan.get(5..)
                .unwrap_or(&[])
                .chunks_exact(3)
                .map(|leg| [leg[0], leg[1], leg[2]]),
        )
        .collect();
    Preview {
        points,
        possible: crossings(plan, stocks).1.is_empty(),
    }
}

/// What the crossings of a planned march cost, and what the stores are short of for them.
fn crossings(plan: &[f32], stocks: &[i32]) -> (String, String) {
    let costs: Vec<(i32, i32, &str, &str)> = [
        (plan.get(2), PLANKS, "planks", "bridges"),
        (plan.get(3), WOOD, "wood", "boats"),
    ]
    .into_iter()
    .filter_map(|(count, resource, name, used_for)| {
        let count = *count? as i32;
        (count > 0).then(|| (count, stocks.get(resource).copied().unwrap_or(0), name, used_for))
    })
    .collect();
    let join = |parts: Vec<String>, by: &str| parts.join(by);
    let cost = if costs.is_empty() {
        "No crossing costs".into()
    } else {
        join(
            costs
                .iter()
                .map(|(count, _, name, used_for)| format!("{count} {name} for {used_for}"))
                .collect(),
            " + ",
        )
    };
    let short = join(
        costs
            .iter()
            .filter(|(count, stock, ..)| count > stock)
            .map(|(count, stock, name, _)| format!("{} {name}", count - stock))
            .collect(),
        " and ",
    );
    let shortage = if short.is_empty() {
        short
    } else {
        format!("Short {short}")
    };
    (cost, shortage)
}

fn duration(ticks: f32) -> String {
    let seconds = (f64::from(ticks) / TICKS_PER_SECOND).ceil().max(1.0) as u32;
    if seconds >= 60 {
        format!("{}m {}s", seconds / 60, seconds % 60)
    } else {
        format!("{seconds}s")
    }
}

/// What the note says of a planned march.
fn march_text(army: u32, chosen: usize, plan: &[f32], stocks: &[i32]) -> String {
    if plan[0] != 1.0 {
        return match plan[0] as i32 {
            -1 => "That army no longer exists.",
            -3 => {
                "Catapults need spearmen or swordsmen with them to cut a way through the forest."
            }
            -5 => "That water is too wide to cross.",
            _ => "There is no way through to there.",
        }
        .into();
    }
    let mut text = if chosen > 1 {
        format!("Army {army} · Right-click to march")
    } else {
        "Right-click to march".into()
    };
    let (cost, shortage) = crossings(plan, stocks);
    text += &format!(" · about {} at 1× · {cost}", duration(plan[1]));
    if !shortage.is_empty() {
        text += &format!(" · {shortage}, the army may wait for supplies");
    }
    if plan
        .get(5..)
        .unwrap_or(&[])
        .chunks_exact(3)
        .any(|leg| leg[2] == 1.0)
    {
        text += " · Fells trees";
    }
    text
}

fn note(
    session: Option<NonSend<Session>>,
    menu: Res<ConstructionMenu>,
    (window, ui_scale): (Single<&Window>, Res<UiScale>),
    field: Res<FieldView>,
    pointed: Res<Pointed>,
    over: Res<OverPlace>,
    planner: Res<Planner>,
    note: Single<(&mut Text, &mut Node, &ComputedNode, &mut Visibility), With<PointerNote>>,
) {
    let (mut text, mut node, size, mut visibility) = note.into_inner();
    let words = if let Some((army, _)) = pointed.0 {
        let count = field.strength(army);
        Some(match field.camp_text(army) {
            Some(camp) => format!("Camp of Army {army}: {camp} · click to select the army"),
            None => format!(
                "Army {army}: {count} soldiers · click to select · Shift+click adds · double-click \
                 selects every army in view"
            ),
        })
    } else if let Some(place) = over.0 {
        Some(place.tip(menu.army_selection().count()))
    } else if let (Some(session), Some((asked, plan)), true) =
        (session, &planner.answer, field.preview.is_some())
    {
        let chosen = menu.army_selection().count();
        Some(march_text(
            asked.army,
            chosen,
            plan,
            &session.world().stocks(),
        ))
    } else {
        None
    };
    let (Some(words), Some(cursor)) = (words, window.cursor_position()) else {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    if text.0 != words {
        text.0 = words;
    }
    // Beside the pointer, and inside the window.
    let room = Vec2::new(window.width(), window.height()) / ui_scale.0
        - size.size() * size.inverse_scale_factor()
        - Vec2::splat(6.0);
    let at = (cursor / ui_scale.0 + Vec2::new(18.0, 16.0)).min(room).max(Vec2::ZERO);
    crate::battle_view::put(&mut node, at);
    visibility.set_if_neq(Visibility::Inherited);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_says_what_the_march_takes() {
        // An hour's arithmetic: 32 ticks are 64 seconds at half a tick a second.
        let plan = [1.0, 32.0, 6.0, 0.0, 2.0, 5.0, 0.0, 1.0, 9.0, 0.0, 0.0];
        let rich = march_text(3, 1, &plan, &[0, 10]);
        assert_eq!(
            rich,
            "Right-click to march · about 1m 4s at 1× · 6 planks for bridges · Fells trees"
        );
        let poor = march_text(3, 2, &plan, &[0, 4]);
        assert!(poor.starts_with("Army 3 · ") && poor.contains("Short 2 planks"));
        assert!(!preview(Vec2::ZERO, Vec2::X, &plan, &[0, 4]).possible);
        let open = preview(Vec2::ZERO, Vec2::X, &plan, &[0, 10]);
        assert_eq!((open.points.len(), open.possible), (3, true));
    }

    #[test]
    fn no_way_is_a_straight_red_line() {
        let shown = preview(Vec2::ZERO, Vec2::new(8.0, 0.0), &[-5.0], &[]);
        assert_eq!((shown.points.len(), shown.possible), (2, false));
        assert_eq!(
            march_text(1, 1, &[-5.0], &[]),
            "That water is too wide to cross."
        );
    }
}
