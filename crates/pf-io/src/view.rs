//! Pictures to look at: contact sheets, onion skins, animated GIFs and maps with what was found in them.
use crate::{font, image::Image, kind_color, tile_image};
use pf_core::*;

const PAPER: Rgba = [250, 250, 249, 255];
const INK: Rgba = [44, 50, 60, 255];
const DIM: Rgba = [122, 130, 142, 255];
const RED: Rgba = [217, 48, 37, 255];
const AMBER: Rgba = [214, 137, 16, 255];
const BLUE: Rgba = [38, 104, 214, 255];
/// The board behind sprites shows which pixels are empty.
const BOARD: [Rgba; 2] = [[232, 233, 236, 255], [220, 222, 226, 255]];
const MOST_PIXELS: i64 = 1 << 25;

/// A scale that makes small sprites easy to see and keeps large ones on a screen.
fn scale(want: Option<i32>, side: i32) -> i32 {
    want.unwrap_or((192 / side.max(1)).clamp(1, 12)).clamp(1, 32)
}

fn new(w: i32, h: i32) -> Result<Image, String> {
    if w as i64 * h as i64 > MOST_PIXELS {
        return Err("this picture would be too large: use a smaller --scale, or --sprite and --map to choose one".into());
    }
    let mut i = Image::new(w, h);
    i.fill(0, 0, w, h, PAPER);
    Ok(i)
}

fn board(i: &mut Image, x: i32, y: i32, w: i32, h: i32, n: i32) {
    // Squares of a quarter of 16 pixels.
    for py in 0..h {
        for px in 0..w {
            i.fill(x + px * n, y + py * n, n, n, BOARD[((px / 4 + py / 4) % 2) as usize]);
        }
    }
}

/// Draws one frame: the picture, the sprite, its frame, then x, y and scale.
type Draw<'a> = dyn FnMut(&mut Image, &Sprite, usize, i32, i32, i32) + 'a;

/// Puts cells for all frames of all sprites on one sheet, with names and numbers.
fn cells(sprites: &[&Sprite], want: Option<i32>, draw: &mut Draw) -> Result<Image, String> {
    const PAD: i32 = 12;
    const HEAD: i32 = 22;
    let side = sprites.iter().map(|s| s.w.max(s.h)).max().ok_or("there is no sprite to draw")?;
    let n = scale(want, side);
    // Long animations go on in the next row.
    let per = |s: &Sprite| (1400 / (s.w * n + PAD)).max(1).min(s.frames.len() as i32);
    let rows = |s: &Sprite| (s.frames.len() as i32 + per(s) - 1) / per(s);
    let label = |s: &Sprite| format!("{} {}x{}", s.name, s.w, s.h);
    let w = sprites.iter().map(|s| (per(s) * (s.w * n + PAD) + PAD).max(font::width(&label(s), 2) + 2 * PAD)).max().unwrap_or(0);
    let h = sprites.iter().map(|s| HEAD + rows(s) * (s.h * n + HEAD)).sum::<i32>() + PAD;
    let mut i = new(w, h)?;
    let mut y = PAD;
    for s in sprites {
        font::text(&mut i, PAD, y, 2, &label(s), INK);
        y += HEAD - 4;
        for f in 0..s.frames.len() as i32 {
            let (cx, cy) = (PAD + f % per(s) * (s.w * n + PAD), y + f / per(s) * (s.h * n + HEAD));
            board(&mut i, cx, cy, s.w, s.h, n);
            draw(&mut i, s, f as usize, cx, cy, n);
            if s.frames.len() > 1 {
                font::text(&mut i, cx, cy + s.h * n + 4, 2, &(f + 1).to_string(), DIM);
            }
        }
        y += rows(s) * (s.h * n + HEAD) + 4;
    }
    Ok(i)
}

