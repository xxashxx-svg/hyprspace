use std::time::{Duration, Instant};

use hyprspace_proto::Tool;
use serde_json::{Value, json};

use super::tools;

const PACE: Duration = Duration::from_millis(120);

/// A tool call whose input is still being written.
pub(crate) struct Draft {
    id: String,
    name: String,
    json: String,
    sent: Option<(Instant, Tool)>,
}

impl Draft {
    pub(crate) fn new(block: &Value) -> Self {
        Self {
            id: block["id"].as_str().unwrap_or_default().to_string(),
            name: block["name"].as_str().unwrap_or_default().to_string(),
            json: String::new(),
            sent: None,
        }
    }

    /// The call as far as it is written, when that is more than was last handed out.
    pub(crate) fn grow(&mut self, part: &str) -> Option<(String, Tool)> {
        self.json.push_str(part);
        if self
            .sent
            .as_ref()
            .is_some_and(|(at, _)| at.elapsed() < PACE)
        {
            return None;
        }
        let tool = tools::decode(&self.name, &whole(&self.json)?);
        let last = self.sent.as_ref().map(|(_, t)| t);
        if last == Some(&tool) || (last.is_none() && tool == tools::decode(&self.name, &json!({})))
        {
            return None;
        }
        self.sent = Some((Instant::now(), tool.clone()));
        Some((self.id.clone(), tool))
    }
}

/// JSON cut off anywhere, closed so it parses: an open string ends where it is and a key with no
/// value yet gets null. None when the cut is inside something that can't be closed, like `tru`.
fn whole(part: &str) -> Option<Value> {
    let mut close = Vec::new();
    let (mut quoted, mut escaped) = (false, false);
    for c in part.chars() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '{' if !quoted => close.push('}'),
            '[' if !quoted => close.push(']'),
            '}' | ']' if !quoted => {
                close.pop();
            }
            _ => {}
        }
    }
    let close: String = close.iter().rev().collect();
    let mut part = part.trim_end();
    if escaped {
        part = &part[..part.len() - 1];
    } else if quoted && let Some(u) = part.rfind("\\u").filter(|u| part.len() - u < 6) {
        part = &part[..u];
    }
    let ends: &[&str] = if quoted {
        &["\"", "\":null"]
    } else {
        part = part.trim_end_matches(',');
        &["", "null", ":null"]
    };
    ends.iter()
        .find_map(|end| serde_json::from_str(&format!("{part}{end}{close}")).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_cut_anywhere_parses_or_waits() {
        let full = r#"{"file_path":"C:\\a\\b.rs","content":"line \"one\"\n\u00e9 two","n":[1,{"k":true}],"last":null}"#;
        let want: Value = serde_json::from_str(full).unwrap();
        let mut parsed = 0;
        for end in (0..=full.len()).filter(|e| full.is_char_boundary(*e)) {
            let Some(v) = whole(&full[..end]) else {
                continue;
            };
            parsed += 1;
            if let Some(path) = v["file_path"].as_str() {
                assert!(r"C:\a\b.rs".starts_with(path), "{path}");
            }
            if let Some(content) = v["content"].as_str() {
                assert!("line \"one\"\n\u{e9} two".starts_with(content), "{content}");
            }
        }
        assert!(parsed > full.len() * 3 / 4, "{parsed} of {}", full.len());
        assert_eq!(whole(full), Some(want));
    }

    #[test]
    fn a_draft_hands_out_only_what_changed() {
        let mut d = Draft::new(&json!({ "id": "t1", "name": "Bash" }));
        assert_eq!(d.grow(""), None);
        assert_eq!(d.grow("{\"comm"), None, "nothing to show yet");
        let (id, tool) = d.grow("and\":\"ls").expect("a command so far");
        assert_eq!(id, "t1");
        assert_eq!(
            tool,
            Tool::Command {
                command: "ls".into()
            }
        );
        assert_eq!(d.grow(" -la"), None, "too soon after the last one");
    }
}
