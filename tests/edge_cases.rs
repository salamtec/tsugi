use tsugi::{prepend_line_if_missing, resolve_symbol_span};

#[test]
fn prepend_line_preserves_crlf_empty_and_no_trailing_newline() {
    assert_eq!(prepend_line_if_missing("", "use std::io;"), "use std::io;");
    assert_eq!(
        prepend_line_if_missing("fn a() {}", "use std::io;"),
        "use std::io;\nfn a() {}"
    );
    assert_eq!(
        prepend_line_if_missing("fn a() {}\r\nfn b() {}\r\n", "use std::io;"),
        "use std::io;\r\nfn a() {}\r\nfn b() {}\r\n"
    );
    assert_eq!(
        prepend_line_if_missing("  use std::io;  \r\nfn a() {}", "use std::io;"),
        "  use std::io;  \r\nfn a() {}"
    );
}

#[test]
fn resolves_utf8_comments_and_strings_without_splitting_chars() {
    let src = "// Привет, мир 🚀\npub fn greet() -> &'static str {\n    \"кириллица ✨\"\n}";
    let span = resolve_symbol_span(src, "greet", false).unwrap();
    let lines: Vec<&str> = src.lines().collect();
    assert!(span.trivia_start <= span.header_start);
    assert!(span.header_start <= span.body_end);
    assert!(span.body_end < lines.len());
    let joined = lines[span.trivia_start..=span.body_end].join("\n");
    assert!(joined.contains("Привет, мир 🚀"));
    assert!(joined.contains("pub fn greet()"));
    assert!(joined.contains("кириллица ✨"));
}
