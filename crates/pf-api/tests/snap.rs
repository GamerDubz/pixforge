//! Sprites are painted the way image models do it, with uneven and noisy blocks, and have to come back.

use pf_core::{Project, Rgba, Sprite};
use pf_io::image::Image;

const GREEN: Rgba = [0, 255, 0, 255];

fn snap(data: &[u8], name: &str, height: Option<i32>, colors: usize) -> Result<Project, String> {
    pf_api::snap(name, data, &height.map_or("auto".into(), |h| h.to_string()), Some(colors))
}

struct Random(u32);
impl Random {
    /// From -0.5 to 0.5.
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 16) as f64 / 65536.0 - 0.5
    }
}

fn hero() -> (Project, Sprite) {
    let p = pf_dsl::parse(include_str!("../../../examples/hero.pix").replace('\r', "").as_str()).unwrap();
    let s = p.sprite("hero").unwrap().clone();
    (p, s)
}

/// Blocks of `cell` pixels, whose borders are off by up to `drift` of a block, with noise and soft borders.
fn paint(p: &Project, s: &Sprite, cell: f64, drift: f64, noise: f64, back: Rgba) -> Image {
    let (g, mut r) = (s.flat(0), Random(7));
    let mut borders = |n: i32| {
        let (mut l, mut off) = (vec![0.0f64], 0.0);
        for k in 1..=n + 6 {
            let d = r.next() * drift * cell;
            l.push(l[k as usize - 1] + cell + d - off);
            off = d;
        }
        l
    };
    let (bx, by) = (borders(g.w), borders(g.h));
    let find = |l: &[f64], q: i32| l.iter().filter(|b| **b <= q as f64 + 0.5).count() as i32 - 4;
    let mut i = Image::new(bx[bx.len() - 1] as i32, by[by.len() - 1] as i32);
    for y in 0..i.h {
        for x in 0..i.w {
            let v = g.get(find(&bx, x), find(&by, y));
            let c = if v == 0 { back } else { p.rgba(v) };
            i.put(
                x,
                y,
                [0, 1, 2, 3].map(|k| if k == 3 { 255 } else { (c[k] as f64 + r.next() * noise).clamp(0.0, 255.0) as u8 }),
            );
        }
    }
    if noise > 0.0 {
        let q = i.clone();
        for (x, y) in (1..i.h - 1).flat_map(|y| (1..q.w - 1).map(move |x| (x, y))) {
            let sum = |k: usize| {
                (-1..=1)
                    .flat_map(|a| (-1..=1).map(move |b| (a, b)))
                    .map(|(a, b)| q.get(x + a, y + b)[k] as i32 * (2 - a * a) * (2 - b * b))
                    .sum::<i32>()
            };
            i.put(x, y, [(sum(0) / 16) as u8, (sum(1) / 16) as u8, (sum(2) / 16) as u8, 255]);
        }
    }
    i
}

/// Pixels of `s` that differ from what was read, or the size if that is wrong. Both without their empty rim.
fn wrong(p: &Project, s: &Sprite, got: &Project) -> Result<usize, String> {
    let (a, b) = (s.flat(0), got.sprites[0].flat(0));
    let (x0, y0, w, h) = a.bounds().unwrap();
    if (w, h) != (b.w, b.h) {
        return Err(format!("{}x{} instead of {w}x{h}", b.w, b.h));
    }
    let same = |x: i32, y: i32| match (a.get(x + x0, y + y0), b.get(x, y)) {
        (0, 0) => true,
        (0, _) | (_, 0) => false,
        (v, q) => p.rgba(v).iter().zip(got.rgba(q)).all(|(a, b)| a.abs_diff(b) < 32),
    };
    Ok((0..h).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|q| !same(q.0, q.1)).count())
}

#[test]
fn sprites_come_back_from_pictures_of_them() {
    let (p, s) = hero();
    // 13.7 and 27.4 are easily taken for a third or a half of it.
    for cell in [5.3, 6.0, 9.3, 13.7, 21.5, 27.4, 41.0] {
        for (drift, noise) in [(0.0, 0.0), (0.0, 20.0), (0.15, 30.0), (0.3, 40.0)] {
            let i = paint(&p, &s, cell, drift, noise, GREEN);
            let got = snap(&i.png().unwrap(), "hero", None, 32).map_err(|e| format!("cell {cell} drift {drift}: {e}")).unwrap();
            assert_eq!(wrong(&p, &s, &got), Ok(0), "cell {cell}, drift {drift}, noise {noise}");
        }
    }
}

#[test]
fn the_height_can_be_given() {
    let (p, s) = hero();
    let h = s.flat(0).bounds().unwrap().3;
    let data = paint(&p, &s, 9.3, 0.15, 30.0, GREEN).png().unwrap();
    assert_eq!(wrong(&p, &s, &snap(&data, "hero", Some(h), 32).unwrap()), Ok(0));
    assert_eq!(snap(&data, "hero", Some(h * 2), 32).unwrap().sprites[0].h, h * 2);
    assert!(snap(&data, "hero", Some(900), 32).unwrap_err().contains("too small"));
}

#[test]
fn white_in_front_of_white_stays() {
    let p = pf_dsl::parse("palette k=#101018 w=#ffffff\nsprite a 10x10\n|..kkkkkk..\n|.kwwwwwwk.\n|kwwkwwkwwk\n|kwwkwwkwwk\n|kwwwwwwwwk\n|kwkwwwwkwk\n|kwwkkkkwwk\n|kwwwwwwwwk\n|.kwwwwwwk.\n|..kkkkkk..").unwrap();
    let s = p.sprites[0].clone();
    let i = paint(&p, &s, 12.4, 0.1, 10.0, [255, 255, 255, 255]);
    assert_eq!(wrong(&p, &s, &snap(&i.png().unwrap(), "a", None, 32).unwrap()), Ok(0));
}

#[test]
fn no_grid_is_said_and_not_made_up() {
    // Soft light and round shapes, as in a painting.
    let mut i = Image::new(400, 400);
    for (x, y) in (0..400).flat_map(|y| (0..400).map(move |x| (x, y))) {
        let (a, b) = (x as f64 - 200.0, y as f64 - 200.0);
        let d = (a * a + b * b).sqrt();
        let v = ((a * a * 0.0007).sin() + (b * b * 0.0005 + a * 0.03).cos()) * 40.0 + 120.0;
        let c = if d < 60.0 {
            [200, v as u8, 90, 255]
        } else if d < 150.0 {
            [v as u8, 80, 120, 255]
        } else {
            GREEN
        };
        i.put(x, y, c);
    }
    assert!(snap(&i.png().unwrap(), "a", None, 32).unwrap_err().contains("no pixel grid"));
    // A sprite of its real size, and a picture with nothing in it.
    let (p, s) = hero();
    assert!(snap(&paint(&p, &s, 1.0, 0.0, 0.0, GREEN).png().unwrap(), "a", None, 32).is_err());
    let mut i = Image::new(64, 64);
    i.fill(0, 0, 64, 64, GREEN);
    assert!(snap(&i.png().unwrap(), "a", None, 32).unwrap_err().contains("background"));
}

/// The picture that the tests of the program, the WASM and the npm package read. `cargo test -p pixforge-api --test snap -- --ignored` writes it.
#[test]
#[ignore = "writes a file"]
fn write_the_picture() {
    let (p, s) = hero();
    let i = paint(&p, &s, 9.3, 0.15, 30.0, GREEN);
    std::fs::create_dir_all("../../fixtures/pictures").unwrap();
    std::fs::write("../../fixtures/pictures/knight.png", i.png().unwrap()).unwrap();
}
