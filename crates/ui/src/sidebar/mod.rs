// The sidebar: a search box, a space filter and a New thread button on top, then every thread at
// work as one list, after T3 Code's: each row carries its project as a colored tag with the
// project's name, so a space needs no header of its own. Snoozed and Settled sit at the bottom as
// shelves, and Settings at the foot. Right-click a thread for its menu; drag the right edge to
// resize. The drag handle follows zeron's shell (MIT, see THIRD_PARTY_NOTICES.md).
//
// It is a view of its own, cached, so a frame that only changes a terminal reuses its layout. Its
// rows are a virtual list: only the ones on screen are laid out, which is what keeps scrolling
// smooth with dozens of threads. The wheel eases the list along instead of jumping a notch at a
// time, the way the Tauri app's webview scrolled. A thread that joins the list grows in from
// nothing as it fades in, after T3 Code's, so the rows under it glide down instead of jumping.

mod card;
mod child;
mod draft;
mod drag;
mod filter;
mod icon;
mod icon_picker;
mod jump;
mod keys;
mod row;
mod select;
mod working;
pub(crate) use icon::Look;
pub(crate) use icon_picker::IconPicker;
pub(crate) use jump::{Hold, Jump, NextWaiting, bind_keys};
pub(crate) use row::tag;
pub(crate) use select::{Sweep, Verb, verb_badge};

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, ClickEvent, Context, DispatchPhase, DragMoveEvent, Entity, ExternalPaths,
    Focusable, FontWeight, HitboxBehavior, IntoElement, ListAlignment, ListOffset, ListState,
    MouseButton, MouseDownEvent, Pixels, ScrollWheelEvent, Subscription, Transformation,
    WeakEntity, Window, canvas, div, img, linear_color_stop, linear_gradient, list, percentage,
    prelude::*,
};
use hyprspace_proto::{Space, Thread};
use hyprspace_theme::MONO;

use crate::assets::icon;
use crate::colors;
use crate::pace::Looping;
use crate::palette::TogglePalette;
use crate::root::{MenuItems, Root, Screen, SidebarDrag};
use crate::slide::{animations, ease_out};
use crate::time::now_ms;
use crate::update::Phase;
use crate::widgets::{self, tip_text};
use crate::workbench::PaneDrag;
use crate::zoom::px;

pub const MIN_WIDTH: f32 = 200.;
pub const MAX_WIDTH: f32 = 480.;
/// Rows laid out past each edge of the list, so a quick scroll doesn't show them arriving.
const OVERDRAW: f32 = 240.;
/// Rows sit this far in from the sidebar's edges.
const EDGE: f32 = 8.;
/// How fast an eased scroll settles: each frame covers this share of what is left per second's
/// worth of time constant. About 60 ms, the feel of a browser's smooth scrolling.
const EASE: f32 = 0.06;
/// A wheel line's worth of travel.
const LINE: f32 = 20.;
/// While a row is dragged, the list scrolls when the pointer is this close to its top or bottom,
/// up to this many pixels a frame, faster nearer the edge.
const EDGE_ZONE: f32 = 56.;
const EDGE_SPEED: f32 = 14.;
const FADE: f32 = 20.;
/// How long a row that joins the list takes to grow in, T3 Code's 150 ms.
const ARRIVE: Duration = Duration::from_millis(150);
/// More rows than this joining at once, like a search cleared, just appear.
const MAX_ARRIVALS: usize = 40;
const MOVE: Duration = Duration::from_millis(240);
const MAX_MOVES: usize = 3;
pub(crate) const SETTLED_PAGE: usize = 10;
const SETTLED_MORE: usize = 25;

/// How far the list scrolls this frame for a drag at `y` in a list spanning `top..bottom`:
/// negative up, positive down, nothing away from the edges.
fn edge_scroll(y: f32, top: f32, bottom: f32) -> f32 {
    if y < top + EDGE_ZONE {
        -EDGE_SPEED * (1. - ((y - top) / EDGE_ZONE).clamp(0., 1.))
    } else if y > bottom - EDGE_ZONE {
        EDGE_SPEED * (1. - ((bottom - y) / EDGE_ZONE).clamp(0., 1.))
    } else {
        0.
    }
}

/// One line of the sidebar's list.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Item {
    Draft(u64),
    /// A settled or snoozed thread with a message typed and not sent.
    ThreadDraft(u64),
    /// The line under the drafts.
    Rule,
    /// A thread at work.
    Thread(u64),
    /// A thread on the Working shelf, drawn like one at work.
    Working(u64),
    /// A thread on the Snoozed or Settled shelf.
    Shelved(u64),
    /// Room above the list, between shelves, or at the end.
    Gap(u8),
    /// The threads whose agents are working, with the Working shelf switched on.
    WorkingShelf {
        count: usize,
        open: bool,
    },
    /// The snoozed threads of every space.
    Snoozed {
        count: usize,
        open: bool,
    },
    /// The settled threads of every space.
    Settled {
        count: usize,
        open: bool,
    },
    /// Nothing to list: no threads yet, or a search with no hits.
    Nothing {
        searching: bool,
    },
    Fill,
    More(usize),
    Marker(&'static str),
    PinZone,
}

impl Item {
    /// The same row, whatever it shows: a shelf that opens or shuts stays where it is, and only
    /// the rows that come or go are spliced.
    fn same(&self, other: &Item) -> bool {
        match (self, other) {
            (Item::WorkingShelf { .. }, Item::WorkingShelf { .. }) => true,
            (Item::Snoozed { .. }, Item::Snoozed { .. }) => true,
            (Item::Settled { .. }, Item::Settled { .. }) => true,
            (Item::Nothing { .. }, Item::Nothing { .. }) => true,
            (Item::More(_), Item::More(_)) => true,
            (a, b) => a == b,
        }
    }
}

/// The range of `old` that differs from `new`, and how many items replace it. Splicing only that
/// keeps the scroll where it was when a space folds or a thread arrives.
fn changed(old: &[Item], new: &[Item]) -> (Range<usize>, usize) {
    let head = old.iter().zip(new).take_while(|(a, b)| a.same(b)).count();
    let tail = old[head..]
        .iter()
        .rev()
        .zip(new[head..].iter().rev())
        .take_while(|(a, b)| a.same(b))
        .count();
    (head..old.len() - tail, new.len() - head - tail)
}

