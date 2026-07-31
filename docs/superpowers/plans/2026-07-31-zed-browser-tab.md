# Zed Embedded Browser Tab Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add an embedded WKWebView browser tab to the Zed fork, openable from the center pane `+` menu and the terminal panel `+` menu, with pane-scoped fullscreen.

**Architecture:** New crate `crates/browser_view` owns a `BrowserView` workspace item wrapping a `wry` child webview positioned by a GPUI `canvas` element. Small additions to `workspace` (action + `hide_tab_bar` on `Pane`) and `terminal_view` (menu entry + pane accessor). Spec: `docs/superpowers/specs/2026-07-31-zed-browser-tab-design.md`.

**Tech Stack:** Rust, GPUI, wry 0.56 (WKWebView), raw-window-handle 0.6.

## Global Constraints

- Repo: `/Users/muhammed.celebi/Documents/Zedhd/zed`, branch `feat/browser-tab`, base `1ac840ab2f`.
- v1 is **macOS only**: all wry usage behind `#[cfg(target_os = "macos")]`; other platforms compile with a no-op `init`.
- `wry = "0.56"` under `[target.'cfg(target_os = "macos")'.dependencies]` only. wry 0.56 uses raw-window-handle 0.6 — matches gpui (0.6.2). Default wry features are correct; do not disable them.
- **BLOCKER before any build:** full Xcode must be installed (`xcodebuild -version` must succeed). If it fails, stop and tell the user to install Xcode from the App Store and run `sudo xcode-select --switch /Applications/Xcode.app`. Command Line Tools alone cannot compile gpui's Metal shaders.
- Build commands are slow (first `cargo check` compiles ~2000 crates, likely 10-20 min). Use `cargo check -p <crate>` for iteration; only `cargo run` for manual verification tasks. Never `cargo clean`.
- Zed code style: match surrounding code; no comments explaining what changed. Run `cargo fmt` before every commit.
- Commit after every task with the trailer lines used in earlier commits on this branch.
- Naming used throughout (do not drift): crate `browser_view`, entity `BrowserView`, action structs `workspace::NewBrowserTab` (fields `in_dock: bool`), `browser_view` crate actions `browser::ToggleFullscreen`, `browser::ExitFullscreen`. Key context string: `"BrowserView"`.

---

### Task 1: Crate scaffold and workspace wiring

**Files:**
- Create: `crates/browser_view/Cargo.toml`
- Create: `crates/browser_view/src/browser_view.rs`
- Modify: `Cargo.toml` (root — workspace members + `[workspace.dependencies]`)

**Interfaces:**
- Produces: crate `browser_view` with `pub fn init(cx: &mut gpui::App)` (no-op for now) and empty `pub mod url` — later tasks fill both.

- [ ] **Step 1: Verify Xcode (BLOCKER check)**

Run: `xcodebuild -version`
Expected: prints an Xcode version. If it errors with "requires Xcode", STOP — report to the user (see Global Constraints) and do not continue.

- [ ] **Step 2: Create `crates/browser_view/Cargo.toml`**

Mirror the shape of `crates/terminal_view/Cargo.toml` (workspace lints/edition keys). Content:

```toml
[package]
name = "browser_view"
version = "0.1.0"
edition.workspace = true
publish.workspace = true
license = "GPL-3.0-or-later"

[lints]
workspace = true

[lib]
path = "src/browser_view.rs"

[dependencies]
anyhow.workspace = true
editor.workspace = true
futures.workspace = true
gpui.workspace = true
serde.workspace = true
serde_json.workspace = true
terminal_view.workspace = true
ui.workspace = true
util.workspace = true
workspace.workspace = true

[target.'cfg(target_os = "macos")'.dependencies]
wry = "0.56"
```

If `cargo check` later complains a listed dep has no `workspace.dependencies` entry, copy the exact dep line style from `crates/terminal_view/Cargo.toml`.

- [ ] **Step 3: Register the crate in the root `Cargo.toml`**

Add `"crates/browser_view",` to `[workspace] members` (alphabetical position) and to `[workspace.dependencies]`:

```toml
browser_view = { path = "crates/browser_view" }
```

(Match the exact style of the `terminal_view = { path = "crates/terminal_view" }` line.)

- [ ] **Step 4: Create `crates/browser_view/src/browser_view.rs`**

```rust
pub mod url;

pub fn init(_cx: &mut gpui::App) {}
```

And create empty `crates/browser_view/src/url.rs`:

```rust
```

- [ ] **Step 5: Check it compiles**

Run: `cargo check -p browser_view`
Expected: success (first run is slow — it builds gpui and deps).

- [ ] **Step 6: Commit**

```bash
git add -A && cargo fmt && git commit -m "browser_view: scaffold crate"
```

---

### Task 2: URL normalization (TDD)

**Files:**
- Modify: `crates/browser_view/src/url.rs`

**Interfaces:**
- Produces: `pub fn normalize_url(input: &str) -> Option<String>` — `None` for empty/whitespace input; otherwise a loadable URL string. Task 5 calls this from the address bar.

- [ ] **Step 1: Write the failing tests**

In `crates/browser_view/src/url.rs`:

