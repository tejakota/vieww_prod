//! The walk: an element tree in, a virtual DOM tree out.
//!
//! This is the DOM's answer to `vieww_render::RenderObjectFactory`. The factory
//! reads the same primitives and builds render objects; this reads them and
//! builds elements and CSS. Neither knows about the other, and a widget written
//! outside this repository takes part in both on the same terms — by being one
//! of the primitives, or by building down to them.

use std::rc::Rc;

use vieww_element::{ElementId, ElementTree};
use vieww_foundation::TextAlign;
use vieww_widget::prelude::*;
use vieww_widget::prelude::{
    Align, AspectRatio, Clip, ClipShape, ColoredBox, Constrained, CursorArea, DecoratedBox, Flex,
    Flexible, GestureDetector, Image as ImageWidget, Offstage, Opacity, Padding, Positioned,
    RichText, Stack, Text, Transformed,
};

use crate::style::{px, text_css, Slot, Style};
use crate::widgets::{Canvas, Styled, Tag};

/// One DOM element, before it is a DOM element.
///
/// Kept as data rather than built straight into the document so a rebuild can
/// diff against the last one and touch only what changed — the same reason the
/// render tree exists between the widget tree and the pixels.
pub struct VNode {
    pub tag: &'static str,
    pub css: String,
    pub class: Option<String>,
    pub text: Option<String>,
    pub href: Option<String>,
    pub id: Option<String>,
    pub label: Option<String>,
    /// `Some` for a `<canvas>` island: the mount callback, run once, after the
    /// element is in the document.
    #[allow(clippy::type_complexity)]
    pub canvas: Option<(String, Rc<dyn Fn(&str)>)>,
    /// `Some` for an `<iframe>` embed: what to load (`src`) or render
    /// (`srcdoc`), and the semantics label.
    ///
    /// An `href` on an `iframe` would be ambiguous with a link's, so the
    /// embed carries its own field — see `walk`'s `WebView` case for why
    /// the DOM turn of an embed is a leaf with no subtree.
    pub iframe: Option<Iframe>,
    pub on_click: Option<Rc<dyn Fn()>>,
    /// Other attributes ([`Tag::attr`]), in the order they were given.
    pub attrs: Vec<(&'static str, String)>,
    pub children: Vec<VNode>,
}

/// An embedded web view's payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Iframe {
    /// The `src` to load, when the embed asked for a URL.
    pub src: Option<String>,
    /// The `srcdoc` to render, when the embed asked for inline HTML.
    pub srcdoc: Option<String>,
    /// What a screen reader is told, because an iframe is opaque to
    /// assistive technology and its `title` attribute is the one line
    /// of description that reaches the user.
    pub title: String,
}

/// Whether an element with a click handler needs button semantics added:
/// anything but a `<button>` or a link is unreachable from the keyboard
/// otherwise — no tab stop, no Enter, and a screen reader announces it as
/// plain text.
pub(crate) fn needs_button_semantics(node: &VNode) -> bool {
    node.on_click.is_some() && node.tag != "button" && !(node.tag == "a" && node.href.is_some())
}

fn escape_into(out: &mut String, text: &str, attribute: bool) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
}

impl VNode {
    /// The subtree as static HTML: the same elements and attributes the live
    /// mount creates, minus what only a live page has — click listeners and
    /// the canvas island's application (its `<canvas>` is emitted, empty).
    ///
    /// What it is for: a page a crawler or a no-JavaScript reader can read
    /// (the canvas backend's honest gap, and this backend's whole advantage),
    /// a snapshot to diff in a test, and a page to screenshot without a wasm
    /// toolchain.
    #[must_use]
    pub fn to_html(&self) -> String {
        let mut out = String::new();
        self.write_html(&mut out);
        out
    }

