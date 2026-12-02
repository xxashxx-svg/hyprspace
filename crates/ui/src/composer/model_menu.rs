// The picker both prompt boxes open from their model chip: the composer's, for the next thread,
// and a thread's own. T3 Code's, nearly as is: a rail of agents on the left when more than one is
// installed, the models under a search box, the picked model's reasoning levels on the right
// (effort.rs), and along the foot the speed, the 1M window and the permission. The highlight
// glides between rows, the list eases along under the wheel as the sidebar does, and the menu
// eases in. Arrows move, Enter picks, Ctrl and a digit picks that row, Esc closes, and typing
// searches the models.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use gpui::{
    AnyElement, Bounds, BoxShadow, ClickEvent, Context, DispatchPhase, Div, Entity, Focusable,
    FontWeight, HitboxBehavior, Hsla, IntoElement, MouseMoveEvent, Pixels, Point, ScrollHandle,
    ScrollWheelEvent, SharedString, Stateful, Subscription, Window, canvas, div, point, prelude::*,
};
use hyprspace_proto::{Agent, Permission};

use super::effort;
use super::pickers::{effort_label, permission_icon, permission_label};
use crate::assets::{icon, mark};
use crate::input::{Down, InputEvent, TextInput, Up};
use crate::slide::Glide;
use crate::zoom::px;
use crate::{colors, widgets};

pub(super) const ROW: f32 = 32.;
const GAP: f32 = 2.;
const LIST_TOP: f32 = 10.;
const BODY: f32 = 346.;
const RAIL: f32 = 44.;
const MODELS: f32 = 316.;
const TALL: f32 = 420.;
/// The wheel's easing, the sidebar's: a line's travel, and the time constant it settles in.
const LINE: f32 = 20.;
const EASE: f32 = 0.06;

pub struct Model {
    pub agent: Agent,
    pub id: String,
    pub label: String,
    pub note: Option<String>,
}

/// What the menus offer and what is picked now.
pub struct Spec {
    pub models: Vec<Model>,
    pub agent: Agent,
    pub model: String,
    pub effort: String,
    pub efforts: Vec<String>,
    /// What the default effort comes to for the picked model, when the catalog says.
    pub default_effort: Option<String>,
    /// Whether the picked model is on its 1M window, when it can be. None: it has one window.
    pub long: Option<bool>,
    pub fast: Option<bool>,
    pub permission: Permission,
    /// More models the next message also goes to, each a thread of its own. Shift+click adds or
    /// drops one when `multi`.
    pub also: Vec<(Agent, String)>,
    pub multi: bool,
    /// A line at the bottom on what a change does.
    pub foot: Option<&'static str>,
}

pub enum Choice {
    Model(Agent, String),
    /// Adds the model as another the next message goes to, or drops it.
    Also(Agent, String),
    Effort(String),
    /// The 1M context window on or off.
    Long(bool),
    Fast(bool),
}

/// The view a menu belongs to. Its focus handle is the prompt's, which gets the keyboard back
/// when the menu closes.
pub trait Host: Focusable + Sized + 'static {
    fn model_spec(&self) -> Option<Spec>;
    fn model_menu(&mut self) -> &mut Option<ModelMenu>;
    fn choose(&mut self, choice: Choice, cx: &mut Context<Self>);
    fn open_permission(&mut self, at: Point<Pixels>, cx: &mut Context<Self>);
}

/// Where a chip was last painted, so its menu opens from it.
pub type Anchor = Rc<Cell<Option<Bounds<Pixels>>>>;

/// Wraps a chip so `anchor` follows it.
pub fn anchored_chip(anchor: &Anchor, chip: impl IntoElement) -> gpui::Div {
    let anchor = anchor.clone();
    div()
        .min_w_0()
        .on_children_prepainted(move |b, _, _| anchor.set(b.first().copied()))
        .child(chip)
}

