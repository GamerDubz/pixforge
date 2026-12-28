//! `.aseprite` files against a second reader, and there and back.

use asefile::AsepriteFile;
use pf_core::*;

/// What another reader sees in one frame.
fn other(f: &AsepriteFile, i: u32) -> Vec<u8> {
    f.frame(i).image().into_raw()
}

fn ours(p: &Project, s: &Sprite, i: usize) -> Vec<u8> {
    s.flat(i).data.iter().flat_map(|v| p.rgba(*v)).collect()
}

fn same(a: &[u8], b: &[u8], what: &str) {
    assert_eq!(a.len(), b.len(), "{what}");
    for (i, (a, b)) in a.chunks(4).zip(b.chunks(4)).enumerate() {
        assert!(a == b || (a[3] == 0 && b[3] == 0), "{what}: pixel {i} is {a:?} here and {b:?} there");
    }
}

/// Files saved by Aseprite, from its own tests.
#[test]
fn reads_what_aseprite_wrote() {
    let mut seen = 0;
    for e in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/aseprite")).unwrap() {
        let path = e.unwrap().path();
        if path.extension().is_none_or(|e| e != "aseprite") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let data = std::fs::read(&path).unwrap();
        let p = pf_io::ase::read(&data, "x").unwrap_or_else(|e| panic!("{name}: {e}"));
        let s = &p.sprites[0];
        seen += 1;
        // The other reader does not know everything that newer versions write.
        let Ok(Ok(f)) = std::panic::catch_unwind(|| AsepriteFile::read(&data[..])) else {
            eprintln!("{name}: the other reader cannot read this one");
            continue;
        };
        assert_eq!((f.width(), f.height(), f.num_frames() as usize), (s.w as usize, s.h as usize, s.frames.len()), "{name}");
        assert_eq!(f.num_tags() as usize, s.tags.len(), "{name}");
        // Where a pixel is half transparent we keep the solid colour and a note about it.
        if s.strays.iter().all(|s| s.kind != StrayKind::Alpha) {
            for i in 0..s.frames.len() {
                same(&ours(&p, s, i), &other(&f, i as u32), &format!("{name} frame {}", i + 1));
            }
        }
        // And written again it is still the same.
        let q = pf_io::ase::read(&pf_io::ase::write_sprite(&p, s).unwrap(), "x").unwrap();
        for i in 0..s.frames.len() {
            same(&ours(&p, s, i), &ours(&q, &q.sprites[0], i), &format!("{name} written again, frame {}", i + 1));
        }
    }
    assert_eq!(seen, 19);
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as u32 % n
    }
}