    fn write_html(&self, out: &mut String) {
        let attr = |out: &mut String, name: &str, value: &str| {
            out.push(' ');
            out.push_str(name);
            out.push_str("=\"");
            escape_into(out, value, true);
            out.push('"');
        };
        out.push('<');
        out.push_str(self.tag);
        if !self.css.is_empty() {
            attr(out, "style", &self.css);
        }
        if let Some(class) = &self.class {
            attr(out, "class", class);
        }
        if let Some(id) = &self.id {
            attr(out, "id", id);
        }
        for (name, value) in &self.attrs {
            attr(out, name, value);
        }
        if let Some(label) = &self.label {
            attr(
                out,
                if self.tag == "img" {
                    "alt"
                } else {
                    "aria-label"
                },
                label,
            );
        }
        if let Some(href) = &self.href {
            attr(out, if self.tag == "img" { "src" } else { "href" }, href);
        }
        if let Some(iframe) = &self.iframe {
            if let Some(src) = &iframe.src {
                attr(out, "src", src);
            }
            if let Some(srcdoc) = &iframe.srcdoc {
                attr(out, "srcdoc", srcdoc);
            }
            attr(out, "title", &iframe.title);
            attr(out, "loading", "lazy");
        }
        if let Some((id, _)) = &self.canvas {
            if self.id.is_none() {
                attr(out, "id", id);
            }
        }
        if needs_button_semantics(self) {
            attr(out, "tabindex", "0");
            attr(out, "role", "button");
        }
        out.push('>');
        if matches!(self.tag, "img" | "br" | "hr" | "input") {
            return;
        }
        if self.children.is_empty() {
            if let Some(text) = &self.text {
                escape_into(out, text, false);
            }
        }
        for child in &self.children {
            child.write_html(out);
        }
        out.push_str("</");
        out.push_str(self.tag);
        out.push('>');
    }

    fn div(css: String) -> Self {
        Self {
            tag: "div",
            css,
            class: None,
            text: None,
            href: None,
            id: None,
            label: None,
            canvas: None,
            iframe: None,
            on_click: None,
            attrs: Vec::new(),
            children: Vec::new(),
        }
    }
}

/// What a walk has accumulated but not yet spent on an element.
#[derive(Default)]
struct Pending {
    style: Style,
    class: Option<String>,
    tag: Option<&'static str>,
    href: Option<String>,
    id: Option<String>,
    label: Option<String>,
    on_click: Option<Rc<dyn Fn()>>,
    attrs: Vec<(&'static str, String)>,
}

impl Pending {
    fn is_bare(&self) -> bool {
        self.style.is_empty()
            && self.class.is_none()
            && self.tag.is_none()
            && self.on_click.is_none()
            && self.id.is_none()
            && self.attrs.is_empty()
    }

