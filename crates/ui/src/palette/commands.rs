// What the palette offers and what each entry does, built fresh each time it opens from the
// root's state. Starting work goes through the composer: New thread opens it there, and it picks
// the agent, model and effort, so there are no per-agent entries.

use gpui::{
    AnyElement, AppContext, Context, Entity, Focusable, IntoElement, SharedString, Window,
    anchored, deferred, div, point, prelude::*,
};
use hyprspace_proto::state::ThreadKind;
use hyprspace_proto::state::{DockTab, Scheme};
use hyprspace_proto::{Command, Opener};
use hyprspace_theme::THEMES;

use super::{Glyph, IN_TERMINALS, IN_THREADS, Item, Palette, PaletteEvent, TogglePalette};
use crate::root::{Action, MenuEntry, Root, Screen, View};
use crate::settings::{TABS, Tab};
use crate::zoom::px;

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    NewThread,
    NewTerminal,
    NoProject,
    OpenFolder,
    Thread(u64),
    NextWaiting,
    ToggleDock,
    ToggleSidebar,
    ToggleTerminal,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    GitPanel,
    Issues,
    SearchFiles,
    Scheme(Scheme),
    Theme(&'static str),
    OpenIn(Opener),
    Settings,
    SettingsTab(Tab),
    SearchSettings,
    Intro,
    ShuffleWallpaper,
    Frames,
    Act(Action),
}

