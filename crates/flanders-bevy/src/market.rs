//! The market's stalls, as the browser's `marketHtml`: in the Selected pane of a market, every
//! good with what is left, when it is full again, its price in gold and +10 / +50 / All. The
//! Village pane's "Visit market" steward button finds the market and opens it.
#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.

use bevy::{prelude::*, ui::FocusPolicy};

use super::{Action, BUILDING_ICONS, ConstructionMenu, PAPER_INK, RESOURCES, icon_node, ledger};
use crate::{
    camera::Orbit,
    news::{News, Tone},
    scene::WorldScene,
    session::Session,
    ui_fonts::UiFonts,
};

const MARKET: u8 = 28;
const GOLD: usize = 8;
const TOOLS: u8 = 11;
const PAPER_2: Color = Color::srgb_u8(228, 213, 176);

/// The stall list under a selected market's card.
#[derive(Component)]
pub(super) struct MarketSheet;

/// The Village pane's "Visit market" button, shown while the village has a market.
#[derive(Component)]
pub(super) struct VisitButton;

/// The Village pane's "Find a ruin" button, shown while the village has ruins (kept here with
/// the market's: both steward buttons come and go with what the village has).
#[derive(Component)]
pub(super) struct RuinButton;

pub(super) fn layout(panel: &mut ChildSpawnerCommands) {
    panel.spawn((
        MarketSheet,
        Node {
            display: Display::None,
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(8.0),
            margin: UiRect::top(Val::Px(6.0)),
            ..default()
        },
    ));
}

/// One stall: `World::market_goods` gives six numbers a good.
struct Stall {
    resource: u8,
    left: i32,
    cap: i32,
    refill: i32,
    price: i32,
    days: i32,
}

fn stalls(goods: &[i32]) -> Vec<Stall> {
    goods
        .chunks_exact(6)
        .map(|good| Stall {
            resource: good[0] as u8,
            left: good[1],
            cap: good[2],
            refill: good[3],
            price: good[4],
            days: good[5],
        })
        .collect()
}

impl Stall {
    fn cost(&self, count: i32) -> i32 {
        (self.price * count + 99) / 100
    }

    /// As many as the stall has, the gold pays for and the stores hold.
    fn most(&self, gold: i32, held: i32, room: i32) -> i32 {
        self.left
            .min(room - held)
            .min(gold * 100 / self.price.max(1))
            .max(0)
    }

    fn can(&self, count: i32, gold: i32, held: i32, room: i32) -> bool {
        self.left >= count && gold >= self.cost(count) && held + count <= room
    }
}

fn price_text(price: i32) -> String {
    if price % 100 == 0 {
        format!("{} each", price / 100)
    } else {
        format!("{:.2} each", price as f32 / 100.0)
    }
}

