// Search in files, for the dock's Search tab: every line holding the words, in the files git
// knows or would add. A newer search ends the one before it, so typing never queues up scans.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use hyprspace_proto::folder::Hit;

/// The search asked for last. A scan stops once it isn't that one.
pub static NEWEST: AtomicU64 = AtomicU64::new(0);

const MAX_HITS: usize = 1000;
const MAX_PER_FILE: usize = 50;
const MAX_FILE: u64 = 1024 * 1024;
const MAX_LINE: usize = 240;

/// The hits and whether there were more than fit. None when `newest` moved on to another search.
pub fn search(
    cwd: &Path,
    files: &[String],
    query: &str,
    (id, newest): (u64, &AtomicU64),
) -> Option<(Vec<Hit>, bool)> {
    let exact = query.chars().any(char::is_uppercase);
    let needle = if exact {
        query.to_string()
    } else {
        query.to_ascii_lowercase()
    };
    let mut hits = Vec::new();
    if needle.trim().is_empty() {
        return Some((hits, false));
    }
    for file in files {
        if newest.load(Ordering::Relaxed) != id {
            return None;
        }
        let path = cwd.join(file);
        if std::fs::metadata(&path).map_or(true, |m| m.len() > MAX_FILE) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if bytes.iter().take(8192).any(|&b| b == 0) {
            continue;
        }
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        scan(file, &text, &needle, exact, &mut hits);
        if hits.len() >= MAX_HITS {
            hits.truncate(MAX_HITS);
            return Some((hits, true));
        }
    }
    Some((hits, false))
}

fn scan(file: &str, text: &str, needle: &str, exact: bool, hits: &mut Vec<Hit>) {
    let mut found = 0;
    for (n, line) in text.lines().enumerate() {
        // lowering ASCII only keeps every byte where it was, so the match lands on `line`
        let at = if exact {
            line.find(needle)
        } else {
            line.to_ascii_lowercase().find(needle)
        };
        let Some(at) = at else {
            continue;
        };
        hits.push(hit(file, n, line, at, needle.len()));
        found += 1;
        if found == MAX_PER_FILE {
            return;
        }
    }
}

/// The line without its indent, cut around the match when it is long.
fn hit(file: &str, n: usize, line: &str, at: usize, len: usize) -> Hit {
    let indent = line.len() - line.trim_start().len();
    let mut from = indent.min(at);
    if at - from > MAX_LINE / 2 {
        from = at - MAX_LINE / 2;
        while !line.is_char_boundary(from) {
            from += 1;
        }
    }
    let mut to = line.len().min(from + MAX_LINE).max(at + len);
    while !line.is_char_boundary(to) {
        to += 1;
    }
    Hit {
        path: file.to_string(),
        line: n as u32 + 1,
        text: line[from..to].trim_end().to_string(),
        start: (at - from) as u32,
        len: len as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, query: &str) -> Vec<Hit> {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), text).unwrap();
        std::fs::write(dir.path().join("b.bin"), b"needle\0needle").unwrap();
        let files = ["a.txt".to_string(), "b.bin".to_string(), "gone".to_string()];
        search(dir.path(), &files, query, (1, &AtomicU64::new(1)))
            .unwrap()
            .0
    }

    #[test]
    fn lowercase_words_match_any_case_and_a_capital_makes_it_exact() {
        let text = "fn Needle() {}\n    let needle = 1;\nnothing\n";
        let any = run(text, "needle");
        assert_eq!(any.len(), 2);
        assert_eq!((any[0].line, any[1].line), (1, 2));
        // the indent is gone, and the match is marked inside what is left
        assert_eq!(any[1].text, "let needle = 1;");
        let h = &any[1];
        assert_eq!(
            &h.text[h.start as usize..(h.start + h.len) as usize],
            "needle"
        );
        let exact = run(text, "Needle");
        assert_eq!(exact.len(), 1);
        assert_eq!(exact[0].line, 1);
        assert!(run(text, "  ").is_empty());
    }

    #[test]
    fn a_long_line_is_cut_around_its_match() {
        let line = format!("{}é needle {}", "x".repeat(600), "y".repeat(600));
        let hits = run(&line, "needle");
        let h = &hits[0];
        assert!(h.text.len() <= MAX_LINE + 4);
        assert_eq!(
            &h.text[h.start as usize..(h.start + h.len) as usize],
            "needle"
        );
    }

    #[test]
    fn an_older_search_gives_way() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "needle").unwrap();
        let files = ["a.txt".to_string()];
        assert!(search(dir.path(), &files, "needle", (1, &AtomicU64::new(2))).is_none());
    }
}