impl Root {
    fn palette_items(&self, window: &Window) -> Vec<Item> {
        let space = self.current_space();
        let mut out = vec![
            Item::new(
                "Start",
                "New thread",
                Glyph::Icon("square-pen"),
                Cmd::NewThread,
            ),
            Item::new(
                "Start",
                "New terminal",
                Glyph::Icon("square-terminal"),
                Cmd::NewTerminal,
            ),
            Item::new(
                "Start",
                "New thread without a project",
                Glyph::Icon("message-square"),
                Cmd::NoProject,
            ),
            Item::new(
                "Start",
                "Open a folder",
                Glyph::Icon("folder-plus"),
                Cmd::OpenFolder,
            )
            .sub("Adds it to the sidebar"),
        ];
        out.push(
            Item::new(
                "Threads",
                "Next thread waiting on you",
                Glyph::Icon("hand"),
                Cmd::NextWaiting,
            )
            .hint(crate::keys::hint("next-waiting", &self.state.keys)),
        );
        // every thread by its title, under its folder. Archived ones are parked on purpose.
        let current = match self.screen {
            Screen::Thread(id) => Some(id),
            _ => None,
        };
        for s in self.state.spaces.iter().filter(|s| !s.archived) {
            for t in s.threads.iter().filter(|t| !t.side) {
                let glyph = match t.agent() {
                    Some(l) => Glyph::Mark(l.agent),
                    None => Glyph::Icon("square-terminal"),
                };
                let title = if t.title.is_empty() {
                    "New thread"
                } else {
                    &t.title
                };
                let sub = if current == Some(t.id) {
                    format!("{} · current", s.name)
                } else {
                    s.name.clone()
                };
                out.push(Item::new("Threads", title, glyph, Cmd::Thread(t.id)).sub(sub));
            }
        }
        out.extend(self.thread_actions());
        let dark = crate::colors::dark(self.state.appearance.scheme, window.appearance());
        out.push(
            Item::new(
                "View",
                "Show or hide the sidebar",
                Glyph::Icon("panel-left"),
                Cmd::ToggleSidebar,
            )
            .hint(crate::keys::hint("sidebar", &self.state.keys)),
        );
        out.push(
            Item::new("View", "Zoom in", Glyph::Icon("plus"), Cmd::ZoomIn)
                .hint(crate::keys::hint("zoom-in", &self.state.keys)),
        );
        out.push(
            Item::new("View", "Zoom out", Glyph::Icon("minus"), Cmd::ZoomOut)
                .hint(crate::keys::hint("zoom-out", &self.state.keys)),
        );
        out.push(
            Item::new("View", "Actual size", Glyph::Icon("search"), Cmd::ZoomReset)
                .hint(crate::keys::hint("zoom-reset", &self.state.keys)),
        );
        out.push(
            Item::new(
                "View",
                "Show or hide files and git",
                Glyph::Icon("panel-right"),
                Cmd::ToggleDock,
            )
            .hint(crate::keys::hint("dock", &self.state.keys)),
        );
        if self.structured_on_screen().is_some() {
            out.push(
                Item::new(
                    "View",
                    "Show or hide the terminal",
                    Glyph::Icon("square-terminal"),
                    Cmd::ToggleTerminal,
                )
                .hint(crate::keys::hint("terminal", &self.state.keys)),
            );
        }
        out.push(Item::new(
            "View",
            "Open the git panel",
            Glyph::Icon("git-branch"),
            Cmd::GitPanel,
        ));
        out.push(Item::new(
            "View",
            "Open issues",
            Glyph::Icon("circle-dot"),
            Cmd::Issues,
        ));
        out.push(
            Item::new(
                "View",
                "Search in files",
                Glyph::Icon("search"),
                Cmd::SearchFiles,
            )
            .hint("Ctrl+Shift+F"),
        );
        out.push(if dark {
            Item::new(
                "View",
                "Switch to light mode",
                Glyph::Icon("sun"),
                Cmd::Scheme(Scheme::Light),
            )
        } else {
            Item::new(
                "View",
                "Switch to dark mode",
                Glyph::Icon("moon"),
                Cmd::Scheme(Scheme::Dark),
            )
        });
        for t in THEMES
            .iter()
            .filter(|t| t.id != self.state.appearance.theme)
        {
            out.push(
                Item::new(
                    "Theme",
                    format!("{} theme", t.name),
                    Glyph::Icon("palette"),
                    Cmd::Theme(t.id),
                )
                .sub(t.blurb),
            );
        }
        out.push(Item::new(
            "Theme",
            "Shuffle wallpaper",
            Glyph::Icon("image-plus"),
            Cmd::ShuffleWallpaper,
        ));
        if let Some(folder) = space.and_then(|s| self.state.space(s)?.cwd.clone()) {
            for o in &self.work.openers {
                out.push(
                    Item::new(
                        "Open",
                        format!("Open in {}", o.name()),
                        Glyph::Icon("external-link"),
                        Cmd::OpenIn(*o),
                    )
                    .sub(crate::workbench::short(&folder)),
                );
            }
        }
        out.push(Item::new(
            "Settings",
            "Settings",
            Glyph::Icon("settings"),
            Cmd::Settings,
        ));
        out.push(Item::new(
            "Settings",
            "Search settings",
            Glyph::Icon("search"),
            Cmd::SearchSettings,
        ));
        for t in TABS {
            out.push(
                Item::new(
                    "Settings",
                    t.label,
                    Glyph::Icon(t.icon),
                    Cmd::SettingsTab(t.tab),
                )
                .sub(t.desc),
            );
        }
        out.push(
            Item::new(
                "Settings",
                "Replay the intro",
                Glyph::Icon("sparkles"),
                Cmd::Intro,
            )
            .sub("What HyprSpace is and how it fits together"),
        );
        if std::env::var_os("HYPRSPACE_DEV").is_some() {
            out.push(
                Item::new(
                    "View",
                    "Show or hide frame times",
                    Glyph::Icon("gauge"),
                    Cmd::Frames,
                )
                .sub("Dev builds only"),
            );
        }
        out
    }

