// MCP servers for Settings: what each agent has, and adding or removing one. Claude's list is
// read from its own settings file, since `claude mcp list` starts every server to check it.
// Codex prints its list as JSON without starting anything. Changes go through each CLI's own
// `mcp add` and `mcp remove`, so the files stay in the shape their owner writes.

use std::path::{Path, PathBuf};
use std::process::Command;

use futures::channel::mpsc::UnboundedSender;
use hyprspace_proto::mcp::{McpCommand, McpEvent, McpServer};
use hyprspace_proto::{Agent, Event};
use serde_json::Value;

use crate::util::{home_dir, no_window, read_json};

type Result<T> = std::result::Result<T, String>;

pub fn handle(cmd: McpCommand, tx: UnboundedSender<Event>) {
    let send = move |e: McpEvent| {
        let _ = tx.unbounded_send(Event::Mcp(e));
    };
    tokio::task::spawn_blocking(move || {
        let error = match cmd {
            McpCommand::List => None,
            McpCommand::Add {
                agent,
                name,
                target,
            } => Some(add(agent, &name, &target).err()),
            McpCommand::Remove { agent, name } => Some(remove(agent, &name).err()),
        };
        if let Some(error) = error {
            send(McpEvent::Done { error });
        }
        for agent in [Agent::Claude, Agent::Codex] {
            send(McpEvent::Servers {
                agent,
                servers: list(agent),
            });
        }
    });
}

fn cli(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "claude",
        Agent::Codex => "codex",
    }
}

/// `.claude.json` in `CLAUDE_CONFIG_DIR` when set, else at home.
fn claude_file() -> PathBuf {
    match std::env::var_os("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty()) {
        Some(dir) => PathBuf::from(dir).join(".claude.json"),
        None => home_dir().join(".claude.json"),
    }
}

fn list(agent: Agent) -> Result<Vec<McpServer>> {
    let mut all = match agent {
        Agent::Claude => claude_servers(&read_json(&claude_file()).unwrap_or_default()),
        Agent::Codex => {
            let out = run(agent, &["mcp", "list", "--json"])?;
            codex_servers(&serde_json::from_str(&out).map_err(|e| e.to_string())?)
        }
    };
    all.sort_by_key(|s| s.name.to_lowercase());
    Ok(all)
}

/// A command and its arguments as one line. Values of `env` and `headers` are never read.
fn line(command: &Value, args: &Value) -> String {
    let mut words = vec![command.as_str().unwrap_or_default().to_string()];
    for a in args.as_array().map(Vec::as_slice).unwrap_or_default() {
        words.push(a.as_str().unwrap_or_default().to_string());
    }
    words.join(" ")
}

fn claude_servers(file: &Value) -> Vec<McpServer> {
    let Some(all) = file["mcpServers"].as_object() else {
        return Vec::new();
    };
    all.iter()
        .map(|(name, s)| {
            let url = s["url"].as_str();
            McpServer {
                name: name.clone(),
                target: url.map_or_else(|| line(&s["command"], &s["args"]), str::to_string),
                remote: url.is_some(),
                enabled: true,
            }
        })
        .collect()
}

fn codex_servers(list: &Value) -> Vec<McpServer> {
    let all = list.as_array().map(Vec::as_slice).unwrap_or_default();
    all.iter()
        .filter_map(|s| {
            let t = &s["transport"];
            let url = t["url"].as_str();
            Some(McpServer {
                name: s["name"].as_str()?.to_string(),
                target: url.map_or_else(|| line(&t["command"], &t["args"]), str::to_string),
                remote: url.is_some(),
                enabled: s["enabled"].as_bool() != Some(false),
            })
        })
        .collect()
}

/// What the user typed for a server: a link, or a command and its arguments.
#[derive(Debug, PartialEq)]
enum Target {
    Url(String),
    Command(Vec<String>),
}

// These mean something to cmd.exe, which runs an npm shim. Rust quotes arguments for it, but a
// server command that needs them is better added in a terminal than guessed at here.
const UNSAFE: &[char] = &['"', '%', '^', '&', '|', '<', '>', '!', '\r', '\n', '`', '$'];

fn target(text: &str) -> Result<Target> {
    let text = text.trim();
    let web = text.starts_with("http://") || text.starts_with("https://");
    let mut words: Vec<String> = Vec::new();
    let (mut word, mut quoted, mut any) = (String::new(), false, false);
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    words.push(std::mem::take(&mut word));
                    any = false;
                }
            }
            c => {
                word.push(c);
                any = true;
            }
        }
    }
    if quoted {
        return Err("A quote is left open.".into());
    }
    if any {
        words.push(word);
    }
    if words.iter().any(|w| w.contains(UNSAFE)) {
        return Err(
            "That has characters a shell would read. Add this one in a terminal, with the agent's own mcp add."
                .into(),
        );
    }
    match words.as_slice() {
        [] => Err("Type a command or a link.".into()),
        [url] if web => Ok(Target::Url(url.clone())),
        _ if web => Err("A link can't have spaces.".into()),
        _ => Ok(Target::Command(words)),
    }
}

fn named(name: &str) -> Result<&str> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(name)
    } else {
        Err("A name is letters, digits, - and _.".into())
    }
}

