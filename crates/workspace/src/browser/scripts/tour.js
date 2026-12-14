// Style tour: one call scrolls the page section by section (down to a section holding `untilText`) and,
// in each, points the agent's cursor at a few key elements one after another with their CSS in one line.
// It runs at page speed (about a second per element), so a demo never waits on the model.
(() => {
  if (!window.__mirai || window.__mirai.tour || window.top !== window) return;

  const MIN_SECTION_HEIGHT = 160;
  const SCROLL_SETTLE_MS = 650;
  const PICKS_PER_SECTION = 3;
  const KEY_ELEMENTS = 'h1, h2, h3, h4, p, a, button, img, video, li';

  const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const isOurs = (node) => node.closest && node.closest('[data-mirai-presence], [data-mirai-guide]');

  const hex = (color) => {
    const parts = (color.match(/[\d.]+/g) || []).map(Number);
    if (parts.length < 3 || (parts.length === 4 && parts[3] === 0)) return null;
    return '#' + parts.slice(0, 3).map((part) => Math.round(part).toString(16).padStart(2, '0')).join('');
  };

  // Pictures and videos: size, fit and corners instead of type.
  const describeMedia = (element, style) => {
    const box = element.getBoundingClientRect();
    const lines = [element.tagName.toLowerCase() + '  ' + Math.round(box.width) + '×' + Math.round(box.height) + ' · ' + style.objectFit];
    const extras = [];
    if (parseFloat(style.borderRadius) > 0) extras.push('radius ' + style.borderRadius);
    if (style.aspectRatio !== 'auto') extras.push('ratio ' + style.aspectRatio);
    if (extras.length) lines.push(extras.join(' · '));
    return lines.join('\n');
  };

  const describe = (element) => {
    const style = getComputedStyle(element);
    if (/^(IMG|VIDEO|PICTURE|SVG|CANVAS)$/i.test(element.tagName)) return describeMedia(element, style);
    const family = style.fontFamily.split(',')[0].replace(/["']/g, '').trim();
    const size = parseFloat(style.fontSize);
    const lineHeight = style.lineHeight === 'normal' ? 'normal' : Math.round(parseFloat(style.lineHeight));
    const lines = [element.tagName.toLowerCase() + '  ' + family + ' ' + Math.round(size) + '/' + lineHeight + ' · ' + style.fontWeight];
    const colors = [];
    const color = hex(style.color);
    const background = hex(style.backgroundColor);
    if (color) colors.push('color ' + color);
    if (background) colors.push('bg ' + background);
    if (colors.length) lines.push(colors.join(' · '));
    const box = [];
    if (parseFloat(style.borderRadius) > 0) box.push('radius ' + style.borderRadius);
    if (style.padding !== '0px') box.push('padding ' + style.padding);
    if (style.letterSpacing !== 'normal') box.push('tracking ' + style.letterSpacing);
    if (box.length) lines.push(box.join(' · '));
    return lines.join('\n');
  };

  const isShown = (element) => {
    const box = element.getBoundingClientRect();
    return box.width > 24 && box.height > 10 && box.top > 40 && box.bottom < innerHeight - 40 && getComputedStyle(element).visibility !== 'hidden';
  };

  // Big blocks in page order: sections, or the children of main/body when a site has no <section>.
  const sectionsOf = () => {
    let blocks = [...document.querySelectorAll('section, header, footer')];
    if (blocks.length < 3) blocks = [...(document.querySelector('main') || document.body).children];
    return blocks.filter((block) => !isOurs(block) && block.getBoundingClientRect().height >= MIN_SECTION_HEIGHT);
  };

  // Different kinds first (a heading, then text or a link, then a picture), and no element twice.
  const picksIn = (section, used) => {
    const seenTags = new Set();
    const picks = [];
    for (const element of section.querySelectorAll(KEY_ELEMENTS)) {
      if (picks.length >= PICKS_PER_SECTION) break;
      if (used.has(element) || isOurs(element) || !isShown(element)) continue;
      const kind = /^H\d$/.test(element.tagName) ? 'heading' : element.tagName;
      if (seenTags.has(kind) || !(element.innerText || '').trim() && !/IMG|VIDEO/.test(element.tagName)) continue;
      seenTags.add(kind);
      used.add(element);
      picks.push(element);
    }
    return picks;
  };

  const tour = async (untilText, perElementMs) => {
    const presence = window.__miraiPresence;
    const hold = Math.max(500, Number(perElementMs) || 1100);
    const stopWord = (untilText || '').trim().toLowerCase();
    const visited = [];
    const used = new Set();
    for (const section of sectionsOf()) {
      section.scrollIntoView({ behavior: 'smooth', block: 'start' });
      await sleep(SCROLL_SETTLE_MS);
      for (const element of picksIn(section, used)) {
        const css = describe(element);
        presence.say(element, 0, 0, css, hold + 250, true);
        visited.push({ section: visited.length, css });
        await sleep(hold);
      }
      if (stopWord && (section.innerText || '').toLowerCase().includes(stopWord)) break;
    }
    return { elements: visited.length, styles: visited.map((item) => item.css) };
  };

  window.__mirai.tour = tour;
})();
