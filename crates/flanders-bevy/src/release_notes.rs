//! The release notes on the About page (web/src/releasenotes.ts): what is new, changed and fixed in
//! each version, newest first. The versions from before the native game had numbers up to 0.10.0.

use bevy::prelude::*;

const SOURCE: &str = include_str!("../../../web/src/releasenotes.ts");

#[derive(Default, Clone, PartialEq, Eq, Debug)]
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
    parse(SOURCE)
}

/// Reads the list of objects after `RELEASES`: words before a colon are keys, text in quotes is what
/// belongs to the last key.
fn parse(source: &str) -> Vec<Release> {
    let list = source
        .split_once("RELEASES: Release[] = [")
        .map_or("", |(_, rest)| rest);
    let mut out: Vec<Release> = Vec::new();
    let (mut key, mut word, mut depth) = (String::new(), String::new(), 1);
    let mut rest = list.chars().peekable();
    while let Some(c) = rest.next() {
        match c {
            '\'' | '"' | '`' => {
                let mut text = String::new();
                while let Some(d) = rest.next() {
                    match d {
                        '\\' => text.extend(rest.next()),
                        d if d == c => break,
                        d => text.push(d),
                    }
                }
                let Some(release) = out.last_mut() else { continue };
                match key.as_str() {
                    "version" => release.version = text,
                    "date" => release.date = text,
                    "title" => release.title = text,
                    "added" => release.added.push(text),
                    "changed" => release.changed.push(text),
                    "fixed" => release.fixed.push(text),
                    _ => {}
                }
            }
            '/' if rest.peek() == Some(&'/') => while rest.next().is_some_and(|d| d != '\n') {},
            '{' => out.push(Release::default()),
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            ':' => key = std::mem::take(&mut word),
            c if c.is_alphanumeric() => word.push(c),
            _ => word.clear(),
        }
    }
    out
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
    fn the_browsers_notes_are_read_whole() {
        let all = releases();
        assert_eq!(all.len(), SOURCE.matches("    version: '").count());
        for release in &all {
            assert_eq!(release.version.split('.').count(), 3, "{release:?}");
            assert_eq!(release.date.len(), 10, "{release:?}");
            assert!(!release.title.is_empty());
            assert!(!release.added.is_empty() || !release.fixed.is_empty());
        }
        let last = all.last().unwrap();
        assert_eq!((last.version.as_str(), last.added.len(), last.changed.len()), ("0.1.0", 5, 2));
        assert!(last.added[0].contains("players' browsers"), "a quote inside: {}", last.added[0]);
        // every line of a list in the file is an item
        let lines = SOURCE.lines().filter(|line| line.starts_with("      '")).count();
        let items: usize = all.iter().map(|r| r.added.len() + r.changed.len() + r.fixed.len()).sum();
        assert!(items >= lines, "{items} of {lines}");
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
