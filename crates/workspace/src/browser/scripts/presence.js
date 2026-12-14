// Agent presence: every agent working in the page has its own named cursor, like collaborators in Figma.
// Mirai calls setAgent({ id, name, hue }) before each command; page_core.js calls show(element) when it acts.
// Colours are soft OKLCH pastels of the agent's hue: fill oklch(0.87 0.09 h), ink oklch(0.27 0.05 h).
(() => {
  if (window.__miraiPresence || window.top !== window) return;

  const MAX_CURSORS = 20;
  const FADE_AFTER_MS = 20000;
  const GLIDE = 'transform 520ms cubic-bezier(.22,.9,.24,1), opacity 300ms';
  const DEFAULT_AGENT = { id: 'mirai', name: 'mirai', hue: 230 };
  const MONO = '400 10px/14px "PP Neue Montreal Mono", "Geist Mono", ui-monospace, "SF Mono", Menlo, Consolas, monospace';

  // Muted pastels like the reference (bright hare = rgb(181 181 117) ≈ oklch(0.76 0.07 105)); near-black name text.
  const soft = (hue, alpha = 1) => 'oklch(0.76 0.07 ' + hue + ' / ' + alpha + ')';
  const ink = () => 'oklch(0.22 0 0)';
  const deep = (hue, alpha = 1) => 'oklch(0.2 0.02 ' + hue + ' / ' + alpha + ')';

  const cursors = new Map();
  let current = DEFAULT_AGENT;
  let layer = null;
  let roster = null;

  const ensureLayer = () => {
    if (layer && layer.isConnected) return layer;
    layer = document.createElement('div');
    layer.setAttribute('data-mirai-presence', '');
    layer.style.cssText = 'position:fixed;inset:0;pointer-events:none;z-index:2147483646;';
    roster = document.createElement('div');
    roster.style.cssText = 'position:fixed;left:12px;bottom:12px;display:flex;gap:4px;align-items:center;transition:opacity 300ms;opacity:0;';
    layer.appendChild(roster);
    document.documentElement.appendChild(layer);
    return layer;
  };

  // The peer cursor from carterogunsola.com: a rounded outline arrow plus a short corner stroke, 22px,
  // 1.5px stroke, soft shadow. Its tip is at (17.4, 4.6) of the 22px box; `TIP` lines it up with the target.
  const TIP = { x: 17.4, y: 4.6 };
  // Built with DOM calls, not innerHTML: pages with Trusted Types (Gemini, Google) refuse HTML strings.
  const POINTER_PATHS = [
    'M10.3739 12.7752L5.90868 11.0286C4.59639 10.5153 4.65197 8.63955 5.99235 8.20483L17.7034 4.40666C18.8685 4.02878 19.9708 5.13113 19.593 6.29625L15.7948 18.0073C15.3601 19.3477 13.4843 19.4032 12.971 18.0909L11.2244 13.6257C11.072 13.236 10.7636 12.9277 10.3739 12.7752Z',
    'M3 14L7.39513 15.7762C7.77231 15.9286 8.07141 16.2277 8.22383 16.6049L10 21',
  ];
  const SVG_NS = 'http://www.w3.org/2000/svg';
  const pointerSvg = (hue) => {
    const svg = document.createElementNS(SVG_NS, 'svg');
    for (const [name, value] of [['width', '22'], ['height', '22'], ['viewBox', '0 0 24 24'], ['fill', 'none']]) svg.setAttribute(name, value);
    svg.style.cssText = 'display:block;filter:drop-shadow(0 1px 2px rgba(0,0,0,.18));color:' + soft(hue);
    for (const shape of POINTER_PATHS) {
      const path = document.createElementNS(SVG_NS, 'path');
      for (const [name, value] of [['d', shape], ['stroke', 'currentColor'], ['stroke-width', '1.5'], ['stroke-linecap', 'round'], ['stroke-linejoin', 'round']]) path.setAttribute(name, value);
      svg.appendChild(path);
    }
    return svg;
  };

  const makeCursor = (agent) => {
    const pointer = document.createElement('div');
    pointer.style.cssText = 'position:absolute;left:0;top:0;opacity:0;transition:' + GLIDE + ';transform:translate(' + (innerWidth - 40) + 'px,' + (innerHeight - 40) + 'px);';
    pointer.appendChild(pointerSvg(agent.hue));
    const label = document.createElement('div');
    label.style.cssText = 'position:absolute;left:16px;top:18px;padding:2px 6px;border-radius:4px;white-space:nowrap;letter-spacing:0.2px;font:' + MONO + ';color:' + ink(agent.hue) + ';background:' + soft(agent.hue) + ';';
    label.textContent = agent.name;
    pointer.appendChild(label);
    const frame = document.createElement('div');
    frame.style.cssText = 'position:absolute;border-radius:8px;opacity:0;transition:all 520ms cubic-bezier(.22,.9,.24,1),opacity 300ms;border:1.5px solid ' + soft(agent.hue, 0.9) + ';box-shadow:0 0 0 4px ' + soft(agent.hue, 0.18) + ';';
    ensureLayer().appendChild(frame);
    layer.appendChild(pointer);
    return { agent, pointer, label, frame, timer: 0, lastSeen: Date.now() };
  };

  const removeCursor = (id) => {
    const cursor = cursors.get(id);
    if (!cursor) return;
    cursor.pointer.remove();
    cursor.frame.remove();
    cursors.delete(id);
  };

  const oldestId = () => [...cursors.values()].sort((first, second) => first.lastSeen - second.lastSeen)[0].agent.id;

  const drawRoster = () => {
    if (!roster) return;
    const visible = [...cursors.values()].filter((cursor) => cursor.pointer.style.opacity === '1');
    roster.style.opacity = visible.length > 1 ? '1' : '0';
    roster.replaceChildren(
      ...visible.map((cursor) => {
        const chip = document.createElement('div');
        chip.textContent = cursor.agent.name;
        chip.style.cssText = 'padding:2px 6px;border-radius:3px;font:' + MONO + ';color:' + ink(cursor.agent.hue) + ';background:' + soft(cursor.agent.hue) + ';';
        return chip;
      }),
    );
  };

  const setAgent = (agent) => {
    current = agent && agent.id ? { id: agent.id, name: agent.name, hue: Number(agent.hue) || DEFAULT_AGENT.hue } : DEFAULT_AGENT;
    return { agent: current.name };
  };

  const cursorOf = (agent) => {
    let cursor = cursors.get(agent.id);
    if (!cursor) {
      if (cursors.size >= MAX_CURSORS) removeCursor(oldestId());
      cursor = makeCursor(agent);
      cursors.set(agent.id, cursor);
    }
    return cursor;
  };

  // Glides the current agent's cursor to the element and frames it. Cursors of different agents on the
  // same element sit a few pixels apart, so all of them stay visible. `keep` holds it on screen (guides).
  const show = (element, keep) => {
    if (!element) return null;
    const cursor = cursorOf(current);
    cursor.label.textContent = current.name;
    cursor.lastSeen = Date.now();
    const box = element.getBoundingClientRect();
    const spread = ([...cursors.keys()].indexOf(current.id) % 5) * 7;
    const x = box.left + Math.min(box.width / 2, 40) + spread - TIP.x;
    const y = box.top + Math.min(box.height / 2, 20) + spread - TIP.y;
    cursor.at = { x, y };
    requestAnimationFrame(() => {
      cursor.pointer.style.opacity = '1';
      cursor.pointer.style.transform = 'translate(' + x + 'px,' + y + 'px)';
      Object.assign(cursor.frame.style, { opacity: '1', left: box.left - 5 + 'px', top: box.top - 5 + 'px', width: box.width + 10 + 'px', height: box.height + 10 + 'px' });
      drawRoster();
    });
    clearTimeout(cursor.timer);
    if (!keep) {
      cursor.timer = setTimeout(() => {
        cursor.pointer.style.opacity = '0';
        cursor.frame.style.opacity = '0';
        drawRoster();
      }, FADE_AFTER_MS);
    }
    return cursor;
  };

  /// The current agent's cursor parked in the middle of the screen (guide steps without a target).
  const showCentered = () => {
    const cursor = cursorOf(current);
    clearTimeout(cursor.timer);
    cursor.frame.style.opacity = '0';
    cursor.at = { x: innerWidth / 2 - 140, y: innerHeight / 2 - 60 };
    requestAnimationFrame(() => {
      cursor.pointer.style.opacity = '1';
      cursor.pointer.style.transform = 'translate(' + cursor.at.x + 'px,' + cursor.at.y + 'px)';
    });
    return cursor;
  };

  // A quick remark: the agent's cursor goes to an element or a point (x, y as fractions of the window,
  // for canvas charts), a one-line caption hangs under its name, and both fade after `holdMs`.
  // Every agent keeps its own cursor, so several can talk at once.
  const SAY_HOLD_MS = 3500;
  const say = (selector, x, y, text, holdMs, mono) => {
    let target = null;
    if (selector && typeof selector !== 'string') {
      target = selector;
    } else if (selector) {
      target = document.querySelector(selector);
      if (!target) return { error: 'no element matches ' + selector };
    } else {
      const point = document.createElement('div');
      point.style.cssText = 'position:fixed;width:1px;height:1px;pointer-events:none;left:' + Number(x) * innerWidth + 'px;top:' + Number(y) * innerHeight + 'px;';
      document.documentElement.appendChild(point);
      target = point;
      setTimeout(() => point.remove(), 100);
    }
    const cursor = show(target, true);
    if (!selector) cursor.frame.style.opacity = '0';
    if (cursor.sayBox) cursor.sayBox.remove();
    const box = document.createElement('div');
    const font = mono ? '500 11px/1.5 ui-monospace, "Geist Mono", Consolas, monospace' : '500 12px/1.45 "Geist", "Inter", system-ui, sans-serif';
    box.style.cssText = 'position:absolute;left:16px;top:36px;width:max-content;max-width:' + (mono ? 340 : 240) + 'px;white-space:pre-wrap;padding:5px 9px;border-radius:0 6px 6px 6px;' +
      'font:' + font + ';color:#eef0f3;background:oklch(0.22 0.02 ' + current.hue + ' / 0.94);' +
      'border:1px solid ' + soft(current.hue, 0.3) + ';box-shadow:0 6px 18px rgba(0,0,0,.3);opacity:0;transform:translateY(-3px);transition:opacity 180ms, transform 180ms;';
    box.textContent = text;
    cursor.label.style.borderBottomLeftRadius = '0';
    cursor.pointer.appendChild(box);
    cursor.sayBox = box;
    requestAnimationFrame(() => {
      box.style.opacity = '1';
      box.style.transform = 'none';
      const overflow = (cursor.at ? cursor.at.x : 0) + 16 + box.offsetWidth - (innerWidth - 8);
      if (overflow > 0) box.style.left = 16 - overflow + 'px';
    });
    clearTimeout(cursor.timer);
    cursor.timer = setTimeout(() => {
      box.style.opacity = '0';
      cursor.pointer.style.opacity = '0';
      cursor.frame.style.opacity = '0';
      cursor.label.style.borderBottomLeftRadius = '4px';
      drawRoster();
    }, Number(holdMs) || SAY_HOLD_MS);
    return { said: text };
  };

  const clear = () => {
    [...cursors.keys()].forEach(removeCursor);
    drawRoster();
    return { cleared: true };
  };

  if (window.__mirai) window.__mirai.say = say;
  window.__miraiPresence = { setAgent, show, showCentered, say, clear, current: () => current, palette: { soft, ink, deep } };
})();
