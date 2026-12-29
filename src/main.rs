mod cli_aux;
mod dsl;
mod mcp;

use cli_aux::{run_completions, run_grep};
use dsl::{parse_stream, BatchStep};
use mcp::run_mcp_stdio;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use tsugi::{
    check_edition_header, execute_steps, run_inspect_cli, run_map_cli, run_replace_cli,
    run_undo_cli, PatchOp, StepExecutor,
};

struct CoreExec;

impl StepExecutor for CoreExec {
    type Step = BatchStep;
    fn rel_path<'a>(&self, step: &'a Self::Step) -> &'a str {
        match step {
            BatchStep::Op(
                PatchOp::ReplaceExact { path, .. }
                | PatchOp::WriteFile { path, .. }
                | PatchOp::EnsureImport { path, .. },
            ) => path,
        }
    }
    fn apply(&self, _path: &Path, buf: &str, step: &Self::Step) -> Result<String, String> {
        match step {
            BatchStep::Op(PatchOp::ReplaceExact {
                path,
                old,
                new,
                allow_multiple,
            }) => {
                let hits = buf.matches(old).count();
                (hits > 0)
                    .then_some(())
                    .ok_or_else(|| format!("Exact snippet not found in {path}"))?;
                (hits == 1 || *allow_multiple)
                    .then_some(())
                    .ok_or_else(|| format!("Ambiguous snippet in {path}: matched {hits} times"))?;
                Ok(buf.replace(old, new))
            }
            BatchStep::Op(PatchOp::WriteFile { content, .. }) => Ok(content.clone()),
            BatchStep::Op(PatchOp::EnsureImport { line, .. }) => {
                Ok(tsugi::prepend_line_if_missing(buf, line))
            }
        }
    }
    fn finalize(&self, _steps: &[Self::Step], _buffers: &mut BTreeMap<PathBuf, String>) {}
}

fn run_batch_mode(mode: &str, rest: &[String]) -> Result<String, String> {
    let (mut workdir, mut source, mut dry_run, mut i) = (PathBuf::from("."), None, false, 0usize);
    while i < rest.len() {
        let cur = rest[i].as_str();
        let has_next = i + 1 < rest.len();
        (cur == "--workdir" && has_next)
            .then(|| {
                workdir = PathBuf::from(&rest[i + 1]);
                i += 2;
            })
            .or_else(|| {
                (cur == "--dry-run").then(|| {
                    dry_run = true;
                    i += 1;
                })
            })
            .unwrap_or_else(|| {
                source = Some(rest[i].clone());
                i += 1;
            });
    }
    let payload = match source.as_deref() {
        None | Some("-") => {
            let mut buf = String::new();
            io::stdin()
                .read_to_string(&mut buf)
                .map_err(|e| e.to_string())?;
            buf
        }
        Some(path) => {
            fs::read_to_string(path).map_err(|e| format!("Failed to read {path}: {e}"))?
        }
    };
    check_edition_header(&payload)?;
    (!payload.contains('\r'))
        .then_some(())
        .ok_or_else(|| "CR rejected in patch payload".to_string())?;
    let steps = if mode == "pb1" {
        parse_stream(&payload, false)
    } else {
        parse_stream(&payload, true)
    }?;
    let count = execute_steps(&workdir, &CoreExec, &steps, dry_run, 15)?;
    Ok(format!("{mode} applied ({count} ops)"))
}

use clap::{CommandFactory, Parser, Subcommand};
use clap_complete::{generate, Shell};

