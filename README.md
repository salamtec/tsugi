# tsugi

Deterministic, AST-aware multi-language code inspector and atomic batch patching engine written in Rust (`MIT`).

## Features

- **Zero-line-count & line-counted batch DSLs (`pb2`, `pb1`):** Atomic multi-file edits (`R <<`, `R* <<`, `W <<`) with full transactional rollback on failure.
- **AST-aware inspection (`inspect`, `map`, `grep`):** Powered by `tree-sitter` for Rust, Python, TypeScript, and JavaScript (`Type::method` lookup, low-token signature skeletons, enclosing AST context).
- **Atomic snapshots (`undo`):** Automatic pre-commit snapshots stored in `~/.cache/tsugi/history` for instant rollback.
- **Agent-ready interfaces (`mcp`, `completions`):** Built-in JSON-RPC 2.0 stdio server and shell completions for `bash`, `zsh`, `fish`, and `powershell`.

## Quick Start

```bash
cargo install --path .

tsugi map src/
tsugi inspect src/lib.rs:BufferedEngine::commit
tsugi grep "PatchOp" src/ --ext rs
```

## Ecosystem

- **[grun](https://github.com)** — Local deterministic execution runner & guard loop for LLM workflows.
- **tsugi-pro** — Commercial superset adding cross-file AST symbol `move`, comment/string-aware `rename`, `clean-imports`, `B <symbol> <<` body replacement, and warm `rust-analyzer` / `pyright` LSP daemon integration.

## License

MIT — see [LICENSE](LICENSE).
