// Page sweep, part 2: the design kit. `newKit()` collects what each element uses; `finish()` turns it into
// tokens (CSS variables text + JSON) and a component inventory.
(() => {
  if (!window.__mirai || window.__mirai.scanKit || window.top !== window) return;

  const MAX_PER_GROUP = 16;
  const MAX_PER_COMPONENT = 6;

  const hex = (color) => {
    const parts = (color.match(/[\d.]+/g) || []).map(Number);
    if (parts.length < 3 || (parts.length === 4 && parts[3] === 0)) return null;
    const code = '#' + parts.slice(0, 3).map((part) => Math.round(part).toString(16).padStart(2, '0')).join('');
    return parts.length === 4 && parts[3] < 1 ? code + Math.round(parts[3] * 255).toString(16).padStart(2, '0') : code;
  };

  const count = (map, key) => { if (key) map.set(key, (map.get(key) || 0) + 1); };
  const ranked = (map) => [...map.entries()].sort((first, second) => second[1] - first[1]).slice(0, MAX_PER_GROUP);
  const px = (value) => parseFloat(value) || 0;

  const COMPONENTS = {
    button: 'button, [role="button"], input[type="button"], input[type="submit"], a[class*="btn"], a[class*="button"]',
    input: 'input:not([type="button"]):not([type="submit"]):not([type="hidden"]), select, textarea',
    navLink: 'nav a, [role="navigation"] a',
  };

  const styleOf = (style) => ({
    color: hex(style.color), background: hex(style.backgroundColor), font: style.fontFamily.split(',')[0].replace(/["']/g, '').trim(),
    size: style.fontSize, weight: style.fontWeight, lineHeight: style.lineHeight, padding: style.padding,
    radius: style.borderRadius, border: style.borderTopWidth + ' ' + style.borderTopStyle + ' ' + hex(style.borderTopColor),
    shadow: style.boxShadow === 'none' ? null : style.boxShadow, transition: style.transitionDuration === '0s' ? null : style.transitionDuration + ' ' + style.transitionTimingFunction,
  });

  const statesOf = (element, style) => ({
    disabled: element.disabled === true, current: element.getAttribute('aria-current') || null,
    focusOutline: style.outlineStyle === 'none' ? null : style.outlineWidth + ' ' + style.outlineStyle + ' ' + hex(style.outlineColor),
    cursor: style.cursor,
  });

  const looksLikeCard = (element, style, box) =>
    box.width >= 120 && box.height >= 80 && element.children.length >= 2 && px(style.borderRadius) > 0 &&
    (style.boxShadow !== 'none' || px(style.borderTopWidth) > 0) && hex(style.backgroundColor) !== null;

  const newKit = (selectorOf) => {
    const maps = { color: new Map(), type: new Map(), space: new Map(), radius: new Map(), shadow: new Map(), border: new Map(), timing: new Map() };
    const components = { button: new Map(), input: new Map(), card: new Map(), navLink: new Map() };

    const addComponent = (kind, element, style) => {
      const computed = styleOf(style);
      const signature = JSON.stringify(computed);
      const existing = components[kind].get(signature);
      if (existing) { existing.count += 1; return; }
      components[kind].set(signature, { selector: selectorOf(element), text: (element.innerText || element.value || '').trim().slice(0, 30), count: 1, style: computed, states: statesOf(element, style) });
    };

    const add = (element, style, box) => {
      count(maps.color, hex(style.color));
      count(maps.color, hex(style.backgroundColor));
      count(maps.color, px(style.borderTopWidth) > 0 ? hex(style.borderTopColor) : null);
      if ([...element.childNodes].some((node) => node.nodeType === 3 && node.textContent.trim())) {
        const family = style.fontFamily.split(',')[0].replace(/["']/g, '').trim();
        count(maps.type, [family, style.fontSize, style.fontWeight, style.lineHeight].join('|'));
      }
      [style.paddingTop, style.paddingLeft, style.marginTop, style.marginLeft, style.rowGap, style.columnGap].forEach((value) => { if (px(value) > 0) count(maps.space, Math.round(px(value)) + 'px'); });
      if (px(style.borderRadius) > 0) count(maps.radius, style.borderRadius);
      if (style.boxShadow !== 'none') count(maps.shadow, style.boxShadow);
      if (px(style.borderTopWidth) > 0) count(maps.border, style.borderTopWidth + ' ' + style.borderTopStyle + ' ' + hex(style.borderTopColor));
      if (style.transitionDuration !== '0s') count(maps.timing, style.transitionDuration + ' ' + style.transitionTimingFunction);
      Object.entries(COMPONENTS).forEach(([kind, selector]) => { if (element.matches(selector)) addComponent(kind, element, style); });
      if (looksLikeCard(element, style, box)) addComponent('card', element, style);
    };

    const finish = () => {
      const colors = ranked(maps.color).map(([value, uses], index) => ({ name: '--color-' + (index + 1), value, uses }));
      const types = ranked(maps.type).map(([key, uses]) => { const [family, size, weight, lineHeight] = key.split('|'); return { family, size, weight, lineHeight, uses }; })
        .sort((first, second) => px(first.size) - px(second.size)).map((item, index) => ({ name: '--text-' + (index + 1), ...item }));
      const spaces = ranked(maps.space).map(([value, uses]) => ({ value, uses })).sort((first, second) => px(first.value) - px(second.value)).map((item, index) => ({ name: '--space-' + (index + 1), ...item }));
      const radii = ranked(maps.radius).map(([value, uses], index) => ({ name: '--radius-' + (index + 1), value, uses }));
      const shadows = ranked(maps.shadow).map(([value, uses], index) => ({ name: '--shadow-' + (index + 1), value, uses }));
      const borders = ranked(maps.border).map(([value, uses], index) => ({ name: '--border-' + (index + 1), value, uses }));
      const timings = ranked(maps.timing).map(([value, uses], index) => ({ name: '--transition-' + (index + 1), value, uses }));
      const lines = [':root {'];
      colors.concat(spaces, radii, shadows, borders, timings).forEach((token) => lines.push('  ' + token.name + ': ' + token.value + ';'));
      types.forEach((token) => lines.push('  ' + token.name + ': ' + token.weight + ' ' + token.size + '/' + token.lineHeight + ' ' + token.family + ';'));
      lines.push('}');
      const tokens = { colors, typeScale: types, spacing: spaces, radii, shadows, borders, transitions: timings };
      const inventory = {};
      Object.entries(components).forEach(([kind, map]) => { inventory[kind] = [...map.values()].sort((first, second) => second.count - first.count).slice(0, MAX_PER_COMPONENT); });
      return { tokensCss: lines.join('\n'), tokens, components: inventory };
    };

    return { add, finish };
  };

  window.__mirai.scanKit = { newKit };
})();
