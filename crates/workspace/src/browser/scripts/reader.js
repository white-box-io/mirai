// Reader mode: shows the page's main text in a clean, readable column on top of the page. Run again to close.
(() => {
  const existing = document.getElementById("mirai-reader");
  if (existing) {
    existing.remove();
    document.documentElement.style.overflow = "";
    return "closed";
  }

  const scoreOf = (element) => {
    const paragraphs = element.querySelectorAll(":scope > p, :scope > div > p");
    let textLength = 0;
    paragraphs.forEach((paragraph) => (textLength += paragraph.innerText.length));
    return textLength;
  };

  const pickMainContent = () => {
    const preferred = document.querySelector("article, main, [role=main]");
    if (preferred && preferred.innerText.length > 500) return preferred;
    let best = document.body;
    let bestScore = 0;
    document.querySelectorAll("div, section, article").forEach((candidate) => {
      const score = scoreOf(candidate);
      if (score > bestScore) {
        best = candidate;
        bestScore = score;
      }
    });
    return best;
  };

  const keepTags = new Set(["H1", "H2", "H3", "H4", "P", "UL", "OL", "LI", "PRE", "BLOCKQUOTE", "IMG", "FIGURE", "TABLE"]);
  const cleanCopy = (source) => {
    const fragment = document.createElement("div");
    source.querySelectorAll("h1, h2, h3, h4, p, ul, ol, pre, blockquote, img, table").forEach((node) => {
      if (!keepTags.has(node.tagName)) return;
      if (node.closest("nav, footer, aside, form, [aria-hidden=true]")) return;
      if (node.parentElement && node.parentElement.closest("ul, ol, pre, blockquote, table") && node.tagName !== "IMG") return;
      if (node.tagName !== "IMG" && node.innerText.trim().length === 0) return;
      const copy = node.cloneNode(true);
      copy.removeAttribute("class");
      copy.removeAttribute("style");
      fragment.appendChild(copy);
    });
    return fragment;
  };

  const reader = document.createElement("div");
  reader.id = "mirai-reader";
  reader.setAttribute("style", "position:fixed;inset:0;z-index:2147483646;overflow:auto;background:#fbfaf7;color:#1d1d1f;font:18px/1.7 Georgia,serif;");
  const column = document.createElement("div");
  column.setAttribute("style", "max-width:720px;margin:0 auto;padding:48px 24px 96px;");
  const title = document.createElement("h1");
  title.textContent = document.title;
  title.setAttribute("style", "font:700 32px/1.25 system-ui,sans-serif;margin:0 0 32px;");
  column.appendChild(title);
  column.appendChild(cleanCopy(pickMainContent()));
  column.querySelectorAll("img").forEach((image) => image.setAttribute("style", "max-width:100%;height:auto;"));
  column.querySelectorAll("pre").forEach((block) => block.setAttribute("style", "overflow:auto;background:#f0eee9;padding:12px;font:14px/1.5 monospace;"));
  reader.appendChild(column);
  document.documentElement.appendChild(reader);
  document.documentElement.style.overflow = "hidden";
  return "opened";
})();
