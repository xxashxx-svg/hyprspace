// A repo's recent pull requests through the user's own `gh`, for each thread's branch to show its
// pull request and its checks, and what the app does to one: merge it, mark it ready, run its
// failed checks again.

use std::path::Path;

use hyprspace_proto::git::{
    Check, Checks, MergeMethod, PrAction, PrDetail, PrState, PullRequest, Review,
};
use serde_json::Value;

use super::{NO_GH, Result};

/// The newest first. Empty when gh is missing, signed out, or the repo isn't on GitHub.
pub fn pull_requests(cwd: &Path) -> Vec<PullRequest> {
    let fields =
        "number,title,state,isDraft,headRefName,baseRefName,url,statusCheckRollup,reviewDecision";
    let args = [
        "pr", "list", "--state", "all", "--limit", "100", "--json", fields,
    ];
    let Ok(out) = super::gh(cwd).args(args).output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    serde_json::from_slice::<Value>(&out.stdout)
        .ok()
        .and_then(|v| {
            v.as_array()
                .map(|all| all.iter().filter_map(parse).collect())
        })
        .unwrap_or_default()
}

fn parse(p: &Value) -> Option<PullRequest> {
    let state = match (p["state"].as_str()?, p["isDraft"].as_bool() == Some(true)) {
        ("MERGED", _) => PrState::Merged,
        ("CLOSED", _) => PrState::Closed,
        (_, true) => PrState::Draft,
        _ => PrState::Open,
    };
    Some(PullRequest {
        number: p["number"].as_u64()?,
        title: p["title"].as_str().unwrap_or_default().to_string(),
        branch: p["headRefName"].as_str()?.to_string(),
        url: p["url"].as_str()?.to_string(),
        state,
        checks: checks(&p["statusCheckRollup"]),
        review: match p["reviewDecision"].as_str().unwrap_or_default() {
            "APPROVED" => Review::Approved,
            "CHANGES_REQUESTED" => Review::ChangesRequested,
            "REVIEW_REQUIRED" => Review::Required,
            _ => Review::None,
        },
        base: p["baseRefName"].as_str().unwrap_or_default().to_string(),
    })
}

/// `OWNER/REPO` from a pull request's address, with the host first when it isn't github.com.
/// Naming the repo keeps `gh` away from the local branch, which a worktree may have checked out.
fn repo_of(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let mut parts = rest.split('/');
    let (host, owner, repo) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next()? != "pull" || owner.is_empty() || repo.is_empty() {
        return None;
    }
    Some(if host == "github.com" {
        format!("{owner}/{repo}")
    } else {
        format!("{host}/{owner}/{repo}")
    })
}

fn said(out: &std::process::Output, fallback: &str) -> String {
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if err.is_empty() {
        fallback.to_string()
    } else {
        err
    }
}

fn check_list(json: &[u8]) -> Vec<Check> {
    let all: Vec<Value> = serde_json::from_slice(json).unwrap_or_default();
    all.iter()
        .filter_map(|c| {
            Some(Check {
                name: c["name"].as_str()?.to_string(),
                state: match c["bucket"].as_str().unwrap_or_default() {
                    "pass" => Checks::Passing,
                    "fail" | "cancel" => Checks::Failing,
                    "pending" => Checks::Pending,
                    _ => Checks::None,
                },
                url: c["link"].as_str().unwrap_or_default().to_string(),
            })
        })
        .collect()
}

fn methods(repo: &Value) -> Vec<MergeMethod> {
    [
        (MergeMethod::Squash, "squashMergeAllowed"),
        (MergeMethod::Merge, "mergeCommitAllowed"),
        (MergeMethod::Rebase, "rebaseMergeAllowed"),
    ]
    .into_iter()
    .filter(|(_, key)| repo[key].as_bool() == Some(true))
    .map(|(m, _)| m)
    .collect()
}

/// Empty when gh is missing or signed out.
pub fn detail(cwd: &Path, number: u64) -> PrDetail {
    let n = number.to_string();
    // gh exits non-zero while checks run or fail, and still prints them
    let checks = super::gh(cwd)
        .args(["pr", "checks", &n, "--json", "name,bucket,link"])
        .output()
        .map(|o| check_list(&o.stdout))
        .unwrap_or_default();
    let fields = "squashMergeAllowed,mergeCommitAllowed,rebaseMergeAllowed";
    let methods = super::gh(cwd)
        .args(["repo", "view", "--json", fields])
        .output()
        .ok()
        .and_then(|o| serde_json::from_slice::<Value>(&o.stdout).ok())
        .map(|v| methods(&v))
        .unwrap_or_default();
    PrDetail { checks, methods }
}

