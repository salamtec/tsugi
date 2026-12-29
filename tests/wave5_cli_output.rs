use std::fs;
use std::process::Command;

#[test]
fn wave5_batch_diff_restores_file_and_json_outputs_work() {
    let bin = env!("CARGO_BIN_EXE_tsugi");
    let tmp = std::env::temp_dir().join(format!("tsugi_wave5_{}", std::process::id()));
    if tmp.exists() {
        fs::remove_dir_all(&tmp).unwrap();
    }
    fs::create_dir_all(&tmp).unwrap();

    let target = tmp.join("sample.rs");
    let orig = "pub fn alpha() -> i32 { 1 }\n";
    fs::write(&target, orig).unwrap();

    let batch = tmp.join("edit.pb2");
    fs::write(
        &batch,
        "@ sample.rs\nR <<\npub fn alpha() -> i32 { 1 }\n===\npub fn alpha() -> i32 { 2 }\n>>>\n",
    )
    .unwrap();

    let diff_out = Command::new(bin)
        .args([
            "pb2",
            batch.to_str().unwrap(),
            "--workdir",
            tmp.to_str().unwrap(),
            "--diff",
        ])
        .output()
        .unwrap();
    assert!(diff_out.status.success(), "{diff_out:?}");
    let diff_stdout = String::from_utf8_lossy(&diff_out.stdout);
    assert!(
        diff_stdout.contains("-pub fn alpha() -> i32 { 1 }"),
        "{diff_stdout}"
    );
    assert!(
        diff_stdout.contains("+pub fn alpha() -> i32 {"),
        "{diff_stdout}"
    );
    assert!(diff_stdout.contains("+    2"), "{diff_stdout}");
    assert_eq!(fs::read_to_string(&target).unwrap(), orig);

    let after = tmp.join("after.rs");
    fs::write(&after, "pub fn beta() -> i32 { 2 }\n").unwrap();
    let api_out = Command::new(bin)
        .args([
            "api-diff",
            target.to_str().unwrap(),
            after.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(api_out.status.success(), "{api_out:?}");
    let api_stdout = String::from_utf8_lossy(&api_out.stdout);
    assert!(api_stdout.contains("tsugi.v1"), "{api_stdout}");
    assert!(api_stdout.contains("api-diff"), "{api_stdout}");

    let prune_out = Command::new(bin)
        .args(["prune", tmp.to_str().unwrap(), "unused_sym", "--json"])
        .output()
        .unwrap();
    assert!(prune_out.status.success(), "{prune_out:?}");
    let prune_stdout = String::from_utf8_lossy(&prune_out.stdout);
    assert!(prune_stdout.contains("tsugi.v1"), "{prune_stdout}");
    assert!(prune_stdout.contains("safe: unused_sym"), "{prune_stdout}");

    if tmp.exists() {
        fs::remove_dir_all(&tmp).unwrap();
    }
}
