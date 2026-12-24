# AGENTS.md

This file provides guidance to coding agents when working with code in this repository.

## Project Overview

`bubbletea-widgets` (repository name `bubbles-rs`) is a Rust port of Charmbracelet's Go [`bubbles`](https://github.com/charmbracelet/bubbles) library, providing reusable TUI components for [`bubbletea-rs`](https://github.com/whit3rabbit/bubbletea-rs).

## Build and Development Commands

When developing against an unreleased local checkout of `../bubbletea-rs`, pass:

```bash
--config 'patch.crates-io.bubbletea-rs.path="../bubbletea-rs"'
```

(Never commit a local `path` dependency override or unpublished version requirement to `Cargo.toml`.)

### Building & Checking

```bash
cargo check --all-targets --no-default-features
cargo check --all-targets --all-features
cargo clippy --all-targets --no-default-features -- -D warnings
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --all -- --check
```

### Testing

```bash
COLORTERM=truecolor TERM=xterm-256color cargo test --no-default-features
COLORTERM=truecolor TERM=xterm-256color cargo test --all-features
cargo test --doc --all-features
cargo test <module_name>
```

> Note: `default = []`; `clipboard-support` is opt-in (`--features clipboard-support`).
> `test_gradient_first_last_colors_match` requires truecolor support (`COLORTERM=truecolor TERM=xterm-256color`).

### Examples (Standalone Crates)

Examples live in `examples/` as standalone crates (not in a root `[workspace]`):

- `examples/filepicker`
- `examples/list-default`

Build and run them with `--manifest-path`:

```bash
cargo run --manifest-path examples/filepicker/Cargo.toml
cargo run --manifest-path examples/list-default/Cargo.toml
```

(With unreleased local `bubbletea-rs`, pass `--config 'patch.crates-io.bubbletea-rs.path="../bubbletea-rs"'` when running from the repo root.)

## TUI Testing (`tui-testing-mcp`)

This repository configures the `tui-test` MCP server in `.mcp.json` using `npx -y tui-testing-mcp` and defines `bubbletea-widgets`, `filepicker`, and `list-default` targets in `tui-test.config.json`.

- **Use `buffer` mode** for full-screen TUIs (`filepicker`, `list-default`), layout/alignment checks, cursor movement, and screen-state assertions (`wait_for_screen_stability`, `capture_screen`, `assert_contains`, `send_keys`, `close_session(captureArtifacts=true)`).
- **Use `launch_tui(target="filepicker", cwd="...", mode="buffer", cols=80, rows=24)`** (same for `"list-default"`).
- **Running the PTY example smoke test:**
  ```bash
  cargo build --manifest-path examples/filepicker/Cargo.toml
  cargo build --manifest-path examples/list-default/Cargo.toml
  cargo test --test examples_smoke -- --ignored --nocapture
  ```
  Writes rendered 80×24 screens and formatting checks to `target/example-smoke-report.txt`.

## Architecture

### Component System

Components implement the `Component` trait (defined in `src/lib.rs`) for focus management:
- `focus()` - Mark focused and return an optional command (e.g., cursor blink)
- `blur()` - Mark blurred
- `focused()` - Return current focus state

### Module Structure

- Core: `cursor`, `viewport`, `key`
- Input: `textinput`, `textarea`, `filepicker`
- Display: `spinner`, `progress`, `list`, `table`, `help`
- Utility: `paginator`, `stopwatch`, `timer`

### Conventions

- Import `KeyCode` and `KeyModifiers` from `bubbletea_rs` (do not add a direct `crossterm` dependency).
- Use `bubbletea_rs::msg()` / `bubbletea_rs::cmd()` for immediate commands instead of `tick(Duration::from_nanos(1), ...)`.
- Use `std::sync::LazyLock` instead of `once_cell`.
- Use `lipgloss-extras` with `default-features = false, features = ["tables"]` unless another extra is actually needed.

## Long-Running Memory & Gotchas

- **Bound memoization caches**: `textarea::memoization::MemoizedWrap` wraps `MemoCache`, which enforces capacity via O(1) amortized lazy-deletion LRU and guards `capacity == 0`. Never replace it with an unbounded `HashMap`, because every edit and terminal resize generates new keys.
- **Cap navigation stacks**: `filepicker::Stack` uses a `VecDeque` capped at `MAX_NAV_STACK_DEPTH = 1024` so navigating symlink cycles cannot grow history indefinitely.
- **Use single-shot `tick()` in widgets**: `cursor`, `spinner`, `timer`, `stopwatch`, and `progress` re-arm single-shot `tick()` commands and filter stale ticks via `id` + 64-bit `tag`. Do not call `every()` on repeated updates.
- **Opt-in clipboard (`arboard`)**: `default = []`; `clipboard-support` pulls in `arboard` with `default-features = false` (replacing unmaintained `clipboard 0.5` / vulnerable `xcb 0.8.2`).

## Releasing

Read `docs/release.md` before bumping a version. The full procedure is in `../bubbletea-rs/docs/release.md`.

- `bubbletea-rs` goes first. Do not commit or publish a requirement on a version that is not on crates.io yet.
- A minor bump of `bubbletea-rs` needs a minor bump here, since the public API uses its types.
- Pushing a `v*` tag publishes to crates.io, which cannot be undone.
- After a release, move `examples/*/Cargo.toml` in `../bubbletea-rs` to the new version.
- Every user-visible change goes under `[Unreleased]` in `CHANGELOG.md`.
