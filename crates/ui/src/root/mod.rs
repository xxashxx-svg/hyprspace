// The window's root: the sidebar of spaces and threads on the left, the open thread (or the
// composer, or settings) on the right. It owns the saved state, keeps one view per opened thread
// so runs go on while another thread is on screen, and routes the engine's events to them.

mod automations;
mod custom_snooze;
mod delegate;
mod drafts;
mod frames;
mod history;
mod prs;
mod quit;
mod refs;
mod render;
pub(crate) use render::glyph;
mod scheduled;
mod settle;
mod side;
mod switch;
mod threads;
pub mod titlebar;
mod titles;
mod worktree;

pub(crate) use scheduled::{Fired, next as next_run};
pub(crate) use side::SideSync;
pub(crate) use threads::{folder_name, same_folder, scratch_root};

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use futures::StreamExt;
use gpui::{AppContext, Context, Entity, Pixels, Point, SharedString, Subscription, Task, Window};
use hyprspace_proto::agents::AgentInfo;
use hyprspace_proto::{
    AppState, Client, Command, Draft, Event, Events, SessionId, Thread, ThreadKind,
};

use crate::composer::{Composer, ComposerEvent};
use crate::input::{InputEvent, TextInput};
use crate::terminal::TerminalView;
use crate::transcript::{Status, TranscriptView};

const BATCH: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Thread(u64),
    /// The composer for a space, or for no space at all on a first run.
    Compose(Option<u64>),
    Settings,
}

pub enum View {
    Structured(Entity<TranscriptView>),
    Terminal(Entity<TerminalView>),
}

