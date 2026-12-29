use crate::history::{default_history_dir, save_snapshot};
use crate::syntax;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Adapter trait for executing domain-specific patch steps through [`execute_steps`].
pub trait StepExecutor {
    type Step;
    fn rel_path<'a>(&self, step: &'a Self::Step) -> &'a str;
    fn apply(&self, path: &Path, buf: &str, step: &Self::Step) -> Result<String, String>;
    fn finalize(&self, steps: &[Self::Step], buffers: &mut BTreeMap<PathBuf, String>);
}

/// Rejects `#!tsugi pro` headers when running in the open-core `tsugi` binary.
pub fn check_edition_header(payload: &str) -> Result<(), String> {
    let is_pro = payload
        .lines()
        .next()
        .is_some_and(|l| l.trim() == "#!tsugi pro");
    (!is_pro)
        .then_some(())
        .ok_or_else(|| "requires tsugi-pro edition".to_string())
}

fn resolve_contained(workdir: &Path, rel: &str) -> Result<PathBuf, String> {
    let p = Path::new(rel);
    let bad = p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir));
    (!bad)
        .then_some(())
        .ok_or_else(|| format!("path escapes workdir {}: {rel}", workdir.display()))?;
    let canon_root = fs::canonicalize(workdir).unwrap_or_else(|_| workdir.to_path_buf());
    let mut cur = workdir.to_path_buf();
    let mut tail = Vec::new();
    for comp in p.components() {
        cur.push(comp);
        if !cur.exists() {
            tail.push(comp);
        }
    }
    let existing = tail.iter().fold(cur, |acc, _| {
        acc.parent().map_or(acc.clone(), Path::to_path_buf)
    });
    let mut resolved = fs::canonicalize(&existing).unwrap_or(existing);
    tail.iter().for_each(|c| resolved.push(c));
    resolved
        .starts_with(&canon_root)
        .then_some(resolved)
        .ok_or_else(|| format!("path escapes workdir {}: {rel}", workdir.display()))
}

fn validate_buffer(path: &Path, content: &str) -> Result<(), String> {
    (!content.contains('\r'))
        .then_some(())
        .ok_or_else(|| format!("CR rejected in {}", path.display()))?;
    let is_rs = path.extension().and_then(|s| s.to_str()) == Some("rs");
    let too_long = is_rs && content.lines().count() > 299;
    (!too_long)
        .then_some(())
        .ok_or_else(|| format!("{} exceeds 299 lines", path.display()))?;
    syntax::validate_path_ast(path, content)
}

fn lcs_diff_lines(before: &[&str], after: &[&str]) -> Vec<String> {
    let (n, m) = (before.len(), after.len());
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    (0..n).rev().for_each(|i| {
        (0..m).rev().for_each(|j| {
            dp[i][j] = if before[i] == after[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        });
    });
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < n || j < m {
        let eq = i < n && j < m && before[i] == after[j];
        let take_after = !eq && j < m && (i == n || dp[i][j + 1] >= dp[i + 1][j]);
        eq.then(|| {
            i += 1;
            j += 1;
        })
        .or_else(|| {
            take_after.then(|| {
                out.push(format!("+{}", after[j]));
                j += 1;
            })
        })
        .unwrap_or_else(|| {
            out.push(format!("-{}", before[i]));
            i += 1;
        });
    }
    out
}

fn print_dry_run_diff(
    backups: &BTreeMap<PathBuf, Option<String>>,
    buffers: &BTreeMap<PathBuf, String>,
) {
    buffers
        .iter()
        .filter(|(p, after)| {
            backups.get(*p).and_then(Option::as_deref).unwrap_or("") != after.as_str()
        })
        .for_each(|(p, after)| {
            let before = backups.get(p).and_then(Option::as_deref).unwrap_or("");
            eprintln!("--- {}", p.display());
            eprintln!("+++ {}", p.display());
            let b_lines: Vec<&str> = before.lines().collect();
            let a_lines: Vec<&str> = after.lines().collect();
            lcs_diff_lines(&b_lines, &a_lines)
                .iter()
                .for_each(|ln| eprintln!("{ln}"));
        });
}

fn restore_backups(backups: &BTreeMap<PathBuf, Option<String>>) {
    for (bp, orig) in backups {
        match orig.as_deref() {
            None => {
                if let Err(e) = fs::remove_file(bp) {
                    if e.kind() != std::io::ErrorKind::NotFound {
                        eprintln!("rollback remove failed for {}: {e}", bp.display());
                    }
                }
            }
            Some(prev) => {
                if let Err(e) = fs::write(bp, prev) {
                    eprintln!("rollback restore failed for {}: {e}", bp.display());
                }
            }
        }
    }
}

fn flush_buffers(
    backups: &BTreeMap<PathBuf, Option<String>>,
    buffers: &BTreeMap<PathBuf, String>,
) -> Result<(), String> {
    let snap: BTreeMap<PathBuf, String> = backups
        .iter()
        .filter_map(|(k, v)| v.clone().map(|s| (k.clone(), s)))
        .collect();
    (!snap.is_empty())
        .then(|| save_snapshot(&default_history_dir(), &snap))
        .transpose()?;
    let write_res = buffers.iter().try_for_each(|(p, text)| {
        p.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .map_err(|e| format!("Failed to create dir {}: {e}", p.display()))?;
        fs::write(p, text).map_err(|e| format!("Failed to write {}: {e}", p.display()))
    });
    write_res.inspect_err(|_| restore_backups(backups))?;
    if std::env::var("TSUGI_NO_FMT").as_deref() != Ok("1") {
        let rs_files: Vec<&Path> = buffers
            .keys()
            .map(PathBuf::as_path)
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("rs"))
            .collect();
        if !rs_files.is_empty() {
            match std::process::Command::new("rustfmt")
                .arg("--edition")
                .arg("2021")
                .args(&rs_files)
                .output()
            {
                Ok(out) if !out.status.success() => {
                    eprintln!(
                        "rustfmt exited with {}: {}",
                        out.status,
                        String::from_utf8_lossy(&out.stderr).trim()
                    );
                }
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    eprintln!("rustfmt failed to launch: {e}");
                }
                _ => {}
            }
        }
    }
    Ok(())
}

