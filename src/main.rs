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

const HELP_TEXT: &str =
    "tsugi — deterministic, AST-aware multi-language code inspector and batch patching engine

USAGE:
  tsugi <COMMAND> [OPTIONS]

COMMANDS:
  inspect, map, grep, replace, undo, pb1, pb2, completions

OPTIONS:
  --workdir <DIR>, --dry-run, --max-complexity <N>, --help, --version

PB2:
  @ <path> | R << / R* << (=== / >>>) | W << (>>>) | - reads stdin
  tsugi pb2 - --workdir . --dry-run";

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
                let has = buf.lines().any(|ln| ln.trim() == line.trim());
                Ok(if has {
                    buf.to_string()
                } else {
                    format!("{line}\n{buf}")
                })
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

fn run() -> Result<String, String> {
    let args: Vec<String> = std::env::args().collect();
    let Some(mode) = args.get(1).map(String::as_str) else {
        return Ok(HELP_TEXT.to_string());
    };
    match mode {
        "-h" | "--help" | "help" => Ok(HELP_TEXT.to_string()),
        "-V" | "--version" => Ok(format!("tsugi {} (MIT)", env!("CARGO_PKG_VERSION"))),
        "grep" => run_grep(&args[2..]),
        "inspect" => run_inspect_cli(&args[2..]),
        "undo" => run_undo_cli(&args[2..]),
        "replace" => run_replace_cli(&args[2..]),
        "map" => run_map_cli(&args[2..]),
        "completions" => run_completions(&args[2..]),
        "mcp" => run_mcp_stdio(),
        "pb1" | "pb2" => run_batch_mode(mode, &args[2..]),
        other => Err(format!("unsupported subcommand '{other}'")),
    }
}

fn main() {
    run().map_or_else(
        |err| {
            eprintln!("{err}");
            std::process::exit(1);
        },
        |msg| {
            (!msg.is_empty()).then(|| println!("{msg}"));
        },
    );
}
