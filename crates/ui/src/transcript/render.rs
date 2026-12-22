// Draws a transcript after zeron's: one centered column, the user's prompts as bubbles on the
// right, replies as markdown, thinking and each run of tool calls folded into one muted line
// until clicked, approval prompts with their buttons, and the pill-shaped box to reply or steer.

use chrono::TimeZone;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt, AnyElement, ClickEvent, Context, Div, ElementId, ExternalPaths,
    Focusable, FontWeight, HighlightStyle, InteractiveText, IntoElement, MouseButton,
    ScrollWheelEvent, SharedString, StyledText, Transformation, Window, div, list, percentage,
    prelude::*, relative,
};
use hyprspace_proto::{Answer, RunStatus, TaskKind, Tool};

use super::model::{self, Item};
use super::rows::{self, Row};
use super::{TranscriptEvent, TranscriptView, tool};
use crate::assets::icon;
use crate::composer::bar;
use crate::composer::model_menu::{self, Host as _, ModelMenu};
use crate::pace::Looping;
use crate::slide::{self, Glide, ease_out};
use crate::zoom::px;
use crate::{attach, colors, markdown, spinner, widgets};

/// The transcript and the composer share one column, so their edges line up. Text runs 768px
/// wide, as T3 Code's chat does.
const COLUMN: f32 = 816.;
const DOCK_FADE: f32 = 28.;
/// How far the last row's own gap reaches into the fade, under the floating composer.
const DOCK_OVERLAP: f32 = 16.;
const GUTTER: f32 = 24.;
const ENTER: Duration = Duration::from_millis(280);
const UNFOLD: Duration = Duration::from_millis(200);
const WORKING_IN: Duration = Duration::from_millis(240);
const REVEAL: Duration = Duration::from_millis(420);

