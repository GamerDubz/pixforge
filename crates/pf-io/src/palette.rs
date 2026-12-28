//! Palettes in the files that other programs share them in: `.hex` (Lospec), `.gpl` (GIMP, Aseprite) and `.pal` (JASC, as
//! Paint Shop Pro and Aseprite write it).
use pf_core::{color::hex, *};
use std::fmt::Write;

/// The keys for colours without a name: those of the named palettes first.
const KEYS: &str = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

pub fn read(text: &str) -> Result<Project, String> {
    if text.starts_with("RIFF") {
        return Err("this .pal is the RIFF format of Windows: save it as a JASC palette or as .gpl".into());
    }
    let (gimp, jasc) = (text.trim_start().starts_with("GIMP Palette"), text.trim_start().starts_with("JASC-PAL"));
    let mut l: Vec<Rgba> = vec![];
    for (n, line) in text.lines().enumerate().skip(if jasc { 3 } else { 0 }) {
        let line = line.trim();
        let c = if gimp || jasc {
            if line.is_empty() || line.starts_with('#') || line.contains(':') || line.starts_with("GIMP") {
                continue;
            }
            let v: Vec<u8> = line.split_whitespace().take(3).map_while(|w| w.parse().ok()).collect();
            if let [r, g, b] = v[..] { Some([r, g, b, 255]) } else { None }
        } else {
            if line.is_empty() || line.starts_with(';') {
                continue;
            }
            color::parse_hex(&format!("#{}", line.trim_start_matches('#')))
        };
        let c = c.ok_or_else(|| format!("line {}: `{line}` is not a colour", n + 1))?;
        if !l.contains(&c) {
            l.push(c);
        }
    }
    if l.is_empty() || l.len() > 255 {
        return Err(format!("a palette has 1 to 255 colours, and this one has {}", l.len()));
    }
    // Beyond the letters, any characters that a row of pixels can hold.
    let keys = KEYS.chars().chain(('\u{a1}'..).filter(|c| c.is_alphabetic()));
    let palette = l.into_iter().zip(keys).map(|(rgba, key)| Color { key, rgba }).collect();
    Ok(Project { palette, ..Default::default() })
}

pub fn write(p: &Project, name: &str, file: &str) -> Result<String, String> {
    if p.palette.is_empty() {
        return Err("there is no palette in this file".into());
    }
    let mut o = String::new();
    if file.ends_with(".gpl") {
        let _ = write!(o, "GIMP Palette\nName: {name}\nColumns: 8\n#\n");
    } else if file.ends_with(".pal") {
        let _ = write!(o, "JASC-PAL\r\n0100\r\n{}\r\n", p.palette.len());
    }
    for c in &p.palette {
        let [r, g, b, _] = c.rgba;
        let _ = match file.rsplit('.').next() {
            Some("gpl") => writeln!(o, "{r:3} {g:3} {b:3}\t{}", c.key),
            Some("pal") => write!(o, "{r} {g} {b}\r\n"),
            _ => writeln!(o, "{}", &hex(c.rgba)[1..]),
        };
    }
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        let p = read("; Lospec\n1a1c2c\n5D275D\n#b13e53\n").unwrap();
        assert_eq!(p.palette.iter().map(|c| c.key).collect::<String>(), "012");
        assert_eq!(p.palette[1].rgba, [0x5d, 0x27, 0x5d, 255]);
        for f in ["a.hex", "a.gpl", "a.pal"] {
            assert_eq!(read(&write(&p, "a", f).unwrap()).unwrap().palette, p.palette, "{f}");
        }
        assert_eq!(write(&p, "a", "a.pal").unwrap(), "JASC-PAL\r\n0100\r\n3\r\n26 28 44\r\n93 39 93\r\n177 62 83\r\n");
        assert!(read("GIMP Palette\nName: x\n 12 300 4\n").unwrap_err().contains("line 3"));
        assert!(read("RIFF....PAL ").is_err() && read("").is_err());
    }
}
