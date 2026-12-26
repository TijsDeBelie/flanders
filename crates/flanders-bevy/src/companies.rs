#![allow(deprecated)] // Interaction gives the HUD a pointer hit area without a picking backend.

//! Ordering companies about in a battle (the browser's companies.ts and companyui.ts, the core's
//! company.rs): select them (a click on one of their soldiers or on a company's plate, a kind in
//! the bar, or a row of the command screen), then send them (right-click: march there in
//! formation, or attack the enemy company clicked; right-drag: form up along the dragged line,
//! the places shown on the ground while dragging). The bar holds the orders for the selection,
//! a plate floats over every company with its kind and strength, and the selected companies'
//! routes are drawn on the ground.

use bevy::{prelude::*, ui::FocusPolicy};

use crate::afloat::Afloat;
use crate::camera::OnScreen as _;
use crate::{
    battle_controls::{BattleControls, BattleInput},
    construction::ConstructionMenu,
    help::HelpState,
    scene::WorldScene,
    session::Session,
};

/// Numbers per company in `battle_companies_flat`.
pub(crate) const CO_STRIDE: usize = 17;
/// Order modes for `World::co_order`.
pub(crate) const HOLD: u8 = 1;
pub(crate) const FOCUS: u8 = 2;
pub(crate) const FALL_BACK: u8 = 3;
pub(crate) const AGGRESSIVE: u8 = 5;
pub(crate) const DEFENSIVE: u8 = 6;
pub(crate) const SET_FLAGS: u8 = 8;
/// Flags: archers hold their fire; the block stands twice as deep on half the front.
pub(crate) const HOLD_FIRE: u8 = 1;
pub(crate) const DOUBLE_RANK: u8 = 2;
/// At most this many soldiers to a company, and so at most this many files.
const CO_MAX: u32 = 30;
/// Room across one soldier in the ranks, and the depth of a rank, by kind (`company::spacing`).
const FILE_ROOM: [f32; 4] = [1.15, 1.3, 1.15, 2.0];
const RANK_DEPTH: [f32; 4] = [1.35, 1.5, 1.35, 2.6];
/// Room between two companies standing side by side.
const GAP: f32 = 2.4;
/// Beyond this camera distance the plates give way to the battlefield itself.
const PLATE_FAR: f32 = 230.0;
const PLATES: usize = 40;
const GOALS: usize = 12;
const KIND_PLURAL: [&str; 4] = ["Spearmen", "Archers", "Swordsmen", "Knights"];

/// One company (companies.ts `Company`), in the core's coordinates (x, y as the scene's x, z).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub(crate) struct Company {
    pub id: u16,
    pub side: u8,
    pub kind: u8,
    pub alive: u32,
    pub at: Vec2,
    pub facing: Vec2,
    pub files: u32,
    pub mode: u8,
    pub flags: u8,
    pub stance: u8,
    pub goal: Vec2,
    pub hp: f32,
    pub morale: f32,
}

pub(crate) fn parse(flat: &[f32]) -> Vec<Company> {
    flat.chunks_exact(CO_STRIDE)
        .filter(|c| c[4] > 0.0)
        .map(|c| Company {
            id: c[0] as u16,
            side: c[1] as u8,
            kind: c[2] as u8,
            alive: c[4] as u32,
            at: Vec2::new(c[5], c[6]),
            facing: Vec2::new(c[7], c[8]),
            files: c[9] as u32,
            mode: c[10] as u8,
            flags: c[11] as u8,
            stance: c[12] as u8,
            goal: Vec2::new(c[13], c[14]),
            hp: c[15],
            morale: c[16],
        })
        .collect()
}

/// Where one company should go: the middle of its front, which way it faces, its front.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placement {
    pub id: u16,
    pub at: Vec2,
    pub angle: f32,
    pub files: u32,
}

fn file_room(kind: u8) -> f32 {
    FILE_ROOM.get(usize::from(kind)).copied().unwrap_or(1.15)
}

fn clamp_files(n: f32, alive: u32) -> u32 {
    (n.round().max(1.0) as u32).min(CO_MAX).min(alive.max(1))
}

fn mean(cos: &[Company]) -> Vec2 {
    cos.iter().map(|c| c.at).sum::<Vec2>() / cos.len().max(1) as f32
}

/// The selected companies spread side by side along a line dragged from `a` to `b`, in the order
/// they stand along it; each gets a share of the line by its soldiers, and they face across it,
/// away from where they stand now (companies.ts `lineUp`). A line shorter than a soldier is a click.
pub(crate) fn line_up(cos: &[Company], a: Vec2, b: Vec2) -> Vec<Placement> {
    let length = a.distance(b);
    if cos.is_empty() {
        return Vec::new();
    }
    if length < 1.5 {
        return move_to(cos, a);
    }
    let along = (b - a) / length;
    let mut normal = Vec2::new(-along.y, along.x);
    let middle = (a + b) / 2.0;
    if (mean(cos) - middle).dot(normal) > 0.0 {
        normal = -normal;
    }
    let angle = normal.y.atan2(normal.x);
    let mut sorted = cos.to_vec();
    sorted.sort_by(|p, q| {
        (p.at - a)
            .dot(along)
            .total_cmp(&(q.at - a).dot(along))
            .then(p.id.cmp(&q.id))
    });
    let room = (length - GAP * (sorted.len() as f32 - 1.0)).max(0.0);
    let men = sorted.iter().map(|c| c.alive).sum::<u32>().max(1) as f32;
    let files: Vec<u32> = sorted
        .iter()
        .map(|c| {
            clamp_files(
                room * c.alive as f32 / men / file_room(c.kind) + 1.0,
                c.alive,
            )
        })
        .collect();
    let widths: Vec<f32> = sorted
        .iter()
        .zip(&files)
        .map(|(c, &f)| f.saturating_sub(1) as f32 * file_room(c.kind))
        .collect();
    let used = widths.iter().sum::<f32>() + GAP * (sorted.len() as f32 - 1.0);
    let mut at = (length - used) / 2.0;
    sorted
        .iter()
        .zip(files)
        .zip(widths)
        .map(|((c, files), width)| {
            let centre = at + width / 2.0;
            at += width + GAP;
            Placement {
                id: c.id,
                at: a + along * centre,
                angle,
                files,
            }
        })
        .collect()
}

