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

fn main() {
    let cli = Cli::parse();
    let res = match cli.command {
        Commands::Grep { args } => run_grep(&args),
        Commands::Undo { args } => run_undo_cli(&args),
        Commands::Inspect { args } => run_inspect_cli(&args),
        Commands::Replace { args } => run_replace_cli(&args),
        Commands::Map { args } => run_map_cli(&args),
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
        Commands::Pb1 { args } => run_batch_mode("pb1", &args),
        Commands::Pb2 { args } => run_batch_mode("pb2", &args),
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