/// Whether a market is chosen that stands: nobody sells on a building site, also not while another market is open.
fn at_a_market(session: &Session) -> bool {
    let chosen = session.selected().filter(|key| key.kind == MARKET).and_then(|_| session.inspect_building());
    chosen.is_some_and(|(index, _)| session.world().buildings_flat()[index as usize * 10] as u8 == MARKET)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update_market(
    mut commands: Commands,
    menu: Res<ConstructionMenu>,
    session: Option<NonSend<Session>>,
    fonts: Res<UiFonts>,
    atlas: Option<Res<ledger::IconAtlas>>,
    sheet: Option<
        Single<(Entity, &mut Node), (With<MarketSheet>, Without<VisitButton>, Without<RuinButton>)>,
    >,
    mut visit: Query<(&mut Node, Has<RuinButton>), Or<(With<VisitButton>, With<RuinButton>)>>,
    mut seen: Local<Vec<i32>>,
) {
    let (Some(session), Some(atlas), Some(sheet)) = (session, atlas, sheet) else {
        return;
    };
    let (entity, mut node) = sheet.into_inner();
    let world = session.world();
    let goods = world.market_goods();
    let has_market = !goods.is_empty();
    let has_ruins = !world.ruins_flat().is_empty();
    for (mut button, ruin) in &mut visit {
        let display = if (ruin && has_ruins) || (!ruin && has_market) {
            Display::Flex
        } else {
            Display::None
        };
        if button.display != display {
            button.display = display;
        }
    }
    let open = menu.shown
        && menu.pane == ledger::Pane::Selected
        && at_a_market(&session)
        && has_market;
    if !open {
        if node.display != Display::None {
            node.display = Display::None;
            seen.clear();
        }
        return;
    }
    let stock = world.stocks();
    let room = world.storage_limit();
    let day = game_core::DAY as i64;
    let hours = ((day - world.tick() as i64 % day) * 24 + day - 1) / day;
    // Redrawn only when something it shows changed, so the buttons keep their hover.
    let mut signature = goods.clone();
    signature.extend([stock[GOLD], room, hours as i32]);
    signature.extend(
        stalls(&goods)
            .iter()
            .map(|stall| stock[usize::from(stall.resource)]),
    );
    if *seen == signature && node.display == Display::Flex {
        return;
    }
    *seen = signature;
    node.display = Display::Flex;
    commands.entity(entity).despawn_children();
    let gold = stock[GOLD];
    commands.entity(entity).with_children(|sheet| {
        sheet.spawn((
            Text::new("Market"),
            TextFont::from_font_size(19.0).with_font(fonts.display.clone()),
            TextColor(PAPER_INK),
        ));
        for stall in stalls(&goods) {
            let held = stock[usize::from(stall.resource)];
            let emergency = stall.resource == TOOLS;
            let name = RESOURCES
                .get(usize::from(stall.resource))
                .copied()
                .unwrap_or("Goods");
            let when = if stall.left >= stall.cap {
                "full".to_string()
            } else {
                format!(
                    "full in {} day{}",
                    stall.days,
                    if stall.days == 1 { "" } else { "s" }
                )
            };
            sheet
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(4.0),
                    padding: UiRect::vertical(Val::Px(6.0)),
                    border: UiRect::bottom(Val::Px(1.0)),
                    ..default()
                })
                .insert(BorderColor::all(Color::srgba_u8(110, 85, 50, 70)))
                .with_children(|row| {
                    row.spawn(Node {
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(6.0),
                        ..default()
                    })
                    .with_children(|line| {
                        line.spawn(icon_node(
                            &atlas.0,
                            BUILDING_ICONS + usize::from(stall.resource),
                            18.0,
                        ));
                        line.spawn((
                            Text::new(name),
                            TextFont::from_font_size(16.0).with_font(fonts.roman.clone()),
                            TextColor(PAPER_INK),
                            Node {
                                flex_grow: 1.0,
                                ..default()
                            },
                        ));
                        line.spawn(icon_node(&atlas.0, BUILDING_ICONS + GOLD, 14.0));
                        line.spawn((
                            Text::new(price_text(stall.price)),
                            TextFont::from_font_size(14.0),
                            TextColor(PAPER_INK),
                        ));
                    });
                    let refill = if emergency {
                        "one tool restocks every 3 days".to_string()
                    } else {
                        format!("refills {} a day", stall.refill)
                    };
                    row.spawn((
                        Text::new(format!(
                            "{} / {} left · {when} · {refill}",
                            stall.left, stall.cap
                        )),
                        TextFont::from_font_size(13.0),
                        TextColor(ledger::INK_SOFT),
                    ));
                    row.spawn(Node {
                        column_gap: Val::Px(5.0),
                        ..default()
                    })
                    .with_children(|buttons| {
                        let (small, large) = if emergency { (1, 2) } else { (10, 50) };
                        for count in [small, large] {
                            buy_button(
                                buttons,
                                format!("+{count}"),
                                stall.resource,
                                count,
                                stall.can(count, gold, held, room),
                            );
                        }
                        let most = stall.most(gold, held, room);
                        let label = if most > 0 {
                            format!("All ({most}, {} gold)", stall.cost(most))
                        } else {
                            "All".to_string()
                        };
                        buy_button(buttons, label, stall.resource, most, most > 0);
                    });
                    if emergency {
                        row.spawn((
                            Text::new(
                                "Emergency tools · 15 gold each · one restocks every 3 days · \
                                 shared limit of 2 across all markets.",
                            ),
                            TextFont::from_font_size(13.0),
                            TextColor(ledger::INK_SOFT),
                        ));
                    }
                });
        }
        super::page::draw(sheet, &fonts, &[super::page::Block::Buttons(vec![("Trade over sea".into(), Some(Action::HarbourPage), super::page::Look::Plain)])]);
        sheet.spawn((
            Text::new(format!(
                "Buy with gold at a markup. Basic goods restock at the turn of every day (next in \
                 {hours} hours). Grander markets stock more basic goods."
            )),
            TextFont::from_font_size(13.0),
            TextColor(ledger::INK_SOFT),
        ));
    });
}

