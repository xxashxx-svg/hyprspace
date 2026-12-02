// Draws parsed markdown blocks as GPUI elements: styled text for paragraphs, with links that
// open in the browser and inline code in the mono font. Text size and line height come from the
// caller, so a reply and a quoted snippet can differ.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Canvas, FontStyle, FontWeight, HighlightStyle, InteractiveText,
    IntoElement, MouseButton, MouseDownEvent, ObjectFit, SharedString, StrikethroughStyle,
    StyledText, TextLayout, TransformationMatrix, Window, canvas, div, fill, img, point,
    prelude::*, relative, size,
};
use hyprspace_theme::MONO;

use super::code::CodeBlock;
use super::label::{GAP, label};
use super::links::Links;
use super::select;
use super::{Block, Inline, Style};
use crate::colors;
use crate::dock::kinds::file_icon;
use crate::zoom::px;

/// `key` makes the element ids unique per transcript item.
/// `fade` is each top-level block's opacity while it fades in; a block past its end is solid.
pub fn render(blocks: &[Block], key: &str, fade: &[f32]) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .children(
            blocks
                .iter()
                .enumerate()
                .map(|(i, b)| shown(block(b, &format!("{key}-{i}")), fade.get(i), lead(b, i))),
        )
        .into_any_element()
}

/// Room above a heading that follows other blocks, so it starts a section instead of hugging
/// the text above it.
fn lead(b: &Block, i: usize) -> f32 {
    if i > 0 && matches!(b, Block::Heading(..)) {
        8.
    } else {
        0.
    }
}

fn shown(el: AnyElement, fade: Option<&f32>, lead: f32) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .pt(px(lead))
        .when_some(fade.filter(|a| **a < 1.), |d, a| d.opacity(*a))
        .child(el)
        .into_any_element()
}

/// The pieces a long reply can be cut into: a top-level block, or one item of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Block(usize),
    Entry(usize, usize),
}

pub fn units(blocks: &[Block]) -> Vec<Unit> {
    let mut out = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        match b {
            Block::List { items, .. } => out.extend((0..items.len()).map(|n| Unit::Entry(i, n))),
            _ => out.push(Unit::Block(i)),
        }
    }
    out
}

/// The units `range` of `all`, drawn as `render` draws them, for a reply cut into rows.
pub fn part(
    blocks: &[Block],
    key: &str,
    fade: &[f32],
    all: &[Unit],
    range: std::ops::Range<usize>,
) -> AnyElement {
    let units = &all[range.clone()];
    let mut groups = Vec::new();
    let mut k = 0;
    while k < units.len() {
        match units[k] {
            Unit::Block(i) => {
                groups.push(shown(
                    block(&blocks[i], &format!("{key}-{i}")),
                    fade.get(i),
                    lead(&blocks[i], i),
                ));
                k += 1;
            }
            Unit::Entry(i, _) => {
                let run = units[k..]
                    .iter()
                    .take_while(|u| matches!(u, Unit::Entry(j, _) if *j == i))
                    .count();
                if let Block::List { start, items } = &blocks[i] {
                    let list = div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children(units[k..k + run].iter().filter_map(|&u| match u {
                            Unit::Entry(_, n) => {
                                Some(entry(*start, n, &items[n], &format!("{key}-{i}")))
                            }
                            Unit::Block(_) => None,
                        }))
                        .into_any_element();
                    groups.push(shown(list, fade.get(i), 0.));
                }
                k += run;
            }
        }
    }
    let seed = (range.start > 0 && super::find::hunting()).then(|| {
        let mut above = Vec::new();
        for &u in &all[..range.start] {
            super::find::unit_texts(blocks, u, &mut above);
        }
        super::find::seed(key, above)
    });
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .children(seed)
        .children(groups)
        .into_any_element()
}

fn entry(start: Option<u64>, n: usize, item: &[Block], key: &str) -> gpui::Div {
    let gutter = div()
        .flex_none()
        .w(px(24.))
        .flex()
        .items_center()
        .text_color(colors::text3());
    let marker = match start {
        Some(s) => gutter.child(format!("{}.", s + n as u64)),
        None => gutter
            .pl(px(4.))
            .child(div().size(px(5.)).rounded_full().bg(colors::text3()))
            .child(div().w_0().overflow_hidden().child("\u{a0}")),
    };
    div().flex().child(marker).child(
        div()
            .flex_1()
            .min_w_0()
            .child(from(item, &format!("{key}-{n}"))),
    )
}

fn from(blocks: &[Block], key: &str) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .children(
            blocks
                .iter()
                .enumerate()
                .map(|(i, b)| block(b, &format!("{key}-{i}"))),
        )
        .into_any_element()
}

