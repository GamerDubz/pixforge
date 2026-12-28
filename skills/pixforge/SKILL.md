---
name: pixforge
description: Make and check pixel art, sprite animations and 2D platformer levels from text, and write .aseprite, Tiled, LDtk, sprite atlas, GIF and PNG files without Aseprite. Use when asked to draw or fix sprites, tiles or animations, to build or test a platformer level, or to find out whether a level can be finished.
---

# pixforge

Works through the command line, or through the MCP tools `spec`, `eval`, `lint` and `verify_map` with the same behaviour.

1. Run `pixforge spec` once. It is short and has the whole language and the JSON output.
2. Write the sprites and the level as characters into one `.pix` file. Start small: one frame, 16x16, 4 to 8 colours. Let pipes do the repeated work:
   `mirror` for symmetry, `shade` for light, `outline` for the line around it, `autotile` for the 16 edges of a tile.
3. Run `pixforge eval --strict --json FILE`. Exit code 0: go on. Exit code 3: every finding has a `code`, the exact `frame`, `x` and `y`, and a `fix`.
   Correct those places and run it again. To change a few pixels, add `draw NAME FRAME at X,Y` and only the rows that change.
4. Look at it: `pixforge render FILE -o sheet.png`, with `--onion` for motion (red was there before, blue comes next) and `--path` for a level with the way through it.
   `--look` shows each sprite large, as a shape without colours, and at its real size on light and dark ground (MCP: `view` = `look`). `--grid` numbers the pixels, for when you need the place of one.
   One must see what it is from the shape alone, and it must not sink into the ground of the game. Correct that before any detail.
   Numbers cannot say whether a knight looks like a knight. Open the picture, and correct what looks wrong.
5. Write the files: `pixforge export --strict FILE -o hero.aseprite`, `-o level1.tmj`, `-o level1.ldtk`, `-o atlas.png`, or `-o art/` for everything.
   For Godot: `-o hero.tres` and `-o level1.tscn`. With an error nothing is written.
6. To show or test how a level is finished: `-o level1.inputs.json` has the keys to hold and the place after each tick, `-o level1.replay.gif` is a film of it.
   `verify-map FILE --replay level1.inputs.json` plays the keys again.
7. When the game has lights (torches, caves, day and night), add `--normals` to the export (MCP: `normals` = `yes`): each picture gets a normal map, and the Godot files use it.
   It follows the shapes, layers and ramps, not the painted light. Shade such sprites little, or the painted light and that of the game disagree.

- A picture by an image model that looks like pixel art: `pixforge export AI.png --snap auto -o hero.pix` reads its real pixels (MCP: `eval` with `snap`).
  Open the result next to the picture. If it looks squashed or too fine, give the height of the figure, such as `--snap 48`. Without a grid it says so: then draw it.
- When the project has sprites already: `pixforge lint NEW.pix --style OLD.pix` (MCP: `lint` with `style`) says where the new ones differ in outline, colours,
  side of the light and size. Its first `note` describes the style: run it once with the old file as both, before you draw. A boss may be larger, and a glow may have no outline: keep what is meant so.
- To draw after a picture, use the skill `pixel-reference`.
- Exit code 2: the text could not be read. The message has the line and what was expected. With MCP the call fails with the same message.
- `lint art.aseprite --palette pico8` and `verify-map level.tmj --player "1x2 jump 3 gap 4"` check files that people made. Read-only: do not export over them unless asked.
- `player` must be what the game really does: `jump` is the highest step in tiles, `gap` the widest hole, `double` a second jump in the air, `wall` jumps off walls. Look them up in the game's code, or ask.
- In a level, correct `impossible-gap` and `too-high` first: they name the jumps that are missing on the way to the goal. `soft-lock` is a place where the player can get in, but neither out nor to the goal.
- A level that must be possible without the double jump: check it with a `player` that has none, or read `needs` in the result.
- In GitHub Actions `--format github` puts the findings on the lines of the pull request.
- Do not make the player stronger or remove a goal to make a check pass. Ask the user when the level and the task contradict each other.
- A warning can be wrong about a style that is meant that way. Say so to the user instead of spoiling the picture.
