//! `.aseprite` files, both ways.
use crate::{clean, tileset};
use aseprite::{
    AsepriteFile, BlendMode, CelKind, Color as AseColor, ColorMode, LayerKind, LayerOptions, LoopDirection, Pixels, Slice,
    SliceKey, Tileset, TilesetData, TilesetFlags, UserData,
};
use pf_core::*;

fn text(s: String) -> UserData {
    UserData { text: Some(s), ..Default::default() }
}

fn bytes(f: &AsepriteFile) -> Result<Vec<u8>, String> {
    let mut out = vec![];
    f.write_to(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// An indexed sprite: layers, frames, tags, the pivot as a slice, and the characters of the colours as their names.
pub fn write_sprite(p: &Project, s: &Sprite) -> Result<Vec<u8>, String> {
    let fail = |e: aseprite::AsepriteError| e.to_string();
    let mut f = AsepriteFile::new(s.w as u16, s.h as u16, ColorMode::Indexed);
    f.set_transparent_index(0);
    let clear = AseColor { r: 0, g: 0, b: 0, a: 0, name: None };
    let color = |c: &Color| AseColor { r: c.rgba[0], g: c.rgba[1], b: c.rgba[2], a: 255, name: Some(c.key.to_string()) };
    f.set_palette(&std::iter::once(clear).chain(p.palette.iter().map(color)).collect::<Vec<_>>()).map_err(fail)?;
    let ramps: Vec<String> = p.ramps.iter().map(|r| r.iter().map(|v| p.key(*v)).collect()).collect();
    let ramps = if ramps.is_empty() { String::new() } else { format!(" ramps:{}", ramps.join(",")) };
    f.set_sprite_user_data(text(format!("pixforge{}{ramps}", if s.tile { " tile" } else { "" })));
    let layers: Vec<_> = s.layers.iter().map(|l| f.add_layer_with(l, LayerOptions::default())).collect();
    for fr in &s.frames {
        f.add_frame(fr.ms);
    }
    for (i, fr) in s.frames.iter().enumerate() {
        for (l, g) in fr.cels.iter().enumerate() {
            let Some((x, y, w, h)) = g.bounds() else { continue };
            // The same picture as before is a link, as when it is copied in the timeline.
            if i > 0 && s.frames[i - 1].cels[l] == *g {
                let mut from = i - 1;
                while from > 0 && s.frames[from - 1].cels[l] == *g {
                    from -= 1;
                }
                f.set_linked_cel(layers[l], i, from).map_err(fail)?;
                continue;
            }
            let data = (y..y + h).flat_map(|y| (x..x + w).map(move |x| g.get(x, y))).collect();
            let px = Pixels::new(data, w as u16, h as u16, ColorMode::Indexed).map_err(fail)?;
            f.set_cel(layers[l], i, px, x as i16, y as i16).map_err(fail)?;
        }
    }
    for t in &s.tags {
        let d = match t.play {
            Play::Forward => LoopDirection::Forward,
            Play::Reverse => LoopDirection::Reverse,
            Play::Pingpong => LoopDirection::PingPong,
        };
        let i = f.add_tag_with(&t.name, t.from..=t.to, d, t.once as u16).map_err(fail)?;
        if t.air {
            f.set_tag_user_data(i, text("air".into()));
        }
    }
    if s.pivot.is_some() || s.frames.iter().any(|f| f.pivot.is_some()) {
        let mut keys: Vec<SliceKey> = vec![];
        for i in 0..s.frames.len() {
            let pivot = Some(s.pivot_of(i).unwrap_or_default());
            if keys.last().is_none_or(|k| k.pivot != pivot) {
                keys.push(SliceKey {
                    frame: i as u32,
                    x: 0,
                    y: 0,
                    width: s.w as u32,
                    height: s.h as u32,
                    nine_patch: None,
                    pivot,
                });
            }
        }
        f.add_slice(Slice { name: "pivot".into(), keys, has_nine_patch: false, has_pivot: true, user_data: None });
    }
    bytes(&f)
}

/// A map as a picture with a tilemap layer, and the things in it as layers above.
pub fn write_map(p: &Project, m: &Map) -> Result<Vec<u8>, String> {
    let fail = |e: aseprite::AsepriteError| e.to_string();
    let n = m.tile as i32;
    let (w, h) = (m.w * n, m.h * n);
    if w > 65535 || h > 65535 {
        return Err("this map is too large for an .aseprite file".into());
    }
    let ts = tileset(p, m);
    let mut f = AsepriteFile::new(w as u16, h as u16, ColorMode::Rgba);
    // The first tile is the empty one.
    let mut pixels = vec![0; (n * n * 4) as usize];
    ts.tiles.iter().for_each(|t| pixels.extend(&t.data));
    f.add_tileset(Tileset {
        id: 0,
        flags: TilesetFlags(2 | 4),
        name: m.name.clone(),
        tile_count: ts.tiles.len() as u32 + 1,
        tile_width: m.tile,
        tile_height: m.tile,
        base_index: 1,
        data: TilesetData::Embedded { pixels, original_compressed: None },
        user_data: None,
        // Some readers stop at notes on tiles, so there are none.
        tile_user_data: vec![],
    });
    let layer = f.add_tilemap_layer("tiles", 0);
    f.add_frame(100);
    let cells = ts.cells.iter().map(|c| c.map_or(0, |i| i as u32 + 1)).collect();
    f.set_tilemap_cel(layer, 0, cells, m.w as u16, m.h as u16, 0, 0).map_err(fail)?;
    for kind in [Kind::Item, Kind::Goal, Kind::Spawn] {
        let mut i = crate::image::Image::new(w, h);
        let mut any = false;
        for y in 0..m.h {
            for x in 0..m.w {
                if m.kind(x, y) == kind {
                    crate::view::marker(&mut i, p, m, x, y, 1);
                    any = true;
                }
            }
        }
        if any {
            let l = f.add_layer(kind.name());
            f.set_cel(l, 0, Pixels::new(i.data, w as u16, h as u16, ColorMode::Rgba).map_err(fail)?, 0, 0).map_err(fail)?;
        }
    }
    bytes(&f)
}

/// Collects colours, and remembers the pixels that no palette place can stand for.
struct Reader {
    palette: Vec<Color>,
    strays: Vec<Stray>,
}

impl Reader {
    fn color(&mut self, c: Rgba, layer: usize, frame: usize, x: i32, y: i32) -> u8 {
        let mut stray = |kind| self.strays.push(Stray { kind, layer, frame, x, y, rgba: c });
        if c[3] == 0 {
            return 0;
        }
        if c[3] != 255 {
            stray(StrayKind::Alpha);
        }
        let solid = [c[0], c[1], c[2], 255];
        if let Some(i) = self.palette.iter().position(|p| p.rgba == solid) {
            return i as u8 + 1;
        }
        if c[3] == 255 {
            stray(StrayKind::Color);
        }
        // Closest, so that the picture stays as it is as far as possible.
        let far = |p: &Color| (0..3).map(|i| (p.rgba[i] as i32 - c[i] as i32).pow(2)).sum::<i32>();
        if self.palette.len() < 255 {
            let key = keys().find(|k| self.palette.iter().all(|p| p.key != *k)).unwrap_or('?');
            self.palette.push(Color { key, rgba: solid });
            return self.palette.len() as u8;
        }
        self.palette.iter().enumerate().min_by_key(|p| far(p.1)).map_or(0, |p| p.0 as u8 + 1)
    }
}

/// What `read` leaves out of this file, in words.
fn left_out(f: &AsepriteFile, seen: &dyn Fn(usize) -> bool) -> Vec<String> {
    let mut o = vec![];
    let mut say = |what: &str, l: Vec<&str>| {
        if !l.is_empty() {
            o.push(format!("{what}: {}", l.join(", ").replace(char::is_control, " ")));
        }
    };
    let layers = |want: &dyn Fn(usize) -> bool| -> Vec<&str> {
        (0..f.layers().len()).filter(|i| want(*i)).map(|i| f.layers()[i].name.as_str()).collect()
    };
    let pale = |i: usize| {
        f.layer_ref(i).is_some_and(|l| (0..f.frames().len()).any(|n| f.resolve_cel(l, n).is_some_and(|c| c.opacity != 255)))
    };
    let group = |i: usize| matches!(f.layers()[i].kind, LayerKind::Group);
    say("hidden layers are left out", layers(&|i| !group(i) && !seen(i)));
    say("groups are left out, their layers are kept", layers(&|i| group(i) && seen(i)));
    say("opacity is ignored on the layers", layers(&|i| !group(i) && seen(i) && (f.layers()[i].opacity != 255 || pale(i))));
    say(
        "blend modes are ignored on the layers",
        layers(&|i| !group(i) && seen(i) && f.layers()[i].blend_mode != BlendMode::Normal),
    );
    let pivot = f.slices().iter().find(|s| s.has_pivot && s.name == "pivot").or(f.slices().iter().find(|s| s.has_pivot));
    let other = |s: &&Slice| pivot.is_none_or(|p| !std::ptr::eq(p, *s));
    say("slices are left out", f.slices().iter().filter(other).map(|s| s.name.as_str()).collect());
    o
}

/// Reads a sprite. Layers that are not visible are left out.
pub fn read(data: &[u8], name: &str) -> Result<Project, String> {
    let f = AsepriteFile::from_reader(data).map_err(|e| format!("this .aseprite file cannot be read: {e}"))?;
    let mode = f.color_mode();
    let clear = f.transparent_index();
    let (w, h) = (f.width() as i32, f.height() as i32);
    if w == 0 || h == 0 || w > 1024 || h > 1024 {
        return Err(format!("this sprite is {w}x{h}, and pixforge takes up to 1024x1024"));
    }
    let mut r = Reader { palette: vec![], strays: vec![] };
    // Names that pixforge gave the colours, or others in order.
    let mut free = keys();
    let mut place = vec![0u8; f.palette().len()];
    // On a background layer the transparent place shows its colour.
    let hole = !f.layers().iter().any(|l| l.background);
    for (i, c) in f.palette().iter().enumerate() {
        let rgba = [c.r, c.g, c.b, 255];
        if (mode == ColorMode::Indexed && i == clear as usize && hole) || (c.a == 0 && hole) {
            continue;
        }
        if let Some(k) = r.palette.iter().position(|p| p.rgba == rgba) {
            place[i] = k as u8 + 1;
            continue;
        }
        let taken = |k: char| r.palette.iter().any(|p| p.key == k);
        let own = c.name.as_ref().and_then(|n| {
            n.chars().next().filter(|k| n.chars().count() == 1 && !k.is_whitespace() && !".|".contains(*k) && !taken(*k))
        });
        let Some(key) = own.or_else(|| free.find(|k| !taken(*k))) else { break };
        r.palette.push(Color { key, rgba });
        place[i] = r.palette.len() as u8;
        if r.palette.len() == 255 {
            break;
        }
    }
    let note =
        f.sprite_user_data().as_ref().and_then(|u| u.text.clone()).filter(|t| t.starts_with("pixforge")).unwrap_or_default();
    let mut s = Sprite {
        name: clean(name, &[]),
        w,
        h,
        pivot: None,
        layers: vec![],
        frames: f.frames().iter().map(|x| Frame { ms: x.duration_ms.max(1), pivot: None, cels: vec![] }).collect(),
        tags: vec![],
        strays: vec![],
        tile: note.split(' ').any(|t| t == "tile"),
        line: 0,
    };
    if s.frames.is_empty() {
        return Err("this sprite has no frames".into());
    }
    // A layer is seen when all the groups around it are.
    let seen = |mut i: usize| {
        loop {
            let l = &f.layers()[i];
            if !l.visible || l.reference_layer {
                return false;
            }
            match l.parent {
                Some(p) => i = p,
                None => return true,
            }
        }
    };
    for (li, l) in f.layers().iter().enumerate() {
        if matches!(l.kind, LayerKind::Group) || !seen(li) {
            continue;
        }
        let Some(lr) = f.layer_ref(li) else { continue };
        let n = s.layers.len();
        s.layers.push(clean(&l.name, &s.layers));
        for fi in 0..s.frames.len() {
            let mut g = Grid::new(w, h);
            let mut put = |r: &mut Reader, x: i32, y: i32, px: &[u8]| {
                let v = match (mode, px) {
                    (ColorMode::Indexed, [i]) if *i == clear && !l.background => 0,
                    (ColorMode::Indexed, [i]) => place.get(*i as usize).copied().unwrap_or(0),
                    (ColorMode::Grayscale, [v, a]) => r.color([*v, *v, *v, *a], n, fi, x, y),
                    (_, [a, b, c, d]) => r.color([*a, *b, *c, *d], n, fi, x, y),
                    _ => 0,
                };
                if v != 0 && !g.set(x, y, v) {
                    // A cel may reach over the edge of the canvas.
                    let rgba = r.palette[v as usize - 1].rgba;
                    r.strays.retain(|q| (q.layer, q.frame, q.x, q.y) != (n, fi, x, y));
                    r.strays.push(Stray { kind: StrayKind::Lost, layer: n, frame: fi, x, y, rgba });
                }
            };
            let size = mode.bytes_per_pixel();
            match f.resolve_cel(lr, fi).map(|c| &c.kind) {
                Some(CelKind::Raw { pixels, x, y } | CelKind::Compressed { pixels, x, y, .. }) => {
                    for (i, px) in pixels.data.chunks(size).enumerate() {
                        let i = i as i32;
                        put(&mut r, *x as i32 + i % pixels.width as i32, *y as i32 + i / pixels.width as i32, px);
                    }
                }
                Some(CelKind::Tilemap {
                    width,
                    tile_id_bitmask,
                    x_flip_bitmask,
                    y_flip_bitmask,
                    d_flip_bitmask,
                    tiles,
                    x,
                    y,
                    ..
                }) => {
                    let LayerKind::Tilemap { tileset_index } = l.kind else { continue };
                    let Some(t) = f.tilesets().iter().find(|t| t.id == tileset_index) else { continue };
                    let TilesetData::Embedded { pixels, .. } = &t.data else {
                        return Err("the tiles of this file are in another file".into());
                    };
                    let (tw, th) = (t.tile_width as i32, t.tile_height as i32);
                    for (i, v) in tiles.iter().enumerate() {
                        let id = (v & tile_id_bitmask) as usize;
                        let one = (tw * th) as usize * size;
                        let Some(px) = pixels.get(id * one..(id + 1) * one).filter(|_| id != 0 || !t.flags.empty_tile_is_zero())
                        else {
                            continue;
                        };
                        let (cx, cy) = (i as i32 % *width as i32, i as i32 / *width as i32);
                        for (j, q) in px.chunks(size).enumerate() {
                            let (mut a, mut b) = (j as i32 % tw, j as i32 / tw);
                            if v & d_flip_bitmask != 0 {
                                (a, b) = (b, a);
                            }
                            if v & x_flip_bitmask != 0 {
                                a = tw - 1 - a;
                            }
                            if v & y_flip_bitmask != 0 {
                                b = th - 1 - b;
                            }
                            put(&mut r, *x as i32 + cx * tw + a, *y as i32 + cy * th + b, q);
                        }
                    }
                }
                _ => {}
            }
            s.frames[fi].cels.push(g);
        }
    }
    if s.layers.is_empty() {
        s.layers.push("main".into());
        s.frames.iter_mut().for_each(|f| f.cels.push(Grid::new(w, h)));
    }
    for t in f.tags().iter().filter(|t| t.from_frame <= t.to_frame && t.to_frame < s.frames.len()) {
        let play = match t.direction {
            LoopDirection::Reverse => Play::Reverse,
            LoopDirection::PingPong | LoopDirection::PingPongReverse => Play::Pingpong,
            _ => Play::Forward,
        };
        let air = t.user_data.as_ref().is_some_and(|u| u.text.as_deref() == Some("air"));
        s.tags.push(Tag { name: clean(&t.name, &[]), from: t.from_frame, to: t.to_frame, play, once: t.repeat == 1, air });
    }
    let pivots = f.slices().iter().filter(|x| x.has_pivot);
    if let Some(p) = pivots.clone().find(|x| x.name == "pivot").or(pivots.clone().next()) {
        let of = |k: &SliceKey| k.pivot.map(|q| (k.x + q.0, k.y + q.1));
        s.pivot = p.keys.first().and_then(of);
        for (i, fr) in s.frames.iter_mut().enumerate() {
            fr.pivot = p.keys.iter().rfind(|k| k.frame as usize <= i).and_then(of).filter(|q| Some(*q) != s.pivot);
        }
    }
    s.strays = r.strays;
    let mut p = Project { palette: r.palette, notes: left_out(&f, &seen), ..Default::default() };
    if let Some(l) = note.split(' ').find_map(|t| t.strip_prefix("ramps:")) {
        p.ramps = l.split(',').filter_map(|r| r.chars().map(|k| p.place(k)).collect()).collect();
    }
    p.sprites.push(s);
    Ok(p)
}

/// Reads a picture as a sprite of one frame. Its colours in the order they appear are the palette.
pub fn read_png(data: &[u8], name: &str) -> Result<Project, String> {
    let fail = |e: png::DecodingError| format!("this PNG cannot be read: {e}");
    let mut d = png::Decoder::new_with_limits(std::io::Cursor::new(data), png::Limits { bytes: 1 << 26 });
    d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut d = d.read_info().map_err(fail)?;
    let (w, h) = (d.info().width as i32, d.info().height as i32);
    if !(1..=1024).contains(&w) || !(1..=1024).contains(&h) {
        return Err(format!("this picture is {w}x{h}, and pixforge takes up to 1024x1024"));
    }
    let mut buf = vec![0; d.output_buffer_size().ok_or("this PNG is too large")?];
    let info = d.next_frame(&mut buf).map_err(fail)?;
    let size = info.color_type.samples();
    let mut r = Reader { palette: vec![], strays: vec![] };
    let mut g = Grid::new(w, h);
    for (i, px) in buf.chunks(size).enumerate().take((w * h) as usize) {
        let (x, y) = (i as i32 % w, i as i32 / w);
        let c = if let [v, a] = px { [*v, *v, *v, *a] } else { px.try_into().unwrap_or_default() };
        g.set(x, y, r.color(c, 0, 0, x, y));
    }
    // A picture has no palette that a colour could be missing from, unless there are too many.
    let mut notes = vec![];
    if r.palette.len() < 255 {
        r.strays.retain(|s| s.kind != StrayKind::Color);
    } else {
        notes.push("too many colours for pixel art: if an image model made this picture, `snap` reads its real pixels".into());
    }
    let s = Sprite {
        name: clean(name, &[]),
        w,
        h,
        pivot: None,
        layers: vec!["main".into()],
        frames: vec![Frame { ms: 100, pivot: None, cels: vec![g] }],
        tags: vec![],
        strays: r.strays,
        tile: false,
        line: 0,
    };
    Ok(Project { palette: r.palette, sprites: vec![s], notes, ..Default::default() })
}
