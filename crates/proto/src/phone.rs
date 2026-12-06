// The phone: what a paired phone and the desktop say to each other over the bridge, and what
// the UI and the engine say about it. The engine runs the bridge (a TLS WebSocket the user
// switches on in Settings); the UI publishes the thread list as a `Board` and does what the
// phone asks the way a click would. The Android app in mobile/ mirrors these types, so a change
// here changes it too and moves `PROTOCOL`. Shape and reasons: docs/internals/phone.md.

use serde::{Deserialize, Serialize};

use crate::agents::{Agent, AgentInfo};
use crate::folder::{FolderCommand, FolderEvent};
use crate::run::{Answer, Permission, Prompt, Task};
use crate::state::{Entry, Scheme, Snooze};

/// Moves when a message changes shape, so an old phone is told to update rather than misread.
pub const PROTOCOL: u32 = 3;

/// The phone to the desktop, one JSON text frame each.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Up {
    /// The first message from a phone that paired before.
    Hello {
        token: String,
        device: String,
        protocol: u32,
        /// The app's version and the commit it was built from, "0.24.4 (5321b19)".
        #[serde(default)]
        app: String,
        /// Another computer rather than a phone.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        computer: bool,
    },
    /// The first message from a phone pairing now. The code from the desktop's QR or screen
    /// never travels: `proof` is HMAC-SHA256 keyed with the code over the certificate's
    /// fingerprint as the phone saw it, base64url. Someone in the middle shows another
    /// certificate, so their relay fails and they learn nothing they can use. Answered with
    /// `Welcome` carrying the phone's token, or `Denied`.
    Pair {
        proof: String,
        device: String,
        protocol: u32,
        #[serde(default)]
        app: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        computer: bool,
    },
    /// The phone forgot this computer: the computer forgets the phone too.
    Leave,
    /// Stream one thread: its transcript, or its terminal's screen. `tail` sends only the
    /// transcript's last whole prompts that fit in about that many bytes, and at least the last.
    Watch {
        thread: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tail: Option<u32>,
    },
    Unwatch {
        thread: u64,
    },
    /// Size the thread's terminal for the phone. The desktop keeps showing it, narrower, until
    /// someone types there; `Unfit` or leaving gives it back.
    Fit {
        thread: u64,
        cols: u16,
        rows: u16,
    },
    Unfit {
        thread: u64,
    },
    /// Keystrokes for a terminal thread, as the bytes a terminal would send.
    Keys {
        thread: u64,
        text: String,
    },
    /// Text for a terminal thread, sent as a paste when the program there asked for pastes.
    Paste {
        thread: u64,
        text: String,
    },
    /// Something the desktop does as if it was clicked there.
    Ask {
        ask: Ask,
    },
    Ping,
    /// A photo from the phone, base64. Answered with `Uploaded`, whose path a `Send` can carry.
    /// With a `name` it can be any file.
    Upload {
        id: u64,
        data: String,
        #[serde(default)]
        name: Option<String>,
    },
    /// The folders inside `path` on the computer, empty for the home folder. Answered with
    /// `Folders`.
    Folders {
        path: String,
    },
    /// An image or video a reply points at, to show it inline. Answered with `Fetched`.
    Fetch {
        id: u64,
        path: String,
    },
    /// From another computer: a terminal thread's raw output, the last 512 KB it printed and
    /// then everything as it comes, in `OUTPUT` frames. Its keystrokes go up in `INPUT` frames.
    Attach {
        thread: u64,
    },
    Detach {
        thread: u64,
    },
    /// From another computer: size the thread's terminal for it, both ways, until someone types
    /// at the host or it detaches.
    Size {
        thread: u64,
        cols: u16,
        rows: u16,
    },
    /// From another computer: a request about a folder on the host, answered with `Folder`.
    Folder {
        cmd: FolderCommand,
    },
}

/// Binary frames between computers: a kind, the thread as eight little-endian bytes, then the
/// bytes. `OUTPUT` frames come down through one deflate stream per connection.
pub const OUTPUT: u8 = 1;
pub const INPUT: u8 = 2;

pub fn frame(kind: u8, thread: u64, bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(9 + bytes.len());
    out.push(kind);
    out.extend_from_slice(&thread.to_le_bytes());
    out.extend_from_slice(bytes);
    out
}

pub fn unframe(frame: &[u8]) -> Option<(u8, u64, &[u8])> {
    let kind = *frame.first()?;
    let thread = u64::from_le_bytes(frame.get(1..9)?.try_into().ok()?);
    Some((kind, thread, &frame[9..]))
}

