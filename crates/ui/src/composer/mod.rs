// The composer: where a thread starts. Pick the agent, model, effort and permission mode, type
// a task (or paste an image), press Enter. Under the box: the agent's saved conversations for
// the folder to resume, or the clone card when the text starts with a repository link. The
// product flow follows the Tauri app's ComposerPane; the root turns its events into threads.

pub(crate) mod bar;
mod card;
mod clone;
mod effort;
pub(crate) mod machine;
pub(crate) mod model_menu;
pub(crate) mod pickers;
pub(crate) mod repo;
mod schedule;
pub(crate) mod spaces;
mod worktree;

use std::path::PathBuf;

use gpui::{
    App, Context, Entity, EventEmitter, ExternalPaths, Focusable, FontWeight, IntoElement,
    KeyBinding, PathPromptOptions, Pixels, Point, Render, Subscription, Task, Window, actions, div,
    prelude::*, relative,
};

use hyprspace_proto::agents::{AgentInfo, AgentSession};
use hyprspace_proto::state::{ComposerPrefs, Pick};
use hyprspace_proto::{Agent, Client, Command, Draft, Launch, Prompt};

use crate::input::{InputEvent, TextInput};
use crate::zoom::px;
use crate::{attach, colors};
use clone::CloneCard;
use model_menu::{Anchor, Choice, Host as _, ModelMenu, Spec};
pub use pickers::{effort_label, permission_label};
pub(crate) use schedule::{glyph as schedule_glyph, minute_of};

actions!(composer, [Background]);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new(
        "secondary-enter",
        Background,
        Some("Composer > TextInput"),
    )]);
}

/// Where a new thread goes: a space, its name, and its folder (None for an open space).
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub space: u64,
    pub name: String,
    pub cwd: Option<PathBuf>,
    /// The space's command for each new worktree.
    pub setup: String,
    /// The paired computer the space is on, None for this one.
    pub machine: Option<String>,
}

pub enum ComposerEvent {
    /// Start a thread in `space`, in a terminal session when `terminal`, and leave the composer
    /// on screen when `background`.
    Start {
        space: u64,
        launch: Launch,
        prompt: Option<Prompt>,
        title: String,
        terminal: bool,
        worktree: Option<hyprspace_proto::git::Worktree>,
        background: bool,
    },
    Park(Draft),
    /// A clone finished. `open_here` starts the thread in the target space; otherwise the
    /// folder becomes its own space, with a thread when there was a task.
    Cloned {
        path: PathBuf,
        open_here: bool,
        launch: Launch,
        prompt: Option<Prompt>,
        terminal: bool,
    },
    /// The picks changed; the root saves them.
    Prefs(ComposerPrefs),
    Draft(Draft),
    /// With no space yet, a folder was picked to become the first one.
    AddProject(PathBuf),
    /// The next thread runs on another computer, or on this one with None.
    Machine(Option<String>),
    Space(u64),
    /// Run the box's message as a new thread on a schedule instead of now.
    Schedule {
        space: u64,
        name: String,
        prompt: String,
        pick: Pick,
        permission: hyprspace_proto::Permission,
        worktree: bool,
        when: hyprspace_proto::schedule::When,
    },
    /// The space's command for each new worktree changed.
    Setup {
        space: u64,
        command: String,
    },
    NoProject,
    OtherFolder,
    ShowMedia(PathBuf),
}

#[derive(Clone, Copy)]
pub enum PickFor {
    /// The folder a thread in an open space runs in.
    Folder,
    CloneParent,
    /// A first project, when there is no space at all.
    Project,
}

