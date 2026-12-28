//! Normal maps: which way each pixel faces, so that the lights of a game can shade a sprite.
//!
//! They come from the shapes and not from the colours, as the light that is painted there is not a form. The whole figure
//! is blown up like a balloon, and on it, less high, each part: what is on one layer and in one ramp. X goes right, Y up
//! and Z to the viewer, as Godot, Unity and OpenGL have it.
use crate::{Tileset, atlas::pack, image::Image};
use pf_core::*;

/// Faces the viewer.
const FLAT: Rgba = [128, 128, 255, 255];
/// How high the parts are on the figure.
const PART: f32 = 0.6;

/// The name of the normal map of a picture.
pub fn name(picture: &str) -> String {
    format!("{}-normals.png", picture.strip_suffix(".png").unwrap_or(picture))
}

/// The places above, right, below and left of every pixel; one behind the last place is where nothing is.
fn around(s: &Sprite, f: usize) -> Vec<[usize; 4]> {
    let none = (s.w * s.h) as usize;
    let place = |x: i32, y: i32| (y * s.w + x) as usize;
    let next = |i: usize, side: usize| {
        let (x, y) = (i as i32 % s.w, i as i32 / s.w);
        let (nx, ny) = [(x, y - 1), (x + 1, y), (x, y + 1), (x - 1, y)][side];
        if nx >= 0 && ny >= 0 && nx < s.w && ny < s.h {
            place(nx, ny)
        } else if !s.tile {
            none
        } else if s.frames.len() == 16 {
            // An autotile: the frame says on which sides the ground goes on.
            if f & (1 << side) == 0 { none } else { i }
        } else {
            // Any other tile stands next to itself.
            place(nx.rem_euclid(s.w), ny.rem_euclid(s.h))
        }
    };
    (0..none).map(|i| [0, 1, 2, 3].map(|side| next(i, side))).collect()
}

/// Heights of a skin that is held at the edges of every part and pushed out evenly: round for small parts, and flat in the
/// middle of large ones, the sooner the more it is held back everywhere. `pull` only says how fast it settles.
fn puff(near: &[[usize; 4]], part: &[usize], hold: f32, pull: f32) -> Vec<f32> {
    let mut u = vec![0.0f32; part.len()];
    // Neighbours in another part count as nothing, which is what the last place holds.
    let nothing = near.len();
    let inside: Vec<(usize, [usize; 4])> = (0..nothing)
        .filter(|i| part[*i] != 0)
        .map(|i| (i, near[i].map(|n| if part[n] == part[i] { n } else { nothing })))
        .collect();
    for _ in 0..300 {
        let mut most = 0.0f32;
        for (i, [a, b, c, d]) in &inside {
            let step = (u[*a] + u[*b] + u[*c] + u[*d] + 4.0) / (4.0 + hold) - u[*i];
            u[*i] += pull * step;
            most = most.max(step.abs());
        }
        if most < 0.0001 {
            break;
        }
    }
    u.iter().map(|v| v.max(0.0).sqrt()).collect()
}

/// The normals of one frame.
pub fn frame(p: &Project, s: &Sprite, f: usize) -> Image {
    let near = around(s, f);
    let mut parts = vec![0; near.len() + 1];
    for (l, g) in s.frames[f].cels.iter().enumerate() {
        for (o, v) in parts.iter_mut().zip(&g.data).filter(|q| *q.1 != 0) {
            let ramp = p.ramps.iter().position(|r| r.contains(v)).map_or(0, |r| r + 1);
            *o = 1 + l * (p.ramps.len() + 1) + ramp;
        }
    }
    let whole: Vec<usize> = parts.iter().map(|v| (*v != 0) as usize).collect();
    let (hold, pull) = if s.tile { (0.15, 1.5) } else { (0.002, 1.85) };
    let mut h = puff(&near, &whole, hold, pull);
    h.iter_mut().zip(puff(&near, &parts, 0.15, 1.5)).for_each(|(a, b)| *a += PART * b);

    let mut o = Image::new(s.w, s.h);
    o.fill(0, 0, s.w, s.h, FLAT);
    for (i, side) in near.iter().enumerate().filter(|(i, _)| parts[*i] != 0) {
        let [up, right, down, left] = side.map(|n| h[n]);
        // The normal leans to where it goes down.
        let (x, y) = ((left - right) / 2.0, (down - up) / 2.0);
        let n = (x * x + y * y + 1.0).sqrt();
        let c = |v: f32| (128.0 + (v / n * 127.0).round()) as u8;
        o.put(i as i32 % s.w, i as i32 / s.w, [c(x), c(y), c(1.0), 255]);
    }
    o
}

