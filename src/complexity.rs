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
    )
}

fn walk_fn_complexity(node: tree_sitter::Node<'_>, depth: usize, score: &mut usize) {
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
    let next_depth = depth + usize::from(nest);
    let mut cur = node.walk();
    for ch in node.children(&mut cur) {
        if !is_fn_kind(ch.kind()) {
            walk_fn_complexity(ch, next_depth, score);
        }
    }
}

fn collect_max_fn(node: tree_sitter::Node<'_>, best: &mut usize) {
    if is_fn_kind(node.kind()) {
        let mut s = 0usize;
        walk_fn_complexity(node, 0, &mut s);
        *best = (*best).max(s);
    }
    let mut cur = node.walk();
    for ch in node.children(&mut cur) {
        collect_max_fn(ch, best);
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
    collect_max_fn(tree.root_node(), &mut c);
    if c > max_complexity {
        return Err(format!(
            "Arborist check failed in {}: cognitive complexity {c} > {max_complexity}",
            path.display()
        ));
    }
    Ok(())
}
