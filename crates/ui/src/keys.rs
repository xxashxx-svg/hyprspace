// The shortcuts a user can change in Settings, Shortcuts. Each has a default here and may have
// a saved keystroke in `AppState.keys`. Bound last, so a saved one wins over a fixed binding.

use std::collections::BTreeMap;

use gpui::{App, KeyBinding, Keystroke};

use crate::palette::TogglePalette;
use crate::sidebar::NextWaiting;
use crate::workbench::{ToggleDock, ToggleSidebar, ToggleTerminal, ZoomIn, ZoomOut, ZoomReset};

pub type Saved = BTreeMap<String, String>;

pub const KEYS: &[(&str, &str)] = &[
    ("palette", "secondary-k"),
    ("sidebar", "secondary-shift-b"),
    ("next-waiting", "secondary-shift-j"),
    ("dock", "secondary-shift-g"),
    ("terminal", "ctrl-`"),
    ("zoom-in", "secondary-="),
    ("zoom-out", "secondary--"),
    ("zoom-reset", "secondary-0"),
];

fn default(id: &str) -> &'static str {
    KEYS.iter().find(|(k, _)| *k == id).map_or("", |(_, s)| s)
}

/// The keystroke `id` answers to. A saved one that doesn't parse falls back to the default,
/// since `KeyBinding::new` panics on it.
pub fn stroke(id: &str, saved: &Saved) -> Keystroke {
    saved
        .get(id)
        .and_then(|s| Keystroke::parse(s).ok())
        .filter(|k| !k.key.is_empty())
        .or_else(|| Keystroke::parse(default(id)).ok())
        .expect("every default parses")
}

pub fn changed(id: &str, saved: &Saved) -> bool {
    Keystroke::parse(default(id)).is_ok_and(|d| !same(&d, &stroke(id, saved)))
}

pub fn same(a: &Keystroke, b: &Keystroke) -> bool {
    a.modifiers == b.modifiers && a.key == b.key
}

pub fn bind(cx: &mut App, saved: &Saved) {
    cx.bind_keys(KEYS.iter().map(|(id, _)| {
        let keys = stroke(id, saved).unparse();
        match *id {
            "palette" => KeyBinding::new(&keys, TogglePalette, None),
            "sidebar" => KeyBinding::new(&keys, ToggleSidebar, None),
            "next-waiting" => KeyBinding::new(&keys, NextWaiting, None),
            "dock" => KeyBinding::new(&keys, ToggleDock, None),
            "terminal" => KeyBinding::new(&keys, ToggleTerminal, None),
            "zoom-in" => KeyBinding::new(&keys, ZoomIn, None),
            "zoom-out" => KeyBinding::new(&keys, ZoomOut, None),
            _ => KeyBinding::new(&keys, ZoomReset, None),
        }
    }));
}

/// A pressed keystroke as one to save, when it can be a shortcut: it holds Ctrl, Cmd or Alt, or
/// is a function key.
pub fn pressed(k: &Keystroke) -> Option<String> {
    let m = k.modifiers;
    let function =
        k.key.len() > 1 && k.key.starts_with('f') && k.key[1..].bytes().all(|b| b.is_ascii_digit());
    (m.control || m.platform || m.alt || function).then(|| k.unparse())
}

/// Whether some binding other than `id`'s own already answers to `k`.
pub fn taken(k: &Keystroke, id: &str, saved: &Saved, cx: &App) -> bool {
    if same(k, &stroke(id, saved)) {
        return false;
    }
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    keymap
        .bindings()
        .any(|b| matches!(b.keystrokes(), [one] if same(one.inner(), k)))
}

fn key_name(key: &str) -> String {
    match key {
        "=" => "+".into(),
        k if k.chars().count() == 1 => k.to_uppercase(),
        k => {
            let mut c = k.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect())
                .unwrap_or_default()
        }
    }
}

/// The keycaps Settings draws.
pub fn caps(k: &Keystroke) -> Vec<String> {
    let mac = cfg!(target_os = "macos");
    let m = k.modifiers;
    let mut out = Vec::new();
    if m.platform {
        out.push(if mac { "Cmd" } else { "Win" }.to_string());
    }
    if m.control {
        out.push("Ctrl".into());
    }
    if m.alt {
        out.push(if mac { "Option" } else { "Alt" }.into());
    }
    if m.shift {
        out.push("Shift".into());
    }
    out.push(key_name(&k.key));
    out
}

/// The palette's hint, written the Windows way: `Ctrl` is the secondary key and `Control` the
/// real Control key on a Mac.
pub fn hint(id: &str, saved: &Saved) -> String {
    let mac = cfg!(target_os = "macos");
    let k = stroke(id, saved);
    let m = k.modifiers;
    let mut out = Vec::new();
    if m.platform {
        out.push(if mac { "Ctrl" } else { "Win" }.to_string());
    }
    if m.control {
        out.push(if mac { "Control" } else { "Ctrl" }.into());
    }
    if m.alt {
        out.push("Alt".into());
    }
    if m.shift {
        out.push("Shift".into());
    }
    out.push(key_name(&k.key));
    out.join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_keystroke_wins_and_a_broken_one_falls_back() {
        let mut saved = Saved::new();
        assert!(!changed("dock", &saved));
        saved.insert("dock".into(), "alt-g".into());
        saved.insert("sidebar".into(), "".into());
        saved.insert("palette".into(), "g-h".into());
        assert_eq!(stroke("dock", &saved).unparse(), "alt-g");
        assert!(changed("dock", &saved));
        assert!(!changed("sidebar", &saved));
        assert!(!changed("palette", &saved));
        assert_eq!(caps(&stroke("dock", &saved)).last().unwrap(), "G");
        assert_eq!(hint("dock", &saved), "Alt+G");
    }

    #[test]
    fn a_shortcut_needs_a_modifier_or_a_function_key() {
        let key = |s: &str| Keystroke::parse(s).unwrap();
        assert_eq!(pressed(&key("g")), None);
        assert_eq!(pressed(&key("shift-g")), None);
        assert_eq!(pressed(&key("f")), None);
        assert_eq!(pressed(&key("f5")).as_deref(), Some("f5"));
        assert_eq!(pressed(&key("alt-shift-g")).as_deref(), Some("alt-shift-g"));
    }
}
