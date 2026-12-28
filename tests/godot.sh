#!/bin/bash
# godot.sh GODOT: opens an exported sprite and level in this Godot, without a window. First: bash build.sh
set -e; godot=$(realpath "$1"); cd "$(dirname "$0")/.."
dir=target/godot; rm -rf "$dir"; mkdir -p "$dir/art"
printf 'config_version=5\n[application]\nconfig/name="pixforge"\n' > "$dir/project.godot"
cp tests/godot.gd "$dir/check.gd"
for f in hero.tres level1.tscn; do target/release/pixforge export examples/hero.pix -o "$dir/art/$f" > /dev/null; done
for f in hero.tres level1.tscn; do target/release/pixforge export examples/hero.pix --normals -o "$dir/lit/$f" > /dev/null; done
"$godot" --headless --path "$dir" --import > "$dir/import.log" 2>&1 || { cat "$dir/import.log"; exit 1; }
timeout 60 "$godot" --headless --path "$dir" --script res://check.gd 2>&1 | tee "$dir/run.log"
# A mistake in the script or a file does not always end the engine with an error.
grep -q "the files are right" "$dir/run.log" && ! grep -qE "ERROR|SCRIPT" "$dir/run.log" "$dir/import.log"
