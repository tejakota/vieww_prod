//! **The browser bridge: real HTML under and over the canvas, for everything
//! a canvas cannot be.**
//!
//! A canvas is a picture. The browser cannot select the words in it, find
//! them, read them aloud, translate them or autofill a field drawn in it,
//! and it cannot bring up a phone's keyboard for one. This module keeps a
//! small, invisible HTML document in step with the application's
//! [`SemanticsTree`](vieww_render::SemanticsTree) so that the browser has
//! something real to work on, and feeds what the browser does to that
//! document back into the application:
//!
//! | The browser feature | What stands in for it |
//! |---|---|
//! | select, copy, find in page, screen readers, reader mode | a transparent `<p>` over every label, where the label is drawn |
//! | phone keyboard, IME, paste, autofill, password managers | a real `<input>` over every text field; the field shows what the input holds |
//! | the reader's default font size | `Accessibility::text_scale`, from the root element's computed size |
//! | page translation | the translated words are read back out of the `<p>`s and the application redraws with them ([`translated`](crate::translated)) |
//! | pinch zoom | the visible part of the page is redrawn at the zoomed resolution into a second canvas laid over it |
//!
//! Opt in with [`WebApp::browser_bridge`](crate::WebApp::browser_bridge).
//! The DOM half is plain JavaScript, below, because it is DOM work; this
//! side only serialises the tree and applies what comes back.

use std::collections::HashMap;

use vieww_render::{RenderId, Role, SemanticsNode, SemanticsTree};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = r#"
let root = null, lens = null, canvas = null, send = null;
const live = new Map();
let syncing = false, observer = null, lastScale = 0;

const CSS = `
#vieww-bridge{position:fixed;left:0;top:0;width:100%;height:100%;overflow:hidden;pointer-events:none;z-index:2;margin:0;padding:0;border:0;touch-action:pinch-zoom}
#vieww-bridge .vw-t{position:absolute;margin:0;padding:0;color:transparent;white-space:pre-wrap;overflow:hidden;line-height:1.22;font-family:system-ui,sans-serif;font-weight:400;user-select:none;-webkit-user-select:none;pointer-events:none;cursor:inherit}
@media (hover:hover) and (pointer:fine){#vieww-bridge .vw-t{pointer-events:auto;user-select:text;-webkit-user-select:text}}
#vieww-bridge .vw-t::selection{background:rgba(40,110,235,.32);color:transparent}
#vieww-bridge .vw-f{position:absolute;margin:0;padding:0;border:0;outline:0;background:transparent;opacity:0;font:16px system-ui,sans-serif;pointer-events:auto;touch-action:pinch-zoom}
#vieww-bridge .vw-c{position:absolute;margin:0;padding:0;border:0;background:transparent;opacity:0;pointer-events:none}
#vieww-lens{position:fixed;left:0;top:0;display:none;pointer-events:none;z-index:1;transform-origin:0 0}
`;

function fieldKind(label) {
  const l = (label || '').toLowerCase();
  // [type, inputmode, autocomplete]. Everything but a password is a plain
  // text input with an input mode: `type=email` and friends refuse the
  // selection API, and the caret has to be readable to be mirrored.
  if (l.includes('password') || l.includes('passcode')) return ['password', '', 'current-password'];
  if (l.includes('email') || l.includes('@')) return ['text', 'email', 'username'];
  if (l.includes('phone')) return ['text', 'tel', 'tel'];
  if (l.includes('search')) return ['text', 'search', 'off'];
  return ['text', 'text', 'on'];
}

function fontSize(n) {
  const len = Math.max(1, (n.l || '').length);
  const fit = Math.sqrt((n.w * n.h) / (0.62 * len));
  return Math.max(6, Math.min(n.h / 1.22, fit));
}

function make(n) {
  let el;
  if (n.r === 'field') {
    el = document.createElement('input');
    el.className = 'vw-f';
    const [type, mode, auto] = fieldKind(n.l);
    el.type = type; el.autocomplete = auto; el.name = auto === 'on' ? 'field-' + n.i : auto;
    if (mode) el.inputMode = mode;
    el.setAttribute('data-vw-field', n.i);
    el.setAttribute('autocapitalize', 'none'); el.spellcheck = false;
    const report = () => { if (!syncing && !el._composing) send('input', n.i, el.value, el.selectionStart ?? el.value.length); };
    el.addEventListener('input', report);
    el.addEventListener('compositionstart', () => { el._composing = true; });
    el.addEventListener('compositionend', () => { el._composing = false; report(); });
    el.addEventListener('focus', () => { if (!syncing) send('focus', n.i, '', 0); });
    el.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' || e.key === 'Escape') { send('key', n.i, e.key, 0); return; }
      // Caret keys move the real caret; tell the field where it went.
      if (['ArrowLeft','ArrowRight','Home','End'].includes(e.key)) {
        requestAnimationFrame(() => { if (el.selectionStart === el.selectionEnd) send('caret', n.i, '', el.selectionStart ?? 0); });
      }
    });
    // A click lands the caret at the end in both, so the two never disagree.
    el.addEventListener('pointerup', () => { const e = el.value.length; try { el.setSelectionRange(e, e); } catch (_) {} send('caret', n.i, '', e); });
  } else if (n.r === 'label') {
    el = document.createElement('p');
    el.className = 'vw-t';
    el.setAttribute('data-vw-text', '');
  } else {
    el = document.createElement('div');
    el.className = 'vw-c';
    el.setAttribute('role', n.r);
    el.tabIndex = -1;
    el.addEventListener('click', () => { if (!syncing) send('activate', n.i, '', 0); });
  }
  root.appendChild(el);
  return el;
}

