// The Search tab: every line in the folder holding the words, grouped by file. A click opens the
// file at that line. The engine does the reading; a newer search ends the one before it.

use std::ops::Range;
use std::time::Duration;

use gpui::{
    AnyElement, ClickEvent, Context, Entity, Focusable, FontWeight, IntoElement, Subscription,
    Task, UniformListScrollHandle, Window, div, prelude::*, uniform_list,
};
use hyprspace_proto::folder::Hit;
use hyprspace_proto::{Command, FolderCommand, Pane};
use hyprspace_theme::MONO;

use super::kinds::file_icon;
use super::{Dock, DockEvent, empty, loading};
use crate::assets::icon;
use crate::colors;
use crate::input::{InputEvent, TextInput};
use crate::zoom::px;

const ROW: f32 = 24.;
/// How long typing rests before the folder is read.
const REST: Duration = Duration::from_millis(180);
/// How long another computer gets to answer before the tab says it didn't.
const LATE: Duration = Duration::from_secs(15);
/// How much of a line shows before its match.
const LEAD: usize = 28;

#[derive(Clone, PartialEq)]
enum Row {
    File { path: String, hits: usize },
    Hit(Hit),
}

pub struct SearchTab {
    input: Entity<TextInput>,
    id: u64,
    rows: Vec<Row>,
    /// How many lines and files the rows hold, and whether the search stopped at its limit.
    found: Option<(usize, usize, bool)>,
    busy: bool,
    late: bool,
    scroll: UniformListScrollHandle,
    wait: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

/// The hits under a row for each file, in the order they came.
fn rows(hits: &[Hit]) -> (Vec<Row>, usize) {
    let mut out: Vec<Row> = Vec::with_capacity(hits.len() + 16);
    let (mut files, mut head) = (0, 0);
    for h in hits {
        let new = !matches!(out.get(head), Some(Row::File { path, .. }) if *path == h.path);
        if new {
            head = out.len();
            files += 1;
            out.push(Row::File {
                path: h.path.clone(),
                hits: 0,
            });
        }
        if let Some(Row::File { hits, .. }) = out.get_mut(head) {
            *hits += 1;
        }
        out.push(Row::Hit(h.clone()));
    }
    (out, files)
}

/// A hit's line as what comes before the match, the match, and the rest. A long lead keeps
/// only its end, so the match stays in a narrow dock.
fn parts(h: &Hit) -> (String, &str, &str) {
    let (start, end) = (h.start as usize, (h.start + h.len) as usize);
    let (Some(lead), Some(word), Some(rest)) = (
        h.text.get(..start),
        h.text.get(start..end),
        h.text.get(end..),
    ) else {
        return (h.text.clone(), "", "");
    };
    let n = lead.chars().count();
    let lead = if n > LEAD {
        let cut: String = lead.chars().skip(n - LEAD).collect();
        format!("\u{2026}{cut}")
    } else {
        lead.to_string()
    };
    (lead, word, rest)
}

fn summary(lines: usize, files: usize, more: bool) -> String {
    let s = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let said = format!(
        "{} in {}",
        s(lines, "line", "lines"),
        s(files, "file", "files")
    );
    if more {
        format!("The first {said}. Add a word to narrow it.")
    } else {
        said
    }
}

impl SearchTab {
    pub fn new(cx: &mut Context<Dock>) -> Self {
        let input = cx.new(|cx| TextInput::new("Search in files", false, cx));
        let sub = cx.subscribe(
            &input,
            |d: &mut Dock, _, e: &InputEvent, cx: &mut Context<Dock>| match e {
                InputEvent::Changed => d.search_soon(cx),
                InputEvent::Submit => d.search_now(cx),
                _ => {}
            },
        );
        Self {
            input,
            // two apps can ask the same engine, so the ids start somewhere of their own
            id: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64),
            rows: Vec::new(),
            found: None,
            busy: false,
            late: false,
            scroll: UniformListScrollHandle::new(),
            wait: None,
            _subs: vec![sub],
        }
    }

    pub(super) fn reset(&mut self) {
        self.id += 1;
        self.rows.clear();
        self.found = None;
        self.busy = false;
        self.late = false;
        self.wait = None;
    }
}

impl Dock {
    pub fn focus_search(&self, window: &mut Window, cx: &mut gpui::App) {
        let focus = self.search.input.focus_handle(cx);
        window.focus(&focus, cx);
    }

