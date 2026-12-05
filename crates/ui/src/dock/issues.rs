// The Issues tab: the repo's issues through the user's own `gh`. A row opens to the issue's text
// and comments, with a new thread about it, its page on GitHub, and close or reopen. A form at
// the top opens a new one.

use std::collections::HashMap;

use gpui::{
    AnyElement, ClickEvent, Context, Entity, Focusable, FontWeight, IntoElement, Subscription,
    Window, div, prelude::*,
};
use hyprspace_proto::git::{Issue, IssueDetail};
use hyprspace_proto::state::DockTab;
use hyprspace_proto::{Command, FolderCommand};
use hyprspace_theme::MONO;

use super::{Dock, DockEvent, empty, loading};
use crate::assets::icon;
use crate::colors;
use crate::input::{InputEvent, TextInput};
use crate::widgets;
use crate::zoom::px;

pub struct IssuesTab {
    list: Option<Result<Vec<Issue>, String>>,
    closed: bool,
    asked: bool,
    /// The row that is open.
    open: Option<u64>,
    details: HashMap<u64, Result<IssueDetail, String>>,
    form: bool,
    title: Entity<TextInput>,
    body: Entity<TextInput>,
    busy: Option<&'static str>,
    /// What the last open, close or reopen came to.
    note: Option<Result<String, String>>,
    _subs: Vec<Subscription>,
}

/// What a new thread about an issue starts with: enough for the agent to read the rest itself.
pub fn prompt(i: &Issue) -> String {
    format!("Work on issue #{}: {}\n{}\n", i.number, i.title, i.url)
}

/// The dim line under a title: labels, who opened it, and how much was said.
fn about(i: &Issue) -> String {
    let mut parts: Vec<String> = i.labels.clone();
    if !i.author.is_empty() {
        parts.push(format!("by {}", i.author));
    }
    match i.comments {
        0 => {}
        1 => parts.push("1 comment".into()),
        n => parts.push(format!("{n} comments")),
    }
    parts.join(" \u{b7} ")
}

fn small(id: impl Into<gpui::ElementId>, label: &'static str) -> gpui::Stateful<gpui::Div> {
    widgets::button(id, label)
        .h(px(24.))
        .px(px(9.))
        .text_size(px(11.5))
}

fn words(text: String, color: gpui::Hsla) -> gpui::Div {
    div()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(color)
        .child(text)
}

impl IssuesTab {
    pub fn new(cx: &mut Context<Dock>) -> Self {
        let title = cx.new(|cx| TextInput::new("Title", false, cx));
        let body = cx.new(|cx| TextInput::new("What is wrong, or what is wanted", true, cx));
        let on_input =
            |d: &mut Dock, _: Entity<TextInput>, e: &InputEvent, cx: &mut Context<Dock>| match e {
                InputEvent::Submit => d.create_issue(cx),
                InputEvent::Cancel => {
                    d.issues.form = false;
                    cx.notify();
                }
                InputEvent::Changed => cx.notify(),
                _ => {}
            };
        let subs = vec![
            cx.subscribe(&title, on_input),
            cx.subscribe(&body, on_input),
        ];
        Self {
            list: None,
            closed: false,
            asked: false,
            open: None,
            details: HashMap::new(),
            form: false,
            title,
            body,
            busy: None,
            note: None,
            _subs: subs,
        }
    }

    pub(super) fn reset(&mut self) {
        self.list = None;
        self.asked = false;
        self.open = None;
        self.details.clear();
        self.form = false;
        self.busy = None;
        self.note = None;
    }
}

impl Dock {
    /// Asks for the list once the tab is in front, and again after `reset` or a refresh.
    pub(super) fn want_issues(&mut self) {
        let Some(cwd) = self.folder.clone() else {
            return;
        };
        let front = self.front() == Some(DockTab::Issues) && self.side.is_none();
        if !self.open || !front || self.machine.is_some() || self.issues.asked {
            return;
        }
        self.issues.asked = true;
        self.client.send(Command::Folder(FolderCommand::Issues {
            cwd,
            closed: self.issues.closed,
        }));
    }

    fn reload_issues(&mut self, cx: &mut Context<Self>) {
        self.issues.asked = false;
        self.issues.list = None;
        self.issues.details.clear();
        self.want_issues();
        cx.notify();
    }

    pub(super) fn issues_listed(&mut self, closed: bool, result: &Result<Vec<Issue>, String>) {
        if closed == self.issues.closed {
            self.issues.list = Some(result.clone());
        }
    }

    pub(super) fn issue_read(&mut self, number: u64, result: &Result<IssueDetail, String>) {
        self.issues.details.insert(number, result.clone());
    }

    pub(super) fn issue_done(&mut self, result: &Result<String, String>, cx: &mut Context<Self>) {
        self.issues.busy = None;
        self.issues.note = Some(result.clone());
        if result.is_ok() {
            self.issues.form = false;
            self.issues.title.update(cx, |i, cx| i.set_text("", cx));
            self.issues.body.update(cx, |i, cx| i.set_text("", cx));
            self.reload_issues(cx);
        }
    }