export function vw_bridge_init(canvasId, callback) {
  send = callback;
  canvas = document.getElementById(canvasId);
  const style = document.createElement('style');
  style.textContent = CSS;
  document.head.appendChild(style);
  root = document.createElement('form');
  root.id = 'vieww-bridge';
  root.setAttribute('lang', document.documentElement.lang || 'en');
  root.addEventListener('submit', (e) => e.preventDefault());
  document.body.appendChild(root);
  lens = document.createElement('canvas');
  lens.id = 'vieww-lens';
  lens.setAttribute('aria-hidden', 'true');
  document.body.appendChild(lens);
  if (canvas) { canvas.setAttribute('aria-hidden', 'true'); canvas.style.touchAction = 'pinch-zoom'; }

  // Find-in-page scrolls this clipped box to reveal a match that the
  // application has scrolled out of view. Hand that scroll to the
  // application and put the box back.
  root.addEventListener('scroll', () => {
    const dy = root.scrollTop, dx = root.scrollLeft;
    if (!dy && !dx) return;
    root.scrollTop = 0; root.scrollLeft = 0;
    const x = innerWidth / 2, y = innerHeight / 2;
    (canvas || window).dispatchEvent(new WheelEvent('wheel', { deltaX: dx, deltaY: dy, clientX: x, clientY: y, bubbles: true, cancelable: true }));
  });

  // Find-in-page, a screen reader's cursor or a script may land on a label
  // the application has scrolled out of view. Scroll the application to it.
  document.addEventListener('selectionchange', () => {
    if (syncing) return;
    const sel = getSelection();
    const at = sel && sel.anchorNode && (sel.anchorNode.nodeType === 1 ? sel.anchorNode : sel.anchorNode.parentElement);
    const el = at && at.closest ? at.closest('.vw-t') : null;
    if (!el) return;
    const r = el.getBoundingClientRect();
    if (r.bottom > innerHeight || r.top < 0) {
      const dy = r.top + r.height / 2 - innerHeight / 2;
      (canvas || window).dispatchEvent(new WheelEvent('wheel', { deltaY: dy, clientX: innerWidth / 2, clientY: innerHeight / 2, bubbles: true, cancelable: true }));
    }
  });

  // A translator rewrites the text of the labels in place. Whatever a label
  // says that this side did not write is a translation; send it back.
  observer = new MutationObserver(() => {
    if (syncing) return;
    for (const el of root.querySelectorAll('.vw-t')) {
      const now = el.textContent;
      if (el._sent !== undefined && now !== el._sent && now.trim() !== '') {
        send('translate', '', el._sent + '\u0001' + now, 0);
        el._sent = now;
      }
    }
  });
  observer.observe(root, { subtree: true, childList: true, characterData: true });

  // The reader's own default text size, relative to the usual 16px.
  const scale = () => {
    const px = parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
    const s = Math.round((px / 16) * 100) / 100;
    if (s !== lastScale) { lastScale = s; send('textscale', '', '', s); }
  };
  scale();
  addEventListener('resize', scale);

  // Pinch zoom: where the reader is looking, and how closely.
  const vv = window.visualViewport;
  if (vv) {
    const view = () => {
      const z = vv.scale > 1.01;
      lens.style.display = z ? 'block' : 'none';
      if (z) {
        lens.style.left = vv.offsetLeft + 'px'; lens.style.top = vv.offsetTop + 'px';
        lens.style.width = vv.width + 'px'; lens.style.height = vv.height + 'px';
      }
      send('viewport', '', [vv.scale, vv.offsetLeft, vv.offsetTop, vv.width, vv.height].join(','), 0);
    };
    vv.addEventListener('resize', view);
    vv.addEventListener('scroll', view);
  }
}

