// A text box: one line (search, rename) or many with wrapping (the composer). It takes typing
// and IME input through GPUI's input handler, and tells its owner about changes, Enter, Escape
// and pasted images through events.
//
// Adapted from Zed's `crates/gpui/examples/input.rs` (Apache-2.0, see THIRD_PARTY_NOTICES.md):
// the selection model, the UTF-16 bridging and the input handler are theirs; wrapping, several
// lines, vertical moves and the events are ours.

mod element;
mod handler;

use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, ClipboardEntry, ClipboardItem, Context, CursorStyle,
    EventEmitter, FocusHandle, Focusable, Image, IntoElement, KeyBinding, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, ScrollHandle,
    SharedString, Window, WrappedLine, actions, div, point, prelude::*,
};
use unicode_segmentation::UnicodeSegmentation;

use element::TextElement;

use crate::colors;
use crate::widgets::{self, menu_line, menu_row};
use crate::zoom::px;

actions!(
    text_input,
    [
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        Left,
        Right,
        Up,
        Down,
        WordLeft,
        WordRight,
        SelectLeft,
        SelectRight,
        SelectWordLeft,
        SelectWordRight,
        SelectUp,
        SelectDown,
        SelectAll,
        Home,
        End,
        SelectHome,
        SelectEnd,
        Paste,
        Cut,
        Copy,
        Undo,
        Redo,
        Submit,
        Newline,
        Cancel,
    ]
);

const CONTEXT: &str = "TextInput";

/// Binds the editing keys. Call once at startup.
pub fn bind_keys(cx: &mut App) {
    let word = if cfg!(target_os = "macos") {
        "alt"
    } else {
        "ctrl"
    };
    let c = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, c),
        KeyBinding::new("delete", Delete, c),
        KeyBinding::new(&format!("{word}-backspace"), DeleteWordLeft, c),
        KeyBinding::new(&format!("{word}-delete"), DeleteWordRight, c),
        KeyBinding::new("left", Left, c),
        KeyBinding::new("right", Right, c),
        KeyBinding::new("up", Up, c),
        KeyBinding::new("down", Down, c),
        KeyBinding::new(&format!("{word}-left"), WordLeft, c),
        KeyBinding::new(&format!("{word}-right"), WordRight, c),
        KeyBinding::new("shift-left", SelectLeft, c),
        KeyBinding::new("shift-right", SelectRight, c),
        KeyBinding::new(&format!("{word}-shift-left"), SelectWordLeft, c),
        KeyBinding::new(&format!("{word}-shift-right"), SelectWordRight, c),
        KeyBinding::new("shift-up", SelectUp, c),
        KeyBinding::new("shift-down", SelectDown, c),
        KeyBinding::new("secondary-a", SelectAll, c),
        KeyBinding::new("home", Home, c),
        KeyBinding::new("end", End, c),
        KeyBinding::new("shift-home", SelectHome, c),
        KeyBinding::new("shift-end", SelectEnd, c),
        KeyBinding::new("secondary-v", Paste, c),
        KeyBinding::new("secondary-c", Copy, c),
        KeyBinding::new("secondary-x", Cut, c),
        KeyBinding::new("secondary-z", Undo, c),
        KeyBinding::new("secondary-shift-z", Redo, c),
        KeyBinding::new("enter", Submit, c),
        KeyBinding::new("shift-enter", Newline, c),
        KeyBinding::new("escape", Cancel, c),
    ]);
    // Claude Code's own image paste on Windows; Option+V types a character on a Mac
    if !cfg!(target_os = "macos") {
        cx.bind_keys([
            KeyBinding::new("alt-v", Paste, c),
            KeyBinding::new("ctrl-y", Redo, c),
        ]);
    }
}

pub enum InputEvent {
    Changed,
    /// Enter. The owner decides what it means and clears the box if it wants.
    Submit,
    /// Escape.
    Cancel,
    /// Images on the clipboard at a paste. Any text in the same paste is inserted as usual.
    Images(Vec<Image>),
    /// An edit took out the last marker of these tray images, counted from 1.
    Unmarked(Vec<usize>),
    /// The pointer came onto an image marker (its number, and the window point at its top
    /// left), or left it.
    Peek(Option<(usize, Point<Pixels>)>),
    /// Ctrl+click (Cmd on macOS) on an image marker, by its number.
    Open(usize),
    PeekQuote(Option<(usize, Point<Pixels>)>),
    /// Up or Down brought back this history entry, or left the history for an empty box.
    Recalled(Option<usize>),
}

const UNDO_LIMIT: usize = 200;

/// A run of keystrokes that undoes as one step.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Burst {
    Type,
    Erase,
}

