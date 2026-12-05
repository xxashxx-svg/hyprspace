use std::path::PathBuf;

use hyprspace_proto::phone::{Board, BoardSpace, BoardThread};
use hyprspace_proto::run::{ChangeKind, FileChange};
use hyprspace_proto::state::{AppState, Space, Thread};
use hyprspace_proto::{Agent, Entry, Prompt, RunEvent, RunStatus, Tool};

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

const WORDS: &[&str] = &[
    "the",
    "session",
    "reads",
    "a",
    "journal",
    "and",
    "replays",
    "each",
    "run",
    "into",
    "rows",
    "then",
    "draws",
    "what",
    "changed",
    "since",
    "last",
    "frame",
    "while",
    "engine",
    "keeps",
    "terminals",
    "alive",
    "across",
    "threads",
    "with",
    "one",
    "queue",
    "of",
    "commands",
    "for",
    "every",
    "space",
    "harness",
    "worktree",
    "branch",
    "status",
    "prompt",
    "reply",
    "render",
];

fn sentence(rng: &mut Rng, words: usize) -> String {
    let mut out = String::new();
    for i in 0..words {
        if i > 0 {
            out.push(' ');
        }
        let word = WORDS[rng.below(WORDS.len())];
        match rng.below(14) {
            0 => out.push_str(&format!("**{word}**")),
            1 => out.push_str(&format!("`{word}`")),
            2 => out.push_str(&format!("[{word}](https://example.com/{word})")),
            _ => out.push_str(word),
        }
    }
    out.push('.');
    out
}

/// A reply the way an agent writes one: headings, paragraphs, lists, a table and fenced code.
pub fn reply(rng: &mut Rng, bytes: usize) -> String {
    let mut out = String::new();
    while out.len() < bytes {
        match rng.below(7) {
            0 => out.push_str(&format!("## {}\n\n", sentence(rng, 4))),
            1 => {
                for _ in 0..3 + rng.below(4) {
                    out.push_str(&format!("- {}\n", sentence(rng, 9)));
                }
                out.push('\n');
            }
            2 => {
                out.push_str("```rust\n");
                let lines = 6 + rng.below(18);
                out.push_str(&source(rng, lines));
                out.push_str("```\n\n");
            }
            3 => {
                out.push_str("| file | lines | note |\n|---|---|---|\n");
                for _ in 0..4 {
                    let n = rng.below(900);
                    out.push_str(&format!("| `src/{n}.rs` | {n} | {} |\n", sentence(rng, 4)));
                }
                out.push('\n');
            }
            _ => {
                let words = 18 + rng.below(40);
                out.push_str(&sentence(rng, words));
                out.push_str("\n\n");
            }
        }
    }
    out
}

pub fn source(rng: &mut Rng, lines: usize) -> String {
    let mut out = String::new();
    let mut n = 0;
    while n < lines {
        let id = rng.below(10_000);
        out.push_str(&format!(
            "/// Folds entry {id} into the row list.\npub fn fold_{id}(rows: &mut Vec<Row>, entry: &Entry) -> Option<usize> {{\n    let key = format!(\"row-{{}}\", entry.id + {id});\n    if rows.iter().any(|r| r.key == key) {{\n        return None;\n    }}\n    rows.push(Row {{ key, height: {id}.0 * 1.5, open: false }});\n    Some(rows.len() - 1)\n}}\n\n"
        ));
        n += 10;
    }
    out
}

fn diff(rng: &mut Rng, lines: usize) -> String {
    let mut out = String::from("@@ -12,8 +12,9 @@\n");
    for _ in 0..lines {
        let mark = [' ', ' ', '-', '+'][rng.below(4)];
        out.push(mark);
        out.push_str(&sentence(rng, 8));
        out.push('\n');
    }
    out
}

fn tool(rng: &mut Rng) -> (Tool, String) {
    match rng.below(5) {
        0 => (
            Tool::Command {
                command: format!("cargo test -p crate{} --locked", rng.below(9)),
            },
            (0..40).map(|_| sentence(rng, 10) + "\n").collect(),
        ),
        1 => (
            Tool::Read {
                path: format!("crates/ui/src/file{}.rs", rng.below(400)),
            },
            source(rng, 60),
        ),
        2 => (
            Tool::Edit {
                changes: vec![FileChange {
                    path: format!("crates/engine/src/file{}.rs", rng.below(400)),
                    kind: ChangeKind::Update,
                    diff: diff(rng, 30),
                }],
            },
            String::from("ok"),
        ),
        3 => (
            Tool::Search {
                pattern: WORDS[rng.below(WORDS.len())].to_string(),
                path: Some("crates".into()),
            },
            (0..25)
                .map(|i| {
                    format!(
                        "crates/ui/src/a{i}.rs:{}: {}\n",
                        rng.below(900),
                        sentence(rng, 7)
                    )
                })
                .collect(),
        ),
        _ => (
            Tool::Web {
                target: format!("https://example.com/docs/{}", rng.below(99)),
            },
            sentence(rng, 120),
        ),
    }
}

