// Git records the dock and the composer show.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Worktree {
    pub path: PathBuf,
    pub branch: String,
    /// The branch it was made from, which a merge goes back into.
    pub base: String,
    /// The repo's own checkout, where `base` is merged.
    pub repo: PathBuf,
}

impl Worktree {
    /// Still on the branch it was made with, `hs/` and a random token, which takes the thread's
    /// title once the thread has one.
    pub fn placeholder(&self) -> bool {
        self.branch
            .strip_prefix("hs/")
            .is_some_and(|t| t.len() == 8 && t.bytes().all(|b| b.is_ascii_hexdigit()))
    }
}

/// A pull request as `gh` lists it, for the thread whose branch it comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    pub branch: String,
    pub url: String,
    pub state: PrState,
    pub checks: Checks,
    #[serde(default)]
    pub review: Review,
    /// The branch it merges into.
    #[serde(default)]
    pub base: String,
}

/// What its reviewers have decided, as GitHub sums it up.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Review {
    /// No review asked for and none given.
    #[default]
    None,
    Required,
    Approved,
    ChangesRequested,
}

/// One check on a pull request, with the page that shows its run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub name: String,
    pub state: Checks,
    pub url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MergeMethod {
    Squash,
    Merge,
    Rebase,
}

impl MergeMethod {
    pub fn name(self) -> &'static str {
        match self {
            Self::Squash => "Squash",
            Self::Merge => "Merge commit",
            Self::Rebase => "Rebase",
        }
    }
}

/// What the app can do to a pull request on GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "camelCase")]
pub enum PrAction {
    /// `delete_branch` removes the branch on GitHub, never the local one.
    Merge {
        method: MergeMethod,
        #[serde(rename = "deleteBranch")]
        delete_branch: bool,
    },
    /// A draft becomes ready for review.
    Ready,
    /// Runs the failed jobs of its checks again.
    RerunFailed,
}

/// A pull request's checks one by one, and the ways its repo lets it merge.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrDetail {
    pub checks: Vec<Check>,
    pub methods: Vec<MergeMethod>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PrState {
    Open,
    Draft,
    Merged,
    Closed,
}

/// What its checks add up to: any failing is failing, then any still running is pending.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Checks {
    None,
    Pending,
    Passing,
    Failing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorktreeAction {
    Merge,
    PullRequest,
    Remove,
}

/// One changed file in a working tree, with line counts where git has them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub path: String,
    /// Raw porcelain XY code: X is staged, Y unstaged (`M `, ` M`, `??`, `R `...).
    pub status: String,
    pub added: u32,
    pub removed: u32,
}

/// The current branch and how far it is from its upstream.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchInfo {
    pub branch: String,
    pub ahead: u32,
    pub behind: u32,
    pub upstream: bool,
    pub is_repo: bool,
}

/// Suggested defaults for a new pull request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrDefaults {
    pub head: String,
    pub base: String,
    pub title: String,
    pub body: String,
    /// Choices for the base picker.
    pub branches: Vec<String>,
    /// Whether the current branch has an upstream.
    pub pushed: bool,
    /// head == base, so no pull request is possible.
    pub on_default: bool,
}

/// An issue as `gh` lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub number: u64,
    pub title: String,
    pub open: bool,
    pub url: String,
    pub author: String,
    pub labels: Vec<String>,
    pub comments: u32,
}

/// What an issue says, and what was said under it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueDetail {
    pub body: String,
    pub notes: Vec<IssueNote>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueNote {
    pub author: String,
    pub body: String,
}

/// Everything the "initialize repository" flow asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitRepo {
    pub name: String,
    pub branch: String,
    /// File contents; empty means don't add one.
    pub gitignore: String,
    pub readme: bool,
    pub commit: bool,
    pub commit_msg: String,
    pub github: bool,
    pub private: bool,
    pub description: String,
}

/// What a file action in the dock does. An empty path means every file (discard refuses that).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FileOp {
    Stage,
    Unstage,
    Discard,
}