/// A new thread, as the composer asked for it.
pub struct Start {
    pub launch: hyprspace_proto::Launch,
    pub prompt: Option<hyprspace_proto::Prompt>,
    pub title: String,
    /// Run the agent in a terminal session instead of a structured one.
    pub terminal: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rename {
    Thread(u64),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    NewThread(u64),
    NewTerminal(u64),
    Rename(Rename),
    /// Settles a thread, or brings it back.
    Settle(u64, bool),
    Pin(u64, bool),
    /// Snoozes a thread until a time, in ms since the epoch.
    SnoozeUntil(u64, u64),
    /// Snoozes a thread until its agent finishes its turn.
    SnoozeDone(u64),
    SnoozeForever(u64),
    SnoozeCustom(u64),
    MarkUnread(u64),
    SettlePicked,
    SnoozePicked(hyprspace_proto::Snooze),
    UnreadPicked,
    DeletePicked,
    Wake(u64),
    RemoveThread(u64),
    /// Opens the space's folder in an editor or the file manager.
    OpenIn(hyprspace_proto::Opener, u64),
    CopyTitle(u64),
    CopyPath(u64),
    CopyConversation(u64),
    Switch(u64),
    Worktree(u64, hyprspace_proto::git::WorktreeAction),
    /// Opens the thread with the dock on its branch's pull request.
    PullRequest(u64),
    /// Opens the space's icon picker where the menu was.
    ProjectIcon(u64),
    RegenerateTitle(u64),
    EditFile(PathBuf, Option<u32>, Option<u32>),
    RevealFile(PathBuf),
    CopyFilePath(PathBuf),
}

/// One line of a right-click menu.
#[derive(Clone)]
pub enum MenuEntry {
    /// A choice: its words, a note on the right (a snooze's wake time), and what it does.
    Item {
        label: SharedString,
        hint: Option<SharedString>,
        action: Action,
    },
    /// A rule between groups.
    Divider,
    /// A row that opens more choices beside it while the pointer is on it.
    Sub {
        label: SharedString,
        icon: &'static str,
        entries: Vec<MenuEntry>,
    },
}

impl MenuEntry {
    pub fn item(label: impl Into<SharedString>, action: Action) -> Self {
        MenuEntry::Item {
            label: label.into(),
            hint: None,
            action,
        }
    }
}

/// A right-click menu's lines, top to bottom.
pub type MenuItems = Vec<MenuEntry>;

/// The sidebar's drag handle, carried while it is dragged.
pub struct SidebarDrag;

pub struct Root {
    pub(crate) client: Client,
    pub(crate) state: AppState,
    pub(crate) loaded: bool,
    pub(crate) agents: Vec<AgentInfo>,
    naming: HashMap<u64, String>,
    typing: HashMap<u64, std::time::Instant>,
    title_tick: bool,
    closing: bool,
    /// The engine was asked to keep the computer awake.
    awake: bool,
    /// What this computer runs short of, for the warning in the sidebar's foot.
    pub(crate) strain: hyprspace_proto::resources::Strain,
    close_ok: bool,
    listed: u64,
    pub(crate) views: HashMap<u64, View>,
    pub(crate) sessions: HashMap<SessionId, u64>,
    pub(crate) delegations: HashMap<u64, u64>,
    pub(crate) next_session: u64,
    pub(crate) status: HashMap<u64, Status>,
    /// Threads that finished while off screen, until they are opened.
    pub(crate) unseen: HashSet<u64>,
    pub(crate) screen: Screen,
    pub(crate) composer: Entity<Composer>,
    composing: Option<u64>,
    unlisted: Option<u64>,
    /// A thread being renamed: its box, and what ends the rename (Enter or Esc, and focus
    /// leaving the box).
    pub(crate) rename: Option<(Rename, Entity<TextInput>, [Subscription; 2])>,
    /// The rename was started from the title bar, so its box is drawn there, not on the row.
    pub(crate) rename_here: bool,
    /// The thread menu waiting out a possible second click on the title, which renames.
    pub(crate) title_click: Option<gpui::Task<()>>,
    pub(crate) menu: Option<(Point<Pixels>, MenuItems)>,
    /// The menu's line whose choices are open beside it.
    pub(crate) menu_sub: Option<usize>,
    pub(crate) delete_armed: bool,
    /// A thread whose row the sidebar should scroll into view: one just opened or made, which
    /// may sit above a list scrolled down.
    pub(crate) reveal: Option<u64>,
    /// A settled or snoozed thread opened from its shelf, on screen while it stays there. A
    /// message sent to it brings it back to the list.
    pub(crate) peek: Option<u64>,
    /// An image shown over the whole window, from a Ctrl+click on it in a terminal.
    pub(crate) lightbox: Option<(gpui::AnyView, Subscription)>,
    /// While a row is dragged over the list: the row under the pointer, and whether the dragged
    /// one would land below it (the pointer on its lower half) rather than above.
    pub(crate) drop_at: Option<(u64, bool)>,
    pub(crate) dragging: Option<u64>,
    pub(crate) drop_settled: bool,
    pub(crate) drop_pin_zone: bool,
    pub(crate) settled_shown: usize,
    pub(crate) filter: HashSet<u64>,
    pub(crate) selection: HashSet<u64>,
    pub(crate) anchor: Option<u64>,
    pub(crate) sweep: Option<crate::sidebar::Sweep>,
    pub(crate) cursor: Option<u64>,
    pub(crate) list_focus: gpui::FocusHandle,
    pub(crate) list_focused: bool,
    pub(crate) filter_menu: Option<Point<Pixels>>,
    /// A parent's delegated threads shown or hidden under it by hand, over the default of
    /// showing them while one works.
    pub(crate) kids_open: HashMap<u64, bool>,
    /// Threads on the Working shelf: busy, or since when they stopped, while they wait to come
    /// back.
    pub(crate) shelf: HashMap<u64, Option<Instant>>,
    /// The sidebar row under the pointer and since when, for its hover card.
    pub(crate) hover_row: Option<(u64, Instant)>,
    pub(crate) hold: crate::sidebar::Hold,
    pub(crate) _hover_timer: Option<Task<()>>,
    /// Where each thread's row was last drawn, for the card that shows beside it.
    pub(crate) row_bounds:
        std::rc::Rc<std::cell::RefCell<HashMap<u64, gpui::Bounds<gpui::Pixels>>>>,
    /// The snooze menu: where it opened, for which thread.
    pub(crate) snooze_menu: Option<(Point<Pixels>, u64)>,
    pub(crate) snooze_custom: Option<custom_snooze::CustomSnooze>,
    /// Worktree folders asked to be shelved this run, so one with changes isn't asked again.
    pub(crate) shelving: HashSet<std::path::PathBuf>,
    /// Each repo's pull requests as `gh` last listed them, and the threads seen with one open.
    pub(crate) prs: HashMap<std::path::PathBuf, Vec<hyprspace_proto::git::PullRequest>>,
    pub(crate) pr_open: HashSet<u64>,
    pub(crate) pr_asked: HashSet<PathBuf>,
    /// Scheduled runs waiting on their worktree, by the request that asked for it.
    pub(crate) scheduled_starts: HashMap<u64, (u64, Start)>,
    /// The last task run by hand from Settings, a count of such runs, and what came of it.
    pub(crate) ran: Option<(u64, usize, Fired)>,
    /// The automation just made from the composer, for its toast, and a count of them.
    pub(crate) made: Option<(u64, usize)>,
    /// The scheduled task open for editing in Settings.
    pub(crate) task_edit: Option<crate::settings::TaskEdit>,
    _made_timer: Option<gpui::Task<()>>,
    /// Worktree requests made here, numbered apart from the composer's.
    pub(crate) next_request: u64,
    /// The servers each thread's processes listen on, as of the last look.
    pub(crate) servers: HashMap<u64, Vec<hyprspace_proto::resources::Server>>,
    pub(crate) icon_picker: Option<crate::sidebar::IconPicker>,
    /// The dev build's frame readout.
    pub(crate) frames: frames::Frames,
    /// The last settle or snooze, which the toast can undo for a few seconds.
    pub(crate) undo: Option<settle::Undo>,
    _undo_timer: Option<Task<()>>,
    pub(crate) notices: crate::notify::Notices,
    /// Where Settings' Back button returns to.
    pub(crate) back: Screen,
    pub(crate) past: Vec<Screen>,
    pub(crate) ahead: Vec<Screen>,
    traveling: bool,
    pub(crate) settings: crate::settings::Settings,
    /// A folder named on the command line, opened once the state has loaded.
    pub(crate) open_arg: Option<PathBuf>,
    /// The main area, the dock and the viewer (`crate::workbench`).
    pub(crate) work: crate::workbench::Work,
    /// Plan limits for the ring and Settings' Usage (`crate::usage`).
    pub(crate) limits: Entity<crate::usage::Limits>,
    /// Settings' Skills view (`crate::skills`).
    pub(crate) skills: Entity<crate::skills::Skills>,
    /// Settings' MCP servers view (`crate::mcp`).
    pub(crate) mcp: Entity<crate::mcp::Mcp>,
    /// The command palette while it is open (`crate::palette`).
    pub(crate) palette: Option<Entity<crate::palette::Palette>>,
    pub(crate) finding: u64,
    pub(crate) background_busy: bool,
    pub(crate) background_error: Option<String>,
    pub(crate) sidebar_art_error: Option<String>,
    /// Where a drag on the background preview started, and the picture's focus then.
    pub(crate) background_drag: Option<(gpui::Point<gpui::Pixels>, f32, f32)>,
    /// The in-app folder browser for opening a folder as a space (`crate::folders`).
    pub(crate) folder_picker: Option<Entity<crate::folders::FolderPicker>>,
    /// The intro while it is showing (`crate::intro`).
    pub(crate) intro: Option<crate::intro::Intro>,
    /// Takes the intro away once its exit has played.
    pub(crate) _intro_exit: Option<Task<()>>,
    /// The app updating itself (`crate::update`).
    pub(crate) updater: Entity<crate::update::Updater>,
    /// A press in the title row on macOS, until the pointer moves and the window drag starts.
    pub(crate) moving: bool,
    /// The sidebar's slide (`crate::slide`), shared by its column and its part of the title row.
    pub(crate) sidebar_flips: crate::slide::Flips,
    /// The pointer was outside the window at the last draw.
    pub(crate) away: bool,
    /// What each terminal thread's agent is doing, from its hooks.
    pub(crate) activity: HashMap<u64, Activity>,
    /// When each terminal thread's current turn began, for the sidebar's running count.
    pub(crate) turns: HashMap<u64, Instant>,
    pub(crate) switching: HashMap<u64, switch::Switch>,
    /// The sidebar, drawn through a cached view of its own (`crate::sidebar::SidebarView`).
    pub(crate) sidebar_view: Entity<crate::sidebar::SidebarView>,
    /// Each local space folder's icon, once looked for (`sidebar::icon`).
    pub(crate) icons: HashMap<PathBuf, Option<PathBuf>>,
    /// The sidebar's search box, which narrows the spaces and threads to what matches.
    pub(crate) search: Entity<TextInput>,
    /// The last git status read for each folder the sidebar shows: its branch and changes.
    pub(crate) git: HashMap<PathBuf, hyprspace_proto::folder::GitStatus>,
    /// A one-second tick runs while a thread works or a subagent runs, so their counts move.
    ticking: bool,
    _ticker: Option<Task<()>>,
    _git_pump: Task<()>,
    /// When `git_poll` last read every open space, not just the one on screen.
    git_polled: Option<Instant>,
    watched: Vec<PathBuf>,
    /// The phone bridge as the UI sees it (`crate::phone`).
    pub(crate) phone: crate::phone::PhoneState,
    pub(crate) machines: crate::machines::Machines,
    _phone_pump: Task<()>,
    _resources_pump: Task<()>,
    pub(crate) _pump: Task<()>,
    pub(crate) _subs: Vec<Subscription>,
}

/// One line on what an agent does and the subagents it has running.
#[derive(Default)]
pub(crate) struct Activity {
    pub doing: Option<String>,
    pub subs: Vec<hyprspace_proto::SubAgent>,
}

impl Root {
    pub fn new(
        client: Client,
        mut engine: Events,
        open: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        client.send(Command::LoadState);
        client.send(Command::LoadAgents);
        Self::guard_close(window, cx);
        let composer = cx.new(|cx| Composer::new(client.clone(), cx));
        let mut subs = vec![
            cx.subscribe_in(&composer, window, Self::on_composer),
            cx.observe_window_appearance(window, |root, window, cx| {
                root.apply_theme(window);
                cx.notify();
            }),
            cx.observe_window_activation(window, |root, window, cx| {
                if window.is_window_active() {
                    root.updater.update(cx, |u, cx| u.focused(cx));
                    // back from signing in in the browser, so a thread's sign-in banner can clear
                    if root
                        .views
                        .values()
                        .any(|v| matches!(v, View::Structured(t) if t.read(cx).blocked()))
                    {
                        root.client.send(Command::LoadAgents);
                    }
                }
            }),
        ];
        let feeds = cx.default_global::<crate::terminal::Feeds>().clone();
        let (routed, mut events) = futures::channel::mpsc::unbounded();
        cx.background_executor()
            .spawn(async move {
                while let Some(event) = engine.next().await {
                    if let Some(event) = feeds.route(event)
                        && routed.unbounded_send(event).is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
        let pump = cx.spawn_in(window, async move |this, cx| {
            while let Some(first) = events.next().await {
                let mut batch = vec![first];
                while batch.len() < BATCH
                    && let Ok(event) = events.try_recv()
                {
                    batch.push(event);
                }
                let routed = this.update_in(cx, |root, window, cx| {
                    for event in batch {
                        root.route(event, window, cx);
                    }
                });
                if routed.is_err() {
                    break;
                }
            }
        });
        subs.push(Self::notify_hooks(window, cx));
        let work = crate::workbench::Work::new(client.clone(), window, cx);
        let search = cx.new(|cx| TextInput::new("Search", false, cx));
        let list_focus = cx.focus_handle();
        subs.push(cx.on_focus_in(&list_focus, window, |r, _, cx| {
            r.list_focused = true;
            cx.notify();
        }));
        subs.push(cx.on_focus_out(&list_focus, window, |r, _, _, cx| {
            r.list_focused = false;
            cx.notify();
        }));
        let root = cx.entity();
        let sidebar_view = cx.new(|cx| crate::sidebar::SidebarView::new(&root, cx));
        subs.push(cx.subscribe(&search, |_, input, e: &InputEvent, cx| {
            if let InputEvent::Cancel = e {
                input.update(cx, |i, cx| i.set_text("", cx));
            }
            cx.notify();
        }));
        let weak = cx.entity().downgrade();
        subs.push(cx.intercept_keystrokes(move |e, _, cx| {
            let held = e.keystroke.modifiers.secondary();
            let took = weak.update(cx, |r, cx| {
                r.spoil_hold(held, cx);
                r.rebind(&e.keystroke, cx)
            });
            if took.unwrap_or(false) {
                cx.stop_propagation();
            }
        }));
        // dictation tools can leave the modifier down after they paste and hand focus back
        subs.push(cx.observe_window_activation(window, |r, window, cx| {
            let held = !window.is_window_active() || window.modifiers().secondary();
            r.spoil_hold(held, cx);
        }));
        // the sidebar's branches and change counts, kept fresh while the app runs
        subs.push(cx.observe_window_activation(window, |r, window, _| {
            if window.is_window_active() {
                r.git_poll(Duration::from_secs(600));
            }
        }));
        let git_pump = cx.spawn(async move |this, cx| {
            let mut ticks = 0u32;
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(15))
                    .await;
                ticks += 1;
                let alive = this.update(cx, |r, cx| {
                    // the engine watches each folder; this only catches what a watcher misses
                    if ticks.is_multiple_of(4) {
                        r.git_poll(Duration::from_secs(600));
                    }
                    r.tidy_threads(cx);
                    r.client.send(Command::Servers);
                    if ticks % 20 == 1 {
                        r.poll_prs();
                        r.poll_watches();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        // a connected phone's thread list keeps up with the sidebar
        let phone_pump = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(400))
                    .await;
                if this.update(cx, |r, cx| r.phone_publish(cx)).is_err() {
                    break;
                }
            }
        });
        let resources_pump = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
                if this.update(cx, |r, _| r.watch_resources()).is_err() {
                    break;
                }
            }
        });
        let limits = cx.new(|cx| crate::usage::Limits::new(client.clone(), cx));
        let skills = cx.new(|_| crate::skills::Skills::new(client.clone()));
        let mcp = cx.new(|cx| crate::mcp::Mcp::new(client.clone(), cx));
        let updater = cx.new(|cx| crate::update::Updater::new(client.clone(), cx));
        Self {
            client,
            state: AppState::default(),
            loaded: false,
            agents: Vec::new(),
            naming: HashMap::new(),
            typing: HashMap::new(),
            title_tick: false,
            closing: false,
            awake: false,
            strain: Default::default(),
            close_ok: false,
            listed: 0,
            views: HashMap::new(),
            sessions: HashMap::new(),
            delegations: HashMap::new(),
            next_session: 1,
            status: HashMap::new(),
            unseen: HashSet::new(),
            screen: Screen::Compose(None),
            composer,
            composing: None,
            unlisted: None,
            rename: None,
            rename_here: false,
            title_click: None,
            menu: None,
            menu_sub: None,
            delete_armed: false,
            reveal: None,
            peek: None,
            lightbox: None,
            drop_at: None,
            dragging: None,
            drop_settled: false,
            drop_pin_zone: false,
            settled_shown: crate::sidebar::SETTLED_PAGE,
            filter: HashSet::new(),
            selection: HashSet::new(),
            anchor: None,
            sweep: None,
            cursor: None,
            list_focus,
            list_focused: false,
            filter_menu: None,
            kids_open: HashMap::new(),
            shelf: HashMap::new(),
            hover_row: None,
            hold: Default::default(),
            _hover_timer: None,
            row_bounds: Default::default(),
            snooze_menu: None,
            snooze_custom: None,
            shelving: HashSet::new(),
            servers: HashMap::new(),
            prs: HashMap::new(),
            pr_open: HashSet::new(),
            pr_asked: HashSet::new(),
            scheduled_starts: HashMap::new(),
            ran: None,
            made: None,
            task_edit: None,
            _made_timer: None,
            next_request: 1 << 40,
            icon_picker: None,
            frames: Default::default(),
            undo: None,
            _undo_timer: None,
            notices: crate::notify::Notices::new(window),
            back: Screen::Compose(None),
            past: Vec::new(),
            ahead: Vec::new(),
            traveling: false,
            settings: crate::settings::Settings::new(cx),
            open_arg: open,
            work,
            limits,
            skills,
            mcp,
            palette: None,
            finding: 0,
            background_busy: false,
            background_error: None,
            sidebar_art_error: None,
            background_drag: None,
            folder_picker: None,
            intro: None,
            _intro_exit: None,
            updater,
            moving: false,
            sidebar_flips: Default::default(),
            away: false,
            activity: HashMap::new(),
            turns: HashMap::new(),
            switching: HashMap::new(),
            search,
            sidebar_view,
            icons: HashMap::new(),
            git: HashMap::new(),
            ticking: false,
            _ticker: None,
            _git_pump: git_pump,
            git_polled: None,
            watched: Vec::new(),
            phone: Default::default(),
            machines: Default::default(),
            _phone_pump: phone_pump,
            _resources_pump: resources_pump,
            _pump: pump,
            _subs: subs,
        }
    }

