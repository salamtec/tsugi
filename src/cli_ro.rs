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

pub(crate) struct BatchCliFlags {
    pub(crate) wants_diff: bool,
    pub(crate) policy: tsugi::policy::WritePolicy,
    pub(crate) forwarded: Vec<String>,
}

pub(crate) fn parse_batch_cli_flags<T: AsRef<str>>(args: &[T]) -> Result<BatchCliFlags, String> {
    let mut wants_diff = false;
    let mut policy = tsugi::policy::WritePolicy::load(Path::new("."));
    let mut forwarded = Vec::with_capacity(args.len());
    let mut i = 0usize;
    while i < args.len() {
        i = consume_batch_flag(args, i, &mut wants_diff, &mut policy, &mut forwarded)?;
    }
    Ok(BatchCliFlags {
        wants_diff,
        policy,
        forwarded,
    })
}

fn consume_batch_flag<T: AsRef<str>>(
    args: &[T],
    i: usize,
    wants_diff: &mut bool,
    policy: &mut tsugi::policy::WritePolicy,
    forwarded: &mut Vec<String>,
) -> Result<usize, String> {
    match args[i].as_ref() {
        "--diff" => {
            *wants_diff = true;
            Ok(i + 1)
        }
        "--max-lines" => {
            let val = args
                .get(i + 1)
                .ok_or_else(|| "Missing value for --max-lines <N>".to_string())?;
            let val_s = val.as_ref();
            policy.max_lines = val_s
                .parse()
                .map_err(|err| format!("Invalid --max-lines '{val_s}': {err}"))?;
            Ok(i + 2)
        }
        "--count-lines" => {
            let val = args
                .get(i + 1)
                .ok_or_else(|| "Missing value for --count-lines <all|nonblank|code>".to_string())?
                .as_ref();
            policy.count_lines = tsugi::policy::LineCountMode::parse(val)?;
            Ok(i + 2)
        }
        "--limit-ext" => {
            let val = args
                .get(i + 1)
                .ok_or_else(|| "Missing value for --limit-ext <rs,py,ts>".to_string())?;
            policy.limit_exts = val
                .as_ref()
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            Ok(i + 2)
        }
        _ => {
            forwarded.push(args[i].as_ref().to_string());
            Ok(i + 1)
        }
    }
}

pub(crate) fn run_batch_with_diff<T: AsRef<str>>(mode: &str, args: &[T]) -> Result<String, String> {
    let parsed = parse_batch_cli_flags(args)?;
    if parsed.policy.max_lines == 0 {
        return Err("--max-lines must be > 0".to_string());
    }
    if !parsed.wants_diff {
        return run_batch_mode(mode, &parsed.forwarded);
    }
    crate::cli_output::run_batch_diff_preview(mode, &parsed.forwarded, run_batch_mode)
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
