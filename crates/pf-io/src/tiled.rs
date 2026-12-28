//! Tiled maps as JSON (`.tmj`), both ways.
use crate::{from_kinds, kind_word, tileset};
use pf_core::*;
use serde_json::{Value, json};

/// The map, and the picture of its tiles that it refers to as `image`.
pub fn write(p: &Project, m: &Map, image: &str) -> Result<(String, crate::image::Image), String> {
    let ts = tileset(p, m);
    let img = ts.image();
    let n = m.tile as i32;
    let mut id = 0;
    let mut objects = vec![];
    for y in 0..m.h {
        for x in 0..m.w {
            let t = m.at(x, y);
            if t.kind.marker() {
                id += 1;
                objects.push(json!({
                    "id": id, "name": t.sprite.clone().unwrap_or(t.kind.name().into()), "type": t.kind.name(),
                    "x": x * n, "y": y * n, "width": n, "height": n, "rotation": 0, "visible": true
                }));
            }
        }
    }
    let tiles: Vec<Value> = ts
        .kinds
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let mut v = json!({ "id": i, "type": k.name() });
            // The shape that engines collide with.
            let high = match k {
                Kind::Solid | Kind::Hazard | Kind::Ladder => n,
                Kind::Oneway => (n / 4).max(1),
                _ => 0,
            };
            if high > 0 {
                v["objectgroup"] = json!({
                    "draworder": "index", "name": "", "opacity": 1, "type": "objectgroup", "visible": true, "x": 0, "y": 0, "id": 2,
                    "objects": [{ "id": 1, "name": "", "type": "", "x": 0, "y": 0, "width": n, "height": high, "rotation": 0, "visible": true }]
                });
            }
            v
        })
        .collect();
    // Tiled counts the sides and corners clockwise from the top; a side of 0 belongs to nothing.
    let grounds = ts.grounds();
    let name = |k: &char| m.tiles.iter().find(|t| t.key == *k).and_then(|t| t.sprite.clone()).unwrap_or(k.to_string());
    let wang: Vec<Value> = (0..ts.tiles.len())
        .filter_map(|i| Some((i, ts.sides[i].filter(|s| *s > 0)?)))
        .map(|(i, s)| {
            let c = grounds.iter().position(|k| *k == ts.keys[i]).unwrap_or(0) + 1;
            let side = |b: usize| if s & b != 0 { c } else { 0 };
            json!({ "tileid": i, "wangid": [side(1), 0, side(2), 0, side(4), 0, side(8), 0] })
        })
        .collect();
    let colors: Vec<Value> = grounds
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let c = ["#3b5dc9", "#b13e53", "#38b764", "#ef7d57"][i % 4];
            let tile = ts.keys.iter().position(|q| q == k).unwrap_or(0) + 15;
            json!({ "name": name(k), "color": c, "probability": 1, "tile": tile })
        })
        .collect();
    let sets = if grounds.is_empty() {
        vec![]
    } else {
        vec![json!({ "name": "ground", "type": "edge", "tile": -1, "colors": colors, "wangtiles": wang })]
    };
    let q = m.player;
    let yes = |k: &str, v: bool| json!({ "name": k, "type": "bool", "value": v });
    let int = |k: &str, v: u8| json!({ "name": k, "type": "int", "value": v });
    let j = json!({
        "type": "map", "version": "1.10", "tiledversion": "1.10.2", "orientation": "orthogonal", "renderorder": "right-down",
        "infinite": false, "compressionlevel": -1, "width": m.w, "height": m.h, "tilewidth": n, "tileheight": n,
        "nextlayerid": 3, "nextobjectid": id + 1,
        "properties": [
            int("collider_h", q.collider_h), int("collider_w", q.collider_w), yes("double", q.double), yes("drop", q.drop),
            int("jump_height_tiles", q.jump_height_tiles), int("max_gap_tiles", q.max_gap_tiles), yes("wall", q.wall)
        ],
        "layers": [
            { "id": 1, "name": "tiles", "type": "tilelayer", "x": 0, "y": 0, "width": m.w, "height": m.h, "opacity": 1, "visible": true,
              "data": ts.cells.iter().map(|c| c.map_or(0, |i| i + 1)).collect::<Vec<_>>() },
            { "id": 2, "name": "things", "type": "objectgroup", "draworder": "topdown", "x": 0, "y": 0, "opacity": 1, "visible": true, "objects": objects }
        ],
        "tilesets": [{
            "firstgid": 1, "name": m.name, "image": image, "imagewidth": img.w, "imageheight": img.h, "tilewidth": n, "tileheight": n,
            "tilecount": ts.columns * (img.h / n), "columns": ts.columns, "margin": 0, "spacing": 0, "tiles": tiles, "wangsets": sets
        }]
    });
    Ok((serde_json::to_string(&j).map_err(|e| e.to_string())? + "\n", img))
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map_or(&[], |a| a)
}

