//! A small web server for this computer: the page, and nothing else. The page does its work in the browser.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

const FILES: &[(&str, &str, &[u8])] = &[
    ("/", "text/html; charset=utf-8", include_bytes!("../../../web/index.html")),
    ("/worker.js", "text/javascript", include_bytes!("../../../web/worker.js")),
    ("/pixforge.js", "text/javascript", include_bytes!("../../../web/pixforge.js")),
    ("/pixforge_bg.wasm", "application/wasm", include_bytes!("../../../web/pixforge_bg.wasm.gz")),
    ("/examples/hero.pix", "text/plain; charset=utf-8", include_bytes!("../../../examples/hero.pix")),
    ("/examples/slime.pix", "text/plain; charset=utf-8", include_bytes!("../../../examples/slime.pix")),
    ("/examples/broken.pix", "text/plain; charset=utf-8", include_bytes!("../../../examples/broken.pix")),
];

/// Serves until stopped.
pub fn serve(addr: &str) -> std::io::Result<()> {
    let l = TcpListener::bind(addr)?;
    eprintln!("open http://{}", l.local_addr()?);
    for s in l.incoming().flatten() {
        std::thread::spawn(move || answer(s));
    }
    Ok(())
}

fn answer(s: TcpStream) -> Option<()> {
    s.set_read_timeout(Some(Duration::from_secs(20))).ok()?;
    let mut head = String::new();
    // Headers end at an empty line; 64 KB is more than any browser sends.
    let mut lines = BufReader::new(&s).take(65536);
    while lines.read_line(&mut head).ok()? > 2 {}
    let path = head.split(' ').nth(1)?.split('?').next()?;
    let health = concat!(r#"{"ok":true,"app":"pixforge","version":""#, env!("CARGO_PKG_VERSION"), r#""}"#);
    let (code, kind, body) = match (path, FILES.iter().find(|f| f.0 == path)) {
        (_, Some(f)) => ("200 OK", f.1, f.2),
        ("/health", _) => ("200 OK", "application/json", health.as_bytes()),
        _ => ("404 Not Found", "text/plain", b"not found".as_slice()),
    };
    // The WASM is kept compressed, which makes the program half a megabyte smaller.
    let packed = if kind == "application/wasm" { "Content-Encoding: gzip\r\n" } else { "" };
    let head = format!(
        "HTTP/1.1 {code}\r\nContent-Type: {kind}\r\n{packed}Content-Length: {}\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-cache\r\n\r\n",
        body.len()
    );
    (&s).write_all(head.as_bytes()).ok()?;
    (&s).write_all(body).ok()
}
