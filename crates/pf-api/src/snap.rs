//! Real pixels out of a picture that only looks like pixel art, as image models paint it: its blocks are uneven and have
//! thousands of colours.
//!
//! The steps (find the blocks, one colour for each, merge the colours, clean the edge of the background) are those of
//! Agent Sprite Forge by 0x0funky (MIT, see LICENSE-THIRD-PARTY); how the blocks are found and judged is our own.
//! Places are found with + - * / only, so that the program and the WASM agree. Plain loops, as chains of iterators made this
//! part three times as large.

use pf_core::{color::lab, *};
use pf_io::image::Image;

/// Blocks have at least so many pixels on each side, and at most so many.
const CELL: (f64, f64) = (3.0, 96.0);
/// So many blocks in a row are looked at together. Over a longer way the grid of an image model drifts.
const TOGETHER: f64 = 8.0;
/// How much larger one candidate for the size is than the one before.
const STEP: f64 = 1.004;
/// The two sides of a block differ by at most so many candidates, which is 8 %.
const SQUARE: usize = 20;
/// Colours that are closer than this look the same.
const SAME: f32 = 0.035;
/// A grid stands out by so much, and so much of each block has one colour. Pictures by image models get 0.06 and 0.85 and more,
/// paintings at most 0.033. The fewer blocks there are, the more they can fit by chance.
const FIT: f64 = 0.045;
const PURE: f64 = 0.7;

struct Area {
    /// First and last place with something in it, the last one not included.
    x: (i32, i32),
    y: (i32, i32),
    empty: Vec<bool>,
    key: Option<Rgba>,
}

fn far(a: Rgba, b: Rgba) -> i32 {
    let mut sum = 0;
    for i in 0..3 {
        let d = a[i] as i32 - b[i] as i32;
        sum += d * d;
    }
    sum
}

fn middle(l: &[Rgba]) -> Rgba {
    let mut o = [0, 0, 0, 255];
    for i in 0..3 {
        let mut many = [0usize; 256];
        for c in l {
            many[c[i] as usize] += 1;
        }
        let (mut n, mut v) = (many[0], 0);
        while n * 2 <= l.len() && v < 255 {
            v += 1;
            n += many[v];
        }
        o[i] = v as u8;
    }
    o
}

/// Sorts, least first. The sort of the standard library is 8 KB more for each kind of number.
fn order(l: &mut [u64]) {
    let n = l.len();
    for k in (0..n + n / 2).rev() {
        let (mut i, end) = if k >= n { (k - n, n) } else { (0, k) };
        if k < n {
            l.swap(0, k);
        }
        loop {
            let mut c = 2 * i + 1;
            if c + 1 < end && l[c + 1] > l[c] {
                c += 1;
            }
            if c >= end || l[i] >= l[c] {
                break;
            }
            l.swap(i, c);
            i = c;
        }
    }
}

/// The place of the largest one from `from` to before `to`; the last of them if there are several.
fn top(f: &[f64], from: usize, to: usize) -> usize {
    let mut best = from;
    for k in from..to.min(f.len()) {
        if f[k] >= f[best] {
            best = k;
        }
    }
    best
}

/// A colour that is only there to be taken away, such as bright green.
fn vivid(c: Rgba) -> bool {
    let [_, a, b] = lab(c);
    a * a + b * b > 0.04
}