```rust
pub fn normalize_url(input: &str) -> Option<String> {
    let _ = input;
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_explicit_schemes() {
        assert_eq!(
            normalize_url("https://example.com/a?b=1"),
            Some("https://example.com/a?b=1".into())
        );
        assert_eq!(normalize_url("http://example.com"), Some("http://example.com".into()));
        assert_eq!(normalize_url("about:blank"), Some("about:blank".into()));
    }

    #[test]
    fn adds_https_to_bare_domains() {
        assert_eq!(normalize_url("youtube.com"), Some("https://youtube.com".into()));
        assert_eq!(
            normalize_url("www.youtube.com/watch?v=x"),
            Some("https://www.youtube.com/watch?v=x".into())
        );
    }

    #[test]
    fn uses_http_for_localhost() {
        assert_eq!(normalize_url("localhost:3000"), Some("http://localhost:3000".into()));
        assert_eq!(normalize_url("127.0.0.1:8080"), Some("http://127.0.0.1:8080".into()));
    }

    #[test]
    fn trims_whitespace_and_rejects_empty() {
        assert_eq!(normalize_url("  youtube.com  "), Some("https://youtube.com".into()));
        assert_eq!(normalize_url(""), None);
        assert_eq!(normalize_url("   "), None);
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p browser_view`
Expected: FAIL (all four tests; `normalize_url` returns `None`).

- [ ] **Step 3: Implement**

Replace the stub body:

```rust
pub fn normalize_url(input: &str) -> Option<String> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    if input.contains("://") || input.starts_with("about:") {
        return Some(input.to_string());
    }
    let host = input.split(['/', '?']).next().unwrap_or(input);
    let hostname = host.split(':').next().unwrap_or(host);
    if hostname == "localhost" || hostname.parse::<std::net::Ipv4Addr>().is_ok() {
        Some(format!("http://{input}"))
    } else {
        Some(format!("https://{input}"))
    }
}
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p browser_view`
Expected: PASS (4 tests).

- [ ] **Step 5: Commit**

```bash
git add -A && cargo fmt && git commit -m "browser_view: add URL normalization"
```

---

### Task 3: `NewBrowserTab` action, `Pane::hide_tab_bar`, center `+` menu entry

**Files:**
- Modify: `crates/workspace/src/workspace.rs` (~line 502, next to `NewTerminal`)
- Modify: `crates/workspace/src/pane.rs` (field ~421, init ~606, setter ~830, gate ~4354, menu ~4282)

**Interfaces:**
- Produces: `workspace::NewBrowserTab { pub in_dock: bool }` (action, namespace `browser`); `Pane::set_hide_tab_bar(&mut self, hide: bool, cx: &mut Context<Self>)`. Tasks 4, 6, 8 consume these.

- [ ] **Step 1: Define the action in `crates/workspace/src/workspace.rs`**

Directly below the `NewTerminal` struct (~line 502), copying its exact derive list (open the file and mirror it verbatim — it is approximately):

```rust
#[derive(Default, PartialEq, Eq, Clone, Deserialize, JsonSchema, Action)]
#[action(namespace = browser)]
#[serde(deny_unknown_fields)]
pub struct NewBrowserTab {
    #[serde(default)]
    pub in_dock: bool,
}
```

If `NewTerminal`'s actual derives/attributes differ (e.g. `Debug`), match them exactly.

- [ ] **Step 2: Add `hide_tab_bar` to `Pane` in `crates/workspace/src/pane.rs`**

Field, next to `should_display_tab_bar` (~line 421):

```rust
    hide_tab_bar: bool,
```

Init in `Pane::new` (~line 606, next to the `should_display_tab_bar` default):

```rust
            hide_tab_bar: false,
```

Setter, next to `set_should_display_tab_bar` (~line 830):

```rust
    pub fn set_hide_tab_bar(&mut self, hide: bool, cx: &mut Context<Self>) {
        if self.hide_tab_bar != hide {
            self.hide_tab_bar = hide;
            cx.notify();
        }
    }
```

Gate the render condition (~line 4354, where `should_display_tab_bar` is evaluated into a `display_tab_bar` local):

```rust
let display_tab_bar = !self.hide_tab_bar && should_display_tab_bar(window, cx);
```

(Adapt to the exact existing expression — the only change is the leading `!self.hide_tab_bar &&`.)

- [ ] **Step 3: Add the `+` menu entry in `pane.rs`**

In `default_render_tab_bar_buttons` (~4262-4285), after the `"New Center Terminal"` action line, add:

```rust
                            .action("New Browser Tab", NewBrowserTab::default().boxed_clone())
```

`NewBrowserTab` is in the same crate; add it to the `use` list at the top of `pane.rs` where `NewTerminal` is imported.

- [ ] **Step 4: Check it compiles**

Run: `cargo check -p workspace`
Expected: success.

- [ ] **Step 5: Commit**

```bash
git add -A && cargo fmt && git commit -m "workspace: add NewBrowserTab action and Pane::set_hide_tab_bar"
```

---

### Task 4: `BrowserView` entity, webview, canvas element, `Item` impl, init wiring

**Files:**
- Modify: `crates/browser_view/src/browser_view.rs` (bulk of the work)
- Modify: `crates/zed/src/main.rs` (~line 758, next to `terminal_view::init`), `crates/zed/src/zed.rs` (~line 6027, same), `crates/zed/Cargo.toml`

