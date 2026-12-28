# pixforge

Pixel art and platformer levels from text. It finds craft mistakes, proves that a level can be finished, and writes real `.aseprite`, Tiled and LDtk
files. One small program: no Aseprite, no window, no GPU.

![A level drawn from text, with the way through it that pixforge found](docs/level.png)

```
$ pixforge eval cave.pix
ERROR cave (9, 5): the hole from (4, 5) to (9, 5) is 4 wide, and the player clears 3 [impossible-gap]
      fix: bring the platforms closer, or add one between them
warn  ghost frame 1 (13, 0): a single pixel with nothing next to it [orphan-pixel]
      fix: erase it, or join it to the shape
```

It is made for AI agents, which can write characters but cannot use a mouse, for CI, and for people who like to keep their art in Git.

## Install

Download the program for Windows or Linux from the [releases](https://github.com/GamerDubz/pixforge/releases), unpack it and run it.
Or install it, also on a Mac, from [crates.io](https://crates.io/crates/pixforge-cli) with Rust 1.90 or newer:

```
cargo install pixforge-cli
```

Or run the WASM version with Node 20 or newer, without installing anything:

```
npx -p https://github.com/GamerDubz/pixforge/releases/latest/download/pixforge-npm.tgz pixforge eval hero.pix
```

`pixforge serve` opens the web page on your computer: text on the left, pictures and findings on the right.

### As a plugin for Claude Code or Codex

The plugin has the MCP server and the skills that tell an agent how to work with it. It needs the program: `pixforge` must be on the PATH, as `cargo install pixforge-cli` puts it.

```
claude plugin marketplace add GamerDubz/pixforge
claude plugin install pixforge@pixforge
```

```
codex plugin marketplace add GamerDubz/pixforge
codex plugin add pixforge@pixforge
```

## Try it

Half a slime in one flat colour. The pipes mirror it, spread five greens over it and draw the line around it:

```
palette k=#1a1c2c
ramp 12345 #38b764

sprite slime 20x16 pivot 9,15
|....................
|....................
|....................
|....................
|........33..........
|......3333..........
|.....33333..........
|....333333..........
|...3333333..........
|...3333333..........
|..33333333..........
|..33333333..........
|..33333333..........
|..33333333..........
|...3333333..........
|....................
slime | mirror x | shade 3 light tl | outline k
```

![Three frames of the slime](docs/slime.png)

[examples/slime.pix](examples/slime.pix) has its eyes and the other frames. A level is the same kind of text:

```
map level1 tile 16
player 1x1 jump 3 gap 4
tile @ spawn hero
tile # solid dirt auto
|.....*................G.
|....###..............###
|@...###.........#....###
|#######^^^^^############
```

The whole language is one page: `pixforge spec`. Any `.aseprite`, `.png`, `.tmj` or `.ldtk` file turns into this text with `pixforge export FILE -o FILE.pix`.

## What it finds

| In sprites | Meaning |
|---|---|
| double-pixel | a corner that makes a thin line look thick |
| jaggy | a step in a line that breaks its curve |
| orphan-pixel | a single pixel with nothing next to it |
| off-palette, stray-alpha | colours that are not allowed, and pixels that are half transparent |
| clipped, cut-off | the picture falls off its canvas, or is cut straight at the edge |
| pivot-drift | the feet slide, although the sprite stands |
| loop-jump, loop-stutter | the last frame does not lead to the first, or is the same |
| flicker | much of the inside changes in one frame and goes right back, while the outline stays |
| same-color | two places of the palette hold one colour (only a note) |

| In levels | Meaning |
|---|---|
| goal-unreachable | the player cannot get to the goal |
| impossible-gap, too-high | the jumps that are missing on the way, with their size |
| soft-lock | the player can get in, but not out and not to the goal |
| dead-end, item-unreachable, unreachable-platform | a place with no way back, and things nobody gets to |
| no-spawn, no-goal | the level is not complete |

Every finding has the layer, the frame, x and y, and what to do. For motion there is an onion skin: red was there in the frame before, blue comes in the next.

![Onion skin of the knight](docs/onion.png)

![The knight walks](docs/walk.gif)

`--look` shows a sprite the way one has to judge it: large, as a shape without colours, and at its real size and twice that on light, middle and dark
ground. If the shape says nothing, or the sprite sinks into one of the grounds, more details do not help.

![The sprites of the example, large, as shapes and at their real size](docs/look.png)

`--grid` numbers the pixels of a sprite, so that x and y of a finding are easy to see.

**How the player moves:** on whole tiles, with `jump` as the highest step and `gap` as the widest hole. In the air it can steer, turn and stop rising at any
time. It walks, falls, climbs ladders and stands on one-way platforms. When the game has them, add `double` for a second jump in the air and `wall` for jumping
off walls (`player 1x2 jump 3 gap 4 double wall`); the result then says which of them the goal cannot be reached without. If your game has moving platforms or slopes,
a level can be possible although pixforge says it is not.

**The way as keys:** `-o level1.inputs.json` writes what to press and where the player is after each tick, so an agent or a test can play the level.
`-o level1.replay.gif` shows it, and `verify-map --replay level1.inputs.json` plays the keys again and names the step that goes wrong, for example after a
change to the level.

![The knight finishes the level](docs/replay.gif)

## One style for all sprites

`--style` compares sprites with finished ones that they have to match, and says what the style is. A file that is its own style shows the odd one out:

```
$ pixforge lint hero.pix --style hero.pix
warn  flag frame 1 (4, 0): this has no outline; the style has an outline in one colour (#1a1c2c) [style-outline]
      fix: add it with the pipe `outline`
note: the style, from 3 sprites: an outline in one colour (#1a1c2c), light from the left, up to 7 colours in a sprite, figures 9 to 17 pixels tall
```

| Compared | It speaks up when |
|---|---|
| style-outline | the outline is missing, is there although the style has none, or has another colour |
| style-color | a colour is not in the style; it names the nearest that is |
| style-light | the light comes from the other side, left or right |
| style-count | there are many more colours than in any sprite of the style |
| style-size | the figure is much smaller or larger (only a note) |

What two of three sprites share is their outline; what differs between them is not compared.
It looks at the first frame, and at all frames for colours. It does not know light from above or below, nor whether two faces are drawn alike: look at them for that.

## Pictures by image models

An image model paints pictures that only look like pixel art: the blocks are uneven and have thousands of colours. `--snap auto` finds the blocks, takes one
colour for each, removes a plain background with its fringe, and merges the colours to 32 at most, or `--colors N`:

```
pixforge export knight.png --snap auto -o knight.pix
```

It says which size it read. Look at the result, as a size can be off by a few pixels: `--snap 48` reads it again with a figure 48 pixels tall. When it cannot
see a grid, as in a painting, it says so and makes nothing. The whole picture becomes one sprite with one frame; it does not cut a sheet into frames.
The web page does this by itself for a picture with too many colours, if it sees a grid.

## Lights in the game

`--normals` writes a normal map next to each picture, which tells the engine where every pixel faces. A torch then lights the side of the knight that is
turned to it:

```
pixforge export hero.pix --normals -o hero.tres
```

The Godot files use the map at once: add a `PointLight2D` to the scene. For `.png`, `.tmj` and `.ldtk` it is a file that ends in `-normals.png`, in the same
layout as the picture; set it in your engine as the normal map, with green up as in Godot and Unity.

The forms come from the shapes: the figure is round, and so is each layer and each area in the colours of one ramp. It is a guess and not a 3D model. An
`.aseprite` or `.png` file has no ramps, so there only the figure and its layers are round.

Light that is painted into a sprite stays there. When the game lights it from the other side the two disagree, so shade such sprites little: a ramp of two or three
colours, or no `shade` at all.

## Files

| Format | Writes | Reads |
|---|---|---|
| `.aseprite` | layers, frames, tags, pivot as a slice, palette; levels with a tilemap layer | visible layers, frames, tags, pivots and tilemaps in RGBA, grayscale and indexed files |
| Tiled `.tmj` | tile layer, tileset picture with a terrain set for each `auto` tile, spawn, goal and items as objects | orthogonal maps with CSV or uncompressed layers, tilesets in the map or as `.tsj` |
| `.ldtk` | a project of LDtk 1.5.3 with tiles, IntGrid and entities | levels in one project file |
| Godot `.tres` | `SpriteFrames` with the timing and loops of all tags, pivot and drawn box as metadata | |
| Godot `.tscn` | a scene for Godot 4.3 or newer: tiles with collision shapes and terrains, one-way platforms, hazards and ladders on layers of their own, spawn, goal and items | |
| `.png` | an atlas with JSON in Aseprite's own layout, or a sheet to look at | one sprite with one frame |
| `.gif` | one animation, in its own timing | |

In Tiled and Godot the ground can be painted on: all 16 edge tiles of an `auto` tile are in the tileset, and the editor picks the right one.

pixforge draws with at most 1024x1024 pixels in a sprite and 256 colours. Reading an `.aseprite` file and writing it again keeps what the table names. Hidden
layers, groups, opacity, blend modes and other slices are not kept: a `note:` names each of them, so keep the original.

## Use

```
pixforge eval FILE                       check sprites and levels
pixforge lint FILE --palette pico8       only sprites, and only these colours; or a .gpl, .hex or .pal file
pixforge lint FILE --style hero.pix      do they look like the sprites in there?
pixforge verify-map FILE --player "1x2 jump 3 gap 4"
pixforge export FILE -o hero.aseprite    or .png .gif .tmj .ldtk .tres .tscn .pix, or art/ for everything but Godot's
pixforge export FILE --normals -o hero.tres        also normal maps, for lights in the game
pixforge render FILE -o sheet.png        a picture of all frames; --look to judge a sprite, --grid to count pixels, --onion for motion, --path for a level
pixforge render FILE --beside REFERENCE.png -o compare.png
pixforge serve                           the web page, on this computer
pixforge export AI.png --snap auto -o hero.pix     the real pixels of an AI's picture
pixforge spec                            the language and the JSON output
```

**In CI:** `--strict` exits with code 3 when something is wrong, `--json` prints one JSON object. `export --strict` then writes nothing.
`--format github` shows the findings as notes on the lines of a pull request in GitHub Actions, and `--format sarif` writes them for code scanning.

**For AI agents:** `claude mcp add pixforge -- /path/to/pixforge mcp`. Tools: `spec`, `eval`, `lint` and `verify_map`; together they take 706 tokens of
context, and the language 696 (counted with `o200k_base`). `eval` writes all its files or, when there is an error, none.
[skills/pixforge/SKILL.md](skills/pixforge/SKILL.md) tells an agent how to work with it, and
[skills/pixel-reference/SKILL.md](skills/pixel-reference/SKILL.md) how to draw a sprite after a picture, round by round.

**On a website:** put the folder `web` on any static host. Files stay in the browser.

**In JavaScript:** `import { check, render, gif, exportFiles } from 'pixforge'` with the npm package from the releases.

## Build

`bash build.sh` with Rust, the `wasm32-unknown-unknown` target and `wasm-bindgen-cli` 0.2.130. `cargo test` runs the tests, `node tests/web.mjs` compares the
program with the WASM. The parts are `pf-core` (the model), `pf-dsl`, `pf-lint`, `pf-play` (levels), `pf-io` (files and pictures), `pf-api`, `pf-cli` and `pf-wasm`.
`.aseprite` files go through [aseprite-io](https://crates.io/crates/aseprite-io).

## How well it works

- 34 sprites and 27 levels in `fixtures/`, good ones and broken ones, were worked out by hand. All of them get the expected findings at the expected places, and no others.
- A second, slow and simple solver plays random levels. In 20,000 rounds it and the fast one never disagreed about what can be reached or where the player is stuck,
  and the keys for every level that can be finished lead to the goal by the rules of both.
  (`ROUNDS=20000 cargo test --release -p pixforge-play`)
- 19 files from Aseprite's own tests are read the same as by another reader, [asefile](https://crates.io/crates/asefile), and 300 random sprites come back unchanged from
  `.aseprite` and from text.
- The written files are read by other programs: maps by pytiled-parser, `.ldtk` against the official JSON schema, pictures by Pillow (`tests/formats.py`).
- The program, the WASM and the npm package give the same answers and the same files on all fixtures and examples.

CI loads the Godot files in Godot 4.3 and 4.8 and asks its physics where the ground is (`tests/godot.sh`).
The other files have not been opened by hand in Aseprite, Tiled, LDtk or Unity yet. If one of them complains, please [send the file](CONTRIBUTING.md).

## Benchmarks

Medians on Windows 11 with a Ryzen 5 2600. "Program" is a whole run of the command line, with starting up and reading the file. "WASM" is
the browser version, already loaded, in Node 24.

| | Program | WASM |
|---|---:|---:|
| Start up, and print the language | 13.4 ms |  |
| Check the example: 6 sprites, 1 level | 16.1 ms | 2.3 ms |
| Check a level of 60 x 17 tiles | 14.7 ms | 0.6 ms |
| Check a level of 200 x 20 tiles | 16.5 ms | 1.9 ms |
| Check a level of 1,000 x 30 tiles | 24.8 ms | 8.7 ms |
| Check 10 sprites, 32 x 32, 8 frames each | 25.7 ms | 13.1 ms |
| Check 100 sprites, 32 x 32, 8 frames each | 128.4 ms | 124.8 ms |
| Export the example to every format | 47.0 ms | 8.1 ms |
| Onion skin of 10 sprites | 202.9 ms | 240.9 ms |
| Size on disk (Windows) | 1.52 MiB | 0.93 MiB, 359 KiB compressed |

The level checker alone, without starting up or reading text:

| Level | Time |
|---|---:|
| The example, 24 x 10 tiles | 0.26 ms |
| 60 x 17 tiles | 0.54 ms |
| 200 x 20 tiles | 1.67 ms |
| 1,000 x 30 tiles | 9.05 ms |

Run `node bench/bench.mjs` after building. It also checks that no result has changed; every sample is in `bench/results.json`. The levels and sprites are made by
`bench/inputs.mjs`.

## License

MIT. Reading the pictures of image models follows [Agent Sprite Forge](https://github.com/0x0funky/agent-sprite-forge) (MIT, see [LICENSE-THIRD-PARTY](LICENSE-THIRD-PARTY)). The check for flicker follows [platelet](https://github.com/corasan/platelet) (MIT, same file). The files in `crates/pf-io/tests/aseprite` come from the tests of Aseprite, under their own [MIT license](crates/pf-io/tests/aseprite/LICENSE). To help, see
[CONTRIBUTING.md](CONTRIBUTING.md).
