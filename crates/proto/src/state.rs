// What the app keeps between runs: the spaces in the sidebar, their threads, and the composer's
// last picks. The UI owns the shape; the engine saves and loads it whole. Every field has a
// default so a file written by an older build still loads.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::agents::Agent;
use crate::folder::Opener;
use crate::git::Worktree;
use crate::run::{CommandInfo, Launch, Permission, Prompt, RunEvent};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppState {
    pub spaces: Vec<Space>,
    /// The next id for a space or a thread. Ids are never reused, so a thread's journal can't
    /// end up under someone else's id.
    pub next_id: u64,
    /// The thread on screen when the app closed.
    pub active: Option<u64>,
    pub sidebar_width: f32,
    /// The sidebar folded away, so the threads get the whole window.
    pub sidebar_hidden: bool,
    pub composer: ComposerPrefs,
    pub appearance: Appearance,
    pub dock: DockPrefs,
    /// What the Open button opens a space's folder in.
    pub open_with: Opener,
    /// The intro was shown, or skipped because this was never a first run.
    pub intro_seen: bool,
    /// The version that last ran. A different one on launch means the app was updated, so it
    /// shows what's new in this one. Empty on a first run, which stays quiet.
    pub seen_version: String,
    /// How long a thread sits untouched before it settles by itself.
    pub settle_after: SettleAfter,
    /// Whether a paired phone can reach the app, and over which networks.
    pub phone: PhonePrefs,
    pub commands: BTreeMap<String, Vec<String>>,
    /// What each agent last said about its commands and skills, so the composer can describe
    /// them before a session has started.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub command_info: BTreeMap<String, Vec<CommandInfo>>,
    pub titles: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub drafts: Vec<Draft>,
    /// Working threads fold into a Working shelf and come back when they finish or need you.
    pub working_shelf: bool,
    /// How long every thread in a worktree sits settled and untouched before its folder goes.
    pub clean_worktrees: SettleAfter,
    /// Ctrl+Alt+S anywhere captures the window in front for the thread on screen.
    pub snapshots: bool,
    /// Asks npm for the newest Claude and Codex alongside the app's own update check.
    pub agent_checks: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scheduled: Vec<crate::schedule::Scheduled>,
    pub notify: NotifyPrefs,
    pub shelves: Shelves,
    /// Shortcuts the user changed, by the shortcut's id, as GPUI keystrokes.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub keys: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Shelves {
    pub working: bool,
    pub snoozed: bool,
    pub settled: bool,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            spaces: Vec::new(),
            next_id: 1,
            active: None,
            sidebar_width: 272.0,
            sidebar_hidden: false,
            composer: ComposerPrefs::default(),
            appearance: Appearance::default(),
            dock: DockPrefs::default(),
            open_with: Opener::default(),
            intro_seen: false,
            seen_version: String::new(),
            settle_after: SettleAfter::default(),
            phone: PhonePrefs::default(),
            commands: BTreeMap::new(),
            command_info: BTreeMap::new(),
            titles: true,
            drafts: Vec::new(),
            working_shelf: false,
            clean_worktrees: SettleAfter::default(),
            snapshots: false,
            agent_checks: true,
            scheduled: Vec::new(),
            notify: NotifyPrefs::default(),
            shelves: Shelves::default(),
            keys: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NotifyPrefs {
    pub on: bool,
    pub waiting: bool,
    pub failed: bool,
    pub finished: bool,
}

impl Default for NotifyPrefs {
    fn default() -> Self {
        Self {
            on: false,
            waiting: true,
            failed: true,
            finished: false,
        }
    }
}

/// The phone bridge (`crate::phone`): off until the user switches it on in Settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PhonePrefs {
    pub on: bool,
    pub network: crate::phone::Network,
    pub browser: bool,
}

/// How long a thread sits untouched before it settles by itself, after T3 Code's auto-settle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SettleAfter {
    Never,
    Day,
    #[default]
    ThreeDays,
    Week,
}

impl SettleAfter {
    pub const ALL: [SettleAfter; 4] = [Self::Never, Self::Day, Self::ThreeDays, Self::Week];

