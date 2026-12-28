// SPDX-License-Identifier: GPL-3.0-or-later
//! CLI integration tests for sigmaos-isosize.

use std::process::{Command, Output, Stdio};

fn bin() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_sigmaos-isosize"));
    c.env_clear().env("PATH", "/usr/bin:/bin");
    c
}

fn run(args: &[&str]) -> Output {
    bin().args(args).output().expect("spawn isosize")
}

/// Build a minimal ISO-9660-like image in a temp dir.
fn make_iso(dir: &std::path::Path, name: &str, nsecs: u32, ssize: u16) -> std::path::PathBuf {
    let mut buf = vec![0u8; 0x9000];
    buf[0x8000..0x8008].copy_from_slice(b"\x01CD001\x01\x00");
    buf[0x8050..0x8054].copy_from_slice(&nsecs.to_le_bytes());
    buf[0x8054..0x8058].copy_from_slice(&nsecs.to_be_bytes());
    buf[0x8080..0x8082].copy_from_slice(&ssize.to_le_bytes());
    buf[0x8082..0x8084].copy_from_slice(&ssize.to_be_bytes());
    let p = dir.join(name);
    std::fs::write(&p, &buf).unwrap();
    p
}

#[test]
fn reports_sector_bytes() {
    let dir = std::env::temp_dir().join(format!("isosize-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let iso = make_iso(&dir, "a.iso", 100, 2048);
    let out = run(&[iso.to_str().unwrap()]);
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "204800\n");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn sectors_flag_prints_counts() {
    let dir = std::env::temp_dir().join(format!("isosize-test2-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let iso = make_iso(&dir, "b.iso", 100, 2048);
    let out = run(&["-x", iso.to_str().unwrap()]);
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "sector count: 100, sector size: 2048\n"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn divisor_scales_output() {
    let dir = std::env::temp_dir().join(format!("isosize-test3-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let iso = make_iso(&dir, "c.iso", 100, 2048);
    let out = run(&["-d", "512", iso.to_str().unwrap()]);
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "400\n");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn divisor_equal_to_sector_size_prints_sectors() {
    let dir = std::env::temp_dir().join(format!("isosize-test4-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let iso = make_iso(&dir, "d.iso", 100, 2048);
    let out = run(&["-d", "2048", iso.to_str().unwrap()]);
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "100\n");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn multiple_files_prefix_names() {
    let dir = std::env::temp_dir().join(format!("isosize-test5-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let a = make_iso(&dir, "e1.iso", 10, 2048);
    let b = make_iso(&dir, "e2.iso", 20, 2048);
    let out = run(&[a.to_str().unwrap(), b.to_str().unwrap()]);
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("e1.iso: 20480"));
    assert!(s.contains("e2.iso: 40960"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn no_operands_fails() {
    let out = run(&[]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("no device specified"));
}

#[test]
fn nonexistent_file_exit_32() {
    let out = run(&["/nonexistent-iso-xyz"]);
    assert_eq!(out.status.code(), Some(32));
}

#[test]
fn mixed_results_exit_64() {
    let dir = std::env::temp_dir().join(format!("isosize-test6-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let iso = make_iso(&dir, "f.iso", 10, 2048);
    let out = run(&[iso.to_str().unwrap(), "/nonexistent-iso-xyz"]);
    assert_eq!(out.status.code(), Some(64));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn bad_divisor_fails() {
    let out = run(&["-d", "xyz", "/dev/null"]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("invalid divisor argument"));
}

#[test]
fn help_and_version_exit_zero() {
    for flag in ["--help", "-h", "--version", "-V"] {
        let out = run(&[flag]);
        assert!(out.status.success(), "{flag} should succeed");
    }
}

#[test]
fn unknown_option_fails() {
    let out = run(&["--bogus"]);
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn non_iso_warns_but_parses() {
    // /dev/null: pread returns 0 -> warning + read error, rc 32
    let out = run(&["/dev/null"]);
    assert_eq!(out.status.code(), Some(32));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("might not be an ISO filesystem"));
    assert!(err.contains("read error on /dev/null"));
}

#[test]
fn stdout_write_error_reported() {
    // /dev/full: printf buffers, close_stdout catches ENOSPC
    let mut c = bin();
    let dir = std::env::temp_dir().join(format!("isosize-test7-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let iso = make_iso(&dir, "g.iso", 10, 2048);
    let full = std::fs::File::open("/dev/full").unwrap();
    c.args([iso.to_str().unwrap()])
        .stdout(Stdio::from(full))
        .stderr(Stdio::piped());
    let out = c.output().expect("spawn");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("write error"));
    std::fs::remove_dir_all(&dir).ok();
}