pub struct TextInput {
    focus: FocusHandle,
    content: String,
    placeholder: SharedString,
    is_secret: bool,
    secret_visible: bool,
    multiline: bool,
    selected: Range<usize>,
    reversed: bool,
    marked: Option<Range<usize>>,
    selecting: bool,
    /// The word or line a double or triple click took, so a drag from it grows by words or lines.
    anchor: Option<(Range<usize>, bool)>,
    /// What the last paint laid out: each hard line's start offset and its wrapped layout.
    layout: Vec<(usize, WrappedLine)>,
    bounds: Option<Bounds<Pixels>>,
    line_height: Pixels,
    history: Vec<String>,
    recall: Option<usize>,
    scroll: ScrollHandle,
    revealed: (usize, usize),
    thumb: Option<Bounds<Pixels>>,
    grab: Option<Pixels>,
    /// How far a single line is slid left to keep the cursor in the box.
    shift: Pixels,
    hover: Option<usize>,
    hover_quote: Option<usize>,
    quotes: Vec<String>,
    /// Words drawn as chips and edited whole: the skills and commands the agent takes, as they
    /// are typed.
    chips: Rc<HashSet<String>>,
    undo: Vec<(String, Range<usize>)>,
    redo: Vec<(String, Range<usize>)>,
    burst: Option<Burst>,
    menu: Option<Point<Pixels>>,
}

impl EventEmitter<InputEvent> for TextInput {}

impl TextInput {
    pub fn secret(cx: &mut Context<Self>) -> Self {
        let mut input = Self::new("Type or paste a single line", false, cx);
        input.is_secret = true;
        input
    }

    pub fn secret_visible(&self) -> bool {
        self.secret_visible
    }

    pub fn show_secret(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.secret_visible = visible;
        cx.notify();
    }