/// What is background: the transparent part, or a plain colour around the figure.
fn area(i: &Image) -> Result<Area, String> {
    let (w, h) = (i.w, i.h);
    let mut empty = vec![false; (w * h) as usize];
    let mut key = None;
    let (mut clear, mut rim) = (0, vec![]);
    for y in 0..h {
        for x in 0..w {
            let c = i.get(x, y);
            if c[3] < 128 {
                empty[(y * w + x) as usize] = true;
                clear += 1;
            }
            if x < 2 || y < 2 || x >= w - 2 || y >= h - 2 {
                rim.push(c);
            }
        }
    }
    if clear * 50 < empty.len() {
        let k = middle(&rim);
        let bright = vivid(k);
        // Next to a grey or white background there can be nearly the same colour in the figure.
        let near = if bright { 80 * 80 } else { 24 * 24 };
        let mut same = 0;
        for c in &rim {
            same += (far(*c, k) < near) as usize;
        }
        if same * 10 >= rim.len() * 6 {
            key = Some(k);
            // Only from the outside: a white shirt in front of white stays. Bright green goes everywhere.
            let mut l: Vec<(i32, i32)> = vec![];
            for y in 0..h {
                for x in 0..w {
                    if bright || x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                        l.push((x, y));
                    }
                }
            }
            if bright {
                empty.fill(false);
            }
            while let Some((x, y)) = l.pop() {
                if x < 0 || y < 0 || x >= w || y >= h || empty[(y * w + x) as usize] || far(i.get(x, y), k) >= near {
                    continue;
                }
                empty[(y * w + x) as usize] = true;
                if !bright {
                    for d in &AROUND[..4] {
                        l.push((x + d.0, y + d.1));
                    }
                }
            }
        }
    }
    // Rows and columns with a speck only are not yet the figure.
    let (mut cols, mut rows) = (vec![0; w as usize], vec![0; h as usize]);
    for y in 0..h {
        for x in 0..w {
            if !empty[(y * w + x) as usize] {
                cols[x as usize] += 1;
                rows[y as usize] += 1;
            }
        }
    }
    let span = |l: &[i32], most: i32| {
        let (mut a, mut b) = (0, 0);
        for (k, n) in l.iter().enumerate() {
            if *n >= most.min(3) {
                if b == 0 {
                    a = k as i32;
                }
                b = k as i32 + 1;
            }
        }
        (a, b)
    };
    let (x, y) = (span(&cols, h), span(&rows, w));
    if x.1 == 0 || y.1 == 0 {
        return Err("there is nothing in this picture but its background".into());
    }
    Ok(Area { x, y, empty, key })
}

/// How much the colour changes between each two columns (or rows) of the figure. Place n is the border before column n.
fn changes(i: &Image, a: &Area, down: bool) -> Vec<f64> {
    let (along, across) = if down { (a.y, a.x) } else { (a.x, a.y) };
    let n = if down { i.h } else { i.w };
    let mut l = vec![0.0; n as usize + 1];
    for u in (along.0 - 1).max(1)..(along.1 + 2).min(n) {
        let mut sum = 0;
        for v in across.0..across.1 {
            let (p, q) = if down { ((v, u - 1), (v, u)) } else { ((u - 1, v), (u, v)) };
            if a.empty[(p.1 * i.w + p.0) as usize] && a.empty[(q.1 * i.w + q.0) as usize] {
                continue;
            }
            let (c, d) = (i.get(p.0, p.1), i.get(q.0, q.1));
            let d = c[0].abs_diff(d[0]).max(c[1].abs_diff(d[1])).max(c[2].abs_diff(d[2]));
            // Noise is no border, and the edge of the figure is not worth more than what is in it.
            sum += if d < 12 { 0 } else { d.min(96) as i32 };
        }
        l[u as usize] = sum as f64;
    }
    // A soft border lies on three places.
    let mut o = l.clone();
    for k in 0..l.len() {
        o[k] += (l[k.saturating_sub(1)] + l[(k + 1).min(l.len() - 1)]) / 2.0;
    }
    o
}

/// For every size: how much of the change lies on the lines of such a grid, less what would lie there by chance. A grid that is
/// twice too fine has all of it on its lines too, but twice as many lines; one that is twice too wide misses half.
fn fits(p: &[f64], (from, to): (i32, i32), sizes: &[f64]) -> Vec<f64> {
    let l = &p[from as usize..=to as usize];
    let mut total = 0.0;
    for v in l {
        total += v;
    }
    let mean = total / l.len() as f64;
    let mut o = vec![0.0; sizes.len()];
    for (o, c) in o.iter_mut().zip(sizes) {
        // A short part has so few borders that a grid that is much too fine hits them all.
        let long = (c * TOGETHER).max(l.len() as f64 / 6.0);
        if total <= 0.0 || (l.len() as f64) < long * 0.9 {
            continue;
        }
        let parts = ((l.len() as f64 / long + 0.5) as usize).max(1);
        let long = l.len() as f64 / parts as f64;
        let mut sum = 0.0;
        for k in 0..parts {
            let (a, b) = (k as f64 * long, (k + 1) as f64 * long);
            let mut best = 0.0f64;
            for s in 0..(c * 2.0) as usize {
                let (mut q, mut v) = (a + s as f64 / 2.0, 0.0);
                while q < b {
                    v += l[(q as usize).min(l.len() - 1)] - mean;
                    q += c;
                }
                best = best.max(v);
            }
            sum += best;
        }
        // Every change was counted on its place and by half on both sides.
        *o = sum * 2.0 / total;
    }
    o
}

