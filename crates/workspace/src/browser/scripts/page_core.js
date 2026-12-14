(function () {
  if (window.__mirai || window.top !== window) return;
  const MAX_HTML = 4096;
  const MAX_ERRORS = 100;
  const post = (message) => {
    try {
      window.ipc.postMessage(JSON.stringify(message));
    } catch (_) {}
  };
  const textOf = (value) => {
    if (value instanceof Error) return value.stack || value.message;
    if (typeof value === 'string') return value;
    try {
      return JSON.stringify(value);
    } catch (_) {
      return String(value);
    }
  };
  const report = (kind, text) => post({ kind: 'error', source: kind, text: String(text).slice(0, 1000), url: location.href });

  for (const level of ['error', 'warn']) {
    const original = console[level];
    console[level] = function (...args) {
      report('console.' + level, args.map(textOf).join(' '));
      return original.apply(this, args);
    };
  }
  window.addEventListener('error', (event) => {
    const target = event.target;
    if (target && target !== window && (target.src || target.href)) {
      report('resource', 'Failed to load ' + (target.src || target.href));
      return;
    }
    report('exception', event.message + (event.filename ? ' (' + event.filename + ':' + event.lineno + ')' : ''));
  }, true);
  window.addEventListener('unhandledrejection', (event) => report('promise', textOf(event.reason)));

  const originalFetch = window.fetch;
  if (originalFetch) {
    window.fetch = function (input, init) {
      const address = typeof input === 'string' ? input : (input && input.url) || '';
      return originalFetch.apply(this, arguments).then(
        (response) => {
          if (response.status >= 400) report('fetch', response.status + ' ' + response.statusText + ' ' + address);
          return response;
        },
        (error) => {
          report('fetch', 'Network error ' + address + ': ' + (error && error.message));
          throw error;
        }
      );
    };
  }
  const originalOpen = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function (method, address) {
    this.addEventListener('load', () => {
      if (this.status >= 400) report('xhr', this.status + ' ' + method + ' ' + address);
    });
    this.addEventListener('error', () => report('xhr', 'Network error ' + method + ' ' + address));
    return originalOpen.apply(this, arguments);
  };

  const cssEscape = (value) => (window.CSS && CSS.escape ? CSS.escape(value) : value);
  const selectorOf = (element) => {
    const parts = [];
    let node = element;
    while (node && node.nodeType === 1 && parts.length < 6) {
      if (node.id) {
        parts.unshift('#' + cssEscape(node.id));
        break;
      }
      let part = node.tagName.toLowerCase();
      const classes = Array.from(node.classList).slice(0, 2).map((name) => '.' + cssEscape(name)).join('');
      part += classes;
      const parent = node.parentElement;
      if (parent) {
        const same = Array.from(parent.children).filter((child) => child.tagName === node.tagName);
        if (same.length > 1) part += ':nth-of-type(' + (same.indexOf(node) + 1) + ')';
      }
      parts.unshift(part);
      node = parent;
    }
    return parts.join(' > ');
  };
  const STYLE_NAMES = ['color', 'background-color', 'font-family', 'font-size', 'font-weight', 'line-height', 'margin', 'padding', 'display', 'position', 'width', 'height', 'border', 'border-radius'];
  const stylesOf = (element) => {
    const computed = getComputedStyle(element);
    const styles = {};
    for (const name of STYLE_NAMES) styles[name] = computed.getPropertyValue(name);
    return styles;
  };

  let overlay = null;
  let hovered = null;
  const moveOverlay = (element) => {
    hovered = element;
    if (!element || !overlay) return;
    const box = element.getBoundingClientRect();
    overlay.style.left = box.left + 'px';
    overlay.style.top = box.top + 'px';
    overlay.style.width = box.width + 'px';
    overlay.style.height = box.height + 'px';
  };
  const onMove = (event) => {
    const element = document.elementFromPoint(event.clientX, event.clientY);
    if (element && element !== overlay) moveOverlay(element);
  };
  const stopEvent = (event) => {
    event.preventDefault();
    event.stopPropagation();
    event.stopImmediatePropagation();
  };
  const onClick = (event) => {
    stopEvent(event);
    const element = hovered || event.target;
    const box = element.getBoundingClientRect();
    post({
      kind: 'picked',
      url: location.href,
      html: element.outerHTML.slice(0, MAX_HTML),
      selector: selectorOf(element),
      styles: stylesOf(element),
      rect: { x: box.left + window.scrollX, y: box.top + window.scrollY, width: box.width, height: box.height },
    });
    pick(false);
  };
  const onKey = (event) => {
    if (event.key === 'Escape') {
      stopEvent(event);
      pick(false);
    }
  };
  const pick = (on) => {
    if (on && !overlay) {
      overlay = document.createElement('div');
      overlay.style.cssText = 'position:fixed;z-index:2147483647;pointer-events:none;outline:2px solid #E8722F;background:rgba(232,114,47,0.15);left:0;top:0;width:0;height:0;';
      document.documentElement.appendChild(overlay);
      document.addEventListener('mousemove', onMove, true);
      document.addEventListener('click', onClick, true);
      document.addEventListener('mousedown', stopEvent, true);
      document.addEventListener('mouseup', stopEvent, true);
      document.addEventListener('keydown', onKey, true);
      document.documentElement.style.cursor = 'crosshair';
    } else if (!on && overlay) {
      overlay.remove();
      overlay = null;
      hovered = null;
      document.removeEventListener('mousemove', onMove, true);
      document.removeEventListener('click', onClick, true);
      document.removeEventListener('mousedown', stopEvent, true);
      document.removeEventListener('mouseup', stopEvent, true);
      document.removeEventListener('keydown', onKey, true);
      document.documentElement.style.cursor = '';
      post({ kind: 'pick-off' });
    }
  };

  // Agent cursors live in presence.js, which loads after this file.
  const showAgentAt = (element) => window.__miraiPresence && window.__miraiPresence.show(element);

  const click = (selector) => {
    const element = document.querySelector(selector);
    if (!element) return { error: 'no element matches ' + selector };
    element.scrollIntoView({ block: 'center' });
    showAgentAt(element);
    element.click();
    return { clicked: selector };
  };
  const prepareTyping = (element) => {
    element.focus();
    if (element.isContentEditable) window.getSelection().selectAllChildren(element);
    else if (typeof element.select === 'function') element.select();
  };
  // Centre of the element in viewport pixels, for real mouse and key input sent from outside the page.
  const aim = (selector, mode) => {
    const element = document.querySelector(selector);
    if (!element) return { error: 'no element matches ' + selector };
    element.scrollIntoView({ block: 'center' });
    showAgentAt(element);
    if (mode === 'type') prepareTyping(element);
    else if (mode === 'focus') element.focus();
    const box = element.getBoundingClientRect();
    if (box.width === 0 && box.height === 0) return { error: selector + ' has no size on screen' };
    return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
  };
  const type = (selector, text) => {
    const element = document.querySelector(selector);
    if (!element) return { error: 'no element matches ' + selector };
    showAgentAt(element);
    element.focus();
    if (element.isContentEditable) {
      element.textContent = text;
    } else {
      const prototype = element instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      const setter = Object.getOwnPropertyDescriptor(prototype, 'value');
      if (setter && setter.set) setter.set.call(element, text);
      else element.value = text;
    }
    element.dispatchEvent(new Event('input', { bubbles: true }));
    element.dispatchEvent(new Event('change', { bubbles: true }));
    return { typed: selector, length: text.length };
  };

  const MAX_READ_TEXT = 20000;
  const MAX_READ_ELEMENTS = 200;
  const INTERACTIVE = 'a[href], button, input, textarea, select, [role=button], [role=link], [role=tab], [role=menuitem], [contenteditable=true], [onclick]';
  const isVisible = (element) => {
    const box = element.getBoundingClientRect();
    return box.width > 0 && box.height > 0 && getComputedStyle(element).visibility !== 'hidden';
  };
  const labelOf = (element) =>
    (element.getAttribute('aria-label') || element.innerText || element.value || element.placeholder || element.title || element.name || '').trim().replace(/\s+/g, ' ').slice(0, 80);
  const read = () => {
    const elements = [...document.querySelectorAll(INTERACTIVE)].filter(isVisible).slice(0, MAX_READ_ELEMENTS).map((element) => ({
      tag: element.tagName.toLowerCase(),
      type: element.type || undefined,
      label: labelOf(element),
      selector: selectorOf(element),
    }));
    const text = (document.body ? document.body.innerText : '').slice(0, MAX_READ_TEXT);
    return { url: location.href, title: document.title, text, elements };
  };
  const exists = (selector) => {
    const element = document.querySelector(selector);
    return { found: !!element && isVisible(element) };
  };
  const press = (key, selector) => {
    const element = selector ? document.querySelector(selector) : document.activeElement || document.body;
    if (!element) return { error: 'no element matches ' + selector };
    if (selector) element.focus();
    showAgentAt(element);
    const init = { key, bubbles: true, cancelable: true };
    const allowed = element.dispatchEvent(new KeyboardEvent('keydown', init));
    element.dispatchEvent(new KeyboardEvent('keyup', init));
    if (allowed && key === 'Enter' && element.form) element.form.requestSubmit();
    return { pressed: key };
  };
  const scroll = (selector, amount) => {
    if (selector) {
      const element = document.querySelector(selector);
      if (!element) return { error: 'no element matches ' + selector };
      element.scrollIntoView({ block: 'center' });
      showAgentAt(element);
    } else {
      window.scrollBy(0, Number(amount) || window.innerHeight * 0.8);
    }
    return { scrollY: window.scrollY };
  };
  const select = (selector, value) => {
    const element = document.querySelector(selector);
    if (!element) return { error: 'no element matches ' + selector };
    const option = [...element.options].find((option) => option.value === value || option.text.trim() === value);
    if (!option) return { error: 'no option ' + value };
    showAgentAt(element);
    element.value = option.value;
    element.dispatchEvent(new Event('input', { bubbles: true }));
    element.dispatchEvent(new Event('change', { bubbles: true }));
    return { selected: option.value };
  };
  const hover = (selector) => {
    const element = document.querySelector(selector);
    if (!element) return { error: 'no element matches ' + selector };
    element.scrollIntoView({ block: 'center' });
    showAgentAt(element);
    for (const name of ['pointerover', 'mouseover', 'pointerenter', 'mouseenter', 'mousemove']) {
      element.dispatchEvent(new MouseEvent(name, { bubbles: true }));
    }
    return { hovered: selector };
  };
  const navigate = (direction) => {
    if (direction === 'back') history.back();
    else if (direction === 'forward') history.forward();
    else location.reload();
    return { navigated: direction };
  };

  const MAX_INSPECT_NODES = 60;
  const inspect = (selector) => {
    const root = document.querySelector(selector);
    if (!root) return { error: 'no element matches ' + selector };
    showAgentAt(root);
    const nodes = [root, ...root.querySelectorAll('*')].slice(0, MAX_INSPECT_NODES).map((element) => {
      const box = element.getBoundingClientRect();
      return { selector: selectorOf(element), tag: element.tagName.toLowerCase(), styles: stylesOf(element), size: { width: Math.round(box.width), height: Math.round(box.height) } };
    });
    return { url: location.href, html: root.outerHTML.slice(0, MAX_HTML * 4), nodes };
  };

  window.__mirai = { pick, click, aim, type, read, exists, inspect, press, scroll, select, hover, navigate, maxErrors: MAX_ERRORS };
})();
