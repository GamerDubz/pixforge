//! Looks for craft mistakes in sprites. The same picture always gives the same findings.
#![forbid(unsafe_code)]

use pf_core::{color::lightness, *};
use std::collections::{BTreeMap, BTreeSet};

type Points = Vec<(i32, i32)>;

const AROUND: [(i32, i32); 8] = [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)];

/// Errors first, then by frame and place.
pub fn lint(p: &Project, s: &Sprite) -> Vec<Finding> {
    let mut out = strays(s);
    let light: Vec<f32> = p.palette.iter().map(|c| lightness(c.rgba)).collect();
    // A layer that did not change has the same findings as in the frame before.
    let mut seen: Vec<(usize, &Grid)> = vec![];
    for (f, fr) in s.frames.iter().enumerate() {
        for (l, g) in fr.cels.iter().enumerate() {
            if seen.contains(&(l, g)) {
                continue;
            }
            seen.push((l, g));
            let layer = if s.layers.len() > 1 { s.layers[l].as_str() } else { "" };
            let mut add = |found: Vec<Finding>| {
                out.extend(found.into_iter().map(|mut x| {
                    (x.frame, x.layer) = (Some(f + 1), layer.into());
                    x
                }));
            };
            add(doubles(p, g, &light));
            // The edges of a tile go on in the next one.
            if !s.tile {
                add(jaggies(g));
            }
        }
        let flat = s.flat(f);
        if f == 0 || flat != s.flat(f - 1) {
            let mut l = orphans(p, &flat, &light);
            // Where something fell off, that is said already.
            if !s.tile && s.strays.iter().all(|q| q.kind != StrayKind::Lost || q.frame != f) {
                l.extend(cut_off(&flat));
            }
            out.extend(l.into_iter().map(|mut x| {
                x.frame = Some(f + 1);
                x
            }));
        }
    }
    out.extend(motion(s));
    out.extend(same_colors(p, s));
    for f in &mut out {
        f.sprite.clone_from(&s.name);
    }
    out.sort_by_key(|f| (f.level, f.frame, f.code, f.y, f.x));
    out
}

/// Pixels that fell off, and those that the palette does not have.
fn strays(s: &Sprite) -> Vec<Finding> {
    let mut by: BTreeMap<(usize, usize, StrayKind, Rgba), Points> = BTreeMap::new();
    for q in &s.strays {
        // What fell off is one mistake, whatever its colours are.
        let c = if q.kind == StrayKind::Lost { [0; 4] } else { q.rgba };
        let l = by.entry((q.frame, q.layer, q.kind, c)).or_default();
        if !l.contains(&(q.x, q.y)) {
            l.push((q.x, q.y));
        }
    }
    by.into_iter()
        .map(|((frame, layer, kind, c), l)| {
            let n = l.len();
            let many = if n == 1 { "1 pixel".to_string() } else { format!("{n} pixels") };
            let mut f = match kind {
                StrayKind::Lost => Finding::new(
                    "clipped",
                    Level::Error,
                    format!("{many} fell off the edge of the {}x{} canvas", s.w, s.h),
                    "make the canvas larger, or move the picture away from the edge",
                ),
                StrayKind::Color => Finding::new(
                    "off-palette",
                    Level::Error,
                    format!("{many} of {}, which is not in the palette", color::hex(c)),
                    "use a colour of the palette, or add this one",
                ),
                StrayKind::Alpha => Finding::new(
                    "stray-alpha",
                    Level::Error,
                    format!("{many} of {} with opacity {} of 255", color::hex(c), c[3]),
                    "make the pixel solid or erase it",
                ),
            }
            .points(l);
            f.frame = Some(frame + 1);
            if s.layers.len() > 1 {
                f.layer.clone_from(&s.layers[layer]);
            }
            f
        })
        .collect()
}

/// At least 7 pixels of this colour hang together here.
fn long(g: &Grid, x: i32, y: i32) -> bool {
    let c = g.get(x, y);
    let mut l = vec![(x, y)];
    let mut i = 0;
    while i < l.len() && l.len() < 7 {
        for (a, b) in AROUND {
            let q = (l[i].0 + a, l[i].1 + b);
            if g.get(q.0, q.1) == c && !l.contains(&q) {
                l.push(q);
            }
        }
        i += 1;
    }
    l.len() >= 7
}

