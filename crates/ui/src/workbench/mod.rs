// The main area: one thread at a time, with the bar above it and the dock beside it. A file or a
// diff opens over it in the viewer card. This module holds what the root does to them; `frame.rs`
// draws the thread and the dock, `header.rs` a terminal thread's title bar, `bar.rs` the row
// above with the Open button, `card.rs` the viewer card. Reasons for the shape:
// docs/internals/threads.md.

mod bar;
mod card;
mod crumbs;
mod drawer;
mod frame;
mod header;
mod servers;

pub use header::{DROP_VERB, PaneDrag, short};
pub use servers::link as server_link;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{
    AppContext, Context, Entity, FocusHandle, Focusable, KeyBinding, Pixels, Point, SharedString,
    Task, Window, actions,
};
use hyprspace_proto::state::DockTab;
use hyprspace_proto::{Command, FolderCommand, FolderEvent, Opener, Pane};

use crate::dock::{Dock, DockEvent};
use crate::root::{Root, Screen, View};
use crate::viewer::{Viewer, ViewerEvent};

actions!(
    hyprspace,
    [
        ToggleDock,
        SearchFiles,
        ToggleSidebar,
        ToggleTerminal,
        ZoomIn,
        ZoomOut,
        ZoomReset
    ]
);

pub fn bind_keys(cx: &mut gpui::App) {
    cx.bind_keys([
        KeyBinding::new("secondary-shift-f", SearchFiles, None),
        KeyBinding::new("secondary-+", ZoomIn, None),
        KeyBinding::new("secondary-shift-=", ZoomIn, None),
    ]);
}

/// What the viewer card shows, the space it was opened in, and what had the keyboard before it,
/// which gets it back when the card closes.
pub(crate) struct Viewing {
    pub(crate) space: u64,
    pub(crate) pane: Pane,
    back: Option<FocusHandle>,
}

/// The root's state for the main area, the dock and the viewer. One field on `Root` so the root
/// stays small.
pub struct Work {
    pub(crate) dock: Entity<Dock>,
    /// The viewer, made the first time a file or a diff is shown.
    pub(crate) viewer: Option<Entity<Viewer>>,
    /// The viewer card, while it is open.
    pub(crate) viewing: Option<Viewing>,
    /// Apps that can open a folder here, editors first. Explorer or Finder is always there.
    pub(crate) openers: Vec<Opener>,
    /// The Open button's menu, where it was opened.
    pub(crate) popup: Option<Point<Pixels>>,
    pub(crate) server_menu: Option<(Point<Pixels>, hyprspace_proto::resources::Server)>,
    /// A launch that failed, shown in the bar for a few seconds.
    pub(crate) notice: Option<SharedString>,
    pub(crate) calm: bool,
    notice_task: Option<Task<()>>,
    /// A path a terminal asked to open, waiting for the next draw to have the window.
    pub(crate) pending: Option<(PathBuf, Option<u32>, Option<u32>)>,
    pub(crate) show: Option<Pane>,
    /// What the dock was last told, so it is only told again when that changes.
    dock_sync: Option<DockSync>,
    /// The dock's slide (`crate::slide`).
    pub(crate) dock_flips: crate::slide::Flips,
    pub(crate) drawers: HashMap<u64, drawer::Drawer>,
    pub(crate) drawer_height: f32,
    pub(crate) compose: Option<u64>,
    pub(crate) open: Option<u64>,
    /// A thread whose agent signs in again in a shell under it, on the next draw.
    pub(crate) sign_in: Option<u64>,
    /// A Settings page a thread asked for, opened on the next draw.
    pub(crate) settings: Option<crate::settings::Tab>,
    /// The side chat shown in the dock, when one is.
    pub(crate) side: Option<u64>,
    pub(crate) side_sync: Option<crate::root::SideSync>,
}

/// The folder the dock follows, the computer it is on, whether the dock is out, and the file the
/// viewer shows.
type DockSync = (
    Option<PathBuf>,
    Option<String>,
    bool,
    (Vec<DockTab>, Option<DockTab>),
    Option<PathBuf>,
);