pub fn chip_detail(spec: &Spec) -> Option<String> {
    let level = match (spec.effort.as_str(), &spec.default_effort) {
        ("", Some(d)) => effort_label(d),
        (e, _) => effort_label(e),
    };
    let parts: Vec<String> = [
        Some(level).filter(|l| !l.is_empty() && !spec.efforts.is_empty()),
        (spec.long == Some(true)).then(|| "1M".into()),
        (spec.fast == Some(true)).then(|| "Fast".into()),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// Counts openings, so each one eases in afresh.
static OPENED: AtomicUsize = AtomicUsize::new(0);

/// The open menu.
pub struct ModelMenu {
    search: Entity<TextInput>,
    _search: Subscription,
    scroll: ScrollHandle,
    /// The row the arrows or the mouse are on.
    hi: usize,
    query: String,
    /// The agent the rail narrows the models to, or all of them.
    rail: Option<Agent>,
    more: bool,
    /// This opening's number, so each opening eases in afresh.
    opened: usize,
    glide: Glide,
    rail_glide: Glide,
    /// Wheel travel not scrolled yet, positive toward the end, and when the last step went.
    wheel: Rc<Cell<f32>>,
    stepped: Cell<Option<Instant>>,
}

impl ModelMenu {
    pub fn open<H: Host>(spec: &Spec, window: &mut Window, cx: &mut Context<H>) -> Self {
        let search = cx.new(|cx| TextInput::new("Search models...", false, cx));
        let sub = cx.subscribe_in(&search, window, searched::<H>);
        let more = spec
            .models
            .iter()
            .any(|m| is_pick(spec, m) && is_legacy(spec, m));
        let m = Self {
            search,
            _search: sub,
            scroll: ScrollHandle::new(),
            hi: shown(spec, "", None, more)
                .iter()
                .position(|m| is_pick(spec, m))
                .unwrap_or(0),
            query: String::new(),
            rail: None,
            more,
            opened: OPENED.fetch_add(1, Ordering::Relaxed),
            glide: Glide::default(),
            rail_glide: Glide::default(),
            wheel: Rc::default(),
            stepped: Cell::new(None),
        };
        window.focus(&m.search.focus_handle(cx), cx);
        m
    }

    /// One frame of easing the list toward where the wheel sent it. GPUI's offset runs
    /// negative as the list scrolls down.
    fn ease(&self, window: &mut Window) {
        let left = self.wheel.get();
        if left == 0. {
            self.stepped.set(None);
            return;
        }
        let now = Instant::now();
        let dt = self
            .stepped
            .replace(Some(now))
            .map_or(1. / 120., |t| (now - t).as_secs_f32().min(0.05));
        let step = if left.abs() < 0.5 {
            left
        } else {
            left * (1. - (-dt / EASE).exp())
        };
        let at = self.scroll.offset();
        let max = self.scroll.max_offset().y;
        let y = (at.y - gpui::px(step)).clamp(-max, px(0.));
        self.scroll.set_offset(point(at.x, y));
        // an end reached drops what is left, so the next turn of the wheel answers at once
        let stuck = y == -max || y == px(0.);
        self.wheel.set(if stuck { 0. } else { left - step });
        window.request_animation_frame();
    }
}

/// Takes the wheel over the list before the list sees it, so it can be eased.
fn wheel<H: Host>(m: &ModelMenu, cx: &mut Context<H>) -> AnyElement {
    let pending = m.wheel.clone();
    let view = cx.weak_entity();
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || !hitbox.is_hovered(window) {
                    return;
                }
                let dy = e.delta.pixel_delta(px(LINE)).y;
                pending.set(pending.get() - f32::from(dy));
                cx.stop_propagation();
                let _ = view.update(cx, |_, cx| cx.notify());
            });
        },
    )
    .absolute()
    .size_full()
    .into_any_element()
}

