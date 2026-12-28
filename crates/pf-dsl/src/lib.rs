//! pix-pipe: sprites and levels as text. [`parse`] reads it, [`print`] writes it.
#![forbid(unsafe_code)]

mod print;
mod stage;

use pf_core::{color, *};
pub use print::{print, rows};
use std::fmt;

/// The language and the results, in short.
pub const SPEC: &str = include_str!("spec.txt");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub line: u32,
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

pub fn err<T>(m: impl Into<String>) -> Result<T, String> {
    Err(m.into())
}

/// No picture needs more, and it keeps memory within bounds.
const MOST: i32 = 1024;
const MOST_PIXELS: usize = 1 << 26;
const MOST_CELLS: i32 = 1 << 18;

/// Where the next row goes.
#[derive(Default)]
enum To {
    #[default]
    Nothing,
    Cel {
        sprite: usize,
        frame: usize,
        layer: usize,
        x: i32,
        y: i32,
        /// A whole picture: the rows must have its size.
        whole: bool,
        start: i32,
    },
    Map(usize),
    /// The rows of a mistaken line are not worth a message each.
    Skip,
}

#[derive(Default)]
struct Parser {
    p: Project,
    into: To,
    frame: usize,
    layer: Option<usize>,
    /// The sprite that `layer`, `frame` and `tag` belong to.
    now: Option<usize>,
    tiles: Vec<Tile>,
    player: Player,
    errors: Vec<Error>,
    pixels: usize,
    /// A sprite and frame without a layer; the first row makes one.
    pending: Option<(usize, usize)>,
}

pub fn parse(text: &str) -> Result<Project, Vec<Error>> {
    let mut s = Parser { tiles: Map::default_tiles(), ..Default::default() };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut last = 0;
    for (i, l) in text.lines().enumerate() {
        let n = i as u32 + 1;
        last = n;
        let l = l.trim();
        let r = if let Some(row) = l.strip_prefix('|') {
            s.row(row.strip_suffix('|').unwrap_or(row))
        } else {
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            s.end(n);
            s.statement(l, n)
        };
        if let Err(message) = r {
            s.errors.push(Error { line: n, message });
            s.into = To::Skip;
        }
        if s.errors.len() >= 20 {
            break;
        }
    }
    s.end(last + 1);
    s.finish();
    if s.errors.is_empty() { Ok(s.p) } else { Err(s.errors) }
}

fn pair(s: &str) -> Option<(i32, i32)> {
    let (a, b) = s.split_once(',')?;
    Some((a.parse().ok().filter(|v: &i32| v.abs() <= 4096)?, b.parse().ok().filter(|v: &i32| v.abs() <= 4096)?))
}

fn size(s: &str) -> Option<(i32, i32)> {
    let (a, b) = s.split_once('x')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

fn one(s: &str) -> Option<char> {
    let mut c = s.chars();
    c.next().filter(|_| c.next().is_none())
}

fn name(s: &str) -> Result<String, String> {
    if s.chars().all(|c| c.is_alphanumeric() || "_-.".contains(c)) && !s.is_empty() && !s.starts_with('.') {
        Ok(s.into())
    } else {
        err(format!("`{s}` is not a name: use letters, digits, _ and -"))
    }
}

/// The words after a statement, taken one by one.
struct Words<'a> {
    w: Vec<&'a str>,
    i: usize,
}

impl<'a> Words<'a> {
    /// A lone `#` starts a comment, except where it can be a tile.
    fn new(l: &'a str) -> Self {
        let w: Vec<&str> = l.split_whitespace().collect();
        let from = if w.first() == Some(&"tile") { 2 } else { 1 };
        let end = w.iter().enumerate().skip(from).find(|x| *x.1 == "#").map_or(w.len(), |x| x.0);
        Self { w: w[..end].to_vec(), i: 1 }
    }

