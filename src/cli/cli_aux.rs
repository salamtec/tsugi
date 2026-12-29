use std::path::Path;
use tsugi::{format_grep_matches, grep_path};

pub fn run_grep(args: &tsugi::GrepArgs) -> Result<String, String> {
    let ext = args.ext.clone();
    let ignore_case = args.ignore_case;
    let as_json = args.json;
    let mut pos: Vec<String> = vec![args.pattern.clone()];
    pos.extend(args.paths.iter().map(|p| p.to_string_lossy().into_owned()));
    let pat = pos.first().ok_or_else(|| {
        "usage: tsugi grep <pattern> [path] [--ext <ext>] [-i] [--json]".to_string()
    })?;
    let root = Path::new(pos.get(1).map_or(".", String::as_str));
    let matches = grep_path(pat, root, ext.as_deref(), ignore_case);
    Ok(format_grep_matches(&matches, as_json))
}
