# For agents

To use pixforge, read [skills/pixforge/SKILL.md](skills/pixforge/SKILL.md). To change it:

- `crates/pf-core` is the model that everything shares: colours, sprites with layers, frames and tags, maps, the player. A pixel is a number in the palette; 0 is transparent.
- `pf-dsl` reads pix-pipe (`lib.rs`), runs the pipes (`stage.rs`) and prints it again (`print.rs`). `spec.txt` is the language as agents see it and must stay under 800 tokens.
- `pf-lint` finds craft mistakes in sprites. `pf-play` finds out whether a level can be finished; its first lines say how the player moves. `replay.rs` gives the keys for the way and plays them again.
- `pf-io` reads and writes files: `ase.rs`, `tiled.rs`, `ldtk.rs`, `godot.rs`, `atlas.rs`, `palette.rs`; `normal.rs` makes normal maps from the shapes; `view.rs` draws sheets, onion skins, GIFs and levels.
- `pf-api` joins them: `check`, `render` and `export` are what the command line, the MCP server and the WASM all call. Put shared behaviour there. `snap.rs` reads the real pixels of a picture that an image model made, and `style.rs` compares sprites with others. `report.rs` writes findings for GitHub and as SARIF.
- `pf-cli` is the command line, web server (`http.rs`) and MCP server (`mcp.rs`, `rpc.rs`). `pf-wasm` is the browser version, `npm/` the package around it, `web/index.html` and `web/worker.js` the page.
- A fixture in `fixtures/` is a pix-pipe file with one `# want: ...` line for every finding, or `# want: ok`. `crates/pf-api/tests/fixtures.rs` reads them. Work the answer out by hand; never copy what the program prints.
- After a change: `bash build.sh`, `cargo fmt`, `cargo test`, `cargo clippy --all-targets --workspace -- -D warnings`, `node tests/web.mjs`, `bash tests/npm.sh`, `node bench/bench.mjs`; for the MCP server also `npm ci --prefix tests && node tests/mcp.mjs`; for a file format also `tests/formats.py`, and for the Godot files `bash tests/godot.sh PATH_OF_GODOT`.
- A change to `pf-play` also needs `ROUNDS=20000 cargo test --release -p pixforge-play`.
