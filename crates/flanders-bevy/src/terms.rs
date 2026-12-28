#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! The medieval words on the pages and in the guide. Each is underlined where a text first uses
//! it: pointing at it tells what it means, and a click opens the dictionary (help.rs) there.

use std::{ops::Range, sync::LazyLock};

use bevy::{
    prelude::*,
    text::{TextLayoutInfo, Underline, UnderlineColor},
    ui::{FocusPolicy, UiGlobalTransform, UiSystems},
    window::PrimaryWindow,
};

use crate::{
    construction::CoversWorld,
    help::{ENTRIES, HelpState},
    together::Rehearsal,
    tooltip::{Tip, TipSpot},
};

/// The entries of the dictionary that the texts point to, and how they write them.
const FORMS: &[(&str, &[&str])] = &[
    ("Arbitration", &["arbitration"]),
    ("Bailiff", &["bailiff", "bailiffs"]),
    ("Belfry", &["belfry", "belfries"]),
    ("Boon-work", &["boon-work"]),
    ("Caravel", &["caravel", "caravels"]),
    ("Carrack", &["carrack", "carracks"]),
    ("Castle-guard", &["castle-guard"]),
    ("Charter", &["charter", "charters", "chartered"]),
    ("Cloth hall", &["cloth hall"]),
    ("Cog", &["cog", "cogs"]),
    ("Commutation", &["commutation"]),
    ("Craft guild", &["guilds", "guildsmen"]),
    ("Custom of the manor", &["custom of the manor", "local custom"]),
    ("Defiance", &["defiance"]),
    ("Demesne", &["demesne"]),
    ("Dowry", &["dowry"]),
    ("Dues", &["dues"]),
    ("Enfeoff", &["enfeoff", "enfeoffed", "enfeoffing", "enfeoffment"]),
    ("Escheat", &["escheat"]),
    ("Excommunication", &["excommunication", "excommunicated"]),
    ("Fealty", &["fealty"]),
    ("Felony and forfeiture", &["felony", "forfeiture"]),
    ("Fief", &["fief", "fiefs"]),
    ("Free city", &["free city"]),
    ("Free tenant", &["free tenant", "free tenants"]),
    ("Galley", &["galley", "galleys"]),
    ("Goedendag", &["goedendag", "goedendags"]),
    ("Grievances", &["grievance", "grievances"]),
    ("Guest army", &["guest army", "guest armies"]),
    ("Guild", &["guild"]),
    ("Heriot", &["heriot"]),
    ("Herring buss", &["herring buss", "herring busses"]),
    ("Homage", &["homage"]),
    ("Honour", &["honour"]),
    ("Hostage", &["hostage", "hostages"]),
    ("Kinship", &["kinship"]),
    ("Licence to crenellate", &["licence to crenellate", "crenellate"]),
    ("Liege and vassal", &["liege", "vassal", "vassals"]),
    ("Loyalists", &["loyalists"]),
    ("Manor court", &["manor court"]),
    ("Manumission", &["manumission"]),
    ("Merchet", &["merchet"]),
    ("Missionary", &["missionary", "missionaries"]),
    ("Pardoner", &["pardoner"]),
    ("Almogavars", &["almogavars"]),
    ("Bombard", &["bombard", "bombards"]),
    ("Free company", &["free company", "free companies"]),
    ("Peace of the fair", &["peace of the fair"]),
    ("Penance", &["penance"]),
    ("Pillory", &["pillory"]),
    ("Popinjay", &["popinjay"]),
    ("Reeve", &["reeve"]),
    ("Relic", &["relic", "relics"]),
    ("Renown", &["renown"]),
    ("Royal progress", &["royal progress"]),
    ("Scutage", &["scutage"]),
    ("Staple", &["wool staple"]),
    ("Summons", &["summons"]),
    ("Tithe", &["tithe", "tithes"]),
    ("Tribute", &["tribute"]),
    ("Truce of God", &["truce of god"]),
    ("Villein", &["villein", "villeins"]),
    ("Week-work", &["week-work"]),
];

/// Every form with the number of its entry, the longest first: "custom of the manor" before "manor".
static WORDS: LazyLock<Vec<(&str, usize)>> = LazyLock::new(|| {
    let number = |term: &str| ENTRIES.iter().position(|entry| entry.term == term);
    let mut words: Vec<(&str, usize)> = FORMS
        .iter()
        .filter_map(|(term, forms)| Some((number(term)?, forms)))
        .flat_map(|(entry, forms)| forms.iter().map(move |form| (*form, entry)))
        .collect();
    words.sort_by_key(|(form, _)| std::cmp::Reverse(form.len()));
    words
});

/// The same in Dutch.
static DUTCH_WORDS: LazyLock<Vec<(String, usize)>> = LazyLock::new(|| {
    let mut words: Vec<(String, usize)> = WORDS
        .iter()
        .filter_map(|(form, entry)| Some((crate::dutch::of(form)?.to_lowercase(), *entry)))
        .collect();
    words.sort_by_key(|(form, _)| std::cmp::Reverse(form.len()));
    words
});