    fn search_soon(&mut self, cx: &mut Context<Self>) {
        self.search.wait = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REST).await;
            let _ = this.update(cx, |d, cx| d.search_now(cx));
        }));
    }

    pub(super) fn search_now(&mut self, cx: &mut Context<Self>) {
        let query = self.search.input.read(cx).text().to_string();
        self.search.reset();
        let Some(cwd) = self.folder.clone() else {
            return;
        };
        if query.trim().is_empty() {
            cx.notify();
            return;
        }
        let id = self.search.id;
        self.search.busy = true;
        self.client
            .send(Command::Folder(FolderCommand::Search { cwd, query, id }));
        if self.machine.is_some() {
            self.search.wait = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(LATE).await;
                let _ = this.update(cx, |d, cx| {
                    if d.search.busy && d.search.id == id {
                        d.search.late = true;
                        cx.notify();
                    }
                });
            }));
        }
        cx.notify();
    }

    pub(super) fn search_found(&mut self, id: u64, hits: &[Hit], more: bool) {
        if id != self.search.id {
            return;
        }
        let (rows, files) = rows(hits);
        self.search.rows = rows;
        self.search.found = Some((hits.len(), files, more));
        self.search.busy = false;
        self.search.late = false;
        self.search.scroll = UniformListScrollHandle::new();
    }

    fn search_row(&self, i: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let row = div()
            .id(("found", i))
            .w_full()
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(ROW))
            .pr(px(8.))
            .rounded(px(6.))
            .overflow_hidden()
            .whitespace_nowrap();
        Some(match self.search.rows.get(i)? {
            Row::File { path, hits } => {
                let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
                let (glyph, tint) = file_icon(name);
                row.pl(px(8.))
                    .text_size(px(12.5))
                    .child(icon(glyph, 14., tint))
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors::text1())
                            .child(name.to_string()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(11.5))
                            .text_color(colors::text3())
                            .child(dir.to_string()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .font_family(MONO)
                            .text_size(px(11.))
                            .text_color(colors::text3())
                            .child(hits.to_string()),
                    )
                    .into_any_element()
            }
            Row::Hit(h) => {
                let (lead, word, rest) = parts(h);
                let (path, line) = (h.path.clone(), h.line);
                row.pl(px(8.))
                    .font_family(MONO)
                    .text_size(px(11.5))
                    .cursor_pointer()
                    .hover(|s| s.bg(colors::ink(0.05)))
                    .on_click(cx.listener(move |d, _: &ClickEvent, _, cx| {
                        if let Some(folder) = &d.folder {
                            cx.emit(DockEvent::Open(Pane::File {
                                path: folder.join(&path),
                                line: Some(line),
                                col: None,
                            }));
                        }
                    }))
                    .child(
                        div()
                            .flex_none()
                            .w(px(34.))
                            .flex()
                            .justify_end()
                            .text_color(colors::text3())
                            .child(line.to_string()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_color(colors::text2())
                            .child(div().flex_none().child(lead))
                            .child(
                                div()
                                    .flex_none()
                                    .rounded(px(3.))
                                    .bg(colors::ink(0.14))
                                    .text_color(colors::text1())
                                    .child(word.to_string()),
                            )
                            .child(div().flex_none().child(rest.to_string())),
                    )
                    .into_any_element()
            }
        })
    }

    pub(super) fn search_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let typing = self.search.input.focus_handle(cx).is_focused(window);
        let asked = !self.search.input.read(cx).text().trim().is_empty();
        let body = match self.search.found {
            _ if self.search.late => empty(
                "No answer. The other computer may need a newer HyprSpace to search its files.",
            ),
            None if self.search.busy => loading("Searching"),
            None if asked => loading("Searching"),
            None => empty("Lowercase words match any case. A capital letter makes it exact."),
            Some((0, ..)) => empty("Nothing found."),
            Some((lines, files, more)) => div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex_none()
                        .px(px(14.))
                        .pb(px(6.))
                        .text_size(px(11.5))
                        .text_color(colors::text3())
                        .child(summary(lines, files, more)),
                )
                .child(
                    uniform_list(
                        "found",
                        self.search.rows.len(),
                        cx.processor(|d, range: Range<usize>, _, cx| {
                            range.filter_map(|i| d.search_row(i, cx)).collect()
                        }),
                    )
                    .flex_1()
                    .px(px(6.))
                    .pb(px(10.))
                    .track_scroll(&self.search.scroll),
                )
                .into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div().flex_none().px(px(12.)).pt(px(4.)).pb(px(10.)).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .h(px(32.))
                        .px(px(10.))
                        .rounded(px(10.))
                        .border_1()
                        .border_color(colors::ink(if typing { 0.12 } else { 0. }))
                        .bg(colors::ink(0.04))
                        .text_size(px(12.5))
                        .child(icon("search", 13., colors::text3()))
                        .child(div().flex_1().min_w_0().child(self.search.input.clone())),
                ),
            )
            .child(body)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(path: &str, line: u32, text: &str, word: &str) -> Hit {
        Hit {
            path: path.into(),
            line,
            text: text.into(),
            start: text.find(word).unwrap() as u32,
            len: word.len() as u32,
        }
    }

    #[test]
    fn hits_sit_under_a_row_for_their_file() {
        let hits = [
            hit("src/a.rs", 1, "let x", "x"),
            hit("src/a.rs", 9, "x + 1", "x"),
            hit("b.rs", 2, "x", "x"),
        ];
        let (rows, files) = rows(&hits);
        assert_eq!(files, 2);
        assert_eq!(rows.len(), 5);
        assert!(matches!(&rows[0], Row::File { path, hits: 2 } if path == "src/a.rs"));
        assert!(matches!(&rows[3], Row::File { path, hits: 1 } if path == "b.rs"));
        assert_eq!(summary(3, 2, false), "3 lines in 2 files");
        assert_eq!(summary(1, 1, false), "1 line in 1 file");
        assert!(summary(1000, 40, true).starts_with("The first 1000 lines in 40 files."));
    }

    #[test]
    fn a_long_lead_keeps_its_end() {
        let text = format!("{}é needle after", "a".repeat(80));
        let h = hit("a", 1, &text, "needle");
        let (lead, word, rest) = parts(&h);
        assert_eq!((word, rest), ("needle", " after"));
        assert_eq!(lead.chars().count(), LEAD + 1);
        assert!(lead.starts_with('\u{2026}') && lead.ends_with("é "));
        let short = hit("a", 1, "a needle", "needle");
        assert_eq!(parts(&short).0, "a ");
        // a match the text can't hold shows the line as it is
        let bad = Hit {
            start: 90,
            ..short.clone()
        };
        assert_eq!(parts(&bad), ("a needle".to_string(), "", ""));
    }
}
