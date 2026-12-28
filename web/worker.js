// Does the work away from the page, so that typing never waits.
import init, { check, render, gif, export_files, read, snap, version } from './pixforge.js';

const ready = init().then(() => version());
const png = b => new Blob([b], { type: 'image/png' });

const jobs = {
  // Everything that the page shows of a project.
  show({ source, onion }) {
    const t = performance.now();
    const report = JSON.parse(check(source));
    const ms = performance.now() - t;
    const sprites = report.sprites ?? [], maps = report.maps ?? [];
    const moving = sprites.filter(s => s.frames > 1);
    const used = moving.flatMap(s => (s.tags.length ? s.tags : [undefined]).filter(() => s.tags.length || s.frames < 16)
      .map(tag => ({ name: tag ? `${s.name} ${tag}` : s.name, w: s.w, h: s.h, image: new Blob([gif(source, s.name, tag, scale(s))], { type: 'image/gif' }) })));
    return {
      report, ms,
      motion: used,
      levels: maps.map(m => ({ name: m.map, image: png(render(source, 'map', m.map)) })),
      sheet: !sprites.length ? null : onion && moving.length ? png(render(source, 'onion')) : png(render(source, 'sheet')),
    };
  },
  read({ name, data }) {
    const b = new Uint8Array(data), text = read(name, b);
    // A picture by an image model: its real pixels, if they can be found.
    if (/^# note: too many colours/m.test(text)) try { return snap(name, b, 'auto'); } catch { /* then as it is */ }
    return text;
  },
  save({ source, name, sprite, map }) {
    const f = export_files(source, name, sprite, map);
    return Array.from({ length: f.length }, (_, i) => ({ name: f.name(i), data: f.data(i) }));
  },
};
const scale = s => Math.max(1, Math.min(8, Math.floor(112 / Math.max(s.w, s.h))));

onmessage = async ({ data: { id, job, ...rest } }) => {
  try {
    await ready;
    postMessage({ id, result: jobs[job](rest) });
  } catch (e) {
    postMessage({ id, error: String(e.message ?? e) });
  }
};
