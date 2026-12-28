//! What the command line, the MCP server and the web page have in common: files in, findings and files out.
//! Nothing here touches the disk, so a caller can look at everything before it writes anything.
#![forbid(unsafe_code)]

pub use pf_core as core;
use pf_core::*;
pub use pf_dsl::{SPEC, print};
use pf_io::{ase, atlas, godot, image::Image, ldtk, normal, palette, tiled, view};
pub use pf_play::Step;
use pf_play::{Verdict, verify};
use serde::{Deserialize, Serialize};

mod report;
mod snap;
mod style;
pub use report::{annotations, sarif};

/// Gives the content of a file that another one refers to.
pub type Find<'a> = &'a dyn Fn(&str) -> Result<String, String>;

#[derive(Clone, Debug, Serialize)]
pub struct About {
    pub name: String,
    pub w: i32,
    pub h: i32,
    pub frames: usize,
    pub layers: Vec<String>,
    pub tags: Vec<String>,
}

/// The result of a check. `ok` is false after an error, and after a warning about a sprite.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    pub ok: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub file: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sprites: Vec<About>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub maps: Vec<Way>,
    pub findings: Vec<Finding>,
    /// What came of inputs that were played.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub replay: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Way {
    pub map: String,
    pub solved: bool,
    pub jumps: usize,
    pub path: Vec<(i32, i32)>,
    pub reached: usize,
    pub places: usize,
    /// What the player cannot do without: `drop`, `double`, `wall`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<&'static str>,
}

impl Report {
    fn settle(&mut self) {
        self.findings.sort_by_key(|f| f.level);
        self.ok = self.findings.iter().all(|f| f.level == Level::Info || (f.level == Level::Warning && f.sprite.is_empty()));
    }

    pub fn errors(&self) -> usize {
        self.findings.iter().filter(|f| f.level == Level::Error).count()
    }

