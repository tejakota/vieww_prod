//! Mount, and keep in step.
//!
//! The tree is built once and patched afterwards. A signal write marks its
//! element pending exactly as it does on any other backend; the next animation
//! frame runs the element tree's own rebuild, re-walks, and touches only the
//! parts of the document that actually differ.

use std::cell::RefCell;
use std::rc::Rc;

use vieww_element::ElementTree;
use vieww_widget::WidgetNode;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Document, Element as DomElement};

use crate::tree::{walk, VNode};

/// What can go wrong before the first frame.
#[derive(Debug)]
pub enum DomError {
    /// No `window`, or no `document` on it.
    NoBrowser(&'static str),
    /// No element with the id the caller named.
    NoHost(String),
    /// The DOM refused something — creating a node, setting an attribute.
    Dom(String),
}

impl std::fmt::Display for DomError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoBrowser(what) => write!(f, "no {what}: this needs a browser"),
            Self::NoHost(id) => write!(f, "no element with id {id:?} to mount into"),
            Self::Dom(message) => write!(f, "the DOM refused: {message}"),
        }
    }
}

impl std::error::Error for DomError {}

impl From<JsValue> for DomError {
    fn from(value: JsValue) -> Self {
        Self::Dom(format!("{value:?}"))
    }
}

/// The `requestAnimationFrame` closure, held by the closure itself so it can
/// re-arm, and by the handle so dropping the handle stops the loop.
type FrameSlot = Rc<RefCell<Option<Closure<dyn FnMut()>>>>;

/// A `Canvas` island's mount callback, queued during a patch and run once the
/// element it names is actually in the document.
type Mount = (String, Rc<dyn Fn(&str)>);

/// A mounted page. Dropping it stops the rebuild loop.
pub struct DomHandle {
    _inner: Rc<RefCell<Inner>>,
    _frame: FrameSlot,
}

struct Inner {
    tree: ElementTree,
    document: Document,
    host: DomElement,
    shadow: Vec<VNode>,
    /// Kept alive for as long as the nodes that listen through them.
    listeners: Vec<Closure<dyn FnMut(web_sys::Event)>>,
    /// The click handlers of the render now in the document, by the number
    /// each element carries in `data-vw-click`.
    handlers: Handlers,
    /// The next number to hand out while a render is being applied.
    next_click: u32,
}

type Handlers = Rc<RefCell<Vec<Rc<dyn Fn()>>>>;

/// The entry point.
pub struct DomApp;

impl DomApp {
    /// Build `root` into the element with id `host_id`, and keep it there.
    ///
    /// # Errors
    ///
    /// [`DomError`] if there is no browser, no such element, or the document
    /// refuses a node.
    pub fn mount(host_id: &str, root: impl Into<WidgetNode>) -> Result<DomHandle, DomError> {
        Self::mount_in(host_id, vieww_element::Runtime::new(), root)
    }

