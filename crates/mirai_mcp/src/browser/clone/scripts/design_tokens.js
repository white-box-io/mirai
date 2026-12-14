// browser_design_tokens: computed styles over the visible elements, counted and sorted by how often they are used.
async (input) => {
  const MAX_ELEMENTS = 5000;
  const TOP = 30;
  const MAX_SPACING_PX = 400;
  const SIDES = ['Top', 'Right', 'Bottom', 'Left'];
  const names = ['text', 'background', 'border', 'fontFamilies', 'fontSizes', 'fontWeights', 'lineHeights', 'spacing', 'radii', 'shadows', 'breakpoints'];
  const tallies = Object.fromEntries(names.map((name) => [name, new Map()]));
  const add = (name, value) => {
    if (value === '' || value === null || value === undefined) return;
    tallies[name].set(value, (tallies[name].get(value) || 0) + 1);
  };

  const hex = (number) => Math.round(number).toString(16).padStart(2, '0');
  const colorOf = (css) => {
    if (!css || css === 'transparent') return null;
    const match = css.match(/rgba?\(([^)]+)\)/);
    if (!match) return css;
    const parts = match[1].split(/[\s,\/]+/).filter(Boolean).map(Number);
    const alpha = parts.length > 3 ? parts[3] : 1;
    if (alpha === 0) return null;
    return '#' + hex(parts[0]) + hex(parts[1]) + hex(parts[2]) + (alpha < 1 ? hex(alpha * 255) : '');
  };
  const pixels = (css) => {
    const number = parseFloat(css);
    return Number.isFinite(number) ? Math.round(number * 100) / 100 : null;
  };
  const firstFamily = (css) => css.split(',')[0].trim().replace(/^["']|["']$/g, '');
  const isVisible = (element, style) => {
    const box = element.getBoundingClientRect();
    return box.width > 0 && box.height > 0 && style.display !== 'none' && style.visibility !== 'hidden';
  };
  const hasOwnText = (element) => [...element.childNodes].some((node) => node.nodeType === 3 && node.textContent.trim());

  const addColors = (element, style) => {
    if (hasOwnText(element)) add('text', colorOf(style.color));
    add('background', colorOf(style.backgroundColor));
    const borderColors = new Set();
    for (const side of SIDES) {
      if (style['border' + side + 'Style'] !== 'none' && pixels(style['border' + side + 'Width']) > 0) borderColors.add(colorOf(style['border' + side + 'Color']));
    }
    borderColors.forEach((color) => add('border', color));
  };
  const addText = (element, style) => {
    if (!hasOwnText(element)) return;
    add('fontFamilies', firstFamily(style.fontFamily));
    add('fontSizes', style.fontSize);
    add('fontWeights', style.fontWeight);
    add('lineHeights', style.lineHeight);
  };
  const addSpacing = (style) => {
    const values = [];
    for (const side of SIDES) values.push(pixels(style['margin' + side]), pixels(style['padding' + side]));
    if (style.display.includes('flex') || style.display.includes('grid')) values.push(pixels(style.rowGap), pixels(style.columnGap));
    for (const value of values) if (value !== null && value > 0 && value <= MAX_SPACING_PX) add('spacing', value);
  };
  const addShape = (style) => {
    if (style.borderRadius && style.borderRadius !== '0px') add('radii', style.borderRadius);
    if (style.boxShadow && style.boxShadow !== 'none') add('shadows', style.boxShadow);
  };

  const toPixels = (amount, unit) => Math.round(parseFloat(amount) * (unit === 'px' ? 1 : 16));
  const addBreakpointsOf = (conditionText) => {
    for (const match of conditionText.matchAll(/(?:min|max)-width\s*:\s*([\d.]+)(px|em|rem)/g)) add('breakpoints', toPixels(match[1], match[2]) + 'px');
    for (const match of conditionText.matchAll(/width\s*(?:>=|<=|>|<)\s*([\d.]+)(px|em|rem)/g)) add('breakpoints', toPixels(match[1], match[2]) + 'px');
  };
  const walkRules = (rules) => {
    for (const rule of rules) {
      if (rule.media) addBreakpointsOf(rule.conditionText || rule.media.mediaText || '');
      if (rule.cssRules) walkRules(rule.cssRules);
    }
  };
  const collectBreakpoints = () => {
    for (const sheet of document.styleSheets) {
      try {
        walkRules(sheet.cssRules);
      } catch (error) {
        // cross-origin sheet: its rules cannot be read
      }
    }
  };

  const elements = [...document.querySelectorAll('body, body *')].slice(0, MAX_ELEMENTS);
  let scanned = 0;
  for (const element of elements) {
    if (!(element instanceof HTMLElement)) continue;
    const style = getComputedStyle(element);
    if (!isVisible(element, style)) continue;
    scanned += 1;
    addColors(element, style);
    addText(element, style);
    addSpacing(style);
    addShape(style);
  }
  collectBreakpoints();

  const top = (name) =>
    [...tallies[name]]
      .sort((first, second) => second[1] - first[1])
      .slice(0, TOP)
      .map(([value, count]) => ({ value, count }));
  const spacingScale = [...tallies.spacing].filter(([, count]) => count >= 2).map(([value]) => value).sort((first, second) => first - second);
  const breakpoints = [...tallies.breakpoints].map(([value, count]) => ({ value, count })).sort((first, second) => parseFloat(first.value) - parseFloat(second.value));

  return {
    elementsScanned: scanned,
    colors: { text: top('text'), background: top('background'), border: top('border') },
    fontFamilies: top('fontFamilies'),
    fontSizes: top('fontSizes'),
    fontWeights: top('fontWeights'),
    lineHeights: top('lineHeights'),
    spacing: top('spacing'),
    spacingScale,
    radii: top('radii'),
    shadows: top('shadows'),
    breakpoints,
  };
}
