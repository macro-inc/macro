# turso-opfs

A browser-only Turso `Clock`/`IO`/`File` adapter over a DedicatedWorker's Origin Private
File System, backing `cache-turso`'s storage. Production code is wasm32-only; the
lifecycle machine (`src/state.rs`, `src/write_batch.rs`) also compiles natively for unit
tests. Read `README.md` (the ownership/recovery contract) before touching `OpfsOwner`,
`OpfsSession`, or close/reset paths.

## Scope

- Owns: the exclusive Web Lock + main/WAL file pair for one canonical database identity,
  and the typed open/connect/close/reset state machine around it.
- Not here: the storage adapter → `crates/client/cache-turso`; cross-worker
  termination/restart orchestration (a coordinator's job, not tested here).

## Checks

- `just rust-test -p turso-opfs` (native lifecycle tests).
- `just rust-check --target wasm32-unknown-unknown -p turso-opfs --all-targets` and the
  `#[wasm_bindgen_test]` suite (README "Repeatable verification").

## Gotchas

- Never call `Connection::close` directly: `ConnectedOpfsSession::try_close()` exclusively
  owns and proves that transition.
- `OpfsOwner::acquire` derives both the lock name and main/WAL paths from one canonical
  identity; never add an independent path input that could alias the same files to a
  different lock.
- `connect` turns Turso's automatic WAL actions off (its checkpoint in COMMIT and the log
  restart): every checkpoint drops the connection's page cache at the next read, so
  cache-turso copies the WAL itself, at fewer points. A caller that is not cache-turso
  must checkpoint on its own.
- `connect` also sets `synchronous = NORMAL` (`DEFER_COMMIT_FLUSH`): a COMMIT does not
  flush the WAL, except that Turso syncs a new WAL header in the first COMMIT after a
  checkpoint restarts the log. A write that must survive an OS crash calls `flush_wal`
  (or its `WalFlusher`) after the COMMIT.
- `io_totals` counts completed OPFS writes and flushes since the worker started, across
  every file and session. `Sidecar` (`src/browser/sidecar.rs`) is the file beside the
  pair that a wipe leaves alone.
- Local tests prove physical lock contention but not real cross-worker termination; don't
  read passing tests here as proof of that.
