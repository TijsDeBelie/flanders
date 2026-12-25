//! The release notes on the About page (texts/release-notes.json, newest first): what is new, changed and fixed in
//! each version. Add an entry at the top when a version ships, about what a player sees. The versions from before
//! the native game had numbers up to 0.10.0.

use bevy::prelude::*;

const SOURCE: &str = include_str!("../texts/release-notes.json");

#[derive(serde::Deserialize, Clone, PartialEq, Eq, Debug)]
pub(crate) struct Release {
    pub version: String,
    pub date: String,
    pub title: String,
    pub added: Vec<String>,
    pub changed: Vec<String>,
    pub fixed: Vec<String>,
}

/// Every release, newest first.
pub(crate) fn releases() -> Vec<Release> {
    serde_json::from_str(SOURCE).expect("the release notes are well formed")
}

/// The part of the About page that shows one release.
#[derive(Component)]
pub(crate) struct Notes;

/// Which release the About page shows (0: the newest).
#[derive(Resource, Default)]
pub(crate) struct Shown(usize);

impl Shown {
    /// To an older (1) or a newer (-1) release.
    pub(crate) fn step(&mut self, by: i8) {
        let last = releases().len().saturating_sub(1);
        self.0 = self.0.saturating_add_signed(isize::from(by)).min(last);
    }
}

/// Writes the chosen release on the page, only once somebody looks at it.
pub(crate) fn write(
    mut commands: Commands,
    fonts: Res<crate::ui_fonts::UiFonts>,
    shown: Res<Shown>,
    page: Option<Single<(Entity, &ComputedNode, &InheritedVisibility), With<Notes>>>,
    mut written: Local<Option<usize>>,
) {
    let Some(page) = page else { return };
    let (entity, node, seen) = *page;
    if *written == Some(shown.0) || !seen.get() || node.size.x < 1.0 {
        return;
    }
    let releases = releases();
    let Some(release) = releases.get(shown.0) else { return };
    *written = Some(shown.0);
    let ink = crate::construction::PAPER_INK;
    commands.entity(entity).despawn_related::<Children>().with_children(|page| {
        let mut line = |text: String, size: f32, title: bool| {
            let font = TextFont::from_font_size(size);
            let font = if title { font.with_font(fonts.display.clone()) } else { font };
            let node = Node { flex_shrink: 0.0, ..default() };
            page.spawn((Text::new(text), font, TextColor(ink), node));
        };
        line(format!("{}  ·  {}", release.version, release.date), 18.0, true);
        line(release.title.clone(), 15.0, false);
        for (name, items) in
            [("New", &release.added), ("Changed", &release.changed), ("Fixed", &release.fixed)]
        {
            if items.is_empty() {
                continue;
            }
            line(name.into(), 16.0, true);
            for item in items {
                line(format!("•  {item}"), 14.0, false);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_release_is_whole_and_the_newest_comes_first() {
        let all = releases();
        assert!(all.len() >= 16);
        for release in &all {
            assert_eq!(number(release).len(), 3, "{release:?}");
            assert_eq!(release.date.len(), 10, "{release:?}");
            assert!(!release.title.is_empty());
            let items: Vec<_> = [&release.added, &release.changed, &release.fixed].into_iter().flatten().collect();
            assert!(!items.is_empty() && items.iter().all(|item| !item.trim().is_empty()), "{release:?}");
        }
        // The native game counts from 0.2 again: its own versions come first, then those of the browser game.
        let last = number(&all[0]);
        let browser = all.iter().position(|release| number(release) > last).expect("older notes");
        for pair in all.windows(2) {
            assert!(pair[0].date >= pair[1].date, "{} before {}", pair[0].date, pair[1].date);
        }
        for row in [&all[..browser], &all[browser..]] {
            for pair in row.windows(2) {
                assert!(number(&pair[0]) > number(&pair[1]), "{} before {}", pair[0].version, pair[1].version);
            }
        }
    }

    fn number(release: &Release) -> Vec<u32> {
        release.version.split('.').map(|part| part.parse().unwrap()).collect()
    }

    #[test]
    fn the_page_stays_within_the_list() {
        let mut shown = Shown::default();
        shown.step(-1);
        assert_eq!(shown.0, 0);
        for _ in 0..100 {
            shown.step(1);
        }
        assert_eq!(shown.0, releases().len() - 1);
    }
}
