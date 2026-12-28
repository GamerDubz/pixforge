#!/usr/bin/env node
// `npx` version: the same work as the native program, with JSON results.
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';
import { parseArgs } from 'node:util';
import { beside, check, checkFile, checkStyle, exportFiles, gif, read, render, replay, snap, spec, version } from './index.mjs';

const HELP = `pixforge ${version()} (Node)

  pixforge eval FILE                 check everything: sprites and levels; prints JSON
  pixforge lint FILE                 craft mistakes in sprites; --style FILE: do they look like the sprites in there?
  pixforge verify-map FILE           can the levels be finished? (--player "1x2 jump 3 gap 4", --replay FILE.inputs.json)
  pixforge export FILE -o OUT        .aseprite .png (atlas and JSON) .gif .tmj .ldtk .pix, or a folder/ for everything
                                     .tres .tscn (Godot), .inputs.json .replay.gif (keys that finish a level); --normals: also normal maps for lights
  pixforge render FILE -o OUT.png    a picture of all frames; --look to judge a sprite, --grid to count pixels, --onion for motion, --path for a level, --beside REFERENCE.png
  pixforge spec                      the pix-pipe language and the JSON output

--snap auto reads the real pixels of a .png that an AI made to look like pixel art; --snap 48 when the figure is 48 pixels tall; --colors N.
--sprite, --map and --tag choose one, --scale is the size of a pixel. --strict exits with code 3 when something is wrong.
The native program also has --palette, text output, an MCP server and the web page.`;

function main() {
  const { values: o, positionals: [cmd, file, more] } = parseArgs({
    allowPositionals: true,
    options: {
      strict: { type: 'boolean' }, json: { type: 'boolean' }, onion: { type: 'boolean' }, look: { type: 'boolean' }, grid: { type: 'boolean' }, path: { type: 'boolean' }, normals: { type: 'boolean' },
      sprite: { type: 'string' }, map: { type: 'string' }, tag: { type: 'string' }, scale: { type: 'string' }, player: { type: 'string' }, replay: { type: 'string' }, beside: { type: 'string' }, snap: { type: 'string' }, style: { type: 'string' }, colors: { type: 'string' },
      help: { type: 'boolean', short: 'h' }, version: { type: 'boolean', short: 'V' }, out: { type: 'string', short: 'o' },
    },
  });
  if (o.version) return console.log(`pixforge ${version()}`);
  if (o.help || !cmd) { console.log(HELP); process.exitCode = o.help ? 0 : 2; return; }
  if (cmd === 'spec') return process.stdout.write(spec());
  const part = { eval: undefined, lint: 'sprites', 'verify-map': 'maps' };
  if (!(cmd in part) && cmd !== 'export' && cmd !== 'render') throw new Error(`unknown command ${cmd}; see pixforge --help`);
  if (o.normals && cmd !== 'export') throw new Error('--normals goes with export');
  if (!file) throw new Error('which file?');
  if (more) throw new Error('give one file');
  const data = readFileSync(file === '-' ? 0 : file);
  if (o.colors !== undefined && !(o.snap && /^\d+$/.test(o.colors))) throw new Error(o.snap ? '--colors is a number from 2 to 255' : '--colors goes with --snap');
  const real = o.snap === undefined ? undefined : snap(file, data, o.snap, { colors: o.colors && +o.colors });
  if (o.style !== undefined && cmd !== 'eval' && cmd !== 'lint') throw new Error('--style goes with eval and lint');
  const report = () => o.style !== undefined
    ? checkStyle(real === undefined ? file : 'x.pix', real === undefined ? data : Buffer.from(real), o.style, readFileSync(o.style), { what: part[cmd], player: o.player })
    : real === undefined ? checkFile(file, data, part[cmd], o.player) : check(real, part[cmd]);
  if (cmd in part) {
    const r = o.replay && cmd === 'verify-map' ? replay(file, data, readFileSync(o.replay, 'utf8'), { player: o.player, map: o.map }) : report();
    process.stdout.write(JSON.stringify(r) + '\n');
    if (o.strict && !r.ok) process.exitCode = 3;
    return;
  }
  const scale = o.scale === undefined ? undefined : +o.scale;
  if (scale !== undefined && !(Number.isInteger(scale) && scale >= 1 && scale <= 32)) throw new Error('--scale is a number from 1 to 32');
  if (!o.out) throw new Error('where to? -o OUT');
  if (o.strict) {
    const r = report();
    if (!r.ok) { console.error(JSON.stringify(r)); process.exitCode = 3; if (cmd === 'export') return; }
  }
  const source = real ?? read(file, data);
  for (const l of source.match(/^# note: .*/gm) ?? []) console.error(l.slice(2));
  let files;
  if (cmd === 'render') {
    if (!/\.png$/i.test(o.out)) throw new Error('the name must end in .png');
    const view = o.look ? 'look' : o.grid ? 'grid' : o.onion ? 'onion' : o.path ? 'map' : 'sheet';
    files = [{ name: o.out, data: o.beside ? beside(source, readFileSync(o.beside), { sprite: o.sprite, scale }) : render(source, view, { name: view === 'map' ? o.map : o.sprite, scale }) }];
  } else if (/\.gif$/i.test(o.out) && !/\.replay\.gif$/i.test(o.out) && !o.map && !o.normals) {
    files = [{ name: o.out, data: gif(source, { sprite: o.sprite, tag: o.tag, scale }) }];
  } else {
    const folder = !/[\\/]$/.test(o.out) && existsSync(o.out) && statSync(o.out).isDirectory();
    files = exportFiles(source, folder ? o.out + '/' : o.out, { sprite: o.sprite, map: o.map, normals: o.normals });
  }
  for (const f of files) {
    mkdirSync(dirname(f.name), { recursive: true });
    writeFileSync(f.name, f.data);
    console.log(`wrote ${f.name}`);
  }
}
try {
  main();
} catch (e) {
  console.error(e.message ?? String(e));
  process.exitCode = 2;
}
