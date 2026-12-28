use tsugi::resolve_symbol_span;

#[test]
fn resolves_rust_fn_with_trivia_and_impl_method() {
    let src = "/// Doc\n#[inline]\npub fn alpha(x: i32) -> i32 {\n    x + 1\n}\n\nstruct Foo;\nimpl Foo {\n    fn bar(&self) -> usize {\n        42\n    }\n}\n";
    let sp = resolve_symbol_span(src, "fn:alpha", false).unwrap();
    assert_eq!((sp.trivia_start, sp.header_start, sp.header_end), (0, 2, 3));
    assert_eq!(
        (sp.body_start, sp.body_end, sp.end, sp.delete_end),
        (3, 4, 5, 6)
    );
    assert_eq!((sp.outer_start, sp.outer_end), (0, 5));

    let m = resolve_symbol_span(src, "Foo::bar", false).unwrap();
    assert_eq!(
        (
            m.header_start,
            m.header_end,
            m.body_start,
            m.body_end,
            m.end
        ),
        (8, 9, 9, 10, 11)
    );
}

#[test]
fn resolves_python_decorated_function() {
    let src = "# comment\n@staticmethod\ndef compute(a, b):\n    return a + b\n";
    let sp = resolve_symbol_span(src, "compute", true).unwrap();
    assert_eq!((sp.trivia_start, sp.header_start, sp.header_end), (0, 2, 3));
    assert_eq!((sp.body_start, sp.body_end, sp.end), (3, 4, 4));
}

#[test]
fn resolves_macro_invocation_single_vs_multi_item() {
    let single = "/// macro doc\nwrap_one! {\n    pub fn solo() -> i32 {\n        1\n    }\n}\n";
    let s = resolve_symbol_span(single, "solo", false).unwrap();
    assert_eq!((s.trivia_start, s.header_start, s.end), (2, 2, 5));
    assert_eq!((s.outer_start, s.outer_end), (0, 6));

    let multi = "wrap_many! {\n    fn one() {}\n    fn two() {}\n}\n";
    let m = resolve_symbol_span(multi, "two", false).unwrap();
    assert_eq!((m.trivia_start, m.end), (2, 3));
    assert_eq!((m.outer_start, m.outer_end), (2, 3));
}