pub fn view(
    v: &mut TranscriptView,
    window: &mut Window,
    cx: &mut Context<TranscriptView>,
) -> AnyElement {
    if std::mem::take(&mut v.want_menu)
        && let Some(spec) = v.model_spec()
    {
        v.menu = Some(ModelMenu::open(&spec, window, cx));
    }
    if v._focus.is_empty() {
        let input = v.input.focus_handle(cx);
        v._focus = vec![
            cx.on_focus(&input, window, |_, _, cx| cx.notify()),
            cx.on_blur(&input, window, |_, _, cx| cx.notify()),
        ];
    }
    v.follow.ease(&v.list, window);
    super::autoscroll::step(v, window);
    // a fold opening at the end grows upward this frame; otherwise the list keeps its top, the end
    // drops by a frame's growth, and the follow pulls it back a frame late
    if v.follow.pinned() && slide::flipping(UNFOLD) {
        v.list.scroll_to_end();
    }
    if !v.finding() {
        v.follow.step(&v.list, v.model.running(), window, cx);
    }
    // rows measure taller than estimated once laid out, which only shows after this frame
    cx.on_next_frame(window, |v, window, cx| {
        if v.follow.behind(&v.list) {
            crate::pace::next_for(window, cx.entity_id());
        }
    });
    // a reply still coming in goes through the streaming parser, so its unfinished markup never
    // shows
    let live = v.model.tail().and_then(|t| match &v.model.items[t] {
        Item::Text { source, .. } if v.model.elapsed().is_some() => Some((t, source.len())),
        _ => None,
    });
    if live.is_none() || live != v.partial_at {
        v.partial = live.and_then(|(ix, end)| match v.model.items.get(ix) {
            Some(Item::Text { source, .. }) => {
                let text = &source[..end];
                if v.model.after_command(ix) {
                    return Some((ix, model::reply(text, true)));
                }
                if v.stream.0 != ix {
                    v.stream = (ix, Default::default());
                }
                Some((ix, v.stream.1.parse(text)))
            }
            _ => None,
        });
    }
    v.partial_at = live;
    if slide::animations()
        && let Some((ix, b)) = &v.partial
    {
        v.fade.grow(*ix, b, *ix >= v.seen.max(v.fresh));
    }
    if v.fade.tick() {
        crate::pace::beat(window, cx);
    }
    v.model.parse(v.partial.as_ref().map(|(ix, _)| *ix));
    let now = Instant::now();
    for ix in v.seen.max(v.fresh)..v.model.items.len() {
        v.born.insert(ix, now);
    }
    v.seen = v.model.items.len();
    v.born.retain(|_, at| at.elapsed() < ENTER);
    if !v.born.is_empty() {
        crate::pace::next(window, cx);
    }
    let live = v.model.elapsed().is_some();
    v.working = live.then(|| v.working.unwrap_or(now));
    if v.working.is_some_and(|at| at.elapsed() < WORKING_IN) {
        crate::pace::next(window, cx);
    }
    replan(v);
    // rows drawn for the first time take a slow frame, so the clock starts on the one after it
    if let Some((prompt, _)) = v.turn_flip.filter(|_| v.turn_primed) {
        let key = turn_key(v, prompt);
        cx.on_next_frame(window, move |v, _, cx| {
            if std::mem::take(&mut v.turn_primed) {
                slide::flip(key);
                cx.notify();
            }
        });
    }
    v.read = v.model.items.len();
    let prompts: Vec<usize> = v
        .rows
        .iter()
        .enumerate()
        .filter(|(_, r)| matches!(r, Row::Item { user: true, .. }))
        .map(|(i, _)| i)
        .collect();
    let surface: Arc<str> = format!("t{}", v.id.0).into();
    edge_scroll(v, &surface, window);
    v.aim_find(window);
    let hunt = v.find.as_ref().map(|f| f.hunt(cx));
    markdown::find::set(
        &surface,
        hunt.as_ref().map(|(q, current)| (q.as_str(), *current)),
    );
    let away = v.follow.away(&v.list);
    if !away {
        v.caught = v.model.items.len();
    }
    let jump = away.then(|| jump(below(v), v.dock.get(), cx));
    let ticks = ticks(v, &prompts, window, cx);
    // the first layout of fresh rows draws from the top before the list settles at the bottom
    let last = last_shown(v);
    if let Some((start, settled @ None)) = v.appear.as_mut()
        && start.elapsed() > Duration::from_millis(40)
        && (last || start.elapsed() > Duration::from_secs(1))
    {
        *settled = Some(Instant::now());
    }
    let shown = match v.appear {
        Some((_, None)) => 0.,
        Some((_, Some(at))) => (at.elapsed().as_secs_f32() / REVEAL.as_secs_f32()).min(1.),
        None => 1.,
    };
    if shown < 1. {
        crate::pace::next(window, cx);
    } else {
        v.appear = None;
    }
    let dock = v.dock.get();
    if (dock - v.dock_used).abs() > 0.5 {
        v.dock_used = dock;
        if let Some(last) = v.rows.len().checked_sub(1) {
            v.list.remeasure_items(last..last + 1);
        }
    }
    let rows = list(
        v.list.clone(),
        cx.processor(|v, ix: usize, _, cx| list_row(v, ix, cx)),
    )
    .size_full();
    let cover = (shown < 1.).then(|| {
        div()
            .absolute()
            .inset_0()
            .bg(colors::bg())
            .opacity(1. - shown * shown * (3. - 2. * shown))
            .child(centered(
                column()
                    .pt(px(24. - 10. * ease_out((shown * 2.).min(1.))))
                    .opacity(1. - ease_out((shown * 2.).min(1.)))
                    .child(skeleton()),
            ))
    });
    let bar = v.find_bar(cx);
    let marker = super::autoscroll::marker(v, window);
    div()
        .id("transcript")
        .key_context(super::approval::context(v).as_str())
        .on_action(cx.listener(|v, _: &super::FindInThread, window, cx| v.open_find(window, cx)))
        .on_action(cx.listener(|v, _: &super::Allow, _, cx| v.answer_shown(Answer::Allow, cx)))
        .on_action(
            cx.listener(|v, _: &super::AllowAlways, _, cx| v.answer_shown(Answer::AllowAlways, cx)),
        )
        .on_action(cx.listener(|v, _: &super::Deny, _, cx| v.answer_shown(Answer::Deny, cx)))
        .on_action(cx.listener(|v, p: &super::Pick, window, cx| v.pick_key(p.0, window, cx)))
        .on_action(cx.listener(|v, _: &super::PrevPrompt, _, cx| {
            jump_prompt(v, false);
            cx.notify();
        }))
        .on_action(cx.listener(|v, _: &super::NextPrompt, _, cx| {
            jump_prompt(v, true);
            cx.notify();
        }))
        .on_action(cx.listener(|v, _: &super::SendNow, window, cx| {
            if v.input.focus_handle(cx).is_focused(window) {
                v.submit(true, cx);
            } else {
                cx.propagate();
            }
        }))
        .on_action(cx.listener(|v, _: &super::SendAndNew, window, cx| {
            let empty = v.input.read(cx).text().trim().is_empty()
                && v.images.is_empty()
                && v.cites.is_empty();
            if !v.input.focus_handle(cx).is_focused(window) {
                cx.propagate();
            } else if !empty || v.saving > 0 {
                v.submit(false, cx);
                cx.emit(TranscriptEvent::NewThread);
            }
        }))
        .size_full()
        .relative()
        .flex()
        .flex_col()
        .bg(colors::bg())
        .text_color(colors::text1())
        // a click that ends autoscroll does nothing else
        .capture_any_mouse_down(cx.listener(|v, e: &gpui::MouseDownEvent, _, cx| {
            if e.button != MouseButton::Middle && v.autoscroll.take().is_some() {
                cx.stop_propagation();
                cx.notify();
            }
        }))
        .on_drop(
            cx.listener(|v, paths: &ExternalPaths, window, cx| v.drop_paths(paths, window, cx)),
        )
        .child(
            div()
                .id("transcript-scroll")
                .relative()
                .flex_1()
                .min_h_0()
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(|v, e: &gpui::MouseDownEvent, window, cx| {
                        v.autoscroll = match v.autoscroll.take() {
                            Some(_) => None,
                            None => Some(super::autoscroll::Autoscroll::new(e.position, cx)),
                        };
                        // Esc ends it through the box, so the box takes the keys
                        window.focus(&v.input.focus_handle(cx), cx);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .on_mouse_up(
                    MouseButton::Middle,
                    cx.listener(|v, _: &gpui::MouseUpEvent, _, cx| {
                        if v.autoscroll.as_ref().is_some_and(|a| a.dragged()) {
                            v.autoscroll = None;
                            cx.notify();
                        }
                    }),
                )
                .on_scroll_wheel(cx.listener(|v, e: &ScrollWheelEvent, _, cx| {
                    let d = e.delta.pixel_delta(px(20.));
                    let dy = d.y;
                    // a sideways swipe over a wide table carries a little vertical drift
                    if dy.abs() > d.x.abs() {
                        v.follow.scrolled(dy);
                    }
                    stir_rail(v, dy, cx);
                    cx.notify();
                }))
                .child(wheel(cx))
                // before any text, so selection knows this transcript's elements
                .child(markdown::select::reset(surface.clone()))
                .child(rows)
                .child(crate::scrollbar::bar(
                    format!("{}:transcript", cx.entity_id()),
                    v.list.clone(),
                    {
                        let view = cx.weak_entity();
                        move |up, _, cx| {
                            let _ = view.update(cx, |v, cx| {
                                v.follow.wheel(up);
                                cx.notify();
                            });
                        }
                    },
                ))
                .children(cover)
                .child(markdown::select::tail(surface, {
                    let view = cx.weak_entity();
                    move |text, window, cx| {
                        let _ = view.update(cx, |v, cx| v.cite(&text, window, cx));
                    }
                }))
                .children(ticks)
                .children(bar)
                .children(marker),
        )
        .child(floating(v, composer(v, window, cx), jump, cx))
        .children(model_menu(v, window, cx))
        .children(permission_menu(v, window, cx))
        .into_any_element()
}

/// The composer over the foot of the transcript, which fades out above it instead of stopping at
/// an edge. Its height is measured each frame for the list's padding, so the last row still
/// clears it.
fn floating(
    v: &TranscriptView,
    body: AnyElement,
    jump: Option<AnyElement>,
    cx: &mut Context<TranscriptView>,
) -> AnyElement {
    let view = cx.entity_id();
    let dock = v.dock.clone();
    let bg = colors::bg();
    // the view is cached, so a window refresh alone would keep the old padding
    let measure = gpui::canvas(
        move |b, _, cx| {
            let h = f32::from(b.size.height);
            if (dock.get() - h).abs() > 0.5 {
                dock.set(h);
                cx.notify(view);
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0();
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .flex()
        .flex_col()
        .child(div().h(px(DOCK_FADE)).bg(gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(bg.opacity(0.), 0.),
            gpui::linear_color_stop(bg, 1.),
        )))
        // it hides the transcript from the pointer, its drop target included, so it takes drops
        .child(
            div()
                .occlude()
                .bg(bg)
                .on_drop(cx.listener(|v, paths: &ExternalPaths, window, cx| {
                    v.drop_paths(paths, window, cx)
                }))
                .child(body),
        )
        .child(measure)
        // over the fade, which would dim it from under
        .children(jump)
        .into_any_element()
}

/// Takes a mouse wheel's notches before the list sees them, so they glide instead of jumping a
/// notch a frame. A touchpad's pixels and sideways scrolls go on to the list as they were.
fn wheel(cx: &mut Context<TranscriptView>) -> AnyElement {
    let view = cx.weak_entity();
    gpui::canvas(
        |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
                let gpui::ScrollDelta::Lines(lines) = e.delta else {
                    return;
                };
                if phase != gpui::DispatchPhase::Capture
                    || lines.x != 0.
                    || lines.y == 0.
                    || !hitbox.is_hovered(window)
                {
                    return;
                }
                let dy = px(20.) * lines.y;
                cx.stop_propagation();
                let _ = view.update(cx, |v, cx| {
                    v.follow.spin(-dy);
                    stir_rail(v, dy, cx);
                    cx.notify();
                });
            });
        },
    )
    .absolute()
    .size_full()
    .into_any_element()
}

fn edge_scroll(v: &mut TranscriptView, surface: &Arc<str>, window: &mut Window) {
    let Some(at) = markdown::select::dragging(surface) else {
        v.drag_step = None;
        return;
    };
    let b = v.list.viewport_bounds();
    let edge = px(32.);
    let over = if at.y < b.top() + edge {
        at.y - (b.top() + edge)
    } else if at.y > b.bottom() - edge {
        at.y - (b.bottom() - edge)
    } else {
        px(0.)
    };
    let now = Instant::now();
    let dt = v
        .drag_step
        .replace(now)
        .map_or(0., |t| (now - t).as_secs_f32().min(0.05));
    if over != px(0.) {
        v.list.scroll_by(over.clamp(px(-80.), px(80.)) * (dt * 12.));
        if over < px(0.) {
            v.follow.wheel(true);
        }
        window.request_animation_frame();
    }
}

fn list_row(v: &mut TranscriptView, ix: usize, cx: &mut Context<TranscriptView>) -> AnyElement {
    let _links = markdown::links::scope(Some(super::links::handler(v, cx)));
    let Some(&row) = v.rows.get(ix) else {
        return div().into_any_element();
    };
    let body = match row {
        Row::Loading => skeleton(),
        Row::Empty => div()
            .pt(px(80.))
            .flex()
            .justify_center()
            .text_size(px(13.))
            .text_color(colors::text3())
            .child(format!(
                "Send a message to start {} in {}.",
                v.launch.agent.name(),
                folder_name(v)
            ))
            .into_any_element(),
        Row::Item { ix, .. } => {
            let el = item(v, ix, &v.model.items[ix], cx);
            enter(v, ix, el)
        }
        Row::Part { ix, part } => {
            let el = reply(v, ix, part, cx);
            enter(v, ix, el)
        }
        Row::Quiet(start) => super::steps::stretch(v, start, cx),
        Row::Fold { prompt, ms } => {
            let label = match ms {
                Some(ms) => format!("Worked for {}", took(ms / 1000)),
                None => "Continued".into(),
            };
            let summary = rows::folds(&v.model.items)
                .into_iter()
                .find(|f| f.prompt == prompt)
                .map(|f| {
                    let calls = || {
                        f.hide.iter().filter_map(|&j| match &v.model.items[j] {
                            Item::Tool { tool, done, .. } => Some((tool, done)),
                            _ => None,
                        })
                    };
                    let failed = calls()
                        .filter(|(_, done)| matches!(done, Some((false, _))))
                        .count();
                    (tool::summary(calls().map(|(t, _)| t)), failed)
                })
                .filter(|(s, _)| !s.is_empty())
                .map(|(s, failed)| {
                    div()
                        .flex()
                        .gap(px(6.))
                        .min_w_0()
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(colors::text3().opacity(0.7))
                                .child(format!("· {s}")),
                        )
                        .when(failed > 0, |d| {
                            d.child(
                                div()
                                    .flex_none()
                                    .text_color(colors::error())
                                    .child(format!("{failed} failed")),
                            )
                        })
                        .into_any_element()
                });
            run_head(
                ("turn-fold", prompt),
                v.unfolded.contains(&prompt),
                label.into(),
                summary,
                cx,
                move |v| {
                    let open = !v.unfolded.remove(&prompt);
                    if open {
                        v.unfolded.insert(prompt);
                    } else {
                        slide::flip(turn_key(v, prompt));
                    }
                    v.turn_flip = Some((prompt, open));
                    v.turn_primed = open;
                },
            )
        }
        Row::New => div()
            .flex()
            .items_center()
            .gap(px(10.))
            .text_size(px(11.5))
            .text_color(colors::text3())
            .child(div().flex_1().h(px(1.)).bg(colors::ink(0.1)))
            .child("New")
            .child(div().flex_1().h(px(1.)).bg(colors::ink(0.1)))
            .into_any_element(),
        Row::Settled => settled(v, cx),
        Row::Working => {
            let t = v.working.filter(|_| slide::animations()).map_or(1., |at| {
                ease_out((at.elapsed().as_secs_f32() / WORKING_IN.as_secs_f32()).min(1.))
            });
            div()
                .relative()
                .top(px(4. * (1. - t)))
                .opacity(t)
                .child(working(v))
                .into_any_element()
        }
    };
    let joined = matches!(v.rows.get(ix + 1), Some(Row::Part { .. }));
    let delegated = |r: Option<&Row>| matches!(r, Some(Row::Item { ix, .. }) if super::delegated::item(&v.model.items[*ix]));
    // cards for delegations made one after another stack as a group
    let stacked = delegated(Some(&row)) && delegated(v.rows.get(ix + 1));
    // on the last row, not as the list's padding: a padded list reports a scroll past its own end
    // once rows arrive, and the follow stops a row short
    let under = if ix + 1 == v.rows.len() {
        (gpui::px(v.dock_used) - px(DOCK_OVERLAP)).max(gpui::px(0.))
    } else {
        gpui::px(0.)
    };
    let el = centered(column().child(body))
        .when(ix == 0, |d| d.pt(px(24.)))
        .when(!joined, |d| {
            d.pb(if stacked { px(6.) } else { px(20.) } + under)
        });
    let item = match row {
        Row::Item { ix, .. } | Row::Part { ix, .. } | Row::Quiet(ix) => Some(ix),
        _ => None,
    };
    match &v.turn_anim {
        Some((prompt, open, hide)) if item.is_some_and(|i| hide.contains(&i)) => grow(
            &turn_key(v, *prompt),
            format!("{}:{row:?}", turn_key(v, *prompt)),
            *open,
            v.turn_primed,
            6.,
            el,
        ),
        _ => el.into_any_element(),
    }
}

