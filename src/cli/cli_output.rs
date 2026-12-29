use std::fs;
use std::io;
use std::path::{Path, PathBuf};

fn read_optional_file(path: &Path) -> Result<String, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(err) => Err(format!("Failed to read {}: {err}", path.display())),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BatchMode {
    Pb1,
    Pb2,
}

impl BatchMode {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Pb1 => "pb1",
            Self::Pb2 => "pb2",
        }
    }

    pub(crate) const fn allow_extended_ops(self) -> bool {
        matches!(self, Self::Pb2)
    }
}

pub(crate) fn extract_batch_target_paths(args: &tsugi::BatchArgs) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    let Some(src) = args.source.as_deref() else {
        return Ok(paths);
    };
    if src == "-" {
        return Ok(paths);
    }
    let content = fs::read_to_string(src).map_err(|err| format!("Failed to read {src}: {err}"))?;
    let workdir = args.workdir.clone().unwrap_or_else(|| PathBuf::from("."));
    for line in content.lines() {
        if let Some(rel) = line.strip_prefix("@ ") {
            let full = workdir.join(rel.trim());
            if !paths.contains(&full) {
                paths.push(full);
            }
        }
    }
    Ok(paths)
}

pub(crate) fn run_batch_diff_preview(
    mode: BatchMode,
    args: &tsugi::BatchArgs,
    run_fn: fn(BatchMode, &tsugi::BatchArgs) -> Result<String, String>,
) -> Result<String, String> {
    let targets = extract_batch_target_paths(args)?;
    let mut before = Vec::with_capacity(targets.len());
    for p in targets {
        let text = read_optional_file(&p)?;
        before.push((p, text));
    }
    if before.is_empty() {
        let mut dry_args = args.clone();
        dry_args.dry_run = true;
        let msg = run_fn(mode, &dry_args)?;
        return Ok(tsugi::features::preview_unified_diff(
            Path::new(mode.as_str()),
            "",
            &msg,
        ));
    }
    let msg = run_fn(mode, args)?;
    let mut diffs = Vec::new();
    for (p, old_text) in before {
        let new_text = read_optional_file(&p)?;
        if old_text != new_text {
            fs::write(&p, &old_text)
                .map_err(|err| format!("Failed to restore {}: {err}", p.display()))?;
            diffs.push(tsugi::features::preview_unified_diff(
                &p, &old_text, &new_text,
            ));
        }
    }
    if diffs.is_empty() {
        Ok(msg)
    } else {
        Ok(diffs.join("\n"))
    }
}

pub(crate) fn format_api_diff_output(args: &tsugi::ApiDiffArgs) -> Result<String, String> {
    let before_path = args.before_file.to_string_lossy().into_owned();
    let after_path = args.after_file.to_string_lossy().into_owned();
    let before = std::fs::read_to_string(&args.before_file)
        .map_err(|err| format!("Failed to read {before_path}: {err}"))?;
    let after = std::fs::read_to_string(&args.after_file)
        .map_err(|err| format!("Failed to read {after_path}: {err}"))?;
    let (removed, added) = tsugi::features::diff_public_api(&before, &after);
    let mut rows = Vec::new();
    for item in removed {
        rows.push((before_path.clone(), 0, format!("- {item}")));
    }
    for item in added {
        rows.push((after_path.clone(), 0, format!("+ {item}")));
    }
    if args.json {
        return Ok(tsugi::features::format_json_records("api-diff", &rows));
    }
    let lines: Vec<String> = rows.into_iter().map(|(_, _, msg)| msg).collect();
    Ok(lines.join("\n"))
}

pub(crate) fn format_prune_output(args: &tsugi::PruneArgs) -> Result<String, String> {
    let ext_list: Vec<&str> = match &args.ext {
        Some(raw) if !raw.trim().is_empty() => raw
            .split(',')
            .map(|s| s.trim().trim_start_matches('.'))
            .filter(|s| !s.is_empty())
            .collect(),
        _ => vec!["rs", "py", "ts", "tsx", "js", "jsx"],
    };
    let dir_str = args.dir.to_string_lossy().into_owned();
    let mut files = Vec::new();
    tsugi::repo_map::iter_target_files(&args.dir, None, &mut files);
    let mut loaded = Vec::new();
    for path in files {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if ext_list.contains(&ext) {
            if let Ok(text) = std::fs::read_to_string(&path) {
                loaded.push((path, text));
            }
        }
    }
    let safe = tsugi::arch_checks::can_safely_prune(&loaded, &args.symbol);
    let msg = if safe {
        format!("safe: {}", args.symbol)
    } else {
        format!("referenced: {}", args.symbol)
    };
    let out = if args.json {
        tsugi::features::format_json_records("prune", &[(dir_str, 0, msg)])
    } else {
        msg
    };
    if safe {
        Ok(out)
    } else {
        Err(out)
    }
}