pub struct Composer {
    client: Client,
    input: Entity<TextInput>,
    target: Option<Target>,
    /// The folder picked for a thread in an open space.
    folder: Option<PathBuf>,
    agents: Vec<AgentInfo>,
    /// A paired computer's agents, while the target is on it.
    host_agents: Option<Vec<AgentInfo>>,
    machines: Vec<machine::Machine>,
    machine_menu: Option<Point<Pixels>>,
    places: Vec<spaces::Place>,
    places_menu: Option<Point<Pixels>>,
    prefs: ComposerPrefs,
    images: Vec<PathBuf>,
    saving: usize,
    send_saved: Option<bool>,
    peek: Option<(usize, Point<Pixels>)>,
    /// The permission menu, open where it was clicked.
    menu: Option<Point<Pixels>>,
    models: Option<ModelMenu>,
    /// Where the model chip sits, for the model menu to open from.
    anchor: Anchor,
    resumable: Vec<AgentSession>,
    resume_all: bool,
    /// The (agent, folder) the resume list is for.
    asked: Option<(Agent, PathBuf)>,
    clone: CloneCard,
    next_request: u64,
    error: Option<String>,
    /// The branch of the folder the thread starts in, when it is a repo.
    branch: Option<String>,
    worktree: bool,
    waiting: Vec<worktree::Waiting>,
    /// More models the next message also goes to, each in a worktree of its own.
    also: Vec<Pick>,
    base: Option<String>,
    branches: Vec<String>,
    branch_menu: Option<Point<Pixels>>,
    setup: Entity<TextInput>,
    schedule_menu: Option<Point<Pixels>>,
    /// Set up to run on a schedule instead of now: what starts it. Its time and label are read
    /// from their fields when it's scheduled.
    plan: Option<hyprspace_proto::schedule::When>,
    schedule_at: Entity<TextInput>,
    schedule_label: Entity<TextInput>,
    suggest: crate::suggest::Suggest,
    draft: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<ComposerEvent> for Composer {}

impl Composer {
    pub fn new(client: Client, cx: &mut Context<Self>) -> Self {
        let input =
            cx.new(|cx| TextInput::new("Ask anything. @ for files, / for commands", true, cx));
        let name = cx.new(|cx| TextInput::new("folder name", false, cx));
        let setup = cx.new(|cx| TextInput::new("npm install", false, cx));
        let schedule_at = cx.new(|cx| {
            let mut i = TextInput::new("9:00 AM", false, cx);
            i.set_text("9:00 AM", cx);
            i
        });
        let schedule_label = cx.new(|cx| {
            let mut i = TextInput::new("bug", false, cx);
            i.set_text("bug", cx);
            i
        });
        let subs = vec![
            cx.subscribe(&input, |this, _, e: &InputEvent, cx| match e {
                InputEvent::Submit => this.submit(false, cx),
                InputEvent::Changed => this.text_changed(cx),
                InputEvent::Images(images) => {
                    let asked = images.len();
                    attach::mark(
                        &this.input,
                        this.images.len() + this.saving + 1,
                        &vec!["Image"; asked],
                        cx,
                    );
                    this.saving += asked;
                    attach::save_later(images.clone(), cx, move |this, saved, cx| {
                        this.saving -= asked;
                        this.images.extend(saved);
                        this.keep_draft(cx);
                        if this.saving == 0
                            && let Some(background) = this.send_saved.take()
                        {
                            this.submit(background, cx);
                        }
                        cx.notify();
                    })
                }
                InputEvent::Unmarked(gone) => {
                    attach::drop_unmarked(&mut this.images, gone, &this.input, cx);
                    cx.notify();
                }
                InputEvent::Peek(at) => {
                    this.peek = *at;
                    cx.notify();
                }
                InputEvent::Open(n) => {
                    if let Some(path) = n.checked_sub(1).and_then(|i| this.images.get(i)) {
                        cx.emit(ComposerEvent::ShowMedia(path.clone()));
                    }
                }
                InputEvent::Cancel => {
                    this.menu = None;
                    cx.notify();
                }
                InputEvent::Recalled(_) | InputEvent::PeekQuote(_) => {}
            }),
            cx.subscribe(&name, |this, _, e: &InputEvent, cx| {
                if let InputEvent::Submit = e {
                    this.start_clone(cx);
                }
                cx.notify();
            }),
            cx.subscribe(&setup, |this, _, e: &InputEvent, cx| {
                if let InputEvent::Submit = e {
                    this.save_setup(cx);
                    this.branch_menu = None;
                    cx.notify();
                }
            }),
            cx.subscribe(&schedule_at, |this, _, e: &InputEvent, cx| {
                if let InputEvent::Submit = e {
                    this.submit(false, cx);
                }
                cx.notify();
            }),
            cx.subscribe(&schedule_label, |this, _, e: &InputEvent, cx| {
                if let InputEvent::Submit = e {
                    this.submit(false, cx);
                }
                cx.notify();
            }),
        ];
        Self {
            client,
            input,
            target: None,
            folder: None,
            agents: Vec::new(),
            host_agents: None,
            machines: Vec::new(),
            machine_menu: None,
            places: Vec::new(),
            places_menu: None,
            prefs: ComposerPrefs::default(),
            images: Vec::new(),
            saving: 0,
            send_saved: None,
            peek: None,
            menu: None,
            models: None,
            anchor: Anchor::default(),
            resumable: Vec::new(),
            resume_all: false,
            asked: None,
            clone: CloneCard {
                url: String::new(),
                name,
                pick: 0,
                off: false,
                elsewhere: None,
                here_ok: false,
                into: None,
                here: false,
                request: None,
                line: None,
                error: None,
            },
            next_request: 1,
            error: None,
            branch: None,
            worktree: false,
            waiting: Vec::new(),
            also: Vec::new(),
            base: None,
            branches: Vec::new(),
            branch_menu: None,
            setup,
            schedule_menu: None,
            plan: None,
            schedule_at,
            schedule_label,
            suggest: Default::default(),
            draft: None,
            _subs: subs,
        }
    }

