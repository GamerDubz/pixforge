// Talks to `pixforge mcp` with the official clients, in the current protocol and in the one before it.
// First: bash build.sh && npm ci --prefix tests
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { Client as OldClient } from '@modelcontextprotocol/sdk/client/index.js';
import { StdioClientTransport as OldStdio } from '@modelcontextprotocol/sdk/client/stdio.js';
import { Client } from '@modelcontextprotocol/client';
import { StdioClientTransport } from '@modelcontextprotocol/client/stdio';

const root = fileURLToPath(new URL('..', import.meta.url));
const command = root + 'target/release/pixforge' + (process.platform === 'win32' ? '.exe' : '');
const how = { command, args: ['mcp'], cwd: root };
const me = { name: 'test', version: '1' };

const now = new Client(me, { versionNegotiation: { mode: 'auto' } });
await now.connect(new StdioClientTransport(how));
assert.equal(now.getProtocolEra(), 'modern');
const before = new OldClient(me);
await before.connect(new OldStdio(how));

const dir = root + 'target/mcp/';
for (const c of [now, before]) {
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
  const { tools } = await c.listTools();
  assert.deepEqual(tools.map(t => t.name), ['spec', 'eval', 'lint', 'verify_map']);
  // About four characters to a token: this keeps the tools well under 1,000 tokens.
  assert.ok(JSON.stringify(tools).length < 3300, `the tool list has grown to ${JSON.stringify(tools).length}`);
  const call = async (name, args = {}) => {
    const r = await c.callTool({ name, arguments: args });
    return { bad: r.isError === true, all: r.content, text: r.content[0].text };
  };
  const json = async (name, args) => JSON.parse((await call(name, args)).text);
  assert.match((await call('spec')).text, /^pix-pipe:/);

  // By path and by text.
  const text = readFileSync(root + 'examples/hero.pix', 'utf8');
  for (const source of ['examples/hero.pix', text]) {
    const r = await json('eval', { source });
    assert.deepEqual([r.ok, r.sprites.length, r.maps[0].solved, r.written], [true, 6, true, undefined]);
  }

  // Pictures and files.
  const r = await call('eval', { source: text, out: 'target/mcp/hero.aseprite, target/mcp/level1.tmj, target/mcp/hero.onion.png', view: 'map' });
  assert.deepEqual(JSON.parse(r.text).written.map(f => f.split('/').pop()), ['hero.aseprite', 'level1.tmj', 'level1-tiles.png', 'hero.onion.png']);
  assert.equal(r.all[1].mimeType, 'image/png');
  assert.equal(Buffer.from(r.all[1].data, 'base64').subarray(1, 4).toString(), 'PNG');
  assert.equal(readdirSync(dir).length, 4);
  assert.equal((await json('lint', { source: 'target/mcp/hero.aseprite' })).ok, true);
  assert.equal((await json('verify_map', { source: 'target/mcp/level1.tmj' })).maps[0].solved, true);
  assert.equal((await json('verify_map', { source: 'target/mcp/level1.tmj', player: '1x1 jump 1 gap 1' })).maps[0].solved, false);
  await call('eval', { source: text, out: 'target/mcp/ref.sheet.png' });
  assert.equal((await call('eval', { source: text, view: 'target/mcp/ref.sheet.png', sprite: 'coin' })).all[1].mimeType, 'image/png');
  assert.equal((await call('eval', { source: text, view: 'look' })).all[1].mimeType, 'image/png');
  rmSync(dir + 'ref.sheet.png');
  const lit = await json('eval', { source: text, out: 'target/mcp/lit.png', normals: 'yes' });
  assert.deepEqual(lit.written.map(f => f.split('/').pop()), ['lit.png', 'lit.json', 'lit-normals.png']);
  assert.ok((await call('eval', { source: text, normals: 'maybe' })).bad);
  for (const f of ['lit.png', 'lit.json', 'lit-normals.png']) rmSync(dir + f);
  await call('eval', { source: text, out: 'target/mcp/level1.inputs.json' });
  const keys = readFileSync(dir + 'level1.inputs.json', 'utf8');
  for (const replay of ['target/mcp/level1.inputs.json', keys]) assert.match((await json('verify_map', { source: text, replay })).replay, /reach the goal/);
  assert.equal((await json('verify_map', { source: text, replay: keys, player: '1x1 jump 1 gap 1' })).ok, false);
  assert.ok((await json('lint', { source: 'target/mcp/hero.aseprite', palette: 'gameboy' })).findings.some(f => f.code === 'off-palette'));

  for (const style of ['examples/slime.pix', readFileSync(root + 'examples/slime.pix', 'utf8')]) {
    const r = await json('lint', { source: text, style });
    assert.ok(r.findings.some(f => f.code === 'style-outline' && f.sprite === 'flag'));
    assert.match(r.notes[0], /^the style, from 1 sprite: an outline in one colour/);
  }

  // With an error nothing is written and what was there stays: not even when only the last file cannot be made.
  writeFileSync(dir + 'keep.pix', 'old');
  const broken = readFileSync(root + 'examples/broken.pix', 'utf8');
  assert.match((await json('eval', { source: broken, out: 'target/mcp/keep.pix' })).written, /^nothing/);
  assert.ok((await call('eval', { source: text, out: 'target/mcp/keep.pix,target/mcp/x.bmp' })).bad);
  assert.equal(readFileSync(dir + 'keep.pix', 'utf8'), 'old');
  assert.ok(!existsSync(dir + 'x.bmp'));

  // A picture that only looks like pixel art.
  const knight = await json('eval', { source: 'fixtures/pictures/knight.png', snap: 'auto', out: 'target/mcp/knight.pix' });
  assert.deepEqual([knight.sprites[0].w, knight.sprites[0].h], [12, 17]);
  rmSync(dir + 'knight.pix');

  // A correction on top of a file.
  writeFileSync(dir + 'dot.pix', 'palette k=#000000\nsprite dot 4x4\n|k...\n|....\n|....\n|...k\n');
  const add = 'draw dot 1 at 0,0\n|kk\n|kk\ndraw dot 1 at 3,3\n|.\n';
  assert.equal((await json('eval', { source: 'target/mcp/dot.pix', add, out: 'target/mcp/dot.pix' })).ok, true);
  assert.match(readFileSync(dir + 'dot.pix', 'utf8'), /\|kk\.\.\n\|kk\.\.\n\|\.{4}\n\|\.{4}\n/);

  // Mistakes come back as text that says what to correct.
  for (const [args, says] of [[{ source: 'gone.pix' }, /no file/], [{}, /source/], [{ source: 'sprite a 2x2\n|zz' }, /line 2/], [{ source: text, view: 'x' }, /view/]]) {
    const r = await call('eval', args);
    assert.ok(r.bad);
    assert.match(r.text, says);
  }
  await assert.rejects(call('nothing'));
  await c.close();
}
rmSync(dir, { recursive: true, force: true });
console.log('MCP: both protocols work');
