(function () {
  if (window.top !== window || window.__miraiToolKit) return;
  // Mirai's light look: milk white panels, soft grey lines, Claude orange for what the tool points at.
  const BASE_CSS = `
    :host { all: initial; --paper: #fbfaf8; --ink: #2f2d2a; --line: #e4e0d9; --quiet: #8c877f; --soft: #f2efea; --accent: #d97757; }
    * { box-sizing: border-box; border-radius: 0; font-family: Inter, system-ui, -apple-system, 'Segoe UI', sans-serif; }
    .panel { position: fixed; background: var(--paper); color: var(--ink); border: 1px solid var(--line); box-shadow: 0 6px 20px rgba(47,45,42,0.14); font-size: 12px; line-height: 1.4; pointer-events: auto; }
    .label { position: fixed; background: var(--paper); color: var(--ink); border: 1px solid var(--line); box-shadow: 0 2px 8px rgba(47,45,42,0.12); font-size: 12px; padding: 3px 7px; white-space: nowrap; pointer-events: none; }
    .hint { position: fixed; left: 50%; top: 12px; transform: translateX(-50%); background: var(--paper); color: var(--ink); border: 1px solid var(--line); box-shadow: 0 2px 8px rgba(47,45,42,0.12); font-size: 12px; padding: 5px 12px; white-space: nowrap; pointer-events: none; }
    .hint b { color: var(--accent); font-weight: 600; }
    .head { display: flex; align-items: center; justify-content: space-between; padding: 6px 8px; border-bottom: 1px solid var(--line); font-weight: 600; }
    .close { cursor: pointer; background: none; border: 0; color: var(--quiet); font-size: 14px; }
    .close:hover { color: var(--ink); }
    .swatch { display: inline-block; width: 12px; height: 12px; border: 1px solid var(--line); vertical-align: middle; }
    .muted { color: var(--quiet); }
    button.action { background: var(--soft); color: var(--ink); border: 1px solid var(--line); padding: 2px 6px; font-size: 11px; cursor: pointer; }
    button.action:hover { background: var(--line); }
  `;
  const hosts = {};

  const open = (name, extraCss) => {
    close(name);
    const host = document.createElement('div');
    host.style.cssText = 'position:fixed;inset:0;z-index:2147483647;pointer-events:none;';
    const root = host.attachShadow({ mode: 'open' });
    const style = document.createElement('style');
    style.textContent = BASE_CSS + (extraCss || '');
    root.appendChild(style);
    document.documentElement.appendChild(host);
    hosts[name] = host;
    return root;
  };

  const close = (name) => {
    if (hosts[name]) hosts[name].remove();
    delete hosts[name];
  };

  const isOpen = (name) => Boolean(hosts[name]);
  const send = (message) => window.ipc.postMessage(JSON.stringify(message));
  const copy = (text, colour) => send({ kind: 'tool-copy', text, colour: Boolean(colour) });

  const toHex = (cssColour) => {
    const match = /rgba?\(\s*(\d+)[,\s]+(\d+)[,\s]+(\d+)(?:[,\s/]+([\d.]+))?/.exec(cssColour || '');
    if (!match) return null;
    if (match[4] !== undefined && parseFloat(match[4]) === 0) return null;
    return '#' + [match[1], match[2], match[3]].map((part) => Number(part).toString(16).padStart(2, '0')).join('');
  };

  const onEscape = (name, stop) => {
    const handler = (event) => {
      if (event.key !== 'Escape') return;
      stop();
      window.removeEventListener('keydown', handler, true);
    };
    window.addEventListener('keydown', handler, true);
    return () => window.removeEventListener('keydown', handler, true);
  };

  const fromOverlay = (event) => event.composedPath().some((node) => Object.values(hosts).includes(node));

  const elementAt = (event) => {
    const element = document.elementFromPoint(event.clientX, event.clientY);
    return element && !Object.values(hosts).includes(element) ? element : null;
  };

  const text = (value) => String(value).replace(/[&<>"]/g, (char) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[char]);

  // A pill at the top while a tool is on, so it is clear a mode is active and how to leave it.
  const hint = (root, name, help) => {
    const pill = document.createElement('div');
    pill.className = 'hint';
    pill.innerHTML = `<b>${text(name)}</b> &nbsp;${text(help)} &nbsp;·&nbsp; Esc to stop`;
    root.appendChild(pill);
    return pill;
  };

  window.__miraiToolKit = { open, close, isOpen, send, copy, toHex, onEscape, elementAt, fromOverlay, text, hint };
  window.__miraiTools = window.__miraiTools || {};
})();
