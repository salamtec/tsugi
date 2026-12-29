# tsugi

Deterministic, AST-aware multi-language code inspector and atomic batch patching engine written in Rust (`MIT`).

## Features

- **Zero-line-count & line-counted batch DSLs (`pb2`, `pb1`):** Atomic multi-file edits (`R <<`, `R* <<`, `W <<`) with full transactional rollback on failure.
- **AST-aware inspection (`inspect`, `map`, `grep`):** Powered by `tree-sitter` for Rust, Python, TypeScript, JavaScript, Go, C, and C++ (`Type::method` lookup, low-token signature skeletons, enclosing AST context).
- **Atomic snapshots (`undo`):** Automatic pre-commit snapshots stored in `~/.cache/tsugi/history` for instant rollback.
- **Shell completions (`completions`):** Built-in shell completions for `bash`, `zsh`, `fish`, and `powershell`.

## Quick Start

```bash
cargo install --path .

tsugi map src/
tsugi inspect src/lib.rs:BufferedEngine::commit
tsugi grep "PatchOp" src/ --ext rs
```

## Benchmarks

Median cold-process CLI timings across 10 runs (after 1 warmup run, installed binary on Linux x86_64):

| Target | `map` | `grep` | `inspect` |
| --- | --- | --- | --- |
| `tsugi/src` (Rust) | 21.10 ms | 2.33 ms | 5.98 ms |
| `tsugi-pro/src` (Rust) | 22.42 ms | 2.61 ms | 5.18 ms |
| `grun/scripts` (Python) | 94.00 ms | 3.49 ms | 7.28 ms |

## Ecosystem

- **[grun](https://github.com)** — Local deterministic execution runner & guard loop for LLM workflows.
- **tsugi-pro** — Commercial superset adding cross-file AST symbol `move`, comment/string-aware `rename`, `clean-imports`, `B <symbol> <<` body replacement, and warm `rust-analyzer` / `pyright` LSP daemon integration.

## License

MIT — see [LICENSE](LICENSE).
