use std::path::PathBuf;
use tsugi::features::{
    ast_grep_lines, call_edges_in_source, can_safely_prune, check_arch_deps, diff_public_api,
    format_json_records, inspect_dependency_slice, preview_undo_diff, preview_unified_diff,
    AstFilter, ForbiddenEdge,
};

#[test]
fn ast_grep_slice_diff_calls_and_ro_checks_work() {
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

    let code = "fn alpha() {\n    beta();\n}\nfn beta() {}\n";
    assert_eq!(
        call_edges_in_source(code),
        vec![("alpha".to_string(), "beta".to_string())]
    );

    let undo = preview_undo_diff(std::path::Path::new("x.rs"), "let a = 1;\n", "let a = 2;\n");
    assert!(undo.contains("-let a = 2;\n+let a = 1;\n"));

    let json = format_json_records("map", &[("src/lib.rs".into(), 3, "pub fn ok()".into())]);
    assert!(json.contains("\"schema\":\"tsugi.v1\""));

    let files =
        vec![
        (
            PathBuf::from("src/core/mod.rs"),
            "use crate::ui::view;\nfn unused_fn() {}\nfn used_fn() {}\nfn entry() { used_fn(); }\n"
                .into(),
        ),
        (PathBuf::from("tests/t.rs"), "fn call() { unused_fn(); }\n".into()),
    ];
    assert!(can_safely_prune(&files, "unused_fn"));
    assert!(!can_safely_prune(&files, "used_fn"));

    let rules = vec![ForbiddenEdge {
        from_prefix: "src/core/".into(),
        to_token: "crate::ui".into(),
    }];
    let violations = check_arch_deps(&files, &rules);
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].line, 1);

    let (removed, added) = diff_public_api("pub fn old_api() {}\n", "pub fn new_api() {}\n");
    assert_eq!(removed, vec!["pub fn old_api() {}"]);
    assert_eq!(added, vec!["pub fn new_api() {}"]);
}