    pub fn new(
        placeholder: impl Into<SharedString>,
        multiline: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            focus: cx.focus_handle(),
            content: String::new(),
            placeholder: placeholder.into(),
            is_secret: false,
            secret_visible: false,
            multiline,
            selected: 0..0,
            reversed: false,
            marked: None,
            selecting: false,
            anchor: None,
            layout: Vec::new(),
            bounds: None,
            line_height: Pixels::ZERO,
            history: Vec::new(),
            recall: None,
            scroll: ScrollHandle::new(),
            revealed: (0, 0),
            thumb: None,
            grab: None,
            shift: Pixels::ZERO,
            hover: None,
            hover_quote: None,
            quotes: Vec::new(),
            chips: Rc::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            burst: None,
            menu: None,
        }
    }

    pub fn set_history(&mut self, entries: Vec<String>) {
        if entries != self.history {
            self.history = entries;
            self.recall = None;
        }
    }

    fn recall_step(&mut self, back: bool, cx: &mut Context<Self>) -> bool {
        let at = self
            .recall
            .filter(|&i| self.history.get(i).is_some_and(|h| *h == self.content));
        if self.history.is_empty() || (at.is_none() && !self.content.is_empty()) {
            return false;
        }
        let next = match (at, back) {
            (None, true) => Some(self.history.len() - 1),
            (None, false) => return false,
            (Some(i), true) => Some(i.saturating_sub(1)),
            (Some(i), false) if i + 1 < self.history.len() => Some(i + 1),
            (Some(_), false) => None,
        };
        self.recall = next;
        let text = next.map(|i| self.history[i].clone()).unwrap_or_default();
        self.set_text(text, cx);
        cx.emit(InputEvent::Recalled(next));
        true
    }

    pub fn set_quotes(&mut self, quotes: Vec<String>, cx: &mut Context<Self>) {
        if quotes != self.quotes {
            self.quotes = quotes;
            cx.notify();
        }
    }

    pub fn set_chips(&mut self, chips: Rc<HashSet<String>>) {
        self.chips = chips;
    }

    /// The image markers and chips, each moved over and deleted as one.
    fn atoms(&self) -> Vec<Range<usize>> {
        let mut atoms: Vec<Range<usize>> = crate::attach::markers(&self.content)
            .into_iter()
            .chain(quote_spans(&self.content, &self.quotes))
            .map(|(r, _)| r)
            .collect();
        atoms.extend(chip_spans(&self.content, &self.chips, false));
        atoms.sort_by_key(|r| r.start);
        atoms
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.content = text.into();
        self.undo.clear();
        self.redo.clear();
        self.burst = None;
        let end = self.content.len();
        self.selected = end..end;
        self.reversed = false;
        self.marked = None;
        cx.emit(InputEvent::Changed);
        cx.notify();
    }

    /// Types `text` over the selection, the way a keystroke would. An editor whose Enter means a
    /// new line answers `InputEvent::Submit` with this.
    pub fn insert(&mut self, text: &str, cx: &mut Context<Self>) {
        self.replace(self.selected.clone(), text, cx);
    }

    pub fn set_placeholder(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let text = text.into();
        if text != self.placeholder {
            self.placeholder = text;
            cx.notify();
        }
    }

    pub fn select_all_text(&mut self, cx: &mut Context<Self>) {
        self.selected = 0..self.content.len();
        self.reversed = false;
        cx.notify();
    }

    pub fn cursor_offset(&self) -> usize {
        self.cursor()
    }

    pub fn replace_range(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        self.replace(range, text, cx);
    }

    fn cursor(&self) -> usize {
        if self.reversed {
            self.selected.start
        } else {
            self.selected.end
        }
    }

    fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.burst = None;
        self.selected = offset..offset;
        self.reversed = false;
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.burst = None;
        if self.reversed {
            self.selected.start = offset
        } else {
            self.selected.end = offset
        }
        if self.selected.end < self.selected.start {
            self.reversed = !self.reversed;
            self.selected = self.selected.end..self.selected.start;
        }
        cx.notify();
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        let at = self
            .content
            .grapheme_indices(true)
            .rev()
            .find_map(|(i, _)| (i < offset).then_some(i))
            .unwrap_or(0);
        snap(&self.atoms(), at, Some(false))
    }

    fn next_boundary(&self, offset: usize) -> usize {
        let at = self
            .content
            .grapheme_indices(true)
            .find_map(|(i, _)| (i > offset).then_some(i))
            .unwrap_or(self.content.len());
        snap(&self.atoms(), at, Some(true))
    }

    fn word_left(&self, offset: usize) -> usize {
        snap(
            &self.atoms(),
            word_start(&self.content, offset),
            Some(false),
        )
    }

    fn word_right(&self, offset: usize) -> usize {
        snap(&self.atoms(), word_end(&self.content, offset), Some(true))
    }

    /// The offset one visual row above (`rows` = -1) or below (+1) the cursor, keeping its x.
    fn vertical(&self, rows: i32) -> Option<usize> {
        let at = self.position_of(self.cursor())?;
        let target = point(
            at.x,
            at.y + self.line_height * rows as f32 + self.line_height / 2.,
        );
        Some(self.offset_at(target))
    }

    /// Where `offset` sits, relative to the box's top left.
    fn position_of(&self, offset: usize) -> Option<Point<Pixels>> {
        let mut y = Pixels::ZERO;
        for (start, line) in &self.layout {
            let end = start + line.len();
            if offset <= end && offset >= *start {
                let p = line.position_for_index(offset - start, self.line_height)?;
                return Some(point(p.x - self.shift, p.y + y));
            }
            y += self.line_height * (line.wrap_boundaries().len() + 1) as f32;
        }
        None
    }

    /// The offset nearest `pos`, relative to the box's top left, never inside an image marker.
    fn offset_at(&self, pos: Point<Pixels>) -> usize {
        snap(&self.atoms(), self.raw_offset_at(pos), None)
    }

    fn raw_offset_at(&self, pos: Point<Pixels>) -> usize {
        if pos.y < Pixels::ZERO {
            return 0;
        }
        let mut y = Pixels::ZERO;
        for (start, line) in &self.layout {
            let height = self.line_height * (line.wrap_boundaries().len() + 1) as f32;
            if pos.y < y + height {
                let local = point((pos.x + self.shift).max(Pixels::ZERO), pos.y - y);
                let ix = line
                    .closest_index_for_position(local, self.line_height)
                    .unwrap_or_else(|i| i);
                return self.content.floor_char_boundary(start + ix.min(line.len()));
            }
            y += height;
        }
        self.content.len()
    }

    /// The image marker under `pos` (window coordinates), and the window point at its top left.
    fn marker_under(&self, pos: Point<Pixels>) -> Option<(usize, Point<Pixels>)> {
        self.under(crate::attach::markers(&self.content), pos)
    }

    fn quote_under(&self, pos: Point<Pixels>) -> Option<(usize, Point<Pixels>)> {
        self.under(quote_spans(&self.content, &self.quotes), pos)
    }

    fn under(
        &self,
        found: Vec<(Range<usize>, usize)>,
        pos: Point<Pixels>,
    ) -> Option<(usize, Point<Pixels>)> {
        let b = self.bounds?;
        if !b.contains(&pos) {
            return None;
        }
        let at = self.raw_offset_at(pos - b.origin);
        let (m, n) = found
            .into_iter()
            .find(|(m, _)| m.start <= at && at < m.end)?;
        Some((n, b.origin + self.position_of(m.start)?))
    }

    fn peek(&mut self, under: Option<(usize, Point<Pixels>)>, cx: &mut Context<Self>) {
        let n = under.map(|(n, _)| n);
        if n != self.hover {
            self.hover = n;
            cx.emit(InputEvent::Peek(under));
        }
    }

    fn peek_quote(&mut self, under: Option<(usize, Point<Pixels>)>, cx: &mut Context<Self>) {
        let n = under.map(|(n, _)| n);
        if n != self.hover_quote {
            self.hover_quote = n;
            cx.emit(InputEvent::PeekQuote(under));
        }
    }

    fn mouse_offset(&self, pos: Point<Pixels>) -> usize {
        match self.bounds {
            Some(b) => self.offset_at(pos - b.origin),
            None => self.content.len(),
        }
    }

    fn replace(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        let range = widen(&self.atoms(), range);
        let cut: Vec<usize> = crate::attach::markers(&self.content)
            .into_iter()
            .filter(|(m, _)| range.start <= m.start && m.end <= range.end)
            .map(|(_, n)| n)
            .collect();
        let text = if self.is_secret {
            let Some(value) = secret_line(text) else {
                return;
            };
            value.to_owned()
        } else if self.multiline {
            text.replace("\r\n", "\n")
        } else {
            text.replace(['\r', '\n'], " ")
        };
        if self.marked.is_none() {
            let (burst, fresh) = burst(&self.content, &range, &text);
            self.remember(burst, fresh);
        }
        self.content.replace_range(range.clone(), &text);
        let at = range.start + text.len();
        self.selected = at..at;
        self.reversed = false;
        self.marked = None;
        let left = crate::attach::markers(&self.content);
        let gone: Vec<usize> = cut
            .into_iter()
            .filter(|n| !left.iter().any(|(_, m)| m == n))
            .collect();
        cx.emit(InputEvent::Changed);
        if !gone.is_empty() {
            // the owner drops a gone marker's file, so no step may bring the marker back
            self.undo.clear();
            self.redo.clear();
            cx.emit(InputEvent::Unmarked(gone));
        }
        cx.notify();
    }

    /// Saves the text before an edit, unless the edit carries on the run of keystrokes before it.
    /// A word typed after a space starts a new step, as editors do.
    fn remember(&mut self, burst: Option<Burst>, fresh: bool) {
        if self.is_secret {
            return;
        }
        if fresh || burst.is_none() || burst != self.burst {
            self.undo
                .push((self.content.clone(), self.selected.clone()));
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
        }
        self.burst = burst;
        self.redo.clear();
    }

    fn undo(&mut self, _: &Undo, _: &mut Window, cx: &mut Context<Self>) {
        self.step(true, cx);
    }

    fn redo(&mut self, _: &Redo, _: &mut Window, cx: &mut Context<Self>) {
        self.step(false, cx);
    }

    fn step(&mut self, back: bool, cx: &mut Context<Self>) {
        let (from, to) = if back {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        let Some((text, selected)) = from.pop() else {
            return;
        };
        let before = crate::attach::markers(&self.content);
        to.push((
            std::mem::replace(&mut self.content, text),
            self.selected.clone(),
        ));
        self.selected = selected;
        self.reversed = false;
        self.marked = None;
        self.burst = None;
        let left = crate::attach::markers(&self.content);
        let gone: Vec<usize> = before
            .into_iter()
            .map(|(_, n)| n)
            .filter(|n| !left.iter().any(|(_, m)| m == n))
            .collect();
        cx.emit(InputEvent::Changed);
        if !gone.is_empty() {
            // the owner drops a gone marker's file, so no step may bring the marker back
            self.undo.clear();
            self.redo.clear();
            cx.emit(InputEvent::Unmarked(gone));
        }
        cx.notify();
    }

    fn left(&mut self, _: &Left, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            self.move_to(self.previous_boundary(self.cursor()), cx);
        } else {
            self.move_to(self.selected.start, cx)
        }
    }

    fn right(&mut self, _: &Right, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            self.move_to(self.next_boundary(self.selected.end), cx);
        } else {
            self.move_to(self.selected.end, cx)
        }
    }

    fn up(&mut self, _: &Up, _: &mut Window, cx: &mut Context<Self>) {
        if self.at_edge(-1) && self.recall_step(true, cx) {
            return;
        }
        let to = self.vertical(-1).unwrap_or(0);
        self.move_to(to, cx);
    }

    fn down(&mut self, _: &Down, _: &mut Window, cx: &mut Context<Self>) {
        if self.at_edge(1) && self.recall_step(false, cx) {
            return;
        }
        let to = self.vertical(1).unwrap_or(self.content.len());
        self.move_to(to, cx);
    }

    fn at_edge(&self, rows: i32) -> bool {
        let Some(at) = self.position_of(self.cursor()) else {
            return true;
        };
        let y = at.y + self.line_height * rows as f32 + self.line_height / 2.;
        let height = self.layout.iter().fold(Pixels::ZERO, |h, (_, line)| {
            h + self.line_height * (line.wrap_boundaries().len() + 1) as f32
        });
        y < Pixels::ZERO || y >= height
    }

    fn word_left_action(&mut self, _: &WordLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.word_left(self.cursor()), cx);
    }

    fn word_right_action(&mut self, _: &WordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.word_right(self.cursor()), cx);
    }

    fn select_left(&mut self, _: &SelectLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor()), cx);
    }

    fn select_right(&mut self, _: &SelectRight, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor()), cx);
    }

    fn select_word_left(&mut self, _: &SelectWordLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.word_left(self.cursor()), cx);
    }

    fn select_word_right(&mut self, _: &SelectWordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.word_right(self.cursor()), cx);
    }

    fn select_up(&mut self, _: &SelectUp, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.vertical(-1).unwrap_or(0), cx);
    }

    fn select_down(&mut self, _: &SelectDown, _: &mut Window, cx: &mut Context<Self>) {
        let to = self.vertical(1).unwrap_or(self.content.len());
        self.select_to(to, cx);
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.select_all_text(cx);
    }

    // Home and End go to the hard line's ends: good enough for a prompt box.
    fn line_start(&self) -> usize {
        self.content[..self.cursor()]
            .rfind('\n')
            .map_or(0, |i| i + 1)
    }

    fn line_end(&self) -> usize {
        let at = self.cursor();
        self.content[at..]
            .find('\n')
            .map_or(self.content.len(), |i| at + i)
    }

    fn home(&mut self, _: &Home, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.line_start(), cx);
    }

    fn end(&mut self, _: &End, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.line_end(), cx);
    }

    fn select_home(&mut self, _: &SelectHome, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.line_start(), cx);
    }

    fn select_end(&mut self, _: &SelectEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.line_end(), cx);
    }

    fn backspace(&mut self, _: &Backspace, _: &mut Window, cx: &mut Context<Self>) {
        let range = if self.selected.is_empty() {
            self.previous_boundary(self.cursor())..self.cursor()
        } else {
            self.selected.clone()
        };
        self.replace(range, "", cx);
    }

    fn delete(&mut self, _: &Delete, _: &mut Window, cx: &mut Context<Self>) {
        let range = if self.selected.is_empty() {
            self.cursor()..self.next_boundary(self.cursor())
        } else {
            self.selected.clone()
        };
        self.replace(range, "", cx);
    }

    /// Ctrl+Backspace (Option on macOS): the word before the cursor, or the selection.
    fn delete_word_left(&mut self, _: &DeleteWordLeft, _: &mut Window, cx: &mut Context<Self>) {
        let range = if self.selected.is_empty() {
            self.word_left(self.cursor())..self.cursor()
        } else {
            self.selected.clone()
        };
        self.replace(range, "", cx);
    }

    fn delete_word_right(&mut self, _: &DeleteWordRight, _: &mut Window, cx: &mut Context<Self>) {
        let range = if self.selected.is_empty() {
            self.cursor()..self.word_right(self.cursor())
        } else {
            self.selected.clone()
        };
        self.replace(range, "", cx);
    }

    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = crate::clipboard::read(cx) else {
            return;
        };
        let images: Vec<Image> = item
            .entries()
            .iter()
            .filter_map(|e| match e {
                ClipboardEntry::Image(img) => Some(img.clone()),
                _ => None,
            })
            .collect();
        if !images.is_empty() {
            cx.emit(InputEvent::Images(images));
        }
        let text = item.entries().iter().find_map(|e| match e {
            ClipboardEntry::String(s) => Some(s.text().to_string()),
            _ => None,
        });
        if let Some(text) = text {
            self.replace(self.selected.clone(), &text, cx);
        }
    }

    /// The box's own selection, or else text selected in a transcript above it.
    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_secret {
            return;
        }
        let text = if self.selected.is_empty() {
            crate::markdown::select::selected_text()
        } else {
            Some(self.content[self.selected.clone()].to_string())
        };
        if let Some(text) = text {
            crate::clipboard::write(cx, ClipboardItem::new_string(text));
        }
    }

    fn cut(&mut self, _: &Cut, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_secret {
            return;
        }
        if !self.selected.is_empty() {
            let text = self.content[self.selected.clone()].to_string();
            crate::clipboard::write(cx, ClipboardItem::new_string(text));
            self.replace(self.selected.clone(), "", cx);
        }
    }

    fn submit(&mut self, _: &Submit, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(InputEvent::Submit);
    }

    fn newline(&mut self, _: &Newline, _: &mut Window, cx: &mut Context<Self>) {
        if self.multiline {
            self.replace(self.selected.clone(), "\n", cx);
        } else {
            cx.emit(InputEvent::Submit);
        }
    }

    fn cancel(&mut self, _: &Cancel, _: &mut Window, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
            return;
        }
        cx.emit(InputEvent::Cancel);
    }

    /// The word, or the line when `lines`, around `at`.
    fn unit_at(&self, at: usize, lines: bool) -> Range<usize> {
        if !lines {
            return widen(&self.atoms(), word_at(&self.content, at));
        }
        let start = self.content[..at].rfind('\n').map_or(0, |i| i + 1);
        let end = self.content[at..]
            .find('\n')
            .map_or(self.content.len(), |i| at + i);
        start..end
    }

    /// A click places the cursor (Shift+click selects to it), a double-click takes the word
    /// and a triple-click the line, as editors do.
    fn mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        if let Some(t) = self.thumb
            && (t.left() - px(4.)..t.right() + px(4.)).contains(&e.position.x)
            && (t.top()..t.bottom()).contains(&e.position.y)
        {
            self.grab = Some(e.position.y - t.top());
            cx.notify();
            return;
        }
        if e.modifiers.secondary()
            && let Some((n, _)) = self.marker_under(e.position)
        {
            self.peek(None, cx);
            cx.emit(InputEvent::Open(n));
            return;
        }
        let at = self.mouse_offset(e.position);
        match e.click_count {
            n if n >= 2 => {
                let lines = n >= 3;
                let unit = self.unit_at(at, lines);
                self.selecting = true;
                self.anchor = Some((unit.clone(), lines));
                self.selected = unit;
                self.reversed = false;
                cx.notify();
            }
            _ => {
                self.selecting = true;
                self.anchor = None;
                if e.modifiers.shift {
                    self.select_to(at, cx);
                } else {
                    self.move_to(at, cx);
                }
            }
        }
    }

    /// A right-click keeps a selection it lands in, or else moves the cursor there, then opens the
    /// edit menu.
    fn right_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let at = self.mouse_offset(e.position);
        if !(self.selected.start..=self.selected.end).contains(&at) {
            self.move_to(at, cx);
        }
        self.menu = Some(e.position);
        cx.stop_propagation();
        cx.notify();
    }

    fn edit_menu(&self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        type Run = fn(&mut TextInput, &mut Window, &mut Context<TextInput>);
        let picked = !self.selected.is_empty();
        let rows: [(&str, char, bool, Run); 4] = [
            ("Cut", 'X', picked, |t, w, cx| t.cut(&Cut, w, cx)),
            ("Copy", 'C', picked, |t, w, cx| t.copy(&Copy, w, cx)),
            ("Paste", 'V', true, |t, w, cx| t.paste(&Paste, w, cx)),
            ("Select All", 'A', !self.content.is_empty(), |t, w, cx| {
                t.select_all(&SelectAll, w, cx)
            }),
        ];
        let rows = rows
            .into_iter()
            .enumerate()
            .map(|(i, (label, key, on, run))| {
                let keys = if cfg!(target_os = "macos") {
                    format!("\u{2318}{key}")
                } else {
                    format!("Ctrl+{key}")
                };
                let keys = div()
                    .flex_none()
                    .text_size(px(12.))
                    .text_color(colors::text3())
                    .child(keys);
                if !on {
                    return menu_row(("edit-menu", i), label)
                        .text_color(colors::text3())
                        .child(keys);
                }
                menu_line(("edit-menu", i), label, false)
                    .child(keys)
                    .on_click(cx.listener(move |t, _: &ClickEvent, window, cx| {
                        t.menu = None;
                        run(t, window, cx);
                        cx.notify();
                    }))
            });
        let this = cx.entity().downgrade();
        widgets::layer(
            at,
            widgets::Open::Down,
            window,
            move |_, cx| {
                let _ = this.update(cx, |t, cx| {
                    t.menu = None;
                    cx.notify();
                });
            },
            widgets::menu_box().min_w(px(200.)).children(rows),
        )
    }

    fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.selecting = false;
        if self.grab.take().is_some() {
            cx.notify();
        }
    }

    fn mouse_move(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let (Some(grab), Some(t)) = (self.grab, self.thumb) {
            let view = self.scroll.bounds();
            let max = self.scroll.max_offset().y;
            let track = view.size.height - px(4.) - t.size.height;
            if track > Pixels::ZERO {
                let at = (e.position.y - grab - view.top() - px(2.)) / track;
                let mut off = self.scroll.offset();
                off.y = -max * at.clamp(0., 1.);
                self.scroll.set_offset(off);
                cx.notify();
            }
        } else if self.selecting {
            self.peek(None, cx);
            self.peek_quote(None, cx);
            let at = self.mouse_offset(e.position);
            match self.anchor.clone() {
                Some((anchor, lines)) => {
                    let unit = self.unit_at(at, lines);
                    self.reversed = unit.start < anchor.start;
                    self.selected = anchor.start.min(unit.start)..anchor.end.max(unit.end);
                    cx.notify();
                }
                None => self.select_to(at, cx),
            }
        } else {
            self.peek(self.marker_under(e.position), cx);
            self.peek_quote(self.quote_under(e.position), cx);
        }
    }
}