fn last_shown(v: &TranscriptView) -> bool {
    let view = v.list.viewport_bounds();
    v.rows.len().checked_sub(1).is_some_and(|last| {
        v.list
            .bounds_for_item(last)
            .is_some_and(|b| b.top() < view.bottom())
    })
}

fn skeleton() -> AnyElement {
    let bar = |width: f32, h: f32| {
        div()
            .w(relative(width))
            .h(px(h))
            .rounded(px(h / 2.))
            .bg(colors::ink(0.06))
    };
    let turn = |ask: f32, lines: &[f32]| {
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .child(bar(ask, 36.).rounded(px(18.))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .pt(px(8.))
                    .children(lines.iter().map(|&w| bar(w, 12.))),
            )
    };
    div()
        .flex()
        .flex_col()
        .gap(px(36.))
        .child(turn(0.42, &[0.94, 0.86, 0.58]))
        .child(turn(0.3, &[0.9, 0.72]))
        .looping(1400, |d, t| {
            d.opacity(0.45 + 0.55 * (0.5 + 0.5 * (t * std::f32::consts::TAU).cos()))
        })
        .into_any_element()
}

fn turn_key(v: &TranscriptView, prompt: usize) -> String {
    format!("turn:{}:{prompt}", v.id.0)
}

pub(super) fn replan(v: &mut TranscriptView) {
    let live = v.model.elapsed().is_some();
    let mut open = v.unfolded.clone();
    let primed = v.turn_primed;
    v.turn_anim = v
        .turn_flip
        .filter(|(prompt, _)| primed || slide::flipped(&turn_key(v, *prompt), UNFOLD).is_some())
        .and_then(|(prompt, opening)| {
            open.insert(prompt);
            let fold = rows::folds(&v.model.items)
                .into_iter()
                .find(|f| f.prompt == prompt)?;
            Some((prompt, opening, fold.hide.into_iter().collect()))
        });
    if v.turn_anim.is_none() {
        v.turn_flip = None;
    }
    let rows = rows::split(rows::plan(&v.model.items, v.loading, live, &open), |ix| {
        reply_blocks(v, ix).map_or(1, |b| rows::rows_for(b))
    });
    let mut rows = rows::mark_new(rows, v.unread);
    if v.settled.is_some() && !live && !v.loading {
        rows.push(Row::Settled);
    }
    v.sync_rows(rows);
}

/// The blocks a reply draws: its streaming parse while it comes in.
fn reply_blocks(v: &TranscriptView, ix: usize) -> Option<&Vec<markdown::Block>> {
    let Some(Item::Text { blocks, .. }) = v.model.items.get(ix) else {
        return None;
    };
    v.partial
        .as_ref()
        .filter(|(p, _)| *p == ix)
        .map(|(_, b)| b)
        .or(blocks.as_ref())
}

/// Piece `part` of a reply, spaced from the next as the reply drawn whole would space them.
fn msg_key(view: gpui::EntityId, ix: usize) -> SharedString {
    SharedString::from(format!("{view}:msg-{ix}"))
}

fn reply(
    v: &TranscriptView,
    ix: usize,
    part: usize,
    cx: &mut Context<TranscriptView>,
) -> AnyElement {
    let (Some(Item::Text { source, .. }), Some(b)) = (v.model.items.get(ix), reply_blocks(v, ix))
    else {
        return div().into_any_element();
    };
    let units = markdown::units(b);
    let stretches = rows::stretches(&units);
    let Some(range) = stretches.get(part).cloned() else {
        return div().into_any_element();
    };
    let key = format!("t{ix}");
    let fade = v.fade.at(ix);
    let last = part + 1 == stretches.len();
    let in_list = matches!(
        (units.get(range.end.wrapping_sub(1)), units.get(range.end)),
        (Some(markdown::Unit::Entry(a, _)), Some(markdown::Unit::Entry(b, _))) if a == b
    );
    let body = if stretches.len() == 1 {
        markdown::render(b, &key, &fade)
    } else {
        markdown::part(b, &key, &fade, &units, range)
    };
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .text_size(px(15.))
        .line_height(px(24.))
        .text_color(colors::text1())
        .child(body)
        .when(last && !streaming(v, ix), |d| {
            let key = msg_key(cx.entity_id(), ix);
            let quote = source.clone();
            d.child(crate::hover::watch(key.clone())).child(
                hover_copy(&key, ix, source).gap(px(2.)).child(
                    widgets::icon_button(("reply", ix), "reply", widgets::SMALL)
                        .tooltip(widgets::tip("Reply to this"))
                        .on_click(cx.listener(move |v, _: &ClickEvent, window, cx| {
                            v.reply_to(&quote, window, cx)
                        })),
                ),
            )
        })
        .when(!last && in_list, |d| d.pb_1())
        .when(!last && !in_list, |d| d.pb(px(10.)))
        .into_any_element()
}

fn centered(child: Div) -> Div {
    div().w_full().flex().justify_center().child(child)
}

fn column() -> Div {
    div()
        .w_full()
        .max_w(px(COLUMN))
        .px(px(GUTTER))
        .flex()
        .flex_col()
}

fn folder_name(v: &TranscriptView) -> String {
    v.launch
        .cwd
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "this folder".into())
}

fn retry(v: &TranscriptView, ix: usize, cx: &mut Context<TranscriptView>) -> Option<AnyElement> {
    (v.retry_at() == Some(ix)).then(|| {
        div()
            .flex()
            .child(
                widgets::button(("retry", ix), "Try again")
                    .h(px(24.))
                    .px(px(9.))
                    .text_size(px(12.))
                    .text_color(colors::text1())
                    .child(icon("rotate-cw", 12., colors::text2()))
                    .flex_row_reverse()
                    .on_click(cx.listener(|v, _: &ClickEvent, _, cx| v.retry(cx))),
            )
            .into_any_element()
    })
}

pub(super) fn took(secs: u64) -> String {
    match secs {
        0..60 => format!("{secs}s"),
        60..3600 => format!("{}m {}s", secs / 60, secs % 60),
        _ => format!("{}h {}m", secs / 3600, secs / 60 % 60),
    }
}

/// A live run's line, where its "Worked for" line lands once it ends.
fn working(v: &TranscriptView) -> AnyElement {
    let waiting = !v.stopping && !v.model.compacting && v.model.status() == model::Status::Waiting;
    let label = if v.stopping {
        "Stopping".to_string()
    } else if v.model.compacting {
        "Compacting".to_string()
    } else if waiting {
        "Waiting for you".to_string()
    } else {
        format!("Working for {}", took(v.model.elapsed().unwrap_or(0)))
    };
    let label = if waiting {
        label.into_any_element()
    } else {
        let of = label.chars().count();
        super::steps::shine(label.into(), 0, of)
    };
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .min_w_0()
        .pt(px(4.))
        .pb(px(8.))
        .border_b_1()
        .border_color(colors::border1())
        .text_size(px(14.))
        .text_color(colors::text3())
        .child(
            div()
                .flex_none()
                .font_features(widgets::tabular())
                .text_color(colors::text2())
                .child(label),
        )
        .child(div().flex_1())
        .when(!v.stopping, |d| {
            d.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(5.))
                    .h(px(18.))
                    .child(widgets::keycap("Esc"))
                    .child("to stop"),
            )
        })
        .into_any_element()
}

/// "Settled 13d ago · Bring back", at the end of a settled thread.
fn settled(v: &TranscriptView, cx: &mut Context<TranscriptView>) -> AnyElement {
    let when = match v.settled.flatten() {
        Some(at) => match crate::time::ago(at, crate::time::now_ms()).as_str() {
            "now" => "Settled just now".to_string(),
            ago => format!("Settled {ago} ago"),
        },
        None => "Settled".to_string(),
    };
    div()
        .flex()
        .items_center()
        .gap(px(7.))
        .text_size(px(12.5))
        .text_color(colors::text3())
        .child(icon("circle-check", 13., colors::text3()))
        .child(when)
        .child("·")
        .child(
            div()
                .id("bring-back")
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors::text2())
                .cursor_pointer()
                .hover(|s| s.text_color(colors::text1()))
                .child("Bring back")
                .on_click(
                    cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(TranscriptEvent::BringBack)),
                ),
        )
        .into_any_element()
}

fn below(v: &TranscriptView) -> String {
    let reply = v
        .model
        .items
        .get(v.caught..)
        .is_some_and(|new| new.iter().any(|i| matches!(i, Item::Text { .. })));
    let parts: Vec<String> = [
        reply.then(|| "New reply".to_string()),
        (!v.queue.is_empty()).then(|| format!("{} queued", v.queue.len())),
    ]
    .into_iter()
    .flatten()
    .collect();
    if parts.is_empty() {
        "Scroll to bottom".into()
    } else {
        parts.join(" \u{b7} ")
    }
}

