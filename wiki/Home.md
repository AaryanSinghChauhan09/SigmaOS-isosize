# SigmaOS-isosize

Show the length of an ISO-9660 filesystem image (util-linux isosize port)

**Status:** implemented · GPL-3.0-or-later

## Component Contract

- **Provides:** `isosize`
- **Depends on:** none declared

## Overview

`isosize` — show the length of an ISO-9660 filesystem image.
Faithful port of util-linux `disk-utils/isosize.c` (v2.41.3) to Rust.

## Usage

```
isosize [options] <iso9660_image_file> ...

 -d, --divisor=<number>  divide the amount of bytes by <number>
 -x, --sectors           show sector count and size
 -h, --help              display this help
 -V, --version           display version
```

Reads the primary volume descriptor at fixed offsets (`pread`):
`\x01CD001\x01` magic at `0x8000`, both-endian volume space size at
`0x8050`, both-endian logical block size at `0x8080`. Files that do
not match the magic produce a "might not be an ISO filesystem"
warning but are still parsed.

Exit codes: `0` all succeeded, `32` all failed, `64` some failed.

## Fidelity

Byte-identical stdout/stderr/exit-code behaviour vs the reference
implementation, verified by a differential harness covering valid
ISOs, malformed headers, multi-file errno propagation, both-endian
mismatch warnings, all getopt diagnostics, and `/dev/full`
write-error handling.

## See Also

- [Repository](https://github.com/AaryanSinghChauhan09/SigmaOS-isosize)
- [README](../README.md) · [AGENTS](../AGENTS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [SigmaOS Fleet Registry](https://github.com/AaryanSinghChauhan09/SigmaOS)
- [SigmaOS Documentation](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki)
