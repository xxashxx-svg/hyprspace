// Settings, Shortcuts: the keys and clicks the app answers to. A row made with `key` can be
// changed here and reads its keys from `crate::keys`; the rest are read only and match a real
// binding: the palette's and the dock's in `palette/` and `workbench/`, the prompt box's in `input/`,
// Settings' own in `settings/`, and the terminal's in `terminal/` (its keys and its link click).
// Change one there, change it here. Settings search reads the same lines.

use gpui::{AnyElement, Context, div, prelude::*};

use super::controls::{group, keys, row};
use super::{Root, index};
use crate::colors;
use crate::zoom::px;

/// Cmd on macOS, Ctrl elsewhere: GPUI's `secondary`, and the terminal's copy and link keys.
const MOD: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else {
    "Ctrl"
};
const ALT: &str = if cfg!(target_os = "macos") {
    "Option"
} else {
    "Alt"
};

pub(super) struct Line {
    pub(super) section: &'static str,
    pub(super) name: &'static str,
    pub(super) desc: &'static str,
    pub(super) keys: &'static [&'static [&'static str]],
    /// Its id in `crate::keys` when the user can change it. `keys` is then its default.
    pub(super) id: &'static str,
}

const fn line(
    section: &'static str,
    name: &'static str,
    desc: &'static str,
    keys: &'static [&'static [&'static str]],
) -> Line {
    Line {
        section,
        name,
        desc,
        keys,
        id: "",
    }
}

const fn key(id: &'static str, line: Line) -> Line {
    Line { id, ..line }
}

const COPY: &[&[&str]] = if cfg!(target_os = "macos") {
    &[&[MOD, "C"]]
} else {
    &[&[MOD, "C"], &[MOD, "Shift", "C"]]
};
const COPY_DESC: &str = if cfg!(target_os = "macos") {
    ""
} else {
    "With nothing selected, Ctrl+C interrupts."
};

pub(super) const LINES: &[Line] = &[
    key(
        "palette",
        line(
            "App",
            "Command palette",
            "Works in a terminal too.",
            &[&[MOD, "K"]],
        ),
    ),
    line("App", "Command palette, again", "", &[&[MOD, "Shift", "P"]]),
    key(
        "sidebar",
        line("App", "Sidebar", "", &[&[MOD, "Shift", "B"]]),
    ),
    line(
        "App",
        "Open a thread by its place in the sidebar",
        if cfg!(target_os = "macos") {
            "Hold Cmd to see the numbers."
        } else {
            "Hold Ctrl to see the numbers."
        },
        &[&[MOD, "1-9"]],
    ),
    key(
        "next-waiting",
        line(
            "App",
            "Next thread waiting on you",
            "",
            &[&[MOD, "Shift", "J"]],
        ),
    ),
    key(
        "dock",
        line("App", "Files and git", "", &[&[MOD, "Shift", "G"]]),
    ),
    line("App", "Search in files", "", &[&[MOD, "Shift", "F"]]),
    key(
        "terminal",
        line(
            "App",
            "Terminal under a structured thread",
            "",
            &[&["Ctrl", "`"]],
        ),
    ),
    line(
        "App",
        "Find in a structured thread",
        "Enter steps through matches.",
        &[&[MOD, "F"]],
    ),
    line(
        "App",
        "Your previous or next message",
        "In a structured thread.",
        &[&[ALT, "\u{2191}"], &[ALT, "\u{2193}"]],
    ),
    line(
        "App",
        "Edit the last queued message",
        "With the message box empty. It goes back in its place.",
        &[&["\u{2191}"]],
    ),
    key("zoom-in", line("App", "Zoom in", "", &[&[MOD, "+"]])),
    key("zoom-out", line("App", "Zoom out", "", &[&[MOD, "-"]])),
    key("zoom-reset", line("App", "Actual size", "", &[&[MOD, "0"]])),
    line(
        "Sidebar",
        "Move through the threads",
        "Down from the search box. Enter opens one, Esc goes back.",
        &[&["\u{2193}"], &["\u{2191}"]],
    ),
    line(
        "Sidebar",
        "First or last thread",
        "",
        &[&["Home"], &["End"]],
    ),
    line("Sidebar", "Rename the thread", "", &[&["F2"]]),
    line("Sidebar", "The thread's menu", "", &[&["Shift", "F10"]]),
    line(
        "Sidebar",
        "Pick several threads",
        "Right-click one of them to settle, snooze or delete them all.",
        &[&[MOD, "Click"], &["Shift", "Click"]],
    ),
    line(
        "Sidebar",
        "Settle several threads",
        "Hold Settle and drag across rows.",
        &[&["Drag"]],
    ),
    line(
        "Sidebar",
        "Undo a settle or snooze",
        "For five seconds after.",
        &[&[MOD, "Z"]],
    ),
    line(
        "Settings",
        "Search settings",
        "/ works too.",
        &[&[MOD, "F"]],
    ),
    line("Settings", "Close Settings", "", &[&["Esc"]]),
    line(
        "Files and images",
        "Open a path from a terminal",
        "",
        &[&[MOD, "Click"]],
    ),
    line(
        "Files and images",
        "Zoom an image",
        "Drag to move. Double-click to fit.",
        &[&["Wheel"]],
    ),
    line(
        "Files and images",
        "Close a file or an image",
        "",
        &[&["Esc"]],
    ),
    line(
        "Prompt box",
        "Send",
        "Queues it while a run works.",
        &[&["Enter"]],
    ),
    line(
        "Prompt box",
        "Start a thread in the background",
        "In a new thread's box. It runs while you write the next one.",
        &[&[MOD, "Enter"]],
    ),
    line(
        "Prompt box",
        "Steer the run",
        "Sends it into the run now instead of queueing it.",
        &[&[MOD, "Enter"]],
    ),
    line(
        "Prompt box",
        "Send and start a new thread",
        "",
        &[&[MOD, ALT, "Enter"]],
    ),
    line("Prompt box", "New line", "", &[&["Shift", "Enter"]]),
    line("Prompt box", "Interrupt the run", "", &[&["Esc"]]),
    line("Prompt box", "Paste", "Images attach.", &[&[MOD, "V"]]),
    line(
        "Prompt box",
        "Screenshot the window you're in",
        "From any app, once switched on in General. Windows only.",
        &[&["Ctrl", "Alt", "S"]],
    ),
    line("Approvals and questions", "Allow", "", &[&[ALT, "Y"]]),
    line(
        "Approvals and questions",
        "Always allow",
        "When the agent offers it.",
        &[&[ALT, "A"]],
    ),
    line(
        "Approvals and questions",
        "Deny",
        "Sending a message denies too.",
        &[&[ALT, "N"]],
    ),
    line(
        "Approvals and questions",
        "Pick a question's answer",
        "",
        &[&[ALT, "1-9"]],
    ),
    line("Terminal", "Copy", COPY_DESC, COPY),
    line("Terminal", "Paste", "", &[&[MOD, "V"]]),
    line(
        "Terminal",
        "Paste an image",
        "Types the image's path.",
        &[&[ALT, "V"]],
    ),
    line(
        "Terminal",
        "Find",
        "Enter steps through matches.",
        &[&[MOD, "F"]],
    ),
    line("Terminal", "Open a link or file", "", &[&[MOD, "Click"]]),
];

impl Root {
    pub(super) fn shortcuts_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let groups = LINES.chunk_by(|a, b| a.section == b.section).map(|lines| {
            let rows = lines
                .iter()
                .map(|l| {
                    if !l.id.is_empty() {
                        return self.spot(index::line_spot(l), self.key_row(l, cx), false);
                    }
                    let caps = div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .children(l.keys.iter().map(|k| keys(k)));
                    self.spot(index::line_spot(l), row(l.name, l.desc, caps), false)
                })
                .collect();
            group(lines[0].section, rows)
        });
        div()
            .flex()
            .flex_col()
            .gap(px(28.))
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(colors::text3())
                    .child("Click a shortcut's keys in App to change them."),
            )
            .children(groups)
            .into_any_element()
    }