/// All frames, with a red or amber box around each pixel that was found.
pub fn sheet(p: &Project, sprites: &[&Sprite], found: &[Finding], want: Option<i32>) -> Result<Image, String> {
    cells(sprites, want, &mut |i, s, f, x, y, n| {
        i.grid(p, &s.flat(f), x, y, n);
        for q in found.iter().rev().filter(|q| q.sprite == s.name && q.frame.is_none_or(|k| k == f + 1) && q.level != Level::Info)
        {
            let c = if q.level == Level::Error { RED } else { AMBER };
            let one = [(q.x, q.y)];
            for (a, b) in if q.at.is_empty() { &one[..] } else { &q.at } {
                // What fell off is shown at the edge where it did.
                let (a, b) = ((*a).clamp(0, s.w - 1), (*b).clamp(0, s.h - 1));
                i.frame(x + a * n - 1, y + b * n - 1, n + 2, n + 2, (n / 6).max(1), c);
            }
        }
    })
}

/// All frames with a line around every pixel, a stronger one every 8, and the numbers of columns and rows at the edges.
pub fn grid(p: &Project, sprites: &[&Sprite], want: Option<i32>) -> Result<Image, String> {
    const PAD: i32 = 12;
    const HEAD: i32 = 18;
    const RULE: i32 = 26;
    let side = sprites.iter().map(|s| s.w.max(s.h)).max().ok_or("there is no sprite to draw")?;
    // Below 6 the lines hide the pixels.
    let n = want.unwrap_or((512 / side.max(1)).clamp(6, 20)).clamp(6, 32);
    let per = |s: &Sprite| (1500 / (s.w * n + RULE + PAD)).max(1).min(s.frames.len() as i32);
    let rows = |s: &Sprite| (s.frames.len() as i32 + per(s) - 1) / per(s);
    let label = |s: &Sprite, f: usize| {
        if s.frames.len() > 1 { format!("{} frame {}", s.name, f + 1) } else { format!("{} {}x{}", s.name, s.w, s.h) }
    };
    let w = sprites.iter().map(|s| (per(s) * (s.w * n + RULE + PAD) + PAD).max(font::width(&label(s, 0), 2) + 2 * PAD)).max();
    let h = sprites.iter().map(|s| rows(s) * (s.h * n + HEAD + RULE)).sum::<i32>() + PAD;
    let mut i = new(w.unwrap_or(0), h)?;
    let mut top = PAD;
    for s in sprites {
        for f in 0..s.frames.len() {
            let x = PAD + f as i32 % per(s) * (s.w * n + RULE + PAD) + RULE;
            let y = top + f as i32 / per(s) * (s.h * n + HEAD + RULE);
            font::text(&mut i, x, y, 2, &label(s, f), INK);
            let y = y + HEAD + 12;
            board(&mut i, x, y, s.w, s.h, n);
            i.grid(p, &s.flat(f), x, y, n);
            // The lines have to be seen on dark and on light pixels.
            let line = |k: i32| if k % 8 == 0 { BLUE } else { [150, 156, 166, 255] };
            (0..=s.w).for_each(|k| i.fill(x + k * n, y, 1, s.h * n + 1, line(k)));
            (0..=s.h).filter(|k| k % 8 != 0).for_each(|k| i.fill(x, y + k * n, s.w * n + 1, 1, line(k)));
            (0..=s.w).step_by(8).for_each(|k| i.fill(x + k * n, y, 1, s.h * n + 1, BLUE));
            (0..=s.h).step_by(8).for_each(|k| i.fill(x, y + k * n, s.w * n + 1, 1, BLUE));
            // Every number where there is room, or every second or fourth.
            let step = |wide: i32| [1, 2, 4, 8].into_iter().find(|k| k * n >= wide).unwrap_or(16) as usize;
            for k in (0..s.w).step_by(step(font::width(&(s.w - 1).to_string(), 2) + 3)) {
                let t = k.to_string();
                font::text(&mut i, x + k * n + (n - font::width(&t, 2)) / 2 + 1, y - 13, 2, &t, DIM);
            }
            for k in (0..s.h).step_by(step(12)) {
                let t = k.to_string();
                font::text(&mut i, x - 4 - font::width(&t, 2), y + k * n + (n - 10) / 2 + 1, 2, &t, DIM);
            }
        }
        top += rows(s) * (s.h * n + HEAD + RULE);
    }
    Ok(i)
}

