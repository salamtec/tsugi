use std::iter::successors;
use std::path::Path;
use tree_sitter::{Language, Node, Parser};

#[derive(Copy, Clone)]
enum LangKind {
    Rust,
    Python,
    JsTs,
}

fn find_first_error(node: Node<'_>) -> Option<(usize, usize, &'static str)> {
    let p = node.start_position();
    node.is_error()
        .then_some((p.row + 1, p.column + 1, "syntax error"))
        .or_else(|| {
            node.is_missing()
                .then_some((p.row + 1, p.column + 1, "missing token"))
        })
        .or_else(|| successors(node.child(0), |c| c.next_sibling()).find_map(find_first_error))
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

fn is_function_node(kind: &str) -> bool {
    matches!(
        kind,
        "function_item"
            | "function_definition"
            | "function_declaration"
            | "method_definition"
            | "arrow_function"
    )
}

fn ast_branch_score(node: Node<'_>, depth: usize, lang: LangKind) -> usize {
    let branched = match lang {
        LangKind::Python => is_py_branch(node.kind()),
        LangKind::Rust => is_rust_branch(node.kind()),
        LangKind::JsTs => is_jsts_branch(node.kind()),
    };
    let self_score = usize::from(branched) * (1 + depth);
    let next_depth = depth + usize::from(branched);
    let kids = successors(node.child(0), |c| c.next_sibling());
    self_score
        + kids
            .map(|c| ast_branch_score(c, next_depth, lang))
            .sum::<usize>()
}

fn max_function_complexity(node: Node<'_>, lang: LangKind) -> Option<usize> {
    let kids_max = successors(node.child(0), |c| c.next_sibling())
        .filter_map(|c| max_function_complexity(c, lang))
        .max();
    is_function_node(node.kind())
        .then(|| ast_branch_score(node, 0, lang))
        .map_or(kids_max, |own| Some(kids_max.map_or(own, |k| k.max(own))))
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
    let limit = match std::env::var("PATCHER_MAX_COMPLEXITY") {
        Ok(raw) => raw
            .parse::<usize>()
            .map_err(|err| format!("Invalid PATCHER_MAX_COMPLEXITY value '{raw}': {err}"))?,
        Err(std::env::VarError::NotPresent) => 15,
        Err(err) => return Err(format!("Invalid PATCHER_MAX_COMPLEXITY env var: {err}")),
    };
    let score =
        max_function_complexity(root, lang).unwrap_or_else(|| ast_branch_score(root, 0, lang));
    (score <= limit).then_some(()).ok_or_else(|| {
        format!(
            "Arborist check failed in {}: cognitive complexity {score}",
            path.display()
        )
    })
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

/// Dispatches AST syntax and complexity validation based on file extension.
pub fn validate_path_ast(path: &Path, content: &str) -> Result<(), String> {
    match path.extension().and_then(|e| e.to_str()) {
        Some("rs") => validate_rust_ast(path, content),
        Some("py") => validate_python_ast(path, content),
        Some("js" | "jsx" | "mjs" | "cjs") => validate_js_ast(path, content),
        Some("ts") => validate_ts_ast(path, content),
        Some("tsx") => validate_tsx_ast(path, content),
        _ => Ok(()),
    }
}
