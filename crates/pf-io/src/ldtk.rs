//! LDtk projects, both ways. Written files follow the official JSON schema of version 1.5.3.
use crate::{from_kinds, image::Image, kind_color, kind_word, tileset};
use pf_core::{color::hex, *};
use serde_json::{Value, json};

const GROUND: [Kind; 4] = [Kind::Solid, Kind::Oneway, Kind::Hazard, Kind::Ladder];
const THINGS: [(Kind, i32); 3] = [(Kind::Spawn, 21), (Kind::Goal, 22), (Kind::Item, 23)];

fn title(k: Kind) -> String {
    let n = k.name();
    n[..1].to_uppercase() + &n[1..]
}

/// LDtk wants an own number for everything. These depend on the place only, so the same map gives the same file.
fn iid(n: u32) -> String {
    format!("{:08x}-0000-4000-8000-{:012x}", 0x7069_7866u32, n)
}

pub fn write(p: &Project, m: &Map, image: &str) -> Result<(String, Image), String> {
    let ts = tileset(p, m);
    let img = ts.image();
    let n = m.tile as i32;
    let (w, h) = (m.w * n, m.h * n);
    let base = |id: &str, kind: &str, uid: i32| {
        json!({
            "__type": kind, "identifier": id, "type": kind, "uid": uid, "doc": null, "uiColor": null, "gridSize": n, "guideGridWid": 0,
            "guideGridHei": 0, "displayOpacity": 1, "inactiveOpacity": 0.6, "hideInList": false, "hideFieldsWhenInactive": true,
            "canSelectWhenInactive": true, "renderInWorldView": true, "pxOffsetX": 0, "pxOffsetY": 0, "parallaxFactorX": 0,
            "parallaxFactorY": 0, "parallaxScaling": true, "requiredTags": [], "excludedTags": [], "autoTilesKilledByOtherLayerUid": null,
            "uiFilterTags": [], "useAsyncRender": false, "intGridValues": [], "intGridValuesGroups": [], "autoRuleGroups": [],
            "autoSourceLayerDefUid": null, "tilesetDefUid": null, "tilePivotX": 0, "tilePivotY": 0, "biomeFieldUid": null
        })
    };
    let mut collision = base("Collision", "IntGrid", 11);
    collision["intGridValues"] = GROUND
        .iter()
        .enumerate()
        .map(|(i, k)| json!({ "value": i + 1, "identifier": k.name(), "color": hex(kind_color(*k)).to_uppercase(), "tile": null, "groupUid": 0 }))
        .collect();
    collision["displayOpacity"] = 0.4.into();
    let mut tiles = base("Tiles", "Tiles", 12);
    tiles["tilesetDefUid"] = 1.into();
    let entities: Vec<Value> = THINGS
        .iter()
        .map(|(k, uid)| {
            json!({
                "identifier": title(*k), "uid": uid, "tags": [], "exportToToc": false, "allowOutOfBounds": false, "doc": null,
                "width": n, "height": n, "resizableX": false, "resizableY": false, "minWidth": null, "maxWidth": null, "minHeight": null,
                "maxHeight": null, "keepAspectRatio": false, "tileOpacity": 1, "fillOpacity": 0.3, "lineOpacity": 1, "hollow": false,
                "color": hex(kind_color(*k)).to_uppercase(), "renderMode": "Rectangle", "showName": true, "tilesetId": null,
                "tileRenderMode": "FitInside", "tileRect": null, "uiTileRect": null, "nineSliceBorders": [],
                "maxCount": if *k == Kind::Spawn { 1 } else { 0 }, "limitScope": "PerLevel", "limitBehavior": "MoveLastOne",
                "pivotX": 0, "pivotY": 0, "fieldDefs": []
            })
        })
        .collect();

    let mut next = 100;
    let (mut things, mut grid, mut pics) = (vec![], vec![], vec![]);
    for y in 0..m.h {
        for x in 0..m.w {
            let k = m.kind(x, y);
            let cell = y * m.w + x;
            grid.push(GROUND.iter().position(|g| *g == k).map_or(0, |i| i + 1));
            if let Some(i) = ts.cells[cell as usize] {
                let i = i as i32;
                pics.push(json!({ "px": [x * n, y * n], "src": [i % ts.columns * n, i / ts.columns * n], "f": 0, "t": i, "d": [cell], "a": 1 }));
            }
            if let Some((_, uid)) = THINGS.iter().find(|t| t.0 == k) {
                next += 1;
                things.push(json!({
                    "__identifier": title(k), "__grid": [x, y], "__pivot": [0, 0], "__tags": [], "__tile": null,
                    "__smartColor": hex(kind_color(k)).to_uppercase(), "__worldX": x * n, "__worldY": y * n, "iid": iid(next),
                    "width": n, "height": n, "defUid": uid, "px": [x * n, y * n], "fieldInstances": []
                }));
            }
        }
    }
    let layer = |id: &str, kind: &str, uid: i32, k: &str, v: Value| {
        let tiles = kind == "Tiles";
        let mut l = json!({
            "__identifier": id, "__type": kind, "__cWid": m.w, "__cHei": m.h, "__gridSize": n, "__opacity": 1, "__pxTotalOffsetX": 0,
            "__pxTotalOffsetY": 0, "__tilesetDefUid": if tiles { json!(1) } else { Value::Null },
            "__tilesetRelPath": if tiles { json!(image) } else { Value::Null }, "iid": iid(uid as u32), "levelId": 2, "layerDefUid": uid,
            "pxOffsetX": 0, "pxOffsetY": 0, "visible": true, "optionalRules": [], "intGridCsv": [], "autoLayerTiles": [], "seed": 1,
            "overrideTilesetUid": null, "gridTiles": [], "entityInstances": []
        });
        l[k] = v;
        l
    };
    let name: String = m.name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let j = json!({
        "__header__": { "fileType": "LDtk Project JSON", "app": "LDtk", "doc": "https://ldtk.io/json", "schema": "https://ldtk.io/files/JSON_SCHEMA.json",
            "appAuthor": "Sebastien 'deepnight' Benard", "appVersion": "1.5.3", "url": "https://ldtk.io" },
        "iid": iid(1), "jsonVersion": "1.5.3", "appBuildId": 473703, "nextUid": 100, "identifierStyle": "Free", "toc": [],
        "worldLayout": "Free", "worldGridWidth": 256, "worldGridHeight": 256, "defaultLevelWidth": w, "defaultLevelHeight": h,
        "defaultPivotX": 0, "defaultPivotY": 0, "defaultGridSize": n, "defaultEntityWidth": n, "defaultEntityHeight": n,
        "bgColor": "#40465B", "defaultLevelBgColor": "#696A79", "minifyJson": false, "externalLevels": false, "exportTiled": false,
        "simplifiedExport": false, "imageExportMode": "None", "exportLevelBg": true, "pngFilePattern": null, "backupOnSave": false,
        "backupLimit": 10, "backupRelPath": null, "levelNamePattern": "Level_%idx", "tutorialDesc": null, "customCommands": [], "flags": [],
        "defs": {
            "layers": [base("Things", "Entities", 13), collision, tiles], "entities": entities,
            "tilesets": [{
                "__cWid": ts.columns, "__cHei": img.h / n, "identifier": "Tiles", "uid": 1, "relPath": image, "embedAtlas": null, "pxWid": img.w,
                "pxHei": img.h, "tileGridSize": n, "spacing": 0, "padding": 0, "tags": [], "tagsSourceEnumUid": null, "enumTags": [],
                "customData": ts.kinds.iter().enumerate().map(|(i, k)| json!({ "tileId": i, "data": k.name() })).collect::<Vec<_>>(),
                "savedSelections": [], "cachedPixelData": null
            }],
            "enums": [], "externalEnums": [], "levelFields": []
        },
        "levels": [{
            "identifier": name, "iid": iid(2), "uid": 2, "worldX": 0, "worldY": 0, "worldDepth": 0, "pxWid": w, "pxHei": h, "__bgColor": "#696A79",
            "bgColor": null, "useAutoIdentifier": false, "bgRelPath": null, "bgPos": null, "bgPivotX": 0.5, "bgPivotY": 0.5,
            "__smartColor": "#ADADB5", "__bgPos": null, "externalRelPath": null, "fieldInstances": [], "__neighbours": [],
            "layerInstances": [
                layer("Things", "Entities", 13, "entityInstances", things.into()),
                layer("Collision", "IntGrid", 11, "intGridCsv", json!(grid)),
                layer("Tiles", "Tiles", 12, "gridTiles", pics.into())
            ]
        }],
        "worlds": [], "dummyWorldIid": iid(3)
    });
    Ok((serde_json::to_string(&j).map_err(|e| e.to_string())? + "\n", img))
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map_or(&[], |a| a)
}