/// Corners in a thin line that make it look thick: the line stays whole without them.
fn doubles(p: &Project, g: &Grid, light: &[f32]) -> Vec<Finding> {
    let mut g = g.clone();
    let mut by: BTreeMap<u8, Points> = BTreeMap::new();
    for y in 0..g.h {
        for x in 0..g.w {
            let c = g.get(x, y);
            if c == 0 {
                continue;
            }
            let is = |x: i32, y: i32| g.get(x, y) == c;
            let side = |a: (i32, i32), b: (i32, i32)| match (is(x + a.0, y + a.1), is(x + b.0, y + b.1)) {
                (true, false) => Some(a),
                (false, true) => Some(b),
                _ => None,
            };
            let (Some((dx, _)), Some((_, dy))) = (side((-1, 0), (1, 0)), side((0, -1), (0, 1))) else { continue };
            // Two pixels thick is not a line.
            let block = |x: i32, y: i32| {
                [(0, 0), (-1, 0), (0, -1), (-1, -1)]
                    .iter()
                    .any(|(a, b)| is(x + a, y + b) && is(x + a + 1, y + b) && is(x + a, y + b + 1) && is(x + a + 1, y + b + 1))
            };
            if block(x, y) || block(x + dx, y) || block(x, y + dy) {
                continue;
            }
            // Where three lines meet, the corner is needed. And a few pixels are a spot of shadow.
            if is(x - dx, y - dy) || !long(&g, x, y) {
                continue;
            }
            // Between areas that are lighter, or at the edge of the picture. A band of shading is not a line.
            let line = AROUND.iter().all(|(a, b)| {
                let v = g.get(x + a, y + b);
                v == c || v == 0 || light[v as usize - 1] > light[c as usize - 1] + 0.12
            });
            let run = |dx: i32, dy: i32| (1..).take_while(|i| is(x + dx * i, y + dy * i)).count();
            let (a, b) = (run(dx, 0), run(0, dy));
            // Both arms go on. A real right angle has two long arms.
            let (left, up) = ((x + dx, y), (x, y + dy));
            let on = |q: (i32, i32), other: (i32, i32)| {
                AROUND.iter().map(|(a, b)| (q.0 + a, q.1 + b)).any(|n| n != (x, y) && n != other && is(n.0, n.1))
            };
            if line && a.min(b) == 1 && on(left, up) && on(up, left) {
                by.entry(c).or_default().push((x, y));
                // Of a thick staircase only every second pixel is too much.
                g.set(x, y, 0);
            }
        }
    }
    by.into_iter()
        .map(|(c, l)| {
            let n = l.len();
            let m = if n == 1 {
                "a corner makes this line look thick".into()
            } else {
                format!("{n} corners make this line look thick")
            };
            Finding::new(
                "double-pixel",
                Level::Warning,
                format!("{m} (colour {})", p.key(c)),
                "erase it: the line stays connected over the diagonal",
            )
            .points(l)
        })
        .collect()
}

