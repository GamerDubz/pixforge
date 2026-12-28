#!/bin/bash
# Packs the npm package, installs it into an empty folder and runs it there. First: bash build.sh
set -e; cd "$(dirname "$0")/.."
root=$PWD; dir=target/npm-test; rm -rf "$dir"; mkdir -p "$dir"
(cd npm && npm pack --silent --pack-destination "../$dir" > /dev/null)
cd "$dir"; echo '{"private":true}' > package.json
npm install --silent --no-audit --no-fund ./pixforge-*.tgz
run() { npx --no-install pixforge "$@"; }
cp "$root"/examples/*.pix .
run eval --strict hero.pix | grep -q '"solved":true'
code=0; run eval --strict broken.pix > b.json || code=$?; [ $code = 3 ]; grep -q '"code":"impossible-gap"' b.json
run export hero.pix -o out/ > /dev/null
for f in hero.aseprite hero-walk.gif atlas.png atlas.json level1.tmj level1.ldtk level1-tiles.png; do [ -s "out/$f" ]; done
run verify-map --strict out/level1.tmj | grep -q '"solved":true'
run lint out/hero.aseprite | grep -q '"ok":true'
run eval "$root/crates/pf-io/tests/aseprite/groups2.aseprite" | grep -q '"notes":\['
run render hero.pix --look -o l.png > /dev/null; [ -s l.png ]
run render hero.pix --onion -o o.png > /dev/null; [ -s o.png ]
run export hero.pix -o level1.inputs.json > /dev/null; run verify-map --strict hero.pix --replay level1.inputs.json | grep -q 'reach the goal'
run export hero.pix -o hero.tres > /dev/null; grep -q SpriteFrames hero.tres; [ -s hero-frames.png ]
run export hero.pix --normals -o lit.png > /dev/null; [ -s lit-normals.png ]
run render hero.pix --sprite hero --beside o.png -o b.png > /dev/null; [ -s b.png ]
run export "$root/fixtures/pictures/knight.png" --snap auto -o knight.pix > /dev/null; grep -q '^sprite knight 12x17' knight.pix
run lint hero.pix --style slime.pix | grep -q '"code":"style-outline"'
code=0; run export --strict broken.pix -o no/ 2> /dev/null || code=$?; [ $code = 3 ]; [ ! -e no ]
code=0; run eval gone.pix 2> /dev/null || code=$?; [ $code = 2 ]
[ "$(run spec | tr -d '\r')" = "$(tr -d '\r' < "$root/crates/pf-dsl/src/spec.txt")" ]
echo "npm: the package works"
