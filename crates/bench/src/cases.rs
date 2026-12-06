use std::path::{Path, PathBuf};
use std::process::Command;

use hyprspace_engine::git;
use hyprspace_engine::journal::{self, Journal};
use hyprspace_engine::persist::Store;
use hyprspace_harness::{Claude, Harness};
use hyprspace_proto::phone::Down;
use hyprspace_proto::state::AppState;
use hyprspace_proto::{Agent, Entry, Launch, Prompt, RunEvent};
use hyprspace_ui::bench::{Emulator, Marks, Stream, Transcript, parse};

use crate::fixtures::{self, Rng};
use crate::timer::Bench;

pub fn run(b: &mut Bench) {
    let dir = tempfile::tempdir().expect("a temp folder");
    journals(b, dir.path());
    state(b, dir.path());
    transcript(b);
    markdown(b);
    syntax(b);
    terminal(b);
    phone(b);
    repo(b, dir.path());
    harness(b, dir.path());
}

fn journals(b: &mut Bench, dir: &Path) {
    let live = fixtures::thread(&mut Rng::new(11), 120);
    let mut n = 0;
    b.time_with(
        "journal/record 120 prompts",
        None,
        || {
            n += 1;
            (dir.join(format!("record-{n}.jsonl")), live.clone())
        },
        |(file, entries)| {
            let journal = Journal::open(&file);
            for entry in entries {
                journal.record(entry);
            }
        },
    );

    let file = dir.join("long.jsonl");
    let journal = Journal::open(&file);
    for entry in fixtures::thread(&mut Rng::new(12), 400) {
        journal.record(entry);
    }
    drop(journal);
    let size = std::fs::metadata(&file).map(|m| m.len() as usize).ok();
    b.time("journal/load 400 prompts", size, || journal::load(&file));
    b.time("journal/tail 256 KB of 400 prompts", size, || {
        journal::tail(&file, Some(256 << 10))
    });
    b.time("journal/search 400 prompts", size, || {
        journal::search(&file, "worktree branch")
    });
    let to = dir.join("fork.jsonl");
    b.time("journal/fork at prompt 300", size, || {
        journal::copy(&file, &to, 300)
    });
}

fn state(b: &mut Bench, dir: &Path) {
    let state = fixtures::state(&mut Rng::new(21), 30, 40);
    let text = serde_json::to_string(&state).unwrap_or_default();
    b.time("state/serialize 1,200 threads", Some(text.len()), || {
        serde_json::to_string(&state)
    });
    b.time("state/parse 1,200 threads", Some(text.len()), || {
        serde_json::from_str::<AppState>(&text)
    });
    if let Ok(store) = Store::open(dir.join("state")) {
        b.time("state/save 1,200 threads", Some(text.len()), || {
            store.save("state", &text)
        });
    }
}

fn replay(entries: Vec<Entry>) -> Transcript {
    let mut t = Transcript::default();
    for entry in entries {
        match entry {
            Entry::Prompt { prompt, at } => t.prompt_at(&prompt, at),
            Entry::Run { event } => t.apply(event),
            Entry::Answer { .. } => {}
        }
    }
    t
}

fn transcript(b: &mut Bench) {
    let live = fixtures::thread(&mut Rng::new(31), 400);
    let mut joined: Vec<Entry> = Vec::new();
    for entry in &live {
        match (joined.last_mut(), entry) {
            (
                Some(Entry::Run {
                    event: RunEvent::Text { text: have },
                }),
                Entry::Run {
                    event: RunEvent::Text { text },
                },
            ) => have.push_str(text),
            _ => joined.push(entry.clone()),
        }
    }
    b.time_with(
        "transcript/open 400 prompts",
        None,
        || joined.clone(),
        |entries| {
            let mut t = replay(entries);
            t.parse(None);
            t
        },
    );
    b.time_with(
        "transcript/replay 400 prompts, replies unparsed",
        None,
        || joined.clone(),
        replay,
    );
    b.time_with(
        "transcript/apply 400 prompts as they stream",
        None,
        || live.clone(),
        replay,
    );
}

fn markdown(b: &mut Bench) {
    let doc = fixtures::reply(&mut Rng::new(41), 64 << 10);
    b.time("markdown/parse 64 KB", Some(doc.len()), || parse(&doc));
    for kb in [8, 64] {
        let doc = &doc[..(0..=kb << 10)
            .rev()
            .find(|e| doc.is_char_boundary(*e))
            .unwrap_or(0)];
        let ends: Vec<usize> = fixtures::pieces(&mut Rng::new(42), doc)
            .iter()
            .scan(0, |at, piece| {
                *at += piece.len();
                Some(*at)
            })
            .collect();
        b.time(
            &format!("markdown/stream {kb} KB, {} pieces", ends.len()),
            None,
            || {
                let mut stream = Stream::default();
                let mut blocks = 0;
                for &end in &ends {
                    blocks = stream.parse(&doc[..end]).len();
                }
                blocks
            },
        );
    }
}

