//! How the village grew: one small chart for each thing the register writes down every day (register.rs), in a folding
//! sheet of the Village page.

use bevy::prelude::*;

use crate::{register::Day, ui_fonts::UiFonts};

const INK: Color = Color::srgb_u8(52, 36, 22);
const INK_SOFT: Color = Color::srgb_u8(110, 90, 67);
const RULE: Color = Color::srgb_u8(172, 140, 91);
const EARTH: Color = Color::srgb_u8(138, 104, 62);
const WINE: Color = Color::srgb_u8(138, 32, 26);

/// The most bars side by side: with more days than that, one bar stands for a few of them.
const BARS: usize = 48;
const HIGH: f32 = 38.0;

struct Chart {
    title: &'static str,
    of: fn(&Day) -> u32,
    /// Counted since the village began: a bar shows how many were added.
    adds_up: bool,
}

const CHARTS: [Chart; 5] = [
    Chart { title: "Villagers", of: |day| day.people, adds_up: false },
    Chart { title: "Soldiers", of: |day| day.soldiers, adds_up: false },
    Chart { title: "Days of food in store", of: |day| day.food, adds_up: false },
    Chart { title: "Gold", of: |day| day.gold, adds_up: false },
    Chart { title: "Deaths", of: |day| day.dead, adds_up: true },
];

/// The bars of a chart, the first day first.
fn bars(days: &[Day], chart: &Chart) -> Vec<u32> {
    let each = days.len().div_ceil(BARS).max(1);
    let mut before = days.first().map_or(0, chart.of);
    days.chunks(each)
        .map(|part| {
            if chart.adds_up {
                let last = part.last().map_or(before, chart.of);
                last.saturating_sub(std::mem::replace(&mut before, last))
            } else {
                part.iter().map(chart.of).max().unwrap_or(0)
            }
        })
        .collect()
}

/// What stands beside the name of a chart.
fn caption(days: &[Day], chart: &Chart) -> String {
    let now = days.last().map_or(0, chart.of);
    if chart.adds_up {
        return format!("{now} in all");
    }
    format!("now {now}, most {}", days.iter().map(chart.of).max().unwrap_or(0))
}

pub(crate) fn sheet(sheet: &mut ChildSpawnerCommands, fonts: &UiFonts, days: &[Day]) {
    let (Some(first), Some(last)) = (days.first(), days.last()) else { return };
    let soft = |text: String| (Text::new(text), TextFont::from_font_size(12.5), TextColor(INK_SOFT));
    if days.len() < 3 {
        sheet.spawn(soft("The scribe has only just begun. Look again in a few days.".into()));
        return;
    }
    for chart in &CHARTS {
        let bars = bars(days, chart);
        let most = bars.iter().copied().max().unwrap_or(0).max(1) as f32;
        sheet
            .spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(3.0), ..default() })
            .with_children(|block| {
                block.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::End, ..default() })
                    .with_children(|line| {
                        line.spawn((
                            Text::new(chart.title),
                            TextFont::from_font_size(15.0).with_font(fonts.roman.clone()),
                            TextColor(INK),
                        ));
                        line.spawn(soft(caption(days, chart)));
                    });
                block
                    .spawn((
                        Node {
                            height: Val::Px(HIGH + 1.0),
                            align_items: AlignItems::End,
                            column_gap: Val::Px(1.0),
                            border: UiRect::bottom(Val::Px(1.0)),
                            ..default()
                        },
                        BorderColor::all(RULE),
                    ))
                    .with_children(|plot| {
                        for bar in bars {
                            // (something is never drawn as nothing)
                            let high = if bar == 0 { 0.0 } else { (bar as f32 / most * HIGH).max(1.5) };
                            plot.spawn((
                                Node { flex_grow: 1.0, max_width: Val::Px(16.0), height: Val::Px(high), ..default() },
                                BackgroundColor(if chart.adds_up { WINE } else { EARTH }),
                            ));
                        }
                    });
            });
    }
    sheet.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|line| {
        line.spawn(soft(format!("Day {}", first.day)));
        line.spawn(soft(format!("Day {}", last.day)));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn days(count: u32) -> Vec<Day> {
        (1..=count).map(|day| Day { day, people: day * 2, dead: day / 10, ..Day::default() }).collect()
    }

    #[test]
    fn a_long_history_fits_in_the_chart() {
        for count in [3, 47, 48, 49, 400] {
            let days = days(count);
            for chart in &CHARTS {
                assert!((1..=BARS).contains(&bars(&days, chart).len()), "{count} days");
            }
            assert_eq!(bars(&days, &CHARTS[0]).last(), Some(&(count * 2)), "the last bar is today");
        }
    }

    #[test]
    fn deaths_are_counted_a_day_at_a_time() {
        let days = days(40);
        let bars = bars(&days, &CHARTS[4]);
        assert_eq!((bars.len(), bars.iter().sum::<u32>()), (40, 4));
        assert_eq!(caption(&days, &CHARTS[4]), "4 in all");
        assert_eq!(caption(&days, &CHARTS[0]), "now 80, most 80");
    }
}