    /// The wait in ms, or None for never.
    pub fn ms(self) -> Option<u64> {
        const DAY: u64 = 24 * 60 * 60 * 1000;
        match self {
            Self::Never => None,
            Self::Day => Some(DAY),
            Self::ThreeDays => Some(3 * DAY),
            Self::Week => Some(7 * DAY),
        }
    }
}

/// Where the GPUI app keeps its state: `~/.hyprspace/native`, beside the Tauri app's `v2` rather
/// than inside it. The two apps run side by side during the rewrite and their schemas differ, so
/// sharing a folder would let one clobber the other.
pub fn state_dir() -> PathBuf {
    // dev escape hatch: point a dev instance at its own state dir so it can't clobber the
    // installed app's data. unset in release builds, so it never affects real users.
    if let Ok(d) = std::env::var("HYPRSPACE_STATE_DIR")
        && !d.trim().is_empty()
    {
        return PathBuf::from(d);
    }
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_default();
    PathBuf::from(home).join(".hyprspace").join("native")
}

impl AppState {
    /// This computer's worktrees whose threads have all sat settled and untouched for `wait`,
    /// each with those threads.
    pub fn idle_worktrees(&self, now: u64, wait: u64) -> Vec<(Worktree, Vec<u64>)> {
        let mut seen: Vec<(Worktree, Vec<u64>, bool)> = Vec::new();
        for t in self
            .spaces
            .iter()
            .filter(|s| s.machine.is_none())
            .flat_map(|s| &s.threads)
        {
            let Some(w) = &t.worktree else {
                continue;
            };
            let idle = t.settled && now.saturating_sub(t.last_touch()) >= wait;
            match seen.iter_mut().find(|(o, ..)| o.path == w.path) {
                Some((_, ids, all)) => {
                    ids.push(t.id);
                    *all &= idle;
                }
                None => seen.push((w.clone(), vec![t.id], idle)),
            }
        }
        seen.into_iter()
            .filter(|(.., all)| *all)
            .map(|(w, ids, _)| (w, ids))
            .collect()
    }

    pub fn take_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn space(&self, id: u64) -> Option<&Space> {
        self.spaces.iter().find(|s| s.id == id)
    }

    pub fn space_mut(&mut self, id: u64) -> Option<&mut Space> {
        self.spaces.iter_mut().find(|s| s.id == id)
    }

    /// A thread and the space it sits in.
    pub fn thread(&self, id: u64) -> Option<(&Space, &Thread)> {
        self.spaces
            .iter()
            .find_map(|s| s.threads.iter().find(|t| t.id == id).map(|t| (s, t)))
    }

    pub fn thread_mut(&mut self, id: u64) -> Option<&mut Thread> {
        self.spaces
            .iter_mut()
            .find_map(|s| s.threads.iter_mut().find(|t| t.id == id))
    }

    /// Wakes every snooze that is due at `now` and returns those threads. After a `restart` that
    /// includes the ones snoozed until their agent finished: no turn outlives the app, so that
    /// finish will never come.
    pub fn wake_due(&mut self, now: u64, restart: bool) -> Vec<u64> {
        let mut woke = Vec::new();
        for t in self
            .spaces
            .iter_mut()
            .filter(|s| s.machine.is_none())
            .flat_map(|s| s.threads.iter_mut())
        {
            let due = match t.snooze {
                Some(Snooze::Time { at }) => at <= now,
                Some(Snooze::Done) => restart,
                Some(Snooze::Forever) => false,
                None => false,
            };
            if due {
                t.wake(now);
                woke.push(t.id);
            }
        }
        woke
    }

    /// Settling replaced archiving: an archived space, saved before that or brought over from the
    /// Tauri app, comes back with its threads settled. Returns whether anything changed.
    pub fn settle_archived(&mut self) -> bool {
        let mut changed = false;
        for s in self.spaces.iter_mut().filter(|s| s.archived) {
            s.archived = false;
            for t in &mut s.threads {
                t.settled = true;
                t.snooze = None;
            }
            changed = true;
        }
        changed
    }
}

