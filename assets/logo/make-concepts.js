// Draws the three Mirai logo concepts (flat, one colour, 1024 grid) and a preview page.
// Run: node assets/logo/make-concepts.js, then open assets/logo/preview.html.
const fs = require("fs");
const path = require("path");

const CENTER = 512;
const GAP = 30;

function hexagonPoints(radius) {
  const angles = [-90, -30, 30, 90, 150, 210];
  return angles.map((degrees) => {
    const radians = (degrees * Math.PI) / 180;
    return [CENTER + radius * Math.cos(radians), CENTER + radius * Math.sin(radians)];
  });
}

function polygon(points) {
  return points.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(" ");
}

function spokes(radius) {
  return hexagonPoints(radius + 40)
    .map(([x, y]) => `<line x1="${CENTER}" y1="${CENTER}" x2="${x.toFixed(1)}" y2="${y.toFixed(1)}" stroke="black" stroke-width="${GAP}"/>`)
    .join("");
}

function svg(body, mask = "") {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" fill="currentColor">${mask}${body}</svg>\n`;
}

// A: hexagon cluster. Six outer cells around one solid leader cell in the middle.
const clusterMask = `<defs><mask id="cluster-cuts"><rect width="1024" height="1024" fill="white"/>${spokes(440)}<polygon points="${polygon(hexagonPoints(250))}" fill="black"/></mask></defs>`;
const cluster = svg(`<polygon points="${polygon(hexagonPoints(440))}" mask="url(#cluster-cuts)"/><polygon points="${polygon(hexagonPoints(180))}"/>`, clusterMask);

// B: faceted hexagon. Six triangles (the agents) meeting at an open core (the leader's seat).
const facetMask = `<defs><mask id="facet-cuts"><rect width="1024" height="1024" fill="white"/>${spokes(440)}<polygon points="${polygon(hexagonPoints(110))}" fill="black"/></mask></defs>`;
const faceted = svg(`<polygon points="${polygon(hexagonPoints(440))}" mask="url(#facet-cuts)"/>`, facetMask);

// C: H from a hexagon. Top and bottom notches cut out of one cell leave the letter H.
const notch = 120;
const hMask = `<defs><mask id="h-cuts"><rect width="1024" height="1024" fill="white"/><rect x="${CENTER - notch}" y="0" width="${notch * 2}" height="${CENTER - 85}" fill="black"/><rect x="${CENTER - notch}" y="${CENTER + 85}" width="${notch * 2}" height="${1024 - CENTER - 85}" fill="black"/></mask></defs>`;
const letterH = svg(`<polygon points="${polygon(hexagonPoints(450))}" mask="url(#h-cuts)"/>`, hMask);

const concepts = [
  ["a-cluster", "A · Hexagon cluster", "Six worker cells around one solid leader cell: the mirai, with Claude in the middle.", cluster],
  ["b-faceted", "B · Faceted hexagon", "One cell cut into six facets meeting at an open core: many agents, one centre.", faceted],
  ["c-letter-h", "C · Hexagon H", "One mirai cell with two notches cut out, leaving the letter H.", letterH],
];

const folder = __dirname;
for (const [file, , , markup] of concepts) {
  fs.writeFileSync(path.join(folder, `${file}.svg`), markup);
}

const sizes = [256, 64, 32, 16];
const row = (markup, background, colour) =>
  `<div class="row" style="background:${background};color:${colour}">${sizes.map((size) => `<div class="cell" style="width:${size}px;height:${size}px">${markup}</div>`).join("")}<span class="word" style="color:${colour}"><span class="mini">${markup}</span>mirai</span></div>`;
const cards = concepts
  .map(([, title, idea, markup]) => `<section><h2>${title}</h2><p>${idea}</p>${row(markup, "#ffffff", "#111111")}${row(markup, "#1e2227", "#f2f2f2")}</section>`)
  .join("");
const page = `<!doctype html><html><head><meta charset="utf-8"><title>Mirai logo concepts</title><style>
body{margin:0;padding:32px;font-family:system-ui,sans-serif;background:#eceff3;color:#111}
section{background:#fff;border-radius:12px;padding:20px 24px;margin:0 0 24px;max-width:980px}
h2{margin:0 0 4px;font-size:20px}p{margin:0 0 16px;color:#555}
.row{display:flex;align-items:center;gap:28px;padding:20px;border-radius:8px;margin-bottom:10px}
.cell svg{width:100%;height:100%;display:block}
.word{display:flex;align-items:center;gap:10px;font-size:34px;font-weight:700;letter-spacing:-0.02em;margin-left:auto}
.mini{width:34px;height:34px;display:inline-block}.mini svg{width:100%;height:100%;display:block}
</style></head><body><h1>Mirai logo concepts</h1>${cards}</body></html>`;
fs.writeFileSync(path.join(folder, "preview.html"), page);
console.log("written", concepts.map(([file]) => file).join(", "));