fn moved(old: &[Item], new: &[Item]) -> Vec<u64> {
    let ids = |l: &[Item]| -> Vec<u64> {
        l.iter()
            .filter_map(|i| match i {
                Item::Thread(id) => Some(*id),
                _ => None,
            })
            .collect()
    };
    let before: HashMap<u64, usize> = ids(old)
        .into_iter()
        .enumerate()
        .map(|(i, id)| (id, i))
        .collect();
    let seq: Vec<(u64, usize)> = ids(new)
        .into_iter()
        .filter_map(|id| before.get(&id).map(|&p| (id, p)))
        .collect();
    let mut best = vec![1usize; seq.len()];
    let mut prev = vec![usize::MAX; seq.len()];
    for i in 0..seq.len() {
        for j in 0..i {
            if seq[j].1 < seq[i].1 && best[j] + 1 > best[i] {
                best[i] = best[j] + 1;
                prev[i] = j;
            }
        }
    }
    let mut kept = HashSet::new();
    let mut at = (0..seq.len()).max_by_key(|&i| best[i]);
    while let Some(i) = at {
        kept.insert(seq[i].0);
        at = (prev[i] != usize::MAX).then_some(prev[i]);
    }
    seq.iter()
        .map(|(id, _)| *id)
        .filter(|id| !kept.contains(id))
        .collect()
}

#[derive(Clone, Copy)]
struct Slide {
    from: Pixels,
    since: Instant,
    lift: bool,
}

impl Slide {
    fn draw(self, row: AnyElement, window: &mut Window) -> AnyElement {
        let t = (self.since.elapsed().as_secs_f32() / MOVE.as_secs_f32()).min(1.);
        if t >= 1. {
            return row;
        }
        window.request_animation_frame();
        let moved = div()
            .relative()
            .top(self.from * (1. - ease_out(t)))
            .when(self.lift, |d| d.bg(colors::surface1()))
            .child(row);
        if self.lift {
            gpui::deferred(moved).with_priority(1).into_any_element()
        } else {
            moved.into_any_element()
        }
    }
}

fn thread_ids(items: &[Item]) -> impl Iterator<Item = u64> + '_ {
    items.iter().filter_map(|i| match i {
        Item::Thread(id) | Item::Working(id) | Item::Shelved(id) => Some(*id),
        _ => None,
    })
}

/// The threads in `new` that `old` didn't list.
fn arrived(old: &[Item], new: &[Item]) -> Vec<u64> {
    new.iter()
        .filter(|i| !old.contains(i))
        .filter_map(|i| match i {
            Item::Thread(id) | Item::Working(id) | Item::Shelved(id) => Some(*id),
            _ => None,
        })
        .collect()
}

/// A row growing into the list: when it joined, and its full height once it has been laid out.
#[derive(Clone)]
struct Arrival {
    since: Instant,
    height: Rc<Cell<Option<Pixels>>>,
}

impl Arrival {
    /// `row` as far as it has grown in. Its own height is only known after a first layout, so
    /// the first frame draws it at nothing, which is where it starts anyway.
    fn draw(&self, row: AnyElement, window: &mut Window) -> AnyElement {
        let t = self.since.elapsed().as_secs_f32() / ARRIVE.as_secs_f32();
        if t >= 1. {
            return row;
        }
        window.request_animation_frame();
        let t = ease_out(t);
        let height = self.height.clone();
        div()
            .w_full()
            .h(self.height.get().map_or(px(0.), |h| h * t))
            .overflow_hidden()
            .opacity(t)
            // pinned to the bottom, so it slides down into place as the room opens
            .flex()
            .flex_col()
            .justify_end()
            .child(div().w_full().flex_none().child(row))
            .on_children_prepainted(move |b, _, _| {
                if let Some(b) = b.first() {
                    height.set(Some(b.size.height));
                }
            })
            .into_any_element()
    }
}

/// The sidebar as a view of its own. It draws from the root's state and redraws whenever the
/// root does.
pub struct SidebarView {
    root: WeakEntity<Root>,
    list: ListState,
    items: Rc<Vec<Item>>,
    /// The root changed since the last draw, so rows may have changed height.
    stale: bool,
    /// Wheel travel not scrolled yet, positive toward the end, and when the last step went.
    pending: Rc<Cell<f32>>,
    stepped: Option<Instant>,
    /// While a row is dragged near the list's top or bottom, how far to scroll each frame.
    edge: f32,
    /// Threads growing into the list.
    arrivals: Rc<RefCell<HashMap<u64, Arrival>>>,
    slides: Rc<RefCell<HashMap<Item, Slide>>>,
    /// The rows last listed were the saved state's, not the empty list before it loaded, which
    /// would make every row at launch look new.
    loaded: bool,
    fill: Rc<Cell<Pixels>>,
    _watch: Subscription,
}

impl SidebarView {
    pub fn new(root: &Entity<Root>, cx: &mut Context<Self>) -> Self {
        Self {
            root: root.downgrade(),
            list: ListState::new(0, ListAlignment::Top, px(OVERDRAW)),
            items: Rc::default(),
            stale: true,
            pending: Rc::default(),
            stepped: None,
            edge: 0.,
            arrivals: Rc::default(),
            slides: Rc::default(),
            loaded: false,
            fill: Rc::default(),
            _watch: cx.observe(root, |v: &mut Self, _, cx| {
                v.stale = true;
                cx.notify();
            }),
        }
    }
}

impl SidebarView {
    /// One frame of an eased scroll: part of the pending travel, more the longer the frame took.
    fn ease(&mut self, window: &mut Window) {
        let left = self.pending.get();
        if left == 0. {
            self.stepped = None;
            return;
        }
        let now = Instant::now();
        let dt = self
            .stepped
            .replace(now)
            .map_or(1. / 120., |t| (now - t).as_secs_f32().min(0.05));
        let step = if left.abs() < 0.5 {
            left
        } else {
            left * (1. - (-dt / EASE).exp())
        };
        self.list.scroll_by(gpui::px(step));
        self.pending.set(left - step);
        window.request_animation_frame();
    }

