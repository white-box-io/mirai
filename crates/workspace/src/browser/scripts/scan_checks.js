// Page sweep, part 1: the checks. `checkElement` returns the issues of one element; `selectorOf` names it.
(() => {
  if (!window.__mirai || window.__mirai.scanChecks || window.top !== window) return;

  const MIN_TARGET_PX = 24;
  const CONTRAST_NORMAL = 4.5;
  const CONTRAST_LARGE = 3;

  const channels = (color) => (color.match(/[\d.]+/g) || []).map(Number);

  const luminance = ([red, green, blue]) => {
    const [r, g, b] = [red, green, blue].map((value) => {
      const unit = value / 255;
      return unit <= 0.03928 ? unit / 12.92 : Math.pow((unit + 0.055) / 1.055, 2.4);
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };

  const blend = (top, bottom) => {
    const alpha = top.length > 3 ? top[3] : 1;
    return [0, 1, 2].map((index) => top[index] * alpha + bottom[index] * (1 - alpha));
  };

  // The colour behind an element: the nearest ancestors' backgrounds blended down to white.
  const backgroundOf = (element) => {
    const layers = [];
    for (let node = element; node; node = node.parentElement) {
      const parts = channels(getComputedStyle(node).backgroundColor);
      if (parts.length >= 3 && (parts.length < 4 || parts[3] > 0)) layers.push(parts);
      if (parts.length >= 3 && (parts.length < 4 || parts[3] === 1)) break;
    }
    return layers.reduceRight((below, layer) => blend(layer, below), [255, 255, 255]);
  };

  const contrastOf = (element, style) => {
    const background = backgroundOf(element);
    const foreground = blend(channels(style.color), background);
    const lighter = Math.max(luminance(foreground), luminance(background));
    const darker = Math.min(luminance(foreground), luminance(background));
    return (lighter + 0.05) / (darker + 0.05);
  };

  const hasOwnText = (element) => [...element.childNodes].some((node) => node.nodeType === 3 && node.textContent.trim());

  const labelOf = (element) =>
    (element.innerText || '').trim() || element.getAttribute('aria-label') || element.getAttribute('aria-labelledby') || element.getAttribute('title') || (element.querySelector('img[alt]:not([alt=""])') ? 'img' : '');

  const selectorOf = (element) => {
    if (element.id) return '#' + CSS.escape(element.id);
    const parts = [];
    for (let node = element; node && node !== document.body && parts.length < 4; node = node.parentElement) {
      if (node.id) { parts.unshift('#' + CSS.escape(node.id)); break; }
      const siblings = node.parentElement ? [...node.parentElement.children].filter((child) => child.tagName === node.tagName) : [node];
      const className = typeof node.className === 'string' ? node.className.trim().split(/\s+/)[0] : '';
      let part = node.tagName.toLowerCase() + (className ? '.' + CSS.escape(className) : '');
      if (siblings.length > 1) part += ':nth-of-type(' + (siblings.indexOf(node) + 1) + ')';
      parts.unshift(part);
    }
    return parts.join(' > ');
  };

  const state = { lastHeading: 0 };

  const checkElement = (element, style, box) => {
    const issues = [];
    const tag = element.tagName;
    const isLink = tag === 'A';
    const isButton = tag === 'BUTTON' || element.getAttribute('role') === 'button';
    if (hasOwnText(element) && style.color) {
      const ratio = contrastOf(element, style);
      const large = parseFloat(style.fontSize) >= 24 || (parseFloat(style.fontSize) >= 18.66 && Number(style.fontWeight) >= 700);
      if (ratio < (large ? CONTRAST_LARGE : CONTRAST_NORMAL)) issues.push({ type: 'low-contrast', detail: ratio.toFixed(2) + ':1 needs ' + (large ? CONTRAST_LARGE : CONTRAST_NORMAL) });
    }
    if (tag === 'IMG' && !element.hasAttribute('alt')) issues.push({ type: 'img-no-alt', detail: (element.currentSrc || element.src || '').slice(0, 80) });
    if ((isLink || isButton) && !labelOf(element)) issues.push({ type: 'no-label', detail: tag.toLowerCase() + ' has no text or aria-label' });
    if ((isLink || isButton || /^(INPUT|SELECT|TEXTAREA)$/.test(tag)) && (box.width < MIN_TARGET_PX || box.height < MIN_TARGET_PX)) {
      issues.push({ type: 'small-target', detail: Math.round(box.width) + 'x' + Math.round(box.height) + 'px, needs ' + MIN_TARGET_PX });
    }
    if (/^H[1-6]$/.test(tag)) {
      const level = Number(tag[1]);
      if (state.lastHeading && level > state.lastHeading + 1) issues.push({ type: 'heading-skip', detail: 'h' + state.lastHeading + ' then h' + level });
      state.lastHeading = level;
    }
    if (isLink) {
      const href = (element.getAttribute('href') || '').trim();
      if (!element.hasAttribute('href') || href === '' || href === '#' || /^javascript:/i.test(href)) issues.push({ type: 'empty-href', detail: href || 'missing href' });
    }
    return issues;
  };

  window.__mirai.scanChecks = { checkElement, selectorOf, reset: () => { state.lastHeading = 0; } };
})();