fn jump(label: String, dock: f32, cx: &mut Context<TranscriptView>) -> AnyElement {
    let pill = div()
        .absolute()
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(
            div()
                .id("scroll-to-bottom")
                .flex()
                .items_center()
                .gap(px(6.))
                .h(px(28.))
                .px(px(12.))
                .rounded_full()
                .border_1()
                .border_color(colors::border2())
                .bg(colors::surface2())
                .text_size(px(12.))
                .text_color(colors::text1())
                .cursor_pointer()
                .hover(|s| s.bg(colors::surface3()))
                .child(icon("arrow-down", 12., colors::text2()))
                .child(label)
                .on_click(cx.listener(|v, _: &ClickEvent, _, cx| {
                    v.follow.down(&v.list);
                    cx.notify();
                })),
        );
    slide::ease_in(pill, "jump-in", 180, move |d, t| {
        d.opacity(t)
            .bottom(gpui::px(dock) - px(DOCK_FADE) + px(4. + 8. * t))
    })
}

pub(super) fn enter(v: &TranscriptView, ix: usize, row: AnyElement) -> AnyElement {
    // a streaming reply fades in by its own blocks
    let Some(at) = v.born.get(&ix).filter(|_| !v.fade.has(ix)) else {
        return row;
    };
    let t = ease_out((at.elapsed().as_secs_f32() / ENTER.as_secs_f32()).min(1.));
    div()
        .relative()
        .top(px(10. * (1. - t)))
        .opacity(t)
        .child(row)
        .into_any_element()
}

fn jump_prompt(v: &mut TranscriptView, down: bool) {
    let prompts: Vec<usize> = v
        .rows
        .iter()
        .enumerate()
        .filter(|(_, r)| matches!(r, Row::Item { user: true, .. }))
        .map(|(i, _)| i)
        .collect();
    let (first, top) = (
        v.list.logical_scroll_top().item_ix,
        v.list.viewport_bounds().top(),
    );
    let above = |row: usize| {
        row < first
            || v.list
                .bounds_for_item(row)
                .is_some_and(|b| b.top() < top - px(2.))
    };
    let below = |row: usize| {
        row >= first
            && v.list
                .bounds_for_item(row)
                .is_none_or(|b| b.top() > top + px(2.))
    };
    let target = if down {
        prompts.iter().copied().find(|&r| below(r))
    } else {
        prompts.iter().rev().copied().find(|&r| above(r))
    };
    match target {
        Some(row) => v.follow.seek(&v.list, row),
        None if down => v.follow.down(&v.list),
        None => {}
    }
}

/// Which prompts' rows are on screen, by their place in `prompts`.
fn in_view(v: &TranscriptView, prompts: &[usize]) -> Vec<bool> {
    let view = v.list.viewport_bounds();
    prompts
        .iter()
        .map(|&row| {
            v.list
                .bounds_for_item(row)
                .is_some_and(|b| b.bottom() > view.top() && b.top() < view.bottom())
        })
        .collect()
}

/// The turn being read: the first prompt on screen, else the last one above it.
fn current(v: &TranscriptView, prompts: &[usize], seen: &[bool]) -> Option<usize> {
    if let Some(ix) = seen.iter().position(|&s| s) {
        return Some(ix);
    }
    let first = v.list.logical_scroll_top().item_ix;
    prompts.iter().rposition(|&row| row < first)
}

/// One strip per prompt on the left edge: the ones on screen lit, the ones near the pointer
/// longer the closer they are, a card with the prompt and the start of its reply beside the
/// hovered one, and Previous and Next turn above and below. A click scrolls to its prompt.
/// `prompts` are the prompts' rows.
fn ticks(
    v: &TranscriptView,
    prompts: &[usize],
    window: &mut Window,
    cx: &mut Context<TranscriptView>,
) -> Option<AnyElement> {
    // two prompts at least, and room beside the column so the strips don't sit on the text
    let width = f32::from(v.list.viewport_bounds().size.width) / crate::zoom::zoom();
    if prompts.len() < 2 || width < COLUMN + 80. {
        return None;
    }
    // positions come from the last layout, and a scroll set during this one (to the bottom, say)
    // only shows in the next, so check again then and redraw if what's on screen moved
    let seen = in_view(v, prompts);
    let rows = prompts.to_vec();
    let was = seen.clone();
    cx.on_next_frame(window, move |v, _, cx| {
        if in_view(v, &rows) != was {
            cx.notify();
        }
    });
    let now = current(v, prompts, &seen);
    let height = f32::from(v.list.viewport_bounds().size.height) / crate::zoom::zoom();
    let (shown, pitch) = (fit_ticks(prompts.len(), height - 96.), PITCH);
    let last = prompts.len() - 1;
    let prompt_of = |n: usize| (n * last + (shown - 1) / 2) / (shown - 1);
    let hover = v.hover_tick.get().filter(|&h| h < shown);
    // a strip stands for the prompts nearest it, so it lights when any of them is on screen
    let mut lit = vec![false; shown];
    for (ix, _) in seen.iter().enumerate().filter(|(_, s)| **s) {
        lit[(ix * (shown - 1) + last / 2) / last] = true;
    }
    // mid-reply no prompt is on screen, so the turn being read keeps its place lit
    if let Some(c) = now.filter(|_| !lit.contains(&true)) {
        lit[(c * (shown - 1) + last / 2) / last] = true;
    }
    let mut glides = v.rail.borrow_mut();
    glides.resize_with(shown, Glide::default);
    let marks: Vec<AnyElement> = (0..shown)
        .map(|n| {
            let row = prompts[prompt_of(n)];
            let lit = lit[n];
            let near = hover.map(|h| h.abs_diff(n));
            let length = match near {
                Some(0) => 24.,
                Some(1) => 16.,
                Some(2) => 10.,
                _ => 8.,
            };
            let ink = match (lit, near) {
                (true, _) => colors::text1().opacity(0.9),
                (false, Some(0)) => colors::text2().opacity(0.75),
                _ => colors::text2().opacity(0.35),
            };
            let bar = glides[n].toward(length).apply(
                "tick-bar",
                div().h(px(2.)).rounded_full().bg(ink),
                |d, w| d.w(px(w)),
            );
            div()
                .id(("tick", n))
                .flex()
                .items_center()
                .w(px(24.))
                .h(px(pitch))
                .cursor_pointer()
                .on_hover(cx.listener(move |v, on: &bool, _, cx| {
                    if *on {
                        v.hover_tick.set(Some(n));
                    } else if v.hover_tick.get() == Some(n) {
                        v.hover_tick.set(None);
                    }
                    cx.notify();
                }))
                .child(bar)
                .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| {
                    v.follow.seek(&v.list, row);
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();
    // shows only under the pointer, and sits on the strips' start
    let turn = |up: bool| {
        let (id, name, tip) = match up {
            true => ("rail-prev", "chevron-up", "Previous turn"),
            false => ("rail-next", "chevron-down", "Next turn"),
        };
        let target = now
            .and_then(|c| if up { c.checked_sub(1) } else { Some(c + 1) })
            .and_then(|ix| prompts.get(ix).copied());
        div()
            .id(id)
            .flex()
            .items_center()
            .justify_center()
            .size(px(20.))
            .ml(px(-6.))
            .rounded(px(6.))
            .opacity(0.)
            .child(icon(name, 14., colors::text1().opacity(0.9)))
            .tooltip(widgets::tip(tip))
            .map(|d| match target {
                Some(row) => d
                    .cursor_pointer()
                    .hover(|s| s.opacity(1.).bg(colors::surface3()))
                    .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| {
                        v.follow.seek(&v.list, row);
                        cx.notify();
                    })),
                None => d.hover(|s| s.opacity(0.4)),
            })
    };
    let (prev, next) = (turn(true), turn(false));
    const ENDS: f32 = 22.;
    let card = hover.map(|n| {
        let (title, reply) = previews(&v.model.items)
            .get(prompt_of(n))
            .cloned()
            .unwrap_or_default();
        let column = shown as f32 * pitch + 2. * ENDS;
        let start = (height - column) / 2.;
        let top = (start + ENDS + n as f32 * pitch - 18.)
            .min(height - 120.)
            .max(8.)
            - start;
        div()
            .absolute()
            .left(px(32.))
            .top(px(top))
            .w(px(320.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(14.))
            .py(px(11.))
            .rounded(px(12.))
            .border_1()
            .border_color(colors::border2())
            .bg(colors::surface2())
            .shadow(colors::shadow())
            .child(
                div()
                    .truncate()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors::text1())
                    .child(title),
            )
            .when(!reply.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(px(13.))
                        .line_height(relative(1.5))
                        .text_color(colors::text3())
                        .line_clamp(3)
                        .child(reply),
                )
            })
            .with_animation(
                "tick-card",
                Animation::new(Duration::from_millis(120)).with_easing(gpui::ease_in_out),
                |d, t| d.opacity(t),
            )
    });
    // there for good where the window leaves room beside the text, else near the pointer
    let gutter = (width - COLUMN) / 2.;
    let seen = gutter >= 48.
        || v.rail_near.get()
        || hover.is_some()
        || v.rail_until.is_some_and(|u| Instant::now() < u);
    let shown = fade_rail(v, seen, window, cx);
    let column = div()
        .relative()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(prev)
        .child(div().flex().flex_col().children(marks))
        .child(next)
        .children(card);
    Some(
        div()
            .id("rail")
            .absolute()
            .left_0()
            .top_0()
            .bottom_0()
            .w(px(56.))
            .pl(px(12.))
            .flex()
            .items_center()
            .on_hover(cx.listener(|v, on: &bool, _, cx| {
                v.rail_near.set(*on);
                cx.notify();
            }))
            .child(column.opacity(shown * shown * (3. - 2. * shown)))
            .into_any_element(),
    )
}

