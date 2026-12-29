use clap::{Args, ValueEnum};
use std::path::PathBuf;

/// Line counting mode enforced with `--max-lines`.
#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountLinesArg {
    /// Count every line in the file
    All,
    /// Ignore blank and whitespace-only lines
    Nonblank,
    /// Count non-blank, non-comment code lines
    Code,
}

impl CountLinesArg {
    /// Returns the lowercase CLI token accepted by batch policy parsers.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Nonblank => "nonblank",
            Self::Code => "code",
        }
    }
}

/// Shared CLI options for PB1 and PB2 atomic batch patch streams.
#[derive(Args, Clone, Debug, Default)]
pub struct BatchArgs {
    /// Batch patch script path, or `-` to read from stdin
    pub source: Option<String>,

    /// Working directory for resolving target file paths
    #[arg(long, value_name = "DIR")]
    pub workdir: Option<PathBuf>,

    /// Remove temporary backup files after a clean commit
    #[arg(long)]
    pub clean: bool,

    /// Preview planned edits without modifying files on disk
    #[arg(long)]
    pub dry_run: bool,

    /// Print a unified diff of applied changes
    #[arg(long)]
    pub diff: bool,

    /// Maximum allowed cognitive complexity per function (env: TSUGI_MAX_COMPLEXITY; delta-checked on existing files)
    #[arg(long, value_name = "N")]
    pub max_complexity: Option<usize>,

    /// Maximum allowed line count for modified files (must be >= 1)
    #[arg(long, value_name = "N")]
    pub max_lines: Option<std::num::NonZeroUsize>,

    /// Line counting mode for `--max-lines`
    #[arg(long, value_enum, value_name = "MODE")]
    pub count_lines: Option<CountLinesArg>,

    /// Restrict `--max-lines` enforcement to comma-separated file extensions
    #[arg(long, value_name = "EXTS")]
    pub limit_ext: Option<String>,

    /// Run LSP diagnostics check on modified files and roll back on severity-1 errors
    #[arg(long)]
    pub lsp_check: bool,

    /// Shell command to run after applying edits (rolls back on non-zero exit)
    #[arg(long, value_name = "CMD")]
    pub test_cmd: Option<String>,
}

fn resolve_max_complexity(explicit: Option<usize>) -> Result<Option<usize>, String> {
    if explicit.is_some() {
        return Ok(explicit);
    }
    let Ok(raw) = std::env::var("TSUGI_MAX_COMPLEXITY") else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed
        .parse::<usize>()
        .map(Some)
        .map_err(|err| format!("Invalid TSUGI_MAX_COMPLEXITY='{raw}': {err}"))
}

impl BatchArgs {
    /// Validates environment overrides and converts typed options into canonical flag tokens.
    pub fn try_to_cli_args(&self) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        if let Some(src) = &self.source {
            out.push(src.clone());
        }
        if let Some(dir) = &self.workdir {
            out.push("--workdir".to_string());
            out.push(dir.to_string_lossy().into_owned());
        }
        if self.clean {
            out.push("--clean".to_string());
        }
        if self.dry_run {
            out.push("--dry-run".to_string());
        }
        if self.diff {
            out.push("--diff".to_string());
        }
        if let Some(n) = resolve_max_complexity(self.max_complexity)? {
            out.push("--max-complexity".to_string());
            out.push(n.to_string());
        }
        if let Some(n) = self.max_lines {
            out.push("--max-lines".to_string());
            out.push(n.to_string());
        }
        if let Some(mode) = self.count_lines {
            out.push("--count-lines".to_string());
            out.push(mode.as_str().to_string());
        }
        if let Some(ext) = &self.limit_ext {
            out.push("--limit-ext".to_string());
            out.push(ext.clone());
        }
        if self.lsp_check {
            out.push("--lsp-check".to_string());
        }
        if let Some(cmd) = &self.test_cmd {
            out.push("--test-cmd".to_string());
            out.push(cmd.clone());
        }
        Ok(out)
    }
}

/// Typed positional and trailing options forwarded to subcommand handlers.
#[derive(Args, Clone, Debug, Default)]
pub struct SpecArgs {
    /// Target specification and optional subcommand flags
    #[arg(
        trailing_var_arg = true,
        allow_hyphen_values = true,
        value_name = "SPEC"
    )]
    pub items: Vec<String>,
}