/// Each frame, with red where only the frame before has pixels and blue where only the next one has.
pub fn onion(p: &Project, sprites: &[&Sprite], want: Option<i32>) -> Result<Image, String> {
    cells(sprites, want, &mut |i, s, f, x, y, n| {
        // Within a tag that repeats, the last frame comes before the first.
        let tag = s.tags.iter().find(|t| t.from <= f && f <= t.to);
        let (from, to, turn) =
            tag.map_or((0, s.frames.len() - 1, false), |t| (t.from, t.to, !t.once && t.play != Play::Pingpong));
        let before = if f > from { Some(f - 1) } else { (turn && to > from).then_some(to) };
        let after = if f < to { Some(f + 1) } else { (turn && to > from).then_some(from) };
        let now = s.flat(f);
        let (b, a) = (before.map(|f| s.flat(f)), after.map(|f| s.flat(f)));
        for (px, py, v) in now.points() {
            let has = |g: &Option<Grid>| g.as_ref().is_some_and(|g| g.get(px, py) != 0);
            let c = match (v, has(&b), has(&a)) {
                (0, false, false) => continue,
                (0, true, false) => [240, 120, 112, 255],
                (0, false, true) => [116, 160, 244, 255],
                (0, true, true) => [176, 132, 208, 255],
                (v, ..) => p.rgba(v),
            };
            i.fill(x + px * n, y + py * n, n, n, c);
        }
        if let Some((a, b)) = s.pivot_of(f) {
            let (cx, cy) = (x + a * n + n / 2, y + b * n + n / 2);
            i.fill(cx - n, cy, 2 * n + 1, 1, RED);
            i.fill(cx, cy - n, 1, 2 * n + 1, RED);
        }
    })
}

/// The first frame of each sprite as one has to judge it: large, as a shape without colours, and at its real size and
/// twice that on light, middle and dark ground.
pub fn look(p: &Project, sprites: &[&Sprite], want: Option<i32>) -> Result<Image, String> {
    const PAD: i32 = 12;
    const HEAD: i32 = 22;
    const GROUNDS: [Rgba; 3] = [[240, 240, 236, 255], [128, 132, 138, 255], [28, 30, 40, 255]];
    let side = sprites.iter().map(|s| s.w.max(s.h)).max().ok_or("there is no sprite to draw")?;
    let n = scale(want, side);
    // Measures first, and draws the second time.
    let mut i = Image::new(1, 1);
    let mut size = (0, 0);
    for draw in [false, true] {
        if draw {
            i = new(size.0, size.1)?;
        }
        let mut y = PAD;
        for s in sprites {
            let (g, w, h) = (s.flat(0), s.w * n, s.h * n);
            let label = format!("{} {}x{}", s.name, s.w, s.h);
            let end = PAD + font::width(&label, 2);
            font::text(&mut i, PAD, y, 2, &label, INK);
            y += HEAD - 4;
            let shape = PAD + w + PAD;
            if draw {
                board(&mut i, PAD, y, s.w, s.h, n);
                i.grid(p, &g, PAD, y, n);
                for (a, b, v) in g.points() {
                    if v != 0 {
                        i.fill(shape + a * n, y + b * n, n, n, INK);
                    }
                }
                i.frame(shape, y, w, h, 1, BOARD[1]);
            }
            // A ground holds both sizes, with 4 pixels around each. They stand on top of each other, or next to each
            // other when that would be higher than the sprite.
            let (gw, gh) = (3 * s.w + 12, 2 * s.h + 8);
            let (dx, dy) = if 3 * gh > h { (gw, 0) } else { (0, gh) };
            let mut x = shape + w + PAD;
            let mut z = y;
            size.0 = size.0.max(end + PAD).max(x + gw + 2 * dx + PAD);
            if draw {
                for c in GROUNDS {
                    i.fill(x, z, gw, gh, c);
                    i.grid(p, &g, x + 4, z + gh - 4 - s.h, 1);
                    i.grid(p, &g, x + 8 + s.w, z + 4, 2);
                    (x, z) = (x + dx, z + dy);
                }
            }
            y += h.max(gh) + HEAD;
        }
        size.1 = y;
    }
    Ok(i)
}

