//! Compares sprites with others that they have to match. What those do not have in common is no style, and is not compared.
//! Written in plain loops, which make smaller code here than iterators do.

use pf_core::{color::*, *};

/// How the edge of a figure is drawn.
#[derive(Clone, Copy, PartialEq)]
enum Edge {
    /// It cannot be told.
    Unclear,
    No,
    One(Rgba),
    /// Each area has a darker shade of its own colour at the edge.
    Shades,
}

struct Look {
    edge: Edge,
    /// How much lighter the same material gets to the right, from -1 to 1. Not for up and down: hair, skin and boots
    /// often have one hue, and their order would look like light.
    light: f32,
    /// Where each colour is first: frame, x and y.
    colors: Vec<(u8, (usize, i32, i32))>,
    at: (usize, i32, i32),
    h: i32,
}

/// Differences smaller than this are not worth a word.
const SAME: f32 = 0.05;
const LEAN: f32 = 0.25;

type Lab = [f32; 3];

fn far(a: Lab, b: Lab) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// The colour of each place; place 0 is not used.
fn labs(p: &Project) -> Vec<Lab> {
    let mut l = vec![[0.0; 3]];
    for c in &p.palette {
        l.push(lab(c.rgba));
    }
    l
}

fn look(p: &Project, s: &Sprite, labs: &[Lab]) -> Option<Look> {
    let g = s.flat(0);
    let (_, _, _, h) = g.bounds()?;
    let (mut colors, mut seen) = (vec![], [false; 256]);
    for (f, fr) in s.frames.iter().enumerate() {
        for c in &fr.cels {
            for (i, v) in c.data.iter().enumerate() {
                if *v != 0 && !seen[*v as usize] {
                    seen[*v as usize] = true;
                    colors.push((*v, (f, i as i32 % c.w, i as i32 / c.w)));
                }
            }
        }
    }

    // The rim is what has nothing next to it. A line can be two pixels thick, so what it surrounds is up to two away.
    let (mut rim, mut line) = (vec![false; g.data.len()], [0usize; 256]);
    let (mut n, mut darker, mut other) = (0, 0, 0);
    let mut at = None;
    for (i, v) in g.data.iter().enumerate() {
        if *v == 0 {
            continue;
        }
        let (x, y) = (i as i32 % g.w, i as i32 / g.w);
        at = at.or(Some((0, x, y)));
        let (mut open, mut near, mut any) = (false, false, false);
        for q in 0..25 {
            let (a, b) = (q % 5 - 2, q / 5 - 2);
            let w = g.get(x + a, y + b);
            if w == 0 {
                open |= a.abs() + b.abs() == 1;
            } else {
                let d = labs[w as usize][0] - labs[*v as usize][0];
                near |= d > 0.1 && a.abs().max(b.abs()) == 1;
                any |= d.abs() > 0.1;
            }
        }
        if open {
            rim[i] = true;
            line[*v as usize] += 1;
            n += 1;
            darker += near as usize;
            other += any as usize;
        }
    }
    let mut top = 0;
    for v in 1..labs.len() {
        if line[v] > line[top] {
            top = v;
        }
    }
    let mut one = 0;
    for v in 1..labs.len() {
        if far(labs[v], labs[top]) < SAME {
            one += line[v];
        }
    }
    let edge = if n < 8 {
        Edge::Unclear
    } else if one * 10 >= n * 7 && other * 2 >= n {
        Edge::One(p.rgba(top as u8))
    } else if darker * 10 >= n * 7 {
        Edge::Shades
    } else if darker * 10 < n * 4 {
        Edge::No
    } else {
        Edge::Unclear
    };

    // Dark trousers next to a light shirt say nothing about the light. So each hue is compared with itself only.
    let mut hues: Vec<(Lab, [f32; 6])> = vec![];
    for (i, v) in g.data.iter().enumerate() {
        let c = labs[*v as usize];
        let line = matches!(edge, Edge::One(_)) && far(c, labs[top]) < SAME;
        if *v == 0 || line || (rim[i] && edge != Edge::No) {
            continue;
        }
        let k = c[1].hypot(c[2]);
        let mut to = hues.len();
        for (j, (d, _)) in hues.iter().enumerate() {
            let m = d[1].hypot(d[2]);
            let near = if k < 0.04 || m < 0.04 { k.max(m) < 0.04 } else { c[1] * d[1] + c[2] * d[2] > 0.7 * k * m };
            if near {
                to = j;
                break;
            }
        }
        if to == hues.len() {
            hues.push((c, [0.0; 6]));
        }
        let (x, l) = ((i as i32 % g.w) as f32, c[0]);
        for (sum, v) in hues[to].1.iter_mut().zip([1.0, x, l, x * x, l * l, x * l]) {
            *sum += v;
        }
    }
    let (mut n, mut xx, mut ll, mut xl) = (0.0, 0.0, 0.0, 0.0f32);
    for (_, [m, x, l, x2, l2, both]) in &hues {
        n += m;
        xx += x2 - x * x / m;
        ll += l2 - l * l / m;
        xl += both - x * l / m;
    }
    let light = if n >= 20.0 && ll > n * 0.0004 { xl / (xx * ll).sqrt().max(1e-6) } else { 0.0 };
    Some(Look { edge, light, colors, at: at?, h })
}

fn agree(a: Edge, b: Edge) -> bool {
    match (a, b) {
        (Edge::One(a), Edge::One(b)) => far(lab(a), lab(b)) < 0.15,
        _ => a == b,
    }
}

