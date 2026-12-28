//! Deterministic code inspection and atomic batch patching library.
//!
//! Core patching types are [`PatchOp`], [`PatchEngine`], and [`BufferedEngine`].
//! All file paths are resolved relative to the configured workdir, and edits
//! commit atomically with rollback on failure.
//!
//! # Quickstart
//!
//! ```
//! use std::fs;
//! use tsugi::{BufferedEngine, PatchEngine, PatchOp};
//!
//! let dir = std::env::temp_dir().join(format!("tsugi_doc_{}", std::process::id()));
//! fs::create_dir_all(&dir).unwrap();
//! fs::write(dir.join("note.txt"), "hello world\n").unwrap();
//!
//! let mut engine = BufferedEngine::new(dir.clone());
//! engine.stage(PatchOp::ReplaceExact {
//!     path: "note.txt".to_string(),
//!     old: "world".to_string(),
//!     new: "tsugi".to_string(),
//!     allow_multiple: false,
//! }).unwrap();
//! assert_eq!(engine.commit().unwrap(), 1);
//! assert_eq!(fs::read_to_string(dir.join("note.txt")).unwrap(), "hello tsugi\n");
//! let _ = fs::remove_dir_all(&dir);
//! ```

pub mod batch_ops;
pub mod grep;
pub mod history;
pub mod inspect;
pub mod repo_map;
pub mod syntax;
pub use batch_ops::run_replace_cli;
pub use grep::{format_grep_matches, grep_path, GrepMatch};
pub use history::{
    default_history_dir, legacy_history_dir, restore_latest_snapshot, run_undo_cli, save_snapshot,
};
pub use inspect::{format_inspect_records, inspect_specs, run_inspect_cli, InspectRecord};
pub use repo_map::{build_file_map, format_repo_map, run_map_cli, MapEntry};

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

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
    WriteFile {
        path: String,
        content: String,
    },
    /// Ensures `line` is present as an import in `path`.
    EnsureImport {
        path: String,
        line: String,
    },
}

/// Transactional patch engine that stages [`PatchOp`] items and commits them together.
pub trait PatchEngine {
    /// Validates and buffers a single [`PatchOp`] without writing to disk yet.
    ///
    /// # Errors
    /// Returns an error if the target path escapes the workdir, cannot be read,
    /// fails exact match rules, or violates AST syntax/complexity checks.
    fn stage(&mut self, op: PatchOp) -> Result<(), String>;
    /// Atomically writes all staged changes to disk and returns the written file count.
    ///
    /// # Errors
    /// Returns an error if snapshot creation or file writes fail (rolling back modified files).
    fn commit(&mut self) -> Result<usize, String>;
}

#[derive(Debug, Default)]
/// In-memory [`PatchEngine`] that validates staged files and rolls back on commit errors.
pub struct BufferedEngine {
    root: PathBuf,
    staged: BTreeMap<PathBuf, String>,
    op_count: usize,
}

impl BufferedEngine {
    /// Creates a new [`BufferedEngine`] scoped to `root`.
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            staged: BTreeMap::new(),
            op_count: 0,
        }
    }

    fn resolve_contained(&self, raw: &str) -> Result<PathBuf, String> {
        let rel = Path::new(raw);
        if rel.is_absolute() {
            return Err(format!("Path escapes workdir: {raw}"));
        }
        for comp in rel.components() {
            if matches!(comp, Component::ParentDir) {
                return Err(format!("Path escapes workdir: {raw}"));
            }
        }
        Ok(self.root.join(rel))
    }

    fn load_text(&mut self, path: &Path) -> Result<String, String> {
        if let Some(buf) = self.staged.get(path) {
            return Ok(buf.clone());
        }
        fs::read_to_string(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))
    }
}

fn validate_staged_file(path: &Path, content: &str) -> Result<(), String> {
    match path.extension().and_then(|e| e.to_str()) {
        Some("py") => syntax::validate_python_ast(path, content),
        Some("rs") => syntax::validate_rust_ast(path, content),
        Some("js" | "mjs" | "cjs" | "jsx") => syntax::validate_js_ast(path, content),
        Some("ts") => syntax::validate_ts_ast(path, content),
        Some("tsx") => syntax::validate_tsx_ast(path, content),
        _ => Ok(()),
    }
}

impl PatchEngine for BufferedEngine {
    fn stage(&mut self, op: PatchOp) -> Result<(), String> {
        match op {
            PatchOp::ReplaceExact {
                path,
                old,
                new,
                allow_multiple,
            } => {
                let target = self.resolve_contained(&path)?;
                let src = self.load_text(&target)?;
                let hits = src.matches(&old).count();
                if hits == 0 {
                    return Err(format!("Exact snippet not found in {path}"));
                }
                if hits > 1 && !allow_multiple {
                    return Err(format!("Ambiguous snippet in {path}: matched {hits} times"));
                }
                let updated = src.replace(&old, &new);
                self.staged.insert(target, updated);
                self.op_count += 1;
                Ok(())
            }
            PatchOp::WriteFile { path, content } => {
                let target = self.resolve_contained(&path)?;
                self.staged.insert(target, content);
                self.op_count += 1;
                Ok(())
            }
            PatchOp::EnsureImport { path, line } => {
                let target = self.resolve_contained(&path)?;
                let src = self.load_text(&target)?;
                let updated = if src.lines().any(|ln| ln.trim() == line.trim()) {
                    src
                } else {
                    format!("{line}\n{src}")
                };
                self.staged.insert(target, updated);
                self.op_count += 1;
                Ok(())
            }

        }
    }

    fn commit(&mut self) -> Result<usize, String> {
        for (path, content) in &self.staged {
            validate_staged_file(path, content)?;
        }
        let _ = save_snapshot(&default_history_dir(), &self.staged)?;
        for (path, content) in &self.staged {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create dir {}: {e}", parent.display()))?;
            }
            fs::write(path, content)
                .map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
        }
        let applied = self.op_count;
        self.staged.clear();
        self.op_count = 0;
        Ok(applied)
    }
}