    /// The thread on screen's own menu, the same choices as a right-click on its row. Those that
    /// open beside the pointer, and Delete, which asks twice there, stay in the menu.
    fn thread_actions(&self) -> Vec<Item> {
        let Screen::Thread(id) = self.screen else {
            return Vec::new();
        };
        let Some((_, t)) = self.state.thread(id) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut add = |label: String, hint: Option<SharedString>, action: Action, mark| {
            if matches!(
                action,
                Action::ProjectIcon(_) | Action::SnoozeCustom(_) | Action::RemoveThread(_)
            ) {
                return;
            }
            let glyph = crate::root::glyph(&action, &label).unwrap_or(mark);
            let item = Item::new("This thread", label, Glyph::Icon(glyph), Cmd::Act(action));
            out.push(match hint {
                Some(h) => item.sub(h.to_string()),
                None => item,
            });
        };
        for entry in self.thread_menu(t) {
            match entry {
                MenuEntry::Item {
                    label,
                    hint,
                    action,
                } => add(label.to_string(), hint, action, "ellipsis"),
                MenuEntry::Sub {
                    label,
                    icon,
                    entries,
                } => {
                    for e in entries {
                        if let MenuEntry::Item {
                            label: inner,
                            hint,
                            action,
                        } = e
                        {
                            add(format!("{label} › {inner}"), hint, action, icon);
                        }
                    }
                }
                MenuEntry::Divider => {}
            }
        }
        out
    }

    fn search_threads(&mut self, query: &str) {
        self.finding += 1;
        let query = query.trim();
        if query.chars().count() < 2 {
            return;
        }
        let journals = self
            .state
            .spaces
            .iter()
            .filter(|s| s.machine.is_none())
            .flat_map(|s| &s.threads)
            .filter(|t| !t.side && matches!(t.kind, ThreadKind::Structured { .. }))
            .map(|t| (t.id, t.journal()))
            .collect();
        self.client.send(Command::SearchJournals {
            request: self.finding,
            query: query.to_string(),
            journals,
        });
    }

    pub(crate) fn found(&mut self, request: u64, hits: &[(u64, String)], cx: &mut Context<Self>) {
        let Some(palette) = self.palette.clone().filter(|_| request == self.finding) else {
            return;
        };
        let items: Vec<Item> = hits
            .iter()
            .filter_map(|(id, line)| {
                let (s, t) = self.state.thread(*id)?;
                Some(
                    Item::new(
                        IN_THREADS,
                        format!("{} \u{203a} {}", s.name, t.title),
                        Glyph::Icon("text-search"),
                        Cmd::Thread(*id),
                    )
                    .sub(line.clone()),
                )
            })
            .collect();
        palette.update(cx, |p, cx| p.add_hits(items, cx));
    }

    /// Terminal threads whose scrollback holds `query`, newest line per thread.
    fn terminal_hits(&self, query: &str, cx: &gpui::App) -> Vec<Item> {
        if query.trim().chars().count() < 2 {
            return Vec::new();
        }
        let mut out = Vec::new();
        for s in &self.state.spaces {
            for t in &s.threads {
                let Some(View::Terminal(v)) = self.views.get(&t.id) else {
                    continue;
                };
                if let Some(snippet) = v.read(cx).snippet(query.trim()) {
                    let title = if t.title.is_empty() {
                        "Terminal"
                    } else {
                        &t.title
                    };
                    out.push(
                        Item::new(
                            IN_TERMINALS,
                            format!("{} › {title}", s.name),
                            Glyph::Icon("text-search"),
                            Cmd::Thread(t.id),
                        )
                        .sub(snippet),
                    );
                }
            }
        }
        out
    }

    pub(crate) fn toggle_palette(
        &mut self,
        _: &TogglePalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(p) = self.palette.take() {
            let back = p.read(cx).back.clone();
            if let Some(f) = back {
                window.focus(&f, cx);
            }
            cx.notify();
            return;
        }
        let items = self.palette_items(window);
        let back = window.focused(cx);
        let palette = cx.new(|cx| Palette::new(items, back, cx));
        cx.subscribe_in(&palette, window, Self::on_palette).detach();
        let focus = palette.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.palette = Some(palette);
        self.menu = None;
        cx.notify();
    }

    fn on_palette(
        &mut self,
        palette: &Entity<Palette>,
        e: &PaletteEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match e {
            PaletteEvent::Query(q) => {
                let hits = self.terminal_hits(q, cx);
                palette.update(cx, |p, cx| p.set_hits(hits, cx));
                self.search_threads(q);
            }
            PaletteEvent::Close => self.toggle_palette(&TogglePalette, window, cx),
            PaletteEvent::Run(cmd) => {
                let cmd = cmd.clone();
                self.toggle_palette(&TogglePalette, window, cx);
                self.run_command(cmd, window, cx);
            }
        }
    }

