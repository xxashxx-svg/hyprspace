// Drawing on an image in the lightbox, after T3 Code's: a pen, an arrow, words and an eraser in
// six colors, with undo. Done burns the marks into a new png that takes the old one's place in
// the prompt box; Cancel and Esc drop them.

use gpui::{
    AnyElement, Bounds, ClickEvent, Context, FontWeight, KeyDownEvent, MouseButton, PathBuilder,
    Pixels, Point, canvas, div, point, prelude::*, relative, size,
};

use super::lightbox::{Drawn, Lightbox};
use super::pan::Pan;
use super::sketch::{self, Mark, Sketch, Tool};
use crate::assets::icon;
use crate::zoom::px;
use crate::{colors, widgets};

const TOOLS: [(Tool, &str, &str); 4] = [
    (Tool::Draw, "pencil", "Draw"),
    (Tool::Arrow, "arrow-up-right", "Arrow"),
    (Tool::Text, "type", "Text"),
    (Tool::Erase, "eraser", "Erase"),
];

impl Lightbox {
    pub(super) fn start_drawing(&mut self, cx: &mut Context<Self>) {
        if let Some(size) = self.size {
            self.pan = Pan::new();
            self.sketch = Some(Sketch::new(size));
            self.failed = None;
            cx.notify();
        }
    }

    fn stop_drawing(&mut self, cx: &mut Context<Self>) {
        self.sketch = None;
        self.failed = None;
        cx.notify();
    }

    fn on_image(&self, at: Point<Pixels>) -> [f32; 2] {
        let (w, h) = self.sketch.as_ref().map_or((1., 1.), |s| s.size);
        let f = self.frame;
        [
            f32::from(at.x - f.origin.x) / f32::from(f.size.width) * w,
            f32::from(at.y - f.origin.y) / f32::from(f.size.height) * h,
        ]
    }

    pub(super) fn press(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let at = self.on_image(at);
        if let Some(s) = self.sketch.as_mut() {
            s.down(at);
            cx.notify();
        }
    }

    pub(super) fn drag_pen(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let at = self.on_image(at);
        if self.sketch.as_mut().is_some_and(|s| s.drag(at)) {
            cx.notify();
        }
    }

    pub(super) fn lift_pen(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.sketch.as_mut() {
            s.up();
            cx.notify();
        }
    }

    pub(super) fn settle(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.sketch.as_mut() {
            s.settle();
            cx.notify();
        }
    }

    fn done(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.sketch.as_mut() else {
            return;
        };
        s.settle();
        if s.marks.is_empty() {
            return self.stop_drawing(cx);
        }
        if self.saving {
            return;
        }
        self.saving = true;
        let (from, svg) = (self.path.clone(), s.svg());
        cx.spawn(async move |this, cx| {
            let base = from.clone();
            let burned = cx
                .background_executor()
                .spawn(async move { sketch::burn(&base, &svg) })
                .await;
            let _ = this.update(cx, |l, cx| {
                l.saving = false;
                match burned {
                    Ok(to) => {
                        cx.emit(Drawn {
                            from,
                            to: to.clone(),
                        });
                        l.show(to);
                        l.stop_drawing(cx);
                    }
                    Err(e) => l.failed = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The keyboard while drawing: words being typed take it, then undo, then Esc cancels.
    pub(super) fn draw_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(s) = self.sketch.as_mut() else {
            return;
        };
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        if m.secondary() && key == "z" {
            s.undo();
        } else if s.typing.is_some() {
            match key {
                "backspace" => s.backspace(),
                "enter" | "escape" => s.settle(),
                _ if !m.secondary() && !m.alt => {
                    if let Some(c) = e.keystroke.key_char.as_deref() {
                        s.type_text(c);
                    }
                }
                _ => {}
            }
        } else if key == "escape" {
            return self.stop_drawing(cx);
        } else if key == "enter" {
            return self.done(cx);
        }
        cx.notify();
    }

    pub(super) fn toolbar(&self, top: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let s = self.sketch.as_ref()?;
        let rule = || div().w(px(1.)).h(px(18.)).mx(px(4.)).bg(colors::ink(0.1));
        let tools = TOOLS.iter().map(|&(tool, name, tip)| {
            let id = ("draw-tool", tool as usize);
            if s.tool == tool {
                widgets::icon_frame(id, widgets::LARGE)
                    .bg(colors::ink(0.1))
                    .child(icon(name, 14., colors::text1()))
            } else {
                widgets::icon_button(id, name, widgets::LARGE)
            }
            .tooltip(widgets::tip(tip))
            .on_click(cx.listener(move |l, _: &ClickEvent, _, cx| {
                if let Some(s) = l.sketch.as_mut() {
                    s.settle();
                    s.tool = tool;
                }
                cx.notify();
            }))
        });
        let pens = (0..hyprspace_theme::MARKS.len()).map(|pen| {
            div()
                .id(("draw-pen", pen))
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_2()
                .border_color(if s.pen == pen {
                    colors::text2()
                } else {
                    colors::ink(0.)
                })
                .cursor_pointer()
                .child(
                    div()
                        .size(px(14.))
                        .rounded_full()
                        .border_1()
                        .border_color(colors::ink(0.2))
                        .bg(colors::hsla(sketch::color(pen))),
                )
                .on_click(cx.listener(move |l, _: &ClickEvent, _, cx| {
                    if let Some(s) = l.sketch.as_mut() {
                        s.pen = pen;
                        if let Some(Mark::Words { pen: p, .. }) =
                            s.typing.and_then(|i| s.marks.get_mut(i))
                        {
                            *p = pen;
                        }
                    }
                    cx.notify();
                }))
        });
        let undo = widgets::icon_button("draw-undo", "undo-2", widgets::LARGE)
            .tooltip(widgets::tip("Undo"))
            .when(!s.can_undo(), |d| d.opacity(0.4))
            .on_click(cx.listener(|l, _: &ClickEvent, _, cx| {
                if let Some(s) = l.sketch.as_mut() {
                    s.undo();
                }
                cx.notify();
            }));
        let bar = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .h(px(40.))
            .px(px(6.))
            .rounded(px(12.))
            .bg(colors::surface2())
            .border_1()
            .border_color(colors::border2())
            .shadow(colors::shadow())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(tools)
            .child(rule())
            .children(pens)
            .child(rule())
            .child(undo)
            .child(rule())
            .child(
                widgets::button("draw-cancel", "Cancel")
                    .h(px(28.))
                    .on_click(cx.listener(|l, _: &ClickEvent, _, cx| l.stop_drawing(cx))),
            )
            .child(
                widgets::primary("draw-done", if self.saving { "Saving" } else { "Done" })
                    .h(px(28.))
                    .ml(px(4.))
                    .on_click(cx.listener(|l, _: &ClickEvent, _, cx| l.done(cx))),
            );
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px((top - 52.).max(12.)))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.))
                .child(bar)
                .children(self.failed.as_ref().map(|e| {
                    div()
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(6.))
                        .bg(colors::surface2())
                        .text_size(px(12.))
                        .text_color(colors::error())
                        .child(format!("Couldn't save the drawing. {e}"))
                }))
                .into_any_element(),
        )
    }

