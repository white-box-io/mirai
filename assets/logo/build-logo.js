// Builds Mirai's logo files from geometry + Sora SemiBold (text turned into outlines, no font needed later).
// Needs opentype.js, sharp, png-to-ico: NODE_PATH=<folder with them> node assets/logo/build-logo.js <Sora-SemiBold.ttf>
const fs = require("fs");
const path = require("path");
const opentype = require("opentype.js");
const sharp = require("sharp");
const pngToIco = require("png-to-ico");

const OUT = __dirname;
const CENTER = 512;
const TILE_COLOR = "#1e2227";
const INK = "#111111";
const PAPER = "#f2f2f2";

function hexagon(radius) {
  return [-90, -30, 30, 90, 150, 210]
    .map((degrees) => {
      const radians = (degrees * Math.PI) / 180;
      return `${(CENTER + radius * Math.cos(radians)).toFixed(1)},${(CENTER + radius * Math.sin(radians)).toFixed(1)}`;
    })
    .join(" ");
}

// Six worker cells around one solid leader cell. `gap` widens at small sizes so the cuts stay visible.
function markShapes(gap, color) {
  const spokeEnds = [-90, -30, 30, 90, 150, 210].map((degrees) => {
    const radians = (degrees * Math.PI) / 180;
    return [CENTER + 480 * Math.cos(radians), CENTER + 480 * Math.sin(radians)];
  });
  const spokes = spokeEnds.map(([x, y]) => `<line x1="512" y1="512" x2="${x.toFixed(1)}" y2="${y.toFixed(1)}" stroke="black" stroke-width="${gap}"/>`).join("");
  const innerCut = 250 + (gap - 30) * 0.6;
  const leader = 180 - (gap - 30) * 0.4;
  const id = `cuts-${gap}`;
  return `<defs><mask id="${id}"><rect width="1024" height="1024" fill="white"/>${spokes}<polygon points="${hexagon(innerCut)}" fill="black"/></mask></defs>` +
    `<polygon points="${hexagon(440)}" fill="${color}" mask="url(#${id})"/><polygon points="${hexagon(leader)}" fill="${color}"/>`;
}

function markSvg(gap, color) {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">${markShapes(gap, color)}</svg>\n`;
}

function tileSvg(gap) {
  // Mark at about 62% of the tile, optically centred.
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><rect width="1024" height="1024" rx="230" fill="${TILE_COLOR}"/>` +
    `<g transform="translate(512 512) scale(0.66) translate(-512 -512)">${markShapes(gap, PAPER)}</g></svg>\n`;
}

// "mirai" in Sora SemiBold as outlines, tracking -0.03em; the mark matches the word's height and sits on its middle.
function lockupSvg(font, color) {
  const size = 400;
  const tracking = -0.03 * size;
  let x = 0;
  const glyphPaths = [];
  for (const glyph of font.stringToGlyphs("mirai")) {
    glyphPaths.push(glyph.getPath(x, 0, size).toPathData(2));
    x += (glyph.advanceWidth / font.unitsPerEm) * size + tracking;
  }
  const combined = glyphPaths.join(" ");
  const box = font.getPath("mirai", 0, 0, size).getBoundingBox();
  const wordWidth = x - tracking;
  const wordTop = box.y1;
  const wordBottom = box.y2;
  const wordHeight = wordBottom - wordTop;
  const markSize = wordHeight * 1.22;
  const gap = size * 0.2;
  const markScale = markSize / 1024;
  const padding = 40;
  const totalWidth = padding * 2 + markSize + gap + wordWidth;
  const totalHeight = padding * 2 + markSize;
  const markTop = padding;
  const wordOffsetY = padding + markSize / 2 - (wordTop + wordHeight / 2);
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${totalWidth.toFixed(0)} ${totalHeight.toFixed(0)}">` +
    `<g transform="translate(${padding} ${markTop}) scale(${markScale.toFixed(5)})">${markShapes(30, color)}</g>` +
    `<path transform="translate(${(padding + markSize + gap).toFixed(1)} ${wordOffsetY.toFixed(1)})" d="${combined}" fill="${color}"/></svg>\n`;
}

async function main() {
  const fontFile = process.argv[2];
  const font = opentype.loadSync(fontFile);
  fs.writeFileSync(path.join(OUT, "mirai-mark.svg"), markSvg(30, INK));
  fs.writeFileSync(path.join(OUT, "mirai-mark-light.svg"), markSvg(30, PAPER));
  fs.writeFileSync(path.join(OUT, "mirai-tile.svg"), tileSvg(30));
  fs.writeFileSync(path.join(OUT, "mirai-tile-small.svg"), tileSvg(64));
  fs.writeFileSync(path.join(OUT, "mirai-lockup.svg"), lockupSvg(font, INK));
  fs.writeFileSync(path.join(OUT, "mirai-lockup-light.svg"), lockupSvg(font, PAPER));

  const pngFolder = path.join(OUT, "png");
  fs.mkdirSync(pngFolder, { recursive: true });
  const iconSizes = [16, 20, 24, 32, 48, 64, 128, 256];
  const icoInputs = [];
  for (const size of iconSizes) {
    const source = size <= 32 ? tileSvg(64) : tileSvg(30);
    const file = path.join(pngFolder, `mirai-${size}.png`);
    await sharp(Buffer.from(source)).resize(size, size).png().toFile(file);
    icoInputs.push(file);
  }
  await sharp(Buffer.from(tileSvg(30))).resize(512, 512).png().toFile(path.join(pngFolder, "mirai-512.png"));
  // The splash screen draws these at 120 px high, so 240 px keeps them sharp on 2x screens.
  await sharp(Buffer.from(lockupSvg(font, PAPER))).resize({ height: 240 }).png().toFile(path.join(pngFolder, "mirai-lockup-light.png"));
  await sharp(Buffer.from(lockupSvg(font, INK))).resize({ height: 240 }).png().toFile(path.join(pngFolder, "mirai-lockup.png"));
  fs.writeFileSync(path.join(OUT, "mirai.ico"), await pngToIco(icoInputs));
  console.log("logo files written to", OUT);
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
