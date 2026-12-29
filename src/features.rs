//! Extended code inspection, AST filtering, and diff preview helpers.

use std::collections::BTreeSet;
use std::path::Path;

/// Structural filter mode for AST-aware search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AstFilter {
    /// Match identifiers inside code nodes while skipping comments and string literals.
    CodeOnly,
    /// Match only inside function or method signature lines.
    SignatureOnly,
    /// Match only inside function or method declarations.
    FnOnly,
}

fn is_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn collect_identifiers(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if is_ident_char(ch) {
            cur.push(ch);
        } else if !cur.is_empty() {
            out.insert(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.insert(cur);
    }
    out
}

fn strip_line_comment_and_strings(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    let mut in_str = false;
    while let Some(ch) = chars.next() {
        if !in_str && ch == '/' && chars.peek() == Some(&'/') {
            break;
        }
        if ch == '"' {
            in_str = !in_str;
            continue;
        }
        if !in_str {
            out.push(ch);
        }
    }
    out
}

/// Filters matching `(1-based line, text)` pairs according to `filter`.
pub fn ast_grep_lines(src: &str, needle: &str, filter: AstFilter) -> Vec<(usize, String)> {
    let mut matches = Vec::new();
    let mut in_fn = false;
    for (idx, line) in src.lines().enumerate() {
        let trimmed = line.trim();
        let is_sig = trimmed.starts_with("fn ")
            || trimmed.starts_with("pub fn ")
            || trimmed.starts_with("pub(crate) fn ")
            || trimmed.starts_with("def ")
            || trimmed.starts_with("func ");
        if is_sig {
            in_fn = true;
        }
        let haystack = match filter {
            AstFilter::CodeOnly => strip_line_comment_and_strings(line),
            AstFilter::SignatureOnly if is_sig => strip_line_comment_and_strings(line),
            AstFilter::FnOnly if in_fn || is_sig => strip_line_comment_and_strings(line),
            _ => continue,
        };
        if haystack.contains(needle) {
            matches.push((idx + 1, line.to_string()));
        }
    }
    matches
}

/// Returns signature lines from `file_src` whose declared symbol name appears in `target_body`.
pub fn inspect_dependency_slice(file_src: &str, target_body: &str) -> Vec<String> {
    let used = collect_identifiers(target_body);
    let mut deps = Vec::new();
    for line in file_src.lines() {
        let trimmed = line.trim();
        let name = extract_decl_name(trimmed);
        if let Some(sym) = name {
            if used.contains(sym) {
                deps.push(trimmed.to_string());
            }
        }
    }
    deps
}

fn extract_decl_name(trimmed: &str) -> Option<&str> {
    for kw in ["fn ", "struct ", "enum ", "type ", "trait "] {
        if let Some(pos) = trimmed.find(kw) {
            let rest = &trimmed[pos + kw.len()..];
            let end = rest.find(|c: char| !is_ident_char(c)).unwrap_or(rest.len());
            if end > 0 {
                return Some(&rest[..end]);
            }
        }
    }
    None
}

/// Formats a compact unified diff preview between `before` and `after` without touching disk.
pub fn preview_unified_diff(path: &Path, before: &str, after: &str) -> String {
    let mut out = format!("--- a/{}\n+++ b/{}\n", path.display(), path.display());
    let old_lines: Vec<&str> = before.lines().collect();
    let new_lines: Vec<&str> = after.lines().collect();
    let max_len = old_lines.len().max(new_lines.len());
    for i in 0..max_len {
        let o = old_lines.get(i).copied();
        let n = new_lines.get(i).copied();
        if o != n {
            if let Some(line) = o {
                out.push_str(&format!("-{line}\n"));
            }
            if let Some(line) = n {
                out.push_str(&format!("+{line}\n"));
            }
        }
    }
    out
}

/// Extracts `(caller, callee)` pairs from simple function definitions and calls in `src`.
pub fn call_edges_in_source(src: &str) -> Vec<(String, String)> {
    let mut edges = Vec::new();
    let mut current_fn: Option<String> = None;
    for line in src.lines() {
        let trimmed = line.trim();
        if let Some(name) = extract_fn_header(trimmed) {
            current_fn = Some(name.to_string());
            continue;
        }
        if let Some(ref caller) = current_fn {
            collect_line_callees(trimmed, caller, &mut edges);
        }
    }
    edges
}

fn extract_fn_header(trimmed: &str) -> Option<&str> {
    let pos = trimmed.find("fn ")?;
    let rest = &trimmed[pos + 3..];
    let end = rest.find(|c: char| !is_ident_char(c)).unwrap_or(rest.len());
    (end > 0).then_some(&rest[..end])
}

fn collect_line_callees(line: &str, caller: &str, out: &mut Vec<(String, String)>) {
    let clean = strip_line_comment_and_strings(line);
    let bytes = clean.as_bytes();
    for (idx, b) in bytes.iter().enumerate() {
        if *b != b'(' || idx == 0 {
            continue;
        }
        let mut start = idx;
        while start > 0 && is_ident_char(bytes[start - 1] as char) {
            start -= 1;
        }
        let callee = &clean[start..idx];
        if !callee.is_empty()
            && callee != caller
            && !matches!(
                callee,
                "if" | "for" | "while" | "match" | "return" | "Some" | "Ok" | "Err"
            )
        {
            out.push((caller.to_string(), callee.to_string()));
        }
    }
}

/// Previews the unified diff that restoring `snapshot_text` over `current_text` would apply.
pub fn preview_undo_diff(path: &Path, snapshot_text: &str, current_text: &str) -> String {
    preview_unified_diff(path, current_text, snapshot_text)
}

/// Encodes core command records into the shared `tsugi.v1` JSON envelope.
pub fn format_json_records(command: &str, items: &[(String, usize, String)]) -> String {
    let rows: Vec<String> = items
        .iter()
        .map(|(path, line, text)| {
            format!(
                "{{\"path\":\"{}\",\"line\":{line},\"text\":\"{}\"}}",
                escape_json(path),
                escape_json(text)
            )
        })
        .collect();
    format!(
        "{{\"schema\":\"tsugi.v1\",\"command\":\"{}\",\"items\":[{}]}}",
        escape_json(command),
        rows.join(",")
    )
}

fn escape_json(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

/// A single forbidden dependency rule `(source_prefix, forbidden_import_token)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForbiddenEdge {
    /// Path prefix of the module being checked.
    pub from_prefix: String,
    /// Import token that must not appear in matching files.
    pub to_token: String,
}

/// A violation reported by [`check_arch_deps`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepViolation {
    /// File containing the forbidden import.
    pub file: std::path::PathBuf,
    /// 1-based line number of the import statement.
    pub line: usize,
    /// Matching forbidden token.
    pub token: String,
}