/// A space: one folder. `cwd` is None only in state saved when open spaces still existed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Space {
    pub id: u64,
    pub name: String,
    pub cwd: Option<PathBuf>,
    pub archived: bool,
    /// Folded shut in the sidebar.
    pub folded: bool,
    /// The user's pick for its tag, over the icon found in its folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<SpaceIcon>,
    /// The user's pick for its color, a hue in degrees, over the one its name gives.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hue: Option<u16>,
    /// Newest first.
    pub threads: Vec<Thread>,
    /// Run in each new worktree of this space before its agent starts, such as `npm install`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub setup: String,
    /// Another computer's space, mirrored from it while it is paired: never saved here.
    #[serde(skip)]
    pub machine: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SpaceIcon {
    Image { path: PathBuf },
    Emoji { emoji: String },
}

/// Text picked out of a reply to quote in the next message, and the short label that stands for
/// it in the draft.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cite {
    pub text: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Thread {
    pub id: u64,
    pub title: String,
    pub kind: ThreadKind,
    /// Out of the active list: finished work, kept to come back to. Saved as `archived` before
    /// settling existed, so those come back settled.
    #[serde(alias = "archived")]
    pub settled: bool,
    /// When it settled, unix ms. Threads settled before this was kept have none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settled_at: Option<u64>,
    /// unix ms
    pub created: u64,
    /// When it last did something, unix ms: a turn started or ended, or it was opened. Auto-settle
    /// counts from here, or from `created` for a thread saved before this existed.
    pub touched: u64,
    /// Hidden from the active list until it wakes.
    pub snooze: Option<Snooze>,
    /// Its place in the sidebar's list, higher nearer the top, once it was dragged there; until
    /// then, when it was made. Activity never changes it, so a row stays where it is.
    pub order: Option<i64>,
    pub queue: Vec<Prompt>,
    pub resume_at: Option<u64>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub draft: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub draft_images: Vec<PathBuf>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub draft_cites: Vec<Cite>,
    /// The reply the draft answers, as the strip over the reply box shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft_reply: Option<String>,
    pub parent: Option<u64>,
    /// A side chat (`/btw`): a fork of `parent` shown in the dock, never in a list of threads.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub side: bool,
    pub pinned: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worktree: Option<Worktree>,
    /// Mid-run when the app quit or restarted to update, with the background work it had going.
    /// The next launch picks the run back up. A crash leaves none.
    #[serde(alias = "updating", skip_serializing_if = "Option::is_none")]
    pub pick_up: Option<Vec<String>>,
    /// A pull request linked by hand, by its number, over the one its branch would find.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pr: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Draft {
    pub id: u64,
    pub space: u64,
    pub created: u64,
    pub text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<PathBuf>,
    pub prefs: ComposerPrefs,
    pub worktree: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}

/// When a snoozed thread comes back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "until", rename_all = "camelCase")]
pub enum Snooze {
    /// At this time, unix ms.
    Time { at: u64 },
    /// When its agent finishes the turn it is on.
    Done,
    /// Only when someone wakes it.
    Forever,
}

impl Default for Thread {
    fn default() -> Self {
        Self {
            id: 0,
            title: String::new(),
            kind: ThreadKind::Terminal {
                cwd: PathBuf::new(),
                run: None,
            },
            settled: false,
            settled_at: None,
            created: 0,
            touched: 0,
            snooze: None,
            order: None,
            queue: Vec::new(),
            resume_at: None,
            draft: String::new(),
            draft_images: Vec::new(),
            draft_cites: Vec::new(),
            draft_reply: None,
            parent: None,
            side: false,
            pinned: None,
            worktree: None,
            pick_up: None,
            pr: None,
        }
    }
}

impl Thread {
    /// Settles it, or brings it back, keeping when it settled.
    pub fn set_settled(&mut self, on: bool, now: u64) {
        if on != self.settled {
            self.settled_at = on.then_some(now);
        }
        self.settled = on;
    }

