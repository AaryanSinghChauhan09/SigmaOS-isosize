// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-isosize engine — a faithful port of util-linux 2.41.3
//! `disk-utils/isosize.c`.
//!
//! Reads ISO-9660 primary volume descriptor fields at fixed offsets
//! (0x8000 magic, 0x8050 volume space size both-endian, 0x8080 logical
//! block size both-endian) with the same `pread` semantics, including
//! the `is_iso` quirk: anything that is not exactly `\x01CD001\x01\0`
//! at 0x8000 (or cannot be read) triggers the "might not be an ISO
//! filesystem" warning.

#![warn(missing_docs)]

use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::OnceLock;

static PROG: OnceLock<String> = OnceLock::new();

/// Persistent errno mirror: C's `errno` is process-global and is *not*
/// cleared by successful calls, so a failure on one operand can leak
/// its strerror suffix into a later operand's `read error` warning.
static ERRNO_STATE: AtomicI32 = AtomicI32::new(0);

/// Set the program name used in diagnostics (basename of argv[0],
/// matching `program_invocation_short_name`).
pub fn set_prog(name: &str) {
    let _ = PROG.set(name.to_string());
}

fn prog() -> &'static str {
    PROG.get().map(String::as_str).unwrap_or("isosize")
}

/// `warnx`: `<prog>: <msg>` (no errno suffix).
fn warnx(msg: &str) {
    eprintln!("{}: {}", prog(), msg);
}

/// `warn`: `<prog>: <msg>: <strerror(errno)>`.
fn warn_errno(msg: &str, errno: i32) {
    eprintln!("{}: {}: {}", prog(), msg, errno_str(errno));
}

/// Exit code when every file failed (`ISOSIZE_EXIT_ALLFAILED`).
pub const EXIT_ALLFAILED: i32 = 32;
/// Exit code when some files failed (`ISOSIZE_EXIT_SOMEOK`).
pub const EXIT_SOMEOK: i32 = 64;

/// `isonum_721` — 16-bit little-endian.
fn isonum_721(p: &[u8]) -> u16 {
    p[0] as u16 | ((p[1] as u16) << 8)
}

/// `isonum_722` — 16-bit big-endian.
fn isonum_722(p: &[u8]) -> u16 {
    (p[1] as u16) | ((p[0] as u16) << 8)
}

/// `isonum_723` — both-endian 16-bit; warns on LE/BE mismatch when
/// `check_match`, returns the little-endian value.
pub fn isonum_723(p: &[u8], check_match: bool) -> u16 {
    let le = isonum_721(p);
    let be = isonum_722(&p[2..]);
    if check_match && le != be {
        warnx(&format!("723error: le={le} be={be}"));
    }
    le
}

/// `isonum_731` — 32-bit little-endian.
fn isonum_731(p: &[u8]) -> u32 {
    (p[0] as u32) | ((p[1] as u32) << 8) | ((p[2] as u32) << 16) | (((p[3] as u32) & 0xff) << 24)
}

/// `isonum_732` — 32-bit big-endian.
fn isonum_732(p: &[u8]) -> u32 {
    (p[3] as u32) | ((p[2] as u32) << 8) | ((p[1] as u32) << 16) | (((p[0] as u32) & 0xff) << 24)
}

/// `isonum_733` — both-endian 32-bit; warns on LE/BE mismatch when
/// `check_match`, returns the little-endian value.
pub fn isonum_733(p: &[u8], check_match: bool) -> u32 {
    let le = isonum_731(p);
    let be = isonum_732(&p[4..]);
    if check_match && le != be {
        warnx(&format!("733error: le={le} be={be}"));
    }
    le
}

/// `pread` result tracking errno like C: `Ok(n)` for a short/complete
/// read, `Err(())` for -1 (errno captured by caller via `last_errno`).
fn pread_at(fd: i32, buf: &mut [u8], off: i64) -> Result<usize, ()> {
    // SAFETY: pread on a valid fd into a sized buffer.
    let n = unsafe { libc::pread(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len(), off) };
    if n < 0 {
        Err(())
    } else {
        Ok(n as usize)
    }
}

