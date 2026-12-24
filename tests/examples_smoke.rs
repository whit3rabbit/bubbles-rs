#![cfg(unix)]

//! PTY smoke test for standalone examples (`examples/filepicker` and `examples/list-default`).
//!
//! Run with:
//! ```bash
//! cargo build --manifest-path examples/filepicker/Cargo.toml --config 'patch.crates-io.bubbletea-rs.path="../bubbletea-rs"'
//! cargo build --manifest-path examples/list-default/Cargo.toml --config 'patch.crates-io.bubbletea-rs.path="../bubbletea-rs"'
//! cargo test --test examples_smoke --config 'patch.crates-io.bubbletea-rs.path="../bubbletea-rs"' -- --ignored --nocapture
//! ```
//!
//! Writes rendered 80x24 screens, exit status, and formatting checks to
//! `target/example-smoke-report.txt`.

use std::fmt::Write as _;
use std::io::Read;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const COLS: usize = 80;
const ROWS: usize = 24;

struct ExampleSpec {
    name: &'static str,
    rel_bin: &'static str,
    expected_header: &'static str,
    check_no_glued_perms: bool,
    quit_keys: &'static [&'static [u8]],
}

const EXAMPLES: &[ExampleSpec] = &[
    ExampleSpec {
        name: "filepicker",
        rel_bin: "examples/filepicker/target/debug/filepicker",
        expected_header: "Pick a file:",
        check_no_glued_perms: true,
        quit_keys: &[b"q", b"\x1b", b"\x03"],
    },
    ExampleSpec {
        name: "list-default",
        rel_bin: "examples/list-default/target/debug/list-default",
        expected_header: "My Fave Things",
        check_no_glued_perms: false,
        quit_keys: &[b"q", b"\x03"],
    },
];

struct Screen {
    cells: Vec<Vec<char>>,
    row: usize,
    col: usize,
    saved: (usize, usize),
    alt_active: bool,
    main_cells: Vec<Vec<char>>,
    main_cursor: (usize, usize),
}

impl Screen {
    fn new() -> Self {
        Self {
            cells: vec![vec![' '; COLS]; ROWS],
            row: 0,
            col: 0,
            saved: (0, 0),
            alt_active: false,
            main_cells: vec![vec![' '; COLS]; ROWS],
            main_cursor: (0, 0),
        }
    }

    fn clear_all(&mut self) {
        for r in &mut self.cells {
            r.fill(' ');
        }
    }

    fn clear_line_from(&mut self, row: usize, col: usize) {
        if row < ROWS {
            self.cells[row].iter_mut().skip(col).for_each(|c| *c = ' ');
        }
    }

    fn newline(&mut self) {
        if self.row + 1 < ROWS {
            self.row += 1;
        } else {
            self.cells.remove(0);
            self.cells.push(vec![' '; COLS]);
        }
    }

    fn feed(&mut self, raw: &[u8]) {
        let text = String::from_utf8_lossy(raw);
        let bytes = text.as_bytes();
        let mut i = 0;
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        while i < chars.len() {
            let (_byte_idx, ch) = chars[i];
            match ch {
                '\r' => {
                    self.col = 0;
                    i += 1;
                }
                '\n' => {
                    self.newline();
                    i += 1;
                }
                '\x08' => {
                    self.col = self.col.saturating_sub(1);
                    i += 1;
                }
                '\t' => {
                    let next = (self.col / 8 + 1) * 8;
                    self.col = next.min(COLS - 1);
                    i += 1;
                }
                '\x1b' => {
                    i += 1;
                    if i >= chars.len() {
                        break;
                    }
                    match chars[i].1 {
                        '7' => {
                            self.saved = (self.row, self.col);
                            i += 1;
                        }
                        '8' => {
                            self.row = self.saved.0.min(ROWS - 1);
                            self.col = self.saved.1.min(COLS - 1);
                            i += 1;
                        }
                        '[' => {
                            i += 1;
                            let start_byte = if i < chars.len() {
                                chars[i].0
                            } else {
                                bytes.len()
                            };
                            let mut end_byte = bytes.len();
                            let mut cmd = '\0';
                            while i < chars.len() {
                                let (b, c) = chars[i];
                                if ('@'..='~').contains(&c) {
                                    end_byte = b;
                                    cmd = c;
                                    i += 1;
                                    break;
                                }
                                i += 1;
                            }
                            let params = std::str::from_utf8(&bytes[start_byte..end_byte])
                                .unwrap_or_default();
                            self.csi(params, cmd);
                        }
                        ']' => {
                            i += 1;
                            while i < chars.len() {
                                if chars[i].1 == '\x07' {
                                    i += 1;
                                    break;
                                }
                                if chars[i].1 == '\x1b'
                                    && i + 1 < chars.len()
                                    && chars[i + 1].1 == '\\'
                                {
                                    i += 2;
                                    break;
                                }
                                i += 1;
                            }
                        }
                        _ => {
                            i += 1;
                        }
                    }
                }
                c if c.is_control() => {
                    i += 1;
                }
                c => {
                    if self.col >= COLS {
                        self.col = 0;
                        self.newline();
                    }
                    self.cells[self.row][self.col] = c;
                    self.col += 1;
                    i += 1;
                }
            }
        }
    }

