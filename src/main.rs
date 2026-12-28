// SPDX-License-Identifier: GPL-3.0-or-later
//! isosize — show the length of an ISO-9660 filesystem.
//! Port of util-linux `disk-utils/isosize.c` (v2.41.3).

#![forbid(unsafe_code)]

use sigmaos_isosize as iso;
use std::env;
use std::os::unix::ffi::OsStrExt;
use std::process::exit;
use std::sync::OnceLock;

static ARGV0: OnceLock<String> = OnceLock::new();
static PROG: OnceLock<String> = OnceLock::new();

fn argv0_raw() -> &'static str {
    ARGV0.get().map(String::as_str).unwrap_or("isosize")
}
fn prog() -> &'static str {
    PROG.get().map(String::as_str).unwrap_or("isosize")
}

const USAGE: &str = "\
\nUsage:
 isosize [options] <iso9660_image_file> ...

Show the length of an ISO-9660 filesystem.

Options:
 -d, --divisor=<number>  divide the amount of bytes by <number>
 -x, --sectors           show sector count and size
 -h, --help              display this help
 -V, --version           display version

For more details see isosize(8).
";

const VERSION: &str = "isosize from util-linux 2.41.3\n";

fn usage() -> ! {
    print!("{USAGE}");
    let _ = std::io::Write::flush(&mut std::io::stdout());
    exit(0);
}

fn version() -> ! {
    print!("{VERSION}");
    let _ = std::io::Write::flush(&mut std::io::stdout());
    exit(0);
}

/// `errtryhelp`: diagnostic (raw argv[0] for getopt errors) + Try-line.
fn gopt_err(msg: &str) -> ! {
    eprintln!("{}: {}", argv0_raw(), msg);
    eprintln!("Try '{} --help' for more information.", prog());
    exit(1);
}

/// warnx + errtryhelp pair.
fn warnx_tryhelp(msg: &str) -> ! {
    eprintln!("{}: {}", prog(), msg);
    eprintln!("Try '{} --help' for more information.", prog());
    exit(1);
}

/// `errx`: `<prog>: <msg>` no suffix, exit 1.
fn errx(msg: &str) -> ! {
    eprintln!("{}: {}", prog(), msg);
    exit(1);
}

/// `err`: `<prog>: <msg>: <strerror>` exit 1.
fn err_errno(msg: &str, errno: i32) -> ! {
    eprintln!("{}: {}: {}", prog(), msg, iso::errno_str(errno));
    exit(1);
}

/// Long option table in declaration order: name → short char, needs arg.
const LONGOPTS: &[(&str, u8, bool)] = &[
    ("divisor", b'd', true),
    ("sectors", b'x', false),
    ("version", b'V', false),
    ("help", b'h', false),
];

struct Opts {
    divisor: i64,
    xflag: bool,
    operands: Vec<Vec<u8>>,
}