/// A text cut up where it uses a word of the dictionary: each word once, and never `except`.
fn pieces(text: &str, except: Option<usize>) -> Vec<(Range<usize>, Option<usize>)> {
    if crate::dutch::on() {
        let words: Vec<(&str, usize)> = DUTCH_WORDS.iter().map(|(form, entry)| (form.as_str(), *entry)).collect();
        cut(text, except, &words)
    } else {
        cut(text, except, &WORDS)
    }
}

fn cut(text: &str, except: Option<usize>, words: &[(&str, usize)]) -> Vec<(Range<usize>, Option<usize>)> {
    let low = text.to_ascii_lowercase();
    let letter = |at: usize| low.as_bytes().get(at).is_some_and(u8::is_ascii_alphanumeric);
    let mut told: Vec<usize> = except.into_iter().collect();
    let mut pieces = Vec::new();
    let (mut from, mut at) = (0, 0);
    while at < low.len() {
        let begins = low.is_char_boundary(at) && letter(at) && (at == 0 || !letter(at - 1));
        let found = begins.then(|| {
            words.iter().find(|(form, _)| low[at..].starts_with(form) && !letter(at + form.len()))
        });
        let Some(&(form, entry)) = found.flatten() else {
            at += 1;
            continue;
        };
        let end = at + form.len();
        // ("Belfry 1.2 is downloaded": that is the game, not the building)
        let is_the_game = form == "belfry" && low[end..].strip_prefix(' ').is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
        if !is_the_game && !told.contains(&entry) {
            told.push(entry);
            if from < at {
                pieces.push((from..at, None));
            }
            pieces.push((at..end, Some(entry)));
            from = end;
        }
        at = end;
    }
    if from < low.len() {
        pieces.push((from..low.len(), None));
    }
    pieces
}

/// A text whose medieval words can be pointed at. Change it, and the words are looked for again.
#[derive(Component, PartialEq, Debug)]
pub(crate) struct Said {
    pub(crate) text: String,
    /// The entry that the text itself explains.
    pub(crate) except: Option<usize>,
}

pub(crate) fn said(text: impl Into<String>, font: TextFont, ink: Color) -> impl Bundle {
    said_of(text, None, font, ink)
}

pub(crate) fn said_of(text: impl Into<String>, except: Option<usize>, font: TextFont, ink: Color) -> impl Bundle {
    (Said { text: text.into(), except }, Text::default(), font, TextColor(ink))
}

/// Which parts of a text are words of the dictionary, and the one under the pointer with its place
/// (physical pixels from the corner of the text).
#[derive(Component, Default)]
struct Links {
    words: Vec<(u32, usize)>,
    under: Option<(usize, Rect)>,
}

pub(crate) struct TermsPlugin;

impl Plugin for TermsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            (lay_out.before(UiSystems::Prepare), draw_whole_lines.after(UiSystems::PostLayout)),
        )
        .add_systems(
            PreUpdate,
            (
                point.before(UiSystems::Focus),
                (rehearse, answer).chain().after(UiSystems::Focus),
            ),
        );
    }
}

fn lay_out(
    mut commands: Commands,
    mut texts: Query<(Entity, &Said, &TextFont, &TextColor, &mut Text), Changed<Said>>,
) {
    for (entity, said, font, ink, mut text) in &mut texts {
        let whole = crate::dutch::say(&said.text);
        let pieces = pieces(&whole, said.except);
        let plain = pieces.first().is_none_or(|(_, entry)| entry.is_none());
        let first = pieces.first().filter(|_| plain).map_or(0..0, |(range, _)| range.clone());
        text.0 = whole[first].into();
        let mut text = commands.entity(entity);
        // (a sentence can only be translated whole)
        text.insert(crate::dutch::Verbatim).despawn_children();
        let mut words = Vec::new();
        text.with_children(|spans| {
            for (index, (range, entry)) in pieces.iter().skip(usize::from(plain)).enumerate() {
                let part = TextSpan::new(&whole[range.clone()]);
                let mut span = spans.spawn((part, crate::dutch::Verbatim, font.clone(), *ink));
                if let Some(entry) = entry {
                    // (the text itself is the first part, its spans come after it)
                    words.push((index as u32 + 1, *entry));
                    span.insert((Underline, UnderlineColor(ink.0.with_alpha(0.5))));
                }
            }
        });
        if words.is_empty() {
            text.remove::<(Links, Interaction, CoversWorld, Tip, TipSpot)>();
        } else {
            text.insert((
                Links { words, under: None },
                Interaction::None,
                FocusPolicy::Pass,
                CoversWorld,
                Tip::default(),
                TipSpot::default(),
            ));
        }
    }
}

/// A line thinner than a pixel is not drawn at all where it falls between two of them.
fn draw_whole_lines(mut texts: Query<&mut TextLayoutInfo, (With<Links>, Changed<TextLayoutInfo>)>) {
    for mut layout in &mut texts {
        let layout = layout.bypass_change_detection();
        let thick = layout.scale_factor.round().max(1.0);
        for run in &mut layout.run_geometry {
            run.underline_thickness = run.underline_thickness.max(thick);
        }
    }
}

