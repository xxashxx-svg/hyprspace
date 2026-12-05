// What gets drawn on an attached image, in the image's own pixels, and the image with it burned
// in, as a new png the prompt takes in place of the old one.

use std::path::{Path, PathBuf};

use hyprspace_theme::{Color, MARKS};
use resvg::{tiny_skia, usvg};

type At = [f32; 2];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Draw,
    Arrow,
    Text,
    Erase,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Line { pen: usize, points: Vec<At> },
    Arrow { pen: usize, from: At, to: At },
    Words { pen: usize, at: At, text: String },
}

pub struct Sketch {
    pub size: (f32, f32),
    pub tool: Tool,
    pub pen: usize,
    pub marks: Vec<Mark>,
    undo: Vec<Vec<Mark>>,
    held: bool,
    erased: bool,
    /// The words being typed, as an index into `marks`.
    pub typing: Option<usize>,
}

impl Sketch {
    pub fn new(size: (u32, u32)) -> Self {
        Self {
            size: (size.0 as f32, size.1 as f32),
            tool: Tool::Draw,
            pen: 0,
            marks: Vec::new(),
            undo: Vec::new(),
            held: false,
            erased: false,
            typing: None,
        }
    }

    pub fn width(&self) -> f32 {
        (self.size.0.max(self.size.1) / 250.).max(3.)
    }

    pub fn text_size(&self) -> f32 {
        (self.size.0.max(self.size.1) / 36.).max(16.)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty() || self.typing.is_some()
    }

    fn save(&mut self) {
        self.undo.push(self.marks.clone());
    }

    pub fn down(&mut self, at: At) {
        self.settle();
        self.held = true;
        let pen = self.pen;
        match self.tool {
            Tool::Draw => {
                self.save();
                self.marks.push(Mark::Line {
                    pen,
                    points: vec![at],
                });
            }
            Tool::Arrow => {
                self.save();
                self.marks.push(Mark::Arrow {
                    pen,
                    from: at,
                    to: at,
                });
            }
            Tool::Text => {
                self.held = false;
                self.save();
                self.marks.push(Mark::Words {
                    pen,
                    at,
                    text: String::new(),
                });
                self.typing = Some(self.marks.len() - 1);
            }
            Tool::Erase => {
                self.erased = false;
                self.erase(at);
            }
        }
    }

    pub fn drag(&mut self, at: At) -> bool {
        if !self.held {
            return false;
        }
        match (self.tool, self.marks.last_mut()) {
            (Tool::Draw, Some(Mark::Line { points, .. })) => {
                if points.last().is_some_and(|p| far(*p, at, 1.)) {
                    points.push(at);
                }
            }
            (Tool::Arrow, Some(Mark::Arrow { to, .. })) => *to = at,
            (Tool::Erase, _) => self.erase(at),
            _ => {}
        }
        true
    }

    pub fn up(&mut self) {
        if !std::mem::take(&mut self.held) {
            return;
        }
        let short = self.width() * 2.;
        if let Some(Mark::Arrow { from, to, .. }) = self.marks.last()
            && self.tool == Tool::Arrow
            && !far(*from, *to, short)
        {
            self.marks.pop();
            self.undo.pop();
        }
    }

    fn erase(&mut self, at: At) {
        let reach = self.width() * 3.;
        let ts = self.text_size();
        let keep: Vec<Mark> = self
            .marks
            .iter()
            .filter(|m| !hits(m, at, reach, ts))
            .cloned()
            .collect();
        if keep.len() == self.marks.len() {
            return;
        }
        if !std::mem::replace(&mut self.erased, true) {
            self.save();
        }
        self.marks = keep;
    }

    pub fn type_text(&mut self, s: &str) {
        if let Some(Mark::Words { text, .. }) = self.typing.and_then(|i| self.marks.get_mut(i)) {
            text.push_str(s);
        }
    }

    pub fn backspace(&mut self) {
        if let Some(Mark::Words { text, .. }) = self.typing.and_then(|i| self.marks.get_mut(i)) {
            text.pop();
        }
    }

