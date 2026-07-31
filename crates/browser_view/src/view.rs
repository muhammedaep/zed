use std::rc::Rc;

use editor::Editor;
use futures::{StreamExt as _, channel::mpsc};
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    IntoElement, KeyContext, SharedString, Task, WeakEntity, Window, canvas,
};
use ui::prelude::*;
use util::ResultExt as _;
use workspace::{
    NewBrowserTab, Pane, Workspace, WorkspaceId,
    item::{Item, ItemEvent},
};

gpui::actions!(browser, [ToggleFullscreen, ExitFullscreen]);

pub fn init(cx: &mut App) {
    cx.observe_new(|workspace: &mut Workspace, _window, _cx| {
        workspace.register_action(BrowserView::deploy);
    })
    .detach();
}

enum WebviewEvent {
    TitleChanged(String),
    PageLoadChanged,
    Ipc(String),
}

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
    match serde_json::from_str::<IpcMessage>(body)
        .ok()?
        .r#type
        .as_str()
    {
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

pub struct BrowserView {
    webview: Option<Rc<wry::WebView>>,
    focus_handle: FocusHandle,
    workspace: WeakEntity<Workspace>,
    title: SharedString,
    current_url: String,
    can_go_back: bool,
    can_go_forward: bool,
    fullscreen: bool,
    fullscreen_pane: Option<WeakEntity<Pane>>,
    dock_observed: bool,
    address_editor: Entity<Editor>,
}

impl BrowserView {
    pub fn deploy(
        workspace: &mut Workspace,
        action: &NewBrowserTab,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let weak_workspace = workspace.weak_handle();
        let browser_view = cx.new(|cx| BrowserView::new(weak_workspace, window, cx));

        if action.in_dock {
            if let Some(panel) = workspace.panel::<terminal_view::terminal_panel::TerminalPanel>(cx)
            {
                workspace.focus_panel::<terminal_view::terminal_panel::TerminalPanel>(window, cx);
                panel.update(cx, |panel, cx| {
                    panel.active_pane().clone().update(cx, |pane, cx| {
                        pane.add_item(Box::new(browser_view), true, true, None, window, cx);
                    });
                });
                return;
            }
        }
        workspace.add_item_to_active_pane(Box::new(browser_view), None, true, window, cx);
    }

    pub fn new(
        workspace: WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (sender, mut receiver) = mpsc::unbounded::<WebviewEvent>();

        let focus_handle = cx.focus_handle();

        let address_editor = cx.new(|cx| {
            let mut editor = Editor::single_line(window, cx);
            editor.set_placeholder_text("Enter URL", window, cx);
            editor
        });

        cx.on_focus(&focus_handle, window, |this, window, cx| {
            if this.current_url.is_empty() || this.current_url == "about:blank" {
                this.address_editor.update(cx, |editor, cx| {
                    window.focus(&editor.focus_handle(cx), cx);
                });
            } else if let Some(webview) = &this.webview {
                webview.focus().log_err();
            }
        })
        .detach();

        let webview = wry::WebViewBuilder::new()
            .with_url("about:blank")
            .with_bounds(wry::Rect {
                position: wry::dpi::LogicalPosition::new(0.0, 0.0).into(),
                size: wry::dpi::LogicalSize::new(0.0, 0.0).into(),
            })
            .with_document_title_changed_handler({
                let sender = sender.clone();
                move |title| {
                    sender
                        .unbounded_send(WebviewEvent::TitleChanged(title))
                        .log_err();
                }
            })
            .with_on_page_load_handler({
                let sender = sender.clone();
                move |_event, _url| {
                    sender
                        .unbounded_send(WebviewEvent::PageLoadChanged)
                        .log_err();
                }
            })
            .with_ipc_handler(move |request| {
                sender
                    .unbounded_send(WebviewEvent::Ipc(request.body().clone()))
                    .log_err();
            })
            .with_initialization_script(include_str!("init_script.js"))
            .build_as_child(&*window)
            .log_err()
            .map(Rc::new);

        cx.spawn_in(window, async move |this, cx| {
            while let Some(event) = receiver.next().await {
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
            focus_handle,
            workspace,
            title: "New Browser Tab".into(),
            current_url: String::new(),
            can_go_back: false,
            can_go_forward: false,
            fullscreen: false,
            fullscreen_pane: None,
            dock_observed: false,
            address_editor,
        }
    }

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
            webview.focus().log_err();
        }
    }

    pub fn load(&mut self, url: &str) {
        if let Some(webview) = &self.webview {
            webview.load_url(url).log_err();
        }
        self.current_url = url.to_string();
    }

    fn handle_webview_event(
        &mut self,
        event: WebviewEvent,
        window: &mut Window,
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
                    self.current_url = webview.url().log_err().unwrap_or_default();
                    self.can_go_back = webview.can_go_back().log_err().unwrap_or(false);
                    self.can_go_forward = webview.can_go_forward().log_err().unwrap_or(false);
                }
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
                cx.emit(ItemEvent::UpdateTab);
            }
            WebviewEvent::Ipc(body) => match parse_ipc(&body) {
                Some(IpcAction::EnterFullscreen) => self.set_fullscreen(true, window, cx),
                Some(IpcAction::ExitFullscreen) => self.set_fullscreen(false, window, cx),
                Some(IpcAction::ToggleFullscreen) => {
                    self.set_fullscreen(!self.fullscreen, window, cx)
                }
                None => {}
            },
        }
        cx.notify();
    }

    fn dispatch_context(&self) -> KeyContext {
        let mut dispatch_context = KeyContext::new_with_defaults();
        dispatch_context.add("BrowserView");
        dispatch_context
    }

    fn hide_native_view(&self) {
        if let Some(webview) = &self.webview {
            webview.set_visible(false).log_err();
        }
    }

    fn terminal_panel_visible(&self, cx: &App) -> bool {
        let Some(workspace) = self.workspace.upgrade() else {
            return true;
        };
        workspace.read(cx).all_docks().into_iter().any(|dock| {
            let dock = dock.read(cx);
            dock.is_open()
                && dock.active_panel().is_some_and(|panel| {
                    panel
                        .to_any()
                        .downcast::<terminal_view::terminal_panel::TerminalPanel>()
                        .is_ok()
                })
        })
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

    fn toggle_fullscreen(
        &mut self,
        _: &ToggleFullscreen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
        if fullscreen {
            // Cache the pane now, since removing this item from its pane (e.g. closing the tab
            // while fullscreen) happens before `deactivated` fires, so `containing_pane` would
            // no longer find it at exit time.
            if let Some(pane) = self.containing_pane(cx) {
                self.fullscreen_pane = Some(pane.downgrade());
                pane.update(cx, |pane, cx| pane.set_hide_tab_bar(true, cx));
            }
        } else {
            if let Some(pane) = self.fullscreen_pane.take().and_then(|pane| pane.upgrade()) {
                pane.update(cx, |pane, cx| pane.set_hide_tab_bar(false, cx));
            }
            if let Some(webview) = &self.webview {
                webview
                    .evaluate_script("window.__zedClearFake && window.__zedClearFake()")
                    .log_err();
            }
        }
        cx.notify();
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
                webview.set_visible(true).log_err();
                webview
                    .set_bounds(wry::Rect {
                        position: wry::dpi::LogicalPosition::new(
                            bounds.origin.x.to_f64(),
                            bounds.origin.y.to_f64(),
                        )
                        .into(),
                        size: wry::dpi::LogicalSize::new(
                            bounds.size.width.to_f64().max(0.0),
                            bounds.size.height.to_f64().max(0.0),
                        )
                        .into(),
                    })
                    .log_err();
            },
        )
        .size_full()
        .into_any_element()
    }
}