/// The Actions runs behind the failed checks, by id, each once.
fn failed_runs(checks: &[Check]) -> Vec<String> {
    let mut runs: Vec<String> = Vec::new();
    for c in checks.iter().filter(|c| c.state == Checks::Failing) {
        let id = c
            .url
            .split_once("/actions/runs/")
            .map(|(_, rest)| rest.split('/').next().unwrap_or_default().to_string())
            .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()));
        if let Some(id) = id
            && !runs.contains(&id)
        {
            runs.push(id);
        }
    }
    runs
}

fn merge_args(pr: &PullRequest, method: MergeMethod, delete_branch: bool) -> Result<Vec<String>> {
    let repo = repo_of(&pr.url).ok_or("Couldn't tell which repository the pull request is in.")?;
    let how = match method {
        MergeMethod::Squash => "--squash",
        MergeMethod::Merge => "--merge",
        MergeMethod::Rebase => "--rebase",
    };
    let mut args: Vec<String> = ["pr", "merge", &pr.number.to_string(), "--repo", &repo, how]
        .map(String::from)
        .into();
    if delete_branch {
        args.push("--delete-branch".into());
    }
    Ok(args)
}

pub fn act(cwd: &Path, pr: &PullRequest, action: PrAction) -> Result<String> {
    let n = pr.number.to_string();
    let run = |args: &[String], failed: &str| -> Result<()> {
        let out = super::gh(cwd)
            .args(args)
            .output()
            .map_err(|_| NO_GH.to_string())?;
        if out.status.success() {
            Ok(())
        } else {
            Err(said(&out, failed))
        }
    };
    match action {
        PrAction::Merge {
            method,
            delete_branch,
        } => {
            run(
                &merge_args(pr, method, delete_branch)?,
                "Couldn't merge the pull request.",
            )?;
            Ok(format!("Merged #{n} into {}.", pr.base))
        }
        PrAction::Ready => {
            run(
                &["pr".into(), "ready".into(), n.clone()],
                "Couldn't mark the pull request ready.",
            )?;
            Ok(format!("#{n} is ready for review."))
        }
        PrAction::RerunFailed => {
            let runs = failed_runs(&detail(cwd, pr.number).checks);
            if runs.is_empty() {
                return Err("No failed GitHub Actions run to start again.".into());
            }
            for id in &runs {
                run(
                    &["run".into(), "rerun".into(), id.clone(), "--failed".into()],
                    "Couldn't start the failed checks again.",
                )?;
            }
            Ok("Running the failed checks again.".into())
        }
    }
}