/// Three pictures at one size: the reference, the reference in as many pixels as the sprite has, and the sprite.
pub fn beside(p: &Project, s: &Sprite, reference: &Image, want: Option<i32>) -> Result<Image, String> {
    const PAD: i32 = 12;
    const HEAD: i32 = 22;
    let n = want.unwrap_or((480 / s.w.max(s.h)).max(1)).clamp(1, 32);
    let (w, h) = (s.w * n, s.h * n);
    let mut i = new(3 * (w + PAD) + PAD, h + HEAD + 2 * PAD)?;
    let small = reference.fit(s.w, s.h);
    for (k, title) in ["reference", "reference in pixels", &s.name].into_iter().enumerate() {
        let x = PAD + k as i32 * (w + PAD);
        // A title that is too long for its picture would run into the next.
        let title: String =
            (0..=title.len()).rev().filter_map(|e| title.get(..e)).find(|t| font::width(t, 2) <= w).unwrap_or("").into();
        font::text(&mut i, x, PAD, 2, &title, INK);
        let y = PAD + HEAD - 4;
        board(&mut i, x, y, s.w, s.h, n);
        match k {
            0 => i.image(&reference.fit(w, h), x, y),
            1 => i.scaled(&small, x, y, n),
            _ => i.grid(p, &s.flat(0), x, y, n),
        }
    }
    Ok(i)
}

/// The order in which frames are shown, once through.
pub(crate) fn order(s: &Sprite, tag: Option<&Tag>) -> Vec<usize> {
    let (a, b, play) = tag.map_or((0, s.frames.len() - 1, Play::Forward), |t| (t.from, t.to, t.play));
    match play {
        Play::Forward => (a..=b).collect(),
        Play::Reverse => (a..=b).rev().collect(),
        Play::Pingpong => (a..=b).chain((a + 1..b).rev()).collect(),
    }
}

/// An animated GIF with the exact colours of the palette.
pub fn animation(p: &Project, s: &Sprite, tag: Option<&str>, want: Option<i32>) -> Result<Vec<u8>, String> {
    let tag = match tag {
        Some(n) => Some(s.tags.iter().find(|t| t.name == n).ok_or_else(|| format!("`{}` has no tag `{n}`", s.name))?),
        None => None,
    };
    let n = want.unwrap_or((128 / s.w.max(s.h)).max(1)).clamp(1, 32);
    let (w, h) = (s.w * n, s.h * n);
    let palette: Vec<u8> =
        [0, 0, 0].into_iter().chain(p.palette.iter().flat_map(|c| [c.rgba[0], c.rgba[1], c.rgba[2]])).collect();
    let mut out = vec![];
    let fail = |e: ::gif::EncodingError| e.to_string();
    let mut e = ::gif::Encoder::new(&mut out, w as u16, h as u16, &palette).map_err(fail)?;
    if !tag.is_some_and(|t| t.once) {
        e.set_repeat(::gif::Repeat::Infinite).map_err(fail)?;
    }
    // GIF counts in hundredths of a second: carry what is rounded off, so that the length stays right.
    let mut owed = 0i32;
    for f in order(s, tag) {
        let g = s.flat(f);
        let data: Vec<u8> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| g.get(x / n, y / n)).collect();
        let ms = s.frames[f].ms as i32 + owed;
        let delay = ((ms + 5) / 10).max(2);
        owed = ms - delay * 10;
        e.write_frame(&::gif::Frame {
            delay: delay as u16,
            dispose: ::gif::DisposalMethod::Background,
            transparent: Some(0),
            width: w as u16,
            height: h as u16,
            buffer: data.into(),
            ..Default::default()
        })
        .map_err(fail)?;
    }
    drop(e);
    Ok(out)
}

