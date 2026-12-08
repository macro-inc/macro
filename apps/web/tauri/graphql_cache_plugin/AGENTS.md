# graphql_cache_plugin

Native Tauri IPC adapter for the normalized GraphQL cache: one locked
`cache-core` engine shared across webviews. Policy lives in
`crates/local_cache/cache_core`, storage in `crates/local_cache/cache_turso`;
the web side is `src/lib/graphql-cache/host/tauri-host.ts`.

## Start here

- `src/commands.rs`: IPC entrypoints, schema adoption, change fanout.
- `src/engine.rs`, `src/engine/access.rs`: engine locking and turn scheduling
  (foreground, background, warming hydrate, idle).
- `src/engine/authority.rs`: CRM retirement and response-generation fencing
  under the owner lock.
- `src/sync.rs`, `src/engine/sync.rs`: the native streamed sync task.
- `src/engine/commits.rs`, `src/engine/abandon.rs`: background-write conflicts
  (`SUPERSEDED`) and abandoning timed-out reads.

## Gotchas

- Register new commands in `../src-tauri/src/lib.rs` and
  `apps/web/native-commands.json` ([Tauri IPC](../../.agents/native/tauri-ipc.md)).
- Adding fields to a strict DTO needs a new command name; never fall back to
  unscoped writes after a guarded failure.
- Accept an older bundle that omits `generation`, but reject stale supplied
  generations under the owner lock. Claim, defer, rollback, and queue
  inspection act on authored state and take no response generation.
- Hold the owner lock across scoped hydration checks and writes. Resume
  incomplete retirement before serving live-view reads. Publish cached
  authority only after the storage commit; never fail a committed write on
  post-commit I/O.
- Apply denial through the shared durable clear, retaining queued commands;
  keep the existing transition IPC shape for older bundles.
- Register the Soup task replay adapter when constructing the shared engine.
  Keep native and browser dependency-delta and cancellation policy identical.
- Keep `apps/web/tauri/Cargo.lock` in sync when shared client crates change,
  and run `cargo fmt` against the Tauri workspace manifest.

## Checks

- From the repo root, with `SQLX_OFFLINE` unset: `nix develop .#tauri-linux
  --command cargo test --manifest-path apps/web/tauri/Cargo.toml -p
  graphql_cache_plugin`

## Related

- [`crates/clients`](../../../../crates/clients/AGENTS.md) ·
  [streamed sync](../../../../docs/architecture/streamed-cache-sync.md)
- [CRM cache compatibility](../../.agents/native/release-compatibility.md#crm-cache-command-compatibility)
