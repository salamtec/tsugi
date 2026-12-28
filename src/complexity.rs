use std::path::Path;

fn lang_for_path(path: &Path) -> Option<tree_sitter::Language> {
    match path.extension().and_then(|s| s.to_str()) {
        Some("rs") => Some(tree_sitter_rust::LANGUAGE.into()),
        Some("py") => Some(tree_sitter_python::LANGUAGE.into()),
        Some("ts") => Some(tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()),
        Some("tsx" | "js" | "jsx" | "mjs" | "cjs") => {
            Some(tree_sitter_typescript::LANGUAGE_TSX.into())
        }
        _ => None,
    }
}

fn is_fn_kind(kind: &str) -> bool {
    matches!(
        kind,
        "function_item"
            | "function_definition"
            | "function_declaration"
            | "method_definition"
            | "arrow_function"
            | "function_expression"
            | "closure_expression"
    )
}

fn bool_op_tag<'a>(node: tree_sitter::Node<'a>, text: &'a str) -> Option<&'a str> {
    if !matches!(node.kind(), "binary_expression" | "boolean_operator") {
        return None;
    }
    let op = node.child_by_field_name("operator")?;
    let tok = op.utf8_text(text.as_bytes()).ok()?;
    matches!(tok, "&&" | "||" | "and" | "or").then_some(tok)
}

fn walk_fn_complexity(
    node: tree_sitter::Node<'_>,
    text: &str,
    depth: usize,
    parent_bool: Option<&str>,
    score: &mut usize,
) {
    let k = node.kind();
    let nest = matches!(
        k,
        "if_expression"
            | "if_statement"
            | "for_expression"
            | "for_statement"
            | "while_expression"
            | "while_statement"
            | "loop_expression"
            | "match_expression"
            | "switch_statement"
            | "conditional_expression"
            | "ternary_expression"
            | "try_statement"
    );
    if nest {
        *score += 1 + depth;
    } else if matches!(
        k,
        "else_clause" | "elif_clause" | "catch_clause" | "except_clause"
    ) {
        *score += 1;
    }
    let cur_bool = bool_op_tag(node, text);
    if let Some(op) = cur_bool {
        if parent_bool != Some(op) {
            *score += 1;
        }
    }
    let next_depth = depth + usize::from(nest);
    let mut cur = node.walk();
    for ch in node.children(&mut cur) {
        if !is_fn_kind(ch.kind()) {
            walk_fn_complexity(ch, text, next_depth, cur_bool, score);
        }
    }
}

fn collect_max_fn(node: tree_sitter::Node<'_>, text: &str, best: &mut usize) {
    if is_fn_kind(node.kind()) {
        let mut s = 0usize;
        walk_fn_complexity(node, text, 0, None, &mut s);
        *best = (*best).max(s);
    }
    let mut cur = node.walk();
    for ch in node.children(&mut cur) {
        collect_max_fn(ch, text, best);
    }
}

pub fn check_max_fn_complexity(
    path: &Path,
    text: &str,
    max_complexity: usize,
) -> Result<(), String> {
    let Some(lang) = lang_for_path(path) else {
        return Ok(());
    };
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&lang).map_err(|e| e.to_string())?;
    let Some(tree) = parser.parse(text, None) else {
        return Ok(());
    };
    let mut c = 0usize;
    collect_max_fn(tree.root_node(), text, &mut c);
    if c > max_complexity {
        return Err(format!(
            "Arborist check failed in {}: cognitive complexity {c} > {max_complexity}",
            path.display()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scores_boolean_chains_and_isolates_nested_fns() {
        let rs = "fn f(a: bool, b: bool, c: bool) { if a && b && c || a { let _g = || { if a { if b {} } }; } }";
        assert!(check_max_fn_complexity(Path::new("a.rs"), rs, 3).is_ok());
        assert!(check_max_fn_complexity(Path::new("a.rs"), rs, 2).is_err());

        let py = "def f(a, b, c):\n    if a and b or c:\n        def inner(x):\n            if x:\n                if x:\n                    return 1\n";
        assert!(check_max_fn_complexity(Path::new("a.py"), py, 3).is_ok());
        assert!(check_max_fn_complexity(Path::new("a.py"), py, 2).is_err());

        let ts = "function f(a: boolean, b: boolean): number { return a && b ? 1 : 0; }";
        assert!(check_max_fn_complexity(Path::new("a.ts"), ts, 2).is_ok());
        assert!(check_max_fn_complexity(Path::new("a.ts"), ts, 1).is_err());

        let js = "const f = (a, b) => { if (a || b) { return 1; } return 0; };";
        assert!(check_max_fn_complexity(Path::new("a.js"), js, 2).is_ok());
        assert!(check_max_fn_complexity(Path::new("a.js"), js, 1).is_err());
    }
}
