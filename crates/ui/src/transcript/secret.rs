use gpui::{Context, Div, Entity, Focusable, Subscription, Window, div, prelude::*};
use hyprspace_proto::wire::SecretReply;

use super::TranscriptView;
use crate::input::{InputEvent, TextInput};
use crate::zoom::px;
use crate::{colors, widgets};

pub(super) struct Card {
    label: String,
    reason: String,
    pub(super) input: Entity<TextInput>,
    reply: SecretReply,
    _subscription: Subscription,
}

impl TranscriptView {
    pub(crate) fn request_secret(
        &mut self,
        label: String,
        reason: String,
        reply: SecretReply,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.model.running() {
            return;
        }
        if self.secret.is_some() {
            let _ = reply.0.send(None);
            return;
        }
        let input = cx.new(TextInput::secret);
        let subscription = cx.subscribe_in(&input, window, |v, _, event, window, cx| match event {
            InputEvent::Submit => v.answer_secret(true, window, cx),
            InputEvent::Cancel => v.answer_secret(false, window, cx),
            InputEvent::Changed => cx.notify(),
            _ => {}
        });
        if self.input.focus_handle(cx).is_focused(window) {
            // Don't redirect an in-progress message into the credential field.
            if !self.input.read(cx).text().is_empty()
                || self.typed_at.is_some_and(|t| t.elapsed() < super::TYPING)
            {
                window.blur(cx);
            } else {
                window.focus(&input.focus_handle(cx), cx);
            }
        }
        self.secret = Some(Card {
            label,
            reason,
            input,
            reply,
            _subscription: subscription,
        });
        self.settle(cx);
        cx.notify();
    }

    fn answer_secret(&mut self, save: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(card) = self.secret.as_ref() else {
            return;
        };
        if save {
            let value = card.input.read(cx).text();
            if value.is_empty() {
                return;
            }
            let _ = card.reply.0.send(Some(value.to_owned()));
        }
        self.secret = None;
        window.focus(&self.input.focus_handle(cx), cx);
        self.settle(cx);
        cx.notify();
    }
}

impl Card {
    pub(super) fn render(&self, cx: &mut Context<TranscriptView>) -> Div {
        let empty = self.input.read(cx).text().is_empty();
        let field = div()
            .rounded(px(8.))
            .bg(colors::ink(0.06))
            .px(px(10.))
            .py(px(7.))
            .child(self.input.clone());
        let actions = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(widgets::stop("stop-secret").on_click(cx.listener(|v, _, _, cx| v.stop(cx))))
            .child(div().flex_1())
            .child(
                widgets::button("decline-secret", "Decline")
                    .on_click(cx.listener(|v, _, window, cx| v.answer_secret(false, window, cx))),
            )
            .child(
                widgets::primary("save-secret", "Save for this run")
                    .when(empty, |b| b.opacity(0.45))
                    .on_click(cx.listener(|v, _, window, cx| v.answer_secret(true, window, cx))),
            );
        let warning = "Enter a single line. The agent can read and share this file. HyprSpace keeps your entry out of chat and deletes the file when this run ends.";
        widgets::composer_box()
            .p(px(14.))
            .gap(px(9.))
            .text_size(px(13.))
            .text_color(colors::text1())
            .child(
                div()
                    .text_color(colors::text2())
                    .child("Asked for a secret"),
            )
            .child(self.label.clone())
            .child(div().text_color(colors::text2()).child(self.reason.clone()))
            .child(field)
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(colors::text2())
                    .child(warning),
            )
            .child(actions)
    }
}
