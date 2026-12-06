// The Settings screen, laid out like zeron's: it takes the whole window, with a plain list of
// views on the left and the open view on the right in one centered column. Views edit
// `Root::state` in place and save through `Root::save`, the same path the composer's picks take.
// A new view is one more `Tab` and one row in `TABS`; the palette lists every row too. A new
// fixed row goes in `index` and takes its name from there, so search finds it.

mod about;
mod agents;
mod appearance;
mod background;
mod controls;
mod defaults;
mod general;
mod index;
#[cfg(target_os = "macos")]
mod mac;
mod machines;
mod notifications;
mod phone;
mod picker;
mod resources;
mod restore;
mod scheduled;
mod search;
mod shortcuts;
mod sidebar_art;
mod task_edit;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Entity, FocusHandle, FontWeight, IntoElement,
    KeyDownEvent, MouseButton, Pixels, Point, ScrollHandle, SharedString, Window, div, prelude::*,
};
use hyprspace_proto::Agent;
use hyprspace_proto::state::ComposerPrefs;

pub(crate) use appearance::{set_terminal_font, terminal_font, terminal_line_height, ui_font};
pub use search::bind_keys;
pub(crate) use task_edit::TaskEdit;

use crate::assets::icon;
use crate::input::TextInput;
use crate::root::Root;
use crate::sidebar::{MAX_WIDTH, MIN_WIDTH, resize_edge};
use crate::zoom::px;
use crate::{colors, widgets};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tab {
    General,
    Appearance,
    Agents,
    Usage,
    Resources,
    Scheduled,
    Phone,
    Computers,
    Skills,
    Mcp,
    Shortcuts,
    About,
}

/// A dropdown open over a view.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Picker {
    Agent,
    Permission,
    Opener,
    Font,
    UiFont,
    Model(Agent),
    Effort(Agent),
}

/// What the screen remembers while the app runs: the open view and any open dropdown.
pub struct Settings {
    tab: Tab,
    focus: FocusHandle,
    menu: Option<(Point<Pixels>, Picker)>,
    /// Where each dropdown's field was last painted, so its menu drops from the field's edge
    /// like a select instead of from wherever the click landed.
    fields: Rc<RefCell<HashMap<Picker, Bounds<Pixels>>>>,
    /// The installed monospace families, read once when the Font menu first opens.
    fonts: RefCell<Option<Vec<String>>>,
    watch: resources::Watch,
    search: Option<Entity<TextInput>>,
    sel: usize,
    hits: ScrollHandle,
    page: ScrollHandle,
    jump: Option<search::Jump>,
    jumps: usize,
    restore: Option<Tab>,
    /// The shortcut waiting for its new keys.
    pub(crate) rebinding: Option<&'static str>,
    /// Why the last keys pressed for a shortcut were turned down.
    pub(crate) key_note: Option<(&'static str, String)>,
}

impl Settings {
    pub(crate) fn tab(&self) -> Tab {
        self.tab
    }

    pub(crate) fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.menu = None;
        self.jump = None;
        self.restore = None;
        self.rebinding = None;
        self.key_note = None;
    }

    pub(crate) fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    pub fn new(cx: &mut App) -> Self {
        Self {
            tab: Tab::General,
            focus: cx.focus_handle(),
            menu: None,
            fields: Rc::default(),
            fonts: RefCell::default(),
            watch: Default::default(),
            search: None,
            sel: 0,
            hits: ScrollHandle::new(),
            page: ScrollHandle::new(),
            jump: None,
            jumps: 0,
            restore: None,
            rebinding: None,
            key_note: None,
        }
    }
}

pub(crate) struct Entry {
    pub(crate) tab: Tab,
    pub(crate) label: &'static str,
    pub(crate) desc: &'static str,
    pub(crate) icon: &'static str,
}

