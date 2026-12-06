# cache-diff-fuzz

Differential fuzzer for the client GraphQL cache: two builds ("sides") run the
same seeded operation sequences through the native host engine (`build.rs`
copies the Tauri plugin's `engine.rs`). Responses and on-disk tables after a
reopen must match, apart from what a mode masks. Each script's header and
`bin/SIDE --help` document every argument, flag and mode variable.

## Workflow

- Build a side: `build-side.sh NAME BASE [BRANCH...]`. Compare:
  `fuzz.sh RUN FIRST COUNT SIDE_A SIDE_B [JOBS]`; it exits 0 only when
  `$CACHE_DIFF_FUZZ_HOME/runs/RUN/diffs.txt` and `failures.txt` are empty.
  Shrink: `minimize.sh SEED SIDE_A SIDE_B`.
- Pick the mode for the change (`FUZZ_ARGS`, or `FUZZ_ARGS_A` / `_B` for one
  side): record or fact encoding (`--decoded-*`, `--ignore-*`), upgrades
  (`UPGRADE=1`, `CHAIN_A` / `CHAIN_B`, `MIGRATION_HOOKS=1`), idle checkpoints,
  staged hydrates and query writes (`--stage-hydrates`, `--stage-writes`), concurrency (put the side without abandons as SIDE_A) and
  storage faults (`STORAGE_FAULTS=1`).

## Checks

- `cargo clippy -p cache-diff-fuzz --all-targets`
- After a generator change: `fuzz.sh self-X 1 50 X X` reports 0 differences.

## Gotchas

- Both sides must build from the same fuzzer source (`fuzz.sh` refuses
  otherwise); use `FUZZER_SRC=<snapshot>` for later sides.
- Any change under `src/sequence` changes every seed's case. A seed reruns only
  with the same fuzzer source, schema and assets.
- `minimize.sh` replays from an empty file at seed 0, so it can't shrink
  `UPGRADE`, `CHAIN_*` or fault findings: rerun those by hand from the kept
  `$CACHE_DIFF_FUZZ_HOME/runs/RUN/upgrade/SEED`.
- Read a mode's stats (`migration.interrupted`, `fault.write.fired`,
  `split.issued-during`) before trusting a clean run: timers and schedules don't
  guarantee the case was exercised.
- A migrated-vs-fresh `CHAIN_*` run differs at segment 0 by design; compare the
  last segments.
- Under faults, a side that skips a write or read the other makes can fail
  alone; rule that out before calling it a regression.
- A crash copies the files and abandons the engine: it can't model a lost fsync.
- The browser build (OPFS, the SharedWorker coordinator, the wasm hydrate
  split) is not exercised here.
