//! Read-only architectural dependency, dead-symbol, and public API checks.

use crate::policy::LexScanner;
use std::collections::BTreeSet;
use std::path::Path;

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

/// Checks whether `symbol` has zero code references outside its declaration line and test files.
pub fn can_safely_prune(files: &[(std::path::PathBuf, String)], symbol: &str) -> bool {
    let mut non_decl_hits = 0usize;
    for (path, src) in files {
        let path_str = path.to_string_lossy().replace('\\', "/");
        if path_str.contains("tests/") || path_str.ends_with("_tests.rs") {
            continue;
        }
        let mut lexer = LexScanner::default();
        for line in src.lines() {
            let code = lexer.strip_line(line);
            let trimmed = code.trim();
            if !is_decl_line(trimmed, symbol) && contains_word(trimmed, symbol) {
                non_decl_hits += 1;
            }
        }
    }
    non_decl_hits == 0
}

fn is_decl_line(trimmed: &str, symbol: &str) -> bool {
    trimmed.contains(&format!("fn {symbol}"))
        || trimmed.contains(&format!("struct {symbol}"))
        || trimmed.contains(&format!("enum {symbol}"))
        || trimmed.contains(&format!("def {symbol}"))
}

fn contains_word(line: &str, word: &str) -> bool {
    let mut start = 0usize;
    while let Some(rel) = line[start..].find(word) {
        let idx = start + rel;
        let end = idx + word.len();
        let left_ok = line[..idx]
            .chars()
            .next_back()
            .is_none_or(|c| !is_ident_char(c));
        let right_ok = line[end..].chars().next().is_none_or(|c| !is_ident_char(c));
        if left_ok && right_ok {
            return true;
        }
        start = end;
    }
    false
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn contains_import_segment(line: &str, token: &str) -> bool {
    let mut start = 0usize;
    while let Some(rel) = line[start..].find(token) {
        let idx = start + rel;
        let end = idx + token.len();
        let left_ok = line[..idx]
            .chars()
            .next_back()
            .is_none_or(|c| !is_ident_char(c));
        let right_ok = line[end..].chars().next().is_none_or(|c| !is_ident_char(c));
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
    let matching: Vec<&ForbiddenEdge> = rules
        .iter()
        .filter(|rule| norm.starts_with(&rule.from_prefix))
        .collect();
    if matching.is_empty() {
        return;
    }
    let mut lexer = LexScanner::default();
    for (idx, line) in src.lines().enumerate() {
        let code = lexer.strip_line(line);
        let trimmed = code.trim();
        let is_import = trimmed.starts_with("use ")
            || trimmed.starts_with("pub use ")
            || trimmed.starts_with("import ")
            || trimmed.starts_with("from ");
        if !is_import {
            continue;
        }
        for rule in &matching {
            if contains_import_segment(trimmed, &rule.to_token) {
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