/// Something in the level, standing on the lower edge of its cell.
pub fn marker(i: &mut Image, p: &Project, m: &Map, x: i32, y: i32, n: i32) {
    let t = m.at(x, y);
    let size = m.tile as i32 * n;
    if let Some(pic) = t.sprite.as_ref().and_then(|_| tile_image(p, m, x, y)) {
        i.scaled(&pic, x * size + (size - pic.w * n) / 2, (y + 1) * size - pic.h * n, n);
        return;
    }
    let c = kind_color(t.kind);
    let q = (size / 5).max(1);
    match t.kind {
        Kind::Goal => {
            i.fill(x * size + q, y * size, (q / 2).max(1), size, c);
            i.fill(x * size + q, y * size, 3 * q, 2 * q, c);
        }
        Kind::Item => i.fill(x * size + 3 * q / 2, y * size + 3 * q / 2, 2 * q, 2 * q, c),
        _ => i.frame(x * size + q, y * size + q, size - 2 * q, size - q, (q / 2).max(1), c),
    }
}

/// The map, with the way to the goal as a line and what was found as boxes.
pub fn map(p: &Project, m: &Map, path: &[(i32, i32)], found: &[Finding], want: Option<i32>) -> Result<Image, String> {
    let t = m.tile as i32;
    let n = want.unwrap_or((1200 / (m.w * t).max(1)).clamp(1, 3)).clamp(1, 8);
    let size = t * n;
    let mut i = new(m.w * size, m.h * size)?;
    i.fill(0, 0, m.w * size, m.h * size, [236, 240, 245, 255]);
    for things in [false, true] {
        for y in 0..m.h {
            for x in 0..m.w {
                if m.kind(x, y).marker() != things {
                    continue;
                }
                if things {
                    marker(&mut i, p, m, x, y, n);
                } else if let Some(pic) = tile_image(p, m, x, y) {
                    i.scaled(&pic, x * size, y * size, n);
                }
            }
        }
    }
    let mid = |q: &(i32, i32)| (q.0 * size + size / 2, q.1 * size + size / 2);
    for q in path.windows(2) {
        i.line(mid(&q[0]), mid(&q[1]), (size / 10).max(1), BLUE);
    }
    // Errors come first in the list and are drawn last.
    for q in found.iter().rev().filter(|q| q.map == m.name && q.level != Level::Info) {
        let c = if q.level == Level::Error { RED } else { AMBER };
        let one = [(q.x, q.y)];
        for (a, b) in if q.at.is_empty() { &one[..] } else { &q.at } {
            i.frame(a * size, b * size, size, size, (size / 10).max(1), c);
        }
    }
    Ok(i)
}