/// Check runs report a status and then a conclusion; older status contexts report one state.
fn checks(rollup: &Value) -> Checks {
    let all = rollup.as_array().map(Vec::as_slice).unwrap_or_default();
    let said = |c: &Value| {
        c["conclusion"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or(c["state"].as_str())
            .unwrap_or_default()
            .to_uppercase()
    };
    if all.is_empty() {
        Checks::None
    } else if all.iter().any(|c| {
        matches!(
            said(c).as_str(),
            "FAILURE" | "ERROR" | "TIMED_OUT" | "CANCELLED" | "ACTION_REQUIRED" | "STARTUP_FAILURE"
        )
    }) {
        Checks::Failing
    } else if all
        .iter()
        .any(|c| c["status"].as_str().is_some_and(|s| s != "COMPLETED") || said(c) == "PENDING")
    {
        Checks::Pending
    } else {
        Checks::Passing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_pull_request_reads_its_state_and_what_its_checks_add_up_to() {
        let pr = |state, draft, rollup| {
            parse(
                &json!({ "number": 7, "title": "Fix it", "state": state, "isDraft": draft,
                "headRefName": "hs/fix", "url": "https://github.com/a/b/pull/7",
                "statusCheckRollup": rollup }),
            )
            .unwrap()
        };
        let done = json!({ "status": "COMPLETED", "conclusion": "SUCCESS" });
        let failed = json!({ "status": "COMPLETED", "conclusion": "FAILURE" });
        let running = json!({ "status": "IN_PROGRESS", "conclusion": "" });
        let old = json!({ "state": "PENDING" });

        let open = pr("OPEN", false, json!([done]));
        assert_eq!((open.state, open.checks), (PrState::Open, Checks::Passing));
        assert_eq!(pr("OPEN", true, json!([])).state, PrState::Draft);
        assert_eq!(pr("MERGED", false, json!([])).state, PrState::Merged);
        assert_eq!(
            pr("OPEN", false, json!([done, failed])).checks,
            Checks::Failing
        );
        assert_eq!(
            pr("OPEN", false, json!([done, running])).checks,
            Checks::Pending
        );
        assert_eq!(pr("OPEN", false, json!([old])).checks, Checks::Pending);
        assert_eq!(pr("OPEN", false, json!(null)).checks, Checks::None);
        assert_eq!((open.review, open.base.as_str()), (Review::None, ""));
    }

    #[test]
    fn a_pull_request_reads_its_review_and_base() {
        let pr = |decision: &str| {
            parse(
                &json!({ "number": 7, "state": "OPEN", "headRefName": "hs/fix",
                "baseRefName": "main", "url": "https://github.com/a/b/pull/7",
                "reviewDecision": decision }),
            )
            .unwrap()
        };
        assert_eq!(pr("APPROVED").review, Review::Approved);
        assert_eq!(pr("CHANGES_REQUESTED").review, Review::ChangesRequested);
        assert_eq!(pr("REVIEW_REQUIRED").review, Review::Required);
        assert_eq!(pr("").review, Review::None);
        assert_eq!(pr("").base, "main");
    }

    #[test]
    fn checks_read_one_by_one_and_failed_runs_are_named_once() {
        let json = br#"[
            {"bucket":"pass","link":"https://github.com/a/b/actions/runs/11/job/1","name":"check (macos)"},
            {"bucket":"fail","link":"https://github.com/a/b/actions/runs/11/job/2","name":"check (windows)"},
            {"bucket":"cancel","link":"https://github.com/a/b/actions/runs/12/job/3","name":"android"},
            {"bucket":"fail","link":"https://vercel.com/x","name":"Vercel"},
            {"bucket":"pending","link":"","name":"deploy"},
            {"bucket":"skipping","link":"","name":"docs"}]"#;
        let checks = check_list(json);
        let states: Vec<Checks> = checks.iter().map(|c| c.state).collect();
        assert_eq!(
            states,
            [
                Checks::Passing,
                Checks::Failing,
                Checks::Failing,
                Checks::Failing,
                Checks::Pending,
                Checks::None
            ]
        );
        assert_eq!(failed_runs(&checks), ["11", "12"]);
        assert!(check_list(b"no checks reported").is_empty());
    }

    #[test]
    fn a_merge_names_the_repo_so_the_local_branch_is_left_alone() {
        let pr = |url: &str| PullRequest {
            number: 7,
            title: String::new(),
            branch: "hs/fix".into(),
            url: url.into(),
            state: PrState::Open,
            checks: Checks::None,
            review: Review::None,
            base: "main".into(),
        };
        assert_eq!(
            merge_args(
                &pr("https://github.com/a/b/pull/7"),
                MergeMethod::Squash,
                true
            )
            .unwrap(),
            [
                "pr",
                "merge",
                "7",
                "--repo",
                "a/b",
                "--squash",
                "--delete-branch"
            ]
        );
        assert_eq!(
            merge_args(
                &pr("https://git.corp.example/a/b/pull/7"),
                MergeMethod::Rebase,
                false
            )
            .unwrap(),
            [
                "pr",
                "merge",
                "7",
                "--repo",
                "git.corp.example/a/b",
                "--rebase"
            ]
        );
        assert!(
            merge_args(
                &pr("https://github.com/a/b/issues/7"),
                MergeMethod::Merge,
                false
            )
            .is_err()
        );
        let repo = json!({ "squashMergeAllowed": true, "mergeCommitAllowed": false,
            "rebaseMergeAllowed": true });
        assert_eq!(methods(&repo), [MergeMethod::Squash, MergeMethod::Rebase]);
    }
}
