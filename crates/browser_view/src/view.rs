use std::rc::Rc;

use futures::{StreamExt as _, channel::mpsc};
use gpui::{
    AnyElement, App, AppContext as _, Context, EventEmitter, FocusHandle, Focusable, IntoElement,
    KeyContext, SharedString, WeakEntity, Window, canvas,
};
use ui::prelude::*;
use util::ResultExt as _;
use workspace::{
    NewBrowserTab, Workspace,
    item::{Item, ItemEvent},
};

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

pub struct BrowserView {
    webview: Option<Rc<wry::WebView>>,
    focus_handle: FocusHandle,
    #[allow(dead_code)]
    workspace: WeakEntity<Workspace>,
    title: SharedString,
    current_url: String,
    can_go_back: bool,
    can_go_forward: bool,
    #[allow(dead_code)]
    fullscreen: bool,
}

impl BrowserView {
    pub fn deploy(
        workspace: &mut Workspace,
        _action: &NewBrowserTab,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let weak_workspace = workspace.weak_handle();
        let browser_view = cx.new(|cx| BrowserView::new(weak_workspace, window, cx));
        workspace.add_item_to_active_pane(Box::new(browser_view), None, true, window, cx);
    }

    pub fn new(
        workspace: WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (sender, mut receiver) = mpsc::unbounded::<WebviewEvent>();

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
            webview.load_url(url).log_err();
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
                    self.current_url = webview.url().log_err().unwrap_or_default();
                    self.can_go_back = webview.can_go_back().log_err().unwrap_or(false);
                    self.can_go_forward = webview.can_go_forward().log_err().unwrap_or(false);
                }
                cx.emit(ItemEvent::UpdateTab);
            }
            WebviewEvent::Ipc(_body) => {}
        }
        cx.notify();
    }

    fn dispatch_context(&self) -> KeyContext {
        let mut dispatch_context = KeyContext::new_with_defaults();
        dispatch_context.add("BrowserView");
        dispatch_context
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
        Some(Icon::new(IconName::Public))
    }

    fn to_item_events(event: &Self::Event, f: &mut dyn FnMut(ItemEvent)) {
        f(*event)
    }

    // wry's `Drop` removes the webview from its superview but then deliberately leaks the
    // WKWebView, so dropping this item does not stop the page. Navigate away first so a closed
    // tab cannot keep playing audio or making network requests.
    fn on_removed(&self, _cx: &mut Context<Self>) {
        if let Some(webview) = &self.webview {
            webview.set_visible(false).log_err();
            webview.load_url("about:blank").log_err();
        }
    }

    fn telemetry_event_text(&self) -> Option<&'static str> {
        Some("Browser Tab Opened")
    }
}