fn errno_now() -> i32 {
    // SAFETY: thread-local errno.
    unsafe { *libc::__errno_location() }
}

thread_local! {
    /// The C code declares `char label[8]` uninitialized inside
    /// `is_iso()`; every call reuses the same stack slot, so bytes a
    /// previous call wrote survive a short/empty `pread`.  Model that
    /// persistence explicitly — it is observable (a good ISO followed
    /// by `/dev/null` does *not* warn).
    static LABEL: std::cell::Cell<[u8; 8]> = const { std::cell::Cell::new([0; 8]) };
}

/// `is_iso(fd)` — true when the file does NOT look like an ISO-9660
/// image (or cannot be probed): the warning case.
fn is_iso(fd: i32) -> bool {
    LABEL.with(|label| {
        let mut buf = label.get();
        match pread_at(fd, &mut buf, 0x8000) {
            Err(()) => {
                ERRNO_STATE.store(errno_now(), Ordering::Relaxed);
                true // pread == -1 → return 1
            }
            Ok(_) => {
                // pread writes only the bytes it returned; the rest of
                // the C stack slot keeps its previous contents.
                label.set(buf);
                buf != [0x01, b'C', b'D', b'0', b'0', b'1', 0x01, 0x00]
            }
        }
    })
}

/// One `isosize(ct, filename, xflag, divisor)` call.
///
/// `ct` is the total file count — the `1 < argc` prefix condition in
/// the C code actually compares against this count, so the
/// `filename: ` prefix only appears with multiple operands.
///
/// Returns `Ok(())` on success or `Err(())` on failure (caller counts).
#[allow(clippy::result_unit_err)] // mirrors the C int rc
pub fn isosize_file(path: &[u8], ct: usize, xflag: bool, divisor: i64) -> Result<(), ()> {
    // open(filenamep, O_RDONLY)
    let cpath = match std::ffi::CString::new(path) {
        Ok(c) => c,
        Err(_) => return Err(()),
    };
    // SAFETY: plain libc open.
    let fd = unsafe { libc::open(cpath.as_ptr(), libc::O_RDONLY) };
    if fd < 0 {
        let e = errno_now();
        warn_errno(&format!("cannot open {}", String::from_utf8_lossy(path)), e);
        return Err(());
    }
    let fd = fd as i32;
    let result = isosize_fd(fd, ct, xflag, divisor, path);
    // SAFETY: plain libc close.
    unsafe {
        libc::close(fd);
    }
    result
}

#[allow(clippy::result_unit_err)]
fn isosize_fd(fd: i32, ct: usize, xflag: bool, divisor: i64, path: &[u8]) -> Result<(), ()> {
    // errno persists across calls like in C — ERRNO_STATE mirrors the
    // last value a failed libc call set (successful calls don't clear).
    if is_iso(fd) {
        warnx(&format!(
            "{}: might not be an ISO filesystem",
            String::from_utf8_lossy(path)
        ));
    }

    let mut volume_space_size = [0u8; 8];
    let mut logical_block_size = [0u8; 4];
    // C short-circuits: the second pread runs only when the first
    // returned exactly sizeof(volume_space_size).
    let r1 = pread_at(fd, &mut volume_space_size, 0x8050);
    if r1.is_err() {
        ERRNO_STATE.store(errno_now(), Ordering::Relaxed);
    }
    let r2 = if r1 == Ok(8) {
        let r = pread_at(fd, &mut logical_block_size, 0x8080);
        if r.is_err() {
            ERRNO_STATE.store(errno_now(), Ordering::Relaxed);
        }
        r
    } else {
        // skipped in C — treat as "not full"
        Ok(0)
    };
    if r1 != Ok(8) || r2 != Ok(4) {
        let errno_state = ERRNO_STATE.load(Ordering::Relaxed);
        if errno_state != 0 {
            warn_errno(
                &format!("read error on {}", String::from_utf8_lossy(path)),
                errno_state,
            );
        } else {
            warnx(&format!("read error on {}", String::from_utf8_lossy(path)));
        }
        return Err(());
    }

    // nsecs is `int` — isonum_733's u32 wraps to i32.
    let nsecs = isonum_733(&volume_space_size, xflag) as i32;
    // ssize is `int` — isonum_723's u16 → i32 (always positive).
    let ssize = isonum_723(&logical_block_size, xflag) as i32;

    // Output goes through the real libc stdout FILE so buffering and
    // the close_stdout write-error path behave exactly like C.
    if ct > 1 {
        // SAFETY: stdout valid; filename is NUL-free argv bytes.
        if let Ok(c) = std::ffi::CString::new(path) {
            unsafe {
                libc::fprintf(stdout, c"%s: ".as_ptr(), c.as_ptr());
            }
        }
    }
    if xflag {
        // SAFETY: plain printf on stdout.
        unsafe {
            libc::printf(
                c"sector count: %d, sector size: %d\n".as_ptr(),
                nsecs as libc::c_int,
                ssize as libc::c_int,
            );
        }
    } else {
        let product = nsecs as i64;
        if divisor == 0 {
            // SAFETY: plain printf on stdout.
            unsafe {
                libc::printf(c"%lld\n".as_ptr(), product * ssize as i64);
            }
        } else if divisor == ssize as i64 {
            // SAFETY: plain printf on stdout.
            unsafe {
                libc::printf(c"%d\n".as_ptr(), nsecs as libc::c_int);
            }
        } else {
            // SAFETY: plain printf on stdout.
            unsafe {
                libc::printf(c"%lld\n".as_ptr(), product * ssize as i64 / divisor);
            }
        }
    }
    Ok(())
}

