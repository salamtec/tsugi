use std::path::Path;

use crate::lang::{lang_for_path, LangSpec};

fn bool_op_tag<'a>(node: tree_sitter::Node<'a>, text: &'a str, spec: &LangSpec) -> Option<&'a str> {
    if !matches!(node.kind(), "binary_expression" | "boolean_operator") {
        return None;
    }
    let op = node.child_by_field_name("operator")?;
    let tok = op.utf8_text(text.as_bytes()).ok()?;
    spec.bool_ops.contains(&tok).then_some(tok)
}

fn walk_fn_complexity(
    node: tree_sitter::Node<'_>,
    text: &str,
    spec: &LangSpec,
    depth: usize,
    parent_bool: Option<&str>,
    score: &mut usize,
) {
    let k = node.kind();
    let nest = spec.branch_kinds.contains(&k);
    if nest {
        *score += 1 + depth;
    } else if spec.flat_branch_kinds.contains(&k) {
        *score += 1;
    }
    let cur_bool = bool_op_tag(node, text, spec);
    if let Some(op) = cur_bool {
        if parent_bool != Some(op) {
            *score += 1;
        }
    }
    let next_depth = depth + usize::from(nest);
    let mut cur = node.walk();
    for ch in node.children(&mut cur) {
        if !spec.fn_kinds.contains(&ch.kind()) {
            walk_fn_complexity(ch, text, spec, next_depth, cur_bool, score);
        }
    }
}

fn collect_max_fn(node: tree_sitter::Node<'_>, text: &str, spec: &LangSpec, best: &mut usize) {
    if spec.fn_kinds.contains(&node.kind()) {
        let mut s = 0usize;
        walk_fn_complexity(node, text, spec, 0, None, &mut s);
        *best = (*best).max(s);
    }
    let mut cur = node.walk();
    for ch in node.children(&mut cur) {
        collect_max_fn(ch, text, spec, best);
    }
}

pub fn max_fn_complexity(path: &Path, text: &str) -> Result<usize, String> {
    let Some(spec) = lang_for_path(path) else {
        return Ok(0);
    };
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&(spec.language)())
        .map_err(|e| e.to_string())?;
    let Some(tree) = parser.parse(text, None) else {
        return Ok(0);
    };
    let mut c = 0usize;
    collect_max_fn(tree.root_node(), text, spec, &mut c);
    Ok(c)
}

pub fn check_max_fn_complexity(
    path: &Path,
    text: &str,
    max_complexity: usize,
) -> Result<(), String> {
    let c = max_fn_complexity(path, text)?;
    if c > max_complexity {
        return Err(format!(
            "Arborist check failed in {}: cognitive complexity {c} > {max_complexity}",
            path.display()
        ));
    }
    Ok(())
}

pub fn check_max_fn_complexity_delta(
    path: &Path,
    before: Option<&str>,
    after: &str,
    max_complexity: usize,
) -> Result<(), String> {
    let after_score = max_fn_complexity(path, after)?;
    if after_score <= max_complexity {
        return Ok(());
    }
    if let Some(prev) = before {
        if after_score <= max_fn_complexity(path, prev)? {
            return Ok(());
        }
    }
    Err(format!(
        "Arborist check failed in {}: cognitive complexity {after_score} > {max_complexity}",
        path.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_non_increasing_complexity_delta_above_limit() {
        let p = Path::new("a.rs");
        let before = "fn f(a: bool, b: bool, c: bool) { if a && b && c {} }\n";
        let same_score = "fn f(x: bool, y: bool, z: bool) { if x && y && z {} }\n";
        let worse_score =
            "fn f(x: bool, y: bool, z: bool, w: bool) { if x && y && z { if w {} } }\n";
        assert!(check_max_fn_complexity_delta(p, Some(before), same_score, 1).is_ok());
        assert!(check_max_fn_complexity_delta(p, Some(before), worse_score, 1).is_err());
        assert!(check_max_fn_complexity_delta(p, None, same_score, 1).is_err());
    }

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

        let py_match = "def m(x):\n    match x:\n        case 1:\n            if x:\n                return 1\n        case _:\n            return 0\n";
        assert!(check_max_fn_complexity(Path::new("m.py"), py_match, 3).is_ok());
        assert!(check_max_fn_complexity(Path::new("m.py"), py_match, 2).is_err());

        let py_lam = "def outer(x):\n    fn = lambda a, b: 1 if a else (2 if b else 3)\n    return fn(x, x)\n";
        assert!(check_max_fn_complexity(Path::new("lam.py"), py_lam, 3).is_ok());
        assert!(check_max_fn_complexity(Path::new("lam.py"), py_lam, 2).is_err());

        let ts_do = "function d(a: number | null, b: number): number { do { b = a ?? b; } while (b < 0); return b; }";
        assert!(check_max_fn_complexity(Path::new("d.ts"), ts_do, 2).is_ok());
        assert!(check_max_fn_complexity(Path::new("d.ts"), ts_do, 1).is_err());
    }

    #[cfg(feature = "lang-go")]
    #[test]
    fn scores_go_complexity() {
        let src = "package p\nfunc f(a, b bool) int { if a && b { return 1 }; return 0 }\n";
        assert!(check_max_fn_complexity(Path::new("f.go"), src, 2).is_ok());
        assert!(check_max_fn_complexity(Path::new("f.go"), src, 1).is_err());
    }

    #[cfg(feature = "lang-c")]
    #[test]
    fn scores_c_complexity() {
        let src = "int f(int a, int b) { if (a || b) { return 1; } return 0; }\n";
        assert!(check_max_fn_complexity(Path::new("f.c"), src, 2).is_ok());
        assert!(check_max_fn_complexity(Path::new("f.c"), src, 1).is_err());
    }

    #[cfg(feature = "lang-cpp")]
    #[test]
    fn scores_cpp_complexity() {
        let src = "int f(int a, int b) { try { if (a && b) return 1; } catch (...) { return -1; } return 0; }\n";
        assert!(check_max_fn_complexity(Path::new("f.cpp"), src, 5).is_ok());
        assert!(check_max_fn_complexity(Path::new("f.cpp"), src, 4).is_err());
    }
}