    /// Ends the typing, dropping words that never got a letter.
    pub fn settle(&mut self) {
        let Some(ix) = self.typing.take() else {
            return;
        };
        if let Some(Mark::Words { text, .. }) = self.marks.get(ix)
            && text.trim().is_empty()
        {
            self.marks.remove(ix);
            self.undo.pop();
        }
    }

    pub fn undo(&mut self) {
        if self.typing.is_some() {
            self.typing = None;
            self.marks.pop();
            self.undo.pop();
        } else if let Some(marks) = self.undo.pop() {
            self.marks = marks;
        }
    }

    pub fn svg(&self) -> String {
        let (w, h) = self.size;
        let width = self.width();
        let ts = self.text_size();
        let mut out = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" fill="none" stroke-linecap="round" stroke-linejoin="round" stroke-width="{width}">"#
        );
        for mark in &self.marks {
            match mark {
                Mark::Line { pen, points } if points.len() == 1 => out.push_str(&format!(
                    r#"<circle cx="{}" cy="{}" r="{}" fill="{}"/>"#,
                    points[0][0],
                    points[0][1],
                    width / 2.,
                    hex(*pen)
                )),
                Mark::Line { pen, points } => {
                    out.push_str(&format!(r#"<path stroke="{}" d=""#, hex(*pen)));
                    for (i, p) in points.iter().enumerate() {
                        out.push_str(&format!("{}{} {} ", if i == 0 { "M" } else { "L" }, p[0], p[1]));
                    }
                    out.push_str(r#""/>"#);
                }
                Mark::Arrow { pen, from, to } => {
                    let [a, b] = head(*from, *to, width);
                    out.push_str(&format!(
                        r#"<path stroke="{}" d="M{} {} L{} {} M{} {} L{} {} L{} {}"/>"#,
                        hex(*pen),
                        from[0],
                        from[1],
                        to[0],
                        to[1],
                        a[0],
                        a[1],
                        to[0],
                        to[1],
                        b[0],
                        b[1]
                    ));
                }
                Mark::Words { pen, at, text } => out.push_str(&format!(
                    r#"<text x="{}" y="{}" font-family="{}" font-weight="600" font-size="{ts}" stroke="none" fill="{}" xml:space="preserve">{}</text>"#,
                    at[0],
                    at[1] + ts * BASELINE,
                    hyprspace_theme::SANS,
                    hex(*pen),
                    escape(text)
                )),
            }
        }
        out.push_str("</svg>");
        out
    }
}

/// Where a line of text sits below the top of its box, as a share of the font size.
pub const BASELINE: f32 = 1.005;

/// The two ends of an arrow's head, swept back from its point.
pub fn head(from: At, to: At, width: f32) -> [At; 2] {
    let len = (width * 4.5).max(12.);
    let angle = (from[1] - to[1]).atan2(from[0] - to[0]);
    let spread = 0.5_f32;
    [angle - spread, angle + spread].map(|a| [to[0] + len * a.cos(), to[1] + len * a.sin()])
}

pub fn color(pen: usize) -> Color {
    MARKS[pen.min(MARKS.len() - 1)]
}

fn hex(pen: usize) -> String {
    format!("#{:06x}", color(pen).0 >> 8)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn far(a: At, b: At, d: f32) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) > d
}

fn near_segment(p: At, a: At, b: At, reach: f32) -> bool {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = dx * dx + dy * dy;
    let t = if len == 0. {
        0.
    } else {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len).clamp(0., 1.)
    };
    !far(p, [a[0] + t * dx, a[1] + t * dy], reach)
}

fn hits(mark: &Mark, at: At, reach: f32, ts: f32) -> bool {
    match mark {
        Mark::Line { points, .. } => {
            points.len() == 1 && !far(points[0], at, reach)
                || points
                    .windows(2)
                    .any(|s| near_segment(at, s[0], s[1], reach))
        }
        Mark::Arrow { from, to, .. } => near_segment(at, *from, *to, reach),
        Mark::Words { at: top, text, .. } => {
            let w = text.chars().count() as f32 * ts * 0.6;
            (top[0] - reach..=top[0] + w + reach).contains(&at[0])
                && (top[1] - reach..=top[1] + ts * 1.3 + reach).contains(&at[1])
        }
    }
}

