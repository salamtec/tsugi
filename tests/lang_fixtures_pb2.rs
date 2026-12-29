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
    fs::write(
        dir.join("svc.go"),
        "package svc\nfunc Add(a int, b int) int { return a + b }\n",
    )
    .unwrap();
    fs::write(dir.join("math.h"), "int mul_pair(int a, int b);\n").unwrap();
    fs::write(
        dir.join("math.c"),
        "#include \"math.h\"\nint mul_pair(int a, int b) { return a * b; }\n",
    )
    .unwrap();
    fs::write(
        dir.join("vec.hpp"),
        "struct Vec2 { int x; int y; int sum() const; };\n",
    )
    .unwrap();

    let bin = env!("CARGO_BIN_EXE_tsugi");
    let map_out = Command::new(bin).arg("map").arg(&dir).output().unwrap();
    assert!(
        map_out.status.success(),
        "{}",
        String::from_utf8_lossy(&map_out.stderr)
    );
    #[cfg(all(feature = "lang-go", feature = "lang-c", feature = "lang-cpp"))]
    {
        let stdout = String::from_utf8_lossy(&map_out.stdout);
        assert!(stdout.contains("Add"), "missing Go symbol in:\n{stdout}");
        assert!(
            stdout.contains("mul_pair"),
            "missing C symbol in:\n{stdout}"
        );
        assert!(stdout.contains("Vec2"), "missing C++ symbol in:\n{stdout}");
    }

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
            eprintln!("cleanup error: {err}");
        }
    }
}