    /// The button under an image that may be drawn on.
    pub(super) fn draw_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        (self.editable && self.size.is_some()).then(|| {
            widgets::button_frame("draw-start")
                .h(px(24.))
                .px(px(8.))
                .text_size(px(12.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(icon("pencil", 12., colors::text2()))
                .child("Draw on image")
                .on_click(cx.listener(|l, _: &ClickEvent, _, cx| l.start_drawing(cx)))
                .into_any_element()
        })
    }

    /// What is drawn so far, over the image: lines and arrows painted, words as text.
    pub(super) fn marks(&self) -> Option<AnyElement> {
        let s = self.sketch.as_ref()?;
        let scale = f32::from(self.frame.size.width) / s.size.0;
        let (marks, width, ts, iw) = (s.marks.clone(), s.width(), s.text_size(), s.size.0);
        let lines = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let s = f32::from(bounds.size.width) / iw;
                let at = |p: [f32; 2]| {
                    point(
                        bounds.origin.x + gpui::px(p[0] * s),
                        bounds.origin.y + gpui::px(p[1] * s),
                    )
                };
                let w = width * s;
                for mark in &marks {
                    let (pen, runs) = match mark {
                        Mark::Line { pen, points } => (*pen, vec![points.clone()]),
                        Mark::Arrow { pen, from, to } => {
                            let [a, b] = sketch::head(*from, *to, width);
                            (*pen, vec![vec![*from, *to], vec![a, *to, b]])
                        }
                        Mark::Words { .. } => continue,
                    };
                    let color = colors::hsla(sketch::color(pen));
                    for run in runs {
                        if let [first, rest @ ..] = &run[..]
                            && !rest.is_empty()
                        {
                            let mut path = PathBuilder::stroke(gpui::px(w));
                            path.move_to(at(*first));
                            for p in rest {
                                path.line_to(at(*p));
                            }
                            if let Ok(path) = path.build() {
                                window.paint_path(path, color);
                            }
                        }
                        // the stroke has square ends and corners, so each point gets a dot
                        for p in &run {
                            let dot = Bounds::centered_at(at(*p), size(gpui::px(w), gpui::px(w)));
                            window
                                .paint_quad(gpui::fill(dot, color).corner_radii(gpui::px(w / 2.)));
                        }
                    }
                }
            },
        )
        .absolute()
        .inset_0();
        let words = s.marks.iter().enumerate().filter_map(|(ix, m)| {
            let Mark::Words { pen, at, text } = m else {
                return None;
            };
            let typing = s.typing == Some(ix);
            let size = ts * scale;
            Some(
                div()
                    .absolute()
                    .left(gpui::px(at[0] * scale))
                    .top(gpui::px(at[1] * scale))
                    .flex()
                    .items_center()
                    .whitespace_nowrap()
                    .font_family(hyprspace_theme::SANS)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(gpui::px(size))
                    .line_height(relative(1.3))
                    .text_color(colors::hsla(sketch::color(*pen)))
                    .child(text.clone())
                    .when(typing, |d| {
                        d.child(
                            div()
                                .w(gpui::px(2.))
                                .h(gpui::px(size * 1.1))
                                .bg(colors::hsla(sketch::color(*pen))),
                        )
                    }),
            )
        });
        Some(
            div()
                .absolute()
                .inset_0()
                .child(lines)
                .children(words)
                .into_any_element(),
        )
    }

    pub(super) fn drawing(&self) -> bool {
        self.sketch.is_some()
    }

    pub(super) fn tool(&self) -> Option<Tool> {
        self.sketch.as_ref().map(|s| s.tool)
    }

    pub(super) fn frame_at(&mut self, left: f32, top: f32, w: f32, h: f32) {
        let z = crate::zoom::zoom();
        self.frame = Bounds::new(
            point(gpui::px(left * z), gpui::px(top * z)),
            size(gpui::px(w * z), gpui::px(h * z)),
        );
    }
}
