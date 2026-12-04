# cache-diff-fuzz

## What it is

A differential fuzzer for the client GraphQL cache. Two builds ("sides"), one
per version of the cache, run the same seeded operation sequences through the
native host engine. Every response and every table left on disk after a reopen
must match, apart from what a mode masks on purpose.

## Start here

- `fuzz.sh`, `build-side.sh`, `minimize.sh`: the workflow; each script's header
  documents its arguments and environment.
- `src/main.rs`: every fuzzer flag, documented (`bin/SIDE --help`).
- `src/sequence.rs`: generates a case from a seed.
- `src/exec.rs`: runs a case; `src/normalize.rs` masks minted ids and lock timings.
- `build.rs`: copies the Tauri host's engine
  (`apps/web/tauri/graphql_cache_plugin/src/engine.rs`) so the fuzzer drives the
  same `EngineHandle` as the desktop app.

## Recipes

- Build a side: `build-side.sh NAME BASE [BRANCH...]`. Compare:
  `fuzz.sh RUN FIRST COUNT SIDE_A SIDE_B [JOBS]`, which exits 0 only when
  `$CACHE_DIFF_FUZZ_HOME/runs/RUN/diffs.txt` and `failures.txt` are empty. Shrink:
  `minimize.sh SEED SIDE_A SIDE_B`.
- Rerun one seed: `bin/SIDE --seed N --schema static_assets/schema.graphql
  --assets crates/client/cache-diff-fuzz/assets --out D --work D/w --full`
  (`--emit-case` / `--case FILE` save and replay a case).
- Pick the mode for the change (`FUZZ_ARGS` for both sides, `FUZZ_ARGS_A` /
  `FUZZ_ARGS_B` for one):
  - record encoding: `--decoded-records`; fact or search tables moved:
    `--decoded-facts` (plus `--decoded-search`); new rows on purpose:
    `--ignore-rows COLUMN=VALUE` and `--ignore-json-fact NAME`.
  - upgrade: `UPGRADE=1` (`UPGRADE_FROM=OLDER` for a third writer); downgrade or
    mixed builds: `CHAIN_A` / `CHAIN_B`; interrupted migration:
    `MIGRATION_HOOKS=1` with `--interrupt-migration-after K`.
  - idle checkpoints: `IDLE_CHECKPOINT=1`, `--real-pause 95`, `--no-idle-hook`;
    staged hydrates: `STAGED_HYDRATE=1` with `--stage-hydrates`.
  - concurrency: `--concurrent-reads RATE`, `--abandon-reads SHARE` (put the side
    without abandons as SIDE_A).
  - storage failures: `STORAGE_FAULTS=1` with `--fail-writes` / `--fail-reads`;
    the 256-attribute limit: `--wide-properties SHARE`.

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
- Under faults, a side that skips a write or read the other makes can fail alone;
  rule that out before calling it a regression.
- A crash copies the files and abandons the engine: it can't model a lost fsync.
- The browser build (OPFS, the SharedWorker coordinator, the wasm hydrate split)
  is not exercised here.

## Related

- Docs: [client crates](../README.md), `crates/client/cache-core/AGENTS.md`
