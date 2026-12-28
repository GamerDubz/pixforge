//! Colour arithmetic for shading.
use crate::Rgba;

/// Lightness (0 to 1) and the two colour axes of OKLab, where equal steps look equal.
pub fn lab(c: Rgba) -> [f32; 3] {
    let lin = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let [r, g, b] = [lin(c[0]), lin(c[1]), lin(c[2])];
    let l = (0.41222147 * r + 0.53633254 * g + 0.051445995 * b).cbrt();
    let m = (0.2119035 * r + 0.6806995 * g + 0.10739696 * b).cbrt();
    let s = (0.08830246 * r + 0.28171884 * g + 0.6299787 * b).cbrt();
    let a = 1.9779985 * l - 2.4285922 * m + 0.4505937 * s;
    let bb = 0.025904037 * l + 0.78277177 * m - 0.80867577 * s;
    [0.21045426 * l + 0.7936178 * m - 0.004072047 * s, a, bb]
}

/// Lightness, chroma and hue (in turns).
fn to_lch(c: Rgba) -> [f32; 3] {
    let [l, a, b] = lab(c);
    [l, a.hypot(b), b.atan2(a) / std::f32::consts::TAU]
}

fn from_lch([l, c, h]: [f32; 3]) -> Rgba {
    let (a, b) = (c * (h * std::f32::consts::TAU).cos(), c * (h * std::f32::consts::TAU).sin());
    let l_ = (l + 0.39633778 * a + 0.21580376 * b).powi(3);
    let m_ = (l - 0.105561346 * a - 0.06385417 * b).powi(3);
    let s_ = (l - 0.08948418 * a - 1.2914855 * b).powi(3);
    let gam = |v: f32| {
        let v = v.clamp(0.0, 1.0);
        let v = if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (v * 255.0).round() as u8
    };
    [
        gam(4.0767417 * l_ - 3.3077116 * m_ + 0.23096994 * s_),
        gam(-1.268438 * l_ + 2.6097574 * m_ - 0.34131938 * s_),
        gam(-0.0041960863 * l_ - 0.7034186 * m_ + 1.7076147 * s_),
        255,
    ]
}

/// How light a colour looks, from 0 to 1.
pub fn lightness(c: Rgba) -> f32 {
    lab(c)[0]
}

/// `n` colours from dark to light with `base` in the middle. Shadows turn towards blue and lights towards yellow.
pub fn ramp(base: Rgba, n: usize) -> Vec<Rgba> {
    let [l, c, h] = to_lch(base);
    // Turns towards a hue by the shorter way, by a part of the way.
    let turn = |to: f32, part: f32| {
        let d = (to - h + 0.5).rem_euclid(1.0) - 0.5;
        h + d * part
    };
    let mid = (n - 1) as f32 / 2.0;
    (0..n)
        .map(|i| {
            let t = if n == 1 { 0.0 } else { (i as f32 - mid) / mid.max(1.0) };
            if t.abs() < 1e-6 {
                return base;
            }
            // Grey stays grey.
            let hue = if c < 0.02 {
                h
            } else if t < 0.0 {
                turn(0.75, -t * 0.22)
            } else {
                turn(0.27, t * 0.22)
            };
            let light = if t < 0.0 { l + t * (l - 0.16).max(0.0) * 0.72 } else { l + t * (0.97 - l).max(0.0) * 0.75 };
            from_lch([light, c * (1.0 - t.abs() * 0.25), hue])
        })
        .collect()
}

pub fn parse_hex(s: &str) -> Option<Rgba> {
    let s = s.strip_prefix('#')?;
    if !s.is_ascii() {
        return None;
    }
    let one = |i: usize, n: usize| u8::from_str_radix(s.get(i * n..i * n + n)?, 16).ok().map(|v| if n == 1 { v * 17 } else { v });
    let n = match s.len() {
        3 => 1,
        6 => 2,
        _ => return None,
    };
    Some([one(0, n)?, one(1, n)?, one(2, n)?, 255])
}

pub fn hex(c: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// Palettes that have a name. Their colours get the keys 0-9 and a-f.
pub const PALETTES: [(&str, &str); 3] = [
    ("pico8", "000000 1d2b53 7e2553 008751 ab5236 5f574f c2c3c7 fff1e8 ff004d ffa300 ffec27 00e436 29adff 83769c ff77a8 ffccaa"),
    (
        "sweetie16",
        "1a1c2c 5d275d b13e53 ef7d57 ffcd75 a7f070 38b764 257179 29366f 3b5dc9 41a6f6 73eff7 f4f4f4 94b0c2 566c86 333c57",
    ),
    ("gameboy", "0f380f 306230 8bac0f 9bbc0f"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ramp_keeps_its_base_and_gets_lighter() {
        for base in [[0xb1, 0x3e, 0x53, 255], [0x38, 0xb7, 0x64, 255], [128, 128, 128, 255], [0x41, 0xa6, 0xf6, 255]] {
            let r = ramp(base, 5);
            assert_eq!(r[2], base);
            assert!(r.windows(2).all(|p| lightness(p[0]) + 0.02 < lightness(p[1])), "{r:?}");
        }
        // Grey has no hue that could turn.
        assert!(ramp([128, 128, 128, 255], 5).iter().all(|c| c[0].abs_diff(c[2]) <= 1));
    }

    #[test]
    fn colors_survive_the_way_there_and_back() {
        for c in [[255, 0, 0, 255], [0, 255, 0, 255], [12, 200, 99, 255], [255, 255, 255, 255], [0, 0, 0, 255]] {
            let back = from_lch(to_lch(c));
            assert!(c.iter().zip(back).all(|(a, b)| a.abs_diff(b) <= 1), "{c:?} {back:?}");
        }
    }

    #[test]
    fn hex_codes() {
        assert_eq!(parse_hex("#1a1c2c"), Some([0x1a, 0x1c, 0x2c, 255]));
        assert_eq!(parse_hex("#f0a"), Some([255, 0, 170, 255]));
        for bad in ["1a1c2c", "#12", "#12345g", "#é12"] {
            assert_eq!(parse_hex(bad), None);
        }
    }
}
