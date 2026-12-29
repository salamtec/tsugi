//! Declarative registry of core PatchBatch opcodes and `.tsugi-deps` rule execution.

use crate::features::{check_arch_deps, ForbiddenEdge};
use std::fs;
use std::path::{Path, PathBuf};

/// Action kind dispatched by a core PatchBatch opcode entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoreOpcodeAction {
    /// Single-line import ensure directive (`+U <import>`).
    EnsureImport,
    /// Full file write block (`W <<`).
    WriteFile,
    /// Search/replace block (`R <<` or `R* <<`).
    ReplaceBlock,
    /// Symbol body block (`B <spec> <<`).
    SymbolBlock,
    /// Exact block replacement (`= <spec> <<`).
    ExactBlock,
}

/// Declarative entry describing one core PatchBatch opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoreOpcodeSpec {
    /// Leading prefix or exact header token.
    pub prefix: &'static str,
    /// Closing column-0 terminator, or `None` for single-line directives.
    pub terminator: Option<&'static str>,
    /// Semantic action bound directly to this opcode entry.
    pub action: CoreOpcodeAction,
}

/// Single source of truth for core PatchBatch opcode framing and dispatch.
pub const CORE_OPCODES: &[CoreOpcodeSpec] = &[
    CoreOpcodeSpec {
        prefix: "+U ",
        terminator: None,
        action: CoreOpcodeAction::EnsureImport,
    },
    CoreOpcodeSpec {
        prefix: "W <<",
        terminator: Some(">>>"),
        action: CoreOpcodeAction::WriteFile,
    },
    CoreOpcodeSpec {
        prefix: "R <<",
        terminator: Some(">>>"),
        action: CoreOpcodeAction::ReplaceBlock,
    },
    CoreOpcodeSpec {
        prefix: "R* <<",
        terminator: Some(">>>"),
        action: CoreOpcodeAction::ReplaceBlock,
    },
    CoreOpcodeSpec {
        prefix: "B ",
        terminator: Some(">>>"),
        action: CoreOpcodeAction::SymbolBlock,
    },
    CoreOpcodeSpec {
        prefix: "= ",
        terminator: Some("==="),
        action: CoreOpcodeAction::ExactBlock,
    },
];

/// Looks up the declarative specification matching a header line.
pub fn lookup_core_opcode(line: &str) -> Option<&'static CoreOpcodeSpec> {
    CORE_OPCODES
        .iter()
        .find(|spec| line.starts_with(spec.prefix))
}

/// Parses `.tsugi-deps` rules formatted as `<from_prefix> -> <forbidden_token>`.
pub fn parse_deps_rules(text: &str) -> Result<Vec<ForbiddenEdge>, String> {
    let mut rules = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((from, to)) = line.split_once("->") else {
            return Err(format!(
                "Invalid .tsugi-deps rule on line {}: '{line}' (expected '<from> -> <token>')",
                idx + 1
            ));
        };
        let (from_prefix, to_token) = (from.trim(), to.trim());
        if from_prefix.is_empty() || to_token.is_empty() {
            return Err(format!(
                "Empty side in .tsugi-deps rule on line {}: '{line}'",
                idx + 1
            ));
        }
        rules.push(ForbiddenEdge {
            from_prefix: from_prefix.to_string(),
            to_token: to_token.to_string(),
        });
    }
    Ok(rules)
}

/// Collects UTF-8 source files under `dir` matching any extension in `exts`.
pub fn collect_sources_with_exts(dir: &Path, exts: &[&str], out: &mut Vec<(PathBuf, String)>) {
    for entry in read_sorted_dir_paths_with_ignore(dir, "scan", true) {
        let name = entry.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if matches!(
            name,
            ".git"
                | "target"
                | ".venv"
                | "node_modules"
                | "dist"
                | "build"
                | "__pycache__"
                | ".next"
                | ".mypy_cache"
        ) {
            continue;
        }
        if entry.is_dir() {
            collect_sources_with_exts(&entry, exts, out);
        } else if entry
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| exts.contains(&ext))
        {
            match fs::read_to_string(&entry) {
                Ok(text) => out.push((entry, text)),
                Err(err) if err.kind() == std::io::ErrorKind::InvalidData => {}
                Err(err) => eprintln!("scan read error for {}: {err}", entry.display()),
            }
        }
    }
}