#[derive(Parser)]
#[command(
    name = "tsugi",
    version,
    about = "Structural editing, inspection, and batch patch CLI"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Search AST/text patterns across files
    /// Print intra-file caller -> callee edges
    /// Compare pub declarations between two files
    ApiDiff {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Check forbidden module import edges
    CheckDeps {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Check whether a symbol has zero non-test references
    Prune {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    Calls {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    Grep {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Roll back the latest recorded edit snapshot
    Undo {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Inspect symbols and structure in a file
    Inspect {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Replace code structurally across files
    Replace {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Print a structural map of files or directories
    Map {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Generate shell completion scripts
    Completions {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Run the MCP stdio server
    Mcp,
    /// Execute a PB1 batch patch stream
    Pb1 {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Execute a PB2 batch patch stream
    Pb2 {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Print version information
    Version,
}

fn collect_rs_sources(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
    for entry in tsugi::repo_map::read_sorted_dir_paths_with_ignore(dir, "scan", true) {
        let name = entry.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if matches!(name, ".git" | "target" | ".venv" | "node_modules") {
            continue;
        }
        if entry.is_dir() {
            collect_rs_sources(&entry, out);
        } else if entry.extension().and_then(|e| e.to_str()) == Some("rs") {
            match fs::read_to_string(&entry) {
                Ok(text) => out.push((entry, text)),
                Err(err) if err.kind() == std::io::ErrorKind::InvalidData => {}
                Err(err) => eprintln!("scan read error for {}: {err}", entry.display()),
            }
        }
    }
}

fn run_api_diff_cli(rest: &[String]) -> Result<String, String> {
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

fn run_check_deps_cli(rest: &[String]) -> Result<String, String> {
    if rest.len() != 3 {
        return Err("Usage: tsugi check-deps <dir> <from_prefix> <forbidden_token>".to_string());
    }
    let mut files = Vec::new();
    collect_rs_sources(Path::new(&rest[0]), &mut files);
    let rule = tsugi::features::ForbiddenEdge {
        from_prefix: rest[1].clone(),
        to_token: rest[2].clone(),
    };
    let violations = tsugi::features::check_arch_deps(&files, &[rule]);
    if violations.is_empty() {
        return Ok("ok".to_string());
    }
    let msg: Vec<String> = violations
        .into_iter()
        .map(|v| {
            format!(
                "{}:{}: forbidden import {}",
                v.file.display(),
                v.line,
                v.token
            )
        })
        .collect();
    Err(msg.join("\n"))
}

fn run_prune_cli(rest: &[String]) -> Result<String, String> {
    if rest.len() != 2 {
        return Err("Usage: tsugi prune <dir> <symbol>".to_string());
    }
    let mut files = Vec::new();
    collect_rs_sources(Path::new(&rest[0]), &mut files);
    if tsugi::features::can_safely_prune(&files, &rest[1]) {
        Ok(format!("safe to prune {}", rest[1]))
    } else {
        Err(format!("symbol {} is still referenced", rest[1]))
    }
}

fn run_grep_with_ast(args: &[String]) -> Result<String, String> {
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

fn run_inspect_with_deps(args: &[String]) -> Result<String, String> {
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

fn run_map_with_ignore(args: &[String]) -> Result<String, String> {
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

fn run_undo_with_diff(args: &[String]) -> Result<String, String> {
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

fn run_batch_with_diff(mode: &str, args: &[String]) -> Result<String, String> {
    if !args.iter().any(|a| a == "--diff") {
        return run_batch_mode(mode, args);
    }
    let mut forwarded: Vec<String> = args.iter().filter(|a| *a != "--diff").cloned().collect();
    if !forwarded.iter().any(|a| a == "--dry-run") {
        forwarded.push("--dry-run".to_string());
    }
    let msg = run_batch_mode(mode, &forwarded)?;
    let preview = tsugi::features::preview_unified_diff(Path::new(mode), "", &msg);
    Ok(preview)
}

fn run_calls_cli(rest: &[String]) -> Result<String, String> {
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

fn main() {
    let cli = Cli::parse();
    let res = match cli.command {
        Commands::ApiDiff { args } => run_api_diff_cli(&args),
        Commands::CheckDeps { args } => run_check_deps_cli(&args),
        Commands::Prune { args } => run_prune_cli(&args),
        Commands::Calls { args } => run_calls_cli(&args),
        Commands::Grep { args } => run_grep_with_ast(&args),
        Commands::Undo { args } => run_undo_with_diff(&args),
        Commands::Inspect { args } => run_inspect_with_deps(&args),
        Commands::Replace { args } => run_replace_cli(&args),
        Commands::Map { args } => run_map_with_ignore(&args),
        Commands::Completions { args } => match args.first().map(String::as_str) {
            Some("bash") => {
                generate(Shell::Bash, &mut Cli::command(), "tsugi", &mut io::stdout());
                Ok(String::new())
            }
            Some("zsh") => {
                generate(Shell::Zsh, &mut Cli::command(), "tsugi", &mut io::stdout());
                Ok(String::new())
            }
            Some("fish") => {
                generate(Shell::Fish, &mut Cli::command(), "tsugi", &mut io::stdout());
                Ok(String::new())
            }
            Some("powershell") => {
                generate(
                    Shell::PowerShell,
                    &mut Cli::command(),
                    "tsugi",
                    &mut io::stdout(),
                );
                Ok(String::new())
            }
            _ => run_completions(&args),
        },
        Commands::Mcp => run_mcp_stdio(),
        Commands::Pb1 { args } => run_batch_with_diff("pb1", &args),
        Commands::Pb2 { args } => run_batch_with_diff("pb2", &args),
        Commands::Version => Ok(env!("CARGO_PKG_VERSION").to_string()),
    };
    match res {
        Ok(msg) => {
            if !msg.is_empty() {
                println!("{msg}");
            }
        }
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    }
}
