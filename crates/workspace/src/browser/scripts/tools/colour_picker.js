(function () {
  // Colour picker. Mirai sends a picture of what shows (`frame`), so the picker reads real pixels:
  // images, gradients, video and iframes included. A loupe follows the pointer, a click copies the hex.
  // The page's EyeDropper is not used: it only opens on a real click in the page, never from a script.
  const kit = window.__miraiToolKit;
  if (!kit || window.top !== window || window.__miraiTools.colourPicker) return;
  const NAME = 'colour-picker';
  const ZOOM = 10;
  const CELLS = 11;
  const LOUPE = ZOOM * CELLS;
  const MIDDLE = ((CELLS - 1) / 2) * ZOOM;
  const CSS = `
    .hint { position: fixed; left: 50%; top: 12px; transform: translateX(-50%); background: #1f2428; color: #e1e4e8; border: 1px solid #444d56; font-size: 12px; padding: 4px 10px; white-space: nowrap; pointer-events: none; }
    .loupe { position: fixed; display: none; width: ${LOUPE + 2}px; background: #1f2428; border: 1px solid #444d56; pointer-events: none; }
    .zoom { position: relative; width: ${LOUPE}px; height: ${LOUPE}px; }
    .zoom canvas { display: block; width: ${LOUPE}px; height: ${LOUPE}px; image-rendering: pixelated; }
    .centre { position: absolute; left: ${MIDDLE - 1}px; top: ${MIDDLE - 1}px; width: ${ZOOM + 2}px; height: ${ZOOM + 2}px; border: 1px solid #ffffff; outline: 1px solid #000000; }
    .hex { display: flex; align-items: center; gap: 6px; padding: 4px 6px; font-size: 12px; font-family: ui-monospace, Consolas, monospace; }
  `;
  const BLOCKED = ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'auxclick', 'dblclick', 'contextmenu'];
  let state = null;

  const element = (tag, className, text) => {
    const made = document.createElement(tag);
    if (className) made.className = className;
    if (text) made.textContent = text;
    return made;
  };

  const hexOf = (red, green, blue) => '#' + [red, green, blue].map((part) => part.toString(16).padStart(2, '0')).join('');

  // Only when the page picture could not be read: the colour the page's styles give the spot.
  const cssColourAt = (x, y) => {
    const found = kit.elementAt({ clientX: x, clientY: y });
    for (let current = found; current; current = current.parentElement) {
      const background = kit.toHex(getComputedStyle(current).backgroundColor);
      if (background) return background;
    }
    return '#ffffff';
  };

  const pixelAt = (x, y) => {
    const s = state;
    const column = Math.min(s.width - 1, Math.max(0, Math.floor(x * s.scale)));
    const row = Math.min(s.height - 1, Math.max(0, Math.floor(y * s.scale)));
    const at = (row * s.width + column) * 4;
    return hexOf(s.pixels[at], s.pixels[at + 1], s.pixels[at + 2]);
  };

  const colourAt = (x, y) => {
    if (state.pixels) return pixelAt(x, y);
    return state.cssOnly ? cssColourAt(x, y) : null;
  };

  const show = () => {
    const s = state;
    if (!s || !s.point) return;
    const { x, y } = s.point;
    const hex = colourAt(x, y);
    if (!hex) {
      s.loupe.style.display = 'none';
      return;
    }
    s.zoom.style.display = s.pixels ? 'block' : 'none';
    if (s.pixels) {
      const half = (CELLS - 1) / 2;
      s.view.imageSmoothingEnabled = false;
      s.view.fillStyle = '#1f2428';
      s.view.fillRect(0, 0, LOUPE, LOUPE);
      s.view.drawImage(s.source, Math.floor(x * s.scale) - half, Math.floor(y * s.scale) - half, CELLS, CELLS, 0, 0, LOUPE, LOUPE);
    }
    s.swatch.style.background = hex;
    s.hexText.textContent = hex;
    s.loupe.style.display = 'block';
    const box = s.loupe.getBoundingClientRect();
    const left = x + 18 + box.width > window.innerWidth ? x - 18 - box.width : x + 18;
    const top = y + 18 + box.height > window.innerHeight ? y - 18 - box.height : y + 18;
    s.loupe.style.left = `${Math.max(0, left)}px`;
    s.loupe.style.top = `${Math.max(0, top)}px`;
  };

  // Hide the overlay, let the page paint, then ask Mirai for a picture of it.
  const capture = () => {
    const s = state;
    if (!s) return;
    s.pixels = null;
    s.cssOnly = false;
    s.host.style.visibility = 'hidden';
    requestAnimationFrame(() => requestAnimationFrame(() => {
      if (state === s) kit.send({ kind: 'tool-colour-capture' });
    }));
  };

  const ready = (s, hint) => {
    s.host.style.visibility = '';
    s.hint.textContent = hint;
    show();
  };

  const fallBack = (s) => {
    if (state !== s) return;
    s.cssOnly = true;
    ready(s, 'Click to copy a colour (from the page styles) · Esc to cancel');
  };

  const frame = (data) => {
    const s = state;
    if (!s) return;
    let bytes;
    try {
      bytes = Uint8Array.from(atob(data), (character) => character.charCodeAt(0));
    } catch (error) {
      return fallBack(s);
    }
    createImageBitmap(new Blob([bytes], { type: 'image/png' }))
      .then((bitmap) => {
        if (state !== s) return;
        const source = document.createElement('canvas');
        source.width = bitmap.width;
        source.height = bitmap.height;
        const context = source.getContext('2d', { willReadFrequently: true });
        context.drawImage(bitmap, 0, 0);
        const ratio = window.devicePixelRatio || 1;
        const measured = bitmap.width / window.innerWidth;
        s.scale = Math.abs(measured - ratio) / ratio < 0.05 ? ratio : measured;
        s.source = source;
        s.width = bitmap.width;
        s.height = bitmap.height;
        s.pixels = context.getImageData(0, 0, bitmap.width, bitmap.height).data;
        ready(s, 'Click to copy a colour · Esc to cancel');
      })
      .catch(() => fallBack(s));
  };

  const onMove = (event) => {
    state.point = { x: event.clientX, y: event.clientY };
    show();
  };

  const block = (event) => {
    event.preventDefault();
    event.stopImmediatePropagation();
  };

  const onClick = (event) => {
    block(event);
    const hex = colourAt(event.clientX, event.clientY);
    if (!hex) return;
    kit.copy(hex, true);
    stop();
  };

  // What shows has moved: the picture is out of date until a new one comes.
  const onScroll = () => {
    const s = state;
    s.pixels = null;
    s.loupe.style.display = 'none';
    s.hint.textContent = 'Reading the page colours…';
    clearTimeout(s.timer);
    s.timer = setTimeout(capture, 200);
  };

  const stop = () => {
    const s = state;
    if (!s) return;
    state = null;
    clearTimeout(s.timer);
    document.removeEventListener('mousemove', onMove, true);
    document.removeEventListener('click', onClick, true);
    BLOCKED.forEach((name) => document.removeEventListener(name, block, true));
    window.removeEventListener('scroll', onScroll, true);
    window.removeEventListener('resize', onScroll, true);
    if (s.cursor) document.adoptedStyleSheets = document.adoptedStyleSheets.filter((sheet) => sheet !== s.cursor);
    if (s.removeEscape) s.removeEscape();
    kit.close(NAME);
  };

  const crosshair = () => {
    try {
      const sheet = new CSSStyleSheet();
      sheet.replaceSync('* { cursor: crosshair !important; }');
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
      return sheet;
    } catch (error) {
      return null;
    }
  };

  const start = () => {
    const root = kit.open(NAME, CSS);
    const hint = element('div', 'hint', 'Reading the page colours…');
    const loupe = element('div', 'loupe');
    const zoom = element('div', 'zoom');
    const canvas = element('canvas');
    canvas.width = LOUPE;
    canvas.height = LOUPE;
    zoom.append(canvas, element('div', 'centre'));
    const row = element('div', 'hex');
    const swatch = element('span', 'swatch');
    const hexText = element('span');
    row.append(swatch, hexText);
    loupe.append(zoom, row);
    root.append(hint, loupe);
    state = { host: root.host, hint, loupe, zoom, view: canvas.getContext('2d'), swatch, hexText, pixels: null, cssOnly: false, point: null, timer: 0, cursor: crosshair() };
    document.addEventListener('mousemove', onMove, true);
    document.addEventListener('click', onClick, true);
    BLOCKED.forEach((name) => document.addEventListener(name, block, true));
    window.addEventListener('scroll', onScroll, true);
    window.addEventListener('resize', onScroll, true);
    state.removeEscape = kit.onEscape(NAME, stop);
    capture();
  };

  window.__miraiTools.colourPicker = {
    toggle: () => (state ? stop() : start()),
    frame,
    failed: () => state && fallBack(state),
  };
})();
