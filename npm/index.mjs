// pixforge for Node. `source` is always pix-pipe text; `read` makes it from other files.
import { readFileSync } from 'node:fs';
import * as wasm from './lib/pixforge.js';

wasm.initSync({ module: readFileSync(new URL('./lib/pixforge_bg.wasm', import.meta.url)) });
export const spec = wasm.spec;
export const version = wasm.version;
/** What `pixforge eval --json` prints, as an object; with `what` = 'sprites' or 'maps' only that part. Throws when the text has a mistake. */
export const check = (source, what) => JSON.parse(wasm.check(source, what));
/** The same for the bytes of an .aseprite, .png, .tmj, .ldtk or .pix file. `player` is like '1x2 jump 3 gap 4'. */
export const checkFile = (name, data, what, player) => JSON.parse(wasm.check_file(name, data, what, player));
/** The same for a file, and in it where its sprites do not match those of a second file: outline, light, colours and size. */
export const checkStyle = (name, data, likeName, like, { what, player } = {}) => JSON.parse(wasm.check_file(name, data, what, player, likeName, like));
/** Plays inputs, the text of an .inputs.json, on a level: `replay` in the result says what came of them, and `ok` is false when they fail. */
export const replay = (name, data, inputs, { player, map } = {}) => JSON.parse(wasm.replay(name, data, inputs, player, map));
/** Any of these files as pix-pipe text. */
export const read = wasm.read;
/** The real pixels of a PNG that an AI made to look like pixel art, as pix-pipe text. `how` is 'auto' or how many pixels tall the figure is. */
export const snap = (name, data, how = 'auto', { colors } = {}) => wasm.snap(name, data, String(how), colors);
/** A PNG to look at. `view` is 'sheet', 'look', 'grid', 'onion' or 'map'. */
export const render = (source, view = 'sheet', { name, scale } = {}) => wasm.render(source, view, name, scale);
/** A PNG with a sprite next to the PNG that it is meant to look like. */
export const beside = (source, reference, { sprite, scale } = {}) => wasm.beside(source, reference, sprite, scale);
/** An animated GIF. */
export const gif = (source, { sprite, tag, scale } = {}) => wasm.gif(source, sprite, tag, scale);
/** What `pixforge export -o NAME` writes, as a list of { name, data }; with `normals` also the normal maps. */
export function exportFiles(source, name, { sprite, map, normals } = {}) {
  const f = wasm.export_files(source, name, sprite, map, normals);
  try {
    return Array.from({ length: f.length }, (_, i) => ({ name: f.name(i), data: f.data(i) }));
  } finally {
    f.free();
  }
}