/// What kind of edit putting `text` over `range` is, and whether it starts a new undo step even
/// in a run: a word typed after a space does.
fn burst(content: &str, range: &Range<usize>, text: &str) -> (Option<Burst>, bool) {
    let one = |s: &str| s.graphemes(true).count() == 1;
    if range.is_empty() && one(text) {
        let word = !text.starts_with(char::is_whitespace)
            && content[..range.start].ends_with(char::is_whitespace);
        (Some(Burst::Type), word)
    } else if text.is_empty() && one(&content[range.clone()]) {
        (Some(Burst::Erase), false)
    } else {
        (None, true)
    }
}

/// The word around `offset`, for a double-click: a run of letters and digits, or of spaces, or
/// one other character.
fn word_at(text: &str, offset: usize) -> Range<usize> {
    let class = |c: char| {
        if c.is_alphanumeric() || c == '_' {
            0
        } else if c.is_whitespace() {
            1
        } else {
            2
        }
    };
    let Some(kind) = text[offset..]
        .chars()
        .next()
        .or_else(|| text[..offset].chars().next_back())
        .map(class)
    else {
        return offset..offset;
    };
    if kind == 2 {
        let start = if text[offset..].is_empty() {
            offset - text[..offset].chars().next_back().map_or(0, char::len_utf8)
        } else {
            offset
        };
        let len = text[start..].chars().next().map_or(0, char::len_utf8);
        return start..start + len;
    }
    let start = text[..offset]
        .char_indices()
        .rev()
        .find(|(_, c)| class(*c) != kind)
        .map_or(0, |(i, c)| i + c.len_utf8());
    let end = text[offset..]
        .char_indices()
        .find(|(_, c)| class(*c) != kind)
        .map_or(text.len(), |(i, _)| offset + i);
    start..end
}

