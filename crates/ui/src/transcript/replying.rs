// A reply picked to answer: a strip over the reply box until the next message, which opens
// with the start of that reply quoted so the agent knows which one is meant.

use gpui::{AnyElement, ClickEvent, Context, Focusable, MouseButton, Window, div, prelude::*};

use super::TranscriptView;
use super::cites::quoted;
use super::render::plain;
use crate::assets::icon;
use crate::zoom::px;
use crate::{colors, widgets};

const EXCERPT: usize = 200;

impl TranscriptView {
    pub(super) fn reply_to(&mut self, source: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.replying = Some(excerpt(source));
        window.focus(&self.input.focus_handle(cx), cx);
        self.keep_draft(cx);
        cx.notify();
    }

    pub(super) fn with_reply(&mut self, text: String) -> String {
        match self.replying.take() {
            Some(said) => format!("{}\n\n{text}", quoted(&said)),
            None => text,
        }
    }
}

fn excerpt(source: &str) -> String {
    let flat = plain(source);
    match flat.char_indices().nth(EXCERPT) {
        None => flat,
        Some((at, _)) => {
            let cut = flat[..at].rfind(' ').filter(|&i| i > at / 2).unwrap_or(at);
            format!("{}…", flat[..cut].trim_end())
        }
    }
}

pub(super) fn chip(v: &TranscriptView, cx: &mut Context<TranscriptView>) -> Option<AnyElement> {
    let said = v.replying.as_ref()?;
    Some(
        div()
            .mx(px(12.))
            .mb(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(12.))
            .py(px(7.))
            .rounded(px(10.))
            .bg(colors::ink(0.035))
            .text_size(px(12.5))
            .child(icon("reply", 13., colors::text3()))
            .child(
                div()
                    .flex_none()
                    .text_color(colors::text2())
                    .child("Replying to"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(colors::text3())
                    .child(said.clone()),
            )
            .child(
                widgets::icon_button("reply-drop", "x", widgets::SMALL)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .tooltip(widgets::tip("Stop replying"))
                    .on_click(cx.listener(|v, _: &ClickEvent, _, cx| {
                        v.replying = None;
                        v.keep_draft(cx);
                        cx.notify();
                    })),
            )
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_reply_is_cut_at_a_word() {
        let long = "word ".repeat(60);
        let cut = excerpt(&long);
        assert!(cut.ends_with("word…"));
        assert!(cut.chars().count() <= EXCERPT + 1);
        assert_eq!(excerpt("**Short** answer."), "Short answer.");
    }
}
