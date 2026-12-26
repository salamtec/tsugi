mod dsl;

use dsl::{parse_stream, BatchStep};
use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use tsugi::{
    format_grep_matches, grep_path, run_inspect_cli, run_map_cli, run_replace_cli, run_undo_cli,
    BufferedEngine, PatchEngine,
};

const HELP_TEXT: &str = "\
tsugi — deterministic, AST-aware multi-language code inspector and batch patching engine

USAGE:
  tsugi <COMMAND> [OPTIONS]

CORE COMMANDS:
  inspect <file:item|file> [items...] [--impl <Type>] [--json]
      Print numbered source for functions, structs, enums, traits, or Type::method
  map [paths...] [--json]
      Print signatures-only low-token skeleton outline of files and directories
  grep <pattern> [path] [--ext <ext>] [-i] [--json]
      Search pattern with enclosing function/struct/impl AST context
  replace <file> <old> <new> [--allow-multiple]
      Transactionally replace exact text in a file
  undo [--history-dir <dir>]
      Restore files from the most recent atomic PatchBatch snapshot
  pb1 [file|-] [--workdir <dir>]
      Apply line-counted opcode DSL patch (@, R <<, W <n>, > <dst> L1,L2, M <mod> L1,L2)
  pb2 [file|-] [--workdir <dir>]
      Apply zero-line-count opcode DSL patch (@, R <<, R* <<, W <<, = <sym> <<)
  completions <bash|zsh|fish|powershell>
      Generate shell completion script
  mcp
      Start JSON-RPC 2.0 stdio server exposing tsugi tools

EXAMPLES:
  tsugi map src/
  tsugi inspect src/lib.rs:BufferedEngine::commit
  tsugi grep \"PatchOp\" src/ --ext rs
  tsugi pb2 - --workdir . <<'EOF'
  @ src/main.rs
  R <<
  old_text
  ===
  new_text
  >>>
  EOF
";

fn run_grep(rest: &[String]) -> Result<String, String> {
    let mut ext: Option<String> = None;
    let mut ignore_case = false;
    let mut as_json = false;
    let mut pos: Vec<String> = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--ext" if i + 1 < rest.len() => {
                ext = Some(rest[i + 1].clone());
                i += 2;
            }
            "-i" | "--ignore-case" => {
                ignore_case = true;
                i += 1;
            }
            "--json" => {
                as_json = true;
                i += 1;
            }
            other => {
                pos.push(other.to_string());
                i += 1;
            }
        }
    }
    let Some(pattern) = pos.first() else {
        return Err("usage: tsugi grep <pattern> [path] [--ext <ext>] [-i] [--json]".to_string());
    };
    let target = PathBuf::from(pos.get(1).map(String::as_str).unwrap_or("."));
    let matches = grep_path(pattern, &target, ext.as_deref(), ignore_case);
    Ok(format_grep_matches(&matches, as_json))
}

fn run_completions(rest: &[String]) -> Result<String, String> {
    let shell = rest.first().map(String::as_str).unwrap_or("");
    let cmds = "inspect map grep replace undo pb1 pb2 completions mcp --help --version";
    match shell {
        "bash" => Ok(format!(
            "_tsugi_completions() {{\n  local cur=\"${{COMP_WORDS[COMP_CWORD]}}\"\n  COMPREPLY=($(compgen -W \"{cmds}\" -- \"$cur\"))\n}}\ncomplete -F _tsugi_completions tsugi"
        )),
        "zsh" => Ok(format!(
            "#compdef tsugi\n_arguments '1:command:({cmds})' '*::arg:_files'"
        )),
        "fish" => Ok(
            "for c in inspect map grep replace undo pb1 pb2 completions mcp\n  complete -c tsugi -f -a $c\nend"
                .to_string(),
        ),
        "powershell" => Ok(
            "Register-ArgumentCompleter -Native -CommandName tsugi -ScriptBlock { param($w,$a,$c) 'inspect','map','grep','replace','undo','pb1','pb2','completions','mcp' | Where-Object { $_ -like \"$w*\" } }"
                .to_string(),
        ),
        _ => Err("usage: tsugi completions <bash|zsh|fish|powershell>".to_string()),
    }
}

