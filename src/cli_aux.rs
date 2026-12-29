use std::path::Path;
use tsugi::{format_grep_matches, grep_path};

pub fn run_grep(rest: &[String]) -> Result<String, String> {
    let (mut ext, mut ignore_case, mut as_json, mut pos, mut i) =
        (None, false, false, Vec::new(), 0);
    while i < rest.len() {
        let cur = rest[i].as_str();
        let has_next = i + 1 < rest.len();
        (cur == "--ext" && has_next)
            .then(|| {
                ext = Some(rest[i + 1].clone());
                i += 2;
            })
            .or_else(|| {
                matches!(cur, "-i" | "--ignore-case").then(|| {
                    ignore_case = true;
                    i += 1;
                })
            })
            .or_else(|| {
                (cur == "--json").then(|| {
                    as_json = true;
                    i += 1;
                })
            })
            .unwrap_or_else(|| {
                pos.push(rest[i].clone());
                i += 1;
            });
    }
    let pat = pos.first().ok_or_else(|| {
        "usage: tsugi grep <pattern> [path] [--ext <ext>] [-i] [--json]".to_string()
    })?;
    let root = Path::new(pos.get(1).map_or(".", String::as_str));
    let matches = grep_path(pat, root, ext.as_deref(), ignore_case);
    Ok(format_grep_matches(&matches, as_json))
}
