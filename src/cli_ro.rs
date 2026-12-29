use crate::cli_aux::run_grep;
use crate::run_batch_mode;
use std::fs;
use std::path::{Path, PathBuf};
use tsugi::{run_inspect_cli, run_map_cli, run_undo_cli};

pub(crate) fn collect_rs_sources(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
    tsugi::opcode_table::collect_sources_with_exts(dir, &["rs"], out);
}

pub(crate) fn run_api_diff_cli(rest: &[String]) -> Result<String, String> {
    if rest.len() != 2 {
        return Err("Usage: tsugi api-diff <before_file> <after_file>".to_string());
    }
    let before =
        fs::read_to_string(&rest[0]).map_err(|err| format!("Failed to read {}: {err}", rest[0]))?;
    let after =
        fs::read_to_string(&rest[1]).map_err(|err| format!("Failed to read {}: {err}", rest[1]))?;
    let (removed, added) = tsugi::features::diff_public_api(&before, &after);
    let mut lines = Vec::new();
    for item in removed {
        lines.push(format!("- {item}"));
    }
    for item in added {
        lines.push(format!("+ {item}"));
    }
    Ok(lines.join("\n"))
}

pub(crate) fn run_check_deps_cli(args: &[String]) -> Result<String, String> {
    tsugi::opcode_table::run_check_deps_flexible(args)
}

pub(crate) fn run_prune_cli(args: &[String]) -> Result<String, String> {
    let (exts, rest) = tsugi::opcode_table::split_ext_flag(args)?;
    if rest.len() != 2 {
        return Err("Usage: tsugi prune <dir> <symbol> [--ext rs,py]".to_string());
    }
    let ext_refs: Vec<&str> = exts.iter().map(String::as_str).collect();
    let mut files = Vec::new();
    tsugi::opcode_table::collect_sources_with_exts(Path::new(&rest[0]), &ext_refs, &mut files);
    if tsugi::features::can_safely_prune(&files, &rest[1]) {
        Ok(format!("safe to prune {}", rest[1]))
    } else {
        Err(format!("symbol {} is still referenced", rest[1]))
    }
}

pub(crate) fn run_grep_with_ast(args: &[String]) -> Result<String, String> {
    let mut mode: Option<tsugi::features::AstFilter> = None;
    let mut rest = Vec::with_capacity(args.len());
    let mut i = 0usize;
    while i < args.len() {
        if args[i] == "--ast" {
            let val = args
                .get(i + 1)
                .ok_or_else(|| "Missing value for --ast (expected code|sig|fn)".to_string())?;
            mode = Some(match val.as_str() {
                "code" => tsugi::features::AstFilter::CodeOnly,
                "sig" => tsugi::features::AstFilter::SignatureOnly,
                "fn" => tsugi::features::AstFilter::FnOnly,
                other => {
                    return Err(format!(
                        "Invalid --ast filter '{other}' (expected code|sig|fn)"
                    ))
                }
            });
            i += 2;
        } else {
            rest.push(args[i].clone());
            i += 1;
        }
    }
    let Some(filter) = mode else {
        return run_grep(args);
    };
    if rest.len() < 2 {
        return Err("Usage: tsugi grep --ast <code|sig|fn> <pattern> <path>".to_string());
    }
    let needle = &rest[0];
    let target = Path::new(&rest[1]);
    let mut files = Vec::new();
    if target.is_file() {
        let text = fs::read_to_string(target)
            .map_err(|err| format!("Failed to read {}: {err}", target.display()))?;
        files.push((target.to_path_buf(), text));
    } else {
        collect_rs_sources(target, &mut files);
    }
    let mut out = Vec::new();
    for (fp, text) in files {
        for (line_no, line) in tsugi::features::ast_grep_lines(&text, needle, filter) {
            out.push(format!("{}:{line_no}:{line}", fp.display()));
        }
    }
    Ok(out.join("\n"))
}