/// `strerror(3)` text.
pub fn errno_str(e: i32) -> String {
    // SAFETY: strerror returns a pointer to a static/thread-local
    // buffer; contents are copied out immediately.
    unsafe {
        let p = libc::strerror(e);
        if p.is_null() {
            String::new()
        } else {
            std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    }
}

/// Apply the locale from the environment (`setlocale(LC_ALL, "")`).
pub fn init() {
    // SAFETY: setlocale is a plain libc call.
    unsafe {
        libc::setlocale(libc::LC_ALL, c"".as_ptr());
    }
}

extern "C" {
    /// The real glibc `stdout` global (libc crate lacks it here).
    static stdout: *mut libc::FILE;
}

/// Flush stdout like `close_stdout`: returns `Ok(())` on success or
/// `Err(errno)` when a write error is pending (`err(EXIT_FAILURE,
/// "write error")` in C).
pub fn flush_stdout() -> Result<(), i32> {
    // SAFETY: stdout is a valid FILE* for the process lifetime.
    unsafe {
        libc::fflush(stdout);
        if libc::ferror(stdout) != 0 {
            return Err(errno_now());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isonum_721_decodes_le() {
        assert_eq!(isonum_721(&[0x34, 0x12]), 0x1234);
    }

    #[test]
    fn isonum_723_returns_le_and_warns_on_mismatch() {
        // LE=0x0800, BE=0x0020 -> mismatch when check_match
        let p = [0x00, 0x08, 0x00, 0x20];
        assert_eq!(isonum_723(&p, false), 0x0800);
        assert_eq!(isonum_723(&p, true), 0x0800);
    }

    #[test]
    fn isonum_733_returns_le() {
        let mut p = [0u8; 8];
        p[0..4].copy_from_slice(&0x00011000u32.to_le_bytes());
        p[4..8].copy_from_slice(&0x00011000u32.to_be_bytes());
        assert_eq!(isonum_733(&p, true), 0x00011000);
    }

    #[test]
    fn isonum_733_mismatch_still_returns_le() {
        let mut p = [0u8; 8];
        p[0..4].copy_from_slice(&0x00011000u32.to_le_bytes());
        p[4..8].copy_from_slice(&0x00022000u32.to_be_bytes());
        assert_eq!(isonum_733(&p, true), 0x00011000);
        assert_eq!(isonum_733(&p, false), 0x00011000);
    }

    #[test]
    fn errno_str_known_values() {
        assert_eq!(errno_str(libc::ENOENT), "No such file or directory");
        assert_eq!(errno_str(0), "Success");
    }
}