/// The models on the rail's agent whose name (or agent) has every word of `query`, each agent's
/// legacy ones last and left out while folded, unless a search is looking for them.
fn shown<'a>(spec: &'a Spec, query: &str, rail: Option<Agent>, legacy: bool) -> Vec<&'a Model> {
    let q = query.to_lowercase();
    let all = agents(spec);
    let mut out: Vec<&Model> = spec
        .models
        .iter()
        .filter(|m| rail.is_none_or(|a| a == m.agent))
        .filter(|m| legacy || !q.is_empty() || !is_legacy(spec, m))
        .filter(|m| {
            let hay = format!("{} {}", m.label, m.agent.name()).to_lowercase();
            q.split_whitespace().all(|w| hay.contains(w))
        })
        .collect();
    out.sort_by_key(|m| (all.iter().position(|&a| a == m.agent), is_legacy(spec, m)));
    out
}

/// A model's name without its version: "Opus 5.5" is Opus, "GPT-5.6-Terra" is GPT Terra.
fn family(label: &str) -> String {
    label
        .split(|c: char| c.is_whitespace() || c == '-')
        .filter(|w| !w.is_empty() && !w.chars().any(|c| c.is_ascii_digit()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether a newer model of the same family comes before `model`. The catalogs list newest
/// first.
fn is_legacy(spec: &Spec, model: &Model) -> bool {
    if model
        .note
        .as_deref()
        .is_some_and(|n| n.starts_with("Older") || n.starts_with("Legacy"))
    {
        return true;
    }
    let f = family(&model.label);
    spec.models
        .iter()
        .take_while(|m| !std::ptr::eq(*m, model))
        .any(|m| m.agent == model.agent && family(&m.label) == f)
}

/// Whether `model` is the one picked now, whichever window it's on.
fn is_pick(spec: &Spec, model: &Model) -> bool {
    model.agent == spec.agent && model.id == crate::models::windowed(&spec.model, false)
}

/// The agents in the order the list has them.
fn agents(spec: &Spec) -> Vec<Agent> {
    let mut out: Vec<Agent> = Vec::new();
    for m in &spec.models {
        if !out.contains(&m.agent) {
            out.push(m.agent);
        }
    }
    out
}

pub(super) fn close<H: Host>(h: &mut H, window: &mut Window, cx: &mut Context<H>) {
    *h.model_menu() = None;
    window.focus(&h.focus_handle(cx), cx);
    cx.notify();
}

fn pick<H: Host>(h: &mut H, agent: Agent, id: String, window: &mut Window, cx: &mut Context<H>) {
    close(h, window, cx);
    h.choose(Choice::Model(agent, id), cx);
}

// Ctrl+digit is the sidebar's Jump binding, which reaches an action listener before any key-down
fn jump<H: Host>(h: &mut H, a: &crate::sidebar::Jump, window: &mut Window, cx: &mut Context<H>) {
    let (Some(spec), Some(m)) = (h.model_spec(), h.model_menu()) else {
        return;
    };
    if let Some(x) = shown(&spec, &m.query, m.rail, m.more).get(a.0) {
        let (agent, id) = (x.agent, x.id.clone());
        pick(h, agent, id, window, cx);
    }
}

fn searched<H: Host>(
    h: &mut H,
    input: &Entity<TextInput>,
    e: &InputEvent,
    window: &mut Window,
    cx: &mut Context<H>,
) {
    match e {
        InputEvent::Changed => {
            let query = input.read(cx).text().to_string();
            if let Some(m) = h.model_menu() {
                m.query = query;
                m.hi = 0;
                m.scroll.scroll_to_item(1);
            }
            cx.notify();
        }
        InputEvent::Submit => {
            let Some(spec) = h.model_spec() else {
                return;
            };
            let Some(m) = h.model_menu() else {
                return;
            };
            if let Some(x) = shown(&spec, &m.query, m.rail, m.more).get(m.hi) {
                let (agent, id) = (x.agent, x.id.clone());
                pick(h, agent, id, window, cx);
            }
        }
        InputEvent::Cancel => close(h, window, cx),
        _ => {}
    }
}

fn step<H: Host>(h: &mut H, down: bool, cx: &mut Context<H>) {
    let Some(spec) = h.model_spec() else {
        return;
    };
    let Some(m) = h.model_menu() else {
        return;
    };
    let last = shown(&spec, &m.query, m.rail, m.more)
        .len()
        .saturating_sub(1);
    m.hi = if down {
        (m.hi + 1).min(last)
    } else {
        m.hi.saturating_sub(1)
    };
    // the highlight is the list's first child
    m.scroll.scroll_to_item(m.hi + 1);
    cx.stop_propagation();
    cx.notify();
}

pub(super) fn badge(text: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .px(px(6.))
        .py(px(1.))
        .rounded_full()
        .bg(colors::ink(0.06))
        .text_size(px(10.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors::text3())
        .child(text.into())
}

pub(super) fn wash() -> Hsla {
    colors::ink(0.012)
}

pub(super) fn hairline() -> Hsla {
    colors::ink(0.056)
}

pub(super) fn heading(row: Div, rule: Hsla) -> Div {
    div().flex_none().px(px(12.)).pt(px(10.)).child(
        row.flex()
            .items_center()
            .gap(px(8.))
            .h(px(33.))
            .pb(px(6.))
            .border_b_1()
            .border_color(rule),
    )
}

fn lift() -> Vec<BoxShadow> {
    let mut out = colors::shadow();
    for s in &mut out {
        s.offset = point(px(0.), px(18.));
        s.blur_radius = px(44.);
        s.spread_radius = px(-18.);
    }
    if colors::theme().dark {
        out.push(BoxShadow {
            color: colors::ink(0.06),
            offset: point(px(0.), px(1.)),
            blur_radius: px(0.),
            spread_radius: px(0.),
            inset: true,
        });
    }
    out
}

/// The open menu over its chip, or nothing before the chip has been painted once.
pub fn render<H: Host>(
    m: &ModelMenu,
    spec: &Spec,
    anchor: &Anchor,
    window: &mut Window,
    cx: &mut Context<H>,
) -> Option<AnyElement> {
    let chip = anchor.get()?;
    m.ease(window);
    let rail = rail(m, spec, cx);
    let reasoning = effort::column(spec, cx);
    let mut width = MODELS;
    if rail.is_some() {
        width += RAIL;
    }
    if reasoning.is_some() {
        width += effort::WIDTH;
    }
    let multi = spec
        .multi
        .then_some("Shift+click a model to also run this message on it, in a thread of its own.");
    let note = spec.foot.or(multi).map(|line| {
        div()
            .px(px(12.))
            .py(px(8.))
            .border_t_1()
            .border_color(hairline())
            .text_size(px(12.))
            .text_color(colors::text3())
            .child(line)
    });
    let frame = div()
        .id("model-menu")
        .capture_action(cx.listener(|h: &mut H, _: &Up, _, cx| step(h, false, cx)))
        .capture_action(cx.listener(|h: &mut H, _: &Down, _, cx| step(h, true, cx)))
        .on_action(cx.listener(jump::<H>))
        .w(px(width))
        .flex()
        .flex_col()
        .rounded(px(10.))
        .border_1()
        .border_color(colors::ink(0.1))
        .bg(colors::surface2().opacity(0.97))
        .shadow(lift())
        .overflow_hidden()
        .text_size(px(14.))
        .text_color(colors::text1())
        .child(
            div()
                .flex()
                .h(px(BODY))
                .children(rail)
                .child(models(m, spec, cx))
                .children(reasoning),
        )
        .children(note)
        .child(foot(spec, cx));
    // under the chip where it fits, as on the new-thread screen, so it covers neither the
    // heading nor the text; over it under a thread, where the box sits at the window's foot
    let below = window.viewport_size().height - chip.bottom() >= px(TALL + 16.);
    // slides a few pixels into place, away from its chip, as it fades in
    let from = if below { -8. } else { 8. };
    let frame = crate::slide::ease_in(frame, ("model-menu-open", m.opened), 160, move |d, t| {
        d.opacity(t).top(px(from * (1. - t)))
    });
    let dismiss = cx.listener(|h: &mut H, _: &(), window, cx| close(h, window, cx));
    Some(widgets::by_chip(
        chip,
        below,
        window,
        move |w, cx| dismiss(&(), w, cx),
        frame,
    ))
}

fn rail<H: Host>(m: &ModelMenu, spec: &Spec, cx: &mut Context<H>) -> Option<Div> {
    let all = agents(spec);
    if all.len() < 2 {
        return None;
    }
    let button = |id: &'static str, n: usize| {
        div()
            .id((id, n))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(36.))
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|s| s.bg(colors::ink(0.1)))
    };
    let choose = |agent: Option<Agent>| {
        cx.listener(move |h: &mut H, _: &ClickEvent, _, cx| {
            if let Some(m) = h.model_menu() {
                m.rail = agent;
                m.hi = 0;
                m.scroll.scroll_to_item(0);
            }
            cx.notify();
        })
    };
    // the all button, then a rule, then one button per agent, each 36 tall with 4 between
    let top = match m.rail.and_then(|a| all.iter().position(|&x| x == a)) {
        None => 4.,
        Some(k) => 4. + 36. + 4. + 1. + 4. + k as f32 * 40.,
    };
    let spot = m.rail_glide.toward(top + 8.).apply(
        "rail-spot",
        div()
            .absolute()
            .right(px(4.))
            .w(px(3.))
            .h(px(20.))
            .rounded_full()
            .bg(colors::text3()),
        |d, y| d.top(px(y)),
    );
    Some(
        div()
            .relative()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(4.))
            .w(px(RAIL))
            .h_full()
            .p(px(4.))
            .bg(colors::ink(0.009))
            .border_r_1()
            .border_color(hairline())
            .child(
                button("rail-all", 0)
                    .child(icon("layout-grid", 18., colors::text1()))
                    .on_click(choose(None)),
            )
            .child(div().flex_none().h(px(1.)).bg(hairline()))
            .children(all.iter().enumerate().map(|(n, &agent)| {
                button("rail", n)
                    .child(mark(agent, 20., colors::brand(agent).0))
                    .on_click(choose(Some(agent)))
            }))
            .child(spot),
    )
}