fn stir_rail(v: &mut TranscriptView, dy: gpui::Pixels, cx: &mut Context<TranscriptView>) {
    let now = Instant::now();
    let (sum, last) = v.rail_stir;
    let sum = match last {
        Some(l) if now - l < Duration::from_millis(400) => sum + dy.abs(),
        _ => dy.abs(),
    };
    v.rail_stir = (sum, Some(now));
    if sum < v.list.viewport_bounds().size.height / 2. {
        return;
    }
    let linger = Duration::from_millis(900);
    v.rail_until = Some(now + linger);
    v.rail_timer = Some(cx.spawn(async move |this, cx| {
        cx.background_executor().timer(linger).await;
        this.update(cx, |_, cx| cx.notify()).ok();
    }));
}

fn fade_rail(
    v: &TranscriptView,
    seen: bool,
    window: &mut Window,
    cx: &mut Context<TranscriptView>,
) -> f32 {
    let goal = if seen { 1. } else { 0. };
    let (was, last) = v.rail_fade.get();
    let now = Instant::now();
    if !slide::animations() || was == goal {
        v.rail_fade.set((goal, None));
        return goal;
    }
    let dt = last.map_or(0.016, |l| (now - l).as_secs_f32().min(0.05));
    let step = dt / if seen { 0.18 } else { 0.3 };
    let shown = if seen {
        (was + step).min(goal)
    } else {
        (was - step).max(goal)
    };
    v.rail_fade.set((shown, Some(now)));
    crate::pace::next(window, cx);
    shown
}

const PITCH: f32 = 8.;
const MOST_TICKS: usize = 40;

fn fit_ticks(prompts: usize, room: f32) -> usize {
    prompts
        .min((room / PITCH).floor().max(2.) as usize)
        .min(MOST_TICKS)
}

fn previews(items: &[Item]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for item in items {
        match item {
            Item::User { text, .. } => {
                let first = text
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .unwrap_or("An image");
                out.push((first.to_string(), String::new()));
            }
            Item::Text { source, .. } => {
                if let Some((_, reply)) = out.last_mut()
                    && reply.is_empty()
                {
                    *reply = plain(source);
                }
            }
            _ => {}
        }
    }
    out
}

pub(super) fn plain(source: &str) -> String {
    let text: String = source
        .lines()
        .map(|l| l.trim().trim_start_matches(['#', '-', '*', '>', ' ']))
        .filter(|l| !l.is_empty() && !l.starts_with("```"))
        .collect::<Vec<_>>()
        .join(" ")
        .replace(['*', '`'], "");
    text.chars().take(240).collect()
}

/// A reply still coming in: the last thing a live run has said.
fn streaming(v: &TranscriptView, ix: usize) -> bool {
    v.partial.as_ref().is_some_and(|(p, _)| *p == ix)
        || (v.model.elapsed().is_some() && v.model.tail() == Some(ix))
}

fn hover_copy(key: &SharedString, ix: usize, text: &str) -> gpui::Div {
    div()
        .flex()
        .opacity(crate::hover::level(key))
        .child(widgets::CopyButton::new(
            format!("copy-msg-{ix}"),
            text.to_string(),
        ))
}

fn sent_at(key: &SharedString, at: u64) -> Div {
    let label = crate::time::sent_label(crate::time::local(at), crate::time::local_now());
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .right(relative(1.))
        .pr(px(8.))
        .flex()
        .items_center()
        .whitespace_nowrap()
        .text_size(px(11.))
        .line_height(relative(1.))
        .text_color(colors::text3())
        .opacity(crate::hover::level(key))
        .child(label)
}

pub(super) fn item(
    v: &TranscriptView,
    ix: usize,
    item: &Item,
    cx: &mut Context<TranscriptView>,
) -> AnyElement {
    match item {
        Item::User { text, .. }
            if let Some(s) = &v.sender
                && !v.model.items[..ix]
                    .iter()
                    .any(|i| matches!(i, Item::User { .. })) =>
        {
            super::from::ask(s, text, cx)
        }
        Item::User { text, .. } if super::pickup::is_pick_up(text) => {
            super::pickup::row(v, ix, text, cx)
        }
        Item::User {
            text,
            images,
            steer,
            at,
        } => {
            let (carried, said) = super::carry::split(text);
            let text = &said.to_string();
            div()
                .flex()
                .flex_col()
                .items_end()
                .gap_1()
                .when(*steer, |d| {
                    d.child(
                        div()
                            .text_size(px(11.5))
                            .text_color(colors::text3())
                            .child("Steer"),
                    )
                })
                .when(carried, |d| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .text_size(px(11.5))
                            .text_color(colors::text3())
                            .child(icon("message-square", 11., colors::text3()))
                            .child("With notes from a side chat"),
                    )
                })
                .child(crate::hover::watch(msg_key(cx.entity_id(), ix)))
                .child(
                    div()
                        .id(("bubble", ix))
                        .on_hover(cx.listener(move |v, over: &bool, _, cx| {
                            if !over {
                                v.light(ix, None, cx);
                            }
                        }))
                        .relative()
                        .max_w(relative(0.8))
                        .px(px(16.))
                        .py(px(10.))
                        .rounded(px(18.))
                        .bg(colors::ink(0.06))
                        .children(at.map(|at| sent_at(&msg_key(cx.entity_id(), ix), at)))
                        .text_size(px(14.))
                        .line_height(relative(1.6))
                        .text_color(colors::text1())
                        .flex()
                        .flex_col()
                        .gap_2()
                        .when(!text.is_empty(), |d| {
                            let long = text.lines().count() > 10 || text.len() > 900;
                            let open = v.expanded.contains(&ix);
                            let body = SharedString::from(text.clone());
                            let chip = HighlightStyle {
                                background_color: Some(colors::ink(0.1)),
                                ..Default::default()
                            };
                            let marks = attach::markers(text);
                            let cwd = v.model.cwd.clone().unwrap_or_else(|| v.launch.cwd.clone());
                            let words = crate::suggest::chip_words(v.launch.agent, &cwd, cx);
                            let mut lit: Vec<_> = marks.iter().map(|(r, _)| r.clone()).collect();
                            lit.extend(crate::input::chip_spans(text, &words, true));
                            lit.sort_by_key(|r| r.start);
                            let styled = StyledText::new(body.clone())
                                .with_highlights(lit.into_iter().map(|r| (r, chip)));
                            let layout = styled.layout().clone();
                            let shown = if marks.is_empty() {
                                styled.into_any_element()
                            } else {
                                let view = cx.entity().downgrade();
                                InteractiveText::new(("marks", ix), styled)
                                    .on_hover(move |at, _, _, cx| {
                                        let n = at.and_then(|at| {
                                            marks.iter().find(|(r, _)| r.contains(&at)).map(|m| m.1)
                                        });
                                        let _ = view.update(cx, |v, cx| v.light(ix, n, cx));
                                    })
                                    .into_any_element()
                            };
                            let shown =
                                markdown::select::wrap(&format!("u{ix}"), body, layout, shown);
                            let clip = format!("{}:message{ix}", cx.entity_id());
                            let shown = if long {
                                crate::clip::clipped(&clip, open, 220., shown)
                            } else {
                                shown
                            };
                            d.child(shown).when(long, |d| {
                                d.child(
                                    div()
                                        .id(("show-full", ix))
                                        .text_size(px(12.))
                                        .text_color(colors::text3())
                                        .cursor_pointer()
                                        .hover(|s| s.text_color(colors::text1()))
                                        .child(if open {
                                            "Show less"
                                        } else {
                                            "Show full message"
                                        })
                                        .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| {
                                            if !v.expanded.remove(&ix) {
                                                v.expanded.insert(ix);
                                            }
                                            crate::clip::glide(&clip);
                                            cx.notify();
                                        })),
                                )
                            })
                        })
                        .when(!images.is_empty(), |d| {
                            let lit = v.lit.filter(|(row, _)| *row == ix).map(|(_, n)| n);
                            d.child(div().flex().flex_wrap().gap_2().children(
                                images.iter().enumerate().map(|(k, p)| {
                                    let path = p.clone();
                                    div()
                                        .id(SharedString::from(format!("sent-img-{ix}-{k}")))
                                        .when(lit.is_some_and(|n| n != k + 1), |d| d.opacity(0.3))
                                        .on_hover(cx.listener(move |v, over: &bool, _, cx| {
                                            if *over {
                                                v.light(ix, None, cx);
                                            }
                                        }))
                                        .child(attach::thumb(p, 120.))
                                        .when(attach::previews(p) && p.exists(), |d| {
                                            d.cursor_pointer().on_click(cx.listener(
                                                move |_, _: &ClickEvent, _, cx| {
                                                    cx.emit(TranscriptEvent::ShowMedia(
                                                        path.clone(),
                                                    ))
                                                },
                                            ))
                                        })
                                }),
                            ))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(2.))
                        .opacity(crate::hover::level(&msg_key(cx.entity_id(), ix)))
                        .when(!text.is_empty(), |d| {
                            d.child(widgets::CopyButton::new(
                                format!("copy-msg-{ix}"),
                                text.to_string(),
                            ))
                        })
                        .when(!*steer && v.can_rewind(), |d| {
                            d.child(
                                widgets::icon_button(("fork", ix), "git-branch", widgets::SMALL)
                                    .tooltip(widgets::tip("Fork from here into a new thread"))
                                    .on_click(
                                        cx.listener(move |v, _: &ClickEvent, _, cx| v.fork(ix, cx)),
                                    ),
                            )
                            .child(
                                widgets::icon_button(("rewind", ix), "pencil", widgets::SMALL)
                                    .tooltip(widgets::tip("Edit from here"))
                                    .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| {
                                        v.rewind(ix, cx)
                                    })),
                            )
                        }),
                )
                .into_any_element()
        }
        Item::Text { .. } => reply(v, ix, 0, cx),
        Item::Thinking { text, open } => {
            let head = fold_head(
                ("thinking", ix),
                *open,
                "Thinking".into(),
                None,
                cx,
                move |v| {
                    if let Some(Item::Thinking { open, .. }) = v.model.items.get_mut(ix) {
                        *open = !*open;
                    }
                },
            );
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(head)
                .when(*open || folding(cx, ("thinking", ix)), |d| {
                    d.child(unfold(
                        cx,
                        ("thinking", ix),
                        *open,
                        div()
                            .pl(px(26.))
                            .text_size(px(12.5))
                            .line_height(relative(1.55))
                            .italic()
                            .text_color(colors::text3())
                            .child(text.trim().to_string()),
                    ))
                })
                .into_any_element()
        }
        Item::Tool {
            tool,
            done,
            open,
            images,
            live,
            ..
        } if super::ask::special(&v.model.items[ix]) => match super::ask::named(tool) {
            Some((super::ask::PLAN, input)) => {
                super::ask::plan_card(v, None, input, None, false, ix, cx)
            }
            Some((super::ask::TODO, input)) => super::ask::todo_card(input),
            _ => main_tool(ix, tool, done.as_ref(), *open, images, live, cx),
        },
        Item::Tool {
            id,
            tool: tool @ Tool::Mcp { input, .. },
            done,
            ..
        } if super::delegated::is(tool) => {
            super::delegated::card(v, ix, id, input, done.as_ref(), cx)
        }
        Item::Tool {
            tool,
            done,
            open,
            images,
            live,
            ..
        } => main_tool(ix, tool, done.as_ref(), *open, images, live, cx),
        Item::Agent(a) => super::subagent::card(ix, a, cx),
        Item::Approval {
            request,
            tool,
            answer,
            expired,
            ..
        } => super::approval::card(v, request, tool, *answer, *expired, cx),
        Item::Error(message) => {
            // a model the account can't use is the error people hit most; say how to get past it
            let hint = message.to_lowercase().contains("model").then(|| {
                div()
                    .text_size(px(12.))
                    .text_color(colors::text2())
                    .child("Pick another model with the model button below, then send again.")
            });
            div()
                .flex()
                .gap(px(10.))
                .px(px(14.))
                .py(px(11.))
                .rounded(px(12.))
                .bg(colors::error().opacity(0.08))
                .text_size(px(13.))
                .child(
                    div()
                        .pt(px(2.))
                        .child(icon("circle-alert", 14., colors::error())),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .text_color(colors::text1())
                        .child(message.clone())
                        .children(hint)
                        .children(retry(v, ix, cx)),
                )
                .into_any_element()
        }
        Item::Finished { status, ms, error } => {
            let line = match status {
                RunStatus::Done => format!("Worked for {}", took(ms / 1000)),
                RunStatus::Interrupted => format!("Stopped after {}", took(ms / 1000)),
                RunStatus::Failed => match error {
                    Some(e) => format!("Failed: {e}"),
                    None => format!("Failed after {}", took(ms / 1000)),
                },
            };
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .text_size(px(11.5))
                .text_color(if *status == RunStatus::Failed {
                    colors::error()
                } else {
                    colors::text3()
                })
                .child(line)
                .children(retry(v, ix, cx))
                .into_any_element()
        }
        Item::Note(text) if text == super::model::CUT => div()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(12.5))
            .text_color(colors::busy())
            .child(icon("circle-alert", 13., colors::busy()))
            .child(div().min_w_0().child(text.clone()))
            .when(v.cut == Some(ix) && !v.model.running(), |d| {
                d.child(
                    widgets::button("resume-cut", "Resume")
                        .ml(px(2.))
                        .h(px(24.))
                        .px(px(9.))
                        .text_size(px(12.))
                        .child(icon("rotate-cw", 12., colors::text2()))
                        .flex_row_reverse()
                        .on_click(cx.listener(|v, _: &ClickEvent, _, cx| v.resume_cut(cx))),
                )
            })
            .into_any_element(),
        Item::Note(text) => div()
            .flex()
            .items_center()
            .gap(px(10.))
            .text_size(px(11.5))
            .text_color(colors::text3())
            .child(div().min_w_0().child(text.clone()))
            .into_any_element(),
        Item::Changes {
            files, all, undo, ..
        } => super::changes::card(v, ix, files, *all, undo, cx),
    }
}