/// What the phone asks the desktop's UI to do. Each one goes through the same code as the
/// click it stands for, so the desktop shows it too.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Ask {
    /// A message to a structured thread.
    Send {
        thread: u64,
        text: String,
        /// Photos the phone uploaded, by the paths `Uploaded` gave back.
        #[serde(default)]
        images: Vec<String>,
    },
    Approve {
        thread: u64,
        request: String,
        answer: Answer,
        /// Answers to the questions an agent asked, by question.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        answers: Vec<(String, String)>,
    },
    Interrupt {
        thread: u64,
    },
    /// A new thread in `space`.
    New {
        space: u64,
        /// A folder to start in instead of `space`. It becomes a space if it isn't one yet.
        #[serde(default)]
        folder: Option<String>,
        start: NewThread,
        /// Answered with `Started` naming the new thread, so the asker can open it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request: Option<u64>,
    },
    /// Sets a structured thread's permission for its next message.
    Permission {
        thread: u64,
        permission: Permission,
    },
    Rename {
        thread: u64,
        title: String,
    },
    Snooze {
        thread: u64,
        until: Snooze,
    },
    /// Settles a thread, or brings it back.
    Settle {
        thread: u64,
        on: bool,
    },
    Pin {
        thread: u64,
        on: bool,
    },
    /// A new structured thread that carries on from `thread`, keeping its first `keep` prompts
    /// and their replies. `prompt` is the last kept prompt's words, which find it when the
    /// count has moved.
    Fork {
        thread: u64,
        keep: u32,
        #[serde(default)]
        prompt: String,
    },
    /// Names the thread again from what it's about, as the sidebar's Regenerate title does.
    Retitle {
        thread: u64,
    },
    /// Sets a structured thread's model and effort for its next message. Empty means the default.
    Model {
        thread: u64,
        model: String,
        effort: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        fast: bool,
    },
    /// Sends a queued message now, into the run. `index` finds it in the board's queue, and
    /// `text` makes sure it's still the one there.
    Steer {
        thread: u64,
        index: usize,
        text: String,
    },
    /// Drops a queued message, found as `Steer` finds it.
    Unqueue {
        thread: u64,
        index: usize,
        text: String,
    },
    /// Stops one of a structured thread's background tasks.
    StopTask {
        thread: u64,
        task: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewThread {
    /// None opens a plain shell.
    pub agent: Option<Agent>,
    /// Empty means the CLI's own default.
    pub model: String,
    pub effort: String,
    pub permission: Permission,
    /// Run the agent in a terminal session rather than a structured one.
    pub terminal: bool,
    pub prompt: String,
    /// Files another computer uploaded, by the paths `Uploaded` gave back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
}

/// The desktop to the phone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Down {
    /// The phone is in. `token` comes once, right after pairing, for the phone to keep.
    Welcome {
        desktop: String,
        version: String,
        token: Option<String>,
        /// Answering a pairing, the computer's own proof that it knows the code: HMAC-SHA256
        /// keyed with the code over "desktop " and the fingerprint. Someone posing as the
        /// computer can't make it.
        #[serde(default)]
        proof: Option<String>,
        /// The key other computers can dial this one by from any network, when it listens there.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        far: Option<String>,
    },
    /// The phone isn't let in. `message` is user-facing. With `forget`, the computer removed
    /// this phone, which forgets the computer in turn.
    Denied {
        message: String,
        #[serde(default)]
        forget: bool,
    },
    Board {
        board: Box<Board>,
    },
    /// A structured thread's journal. `reset` starts it over (the first batch after `Watch`);
    /// otherwise the entries follow the ones sent before. `before` counts the prompts a `tail`
    /// left out.
    Transcript {
        thread: u64,
        entries: Vec<Entry>,
        reset: bool,
        #[serde(default, skip_serializing_if = "is_zero")]
        before: u32,
    },
    Term {
        frame: TermFrame,
    },
    /// Something the phone asked for didn't happen. `message` is user-facing.
    Failed {
        thread: Option<u64>,
        message: String,
    },
    /// What a command sent from the phone said, which the desktop shows in the thread.
    Note {
        thread: u64,
        message: String,
    },
    /// The slash commands to offer, on connecting and whenever they change.
    Commands {
        list: Vec<Slash>,
    },
    Pong,
    Folders {
        path: String,
        parent: Option<String>,
        dirs: Vec<String>,
    },
    Uploaded {
        id: u64,
        path: Option<String>,
        error: Option<String>,
    },
    /// A `Fetch` answered: a `/media/` link on this port that serves the file for an hour, or
    /// why not.
    Fetched {
        id: u64,
        url: Option<String>,
        error: Option<String>,
    },
    /// The thread an `Ask::New` with a `request` made.
    Started {
        request: u64,
        thread: u64,
    },
    /// An attached terminal's shell exited.
    Exited {
        thread: u64,
        code: i32,
    },
    /// The host's answer to a `Folder` request.
    Folder {
        event: Box<FolderEvent>,
    },
    /// A terminal's output for an attached computer. It goes out as an `OUTPUT` frame, never
    /// as JSON.
    #[serde(skip)]
    Bytes {
        thread: u64,
        data: Vec<u8>,
    },
}