    fn need(&mut self, what: &str) -> Result<&'a str, String> {
        self.next().ok_or_else(|| format!("{what} is missing"))
    }

    fn get<T>(&mut self, what: &str, f: impl Fn(&str) -> Option<T>) -> Result<T, String> {
        let s = self.need(what)?;
        f(s).ok_or_else(|| format!("`{s}` is not {what}"))
    }

    fn num<T: std::str::FromStr>(&mut self, what: &str) -> Result<T, String> {
        self.get(what, |s| s.parse().ok())
    }
}

impl<'a> Iterator for Words<'a> {
    type Item = &'a str;
    fn next(&mut self) -> Option<&'a str> {
        self.i += 1;
        self.w.get(self.i - 1).copied()
    }
}

impl Parser {
    fn row(&mut self, row: &str) -> Result<(), String> {
        if let Some((sprite, frame)) = self.pending.take() {
            let layer = self.add_layer(sprite, "main")?;
            self.into = To::Cel { sprite, frame, layer, x: 0, y: 0, whole: true, start: 0 };
        }
        match self.into {
            To::Skip => Ok(()),
            To::Nothing => err("this row belongs to nothing: it must follow `sprite`, `frame`, `layer`, `at`, `draw` or `map`"),
            To::Map(m) => {
                let w = row.chars().count() as i32;
                if self.p.maps[m].h == 0 {
                    (self.p.maps[m].tiles, self.p.maps[m].player) = (self.tiles.clone(), self.player);
                    self.p.maps[m].w = w;
                }
                let m = &mut self.p.maps[m];
                if w != m.w || w == 0 {
                    return err(format!("this row has {w} tiles, and the rows above have {}", m.w));
                }
                if w > MOST || (m.h + 1) * w > MOST_CELLS {
                    return err(format!("a map has at most {MOST} tiles each way and {MOST_CELLS} in all"));
                }
                for (x, c) in row.chars().enumerate() {
                    let i = m.tiles.iter().position(|t| t.key == c);
                    let Some(i) = i else {
                        return err(format!("`{c}` at x {x} is not a tile: declare it with `tile {c} solid` or another kind"));
                    };
                    m.cells.push(i as u8);
                }
                m.h += 1;
                Ok(())
            }
            To::Cel { sprite, frame, layer, x, ref mut y, whole, .. } => {
                // A picture before the first `frame` is frame 1.
                self.frame = frame;
                let s = &mut self.p.sprites[sprite];
                let w = row.chars().count() as i32;
                if whole && w != s.w {
                    return err(format!("this row has {w} pixels, and `{}` is {} wide", s.name, s.w));
                }
                if whole && *y >= s.h {
                    return err(format!("one row too many: `{}` is {} high", s.name, s.h));
                }
                if w > MOST {
                    return err("this row is too long");
                }
                for (i, c) in row.chars().enumerate() {
                    if c == ' ' && !whole {
                        continue;
                    }
                    let Some(v) =
                        (if c == '.' { Some(0) } else { self.p.palette.iter().position(|k| k.key == c).map(|i| i as u8 + 1) })
                    else {
                        return err(format!("`{c}` at x {} is not a colour of the palette", x + i as i32));
                    };
                    let at = (x + i as i32, *y);
                    if !s.frames[frame].cels[layer].set(at.0, at.1, v) && v != 0 {
                        s.strays.push(Stray {
                            kind: StrayKind::Lost,
                            layer,
                            frame,
                            x: at.0,
                            y: at.1,
                            rgba: self.p.palette[v as usize - 1].rgba,
                        });
                    }
                }
                *y += 1;
                Ok(())
            }
        }
    }

    /// Rows end where the next statement begins.
    fn end(&mut self, line: u32) {
        if let To::Cel { sprite, y, whole: true, start, .. } = self.into {
            let s = &self.p.sprites[sprite];
            if y > start && y < s.h {
                let message =
                    format!("`{}` is {} high, and the picture above has {y} rows; use `at 0,0` to change a part", s.name, s.h);
                self.errors.push(Error { line: line - 1, message });
            }
        }
        // `player` and `tile` may stand between a map and its rows.
        if !matches!(self.into, To::Map(_)) {
            self.into = To::Nothing;
        }
        self.pending = None;
    }