/// Burns the marks into the image at `base` and writes the result as a new png.
pub fn burn(base: &Path, svg: &str) -> Result<PathBuf, String> {
    let mut image = image::open(base).map_err(|e| e.to_string())?.to_rgba8();
    let mut opt = usvg::Options::default();
    opt.fontdb_mut()
        .load_font_data(crate::assets::SEMIBOLD.to_vec());
    let tree = usvg::Tree::from_str(svg, &opt).map_err(|e| e.to_string())?;
    let mut pixmap =
        tiny_skia::Pixmap::new(image.width(), image.height()).ok_or("The image is empty.")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    let marks = image::RgbaImage::from_fn(image.width(), image.height(), |x, y| {
        let c = pixmap.pixel(x, y).map(|p| p.demultiply());
        c.map_or(image::Rgba([0, 0, 0, 0]), |c| {
            image::Rgba([c.red(), c.green(), c.blue(), c.alpha()])
        })
    });
    image::imageops::overlay(&mut image, &marks, 0, 0);
    let path = crate::attach::fresh("drawn", "png").map_err(|e| e.to_string())?;
    image.save(&path).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_steps_back_one_mark_at_a_time() {
        let mut s = Sketch::new((400, 300));
        s.down([10., 10.]);
        s.drag([50., 50.]);
        s.up();
        s.tool = Tool::Arrow;
        s.down([100., 100.]);
        s.drag([200., 150.]);
        s.up();
        assert_eq!(s.marks.len(), 2);
        s.undo();
        assert!(matches!(s.marks[..], [Mark::Line { .. }]));
        s.undo();
        assert!(s.marks.is_empty() && !s.can_undo());
    }

    #[test]
    fn a_click_with_the_arrow_draws_nothing() {
        let mut s = Sketch::new((400, 300));
        s.tool = Tool::Arrow;
        s.down([100., 100.]);
        s.drag([101., 100.]);
        s.up();
        assert!(s.marks.is_empty() && !s.can_undo());
    }

    #[test]
    fn empty_words_leave_no_mark() {
        let mut s = Sketch::new((400, 300));
        s.tool = Tool::Text;
        s.down([20., 20.]);
        s.down([60., 60.]);
        s.type_text("hi <b>");
        s.settle();
        assert_eq!(s.marks.len(), 1);
        assert!(s.svg().contains("hi &lt;b&gt;</text>"));
        s.undo();
        assert!(s.marks.is_empty() && !s.can_undo());
    }

    #[test]
    fn one_erase_stroke_is_one_undo() {
        let mut s = Sketch::new((400, 300));
        for y in [10., 40.] {
            s.down([0., y]);
            s.drag([100., y]);
            s.up();
        }
        s.tool = Tool::Erase;
        s.down([50., 10.]);
        s.drag([50., 40.]);
        s.up();
        assert!(s.marks.is_empty());
        s.undo();
        assert_eq!(s.marks.len(), 2);
    }

    #[test]
    fn marks_are_burned_into_a_new_png() {
        let dir = std::env::temp_dir().join(format!("hs-sketch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let base = dir.join("base.png");
        image::RgbaImage::from_pixel(100, 80, image::Rgba([255, 255, 255, 255]))
            .save(&base)
            .unwrap();
        let mut s = Sketch::new((100, 80));
        s.pen = 3;
        s.down([10., 40.]);
        s.drag([90., 40.]);
        s.up();
        s.tool = Tool::Text;
        s.down([10., 5.]);
        s.type_text("Hi");
        let out = burn(&base, &s.svg()).unwrap();
        let img = image::open(&out).unwrap().to_rgba8();
        assert_eq!((img.width(), img.height()), (100, 80));
        assert_eq!(img.get_pixel(50, 40).0, [0x3b, 0x82, 0xf6, 255]);
        assert_eq!(img.get_pixel(50, 70).0, [255, 255, 255, 255]);
        let inked = (5..30)
            .flat_map(|y| (10..40).map(move |x| (x, y)))
            .any(|(x, y)| img.get_pixel(x, y).0 != [255, 255, 255, 255]);
        assert!(inked, "the words were drawn");
        let _ = std::fs::remove_file(out);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
