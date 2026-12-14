// browser_snapshot: url, title, text, links, forms and interactive elements, each with a short ref (e12)
// stored in data-mirai-ref so click/type can target it. Also findByText for targeting by visible text.
(function () {
  if (!window.__mirai || window.__mirai.snapshot) return;
  const MAX_TEXT = 8000;
  const MAX_LINKS = 100;
  const MAX_FORMS = 20;
  const MAX_VISIBLE_ELEMENTS = 300;
  const MAX_HIDDEN_ELEMENTS = 20;
  const INTERACTIVE =
    'a[href], button, input:not([type=hidden]), textarea, select, summary, [role=button], [role=link], [role=tab], [role=menuitem], [role=checkbox], [role=switch], [role=option], [contenteditable=true], [contenteditable=""], [onclick], [tabindex]:not([tabindex="-1"])';
  const INPUT_ROLES = { checkbox: 'checkbox', radio: 'radio', button: 'button', submit: 'button', reset: 'button', image: 'button', range: 'slider', search: 'searchbox', file: 'file' };

  const refOf = (element) => {
    let ref = element.getAttribute('data-mirai-ref');
    if (!ref) {
      window.__miraiRefCounter = (window.__miraiRefCounter || 0) + 1;
      ref = 'e' + window.__miraiRefCounter;
      element.setAttribute('data-mirai-ref', ref);
    }
    return ref;
  };
  const clean = (value, limit) => String(value || '').trim().replace(/\s+/g, ' ').slice(0, limit);
  const isVisible = (element) => {
    const box = element.getBoundingClientRect();
    if (box.width <= 0 || box.height <= 0) return false;
    const style = getComputedStyle(element);
    return style.visibility !== 'hidden' && style.display !== 'none';
  };
  const inViewport = (element) => {
    const box = element.getBoundingClientRect();
    return box.bottom > 0 && box.right > 0 && box.top < window.innerHeight && box.left < window.innerWidth;
  };
  const roleOf = (element) => {
    const explicit = element.getAttribute('role');
    if (explicit) return explicit;
    const tag = element.tagName.toLowerCase();
    if (tag === 'a') return 'link';
    if (tag === 'button' || tag === 'summary') return 'button';
    if (tag === 'select') return 'combobox';
    if (tag === 'textarea') return 'textbox';
    if (tag === 'input') return INPUT_ROLES[element.type] || 'textbox';
    if (element.isContentEditable) return 'textbox';
    return 'clickable';
  };
  const labelledBy = (element) => {
    const ids = (element.getAttribute('aria-labelledby') || '').split(/\s+/).filter(Boolean);
    return ids.map((id) => (document.getElementById(id) || {}).innerText || '').join(' ');
  };
  const labelElementText = (element) => {
    const label = (element.labels && element.labels[0]) || element.closest('label');
    return label ? label.innerText : '';
  };
  const labelOf = (element) => {
    const isSecret = element.type === 'password';
    const candidates = [element.getAttribute('aria-label'), labelledBy(element), labelElementText(element), element.innerText, isSecret ? '' : element.value, element.placeholder, element.title, element.alt, element.name];
    for (const candidate of candidates) {
      const text = clean(candidate, 80);
      if (text) return text;
    }
    return '';
  };
  const describe = (element) => {
    const entry = { ref: refOf(element), tag: element.tagName.toLowerCase(), role: roleOf(element), label: labelOf(element), visible: isVisible(element) };
    if (entry.visible) entry.inViewport = inViewport(element);
    if (element.type && element.tagName !== 'BUTTON') entry.type = element.type;
    if (element.href) entry.href = element.href;
    if (element.disabled) entry.disabled = true;
    if (element.checked) entry.checked = true;
    if (element.name) entry.name = element.name;
    if ('value' in element && element.type !== 'password' && element.value && !['BUTTON', 'OPTION'].includes(element.tagName)) entry.value = clean(element.value, 80);
    return entry;
  };

  const collectElements = () => {
    const visible = [];
    const hidden = [];
    for (const element of document.querySelectorAll(INTERACTIVE)) {
      if (isVisible(element)) {
        if (visible.length < MAX_VISIBLE_ELEMENTS) visible.push(describe(element));
      } else if (hidden.length < MAX_HIDDEN_ELEMENTS) {
        hidden.push(describe(element));
      }
    }
    return [...visible, ...hidden];
  };
  const collectLinks = () => {
    const seen = new Set();
    const links = [];
    for (const anchor of document.querySelectorAll('a[href]')) {
      if (links.length >= MAX_LINKS) break;
      if (!isVisible(anchor)) continue;
      const entry = { ref: refOf(anchor), text: labelOf(anchor), href: anchor.href };
      const key = entry.text + '|' + entry.href;
      if (seen.has(key)) continue;
      seen.add(key);
      links.push(entry);
    }
    return links;
  };
  const collectForms = () =>
    [...document.forms].slice(0, MAX_FORMS).map((form) => ({
      ref: refOf(form),
      action: form.action || '',
      method: (form.method || 'get').toLowerCase(),
      fields: [...form.elements].filter((field) => field.type !== 'hidden' && field.tagName !== 'FIELDSET').map((field) => ({ ...describe(field), required: !!field.required })),
    }));

  const snapshot = () => {
    const fullText = document.body ? document.body.innerText.trim() : '';
    return {
      url: location.href,
      title: document.title,
      text: fullText.slice(0, MAX_TEXT),
      textTruncated: fullText.length > MAX_TEXT,
      links: collectLinks(),
      forms: collectForms(),
      elements: collectElements(),
    };
  };

  // Smallest visible element whose own text matches; interactive elements win over plain ones.
  const findByText = (wanted) => {
    const needle = clean(wanted, 200).toLowerCase();
    if (!needle) return { error: 'text is empty' };
    const matches = (element) => {
      const label = labelOf(element).toLowerCase() || clean(element.innerText, 200).toLowerCase();
      return label === needle ? 2 : label.includes(needle) ? 1 : 0;
    };
    const best = (elements) => {
      let found = null;
      let foundScore = 0;
      for (const element of elements) {
        if (!isVisible(element)) continue;
        const score = matches(element);
        if (score > foundScore) {
          found = element;
          foundScore = score;
        }
      }
      return found;
    };
    const element = best(document.querySelectorAll(INTERACTIVE)) || best(document.querySelectorAll('body *'));
    if (!element) return { error: 'no visible element with text "' + wanted + '"' };
    const ref = refOf(element);
    return { ref, selector: '[data-mirai-ref="' + ref + '"]' };
  };

  window.__mirai.snapshot = snapshot;
  window.__mirai.findByText = findByText;
})();