**Interfaces:**
- Consumes: `workspace::NewBrowserTab`, `Workspace::add_item_to_active_pane(item, None, focus, window, cx)` (workspace.rs:4562), `workspace::Item` trait (item.rs:170 — only `type Event` + `tab_content_text` required), gpui `canvas(prepaint, paint)` (canvas.rs:10), `Window: HasWindowHandle` (window.rs:6477), wry 0.56 API.
- Produces: `BrowserView::new(workspace: WeakEntity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self`, `BrowserView::deploy` action handler, fields `webview: Option<Rc<wry::WebView>>`, `current_url: String`, `title: SharedString`, `can_go_back/can_go_forward: bool`, `fullscreen: bool`, method `fn load(&mut self, url: &str)`. Tasks 5-9 extend this file.

- [ ] **Step 1: Write the macOS module skeleton**

Replace `crates/browser_view/src/browser_view.rs` with:

```rust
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
```

- [ ] **Step 2: Create `crates/browser_view/src/view.rs` — entity + webview**

```rust
use std::rc::Rc;

use futures::{StreamExt, channel::mpsc};
use gpui::{
    Action as _, AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle,
    Focusable, IntoElement, KeyContext, ParentElement as _, Pixels, Render, SharedString, Styled as _,
    WeakEntity, Window, canvas, div,
};
use ui::prelude::*;
use workspace::{
    NewBrowserTab, Pane, Workspace,
    item::{Item, ItemEvent, TabContentParams},
};

pub fn init(cx: &mut App) {
    cx.observe_new(|workspace: &mut Workspace, _window, _cx: &mut Context<Workspace>| {
        workspace.register_action(BrowserView::deploy);
    })
    .detach();
}

enum WebviewEvent {
    TitleChanged(String),
    PageLoadChanged,
    Ipc(String),
}

pub struct BrowserView {
    webview: Option<Rc<wry::WebView>>,
    focus_handle: FocusHandle,
    workspace: WeakEntity<Workspace>,
    title: SharedString,
    current_url: String,
    can_go_back: bool,
    can_go_forward: bool,
    fullscreen: bool,
}

impl BrowserView {
    pub fn deploy(
        workspace: &mut Workspace,
        action: &NewBrowserTab,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let weak = workspace.weak_handle();
        let view = cx.new(|cx| BrowserView::new(weak, window, cx));
        let in_dock = action.in_dock;
        if in_dock {
            // Wired to the terminal panel in Task 6; until then fall through to center.
        }
        workspace.add_item_to_active_pane(Box::new(view), None, true, window, cx);
    }

    pub fn new(
        workspace: WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (tx, mut rx) = mpsc::unbounded::<WebviewEvent>();

        let title_tx = tx.clone();
        let load_tx = tx.clone();
        let ipc_tx = tx;
        let webview = wry::WebViewBuilder::new()
            .with_url("about:blank")
            .with_bounds(wry::Rect {
                position: wry::dpi::LogicalPosition::new(0.0, 0.0).into(),
                size: wry::dpi::LogicalSize::new(0.0, 0.0).into(),
            })
            .with_document_title_changed_handler(move |title| {
                title_tx.unbounded_send(WebviewEvent::TitleChanged(title)).ok();
            })
            .with_on_page_load_handler(move |_event, _url| {
                load_tx.unbounded_send(WebviewEvent::PageLoadChanged).ok();
            })
            .with_ipc_handler(move |request| {
                ipc_tx
                    .unbounded_send(WebviewEvent::Ipc(request.body().clone()))
                    .ok();
            })
            .build_as_child(window)
            .ok()
            .map(Rc::new);

        cx.spawn_in(window, async move |this, cx| {
            while let Some(event) = rx.next().await {
                if this
                    .update_in(cx, |this, window, cx| {
                        this.handle_webview_event(event, window, cx)
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        Self {
            webview,
            focus_handle: cx.focus_handle(),
            workspace,
            title: "New Browser Tab".into(),
            current_url: String::new(),
            can_go_back: false,
            can_go_forward: false,
            fullscreen: false,
        }
    }

    pub fn load(&mut self, url: &str) {
        if let Some(webview) = &self.webview {
            webview.load_url(url).ok();
        }
        self.current_url = url.to_string();
    }

    fn handle_webview_event(
        &mut self,
        event: WebviewEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            WebviewEvent::TitleChanged(title) => {
                if !title.is_empty() {
                    self.title = title.into();
                    cx.emit(ItemEvent::UpdateTab);
                }
            }
            WebviewEvent::PageLoadChanged => {
                if let Some(webview) = &self.webview {
                    self.current_url = webview.url().unwrap_or_default();
                    self.can_go_back = webview.can_go_back().unwrap_or(false);
                    self.can_go_forward = webview.can_go_forward().unwrap_or(false);
                }
                cx.emit(ItemEvent::UpdateTab);
            }
            WebviewEvent::Ipc(_body) => {
                // Handled in Task 9.
            }
        }
        cx.notify();
    }

    fn dispatch_context(&self) -> KeyContext {
        let mut context = KeyContext::new_with_defaults();
        context.add("BrowserView");
        context
    }

    fn render_webview(&self) -> AnyElement {
        let Some(webview) = self.webview.clone() else {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(Label::new("Failed to create webview"))
                .into_any_element();
        };
        canvas(
            |_, _, _| {},
            move |bounds, _, _, _| {
                webview.set_visible(true).ok();
                webview
                    .set_bounds(wry::Rect {
                        position: wry::dpi::LogicalPosition::new(
                            f64::from(bounds.origin.x.0),
                            f64::from(bounds.origin.y.0),
                        )
                        .into(),
                        size: wry::dpi::LogicalSize::new(
                            f64::from(bounds.size.width.0.max(0.0)),
                            f64::from(bounds.size.height.0.max(0.0)),
                        )
                        .into(),
                    })
                    .ok();
            },
        )
        .size_full()
        .into_any_element()
    }
}

impl EventEmitter<ItemEvent> for BrowserView {}

impl Focusable for BrowserView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for BrowserView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context(self.dispatch_context())
            .track_focus(&self.focus_handle(cx))
            .size_full()
            .flex()
            .flex_col()
            .child(self.render_webview())
    }
}

impl Item for BrowserView {
    type Event = ItemEvent;

    fn tab_content_text(&self, _detail: usize, _cx: &App) -> SharedString {
        self.title.clone()
    }

    fn tab_icon(&self, _window: &Window, _cx: &App) -> Option<Icon> {
        Some(Icon::new(IconName::Globe))
    }

    fn to_item_events(event: &Self::Event, f: &mut dyn FnMut(ItemEvent)) {
        f(*event)
    }

    fn telemetry_event_text(&self) -> Option<&'static str> {
        Some("Browser Tab Opened")
    }
}
```