/// Executes domain-specific `steps` atomically inside `workdir` with rollback and `--dry-run` diffs.
pub use crate::complexity::check_max_fn_complexity;

pub fn execute_steps<E: StepExecutor>(
    workdir: &Path,
    exec: &E,
    steps: &[E::Step],
    dry_run: bool,
    max_complexity: usize,
) -> Result<usize, String> {
    let mut backups: BTreeMap<PathBuf, Option<String>> = BTreeMap::new();
    let mut buffers: BTreeMap<PathBuf, String> = BTreeMap::new();
    steps.iter().try_for_each(|step| {
        let full = resolve_contained(workdir, exec.rel_path(step))?;
        if !buffers.contains_key(&full) {
            let orig = match fs::read_to_string(&full) {
                Ok(text) => Some(text),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(format!("Failed to read {}: {e}", full.display())),
            };
            buffers.insert(full.clone(), orig.clone().unwrap_or_default());
            backups.insert(full.clone(), orig);
        }
        let next = exec.apply(&full, &buffers[&full], step)?;
        buffers.insert(full, next);
        Ok::<(), String>(())
    })?;
    exec.finalize(steps, &mut buffers);
    for (p, text) in &buffers {
        check_max_fn_complexity(p, text, max_complexity)?;
    }
    buffers
        .iter()
        .try_for_each(|(p, text)| validate_buffer(p, text))?;
    dry_run
        .then(|| print_dry_run_diff(&backups, &buffers))
        .map_or_else(|| flush_buffers(&backups, &buffers), |()| Ok(()))?;
    Ok(steps.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TextExec;
    impl StepExecutor for TextExec {
        type Step = (String, String);
        fn rel_path<'a>(&self, step: &'a Self::Step) -> &'a str {
            &step.0
        }
        fn apply(&self, _: &Path, _: &str, step: &Self::Step) -> Result<String, String> {
            Ok(step.1.clone())
        }
        fn finalize(&self, _: &[Self::Step], _: &mut BTreeMap<PathBuf, String>) {}
    }

    #[test]
    fn edition_header_and_complexity_and_symlink_escape() {
        assert!(check_edition_header("#!tsugi pro\n@ a.py\n")
            .unwrap_err()
            .contains("requires tsugi-pro edition"));
        let tmp = std::env::temp_dir().join(format!("tsugi_exec_{}", std::process::id()));
        if let Err(err) = fs::remove_dir_all(&tmp) {
            if err.kind() != std::io::ErrorKind::NotFound {
                eprintln!("cleanup error: {err}");
            }
        }
        fs::create_dir_all(&tmp).unwrap();
        let bad =
            "def f(x):\n    if x:\n        if x:\n            if x:\n                return 1\n";
        let err =
            execute_steps(&tmp, &TextExec, &[("a.py".into(), bad.into())], false, 2).unwrap_err();
        assert!(err.contains("cognitive complexity 6 > 2"));
        assert!(!tmp.join("a.py").exists());
        let esc = execute_steps(
            &tmp,
            &TextExec,
            &[("../escape.py".into(), "x = 1\n".into())],
            false,
            15,
        );
        assert!(esc.is_err());
        if let Err(err) = fs::remove_dir_all(&tmp) {
            if err.kind() != std::io::ErrorKind::NotFound {
                eprintln!("cleanup error: {err}");
            }
        }
    }
}
