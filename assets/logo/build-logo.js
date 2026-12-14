// Builds Mirai's logo files from the Mirai sparkle mark + Poppins SemiBold (text turned into outlines,
// so no font is needed when the files are used). Requires opentype.js, sharp, png-to-ico:
//   NODE_PATH=<folder with them> node assets/logo/build-logo.js <Poppins-SemiBold.ttf>
const fs = require("fs");
const path = require("path");
const opentype = require("opentype.js");
const sharp = require("sharp");
const pngToIcoModule = require("png-to-ico");
const pngToIco = pngToIcoModule.default || pngToIcoModule;

const OUT = __dirname;
const TILE_COLOR = "#1e2227";
const INK = "#111111";
const PAPER = "#f2f2f2";
const LIGHT_TILE = "#f2f2f2";

// The Mirai mark on a 100x100 grid: four large petals, four small edge sparks, one centre dot.
const PETALS =
  "M30 13 Q32.04 27.96 47 30 Q32.04 32.04 30 47 Q27.96 32.04 13 30 Q27.96 27.96 30 13Z" +
  "M70 13 Q72.04 27.96 87 30 Q72.04 32.04 70 47 Q67.96 32.04 53 30 Q67.96 27.96 70 13Z" +
  "M30 53 Q32.04 67.96 47 70 Q32.04 72.04 30 87 Q27.96 72.04 13 70 Q27.96 67.96 30 53Z" +
  "M70 53 Q72.04 67.96 87 70 Q72.04 72.04 70 87 Q67.96 72.04 53 70 Q67.96 67.96 70 53Z";
const SPARKS =
  "M50 3 Q51.05 8.95 57 10 Q51.05 11.05 50 17 Q48.95 11.05 43 10 Q48.95 8.95 50 3Z" +
  "M90 43 Q91.05 48.95 97 50 Q91.05 51.05 90 57 Q88.95 51.05 83 50 Q88.95 48.95 90 43Z" +
  "M50 83 Q51.05 88.95 57 90 Q51.05 91.05 50 97 Q48.95 91.05 43 90 Q48.95 88.95 50 83Z" +
  "M10 43 Q11.05 48.95 17 50 Q11.05 51.05 10 57 Q8.95 51.05 3 50 Q8.95 48.95 10 43Z";

// `simple` drops the tiny edge sparks, so nothing turns to mud at 16-32 px.
function markGroup(fill, simple) {
  const sparks = simple ? "" : SPARKS;
  return `<g fill="${fill}"><path d="${PETALS}${sparks}"/><circle cx="50" cy="50" r="11"/></g>`;
}

// Place the 100-grid mark on a 1024 tile. The mark spans ~94 units, so 6.3 fills about 62% of the tile.
function placedMark(fill, simple, scale) {
  return `<g transform="translate(512 512) scale(${scale || 6.3}) translate(-50 -50)">${markGroup(fill, simple)}</g>`;
}

function markSvg(fill, simple) {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">${markGroup(fill, simple)}</svg>\n`;
}

function tileSvg(fill, background, radius, scale, simple) {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">` +
    `<rect width="1024" height="1024" rx="${radius}" fill="${background}"/>` +
    `${placedMark(fill, simple, scale)}</svg>\n`;
}

// "mirai" in Poppins SemiBold as outlines; the mark matches the word's height and sits on its middle.
function lockupSvg(font, color, simple) {
  const size = 400;
  const tracking = -0.02 * size;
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
  const wordHeight = box.y2 - box.y1;
  const markSize = wordHeight * 1.1;
  const gap = size * 0.18;
  const markScale = markSize / 100;
  const padding = 30;
  const totalWidth = padding * 2 + markSize + gap + wordWidth;
  const totalHeight = padding * 2 + markSize;
  const markTop = padding;
  const wordOffsetY = padding + markSize / 2 - (wordTop + wordHeight / 2);
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${totalWidth.toFixed(0)} ${totalHeight.toFixed(0)}">` +
    `<g transform="translate(${padding} ${markTop}) scale(${markScale.toFixed(5)})">${markGroup(color, simple)}</g>` +
    `<path transform="translate(${(padding + markSize + gap).toFixed(1)} ${wordOffsetY.toFixed(1)})" d="${combined}" fill="${color}"/></svg>\n`;
}

async function writePng(source, file, options) {
  await sharp(Buffer.from(source)).resize(options).png().toFile(file);
}

async function main() {
  const raw = fs.readFileSync(process.argv[2]);
  const buffer = raw.buffer.slice(raw.byteOffset, raw.byteOffset + raw.byteLength);
  const font = opentype.parse(buffer);
  fs.writeFileSync(path.join(OUT, "mirai-mark.svg"), markSvg(INK, false));
  fs.writeFileSync(path.join(OUT, "mirai-mark-light.svg"), markSvg(PAPER, false));
  fs.writeFileSync(path.join(OUT, "mirai-tile.svg"), tileSvg(PAPER, TILE_COLOR, 230, 6.3, false));
  fs.writeFileSync(path.join(OUT, "mirai-tile-small.svg"), tileSvg(PAPER, TILE_COLOR, 230, 6.6, true));
  fs.writeFileSync(path.join(OUT, "mirai-tile-dark.svg"), tileSvg(PAPER, TILE_COLOR, 230, 6.3, false));
  fs.writeFileSync(path.join(OUT, "mirai-tile-light.svg"), tileSvg(INK, LIGHT_TILE, 230, 6.3, false));
  fs.writeFileSync(path.join(OUT, "mirai-lockup.svg"), lockupSvg(font, INK, false));
  fs.writeFileSync(path.join(OUT, "mirai-lockup-light.svg"), lockupSvg(font, PAPER, false));

  const pngFolder = path.join(OUT, "png");
  fs.mkdirSync(pngFolder, { recursive: true });
  const iconSizes = [16, 20, 24, 32, 48, 64, 128, 256];
  const icoInputs = [];
  for (const size of iconSizes) {
    const simple = size <= 32;
    const source = tileSvg(PAPER, TILE_COLOR, 230, 6.6, simple);
    const file = path.join(pngFolder, `mirai-${size}.png`);
    await writePng(source, file, { width: size, height: size });
    icoInputs.push(file);
  }
  await writePng(tileSvg(PAPER, TILE_COLOR, 230, 6.3, false), path.join(pngFolder, "mirai-512.png"), { width: 512, height: 512 });
  await writePng(lockupSvg(font, PAPER, false), path.join(pngFolder, "mirai-lockup-light.png"), { height: 240 });
  await writePng(lockupSvg(font, INK, false), path.join(pngFolder, "mirai-lockup.png"), { height: 240 });

  // Platform icons: dark tile with the light mark, light tile with the ink mark.
  await writePng(tileSvg(PAPER, TILE_COLOR, 200, 6.3, false), path.join(pngFolder, "mirai-windows-dark-256.png"), { width: 256, height: 256 });
  await writePng(tileSvg(INK, LIGHT_TILE, 200, 6.3, false), path.join(pngFolder, "mirai-windows-light-256.png"), { width: 256, height: 256 });
  await writePng(tileSvg(PAPER, TILE_COLOR, 230, 6.3, false), path.join(pngFolder, "mirai-macos-dark-1024.png"), { width: 1024, height: 1024 });
  await writePng(tileSvg(INK, LIGHT_TILE, 230, 6.3, false), path.join(pngFolder, "mirai-macos-light-1024.png"), { width: 1024, height: 1024 });

  fs.writeFileSync(path.join(OUT, "mirai.ico"), await pngToIco(icoInputs));
  console.log("logo files written to", OUT);
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