/// For the picture that `pack` makes of the same sprites.
pub fn packed(p: &Project, sprites: &[&Sprite]) -> Result<Image, String> {
    let (picture, at) = pack(p, sprites)?;
    let mut o = Image::new(picture.w, picture.h);
    o.fill(0, 0, o.w, o.h, FLAT);
    let frames = sprites.iter().flat_map(|s| (0..s.frames.len()).map(move |f| (s, f)));
    for (i, (s, f)) in frames.enumerate().filter(|(i, _)| !at[..*i].contains(&at[*i])) {
        o.image(&frame(p, s, f), at[i].0, at[i].1);
    }
    Ok(o)
}

/// For the picture of a tileset. Tiles without a sprite are flat.
pub fn tiles(p: &Project, m: &Map, t: &Tileset) -> Image {
    let mut o = t.image();
    o.fill(0, 0, o.w, o.h, FLAT);
    for n in 0..t.tiles.len() {
        let Some(i) = t.cells.iter().position(|c| *c == Some(n)).map(|i| i as i32) else { continue };
        let (x, y) = (i % m.w, i / m.w);
        if let Some(s) = m.at(x, y).sprite.as_ref().and_then(|s| p.sprite(s)) {
            let (n, f) = (n as i32, m.frame(x, y, s));
            o.image(&frame(p, s, f), n % t.columns * t.size, n / t.columns * t.size);
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sprite(w: i32, h: i32, tile: bool, drawn: impl Fn(i32, i32) -> u8) -> (Project, Sprite) {
        let mut g = Grid::new(w, h);
        (0..h).for_each(|y| (0..w).for_each(|x| assert!(g.set(x, y, drawn(x, y)))));
        let color = |key| Color { key, rgba: [9, 9, 9, 255] };
        let p = Project { palette: vec![color('a'), color('b')], ramps: vec![vec![1, 2]], ..Default::default() };
        let frames = vec![Frame { ms: 100, pivot: None, cels: vec![g] }];
        let s = Sprite {
            name: "s".into(),
            w,
            h,
            pivot: None,
            layers: vec!["l".into()],
            frames,
            tags: vec![],
            strays: vec![],
            tile,
            line: 0,
        };
        (p, s)
    }

    #[test]
    fn a_ball_faces_away_from_its_middle() {
        let ball = |x: i32, y: i32| ((x - 7) * (x - 7) + (y - 7) * (y - 7) <= 36) as u8;
        let (p, s) = sprite(15, 15, false, ball);
        let i = frame(&p, &s, 0);
        assert_eq!(i.get(7, 7), FLAT);
        assert_eq!(i.get(0, 0), FLAT);
        // Red is right, green is up.
        assert!(i.get(12, 7)[0] > 180 && i.get(2, 7)[0] < 75);
        assert!(i.get(7, 2)[1] > 180 && i.get(7, 12)[1] < 75);
    }

    #[test]
    fn painted_light_is_not_a_form() {
        let square = |x: i32, y: i32| x > 0 && y > 0 && x < 11 && y < 11;
        let (p, plain) = sprite(12, 12, false, |x, y| square(x, y) as u8);
        let (_, shaded) = sprite(12, 12, false, |x, y| square(x, y) as u8 * (1 + (x + y > 11) as u8));
        assert_eq!(frame(&p, &plain, 0), frame(&p, &shaded, 0));
    }

    #[test]
    fn a_full_tile_is_flat_so_that_the_ground_has_no_seams() {
        let (p, s) = sprite(16, 16, true, |_, _| 1);
        assert!(frame(&p, &s, 0).data.chunks(4).all(|c| c == FLAT));
    }

    #[test]
    fn the_open_side_of_the_ground_faces_out() {
        let (p, mut s) = sprite(16, 16, true, |_, _| 1);
        s.frames = vec![s.frames[0].clone(); 16];
        // Frame 14 is open above only, frame 15 nowhere.
        let i = frame(&p, &s, 14);
        assert!(i.get(8, 0)[1] > 160);
        assert_eq!((i.get(0, 15), i.get(15, 15)), (FLAT, FLAT));
        assert!(frame(&p, &s, 15).data.chunks(4).all(|c| c == FLAT));
    }

    #[test]
    fn a_plank_goes_on_to_the_sides_and_not_above() {
        let (p, s) = sprite(16, 16, true, |_, y| (y < 4) as u8);
        let i = frame(&p, &s, 0);
        assert!(i.get(0, 0)[1] > 160 && i.get(0, 3)[1] < 96);
        assert_eq!((i.get(0, 0)[0], i.get(15, 0)[0]), (128, 128));
    }
}
