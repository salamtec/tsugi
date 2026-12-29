use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn go_c_cpp_map_and_rust_ast_validation() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("tsugi_lang_fx_{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    let go_src = "package svc\nfunc Add(a int, b int) int { return a + b }\n";
    let h_src = "int mul_pair(int a, int b);\n";
    let c_src = "#include \"math.h\"\nint mul_pair(int a, int b) { return a * b; }\n";
    let cpp_src = "int Vec2::sum() const { return 0; }\n";
    fs::write(dir.join("svc.go"), go_src).unwrap();
    fs::write(dir.join("math.h"), h_src).unwrap();
    fs::write(dir.join("math.c"), c_src).unwrap();
    fs::write(dir.join("vec.hpp"), cpp_src).unwrap();

    #[cfg(all(feature = "lang-go", feature = "lang-c", feature = "lang-cpp"))]
    {
        use std::path::Path;
        use tsugi::repo_map::list_extra_lang_symbols;

        assert!(list_extra_lang_symbols(Path::new("svc.go"), go_src)
            .iter()
            .any(|(_, s)| s.contains("Add")));
        assert!(list_extra_lang_symbols(Path::new("math.c"), c_src)
            .iter()
            .any(|(_, s)| s.contains("mul_pair")));
        assert!(list_extra_lang_symbols(Path::new("vec.hpp"), cpp_src)
            .iter()
            .any(|(_, s)| s.contains("Vec2")));
    }

    let bin = env!("CARGO_BIN_EXE_tsugi");
    let dsl = "@ sample.rs\nW <<\npub fn pick(a: Option<i32>, b: Option<i32>) -> Option<i32> {\n    a.or(b).or_else(|| Some(0))\n}\n>>>\n";
    let mut child = Command::new(bin)
        .current_dir(&dir)
        .args(["pb2", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(dsl.as_bytes())
        .unwrap();
    let pb_out = child.wait_with_output().unwrap();
    assert!(
        pb_out.status.success(),
        "{}",
        String::from_utf8_lossy(&pb_out.stderr)
    );

    if let Err(err) = fs::remove_dir_all(&dir) {
        if err.kind() != std::io::ErrorKind::NotFound {
            panic!("cleanup error: {err}");
        }
    }
}

#[test]
fn execute_steps_rejects_dir_target_without_deleting_it() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("tsugi_dir_guard_{nanos}"));
    let sub = dir.join("occupied");
    fs::create_dir_all(&sub).unwrap();

    let bin = env!("CARGO_BIN_EXE_tsugi");
    let dsl = "@ occupied\nW <<\nhello\n>>>\n";
    let mut child = Command::new(bin)
        .current_dir(&dir)
        .args(["pb2", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(dsl.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "expected failure for directory target"
    );
    assert!(
        stderr.contains("Failed to read"),
        "unexpected stderr: {stderr}"
    );
    assert!(
        sub.is_dir(),
        "directory target must not be deleted on rollback"
    );

    if let Err(err) = fs::remove_dir_all(&dir) {
        if err.kind() != std::io::ErrorKind::NotFound {
            panic!("cleanup error: {err}");
        }
    }
}
