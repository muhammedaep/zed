pub mod url;

#[cfg(target_os = "macos")]
mod view;
#[cfg(target_os = "macos")]
pub use view::BrowserView;

#[cfg(target_os = "macos")]
pub fn init(cx: &mut gpui::App) {
    view::init(cx);
}

#[cfg(not(target_os = "macos"))]
pub fn init(_cx: &mut gpui::App) {}
