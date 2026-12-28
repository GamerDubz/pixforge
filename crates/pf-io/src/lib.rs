//! Files for engines and editors, and pictures to look at.
#![forbid(unsafe_code)]
// The JSON of LDtk is one large literal.
#![recursion_limit = "512"]

pub mod ase;
pub mod atlas;
pub mod font;
pub mod godot;
pub mod image;
pub mod ldtk;
pub mod normal;
pub mod palette;
pub mod tiled;
pub mod view;

use image::Image;
use pf_core::*;

/// The pictures of the tiles that a map uses. Every map format needs the same.
pub struct Tileset {
    /// One picture for each different tile, `size` pixels on each side.
    pub tiles: Vec<Image>,
    pub kinds: Vec<Kind>,
    pub keys: Vec<char>,
    /// For the pictures of an `auto` tile, on which sides the ground goes on: up is 1, right 2, down 4, left 8.
    pub sides: Vec<Option<usize>>,
    /// For each cell of the map the place in `tiles`, if there is anything to see.
    pub cells: Vec<Option<usize>>,
    pub size: i32,
    pub columns: i32,
}

/// A plain colour for things without a picture.
pub fn kind_color(k: Kind) -> Rgba {
    match k {
        Kind::Air => [0, 0, 0, 0],
        Kind::Solid => [92, 101, 115, 255],
        Kind::Oneway => [150, 122, 84, 255],
        Kind::Hazard => [196, 62, 62, 255],
        Kind::Ladder => [176, 141, 72, 255],
        Kind::Spawn => [64, 132, 214, 255],
        Kind::Goal => [58, 160, 88, 255],
        Kind::Item => [226, 178, 52, 255],
    }
}

/// The picture of a tile of a map at one place.
pub fn tile_image(p: &Project, m: &Map, x: i32, y: i32) -> Option<Image> {
    let t = m.at(x, y);
    let n = m.tile as i32;
    if let Some(s) = t.sprite.as_ref().and_then(|s| p.sprite(s)) {
        let mut i = Image::new(s.w, s.h);
        i.grid(p, &s.flat(m.frame(x, y, s)), 0, 0, 1);
        return Some(i);
    }
    if t.kind == Kind::Air {
        return None;
    }
    let (mut i, c) = (Image::new(n, n), kind_color(t.kind));
    match t.kind {
        Kind::Oneway => i.fill(0, 0, n, (n / 4).max(1), c),
        Kind::Hazard => (0..n).for_each(|y| {
            // Two teeth.
            let half = (n / 2).max(1);
            (0..n).filter(|x| (x % half - half / 2).abs() * 2 <= y / 2).for_each(|x| i.put(x, y, c));
        }),
        Kind::Ladder => {
            let w = (n / 8).max(1);
            i.fill(w, 0, w, n, c);
            i.fill(n - 2 * w, 0, w, n, c);
            (0..n).step_by((n / 4).max(1) as usize).for_each(|y| i.fill(w, y, n - 2 * w, w, c));
        }
        _ => i.fill(0, 0, n, n, c),
    }
    Some(i)
}

pub fn tileset(p: &Project, m: &Map) -> Tileset {
    let mut t =
        Tileset { tiles: vec![], kinds: vec![], keys: vec![], sides: vec![], cells: vec![], size: m.tile as i32, columns: 1 };
    for y in 0..m.h {
        for x in 0..m.w {
            let c = m.at(x, y);
            // Who paints on in an editor needs all 16 pictures of a ground, and not only those that this level shows.
            if let Some(s) = c.sprite.as_ref().filter(|_| c.auto && !c.kind.marker()).and_then(|s| p.sprite(s)) {
                let first = t.keys.iter().position(|k| *k == c.key).unwrap_or_else(|| {
                    for f in 0..s.frames.len() {
                        let mut i = Image::new(s.w, s.h);
                        i.grid(p, &s.flat(f), 0, 0, 1);
                        t.tiles.push(i);
                        t.kinds.push(c.kind);
                        t.keys.push(c.key);
                        t.sides.push(Some(f));
                    }
                    t.keys.len() - s.frames.len()
                });
                t.cells.push(Some(first + m.frame(x, y, s)));
                continue;
            }
            let i = if c.kind.marker() { None } else { tile_image(p, m, x, y) };
            t.cells.push(i.map(|i| {
                t.tiles.iter().zip(&t.keys).position(|(a, k)| *k == c.key && *a == i).unwrap_or_else(|| {
                    t.tiles.push(i);
                    t.kinds.push(c.kind);
                    t.keys.push(c.key);
                    t.sides.push(None);
                    t.tiles.len() - 1
                })
            }));
        }
    }
    t.columns = (t.tiles.len() as f64).sqrt().ceil().max(1.0) as i32;
    t
}

impl Tileset {
    /// The grounds that are drawn by what is beside them: their characters, in the order of the pictures.
    pub fn grounds(&self) -> Vec<char> {
        let mut l: Vec<char> = self.keys.iter().zip(&self.sides).filter(|q| q.1.is_some()).map(|q| *q.0).collect();
        l.dedup();
        l
    }

    pub fn image(&self) -> Image {
        let rows = (self.tiles.len() as i32 + self.columns - 1) / self.columns;
        let mut i = Image::new(self.columns * self.size, rows.max(1) * self.size);
        for (n, t) in self.tiles.iter().enumerate() {
            i.image(t, n as i32 % self.columns * self.size, n as i32 / self.columns * self.size);
        }
        i
    }
}

/// Turns any name into one that pix-pipe can write.
pub fn clean(name: &str, taken: &[String]) -> String {
    let mut n: String = name.trim().chars().map(|c| if c.is_alphanumeric() || "_-.".contains(c) { c } else { '_' }).collect();
    if n.is_empty() || n.starts_with('.') {
        n.insert(0, '_');
    }
    let base = n.clone();
    let mut i = 2;
    while taken.contains(&n) {
        n = format!("{base}-{i}");
        i += 1;
    }
    n
}

/// Kinds as other editors may call them.
fn kind_word(s: &str) -> Option<Kind> {
    let s: String = s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    Kind::parse(&s).or(match s.as_str() {
        "wall" | "walls" | "ground" | "block" | "collision" | "collisions" | "collider" => Some(Kind::Solid),
        "platform" | "semisolid" | "jumpthrough" | "onewayplatform" => Some(Kind::Oneway),
        "spike" | "spikes" | "lava" | "death" | "hazards" => Some(Kind::Hazard),
        "ladders" | "vine" => Some(Kind::Ladder),
        "player" | "playerspawn" | "playerstart" | "start" => Some(Kind::Spawn),
        "exit" | "finish" | "end" | "flag" => Some(Kind::Goal),
        "coin" | "key" | "pickup" | "collectible" => Some(Kind::Item),
        _ => None,
    })
}

/// A map from the kinds of its cells, with the usual characters.
fn from_kinds(name: &str, w: i32, h: i32, tile: u16, kinds: &[Kind], player: Player) -> Map {
    let tiles = Map::default_tiles();
    let cells = kinds.iter().map(|k| tiles.iter().position(|t| t.kind == *k).unwrap_or(0) as u8).collect();
    Map { name: clean(name, &[]), w, h, tile, cells, tiles, player, line: 0 }
}