    fn run_command(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
        let space = self.current_space();
        match cmd {
            Cmd::NewThread => match space {
                Some(s) => self.act(Action::NewThread(s), window, cx),
                None => {
                    self.park_draft(cx);
                    self.pick_thread_folder(window, cx)
                }
            },
            Cmd::NewTerminal => match space {
                Some(s) => self.act(Action::NewTerminal(s), window, cx),
                None => self.pick_thread_folder(window, cx),
            },
            Cmd::NoProject => self.no_project(window, cx),
            Cmd::OpenFolder => self.pick_thread_folder(window, cx),
            Cmd::Thread(id) => self.open_thread(id, window, cx),
            Cmd::NextWaiting => self.next_waiting(&crate::sidebar::NextWaiting, window, cx),
            Cmd::ToggleDock => self.toggle_dock(&crate::workbench::ToggleDock, window, cx),
            Cmd::ToggleSidebar => self.toggle_sidebar(&crate::workbench::ToggleSidebar, window, cx),
            Cmd::ToggleTerminal => {
                self.toggle_terminal(&crate::workbench::ToggleTerminal, window, cx)
            }
            Cmd::ZoomIn => self.zoom_in(&crate::workbench::ZoomIn, window, cx),
            Cmd::ZoomOut => self.zoom_out(&crate::workbench::ZoomOut, window, cx),
            Cmd::ZoomReset => self.zoom_reset(&crate::workbench::ZoomReset, window, cx),
            Cmd::SearchFiles => self.search_files(&crate::workbench::SearchFiles, window, cx),
            Cmd::GitPanel => {
                self.state.dock.open = true;
                self.state.dock.show(DockTab::Git);
                self.save();
            }
            Cmd::Issues => {
                self.state.dock.open = true;
                self.state.dock.show(DockTab::Issues);
                self.save();
            }
            Cmd::Scheme(scheme) => {
                self.state.appearance.scheme = scheme;
                self.apply_theme(window);
                self.save();
            }
            Cmd::Theme(id) => {
                self.state.appearance.theme = id.to_string();
                self.apply_theme(window);
                self.save();
            }
            Cmd::OpenIn(opener) => {
                if let Some(folder) = space.and_then(|s| self.state.space(s)?.cwd.clone()) {
                    self.open_in(opener, &folder, cx);
                }
            }
            Cmd::Settings => self.open_settings(window, cx),
            Cmd::SettingsTab(tab) => self.open_settings_at(tab, window, cx),
            Cmd::SearchSettings => {
                self.open_settings(window, cx);
                self.focus_search(window, cx);
            }
            Cmd::Intro => self.show_intro(window, cx),
            Cmd::Frames => self.toggle_frame_meter(cx),
            Cmd::ShuffleWallpaper => self.shuffle_background(cx),
            Cmd::Act(action) => self.act(action, window, cx),
        }
        cx.notify();
    }

    /// The palette over a dimmed window, a little above center.
    pub(crate) fn palette_overlay(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let palette = self.palette.clone()?;
        let size = window.viewport_size();
        Some(
            deferred(
                anchored().position(point(px(0.), px(0.))).child(
                    div()
                        .id("palette-scrim")
                        .w(size.width)
                        .h(size.height)
                        .occlude()
                        .bg(crate::colors::bg().opacity(0.64))
                        .flex()
                        .items_start()
                        .justify_center()
                        .pt(size.height * 0.13)
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(|r, _, window, cx| {
                                r.toggle_palette(&TogglePalette, window, cx)
                            }),
                        )
                        .child(crate::slide::rise_in(palette, "palette-in"))
                        .map(|scrim| {
                            crate::slide::ease_in(scrim, "palette-scrim-in", 140, |d, t| {
                                d.opacity(t)
                            })
                        }),
                ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}
