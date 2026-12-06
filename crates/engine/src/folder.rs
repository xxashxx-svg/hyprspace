// Folder requests from the dock, the viewer and the Open button. Each one reads the disk or runs
// git, so it goes to the blocking pool and answers with its own event. Git calls that write take
// one lock: two ticks in quick succession would otherwise race for git's index.lock and one would
// fail. Reads (status, a diff) skip it: git runs with optional locks off (`git::git_cmd`), so they
// never take index.lock, and a diff the user clicked doesn't wait behind the sidebar's polls.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use futures::channel::mpsc::UnboundedSender;
use hyprspace_proto::Event;
use hyprspace_proto::folder::{
    DiffScope, DirEntry, FolderCommand, FolderEvent, GitStatus, SaveError,
};
use hyprspace_proto::git::FileOp;

use crate::{git, open};

/// The viewer reads text up to this size; past it the file goes to an editor.
const MAX_FILE: u64 = 2_000_000;
const MAX_LISTED: usize = 20_000;
const SKIPPED: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    ".venv",
    "__pycache__",
];

fn list_files(cwd: &Path) -> Vec<String> {
    if let Ok(mut files) = git::ls_files(cwd)
        && !files.is_empty()
    {
        files.truncate(MAX_LISTED);
        return files;
    }
    let mut files = Vec::new();
    let mut dirs = vec![(cwd.to_path_buf(), String::new())];
    while let Some((dir, rel)) = dirs.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let path = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            match entry.file_type() {
                Ok(t) if t.is_dir() && !SKIPPED.contains(&name.as_str()) => {
                    dirs.push((entry.path(), path));
                }
                Ok(t) if t.is_file() => files.push(path),
                _ => {}
            }
            if files.len() >= MAX_LISTED {
                return files;
            }
        }
    }
    files.sort();
    files
}

#[derive(Clone, Default)]
pub struct Folders {
    git: Arc<Mutex<()>>,
    watch: crate::watch::Watch,
    /// The state folder, where shelved worktrees are recorded.
    dir: PathBuf,
}

impl Folders {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            ..Self::default()
        }
    }

    pub fn handle(&self, cmd: FolderCommand, tx: UnboundedSender<Event>) {
        if let FolderCommand::Watch { cwds } = cmd {
            let watch = self.watch.clone();
            tokio::task::spawn_blocking(move || watch.set(cwds, tx));
            return;
        }
        if let FolderCommand::Search { id, .. } = &cmd {
            crate::search::NEWEST.store(*id, std::sync::atomic::Ordering::Relaxed);
        }
        let (lock, dir) = (self.git.clone(), self.dir.clone());
        tokio::task::spawn_blocking(move || {
            match &cmd {
                FolderCommand::ShelveWorktree { worktree } => {
                    let _g = lock.lock().unwrap_or_else(|e| e.into_inner());
                    if git::shelve(worktree).is_ok() {
                        crate::shelf::record(&dir, worktree);
                    }
                    return;
                }
                FolderCommand::Worktree { worktree, .. } => {
                    crate::shelf::restore(&dir, &worktree.path)
                }
                _ => {}
            }
            for event in run(cmd, &lock) {
                let _ = tx.unbounded_send(Event::Folder(event));
            }
        });
    }
}