impl Work {
    pub fn new(
        client: hyprspace_proto::Client,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) -> Self {
        client.send(Command::Folder(FolderCommand::Openers));
        let dock = cx.new(|cx| Dock::new(client, cx));
        cx.subscribe_in(&dock, window, |root, _, e: &DockEvent, window, cx| {
            root.on_dock(e, window, cx)
        })
        .detach();
        Self {
            dock,
            viewer: None,
            viewing: None,
            openers: vec![Opener::Files],
            popup: None,
            server_menu: None,
            notice: None,
            calm: false,
            notice_task: None,
            pending: None,
            show: None,
            dock_sync: None,
            dock_flips: Default::default(),
            drawers: HashMap::new(),
            drawer_height: 260.,
            compose: None,
            open: None,
            sign_in: None,
            settings: None,
            side: None,
            side_sync: None,
        }
    }
}

impl Root {
    /// The space on screen: the thread's, or the composer's.
    pub(crate) fn current_space(&self) -> Option<u64> {
        match self.screen {
            Screen::Thread(id) => self.state.thread(id).map(|(s, _)| s.id),
            Screen::Compose(space) => space,
            Screen::Settings => None,
        }
    }

    /// Opens a file or a diff in the viewer card, over whatever is on screen.
    pub(crate) fn show_viewer(&mut self, pane: Pane, window: &mut Window, cx: &mut Context<Self>) {
        let Some(space) = self.current_space() else {
            return;
        };
        let viewer = self.viewer(window, cx);
        let machine = self.machine_of(space);
        // another file over unsaved edits: the edits come first
        let other = self.work.viewing.as_ref().is_some_and(|v| v.pane != pane)
            || viewer.read(cx).machine() != machine.as_deref();
        if other && viewer.read(cx).dirty(cx) {
            viewer.update(cx, |v, cx| v.may_close(cx));
            return;
        }
        viewer.update(cx, |v, cx| {
            v.set_machine(machine);
            v.show(pane.clone(), cx)
        });
        // a card already open hands on the focus it was keeping
        let back = match self.work.viewing.take() {
            Some(open) => open.back,
            None => window.focused(cx),
        };
        self.work.viewing = Some(Viewing { space, pane, back });
        let focus = viewer.focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    /// Closes the viewer card. A file with unsaved edits asks first, and closes the card itself
    /// once the user has answered (`ViewerEvent::Close`).
    pub(crate) fn close_viewer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(v) = self.work.viewer.clone()
            && self.work.viewing.is_some()
            && !v.update(cx, |v, cx| v.may_close(cx))
        {
            return;
        }
        self.close_viewer_now(window, cx);
    }

