//! A picture in memory. Pixels are never blended, except where a colour is half transparent on purpose.
use pf_core::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub w: i32,
    pub h: i32,
    pub data: Vec<u8>,
}

impl Image {
    pub fn new(w: i32, h: i32) -> Self {
        Self { w, h, data: vec![0; (w as usize) * (h as usize) * 4] }
    }

    pub fn get(&self, x: i32, y: i32) -> Rgba {
        let i = ((y * self.w + x) * 4) as usize;
        self.data[i..i + 4].try_into().unwrap_or_default()
    }

    /// Draws over what is there; points outside are ignored.
    pub fn put(&mut self, x: i32, y: i32, c: Rgba) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || c[3] == 0 {
            return;
        }
        let i = (y as usize * self.w as usize + x as usize) * 4;
        let o = &mut self.data[i..i + 4];
        if c[3] == 255 || o[3] == 0 {
            o.copy_from_slice(&c);
            return;
        }
        for k in 0..3 {
            o[k] = ((c[k] as u32 * c[3] as u32 + o[k] as u32 * (255 - c[3] as u32) + 127) / 255) as u8;
        }
        o[3] = o[3].max(c[3]);
    }

    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgba) {
        for y in y.max(0)..(y + h).min(self.h) {
            for x in x.max(0)..(x + w).min(self.w) {
                self.put(x, y, c);
            }
        }
    }

    /// The edge of a box, `t` pixels thick, drawn inwards.
    pub fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, t: i32, c: Rgba) {
        self.fill(x, y, w, t, c);
        self.fill(x, y + h - t, w, t, c);
        self.fill(x, y + t, t, h - 2 * t, c);
        self.fill(x + w - t, y + t, t, h - 2 * t, c);
    }

    pub fn image(&mut self, i: &Image, x: i32, y: i32) {
        self.scaled(i, x, y, 1);
    }

    pub fn scaled(&mut self, i: &Image, x: i32, y: i32, n: i32) {
        for py in 0..i.h {
            for px in 0..i.w {
                let c = i.get(px, py);
                if c[3] != 0 {
                    self.fill(x + px * n, y + py * n, n, n, c);
                }
            }
        }
    }

    pub fn grid(&mut self, p: &Project, g: &Grid, x: i32, y: i32, n: i32) {
        for (px, py, v) in g.points().filter(|q| q.2 != 0) {
            self.fill(x + px * n, y + py * n, n, n, p.rgba(v));
        }
    }

    pub fn line(&mut self, a: (i32, i32), b: (i32, i32), t: i32, c: Rgba) {
        let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
        for i in 0..=n {
            self.fill(a.0 + (b.0 - a.0) * i / n - t / 2, a.1 + (b.1 - a.1) * i / n - t / 2, t, t, c);
        }
    }

    pub fn png(&self) -> Result<Vec<u8>, String> {
        let mut out = vec![];
        let mut e = png::Encoder::new(&mut out, self.w as u32, self.h as u32);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let r = e.write_header().and_then(|mut w| w.write_image_data(&self.data));
        r.map_err(|e| e.to_string())?;
        Ok(out)
    }
}
