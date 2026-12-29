use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use tsugi::{check_edition_header, execute_steps, StepExecutor};

struct DummyExec;

impl StepExecutor for DummyExec {
    type Step = (String, String);
    fn rel_path<'a>(&self, step: &'a Self::Step) -> &'a str {
        &step.0
    }
    fn apply(&self, _path: &Path, _buf: &str, step: &Self::Step) -> Result<String, String> {
        Ok(step.1.clone())
    }
    fn finalize(&self, _steps: &[Self::Step], _buffers: &mut BTreeMap<PathBuf, String>) {}
}

#[test]
fn rejects_tsugi_pro_edition_header() {
    let err = check_edition_header("#!tsugi pro\n@ a.rs\n").unwrap_err();
    assert_eq!(err, "requires tsugi-pro edition");
    assert!(check_edition_header("@ a.rs\n").is_ok());
}

#[test]
fn enforces_per_function_complexity_and_line_limits() {
    let dir = std::env::temp_dir().join("tsugi_batch_exec_test_1");
    if let Err(err) = fs::remove_dir_all(&dir) {
        if err.kind() != std::io::ErrorKind::NotFound {
            eprintln!("cleanup error: {err}");
        }
    }
    fs::create_dir_all(&dir).unwrap();

    let multi_fn = "fn f1(x: i32) -> i32 { if x > 0 { if x > 1 { if x > 2 { return 3; } } } 0 }\n\
                    fn f2(x: i32) -> i32 { if x > 0 { if x > 1 { if x > 2 { return 3; } } } 0 }\n\
                    fn f3(x: i32) -> i32 { if x > 0 { if x > 1 { if x > 2 { return 3; } } } 0 }\n";
    let steps = vec![("ok.rs".to_string(), multi_fn.to_string())];
    assert_eq!(
        execute_steps(&dir, &DummyExec, &steps, true, 15).unwrap(),
        1
    );
    assert!(!dir.join("ok.rs").exists());
    assert_eq!(
        execute_steps(&dir, &DummyExec, &steps, false, 15).unwrap(),
        1
    );
    assert!(dir.join("ok.rs").exists());

    let deep = "fn too_complex(x: i32) -> i32 {\n\
        if x > 0 { if x > 1 { if x > 2 { if x > 3 { if x > 4 { if x > 5 { return 6; } } } } } }\n\
        0\n}\n";
    let err = execute_steps(
        &dir,
        &DummyExec,
        &[("bad.rs".to_string(), deep.to_string())],
        false,
        15,
    )
    .unwrap_err();
    assert!(err.contains("cognitive complexity"));
    if let Err(err) = fs::remove_dir_all(&dir) {
        if err.kind() != std::io::ErrorKind::NotFound {
            eprintln!("cleanup error: {err}");
        }
    }
}

#[test]
fn rejects_crlf_and_too_many_lines() {
    let dir = std::env::temp_dir().join("tsugi_batch_exec_test_2");
    if let Err(err) = fs::remove_dir_all(&dir) {
        if err.kind() != std::io::ErrorKind::NotFound {
            eprintln!("cleanup error: {err}");
        }
    }
    fs::create_dir_all(&dir).unwrap();

    let crlf_err = execute_steps(
        &dir,
        &DummyExec,
        &[("a.rs".to_string(), "fn a() {}\r\n".to_string())],
        false,
        15,
    )
    .unwrap_err();
    assert!(crlf_err.contains("CR rejected"));

    let long_rs = "fn a() {}\n".repeat(300);
    let len_err = execute_steps(
        &dir,
        &DummyExec,
        &[("big.rs".to_string(), long_rs)],
        false,
        15,
    )
    .unwrap_err();
    assert!(len_err.contains("299 lines"));
    if let Err(err) = fs::remove_dir_all(&dir) {
        if err.kind() != std::io::ErrorKind::NotFound {
            eprintln!("cleanup error: {err}");
        }
    }
}