/// A thread's journal entries as the engine hears them: text in the small pieces the CLI streams.
pub fn thread(rng: &mut Rng, prompts: usize) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut call = 0;
    for p in 0..prompts {
        out.push(Entry::Prompt {
            prompt: Prompt::text(sentence(rng, 20)),
            at: Some(1_780_000_000_000 + p as u64 * 60_000),
        });
        if p == 0 {
            out.push(Entry::Run {
                event: RunEvent::Started {
                    agent: Agent::Claude,
                    model: "claude-opus-5-5".into(),
                    thread: "bench-thread".into(),
                    cwd: PathBuf::from("/bench"),
                },
            });
        }
        for _ in 0..2 + rng.below(6) {
            let size = 300 + rng.below(900);
            let said = reply(rng, size);
            for piece in pieces(rng, &said) {
                out.push(Entry::Run {
                    event: RunEvent::Text {
                        text: piece.to_string(),
                    },
                });
            }
            for _ in 0..1 + rng.below(4) {
                call += 1;
                let (tool, output) = tool(rng);
                let id = format!("call_{call}");
                out.push(Entry::Run {
                    event: RunEvent::Tool {
                        id: id.clone(),
                        tool,
                    },
                });
                out.push(Entry::Run {
                    event: RunEvent::ToolDone {
                        id,
                        ok: rng.below(20) != 0,
                        output,
                        images: Vec::new(),
                    },
                });
            }
        }
        let size = 1500 + rng.below(3000);
        let said = reply(rng, size);
        for piece in pieces(rng, &said) {
            out.push(Entry::Run {
                event: RunEvent::Text {
                    text: piece.to_string(),
                },
            });
        }
        out.push(Entry::Run {
            event: RunEvent::Usage {
                input: 40_000 + rng.below(90_000) as u64,
                output: 900 + rng.below(4000) as u64,
            },
        });
        out.push(Entry::Run {
            event: RunEvent::Finished {
                status: RunStatus::Done,
                ms: 20_000 + rng.below(200_000) as u64,
                text: String::new(),
                error: None,
            },
        });
    }
    out
}

/// `text` cut into the few characters a CLI streams at a time, on char boundaries.
pub fn pieces<'a>(rng: &mut Rng, text: &'a str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let mut end = (at + 4 + rng.below(28)).min(text.len());
        while !text.is_char_boundary(end) {
            end += 1;
        }
        out.push(&text[at..end]);
        at = end;
    }
    out
}

pub fn state(rng: &mut Rng, spaces: usize, threads: usize) -> AppState {
    let mut id = 0;
    let mut state = AppState::default();
    for s in 0..spaces {
        id += 1;
        let mut space = Space {
            id,
            name: format!("space-{s}"),
            cwd: Some(PathBuf::from(format!("/bench/space-{s}"))),
            ..Space::default()
        };
        for t in 0..threads {
            id += 1;
            space.threads.push(Thread {
                id,
                title: sentence(rng, 5),
                settled: t % 3 == 0,
                created: 1_780_000_000_000 + id,
                touched: 1_780_000_900_000 + id,
                draft: if t % 9 == 0 {
                    sentence(rng, 30)
                } else {
                    String::new()
                },
                ..Thread::default()
            });
        }
        state.spaces.push(space);
    }
    state.next_id = id + 1;
    state
}

pub fn board(rng: &mut Rng, spaces: usize, threads: usize) -> Board {
    let mut board = Board::default();
    for s in 0..spaces as u64 {
        board.spaces.push(BoardSpace {
            id: s,
            name: format!("space-{s}"),
            path: format!("/bench/space-{s}"),
            tag: vec![0x3355_77ff, 0xffff_ffff, 0x2244_66ff, 0xeeee_eeff],
        });
        for t in 0..threads as u64 {
            board.threads.push(BoardThread {
                id: 1000 * (s + 1) + t,
                space: s,
                title: sentence(rng, 5),
                agent: Some(Agent::Claude),
                model: Some("Opus 5.5".into()),
                doing: Some(sentence(rng, 9)),
                place: format!("hs/branch-{t}"),
                cwd: format!("/bench/space-{s}"),
                touched: 1_780_000_000_000 + t,
                rank: t as i64,
                ..BoardThread::default()
            });
        }
    }
    board
}

/// What a build prints: colored status words, paths, long lines that wrap, progress redraws.
pub fn terminal(rng: &mut Rng, bytes: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes + 256);
    let mut n = 0;
    while out.len() < bytes {
        n += 1;
        match rng.below(6) {
            0 => out.extend_from_slice(
                format!(
                    "\x1b[1;32m   Compiling\x1b[0m crate-{n} v0.{}.{} (/bench/crates/crate-{n})\r\n",
                    rng.below(30),
                    rng.below(30)
                )
                .as_bytes(),
            ),
            1 => out.extend_from_slice(
                format!(
                    "\x1b[1;33mwarning\x1b[0m\x1b[1m: unused variable: `{}`\x1b[0m\r\n  \x1b[1;34m-->\x1b[0m src/file{n}.rs:{}:{}\r\n",
                    WORDS[rng.below(WORDS.len())],
                    rng.below(900),
                    rng.below(80)
                )
                .as_bytes(),
            ),
            2 => out.extend_from_slice(
                format!("\r\x1b[2K\x1b[36m    Building\x1b[0m [{:>24}] {n}/900", "=".repeat(n % 24)).as_bytes(),
            ),
            3 => {
                out.extend_from_slice(sentence(rng, 60).as_bytes());
                out.extend_from_slice(b"\r\n");
            }
            _ => out.extend_from_slice(
                format!(
                    "test {}::{}_{n} ... \x1b[32mok\x1b[0m\r\n",
                    WORDS[rng.below(WORDS.len())],
                    WORDS[rng.below(WORDS.len())]
                )
                .as_bytes(),
            ),
        }
    }
    out
}
