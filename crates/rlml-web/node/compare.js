// The wasm module and the native `rlml gen --json` generate the same
// (RLML-kartografi.md step 3b): node compare.js PKG_DIR WORK_DIR, where
// WORK_DIR holds NAME.bundle.json and NAME.native.json for each case of
// cases.txt (`GAME MAP SEED [SHOW] [ARG=VALUE ...]`, one a line).
const path = require('path');
const fs = require('fs');
const [pkg, work] = process.argv.slice(2);
const wasm = require(path.resolve(pkg, 'rlml_web.js'));
let ok = true;
for (const line of fs.readFileSync(path.join(work, 'cases.txt'), 'utf8').split('\n')) {
  if (!line.trim()) continue;
  const [game, map, seed, ...rest] = line.trim().split(/\s+/);
  const show = rest.filter(w => !w.includes('='));
  const args = Object.fromEntries(rest.filter(w => w.includes('=')).map(w => w.split('=')));
  const bundle = JSON.parse(fs.readFileSync(path.join(work, game + '.bundle.json'), 'utf8'));
  const t = Date.now();
  const out = wasm.carto_generate(bundle, map, args, Number(seed), show);
  const native = fs.readFileSync(path.join(work, `${game}-${map}-${seed}.native.json`), 'utf8').trim();
  const same = out === native;
  ok = ok && same;
  console.log(`${game} ${map} ${seed}: ${same ? 'same' : 'DIFFERENT'} (${Date.now() - t} ms, ${out.length} bytes)`);
}
process.exit(ok ? 0 : 1);
