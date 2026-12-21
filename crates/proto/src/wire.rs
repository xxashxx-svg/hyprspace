// What crosses the channel between the UI and the engine. Commands go in, events come out.
// Session messages name the session they are about, so one event stream can serve every view;
// app-level requests (saved state, agents, resume list, clone) answer with an event of their own.
// Shape and reasons: docs/internals/overview.md.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::agent_update::{AgentUpdateCommand, AgentUpdateEvent};
use crate::agents::{Agent, AgentInfo, AgentSession, AgentState, SubAgent};
use crate::folder::{FolderCommand, FolderEvent};
use crate::peer::{PeerCommand, PeerEvent};
use crate::phone::{PhoneCommand, PhoneEvent};
use crate::resources::Resources;
use crate::run::{Answer, Delegation, Launch, Prompt, RunEvent};
use crate::skills::{SkillCommand, SkillEvent};
use crate::state::{AppState, Background, Effect, Entry};
use crate::update::{UpdateCommand, UpdateEvent};
use crate::usage::{UsageCommand, UsageEvent};

pub const THREAD_EXPORTS: &str = "hyprspace-threads";

/// Picked by whoever opens the session (the UI today), unique for the life of the engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SessionId(pub u64);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Command {
    /// Start a structured session, and send `prompt` as its first run when there is one.
    /// With `journal`, the engine appends the session's prompts, answers and run events to that
    /// journal (see `LoadJournal`). Opening an id that is already open replaces that session.
    OpenStructured {
        id: SessionId,
        launch: Launch,
        prompt: Option<Prompt>,
        journal: Option<String>,
        #[serde(default)]
        delegate: bool,
    },
    /// Start a run, or steer the live one: a prompt sent mid-run joins it.
    Send {
        id: SessionId,
        prompt: Prompt,
    },
    /// Stop the live run. The session stays open for the next prompt.
    Interrupt {
        id: SessionId,
    },
    /// Stop one of the tasks in `RunEvent::Background`.
    StopTask {
        id: SessionId,
        task: String,
    },
    ExportThread {
        thread: u64,
        journal: String,
        title: String,
    },
    Title {
        thread: u64,
        agent: Agent,
        cwd: PathBuf,
        model: Option<String>,
        text: String,
        previous: Option<String>,
    },
    /// Read the end of a background task's output, answered with `RunEvent::TaskOutput`.
    TaskOutput {
        id: SessionId,
        task: String,
    },
    /// Answer a `RunEvent::Approval`. `answers` replies to the questions an agent asked, by
    /// question text.
    Approve {
        id: SessionId,
        request: String,
        answer: Answer,
        #[serde(default)]
        answers: Vec<(String, String)>,
    },
    /// Append what Claude saved of `conversation` past `journal`'s last prompt to that journal.
    ImportHistory {
        journal: String,
        conversation: String,
    },
    /// Read a journal back. Answered with `Event::Journal` for `id`.
    LoadJournal {
        id: SessionId,
        journal: String,
    },
    TrimJournal {
        journal: String,
        keep: usize,
    },
    CopyJournal {
        from: String,
        to: String,
        keep: usize,
    },
    /// Answered with `Found`. A newer search stops the ones before it.
    SearchJournals {
        request: u64,
        query: String,
        journals: Vec<(u64, String)>,
    },
    Configure {
        id: SessionId,
        launch: Launch,
    },
    /// Spawn the default shell in a PTY sized `cols` x `rows`. With `run`, the engine types that
    /// agent's launch command into the shell once it is up, then `prompt` once the CLI is ready
    /// for it. The command never carries user text; the prompt goes in as keystrokes. With
    /// `sign_in` and no `run`, it types that agent's sign-in command.
    OpenTerminal {
        id: SessionId,
        cwd: PathBuf,
        cols: u16,
        rows: u16,
        run: Option<Launch>,
        prompt: Option<String>,
        sign_in: Option<Agent>,
    },
    /// Keystrokes, pastes and the emulator's answers to terminal queries.
    WriteTerminal {
        id: SessionId,
        bytes: Vec<u8>,
    },
    ResizeTerminal {
        id: SessionId,
        cols: u16,
        rows: u16,
    },
    /// End a session of either type and kill its process.
    Close {
        id: SessionId,
    },
    /// Put back the files a structured session's run changed, as its `RunEvent::Changes` listed
    /// them. A file changed again since is left alone. Answered with `RunEvent::Undone`.
    Undo {
        id: SessionId,
        cwd: PathBuf,
        before: String,
        after: String,
        files: Vec<String>,
    },
    /// Find the file behind Claude's `[Image #n]` marker in a terminal session, for its preview.
    /// `conversation` is the Claude conversation the session is on. Answered with `ImageFound`.
    FindImage {
        id: SessionId,
        cwd: PathBuf,
        conversation: Option<String>,
        n: u32,
    },
    /// Open a file outside the app: in the user's code editor at `line` and `col` when one is
    /// installed, else with the OS default.
    OpenFile {
        path: PathBuf,
        line: Option<u32>,
        col: Option<u32>,
    },
    /// Keep the computer from sleeping, while an agent works on it.
    KeepAwake {
        on: bool,
    },
    /// Show a file selected in Explorer or Finder.
    RevealFile {
        path: PathBuf,
    },
    /// Answered with `Event::State`.
    LoadState,
    SaveState {
        state: Box<AppState>,
    },
    /// Which agents are installed and what they can start with. Answered with `Event::Agents`.
    LoadAgents,
    /// The conversations `agent` saved for `cwd`. Answered with `Event::Resumable`.
    ListResumable {
        agent: Agent,
        cwd: PathBuf,
    },
    /// `git clone url` into `parent/name`, or straight into `parent` when `here`. Progress
    /// comes as `CloneProgress`, the end as `Cloned`, both tagged with `request`.
    Clone {
        request: u64,
        url: String,
        parent: PathBuf,
        name: String,
        here: bool,
    },
    /// A new empty folder at `path` with `git init` run in it. Answered with `Cloned`.
    NewProject {
        request: u64,
        path: PathBuf,
    },
    MakeDir {
        path: PathBuf,
    },
    /// The file tree, the git tab, the viewer and the open-in actions (`folder.rs`).
    Folder(FolderCommand),
    /// Copy a picture in as the new-thread background, answered with `Event::Background`.
    SetBackground {
        source: PathBuf,
        effect: Effect,
    },
    /// One of the app's own pictures as the background, by its title and contents.
    SetBuiltIn {
        name: String,
        bytes: Vec<u8>,
        effect: Effect,
    },
    /// Fade a picture into the sidebar's corner, or clear it with None. Answered with
    /// `Event::SidebarArt`.
    SetSidebarArt {
        source: Option<PathBuf>,
    },
    /// Draw `background` again with `effect`.
    Restyle {
        background: Background,
        effect: Effect,
    },
    /// Pick another picture from `folder`, not the one named `skip`.
    Shuffle {
        folder: PathBuf,
        skip: Option<String>,
        effect: Effect,
    },
    /// Live limits and local usage for the meter and Settings (`usage.rs`).
    Usage(UsageCommand),
    /// Settings' Skills view (`skills.rs`).
    Skills(SkillCommand),
    /// Settings' MCP servers view (`mcp.rs`).
    Mcp(crate::mcp::McpCommand),
    /// A reading for Settings' Resources view, answered with `Event::Resources`.
    Resources,
    /// The ports each session's processes listen on, answered with `Event::Servers`.
    Servers,
    /// Ends the process behind a server, when it belongs to a session.
    StopServer {
        pid: u32,
    },
    /// Holds the screenshot shortcut, or lets it go. Each press answers with `Event::Snapshot`.
    Snapshots {
        on: bool,
    },
    /// The app updating itself (`update.rs`).
    Update(UpdateCommand),
    /// The agent CLIs updating with their own updaters (`agent_update.rs`).
    AgentUpdate(AgentUpdateCommand),
    /// The bridge a paired phone reaches the app through (`phone.rs`).
    Phone(PhoneCommand),
    Peer(PeerCommand),
    Delegated {
        request: u64,
        ok: bool,
        text: String,
    },
}