    pub fn warnings(&self) -> usize {
        self.findings.iter().filter(|f| f.level == Level::Warning).count()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum What {
    Sprites,
    Maps,
    All,
}

pub fn check(p: &Project, what: What) -> Report {
    let mut r = Report { notes: p.notes.clone(), ..Default::default() };
    if what != What::Maps {
        for s in &p.sprites {
            r.findings.extend(pf_lint::lint(p, s));
            r.sprites.push(About {
                name: s.name.clone(),
                w: s.w,
                h: s.h,
                frames: s.frames.len(),
                layers: s.layers.clone(),
                tags: s.tags.iter().map(|t| t.name.clone()).collect(),
            });
        }
    }
    if what != What::Sprites {
        for m in &p.maps {
            let Verdict { map, solved, jumps, path, reached, places, needs, findings, .. } = verify(m);
            r.findings.extend(findings);
            r.maps.push(Way { map, solved, jumps, path, reached, places, needs });
        }
    }
    r.settle();
    r
}

/// Adds to the report where the sprites do not fit to those of `like`, and what their style is.
pub fn style(p: &Project, like: &Project, r: &mut Report) -> Result<(), String> {
    let (findings, notes) = style::style(p, like)?;
    r.findings.extend(findings);
    r.notes.extend(notes);
    r.settle();
    Ok(())
}

/// What the player presses on one way through a level, for a person or an agent to repeat.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Replay {
    #[serde(default)]
    pub map: String,
    /// How to read the steps.
    #[serde(default)]
    pub about: String,
    pub steps: Vec<Step>,
}

pub fn inputs(m: &Map) -> Result<Replay, String> {
    let about = "Each step holds its keys and lets all go at its end; `at` is where the lower left tile of the player is after \
                 every tick, the time to cross one tile. A step with `jump` that begins on the ground is a new jump, and the \
                 jump rises for as long as the key is held. `drop` lets go of a ladder or falls through a one-way platform. `again` lets \
                 go of the jump key and presses it anew in the air, for a second jump or a jump off a wall.";
    Ok(Replay { map: m.name.clone(), about: about.into(), steps: pf_play::inputs(m)? })
}

/// Plays inputs, as `inputs` gives them, and adds to the report whether they reach the goal.
pub fn replay(p: &Project, json: &str, k: &Pick, r: &mut Report) -> Result<(), String> {
    let q: Replay = serde_json::from_str(json).map_err(|e| format!("these are not inputs: {e}"))?;
    let named = k.map.clone().or(Some(q.map).filter(|n| !n.is_empty() && p.maps.len() > 1));
    let m = map(p, &Pick { map: named, ..Default::default() }, "")?;
    r.replay = match pf_play::replay(m, &q.steps) {
        Ok(n) => format!("the inputs reach the goal of {} in {n} ticks", m.name),
        Err(e) => {
            r.ok = false;
            format!("the inputs do not work on {}: {e}", m.name)
        }
    };
    Ok(())
}

pub fn text(source: &str) -> Result<Project, String> {
    pf_dsl::parse(source).map_err(|l| l.iter().map(|e| format!("line {}: {}", e.line, e.message)).collect::<Vec<_>>().join("\n"))
}

/// `1x2 jump 3 gap 4 [drop]`, as after `player` in pix-pipe.
pub fn player(s: &str) -> Result<Player, String> {
    let one = s.lines().next().unwrap_or("");
    let p = pf_dsl::parse(&format!("map m tile 16\nplayer {one}\n|."))
        .map_err(|l| l.first().map_or(String::new(), |e| e.message.clone()))?;
    Ok(p.maps[0].player)
}

/// Reads any file that pixforge knows, by its ending and content.
pub fn load(name: &str, data: &[u8], player: Option<Player>, find: Find) -> Result<Project, String> {
    let low = name.to_lowercase();
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = file.split('.').next().unwrap_or(file);
    if low.ends_with(".aseprite") || low.ends_with(".ase") || data.get(4..6) == Some(&[0xe0, 0xa5]) {
        return ase::read(data, stem);
    }
    if data.starts_with(b"\x89PNG") {
        return ase::read_png(data, stem);
    }
    let t = String::from_utf8_lossy(data);
    if [".hex", ".gpl", ".pal"].iter().any(|e| low.ends_with(e)) {
        return palette::read(&t);
    }
    let maps = |maps| Project { maps, ..Default::default() };
    if low.ends_with(".ldtk") {
        return ldtk::read(&t, player).map(maps);
    }
    if low.ends_with(".tmj") || low.ends_with(".json") {
        return tiled::read(&t, stem, player, find).map(|m| maps(vec![m]));
    }
    if low.ends_with(".tmx") {
        return Err("this is the XML format of Tiled: export the map as JSON (.tmj)".into());
    }
    let mut p = text(&t)?;
    if let Some(q) = player {
        p.maps.iter_mut().for_each(|m| m.player = q);
    }
    Ok(p)
}

/// Reads the real pixels of a picture that only looks like pixel art. `how` is `auto`, or how many pixels tall the figure is.
pub fn snap(name: &str, data: &[u8], how: &str, colors: Option<usize>) -> Result<Project, String> {
    let height = match how.trim() {
        "auto" => None,
        n => Some(
            n.parse()
                .ok()
                .filter(|n| (4..=1024).contains(n))
                .ok_or("`snap` is auto, or the height of the figure in pixels, from 4 to 1024")?,
        ),
    };
    let colors = colors.unwrap_or(32);
    if !(2..=255).contains(&colors) {
        return Err("`colors` is a number from 2 to 255".into());
    }
    if !data.starts_with(b"\x89PNG") {
        return Err("`snap` reads .png pictures only".into());
    }
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    snap::snap(data, file.split('.').next().unwrap_or(file), height, colors)
}

/// Marks every pixel whose colour is not in another palette.
pub fn limit(p: &mut Project, allowed: &Project) {
    let bad: Vec<bool> =
        std::iter::once(false).chain(p.palette.iter().map(|c| allowed.palette.iter().all(|a| a.rgba != c.rgba))).collect();
    let palette = p.palette.clone();
    for s in &mut p.sprites {
        for (frame, f) in s.frames.iter().enumerate() {
            for (layer, g) in f.cels.iter().enumerate() {
                for (x, y, v) in g.points().filter(|q| bad[q.2 as usize]) {
                    s.strays.push(Stray { kind: StrayKind::Color, layer, frame, x, y, rgba: palette[v as usize - 1].rgba });
                }
            }
        }
    }
}

/// Which part of a project is wanted.
#[derive(Clone, Debug, Default)]
pub struct Pick {
    pub sprite: Option<String>,
    pub map: Option<String>,
    pub tag: Option<String>,
    pub scale: Option<i32>,
    /// Also a normal map for each picture that a game shows.
    pub normals: bool,
}

fn names<'a>(l: impl Iterator<Item = &'a String>) -> String {
    l.cloned().collect::<Vec<_>>().join(", ")
}

