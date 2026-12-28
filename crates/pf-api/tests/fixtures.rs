//! Every file in `fixtures` says in its first lines what must be found in it: `# want: CODE SPRITE[/LAYER] FRAME X,Y`,
//! `# want: CODE MAP X,Y`, or `# want: ok`.

use pf_api::{What, check, core::Level};
use std::path::Path;

fn run(folder: &str) -> usize {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(folder);
    let (mut n, mut bad) = (0, vec![]);
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap().replace('\r', "");
        let mut want: Vec<&str> = text.lines().filter_map(|l| l.strip_prefix("# want: ")).filter(|w| *w != "ok").collect();
        assert!(text.contains("# want: "), "{} does not say what it wants", path.display());
        let name = path.file_stem().unwrap().to_string_lossy();
        n += 1;
        let p = match pf_api::text(&text) {
            Ok(p) => p,
            Err(e) => {
                bad.push(format!("{name}: {e}"));
                continue;
            }
        };
        let r = check(&p, What::All);
        let mut got: Vec<String> = r
            .findings
            .iter()
            .filter(|f| f.level != Level::Info)
            .map(|f| {
                let layer = if f.layer.is_empty() { String::new() } else { format!("/{}", f.layer) };
                let frame = f.frame.map_or(String::new(), |n| format!("{n} "));
                format!("{} {}{}{layer} {frame}{},{}", f.code, f.sprite, f.map, f.x, f.y)
            })
            .collect();
        want.sort_unstable();
        got.sort_unstable();
        if want != got {
            bad.push(format!("{name}:\n  want {want:?}\n  got  {got:?}"));
        }
        // What is written as text again says the same, apart from what fell off and is gone.
        if text.contains("# want: clipped") {
            continue;
        }
        let again = pf_api::text(&pf_api::print(&p)).unwrap_or_else(|e| panic!("{name}, printed: {e}"));
        let codes = |r: &pf_api::Report| r.findings.iter().map(|f| (f.code, f.x, f.y)).collect::<Vec<_>>();
        assert_eq!(codes(&check(&again, What::All)), codes(&r), "{name}, printed");
    }
    assert!(bad.is_empty(), "{} of {n} are different:\n{}", bad.len(), bad.join("\n"));
    n
}

#[test]
fn sprites() {
    assert!(run("sprites") >= 25);
}

#[test]
fn maps() {
    assert!(run("maps") >= 20);
}

#[test]
fn example_is_clean() {
    let p = pf_api::text(include_str!("../../../examples/hero.pix")).unwrap();
    let r = check(&p, What::All);
    assert!(r.ok && r.findings.is_empty(), "{}", pf_api::report_text(&r));
}
