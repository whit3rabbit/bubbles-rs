# Releasing

`bubbletea-widgets` is released last, after `lipgloss-rs` and `bubbletea-rs`. The
full procedure, including what to do when a release fails, is in
[bubbletea-rs/docs/release.md](https://github.com/whit3rabbit/bubbletea-rs/blob/main/docs/release.md).

For this repository:

1. If `bubbletea-rs` or `lipgloss-extras` has a new minor version, wait until it is
   on crates.io. This crate cannot be published before it:

   ```bash
   curl -s https://index.crates.io/bu/bb/bubbletea-rs | tail -1 | grep -o '"vers":"[^"]*"'
   ```

2. Move the `[Unreleased]` entries in `CHANGELOG.md` under the new version and
   date, and update the versions in:
   - `Cargo.toml`: `version` and the `bubbletea-rs` requirement
   - `README.md` and `docs/API.md`: install blocks
   - `src/lib.rs`: quick start
   - `examples/*/Cargo.toml`
3. Run `cargo update`, then:

   ```bash
   cargo fmt --all -- --check
   NO_COLOR=1 cargo test --no-default-features
   cargo publish --dry-run --allow-dirty
   ```

   CI only runs when started by hand: `gh workflow run CI`.
4. Commit, then push `main` and the tag. The tag publishes the crate, which
   cannot be undone:

   ```bash
   git tag vX.Y.Z
   git push origin main
   git push origin vX.Y.Z
   ```

5. Move the examples in `bubbletea-rs` to the new version (step 3 of the full
   procedure).
