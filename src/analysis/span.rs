use std::iter::successors;
use tree_sitter::{Language, Node, Parser};

#[path = "span/trivia.rs"]
mod trivia;
pub use trivia::SymbolSpan;
use trivia::*;

fn node_kind_tag(kind: &str) -> Option<&'static str> {
    match kind {
        "function_item" | "function_definition" | "function_declaration" | "method_definition" => {
            Some("fn")
        }
        "struct_item" => Some("struct"),
        "enum_item" | "enum_declaration" => Some("enum"),
        "trait_item" | "interface_declaration" => Some("trait"),
        "impl_item" => Some("impl"),
        "class_definition" | "class_declaration" => Some("class"),
        "type_item" | "type_alias_declaration" => Some("type"),
        "const_item" => Some("const"),
        "static_item" => Some("static"),
        "mod_item" => Some("mod"),
        "macro_definition" => Some("macro"),
        _ => None,
    }
}

fn children(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    successors(node.child(0), |c| c.next_sibling())
}

fn extract_item_name<'a>(node: Node<'_>, src: &'a str) -> Option<&'a str> {
    let field = if node.kind() == "impl_item" {
        "type"
    } else {
        "name"
    };
    let target = node.child_by_field_name(field)?;
    let raw = src.get(target.start_byte()..target.end_byte())?.trim();
    let base = raw.split('<').next().unwrap_or(raw).trim();
    base.split("::")
        .last()
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn build_span(item: Node<'_>, outer: Node<'_>, lines: &[&str], is_py: bool) -> SymbolSpan {
    let trivia_start = walk_trivia_start(outer, lines);
    let header_start = item.start_position().row;
    let end = item.end_position().row + 1;
    let mut delete_end = end;
    while delete_end < lines.len() && lines[delete_end].trim().is_empty() {
        delete_end += 1;
    }
    let (header_end, body_start, body_end) =
        item.child_by_field_name("body")
            .map_or((end, end, end), |body| {
                let (b0, b1) = (body.start_position().row, body.end_position().row);
                if is_py {
                    (b0, b0, end)
                } else {
                    (
                        b0 + 1,
                        b0 + usize::from(b1 > b0),
                        b1 + usize::from(b1 == b0),
                    )
                }
            });
    SymbolSpan {
        body_byte_start: item
            .child_by_field_name("body")
            .map_or(0, |b| b.start_byte()),
        body_byte_end: item.child_by_field_name("body").map_or(0, |b| b.end_byte()),
        trivia_start,
        header_start,
        header_end,
        body_start,
        body_end,
        end,
        delete_end,
        outer_start: trivia_start,
        outer_end: end,
    }
}

fn parse_tree(src: &str, lang: Language) -> Option<tree_sitter::Tree> {
    let mut parser = Parser::new();
    parser.set_language(&lang).ok()?;
    parser.parse(src, None)
}

fn search_macro_invocation(
    mac: Node<'_>,
    lines: &[&str],
    src: &str,
    spec: Spec<'_>,
    owner: Option<&str>,
) -> Option<SymbolSpan> {
    let tt = children(mac).find(|c| c.kind() == "token_tree")?;
    let inner = src.get(tt.start_byte().saturating_add(1)..tt.end_byte().saturating_sub(1))?;
    let padded = format!("{}{inner}", "\n".repeat(tt.start_position().row));
    let tree = parse_tree(&padded, tree_sitter_rust::LANGUAGE.into())?;
    let root = tree.root_node();
    let count = children(root)
        .filter(|c| node_kind_tag(c.kind()).is_some())
        .count();
    let mut span = search_node(root, lines, &padded, spec, owner, false)?;
    (count == 1).then(|| {
        span.outer_start = walk_trivia_start(mac, lines);
        span.outer_end = mac.end_position().row + 1;
    });
    Some(span)
}

fn search_node(
    node: Node<'_>,
    lines: &[&str],
    src: &str,
    spec: Spec<'_>,
    owner: Option<&str>,
    is_py: bool,
) -> Option<SymbolSpan> {
    let item = (node.kind() == "decorated_definition")
        .then(|| children(node).find(|c| node_kind_tag(c.kind()).is_some()))
        .flatten()
        .unwrap_or(node);
    let matched = node_kind_tag(item.kind()).is_some_and(|tag| {
        spec.kind.is_none_or(|k| k == tag)
            && spec.owner == owner
            && extract_item_name(item, src) == Some(spec.name)
    });
    matched
        .then(|| build_span(item, node, lines, is_py))
        .or_else(|| {
            (item.kind() == "macro_invocation" && !is_py)
                .then(|| search_macro_invocation(item, lines, src, spec, owner))
                .flatten()
        })
        .or_else(|| {
            let next_owner = matches!(
                item.kind(),
                "impl_item" | "class_definition" | "class_declaration"
            )
            .then(|| extract_item_name(item, src))
            .flatten()
            .or(owner);
            children(item).find_map(|c| search_node(c, lines, src, spec, next_owner, is_py))
        })
}

/// Resolves a symbol specification (e.g., `foo`, `fn:foo`, `Type::method`) to line spans.
pub fn resolve_symbol_span(src: &str, spec: &str, is_py: bool) -> Result<SymbolSpan, String> {
    let parsed = parse_spec(spec);
    (!parsed.name.is_empty())
        .then_some(())
        .ok_or_else(|| format!("invalid symbol spec '{spec}'"))?;
    let lines: Vec<&str> = src.lines().collect();
    let run = |lang| {
        parse_tree(src, lang)
            .and_then(|t| search_node(t.root_node(), &lines, src, parsed, None, is_py))
    };
    let found = is_py
        .then(|| run(tree_sitter_python::LANGUAGE.into()))
        .flatten()
        .or_else(|| {
            (!is_py)
                .then(|| run(tree_sitter_rust::LANGUAGE.into()))
                .flatten()
        })
        .or_else(|| {
            (!is_py)
                .then(|| run(tree_sitter_typescript::LANGUAGE_TSX.into()))
                .flatten()
        });
    #[cfg(any(feature = "lang-go", feature = "lang-c", feature = "lang-cpp"))]
    let found = found.or_else(|| {
        ["probe.go", "probe.c", "probe.cpp"]
            .into_iter()
            .find_map(|p| resolve_extra_lang_span(std::path::Path::new(p), src, spec))
    });
    found.ok_or_else(|| format!("symbol '{spec}' not found"))
}

#[cfg(any(feature = "lang-go", feature = "lang-c", feature = "lang-cpp"))]
pub fn resolve_extra_lang_span(
    path: &std::path::Path,
    src: &str,
    name: &str,
) -> Option<SymbolSpan> {
    let spec = crate::lang::lang_for_path(path)?;
    if !matches!(spec.id, "go" | "c" | "cpp") {
        return None;
    }
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&(spec.language)()).ok()?;
    let tree = parser.parse(src, None)?;
    let mut stack = vec![tree.root_node()];
    while let Some(n) = stack.pop() {
        if spec.fn_kinds.contains(&n.kind()) {
            let decl = n
                .child_by_field_name("name")
                .or_else(|| n.child_by_field_name("declarator"));
            let hit = decl
                .and_then(|d| d.utf8_text(src.as_bytes()).ok())
                .is_some_and(|t| {
                    t == name
                        || t.starts_with(&format!("{name}("))
                        || t.contains(&format!("::{name}("))
                });
            if hit {
                let body = n.child_by_field_name("body")?;
                let hs = n.start_position().row;
                let bs = body.start_position().row;
                let be = body.end_position().row;
                let end = n.end_position().row + 1;
                return Some(SymbolSpan {
                    trivia_start: hs,
                    header_start: hs,
                    header_end: bs,
                    body_start: bs,
                    body_end: be,
                    body_byte_start: body.start_byte(),
                    body_byte_end: body.end_byte(),
                    end,
                    outer_start: hs,
                    outer_end: end,
                    delete_end: end,
                });
            }
        }
        let mut cur = n.walk();
        for ch in n.children(&mut cur) {
            stack.push(ch);
        }
    }
    None
}

#[cfg(test)]
mod delete_span_tests {
    use super::resolve_symbol_span;

    #[test]
    fn consumes_pep8_double_blank_lines_after_deleted_python_fn() {
        let src = "def first():\n    return 1\n\n\ndef second():\n    return 2\n";
        let span = resolve_symbol_span(src, "first", true).unwrap();
        let lines: Vec<&str> = src.lines().collect();
        assert_eq!(lines[span.delete_end], "def second():");
    }
}