/// Everything the phone's home screen shows: the sidebar, what can start a thread, and the
/// colors to draw it in.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Board {
    pub spaces: Vec<BoardSpace>,
    /// In sidebar order within each space: highest rank first.
    pub threads: Vec<BoardThread>,
    pub agents: Vec<AgentInfo>,
    pub start: StartPrefs,
    pub theme: BoardTheme,
    /// Someone used this computer's keyboard or mouse in the last two minutes, so the phone holds
    /// back its notifications. The engine fills it in; the UI's board leaves it false.
    pub present: bool,
    /// Each agent's limits, as the usage meter last read them.
    pub usage: Vec<BoardUsage>,
    /// What the computer runs short of right now, for a warning on the phone.
    pub strain: crate::resources::Strain,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardUsage {
    pub agent: Agent,
    #[serde(default)]
    pub plan: Option<String>,
    #[serde(default)]
    pub bars: Vec<BoardBar>,
    /// Why the numbers are missing or old.
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BoardBar {
    pub label: String,
    /// 0-100
    pub percent: f64,
    /// unix ms
    pub resets_at: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BoardSpace {
    pub id: u64,
    pub name: String,
    pub path: String,
    /// The fill and lettering of its tag, light side then dark, 0xRRGGBBAA.
    pub tag: Vec<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BoardThread {
    pub id: u64,
    pub space: u64,
    pub title: String,
    pub kind: BoardKind,
    pub agent: Option<Agent>,
    /// The model's label, as the sidebar shows it.
    pub model: Option<String>,
    /// The picked model's id and effort, empty for the default.
    pub model_id: String,
    pub effort: String,
    pub status: BoardStatus,
    /// One line on what it does now, or what it said last.
    pub doing: Option<String>,
    /// When the current turn began, unix ms, while it works or waits.
    pub since: Option<u64>,
    /// Finished while nobody was looking.
    pub unseen: bool,
    /// The branch, or the folder's name when it isn't a repo.
    pub place: String,
    /// The folder it works in, for its files and git.
    pub cwd: String,
    pub branch: bool,
    /// When it last did something, unix ms.
    pub touched: u64,
    pub shelf: Shelf,
    /// Higher is nearer the top.
    pub rank: i64,
    /// Its session is running on the desktop.
    pub live: bool,
    pub pinned: bool,
    pub permission: Permission,
    /// The messages waiting for its run to end, oldest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub queue: Vec<Prompt>,
    /// What its agent left running in the background.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tasks: Vec<Task>,
    /// The thread that delegated this one, which lists it under itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<u64>,
    /// The pull request from its branch, as the sidebar badges it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr: Option<crate::git::PullRequest>,
    /// Whether fast mode is on, when its model has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fast: Option<bool>,
    /// The tool approval it waits on, for an answer from a notification. Questions and plans
    /// need the thread open, so they aren't named here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<String>,
    /// Its run ended but work it started in the background still runs: since when, unix ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<u64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BoardKind {
    /// An agent CLI, or a plain shell, in a terminal.
    #[default]
    Terminal,
    Structured,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BoardStatus {
    #[default]
    Idle,
    Working,
    /// Blocked on the user.
    Waiting,
    Done,
    Failed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Shelf {
    #[default]
    Active,
    Settled,
    Snoozed,
}

/// How a new thread starts unless the phone changes it: the composer's last picks.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StartPrefs {
    pub agent: Option<Agent>,
    pub permission: Permission,
    /// Per agent: the model and effort last picked. Empty means the CLI's default.
    pub picks: Vec<(Agent, String, String)>,
    /// Structured sessions are switched on in Settings.
    pub structured: bool,
}

/// The desktop's theme, both sides, so the phone looks like it and follows its own light or
/// dark setting unless the desktop pins one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BoardTheme {
    pub scheme: Scheme,
    pub light: Palette,
    pub dark: Palette,
}

/// A theme's colors as 0xRRGGBBAA, the way `hyprspace_theme::Color` keeps them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Palette {
    pub bg: u32,
    pub surface1: u32,
    pub surface2: u32,
    pub surface3: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub link: u32,
    pub text1: u32,
    pub text2: u32,
    pub text3: u32,
    pub border0: u32,
    pub border1: u32,
    pub border2: u32,
    pub ink: u32,
    pub busy: u32,
    pub waiting: u32,
    pub ok: u32,
    pub error: u32,
    pub diff_add: u32,
    pub diff_del: u32,
    pub term_bg: u32,
    pub term_fg: u32,
    pub cursor: u32,
    pub ansi: Vec<u32>,
    /// Code colors: keyword, string, number, comment, function, type, constant, punctuation.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub syntax: Vec<u32>,
}

/// A terminal thread's screen and scrollback, as changes to the phone's copy. The phone drops
/// `drop` lines from the top, cuts or pads its copy to `len` lines, then puts each line in
/// `lines` at its index. Lines count from the oldest line of scrollback.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TermFrame {
    pub thread: u64,
    pub cols: u16,
    pub rows: u16,
    /// Start from an empty copy.
    pub reset: bool,
    pub drop: u32,
    pub len: u32,
    pub lines: Vec<(u32, Vec<Span>)>,
    /// The cursor's line and column, when it shows.
    pub cursor: Option<(u32, u16)>,
    /// The terminal is sized for the phone right now.
    pub fit: bool,
    /// Whether the program there asked for pastes to be marked (bracketed paste).
    pub paste: bool,
}

/// A run of cells drawn alike. Colors: 0 to 255 are the terminal's palette (0 to 15 the theme's
/// own sixteen), `RGB | 0xRRGGBB` a color of its own, and None the default.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Span {
    pub t: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fg: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<u32>,
    /// `BOLD`, `ITALIC` and the rest, or'd together.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub s: u8,
}