    fn csi(&mut self, params: &str, cmd: char) {
        let parse_nums = |p: &str| -> Vec<usize> {
            let p = p.trim_start_matches(['?', '>', '=']);
            if p.is_empty() {
                return Vec::new();
            }
            p.split(';')
                .map(|s| s.parse::<usize>().unwrap_or(0))
                .collect()
        };
        let nums = parse_nums(params);
        match cmd {
            'H' | 'f' => {
                let r = nums.first().copied().unwrap_or(1).max(1) - 1;
                let c = nums.get(1).copied().unwrap_or(1).max(1) - 1;
                self.row = r.min(ROWS - 1);
                self.col = c.min(COLS - 1);
            }
            'G' => {
                let c = nums.first().copied().unwrap_or(1).max(1) - 1;
                self.col = c.min(COLS - 1);
            }
            'A' => {
                self.row = self
                    .row
                    .saturating_sub(nums.first().copied().unwrap_or(1).max(1))
            }
            'B' => {
                self.row = (self.row + nums.first().copied().unwrap_or(1).max(1))
                    .min(ROWS.saturating_sub(1))
            }
            'C' => {
                self.col = (self.col + nums.first().copied().unwrap_or(1).max(1))
                    .min(COLS.saturating_sub(1))
            }
            'D' => {
                self.col = self
                    .col
                    .saturating_sub(nums.first().copied().unwrap_or(1).max(1))
            }
            'J' => match nums.first().copied().unwrap_or(0) {
                2 | 3 => self.clear_all(),
                0 => {
                    self.clear_line_from(self.row, self.col);
                    for r in (self.row + 1)..ROWS {
                        self.cells[r].fill(' ');
                    }
                }
                1 => {
                    for r in 0..self.row {
                        self.cells[r].fill(' ');
                    }
                    for c in 0..=self.col.min(COLS - 1) {
                        self.cells[self.row][c] = ' ';
                    }
                }
                _ => {}
            },
            'K' => match nums.first().copied().unwrap_or(0) {
                2 => self.clear_line_from(self.row, 0),
                1 => {
                    for c in 0..=self.col.min(COLS - 1) {
                        self.cells[self.row][c] = ' ';
                    }
                }
                _ => self.clear_line_from(self.row, self.col),
            },
            'h' if params == "?1049" || params == "?47" || params == "?1047" => {
                if !self.alt_active {
                    self.main_cursor = (self.row, self.col);
                    std::mem::swap(&mut self.cells, &mut self.main_cells);
                    self.clear_all();
                    self.row = 0;
                    self.col = 0;
                    self.alt_active = true;
                }
            }
            'l' if (params == "?1049" || params == "?47" || params == "?1047")
                && self.alt_active =>
            {
                std::mem::swap(&mut self.cells, &mut self.main_cells);
                self.row = self.main_cursor.0;
                self.col = self.main_cursor.1;
                self.alt_active = false;
            }
            _ => {}
        }
    }

    fn render_trimmed(&self) -> String {
        let mut lines: Vec<String> = self
            .cells
            .iter()
            .map(|r| r.iter().collect::<String>().trim_end().to_string())
            .collect();
        while lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop();
        }
        lines.join("\n")
    }
}

