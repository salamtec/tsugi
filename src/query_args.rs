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

/// Arguments for reverting the latest recorded transaction snapshot.
#[derive(Args, Clone, Debug, Default)]
pub struct UndoArgs {
    /// Preview the revert diff without modifying files
    #[arg(long)]
    pub diff: bool,
}

/// Arguments for inspecting symbols inside a file or directory.
#[derive(Args, Clone, Debug, Default)]
pub struct InspectArgs {
    /// Target `file:item` or file path followed by optional item names
    pub items: Vec<String>,
    /// Filter methods belonging to a specific impl target type
    #[arg(long = "impl", value_name = "TYPE")]
    pub impl_for: Option<String>,
    /// Optional symbol kind filter
    #[arg(long, value_name = "KIND")]
    pub kind: Option<String>,
    /// Emit structured JSON output
    #[arg(long)]
    pub json: bool,
    /// Include intra-file dependency summary
    #[arg(long)]
    pub deps: bool,
}