/// The selected companies sent to one point: they keep how they stand round their middle, and face
/// the way they go (or the way they face now, for a short step) (companies.ts `moveTo`).
pub(crate) fn move_to(cos: &[Company], p: Vec2) -> Vec<Placement> {
    if cos.is_empty() {
        return Vec::new();
    }
    let middle = mean(cos);
    let far = p.distance(middle) > 4.0;
    cos.iter()
        .map(|c| Placement {
            id: c.id,
            at: p + (c.at - middle),
            angle: if far {
                (p.y - middle.y).atan2(p.x - middle.x)
            } else {
                c.facing.y.atan2(c.facing.x)
            },
            files: clamp_files(if c.files > 0 { c.files as f32 } else { 10.0 }, c.alive),
        })
        .collect()
}

/// The company of the other side nearest to a point, if one is within `reach` of it.
pub(crate) fn foe_near(cos: &[Company], side: u8, p: Vec2, reach: f32) -> Option<Company> {
    cos.iter()
        .filter(|c| c.side != side)
        .map(|c| (c.at.distance(p), c))
        .filter(|(d, _)| *d < reach)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, c)| *c)
}

/// What a company is doing, in a few words: its order, then its stance and flags.
pub(crate) fn order_text(c: &Company, moving: bool) -> String {
    let mut parts = vec![match c.mode {
        HOLD if moving => "Marching",
        HOLD => "Holding the line",
        FOCUS => "Attacking",
        FALL_BACK => "Falling back",
        _ => "Following orders",
    }];
    match c.stance {
        AGGRESSIVE => parts.push("Aggressive"),
        DEFENSIVE => parts.push("Defensive"),
        _ => {}
    }
    if c.flags & HOLD_FIRE != 0 {
        parts.push("Hold fire");
    }
    if c.flags & DOUBLE_RANK != 0 {
        parts.push("Double rank");
    }
    parts.join(" · ")
}

fn plural(kind: u8) -> &'static str {
    KIND_PLURAL
        .get(usize::from(kind))
        .copied()
        .unwrap_or("Soldiers")
}

/// The line in the bar: how many companies and soldiers are selected, and what they are doing if
/// they all do the same.
pub(crate) fn selection_text(cos: &[Company]) -> String {
    if cos.is_empty() {
        return String::new();
    }
    let men: u32 = cos.iter().map(|c| c.alive).sum();
    let first = order_text(&cos[0], false);
    let same = cos.iter().all(|c| order_text(c, false) == first);
    let what = if cos.len() == 1 {
        format!("{} · ", plural(cos[0].kind))
    } else {
        String::new()
    };
    format!(
        "{} {} selected · {what}{men} soldiers{}",
        cos.len(),
        if cos.len() == 1 {
            "company"
        } else {
            "companies"
        },
        if same {
            format!(" · {first}")
        } else {
            String::new()
        }
    )
}

/// The flag a button sets for all the selected companies: on unless every one already has it.
pub(crate) fn toggled_flags(cos: &[Company], flag: u8) -> Vec<u8> {
    let on = !cos.iter().all(|c| c.flags & flag != 0);
    cos.iter()
        .map(|c| if on { c.flags | flag } else { c.flags & !flag })
        .collect()
}

/// The label at the goal of a company on the move ("Advance here · Spearmen"), or none when it is
/// there or has no order of its own.
pub(crate) fn goal_label(c: &Company) -> Option<String> {
    let verb = match c.mode {
        HOLD => "Advance here",
        FOCUS => "Attack here",
        FALL_BACK => "Fall back here",
        _ => return None,
    };
    let depth = (c.alive as f32 / c.files.max(1) as f32).ceil() * 1.4;
    (c.goal.distance(c.at) > depth / 2.0 + 4.0).then(|| format!("{verb} · {}", plural(c.kind)))
}

/// Where the middle of a company's front stands (orders are kept by the front, the list gives the
/// middle of the soldiers).
fn front(c: &Company) -> Vec2 {
    let files = if c.flags & DOUBLE_RANK != 0 {
        c.files.div_ceil(2)
    } else {
        c.files
    }
    .max(1);
    let ranks = c.alive.div_ceil(files);
    let depth = RANK_DEPTH.get(usize::from(c.kind)).copied().unwrap_or(1.35);
    c.at + c.facing * (ranks.saturating_sub(1) as f32 * 0.5 * depth)
}