/// Splits optional `--ext rs,py,ts,go` from positional arguments, defaulting to `["rs"]`.
pub fn split_ext_flag<T: AsRef<str>>(args: &[T]) -> Result<(Vec<String>, Vec<String>), String> {
    let mut exts = vec!["rs".to_string()];
    let mut rest = Vec::with_capacity(args.len());
    let mut i = 0usize;
    while i < args.len() {
        if args[i].as_ref() == "--ext" {
            let val = args
                .get(i + 1)
                .ok_or_else(|| "Missing value for --ext (example: rs,py,ts,go)".to_string())?;
            exts = val
                .as_ref()
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            i += 2;
        } else {
            rest.push(args[i].as_ref().to_string());
            i += 1;
        }
    }
    Ok((exts, rest))
}

/// Executes `check-deps` against `.tsugi-deps` or a single inline rule with `--ext` support.
/// Splits optional `--rules <file>` from positional arguments.
pub fn split_rules_flag<T: AsRef<str>>(
    args: &[T],
) -> Result<(Option<PathBuf>, Vec<String>), String> {
    let mut rules_path = None;
    let mut rest = Vec::with_capacity(args.len());
    let mut i = 0usize;
    while i < args.len() {
        if args[i].as_ref() == "--rules" {
            let val = args
                .get(i + 1)
                .ok_or_else(|| "Missing path for --rules <file>".to_string())?;
            rules_path = Some(PathBuf::from(val.as_ref()));
            i += 2;
        } else {
            rest.push(args[i].as_ref().to_string());
            i += 1;
        }
    }
    Ok((rules_path, rest))
}

/// Executes `check-deps` against `.tsugi-deps`, `--rules <file>`, or a single inline rule.
pub fn run_check_deps_flexible<T: AsRef<str>>(args: &[T]) -> Result<String, String> {
    let (exts, after_ext) = split_ext_flag(args)?;
    let (rules_override, rest) = split_rules_flag(&after_ext)?;
    let root = match rest.len() {
        1 | 3 => Path::new(&rest[0]),
        _ => {
            return Err(
                "Usage: tsugi check-deps <dir> [<from_prefix> <forbidden_token>] [--rules file] [--ext rs,py]"
                    .to_string(),
            );
        }
    };
    let rules = if rest.len() == 3 {
        vec![ForbiddenEdge {
            from_prefix: rest[1].clone(),
            to_token: rest[2].clone(),
        }]
    } else {
        let cfg_path = rules_override.unwrap_or_else(|| root.join(".tsugi-deps"));
        let cfg_text = fs::read_to_string(&cfg_path)
            .map_err(|err| format!("Failed to read {}: {err}", cfg_path.display()))?;
        parse_deps_rules(&cfg_text)?
    };
    let ext_refs: Vec<&str> = exts.iter().map(String::as_str).collect();
    let mut files = Vec::new();
    collect_sources_with_exts(root, &ext_refs, &mut files);
    let violations = check_arch_deps(&files, &rules);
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

/// Lists direct children of `dir` sorted by path, optionally applying `.gitignore` and `.tsugiignore`.
pub fn read_sorted_dir_paths_with_ignore(
    dir: &Path,
    label: &str,
    use_ignore: bool,
) -> Vec<PathBuf> {
    let mut builder = ignore::WalkBuilder::new(dir);
    builder
        .max_depth(Some(1))
        .hidden(false)
        .git_ignore(use_ignore)
        .git_global(use_ignore)
        .git_exclude(use_ignore)
        .ignore(use_ignore)
        .parents(use_ignore);
    if use_ignore {
        builder.add_custom_ignore_filename(".tsugiignore");
    }
    let mut entries = Vec::new();
    for entry in builder.build() {
        match entry {
            Ok(item) if item.depth() == 1 => entries.push(item.into_path()),
            Ok(_) => {}
            Err(err) => eprintln!("{label} read_dir error for {}: {err}", dir.display()),
        }
    }
    entries.sort();
    entries
}

/// Checks forbidden dependency edges using typed CLI arguments.
pub fn run_check_deps(args: &crate::CheckDepsArgs) -> Result<String, String> {
    let mut tokens = vec![args.target.to_string_lossy().into_owned()];
    if let Some(from) = &args.from_prefix {
        tokens.push(from.clone());
    }
    if let Some(forbid) = &args.forbid_import {
        tokens.push(forbid.clone());
    }
    if let Some(rules) = &args.rules {
        tokens.push("--rules".to_string());
        tokens.push(rules.to_string_lossy().into_owned());
    }
    if let Some(ext) = &args.ext {
        tokens.push("--ext".to_string());
        tokens.push(ext.clone());
    }
    run_check_deps_flexible(&tokens)
}