Compiler-adaptation notes (expected, not placeholders):
- If `Pixels` fields are not accessible as `.0`, use the crate's existing conversion (`f32::from(bounds.origin.x)` or `bounds.origin.x.to_f64()`); grep `impl From<Pixels> for f64` in `crates/gpui/src/geometry.rs`.
- Mirror the exact `cx.spawn_in` async-closure signature from any `spawn_in` call in `crates/terminal_view/src/terminal_view.rs` if the compiler rejects this one.
- If `IconName::Globe` does not exist, grep `Globe` in `crates/icons/src/icons.rs` (or `crates/ui`) and use the closest existing variant (e.g. `IconName::Public`); do not add a new icon asset.
- `with_ipc_handler`'s request type is `http::Request<String>` — `request.body().clone()` yields the `String`.

- [ ] **Step 3: Wire init into the zed crate**

`crates/zed/Cargo.toml`: add `browser_view.workspace = true` to `[dependencies]` (alphabetical).
`crates/zed/src/main.rs` (~758) directly after `terminal_view::init(...)`: add `browser_view::init(cx);`.
`crates/zed/src/zed.rs` (~6027): same addition next to its `terminal_view::init` call.
Match each call site's exact argument (`cx`).

- [ ] **Step 4: Check compilation**

Run: `cargo check -p browser_view && cargo check -p zed`
Expected: success.

- [ ] **Step 5: Manual smoke test**

Run: `cargo run`
In the opened Zed window: click the `+` button in the center pane tab bar → "New Browser Tab" → a tab named "New Browser Tab" opens showing a blank page. Open the command palette (`cmd-shift-p`), type `browser` — `browser: new browser tab` should appear.
Known checkpoint: if the webview appears vertically flipped or offset, the parent GPUIView flippedness differs from wry's assumption — fix inside the canvas paint closure by flipping y: `parent_height - y - height` where `parent_height` is `window.viewport_size().height` (grep `viewport_size` in `crates/gpui/src/window.rs`). Verify by re-running.
For this task, verifying that the blank page renders inside the tab bounds and resizes with splits is sufficient; loading YouTube is verified in Task 5 once the address bar exists.

- [ ] **Step 6: Commit**

```bash
git add -A && cargo fmt && git commit -m "browser_view: add BrowserView item with embedded wry webview"
```

---

### Task 5: Toolbar — address bar, back/forward/reload, focus routing

**Files:**
- Modify: `crates/browser_view/src/view.rs`

**Interfaces:**
- Consumes: `url::normalize_url` (Task 2), `Editor::single_line` pattern from `crates/zed/src/zed/open_url_modal.rs:28-32`, `menu::Confirm` (Enter is already bound in editor contexts).
- Produces: `address_editor: Entity<Editor>` field; `fn navigate_to_input(&mut self, window, cx)`; toolbar hidden when `self.fullscreen`.

- [ ] **Step 1: Add the address editor field and creation**

In `BrowserView`, add field `address_editor: Entity<Editor>`. In `new()`:

```rust
        let address_editor = cx.new(|cx| {
            let mut editor = editor::Editor::single_line(window, cx);
            editor.set_placeholder_text("Enter URL", window, cx);
            editor
        });
```

(Adapt `set_placeholder_text` arity to the call in `open_url_modal.rs` — copy it.)

- [ ] **Step 2: Implement confirm/navigation**

```rust
    fn confirm(&mut self, _: &menu::Confirm, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate_to_input(window, cx);
    }

    fn navigate_to_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.address_editor.read(cx).text(cx);
        let Some(url) = crate::url::normalize_url(&input) else {
            return;
        };
        self.load(&url);
        self.address_editor.update(cx, |editor, cx| {
            editor.set_text(url.clone(), window, cx);
        });
        if let Some(webview) = &self.webview {
            webview.focus().ok();
        }
    }
```

`menu::Confirm` comes from the `menu` crate — add `menu.workspace = true` to `crates/browser_view/Cargo.toml` dependencies.