/// One company's order (companyui.ts `CoOrder`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct CoOrder {
    pub id: u16,
    pub mode: u8,
    pub at: Vec2,
    pub angle: f32,
    pub files: u32,
    pub flags: u8,
}

/// A line being drawn with the right button: where it started (core and screen), and the places.
struct Line {
    start: Vec2,
    screen: Vec2,
    drawn: bool,
    placed: Vec<Placement>,
}

#[derive(Resource, Default)]
pub(crate) struct CompanyControl {
    pub(crate) selected: Vec<u16>,
    /// A point order (Attack, Fall back) waiting for the next click on the field.
    pending: Option<u8>,
    line: Option<Line>,
    /// The companies of the battle we may order, read a few times a second.
    cos: Vec<Company>,
    side: u8,
    read_at: f32,
    /// Where the soldiers would stand along the line being drawn (core coordinates).
    dots: Vec<Vec2>,
}

impl CompanyControl {
    pub(crate) fn waiting_for_point(&self) -> bool {
        self.pending.is_some()
    }

    pub(crate) fn select_in_rectangle(
        &mut self,
        bounds: Rect,
        project: impl Fn(Vec2) -> Option<Vec2>,
        add: bool,
    ) {
        let ids: Vec<_> = self.cos.iter()
            .filter(|company| company.side == self.side && company.alive > 0)
            .filter(|company| project(company.at).is_some_and(|point| bounds.contains(point)))
            .map(|company| company.id)
            .collect();
        self.select(&ids, add);
    }

    /// Whether a right-drag should draw a line rather than turn the camera.
    pub(crate) fn wants_right(&self) -> bool {
        !self.selected.is_empty()
    }

    /// Our companies, for the command screen: (number, kind, soldiers, health, morale, order).
    pub(crate) fn rows(&self) -> Vec<(u16, u8, u32, f32, f32, String)> {
        self.cos
            .iter()
            .filter(|c| c.side == self.side)
            .map(|c| {
                let moving = c.mode == HOLD && c.goal.distance(c.at) > 4.0;
                (c.id, c.kind, c.alive, c.hp, c.morale, order_text(c, moving))
            })
            .collect()
    }

    fn chosen(&self) -> Vec<Company> {
        self.selected
            .iter()
            .filter_map(|id| {
                self.cos
                    .iter()
                    .find(|c| c.id == *id && c.side == self.side)
                    .copied()
            })
            .collect()
    }

    fn select(&mut self, ids: &[u16], add: bool) {
        if add {
            for id in ids {
                if !self.selected.contains(id) {
                    self.selected.push(*id);
                }
            }
        } else {
            self.selected = ids.to_vec();
        }
        if self.selected.is_empty() {
            self.pending = None;
        }
    }

    /// A click on a company's row or plate: select it (with Shift, add it or take it away).
    pub(crate) fn pick_company(&mut self, id: u16, add: bool) {
        if add && self.selected.contains(&id) {
            self.selected.retain(|s| *s != id);
        } else {
            self.select(&[id], add);
        }
    }

    fn pick_kind(&mut self, kind: Option<u8>, add: bool) -> bool {
        let ids: Vec<u16> = self
            .cos
            .iter()
            .filter(|c| c.side == self.side && kind.is_none_or(|k| c.kind == k))
            .map(|c| c.id)
            .collect();
        if !ids.is_empty() {
            self.select(&ids, add);
        }
        !ids.is_empty()
    }

    /// Esc: drop a line, a waiting order, else the selection. False when there was nothing.
    fn cancel(&mut self) -> bool {
        if self.line.take().is_some() {
            self.dots.clear();
            return true;
        }
        if self.pending.take().is_some() {
            return true;
        }
        if !self.selected.is_empty() {
            self.selected.clear();
            return true;
        }
        false
    }

    /// The orders for one point (a click with a waiting order, or a right-click): toward an enemy
    /// company near it, an attack on it.
    fn orders_at(&self, at: Vec2, mode: u8) -> Vec<CoOrder> {
        let sel = self.chosen();
        let foe = if mode == FALL_BACK {
            None
        } else {
            foe_near(&self.cos, self.side, at, 5.0)
        };
        let goal = foe.map_or(at, |f| f.at);
        move_to(&sel, goal)
            .into_iter()
            .map(|p| CoOrder {
                id: p.id,
                mode: if foe.is_some() { FOCUS } else { mode },
                at: p.at,
                angle: p.angle,
                files: p.files,
                flags: sel.iter().find(|c| c.id == p.id).map_or(0, |c| c.flags),
            })
            .collect()
    }