export function vw_bridge_sync(json) {
  if (!root) return;
  const data = JSON.parse(json);
  syncing = true;
  const seen = new Set();
  let before = null;
  for (const n of data.nodes) {
    seen.add(n.i);
    let el = live.get(n.i);
    if (el && el._role !== n.r) { el.remove(); el = null; }
    if (!el) { el = make(n); el._role = n.r; live.set(n.i, el); }
    // Keep document order equal to reading order.
    if (before ? before.nextSibling !== el : root.firstChild !== el) root.insertBefore(el, before ? before.nextSibling : root.firstChild);
    before = el;
    const s = el.style;
    s.left = n.x + 'px'; s.top = n.y + 'px'; s.width = n.w + 'px'; s.height = n.h + 'px';
    if (n.r === 'label') {
      s.fontSize = fontSize(n) + 'px';
      if (el._sent !== n.l && el.textContent !== n.l) el.textContent = n.l;
      el._sent = n.l;
    } else if (n.r === 'field') {
      el.setAttribute('aria-label', n.l || '');
      if (n.l) el.placeholder = n.l;
      // A secret's value is not in the tree; the input keeps its own.
      if (el.type !== 'password' && !el._composing && el.value !== (n.v || '')) el.value = n.v || '';
      if (n.f && document.activeElement !== el) el.focus({ preventScroll: true });
    } else {
      el.setAttribute('aria-label', n.l || '');
      if (n.t !== null && n.t !== undefined) el.setAttribute('aria-checked', n.t ? 'true' : 'false');
      el.setAttribute('aria-disabled', n.e ? 'false' : 'true');
    }
  }
  for (const [id, el] of live) if (!seen.has(id)) { el.remove(); live.delete(id); }
  if (observer) observer.takeRecords();
  syncing = false;
}
"#)]
extern "C" {
    pub(crate) fn vw_bridge_init(canvas_id: &str, callback: &JsValue);
    pub(crate) fn vw_bridge_sync(json: &str);
}

/// What the reader's pinch has left in view, in logical pixels of the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Zoom {
    pub(crate) scale: f32,
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

impl Zoom {
    /// Parse `scale,left,top,width,height`. `None` when the page is not
    /// zoomed, or the string is not five positive-enough numbers.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut it = text.split(',').map(|part| part.trim().parse::<f32>().ok());
        let (scale, left, top, width, height) = (
            it.next()??,
            it.next()??,
            it.next()??,
            it.next()??,
            it.next()??,
        );
        (scale > 1.01 && width >= 1.0 && height >= 1.0).then_some(Self {
            scale,
            left,
            top,
            width,
            height,
        })
    }
}

/// The node ids the page was last told about, so that an id coming back from
/// the page can be turned into the node it names.
#[derive(Default)]
pub(crate) struct Mirror {
    ids: HashMap<String, RenderId>,
}

impl Mirror {
    pub(crate) fn lookup(&self, key: &str) -> Option<RenderId> {
        self.ids.get(key).copied()
    }

    /// The tree as the JSON the page side reads, in reading order.
    pub(crate) fn serialise(&mut self, tree: &SemanticsTree) -> String {
        self.ids.clear();
        let mut out = String::with_capacity(4096);
        out.push_str("{\"nodes\":[");
        let mut first = true;
        for id in tree.reading_order() {
            let Some(node) = tree.node(id) else { continue };
            let Some(role) = role_name(node) else {
                continue;
            };
            let key = split_key(&format!("{id:?}")).unwrap_or_default();
            self.ids.insert(key.clone(), id);
            if !first {
                out.push(',');
            }
            first = false;
            let b = node.bounds;
            out.push_str("{\"i\":");
            push_json(&mut out, &key);
            out.push_str(",\"r\":");
            push_json(&mut out, role);
            out.push_str(",\"l\":");
            push_json(&mut out, node.label.as_deref().unwrap_or(""));
            out.push_str(",\"v\":");
            push_json(&mut out, node.value.as_deref().unwrap_or(""));
            out.push_str(&format!(
                ",\"x\":{:.1},\"y\":{:.1},\"w\":{:.1},\"h\":{:.1},\"f\":{},\"e\":{},\"t\":{}}}",
                b.left,
                b.top,
                b.width().max(0.0),
                b.height().max(0.0),
                node.focused,
                node.enabled,
                match node.toggled {
                    Some(true) => "true",
                    Some(false) => "false",
                    None => "null",
                }
            ));
        }
        out.push_str("]}");
        out
    }
}

fn split_key(debug: &str) -> Option<String> {
    let mut numbers = debug
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty());
    let index = numbers.next()?;
    let generation = numbers.next().unwrap_or("0");
    Some(format!("n{index}g{generation}"))
}

fn role_name(node: &SemanticsNode) -> Option<&'static str> {
    Some(match node.role {
        Role::Label => {
            node.label.as_deref().filter(|l| !l.trim().is_empty())?;
            "label"
        }
        Role::TextField => "field",
        Role::Button => "button",
        Role::CheckBox => "checkbox",
        Role::Radio => "radio",
        Role::Switch => "switch",
        Role::Tab => "tab",
        Role::Slider => "slider",
        Role::ProgressBar => "progressbar",
        _ => return None,
    })
}

fn push_json(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}