/// A paper button; one that cannot be used now is faded and does nothing, as `disabled`.
fn buy_button(
    parent: &mut ChildSpawnerCommands,
    label: String,
    resource: u8,
    count: i32,
    on: bool,
) {
    let mut button = parent.spawn((
        Node {
            flex_grow: 1.0,
            justify_content: JustifyContent::Center,
            padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        },
        BackgroundColor(PAPER_2),
        BorderColor::all(if on {
            PAPER_INK
        } else {
            Color::srgba_u8(56, 40, 26, 80)
        }),
        children![(
            Text::new(label),
            TextFont::from_font_size(14.0),
            TextColor(if on {
                PAPER_INK
            } else {
                Color::srgba_u8(56, 40, 26, 110)
            }),
        )],
    ));
    if on {
        button.insert((
            Interaction::None,
            FocusPolicy::Block,
            ledger::PaperStyle,
            crate::audio::ClickSound,
            Action::Buy { resource, count },
        ));
    }
}

/// Buying, and the steward's "Visit market": the market is selected and the view goes to it.
pub(super) fn market_clicks(
    buttons: Query<(&Interaction, &Action), Changed<Interaction>>,
    mut session: Option<NonSendMut<Session>>,
    mut news: ResMut<News>,
    orbit: Option<Single<&mut Orbit, With<Camera3d>>>,
    scene: Res<WorldScene>,
) {
    let Some(session) = session.as_mut() else {
        return;
    };
    let mut orbit = orbit;
    for (interaction, action) in &buttons {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match action {
            Action::Buy { resource, count } => {
                let name = RESOURCES
                    .get(usize::from(*resource))
                    .copied()
                    .unwrap_or("goods");
                match session.buy(*resource, *count) {
                    0 => news.notice(
                        format!("Bought {count} {}.", name.to_lowercase()),
                        Tone::Good,
                    ),
                    code => news.notice(
                        match code {
                            -2 => "The stalls have not that much left.",
                            -6 => "You cannot pay for that.",
                            -7 => "The stores have no room for that.",
                            _ => "That is not for sale.",
                        },
                        Tone::Bad,
                    ),
                }
            }
            Action::VisitMarket => {
                if let Some(at) = session.select_first(MARKET)
                    && let Some(orbit) = orbit.as_mut()
                {
                    let y = scene
                        .ground()
                        .height(at)
                        .unwrap_or(scene.centre_height())
                        .max(0.0);
                    orbit.recenter(Vec3::new(at.x, y, at.y));
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_sells_on_a_building_site() {
        let mut world = game_core::World::new(1337, 0, 0);
        world.enable_build_time();
        let build = |world: &mut game_core::World| {
            world.cheat(3, 0, 0);
            let spots = [(22, 0), (-22, 0), (0, 22), (0, -22), (30, 30), (-30, -30)];
            assert!(spots.iter().any(|&(x, y)| world.place(MARKET, x, y, 0) >= 0));
            world.buildings_flat().len() as u32 / 10 - 1
        };
        let look = |world: &game_core::World| Session::new(game_core::world_restore(&world.snapshot()).unwrap(), None);
        let first = build(&mut world);
        let mut session = look(&world);
        session.select_first(MARKET).expect("the site can be chosen");
        assert!(session.selected().is_some_and(|key| key.kind == MARKET) && !at_a_market(&session));
        assert!(world.market_goods().is_empty() && world.buy(0, 1) == -1);
        for _ in 0..20 * game_core::DAY {
            if world.buildings_flat()[first as usize * 10] as u8 == MARKET {
                break;
            }
            world.cheat(3, 0, 0);
            world.step();
        }
        // A second one is being built: it has no stalls yet, and "Visit market" goes to the first.
        let second = build(&mut world);
        let mut session = look(&world);
        assert!(!world.market_goods().is_empty());
        session.select_index(second);
        assert!(session.selected().is_some_and(|key| key.kind == MARKET) && !at_a_market(&session));
        session.select_first(MARKET);
        assert!(at_a_market(&session) && session.inspect_building().map(|(index, _)| index) == Some(first));
    }

    #[test]
    fn stalls_price_and_limit_as_the_browser() {
        // Wood: 40 of 60 left, refills 20, 1.25 gold each, full in 1 day.
        let goods = stalls(&[0, 40, 60, 20, 125, 1]);
        let wood = &goods[0];
        assert_eq!(wood.cost(10), 13);
        assert_eq!(price_text(wood.price), "1.25 each");
        assert_eq!(price_text(300), "3 each");
        // 30 gold buys 24; the stores hold 15 more; the stall has 40.
        assert_eq!(wood.most(30, 85, 100), 15);
        assert_eq!(wood.most(30, 0, 1000), 24);
        assert!(wood.can(10, 13, 0, 100));
        assert!(!wood.can(10, 12, 0, 100));
        assert!(!wood.can(50, 1000, 0, 1000));
    }
}
