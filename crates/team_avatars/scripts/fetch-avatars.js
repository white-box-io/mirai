// One-off dev script: saves 48 DiceBear Notionists faces (CC0) as assets/agent-00.svg .. agent-47.svg.
// Run from the crate folder: node scripts/fetch-avatars.js. Not used at runtime.
const fs = require('fs');
const path = require('path');
const out = path.join(__dirname, '..', 'assets');
fs.mkdirSync(out, { recursive: true });
(async () => {
  for (let index = 0; index < 48; index++) {
    const seed = `agent-${String(index).padStart(2, '0')}`;
    const response = await fetch(`https://api.dicebear.com/9.x/notionists/svg?seed=${seed}`);
    if (!response.ok) throw new Error(`${seed}: HTTP ${response.status}`);
    fs.writeFileSync(path.join(out, `${seed}.svg`), await response.text());
  }
  console.log('saved 48 avatars to', out);
})().catch((error) => { console.error(error.message); process.exit(1); });