    /// In the active list: neither settled nor snoozed.
    pub fn active(&self) -> bool {
        !self.settled && self.snooze.is_none()
    }

    /// When it last did something.
    pub fn last_touch(&self) -> u64 {
        self.touched.max(self.created)
    }

    /// Brings a snoozed thread back: out of the shelf and on top of the list, where a reminder
    /// belongs, counting as touched now.
    pub fn wake(&mut self, now: u64) {
        self.snooze = None;
        self.touched = now;
        self.order = Some(now as i64);
    }

    /// Its place in the sidebar's list: higher is nearer the top. New threads go on top, and a
    /// thread keeps its place until it is dragged elsewhere.
    pub fn rank(&self) -> i64 {
        self.order.unwrap_or(self.created as i64)
    }

    /// Due to settle by itself at `now` after `after`. The caller rules out threads that are on
    /// screen or working. One with no known time has nothing to count from, so it stays.
    pub fn settles(&self, now: u64, after: SettleAfter) -> bool {
        self.active()
            && self.pinned.is_none()
            && self.last_touch() > 0
            && after
                .ms()
                .is_some_and(|wait| now.saturating_sub(self.last_touch()) >= wait)
    }

    pub fn cwd(&self) -> &PathBuf {
        match &self.kind {
            ThreadKind::Structured { launch } => &launch.cwd,
            ThreadKind::Terminal { cwd, .. } => cwd,
        }
    }

    /// The agent the thread runs, if any: a plain shell runs none.
    pub fn agent(&self) -> Option<&Launch> {
        match &self.kind {
            ThreadKind::Structured { launch } => Some(launch),
            ThreadKind::Terminal { run, .. } => run.as_ref(),
        }
    }

    /// The journal the engine keeps this thread's transcript in.
    pub fn journal(&self) -> String {
        format!("thread-{}", self.id)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ThreadKind {
    /// An agent over its machine protocol. `launch.resume` holds the CLI's thread id once it
    /// started, so the thread picks the conversation up again after a restart.
    Structured { launch: Launch },
    /// A shell in `cwd`. With `run`, the shell starts that agent's CLI interactively. For Claude,
    /// `run.resume` is the conversation id the thread claimed, so it comes back after a restart.
    Terminal {
        cwd: PathBuf,
        #[serde(default)]
        run: Option<Launch>,
    },
}

/// The right dock: whether it is out, how wide, the tabs open in it and the one in front. With
/// none in front it shows its home page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DockPrefs {
    pub open: bool,
    pub width: f32,
    #[serde(deserialize_with = "known_tab")]
    pub tab: Option<DockTab>,
    #[serde(deserialize_with = "known_tabs")]
    pub tabs: Vec<DockTab>,
}

// A newer build can save a tab this one has no name for. Failing on it would fail the whole
// state file, and the app would start from nothing.
fn known_tab<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<DockTab>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).ok().flatten())
}

fn known_tabs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<DockTab>, D::Error> {
    let all = Vec::<serde_json::Value>::deserialize(d)?;
    Ok(all
        .into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .collect())
}

impl Default for DockPrefs {
    fn default() -> Self {
        Self {
            open: false,
            width: 320.0,
            tab: None,
            tabs: Vec::new(),
        }
    }
}

impl DockPrefs {
    pub fn show(&mut self, tab: DockTab) {
        if !self.tabs.contains(&tab) {
            self.tabs.push(tab);
        }
        self.tab = Some(tab);
    }

