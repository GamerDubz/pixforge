//! pixforge for browsers and Node: text or files in, JSON and files out.
//!
//! Errors are JavaScript exceptions with the same message as the command line gives.
// wasm-bindgen writes unsafe code for the boundary, so this crate alone cannot forbid it.
#![deny(unsafe_op_in_unsafe_fn)]

use pf_api::{Pick, View, What, core::*};
use wasm_bindgen::prelude::*;

fn json(p: &Project, what: Option<String>, like: Option<&Project>) -> Result<String, String> {
    let what = match what.as_deref() {
        None => What::All,
        Some("sprites") => What::Sprites,
        Some("maps") => What::Maps,
        Some(w) => return Err(format!("`{w}` is not sprites or maps")),
    };
    let mut r = pf_api::check(p, what);
    if let Some(q) = like {
        pf_api::style(p, q, &mut r)?;
    }
    serde_json::to_string(&r).map_err(|e| e.to_string())
}

/// The language and the results, in short.
#[wasm_bindgen]
pub fn spec() -> String {
    pf_api::SPEC.into()
}

/// The version of the program.
#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").into()
}

/// The same JSON as `pixforge eval --json`; with `sprites` or `maps`, that of `lint` or `verify-map`.
#[wasm_bindgen]
pub fn check(source: &str, what: Option<String>) -> Result<String, String> {
    json(&pf_api::text(source)?, what, None)
}

/// Reads an `.aseprite`, `.png`, `.tmj`, `.ldtk` or `.pix` file and gives it back as pix-pipe text.
#[wasm_bindgen]
pub fn read(name: &str, data: &[u8]) -> Result<String, String> {
    let find = |n: &str| Err(format!("this file needs {n}: embed the tileset in the map"));
    Ok(pf_api::print(&pf_api::load(name, data, None, &find)?))
}

/// Reads the real pixels of a PNG that an AI made to look like pixel art, as pix-pipe text. `how` is `auto`, or how many pixels tall
/// the figure is.
#[wasm_bindgen]
pub fn snap(name: &str, data: &[u8], how: &str, colors: Option<usize>) -> Result<String, String> {
    Ok(pf_api::print(&pf_api::snap(name, data, how, colors)?))
}

/// The same JSON for a file. `player` is like `1x2 jump 3 gap 4`. Only here are stray colours and opacities found.
/// With `like` and its name, a second file, it also has where the sprites do not match the sprites of that one.
#[wasm_bindgen]
pub fn check_file(
    name: &str,
    data: &[u8],
    what: Option<String>,
    player: Option<String>,
    like_name: Option<String>,
    like: Option<Vec<u8>>,
) -> Result<String, String> {
    let player = player.map(|p| pf_api::player(&p)).transpose()?;
    let find = |n: &str| Err(format!("this file needs {n}: embed the tileset in the map"));
    let p = pf_api::load(name, data, player, &find)?;
    let like = like.map(|l| pf_api::load(&like_name.unwrap_or_default(), &l, None, &find)).transpose()?;
    json(&p, what, like.as_ref())
}

/// The report on the levels of a file after playing inputs, the text of an `.inputs.json`; `replay` in it says what came of them.
#[wasm_bindgen]
pub fn replay(name: &str, data: &[u8], inputs: &str, player: Option<String>, map: Option<String>) -> Result<String, String> {
    let player = player.map(|p| pf_api::player(&p)).transpose()?;
    let find = |n: &str| Err(format!("this file needs {n}: embed the tileset in the map"));
    let p = pf_api::load(name, data, player, &find)?;
    let mut r = pf_api::check(&p, What::Maps);
    pf_api::replay(&p, inputs, &Pick { map, ..Default::default() }, &mut r)?;
    serde_json::to_string(&r).map_err(|e| e.to_string())
}

/// A PNG to look at. `view` is `sheet`, `look`, `grid`, `onion` or `map`; `name` is one sprite or map.
#[wasm_bindgen]
pub fn render(source: &str, view: &str, name: Option<String>, scale: Option<i32>) -> Result<Vec<u8>, String> {
    let view = match view {
        "sheet" => View::Sheet,
        "look" => View::Look,
        "onion" => View::Onion,
        "grid" => View::Grid,
        "map" => View::Map,
        v => return Err(format!("`{v}` is not sheet, look, grid, onion or map")),
    };
    let (sprite, map) = if view == View::Map { (None, name) } else { (name, None) };
    pf_api::render(&pf_api::text(source)?, view, &Pick { sprite, map, scale, ..Default::default() })?.png()
}

/// A PNG with a sprite next to the picture, the bytes of a PNG, that it is meant to look like.
#[wasm_bindgen]
pub fn beside(source: &str, reference: &[u8], sprite: Option<String>, scale: Option<i32>) -> Result<Vec<u8>, String> {
    pf_api::beside(&pf_api::text(source)?, reference, &Pick { sprite, scale, ..Default::default() })?.png()
}

/// An animated GIF of a sprite, or of one of its tags.
#[wasm_bindgen]
pub fn gif(source: &str, sprite: Option<String>, tag: Option<String>, scale: Option<i32>) -> Result<Vec<u8>, String> {
    pf_api::gif(&pf_api::text(source)?, &Pick { sprite, tag, scale, ..Default::default() }, "")
}

/// The files that `export` makes.
#[wasm_bindgen]
pub struct Files(Vec<pf_api::File>);

#[wasm_bindgen]
impl Files {
    #[wasm_bindgen(getter)]
    pub fn length(&self) -> usize {
        self.0.len()
    }

    pub fn name(&self, i: usize) -> Option<String> {
        self.0.get(i).map(|f| f.0.clone())
    }

    pub fn data(&self, i: usize) -> Option<Vec<u8>> {
        self.0.get(i).map(|f| f.1.clone())
    }
}

/// Everything that belongs to one file name, as `pixforge export -o NAME` writes it. A name that ends in `/` gives all files.
/// With `normals` also a normal map for each picture that a game shows.
#[wasm_bindgen]
pub fn export_files(
    source: &str,
    name: &str,
    sprite: Option<String>,
    map: Option<String>,
    normals: Option<bool>,
) -> Result<Files, String> {
    let pick = Pick { sprite, map, normals: normals.unwrap_or(false), ..Default::default() };
    Ok(Files(pf_api::export(&pf_api::text(source)?, name, &pick)?))
}
