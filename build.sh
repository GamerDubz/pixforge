#!/bin/bash
# Builds the WASM and its JavaScript into web/, then the program, which holds the page.
set -e; cd "$(dirname "$0")"
# The WASM is part of the repository: no folder names of the computer that built it.
home="${CARGO_HOME:-$HOME/.cargo}"; if command -v cygpath > /dev/null; then home=$(cygpath -w "$home"); fi
cargo build -q --release -p pf-wasm --target wasm32-unknown-unknown --config "target.wasm32-unknown-unknown.rustflags=['--remap-path-prefix=$home=cargo']"
wasm-bindgen --target web --no-typescript --out-dir web --out-name pixforge target/wasm32-unknown-unknown/release/pf_wasm.wasm
gzip -9 -n -c web/pixforge_bg.wasm > web/pixforge_bg.wasm.gz
# The page finds its examples next to it on any web server.
mkdir -p web/examples && cp examples/*.pix web/examples/
cargo build -q --release -p pixforge-cli
ls -l web/pixforge_bg.wasm target/release/pixforge* | grep -E "wasm$|exe$|pixforge$" | awk '{print $5, $NF}'
