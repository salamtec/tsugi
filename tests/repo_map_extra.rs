use std::fs;
#[cfg(all(feature = "lang-go", feature = "lang-c", feature = "lang-cpp"))]
use std::path::Path;
use tsugi::repo_map::*;

use tsugi::{BufferedEngine, PatchEngine, PatchOp};

#[test]
fn maps_rust_python_and_typescript_symbols() {
    let dir = std::env::temp_dir().join(format!("patcher_map_test_{}", std::process::id()));
    if let Err(err) = fs::remove_dir_all(&dir) {
        if err.kind() != std::io::ErrorKind::NotFound {
            eprintln!("cleanup error: {err}");
        }
    }
    fs::create_dir_all(&dir).unwrap();
    let ts_file = dir.join("app.ts");
    let py_file = dir.join("util.py");
    fs::write(&ts_file, "export interface User {\n  id: number;\n}\nexport function greet(u: User): string {\n  return 'hi';\n}\n").unwrap();
    fs::write(&py_file, "def helper(x: int) -> int:\n    return x + 1\n").unwrap();

    let rendered = format_repo_map(&[ts_file.clone(), py_file.clone()]);
    assert!(rendered.contains("export interface User"));
    assert!(rendered.contains("export function greet(u: User): string"));
    assert!(rendered.contains("def helper(x: int) -> int:"));

    let mut eng = BufferedEngine::new(dir.clone());
    eng.stage(PatchOp::WriteFile {
        path: "bad.ts".to_string(),
        content: "function broken( { return 1;".to_string(),
    })
    .unwrap();
    assert!(eng.commit().is_err());
    if let Err(err) = fs::remove_dir_all(&dir) {
        if err.kind() != std::io::ErrorKind::NotFound {
            eprintln!("cleanup error: {err}");
        }
    }
}

#[cfg(all(feature = "lang-go", feature = "lang-c", feature = "lang-cpp"))]
#[test]
fn maps_go_c_cpp_symbols() {
    let go = "package p\nfunc Run() {}\n";
    assert!(list_extra_lang_symbols(Path::new("run.go"), go)
        .iter()
        .any(|(_, s)| s.contains("func Run()")));
    let c = "int calc(int x) { return x; }\n";
    assert!(list_extra_lang_symbols(Path::new("calc.c"), c)
        .iter()
        .any(|(_, s)| s.contains("int calc(int x)")));
    let cpp = "void App::start() {}\n";
    assert!(list_extra_lang_symbols(Path::new("app.cpp"), cpp)
        .iter()
        .any(|(_, s)| s.contains("void App::start()")));
}
