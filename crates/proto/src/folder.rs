// Requests about a folder on disk: the dock's file tree and git tab, the file viewer, and opening
// the folder in another app. They ride the channel as one `Command::Folder` and one
// `Event::Folder`, each answer naming the path it is about so it lands on the view that asked.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::git::{
    BranchInfo, FileChange, Issue, IssueDetail, PrAction, PrDefaults, PrDetail, PullRequest,
    Worktree, WorktreeAction,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum FolderCommand {
    /// One level of a folder. Answered with `Dir`.
    ListDir {
        path: PathBuf,
    },
    /// Every file under `cwd`, as paths relative to it, for mentions. Answered with `Files`.
    ListFiles {
        cwd: PathBuf,
    },
    /// Replaces the last list. Each folder is answered with `Git` when its files change.
    Watch {
        cwds: Vec<PathBuf>,
    },
    /// A text file for the viewer. Answered with `File`.
    ReadFile {
        path: PathBuf,
    },
    /// The viewer's edits to a file, written only while the file still holds `expect` (what the
    /// viewer read or last saved), so a change made outside in the meantime is never written
    /// over. `expect: None` writes whatever is there. Answered with `Saved`.
    WriteFile {
        path: PathBuf,
        text: String,
        expect: Option<String>,
    },
    /// The branch and changed files of the repo holding `cwd`. Answered with `Git`.
    GitStatus {
        cwd: PathBuf,
    },
    /// Stage or unstage one file, or every file when `path` is empty. Answered with `GitDone`.
    Stage {
        cwd: PathBuf,
        path: String,
        stage: bool,
    },
    /// Commit what is staged, or everything when `stage_all`, then push when asked. Answered
    /// with `GitDone`.
    Commit {
        cwd: PathBuf,
        message: String,
        push: bool,
        #[serde(
            default,
            rename = "stageAll",
            skip_serializing_if = "std::ops::Not::not"
        )]
        stage_all: bool,
    },
    Push {
        cwd: PathBuf,
    },
    /// One file's working tree diff, `path` relative to the repo. Answered with `Diff`.
    Diff {
        cwd: PathBuf,
        path: String,
    },
    /// A diff of the repo holding `cwd` in `scope`: one file, or every file when `path` is empty.
    /// `path` is relative to the repo. Answered with `Changes`.
    Changes {
        cwd: PathBuf,
        path: String,
        scope: DiffScope,
    },
    /// A worktree off the repo holding `cwd`, started from `base` or the branch `cwd` is on. Its
    /// folder and placeholder branch get a random token, since `name` is still the prompt.
    /// Answered with `WorktreeAdded`.
    AddWorktree {
        request: u64,
        cwd: PathBuf,
        name: String,
        #[serde(default)]
        base: Option<String>,
        /// The space's command to run in the new worktree before its agent starts.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        setup: Option<String>,
    },
    /// The recent pull requests of the repo holding `cwd`, through `gh`. Answered with
    /// `PullRequests`, empty when gh is missing or the repo isn't on GitHub.
    PullRequests {
        cwd: PathBuf,
    },
    /// What a new pull request for the branch `cwd` is on would start with. Answered with
    /// `PrDefaults`.
    PrDefaults {
        cwd: PathBuf,
    },
    /// Push the branch `cwd` is on and open a pull request for it. Answered with `PrDone`.
    CreatePr {
        cwd: PathBuf,
        title: String,
        body: String,
        base: String,
        draft: bool,
    },
    /// One pull request's checks and the ways it can merge. Answered with `PrDetail`.
    PrDetail {
        cwd: PathBuf,
        number: u64,
    },
    /// Merge a pull request, mark it ready, or run its failed checks again. Answered with
    /// `PrDone`.
    Pr {
        cwd: PathBuf,
        number: u64,
        action: PrAction,
    },
    /// The open or closed issues of the repo holding `cwd`, through `gh`. Answered with `Issues`.
    Issues {
        cwd: PathBuf,
        closed: bool,
    },
    /// One issue's text and comments. Answered with `Issue`.
    Issue {
        cwd: PathBuf,
        number: u64,
    },
    /// Open an issue. Answered with `IssueDone`.
    CreateIssue {
        cwd: PathBuf,
        title: String,
        body: String,
    },
    /// Close or reopen an issue. Answered with `IssueDone`.
    SetIssue {
        cwd: PathBuf,
        number: u64,
        open: bool,
    },
    /// Every line under `cwd` holding `query`. Lowercase matches any case; a capital makes it
    /// exact. A search with another `id` ends this one. Answered with `Found`, unless it was ended.
    Search {
        cwd: PathBuf,
        query: String,
        id: u64,
    },
    /// What a scheduled task's watch looks for in the repo holding `cwd`, through `gh`. Answered
    /// with `Happened`, newest first.
    Happened {
        cwd: PathBuf,
        when: crate::schedule::When,
    },
    /// The repo's local branches a worktree can start from. Answered with `Branches`.
    Branches {
        cwd: PathBuf,
    },
    /// Remove the folder of a worktree no thread is using and keep its branch, when nothing in it
    /// is uncommitted. The folder comes back at the same path before a session or terminal opens
    /// there. Not answered.
    ShelveWorktree {
        worktree: Worktree,
    },
    /// Name a worktree's placeholder branch after its thread's `title`, while the branch has no
    /// upstream. Answered with `BranchRenamed` when it was renamed.
    RenameBranch {
        worktree: Worktree,
        title: String,
    },
    /// Merge a worktree's branch, open a pull request for it, or remove it. Work not yet
    /// committed is committed first with `message`. Answered with `WorktreeDone`.
    Worktree {
        worktree: Worktree,
        action: WorktreeAction,
        message: String,
    },
    /// Which apps can open a folder here. Answered with `Openers`.
    Openers,
    /// Open `path`, a folder, in `opener`. Answered only when that fails.
    OpenIn {
        opener: Opener,
        path: PathBuf,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum FolderEvent {
    Dir {
        path: PathBuf,
        entries: Result<Vec<DirEntry>, String>,
    },
    File {
        path: PathBuf,
        text: Result<String, String>,
    },
    Files {
        cwd: PathBuf,
        files: Vec<String>,
    },
    Saved {
        path: PathBuf,
        result: Result<(), SaveError>,
    },
    Git {
        cwd: PathBuf,
        status: GitStatus,
    },
    /// A stage, commit or push ended: a line for the UI, or git's reason. A fresh `Git` for the
    /// same `cwd` follows either way.
    GitDone {
        cwd: PathBuf,
        result: Result<String, String>,
    },
    Diff {
        cwd: PathBuf,
        path: String,
        text: Result<String, String>,
    },
    /// `base` names the branch `Branch` compares with, and comes with `Run` and `Branch`
    /// answers. None on that branch, or in a repo with no default branch to find.
    Changes {
        cwd: PathBuf,
        path: String,
        scope: DiffScope,
        text: Result<String, String>,
        base: Option<String>,
    },
    Branches {
        cwd: PathBuf,
        branches: Vec<String>,
    },
    WorktreeAdded {
        request: u64,
        result: Result<Worktree, String>,
        /// Why the setup command failed. The worktree is there either way.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        setup_failed: Option<String>,
    },
    WorktreeDone {
        path: PathBuf,
        action: WorktreeAction,
        result: Result<String, String>,
    },
    BranchRenamed {
        path: PathBuf,
        from: String,
        to: String,
    },
    PullRequests {
        cwd: PathBuf,
        prs: Vec<PullRequest>,
    },
    PrDefaults {
        cwd: PathBuf,
        result: Result<PrDefaults, String>,
    },
    PrDetail {
        cwd: PathBuf,
        number: u64,
        detail: PrDetail,
    },
    /// A pull request was made or changed: a line for the UI, or the reason it wasn't.
    PrDone {
        cwd: PathBuf,
        result: Result<String, String>,
    },
    Happened {
        cwd: PathBuf,
        when: crate::schedule::When,
        items: Vec<crate::schedule::Happening>,
    },
    Issues {
        cwd: PathBuf,
        closed: bool,
        result: Result<Vec<Issue>, String>,
    },
    Issue {
        cwd: PathBuf,
        number: u64,
        result: Result<IssueDetail, String>,
    },
    /// An issue was opened, closed or reopened: a line for the UI, or gh's reason.
    IssueDone {
        cwd: PathBuf,
        result: Result<String, String>,
    },
    /// `more` when the search stopped at its limit.
    Found {
        cwd: PathBuf,
        id: u64,
        hits: Vec<Hit>,
        more: bool,
    },
    Openers {
        openers: Vec<Opener>,
    },
    OpenFailed {
        message: String,
    },
}

/// How much a diff covers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "scope", rename_all = "camelCase")]
pub enum DiffScope {
    /// One run's changes, between the snapshots its `RunEvent::Changes` carried.
    Run { before: String, after: String },
    /// The working tree against the last commit, new files included.
    Uncommitted,
    /// The working tree against where the branch left the default branch.
    Branch,
}

/// Why a save didn't happen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "why", content = "message", rename_all = "camelCase")]
pub enum SaveError {
    /// The file no longer holds what the viewer read: something else changed it.
    Changed,
    /// The disk refused, or the file isn't text the viewer can write back unchanged.
    Failed(String),
}

/// One entry of a folder listing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirEntry {
    pub name: String,
    pub dir: bool,
}

