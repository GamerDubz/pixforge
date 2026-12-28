# Contributing

The most useful things to send are a sprite or level it judged wrongly, and a file that another program does not open. Send the smallest one that shows it, what pixforge said, and what you expected. Issues are public: send only art you may share.

To change the code you need Rust 1.90 or newer with the `wasm32-unknown-unknown` target, `cargo install wasm-bindgen-cli --version 0.2.130`, Node 24 and bash (Git Bash on Windows).

```
bash build.sh                                   # the WASM, then the program that holds it
cargo fmt
cargo test
cargo clippy --all-targets --workspace -- -D warnings
node tests/web.mjs                              # the program and the WASM must say and draw the same
bash tests/npm.sh                               # the npm package
npm ci --prefix tests && node tests/mcp.mjs     # the MCP server, with the official clients
node bench/bench.mjs                            # speed, and whether any result changed
python bench/guard.py                           # size, speed and memory against the best build so far
```

`tests/formats.py` reads the written files with other programs. `.github/workflows/check.yml` shows what it needs.

- A bug fix comes with a fixture that fails without it. The expected answer is worked out by hand, not taken from this program.
- A lint rule must stay quiet on good pixel art. When a rule cannot tell, it says nothing.
- An export must keep everything, or say what it cannot keep. It must never drop something quietly.
- The program stays under 2 MB, `spec` under 800 tokens, and there are four MCP tools. New dependencies need a good reason.
- `web/pixforge.js`, `web/pixforge_bg.wasm`, `web/pixforge_bg.wasm.gz` and `web/examples` are part of the repository, so that `cargo install` works. Commit them when `build.sh` changes them.
- `AGENTS.md` says which source file does what.

## Size and speed

`bench/limits.json` has the limits. Every check on GitHub stops when the program or the web build is too large. Speed and memory can only be
compared on one computer: `python bench/guard.py` does that, and with `git config core.hooksPath .githooks` it runs before each push that
changes the program. If a slowdown is worth it, say why in the commit and take the new build with `--accept`.

## Releasing

Raise the version in `Cargo.toml` (under `workspace.package`, and the `=` versions of our own crates under `workspace.dependencies`) and in `npm/package.json`, `.mcp.json` and both `plugin.json` (`node tests/plugin.mjs` checks them), run `bash build.sh`, commit, and push a tag with the same version:

```
git tag v1.0.1 && git push origin master v1.0.1
```

GitHub then builds the downloads and, when all of them are built, publishes on crates.io.

By contributing you agree that your work is under the MIT license.
