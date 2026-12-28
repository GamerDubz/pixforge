// Times the release program and the WASM on fixed inputs, and checks that no result has changed.
// node bench/bench.mjs [--runs N] [--save]
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { cpus, release, type } from 'node:os';
import { gzipSync } from 'node:zlib';
import { check, export_files, initSync, render } from '../web/pixforge.js';
import { dir, inputs, root } from './inputs.mjs';

const args = process.argv.slice(2);
const runs = args.includes('--runs') ? +args[args.indexOf('--runs') + 1] : 9;
const exe = root + 'target/release/pixforge' + (process.platform === 'win32' ? '.exe' : '');
const wasm = readFileSync(root + 'web/pixforge_bg.wasm');
initSync({ module: wasm });
const files = inputs();
const evaluate = f => [['eval', '--json', f], () => check(files[f])];
const list = f => Array.from({ length: f.length }, (_, i) => [f.name(i), Buffer.from(f.data(i))]);

const cases = [
  ['Start up, and print the language', ['spec']],
  ['Check the example: 6 sprites, 1 level', ...evaluate('hero.pix')],
  ['Check a level of 60 x 17 tiles', ...evaluate('level-60.pix')],
  ['Check a level of 200 x 20 tiles', ...evaluate('level-200.pix')],
  ['Check a level of 1,000 x 30 tiles', ...evaluate('level-1000.pix')],
  ['Check 10 sprites, 32 x 32, 8 frames each', ...evaluate('sprites-10.pix')],
  ['Check 100 sprites, 32 x 32, 8 frames each', ...evaluate('sprites-100.pix')],
  ['Export the example to every format', ['export', 'hero.pix', '-o', 'out/'], () => list(export_files(files['hero.pix'], 'out/')), 'out/'],
  ['Onion skin of 10 sprites', ['render', 'sprites-10.pix', '--onion', '-o', 'x.png'], () => [['x.png', Buffer.from(render(files['sprites-10.pix'], 'onion'))]], 'x.png'],
];

// For bench/guard.py.
if (args.includes('--list')) {
  console.log(JSON.stringify({ cwd: dir, cases: cases.map(([name, args]) => ({ name, args, exit: 0 })) }));
  process.exit(0);
}

const middle = l => l.toSorted((a, b) => a - b)[l.length >> 1];
const timed = f => { const t = performance.now(); const out = f(); return [performance.now() - t, out]; };
const written = out => out.endsWith('/') ? readdirSync(dir + out).map(f => [out + f, readFileSync(dir + out + f)]) : [[out, readFileSync(dir + out)]];
const digest = out => {
  const h = createHash('sha256');
  if (typeof out === 'string') h.update(out.replaceAll('\r\n', '\n').trim());
  else for (const [n, d] of out.toSorted(([a], [b]) => (a < b ? -1 : 1))) h.update(n).update(d);
  return h.digest('hex');
};
const record = root + 'bench/results.json';
const known = existsSync(record) ? JSON.parse(readFileSync(record, 'utf8')) : { cases: {} };
const done = {};
let changed = 0;
for (const [name, a, page, out] of cases) {
  const program = [], browser = [];
  let hash;
  const same = o => {
    const h = digest(o);
    if ((hash ??= h) !== h) throw new Error(`${name}: two runs gave different results`);
  };
  // The first run of each is not counted.
  for (let i = 0; i <= runs; i++) {
    if (out) rmSync(dir + out, { recursive: true, force: true });
    const [ms, r] = timed(() => spawnSync(exe, a, { cwd: dir, encoding: 'utf8', maxBuffer: 1 << 28 }));
    if (r.status !== 0) throw new Error(`${name}: ${r.stderr}`);
    same(out ? written(out) : r.stdout);
    if (i) program.push(ms);
    if (page) {
      const [ms, o] = timed(page);
      same(o);
      if (i) browser.push(ms);
    }
  }
  const old = known.cases[name]?.sha256;
  if (old && old !== hash) { changed++; console.log(`CHANGED: ${name}`); }
  done[name] = { sha256: hash, program_ms: program.map(x => +x.toFixed(2)), wasm_ms: browser.map(x => +x.toFixed(2)) };
  console.log(`| ${name} | ${middle(program).toFixed(1)} ms | ${browser.length ? middle(browser).toFixed(1) + ' ms' : ''} |`);
}
// The way through a level alone, inside one process.
const levels = ['hero', 'level-60', 'level-200', 'level-1000'].map(f => `${dir}${f}.pix`);
const solver = Object.fromEntries(execFileSync('cargo', ['run', '-q', '--release', '-p', 'pixforge-play', '--example', 'speed', '--', ...levels], { cwd: root, encoding: 'utf8' })
  .trim().split(/\r?\n/).map(l => l.split(' ')).map(([n, ms]) => [n, +ms]));
console.log('The level checker alone, ms:', solver);
const sizes = { program: statSync(exe).size, wasm: wasm.length, wasm_gzip: gzipSync(wasm, { level: 9 }).length };
console.log(sizes);
if (args.includes('--save')) writeFileSync(record, JSON.stringify({ system: `${type()} ${release()}`, cpu: cpus()[0].model.trim(), node: process.version, sizes, level_checker_ms: solver, cases: done }, null, 1) + '\n');
if (changed && !args.includes('--save')) process.exit(1);