    fn finish(&mut self) {
        for m in &self.p.maps {
            if m.h == 0 {
                self.errors.push(Error { line: m.line, message: format!("map `{}` has no rows", m.name) });
            }
            for t in &m.tiles {
                let Some(n) = &t.sprite else { continue };
                let used = m.cells.iter().any(|c| m.tiles[*c as usize].key == t.key);
                let message = match self.p.sprites.iter().find(|s| s.name == *n) {
                    None => format!("tile `{}` of map `{}` uses the sprite `{n}`, which does not exist", t.key, m.name),
                    Some(s) if t.auto && s.frames.len() != 16 => {
                        format!(
                            "tile `{}` is `auto`, so `{n}` needs 16 frames and not {}: make them with `{n} | autotile K`",
                            t.key,
                            s.frames.len()
                        )
                    }
                    Some(s) if !t.kind.marker() && (s.w != m.tile as i32 || s.h != m.tile as i32) => {
                        format!(
                            "tile `{}`: `{n}` is {}x{}, and the tiles of map `{}` are {ts}x{ts}",
                            t.key,
                            s.w,
                            s.h,
                            m.name,
                            ts = m.tile
                        )
                    }
                    _ => continue,
                };
                if used {
                    self.errors.push(Error { line: m.line, message });
                }
            }
        }
        // The ground of a map is made of pictures that go on in the next one.
        for t in self.p.maps.iter().flat_map(|m| &m.tiles).filter(|t| !t.kind.marker()) {
            if let Some(s) = self.p.sprites.iter_mut().find(|s| t.sprite.as_ref() == Some(&s.name)) {
                s.tile = true;
            }
        }
    }

    fn sprite(&mut self) -> Result<usize, String> {
        self.now.ok_or_else(|| "there is no `sprite` above this line".into())
    }

    fn budget(&mut self, n: usize) -> Result<(), String> {
        self.pixels += n;
        if self.pixels > MOST_PIXELS { err("these pictures are too large all together") } else { Ok(()) }
    }

    /// Where whole pictures of the current layer and frame go.
    fn target(&mut self, x: i32, y: i32, whole: bool) -> Result<(), String> {
        let sprite = self.sprite()?;
        if self.p.sprites[sprite].layers.is_empty() {
            self.add_layer(sprite, "main")?;
        }
        self.into = To::Cel { sprite, frame: self.frame, layer: self.layer.unwrap_or(0), x, y, whole, start: y };
        Ok(())
    }

    fn add_layer(&mut self, sprite: usize, name: &str) -> Result<usize, String> {
        let s = &mut self.p.sprites[sprite];
        let n = (s.w * s.h) as usize * s.frames.len();
        s.layers.push(name.into());
        for f in &mut s.frames {
            f.cels.push(Grid::new(s.w, s.h));
        }
        self.budget(n)?;
        Ok(self.p.sprites[sprite].layers.len() - 1)
    }

    fn color(&self, s: &str) -> Result<u8, String> {
        one(s).and_then(|c| self.p.place(c)).ok_or_else(|| format!("`{s}` is not a colour of the palette"))
    }

    fn add_color(&mut self, key: char, rgba: Rgba) -> Result<(), String> {
        if key == '.' || key.is_whitespace() || key == '|' {
            return err(format!("`{key}` cannot stand for a colour"));
        }
        if let Some(c) = self.p.palette.iter_mut().find(|c| c.key == key) {
            c.rgba = rgba;
            return Ok(());
        }
        if self.p.palette.len() == 255 {
            return err("a palette has at most 255 colours");
        }
        self.p.palette.push(Color { key, rgba });
        Ok(())
    }