    /// [`mount`](Self::mount), in a runtime the caller already has.
    ///
    /// An application's state is signals, and signals are made by a runtime
    /// before there is a widget to read them. `mount` makes the runtime
    /// itself, which leaves an application no way to make its signals first;
    /// this takes the runtime they were made in.
    ///
    /// # Errors
    ///
    /// As [`mount`](Self::mount).
    pub fn mount_in(
        host_id: &str,
        runtime: vieww_element::Runtime,
        root: impl Into<WidgetNode>,
    ) -> Result<DomHandle, DomError> {
        let window = web_sys::window().ok_or(DomError::NoBrowser("window"))?;
        let document = window.document().ok_or(DomError::NoBrowser("document"))?;
        let host = document
            .get_element_by_id(host_id)
            .ok_or_else(|| DomError::NoHost(host_id.to_owned()))?;

        let mut tree = ElementTree::with_runtime(runtime);
        tree.set_root(root);

        let inner = Rc::new(RefCell::new(Inner {
            tree,
            document,
            host,
            shadow: Vec::new(),
            listeners: Vec::new(),
            handlers: Rc::new(RefCell::new(Vec::new())),
            next_click: 0,
        }));
        inner.borrow_mut().delegate()?;

        {
            let mut guard = inner.borrow_mut();
            let next = guard.render();
            guard.begin(&next);
            guard.replace_all(&next)?;
            guard.shadow = next;
        }

        // The rebuild loop. `requestAnimationFrame` rather than a callback on
        // the runtime, for the reason the canvas backend gives: the browser
        // already knows when it is worth doing work, and a tab nobody is
        // looking at is not called back at all.
        let frame: FrameSlot = Rc::new(RefCell::new(None));
        let scheduled = frame.clone();
        let weak = Rc::downgrade(&inner);
        let window_for_loop = window.clone();
        *frame.borrow_mut() = Some(Closure::wrap(Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                let mut guard = inner.borrow_mut();
                if guard.tree.rebuild_pending() > 0 {
                    let next = guard.render();
                    let previous = std::mem::take(&mut guard.shadow);
                    guard.begin(&next);
                    let _ = guard.patch_root(&previous, &next);
                    guard.shadow = next;
                }
            }
            if let Some(closure) = scheduled.borrow().as_ref() {
                let _ = window_for_loop.request_animation_frame(closure.as_ref().unchecked_ref());
            }
        }) as Box<dyn FnMut()>));
        if let Some(closure) = frame.borrow().as_ref() {
            window.request_animation_frame(closure.as_ref().unchecked_ref())?;
        }

        Ok(DomHandle {
            _inner: inner,
            _frame: frame,
        })
    }
}

impl Inner {
    /// One click listener and one key listener on the host, for every
    /// clickable element under it, for the life of the page.
    ///
    /// A listener closed over a handler is a snapshot. The patcher keeps an
    /// element when its tag is unchanged, so a listener attached when the
    /// element was created went on calling the handler of the render that
    /// created it — the previous screen's button, or this screen's with last
    /// frame's state captured in it. Here an element only carries a number,
    /// and the number is looked up in the handlers of the *current* render.
    fn delegate(&mut self) -> Result<(), DomError> {
        fn handler_for(event: &web_sys::Event, handlers: &Handlers) -> Option<Rc<dyn Fn()>> {
            let target: DomElement = event.target()?.dyn_into().ok()?;
            let owner = target.closest("[data-vw-click]").ok()??;
            let index: usize = owner.get_attribute("data-vw-click")?.parse().ok()?;
            let found = handlers.borrow().get(index).cloned();
            found
        }
        let handlers = self.handlers.clone();
        let click = Closure::wrap(Box::new(move |event: web_sys::Event| {
            // The borrow is released before the handler runs: it may set a
            // signal, and nothing here should be held while it does.
            if let Some(handler) = handler_for(&event, &handlers) {
                handler();
            }
        }) as Box<dyn FnMut(web_sys::Event)>);
        self.host
            .add_event_listener_with_callback("click", click.as_ref().unchecked_ref())?;
        self.listeners.push(click);

        let handlers = self.handlers.clone();
        let keys = Closure::wrap(Box::new(move |event: web_sys::Event| {
            let Some(key) = event.dyn_ref::<web_sys::KeyboardEvent>() else {
                return;
            };
            if key.key() != "Enter" && key.key() != " " {
                return;
            }
            // Only for the elements this backend made into buttons; a real
            // `<button>`, `<a>` or `<input>` already answers the keyboard.
            let on_button = event
                .target()
                .and_then(|t| t.dyn_into::<DomElement>().ok())
                .is_some_and(|e| e.get_attribute("role").as_deref() == Some("button"));
            if !on_button {
                return;
            }
            if let Some(handler) = handler_for(&event, &handlers) {
                event.prevent_default();
                handler();
            }
        }) as Box<dyn FnMut(web_sys::Event)>);
        self.host
            .add_event_listener_with_callback("keydown", keys.as_ref().unchecked_ref())?;
        self.listeners.push(keys);
        Ok(())
    }

