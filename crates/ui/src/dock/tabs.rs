use gpui::{AnyElement, ClickEvent, Context, FontWeight, IntoElement, Window, div, prelude::*};
use hyprspace_proto::state::DockTab;

use super::{Dock, DockEvent};
use crate::assets::icon;
use crate::colors;
use crate::widgets::{self, LARGE, icon_button, tip, tip_text};
use crate::zoom::px;

pub(super) fn label(tab: DockTab) -> (&'static str, &'static str) {
    match tab {
        DockTab::Files => ("folder-tree", "Files"),
        DockTab::Git => ("file-diff", "Changes"),
        DockTab::Automations => ("clock", "Automations"),
        DockTab::Issues => ("circle-dot", "Issues"),
        DockTab::Search => ("search", "Search"),
    }
}

fn look(id: impl Into<gpui::ElementId>, on: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .h(px(28.))
        .pl(px(8.))
        .rounded(px(8.))
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .when(on, |d| d.bg(colors::ink(0.08)).text_color(colors::text1()))
        .when(!on, |d| {
            d.text_color(colors::text2())
                .hover(|s| s.bg(colors::ink(0.05)).text_color(colors::text1()))
        })
}

impl Dock {
    fn tab(&self, tab: DockTab, on: bool, cx: &mut Context<Self>) -> AnyElement {
        let (glyph, name) = label(tab);
        let group = format!("dock-tab-{name}");
        let changed = self.git.changes();
        let count = (tab == DockTab::Git && changed > 0).then(|| {
            div()
                .font_family(hyprspace_theme::MONO)
                .text_size(px(11.))
                .text_color(colors::text3())
                .group_hover(group.clone(), |d| d.invisible())
                .child(changed.to_string())
        });
        let close = div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .invisible()
            .group_hover(group.clone(), |d| d.visible())
            .hover(|s| s.bg(colors::ink(0.08)))
            .child(icon("x", 12., colors::text2()));
        look(("dock-tab", tab as usize), on)
            .group(group)
            .pr(px(4.))
            .child(icon(
                glyph,
                14.,
                if on { colors::text1() } else { colors::text3() },
            ))
            .child(name)
            .child(
                div()
                    .id(("dock-tab-close", tab as usize))
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .min_w(px(20.))
                    .h(px(20.))
                    .children(count)
                    .child(close)
                    .on_click(cx.listener(move |d, _: &ClickEvent, window, cx| {
                        cx.stop_propagation();
                        d.close_tab(tab, window, cx)
                    })),
            )
            .on_click(cx.listener(move |d, _: &ClickEvent, _, cx| d.set_tab(Some(tab), cx)))
            .into_any_element()
    }

    pub(super) fn tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let picked = self.shown_side().map(|s| s.id);
        let front = self.front();
        let tabs: Vec<AnyElement> = self
            .tabs
            .iter()
            .map(|&t| self.tab(t, picked.is_none() && front == Some(t), cx))
            .collect();
        let sides = self.sides.iter().map(|s| {
            let (id, on) = (s.id, picked == Some(s.id));
            let ink = if on { colors::text1() } else { colors::text3() };
            look(("dock-side", id), on)
                .pr(px(8.))
                .tooltip(tip_text(s.title.clone()))
                .min_w(px(48.))
                .max_w(px(160.))
                .child(icon("message-square", 14., ink))
                .child(div().min_w_0().truncate().child(s.title.clone()))
                .on_click(cx.listener(move |d, _: &ClickEvent, _, cx| {
                    d.side = Some(id);
                    cx.emit(DockEvent::Side(Some(id)));
                    cx.notify();
                }))
        });
        let home = (picked.is_some() || front.is_some()).then(|| {
            icon_button("dock-home", "plus", LARGE)
                .tooltip(tip("Open"))
                .on_click(cx.listener(|d, _: &ClickEvent, window, cx| d.go_home(window, cx)))
        });
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(2.))
            .h(px(40.))
            .px(px(6.))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(2.))
                    .overflow_hidden()
                    .children(tabs)
                    .children(sides)
                    .children(home),
            )
            .children(picked.map(|id| {
                let idle = self.idle;
                icon_button(("side-back", id), "corner-down-left", LARGE)
                    .tooltip(tip(if idle {
                        "Bring back: adds this side chat to the thread's next message"
                    } else {
                        "Bring back works once the thread is idle"
                    }))
                    .when(!idle, |d| d.opacity(0.4).cursor_default())
                    .when(idle, |d| {
                        d.on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            cx.emit(DockEvent::BringBack(id))
                        }))
                    })
            }))
            .children(picked.map(|id| {
                icon_button(("side-delete", id), "trash-2", LARGE)
                    .tooltip(tip("Delete side chat"))
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(DockEvent::DeleteSide(id))
                    }))
            }))
            .child(
                widgets::icon_button("dock-x", "x", LARGE)
                    .tooltip(tip("Hide"))
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(DockEvent::Hide))),
            )
            .into_any_element()
    }

    pub(super) fn go_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_tab(None, cx);
        window.focus(&self.focus, cx);
    }
}
