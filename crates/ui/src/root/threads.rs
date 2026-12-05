// What the root does to spaces and threads: create, open, rename, archive, remove. Every change
// to the saved state ends in `save`.

use std::path::{Path, PathBuf};

use gpui::{
    AppContext, Context, Entity, FocusHandle, Focusable, PathPromptOptions, Pixels, Point,
    Subscription, Window,
};
use hyprspace_proto::peer::PeerCommand;
use hyprspace_proto::phone::Ask;
use hyprspace_proto::{
    Agent, Command, FolderCommand, Prompt, SessionId, Space, Thread, ThreadKind,
};

use super::{Action, MenuEntry, Rename, Root, Screen, Start, View};
use crate::composer::Target;
use crate::input::{InputEvent, TextInput};
use crate::terminal::{TerminalEvent, TerminalView};
use crate::time::now_ms;
use crate::transcript::{Status, TranscriptEvent, TranscriptView};

const RETRY_LIMIT: u64 = 30 * 60 * 1000;

/// Two paths name the same folder. Windows paths are case-blind.
pub(crate) fn same_folder(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        let s = p
            .to_string_lossy()
            .trim_end_matches(['/', '\\'])
            .to_string();
        if cfg!(windows) {
            s.to_lowercase().replace('/', "\\")
        } else {
            s
        }
    };
    norm(a) == norm(b)
}

/// A prompt as keystrokes for an agent in a terminal: one line, so no newline sends it early,
/// with attached images as paths after it (the agents read images by path).
fn typed(prompt: &Prompt) -> String {
    let text = prompt.text.split_whitespace().collect::<Vec<_>>().join(" ");
    let paths = prompt.images.iter().map(|p| {
        let p = p.display().to_string();
        if p.contains(' ') {
            format!("\"{p}\"")
        } else {
            p
        }
    });
    std::iter::once(text)
        .chain(paths)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `path` without a trailing separator, the way the folder's own tools name it. A drive's root
/// keeps its own.
fn trim_separator(path: PathBuf) -> PathBuf {
    let full = path.to_string_lossy();
    let trimmed = full.trim_end_matches(['/', '\\']);
    if trimmed.len() == full.len() || trimmed.is_empty() || trimmed.ends_with(':') {
        return path;
    }
    PathBuf::from(trimmed)
}

/// The No project space's folder. Each thread started there gets a folder of its own inside it.
pub(crate) fn scratch_root() -> PathBuf {
    hyprspace_proto::state::state_dir().join("scratch")
}

/// A new, empty folder under the scratch root: the day and a random token, since the title
/// isn't known yet and the folder can't move once a conversation starts in it.
fn scratch_folder() -> PathBuf {
    let day = chrono::Local::now().format("%Y-%m-%d");
    let dir = std::iter::repeat_with(|| {
        let token = uuid::Uuid::new_v4().simple().to_string();
        scratch_root().join(format!("{day}-{}", &token[..8]))
    })
    .find(|d| !d.exists())
    .unwrap_or_else(scratch_root);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub(crate) fn folder_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string())
}

impl Root {
    /// The space for `path`, made if the sidebar has none yet.
    pub(crate) fn add_project(&mut self, path: PathBuf, cx: &mut Context<Self>) -> u64 {
        let path = trim_separator(path);
        if let Some(s) = self.state.spaces.iter_mut().find(|s| {
            s.machine.is_none() && s.cwd.as_deref().is_some_and(|c| same_folder(c, &path))
        }) {
            s.archived = false;
            return s.id;
        }
        let id = self.state.take_id();
        self.state.spaces.push(Space {
            id,
            name: folder_name(&path),
            cwd: Some(path),
            ..Default::default()
        });
        self.save();
        cx.notify();
        id
    }

