use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use tsugi::batch_exec::{execute_steps, StepExecutor};

struct DummyStep {
    rel: &'static str,
    fail: bool,
}

struct DummyExec;

impl StepExecutor for DummyExec {
    type Step = DummyStep;

    fn rel_path<'a>(&self, step: &'a Self::Step) -> &'a str {
        step.rel
    }

    fn apply(&self, _full: &Path, current: &str, step: &Self::Step) -> Result<String, String> {
        if step.fail {
            Err("simulated step failure".to_string())
        } else {
            Ok(format!("{current}\n// patched"))
        }
    }

    fn finalize(&self, _steps: &[Self::Step], _buffers: &mut BTreeMap<PathBuf, String>) {}
}

fn make_temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("tsugi_{tag}_{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn failed_second_step_leaves_disk_untouched() {
    let dir = make_temp_dir("rollback");
    let first = dir.join("first.rs");
    let orig = "pub fn keep() -> usize { 1 }\r\n";
    fs::write(&first, orig).unwrap();

    let steps = [
        DummyStep {
            rel: "first.rs",
            fail: false,
        },
        DummyStep {
            rel: "second.rs",
            fail: true,
        },
    ];
    let res = execute_steps(&dir, &DummyExec, &steps, false, 15);
    assert!(res.is_err());
    assert_eq!(fs::read_to_string(&first).unwrap(), orig);
    assert!(!dir.join("second.rs").exists());

    if let Err(err) = fs::remove_dir_all(&dir) {
        if err.kind() != std::io::ErrorKind::NotFound {
            eprintln!("cleanup error: {err}");
        }
    }
}

#[test]
fn cli_map_inspect_and_grep_smoke_utf8_crlf() {
    let dir = make_temp_dir("cli_smoke");
    let sample = dir.join("sample.rs");
    fs::write(
        &sample,
        "// Привет 🚀\r\npub fn demo_item() -> usize {\r\n    7\r\n}\r\n",
    )
    .unwrap();

    let bin = env!("CARGO_BIN_EXE_tsugi");
    let map_out = Command::new(bin).arg("map").arg(&dir).output().unwrap();
    assert!(map_out.status.success());
    assert!(String::from_utf8_lossy(&map_out.stdout).contains("demo_item"));

    let target = format!("{}:demo_item", sample.display());
    let insp_out = Command::new(bin)
        .arg("inspect")
        .arg(&target)
        .output()
        .unwrap();
    assert!(insp_out.status.success());
    assert!(String::from_utf8_lossy(&insp_out.stdout).contains("demo_item"));

    let grep_out = Command::new(bin)
        .arg("grep")
        .arg("demo_item")
        .arg(&dir)
        .arg("--ext")
        .arg("rs")
        .output()
        .unwrap();
    assert!(grep_out.status.success());
    assert!(String::from_utf8_lossy(&grep_out.stdout).contains("demo_item"));

    if let Err(err) = fs::remove_dir_all(&dir) {
        if err.kind() != std::io::ErrorKind::NotFound {
            eprintln!("cleanup error: {err}");
        }
    }
}

#[test]
fn rejects_parent_traversal_outside_workdir() {
    let parent = make_temp_dir("escape_parent");
    let workdir = parent.join("repo");
    fs::create_dir_all(&workdir).unwrap();
    let outside = parent.join("outside.rs");

    let steps = [DummyStep {
        rel: "../outside.rs",
        fail: false,
    }];
    let res = execute_steps(&workdir, &DummyExec, &steps, false, 15);
    assert!(res.is_err());
    assert!(!outside.exists());

    if let Err(err) = fs::remove_dir_all(&parent) {
        if err.kind() != std::io::ErrorKind::NotFound {
            eprintln!("cleanup error: {err}");
        }
    }
}

#[test]
fn cli_completions_all_shells_succeed() {
    let bin = env!("CARGO_BIN_EXE_tsugi");
    for shell in ["bash", "zsh", "fish", "powershell"] {
        let out = Command::new(bin)
            .arg("completions")
            .arg(shell)
            .output()
            .unwrap();
        assert!(out.status.success(), "completions failed for {shell}");
        assert!(!out.stdout.is_empty(), "empty completions for {shell}");
    }
}

#[test]
fn cli_map_and_inspect_ts_and_js() {
    let dir = make_temp_dir("ts_js_smoke");
    let ts_file = dir.join("widget.ts");
    let js_file = dir.join("helper.js");
    fs::write(
        &ts_file,
        "export class Widget {\n  render(label: string): string {\n    return label;\n  }\n}\n",
    )
    .unwrap();
    fs::write(
        &js_file,
        "export function formatLabel(name) {\n  return name.trim();\n}\n",
    )
    .unwrap();

    let bin = env!("CARGO_BIN_EXE_tsugi");
    let map_out = Command::new(bin).arg("map").arg(&dir).output().unwrap();
    assert!(map_out.status.success());
    let map_txt = String::from_utf8_lossy(&map_out.stdout);
    assert!(map_txt.contains("Widget"));
    assert!(map_txt.contains("formatLabel"));

    let ts_target = format!("{}:Widget::render", ts_file.display());
    let ts_insp = Command::new(bin)
        .arg("inspect")
        .arg(&ts_target)
        .output()
        .unwrap();
    assert!(ts_insp.status.success());
    assert!(String::from_utf8_lossy(&ts_insp.stdout).contains("return label;"));

    let js_target = format!("{}:formatLabel", js_file.display());
    let js_insp = Command::new(bin)
        .arg("inspect")
        .arg(&js_target)
        .output()
        .unwrap();
    assert!(js_insp.status.success());
    assert!(String::from_utf8_lossy(&js_insp.stdout).contains("name.trim()"));

    if let Err(err) = fs::remove_dir_all(&dir) {
        if err.kind() != std::io::ErrorKind::NotFound {
            eprintln!("cleanup error: {err}");
        }
    }
}