    fn key_row(&self, l: &Line, cx: &mut Context<Self>) -> AnyElement {
        let id = l.id;
        let saved = &self.state.keys;
        let waiting = self.settings.rebinding == Some(id);
        let note = self
            .settings
            .key_note
            .as_ref()
            .filter(|(k, _)| *k == id)
            .map(|(_, n)| n.clone());
        let desc = match note {
            Some(n) => n,
            None if waiting => "Press the new keys. Esc keeps the old ones.".to_string(),
            None => l.desc.to_string(),
        };
        let caps = crate::keys::caps(&crate::keys::stroke(id, saved));
        let caps: Vec<&str> = caps.iter().map(String::as_str).collect();
        let chord = div()
            .id(("key", LINES.iter().position(|x| x.id == id).unwrap_or(0)))
            .flex()
            .items_center()
            .h(px(30.))
            .px(px(6.))
            .rounded(px(7.))
            .cursor_pointer()
            .hover(|s| s.bg(colors::ink(0.06)))
            .when(waiting, |d| {
                d.bg(colors::ink(0.08))
                    .text_size(px(12.5))
                    .text_color(colors::text2())
                    .child("Press keys")
            })
            .when(!waiting, |d| d.child(keys(&caps)))
            .on_click(cx.listener(move |r, _, _, cx| {
                r.settings.rebinding = (!waiting).then_some(id);
                r.settings.key_note = None;
                cx.notify();
            }));
        let reset = crate::keys::changed(id, saved).then(|| {
            crate::widgets::button(
                (
                    "key-reset",
                    LINES.iter().position(|x| x.id == id).unwrap_or(0),
                ),
                "Reset",
            )
            .on_click(cx.listener(move |r, _, _, cx| {
                r.state.keys.remove(id);
                r.settings.rebinding = None;
                r.settings.key_note = None;
                r.save();
                crate::bind(cx, &r.state.keys);
                cx.notify();
            }))
        });
        let control = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .children(reset)
            .child(chord);
        row(l.name, desc, control)
    }

    /// A keystroke while a shortcut waits for its new keys. True when it was taken here.
    pub(crate) fn rebind(&mut self, k: &gpui::Keystroke, cx: &mut Context<Self>) -> bool {
        let Some(id) = self.settings.rebinding else {
            return false;
        };
        cx.notify();
        if k.key == "escape" && !k.modifiers.modified() {
            self.settings.rebinding = None;
            self.settings.key_note = None;
            return true;
        }
        let Some(keys) = crate::keys::pressed(k) else {
            self.settings.key_note =
                Some((id, "Hold Ctrl, Alt or Cmd, or use a function key.".into()));
            return true;
        };
        if crate::keys::taken(k, id, &self.state.keys, cx) {
            let caps = crate::keys::caps(k).join("+");
            self.settings.key_note = Some((id, format!("{caps} is already in use.")));
            return true;
        }
        self.state.keys.insert(id.to_string(), keys);
        if !crate::keys::changed(id, &self.state.keys) {
            self.state.keys.remove(id);
        }
        self.settings.rebinding = None;
        self.settings.key_note = None;
        self.save();
        crate::bind(cx, &self.state.keys);
        true
    }
}
