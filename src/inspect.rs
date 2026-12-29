use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
/// Extracted AST node slice returned by [`inspect_specs`].
pub struct InspectRecord {
    pub file: String,
    pub item: String,
    pub start_line: usize,
    pub end_line: usize,
    pub code: String,
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

fn split_owner_item<'a>(item: &'a str, impl_for: Option<&'a str>) -> (Option<&'a str>, &'a str) {
    if impl_for.is_some() {
        return (impl_for, item);
    }
    match item.split_once("::") {
        Some((owner, member)) => (Some(owner), member),
        None => (None, item),
    }
}

fn header_matches(line: &str, name: &str) -> bool {
    let t = line.trim_start();
    for prefix in [
        "def ",
        "async def ",
        "class ",
        "pub fn ",
        "fn ",
        "pub struct ",
        "struct ",
    ] {
        if let Some(rest) = t.strip_prefix(prefix) {
            let ident: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if ident == name {
                return true;
            }
        }
    }
    false
}

fn owner_matches(line: &str, owner: &str) -> bool {
    let t = line.trim_start();
    if let Some(rest) = t.strip_prefix("class ") {
        return rest.starts_with(owner);
    }
    if t.starts_with("impl ") || t.starts_with("impl<") {
        return t.contains(owner);
    }
    false
}

fn find_py_span(lines: &[&str], start: usize) -> usize {
    let base_indent = lines[start].chars().take_while(|c| *c == ' ').count();
    let mut end = start + 1;
    while end < lines.len() {
        let ln = lines[end];
        if !ln.trim().is_empty() && ln.chars().take_while(|c| *c == ' ').count() <= base_indent {
            break;
        }
        end += 1;
    }
    while end > start + 1 && lines[end - 1].trim().is_empty() {
        end -= 1;
    }
    end
}

fn find_brace_span(lines: &[&str], start: usize) -> usize {
    let mut depth = 0isize;
    let mut opened = false;
    for (offset, ln) in lines[start..].iter().enumerate() {
        for ch in ln.chars() {
            if ch == '{' {
                depth += 1;
                opened = true;
            } else if ch == '}' {
                depth -= 1;
            }
        }
        if opened && depth <= 0 {
            return start + offset + 1;
        }
    }
    lines.len()
}

fn locate_span_ast(path: &Path, owner: Option<&str>, name: &str) -> Option<(usize, usize)> {
    let entries = match crate::build_file_map(path) {
        Ok(entries) => entries,
        Err(err) => {
            eprintln!("inspect build_file_map error for {}: {err}", path.display());
            return None;
        }
    };
    if entries.is_empty() {
        return None;
    }
    if let Some(o) = owner {
        let container = entries.iter().find(|e| {
            matches!(e.kind.as_str(), "impl" | "class" | "trait")
                && (e.name == o || e.name.ends_with(&format!(" {o}")))
        })?;
        let inner = entries.iter().find(|e| {
            e.name == name
                && e.start_line >= container.start_line
                && e.end_line <= container.end_line
                && (e.start_line, e.end_line) != (container.start_line, container.end_line)
        })?;
        return Some((inner.start_line.saturating_sub(1), inner.end_line));
    }
    let found = entries.iter().find(|e| e.name == name)?;
    Some((found.start_line.saturating_sub(1), found.end_line))
}

fn locate_span(src: &str, ext: &str, owner: Option<&str>, name: &str) -> Option<(usize, usize)> {
    let lines: Vec<&str> = src.lines().collect();
    let search_start = match owner {
        Some(o) => lines.iter().position(|ln| owner_matches(ln, o))?,
        None => 0,
    };
    let rel = lines[search_start..]
        .iter()
        .position(|ln| header_matches(ln, name))?;
    let start = search_start + rel;
    let end = if ext == "py" {
        find_py_span(&lines, start)
    } else {
        find_brace_span(&lines, start)
    };
    Some((start, end))
}

