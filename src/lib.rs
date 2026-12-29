//! Deterministic code inspection and atomic batch patching library.
//!
//! Core patching types are [`PatchOp`], [`PatchEngine`], and [`BufferedEngine`].
//! All file paths are resolved relative to the configured workdir, and edits
//! commit atomically with rollback on failure.

pub mod batch_args;
pub mod query_args;
pub use batch_args::{
    ApiDiffArgs, BatchArgs, CountLinesArg, GrepArgs, MapArgs, ReplaceArgs, SpecArgs,
};
pub use query_args::{CallsArgs, CheckDepsArgs, InspectArgs, PruneArgs, UndoArgs};

pub mod batch_exec;
pub mod batch_ops;
pub mod complexity;
pub mod engine;
pub mod grep;
pub mod history;
pub mod inspect;
pub mod lang;
pub mod repo_map;
pub mod span;
pub mod syntax;

/// Single text- or file-level mutation staged inside a [`PatchEngine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatchOp {
    /// Replaces exact text `old` with `new` inside `path`.
    ReplaceExact {
        path: String,
        old: String,
        new: String,
        allow_multiple: bool,
    },
    /// Overwrites `path` with `content`.
    WriteFile { path: String, content: String },
    /// Prepends `line` to `path` unless an identical trimmed line already exists.
    EnsureImport { path: String, line: String },
}

/// Transactional patch engine that stages [`PatchOp`] items and commits them together.
pub trait PatchEngine {
    /// Validates and buffers a single [`PatchOp`] without writing to disk yet.
    fn stage(&mut self, op: PatchOp) -> Result<(), String>;
    /// Atomically writes all staged changes to disk and returns the written file count.
    fn commit(&mut self) -> Result<usize, String>;
}

pub use batch_exec::{check_edition_header, execute_steps, StepExecutor};
pub use batch_ops::{run_map, run_replace};
pub use engine::prepend_line_if_missing;
pub use engine::BufferedEngine;
pub use grep::{format_grep_matches, grep_path, GrepMatch};
pub use history::{
    default_history_dir, legacy_history_dir, restore_latest_snapshot, run_undo_cli, save_snapshot,
};
pub use inspect::{format_inspect_records, inspect_specs, run_inspect_cli, InspectRecord};
pub use repo_map::{build_file_map, format_repo_map, run_map_cli, MapEntry};
pub use span::{resolve_symbol_span, SymbolSpan};
pub mod arch_checks;
pub mod features;
pub mod opcode_table;
pub mod policy;
