use std::fs;
use std::path::{Path, PathBuf};
use tree_sitter::{Language, Node, Parser};

#[derive(Debug, Clone, PartialEq, Eq)]
/// Single symbol entry extracted for a repository skeleton map.
pub struct MapEntry {
    pub file: String,
    pub kind: String,
    pub name: String,
    pub start_line: usize,
    pub end_line: usize,
    pub signature: String,
}

fn lang_for_ext(ext: &str) -> Option<(Language, bool)> {
    match ext {
        "rs" => Some((tree_sitter_rust::LANGUAGE.into(), false)),
        "py" => Some((tree_sitter_python::LANGUAGE.into(), true)),
        "js" | "mjs" | "cjs" | "jsx" => Some((tree_sitter_javascript::LANGUAGE.into(), false)),
        "ts" => Some((tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(), false)),
        "tsx" => Some((tree_sitter_typescript::LANGUAGE_TSX.into(), false)),
        _ => None,
    }
}

fn symbol_kind_for_node(kind: &str) -> Option<&'static str> {
    const TABLE: &[(&str, &str)] = &[
        ("function_item", "fn"),
        ("function_definition", "fn"),
        ("function_declaration", "fn"),
        ("method_definition", "fn"),
        ("method_signature", "fn"),
        ("struct_item", "struct"),
        ("enum_item", "enum"),
        ("enum_declaration", "enum"),
        ("trait_item", "trait"),
        ("interface_declaration", "trait"),
        ("impl_item", "impl"),
        ("class_definition", "class"),
        ("class_declaration", "class"),
        ("type_item", "type"),
        ("type_alias_declaration", "type"),
        ("mod_item", "mod"),
    ];
    TABLE.iter().find(|(k, _)| *k == kind).map(|(_, v)| *v)
}

fn extract_node_name(node: Node<'_>, src: &[u8]) -> String {
    node.child_by_field_name("name")
        .or_else(|| node.child_by_field_name("type"))
        .and_then(|n| n.utf8_text(src).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "<anon>".to_string())
}

fn is_header_skip(st: &str) -> bool {
    const SKIP: &[&str] = &["#[", "///", "//!", "@", "//", "#", "--"];
    st.is_empty() || SKIP.iter().any(|p| st.starts_with(p))
}

fn trim_sig(sig: String) -> String {
    if sig.chars().count() > 140 {
        format!("{}...", sig.chars().take(140).collect::<String>())
    } else {
        sig
    }
}

fn extract_signature(snippet: &str, is_py: bool) -> String {
    let mut kept = Vec::new();
    for raw in snippet.lines() {
        let st = raw.trim();
        if is_header_skip(st) {
            continue;
        }
        if !is_py && st.contains('{') {
            if let Some(head) = st
                .split('{')
                .next()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                kept.push(head.to_string());
            }
            break;
        }
        kept.push(st.to_string());
        if (is_py && st.ends_with(':')) || (!is_py && st.ends_with(';')) {
            break;
        }
    }
    trim_sig(kept.join(" "))
}

fn collect_nodes(node: Node<'_>, src: &str, file: &str, is_py: bool, out: &mut Vec<MapEntry>) {
    if let Some(sym_kind) = symbol_kind_for_node(node.kind()) {
        let sig_node = node
            .parent()
            .filter(|p| p.kind() == "export_statement")
            .unwrap_or(node);
        let end = sig_node.end_byte().min(src.len());
        out.push(MapEntry {
            file: file.to_string(),
            kind: sym_kind.to_string(),
            name: extract_node_name(node, src.as_bytes()),
            start_line: sig_node.start_position().row + 1,
            end_line: sig_node.end_position().row + 1,
            signature: extract_signature(&src[sig_node.start_byte()..end], is_py),
        });
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_nodes(child, src, file, is_py, out);
    }
}

/// Parses `path` into top-level [`MapEntry`] signatures.
///
/// # Errors
/// Returns an error if `path` cannot be read or parsed.
/// ```
/// let entries = tsugi::repo_map::build_file_map(std::path::Path::new("src/lib.rs")).unwrap();
/// assert!(entries.iter().any(|e| e.name == "PatchOp"));
/// ```
pub fn build_file_map(path: &Path) -> Result<Vec<MapEntry>, String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let Some((lang, is_py)) = lang_for_ext(ext) else {
        return Ok(Vec::new());
    };
    let src = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let mut parser = Parser::new();
    parser
        .set_language(&lang)
        .map_err(|e| format!("lang {}: {e}", path.display()))?;
    let tree = parser
        .parse(&src, None)
        .ok_or_else(|| format!("parse {}", path.display()))?;
    let mut out = Vec::new();
    collect_nodes(
        tree.root_node(),
        &src,
        &path.display().to_string(),
        is_py,
        &mut out,
    );
    Ok(out)
}

fn matches_ext(path: &Path, ext_filter: Option<&str>) -> bool {
    let ext = path.extension().and_then(|e| e.to_str());
    match ext_filter {
        Some(want) => ext == Some(want.trim_start_matches('.')),
        None => ext.and_then(lang_for_ext).is_some(),
    }
}

fn iter_target_files(root: &Path, ext_filter: Option<&str>, out: &mut Vec<PathBuf>) {
    const SKIP: &[&str] = &[
        ".git",
        "target",
        "node_modules",
        "__pycache__",
        ".venv",
        ".pytest_cache",
    ];
    if root.is_file() {
        if matches_ext(root, ext_filter) {
            out.push(root.to_path_buf());
        }
        return;
    }
    let Ok(rd) = fs::read_dir(root) else { return };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !(p.is_dir() && SKIP.contains(&name)) {
            iter_target_files(&p, ext_filter, out);
        }
    }
}

