use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Returns the legacy snapshot directory path kept for backward compatibility.
pub fn legacy_history_dir() -> PathBuf {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home)
        .join(".cache")
        .join("patcher")
        .join("history")
}

/// Returns the default snapshot directory under the user's cache directory.
pub fn default_history_dir() -> PathBuf {
    for key in ["TSUGI_HISTORY_DIR", "PATCHER_HISTORY_DIR"] {
        if let Ok(custom) = std::env::var(key) {
            if !custom.trim().is_empty() {
                return PathBuf::from(custom);
            }
        }
    }
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home)
        .join(".cache")
        .join("tsugi")
        .join("history")
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hex_decode(text: &str) -> Result<Vec<u8>, String> {
    if text.len() % 2 != 0 {
        return Err("corrupt snapshot hex length".to_string());
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    let raw = text.as_bytes();
    let mut i = 0usize;
    while i < raw.len() {
        let pair =
            std::str::from_utf8(&raw[i..i + 2]).map_err(|_| "corrupt snapshot utf8".to_string())?;
        let byte =
            u8::from_str_radix(pair, 16).map_err(|_| "corrupt snapshot hex digit".to_string())?;
        out.push(byte);
        i += 2;
    }
    Ok(out)
}

/// Writes pre-commit backups of `staged` into `history_dir`.
///
/// # Errors
/// Returns an error if `history_dir` cannot be created or snapshot files cannot be written.
///
/// ```
/// use std::{collections::BTreeMap, fs};
/// let dir = std::env::temp_dir().join(format!("tsugi_hist_{}", std::process::id()));
/// assert!(tsugi::save_snapshot(&dir, &BTreeMap::new()).unwrap().exists());
/// let _ = fs::remove_dir_all(&dir);
/// ```
pub fn save_snapshot(
    history_dir: &Path,
    staged: &BTreeMap<PathBuf, String>,
) -> Result<PathBuf, String> {
    fs::create_dir_all(history_dir).map_err(|e| {
        format!(
            "Failed to create history dir {}: {e}",
            history_dir.display()
        )
    })?;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let snap_path = history_dir.join(format!("snap-{nanos}-{}.log", std::process::id()));
    let mut lines = Vec::new();
    for target in staged.keys() {
        let key = hex_encode(target.to_string_lossy().as_bytes());
        if target.exists() {
            let prev = fs::read(target)
                .map_err(|e| format!("Failed to snapshot {}: {e}", target.display()))?;
            lines.push(format!("F {key} {}", hex_encode(&prev)));
        } else {
            lines.push(format!("M {key}"));
        }
    }
    fs::write(&snap_path, format!("{}\n", lines.join("\n")))
        .map_err(|e| format!("Failed to write snapshot {}: {e}", snap_path.display()))?;
    Ok(snap_path)
}

fn latest_snapshot(history_dir: &Path) -> Result<PathBuf, String> {
    let rd = match fs::read_dir(history_dir) {
        Ok(rd) => rd,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err("No patcher history snapshots found".to_string());
        }
        Err(err) => {
            return Err(format!(
                "Failed to read history directory {}: {err}",
                history_dir.display()
            ));
        }
    };
    let mut snaps = Vec::new();
    for entry in rd {
        let item = entry.map_err(|err| {
            format!(
                "Failed to read history entry in {}: {err}",
                history_dir.display()
            )
        })?;
        let path = item.path();
        if path.extension().and_then(|e| e.to_str()) == Some("log") {
            snaps.push(path);
        }
    }
    snaps.sort();
    snaps
        .pop()
        .ok_or_else(|| "No patcher history snapshots found".to_string())
}

fn restore_entry(line: &str) -> Result<bool, String> {
    if line.trim().is_empty() {
        return Ok(false);
    }
    let parts: Vec<&str> = line.split_whitespace().collect();
    let path_bytes = hex_decode(parts.get(1).copied().unwrap_or(""))?;
    let target = PathBuf::from(String::from_utf8_lossy(&path_bytes).to_string());
    if parts[0] == "F" && parts.len() == 3 {
        let data = hex_decode(parts[2])?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create dir {}: {e}", parent.display()))?;
        }
        fs::write(&target, data)
            .map_err(|e| format!("Failed to restore {}: {e}", target.display()))?;
        return Ok(true);
    }
    if parts[0] == "M" {
        if target.exists() {
            fs::remove_file(&target)
                .map_err(|e| format!("Failed to remove {}: {e}", target.display()))?;
        }
        return Ok(true);
    }
    Ok(false)
}

/// Restores the most recent snapshot saved in `history_dir` and returns the restored file count.
///
/// # Errors
/// Returns an error if `history_dir` has no snapshots or restoring a recorded file fails.
pub fn restore_latest_snapshot(history_dir: &Path) -> Result<usize, String> {
    let snap = match latest_snapshot(history_dir) {
        Ok(p) => p,
        Err(err) if history_dir == default_history_dir() => {
            latest_snapshot(&legacy_history_dir()).map_err(|_| err)?
        }
        Err(err) => return Err(err),
    };
    let raw = fs::read_to_string(&snap)
        .map_err(|e| format!("Failed to read snapshot {}: {e}", snap.display()))?;
    let mut restored = 0usize;
    for line in raw.lines() {
        if restore_entry(line)? {
            restored += 1;
        }
    }
    fs::remove_file(&snap)
        .map_err(|e| format!("Failed to remove snapshot {}: {e}", snap.display()))?;
    Ok(restored)
}

pub fn run_undo_cli(rest: &[String]) -> Result<String, String> {
    let mut history_dir = default_history_dir();
    let mut i = 0usize;
    while i < rest.len() {
        if rest[i] == "--history-dir" && i + 1 < rest.len() {
            history_dir = PathBuf::from(&rest[i + 1]);
            i += 2;
        } else {
            i += 1;
        }
    }
    let count = restore_latest_snapshot(&history_dir)?;
    Ok(format!("undo restored {count} file(s)"))
}