/// Reads every level. Integer grids give the ground by the names of their values, entities the things in it.
pub fn read(text: &str, player: Option<Player>) -> Result<Vec<Map>, String> {
    let j: Value = serde_json::from_str(text).map_err(|e| format!("this is not JSON: {e}"))?;
    if j["defs"]["layers"].as_array().is_none() {
        return Err("this is not an LDtk project".into());
    }
    let levels = list(&j, "levels").iter().chain(list(&j, "worlds").iter().flat_map(|w| list(w, "levels")));
    let mut maps: Vec<Map> = vec![];
    for l in levels {
        let name = l["identifier"].as_str().unwrap_or("level");
        let Some(layers) = l["layerInstances"].as_array() else {
            return Err(format!("level {name} is in its own file: turn off `Save levels to separate files` in LDtk"));
        };
        // The largest integer grid gives the size of the tiles.
        let ground: Vec<&Value> = layers.iter().filter(|x| !list(x, "intGridCsv").is_empty()).collect();
        let Some(g) = ground.first() else { return Err(format!("level {name} has no IntGrid layer")) };
        let num = |v: &Value, k: &str| v[k].as_i64().filter(|n| (1..=1024).contains(n)).map(|n| n as i32);
        let (Some(w), Some(h), Some(tile)) = (num(g, "__cWid"), num(g, "__cHei"), num(g, "__gridSize")) else {
            return Err(format!("level {name} is larger than 1024 tiles"));
        };
        let mut cells = vec![Kind::Air; (w * h) as usize];
        let mut unknown = std::collections::BTreeSet::new();
        for g in ground.iter().filter(|g| num(g, "__cWid") == Some(w) && num(g, "__cHei") == Some(h)) {
            let def = list(&j["defs"], "layers").iter().find(|d| d["uid"] == g["layerDefUid"]).unwrap_or(&Value::Null);
            for (c, v) in cells.iter_mut().zip(list(g, "intGridCsv")).filter(|x| x.1 != &json!(0)) {
                let id = list(def, "intGridValues").iter().find(|d| d["value"] == *v).and_then(|d| d["identifier"].as_str());
                match id.and_then(kind_word) {
                    Some(k) => *c = k,
                    None => {
                        unknown.insert(id.map_or(v.to_string(), String::from));
                    }
                }
            }
        }
        if cells.iter().all(|c| *c == Kind::Air) && !unknown.is_empty() {
            let u: Vec<_> = unknown.into_iter().collect();
            return Err(format!(
                "level {name}: name the IntGrid values solid, oneway, hazard or ladder; they are {}",
                u.join(", ")
            ));
        }
        for e in layers.iter().flat_map(|x| list(x, "entityInstances")) {
            let Some(k) = e["__identifier"].as_str().and_then(kind_word).filter(|k| k.marker()) else { continue };
            let get = |v: &Value, i: usize| v[i].as_f64().unwrap_or(0.0);
            let size = |k: &str| e[k].as_f64().unwrap_or(1.0);
            // The lower left tile of its box.
            let x = (get(&e["px"], 0) - get(&e["__pivot"], 0) * size("width") + 0.01) / tile as f64;
            let y = (get(&e["px"], 1) + (1.0 - get(&e["__pivot"], 1)) * size("height") - 0.01) / tile as f64;
            if (0.0..w as f64).contains(&x) && (0.0..h as f64).contains(&y) {
                cells[(y as i32 * w + x as i32) as usize] = k;
            }
        }
        maps.push(from_kinds(name, w, h, tile.min(256) as u16, &cells, player.unwrap_or_default()));
    }
    if maps.is_empty() { Err("this project has no levels".into()) } else { Ok(maps) }
}
