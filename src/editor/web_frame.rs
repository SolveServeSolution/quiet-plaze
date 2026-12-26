//! A Google file's page inside a note (嵌入, `embed.rs`), or in a browser an attached PDF or Word file
//! (`file.rs`; the Mac has Quick Look's picture of one): an `<iframe>` over the canvas in a browser,
//! a WKWebView under the window's content on the Mac. Elsewhere there is neither, and a preview is
//! drawn as its card (`SHOWN`). For a link both show only `model::google_doc::embed_url`'s address, and Google decides
//! who may see the file, by the account signed in there.
use gpui::*;

/// Whether this build can show a web page in a note.
pub(super) const SHOWN: bool = cfg!(any(target_os = "macos", target_family = "wasm"));

/// What a frame shows: a Google address, or an attachment.
#[derive(Clone, PartialEq)]
pub(super) enum Page { Url(String), #[cfg(target_family = "wasm")] File(std::path::PathBuf) }

/// `page`, as large as what it is in; let go of once it is no longer drawn.
#[derive(IntoElement)]
pub(super) struct WebFrame { pub key: u64, pub page: Page, pub title: SharedString }

#[cfg(not(any(target_os = "macos", target_family = "wasm")))]
impl RenderOnce for WebFrame {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement { let _ = (self.key, self.page, self.title); div() }
}

#[cfg(target_family = "wasm")]
impl RenderOnce for WebFrame {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (page, title) = (self.page.clone(), self.title.clone());
        let frame = window.use_keyed_state(("web-frame", self.key), cx, |_, _| web::Frame::new(page, &title));
        let page = self.page;
        frame.update(cx, |f, _| if f.page != page { *f = web::Frame::new(page, &self.title) });
        canvas(|b, window, _| window.insert_hitbox(b, HitboxBehavior::Normal), move |b, hitbox, window, cx| {
            let seen = b.intersect(&window.content_mask().bounds);
            // once this frame is the one on screen: what it drew over the page is known then
            window.defer(cx, move |window, cx| {
                let covered = web::points(seen).any(|p| !hitbox.is_hovered_at(p, window));
                frame.read(cx).place(b, seen, !covered);
            });
        }).size_full()
    }
}

#[cfg(target_family = "wasm")]
mod web {
    use gpui::*;
    use super::Page;
    use std::{cell::RefCell, rc::Rc};

    /// Dropped with the element's state, when the block is no longer drawn: the page goes too.
    pub(super) struct Frame { pub(super) page: Page, el: Option<web_sys::Element>, blob: Rc<RefCell<Blob>> }

    /// An attachment's `blob:` address, once read; `gone`: the frame went first.
    #[derive(Default)]
    struct Blob { url: Option<String>, gone: bool }

    impl Frame {
        pub(super) fn new(page: Page, title: &str) -> Self {
            let blob = Rc::<RefCell<Blob>>::default();
            let el = (|| {
                let doc = web_sys::window()?.document()?;
                let el = doc.create_element("iframe").ok()?;
                // It can sign in and open a tab, but never move this page elsewhere.
                if let Page::Url(url) = &page { for (k, v) in [("src", url.as_str()), ("sandbox", "allow-scripts allow-same-origin allow-forms allow-popups allow-popups-to-escape-sandbox allow-storage-access-by-user-activation"),
                    ("referrerpolicy", "no-referrer"), ("allow", "fullscreen")] { el.set_attribute(k, v).ok()?; } }
                for (k, v) in [("title", title), ("style", "display:none")] { el.set_attribute(k, v).ok()?; }
                doc.query_selector("body").ok()??.append_child(&el).ok()?;
                Some(el)
            })();
            if let (Page::File(path), Some(el)) = (&page, el.clone()) {
                let blob = blob.clone();
                crate::platform::file_page(path.clone(), Box::new(move |url, markup| {
                    if blob.borrow().gone { let _ = web_sys::Url::revoke_object_url(&url); return }
                    // (the browser's PDF viewer doesn't run in a sandbox)
                    if markup { let _ = el.set_attribute("sandbox", ""); }
                    // a PDF as wide as the frame, without the list of its pages
                    let _ = el.set_attribute("src", &if markup { url.clone() } else { format!("{url}#navpanes=0&view=FitH") });
                    blob.borrow_mut().url = Some(url);
                }));
            }
            Self { page, el, blob }
        }

