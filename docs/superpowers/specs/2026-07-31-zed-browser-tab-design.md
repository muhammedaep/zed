# Zed Embedded Browser Tab — Design

**Date:** 2026-07-31
**Branch:** `feat/browser-tab` (fork: `muhammedcelebione/zed`, upstream: `zed-industries/zed`)
**Target platform (v1):** macOS only (Apple Silicon verified)

## Goal

Add an embedded browser tab to Zed so the user can open any web page — primarily
video services like YouTube — inside the editor. The browser opens as a regular
tab from the `+` menus (both the center pane tab bar and the terminal panel),
and a fullscreen shortcut expands the page to fill only the pane it lives in,
never the whole screen.

## Approach (decided)

Native WKWebView embedded via the `wry` crate, attached as a child view of
Zed's NSWindow. GPUI positions the webview over the pane's content bounds every
frame. This is the pattern proven by `longbridge/gpui-component`'s WebView.
CEF and a synchronized external window were considered and rejected
(integration cost / fragility).

GPUI's `Window` already implements `raw_window_handle::HasWindowHandle`
(`crates/gpui/src/window.rs:6479`), which is what `wry::WebViewBuilder`
needs to build a child webview.

## Architecture

New crate: `crates/browser_view` (naming follows `terminal_view`).

- **`BrowserView`** — implements `workspace::Item`. Owns one `wry::WebView`
  (one WKWebView per browser tab), the current URL, page title, navigation
  state (can go back/forward), a fullscreen flag, and a `FocusHandle`.
- **`BrowserElement`** — custom GPUI element. On every paint it aligns the
  native webview's frame to its own layout bounds via `WebView::set_bounds`.
  When the item is not visible (background tab, hidden dock) it calls
  `set_visible(false)` — otherwise the native view would float above other
  tabs. Visibility is re-enabled when the item becomes active.
- **Toolbar** — GPUI-drawn row above the webview: back / forward / reload
  buttons + address bar (single-line `Editor`). Enter normalizes the input
  (prepend `https://` when no scheme) and navigates.
- `wry` is declared under `[target.'cfg(target_os = "macos")'.dependencies]`
  and all registration is `#[cfg(target_os = "macos")]`-gated so Linux/Windows
  builds of the fork are unaffected.

## Entry points

| Surface | Change |
| --- | --- |
| Center pane `+` menu (`crates/workspace/src/pane.rs` ~4278, next to "New Terminal") | New entry **"New Browser Tab"** |
| Terminal panel `+` menu (`crates/terminal_view/src/terminal_panel.rs`, next to "New Terminal" / "Spawn task") | Same entry; the item opens inside the terminal panel's pane |
| Command palette | `browser: new tab` |

Action: `browser::NewBrowserTab`, registered on the workspace; opens in the
active center pane. The terminal panel menu adds the item to the panel's own
pane. A new tab opens on a blank page with the address bar focused.

Tab title shows the page `<title>` (via wry's document-title-changed handler);
tab icon is a static globe icon.

## Pane-scoped fullscreen

- Action `browser::ToggleFullscreen`, default binding **`cmd-shift-return`**,
  active only in the `BrowserView` key context. `Esc` exits fullscreen.
- On enter: the browser toolbar is hidden and the containing `Pane` hides its
  tab bar (new `hide_tab_bar` flag on `Pane`, set by the item). The webview
  then covers the pane's full bounds. Other splits and docks stay visible and
  untouched — the page never leaves its pane.
- Site-initiated fullscreen (YouTube's ⛶ button): an injected init script
  overrides `Element.requestFullscreen` / WebKit video fullscreen entry points.
  Instead of OS fullscreen it posts an IPC message (`window.ipc.postMessage`)
  to Rust, which triggers the same pane-fullscreen mode, while injected CSS
  makes the `<video>` element fill the webview viewport. Exiting reverses both.
- Keyboard capture: while the page has native keyboard focus, GPUI keybindings
  do not fire. The same injected script therefore listens for the fullscreen
  shortcut and `Esc` at the page level and forwards them over IPC, so the
  shortcuts work regardless of whether the address bar or the page is focused.

## Error handling

- Webview creation failure → the tab renders an inline error message; Zed
  never crashes because of the browser.
- Input that doesn't parse as a URL → retried with `https://` prefix; page
  load errors surface through WKWebView's own error page.
- Known accepted limitation (v1): the native webview sits above GPUI's layer,
  so GPUI popups overlapping the browser area render underneath it.

## Out of scope (v1)

- Tab persistence across restarts (workspace serialization) — noted as a
  follow-up.
- History, bookmarks, downloads, multiple profiles, favicons.
- Linux / Windows support.

## Testing

- Unit tests (TDD): URL normalization, navigation state transitions,
  fullscreen state machine.
- WKWebView cannot be driven inside GPUI's test harness, so a manual
  verification checklist covers: opening from both `+` menus, YouTube video
  + audio playback, `cmd-shift-return` / `Esc` pane fullscreen, YouTube's own
  fullscreen button staying inside the pane, background-tab webview hiding,
  focus handoff between address bar and page.

## Build prerequisites

- Full Xcode from the App Store (the Metal shader compiler is not in Command
  Line Tools), then `sudo xcode-select --switch /Applications/Xcode.app`.
- ~33 GB free disk at design time — a Zed debug build fits but is tight;
  `cargo clean` other projects if needed.
