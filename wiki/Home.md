# SigmaOS-isosize

isosize(8)-compatible ISO-9660 image sizer: PVD parsing via pread at fixed offsets, both-endian isonum_723/733 decode with -x mismatch warnings, strtol_or_err divisor, errno-leaking multi-file diagnostics, libc-stdio write-error parity, permuting getopt_long (util-linux isosize port)

## Overview

`SigmaOS-isosize` — isosize(8)-compatible ISO-9660 image sizer: PVD parsing via pread at fixed offsets, both-endian isonum_723/733 decode with -x mismatch warnings, strtol_or_err divisor, errno-leaking multi-file diagnostics, libc-stdio write-error parity, permuting getopt_long (util-linux isosize port). It follows the fleet-wide
engineering principles: single responsibility, fail-fast errors, secure
defaults, AAA-tested code, and SigmaOS identity only.

## Component Contract

See `COMPONENT.toml` for the machine-readable contract (`provides`,
`depends_on`, maturity). See `AGENTS.md` for agent/contributor rules.

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector and registry