/// A muted clickable line led by a fold chevron. `toggle` flips
/// what it opens.
pub(super) fn fold_head(
    id: impl Into<gpui::ElementId>,
    open: bool,
    label: SharedString,
    right: Option<AnyElement>,
    cx: &mut Context<TranscriptView>,
    toggle: impl Fn(&mut TranscriptView) + 'static,
) -> AnyElement {
    let id: ElementId = id.into();
    let key = fold_key(cx, &id);
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.))
        .min_w_0()
        .text_size(px(13.))
        .text_color(colors::text3())
        .cursor_pointer()
        .hover(|s| s.text_color(colors::text2()))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(18.))
                .child(twist(&key, open)),
        )
        .child(div().min_w_0().truncate().child(label))
        .children(right)
        .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| {
            slide::flip(key.clone());
            toggle(v);
            settle_fold(cx);
            cx.notify();
        }))
        .into_any_element()
}

/// A finished run's line over a hairline: the time, the chevron right after it, then what it did.
fn run_head(
    id: impl Into<gpui::ElementId>,
    open: bool,
    label: SharedString,
    summary: Option<AnyElement>,
    cx: &mut Context<TranscriptView>,
    toggle: impl Fn(&mut TranscriptView) + 'static,
) -> AnyElement {
    let id: ElementId = id.into();
    let key = fold_key(cx, &id);
    div()
        .id(id)
        .group("run-head")
        .flex()
        .items_center()
        .gap(px(6.))
        .min_w_0()
        .pt(px(4.))
        .pb(px(8.))
        .border_b_1()
        .border_color(colors::border1())
        .text_size(px(14.))
        .text_color(colors::text3())
        .cursor_pointer()
        .child(
            div()
                .flex_none()
                .font_features(widgets::tabular())
                .text_color(colors::text2())
                .group_hover("run-head", |s| s.text_color(colors::text1()))
                .child(label),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(14.))
                .child(twist(&key, open)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .pl(px(4.))
                .text_size(px(12.5))
                .children(summary),
        )
        .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| {
            slide::flip(key.clone());
            toggle(v);
            settle_fold(cx);
            cx.notify();
        }))
        .into_any_element()
}

pub(super) fn fold_key(cx: &Context<TranscriptView>, id: &ElementId) -> String {
    format!("{}:{id:?}", cx.entity_id())
}

pub(super) fn twist(key: &str, open: bool) -> AnyElement {
    let turn = move |t: f32| percentage(if open { 0.25 * t } else { 0.25 * (1. - t) });
    let chevron = icon("chevron-right", 12., colors::text3());
    match slide::flipped(key, UNFOLD) {
        Some(n) => chevron
            .with_animation(
                ("twist", n),
                Animation::new(UNFOLD).with_easing(ease_out),
                move |c, t| c.with_transformation(Transformation::rotate(turn(t))),
            )
            .into_any_element(),
        None => chevron
            .with_transformation(Transformation::rotate(turn(1.)))
            .into_any_element(),
    }
}

thread_local! {
    /// Each fold body's natural height as last drawn, for growing it open and shrinking it shut.
    static FOLD_HEIGHTS: std::cell::RefCell<std::collections::HashMap<String, f32>> =
        std::cell::RefCell::default();
}

/// `body` under its fold header, growing open or shrinking shut while it fades after a toggle.
/// The parent's 6px gap opens and closes with it, so nothing snaps at either end.
pub(super) fn unfold(
    cx: &Context<TranscriptView>,
    id: impl Into<ElementId>,
    open: bool,
    body: impl IntoElement,
) -> AnyElement {
    let key = fold_key(cx, &id.into());
    grow(&key, key.clone(), open, false, 6., body)
}

/// `unfold` for a body that sits flush under what's above it, with no gap to close.
pub(super) fn reveal(
    cx: &Context<TranscriptView>,
    id: impl Into<ElementId>,
    open: bool,
    body: impl IntoElement,
) -> AnyElement {
    let key = fold_key(cx, &id.into());
    grow(&key, key.clone(), open, false, 0., body)
}