/// The one that was asked for, or that has the name of the file, or the only one there is.
fn sprite<'a>(p: &'a Project, k: &Pick, stem: &str) -> Result<&'a Sprite, String> {
    if let Some(n) = &k.sprite {
        return p
            .sprite(n)
            .ok_or_else(|| format!("there is no sprite `{n}`; there is {}", names(p.sprites.iter().map(|s| &s.name))));
    }
    // Tiles are parts of a map and seldom what is meant.
    let mut l = p.sprites.iter().filter(|s| !s.tile);
    match (p.sprite(stem), l.next(), l.next()) {
        (Some(s), ..) | (None, Some(s), None) => Ok(s),
        _ if p.sprites.len() == 1 => Ok(&p.sprites[0]),
        (_, None, _) => Err("there is no sprite in this file".into()),
        _ => Err(format!("which sprite? Name the file like it, or use --sprite: {}", names(p.sprites.iter().map(|s| &s.name)))),
    }
}

fn map<'a>(p: &'a Project, k: &Pick, stem: &str) -> Result<&'a Map, String> {
    let named = |n: &str| p.maps.iter().find(|m| m.name == n);
    if let Some(n) = &k.map {
        return named(n).ok_or_else(|| format!("there is no map `{n}`; there is {}", names(p.maps.iter().map(|m| &m.name))));
    }
    match (named(stem), &p.maps[..]) {
        (Some(m), _) | (None, [m]) => Ok(m),
        (_, []) => Err("there is no map in this file".into()),
        _ => Err(format!("which map? Name the file like it, or use --map: {}", names(p.maps.iter().map(|m| &m.name)))),
    }
}

/// Sprites for a sheet: the one asked for, or all; tiles only when there is nothing else.
fn many<'a>(p: &'a Project, k: &Pick) -> Result<Vec<&'a Sprite>, String> {
    if k.sprite.is_some() {
        return Ok(vec![sprite(p, k, "")?]);
    }
    if p.sprites.is_empty() {
        return Err("there is no sprite in this file".into());
    }
    Ok(p.sprites.iter().collect())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// All frames, with what was found.
    Sheet,
    Onion,
    /// All frames with lines between the pixels and numbers at the edges, to name a pixel by its place.
    Grid,
    /// The first frame large, as a shape, and at its real size on light and dark ground.
    Look,
    /// The map with the way to the goal.
    Map,
}

pub fn render(p: &Project, v: View, k: &Pick) -> Result<Image, String> {
    match v {
        View::Sheet => {
            let l = many(p, k)?;
            let found: Vec<Finding> = l.iter().flat_map(|s| pf_lint::lint(p, s)).collect();
            view::sheet(p, &l, &found, k.scale)
        }
        View::Grid => {
            let mut l = many(p, k)?;
            if l.iter().any(|s| !s.tile) && k.sprite.is_none() {
                l.retain(|s| !s.tile);
            }
            view::grid(p, &l, k.scale)
        }
        View::Look => {
            let mut l = many(p, k)?;
            if l.iter().any(|s| !s.tile) && k.sprite.is_none() {
                l.retain(|s| !s.tile);
            }
            view::look(p, &l, k.scale)
        }
        View::Onion => {
            let moving: Vec<&Sprite> =
                many(p, k)?.into_iter().filter(|s| k.sprite.is_some() || (s.frames.len() > 1 && !s.tile)).collect();
            if moving.is_empty() {
                return Err("no sprite here has more than one frame".into());
            }
            view::onion(p, &moving, k.scale)
        }
        View::Map => {
            let m = map(p, k, "")?;
            let r = verify(m);
            view::map(p, m, &r.way, &r.findings, k.scale)
        }
    }
}

/// A sprite next to the picture that it is meant to look like.
pub fn beside(p: &Project, reference: &[u8], k: &Pick) -> Result<Image, String> {
    view::beside(p, sprite(p, k, "")?, &Image::from_png(reference)?, k.scale)
}

/// The view that shows most of what is in a project.
pub fn usual(p: &Project, k: &Pick) -> View {
    if k.sprite.is_none() && !p.maps.is_empty() && (k.map.is_some() || p.sprites.iter().all(|s| s.tile)) {
        View::Map
    } else {
        View::Sheet
    }
}

