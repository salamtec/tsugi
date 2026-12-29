use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tsugi::history::{restore_latest_snapshot, save_snapshot};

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
fn snapshot_and_restore_latest_roundtrip_bytes() {
    let root = make_temp_dir("undo_roundtrip");
    let hist = root.join("history");
    let target = root.join("lib.rs");

    let before = "pub fn value() -> usize {\r\n    1\r\n}\r\n";
    let after = "pub fn value() -> usize {\r\n    2\r\n}\r\n";
    fs::write(&target, before).unwrap();

    let mut staged = BTreeMap::new();
    staged.insert(target.clone(), after.to_string());
    save_snapshot(&hist, &staged).unwrap();

    fs::write(&target, after).unwrap();
    assert_eq!(fs::read_to_string(&target).unwrap(), after);

    let restored = restore_latest_snapshot(&hist).unwrap();
    assert_eq!(restored, 1);
    assert_eq!(fs::read_to_string(&target).unwrap(), before);

    if let Err(err) = fs::remove_dir_all(&root) {
        if err.kind() != std::io::ErrorKind::NotFound {
            eprintln!("cleanup error: {err}");
        }
    }
}
