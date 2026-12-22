use gpui::{Context, Div, Entity, Focusable, FontWeight, Subscription, Window, div, prelude::*};
use hyprspace_proto::wire::SecretReply;

use hyprspace_proto::Agent;
use hyprspace_theme::MONO;

use super::TranscriptView;
use crate::assets::{icon, mark};
use crate::input::{InputEvent, TextInput};
use crate::zoom::px;
use crate::{colors, widgets};

pub(super) struct Card {
    label: String,
    reason: String,
    pub(super) input: Entity<TextInput>,
    reply: SecretReply,
    _subscriptions: [Subscription; 4],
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
        let focus = cx.on_focus(&input.focus_handle(cx), window, |_, _, cx| cx.notify());
        let blur = cx.on_blur(&input.focus_handle(cx), window, |v, _, cx| {
            v.hide_secret(cx);
            cx.notify();
        });
        let activation = cx.observe_window_activation(window, |v, window, cx| {
            if !window.is_window_active() {
                v.hide_secret(cx);
            }
        });
        self.secret = Some(Card {
            label,
            reason,
            input,
            reply,
            _subscriptions: [subscription, focus, blur, activation],
        });
        self.settle(cx);
        cx.notify();
    }

    fn hide_secret(&self, cx: &mut Context<Self>) {
        if let Some(card) = &self.secret
            && card.input.read(cx).secret_visible()
        {
            card.input
                .update(cx, |input, cx| input.show_secret(false, cx));
            cx.notify();
        }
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
    pub(super) fn render(
        &self,
        agent: Agent,
        window: &Window,
        cx: &mut Context<TranscriptView>,
    ) -> Div {
        let heading = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.label.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(5.))
                    .text_size(px(12.))
                    .text_color(colors::text2())
                    .child(mark(agent, 14., colors::text2()))
                    .child(agent.name()),
            );
        let focused = self.input.focus_handle(cx).is_focused(window);
        let empty = self.input.read(cx).text().is_empty();
        let visible = self.input.read(cx).secret_visible();
        let (eye, tip) = if visible {
            ("eye-off", "Hide secret")
        } else {
            ("eye", "Show secret")
        };
        let toggle = widgets::icon_button("secret-visibility", eye, widgets::LARGE)
            .tooltip(widgets::tip(tip))
            .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                window.prevent_default()
            })
            .on_click(cx.listener(|v, _, window, cx| {
                if let Some(card) = &v.secret {
                    window.focus(&card.input.focus_handle(cx), cx);
                    card.input.update(cx, |input, cx| {
                        input.show_secret(!input.secret_visible(), cx)
                    });
                    cx.notify();
                }
            }));
        let field = div()
            .flex()
            .items_center()
            .gap(px(9.))
            .rounded(px(9.))
            .border_1()
            .border_color(colors::ink(if focused { 0.32 } else { 0.12 }))
            .bg(colors::bg())
            .pl(px(11.))
            .pr(px(5.))
            .py(px(5.))
            .child(icon("file-lock", 16., colors::text2()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(!empty, |d| d.font_family(MONO))
                    .child(self.input.clone()),
            )
            .child(toggle);
        let detail = "HyprSpace keeps your entry out of chat. The agent can read and share the temporary file. HyprSpace deletes it when the run ends.";
        let actions = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                widgets::icon_button("stop-secret", "square", widgets::LARGE)
                    .tooltip(widgets::tip("Stop run"))
                    .on_click(cx.listener(|v, _, _, cx| v.stop(cx))),
            )
            .child(div().flex_1())
            .child(
                widgets::button("decline-secret", "Decline")
                    .tooltip(widgets::tip("Decline (Esc)"))
                    .on_click(cx.listener(|v, _, window, cx| v.answer_secret(false, window, cx))),
            )
            .child(
                widgets::primary("save-secret", "Save for this run")
                    .h(px(28.))
                    .px(px(12.))
                    .rounded(px(8.))
                    .text_size(px(12.5))
                    .when(empty, |b| b.opacity(0.45).cursor_default())
                    .when(!empty, |b| {
                        b.tooltip(widgets::tip("Save for this run (Enter)"))
                            .on_click(
                                cx.listener(|v, _, window, cx| v.answer_secret(true, window, cx)),
                            )
                    }),
            );
        widgets::composer_box()
            .p(px(14.))
            .gap(px(11.))
            .text_size(px(13.))
            .text_color(colors::text1())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(heading)
                    .child(div().text_color(colors::text2()).child(self.reason.clone())),
            )
            .child(field)
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(colors::text2())
                    .child(detail),
            )
            .child(actions)
    }
}