fn grow(
    flip: &str,
    key: String,
    open: bool,
    primed: bool,
    gap: f32,
    body: impl IntoElement,
) -> AnyElement {
    let mark = key.clone();
    let measure = gpui::canvas(
        move |b, _, _| {
            let h = f32::from(b.size.height);
            FOLD_HEIGHTS.with(|m| m.borrow_mut().insert(mark, h));
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0();
    let body = div().relative().w_full().flex().flex_col().child(
        div()
            .relative()
            .w_full()
            .flex_none()
            .child(body)
            .child(measure),
    );
    if primed {
        return body.overflow_hidden().h_0().opacity(0.).into_any_element();
    }
    let Some(at) = slide::flipped_at(flip, UNFOLD) else {
        return body.into_any_element();
    };
    // the height is read each frame: on a first opening it is known from the second frame on.
    // A loop, not an animation: an animation's id would move the body's elements, and every
    // animation inside them would play again once the fold ends.
    body.overflow_hidden()
        .looping(UNFOLD.as_millis() as u64, move |d, _| {
            let t = ease_out((at.elapsed().as_secs_f32() / UNFOLD.as_secs_f32()).min(1.));
            let s = if open { t } else { 1. - t };
            let h = FOLD_HEIGHTS
                .with(|m| m.borrow().get(&key).copied())
                .unwrap_or(0.);
            d.opacity(s).mt(px(-gap * (1. - s))).h(gpui::px(h * s))
        })
        .into_any_element()
}

pub(super) fn folding(cx: &Context<TranscriptView>, id: impl Into<ElementId>) -> bool {
    slide::flipped(&fold_key(cx, &id.into()), UNFOLD).is_some()
}

// an animation that ends asks for no frame after it, so the folded body would stay drawn
pub(super) fn settle_fold(cx: &mut Context<TranscriptView>) {
    cx.spawn(async move |this, cx| {
        cx.background_executor()
            .timer(UNFOLD + Duration::from_millis(30))
            .await;
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

pub(super) fn main_tool(
    ix: usize,
    t: &Tool,
    done: Option<&(bool, String)>,
    open: bool,
    images: &[PathBuf],
    live: &str,
    cx: &mut Context<TranscriptView>,
) -> AnyElement {
    let key: SharedString = format!("tool-{ix}").into();
    let card = tool_card(key.clone(), t, done, live, open, cx, move |v| {
        if let Some(Item::Tool { open, .. }) = v.model.items.get_mut(ix) {
            *open = !*open;
        }
    });
    with_pictures(card, &key, open, images, cx)
}

/// `card` with the pictures its tool gave back under it while it's open, each opening full size
/// on a click.
pub(super) fn with_pictures(
    card: AnyElement,
    key: &str,
    open: bool,
    images: &[PathBuf],
    cx: &mut Context<TranscriptView>,
) -> AnyElement {
    if !open || images.is_empty() {
        return card;
    }
    let shown = images.iter().enumerate().map(|(k, p)| {
        let path = p.clone();
        div()
            .id(SharedString::from(format!("{key}-pic-{k}")))
            .cursor_pointer()
            .child(attach::thumb(p, 120.))
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                cx.emit(TranscriptEvent::ShowMedia(path.clone()))
            }))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(card)
        .child(div().pl(px(26.)).flex().flex_wrap().gap_2().children(shown))
        .into_any_element()
}

/// One tool call as a muted line that opens to its input and output. `key` keeps its element
/// ids apart from every other call's; `toggle` flips where its open state lives.
pub(super) fn tool_card(
    key: SharedString,
    t: &Tool,
    done: Option<&(bool, String)>,
    live: &str,
    open: bool,
    cx: &mut Context<TranscriptView>,
    toggle: impl Fn(&mut TranscriptView) + 'static,
) -> AnyElement {
    let state = match done {
        None => Some(spinner::ring((key.clone(), 1), colors::text3())),
        Some((false, _)) => Some(
            div()
                .text_color(if matches!(t, Tool::Edit { .. }) {
                    colors::error()
                } else {
                    colors::text3()
                })
                .child("Failed")
                .into_any_element(),
        ),
        Some((true, _)) => None,
    };
    let counts = match t {
        Tool::Edit { changes } => {
            let (a, d) = tool::counts(changes);
            Some(
                div()
                    .flex()
                    .gap_1()
                    .child(div().text_color(colors::diff_add()).child(format!("+{a}")))
                    .child(div().text_color(colors::diff_del()).child(format!("-{d}"))),
            )
        }
        _ => None,
    };
    let shown = done.map_or(live, |(_, out)| out.as_str());
    let body = tool_body(&key, t, shown, open, 26., cx);
    let head = fold_head(
        (key, 0),
        open,
        tool::label(t).into(),
        Some(
            div()
                .flex()
                .gap(px(6.))
                .items_center()
                .flex_none()
                .children(counts)
                .children(state)
                .into_any_element(),
        ),
        cx,
        toggle,
    );
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(head)
        .children(body)
        .into_any_element()
}

/// A call's input, diffs and output under its head, while it's open or folding. Its fold id is
/// `(key, 0)`, the head's.
pub(super) fn tool_body(
    key: &SharedString,
    t: &Tool,
    shown: &str,
    open: bool,
    indent: f32,
    cx: &mut Context<TranscriptView>,
) -> Option<AnyElement> {
    let body_id: ElementId = (key.clone(), 0usize).into();
    if !open && !folding(cx, body_id.clone()) {
        return None;
    }
    let (asked, said) = (format!("{key}-in"), format!("{key}-out"));
    let diffs = match t {
        Tool::Edit { changes } => Some(crate::viewer::edits(changes, cx)),
        _ => None,
    };
    let input = tool::input(t).map(|i| tool::selectable(&asked, &i, cx));
    let output = (!shown.trim().is_empty()).then(|| tool::selectable(&said, shown, cx));
    Some(unfold(
        cx,
        body_id,
        open,
        div()
            .pl(px(indent))
            .flex()
            .flex_col()
            .gap(px(6.))
            .children(input)
            .children(diffs)
            .children(output),
    ))
}

/// The reply box: the prompt, and under it the same row as the composer's (bar.rs) with send or
/// stop on its right. Under the box, the folder and its branch.
fn composer(
    v: &TranscriptView,
    window: &mut Window,
    cx: &mut Context<TranscriptView>,
) -> AnyElement {
    if let Some(card) = &v.secret {
        return centered(
            column()
                .pb(px(12.))
                .children(super::approval::dock(v, cx))
                .child(card.render(v.agent(), window, cx)),
        )
        .into_any_element();
    }
    let running = v.model.running();
    let agent = v.launch.agent;
    let focused = v.input.focus_handle(cx).is_focused(window);
    let model_chip = model_menu::anchored_chip(
        &v.anchor,
        bar::model(
            "thread-model",
            agent,
            v.model_label(),
            v.model_spec().and_then(|s| model_menu::chip_detail(&s)),
        )
        .on_click(cx.listener(|v, e: &ClickEvent, window, cx| {
            // without a catalog there is no picker, and permission lives in its foot
            match v.model_spec() {
                Some(spec) => v.menu = Some(ModelMenu::open(&spec, window, cx)),
                None => v.perm_menu = Some(e.position()),
            }
            cx.notify();
        })),
    );
    // a live run with nothing typed can only be stopped; typed text steers it
    let action = if running && v.empty && v.images.is_empty() {
        widgets::stop("stop")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|v, _: &ClickEvent, _, cx| v.interrupt(cx)))
    } else {
        widgets::send("send", "arrow-up", !v.empty || !v.images.is_empty())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|v, _: &ClickEvent, _, cx| v.submit(false, cx)))
    };
    let pill = widgets::composer_box()
        .when(attach::held(), |d| {
            d.border_color(colors::accent())
                .bg(colors::accent().opacity(0.06))
        })
        .children(attach::peek(&v.images, v.peek))
        .children(super::cites::peek(v, window, cx))
        .when(!v.images.is_empty(), |d| {
            d.child(div().px(px(14.)).pt(px(12.)).child(attach::tray(
                "thread-img",
                &v.images,
                cx.listener(|_, path: &PathBuf, _, cx| {
                    cx.emit(TranscriptEvent::ShowMedia(path.clone()))
                }),
                cx.listener(|v, ix: &usize, _, cx| {
                    if *ix < v.images.len() {
                        v.images.remove(*ix);
                        attach::unmark(&v.input, *ix, cx);
                        v.keep_draft(cx);
                    }
                    cx.notify();
                }),
            )))
        })
        .child(bar::field(&v.input).min_h(px(70.)))
        .child(bar::bar(
            bar::attach("thread-attach")
                .on_click(cx.listener(|v, _: &ClickEvent, _, cx| v.pick_images(cx))),
            model_chip,
            [action.into_any_element()],
        ))
        .when(v.ultra && agent == hyprspace_proto::Agent::Claude, |d| {
            d.relative().child(super::ring::ring(
                widgets::BOX_RADIUS,
                focused && window.is_window_active(),
            ))
        });
    let foot = div()
        .mx(px(16.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .h(px(28.))
        .mt(px(2.))
        .px(px(12.))
        .text_size(px(11.5))
        .text_color(colors::text3())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .min_w_0()
                .child(icon("folder", 12., colors::text3()))
                .child(div().truncate().child(folder_name(v))),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .flex_none()
                .children(v.servers.iter().map(|server| {
                    let server = *server;
                    crate::workbench::server_link(&server).on_click(cx.listener(
                        move |_, e: &ClickEvent, _, cx| {
                            cx.emit(TranscriptEvent::Server(e.position(), server))
                        },
                    ))
                }))
                .children(v.branch.clone().map(|b| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .min_w_0()
                        .child(icon("git-branch", 12., colors::text3()))
                        .child(div().max_w(px(220.)).truncate().child(b))
                }))
                .children(v.model.context.map(context)),
        );
    let suggestions = v.suggest.open.as_ref().map(|open| {
        let view = cx.entity().downgrade();
        crate::suggest::render(open, false, move |ix, _, cx| {
            if let Some(v) = view.upgrade() {
                v.update(cx, |v, cx| v.take_suggestion(ix, cx));
            }
        })
    });
    let pill = div()
        .relative()
        .w_full()
        .when(v.suggest.open.is_some(), |d| d.key_context("Suggest"))
        .capture_action(cx.listener(|v, _: &crate::input::Up, window, cx| {
            if !v.queue.is_empty() && v.input.read(cx).text().is_empty() {
                v.edit_queued(v.queue.len() - 1, window, cx);
                cx.stop_propagation();
            }
        }))
        .on_action(cx.listener(TranscriptView::suggest_prev))
        .on_action(cx.listener(TranscriptView::suggest_next))
        .on_action(cx.listener(TranscriptView::suggest_accept))
        .on_action(cx.listener(TranscriptView::suggest_dismiss))
        .child(pill)
        .children(suggestions);
    let tasks = super::ask::progress(&v.model.items)
        .filter(|_| running)
        .map(|(done, total, now)| {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(12.))
                .pb(px(8.))
                .text_size(px(12.))
                .text_color(colors::text3())
                .child(icon("list-checks", 12., colors::text3()))
                .child(
                    div()
                        .flex_none()
                        .text_color(colors::text2())
                        .child(format!("Tasks {done} of {total}")),
                )
                .when(!now.is_empty(), |d| {
                    d.child("\u{b7}")
                        .child(div().min_w_0().truncate().child(now))
                })
        });
    let goal = v.model.goal.as_ref().map(|g| {
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(12.))
            .pb(px(8.))
            .text_size(px(12.))
            .text_color(colors::text3())
            .child(icon("compass", 12., colors::text3()))
            .child(div().flex_none().child("Goal"))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(colors::text2())
                    .child(g.objective.clone()),
            )
            .children(g.note.clone().map(|n| {
                div()
                    .flex_none()
                    .max_w(px(220.))
                    .truncate()
                    .text_size(px(11.5))
                    .child(n)
            }))
    });
    let sender = v
        .sender
        .as_ref()
        .filter(|s| s.waiting)
        .map(|s| super::from::bar(v, s, cx));
    centered(
        column()
            .pb(px(12.))
            .children(super::banner::provider(v, cx))
            .children(super::carry::chip(v, cx))
            .children(super::replying::chip(v, cx))
            .children(super::approval::dock(v, cx))
            .children(tray(v, cx))
            .children(goal)
            .children(tasks)
            .map(|d| match sender {
                Some(bar) => d.child(bar),
                None => d.child(pill).child(foot),
            }),
    )
    .into_any_element()
}