fn say(e: Edge) -> String {
    match e {
        Edge::One(c) => format!("an outline in one colour ({})", hex(c)),
        Edge::Shades => "an outline in darker shades of the areas".into(),
        _ => "no outline".into(),
    }
}

fn side(l: f32) -> &'static str {
    if l < 0.0 { "left" } else { "right" }
}

/// What `p` has that does not fit to the sprites of `like`, and in words what their style is.
pub(crate) fn style(p: &Project, like: &Project) -> Result<(Vec<Finding>, Vec<String>), String> {
    let (mine, theirs) = (labs(p), labs(like));
    let mut l: Vec<Look> = vec![];
    for s in &like.sprites {
        // Tiles are parts of a map and have neither an outline nor a figure.
        if !s.tile {
            l.extend(look(like, s, &theirs));
        }
    }
    if l.is_empty() {
        return Err("there is no sprite to take the style from".into());
    }
    let (mut edge, mut votes, mut known) = (Edge::Unclear, 0, 0);
    let (mut left, mut right) = (0.0f32, 0.0f32);
    let (mut most, mut low, mut high) = (0, i32::MAX, 0);
    for k in &l {
        (left, right) = (left.min(k.light), right.max(k.light));
        (most, low, high) = (most.max(k.colors.len()), low.min(k.h), high.max(k.h));
        if k.edge == Edge::Unclear {
            continue;
        }
        known += 1;
        let mut n = 0;
        for o in &l {
            n += agree(k.edge, o.edge) as usize;
        }
        if n > votes {
            (edge, votes) = (k.edge, n);
        }
    }
    // One flag without an outline does not change the style of the others: two of three have to agree.
    if votes * 3 < known * 2 {
        edge = Edge::Unclear;
    }
    // One side counts when no sprite says the opposite.
    let mut light = if -left > right { left } else { right };
    if light.abs() < LEAN || (-left).min(right) >= LEAN {
        light = 0.0;
    }
    let mut about = format!("the style, from {} sprite{}: ", l.len(), if l.len() == 1 { "" } else { "s" });
    let mut notes = vec![];
    if edge != Edge::Unclear {
        about += &say(edge);
        about += ", ";
    } else {
        let why = if known == 0 { "cannot be told" } else { "differs between its sprites" };
        notes.push(format!("the outline of the style {why}, so it was not compared"));
    }
    if light != 0.0 {
        about += "light from the ";
        about += side(light);
        about += ", ";
    } else {
        notes.push("the light of the style comes from neither left nor right, so it was not compared".into());
    }
    let tall = if low == high { low.to_string() } else { format!("{low} to {high}") };
    notes.insert(0, format!("{about}up to {most} colours in a sprite, figures {tall} pixels tall"));

    let mut out = vec![];
    for s in &p.sprites {
        let Some(k) = look(p, s, &mine) else { continue };
        let mut add = |code, (frame, x, y): (usize, i32, i32), message: String, fix: &str| {
            let level = if code == "style-size" { Level::Info } else { Level::Warning };
            let mut f = Finding::new(code, level, message, fix).points(vec![(x, y)]);
            (f.sprite, f.frame) = (s.name.clone(), Some(frame + 1));
            out.push(f);
        };
        let (mut odd, mut list, mut first) = (0, String::new(), k.at);
        for (v, at) in &k.colors {
            let (mut best, mut d) = (0, f32::MAX);
            for (i, c) in theirs.iter().enumerate().skip(1) {
                let e = far(mine[*v as usize], *c);
                if e < d {
                    (best, d) = (i, e);
                }
            }
            if d >= SAME {
                odd += 1;
                if odd == 1 {
                    first = *at;
                } else if odd <= 9 {
                    list += ", ";
                }
                if odd <= 8 {
                    list += &format!("`{}` {} -> {}", p.key(*v), hex(p.rgba(*v)), hex(like.rgba(best as u8)));
                } else if odd == 9 {
                    list += "...";
                }
            }
        }
        if odd > 0 {
            let many = if odd == 1 { " is" } else { "s are" };
            let message = format!("{odd} colour{many} not in the style; the nearest there: {list}");
            add("style-color", first, message, "use the nearest ones, or others of the style");
        }
        // The rest is about figures.
        if s.tile {
            continue;
        }
        if k.edge != Edge::Unclear && edge != Edge::Unclear && !agree(k.edge, edge) {
            let fix = match edge {
                Edge::One(_) if k.edge == Edge::No => "add it with the pipe `outline`",
                Edge::One(_) => "give the whole outline that colour",
                Edge::Shades => "give each part of the edge a darker shade of the colour next to it",
                _ => "erase the outline",
            };
            add("style-outline", k.at, format!("this has {}; the style has {}", say(k.edge), say(edge)), fix);
        }
        if k.light * light < 0.0 && k.light.abs() >= LEAN {
            let message = format!("the light comes from the {}; in the style it comes from the {}", side(k.light), side(light));
            add("style-light", k.at, message, "shade it from the side of the style");
        }
        let n = k.colors.len();
        if n * 5 > most * 8 + 10 {
            let message = format!("{n} colours, and the sprites of the style have {most} at most");
            add("style-count", k.at, message, "merge shades that are close to each other");
        }
        if k.h * 4 < low * 3 || k.h * 3 > high * 4 {
            let message = format!("the figure is {} pixels tall, those of the style {tall}", k.h);
            add("style-size", k.at, message, "draw it again in their size, unless it is meant to be so");
        }
    }
    Ok((out, notes))
}
