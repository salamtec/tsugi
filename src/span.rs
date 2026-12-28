use crate::lang::LANG_SPECS;
use std::iter::successors;
use tree_sitter::{Language, Node, Parser};

/// Line-indexed boundaries (0-based, half-open) for a symbol in source text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SymbolSpan {
    pub trivia_start: usize,
    pub header_start: usize,
    pub header_end: usize,
    pub body_start: usize,
    pub body_end: usize,
    pub body_byte_start: usize,
    pub body_byte_end: usize,
    pub end: usize,
    pub delete_end: usize,
    pub outer_start: usize,
    pub outer_end: usize,
}

#[derive(Clone, Copy)]
struct Spec<'a> {
    owner: Option<&'a str>,
    kind: Option<&'a str>,
    name: &'a str,
}

fn parse_spec(raw: &str) -> Spec<'_> {
    let (owner, tail) = raw.split_once("::").map_or((None, raw), |(o, m)| {
        (Some(o.split(':').next_back().unwrap_or(o).trim()), m)
    });
    tail.split_once(':').map_or(
        Spec {
            owner,
            kind: None,
            name: tail.trim(),
        },
        |(k, n)| Spec {
            owner,
            kind: Some(k.trim()),
            name: n.trim(),
        },
    )
}

fn is_trivia_kind(kind: &str) -> bool {
    LANG_SPECS
        .iter()
        .any(|spec| spec.trivia_kinds.contains(&kind))
}

fn walk_trivia_start(node: Node<'_>, lines: &[&str]) -> usize {
    let mut start = node.start_position().row;
    let mut cur = node.prev_sibling();
    while let Some(prev) = cur {
        let p_start = prev.start_position().row;
        let contiguous = (p_start..start).all(|r| !lines[r].trim().is_empty());
        if !is_trivia_kind(prev.kind()) || !contiguous {
            break;
        }
        start = p_start;
        cur = prev.prev_sibling();
    }
    start
}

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
    let field = (node.kind() == "impl_item")
        .then_some("type")
        .unwrap_or("name");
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
    let delete_end = usize::from(end < lines.len() && lines[end].trim().is_empty()) + end;
    let (header_end, body_start, body_end) =
        item.child_by_field_name("body")
            .map_or((end, end, end), |body| {
                let (b0, b1) = (body.start_position().row, body.end_position().row);
                is_py.then_some((b0, b0, end)).unwrap_or((
                    b0 + 1,
                    b0 + usize::from(b1 > b0),
                    b1 + usize::from(b1 == b0),
                ))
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
mod tests {
    use super::*;

    #[test]
    fn resolves_rust_trivia_and_macro_wrapper() {
        let src = "/// doc\n#[inline]\npub fn norm(x: i32) -> i32 {\n    x + 1\n}\n";
        let s = resolve_symbol_span(src, "norm", false).unwrap();
        assert_eq!(
            (
                s.trivia_start,
                s.header_start,
                s.body_start,
                s.body_end,
                s.end
            ),
            (0, 2, 3, 4, 5)
        );
        let msrc = "wrap! {\n    pub fn inner() -> i32 {\n        7\n    }\n}\n";
        let m = resolve_symbol_span(msrc, "inner", false).unwrap();
        assert_eq!((m.outer_start, m.outer_end), (0, 5));
    }

    #[test]
    fn resolves_single_line_byte_body_and_multi_item_macro() {
        let rs = "pub fn one(x: i32) -> i32 { x + 1 }\n";
        let s = resolve_symbol_span(rs, "one", false).unwrap();
        assert_eq!(&rs[s.body_byte_start..s.body_byte_end], "{ x + 1 }");

        let multi =
            "wrap! {\n    pub fn first() -> i32 { 1 }\n    pub fn second() -> i32 { 2 }\n}\n";
        let m = resolve_symbol_span(multi, "second", false).unwrap();
        assert_eq!(m.header_start, 2);
        assert_eq!(m.outer_start, 2);
    }

    #[cfg(all(feature = "lang-go", feature = "lang-c", feature = "lang-cpp"))]
    #[test]
    fn resolves_go_c_cpp_via_entry() {
        let go = "package p\nfunc Add(a, b int) int { return a + b }\n";
        let gs = resolve_symbol_span(go, "Add", false).unwrap();
        assert_eq!(
            &go[gs.body_byte_start..gs.body_byte_end],
            "{ return a + b }"
        );
        let c = "int mul(int a, int b) { return a * b; }\n";
        assert!(resolve_symbol_span(c, "mul", false).is_ok());
        let cpp = "int Box::get() { return 42; }\n";
        assert!(resolve_symbol_span(cpp, "get", false).is_ok());
    }
}
