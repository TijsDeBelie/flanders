//! The page of a territory: whose it is, what it pays, and what it takes to win it, keep it or calm its people. As
//! little of it in words as possible; what a mark means is in the note beside the pointer.

use bevy::prelude::*;
use game_core::shires::{GARRISON, GOLD as PAY, REVOLT_GOLD, REVOLT_MEALS, REVOLT_MOST, Revolt, SETTLED, WATCHMEN, shires};

use super::{
    Action, BUILDING_ICONS, HUD_ICONS, PAPER_2, PAPER_EDGE, PAPER_INK, icon_node,
    selected::{GOLD_EDGE, act, button_row, heading, muted, paragraph},
    wild_page::{PlaceFacts, PlaceOrder, armies},
};
use crate::{construction::ledger::INK_SOFT, territories::Facts, tooltip::Tip, ui_fonts::UiFonts};

const GOOD: Color = Color::srgb_u8(63, 122, 46);
const BAD: Color = super::BAD_INK;
const FILLED: Color = Color::srgb_u8(201, 160, 78);
/// Half of what is there now, for what the coming night adds.
const COMING: Color = Color::srgb_u8(168, 192, 138);

const HOUSE: usize = 0;
const CHAPEL: usize = 17;
const PREACHER: usize = HUD_ICONS;
const SHRINE: usize = 85;
const COIN: usize = BUILDING_ICONS + 8;
const BREAD: usize = BUILDING_ICONS + 14;
const SHIELD: usize = HUD_ICONS + 1;
const GRAVE: usize = 40;
const SPEAR: usize = HUD_ICONS + 8;

/// One mark of the page: a picture, what it counts, and how that stands.
struct Mark {
    icon: usize,
    figure: String,
    state: String,
    good: Option<bool>,
    tip: String,
}

pub(super) fn page(body: &mut ChildSpawnerCommands, fonts: &UiFonts, icons: &Handle<Image>, facts: &PlaceFacts, of: &Facts) {
    let place = &facts.place;
    holder(body, of, place.done);
    pay(body, icons, of);
    match &of.revolt {
        Some(revolt) => in_revolt(body, fonts, icons, revolt),
        None if place.done => ours(body, fonts, icons, of, place.a.max(0) as u32),
        None => {
            if !to_win(body, fonts, icons, of) {
                return in_faith(body, fonts, icons, of);
            }
        }
    }
    if of.revolt.is_some() || !place.done {
        armies(body, fonts, facts);
    }
    in_faith(body, fonts, icons, of);
}

/// How far its people have been brought to the faith, and the next step.
fn in_faith(body: &mut ChildSpawnerCommands, fonts: &UiFonts, icons: &Handle<Image>, of: &Facts) {
    let Some(faith) = &of.faith else { return };
    let pays = [0, 1, 2, 4][usize::from(faith.level.min(3))];
    headline(body, fonts, "Faith", &if pays > 0 { format!("+{pays} every day") } else { String::new() }, GOOD);
    let steps = [(PREACHER, "Preached", "A priest has told its people about the faith: 1 faith a day."), (SHRINE, "Shrine", "People pray at a shrine: 2 faith a day."), (CHAPEL, "Church", "A church of its own: 4 faith a day.")];
    let steps = steps.iter().zip(1u8..).map(|(&(icon, name, tip), step)| Mark {
        icon,
        figure: name.into(),
        state: if faith.level >= step { "done" } else if faith.going.is_some() && faith.level + 1 == step { "on his way" } else { "not yet" }.into(),
        good: (faith.level >= step).then_some(true),
        tip: tip.into(),
    });
    marks(body, icons, steps.collect());
    if let Some((_, left)) = faith.going {
        return muted(body, &format!("A priest is on his way: {}.", days(left as u32)));
    }
    if faith.level < 3 {
        let (words, may) = &faith.next;
        button_row(body, |row| act(row, "Send a priest", may.then_some(Action::Place(PlaceOrder::Preach(faith.land))), false));
        muted(body, words);
    }
}

/// One of the territories that the village holds, for the list of them.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Holding {
    land: usize,
    name: String,
    good: (usize, i32),
    men: u32,
    revolt: Option<(String, bool)>,
}

