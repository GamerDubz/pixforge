"""Reads what pixforge writes with programs that are not part of it.

pip install jsonschema pytiled-parser pillow
python tests/formats.py PIXFORGE [LDTK_SCHEMA.json]
"""
import json, pathlib, subprocess, sys, tempfile
import jsonschema, pytiled_parser
from PIL import Image, ImageSequence

exe = str(pathlib.Path(sys.argv[1]).resolve())
schema = json.load(open(sys.argv[2], encoding="utf8")) if len(sys.argv) > 2 else None
root = pathlib.Path(__file__).parent.parent


def run(*a):
    r = subprocess.run([exe, *map(str, a)], capture_output=True, text=True, encoding="utf8")
    assert r.returncode == 0, r.stderr
    return r.stdout


with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as d:
    out = pathlib.Path(d)
    pix = root / "examples/hero.pix"
    run("export", pix, "-o", f"{out}/")
    truth = json.loads(run("eval", pix, "--json"))

    # Tiled
    m = pytiled_parser.parse_map(out / "level1.tmj")
    assert (m.map_size.width, m.map_size.height, m.tile_size.width) == (24, 10, 16)
    ts = m.tilesets[1]
    assert (out / ts.image).is_file() and ts.tile_count == ts.columns * (ts.image_height // 16)
    ground, things = m.layers
    kinds = {i + 1: t.class_ for i, t in ts.tiles.items()}
    rows = [l[1:] for l in pix.read_text().split("map level1")[1].splitlines() if l.startswith("|")]
    want = {"#": "solid", "=": "oneway", "^": "hazard"}
    for y, row in enumerate(rows):
        for x, c in enumerate(row):
            assert kinds.get(ground.data[y][x]) == want.get(c), (x, y, c)
    assert {o.class_ for o in things.tiled_objects} == {"goal", "item", "spawn"}
    assert m.properties["jump_height_tiles"] == 3
    # The ground can be painted with in the editor: 15 of its 16 tiles have a side that goes on, and each says which.
    (ground_set,) = ts.wang_sets
    assert ground_set.wang_type == "edge" and [c.name for c in ground_set.wang_colors] == ["dirt"]
    ids = {i: tuple(t.wang_id) for i, t in ground_set.wang_tiles.items()}
    assert len(ids) == len(set(ids.values())) == 15 and all(set(w[1::2]) == {0} for w in ids.values())
    for y, row in enumerate(rows):
        for x, c in enumerate(row):
            if c == "#":
                same = lambda a, b: int(not (0 <= a < 24 and 0 <= b < len(rows)) or rows[b][a] == "#")
                want_id = (same(x, y - 1), 0, same(x + 1, y), 0, same(x, y + 1), 0, same(x - 1, y), 0)
                assert ids.get(ground.data[y][x] - 1, (0,) * 8) == want_id, (x, y)
    print("Tiled map: pytiled-parser reads it, and every tile has its class")

    # LDtk
    j = json.load(open(out / "level1.ldtk", encoding="utf8"))
    if schema:
        jsonschema.Draft7Validator(schema).validate(j)
        print("LDtk project: valid under the official schema")
    layers = {l["__identifier"]: l for l in j["levels"][0]["layerInstances"]}
    assert len(layers["Collision"]["intGridCsv"]) == 240 and len(layers["Tiles"]["gridTiles"]) == sum(r.count(c) for r in rows for c in "#=^")

    # Both maps must give the same answer when they are read again.
    for f in ["level1.tmj", "level1.ldtk"]:
        r = json.loads(run("verify-map", out / f, "--json"))
        for k in ["solved", "jumps", "path", "reached", "places"]:
            assert r["maps"][0][k] == truth["maps"][0][k], (f, k)
    print("both maps give the same way to the goal when they are read again")

    # Atlas and GIF, with Pillow
    atlas, meta = Image.open(out / "atlas.png"), json.load(open(out / "atlas.json"))
    assert meta["meta"]["size"] == {"w": atlas.width, "h": atlas.height}
    walk = next(t for t in meta["meta"]["frameTags"] if t["name"] == "hero/walk")
    frames = meta["frames"][walk["from"] : walk["to"] + 1]
    gif = Image.open(out / "hero-walk.gif")
    n = gif.width // 16
    shown = [f.convert("RGBA").resize((16, 17), Image.NEAREST) for f in ImageSequence.Iterator(gif)]
    assert len(shown) == len(frames) == 4
    for f, g in zip(frames, shown):
        r = f["frame"]
        a = atlas.crop((r["x"], r["y"], r["x"] + r["w"], r["y"] + r["h"])).convert("RGBA")
        assert all(p == q or p[3] == q[3] == 0 for p, q in zip(a.getdata(), g.getdata()))
    assert gif.info["loop"] == 0 and gif.info["duration"] == 110
    assert "loop" not in Image.open(out / "hero-jump.gif").info
    print("atlas and GIF: Pillow shows the same pixels in both, with the right times")

    # Every sprite is the same after .aseprite and back.
    a = json.loads(run("eval", out / "hero.aseprite", "--json"))
    assert a["ok"] and a["sprites"][0]["tags"] == ["idle", "walk", "jump"]
    run("export", out / "hero.aseprite", "-o", out / "hero.sheet.png", "--scale", "4")
    run("export", pix, "--sprite", "hero", "-o", out / "want.sheet.png", "--scale", "4")
    assert Image.open(out / "hero.sheet.png").tobytes() == Image.open(out / "want.sheet.png").tobytes()
    print(".aseprite: the same picture after reading it again")
