//! Shared JSON-RPC framing and MCP negotiation. Each server owns its tool dispatch.
use serde_json::{Value as Json, json};
use std::io::{BufRead, Write};

pub const MODERN_VERSIONS: &[&str] = &["2026-07-28"];
pub const LEGACY_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const PROTOCOL_VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";

/// Handle one request. Notifications never invoke a tool or produce output.
pub fn handle(
    msg: &Json,
    info: Json,
    instructions: &str,
    tools: fn() -> Vec<Json>,
    call: impl FnOnce(&Json) -> Result<Json, (i32, String)>,
) -> Option<Json> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Json::as_str).unwrap_or_default();
    let params = msg.get("params").cloned().unwrap_or(json!({}));
    let id = id?; // notifications (initialized, cancelled...) need no reply

    // Modern requests name their version on every call.
    let requested = params
        .get("_meta")
        .and_then(|m| m.get(PROTOCOL_VERSION_KEY))
        .and_then(Json::as_str);
    if let Some(v) = requested
        && !MODERN_VERSIONS.contains(&v)
        && !LEGACY_VERSIONS.contains(&v)
    {
        let supported: Vec<&str> = MODERN_VERSIONS
            .iter()
            .chain(LEGACY_VERSIONS)
            .copied()
            .collect();
        return Some(json!({ "jsonrpc": "2.0", "id": id, "error": {
                "code": -32022, "message": "Unsupported protocol version",
                "data": { "supported": supported, "requested": v } } }));
    }

    let result = match method {
        "initialize" => {
            let asked = params
                .get("protocolVersion")
                .and_then(Json::as_str)
                .unwrap_or(LEGACY_VERSIONS[0]);
            let version = if LEGACY_VERSIONS.contains(&asked) {
                asked
            } else {
                LEGACY_VERSIONS[0]
            };
            Ok(json!({
                "protocolVersion": version,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": info,
                "instructions": instructions,
            }))
        }
        "server/discover" => Ok(cacheable(json!({
            "supportedVersions": MODERN_VERSIONS.iter().chain(LEGACY_VERSIONS).collect::<Vec<_>>(),
            "capabilities": { "tools": {} },
            "instructions": instructions,
        }))),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(cacheable(json!({ "tools": tools() }))),
        "tools/call" => call(&params),
        other => Err((-32601, format!("Method not found: {other}"))),
    };

    Some(match result {
        Ok(mut r) => {
            if let Some(obj) = r.as_object_mut() {
                obj.insert("resultType".into(), json!("complete"));
                obj.insert(
                    "_meta".into(),
                    json!({ "io.modelcontextprotocol/serverInfo": info }),
                );
            }
            json!({ "jsonrpc": "2.0", "id": id, "result": r })
        }
        Err((code, message)) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
        }
    })
}

/// Adds the caching hints that 2026-07-28 requires on `server/discover` and list
/// results; strict clients such as Codex refuse to connect without them. The
/// reply is the same for everyone, but goes stale at once, so that updating
/// the server never leaves a client with the old tools.
fn cacheable(mut result: Json) -> Json {
    result["ttlMs"] = json!(0);
    result["cacheScope"] = json!("public");
    result
}

/// Process newline-delimited JSON until the client closes stdin.
pub fn run(mut handle: impl FnMut(&Json) -> Option<Json>) -> Result<(), String> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Json>(&line) {
            Ok(Json::Array(batch)) => {
                let replies: Vec<Json> = batch.iter().filter_map(&mut handle).collect();
                (!replies.is_empty()).then(|| Json::Array(replies))
            }
            Ok(msg) => handle(&msg),
            Err(e) => Some(
                json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": format!("Parse error: {e}") } }),
            ),
        };
        if let Some(reply) = reply {
            writeln!(stdout, "{reply}").map_err(|e| e.to_string())?;
            stdout.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