/// Local only. Dropping the card also releases the waiting tool.
#[derive(Debug, Clone)]
pub struct SecretReply(pub std::sync::Arc<std::sync::mpsc::Sender<Option<String>>>);

impl PartialEq for SecretReply {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    #[serde(skip)]
    Secret {
        parent: SessionId,
        label: String,
        reason: String,
        reply: SecretReply,
    },
    Run {
        id: SessionId,
        event: RunEvent,
    },
    Title {
        thread: u64,
        title: Option<String>,
    },
    ThreadExported {
        thread: u64,
        path: Option<PathBuf>,
    },
    /// Coalesced PTY output: at most one batch per frame under load.
    TerminalOutput {
        id: SessionId,
        bytes: Vec<u8>,
    },
    TerminalExit {
        id: SessionId,
        code: i32,
    },
    /// The conversation an agent in a terminal session is on, once it's known, so the thread
    /// can resume it after a restart. Claude's is claimed up front; Codex's is found on disk.
    TerminalConversation {
        id: SessionId,
        resume: String,
    },
    /// The agent CLI running in a terminal session changed: one was started by hand, or swapped
    /// for another, or quit back to the shell (`None`). `model` is what its command line or its
    /// status line names, when either does.
    TerminalAgent {
        id: SessionId,
        agent: Option<Agent>,
        model: Option<String>,
    },
    /// What the agent in a terminal session is doing, from its hooks.
    AgentState {
        id: SessionId,
        state: AgentState,
    },
    /// The same agent's work in more detail: one line on what it does now (the tool it runs,
    /// why it waits, what it last said) and the subagents still running, oldest first.
    AgentActivity {
        id: SessionId,
        doing: Option<String>,
        subs: Vec<SubAgent>,
    },
    /// The file behind `[Image #n]` in a terminal session, or None when there is no such image.
    ImageFound {
        id: SessionId,
        n: u32,
        path: Option<PathBuf>,
    },
    /// The engine could not do what a command asked. `message` is user-facing.
    Failed {
        id: SessionId,
        message: String,
    },
    /// A journal's entries, oldest first. Empty when there is none yet.
    Journal {
        id: SessionId,
        entries: Vec<Entry>,
    },
    /// Threads whose messages hold the searched text, with the newest line that does.
    Found {
        request: u64,
        hits: Vec<(u64, String)>,
    },
    /// Entries a host recorded after the journal it sent, for a thread on another computer.
    Recorded {
        id: SessionId,
        entries: Vec<Entry>,
    },
    /// The saved state, or the default on a first run. A file that would not parse was moved
    /// aside first, so nothing is lost by saving over it.
    State {
        state: Box<AppState>,
    },
    Agents {
        agents: Vec<AgentInfo>,
    },
    /// An agent's commands and skills, asked once at start so the composer can describe them
    /// before any session has run.
    AgentCommands {
        agent: Agent,
        info: Vec<crate::run::CommandInfo>,
    },
    Resumable {
        agent: Agent,
        cwd: PathBuf,
        sessions: Vec<AgentSession>,
    },
    /// One of git's progress lines.
    CloneProgress {
        request: u64,
        line: String,
    },
    /// The new folder, or why the clone or `NewProject` failed.
    Cloned {
        request: u64,
        result: Result<PathBuf, String>,
    },
    Folder(FolderEvent),
    /// A background ready to show, or why it couldn't be.
    Background(Result<Background, String>),
    /// The sidebar's corner picture as drawn, None once cleared, or why it couldn't be.
    SidebarArt(Result<Option<PathBuf>, String>),
    Usage(UsageEvent),
    Skills(SkillEvent),
    Mcp(crate::mcp::McpEvent),
    Resources(Resources),
    /// This computer ran short of memory, disk or CPU, or stopped being short.
    Strain(crate::resources::Strain),
    /// Each session that has servers, with them in port order.
    Servers(Vec<(SessionId, Vec<crate::resources::Server>)>),
    /// The window in front, captured by the screenshot shortcut, and its title.
    Snapshot(Result<(PathBuf, String), String>),
    Update(UpdateEvent),
    AgentUpdate(AgentUpdateEvent),
    Phone(PhoneEvent),
    Peer(PeerEvent),
    Delegate {
        request: u64,
        parent: SessionId,
        ask: Delegation,
    },
    /// An agent asked to run something later. Answered with `Command::Delegated`, as a delegation
    /// is: both answer a call its MCP server holds open.
    Schedule {
        request: u64,
        parent: SessionId,
        ask: crate::schedule::ScheduleAsk,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::Agent;
    use crate::run::RunStatus;

    fn round_trip<T>(value: &T) -> T
    where
        T: Serialize + for<'de> Deserialize<'de>,
    {
        serde_json::from_str(&serde_json::to_string(value).unwrap()).unwrap()
    }

    #[test]
    fn commands_survive_json() {
        let cmds = [
            Command::OpenStructured {
                id: SessionId(1),
                launch: Launch::new(Agent::Claude, "/tmp/x"),
                prompt: Some(Prompt::text("hi")),
                journal: Some("thread-4".into()),
                delegate: true,
            },
            Command::Delegated {
                request: 3,
                ok: true,
                text: "Done.".into(),
            },
            Command::Send {
                id: SessionId(1),
                prompt: Prompt {
                    text: "look".into(),
                    images: vec![PathBuf::from("/tmp/a.png")],
                },
            },
            Command::Interrupt { id: SessionId(1) },
            Command::StopTask {
                id: SessionId(1),
                task: "b1".into(),
            },
            Command::TaskOutput {
                id: SessionId(1),
                task: "b1".into(),
            },
            Command::Approve {
                id: SessionId(1),
                request: "r1".into(),
                answer: Answer::AllowAlways,
                answers: vec![("Which one?".into(), "The first".into())],
            },
            Command::LoadJournal {
                id: SessionId(1),
                journal: "thread-4".into(),
            },
            Command::TrimJournal {
                journal: "thread-4".into(),
                keep: 2,
            },
            Command::CopyJournal {
                from: "thread-4".into(),
                to: "thread-9".into(),
                keep: 2,
            },
            Command::MakeDir {
                path: PathBuf::from("/tmp/new"),
            },
            Command::SearchJournals {
                request: 7,
                query: "login".into(),
                journals: vec![(4, "thread-4".into())],
            },
            Command::Configure {
                id: SessionId(1),
                launch: Launch::new(Agent::Claude, "/w"),
            },
            Command::LoadState,
            Command::SaveState {
                state: Box::default(),
            },
            Command::LoadAgents,
            Command::ListResumable {
                agent: Agent::Codex,
                cwd: PathBuf::from("/w"),
            },
            Command::Clone {
                request: 3,
                url: "https://github.com/a/b".into(),
                parent: PathBuf::from("/w"),
                name: "b".into(),
                here: false,
            },
            Command::OpenTerminal {
                id: SessionId(2),
                cwd: PathBuf::new(),
                cols: 80,
                rows: 24,
                run: Some(Launch::new(Agent::Codex, "/w")),
                prompt: Some("hi".into()),
                sign_in: None,
            },
            Command::WriteTerminal {
                id: SessionId(2),
                bytes: b"ls\r".to_vec(),
            },
            Command::ResizeTerminal {
                id: SessionId(2),
                cols: 100,
                rows: 30,
            },
            Command::Close { id: SessionId(2) },
            Command::OpenFile {
                path: PathBuf::from("/w/a.rs"),
                line: Some(3),
                col: None,
            },
            Command::RevealFile {
                path: PathBuf::from("/w/a.rs"),
            },
            Command::KeepAwake { on: true },
            Command::FindImage {
                id: SessionId(2),
                cwd: PathBuf::from("/w"),
                conversation: Some("c1".into()),
                n: 3,
            },
            Command::Folder(FolderCommand::Stage {
                cwd: PathBuf::from("/w"),
                path: "a.rs".into(),
                stage: true,
            }),
            Command::Folder(FolderCommand::Openers),
            Command::SetBackground {
                source: "C:/pics/sea.jpg".into(),
                effect: Effect::Dither,
            },
            Command::Shuffle {
                folder: "C:/pics".into(),
                skip: Some("sea.jpg".into()),
                effect: Effect::None,
            },
            Command::Usage(UsageCommand::Live {
                agent: Agent::Claude,
            }),
            Command::Usage(UsageCommand::Local {
                provider: "codex".into(),
            }),
            Command::Resources,
            Command::Servers,
            Command::StopServer { pid: 7 },
            Command::Snapshots { on: true },
            Command::Skills(SkillCommand::Write {
                cwd: PathBuf::from("/w"),
                scope: crate::agents::SkillScope::Project,
                kind: crate::agents::SkillKind::Skill,
                name: "fix".into(),
                content: "---
---
"
                .into(),
                replaces: Some((crate::agents::SkillScope::User, "old".into())),
            }),
            Command::Update(UpdateCommand::Install),
            Command::AgentUpdate(AgentUpdateCommand::Revert {
                agent: Agent::Claude,
                version: "2.1.314".into(),
            }),
        ];
        for cmd in &cmds {
            assert_eq!(&round_trip(cmd), cmd);
        }
    }

    #[test]
    fn events_survive_json() {
        let events = [
            Event::Run {
                id: SessionId(1),
                event: RunEvent::Text { text: "hi".into() },
            },
            Event::Run {
                id: SessionId(1),
                event: RunEvent::Background {
                    tasks: vec![crate::Task {
                        id: "b1".into(),
                        kind: crate::TaskKind::Command,
                        label: "Dev server".into(),
                        tool: Some("tb".into()),
                    }],
                },
            },
            Event::Run {
                id: SessionId(1),
                event: RunEvent::TaskOutput {
                    task: "b1".into(),
                    output: "ready".into(),
                    truncated: false,
                },
            },
            Event::Run {
                id: SessionId(1),
                event: RunEvent::Finished {
                    status: RunStatus::Done,
                    ms: 2000,
                    text: "hi".into(),
                    error: None,
                },
            },
            Event::TerminalOutput {
                id: SessionId(2),
                bytes: vec![0x1b, b'[', b'm'],
            },
            Event::TerminalExit {
                id: SessionId(2),
                code: 0,
            },
            Event::TerminalConversation {
                id: SessionId(2),
                resume: "019a-rollout".into(),
            },
            Event::TerminalAgent {
                id: SessionId(2),
                agent: Some(Agent::Codex),
                model: Some("gpt-5.5".into()),
            },
            Event::AgentState {
                id: SessionId(2),
                state: AgentState::Waiting,
            },
            Event::ImageFound {
                id: SessionId(2),
                n: 3,
                path: Some(PathBuf::from("/c/3.png")),
            },
            Event::AgentActivity {
                id: SessionId(2),
                doing: Some("Edit sync.rs".into()),
                subs: vec![SubAgent {
                    id: "t1".into(),
                    label: "Find the bug".into(),
                    started: 1,
                }],
            },
            Event::Failed {
                id: SessionId(3),
                message: "no shell".into(),
            },
            Event::Found {
                request: 7,
                hits: vec![(4, "...the login form...".into())],
            },
            Event::Journal {
                id: SessionId(1),
                entries: vec![
                    Entry::Prompt {
                        prompt: Prompt::text("hi"),
                        at: None,
                    },
                    Entry::Answer {
                        request: "r1".into(),
                        answer: Answer::Deny,
                        answers: Vec::new(),
                    },
                ],
            },
            Event::CloneProgress {
                request: 3,
                line: "Receiving objects: 5%".into(),
            },
            Event::Cloned {
                request: 3,
                result: Err("no such repo".into()),
            },
            Event::Folder(FolderEvent::Dir {
                path: PathBuf::from("/w"),
                entries: Ok(vec![crate::folder::DirEntry {
                    name: "src".into(),
                    dir: true,
                }]),
            }),
            Event::Folder(FolderEvent::Git {
                cwd: PathBuf::from("/w"),
                status: Default::default(),
            }),
            Event::Usage(UsageEvent::StatusLine {
                id: SessionId(2),
                report: crate::usage::StatusReport {
                    model: Some("Opus 5.5".into()),
                    model_id: None,
                    windows: vec![crate::usage::LiveBar {
                        id: "five_hour".into(),
                        percent: 12.0,
                        ..Default::default()
                    }],
                },
            }),
            Event::Skills(SkillEvent::Read {
                scope: crate::agents::SkillScope::User,
                name: "fix".into(),
                content: Err("gone".into()),
            }),
            Event::Update(UpdateEvent::Checked {
                release: Some(crate::update::Release {
                    version: "0.22.0".into(),
                    notes: "- New".into(),
                }),
            }),
            Event::Update(UpdateEvent::Step {
                step: crate::update::Step::Downloading { percent: Some(40) },
            }),
            Event::AgentUpdate(AgentUpdateEvent::Found {
                agent: Agent::Codex,
                install: crate::agent_update::Install {
                    version: Some("0.164.0".into()),
                    how: crate::agent_update::How::Standalone,
                    command: "codex update".into(),
                    latest: Some("0.166.0".into()),
                    held: false,
                },
            }),
            Event::AgentUpdate(AgentUpdateEvent::Done {
                agent: Agent::Claude,
                outcome: crate::agent_update::Outcome::Updated {
                    from: "2.1.314".into(),
                    to: "2.1.316".into(),
                },
            }),
            Event::Resources(Resources {
                sessions: vec![(
                    SessionId(3),
                    crate::resources::Load {
                        cpu: 2.5,
                        memory: 400 << 20,
                        processes: 4,
                        ..Default::default()
                    },
                )],
                machine_cpu: 31.0,
                ..Default::default()
            }),
            Event::Strain(crate::resources::Strain {
                memory: Some(1 << 30),
                ..Default::default()
            }),
        ];
        for event in &events {
            assert_eq!(&round_trip(event), event);
        }
    }

    #[test]
    fn tags_are_camel_case() {
        let json = serde_json::to_string(&Command::OpenTerminal {
            id: SessionId(7),
            cwd: PathBuf::new(),
            cols: 1,
            rows: 1,
            run: None,
            prompt: None,
            sign_in: None,
        })
        .unwrap();
        assert!(json.contains(r#""type":"openTerminal""#), "{json}");
        assert!(json.contains(r#""id":7"#), "{json}");
    }
}