    fn route(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::State { state } => self.loaded(*state, window, cx),
            Event::AgentCommands { agent, info } => {
                crate::suggest::set_info(agent, PathBuf::new(), info.clone(), cx);
                if self.state.command_info.get(agent.cli()) != Some(&info) {
                    self.state
                        .command_info
                        .insert(agent.cli().to_string(), info);
                    self.save();
                }
            }
            Event::Agents { agents } => {
                for view in self.views.values() {
                    if let View::Structured(v) = view {
                        let agent = v.read(cx).agent();
                        if let Some(info) = agents.iter().find(|a| a.agent == agent) {
                            let catalog = info.catalog.clone();
                            let status = info.status.clone();
                            v.update(cx, |v, cx| v.set_catalog(catalog, status, cx));
                        }
                    }
                }
                self.composer
                    .update(cx, |c, cx| c.set_agents(agents.clone(), cx));
                self.agents = agents;
            }
            Event::Resumable {
                agent,
                cwd,
                sessions,
            } => self
                .composer
                .update(cx, |c, cx| c.resumable(agent, cwd, sessions, cx)),
            Event::CloneProgress { request, line } => {
                if let Some(p) = &self.folder_picker {
                    p.update(cx, |p, cx| p.clone_progress(request, line.clone(), cx));
                }
                self.composer
                    .update(cx, |c, cx| c.clone_progress(request, line, cx))
            }
            Event::Cloned { request, result } => {
                if let Some(p) = &self.folder_picker {
                    p.update(cx, |p, cx| p.cloned(request, result.clone(), cx));
                }
                self.composer
                    .update(cx, |c, cx| c.cloned(request, result, cx))
            }
            Event::Run { id, event } => {
                if let Some(View::Structured(v)) = self.view_of(id) {
                    v.update(cx, |v, cx| v.apply(event, cx));
                    if let Some(&thread) = self.sessions.get(&id) {
                        self.shelf_look(thread, cx);
                    }
                    self.tick(cx);
                }
            }
            Event::ThreadExported { thread, path } => match (path, self.views.get(&thread)) {
                (Some(path), Some(View::Structured(v))) => {
                    v.update(cx, |v, cx| v.attach_files(vec![path], cx))
                }
                _ => self.notify("Couldn't read that thread.".into(), cx),
            },
            Event::Title { thread, title } => {
                self.named(thread, title, cx);
                cx.notify();
            }
            Event::Journal { id, entries } => {
                if let Some(View::Structured(v)) = self.view_of(id) {
                    v.update(cx, |v, cx| v.replay(entries, cx));
                }
            }
            Event::Found { request, hits } => self.found(request, &hits, cx),
            Event::Recorded { id, entries } => {
                if let Some(View::Structured(v)) = self.view_of(id) {
                    v.update(cx, |v, cx| v.recorded(entries, cx));
                }
            }
            Event::Peer(e) => self.peer_event(e, window, cx),
            Event::Failed { id, .. }
                if self
                    .sessions
                    .get(&id)
                    .is_some_and(|t| self.switching.contains_key(t)) =>
            {
                if let Some(&thread) = self.sessions.get(&id) {
                    self.switch_back(thread, cx);
                }
            }
            Event::Failed { id, message } => match self.view_of(id) {
                Some(View::Structured(v)) => v.update(cx, |v, cx| v.fail(message, cx)),
                Some(View::Terminal(v)) => v.update(cx, |v, cx| v.fail(message, cx)),
                None => {
                    if let Some(v) = self.drawer_terminal(id) {
                        v.update(cx, |v, cx| v.fail(message, cx));
                    }
                }
            },
            Event::TerminalOutput { id, bytes } => {
                if let Some(v) = self.terminal_of(id) {
                    v.update(cx, |v, cx| v.output(&bytes, cx));
                }
            }
            Event::TerminalExit { id, code } => {
                if self.drawer_terminal(id).is_some() {
                    self.drawer_exited(id, cx);
                    return;
                }
                if let Some(View::Terminal(v)) = self.view_of(id) {
                    v.update(cx, |v, cx| v.exit(code, cx));
                }
                if let Some(&thread) = self.sessions.get(&id) {
                    self.status.remove(&thread);
                    self.activity.remove(&thread);
                    self.turns.remove(&thread);
                    self.session_ended(thread);
                    cx.notify();
                }
            }
            Event::ImageFound { id, n, path } => {
                if let Some(v) = self.terminal_of(id) {
                    v.update(cx, |v, cx| v.image_found(n, path, cx));
                }
            }
            Event::TerminalConversation { id, resume } => {
                let Some(&thread) = self.sessions.get(&id) else {
                    return;
                };
                self.switch_seen(thread, cx);
                if let Some(Thread {
                    kind: ThreadKind::Terminal { run: Some(run), .. },
                    ..
                }) = self.state.thread_mut(thread)
                {
                    run.resume = Some(resume);
                    self.save();
                }
            }
            Event::TerminalAgent { id, agent, model } => {
                if let Some(&thread) = self.sessions.get(&id) {
                    match agent {
                        Some(hyprspace_proto::Agent::Codex) => self.switch_seen(thread, cx),
                        None => self.switch_quit(thread, cx),
                        _ => {}
                    }
                    if self.sessions.contains_key(&id) {
                        self.terminal_agent(thread, agent, model);
                    }
                    cx.notify();
                }
            }
            Event::Secret {
                parent,
                label,
                reason,
                reply,
            } => {
                if let Some(View::Structured(v)) = self.view_of(parent) {
                    v.update(cx, |v, cx| {
                        v.request_secret(label, reason, reply, window, cx)
                    });
                }
            }
            Event::Delegate {
                request,
                parent,
                ask,
            } => self.delegate(request, parent, ask, cx),
            Event::Schedule {
                request,
                parent,
                ask,
            } => self.schedule_ask(request, parent, ask, cx),
            Event::Folder(e) => self.folder_event(e, cx),
            Event::Background(result) => self.background_arrived(result, window, cx),
            Event::SidebarArt(result) => self.sidebar_art_arrived(result, cx),
            Event::Usage(e) => self.limits.update(cx, |l, cx| l.event(e, cx)),
            Event::Resources(reading) => self.resources_arrived(reading, cx),
            Event::Strain(strain) => {
                self.strain = strain;
                cx.notify();
            }
            Event::Snapshot(Err(why)) => self.notify(why, cx),
            Event::Snapshot(Ok((path, title))) => {
                let into = match self.screen {
                    Screen::Thread(id) => match self.views.get(&id) {
                        Some(View::Structured(v)) => {
                            v.update(cx, |v, cx| v.attach_files(vec![path], cx));
                            true
                        }
                        _ => false,
                    },
                    Screen::Compose(_) => {
                        self.composer
                            .update(cx, |c, cx| c.attach_files(vec![path], cx));
                        true
                    }
                    _ => false,
                };
                let what = if title.is_empty() {
                    "the window".to_string()
                } else {
                    title
                };
                if into {
                    self.tell(format!("Attached a screenshot of {what}."), cx);
                } else {
                    self.notify(
                        "Open a structured thread or a new one to attach screenshots to.".into(),
                        cx,
                    );
                }
            }
            Event::Servers(found) => {
                let mut servers: HashMap<u64, Vec<_>> = HashMap::new();
                for (id, list) in found {
                    // a thread's own session, or a shell in its terminal drawer
                    let thread = self.sessions.get(&id).copied().or_else(|| {
                        let mut drawers = self.work.drawers.iter();
                        drawers.find(|(_, d)| d.holds(id)).map(|(t, _)| *t)
                    });
                    if let Some(thread) = thread {
                        servers.entry(thread).or_default().extend(list);
                    }
                }
                for (id, view) in &self.views {
                    if let View::Structured(v) = view {
                        let list = servers.get(id).cloned().unwrap_or_default();
                        v.update(cx, |v, cx| v.set_servers(list, cx));
                    }
                }
                if self.servers != servers {
                    self.servers = servers;
                    cx.notify();
                }
            }
            Event::Skills(e) => {
                if let hyprspace_proto::SkillEvent::List { cwd, items } = &e {
                    crate::suggest::set_skills(cwd.clone(), items.clone(), cx);
                    for view in self.views.values() {
                        if let View::Structured(v) = view {
                            v.update(cx, |v, cx| v.refresh_suggest(cx));
                        }
                    }
                    self.composer.update(cx, |c, cx| c.refresh_suggest(cx));
                }
                self.skills.update(cx, |s, cx| s.event(e, window, cx))
            }
            Event::Mcp(e) => self.mcp.update(cx, |m, cx| m.event(e, cx)),
            Event::AgentUpdate(e) => {
                let done = matches!(e, hyprspace_proto::AgentUpdateEvent::Done { .. });
                self.updater.update(cx, |u, cx| u.agent_event(e, cx));
                // the version Settings, Agents shows comes from here
                if done {
                    self.client.send(Command::LoadAgents);
                }
            }
            Event::Update(e) => {
                let quit = e == hyprspace_proto::UpdateEvent::Quit;
                self.updater.update(cx, |u, cx| u.event(e, cx));
                // the installer waits for this process to exit; quitting also ends every session
                if quit {
                    cx.quit();
                }
            }
            Event::AgentState { id, state } => {
                if let Some(&thread) = self.sessions.get(&id) {
                    let status = Status::from(state);
                    // a turn passes through working and waiting, and neither restarts its count
                    if matches!(status, Status::Working | Status::Waiting) {
                        self.turns.entry(thread).or_insert_with(Instant::now);
                    } else {
                        self.turns.remove(&thread);
                    }
                    self.set_status(thread, status, cx);
                    self.tick(cx);
                    cx.notify();
                }
            }
            Event::Phone(e) => self.phone_event(e, window, cx),
            Event::AgentActivity { id, doing, subs } => {
                if let Some(&thread) = self.sessions.get(&id) {
                    self.activity.insert(thread, Activity { doing, subs });
                    self.shelf_look(thread, cx);
                    self.tick(cx);
                    cx.notify();
                }
            }
        }
    }

