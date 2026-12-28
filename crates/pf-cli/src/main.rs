//! The command line.
#![forbid(unsafe_code)]

mod files;
mod http;
mod mcp;
mod rpc;

use pf_api::{Pick, Report, View, What, check, core::*};
use std::process::ExitCode;

const HELP: &str = "\
pixforge makes pixel art and tilemaps from text, checks them, and writes files for game engines.

  pixforge eval FILE...                check everything: sprites and levels
  pixforge lint FILE...                craft mistakes in sprites (--palette FILE: only its colours are allowed;
                                       --style FILE: do they look like the sprites in there?)
  pixforge verify-map FILE...          can the levels be finished? (--player \"1x2 jump 3 gap 4 double wall\")
  pixforge export FILE -o OUT          .aseprite .png (atlas and JSON) .gif .tmj .ldtk .pix, or a folder/ for everything
                                       .hex .gpl .pal (palette) .tres .tscn (Godot), .inputs.json .replay.gif (keys that finish a level); --normals: also
                                       normal maps, so that lights in the game shade the sprites
  pixforge render FILE -o OUT.png      a picture to look at: all frames; --onion for motion, --path for a level,
                                       --grid for lines between the pixels and their numbers,
                                       --look to judge a sprite: large, as a shape, and at its real size,
                                       --beside REFERENCE.png to compare a sprite with a picture
  pixforge spec                        the pix-pipe language and the JSON output
  pixforge mcp                         serve AI agents over standard input and output
  pixforge serve [ADDRESS]             the web page, on this computer (127.0.0.1:8095)

FILE is pix-pipe text (.pix), .aseprite, .png, .tmj, .ldtk, or a palette (.hex .gpl .pal); - is standard input.

  --sprite, --map, --tag NAME          which one, when there are several
  --scale N                            size of a pixel in render and .gif
  --snap auto                          FILE is a .png that an AI made to look like pixel art: read its real pixels;
                                       --snap 48 when the figure is 48 pixels tall; --colors N at most (32)
  --replay FILE                        verify-map also plays these inputs (.inputs.json)
  --strict                             exit with code 3 when something is wrong; export then writes nothing
  --json                               JSON instead of text
  --format github, --format sarif      notes on the lines of a pull request in GitHub Actions, or SARIF 2.1.0

Exit codes: 0 done, 2 the input could not be read, 3 --strict and something is wrong.";

fn main() -> ExitCode {
    let mut a = pico_args::Arguments::from_env();
    if a.contains(["-V", "--version"]) {
        println!("pixforge {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let help = a.contains(["-h", "--help"]);
    let cmd = a.subcommand().ok().flatten();
    if help || cmd.is_none() {
        println!("{HELP}");
        return if help { ExitCode::SUCCESS } else { ExitCode::from(2) };
    }
    match run(cmd.as_deref().unwrap_or(""), a) {
        Ok(c) => ExitCode::from(c),
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}

/// A palette by its name, or from any file that has one.
pub fn limit(p: &mut Project, palette: &str) -> Result<(), String> {
    let known = pf_api::text(&format!("palette {palette}")).ok().filter(|_| !palette.contains('='));
    let allowed = match known {
        Some(k) => k,
        None => files::load(palette, None)?,
    };
    pf_api::limit(p, &allowed);
    Ok(())
}

fn emit(data: &[u8]) {
    use std::io::Write;
    // A reader that closes early, such as `head`, is not an error.
    let _ = std::io::stdout().write_all(data);
}

fn run(cmd: &str, mut a: pico_args::Arguments) -> Result<u8, String> {
    let strict = a.contains("--strict");
    let json = a.contains("--json");
    let (onion, path, look, grid) = (a.contains("--onion"), a.contains("--path"), a.contains("--look"), a.contains("--grid"));
    let normals = a.contains("--normals");
    if normals && cmd != "export" {
        return Err("--normals goes with export".into());
    }
    let mut opt = |k: &'static str| a.opt_value_from_str::<_, String>(k).map_err(|e| e.to_string());
    let palette = opt("--palette")?;
    let replay = opt("--replay")?;
    let beside = opt("--beside")?;
    let snap = opt("--snap")?;
    let style = opt("--style")?;
    if style.is_some() && !matches!(cmd, "eval" | "lint") {
        return Err("--style goes with eval and lint".into());
    }
    let format = opt("--format")?;
    if format.is_some() && !matches!(cmd, "eval" | "lint" | "verify-map") {
        return Err("--format goes with eval, lint and verify-map".into());
    }
    if let Some(f) = format.as_deref().filter(|f| !matches!(*f, "github" | "sarif" | "json" | "text")) {
        return Err(format!("--format is github, sarif, json or text, not {f}"));
    }
    let json = json || format.as_deref() == Some("json");
    let colors = opt("--colors")?.map(|s| s.parse().map_err(|_| "--colors is a number from 2 to 255")).transpose()?;
    if colors.is_some() && snap.is_none() {
        return Err("--colors goes with --snap".into());
    }
    let player = opt("--player")?.map(|s| pf_api::player(&s)).transpose()?;
    let scale = opt("--scale")?
        .map(|s| s.parse().ok().filter(|n| (1..=32).contains(n)).ok_or("--scale is a number from 1 to 32"))
        .transpose()?;
    let pick = Pick { sprite: opt("--sprite")?, map: opt("--map")?, tag: opt("--tag")?, scale, normals };
    let out = opt("-o")?.or(opt("--out")?);
    let mut rest = vec![];
    for x in a.finish() {
        let x = x.into_string().map_err(|_| "an argument is not text")?;
        if x.starts_with('-') && x != "-" {
            return Err(format!("unknown option {x}; see pixforge --help"));
        }
        rest.push(x);
    }
    let load = |f: &str| match &snap {
        Some(how) => files::snap(f, how, colors),
        None => files::load(f, player),
    };
    let one = || match &rest[..] {
        [f] => load(f),
        [] => Err("which file?".into()),
        _ => Err("give one file".into()),
    };
    match cmd {
        "spec" => emit(pf_api::SPEC.as_bytes()),
        "eval" | "lint" | "verify-map" => {
            let what = match cmd {
                "eval" => What::All,
                "lint" => What::Sprites,
                _ => What::Maps,
            };
            if rest.is_empty() {
                return Err("which file?".into());
            }
            let like = style.as_ref().map(|f| files::load(f, None).map(|p| (f, p))).transpose()?;
            let mut l: Vec<Report> = vec![];
            for f in &rest {
                let mut p = load(f)?;
                match what {
                    What::Sprites if p.sprites.is_empty() => return Err(format!("{f}: there is no sprite in this file")),
                    What::Maps if p.maps.is_empty() => return Err(format!("{f}: there is no map in this file")),
                    _ => {}
                }
                if let Some(q) = &palette {
                    limit(&mut p, q)?;
                }
                let mut r = check(&p, what);
                if let Some(q) = replay.as_ref().filter(|_| what == What::Maps) {
                    let q = std::fs::read_to_string(q).map_err(|e| format!("cannot read {q}: {e}"))?;
                    pf_api::replay(&p, &q, &pick, &mut r)?;
                }
                if let Some((f, q)) = &like {
                    pf_api::style(&p, q, &mut r).map_err(|e| format!("{f}: {e}"))?;
                }
                if rest.len() > 1 {
                    r.file.clone_from(f);
                }
                l.push(r);
            }
            if let Some(how @ ("github" | "sarif")) = format.as_deref() {
                // Lines can be named in text only.
                let texts: Vec<String> = rest
                    .iter()
                    .map(|f| {
                        if f.to_lowercase().ends_with(".pix") {
                            files::read(f).map(|b| String::from_utf8_lossy(&b).into_owned())
                        } else {
                            Ok(String::new())
                        }
                    })
                    .collect::<Result<_, _>>()?;
                let q: Vec<_> = rest.iter().zip(&texts).zip(&l).map(|((f, t), r)| (f.as_str(), t.as_str(), r)).collect();
                let o = if how == "github" { pf_api::annotations(&q) } else { pf_api::sarif(&q, env!("CARGO_PKG_VERSION")) };
                emit(o.as_bytes());
            } else if json {
                let v = if let [r] = &l[..] { serde_json::to_string(r) } else { serde_json::to_string(&l) };
                emit((v.map_err(|e| e.to_string())? + "\n").as_bytes());
            } else {
                for r in &l {
                    if !r.file.is_empty() {
                        emit(format!("== {}\n", r.file).as_bytes());
                    }
                    emit(pf_api::report_text(r).as_bytes());
                }
            }
            return Ok(if strict && l.iter().any(|r| !r.ok) { 3 } else { 0 });
        }
        "export" => {
            let p = one()?;
            let mut out = out.ok_or("where to? -o OUT.aseprite, .png, .gif, .tmj, .ldtk, .tres, .tscn, .pix, or -o FOLDER/")?;
            if std::path::Path::new(&out).is_dir() && !out.ends_with(['/', '\\']) {
                out.push('/');
            }
            if strict {
                let r = check(&p, What::All);
                if !r.ok {
                    eprintln!("{}nothing was written", pf_api::report_text(&r));
                    return Ok(3);
                }
            }
            let l = pf_api::export(&p, &out, &pick)?;
            files::write(&l)?;
            p.notes.iter().for_each(|x| eprintln!("note: {x}"));
            l.iter().for_each(|f| emit(format!("wrote {} ({} bytes)\n", f.0, f.1.len()).as_bytes()));
        }
        "render" => {
            let p = one()?;
            let v = if look {
                View::Look
            } else if grid {
                View::Grid
            } else if onion {
                View::Onion
            } else if path {
                View::Map
            } else {
                pf_api::usual(&p, &pick)
            };
            let b = match &beside {
                Some(r) => pf_api::beside(&p, &files::read(r)?, &pick)?.png()?,
                None => pf_api::render(&p, v, &pick)?.png()?,
            };
            match out {
                Some(f) if f.to_lowercase().ends_with(".png") => files::write(&[(f, b)])?,
                Some(f) => return Err(format!("cannot write {f}: the name must end in .png")),
                None => emit(&b),
            }
            if strict && !check(&p, What::All).ok {
                return Ok(3);
            }
        }
        "serve" => {
            let at = rest.first().map_or("127.0.0.1:8095", |s| s);
            http::serve(at).map_err(|e| format!("cannot serve on {at}: {e}"))?;
        }
        "mcp" => mcp::serve()?,
        x => return Err(format!("unknown command {x}; see pixforge --help")),
    }
    Ok(0)
}
