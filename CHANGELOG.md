# Changelog

## [0.2.1] - 2026-12-30

### Changed
- Restricted packaged `.crate` contents with an explicit `package.include` allowlist and dropped `package.exclude`.

## [0.2.0] - 2026-12-30

### Changed
- Reorganized crate sources into native domain module trees without `#[path]` attributes.
- Replaced intermediate string-based CLI argument bridges with typed structs and `BatchMode`.
- Propagated non-`NotFound` file read errors and removed production `.unwrap()` calls.

## [0.1.0] - 2026-12-29

### Added
- Batch patching DSLs (`pb2` and `pb1`) with buffered execution and full transactional rollback on failure.
- Tree-sitter AST inspection (`map`, `inspect`, `grep`) for Rust, Python, TypeScript, and JavaScript (plus optional `lang-go`, `lang-c`, `lang-cpp` features).
- Pre-commit snapshot history and `undo` restoration.
- Shell completions for `bash`, `zsh`, `fish`, and `powershell`.
- Declared MSRV `1.82` and MIT license.