/// A working tree as the git tab shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatus {
    /// The repo's top folder. The change paths are relative to it. None outside a repo.
    pub root: Option<PathBuf>,
    pub branch: BranchInfo,
    /// Sorted by path, so a row stays put when its file is staged.
    pub changes: Vec<FileChange>,
}

impl FileChange {
    /// Something of this file is staged (git's X column).
    pub fn staged(&self) -> bool {
        !matches!(self.status.as_bytes().first(), Some(b' ' | b'?') | None)
    }
}

/// An app that opens a folder: a code editor, or the system's file manager.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Opener {
    #[default]
    VsCode,
    Cursor,
    /// Explorer on Windows, Finder on macOS.
    Files,
}

impl Opener {
    pub const ALL: [Opener; 3] = [Opener::VsCode, Opener::Cursor, Opener::Files];

    pub fn name(self) -> &'static str {
        match self {
            Opener::VsCode => "VS Code",
            Opener::Cursor => "Cursor",
            Opener::Files if cfg!(target_os = "macos") => "Finder",
            Opener::Files => "Explorer",
        }
    }
}

/// One line a search found. `text` is the line without its indent, cut around the match when it
/// is long; `start` and `len` are the match's bytes in it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub path: String,
    pub line: u32,
    pub text: String,
    pub start: u32,
    pub len: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staged_reads_the_index_column() {
        let c = |s: &str| FileChange {
            path: "a".into(),
            status: s.into(),
            added: 0,
            removed: 0,
        };
        assert!(c("M ").staged() && c("A ").staged() && c("MM").staged());
        assert!(!c(" M").staged() && !c("??").staged());
    }

    #[test]
    fn names_are_plain() {
        assert_eq!(Opener::VsCode.name(), "VS Code");
        assert!(["Explorer", "Finder"].contains(&Opener::Files.name()));
    }
}
