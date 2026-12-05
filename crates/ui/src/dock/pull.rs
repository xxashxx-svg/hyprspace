// The pull request of the branch the Git tab shows, between the branch and its changed files: its
// state, review and checks, and what can be done to it from here. A branch without one offers to
// open one, or to link one whose branch has another name.

use gpui::{
    AnyElement, ClickEvent, Context, Entity, Focusable, FontWeight, IntoElement, Pixels, Point,
    Subscription, div, prelude::*,
};
use hyprspace_proto::git::{
    Check, Checks, MergeMethod, PrAction, PrDefaults, PrDetail, PrState, PullRequest, Review,
};
use hyprspace_proto::{Command, FolderCommand};
use hyprspace_theme::MONO;

use super::{Dock, DockEvent};
use crate::assets::icon;
use crate::colors;
use crate::input::{InputEvent, TextInput};
use crate::widgets;
use crate::zoom::px;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Idle,
    Form,
    Merge,
    Link,
}

pub struct Pull {
    pr: Option<PullRequest>,
    /// Linked by hand, so it can be unlinked.
    linked: bool,
    known: bool,
    detail: Option<(u64, PrDetail)>,
    /// The pull request and checks state `detail` was last asked for.
    asked: Option<(u64, Checks)>,
    checks_open: bool,
    mode: Mode,
    title: Entity<TextInput>,
    body: Entity<TextInput>,
    link: Entity<TextInput>,
    defaults: Option<PrDefaults>,
    base: String,
    base_menu: Option<Point<Pixels>>,
    draft: bool,
    method: Option<MergeMethod>,
    delete_branch: bool,
    busy: Option<&'static str>,
    note: Option<Result<String, String>>,
    _subs: Vec<Subscription>,
}

/// The number in what was typed or pasted: `12`, `#12`, or a pull request's address.
pub(super) fn number_in(text: &str) -> Option<u64> {
    let text = text.trim();
    let tail = match text.split_once("/pull/") {
        Some((_, rest)) => rest.split(['/', '?', '#']).next().unwrap_or_default(),
        None => text.trim_start_matches('#'),
    };
    tail.parse().ok().filter(|n| *n > 0)
}

/// What the checks add up to, in words.
pub(super) fn checks_line(checks: &[Check]) -> String {
    let count = |s: Checks| checks.iter().filter(|c| c.state == s).count();
    let (failing, pending, passing) = (
        count(Checks::Failing),
        count(Checks::Pending),
        count(Checks::Passing),
    );
    let plural = |n: usize| if n == 1 { "check" } else { "checks" };
    if failing > 0 {
        format!("{failing} {} failing", plural(failing))
    } else if pending > 0 {
        format!("{pending} {} running", plural(pending))
    } else if passing > 0 {
        format!("{passing} {} passed", plural(passing))
    } else {
        "No checks".to_string()
    }
}

fn state_look(state: PrState) -> (&'static str, &'static str, gpui::Hsla) {
    match state {
        PrState::Open => ("git-pull-request", "Open", colors::tone(163.)),
        PrState::Draft => ("git-pull-request", "Draft", colors::text3()),
        PrState::Merged => ("git-merge", "Merged", colors::tone(293.)),
        PrState::Closed => ("git-pull-request-closed", "Closed", colors::tone(22.)),
    }
}

pub(crate) fn review_words(review: Review) -> Option<&'static str> {
    match review {
        Review::None => None,
        Review::Required => Some("Review required"),
        Review::Approved => Some("Approved"),
        Review::ChangesRequested => Some("Changes requested"),
    }
}

fn check_color(state: Checks) -> gpui::Hsla {
    match state {
        Checks::Failing => colors::error(),
        Checks::Pending => colors::busy(),
        Checks::Passing => colors::ok(),
        Checks::None => colors::text3(),
    }
}