    /// The composer on the No project space, made the first time.
    pub(crate) fn no_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = scratch_root();
        let _ = std::fs::create_dir_all(&root);
        let space = self.add_project(root, cx);
        if let Some(s) = self.state.space_mut(space) {
            s.name = "No project".into();
        }
        self.save();
        self.compose(Some(space), window, cx);
    }

    /// New thread from the sidebar's top button: pick a folder in the in-app browser, then the
    /// composer for its space. It starts beside the space on screen, where projects tend to live.
    pub(crate) fn pick_thread_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.folder_picker.is_some() {
            return;
        }
        let home = std::env::home_dir().unwrap_or_default();
        let near = self
            .current_space()
            .and_then(|id| self.state.space(id))
            .or_else(|| self.state.spaces.iter().find(|s| !s.archived))
            .and_then(|s| s.cwd.as_deref())
            .and_then(|c| c.parent())
            .filter(|p| p.is_dir())
            .map(std::path::Path::to_path_buf);
        let start = near.unwrap_or_else(|| home.clone());
        let back = window.focused(cx);
        let client = self.client.clone();
        let projects = self
            .state
            .spaces
            .iter()
            .filter(|s| !s.archived && s.machine.is_none())
            .filter_map(|s| Some((s.name.clone(), s.cwd.clone()?, self.look_of(s))))
            .collect();
        let picker = cx.new(|cx| {
            let mut p = crate::folders::FolderPicker::new(client, None, start, home, back, cx);
            p.set_projects(projects);
            p
        });
        cx.subscribe_in(
            &picker,
            window,
            |r, _, e: &crate::folders::PickerEvent, window, cx| match e {
                crate::folders::PickerEvent::Open(path) => {
                    let path = path.clone();
                    r.close_folder_picker(window, cx);
                    let space = r.add_project(path, cx);
                    r.save();
                    r.compose(Some(space), window, cx);
                }
                crate::folders::PickerEvent::System => {
                    r.close_folder_picker(window, cx);
                    r.pick_folder_from_system(window, cx);
                }
                crate::folders::PickerEvent::NoProject => {
                    r.close_folder_picker(window, cx);
                    r.no_project(window, cx);
                }
                crate::folders::PickerEvent::Close => r.close_folder_picker(window, cx),
            },
        )
        .detach();
        let focus = picker.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.folder_picker = Some(picker);
        self.menu = None;
        cx.notify();
    }

    pub(crate) fn close_folder_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = self.folder_picker.take()
            && let Some(back) = p.read(cx).back.clone()
        {
            window.focus(&back, cx);
        }
        cx.notify();
    }

    /// The system's own folder dialog, from the browser's footer.
    pub(crate) fn pick_folder_from_system(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |root, window, cx| {
                let space = root.add_project(path, cx);
                root.save();
                root.compose(Some(space), window, cx);
            });
        })
        .detach();
    }

    pub(crate) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.settings.tab();
        self.open_settings_at(tab, window, cx);
    }

    /// Settings open at `tab`. Focus moves to the screen once, here, so Esc closes it; taking
    /// focus on every render instead stole it from the inputs inside Settings and the palette.
    pub(crate) fn open_settings_at(
        &mut self,
        tab: crate::settings::Tab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.screen != Screen::Settings {
            self.back = self.screen;
            self.screen = Screen::Settings;
            self.left(self.back);
            self.clear_search(cx);
        }
        self.settings.set_tab(tab);
        if tab == crate::settings::Tab::Agents {
            self.updater.read(cx).look_at_agents();
        }
        self.menu = None;
        window.focus(&self.settings.focus_handle(), cx);
        cx.notify();
    }

    /// Settings' Back: the screen it was opened from, or the first space if that one is gone.
    pub(crate) fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.back {
            Screen::Thread(id) if self.state.thread(id).is_some() => {
                self.open_thread(id, window, cx)
            }
            Screen::Compose(Some(id)) if self.state.space(id).is_some() => {
                self.compose(Some(id), window, cx)
            }
            _ => {
                let first = self.first_space();
                self.compose(first, window, cx);
            }
        }
    }

    /// The space to show when none is asked for: one of this computer's, else any.
    pub(crate) fn first_space(&self) -> Option<u64> {
        let open = self.state.spaces.iter().filter(|s| !s.archived);
        open.clone()
            .find(|s| s.machine.is_none())
            .or_else(|| open.clone().next())
            .map(|s| s.id)
    }

    pub(crate) fn local_spaces(&self) -> usize {
        self.state
            .spaces
            .iter()
            .filter(|s| s.machine.is_none())
            .count()
    }

    pub(crate) fn compose(
        &mut self,
        space: Option<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.park_elsewhere(space, cx);
        let from = self.screen;
        self.screen = Screen::Compose(space);
        self.left(from);
        self.refresh_composer(cx);
        let focus = self.composer.focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    /// Hands the composer the space on screen, and its computer's agents when that is another.
    pub(crate) fn refresh_composer(&mut self, cx: &mut Context<Self>) {
        let Screen::Compose(space) = self.screen else {
            return;
        };
        let target = space.and_then(|id| self.state.space(id)).map(|s| Target {
            space: s.id,
            name: s.name.clone(),
            cwd: s.cwd.clone(),
            setup: s.setup.clone(),
            machine: s.machine.clone(),
        });
        let host = target
            .as_ref()
            .and_then(|t| t.machine.as_deref())
            .map(|m| self.machines.agents(m).to_vec());
        let machine = target.as_ref().and_then(|t| t.machine.clone());
        let places = self
            .state
            .spaces
            .iter()
            .filter(|s| !s.archived && s.machine == machine)
            .filter(|s| {
                s.cwd
                    .as_deref()
                    .is_some_and(|c| s.machine.is_some() || !same_folder(c, &scratch_root()))
            })
            .map(|s| crate::composer::spaces::Place {
                space: s.id,
                name: s.name.clone(),
                look: self.look_of(s),
                cwd: s.cwd.clone(),
            })
            .collect();
        self.composer.update(cx, |c, cx| {
            c.set_target(target, host, cx);
            c.set_places(places, cx);
        });
    }

    /// The composer's "Open another folder": the folder browser on the computer it is on.
    pub(crate) fn other_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let space = match self.screen {
            Screen::Compose(space) => space.and_then(|s| self.state.space(s)),
            _ => None,
        };
        match space.and_then(|s| s.machine.clone().zip(s.cwd.clone())) {
            Some((peer, cwd)) => {
                let start = cwd.parent().map(Path::to_path_buf).unwrap_or(cwd);
                self.browse_at(peer, start, window, cx);
            }
            None => self.pick_thread_folder(window, cx),
        }
    }

    fn session_id(&mut self, thread: u64) -> SessionId {
        let id = SessionId(self.next_session);
        self.next_session += 1;
        self.sessions.insert(id, thread);
        id
    }

    /// Makes the view for a thread. `first` goes out as the first prompt; `history` reads the
    /// thread's journal first, for a thread from an earlier run of the app.
    pub(crate) fn make_view(
        &mut self,
        thread: &Thread,
        first: Option<Prompt>,
        history: bool,
        cx: &mut Context<Self>,
    ) {
        let id = thread.id;
        let session = self.session_id(id);
        let client = self.client.clone();
        let remote = self.machines.remote(id);
        if let Some((peer, thread)) = remote.clone() {
            client.send(Command::Peer(PeerCommand::Bind {
                id: session,
                peer,
                thread,
            }));
        }
        let history = history || remote.is_some();
        let view = match &thread.kind {
            ThreadKind::Structured { launch } => {
                let launch = launch.clone();
                let agents = match &remote {
                    Some((peer, _)) => self.machines.agents(peer),
                    None => self.agents.as_slice(),
                };
                let catalog = agents
                    .iter()
                    .find(|a| a.agent == launch.agent)
                    .map(|a| (a.catalog.clone(), a.status.clone()));
                let v = cx.new(|cx| {
                    let mut v =
                        TranscriptView::new(session, launch, thread, history, first, client, cx);
                    if remote.is_some() {
                        v.set_remote();
                    }
                    if let Some((c, status)) = catalog {
                        v.set_catalog(c, status, cx);
                    }
                    v
                });
                let sub = cx.subscribe(&v, move |root, _, e: &TranscriptEvent, cx| {
                    root.on_transcript(id, e, cx)
                });
                self._subs.push(sub);
                if let Some(status) = Some(v.read(cx).status()) {
                    self.set_status(id, status, cx);
                }
                View::Structured(v)
            }
            ThreadKind::Terminal { cwd, run } => {
                let (cwd, run) = (cwd.clone(), run.clone());
                let prompt = first.as_ref().map(typed);
                let v = cx.new(|cx| TerminalView::new(session, client, cwd, run, prompt, None, cx));
                let local = remote.is_none();
                let sub = cx.subscribe(&v, move |root, _, e: &TerminalEvent, cx| match e {
                    // an image or a video opens over the window, anything else in the viewer
                    TerminalEvent::OpenFile {
                        path, line: None, ..
                    } if local && crate::attach::previews(path) => {
                        root.show_media(path.clone(), cx)
                    }
                    TerminalEvent::OpenFile { path, line, col } => {
                        root.open_file(path.clone(), *line, *col, cx)
                    }
                    TerminalEvent::AddToChat(_) => {}
                });
                self._subs.push(sub);
                View::Terminal(v)
            }
        };
        self.views.insert(id, view);
    }

    /// The agent running in a terminal thread changed under us: started by hand, swapped for
    /// another, or quit back to the shell. The thread takes on the new agent, so its row shows
    /// that agent's mark and model and a restart brings that agent back. When the agent quits
    /// the thread keeps the last one, and whatever it was doing is over.
    pub(crate) fn terminal_agent(
        &mut self,
        thread: u64,
        agent: Option<Agent>,
        model: Option<String>,
    ) {
        let Some(agent) = agent else {
            self.status.remove(&thread);
            self.activity.remove(&thread);
            self.turns.remove(&thread);
            self.session_ended(thread);
            return;
        };
        let Some(Thread {
            kind: ThreadKind::Terminal { cwd, run },
            ..
        }) = self.state.thread_mut(thread)
        else {
            return;
        };
        match run {
            Some(r) if r.agent == agent => {
                if model.is_none() || r.model == model {
                    return;
                }
                r.model = model;
            }
            _ => {
                let mut launch = hyprspace_proto::Launch::new(agent, cwd.clone());
                launch.model = model;
                *run = Some(launch);
                self.status.remove(&thread);
                self.activity.remove(&thread);
                self.turns.remove(&thread);
            }
        }
        self.save();
    }

    pub(crate) fn set_status(&mut self, thread: u64, status: Status, cx: &mut Context<Self>) {
        if status == Status::Done && self.screen != Screen::Thread(thread) {
            self.unseen.insert(thread);
        } else {
            self.unseen.remove(&thread);
        }
        let before = self.status.insert(thread, status);
        self.sync_awake();
        self.alert(thread, before, status, cx);
        // a turn starting from rest is a message sent to it, which brings a shelved thread back
        if status == Status::Working && !matches!(before, Some(Status::Working | Status::Waiting)) {
            self.bring_back(thread);
        }
        // a real change, not the status a view reports when it is made
        if before.is_some_and(|b| b != status) || (before.is_none() && status == Status::Working) {
            self.touched(thread, status);
        }
        self.shelf_look(thread, cx);
    }

    pub(super) fn retitle(&mut self, thread: u64, name: String) {
        if !name.is_empty()
            && let Some(t) = self.state.thread_mut(thread)
            && t.title != name
        {
            t.title = name.clone();
            let placeholder = t.worktree.clone().filter(|w| w.placeholder());
            if let Some(worktree) = placeholder.filter(|_| self.machines.remote(thread).is_none()) {
                let title = name.clone();
                self.client
                    .send(Command::Folder(FolderCommand::RenameBranch {
                        worktree,
                        title,
                    }));
            }
            self.ask_host(thread, |thread| Ask::Rename {
                thread,
                title: name,
            });
            self.save();
        }
    }

    fn on_transcript(&mut self, thread: u64, e: &TranscriptEvent, cx: &mut Context<Self>) {
        match e {
            TranscriptEvent::Rename(name) => {
                self.retitle(thread, name.clone());
                return cx.notify();
            }
            TranscriptEvent::Settings(tab) => {
                self.work.settings = Some(*tab);
                return cx.notify();
            }
            TranscriptEvent::Reference(target) => return self.reference(thread, *target, cx),
            TranscriptEvent::GoTo(target) => {
                self.work.open = Some(*target);
                return cx.notify();
            }
            TranscriptEvent::BringBack => {
                self.ask_host(thread, |thread| hyprspace_proto::phone::Ask::Settle {
                    thread,
                    on: false,
                });
                self.bring_back(thread);
                return cx.notify();
            }
            _ => {}
        }
        if self.machines.remote(thread).is_some() {
            match e {
                TranscriptEvent::Status(s) => {
                    self.set_status(thread, *s, cx);
                    self.tick(cx);
                }
                TranscriptEvent::Launch(l) => {
                    let model = l.model.clone().unwrap_or_default();
                    let effort = l.effort.clone().unwrap_or_default();
                    let (permission, fast) = (l.permission, l.fast);
                    self.ask_host(thread, |thread| Ask::Model {
                        thread,
                        model,
                        effort,
                        fast,
                    });
                    self.ask_host(thread, |thread| Ask::Permission { thread, permission });
                }
                TranscriptEvent::ShowMedia(path) => self.show_media(path.clone(), cx),
                TranscriptEvent::NewThread => {
                    self.work.compose = self.state.thread(thread).map(|(s, _)| s.id);
                }
                _ => {}
            }
            cx.notify();
            return;
        }
        match e {
            TranscriptEvent::Rename(_)
            | TranscriptEvent::Settings(_)
            | TranscriptEvent::Reference(_)
            | TranscriptEvent::GoTo(_)
            | TranscriptEvent::BringBack => {}
            TranscriptEvent::NewThread => {
                self.work.compose = self.state.thread(thread).map(|(s, _)| s.id);
            }
            TranscriptEvent::Fork {
                launch,
                keep,
                text,
                images,
            } => self.fork_thread(
                thread,
                launch.clone(),
                *keep,
                text.clone(),
                images.clone(),
                cx,
            ),
            TranscriptEvent::Server(at, server) => self.open_server(*at, *server, cx),
            TranscriptEvent::Side { launch, prompt } => {
                self.open_side(thread, launch.clone(), prompt.clone(), cx)
            }
            TranscriptEvent::Handoff { launch, prompt } => {
                self.hand_off(thread, launch.clone(), prompt.clone(), cx)
            }
            TranscriptEvent::Status(s) => {
                self.set_status(thread, *s, cx);
                self.delegation_moved(thread, *s, cx);
                self.tick(cx);
            }
            TranscriptEvent::Started { thread: t, cwd } => {
                if let Some(Thread {
                    kind: ThreadKind::Structured { launch },
                    ..
                }) = self.state.thread_mut(thread)
                {
                    launch.resume = Some(t.clone());
                    launch.cwd = cwd.clone();
                    launch.rewind = None;
                }
                self.save();
            }
            TranscriptEvent::Limited(resets) => {
                let now = now_ms();
                let agent = self
                    .state
                    .thread(thread)
                    .and_then(|(_, t)| t.agent().map(|l| l.agent));
                let meter = agent.and_then(|a| {
                    self.limits
                        .read(cx)
                        .readings
                        .picture(now as i64)
                        .spent_until(a, now as i64)
                });
                let at = resets
                    .or(meter.map(|m| m as u64))
                    .filter(|at| *at > now)
                    .unwrap_or(now + RETRY_LIMIT)
                    + 60_000;
                if let Some(t) = self.state.thread_mut(thread) {
                    t.resume_at = Some(at);
                }
                if let Some(View::Structured(v)) = self.views.get(&thread) {
                    v.update(cx, |v, cx| v.set_resume(Some(at), cx));
                }
                self.save();
            }
            TranscriptEvent::ResumeAt(at) => {
                if let Some(t) = self.state.thread_mut(thread) {
                    t.resume_at = *at;
                }
                self.save();
            }
            TranscriptEvent::SwitchFailed => self.switch_back(thread, cx),
            TranscriptEvent::SignIn => self.work.sign_in = Some(thread),
            TranscriptEvent::Draft(text, images, cites, reply) => {
                if let Some(t) = self.state.thread_mut(thread)
                    && (t.draft != *text
                        || t.draft_images != *images
                        || t.draft_cites != *cites
                        || t.draft_reply != *reply)
                {
                    t.draft = text.clone();
                    t.draft_images = images.clone();
                    t.draft_cites = cites.clone();
                    t.draft_reply = reply.clone();
                    self.save();
                    // a settled thread's draft shows at the top of the sidebar
                    cx.notify();
                }
            }
            TranscriptEvent::Queue(queue) => {
                if let Some(t) = self.state.thread_mut(thread) {
                    t.queue = queue.clone();
                }
                self.save();
            }
            TranscriptEvent::Launch(l) => {
                if let Some(Thread {
                    kind: ThreadKind::Structured { launch },
                    ..
                }) = self.state.thread_mut(thread)
                {
                    launch.model = l.model.clone();
                    launch.effort = l.effort.clone();
                    launch.permission = l.permission;
                    launch.fast = l.fast;
                }
                self.save();
            }
            TranscriptEvent::ShowMedia(path) => self.show_media(path.clone(), cx),
            TranscriptEvent::Open(pane) => self.work.show = Some(pane.clone()),
            TranscriptEvent::FileMenu {
                at,
                path,
                line,
                col,
            } => self.file_menu(*at, path.clone(), *line, *col, true, cx),
            TranscriptEvent::ViewChanges => {
                self.state.dock.open = true;
                self.state.dock.show(hyprspace_proto::state::DockTab::Git);
                self.save();
            }
            TranscriptEvent::Commands(agent, names, info) => {
                let key = agent.cli().to_string();
                let mut changed = self.state.commands.get(&key) != Some(names);
                if changed {
                    self.state.commands.insert(key.clone(), names.clone());
                }
                if !info.is_empty() && self.state.command_info.get(&key) != Some(info) {
                    self.state.command_info.insert(key, info.clone());
                    changed = true;
                }
                if changed {
                    self.save();
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn drop_anywhere(
        &mut self,
        paths: &gpui::ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        crate::attach::hold(false);
        match self.screen {
            Screen::Thread(id) => match self.views.get(&id) {
                Some(View::Structured(v)) => v.update(cx, |v, cx| v.drop_paths(paths, window, cx)),
                Some(View::Terminal(t)) => t.update(cx, |t, cx| t.drop_paths(paths, window, cx)),
                None => {}
            },
            Screen::Compose(_) => self
                .composer
                .update(cx, |c, cx| c.drop_paths(paths, window, cx)),
            Screen::Settings => {}
        }
    }

    /// Opens a file a terminal pointed at, in the viewer card at its line. The event
    /// comes without the window, so the workbench picks it up on its next draw.
    pub(crate) fn open_file(
        &mut self,
        path: PathBuf,
        line: Option<u32>,
        col: Option<u32>,
        cx: &mut Context<Self>,
    ) {
        self.work.pending = Some((path, line, col));
        cx.notify();
    }

    /// The right-click menu for a file on this computer, or only its path for one on another.
    pub(crate) fn file_menu(
        &mut self,
        at: Point<Pixels>,
        path: PathBuf,
        line: Option<u32>,
        col: Option<u32>,
        local: bool,
        cx: &mut Context<Self>,
    ) {
        let files = if cfg!(target_os = "macos") {
            "Reveal in Finder"
        } else {
            "Reveal in File Explorer"
        };
        let mut items = Vec::new();
        if local {
            items.push(MenuEntry::item(
                "Open in editor",
                Action::EditFile(path.clone(), line, col),
            ));
            items.push(MenuEntry::item(files, Action::RevealFile(path.clone())));
        }
        let cwd = match self.screen {
            Screen::Thread(id) => self.state.thread(id).map(|(_, t)| t.cwd().clone()),
            _ => None,
        };
        if let Some(rel) = cwd.and_then(|c| path.strip_prefix(c).ok().map(PathBuf::from))
            && !rel.as_os_str().is_empty()
        {
            items.push(MenuEntry::item(
                "Copy relative path",
                Action::CopyFilePath(rel),
            ));
        }
        items.push(MenuEntry::item(
            "Copy full path",
            Action::CopyFilePath(path),
        ));
        self.menu = Some((at, items));
        self.menu_sub = None;
        self.delete_armed = false;
        cx.notify();
    }

    /// Makes a thread and starts it. `show` puts it on screen; a thread started from the phone
    /// starts without taking the desktop away from what it shows.
    pub(crate) fn start_thread(
        &mut self,
        space: u64,
        start: Start,
        show: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<u64> {
        let id = self.add_thread(space, start, cx)?;
        if show {
            self.open_thread(id, window, cx);
        }
        Some(id)
    }

    /// A new thread in `space`, started but not on screen.
    pub(crate) fn add_thread(
        &mut self,
        space: u64,
        start: Start,
        cx: &mut Context<Self>,
    ) -> Option<u64> {
        let Start {
            mut launch,
            prompt,
            title,
            terminal,
        } = start;
        if launch.resume.is_none() && same_folder(&launch.cwd, &scratch_root()) {
            launch.cwd = scratch_folder();
        }
        let resumed = launch.resume.is_some() && !terminal;
        let ask = prompt
            .as_ref()
            .filter(|_| launch.resume.is_none() && self.state.titles)
            .map(|p| p.text.clone());
        let kind = if terminal {
            // a Claude thread claims its conversation id up front, so it can resume it later
            if launch.agent == Agent::Claude && launch.resume.is_none() {
                launch.resume = Some(uuid::Uuid::new_v4().to_string());
            }
            ThreadKind::Terminal {
                cwd: launch.cwd.clone(),
                run: Some(launch),
            }
        } else {
            ThreadKind::Structured { launch }
        };
        let thread = Thread {
            id: self.state.take_id(),
            title,
            kind,
            created: now_ms(),
            touched: now_ms(),
            ..Thread::default()
        };
        let s = self.state.space_mut(space)?;
        s.folded = false;
        s.threads.insert(0, thread.clone());
        self.make_view(&thread, prompt, false, cx);
        if let Some(text) = ask {
            self.name_thread(thread.id, &text, None, cx);
        }
        if resumed && let Some(View::Structured(v)) = self.views.get(&thread.id) {
            v.update(cx, |v, cx| {
                v.note(
                    "Resumed an earlier conversation. Its messages before this point stay in the agent's own history.",
                    cx,
                )
            });
        }
        self.save();
        cx.notify();
        Some(thread.id)
    }

    fn fork_thread(
        &mut self,
        from: u64,
        launch: hyprspace_proto::Launch,
        keep: usize,
        draft: String,
        images: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let Some((space, title, journal)) = self
            .state
            .thread(from)
            .map(|(s, t)| (s.id, t.title.clone(), t.journal()))
        else {
            return;
        };
        let thread = Thread {
            id: self.state.take_id(),
            title: format!("{title} (fork)"),
            kind: ThreadKind::Structured { launch },
            created: now_ms(),
            touched: now_ms(),
            draft,
            draft_images: images,
            ..Thread::default()
        };
        self.client.send(Command::CopyJournal {
            from: journal,
            to: thread.journal(),
            keep,
        });
        let Some(s) = self.state.space_mut(space) else {
            return;
        };
        s.threads.insert(0, thread.clone());
        self.make_view(&thread, None, true, cx);
        self.work.open = Some(thread.id);
        self.save();
        cx.notify();
    }

    /// A new thread with the other agent where `from` works, starting with `prompt`: the
    /// composer's picks for that agent, the same worktree.
    fn hand_off(
        &mut self,
        from: u64,
        mut launch: hyprspace_proto::Launch,
        prompt: Prompt,
        cx: &mut Context<Self>,
    ) {
        let Some((space, title, worktree)) = self
            .state
            .thread(from)
            .map(|(s, t)| (s.id, t.title.clone(), t.worktree.clone()))
        else {
            return;
        };
        let pick = self.state.composer.pick(launch.agent);
        launch.model = Some(pick.model).filter(|m| !m.is_empty());
        launch.effort = Some(pick.effort).filter(|e| !e.is_empty());
        let thread = Thread {
            id: self.state.take_id(),
            title: format!("{title} ({})", launch.agent.name()),
            kind: ThreadKind::Structured { launch },
            created: now_ms(),
            touched: now_ms(),
            worktree,
            ..Thread::default()
        };
        let Some(s) = self.state.space_mut(space) else {
            return;
        };
        s.threads.insert(0, thread.clone());
        self.make_view(&thread, Some(prompt), true, cx);
        self.work.open = Some(thread.id);
        self.save();
        cx.notify();
    }

    /// A plain shell in the space's folder, on screen when `show`.
    pub(crate) fn new_terminal(
        &mut self,
        space: u64,
        show: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<u64> {
        let cwd = self
            .state
            .space(space)
            .and_then(|s| s.cwd.clone())
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_default();
        let thread = Thread {
            id: self.state.take_id(),
            title: "Terminal".into(),
            kind: ThreadKind::Terminal { cwd, run: None },
            created: now_ms(),
            touched: now_ms(),
            ..Thread::default()
        };
        let s = self.state.space_mut(space)?;
        s.folded = false;
        s.threads.insert(0, thread.clone());
        self.make_view(&thread, None, false, cx);
        if show {
            self.open_thread(thread.id, window, cx);
        } else {
            self.save();
            cx.notify();
        }
        Some(thread.id)
    }

    /// Shows an image or a video over the whole window until it is closed.
    pub(crate) fn show_media(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        use crate::viewer::video::{Video, VideoEvent};
        if crate::attach::is_video(&path) {
            let video = cx.new(|cx| Video::new(path, cx));
            let sub = cx.subscribe(&video, |r, _, e: &VideoEvent, cx| {
                if let VideoEvent::OpenOutside(path) = e {
                    r.client.send(Command::OpenFile {
                        path: path.clone(),
                        line: None,
                        col: None,
                    });
                }
                r.lightbox = None;
                cx.notify();
            });
            self.lightbox = Some((video.into(), sub));
        } else {
            use crate::viewer::lightbox::{Close, Drawn, Lightbox};
            let editable = self.attached(&path, cx);
            let lightbox = cx.new(|cx| Lightbox::new(path, editable, cx));
            let closed = cx.subscribe(&lightbox, |r, _, _: &Close, cx| {
                r.lightbox = None;
                cx.notify();
            });
            let drawn = cx.subscribe(&lightbox, |r, _, e: &Drawn, cx| {
                r.swap_image(&e.from, &e.to, cx)
            });
            self.lightbox = Some((lightbox.into(), Subscription::join(closed, drawn)));
        }
        cx.notify();
    }

    /// Whether an image waits in a prompt box, where drawing on it changes what gets sent.
    fn attached(&self, path: &Path, cx: &gpui::App) -> bool {
        self.composer.read(cx).holds(path)
            || self
                .views
                .values()
                .any(|v| matches!(v, View::Structured(t) if t.read(cx).holds(path)))
    }

    fn swap_image(&mut self, from: &Path, to: &Path, cx: &mut Context<Self>) {
        self.composer.update(cx, |c, cx| c.swap_image(from, to, cx));
        for v in self.views.values() {
            if let View::Structured(t) = v {
                t.update(cx, |t, cx| t.swap_image(from, to, cx));
            }
        }
    }

    pub(crate) fn open_thread(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.reveal = Some(id);
        let Some((_, thread)) = self.state.thread(id) else {
            return;
        };
        // a settled or snoozed thread opens where it is, on its shelf; a message sent to it brings
        // it back (bring_back)
        self.peek = (!thread.active()).then_some(id);
        let thread = thread.clone();
        if !self.views.contains_key(&id) {
            self.make_view(&thread, None, true, cx);
        } else if self.screen != Screen::Thread(id)
            && let Some(View::Structured(v)) = self.views.get(&id)
        {
            v.update(cx, |v, _| v.come_on_screen());
        }
        let from = self.screen;
        self.screen = Screen::Thread(id);
        self.left(from);
        self.client.send(Command::Servers);
        self.unseen.remove(&id);
        self.notice_gone(id, cx);
        self.state.active = Some(id);
        self.save();
        let focus = match &self.views[&id] {
            View::Structured(v) => v.focus_handle(cx),
            View::Terminal(v) => v.focus_handle(cx),
        };
        window.focus(&focus, cx);
        cx.notify();
    }

    /// Kills a thread's session and forgets its view.
    pub(crate) fn drop_view(&mut self, thread: u64) {
        self.close_drawer(thread);
        if self.views.remove(&thread).is_some() {
            let ids: Vec<SessionId> = self
                .sessions
                .iter()
                .filter(|(_, t)| **t == thread)
                .map(|(s, _)| *s)
                .collect();
            for id in ids {
                self.sessions.remove(&id);
                self.client.send(Command::Close { id });
            }
        }
        self.status.remove(&thread);
        self.unseen.remove(&thread);
    }

    /// After the thread or space on screen went away.
    pub(crate) fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let still_there = match self.screen {
            Screen::Thread(id) => self
                .state
                .thread(id)
                .is_some_and(|(s, t)| (t.active() || self.peek == Some(id)) && !s.archived),
            Screen::Compose(Some(id)) => self.state.space(id).is_some_and(|s| !s.archived),
            Screen::Compose(None) | Screen::Settings => true,
        };
        if !still_there {
            // a settled or snoozed thread's own space stays, with its composer; a space that went
            // away gives way to the first one left
            let own = match self.screen {
                Screen::Thread(gone) => self
                    .state
                    .thread(gone)
                    .filter(|(s, _)| !s.archived)
                    .map(|(s, _)| s.id),
                _ => None,
            };
            let first = self.first_space();
            self.compose(own.or(first), window, cx);
        }
    }

    pub(crate) fn act(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        // a menu row that opens another menu opens it where this one was
        let at = self.menu.take().map(|(at, _)| at).unwrap_or_default();
        match action {
            Action::NewThread(space) => self.new_thread(Some(space), window, cx),
            Action::NewTerminal(space) if self.machines.space(space).is_some() => {
                self.remote_terminal(space, cx);
            }
            Action::NewTerminal(space) => {
                self.new_terminal(space, true, window, cx);
            }
            Action::Rename(target) => self.start_rename(target, window, cx),
            Action::Settle(id, on) => self.settle(id, on, window, cx),
            Action::Pin(id, on) => self.pin(id, on, cx),
            Action::Wake(id) => self.snooze(id, None, window, cx),
            Action::RemoveThread(id) => {
                for side in self.sides_of(id) {
                    self.drop_view(side);
                }
                self.drop_view(id);
                let shared = |w: &hyprspace_proto::git::Worktree| {
                    self.state.spaces.iter().flat_map(|s| &s.threads).any(|o| {
                        o.id != id && o.worktree.as_ref().is_some_and(|x| x.path == w.path)
                    })
                };
                if let Some((_, t)) = self.state.thread(id)
                    && let Some(w) = t.worktree.clone().filter(|w| !shared(w))
                {
                    let title = t.title.clone();
                    self.send_worktree(w, hyprspace_proto::git::WorktreeAction::Remove, title);
                }
                for s in &mut self.state.spaces {
                    s.threads
                        .retain(|t| t.id != id && !(t.side && t.parent == Some(id)));
                }
                self.leave(window, cx);
            }
            Action::Worktree(id, action) => self.finish_worktree(id, action, window, cx),
            Action::PullRequest(id) => {
                self.open_thread(id, window, cx);
                self.state.dock.open = true;
                self.state.dock.show(hyprspace_proto::state::DockTab::Git);
                self.save();
            }
            Action::ProjectIcon(space) => self.open_icon_picker(space, at, window, cx),
            Action::RegenerateTitle(thread) => self.regenerate_title(thread, cx),
            Action::OpenIn(opener, space) => {
                if let Some(cwd) = self.state.space(space).and_then(|s| s.cwd.clone()) {
                    self.open_in(opener, &cwd, cx);
                }
            }
            Action::SnoozeUntil(id, at) => {
                self.snooze(id, Some(hyprspace_proto::Snooze::Time { at }), window, cx)
            }
            Action::SnoozeDone(id) => {
                self.snooze(id, Some(hyprspace_proto::Snooze::Done), window, cx)
            }
            Action::SnoozeForever(id) => {
                self.snooze(id, Some(hyprspace_proto::Snooze::Forever), window, cx)
            }
            Action::SnoozeCustom(id) => {
                self.snooze_menu = Some((at, id));
                self.open_custom_snooze(window, cx);
            }
            Action::SettlePicked
            | Action::SnoozePicked(_)
            | Action::UnreadPicked
            | Action::DeletePicked => self.act_picked(action, window, cx),
            Action::MarkUnread(id) => {
                self.unseen.insert(id);
                cx.notify();
            }
            Action::CopyTitle(thread) => {
                if let Some((_, t)) = self.state.thread(thread) {
                    crate::clipboard::write(cx, gpui::ClipboardItem::new_string(t.title.clone()));
                }
            }
            Action::CopyPath(thread) => {
                if let Some((_, t)) = self.state.thread(thread) {
                    let cwd = match &t.kind {
                        ThreadKind::Terminal { cwd, .. } => cwd.clone(),
                        ThreadKind::Structured { launch } => launch.cwd.clone(),
                    };
                    let text = cwd.display().to_string();
                    crate::clipboard::write(cx, gpui::ClipboardItem::new_string(text));
                }
            }
            Action::EditFile(path, line, col) => {
                self.client.send(Command::OpenFile { path, line, col })
            }
            Action::RevealFile(path) => self.client.send(Command::RevealFile { path }),
            Action::CopyFilePath(path) => {
                let text = path.display().to_string();
                crate::clipboard::write(cx, gpui::ClipboardItem::new_string(text));
            }
            Action::Switch(thread) => self.switch_kind(thread, cx),
            Action::CopyConversation(thread) => {
                if let Some(id) = self.conversation(thread) {
                    crate::clipboard::write(cx, gpui::ClipboardItem::new_string(id));
                }
            }
        }
        self.save();
        cx.notify();
    }

    /// The conversation a thread's agent is on, which `--resume` takes.
    fn conversation(&self, thread: u64) -> Option<String> {
        self.state
            .thread(thread)
            .and_then(|(_, t)| t.agent()?.resume.clone())
    }

    /// Renames a thread in place, after T3 Code's: Enter saves, Esc cancels, and clicking
    /// anywhere else saves too. Enter and Esc give the keyboard back to what had it; a click
    /// away leaves it where the click put it.
    pub(crate) fn start_rename(
        &mut self,
        target: Rename,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Rename::Thread(thread) = target;
        let current = self
            .state
            .thread(thread)
            .map(|(_, t)| t.title.clone())
            .unwrap_or_default();
        let input: Entity<TextInput> = cx.new(|cx| {
            let mut i = TextInput::new("Name", false, cx);
            i.set_text(current, cx);
            i.select_all_text(cx);
            i
        });
        let back = window.focused(cx);
        let keys = cx.subscribe_in(
            &input,
            window,
            move |root, input, e: &InputEvent, window, cx| match e {
                InputEvent::Submit => root.end_rename(input, true, back.clone(), window, cx),
                InputEvent::Cancel => root.end_rename(input, false, back.clone(), window, cx),
                _ => {}
            },
        );
        let focus = input.focus_handle(cx);
        let this = input.clone();
        let blur = cx.on_focus_out(&focus, window, move |root, _, window, cx| {
            root.end_rename(&this, true, None, window, cx)
        });
        window.focus(&focus, cx);
        self.rename_here = false;
        self.rename = Some((target, input, [keys, blur]));
        cx.notify();
    }

    /// Ends the rename `input` belongs to, saving the name when `save` and it isn't blank, and
    /// gives the keyboard to `back`. A rename that already gave way to another is left alone.
    fn end_rename(
        &mut self,
        input: &Entity<TextInput>,
        save: bool,
        back: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let thread = match &self.rename {
            Some((Rename::Thread(thread), current, _)) if current == input => *thread,
            _ => return,
        };
        let name = input.read(cx).text().trim().to_string();
        if save {
            self.retitle(thread, name);
        }
        self.rename = None;
        // after the key that ended it has finished with the box
        if let Some(back) = back {
            window.defer(cx, move |window, cx| window.focus(&back, cx));
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_match_the_way_the_os_does() {
        assert!(same_folder(Path::new("/w/app/"), Path::new("/w/app")));
        assert!(!same_folder(Path::new("/w/app"), Path::new("/w/apps")));
        if cfg!(windows) {
            assert!(same_folder(Path::new(r"C:\Main\X"), Path::new("c:/main/x")));
        }
        assert_eq!(folder_name(Path::new("/w/app")), "app");
    }

    #[test]
    fn a_terminal_prompt_is_one_line_with_its_images() {
        let p = Prompt {
            text: "fix  this\nplease".into(),
            images: vec![PathBuf::from("/t/a b.png"), PathBuf::from("/t/c.png")],
        };
        assert_eq!(typed(&p), "fix this please \"/t/a b.png\" /t/c.png");
    }
}
