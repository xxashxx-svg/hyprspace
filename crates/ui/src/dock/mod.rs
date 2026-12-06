// The right dock (Ctrl+Shift+G), after T3 Code's and zeron's right panel: a home page that opens
// tabs, the folder of the thread on screen as a lazy file tree, its git working tree with a commit
// box, its automations, and the thread's side chats. It follows whatever the root tells it to,
// polls git every few seconds while it is out, and hands files and diffs back to the root to show
// in the viewer card.

mod automations;
mod files;
mod git;
mod home;
mod issues;
pub(crate) mod kinds;
mod pull;
mod search;
mod tabs;

use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    AnyElement, AnyView, App, Context, EventEmitter, FocusHandle, IntoElement, Render,
    SharedString, Task, Window, div, prelude::*,
};
use hyprspace_proto::state::DockTab;
use hyprspace_proto::{Client, Command, FolderCommand, FolderEvent, Pane};

use crate::colors;
use crate::zoom::px;
use files::Tree;
use git::GitTab;
pub use home::Home;
use issues::IssuesTab;
use pull::Pull;
pub(crate) use pull::review_words;
use search::SearchTab;

pub enum DockEvent {
    /// A file or a diff for the viewer.
    Open(Pane),
    /// A file in the tree was right-clicked at a point.
    FileMenu(gpui::Point<gpui::Pixels>, PathBuf),
    Tabs(Vec<DockTab>, Option<DockTab>),
    Hide,
    SideChat,
    /// A side chat's tab picked, or `None` for Files or Git.
    Side(Option<u64>),
    BringBack(u64),
    DeleteSide(u64),
    RunAutomation(u64),
    PauseAutomation(u64, bool),
    DeleteAutomation(u64),
    EditAutomation(u64),
    /// Open a thread: the one an automation just sent to.
    GoTo(u64),
    /// Link the thread on screen to a pull request by its number, or drop the link.
    LinkPr(Option<u64>),
    /// Start a new thread about an issue.
    IssueThread(hyprspace_proto::git::Issue),
}

pub use automations::Automation;
pub use issues::prompt as issue_prompt;

/// A side chat of the thread on screen, drawn by its own view.
#[derive(Clone)]
pub struct Side {
    pub id: u64,
    pub title: SharedString,
    pub view: AnyView,
}

pub struct Dock {
    client: Client,
    machine: Option<String>,
    folder: Option<PathBuf>,
    open: bool,
    tab: Option<DockTab>,
    tabs: Vec<DockTab>,
    home: Home,
    focus: FocusHandle,
    tree: Tree,
    git: GitTab,
    pull: Pull,
    issues: IssuesTab,
    search: SearchTab,
    sides: Vec<Side>,
    side: Option<u64>,
    /// The thread the side chats belong to isn't working, so one can be brought back.
    idle: bool,
    automations: Vec<Automation>,
    /// A thread is on screen, so the Automations tab has something to belong to.
    on_thread: bool,
    _poll: Task<()>,
}

impl EventEmitter<DockEvent> for Dock {}

/// How often git is asked again while the dock is out, behind the engine's watcher.
const POLL: Duration = Duration::from_secs(30);

