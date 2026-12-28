//! What a pipe can do to the pictures of a sprite.
use crate::err;
use pf_core::*;

pub enum Stage {
    Outline(u8),
    Mirror { down: bool },
    Flip { down: bool },
    Shift(i32, i32),
    Clear,
    Shade { color: u8, from: (i32, i32), dither: bool },
    Dither { a: u8, b: u8, to: (i32, i32) },
    Replace(u8, u8),
    Autotile(Vec<u8>),
}

fn direction(s: &str) -> Option<(i32, i32)> {
    let mut d = (0, 0);
    for c in s.chars() {
        match c {
            't' => d.1 = -1,
            'b' => d.1 = 1,
            'l' => d.0 = -1,
            'r' => d.0 = 1,
            _ => return None,
        }
    }
    (d != (0, 0)).then_some(d)
}

impl Stage {
    pub fn parse(w: &[&str], color: &dyn Fn(&str) -> Result<u8, String>) -> Result<Stage, String> {
        let arg = |i: usize, what: &str| w.get(i).copied().ok_or_else(|| format!("`{}` needs {what}", w[0]));
        let axis = |i: usize| match arg(i, "x or y")? {
            "x" => Ok(false),
            "y" => Ok(true),
            s => err(format!("`{s}` is not x or y")),
        };
        let dir = |i: usize| {
            arg(i, "a side: t, b, l, r, or two of them, such as tl")
                .and_then(|s| direction(s).ok_or_else(|| format!("`{s}` is not a side: t, b, l, r, or two of them, such as tl")))
        };
        let (st, used) = match w[0] {
            "outline" => (Stage::Outline(color(arg(1, "a colour")?)?), 2),
            "mirror" => (Stage::Mirror { down: axis(1)? }, 2),
            "flip" => (Stage::Flip { down: axis(1)? }, 2),
            "shift" => {
                let (x, y) = crate::pair(arg(1, "a distance like 0,-1")?).ok_or("`shift` needs a distance like 0,-1")?;
                (Stage::Shift(x, y), 2)
            }
            "clear" => (Stage::Clear, 1),
            "shade" => {
                let mut i = 2;
                let mut from = (-1, -1);
                if w.get(i) == Some(&"light") {
                    from = dir(i + 1)?;
                    i += 2;
                }
                let dither = w.get(i) == Some(&"dither");
                (Stage::Shade { color: color(arg(1, "a colour of a ramp")?)?, from, dither }, i + dither as usize)
            }
            "dither" => (Stage::Dither { a: color(arg(1, "two colours")?)?, b: color(arg(2, "two colours")?)?, to: dir(3)? }, 4),
            "replace" => (Stage::Replace(color(arg(1, "two colours")?)?, color(arg(2, "two colours")?)?), 3),
            "autotile" => {
                let l =
                    arg(1, "colours, from the edge inwards")?.chars().map(|c| color(&c.to_string())).collect::<Result<_, _>>()?;
                (Stage::Autotile(l), 2)
            }
            s => {
                return err(format!(
                    "`{s}` is not a stage; there are outline, mirror, flip, shift, clear, shade, dither, replace and autotile"
                ));
            }
        };
        match w.get(used) {
            Some(x) => err(format!("`{x}` is not expected after `{}`", w[..used].join(" "))),
            None => Ok(st),
        }
    }
}

