//! The belfries of the land: towns race each other to the golden dragon. The player hears when a neighbour gets that
//! far, and the page of the town lists them all.

use super::{Campaign, Say};
use crate::news::Tone;

/// What was last seen of a neighbour's town: the stage of its belfry (none: no hall), and whether it is a free city.
pub(super) type Seen = (Option<u8>, bool);

/// What is worth telling about a neighbour's town; a village that is seen for the first time is no news.
fn tidings(name: &str, before: Seen, now: Seen, stolen: bool) -> Option<String> {
    if now.1 && !before.1 {
        return Some(format!("{name} rules a free city now."));
    }
    match (before.0, now.0) {
        (None, Some(0)) => Some(format!("{name} has built a cloth hall.")),
        // (whoever lost it hears that from their own village)
        (Some(..3), Some(3)) if stolen => None,
        (Some(..3), Some(3)) => Some(format!("{name} has a golden dragon on the belfry.")),
        _ => None,
    }
}

impl Campaign {
    /// Looks at the neighbours' belfries now and then.
    pub(super) fn belfries(&mut self, say: Say) {
        for rival in &mut self.rivals {
            let now = (rival.world.belfry(), rival.world.town().free);
            if let Some(text) = rival.tower.replace(now).and_then(|before| tidings(rival.name, before, now, rival.world.town().stolen)) {
                say(text, Tone::Info);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_matters_is_told() {
        let told = |before: Seen, now: Seen| tidings("Lord Baldric", before, now, false);
        assert_eq!(told((None, false), (Some(0), false)).unwrap(), "Lord Baldric has built a cloth hall.");
        assert_eq!(told((Some(0), false), (Some(1), false)), None);
        assert_eq!(told((Some(2), false), (Some(3), false)).unwrap(), "Lord Baldric has a golden dragon on the belfry.");
        assert_eq!(tidings("Lord Baldric", (Some(2), false), (Some(3), false), true), None);
        assert_eq!(told((Some(3), false), (Some(2), false)), None);
        assert_eq!(told((Some(3), false), (Some(3), true)).unwrap(), "Lord Baldric rules a free city now.");
        for text in ["Lord Baldric has built a cloth hall.", "Lord Baldric has a golden dragon on the belfry.", "Lord Baldric rules a free city now."] {
            assert!(crate::dutch::understands(text), "{text}");
        }
    }
}