    /// The tab in front, if it is open. A state saved before tabs could close has one in front
    /// and none open.
    pub fn front(&self) -> Option<DockTab> {
        self.tab.filter(|t| self.tabs.contains(t))
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DockTab {
    #[default]
    Files,
    Git,
    Automations,
    Issues,
    Search,
}

/// The theme (an id from `hyprspace_theme::THEMES`), which side of it to show, and the font
/// terminal sessions draw with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Appearance {
    pub theme: String,
    pub scheme: Scheme,
    /// A font family by name. Empty means the bundled JetBrains Mono.
    pub terminal_font: String,
    pub terminal_font_size: f32,
    /// A terminal row's height as a multiple of the font's own line box.
    pub terminal_line_height: f32,
    /// The font everything outside terminals draws in. Empty means the bundled Inter.
    pub ui_font: String,
    /// Which pair of colors marks added and removed lines.
    pub diff_colors: DiffColors,
    /// Menus, panels and rows ease in and out. Off, they snap.
    pub animations: bool,
    pub zoom: f32,
    /// The picture behind the new-thread screen.
    pub background: Option<Background>,
    pub effect: Effect,
    /// A folder of pictures to shuffle the background through.
    pub wallpapers: Option<PathBuf>,
    /// The window lets the desktop show through, blurred.
    pub glass: bool,
    /// The picture faded into the sidebar's top corner, as the engine drew it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sidebar_art: Option<PathBuf>,
}

/// A picture the engine copied into the app's own folder, with its effect drawn into `shown`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Background {
    pub source: PathBuf,
    pub shown: PathBuf,
    /// The picked file's own name.
    pub name: String,
    /// The picture's main color in oklch, for the theme taken from it.
    pub hue: f32,
    pub chroma: f32,
    /// How far it is zoomed past filling its area, and which point stays in view.
    #[serde(default = "unit")]
    pub zoom: f32,
    #[serde(default = "middle")]
    pub x: f32,
    #[serde(default = "middle")]
    pub y: f32,
}

fn unit() -> f32 {
    1.0
}

fn middle() -> f32 {
    0.5
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Effect {
    #[default]
    None,
    Dither,
    Ascii,
    Halftone,
    Scanlines,
}

impl Effect {
    pub const ALL: [Effect; 5] = [
        Effect::None,
        Effect::Dither,
        Effect::Ascii,
        Effect::Halftone,
        Effect::Scanlines,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Effect::None => "None",
            Effect::Dither => "Dither",
            Effect::Ascii => "ASCII",
            Effect::Halftone => "Halftone",
            Effect::Scanlines => "Scanlines",
        }
    }
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: "t3".into(),
            scheme: Scheme::System,
            terminal_font: String::new(),
            terminal_font_size: 13.0,
            terminal_line_height: 1.1,
            ui_font: String::new(),
            diff_colors: DiffColors::RedGreen,
            animations: true,
            zoom: 1.0,
            background: None,
            effect: Effect::None,
            wallpapers: None,
            glass: false,
            sidebar_art: None,
        }
    }
}

/// The colors of added and removed lines. Blue and orange read for people who can't tell red from
/// green.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DiffColors {
    #[default]
    RedGreen,
    BlueOrange,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scheme {
    /// Follow the system's light or dark setting.
    #[default]
    System,
    Light,
    Dark,
}

/// The composer's last picks, so the next thread starts the same way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ComposerPrefs {
    pub agent: Option<Agent>,
    pub permission: Permission,
    pub picks: Vec<Pick>,
    /// Structured sessions are switched on (Settings, General), which lets the composer start a
    /// thread as one. On by default; saved under a new name, since the old `structured` was
    /// written as off before anyone could have chosen it.
    #[serde(rename = "structuredThreads")]
    pub structured: bool,
    pub terminal: bool,
    /// The folder the last clone went into, offered first next time.
    pub clone_into: Option<std::path::PathBuf>,
}

impl Default for ComposerPrefs {
    fn default() -> Self {
        Self {
            agent: None,
            permission: Permission::default(),
            picks: Vec::new(),
            structured: true,
            terminal: false,
            clone_into: None,
        }
    }
}

/// A model and effort picked for one agent. Empty means the CLI's own default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pick {
    pub agent: Agent,
    pub model: String,
    pub effort: String,
    #[serde(default)]
    pub fast: bool,
}

impl ComposerPrefs {
    pub fn pick(&self, agent: Agent) -> Pick {
        self.picks
            .iter()
            .find(|p| p.agent == agent)
            .cloned()
            .unwrap_or(Pick {
                agent,
                model: String::new(),
                effort: String::new(),
                fast: false,
            })
    }

