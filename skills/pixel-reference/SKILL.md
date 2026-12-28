---
name: pixel-reference
description: Draw a sprite, tile or animation with pixforge so that it matches a reference picture, comparing both side by side and correcting in rounds. Use when the user gives an image, a character sheet or concept art to turn into pixel art, or asks to review pixel art against a reference.
---

# Pixel art after a reference

The method is that of [Dream Loop](https://github.com/achimala/dream-loop) (MIT): fix one target picture, then repeat "draw, look at both, correct the largest
difference" until nothing large is left. The language and the checks are in the skill `pixforge`; run `pixforge spec` first.

## 1. Fix the target

- Work in the folder `.pixel-reference/` and add it to `.gitignore`. The target is `.pixel-reference/target.png` and does not change after this step.
- Use the user's picture. Crop it to the one figure or tile that is meant, with the background removed or plain. Never write over the original.
- Without a picture: generate one if you have an image tool, and ask for a game sprite at the wanted size, seen from the side, on a plain background. Without such a tool, stop and ask the user for a picture.
- Only use pictures that the user gave or that you made for this. Do not copy a sprite from somebody's game.
- If an image model made it and it shows square blocks, try `pixforge export .pixel-reference/target.png --snap auto -o first.pix`. It reads the real pixels, and
  the size and colours with them. Start from that file and only correct it. If it says that there is no grid, or the result looks wrong, draw as below.
- Settle the size (16x16, 32x32...), the palette and the facing before you draw. Take them from the project when it has sprites already, and check with `lint --style` that the new one fits to them.

## 2. Draw and compare

1. Look at the target. Write down in a few words what makes it that figure: outline, proportions of head to body, the three to five main colours, one or two marks such as a scarf.
2. Draw frame 1 in a `.pix` file: outline and large areas first, no details.
3. `pixforge eval --strict --json FILE`, and correct every finding.
4. `pixforge render FILE --sprite NAME --beside .pixel-reference/target.png -o .pixel-reference/round-1.png` (MCP: `eval` with `view` = the path of the target and `sprite`). Open it. It shows the target, the target reduced to as many pixels as the sprite has, and the sprite.
5. Name the largest difference, in this order: outline, proportions, areas of colour, light, details. Correct that one with `draw NAME 1 at X,Y`, then go back to 3 with the next number.

The reduced target shows where things are and which colours they have. Do not copy it pixel by pixel: it is blurred, and lines need to be drawn clean.

## 3. When to stop

- Stop when the marks from step 1 can be recognised at the size of the game (`render --look`, which also shows its shape), `eval --strict` is clean, and the last round changed only details.
- Stop after 8 rounds in any case, or when the user's time is up, and say what still differs. If a round makes it worse, go back to the one before.
- If a finding contradicts the target, for example a dithered edge, keep what the target shows and tell the user.

## 4. Animation

Only when frame 1 is accepted. Add frames as copies with small changes, look at `render --onion` for each tag, and compare again when there is a reference for the pose. The pivot stays on the feet.

## Review only

To judge a sprite that exists, do steps 1 and 4 without changing anything, and answer with the differences in the order above, each with frame, x and y.
