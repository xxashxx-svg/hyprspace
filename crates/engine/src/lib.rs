//! The engine: sessions, PTYs, git, providers, usage and persistence, with no UI. It runs
//! in-process on its own tokio runtime, and the UI reaches it only through the typed channel in
//! `hyprspace-proto` (docs/internals/overview.md).
//!
//! The library modules (git, usage, skills...) were copied from the Tauri app's Rust and are
//! called directly for now; each gains a command in proto when the UI first needs it.

mod agent_update;
mod awake;
mod background;
mod backstop;
pub mod delegate;
pub mod env;
mod folder;
pub mod git;
pub mod hooks;
mod images;
pub mod journal;
mod legacy;
mod mcp;
mod open;
mod peers;
pub mod persist;
mod phone;
pub mod providers;
pub mod pty;
mod requests;
mod resources;
mod running;
mod search;
mod secret;
mod servers;
pub mod sessions;
mod shelf;
mod sidebar_art;
pub mod skills;
mod snapshot;
mod strain;
pub mod terminal;
mod update;
pub mod usage;
mod util;
mod watch;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::StreamExt;
use futures::channel::mpsc::{self, UnboundedReceiver, UnboundedSender};
use futures::channel::oneshot;
use futures::future::{Either, select};
use hyprspace_harness::{Emit, Session};
use hyprspace_proto::{Client, Command, Entry, Event, Events, RunEvent, SessionId};
use tokio::runtime::Runtime;
use tokio::task::block_in_place;

use folder::Folders;
use journal::Journal;
use peers::Peers;
use persist::Store;
use phone::Phone;
use pty::PtyManager;
use requests::Requests;
use terminal::Terminals;

pub use util::home_dir;

/// The running engine. The app keeps it only to shut it down; everything else goes through the
/// `Client`.
pub struct Engine {
    terminals: Terminals,
    #[cfg(test)]
    ptys: PtyManager,
    runtime: Mutex<Option<Runtime>>,
    /// Stops the command loop, and hears back once it has.
    quit: Mutex<Option<(oneshot::Sender<()>, oneshot::Receiver<()>)>>,
}

impl Engine {
    /// Starts the engine with its state in `persist::state_dir()` and returns it with the UI's
    /// two ends of the channel.
    pub fn start() -> std::io::Result<(Engine, Client, Events)> {
        update::sweep();
        let dir = persist::state_dir();
        hyprspace_harness::protocol::log_to(dir.join("protocol.log"));
        Self::start_in(dir)
    }

    /// Starts the engine with its saved state and journals under `dir`.
    pub fn start_in(dir: PathBuf) -> std::io::Result<(Engine, Client, Events)> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("engine")
            .enable_all()
            .build()?;
        let store = Store::open(dir.clone())?;
        let (cmd_tx, cmd_rx) = mpsc::unbounded();
        // everything the engine says passes the phone bridge on its way to the UI
        let (event_tx, said) = mpsc::unbounded();
        let (ui_tx, events) = mpsc::unbounded();
        let ptys = PtyManager::default();
        let folders = Folders::new(dir.clone());
        let peers = Peers::new(ui_tx.clone(), &dir);
        let phone = Phone::new(ui_tx.clone(), ptys.clone(), folders.clone(), dir);
        runtime.spawn(tap(said, ui_tx, phone.clone()));
        let terminals = Terminals::new(ptys.clone(), event_tx.clone());
        strain::watch(event_tx.clone());
        let (stop, stopped) = oneshot::channel();
        let (served, done) = oneshot::channel();
        let serving = serve(
            cmd_rx,
            stopped,
            event_tx,
            terminals.clone(),
            store,
            phone,
            folders,
            peers.clone(),
        );
        runtime.spawn(async move {
            serving.await;
            let _ = served.send(());
        });
        runtime.spawn(async move { peers.start() });
        let engine = Engine {
            terminals,
            #[cfg(test)]
            ptys,
            runtime: Mutex::new(Some(runtime)),
            quit: Mutex::new(Some((stop, done))),
        };
        Ok((engine, Client::new(cmd_tx), events))
    }

    /// Kill every session. Call on app quit: ConPTY hosts orphan otherwise, and dropping the
    /// runtime drops each structured session, whose CLI is killed on drop.
    /// The state the UI saved last is written first, so a quit right after a save keeps it.
    pub fn shutdown(&self) {
        let runtime = self
            .runtime
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let quit = self.quit.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let (Some(rt), Some((stop, done))) = (&runtime, quit) {
            let _ = stop.send(());
            let _ = rt.block_on(async { tokio::time::timeout(Duration::from_secs(2), done).await });
        }
        self.terminals.shutdown();
        if let Some(rt) = runtime {
            rt.shutdown_timeout(Duration::from_secs(1));
        }
    }
}

