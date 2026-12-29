use std::fs;
use std::path::{Path, PathBuf};

pub(crate) fn extract_batch_target_paths(args: &[String]) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let Some(first) = args.first() else {
        return paths;
    };
    if first == "-" {
        return paths;
    }
    let content = fs::read_to_string(first).unwrap_or_default();
    let workdir = args
        .windows(2)
        .find(|w| w[0] == "--workdir")
        .map(|w| PathBuf::from(&w[1]))
        .unwrap_or_else(|| PathBuf::from("."));
    for line in content.lines() {
        if let Some(rel) = line.strip_prefix("@ ") {
            let full = workdir.join(rel.trim());
            if !paths.contains(&full) {
                paths.push(full);
            }
        }
    }
    paths
}

pub(crate) fn run_batch_diff_preview(
    mode: &str,
    forwarded: &[String],
    run_fn: fn(&str, &[String]) -> Result<String, String>,
) -> Result<String, String> {
    let targets = extract_batch_target_paths(forwarded);
    let before: Vec<(PathBuf, String)> = targets
        .into_iter()
        .map(|p| {
            let text = fs::read_to_string(&p).unwrap_or_default();
            (p, text)
        })
        .collect();
    if before.is_empty() {
        let mut dry = forwarded.to_vec();
        if !dry.iter().any(|a| a == "--dry-run") {
            dry.push("--dry-run".to_string());
        }
        let msg = run_fn(mode, &dry)?;
        return Ok(tsugi::features::preview_unified_diff(
            Path::new(mode),
            "",
            &msg,
        ));
    }
    let msg = run_fn(mode, forwarded)?;
    let mut diffs = Vec::new();
    for (p, old_text) in before {
        let new_text = fs::read_to_string(&p).unwrap_or_default();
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

pub(crate) fn format_prune_output(args: &[String]) -> Result<String, String> {
    let as_json = args.iter().any(|a| a == "--json");
    let filtered: Vec<String> = args.iter().filter(|a| *a != "--json").cloned().collect();
    let (exts, rest) = tsugi::opcode_table::split_ext_flag(&filtered)?;
    if rest.len() != 2 {
        return Err("Usage: tsugi prune <dir> <symbol> [--ext rs,py] [--json]".to_string());
    }
    let ext_refs: Vec<&str> = exts.iter().map(String::as_str).collect();
    let mut files = Vec::new();
    tsugi::opcode_table::collect_sources_with_exts(Path::new(&rest[0]), &ext_refs, &mut files);
    let safe = tsugi::features::can_safely_prune(&files, &rest[1]);
    if as_json {
        let status = if safe { "safe" } else { "referenced" };
        let rows = vec![(rest[0].clone(), 0, format!("{status}: {}", rest[1]))];
        return Ok(tsugi::features::format_json_records("prune", &rows));
    }
    if safe {
        Ok(format!("safe to prune {}", rest[1]))
    } else {
        Err(format!("symbol {} is still referenced", rest[1]))
    }
}
