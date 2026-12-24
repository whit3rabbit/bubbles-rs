# Changelog

All notable changes to this project will be documented in this file.

## [Unreleased]

## [0.3.0] - 2026-12-24

### Changed
- Requires `bubbletea-rs` 0.2
- Reduced normal dependencies by removing unused `crossterm`, `once_cell`, `unicode-segmentation`, `strip-ansi-escapes`, and `libc` direct dependencies
- Switched `lipgloss-extras` to `0.1.3` with `default-features = false, features = ["tables"]`
- Made `clipboard-support` opt-in (`default = []`) and replaced unmaintained `clipboard 0.5` (which pulled in vulnerable `xcb 0.8.2`, `RUSTSEC-2021-0019` / `RUSTSEC-2022-0056`) with `arboard 3.7` (`default-features = false`)
- Replaced `once_cell::sync::Lazy` with `std::sync::LazyLock` in `spinner`
- Replaced `crossterm::event::{KeyCode, KeyModifiers}` imports and doctests with `bubbletea_rs::{KeyCode, KeyModifiers}`
- Replaced immediate `tick(Duration::from_nanos(1))` / `tick(Duration::from_millis(0))` / `tick(Duration::from_millis(1))` hacks with `bubbletea_rs::msg()` / `bubbletea_rs::cmd()` across `cursor`, `timer`, `stopwatch`, `filepicker`, `textinput`, and `textarea`
- Narrowed `dev-dependencies` `tokio` features to `["rt", "macros", "sync", "time"]` and moved `libc` to Unix `dev-dependencies`
- Updated `examples/filepicker` and `examples/list-default` to drop unused dependencies, use `bubbletea_rs` key types, avoid obsolete `InitRenderMsg`/`crossterm::terminal::size()`, and keep the `filepicker` header visible at 80×24
- Replaced stale `CLAUDE.md` with `AGENTS.md`, added `.mcp.json` and `tui-test.config.json` for `tui-testing-mcp`, and added `tests/examples_smoke.rs` PTY smoke tests

### Fixed
- `filepicker`: added space separation between permissions and right-aligned file sizes on both selected and non-selected rows, and right-aligned `Styles::file_size` to match its documentation
- `filepicker`: `read_dir_cmd()` now respects `show_hidden` (and uses cross-platform `is_hidden()`)
- `filepicker` example: configured `current_directory` before scheduling a single `read_dir_cmd()` instead of racing CWD and `HOME` reads
- `textarea`: prevented potential `usize` underflow when pasting beyond `MAX_LINES`
- `textarea`: fixed unbounded memory leak in `MemoizedWrap` by backing it with a capacity-enforcing O(1) amortized LRU `MemoCache` (including `capacity == 0` guard and queue compaction)
- `filepicker`: bounded internal navigation history stacks (`MAX_NAV_STACK_DEPTH = 1024`) to prevent unbounded growth on symlink cycles
- `table`: called `LGTable::render()` instead of `to_string()` so boxed style closures are preserved and table data is not cloned on render
- Cleared all clippy warnings across `list`, `textarea`, and `timer`

## [0.2.0] - 2026-12-23

### Changed
- Requires `bubbletea-rs` 0.1
- `progress`: bars no longer bounce by default, and `with_spring_options()` values move as they do in Go. A damping of 1.5, for example, now approaches slowly instead of bouncing

### Fixed
- `progress`: bars overshooting their target. A default bar sent to 50% peaked at 84% first
- `progress`: NaN, such as 0 out of 0, showing `NaN%` for good and requesting frames forever. It now counts as 0
- `progress`: bars not moving when `set_percent()` is called about every 17ms or faster

## [0.1.12] - 2025-11-22

### Changed
- Requires `bubbletea-rs` 0.0.9 and `lipgloss-extras` 0.1.1

## [0.1.11] - 2025-08-16

### Changed
- Requires `bubbletea-rs` 0.0.7 and `lipgloss-extras` 0.1.0

## [0.1.10] - 2025-08-13

### Added
- `filepicker`: `read_dir()` and `read_dir_cmd()`

### Changed
- `list`: top padding above the pagination, as in Go

## [0.1.9] - 2025-08-11

### Added
- `list`: `set_size()`, with width and height accessors

### Fixed
- `list`: items per page and the number of pagination dots, which did not match Go

For older versions, see the [releases on GitHub](https://github.com/whit3rabbit/bubbles-rs/releases).
