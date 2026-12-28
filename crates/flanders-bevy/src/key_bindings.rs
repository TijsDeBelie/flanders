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
    (KeyCode::KeyR, "Rotate building, or ride"),
    (KeyCode::Slash, "Find a building"),
    (KeyCode::KeyB, "Build panel or recall army"),
    (KeyCode::KeyG, "Realm panel or halt army"),
    (KeyCode::KeyP, "Neighbours"),
    (KeyCode::KeyH, "Hide ledger or hold in battle"),
    (KeyCode::KeyI, "Tidings"),
    (KeyCode::KeyN, "Minimap"),
    (KeyCode::KeyM, "Full map"),
    (KeyCode::KeyV, "Deposits or fall back"),
    (KeyCode::KeyC, "Coverage"),
    (KeyCode::KeyO, "Goals or hold fire"),
    (KeyCode::Space, "Pause or resume"),
    (KeyCode::Tab, "Next field army"),
    (KeyCode::KeyF, "Walk where the pointer is, or follow with Shift"),
    (KeyCode::KeyT, "Split by pace"),
    (KeyCode::KeyJ, "Merge armies or focus attack"),
    (KeyCode::KeyK, "Battle command screen"),
    (KeyCode::KeyL, "Hold companies or flank"),
    (KeyCode::KeyU, "Upgrade building or double ranks"),
    (KeyCode::F1, "Help"),
    (KeyCode::F3, "Performance or infantry"),
    (KeyCode::F9, "Photo mode or clear orders"),
];

const EXTRA_KEYS: &[KeyCode] = &[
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

/// Keys are stored and read by their place on the keyboard, named after the US layout, so
/// that movement keeps its shape on every layout. Players see what is printed on their key.
pub(crate) fn label(key: KeyCode) -> String {
    match key {
        KeyCode::PageUp => "Page Up".into(),
        KeyCode::PageDown => "Page Down".into(),
        key => match printed(key) {
            Some('=') => "+".into(),
            Some('-') => "−".into(),
            Some(character) => character.to_string(),
            None => match key {
                KeyCode::Equal => "+".into(),
                KeyCode::Minus => "−".into(),
                key => {
                    let name = code(key);
                    name.strip_prefix("Key").unwrap_or(&name).to_string()
                }
            },
        },
    }
}

/// The four camera movement keys as printed, forward, left, back, right.
pub(crate) fn movement_label(map: &BTreeMap<String, String>, between: &str) -> String {
    [KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyD]
        .map(|action| label(assigned(map, action)))
        .join(between)
}

/// The place of the key that has this US-named key's letter printed on it, for shortcuts
/// known by their letter (Ctrl+Z).
pub(crate) fn lettered(letter: KeyCode) -> KeyCode {
    let wanted = code(letter);
    let wanted = wanted.strip_prefix("Key").and_then(|name| name.chars().next());
    available()
        .find(|&key| wanted.is_some() && printed(key) == wanted)
        .unwrap_or(letter)
}

/// The character the player's keyboard layout prints on the key at this place.
#[cfg(target_os = "windows")]
fn printed(key: KeyCode) -> Option<char> {
    use std::ffi::c_void;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetForegroundWindow() -> *mut c_void;
        fn GetWindowThreadProcessId(window: *mut c_void, process: *mut u32) -> u32;
        fn GetKeyboardLayout(thread: u32) -> *mut c_void;
        fn MapVirtualKeyExW(code: u32, kind: u32, layout: *mut c_void) -> u32;
    }
    const SCAN_TO_VIRTUAL: u32 = 1;
    const VIRTUAL_TO_CHARACTER: u32 = 2;
    let scan = scan_code(key)?;
    // SAFETY: these only read the keyboard state; a null window or layout is allowed.
    let character = unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
        let layout = GetKeyboardLayout(thread);
        let virtual_key = MapVirtualKeyExW(scan, SCAN_TO_VIRTUAL, layout);
        MapVirtualKeyExW(virtual_key, VIRTUAL_TO_CHARACTER, layout)
    };
    // The top bit marks a dead key.
    char::from_u32(character & 0x7fff_ffff)
        .filter(|character| !character.is_control() && !character.is_whitespace())
        .and_then(|character| character.to_uppercase().next())
}

/// Elsewhere the US names are shown.
#[cfg(not(target_os = "windows"))]
fn printed(_: KeyCode) -> Option<char> {
    None
}

#[cfg(target_os = "windows")]
fn scan_code(key: KeyCode) -> Option<u32> {
    use KeyCode::*;
    const ROWS: [(u32, &[KeyCode]); 3] = [
        (0x10, &[KeyQ, KeyW, KeyE, KeyR, KeyT, KeyY, KeyU, KeyI, KeyO, KeyP]),
        (0x1e, &[KeyA, KeyS, KeyD, KeyF, KeyG, KeyH, KeyJ, KeyK, KeyL, Semicolon, Quote]),
        (0x2c, &[KeyZ, KeyX, KeyC, KeyV, KeyB, KeyN, KeyM, Comma, Period, Slash]),
    ];
    match key {
        Minus => Some(0x0c),
        Equal => Some(0x0d),
        key => ROWS.iter().find_map(|(first, row)| {
            let place = row.iter().position(|&k| k == key)?;
            Some(first + place as u32)
        }),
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
    menu: Option<Res<crate::construction::ConstructionMenu>>,
    mut keys: ResMut<StrategyKeys>,
    mut lookup: Local<BTreeMap<KeyCode, KeyCode>>,
    mut blocked: Local<Vec<KeyCode>>,
) {
    if prefs.is_changed() {
        lookup.clear();
        lookup.extend(available().map(|action| (assigned(&prefs.key_bindings, action), action)));
    }
    blocked.retain(|key| raw.pressed(*key));
    // Letters typed into a search box are not shortcuts; Esc still closes it.
    if menu.is_some_and(|menu| menu.is_open()) {
        blocked.extend(
            raw.get_pressed()
                .chain(raw.get_just_pressed())
                .copied()
                .filter(|&key| key != KeyCode::Escape),
        );
    }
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
