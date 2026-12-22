(function () {
  if (window.top !== window) return;
  const kit = window.__miraiToolKit;
  const CSS = `
    .json { position: fixed; inset: 0; background: #ffffff; color: var(--ink); display: flex; flex-direction: column; pointer-events: auto; font-size: 13px; }
    .bar { display: flex; gap: 6px; align-items: center; padding: 8px 12px; border-bottom: 1px solid var(--line); background: var(--paper); }
    .bar .grow { flex: 1; color: var(--quiet); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .bar button { background: var(--soft); color: var(--ink); border: 1px solid var(--line); padding: 4px 10px; font-size: 12px; cursor: pointer; }
    .bar button:hover { background: var(--line); }
    .bar button.on { background: var(--accent); border-color: var(--accent); color: #ffffff; }
    .body { flex: 1; overflow: auto; padding: 12px 16px; font-family: ui-monospace, 'Cascadia Code', Consolas, monospace; line-height: 1.55; }
    pre { margin: 0; white-space: pre-wrap; word-break: break-all; }
    .row { white-space: pre-wrap; word-break: break-all; }
    .kids { margin-left: 18px; border-left: 1px solid var(--line); padding-left: 8px; }
    .toggle { cursor: pointer; display: inline-block; width: 14px; color: var(--quiet); user-select: none; }
    .collapsed > .kids { display: none; }
    .collapsed > .row .close-bracket { display: none; }
    .collapsed > .row .dots { display: inline; }
    .dots { display: none; color: var(--quiet); }
    .key { color: #9a4a2b; } .str { color: #3d6b42; } .num { color: #b0601f; } .bool { color: #7a4fa0; } .null { color: var(--quiet); } .punct { color: var(--quiet); }
  `;

  const parseJson = () => {
    const text = (document.body && document.body.innerText) || '';
    const looksJson = /json/i.test(document.contentType || '');
    try { return { value: JSON.parse(text), raw: text }; } catch (error) { return looksJson ? { error: String(error), raw: text } : null; }
  };

  const el = (tag, className, text) => {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
  };

  const leaf = (value) => {
    if (value === null) return el('span', 'null', 'null');
    if (typeof value === 'string') return el('span', 'str', JSON.stringify(value));
    if (typeof value === 'number') return el('span', 'num', String(value));
    return el('span', 'bool', String(value));
  };

  const build = (value, keyLabel, isLast) => {
    const node = el('div', 'node');
    const row = el('div', 'row');
    const isContainer = value !== null && typeof value === 'object';
    const comma = isLast ? '' : ',';
    if (!isContainer) {
      row.appendChild(el('span', 'toggle', ''));
      if (keyLabel !== null) { row.appendChild(el('span', 'key', JSON.stringify(keyLabel))); row.appendChild(el('span', 'punct', ': ')); }
      row.appendChild(leaf(value));
      row.appendChild(el('span', 'punct', comma));
      node.appendChild(row);
      return node;
    }
    const isArray = Array.isArray(value);
    const entries = isArray ? value.map((item, index) => [index, item]) : Object.entries(value);
    const open = isArray ? '[' : '{';
    const close = isArray ? ']' : '}';
    const toggle = el('span', 'toggle', '▾');
    toggle.addEventListener('click', () => { node.classList.toggle('collapsed'); toggle.textContent = node.classList.contains('collapsed') ? '▸' : '▾'; });
    row.appendChild(toggle);
    if (keyLabel !== null) { row.appendChild(el('span', 'key', JSON.stringify(keyLabel))); row.appendChild(el('span', 'punct', ': ')); }
    row.appendChild(el('span', 'punct', open));
    row.appendChild(el('span', 'dots', ` ${entries.length} ${isArray ? 'items' : 'keys'} ${close}${comma}`));
    node.appendChild(row);
    const kids = el('div', 'kids');
    entries.forEach(([key, item], index) => kids.appendChild(build(item, isArray ? null : key, index === entries.length - 1)));
    node.appendChild(kids);
    const end = el('div', 'row close-bracket');
    end.appendChild(el('span', 'toggle', ''));
    end.appendChild(el('span', 'punct', close + comma));
    node.appendChild(end);
    return node;
  };

  const setAll = (tree, collapsed) => {
    tree.querySelectorAll('.node').forEach((node) => {
      const toggle = node.querySelector(':scope > .row > .toggle');
      if (!toggle || !toggle.textContent) return;
      node.classList.toggle('collapsed', collapsed);
      toggle.textContent = collapsed ? '▸' : '▾';
    });
  };

  const show = (parsed) => {
    const root = kit.open('json', CSS);
    const page = el('div', 'json');
    const bar = el('div', 'bar');
    const body = el('div', 'body');
    const modes = {};
    const pretty = parsed.error ? parsed.raw : JSON.stringify(parsed.value, null, 2);
    const raw = parsed.raw;
    const render = (mode) => {
      Object.keys(modes).forEach((name) => modes[name].classList.toggle('on', name === mode));
      body.textContent = '';
      if (mode === 'tree' && !parsed.error) body.appendChild(build(parsed.value, null, true));
      else { const pre = el('pre'); pre.textContent = mode === 'raw' ? raw : pretty; body.appendChild(pre); }
    };
    const button = (label, onClick) => { const item = el('button', '', label); item.addEventListener('click', onClick); bar.appendChild(item); return item; };
    modes.tree = button('Tree', () => render('tree'));
    modes.pretty = button('Pretty', () => render('pretty'));
    modes.raw = button('Raw', () => render('raw'));
    bar.appendChild(el('span', 'grow', parsed.error ? 'Not valid JSON: ' + parsed.error : location.href));
    button('Expand all', () => { render('tree'); setAll(body, false); });
    button('Collapse all', () => { render('tree'); setAll(body, true); });
    button('Copy', () => kit.copy(parsed.error || parsed.raw === pretty ? parsed.raw : pretty));
    button('Close', () => kit.close('json'));
    page.appendChild(bar);
    page.appendChild(body);
    root.appendChild(page);
    render(parsed.error ? 'raw' : 'tree');
    if (parsed.error) modes.tree.disabled = true;
  };

  window.__miraiTools = window.__miraiTools || {};
  window.__miraiTools.json = {
    toggle() {
      if (kit.isOpen('json')) return kit.close('json');
      const parsed = parseJson();
      if (!parsed) {
        const root = kit.open('json', '');
        const note = el('div', 'panel', 'This page is not JSON.');
        note.style.cssText = 'top:16px;right:16px;padding:8px 12px;';
        root.appendChild(note);
        setTimeout(() => kit.close('json'), 2500);
        return;
      }
      show(parsed);
    },
  };
})();
