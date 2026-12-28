//! Sprites, animations and tilemaps. Every other part of pixforge reads or makes a [`Project`].
#![forbid(unsafe_code)]

pub mod color;

use serde::Serialize;

pub type Rgba = [u8; 4];

/// A colour of the palette and the character that stands for it in a grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Color {
    pub key: char,
    pub rgba: Rgba,
}

/// Palette places, row by row. Place 0 is transparent, `n` is `palette[n - 1]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    pub w: i32,
    pub h: i32,
    pub data: Vec<u8>,
}

impl Grid {
    pub fn new(w: i32, h: i32) -> Self {
        Self { w, h, data: vec![0; (w * h) as usize] }
    }

    pub fn has(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.w && y < self.h
    }

    /// Outside of the grid everything is transparent.
    pub fn get(&self, x: i32, y: i32) -> u8 {
        if self.has(x, y) { self.data[(y * self.w + x) as usize] } else { 0 }
    }

    /// False when the point lies outside, so that the caller can tell what was cut off.
    pub fn set(&mut self, x: i32, y: i32, v: u8) -> bool {
        let ok = self.has(x, y);
        if ok {
            self.data[(y * self.w + x) as usize] = v;
        }
        ok
    }

    pub fn points(&self) -> impl Iterator<Item = (i32, i32, u8)> + '_ {
        self.data.iter().enumerate().map(|(i, v)| (i as i32 % self.w, i as i32 / self.w, *v))
    }

    /// The smallest box around everything that is not transparent: x, y, width, height.
    pub fn bounds(&self) -> Option<(i32, i32, i32, i32)> {
        let mut b: Option<(i32, i32, i32, i32)> = None;
        for (x, y, _) in self.points().filter(|p| p.2 != 0) {
            b = Some(b.map_or((x, y, x, y), |(a, c, d, e)| (a.min(x), c.min(y), d.max(x), e.max(y))));
        }
        b.map(|(a, c, d, e)| (a, c, d - a + 1, e - c + 1))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub ms: u16,
    /// Where this frame is held, when it differs from the sprite's own.
    pub pivot: Option<(i32, i32)>,
    /// One grid for each layer of the sprite.
    pub cels: Vec<Grid>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Play {
    #[default]
    Forward,
    Reverse,
    Pingpong,
}

/// A named part of the frames; `from` and `to` count from 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    pub from: usize,
    pub to: usize,
    pub play: Play,
    /// Plays one time and stops, so the last frame need not lead back to the first.
    pub once: bool,
    /// The feet leave the ground, as in a jump.
    pub air: bool,
}

/// Something about one pixel that a grid of palette places cannot hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stray {
    pub kind: StrayKind,
    pub layer: usize,
    pub frame: usize,
    pub x: i32,
    pub y: i32,
    pub rgba: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum StrayKind {
    /// Fell off the edge of the picture.
    Lost,
    /// A colour that is not in the palette.
    Color,
    /// Neither solid nor empty.
    Alpha,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sprite {
    pub name: String,
    pub w: i32,
    pub h: i32,
    pub pivot: Option<(i32, i32)>,
    /// From the bottom to the top.
    pub layers: Vec<String>,
    pub frames: Vec<Frame>,
    pub tags: Vec<Tag>,
    pub strays: Vec<Stray>,
    /// Fills its whole space on purpose, as map tiles do.
    pub tile: bool,
    pub line: u32,
}

impl Sprite {
    /// All layers of a frame, as they look on top of each other.
    pub fn flat(&self, frame: usize) -> Grid {
        let mut g = Grid::new(self.w, self.h);
        for c in &self.frames[frame].cels {
            for (o, v) in g.data.iter_mut().zip(&c.data) {
                if *v != 0 {
                    *o = *v;
                }
            }
        }
        g
    }

    pub fn pivot_of(&self, frame: usize) -> Option<(i32, i32)> {
        self.frames[frame].pivot.or(self.pivot)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Air,
    Solid,
    /// Holds the player from above, lets it through from below.
    Oneway,
    /// Ends the attempt.
    Hazard,
    Ladder,
    Spawn,
    Goal,
    /// Something that the player should be able to get.
    Item,
}

impl Kind {
    pub const ALL: [(&'static str, Kind); 8] = [
        ("air", Kind::Air),
        ("solid", Kind::Solid),
        ("oneway", Kind::Oneway),
        ("hazard", Kind::Hazard),
        ("ladder", Kind::Ladder),
        ("spawn", Kind::Spawn),
        ("goal", Kind::Goal),
        ("item", Kind::Item),
    ];

    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|k| k.1 == self).map_or("air", |k| k.0)
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Self::ALL.iter().find(|k| k.0 == s).map(|k| k.1)
    }

    /// Things in the level, and not a part of the ground.
    pub fn marker(self) -> bool {
        matches!(self, Kind::Spawn | Kind::Goal | Kind::Item)
    }
}

/// What a character of a map means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    pub key: char,
    pub kind: Kind,
    pub sprite: Option<String>,
    /// Takes the frame of the sprite that fits to the same tiles around it.
    pub auto: bool,
}