- [ ] **Step 3: Render the toolbar and wire actions**

Replace `Render::render` body:

```rust
        let toolbar = if self.fullscreen {
            None
        } else {
            Some(
                h_flex()
                    .w_full()
                    .gap_1()
                    .p_1()
                    .child(
                        IconButton::new("browser-back", IconName::ArrowLeft)
                            .disabled(!self.can_go_back)
                            .on_click(cx.listener(|this, _, _, _| {
                                if let Some(webview) = &this.webview {
                                    webview.go_back().ok();
                                }
                            })),
                    )
                    .child(
                        IconButton::new("browser-forward", IconName::ArrowRight)
                            .disabled(!self.can_go_forward)
                            .on_click(cx.listener(|this, _, _, _| {
                                if let Some(webview) = &this.webview {
                                    webview.go_forward().ok();
                                }
                            })),
                    )
                    .child(
                        IconButton::new("browser-reload", IconName::RotateCw).on_click(
                            cx.listener(|this, _, _, _| {
                                if let Some(webview) = &this.webview {
                                    webview.reload().ok();
                                }
                            }),
                        ),
                    )
                    .child(div().flex_1().child(self.address_editor.clone())),
            )
        };

        div()
            .key_context(self.dispatch_context())
            .track_focus(&self.focus_handle(cx))
            .on_action(cx.listener(Self::confirm))
            .size_full()
            .flex()
            .flex_col()
            .children(toolbar)
            .child(self.render_webview())
```

If `IconName::RotateCw` / `ArrowLeft` / `ArrowRight` do not exist, grep `crates/icons/src/icons.rs` for `Rotate`/`Arrow` and use existing variants.

- [ ] **Step 4: Focus routing and address sync**

In `new()`, after creating `focus_handle`, register:

```rust
        cx.on_focus(&focus_handle, window, |this, window, cx| {
            if this.current_url.is_empty() || this.current_url == "about:blank" {
                this.address_editor.update(cx, |editor, cx| {
                    window.focus(&editor.focus_handle(cx));
                });
            } else if let Some(webview) = &this.webview {
                webview.focus().ok();
            }
        })
        .detach();
```

(Adapt `cx.on_focus` arity to an existing call — grep `cx.on_focus(` in `crates/terminal_view/src/terminal_view.rs`.)

In `handle_webview_event`'s `PageLoadChanged` arm, sync the address bar when it is not being edited:

```rust
                let editor_focused = self
                    .address_editor
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(window);
                if !editor_focused {
                    let url = self.current_url.clone();
                    self.address_editor.update(cx, |editor, cx| {
                        editor.set_text(url, window, cx);
                    });
                }
```

(`handle_webview_event` already receives `window: &mut Window` — rename the `_window` param.)

- [ ] **Step 5: Compile and manually verify**

Run: `cargo check -p browser_view`, then `cargo run`.
Verify: new browser tab focuses the address bar; typing `youtube.com` + Enter loads YouTube; a video plays **with audio**; back/forward enable correctly after navigating; tab title becomes the page title; reload works; clicking into the page then typing works (native webview focus).

- [ ] **Step 6: Commit**

```bash
git add -A && cargo fmt && git commit -m "browser_view: add toolbar with address bar and navigation"
```

---

### Task 6: Terminal panel `+` menu entry and dock routing

**Files:**
- Modify: `crates/terminal_view/src/terminal_panel.rs` (menu at 151-169; add accessor near `active_pane` field, line 78)
- Modify: `crates/browser_view/src/view.rs` (`deploy` dock branch)

**Interfaces:**
- Consumes: `Workspace::panel::<TerminalPanel>(cx)` (workspace.rs:4470), `Workspace::focus_panel::<TerminalPanel>(window, cx)` (workspace.rs:4320), `Pane::add_item(item, activate_pane, focus_item, destination_index, window, cx)` (pane.rs:1346).
- Produces: `TerminalPanel::active_pane(&self) -> &Entity<Pane>` public accessor.

- [ ] **Step 1: Add the menu entry in `terminal_panel.rs`**

In the `ContextMenu::build` block (lines 151-169), after the "Spawn Task" action:

```rust
                                        .action(
                                            "New Browser Tab",
                                            workspace::NewBrowserTab { in_dock: true }.boxed_clone(),
                                        )
```

- [ ] **Step 2: Add the pane accessor**

Next to the `active_pane` field's impl block in `terminal_panel.rs`:

```rust
    pub fn active_pane(&self) -> &Entity<Pane> {
        &self.active_pane
    }
```

If a method named `active_pane` already exists, reuse it and skip this step.

- [ ] **Step 3: Implement the dock branch of `deploy`**

In `crates/browser_view/src/view.rs`, replace the `in_dock` placeholder block:

```rust
        if in_dock {
            if let Some(panel) = workspace.panel::<terminal_view::terminal_panel::TerminalPanel>(cx) {
                workspace.focus_panel::<terminal_view::terminal_panel::TerminalPanel>(window, cx);
                panel.update(cx, |panel, cx| {
                    panel.active_pane().clone().update(cx, |pane, cx| {
                        pane.add_item(Box::new(view), true, true, None, window, cx);
                    });
                });
                return;
            }
        }
        workspace.add_item_to_active_pane(Box::new(view), None, true, window, cx);
```