/// The start of the word before `offset`, skipping spaces first.
/// `offset` moved out of an image marker or chip it falls inside: to its end when moving forward,
/// its start when moving back, or the nearer edge for a click.
fn snap(atoms: &[Range<usize>], offset: usize, forward: Option<bool>) -> usize {
    for m in atoms {
        if m.start < offset && offset < m.end {
            return match forward {
                Some(true) => m.end,
                Some(false) => m.start,
                None if offset - m.start <= m.end - offset => m.start,
                None => m.end,
            };
        }
    }
    offset
}

/// An edit's range grown over any image marker or chip it cuts into, so it goes whole. Typing at
/// a point inside one lands after it instead.
fn widen(atoms: &[Range<usize>], mut range: Range<usize>) -> Range<usize> {
    for m in atoms {
        if range.is_empty() {
            if m.start < range.start && range.start < m.end {
                return m.end..m.end;
            }
        } else if range.start < m.end && m.start < range.end {
            range.start = range.start.min(m.start);
            range.end = range.end.max(m.end);
        }
    }
    range
}

pub fn quote_spans(text: &str, labels: &[String]) -> Vec<(Range<usize>, usize)> {
    let mut found: Vec<(Range<usize>, usize)> = labels
        .iter()
        .enumerate()
        .filter(|(_, l)| !l.is_empty())
        .flat_map(|(n, l)| {
            text.match_indices(l.as_str())
                .map(move |(at, _)| (at..at + l.len(), n))
        })
        .collect();
    found.sort_by_key(|(r, _)| (r.start, std::cmp::Reverse(r.end)));
    let mut end = 0;
    found.retain(|(r, _)| {
        let keep = r.start >= end;
        if keep {
            end = r.end;
        }
        keep
    });
    found
}