/// The territories that the village holds beside its own, those in revolt first.
pub(super) fn holdings(world: &game_core::World) -> Vec<Holding> {
    let map = shires(world.map_seed());
    let held = world.shires_held().iter().filter_map(|held| {
        let land = usize::from(held.shire);
        let shire = map.list.get(land)?;
        let (good, amount) = shire.good();
        let revolt = world.revolt(land).map(|revolt| outlook(&revolt));
        Some(Holding { land, name: shire.name.clone(), good: (good.into(), amount), men: held.men(), revolt })
    });
    let mut held: Vec<Holding> = held.collect();
    held.sort_by_key(|of| of.revolt.is_none());
    held
}

/// What the village holds: a line for each territory, which leads to it.
pub(super) fn list(body: &mut ChildSpawnerCommands, fonts: &UiFonts, icons: &Handle<Image>, held: &[Holding]) {
    let calm = held.iter().filter(|of| of.revolt.is_none()).count() as i32;
    headline(body, fonts, "Your land", &if calm > 0 { format!("+{} gold every day", calm * PAY) } else { String::new() }, GOOD);
    if held.is_empty() {
        return muted(body, "No territories yet. Send an army to a boundary stone to claim one.");
    }
    body.spawn(Node { flex_direction: FlexDirection::Column, flex_shrink: 0.0, ..default() }).with_children(|lines| {
        for of in held {
            let line = Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(7.0),
                padding: UiRect::axes(Val::Px(4.0), Val::Px(4.0)),
                border: UiRect::bottom(Val::Px(1.0)),
                ..default()
            };
            lines.spawn((line, BorderColor::all(PAPER_EDGE), super::bell::Leads::to(of.land))).with_children(|line| {
                line.spawn(icon_node(icons, super::good_icon(of.good.0), 20.0));
                line.spawn((Text::new(of.name.clone()), TextFont::from_font_size(15.0), TextColor(PAPER_INK), Node { flex_grow: 1.0, ..default() }));
                let (word, ink) = match &of.revolt {
                    Some((word, well)) => (word.clone(), if *well { GOOD } else { BAD }),
                    None if of.men > 0 => (format!("{} soldiers", of.men), INK_SOFT),
                    None => ("Loyal".to_string(), INK_SOFT),
                };
                line.spawn((Text::new(word), TextFont::from_font_size(13.5), TextColor(ink)));
            });
        }
    });
}

/// Whose it is, with their colour as it is on the maps and along the borders.
fn holder(body: &mut ChildSpawnerCommands, of: &Facts, ours: bool) {
    let whose = match &of.holder {
        _ if ours => "Yours".to_string(),
        Some((who, _)) => who.clone(),
        None => "Nobody's".to_string(),
    };
    body.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(7.0), ..default() }).with_children(|line| {
        if let Some([r, g, b]) = of.colour {
            line.spawn((
                Node { width: Val::Px(12.0), height: Val::Px(15.0), border: UiRect::all(Val::Px(1.0)), border_radius: BorderRadius::bottom(Val::Px(6.0)), ..default() },
                BackgroundColor(Color::srgb_u8(r, g, b)),
                BorderColor::all(PAPER_INK),
            ));
        }
        line.spawn((Text::new(whose), TextFont::from_font_size(16.0), TextColor(PAPER_INK)));
    });
}

/// What it brings in, crossed out by a word while it brings in nothing.
fn pay(body: &mut ChildSpawnerCommands, icons: &Handle<Image>, of: &Facts) {
    let resting = of.revolt.is_some();
    body.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(6.0), ..default() }).with_children(|line| {
        let ink = if resting { INK_SOFT } else { PAPER_INK };
        for (icon, amount) in [(COIN, PAY), (super::good_icon(of.good.0), of.good.1)] {
            line.spawn(icon_node(icons, icon, 18.0));
            line.spawn((Text::new(format!("+{amount}")), TextFont::from_font_size(16.0), TextColor(ink), Node { margin: UiRect::right(Val::Px(8.0)), ..default() }));
        }
        line.spawn((Text::new(if resting { "every day, once it is calm" } else { "every day" }), TextFont::from_font_size(13.5), TextColor(INK_SOFT)));
    });
}

