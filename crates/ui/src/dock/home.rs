use gpui::{
    AnyElement, ClickEvent, Context, FontWeight, IntoElement, KeyDownEvent, MouseButton, Window,
    div, prelude::*,
};
use hyprspace_proto::state::DockTab;

use super::tabs::label;
use super::{Dock, DockEvent};
use crate::assets::icon;
use crate::colors;
use crate::sidebar::{Look, tag};
use crate::zoom::px;

#[derive(Clone, Default, PartialEq)]
pub struct Home {
    pub computer: Option<String>,
    pub project: Option<(String, Look)>,
    pub side: bool,
}

enum Choice {
    Tab(DockTab),
    Side,
}

fn row(
    id: impl Into<gpui::ElementId>,
    lead: AnyElement,
    words: String,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(12.))
        .h(px(30.))
        .px(px(8.))
        .rounded(px(8.))
        .text_size(px(13.))
        .text_color(colors::text1())
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(18.))
                .child(lead),
        )
        .child(div().flex_1().min_w_0().truncate().child(words))
}

fn heading(words: &'static str) -> AnyElement {
    div()
        .flex()
        .items_center()
        .h(px(28.))
        .px(px(8.))
        .text_size(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors::text3())
        .child(words)
        .into_any_element()
}

fn cap(key: char) -> AnyElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(20.))
        .min_w(px(20.))
        .px(px(4.))
        .rounded(px(4.))
        .bg(colors::ink(0.07))
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors::text3())
        .child(key.to_string())
        .into_any_element()
}

impl Dock {
    fn choices(&self) -> Vec<(char, Choice)> {
        let mut out = vec![
            ('F', Choice::Tab(DockTab::Files)),
            ('C', Choice::Tab(DockTab::Git)),
            ('/', Choice::Tab(DockTab::Search)),
        ];
        if self.on_thread {
            out.push(('A', Choice::Tab(DockTab::Automations)));
        }
        if self.machine.is_none() {
            out.push(('I', Choice::Tab(DockTab::Issues)));
        }
        if self.home.side {
            out.push(('S', Choice::Side));
        }
        out
    }

    fn choose(&mut self, c: &Choice, window: &mut Window, cx: &mut Context<Self>) {
        match c {
            Choice::Tab(t) => {
                self.set_tab(Some(*t), cx);
                if *t == DockTab::Search {
                    self.focus_search(window, cx);
                }
            }
            Choice::Side => cx.emit(DockEvent::SideChat),
        }
    }

    pub(super) fn home(&self, cx: &mut Context<Self>) -> AnyElement {
        let glyph = |name: &str| icon(name, 16., colors::text2()).into_any_element();
        let computer = self
            .home
            .computer
            .clone()
            .unwrap_or_else(|| "This computer".into());
        let branch = self
            .git
            .status
            .as_ref()
            .map(|s| s.branch.branch.clone())
            .filter(|b| !b.is_empty() && b != "HEAD");
        let place = div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(row("home-computer", glyph("monitor"), computer))
            .children(
                self.home
                    .project
                    .clone()
                    .map(|(name, look)| row("home-project", tag(&name, look, false), name)),
            )
            .children(branch.map(|b| row("home-branch", glyph("git-branch"), b)));
        let open = self.choices().into_iter().map(|(key, c)| {
            let (lead, words) = match &c {
                Choice::Tab(t) => label(*t),
                Choice::Side => ("message-square", "Side chat"),
            };
            row(("home-open", key as usize), glyph(lead), words.into())
                .cursor_pointer()
                .hover(|s| s.bg(colors::ink(0.05)))
                .child(cap(key))
                .on_click(
                    cx.listener(move |d, _: &ClickEvent, window, cx| d.choose(&c, window, cx)),
                )
        });
        div()
            .id("dock-home")
            .track_focus(&self.focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|d, _, window, cx| window.focus(&d.focus, cx)),
            )
            .on_key_down(cx.listener(|d, e: &KeyDownEvent, window, cx| {
                if e.keystroke.modifiers.modified() {
                    return;
                }
                let key = e.keystroke.key.to_ascii_uppercase();
                if let Some((_, c)) = d.choices().into_iter().find(|(k, _)| key == k.to_string()) {
                    cx.stop_propagation();
                    d.choose(&c, window, cx);
                }
            }))
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(24.))
                    .w_full()
                    .max_w(px(480.))
                    .mx_auto()
                    .px(px(16.))
                    .py(px(24.))
                    .child(place)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(heading("Open"))
                            .children(open),
                    ),
            )
            .into_any_element()
    }
}
