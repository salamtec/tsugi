use std::path::Path;
use tree_sitter::{Language, Node, Parser};

#[derive(Copy, Clone)]
enum LangKind {
    Rust,
    Python,
    JsTs,
}

fn find_first_error(node: Node<'_>) -> Option<(usize, usize, &'static str)> {
    if node.is_error() {
        let p = node.start_position();
        return Some((p.row + 1, p.column + 1, "syntax error"));
    }
    if node.is_missing() {
        let p = node.start_position();
        return Some((p.row + 1, p.column + 1, "missing token"));
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if let Some(err) = find_first_error(child) {
            return Some(err);
        }
    }
    None
}

fn is_rust_branch(kind: &str) -> bool {
    matches!(
        kind,
        "if_expression"
            | "for_expression"
            | "while_expression"
            | "loop_expression"
            | "match_expression"
    )
}

fn is_py_branch(kind: &str) -> bool {
    matches!(
        kind,
        "if_statement"
            | "elif_clause"
            | "for_statement"
            | "while_statement"
            | "try_statement"
            | "except_clause"
            | "with_statement"
    )
}

fn is_jsts_branch(kind: &str) -> bool {
    matches!(
        kind,
        "if_statement"
            | "for_statement"
            | "for_in_statement"
            | "while_statement"
            | "do_statement"
            | "switch_statement"
            | "catch_clause"
            | "ternary_expression"
    )
}

fn ast_branch_score(node: Node<'_>, depth: usize, lang: LangKind) -> usize {
    let mut score = 0usize;
    let branched = match lang {
        LangKind::Python => is_py_branch(node.kind()),
        LangKind::Rust => is_rust_branch(node.kind()),
        LangKind::JsTs => is_jsts_branch(node.kind()),
    };
    let next_depth = if branched {
        score += 1 + depth;
        depth + 1
    } else {
        depth
    };
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        score += ast_branch_score(child, next_depth, lang);
    }
    score
}

fn parse_with_lang(
    path: &Path,
    content: &str,
    lang: Language,
) -> Result<tree_sitter::Tree, String> {
    let mut parser = Parser::new();
    parser.set_language(&lang).map_err(|e| {
        format!(
            "Failed to configure tree-sitter for {}: {e}",
            path.display()
        )
    })?;
    let tree = parser
        .parse(content, None)
        .ok_or_else(|| format!("Failed to parse {}", path.display()))?;
    let root = tree.root_node();
    if root.has_error() {
        let (ln, col, kind) = find_first_error(root).unwrap_or((1, 1, "syntax error"));
        return Err(format!(
            "SyntaxError in {}:{ln}:{col}: {kind}",
            path.display()
        ));
    }
    Ok(tree)
}

fn check_complexity(path: &Path, root: Node<'_>, lang: LangKind) -> Result<(), String> {
    let limit = std::env::var("PATCHER_MAX_COMPLEXITY")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(5);
    let score = ast_branch_score(root, 0, lang);
    if score > limit {
        return Err(format!(
            "Arborist check failed in {}: cognitive complexity {score}",
            path.display()
        ));
    }
    Ok(())
}

/// Validates Python syntax and complexity limits for `content` at `path`.
///
/// # Errors
/// Returns an error if `content` contains syntax errors or exceeds branch complexity limits.
/// ```
/// use std::path::Path;
/// assert!(tsugi::syntax::validate_python_ast(Path::new("a.py"), "def ok():\n    return 1\n").is_ok());
/// ```
pub fn validate_python_ast(path: &Path, content: &str) -> Result<(), String> {
    let tree = parse_with_lang(path, content, tree_sitter_python::LANGUAGE.into())?;
    check_complexity(path, tree.root_node(), LangKind::Python)
}

/// Validates Rust syntax and complexity limits for `content` at `path`.
pub fn validate_rust_ast(path: &Path, content: &str) -> Result<(), String> {
    let tree = parse_with_lang(path, content, tree_sitter_rust::LANGUAGE.into())?;
    check_complexity(path, tree.root_node(), LangKind::Rust)
}

/// Validates JavaScript syntax and complexity limits for `content` at `path`.
pub fn validate_js_ast(path: &Path, content: &str) -> Result<(), String> {
    let tree = parse_with_lang(path, content, tree_sitter_javascript::LANGUAGE.into())?;
    check_complexity(path, tree.root_node(), LangKind::JsTs)
}

/// Validates TypeScript syntax and complexity limits for `content` at `path`.
pub fn validate_ts_ast(path: &Path, content: &str) -> Result<(), String> {
    let tree = parse_with_lang(
        path,
        content,
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
    )?;
    check_complexity(path, tree.root_node(), LangKind::JsTs)
}

/// Validates TSX syntax and complexity limits for `content` at `path`.
pub fn validate_tsx_ast(path: &Path, content: &str) -> Result<(), String> {
    let tree = parse_with_lang(path, content, tree_sitter_typescript::LANGUAGE_TSX.into())?;
    check_complexity(path, tree.root_node(), LangKind::JsTs)
}