Adjust the `TerminalPanel` import path to how `terminal_view` exports it (grep `pub use` / `pub mod terminal_panel` in `crates/terminal_view/src/terminal_view.rs`). Note `view` is moved into one branch only — restructure with an early `return` as shown.

- [ ] **Step 4: Compile and manually verify**

Run: `cargo check -p terminal_view -p browser_view`, then `cargo run`.
Verify: the terminal panel `+` menu shows "New Browser Tab"; choosing it opens a browser tab inside the bottom panel next to terminal tabs; the center `+` menu entry still opens in the center.

- [ ] **Step 5: Commit**

```bash
git add -A && cargo fmt && git commit -m "browser_view: open browser tabs from the terminal panel"
```

---

### Task 7: Native view visibility management

**Files:**
- Modify: `crates/browser_view/src/view.rs`

**Interfaces:**
- Consumes: `Item::deactivated` (item.rs:215), `Item::added_to_workspace(&mut self, &mut Workspace, &mut Window, &mut Context<Self>)` (item.rs:360), `Workspace::bottom_dock() -> &Entity<Dock>` (workspace.rs:2191), `Dock::is_open` (dock.rs), `Workspace::panes() -> &[Entity<Pane>]` (workspace.rs:5872), `Pane::index_for_item(&dyn ItemHandle)` (pane.rs:1430), `Item::can_split`/`clone_on_split` (item.rs:263-266).
- Produces: `fn hide_native_view(&self)`, `fn in_center_pane(&self, cx: &mut Context<Self>) -> bool`.

- [ ] **Step 1: Hide on tab deactivation, show on paint**

The canvas paint closure already calls `set_visible(true)` every paint. Add to the `Item` impl:

```rust
    fn deactivated(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.hide_native_view();
        if self.fullscreen {
            // Leaving the tab must not leave the pane chrome hidden.
            self.fullscreen = false;
        }
        cx.notify();
    }
```

And the helpers:

```rust
    fn hide_native_view(&self) {
        if let Some(webview) = &self.webview {
            webview.set_visible(false).ok();
        }
    }

    fn in_center_pane(&self, cx: &mut Context<Self>) -> bool {
        let this: Box<dyn workspace::ItemHandle> = Box::new(cx.entity());
        self.workspace
            .upgrade()
            .map(|workspace| {
                workspace
                    .read(cx)
                    .panes()
                    .iter()
                    .any(|pane| pane.read(cx).index_for_item(this.as_ref()).is_some())
            })
            .unwrap_or(true)
    }
```

(Adjust the `ItemHandle` import/trait-object construction to how `pane.rs` itself calls `index_for_item` — grep a call site and mirror it.)

- [ ] **Step 2: Hide when the bottom dock closes**

Add to the `Item` impl (guard against double subscription with a `dock_observed: bool` field, initialized `false` in `new()`):

```rust
    fn added_to_workspace(
        &mut self,
        workspace: &mut Workspace,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.workspace = workspace.weak_handle();
        if !self.dock_observed {
            self.dock_observed = true;
            let dock = workspace.bottom_dock().clone();
            cx.observe(&dock, |this, dock, cx| {
                if !dock.read(cx).is_open() && !this.in_center_pane(cx) {
                    this.hide_native_view();
                }
            })
            .detach();
        }
    }
```

- [ ] **Step 3: Splitting clones the URL**

```rust
    fn can_split(&self) -> bool {
        true
    }

    fn clone_on_split(
        &self,
        _workspace_id: Option<workspace::WorkspaceId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Task<Option<Entity<Self>>> {
        let workspace = self.workspace.clone();
        let url = self.current_url.clone();
        let view = cx.new(|cx| {
            let mut view = BrowserView::new(workspace, window, cx);
            if !url.is_empty() {
                view.load(&url);
            }
            view
        });
        gpui::Task::ready(Some(view))
    }
```

(Match the exact `clone_on_split` signature from item.rs:266 — including the `Task` return type import.)

- [ ] **Step 4: Compile and manually verify**

Run: `cargo check -p browser_view`, then `cargo run`.
Verify: (a) open a browser tab and a file tab in the same pane — switching tabs shows/hides the page correctly, no floating webview over the editor; (b) open a browser tab in the terminal panel, collapse the panel (`cmd-j`) — the page disappears; reopen — it returns; (c) split the browser tab (`cmd-k v` or drag) — the new pane gets its own copy at the same URL.

- [ ] **Step 5: Commit**

```bash
git add -A && cargo fmt && git commit -m "browser_view: manage native webview visibility"
```

---

### Task 8: Pane-scoped fullscreen (Rust side + keymap)

**Files:**
- Modify: `crates/browser_view/src/view.rs`
- Modify: `assets/keymaps/default-macos.json` (context blocks live around line 1291)

**Interfaces:**
- Consumes: `Pane::set_hide_tab_bar` (Task 3), `in_center_pane` machinery (Task 7), `TerminalPanel::active_pane()` (Task 6).
- Produces: actions `browser::ToggleFullscreen`, `browser::ExitFullscreen`; `fn set_fullscreen(&mut self, fullscreen: bool, window, cx)` — Task 9's IPC handler calls this.

- [ ] **Step 1: Define actions and handlers**

Top of `view.rs`:

```rust
gpui::actions!(browser, [ToggleFullscreen, ExitFullscreen]);
```

Handlers in `impl BrowserView`:

