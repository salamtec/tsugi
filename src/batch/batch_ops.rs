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

pub fn run_replace(args: &crate::ReplaceArgs) -> Result<String, String> {
    let max_lines = args.max_lines.map_or(299, std::num::NonZeroUsize::get);
    let file_str = args.file.to_string_lossy();
    let (workdir, rel) = split_parent_and_rel(&file_str);
    let full = workdir.join(&rel);
    let current =
        fs::read_to_string(&full).map_err(|e| format!("Failed to read {}: {e}", full.display()))?;
    let projected = current.replace(&args.old, &args.new);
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
        old: args.old.clone(),
        new: args.new.clone(),
        allow_multiple: args.allow_multiple,
    })?;
    if args.dry_run {
        return Ok(format!("replace dry-run OK ({rel})"));
    }
    let applied = engine.commit()?;
    Ok(format!("replace applied ({applied} op)"))
}

/// Prints a structural symbol map using typed CLI arguments.
pub fn run_map(args: &crate::MapArgs) -> Result<String, String> {
    let mut tokens = vec![args.target.to_string_lossy().into_owned()];
    if let Some(ext) = &args.ext {
        tokens.push("--ext".to_string());
        tokens.push(ext.clone());
    }
    if args.json {
        tokens.push("--json".to_string());
    }
    crate::repo_map::run_map_cli(&tokens)
}