/// How far each size stands out from those around it. In a painting every fine grid fits a little, and none much better.
fn peaks(f: &[f64]) -> Vec<f64> {
    let mut o = f.to_vec();
    let mut l: Vec<u64> = vec![];
    for (k, o) in o.iter_mut().enumerate() {
        l.clear();
        let from = k.saturating_sub(80);
        for (i, v) in f[from..(k + 80).min(f.len())].iter().enumerate() {
            if (from + i).abs_diff(k) >= 25 {
                l.push((v * 1e12) as u64);
            }
        }
        order(&mut l);
        if !l.is_empty() {
            *o -= l[l.len() / 2] as f64 / 1e12;
        }
    }
    o
}

/// The lines of the grid: on the changes, and as even as they allow. `count` is the number of blocks, if that is known.
fn lines(p: &[f64], (from, to): (i32, i32), size: f64, count: Option<usize>) -> Option<Vec<i32>> {
    let n = p.len();
    let reach = (size / 2.0).max(1.0);
    let guess = (to - from) as f64 / size;
    let (least, most) = match count {
        Some(c) => (c, c),
        None => ((guess - 1.6).max(1.0) as usize, (guess + 2.6) as usize),
    };
    let (a, b) = ((size * 0.6 + 0.5).max(2.0) as usize, (size * 1.4 + 0.5).max(3.0) as usize);
    let l = &p[from as usize..=to as usize];
    let (mut mean, mut peak) = (0.0, 0.0f64);
    for v in l {
        mean += v / l.len() as f64;
        peak = peak.max(*v);
    }
    let mut now = vec![f64::MIN; n];
    for q in 0..n {
        if (q as f64 - from as f64).abs() <= reach {
            now[q] = p[q] - mean;
        }
    }
    // For each number of blocks and each place, how wide the last block is.
    let mut back = vec![0u16; n * (most + 1)];
    let mut best = (f64::MIN, 0, 0);
    for k in 1..=most {
        let mut next = vec![f64::MIN; n];
        for q in a..n {
            for s in a..=b.min(q) {
                if now[q - s] > f64::MIN {
                    let d = (s as f64 - size) / size;
                    let v = now[q - s] + p[q] - mean - d * d * peak * 2.0;
                    if v > next[q] {
                        next[q] = v;
                        back[k * n + q] = s as u16;
                    }
                }
            }
            if k >= least && (q as f64 - to as f64).abs() <= reach && next[q] > best.0 {
                best = (next[q], k, q);
            }
        }
        now = next;
    }
    let (_, k, mut q) = best;
    if k == 0 {
        return None;
    }
    let mut o = vec![q as i32; k + 1];
    for i in (0..k).rev() {
        q -= back[(i + 1) * n + q] as usize;
        o[i] = q as i32;
    }
    Some(o)
}

/// The square of how far two colours are apart in OKLab.
fn apart(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
}

/// The place of the closest colour, and the square of its distance.
fn closest(l: &[[f32; 3]], c: &[f32; 3]) -> (usize, f32) {
    let mut best = (0, f32::MAX);
    for (i, q) in l.iter().enumerate() {
        let d = apart(q, c);
        if d < best.1 {
            best = (i, d);
        }
    }
    best
}

/// Takes `c`, which stands for `m` pixels, into group `a`.
fn join(mid: &mut [[f32; 3]], n: &mut [f32], a: usize, c: [f32; 3], m: f32) {
    for i in 0..3 {
        mid[a][i] = (mid[a][i] * n[a] + c[i] * m) / (n[a] + m);
    }
    n[a] += m;
}

/// Merges the colours that are closest until there are at most `most`. Each of them is a colour that was there. From dark to light.
fn merge(cells: &Image, most: usize) -> Vec<Rgba> {
    // Every colour once with how often it is there, the most frequent first.
    let color = |v: u64| (v as u32).to_be_bytes();
    let mut l: Vec<u64> = vec![];
    for c in cells.data.as_chunks::<4>().0 {
        if c[3] != 0 {
            l.push(u32::from_be_bytes([c[0], c[1], c[2], 255]) as u64);
        }
    }
    order(&mut l);
    let mut seen: Vec<u64> = vec![];
    for v in l {
        match seen.last_mut() {
            Some(q) if *q as u32 == v as u32 => *q += 1 << 32,
            _ => seen.push(v | 1 << 32),
        }
    }
    order(&mut seen);
    seen.reverse();
    let (mut labs, mut n) = (vec![], vec![]);
    for v in &seen {
        labs.push(lab(color(*v)));
        n.push((v >> 32) as f32);
    }
    let mut mid = labs.clone();
    // First what is nearly the same, so that few enough are left to compare each with each.
    let mut gap = 0.012f32;
    loop {
        let (mut a, mut b): (Vec<[f32; 3]>, Vec<f32>) = (vec![], vec![]);
        for (k, c) in mid.iter().enumerate() {
            let (i, d) = closest(&a, c);
            if d < gap * gap {
                join(&mut a, &mut b, i, *c, n[k]);
            } else {
                a.push(*c);
                b.push(n[k]);
            }
        }
        (mid, n) = (a, b);
        if mid.len() <= 400 {
            break;
        }
        gap *= 1.3;
    }
    while mid.len() > 1 {
        let (mut d, mut a, mut b) = (f32::MAX, 0, 0);
        for i in 1..mid.len() {
            let (j, v) = closest(&mid[..i], &mid[i]);
            if v < d {
                (d, a, b) = (v, j, i);
            }
        }
        if mid.len() <= most && d >= SAME * SAME {
            break;
        }
        let (c, m) = (mid.swap_remove(b), n.swap_remove(b));
        join(&mut mid, &mut n, a, c, m);
    }
    // What stands for many is a colour that was there, the one closest to their middle.
    let mut l: Vec<u64> = vec![];
    for c in &mid {
        let i = closest(&labs, c).0;
        l.push(((labs[i][0] * 1e6) as u64) << 32 | seen[i] as u32 as u64);
    }
    order(&mut l);
    l.dedup();
    let mut o = vec![];
    for v in l {
        o.push(color(v));
    }
    o
}