```rust
    fn toggle_fullscreen(&mut self, _: &ToggleFullscreen, window: &mut Window, cx: &mut Context<Self>) {
        self.set_fullscreen(!self.fullscreen, window, cx);
    }

    fn exit_fullscreen(&mut self, _: &ExitFullscreen, window: &mut Window, cx: &mut Context<Self>) {
        if self.fullscreen {
            self.set_fullscreen(false, window, cx);
        } else {
            cx.propagate();
        }
    }

    fn set_fullscreen(&mut self, fullscreen: bool, _window: &mut Window, cx: &mut Context<Self>) {
        if self.fullscreen == fullscreen {
            return;
        }
        self.fullscreen = fullscreen;
        if let Some(pane) = self.containing_pane(cx) {
            pane.update(cx, |pane, cx| pane.set_hide_tab_bar(fullscreen, cx));
        }
        if !fullscreen {
            if let Some(webview) = &self.webview {
                webview
                    .evaluate_script("window.__zedClearFake && window.__zedClearFake()")
                    .ok();
            }
        }
        cx.notify();
    }

    fn containing_pane(&self, cx: &mut Context<Self>) -> Option<Entity<Pane>> {
        let this: Box<dyn workspace::ItemHandle> = Box::new(cx.entity());
        let workspace = self.workspace.upgrade()?;
        let workspace = workspace.read(cx);
        if let Some(pane) = workspace
            .panes()
            .iter()
            .find(|pane| pane.read(cx).index_for_item(this.as_ref()).is_some())
        {
            return Some(pane.clone());
        }
        let panel = workspace.panel::<terminal_view::terminal_panel::TerminalPanel>(cx)?;
        let pane = panel.read(cx).active_pane().clone();
        pane.read(cx).index_for_item(this.as_ref()).map(|_| pane)
    }
```

Register both in `render` next to the existing `.on_action(cx.listener(Self::confirm))`:

```rust
            .on_action(cx.listener(Self::toggle_fullscreen))
            .on_action(cx.listener(Self::exit_fullscreen))
```

Also update `deactivated` (Task 7) to call `self.set_fullscreen(false, window, cx)` instead of setting the flag directly, so the pane tab bar is restored on tab switch.

- [ ] **Step 2: Add keybindings**

In `assets/keymaps/default-macos.json`, add a new context block next to the `"context": "Terminal"` block (~line 1291), matching its formatting:

```json
  {
    "context": "BrowserView",
    "use_key_equivalents": true,
    "bindings": {
      "cmd-shift-enter": "browser::ToggleFullscreen",
      "escape": "browser::ExitFullscreen"
    }
  },
```

- [ ] **Step 3: Compile and manually verify**

Run: `cargo run`.
Verify: with a browser tab focused (click the toolbar first so GPUI has focus), `cmd-shift-enter` hides the toolbar AND the pane's tab bar — the page fills the pane; other splits/docks stay visible. `cmd-shift-enter` again (or `escape`) restores both. In a split layout, only the browser's own pane is affected. `escape` in the address bar when NOT fullscreen does not get swallowed (propagates).

- [ ] **Step 4: Commit**

```bash
git add -A && cargo fmt && git commit -m "browser_view: add pane-scoped fullscreen"
```

---

### Task 9: Injected script — site fullscreen interception, keyboard forwarding, IPC

**Files:**
- Create: `crates/browser_view/src/init_script.js`
- Modify: `crates/browser_view/src/view.rs`

**Interfaces:**
- Consumes: `set_fullscreen` (Task 8), the `WebviewEvent::Ipc` channel arm (Task 4), wry `with_initialization_script`.
- Produces: IPC JSON protocol `{"type": "enterFullscreen" | "exitFullscreen" | "toggleFullscreen"}`.

- [ ] **Step 1: Write the init script**

`crates/browser_view/src/init_script.js`:

```javascript
(function () {
  if (window.__zedBrowserInit) return;
  window.__zedBrowserInit = true;

  const post = (type) => {
    try {
      window.ipc.postMessage(JSON.stringify({ type }));
    } catch (e) {}
  };

  const FAKE = "__zed_fake_fullscreen";
  const HAS_FAKE = "__zed_has_fake_fullscreen";

  function clearFake() {
    document.querySelectorAll("." + FAKE).forEach((el) => el.classList.remove(FAKE));
    document.documentElement.classList.remove(HAS_FAKE);
    document.dispatchEvent(new Event("fullscreenchange"));
    window.dispatchEvent(new Event("resize"));
  }
  window.__zedClearFake = clearFake;

  function enterFake(el) {
    el.classList.add(FAKE);
    document.documentElement.classList.add(HAS_FAKE);
    post("enterFullscreen");
    document.dispatchEvent(new Event("fullscreenchange"));
    window.dispatchEvent(new Event("resize"));
  }

  Element.prototype.requestFullscreen = function () {
    enterFake(this);
    return Promise.resolve();
  };
  Element.prototype.webkitRequestFullscreen = Element.prototype.requestFullscreen;

  Object.defineProperty(Document.prototype, "fullscreenElement", {
    get() {
      return document.querySelector("." + FAKE);
    },
    configurable: true,
  });
  Object.defineProperty(Document.prototype, "webkitFullscreenElement", {
    get() {
      return document.querySelector("." + FAKE);
    },
    configurable: true,
  });

  Document.prototype.exitFullscreen = function () {
    clearFake();
    post("exitFullscreen");
    return Promise.resolve();
  };
  Document.prototype.webkitExitFullscreen = Document.prototype.exitFullscreen;

  window.addEventListener(
    "keydown",
    (e) => {
      if (e.metaKey && e.shiftKey && e.key === "Enter") {
        e.preventDefault();
        post("toggleFullscreen");
      } else if (e.key === "Escape" && document.querySelector("." + FAKE)) {
        e.preventDefault();
        clearFake();
        post("exitFullscreen");
      } else if (e.key === "Escape") {
        post("exitFullscreen");
      }
    },
    true
  );

  function injectStyle() {
    const style = document.createElement("style");
    style.textContent =
      "." + FAKE + " { position: fixed !important; inset: 0 !important; " +
      "width: 100vw !important; height: 100vh !important; " +
      "z-index: 2147483647 !important; background: black !important; } " +
      "." + HAS_FAKE + " { overflow: hidden !important; }";
    (document.head || document.documentElement).appendChild(style);
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", injectStyle);
  } else {
    injectStyle();
  }
})();
```