pub fn gif(p: &Project, k: &Pick, stem: &str) -> Result<Vec<u8>, String> {
    view::animation(p, sprite(p, k, stem)?, k.tag.as_deref(), k.scale)
}

pub type File = (String, Vec<u8>);

/// Everything that has to be written for one name: the file, and those that belong to it.
///
/// `.png` is the atlas with its `.json`; `.sheet.png`, `.look.png`, `.onion.png`, `.grid.png` and `.map.png` are pictures to look at.
pub fn export(p: &Project, name: &str, k: &Pick) -> Result<Vec<File>, String> {
    let cut = name.rfind(['/', '\\']).map_or(0, |i| i + 1);
    let (dir, file) = name.split_at(cut);
    if file.is_empty() {
        return everything(p, dir, k);
    }
    let low = file.to_lowercase();
    let stem = file.split('.').next().unwrap_or("");
    let ends = |e: &str| low.ends_with(e);
    let one = |b: Vec<u8>| Ok(vec![(name.to_string(), b)]);
    let picture = |v: View| render(p, v, k).and_then(|i| i.png()).and_then(one);
    if stem.is_empty() {
        return Err(format!("`{name}` has no name before its ending"));
    }
    let looks = [".sheet.png", ".look.png", ".onion.png", ".grid.png", ".map.png"].iter().any(|e| ends(e));
    if k.normals && (looks || ![".png", ".tmj", ".ldtk", ".tres", ".tscn"].iter().any(|e| ends(e))) {
        return Err(format!("`{name}` cannot have normals: they go with .png, .tmj, .ldtk, .tres, .tscn and a folder/"));
    }
    if [".hex", ".gpl", ".pal"].iter().any(|e| ends(e)) {
        return one(palette::write(p, stem, &low)?.into_bytes());
    }
    if ends(".pix") {
        return one(print(p).into_bytes());
    }
    if ends(".aseprite") || ends(".ase") {
        // A map is meant when it is asked for, when it has this name, or when there is nothing else.
        let is_map = k.map.is_some()
            || (k.sprite.is_none()
                && p.sprite(stem).is_none()
                && (p.maps.iter().any(|m| m.name == stem) || p.sprites.is_empty()));
        return one(if is_map { ase::write_map(p, map(p, k, stem)?)? } else { ase::write_sprite(p, sprite(p, k, stem)?)? });
    }
    if ends(".inputs.json") {
        let r = inputs(map(p, k, stem)?)?;
        return one((serde_json::to_string(&r).map_err(|e| e.to_string())? + "\n").into_bytes());
    }
    if ends(".replay.gif") || ends(".gif") && k.map.is_some() {
        let m = map(p, k, stem)?;
        let l = pf_play::inputs(m)?;
        let ticks: Vec<_> = l.iter().flat_map(|s| s.at.iter().map(|q| (s.hold.join(" "), *q))).collect();
        return one(view::replay(p, m, &ticks, k.scale)?);
    }
    if ends(".gif") {
        return one(gif(p, k, stem)?);
    }
    if ends(".sheet.png") {
        return picture(View::Sheet);
    }
    if ends(".look.png") {
        return picture(View::Look);
    }
    if ends(".onion.png") {
        return picture(View::Onion);
    }
    if ends(".grid.png") {
        return picture(View::Grid);
    }
    if ends(".map.png") {
        return picture(View::Map);
    }
    let base = &name[..name.len() - file.len() + file.rfind('.').unwrap_or(0)];
    if ends(".png") {
        let l = if k.sprite.is_some() {
            many(p, k)?
        } else {
            p.sprites.iter().filter(|s| !s.tile || p.sprites.iter().all(|s| s.tile)).collect()
        };
        let (i, j) = atlas::atlas(p, &l, file)?;
        let mut o = vec![(name.into(), i.png()?), (format!("{base}.json"), j.into_bytes())];
        if k.normals {
            o.push((normal::name(&format!("{base}.png")), normal::packed(p, &l)?.png()?));
        }
        return Ok(o);
    }
    if ends(".tmj") || ends(".ldtk") {
        let m = map(p, k, stem)?;
        let tiles = format!("{base}-tiles.png");
        let short = &tiles[cut..];
        let (j, i) = if ends(".tmj") { tiled::write(p, m, short)? } else { ldtk::write(p, m, short)? };
        let mut o = vec![(name.into(), j.into_bytes()), (tiles.clone(), i.png()?)];
        if k.normals {
            o.push((normal::name(&tiles), normal::tiles(p, m, &pf_io::tileset(p, m)).png()?));
        }
        return Ok(o);
    }
    let godot = |(text, pictures): godot::Files| {
        let mut o = vec![(name.to_string(), text.into_bytes())];
        for (n, i) in pictures {
            o.push((format!("{dir}{n}"), i.png()?));
        }
        Ok(o)
    };
    if ends(".tres") {
        return godot(godot::sprite(p, sprite(p, k, stem)?, &format!("{}-frames.png", &base[cut..]), k.normals)?);
    }
    if ends(".tscn") {
        let (tiles, things) = (format!("{}-tiles.png", &base[cut..]), format!("{}-things.png", &base[cut..]));
        return godot(godot::level(p, map(p, k, stem)?, &tiles, &things, k.normals)?);
    }
    Err(format!(
        "cannot write `{name}`: the name must end in .aseprite, .png, .gif, .tmj, .ldtk, .tres, .tscn, .inputs.json, .hex, .gpl, .pal or .pix"
    ))
}

