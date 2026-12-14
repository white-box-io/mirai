(function () {
  if (window.top !== window) return;
  const MAX_NODES = 800;
  const MAX_CHARS = 40000;
  const SKIPPED_TAGS = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEXTAREA', 'CODE', 'PRE', 'SVG']);
  let nodes = [];
  let originals = [];

  const isShown = (element) => {
    if (!element || SKIPPED_TAGS.has(element.tagName.toUpperCase())) return false;
    if (element.closest('script, style, noscript, textarea, code, pre, svg')) return false;
    const box = element.getBoundingClientRect();
    return box.width > 0 && box.height > 0 && getComputedStyle(element).visibility !== 'hidden';
  };

  const restore = () => {
    nodes.forEach((node, index) => {
      node.nodeValue = originals[index];
    });
    nodes = [];
    originals = [];
  };

  const collect = () => {
    restore();
    const texts = [];
    let characters = 0;
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (walker.nextNode() && nodes.length < MAX_NODES && characters < MAX_CHARS) {
      const node = walker.currentNode;
      const text = node.nodeValue.trim();
      if (!text || !/\p{L}/u.test(text) || !isShown(node.parentElement)) continue;
      nodes.push(node);
      originals.push(node.nodeValue);
      texts.push(text);
      characters += text.length;
    }
    window.ipc.postMessage(JSON.stringify({ kind: 'translate-texts', texts }));
  };

  const apply = (pairs) => {
    for (const [index, text] of pairs) {
      const node = nodes[index];
      if (!node) continue;
      const original = originals[index];
      const lead = original.match(/^\s*/)[0];
      const trail = original.match(/\s*$/)[0];
      node.nodeValue = lead + text + trail;
    }
  };

  window.__miraiTranslate = { collect, apply, restore };
})();
