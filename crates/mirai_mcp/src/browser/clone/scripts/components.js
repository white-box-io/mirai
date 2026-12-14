// browser_components: repeated structures (same tag + classes at least 3 times), each with a selector, count, sample and box.
async (input) => {
  const MIN_REPEATS = 3;
  const MAX_GROUPS = 25;
  const MAX_CLASSES = 4;
  const SAMPLE_LIMIT = 600;
  const SKIPPED_TAGS = new Set(['HTML', 'HEAD', 'BODY', 'SCRIPT', 'STYLE', 'LINK', 'META', 'NOSCRIPT', 'BR', 'TITLE']);
  const PLAIN_TAGS = new Set(['LI', 'BUTTON', 'A', 'ARTICLE', 'TR', 'FIGURE', 'INPUT', 'SELECT', 'TEXTAREA', 'IMG']);

  const isVisible = (element) => {
    const box = element.getBoundingClientRect();
    if (box.width <= 0 || box.height <= 0) return false;
    const style = getComputedStyle(element);
    return style.visibility !== 'hidden' && style.display !== 'none';
  };
  const classesOf = (element) => [...element.classList].sort().slice(0, MAX_CLASSES);
  const selectorOf = (element) => element.tagName.toLowerCase() + classesOf(element).map((name) => '.' + CSS.escape(name)).join('');
  const kindOf = (element, descendants) => {
    const tag = element.tagName;
    if (tag === 'BUTTON' || element.getAttribute('role') === 'button' || /(^|\s)btn/.test(element.className)) return 'button';
    if (tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA') return 'field';
    const inNav = !!element.closest('nav, header, [role=navigation]');
    if (tag === 'A') return inNav ? 'nav link' : 'link';
    if (tag === 'LI') return inNav ? 'nav item' : 'list item';
    if (element.querySelector('img, picture, svg') && element.querySelector('h1, h2, h3, h4, h5, h6, p')) return 'card';
    return descendants >= 4 ? 'block' : 'element';
  };
  const sampleOf = (element) => {
    const html = element.outerHTML.replace(/\sdata-mirai-ref="[^"]*"/g, '');
    return html.length > SAMPLE_LIMIT ? html.slice(0, SAMPLE_LIMIT) + '...' : html;
  };
  const boxOf = (element) => {
    const box = element.getBoundingClientRect();
    return { x: Math.round(box.left + scrollX), y: Math.round(box.top + scrollY), width: Math.round(box.width), height: Math.round(box.height) };
  };

  const groups = new Map();
  for (const element of document.body.querySelectorAll('*')) {
    if (!(element instanceof HTMLElement) || SKIPPED_TAGS.has(element.tagName)) continue;
    if (!element.classList.length && !PLAIN_TAGS.has(element.tagName)) continue;
    if (!isVisible(element)) continue;
    const key = selectorOf(element);
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(element);
  }

  const found = [];
  for (const [selector, members] of groups) {
    if (members.length < MIN_REPEATS) continue;
    const first = members[0];
    const descendants = first.querySelectorAll('*').length;
    found.push({
      selector,
      kind: kindOf(first, descendants),
      count: members.length,
      parentCount: new Set(members.map((member) => member.parentElement)).size,
      descendants,
      box: boxOf(first),
      sample: sampleOf(first),
    });
  }
  found.sort((left, right) => right.count - left.count || right.descendants - left.descendants);
  return { components: found.slice(0, MAX_GROUPS), groupsFound: found.length };
}
