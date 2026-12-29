//! Streaming comment/string lexer and configurable write/scan policy.

use std::fs;
use std::path::Path;

/// Line-counting mode used when enforcing `max_lines` limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineCountMode {
    /// Count every physical line in the file (default).
    #[default]
    All,
    /// Count non-empty lines after trimming whitespace.
    NonBlank,
    /// Count non-empty lines that are not standalone comment lines.
    Code,
}

impl LineCountMode {
    /// Parses a CLI or config mode string (`all`, `nonblank`, `code`).
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "all" | "raw" => Ok(Self::All),
            "nonblank" => Ok(Self::NonBlank),
            "code" => Ok(Self::Code),
            other => Err(format!(
                "Invalid --count-lines mode '{other}' (expected all|nonblank|code)"
            )),
        }
    }
}

/// Configurable file-size and extension policy (`CLI > env > .tsugi.toml > defaults`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WritePolicy {
    /// Maximum allowed lines for regular source files.
    pub max_lines: usize,
    /// Maximum allowed lines for files under `tests/` or ending in `_tests.rs`.
    pub test_max_lines: usize,
    /// Line-counting mode (`all` by default).
    pub count_lines: LineCountMode,
    /// File extensions checked by the line limit (defaults to `["rs"]`).
    pub limit_exts: Vec<String>,
}

impl Default for WritePolicy {
    fn default() -> Self {
        Self {
            max_lines: 299,
            test_max_lines: 600,
            count_lines: LineCountMode::All,
            limit_exts: vec!["rs".to_string()],
        }
    }
}

impl WritePolicy {
    /// Loads defaults merged with optional `<root>/.tsugi.toml` and environment variables.
    pub fn load(root: &Path) -> Self {
        let mut policy = Self::default();
        if let Ok(text) = fs::read_to_string(root.join(".tsugi.toml")) {
            for raw in text.lines() {
                policy.apply_kv_line(raw);
            }
        }
        policy.apply_env();
        policy
    }

    fn apply_env(&mut self) {
        if let Some(val) = std::env::var("TSUGI_MAX_LINES")
            .ok()
            .and_then(|v| v.parse().ok())
        {
            self.max_lines = val;
        }
        if let Some(mode) = std::env::var("TSUGI_COUNT_LINES")
            .ok()
            .and_then(|v| LineCountMode::parse(&v).ok())
        {
            self.count_lines = mode;
        }
        if let Ok(exts) = std::env::var("TSUGI_LIMIT_EXT") {
            let parsed = split_csv(&exts);
            if !parsed.is_empty() {
                self.limit_exts = parsed;
            }
        }
    }

    fn apply_kv_line(&mut self, raw: &str) {
        let line = raw.split('#').next().unwrap_or("").trim();
        let Some((key, val)) = line.split_once('=') else {
            return;
        };
        let clean = val.trim().trim_matches('"').trim_matches('\'');
        match key.trim() {
            "max_lines" => self.max_lines = clean.parse().unwrap_or(self.max_lines),
            "test_max_lines" => {
                self.test_max_lines = clean.parse().unwrap_or(self.test_max_lines);
            }
            "count_lines" => {
                self.count_lines = LineCountMode::parse(clean).unwrap_or(self.count_lines);
            }
            "limit_ext" => {
                let parsed = split_csv(clean);
                if !parsed.is_empty() {
                    self.limit_exts = parsed;
                }
            }
            _ => {}
        }
    }

    /// Validates `content` for `path` against this policy.
    pub fn check_content(&self, path: &Path, content: &str) -> Result<(), String> {
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
        let matches_ext = self
            .limit_exts
            .iter()
            .any(|e| e == "all" || e.eq_ignore_ascii_case(ext));
        if !matches_ext {
            return Ok(());
        }
        let norm = path.to_string_lossy().replace('\\', "/");
        let is_test =
            norm.starts_with("tests/") || norm.contains("/tests/") || norm.ends_with("_tests.rs");
        let cap = if is_test {
            self.test_max_lines
        } else {
            self.max_lines
        };
        let count = count_lines_with_mode(content, self.count_lines);
        if count > cap {
            return Err(format!("{} exceeds {cap} lines", path.display()));
        }
        Ok(())
    }
}