fn syntax(b: &mut Bench) {
    let rust = fixtures::source(&mut Rng::new(51), 4000);
    b.time("syntax/rust 4,000 lines", Some(rust.len()), || {
        hyprspace_syntax::highlight(Path::new("a.rs"), &rust)
    });
    let md = fixtures::reply(&mut Rng::new(52), 64 << 10);
    b.time("syntax/markdown 64 KB", Some(md.len()), || {
        hyprspace_syntax::highlight(Path::new("a.md"), &md)
    });
    let state = fixtures::state(&mut Rng::new(53), 6, 30);
    let json = serde_json::to_string_pretty(&state).unwrap_or_default();
    b.time("syntax/json", Some(json.len()), || {
        hyprspace_syntax::highlight(Path::new("a.json"), &json)
    });
}

fn palette(_: usize) -> (u8, u8, u8) {
    (0, 0, 0)
}

fn terminal(b: &mut Bench) {
    let bytes = fixtures::terminal(&mut Rng::new(61), 4 << 20);
    b.time_with(
        "terminal/feed 4 MB of build output",
        Some(bytes.len()),
        || Emulator::new(160, 48, false, palette),
        |mut e| {
            for chunk in bytes.chunks(16 << 10) {
                e.feed(chunk);
            }
            e
        },
    );
    let mut e = Emulator::new(160, 48, false, palette);
    e.feed(&bytes[..1 << 20]);
    let marks = Marks {
        found: &[],
        current: None,
        link: None,
    };
    b.time("terminal/snapshot 160x48", None, || e.lines(&marks));
    b.time_with(
        "terminal/resize 160 to 90 columns with 1 MB of scrollback",
        None,
        || {
            let mut e = Emulator::new(160, 48, false, palette);
            e.feed(&bytes[..1 << 20]);
            e
        },
        |mut e| {
            e.resize(90, 48);
            e
        },
    );
}

fn phone(b: &mut Bench) {
    let down = Down::Board {
        board: Box::new(fixtures::board(&mut Rng::new(71), 12, 25)),
    };
    let text = serde_json::to_string(&down).unwrap_or_default();
    b.time("phone/board encode 300 threads", Some(text.len()), || {
        serde_json::to_string(&down)
    });
    b.time("phone/board decode 300 threads", Some(text.len()), || {
        serde_json::from_str::<Down>(&text)
    });
}

fn git_in(dir: &Path, args: &[&str]) -> bool {
    Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=bench",
            "-c",
            "user.email=bench@example.com",
        ])
        .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
        .args(args)
        .output()
        .is_ok_and(|o| o.status.success())
}

fn repo(b: &mut Bench, dir: &Path) {
    let names = ["git/status 2,000 files, 40 changed", "git/list 2,000 files"];
    if !names.iter().any(|n| b.wants(n)) {
        return;
    }
    let repo = dir.join("repo");
    let mut rng = Rng::new(81);
    let made = (0..2000).all(|i| {
        let file = repo.join(format!("crates/c{}/src/f{i}.rs", i % 40));
        std::fs::create_dir_all(file.parent().unwrap_or(&repo)).is_ok()
            && std::fs::write(&file, fixtures::source(&mut rng, 20)).is_ok()
    });
    let committed = made
        && git_in(&repo, &["init", "-q"])
        && git_in(&repo, &["add", "-A"])
        && git_in(&repo, &["commit", "-q", "-m", "bench"]);
    if !committed {
        for name in names {
            b.skip(name, "git could not make the test repo");
        }
        return;
    }
    for i in 0..40 {
        let _ = std::fs::write(
            repo.join(format!("crates/c{i}/src/f{i}.rs")),
            fixtures::source(&mut rng, 30),
        );
    }
    b.time(names[0], None, || git::summary_in_repo(&repo));
    b.time(names[1], None, || git::ls_files(&repo));
}

fn fake_cli() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let name = format!("fake-cli{}", std::env::consts::EXE_SUFFIX);
    Some(exe.parent()?.join(name)).filter(|p| p.is_file())
}

fn harness(b: &mut Bench, dir: &Path) {
    let name = "harness/claude start and one run";
    let Some(fake) = fake_cli() else {
        b.skip(
            name,
            "no fake-cli beside this binary; build it with `cargo build --release -p hyprspace-harness --bin fake-cli`",
        );
        return;
    };
    let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    else {
        return;
    };
    let cwd = dir.join("harness");
    let _ = std::fs::create_dir_all(&cwd);
    let claude = Claude::default().with_program(fake);
    b.time(name, None, || {
        rt.block_on(async {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let session = claude
                .start(
                    Launch::new(Agent::Claude, &cwd),
                    Box::new(move |e| {
                        let _ = tx.send(e);
                    }),
                )
                .ok()?;
            session.send(Prompt::text("hello"));
            let mut events = 0;
            while let Some(event) = rx.recv().await {
                events += 1;
                if matches!(event, RunEvent::Finished { .. } | RunEvent::Failed { .. }) {
                    break;
                }
            }
            Some(events)
        })
    });
}
