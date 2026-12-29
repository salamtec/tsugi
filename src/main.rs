#[path = "cli/cli_aux.rs"]
mod cli_aux;
#[path = "cli/cli_output.rs"]
mod cli_output;
#[path = "cli/cli_ro.rs"]
mod cli_ro;
#[path = "batch/dsl.rs"]
mod dsl;
#[path = "cli/mcp.rs"]
mod mcp;

use dsl::{parse_stream, BatchStep};
use mcp::run_mcp_stdio;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use tsugi::{check_edition_header, execute_steps, run_replace, PatchOp, StepExecutor};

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

fn run_batch_mode(
    mode: crate::cli_output::BatchMode,
    args: &tsugi::BatchArgs,
) -> Result<String, String> {
    let workdir = args.workdir.clone().unwrap_or_else(|| PathBuf::from("."));
    let payload = match args.source.as_deref() {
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
    let steps = parse_stream(&payload, mode.allow_extended_ops())?;
    let count = execute_steps(&workdir, &CoreExec, &steps, args.dry_run, 15)?;
    Ok(format!("{} applied ({count} ops)", mode.as_str()))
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
    /// Compare pub declarations between two files
    #[command(next_help_heading = "Diagnostics & Inspection")]
    ApiDiff(tsugi::ApiDiffArgs),
    /// Check forbidden module import edges
    CheckDeps(tsugi::CheckDepsArgs),
    /// Check whether a symbol has zero non-test references
    Prune(tsugi::PruneArgs),
    /// Print intra-file caller -> callee edges
    Calls(tsugi::CallsArgs),
    /// Search AST/text patterns across files
    Grep(tsugi::GrepArgs),
    /// Roll back the latest recorded edit snapshot
    #[command(next_help_heading = "Batch Patching")]
    Undo {
        #[command(flatten)]
        spec: tsugi::SpecArgs,
    },
    /// Inspect symbols and structure in a file
    Inspect {
        #[command(flatten)]
        spec: tsugi::SpecArgs,
    },
    /// Replace code structurally across files
    #[command(next_help_heading = "Editing")]
    Replace(tsugi::ReplaceArgs),
    /// Print a structural map of files or directories
    Map(tsugi::MapArgs),
    /// Generate shell completion scripts
    #[command(next_help_heading = "Utility")]
    Completions { shell: Shell },
    /// Run the MCP stdio server
    Mcp,
    /// Execute a PB1 batch patch stream
    Pb1(tsugi::BatchArgs),
    /// Execute a PB2 batch patch stream
    Pb2(tsugi::BatchArgs),
    /// Print version information
    Version,
}

use cli_ro::{
    run_batch_with_diff, run_calls_cli, run_grep_with_ast, run_inspect_with_deps,
    run_map_with_ignore, run_undo_with_diff,
};

fn main() {
    let cli = Cli::parse();
    let res = match cli.command {
        Commands::ApiDiff(args) => crate::cli_output::format_api_diff_output(&args),
        Commands::CheckDeps(args) => tsugi::opcode_table::run_check_deps(&args),
        Commands::Prune(args) => crate::cli_output::format_prune_output(&args),
        Commands::Calls(args) => run_calls_cli(&args),
        Commands::Grep(args) => run_grep_with_ast(&args),
        Commands::Undo { spec } => run_undo_with_diff(&spec.items),
        Commands::Inspect { spec } => run_inspect_with_deps(&tsugi::InspectArgs {
            items: spec.items.clone(),
            ..Default::default()
        }),
        Commands::Replace(args) => run_replace(&args),
        Commands::Map(args) => run_map_with_ignore(&args),
        Commands::Completions { shell } => {
            generate(shell, &mut Cli::command(), "tsugi", &mut io::stdout());
            Ok(String::new())
        }
        Commands::Mcp => run_mcp_stdio(),
        Commands::Pb1(args) => run_batch_with_diff(crate::cli_output::BatchMode::Pb1, &args),
        Commands::Pb2(args) => run_batch_with_diff(crate::cli_output::BatchMode::Pb2, &args),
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
