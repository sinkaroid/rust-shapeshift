# AGENTS.md

Repository instructions for agents working in `rust-shapeshift`.

## Architecture

- `src/main.rs` — Rust CLI (`init`, `install`, `list`, `audit`, `mcp`) embedding `skills/rust-shapeshift/` via `include_dir!`.
- `src/mcp/` — Stdio JSON-RPC MCP server (`mod.rs`, `protocol.rs`) and tool modules (`src/mcp/tools/`).
- `src/bin/chore_release.rs` — Dev release bumper (`cargo chore-release [--dry-run]`); `.cargo/` is excluded from npm via `.npmignore`.
- `skills/rust-shapeshift/` — Tracked skill source (`SKILL.md` and 59 `resources/*.md` guides).
- `.agents/` — Gitignored local skill copy; mirror `skills/rust-shapeshift/` into `.agents/skills/rust-shapeshift/`.
- `bin/rust-shapeshift.js` — Node wrapper invoking the compiled Rust binary (`rust-shapeshift` / `rust-shapeshift mcp`).

## Conventions

1. **Plan First**: Propose a brief plan before non-trivial refactors or multi-file behavior changes; apply direct, scoped requests immediately.
2. **Scoped Searches**: Always pass explicit paths to `rg` (e.g., `rg -n "pattern" src skills Cargo.toml`) so searches never stall on `target/` or stdin.
3. **No Runtime Panics (Anti-Slop)**: `src/main.rs` enforces `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks, clippy::indexing_slicing, clippy::string_slice))]`. Handle errors and slices explicitly outside `#[cfg(test)]`.
4. **Skill & Reference Parity**: Keep `skills/rust-shapeshift/resources/*.md`, `REFERENCES` in `src/main.rs`, and `.agents/skills/rust-shapeshift/` aligned. Include a `## Trade-Offs: Pros, Cons & When to Skip` section in resource guides.
5. **MCP Tool Parity**: Keep tool schemas and dispatch in `src/mcp/tools/mod.rs` synchronized with `src/mcp/tools/*.rs`, `SKILL.md`, and `README.md` (`Available MCP Tools`).
6. **Version Alignment**: Use `cargo chore-release [--dry-run]` (or update manually) to keep versions matched across `Cargo.toml`, `Cargo.lock`, `package.json`, `skills/rust-shapeshift/SKILL.md`, and `.agents/skills/rust-shapeshift/SKILL.md`.

## Verification

- `cargo fmt --check`
- `cargo clippy --all-targets -- -D warnings`
- `cargo test` (includes `REFERENCES` parity and MCP JSON-RPC tests)
- `cargo build --release` and `node bin/rust-shapeshift.js --version` (or `node bin/rust-shapeshift.js mcp` when modifying CLI, MCP, or embedded skill files)