    fn spend(self, tag: &'static str) -> VNode {
        VNode {
            tag: self.tag.unwrap_or(tag),
            css: self.style.to_css(),
            class: self.class,
            text: None,
            href: self.href,
            id: self.id,
            label: self.label,
            canvas: None,
            iframe: None,
            on_click: self.on_click,
            attrs: self.attrs,
            children: Vec::new(),
        }
    }
}

/// Translate the subtree at `id`.
///
/// Returns a list because a widget can be layout-transparent — an `Offstage`
/// that is hidden contributes nothing, and a `Composed` element contributes
/// whatever its one child does.
pub fn walk(tree: &ElementTree, id: ElementId) -> Vec<VNode> {
    walk_with(tree, id, Pending::default())
}

/// Carry on into the one child, or — when there is none — spend what has been
/// accumulated on a box of its own.
///
/// The second half is the whole point. A `Container` with a colour, a radius
/// and a size builds to `Constrained > DecoratedBox` with **nothing under it**,
/// so a walk that only recursed returned an empty list and the box vanished:
/// every dot, rule and coloured rectangle on the page disappeared, while the
/// boxes with children stayed. It looked like a styling bug and was a missing
/// base case.
fn descend(tree: &ElementTree, child: Option<ElementId>, pending: Pending) -> Vec<VNode> {
    match child {
        Some(id) => walk_with(tree, id, pending),
        None if pending.is_bare() => Vec::new(),
        None => vec![pending.spend("div")],
    }
}

#[allow(clippy::too_many_lines)]
fn walk_with(tree: &ElementTree, id: ElementId, mut pending: Pending) -> Vec<VNode> {
    let Some(element) = tree.get(id) else {
        return Vec::new();
    };
    let widget = element.widget();
    let children = element.children().to_vec();
    let only = || children.first().copied();

    // ── the escape hatches ────────────────────────────────────────────────
    if let Some(styled) = widget.downcast_ref::<Styled>() {
        if styled.leaf {
            if !styled.css.is_empty() {
                pending.style.raw.push(styled.css.clone());
            }
            if let Some(class) = &styled.class {
                pending.class = Some(class.clone());
            }
            return vec![pending.spend("div")];
        }
        if styled.block {
            let mut inner = Pending::default();
            inner.style.raw.push(styled.css.clone());
            inner.class = styled.class.clone();
            return vec![finish(tree, &children, pending.spend("div"), inner)];
        }
        if !styled.css.is_empty() {
            pending.style.raw.push(styled.css.clone());
        }
        if let Some(class) = &styled.class {
            pending.class = Some(match pending.class.take() {
                Some(existing) => format!("{existing} {class}"),
                None => class.clone(),
            });
        }
        return descend(tree, only(), pending);
    }
    if let Some(tagged) = widget.downcast_ref::<Tag>() {
        // A second tag on one box would be a nesting, so flush first.
        if pending.tag.is_some() {
            return vec![finish(
                tree,
                &children,
                pending.spend("div"),
                Pending {
                    tag: Some(tagged.tag),
                    href: tagged.href.clone(),
                    id: tagged.id.clone(),
                    label: tagged.label.clone(),
                    attrs: tagged.attrs.clone(),
                    ..Pending::default()
                },
            )];
        }
        pending.tag = Some(tagged.tag);
        pending.href = tagged.href.clone().or(pending.href);
        pending.id = tagged.id.clone().or(pending.id);
        pending.label = tagged.label.clone().or(pending.label);
        pending.attrs.extend(tagged.attrs.iter().cloned());
        return descend(tree, only(), pending);
    }
    if let Some(embed) = widget.downcast_ref::<vieww_embed::WebView>() {
        // The embed's DOM turn: a real `<iframe>`, sized as the widget asked
        // (the same contract `Canvas` gets), loaded from the embed's URL or
        // rendered from its HTML. A leaf: the browser owns the subtree, and
        // a walk that descended into it would find nothing it can express.
        let mut node = pending.spend("iframe");
        node.tag = "iframe";
        node.iframe = Some(Iframe {
            src: embed.content().as_url().map(str::to_string),
            srcdoc: embed.content().as_html().map(str::to_string),
            title: format!(
                "web content: {}",
                embed.content().as_url().unwrap_or("inline HTML")
            ),
        });
        node.css.push_str(&format!(
            "display:block;border:none;width:{};height:{};",
            px(embed.view_size().width),
            px(embed.view_size().height)
        ));
        return vec![node];
    }
    if let Some(canvas) = widget.downcast_ref::<Canvas>() {
        let mut node = pending.spend("canvas");
        node.tag = "canvas";
        node.canvas = Some((canvas.id.clone(), canvas.mount.clone()));
        node.id = Some(canvas.id.clone());
        node.css.push_str(&format!(
            "display:block;width:{};height:{};",
            px(canvas.width),
            px(canvas.height)
        ));
        return vec![node];
    }

    // ── layout-transparent primitives: fold in, keep descending ───────────
    if let Some(w) = widget.downcast_ref::<Padding>() {
        if pending.style.has(Slot::Padding) {
            return vec![flush(tree, &children, pending, |p| {
                p.style.padding = Some(w.insets())
            })];
        }
        pending.style.padding = Some(w.insets());
        return descend(tree, only(), pending);
    }
    if let Some(w) = widget.downcast_ref::<ColoredBox>() {
        if pending.style.has(Slot::Background) {
            return vec![flush(tree, &children, pending, |p| {
                p.style.background = Some(w.color());
            })];
        }
        pending.style.background = Some(w.color());
        return descend(tree, only(), pending);
    }
    if let Some(w) = widget.downcast_ref::<DecoratedBox>() {
        let decoration = w.decoration();
        if !pending.style.decorate(&decoration) {
            return vec![flush(tree, &children, pending, |p| {
                p.style.decorate(&decoration);
            })];
        }
        return descend(tree, only(), pending);
    }
    if let Some(w) = widget.downcast_ref::<Constrained>() {
        let c = w.constraints();
        if pending.style.has(Slot::Bounds) || pending.style.has(Slot::Size) {
            return vec![flush(tree, &children, pending, |p| apply_constraints(p, c))];
        }
        apply_constraints(&mut pending, c);
        return descend(tree, only(), pending);
    }
    if let Some(w) = widget.downcast_ref::<Opacity>() {
        if pending.style.has(Slot::Opacity) {
            return vec![flush(tree, &children, pending, |p| {
                p.style.opacity = Some(w.alpha());
            })];
        }
        pending.style.opacity = Some(w.alpha());
        return descend(tree, only(), pending);
    }
    if let Some(w) = widget.downcast_ref::<Transformed>() {
        if pending.style.has(Slot::Transform) {
            return vec![flush(tree, &children, pending, |p| {
                p.style.transform = Some(w.matrix());
            })];
        }
        pending.style.transform = Some(w.matrix());
        return descend(tree, only(), pending);
    }
    if let Some(w) = widget.downcast_ref::<Clip>() {
        pending.style.clip = true;
        if let ClipShape::RRect { radius } = w.shape() {
            if pending.style.radius.is_none() {
                pending.style.radius = Some(*radius);
            }
        }
        return descend(tree, only(), pending);
    }
    if let Some(w) = widget.downcast_ref::<AspectRatio>() {
        pending.style.aspect_ratio = Some(w.ratio());
        return descend(tree, only(), pending);
    }
    if let Some(w) = widget.downcast_ref::<Flexible>() {
        if pending.style.has(Slot::Flex) {
            return vec![flush(tree, &children, pending, |p| {
                p.style.flex = Some(f32::from(w.factor().flex));
            })];
        }
        pending.style.flex = Some(f32::from(w.factor().flex));
        return descend(tree, only(), pending);
    }
    if let Some(w) = widget.downcast_ref::<Positioned>() {
        let p = w.position();
        if p.is_positioned() {
            pending.style.position = Some((p.left, p.top, p.right, p.bottom));
            if let Some(width) = p.width {
                pending.style.width = Some(width);
            }
            if let Some(height) = p.height {
                pending.style.height = Some(height);
            }
        }
        return descend(tree, only(), pending);
    }
    if widget.downcast_ref::<CursorArea>().is_some() {
        pending.style.cursor = Some("pointer");
        return descend(tree, only(), pending);
    }
    if let Some(w) = widget.downcast_ref::<vieww_widget::Semantics>() {
        // What a button is called, for a screen reader and for any script
        // that has to find it: an icon in a circle says nothing by itself.
        // Only a button's, because only it becomes an element of its own; a
        // group's label would land on whatever happened to be drawn first.
        if w.semantic_role() == vieww_widget::SemanticRole::Button {
            pending.label = pending
                .label
                .or_else(|| w.semantic_label().map(str::to_owned));
        }
        return descend(tree, only(), pending);
    }
    if let Some(w) = widget.downcast_ref::<GestureDetector>() {
        let handlers = w.handlers();
        if let Some(tap) = handlers.on_tap.clone() {
            pending.on_click = Some(Rc::new(move || {
                tap(vieww_foundation::TapDetails {
                    position: vieww_foundation::Offset::ZERO,
                    local: vieww_foundation::Offset::ZERO,
                    button: vieww_foundation::PointerButton::Primary,
                    modifiers: vieww_foundation::Modifiers::default(),
                    timestamp: std::time::Duration::ZERO,
                });
            }));
            if pending.style.cursor.is_none() {
                pending.style.cursor = Some("pointer");
            }
        }
        return descend(tree, only(), pending);
    }
    if let Some(w) = widget.downcast_ref::<Offstage>() {
        if w.is_offstage() {
            return Vec::new();
        }
        return descend(tree, only(), pending);
    }
    if let Some(w) = widget.downcast_ref::<Align>() {
        // An `Align` is a one-child flex box in CSS, which is also how `Center`
        // — the widget that produces most of them — is meant to read.
        let a = w.alignment();
        pending.style.raw.push(format!(
            "display:flex;justify-content:{};align-items:{};",
            place(a.x),
            place(a.y)
        ));
        return descend(tree, only(), pending);
    }

    // ── the primitives that need a box of their own ───────────────────────
    if let Some(w) = widget.downcast_ref::<Flex>() {
        let sized = pending.style.has(Slot::Size);
        let mut node = pending.spend("div");
        node.css.push_str(&format!(
            "display:flex;flex-direction:{};justify-content:{};align-items:{};",
            if w.direction() == Axis::Horizontal {
                "row"
            } else {
                "column"
            },
            main_axis(w.main_axis()),
            cross_axis(w.cross_axis()),
        ));
        if w.child_spacing() > 0.0 {
            node.css
                .push_str(&format!("gap:{};", px(w.child_spacing())));
        }
        if w.axis_size() == MainAxisSize::Min && !sized {
            node.css.push_str(if w.direction() == Axis::Horizontal {
                "width:fit-content;"
            } else {
                "height:fit-content;"
            });
        }
        node.children = children.iter().flat_map(|c| walk(tree, *c)).collect();
        return vec![node];
    }
    if let Some(w) = widget.downcast_ref::<vieww_widget::Wrap>() {
        // The browser has this layout already: a flex row that wraps. The
        // reading edge follows the document's direction, as `Wrap`'s does.
        let mut node = pending.spend("div");
        node.css.push_str(&format!(
            "display:flex;flex-wrap:wrap;justify-content:{};align-items:{};",
            match w.line_alignment() {
                vieww_widget::WrapAlignment::Start => "flex-start",
                vieww_widget::WrapAlignment::Center => "center",
                vieww_widget::WrapAlignment::End => "flex-end",
                vieww_widget::WrapAlignment::SpaceBetween => "space-between",
            },
            match w.line_cross_alignment() {
                vieww_widget::WrapCrossAlignment::Start => "flex-start",
                vieww_widget::WrapCrossAlignment::Center => "center",
                vieww_widget::WrapCrossAlignment::End => "flex-end",
            },
        ));
        if w.child_spacing() > 0.0 || w.line_spacing() > 0.0 {
            node.css.push_str(&format!(
                "gap:{} {};",
                px(w.line_spacing()),
                px(w.child_spacing())
            ));
        }
        node.children = children.iter().flat_map(|c| walk(tree, *c)).collect();
        return vec![node];
    }
    if let Some(w) = widget.downcast_ref::<Stack>() {
        // Read before spending: a `Stack` that shares a box with the
        // `Container` above it must not restate the size that box already has.
        // `width:100%` after `width:22px` is what turned a 22-point mark into a
        // full-width one, because the last declaration wins.
        let sized = pending.style.has(Slot::Size);
        let mut node = pending.spend("div");
        node.css.push_str("position:relative;display:grid;");
        if w.stack_fit() == StackFit::Expand && !sized {
            node.css.push_str("width:100%;height:100%;");
        }
        node.children = children
            .iter()
            .flat_map(|c| walk(tree, *c))
            .map(|mut child| {
                // Non-positioned children of a grid stack share one cell, which
                // is what `Stack` means and what `position:absolute` would lose
                // for the child that decides the size.
                if !child.css.contains("position:absolute") {
                    child.css.push_str("grid-area:1/1;");
                }
                child
            })
            .collect();
        return vec![node];
    }
    if let Some(w) = widget.downcast_ref::<Text>() {
        let mut node = pending.spend("span");
        node.css.push_str(&text_css(w.text_style(), w.text_align()));
        // **The author's `display` wins.** `spend` has already written the
        // accumulated style, and a `Styled` that asked for `display:flex` —
        // a badge centring a digit, say — is in there. Appending `display:block`
        // unconditionally overrode it, and the digit sat at the top of its
        // badge on a line box two thirds the badge's height. Anything the tree
        // did not ask for is still a block.
        if !node.css.contains("display:") {
            node.css.push_str("display:block;");
        }
        node.css.push_str("white-space:pre-wrap;");
        if let Some(limit) = w.line_limit() {
            node.css.push_str(&format!(
                "display:-webkit-box;-webkit-line-clamp:{limit};-webkit-box-orient:vertical;overflow:hidden;"
            ));
        }
        node.text = Some(w.data().to_owned());
        return vec![node];
    }
    if let Some(w) = widget.downcast_ref::<RichText>() {
        let base = w.base_style().unwrap_or_else(|| TextStyle::new(15.0));
        let mut node = pending.spend("span");
        node.css.push_str(&text_css(&base, TextAlign::Start));
        if !node.css.contains("display:") {
            node.css.push_str("display:block;");
        }
        node.css.push_str("white-space:pre-wrap;");
        node.children = w
            .spans()
            .iter()
            .map(|span| {
                let style = span.resolved(base);
                let mut child = VNode::div(text_css(&style, TextAlign::Start));
                child.tag = "span";
                child.css.push_str("display:inline;");
                child.text = Some(span.text().to_owned());
                child
            })
            .collect();
        return vec![node];
    }
    if let Some(w) = widget.downcast_ref::<ImageWidget>() {
        let mut node = pending.spend("img");
        node.tag = "img";
        if !node.css.contains("display:") {
            node.css.push_str("display:block;");
        }
        node.css.push_str("object-fit:contain;");
        if let Some(width) = w.image_width() {
            node.css.push_str(&format!("width:{};", px(width)));
        }
        if let Some(height) = w.image_height() {
            node.css.push_str(&format!("height:{};", px(height)));
        }
        node.href = crate::images::data_url(w.data());
        node.label = w.image_label().map(str::to_owned);
        return vec![node];
    }

    if let Some(w) = widget.downcast_ref::<vieww_widget::Painting>() {
        // A painter's vectors, as the browser's own: the recording is
        // translated to SVG (never rasterised) and shown as an image, so an
        // icon or a chart is sharp at any zoom and costs the page no canvas.
        //
        // Only a painting that asks for a size. One that fills its box is
        // told how big that is by a layout pass, and here the browser lays
        // out, after the walk: there is no size to record at. Give such a
        // painting a size (`Painting::sized`), or put it on a `Canvas`.
        let Some(size) = w.requested_size() else {
            return descend(tree, None, pending);
        };
        let mut image = VNode::div(format!(
            "display:block;width:{};height:{};flex:none;",
            px(size.width),
            px(size.height)
        ));
        image.tag = "img";
        image.href = Some(svg_data_url(&w.record(size).to_svg(size)));
        // Decoration, to a screen reader: the box around it carries any name.
        image.label = Some(String::new());
        // Whatever has accumulated above — a size, a fill, a padding, a
        // click — belongs to a box *around* the picture. Spent on the
        // `<img>` itself, a 44-point round button with a 20-point icon in it
        // became a 20-point icon with a border.
        if pending.is_bare() {
            return vec![image];
        }
        let mut outer = pending.spend("div");
        outer.children = vec![image];
        return vec![outer];
    }

    // ── anything else: a `Composed` element, or a primitive this backend has
    //    no opinion about. Descend, keeping whatever has accumulated. ──────
    if children.len() == 1 {
        return walk_with(tree, children[0], pending);
    }
    if children.is_empty() {
        return if pending.is_bare() {
            Vec::new()
        } else {
            vec![pending.spend("div")]
        };
    }
    let mut node = pending.spend("div");
    node.children = children.iter().flat_map(|c| walk(tree, *c)).collect();
    vec![node]
}

/// An SVG document as a `data:` URL.
///
/// Percent-encoded rather than base64: it is a third smaller for markup, and
/// it stays readable in the inspector. Everything outside the unreserved set
/// is escaped, which is more than a browser needs and never wrong.
#[must_use]
pub fn svg_data_url(svg: &str) -> String {
    let mut out = String::with_capacity(svg.len() * 2);
    out.push_str("data:image/svg+xml;charset=utf-8,");
    for byte in svg.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'~'
            | b'/'
            | b':'
            | b'='
            | b',' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Emit the accumulated box, then start a fresh one for the property that did
/// not fit, and carry on into the children.
fn flush(
    tree: &ElementTree,
    children: &[ElementId],
    pending: Pending,
    set: impl FnOnce(&mut Pending),
) -> VNode {
    let mut next = Pending::default();
    set(&mut next);
    finish(tree, children, pending.spend("div"), next)
}

fn finish(tree: &ElementTree, children: &[ElementId], mut outer: VNode, inner: Pending) -> VNode {
    // A box with both dimensions fixed passes them down: under tight
    // constraints a child *is* the size of its parent, which is why a
    // decoration inside a sized box fills it. CSS sizes a child to its
    // content instead, so the fill of a 36-point round day in a calendar
    // came out as tall as its digit. Say what the constraints said.
    let tight = inner.style.width.is_some() && inner.style.height.is_some();
    let mut node = inner.spend("div");
    node.children = children.iter().flat_map(|c| walk(tree, *c)).collect();
    if tight && node.children.len() == 1 {
        let child = &mut node.children[0];
        // A declaration of exactly `width` or `height`; `line-height` and
        // `min-width` are not one.
        let sized = child.css.split(';').any(|d| {
            let d = d.trim_start();
            d.starts_with("width:") || d.starts_with("height:")
        });
        if child.tag != "img" && child.tag != "canvas" && !sized {
            child
                .css
                .push_str("width:100%;height:100%;box-sizing:border-box;");
        }
    }
    outer.children = vec![node];
    outer
}

fn apply_constraints(pending: &mut Pending, c: Constraints) {
    if (c.min_width - c.max_width).abs() < 0.01 && c.max_width.is_finite() {
        pending.style.width = Some(c.max_width);
    } else {
        if c.min_width > 0.0 {
            pending.style.min_width = Some(c.min_width);
        }
        if c.max_width.is_finite() {
            pending.style.max_width = Some(c.max_width);
        }
    }
    if (c.min_height - c.max_height).abs() < 0.01 && c.max_height.is_finite() {
        pending.style.height = Some(c.max_height);
    } else {
        if c.min_height > 0.0 {
            pending.style.min_height = Some(c.min_height);
        }
        if c.max_height.is_finite() {
            pending.style.max_height = Some(c.max_height);
        }
    }
}

fn place(value: f32) -> &'static str {
    if value < -0.5 {
        "flex-start"
    } else if value > 0.5 {
        "flex-end"
    } else {
        "center"
    }
}

fn main_axis(alignment: MainAxisAlignment) -> &'static str {
    match alignment {
        MainAxisAlignment::Start => "flex-start",
        MainAxisAlignment::End => "flex-end",
        MainAxisAlignment::Center => "center",
        MainAxisAlignment::SpaceBetween => "space-between",
        MainAxisAlignment::SpaceAround => "space-around",
        MainAxisAlignment::SpaceEvenly => "space-evenly",
    }
}