    /// Takes the wheel over the list before the list sees it, so it can be eased. A popup over
    /// the sidebar keeps its own wheel: the hitbox only counts while nothing covers it.
    fn plan_slides(&mut self, items: &[Item]) {
        let same_rows = {
            let mut a: Vec<&Item> = self.items.iter().collect();
            let mut b: Vec<&Item> = items.iter().collect();
            a.sort_by_key(|i| format!("{i:?}"));
            b.sort_by_key(|i| format!("{i:?}"));
            a == b
        };
        let moves = moved(&self.items, items);
        if !same_rows || moves.is_empty() || moves.len() > MAX_MOVES {
            return;
        }
        let was: HashMap<&Item, (Pixels, Pixels)> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(ix, i)| {
                let b = self.list.bounds_for_item(ix)?;
                Some((i, (b.top(), b.size.height)))
            })
            .collect();
        let Some(anchor) = self.items.get(self.list.logical_scroll_top().item_ix) else {
            return;
        };
        let (Some(&(mut y, _)), Some(first)) =
            (was.get(anchor), items.iter().position(|i| i == anchor))
        else {
            return;
        };
        let since = Instant::now();
        let mut slides = self.slides.borrow_mut();
        for item in &items[first..] {
            let Some(&(top, height)) = was.get(item) else {
                break;
            };
            let from = top - y;
            if from.abs() > px(0.5) {
                let lift = matches!(item, Item::Thread(id) if moves.contains(id));
                slides.insert(item.clone(), Slide { from, since, lift });
            }
            y += height;
        }
    }

    // a virtual list can't push its last rows down with flex, so the filler takes the room the
    // last layout left
    fn refill(&mut self, window: &mut Window) {
        let Some(at) = self.items.iter().position(|i| *i == Item::Fill) else {
            return;
        };
        let view = self.list.viewport_bounds().size.height;
        let want = if self.list.logical_scroll_top().item_ix > 0 {
            Some(px(0.))
        } else {
            let mut above = px(0.);
            let mut want = None;
            for ix in (0..self.items.len()).filter(|&ix| ix != at) {
                match self.list.bounds_for_item(ix) {
                    Some(b) => above += b.size.height,
                    None => break,
                }
                if above >= view {
                    want = Some(px(0.));
                    break;
                }
                if ix + 1 == self.items.len() {
                    want = Some(view - above);
                }
            }
            want
        };
        if let Some(want) = want
            && (want - self.fill.get()).abs() > px(0.5)
        {
            self.fill.set(want);
            self.list.remeasure_items(at..at + 1);
            window.request_animation_frame();
        }
    }

    fn wheel(&self, cx: &mut Context<Self>) -> AnyElement {
        let pending = self.pending.clone();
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
}

impl gpui::Render for SidebarView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(root) = self.root.upgrade() else {
            return div().into_any_element();
        };
        let (items, loaded, held) =
            root.update(cx, |r, cx| (r.sidebar_items(cx), r.loaded, r.hold.shown));
        self.arrivals
            .borrow_mut()
            .retain(|_, a| a.since.elapsed() < ARRIVE);
        self.slides
            .borrow_mut()
            .retain(|_, sl| sl.since.elapsed() < MOVE);
        if self.loaded && animations() && items != *self.items {
            self.plan_slides(&items);
        }
        if items != *self.items {
            let new = arrived(&self.items, &items);
            if self.loaded && animations() && new.len() <= MAX_ARRIVALS {
                let since = Instant::now();
                let mut arrivals = self.arrivals.borrow_mut();
                for id in new {
                    arrivals.insert(
                        id,
                        Arrival {
                            since,
                            height: Rc::default(),
                        },
                    );
                }
            }
            let (range, count) = changed(&self.items, &items);
            if !range.is_empty() || count > 0 {
                // the view stays on the row it showed at the top: a splice over that row would reset
                // it, and a row moved from above would shift every index under it by one
                let top = self.list.logical_scroll_top();
                let anchor = self.items.get(top.item_ix).cloned();
                self.list.splice(range, count);
                let item_ix = anchor
                    .and_then(|a| items.iter().position(|i| i.same(&a)))
                    .unwrap_or(top.item_ix);
                self.list.scroll_to(ListOffset { item_ix, ..top });
            }
            self.items = Rc::new(items);
            window.request_animation_frame();
        }
        self.loaded = loaded;
        // a thread just opened or made shows its row, even with the list scrolled past it. This
        // runs before the remeasure below, which forgets every row's height: a row clicked in
        // plain view has to still read as shown, or each click would scroll the list
        if let Some(id) = root.update(cx, |r, _| r.reveal.take())
            && let Some(ix) = self.items.iter().position(
                |i| matches!(i, Item::Thread(t) | Item::Working(t) | Item::Shelved(t) if *t == id),
            )
        {
            // by place in the list, not by height: rows far from view were never measured. A row
            // above the view, or not wholly in it, comes to the top with the one before it showing
            let view = self.list.viewport_bounds();
            let shown = self
                .list
                .bounds_for_item(ix)
                .is_some_and(|b| b.top() >= view.top() && b.bottom() <= view.bottom());
            if !shown {
                self.pending.set(0.);
                self.list.scroll_to(ListOffset {
                    item_ix: ix.saturating_sub(1),
                    offset_in_item: px(0.),
                });
            }
        }
        self.refill(window);
        // a status, a line of activity or a subagent can change a row's height
        if std::mem::take(&mut self.stale) {
            self.list.remeasure();
        }
        self.ease(window);
        // a row held near an edge keeps the list moving, frame after frame, until it moves away
        if self.edge != 0. {
            if cx.has_active_drag() {
                self.list.scroll_by(px(self.edge));
                window.request_animation_frame();
                // rows slide under a still pointer, so no line is right until it moves again
                root.update(cx, |r, _| r.drop_at = None);
            } else {
                self.edge = 0.;
            }
        }
        let wheel = self.wheel(cx);
        let top = self.list.logical_scroll_top();
        let above = top.item_ix > 0 || top.offset_in_item > px(0.);
        let view = self.list.viewport_bounds();
        let below = self.items.len().checked_sub(1).is_some_and(|last| {
            self.list
                .bounds_for_item(last)
                .is_none_or(|b| b.bottom() > view.bottom() + px(0.5))
        });
        let keys: Rc<HashMap<u64, usize>> = Rc::new(if held {
            thread_ids(&self.items).zip(1..=9).collect()
        } else {
            HashMap::new()
        });
        let (items, weak, now) = (self.items.clone(), self.root.clone(), now_ms());
        let arrivals = self.arrivals.clone();
        let slides = self.slides.clone();
        let fill = self.fill.clone();
        let rows = list(self.list.clone(), move |ix, window, cx| {
            let item = items.get(ix).cloned();
            if item == Some(Item::Fill) {
                return div().h(fill.get()).into_any_element();
            }
            let slide = item.as_ref().and_then(|i| slides.borrow().get(i).copied());
            let arrival = match item {
                Some(Item::Thread(id) | Item::Working(id) | Item::Shelved(id)) => {
                    arrivals.borrow().get(&id).cloned()
                }
                _ => None,
            };
            let key = match item {
                Some(Item::Thread(id) | Item::Working(id) | Item::Shelved(id)) => {
                    keys.get(&id).copied()
                }
                _ => None,
            };
            let next = items.get(ix + 1).cloned();
            let row = weak
                .update(cx, |r, cx| match item {
                    Some(item) => r.sidebar_item(&item, next.as_ref(), now, key, cx),
                    None => div().into_any_element(),
                })
                .unwrap_or_else(|_| div().into_any_element());
            let row = match arrival {
                Some(a) => a.draw(row, window),
                None => row,
            };
            match slide {
                Some(sl) => sl.draw(row, window),
                None => row,
            }
        })
        .size_full();
        let rows = div()
            .id("sidebar-list")
            .relative()
            .size_full()
            .on_drag_move(cx.listener(|v, e: &DragMoveEvent<PaneDrag>, _, cx| {
                let (p, b) = (e.event.position, e.bounds);
                let inside = p.x >= b.left() && p.x <= b.right();
                let edge = if inside {
                    edge_scroll(f32::from(p.y), f32::from(b.top()), f32::from(b.bottom()))
                } else {
                    0.
                };
                if edge != v.edge {
                    v.edge = edge;
                    cx.notify();
                }
            }))
            .child(rows)
            .child(crate::scrollbar::bar(
                "sidebar",
                self.list.clone(),
                |_, _, _| {},
            ))
            .when(above, |d| d.child(fade(true)))
            .when(below, |d| d.child(fade(false)))
            .child(wheel)
            .into_any_element();
        root.update(cx, |r, cx| r.sidebar(rows, cx))
    }
}