    pub fn set_pick(&mut self, pick: Pick) {
        self.picks.retain(|p| p.agent != pick.agent);
        self.picks.push(pick);
    }
}

/// One line of a thread's journal: what the user sent and answered, and what the run reported.
/// Replaying the lines in order rebuilds the transcript.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Entry {
    Prompt {
        prompt: Prompt,
        /// When it was sent, in unix ms. Journals from before it was kept have none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<u64>,
    },
    Answer {
        request: String,
        answer: crate::run::Answer,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        answers: Vec<(String, String)>,
    },
    Run {
        event: RunEvent,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_an_update_cut_off_in_an_older_version_still_picks_up() {
        let t: Thread = serde_json::from_str(r#"{"id":1,"updating":["Dev server"]}"#).unwrap();
        assert_eq!(t.pick_up, Some(vec!["Dev server".to_string()]));
    }

    #[test]
    fn a_thread_keeps_when_it_settled() {
        let mut t = Thread::default();
        t.set_settled(true, 5);
        t.set_settled(true, 9);
        assert_eq!((t.settled, t.settled_at), (true, Some(5)));
        t.set_settled(false, 12);
        assert_eq!((t.settled, t.settled_at), (false, None));
        let old: Thread = serde_json::from_str(r#"{"id":1,"archived":true}"#).unwrap();
        assert_eq!((old.settled, old.settled_at), (true, None));
    }

    #[test]
    fn prompts_from_old_journals_load_without_a_time() {
        let line = r#"{"type":"prompt","prompt":{"text":"hi","images":[]}}"#;
        let e: Entry = serde_json::from_str(line).unwrap();
        assert!(matches!(e, Entry::Prompt { at: None, .. }));
        assert_eq!(serde_json::to_string(&e).unwrap(), line);
    }

    #[test]
    fn archived_threads_load_settled_and_snoozes_round_trip() {
        let t: Thread = serde_json::from_str(r#"{"id":1,"archived":true,"created":5}"#).unwrap();
        assert!(t.settled && !t.active());
        let snoozed = Thread {
            snooze: Some(Snooze::Time { at: 99 }),
            ..Thread::default()
        };
        let json = serde_json::to_string(&snoozed).unwrap();
        assert!(
            json.contains(r#""snooze":{"until":"time","at":99}"#),
            "{json}"
        );
        let back: Thread = serde_json::from_str(&json).unwrap();
        assert_eq!(back.snooze, Some(Snooze::Time { at: 99 }));
        let done: Thread = serde_json::from_str(r#"{"snooze":{"until":"done"}}"#).unwrap();
        assert_eq!(done.snooze, Some(Snooze::Done));
    }

    #[test]
    fn a_thread_settles_after_sitting_untouched() {
        const DAY: u64 = 24 * 60 * 60 * 1000;
        let mut t = Thread {
            created: 0,
            touched: DAY,
            ..Thread::default()
        };
        assert!(!t.settles(3 * DAY, SettleAfter::ThreeDays));
        assert!(t.settles(4 * DAY, SettleAfter::ThreeDays));
        assert!(!t.settles(40 * DAY, SettleAfter::Never));
        t.pinned = Some(DAY);
        assert!(!t.settles(40 * DAY, SettleAfter::ThreeDays));
        // settled or snoozed already, nothing to do
        let settled = Thread {
            settled: true,
            ..t.clone()
        };
        assert!(!settled.settles(40 * DAY, SettleAfter::Day));
        let snoozed = Thread {
            snooze: Some(Snooze::Done),
            ..t
        };
        assert!(!snoozed.settles(40 * DAY, SettleAfter::Day));
        // no known time at all: nothing to count from
        assert!(!Thread::default().settles(40 * DAY, SettleAfter::Day));
    }

    #[test]
    fn a_worktree_is_idle_once_every_thread_in_it_has_sat_settled() {
        let day = 24 * 60 * 60 * 1000;
        let worktree = |path: &str| Worktree {
            path: path.into(),
            branch: "hs/a".into(),
            base: "main".into(),
            repo: "/r".into(),
        };
        let thread = |id, path: &str, settled, touched| Thread {
            id,
            settled,
            touched,
            worktree: Some(worktree(path)),
            ..Thread::default()
        };
        let mut state = AppState::default();
        state.spaces.push(Space {
            threads: vec![
                thread(1, "/w/a", true, 0),
                thread(2, "/w/b", true, 0),
                thread(3, "/w/b", false, 0),
                thread(4, "/w/c", true, 3 * day),
            ],
            ..Space::default()
        });
        let idle = state.idle_worktrees(4 * day, 3 * day);
        assert_eq!(idle, vec![(worktree("/w/a"), vec![1])]);
        state.spaces[0].machine = Some("other".into());
        assert!(state.idle_worktrees(4 * day, 3 * day).is_empty());
    }

    #[test]
    fn the_working_shelf_starts_off_and_stays_on_once_switched_on() {
        let old: AppState = serde_json::from_str(r#"{"titles":true}"#).unwrap();
        assert!(!old.working_shelf);
        let on = AppState {
            working_shelf: true,
            ..AppState::default()
        };
        let back: AppState = serde_json::from_str(&serde_json::to_string(&on).unwrap()).unwrap();
        assert!(back.working_shelf);
    }

    #[test]
    fn notifications_start_off_and_then_cover_waiting_and_failed() {
        let old: AppState = serde_json::from_str(r#"{"titles":true}"#).unwrap();
        assert!(!old.notify.on);
        assert!(old.notify.waiting && old.notify.failed && !old.notify.finished);
        let some: AppState = serde_json::from_str(r#"{"notify":{"finished":true}}"#).unwrap();
        assert!(some.notify.waiting && some.notify.finished);
    }

    #[test]
    fn structured_threads_start_on_and_keep_a_later_choice() {
        let old: ComposerPrefs = serde_json::from_str(r#"{"structured":false}"#).unwrap();
        assert!(old.structured);
        let off = ComposerPrefs {
            structured: false,
            ..ComposerPrefs::default()
        };
        let back: ComposerPrefs =
            serde_json::from_str(&serde_json::to_string(&off).unwrap()).unwrap();
        assert!(!back.structured);
    }

    #[test]
    fn old_and_partial_files_still_load() {
        let s: AppState = serde_json::from_str(r#"{"spaces":[{"id":3,"name":"x"}]}"#).unwrap();
        assert_eq!(s.next_id, 1);
        assert_eq!(s.spaces[0].cwd, None);
        assert_eq!(s.sidebar_width, 272.0);
        assert_eq!(s.appearance.theme, "t3");
        assert_eq!(s.appearance.terminal_font_size, 13.0);
        assert!(s.drafts.is_empty());
    }

    #[test]
    fn finds_threads_and_hands_out_fresh_ids() {
        let mut s = AppState::default();
        let space = s.take_id();
        let thread = s.take_id();
        s.spaces.push(Space {
            id: space,
            threads: vec![Thread {
                id: thread,
                kind: ThreadKind::Structured {
                    launch: Launch::new(Agent::Codex, "/w"),
                },
                ..Default::default()
            }],
            ..Default::default()
        });
        let (sp, t) = s.thread(thread).unwrap();
        assert_eq!((sp.id, t.cwd()), (space, &PathBuf::from("/w")));
        assert_eq!(t.journal(), format!("thread-{thread}"));
        let back: AppState = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn terminal_threads_saved_before_agents_ran_in_them_still_load() {
        let t: Thread =
            serde_json::from_str(r#"{"id":1,"kind":{"type":"terminal","cwd":"/w"}}"#).unwrap();
        assert_eq!(t.agent(), None);
        assert_eq!(t.cwd(), &PathBuf::from("/w"));
    }

    #[test]
    fn picks_default_to_the_cli() {
        let mut p = ComposerPrefs::default();
        assert_eq!(p.pick(Agent::Claude).model, "");
        p.set_pick(Pick {
            agent: Agent::Claude,
            model: "m".into(),
            effort: "high".into(),
            fast: false,
        });
        p.set_pick(Pick {
            agent: Agent::Claude,
            model: "n".into(),
            effort: String::new(),
            fast: false,
        });
        assert_eq!(p.picks.len(), 1);
        assert_eq!(p.pick(Agent::Claude).model, "n");
    }

    #[test]
    fn archived_spaces_come_back_with_their_threads_settled() {
        let thread = |id| Thread {
            id,
            created: 5,
            ..Thread::default()
        };
        let mut st = AppState {
            spaces: vec![
                Space {
                    id: 1,
                    archived: true,
                    threads: vec![thread(10), thread(11)],
                    ..Space::default()
                },
                Space {
                    id: 2,
                    threads: vec![thread(20)],
                    ..Space::default()
                },
            ],
            ..AppState::default()
        };
        assert!(st.settle_archived());
        assert!(!st.spaces[0].archived);
        assert!(st.spaces[0].threads.iter().all(|t| t.settled));
        assert!(!st.spaces[1].threads[0].settled);
        // a second load finds nothing to do
        assert!(!st.settle_archived());
    }

    #[test]
    fn snoozes_wake_when_due_and_come_back_on_top() {
        let snoozed = |id, snooze| Thread {
            id,
            created: 100,
            snooze: Some(snooze),
            ..Thread::default()
        };
        let mut st = AppState {
            spaces: vec![Space {
                threads: vec![
                    snoozed(1, Snooze::Time { at: 500 }),
                    snoozed(2, Snooze::Time { at: 2000 }),
                    snoozed(3, Snooze::Done),
                    snoozed(5, Snooze::Forever),
                    Thread {
                        id: 4,
                        created: 900,
                        ..Thread::default()
                    },
                ],
                ..Space::default()
            }],
            ..AppState::default()
        };
        // only the one whose time came; "until it finishes" waits for its turn
        assert_eq!(st.wake_due(1000, false), [1]);
        let woke = st.thread(1).unwrap().1;
        assert!(woke.active());
        assert!(woke.rank() > st.thread(4).unwrap().1.rank());
        // after a restart no turn is left to finish, so that one wakes too
        assert_eq!(st.wake_due(1000, true), [3]);
        assert_eq!(st.wake_due(3000, false), [2]);
        // one with no end waits for a person, even after a restart
        assert!(st.wake_due(u64::MAX, true).is_empty());
        assert!(st.thread(5).unwrap().1.snooze.is_some());
    }

    #[test]
    fn a_state_saved_with_a_grid_still_loads() {
        // spaces used to keep a grid of panes; it is skipped now
        let json = r#"{"spaces":[{"id":1,"name":"a","grid":{"panes":[{"type":"thread","id":2}],"layouts":{"2":"cols"}}}]}"#;
        let s: AppState = serde_json::from_str(json).unwrap();
        assert_eq!(s.spaces[0].name, "a");
    }

    #[test]
    fn a_tab_from_a_newer_build_is_left_out() {
        let json =
            r#"{"dock":{"open":true,"tab":"whiteboard","tabs":["files","whiteboard","git"]}}"#;
        let s: AppState = serde_json::from_str(json).unwrap();
        assert!(s.dock.open);
        assert_eq!(s.dock.tabs, [DockTab::Files, DockTab::Git]);
        assert_eq!(s.dock.tab, None);
        let json = r#"{"dock":{"tab":"git","tabs":["git"]}}"#;
        let s: AppState = serde_json::from_str(json).unwrap();
        assert_eq!(s.dock.front(), Some(DockTab::Git));
    }

    #[test]
    fn a_dock_saved_with_one_tab_opens_on_its_home_page() {
        let json = r#"{"dock":{"open":true,"width":300,"tab":"git"}}"#;
        let mut s: AppState = serde_json::from_str(json).unwrap();
        assert_eq!(s.dock.front(), None);
        s.dock.show(DockTab::Files);
        s.dock.show(DockTab::Git);
        s.dock.show(DockTab::Files);
        assert_eq!(s.dock.tabs, [DockTab::Files, DockTab::Git]);
        assert_eq!(s.dock.front(), Some(DockTab::Files));
    }
}
