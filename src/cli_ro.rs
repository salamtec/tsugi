use crate::cli_aux::run_grep;
use crate::run_batch_mode;
use std::fs;
use std::path::{Path, PathBuf};
use tsugi::{run_inspect_cli, run_map_cli, run_undo_cli, InspectArgs, UndoArgs};

pub(crate) fn collect_rs_sources(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
    tsugi::opcode_table::collect_sources_with_exts(dir, &["rs"], out);
}

fn load_ast_targets(paths: &[std::path::PathBuf]) -> Vec<(std::path::PathBuf, String)> {
    let mut files = Vec::new();
    if paths.is_empty() {
        collect_rs_sources(std::path::Path::new("."), &mut files);
        return files;
    }
    for target in paths {
        if target.is_file() {
            if let Ok(text) = std::fs::read_to_string(target) {
                files.push((target.clone(), text));
            }
        } else {
            collect_rs_sources(target, &mut files);
        }
    }
    files
}

pub(crate) fn run_grep_with_ast(args: &tsugi::GrepArgs) -> Result<String, String> {
    let Some(ast_mode) = args.ast else {
        return run_grep(args);
    };
    let filter = match ast_mode.as_str() {
        "code" => tsugi::features::AstFilter::CodeOnly,
        "sig" => tsugi::features::AstFilter::SignatureOnly,
        "fn" => tsugi::features::AstFilter::FnOnly,
        other => return Err(format!("Unknown --ast mode: {other}")),
    };
    let files = load_ast_targets(&args.paths);
    let mut out = Vec::new();
    for (fp, text) in files {
        for (line_no, line) in tsugi::features::ast_grep_lines(&text, &args.pattern, filter) {
            out.push(format!("{}:{line_no}:{line}", fp.display()));
        }
    }
    Ok(out.join("\n"))
}

pub(crate) fn run_inspect_with_deps(args: &InspectArgs) -> Result<String, String> {
    let wants_deps = args.deps;
    let base = run_inspect_cli(args)?;
    if !wants_deps {
        return Ok(base);
    }
    let Some(spec) = args.items.first() else {
        return Ok(base);
    };
    let file_part = spec.split(':').next().unwrap_or(spec.as_str());
    let file_src = fs::read_to_string(file_part)
        .map_err(|err| format!("Failed to read {file_part}: {err}"))?;
    let deps = tsugi::features::inspect_dependency_slice(&file_src, &base);
    if deps.is_empty() {
        return Ok(base);
    }
    Ok(format!("{base}\n--- deps ---\n{}", deps.join("\n")))
}

pub(crate) fn run_map_with_ignore(args: &tsugi::MapArgs) -> Result<String, String> {
    let mut clean = vec![args.target.to_string_lossy().into_owned()];
    if let Some(ext) = &args.ext {
        clean.push("--ext".to_string());
        clean.push(ext.clone());
    }
    if args.json {
        clean.push("--json".to_string());
    }
    if !args.no_ignore {
        return run_map_cli(&clean);
    }
    let entries = tsugi::repo_map::read_sorted_dir_paths_with_ignore(&args.target, "map", false);
    let lines: Vec<String> = entries
        .into_iter()
        .map(|p| p.display().to_string())
        .collect();
    Ok(lines.join(
        "
",
    ))
}

pub(crate) fn run_undo_with_diff<T: AsRef<str>>(args: &[T]) -> Result<String, String> {
    if !args.iter().any(|a| a.as_ref() == "--diff") {
        return run_undo_cli(&UndoArgs::default());
    }
    let clean: Vec<String> = args
        .iter()
        .map(AsRef::as_ref)
        .filter(|a| *a != "--diff")
        .map(str::to_string)
        .collect();
    if clean.len() == 2 {
        let snap = fs::read_to_string(&clean[0])
            .map_err(|err| format!("Failed to read snapshot {}: {err}", clean[0]))?;
        let cur = fs::read_to_string(&clean[1])
            .map_err(|err| format!("Failed to read current {}: {err}", clean[1]))?;
        return Ok(tsugi::features::preview_undo_diff(
            Path::new(&clean[1]),
            &snap,
            &cur,
        ));
    }
    run_undo_cli(&UndoArgs::default())
}

pub(crate) fn run_batch_with_diff(mode: &str, args: &tsugi::BatchArgs) -> Result<String, String> {
    let _ = args.validate_max_complexity()?;
    let mut forwarded = Vec::new();
    if let Some(src) = &args.source {
        forwarded.push(src.clone());
    }
    if let Some(dir) = &args.workdir {
        forwarded.push("--workdir".to_string());
        forwarded.push(dir.to_string_lossy().into_owned());
    }
    if args.dry_run {
        forwarded.push("--dry-run".to_string());
    }
    if !args.diff {
        return run_batch_mode(mode, &forwarded);
    }
    crate::cli_output::run_batch_diff_preview(mode, &forwarded, run_batch_mode)
}

pub(crate) fn run_calls_cli(args: &tsugi::CallsArgs) -> Result<String, String> {
    let path = args.file.to_string_lossy();
    let text = std::fs::read_to_string(&args.file)
        .map_err(|err| format!("Failed to read {path}: {err}"))?;
    let edges = tsugi::features::call_edges_in_source(&text);
    if args.json {
        let rows: Vec<(String, usize, String)> = edges
            .into_iter()
            .map(|(caller, callee)| (path.to_string(), 0, format!("{caller} -> {callee}")))
            .collect();
        return Ok(tsugi::features::format_json_records("calls", &rows));
    }
    let lines: Vec<String> = edges
        .into_iter()
        .map(|(caller, callee)| format!("{caller} -> {callee}"))
        .collect();
    Ok(lines.join("\n"))
}
