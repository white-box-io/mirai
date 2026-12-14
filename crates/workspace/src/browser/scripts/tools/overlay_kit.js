(function () {
  if (window.top !== window || window.__miraiToolKit) return;
  const BASE_CSS = `
    :host { all: initial; }
    * { box-sizing: border-box; border-radius: 0; font-family: Inter, system-ui, -apple-system, 'Segoe UI', sans-serif; }
    .panel { position: fixed; background: #1f2428; color: #e1e4e8; border: 1px solid #444d56; font-size: 12px; line-height: 1.4; pointer-events: auto; }
    .label { position: fixed; background: #1f2428; color: #e1e4e8; border: 1px solid #444d56; font-size: 12px; padding: 3px 6px; white-space: nowrap; pointer-events: none; }
    .head { display: flex; align-items: center; justify-content: space-between; padding: 6px 8px; border-bottom: 1px solid #444d56; font-weight: 600; }
    .close { cursor: pointer; background: none; border: 0; color: #959da5; font-size: 14px; }
    .close:hover { color: #e1e4e8; }
    .swatch { display: inline-block; width: 12px; height: 12px; border: 1px solid #586069; vertical-align: middle; }
    .muted { color: #959da5; }
    button.action { background: #2f363d; color: #e1e4e8; border: 1px solid #444d56; padding: 2px 6px; font-size: 11px; cursor: pointer; }
    button.action:hover { background: #444d56; }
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

  window.__miraiToolKit = { open, close, isOpen, send, copy, toHex, onEscape, elementAt, fromOverlay, text };
  window.__miraiTools = window.__miraiTools || {};
})();