fn fade(top: bool) -> gpui::Div {
    let (solid, clear) = (colors::surface1(), colors::surface1().opacity(0.));
    let d = div().absolute().left_0().right_0().h(px(FADE));
    if top {
        d.top_0().bg(linear_gradient(
            180.,
            linear_color_stop(solid, 0.),
            linear_color_stop(clear, 1.),
        ))
    } else {
        d.bottom_0().bg(linear_gradient(
            180.,
            linear_color_stop(clear, 0.),
            linear_color_stop(solid, 1.),
        ))
    }
}

const FOOT_LABELS: f32 = 250.;

fn foot_button(
    id: &'static str,
    glyph: &'static str,
    label: &'static str,
    wide: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .h(px(30.))
        .px(px(9.))
        .rounded(px(RADIUS))
        .text_size(px(12.5))
        .text_color(colors::text2())
        .cursor_pointer()
        .hover(|s| s.bg(row_hover()).text_color(colors::text1()))
        .child(icon(glyph, 15., colors::text3()))
        .when(wide, |d| d.child(label))
        .when(!wide, |d| d.tooltip(crate::widgets::tip(label)))
}

/// The wash a sidebar row lifts to on hover.
pub(crate) fn row_hover() -> gpui::Hsla {
    colors::ink(0.06)
}

pub(crate) const RADIUS: f32 = 8.;

/// A shelf's arrow, as T3 Code's: up while it is open, down while it is shut.
fn twist(open: bool) -> impl IntoElement {
    icon("chevron-right", 12., colors::text3()).with_transformation(Transformation::rotate(
        percentage(if open { 0.75 } else { 0.25 }),
    ))
}

/// A row's place in the list: in from the edges, with a little air above.
fn slot() -> gpui::Div {
    div().pl(px(EDGE)).pr(px(EDGE)).pt(px(2.))
}