/// A slash command the phone offers as `/` is typed: HyprSpace's own, which work in every
/// structured thread, then each agent's own and its skills.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Slash {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<Agent>,
}

fn is_zero<T: Default + PartialEq>(n: &T) -> bool {
    *n == T::default()
}

impl Span {
    pub const RGB: u32 = 1 << 24;
    pub const BOLD: u8 = 1;
    pub const ITALIC: u8 = 2;
    pub const UNDERLINE: u8 = 4;
    pub const INVERSE: u8 = 8;
    pub const DIM: u8 = 16;
    pub const STRIKE: u8 = 32;
    pub const HIDDEN: u8 = 64;
}

/// Between the UI and the engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum PhoneCommand {
    /// Switch the bridge on or off, and pick where it listens. Answered with `Status`.
    Enable {
        on: bool,
        network: Network,
        #[serde(default)]
        browser: bool,
    },
    /// The thread list changed. The engine passes it on to every phone.
    Board { board: Box<Board> },
    /// Show a pairing code for the next few minutes. Answered with `Pairing`.
    Pair,
    /// Stop showing it.
    StopPairing,
    /// Unpair a phone. Its connection drops and its token stops working.
    Forget { device: String },
    /// The user typed into a terminal the phone had sized: it goes back to the desktop's size.
    Take { id: crate::wire::SessionId },
    /// Which session each thread runs in now, so the engine can match its journals and PTYs to
    /// the threads a phone watches.
    Sessions {
        sessions: Vec<(u64, crate::wire::SessionId)>,
    },
    /// The thread an asking connection's `Ask::New` made.
    Started { to: u64, request: u64, thread: u64 },
    /// The slash commands phones offer as `/` is typed. Sent on to phones only when it changes.
    Commands { list: Vec<Slash> },
    /// A line for the connection that sent a command, about the thread it was sent to.
    Note {
        to: u64,
        thread: u64,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum PhoneEvent {
    Status {
        status: PhoneStatus,
    },
    /// What the pairing screen shows: the link the QR code holds and the code to type instead.
    Pairing {
        pairing: Option<Pairing>,
    },
    /// A phone asked for something; the UI does it. `from` is the connection, for an answer.
    Ask {
        ask: Ask,
        #[serde(default)]
        from: u64,
    },
    /// The threads phones are watching. The UI starts the session of any that isn't running.
    Watching {
        threads: Vec<u64>,
    },
    /// Who sizes a terminal now: the phone, or the desktop again. `by` names who.
    Fit {
        id: crate::wire::SessionId,
        phone: bool,
        #[serde(default)]
        by: String,
    },
}

/// Where the bridge listens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Network {
    /// Every network this computer is on, Tailscale included.
    #[default]
    Everywhere,
    /// Only Tailscale's addresses.
    Tailscale,
    /// Every network, and other computers from anywhere through n0's relays.
    Anywhere,
}

