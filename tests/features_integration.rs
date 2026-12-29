use tsugi::features::{ast_grep_lines, inspect_dependency_slice, preview_unified_diff, AstFilter};

#[test]
fn ast_grep_slice_and_diff_preview_work() {
    let src = "\
// target in comment
struct Config { port: u16 }
pub fn run(cfg: Config) -> u16 {
    let msg = \"target in string\";
    let _ = msg;
    target_helper(cfg.port)
}
fn target_helper(p: u16) -> u16 { p + 1 }
";
    let code_hits = ast_grep_lines(src, "target", AstFilter::CodeOnly);
    let hit_lines: Vec<usize> = code_hits.iter().map(|(n, _)| *n).collect();
    assert_eq!(hit_lines, vec![6, 8]);

    let deps = inspect_dependency_slice(src, "target_helper(cfg.port) Config");
    assert_eq!(deps.len(), 2);

    let diff = preview_unified_diff(std::path::Path::new("a.rs"), "let x = 1;\n", "let x = 2;\n");
    assert!(diff.contains("-let x = 1;\n+let x = 2;\n"));
}

#[test]
fn call_graph_anchor_insert_undo_diff_and_json_work() {
    use tsugi::features::{
        apply_pb2_insert_anchor, call_edges_in_source, format_json_records, preview_undo_diff,
    };

    let code = "fn alpha() {\n    beta();\n}\nfn beta() {}\n";
    let edges = call_edges_in_source(code);
    assert_eq!(edges, vec![("alpha".to_string(), "beta".to_string())]);

    let before_ins = apply_pb2_insert_anchor(code, "fn beta()", "// note", true).unwrap();
    assert!(before_ins.contains("// note\nfn beta()"));
    let after_ins = apply_pb2_insert_anchor(code, "fn beta()", "// tail", false).unwrap();
    assert!(after_ins.contains("fn beta() {}\n// tail"));

    let undo = preview_undo_diff(std::path::Path::new("x.rs"), "let a = 1;\n", "let a = 2;\n");
    assert!(undo.contains("-let a = 2;\n+let a = 1;\n"));

    let json = format_json_records("map", &[("src/lib.rs".into(), 3, "pub fn ok()".into())]);
    assert!(json.contains("\"schema\":\"tsugi.v1\""));
    assert!(json.contains("\"command\":\"map\""));
}