fn run(cmd: FolderCommand, lock: &Mutex<()>) -> Vec<FolderEvent> {
    let git_lock = || lock.lock().unwrap_or_else(|e| e.into_inner());
    match cmd {
        FolderCommand::Watch { .. } | FolderCommand::ShelveWorktree { .. } => Vec::new(),
        FolderCommand::ListDir { path } => {
            let entries = list_dir(&path);
            vec![FolderEvent::Dir { path, entries }]
        }
        FolderCommand::ListFiles { cwd } => {
            let files = list_files(&cwd);
            vec![FolderEvent::Files { cwd, files }]
        }
        FolderCommand::ReadFile { path } => {
            let text = read_file(&path);
            vec![FolderEvent::File { path, text }]
        }
        FolderCommand::WriteFile { path, text, expect } => {
            let result = write_file(&path, &text, expect.as_deref());
            vec![FolderEvent::Saved { path, result }]
        }
        FolderCommand::GitStatus { cwd } => {
            let status = status(&cwd);
            vec![FolderEvent::Git { cwd, status }]
        }
        FolderCommand::Stage { cwd, path, stage } => {
            let op = if stage {
                FileOp::Stage
            } else {
                FileOp::Unstage
            };
            let _g = git_lock();
            // the path is relative to the repo root, like the diff's
            let result = git::root(&cwd)
                .ok_or_else(|| "This folder is not a git repository.".to_string())
                .and_then(|root| git::file_op(&root, op, &path))
                .map(|_| String::new());
            done(cwd, result)
        }
        FolderCommand::Commit {
            cwd,
            message,
            push,
            stage_all,
        } => {
            let _g = git_lock();
            let result = git::commit(&cwd, &message, push, stage_all);
            done(cwd, result)
        }
        FolderCommand::Push { cwd } => {
            let _g = git_lock();
            let result = git::push(&cwd);
            done(cwd, result)
        }
        FolderCommand::Diff { cwd, path } => {
            let text = diff(&cwd, &path);
            vec![FolderEvent::Diff { cwd, path, text }]
        }
        FolderCommand::Changes { cwd, path, scope } => {
            let text = git::scoped_diff(&cwd, &path, &scope);
            let base = match scope {
                DiffScope::Uncommitted => None,
                _ => git::base(&cwd).map(|(name, _)| name),
            };
            vec![FolderEvent::Changes {
                cwd,
                path,
                scope,
                text,
                base,
            }]
        }
        FolderCommand::AddWorktree {
            request,
            cwd,
            base,
            setup,
            ..
        } => {
            let result = {
                let _g = git_lock();
                git::create_worktree(&cwd, base.as_deref())
            };
            let setup_failed = result
                .as_ref()
                .ok()
                .and_then(|wt| git::prepare(wt, setup.as_deref()).err());
            vec![FolderEvent::WorktreeAdded {
                request,
                result,
                setup_failed,
            }]
        }
        FolderCommand::RenameBranch { worktree, title } => {
            let _g = git_lock();
            match git::name_branch(&worktree, &title) {
                Ok(to) => vec![
                    FolderEvent::Git {
                        cwd: worktree.path.clone(),
                        status: status(&worktree.path),
                    },
                    FolderEvent::BranchRenamed {
                        path: worktree.path,
                        from: worktree.branch,
                        to,
                    },
                ],
                Err(_) => Vec::new(),
            }
        }
        FolderCommand::Happened { cwd, when } => {
            let items = git::happened(&cwd, &when);
            vec![FolderEvent::Happened { cwd, when, items }]
        }
        FolderCommand::Search { cwd, query, id } => {
            let mut files = list_files(&cwd);
            files.sort();
            let newest = (id, &crate::search::NEWEST);
            match crate::search::search(&cwd, &files, &query, newest) {
                Some((hits, more)) => vec![FolderEvent::Found {
                    cwd,
                    id,
                    hits,
                    more,
                }],
                None => Vec::new(),
            }
        }
        FolderCommand::PullRequests { cwd } => {
            let prs = git::pull_requests(&cwd);
            vec![FolderEvent::PullRequests { cwd, prs }]
        }
        FolderCommand::PrDefaults { cwd } => {
            let result = git::pr_defaults(&cwd);
            vec![FolderEvent::PrDefaults { cwd, result }]
        }
        FolderCommand::CreatePr {
            cwd,
            title,
            body,
            base,
            draft,
        } => {
            let result = {
                let _g = git_lock();
                git::create_pr(&cwd, &title, &body, &base, draft, true)
            }
            .map(|url| format!("Opened {url}"));
            vec![FolderEvent::PrDone { cwd, result }]
        }
        FolderCommand::PrDetail { cwd, number } => {
            let detail = git::pr_detail(&cwd, number);
            vec![FolderEvent::PrDetail {
                cwd,
                number,
                detail,
            }]
        }
        FolderCommand::Pr {
            cwd,
            number,
            action,
        } => {
            let result = match git::pull_requests(&cwd)
                .into_iter()
                .find(|p| p.number == number)
            {
                Some(pr) => git::pr_act(&cwd, &pr, action),
                None => Err(format!("Couldn't find pull request #{number}.")),
            };
            vec![FolderEvent::PrDone { cwd, result }]
        }
        FolderCommand::Issues { cwd, closed } => {
            let result = git::issues(&cwd, closed);
            vec![FolderEvent::Issues {
                cwd,
                closed,
                result,
            }]
        }
        FolderCommand::Issue { cwd, number } => {
            let result = git::issue(&cwd, number);
            vec![FolderEvent::Issue {
                cwd,
                number,
                result,
            }]
        }
        FolderCommand::CreateIssue { cwd, title, body } => {
            let result = git::create_issue(&cwd, &title, &body).map(|url| format!("Opened {url}"));
            vec![FolderEvent::IssueDone { cwd, result }]
        }
        FolderCommand::SetIssue { cwd, number, open } => {
            let result = git::set_issue(&cwd, number, open);
            vec![FolderEvent::IssueDone { cwd, result }]
        }
        FolderCommand::Branches { cwd } => {
            let branches = git::branches(&cwd);
            vec![FolderEvent::Branches { cwd, branches }]
        }
        FolderCommand::Worktree {
            worktree,
            action,
            message,
        } => {
            let _g = git_lock();
            let result = git::finish_worktree(&worktree, action, &message);
            vec![FolderEvent::WorktreeDone {
                path: worktree.path,
                action,
                result,
            }]
        }
        FolderCommand::Openers => vec![FolderEvent::Openers {
            openers: open::openers(),
        }],
        FolderCommand::OpenIn { opener, path } => match open::open_in(opener, &path) {
            Ok(()) => vec![],
            Err(message) => vec![FolderEvent::OpenFailed { message }],
        },
    }
}

