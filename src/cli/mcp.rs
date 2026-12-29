use std::io::{self, BufRead, Write};

fn extract_json_id(raw: &str) -> Option<String> {
    let idx = raw.find(r#""id""#)?;
    let rest = raw[idx + 4..].trim_start().strip_prefix(':')?.trim_start();
    rest.strip_prefix('"').map_or_else(
        || {
            let end = rest.find([',', '}', ' ', '\t']).unwrap_or(rest.len());
            let tok = rest[..end].trim();
            (!tok.is_empty()).then(|| tok.to_string())
        },
        |after| after.find('"').map(|end| format!(r#""{}""#, &after[..end])),
    )
}

fn format_mcp_reply(trimmed: &str, id: &str) -> String {
    let ver = env!("CARGO_PKG_VERSION");
    if trimmed.contains(r#""initialize""#) {
        return format!(
            r#"{{"jsonrpc":"2.0","id":{id},"result":{{"protocolVersion":"2024-11-05","serverInfo":{{"name":"tsugi","version":"{ver}"}}}}}}"#
        );
    }
    if trimmed.contains(r#""tools/list""#) {
        return format!(
            r#"{{"jsonrpc":"2.0","id":{id},"result":{{"tools":[{{"name":"inspect"}},{{"name":"map"}},{{"name":"grep"}},{{"name":"replace"}},{{"name":"undo"}},{{"name":"pb1"}},{{"name":"pb2"}}]}}}}"#
        );
    }
    format!(
        r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32601,"message":"Method not found"}}}}"#
    )
}

pub fn run_mcp_stdio() -> Result<String, String> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let raw = line.map_err(|e| e.to_string())?;
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let id = extract_json_id(trimmed).unwrap_or_else(|| "null".to_string());
            let resp = format_mcp_reply(trimmed, &id);
            writeln!(stdout, "{resp}").map_err(|e| e.to_string())?;
            stdout.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(String::new())
}
