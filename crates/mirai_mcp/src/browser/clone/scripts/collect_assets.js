// browser_save_page, step 1: the page's final HTML with every asset address made absolute, plus the list of those addresses.
async (input) => {
  const LINK_RELS = ['stylesheet', 'icon', 'shortcut icon', 'apple-touch-icon', 'preload', 'modulepreload', 'manifest'];
  const URL_ATTRIBUTES = [
    ['script[src]', 'src'],
    ['img[src]', 'src'],
    ['img[data-src]', 'data-src'],
    ['source[src]', 'src'],
    ['video[src]', 'src'],
    ['video[poster]', 'poster'],
    ['audio[src]', 'src'],
    ['input[type=image][src]', 'src'],
  ];
  const addresses = new Set();
  const absolute = (value) => {
    try {
      const address = new URL(value, document.baseURI);
      address.hash = '';
      return /^https?:$/.test(address.protocol) ? address.href : null;
    } catch (error) {
      return null;
    }
  };
  const absoluteCss = (css) =>
    css.replace(/url\(\s*(['"]?)([^'")]+)\1\s*\)/gi, (whole, quote, value) => {
      const address = absolute(value.trim());
      if (!address) return whole;
      addresses.add(address);
      return 'url("' + address + '")';
    });
  const absoluteSrcset = (srcset) =>
    srcset
      .split(',')
      .map((candidate) => {
        const [value, descriptor] = candidate.trim().split(/\s+/);
        const address = value && absolute(value);
        if (!address) return candidate.trim();
        addresses.add(address);
        return descriptor ? address + ' ' + descriptor : address;
      })
      .join(', ');

  const copy = document.documentElement.cloneNode(true);
  for (const link of copy.querySelectorAll('link[href]')) {
    const rel = (link.getAttribute('rel') || '').toLowerCase();
    if (!LINK_RELS.some((wanted) => rel.split(/\s+/).includes(wanted) || rel === wanted)) continue;
    const address = absolute(link.getAttribute('href'));
    if (!address) continue;
    addresses.add(address);
    link.setAttribute('href', address);
  }
  for (const [selector, attribute] of URL_ATTRIBUTES) {
    for (const element of copy.querySelectorAll(selector)) {
      const address = absolute(element.getAttribute(attribute));
      if (!address) continue;
      addresses.add(address);
      element.setAttribute(attribute, address);
    }
  }
  for (const element of copy.querySelectorAll('img[srcset], source[srcset]')) {
    element.setAttribute('srcset', absoluteSrcset(element.getAttribute('srcset')));
  }
  for (const element of copy.querySelectorAll('[style*="url("]')) {
    element.setAttribute('style', absoluteCss(element.getAttribute('style')));
  }
  for (const style of copy.querySelectorAll('style')) {
    style.textContent = absoluteCss(style.textContent);
  }
  for (const element of copy.querySelectorAll('[integrity]')) element.removeAttribute('integrity');
  for (const element of copy.querySelectorAll('base')) element.remove();
  for (const element of copy.querySelectorAll('[data-mirai-ref]')) element.removeAttribute('data-mirai-ref');

  const doctype = document.doctype ? '<!DOCTYPE ' + document.doctype.name + '>\n' : '';
  return { url: location.href, title: document.title, html: doctype + copy.outerHTML, assets: [...addresses] };
}