fn models<H: Host>(m: &ModelMenu, spec: &Spec, cx: &mut Context<H>) -> AnyElement {
    let search = heading(
        div()
            .child(icon("search", 16., colors::text3().opacity(0.55)))
            .child(div().flex_1().min_w_0().child(m.search.clone())),
        colors::link(),
    );
    let shown = shown(spec, &m.query, m.rail, m.more);
    let rows = shown.iter().enumerate().map(|(i, model)| {
        let (agent, id) = (model.agent, model.id.clone());
        let also = spec
            .also
            .iter()
            .any(|(a, m)| *a == model.agent && *m == model.id);
        let multi = spec.multi;
        model_row(i, model, is_pick(spec, model) || also)
            .on_mouse_move(cx.listener(move |h: &mut H, _: &MouseMoveEvent, _, cx| {
                if let Some(m) = h.model_menu()
                    && m.hi != i
                {
                    m.hi = i;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |h: &mut H, e: &ClickEvent, window, cx| {
                if multi && e.modifiers().shift {
                    h.choose(Choice::Also(agent, id.clone()), cx);
                } else {
                    pick(h, agent, id.clone(), window, cx)
                }
            }))
    });
    let older = m.query.is_empty()
        && spec
            .models
            .iter()
            .any(|x| m.rail.is_none_or(|a| a == x.agent) && is_legacy(spec, x));
    let more = older.then(|| {
        div()
            .id("model-more")
            .flex_none()
            .h(px(ROW))
            .flex()
            .items_center()
            .px(px(8.))
            .rounded(px(4.))
            .cursor_pointer()
            .text_color(colors::text3())
            .hover(|s| s.bg(colors::ink(0.09)).text_color(colors::text1()))
            .child(if m.more { "Show less" } else { "Show more" })
            .on_click(cx.listener(|h: &mut H, _: &ClickEvent, _, cx| {
                if let Some(m) = h.model_menu() {
                    m.more = !m.more;
                    m.hi = 0;
                }
                cx.notify();
            }))
    });
    let highlight = match (m.hi < shown.len()).then_some(m.hi) {
        Some(i) => m.glide.toward(LIST_TOP + i as f32 * (ROW + GAP)).apply(
            "model-hi",
            div()
                .absolute()
                .left(px(8.))
                .right(px(8.))
                .h(px(ROW))
                .rounded(px(4.))
                .bg(colors::ink(0.09)),
            |d, y| d.top(px(y)),
        ),
        None => div().into_any_element(),
    };
    let empty = shown.is_empty();
    let list = div()
        .id("model-menu-list")
        .track_scroll(&m.scroll)
        .relative()
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(GAP))
        .px(px(8.))
        .pt(px(LIST_TOP))
        .pb(px(6.))
        .child(highlight)
        .children(rows)
        .children(more)
        .when(empty, |d| {
            d.child(
                div()
                    .px(px(8.))
                    .py(px(6.))
                    .text_color(colors::text3())
                    .child("No model matches."),
            )
        });
    div()
        .w(px(MODELS))
        .flex_none()
        .h_full()
        .flex()
        .flex_col()
        .bg(wash())
        .child(search)
        .child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(list)
                .child(wheel(m, cx)),
        )
        .into_any_element()
}

