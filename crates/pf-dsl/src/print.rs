//! Writes a project as pix-pipe, so that reading and drawing work on the same rows.
use pf_core::{color::hex, *};
use std::fmt::Write;

pub fn rows(p: &Project, g: &Grid) -> String {
    let mut o = String::with_capacity(g.data.len() + g.h as usize * 2);
    for r in g.data.chunks(g.w.max(1) as usize) {
        o.push('|');
        o.extend(r.iter().map(|v| p.key(*v)));
        o.push('\n');
    }
    o
}

pub fn print(p: &Project) -> String {
    let mut o = String::new();
    for x in &p.notes {
        let _ = writeln!(o, "# note: {x}");
    }
    for l in p.palette.chunks(8) {
        o += "palette";
        for c in l {
            let _ = write!(o, " {}={}", c.key, hex(c.rgba));
        }
        o += "\n";
    }
    for r in &p.ramps {
        let _ = writeln!(o, "ramp {}", r.iter().map(|v| p.key(*v)).collect::<String>());
    }
    for s in &p.sprites {
        let pivot = |q: Option<(i32, i32)>| q.map_or(String::new(), |(x, y)| format!(" pivot {x},{y}"));
        let _ = writeln!(o, "\nsprite {} {}x{}{}{}", s.name, s.w, s.h, pivot(s.pivot), if s.tile { " tile" } else { "" });
        let named = s.layers.len() != 1 || s.layers[0] != "main";
        for (i, f) in s.frames.iter().enumerate() {
            if s.frames.len() > 1 || f.ms != 100 || f.pivot.is_some() {
                let _ = writeln!(o, "frame {}{}", f.ms, pivot(f.pivot));
            }
            for (l, g) in f.cels.iter().enumerate() {
                // A layer that is not written stays as it was in the frame before.
                if i > 0 && s.frames[i - 1].cels[l] == *g {
                    continue;
                }
                if named {
                    let _ = writeln!(o, "layer {}", s.layers[l]);
                }
                if i > 0 || g.data.iter().any(|v| *v != 0) || !named {
                    o += &rows(p, g);
                }
            }
        }
        for t in &s.tags {
            let play = match t.play {
                Play::Forward => "",
                Play::Reverse => " reverse",
                Play::Pingpong => " pingpong",
            };
            let end = [if t.once { " once" } else { "" }, if t.air { " air" } else { "" }].concat();
            let _ = writeln!(o, "tag {} {}-{}{play}{end}", t.name, t.from + 1, t.to + 1);
        }
    }
    for m in &p.maps {
        let _ = writeln!(o, "\nmap {} tile {}", m.name, m.tile);
        let q = m.player;
        let more: String =
            [(q.drop, " drop"), (q.double, " double"), (q.wall, " wall")].iter().filter(|a| a.0).map(|a| a.1).collect();
        let _ =
            writeln!(o, "player {}x{} jump {} gap {}{more}", q.collider_w, q.collider_h, q.jump_height_tiles, q.max_gap_tiles);
        for t in &m.tiles {
            let _ = write!(o, "tile {} {}", t.key, t.kind.name());
            if let Some(s) = &t.sprite {
                let _ = write!(o, " {s}{}", if t.auto { " auto" } else { "" });
            }
            o += "\n";
        }
        for r in m.cells.chunks(m.w.max(1) as usize) {
            o.push('|');
            o.extend(r.iter().map(|c| m.tiles[*c as usize].key));
            o.push('\n');
        }
    }
    o
}
