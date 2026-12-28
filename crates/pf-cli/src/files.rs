//! The disk. New files are written next to their place first and moved there together, so a failure leaves nothing half done.

use pf_api::{File, core::*};
use std::path::{Path, PathBuf};

pub fn read(path: &str) -> Result<Vec<u8>, String> {
    let r = if path == "-" {
        let mut b = vec![];
        std::io::Read::read_to_end(&mut std::io::stdin(), &mut b).map(|_| b)
    } else {
        std::fs::read(path)
    };
    let b = r.map_err(|e| format!("cannot read {path}: {e}"))?;
    // PowerShell writes UTF-16 when output is redirected.
    let wide = |f: fn([u8; 2]) -> u16| {
        String::from_utf16_lossy(&b[2..].as_chunks().0.iter().map(|c| f(*c)).collect::<Vec<_>>()).into_bytes()
    };
    Ok(match b.get(..2) {
        Some([0xff, 0xfe]) => wide(u16::from_le_bytes),
        Some([0xfe, 0xff]) => wide(u16::from_be_bytes),
        _ => b,
    })
}

pub fn load(path: &str, player: Option<Player>) -> Result<Project, String> {
    let near = |name: &str| {
        let p = Path::new(path).parent().map_or_else(|| PathBuf::from(name), |d| d.join(name));
        std::fs::read_to_string(&p).map_err(|e| format!("cannot read {}: {e}", p.display()))
    };
    pf_api::load(path, &read(path)?, player, &near).map_err(|e| if path == "-" { e } else { format!("{path}: {e}") })
}

/// The real pixels of an AI's picture.
pub fn snap(path: &str, how: &str, colors: Option<usize>) -> Result<Project, String> {
    pf_api::snap(path, &read(path)?, how, colors).map_err(|e| if path == "-" { e } else { format!("{path}: {e}") })
}

pub fn write(files: &[File]) -> Result<(), String> {
    let temp = |name: &str| format!("{name}.{}.tmp", std::process::id());
    let clean = || files.iter().for_each(|f| drop(std::fs::remove_file(temp(&f.0))));
    for (name, data) in files {
        let r = match Path::new(name).parent() {
            Some(d) if !d.as_os_str().is_empty() => std::fs::create_dir_all(d),
            _ => Ok(()),
        };
        if let Err(e) = r.and_then(|()| std::fs::write(temp(name), data)) {
            clean();
            return Err(format!("cannot write {name}: {e}; nothing was written"));
        }
    }
    // What is in the way is found before the first file is moved.
    if let Some((name, _)) = files.iter().find(|f| Path::new(&f.0).is_dir()) {
        clean();
        return Err(format!("cannot write {name}: it is a folder; nothing was written"));
    }
    for (name, _) in files {
        if let Err(e) = std::fs::rename(temp(name), name) {
            clean();
            return Err(format!("cannot write {name}: {e}"));
        }
    }
    Ok(())
}