impl Dock {
    pub fn new(client: Client, cx: &mut Context<Self>) -> Self {
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                if this.update(cx, |d, _| d.refresh_git()).is_err() {
                    break;
                }
            }
        });
        Self {
            client: client.clone(),
            machine: None,
            folder: None,
            open: false,
            tab: None,
            tabs: Vec::new(),
            home: Home::default(),
            focus: cx.focus_handle(),
            tree: Tree::default(),
            git: GitTab::new(cx),
            pull: Pull::new(cx),
            issues: IssuesTab::new(cx),
            search: SearchTab::new(cx),
            sides: Vec::new(),
            side: None,
            idle: false,
            automations: Vec::new(),
            on_thread: false,
            _poll: poll,
        }
    }

    /// What to show: the folder to follow, whether the dock is out, its tab, and the file the
    /// viewer has open (its row is marked).
    pub fn sync(
        &mut self,
        folder: Option<PathBuf>,
        machine: Option<String>,
        open: bool,
        (tabs, tab): (Vec<DockTab>, Option<DockTab>),
        viewing: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let moved = folder != self.folder || machine != self.machine;
        if machine != self.machine {
            self.client = self.client.via(machine.clone());
            self.machine = machine;
        }
        let opened = open && !self.open;
        self.folder = folder;
        self.open = open;
        self.tabs = tabs;
        self.tab = tab;
        self.tree.viewing = viewing;
        if moved {
            self.tree.reset();
            self.git.reset(cx);
            self.pull.reset();
            self.issues.reset();
            self.search_now(cx);
        }
        if open && (moved || opened) {
            if let Some(f) = self.folder.clone() {
                self.tree.load(&self.client, f);
            }
            self.refresh_git();
        }
        self.ask_detail();
        self.want_issues();
        cx.notify();
    }

    /// The side chats of the thread on screen, the one picked, and whether that thread is idle.
    pub fn set_sides(
        &mut self,
        sides: Vec<Side>,
        side: Option<u64>,
        idle: bool,
        cx: &mut Context<Self>,
    ) {
        self.sides = sides;
        self.side = side;
        self.idle = idle;
        cx.notify();
    }

    pub fn set_home(&mut self, home: Home, cx: &mut Context<Self>) {
        if self.home != home {
            self.home = home;
            cx.notify();
        }
    }

    pub fn machine(&self) -> Option<&str> {
        self.machine.as_deref()
    }

    fn refresh_git(&self) {
        if self.open
            && let Some(cwd) = &self.folder
        {
            self.client.send(Command::Folder(FolderCommand::GitStatus {
                cwd: cwd.clone(),
            }));
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.tree.reload(&self.client);
        self.refresh_git();
        cx.notify();
    }

    pub fn event(&mut self, e: &FolderEvent, cx: &mut Context<Self>) {
        match e {
            FolderEvent::Dir { path, entries } => self.tree.listed(path, entries),
            FolderEvent::Git { status, .. } if self.git.status.as_ref() == Some(status) => return,
            FolderEvent::Git { cwd, status } if Some(cwd) == self.folder.as_ref() => {
                self.tree.decorate(status);
                self.git.status(status.clone());
            }
            FolderEvent::GitDone { cwd, result } if Some(cwd) == self.folder.as_ref() => {
                self.git.done(result.clone(), cx);
            }
            FolderEvent::PrDefaults { cwd, result } if Some(cwd) == self.folder.as_ref() => {
                self.pr_defaults(result, cx);
            }
            FolderEvent::PrDetail {
                cwd,
                number,
                detail,
            } if Some(cwd) == self.folder.as_ref() => self.pr_detail(*number, detail),
            FolderEvent::PrDone { cwd, result } if Some(cwd) == self.folder.as_ref() => {
                self.pr_done(result, cx);
            }
            FolderEvent::Issues {
                cwd,
                closed,
                result,
            } if Some(cwd) == self.folder.as_ref() => self.issues_listed(*closed, result),
            FolderEvent::Issue {
                cwd,
                number,
                result,
            } if Some(cwd) == self.folder.as_ref() => self.issue_read(*number, result),
            FolderEvent::IssueDone { cwd, result } if Some(cwd) == self.folder.as_ref() => {
                self.issue_done(result, cx);
            }
            FolderEvent::Found {
                cwd,
                id,
                hits,
                more,
            } if Some(cwd) == self.folder.as_ref() => self.search_found(*id, hits, *more),
            _ => return,
        }
        cx.notify();
    }

    fn front(&self) -> Option<DockTab> {
        self.tab.filter(|t| self.tabs.contains(t))
    }

    fn set_tab(&mut self, tab: Option<DockTab>, cx: &mut Context<Self>) {
        if let Some(t) = tab
            && !self.tabs.contains(&t)
        {
            self.tabs.push(t);
        }
        self.tab = tab;
        if self.side.take().is_some() {
            cx.emit(DockEvent::Side(None));
        }
        cx.emit(DockEvent::Tabs(self.tabs.clone(), self.tab));
        self.want_issues();
        cx.notify();
    }

    fn close_tab(&mut self, tab: DockTab, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.tabs.iter().position(|&t| t == tab) else {
            return;
        };
        self.tabs.remove(at);
        if self.tab == Some(tab) {
            self.tab = self
                .tabs
                .get(at)
                .or_else(|| self.tabs.get(at.wrapping_sub(1)))
                .copied();
        }
        self.focus_home(window, cx);
        cx.emit(DockEvent::Tabs(self.tabs.clone(), self.tab));
        cx.notify();
    }

    /// The home page takes keys only while it holds focus.
    pub fn focus_home(&self, window: &mut Window, cx: &mut App) {
        if self.front().is_none() && self.side.is_none() {
            window.focus(&self.focus, cx);
        }
    }

    fn shown_side(&self) -> Option<&Side> {
        let id = self.side?;
        self.sides.iter().find(|s| s.id == id)
    }
}

/// The dim note a tab shows when it has nothing to list.
fn loading(text: &'static str) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(14.))
        .py(px(16.))
        .text_size(px(12.))
        .line_height(px(19.))
        .text_color(colors::text3())
        .child(crate::spinner::ring("dock-loading", colors::text3()))
        .child(text)
        .into_any_element()
}

fn empty(text: &'static str) -> AnyElement {
    div()
        .px(px(14.))
        .py(px(16.))
        .text_size(px(12.5))
        .line_height(px(19.))
        .text_color(colors::text3())
        .child(text)
        .into_any_element()
}

impl Render for Dock {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let side = self.shown_side().cloned();
        let body = match (&self.folder, self.front(), side) {
            (_, _, Some(side)) => div()
                .size_full()
                .child(side.view.clone())
                .into_any_element(),
            (_, None, _) => self.home(cx),
            (_, Some(DockTab::Automations), _) if self.on_thread => self.automations_tab(cx),
            (None, ..) => empty("No folder yet. Open a project, or start a thread in a folder."),
            (Some(_), Some(DockTab::Files | DockTab::Automations), _) => self.files(cx),
            (Some(_), Some(DockTab::Git), _) => self.git_tab(window, cx),
            (Some(_), Some(DockTab::Issues), _) => self.issues_tab(window, cx),
            (Some(_), Some(DockTab::Search), _) => self.search_tab(window, cx),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_color(colors::text1())
            .child(self.tabs(cx))
            .child(div().flex_1().min_h_0().flex().flex_col().child(body))
    }
}