/// Extracts AST definitions matching `specs` under `root`.
pub fn inspect_specs(
    specs: &[String],
    impl_for: Option<&str>,
    root: Option<&Path>,
) -> Vec<InspectRecord> {
    let base_root = root
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from("."));
    let mut records = Vec::new();
    for spec in specs {
        let Some((f_str, item_name)) = spec.split_once(':') else {
            continue;
        };
        let p = Path::new(f_str);
        let candidate = if p.is_absolute() {
            p.to_path_buf()
        } else {
            base_root.join(p)
        };
        let Ok(resolved) = candidate.canonicalize() else {
            continue;
        };
        let enforce_root = root.is_some() || !p.is_absolute();
        if (enforce_root && !resolved.starts_with(&base_root)) || !resolved.is_file() {
            continue;
        }
        let src = match fs::read_to_string(&resolved) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::InvalidData => continue,
            Err(err) => {
                eprintln!("inspect read error for {}: {err}", resolved.display());
                continue;
            }
        };
        let ext = resolved
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("rs");
        let (owner, name) = split_owner_item(item_name, impl_for);
        let Some((s, e)) =
            locate_span_ast(&resolved, owner, name).or_else(|| locate_span(&src, ext, owner, name))
        else {
            continue;
        };
        let lines: Vec<&str> = src.lines().collect();
        let code = format!("{}\n", lines[s..e].join("\n"));
        records.push(InspectRecord {
            file: f_str.to_string(),
            item: item_name.to_string(),
            start_line: s + 1,
            end_line: e,
            code,
        });
    }
    records
}

/// Formats `records` as human-readable slices or JSON.
pub fn format_inspect_records(records: &[InspectRecord], as_json: bool) -> String {
    if as_json {
        let items: Vec<String> = records
            .iter()
            .map(|r| {
                format!(
                    "  {{\n    \"file\": \"{}\",\n    \"item\": \"{}\",\n    \"start_line\": {},\n    \"end_line\": {},\n    \"code\": \"{}\"\n  }}",
                    json_escape(&r.file),
                    json_escape(&r.item),
                    r.start_line,
                    r.end_line,
                    json_escape(&r.code)
                )
            })
            .collect();
        return if items.is_empty() {
            "[]".to_string()
        } else {
            format!("[\n{}\n]", items.join(",\n"))
        };
    }
    records
        .iter()
        .map(|r| {
            let mut out = vec![format!(
                "=== {}:{} (L{}-L{}) ===",
                r.file, r.item, r.start_line, r.end_line
            )];
            for (idx, ln) in r.code.lines().enumerate() {
                out.push(format!("{}: {}", r.start_line + idx, ln));
            }
            out.join("\n")
        })
        .collect::<Vec<String>>()
        .join("\n\n")
}

pub fn run_inspect_cli(rest: &[String]) -> Result<String, String> {
    let mut impl_for: Option<String> = None;
    let mut as_json = false;
    let mut pos = Vec::new();
    let mut i = 0usize;
    while i < rest.len() {
        match rest[i].as_str() {
            "--impl" if i + 1 < rest.len() => {
                impl_for = Some(rest[i + 1].clone());
                i += 2;
            }
            "--json" => {
                as_json = true;
                i += 1;
            }
            "--kind" if i + 1 < rest.len() => i += 2,
            other => {
                pos.push(other.to_string());
                i += 1;
            }
        }
    }
    let Some(first) = pos.first() else {
        return Err(
            "usage: patcher inspect <file:item|file> [items...] [--impl <Type>] [--json]"
                .to_string(),
        );
    };
    let specs: Vec<String> = if first.contains(':') && !PathBuf::from(first).exists() {
        pos
    } else {
        pos[1..].iter().map(|it| format!("{first}:{it}")).collect()
    };
    let records = inspect_specs(&specs, impl_for.as_deref(), None);
    Ok(format_inspect_records(&records, as_json))
}
