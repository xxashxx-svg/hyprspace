// A repo's issues through the user's own `gh`: the dock's Issues tab lists them, reads one,
// opens one, and closes or reopens one.

use std::path::Path;

use hyprspace_proto::git::{Issue, IssueDetail, IssueNote};
use serde_json::Value;

use super::{NO_GH, Result, gh};

fn run(cwd: &Path, args: &[&str], failed: &str) -> Result<Vec<u8>> {
    let out = gh(cwd).args(args).output().map_err(|_| NO_GH.to_string())?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    Err(if err.is_empty() {
        failed.to_string()
    } else {
        err
    })
}

/// The most recently updated first.
pub fn issues(cwd: &Path, closed: bool) -> Result<Vec<Issue>> {
    let state = if closed { "closed" } else { "open" };
    let fields = "number,title,state,url,author,labels,comments,updatedAt";
    let args = [
        "issue", "list", "--state", state, "--limit", "100", "--json", fields,
    ];
    let out = run(cwd, &args, "Couldn't list the issues.")?;
    let all: Value = serde_json::from_slice(&out).map_err(|e| e.to_string())?;
    let mut all: Vec<(String, Issue)> = all
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|i| {
            Some((
                i["updatedAt"].as_str().unwrap_or_default().to_string(),
                parse(i)?,
            ))
        })
        .collect();
    all.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(all.into_iter().map(|(_, i)| i).collect())
}

fn parse(i: &Value) -> Option<Issue> {
    let labels = i["labels"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    Some(Issue {
        number: i["number"].as_u64()?,
        title: i["title"]
            .as_str()
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
        open: i["state"].as_str() != Some("CLOSED"),
        url: i["url"].as_str()?.to_string(),
        author: i["author"]["login"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        labels: labels
            .iter()
            .filter_map(|l| l["name"].as_str())
            .map(str::to_string)
            .collect(),
        comments: i["comments"].as_array().map_or(0, Vec::len) as u32,
    })
}

pub fn issue(cwd: &Path, number: u64) -> Result<IssueDetail> {
    let n = number.to_string();
    let args = ["issue", "view", &n, "--json", "body,comments"];
    let out = run(cwd, &args, "Couldn't read the issue.")?;
    let v: Value = serde_json::from_slice(&out).map_err(|e| e.to_string())?;
    Ok(detail(&v))
}

fn detail(v: &Value) -> IssueDetail {
    let notes = v["comments"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    IssueDetail {
        body: v["body"].as_str().unwrap_or_default().trim().to_string(),
        notes: notes
            .iter()
            .map(|c| IssueNote {
                author: c["author"]["login"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
                body: c["body"].as_str().unwrap_or_default().trim().to_string(),
            })
            .collect(),
    }
}

/// Opens an issue and returns its URL.
pub fn create_issue(cwd: &Path, title: &str, body: &str) -> Result<String> {
    let args = ["issue", "create", "--title", title, "--body", body];
    let out = run(cwd, &args, "Couldn't open the issue.")?;
    let said = String::from_utf8_lossy(&out);
    Ok(said
        .lines()
        .rev()
        .find(|l| l.contains("/issues/"))
        .unwrap_or_default()
        .trim()
        .to_string())
}

pub fn set_issue(cwd: &Path, number: u64, open: bool) -> Result<String> {
    let n = number.to_string();
    let verb = if open { "reopen" } else { "close" };
    run(cwd, &["issue", verb, &n], "GitHub refused.")?;
    Ok(format!(
        "{} #{number}",
        if open { "Reopened" } else { "Closed" }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_issue_reads_its_labels_author_and_comment_count() {
        let i = parse(&json!({
            "number": 12, "title": "
Crash on
 start", "state": "OPEN",
            "url": "https://github.com/a/b/issues/12",
            "author": { "login": "sam" },
            "labels": [{ "name": "bug" }, { "name": "windows" }],
            "comments": [{ "body": "same here" }, { "body": "fixed?" }],
        }))
        .unwrap();
        assert!(i.open);
        assert_eq!(i.title, "Crash on start");
        assert_eq!((i.number, i.comments), (12, 2));
        assert_eq!(i.author, "sam");
        assert_eq!(i.labels, ["bug", "windows"]);
        let closed = parse(&json!({ "number": 3, "state": "CLOSED", "url": "u" })).unwrap();
        assert!(!closed.open && closed.labels.is_empty() && closed.author.is_empty());
        assert!(parse(&json!({ "title": "no number" })).is_none());
    }

    #[test]
    fn a_read_issue_keeps_its_body_and_each_comment() {
        let d = detail(&json!({
            "body": "It crashes.\n",
            "comments": [{ "author": { "login": "kim" }, "body": " Same here. " }],
        }));
        assert_eq!(d.body, "It crashes.");
        assert_eq!(d.notes.len(), 1);
        assert_eq!(
            (d.notes[0].author.as_str(), d.notes[0].body.as_str()),
            ("kim", "Same here.")
        );
        assert_eq!(detail(&json!({})), IssueDetail::default());
    }
}