    /// Shows the composer for `target`. The resume list is read again every time, since the
    /// agent may have saved a conversation since the last look.
    pub fn set_target(
        &mut self,
        target: Option<Target>,
        host_agents: Option<Vec<AgentInfo>>,
        cx: &mut Context<Self>,
    ) {
        if self.target != target {
            let command = target.as_ref().map(|t| t.setup.clone()).unwrap_or_default();
            self.setup.update(cx, |i, cx| i.set_text(command, cx));
            self.folder = None;
            self.error = None;
            self.also.clear();
            self.target = target;
            self.branch = None;
            self.base = None;
            self.branches.clear();
            self.keep_draft(cx);
        }
        self.host_agents = host_agents;
        self.machine_menu = None;
        self.places_menu = None;
        self.branch_menu = None;
        self.asked = None;
        self.ask_resumable();
        // the branch for the line under the box
        if !self.remote()
            && let Some(cwd) = self.cwd()
        {
            self.client
                .send(Command::Folder(hyprspace_proto::FolderCommand::GitStatus {
                    cwd,
                }));
        }
        cx.notify();
    }

    /// The folder the next thread starts in, if one is known yet.
    pub fn folder_now(&self) -> Option<PathBuf> {
        self.cwd()
    }

    pub fn set_branch(&mut self, branch: Option<String>, cx: &mut Context<Self>) {
        if self.branch != branch {
            self.branch = branch;
            cx.notify();
        }
    }

    pub fn set_agents(&mut self, agents: Vec<AgentInfo>, cx: &mut Context<Self>) {
        self.agents = agents;
        self.ask_resumable();
        cx.notify();
    }

    pub fn set_prefs(&mut self, prefs: ComposerPrefs, cx: &mut Context<Self>) {
        self.prefs = prefs;
        self.ask_resumable();
        cx.notify();
    }

    fn cwd(&self) -> Option<PathBuf> {
        self.target
            .as_ref()
            .and_then(|t| t.cwd.clone())
            .or_else(|| self.folder.clone())
    }

    pub(super) fn remote(&self) -> bool {
        self.target.as_ref().is_some_and(|t| t.machine.is_some())
    }

    fn all_agents(&self) -> &[AgentInfo] {
        self.host_agents.as_deref().unwrap_or(&self.agents)
    }

    fn installed(&self) -> impl Iterator<Item = &AgentInfo> {
        self.all_agents().iter().filter(|a| a.status.installed)
    }

    /// The agent the next thread runs: the last pick if it is installed, else the first one.
    fn agent(&self) -> Option<&AgentInfo> {
        let picked = self.prefs.agent;
        self.installed()
            .find(|a| Some(a.agent) == picked)
            .or_else(|| self.installed().next())
    }

    fn terminal(&self) -> bool {
        !self.prefs.structured || self.prefs.terminal
    }

    fn toggle_structured(&mut self, cx: &mut Context<Self>) {
        self.prefs.terminal = !self.prefs.terminal;
        cx.emit(ComposerEvent::Prefs(self.prefs.clone()));
        cx.notify();
    }

    fn pick(&self) -> Option<Pick> {
        self.agent()
            .map(|a| crate::models::resolve(&a.catalog, self.prefs.pick(a.agent)))
    }

    pub(super) fn also_count(&self) -> usize {
        self.also.len()
    }

    fn launch(&self, cwd: PathBuf) -> Option<Launch> {
        let pick = self.pick()?;
        Some(self.launch_with(cwd, pick))
    }

    fn launch_with(&self, cwd: PathBuf, pick: Pick) -> Launch {
        let agent = pick.agent;
        let fast = pick.fast && crate::models::takes_fast(agent, &pick.model);
        Launch {
            agent,
            cwd,
            model: Some(pick.model).filter(|m| !m.is_empty()),
            effort: Some(pick.effort).filter(|e| !e.is_empty()),
            permission: self.prefs.permission,
            resume: None,
            fast,
            rewind: None,
        }
    }