    /// Asks for the git status of the folders the sidebar shows open: each open space's, and a
    /// thread's own when it runs somewhere else. Each folder costs a handful of git processes,
    /// so the space on screen is read every time and the rest once `every` has passed.
    pub(crate) fn git_poll(&mut self, every: Duration) {
        let all = self.git_polled.is_none_or(|t| t.elapsed() >= every);
        if all {
            self.git_polled = Some(Instant::now());
        }
        let watched = self.git_folders(None);
        if watched != self.watched {
            self.client
                .send(Command::Folder(hyprspace_proto::FolderCommand::Watch {
                    cwds: watched.clone(),
                }));
            self.watched = watched.clone();
        }
        let folders = if all {
            watched
        } else {
            self.git_folders(self.current_space())
        };
        for cwd in folders {
            self.client
                .send(Command::Folder(hyprspace_proto::FolderCommand::GitStatus {
                    cwd,
                }));
        }
    }

    /// The local folders the sidebar shows git for: each open space's, and a thread's own when
    /// it runs somewhere else. With `only`, that space's alone.
    fn git_folders(&self, only: Option<u64>) -> Vec<PathBuf> {
        let mut folders: Vec<PathBuf> = Vec::new();
        for s in self.state.spaces.iter().filter(|s| {
            !s.archived && !s.folded && s.machine.is_none() && only.is_none_or(|id| s.id == id)
        }) {
            folders.extend(s.cwd.clone());
            for t in s.threads.iter().filter(|t| t.active()) {
                if let hyprspace_proto::ThreadKind::Terminal { cwd, .. } = &t.kind {
                    folders.push(cwd.clone());
                }
                folders.extend(t.worktree.as_ref().map(|w| w.path.clone()));
            }
        }
        folders.sort();
        folders.dedup();
        folders
    }