/// The answer to a git change, then the tree as it now stands. Called with the git lock held.
fn done(cwd: std::path::PathBuf, result: git::Result<String>) -> Vec<FolderEvent> {
    let status = status(&cwd);
    vec![
        FolderEvent::GitDone {
            cwd: cwd.clone(),
            result,
        },
        FolderEvent::Git { cwd, status },
    ]
}

pub(crate) fn status(cwd: &Path) -> GitStatus {
    let Some(root) = root(cwd) else {
        return GitStatus::default();
    };
    // the root proves it is a repo, so skip the checks `changes` and `branch_info` make
    let (mut changes, branch) = git::summary_in_repo(cwd).unwrap_or_else(|_| {
        roots().remove(cwd);
        (Vec::new(), git::branch_in_repo(cwd))
    });
    changes.sort_by(|a, b| a.path.cmp(&b.path));
    GitStatus {
        root: Some(root),
        branch,
        changes,
    }
}

type Roots = HashMap<PathBuf, (PathBuf, PathBuf)>;

fn roots() -> MutexGuard<'static, Roots> {
    static ROOTS: OnceLock<Mutex<Roots>> = OnceLock::new();
    ROOTS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn root(cwd: &Path) -> Option<PathBuf> {
    let Some(marker) = cwd
        .ancestors()
        .find(|d| d.join(".git").exists())
        .map(Path::to_path_buf)
    else {
        return git::root(cwd);
    };
    if let Some((seen, root)) = roots().get(cwd)
        && *seen == marker
    {
        return Some(root.clone());
    }
    let root = git::root(cwd)?;
    roots().insert(cwd.to_path_buf(), (marker, root.clone()));
    Some(root)
}

/// `path` is relative to the repo root (it came from `status`), but git resolves paths after
/// `--` against the folder it runs in, so run it at the root.
fn diff(cwd: &Path, path: &str) -> Result<String, String> {
    let root = git::root(cwd).ok_or("This folder is not a git repository.")?;
    git::diff(&root, path)
}

/// One level of a folder: folders first, then files, each by name ignoring case. `.git` is left
/// out; nobody browses it from a file tree.
pub(crate) fn make_dir(path: &Path) -> Result<Vec<DirEntry>, String> {
    std::fs::create_dir(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => "Something here already has that name.".to_string(),
        _ => e.to_string(),
    })?;
    list_dir(path)
}