    fn set_pick(&mut self, pick: Pick, cx: &mut Context<Self>) {
        self.prefs.agent = Some(pick.agent);
        self.prefs.set_pick(pick);
        self.ask_resumable();
        cx.emit(ComposerEvent::Prefs(self.prefs.clone()));
        cx.notify();
    }

    fn ask_resumable(&mut self) {
        let remote = self.remote();
        let agent = self.agent().map(|a| a.agent);
        let (Some(agent), Some(cwd)) = (agent, self.cwd().filter(|_| !remote)) else {
            self.resumable.clear();
            self.asked = None;
            return;
        };
        let key = (agent, cwd.clone());
        if self.asked.as_ref() != Some(&key) {
            self.resumable.clear();
            self.resume_all = false;
            self.asked = Some(key);
            self.client.send(Command::ListResumable { agent, cwd });
        }
    }

    pub fn resumable(
        &mut self,
        agent: Agent,
        cwd: PathBuf,
        sessions: Vec<AgentSession>,
        cx: &mut Context<Self>,
    ) {
        if self.asked == Some((agent, cwd)) {
            self.resumable = sessions;
            cx.notify();
        }
    }

    pub fn clone_progress(&mut self, request: u64, line: String, cx: &mut Context<Self>) {
        if self.clone.request == Some(request) {
            self.clone.line = Some(line);
            cx.notify();
        }
    }

    pub fn cloned(
        &mut self,
        request: u64,
        result: Result<PathBuf, String>,
        cx: &mut Context<Self>,
    ) {
        if self.clone.request != Some(request) {
            return;
        }
        self.clone.request = None;
        self.clone.line = None;
        match result {
            Ok(path) => {
                let rest = repo::split(self.input.read(cx).text())
                    .map(|(_, rest)| rest)
                    .unwrap_or_default();
                let prompt = self.prompt(rest);
                if let Some(launch) = self.launch(path.clone()) {
                    cx.emit(ComposerEvent::Cloned {
                        path,
                        open_here: self.clone.here && self.target.is_some(),
                        launch,
                        prompt,
                        terminal: self.terminal(),
                    });
                }
                self.reset(cx);
            }
            Err(e) => self.clone.error = Some(e),
        }
        cx.notify();
    }

    pub fn refresh_suggest(&mut self, cx: &mut Context<Self>) {
        match (self.agent().map(|a| a.agent), self.cwd()) {
            (Some(agent), Some(cwd)) if !self.remote() => {
                self.suggest
                    .refresh(&self.input, agent, &cwd, &self.client, cx)
            }
            _ => self.suggest = Default::default(),
        }
        cx.notify();
    }

    fn suggest_prev(&mut self, _: &crate::suggest::Prev, _: &mut Window, cx: &mut Context<Self>) {
        if self.suggest.open.is_none() && self.cloning(cx) {
            self.clone.pick = self.clone.pick.saturating_sub(1);
        } else {
            self.suggest.step(-1);
        }
        cx.notify();
    }

    fn suggest_next(&mut self, _: &crate::suggest::Next, _: &mut Window, cx: &mut Context<Self>) {
        if self.suggest.open.is_none() && self.cloning(cx) {
            let last = self.clone_rows().len().saturating_sub(1);
            self.clone.pick = (self.clone.pick + 1).min(last);
        } else {
            self.suggest.step(1);
        }
        cx.notify();
    }

    fn suggest_accept(
        &mut self,
        _: &crate::suggest::Accept,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.suggest.open.is_none() && self.cloning(cx) {
            self.start_clone(cx);
        } else {
            self.suggest.accept(None, &self.input, cx);
        }
    }

    fn suggest_dismiss(
        &mut self,
        _: &crate::suggest::Dismiss,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.suggest.open.is_none() && self.cloning(cx) && !self.clone.busy() {
            self.clone.off = true;
        } else {
            self.suggest.dismiss();
        }
        cx.notify();
    }

    /// The text starts with a repository link and the clone list is showing.
    fn cloning(&self, cx: &App) -> bool {
        !self.remote() && !self.clone.off && repo::split(self.input.read(cx).text()).is_some()
    }