/// Every view in nav order. The palette lists them too.
pub(crate) const TABS: &[Entry] = &[
    Entry {
        tab: Tab::General,
        label: "General",
        desc: "Defaults for new threads",
        icon: "sliders-horizontal",
    },
    Entry {
        tab: Tab::Appearance,
        label: "Appearance",
        desc: "Theme, fonts and motion",
        icon: "palette",
    },
    Entry {
        tab: Tab::Agents,
        label: "Agents",
        desc: "Each agent's model and effort",
        icon: "bot",
    },
    Entry {
        tab: Tab::Usage,
        label: "Usage",
        desc: "What each agent has used",
        icon: "gauge",
    },
    Entry {
        tab: Tab::Resources,
        label: "Resources",
        desc: "CPU and memory each thread uses",
        icon: "activity",
    },
    Entry {
        tab: Tab::Scheduled,
        label: "Scheduled",
        desc: "Threads that start on a schedule or on GitHub",
        icon: "clock",
    },
    Entry {
        tab: Tab::Phone,
        label: "Phone",
        desc: "Your threads on your phone",
        icon: "smartphone",
    },
    Entry {
        tab: Tab::Computers,
        label: "Computers",
        desc: "Run threads on your other computers",
        icon: "monitor",
    },
    Entry {
        tab: Tab::Skills,
        label: "Skills",
        desc: "Reusable instructions for Claude",
        icon: "zap",
    },
    Entry {
        tab: Tab::Mcp,
        label: "MCP servers",
        desc: "Tools your agents can call",
        icon: "plug",
    },
    Entry {
        tab: Tab::Shortcuts,
        label: "Shortcuts",
        desc: "Keys and clicks",
        icon: "keyboard",
    },
    Entry {
        tab: Tab::About,
        label: "About",
        desc: "Version and updates",
        icon: "info",
    },
];