pub(crate) fn list_dir(path: &Path) -> Result<Vec<DirEntry>, String> {
    let rd = std::fs::read_dir(path).map_err(|e| e.to_string())?;
    let mut out: Vec<(String, DirEntry)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if name == ".git" {
                return None;
            }
            // file_type comes with the entry; following a link to a folder needs a stat
            let dir = e.file_type().is_ok_and(|t| t.is_dir())
                || (e.file_type().is_ok_and(|t| t.is_symlink()) && e.path().is_dir());
            Some((name.to_lowercase(), DirEntry { name, dir }))
        })
        .collect();
    out.sort_by(|(ka, a), (kb, b)| b.dir.cmp(&a.dir).then_with(|| ka.cmp(kb)));
    Ok(out.into_iter().map(|(_, e)| e).collect())
}

/// A text file, refusing what the viewer can't show: big files and binaries (a NUL byte).
fn read_file(path: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.is_dir() {
        return Err("That is a folder.".into());
    }
    if meta.len() > MAX_FILE {
        return Err("This file is over 2 MB, too big to show here.".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.contains(&0) {
        return Err("This looks like a binary file.".into());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Writes `text` over `path` if the file still holds `expect`. The viewer reads files lossily,
/// so a file that isn't UTF-8 is refused: writing its text back would change bytes the user
/// never touched.
fn write_file(path: &Path, text: &str, expect: Option<&str>) -> Result<(), SaveError> {
    let failed = |e: std::io::Error| SaveError::Failed(e.to_string());
    let now = std::fs::read(path).map_err(failed)?;
    let now = String::from_utf8(now).map_err(|_| {
        SaveError::Failed("This file isn't UTF-8 text, so it can't be saved here.".into())
    })?;
    if expect.is_some_and(|e| e != now) {
        return Err(SaveError::Changed);
    }
    std::fs::write(path, text).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::testing;

    fn run1(cmd: FolderCommand) -> Vec<FolderEvent> {
        run(cmd, &Mutex::new(()))
    }

    #[test]
    fn makes_a_folder_once() {
        let dir = tempfile::tempdir().unwrap();
        let new = dir.path().join("fresh");
        assert_eq!(make_dir(&new), Ok(Vec::new()));
        assert!(new.is_dir());
        assert_eq!(
            make_dir(&new),
            Err("Something here already has that name.".to_string())
        );
    }

    #[test]
    fn lists_folders_first_without_git() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        std::fs::create_dir(dir.path().join("zeta")).unwrap();
        std::fs::write(dir.path().join("B.txt"), "").unwrap();
        std::fs::write(dir.path().join("a.txt"), "").unwrap();
        let names: Vec<_> = list_dir(dir.path())
            .unwrap()
            .into_iter()
            .map(|e| (e.name, e.dir))
            .collect();
        assert_eq!(
            names,
            [
                ("zeta".to_string(), true),
                ("a.txt".to_string(), false),
                ("B.txt".to_string(), false)
            ]
        );
        assert!(list_dir(&dir.path().join("missing")).is_err());
    }

    #[test]
    fn reads_text_and_refuses_binaries() {
        let dir = tempfile::tempdir().unwrap();
        let text = dir.path().join("a.rs");
        let bin = dir.path().join("a.bin");
        std::fs::write(&text, "fn main() {}\n").unwrap();
        std::fs::write(&bin, [1u8, 0, 2]).unwrap();
        assert_eq!(read_file(&text).unwrap(), "fn main() {}\n");
        assert!(read_file(&bin).unwrap_err().contains("binary"));
        assert!(read_file(dir.path()).is_err());
    }

    #[test]
    fn saves_only_over_what_it_read() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.md");
        std::fs::write(&file, "one\n").unwrap();
        assert_eq!(write_file(&file, "two\n", Some("one\n")), Ok(()));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "two\n");
        // changed outside since it was read: left alone, unless told to write anyway
        assert_eq!(
            write_file(&file, "three\n", Some("one\n")),
            Err(SaveError::Changed)
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "two\n");
        assert_eq!(write_file(&file, "three\n", None), Ok(()));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "three\n");
        // bytes that aren't UTF-8 would not survive the round trip
        let latin = dir.path().join("b.txt");
        std::fs::write(&latin, [b'a', 0xE9, b'\n']).unwrap();
        assert!(matches!(
            write_file(&latin, "a\n", None),
            Err(SaveError::Failed(_))
        ));
        assert_eq!(std::fs::read(&latin).unwrap(), [b'a', 0xE9, b'\n']);
    }

    #[test]
    fn stages_commits_and_pushes_to_a_local_remote() {
        let dir = tempfile::tempdir().unwrap();
        let (remote, cwd) = (dir.path().join("remote.git"), dir.path().join("work"));
        std::fs::create_dir_all(&cwd).unwrap();
        testing::bare(&remote);
        testing::repo(&cwd);
        std::fs::create_dir(cwd.join("src")).unwrap();
        std::fs::write(cwd.join("src/a.rs"), "one\n").unwrap();
        testing::commit_all(&cwd, "first");
        testing::push_upstream(&cwd, &remote);

        // a change in a subfolder, asked about from that subfolder
        let sub = cwd.join("src");
        std::fs::write(sub.join("a.rs"), "one\ntwo\n").unwrap();
        let [FolderEvent::Git { status, .. }] =
            &run1(FolderCommand::GitStatus { cwd: sub.clone() })[..]
        else {
            panic!("no status")
        };
        assert_eq!(status.changes.len(), 1);
        assert_eq!(status.changes[0].path, "src/a.rs");
        assert!(!status.changes[0].staged());
        assert_eq!(status.branch.ahead, 0);

        let [FolderEvent::Diff { text, .. }] = &run1(FolderCommand::Diff {
            cwd: sub.clone(),
            path: "src/a.rs".into(),
        })[..] else {
            panic!("no diff")
        };
        assert!(text.as_ref().unwrap().contains("+two"));

        let out = run1(FolderCommand::Stage {
            cwd: sub.clone(),
            path: "src/a.rs".into(),
            stage: true,
        });
        assert!(
            matches!(&out[0], FolderEvent::GitDone { result: Ok(_), .. }),
            "{out:?}"
        );
        let FolderEvent::Git { status, .. } = &out[1] else {
            panic!("no status after staging")
        };
        assert!(status.changes[0].staged());

        let out = run1(FolderCommand::Commit {
            cwd: sub.clone(),
            message: "Add two\n\nThe second line.".into(),
            push: false,
            stage_all: false,
        });
        assert_eq!(
            out[0],
            FolderEvent::GitDone {
                cwd: sub.clone(),
                result: Ok("Changes committed.".into())
            }
        );
        let FolderEvent::Git { status, .. } = &out[1] else {
            panic!("no status after commit")
        };
        assert!(status.changes.is_empty());
        assert_eq!(status.branch.ahead, 1);

        let out = run1(FolderCommand::Push { cwd: sub.clone() });
        assert!(
            matches!(&out[0], FolderEvent::GitDone { result: Ok(_), .. }),
            "{out:?}"
        );
        let FolderEvent::Git { status, .. } = &out[1] else {
            panic!("no status after push")
        };
        assert_eq!(status.branch.ahead, 0);
        let log = std::process::Command::new("git")
            .arg("-C")
            .arg(&remote)
            .args(["log", "-1", "--format=%s"])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&log.stdout).trim(), "Add two");

        // nothing staged: stage_all takes a new file and a change in the one step
        std::fs::write(cwd.join("b.rs"), "new\n").unwrap();
        std::fs::write(sub.join("a.rs"), "one\ntwo\nthree\n").unwrap();
        let out = run1(FolderCommand::Commit {
            cwd: cwd.clone(),
            message: "Add three".into(),
            push: false,
            stage_all: true,
        });
        assert!(
            matches!(&out[0], FolderEvent::GitDone { result: Ok(_), .. }),
            "{out:?}"
        );
        let FolderEvent::Git { status, .. } = &out[1] else {
            panic!("no status after the commit")
        };
        assert!(status.changes.is_empty());
    }

    #[test]
    fn outside_a_repo_the_status_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(status(dir.path()), GitStatus::default());
        assert!(diff(dir.path(), "a").is_err());
    }
}