fn block(b: &Block, key: &str) -> AnyElement {
    match b {
        Block::Paragraph(i) => inline(i, key),
        Block::Heading(level, i) => {
            let (size, line, above) = match level {
                1 => (22., 30., 12.),
                2 => (18., 26., 12.),
                _ => (15., 24., 4.),
            };
            div()
                .pt(px(above))
                .mb(px(-6.))
                .text_size(px(size))
                .line_height(px(line))
                .font_weight(FontWeight::SEMIBOLD)
                .child(inline(i, key))
                .into_any_element()
        }
        Block::Code { lang, text } => CodeBlock::new(key, lang, text).into_any_element(),
        Block::List { start, items } => div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .children(
                items
                    .iter()
                    .enumerate()
                    .map(|(n, item)| entry(*start, n, item, key)),
            )
            .into_any_element(),
        Block::Quote(inner) => div()
            .pl_3()
            .border_l_2()
            .border_color(colors::border2())
            .text_color(colors::text2())
            .child(from(inner, key))
            .into_any_element(),
        Block::Rule => div()
            .h(px(1.))
            .my_1()
            .bg(colors::border2())
            .into_any_element(),
        Block::Table { head, rows } => table(head, rows, key),
        Block::Image { url, alt } => image(url, alt, key),
    }
}

/// A picture on the user's computer, which opens full size on a click. Anything else reads as a
/// link: a picture on the web is never fetched.
fn image(url: &str, alt: &str, key: &str) -> AnyElement {
    let links = super::links::current();
    let file = links
        .as_ref()
        .and_then(|l| (l.file)(url))
        .filter(|p| crate::attach::is_image(p));
    let (Some(path), Some(links)) = (file, links) else {
        let words = if alt.trim().is_empty() { url } else { alt };
        let words = Inline {
            text: words.to_string(),
            spans: vec![(
                0..words.len(),
                Style {
                    link: Some(url.to_string()),
                    ..Default::default()
                },
            )],
        };
        return inline(&words, key);
    };
    let show = links.show.clone();
    let open = path.clone();
    div()
        .id(SharedString::from(format!("{key}-img")))
        .w(px(420.))
        .max_w_full()
        .h(px(260.))
        .rounded(px(8.))
        .overflow_hidden()
        .border_1()
        .border_color(colors::border2())
        .bg(colors::ink(0.03))
        .cursor_pointer()
        .child(img(path).size_full().object_fit(ObjectFit::Contain))
        .on_click(move |_, window, cx| show(open.clone(), window, cx))
        .into_any_element()
}

fn columns(head: &[Inline], rows: &[Vec<Inline>]) -> Vec<(f32, f32)> {
    let count = rows
        .iter()
        .map(Vec::len)
        .chain([head.len()])
        .max()
        .unwrap_or(0);
    (0..count)
        .map(|c| {
            let cells = || {
                std::iter::once(head.get(c))
                    .chain(rows.iter().map(|r| r.get(c)))
                    .flatten()
            };
            let longest = cells().map(|i| i.text.chars().count()).max().unwrap_or(0);
            let word = cells()
                .flat_map(|i| i.text.split_whitespace())
                .map(|w| w.chars().count())
                .max()
                .unwrap_or(0);
            (longest.clamp(3, 48) as f32, word.min(16) as f32 * 7.5 + 20.)
        })
        .collect()
}

fn table(head: &[Inline], rows: &[Vec<Inline>], key: &str) -> AnyElement {
    let sizes = columns(head, rows);
    let row = |cells: &[Inline], key: String, head: bool| {
        div()
            .flex()
            .when(!head, |d| d.border_t_1().border_color(colors::border1()))
            .children(cells.iter().enumerate().map(|(i, c)| {
                let (grow, min) = sizes.get(i).copied().unwrap_or((3., 0.));
                let mut cell = div().flex_basis(relative(0.)).min_w(px(min));
                cell.style().flex_grow = Some(grow);
                cell.style().flex_shrink = Some(1.);
                cell.px(px(12.))
                    .py(px(7.))
                    .when(head, |d| {
                        d.font_weight(FontWeight::MEDIUM)
                            .text_color(colors::text2())
                    })
                    .child(inline(c, &format!("{key}-{i}")))
            }))
    };
    div()
        .id(SharedString::from(format!("{key}-table")))
        .rounded(px(8.))
        .border_1()
        .border_color(colors::border1())
        .text_size(px(14.))
        .overflow_x_scroll()
        .restrict_scroll_to_axis()
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_full()
                .child(row(head, format!("{key}-h"), true))
                .children(
                    rows.iter()
                        .enumerate()
                        .map(|(i, r)| row(r, format!("{key}-{i}"), false)),
                ),
        )
        .into_any_element()
}