impl Root {
    /// The sidebar's rows, top to bottom: every thread at work in its place (new ones on top,
    /// moved ones where they were dropped, and none moved by activity); then the Working shelf,
    /// when it is on, newest run first; then the Snoozed and Settled shelves, most recently
    /// active first. A search keeps the threads whose title or project
    /// matches, and opens the shelves that hold one.
    fn sidebar_items(&self, cx: &mut Context<Self>) -> Vec<Item> {
        let q = self.search.read(cx).text().trim().to_lowercase();
        let hit = |s: &Space, t: &Thread| {
            self.shows_space(s.id)
                && (q.is_empty()
                    || t.title.to_lowercase().contains(&q)
                    || s.name.to_lowercase().contains(&q))
        };
        let threads = |keep: fn(&Thread) -> bool, key: fn(&Thread) -> i64| -> Vec<&Thread> {
            let mut all: Vec<&Thread> = self
                .state
                .spaces
                .iter()
                .filter(|s| !s.archived)
                .flat_map(|s| {
                    s.threads
                        .iter()
                        .filter(move |t| !t.side && keep(t) && hit(s, t))
                })
                .collect();
            all.sort_by_key(|t| std::cmp::Reverse(key(t)));
            all
        };
        let recent = |t: &Thread| t.last_touch() as i64;
        let mut items = vec![Item::Gap(2)];
        let mut drafts: Vec<_> = self
            .state
            .drafts
            .iter()
            .filter(|d| self.listed(d.id))
            .filter(|d| {
                self.state.space(d.space).is_some_and(|s| {
                    !s.archived
                        && self.shows_space(s.id)
                        && (q.is_empty()
                            || d.text.to_lowercase().contains(&q)
                            || s.name.to_lowercase().contains(&q))
                })
            })
            .collect();
        // like a new thread's draft, one typed on screen gets its row once the user leaves it
        let unsent: Vec<u64> = threads(
            |t| !t.active() && (!t.draft.trim().is_empty() || !t.draft_images.is_empty()),
            |t| t.last_touch() as i64,
        )
        .into_iter()
        .filter(|t| !matches!(self.screen, Screen::Thread(on) if on == t.id))
        .map(|t| t.id)
        .collect();
        if !drafts.is_empty() || !unsent.is_empty() {
            drafts.sort_by_key(|d| std::cmp::Reverse(d.created));
            items.extend(drafts.iter().map(|d| Item::Draft(d.id)));
            items.extend(unsent.into_iter().map(Item::ThreadDraft));
            items.push(Item::Rule);
        }
        let mut active = threads(Thread::active, Thread::rank);
        active.sort_by_key(|t| match t.pinned {
            Some(at) => (0, at),
            None => (1, 0),
        });
        let shown: HashSet<u64> = active.iter().map(|t| t.id).collect();
        let nested = |t: &Thread| t.parent.is_some_and(|p| shown.contains(&p));
        let (mut working, inbox): (Vec<&Thread>, Vec<&Thread>) = active
            .iter()
            .filter(|t| !nested(t))
            .partition(|t| self.on_working_shelf(t, cx));
        if inbox.is_empty() && working.is_empty() {
            items.push(Item::Nothing {
                searching: !q.is_empty(),
            });
        }
        // a subagent's thread stays under its parent, on the shelf or off it
        let family = |id: u64, item: fn(u64) -> Item| -> Vec<Item> {
            let shown = self.kids_shown(id) || !q.is_empty();
            std::iter::once(item(id))
                .chain(
                    active
                        .iter()
                        .filter(|c| shown && c.parent == Some(id))
                        .map(|c| item(c.id)),
                )
                .collect()
        };
        let dragging = self.dragging.is_some() && cx.has_active_drag();
        let pinned = inbox.iter().filter(|t| t.pinned.is_some()).count();
        if dragging {
            items.push(if pinned == 0 {
                Item::PinZone
            } else {
                Item::Marker("Pinned")
            });
        }
        for (i, t) in inbox.iter().enumerate() {
            if dragging && pinned > 0 && i == pinned {
                items.push(Item::Marker("Active"));
            }
            items.extend(family(t.id, Item::Thread));
        }
        let searching = !q.is_empty();
        let snoozed = threads(|t| t.snooze.is_some(), recent);
        let settled = threads(|t| t.settled, recent);
        if !working.is_empty() || !snoozed.is_empty() || !settled.is_empty() {
            items.push(Item::Fill);
        }
        if !working.is_empty() {
            working.sort_by_key(|t| std::cmp::Reverse(t.last_touch()));
            let open = self.state.shelves.working || searching;
            items.push(Item::WorkingShelf {
                count: working.len(),
                open,
            });
            // shut, it still shows the thread on screen, so its place isn't lost
            for t in working {
                let family = family(t.id, Item::Working);
                let on_screen = family
                    .iter()
                    .any(|i| matches!(i, Item::Working(id) if self.screen == Screen::Thread(*id)));
                if open || on_screen {
                    items.extend(family);
                }
            }
        }
        if !snoozed.is_empty() {
            let open = self.state.shelves.snoozed || searching;
            items.push(Item::Snoozed {
                count: snoozed.len(),
                open,
            });
            if open {
                items.extend(snoozed.iter().map(|t| Item::Shelved(t.id)));
            }
        }
        if !settled.is_empty() {
            let open = self.state.shelves.settled || searching;
            items.push(Item::Settled {
                count: settled.len(),
                open,
            });
            if open {
                let shown = if searching {
                    settled.len()
                } else {
                    self.settled_shown.min(settled.len())
                };
                items.extend(settled[..shown].iter().map(|t| Item::Shelved(t.id)));
                if shown < settled.len() {
                    items.push(Item::More(settled.len() - shown));
                }
            }
        }
        items.push(Item::Gap(4));
        items
    }

    pub(crate) fn jump_list(&self, cx: &mut Context<Self>) -> Vec<u64> {
        thread_ids(&self.sidebar_items(cx)).collect()
    }