/// A 4x4 Bayer matrix: how far along a gradient each pixel turns to the second colour, in sixteenths.
const BAYER: [[i32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

fn threshold(x: i32, y: i32) -> f32 {
    (BAYER[y.rem_euclid(4) as usize][x.rem_euclid(4) as usize] as f32 + 0.5) / 16.0
}

pub fn apply(p: &mut Project, sprite: usize, layer: Option<usize>, frame: Option<usize>, st: &Stage) -> Result<(), String> {
    let palette: Vec<Rgba> = p.palette.iter().map(|c| c.rgba).collect();
    let ramps = &p.ramps;
    let s = &mut p.sprites[sprite];
    if s.layers.is_empty() {
        return err(format!("`{}` has no picture yet", s.name));
    }
    let frames: Vec<usize> = frame.map_or((0..s.frames.len()).collect(), |f| vec![f]);
    let layers: Vec<usize> = layer.map_or((0..s.layers.len()).collect(), |l| vec![l]);

    if let Stage::Autotile(colors) = st {
        if s.frames.len() != 1 {
            return err(format!("`autotile` makes 16 frames out of one, and `{}` has {}", s.name, s.frames.len()));
        }
        s.tile = true;
        let base = s.frames[0].clone();
        s.frames = (0..16).map(|mask| edges(&base, layer.unwrap_or(layers.len() - 1), mask, colors)).collect();
        return Ok(());
    }

    // The outline of a sprite with several layers goes around all of them, on a layer below.
    let below = matches!(st, Stage::Outline(_)) && layers.len() > 1;
    if below {
        if s.layers.iter().any(|l| l == "outline") {
            return err(format!("`{}` has an outline already", s.name));
        }
        s.layers.insert(0, "outline".into());
        for f in &mut s.frames {
            f.cels.insert(0, Grid::new(s.w, s.h));
        }
        for x in &mut s.strays {
            x.layer += 1;
        }
    }
    let layers = if below { vec![0] } else { layers };

    for &f in &frames {
        for &l in &layers {
            let old = if below { s.flat(f) } else { s.frames[f].cels[l].clone() };
            let mut new = if below { Grid::new(s.w, s.h) } else { old.clone() };
            let mut lost: Vec<(i32, i32, u8)> = vec![];
            let mut put = |g: &mut Grid, x: i32, y: i32, v: u8| {
                if !g.set(x, y, v) && v != 0 && !lost.contains(&(x, y, v)) {
                    lost.push((x, y, v));
                }
            };
            match st {
                Stage::Outline(color) => {
                    for (x, y, _) in old.points().filter(|q| q.2 != 0) {
                        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                            if old.get(x + dx, y + dy) == 0 {
                                put(&mut new, x + dx, y + dy, *color);
                            }
                        }
                    }
                }
                Stage::Mirror { down } => {
                    for (x, y, v) in old.points() {
                        if *down && y < old.h / 2 {
                            new.set(x, old.h - 1 - y, v);
                        } else if !*down && x < old.w / 2 {
                            new.set(old.w - 1 - x, y, v);
                        }
                    }
                }
                Stage::Flip { down } => {
                    for (x, y, v) in old.points() {
                        if *down {
                            new.set(x, old.h - 1 - y, v)
                        } else {
                            new.set(old.w - 1 - x, y, v)
                        };
                    }
                }
                Stage::Shift(dx, dy) => {
                    new = Grid::new(s.w, s.h);
                    for (x, y, v) in old.points() {
                        put(&mut new, x + dx, y + dy, v);
                    }
                }
                Stage::Clear => new = Grid::new(s.w, s.h),
                Stage::Replace(a, b) => {
                    for v in new.data.iter_mut().filter(|v| *v == a) {
                        *v = *b;
                    }
                }
                Stage::Shade { color, from, dither } => {
                    let ramp = ramps
                        .iter()
                        .find(|r| r.contains(color))
                        .ok_or("`shade` needs a colour of a ramp: declare it with `ramp`, from dark to light")?;
                    shade(&old, &mut new, ramp, *color, *from, *dither);
                }
                Stage::Dither { a, b, to } => {
                    // Along the direction from side to side of the part that has the first colour.
                    let along = |x: i32, y: i32| x * to.0 + y * to.1;
                    let l: Vec<(i32, i32)> = old.points().filter(|q| q.2 == *a).map(|q| (q.0, q.1)).collect();
                    let lo = l.iter().map(|q| along(q.0, q.1)).min().unwrap_or(0);
                    let hi = l.iter().map(|q| along(q.0, q.1)).max().unwrap_or(0);
                    for (x, y) in l {
                        let t = (along(x, y) - lo) as f32 / (hi - lo).max(1) as f32;
                        if t > threshold(x, y) {
                            new.set(x, y, *b);
                        }
                    }
                }
                Stage::Autotile(_) => {}
            }
            s.frames[f].cels[l] = new;
            for (x, y, v) in lost {
                s.strays.push(Stray { kind: StrayKind::Lost, layer: l, frame: f, x, y, rgba: palette[v as usize - 1] });
            }
        }
    }
    // Turning a sprite turns the points that belong to it.
    if frame.is_none() && layer.is_none() {
        let turn = |q: (i32, i32)| match st {
            Stage::Flip { down: false } => (s.w - 1 - q.0, q.1),
            Stage::Flip { down: true } => (q.0, s.h - 1 - q.1),
            Stage::Shift(dx, dy) => (q.0 + dx, q.1 + dy),
            _ => q,
        };
        s.pivot = s.pivot.map(turn);
        for f in &mut s.frames {
            f.pivot = f.pivot.map(turn);
        }
    }
    Ok(())
}

/// Gives every connected part of one colour the colours of its ramp, from the side of the light to the other one.
fn shade(old: &Grid, new: &mut Grid, ramp: &[u8], color: u8, from: (i32, i32), dither: bool) {
    let inside = |x: i32, y: i32| old.get(x, y) == color;
    // How many pixels of the part lie in a direction. Diagonal light looks along both sides.
    let depth = |x: i32, y: i32, d: (i32, i32)| {
        let walk = |dx: i32, dy: i32| {
            let mut n = 0;
            while (dx, dy) != (0, 0) && inside(x + dx * (n + 1), y + dy * (n + 1)) {
                n += 1;
            }
            n
        };
        match d {
            (0, dy) => walk(0, dy),
            (dx, 0) => walk(dx, 0),
            (dx, dy) => walk(dx, 0) + walk(0, dy),
        }
    };
    let top = (ramp.len() - 1) as f32;
    for (x, y, v) in old.points() {
        if v != color {
            continue;
        }
        let (lit, dark) = (depth(x, y, from) as f32, depth(x, y, (-from.0, -from.1)) as f32);
        // 1 at the light, 0 at the far side.
        let t = (dark + 0.5) / (lit + dark + 1.0) * top;
        let i = if dither { t.floor() + if t.fract() > threshold(x, y) { 1.0 } else { 0.0 } } else { t.round() };
        new.set(x, y, ramp[(i as usize).min(ramp.len() - 1)]);
    }
}

/// One of the 16 tiles: the sides whose bit is missing in `mask` are open and get the colours, from the edge inwards.
fn edges(base: &Frame, layer: usize, mask: usize, colors: &[u8]) -> Frame {
    let mut f = base.clone();
    let g = &mut f.cels[layer];
    for y in 0..g.h {
        for x in 0..g.w {
            let far = [y, g.w - 1 - x, g.h - 1 - y, x];
            let d = far.iter().enumerate().filter(|(i, _)| mask & (1 << i) == 0).map(|(_, d)| *d).min();
            if let Some(c) = d.and_then(|d| colors.get(d as usize)) {
                g.set(x, y, *c);
            }
        }
    }
    f
}