type Say = Arc<dyn Fn(RunEvent) + Send + Sync>;

/// A live structured session and the journal it writes to, if any.
struct Live {
    session: Session,
    journal: Option<Arc<Journal>>,
    say: Say,
    queue: UnboundedSender<Ask>,
}

enum Ask {
    Prompt(hyprspace_proto::Prompt),
    Interrupt,
}

/// What a session's queue needs besides its handle: the run slot and folder it shares with the
/// session's events, and what Stop's backstop needs to end a stuck session.
struct Shared {
    run: Arc<Mutex<Option<String>>>,
    cwd: Arc<Mutex<PathBuf>>,
    ended: Arc<AtomicU64>,
    say: Say,
    agent: hyprspace_proto::Agent,
}

/// Hands a session its prompts and interrupts in order. A prompt that starts a run, not one that
/// steers it, waits for a snapshot of the folder on the blocking pool first, so the run's changes
/// can be listed and undone.
fn queue(session: &Session, shared: Shared) -> UnboundedSender<Ask> {
    let (handle, task) = (session.handle(), session.abort_handle());
    let Shared {
        run,
        cwd,
        ended,
        say,
        agent,
    } = shared;
    let (tx, mut rx) = mpsc::unbounded::<Ask>();
    tokio::spawn(async move {
        let mut since = Instant::now();
        while let Some(ask) = rx.next().await {
            let prompt = match ask {
                Ask::Prompt(p) => p,
                Ask::Interrupt => {
                    handle.interrupt();
                    if lock(&run).is_some() {
                        let stopped = backstop::Stopped {
                            run: run.clone(),
                            ended: ended.clone(),
                            seen: ended.load(Ordering::SeqCst),
                            since,
                        };
                        let watch = backstop::watch(
                            backstop::WAIT,
                            stopped,
                            task.clone(),
                            say.clone(),
                            agent,
                        );
                        tokio::spawn(watch);
                    }
                    continue;
                }
            };
            if lock(&run).is_none() {
                since = Instant::now();
                let folder = lock(&cwd).clone();
                let tree = tokio::task::spawn_blocking(move || git::snapshot(&folder))
                    .await
                    .ok()
                    .flatten();
                // empty outside a repo, so the run's steers don't try again
                *lock(&run) = Some(tree.unwrap_or_default());
            }
            handle.send(prompt);
        }
    });
    tx
}