/// Steps along the edge of a shape that are much shorter or longer than both steps next to them.
fn jaggies(g: &Grid) -> Vec<Finding> {
    let mut out: Vec<Finding> = vec![];
    let mut seen: BTreeSet<(i32, i32)> = BTreeSet::new();
    // The same search from above, from below, from the left and from the right.
    for side in 0..4 {
        let (w, h) = if side < 2 { (g.w, g.h) } else { (g.h, g.w) };
        let at = |u: i32, v: i32| match side {
            0 => (u, v),
            1 => (u, g.h - 1 - v),
            2 => (v, u),
            _ => (g.w - 1 - v, u),
        };
        let solid = |u: i32, v: i32| {
            let (x, y) = at(u, v);
            g.get(x, y) != 0
        };
        // Level parts of the edge: where each starts, and how long it is.
        let mut runs: BTreeMap<(i32, i32), i32> = BTreeMap::new();
        for v in 0..h {
            let mut u = 0;
            while u < w {
                let n = (u..w).take_while(|u| solid(*u, v) && !solid(*u, v - 1)).count() as i32;
                if n > 0 {
                    runs.insert((u, v), n);
                }
                u += n.max(1);
            }
        }
        let ends: BTreeSet<(i32, i32)> = runs.iter().map(|((u, v), n)| (u + n - 1, *v)).collect();
        for dv in [-1, 1] {
            for start in runs.keys().filter(|(u, v)| !ends.contains(&(u - 1, v - dv))) {
                let mut chain = vec![];
                let mut q = *start;
                while let Some(n) = runs.get(&q) {
                    chain.push((q, *n));
                    q = (q.0 + n, q.1 + dv);
                }
                // Where parts of a body meet, there are short chains with any steps. Only a longer slope is one line.
                for i in 1..chain.len().saturating_sub(1) {
                    let (a, (q, n), b) = (chain[i - 1].1, chain[i], chain[i + 1].1);
                    let inner = i >= 2 && i + 2 < chain.len();
                    if (chain.len() >= 4 && n + 2 <= a.min(b)) || (inner && n >= a.max(b) + 2 && n <= a.max(b) * 2 + 2) {
                        let p = at(q.0, q.1);
                        if seen.insert(p) {
                            let fix = if n < a {
                                "make it longer, so that the steps change evenly"
                            } else {
                                "make it shorter, so that the steps change evenly"
                            };
                            let m = format!("a step of {n} between steps of {a} and {b} makes this edge look rough");
                            out.push(Finding::new("jaggy", Level::Warning, m, fix).points(vec![p]));
                        }
                    }
                }
            }
        }
    }
    out
}

fn orphans(p: &Project, g: &Grid, light: &[f32]) -> Vec<Finding> {
    let mut alone: Points = vec![];
    let mut noise: Points = vec![];
    for (x, y, v) in g.points().filter(|q| q.2 != 0) {
        let near: Vec<u8> = AROUND.iter().map(|(a, b)| g.get(x + a, y + b)).collect();
        if near.iter().all(|n| *n == 0) {
            alone.push((x, y));
        } else if near.iter().all(|n| *n == near[0])
            && near[0] != v
            && (light[v as usize - 1] - light[near[0] as usize - 1]).abs() < 0.08
        {
            noise.push((x, y));
        }
    }
    // A picture of single pixels only, such as rain, is meant to be so.
    if alone.len() == g.data.iter().filter(|v| **v != 0).count() {
        alone.clear();
    }
    let mut out = vec![];
    let many = |n: usize| if n == 1 { "a single pixel".to_string() } else { format!("{n} single pixels") };
    if !alone.is_empty() {
        out.push(
            Finding::new(
                "orphan-pixel",
                Level::Warning,
                format!("{} with nothing next to it", many(alone.len())),
                "erase it, or join it to the shape",
            )
            .points(alone),
        );
    }
    if !noise.is_empty() {
        let (x, y) = noise[0];
        let m = format!(
            "{} of nearly the colour around it (`{}` in `{}`)",
            many(noise.len()),
            p.key(g.get(x, y)),
            p.key(g.get(x + 1, y))
        );
        out.push(
            Finding::new("orphan-pixel", Level::Warning, m, "give it the colour around it, or one that can be seen")
                .points(noise),
        );
    }
    out
}

/// A shape with an outline that has none along an edge of the canvas was cut there.
fn cut_off(g: &Grid) -> Vec<Finding> {
    let edge =
        |x: i32, y: i32| [(0, -1), (1, 0), (0, 1), (-1, 0)].iter().any(|(a, b)| g.has(x + a, y + b) && g.get(x + a, y + b) == 0);
    let mut count: BTreeMap<u8, usize> = BTreeMap::new();
    g.points().filter(|q| q.2 != 0 && edge(q.0, q.1)).for_each(|q| *count.entry(q.2).or_default() += 1);
    let total: usize = count.values().sum();
    let Some((line, n)) = count.into_iter().max_by_key(|c| c.1) else { return vec![] };
    if n * 10 < total * 8 {
        return vec![];
    }
    let mut out = vec![];
    let sides: [(&str, Points); 4] = [
        ("upper", (0..g.w).map(|x| (x, 0)).collect()),
        ("lower", (0..g.w).map(|x| (x, g.h - 1)).collect()),
        ("left", (0..g.h).map(|y| (0, y)).collect()),
        ("right", (0..g.h).map(|y| (g.w - 1, y)).collect()),
    ];
    for (name, l) in sides {
        let open: Points = l.into_iter().filter(|(x, y)| ![0, line].contains(&g.get(*x, *y))).collect();
        if open.len() >= 2 {
            let m = format!("the outline is missing along the {name} edge of the canvas, as if the picture was cut there");
            out.push(
                Finding::new(
                    "cut-off",
                    Level::Warning,
                    m,
                    "move the picture inwards or make the canvas larger, and close the outline",
                )
                .points(open),
            );
        }
    }
    out
}

