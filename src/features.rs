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
