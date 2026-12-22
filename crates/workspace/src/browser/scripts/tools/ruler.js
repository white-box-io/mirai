(function () {
  const kit = window.__miraiToolKit;
  if (!kit || window.top !== window || window.__miraiTools.ruler) return;
  const NAME = 'ruler';
  const css = `
    .box { position: fixed; border: 1px solid var(--accent); background: rgba(217,119,87,0.12); pointer-events: none; }
    .gap { position: fixed; background: #b85c3e; pointer-events: none; }
  `;
  let root = null;
  let first = null;
  let firstBox = null;
  let secondBox = null;
  let sizeLabel = null;
  let gapLine = null;
  let gapLabel = null;
  let removeEscape = null;
  let alt = false;

  const place = (node, rect) => {
    node.style.cssText = `left:${rect.left}px;top:${rect.top}px;width:${rect.width}px;height:${rect.height}px;`;
  };

  const distance = (a, b) => {
    const horizontal = Math.max(b.left - a.right, a.left - b.right, 0);
    const vertical = Math.max(b.top - a.bottom, a.top - b.bottom, 0);
    return { horizontal: Math.round(horizontal), vertical: Math.round(vertical) };
  };

  const showGap = (a, b, event) => {
    const gap = distance(a, b);
    gapLabel.textContent = `${gap.horizontal}px across, ${gap.vertical}px down`;
    gapLabel.style.left = `${event.clientX + 14}px`;
    gapLabel.style.top = `${event.clientY + 16}px`;
    gapLabel.style.display = 'block';
    const centreA = { x: a.left + a.width / 2, y: a.top + a.height / 2 };
    const centreB = { x: b.left + b.width / 2, y: b.top + b.height / 2 };
    const x = Math.min(centreA.x, centreB.x);
    const y = Math.min(centreA.y, centreB.y);
    gapLine.style.cssText = `left:${x}px;top:${y}px;width:${Math.abs(centreA.x - centreB.x) || 1}px;height:${Math.abs(centreA.y - centreB.y) || 1}px;opacity:0.5;`;
  };

  const onMove = (event) => {
    alt = event.altKey;
    const element = kit.elementAt(event);
    if (!element) return;
    const rect = element.getBoundingClientRect();
    if (alt && first && first !== element) {
      place(secondBox, rect);
      secondBox.style.display = 'block';
      showGap(first.getBoundingClientRect(), rect, event);
      return;
    }
    first = element;
    secondBox.style.display = 'none';
    gapLabel.style.display = 'none';
    gapLine.style.cssText = 'display:none;';
    place(firstBox, rect);
    sizeLabel.textContent = `${Math.round(rect.width)} x ${Math.round(rect.height)}`;
    sizeLabel.style.left = `${Math.max(rect.left, 0)}px`;
    sizeLabel.style.top = `${Math.max(rect.top - 24, 0)}px`;
  };

  const stop = () => {
    document.removeEventListener('mousemove', onMove, true);
    if (removeEscape) removeEscape();
    kit.close(NAME);
    first = null;
  };

  const start = () => {
    root = kit.open(NAME, css);
    firstBox = document.createElement('div');
    firstBox.className = 'box';
    secondBox = document.createElement('div');
    secondBox.className = 'box';
    secondBox.style.display = 'none';
    sizeLabel = document.createElement('div');
    sizeLabel.className = 'label';
    gapLine = document.createElement('div');
    gapLine.className = 'gap';
    gapLabel = document.createElement('div');
    gapLabel.className = 'label';
    gapLabel.style.display = 'none';
    [firstBox, secondBox, gapLine, sizeLabel, gapLabel].forEach((node) => root.appendChild(node));
    if (kit.hint) kit.hint(root, 'Measure spacing', 'Hover a box, hold Alt over another for the gap');
    document.addEventListener('mousemove', onMove, true);
    removeEscape = kit.onEscape(NAME, stop);
  };

  window.__miraiTools.ruler = { toggle: () => (kit.isOpen(NAME) ? stop() : start()) };
})();