/// What the player can do, in tiles.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Player {
    pub collider_w: u8,
    pub collider_h: u8,
    /// The highest step that it can jump onto.
    pub jump_height_tiles: u8,
    /// The widest hole that it can jump over, from and to the same height.
    pub max_gap_tiles: u8,
    /// Can let itself fall through a oneway tile.
    pub drop: bool,
    /// Can jump once more in the air, until it stands again.
    pub double: bool,
    /// Can jump away from a wall in the air, and from the same side only after a wall on the other side or the ground.
    pub wall: bool,
}

impl Default for Player {
    fn default() -> Self {
        Self { collider_w: 1, collider_h: 1, jump_height_tiles: 3, max_gap_tiles: 4, drop: false, double: false, wall: false }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Map {
    pub name: String,
    pub w: i32,
    pub h: i32,
    /// Pixels on each side of a tile.
    pub tile: u16,
    /// Places in `tiles`, row by row.
    pub cells: Vec<u8>,
    pub tiles: Vec<Tile>,
    pub player: Player,
    pub line: u32,
}

impl Map {
    pub fn at(&self, x: i32, y: i32) -> &Tile {
        &self.tiles[self.cells[(y * self.w + x) as usize] as usize]
    }

    pub fn kind(&self, x: i32, y: i32) -> Kind {
        self.at(x, y).kind
    }

    /// Which frame of an autotile fits here: up is 1, right 2, down 4, left 8, for each side where the same tile goes on.
    /// The edge of the map counts as the same tile.
    pub fn mask(&self, x: i32, y: i32) -> usize {
        let me = self.at(x, y).key;
        let same = |x: i32, y: i32| x < 0 || y < 0 || x >= self.w || y >= self.h || self.at(x, y).key == me;
        [(0, -1), (1, 0), (0, 1), (-1, 0)].iter().enumerate().filter(|(_, d)| same(x + d.0, y + d.1)).map(|(i, _)| 1 << i).sum()
    }

    /// The frame of its sprite that a tile shows here.
    pub fn frame(&self, x: i32, y: i32, s: &Sprite) -> usize {
        if self.at(x, y).auto { self.mask(x, y).min(s.frames.len() - 1) } else { 0 }
    }

    /// The characters that mean something without being declared.
    pub fn default_tiles() -> Vec<Tile> {
        [
            ('.', Kind::Air),
            ('#', Kind::Solid),
            ('=', Kind::Oneway),
            ('^', Kind::Hazard),
            ('H', Kind::Ladder),
            ('@', Kind::Spawn),
            ('G', Kind::Goal),
            ('*', Kind::Item),
        ]
        .map(|(key, kind)| Tile { key, kind, sprite: None, auto: false })
        .into()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Project {
    pub palette: Vec<Color>,
    /// Places in the palette from dark to light.
    pub ramps: Vec<Vec<u8>>,
    pub sprites: Vec<Sprite>,
    pub maps: Vec<Map>,
    /// What the file had that pixforge does not keep.
    pub notes: Vec<String>,
}

impl Project {
    pub fn sprite(&self, name: &str) -> Option<&Sprite> {
        self.sprites.iter().find(|s| s.name == name)
    }

    pub fn rgba(&self, v: u8) -> Rgba {
        if v == 0 { [0; 4] } else { self.palette[v as usize - 1].rgba }
    }

    pub fn key(&self, v: u8) -> char {
        if v == 0 { '.' } else { self.palette[v as usize - 1].key }
    }

    pub fn place(&self, key: char) -> Option<u8> {
        if key == '.' { Some(0) } else { self.palette.iter().position(|c| c.key == key).map(|i| i as u8 + 1) }
    }
}

/// Characters for the colours of a palette that has none, in this order.
pub fn keys() -> impl Iterator<Item = char> {
    ('0'..='9').chain('a'..='z').chain('A'..='Z').chain('\u{c0}'..='\u{17f}')
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Error,
    Warning,
    Info,
}

/// One mistake, with the place where it is. `x` and `y` count from 0, `frame` from 1, as Aseprite shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Finding {
    pub code: &'static str,
    pub level: Level,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub sprite: String,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub map: String,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub layer: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<usize>,
    pub x: i32,
    pub y: i32,
    /// All places, when there is more than one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub at: Vec<(i32, i32)>,
    pub message: String,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub fix: String,
}

impl Finding {
    pub fn new(code: &'static str, level: Level, message: impl Into<String>, fix: impl Into<String>) -> Self {
        Self {
            code,
            level,
            sprite: String::new(),
            map: String::new(),
            layer: String::new(),
            frame: None,
            x: 0,
            y: 0,
            at: vec![],
            message: message.into(),
            fix: fix.into(),
        }
    }

    /// The first point is the place, and more than one are listed, up to 32.
    pub fn points(mut self, mut l: Vec<(i32, i32)>) -> Self {
        if let Some(p) = l.first() {
            (self.x, self.y) = *p;
        }
        l.truncate(32);
        if l.len() > 1 {
            self.at = l;
        }
        self
    }
}
