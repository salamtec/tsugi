use tsugi::span::resolve_symbol_span;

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

    let multi = "wrap! {\n    pub fn first() -> i32 { 1 }\n    pub fn second() -> i32 { 2 }\n}\n";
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
