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
