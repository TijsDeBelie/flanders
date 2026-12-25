//! Trade with the king on the Crown's chapter (main.ts `crownHtml`): what he buys and sells
//! today, each good with the cart that carries it.

use bevy::prelude::*;

use super::{
    Action, BUILDING_ICONS, ConstructionMenu, PAPER_INK, RESOURCES, icon_node, ledger,
    page::{Look, card, chips, small},
    selected::muted,
};
use crate::{session::Session, ui_fonts::UiFonts};

const GOLD: i32 = 8;
/// What a cart asks for when its goods are to pay for the licence to crenellate.
const WANT_LICENCE: i32 = 200;

#[derive(Component)]
pub(super) struct CrownMarket;

/// A good the Crown deals in today.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Deal {
    good: i32,
    /// The Crown buys it, or else sells it.
    buys: bool,
    /// Hundredths of a coin for one.
    price: i32,
    left: i32,
}

#[derive(Clone, PartialEq, Debug)]
pub(super) struct Facts {
    deals: Vec<Deal>,
    /// What the licence costs, while there is none.
    licence: Option<i32>,
}

fn deals(market: &[i32]) -> Vec<Deal> {
    market
        .chunks_exact(8)
        .filter(|row| matches!(row[3], 1 | 2))
        .map(|row| Deal {
            good: row[0],
            buys: row[3] == 1,
            price: if row[3] == 1 { row[4] } else { row[6] },
            left: row[7],
        })
        .collect()
}

/// How much of a good pays for a licence of `gold` coins.
fn for_the_licence(gold: i32, price: i32) -> i32 {
    let price = price.max(1);
    ((gold * 100 + price - 1) / price).min(500)
}

pub(super) fn update(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    menu: Res<ConstructionMenu>,
    fonts: Res<UiFonts>,
    icons: Option<Res<ledger::IconAtlas>>,
    slot: Option<Single<(Entity, &mut Node), With<CrownMarket>>>,
    mut seen: Local<Option<Facts>>,
) {
    let (Some(session), Some(icons), Some(slot)) = (session, icons, slot) else {
        return;
    };
    let (entity, mut node) = slot.into_inner();
    let world = session.world();
    let facts = menu.guide.shows_crown_market(&session).then(|| {
        let crown = world.crown_flat();
        Facts {
            deals: deals(&world.crown_market_flat()),
            licence: (crown[8] == 0).then_some(crown[9]),
        }
    });
    if *seen == facts {
        return;
    }
    node.display = if facts.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    commands.entity(entity).despawn_children();
    if let Some(facts) = &facts {
        commands
            .entity(entity)
            .with_children(|body| lay_out(body, &fonts, &icons.0, facts));
    }
    *seen = facts;
}

fn lay_out(
    body: &mut ChildSpawnerCommands,
    fonts: &UiFonts,
    icons: &Handle<Image>,
    facts: &Facts,
) {
    card(body, fonts, "Trade with the Crown", |body| rows(body, icons, facts));
}

fn rows(body: &mut ChildSpawnerCommands, icons: &Handle<Image>, facts: &Facts) {
    muted(
        body,
        "Carts are decided when they reach the king: he buys what he lacks and sells what he has to spare, a quota a day, and pays by return cart.",
    );
    if facts.deals.is_empty() {
        muted(body, "The king neither buys nor sells today.");
    }
    for deal in &facts.deals {
        let name = usize::try_from(deal.good)
            .ok()
            .and_then(|good| RESOURCES.get(good))
            .copied()
            .unwrap_or("");
        body.spawn(Node {
            align_items: AlignItems::Center,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(7.0),
            row_gap: Val::Px(4.0),
            ..default()
        })
        .with_children(|row| {
            row.spawn(icon_node(icons, BUILDING_ICONS + deal.good.max(0) as usize, 18.0));
            row.spawn((
                Text::new(format!(
                    "{name}: {} at {}.{:02} ({} more today)",
                    if deal.buys { "buys" } else { "sells" },
                    deal.price / 100,
                    deal.price % 100,
                    deal.left
                )),
                TextFont::from_font_size(15.0),
                TextColor(PAPER_INK),
                Node {
                    flex_grow: 1.0,
                    ..default()
                },
            ));
            let cart = |good, amount, want| {
                (deal.left > 0).then_some(Action::CrownCart { good, amount, want })
            };
            row.spawn(Node {
                ..chips()
            })
            .with_children(|buttons| {
                if deal.buys {
                    let amount = deal.left.min(50);
                    let label = format!("Sell {amount}");
                    small(buttons, label, cart(deal.good, amount, GOLD), Look::Plain, ());
                    if let Some(gold) = facts.licence.filter(|_| deal.left > 0) {
                        let amount = for_the_licence(gold, deal.price);
                        let label = format!("Trade {amount} for the licence");
                        small(buttons, label, cart(deal.good, amount, WANT_LICENCE), Look::Plain, ());
                    }
                } else {
                    small(buttons, "Buy with 100 gold", cart(GOLD, 100, deal.good), Look::Plain, ());
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_king_deals_in_today_is_listed() {
        let market = [
            0, 100, 50, 1, 120, 200, 150, 40, // he buys wood
            1, 100, 100, 0, 120, 200, 150, 40, // no deal in planks
            2, 100, 150, 2, 120, 200, 150, 9, // he sells stone
        ];
        let deals = deals(&market);
        assert_eq!(deals.len(), 2);
        assert_eq!((deals[0].good, deals[0].buys, deals[0].price), (0, true, 120));
        assert_eq!((deals[1].good, deals[1].buys, deals[1].price), (2, false, 150));
    }

    #[test]
    fn the_licence_costs_whole_goods_of_one_cart_at_most() {
        assert_eq!(for_the_licence(100, 150), 67);
        assert_eq!(for_the_licence(100, 0), 500);
    }
}
