// One-off dev step after fetch-avatars.js: shrinks assets/*.svg in place (no dependencies).
// Drops the <metadata> block (the licence is in LICENSE-notionists.txt), rounds path numbers to whole units
// (the viewBox is 1744 wide and a face is drawn at 20-28 px, so a unit is under 0.02 px) and squeezes whitespace.
const fs = require('fs');
const path = require('path');
const folder = path.join(__dirname, '..', 'assets');

/** Rounds every number in path data; a space keeps two numbers apart once their dots are gone. */
function roundPath(data) {
  let out = '';
  let last = 0;
  for (const match of data.matchAll(/-?(?:\d*\.\d+|\d+)(?:e-?\d+)?/g)) {
    out += data.slice(last, match.index);
    const rounded = String(Math.round(Number(match[0])) || 0);
    const needsSpace = /\d$/.test(out) && !rounded.startsWith('-');
    out += (needsSpace ? ' ' : '') + rounded;
    last = match.index + match[0].length;
  }
  return out + data.slice(last);
}

let before = 0;
let after = 0;
for (const file of fs.readdirSync(folder).filter((name) => name.endsWith('.svg'))) {
  const full = path.join(folder, file);
  const text = fs.readFileSync(full, 'utf8');
  const small = text
    .replace(/<metadata[\s\S]*?<\/metadata>/g, '')
    .replace(/ d="([^"]*)"/g, (_, data) => ` d="${roundPath(data)}"`)
    .replace(/\s+/g, ' ')
    .replace(/> </g, '><');
  before += text.length;
  after += small.length;
  fs.writeFileSync(full, small);
}
console.log(`avatars: ${Math.round(before / 1024)} KB -> ${Math.round(after / 1024)} KB`);