    fn create_issue(&mut self, cx: &mut Context<Self>) {
        let Some(cwd) = self.folder.clone() else {
            return;
        };
        let title = self.issues.title.read(cx).text().trim().to_string();
        if title.is_empty() || self.issues.busy.is_some() || !self.issues.form {
            return;
        }
        self.issues.busy = Some("Opening the issue");
        self.issues.note = None;
        self.client
            .send(Command::Folder(FolderCommand::CreateIssue {
                cwd,
                title,
                body: self.issues.body.read(cx).text().trim().to_string(),
            }));
        cx.notify();
    }

    fn set_issue(&mut self, number: u64, open: bool, cx: &mut Context<Self>) {
        let Some(cwd) = self.folder.clone() else {
            return;
        };
        if self.issues.busy.is_some() {
            return;
        }
        self.issues.busy = Some(if open { "Reopening" } else { "Closing" });
        self.issues.note = None;
        self.client.send(Command::Folder(FolderCommand::SetIssue {
            cwd,
            number,
            open,
        }));
        cx.notify();
    }

    fn toggle_issue(&mut self, number: u64, cx: &mut Context<Self>) {
        if self.issues.open == Some(number) {
            self.issues.open = None;
        } else {
            self.issues.open = Some(number);
            if !self.issues.details.contains_key(&number)
                && let Some(cwd) = self.folder.clone()
            {
                self.client
                    .send(Command::Folder(FolderCommand::Issue { cwd, number }));
            }
        }
        cx.notify();
    }

    fn issue_form(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let typing = self.issues.title.focus_handle(cx).is_focused(window)
            || self.issues.body.focus_handle(cx).is_focused(window);
        let ready =
            self.issues.busy.is_none() && !self.issues.title.read(cx).text().trim().is_empty();
        let label = self.issues.busy.unwrap_or("Open issue");
        let go = widgets::primary("issue-create", label)
            .when(!ready, |d| d.opacity(0.5).cursor_default())
            .when(ready, |d| {
                d.on_click(cx.listener(|d, _: &ClickEvent, _, cx| d.create_issue(cx)))
            });
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(8.))
            .px(px(12.))
            .pb(px(10.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(colors::ink(if typing { 0.12 } else { 0. }))
                    .bg(colors::ink(0.04))
                    .text_size(px(12.5))
                    .child(
                        div()
                            .px(px(10.))
                            .py(px(8.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(self.issues.title.clone()),
                    )
                    .child(
                        div()
                            .min_h(px(72.))
                            .px(px(10.))
                            .pb(px(8.))
                            .child(self.issues.body.clone()),
                    ),
            )
            .child(
                div().flex().gap(px(6.)).child(go).child(
                    small("issue-cancel", "Cancel")
                        .h(px(26.))
                        .on_click(cx.listener(|d, _: &ClickEvent, _, cx| {
                            d.issues.form = false;
                            cx.notify();
                        })),
                ),
            )
            .into_any_element()
    }

    fn issue_open(&self, i: &Issue, cx: &mut Context<Self>) -> AnyElement {
        let text = match self.issues.details.get(&i.number) {
            None => loading("Reading the issue"),
            Some(Err(e)) => words(e.clone(), colors::error()).into_any_element(),
            Some(Ok(d)) => {
                let body = if d.body.is_empty() {
                    words("No description.".into(), colors::text3())
                } else {
                    words(d.body.clone(), colors::text2())
                };
                let notes = d.notes.iter().map(|n| {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .pl(px(8.))
                        .border_l_1()
                        .border_color(colors::ink(0.1))
                        .child(words(n.author.clone(), colors::text3()))
                        .child(words(n.body.clone(), colors::text2()))
                });
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(body)
                    .children(notes)
                    .into_any_element()
            }
        };
        let (number, open, url) = (i.number, i.open, i.url.clone());
        let issue = i.clone();
        let busy = self.issues.busy.is_some();
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .pl(px(30.))
            .pr(px(10.))
            .pb(px(10.))
            .child(text)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .child(
                        small(("issue-thread", number as usize), "New thread").on_click(
                            cx.listener(move |_, _: &ClickEvent, _, cx| {
                                cx.emit(DockEvent::IssueThread(issue.clone()))
                            }),
                        ),
                    )
                    .child(
                        small(("issue-web", number as usize), "Open on GitHub")
                            .on_click(move |_: &ClickEvent, _, cx| cx.open_url(&url)),
                    )
                    .child(
                        small(
                            ("issue-set", number as usize),
                            if open { "Close" } else { "Reopen" },
                        )
                        .when(busy, |d| d.opacity(0.5).cursor_default())
                        .when(!busy, |d| {
                            d.on_click(cx.listener(move |d, _: &ClickEvent, _, cx| {
                                d.set_issue(number, !open, cx)
                            }))
                        }),
                    ),
            )
            .into_any_element()
    }

    fn issue_row(&self, i: &Issue, cx: &mut Context<Self>) -> AnyElement {
        let number = i.number;
        let on = self.issues.open == Some(number);
        let about = about(i);
        let glyph = if i.open {
            icon("circle-dot", 14., colors::ok())
        } else {
            icon("circle-check", 14., colors::text3())
        };
        let head = div()
            .id(("issue", number as usize))
            .flex()
            .gap(px(8.))
            .px(px(8.))
            .py(px(7.))
            .rounded(px(8.))
            .cursor_pointer()
            .when(!on, |d| d.hover(|s| s.bg(colors::ink(0.05))))
            .on_click(cx.listener(move |d, _: &ClickEvent, _, cx| d.toggle_issue(number, cx)))
            .child(div().flex_none().pt(px(2.)).child(glyph))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(
                        div()
                            .flex()
                            .gap(px(6.))
                            .text_size(px(12.5))
                            .child(
                                div()
                                    .flex_none()
                                    .font_family(MONO)
                                    .text_size(px(11.5))
                                    .text_color(colors::text3())
                                    .child(format!("#{number}")),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .when(!on, |d| d.truncate())
                                    .text_color(colors::text1())
                                    .child(i.title.clone()),
                            ),
                    )
                    .when(!about.is_empty(), |d| {
                        d.child(
                            div()
                                .truncate()
                                .text_size(px(11.5))
                                .text_color(colors::text3())
                                .child(about),
                        )
                    }),
            );
        div()
            .flex()
            .flex_col()
            .rounded(px(8.))
            .when(on, |d| d.bg(colors::ink(0.035)))
            .child(head)
            .when(on, |d| d.child(self.issue_open(i, cx)))
            .into_any_element()
    }

