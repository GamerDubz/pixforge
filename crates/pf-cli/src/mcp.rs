//! The same functions as tools for AI agents.

use crate::{
    files, limit,
    rpc::{Content, Tool},
};
use pf_api::{Pick, View, What, check, core::*};
use serde_json::Value;

const SOURCE: (&str, &str, bool) = ("source", "pix-pipe text, or the path of a .pix, .aseprite, .png, .tmj or .ldtk file", true);

const TOOLS: &[Tool] = &[
    Tool {
        name: "spec",
        about: "How to write pix-pipe, the language for sprites and levels, and what the results mean. Read this first.",
        args: &[],
    },
    Tool {
        name: "eval",
        about: "Draw sprites and levels from text, check them, and write files. With any error nothing at all is written.",
        args: &[
            SOURCE,
            ("add", "More pix-pipe to put after the source, such as a correction with `draw`", false),
            (
                "out",
                "Files to write, separated by commas: NAME.aseprite .png (atlas) .gif .tmj .ldtk .tres .tscn (Godot) .inputs.json .replay.gif (keys that finish a level) .pix .sheet.png .look.png .onion.png .map.png, or FOLDER/ for all",
                false,
            ),
            ("normals", "`yes`: also a normal map for each .png, .tmj, .ldtk, .tres, .tscn, for lights in the game", false),
            (
                "view",
                "sheet, grid (pixels with their x and y), look (large, as a shape, at real size), onion or map: also return this picture. Or the path of a reference .png, to see a sprite beside it",
                false,
            ),
            ("sprite", "Which one, for a reference", false),
            (
                "snap",
                "The source is a .png that an AI made to look like pixel art: `auto` reads its real pixels, or give the height of the figure in pixels",
                false,
            ),
        ],
    },
    Tool {
        name: "lint",
        about: "Craft mistakes in sprites, with exact layer, frame, x and y: doubled corners, jaggies, stray pixels and colours, cut edges, drifting pivots, jumping loops.",
        args: &[
            SOURCE,
            ("palette", "Only these colours are allowed: pico8, sweetie16, gameboy, or a file", false),
            (
                "style",
                "Text or path of finished sprites: also say where these do not match their outline, light, colours and size",
                false,
            ),
        ],
    },
    Tool {
        name: "verify_map",
        about: "Prove that a platformer level can be finished, or name the tiles where it cannot: gaps, steps, places without a way out.",
        args: &[
            SOURCE,
            ("player", "Such as \"1x2 jump 3 gap 4 [drop] [double] [wall]\", instead of what the file says", false),
            ("replay", "Also play these inputs: the JSON, or the path, of NAME.inputs.json", false),
        ],
    },
];

/// Text has line breaks or spaces; a path names a file.
fn load(source: &str, add: &str, player: Option<Player>) -> Result<Project, String> {
    let s = source.trim();
    let is_file = !s.contains('\n') && std::path::Path::new(s).is_file();
    if !is_file && !s.contains('\n') && !s.contains(' ') && !s.is_empty() {
        return Err(format!("there is no file `{s}`"));
    }
    if add.trim().is_empty() && is_file {
        return files::load(s, player);
    }
    let text = if is_file {
        if !s.to_lowercase().ends_with(".pix") {
            return Err("`add` works with pix-pipe only: write this file as .pix first".into());
        }
        String::from_utf8_lossy(&files::read(s)?).into_owned()
    } else {
        source.into()
    };
    pf_api::load("", format!("{text}\n{add}").as_bytes(), player, &|_| Err(String::new()))
}

fn json(v: &impl serde::Serialize) -> Result<Vec<Content>, String> {
    serde_json::to_string(v).map(|t| vec![Content::Text(t)]).map_err(|e| e.to_string())
}

fn eval(a: &Value) -> Result<Vec<Content>, String> {
    let arg = |k: &str| a[k].as_str().unwrap_or("").trim();
    let p = match arg("snap") {
        "" => load(a["source"].as_str().unwrap_or(""), a["add"].as_str().unwrap_or(""), None)?,
        _ if !arg("add").is_empty() => return Err("`add` does not go with `snap`: write a .pix file first".into()),
        how => files::snap(arg("source"), how, None)?,
    };
    let pick = Pick::default();
    let beside = arg("view").to_lowercase().ends_with(".png");
    let view = match arg("view") {
        _ if beside => None,
        "" => None,
        "sheet" => Some(View::Sheet),
        "look" => Some(View::Look),
        "grid" => Some(View::Grid),
        "onion" => Some(View::Onion),
        "map" => Some(View::Map),
        v => return Err(format!("`view` is sheet, grid, look, onion or map, not `{v}`")),
    };
    let r = check(&p, What::All);
    let mut v = serde_json::to_value(&r).map_err(|e| e.to_string())?;
    // Everything is made in memory first, so that a mistake in the last name leaves the first file alone.
    let normals = match arg("normals") {
        "" | "no" => false,
        "yes" => true,
        v => return Err(format!("`normals` is yes or no, not `{v}`")),
    };
    let mut l = vec![];
    for name in arg("out").split(',').map(str::trim).filter(|n| !n.is_empty()) {
        l.extend(pf_api::export(&p, name, &Pick { normals, ..Default::default() })?);
    }
    let picture = if beside {
        let one = Pick { sprite: Some(arg("sprite").to_string()).filter(|s| !s.is_empty()), ..Default::default() };
        Some(pf_api::beside(&p, &files::read(arg("view"))?, &one)?.png()?)
    } else {
        view.map(|w| pf_api::render(&p, w, &pick)?.png()).transpose()?
    };
    if !l.is_empty() {
        if r.errors() > 0 {
            v["written"] = "nothing, because of the errors".into();
        } else {
            files::write(&l)?;
            v["written"] = l.iter().map(|f| f.0.as_str()).collect::<Vec<_>>().into();
        }
    }
    let mut out = vec![Content::Text(v.to_string())];
    out.extend(picture.map(Content::Png));
    Ok(out)
}

pub fn serve() -> Result<(), String> {
    crate::rpc::serve("pixforge", TOOLS, &|name, a| {
        let arg = |k: &str| a[k].as_str().unwrap_or("");
        match name {
            "spec" => Ok(vec![Content::Text(pf_api::SPEC.into())]),
            "lint" => {
                let mut p = load(arg("source"), "", None)?;
                if p.sprites.is_empty() {
                    return Err("there is no sprite in this source".into());
                }
                if !arg("palette").is_empty() {
                    limit(&mut p, arg("palette"))?;
                }
                let mut r = check(&p, What::Sprites);
                if !arg("style").is_empty() {
                    let like = load(arg("style"), "", None).map_err(|e| format!("style: {e}"))?;
                    pf_api::style(&p, &like, &mut r)?;
                }
                json(&r)
            }
            "verify_map" => {
                let player = Some(arg("player")).filter(|s| !s.is_empty()).map(pf_api::player).transpose()?;
                let p = load(arg("source"), "", player)?;
                if p.maps.is_empty() {
                    return Err("there is no map in this source".into());
                }
                let mut r = check(&p, What::Maps);
                let q = arg("replay").trim();
                if !q.is_empty() {
                    let q = if q.starts_with('{') { q.into() } else { String::from_utf8_lossy(&files::read(q)?).into_owned() };
                    pf_api::replay(&p, &q, &Pick::default(), &mut r)?;
                }
                json(&r)
            }
            _ => eval(a),
        }
    })
}