/// Puts a colour there, an empty one too.
fn set(g: &mut Image, x: i32, y: i32, c: Rgba) {
    let i = ((y * g.w + x) * 4) as usize;
    g.data[i..i + 4].copy_from_slice(&c);
}

const AROUND: [(i32, i32); 8] = [(0, -1), (1, 0), (0, 1), (-1, 0), (1, -1), (1, 1), (-1, 1), (-1, -1)];

/// How much of the background's hue is in a colour: 1 is all of it.
fn lead(c: Rgba, k: &[f32; 3]) -> f32 {
    let c = lab(c);
    (c[1] * k[1] + c[2] * k[2]) / (k[1] * k[1] + k[2] * k[2])
}

/// Pixels at the edge that are half background: a single one that is a mixture of it and a neighbour becomes one of the two.
fn clean_edge(g: &mut Image, key: Rgba) {
    let k = lab(key);
    // Twice, as a pixel can be behind one that goes.
    for _ in 0..2 {
        let old = Image { w: g.w, h: g.h, data: g.data.clone() };
        for y in 0..old.h {
            for x in 0..old.w {
                let c = old.get(x, y);
                if c[3] == 0 || lead(c, &k) < 0.12 {
                    continue;
                }
                let (mut open, mut tinted) = (false, 0);
                let mut best = (45.0 * 45.0, 0.0, c);
                for (i, d) in AROUND.iter().enumerate() {
                    let q = (x + d.0, y + d.1);
                    let n = if q.0 < 0 || q.1 < 0 || q.0 >= old.w || q.1 >= old.h { [0; 4] } else { old.get(q.0, q.1) };
                    if n[3] == 0 {
                        open |= i < 4;
                        continue;
                    }
                    if lead(n, &k) >= 0.12 {
                        tinted += 1;
                        continue;
                    }
                    // Where on the way from the neighbour to the background this colour is, and how far off that way.
                    let (mut up, mut down, mut off) = (0.0f64, 1.0f64, 0.0);
                    for i in 0..3 {
                        let d = key[i] as f64 - n[i] as f64;
                        up += (c[i] as f64 - n[i] as f64) * d;
                        down += d * d;
                    }
                    let t = (up / down).clamp(0.0, 1.0);
                    for i in 0..3 {
                        let d = n[i] as f64 + (key[i] as f64 - n[i] as f64) * t - c[i] as f64;
                        off += d * d;
                    }
                    if off < best.0 {
                        best = (off, t, n);
                    }
                }
                // Several of them together are a green hat, not a mistake.
                if open && tinted <= 2 {
                    set(g, x, y, if best.1 > 0.5 { [0; 4] } else { best.2 });
                }
            }
        }
    }
}