/// One run of styled text. Links get their own click targets.
pub fn inline(i: &Inline, key: &str) -> AnyElement {
    let handler = super::links::current();
    let (i, icons) = label(i);
    let highlights: Vec<_> = i
        .spans
        .iter()
        .map(|(range, s)| {
            (
                range.clone(),
                HighlightStyle {
                    color: s.link.is_some().then(colors::link),
                    font_weight: s.bold.then_some(FontWeight::SEMIBOLD),
                    font_style: s.italic.then_some(FontStyle::Italic),
                    strikethrough: s.strike.then(|| StrikethroughStyle {
                        thickness: px(1.),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            )
        })
        .collect();
    let code: Vec<_> = i
        .spans
        .iter()
        .filter(|(_, s)| s.code && s.link.is_none())
        .map(|(r, _)| r.clone())
        .collect();
    let fonts: Vec<_> = code
        .iter()
        .map(|r| (r.clone(), SharedString::from(MONO)))
        .collect();
    let text = StyledText::new(i.text.clone())
        .with_highlights(highlights)
        .with_font_family_overrides(fonts);
    let layout = text.layout().clone();
    let links: Vec<_> = i
        .spans
        .iter()
        .filter_map(|(r, s)| Some((r.clone(), s.link.clone()?)))
        .collect();
    let menu = handler
        .clone()
        .filter(|_| !links.is_empty())
        .map(|h| file_menu(h, &layout, &links));
    let body = if links.is_empty() {
        text.into_any_element()
    } else {
        let ranges = links.iter().map(|(r, _)| r.clone()).collect();
        let urls: Vec<String> = links.into_iter().map(|(_, l)| l).collect();
        InteractiveText::new(SharedString::from(format!("md-{key}")), text)
            .on_click(ranges, move |ix, window, cx| {
                // a drag that ends on the link it started on selected its words
                if select::selected_text().is_some() {
                    return;
                }
                if let Some(url) = urls.get(ix) {
                    match &handler {
                        Some(h) => (h.open)(url, window, cx),
                        None => cx.open_url(url),
                    }
                }
            })
            .into_any_element()
    };
    // caught before the links see it, since their click fires for any button
    let body = match menu {
        Some(menu) => div()
            .capture_any_mouse_down(menu)
            .child(body)
            .into_any_element(),
        None => body,
    };
    let body = if code.is_empty() && icons.is_empty() {
        body
    } else {
        div()
            .relative()
            .child(marks(layout.clone(), code, icons))
            .child(body)
            .into_any_element()
    };
    select::wrap(key, i.text.clone().into(), layout, body)
}

/// A right-click on a link that names a file opens that file's menu.
fn file_menu(
    h: Rc<Links>,
    layout: &TextLayout,
    links: &[(Range<usize>, String)],
) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    let (layout, links) = (layout.clone(), links.to_vec());
    move |e, window, cx| {
        if e.button != MouseButton::Right {
            return;
        }
        let Ok(at) = layout.index_for_position(e.position) else {
            return;
        };
        if let Some((_, url)) = links.iter().find(|(r, _)| r.contains(&at))
            && (h.file)(url).is_some()
        {
            (h.menu)(url, e.position, window, cx);
            cx.stop_propagation();
        }
    }
}

/// Rounded chips under inline code, and each named file's icon in the room left for it.
fn marks(layout: TextLayout, code: Vec<Range<usize>>, icons: Vec<(usize, String)>) -> Canvas<()> {
    canvas(
        |_, _, _| {},
        move |_, _, window, cx| {
            let line = layout.line_height();
            let chip = line * 0.78;
            for r in &code {
                for rect in select::rects(&layout, r) {
                    let rect = Bounds::new(
                        point(rect.left(), rect.top() + (line - chip) / 2.),
                        size(rect.size.width, chip),
                    );
                    window.paint_quad(fill(rect, colors::ink(0.07)).corner_radii(px(4.)));
                }
            }
            for (at, name) in &icons {
                let (Some(a), Some(b)) = (
                    layout.position_for_index(*at),
                    layout.position_for_index(at + GAP.len()),
                ) else {
                    continue;
                };
                if b.y != a.y {
                    continue;
                }
                let side = (line * 0.56).min(b.x - a.x);
                let (glyph, tint) = file_icon(name.split(':').next().unwrap_or(name));
                window
                    .paint_svg(
                        Bounds::new(point(a.x, a.y + (line - side) / 2.), size(side, side)),
                        format!("icons/{glyph}.svg").into(),
                        None,
                        TransformationMatrix::unit(),
                        tint,
                        cx,
                    )
                    .ok();
            }
        },
    )
    .absolute()
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(text: &str) -> Inline {
        Inline {
            text: text.into(),
            spans: Vec::new(),
        }
    }

    #[test]
    fn columns_take_room_by_what_they_hold() {
        let head = ["#", "Planet", "Notable"].map(cell).to_vec();
        let rows = vec![
            [
                "1",
                "Mercury",
                "Smallest planet. Surface swings from about -180C at night to 430C in the day",
            ]
            .map(cell)
            .to_vec(),
            ["2", "Venus", "Hottest planet"].map(cell).to_vec(),
        ];
        let c = columns(&head, &rows);
        assert_eq!(c.iter().map(|c| c.0).collect::<Vec<_>>(), [3., 7., 48.]);
        assert!(c[0].1 < c[1].1 && c[1].1 < c[2].1);
        assert_eq!(c[2].1, 7.5 * 8. + 20.);
    }
}