/// The player on its way through the level, with the keys that are held, as an animated GIF. Each of `ticks` is the
/// keys and the lower left tile of the player.
pub fn replay(p: &Project, m: &Map, ticks: &[(String, (i32, i32))], want: Option<i32>) -> Result<Vec<u8>, String> {
    const STRIP: i32 = 20;
    let spawn = (0..m.h).flat_map(|y| (0..m.w).map(move |x| (x, y))).find(|q| m.kind(q.0, q.1) == Kind::Spawn);
    let (sx, sy) = spawn.ok_or("there is no spawn")?;
    // The level without the player.
    let mut empty = m.clone();
    empty.tiles.push(Tile { key: '.', kind: Kind::Air, sprite: None, auto: false });
    empty.cells[(sy * m.w + sx) as usize] = empty.tiles.len() as u8 - 1;
    let ground = map(p, &empty, &[], &[], want.or(Some((800 / (m.w * m.tile as i32).max(1)).clamp(1, 2))))?;
    let size = ground.w / m.w;
    let n = size / m.tile as i32;
    let wide = ticks.iter().map(|t| font::width(&t.0, 2) + 12).max().unwrap_or(0).max(ground.w);
    let mut base = new(wide, ground.h + STRIP)?;
    base.image(&ground, 0, 0);
    let (w, h) = (base.w, base.h);
    if w > u16::MAX as i32 || h > u16::MAX as i32 {
        return Err("this picture would be too large: use a smaller --scale".into());
    }
    let (bw, bh) = (m.player.collider_w as i32 * size, m.player.collider_h as i32 * size);
    let body = m.at(sx, sy).sprite.as_ref().and_then(|_| tile_image(p, m, sx, sy)).unwrap_or_else(|| {
        let mut i = Image::new(bw / n, bh / n);
        i.fill(0, 0, i.w, i.h, kind_color(Kind::Spawn));
        i
    });

    let mut colors: std::collections::HashMap<Rgba, u8> = Default::default();
    let mut table: Vec<Rgba> = vec![];
    let mut index = |c: Rgba| {
        *colors.entry(c).or_insert_with(|| {
            if table.len() < 256 {
                table.push(c);
                return table.len() as u8 - 1;
            }
            let far = |a: &Rgba| (0..3).map(|i| (a[i] as i32 - c[i] as i32).pow(2)).sum::<i32>();
            table.iter().enumerate().min_by_key(|q| far(q.1)).map_or(0, |q| q.0 as u8)
        })
    };
    // Only what changes is stored: the place where the player was and is, and the keys.
    let mut frames = vec![];
    let mut old: Option<(i32, i32, i32, i32)> = None;
    let mut keys: Option<&str> = None;
    let start = (String::new(), (sx, sy));
    for (i, (held, (x, y))) in std::iter::once(&start).chain(ticks).enumerate() {
        let (px, py) = (x * size + (bw - body.w * n) / 2, (y + 1) * size - body.h * n);
        let me = (px, py, px + body.w * n, py + body.h * n);
        let mut r = old.map_or((0, 0, w, h), |o| (o.0.min(me.0), o.1.min(me.1), o.2.max(me.2), o.3.max(me.3)));
        if keys != Some(held.as_str()) {
            r = (0, r.1.min(ground.h), r.2.max(w), h);
        }
        let r = (r.0.max(0), r.1.max(0), r.2.min(w), r.3.min(h));
        let r = if r.0 >= r.2 || r.1 >= r.3 { (0, 0, 1, 1) } else { r };
        let mut part = Image::new(r.2 - r.0, r.3 - r.1);
        for y in 0..part.h {
            for x in 0..part.w {
                part.put(x, y, base.get(x + r.0, y + r.1));
            }
        }
        part.scaled(&body, px - r.0, py - r.1, n);
        font::text(&mut part, 6 - r.0, ground.h + 4 - r.1, 2, held, INK);
        let data: Vec<u8> =
            (0..part.h).flat_map(|y| (0..part.w).map(move |x| (x, y))).map(|(x, y)| index(part.get(x, y))).collect();
        let still = i == 0 || i == ticks.len();
        frames.push(::gif::Frame {
            delay: if still { 80 } else { 10 },
            left: r.0 as u16,
            top: r.1 as u16,
            width: part.w as u16,
            height: part.h as u16,
            buffer: data.into(),
            ..Default::default()
        });
        old = Some(me);
        keys = Some(held);
    }
    let palette: Vec<u8> = table.iter().flat_map(|c| [c[0], c[1], c[2]]).collect();
    let mut out = vec![];
    let fail = |e: ::gif::EncodingError| e.to_string();
    let mut e = ::gif::Encoder::new(&mut out, w as u16, h as u16, &palette).map_err(fail)?;
    e.set_repeat(::gif::Repeat::Infinite).map_err(fail)?;
    for f in &frames {
        e.write_frame(f).map_err(fail)?;
    }
    drop(e);
    Ok(out)
}