fn add_args(agent: Agent, name: &str, target: &Target) -> Vec<String> {
    let mut args: Vec<String> = vec!["mcp".into(), "add".into()];
    match (agent, target) {
        (Agent::Claude, Target::Url(url)) => {
            args.extend(["--scope", "user", "--transport", "http", name, url].map(String::from));
        }
        (Agent::Claude, Target::Command(words)) => {
            args.extend(["--scope", "user", name, "--"].map(String::from));
            args.extend(words.iter().cloned());
        }
        (Agent::Codex, Target::Url(url)) => {
            args.extend([name, "--url", url].map(String::from));
        }
        (Agent::Codex, Target::Command(words)) => {
            args.extend([name, "--"].map(String::from));
            args.extend(words.iter().cloned());
        }
    }
    args
}

fn remove_args(agent: Agent, name: &str) -> Vec<String> {
    let scope: &[&str] = match agent {
        Agent::Claude => &["--scope", "user"],
        Agent::Codex => &[],
    };
    ["mcp", "remove"]
        .iter()
        .chain(scope)
        .chain([&name])
        .map(|a| a.to_string())
        .collect()
}

fn add(agent: Agent, name: &str, text: &str) -> Result<()> {
    let args = add_args(agent, named(name.trim())?, &target(text)?);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    run(agent, &args).map(|_| ())
}

fn remove(agent: Agent, name: &str) -> Result<()> {
    let args = remove_args(agent, named(name)?);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    run(agent, &args).map(|_| ())
}

/// Runs the agent's CLI by its full path, never through a shell string, and returns what it
/// printed.
fn run(agent: Agent, args: &[&str]) -> Result<String> {
    let name = cli(agent);
    let program =
        crate::open::on_path(&[name]).ok_or_else(|| format!("{name} isn't installed."))?;
    run_at(&program, args)
}

fn run_at(program: &Path, args: &[&str]) -> Result<String> {
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(std::process::Stdio::null());
    for k in hyprspace_harness::SESSION_ENV {
        cmd.env_remove(k);
    }
    let out = no_window(&mut cmd).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let said = if said.is_empty() {
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    } else {
        said
    };
    Err(said
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("The agent refused.")
        .trim()
        .to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn both_lists_read_a_command_or_a_link_and_leave_secrets_out() {
        let claude = claude_servers(&json!({ "mcpServers": {
            "files": { "type": "stdio", "command": "node", "args": ["a.js", "--x"],
                "env": { "KEY": "secret" } },
            "docs": { "type": "http", "url": "https://example.com/mcp",
                "headers": { "Authorization": "secret" } },
        }}));
        let files = claude.iter().find(|s| s.name == "files").unwrap();
        assert_eq!(
            (files.target.as_str(), files.remote),
            ("node a.js --x", false)
        );
        let docs = claude.iter().find(|s| s.name == "docs").unwrap();
        assert_eq!(
            (docs.target.as_str(), docs.remote),
            ("https://example.com/mcp", true)
        );
        assert!(claude.iter().all(|s| !s.target.contains("secret")));
        assert!(claude_servers(&json!({})).is_empty());

        let codex = codex_servers(&json!([
            { "name": "a", "enabled": false,
              "transport": { "type": "stdio", "command": "cmd.exe", "args": ["/c", "x"] } },
            { "name": "b", "transport": { "type": "streamable_http", "url": "https://b" } },
        ]));
        assert_eq!(
            (codex[0].target.as_str(), codex[0].enabled),
            ("cmd.exe /c x", false)
        );
        assert_eq!(
            (codex[1].target.as_str(), codex[1].remote, codex[1].enabled),
            ("https://b", true, true)
        );
    }

    #[test]
    fn what_was_typed_becomes_a_link_or_words() {
        assert_eq!(
            target(" https://a.b/mcp "),
            Ok(Target::Url("https://a.b/mcp".into()))
        );
        assert_eq!(
            target(r#""C:\Program Files\node.exe"  server.js --port 3"#),
            Ok(Target::Command(vec![
                r"C:\Program Files\node.exe".into(),
                "server.js".into(),
                "--port".into(),
                "3".into()
            ]))
        );
        assert!(target("").is_err());
        assert!(target(r#"node "a.js"#).is_err());
        assert!(target("https://a.b/mcp extra").is_err());
        for bad in [
            "node a.js & calc",
            "node %TEMP%",
            "sh -c $(x)",
            "a | b",
            "a > b",
        ] {
            assert!(target(bad).is_err(), "{bad}");
        }
        assert!(named("my_server-2").is_ok());
        assert!(named("").is_err() && named("a b").is_err() && named("a;b").is_err());
    }

    #[test]
    fn each_agent_gets_its_own_arguments() {
        let s = |v: Vec<String>| v.join(" ");
        let url = Target::Url("https://a.b".into());
        let cmd = Target::Command(vec!["node".into(), "a.js".into()]);
        assert_eq!(
            s(add_args(Agent::Claude, "x", &url)),
            "mcp add --scope user --transport http x https://a.b"
        );
        assert_eq!(
            s(add_args(Agent::Claude, "x", &cmd)),
            "mcp add --scope user x -- node a.js"
        );
        assert_eq!(
            s(add_args(Agent::Codex, "x", &url)),
            "mcp add x --url https://a.b"
        );
        assert_eq!(
            s(add_args(Agent::Codex, "x", &cmd)),
            "mcp add x -- node a.js"
        );
        assert_eq!(
            s(remove_args(Agent::Claude, "x")),
            "mcp remove --scope user x"
        );
        assert_eq!(s(remove_args(Agent::Codex, "x")), "mcp remove x");
    }
}