fn run_mcp_stdio() -> Result<String, String> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let raw = line.map_err(|e| e.to_string())?;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let id = extract_json_id(trimmed).unwrap_or_else(|| "null".to_string());
        let resp = if trimmed.contains("\"initialize\"") {
            format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"protocolVersion\":\"2024-11-05\",\"capabilities\":{{\"tools\":{{}}}},\"serverInfo\":{{\"name\":\"tsugi\",\"version\":\"{}\"}}}}}}",
                env!("CARGO_PKG_VERSION")
            )
        } else if trimmed.contains("\"tools/list\"") {
            "{\"jsonrpc\":\"2.0\",\"id\":".to_string()
                + &id
                + ",\"result\":{\"tools\":[{\"name\":\"inspect\"},{\"name\":\"map\"},{\"name\":\"grep\"},{\"name\":\"replace\"},{\"name\":\"undo\"},{\"name\":\"pb1\"},{\"name\":\"pb2\"}]}}"
        } else {
            format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":-32601,\"message\":\"Method not found\"}}}}"
            )
        };
        writeln!(stdout, "{resp}").map_err(|e| e.to_string())?;
        stdout.flush().map_err(|e| e.to_string())?;
    }
    Ok(String::new())
}

fn extract_json_id(raw: &str) -> Option<String> {
    let idx = raw.find("\"id\"")?;
    let rest = raw[idx + 4..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    if let Some(after_quote) = rest.strip_prefix('"') {
        let end = after_quote.find('"')?;
        Some(format!("\"{}\"", &after_quote[..end]))
    } else {
        let end = rest.find([',', '}', ' ', '\t']).unwrap_or(rest.len());
        let tok = rest[..end].trim();
        if tok.is_empty() { None } else { Some(tok.to_string()) }
    }
}

fn apply_steps(workdir: &Path, steps: Vec<BatchStep>) -> Result<usize, String> {
    let mut engine = BufferedEngine::new(workdir.to_path_buf());
    for step in steps {
        match step {
            BatchStep::Op(op) => engine.stage(op)?,
        }
    }
    engine.commit()
}

fn run() -> Result<String, String> {
    let args: Vec<String> = std::env::args().collect();
    let Some(mode) = args.get(1).map(String::as_str) else {
        return Ok(HELP_TEXT.trim_end().to_string());
    };
    match mode {
        "-h" | "--help" | "help" => return Ok(HELP_TEXT.trim_end().to_string()),
        "-V" | "--version" => {
            return Ok(format!("tsugi {} (MIT)", env!("CARGO_PKG_VERSION")));
        }
        "grep" => return run_grep(&args[2..]),
        "inspect" => return run_inspect_cli(&args[2..]),
        "undo" => return run_undo_cli(&args[2..]),
        "replace" => return run_replace_cli(&args[2..]),
        "map" => return run_map_cli(&args[2..]),
        "completions" => return run_completions(&args[2..]),
        "mcp" => return run_mcp_stdio(),
        _ => {}
    }
    let (mut workdir, mut source, mut i) = (PathBuf::from("."), None, 2usize);
    while i < args.len() {
        if args[i] == "--workdir" && i + 1 < args.len() {
            workdir = PathBuf::from(&args[i + 1]);
            i += 2;
        } else {
            source = Some(args[i].clone());
            i += 1;
        }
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
    if payload.contains('\r') {
        return Err("CR rejected in patch payload".to_string());
    }
    let steps = match mode {
        "pb1" => parse_stream(&payload, false)?,
        "pb2" => parse_stream(&payload, true)?,
        other => return Err(format!("unsupported subcommand '{other}'")),
    };
    let count = apply_steps(&workdir, steps)?;
    Ok(format!("{mode} applied ({count} ops)"))
}

fn main() {
    match run() {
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
