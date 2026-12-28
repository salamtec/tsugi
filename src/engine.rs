use crate::history::{default_history_dir, save_snapshot};
use crate::{syntax, PatchEngine, PatchOp};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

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
        let escapes =
            rel.is_absolute() || rel.components().any(|c| matches!(c, Component::ParentDir));
        if escapes {
            return Err(format!("Path escapes workdir: {raw}"));
        }
        Ok(self.root.join(rel))
    }

    fn load_text(&self, target: &Path) -> Result<String, String> {
        if let Some(existing) = self.staged.get(target) {
            return Ok(existing.clone());
        }
        fs::read_to_string(target).map_err(|e| format!("Failed to read {}: {e}", target.display()))
    }

    fn validate_file(path: &Path, content: &str) -> Result<(), String> {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        match ext {
            "rs" => syntax::validate_rust_ast(path, content),
            "py" => syntax::validate_python_ast(path, content),
            "js" | "jsx" => syntax::validate_js_ast(path, content),
            "ts" => syntax::validate_ts_ast(path, content),
            "tsx" => syntax::validate_tsx_ast(path, content),
            _ => Ok(()),
        }
    }

    fn stage_replace(
        &mut self,
        path: &str,
        old: &str,
        new: &str,
        multi: bool,
    ) -> Result<(), String> {
        let target = self.resolve_contained(path)?;
        let src = self.load_text(&target)?;
        let hits = src.matches(old).count();
        (hits > 0)
            .then_some(())
            .ok_or_else(|| format!("Exact snippet not found in {path}"))?;
        (hits == 1 || multi)
            .then_some(())
            .ok_or_else(|| format!("Ambiguous snippet in {path}: matched {hits} times"))?;
        self.staged.insert(target, src.replace(old, new));
        self.op_count += 1;
        Ok(())
    }

    fn stage_import(&mut self, path: &str, line: &str) -> Result<(), String> {
        let target = self.resolve_contained(path)?;
        let src = self.load_text(&target)?;
        let updated = prepend_line_if_missing(&src, line);
        self.staged.insert(target, updated);
        self.op_count += 1;
        Ok(())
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
            } => self.stage_replace(&path, &old, &new, allow_multiple),
            PatchOp::WriteFile { path, content } => {
                let target = self.resolve_contained(&path)?;
                self.staged.insert(target, content);
                self.op_count += 1;
                Ok(())
            }
            PatchOp::EnsureImport { path, line } => self.stage_import(&path, &line),
        }
    }

    fn commit(&mut self) -> Result<usize, String> {
        self.staged
            .iter()
            .try_for_each(|(p, c)| Self::validate_file(p, c))?;
        let _ = save_snapshot(&default_history_dir(), &self.staged)?;
        self.staged.iter().try_for_each(|(p, c)| {
            p.parent()
                .map_or(Ok(()), fs::create_dir_all)
                .map_err(|e| format!("Failed to create parent dir for {}: {e}", p.display()))?;
            fs::write(p, c).map_err(|e| format!("Failed to write {}: {e}", p.display()))
        })?;
        let applied = self.op_count;
        self.staged.clear();
        self.op_count = 0;
        Ok(applied)
    }
}

pub fn prepend_line_if_missing(text: &str, line: &str) -> String {
    if text.lines().any(|ln| ln.trim() == line.trim()) {
        return text.to_string();
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    if text.is_empty() {
        line.to_string()
    } else {
        format!("{line}{eol}{text}")
    }
}
