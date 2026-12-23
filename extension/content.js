// Browsers draw zoom-in and zoom-out themselves, so a Windows cursor scheme cannot replace them.
// This script swaps them on the element under the pointer and puts the page's own value back afterwards.
(() => {
  const api = globalThis.browser ?? chrome;
  const HOTSPOT = 60 / 160; // Centre of the lens
  const CHECK = 150; // Milliseconds between checks while the pointer moves inside one element

  let size = 32;
  let current = null; // { el, ours, value, priority }
  let checked = 0;

  const file = (kind, px) => `url("${api.runtime.getURL(`cursors/zoom-${kind}-${px}.png`)}")`;

  function cursor(kind) {
    const spot = Math.round(size * HOTSPOT);
    const sharp = `image-set(${file(kind, size)} 1x, ${file(kind, size * 2)} 2x) ${spot} ${spot}, zoom-${kind}`;
    return CSS.supports('cursor', sharp) ? sharp : `${file(kind, size)} ${spot} ${spot}, zoom-${kind}`;
  }

  function release() {
    if (!current) return;
    const { el, ours, value, priority } = current;
    current = null;
    // The page may have set its own cursor in the meantime. Then that one stays.
    if (el.style.getPropertyValue('cursor') !== ours) return;
    if (value) el.style.setProperty('cursor', value, priority);
    else el.style.removeProperty('cursor');
    if (!el.getAttribute('style')) el.removeAttribute('style');
  }

  function check(el) {
    checked = performance.now();
    release();
    if (!el?.style || !el.isConnected) return;
    // Only the plain keyword: a site's own zoom picture stays.
    const kind = getComputedStyle(el).cursor.match(/^(?:-webkit-|-moz-)?zoom-(in|out)$/)?.[1];
    if (!kind) return;
    const value = el.style.getPropertyValue('cursor');
    const priority = el.style.getPropertyPriority('cursor');
    el.style.setProperty('cursor', cursor(kind), 'important');
    current = { el, ours: el.style.getPropertyValue('cursor'), value, priority };
  }

  let under = null;
  const listen = (type, fn) => addEventListener(type, fn, { capture: true, passive: true });

  listen('pointerover', e => {
    under = e.composedPath()[0];
    check(under);
  });
  listen('pointermove', e => {
    const el = e.composedPath()[0];
    if (el === under && performance.now() - checked < CHECK) return;
    under = el;
    check(el);
  });
  listen('pointerout', e => {
    if (e.relatedTarget) return;
    under = null;
    release();
  });
  // Viewers usually switch between the two on a click or a key, some of them after an animation.
  for (const type of ['click', 'keyup']) {
    listen(type, () => { for (const wait of [0, 120, 450]) setTimeout(() => under && check(under), wait); });
  }

  api.storage.local.get({ size }).then(saved => { size = saved.size; if (under) check(under); });
  api.storage.onChanged.addListener(changes => {
    if (!changes.size) return;
    size = changes.size.newValue ?? 32;
    if (under) check(under);
  });
})();