fn open_pty() -> (OwnedFd, OwnedFd) {
    let size = libc::winsize {
        ws_row: ROWS as u16,
        ws_col: COLS as u16,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let (mut master, mut slave) = (0, 0);
    // SAFETY: out-pointers are valid and returned fds are freshly owned.
    unsafe {
        let ok = libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &size as *const _ as *mut _,
        );
        assert_eq!(ok, 0, "openpty failed");
        (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave))
    }
}

fn write_pty(fd: i32, bytes: &[u8]) {
    // SAFETY: fd is a valid open PTY master descriptor for the duration of this call.
    unsafe {
        let _ = libc::write(fd, bytes.as_ptr() as *const _, bytes.len());
    }
}

fn wait_exit(child: &mut Child, timeout: Duration) -> Option<std::process::ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Some(status);
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn has_glued_permission_and_size(screen: &str) -> bool {
    for line in screen.lines() {
        let bytes = line.as_bytes();
        for w in bytes.windows(11) {
            let is_perm_start = matches!(w[0], b'd' | b'-' | b'l' | b'b' | b'c' | b'p' | b's');
            let is_perm_body = w[1..10]
                .iter()
                .all(|&b| matches!(b, b'r' | b'w' | b'x' | b'-'));
            if is_perm_start && is_perm_body && w[10].is_ascii_digit() {
                return true;
            }
        }
    }
    false
}

struct RunOutcome {
    exit_code: Option<i32>,
    hung: bool,
    raw: Vec<u8>,
    snapshot_screen: String,
    final_screen: String,
    warnings: Vec<String>,
    errors: Vec<String>,
}

fn run_example(spec: &ExampleSpec, manifest_dir: &Path) -> RunOutcome {
    let bin_path = manifest_dir.join(spec.rel_bin);
    assert!(
        bin_path.exists(),
        "missing binary {} (build the example first)",
        bin_path.display()
    );

    let (master, slave) = open_pty();
    let master_fd = master.as_raw_fd();

    let mut cmd = Command::new(&bin_path);
    cmd.env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor")
        .stdout(slave.try_clone().unwrap())
        .stderr(slave.try_clone().unwrap())
        .stdin(slave);

    // SAFETY: setsid/TIOCSCTTY are async-signal-safe and give the child its own controlling PTY.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            libc::ioctl(0, libc::TIOCSCTTY as _, 0);
            Ok(())
        });
    }

    let mut child = cmd.spawn().expect("failed to spawn example");
    drop(cmd);

    let collected = Arc::new(Mutex::new(Vec::<u8>::new()));
    let collected_reader = Arc::clone(&collected);
    let reader = std::thread::spawn(move || {
        let mut f = std::fs::File::from(master);
        let mut buf = [0u8; 4096];
        loop {
            match f.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    collected_reader
                        .lock()
                        .unwrap()
                        .extend_from_slice(&buf[..n]);
                }
                Err(_) => break,
            }
        }
    });

    let mut exited = wait_exit(&mut child, Duration::from_millis(500));

    // Exercise navigation keys (`j`, `k`) before snapshotting
    if exited.is_none() {
        write_pty(master_fd, b"j");
        std::thread::sleep(Duration::from_millis(120));
        write_pty(master_fd, b"k");
        std::thread::sleep(Duration::from_millis(120));
    }

    let snapshot_bytes = collected.lock().unwrap().clone();
    let mut snap_screen = Screen::new();
    snap_screen.feed(&snapshot_bytes);
    let snapshot_screen = snap_screen.render_trimmed();

    let mut hung = false;
    if exited.is_none() {
        for seq in spec.quit_keys {
            write_pty(master_fd, seq);
            exited = wait_exit(&mut child, Duration::from_millis(350));
            if exited.is_some() {
                break;
            }
        }
    }

    if exited.is_none() {
        hung = true;
        // SAFETY: kill() with child pid is safe.
        unsafe {
            libc::kill(child.id() as libc::pid_t, libc::SIGTERM);
        }
        exited = wait_exit(&mut child, Duration::from_millis(500));
        if exited.is_none() {
            let _ = child.kill();
            exited = child.wait().ok();
        }
    }

    let _ = reader.join();

    let raw = collected.lock().unwrap().clone();
    let mut final_scr = Screen::new();
    final_scr.feed(&raw);
    let final_screen = final_scr.render_trimmed();

    let exit_code = exited.and_then(|s| s.code());
    let raw_str = String::from_utf8_lossy(&raw);

    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    if hung {
        errors.push("HUNG: did not exit on quit keys (required SIGTERM)".to_string());
    }
    if raw_str.contains("panicked at") || raw_str.contains("stack backtrace") {
        errors.push("PANIC detected in output".to_string());
    }
    if let Some(code) = exit_code {
        if code != 0 && code != 130 {
            errors.push(format!("unexpected exit code {code}"));
        }
    }

    let visible = if snapshot_screen.trim().is_empty() {
        &final_screen
    } else {
        &snapshot_screen
    };
    if visible.trim().is_empty() {
        errors.push("empty visible output".to_string());
    }
    if !visible.contains(spec.expected_header) {
        errors.push(format!(
            "missing expected header {:?}",
            spec.expected_header
        ));
    }
    if spec.check_no_glued_perms && has_glued_permission_and_size(visible) {
        errors.push("found permission string immediately followed by file size digit".to_string());
    }

    if let Some(pos) = raw.windows(2).position(|w| w == b"\x1b[") {
        let tail = &raw[pos..];
        let bare_lfs = tail
            .iter()
            .enumerate()
            .filter(|&(idx, &b)| b == b'\n' && (idx == 0 || tail[idx - 1] != b'\r'))
            .count();
        if bare_lfs > 0 {
            warnings.push(format!(
                "{bare_lfs} bare LF (missing CR) byte(s) after ANSI escape"
            ));
        }
    }

    RunOutcome {
        exit_code,
        hung,
        raw,
        snapshot_screen,
        final_screen,
        warnings,
        errors,
    }
}