        /// Over `b`, clipped to `seen`; not at all while something of the app's is in front of it, as
        /// the canvas the app draws on is behind every element of the page.
        pub(super) fn place(&self, b: Bounds<Pixels>, seen: Bounds<Pixels>, clear: bool) {
            let Some(el) = &self.el else { return };
            // under a link's header; over an attachment's name
            let round = if matches!(self.page, Page::File(_)) { "4px 4px 0 0" } else { "0 0 6px 6px" };
            let show = if clear && !seen.is_empty() { "visible" } else { "hidden" };
            let f = |p: Pixels| f32::from(p);
            let style = format!("position:fixed;border:0;background:#fff;border-radius:{round};left:{}px;top:{}px;width:{}px;height:{}px;clip-path:inset({}px {}px {}px {}px);visibility:{show}",
                f(b.left()), f(b.top()), f(b.size.width), f(b.size.height),
                f(seen.top() - b.top()), f(b.right() - seen.right()), f(b.bottom() - seen.bottom()), f(seen.left() - b.left()));
            if el.get_attribute("style").as_deref() != Some(&style) { let _ = el.set_attribute("style", &style); }
        }
    }

    impl Drop for Frame {
        fn drop(&mut self) {
            if let Some(el) = &self.el { el.remove() }
            let mut b = self.blob.borrow_mut();
            b.gone = true;
            if let Some(url) = b.url.take() { let _ = web_sys::Url::revoke_object_url(&url); }
        }
    }

    /// Points spread over `b`, no further apart than the smallest thing drawn over a page (a toolbar).
    pub(super) fn points(b: Bounds<Pixels>) -> impl Iterator<Item = Point<Pixels>> {
        let n = |len: Pixels| (f32::from(len) / 24.).ceil().max(1.) as usize;
        let (nx, ny) = (n(b.size.width), n(b.size.height));
        (0..nx * ny).map(move |i| point(b.left() + b.size.width * ((i % nx) as f32 + 0.5) * (1. / nx as f32), b.top() + b.size.height * ((i / nx) as f32 + 0.5) * (1. / ny as f32)))
    }
}

#[cfg(target_os = "macos")]
impl RenderOnce for WebFrame {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let page = window.use_keyed_state(("web-frame", self.key), cx, native::Page::new);
        let _ = self.title;
        let Page::Url(url) = self.page;
        let view = page.update(cx, |p, _| p.as_mut().map(|p| p.show(&url)));
        div().size_full().children(view)
    }
}

#[cfg(target_os = "macos")]
mod native {
    use gpui::*;
    use crate::printing::native::ns_string;
    use core_graphics::geometry::{CGPoint, CGRect, CGSize};
    use futures::{StreamExt, channel::mpsc::{UnboundedSender, unbounded}};
    use objc::{class, msg_send, sel, sel_impl, declare::ClassDecl, rc::StrongPtr, runtime::{Class, Object, Sel}};
    use std::{cell::RefCell, collections::HashMap, ffi::CStr, ptr::NonNull};

    thread_local! { static LINKS: RefCell<HashMap<usize, UnboundedSender<String>>> = Default::default(); }

    /// Whether the frame itself may go to `url`: Google's own pages (the file, and signing in to see it).
    pub(super) fn google(url: &str) -> bool {
        let Some(host) = url.strip_prefix("https://").and_then(|r| r.split(['/', '?', '#']).next()) else { return false };
        host == "google.com" || host.ends_with(".google.com") || host.ends_with(".googleusercontent.com")
    }

