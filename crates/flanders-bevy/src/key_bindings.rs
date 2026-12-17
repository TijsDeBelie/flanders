use bevy::{input::InputSystems, prelude::*};
use std::{collections::BTreeMap, ops::Deref};

use crate::settings::{Prefs, SettingsScreen};

pub(crate) const BINDINGS: &[(KeyCode, &str)] = &[
    (KeyCode::KeyW, "Pan forward"),
    (KeyCode::KeyS, "Pan back"),
    (KeyCode::KeyA, "Pan left"),
    (KeyCode::KeyD, "Pan right"),
    (KeyCode::KeyQ, "Turn left"),
    (KeyCode::KeyE, "Turn right"),
    (KeyCode::PageUp, "Tilt up"),
    (KeyCode::PageDown, "Tilt down"),
    (KeyCode::Equal, "Zoom in"),
    (KeyCode::Minus, "Zoom out"),
    (KeyCode::KeyR, "Rotate building"),
    (KeyCode::Slash, "Find a building"),
    (KeyCode::KeyB, "Build panel or recall army"),
    (KeyCode::KeyG, "Realm panel or halt army"),
    (KeyCode::KeyP, "Neighbours"),
    (KeyCode::KeyH, "Hide ledger or hold in battle"),
    (KeyCode::KeyN, "Minimap"),
    (KeyCode::KeyM, "Full map"),
    (KeyCode::KeyV, "Deposits or fall back"),
    (KeyCode::KeyC, "Coverage"),
    (KeyCode::KeyO, "Goals or hold fire"),
    (KeyCode::Space, "Pause or resume"),
    (KeyCode::Tab, "Next field army"),
    (KeyCode::KeyF, "Muster everyone"),
    (KeyCode::KeyT, "Split by pace"),
    (KeyCode::KeyJ, "Merge armies or focus attack"),
    (KeyCode::KeyK, "Battle command screen"),
    (KeyCode::KeyL, "Hold companies or flank"),
    (KeyCode::KeyU, "Double battle ranks"),
    (KeyCode::F1, "Help"),
    (KeyCode::F3, "Performance or infantry"),
    (KeyCode::F9, "Photo mode or clear orders"),
];

const EXTRA_KEYS: &[KeyCode] = &[
    KeyCode::KeyI,
    KeyCode::KeyX,
    KeyCode::KeyY,
    KeyCode::KeyZ,
    KeyCode::Semicolon,
    KeyCode::Quote,
    KeyCode::Comma,
];

fn available() -> impl Iterator<Item = KeyCode> {
    BINDINGS
        .iter()
        .map(|(key, _)| *key)
        .chain(EXTRA_KEYS.iter().copied())
}

fn code(key: KeyCode) -> String {
    format!("{key:?}")
}

pub(crate) fn label(key: KeyCode) -> String {
    match key {
        KeyCode::Equal => "+".into(),
        KeyCode::Minus => "−".into(),
        KeyCode::PageUp => "Page Up".into(),
        KeyCode::PageDown => "Page Down".into(),
        key => {
            let name = code(key);
            name.strip_prefix("Key").unwrap_or(&name).to_string()
        }
    }
}

pub(crate) fn assigned(map: &BTreeMap<String, String>, action: KeyCode) -> KeyCode {
    map.get(&code(action))
        .and_then(|saved| available().find(|&key| code(key) == *saved))
        .unwrap_or(action)
}

/// Swap the previous binding with the requested key so another action stays reachable.
pub(crate) fn assign(
    map: &mut BTreeMap<String, String>,
    action: KeyCode,
    physical: KeyCode,
) -> bool {
    if !available().any(|key| key == physical) {
        return false;
    }
    let previous = assigned(map, action);
    if previous != physical {
        if let Some(other) = available().find(|&key| assigned(map, key) == physical) {
            map.insert(code(other), code(previous));
        }
        map.insert(code(action), code(physical));
        map.retain(|from, to| from != to);
    }
    true
}

#[derive(Resource, Default)]
pub(crate) struct StrategyKeys(ButtonInput<KeyCode>);

impl Deref for StrategyKeys {
    type Target = ButtonInput<KeyCode>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq, SystemSet)]
pub(crate) struct BindingsInput;

pub(crate) struct KeyBindingsPlugin;

impl Plugin for KeyBindingsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StrategyKeys>().add_systems(
            PreUpdate,
            project
                .after(InputSystems)
                .after(crate::confirm::ModalInput)
                .in_set(BindingsInput),
        );
    }
}

fn project(
    raw: Res<ButtonInput<KeyCode>>,
    prefs: Res<Prefs>,
    settings: Res<SettingsScreen>,
    mut keys: ResMut<StrategyKeys>,
    mut lookup: Local<BTreeMap<KeyCode, KeyCode>>,
    mut blocked: Local<Vec<KeyCode>>,
) {
    if prefs.is_changed() {
        lookup.clear();
        lookup.extend(available().map(|action| (assigned(&prefs.key_bindings, action), action)));
    }
    blocked.retain(|key| raw.pressed(*key));
    if settings.is_open() {
        blocked.clear();
        blocked.extend(raw.get_pressed().copied());
    }
    project_input(&raw, &lookup, &blocked, !settings.is_open(), &mut keys.0);
}

fn project_input(
    raw: &ButtonInput<KeyCode>,
    lookup: &BTreeMap<KeyCode, KeyCode>,
    blocked: &[KeyCode],
    enabled: bool,
    output: &mut ButtonInput<KeyCode>,
) {
    let action = |key| lookup.get(&key).copied().unwrap_or(key);
    let down: Vec<_> = raw
        .get_pressed()
        .copied()
        .filter(|key| enabled && !blocked.contains(key))
        .map(action)
        .collect();
    output.clear();
    let released: Vec<_> = output
        .get_pressed()
        .filter(|key| !down.contains(key))
        .copied()
        .collect();
    for key in released {
        output.release(key);
    }
    for key in down {
        output.press(key);
    }
    // Both events can arrive in one frame on a slow renderer. Preserve the tap
    // even though the physical key is already up when gameplay reads it.
    for &key in raw
        .get_just_pressed()
        .filter(|key| enabled && !blocked.contains(key))
    {
        if !raw.pressed(key) {
            output.press(action(key));
            output.release(action(key));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_between_frames_keeps_both_edges_after_remapping() {
        let mut raw = ButtonInput::default();
        raw.press(KeyCode::KeyX);
        raw.release(KeyCode::KeyX);
        let mut output = ButtonInput::default();
        let lookup = BTreeMap::from([(KeyCode::KeyX, KeyCode::KeyW)]);
        project_input(&raw, &lookup, &[], true, &mut output);
        assert!(output.just_pressed(KeyCode::KeyW));
        assert!(output.just_released(KeyCode::KeyW));
        assert!(!output.pressed(KeyCode::KeyW));
    }

    #[test]
    fn rebinding_to_an_assigned_key_swaps_the_old_binding() {
        let mut map = BTreeMap::new();
        assert!(assign(&mut map, KeyCode::KeyW, KeyCode::KeyR));
        assert_eq!(assigned(&map, KeyCode::KeyW), KeyCode::KeyR);
        assert_eq!(assigned(&map, KeyCode::KeyR), KeyCode::KeyW);
        assert!(assign(&mut map, KeyCode::KeyW, KeyCode::KeyW));
        assert!(map.is_empty());
        assert!(!assign(&mut map, KeyCode::KeyW, KeyCode::Escape));
    }
}