    /// One of the bar's buttons, as orders (or a waiting point order).
    fn act(&mut self, what: Act) -> Vec<CoOrder> {
        let sel = self.chosen();
        if sel.is_empty() {
            return Vec::new();
        }
        let keep = |c: &Company, mode: u8, flags: u8| CoOrder {
            id: c.id,
            mode,
            at: Vec2::ZERO,
            angle: 0.0,
            files: 0,
            flags,
        };
        match what {
            Act::Hold => sel
                .iter()
                .map(|c| CoOrder {
                    id: c.id,
                    mode: HOLD,
                    at: front(c),
                    angle: c.facing.y.atan2(c.facing.x),
                    files: c.files.clamp(1, CO_MAX),
                    flags: c.flags,
                })
                .collect(),
            Act::Attack | Act::FallBack => {
                let mode = if what == Act::Attack {
                    FOCUS
                } else {
                    FALL_BACK
                };
                self.pending = if self.pending == Some(mode) {
                    None
                } else {
                    Some(mode)
                };
                Vec::new()
            }
            Act::HoldFire | Act::Double => {
                let flag = if what == Act::HoldFire {
                    HOLD_FIRE
                } else {
                    DOUBLE_RANK
                };
                let flags = toggled_flags(&sel, flag);
                sel.iter()
                    .zip(flags)
                    .map(|(c, f)| keep(c, SET_FLAGS, f))
                    .collect()
            }
            Act::Aggressive | Act::Defensive => {
                let stance = if what == Act::Aggressive {
                    AGGRESSIVE
                } else {
                    DEFENSIVE
                };
                sel.iter()
                    .map(|c| keep(c, if c.stance == stance { 0 } else { stance }, c.flags))
                    .collect()
            }
            Act::Clear => sel.iter().map(|c| keep(c, 0, c.flags)).collect(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Act {
    Hold,
    Attack,
    FallBack,
    HoldFire,
    Double,
    Aggressive,
    Defensive,
    Clear,
}

const BUTTONS: [(Act, &str, &str); 8] = [
    (Act::Hold, "Hold (L)", "Stop and hold the line where they stand"),
    (
        Act::Attack,
        "Attack",
        "Pick a point or an enemy company: they march there formed up and fall on whoever is near",
    ),
    (
        Act::FallBack,
        "Fall back",
        "Pick a point: they withdraw to it facing the enemy, without stopping to fight",
    ),
    (Act::HoldFire, "Hold fire (O)", "Archers do not shoot until the enemy is upon them"),
    (Act::Double, "Double rank (U)", "Stand twice as deep on half the front"),
    (Act::Aggressive, "Aggressive", "Fight harder: 15% more damage, but they take 10% more"),
    (Act::Defensive, "Defensive", "Fight tighter: 10% less damage, but they take 15% less"),
    (Act::Clear, "Clear", "Give the selected companies back to their troop group's orders"),
];
/// Quick selection by kind (None: every company of ours).
const PICKS: [(Option<u8>, &str); 5] = [
    (None, "All"),
    (Some(0), "Spearmen"),
    (Some(2), "Swordsmen"),
    (Some(1), "Archers"),
    (Some(3), "Knights"),
];

/// A button of the bar, a plate, or a row of the command screen.
#[derive(Component, Clone, Copy)]
pub(crate) enum CoButton {
    Act(u8),
    Pick(u8),
    Company(u16),
}

#[derive(Component)]
pub(crate) struct Bar;
#[derive(Component)]
struct BarText;
/// What to do with the companies that are selected.
#[derive(Component)]
struct Hint;
#[derive(Component)]
#[require(Afloat)]
struct Plate(usize);
#[derive(Component)]
struct PlateText;
#[derive(Component)]
struct PlateFill;
#[derive(Component)]
#[require(Afloat)]
struct GoalTag(usize);

pub struct CompaniesPlugin;

impl Plugin for CompaniesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CompanyControl>()
            .add_systems(Startup, layout)
            .add_systems(
                PreUpdate,
                input
                    .in_set(BattleInput)
                    .run_if(crate::close_camera::strategy_controls)
                    .after(crate::battle_controls::input),
            )
            .add_systems(Update, (read, draw_bar, draw_plates, draw_ground).chain());
    }
}

const CREAM: Color = Color::srgb_u8(238, 224, 193);
const DARK: Color = Color::srgb_u8(46, 37, 26);
const EDGE: Color = Color::srgb_u8(110, 85, 50);
const GOLD: Color = Color::srgb_u8(217, 181, 106);

fn layout(mut commands: Commands, session: Option<NonSend<Session>>) {
    if session.is_none() {
        return;
    }
    commands
        .spawn((
            Bar,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(DARK),
            BorderColor::all(EDGE),
            Node {
                position_type: PositionType::Absolute,
                // `raid_alert::make_room` sets the left edge and the width.
                bottom: Val::Px(14.0),
                left: Val::Px(216.0),
                max_width: Val::Px(660.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(4.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(5.0),
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|bar| {
            bar.spawn((
                BarText,
                Text::new(""),
                TextFont::from_font_size(14.0),
                TextColor(CREAM),
            ));
            bar.spawn(Node {
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(5.0),
                row_gap: Val::Px(5.0),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|row| {
                row.spawn((
                    Text::new("Select:"),
                    TextFont::from_font_size(13.0),
                    TextColor(Color::srgb_u8(186, 168, 136)),
                ));
                for (i, (_, label)) in PICKS.iter().enumerate() {
                    let whom = match i {
                        0 => "Select every company of yours".to_string(),
                        _ => format!("Select your {}", label.to_lowercase()),
                    };
                    bar_button(row, label, &whom, CoButton::Pick(i as u8));
                }
                crate::battle_controls::order_button(
                    row,
                    crate::battle_controls::OrderButton::Lay,
                    "Orders",
                    "Orders for all your infantry, archers, knights or siege at once (F2 to F9)",
                );
                row.spawn((
                    Hint,
                    Text::new("Right-click: march · right-drag: form a line"),
                    TextFont::from_font_size(12.5),
                    TextColor(Color::srgb_u8(186, 168, 136)),
                    Node { display: Display::None, ..default() },
                ));
            });
            bar.spawn(Node {
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(5.0),
                row_gap: Val::Px(5.0),
                ..default()
            })
            .with_children(|row| {
                for (i, (_, label, note)) in BUTTONS.iter().enumerate() {
                    bar_button(row, label, note, CoButton::Act(i as u8));
                }
            });
        });
    for i in 0..PLATES {
        commands
            .spawn((
                Plate(i),
                CoButton::Company(0),
                Interaction::None,
                FocusPolicy::Block,
                BackgroundColor(Color::srgb_u8(236, 222, 190)),
                BorderColor::all(EDGE),
                // Over the battlefield, under every panel.
                GlobalZIndex(-1),
                Node {
                    position_type: PositionType::Absolute,
                    padding: UiRect::axes(Val::Px(5.0), Val::Px(2.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    display: Display::None,
                    ..default()
                },
            ))
            .with_children(|plate| {
                plate.spawn((
                    PlateText,
                    Text::new(""),
                    TextFont::from_font_size(12.0),
                    TextColor(Color::srgb_u8(56, 40, 26)),
                ));
                plate
                    .spawn((
                        Node {
                            width: Val::Px(40.0),
                            height: Val::Px(3.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba_u8(0, 0, 0, 90)),
                    ))
                    .with_child((
                        PlateFill,
                        Node {
                            width: Val::Percent(100.0),
                            height: Val::Percent(100.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgb_u8(110, 160, 80)),
                    ));
            });
    }
    for i in 0..GOALS {
        commands.spawn((
            GoalTag(i),
            Text::new(""),
            TextFont::from_font_size(12.5),
            TextColor(CREAM),
            BackgroundColor(Color::srgba_u8(46, 37, 26, 210)),
            GlobalZIndex(-1),
            Node {
                position_type: PositionType::Absolute,
                padding: UiRect::axes(Val::Px(5.0), Val::Px(2.0)),
                display: Display::None,
                ..default()
            },
        ));
    }
}

fn bar_button(parent: &mut ChildSpawnerCommands, label: &str, note: &str, action: CoButton) {
    parent.spawn((
        action,
        crate::tooltip::Tip::new(note),
        Interaction::None,
        FocusPolicy::Block,
        crate::audio::ClickSound,
        BackgroundColor(Color::srgb_u8(70, 56, 38)),
        BorderColor::all(EDGE),
        Node {
            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        },
        children![(
            Text::new(label),
            TextFont::from_font_size(13.0),
            TextColor(CREAM)
        )],
    ));
}

/// The companies of the battle we may order: our own village's (side 0), or the one our army
/// attacks (side 1).
fn read(session: Option<NonSend<Session>>, mut control: ResMut<CompanyControl>, time: Res<Time>) {
    let Some(session) = session else { return };
    let world = session.world();
    if !world.battle_active() {
        if !control.cos.is_empty() || !control.selected.is_empty() || control.pending.is_some() {
            *control = CompanyControl::default();
        }
        return;
    }
    let now = time.elapsed_secs();
    if now - control.read_at < 0.25 && !control.cos.is_empty() {
        return;
    }
    control.read_at = now;
    control.side = if session.is_village() { 0 } else { 1 };
    control.cos = parse(&world.battle_companies_flat());
    let cos = control.cos.clone();
    let side = control.side;
    control
        .selected
        .retain(|id| cos.iter().any(|c| c.id == *id && c.side == side));
}

/// Our company with a soldier standing within reach of a point on the ground.
fn company_at(session: &Session, side: u8, p: Vec2, reach: f32) -> Option<u16> {
    const STRIDE: usize = 14;
    let world = session.world();
    let units = world.battle_units_flat();
    let of = world.battle_unit_companies();
    units
        .chunks_exact(STRIDE)
        .zip(of)
        .filter(|(u, co)| u[0] as u8 == side && u[6] > 0.0 && *co > 0)
        .map(|(u, co)| (Vec2::new(u[2], u[3]).distance(p), co))
        .filter(|(d, _)| *d < reach)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, co)| co)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn input(
    keys: Res<crate::key_bindings::StrategyKeys>,
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    scene: Res<WorldScene>,
    help: Res<HelpState>,
    menu: Res<ConstructionMenu>,
    session: Option<NonSendMut<Session>>,
    mut battle: ResMut<BattleControls>,
    mut control: ResMut<CompanyControl>,
    buttons: Query<(&Interaction, &CoButton), Changed<Interaction>>,
    hovered: Query<&Interaction, With<CoButton>>,
) {
    let Some(mut session) = session else { return };
    if session.is_replay() || !session.world().battle_active() {
        return;
    }
    let add = keys.any_pressed([
        KeyCode::ShiftLeft,
        KeyCode::ShiftRight,
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
    ]);
    let mut orders = Vec::new();
    for (interaction, button) in &buttons {
        if *interaction != Interaction::Pressed {
            continue;
        }
        battle.consumed_click = true;
        match *button {
            CoButton::Act(i) => orders = control.act(BUTTONS[usize::from(i)].0),
            CoButton::Pick(i) => {
                if !control.pick_kind(PICKS[usize::from(i)].0, add) {
                    session.tell(
                        "You have no such company in the fight.".into(),
                        crate::news::Tone::Info,
                    );
                }
            }
            CoButton::Company(id) => {
                let foe = control
                    .cos
                    .iter()
                    .any(|c| c.id == id && c.side != control.side);
                if foe {
                    // a click on an enemy's plate with companies selected: attack it
                    if let Some(c) = control.cos.iter().find(|c| c.id == id).copied()
                        && !control.selected.is_empty()
                    {
                        let mode = control.pending.take().unwrap_or(HOLD);
                        orders = control.orders_at(c.at, mode);
                    }
                } else if id > 0 {
                    control.pick_company(id, add);
                }
            }
        }
    }
    if help.captures_input() || menu.captures_input() {
        send(&mut session, &orders);
        return;
    }
    if !control.selected.is_empty() {
        for (key, act) in [
            (KeyCode::KeyL, Act::Hold),
            (KeyCode::KeyO, Act::HoldFire),
            (KeyCode::KeyU, Act::Double),
        ] {
            if keys.just_pressed(key) {
                orders = control.act(act);
            }
        }
    }
    if keys.just_pressed(KeyCode::Escape) {
        control.cancel();
    }
    let over_ui = hovered.iter().any(|i| *i != Interaction::None);
    let cursor = window.cursor_position();
    let origin = scene.ground().origin();
    let ground = |cursor: Vec2| {
        let ray = camera.0.viewport_to_world(camera.1, cursor).ok()?;
        scene.ground().pick(ray).map(|at| at + origin)
    };
    // A group order waiting for its point has the click (battle_controls).
    let free = !battle.consumed_click && !over_ui;
    if free
        && mouse.just_pressed(MouseButton::Left)
        && let Some(at) = cursor.and_then(ground)
    {
        if let Some(mode) = control.pending.filter(|_| !control.selected.is_empty()) {
            control.pending = None;
            orders = control.orders_at(at, mode);
            battle.consumed_click = true;
        } else if let Some(id) = company_at(&session, control.side, at, 2.2) {
            control.pick_company(id, add);
            battle.consumed_click = true;
        } else if !add && !control.selected.is_empty() {
            control.selected.clear();
            control.pending = None;
        }
    }
    // The right button: a click marches (or attacks), a drag forms a line.
    if control.wants_right() && !over_ui {
        if mouse.just_pressed(MouseButton::Right)
            && let Some((screen, at)) = cursor.and_then(|c| Some((c, ground(c)?)))
        {
            control.line = Some(Line {
                start: at,
                screen,
                drawn: false,
                placed: Vec::new(),
            });
        }
        if mouse.pressed(MouseButton::Right)
            && let (Some(c), Some(line)) = (cursor, control.line.as_ref())
            && (line.drawn || c.distance(line.screen) >= 8.0)
            && let Some(at) = ground(c)
        {
            let sel = control.chosen();
            let placed = line_up(&sel, line.start, at);
            let world = session.world();
            let dots: Vec<Vec2> = placed
                .iter()
                .flat_map(|p| {
                    let flags = sel.iter().find(|c| c.id == p.id).map_or(0, |c| c.flags);
                    world
                        .co_preview(p.id, p.at.x, p.at.y, p.angle, p.files.min(30) as u8, flags)
                        .chunks_exact(2)
                        .map(|v| Vec2::new(v[0], v[1]))
                        .collect::<Vec<_>>()
                })
                .collect();
            control.dots = dots;
            if let Some(line) = control.line.as_mut() {
                line.drawn = true;
                line.placed = placed;
            }
        }
        if mouse.just_released(MouseButton::Right)
            && let Some(line) = control.line.take()
        {
            control.dots.clear();
            let mode = control.pending.take().unwrap_or(HOLD);
            if line.drawn {
                let sel = control.chosen();
                orders = line
                    .placed
                    .iter()
                    .map(|p| CoOrder {
                        id: p.id,
                        mode,
                        at: p.at,
                        angle: p.angle,
                        files: p.files,
                        flags: sel.iter().find(|c| c.id == p.id).map_or(0, |c| c.flags),
                    })
                    .collect();
            } else {
                orders = control.orders_at(line.start, mode);
            }
        }
    } else if control.line.take().is_some() {
        control.dots.clear();
    }
    send(&mut session, &orders);
    if !orders.is_empty() {
        control.read_at = -1.0;
    }
}

fn send(session: &mut Session, orders: &[CoOrder]) {
    if orders.is_empty() {
        return;
    }
    if !session.order_companies(orders) {
        session.tell(
            "The order could not be given.".into(),
            crate::news::Tone::Bad,
        );
    }
}

#[allow(clippy::type_complexity)]
fn draw_bar(
    session: Option<NonSend<Session>>,
    control: Res<CompanyControl>,
    help: Res<HelpState>,
    bar: Option<Single<&mut Node, With<Bar>>>,
    mut text: Query<(&mut Text, &mut Node), (With<BarText>, Without<Bar>)>,
    mut hint: Query<&mut Node, (With<Hint>, Without<Bar>, Without<BarText>)>,
    mut buttons: Query<
        (&CoButton, &Interaction, &mut Node, &mut BackgroundColor),
        (Without<Bar>, Without<Plate>, Without<BarText>, Without<Hint>),
    >,
) {
    let (Some(session), Some(mut bar)) = (session, bar) else {
        return;
    };
    let show = session.world().battle_active() && !help.is_open() && !control.cos.is_empty();
    let display = if show { Display::Flex } else { Display::None };
    if bar.display != display {
        bar.display = display;
    }
    if !show {
        return;
    }
    let sel = control.chosen();
    let line = selection_text(&sel)
        + match control.pending {
            Some(FOCUS) => " · click where to attack",
            Some(FALL_BACK) => " · click where to fall back to",
            _ => "",
        };
    let when = |shown: bool| if shown { Display::Flex } else { Display::None };
    for (mut t, mut node) in &mut text {
        if node.display != when(!line.is_empty()) {
            node.display = when(!line.is_empty());
        }
        if t.0 != line {
            t.0 = line.clone();
        }
    }
    for mut node in &mut hint {
        if node.display != when(!sel.is_empty()) {
            node.display = when(!sel.is_empty());
        }
    }
    let all = |f: &dyn Fn(&Company) -> bool| !sel.is_empty() && sel.iter().all(f);
    let kinds: Vec<u8> = control
        .cos
        .iter()
        .filter(|c| c.side == control.side)
        .map(|c| c.kind)
        .collect();
    for (button, interaction, mut node, mut colour) in &mut buttons {
        let (visible, on) = match *button {
            CoButton::Pick(i) => (
                PICKS[usize::from(i)].0.is_none_or(|k| kinds.contains(&k)),
                false,
            ),
            CoButton::Act(i) => {
                let act = BUTTONS[usize::from(i)].0;
                let on = match act {
                    Act::Attack => control.pending == Some(FOCUS),
                    Act::FallBack => control.pending == Some(FALL_BACK),
                    Act::HoldFire => all(&|c| c.flags & HOLD_FIRE != 0),
                    Act::Double => all(&|c| c.flags & DOUBLE_RANK != 0),
                    Act::Aggressive => all(&|c| c.stance == AGGRESSIVE),
                    Act::Defensive => all(&|c| c.stance == DEFENSIVE),
                    _ => false,
                };
                let visible =
                    !sel.is_empty() && (act != Act::HoldFire || sel.iter().any(|c| c.kind == 1));
                (visible, on)
            }
            CoButton::Company(_) => continue,
        };
        let display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        let next = if on {
            Color::srgb_u8(140, 108, 52)
        } else if *interaction != Interaction::None {
            Color::srgb_u8(92, 74, 50)
        } else {
            Color::srgb_u8(70, 56, 38)
        };
        if colour.0 != next {
            colour.0 = next;
        }
    }
}

/// A plate over every company near enough: its kind, strength and health; ours in cream, the
/// enemy's red, the selected gold.
#[allow(clippy::type_complexity)]
fn draw_plates(
    session: Option<NonSend<Session>>,
    control: Res<CompanyControl>,
    help: Res<HelpState>,
    scene: Res<WorldScene>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    ui_scale: Res<UiScale>,
    mut plates: Query<
        (
            &Plate,
            &mut Node,
            &mut Afloat,
            &mut CoButton,
            &mut BackgroundColor,
            &mut BorderColor,
            &Children,
        ),
        Without<PlateFill>,
    >,
    mut texts: Query<&mut Text, With<PlateText>>,
    mut fills: Query<(&mut Node, &mut BackgroundColor), (With<PlateFill>, Without<Plate>)>,
    children: Query<&Children>,
    mut goals: Query<
        (&GoalTag, &mut Node, &mut Afloat, &mut Text),
        (Without<Plate>, Without<PlateFill>, Without<PlateText>),
    >,
) {
    let active = session.as_ref().is_some_and(|s| s.world().battle_active()) && !help.is_open();
    let (cam, at) = *camera;
    let origin = scene.ground().origin();
    let to_screen = |p: Vec2, lift: f32| -> Option<Vec2> {
        let scene_p = p - origin;
        let y = scene.ground().height_afar(scene_p).unwrap_or(0.0).max(0.0) + lift;
        let world = Vec3::new(scene_p.x, y, scene_p.y);
        (world.distance(at.translation()) < PLATE_FAR)
            .then(|| cam.on_screen(at, world))
            .flatten()
            .map(|at| at / ui_scale.0)
    };
    let mut shown: Vec<(Company, Vec2)> = Vec::new();
    if active {
        let mut order: Vec<&Company> = control.cos.iter().collect();
        order.sort_by_key(|c| !control.selected.contains(&c.id));
        for c in order {
            let Some(p) = to_screen(c.at, if c.kind == 3 { 3.6 } else { 2.8 }) else {
                continue;
            };
            if shown
                .iter()
                .any(|(_, q)| (q.x - p.x).abs() < 54.0 && (q.y - p.y).abs() < 20.0)
            {
                continue;
            }
            shown.push((*c, p));
            if shown.len() == PLATES {
                break;
            }
        }
    }
    for (plate, mut node, mut place, mut button, mut background, mut border, kids) in &mut plates {
        let Some((c, p)) = shown.get(plate.0) else {
            if node.display != Display::None {
                node.display = Display::None;
            }
            continue;
        };
        crate::battle_view::show(&mut node, &mut place, Afloat::corner(*p - Vec2::splat(30.0)));
        *button = CoButton::Company(c.id);
        let mine = c.side == control.side;
        let selected = mine && control.selected.contains(&c.id);
        background.0 = if mine {
            Color::srgb_u8(236, 222, 190)
        } else {
            Color::srgb_u8(214, 150, 130)
        };
        *border = BorderColor::all(if selected { GOLD } else { EDGE });
        let edge = UiRect::all(Val::Px(if selected { 2.0 } else { 1.0 }));
        if node.border != edge {
            node.border = edge;
        }
        for kid in kids.iter() {
            if let Ok(mut text) = texts.get_mut(kid) {
                let label = format!(
                    "{} {}{}",
                    plural(c.kind),
                    c.alive,
                    if c.flags & HOLD_FIRE != 0 { " HF" } else { "" }
                );
                if text.0 != label {
                    text.0 = label;
                }
            }
            for inner in children.get(kid).into_iter().flatten() {
                if let Ok((mut fill, mut colour)) = fills.get_mut(*inner) {
                    let width = Val::Percent((c.hp.clamp(0.0, 1.0) * 100.0).round());
                    if fill.width != width {
                        fill.width = width;
                    }
                    colour.0 = if c.hp > 0.6 {
                        Color::srgb_u8(110, 160, 80)
                    } else if c.hp > 0.3 {
                        Color::srgb_u8(214, 160, 60)
                    } else {
                        Color::srgb_u8(186, 64, 48)
                    };
                }
            }
        }
    }
    // where each selected company on the move is going
    let labels: Vec<(String, Vec2)> = if active {
        control
            .chosen()
            .iter()
            .filter_map(|c| Some((goal_label(c)?, to_screen(c.goal, 0.9)?)))
            .collect()
    } else {
        Vec::new()
    };
    for (tag, mut node, mut place, mut text) in &mut goals {
        match labels.get(tag.0) {
            Some((label, p)) => {
                crate::battle_view::show(&mut node, &mut place, Afloat::corner(*p - Vec2::new(50.0, 22.0)));
                if text.0 != *label {
                    text.0 = label.clone();
                }
            }
            None if node.display != Display::None => node.display = Display::None,
            None => {}
        }
    }
}

/// The routes of the selected companies and the places along a line being drawn.
fn draw_ground(
    session: Option<NonSend<Session>>,
    control: Res<CompanyControl>,
    scene: Res<WorldScene>,
    mut gizmos: Gizmos,
) {
    let Some(session) = session else { return };
    if !session.world().battle_active() {
        return;
    }
    let origin = scene.ground().origin();
    let lift = |p: Vec2| {
        let s = p - origin;
        Vec3::new(
            s.x,
            scene.ground().height_afar(s).unwrap_or(0.0).max(0.0) + 0.15,
            s.y,
        )
    };
    for dot in &control.dots {
        gizmos.circle(
            Isometry3d::new(
                lift(*dot),
                Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
            ),
            0.42,
            Color::srgba_u8(242, 210, 122, 220),
        );
    }
    for id in &control.selected {
        let route = session.world().company_route(*id);
        if route.len() < 4 {
            continue;
        }
        gizmos.linestrip(
            route.chunks_exact(2).map(|p| lift(Vec2::new(p[0], p[1]))),
            Color::srgba_u8(242, 210, 122, 200),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn company(id: u16, side: u8, kind: u8, alive: u32, x: f32) -> Company {
        Company {
            id,
            side,
            kind,
            alive,
            at: Vec2::new(x, 0.0),
            facing: Vec2::Y,
            files: 10,
            hp: 1.0,
            morale: 1.0,
            ..default()
        }
    }

    #[test]
    fn companies_line_up_along_a_line_and_face_across_it() {
        let cos = [company(1, 0, 0, 20, 0.0), company(2, 0, 2, 20, 10.0)];
        let placed = line_up(&cos, Vec2::new(0.0, 20.0), Vec2::new(30.0, 20.0));
        assert_eq!(placed.len(), 2);
        // in the order they stand along the line, each in its half
        assert_eq!(placed[0].id, 1);
        assert!(placed[0].at.x < placed[1].at.x);
        assert!(placed.iter().all(|p| (p.at.y - 20.0).abs() < 1e-4));
        // they come from below (y = 0), so they face up the field (+y)
        assert!((placed[0].angle - std::f32::consts::FRAC_PI_2).abs() < 1e-4);
        // a click is a move: they keep their places round the point
        let moved = move_to(&cos, Vec2::new(5.0, 40.0));
        assert_eq!(moved[1].at - moved[0].at, Vec2::new(10.0, 0.0));
    }

    #[test]
    fn words_and_flags_of_the_selection() {
        let mut a = company(1, 0, 1, 12, 0.0);
        a.flags = HOLD_FIRE;
        let b = company(2, 0, 1, 8, 4.0);
        assert_eq!(
            toggled_flags(&[a, b], HOLD_FIRE),
            vec![HOLD_FIRE, HOLD_FIRE]
        );
        assert_eq!(toggled_flags(&[a, a], HOLD_FIRE), vec![0, 0]);
        assert_eq!(
            selection_text(&[b]),
            "1 company selected · Archers · 8 soldiers · Following orders"
        );
        a.mode = HOLD;
        assert_eq!(order_text(&a, true), "Marching · Hold fire");
        a.goal = Vec2::new(0.0, 30.0);
        assert_eq!(goal_label(&a).as_deref(), Some("Advance here · Archers"));
        let foe = company(9, 1, 0, 10, 3.0);
        assert_eq!(
            foe_near(&[a, foe], 0, Vec2::new(2.0, 0.0), 5.0).map(|c| c.id),
            Some(9)
        );
    }
}