    /// Start applying `nodes`: their click handlers become the current
    /// ones, numbered in the order `create` and `patch` will meet them.
    fn begin(&mut self, nodes: &[VNode]) {
        fn collect(nodes: &[VNode], into: &mut Vec<Rc<dyn Fn()>>) {
            for node in nodes {
                if let Some(handler) = &node.on_click {
                    into.push(handler.clone());
                }
                collect(&node.children, into);
            }
        }
        let mut all = Vec::new();
        collect(nodes, &mut all);
        *self.handlers.borrow_mut() = all;
        self.next_click = 0;
    }

    /// Give `element` its click number, button semantics and attributes —
    /// or take away the ones the previous render left on it.
    fn dress(
        &mut self,
        element: &DomElement,
        old: Option<&VNode>,
        new: &VNode,
    ) -> Result<(), DomError> {
        if new.on_click.is_some() {
            element.set_attribute("data-vw-click", &self.next_click.to_string())?;
            self.next_click += 1;
            if crate::tree::needs_button_semantics(new) {
                element.set_attribute("tabindex", "0")?;
                element.set_attribute("role", "button")?;
            }
        } else if old.is_some_and(|old| old.on_click.is_some()) {
            element.remove_attribute("data-vw-click")?;
            element.remove_attribute("tabindex")?;
            element.remove_attribute("role")?;
        }
        if let Some(old) = old {
            if old.attrs == new.attrs {
                return Ok(());
            }
            for (name, _) in &old.attrs {
                if !new.attrs.iter().any(|(n, _)| n == name) {
                    element.remove_attribute(name)?;
                }
            }
        }
        for (name, value) in &new.attrs {
            element.set_attribute(name, value)?;
        }
        Ok(())
    }

    fn render(&self) -> Vec<VNode> {
        self.tree
            .root()
            .map_or_else(Vec::new, |root| walk(&self.tree, root))
    }

    fn replace_all(&mut self, nodes: &[VNode]) -> Result<(), DomError> {
        self.host.set_inner_html("");
        self.next_click = 0;
        let mut mounts = Vec::new();
        for node in nodes {
            let created = self.create(node, &mut mounts)?;
            self.host.append_child(&created)?;
        }
        run_mounts(mounts);
        Ok(())
    }

    fn patch_root(&mut self, previous: &[VNode], next: &[VNode]) -> Result<(), DomError> {
        if previous.len() != next.len() {
            return self.replace_all(next);
        }
        let host = self.host.clone();
        let mut mounts = Vec::new();
        for (index, (old, new)) in previous.iter().zip(next).enumerate() {
            let Some(node) = host.child_nodes().item(index as u32) else {
                return self.replace_all(next);
            };
            self.patch(&node, old, new, &mut mounts)?;
        }
        run_mounts(mounts);
        Ok(())
    }