/// Formats extracted symbol signatures across `files` into a compact text map.
pub fn format_repo_map(files: &[PathBuf]) -> String {
    let mut blocks = Vec::new();
    for f in files {
        let Ok(rows) = build_file_map(f) else {
            continue;
        };
        if rows.is_empty() {
            continue;
        }
        let lc = fs::read_to_string(f)
            .map(|s| s.lines().count())
            .unwrap_or(0);
        let mut lines = vec![format!("## {} ({}L)", f.display(), lc)];
        lines.extend(
            rows.into_iter()
                .map(|r| format!("  L{}-L{}  {}", r.start_line, r.end_line, r.signature)),
        );
        blocks.push(lines.join("\n"));
    }
    blocks.join("\n\n")
}

fn esc_json(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

fn format_json(entries: &[MapEntry]) -> String {
    let items: Vec<String> = entries
        .iter()
        .map(|r| {
            format!(
                "{{\"file\":\"{}\",\"kind\":\"{}\",\"name\":\"{}\",\"start_line\":{},\"end_line\":{},\"signature\":\"{}\"}}",
                esc_json(&r.file), esc_json(&r.kind), esc_json(&r.name), r.start_line, r.end_line, esc_json(&r.signature)
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

pub fn run_map_cli(args: &[String]) -> Result<String, String> {
    let (mut target, mut ext_filter, mut as_json, mut i) = (".".to_string(), None, false, 0);
    while i < args.len() {
        match args[i].as_str() {
            "--json" => {
                as_json = true;
                i += 1;
            }
            "--ext" if i + 1 < args.len() => {
                ext_filter = Some(args[i + 1].clone());
                i += 2;
            }
            other if !other.starts_with('-') => {
                target = other.to_string();
                i += 1;
            }
            other => return Err(format!("unknown flag for map: {other}")),
        }
    }
    let mut files = Vec::new();
    iter_target_files(Path::new(&target), ext_filter.as_deref(), &mut files);
    if as_json {
        let all: Vec<MapEntry> = files
            .iter()
            .flat_map(|f| build_file_map(f).unwrap_or_default())
            .collect();
        return Ok(format_json(&all));
    }
    Ok(format_repo_map(&files))
}

#[cfg(any(feature = "lang-go", feature = "lang-c", feature = "lang-cpp"))]
pub fn list_extra_lang_symbols(path: &std::path::Path, src: &str) -> Vec<(usize, String)> {
    let Some(spec) = crate::lang::lang_for_path(path) else {
        return Vec::new();
    };
    if !matches!(spec.id, "go" | "c" | "cpp") {
        return Vec::new();
    }
    let mut parser = tree_sitter::Parser::new();
    if parser.set_language(&(spec.language)()).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(src, None) else {
        return Vec::new();
    };
    let (mut out, mut stack) = (Vec::new(), vec![tree.root_node()]);
    while let Some(n) = stack.pop() {
        if spec.fn_kinds.contains(&n.kind()) {
            let line = n.start_position().row + 1;
            if let Some(sig) = src.lines().nth(n.start_position().row) {
                out.push((line, sig.trim().to_string()));
            }
        }
        let mut cur = n.walk();
        for ch in n.children(&mut cur) {
            stack.push(ch);
        }
    }
    out.sort_by_key(|(ln, _)| *ln);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BufferedEngine, PatchEngine, PatchOp};

    #[test]
    fn maps_rust_python_and_typescript_symbols() {
        let dir = std::env::temp_dir().join(format!("patcher_map_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let ts_file = dir.join("app.ts");
        let py_file = dir.join("util.py");
        fs::write(&ts_file, "export interface User {\n  id: number;\n}\nexport function greet(u: User): string {\n  return 'hi';\n}\n").unwrap();
        fs::write(&py_file, "def helper(x: int) -> int:\n    return x + 1\n").unwrap();

        let rendered = format_repo_map(&[ts_file.clone(), py_file.clone()]);
        assert!(rendered.contains("export interface User"));
        assert!(rendered.contains("export function greet(u: User): string"));
        assert!(rendered.contains("def helper(x: int) -> int:"));

        let mut eng = BufferedEngine::new(dir.clone());
        eng.stage(PatchOp::WriteFile {
            path: "bad.ts".to_string(),
            content: "function broken( { return 1;".to_string(),
        })
        .unwrap();
        assert!(eng.commit().is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(all(feature = "lang-go", feature = "lang-c", feature = "lang-cpp"))]
    #[test]
    fn maps_go_c_cpp_symbols() {
        let go = "package p\nfunc Run() {}\n";
        assert!(list_extra_lang_symbols(Path::new("run.go"), go)
            .iter()
            .any(|(_, s)| s.contains("func Run()")));
        let c = "int calc(int x) { return x; }\n";
        assert!(list_extra_lang_symbols(Path::new("calc.c"), c)
            .iter()
            .any(|(_, s)| s.contains("int calc(int x)")));
        let cpp = "void App::start() {}\n";
        assert!(list_extra_lang_symbols(Path::new("app.cpp"), cpp)
            .iter()
            .any(|(_, s)| s.contains("void App::start()")));
    }
}
