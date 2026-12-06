//! The GPUI app. It talks to the engine only through `hyprspace_proto::Client` and the event
//! stream, never by calling engine code (docs/internals/overview.md).

mod assets;
mod attach;
mod clip;
mod clipboard;
mod colors;
mod composer;
mod dock;
mod folders;
mod hover;
mod input;
mod intro;
mod keys;
mod machines;
mod markdown;
mod mcp;
mod models;
mod notify;
mod pace;
mod palette;
mod phone;
mod root;
mod scrollbar;
mod settings;
mod sidebar;
mod skills;
mod slide;
mod spinner;
mod suggest;
mod terminal;
mod time;
mod transcript;
mod update;
mod usage;
mod viewer;
mod wallpaper;
mod widgets;
mod workbench;
mod zoom;

pub use assets::Assets;
pub use root::Root;

/// What `crates/bench` times. Nothing else reads it.
#[doc(hidden)]
pub mod bench {
    pub use crate::markdown::{Stream, parse};
    pub use crate::terminal::{Emulator, Marks};
    pub use crate::transcript::Transcript;
}

/// Binds the app's keys. Call once before opening the window.
pub fn init(cx: &mut gpui::App) {
    assets::load_fonts(cx);
    // Windows' ClearType default fringes light text on dark themes; browsers draw grayscale.
    cx.set_text_rendering_mode(gpui::TextRenderingMode::Grayscale);
    bind(cx, &keys::Saved::new());
}

/// Binds every key again, the ones the user changed last so they win.
pub(crate) fn bind(cx: &mut gpui::App, saved: &keys::Saved) {
    cx.clear_key_bindings();
    input::bind_keys(cx);
    workbench::bind_keys(cx);
    palette::bind_keys(cx);
    settings::bind_keys(cx);
    folders::bind_keys(cx);
    suggest::bind_keys(cx);
    transcript::bind_keys(cx);
    composer::bind_keys(cx);
    sidebar::bind_keys(cx);
    keys::bind(cx, saved);
}
