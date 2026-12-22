(function () {
  const kit = window.__miraiToolKit;
  if (!kit || window.top !== window || window.__miraiTools.fontFinder) return;
  const NAME = 'font-finder';
  let root = null;
  let label = null;
  let removeEscape = null;

  const fontOf = (element) => {
    const style = getComputedStyle(element);
    return {
      family: style.fontFamily.split(',')[0].replace(/["']/g, '').trim(),
      size: style.fontSize,
      weight: style.fontWeight,
      lineHeight: style.lineHeight,
      colour: kit.toHex(style.color) || style.color,
    };
  };

  const onMove = (event) => {
    const element = kit.elementAt(event);
    if (!element) return;
    const font = fontOf(element);
    label.textContent = `${font.family}  ${font.size}`;
    label.style.left = `${Math.min(event.clientX + 14, window.innerWidth - 220)}px`;
    label.style.top = `${event.clientY + 16}px`;
  };

  const pinCard = (event) => {
    if (kit.fromOverlay(event)) return;
    event.preventDefault();
    event.stopPropagation();
    const element = kit.elementAt(event);
    if (!element) return;
    const font = fontOf(element);
    const rows = [['Family', font.family], ['Size', font.size], ['Weight', font.weight], ['Line height', font.lineHeight]];
    const card = document.createElement('div');
    card.className = 'panel';
    card.style.cssText = `left:${Math.min(event.clientX, window.innerWidth - 230)}px;top:${Math.min(event.clientY, window.innerHeight - 160)}px;width:220px;`;
    card.innerHTML = `<div class="head"><span>Font</span><button class="close">x</button></div>
      <div style="padding:8px;display:grid;grid-template-columns:auto 1fr;gap:3px 10px;">
        ${rows.map(([name, value]) => `<span class="muted">${name}</span><span>${kit.text(value)}</span>`).join('')}
        <span class="muted">Colour</span><span><span class="swatch" style="background:${kit.text(font.colour)}"></span> ${kit.text(font.colour)}</span>
      </div>`;
    card.querySelector('.close').addEventListener('click', () => card.remove());
    root.appendChild(card);
  };

  const stop = () => {
    document.removeEventListener('mousemove', onMove, true);
    document.removeEventListener('click', pinCard, true);
    if (removeEscape) removeEscape();
    kit.close(NAME);
    root = null;
  };

  const start = () => {
    root = kit.open(NAME);
    label = document.createElement('div');
    label.className = 'label';
    root.appendChild(label);
    if (kit.hint) kit.hint(root, 'Identify fonts', 'Hover to read a font, click to pin its card');
    document.addEventListener('mousemove', onMove, true);
    document.addEventListener('click', pinCard, true);
    removeEscape = kit.onEscape(NAME, stop);
  };

  window.__miraiTools.fontFinder = { toggle: () => (kit.isOpen(NAME) ? stop() : start()) };
})();
