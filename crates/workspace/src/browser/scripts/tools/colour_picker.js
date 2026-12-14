(function () {
  const kit = window.__miraiToolKit;
  if (!kit || window.top !== window || window.__miraiTools.colourPicker) return;
  const NAME = 'colour-picker';
  let label = null;
  let removeEscape = null;

  const colourUnder = (element) => {
    for (let current = element; current; current = current.parentElement) {
      const background = kit.toHex(getComputedStyle(current).backgroundColor);
      if (background) return background;
    }
    return kit.toHex(getComputedStyle(element).color);
  };

  const onMove = (event) => {
    const element = kit.elementAt(event);
    const hex = element && colourUnder(element);
    if (!hex) return;
    label.innerHTML = `<span class="swatch" style="background:${hex}"></span> ${hex}`;
    label.style.left = `${Math.min(event.clientX + 14, window.innerWidth - 120)}px`;
    label.style.top = `${event.clientY + 16}px`;
  };

  const onClick = (event) => {
    if (kit.fromOverlay(event)) return;
    event.preventDefault();
    event.stopPropagation();
    const element = kit.elementAt(event);
    const hex = element && colourUnder(element);
    if (hex) kit.copy(hex, true);
    stop();
  };

  const stop = () => {
    document.removeEventListener('mousemove', onMove, true);
    document.removeEventListener('click', onClick, true);
    if (removeEscape) removeEscape();
    kit.close(NAME);
  };

  const hoverPick = () => {
    const root = kit.open(NAME);
    label = document.createElement('div');
    label.className = 'label';
    root.appendChild(label);
    document.addEventListener('mousemove', onMove, true);
    document.addEventListener('click', onClick, true);
    removeEscape = kit.onEscape(NAME, stop);
  };

  const eyeDropperPick = () => {
    new window.EyeDropper().open().then((result) => kit.copy(result.sRGBHex, true)).catch(() => {});
  };

  window.__miraiTools.colourPicker = {
    toggle: () => {
      if (kit.isOpen(NAME)) return stop();
      if (window.EyeDropper) return eyeDropperPick();
      hoverPick();
    },
  };
})();
