//! All frames of all sprites in one PNG, with the JSON that Aseprite writes, which engines know how to read.
use crate::image::Image;
use pf_core::*;
use serde_json::{Value, json};

/// The frames of the sprites, each different picture once, one pixel apart, and where each frame is.
pub fn pack(p: &Project, sprites: &[&Sprite]) -> Result<(Image, Vec<(i32, i32)>), String> {
    let mut pics: Vec<Image> = vec![];
    let mut of: Vec<usize> = vec![];
    for s in sprites {
        for f in 0..s.frames.len() {
            let mut i = Image::new(s.w, s.h);
            i.grid(p, &s.flat(f), 0, 0, 1);
            of.push(pics.iter().position(|q| *q == i).unwrap_or_else(|| {
                pics.push(i);
                pics.len() - 1
            }));
        }
    }
    if pics.is_empty() {
        return Err("there is no sprite to pack".into());
    }
    // Highest first, in rows of about the same length as all rows are high.
    let mut order: Vec<usize> = (0..pics.len()).collect();
    order.sort_by_key(|i| (-pics[*i].h, *i));
    let area: f64 = pics.iter().map(|i| ((i.w + 1) * (i.h + 1)) as f64).sum();
    let width = (area.sqrt().ceil() as i32).max(pics.iter().map(|i| i.w).max().unwrap_or(1));
    let mut at = vec![(0, 0); pics.len()];
    let (mut x, mut y, mut row, mut w) = (0, 0, 0, 0);
    for i in order {
        if x > 0 && x + pics[i].w > width {
            (x, y) = (0, y + row + 1);
            row = 0;
        }
        at[i] = (x, y);
        x += pics[i].w + 1;
        row = row.max(pics[i].h);
        w = w.max(x - 1);
    }
    let mut out = Image::new(w, y + row);
    pics.iter().zip(&at).for_each(|(i, a)| out.image(i, a.0, a.1));
    Ok((out, of.into_iter().map(|i| at[i]).collect()))
}

pub fn atlas(p: &Project, sprites: &[&Sprite], file: &str) -> Result<(Image, String), String> {
    let (out, at) = pack(p, sprites)?;
    let (mut frames, mut tags, mut slices) = (vec![], vec![], vec![]);
    for s in sprites {
        let first = frames.len();
        for (i, f) in s.frames.iter().enumerate() {
            let (x, y) = at[first + i];
            frames.push(json!({
                "filename": format!("{} {i}", s.name),
                "frame": { "x": x, "y": y, "w": s.w, "h": s.h },
                "rotated": false,
                "trimmed": false,
                "spriteSourceSize": { "x": 0, "y": 0, "w": s.w, "h": s.h },
                "sourceSize": { "w": s.w, "h": s.h },
                "duration": f.ms
            }));
        }
        // Tags of several sprites could have the same name.
        let name = |t: &str| if sprites.len() > 1 { format!("{}/{t}", s.name) } else { t.to_string() };
        for t in &s.tags {
            let mut v = json!({ "name": name(&t.name), "from": first + t.from, "to": first + t.to, "direction": t.play });
            if t.once {
                v["repeat"] = "1".into();
            }
            tags.push(v);
        }
        let keys: Vec<Value> = (0..s.frames.len())
            .filter(|i| *i == 0 || s.pivot_of(*i) != s.pivot_of(i - 1))
            .filter_map(|i| {
                let (x, y) = s.pivot_of(i)?;
                Some(json!({ "frame": first + i, "bounds": { "x": 0, "y": 0, "w": s.w, "h": s.h }, "pivot": { "x": x, "y": y } }))
            })
            .collect();
        if !keys.is_empty() {
            slices.push(json!({ "name": name("pivot"), "color": "#0000ffff", "keys": keys }));
        }
    }
    let j = json!({
        "frames": frames,
        "meta": {
            "app": "https://github.com/GamerDubz/pixforge",
            "version": env!("CARGO_PKG_VERSION"),
            "image": file,
            "format": "RGBA8888",
            "size": { "w": out.w, "h": out.h },
            "scale": "1",
            "frameTags": tags,
            "slices": slices
        }
    });
    Ok((out, serde_json::to_string_pretty(&j).map_err(|e| e.to_string())? + "\n"))
}