fn split_csv(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Counts lines in `content` according to `mode`.
pub fn count_lines_with_mode(content: &str, mode: LineCountMode) -> usize {
    match mode {
        LineCountMode::All => content.lines().count(),
        LineCountMode::NonBlank => content.lines().filter(|l| !l.trim().is_empty()).count(),
        LineCountMode::Code => {
            let mut lexer = LexScanner::default();
            content
                .lines()
                .filter(|line| !lexer.strip_line(line).trim().is_empty())
                .count()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum LexState {
    #[default]
    Normal,
    BlockComment,
    RawString(usize),
}

/// Streaming line-by-line lexer masking `//`, `#`, `/* ... */`, `"..."`, and `r#"..."#`.
#[derive(Debug, Clone, Default)]
pub struct LexScanner {
    state: LexState,
}

impl LexScanner {
    /// Returns `line` with comments and string literal bodies replaced by spaces.
    pub fn strip_line(&mut self, line: &str) -> String {
        let bytes = line.as_bytes();
        let mut out = String::with_capacity(line.len());
        let mut i = 0usize;
        while let Some(next) = self.advance(line, bytes, i, &mut out) {
            i = next;
        }
        out
    }

    fn advance(&mut self, line: &str, bytes: &[u8], i: usize, out: &mut String) -> Option<usize> {
        if i >= bytes.len() {
            return None;
        }
        match self.state {
            LexState::BlockComment => Some(self.step_block(bytes, i, out)),
            LexState::RawString(hashes) => Some(self.step_raw(bytes, i, hashes, out)),
            LexState::Normal => self.step_normal(line, bytes, i, out),
        }
    }

    fn step_block(&mut self, bytes: &[u8], i: usize, out: &mut String) -> usize {
        if bytes[i..].starts_with(b"*/") {
            self.state = LexState::Normal;
            out.push_str("  ");
            return i + 2;
        }
        out.push(' ');
        i + 1
    }

    fn step_raw(&mut self, bytes: &[u8], i: usize, hashes: usize, out: &mut String) -> usize {
        if bytes[i] == b'"' && has_hashes(bytes, i + 1, hashes) {
            self.state = LexState::Normal;
            push_spaces(out, 1 + hashes);
            return i + 1 + hashes;
        }
        out.push(' ');
        i + 1
    }

    fn step_normal(
        &mut self,
        line: &str,
        bytes: &[u8],
        i: usize,
        out: &mut String,
    ) -> Option<usize> {
        if bytes[i..].starts_with(b"//") || (bytes[i] == b'#' && line[..i].trim().is_empty()) {
            return None;
        }
        if bytes[i..].starts_with(b"/*") {
            self.state = LexState::BlockComment;
            out.push_str("  ");
            return Some(i + 2);
        }
        if let Some((hashes, body_start)) = match_raw_string_start(bytes, i) {
            self.state = LexState::RawString(hashes);
            push_spaces(out, body_start - i);
            return Some(body_start);
        }
        if bytes[i] == b'"' {
            return Some(skip_quoted_string(bytes, i, out));
        }
        let ch = line[i..].chars().next()?;
        out.push(ch);
        Some(i + ch.len_utf8())
    }
}

fn push_spaces(out: &mut String, count: usize) {
    for _ in 0..count {
        out.push(' ');
    }
}

fn match_raw_string_start(bytes: &[u8], i: usize) -> Option<(usize, usize)> {
    let start = if bytes[i] == b'r' {
        i + 1
    } else if bytes[i..].starts_with(b"br") {
        i + 2
    } else {
        return None;
    };
    let hashes = bytes[start..].iter().take_while(|b| **b == b'#').count();
    let quote = start + hashes;
    (bytes.get(quote) == Some(&b'"')).then_some((hashes, quote + 1))
}

fn has_hashes(bytes: &[u8], from: usize, count: usize) -> bool {
    from + count <= bytes.len() && bytes[from..from + count].iter().all(|b| *b == b'#')
}

fn skip_quoted_string(bytes: &[u8], open: usize, out: &mut String) -> usize {
    out.push(' ');
    let mut i = open + 1;
    while i < bytes.len() {
        out.push(' ');
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            out.push(' ');
            i += 2;
            continue;
        }
        if bytes[i] == b'"' {
            return i + 1;
        }
        i += 1;
    }
    i
}
