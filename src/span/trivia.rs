use crate::lang::LANG_SPECS;
use tree_sitter::Node;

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
    /// Exclusive 0-based ending line index of the symbol span.
    pub end: usize,
    /// Exclusive 0-based ending line index used when deleting the symbol and trailing blank lines.
    pub delete_end: usize,
    pub outer_start: usize,
    pub outer_end: usize,
}

#[derive(Clone, Copy)]
pub(super) struct Spec<'a> {
    pub(super) owner: Option<&'a str>,
    pub(super) kind: Option<&'a str>,
    pub(super) name: &'a str,
}

pub(super) fn parse_spec(raw: &str) -> Spec<'_> {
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

pub(super) fn is_trivia_kind(kind: &str) -> bool {
    LANG_SPECS
        .iter()
        .any(|spec| spec.trivia_kinds.contains(&kind))
}

pub(super) fn walk_trivia_start(node: Node<'_>, lines: &[&str]) -> usize {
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