    fn sidebar_item(
        &self,
        item: &Item,
        next: Option<&Item>,
        now: u64,
        key: Option<usize>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match *item {
            Item::Thread(id) | Item::Working(id) => match self.state.thread(id) {
                Some((_, t))
                    if t.parent
                        .and_then(|p| self.state.thread(p))
                        .is_some_and(|(_, p)| p.active()) =>
                {
                    let sibling = |n: &u64| {
                        self.state
                            .thread(*n)
                            .is_some_and(|(_, s)| s.parent == t.parent)
                    };
                    let last =
                        !matches!(next, Some(Item::Thread(n) | Item::Working(n)) if sibling(n));
                    slot()
                        .relative()
                        .pl(px(EDGE + child::INDENT))
                        .child(child::guide(last))
                        .child(self.child_row(t, now, cx))
                        .into_any_element()
                }
                Some((_, t)) => slot()
                    .child(self.thread_row(t, now, matches!(item, Item::Thread(_)), key, cx))
                    .into_any_element(),
                None => div().into_any_element(),
            },
            Item::Shelved(id) => match self.state.thread(id) {
                Some((_, t)) => slot()
                    .child(self.shelved_row(t, now, key, cx))
                    .into_any_element(),
                None => div().into_any_element(),
            },
            Item::ThreadDraft(id) => match self.state.thread(id) {
                Some((s, t)) => slot()
                    .child(self.thread_draft_row(s, t, cx))
                    .into_any_element(),
                None => div().into_any_element(),
            },
            Item::Draft(id) => match self.state.drafts.iter().find(|d| d.id == id) {
                Some(d) => slot().child(self.draft_row(d, cx)).into_any_element(),
                None => div().into_any_element(),
            },
            Item::Rule => div()
                .px(px(EDGE + 10.))
                .py(px(8.))
                .child(div().h(px(1.)).bg(colors::ink(0.08)))
                .into_any_element(),
            Item::Gap(h) => div().h(px(h as f32)).into_any_element(),
            Item::Fill => div().into_any_element(),
            Item::Marker(label) => div()
                .relative()
                .h(px(0.))
                .child(
                    div()
                        .absolute()
                        .top(px(-8.))
                        .left(px(EDGE + 10.))
                        .right(px(EDGE + 10.))
                        .h(px(16.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors::text3())
                        .child(label)
                        .child(div().flex_1().h(px(1.)).bg(colors::ink(0.08))),
                )
                .into_any_element(),
            Item::PinZone => slot()
                .child(
                    div()
                        .id("pin-zone")
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(6.))
                        .h(px(32.))
                        .rounded(px(RADIUS))
                        .border_1()
                        .border_dashed()
                        .border_color(colors::ink(0.2))
                        .text_size(px(12.))
                        .text_color(colors::text3())
                        .child(icon("pin", 12., colors::text3()))
                        .child("Drop here to pin")
                        .drag_over::<PaneDrag>(|s, _, _, _| {
                            s.border_color(colors::accent().opacity(0.5))
                                .bg(colors::accent().opacity(0.06))
                                .text_color(colors::text1())
                        })
                        .on_drag_move(cx.listener(|r, e: &DragMoveEvent<PaneDrag>, _, cx| {
                            let over = e.bounds.contains(&e.event.position);
                            if r.drop_pin_zone != over {
                                r.drop_pin_zone = over;
                                cx.notify();
                            }
                        }))
                        .on_drop(cx.listener(|r, d: &PaneDrag, _, cx| {
                            r.end_drag();
                            if let Some(id) = d.pane.thread() {
                                r.pin(id, true, cx);
                            }
                        })),
                )
                .into_any_element(),
            Item::More(left) => slot()
                .child(
                    div()
                        .id("settled-more")
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .h(px(30.))
                        .px(px(8.))
                        .rounded(px(RADIUS))
                        .text_size(px(12.5))
                        .text_color(colors::text3())
                        .cursor_pointer()
                        .hover(|s| s.bg(row_hover()).text_color(colors::text2()))
                        .child(icon("chevron-down", 12., colors::text3()))
                        .child(format!("Show {} more", left.min(SETTLED_MORE)))
                        .on_click(cx.listener(|r, _: &ClickEvent, _, cx| {
                            r.settled_shown += SETTLED_MORE;
                            cx.notify();
                        })),
                )
                .into_any_element(),
            Item::WorkingShelf { count, open } => slot()
                .pt(px(10.))
                .child(self.shelf_header(
                    "working-shelf",
                    "Working",
                    count,
                    open,
                    cx.listener(|r, _: &ClickEvent, _, cx| {
                        r.state.shelves.working = !r.state.shelves.working;
                        r.save();
                        cx.notify();
                    }),
                ))
                .into_any_element(),
            Item::Snoozed { count, open } => slot()
                .pt(px(10.))
                .child(self.shelf_header(
                    "snoozed",
                    "Snoozed",
                    count,
                    open,
                    cx.listener(|r, _: &ClickEvent, _, cx| {
                        r.state.shelves.snoozed = !r.state.shelves.snoozed;
                        r.save();
                        cx.notify();
                    }),
                ))
                .into_any_element(),
            Item::Settled { count, open } => slot()
                .pt(px(10.))
                .child(
                    div()
                        .id("settled-shelf")
                        .rounded(px(RADIUS))
                        .drag_over::<PaneDrag>(|s, _, _, _| s.bg(colors::accent().opacity(0.12)))
                        .on_drag_move(cx.listener(|r, e: &DragMoveEvent<PaneDrag>, _, cx| {
                            let over = e.bounds.contains(&e.event.position);
                            if r.drop_settled != over {
                                r.drop_settled = over;
                                cx.notify();
                            }
                        }))
                        .on_drop(cx.listener(|r, d: &PaneDrag, window, cx| {
                            r.end_drag();
                            r.drop_on_settled(d, window, cx)
                        }))
                        .child(self.shelf_header(
                            "settled",
                            "Settled",
                            count,
                            open,
                            cx.listener(|r, _: &ClickEvent, _, cx| {
                                r.state.shelves.settled = !r.state.shelves.settled;
                                r.save();
                                cx.notify();
                            }),
                        )),
                )
                .into_any_element(),
            Item::Nothing { searching } => div()
                .px(px(EDGE + 10.))
                .py(px(6.))
                .text_size(px(12.))
                .text_color(colors::text3())
                .child(if searching {
                    "Nothing matches."
                } else {
                    "No threads yet."
                })
                .into_any_element(),
        }
    }

    /// The sidebar's frame around its list of rows.
    pub(crate) fn sidebar(&mut self, rows: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        if !cx.has_active_drag() {
            self.end_drag();
        }
        let verb = self.drop_verb();
        crate::workbench::DROP_VERB.set(verb);
        let q = self.search.read(cx).text().trim().to_lowercase();
        let width = self.state.sidebar_width.clamp(MIN_WIDTH, MAX_WIDTH);
        // the corner picture sits behind everything, faded into the sidebar's own color
        let art = self.state.appearance.sidebar_art.clone().map(|path| {
            img(path)
                .absolute()
                .top_0()
                .left_0()
                .max_w(px(width))
                .opacity(if colors::theme().dark { 0.32 } else { 0.22 })
        });
        div()
            .relative()
            .flex_none()
            .w(px(width))
            .h_full()
            .flex()
            .flex_col()
            .bg(colors::surface1())
            .border_r_1()
            .border_color(colors::border0())
            .overflow_hidden()
            .children(art)
            .child(self.nav_row(&q, cx))
            .child(
                div()
                    .id("sidebar-rows")
                    .track_focus(&self.list_focus)
                    .on_key_down(cx.listener(|r, e: &gpui::KeyDownEvent, window, cx| {
                        r.list_key(e, window, cx)
                    }))
                    .flex_1()
                    .min_h_0()
                    .drag_over::<ExternalPaths>(|s, _, _, _| s.bg(colors::accent().opacity(0.06)))
                    .on_drop(cx.listener(|r, paths: &ExternalPaths, window, cx| {
                        r.drop_folders(paths, window, cx)
                    }))
                    .child(rows),
            )
            .child(self.foot(cx))
            .child(resize_edge())
            .into_any_element()
    }