    /// The clone list's rows: the folder picked with "somewhere else", the one the last clone
    /// went into, then the folders the projects sit in, at most two of those; a way to pick
    /// another; and this project's own folder when it's empty.
    pub(super) fn clone_rows(&self) -> Vec<clone::Row> {
        fn add(rows: &mut Vec<clone::Row>, parent: &std::path::Path, why: String) {
            let taken = rows.iter().any(|r| {
                matches!(r, clone::Row::Into { parent: p, .. } if crate::root::same_folder(p, parent))
            });
            if !taken && !parent.as_os_str().is_empty() {
                rows.push(clone::Row::Into {
                    parent: parent.to_path_buf(),
                    why,
                });
            }
        }
        let mut rows: Vec<clone::Row> = Vec::new();
        if let Some(p) = &self.clone.elsewhere {
            add(&mut rows, p, "The folder you picked".into());
        }
        if let Some(p) = &self.prefs.clone_into {
            add(&mut rows, p, "Where you cloned last".into());
        }
        for place in &self.places {
            if let Some(parent) = place.cwd.as_deref().and_then(std::path::Path::parent) {
                add(&mut rows, parent, format!("Next to {}", place.name));
            }
        }
        if rows.is_empty() {
            add(&mut rows, &home(), "Your home folder".into());
        }
        rows.truncate(2);
        rows.push(clone::Row::Elsewhere);
        if self.clone.here_ok
            && let Some(cwd) = self.target.as_ref().and_then(|t| t.cwd.clone())
        {
            rows.push(clone::Row::Here(cwd));
        }
        rows
    }

    /// Runs one row of the clone list: clones into it, or opens the folder picker.
    pub(super) fn run_row(&mut self, row: clone::Row, cx: &mut Context<Self>) {
        if self.clone.busy() {
            return;
        }
        let Some((repo, _)) = repo::split(self.input.read(cx).text()) else {
            return;
        };
        let name = self.clone.name.read(cx).text().trim().to_string();
        let (parent, here) = match row {
            clone::Row::Elsewhere => {
                self.pick_folder(PickFor::CloneParent, cx);
                return;
            }
            clone::Row::Into { parent, .. } => (parent, false),
            clone::Row::Here(cwd) => (cwd, true),
        };
        if !here && name.is_empty() {
            self.clone.error = Some("Give the clone a folder name.".into());
            cx.notify();
            return;
        }
        if self.agent().is_none() {
            self.error = Some(no_agent());
            cx.notify();
            return;
        }
        if !here {
            self.prefs.clone_into = Some(parent.clone());
            cx.emit(ComposerEvent::Prefs(self.prefs.clone()));
        }
        let request = self.next_request;
        self.next_request += 1;
        self.clone.into = Some(if here {
            parent.clone()
        } else {
            parent.join(&name)
        });
        self.clone.here = here;
        self.clone.request = Some(request);
        self.clone.error = None;
        self.client.send(Command::Clone {
            request,
            url: repo.url,
            parent,
            name,
            here,
        });
        cx.notify();
    }

    fn text_changed(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        self.keep_draft(cx);
        self.refresh_suggest(cx);
        let Some((repo, _)) = repo::split(self.input.read(cx).text()).filter(|_| !self.remote())
        else {
            return;
        };
        if repo.url != self.clone.url {
            self.clone.url = repo.url.clone();
            self.clone.error = None;
            self.clone.pick = 0;
            self.clone.off = false;
            self.clone.elsewhere = None;
            self.clone.here_ok = self
                .target
                .as_ref()
                .and_then(|t| t.cwd.as_ref())
                .filter(|c| !crate::root::same_folder(c, &crate::root::scratch_root()))
                .and_then(|c| std::fs::read_dir(c).ok())
                .is_some_and(|mut d| d.next().is_none());
            self.clone
                .name
                .update(cx, |n, cx| n.set_text(repo.name, cx));
        }
    }

    pub fn snapshot(&self, cx: &App) -> Draft {
        Draft {
            space: self.target.as_ref().map_or(0, |t| t.space),
            text: self.input.read(cx).text().to_string(),
            images: self.images.clone(),
            prefs: self.prefs.clone(),
            worktree: self.worktree,
            base: self.base.clone(),
            ..Draft::default()
        }
    }

    /// Whether `path` waits in this box to go with the next prompt.
    pub(crate) fn holds(&self, path: &std::path::Path) -> bool {
        self.images.iter().any(|p| p == path)
    }

    pub(crate) fn swap_image(
        &mut self,
        from: &std::path::Path,
        to: &std::path::Path,
        cx: &mut Context<Self>,
    ) {
        if let Some(p) = self.images.iter_mut().find(|p| *p == from) {
            *p = to.to_path_buf();
            self.keep_draft(cx);
            cx.notify();
        }
    }

