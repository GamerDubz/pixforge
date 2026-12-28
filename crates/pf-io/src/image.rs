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

    /// The whole picture in a box of this size, in the middle and with its own proportions. Each pixel is the average of
    /// what it covers.
    pub fn fit(&self, w: i32, h: i32) -> Image {
        let k = (w as f64 / self.w as f64).min(h as f64 / self.h as f64);
        let (fw, fh) = (((self.w as f64 * k).round() as i32).clamp(1, w), ((self.h as f64 * k).round() as i32).clamp(1, h));
        let mut o = Image::new(w, h);
        let span = |i: i32, n: i32, of: i32| {
            let a = (i as i64 * of as i64 / n as i64) as i32;
            (a, (((i + 1) as i64 * of as i64 + n as i64 - 1) / n as i64).max(a as i64 + 1) as i32)
        };
        for y in 0..fh {
            for x in 0..fw {
                let ((x0, x1), (y0, y1)) = (span(x, fw, self.w), span(y, fh, self.h));
                let (mut sum, mut n) = ([0u64; 4], 0);
                for q in (y0..y1).flat_map(|y| (x0..x1).map(move |x| self.get(x, y))) {
                    // An empty pixel has no colour to add.
                    (0..3).for_each(|i| sum[i] += q[i] as u64 * q[3] as u64);
                    sum[3] += q[3] as u64;
                    n += 1;
                }
                if sum[3] > 0 {
                    let c = |i: usize| ((sum[i] + sum[3] / 2) / sum[3]) as u8;
                    o.put(x + (w - fw) / 2, y + (h - fh) / 2, [c(0), c(1), c(2), ((sum[3] + n / 2) / n) as u8]);
                }
            }
        }
        o
    }

    pub fn from_png(data: &[u8]) -> Result<Image, String> {
        let fail = |e: png::DecodingError| format!("this PNG cannot be read: {e}");
        let mut d = png::Decoder::new_with_limits(std::io::Cursor::new(data), png::Limits { bytes: 1 << 26 });
        d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
        let mut d = d.read_info().map_err(fail)?;
        let (w, h) = (d.info().width, d.info().height);
        if w as u64 * h as u64 > 1 << 24 {
            return Err(format!("this picture is {w}x{h}, and the most is 16 million pixels"));
        }
        let mut buf = vec![0; d.output_buffer_size().ok_or("this PNG is too large")?];
        let size = d.next_frame(&mut buf).map_err(fail)?.color_type.samples();
        let data = if size == 2 { buf.chunks(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect() } else { buf };
        let mut i = Image::new(w as i32, h as i32);
        i.data.iter_mut().zip(data).for_each(|(a, b)| *a = b);
        Ok(i)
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