/// A heading with a word at the other end of the line.
fn headline(body: &mut ChildSpawnerCommands, fonts: &UiFonts, text: &str, word: &str, colour: Color) {
    body.spawn(Node { align_items: AlignItems::End, justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|line| {
        heading(line, fonts, text);
        line.spawn((Text::new(word), TextFont::from_font_size(15.0), TextColor(colour)));
    });
}

/// Marks beside each other, as wide as each other.
fn marks(body: &mut ChildSpawnerCommands, icons: &Handle<Image>, list: Vec<Mark>) {
    body.spawn((Node { border: UiRect::vertical(Val::Px(1.0)), flex_shrink: 0.0, ..default() }, BorderColor::all(PAPER_EDGE))).with_children(|row| {
        let last = list.len().saturating_sub(1);
        for (at, mark) in list.into_iter().enumerate() {
            row.spawn((
                Node {
                    flex_grow: 1.0,
                    flex_basis: Val::ZERO,
                    min_width: Val::ZERO,
                    padding: UiRect::axes(Val::Px(4.0), Val::Px(8.0)),
                    row_gap: Val::Px(2.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    border: UiRect::right(Val::Px(if at == last { 0.0 } else { 1.0 })),
                    ..default()
                },
                BorderColor::all(PAPER_EDGE),
                Interaction::None,
                Tip::new(mark.tip),
            ))
            .with_children(|cell| {
                cell.spawn(icon_node(icons, mark.icon, 26.0));
                cell.spawn((Text::new(mark.figure), TextFont::from_font_size(16.0), TextColor(PAPER_INK)));
                let ink = match mark.good {
                    Some(true) => GOOD,
                    Some(false) => BAD,
                    None => INK_SOFT,
                };
                cell.spawn((Text::new(mark.state), TextFont::from_font_size(13.0), TextColor(ink)));
            });
        }
    });
}

/// The days between "lost" and "calm", as a row of steps: those that are done, and what tonight brings.
fn track(body: &mut ChildSpawnerCommands, revolt: &Revolt) {
    let most = i32::from(REVOLT_MOST);
    let (done, lacking) = (most - i32::from(revolt.days), revolt.missing().count_ones() as i32);
    let tip = if lacking == 0 {
        "Every night with food, gold and soldiers brings them a step nearer to calm."
    } else {
        "Every night, each thing they lack costs a step. With none left they drive you out."
    };
    body.spawn((Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(3.0), flex_shrink: 0.0, ..default() }, Interaction::None, Tip::new(tip))).with_children(|track| {
        track.spawn(Node { column_gap: Val::Px(2.0), height: Val::Px(14.0), ..default() }).with_children(|row| {
            for step in 0..most {
                let colour = match step {
                    _ if step < done && step >= done - lacking => BAD,
                    _ if step < done => FILLED,
                    _ if step == done && lacking == 0 => COMING,
                    _ => PAPER_2,
                };
                row.spawn((
                    Node { flex_grow: 1.0, height: Val::Percent(100.0), border: UiRect::all(Val::Px(1.0)), border_radius: BorderRadius::all(Val::Px(2.0)), ..default() },
                    BackgroundColor(colour),
                    BorderColor::all(if step < done { GOLD_EDGE } else { PAPER_EDGE }),
                ));
            }
        });
        track.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|ends| {
            for (word, ink) in [("Lost", BAD), ("Calm", GOOD)] {
                ends.spawn((Text::new(word), TextFont::from_font_size(12.5), TextColor(ink)));
            }
        });
    });
}

fn days(n: u32) -> String {
    format!("{n} day{}", if n == 1 { "" } else { "s" })
}

/// How a revolt ends if nothing changes: when, and whether well.
fn outlook(revolt: &Revolt) -> (String, bool) {
    match revolt.missing().count_ones() {
        0 => (format!("Calm in {}", days(revolt.days.into())), true),
        lacking => (format!("Lost in {}", days(u32::from((REVOLT_MOST + 1).saturating_sub(revolt.days)).div_ceil(lacking))), false),
    }
}

fn in_revolt(body: &mut ChildSpawnerCommands, fonts: &UiFonts, icons: &Handle<Image>, revolt: &Revolt) {
    let (word, well) = outlook(revolt);
    headline(body, fonts, "In revolt", &word, if well { GOOD } else { BAD });
    track(body, revolt);
    let stores = |enough: bool| match (revolt.supplied, enough) {
        (false, _) => ("stopped", false),
        (true, true) => ("every day", true),
        (true, false) => ("too few", false),
    };
    let (food, gold) = (stores(revolt.food), stores(revolt.gold));
    let mark = |icon, figure, (state, good): (&str, bool), tip: String| Mark { icon, figure, state: state.into(), good: Some(good), tip };
    marks(body, icons, vec![
        mark(BREAD, format!("{REVOLT_MEALS} meals"), food, "Food for the people, from your stores every day.".into()),
        mark(COIN, format!("{REVOLT_GOLD} gold"), gold, "Gold for the people, from your stores every day.".into()),
        mark(
            SHIELD,
            format!("{WATCHMEN} soldiers"),
            if revolt.soldiers { ("seen", true) } else { ("none seen", false) },
            format!("An army of {WATCHMEN} or more, there or passing on patrol, every two days."),
        ),
    ]);
    button_row(body, |row| {
        act(row, if revolt.supplied { "Stop supplies" } else { "Send supplies" }, Some(Action::Place(PlaceOrder::Supply)), !revolt.supplied);
        act(row, "Give it up", Some(Action::Place(PlaceOrder::Leave)), false);
    });
}