fn model_row(i: usize, model: &Model, on: bool) -> Stateful<Div> {
    let note = model.note.as_deref().filter(|n| short(n));
    let keys = (i < 9).then(|| {
        let n = i + 1;
        if cfg!(target_os = "macos") {
            format!("\u{2318}{n}")
        } else {
            format!("Ctrl+{n}")
        }
    });
    div()
        .id(("model-row", i))
        .flex_none()
        .h(px(ROW))
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(8.))
        .rounded(px(4.))
        .cursor_pointer()
        .child(mark(model.agent, 16., colors::brand(model.agent).0))
        .child(div().min_w_0().truncate().child(model.label.clone()))
        .children(note.map(|n| badge(n.to_string())))
        .when(on, |d| d.child(icon("check", 14., colors::text3())))
        .child(div().flex_1())
        .children(keys.map(|k| {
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
                .child(k)
        }))
}

/// Whether a model's note fits beside its name as a badge. The catalog's own notes do
/// ("Fastest"); the sentences Codex's model cache carries would only show cut off.
fn short(note: &str) -> bool {
    note.chars().count() <= 14
}

fn foot<H: Host>(spec: &Spec, cx: &mut Context<H>) -> Div {
    let set = |choice: fn(bool) -> Choice, value: bool| {
        cx.listener(move |h: &mut H, _: &ClickEvent, _, cx| {
            h.choose(choice(value), cx);
            cx.notify();
        })
    };
    let segment = |id: &'static str, on: bool| {
        div()
            .id(id)
            .flex()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .h(px(24.))
            .px(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .text_color(if on { colors::text1() } else { colors::text3() })
            .when(on, |d| d.bg(colors::ink(0.08)))
            .hover(|s| s.text_color(colors::text1()))
    };
    let group = || {
        div()
            .flex()
            .items_center()
            .p(px(2.))
            .rounded(px(8.))
            .bg(colors::ink(0.044))
    };
    let speed = spec.fast.map(|fast| {
        let lit = if fast {
            colors::text1()
        } else {
            colors::text3()
        };
        group()
            .child(
                segment("speed-standard", !fast)
                    .child("Standard")
                    .on_click(set(Choice::Fast, false)),
            )
            .child(
                segment("speed-fast", fast)
                    .child(icon("zap", 12., lit))
                    .child("Fast")
                    .tooltip(widgets::tip("Fast uses usage credits, not your plan."))
                    .on_click(set(Choice::Fast, true)),
            )
    });
    let long = spec.long.map(|on| {
        group().child(
            segment("window-long", on)
                .child("1M context")
                .tooltip(widgets::tip("The model's 1M context window"))
                .on_click(set(Choice::Long, !on)),
        )
    });
    let p = spec.permission;
    let permission = div()
        .id("menu-permission")
        .flex()
        .items_center()
        .gap(px(6.))
        .h(px(28.))
        .px(px(8.))
        .rounded(px(6.))
        .cursor_pointer()
        .text_color(colors::text3())
        .hover(|s| s.bg(colors::ink(0.09)).text_color(colors::text1()))
        .child(icon(permission_icon(p), 14., colors::text3()))
        .child(permission_label(p))
        .child(icon("chevron-up", 12., colors::text3()))
        .on_click(cx.listener(|h: &mut H, e: &ClickEvent, window, cx| {
            let at = e.position();
            close(h, window, cx);
            h.open_permission(at, cx);
        }));
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .px(px(12.))
        .py(px(8.))
        .border_t_1()
        .border_color(hairline())
        .bg(wash())
        .text_size(px(12.))
        .children(speed)
        .children(long)
        .child(div().flex_1())
        .child(permission)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::composer) fn spec() -> Spec {
        let m = |agent, id: &str, label: &str| Model {
            agent,
            id: id.into(),
            label: label.into(),
            note: None,
        };
        Spec {
            models: vec![
                m(Agent::Claude, "", "Default"),
                m(Agent::Claude, "claude-opus-5-5", "Opus 5.5"),
                m(Agent::Claude, "claude-haiku-4-5", "Haiku 4.5"),
                m(Agent::Codex, "gpt-5.5", "GPT-5.5"),
            ],
            agent: Agent::Claude,
            model: "claude-opus-5-5[1m]".into(),
            effort: String::new(),
            efforts: vec!["low".into(), "high".into()],
            default_effort: Some("high".into()),
            long: Some(true),
            fast: None,
            permission: Permission::Ask,
            also: Vec::new(),
            multi: false,
            foot: None,
        }
    }

    #[test]
    fn the_rail_and_the_search_narrow_the_models() {
        let s = spec();
        assert_eq!(shown(&s, "", None, false).len(), 4);
        assert_eq!(shown(&s, "", Some(Agent::Codex), false).len(), 1);
        assert_eq!(shown(&s, "OPUS", None, false)[0].id, "claude-opus-5-5");
        assert!(shown(&s, "opus", Some(Agent::Codex), false).is_empty());
        assert_eq!(agents(&s), [Agent::Claude, Agent::Codex]);
    }

    #[test]
    fn older_models_fold_under_legacy() {
        let mut s = spec();
        let m = |id: &str, label: &str| Model {
            agent: Agent::Claude,
            id: id.into(),
            label: label.into(),
            note: None,
        };
        s.models.insert(2, m("claude-opus-5", "Opus 5"));
        s.models.insert(3, m("claude-haiku-5-5", "Haiku 5.5"));
        let ids = |v: Vec<&Model>| v.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
        assert_eq!(
            ids(shown(&s, "", None, false)),
            ["", "claude-opus-5-5", "claude-haiku-5-5", "gpt-5.5"]
        );
        assert_eq!(
            ids(shown(&s, "", None, true)),
            [
                "",
                "claude-opus-5-5",
                "claude-haiku-5-5",
                "claude-opus-5",
                "claude-haiku-4-5",
                "gpt-5.5"
            ]
        );
        assert_eq!(ids(shown(&s, "opus", None, false)).len(), 2);
        assert_eq!(family("GPT-5.6-Terra"), "GPT Terra");
        assert_eq!(family("GPT-6-Luna"), family("GPT-5.6-Luna"));
        s.models.push(Model {
            agent: Agent::Codex,
            id: "gpt-5.6-terra".into(),
            label: "GPT-5.6-Terra".into(),
            note: Some("Older balanced model for straightforward work.".into()),
        });
        assert!(is_legacy(&s, s.models.last().unwrap()));
    }

    #[test]
    fn a_long_window_model_is_still_the_pick() {
        let s = spec();
        assert!(is_pick(&s, &s.models[1]));
        assert!(!is_pick(&s, &s.models[0]));
        assert_eq!(chip_detail(&s).as_deref(), Some("High · 1M"));
        let plain = Spec {
            efforts: Vec::new(),
            long: Some(false),
            ..spec()
        };
        assert_eq!(chip_detail(&plain), None);
    }
}