    /// Closes the viewer card and gives the keyboard back to what had it.
    fn close_viewer_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(v) = &self.work.viewer {
            v.update(cx, |v, _| v.forget());
        }
        // after the click that closed it, which would otherwise keep the focus where it landed
        if let Some(back) = self.work.viewing.take().and_then(|v| v.back) {
            window.defer(cx, move |window, cx| window.focus(&back, cx));
        }
        cx.notify();
    }

    /// The viewer, made on first use.
    pub(crate) fn viewer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<Viewer> {
        if let Some(v) = &self.work.viewer {
            return v.clone();
        }
        let client = self.client.clone();
        let v = cx.new(|cx| Viewer::new(client, cx));
        cx.subscribe_in(&v, window, |root, _, e: &ViewerEvent, window, cx| match e {
            ViewerEvent::Close => root.close_viewer_now(window, cx),
            ViewerEvent::Open(pane) => root.show_viewer(pane.clone(), window, cx),
            // the card's title marks unsaved edits
            ViewerEvent::Dirty => cx.notify(),
        })
        .detach();
        self.work.viewer = Some(v.clone());
        v
    }

    /// A path ctrl+clicked in a terminal, or a file picked in the dock: the viewer shows it,
    /// at its line. A video plays over the window, and other media the viewer can't draw goes to
    /// the system's app for it.
    pub(crate) fn open_path(
        &mut self,
        path: PathBuf,
        line: Option<u32>,
        col: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if crate::viewer::is_media(&path) {
            let local = self
                .current_space()
                .and_then(|s| self.machine_of(s))
                .is_none();
            if local && crate::attach::is_video(&path) {
                self.show_media(path, cx);
            } else if local {
                self.client.send(Command::OpenFile { path, line, col });
            }
            return;
        }
        self.show_viewer(Pane::File { path, line, col }, window, cx);
    }

    pub(crate) fn toggle_sidebar(
        &mut self,
        _: &ToggleSidebar,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.sidebar_hidden = !self.state.sidebar_hidden;
        self.save();
        cx.notify();
    }

    pub(crate) fn zoom_in(&mut self, _: &ZoomIn, window: &mut Window, _: &mut Context<Self>) {
        self.zoom_to(crate::zoom::step(self.state.appearance.zoom, true), window);
    }

    pub(crate) fn zoom_out(&mut self, _: &ZoomOut, window: &mut Window, _: &mut Context<Self>) {
        self.zoom_to(crate::zoom::step(self.state.appearance.zoom, false), window);
    }

    pub(crate) fn zoom_reset(&mut self, _: &ZoomReset, window: &mut Window, _: &mut Context<Self>) {
        self.zoom_to(1.0, window);
    }

    fn zoom_to(&mut self, z: f32, window: &mut Window) {
        if z == self.state.appearance.zoom {
            return;
        }
        self.state.appearance.zoom = z;
        self.save();
        self.apply_theme(window);
    }

    pub(crate) fn search_files(
        &mut self,
        _: &SearchFiles,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.dock.open = true;
        self.state
            .dock
            .show(hyprspace_proto::state::DockTab::Search);
        self.work
            .dock
            .update(cx, |d, cx| d.focus_search(window, cx));
        self.save();
        cx.notify();
    }

    pub(crate) fn toggle_dock(
        &mut self,
        _: &ToggleDock,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.dock.open = !self.state.dock.open;
        if self.state.dock.open {
            self.work.dock.update(cx, |d, cx| d.focus_home(window, cx));
        }
        self.save();
        cx.notify();
    }

    fn on_dock(&mut self, e: &DockEvent, window: &mut Window, cx: &mut Context<Self>) {
        match e {
            DockEvent::Tabs(tabs, tab) => {
                self.state.dock.tabs = tabs.clone();
                self.state.dock.tab = *tab;
                self.save();
            }
            DockEvent::SideChat => self.start_side_chat(window, cx),
            DockEvent::Hide => {
                self.state.dock.open = false;
                self.save();
            }
            DockEvent::Open(Pane::File { path, line, col }) => {
                self.open_path(path.clone(), *line, *col, window, cx)
            }
            DockEvent::Open(pane) => self.show_viewer(pane.clone(), window, cx),
            DockEvent::FileMenu(at, path) => {
                let local = self.work.dock.read(cx).machine().is_none();
                self.file_menu(*at, path.clone(), None, None, local, cx)
            }
            DockEvent::Side(side) => self.work.side = *side,
            DockEvent::BringBack(side) => self.bring_side_back(*side, cx),
            DockEvent::DeleteSide(side) => self.delete_side(*side, cx),
            DockEvent::RunAutomation(id) => {
                let n = self.ran.as_ref().map_or(0, |(_, n, _)| n + 1);
                self.ran = Some((*id, n, self.fire(*id, None, cx)));
            }
            DockEvent::PauseAutomation(id, paused) => {
                if let Some(t) = self.state.scheduled.iter_mut().find(|t| t.id == *id) {
                    t.paused = *paused;
                }
                self.save();
            }
            DockEvent::DeleteAutomation(id) => {
                self.state.scheduled.retain(|t| t.id != *id);
                self.save();
            }
            DockEvent::GoTo(thread) => self.work.open = Some(*thread),
            DockEvent::LinkPr(number) => {
                if let Screen::Thread(id) = self.screen {
                    self.link_pr(id, *number, cx);
                }
            }
            DockEvent::IssueThread(issue) => {
                let space = self.current_space();
                self.compose_with(space, crate::dock::issue_prompt(issue), window, cx);
            }
            DockEvent::EditAutomation(id) => {
                self.edit_task(*id, cx);
                self.work.settings = Some(crate::settings::Tab::Scheduled);
            }
        }
        cx.notify();
    }

    /// The folder the dock follows: the thread on screen's, else the space's.
    fn dock_folder(&self, space: u64) -> Option<PathBuf> {
        let s = self.state.space(space)?;
        let thread = match self.screen {
            Screen::Thread(id) => s.threads.iter().find(|t| t.id == id).map(|t| t.cwd()),
            _ => None,
        };
        thread
            .filter(|p| !p.as_os_str().is_empty())
            .cloned()
            .or_else(|| s.cwd.clone())
    }

    fn dock_home(&self, space: u64) -> crate::dock::Home {
        let s = self.state.space(space);
        let side = matches!(self.screen, Screen::Thread(id)
            if matches!(self.views.get(&id), Some(View::Structured(_))));
        crate::dock::Home {
            computer: s
                .and_then(|s| s.machine.as_deref())
                .map(|m| self.machines.name(m)),
            project: s.map(|s| (s.name.clone(), self.look_of(s))),
            side,
        }
    }

    pub(crate) fn machine_of(&self, space: u64) -> Option<String> {
        self.state.space(space).and_then(|s| s.machine.clone())
    }

    /// Tells the dock what to follow, when that changed.
    fn sync_dock(&mut self, space: u64, cx: &mut Context<Self>) {
        self.sync_sides(cx);
        self.sync_delegates(cx);
        self.sync_automations(cx);
        let folder = self.dock_folder(space);
        let machine = self.machine_of(space);
        let viewing = self.work.viewing.as_ref().and_then(|v| match &v.pane {
            Pane::File { path, .. } => Some(path.clone()),
            _ => None,
        });
        let home = self.dock_home(space);
        self.work.dock.update(cx, |d, cx| d.set_home(home, cx));
        let on_screen = match self.screen {
            Screen::Thread(id) => self.state.thread(id),
            _ => None,
        };
        let pr = on_screen.and_then(|(_, t)| self.pr_of(t)).cloned();
        let linked = on_screen.is_some_and(|(_, t)| t.pr.is_some());
        let here = on_screen
            .filter(|(s, _)| s.machine.is_none())
            .map(|(_, t)| t.clone());
        let known = here.is_none_or(|t| self.prs_known(&t));
        self.work
            .dock
            .update(cx, |d, cx| d.set_pr(pr, linked, known, cx));
        let tabs = (self.state.dock.tabs.clone(), self.state.dock.tab);
        let want = (folder, machine, self.state.dock.open, tabs, viewing);
        if self.work.dock_sync.as_ref() == Some(&want) {
            return;
        }
        self.work.dock_sync = Some(want.clone());
        let (folder, machine, open, tabs, viewing) = want;
        self.work
            .dock
            .update(cx, |d, cx| d.sync(folder, machine, open, tabs, viewing, cx));
    }

    /// Answers to folder requests, for the dock, the viewer and the Open button.
    /// What a paired computer answered about its folders, for the dock, the viewer or the folder
    /// picker that asked.
    pub(crate) fn peer_folder(&mut self, peer: String, e: FolderEvent, cx: &mut Context<Self>) {
        let peer = Some(peer.as_str());
        if let FolderEvent::OpenFailed { message } = &e {
            self.notify(message.clone(), cx);
        }
        if matches!(
            e,
            FolderEvent::File { .. }
                | FolderEvent::Saved { .. }
                | FolderEvent::Diff { .. }
                | FolderEvent::Changes { .. }
                | FolderEvent::Git { .. }
        ) && let Some(v) = &self.work.viewer
            && v.read(cx).machine() == peer
        {
            v.update(cx, |v, cx| v.event(&e, cx));
        }
        if let (FolderEvent::Dir { path, entries }, Some(picker)) = (&e, &self.folder_picker)
            && picker.read(cx).machine() == peer
        {
            picker.update(cx, |p, cx| p.listed(path, entries, cx));
        }
        if matches!(
            e,
            FolderEvent::Dir { .. }
                | FolderEvent::Git { .. }
                | FolderEvent::GitDone { .. }
                | FolderEvent::Found { .. }
        ) && self.work.dock.read(cx).machine() == peer
        {
            self.work.dock.update(cx, |d, cx| d.event(&e, cx));
        }
        cx.notify();
    }

    pub(crate) fn folder_event(&mut self, e: FolderEvent, cx: &mut Context<Self>) {
        if let (FolderEvent::Dir { path, entries }, Some(picker)) = (&e, &self.folder_picker)
            && picker.read(cx).machine().is_none()
        {
            picker.update(cx, |p, cx| p.listed(path, entries, cx));
        }
        let same =
            matches!(&e, FolderEvent::Git { cwd, status } if self.git.get(cwd) == Some(status));
        if let FolderEvent::Git { cwd, status } = &e {
            self.git.insert(cwd.clone(), status.clone());
        }
        if let FolderEvent::Branches { cwd, branches } = &e {
            self.composer
                .update(cx, |c, cx| c.set_branches(cwd, branches.clone(), cx));
        }
        if let FolderEvent::WorktreeAdded {
            request,
            result,
            setup_failed,
        } = &e
        {
            self.composer
                .update(cx, |c, cx| c.worktree_added(*request, result.clone(), cx));
            self.scheduled_worktree(*request, result, cx);
            if let Some(why) = setup_failed {
                self.notify(why.clone(), cx);
            }
        }
        if let FolderEvent::WorktreeDone {
            path,
            action,
            result,
        } = &e
        {
            self.worktree_done(path, *action, result, cx);
        }
        if let FolderEvent::Happened { cwd, when, items } = &e {
            self.happened(cwd, when, items, cx);
        }
        if let FolderEvent::PullRequests { cwd, prs } = &e {
            crate::suggest::set_prs(cwd.clone(), prs, cx);
            self.prs_arrived(cwd.clone(), prs.clone(), cx);
        }
        if let FolderEvent::Issues {
            cwd,
            closed: false,
            result: Ok(issues),
        } = &e
        {
            crate::suggest::set_issues(cwd.clone(), issues, cx);
        }
        if let FolderEvent::BranchRenamed { path, from, to } = &e {
            self.branch_renamed(path, from, to, cx);
        }
        if let FolderEvent::Files { cwd, files } = &e {
            crate::suggest::set_files(cwd.clone(), files.clone(), cx);
            for view in self.views.values() {
                if let crate::root::View::Structured(v) = view {
                    v.update(cx, |v, cx| v.refresh_suggest(cx));
                }
            }
            self.composer.update(cx, |c, cx| c.refresh_suggest(cx));
        }
        match &e {
            FolderEvent::Openers { openers } => {
                self.work.openers = openers.clone();
                // the saved pick may be an editor that is gone now
                if !openers.contains(&self.state.open_with)
                    && let Some(first) = openers.first()
                {
                    self.state.open_with = *first;
                }
            }
            FolderEvent::OpenFailed { message } => self.notify(message.clone(), cx),
            FolderEvent::File { .. }
            | FolderEvent::Saved { .. }
            | FolderEvent::Diff { .. }
            | FolderEvent::Changes { .. }
            | FolderEvent::Git { .. } => {
                if let Some(v) = &self.work.viewer
                    && v.read(cx).machine().is_none()
                {
                    v.update(cx, |v, cx| v.event(&e, cx));
                }
            }
            _ => {}
        }
        if matches!(
            e,
            FolderEvent::Dir { .. }
                | FolderEvent::Git { .. }
                | FolderEvent::GitDone { .. }
                | FolderEvent::PrDefaults { .. }
                | FolderEvent::PrDetail { .. }
                | FolderEvent::PrDone { .. }
                | FolderEvent::Issues { .. }
                | FolderEvent::Issue { .. }
                | FolderEvent::IssueDone { .. }
                | FolderEvent::Found { .. }
        ) && self.work.dock.read(cx).machine().is_none()
        {
            self.work.dock.update(cx, |d, cx| d.event(&e, cx));
        }
        // the row and the dock show the change now, not at the next poll
        if matches!(e, FolderEvent::PrDone { .. }) {
            self.poll_prs();
        }
        if !same {
            cx.notify();
        }
    }

    /// A line in the bar that fades after a few seconds.
    pub(crate) fn notify(&mut self, message: String, cx: &mut Context<Self>) {
        self.notice(message, false, cx);
    }

    /// [`Root::notify`] for news that isn't a failure.
    pub(crate) fn tell(&mut self, message: String, cx: &mut Context<Self>) {
        self.notice(message, true, cx);
    }

    fn notice(&mut self, message: String, calm: bool, cx: &mut Context<Self>) {
        self.work.notice = Some(message.into());
        self.work.calm = calm;
        self.work.notice_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(5)).await;
            let _ = this.update(cx, |r, cx| {
                r.work.notice = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Opens the space's folder with `opener`.
    pub(crate) fn open_in(&mut self, opener: Opener, folder: &Path, cx: &mut Context<Self>) {
        self.client.send(Command::Folder(FolderCommand::OpenIn {
            opener,
            path: folder.to_path_buf(),
        }));
        self.work.popup = None;
        cx.notify();
    }

    pub(crate) fn pick_opener(&mut self, opener: Opener, cx: &mut Context<Self>) {
        self.state.open_with = opener;
        self.work.popup = None;
        self.save();
        cx.notify();
    }
}