    pub(super) fn issues_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.machine.is_some() {
            return empty("Issues show for threads on this computer.");
        }
        let closed = self.issues.closed;
        let pick = |want: bool| {
            cx.listener(move |d: &mut Dock, _: &ClickEvent, _, cx| {
                if d.issues.closed != want {
                    d.issues.closed = want;
                    d.issues.open = None;
                    d.reload_issues(cx);
                }
            })
        };
        let head = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(40.))
            .px(px(12.))
            .child(
                widgets::segments()
                    .child(
                        widgets::segment("issues-open", None, "Open", !closed, false)
                            .on_click(pick(false)),
                    )
                    .child(
                        widgets::segment("issues-closed", None, "Closed", closed, false)
                            .on_click(pick(true)),
                    ),
            )
            .child(div().flex_1())
            .child(
                widgets::icon_button("issues-refresh", "refresh-cw", 26.)
                    .tooltip(widgets::tip("Ask GitHub again"))
                    .on_click(cx.listener(|d, _: &ClickEvent, _, cx| d.reload_issues(cx))),
            )
            .when(!self.issues.form, |d| {
                d.child(
                    small("issues-new", "New issue")
                        .h(px(26.))
                        .on_click(cx.listener(|d, _: &ClickEvent, window, cx| {
                            d.issues.form = true;
                            d.issues.note = None;
                            let focus = d.issues.title.focus_handle(cx);
                            window.focus(&focus, cx);
                            cx.notify();
                        })),
                )
            });
        let note = self.issues.note.as_ref().map(|n| {
            let (text, color) = match n {
                Ok(line) => (line.clone(), colors::text3()),
                Err(e) => (e.clone(), colors::error()),
            };
            div()
                .flex_none()
                .px(px(12.))
                .pb(px(8.))
                .child(words(text, color).text_size(px(11.5)))
        });
        let list = match &self.issues.list {
            None => loading("Asking GitHub"),
            Some(Err(e)) => div()
                .px(px(14.))
                .py(px(12.))
                .child(words(e.clone(), colors::text3()))
                .into_any_element(),
            Some(Ok(all)) if all.is_empty() => empty(if closed {
                "No closed issues."
            } else {
                "No open issues."
            }),
            Some(Ok(all)) => {
                let rows: Vec<AnyElement> = all.iter().map(|i| self.issue_row(i, cx)).collect();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .px(px(6.))
                    .pb(px(10.))
                    .children(rows)
                    .into_any_element()
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(head)
            .when(self.issues.form, |d| d.child(self.issue_form(window, cx)))
            .children(note)
            .child(
                div()
                    .id("dock-issues")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(list),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dim_line_names_labels_author_and_comments() {
        let mut i = Issue {
            number: 4,
            title: "Crash".into(),
            open: true,
            url: "https://github.com/a/b/issues/4".into(),
            author: "sam".into(),
            labels: vec!["bug".into()],
            comments: 1,
        };
        assert_eq!(about(&i), "bug \u{b7} by sam \u{b7} 1 comment");
        i.comments = 3;
        i.labels.clear();
        assert_eq!(about(&i), "by sam \u{b7} 3 comments");
        assert_eq!(about(&Issue::default()), "");
        assert_eq!(
            prompt(&i),
            "Work on issue #4: Crash\nhttps://github.com/a/b/issues/4\n"
        );
    }
}