#[test]
fn core_cli_readonly_commands_work() {
    let tmp = tempfile::tempdir().unwrap();
    let sample = tmp.path().join("sample.rs");
    std::fs::write(&sample, "fn alpha() {\n    beta();\n}\nfn beta() {}\n").unwrap();
    let bin = env!("CARGO_BIN_EXE_tsugi");
    let plain = std::process::Command::new(bin)
        .args(["calls", sample.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        plain.status.success(),
        "{}",
        String::from_utf8_lossy(&plain.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&plain.stdout).trim(),
        "alpha -> beta"
    );

    let old_fp = tmp.path().join("old.rs");
    let new_fp = tmp.path().join("new.rs");
    std::fs::write(&old_fp, "pub fn old_api() {}\n").unwrap();
    std::fs::write(&new_fp, "pub fn new_api() {}\n").unwrap();
    let ad = std::process::Command::new(bin)
        .args([
            "api-diff",
            old_fp.to_str().unwrap(),
            new_fp.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        ad.status.success(),
        "{}",
        String::from_utf8_lossy(&ad.stderr)
    );
    let ad_out = String::from_utf8_lossy(&ad.stdout);
    assert!(ad_out.contains("- pub fn old_api() {}"));
    assert!(ad_out.contains("+ pub fn new_api() {}"));

    let core_dir = tmp.path().join("src").join("core");
    std::fs::create_dir_all(&core_dir).unwrap();
    std::fs::write(
        core_dir.join("mod.rs"),
        "use crate::ui::view;\nfn dead_sym() {}\nfn live_sym() {}\npub fn run() { live_sym(); }\n",
    )
    .unwrap();
    let prefix = core_dir.to_string_lossy().replace('\\', "/");
    let cd = std::process::Command::new(bin)
        .args([
            "check-deps",
            tmp.path().to_str().unwrap(),
            &prefix,
            "crate::ui",
        ])
        .output()
        .unwrap();
    assert!(!cd.status.success());
    assert!(String::from_utf8_lossy(&cd.stderr).contains("forbidden import crate::ui"));

    let pr_ok = std::process::Command::new(bin)
        .args(["prune", tmp.path().to_str().unwrap(), "dead_sym"])
        .output()
        .unwrap();
    assert!(
        pr_ok.status.success(),
        "{}",
        String::from_utf8_lossy(&pr_ok.stderr)
    );
    let pr_fail = std::process::Command::new(bin)
        .args(["prune", tmp.path().to_str().unwrap(), "live_sym"])
        .output()
        .unwrap();
    assert!(!pr_fail.status.success());
}

#[test]
fn core_cli_flags_ast_no_ignore_and_undo_diff_work() {
    let tmp = tempfile::tempdir().unwrap();
    let sample = tmp.path().join("mod.rs");
    std::fs::write(
        &sample,
        "// needle in comment\npub fn entry() {\n    needle_call();\n}\n",
    )
    .unwrap();
    let bin = env!("CARGO_BIN_EXE_tsugi");
    let grep_out = std::process::Command::new(bin)
        .args(["grep", "--ast", "code", "needle", sample.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        grep_out.status.success(),
        "{}",
        String::from_utf8_lossy(&grep_out.stderr)
    );
    let gstdout = String::from_utf8_lossy(&grep_out.stdout);
    assert!(gstdout.contains(":3:"), "{gstdout}");
    assert!(!gstdout.contains(":1:"), "{gstdout}");

    let map_out = std::process::Command::new(bin)
        .args(["map", "--no-ignore", tmp.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        map_out.status.success(),
        "{}",
        String::from_utf8_lossy(&map_out.stderr)
    );
    assert!(String::from_utf8_lossy(&map_out.stdout).contains("mod.rs"));

    let snap = tmp.path().join("snap.rs");
    std::fs::write(&snap, "let a = 1;\n").unwrap();
    let cur = tmp.path().join("cur.rs");
    std::fs::write(&cur, "let a = 2;\n").unwrap();
    let undo_out = std::process::Command::new(bin)
        .args([
            "undo",
            "--diff",
            snap.to_str().unwrap(),
            cur.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        undo_out.status.success(),
        "{}",
        String::from_utf8_lossy(&undo_out.stderr)
    );
    assert!(String::from_utf8_lossy(&undo_out.stdout).contains("-let a = 2;\n+let a = 1;\n"));
}

#[test]
fn opcode_table_deps_file_and_ext_filter_work() {
    use tsugi::opcode_table::{
        lookup_core_opcode, parse_deps_rules, split_ext_flag, CoreOpcodeAction,
    };

    let write_spec = lookup_core_opcode("W <<").unwrap();
    assert_eq!(write_spec.action, CoreOpcodeAction::WriteFile);
    assert_eq!(write_spec.terminator, Some(">>>"));
    let eq_spec = lookup_core_opcode("= foo <<").unwrap();
    assert_eq!(eq_spec.action, CoreOpcodeAction::ExactBlock);
    assert_eq!(eq_spec.terminator, Some("==="));

    let parsed = parse_deps_rules("# comment\nsrc/core/ -> ui_layer\n").unwrap();
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].from_prefix, "src/core/");
    assert_eq!(parsed[0].to_token, "ui_layer");
    assert!(parse_deps_rules("broken rule without arrow").is_err());

    let args: Vec<String> = vec!["--ext".into(), "py,ts".into(), "dir".into()];
    let (exts, rest) = split_ext_flag(&args).unwrap();
    assert_eq!(exts, vec!["py", "ts"]);
    assert_eq!(rest, vec!["dir"]);

    let tmp = tempfile::tempdir().unwrap();
    let core_dir = tmp.path().join("src").join("core");
    std::fs::create_dir_all(&core_dir).unwrap();
    std::fs::write(core_dir.join("svc.py"), "import ui_layer\n").unwrap();
    let prefix = core_dir.to_string_lossy().replace('\\', "/");
    std::fs::write(
        tmp.path().join(".tsugi-deps"),
        format!("{prefix} -> ui_layer\n"),
    )
    .unwrap();

    let bin = env!("CARGO_BIN_EXE_tsugi");
    let fail = std::process::Command::new(bin)
        .args(["check-deps", tmp.path().to_str().unwrap(), "--ext", "py"])
        .output()
        .unwrap();
    assert!(!fail.status.success());
    let stderr = String::from_utf8_lossy(&fail.stderr);
    assert!(stderr.contains("forbidden import ui_layer"), "{stderr}");
}
