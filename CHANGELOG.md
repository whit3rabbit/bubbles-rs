# Changelog

All notable changes to this project will be documented in this file.

## [Unreleased]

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
