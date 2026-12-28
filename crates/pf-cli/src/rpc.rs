//! The Model Context Protocol over standard input and output: one JSON message on each line.
//!
//! It needs so little of the protocol (tools, and nothing that the server starts by itself) that a library would be
//! larger than the rest of the program. `tests/mcp.mjs` runs it against the official client.

use serde_json::{Value, json};
use std::io::{BufRead, Write};

const VERSIONS: &[&str] = &["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25", "2026-07-28"];
/// From here on there is no `initialize`; every request says which version it speaks.
const STATELESS: &str = "2026-07-28";

pub struct Tool {
    pub name: &'static str,
    pub about: &'static str,
    /// Name, description, and whether it must be there. All are texts.
    pub args: &'static [(&'static str, &'static str, bool)],
}

pub enum Content {
    Text(String),
    Png(Vec<u8>),
}

/// Runs the tool of this name with its arguments, already checked.
pub type Call = dyn Fn(&str, &Value) -> Result<Vec<Content>, String>;

/// Answers requests until the input ends.
pub fn serve(name: &str, tools: &[Tool], call: &Call) -> Result<(), String> {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| format!("cannot read standard input: {e}"))?;
        if line.trim().is_empty() {
            continue;
        }
        let answer = match serde_json::from_str::<Value>(&line) {
            Ok(m) => match m.get("id") {
                // A notification, or an answer to something that was never asked.
                None => continue,
                Some(_) if m.get("method").is_none() => continue,
                Some(id) => match request(name, tools, call, &m) {
                    Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
                    Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": e}),
                },
            },
            Err(e) => json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": e.to_string()}}),
        };
        // A client that has gone is the normal end.
        if writeln!(out, "{answer}").and_then(|()| out.flush()).is_err() {
            break;
        }
    }
    Ok(())
}

fn request(name: &str, tools: &[Tool], call: &Call, m: &Value) -> Result<Value, Value> {
    let method = m["method"].as_str().unwrap_or("");
    let params = &m["params"];
    let version = params["_meta"]["io.modelcontextprotocol/protocolVersion"].as_str();
    if let Some(v) = version.filter(|v| !VERSIONS.contains(v)) {
        return Err(
            json!({"code": -32022, "message": "Unsupported protocol version", "data": {"requested": v, "supported": VERSIONS}}),
        );
    }
    let me = json!({"name": name, "version": env!("CARGO_PKG_VERSION")});
    let mut r = match method {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().filter(|v| VERSIONS.contains(v) && *v < STATELESS);
            let v = asked.unwrap_or(VERSIONS[VERSIONS.len() - 2]);
            return Ok(json!({"protocolVersion": v, "capabilities": {"tools": {}}, "serverInfo": me}));
        }
        "ping" => return Ok(json!({})),
        "server/discover" => json!({
            "supportedVersions": VERSIONS, "capabilities": {"tools": {}}, "ttlMs": 0, "cacheScope": "private",
            "_meta": {"io.modelcontextprotocol/serverInfo": me}
        }),
        "tools/list" => {
            let l: Vec<Value> = tools.iter().map(describe).collect();
            let mut r = json!({"tools": l});
            if version.is_some() {
                r["ttlMs"] = json!(3_600_000);
                r["cacheScope"] = json!("public");
            }
            r
        }
        "tools/call" => {
            let t = tools
                .iter()
                .find(|t| params["name"] == t.name)
                .ok_or_else(|| json!({"code": -32602, "message": "there is no such tool"}))?;
            let args = &params["arguments"];
            let bad = t.args.iter().find(|(a, _, must)| match &args[a] {
                Value::String(_) => false,
                Value::Null => *must,
                _ => true,
            });
            let done = match bad {
                Some((a, ..)) => Err(format!("`{a}` must be there, and be text")),
                None => call(t.name, args),
            };
            match done {
                Ok(l) => {
                    let l: Vec<Value> = l
                        .iter()
                        .map(|c| match c {
                            Content::Text(t) => json!({"type": "text", "text": t}),
                            Content::Png(b) => json!({"type": "image", "data": base64(b), "mimeType": "image/png"}),
                        })
                        .collect();
                    json!({"content": l})
                }
                // Not a protocol error: the agent should read it and try again.
                Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
            }
        }
        _ => return Err(json!({"code": -32601, "message": format!("unknown method {method}")})),
    };
    if version.is_some() || method == "server/discover" {
        r["resultType"] = json!("complete");
    }
    Ok(r)
}

fn describe(t: &Tool) -> Value {
    let props: serde_json::Map<_, _> =
        t.args.iter().map(|(n, d, _)| (n.to_string(), json!({"type": "string", "description": d}))).collect();
    let must: Vec<_> = t.args.iter().filter(|a| a.2).map(|a| a.0).collect();
    let mut schema = json!({"type": "object", "properties": props});
    if !must.is_empty() {
        schema["required"] = json!(must);
    }
    json!({"name": t.name, "description": t.about, "inputSchema": schema})
}

fn base64(b: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            o.push(if i > c.len() { '=' } else { ABC[(n >> (18 - 6 * i) & 63) as usize] as char });
        }
    }
    o
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_pads() {
        // The examples of RFC 4648.
        for (a, b) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("foobar", "Zm9vYmFy")] {
            assert_eq!(super::base64(a.as_bytes()), b);
        }
    }
}
