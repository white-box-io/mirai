(function () {
  const kit = window.__miraiToolKit;
  if (!kit || window.top !== window || window.__miraiTools.pagePalette) return;
  const NAME = 'page-palette';
  const MAX_ELEMENTS = 4000;
  const COLOUR_PROPERTIES = ['color', 'backgroundColor', 'borderTopColor'];

  const collect = () => {
    const colours = new Map();
    const fonts = new Map();
    const elements = Array.from(document.body.querySelectorAll('*')).slice(0, MAX_ELEMENTS);
    elements.forEach((element) => {
      const style = getComputedStyle(element);
      COLOUR_PROPERTIES.forEach((property) => {
        if (property === 'borderTopColor' && parseFloat(style.borderTopWidth) === 0) return;
        const hex = kit.toHex(style[property]);
        if (hex) colours.set(hex, (colours.get(hex) || 0) + 1);
      });
      const family = style.fontFamily.split(',')[0].replace(/["']/g, '').trim();
      if (family) fonts.set(family, (fonts.get(family) || 0) + 1);
    });
    const byUse = (map) => Array.from(map.entries()).sort((a, b) => b[1] - a[1]).map(([name]) => name);
    return { colours: byUse(colours), fonts: byUse(fonts) };
  };

  const css = `
    .palette { right: 12px; top: 12px; width: 280px; max-height: 80vh; overflow: auto; }
    .grid { display: grid; grid-template-columns: 1fr 1fr; gap: 4px; padding: 8px; }
    .chip { display: flex; align-items: center; gap: 6px; padding: 3px 4px; border: 1px solid #444d56; background: #24292e; color: #e1e4e8; cursor: pointer; font-size: 11px; }
    .chip:hover { background: #2f363d; }
    .section { padding: 6px 8px 0; color: #959da5; font-size: 11px; text-transform: uppercase; }
  `;

  const chip = (value, swatch) => `<button class="chip" data-copy="${kit.text(value)}" ${swatch ? 'data-colour="1"' : ''}>${swatch ? `<span class="swatch" style="background:${value}"></span>` : ''}<span>${kit.text(value)}</span></button>`;

  const show = () => {
    const { colours, fonts } = collect();
    const root = kit.open(NAME, css);
    const panel = document.createElement('div');
    panel.className = 'panel palette';
    panel.innerHTML = `<div class="head"><span>Page colours and fonts</span><button class="close">x</button></div>
      <div class="section">Colours (${colours.length})</div><div class="grid">${colours.map((hex) => chip(hex, true)).join('')}</div>
      <div class="section">Fonts (${fonts.length})</div><div class="grid">${fonts.map((family) => chip(family, false)).join('')}</div>`;
    panel.querySelector('.close').addEventListener('click', () => kit.close(NAME));
    panel.addEventListener('click', (event) => {
      const button = event.target.closest('.chip');
      if (button) kit.copy(button.dataset.copy, Boolean(button.dataset.colour));
    });
    root.appendChild(panel);
    kit.onEscape(NAME, () => kit.close(NAME));
  };

  window.__miraiTools.pagePalette = { toggle: () => (kit.isOpen(NAME) ? kit.close(NAME) : show()) };
})();