fn tray(v: &TranscriptView, cx: &mut Context<TranscriptView>) -> Option<AnyElement> {
    let held = !v.model.running();
    let small = |b: gpui::Stateful<Div>| b.h(px(24.)).px(px(9.)).text_size(px(12.));
    let line = |lead: AnyElement, text: String| {
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .min_h(px(40.))
            .py(px(6.))
            .child(lead)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .text_color(colors::text2())
                    .child(text),
            )
    };
    let mut rows: Vec<gpui::Stateful<Div>> = Vec::new();
    if let Some(at) = v.resume_at {
        let when = chrono::Local
            .timestamp_millis_opt(at as i64)
            .single()
            .map(|t| t.format("%-I:%M %p").to_string())
            .unwrap_or_default();
        rows.push(
            line(
                icon("clock", 14., colors::busy()).into_any_element(),
                format!(
                    "{} hit its usage limit. It continues at {when}.",
                    v.launch.agent.name()
                ),
            )
            .child(
                small(widgets::button("limit-now", "Continue now"))
                    .on_click(cx.listener(|v, _: &ClickEvent, _, cx| v.continue_now(cx))),
            )
            .child(
                small(widgets::button(
                    "limit-handoff",
                    format!(
                        "Continue in {}",
                        super::handoff::other(v.launch.agent).name()
                    ),
                ))
                .tooltip(widgets::tip(
                    "Start a thread with the other agent, carrying this conversation",
                ))
                .on_click(cx.listener(|v, _: &ClickEvent, _, cx| {
                    v.cancel_resume(cx);
                    v.hand_off(String::new(), cx)
                })),
            )
            .child(
                widgets::icon_button("limit-cancel", "x", widgets::SMALL)
                    .tooltip(widgets::tip("Don't continue"))
                    .on_click(cx.listener(|v, _: &ClickEvent, _, cx| v.cancel_resume(cx))),
            )
            .id("limit-row"),
        );
    }
    for (ix, task) in v.model.background.iter().enumerate() {
        let (glyph, kind) = match task.kind {
            TaskKind::Command => ("terminal", "Background command"),
            TaskKind::Monitor => ("gauge", "Monitor"),
            TaskKind::Subagent => ("bot", "Background subagent"),
            TaskKind::Other => ("zap", "Background task"),
        };
        let label = match task.label.trim() {
            "" => kind.to_string(),
            l => l.to_string(),
        };
        let (id, open) = (task.id.clone(), v.task_open.as_ref() == Some(&task.id));
        let toggle = task.id.clone();
        rows.push(
            line(icon(glyph, 14., colors::text3()).into_any_element(), label)
                .child(
                    div()
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(colors::text3())
                        .child(kind),
                )
                .child(icon(
                    if open { "chevron-up" } else { "chevron-down" },
                    12.,
                    colors::text3(),
                ))
                .child(
                    small(widgets::button(("task-stop", ix), "Stop"))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .tooltip(widgets::tip("Stop this task"))
                        .on_click(
                            cx.listener(move |v, _: &ClickEvent, _, cx| {
                                v.stop_task(id.clone(), cx)
                            }),
                        ),
                )
                .id(("task-row", ix))
                .cursor_pointer()
                .on_click(
                    cx.listener(move |v, _: &ClickEvent, _, cx| v.toggle_task(toggle.clone(), cx)),
                ),
        );
        if open {
            rows.push(super::background::panel(v, task, ix, cx));
        }
    }
    for (ix, p) in v.queue.iter().enumerate() {
        let text = p.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let text = if text.is_empty() {
            format!("{} image(s)", p.images.len())
        } else {
            text
        };
        let shown = SharedString::from(text.clone());
        let row = line(
            icon("list-checks", 14., colors::text3()).into_any_element(),
            text,
        )
        .child(
            small(widgets::button(("queue-edit", ix), "Edit"))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .tooltip(widgets::tip(
                    "Take it out of the queue and back into the box",
                ))
                .on_click(
                    cx.listener(move |v, _: &ClickEvent, window, cx| v.edit_queued(ix, window, cx)),
                ),
        )
        .child(
            small(widgets::button(
                ("queue-steer", ix),
                if held { "Send" } else { "Steer" },
            ))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .tooltip(widgets::tip(if held {
                "Send this now"
            } else {
                "Send this into the run now instead of after it"
            }))
            .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| v.steer(ix, cx))),
        )
        .child(
            widgets::icon_button(("queue-drop", ix), "x", widgets::SMALL)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .tooltip(widgets::tip("Remove from the queue"))
                .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| v.unqueue(ix, cx))),
        )
        .id(("queue-row", ix));
        rows.push(if v.queue.len() > 1 {
            row.on_drag(QueueDrag { ix, text: shown }, |d, grab, _, cx| {
                cx.new(|_| QueueGhost {
                    text: d.text.clone(),
                    grab,
                })
            })
            .drag_over::<QueueDrag>(|s, _, _, _| s.bg(colors::accent().opacity(0.1)))
            .on_drop(cx.listener(move |v, d: &QueueDrag, _, cx| v.move_queued(d.ix, ix, cx)))
        } else {
            row
        });
    }
    if rows.is_empty() {
        return None;
    }
    Some(
        div()
            .mx(px(12.))
            .px(px(12.))
            .rounded_t(px(12.))
            .bg(colors::ink(0.035))
            .children(
                rows.into_iter().enumerate().map(|(i, r)| {
                    r.when(i > 0, |d| d.border_t_1().border_color(colors::border1()))
                }),
            )
            .into_any_element(),
    )
}

struct QueueDrag {
    ix: usize,
    text: SharedString,
}

struct QueueGhost {
    text: SharedString,
    grab: gpui::Point<gpui::Pixels>,
}

impl gpui::Render for QueueGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .pl((self.grab.x - px(16.)).max(px(0.)))
            .pt((self.grab.y - px(14.)).max(px(0.)))
            .child(
                div()
                    .max_w(px(320.))
                    .px(px(10.))
                    .py(px(6.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(colors::border2())
                    .bg(colors::surface3())
                    .shadow(colors::shadow())
                    .text_size(px(13.))
                    .text_color(colors::text1())
                    .truncate()
                    .child(self.text.clone()),
            )
    }
}

/// How full the context window is, as a ring and a percent the way zeron shows it under its
/// composer. It warms as the window fills, since a full one makes the CLI compact.
fn context((used, window): (u64, u64)) -> AnyElement {
    let pct = (used as f32 / window.max(1) as f32 * 100.).clamp(0., 100.);
    let color = match pct {
        p if p >= 90. => colors::error(),
        p if p >= 75. => colors::busy(),
        _ => colors::text2(),
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(5.))
        .child(crate::usage::ring(pct, color))
        .child(format!("{}% context", pct.round()))
        .into_any_element()
}

pub(super) fn permission_menu(
    v: &TranscriptView,
    window: &mut Window,
    cx: &mut Context<TranscriptView>,
) -> Option<AnyElement> {
    let at = v.perm_menu?;
    let rows = div().w(px(300.)).flex().flex_col().gap(px(1.)).children(
        crate::composer::pickers::MODES
            .into_iter()
            .enumerate()
            .map(|(i, mode)| {
                crate::composer::pickers::permission_row(
                    ("thread-perm", i),
                    mode,
                    mode == v.launch.permission,
                )
                .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| v.pick_permission(mode, cx)))
            }),
    );
    let close = cx.listener(|v, _: &(), _, cx| {
        v.perm_menu = None;
        cx.notify();
    });
    Some(widgets::popup_with_note(
        at,
        widgets::Open::Up,
        window,
        move |w, cx| close(&(), w, cx),
        rows,
        "Switching keeps this conversation.",
    ))
}

fn model_menu(
    v: &TranscriptView,
    window: &mut Window,
    cx: &mut Context<TranscriptView>,
) -> Option<AnyElement> {
    let spec = v.model_spec()?;
    let menu = v.menu.as_ref()?;
    model_menu::render(menu, &spec, &v.anchor, window, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_chat_keeps_a_short_rail() {
        assert_eq!(fit_ticks(5, 800.), 5);
        assert_eq!(fit_ticks(300, 800.), MOST_TICKS);
        assert_eq!(fit_ticks(300, 160.), 20);
        assert_eq!(fit_ticks(300, 4.), 2);
    }
}