fn prop<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    list(v, "properties").iter().find(|p| p["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(k))).map(|p| &p["value"])
}

/// What an object or a tile is: its class, a property `kind`, a property such as `solid`, or for objects its name.
fn kind(v: &Value) -> Option<Kind> {
    let word = |k: &str| v[k].as_str().and_then(kind_word);
    let named = || Kind::ALL.iter().find(|k| prop(v, k.0).is_some_and(|v| v == &Value::Bool(true))).map(|k| k.1);
    word("type")
        .or(word("class"))
        .or_else(|| prop(v, "kind").and_then(|k| kind_word(k.as_str()?)))
        .or_else(named)
        .or_else(|| word("name"))
}

/// Reads a map. `find` gives the text of a tileset that lies in its own file.
pub fn read(
    text: &str,
    name: &str,
    player: Option<Player>,
    find: &dyn Fn(&str) -> Result<String, String>,
) -> Result<Map, String> {
    let j: Value = serde_json::from_str(text).map_err(|e| format!("this is not JSON: {e}"))?;
    let num = |v: &Value, k: &str| v[k].as_i64().filter(|n| (1..=1024).contains(n)).map(|n| n as i32);
    let (Some(w), Some(h), Some(tile)) = (num(&j, "width"), num(&j, "height"), num(&j, "tilewidth")) else {
        return Err("this is not a Tiled map with a width and height of up to 1024 tiles".into());
    };
    if j["infinite"] == true || j["orientation"].as_str().is_some_and(|o| o != "orthogonal") {
        return Err("only orthogonal maps with a fixed size can be read".into());
    }
    let high = num(&j, "tileheight").unwrap_or(tile);
    // Global tile number to kind.
    let mut kinds: std::collections::BTreeMap<i64, Kind> = Default::default();
    let mut classes = false;
    for t in list(&j, "tilesets") {
        let first = t["firstgid"].as_i64().unwrap_or(1);
        let other: Value;
        let t = match t["source"].as_str() {
            Some(s) if s.ends_with(".tsx") => {
                return Err(format!("the tileset {s} is XML: export it as .tsj, or embed it in the map"));
            }
            Some(s) => {
                other = serde_json::from_str(&find(s)?).map_err(|e| format!("{s} is not JSON: {e}"))?;
                &other
            }
            None => t,
        };
        for x in list(t, "tiles") {
            if let (Some(i), Some(k)) = (x["id"].as_i64(), kind(x)) {
                kinds.insert(first.saturating_add(i), k);
                classes = true;
            }
        }
    }
    let mut cells = vec![Kind::Air; (w * h) as usize];
    let mut set = |x: i32, y: i32, k: Kind| {
        if (0..w).contains(&x) && (0..h).contains(&y) {
            let c = &mut cells[(y * w + x) as usize];
            // A thing in the level wins over the ground, and the ground over nothing.
            if k != Kind::Air && (k.marker() || !c.marker()) {
                *c = k;
            }
        }
    };
    layers(&j, &mut |l| {
        if let Some(d) = l["data"].as_array() {
            // Without classes a layer called `Collision` or `Solid` says what its tiles are.
            let own = l["name"].as_str().and_then(kind_word);
            for (i, v) in d.iter().enumerate().take((w * h) as usize) {
                let gid = v.as_i64().unwrap_or(0) & 0x0fff_ffff;
                if let Some(k) = kinds.get(&gid).copied().or(own.filter(|_| gid != 0)) {
                    set(i as i32 % w, i as i32 / w, k);
                }
            }
        } else if l["data"].is_string() {
            return Err("the tiles are compressed: in Tiled, set Tile Layer Format to CSV and save again".to_string());
        }
        for o in list(l, "objects") {
            let Some(k) = kind(o).or_else(|| l["name"].as_str().and_then(kind_word)) else { continue };
            let get = |k: &str| o[k].as_f64().unwrap_or(0.0);
            let (x, y, ow, oh) =
                (get("x") / tile as f64, get("y") / high as f64, get("width") / tile as f64, get("height") / high as f64);
            // Objects with a picture hang from their lower edge.
            let y = if o["gid"].is_number() { y - oh } else { y };
            let end = |a: f64, b: f64| ((a + b - 0.01).floor() as i32).max((a + 0.01).floor() as i32);
            let x1 = if k.marker() { x as i32 } else { end(x, ow).min(w) };
            for cy in y.floor() as i32..=end(y, oh).min(h) {
                for cx in x.floor() as i32..=x1 {
                    // A thing stands at the lower end of its box.
                    if !k.marker() || cy == end(y, oh) {
                        set(cx, cy, k);
                    }
                }
            }
        }
        Ok(())
    })?;
    if !classes && cells.iter().all(|k| *k == Kind::Air || k.marker()) {
        return Err(
            "no tile says what it is: set the class of the tiles to solid, oneway, hazard or ladder, or name the layer Collision"
                .into(),
        );
    }
    let d = Player::default();
    let small = |k: &str, or: u8, lo: i64, hi: i64| {
        prop(&j, k).and_then(Value::as_i64).filter(|v| (lo..=hi).contains(v)).map_or(or, |v| v as u8)
    };
    let own = Player {
        collider_w: small("collider_w", d.collider_w, 1, 16),
        collider_h: small("collider_h", d.collider_h, 1, 16),
        jump_height_tiles: small("jump_height_tiles", d.jump_height_tiles, 0, 32),
        max_gap_tiles: small("max_gap_tiles", d.max_gap_tiles, 0, 32),
        drop: prop(&j, "drop") == Some(&Value::Bool(true)),
        double: prop(&j, "double") == Some(&Value::Bool(true)),
        wall: prop(&j, "wall") == Some(&Value::Bool(true)),
    };
    Ok(from_kinds(name, w, h, tile.min(256) as u16, &cells, player.unwrap_or(own)))
}

/// Layers may lie in groups.
fn layers(j: &Value, f: &mut dyn FnMut(&Value) -> Result<(), String>) -> Result<(), String> {
    for l in list(j, "layers") {
        layers(l, f)?;
        f(l)?;
    }
    Ok(())
}