    /// The top row: the search box, with the palette's shortcut as a keycap until something is
    /// typed, and a square New thread button that asks for a folder.
    fn nav_row(&self, q: &str, cx: &mut Context<Self>) -> AnyElement {
        let end = if q.is_empty() {
            let key = crate::keys::stroke("palette", &self.state.keys);
            widgets::keycap(crate::keys::caps(&key).join(" "))
                .id("search-key")
                .cursor_pointer()
                .hover(|s| s.text_color(colors::text1()))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|r, _: &ClickEvent, window, cx| {
                    r.toggle_palette(&TogglePalette, window, cx)
                }))
        } else {
            widgets::icon_button("search-clear", "x", widgets::SMALL)
                .tooltip(widgets::tip("Clear"))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|r, _: &ClickEvent, _, cx| {
                    r.search.update(cx, |i, cx| i.set_text("", cx));
                    cx.notify();
                }))
        };
        let focused = self.search.focus_handle(cx);
        let glass = if q.is_empty() {
            colors::text3()
        } else {
            colors::text2()
        };
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(2.))
            .px(px(8.))
            .py(px(10.))
            .mb(px(4.))
            .child(
                div()
                    .id("sidebar-search")
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(32.))
                    .pl(px(10.))
                    .pr(px(6.))
                    .rounded(px(RADIUS))
                    .hover(|s| s.bg(row_hover()))
                    .cursor_text()
                    .capture_key_down(cx.listener(|r, e: &gpui::KeyDownEvent, window, cx| {
                        if e.keystroke.key == "down" && !e.keystroke.modifiers.modified() {
                            cx.stop_propagation();
                            r.enter_list(window, cx);
                        }
                    }))
                    .child(icon("search", 14., glass))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.))
                            .text_color(colors::text1())
                            .child(self.search.clone()),
                    )
                    .child(end)
                    .on_click(move |_, window, cx| window.focus(&focused, cx)),
            )
            .child(self.filter_button(cx))
            .child(
                div()
                    .id("sidebar-new")
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(28.))
                    .rounded(px(RADIUS))
                    .cursor_pointer()
                    .hover(|s| s.bg(row_hover()))
                    .tooltip(widgets::tip("New thread"))
                    .child(icon("square-pen", 15., colors::text2()))
                    .on_click(cx.listener(|r, _: &ClickEvent, window, cx| {
                        r.menu = None;
                        r.park_draft(cx);
                        r.pick_thread_folder(window, cx);
                    })),
            )
            .into_any_element()
    }

    /// Opens `items` as a menu where the right-click was.
    pub(crate) fn context_menu(
        &self,
        items: MenuItems,
        cx: &mut Context<Self>,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static {
        cx.listener(move |r, e: &MouseDownEvent, _, cx| {
            r.menu = Some((e.position, items.clone()));
            r.menu_sub = None;
            r.delete_armed = false;
            cx.stop_propagation();
            cx.notify();
        })
    }

    /// A shelf's heading, after T3 Code's: its name and count, a rule, and the arrow.
    fn shelf_header(
        &self,
        id: &'static str,
        label: &'static str,
        count: usize,
        open: bool,
        toggle: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
    ) -> AnyElement {
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(26.))
            .px(px(8.))
            .rounded(px(RADIUS))
            .text_size(px(11.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors::text3())
            .cursor_pointer()
            .hover(|s| s.text_color(colors::text2()))
            .child(label)
            .child(
                div()
                    .font_family(MONO)
                    .text_size(px(10.5))
                    .child(count.to_string()),
            )
            .child(div().flex_1().h(px(1.)).bg(colors::ink(0.08)))
            .child(twist(open))
            .on_click(toggle)
            .into_any_element()
    }

    fn foot(&self, cx: &mut Context<Self>) -> AnyElement {
        let note = self.undo_note(cx);
        let wide = note.is_none() && self.state.sidebar_width >= FOOT_LABELS;
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(2.))
            .px(px(8.))
            .pt(px(7.))
            .pb(px(8.))
            .child(
                foot_button("settings", "settings", "Settings", wide).on_click(
                    cx.listener(|r, _: &ClickEvent, window, cx| r.open_settings(window, cx)),
                ),
            )
            .child(
                foot_button("usage", "gauge", "Usage", wide).on_click(cx.listener(
                    |r, _: &ClickEvent, window, cx| {
                        r.open_settings_at(crate::settings::Tab::Usage, window, cx)
                    },
                )),
            )
            .child(note.unwrap_or_else(|| div().flex_1().into_any_element()))
            .children(self.strain_button(cx))
            .child(self.update_button(cx))
            .into_any_element()
    }

    /// A warning while this computer runs short, saying of what. It opens Settings, Resources.
    fn strain_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let s = &self.strain;
        if !s.any() {
            return None;
        }
        let gb = |b: u64| format!("{:.1} GB", b as f64 / (1u64 << 30) as f64);
        let lines: Vec<String> = [
            s.memory.map(|m| format!("Memory is low: {} free.", gb(m))),
            s.disk.map(|d| format!("Disk is low: {} free.", gb(d))),
            s.cpu.map(|c| format!("CPU is at {c}%.")),
        ]
        .into_iter()
        .flatten()
        .collect();
        let tip = format!("{} Agents may slow down.", lines.join(" "));
        Some(
            div()
                .id("sidebar-strain")
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(28.))
                .rounded(px(RADIUS))
                .cursor_pointer()
                .hover(|s| s.bg(row_hover()))
                .child(icon("triangle-alert", 15., colors::busy()))
                .tooltip(tip_text(tip))
                .on_click(cx.listener(|r, _: &ClickEvent, window, cx| {
                    r.open_settings_at(crate::settings::Tab::Resources, window, cx)
                }))
                .into_any_element(),
        )
    }

    fn update_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let u = self.updater.read(cx);
        let behind = u.agents.behind();
        let updating = u.agents.running.clone();
        let (name, tint) = match &u.phase {
            Phase::Available(_) => ("download", colors::accent()),
            _ if !behind.is_empty() => ("download", colors::accent()),
            Phase::UpToDate if u.checked_by_hand() => ("check", colors::ok()),
            Phase::Failed(_) => ("refresh-cw", colors::error()),
            _ => ("refresh-cw", colors::text3()),
        };
        let glyph = icon(name, 15., tint);
        let glyph = if matches!(u.phase, Phase::Checking | Phase::Busy(_)) || !updating.is_empty() {
            glyph
                .looping(800, |s, t| {
                    s.with_transformation(Transformation::rotate(percentage(t)))
                })
                .into_any_element()
        } else {
            glyph.into_any_element()
        };
        let verb = if behind.len() == 1 { "is" } else { "are" };
        let tip = match &u.phase {
            _ if !updating.is_empty() => format!("Updating {}", crate::update::names(&updating)),
            Phase::Available(_) => u.status(),
            _ if !behind.is_empty() => {
                format!(
                    "{} {verb} out. Click to update.",
                    crate::update::versions(&behind)
                )
            }
            Phase::Idle => "Check for updates".to_string(),
            _ => u.status(),
        };
        let install = matches!(u.phase, Phase::Available(_));
        let agents: Vec<_> = behind.iter().map(|(a, _)| *a).collect();
        let off = !updating.is_empty()
            || matches!(u.phase, Phase::Busy(_))
            || (matches!(u.phase, Phase::Unmanaged) && agents.is_empty());
        div()
            .id("sidebar-update")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(28.))
            .rounded(px(RADIUS))
            .cursor_pointer()
            .hover(|s| s.bg(row_hover()))
            .child(glyph)
            .tooltip(tip_text(tip))
            .when(off, |b| b.opacity(0.5).cursor_default())
            .when(!off, |b| {
                b.on_click(cx.listener(move |r, _: &ClickEvent, _, cx| {
                    let working = r.working();
                    let agents = agents.clone();
                    r.updater.update(cx, |u, cx| {
                        if install {
                            u.install(working, cx)
                        } else if !agents.is_empty() {
                            u.update_agents(&agents, true, cx)
                        } else {
                            u.check(false, cx)
                        }
                    })
                }))
            })
            .into_any_element()
    }
}