fn everything(p: &Project, dir: &str, k: &Pick) -> Result<Vec<File>, String> {
    let mut out: Vec<File> = vec![];
    let mut add = |name: String, k: Pick| -> Result<(), String> {
        for f in export(p, &format!("{dir}{name}"), &k)? {
            if out.iter().all(|o| o.0 != f.0) {
                out.push(f);
            }
        }
        Ok(())
    };
    for s in &p.sprites {
        let one = Pick { sprite: Some(s.name.clone()), scale: k.scale, ..Default::default() };
        add(format!("{}.aseprite", s.name), one.clone())?;
        if s.frames.len() > 1 && !s.tile {
            for t in &s.tags {
                add(format!("{}-{}.gif", s.name, t.name), Pick { tag: Some(t.name.clone()), ..one.clone() })?;
            }
            if s.tags.is_empty() {
                add(format!("{}.gif", s.name), one)?;
            }
        }
    }
    if !p.sprites.is_empty() {
        add("atlas.png".into(), Pick { normals: k.normals, ..Default::default() })?;
    }
    for m in &p.maps {
        for e in ["tmj", "ldtk"] {
            add(format!("{}.{e}", m.name), Pick { map: Some(m.name.clone()), normals: k.normals, ..Default::default() })?;
        }
    }
    Ok(out)
}

/// The findings as text for people.
pub fn report_text(r: &Report) -> String {
    use std::fmt::Write;
    let mut o = String::new();
    for f in &r.findings {
        let level = match f.level {
            Level::Error => "ERROR",
            Level::Warning => "warn ",
            Level::Info => "info ",
        };
        let mut place = if f.sprite.is_empty() { f.map.clone() } else { f.sprite.clone() };
        if !f.layer.is_empty() {
            let _ = write!(place, "/{}", f.layer);
        }
        if let Some(n) = f.frame {
            let _ = write!(place, " frame {n}");
        }
        let _ = writeln!(o, "{level} {place} ({}, {}): {} [{}]", f.x, f.y, f.message, f.code);
        if !f.fix.is_empty() {
            let _ = writeln!(o, "      fix: {}", f.fix);
        }
    }
    for x in &r.notes {
        let _ = writeln!(o, "note: {x}");
    }
    let n = |k: usize, w: &str| format!("{k} {w}{}", if k == 1 { "" } else { "s" });
    for w in &r.maps {
        let way = if w.solved {
            format!("the goal can be reached with {}", n(w.jumps, "jump"))
        } else {
            "the goal cannot be reached".into()
        };
        let named = |n: &&str| match *n {
            "double" => "the second jump",
            "wall" => "wall jumps",
            _ => "falling through platforms",
        };
        let way = if w.needs.is_empty() {
            way
        } else {
            format!("{way}, not without {}", w.needs.iter().map(named).collect::<Vec<_>>().join(" and "))
        };
        let _ = writeln!(o, "map {}: {way}; the player gets to {} of {}", w.map, w.reached, n(w.places, "place"));
    }
    if !r.replay.is_empty() {
        let _ = writeln!(o, "{}", r.replay);
    }
    if !r.sprites.is_empty() {
        let _ = write!(o, "{}, ", n(r.sprites.len(), "sprite"));
    }
    let _ = writeln!(o, "{}, {}", n(r.errors(), "error"), n(r.warnings(), "warning"));
    o
}