- [ ] **Step 2: Load the script and handle IPC**

In `new()`, add to the builder chain (before `build_as_child`):

```rust
            .with_initialization_script(include_str!("init_script.js"))
```

Add a pure parse function at module level in `view.rs` (testable without a webview):

```rust
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum IpcAction {
    EnterFullscreen,
    ExitFullscreen,
    ToggleFullscreen,
}

fn parse_ipc(body: &str) -> Option<IpcAction> {
    #[derive(serde::Deserialize)]
    struct IpcMessage {
        r#type: String,
    }
    match serde_json::from_str::<IpcMessage>(body).ok()?.r#type.as_str() {
        "enterFullscreen" => Some(IpcAction::EnterFullscreen),
        "exitFullscreen" => Some(IpcAction::ExitFullscreen),
        "toggleFullscreen" => Some(IpcAction::ToggleFullscreen),
        _ => None,
    }
}

#[cfg(test)]
mod ipc_tests {
    use super::*;

    #[test]
    fn parses_known_messages_and_rejects_garbage() {
        assert_eq!(
            parse_ipc(r#"{"type":"enterFullscreen"}"#),
            Some(IpcAction::EnterFullscreen)
        );
        assert_eq!(
            parse_ipc(r#"{"type":"exitFullscreen"}"#),
            Some(IpcAction::ExitFullscreen)
        );
        assert_eq!(
            parse_ipc(r#"{"type":"toggleFullscreen"}"#),
            Some(IpcAction::ToggleFullscreen)
        );
        assert_eq!(parse_ipc(r#"{"type":"unknown"}"#), None);
        assert_eq!(parse_ipc("not json"), None);
    }
}
```

Run `cargo test -p browser_view` — the new test must pass before wiring. Then replace the `WebviewEvent::Ipc(_body)` arm in `handle_webview_event`:

```rust
            WebviewEvent::Ipc(body) => match parse_ipc(&body) {
                Some(IpcAction::EnterFullscreen) => self.set_fullscreen(true, window, cx),
                Some(IpcAction::ExitFullscreen) => self.set_fullscreen(false, window, cx),
                Some(IpcAction::ToggleFullscreen) => {
                    self.set_fullscreen(!self.fullscreen, window, cx)
                }
                None => {}
            },
```

- [ ] **Step 3: Compile and manually verify the full fullscreen story**

Run: `cargo run`.
Verify on YouTube with a playing video:
1. Click the player's ⛶ fullscreen button → the video fills the **pane** (toolbar + tab bar hidden), NOT the screen; other splits stay visible.
2. `Esc` (while the page has focus) → exits; toolbar and tab bar return; the YouTube player returns to inline layout (player resizes correctly — the dispatched `fullscreenchange`/`resize` events handle this).
3. `cmd-shift-enter` with page focus → toggles pane fullscreen (no video CSS change — just chrome hiding).
4. YouTube's theater mode and normal playback are unaffected.

- [ ] **Step 4: Commit**

```bash
git add -A && cargo fmt && git commit -m "browser_view: intercept site fullscreen into pane fullscreen"
```

---

### Task 10: Final verification and push

**Files:** none new.

- [ ] **Step 1: Automated checks**

Run: `cargo test -p browser_view && cargo check -p workspace -p terminal_view -p zed && cargo fmt --all -- --check`
Expected: all pass.

- [ ] **Step 2: Full manual matrix (`cargo run`)**

- Open from center `+` menu → tab in center; open from terminal panel `+` menu → tab in panel.
- Command palette `browser: new browser tab` works.
- Blank tab focuses address bar; `youtube.com` + Enter → video + audio plays.
- Back/forward/reload buttons; tab title updates.
- Tab switching, panel collapse (`cmd-j`), and splits never leave a floating webview.
- `cmd-shift-enter` / `Esc` pane fullscreen from both GPUI focus and page focus.
- YouTube ⛶ button → pane-contained fullscreen; exit restores player layout.
- Closing the browser tab while fullscreen restores the tab bar (covered by `deactivated` → `set_fullscreen(false)`).

- [ ] **Step 3: Push the branch**

```bash
git push -u origin feat/browser-tab
```

Expected: branch visible on `github.com/muhammedaep/zed`.