/// Finds the word under the pointer. Only there does the text take the pointer from what it lies on.
fn point(
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    mut texts: Query<(
        &mut Links,
        &mut FocusPolicy,
        &ComputedNode,
        &UiGlobalTransform,
        &TextLayoutInfo,
        &InheritedVisibility,
    )>,
) {
    let cursor = window.and_then(|window| window.physical_cursor_position());
    for (mut links, mut policy, node, place, layout, seen) in &mut texts {
        let under = cursor.filter(|_| seen.get()).and_then(|cursor| {
            let at = place.try_inverse()?.transform_point2(cursor) + node.size() * 0.5;
            let run = layout.run_geometry.iter().find(|run| run.bounds.contains(at))?;
            let word = links.words.iter().find(|(part, _)| *part == run.section_index)?;
            Some((word.1, run.bounds))
        });
        if links.under != under {
            links.under = under;
        }
        policy.set_if_neq(if under.is_some() { FocusPolicy::Block } else { FocusPolicy::Pass });
    }
}

fn answer(
    mut texts: Query<(Ref<Interaction>, &Links, &mut Tip, &mut TipSpot)>,
    mut help: ResMut<HelpState>,
) {
    for (interaction, links, mut tip, mut spot) in &mut texts {
        let under = links.under.filter(|_| *interaction != Interaction::None);
        let note = under.map_or(String::new(), |(entry, _)| {
            let entry = &ENTRIES[entry];
            format!("{}\n{}\n-Click to open the dictionary.", entry.term, entry.meaning)
        });
        tip.set_if_neq(Tip(note));
        spot.set_if_neq(TipSpot(under.map(|(_, place)| place)));
        if let Some((entry, _)) = under
            && interaction.is_changed()
            && *interaction == Interaction::Pressed
        {
            help.look_up(entry);
        }
    }
}

/// `do term villein` points at the first such word on the screen, `do open villein` clicks it.
fn rehearse(
    mut commands: Commands,
    what: Option<Res<Rehearsal>>,
    mut texts: Query<(&mut Links, &mut Interaction, &TextLayoutInfo, &InheritedVisibility)>,
    mut held: Local<Option<(String, bool)>>,
) {
    if let Some(what) = what
        && let Some((word @ ("term" | "open"), form)) = what.0.split_once(' ')
    {
        *held = Some((form.into(), word == "open"));
        info!("REHEARSAL {:?}", what.0);
        commands.remove_resource::<Rehearsal>();
    }
    let Some((form, press)) = &*held else { return };
    let press = *press;
    let Some(&(_, entry)) = WORDS.iter().find(|(other, _)| other == form) else { return };
    for (mut links, mut interaction, layout, seen) in &mut texts {
        let part = links.words.iter().find(|(_, other)| *other == entry).map(|(part, _)| *part);
        let run = layout.run_geometry.iter().find(|run| Some(run.section_index) == part);
        if let Some(run) = run.filter(|_| seen.get()) {
            links.under = Some((entry, run.bounds));
            interaction.set_if_neq(if press { Interaction::Pressed } else { Interaction::Hovered });
            break;
        }
    }
    if press {
        *held = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links(text: &str) -> Vec<(&str, &str)> {
        pieces(text, None)
            .into_iter()
            .filter_map(|(range, entry)| Some((&text[range], ENTRIES[entry?].term.as_str())))
            .collect()
    }

    #[test]
    fn every_form_belongs_to_an_entry_and_the_rest_is_left_out_on_purpose() {
        // (words that everybody knows, or that also mean something else)
        const PLAIN: [&str; 9] = ["Aid", "Bishop", "Crown", "Faith", "Fence", "Heaven and hell", "Opinion", "Relief", "Royal March"];
        for (term, _) in FORMS {
            assert!(ENTRIES.iter().any(|entry| entry.term == *term), "{term} is not in the dictionary");
        }
        for entry in ENTRIES.iter() {
            let known = FORMS.iter().any(|(term, _)| *term == entry.term);
            assert_ne!(known, PLAIN.contains(&entry.term.as_str()), "{}", entry.term);
        }
    }

    #[test]
    fn a_text_is_cut_at_its_medieval_words() {
        assert_eq!(
            links("Villeins owe dues; more villeins, more dues than the custom of the manor."),
            [("Villeins", "Villein"), ("dues", "Dues"), ("custom of the manor", "Custom of the manor")]
        );
        assert_eq!(links("Unhonoured residues, a café"), []);
        let text = "Café: a villein’s grievance";
        let whole: String = pieces(text, None).into_iter().map(|(range, _)| &text[range]).collect();
        assert_eq!(whole, text);
        assert_eq!(links(text), [("villein", "Villein"), ("grievance", "Grievances")]);
    }

    #[test]
    fn an_entry_does_not_point_to_itself() {
        let villein = ENTRIES.iter().position(|entry| entry.term == "Villein").unwrap();
        assert!(pieces(&ENTRIES[villein].meaning, Some(villein)).iter().all(|(_, entry)| *entry != Some(villein)));
    }
}
