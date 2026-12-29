# STATUS — SigmaOS-SigmaOS-isosize

- **State**: implemented, oracle-verified (util-linux 2.41.3).
- **Differential**: 73/73 invocations byte-identical (stdout+stderr+rc)
  plus `/dev/full` write-error and combined-stream ordering cases.
- **Notable fidelity details**:
  - `is_iso`'s `char label[8]` is uninitialised stack memory in C —
    modelled as a persistent buffer so a short `pread` retains the
    previous call's bytes (observable: good ISO followed by `/dev/null`
    does not warn).
  - `errno` is process-global and leaks across operands (a directory
    failure makes a later `/dev/null` print `: Is a directory`).
  - Output goes through libc `printf`/`fprintf` on the real `stdout`
    FILE so `close_stdout` write-error semantics match.
  - `-d` uses `strtol_or_err` (EINVAL vs ERANGE split); `-x` prints
    `sector count: %d, sector size: %d`.