/// How far the village has grown into it.
fn built(of: &Facts) -> Mark {
    let settled = of.built >= SETTLED;
    Mark {
        icon: HOUSE,
        figure: format!("{} / {SETTLED}", of.built.min(SETTLED)),
        state: "buildings".into(),
        good: settled.then_some(true),
        tip: format!("With {SETTLED} buildings of yours it is your land, without soldiers."),
    }
}

/// One of ours, in peace.
fn ours(body: &mut ChildSpawnerCommands, fonts: &UiFonts, icons: &Handle<Image>, of: &Facts, garrison: u32) {
    if of.won {
        return paragraph(body, "Its people are loyal. It needs no soldiers.");
    }
    let settled = of.built >= SETTLED;
    if garrison == 0 && settled {
        return paragraph(body, "Your people live here. It needs no soldiers.");
    }
    heading(body, fonts, "Held by");
    marks(body, icons, vec![
        Mark {
            icon: SHIELD,
            figure: garrison.to_string(),
            state: if garrison == 1 { "soldier" } else { "soldiers" }.into(),
            good: Some(garrison > 0),
            tip: "They eat from your stores. Outlaws may attack them, but keep away from land your patrols pass.".into(),
        },
        built(of),
    ]);
    if garrison > 0 {
        button_row(body, |row| {
            act(row, if settled { "Call the soldiers home" } else { "Give it up" }, Some(Action::Place(PlaceOrder::Leave)), false);
        });
    }
}

/// Somebody else's, or nobody's: what it takes. False when nothing can be done now.
fn to_win(body: &mut ChildSpawnerCommands, fonts: &UiFonts, icons: &Handle<Image>, of: &Facts) -> bool {
    let Some((who, how)) = &of.holder else {
        heading(body, fonts, "Claim it");
        marks(body, icons, vec![
            Mark { icon: SHIELD, figure: GARRISON.to_string(), state: "soldiers stay".into(), good: None, tip: format!("Send an army: {GARRISON} foot soldiers stay to hold it.") },
            built(of),
        ]);
        return true;
    };
    if how.lived {
        muted(body, "Their people live here: it cannot be taken.");
        return false;
    }
    if of.away {
        muted(body, &format!("{who} is away: nobody can take it meanwhile."));
        return false;
    }
    let (need, fallen) = how.storming();
    heading(body, fonts, if of.at_war { "Take this land" } else { "Only in a war" });
    marks(body, icons, vec![
        Mark { icon: SHIELD, figure: (how.men + how.armies).to_string(), state: "defend it".into(), good: None, tip: "Their garrison, and their armies beside the stone.".into() },
        Mark { icon: SPEAR, figure: need.to_string(), state: "men needed".into(), good: None, tip: format!("An army of at least {need} men drives them off.") },
        Mark { icon: GRAVE, figure: fallen.to_string(), state: "will fall".into(), good: (fallen > 0).then_some(false), tip: format!("So many of yours fall; then {GARRISON} foot soldiers stay to hold it.") },
    ]);
    of.at_war
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_tells_how_a_revolt_ends() {
        let revolt = |days, food, soldiers| Revolt { days, food, gold: true, soldiers, supplied: true };
        assert_eq!(outlook(&revolt(8, true, true)), ("Calm in 8 days".into(), true));
        assert_eq!(outlook(&revolt(1, true, true)), ("Calm in 1 day".into(), true));
        // (at more than fourteen days they drive the village out)
        assert_eq!(outlook(&revolt(8, false, true)), ("Lost in 7 days".into(), false));
        assert_eq!(outlook(&revolt(8, false, false)), ("Lost in 4 days".into(), false));
        assert_eq!(outlook(&revolt(14, false, true)), ("Lost in 1 day".into(), false));
    }
}