pub(crate) fn resize_edge() -> impl IntoElement {
    div()
        .id("sidebar-resize")
        .absolute()
        .top_0()
        .bottom_0()
        .right(px(-3.))
        .w(px(6.))
        .cursor_col_resize()
        .hover(|s| s.bg(colors::accent().opacity(0.45)))
        .on_drag(SidebarDrag, |_, _, _, cx| cx.new(|_| DragGhost))
}

/// What follows the pointer while the sidebar edge is dragged: nothing visible.
struct DragGhost;

impl gpui::Render for DragGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_changed_is_spliced() {
        let a = [Item::Gap(1), Item::Thread(1), Item::Thread(2), Item::Gap(4)];
        // a shelf shut drops its rows, and nothing else moves
        let b = [Item::Gap(1), Item::Gap(4)];
        assert_eq!(changed(&a, &b), (1..3, 0));
        assert_eq!(changed(&b, &a), (1..1, 2));
        assert_eq!(changed(&a, &a), (4..4, 0));
        let c = [Item::Gap(1), Item::Thread(9), Item::Thread(2), Item::Gap(4)];
        assert_eq!(changed(&a, &c), (1..2, 1));
        assert_eq!(changed(&[], &a), (0..0, 4));
        // a shelf opening keeps its heading in place
        let shut = [
            Item::Settled {
                count: 2,
                open: false,
            },
            Item::Gap(4),
        ];
        let open = [
            Item::Settled {
                count: 2,
                open: true,
            },
            Item::Shelved(7),
            Item::Shelved(8),
            Item::Gap(4),
        ];
        assert_eq!(changed(&shut, &open), (1..1, 2));
    }

    #[test]
    fn only_threads_new_to_the_list_arrive() {
        let old = [Item::Gap(2), Item::Thread(1), Item::Thread(2), Item::Gap(4)];
        let new = [
            Item::Gap(2),
            Item::Thread(3),
            Item::Thread(1),
            Item::Thread(2),
            Item::Settled {
                count: 1,
                open: true,
            },
            Item::Shelved(4),
            Item::Gap(4),
        ];
        assert_eq!(arrived(&old, &new), [3, 4]);
        // a thread that moves to a shelf joins it there
        let settled = [
            Item::Gap(2),
            Item::Thread(1),
            Item::Shelved(2),
            Item::Gap(4),
        ];
        assert_eq!(arrived(&old, &settled), [2]);
        assert!(arrived(&old, &old).is_empty());
    }

    #[test]
    fn only_the_row_that_changed_place_counts_as_moved() {
        let list = |ids: &[u64]| -> Vec<Item> { ids.iter().map(|&i| Item::Thread(i)).collect() };
        let old = list(&[1, 2, 3, 4, 5]);
        assert_eq!(moved(&old, &list(&[4, 1, 2, 3, 5])), vec![4]);
        assert_eq!(moved(&old, &list(&[2, 3, 4, 5, 1])), vec![1]);
        assert!(moved(&old, &old).is_empty());
        assert!(moved(&old, &list(&[9, 1, 2, 3, 4, 5])).is_empty());
    }

    #[test]
    fn a_dragged_row_near_an_edge_scrolls_the_list() {
        // nothing in the middle, faster nearer each edge, the right way
        assert_eq!(edge_scroll(300., 0., 600.), 0.);
        assert!(edge_scroll(10., 0., 600.) < edge_scroll(40., 0., 600.));
        assert!(edge_scroll(40., 0., 600.) < 0.);
        assert!(edge_scroll(590., 0., 600.) > edge_scroll(560., 0., 600.));
        assert!(edge_scroll(560., 0., 600.) > 0.);
        // past the edge is full speed, not more
        assert_eq!(edge_scroll(-20., 0., 600.), -EDGE_SPEED);
    }
}