fn quiet(id: &'static str, label: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .h(px(24.))
        .px(px(9.))
        .rounded(px(6.))
        .bg(colors::ink(0.07))
        .text_size(px(11.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors::text1())
        .cursor_pointer()
        .hover(|s| s.bg(colors::ink(0.11)))
        .child(label)
}

impl Pull {
    pub fn new(cx: &mut Context<Dock>) -> Self {
        let title = cx.new(|cx| TextInput::new("Title", false, cx));
        let body = cx.new(|cx| TextInput::new("Description", true, cx));
        let link = cx.new(|cx| TextInput::new("Number or address", false, cx));
        let typed =
            |d: &mut Dock, input: Entity<TextInput>, e: &InputEvent, cx: &mut Context<Dock>| {
                match e {
                    InputEvent::Submit if input == d.pull.link => d.link_pr(cx),
                    InputEvent::Submit if input == d.pull.title => d.create_pr(cx),
                    InputEvent::Cancel => d.pull.mode = Mode::Idle,
                    _ => {}
                }
                cx.notify();
            };
        let subs = vec![
            cx.subscribe(&title, typed),
            cx.subscribe(&body, typed),
            cx.subscribe(&link, typed),
        ];
        Self {
            pr: None,
            linked: false,
            known: false,
            detail: None,
            asked: None,
            checks_open: false,
            mode: Mode::Idle,
            title,
            body,
            link,
            defaults: None,
            base: String::new(),
            base_menu: None,
            draft: false,
            method: None,
            delete_branch: false,
            busy: None,
            note: None,
            _subs: subs,
        }
    }

    /// A new folder: nothing about the last one's pull request carries over.
    pub fn reset(&mut self) {
        self.pr = None;
        self.linked = false;
        self.known = false;
        self.detail = None;
        self.asked = None;
        self.checks_open = false;
        self.mode = Mode::Idle;
        self.defaults = None;
        self.base_menu = None;
        self.busy = None;
        self.note = None;
    }
}

impl Dock {
    /// The pull request of the thread on screen, and whether it was linked by hand.
    pub fn set_pr(
        &mut self,
        pr: Option<PullRequest>,
        linked: bool,
        known: bool,
        cx: &mut Context<Self>,
    ) {
        if self.pull.pr == pr && self.pull.linked == linked && self.pull.known == known {
            return;
        }
        self.pull.known = known;
        if self.pull.pr.as_ref().map(|p| p.number) != pr.as_ref().map(|p| p.number) {
            self.pull.detail = None;
            self.pull.checks_open = false;
            self.pull.mode = Mode::Idle;
        }
        self.pull.pr = pr;
        self.pull.linked = linked;
        self.ask_detail();
        cx.notify();
    }

    /// Asks for the checks again when the pull request or what its checks add up to changed.
    pub(super) fn ask_detail(&mut self) {
        let (Some(pr), Some(cwd)) = (&self.pull.pr, &self.folder) else {
            return;
        };
        let want = (pr.number, pr.checks);
        if !self.open || self.machine.is_some() || self.pull.asked == Some(want) {
            return;
        }
        self.pull.asked = Some(want);
        self.client.send(Command::Folder(FolderCommand::PrDetail {
            cwd: cwd.clone(),
            number: pr.number,
        }));
    }

    pub(super) fn pr_defaults(
        &mut self,
        result: &Result<PrDefaults, String>,
        cx: &mut Context<Self>,
    ) {
        self.pull.busy = None;
        match result {
            Ok(d) if d.on_default => {
                self.pull.note = Some(Err(format!(
                    "{} is the default branch. Switch to another branch first.",
                    d.head
                )));
            }
            Ok(d) => {
                self.pull.base = d.base.clone();
                self.pull
                    .title
                    .update(cx, |i, cx| i.set_text(d.title.clone(), cx));
                self.pull
                    .body
                    .update(cx, |i, cx| i.set_text(d.body.clone(), cx));
                self.pull.defaults = Some(d.clone());
                self.pull.mode = Mode::Form;
            }
            Err(e) => self.pull.note = Some(Err(e.clone())),
        }
    }

    pub(super) fn pr_detail(&mut self, number: u64, detail: &PrDetail) {
        if self.pull.pr.as_ref().is_some_and(|p| p.number == number) {
            self.pull.detail = Some((number, detail.clone()));
        }
    }

    pub(super) fn pr_done(&mut self, result: &Result<String, String>, cx: &mut Context<Self>) {
        self.pull.busy = None;
        if result.is_ok() {
            self.pull.mode = Mode::Idle;
            self.pull.asked = None;
            self.pull.title.update(cx, |i, cx| i.set_text("", cx));
            self.pull.body.update(cx, |i, cx| i.set_text("", cx));
        }
        self.pull.note = Some(result.clone());
    }

    fn start_form(&mut self, cx: &mut Context<Self>) {
        let Some(cwd) = self.folder.clone() else {
            return;
        };
        if self.pull.busy.is_some() {
            return;
        }
        self.pull.busy = Some("Reading the branch");
        self.pull.note = None;
        self.client
            .send(Command::Folder(FolderCommand::PrDefaults { cwd }));
        cx.notify();
    }

    fn create_pr(&mut self, cx: &mut Context<Self>) {
        let Some(cwd) = self.folder.clone() else {
            return;
        };
        let title = self.pull.title.read(cx).text().trim().to_string();
        if title.is_empty() || self.pull.busy.is_some() || self.pull.mode != Mode::Form {
            return;
        }
        self.pull.busy = Some("Opening the pull request");
        self.pull.note = None;
        self.client.send(Command::Folder(FolderCommand::CreatePr {
            cwd,
            title,
            body: self.pull.body.read(cx).text().trim().to_string(),
            base: self.pull.base.clone(),
            draft: self.pull.draft,
        }));
        cx.notify();
    }

    fn act_on_pr(&mut self, action: PrAction, doing: &'static str, cx: &mut Context<Self>) {
        let (Some(cwd), Some(pr)) = (self.folder.clone(), &self.pull.pr) else {
            return;
        };
        if self.pull.busy.is_some() {
            return;
        }
        self.pull.busy = Some(doing);
        self.pull.note = None;
        self.client.send(Command::Folder(FolderCommand::Pr {
            cwd,
            number: pr.number,
            action,
        }));
        cx.notify();
    }

    fn link_pr(&mut self, cx: &mut Context<Self>) {
        let typed = self.pull.link.read(cx).text().to_string();
        match number_in(&typed) {
            Some(n) => {
                self.pull.mode = Mode::Idle;
                self.pull.note = None;
                self.pull.link.update(cx, |i, cx| i.set_text("", cx));
                cx.emit(DockEvent::LinkPr(Some(n)));
            }
            None => {
                self.pull.note = Some(Err(
                    "Type the pull request's number, or paste its address.".into()
                ));
            }
        }
        cx.notify();
    }

    fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.pull.mode = mode;
        self.pull.note = None;
        cx.notify();
    }

    fn methods(&self) -> Vec<MergeMethod> {
        self.pull
            .detail
            .as_ref()
            .map(|(_, d)| d.methods.clone())
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| vec![MergeMethod::Squash, MergeMethod::Merge, MergeMethod::Rebase])
    }

    fn note_line(&self) -> Option<AnyElement> {
        let line = match (&self.pull.busy, &self.pull.note) {
            (Some(doing), _) => div().child(*doing),
            (None, Some(Ok(line))) => div().child(line.clone()),
            (None, Some(Err(e))) => div().text_color(colors::error()).child(e.clone()),
            (None, None) => return None,
        };
        Some(
            line.text_size(px(11.))
                .line_height(px(16.))
                .text_color(colors::text3())
                .into_any_element(),
        )
    }

    fn pr_head(&self, pr: &PullRequest, cx: &mut Context<Self>) -> AnyElement {
        let (glyph, state, tint) = state_look(pr.state);
        let url = pr.url.clone();
        let mut says = vec![state.to_string()];
        if let Some(r) = review_words(pr.review) {
            says.push(r.to_string());
        }
        if !pr.base.is_empty() {
            says.push(format!("into {}", pr.base));
        }
        div()
            .id("pr-head")
            .flex()
            .items_center()
            .gap(px(7.))
            .cursor_pointer()
            .child(icon(glyph, 13., tint))
            .child(
                div()
                    .flex_none()
                    .font_family(MONO)
                    .text_size(px(11.5))
                    .text_color(tint)
                    .child(format!("#{}", pr.number)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors::text1())
                            .child(pr.title.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.))
                            .text_color(if pr.review == Review::ChangesRequested {
                                colors::error()
                            } else {
                                colors::text3()
                            })
                            .child(says.join(", ")),
                    ),
            )
            .child(icon("arrow-up-right", 12., colors::text3()))
            .tooltip(widgets::tip("Open on GitHub"))
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.open_url(&url)))
            .into_any_element()
    }

    fn checks_rows(&self, pr: &PullRequest, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !matches!(pr.state, PrState::Open | PrState::Draft) || pr.checks == Checks::None {
            return None;
        }
        let checks: &[Check] = self.pull.detail.as_ref().map_or(&[], |(_, d)| &d.checks);
        let line = if checks.is_empty() {
            match pr.checks {
                Checks::Failing => "Checks failing",
                Checks::Pending => "Checks running",
                _ => "Checks passed",
            }
            .to_string()
        } else {
            checks_line(checks)
        };
        let open = self.pull.checks_open && !checks.is_empty();
        let head = div()
            .id("pr-checks")
            .flex()
            .items_center()
            .gap(px(7.))
            .h(px(22.))
            .text_size(px(11.5))
            .text_color(colors::text2())
            .child(
                div()
                    .flex_none()
                    .size(px(6.))
                    .rounded_full()
                    .bg(check_color(pr.checks)),
            )
            .child(div().flex_1().child(line))
            .when(!checks.is_empty(), |d| {
                d.cursor_pointer()
                    .child(icon(
                        if open {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        },
                        11.,
                        colors::text3(),
                    ))
                    .on_click(cx.listener(|d, _: &ClickEvent, _, cx| {
                        d.pull.checks_open = !d.pull.checks_open;
                        cx.notify();
                    }))
            });
        let rows = checks.iter().enumerate().map(|(i, c)| {
            let url = c.url.clone();
            div()
                .id(("pr-check", i))
                .flex()
                .items_center()
                .gap(px(7.))
                .h(px(22.))
                .pl(px(13.))
                .rounded(px(5.))
                .text_size(px(11.5))
                .text_color(colors::text2())
                .child(
                    div()
                        .flex_none()
                        .size(px(5.))
                        .rounded_full()
                        .bg(check_color(c.state)),
                )
                .child(div().flex_1().min_w_0().truncate().child(c.name.clone()))
                .when(!url.is_empty(), |d| {
                    d.cursor_pointer()
                        .hover(|s| s.bg(colors::ink(0.05)))
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.open_url(&url)))
                })
        });
        Some(
            div()
                .flex()
                .flex_col()
                .child(head)
                .when(open, |d| d.children(rows))
                .into_any_element(),
        )
    }

    fn pr_actions(&self, pr: &PullRequest, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = matches!(pr.state, PrState::Open | PrState::Draft);
        let mut row = div().flex().flex_wrap().items_center().gap(px(6.));
        let mut any = false;
        if pr.state == PrState::Open {
            any = true;
            row = row.child(quiet("pr-merge", "Merge").on_click(cx.listener(
                |d, _: &ClickEvent, _, cx| {
                    if d.pull.method.is_none_or(|m| !d.methods().contains(&m)) {
                        d.pull.method = d.methods().first().copied();
                    }
                    d.set_mode(Mode::Merge, cx);
                },
            )));
        }
        if pr.state == PrState::Draft {
            any = true;
            row = row.child(quiet("pr-ready", "Ready for review").on_click(cx.listener(
                |d, _: &ClickEvent, _, cx| d.act_on_pr(PrAction::Ready, "Marking it ready", cx),
            )));
        }
        if open && pr.checks == Checks::Failing {
            any = true;
            row = row.child(
                quiet("pr-rerun", "Run failed checks again").on_click(cx.listener(
                    |d, _: &ClickEvent, _, cx| {
                        d.act_on_pr(PrAction::RerunFailed, "Starting the failed checks", cx)
                    },
                )),
            );
        }
        if self.pull.linked {
            any = true;
            row = row.child(quiet("pr-unlink", "Unlink").on_click(cx.listener(
                |d, _: &ClickEvent, _, cx| {
                    d.pull.note = None;
                    cx.emit(DockEvent::LinkPr(None));
                },
            )));
        }
        any.then(|| row.into_any_element())
    }

    fn merge_panel(&self, pr: &PullRequest, cx: &mut Context<Self>) -> AnyElement {
        let picked = self.pull.method;
        let delete = self.pull.delete_branch;
        let segments =
            widgets::segments().children(self.methods().into_iter().enumerate().map(|(i, m)| {
                widgets::segment(("pr-method", i), None, m.name(), picked == Some(m), false)
                    .on_click(cx.listener(move |d, _: &ClickEvent, _, cx| {
                        d.pull.method = Some(m);
                        cx.notify();
                    }))
            }));
        let confirm = match picked {
            Some(method) => widgets::primary("pr-merge-go", format!("Merge #{}", pr.number))
                .on_click(cx.listener(move |d, _: &ClickEvent, _, cx| {
                    let delete_branch = d.pull.delete_branch;
                    d.act_on_pr(
                        PrAction::Merge {
                            method,
                            delete_branch,
                        },
                        "Merging",
                        cx,
                    )
                })),
            None => widgets::button("pr-merge-go", "Merge"),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(segments)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(12.))
                    .text_color(colors::text2())
                    .child(
                        widgets::switch("pr-delete-branch", delete).on_click(cx.listener(
                            |d, _: &ClickEvent, _, cx| {
                                d.pull.delete_branch = !d.pull.delete_branch;
                                cx.notify();
                            },
                        )),
                    )
                    .child(format!("Delete {} on GitHub after", pr.branch)),
            )
            .child(
                div().flex().gap(px(6.)).child(confirm).child(
                    widgets::button("pr-merge-cancel", "Cancel").on_click(
                        cx.listener(|d, _: &ClickEvent, _, cx| d.set_mode(Mode::Idle, cx)),
                    ),
                ),
            )
            .into_any_element()
    }

    fn form(&self, cx: &mut Context<Self>) -> AnyElement {
        let can = !self.pull.title.read(cx).text().trim().is_empty() && self.pull.busy.is_none();
        let draft = self.pull.draft;
        let create = if can {
            widgets::primary(
                "pr-create-go",
                if draft {
                    "Open draft"
                } else {
                    "Open pull request"
                },
            )
            .on_click(cx.listener(|d, _: &ClickEvent, _, cx| d.create_pr(cx)))
        } else {
            widgets::button("pr-create-go", "Open pull request").opacity(0.5)
        };
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded(px(10.))
                    .bg(colors::ink(0.04))
                    .text_size(px(12.5))
                    .child(
                        div()
                            .px(px(10.))
                            .py(px(8.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(self.pull.title.clone()),
                    )
                    .child(
                        div()
                            .min_h(px(56.))
                            .max_h(px(180.))
                            .px(px(10.))
                            .pb(px(8.))
                            .child(self.pull.body.clone()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(12.))
                    .text_color(colors::text2())
                    .child("Into")
                    .child(
                        widgets::select("pr-base", self.pull.base.clone())
                            .flex_1()
                            .min_w_0()
                            .on_click(cx.listener(|d, e: &ClickEvent, _, cx| {
                                d.pull.base_menu = Some(e.position());
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(12.))
                    .text_color(colors::text2())
                    .child(widgets::switch("pr-draft", draft).on_click(cx.listener(
                        |d, _: &ClickEvent, _, cx| {
                            d.pull.draft = !d.pull.draft;
                            cx.notify();
                        },
                    )))
                    .child("Draft"),
            )
            .child(
                div().flex().gap(px(6.)).child(create).child(
                    widgets::button("pr-create-cancel", "Cancel").on_click(
                        cx.listener(|d, _: &ClickEvent, _, cx| d.set_mode(Mode::Idle, cx)),
                    ),
                ),
            )
            .into_any_element()
    }

    fn base_menu(&self, window: &gpui::Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let at = self.pull.base_menu?;
        let branches = self.pull.defaults.as_ref()?.branches.clone();
        let head = self.pull.defaults.as_ref()?.head.clone();
        let rows = branches
            .into_iter()
            .filter(|b| *b != head)
            .enumerate()
            .map(|(i, b)| {
                let on = b == self.pull.base;
                widgets::menu_item(("pr-base", i), b.clone(), None, on).on_click(cx.listener(
                    move |d, _: &ClickEvent, _, cx| {
                        d.pull.base = b.clone();
                        d.pull.base_menu = None;
                        cx.notify();
                    },
                ))
            });
        let close = cx.listener(|d, _: &(), _, cx| {
            d.pull.base_menu = None;
            cx.notify();
        });
        Some(widgets::popup(
            at,
            widgets::Open::Down,
            window,
            move |w, cx| close(&(), w, cx),
            div().flex().flex_col().children(rows),
        ))
    }

    fn link_row(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(28.))
                    .flex()
                    .items_center()
                    .px(px(9.))
                    .rounded(px(7.))
                    .bg(colors::ink(0.04))
                    .text_size(px(12.5))
                    .child(self.pull.link.clone()),
            )
            .child(
                quiet("pr-link-go", "Link")
                    .on_click(cx.listener(|d, _: &ClickEvent, _, cx| d.link_pr(cx))),
            )
            .child(
                quiet("pr-link-cancel", "Cancel")
                    .on_click(cx.listener(|d, _: &ClickEvent, _, cx| d.set_mode(Mode::Idle, cx))),
            )
            .into_any_element()
    }

    /// None in a folder with no branch to speak of, and for a thread on another computer.
    pub(super) fn pull_section(
        &mut self,
        branch: &str,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.machine.is_some() || branch.is_empty() || branch == "HEAD" {
            return None;
        }
        let mut body = div().flex().flex_col().gap(px(8.));
        match (self.pull.pr.clone(), self.pull.mode) {
            (Some(pr), mode) => {
                body = body
                    .child(self.pr_head(&pr, cx))
                    .children(self.checks_rows(&pr, cx));
                body = if mode == Mode::Merge && pr.state == PrState::Open {
                    body.child(self.merge_panel(&pr, cx))
                } else {
                    body.children(self.pr_actions(&pr, cx))
                };
            }
            (None, Mode::Form) => body = body.child(self.form(cx)),
            (None, Mode::Link) => body = body.child(self.link_row(cx)),
            (None, _) if !self.pull.known => {
                body = body.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(icon("git-pull-request", 13., colors::text3()))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(colors::text3())
                                .child("Looking for a pull request"),
                        ),
                );
            }
            (None, _) => {
                body = body.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(icon("git-pull-request", 13., colors::text3()))
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(12.))
                                .text_color(colors::text3())
                                .child("No pull request"),
                        )
                        .child(
                            quiet("pr-create", "Create")
                                .on_click(cx.listener(|d, _: &ClickEvent, _, cx| d.start_form(cx))),
                        )
                        .child(quiet("pr-link", "Link").on_click(cx.listener(
                            |d, _: &ClickEvent, window, cx| {
                                d.set_mode(Mode::Link, cx);
                                let focus = d.pull.link.read(cx).focus_handle(cx);
                                window.focus(&focus, cx);
                            },
                        ))),
                );
            }
        }
        Some(
            div()
                .flex_none()
                .mx(px(12.))
                .mb(px(6.))
                .p(px(10.))
                .rounded(px(10.))
                .border_1()
                .border_color(colors::ink(0.07))
                .child(body.children(self.note_line()))
                .children(self.base_menu(window, cx))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_read_from_what_was_typed_or_pasted() {
        assert_eq!(number_in(" 12 "), Some(12));
        assert_eq!(number_in("#12"), Some(12));
        assert_eq!(number_in("https://github.com/a/b/pull/12"), Some(12));
        assert_eq!(number_in("https://github.com/a/b/pull/12/files"), Some(12));
        assert_eq!(
            number_in("https://github.com/a/b/pull/12#discussion"),
            Some(12)
        );
        assert_eq!(number_in("https://github.com/a/b/issues/12"), None);
        assert_eq!(number_in("0"), None);
        assert_eq!(number_in("fix-thing"), None);
    }

    #[test]
    fn checks_add_up_to_the_worst_of_them() {
        let check = |state| Check {
            name: "c".into(),
            state,
            url: String::new(),
        };
        let (pass, fail, run) = (
            check(Checks::Passing),
            check(Checks::Failing),
            check(Checks::Pending),
        );
        assert_eq!(
            checks_line(&[pass.clone(), fail, run.clone()]),
            "1 check failing"
        );
        assert_eq!(
            checks_line(&[pass.clone(), run.clone(), run]),
            "2 checks running"
        );
        assert_eq!(checks_line(&[pass.clone(), pass]), "2 checks passed");
        assert_eq!(checks_line(&[check(Checks::None)]), "No checks");
    }
}