#[test]
#[ignore = "requires built example binaries: build examples/filepicker and examples/list-default first"]
fn smoke_test_all_examples() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let report_path = manifest_dir.join("target/example-smoke-report.txt");
    let _ = std::fs::create_dir_all(manifest_dir.join("target"));

    let mut report = String::new();
    let mut failed = Vec::new();
    let mut warned = Vec::new();

    for spec in EXAMPLES {
        let outcome = run_example(spec, &manifest_dir);
        let status = if !outcome.errors.is_empty() {
            failed.push((spec.name, outcome.errors.clone()));
            "FAIL"
        } else if !outcome.warnings.is_empty() {
            warned.push((spec.name, outcome.warnings.clone()));
            "WARN"
        } else {
            "PASS"
        };

        let line = format!(
            "[{status}] {:<20} exit={:?} bytes={} hung={}",
            spec.name,
            outcome.exit_code,
            outcome.raw.len(),
            outcome.hung
        );
        println!("{line}");
        if !outcome.errors.is_empty() {
            println!("       ERRORS: {}", outcome.errors.join("; "));
        }
        if !outcome.warnings.is_empty() {
            println!("       WARNS:  {}", outcome.warnings.join("; "));
        }

        let _ = writeln!(
            report,
            "============================================================"
        );
        let _ = writeln!(report, "{line}");
        if !outcome.errors.is_empty() {
            let _ = writeln!(report, "ERRORS: {}", outcome.errors.join("; "));
        }
        if !outcome.warnings.is_empty() {
            let _ = writeln!(report, "WARNS:  {}", outcome.warnings.join("; "));
        }
        let _ = writeln!(report, "--- SNAPSHOT (before quit) ---");
        let _ = writeln!(report, "{}", outcome.snapshot_screen);
        if outcome.final_screen != outcome.snapshot_screen {
            let _ = writeln!(report, "--- FINAL SCREEN (after quit) ---");
            let _ = writeln!(report, "{}", outcome.final_screen);
        }
        let _ = writeln!(report);
    }

    let summary = format!(
        "\nSummary: {} total, {} passed, {} warned, {} failed\nReport: {}\n",
        EXAMPLES.len(),
        EXAMPLES.len() - failed.len() - warned.len(),
        warned.len(),
        failed.len(),
        report_path.display()
    );
    println!("{summary}");
    report.push_str(&summary);
    std::fs::write(&report_path, report).expect("write smoke report");

    assert!(failed.is_empty(), "examples failed smoke test: {failed:#?}");
}
