// The program and the WASM must say and draw the same for every fixture and example. First: bash build.sh
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { beside, check, check_file, export_files, gif, initSync, read, render, replay, snap, spec } from '../web/pixforge.js';

const root = fileURLToPath(new URL('..', import.meta.url));
const exe = root + 'target/release/pixforge' + (process.platform === 'win32' ? '.exe' : '');
initSync({ module: readFileSync(root + 'web/pixforge_bg.wasm') });
const dir = root + 'target/web-test/';
rmSync(dir, { recursive: true, force: true });
mkdirSync(dir, { recursive: true });

function native(...args) {
  const r = spawnSync(exe, args, { cwd: dir, maxBuffer: 1 << 28 });
  if (r.status !== 0) throw new Error(r.stderr.toString().trim());
  return r.stdout;
}
// The program puts the name of the file before a message.
const run = f => { try { return Buffer.from(f()); } catch (e) { return Buffer.from('error: ' + (e.message ?? e).replace(/^\S+\.(pix|png): /, '')); } };
let n = 0;
function same(what, a, b) {
  const [x, y] = [run(a), run(b)];
  assert.ok(x.equals(y), `${what}\n${x.subarray(0, 300)}\n${y.subarray(0, 300)}`);
  n++;
}

const list = d => readdirSync(root + d).filter(f => f.endsWith('.pix')).map(f => `${d}/${f}`);
for (const f of [...list('fixtures/sprites'), ...list('fixtures/maps'), ...list('examples')]) {
  const file = root + f, data = readFileSync(file), source = data.toString();
  const json = s => s + '\n';
  same(f, () => native('eval', '--json', file), () => json(check(source)));
  same(f, () => native('eval', '--json', file), () => json(check_file(file, data)));
  same(f, () => native('render', file, ...source.includes('\nmap ') && !source.includes('\nsprite ') ? ['--path'] : ['--onion']), () => render(source, source.includes('\nmap ') && !source.includes('\nsprite ') ? 'map' : 'onion'));
  same(f, () => { native('export', file, '-o', 'x.pix'); return readFileSync(dir + 'x.pix'); }, () => read(file, data));
}
const hero = root + 'examples/hero.pix', text = readFileSync(hero, 'utf8');
native('export', hero, '-o', 'all/');
const all = export_files(text, 'all/');
assert.equal(all.length, readdirSync(dir + 'all').length);
for (let i = 0; i < all.length; i++) same(all.name(i), () => readFileSync(dir + all.name(i)), () => all.data(i));
same('gif', () => { native('export', hero, '--sprite', 'hero', '--tag', 'walk', '--scale', '3', '-o', 'x.gif'); return readFileSync(dir + 'x.gif'); }, () => gif(text, 'hero', 'walk', 3));
// What only some want, so a folder does not have it.
for (const name of ['hero.tres', 'coin.tres', 'level1.tscn', 'level1.inputs.json', 'level1.replay.gif']) {
  native('export', hero, '-o', name);
  const l = export_files(text, name);
  for (let i = 0; i < l.length; i++) same(l.name(i), () => readFileSync(dir + l.name(i)), () => l.data(i));
}
for (const name of ['hero.tres', 'level1.tscn', 'atlas.png', 'level1.tmj']) {
  native('export', hero, '--normals', '-o', 'lit/' + name);
  const l = export_files(text, name, undefined, undefined, true);
  assert.ok(l.length > export_files(text, name).length, name);
  for (let i = 0; i < l.length; i++) same('lit ' + l.name(i), () => readFileSync(dir + 'lit/' + l.name(i)), () => l.data(i));
}
same('no normals', () => native('export', hero, '--normals', '-o', 'x.gif'), () => export_files(text, 'x.gif', undefined, undefined, true));
same('look', () => { native('render', hero, '--look', '-o', 'l.png'); return readFileSync(dir + 'l.png'); }, () => render(text, 'look'));
same('beside', () => { native('render', hero, '--sprite', 'hero', '--beside', 'all/atlas.png', '-o', 'x.png'); return readFileSync(dir + 'x.png'); }, () => beside(text, readFileSync(dir + 'all/atlas.png'), 'hero'));
const keys = readFileSync(dir + 'level1.inputs.json', 'utf8');
same('replay', () => native('verify-map', '--json', '--replay', 'level1.inputs.json', hero), () => replay('hero.pix', Buffer.from(text), keys) + '\n');
assert.match(JSON.parse(replay('hero.pix', Buffer.from(text), keys)).replay, /reach the goal/);
assert.equal(JSON.parse(replay('hero.pix', Buffer.from(text), keys, '1x1 jump 1 gap 1')).ok, false);
// Files of other programs come in as bytes.
for (const f of ['hero.aseprite', 'level1.tmj', 'level1.ldtk', 'atlas.png']) {
  const p = dir + 'all/' + f;
  same(f, () => native('eval', '--json', p), () => check_file(f, readFileSync(p)) + '\n');
}
const knight = root + 'fixtures/pictures/knight.png';
for (const [how, colors] of [['auto'], ['auto', 6], ['30'], ['99999']]) {
  same('snap ' + how, () => { native('export', knight, '--snap', how, ...colors ? ['--colors', `${colors}`] : [], '-o', 'x.pix'); return readFileSync(dir + 'x.pix'); }, () => snap('knight.png', readFileSync(knight), how, colors));
}
for (const [a, b] of [['slime', 'hero'], ['hero', 'slime'], ['hero', 'hero'], ['broken', 'hero']]) {
  const [x, y] = [a, b].map(f => root + `examples/${f}.pix`);
  same(`style ${a} ${b}`, () => native('lint', '--json', x, '--style', y), () => check_file('a.pix', readFileSync(x), 'sprites', undefined, 'b.pix', readFileSync(y)) + '\n');
}
same('spec', () => native('spec'), spec);
for (const f of readdirSync(root + 'examples')) assert.equal(readFileSync(root + 'web/examples/' + f, 'utf8'), readFileSync(root + 'examples/' + f, 'utf8'), f);
rmSync(dir, { recursive: true, force: true });
console.log(`WASM: ${n} answers are the same as the program's`);