/// What goes wrong between the frames of a tag.
fn motion(s: &Sprite) -> Vec<Finding> {
    let mut out = vec![];
    let flat: Vec<Grid> = (0..s.frames.len()).map(|f| s.flat(f)).collect();
    let differ = |a: usize, b: usize| flat[a].data.iter().zip(&flat[b].data).filter(|(a, b)| a != b).count();
    for t in &s.tags {
        let frames: Vec<usize> = (t.from..=t.to).collect();
        let add = |out: &mut Vec<Finding>, f: usize, at: (i32, i32), mut x: Finding| {
            x.frame = Some(f + 1);
            out.push(x.points(vec![at]));
        };
        // The feet stay on the ground, and the body over the pivot.
        if !t.air && s.pivot.is_some() {
            let place = |f: usize| {
                let (px, py) = s.pivot_of(f)?;
                let (_, y, _, h) = flat[f].bounds()?;
                let (n, sum) = flat[f].points().filter(|q| q.2 != 0).fold((0, 0), |(n, s), q| (n + 1, s + q.0));
                Some((y + h - 1 - py, sum as f32 / n as f32 - px as f32))
            };
            if let Some((foot, middle)) = place(t.from) {
                for &f in &frames[1..] {
                    let Some((a, b)) = place(f) else { continue };
                    let at = s.pivot_of(f).unwrap_or_default();
                    if a != foot {
                        let (n, way) = ((a - foot).abs(), if a > foot { "lower" } else { "higher" });
                        let m = format!(
                            "in `{}` the feet are {n} {way} than in frame {}, measured from the pivot",
                            t.name,
                            t.from + 1
                        );
                        add(
                            &mut out,
                            f,
                            at,
                            Finding::new(
                                "pivot-drift",
                                Level::Warning,
                                m,
                                "shift the frame or its pivot; if the feet leave the ground on purpose, add `air` to the tag",
                            ),
                        );
                    } else if (b - middle).abs() > (s.w as f32 * 0.12).max(1.5) {
                        let m = format!(
                            "in `{}` the body is {:.1} pixels further to the {} of the pivot than in frame {}",
                            t.name,
                            (b - middle).abs(),
                            if b > middle { "right" } else { "left" },
                            t.from + 1
                        );
                        add(
                            &mut out,
                            f,
                            at,
                            Finding::new(
                                "pivot-drift",
                                Level::Warning,
                                m,
                                "shift the frame or its pivot; if it moves on purpose, add `air` to the tag",
                            ),
                        );
                    }
                }
            }
        }
        out.extend(flicker(s, t, &flat));
        // How well the end leads back to the start.
        if !t.once && t.play != Play::Pingpong && frames.len() >= 3 {
            let (a, b) = (t.from, t.to);
            let most = frames.windows(2).map(|w| differ(w[0], w[1])).max().unwrap_or(0);
            let back = differ(b, a);
            if back == 0 {
                let m = format!(
                    "in `{}` this frame is the same as frame {}, so the picture stands still when it repeats",
                    t.name,
                    a + 1
                );
                add(&mut out, b, (0, 0), Finding::new("loop-stutter", Level::Warning, m, "end the tag one frame earlier"));
            } else if back * 2 > most * 3 && back >= most + 4 {
                let q = flat[b].points().find(|q| q.2 != flat[a].get(q.0, q.1)).map_or((0, 0), |q| (q.0, q.1));
                let m = format!(
                    "`{}` jumps when it repeats: {back} pixels change from this frame to frame {}, and at most {most} between the others",
                    t.name,
                    a + 1
                );
                add(
                    &mut out,
                    b,
                    q,
                    Finding::new("loop-jump", Level::Warning, m, "add a frame that leads back, or use `pingpong` or `once`"),
                );
            }
        }
    }
    // One frame can be in several tags.
    let mut seen: BTreeSet<(&str, Option<usize>)> = BTreeSet::new();
    out.retain(|f| seen.insert((f.code, f.frame)));
    out
}