/// The figure of a picture as a sprite of real pixels. `height` is how many pixels tall it is, if that is known.
pub(crate) fn snap(data: &[u8], name: &str, height: Option<i32>, colors: usize) -> Result<Project, String> {
    let none = "no pixel grid can be seen in this picture. If it is pixel art, say how many pixels tall the figure is, such as `48` \
                instead of `auto`; a painting has to be drawn anew; and what has its real size already needs no `snap`";
    let i = Image::from_png(data)?;
    let a = area(&i)?;
    let (px, py) = (changes(&i, &a, false), changes(&i, &a, true));
    let (mut all, mut c, mut first) = (vec![], CELL.0 * 0.7, 0);
    while c <= CELL.1 {
        first += (c < CELL.0) as usize;
        all.push(c);
        c *= STEP;
    }
    let (fx, fy) = (peaks(&fits(&px, a.x, &all)), peaks(&fits(&py, a.y, &all)));
    let around = |f: &[f64], k: usize| top(f, k.saturating_sub(SQUARE), k + SQUARE + 1);
    let tall = (a.y.1 - a.y.0) as f64;
    let mut k = 0;
    if let Some(h) = height {
        let c = tall / h as f64;
        if !(2.5..=CELL.1).contains(&c) {
            let how = if c < 3.0 { "small" } else { "large" };
            return Err(format!("the figure is {tall} pixels tall in this picture, too {how} for a sprite of {h}"));
        }
        while k + 1 < all.len() && all[k] < c {
            k += 1;
        }
    } else {
        let mut both = vec![0.0; all.len()];
        for (k, v) in both.iter_mut().enumerate() {
            *v = fx[around(&fx, k)] + fy[around(&fy, k)];
        }
        k = top(&both, first, all.len());
    }
    let (kx, ky) = (around(&fx, k), around(&fy, k));
    let fit = (fx[kx] + fy[ky]) / 2.0;
    let sy = height.map_or(all[ky], |h| tall / h as f64);
    let (Some(lx), Some(ly)) = (lines(&px, a.x, all[kx], None), lines(&py, a.y, sy, height.map(|h| h as usize))) else {
        return Err(none.into());
    };

    let (w, h) = (lx.len() as i32 - 1, ly.len() as i32 - 1);
    let mut g = Image::new(w, h);
    let (mut clean, mut seen) = (0usize, 0usize);
    // The border of a block is mixed with the next one.
    let inner = |a: i32, b: i32, end: i32| {
        let m = ((b - a) / 5).max(((b - a) >= 3) as i32);
        (a + m, (b - m).max(a + m + 1).min(end))
    };
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, -1, -1);
    let mut full: Vec<Rgba> = vec![];
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (inner(lx[x as usize], lx[x as usize + 1], i.w), inner(ly[y as usize], ly[y as usize + 1], i.h));
            let mut n = 0;
            full.clear();
            for v in v.0..v.1 {
                for u in u.0..u.1 {
                    n += 1;
                    if !a.empty[(v * i.w + u) as usize] {
                        full.push(i.get(u, v));
                    }
                }
            }
            if full.len() * 2 <= n {
                continue;
            }
            let m = middle(&full);
            for c in &full {
                clean += (far(*c, m) < 32 * 32) as usize;
            }
            seen += full.len();
            set(&mut g, x, y, m);
        }
    }
    let pure = clean as f64 / seen.max(1) as f64;
    if height.is_none() && (fit < FIT + 12.0 / (w * h) as f64 || pure < PURE || h.max(w) < 8) {
        return Err(none.into());
    }
    if let Some(k) = a.key.filter(|k| vivid(*k)) {
        clean_edge(&mut g, k);
    }
    for y in 0..h {
        for x in 0..w {
            if g.get(x, y)[3] != 0 {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
        }
    }
    if x1 < 0 {
        return Err(none.into());
    }
    let mut o = Grid::new(x1 - x0 + 1, y1 - y0 + 1);
    if o.w.max(o.h) > 1024 {
        return Err(format!("this picture has {}x{} real pixels, and pixforge takes up to 1024x1024", o.w, o.h));
    }
    let (mut palette, mut labs, mut names) = (vec![], vec![], keys());
    for rgba in merge(&g, colors) {
        if let Some(key) = names.next() {
            palette.push(Color { key, rgba });
            labs.push(lab(rgba));
        }
    }
    for y in 0..o.h {
        for x in 0..o.w {
            let c = g.get(x + x0, y + y0);
            if c[3] != 0 {
                o.set(x, y, closest(&labs, &lab(c)).0 as u8 + 1);
            }
        }
    }
    let note = format!(
        "read as {}x{} pixels, each {:.1} x {:.1} in the picture, with {} colours: look at it before you go on",
        o.w,
        o.h,
        (lx[w as usize] - lx[0]) as f64 / w as f64,
        (ly[h as usize] - ly[0]) as f64 / h as f64,
        palette.len()
    );
    let s = Sprite {
        name: pf_io::clean(name, &[]),
        w: o.w,
        h: o.h,
        pivot: None,
        layers: vec!["main".into()],
        frames: vec![Frame { ms: 100, pivot: None, cels: vec![o] }],
        tags: vec![],
        strays: vec![],
        tile: false,
        line: 0,
    };
    Ok(Project { palette, sprites: vec![s], notes: vec![note], ..Default::default() })
}