impl Root {
    pub(crate) fn settings(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let i = TABS
            .iter()
            .position(|e| e.tab == self.settings.tab)
            .unwrap_or(0);
        let entry = &TABS[i];
        let body = match self.settings.tab {
            Tab::General => self.general(cx),
            Tab::Appearance => self.appearance(cx),
            Tab::Agents => self.agents_page(cx),
            Tab::Usage => self.usage_page(cx),
            Tab::Resources => self.resources_page(cx),
            Tab::Scheduled => self.scheduled_page(cx),
            Tab::Phone => self.phone_page(cx),
            Tab::Computers => self.machines_page(cx),
            Tab::Skills => self.skills_page(window, cx),
            Tab::Mcp => self.mcp_page(cx),
            Tab::Shortcuts => self.shortcuts_page(cx),
            Tab::About => self.about(cx),
        };
        let menu = self.picker(window, cx);
        let input = self.search_input(window, cx);
        div()
            .id("settings")
            .key_context("Settings")
            .track_focus(&self.settings.focus)
            .on_action(
                cx.listener(|r, _: &search::FindSetting, window, cx| r.focus_search(window, cx)),
            )
            .on_key_down(cx.listener(|r, e: &KeyDownEvent, window, cx| {
                match e.keystroke.key.as_str() {
                    "escape" => r.settings_escape(window, cx),
                    // only with nothing else focused, or it would eat a typed slash; stopping it keeps
                    // Windows from typing the slash into the box it just focused
                    "/" if r.settings.focus.is_focused(window)
                        && !e.keystroke.modifiers.modified() =>
                    {
                        cx.stop_propagation();
                        r.focus_search(window, cx)
                    }
                    _ => {}
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|r, _, _, cx| {
                    if r.settings.jump.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .relative()
            .size_full()
            .flex()
            .child(self.settings_nav(&input, window, cx))
            .child(
                div()
                    .id("settings-page")
                    .track_scroll(&self.settings.page)
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    // each page settles a few pixels down into place as it fades in
                    .child(crate::slide::ease_in(
                        div()
                            .relative()
                            .child(controls::page(entry.label, entry.desc, body)),
                        ("settings-tab", i),
                        220,
                        |d, t| d.opacity(t).top(px(-6. * (1. - t))),
                    )),
            )
            .children(menu)
            .children(self.restore_dialog(cx))
            .into_any_element()
    }

    fn settings_nav(
        &self,
        input: &Entity<TextInput>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let query = input.read(cx).text().to_string();
        let searching = !query.trim().is_empty();
        let search = self.search_box(input, window, cx);
        let hits = searching.then(|| self.search_hits(&query, cx));
        let items = TABS.iter().enumerate().map(|(i, e)| {
            let on = e.tab == self.settings.tab;
            let tab = e.tab;
            div()
                .id(("settings-tab", i))
                .flex()
                .items_center()
                .gap(px(10.))
                .h(px(32.))
                .px(px(10.))
                .rounded(px(6.))
                .text_size(px(14.))
                .cursor_pointer()
                .when(on, |d| {
                    d.bg(colors::ink(0.07))
                        .text_color(colors::text1())
                        .font_weight(FontWeight::MEDIUM)
                })
                .when(!on, |d| {
                    d.text_color(colors::text2())
                        .hover(|s| s.bg(colors::ink(0.04)).text_color(colors::text1()))
                })
                .child(icon(
                    e.icon,
                    16.,
                    if on { colors::text1() } else { colors::text2() },
                ))
                .child(e.label)
                .on_click(cx.listener(move |r, _: &ClickEvent, _, cx| {
                    r.settings.set_tab(tab);
                    if tab == Tab::Agents {
                        r.updater.read(cx).look_at_agents();
                    }
                    cx.notify();
                }))
        });
        let back = div()
            .id("settings-back")
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(32.))
            .px(px(10.))
            .rounded(px(6.))
            .text_size(px(14.))
            .text_color(colors::text2())
            .cursor_pointer()
            .hover(|s| s.bg(colors::ink(0.04)).text_color(colors::text1()))
            .child(icon("arrow-left", 16., colors::text2()))
            .child(div().flex_1().child("Back"))
            .when(!searching, |d| d.child(widgets::keycap("Esc")))
            .on_click(cx.listener(|r, _: &ClickEvent, window, cx| r.close_settings(window, cx)));
        div()
            .relative()
            .flex_none()
            .w(px(self.state.sidebar_width.clamp(MIN_WIDTH, MAX_WIDTH)))
            .h_full()
            .flex()
            .flex_col()
            .gap(px(2.))
            .p(px(10.))
            .border_r_1()
            .border_color(colors::border0())
            .bg(colors::surface1())
            .child(
                div()
                    .px(px(10.))
                    .pt(px(10.))
                    .pb(px(6.))
                    .text_size(px(12.))
                    .text_color(colors::text3())
                    .child("Settings"),
            )
            .child(search)
            .children(hits)
            .when(!searching, |d| d.children(items).child(div().flex_1()))
            .child(back)
            .child(resize_edge())
            .into_any_element()
    }

    /// A dropdown's face that opens `picker`. Its bounds are kept so the menu can open right
    /// under it.
    fn dropdown(
        &self,
        picker: Picker,
        label: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let fields = self.settings.fields.clone();
        let id = SharedString::from(format!("set-pick-{}", picker_key(picker)));
        div()
            .on_children_prepainted(move |b, _, _| {
                if let Some(b) = b.first() {
                    fields.borrow_mut().insert(picker, *b);
                }
            })
            .child(
                widgets::select(id, label)
                    .min_w(px(150.))
                    .max_w(px(240.))
                    .on_click(cx.listener(move |r, e: &ClickEvent, _, cx| {
                        r.settings.menu = Some((e.position(), picker));
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    /// Changes the composer's saved picks, saves them, and hands them to the composer so the next
    /// thread starts with them.
    fn update_prefs(&mut self, f: impl FnOnce(&mut ComposerPrefs), cx: &mut Context<Self>) {
        f(&mut self.state.composer);
        self.save();
        let prefs = self.state.composer.clone();
        self.composer.update(cx, |c, cx| c.set_prefs(prefs, cx));
        cx.notify();
    }
}

fn picker_key(p: Picker) -> String {
    match p {
        Picker::Agent => "agent".into(),
        Picker::Permission => "permission".into(),
        Picker::Opener => "opener".into(),
        Picker::Font => "font".into(),
        Picker::UiFont => "ui-font".into(),
        Picker::Model(a) => format!("model-{}", a.cli()),
        Picker::Effort(a) => format!("effort-{}", a.cli()),
    }
}