    pub(super) fn keep_draft(&mut self, cx: &mut Context<Self>) {
        self.draft = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(600))
                .await;
            let _ = this.update(cx, |c, cx| cx.emit(ComposerEvent::Draft(c.snapshot(cx))));
        }));
    }

    pub fn load(&mut self, draft: Draft, cx: &mut Context<Self>) {
        self.images = draft.images.into_iter().filter(|p| p.exists()).collect();
        self.worktree = draft.worktree;
        self.base = draft.base;
        self.clone.url.clear();
        self.clone.error = None;
        self.error = None;
        self.set_prefs(draft.prefs, cx);
        self.input.update(cx, |i, cx| i.set_text(draft.text, cx));
    }

    /// The text and attached images as a prompt; None when both are empty.
    fn prompt(&mut self, text: String) -> Option<Prompt> {
        let images = std::mem::take(&mut self.images);
        (!text.is_empty() || !images.is_empty()).then_some(Prompt { text, images })
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.images.clear();
        self.clone.url.clear();
        self.clone.error = None;
        self.input.update(cx, |i, cx| i.set_text("", cx));
    }

    fn submit(&mut self, background: bool, cx: &mut Context<Self>) {
        if self.waiting.iter().any(|w| !w.background) {
            return;
        }
        if self.plan.is_some() {
            return self.schedule_plan(cx);
        }
        if self.saving > 0 {
            self.send_saved = Some(background);
            return;
        }
        self.menu = None;
        self.models = None;
        let text = self.input.read(cx).text().trim().to_string();
        if !self.remote() && !self.clone.off && repo::split(&text).is_some() {
            self.start_clone(cx);
            return;
        }
        let Some(space) = self.target.as_ref().map(|t| t.space) else {
            self.pick_folder(PickFor::Project, cx);
            return;
        };
        let Some(cwd) = self.cwd() else {
            self.pick_folder(PickFor::Folder, cx);
            return;
        };
        let Some(launch) = self.launch(cwd) else {
            self.error = Some(no_agent());
            cx.notify();
            return;
        };
        let title = title_of(&text);
        let prompt = self.prompt(text);
        if !self.also.is_empty() {
            let cwd = launch.cwd.clone();
            let picks = std::mem::take(&mut self.also);
            self.start_in_worktree(space, launch, prompt.clone(), title.clone(), background, cx);
            for pick in picks {
                let launch = self.launch_with(cwd.clone(), pick);
                self.start_in_worktree(space, launch, prompt.clone(), title.clone(), true, cx);
            }
            return;
        }
        if self.worktree_on() {
            self.start_in_worktree(space, launch, prompt, title, background, cx);
            return;
        }
        cx.emit(ComposerEvent::Start {
            space,
            launch,
            prompt,
            title,
            terminal: self.terminal(),
            worktree: None,
            background,
        });
        self.reset(cx);
    }

    fn resume(&mut self, session: AgentSession, cx: &mut Context<Self>) {
        let Some(space) = self.target.as_ref().map(|t| t.space) else {
            return;
        };
        let Some(mut launch) = self.cwd().and_then(|c| self.launch(c)) else {
            return;
        };
        launch.resume = Some(session.id);
        let text = self.input.read(cx).text().trim().to_string();
        let prompt = self.prompt(text);
        cx.emit(ComposerEvent::Start {
            space,
            launch,
            prompt,
            title: session.title,
            terminal: self.terminal(),
            worktree: None,
            background: false,
        });
        self.reset(cx);
    }

    /// Runs the highlighted row of the clone list.
    fn start_clone(&mut self, cx: &mut Context<Self>) {
        let rows = self.clone_rows();
        let Some(row) = rows.get(self.clone.pick.min(rows.len().saturating_sub(1))) else {
            return;
        };
        self.run_row(row.clone(), cx);
    }

    pub fn pick_folder(&mut self, why: PickFor, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |c, cx| {
                match why {
                    PickFor::Folder => {
                        c.folder = Some(path);
                        c.ask_resumable();
                    }
                    PickFor::CloneParent => {
                        c.clone.elsewhere = Some(path);
                        c.clone.pick = 0;
                    }
                    PickFor::Project => cx.emit(ComposerEvent::AddProject(path)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks for image files to attach.
    fn pick_images(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let _ = this.update(cx, |c, cx| {
                let files: Vec<PathBuf> = paths.into_iter().filter(|p| p.is_file()).collect();
                c.attach(files, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn open_models(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(spec) = self.model_spec() {
            self.menu = None;
            self.models = Some(ModelMenu::open(&spec, window, cx));
            cx.notify();
        }
    }

    pub fn attach_files(&mut self, files: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.attach(files, cx);
        self.keep_draft(cx);
        cx.notify();
    }

    fn attach(&mut self, files: Vec<PathBuf>, cx: &mut Context<Self>) {
        let words: Vec<&str> = files.iter().map(|f| attach::word(f)).collect();
        attach::mark(&self.input, self.images.len() + self.saving + 1, &words, cx);
        self.images.extend(files);
    }

    /// Files dropped on the screen: images go in with the task, anything else has its path
    /// typed in at the cursor, as a terminal does, and the box takes the keyboard.
    pub(crate) fn drop_paths(
        &mut self,
        paths: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (images, text) = attach::split_drop(paths.paths());
        self.attach(images, cx);
        if !text.is_empty() {
            self.input.update(cx, |i, cx| i.insert(&text, cx));
        }
        window.focus(&self.input.focus_handle(cx), cx);
        cx.notify();
    }
}

fn no_agent() -> String {
    "Neither claude nor codex is installed. Install one and sign in, then reopen HyprSpace.".into()
}

fn home() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// A thread's first name: the first line of its task, cut to fit the sidebar.
pub fn title_of(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default().trim();
    if line.is_empty() {
        return "New thread".into();
    }
    if line.chars().count() > 60 {
        format!(
            "{}...",
            line.chars().take(57).collect::<String>().trim_end()
        )
    } else {
        line.to_string()
    }
}

impl Focusable for Composer {
    fn focus_handle(&self, cx: &gpui::App) -> gpui::FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for Composer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.input.read(cx).text().to_string();
        let repo = repo::split(&text)
            .map(|(r, _)| r)
            .filter(|_| !self.remote() && !self.clone.off);
        // a clone says what it will do
        let heading = div()
            .flex()
            .justify_center()
            .mb(px(20.))
            .text_size(px(30.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors::text1())
            .map(|d| match &repo {
                Some(r) => d.child("Clone ").child(bold(r.label.clone())),
                None => d.child(card::ask(self, cx)),
            });
        let rows = self.clone_rows();
        let target = self.target.as_ref().map(|t| t.name.clone());
        let below = match &repo {
            Some(r) => Some(clone::render(&self.clone, r, &rows, target.as_deref(), cx)),
            None => card::resume_list(self, cx),
        };
        let menu = self
            .menu
            .map(|at| pickers::permission_menu(self, at, window, cx));
        let machines = self
            .machine_menu
            .map(|at| machine::menu(self, at, window, cx));
        let places = self
            .places_menu
            .map(|at| spaces::menu(self, at, window, cx));
        let branches = self
            .branch_menu
            .map(|at| worktree::branch_menu(self, at, window, cx));
        let schedules = self
            .schedule_menu
            .map(|at| schedule::menu(self, at, window, cx));
        let models = self
            .models
            .as_ref()
            .zip(self.model_spec())
            .and_then(|(m, spec)| model_menu::render(m, &spec, &self.anchor, window, cx));
        div()
            .id("composer")
            .key_context("Composer")
            .on_action(cx.listener(|c, _: &Background, window, cx| {
                if c.input.focus_handle(cx).is_focused(window) {
                    c.submit(true, cx);
                } else {
                    cx.propagate();
                }
            }))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .bg(colors::bg())
            .children(crate::wallpaper::hero())
            .text_color(colors::text1())
            .on_drop(
                cx.listener(|c, paths: &ExternalPaths, window, cx| c.drop_paths(paths, window, cx)),
            )
            .overflow_y_scroll()
            // the box sits a little above the middle, like zeron's
            .child(div().flex_none().h(relative(0.26)))
            .child(
                div()
                    .w_full()
                    .max_w(px(760.))
                    .px(px(24.))
                    .pb(px(24.))
                    .flex()
                    .flex_col()
                    .child(heading)
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .when(self.suggest.open.is_some() || repo.is_some(), |d| {
                                d.key_context("Suggest")
                            })
                            .on_action(cx.listener(Self::suggest_prev))
                            .on_action(cx.listener(Self::suggest_next))
                            .on_action(cx.listener(Self::suggest_accept))
                            .on_action(cx.listener(Self::suggest_dismiss))
                            .child(card::card(self, cx))
                            .children(self.suggest.open.as_ref().map(|open| {
                                let composer = cx.entity().downgrade();
                                gpui::deferred(crate::suggest::render(
                                    open,
                                    true,
                                    move |ix, _, cx| {
                                        if let Some(c) = composer.upgrade() {
                                            c.update(cx, |c, cx| {
                                                c.suggest.accept(Some(ix), &c.input, cx)
                                            });
                                        }
                                    },
                                ))
                            })),
                    )
                    .child(card::footer(self, cx))
                    .children(self.error.clone().map(|e| {
                        div()
                            .mt(px(10.))
                            .text_size(px(12.))
                            .text_color(colors::error())
                            .child(e)
                    }))
                    .children(below),
            )
            .children(menu)
            .children(machines)
            .children(places)
            .children(branches)
            .children(schedules)
            .children(models)
    }
}

impl model_menu::Host for Composer {
    /// Every installed agent's models, grouped by agent.
    fn model_spec(&self) -> Option<Spec> {
        let pick = self.pick()?;
        let models = self
            .installed()
            .flat_map(|a| {
                a.catalog.models.iter().map(|m| model_menu::Model {
                    agent: a.agent,
                    id: m.id.clone(),
                    label: m.label.clone(),
                    note: m.note.clone(),
                })
            })
            .collect();
        let catalog = &self.agent()?.catalog;
        Some(Spec {
            models,
            efforts: catalog.efforts_for(&pick.model).to_vec(),
            default_effort: catalog.default_effort(&pick.model),
            long: crate::models::takes_long(pick.agent, &pick.model)
                .then(|| crate::models::is_long(&pick.model)),
            fast: crate::models::takes_fast(pick.agent, &pick.model).then_some(pick.fast),
            permission: self.prefs.permission,
            agent: pick.agent,
            model: pick.model,
            effort: pick.effort,
            also: self
                .also
                .iter()
                .map(|p| (p.agent, p.model.clone()))
                .collect(),
            multi: !self.remote() && self.branch.is_some(),
            foot: None,
        })
    }

    fn model_menu(&mut self) -> &mut Option<ModelMenu> {
        &mut self.models
    }

    fn open_permission(&mut self, at: gpui::Point<gpui::Pixels>, cx: &mut Context<Self>) {
        self.menu = Some(at);
        cx.notify();
    }

    fn choose(&mut self, choice: Choice, cx: &mut Context<Self>) {
        match choice {
            Choice::Also(agent, model) => {
                let primary = self
                    .pick()
                    .is_some_and(|p| p.agent == agent && p.model == model);
                if primary {
                    return;
                }
                if self.remote() || self.branch.is_none() {
                    self.error = Some(
                        "Sending to several models needs a git project, since each gets its own worktree."
                            .into(),
                    );
                    cx.notify();
                    return;
                }
                match self
                    .also
                    .iter()
                    .position(|p| p.agent == agent && p.model == model)
                {
                    Some(at) => {
                        self.also.remove(at);
                    }
                    None => self.also.push(Pick {
                        agent,
                        model,
                        effort: String::new(),
                        fast: false,
                    }),
                }
                cx.notify();
            }
            Choice::Model(agent, model) => {
                let old = self.prefs.pick(agent);
                // keep the effort when the new model takes it
                let takes = self
                    .all_agents()
                    .iter()
                    .find(|a| a.agent == agent)
                    .is_some_and(|a| a.catalog.efforts_for(&model).contains(&old.effort));
                let effort = if takes { old.effort } else { String::new() };
                // the 1M window carries over to a model that has one
                let long =
                    crate::models::is_long(&old.model) && crate::models::takes_long(agent, &model);
                let fast = old.fast && crate::models::takes_fast(agent, &model);
                self.set_pick(
                    Pick {
                        agent,
                        model: crate::models::windowed(&model, long),
                        effort,
                        fast,
                    },
                    cx,
                );
            }
            Choice::Fast(fast) => {
                if let Some(pick) = self.pick() {
                    self.set_pick(Pick { fast, ..pick }, cx);
                }
            }
            Choice::Long(long) => {
                if let Some(pick) = self.pick() {
                    let model = crate::models::windowed(&pick.model, long);
                    self.set_pick(Pick { model, ..pick }, cx);
                }
            }
            Choice::Effort(effort) => {
                if let Some(pick) = self.pick() {
                    self.set_pick(Pick { effort, ..pick }, cx);
                }
            }
        }
    }
}

fn bold(text: String) -> gpui::Div {
    div().font_weight(FontWeight::BOLD).child(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_come_from_the_first_line() {
        assert_eq!(title_of(""), "New thread");
        assert_eq!(title_of("  fix it\nmore"), "fix it");
        let long = "a".repeat(80);
        assert_eq!(title_of(&long).chars().count(), 60);
    }
}