/// One frame in which much of the inside changes and goes right back, while the outline stays: a slip, as when a
/// frame was shaded in another way. A blink is smaller, water changes in every frame, and what is held long is meant.
fn flicker(s: &Sprite, t: &Tag, flat: &[Grid]) -> Option<Finding> {
    let n = t.to + 1 - t.from;
    if n < 3 || t.once {
        return None;
    }
    // The frame before, this one and the next.
    let three = |i: usize| [i + n - 1, i, i + 1].map(|i| &flat[t.from + i % n]);
    let (mut worst, mut second, mut place) = (0, 0, 0);
    for i in 0..n {
        // Where the frames turn round, everything goes back.
        if t.play == Play::Pingpong && (i == 0 || i + 1 == n) {
            continue;
        }
        let [a, b, c] = three(i);
        let mut back = 0;
        for ((a, b), c) in a.data.iter().zip(&b.data).zip(&c.data) {
            back += (a == c && a != b && *a != 0 && *b != 0) as usize;
        }
        if back > worst {
            (worst, second, place) = (back, worst, i);
        } else {
            second = second.max(back);
        }
    }
    let f = t.from + place;
    if worst < 8 || second * 2 > worst || s.frames[f].ms >= 250 {
        return None;
    }
    let [a, b, c] = three(place);
    let (mut at, mut area, mut edge) = (vec![], 0, 0);
    for (x, y, v) in b.points() {
        let (a, c) = (a.get(x, y), c.get(x, y));
        area += (a != 0) as usize;
        edge += ((a == 0) != (v == 0) || (v == 0) != (c == 0)) as usize;
        if a != 0 && v != 0 && a != v && a == c {
            at.push((x, y));
        }
    }
    if worst * 100 <= area * 14 || edge * 25 > area {
        return None;
    }
    let m = format!("`{}` flickers: {worst} pixels change in this frame only and go right back", t.name);
    let fix = "give them the colours of the frames around it, or let the change last for more than one frame";
    let mut q = Finding::new("flicker", Level::Warning, m, fix).points(at);
    q.frame = Some(f + 1);
    Some(q)
}

/// Two colours in use that nobody can tell apart.
fn same_colors(p: &Project, s: &Sprite) -> Vec<Finding> {
    let mut first: BTreeMap<u8, (usize, i32, i32)> = BTreeMap::new();
    for (f, fr) in s.frames.iter().enumerate() {
        for (x, y, v) in fr.cels.iter().flat_map(Grid::points).filter(|q| q.2 != 0) {
            first.entry(v).or_insert((f, x, y));
        }
    }
    let l: Vec<(&u8, &(usize, i32, i32))> = first.iter().collect();
    let mut out = vec![];
    for (i, (a, _)) in l.iter().enumerate() {
        for (b, (f, x, y)) in &l[i + 1..] {
            let (c, d) = (p.rgba(**a), p.rgba(**b));
            let (e, g) = (color::lab(c), color::lab(d));
            // Next to each other a difference of 0.02 can just be seen.
            if (0..3).map(|i| (e[i] - g[i]).powi(2)).sum::<f32>().sqrt() < 0.02 {
                let m = format!(
                    "the colours `{}` ({}) and `{}` ({}) look the same",
                    p.key(**a),
                    color::hex(c),
                    p.key(**b),
                    color::hex(d)
                );
                let mut q = Finding::new("same-color", Level::Info, m, "use one of them").points(vec![(*x, *y)]);
                q.frame = Some(f + 1);
                out.push(q);
            }
        }
    }
    out
}
