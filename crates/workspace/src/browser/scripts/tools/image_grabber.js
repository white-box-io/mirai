(function () {
  const kit = window.__miraiToolKit;
  if (!kit || window.top !== window || window.__miraiTools.imageGrabber) return;
  const NAME = 'image-grabber';
  const css = `
    .grabber { right: 12px; top: 12px; width: 340px; max-height: 80vh; overflow: auto; }
    .row { display: grid; grid-template-columns: 56px 1fr auto; gap: 8px; align-items: center; padding: 6px 8px; border-bottom: 1px solid #30363d; }
    .thumb { width: 56px; height: 40px; object-fit: contain; background: #24292e; }
    .url { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .actions { display: flex; gap: 4px; }
  `;

  const collect = () => {
    const found = new Map();
    document.querySelectorAll('img').forEach((image) => {
      const url = image.currentSrc || image.src;
      if (url && !url.startsWith('data:') && !found.has(url)) found.set(url, `${image.naturalWidth} x ${image.naturalHeight}`);
    });
    document.querySelectorAll('*').forEach((element) => {
      const match = /url\(["']?([^"')]+)["']?\)/.exec(getComputedStyle(element).backgroundImage);
      if (match && !match[1].startsWith('data:') && !found.has(match[1])) found.set(match[1], 'background');
    });
    return Array.from(found.entries());
  };

  const fileName = (url) => decodeURIComponent(url.split('?')[0].split('/').pop() || 'image').slice(0, 80) || 'image';

  const download = (url) => {
    const save = (href) => {
      const link = document.createElement('a');
      link.href = href;
      link.download = fileName(url);
      document.body.appendChild(link);
      link.click();
      link.remove();
    };
    fetch(url).then((response) => response.blob()).then((blob) => save(URL.createObjectURL(blob))).catch(() => save(url));
  };

  const row = ([url, size]) => `<div class="row" data-url="${kit.text(url)}">
      <img class="thumb" src="${kit.text(url)}">
      <div><div class="url" title="${kit.text(url)}">${kit.text(fileName(url))}</div><div class="muted">${kit.text(size)}</div></div>
      <div class="actions"><button class="action" data-do="download">Download</button><button class="action" data-do="copy">Copy URL</button></div>
    </div>`;

  const show = () => {
    const images = collect();
    const root = kit.open(NAME, css);
    const panel = document.createElement('div');
    panel.className = 'panel grabber';
    panel.innerHTML = `<div class="head"><span>Images (${images.length})</span><button class="close">x</button></div>${images.map(row).join('') || '<div style="padding:8px" class="muted">No images found</div>'}`;
    panel.querySelector('.close').addEventListener('click', () => kit.close(NAME));
    panel.addEventListener('click', (event) => {
      const button = event.target.closest('button[data-do]');
      if (!button) return;
      const url = button.closest('.row').dataset.url;
      if (button.dataset.do === 'copy') kit.copy(url, false);
      else download(url);
    });
    root.appendChild(panel);
    kit.onEscape(NAME, () => kit.close(NAME));
  };

  window.__miraiTools.imageGrabber = { toggle: () => (kit.isOpen(NAME) ? kit.close(NAME) : show()) };
})();