    fn statement(&mut self, l: &str, line: u32) -> Result<(), String> {
        let mut w = Words::new(l);
        let what = w.w[0];
        // `NAME | stage` works on a sprite that exists.
        if w.w.get(1) == Some(&"|") {
            return self.pipe(what, l.split_once('|').map_or("", |x| x.1));
        }
        match what {
            "palette" => {
                let mut any = false;
                for s in w.by_ref() {
                    any = true;
                    if let Some(p) = color::PALETTES.iter().find(|p| p.0 == s) {
                        for (k, h) in keys().zip(p.1.split(' ')) {
                            self.add_color(k, color::parse_hex(&format!("#{h}")).unwrap_or_default())?;
                        }
                        continue;
                    }
                    let mut c = s.chars();
                    let (Some(k), Some('='), Some(rgba)) = (c.next(), c.next(), color::parse_hex(c.as_str())) else {
                        let known: Vec<_> = color::PALETTES.iter().map(|p| p.0).collect();
                        return err(format!(
                            "`{s}` is not a colour like k=#1a1c2c, and not one of the palettes {}",
                            known.join(", ")
                        ));
                    };
                    self.add_color(k, rgba)?;
                }
                if any { Ok(()) } else { err("which colours?") }
            }
            "ramp" => {
                let keys = w.need("a list of colours, from dark to light")?;
                if let Some(base) = w.next() {
                    let base = color::parse_hex(base).ok_or_else(|| format!("`{base}` is not a colour like #b13e53"))?;
                    for (k, c) in keys.chars().zip(color::ramp(base, keys.chars().count())) {
                        self.add_color(k, c)?;
                    }
                }
                let r = keys.chars().map(|k| self.color(&k.to_string())).collect::<Result<Vec<u8>, _>>()?;
                if r.len() < 2 {
                    return err("a ramp needs two colours or more");
                }
                self.p.ramps.push(r);
                self.ended(w)
            }
            "sprite" => {
                let name = name(w.need("a name")?)?;
                if self.p.sprite(&name).is_some() {
                    return err(format!("there is a sprite `{name}` already"));
                }
                let second = w.need("a size like 16x16")?;
                self.layer = None;
                self.frame = 0;
                if second == "=" {
                    let from = w.need("the sprite to copy")?;
                    let mut s =
                        self.p.sprite(from).cloned().ok_or_else(|| format!("there is no sprite `{from}` above this line"))?;
                    self.budget(s.frames.len() * s.layers.len() * (s.w * s.h) as usize)?;
                    (s.name, s.line) = (name.clone(), line);
                    self.p.sprites.push(s);
                    self.now = Some(self.p.sprites.len() - 1);
                    return match w.next() {
                        None => Ok(()),
                        Some("|") => self.pipe(&name, l.split_once('|').map_or("", |x| x.1)),
                        Some(x) => err(format!("`{x}` is not expected here")),
                    };
                }
                let (sw, sh) = size(second)
                    .filter(|(a, b)| (1..=MOST).contains(a) && (1..=MOST).contains(b))
                    .ok_or_else(|| format!("`{second}` is not a size like 16x16, of at most {MOST}x{MOST}"))?;
                let mut s = Sprite {
                    name,
                    w: sw,
                    h: sh,
                    pivot: None,
                    layers: vec![],
                    frames: vec![Frame { ms: 100, pivot: None, cels: vec![] }],
                    tags: vec![],
                    strays: vec![],
                    tile: false,
                    line,
                };
                while let Some(x) = w.next() {
                    match x {
                        "pivot" => s.pivot = Some(w.get("a point like 8,15", pair)?),
                        "tile" => s.tile = true,
                        x => return err(format!("`{x}` is not expected here; a sprite can have `pivot X,Y` and `tile`")),
                    }
                }
                self.p.sprites.push(s);
                self.now = Some(self.p.sprites.len() - 1);
                // The first `frame` statement describes the frame that is there already.
                self.frame = usize::MAX;
                self.start()
            }
            "layer" => {
                let sprite = self.sprite()?;
                let name = name(w.need("a name")?)?;
                self.ended(w)?;
                let i = match self.p.sprites[sprite].layers.iter().position(|l| *l == name) {
                    Some(i) => i,
                    None => self.add_layer(sprite, &name)?,
                };
                self.layer = Some(i);
                self.start()
            }
            "frame" => {
                let sprite = self.sprite()?;
                let s = &mut self.p.sprites[sprite];
                let first = self.frame == usize::MAX;
                let mut f = s.frames.last().cloned().unwrap_or(Frame { ms: 100, pivot: None, cels: vec![] });
                f.pivot = None;
                while let Some(x) = w.next() {
                    match x {
                        "pivot" => f.pivot = Some(w.get("a point like 8,15", pair)?),
                        x => {
                            f.ms =
                                x.parse().ok().filter(|v| *v > 0).ok_or_else(|| format!("`{x}` is not a time in milliseconds"))?
                        }
                    }
                }
                if first {
                    s.frames[0].ms = f.ms;
                    s.frames[0].pivot = f.pivot;
                    self.frame = 0;
                } else {
                    let n = f.cels.len() * (s.w * s.h) as usize;
                    if s.frames.len() >= 1000 {
                        return err("a sprite has at most 1000 frames");
                    }
                    // Things that fell off the frame before are not part of this one.
                    s.frames.push(f);
                    self.frame = s.frames.len() - 1;
                    self.budget(n)?;
                }
                self.layer = None;
                self.start()
            }
            "at" => {
                let (x, y) = w.get("a point like 4,10", pair)?;
                self.ended(w)?;
                self.first();
                self.target(x, y, false)
            }
            "shift" | "flip" | "clear" => {
                let sprite = self.sprite()?;
                self.first();
                let (frame, layer) = (self.frame, self.layer);
                let st = stage::Stage::parse(&w.w, &|s| self.color(s))?;
                stage::apply(&mut self.p, sprite, layer, Some(frame), &st)
            }
            "draw" => {
                let at = w.need("a sprite")?;
                let (n, layer) = at.split_once('/').map_or((at, None), |(a, b)| (a, Some(b)));
                let sprite = self
                    .p
                    .sprites
                    .iter()
                    .position(|s| s.name == n)
                    .ok_or_else(|| format!("there is no sprite `{n}` above this line"))?;
                let s = &self.p.sprites[sprite];
                let layer = match layer {
                    Some(l) => s.layers.iter().position(|x| x == l).ok_or_else(|| format!("`{n}` has no layer `{l}`"))?,
                    None if s.layers.len() > 1 => {
                        return err(format!(
                            "`{n}` has several layers: write `draw {n}/LAYER`, with one of {}",
                            s.layers.join(", ")
                        ));
                    }
                    None => 0,
                };
                let frame: usize = w.num("the number of a frame, from 1")?;
                if frame == 0 || frame > s.frames.len() {
                    return err(format!("`{n}` has the frames 1 to {}", s.frames.len()));
                }
                let mut at = None;
                if let Some(x) = w.next() {
                    if x != "at" {
                        return err(format!("`{x}` is not expected here"));
                    }
                    at = Some(w.get("a point like 4,10", pair)?);
                }
                (self.now, self.frame, self.layer) = (Some(sprite), frame - 1, Some(layer));
                self.target(at.map_or(0, |a| a.0), at.map_or(0, |a| a.1), at.is_none())
            }
            "tag" => {
                let sprite = self.sprite()?;
                let name = name(w.need("a name")?)?;
                let s = &self.p.sprites[sprite];
                let r = w.need("frames like 1-4")?;
                let (a, b) = r.split_once('-').unwrap_or((r, r));
                let (Ok(a), Ok(b)) = (a.parse::<usize>(), b.parse::<usize>()) else {
                    return err(format!("`{r}` is not a range of frames like 1-4"));
                };
                if a == 0 || b < a || b > s.frames.len() {
                    return err(format!("`{r}` is not within the {} frames above this line", s.frames.len()));
                }
                let mut t = Tag { name, from: a - 1, to: b - 1, play: Play::Forward, once: false, air: false };
                for x in w {
                    match x {
                        "reverse" => t.play = Play::Reverse,
                        "pingpong" => t.play = Play::Pingpong,
                        "once" => t.once = true,
                        "air" => t.air = true,
                        x => return err(format!("`{x}` is not expected here; a tag can be reverse, pingpong, once and air")),
                    }
                }
                self.p.sprites[sprite].tags.push(t);
                Ok(())
            }
            "map" => {
                let name = name(w.need("a name")?)?;
                if self.p.maps.iter().any(|m| m.name == name) {
                    return err(format!("there is a map `{name}` already"));
                }
                let mut tile = 16;
                if let Some(x) = w.next() {
                    if x != "tile" {
                        return err(format!(
                            "`{x}` is not expected here; a map can have `tile 16`, the size of a tile in pixels"
                        ));
                    }
                    tile = w.get("a size in pixels, up to 256", |s| s.parse().ok().filter(|v| (1..=256).contains(v)))?;
                }
                self.ended(w)?;
                self.p.maps.push(Map { name, w: 0, h: 0, tile, cells: vec![], tiles: vec![], player: self.player, line });
                self.into = To::Map(self.p.maps.len() - 1);
                self.now = None;
                Ok(())
            }
            "player" => {
                let mut p = Player::default();
                while let Some(x) = w.next() {
                    let small = |s: &str| s.parse().ok().filter(|v| *v <= 32);
                    match x {
                        "jump" => p.jump_height_tiles = w.get("a height in tiles, up to 32", small)?,
                        "gap" => p.max_gap_tiles = w.get("a width in tiles, up to 32", small)?,
                        "drop" => p.drop = true,
                        "double" => p.double = true,
                        "wall" => p.wall = true,
                        s => {
                            let (a, b) =
                                size(s).filter(|(a, b)| (1..=16).contains(a) && (1..=16).contains(b)).ok_or_else(|| {
                                    format!("`{s}` is not expected here; write `player 1x2 jump 3 gap 4`, in tiles")
                                })?;
                            (p.collider_w, p.collider_h) = (a as u8, b as u8);
                        }
                    }
                }
                self.player = p;
                Ok(())
            }
            "tile" => {
                let key = w.get("one character", one)?;
                if key == '|' || key.is_whitespace() {
                    return err(format!("`{key}` cannot stand for a tile"));
                }
                let kind = w.get("a kind: air, solid, oneway, hazard, ladder, spawn, goal or item", Kind::parse)?;
                let sprite = w.next().map(name).transpose()?;
                let auto = match w.next() {
                    None => false,
                    Some("auto") => true,
                    Some(x) => return err(format!("`{x}` is not expected here")),
                };
                self.ended(w)?;
                let t = Tile { key, kind, sprite, auto };
                match self.tiles.iter().position(|x| x.key == key) {
                    Some(i) => self.tiles[i] = t,
                    None if self.tiles.len() == 255 => return err("there are at most 255 kinds of tiles"),
                    None => self.tiles.push(t),
                }
                Ok(())
            }
            x => err(format!(
                "`{x}` is not a statement; there are palette, ramp, sprite, layer, frame, at, shift, flip, clear, tag, draw, map, player, tile and `NAME | stage`"
            )),
        }
    }