/// Where `text` has one of `words` as a word of its own. A word at the very end counts only when
/// `end` does: in the box, a name still being typed edits as plain text until a space follows.
pub fn chip_spans(text: &str, words: &HashSet<String>, end: bool) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    if words.is_empty() {
        return out;
    }
    let mut start = None;
    for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
        if !c.is_whitespace() {
            start = start.or(Some(i));
            continue;
        }
        if let Some(s) = start.take()
            && (i < text.len() || end)
            && words.contains(&text[s..i])
        {
            out.push(s..i);
        }
    }
    out
}

fn secret_line(text: &str) -> Option<&str> {
    let value = text.trim_matches(['\r', '\n']);
    (!value.contains(['\r', '\n'])).then_some(value)
}

fn word_start(text: &str, offset: usize) -> usize {
    let before = &text[..offset];
    let trimmed = before.trim_end();
    trimmed.rfind(|c: char| c.is_whitespace()).map_or(0, |i| {
        i + trimmed[i..].chars().next().map_or(1, char::len_utf8)
    })
}

/// The end of the word after `offset`, skipping spaces first.
fn word_end(text: &str, offset: usize) -> usize {
    let after = &text[offset..];
    let skipped = after.len() - after.trim_start().len();
    let rest = &after[skipped..];
    offset + skipped + rest.find(char::is_whitespace).unwrap_or(rest.len())
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = TextElement::new(cx.entity());
        let body = if self.multiline {
            let mut max = window.viewport_size().height * 0.4;
            if self.line_height > Pixels::ZERO {
                max = self.line_height * (max / self.line_height).floor().max(1.);
            }
            div()
                .id("input-scroll")
                .w_full()
                .max_h(max)
                .pr(px(10.))
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .child(text)
                .into_any_element()
        } else {
            text.into_any_element()
        };
        div()
            .id("text-input")
            .w_full()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::delete_word_left))
            .on_action(cx.listener(Self::delete_word_right))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::word_left_action))
            .on_action(cx.listener(Self::word_right_action))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::select_home))
            .on_action(cx.listener(Self::select_end))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::submit))
            .on_action(cx.listener(Self::newline))
            .on_action(cx.listener(Self::cancel))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::right_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over {
                    this.peek(None, cx);
                }
            }))
            .child(body)
            .children(self.menu.map(|at| self.edit_menu(at, window, cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_secret_preserves_spaces_and_rejects_multiple_lines() {
        assert_eq!(secret_line("\r\n key \r\n"), Some(" key "));
        assert_eq!(secret_line("one\ntwo"), None);
    }

    #[test]
    fn a_skill_is_a_chip_once_a_space_follows_it() {
        let words: HashSet<String> = ["/show-me".to_string(), "$review".to_string()].into();
        let t = "run /show-me then $review";
        assert_eq!(chip_spans(t, &words, false), vec![4..12]);
        assert_eq!(chip_spans(t, &words, true), [4..12, 18..25]);
        assert!(chip_spans("a /show-mes b", &words, true).is_empty());
        let atoms = chip_spans(t, &words, false);
        assert_eq!(snap(&atoms, 7, Some(false)), 4);
        assert_eq!(widen(&atoms, 11..12), 4..12);
    }

    #[test]
    fn an_image_marker_moves_and_goes_as_one() {
        let atoms: Vec<Range<usize>> = crate::attach::markers("see [Image 1] now")
            .into_iter()
            .map(|(r, _)| r)
            .collect();
        let t = &atoms[..];
        assert_eq!(snap(t, 8, Some(false)), 4);
        assert_eq!(snap(t, 8, Some(true)), 13);
        assert_eq!(snap(t, 6, None), 4);
        assert_eq!(snap(t, 11, None), 13);
        assert_eq!(snap(t, 13, Some(false)), 13);
        assert_eq!(widen(t, 12..13), 4..13);
        assert_eq!(widen(t, 13..14), 13..14);
        assert_eq!(widen(t, 2..6), 2..13);
        assert_eq!(widen(t, 8..8), 13..13);
        assert_eq!(widen(t, 4..4), 4..4);
    }

    #[test]
    fn undo_steps_go_a_word_at_a_time() {
        assert_eq!(burst("fix", &(3..3), " "), (Some(Burst::Type), false));
        assert_eq!(burst("fix ", &(4..4), "t"), (Some(Burst::Type), true));
        assert_eq!(burst("fix t", &(5..5), "h"), (Some(Burst::Type), false));
        assert_eq!(burst("fix", &(2..3), ""), (Some(Burst::Erase), false));
        assert_eq!(burst("fix", &(3..3), "the bug"), (None, true));
        assert_eq!(burst("fix", &(0..3), ""), (None, true));
        assert_eq!(burst("fix", &(0..3), "a"), (None, true));
    }

    #[test]
    fn a_double_click_takes_the_word_under_it() {
        let t = "fix the login_bug.";
        assert_eq!(word_at(t, 1), 0..3);
        assert_eq!(word_at(t, 10), 8..17);
        // at the end of a word, the word just before
        assert_eq!(word_at(t, 3), 3..4);
        assert_eq!(word_at("abc", 3), 0..3);
        assert_eq!(word_at(t, 17), 17..18);
        assert_eq!(word_at("", 0), 0..0);
    }

    #[test]
    fn words_skip_spaces_then_stop_at_the_next_gap() {
        let t = "fix the  bug";
        assert_eq!(word_start(t, t.len()), 9);
        assert_eq!(word_start(t, 9), 4);
        assert_eq!(word_start(t, 2), 0);
        assert_eq!(word_end(t, 0), 3);
        assert_eq!(word_end(t, 3), 7);
        assert_eq!(word_end(t, 7), t.len());
        assert_eq!(word_start("héllo wörld", 13), 7);
    }
}