/// The way a connection reached the other side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Route {
    Lan,
    Tailscale,
    /// Through iroh: direct across routers, or through n0's relays.
    Anywhere,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PhoneStatus {
    pub on: bool,
    pub port: u16,
    /// The addresses a phone can reach, best first.
    pub addresses: Vec<String>,
    /// Why it isn't listening. User-facing.
    pub error: Option<String>,
    pub devices: Vec<Device>,
    /// The page a browser on the tailnet opens, once Tailscale serves it.
    pub browser: Option<String>,
    /// Why the page isn't served. User-facing.
    pub browser_error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
    /// unix ms
    pub paired: u64,
    pub seen: u64,
    pub online: bool,
    /// How it's connected, while it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub route: Option<Route>,
    /// The app version it last connected with.
    pub app: String,
    /// Another computer rather than a phone.
    pub computer: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pairing {
    /// `hyprspace://pair?...`, what the QR code holds.
    pub link: String,
    /// The same secret, short enough to type.
    pub code: String,
    /// unix ms
    pub expires: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_survive_json_with_short_spans() {
        let up = Up::Ask {
            ask: Ask::New {
                space: 3,
                folder: None,
                start: NewThread {
                    agent: Some(Agent::Claude),
                    model: "opus".into(),
                    effort: String::new(),
                    permission: Permission::Ask,
                    terminal: true,
                    prompt: "fix it".into(),
                    images: Vec::new(),
                },
                request: None,
            },
        };
        let json = serde_json::to_string(&up).unwrap();
        assert!(json.contains(r#""type":"ask""#), "{json}");
        assert_eq!(serde_json::from_str::<Up>(&json).unwrap(), up);
        let frame = Down::Term {
            frame: TermFrame {
                thread: 1,
                len: 2,
                lines: vec![(
                    1,
                    vec![Span {
                        t: "hi".into(),
                        fg: Some(2),
                        ..Default::default()
                    }],
                )],
                ..Default::default()
            },
        };
        let json = serde_json::to_string(&frame).unwrap();
        assert!(json.contains(r#"[1,[{"t":"hi","fg":2}]]"#), "{json}");
        assert_eq!(serde_json::from_str::<Down>(&json).unwrap(), frame);
    }

    /// One of every message, in the shapes the Android app reads and writes. The same lines sit
    /// in mobile/app/src/test/resources/wire, where the app's tests decode them, so a change on
    /// either side that the other misses fails a test. `HYPRSPACE_WRITE_FIXTURES=1` rewrites them.
    #[test]
    fn the_phone_reads_and_writes_these_exact_lines() {
        use crate::agents::{AgentCatalog, AgentInfo, ModelInfo, ProviderStatus};
        use crate::folder::{DirEntry, FolderCommand, FolderEvent, GitStatus};
        use crate::git::BranchInfo;
        use crate::run::{ChangeKind, FileChange, Prompt, RunEvent, RunStatus, Tool};
        use crate::state::Entry;
        let tool = |kind: &str| match kind {
            "command" => Tool::Command {
                command: "cd \"C:\\w\" && npm test".into(),
            },
            "read" => Tool::Read {
                path: "src/a.ts".into(),
            },
            "edit" => Tool::Edit {
                changes: vec![FileChange {
                    path: "src/a.ts".into(),
                    kind: ChangeKind::Update,
                    diff: "@@\n-a\n+b".into(),
                }],
            },
            "search" => Tool::Search {
                pattern: "next".into(),
                path: None,
            },
            "web" => Tool::Web {
                target: "https://example.com".into(),
            },
            "mcp" => Tool::Mcp {
                server: "s".into(),
                tool: "t".into(),
                input: "{}".into(),
            },
            "agent" => Tool::Agent {
                description: "Look around".into(),
                agent_type: "general-purpose".into(),
                prompt: "Find it".into(),
            },
            _ => Tool::Other {
                name: "Todo".into(),
                input: "{\"a\":1}".into(),
            },
        };
        let run = |event| Entry::Run { event };
        let entries = vec![
            Entry::Prompt {
                prompt: Prompt {
                    text: "hi".into(),
                    images: vec!["C:\\a.png".into()],
                },
                at: None,
            },
            run(RunEvent::Started {
                agent: Agent::Claude,
                model: "claude-opus-5-5".into(),
                thread: "t".into(),
                cwd: "/w".into(),
            }),
            run(RunEvent::Text { text: "a".into() }),
            run(RunEvent::Thinking { text: "b".into() }),
            run(RunEvent::Tool {
                id: "1".into(),
                tool: tool("command"),
            }),
            run(RunEvent::ToolDone {
                id: "1".into(),
                ok: true,
                output: "ok".into(),
                images: Vec::new(),
            }),
            run(RunEvent::SubagentTool {
                parent: "2".into(),
                id: "3".into(),
                tool: tool("read"),
            }),
            run(RunEvent::SubagentToolDone {
                parent: "2".into(),
                id: "3".into(),
                ok: false,
                output: "no".into(),
                images: Vec::new(),
            }),
            run(RunEvent::SubagentText {
                parent: "2".into(),
                text: "c".into(),
            }),
            run(RunEvent::Woke),
            run(RunEvent::Approval {
                request: "r".into(),
                tool: tool("edit"),
                reason: Some("why".into()),
                always: true,
            }),
            Entry::Answer {
                request: "r".into(),
                answer: Answer::AllowAlways,
                answers: Vec::new(),
            },
            run(RunEvent::Steered),
            run(RunEvent::Limited {
                resets: Some(1_760_000_000_000),
            }),
            run(RunEvent::Usage {
                input: 1,
                output: 2,
            }),
            run(RunEvent::Context { used: 3, window: 4 }),
            run(RunEvent::Error {
                message: "e".into(),
            }),
            run(RunEvent::Finished {
                status: RunStatus::Interrupted,
                ms: 5,
                text: String::new(),
                error: None,
            }),
            run(RunEvent::Failed {
                message: "f".into(),
            }),
        ]
        .into_iter()
        .chain(
            ["search", "web", "mcp", "agent", "other"]
                .into_iter()
                .map(|k| {
                    run(RunEvent::Tool {
                        id: k.into(),
                        tool: tool(k),
                    })
                }),
        )
        .collect();
        let palette = Palette {
            bg: 0x161616ff,
            ansi: vec![0xff0000ff; 16],
            syntax: vec![0x00ff00ff; 8],
            ..Default::default()
        };
        let down = [
            Down::Welcome {
                desktop: "Desk".into(),
                version: "0.25.0".into(),
                token: Some("tok".into()),
                proof: Some("aGk".into()),
                far: None,
            },
            Down::Denied {
                message: "no".into(),
                forget: true,
            },
            Down::Board {
                board: Box::new(Board {
                    spaces: vec![BoardSpace {
                        id: 1,
                        name: "w".into(),
                        path: "/w".into(),
                        tag: vec![1, 2, 3, 4],
                    }],
                    threads: vec![BoardThread {
                        id: 2,
                        space: 1,
                        title: "T".into(),
                        kind: BoardKind::Structured,
                        agent: Some(Agent::Codex),
                        model: Some("GPT-5.5".into()),
                        model_id: "gpt-5.5".into(),
                        effort: "high".into(),
                        permission: Permission::Ask,
                        status: BoardStatus::Waiting,
                        doing: Some("Run tests".into()),
                        since: Some(9),
                        unseen: true,
                        place: "main".into(),
                        branch: true,
                        cwd: "/code/app".into(),
                        touched: 8,
                        shelf: Shelf::Snoozed,
                        rank: -3,
                        live: true,
                        pinned: true,
                        queue: vec![Prompt {
                            text: "then this".into(),
                            images: vec!["C:\\b.png".into()],
                        }],
                        tasks: vec![Task {
                            id: "b1".into(),
                            kind: crate::run::TaskKind::Subagent,
                            label: "Look around".into(),
                            tool: Some("2".into()),
                        }],
                        parent: Some(1),
                        pr: Some(crate::git::PullRequest {
                            number: 7,
                            title: "Fix it".into(),
                            branch: "fix".into(),
                            url: "https://github.com/a/b/pull/7".into(),
                            state: crate::git::PrState::Open,
                            checks: crate::git::Checks::Failing,
                            review: crate::git::Review::ChangesRequested,
                            base: "main".into(),
                        }),
                        fast: Some(true),
                        ask: Some("r".into()),
                        waiting: Some(12),
                    }],
                    agents: vec![AgentInfo {
                        agent: Agent::Claude,
                        status: ProviderStatus {
                            id: "claude".into(),
                            installed: true,
                            ..Default::default()
                        },
                        catalog: AgentCatalog {
                            agent: Agent::Claude,
                            models: vec![ModelInfo {
                                id: "opus".into(),
                                label: "Opus".into(),
                                note: None,
                                efforts: vec!["high".into()],
                                default_effort: Some("high".into()),
                            }],
                            efforts: vec!["low".into()],
                        },
                    }],
                    start: StartPrefs {
                        agent: Some(Agent::Claude),
                        permission: Permission::Bypass,
                        picks: vec![(Agent::Claude, "opus".into(), "high".into())],
                        structured: true,
                    },
                    theme: BoardTheme {
                        scheme: crate::state::Scheme::Dark,
                        light: palette.clone(),
                        dark: palette,
                    },
                    present: true,
                    usage: vec![BoardUsage {
                        agent: Agent::Claude,
                        plan: Some("Max".into()),
                        bars: vec![BoardBar {
                            label: "5 hours".into(),
                            percent: 42.0,
                            resets_at: Some(1_760_000_000_000),
                        }],
                        note: None,
                    }],
                    strain: crate::resources::Strain {
                        memory: Some(1_610_612_736),
                        disk: None,
                        cpu: Some(97),
                    },
                }),
            },
            Down::Transcript {
                thread: 2,
                entries,
                reset: true,
                before: 3,
            },
            Down::Term {
                frame: TermFrame {
                    thread: 3,
                    cols: 40,
                    rows: 20,
                    reset: true,
                    drop: 1,
                    len: 2,
                    lines: vec![(
                        1,
                        vec![
                            Span {
                                t: "ok".into(),
                                fg: Some(2),
                                bg: Some(Span::RGB | 0x102030),
                                s: Span::BOLD | Span::INVERSE,
                            },
                            Span {
                                t: " plain".into(),
                                ..Default::default()
                            },
                        ],
                    )],
                    cursor: Some((1, 4)),
                    fit: true,
                    paste: true,
                },
            },
            Down::Failed {
                thread: Some(2),
                message: "gone".into(),
            },
            Down::Note {
                thread: 2,
                message: "Fast mode on.".into(),
            },
            Down::Commands {
                list: vec![
                    Slash {
                        name: "btw".into(),
                        detail: "Ask a side question while it works".into(),
                        agent: None,
                    },
                    Slash {
                        name: "compact".into(),
                        detail: String::new(),
                        agent: Some(Agent::Claude),
                    },
                ],
            },
            Down::Pong,
            Down::Uploaded {
                id: 1,
                path: Some("C:\\tmp\\phone-1.jpg".into()),
                error: None,
            },
            Down::Folders {
                path: "C:\\Users\\ash".into(),
                parent: Some("C:\\Users".into()),
                dirs: vec!["C:\\Users\\ash\\code".into()],
            },
            Down::Fetched {
                id: 3,
                url: Some("/media/0a1b2c".into()),
                error: None,
            },
            Down::Fetched {
                id: 4,
                url: None,
                error: Some("That's outside this thread's folders.".into()),
            },
            Down::Folder {
                event: Box::new(FolderEvent::Dir {
                    path: "/code/app".into(),
                    entries: Ok(vec![DirEntry {
                        name: "src".into(),
                        dir: true,
                    }]),
                }),
            },
            Down::Folder {
                event: Box::new(FolderEvent::File {
                    path: "/code/app/a.rs".into(),
                    text: Err("Not text".into()),
                }),
            },
            Down::Folder {
                event: Box::new(FolderEvent::Git {
                    cwd: "/code/app".into(),
                    status: GitStatus {
                        root: Some("/code/app".into()),
                        branch: BranchInfo {
                            branch: "main".into(),
                            ahead: 1,
                            behind: 0,
                            upstream: true,
                            is_repo: true,
                        },
                        changes: vec![crate::git::FileChange {
                            path: "src/a.rs".into(),
                            status: " M".into(),
                            added: 3,
                            removed: 1,
                        }],
                    },
                }),
            },
            Down::Folder {
                event: Box::new(FolderEvent::GitDone {
                    cwd: "/code/app".into(),
                    result: Ok("Committed".into()),
                }),
            },
            Down::Folder {
                event: Box::new(FolderEvent::Diff {
                    cwd: "/code/app".into(),
                    path: "src/a.rs".into(),
                    text: Ok("@@ -1 +1 @@".into()),
                }),
            },
            Down::Folder {
                event: Box::new(FolderEvent::PrDefaults {
                    cwd: "/code/app".into(),
                    result: Ok(crate::git::PrDefaults {
                        head: "fix-login".into(),
                        base: "main".into(),
                        title: "Fix the login".into(),
                        body: "It posted twice.".into(),
                        branches: vec!["main".into()],
                        pushed: true,
                        on_default: false,
                    }),
                }),
            },
            Down::Folder {
                event: Box::new(FolderEvent::PrDetail {
                    cwd: "/code/app".into(),
                    number: 7,
                    detail: crate::git::PrDetail {
                        checks: vec![crate::git::Check {
                            name: "check".into(),
                            state: crate::git::Checks::Failing,
                            url: "https://example.com/run/1".into(),
                        }],
                        methods: vec![
                            crate::git::MergeMethod::Squash,
                            crate::git::MergeMethod::Merge,
                            crate::git::MergeMethod::Rebase,
                        ],
                    },
                }),
            },
            Down::Folder {
                event: Box::new(FolderEvent::PrDone {
                    cwd: "/code/app".into(),
                    result: Ok("Merged #7".into()),
                }),
            },
        ];
        let up = [
            Up::Hello {
                token: "tok".into(),
                device: "Pixel".into(),
                protocol: PROTOCOL,
                app: "0.24.4 (5321b19)".into(),
                computer: false,
            },
            Up::Pair {
                proof: "aGk".into(),
                device: "Pixel".into(),
                protocol: PROTOCOL,
                app: "0.24.4 (5321b19)".into(),
                computer: false,
            },
            Up::Watch {
                thread: 2,
                tail: None,
            },
            Up::Watch {
                thread: 2,
                tail: Some(200_000),
            },
            Up::Unwatch { thread: 2 },
            Up::Fit {
                thread: 3,
                cols: 40,
                rows: 20,
            },
            Up::Unfit { thread: 3 },
            Up::Keys {
                thread: 3,
                text: "\u{1b}[A".into(),
            },
            Up::Paste {
                thread: 3,
                text: "a\nb".into(),
            },
            Up::Ask {
                ask: Ask::Send {
                    thread: 2,
                    text: "go".into(),
                    images: vec!["C:\\tmp\\phone-1.jpg".into()],
                },
            },
            Up::Ask {
                ask: Ask::Approve {
                    thread: 2,
                    request: "r".into(),
                    answer: Answer::Deny,
                    answers: Vec::new(),
                },
            },
            Up::Ask {
                ask: Ask::Approve {
                    thread: 2,
                    request: "q".into(),
                    answer: Answer::Allow,
                    answers: vec![("Which?".into(), "The first".into())],
                },
            },
            Up::Ask {
                ask: Ask::Interrupt { thread: 2 },
            },
            Up::Ask {
                ask: Ask::Steer {
                    thread: 2,
                    index: 0,
                    text: "then this".into(),
                },
            },
            Up::Ask {
                ask: Ask::Unqueue {
                    thread: 2,
                    index: 0,
                    text: "then this".into(),
                },
            },
            Up::Ask {
                ask: Ask::StopTask {
                    thread: 2,
                    task: "b1".into(),
                },
            },
            Up::Ask {
                ask: Ask::Permission {
                    thread: 2,
                    permission: Permission::Auto,
                },
            },
            Up::Ask {
                ask: Ask::Snooze {
                    thread: 2,
                    until: Snooze::Time {
                        at: 1_760_000_000_000,
                    },
                },
            },
            Up::Ask {
                ask: Ask::Snooze {
                    thread: 2,
                    until: Snooze::Done,
                },
            },
            Up::Ask {
                ask: Ask::New {
                    space: 0,
                    folder: Some("/home/ash/code".into()),
                    start: NewThread {
                        agent: None,
                        model: String::new(),
                        effort: String::new(),
                        permission: Permission::Plan,
                        terminal: true,
                        prompt: String::new(),
                        images: Vec::new(),
                    },
                    request: None,
                },
            },
            Up::Ask {
                ask: Ask::Settle {
                    thread: 2,
                    on: false,
                },
            },
            Up::Ask {
                ask: Ask::Pin {
                    thread: 2,
                    on: true,
                },
            },
            Up::Ask {
                ask: Ask::Rename {
                    thread: 2,
                    title: "Fix the login form".into(),
                },
            },
            Up::Ask {
                ask: Ask::Model {
                    thread: 2,
                    model: "opus".into(),
                    effort: "high".into(),
                    fast: false,
                },
            },
            Up::Ask {
                ask: Ask::Fork {
                    thread: 2,
                    keep: 1,
                    prompt: "fix it".into(),
                },
            },
            Up::Ask {
                ask: Ask::Retitle { thread: 2 },
            },
            Up::Leave,
            Up::Folders {
                path: String::new(),
            },
            Up::Fetch {
                id: 3,
                path: "/code/app/shot.png".into(),
            },
            Up::Folder {
                cmd: FolderCommand::ListDir {
                    path: "/code/app".into(),
                },
            },
            Up::Folder {
                cmd: FolderCommand::ReadFile {
                    path: "/code/app/a.rs".into(),
                },
            },
            Up::Folder {
                cmd: FolderCommand::GitStatus {
                    cwd: "/code/app".into(),
                },
            },
            Up::Folder {
                cmd: FolderCommand::Diff {
                    cwd: "/code/app".into(),
                    path: "src/a.rs".into(),
                },
            },
            Up::Folder {
                cmd: FolderCommand::Stage {
                    cwd: "/code/app".into(),
                    path: String::new(),
                    stage: true,
                },
            },
            Up::Folder {
                cmd: FolderCommand::Commit {
                    cwd: "/code/app".into(),
                    message: "Fix it".into(),
                    push: true,
                    stage_all: true,
                },
            },
            Up::Folder {
                cmd: FolderCommand::Push {
                    cwd: "/code/app".into(),
                },
            },
            Up::Folder {
                cmd: FolderCommand::PrDefaults {
                    cwd: "/code/app".into(),
                },
            },
            Up::Folder {
                cmd: FolderCommand::CreatePr {
                    cwd: "/code/app".into(),
                    title: "Fix the login".into(),
                    body: "It posted twice.".into(),
                    base: "main".into(),
                    draft: true,
                },
            },
            Up::Folder {
                cmd: FolderCommand::PrDetail {
                    cwd: "/code/app".into(),
                    number: 7,
                },
            },
            Up::Folder {
                cmd: FolderCommand::Pr {
                    cwd: "/code/app".into(),
                    number: 7,
                    action: crate::git::PrAction::Merge {
                        method: crate::git::MergeMethod::Squash,
                        delete_branch: false,
                    },
                },
            },
            Up::Folder {
                cmd: FolderCommand::Pr {
                    cwd: "/code/app".into(),
                    number: 7,
                    action: crate::git::PrAction::Ready,
                },
            },
            Up::Folder {
                cmd: FolderCommand::Pr {
                    cwd: "/code/app".into(),
                    number: 7,
                    action: crate::git::PrAction::RerunFailed,
                },
            },
            Up::Upload {
                id: 1,
                data: "/9j/".into(),
                name: None,
            },
            Up::Upload {
                id: 2,
                data: "aGk=".into(),
                name: Some("notes.txt".into()),
            },
            Up::Ping,
        ];
        let lines = |all: Vec<String>| all.join("\n") + "\n";
        let down = lines(
            down.iter()
                .map(|d| serde_json::to_string(d).unwrap())
                .collect(),
        );
        let up_json = lines(
            up.iter()
                .map(|u| serde_json::to_string(u).unwrap())
                .collect(),
        );
        // every line reads back as what it was
        for (line, u) in up_json.lines().zip(&up) {
            assert_eq!(&serde_json::from_str::<Up>(line).unwrap(), u);
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../mobile/app/src/test/resources/wire");
        if std::env::var_os("HYPRSPACE_WRITE_FIXTURES").is_some() {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("down.jsonl"), &down).unwrap();
            std::fs::write(dir.join("up.jsonl"), &up_json).unwrap();
        }
        let read = |name: &str| {
            std::fs::read_to_string(dir.join(name))
                .unwrap_or_default()
                .replace("\r\n", "\n")
        };
        assert_eq!(
            read("down.jsonl"),
            down,
            "the phone's fixtures are stale: run with HYPRSPACE_WRITE_FIXTURES=1 and update the app"
        );
        assert_eq!(read("up.jsonl"), up_json, "the phone's fixtures are stale");
    }
}