impl Drop for BrowserView {
    // wry's `Drop` removes the webview from its superview but then deliberately leaks the
    // WKWebView, so dropping this view does not stop the page. Navigate away first so a closed
    // tab cannot keep playing audio or making network requests. This teardown belongs here rather
    // than in `Item::on_removed`, which also fires when a tab is moved between panes and must
    // leave the page intact.
    fn drop(&mut self) {
        if let Some(webview) = &self.webview {
            webview.set_visible(false).log_err();
            webview.load_url("about:blank").log_err();
        }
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
                                    webview.go_back().log_err();
                                }
                            })),
                    )
                    .child(
                        IconButton::new("browser-forward", IconName::ArrowRight)
                            .disabled(!self.can_go_forward)
                            .on_click(cx.listener(|this, _, _, _| {
                                if let Some(webview) = &this.webview {
                                    webview.go_forward().log_err();
                                }
                            })),
                    )
                    .child(
                        IconButton::new("browser-reload", IconName::RotateCw).on_click(
                            cx.listener(|this, _, _, _| {
                                if let Some(webview) = &this.webview {
                                    webview.reload().log_err();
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
            .on_action(cx.listener(Self::toggle_fullscreen))
            .on_action(cx.listener(Self::exit_fullscreen))
            .size_full()
            .flex()
            .flex_col()
            .children(toolbar)
            .child(self.render_webview())
    }
}

impl Item for BrowserView {
    type Event = ItemEvent;

    fn tab_content_text(&self, _detail: usize, _cx: &App) -> SharedString {
        self.title.clone()
    }

    fn tab_icon(&self, _window: &Window, _cx: &App) -> Option<Icon> {
        Some(Icon::new(IconName::Public))
    }

    fn to_item_events(event: &Self::Event, f: &mut dyn FnMut(ItemEvent)) {
        f(*event)
    }

    fn telemetry_event_text(&self) -> Option<&'static str> {
        Some("Browser Tab Opened")
    }

    fn deactivated(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hide_native_view();
        // Leaving the tab must not leave the pane chrome hidden.
        self.set_fullscreen(false, window, cx);
        cx.notify();
    }

    fn added_to_workspace(
        &mut self,
        workspace: &mut Workspace,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.workspace = workspace.weak_handle();
        if self.dock_observed {
            return;
        }
        self.dock_observed = true;
        // The terminal panel can live in any dock, and its dock can keep showing a different
        // panel, so every dock is observed and the terminal panel is located when the change
        // actually happens.
        for dock in workspace.all_docks() {
            cx.observe(dock, |this, _dock, cx| {
                if !this.in_center_pane(cx) && !this.terminal_panel_visible(cx) {
                    this.hide_native_view();
                }
            })
            .detach();
        }
    }

    fn can_split(&self) -> bool {
        true
    }

    fn clone_on_split(
        &self,
        _workspace_id: Option<WorkspaceId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Option<Entity<Self>>> {
        let workspace = self.workspace.clone();
        let url = self.current_url.clone();
        let view = cx.new(|cx| {
            let mut view = BrowserView::new(workspace, window, cx);
            if !url.is_empty() {
                view.load(&url);
            }
            view
        });
        Task::ready(Some(view))
    }
}
