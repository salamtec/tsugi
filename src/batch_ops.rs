use crate::{BufferedEngine, PatchEngine, PatchOp};
use std::fs;
use std::path::{Path, PathBuf};

fn split_parent_and_rel(file_arg: &str) -> (PathBuf, String) {
    let p = Path::new(file_arg);
    if p.is_absolute() {
        let parent = p.parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(file_arg)
            .to_string();
        return (parent, name);
    }
    (PathBuf::from("."), file_arg.to_string())
}

pub fn run_replace_cli(rest: &[String]) -> Result<String, String> {
    let mut allow_multiple = false;
    let mut dry_run = false;
    let mut max_lines: usize = 299;
    let mut pos = Vec::new();
    let mut i = 0usize;
    while i < rest.len() {
        match rest[i].as_str() {
            "--allow-multiple" => {
                allow_multiple = true;
                i += 1;
            }
            "--dry-run" => {
                dry_run = true;
                i += 1;
            }
            "--max-lines" if i + 1 < rest.len() => {
                max_lines = rest[i + 1].parse().unwrap_or(299);
                i += 2;
            }
            "--no-check" | "--interactive" => i += 1,
            other => {
                pos.push(other.to_string());
                i += 1;
            }
        }
    }
    if pos.len() < 3 {
        return Err(
            "usage: patcher replace <file> <old> <new> [--allow-multiple] [--dry-run]".to_string(),
        );
    }
    let (workdir, rel) = split_parent_and_rel(&pos[0]);
    let full = workdir.join(&rel);
    let current =
        fs::read_to_string(&full).map_err(|e| format!("Failed to read {}: {e}", full.display()))?;
    let projected = current.replace(&pos[1], &pos[2]);
    if projected.lines().count() > max_lines {
        return Err(format!(
            "{} has {} lines (limit {max_lines})",
            full.display(),
            projected.lines().count()
        ));
    }
    let mut engine = BufferedEngine::new(workdir);
    engine.stage(PatchOp::ReplaceExact {
        path: rel.clone(),
        old: pos[1].clone(),
        new: pos[2].clone(),
        allow_multiple,
    })?;
    if dry_run {
        return Ok(format!("replace dry-run OK ({rel})"));
    }
    let applied = engine.commit()?;
    Ok(format!("replace applied ({applied} op)"))
}