/// Checks whether `symbol` has zero references outside its declaration line and test files.
pub fn can_safely_prune(files: &[(std::path::PathBuf, String)], symbol: &str) -> bool {
    let mut non_decl_hits = 0usize;
    for (path, src) in files {
        let path_str = path.to_string_lossy();
        if path_str.contains("tests/") || path_str.ends_with("_tests.rs") {
            continue;
        }
        for line in src.lines() {
            let trimmed = line.trim();
            let is_decl = trimmed.contains(&format!("fn {symbol}"))
                || trimmed.contains(&format!("struct {symbol}"))
                || trimmed.contains(&format!("enum {symbol}"));
            if !is_decl && contains_word(trimmed, symbol) {
                non_decl_hits += 1;
            }
        }
    }
    non_decl_hits == 0
}

fn contains_word(line: &str, word: &str) -> bool {
    let mut start = 0usize;
    while let Some(rel) = line[start..].find(word) {
        let idx = start + rel;
        let end = idx + word.len();
        let left_ok = idx == 0
            || !line[..idx]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        let right_ok = end == line.len()
            || !line[end..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        if left_ok && right_ok {
            return true;
        }
        start = end;
    }
    false
}

/// Verifies that files under `from_prefix` do not import any forbidden module token.
pub fn check_arch_deps(
    files: &[(std::path::PathBuf, String)],
    rules: &[ForbiddenEdge],
) -> Vec<DepViolation> {
    let mut violations = Vec::new();
    for (path, src) in files {
        check_single_file(path, src, rules, &mut violations);
    }
    violations
}

fn check_single_file(path: &Path, src: &str, rules: &[ForbiddenEdge], out: &mut Vec<DepViolation>) {
    let norm = path.to_string_lossy().replace('\\', "/");
    for rule in rules {
        if !norm.starts_with(&rule.from_prefix) {
            continue;
        }
        for (idx, line) in src.lines().enumerate() {
            let trimmed = line.trim();
            let is_import = trimmed.starts_with("use ")
                || trimmed.starts_with("pub use ")
                || trimmed.starts_with("import ")
                || trimmed.starts_with("from ");
            if is_import && trimmed.contains(&rule.to_token) {
                out.push(DepViolation {
                    file: path.to_path_buf(),
                    line: idx + 1,
                    token: rule.to_token.clone(),
                });
            }
        }
    }
}

/// Computes added and removed `pub ` declaration lines between two revisions.
pub fn diff_public_api(before_src: &str, after_src: &str) -> (Vec<String>, Vec<String>) {
    let before: BTreeSet<String> = pub_decls(before_src);
    let after: BTreeSet<String> = pub_decls(after_src);
    let removed = before.difference(&after).cloned().collect();
    let added = after.difference(&before).cloned().collect();
    (removed, added)
}

fn pub_decls(src: &str) -> BTreeSet<String> {
    src.lines()
        .map(str::trim)
        .filter(|l| l.starts_with("pub "))
        .map(str::to_string)
        .collect()
}
