use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
/// Single grep hit paired with its enclosing AST symbol name.
pub struct GrepMatch {
    pub file: String,
    pub line: usize,
    pub owner: String,
    pub text: String,
}

fn collect_files(target: &Path, ext_filter: Option<&str>, out: &mut Vec<PathBuf>) {
    if target.is_file() {
        let ok = match ext_filter {
            Some(ext) => target.extension().and_then(|e| e.to_str()) == Some(ext),
            None => true,
        };
        if ok {
            out.push(target.to_path_buf());
        }
        return;
    }
    let rd = match fs::read_dir(target) {
        Ok(rd) => rd,
        Err(err) => {
            eprintln!("grep read_dir error for {}: {err}", target.display());
            return;
        }
    };
    let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|x| x.path())).collect();
    entries.sort();
    for p in entries {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if matches!(
            name,
            ".git" | "target" | "__pycache__" | ".venv" | "node_modules"
        ) {
            continue;
        }
        collect_files(&p, ext_filter, out);
    }
}

fn parse_decl_name(line: &str) -> Option<String> {
    let t = line.trim_start();
    for prefix in [
        "def ",
        "async def ",
        "class ",
        "pub fn ",
        "fn ",
        "pub struct ",
        "struct ",
        "pub enum ",
        "enum ",
    ] {
        if let Some(rest) = t.strip_prefix(prefix) {
            let ident: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !ident.is_empty() {
                return Some(ident);
            }
        }
    }
    None
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

/// Searches `path` for lines matching `pattern` with optional extension and case filters.
pub fn grep_path(
    pattern: &str,
    path: &Path,
    ext: Option<&str>,
    ignore_case: bool,
) -> Vec<GrepMatch> {
    let ext_no_dot = ext.map(|e| e.trim_start_matches('.'));
    let mut files = Vec::new();
    collect_files(path, ext_no_dot, &mut files);
    let needle = if ignore_case {
        pattern.to_lowercase()
    } else {
        pattern.to_string()
    };
    let mut matches = Vec::new();
    for f in files {
        let src = match fs::read_to_string(&f) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::InvalidData => continue,
            Err(err) => {
                eprintln!("grep read error for {}: {err}", f.display());
                continue;
            }
        };
        let mut owner = "module".to_string();
        for (i, line) in src.lines().enumerate() {
            if let Some(name) = parse_decl_name(line) {
                owner = name;
            }
            let hay = if ignore_case {
                line.to_lowercase()
            } else {
                line.to_string()
            };
            if hay.contains(&needle) {
                matches.push(GrepMatch {
                    file: f.to_string_lossy().to_string(),
                    line: i + 1,
                    owner: owner.clone(),
                    text: line.trim().to_string(),
                });
            }
        }
    }
    matches
}

/// Formats `matches` as plain text lines or JSON.
pub fn format_grep_matches(matches: &[GrepMatch], as_json: bool) -> String {
    if !as_json {
        return matches
            .iter()
            .map(|m| format!("{}:{} [{}]: {}", m.file, m.line, m.owner, m.text))
            .collect::<Vec<String>>()
            .join("\n");
    }
    let items: Vec<String> = matches
        .iter()
        .map(|m| {
            format!(
                "  {{\n    \"file\": \"{}\",\n    \"line\": {},\n    \"owner\": \"{}\",\n    \"text\": \"{}\"\n  }}",
                json_escape(&m.file),
                m.line,
                json_escape(&m.owner),
                json_escape(&m.text)
            )
        })
        .collect();
    if items.is_empty() {
        "[]".to_string()
    } else {
        format!("[\n{}\n]", items.join(",\n"))
    }
}