    fn ended(&self, mut w: Words) -> Result<(), String> {
        w.next().map_or(Ok(()), |x| err(format!("`{x}` is not expected here")))
    }

    /// Drawing before the first `frame` draws in frame 1.
    fn first(&mut self) {
        if self.frame == usize::MAX {
            self.frame = 0;
        }
    }

    /// Rows may follow a `sprite`, `frame` or `layer`; they are the whole picture.
    fn start(&mut self) -> Result<(), String> {
        let sprite = self.sprite()?;
        // Until there are rows, no layer is made: a `layer` may follow.
        let frame = if self.frame == usize::MAX { 0 } else { self.frame };
        if self.p.sprites[sprite].layers.is_empty() {
            self.into = To::Nothing;
            self.pending = Some((sprite, frame));
            return Ok(());
        }
        self.into = To::Cel { sprite, frame, layer: self.layer.unwrap_or(0), x: 0, y: 0, whole: true, start: 0 };
        Ok(())
    }

    fn pipe(&mut self, target: &str, stages: &str) -> Result<(), String> {
        let (n, layer) = target.split_once('/').map_or((target, None), |(a, b)| (a, Some(b)));
        let sprite =
            self.p.sprites.iter().position(|s| s.name == n).ok_or_else(|| format!("there is no sprite `{n}` above this line"))?;
        let layer = match layer {
            None => None,
            Some(l) => Some(
                self.p.sprites[sprite].layers.iter().position(|x| x == l).ok_or_else(|| format!("`{n}` has no layer `{l}`"))?,
            ),
        };
        for s in stages.split('|') {
            let words: Vec<&str> = s.split_whitespace().take_while(|w| *w != "#").collect();
            if words.is_empty() {
                return err("a stage is missing after `|`");
            }
            let st = stage::Stage::parse(&words, &|s| self.color(s))?;
            if matches!(st, stage::Stage::Autotile(_)) {
                self.budget(15 * (self.p.sprites[sprite].w * self.p.sprites[sprite].h) as usize)?;
            }
            stage::apply(&mut self.p, sprite, layer, None, &st)?;
        }
        self.now = Some(sprite);
        self.frame = self.p.sprites[sprite].frames.len() - 1;
        self.layer = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(s: &str) -> Project {
        parse(s).unwrap_or_else(|e| panic!("{e:?}"))
    }

    fn pic(s: &str, sprite: &str, frame: usize) -> String {
        let p = ok(s);
        rows(&p, &p.sprite(sprite).unwrap().flat(frame - 1)).replace('|', "").trim().replace('\n', " ")
    }

    fn fails(s: &str, line: u32, part: &str) {
        let e = parse(s).unwrap_err();
        assert!(e.iter().any(|e| e.line == line && e.message.contains(part)), "{e:?}");
    }

    const PAL: &str = "palette a=#ff0000 b=#00ff00 c=#0000ff\n";

    #[test]
    fn frames_and_layers() {
        let s = format!(
            "{PAL}sprite s 3x2 pivot 1,1\nlayer low\n|aaa\n|...\nlayer top\n|.b.\n|.b.\nframe 50\nshift 0,1\nframe 70\nlayer top\n|c..\n|c..\ntag t 1-3 pingpong once\n"
        );
        // The first `frame` only describes the frame that is there, so there are two.
        let s = s.replace("layer low\n|aaa", "frame 40\nlayer low\n|aaa");
        assert_eq!(pic(&s, "s", 1), "aba .b.");
        assert_eq!(pic(&s, "s", 2), "... aba");
        assert_eq!(pic(&s, "s", 3), "c.. caa");
        let p = ok(&s);
        assert_eq!(p.sprites[0].frames.iter().map(|f| f.ms).collect::<Vec<_>>(), [40, 50, 70]);
        assert!(p.sprites[0].tags[0].once && p.sprites[0].tags[0].play == Play::Pingpong);
        // The lower half of `top` fell off in frame 2.
        assert_eq!(
            p.sprites[0].strays.iter().map(|x| (x.kind, x.layer, x.frame, x.x, x.y)).collect::<Vec<_>>(),
            [(StrayKind::Lost, 1, 1, 1, 2)]
        );
    }

    #[test]
    fn drawing_a_part() {
        let s = format!("{PAL}sprite s 4x3\n|aaaa\n|aaaa\n|aaaa\nframe 100\nat 1,1\n|b \n|.b\n");
        assert_eq!(pic(&s, "s", 2), "aaaa abaa a.ba");
        let s = s + "draw s 1 at 3,0\n|c\n";
        assert_eq!(pic(&s, "s", 1), "aaac aaaa aaaa");
        assert_eq!(pic(&s, "s", 2), "aaaa abaa a.ba");
    }

    #[test]
    fn pipes() {
        let s = |r: &str, st: &str| format!("{PAL}ramp ab\nsprite s 5x{}\n{r}s | {st}\n", r.lines().count());
        assert_eq!(pic(&s("|ab...\n", "mirror x"), "s", 1), "ab.ba");
        assert_eq!(pic(&s("|ab...\n", "flip x"), "s", 1), "...ba");
        assert_eq!(pic(&s("|.....\n|..a..\n|.....\n", "outline c"), "s", 1), "..c.. .cac. ..c..");
        assert_eq!(pic(&s("|ab...\n", "replace a c | shift 1,0"), "s", 1), ".cb..");
        // Light from the left: the light colour b is on the left.
        assert_eq!(pic(&s("|aaaa.\n", "shade a light l"), "s", 1), "bbaa.");
        let g = pic(&s("|aaaaa\n|aaaaa\n|aaaaa\n|aaaaa\n|aaaaa\n|aaaaa\n|aaaaa\n|aaaaa\n", "dither a b b"), "s", 1);
        let n: Vec<usize> = g.split(' ').map(|r| r.matches('b').count()).collect();
        assert!(n[0] == 0 && n[7] == 5 && n[2] + n[3] < n[4] + n[5], "{n:?}");
    }

    #[test]
    fn autotiles() {
        let s = format!(
            "{PAL}sprite g 4x4 tile\n|aaaa\n|aaaa\n|aaaa\n|aaaa\ng | autotile bc\nmap m tile 4\ntile # solid g auto\n|.#.\n|###\n"
        );
        assert_eq!(pic(&s, "g", 16), "aaaa aaaa aaaa aaaa");
        // Only the upper side is open.
        assert_eq!(pic(&s, "g", 15), "bbbb cccc aaaa aaaa");
        let p = ok(&s);
        assert_eq!((p.maps[0].mask(1, 0), p.maps[0].mask(0, 1)), (1 + 4, 2 + 4 + 8));
    }

    #[test]
    fn printing_and_reading_gives_the_same() {
        let s = format!(
            "{PAL}ramp abc\nsprite s 3x2 pivot 1,1\nframe 90\nlayer low\n|aaa\n|...\nlayer top\n|.b.\n|.b.\nframe 50 pivot 0,0\nshift 1,0\ntag t 1-2 reverse air\nsprite u 2x2 tile\n|aa\n|aa\nmap m tile 2\nplayer 1x2 jump 2 gap 3 drop\ntile x solid u\n|@.G\n|xxx\n"
        );
        let mut p = ok(&s);
        let q = ok(&print(&p));
        for (a, b) in p.sprites.iter_mut().zip(&q.sprites) {
            (a.line, a.strays) = (b.line, vec![]);
        }
        p.maps[0].line = q.maps[0].line;
        assert_eq!(p, q);
    }

    #[test]
    fn mistakes_say_where_they_are() {
        fails("sprite s 2x2\n|..\n", 2, "2 high");
        fails("sprite s 2x2\n|...\n|..\n", 2, "3 pixels");
        fails("sprite s 2x1\n|.z\n", 2, "`z` at x 1");
        fails("palette a=#12\n", 1, "not a colour");
        fails("sprite s 1x1\n|.\ntag t 1-2\n", 3, "within the 1 frames");
        fails("map m\n|..\n|...\n", 3, "3 tiles");
        fails("map m\n|.?\n", 2, "declare it");
        fails("map m\ntile # solid no\n|#\n", 1, "does not exist");
        fails("sprite s 1x1\n|.\nmap m tile 16\ntile # solid s\n|#\n", 3, "16x16");
        fails("|..\n", 1, "belongs to nothing");
        fails("sprit s 1x1\n", 1, "not a statement");
        fails("palette a=#111111\nsprite s 1x1\n|a\ns | outlin a\n", 4, "not a stage");
        fails("sprite s 99999x99999\n", 1, "not a size");
    }

    #[test]
    fn nothing_makes_it_panic() {
        // Every beginning of a valid file, and the file with each line left out.
        let s = include_str!("../../../examples/hero.pix");
        for i in 0..s.len() {
            if s.is_char_boundary(i) {
                let _ = parse(&s[..i]);
            }
        }
        let l: Vec<&str> = s.lines().collect();
        for i in 0..l.len() {
            let _ = parse(&[&l[..i], &l[i + 1..]].concat().join("\n"));
        }
    }
}