/// getopt_long("d:xVh") emulation — permuting; operands keep their
/// relative order; `--` ends options; `POSIXLY_CORRECT` stops at the
/// first non-option.
fn getopt(args: &[Vec<u8>]) -> Opts {
    let mut o = Opts {
        divisor: 0,
        xflag: false,
        operands: Vec::new(),
    };
    let posix = env::var_os("POSIXLY_CORRECT").is_some();
    let mut i = 0usize;
    let mut boundary = false;
    while i < args.len() {
        let a = &args[i];
        if boundary {
            o.operands.push(a.clone());
            i += 1;
            continue;
        }
        let b = a.as_slice();
        if b == b"--" {
            boundary = true;
            i += 1;
            continue;
        }
        if b.len() <= 1 || b[0] != b'-' {
            if posix {
                o.operands.extend_from_slice(&args[i..]);
                break;
            }
            o.operands.push(a.clone());
            i += 1;
            continue;
        }
        if b[1] == b'-' {
            // long option
            let body = &b[2..];
            let eq = body.iter().position(|&c| c == b'=');
            let (name, attached) = match eq {
                Some(p) => (&body[..p], Some(&body[p + 1..])),
                None => (body, None),
            };
            let mut cands: Vec<&'static str> = Vec::new();
            for (lname, _, _) in LONGOPTS {
                if lname.as_bytes().starts_with(name) {
                    cands.push(*lname);
                }
            }
            let elem_str = String::from_utf8_lossy(b);
            let chosen = if cands.len() == 1 {
                cands[0]
            } else if cands.iter().any(|l| l.as_bytes() == name) {
                *cands.iter().find(|l| l.as_bytes() == name).unwrap()
            } else if cands.is_empty() {
                gopt_err(&format!("unrecognized option '{elem_str}'"));
            } else {
                let list: String = cands.iter().map(|c| format!(" '--{c}'")).collect();
                gopt_err(&format!(
                    "option '{elem_str}' is ambiguous; possibilities:{list}"
                ));
            };
            let (_, ch, req) = *LONGOPTS.iter().find(|(l, _, _)| *l == chosen).unwrap();
            let arg: Option<Vec<u8>> = if let Some(v) = attached {
                Some(v.to_vec())
            } else if req {
                i += 1;
                if i >= args.len() {
                    gopt_err(&format!("option '--{chosen}' requires an argument"));
                }
                Some(args[i].clone())
            } else {
                None
            };
            if !req && attached.is_some() {
                gopt_err(&format!("option '--{chosen}' doesn't allow an argument"));
            }
            match ch {
                b'd' => {
                    let s = String::from_utf8_lossy(arg.as_deref().unwrap());
                    // strtol_or_err → str2num_or_err(s,10,e,LONG_MIN,LONG_MAX)
                    match parse_long(&s) {
                        Ok(v) => o.divisor = v,
                        Err(e) if e == libc::EINVAL => {
                            errx(&format!("invalid divisor argument: '{s}'"))
                        }
                        Err(e) => err_errno(&format!("invalid divisor argument: '{s}'"), e),
                    }
                }
                b'x' => o.xflag = true,
                b'V' => version(),
                _ => usage(),
            }
            i += 1;
            continue;
        }
        // short cluster
        let mut j = 1usize;
        while j < b.len() {
            let c = b[j];
            match c {
                b'd' => {
                    let argb: Vec<u8> = if j + 1 < b.len() {
                        b[j + 1..].to_vec()
                    } else {
                        i += 1;
                        if i >= args.len() {
                            gopt_err("option requires an argument -- 'd'");
                        }
                        args[i].clone()
                    };
                    let s = String::from_utf8_lossy(&argb);
                    match parse_long(&s) {
                        Ok(v) => o.divisor = v,
                        Err(e) if e == libc::EINVAL => {
                            errx(&format!("invalid divisor argument: '{s}'"))
                        }
                        Err(e) => err_errno(&format!("invalid divisor argument: '{s}'"), e),
                    }
                    j = b.len();
                }
                b'x' => o.xflag = true,
                b'V' => version(),
                b'h' => usage(),
                _ => {
                    let mut bytes = format!("{}: invalid option -- '", argv0_raw()).into_bytes();
                    bytes.push(c);
                    bytes.extend_from_slice(b"'\n");
                    use std::io::Write;
                    let _ = std::io::stderr().write_all(&bytes);
                    eprintln!("Try '{} --help' for more information.", prog());
                    exit(1);
                }
            }
            j += 1;
        }
        i += 1;
    }
    o
}

/// `ul_strtos64(s, 10)` — signed strtoimax whole-string parse.
/// LONG_MIN..LONG_MAX is the full i64 range on LP64, so only
/// EINVAL/ERANGE from the parse itself can occur.
fn parse_long(s: &str) -> Result<i64, i32> {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return Err(libc::EINVAL);
    }
    let mut i = 0;
    while i < bytes.len() && is_space_c(bytes[i]) {
        i += 1;
    }
    let mut neg = false;
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        neg = bytes[i] == b'-';
        i += 1;
    }
    let mut mag: u128 = 0;
    let mut digits = false;
    let mut overflow = false;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        digits = true;
        mag = mag
            .saturating_mul(10)
            .saturating_add((bytes[i] - b'0') as u128);
        if mag > (i64::MAX as u128) + 1 {
            overflow = true;
        }
        i += 1;
    }
    if !digits || i != bytes.len() {
        return Err(libc::EINVAL);
    }
    if overflow {
        return Err(libc::ERANGE);
    }
    let limit_pos = i64::MAX as u128;
    let limit_neg = limit_pos + 1;
    if neg {
        if mag > limit_neg {
            return Err(libc::ERANGE);
        }
        if mag == limit_neg {
            return Ok(i64::MIN);
        }
        Ok(-(mag as i64))
    } else if mag > limit_pos {
        Err(libc::ERANGE)
    } else {
        Ok(mag as i64)
    }
}

/// C-locale `isspace` (includes `\v`).
fn is_space_c(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

fn main() {
    let raw0 = env::args_os()
        .next()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "isosize".to_string());
    let _ = ARGV0.set(raw0);
    let base = std::path::Path::new(argv0_raw())
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "isosize".to_string());
    let _ = PROG.set(base);
    iso::set_prog(prog());

    iso::init();
    let args: Vec<Vec<u8>> = env::args_os()
        .skip(1)
        .map(|a| a.as_bytes().to_vec())
        .collect();
    let o = getopt(&args);
    let ct = o.operands.len();

    if ct == 0 {
        warnx_tryhelp("no device specified");
    }

    let mut ct_err = 0usize;
    for f in &o.operands {
        if iso::isosize_file(f, ct, o.xflag, o.divisor).is_err() {
            ct_err += 1;
        }
    }

    if let Err(e) = iso::flush_stdout() {
        err_errno("write error", e);
    }
    exit(if ct == ct_err {
        iso::EXIT_ALLFAILED
    } else if ct_err != 0 {
        iso::EXIT_SOMEOK
    } else {
        0
    });
}
