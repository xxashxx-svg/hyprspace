// A Markdown file drawn the way a reply is, with its source one click away in the card's header.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui::{AnyElement, App, IntoElement, WeakEntity, Window, div, prelude::*, relative};
use hyprspace_proto::Pane;

use super::{Viewer, ViewerEvent};
use crate::colors;
use crate::markdown::links::Links;
use crate::markdown::{self, Block};
use crate::transcript::links::target;
use crate::zoom::px;

pub fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
}

/// The last text drawn and its blocks, so a frame that changed nothing parses nothing.
#[derive(Default)]
pub struct Preview {
    text: String,
    blocks: Vec<Block>,
}

impl Preview {
    pub fn render(&mut self, text: &str, links: Rc<Links>) -> AnyElement {
        if self.text != text {
            self.text = text.to_string();
            self.blocks = markdown::parse(text);
        }
        let _links = markdown::links::scope(Some(links));
        div()
            .id("md-preview")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .relative()
                    .max_w(px(760.))
                    .mx_auto()
                    .px(px(32.))
                    .py(px(24.))
                    .text_size(px(14.))
                    .line_height(relative(1.65))
                    .text_color(colors::text1())
                    // before any text, so selection knows these elements are the viewer's
                    .child(markdown::select::reset(Arc::from("viewer-preview")))
                    .child(markdown::render(&self.blocks, "md-preview", &[])),
            )
            .into_any_element()
    }
}

// a link the file names opens in the viewer; only web and mail addresses leave the app
pub fn links(viewer: WeakEntity<Viewer>, dir: Option<PathBuf>) -> Rc<Links> {
    let find = Rc::new(move |s: &str| dir.as_deref().and_then(|d| target(d, s)));
    let show = {
        let viewer = viewer.clone();
        Rc::new(move |path: PathBuf, _: &mut Window, cx: &mut App| {
            let pane = Pane::File {
                path,
                line: None,
                col: None,
            };
            let _ = viewer.update(cx, |_, cx| cx.emit(ViewerEvent::Open(pane)));
        })
    };
    let open = {
        let find = find.clone();
        Rc::new(move |url: &str, _: &mut Window, cx: &mut App| {
            if let Some((path, line, col)) = find(url) {
                let pane = Pane::File { path, line, col };
                let _ = viewer.update(cx, |_, cx| cx.emit(ViewerEvent::Open(pane)));
            } else if ["http://", "https://", "mailto:"]
                .iter()
                .any(|p| url.starts_with(p))
            {
                cx.open_url(url);
            }
        })
    };
    Rc::new(Links {
        open,
        file: Rc::new(move |s: &str| find(s).map(|(path, ..)| path)),
        show,
        menu: Rc::new(|_, _, _, _| {}),
    })
}