    // The page stays on Google; a link in the file opens in the browser, as one in the note does.
    extern "C" fn decide(this: &Object, _: Sel, _: *mut Object, action: *mut Object, reply: *mut Object) {
        unsafe {
            let request: *mut Object = msg_send![action, request];
            let url: *mut Object = msg_send![request, URL];
            let text: *mut Object = msg_send![url, absoluteString];
            let utf8: *const std::ffi::c_char = if text.is_null() { std::ptr::null() } else { msg_send![text, UTF8String] };
            let url = if utf8.is_null() { String::new() } else { CStr::from_ptr(utf8).to_string_lossy().into_owned() };
            let target: *mut Object = msg_send![action, targetFrame];
            let main: objc::runtime::BOOL = if target.is_null() { objc::runtime::NO } else { msg_send![target, isMainFrame] };
            let kind: isize = msg_send![action, navigationType];
            let inner = !target.is_null() && main == objc::runtime::NO;
            let allow = inner || !target.is_null() && google(&url);
            // (0: a link clicked, never a page's own script moving it)
            if !allow && kind == 0 { LINKS.with(|l| if let Some(tx) = l.borrow().get(&(this as *const _ as usize)) { let _ = tx.unbounded_send(url); }) }
            (*reply.cast::<block2::Block<dyn Fn(isize)>>()).call((allow as isize,));
        }
    }

    fn delegate() -> &'static Class {
        if let Some(c) = Class::get("QuietWebFrameDelegate") { return c }
        let mut c = ClassDecl::new("QuietWebFrameDelegate", class!(NSObject)).expect("web frame delegate");
        unsafe { c.add_method(sel!(webView:decidePolicyForNavigationAction:decisionHandler:), decide as extern "C" fn(&Object, Sel, *mut Object, *mut Object, *mut Object)); }
        c.register()
    }

    pub(super) struct Page { view: NativeView, web: StrongPtr, delegate: StrongPtr, url: String }

    impl Drop for Page { fn drop(&mut self) { LINKS.with(|l| l.borrow_mut().remove(&(*self.delegate as usize))); } }

    impl Page {
        pub(super) fn new(window: &mut Window, cx: &mut Context<Option<Self>>) -> Option<Self> {
            // The app's own website data, kept: signing in to Google once holds for every preview.
            // (HTML blocks have a store of their own that is never kept, so they can't reach it.)
            unsafe {
                let config = StrongPtr::new(msg_send![class!(WKWebViewConfiguration), new]);
                let delegate = StrongPtr::new(msg_send![delegate(), new]);
                let web: *mut Object = msg_send![class!(WKWebView), alloc];
                let web = StrongPtr::new(msg_send![web, initWithFrame: CGRect::new(&CGPoint::new(0., 0.), &CGSize::new(1., 1.)) configuration: *config]);
                let _: () = msg_send![*web, setNavigationDelegate: *delegate];
                let view = NativeView::new(NonNull::new((*web).cast())?, window, cx).ok()?;
                view.reserve_action::<crate::shell::FindInDoc>();
                view.set_background(gpui::white(), cx);
                let (tx, mut rx) = unbounded();
                LINKS.with(|l| l.borrow_mut().insert(*delegate as usize, tx));
                cx.spawn(async move |_, cx| while let Some(url) = rx.next().await { cx.update(|cx| { crate::urls::open(cx, &url); }); }).detach();
                Some(Self { view, web, delegate, url: String::new() })
            }
        }

        pub(super) fn show(&mut self, url: &str) -> NativeView {
            if self.url != url {
                self.url = url.to_string();
                unsafe {
                    let url: *mut Object = msg_send![class!(NSURL), URLWithString: ns_string(url)];
                    let request: *mut Object = msg_send![class!(NSURLRequest), requestWithURL: url];
                    let _: *mut Object = msg_send![*self.web, loadRequest: request];
                }
            }
            self.view.clone()
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    #[::core::prelude::v1::test]
    fn a_frame_stays_on_google() {
        for u in ["https://docs.google.com/document/d/x/preview", "https://accounts.google.com/v3/signin", "https://lh3.googleusercontent.com/a"] { assert!(super::native::google(u), "{u}") }
        for u in ["http://docs.google.com/x", "https://evil.com/docs.google.com", "https://google.com.evil.com/", "https://evilgoogle.com/", "https://x@evil.com/.google.com", "file:///etc/passwd", "javascript:1"] { assert!(!super::native::google(u), "{u}") }
    }
}