fn cross_axis(alignment: CrossAxisAlignment) -> &'static str {
    match alignment {
        CrossAxisAlignment::Start => "flex-start",
        CrossAxisAlignment::End => "flex-end",
        CrossAxisAlignment::Center => "center",
        CrossAxisAlignment::Stretch => "stretch",
        CrossAxisAlignment::Baseline => "baseline",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vieww_embed::{WebContent, WebView};

    /// Walk a widget tree to its VNodes, the way `DomApp` does.
    fn walked(widget: impl Into<vieww_widget::WidgetNode>) -> Vec<VNode> {
        let mut tree = ElementTree::new();
        let root = tree.mount(widget);
        walk(&tree, root)
    }

    #[derive(Debug)]
    struct Dot;

    impl vieww_widget::Painter for Dot {
        fn paint(&self, book: &mut vieww_foundation::Sketchbook, size: vieww_foundation::Size) {
            book.circle(
                vieww_foundation::Offset::new(size.width / 2.0, size.height / 2.0),
                size.width / 2.0,
                vieww_foundation::Color::rgb(255, 0, 0),
            );
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    #[test]
    fn a_sized_painting_is_an_svg_image_and_an_unsized_one_is_nothing() {
        let sized = walked(vieww_widget::Painting::sized(
            vieww_foundation::Size::new(24.0, 24.0),
            Dot,
        ));
        assert_eq!(sized.len(), 1);
        let img = &sized[0];
        assert_eq!(img.tag, "img");
        assert!(
            img.css.contains("width:24px") && img.css.contains("height:24px"),
            "{}",
            img.css
        );
        let src = img.href.as_deref().expect("a source");
        assert!(
            src.starts_with("data:image/svg+xml;charset=utf-8,%3Csvg"),
            "{src}"
        );
        assert!(
            src.contains("ff0000"),
            "the painter's colour is in the drawing"
        );
        assert!(
            !src.contains('<') && !src.contains('"') && !src.contains('#'),
            "escaped for a URL"
        );
        assert!(
            img.to_html().contains("alt=\"\""),
            "decoration is hidden from a screen reader"
        );

        // In a sized, filled box the picture keeps its own size and the box keeps its.
        let boxed = walked(
            Container::new()
                .width(44.0)
                .height(44.0)
                .color(vieww_foundation::Color::rgb(0, 0, 255))
                .child(vieww_widget::Painting::sized(
                    vieww_foundation::Size::new(20.0, 20.0),
                    Dot,
                )),
        );
        assert_eq!(boxed[0].tag, "div");
        assert!(boxed[0].css.contains("width:44px"), "{}", boxed[0].css);
        assert_eq!(boxed[0].children[0].tag, "img");
        assert!(boxed[0].children[0].css.contains("width:20px"));

        assert!(
            walked(vieww_widget::Painting::new(Dot)).is_empty(),
            "no size, no layout pass: nothing to draw at"
        );
    }

    #[test]
    fn a_decoration_inside_a_box_of_fixed_size_fills_it() {
        // Sized twice, so the inner size is flushed into a box of its own
        // and the fill lands on the child of that box.
        let nodes = walked(
            SizedBox::height(44.0).child(
                Container::new()
                    .width(36.0)
                    .height(36.0)
                    .color(vieww_foundation::Color::rgb(0, 0, 255))
                    .child(Text::new("22")),
            ),
        );
        let html = nodes[0].to_html();
        let inner = &nodes[0].children[0];
        assert!(
            inner.css.contains("width:36px") && inner.css.contains("height:36px"),
            "{html}"
        );
        let filled = &inner.children[0];
        assert!(
            filled.css.contains("background-color") && filled.css.contains("height:100%"),
            "{html}"
        );
    }

    #[test]
    fn a_button_says_what_it_is_called() {
        let nodes = walked(
            vieww_widget::Semantics::button("next break").child(
                vieww_widget::GestureDetector::new()
                    .on_tap(|_| {})
                    .child(vieww_widget::ColoredBox::new(vieww_foundation::Color::RED)),
            ),
        );
        let html = nodes[0].to_html();
        assert!(
            html.contains("aria-label=\"next break\"") && html.contains("role=\"button\""),
            "{html}"
        );
    }

    #[test]
    fn a_tappable_box_that_is_not_a_button_gets_a_tab_stop_and_a_role() {
        let tapped = std::rc::Rc::new(std::cell::Cell::new(false));
        let t = tapped.clone();
        let nodes = walked(
            vieww_widget::GestureDetector::new()
                .on_tap(move |_| t.set(true))
                .child(vieww_widget::ColoredBox::new(vieww_foundation::Color::RED)),
        );
        let node = &nodes[0];
        assert!(needs_button_semantics(node));
        let html = node.to_html();
        assert!(
            html.contains("tabindex=\"0\"") && html.contains("role=\"button\""),
            "{html}"
        );
        (node.on_click.as_ref().unwrap())();
        assert!(tapped.get());
        // A link is already reachable; it gets neither.
        let link = VNode {
            tag: "a",
            href: Some("#x".into()),
            on_click: node.on_click.clone(),
            ..VNode::div(String::new())
        };
        assert!(!needs_button_semantics(&link));
    }

    #[test]
    fn palette_colours_become_css_variables_and_others_stay_literal() {
        let ink = vieww_foundation::Color::rgb(0xF8, 0xF4, 0xF2);
        crate::style::set_color_tokens(&[(ink, "ink")]);
        assert_eq!(crate::style::css_color(ink), "var(--ink)");
        assert_eq!(
            crate::style::css_color(vieww_foundation::Color::rgb(1, 2, 3)),
            "#010203"
        );
        crate::style::set_color_tokens(&[]);
        assert_eq!(crate::style::css_color(ink), "#f8f4f2");
    }

    #[test]
    fn static_html_escapes_text_and_attributes() {
        let mut node = VNode::div("color:red".into());
        node.label = Some("a \"quoted\" <label>".into());
        let mut child = VNode::div(String::new());
        child.text = Some("1 < 2 & 3".into());
        node.children.push(child);
        assert_eq!(
            node.to_html(),
            "<div style=\"color:red\" aria-label=\"a &quot;quoted&quot; &lt;label&gt;\">\
             <div>1 &lt; 2 &amp; 3</div></div>"
        );
    }

    #[test]
    fn a_web_view_becomes_an_iframe() {
        let nodes = walked(WebView::new(WebContent::url("https://example.test/embed")));
        assert_eq!(nodes.len(), 1, "a leaf: the browser owns the subtree");
        let node = &nodes[0];
        assert_eq!(node.tag, "iframe");
        let iframe = node.iframe.as_ref().expect("the embed payload");
        assert_eq!(iframe.src.as_deref(), Some("https://example.test/embed"));
        assert!(iframe.srcdoc.is_none());
        assert!(
            node.css.contains("width:320"),
            "sized as asked: {}",
            node.css
        );
        assert!(
            node.label.is_none(),
            "the title rides the iframe payload, not the label slot"
        );
    }

    #[test]
    fn inline_html_takes_the_srcdoc_spelling() {
        let nodes = walked(WebView::new(WebContent::html("<strong>hi</strong>")));
        let iframe = nodes[0].iframe.as_ref().expect("the embed payload");
        assert!(iframe.src.is_none());
        assert_eq!(iframe.srcdoc.as_deref(), Some("<strong>hi</strong>"));
    }

    #[test]
    fn a_sized_embed_sizes_the_frame() {
        let nodes = walked(
            WebView::new(WebContent::url("https://example.test/"))
                .size(vieww_foundation::Size::new(640.0, 360.0)),
        );
        assert!(nodes[0].css.contains("width:640"), "{}", nodes[0].css);
        assert!(nodes[0].css.contains("height:360"), "{}", nodes[0].css);
    }

    #[test]
    fn an_iframe_node_is_comparable_for_patch_decisions() {
        // The patcher diffs `iframe` by equality; two embeds of one URL are
        // equal, an embed of another URL is not.
        let a = walked(WebView::new(WebContent::url("https://a.test/")));
        let b = walked(WebView::new(WebContent::url("https://a.test/")));
        let c = walked(WebView::new(WebContent::url("https://c.test/")));
        assert_eq!(a[0].iframe, b[0].iframe);
        assert_ne!(a[0].iframe, c[0].iframe);
    }
}
