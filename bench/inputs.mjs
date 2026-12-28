// Makes the inputs of the benchmark. The same ones every time.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

export const root = fileURLToPath(new URL('..', import.meta.url));
export const dir = root + 'target/bench/';

function random(seed) {
  let s = seed;
  return n => { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return Math.floor((s / 2 ** 32) * n); };
}

/** A level that can be finished: ground with holes, steps, spikes, ledges and coins. */
function level(name, w, h, seed) {
  const r = random(seed), g = Array.from({ length: h }, () => Array(w).fill('.'));
  let y = h - 3;
  const top = Array(w).fill(-1);
  for (let x = 0; x < w;) {
    const run = 4 + r(6);
    for (let i = x; i < Math.min(w, x + run); i++) { top[i] = y; for (let j = y; j < h; j++) g[j][i] = '#'; }
    x += run;
    if (x < w - 12 && r(2)) { const gap = 1 + r(3); for (let i = x; i < x + gap; i++) g[h - 1][i] = '^'; x += gap; }
    y = Math.max(h >> 1, Math.min(h - 2, y + r(5) - 2));
  }
  // Ledges that can be reached from the ground, each with a coin.
  for (let x = 6; x < w - 8; x += 8 + r(6)) {
    const t = Math.min(...top.slice(x, x + 4).filter(t => t >= 0), h) - 3;
    if (top.slice(x, x + 4).some(t => t < 0) || t < 3) continue;
    for (let i = x; i < x + 4; i++) g[t][i] = '=';
    g[t - 1][x + 1] = 'o';
  }
  g[top[1] - 1][1] = '@';
  g[top[w - 2] - 1][w - 2] = 'G';
  return `map ${name} tile 16\nplayer 1x2 jump 3 gap 4\ntile # solid\ntile ^ hazard\ntile = oneway\ntile o item\n${g.map(l => '|' + l.join('')).join('\n')}\n`;
}

/** Sprites with an outline, two eyes and some frames that move. */
function sprites(count, size, frames) {
  let t = 'palette k=#1a1c2c w=#f4f4f4\nramp 12345 #38b764\n';
  for (let n = 0; n < count; n++) {
    const c = size / 2 - 0.5, rows = [];
    for (let y = 0; y < size; y++) {
      let l = '';
      for (let x = 0; x < size; x++) {
        const d = ((x - c) / (size * 0.36)) ** 2 + ((y - c) / (size * (0.28 + (n % 5) * 0.02))) ** 2;
        l += d < 1 ? '3' : '.';
      }
      rows.push('|' + l);
    }
    t += `\nsprite s${n} ${size}x${size} pivot ${size / 2},${size - 1}\n${rows.join('\n')}\n`;
    for (let f = 1; f < frames; f++) t += `frame 120\nshift 0,${f % 2 ? -1 : 1}\n`;
    t += `tag bob 1-${frames}\ns${n} | shade 3 light tl | outline k\n`;
  }
  return t;
}

export function inputs() {
  mkdirSync(dir, { recursive: true });
  const files = {
    'hero.pix': readFileSync(root + 'examples/hero.pix', 'utf8').replaceAll('\r\n', '\n'),
    'level-60.pix': level('level-60', 60, 17, 1),
    'level-200.pix': level('level-200', 200, 20, 2),
    'level-1000.pix': level('level-1000', 1000, 30, 3),
    'sprites-10.pix': sprites(10, 32, 8),
    'sprites-100.pix': sprites(100, 32, 8),
  };
  for (const [f, t] of Object.entries(files)) writeFileSync(dir + f, t);
  return files;
}