pub(crate) fn run_inspect_with_deps(args: &[String]) -> Result<String, String> {
    let wants_deps = args.iter().any(|a| a == "--deps");
    let clean: Vec<String> = args.iter().filter(|a| *a != "--deps").cloned().collect();
    let base = run_inspect_cli(&clean)?;
    if !wants_deps {
        return Ok(base);
    }
    let Some(spec) = clean.first() else {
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

pub(crate) fn run_map_with_ignore(args: &[String]) -> Result<String, String> {
    let no_ignore = args.iter().any(|a| a == "--no-ignore");
    let clean: Vec<String> = args
        .iter()
        .filter(|a| *a != "--no-ignore")
        .cloned()
        .collect();
    if !no_ignore {
        return run_map_cli(&clean);
    }
    let root = clean.first().map(String::as_str).unwrap_or(".");
    let entries = tsugi::repo_map::read_sorted_dir_paths_with_ignore(Path::new(root), "map", false);
    let lines: Vec<String> = entries
        .into_iter()
        .map(|p| p.display().to_string())
        .collect();
    Ok(lines.join("\n"))
}

pub(crate) fn run_undo_with_diff(args: &[String]) -> Result<String, String> {
    if !args.iter().any(|a| a == "--diff") {
        return run_undo_cli(args);
    }
    let clean: Vec<String> = args.iter().filter(|a| *a != "--diff").cloned().collect();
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
    run_undo_cli(&clean)
}

pub(crate) struct BatchCliFlags {
    pub(crate) wants_diff: bool,
    pub(crate) policy: tsugi::policy::WritePolicy,
    pub(crate) forwarded: Vec<String>,
}

pub(crate) fn parse_batch_cli_flags(args: &[String]) -> Result<BatchCliFlags, String> {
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

fn consume_batch_flag(
    args: &[String],
    i: usize,
    wants_diff: &mut bool,
    policy: &mut tsugi::policy::WritePolicy,
    forwarded: &mut Vec<String>,
) -> Result<usize, String> {
    match args[i].as_str() {
        "--diff" => {
            *wants_diff = true;
            Ok(i + 1)
        }
        "--max-lines" => {
            let val = args
                .get(i + 1)
                .ok_or_else(|| "Missing value for --max-lines <N>".to_string())?;
            policy.max_lines = val
                .parse()
                .map_err(|err| format!("Invalid --max-lines '{val}': {err}"))?;
            Ok(i + 2)
        }
        "--count-lines" => {
            let val = args
                .get(i + 1)
                .ok_or_else(|| "Missing value for --count-lines <all|nonblank|code>".to_string())?;
            policy.count_lines = tsugi::policy::LineCountMode::parse(val)?;
            Ok(i + 2)
        }
        "--limit-ext" => {
            let val = args
                .get(i + 1)
                .ok_or_else(|| "Missing value for --limit-ext <rs,py,ts>".to_string())?;
            policy.limit_exts = val
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            Ok(i + 2)
        }
        _ => {
            forwarded.push(args[i].clone());
            Ok(i + 1)
        }
    }
}

pub(crate) fn run_batch_with_diff(mode: &str, args: &[String]) -> Result<String, String> {
    let mut parsed = parse_batch_cli_flags(args)?;
    let _ = &parsed.policy;
    if !parsed.wants_diff {
        return run_batch_mode(mode, &parsed.forwarded);
    }
    if !parsed.forwarded.iter().any(|a| a == "--dry-run") {
        parsed.forwarded.push("--dry-run".to_string());
    }
    let msg = run_batch_mode(mode, &parsed.forwarded)?;
    let preview = tsugi::features::preview_unified_diff(Path::new(mode), "", &msg);
    Ok(preview)
}

pub(crate) fn run_calls_cli(rest: &[String]) -> Result<String, String> {
    let mut file: Option<&str> = None;
    let mut as_json = false;
    for arg in rest {
        if arg == "--json" {
            as_json = true;
        } else if file.is_none() {
            file = Some(arg.as_str());
        } else {
            return Err(format!("Unexpected argument for calls: {arg}"));
        }
    }
    let path = file.ok_or_else(|| "Usage: tsugi calls <file> [--json]".to_string())?;
    let text = fs::read_to_string(path).map_err(|err| format!("Failed to read {path}: {err}"))?;
    let edges = tsugi::features::call_edges_in_source(&text);
    if as_json {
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