    #[allow(clippy::only_used_in_recursion)]
    fn patch(
        &mut self,
        node: &web_sys::Node,
        old: &VNode,
        new: &VNode,
        mounts: &mut Vec<Mount>,
    ) -> Result<(), DomError> {
        // A canvas is never patched in place: replacing or re-attributing it
        // would restart the application painting into it.
        if old.tag != new.tag || old.canvas.is_some() || new.canvas.is_some() {
            if old.tag != new.tag {
                let replacement = self.create(new, mounts)?;
                if let Some(parent) = node.parent_node() {
                    parent.replace_child(&replacement, node)?;
                }
            }
            return Ok(());
        }
        let Some(element) = node.dyn_ref::<DomElement>() else {
            return Ok(());
        };
        let element = element.clone();
        let element = &element;
        // Where this subtree's click numbers start, in case it turns out to
        // need rebuilding below and `create` has to hand them out again.
        let first_click = self.next_click;
        self.dress(element, Some(old), new)?;
        if old.css != new.css {
            element.set_attribute("style", &new.css)?;
        }
        if old.class != new.class {
            match &new.class {
                Some(class) => element.set_attribute("class", class)?,
                None => element.remove_attribute("class")?,
            }
        }
        if old.text != new.text {
            if let Some(text) = &new.text {
                if new.children.is_empty() {
                    element.set_text_content(Some(text));
                }
            }
        }
        // An image's source, or a link's target: the element is kept when
        // its tag is, so without this a picture that changed (an icon
        // recoloured, a chart redrawn) went on showing the first one.
        if old.href != new.href {
            let name = if new.tag == "img" { "src" } else { "href" };
            match &new.href {
                Some(href) => element.set_attribute(name, href)?,
                None => element.remove_attribute(name)?,
            }
        }
        if old.label != new.label {
            let name = if new.tag == "img" {
                "alt"
            } else {
                "aria-label"
            };
            match &new.label {
                Some(label) => element.set_attribute(name, label)?,
                None => element.remove_attribute(name)?,
            }
        }
        if old.iframe != new.iframe {
            // A changed embed is a *reload* — the browser replaces the
            // frame's content — which is exactly what a `src` change means
            // and what a `srcdoc` change means too. Set both attributes,
            // and the title with them, so the accessible name follows the
            // content it names.
            if let Some(iframe) = &new.iframe {
                if let Some(src) = &iframe.src {
                    element.set_attribute("src", src)?;
                }
                if let Some(srcdoc) = &iframe.srcdoc {
                    element.set_attribute("srcdoc", srcdoc)?;
                }
                element.set_attribute("title", &iframe.title)?;
            }
        }
        if old.children.len() != new.children.len() {
            self.next_click = first_click;
            let created = self.create(new, mounts)?;
            if let Some(parent) = node.parent_node() {
                parent.replace_child(&created, node)?;
            }
            return Ok(());
        }
        for (index, (a, b)) in old.children.iter().zip(&new.children).enumerate() {
            if let Some(child) = node.child_nodes().item(index as u32) {
                self.patch(&child, a, b, mounts)?;
            }
        }
        Ok(())
    }

    fn create(&mut self, node: &VNode, mounts: &mut Vec<Mount>) -> Result<DomElement, DomError> {
        let element = self.document.create_element(node.tag)?;
        if !node.css.is_empty() {
            element.set_attribute("style", &node.css)?;
        }
        if let Some(class) = &node.class {
            element.set_attribute("class", class)?;
        }
        if let Some(id) = &node.id {
            element.set_attribute("id", id)?;
        }
        if let Some(label) = &node.label {
            element.set_attribute(
                if node.tag == "img" {
                    "alt"
                } else {
                    "aria-label"
                },
                label,
            )?;
        }
        if let Some(href) = &node.href {
            element.set_attribute(if node.tag == "img" { "src" } else { "href" }, href)?;
        }
        if let Some(iframe) = &node.iframe {
            if let Some(src) = &iframe.src {
                element.set_attribute("src", src)?;
            }
            if let Some(srcdoc) = &iframe.srcdoc {
                element.set_attribute("srcdoc", srcdoc)?;
            }
            // The one line a screen reader gets from an otherwise opaque
            // iframe; browsers surface it as the frame's accessible name.
            element.set_attribute("title", &iframe.title)?;
            // `loading=lazy` off-screen: an embed below the fold does not
            // contend with the application's own first paint.
            element.set_attribute("loading", "lazy")?;
        }
        if let Some((id, mount)) = &node.canvas {
            mounts.push((id.clone(), mount.clone()));
        }
        self.dress(&element, None, node)?;
        if let Some(text) = &node.text {
            if node.children.is_empty() {
                element.set_text_content(Some(text));
            }
        }
        for child in &node.children {
            let created = self.create(child, mounts)?;
            element.append_child(&created)?;
        }
        Ok(element)
    }
}

/// Canvas islands start after the document has their element, not during the
/// walk that creates it — a `getElementById` from inside `create` would miss.
fn run_mounts(mounts: Vec<Mount>) {
    for (id, mount) in mounts {
        mount(&id);
    }
}