/// Each live session's shell or CLI, for walking down to everything it started.
fn roots(terminals: &Terminals, structured: &HashMap<SessionId, Live>) -> Vec<(SessionId, u32)> {
    let mut roots = terminals.ptys().pids();
    roots.extend(
        structured
            .iter()
            .filter(|(_, live)| !live.session.is_closed())
            .filter_map(|(id, live)| Some((*id, live.session.pid()?))),
    );
    roots
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Live {
    fn record(&self, entry: Entry) {
        if let Some(j) = &self.journal {
            j.record(entry);
        }
    }

    fn send(&self, prompt: hyprspace_proto::Prompt) {
        let _ = self.queue.unbounded_send(Ask::Prompt(prompt));
    }
}

/// Hands each event to the phone bridge, then to the UI.
async fn tap(mut said: UnboundedReceiver<Event>, ui: UnboundedSender<Event>, phone: Phone) {
    while let Some(event) = said.next().await {
        phone.tap(&event);
        if ui.unbounded_send(event).is_err() {
            break;
        }
    }
}

// One command at a time, in order. PTY calls block briefly (a write into a full pipe, a resize),
// so they run under `block_in_place`: keystrokes keep their order and structured sessions keep
// moving on the other worker. A structured session is a harness task; its commands only queue.
#[allow(clippy::too_many_arguments)]
async fn serve(
    mut rx: UnboundedReceiver<Command>,
    mut stop: oneshot::Receiver<()>,
    tx: UnboundedSender<Event>,
    terminals: Terminals,
    store: Store,
    phone: Phone,
    folders: Folders,
    peers: Peers,
) {
    let journals = store.dir().join("journals");
    let state_dir = store.dir().to_path_buf();
    let searching = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let requests = Requests::new(store, tx.clone());
    let delegates = delegate::Delegates::new(&state_dir);
    let mut structured: HashMap<SessionId, Live> = HashMap::new();
    let sampler = Arc::new(Mutex::new(resources::Sampler::new()));
    let mut held = None;
    loop {
        let next = match held.take() {
            Some(cmd) => Some(Some(cmd)),
            None => match select(&mut stop, rx.next()).await {
                Either::Left(_) => None,
                Either::Right((cmd, _)) => Some(cmd),
            },
        };
        let Some(cmd) = next else {
            delegates.shutdown();
            save_last(&mut rx, &requests);
            return;
        };
        let Some(cmd) = cmd else {
            delegates.shutdown();
            return;
        };
        let Some(cmd) = peers.route(cmd) else {
            continue;
        };
        match cmd {
            Command::OpenStructured {
                id,
                mut launch,
                prompt,
                journal,
                delegate,
            } => {
                providers::concrete(&mut launch);
                // the old session's CLI dies with it, before the new one starts
                structured.remove(&id);
                delegates.close(id);
                let mcp = delegate.then(|| delegates.mcp(id, &tx)).flatten();
                let agent = launch.agent;
                let journal = journal.map(|name| {
                    let j = Arc::new(Journal::open(&journal::path(&journals, &name)));
                    phone.journal_opened(&name, &j);
                    j
                });
                let events = tx.clone();
                let record = journal.clone();
                let requests = delegates.clone();
                let say: Say = Arc::new(move |event| {
                    if matches!(event, RunEvent::Finished { .. } | RunEvent::Failed { .. }) {
                        requests.finish(id);
                    }
                    if let Some(j) = record.as_ref().filter(|_| {
                        !matches!(
                            event,
                            RunEvent::Commands { .. }
                                | RunEvent::Compacting
                                | RunEvent::Background { .. }
                                | RunEvent::TaskOutput { .. }
                                | RunEvent::ToolOutput { .. }
                        )
                    }) {
                        j.record(Entry::Run {
                            event: event.clone(),
                        });
                    }
                    let _ = events.unbounded_send(Event::Run { id, event });
                });
                let run = Arc::new(Mutex::new(None::<String>));
                let cwd = Arc::new(Mutex::new(launch.cwd.clone()));
                let ended = Arc::new(AtomicU64::new(0));
                let emit: Emit = {
                    let (say, run, cwd) = (say.clone(), run.clone(), cwd.clone());
                    let ended = ended.clone();
                    let pool = tokio::runtime::Handle::current();
                    Box::new(move |event| {
                        if let RunEvent::Started { cwd: started, .. } = &event {
                            *lock(&cwd) = started.clone();
                        }
                        let finished = matches!(event, RunEvent::Finished { .. });
                        if finished {
                            ended.fetch_add(1, Ordering::SeqCst);
                        }
                        say(event);
                        if finished
                            && let Some(before) = lock(&run).take().filter(|b| !b.is_empty())
                        {
                            let (say, folder) = (say.clone(), lock(&cwd).clone());
                            pool.spawn_blocking(move || {
                                if let Some((after, files)) = git::run_changes(&folder, &before)
                                    && !files.is_empty()
                                {
                                    say(RunEvent::Changes {
                                        before,
                                        after,
                                        files,
                                    });
                                }
                            });
                        }
                    })
                };
                block_in_place(|| shelf::restore(&state_dir, &launch.cwd));
                let started =
                    block_in_place(|| hyprspace_harness::with_mcp(agent, mcp).start(launch, emit));
                match started {
                    Ok(session) => {
                        let shared = Shared {
                            run,
                            cwd,
                            ended,
                            say: say.clone(),
                            agent,
                        };
                        let queue = queue(&session, shared);
                        let live = Live {
                            session,
                            journal,
                            say,
                            queue,
                        };
                        if let Some(prompt) = prompt {
                            live.record(Entry::Prompt {
                                prompt: prompt.clone(),
                                at: Some(util::now_ms()),
                            });
                            live.send(prompt);
                        }
                        structured.retain(|_, s| !s.session.is_closed());
                        structured.insert(id, live);
                    }
                    Err(e) => {
                        let _ = tx.unbounded_send(Event::Failed {
                            id,
                            message: format!("Could not start {}: {e}", agent.name()),
                        });
                    }
                }
            }
            Command::Send { id, prompt } => match structured.get(&id) {
                Some(live) => {
                    live.record(Entry::Prompt {
                        prompt: prompt.clone(),
                        at: Some(util::now_ms()),
                    });
                    live.send(prompt);
                }
                None => {
                    let _ = tx.unbounded_send(Event::Failed {
                        id,
                        message: "This session has ended. Start a new one.".into(),
                    });
                }
            },
            Command::Undo {
                id,
                cwd,
                before,
                after,
                files,
            } => {
                let say = structured.get(&id).map(|live| live.say.clone());
                let events = tx.clone();
                tokio::task::spawn_blocking(move || {
                    let result = git::undo_run(&cwd, &before, &after, &files);
                    let event = RunEvent::Undone { before, result };
                    match say {
                        Some(say) => say(event),
                        None => {
                            let _ = events.unbounded_send(Event::Run { id, event });
                        }
                    }
                });
            }
            Command::Interrupt { id } => {
                if let Some(live) = structured.get(&id) {
                    let _ = live.queue.unbounded_send(Ask::Interrupt);
                }
            }
            Command::StopTask { id, task } => {
                if let Some(live) = structured.get(&id) {
                    live.session.stop_task(task);
                }
            }
            Command::TaskOutput { id, task } => {
                if let Some(live) = structured.get(&id) {
                    live.session.task_output(task);
                }
            }
            Command::Configure { id, mut launch } => {
                providers::concrete(&mut launch);
                if let Some(live) = structured.get(&id) {
                    live.session.configure(launch);
                }
            }
            Command::Approve {
                id,
                request,
                answer,
                answers,
            } => {
                if let Some(live) = structured.get(&id) {
                    live.record(Entry::Answer {
                        request: request.clone(),
                        answer,
                        answers: answers.clone(),
                    });
                    live.session.answer(request, answer, answers);
                }
            }
            Command::ImportHistory {
                journal,
                conversation,
            } => {
                let file = journal::path(&journals, &journal);
                block_in_place(|| journal::import(&file, &conversation));
            }
            Command::LoadJournal { id, journal } => {
                let file = journal::path(&journals, &journal);
                let events = tx.clone();
                tokio::task::spawn_blocking(move || {
                    let entries = journal::load(&file);
                    let _ = events.unbounded_send(Event::Journal { id, entries });
                });
            }
            Command::ExportThread {
                thread,
                journal,
                title,
            } => {
                let file = journal::path(&journals, &journal);
                let events = tx.clone();
                tokio::task::spawn_blocking(move || {
                    let text = journal::markdown(&title, &journal::load(&file));
                    let dir = std::env::temp_dir().join(hyprspace_proto::wire::THREAD_EXPORTS);
                    let path = dir.join(format!("{journal}.md"));
                    let written = std::fs::create_dir_all(&dir)
                        .and_then(|_| std::fs::write(&path, text))
                        .is_ok();
                    let _ = events.unbounded_send(Event::ThreadExported {
                        thread,
                        path: written.then_some(path),
                    });
                });
            }
            Command::TrimJournal { journal, keep } => {
                let file = journal::path(&journals, &journal);
                block_in_place(|| journal::trim(&file, keep));
            }
            Command::SearchJournals {
                request,
                query,
                journals: names,
            } => {
                use std::sync::atomic::Ordering;
                searching.store(request, Ordering::Relaxed);
                let (searching, dir, events) = (searching.clone(), journals.clone(), tx.clone());
                tokio::task::spawn_blocking(move || {
                    let query = query.to_lowercase();
                    let mut hits = Vec::new();
                    for (thread, name) in names {
                        if searching.load(Ordering::Relaxed) != request {
                            return;
                        }
                        if let Some(line) = journal::search(&journal::path(&dir, &name), &query) {
                            hits.push((thread, line));
                        }
                    }
                    let _ = events.unbounded_send(Event::Found { request, hits });
                });
            }
            Command::CopyJournal { from, to, keep } => {
                let (from, to) = (
                    journal::path(&journals, &from),
                    journal::path(&journals, &to),
                );
                block_in_place(|| journal::copy(&from, &to, keep));
            }
            Command::LoadState => requests.load_state(),
            Command::SaveState { mut state } => {
                // one click can save several times in a row, and only the newest matters
                loop {
                    match rx.try_recv() {
                        Ok(Command::SaveState { state: newer }) => state = newer,
                        Ok(other) => {
                            held = Some(other);
                            break;
                        }
                        Err(_) => break,
                    }
                }
                block_in_place(|| requests.save_state(&state));
            }
            Command::LoadAgents => {
                requests.load_agents();
                requests.list_commands();
            }
            Command::ListResumable { agent, cwd } => requests.list_resumable(agent, cwd),
            Command::Clone {
                request,
                url,
                parent,
                name,
                here,
            } => requests.clone_repo(request, url, parent, name, here),
            Command::NewProject { request, path } => requests.new_project(request, path),
            Command::OpenTerminal {
                id,
                cwd,
                cols,
                rows,
                mut run,
                prompt,
                sign_in,
            } => {
                if let Some(launch) = run.as_mut() {
                    providers::concrete(launch);
                }
                // before the shell starts, so the bridge keeps its first output too
                phone.opened_terminal(id, cols, rows);
                let opened = block_in_place(|| {
                    shelf::restore(&state_dir, &cwd);
                    terminals.open(id, cwd, (cols, rows), run, prompt, sign_in)
                });
                if let Err(e) = opened {
                    let _ = tx.unbounded_send(Event::Failed {
                        id,
                        message: format!("Could not start the shell: {e}"),
                    });
                }
            }
            Command::WriteTerminal { id, bytes } => {
                terminals.ptys().write(id, &bytes);
            }
            Command::ResizeTerminal { id, cols, rows } => {
                if phone.resize(id, cols, rows) {
                    let _ = block_in_place(|| terminals.ptys().resize(id, cols, rows));
                }
            }
            Command::Close { id } => {
                delegates.close(id);
                // dropping the session kills its CLI
                structured.remove(&id);
                terminals.close(id);
            }
            Command::Title {
                thread,
                agent,
                cwd,
                model,
                text,
                previous,
            } => {
                let tx = tx.clone();
                tokio::spawn(async move {
                    let title =
                        hyprspace_harness::title(agent, &cwd, model, &text, previous.as_deref())
                            .await;
                    let _ = tx.unbounded_send(Event::Title { thread, title });
                });
            }
            Command::FindImage {
                id,
                cwd,
                conversation,
                n,
            } => {
                let events = tx.clone();
                tokio::task::spawn_blocking(move || {
                    let path =
                        images::find(&crate::util::home_dir(), &cwd, conversation.as_deref(), n);
                    let _ = events.unbounded_send(Event::ImageFound { id, n, path });
                });
            }
            Command::OpenFile { path, line, col } => {
                tokio::task::spawn_blocking(move || {
                    // the UI only offers files it saw on disk; a race with a delete is not worth
                    // a message
                    let _ = open::open_file(&path, line, col);
                });
            }
            Command::KeepAwake { on } => awake::set(on),
            Command::RevealFile { path } => {
                tokio::task::spawn_blocking(move || {
                    let _ = open::reveal(&path);
                });
            }
            Command::Folder(cmd) => folders.handle(cmd, tx.clone()),
            Command::MakeDir { path } => {
                let tx = tx.clone();
                tokio::task::spawn_blocking(move || {
                    let entries = folder::make_dir(&path);
                    let _ = tx.unbounded_send(Event::Folder(
                        hyprspace_proto::folder::FolderEvent::Dir { path, entries },
                    ));
                });
            }
            Command::SetBackground { source, effect } => {
                let tx = tx.clone();
                tokio::task::spawn_blocking(move || {
                    let dir = persist::state_dir().join("backgrounds");
                    let _ = tx
                        .unbounded_send(Event::Background(background::set(&dir, &source, effect)));
                });
            }
            Command::SetBuiltIn {
                name,
                bytes,
                effect,
            } => {
                let tx = tx.clone();
                tokio::task::spawn_blocking(move || {
                    let dir = persist::state_dir().join("backgrounds");
                    let _ = tx.unbounded_send(Event::Background(background::set_bytes(
                        &dir, &name, &bytes, effect,
                    )));
                });
            }
            Command::SetSidebarArt { source } => {
                let tx = tx.clone();
                tokio::task::spawn_blocking(move || {
                    let dir = persist::state_dir().join("sidebar");
                    let drawn = sidebar_art::set(&dir, source.as_deref());
                    let _ = tx.unbounded_send(Event::SidebarArt(drawn));
                });
            }
            Command::Restyle { background, effect } => {
                let tx = tx.clone();
                tokio::task::spawn_blocking(move || {
                    let dir = persist::state_dir().join("backgrounds");
                    let _ = tx.unbounded_send(Event::Background(background::restyle(
                        &dir, background, effect,
                    )));
                });
            }
            Command::Shuffle {
                folder,
                skip,
                effect,
            } => {
                let tx = tx.clone();
                tokio::task::spawn_blocking(move || {
                    let dir = persist::state_dir().join("backgrounds");
                    let _ = tx.unbounded_send(Event::Background(background::shuffle(
                        &dir,
                        &folder,
                        skip.as_deref(),
                        effect,
                    )));
                });
            }
            Command::Usage(cmd) => usage::handle(cmd, tx.clone()),
            Command::Skills(cmd) => skills::handle(cmd, tx.clone()),
            Command::Mcp(cmd) => mcp::handle(cmd, tx.clone()),
            Command::Resources => {
                let roots = roots(&terminals, &structured);
                let (sampler, tx) = (sampler.clone(), tx.clone());
                tokio::task::spawn_blocking(move || {
                    let reading = lock(&sampler).read(&roots);
                    let _ = tx.unbounded_send(Event::Resources(reading));
                });
            }
            Command::Servers => {
                let (roots, tx) = (roots(&terminals, &structured), tx.clone());
                tokio::task::spawn_blocking(move || {
                    let _ = tx.unbounded_send(Event::Servers(servers::read(&roots)));
                });
            }
            Command::StopServer { pid } => {
                let (roots, tx) = (roots(&terminals, &structured), tx.clone());
                tokio::task::spawn_blocking(move || {
                    servers::stop(pid, &roots);
                    let _ = tx.unbounded_send(Event::Servers(servers::read(&roots)));
                });
            }
            Command::Snapshots { on } => snapshot::set(on, tx.clone()),
            Command::Update(cmd) => update::handle(cmd, tx.clone()),
            Command::AgentUpdate(cmd) => agent_update::handle(cmd, tx.clone()),
            Command::Phone(cmd) => phone.command(cmd),
            Command::Peer(cmd) => peers.command(cmd),
            Command::Delegated { request, ok, text } => delegates.answer(request, ok, text),
        }
    }
}

// at quit only the newest state matters; anything else queued would start work that dies at once
fn save_last(rx: &mut UnboundedReceiver<Command>, requests: &Requests) {
    rx.close();
    let mut last = None;
    while let Ok(cmd) = rx.try_recv() {
        if let Command::SaveState { state } = cmd {
            last = Some(state);
        }
    }
    if let Some(state) = last {
        block_in_place(|| requests.save_state(&state));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Moves engine events onto a std channel so the test can wait with a timeout.
    fn forward(mut events: Events) -> std::sync::mpsc::Receiver<Event> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            while let Some(e) = futures::executor::block_on(events.next()) {
                if tx.send(e).is_err() {
                    break;
                }
            }
        });
        rx
    }

    #[test]
    fn a_terminal_opens_streams_and_closes_through_the_channel() {
        let dir = tempfile::tempdir().unwrap();
        let (engine, client, events) = Engine::start_in(dir.path().into()).unwrap();
        let events = forward(events);
        let id = SessionId(1);
        let wait = Duration::from_secs(30);
        client.send(Command::OpenTerminal {
            id,
            cwd: std::env::temp_dir(),
            cols: 80,
            rows: 24,
            run: None,
            prompt: None,
            sign_in: None,
        });
        // any shell prints something on start: a prompt, a banner, or a cursor query
        match events.recv_timeout(wait).unwrap() {
            Event::TerminalOutput { id: got, bytes } => {
                assert_eq!(got, id);
                assert!(!bytes.is_empty());
            }
            other => panic!("unexpected {other:?}"),
        }
        client.send(Command::WriteTerminal {
            id,
            bytes: b"x".to_vec(),
        });
        client.send(Command::ResizeTerminal {
            id,
            cols: 100,
            rows: 30,
        });
        client.send(Command::Close { id });
        loop {
            match events.recv_timeout(wait).unwrap() {
                Event::TerminalExit { id: got, .. } => {
                    assert_eq!(got, id);
                    break;
                }
                Event::TerminalOutput { .. } => {}
                other => panic!("unexpected {other:?}"),
            }
        }
        assert!(engine.ptys.is_empty());
        engine.shutdown();
    }

    #[test]
    fn a_prompt_for_a_closed_session_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let (engine, client, events) = Engine::start_in(dir.path().into()).unwrap();
        let events = forward(events);
        client.send(Command::Send {
            id: SessionId(9),
            prompt: hyprspace_proto::Prompt::text("hi"),
        });
        // commands for a session that is gone are not errors
        client.send(Command::Interrupt { id: SessionId(9) });
        match events.recv_timeout(Duration::from_secs(10)).unwrap() {
            Event::Failed { id, message } => {
                assert_eq!(id, SessionId(9));
                assert!(message.contains("ended"), "{message}");
            }
            other => panic!("unexpected {other:?}"),
        }
        engine.shutdown();
    }

    #[test]
    fn state_and_journals_come_back_through_the_channel() {
        use hyprspace_proto::{AppState, Prompt};
        let dir = tempfile::tempdir().unwrap();
        let wait = Duration::from_secs(10);
        let mut state = AppState::default();
        state.take_id();
        {
            let (engine, client, events) = Engine::start_in(dir.path().into()).unwrap();
            let events = forward(events);
            client.send(Command::LoadState);
            match events.recv_timeout(wait).unwrap() {
                Event::State { state: s } => assert_eq!(*s, AppState::default()),
                other => panic!("unexpected {other:?}"),
            }
            client.send(Command::SaveState {
                state: Box::new(state.clone()),
            });
            let j = journal::Journal::open(&journal::path(&dir.path().join("journals"), "t-1"));
            j.record(Entry::Prompt {
                prompt: Prompt::text("hi"),
                at: None,
            });
            drop(j);
            client.send(Command::LoadJournal {
                id: SessionId(4),
                journal: "t-1".into(),
            });
            match events.recv_timeout(wait).unwrap() {
                Event::Journal { id, entries } => {
                    assert_eq!(id, SessionId(4));
                    assert_eq!(entries.len(), 1);
                }
                other => panic!("unexpected {other:?}"),
            }
            engine.shutdown();
        }
        let (engine, client, events) = Engine::start_in(dir.path().into()).unwrap();
        let events = forward(events);
        client.send(Command::LoadState);
        match events.recv_timeout(wait).unwrap() {
            Event::State { state: s } => assert_eq!(*s, state),
            other => panic!("unexpected {other:?}"),
        }
        engine.shutdown();
    }

    #[test]
    fn a_save_sent_just_before_quit_is_kept() {
        use hyprspace_proto::AppState;
        let dir = tempfile::tempdir().unwrap();
        let mut state = AppState::default();
        state.take_id();
        let (engine, client, events) = Engine::start_in(dir.path().into()).unwrap();
        let events = forward(events);
        client.send(Command::LoadState);
        events.recv_timeout(Duration::from_secs(10)).unwrap();
        client.send(Command::SaveState {
            state: Box::new(AppState::default()),
        });
        client.send(Command::SaveState {
            state: Box::new(state.clone()),
        });
        engine.shutdown();
        let (engine, client, events) = Engine::start_in(dir.path().into()).unwrap();
        let events = forward(events);
        client.send(Command::LoadState);
        match events.recv_timeout(Duration::from_secs(10)).unwrap() {
            Event::State { state: s } => assert_eq!(*s, state),
            other => panic!("unexpected {other:?}"),
        }
        engine.shutdown();
    }

    #[test]
    fn folder_requests_answer_through_the_channel() {
        use hyprspace_proto::{FolderCommand, FolderEvent};
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "hi\n").unwrap();
        let (engine, client, events) = Engine::start_in(dir.path().join("state")).unwrap();
        let events = forward(events);
        client.send(Command::Folder(FolderCommand::ReadFile {
            path: dir.path().join("a.txt"),
        }));
        match events.recv_timeout(Duration::from_secs(10)).unwrap() {
            Event::Folder(FolderEvent::File { text, .. }) => assert_eq!(text.unwrap(), "hi\n"),
            other => panic!("unexpected {other:?}"),
        }
        client.send(Command::Folder(FolderCommand::ListDir {
            path: dir.path().into(),
        }));
        match events.recv_timeout(Duration::from_secs(10)).unwrap() {
            Event::Folder(FolderEvent::Dir { entries, .. }) => {
                let names: Vec<_> = entries.unwrap().into_iter().map(|e| e.name).collect();
                assert_eq!(names, ["state", "a.txt"]);
            }
            other => panic!("unexpected {other:?}"),
        }
        engine.shutdown();
    }

    #[test]
    fn skills_and_usage_answer_through_the_channel() {
        use hyprspace_proto::agents::{SkillKind, SkillScope};
        use hyprspace_proto::{SkillCommand, SkillEvent, UsageCommand, UsageEvent};
        let dir = tempfile::tempdir().unwrap();
        let cwd = dir.path().join("proj");
        let (engine, client, events) = Engine::start_in(dir.path().join("state")).unwrap();
        let events = forward(events);
        let wait = Duration::from_secs(10);
        let project = |items: Vec<hyprspace_proto::agents::SkillItem>| -> Vec<String> {
            items
                .into_iter()
                .filter(|s| s.scope == SkillScope::Project)
                .map(|s| s.command)
                .collect()
        };
        let write = |name: &str, replaces: Option<(SkillScope, String)>| SkillCommand::Write {
            cwd: cwd.clone(),
            scope: SkillScope::Project,
            kind: SkillKind::Skill,
            name: name.into(),
            content: "---
description: Fixes
---
Fix it.
"
            .into(),
            replaces,
        };
        client.send(Command::Skills(write("fix", None)));
        match events.recv_timeout(wait).unwrap() {
            Event::Skills(SkillEvent::Done { error }) => assert_eq!(error, None),
            other => panic!("unexpected {other:?}"),
        }
        match events.recv_timeout(wait).unwrap() {
            Event::Skills(SkillEvent::List { items, .. }) => assert_eq!(project(items), ["/fix"]),
            other => panic!("unexpected {other:?}"),
        }
        // a rename writes the new one and removes the old
        client.send(Command::Skills(write(
            "mend",
            Some((SkillScope::Project, "fix".into())),
        )));
        let _ = events.recv_timeout(wait).unwrap();
        match events.recv_timeout(wait).unwrap() {
            Event::Skills(SkillEvent::List { items, .. }) => assert_eq!(project(items), ["/mend"]),
            other => panic!("unexpected {other:?}"),
        }
        client.send(Command::Skills(SkillCommand::Read {
            cwd: cwd.clone(),
            scope: SkillScope::Project,
            kind: SkillKind::Skill,
            name: "mend".into(),
        }));
        match events.recv_timeout(wait).unwrap() {
            Event::Skills(SkillEvent::Read { content, .. }) => {
                assert!(content.unwrap().contains("Fix it."))
            }
            other => panic!("unexpected {other:?}"),
        }
        client.send(Command::Usage(UsageCommand::Local {
            provider: "nobody".into(),
        }));
        match events.recv_timeout(wait).unwrap() {
            Event::Usage(UsageEvent::Local { provider, usage }) => {
                assert_eq!(provider, "nobody");
                assert_eq!(usage, None);
            }
            other => panic!("unexpected {other:?}"),
        }
        engine.shutdown();
    }

    #[test]
    fn a_broken_state_file_is_kept_and_replaced_by_the_default() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("state.json"), "{nope").unwrap();
        let (engine, client, events) = Engine::start_in(dir.path().into()).unwrap();
        let events = forward(events);
        client.send(Command::LoadState);
        match events.recv_timeout(Duration::from_secs(10)).unwrap() {
            Event::State { state } => assert_eq!(*state, hyprspace_proto::AppState::default()),
            other => panic!("unexpected {other:?}"),
        }
        engine.shutdown();
        let kept = std::fs::read_dir(dir.path()).unwrap().flatten().any(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("state.corrupt-")
        });
        assert!(kept);
    }
}