    /// Whether anything in the sidebar is counting.
    fn live(&self, cx: &gpui::App) -> bool {
        self.status
            .values()
            .any(|s| matches!(s, Status::Working | Status::Waiting))
            || self.activity.values().any(|a| !a.subs.is_empty())
            || self
                .views
                .keys()
                .any(|&id| self.waiting_on(id, cx).is_some())
    }

    /// Starts the one-second tick if something counts and it isn't running. It stops itself.
    pub(crate) fn tick(&mut self, cx: &mut Context<Self>) {
        if self.ticking || !self.live(cx) {
            return;
        }
        self.ticking = true;
        self._ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let live = this
                    .update(cx, |r, cx| {
                        r.ticking = r.live(cx);
                        if r.ticking {
                            cx.notify();
                        }
                        r.ticking
                    })
                    .unwrap_or(false);
                if !live {
                    break;
                }
            }
        }));
    }

    /// The view for a session. An event for a session whose view is gone is stale, so it is
    /// dropped.
    fn view_of(&self, id: SessionId) -> Option<&View> {
        self.sessions.get(&id).and_then(|t| self.views.get(t))
    }

    fn terminal_of(&self, id: SessionId) -> Option<&Entity<TerminalView>> {
        match self.view_of(id) {
            Some(View::Terminal(v)) => Some(v),
            _ => self.drawer_terminal(id),
        }
    }

    fn loaded(&mut self, state: AppState, window: &mut Window, cx: &mut Context<Self>) {
        self.state = state;
        self.loaded = true;
        if self.state.snapshots {
            self.client.send(Command::Snapshots { on: true });
        }
        for agent in [
            hyprspace_proto::Agent::Claude,
            hyprspace_proto::Agent::Codex,
        ] {
            if let Some(names) = self.state.commands.get(agent.cli()) {
                crate::suggest::set_commands(agent, names.clone(), cx);
            }
            if let Some(info) = self.state.command_info.get(agent.cli()) {
                crate::suggest::set_info(agent, std::path::PathBuf::new(), info.clone(), cx);
            }
        }
        if self.state.settle_archived() {
            self.save();
        }
        // whatever came due while the app was shut wakes now, not at the first sweep
        let woke = self.state.wake_due(crate::time::now_ms(), true);
        if !woke.is_empty() {
            self.unseen.extend(woke);
            self.save();
        }
        self.git_poll(Duration::ZERO);
        self.phone_enable();
        self.apply_theme(window);
        let prefs = self.state.composer.clone();
        self.composer.update(cx, |c, cx| c.set_prefs(prefs, cx));
        let seen = self.state.seen_version.clone();
        let checks = self.state.agent_checks;
        self.updater.update(cx, |u, _| u.set_agent_checks(checks));
        if !self.state.keys.is_empty() {
            crate::bind(cx, &self.state.keys);
        }
        let updated = self.updater.update(cx, |u, cx| u.launched_after(&seen, cx));
        if updated {
            self.state.seen_version = crate::update::VERSION.into();
            self.save();
        }
        self.pick_up(updated, cx);
        self.first_run(window, cx);
        if let Some(path) = self.open_arg.take() {
            let space = self.add_project(path, cx);
            self.compose(Some(space), window, cx);
        } else if let Some(id) = self
            .state
            .active
            .filter(|id| self.state.thread(*id).is_some())
        {
            self.open_thread(id, window, cx);
        } else {
            let first = self.first_space();
            self.compose(first, window, cx);
        }
        self.past.clear();
        cx.notify();
    }

    fn on_composer(
        &mut self,
        _: &Entity<Composer>,
        event: &ComposerEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ComposerEvent::Start {
                space,
                launch,
                prompt,
                title,
                terminal,
                worktree,
                background,
            } => {
                let (space, show) = (*space, !*background);
                if show {
                    self.drop_draft();
                }
                let start = Start {
                    launch: launch.clone(),
                    prompt: prompt.clone(),
                    title: title.clone(),
                    terminal: *terminal,
                };
                if self.machines.space(space).is_some() {
                    self.start_remote(space, start, show, cx);
                } else if let Some(id) = self.start_thread(space, start, show, window, cx)
                    && let Some(t) = self.state.thread_mut(id)
                {
                    t.worktree = worktree.clone();
                    self.save();
                }
            }
            ComposerEvent::Park(draft) => {
                let id = self.state.take_id();
                self.state.drafts.push(Draft {
                    id,
                    created: crate::time::now_ms(),
                    ..draft.clone()
                });
                self.save();
            }
            ComposerEvent::Cloned {
                path,
                open_here,
                launch,
                prompt,
                terminal,
            } => {
                self.drop_draft();
                let here = match self.screen {
                    Screen::Compose(Some(space)) if *open_here => Some(space),
                    _ => None,
                };
                let space = here.unwrap_or_else(|| self.add_project(path.clone(), cx));
                let title = crate::composer::title_of(
                    prompt.as_ref().map(|p| p.text.as_str()).unwrap_or_default(),
                );
                if here.is_some() || prompt.is_some() {
                    let start = Start {
                        launch: launch.clone(),
                        prompt: prompt.clone(),
                        title,
                        terminal: *terminal,
                    };
                    self.start_thread(space, start, true, window, cx);
                } else {
                    self.compose(Some(space), window, cx);
                }
            }
            ComposerEvent::Prefs(prefs) => {
                self.state.composer = prefs.clone();
                if let Some(d) = self
                    .composing
                    .and_then(|id| self.state.drafts.iter_mut().find(|d| d.id == id))
                {
                    d.prefs = prefs.clone();
                }
                self.save();
            }
            ComposerEvent::Draft(draft) => self.keep_draft(draft.clone(), cx),
            ComposerEvent::AddProject(path) => {
                let space = self.add_project(path.clone(), cx);
                self.compose(Some(space), window, cx);
            }
            ComposerEvent::Machine(machine) => self.pick_machine(machine.clone(), window, cx),
            ComposerEvent::Space(space) => self.compose(Some(*space), window, cx),
            ComposerEvent::Schedule {
                space,
                name,
                prompt,
                pick,
                permission,
                worktree,
                when,
            } => {
                let task = hyprspace_proto::schedule::Scheduled {
                    id: self.state.take_id(),
                    name: name.clone(),
                    prompt: prompt.clone(),
                    space: *space,
                    pick: pick.clone(),
                    permission: *permission,
                    worktree: *worktree,
                    when: when.clone(),
                    paused: false,
                    last: crate::time::now_ms(),
                    seen: None,
                    thread: None,
                };
                self.state.scheduled.push(task);
                self.save();
                let id = self.state.scheduled.last().map(|t| t.id);
                if let Some(id) = id {
                    self.show_made(id, cx);
                }
                if when.watch() {
                    self.poll_watches();
                }
            }
            ComposerEvent::Setup { space, command } => {
                if let Some(s) = self.state.space_mut(*space) {
                    s.setup = command.clone();
                    self.save();
                }
            }
            ComposerEvent::NoProject => self.no_project(window, cx),
            ComposerEvent::OtherFolder => self.other_folder(window, cx),
            ComposerEvent::ShowMedia(path) => self.show_media(path.clone(), cx),
        }
    }

    /// Paints the window in the saved theme, on the side the scheme and the system ask for, and
    /// hands terminals the saved font.
    pub(crate) fn apply_theme(&self, window: &mut Window) {
        let a = &self.state.appearance;
        crate::colors::set(
            &a.theme,
            crate::colors::dark(a.scheme, window.appearance()),
            a.diff_colors == hyprspace_proto::state::DiffColors::BlueOrange,
            a.background.as_ref().map(|b| (b.hue, b.chroma)),
            a.glass,
        );
        crate::wallpaper::set(a.background.clone());
        window.set_background_appearance(if a.glass {
            gpui::WindowBackgroundAppearance::Blurred
        } else {
            gpui::WindowBackgroundAppearance::Opaque
        });
        crate::settings::set_terminal_font(a);
        crate::slide::set_animations(a.animations);
        crate::zoom::set(a.zoom);
        window.set_rem_size(gpui::px(16. * crate::zoom::zoom()));
        window.refresh();
    }

    /// A model's label from the agent's catalog, or the agent's name for its default.
    pub(crate) fn model_label(&self, launch: &hyprspace_proto::Launch) -> String {
        crate::models::name(
            self.catalog(launch.agent),
            launch.model.as_deref().unwrap_or_default(),
        )
    }

    pub(crate) fn catalog(
        &self,
        agent: hyprspace_proto::Agent,
    ) -> Option<&hyprspace_proto::agents::AgentCatalog> {
        self.agents
            .iter()
            .find(|a| a.agent == agent)
            .map(|a| &a.catalog)
    }

    /// The model id and effort a launch runs, with an empty pick filled from the catalog's
    /// defaults the way the engine fills it.
    pub(crate) fn runs(&self, launch: &hyprspace_proto::Launch) -> (String, String) {
        let model = launch.model.clone().unwrap_or_default();
        let effort = launch.effort.clone().unwrap_or_default();
        let Some(catalog) = self.catalog(launch.agent) else {
            return (model, effort);
        };
        let pick = crate::models::resolve(
            catalog,
            hyprspace_proto::state::Pick {
                agent: launch.agent,
                model,
                effort,
                fast: launch.fast,
            },
        );
        (pick.model, pick.effort)
    }

    pub(crate) fn save(&self) {
        if self.loaded {
            let mut state = self.state.clone();
            state.spaces.retain(|s| s.machine.is_none());
            if state.active.is_some_and(|id| id >= crate::machines::FIRST) {
                state.active = None;
            }
            self.client.send(Command::SaveState {
                state: Box::new(state),
            });
        }
    }
}