/// Arguments for structural text replacement inside a file.
#[derive(Args, Clone, Debug)]
pub struct ReplaceArgs {
    /// Target file path
    pub file: PathBuf,
    /// Existing snippet to match
    pub old: String,
    /// Replacement snippet
    pub new: String,
    /// Replace every occurrence instead of requiring a unique match
    #[arg(long)]
    pub allow_multiple: bool,
    /// Preview changes without writing to disk
    #[arg(long)]
    pub dry_run: bool,
    /// Maximum allowed line count after replacement
    #[arg(long, value_name = "N")]
    pub max_lines: Option<std::num::NonZeroUsize>,
}

impl ReplaceArgs {
    /// Converts typed options into canonical tokens for `run_replace_cli`.
    pub fn to_cli_args(&self) -> Vec<String> {
        let mut out = vec![
            self.file.to_string_lossy().into_owned(),
            self.old.clone(),
            self.new.clone(),
        ];
        if self.allow_multiple {
            out.push("--allow-multiple".to_string());
        }
        if self.dry_run {
            out.push("--dry-run".to_string());
        }
        if let Some(n) = self.max_lines {
            out.push("--max-lines".to_string());
            out.push(n.to_string());
        }
        out
    }
}

/// Arguments for AST-aware pattern search across files.
#[derive(Args, Clone, Debug)]
pub struct GrepArgs {
    /// Pattern to search for
    pub pattern: String,
    /// File or directory paths to search
    pub paths: Vec<PathBuf>,
    /// Filter files by extension
    #[arg(long, value_name = "EXT")]
    pub ext: Option<String>,
    /// Match case-insensitively
    #[arg(short = 'i', long)]
    pub ignore_case: bool,
    /// Filter matches by AST scope (`code`, `sig`, or `fn`)
    #[arg(long, value_enum, value_name = "SCOPE")]
    pub ast: Option<AstScopeArg>,
    /// Emit structured JSON output
    #[arg(long)]
    pub json: bool,
}

/// AST match filter accepted by `grep --ast`.
#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum AstScopeArg {
    /// Match inside executable code bodies
    Code,
    /// Match inside item signatures
    Sig,
    /// Match inside function items
    Fn,
}

impl AstScopeArg {
    /// Returns the lowercase CLI token accepted by `run_grep_with_ast`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Sig => "sig",
            Self::Fn => "fn",
        }
    }
}

impl GrepArgs {
    /// Converts typed options into canonical tokens for grep handlers.
    pub fn to_cli_args(&self) -> Vec<String> {
        let mut out = vec![self.pattern.clone()];
        for p in &self.paths {
            out.push(p.to_string_lossy().into_owned());
        }
        if let Some(ext) = &self.ext {
            out.push("--ext".to_string());
            out.push(ext.clone());
        }
        if self.ignore_case {
            out.push("-i".to_string());
        }
        if let Some(scope) = self.ast {
            out.push("--ast".to_string());
            out.push(scope.as_str().to_string());
        }
        if self.json {
            out.push("--json".to_string());
        }
        out
    }
}

/// Arguments for printing a structural symbol map of files or directories.
#[derive(Args, Clone, Debug)]
pub struct MapArgs {
    /// File or directory path to map
    #[arg(default_value = ".")]
    pub target: PathBuf,
    /// Filter files by extension
    #[arg(long, value_name = "EXT")]
    pub ext: Option<String>,
    /// Include files normally skipped by ignore rules
    #[arg(long)]
    pub no_ignore: bool,
    /// Emit structured JSON output
    #[arg(long)]
    pub json: bool,
}

impl MapArgs {
    /// Converts typed options into canonical tokens for `run_map_cli`.
    pub fn to_cli_args(&self) -> Vec<String> {
        let mut out = vec![self.target.to_string_lossy().into_owned()];
        if let Some(ext) = &self.ext {
            out.push("--ext".to_string());
            out.push(ext.clone());
        }
        if self.no_ignore {
            out.push("--no-ignore".to_string());
        }
        if self.json {
            out.push("--json".to_string());
        }
        out
    }
}
