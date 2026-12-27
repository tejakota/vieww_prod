// Pointer gestures for a Strand prototype's website. The application draws
// the page; this script reports what the reader's hand did:
//
//   wire({ swipe, action })
//
//   swipe(direction)             a sideways flick: next (1) or previous (-1) section
//   action('drop', what, where)  a [data-drag] element dropped on a [data-drop] one
//   action('slide', what, 0)     a [data-slide] knob dragged to the far end
//
// It also counts numbers up when a screen opens, signs in on Enter, and keeps
// the current section's name in view in the phone's section strip.

export function wire({ swipe, action }) {
  const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;

  // ---- Enter in a sign-in field presses the Sign in button.
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && e.target instanceof HTMLInputElement) {
      const button = document.getElementById('signin');
      if (button) { e.preventDefault(); button.click(); }
    }
    // Enter or Space on a slider completes it, for keyboards.
    const slide = e.target.closest && e.target.closest('[data-slide]');
    if (slide && (e.key === 'Enter' || e.key === ' ')) {
      e.preventDefault();
      action('slide', +slide.dataset.slide, 0);
    }
  });

  // ---- Keep the current section's name in view in the strip.
  const reveal = () => setTimeout(() => {
    const on = document.querySelector('.strip .nav.on');
    if (on) on.scrollIntoView({ inline: 'center', block: 'nearest', behavior: calm ? 'auto' : 'smooth' });
  }, 60);
  addEventListener('click', reveal);
  addEventListener('touchend', reveal, { passive: true });

  // ---- The rail's highlight glides to the current section.
  const glide = () => {
    const rail = document.querySelector('.rail');
    const bar = rail && rail.querySelector('.nav-glide');
    const on = rail && rail.querySelector('.nav.on');
    if (!bar || !on) return;
    const a = on.getBoundingClientRect(), r = rail.getBoundingClientRect();
    bar.style.height = a.height + 'px';
    bar.style.transform = `translateY(${a.top - r.top + rail.scrollTop}px)`;
    rail.classList.add('glides');
  };
  // ---- Text marked as dictated writes itself out once.
  const typeOut = () => {
    for (const el of document.querySelectorAll('.typed')) {
      // Typed already, or typing now: leave it. New text types again.
      if (el.classList.contains('typing') || el.textContent === el.typedFor) continue;
      const full = el.textContent;
      el.typedFor = full;
      if (calm) continue;
      const began = performance.now();
      let wrote = full;
      el.classList.add('typing');
      const frame = (now) => {
        if (el.textContent !== wrote || !el.isConnected) { el.classList.remove('typing'); return; }
        const t = Math.min(1, (now - began) / 2600);
        wrote = t === 1 ? full : full.slice(0, Math.max(1, Math.ceil(full.length * t)));
        el.textContent = wrote;
        if (t < 1) requestAnimationFrame(frame); else el.classList.remove('typing');
      };
      requestAnimationFrame(frame);
    }
  };
  new MutationObserver(() => requestAnimationFrame(() => { glide(); typeOut(); })).observe(document.getElementById('app'), { subtree: true, attributes: true, attributeFilter: ['class'], childList: true });
  addEventListener('resize', glide);

  // ---- Numbers count up when their screen opens.
  document.addEventListener('animationstart', (e) => {
    if (calm || !/^sf-(from|screen)/.test(e.animationName)) return;
    for (const el of e.target.querySelectorAll('.count')) {
      const final = el.textContent;
      const found = final.match(/[\d,]+(\.\d+)?/);
      if (!found) continue;
      const target = parseFloat(found[0].replace(/,/g, ''));
      const decimals = found[1] ? found[1].length - 1 : 0;
      const began = performance.now();
      let wrote = final;
      const frame = (now) => {
        // Someone else changed the number: it is theirs now.
        if (el.textContent !== wrote || !el.isConnected) return;
        const t = Math.min(1, (now - began) / 700);
        const eased = 1 - Math.pow(1 - t, 3);
        wrote = t === 1 ? final : final.replace(found[0], (target * eased).toLocaleString('en-US', { minimumFractionDigits: decimals, maximumFractionDigits: decimals }));
        el.textContent = wrote;
        if (t < 1) requestAnimationFrame(frame);
      };
      requestAnimationFrame(frame);
    }
  });

  // ---- Drag a ticket onto a lane.
  let drag = null;
  const zoneAt = (x, y) => {
    const under = document.elementFromPoint(x, y);
    return under && under.closest('[data-drop]');
  };
  const endDrag = () => {
    if (!drag) return;
    if (drag.ghost) drag.ghost.remove();
    if (drag.over) drag.over.classList.remove('over');
    drag.src.classList.remove('dragging');
    document.documentElement.classList.remove('is-dragging');
    drag = null;
  };
  addEventListener('pointerdown', (e) => {
    if (e.button) return;
    const src = e.target.closest('[data-drag]');
    if (!src) return;
    // A finger scrolls the page unless it starts on the grip.
    if (e.pointerType === 'touch' && !e.target.closest('[data-grip]')) return;
    const box = src.getBoundingClientRect();
    drag = { src, id: +src.dataset.drag, x: e.clientX, y: e.clientY, dx: e.clientX - box.left, dy: e.clientY - box.top, width: box.width, ghost: null, over: null };
  });
  addEventListener('pointermove', (e) => {
    if (!drag) return;
    if (!drag.ghost) {
      if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 6) return;
      const ghost = drag.src.cloneNode(true);
      ghost.removeAttribute('data-drag');
      ghost.classList.add('ghost');
      ghost.style.width = drag.width + 'px';
      (document.querySelector('.strand') || document.body).appendChild(ghost);
      drag.ghost = ghost;
      drag.src.classList.add('dragging');
      document.documentElement.classList.add('is-dragging');
    }
    drag.ghost.style.left = (e.clientX - drag.dx) + 'px';
    drag.ghost.style.top = (e.clientY - drag.dy) + 'px';
    const over = zoneAt(e.clientX, e.clientY);
    if (over !== drag.over) {
      if (drag.over) drag.over.classList.remove('over');
      if (over) over.classList.add('over');
      drag.over = over;
    }
    e.preventDefault();
  });
  addEventListener('pointerup', (e) => {
    if (!drag) return;
    const moved = !!drag.ghost;
    const over = moved ? zoneAt(e.clientX, e.clientY) : null;
    const id = drag.id;
    endDrag();
    if (moved) {
      // The click that follows a drag is not a press of what was under it.
      addEventListener('click', (c) => { c.stopPropagation(); c.preventDefault(); }, { capture: true, once: true });
      setTimeout(() => {}, 0);
      if (over) action('drop', id, +over.dataset.drop);
    }
  });
  addEventListener('pointercancel', endDrag);

  // ---- Slide a knob to the end.
  let slide = null;
  addEventListener('pointerdown', (e) => {
    const track = e.target.closest('[data-slide]');
    if (!track || e.button) return;
    const knob = track.querySelector('.slide-knob');
    if (!knob) return;
    const reach = track.clientWidth - knob.offsetWidth - 8;
    slide = { track, knob, x: e.clientX, reach, at: 0 };
    track.classList.add('dragging');
    track.setPointerCapture && track.setPointerCapture(e.pointerId);
    e.preventDefault();
  });
  addEventListener('pointermove', (e) => {
    if (!slide) return;
    slide.at = Math.max(0, Math.min(slide.reach, e.clientX - slide.x));
    slide.knob.style.transform = `translateX(${slide.at}px)`;
    slide.track.classList.toggle('done', slide.at > slide.reach * 0.86);
  });
  const endSlide = () => {
    if (!slide) return;
    const { track, knob, at, reach } = slide;
    slide = null;
    track.classList.remove('dragging');
    const done = at > reach * 0.86;
    // Spring back either way: if the job completed, the track goes away;
    // if it could not, the knob is back where it started.
    setTimeout(() => { knob.style.transform = ''; track.classList.remove('done'); }, done ? 350 : 0);
    if (done) action('slide', +track.dataset.slide, 0);
  };
  addEventListener('pointerup', endSlide);
  addEventListener('pointercancel', endSlide);

  // ---- A sideways flick moves between sections. Vertical movement is the
  // page's own scroll; so is anything that starts on a part that scrolls or
  // drags sideways itself.
  let start = null;
  addEventListener('touchstart', (e) => {
    const t = e.touches[0];
    const own = e.target.closest && e.target.closest('.strip, input, .noswipe, [data-slide], [data-grip]');
    start = e.touches.length === 1 && !own ? { x: t.clientX, y: t.clientY, at: performance.now() } : null;
  }, { passive: true });
  addEventListener('touchend', (e) => {
    if (!start) return;
    const t = e.changedTouches[0];
    const dx = t.clientX - start.x, dy = t.clientY - start.y, ms = performance.now() - start.at;
    start = null;
    if (Math.abs(dx) > 70 && Math.abs(dx) > 2.2 * Math.abs(dy) && ms < 600) swipe(dx < 0 ? 1 : -1);
  }, { passive: true });
}
