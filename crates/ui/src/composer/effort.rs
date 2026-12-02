// The picker's right column, after T3 Code's: the picked model's reasoning levels, lowest first,
// with the catalog's default marked and the level in use ticked. A click applies and closes.

use gpui::{AnyElement, ClickEvent, Context, IntoElement, div, prelude::*};

use super::model_menu::{Choice, Host, ROW, Spec, close, hairline, heading, wash};
use super::pickers::effort_label;
use crate::assets::icon;
use crate::colors;
use crate::zoom::px;

pub const WIDTH: f32 = 192.;

fn now(spec: &Spec) -> Option<&str> {
    match spec.effort.as_str() {
        "" => spec.default_effort.as_deref(),
        e => Some(e),
    }
}

fn apply<H: Host>(h: &mut H, level: String, cx: &mut Context<H>) {
    let Some(spec) = h.model_spec() else {
        return;
    };
    if now(&spec) != Some(level.as_str()) {
        h.choose(Choice::Effort(level), cx);
    }
}

pub(super) fn column<H: Host>(spec: &Spec, cx: &mut Context<H>) -> Option<AnyElement> {
    if spec.efforts.is_empty() {
        return None;
    }
    let model = spec
        .models
        .iter()
        .find(|x| x.agent == spec.agent && x.id == crate::models::windowed(&spec.model, false))
        .map_or_else(
            || crate::models::name(None, &spec.model),
            |x| x.label.clone(),
        );
    let head = heading(
        div()
            .text_color(colors::text3())
            .child(div().flex_none().child("Reasoning"))
            .child(div().flex_1())
            .child(div().min_w_0().truncate().text_size(px(12.)).child(model)),
        hairline(),
    );
    let now = now(spec);
    let rows = spec.efforts.iter().enumerate().map(|(i, level)| {
        let on = now == Some(level.as_str());
        let default = spec.default_effort.as_deref() == Some(level.as_str());
        let pick = level.clone();
        div()
            .id(("effort-row", i))
            .flex_none()
            .h(px(ROW))
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(8.))
            .rounded(px(4.))
            .cursor_pointer()
            .hover(|s| s.bg(colors::ink(0.09)))
            .child(effort_label(level))
            .child(div().flex_1())
            .when(default, |d| {
                d.child(
                    div()
                        .text_size(px(12.))
                        .text_color(colors::text3())
                        .child("Default"),
                )
            })
            .when(on, |d| d.child(icon("check", 14., colors::text1())))
            .on_click(cx.listener(move |h: &mut H, _: &ClickEvent, window, cx| {
                close(h, window, cx);
                apply(h, pick.clone(), cx);
            }))
    });
    Some(
        div()
            .w(px(WIDTH))
            .flex_none()
            .flex()
            .flex_col()
            .h_full()
            .border_l_1()
            .border_color(hairline())
            .bg(wash())
            .child(head)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .px(px(8.))
                    .pt(px(10.))
                    .pb(px(6.))
                    .children(rows),
            )
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::super::model_menu::tests::spec;
    use super::*;

    #[test]
    fn the_default_stands_for_the_level_it_comes_to() {
        assert_eq!(now(&spec()), Some("high"));
        let picked = Spec {
            effort: "low".into(),
            ..spec()
        };
        assert_eq!(now(&picked), Some("low"));
        let unknown = Spec {
            default_effort: None,
            ..spec()
        };
        assert_eq!(now(&unknown), None);
    }
}