/// Any sprite comes back exactly as it was, and the other reader sees the same picture.
#[test]
fn there_and_back() {
    let mut r = Rng(0x9e37_79b9_7f4a_7c15);
    for round in 0..300 {
        let mut p = Project::default();
        for k in keys().take(1 + r.below(60) as usize) {
            let rgba = [r.below(256) as u8, r.below(256) as u8, r.below(256) as u8, 255];
            if p.palette.iter().all(|c| c.rgba != rgba) {
                p.palette.push(Color { key: k, rgba });
            }
        }
        let n = p.palette.len() as u32;
        let (w, h) = (1 + r.below(24) as i32, 1 + r.below(24) as i32);
        let layers = 1 + r.below(4) as usize;
        let mut frames: Vec<Frame> = vec![];
        for _ in 0..1 + r.below(6) {
            let mut cels = vec![];
            for l in 0..layers {
                let mut g = Grid::new(w, h);
                match r.below(4) {
                    0 => {}
                    1 if !frames.is_empty() => g = frames[frames.len() - 1].cels[l].clone(),
                    _ => g.data.iter_mut().for_each(|v| *v = if r.below(3) == 0 { 0 } else { 1 + r.below(n) as u8 }),
                }
                cels.push(g);
            }
            let pivot = (r.below(4) == 0).then(|| (r.below(30) as i32 - 3, r.below(30) as i32 - 3));
            frames.push(Frame { ms: 1 + r.below(900) as u16, pivot, cels });
        }
        let last = frames.len() - 1;
        let tags = (0..r.below(3))
            .map(|i| {
                let from = r.below(last as u32 + 1) as usize;
                let play = [Play::Forward, Play::Reverse, Play::Pingpong][r.below(3) as usize];
                Tag { name: format!("t{i}"), from, to: last, play, once: r.below(2) == 0, air: r.below(2) == 0 }
            })
            .collect();
        let pivot = Some((r.below(20) as i32, r.below(20) as i32));
        // A pivot like the sprite's own is no pivot of the frame.
        frames.iter_mut().for_each(|f| f.pivot = f.pivot.filter(|q| Some(*q) != pivot));
        if n >= 3 {
            p.ramps.push(vec![1, 2, 3]);
        }
        let layers = (0..layers).map(|i| format!("l{i}")).collect();
        let mut s =
            Sprite { name: "x".into(), w, h, pivot, layers, frames, tags, strays: vec![], tile: r.below(5) == 0, line: 0 };
        // The sprite's pivot is that of its first frame.
        if let Some(q) = s.frames[0].pivot.take() {
            s.pivot = Some(q);
            s.frames.iter_mut().for_each(|f| f.pivot = f.pivot.filter(|p| *p != q));
        }
        p.sprites.push(s);
        let data = pf_io::ase::write_sprite(&p, &p.sprites[0]).unwrap();
        assert_eq!(pf_io::ase::read(&data, "x").unwrap(), p, "round {round}");
        let f = AsepriteFile::read(&data[..]).unwrap();
        for i in 0..p.sprites[0].frames.len() {
            same(&ours(&p, &p.sprites[0], i), &other(&f, i as u32), &format!("round {round} frame {i}"));
            assert_eq!(f.frame(i as u32).duration(), p.sprites[0].frames[i].ms as u32);
        }
        // The same through text.
        let t = pf_dsl::parse(&pf_dsl::print(&p)).unwrap_or_else(|e| panic!("round {round}: {}\n{}", e[0], pf_dsl::print(&p)));
        let mut t = t;
        t.sprites[0].line = 0;
        assert_eq!(t, p, "round {round}, as text:\n{}", pf_dsl::print(&p));
    }
}

/// A tilemap file shows the same picture in the other reader as the map itself.
#[test]
fn map_as_tilemap() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/hero.pix")).unwrap();
    let p = pf_dsl::parse(&text).unwrap();
    let m = &p.maps[0];
    let f = AsepriteFile::read(&pf_io::ase::write_map(&p, m).unwrap()[..]).unwrap();
    let mut want = pf_io::image::Image::new(m.w * 16, m.h * 16);
    for things in [false, true] {
        for y in 0..m.h {
            for x in 0..m.w {
                if m.kind(x, y).marker() != things {
                    continue;
                }
                if things {
                    pf_io::view::marker(&mut want, &p, m, x, y, 1);
                } else if let Some(t) = pf_io::tile_image(&p, m, x, y) {
                    want.image(&t, x * 16, y * 16);
                }
            }
        }
    }
    same(&want.data, &other(&f, 0), "level1");
    assert_eq!(f.num_layers(), 4);
}

#[test]
fn what_is_left_out_is_named() {
    let read = |f: &str| {
        let data = std::fs::read(format!("{}/tests/aseprite/{f}.aseprite", env!("CARGO_MANIFEST_DIR"))).unwrap();
        pf_io::ase::read(&data, f).unwrap()
    };
    let p = read("groups2");
    assert!(p.notes.iter().any(|n| n.starts_with("groups are left out")), "{:?}", p.notes);
    // The notes are comments in the text, and never more than that.
    let text = pf_dsl::print(&p);
    assert!(text.ends_with(&pf_dsl::print(&pf_dsl::parse(&text).unwrap())));
    assert!(read("slices").notes.iter().any(|n| n.starts_with("slices are left out")));
    assert_eq!(read("2f-index-3x3").notes, Vec::<String>::new());
}
