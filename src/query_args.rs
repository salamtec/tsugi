use clap::Args;
use std::path::PathBuf;

/// Arguments for checking whether a symbol has zero non-test references.
#[derive(Args, Clone, Debug)]
pub struct PruneArgs {
    /// Directory to scan
    pub dir: PathBuf,
    /// Symbol name to check
    pub symbol: String,
    /// Comma-separated file extensions (e.g. `rs,py`)
    #[arg(long, value_name = "EXTS")]
    pub ext: Option<String>,
    /// Emit structured JSON output
    #[arg(long)]
    pub json: bool,
}

/// Arguments for printing intra-file caller -> callee edges.
#[derive(Args, Clone, Debug)]
pub struct CallsArgs {
    /// Source file path
    pub file: PathBuf,
    /// Emit structured JSON output
    #[arg(long)]
    pub json: bool,
}

/// Arguments for checking forbidden dependency edges across files.
#[derive(Args, Clone, Debug)]
pub struct CheckDepsArgs {
    /// File or directory path to check
    pub target: PathBuf,
    /// Optional source path prefix when specifying a single inline rule
    pub from_prefix: Option<String>,
    /// Optional forbidden import prefix when specifying a single inline rule
    pub forbid_import: Option<String>,
    /// Path to dependency rules file
    #[arg(long)]
    pub rules: Option<PathBuf>,
    /// Comma-separated file extensions
    #[arg(long, value_name = "EXTS")]
    pub ext: Option<String>,
}
