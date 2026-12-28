//! Findings for the places where a reviewer reads them: notes on the lines of a pull request, and SARIF.
use crate::Report;
use pf_core::*;
use serde_json::{Value, json};

/// The line and column of a finding in pix-pipe text. A map has one row of text for each row of tiles, so the place is
/// exact; what is found in a sprite is put on the line where the sprite begins.
fn place(text: &str, f: &Finding) -> Option<(usize, usize)> {
    let (word, name) = if f.sprite.is_empty() { ("map", &f.map) } else { ("sprite", &f.sprite) };
    let head = text.lines().position(|l| {
        let mut w = l.split_whitespace();
        w.next() == Some(word) && w.next() == Some(name)
    })?;
    let row = || {
        let l = text.lines().enumerate().skip(head + 1).filter(|l| l.1.starts_with('|')).nth(usize::try_from(f.y).ok()?)?;
        (l.1.chars().count() > f.x as usize + 1).then_some((l.0 + 1, f.x as usize + 2))
    };
    // A finding without a place, such as a goal that is not there, is at 0, 0.
    Some(if word == "map" { row() } else { None }.unwrap_or((head + 1, 1)))
}

fn message(f: &Finding) -> String {
    let mut o = if f.sprite.is_empty() { format!("{} ({}, {})", f.map, f.x, f.y) } else { f.sprite.clone() };
    if !f.sprite.is_empty() {
        if !f.layer.is_empty() {
            o += &format!("/{}", f.layer);
        }
        if let Some(n) = f.frame {
            o += &format!(" frame {n}");
        }
        o += &format!(" ({}, {})", f.x, f.y);
    }
    o += &format!(": {}", f.message);
    if !f.fix.is_empty() {
        o += &format!(". Fix: {}", f.fix);
    }
    o
}

/// Lines that GitHub Actions turns into notes on the changed files. `files` are the reports with the name and, for
/// pix-pipe, the text of each file.
pub fn annotations(files: &[(&str, &str, &Report)]) -> String {
    let safe = |s: &str| s.replace('%', "%25").replace('\r', "%0D").replace('\n', "%0A");
    let mut o = String::new();
    for (name, text, r) in files {
        let name = safe(&name.replace('\\', "/")).replace(':', "%3A").replace(',', "%2C");
        for f in &r.findings {
            let level = match f.level {
                Level::Error => "error",
                Level::Warning => "warning",
                Level::Info => "notice",
            };
            let at = place(text, f).map_or(String::new(), |(l, c)| format!(",line={l},col={c}"));
            o += &format!("::{level} file={name}{at},title=pixforge {}::{}\n", f.code, safe(&message(f)));
        }
        if !r.replay.is_empty() && !r.ok {
            o += &format!("::error file={name},title=pixforge replay::{}\n", safe(&r.replay));
        }
    }
    o
}

/// SARIF 2.1.0, which GitHub code scanning and many editors read.
pub fn sarif(files: &[(&str, &str, &Report)], version: &str) -> String {
    let mut rules: Vec<&str> = files.iter().flat_map(|f| f.2.findings.iter().map(|f| f.code)).collect();
    rules.sort_unstable();
    rules.dedup();
    let results: Vec<Value> = files
        .iter()
        .flat_map(|(name, text, r)| r.findings.iter().map(move |f| (name, text, f)))
        .map(|(name, text, f)| {
            let level = match f.level {
                Level::Error => "error",
                Level::Warning => "warning",
                Level::Info => "note",
            };
            let mut at = json!({ "artifactLocation": { "uri": uri(name) } });
            if let Some((l, c)) = place(text, f) {
                at["region"] = json!({ "startLine": l, "startColumn": c });
            }
            // Stays the same when lines are added above.
            let print = format!("{}:{}{}/{}:{}:{},{}", f.code, f.sprite, f.map, f.layer, f.frame.unwrap_or(0), f.x, f.y);
            json!({
                "ruleId": f.code, "level": level, "message": { "text": message(f) },
                "locations": [{ "physicalLocation": at }], "partialFingerprints": { "pixforge/v1": print }
            })
        })
        .collect();
    let rules: Vec<Value> = rules.iter().map(|r| json!({ "id": r })).collect();
    json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json", "version": "2.1.0",
        "runs": [{
            "tool": { "driver": {
                "name": "pixforge", "version": version, "informationUri": "https://github.com/GamerDubz/pixforge", "rules": rules
            } },
            "columnKind": "unicodeCodePoints", "results": results
        }]
    })
    .to_string()
        + "\n"
}

fn uri(name: &str) -> String {
    let mut o = String::new();
    for b in name.replace('\\', "/").bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'.' | b'_' | b'-' | b'~' => o.push(b as char),
            _ => o += &format!("%{b:02X}"),
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{What, check, text};

    #[test]
    fn findings_are_on_their_lines() {
        let t = "# a level\nmap m tile 16\nplayer 1x1 jump 1 gap 1\n|@....G\n|#....#\n";
        let r = check(&text(t).unwrap(), What::All);
        let o = annotations(&[("levels\\a,b.pix", t, &r)]);
        assert!(o.contains("::error file=levels/a%2Cb.pix,line=4,col=7,title=pixforge impossible-gap::m (5, 0): "), "{o}");
        let s: Value = serde_json::from_str(&sarif(&[("a b.pix", t, &r)], "1")).unwrap();
        let l = &s["runs"][0]["results"][0]["locations"][0]["physicalLocation"];
        assert_eq!((l["artifactLocation"]["uri"].as_str(), l["region"]["startLine"].as_i64()), (Some("a%20b.pix"), Some(4)));
        // A file that is no text has no lines.
        assert!(annotations(&[("a.tmj", "", &r)]).starts_with("::error file=a.tmj,title="));
    }
}
