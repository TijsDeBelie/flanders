//! Fights the player can watch again: an attack on a neighbour as the people there saw it, and an attack on the
//! player's own village. Each is written to a file of its own while it goes on (replay_viewer.rs).

use std::path::{Path, PathBuf};

use game_core::DAY;

use super::Session;
use crate::{
    news::Tone,
    replay_viewer::{self, Fight, Recording},
};

/// A fight that is being written down, or whose file is being finished off.
pub(super) struct Filming {
    /// The village where it is.
    tag: i32,
    recording: Recording,
    over: bool,
}

#[derive(Default)]
pub(super) struct Fights {
    filming: Vec<Filming>,
    /// The fights that were kept, the last one first; none before they were looked up.
    kept: Option<Vec<Fight>>,
}

impl Session {
    /// The folder of the replays, beside the saved village; a village that is not saved has none.
    fn replays(&self) -> Option<PathBuf> {
        Some(self.save.as_deref()?.parent()?.join("replays"))
    }

    /// The fights the player can watch again, the last one first.
    pub(crate) fn fights(&self) -> &[Fight] {
        self.fights.kept.as_deref().unwrap_or_default()
    }

    /// Every frame: writes down how the fights stand that the player has a part in.
    pub(super) fn film_the_fights(&mut self) {
        if !self.is_village() || self.replay_only {
            return;
        }
        let Some(folder) = self.replays() else { return };
        let (mine, seed) = (self.my_tag(), self.world.map_seed());
        if self.fights.kept.is_none() {
            self.fights.kept = Some(replay_viewer::fights(&folder, seed));
        }
        let day = self.world.tick() / DAY + 1;
        let mut begin = None;
        let abroad = self.attack_abroad().map(|rival| (rival.tag, rival.name.to_string()));
        let home = self.world.battle_active().then(|| (mine, String::new()));
        for (tag, name) in abroad.into_iter().chain(home) {
            if !self.fights.filming.iter().any(|film| film.tag == tag && !film.over) {
                begin = Some((tag, Fight::file_name(seed, day, &name)));
            }
        }
        if let Some((tag, name)) = begin {
            match Recording::begin(&folder, &name) {
                Ok(recording) => self.fights.filming.push(Filming { tag, recording, over: false }),
                Err(error) => {
                    warn_once(&error);
                    return;
                }
            }
        }
        let campaign = self.campaign.as_ref();
        for film in self.fights.filming.iter_mut().filter(|film| !film.over) {
            let world = if film.tag == mine {
                Some(&self.world)
            } else {
                campaign.and_then(|campaign| campaign.rivals.iter().find(|rival| rival.tag == film.tag)).map(|rival| &*rival.world)
            };
            let Some(world) = world else {
                film.over = true;
                film.recording.close();
                continue;
            };
            let on = world.battle_active() && (film.tag == mine || world.battle_tag() == mine);
            film.recording.capture(world, world.tick());
            if !on {
                film.over = true;
                film.recording.close();
            }
        }
        self.finish_films(&folder, seed);
    }

    /// Takes in the files that are ready.
    fn finish_films(&mut self, folder: &Path, seed: u64) {
        let (done, busy): (Vec<_>, Vec<_>) = std::mem::take(&mut self.fights.filming)
            .into_iter()
            .partition(|film| film.over && film.recording.is_done());
        self.fights.filming = busy;
        for film in done {
            match film.recording.finish() {
                Ok(_) => {
                    replay_viewer::forget_old_fights(folder);
                    self.fights.kept = Some(replay_viewer::fights(folder, seed));
                    let tick = self.world.tick();
                    self.notes.push(("You can watch the fight again on the Army page.".into(), Tone::Info, tick, false));
                }
                Err(error) => bevy::log::warn!("{error}"),
            }
        }
    }

    /// Opens a window of its own with a fight that was kept.
    pub(crate) fn watch_fight(&mut self, index: u8) -> &'static str {
        let Some(fight) = self.fights().get(usize::from(index)) else { return "" };
        match replay_viewer::open(&fight.path) {
            Ok(()) => {
                if self.campaign.as_ref().is_none_or(|campaign| campaign.room().is_none()) {
                    self.set_running(false);
                }
                "The fight opens in a window of its own"
            }
            Err(error) => {
                bevy::log::warn!("{error}");
                "This fight cannot be opened"
            }
        }
    }
}

/// (a full disk would say it every frame)
fn warn_once(error: &str) {
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| bevy::log::warn!("A fight cannot be written down: {error}"));
}
